//! Editable Typst drafts shared by the source and rendered paper input panes.
use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::ops::Range;
type Key = (u64, u64);
/// How long typing must pause before a compile error is reported.
const ERROR_PAUSE: Duration = Duration::from_millis(700);
/// The revision compiled, the session to reuse, the result, and the exact
/// source text it was compiled from.
type CompileResult = (Key, typst_engine::SourcePreviewSession, Result<Vec<typst_engine::SourcePreviewPage>, String>, String);

/// The changed ranges in two versions of a source buffer. Keeping shared
/// suffixes lets the old preview still follow the caret during a compile.
pub(super) fn changed_ranges(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let start = old.chars().zip(new.chars()).take_while(|(a,b)| a == b).map(|(c,_)| c.len_utf8()).sum();
    let suffix: usize = old[start..].chars().rev().zip(new[start..].chars().rev())
        .take_while(|(a,b)| a == b).map(|(c,_)| c.len_utf8()).sum();
    (start..old.len()-suffix, start..new.len()-suffix)
}

pub(super) fn map_source_byte(from: &str, to: &str, byte: usize) -> usize {
    let (before, after) = changed_ranges(from, to);
    if byte < before.start { byte }
    else if byte >= before.end { after.end + byte - before.end }
    else { after.start }
}
#[derive(Default)]
pub(super) struct Workspace {
    seen: Option<Key>,
    pub(super) compiled_revision: Option<Key>,
    pub(super) inspected_revision: Option<Key>,
    pub(super) inspected_selection: Option<(i64,i64)>,
    pub(super) picked: Option<(usize,typst_engine::SourceCaret)>,
    pub(super) source_click_pending: bool,
    pub(super) preview_active: bool,
    /// Typing in the document pane shows its result there first: the code
    /// pane keeps the previous text until that compile has been shown.
    pub(super) code_behind: bool,
    /// When the source was last typed into, and a compile error for that
    /// text held back until typing pauses.
    last_edit: Option<Instant>,
    held_error: Option<(Key, String)>,
    pub(super) formatted: Vec<Vec<typst_engine::SourceText>>,
    pub(super) carets: Vec<Vec<typst_engine::SourceCaret>>,
    pub(super) links: Vec<Vec<typst_engine::SourceLink>>,
    pub(super) rendered_source: String,
    pub(super) format: Option<FormattingSummary>,
    pub(super) text: String,
    spacing_pending: bool,
    highlight_due: Option<Instant>,
    generating: Option<Receiver<(Key, String)>>,
    compiling: Option<Receiver<CompileResult>>,
    compiler: Option<typst_engine::SourcePreviewSession>,
    due: Option<Instant>,
    pub(super) auto: bool,
}
impl Workspace {
    pub fn new() -> Self {
        Self {
            auto: true,
            ..Default::default()
        }
    }
    pub(super) fn fonts_changed(&mut self) {
        self.compiler = None;
        self.compiling = None;
        if !self.text.is_empty() { self.due = Some(Instant::now()); }
    }
    pub fn document_changed(&mut self) {
        self.seen = None;
        self.compiled_revision=None;self.inspected_revision=None;self.inspected_selection=None;
        self.picked=None;self.formatted.clear();self.carets.clear();self.rendered_source.clear();self.format=None;
        self.links.clear();
        self.source_click_pending = false;
        self.text.clear();
        self.spacing_pending = false;
        self.compiler = None;
        self.due = None;
        self.highlight_due = None;
    }
}
impl Ribbon {
    pub(super) fn graphical_editing(&self) -> bool {
        self.mode.get() != ViewMode::Typst && !self.ui.typst_preview_panel.is_shown()
    }
    pub(super) fn source_key(&self) -> Key {
        let s = self.state.borrow();
        (s.documents.epoch, s.editor.revision)
    }
    pub(super) fn source_is_edited(&self) -> bool {
        self.state.borrow().editor.document.typst_source.is_some()
    }
    pub(super) fn bind_source(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.source_reader.on_text_pick(move |page,point,follow| {
            if let Some(r)=weak.upgrade() {
                if !follow || !r.follow_source_link(page, point) { r.source_pick(page, point); }
            }
        });
        let weak = Rc::downgrade(self);
        self.source_reader.on_text_drag(move |anchor, current| {
            if let Some(r) = weak.upgrade() { r.source_drag(anchor, current); }
        });
        let weak=Rc::downgrade(self);
        self.ui.typst_preview_surface.on_key_down(move |event| {
            if let (Some(r),WindowEventData::Keyboard(key))=(weak.upgrade(),&event) {
                if key.get_key_code() == Some(WXK_ESCAPE) && background_io::cancel_close(&mut r.state.borrow_mut()) {
                    event.skip(false);return;
                }
                if crate::shortcuts::letter(key) == Some('W') && !key.shift_down() {
                    r.request_source_close();event.skip(false);return;
                }
                let action=match crate::shortcuts::letter(key) {
                    Some('S')=>Some(if key.shift_down(){Action::SaveAs}else{Action::Save}),
                    Some('F')=>Some(Action::SourceFind(false)),Some('H')=>Some(Action::SourceFind(true)),
                    Some('Z')=>Some(Action::Editor(if key.shift_down(){AppCommand::Redo}else{AppCommand::Undo})),
                    Some('Y')=>Some(Action::Editor(AppCommand::Redo)),_=>None,
                };
                if let Some(action)=action{event.skip(false);r.run(action);return;}
            }
            event.skip(true);
        });
        for control in [self.ui.typst_editor, self.source_reader.input()] {
            let weak = Rc::downgrade(self);
            control.on_set_focus(move |event| {
                if let Some(r) = weak.upgrade() {
                    if control.get_handle() == r.ui.typst_editor.get_handle() { r.catch_up_code_editor(); }
                    {
                        let mut workspace = r.source_workspace.borrow_mut();
                        workspace.preview_active = control.get_handle() != r.ui.typst_editor.get_handle();
                        workspace.inspected_revision = None;
                        // A pane switch is not a keyboard caret movement.
                        // GTK may focus the input on mouse-down, before the
                        // paper's mouse-up handler has placed the new caret.
                        workspace.inspected_selection = None;
                        workspace.picked = None;
                    }
                    // Enabled ribbon groups follow the focused pane even when
                    // the summarised format is the same on both sides.
                    r.last_key.borrow_mut().take();
                    r.poll_source_format();
                }
                event.skip(true);
            });
            let weak = Rc::downgrade(self);
            control.on_text_updated(move |_| {
                let Some(r) = weak.upgrade() else {
                    return;
                };
                if r.syncing.get() {
                    return;
                }
                let value = control.get_value();
                if r.source_workspace.borrow().text == value {
                    return;
                }
                let result = {
                    let mut s = r.state.borrow_mut();
                    s.editor.set_typst_source(Some(value.clone()))
                };
                if let Err(error) = result {
                    r.state.borrow_mut().action_status = Some(error);
                    return;
                }
                let key = r.source_key();
                let mut w = r.source_workspace.borrow_mut();
                w.seen = Some(key);
                w.picked=None;w.inspected_revision=None;
                w.text = value.clone();
                // GTK can still own text-buffer iterators in this notification.
                // Restore missing rules from the next poll, after the edit ends.
                w.spacing_pending = true;
                // The pane being typed in updates first, and the other one
                // follows as soon as it can. Typed code shows at once, then
                // the page compiles straight away. In the document pane the
                // page is the first update, so the code pane waits for it.
                let preview_first = w.auto && control.get_handle() != r.ui.typst_editor.get_handle()
                    && r.ui.typst_preview_panel.is_shown();
                w.code_behind = preview_first;
                w.last_edit = Some(Instant::now());
                if !preview_first { w.highlight_due = Some(Instant::now() + Duration::from_millis(180)); }
                if w.auto { w.due = Some(Instant::now()); }
                drop(w);
                r.sync_source_inputs(&value, control, control.get_selection());
                typst_highlight::pause();
                r.update_source_visibility();
                r.source_find_changed();
            });
            let weak = Rc::downgrade(self);
            control.on_char(move |event| {
                // Typing over a selection on the page that crosses paragraphs
                // or styles merges them instead of cutting through brackets.
                if let (Some(r), WindowEventData::Keyboard(key)) = (weak.upgrade(), &event) {
                    let ch = key.get_unicode_key().and_then(|code| char::from_u32(code as u32));
                    let (a, b) = control.get_selection();
                    if let Some(ch) = ch.filter(|c| !c.is_control() && a != b && !key.cmd_down()
                        && control.get_handle() != r.ui.typst_editor.get_handle())
                    {
                        r.source_replace_selection(control, &ch.to_string());
                        event.skip(false);
                        return;
                    }
                }
                event.skip(true);
            });
            let weak = Rc::downgrade(self);
            control.on_key_down(move |event| {
                if let Some(r) = weak.upgrade() {
                    if let WindowEventData::Keyboard(key) = &event {
                        if key.get_key_code() == Some(WXK_ESCAPE) && background_io::cancel_close(&mut r.state.borrow_mut()) {
                            event.skip(false);return;
                        }
                        // Enter on the page starts a new paragraph there, as in
                        // Word; Shift+Enter breaks the line. A newline alone
                        // is only a space in Typst markup.
                        let enter = matches!(key.get_key_code(), Some(WXK_RETURN | WXK_NUMPAD_ENTER));
                        let page = control.get_handle() != r.ui.typst_editor.get_handle();
                        if enter && page && !key.cmd_down() && !key.alt_down() {
                            event.skip(false);
                            r.source_enter(control, key.shift_down());
                            return;
                        }
                        // Backspace and Delete on the page join paragraphs and
                        // never remove a bracket or a `*` from the source.
                        let delete = match key.get_key_code() { Some(WXK_BACK) => Some(true), Some(WXK_DELETE) => Some(false), _ => None };
                        if let Some(back) = delete.filter(|_| page && !key.cmd_down() && !key.alt_down()) {
                            if r.source_delete(control, back) { event.skip(false); return; }
                        }
                        let letter = crate::shortcuts::letter(key);
                        if letter == Some('W') && !key.shift_down() {
                            r.request_source_close();event.skip(false);return;
                        }
                        if matches!(letter, Some('F' | 'H')) {
                            event.skip(false);
                            r.open_source_find(letter == Some('H'));
                            return;
                        }
                        let clipboard = match letter {
                            Some('A') => Some(AppCommand::SelectAll),
                            Some('C') => Some(AppCommand::Copy),
                            Some('X') => Some(AppCommand::Cut),
                            Some('V') => Some(AppCommand::Paste),
                            _ => None,
                        };
                        if let Some(command) = clipboard {
                            event.skip(false);
                            r.source_clipboard(command);
                            return;
                        }
                        let action = match letter {
                            Some('S') => Some(if key.shift_down() {
                                Action::SaveAs
                            } else {
                                Action::Save
                            }),
                            Some('Z') => Some(Action::Editor(if key.shift_down() {
                                AppCommand::Redo
                            } else {
                                AppCommand::Undo
                            })),
                            Some('Y') => Some(Action::Editor(AppCommand::Redo)),
                            Some('B') if key.shift_down() => Some(Action::CompileSource),
                            _ => None,
                        };
                        if let Some(action) = action {
                            event.skip(false);
                            r.run(action);
                            return;
                        }
                    }
                }
                event.skip(true);
            });
        }
    }
    pub(super) fn source_control(&self) -> TextCtrl {
        if self.source_workspace.borrow().preview_active && self.ui.typst_preview_panel.is_shown() {
            self.source_reader.input()
        } else { self.ui.typst_editor }
    }
    fn sync_source_inputs(&self, text: &str, owner: TextCtrl, selection: (i64, i64)) {
        self.syncing.set(true);
        let behind = self.source_workspace.borrow().code_behind;
        for control in [self.ui.typst_editor, self.source_reader.input()] {
            if behind && control.get_handle() == self.ui.typst_editor.get_handle() { continue; }
            let old = control.get_value();
            let owns_selection = control.get_handle() == owner.get_handle();
            if old != text {
                // Share document changes, but keep each pane's selection.
                // Clicking the paper must never move the inactive code caret.
                let previous = control.get_selection();
                let mapped = |position| source_find::native_position(text,
                    map_source_byte(&old, text, source_find::native_byte(&old, position)));
                let preserved = (mapped(previous.0), mapped(previous.1));
                let (before, after) = changed_ranges(&old, text);
                control.replace(source_find::native_position(&old, before.start),
                    source_find::native_position(&old, before.end), &text[after]);
                let next = if owns_selection { selection } else { preserved };
                control.set_selection(next.0, next.1);
            } else if owns_selection && control.get_selection() != selection {
                control.set_selection(selection.0, selection.1);
            }
        }
        self.syncing.set(false);
    }
    fn request_source_close(&self) {
        let mut s = self.state.borrow_mut();
        s.documents.request = Some(documents::Request::Close(s.documents.active_id()));
    }
    /// Enter (or Shift+Enter) typed on the page: a paragraph or line break
    /// in the source at the page's caret, replacing any selection.
    fn source_enter(&self, control: TextCtrl, line: bool) {
        let (text, start, end) = self.page_selection(control);
        let edit = if line { format_typst::line_break(start, end) } else { format_typst::paragraph_break(&text, start, end) };
        self.apply_page_edit(control, &text, &edit);
    }
    /// Backspace or Delete on the page; false leaves it to the control.
    fn source_delete(&self, control: TextCtrl, back: bool) -> bool {
        let (text, start, end) = self.page_selection(control);
        let edit = if back { format_typst::backspace(&text, start, end) } else { format_typst::delete_forward(&text, start, end) };
        let Some(edit) = edit else { return false; };
        self.apply_page_edit(control, &text, &edit);
        true
    }
    fn source_replace_selection(&self, control: TextCtrl, replacement: &str) {
        let (text, start, end) = self.page_selection(control);
        self.apply_page_edit(control, &text, &format_typst::replace_range(&text, start, end, replacement));
    }
    /// The source and the page control's selection, in source bytes.
    fn page_selection(&self, control: TextCtrl) -> (String, usize, usize) {
        let text = self.source_workspace.borrow().text.clone();
        let (a, b) = control.get_selection();
        let (start, end) = (source_find::native_byte(&text, a), source_find::native_byte(&text, b));
        (text, start.min(end), start.max(end))
    }
    fn apply_page_edit(&self, control: TextCtrl, text: &str, edit: &format_typst::SourceEdit) {
        if edit.start != edit.end || !edit.text.is_empty() {
            control.replace(source_find::native_position(text, edit.start),
                source_find::native_position(text, edit.end), &edit.text);
        }
        let updated = edit.apply(text);
        let caret = source_find::native_position(&updated, edit.caret.min(updated.len()));
        control.set_selection(caret, caret);
        control.show_position(caret);
    }
    /// A ribbon edit on the source side of Split view: applied to the side
    /// in use, keeping the formatted text selected.
    fn source_formatting(&self, make: impl FnOnce(&str, usize, usize) -> Option<format_typst::FormatEdit>) {
        let control = self.source_control();
        let (text, start, end) = self.page_selection(control);
        let Some(change) = make(&text, start, end) else { return; };
        let edit = &change.edit;
        control.replace(source_find::native_position(&text, edit.start),
            source_find::native_position(&text, edit.end), &edit.text);
        let updated = edit.apply(&text);
        let at = |byte: usize| source_find::native_position(&updated, byte.min(updated.len()));
        control.set_selection(at(change.selection.start), at(change.selection.end));
        control.set_focus();
        self.last_key.borrow_mut().take();
    }
    /// Character formatting from the ribbon, written into the source.
    pub(super) fn source_character(&self, props: &CharacterProperties) {
        use format_typst::CharFormat;
        let quoted = |value: &str| format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""));
        let mut formats = Vec::new();
        if let Some(family) = props.font_family.as_deref().filter(|f| !f.trim().is_empty()) {
            formats.push(CharFormat::Text { key: "font", value: quoted(family.trim()) });
        }
        if let Some(size) = props.font_size_pt.filter(|s| s.is_finite() && *s > 0.0) {
            formats.push(CharFormat::Text { key: "size", value: format!("{}pt", (size * 100.0).round() / 100.0) });
        }
        if let Some(bold) = props.bold {
            formats.push(CharFormat::Text { key: "weight", value: if bold { "\"bold\"" } else { "\"regular\"" }.into() });
        }
        if let Some(italic) = props.italic {
            formats.push(CharFormat::Text { key: "style", value: if italic { "\"italic\"" } else { "\"normal\"" }.into() });
        }
        if let Some(underline) = props.underline { formats.push(CharFormat::Line { func: "underline", on: underline }); }
        if let Some(colour) = props.color.as_deref().and_then(styles::hex_colour) {
            formats.push(CharFormat::Text { key: "fill", value: format!("rgb(\"#{:02x}{:02x}{:02x}\")", colour.r, colour.g, colour.b) });
        }
        if let Some(highlight) = props.highlight.as_deref() {
            let fill = styles::hex_colour(highlight).map(|c| format!("rgb(\"#{:02x}{:02x}{:02x}\")", c.r, c.g, c.b));
            formats.push(CharFormat::Highlight(fill));
        }
        for format in formats {
            self.source_formatting(|text, start, end| format_typst::format_characters(text, start, end, &format));
        }
    }
    /// Bold, Italic and Underline on the source: on unless all of the
    /// selection already has it.
    pub(super) fn source_toggle(&self, command: AppCommand) {
        let Some(format) = self.source_format() else { return; };
        let c = &format.character;
        let props = match command {
            AppCommand::Bold => CharacterProperties { bold: Some(c.bold != Some(true)), ..Default::default() },
            AppCommand::Italic => CharacterProperties { italic: Some(c.italic != Some(true)), ..Default::default() },
            AppCommand::Underline => CharacterProperties { underline: Some(c.underline != Some(true)), ..Default::default() },
            _ => return,
        };
        self.source_character(&props);
    }
    pub(super) fn source_align(&self, alignment: ParagraphAlignment) {
        let align = match alignment {
            ParagraphAlignment::Left => format_typst::SourceAlign::Left,
            ParagraphAlignment::Center => format_typst::SourceAlign::Center,
            ParagraphAlignment::Right => format_typst::SourceAlign::Right,
            ParagraphAlignment::Justify => format_typst::SourceAlign::Justify,
        };
        self.source_formatting(|text, start, end| format_typst::align_paragraphs(text, start, end, align));
    }
    /// After page setup changes in Split view, the source's page rule
    /// follows the document's page size and margins.
    pub(super) fn sync_source_page(&self) {
        if self.graphical_editing() { return; }
        let Some(p) = self.state.borrow().editor.section_properties_at_caret() else { return; };
        let page = format_typst::PageSetup { width_mm: p.page_width_mm, height_mm: p.page_height_mm,
            left_mm: p.margin_left_mm, right_mm: p.margin_right_mm, top_mm: p.margin_top_mm, bottom_mm: p.margin_bottom_mm };
        self.source_formatting(|text, start, end| format_typst::set_page(text, page, start..end));
    }
    pub(super) fn source_clipboard(&self, command: AppCommand) {
        if !self.ui.source_panel.is_shown() && matches!(command,AppCommand::Cut|AppCommand::Paste|AppCommand::SelectAll) {self.set_view(ViewMode::Split);}
        let control = self.source_control();
        match command {
            AppCommand::SelectAll => control.select_all(),
            AppCommand::Copy | AppCommand::Cut => {
                let selected = control.get_string_selection();
                if !selected.is_empty()
                    && Clipboard::get().set_text(&selected)
                    && matches!(command, AppCommand::Cut)
                {
                    if control.get_handle() == self.ui.typst_editor.get_handle() {
                        let (start, end) = control.get_selection();
                        control.replace(start, end, "");
                    } else { self.source_replace_selection(control, ""); }
                }
            }
            AppCommand::Paste => {
                if let Some(text) = Clipboard::get().get_text() {
                    let (start, end) = control.get_selection();
                    let prepared = {
                        let w = self.source_workspace.borrow();
                        let start = source_find::native_byte(&w.text, start);
                        let end = source_find::native_byte(&w.text, end);
                        typst_engine::prepare_link_paste(&w.text, start..end, &text)
                    };
                    let pasted = prepared.as_deref().unwrap_or(&text);
                    if start != end && control.get_handle() != self.ui.typst_editor.get_handle() {
                        self.source_replace_selection(control, pasted);
                    } else { control.write_text(pasted); }
                    control.show_position(control.get_insertion_point());
                    self.source_workspace.borrow_mut().source_click_pending = true;
                }
            }
            _ => {}
        }
        control.set_focus();
    }
    pub(super) fn request_source(&self) {
        // Update the native code control only while its window is visible.
        if !self.ui.main_frame.is_shown() {
            return;
        }
        let key = self.source_key();
        if self.source_workspace.borrow().seen == Some(key) {
            if self.source_copy_pending.replace(false) {
                Clipboard::get().set_text(&self.source_workspace.borrow().text);
            }
            return;
        }
        let draft = self.state.borrow().editor.document.typst_source.clone();
        if let Some(source) = draft {
            self.show_source(key, &source);
            if self.source_workspace.borrow().auto {
                self.source_workspace.borrow_mut().due = Some(Instant::now());
            }
            return;
        }
        if self.source_workspace.borrow().generating.is_some() {
            return;
        }
        let document = crate::document_snapshot(&mut self.state.borrow_mut());
        let (tx, rx) = mpsc::channel();
        self.source_workspace.borrow_mut().generating = Some(rx);
        self.ui.typst_editor.set_editable(false);
        self.ui
            .source_caption
            .set_label(&crate::i18n::text("Generating Typst source…"));
        std::thread::spawn(move || {
            let source = format_typst::export_structured(&document);
            let _ = tx.send((key, source));
        });
    }
    fn show_source(&self, key: Key, source: &str) {
        let control = self.source_control();
        let selection = control.get_selection();
        self.source_workspace.borrow_mut().text = source.to_owned();
        self.ui.typst_editor.set_editable(true);
        let limit = source_find::native_position(source, source.len());
        self.sync_source_inputs(source, control, (selection.0.min(limit), selection.1.min(limit)));
        typst_highlight::highlight(self.ui.typst_editor, source);
        self.source_workspace.borrow_mut().seen = Some(key);
        self.source_find_changed();
        self.ui
            .source_caption
            .set_label(&crate::i18n::text("Typst source"));
    }
    pub(super) fn compile_source(&self) {
        self.request_source();
        {
            let mut w = self.source_workspace.borrow_mut();
            w.due = Some(Instant::now());
        }
        if self.mode.get() != ViewMode::Split {
            self.set_view(ViewMode::Split);
        }
    }
    pub(super) fn schedule_current_source(&self) {
        let key = self.source_key();
        let mut w = self.source_workspace.borrow_mut();
        if w.compiled_revision != Some(key) && w.due.is_none() {
            w.due = Some(Instant::now());
        }
    }
    pub(super) fn toggle_auto_source(&self) {
        let mut w = self.source_workspace.borrow_mut();
        w.auto = !w.auto;
        w.due = if w.auto { Some(Instant::now()) } else { None };
    }
    pub(super) fn regenerate_source(&self) -> Result<(), String> {
        if self.source_is_edited() {
            let dialog=MessageDialog::builder(&self.ui.main_frame,&crate::i18n::text("Replace edited Typst source with source generated from the graphical document?"),&crate::i18n::text("Regenerate source"))
                .with_style(MessageDialogStyle::YesNo|MessageDialogStyle::IconQuestion).build();
            crate::placement::centre(&dialog);
            if dialog.show_modal() != wxdragon::id::ID_YES {
                return Ok(());
            }
            self.state.borrow_mut().editor.set_typst_source(None)?;
        }
        let mut w = self.source_workspace.borrow_mut();
        w.seen = None;
        drop(w);
        self.request_source();
        if self.mode.get() == ViewMode::Split { self.schedule_current_source(); }
        self.update_source_visibility();
        Ok(())
    }
    pub(super) fn update_source_visibility(&self) {
        // Split is a live Typst preview from the start. The first edit must
        // not replace the graphical surface under the user's caret.
        let preview = self.mode.get() == ViewMode::Split;
        let canvas =
            self.mode.get() != ViewMode::Typst && !preview && !self.ui.original_panel.is_shown();
        if self.ui.typst_preview_panel.is_shown() != preview
            || self.ui.canvas_container.is_shown() != canvas
        {
            let source_focused = self.ui.typst_editor.has_focus();
            self.ui.typst_preview_panel.show(preview);
            self.ui.canvas_container.show(canvas);
            self.apply_split();
            self.ui.workspace_panel.layout();
            if source_focused && self.ui.source_panel.is_shown() && !self.ui.typst_editor.has_focus() {
                self.ui.typst_editor.set_focus();
            }
        }
    }
    pub(super) fn poll_source(&self) {
        if self.ui.typst_preview_panel.is_shown() { self.source_reader.blink_caret(); }
        // Finish the click after native mouse dispatch. GTK can hand focus
        // back to the preview while processing its mouse event.
        // Only the preview's own click is finished here; never take focus
        // back from the code editor the user has since clicked.
        if std::mem::take(&mut self.source_workspace.borrow_mut().source_click_pending)
            && self.source_workspace.borrow().preview_active
            && self.ui.source_panel.is_shown() && self.ui.typst_preview_panel.is_shown()
            && self.ui.typst_preview_surface.has_focus()
        {
            self.source_control().set_focus();
        }
        self.restore_source_spacing();
        let key = self.source_key();
        let highlight = self
            .source_workspace
            .borrow()
            .highlight_due
            .is_some_and(|due| Instant::now() >= due);
        if highlight {
            self.source_workspace.borrow_mut().highlight_due = None;
            typst_highlight::highlight(self.ui.typst_editor, &self.ui.typst_editor.get_value());
        }
        let generated = self
            .source_workspace
            .borrow()
            .generating
            .as_ref()
            .map(|rx| rx.try_recv());
        match generated {
            Some(Ok((expected, source))) => {
                self.source_workspace.borrow_mut().generating = None;
                if expected == key && !self.source_is_edited() {
                    self.show_source(key, &source);
                    if self.mode.get() == ViewMode::Split {
                        self.schedule_current_source();
                    }
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.source_workspace.borrow_mut().generating = None;
            }
            _ => {}
        }
        let compiled = self
            .source_workspace
            .borrow()
            .compiling
            .as_ref()
            .map(|rx| rx.try_recv());
        let compile_finished = matches!(&compiled, Some(Ok(_) | Err(TryRecvError::Disconnected)));
        match compiled {
            Some(Ok((expected, compiler, result, compiled_source))) => {
                {
                    let mut w = self.source_workspace.borrow_mut();
                    w.compiling = None;
                    if expected.0 == key.0 { w.compiler = Some(compiler); }
                }
                // A page compiled from slightly older text of the same document
                // still goes up: during continuous typing every compile is
                // already behind, and dropping them left the page frozen until
                // a pause. Carets and formatting map through `rendered_source`.
                // Errors wait for the current text, so half-typed words never
                // flash a diagnostic.
                let show = match &result { Ok(_) => expected.0 == key.0, Err(_) => expected == key };
                if show {
                    match result {
                        Ok(pages) => {
                            let mut scene = VectorDocument::default();
                            let mut svg = Vec::with_capacity(pages.len());
                            {
                                let mut w=self.source_workspace.borrow_mut();
                                w.formatted.clear();w.carets.clear();w.links.clear();
                                for p in pages {
                                    scene.pages.push(render::VectorPage::new(p.size));
                                    svg.push(p.svg);
                                    w.formatted.push(p.text);
                                    w.carets.push(p.carets);
                                    w.links.push(p.links);
                                }
                                w.compiled_revision=Some(expected);w.rendered_source=compiled_source;
                                w.inspected_revision=None;w.picked=None;w.held_error=None;
                            }
                            self.source_reader.show_svg_document(Arc::new(scene), svg);
                            let label = crate::i18n::text("Typst preview");
                            if self.ui.typst_preview_caption.get_label() != label { self.ui.typst_preview_caption.set_label(&label); }
                            if self.ui.typst_diagnostics.is_shown() {
                                self.ui.typst_diagnostics.hide();
                                self.ui.source_panel.layout();
                            }
                        }
                        Err(error) => {
                            // Half-typed code fails to compile on most keys.
                            // Report an error once typing pauses, not per key.
                            let typing = self.source_workspace.borrow().last_edit
                                .is_some_and(|at| at.elapsed() < ERROR_PAUSE);
                            if typing { self.source_workspace.borrow_mut().held_error = Some((expected, error)); }
                            else { self.show_compile_error(&error); }
                        }
                    }
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.source_workspace.borrow_mut().compiling = None;
            }
            _ => {}
        }
        let held = {
            let mut w = self.source_workspace.borrow_mut();
            if w.held_error.as_ref().is_some_and(|(at, _)| *at != key) { w.held_error = None; }
            let paused = w.last_edit.is_none_or(|at| at.elapsed() >= ERROR_PAUSE);
            if paused { w.held_error.take() } else { None }
        };
        if let Some((_, error)) = held { self.show_compile_error(&error); }
        // The page has been shown, or no compile will show it: now the code.
        if compile_finished { self.catch_up_code_editor(); }
        if self.mode.get() != ViewMode::Graphical || self.source_copy_pending.get() || self.source_is_edited() {
            self.request_source();
        }
        let ready = {
            let w = self.source_workspace.borrow();
            w.generating.is_none()
                && w.compiling.is_none()
                && w.due.is_some_and(|due| Instant::now() >= due)
        };
        if ready {
            self.source_workspace.borrow_mut().due = None;
            let source = self.source_workspace.borrow().text.clone();
            let (tx, rx) = mpsc::channel();
            self.source_workspace.borrow_mut().compiling = Some(rx);
            if self.source_workspace.borrow().compiled_revision.is_none() {
                self.ui.typst_preview_caption.set_label(&crate::i18n::text("Compiling Typst source…"));
            }
            let root = self
                .state
                .borrow()
                .current_path
                .as_ref()
                .and_then(|path| path.parent())
                .map(std::path::Path::to_owned);
            let previous = self.source_workspace.borrow_mut().compiler.take()
                .filter(|compiler| compiler.root() == root.as_deref());
            let pictures = format_typst::preview_files(&self.state.borrow().editor.document);
            std::thread::spawn(move || {
                let mut compiler = previous.unwrap_or_else(|| typst_engine::TypstTypesetter::new().source_preview_session(root.as_deref()));
                compiler.set_files(pictures);
                let result = compiler.compile(&source).map_err(|e| e.to_string());
                let _ = tx.send((key, compiler, result, source));
            });
        }
        self.update_source_visibility();
        self.poll_source_format();
    }

    fn show_compile_error(&self, error: &str) {
        self.ui.typst_preview_caption.set_label(&crate::i18n::text("Typst source has errors"));
        self.ui.typst_diagnostics.change_value(error);
        if !self.ui.typst_diagnostics.is_shown() {
            self.ui.typst_diagnostics.show(true);
            self.ui.source_panel.layout();
        }
    }

    /// Brings the code pane up to the current source after the document
    /// pane's own update, keeping the code pane's caret where it was.
    pub(super) fn catch_up_code_editor(&self) {
        if !std::mem::replace(&mut self.source_workspace.borrow_mut().code_behind, false) { return; }
        let text = self.source_workspace.borrow().text.clone();
        let input = self.source_reader.input();
        self.sync_source_inputs(&text, input, input.get_selection());
        self.source_workspace.borrow_mut().highlight_due = Some(Instant::now());
    }

    fn restore_source_spacing(&self) {
        if !std::mem::take(&mut self.source_workspace.borrow_mut().spacing_pending) { return; }
        let value = self.source_workspace.borrow().text.clone();
        let update = format_typst::preserve_generated_spacing(&value, &self.state.borrow().editor.document);
        let Some(update) = update else { return; };
        let (start, end) = self.source_control().get_selection();
        let mapped = |position| source_find::native_position(&update.source,
            update.map_byte_offset(source_find::native_byte(&value, position)));
        let selection = (mapped(start), mapped(end));
        let result = self.state.borrow_mut().editor.set_typst_source(Some(update.source.clone()));
        if let Err(error) = result {
            self.state.borrow_mut().action_status = Some(error); return;
        }
        typst_highlight::pause();
        self.sync_source_inputs(&update.source, self.source_control(), selection);
        let key = self.source_key();
        let mut workspace = self.source_workspace.borrow_mut();
        workspace.seen = Some(key);
        workspace.text = update.source;
        workspace.picked = None; workspace.inspected_revision = None;
        if !workspace.code_behind { workspace.highlight_due = Some(Instant::now()); }
        if workspace.auto { workspace.due = Some(Instant::now()); }
        drop(workspace);
        self.source_find_changed();
    }
}
