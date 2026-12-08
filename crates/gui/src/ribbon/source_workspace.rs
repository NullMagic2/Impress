//! Editable, document-owned Typst drafts and debounced read-only source previews.
use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};
type Key = (u64, u64);
#[derive(Default)]
pub(super) struct Workspace {
    seen: Option<Key>,
    pub(super) compiled_revision: Option<Key>,
    pub(super) inspected_revision: Option<Key>,
    pub(super) inspected_selection: Option<(i64,i64)>,
    pub(super) picked: Option<(usize,usize)>,
    pub(super) formatted: Vec<Vec<typst_engine::SourceText>>,
    pub(super) format: Option<FormattingSummary>,
    pub(super) text: String,
    spacing_pending: bool,
    preview: bool,
    highlight_due: Option<Instant>,
    generating: Option<Receiver<(Key, String)>>,
    compiling: Option<Receiver<(Key, Result<Vec<typst_engine::SourcePreviewPage>, String>)>>,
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
    pub fn document_changed(&mut self) {
        self.seen = None;
        self.compiled_revision=None;self.inspected_revision=None;self.inspected_selection=None;
        self.picked=None;self.formatted.clear();self.format=None;
        self.text.clear();
        self.spacing_pending = false;
        self.preview = false;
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
        self.source_reader.on_text_pick(move |page,point| {if let Some(r)=weak.upgrade(){r.source_pick(page,point);}});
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
        let weak = Rc::downgrade(self);
        self.ui.typst_editor.on_text_updated(move |_| {
            let Some(r) = weak.upgrade() else {
                return;
            };
            if r.syncing.get() {
                return;
            }
            let value = r.ui.typst_editor.get_value();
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
            w.text = value;
            // GTK can still own text-buffer iterators in this notification.
            // Restore missing rules from the next poll, after the edit ends.
            w.spacing_pending = true;
            w.highlight_due = Some(Instant::now() + Duration::from_millis(180));
            if w.auto {
                w.due = Some(Instant::now() + Duration::from_millis(700));
            }
            drop(w);
            r.ui.source_caption
                .set_label(&crate::i18n::text("Typst source"));
            r.update_source_visibility();
            r.source_find_changed();
        });
        let weak = Rc::downgrade(self);
        self.ui.typst_editor.on_key_down(move |event| {
            if let Some(r) = weak.upgrade() {
                if let WindowEventData::Keyboard(key) = &event {
                    if key.get_key_code() == Some(WXK_ESCAPE) && background_io::cancel_close(&mut r.state.borrow_mut()) {
                        event.skip(false);return;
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
    fn request_source_close(&self) {
        let mut s = self.state.borrow_mut();
        s.documents.request = Some(documents::Request::Close(s.documents.active_id()));
    }
    pub(super) fn source_clipboard(&self, command: AppCommand) {
        if !self.ui.source_panel.is_shown() && matches!(command,AppCommand::Cut|AppCommand::Paste|AppCommand::SelectAll) {self.set_view(ViewMode::Split);}
        let control = self.ui.typst_editor;
        match command {
            AppCommand::SelectAll => control.select_all(),
            AppCommand::Copy | AppCommand::Cut => {
                let selected = control.get_string_selection();
                if !selected.is_empty()
                    && Clipboard::get().set_text(&selected)
                    && matches!(command, AppCommand::Cut)
                {
                    let (start, end) = control.get_selection();
                    control.replace(start, end, "");
                }
            }
            AppCommand::Paste => {
                if let Some(text) = Clipboard::get().get_text() {
                    control.write_text(&text);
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
                Clipboard::get().set_text(&self.ui.typst_editor.get_value());
            }
            return;
        }
        let draft = self.state.borrow().editor.document.typst_source.clone();
        if let Some(source) = draft {
            self.show_source(key, &source);
            if self.source_workspace.borrow().auto {
                self.source_workspace.borrow_mut().due =
                    Some(Instant::now() + Duration::from_millis(700));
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
        let position = self.ui.typst_editor.get_insertion_point();
        self.source_workspace.borrow_mut().text = source.to_owned();
        self.ui.typst_editor.set_editable(true);
        self.syncing.set(true);
        typst_highlight::show(self.ui.typst_editor, source);
        self.syncing.set(false);
        self.ui
            .typst_editor
            .set_insertion_point(position.min(self.ui.typst_editor.get_last_position()));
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
            w.preview = true;
            w.due = Some(Instant::now());
        }
        if self.mode.get() != ViewMode::Split {
            self.set_view(ViewMode::Split);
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
        w.preview = false;
        drop(w);
        self.request_source();
        self.update_source_visibility();
        Ok(())
    }
    pub(super) fn update_source_visibility(&self) {
        let preview = self.mode.get() == ViewMode::Split
            && (self.source_is_edited() || self.source_workspace.borrow().preview);
        let canvas =
            self.mode.get() != ViewMode::Typst && !preview && !self.ui.original_panel.is_shown();
        if self.ui.typst_preview_panel.is_shown() != preview
            || self.ui.canvas_container.is_shown() != canvas
        {
            self.ui.typst_preview_panel.show(preview);
            self.ui.canvas_container.show(canvas);
            self.apply_split();
            self.ui.workspace_panel.layout();
        }
    }
    pub(super) fn poll_source(&self) {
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
        match compiled {
            Some(Ok((expected, result))) => {
                self.source_workspace.borrow_mut().compiling = None;
                if expected == key {
                    match result {
                        Ok(pages) => {
                            { let mut w=self.source_workspace.borrow_mut();
                              w.formatted=pages.iter().map(|p|p.text.clone()).collect();w.compiled_revision=Some(expected);
                              w.inspected_revision=None;w.picked=None; }
                            let scene = VectorDocument {
                                pages: pages
                                    .iter()
                                    .map(|p| render::VectorPage::new(p.size))
                                    .collect(),
                                ..Default::default()
                            };
                            self.source_reader.show_svg_document(
                                Arc::new(scene),
                                pages.into_iter().map(|p| p.svg).collect(),
                            );
                            self.ui
                                .typst_preview_caption
                                .set_label(&crate::i18n::text("Typst preview"));
                            if self.ui.typst_diagnostics.is_shown() {
                                self.ui.typst_diagnostics.hide();
                                self.ui.source_panel.layout();
                            }
                        }
                        Err(error) => {
                            self.ui
                                .typst_preview_caption
                                .set_label(&crate::i18n::text("Typst source has errors"));
                            self.ui.typst_diagnostics.change_value(&error);
                            if !self.ui.typst_diagnostics.is_shown() {
                                self.ui.typst_diagnostics.show(true);
                                self.ui.source_panel.layout();
                            }
                        }
                    }
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.source_workspace.borrow_mut().compiling = None;
            }
            _ => {}
        }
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
            let source = self.ui.typst_editor.get_value();
            let (tx, rx) = mpsc::channel();
            self.source_workspace.borrow_mut().compiling = Some(rx);
            self.ui
                .typst_preview_caption
                .set_label(&crate::i18n::text("Compiling Typst source…"));
            let root = self
                .state
                .borrow()
                .current_path
                .as_ref()
                .and_then(|path| path.parent())
                .map(std::path::Path::to_owned);
            std::thread::spawn(move || {
                let result = typst_engine::TypstTypesetter::new()
                    .compile_source_preview(&source, root.as_deref())
                    .map_err(|e| e.to_string());
                let _ = tx.send((key, result));
            });
        }
        self.update_source_visibility();
        if self.ui.typst_editor.has_focus() {
            let selection=self.ui.typst_editor.get_selection();
            let mut w=self.source_workspace.borrow_mut();
            if w.inspected_selection!=Some(selection){w.picked=None;}
        }
        self.poll_source_format();
    }

    fn restore_source_spacing(&self) {
        if !std::mem::take(&mut self.source_workspace.borrow_mut().spacing_pending) { return; }
        let value = self.ui.typst_editor.get_value();
        let update = format_typst::preserve_generated_spacing(&value, &self.state.borrow().editor.document);
        let Some(update) = update else { return; };
        let (start, end) = self.ui.typst_editor.get_selection();
        let mapped = |position| source_find::native_position(&update.source,
            update.map_byte_offset(source_find::native_byte(&value, position)));
        let selection = (mapped(start), mapped(end));
        let result = self.state.borrow_mut().editor.set_typst_source(Some(update.source.clone()));
        if let Err(error) = result {
            self.state.borrow_mut().action_status = Some(error); return;
        }
        self.syncing.set(true);
        self.ui.typst_editor.change_value(&update.source);
        self.ui.typst_editor.set_selection(selection.0, selection.1);
        self.syncing.set(false);
        let key = self.source_key();
        let mut workspace = self.source_workspace.borrow_mut();
        workspace.seen = Some(key);
        workspace.text = update.source;
        workspace.picked = None; workspace.inspected_revision = None;
        workspace.highlight_due = Some(Instant::now());
        if workspace.auto { workspace.due = Some(Instant::now() + Duration::from_millis(700)); }
        drop(workspace);
        self.source_find_changed();
    }
}
