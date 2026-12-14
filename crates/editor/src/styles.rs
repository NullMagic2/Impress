//! Style authoring is a semantic, validated, undoable operation. Display names
//! may change; stable IDs keep every paragraph and character-style use linked.
use super::*;
use model::{Style, StyleKind, StyleSheet, ParagraphProperties, TabStop};
use std::collections::BTreeSet;

pub fn validate_styles(sheet:&StyleSheet)->Result<(),String>{
    if sheet.styles.len()>4096{return Err("A document may contain at most 4096 styles".into());}
    let mut names=BTreeSet::new();
    for (id,style) in &sheet.styles{
        if &style.id!=id || style.name.trim().is_empty() || style.name.len()>256 || style.name.contains(['\0','\r','\n']){
            return Err("Style IDs must agree and names must be 1–256 bytes on one line".into());}
        let fallback = matches!((id.0.as_str(), style.name.as_str()),
            (STYLE_NORMAL, "Normal") | (STYLE_HEADING_1, "Heading 1") | (STYLE_TITLE, "Title"));
        if !fallback && !names.insert(style.name.trim().to_lowercase()) {
            return Err("Style names must be unique (ignoring case)".into());
        }
        let mut seen=BTreeSet::new();let mut current=Some(id);
        while let Some(k)=current{
            if !seen.insert(k.clone()){return Err(format!("Style inheritance cycle at {}",style.name));}
            let parent=sheet.get(k).ok_or("A base style does not exist")?;
            if parent.kind!=style.kind{return Err("Base style must have the same paragraph/character kind".into());}
            current=parent.based_on.as_ref();
        }
        if let Some(next)=&style.next_style{if style.kind!=StyleKind::Paragraph || sheet.get(next).is_none_or(|target|target.kind!=StyleKind::Paragraph){return Err("Following paragraph style must be a paragraph style in this document".into());}}
        if style.character.font_size_pt.is_some_and(|v|!v.is_finite()||!(1.0..=400.0).contains(&v)){return Err("Font size must be 1–400 pt".into());}
        if style.character.font_family.as_ref().is_some_and(|s|s.trim().is_empty()||s.len()>256||s.contains('\0')){return Err("Invalid font family".into());}
        for (name,value) in [("font color",&style.character.color),("highlight",&style.character.highlight)]{
            if let Some(s)=value{if !(name=="highlight"&&s=="none") && !(s.len()==7&&s.starts_with('#')&&s[1..].bytes().all(|b|b.is_ascii_hexdigit())){return Err(format!("Invalid {name}; use #RRGGBB"));}}
        }
        let p=&style.paragraph;
        for v in [p.space_before_pt,p.space_after_pt,p.first_line_indent_mm,p.left_indent_mm,p.right_indent_mm,p.line_spacing].into_iter().flatten(){if !v.is_finite()||v.abs()>2000.0{return Err("Invalid style measurement".into());}}
        if p.line_spacing.is_some_and(|v|!(0.5..=10.0).contains(&v)){return Err("Line spacing must be 0.5–10".into());}
        if style.kind==StyleKind::Character && p!=&ParagraphProperties::default(){return Err("A character style cannot contain paragraph properties".into());}
        if let Some(tabs)=&p.tabs {validate_tabs(tabs)?;}
    }Ok(())
}
fn validate_tabs(tabs:&[TabStop])->Result<(),String>{
    if tabs.len()>model::MAX_TAB_STOPS{return Err("At most 64 tab stops are allowed".into());}
    let mut previous=-1.0;
    for tab in tabs{
        if !tab.position_mm.is_finite() || !(0.0..=model::MAX_TAB_POSITION_MM).contains(&tab.position_mm) || tab.position_mm<=previous{return Err("Tab positions must be unique, increasing and between 0 and 1000 mm".into());}
        previous=tab.position_mm;
    }Ok(())
}

impl EditorState{
    pub fn put_style(&mut self,style:Style)->Result<(),String>{
        self.put_styles(vec![style])
    }
    /// Commit a coordinated style edit as one undoable change (used when the
    /// keyboard dialog changes assignments for several named styles).
    pub fn put_styles(&mut self, styles: Vec<Style>) -> Result<(), String> {
        self.put_styles_inner(styles,false)
    }
    /// Style-editor edits also refresh changed formatting on the active sample.
    pub fn put_styles_with_selection(&mut self, styles: Vec<Style>) -> Result<(), String> {
        self.put_styles_inner(styles,true)
    }
    fn put_styles_inner(&mut self, styles: Vec<Style>, refresh_selection:bool) -> Result<(), String> {
        let before=self.document.styles.clone();let mut after=before.clone();
        for style in styles {
            if let Some(old)=before.get(&style.id){if old.kind!=style.kind{return Err("An existing style's kind cannot change".into());}}
            after.styles.insert(style.id.clone(),style);
        }
        for style in after.styles.values().filter(|style| before.get(&style.id).is_none_or(|old| old.name != style.name)) {
            if after.styles.values().any(|other| other.id != style.id && other.name.trim().to_lowercase() == style.name.trim().to_lowercase()) {
                return Err("Style names must be unique (ignoring case)".into());
            }
        }
        validate_styles(&after)?;
        if after==before{return Ok(());}
        let mut changes=vec![Mutation::StylesChanged{before:before.clone(),after:after.clone()}];
        if refresh_selection {changes.extend(self.style_selection_mutations(&before,&after)?);}
        let mut staged=self.clone();
        for change in &changes {apply_mutation(&mut staged.document,change,true)?;}
        staged.commit("Modify style",changes,self.selection.clone(),None)?;
        if refresh_selection {staged.typing_properties=self.refreshed_style_typing(&before,&after);}
        *self=staged;Ok(())
    }
    pub fn remove_unused_style(&mut self,id:&StyleId)->Result<(),String>{
        if [STYLE_NORMAL,STYLE_HEADING_1,STYLE_TITLE].contains(&id.0.as_str()){return Err("Built-in Ribbon styles cannot be deleted".into());}
        fn uses(items:&[Inline],id:&StyleId)->bool{items.iter().any(|i|match i{Inline::Text(t)=>t.style.as_ref()==Some(id),Inline::Hyperlink(h)=>uses(&h.content,id),_=>false})}
        if self.typing_style.as_ref()==Some(id)
            || self.document.styles.linked_styles.iter().any(|(paragraph, character)| paragraph == id || character == id)
            || self.document.styles.linked_list(id).is_some()
            || self.document.styles.styles.values().any(|s|s.based_on.as_ref()==Some(id)||s.next_style.as_ref()==Some(id))
            || model::document_paragraphs(&self.document).iter().any(|p|p.style.as_ref()==Some(id)||uses(&p.content,id)){
            return Err("This style is in use. Apply another style and change dependent base styles before deleting it.".into());}
        let before=self.document.styles.clone();let mut after=before.clone();after.styles.remove(id).ok_or("Style not found")?;
        if after.default_paragraph_style.as_ref()==Some(id){after.default_paragraph_style=None;}
        self.document.styles=after.clone();self.commit("Delete style",vec![Mutation::StylesChanged{before,after}],self.selection.clone(),None)
    }
    pub fn apply_named_style(&mut self,id:&StyleId,clear_direct:bool)->Result<(),String>{
        let before_selection=self.selection.clone().ok_or("Select text or place the caret first")?;
        let id = self.document.styles.linked_styles.get(id).filter(|_| {
            if self.table_formatting_spans.is_some() || before_selection.is_collapsed() { return false; }
            let spans = self.character_formatting_spans();
            matches!(spans.as_slice(), [(node, start, end)] if self.paragraph(node)
                .is_some_and(|paragraph| *start > 0 || *end < paragraph_flat_text(paragraph).len()))
        }).unwrap_or(id);
        let kind=self.document.styles.get(id).ok_or("Style not found")?.kind;
        if kind==StyleKind::Character && before_selection.is_collapsed() && self.table_formatting_spans.is_none(){
            self.typing_style=Some(id.clone());if clear_direct{self.typing_properties=CharacterProperties::default();}self.break_coalescing();return Ok(());
        }
        fn named(items:&mut[Inline],id:&StyleId,clear:bool){for i in items{match i{Inline::Text(t)=>{t.style=Some(id.clone());if clear{t.properties=Default::default();}},Inline::Hyperlink(h)=>named(&mut h.content,id,clear),_=>{}}}}
        fn clear_runs(items:&mut[Inline]){for i in items{match i{Inline::Text(t)=>t.properties=Default::default(),Inline::Hyperlink(h)=>clear_runs(&mut h.content),_=>{}}}}
        let mut changes=Vec::new();
        let spans=if kind==StyleKind::Paragraph {self.paragraph_formatting_spans()} else {self.character_formatting_spans()};
        for (node,a,b) in spans{
            let before=self.paragraph(&node).cloned().ok_or("Paragraph not found")?;let mut after=before.clone();
            match kind{
                StyleKind::Paragraph=>{after.style=Some(id.clone());if clear_direct{after.properties=Default::default();clear_runs(&mut after.content);}},
                StyleKind::Character=>{let (mut prefix, mut selected, suffix)=self.split_for_formatting(&before,a,b)?;named(&mut selected,id,clear_direct);prefix.extend(selected);prefix.extend(suffix);after.content=self.finish_formatting_content(prefix).into();}
            }
            if after!=before{changes.push(Mutation::ParagraphChanged{id:node,before,after});}
        }
        let mut staged=self.clone();for m in &changes{apply_mutation(&mut staged.document,m,true)?;}
        staged.commit("Apply named style",changes,Some(before_selection),None)?;
        if kind==StyleKind::Paragraph && clear_direct {
            staged.reset_typing_properties_from_caret();
        }
        *self=staged;Ok(())
    }
    pub fn clear_direct_formatting(&mut self)->Result<(),String>{
        if self.table_formatting_spans.is_none() && self.selection.as_ref().is_some_and(Selection::is_collapsed){self.typing_properties=Default::default();return Ok(());}
        fn clear(items:&mut[Inline]){for i in items{match i{Inline::Text(t)=>t.properties=CharacterProperties {
            suppress_implicit_link: t.properties.suppress_implicit_link, ..Default::default()
        },Inline::Hyperlink(h)=>clear(&mut h.content),_=>{}}}}
        let selection=self.selection.clone();let mut changes=Vec::new();
        for(id,a,b)in self.character_formatting_spans(){let before=self.paragraph(&id).cloned().ok_or("Paragraph not found")?;let mut after=before.clone();
            let (mut prefix, mut selected, suffix)=self.split_for_formatting(&before,a,b)?;clear(&mut selected);prefix.extend(selected);prefix.extend(suffix);after.content=self.finish_formatting_content(prefix).into();
            if a==0&&b==paragraph_flat_text(&before).len(){after.properties=Default::default();}
            changes.push(Mutation::ParagraphChanged{id,before,after});}
        let mut staged=self.clone();for m in &changes{apply_mutation(&mut staged.document,m,true)?;}staged.commit("Clear direct formatting",changes,selection,None)?;*self=staged;Ok(())
    }
    /// Change tab stops and the document's automatic interval in one undo record.
    /// Omitted fields retain mixed paragraph settings rather than flattening them.
    pub fn set_tab_settings(&mut self, tabs: Option<Vec<TabStop>>, default_mm: Option<f32>) -> Result<(), String> {
        let mut tabs = tabs;
        if let Some(stops) = &mut tabs {
            stops.sort_by(|a, b| a.position_mm.total_cmp(&b.position_mm));
            validate_tabs(stops)?;
        }
        if default_mm.is_some_and(|value| !value.is_finite() || !(model::MIN_TAB_INTERVAL_MM..=model::MAX_TAB_INTERVAL_MM).contains(&value)) {
            return Err("Default tabs must be between 1 and 600 mm.".into());
        }
        let mut mutations = Vec::new();
        for id in self.selected_paragraph_ids() {
            let before = self.paragraph(&id).cloned().ok_or("Paragraph not found")?;
            let mut after = before.clone();
            if let Some(stops) = &tabs { after.properties.tabs = Some(stops.clone()); }
            if let Some(value) = default_mm { after.properties.default_tab_mm = Some(value); }
            if after != before { mutations.push(Mutation::ParagraphChanged { id, before, after }); }
        }
        if let Some(value) = default_mm {
            let before = self.document.styles.clone();
            let mut after = before.clone();
            let normal = after.styles.get_mut(&StyleId::from(model::STYLE_NORMAL)).ok_or("Normal style not found")?;
            normal.paragraph.default_tab_mm = Some(value);
            if after != before { mutations.push(Mutation::StylesChanged { before, after }); }
        }
        let mut staged = self.clone();
        for mutation in &mutations { apply_mutation(&mut staged.document, mutation, true)?; }
        staged.commit("Tab stops", mutations, self.selection.clone(), None)?;
        *self = staged;
        Ok(())
    }

    /// Add, move, or remove one stop without replacing other selected paragraphs' stops.
    pub fn edit_tab_stop(&mut self, old_mm: Option<f32>, stop: Option<TabStop>) -> Result<(), String> {
        let mut changes = Vec::new();
        for id in self.selected_paragraph_ids() {
            let before = self.paragraph(&id).cloned().ok_or("Paragraph not found")?;
            let mut after = before.clone();
            let mut tabs = self.document.styles.resolve_paragraph_with_direct(before.style.as_ref(), &before.properties).tabs.unwrap_or_default();
            tabs.retain(|tab| !old_mm.is_some_and(|position| (position - tab.position_mm).abs() < model::TAB_POSITION_EPSILON_MM)
                && !stop.as_ref().is_some_and(|new| (new.position_mm - tab.position_mm).abs() < model::TAB_POSITION_EPSILON_MM));
            if let Some(stop) = &stop { tabs.push(stop.clone()); }
            tabs.sort_by(|a,b|a.position_mm.total_cmp(&b.position_mm));
            validate_tabs(&tabs)?;
            after.properties.tabs = Some(tabs);
            if after != before { changes.push(Mutation::ParagraphChanged { id, before, after }); }
        }
        let mut staged = self.clone();
        for change in &changes { apply_mutation(&mut staged.document, change, true)?; }
        staged.commit("Ruler tab stop", changes, self.selection.clone(), None)?;
        *self = staged;
        Ok(())
    }

    pub fn set_tab_stops(&mut self, tabs: Vec<TabStop>) -> Result<(), String> {
        self.set_tab_settings(Some(tabs), None)
    }

    /// The paragraph style governing the focused paragraph, if present in the stylesheet.
    pub fn active_paragraph_style_id(&self) -> Option<StyleId> {
        let focus = self.focus_position()?;
        let paragraph = self.paragraph(&focus.node_id)?;
        let id = paragraph
            .style
            .clone()
            .or_else(|| self.document.styles.default_paragraph_style.clone())
            .unwrap_or_else(|| StyleId::from(STYLE_NORMAL));
        self.document
            .styles
            .get(&id)
            .filter(|style| style.kind == StyleKind::Paragraph)
            .map(|_| id)
    }

    /// Resolved paragraph properties of the active paragraph style (without direct overrides).
    pub fn active_style_paragraph_properties(&self) -> Option<ParagraphProperties> {
        let id = self.active_paragraph_style_id()?;
        Some(self.document.styles.resolve_paragraph(Some(&id)))
    }

    /// Apply ruler spacing/indent adjustments to the active paragraph style and
    /// clear conflicting direct overrides on selected paragraphs using that style.
    pub fn apply_style_paragraph_properties(
        &mut self,
        patch: &ParagraphProperties,
    ) -> Result<(), String> {
        for v in [
            patch.space_before_pt,
            patch.space_after_pt,
            patch.line_spacing,
            patch.left_indent_mm,
            patch.right_indent_mm,
            patch.first_line_indent_mm,
        ]
        .into_iter()
        .flatten()
        {
            if !v.is_finite() {
                return Err("Paragraph measurements must be finite numbers.".into());
            }
        }
        if patch.line_spacing.is_some_and(|v| !(0.5..=10.0).contains(&v)) {
            return Err("Line spacing must be between 0.5 and 10.".into());
        }
        let Some(style_id) = self.active_paragraph_style_id() else {
            return self.apply_paragraph_properties(patch);
        };
        let default_style = self
            .document
            .styles
            .default_paragraph_style
            .clone()
            .unwrap_or_else(|| StyleId::from(STYLE_NORMAL));
        let before_styles = self.document.styles.clone();
        let mut after_styles = before_styles.clone();
        if let Some(style) = after_styles.styles.get_mut(&style_id) {
            style.paragraph.overlay(patch);
        }
        validate_styles(&after_styles)?;
        let mut changes = Vec::new();
        if after_styles != before_styles {
            changes.push(Mutation::StylesChanged {
                before: before_styles,
                after: after_styles,
            });
        }
        for id in self.selected_paragraph_ids() {
            let before = self.paragraph(&id).cloned().ok_or("Paragraph not found")?;
            let mut after = before.clone();
            let effective_style = before.style.as_ref().unwrap_or(&default_style);
            if *effective_style == style_id {
                if after.style.is_none() {
                    after.style = Some(style_id.clone());
                }
                clear_patched_paragraph_fields(&mut after.properties, patch);
            } else {
                after.properties.overlay(patch);
            }
            if after != before {
                changes.push(Mutation::ParagraphChanged { id, before, after });
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        let mut staged = self.clone();
        for change in &changes {
            apply_mutation(&mut staged.document, change, true)?;
        }
        staged.commit("Ruler style spacing", changes, self.selection.clone(), None)?;
        *self = staged;
        Ok(())
    }

    /// Add, move, or remove a tab stop on the active paragraph style in one undo step.
    pub fn edit_style_tab_stop(
        &mut self,
        old_mm: Option<f32>,
        stop: Option<TabStop>,
    ) -> Result<(), String> {
        let Some(style_id) = self.active_paragraph_style_id() else {
            return self.edit_tab_stop(old_mm, stop);
        };
        let default_style = self
            .document
            .styles
            .default_paragraph_style
            .clone()
            .unwrap_or_else(|| StyleId::from(STYLE_NORMAL));
        let mut tabs = self
            .paragraph_properties_at_caret()
            .and_then(|p| p.tabs)
            .unwrap_or_else(|| {
                self.document
                    .styles
                    .resolve_paragraph(Some(&style_id))
                    .tabs
                    .unwrap_or_default()
            });
        tabs.retain(|tab| {
            !old_mm.is_some_and(|position| {
                (position - tab.position_mm).abs() < model::TAB_POSITION_EPSILON_MM
            }) && !stop.as_ref().is_some_and(|new| {
                (new.position_mm - tab.position_mm).abs() < model::TAB_POSITION_EPSILON_MM
            })
        });
        if let Some(stop) = &stop {
            tabs.push(stop.clone());
        }
        tabs.sort_by(|a, b| a.position_mm.total_cmp(&b.position_mm));
        validate_tabs(&tabs)?;

        let before_styles = self.document.styles.clone();
        let mut after_styles = before_styles.clone();
        if let Some(style) = after_styles.styles.get_mut(&style_id) {
            style.paragraph.tabs = Some(tabs.clone());
        }
        validate_styles(&after_styles)?;
        let mut changes = Vec::new();
        if after_styles != before_styles {
            changes.push(Mutation::StylesChanged {
                before: before_styles,
                after: after_styles,
            });
        }
        for id in self.selected_paragraph_ids() {
            let before = self.paragraph(&id).cloned().ok_or("Paragraph not found")?;
            let mut after = before.clone();
            let effective_style = before.style.as_ref().unwrap_or(&default_style);
            if *effective_style == style_id {
                if after.style.is_none() {
                    after.style = Some(style_id.clone());
                }
                after.properties.tabs = None;
            } else {
                after.properties.tabs = Some(tabs.clone());
            }
            if after != before {
                changes.push(Mutation::ParagraphChanged { id, before, after });
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        let mut staged = self.clone();
        for change in &changes {
            apply_mutation(&mut staged.document, change, true)?;
        }
        staged.commit("Ruler style tab stop", changes, self.selection.clone(), None)?;
        *self = staged;
        Ok(())
    }
}

fn clear_patched_paragraph_fields(target: &mut ParagraphProperties, patch: &ParagraphProperties) {
    if patch.left_indent_mm.is_some() {
        target.left_indent_mm = None;
    }
    if patch.right_indent_mm.is_some() {
        target.right_indent_mm = None;
    }
    if patch.first_line_indent_mm.is_some() {
        target.first_line_indent_mm = None;
    }
    if patch.space_before_pt.is_some() {
        target.space_before_pt = None;
    }
    if patch.space_after_pt.is_some() {
        target.space_after_pt = None;
    }
    if patch.line_spacing.is_some() {
        target.line_spacing = None;
    }
    if patch.tabs.is_some() {
        target.tabs = None;
    }
}

#[cfg(test)]
mod ruler_style_tests {
    use super::*;
    use model::{Block, Document, Paragraph, TabAlignment, TabLeader, TabStop};

    #[test]
    fn ruler_indent_edit_updates_active_style_clears_override_and_undoes_atomically() {
        let mut doc = Document::default();
        let mut first = Paragraph::plain("First body");
        first.style = Some(StyleId::from(STYLE_NORMAL));
        first.properties.left_indent_mm = Some(5.0);
        let first_id = first.id.clone();

        let mut second = Paragraph::plain("Second body");
        second.style = Some(StyleId::from(STYLE_NORMAL));
        let second_id = second.id.clone();

        let mut heading = Paragraph::plain("Title");
        heading.style = Some(StyleId::from(STYLE_HEADING_1));
        let heading_id = heading.id.clone();

        doc.sections[0].blocks = vec![
            Block::Paragraph(first),
            Block::Paragraph(second),
            Block::Paragraph(heading),
        ]
        .into();

        let mut editor = EditorState::new(doc);
        editor.set_caret(first_id.clone(), 0);

        let mut patch = ParagraphProperties::default();
        patch.left_indent_mm = Some(12.0);
        editor.apply_style_paragraph_properties(&patch).unwrap();

        assert_eq!(
            editor
                .document
                .styles
                .get(&StyleId::from(STYLE_NORMAL))
                .unwrap()
                .paragraph
                .left_indent_mm,
            Some(12.0)
        );
        assert_eq!(
            editor.paragraph(&first_id).unwrap().properties.left_indent_mm,
            None
        );
        assert_eq!(
            editor.paragraph_properties_at_caret().unwrap().left_indent_mm,
            Some(12.0)
        );
        editor.set_caret(second_id.clone(), 0);
        assert_eq!(
            editor.paragraph_properties_at_caret().unwrap().left_indent_mm,
            Some(12.0)
        );

        // Editing Heading 1 only mutates Heading 1, not Normal.
        editor.set_caret(heading_id.clone(), 0);
        let mut heading_patch = ParagraphProperties::default();
        heading_patch.left_indent_mm = Some(4.0);
        editor.apply_style_paragraph_properties(&heading_patch).unwrap();
        assert_eq!(
            editor
                .document
                .styles
                .get(&StyleId::from(STYLE_HEADING_1))
                .unwrap()
                .paragraph
                .left_indent_mm,
            Some(4.0)
        );
        assert_eq!(
            editor
                .document
                .styles
                .get(&StyleId::from(STYLE_NORMAL))
                .unwrap()
                .paragraph
                .left_indent_mm,
            Some(12.0)
        );

        // Undo restores Heading 1, then Normal + the original direct override in one step each.
        assert!(editor.undo());
        assert_eq!(
            editor
                .document
                .styles
                .get(&StyleId::from(STYLE_HEADING_1))
                .unwrap()
                .paragraph
                .left_indent_mm,
            None
        );
        assert!(editor.undo());
        assert_eq!(
            editor
                .document
                .styles
                .get(&StyleId::from(STYLE_NORMAL))
                .unwrap()
                .paragraph
                .left_indent_mm,
            None
        );
        assert_eq!(
            editor.paragraph(&first_id).unwrap().properties.left_indent_mm,
            Some(5.0)
        );
    }

    #[test]
    fn ruler_tab_stop_edit_updates_active_style_and_undoes_atomically() {
        let mut doc = Document::default();
        let mut first = Paragraph::plain("First");
        first.style = Some(StyleId::from(STYLE_NORMAL));
        let first_id = first.id.clone();
        let mut second = Paragraph::plain("Second");
        second.style = Some(StyleId::from(STYLE_NORMAL));
        let second_id = second.id.clone();
        doc.sections[0].blocks = vec![Block::Paragraph(first), Block::Paragraph(second)].into();

        let mut editor = EditorState::new(doc);
        editor.set_caret(first_id, 0);
        let stop = TabStop {
            position_mm: 25.0,
            alignment: TabAlignment::Left,
            leader: TabLeader::None,
        };
        editor.edit_style_tab_stop(None, Some(stop.clone())).unwrap();
        assert_eq!(
            editor
                .document
                .styles
                .get(&StyleId::from(STYLE_NORMAL))
                .unwrap()
                .paragraph
                .tabs,
            Some(vec![stop.clone()])
        );
        editor.set_caret(second_id, 0);
        assert_eq!(
            editor.paragraph_properties_at_caret().unwrap().tabs,
            Some(vec![stop])
        );

        assert!(editor.undo());
        assert_eq!(
            editor
                .document
                .styles
                .get(&StyleId::from(STYLE_NORMAL))
                .unwrap()
                .paragraph
                .tabs,
            None
        );
    }
}
