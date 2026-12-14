//! Inline literal find/replace for the native Typst buffer, never graphical prose.
use super::*;
use editor::search::{SearchOptions, SearchReport};
use std::ops::Range;
use wxdragon::scrollable::WxScrollable;
use wxdragon::event::{EventType, WxEvtHandler};

#[derive(Default)]
pub(super) struct State {
    due: Option<Instant>,
    text: String,
    report: Option<SearchReport>,
}

fn matches(source: &str, query: &str, options: SearchOptions) -> Result<SearchReport, String> {
    let mut document = model::Document::default();
    document.sections[0].blocks = vec![model::Block::Paragraph(model::Paragraph::plain(source))].into();
    editor::search::find(&document, 0, query, options)
}

// wxGTK counts Unicode scalars; the wxTE_RICH2 source control uses UTF-16
// on Windows/macOS, with one position per newline (RichEdit 2 uses CR).
// Never use byte offsets
// directly in the native control (Greek, combining accents and emoji differ).
fn position(text: &str, byte: usize, utf16: bool, crlf: bool) -> i64 {
    text.char_indices().take_while(|(i, _)| *i < byte).map(|(_, c)| {
        (if utf16 { c.len_utf16() } else { 1 }) + usize::from(crlf && c == '\n')
    }).sum::<usize>() as i64
}
fn byte_offset(text: &str, pos: i64, utf16: bool, crlf: bool) -> usize {
    let mut offset = 0i64;
    for (byte, c) in text.char_indices() {
        let next = offset + (if utf16 { c.len_utf16() } else { 1 }) as i64 + i64::from(crlf && c == '\n');
        if next > pos { return byte; }
        offset = next;
    }
    text.len()
}
pub(super) fn native_position(text: &str, byte: usize) -> i64 {
    position(text, byte, cfg!(any(target_os = "windows", target_os = "macos")), false)
}
pub(super) fn native_byte(text: &str, pos: i64) -> usize {
    byte_offset(text, pos, cfg!(any(target_os = "windows", target_os = "macos")), false)
}
fn next_match(ranges: &[Range<usize>], selection: Range<usize>, previous: bool) -> Option<usize> {
    if previous {
        ranges.iter().rposition(|r| r.end <= selection.start).or_else(|| ranges.len().checked_sub(1))
    } else {
        ranges.iter().position(|r| r.start >= selection.end).or_else(|| (!ranges.is_empty()).then_some(0))
    }
}
fn replace_ranges(text: &str, ranges: &[Range<usize>], replacement: &str) -> Result<String, String> {
    let removed: usize = ranges.iter().map(|r| r.len()).sum();
    let size = replacement.len().checked_mul(ranges.len()).and_then(|n| n.checked_add(text.len() - removed));
    if size.is_none_or(|n| n > 64 * 1024 * 1024) { return Err("Replacement exceeds the 64 MiB transaction limit".into()); }
    let mut result = String::with_capacity(size.unwrap());
    let mut previous = 0;
    for range in ranges {
        result.push_str(&text[previous..range.start]);
        result.push_str(replacement);
        previous = range.end;
    }
    result.push_str(&text[previous..]);
    Ok(result)
}

impl Ribbon {
    pub(super) fn bind_source_find(self: &Rc<Self>) {
        let weak=Rc::downgrade(self);
        self.ui.source_find_panel.bind_internal(EventType::CHAR_HOOK, move |raw| {
            let event=WindowEventData::Keyboard(wxdragon::event::window_events::KeyboardEvent::new(raw));
            if let WindowEventData::Keyboard(key)=&event {
                if let Some(r)=weak.upgrade() {
                    let action=match crate::shortcuts::letter(key) {
                        Some('S')=>Some(if key.shift_down(){Action::SaveAs}else{Action::Save}),
                        Some('F')=>Some(Action::SourceFind(false)),
                        Some('H')=>Some(Action::SourceFind(true)),
                        Some('Z') if !r.ui.source_find_query.has_focus() && !r.ui.source_replace_text.has_focus()=>Some(Action::Editor(if key.shift_down(){AppCommand::Redo}else{AppCommand::Undo})),
                        Some('Y') if !r.ui.source_find_query.has_focus() && !r.ui.source_replace_text.has_focus()=>Some(Action::Editor(AppCommand::Redo)),
                        _ if key.get_key_code()==Some(WXK_ESCAPE)=>Some(Action::SourceFindClose),
                        _=>None,
                    };
                    if let Some(action)=action{event.skip(false);r.run(action);return;}
                }
            }
            event.skip(true);
        });
        for (field, replacing) in [(self.ui.source_find_query, false), (self.ui.source_replace_text, true)] {
            let weak = Rc::downgrade(self);
            field.on_text_updated(move |_| { if let Some(r) = weak.upgrade() { r.source_find_changed(); } });
            let weak = Rc::downgrade(self);
            field.on_enter_pressed(move |_| { if let Some(r) = weak.upgrade() {
                r.search_source(if replacing { find_dialog::Operation::Replace } else { find_dialog::Operation::Next });
            } });
            let weak = Rc::downgrade(self);
            field.on_key_down(move |event| {
                if let WindowEventData::Keyboard(key) = &event {
                    if key.get_key_code() == Some(WXK_ESCAPE) {
                        if let Some(r) = weak.upgrade() { r.close_source_find(); }
                        event.skip(false); return;
                    }
                    if crate::shortcuts::letter(key)==Some('S') {
                        if let Some(r)=weak.upgrade(){r.run(if key.shift_down(){Action::SaveAs}else{Action::Save});}
                        event.skip(false);return;
                    }
                    if let Some(letter @ ('F' | 'H')) = crate::shortcuts::letter(key) {
                        if let Some(r) = weak.upgrade() { r.open_source_find(letter == 'H'); }
                        event.skip(false); return;
                    }
                }
                event.skip(true);
            });
        }
        for check in [self.ui.source_find_case, self.ui.source_find_word] {
            let weak = Rc::downgrade(self);
            check.on_toggled(move |_| { if let Some(r) = weak.upgrade() { r.source_find_changed(); } });
        }
    }
    pub(super) fn source_find_has_focus(&self) -> bool {
        self.ui.source_find_panel.is_shown() && (
            self.ui.source_find_query.has_focus() || self.ui.source_replace_text.has_focus()
            || self.ui.source_find_case.has_focus() || self.ui.source_find_word.has_focus()
            || self.ui.source_find_next.has_focus() || self.ui.source_find_previous.has_focus()
            || self.ui.source_replace_one.has_focus() || self.ui.source_replace_all.has_focus()
            || self.ui.source_find_close.has_focus())
    }
    pub(super) fn open_source_find(&self, replacing: bool) {
        self.catch_up_code_editor();
        if self.mode.get()==ViewMode::Graphical {self.set_view(ViewMode::Split);}
        let selected = self.ui.typst_editor.get_string_selection();
        if (!self.ui.source_find_panel.is_shown() || self.ui.typst_editor.has_focus()) && !selected.is_empty() && !selected.contains(['\n', '\r']) && selected.len() <= 8192 {
            self.ui.source_find_query.change_value(&selected);
        }
        let width=self.ui.source_find_label.get_best_size().width.max(self.ui.source_replace_label.get_best_size().width);
        for label in [self.ui.source_find_label,self.ui.source_replace_label] {label.set_min_size(Size::new(width,-1));}
        self.ui.source_find_panel.show(true);
        for button in [self.ui.source_find_previous, self.ui.source_find_next, self.ui.source_replace_one,
            self.ui.source_replace_all, self.ui.source_find_close] { self.install_face(&button); }
        self.ui.source_panel.layout();
        let field = if replacing { self.ui.source_replace_text } else { self.ui.source_find_query };
        field.set_focus(); field.select_all();
        self.source_find_changed();
    }
    pub(super) fn close_source_find(&self) {
        self.ui.source_find_panel.hide(); self.ui.source_panel.layout();
        self.ui.typst_editor.set_focus();
    }
    pub(super) fn source_find_changed(&self) {
        self.source_find.borrow_mut().due = Some(Instant::now() + Duration::from_millis(120));
    }
    pub(super) fn poll_source_find(&self) {
        if self.ui.source_find_panel.is_shown()
            && self.source_find.borrow().due.is_some_and(|due| Instant::now() >= due) {
            self.refresh_source_find();
        }
    }
    fn source_find_message(&self, message: &str) {
        self.ui.source_find_status.set_label(&crate::i18n::text(message));
        self.ui.source_find_status.set_tooltip(&crate::i18n::text(message));
    }
    fn refresh_source_find(&self) -> bool {
        self.catch_up_code_editor();
        let query = self.ui.source_find_query.get_value();
        let source = self.ui.typst_editor.get_value();
        let options = SearchOptions { match_case: self.ui.source_find_case.is_checked(),
            whole_word: self.ui.source_find_word.is_checked(), ..Default::default() };
        let result = if query.is_empty() { Ok(None) } else { matches(&source, &query, options).map(Some) };
        let valid = result.is_ok();
        let (report, caption) = match result {
            Ok(Some(report)) => {
                let caption = if report.truncated { "Too many matches. Refine your search.".into() }
                    else { format!("{} matches", report.matches.len()) };
                (Some(report), caption)
            }
            Ok(None) => (None, String::new()),
            Err(error) => (None, error),
        };
        let found = report.as_ref().is_some_and(|r| !r.matches.is_empty());
        self.ui.source_find_next.enable(found); self.ui.source_find_previous.enable(found);
        let editable = found && self.ui.typst_editor.is_editable();
        self.ui.source_replace_one.enable(editable); self.ui.source_replace_all.enable(editable);
        *self.source_find.borrow_mut() = State { due: None, text: source, report };
        self.source_find_message(&caption);
        valid
    }
    fn select_source_match(&self, text: &str, range: Range<usize>) {
        let start = native_position(text, range.start);
        self.ui.typst_editor.set_selection(start, native_position(text, range.end));
        self.ui.typst_editor.show_position(start);
        let mut w=self.source_workspace.borrow_mut();w.picked=None;w.inspected_revision=None;
    }
    pub(super) fn search_source(&self, operation: find_dialog::Operation) {
        self.catch_up_code_editor();
        use find_dialog::Operation::*;
        if !self.refresh_source_find() { return; }
        let state = self.source_find.borrow();
        let Some(report) = &state.report else { return; };
        let ranges: Vec<_> = report.matches.iter().map(|m| m.range.clone()).collect();
        if ranges.is_empty() { return; }
        let (a, b) = self.ui.typst_editor.get_selection();
        let selection = native_byte(&state.text, a)..native_byte(&state.text, b);
        if matches!(operation, Next | Previous) {
            if let Some(index) = next_match(&ranges, selection, operation == Previous) {
                self.select_source_match(&state.text, ranges[index].clone());
                self.source_find_message(&format!("Match {} of {}", index + 1, ranges.len()));
            }
            return;
        }
        if !self.ui.typst_editor.is_editable() { return; }
        let selected = if operation == ReplaceAll {
            if report.truncated { self.source_find_message("Too many matches. Refine your search."); return; }
            ranges
        } else if let Some(range) = ranges.iter().find(|r| **r == selection) {
            vec![range.clone()]
        } else {
            if let Some(index) = next_match(&ranges, selection, false) {
                self.select_source_match(&state.text, ranges[index].clone());
            }
            return;
        };
        let replacement = self.ui.source_replace_text.get_value();
        let result = replace_ranges(&state.text, &selected, &replacement);
        let caret = selected[0].start + replacement.len();
        let count = selected.len();
        drop(state);
        match result {
            Ok(source) => {
                let changed = self.state.borrow_mut().editor.replace_typst_source(source.clone());
                if let Err(error) = changed { self.source_find_message(&error); return; }
                self.request_source();
                self.ui.typst_editor.set_insertion_point(native_position(&source, caret));
                self.refresh_source_find();
                self.source_find_message(&format!("Replaced {} matches.", count));
                // Replace All can disable the button that owned focus. Keep
                // keyboard commands in the search panel, not the frame root.
                self.ui.source_replace_text.set_focus();
            }
            Err(error) => self.source_find_message(&error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_find_unicode_literal_and_whole_words() {
        let text = "Λέξη λέξη λέξεις 😀 e\u{301} \".*\"\nλέξη";
        let report = matches(text, "λέξη", SearchOptions { whole_word: true, ..Default::default() }).unwrap();
        assert_eq!(report.matches.len(), 3);
        let ranges: Vec<_> = report.matches.iter().map(|m| m.range.clone()).collect();
        assert_eq!(replace_ranges(text, &ranges, "$1\\\"").unwrap(), "$1\\\" $1\\\" λέξεις 😀 e\u{301} \".*\"\n$1\\\"");
        assert_eq!(matches(text, ".*", Default::default()).unwrap().matches.len(), 1);
        assert_eq!(matches(text, "λέξη", SearchOptions { match_case: true, ..Default::default() }).unwrap().matches.len(), 2);
        for (byte, _) in text.char_indices().chain(std::iter::once((text.len(), '\0'))) {
            for (utf16, crlf) in [(false, false), (true, false), (true, true)] {
                assert_eq!(byte_offset(text, position(text, byte, utf16, crlf), utf16, crlf), byte);
            }
        }
    }
    #[test]
    fn source_find_navigation_wraps_and_empty_replacement_deletes() {
        let ranges = vec![0..2, 5..7];
        assert_eq!(next_match(&ranges, 0..0, false), Some(0));
        assert_eq!(next_match(&ranges, 0..2, false), Some(1));
        assert_eq!(next_match(&ranges, 5..7, false), Some(0));
        assert_eq!(next_match(&ranges, 0..2, true), Some(1));
        assert_eq!(next_match(&ranges, 5..7, true), Some(0));
        assert_eq!(next_match(&[], 0..0, false), None);
        assert_eq!(replace_ranges("ab---ab", &ranges, "").unwrap(), "---");
    }
}
