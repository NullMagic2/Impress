//! Native reference/review dialogs. Clone the small dialog model, release the
//! RefCell borrow, then show a modal dialog (wx timers continue during dialogs).
use super::*;
use crate::i18n::text;
use model::{AnchorRange,TextAnchor,inline_text};
use wxdragon::geometry::Point;

const WORD_REVISIONS: i32 = 32_700;
const NATIVE_HISTORY: i32 = 32_701;
const PARAGRAPH_TEXT_CHANGES: i32 = 32_702;
const TRACK_NATIVE: i32 = 32_703;
const TRACK_PARAGRAPHS: i32 = 32_704;

pub(super) struct SpellJob { pub generation:u64, pub revision:u64, pub selection_only:bool, pub dictionary:crate::spelling::Dictionary, pub receiver:Receiver<Result<crate::spelling::Report,String>> }
impl Ribbon {
    pub(super) fn choose_review(&self,title:&str,message:&str,items:&[String])->Option<usize>{
        if items.is_empty(){MessageDialog::builder(&self.ui.main_frame,&crate::i18n::text(&("No entries yet.")),&crate::i18n::text(&(title))).build().show_modal();return None;}
        input_dialog::choice(&self.ui.main_frame, title, message, items)
    }
    pub(super) fn text_review(&self,title:&str,message:&str,initial:&str,multiline:bool)->Option<String>{
        input_dialog::text(&self.ui.main_frame, title, message, initial, multiline)
    }
    pub(super) fn review_info(&self,title:&str,text:&str){MessageDialog::builder(&self.ui.main_frame,&crate::i18n::text(&(text)),&crate::i18n::text(&(title))).build().show_modal();}
    pub(super) fn insert_link(&self) -> Result<(), String> {
        let (has_selection, selected) = {
            let state = self.state.borrow();
            let has_selection = state.editor.selection.as_ref().is_some_and(|selection| !selection.is_collapsed());
            (has_selection, state.editor.selected_text().unwrap_or_default())
        };
        let initial = if selected.contains('\n') { "" } else { &selected };
        let Some((address, display)) = input_dialog::link(&self.ui.main_frame, initial) else { return Ok(()) };
        let address = address.trim();
        let target = self.check_link_address(address)?;
        if has_selection && (display.trim().is_empty() || display == selected) {
            self.edit(|editor| editor.insert_hyperlink(&target))
        } else {
            let label = if display.trim().is_empty() { address } else { &display };
            self.edit(|editor| editor.insert_hyperlink_with_label(&target, label))
        }
    }

    fn check_link_address<'a>(&self, address: &'a str) -> Result<std::borrow::Cow<'a, str>, String> {
        if let Some(name) = address.strip_prefix('#') {
            let exists = {
                let state = self.state.borrow();
                let doc = &state.editor.document;
                doc.review.bookmarks.values().any(|b| b.name == name && b.range.as_ref().is_some_and(|r| model::valid_range(doc, r)))
            };
            if !exists {
                return Err(text("Bookmark not found"));
            }
            Ok(std::borrow::Cow::Borrowed(address))
        } else {
            crate::hyperlinks::entered_web_address(address)
        }
    }

    pub(super) fn edit_link(&self, location: crate::hyperlinks::LinkLocation) {
        let (address, display, epoch) = {
            let state = self.state.borrow();
            let Some(link) = location.resolve(&state.editor.document) else { return; };
            (link.target.clone(), inline_text(&link.content), state.documents.epoch)
        };
        let owner = self.owner.clone();
        input_dialog::edit_link(&self.ui.main_frame, &address, &display, move |address, display| {
            let Some(ribbon) = owner.upgrade() else { return Ok(()); };
            if ribbon.state.borrow().documents.epoch != epoch { return Err("The hyperlink is no longer available.".into()); }
            let address = address.trim();
            let label = if display.trim().is_empty() { address } else { &display };
            let target = ribbon.check_link_address(address)?;
            ribbon.edit(|editor| editor.update_hyperlink(&location.paragraph, &location.link, &target, label))
        });
    }

    pub(super) fn cross_reference(&self) -> Result<(), String> {
        let mut entries = {
            let state = self.state.borrow();
            let doc = &state.editor.document;
            doc.review.bookmarks.values()
                .filter(|b| b.range.as_ref().is_some_and(|r| model::valid_range(doc, r)))
                .map(|b| (b.name.clone(), b.id.clone())).collect::<Vec<_>>()
        };
        if entries.is_empty() {
            self.review_info("Cross-reference", "Add a bookmark to the text you want to reference.");
            return Ok(());
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let names = entries.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        if let Some(index) = self.choose_review("Cross-reference", "Insert the page number for:", &names) {
            self.edit(|editor| editor.insert_page_reference(&entries[index].1))?;
        }
        Ok(())
    }

    pub(super) fn bookmarks(&self)->Result<(),String>{
        let entries=self.state.borrow().editor.document.review.bookmarks.values().cloned().collect::<Vec<_>>();
        let mut items=vec!["Add bookmark at selection…".into()];items.extend(entries.iter().map(|b|format!("{}{}",b.name,if b.range.is_none(){" [unanchored]"}else{""})));
        let Some(index)=self.choose_review("Bookmarks","Choose a bookmark, or add one.",&items)else{return Ok(());};
        if index==0{if let Some(name)=self.text_review("Add bookmark","Name: 1–40 ASCII letters, digits or underscores.","",false){self.edit(|e|e.add_bookmark(&name))?;}return Ok(());}
        let b=&entries[index-1];let actions=["Go to selection".into(),"Delete bookmark".into(),"Insert page reference at current caret".into(),"Attach bookmark to current selection".into()];
        match self.choose_review("Bookmark",&b.name,&actions){Some(0)=>{let range=b.range.as_ref().ok_or("This bookmark no longer has a text anchor")?;self.edit(|e|e.go_to_range(range))?;},Some(1)=>self.edit(|e|e.delete_bookmark(&b.id))?,Some(2)=>self.edit(|e|e.insert_page_reference(&b.id))?,Some(3)=>self.edit(|e|e.reanchor_bookmark(&b.id))?,_=>{}}Ok(())
    }
    pub(super) fn toggle_document_tracking(&self) -> Result<(), String> {
        let (enabled, author) = {
            let state = self.state.borrow();
            let review = &state.editor.document.review;
            let author = if review.author.is_empty() {
                super::comment_notes::author(&state)
            } else {
                review.author.clone()
            };
            (!review.tracking_enabled(), author)
        };
        self.edit(|editor| editor.set_track_changes(enabled, &author))
    }

    pub(super) fn show_review_menu(&self) {
        let (button, tooltip) = if shown_in_hierarchy(&self.ui.track_changes_button) {
            (self.ui.track_changes_button, "Track changes")
        } else {
            (self.ui.changes_button, "Text changes")
        };
        let (native, paragraphs) = {
            let state = self.state.borrow();
            let review = &state.editor.document.review;
            (review.track_history, review.track_text)
        };
        let mut menu = Menu::builder()
            .append_check_item(TRACK_NATIVE, &text("Track all edits in Impress"), "")
            .append_check_item(TRACK_PARAGRAPHS, &text("Track paragraph text for DOCX"), "")
            .append_separator()
            .append_item(WORD_REVISIONS, &text("Word revisions…"), "")
            .append_item(NATIVE_HISTORY, &text("Chronological native history (all edit kinds)…"), "")
            .append_item(PARAGRAPH_TEXT_CHANGES, &text("DOCX-compatible net paragraph-text changes…"), "")
            .build();
        menu.check_item(TRACK_NATIVE, native);
        menu.check_item(TRACK_PARAGRAPHS, paragraphs);
        let anchor = crate::gtk_native::to_screen(&button, Point::new(0, button.get_size().height));
        button.set_tooltip("");
        self.ui.main_frame.popup_menu(&mut menu, Some(anchor));
        button.set_tooltip(&text(tooltip));
    }

    pub(super) fn handle_review_menu(&self, id: i32) -> bool {
        let result = match id {
            WORD_REVISIONS => self.word_revisions(),
            NATIVE_HISTORY => self.native_history(),
            PARAGRAPH_TEXT_CHANGES => self.paragraph_text_changes(),
            TRACK_NATIVE => self.toggle_tracking(true),
            TRACK_PARAGRAPHS => self.toggle_tracking(false),
            _ => return false,
        };
        if let Err(error) = result {
            self.state.borrow_mut().action_status = Some(error);
        }
        self.focus_document();
        true
    }

    fn toggle_tracking(&self, native: bool) -> Result<(), String> {
        let (enabled, author) = {
            let state = self.state.borrow();
            let review = &state.editor.document.review;
            (!(if native { review.track_history } else { review.track_text }), review.author.clone())
        };
        let author = if enabled && author.is_empty() {
            let Some(author) = self.text_review("Revision author", "Author name:", "", false) else { return Ok(()) };
            author
        } else {
            author
        };
        self.edit(|editor| if native {
            editor.set_revision_history(enabled, &author)
        } else {
            editor.set_text_tracking(enabled, &author)
        })
    }

    fn paragraph_text_changes(&self)->Result<(),String>{
        let (review,current)={let state=self.state.borrow();(state.editor.document.review.clone(),model::document_paragraphs(&state.editor.document).iter().map(|p|(p.id.clone(),inline_text(&p.content))).collect::<std::collections::BTreeMap<_,_>>())};
        let revisions=review.revisions.values().collect::<Vec<_>>();
        let mut items=vec![if review.track_text{"Turn OFF paragraph-text tracking".into()}else{"Turn ON paragraph-text tracking…".into()}];
        items.extend(revisions.iter().map(|r|format!("{}: {}",r.author,current.get(&r.paragraph).map(|s|preview(s)).unwrap_or_else(||"[paragraph removed]".into()))));
        let Some(index)=self.choose_review("Text changes","Tracks original/final text per paragraph, not formatting, moves or structural changes. Unsupported structural edits are blocked while tracking is on.",&items)else{return Ok(());};
        if index==0{let author=if review.track_text{review.author.clone()}else{let Some(author)=self.text_review("Track text changes","Author name:",&review.author,false)else{return Ok(());};author};self.edit(|e|e.set_text_tracking(!review.track_text,&author))?;return Ok(());}
        let r=revisions[index-1];let detail=format!("Author: {}\nDate: {}\n\nOriginal:\n{}\n\nCurrent:\n{}",r.author,r.date.as_deref().unwrap_or("Not recorded"),inline_text(&r.before.content),current.get(&r.paragraph).map(String::as_str).unwrap_or("[paragraph removed]"));
        let actions=["Go to paragraph".into(),"Accept current text / discard original".into(),"Reject and restore original text".into(),"Review individual text changes…".into()];
        match self.choose_review("Text revision",&detail,&actions){Some(0)=>self.edit(|e|e.go_to_range(&AnchorRange{start:TextAnchor{paragraph:r.paragraph.clone(),offset:0},end:TextAnchor{paragraph:r.paragraph.clone(),offset:0}}))?,Some(1)=>self.edit(|e|e.resolve_revision(&r.id,true))?,Some(2)=>self.edit(|e|e.resolve_revision(&r.id,false))?,Some(3)=>self.review_text_changes(&r.id)?,_=>{}}Ok(())
    }
    fn word_revisions(&self)->Result<(),String>{
        let mut changes=self.state.borrow().editor.document.review.tracked_changes.values().filter(|change|change.status==model::RevisionStatus::Pending).cloned().collect::<Vec<_>>();
        changes.sort_by_key(|change|change.order);
        let items=changes.iter().map(|change|format!("{} · {} · {}",crate::i18n::text(change.label()),change.author,change.date.as_deref().unwrap_or(""))).collect::<Vec<_>>();
        let Some(index)=self.choose_review("Word revisions","Choose a change.",&items)else{return Ok(());};
        let change=&changes[index];let actions=["Go to selection".into(),"Accept this change".into(),"Reject this change".into()];
        match self.choose_review("Word revisions",&format!("{} · {}",crate::i18n::text(change.label()),change.author),&actions){
            Some(0)=>if let Some(range)=change.effects.iter().find_map(|effect|match effect{model::RevisionEffect::Inline{range,..}=>Some(range.clone()),model::RevisionEffect::ParagraphProperties{paragraph,..}=>{let anchor=TextAnchor{paragraph:paragraph.clone(),offset:0};Some(AnchorRange{start:anchor.clone(),end:anchor})},_=>None}){self.edit(|editor|editor.go_to_range(&range))?;},
            Some(1)=>self.edit(|editor|editor.resolve_tracked_change(&change.id,true))?,
            Some(2)=>self.edit(|editor|editor.resolve_tracked_change(&change.id,false))?,_=>{}
        }Ok(())
    }
    fn native_history(&self)->Result<(),String>{
        let review=self.state.borrow().editor.document.review.clone();
        let mut items=vec![if review.track_history{"Turn OFF native tracking".into()}else{"Turn ON native tracking…".into()},"Change current author…".into()];
        items.extend(review.history.iter().rev().map(|e| {
            format!("{:?} · {} · {} · {}", e.status, e.date, e.author, crate::i18n::text(&e.label))
        }));
        let Some(index)=self.choose_review("Chronological native history","Newest first. Accept retains the event. Reject is conflict-checked and undoable; overlapping dependent edits must be resolved first. Keep a native .impress file to preserve this journal.",&items)else{return Ok(());};
        if index<2{let enabled=if index==0{!review.track_history}else{review.track_history};let author=if enabled||index==1{let Some(author)=self.text_review("Revision author","Author name:",&review.author,false)else{return Ok(());};author}else{review.author};return self.edit(|e|e.set_revision_history(enabled,&author));}
        let event=&review.history[review.history.len()-(index-2)-1];let choices=["Accept this event".into(),"Reject this event (conflict checked)".into()];
        let label = crate::i18n::text(&event.label);
        if let Some(action)=self.choose_review("Resolve native revision",&format!("{label}\n{} · {}\nStatus: {:?}",event.author,event.date,event.status),&choices){self.edit(|e|e.resolve_history_event(&event.id,action==0))?;}Ok(())
    }
    fn review_text_changes(&self,id:&NodeId)->Result<(),String>{
        loop {
            let (revision,changes)={let s=self.state.borrow();if !s.editor.document.review.revisions.contains_key(id){return Ok(());}(s.editor.revision,s.editor.revision_changes(id)?)};
            if changes.is_empty(){self.review_info("Text changes","No text differences remain. Formatting history is not reconstructed.");return Ok(());}
            let items=changes.iter().map(|c|format!("{} → {}",if c.removed.is_empty(){"[insertion]".into()}else{preview(&c.removed)},if c.inserted.is_empty(){"[deletion]".into()}else{preview(&c.inserted)})).collect::<Vec<_>>();
            let Some(index)=self.choose_review("Individual text changes","Choose a difference. Other changes in this paragraph remain pending.",&items)else{return Ok(());};
            let c=&changes[index];let actions=["Accept this change".into(),"Reject this change".into(),"Back to changes".into()];
            match self.choose_review("Review change",&format!("Removed:\n{}\n\nInserted:\n{}",c.removed,c.inserted),&actions){
                Some(choice @ 0..=1)=>self.edit(|e|e.resolve_revision_change(id,c.index,choice==0,revision))?,_=>{}
            }
        }
    }
    pub(super) fn compatibility(&self){
        let native_issues={
            let state=self.state.borrow();
            state.current_path.as_deref().and_then(|path|state.formats.for_path(path))
                .filter(|format|format.id()=="doc").map(|format|{
                    let mut issues=format.export_warnings(&state.editor.document);
                    issues.extend(state.editor.document.compatibility.iter().map(|issue|issue.message.clone()));
                    issues.sort();issues.dedup();issues.into_iter().map(|issue|crate::i18n::text(&issue)).collect::<Vec<_>>()
                })
        };
        if let Some(issues)=native_issues {
            let text=if issues.is_empty(){"No known DOC compatibility issues were detected.".into()}else{format!("Known DOC limitations (keep an Impress or DOCX copy):\n\n{}",issues.join("\n\n"))};
            self.review_info("DOC compatibility",&text);return;
        }
        let issues=docx::export_warnings(&self.state.borrow().editor.document);
        let text=if issues.is_empty(){"No known DOCX compatibility issues were detected. This is not a guarantee of full Word fidelity; keep a native .impress copy.".into()}else{format!("Known DOCX limitations (keep a native .impress copy):\n\n{}",issues.join("\n\n"))};
        self.review_info("DOCX compatibility",&text);
    }
    pub(super) fn start_spelling(&self)->Result<(),String>{
        if self.spell_job.borrow().is_some() { return Err("A spelling check is already running".into()); }
        let selected = self.state.borrow().editor.selection.as_ref().is_some_and(|selection| !selection.is_collapsed());
        self.start_spelling_scope(selected)
    }
    pub(super) fn start_spelling_scope(&self, selection_only: bool) -> Result<(), String> {
        if self.spell_job.borrow().is_some() { return Err("A spelling check is already running".into()); }
        let dictionary=crate::spelling::Dictionary::load()?;
        let (generation, revision, input) = {
            let state = self.state.borrow();
            (state.layout_generation, state.editor.revision, crate::proofing::snapshot(&state.editor, &state.inline_spelling.language, selection_only)?)
        };
        let (tx, receiver) = mpsc::channel();
        let worker_dictionary = dictionary.clone();
        std::thread::Builder::new().name("impress-spelling".into()).spawn(move || {
            let _ = tx.send(crate::proofing::check(input, &worker_dictionary));
        }).map_err(|error| error.to_string())?;
        self.spell_job.replace(Some(SpellJob { generation, revision, selection_only, dictionary, receiver }));
        self.state.borrow_mut().action_status = Some(if selection_only { "Checking spelling in the selected text…" } else { "Checking spelling throughout the document…" }.into());
        Ok(())
    }
    pub(super) fn poll_spelling(&self) {
        let completed = {
            let slot = self.spell_job.borrow();
            slot.as_ref().and_then(|job| match job.receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("Spelling check interrupted.".into())),
            })
        };
        let Some(result) = completed else { return; };
        let Some(job) = self.spell_job.borrow_mut().take() else { return; };
        let stale = {
            let state = self.state.borrow();
            state.layout_generation != job.generation || state.editor.revision != job.revision
        };
        if stale {
            self.state.borrow_mut().action_status = Some("The document changed. Check spelling again.".into());
            return;
        }
        match result {
            Ok(report) => spelling_dialog::show(self, job, report),
            Err(error) => self.state.borrow_mut().action_status = Some(error),
        }
    }


}
fn preview(text:&str)->String{text.replace(['\n','\t']," ").chars().take(80).collect()}
