use super::*;
fn editor(text: &str) -> EditorState {
    let mut document = Document::default();
    let p = Paragraph::plain(text);
    let id = p.id.clone();
    document.sections[0].blocks.push(Block::Paragraph(p));
    let mut e = EditorState::new(document); e.set_caret(id, 0); e
}
#[test]
fn ribbon_font_change_preserves_unselected_text_and_undo() {
    let mut e = editor("abcdef"); let id = e.focus_position().unwrap().node_id;
    let before = e.document.clone(); e.set_caret(id.clone(), 1); e.extend_selection(id, 4);
    e.apply_character_properties(&CharacterProperties { font_size_pt: Some(18.0), ..Default::default() }).unwrap();
    assert_eq!(e.formatting_summary().character.font_size_pt, Some(18.0));
    assert_eq!(e.selected_text().as_deref(), Some("bcd"));
    assert!(e.undo()); assert_eq!(e.document, before);
    assert!(e.redo()); assert_eq!(e.formatting_summary().character.font_size_pt, Some(18.0));
}
#[test]
fn list_toggle_creates_definition_and_is_one_undo_record() {
    let mut e=editor("item"); let before=e.document.clone();
    e.toggle_list(ListFormat::Bullet).unwrap();
    assert_eq!(e.document.lists.len(),1);
    let p=e.paragraph(&e.focus_position().unwrap().node_id).unwrap();
    assert!(p.properties.list_id.is_some());
    assert!(e.undo()); assert_eq!(e.document,before); assert!(!e.can_undo());
    assert!(e.redo()); assert_eq!(e.document.lists.len(),1);
}

#[test]
fn table_row_column_merge_split_commands_are_undoable() {
    let mut e=editor("");
    e.insert_table(2,2).unwrap();
    let before=e.document.clone();
    e.insert_table_row(true).unwrap();
    assert!(e.undo()); assert_eq!(e.document,before);
    e.insert_table_column(true).unwrap();
    assert!(e.undo()); assert_eq!(e.document,before);
    e.merge_table_cell_right().unwrap();
    let context=e.table_cell_context().unwrap();
    let table=find_table_in_blocks(&e.document.sections[context.section_index].blocks,&context.table_id).unwrap();
    assert_eq!(table.rows[context.row_index].cells[context.cell_index].column_span,2);
    e.split_table_cell().unwrap();
    let context=e.table_cell_context().unwrap();
    let table=find_table_in_blocks(&e.document.sections[context.section_index].blocks,&context.table_id).unwrap();
    assert_eq!(table.rows[context.row_index].cells.len(),2);
}

#[test]
fn table_margin_fit_preserves_proportions_and_equal_row_heights_are_undoable() {
    let mut e = editor("");
    e.insert_table(2, 2).unwrap();
    let id = e.table_cell_context().unwrap().table_id;
    e.move_table(&id, None, Some(12.0)).unwrap();
    e.resize_table_grid(&id, vec![30.0, 60.0]).unwrap();
    let before = e.document.clone();
    let width = before.sections[0].properties.text_width_mm();

    e.fit_table_to_margins(&[30.0, 60.0]).unwrap();
    let fitted = e.table_by_id(&id).unwrap();
    assert_eq!(fitted.properties.left_indent_mm, None);
    assert_eq!(fitted.properties.preferred_width_mm, Some(width));
    let columns = &fitted.properties.grid_column_widths_mm;
    assert!((columns[0] + columns[1] - width).abs() < 0.001);
    assert!((columns[1] - 2.0 * columns[0]).abs() < 0.001);
    let after_fit = e.document.clone();

    e.distribute_table_rows_evenly(18.0).unwrap();
    assert!(e.table_by_id(&id).unwrap().rows.iter().all(|row| row.height_mm == Some(18.0)));
    assert!(e.undo());
    assert_eq!(e.document, after_fit);
    assert!(e.undo());
    assert_eq!(e.document, before);
}

#[test]
fn inserting_a_row_below_a_merged_cell_uses_its_bottom_edge() {
    let mut e = editor("");
    e.insert_table(2, 2).unwrap();
    e.merge_table_cell_down().unwrap();
    let id = e.table_cell_context().unwrap().table_id;
    e.insert_table_row(true).unwrap();
    let table = e.table_by_id(&id).unwrap();
    assert_eq!(table.rows[0].cells[0].row_span, 2);
    assert_eq!(table.rows[2].cells.len(), 2);
    assert_eq!(e.table_cell_context().unwrap().row_index, 2);
}

#[test]
fn formatting_disjoint_table_cells_includes_empty_cells_and_undoes_together() {
    let mut e = editor("Outside the table");
    e.insert_table(2, 2).unwrap();
    let table = e.table_cell_context().unwrap().table_id;
    e.insert_text("Alpha").unwrap();
    e.select_cell(&table, 0, 1).unwrap();
    e.insert_text("Bravo").unwrap();
    e.select_cell(&table, 1, 1).unwrap();
    let before = e.document.clone();
    let [alpha, _, _, blank]: [NodeId; 4] = e.table_by_id(&table).unwrap().rows.iter()
        .flat_map(|row| &row.cells).map(|cell| cell.id.clone()).collect::<Vec<_>>().try_into().unwrap();
    let cells = [alpha, blank];
    let bold = |e: &mut EditorState| e.toggle_character_property(CharacterToggle::Bold);
    e.with_table_formatting(&table, &cells, bold).unwrap();
    assert_eq!(e.table_formatting_summary(&table, &cells).character.bold, Some(true));
    assert_eq!(e.typing_properties.bold, Some(true));
    assert!(e.undo());
    assert_eq!(e.document, before);

    let patch = CharacterProperties { italic: Some(true), font_size_pt: Some(18.0), ..Default::default() };
    e.with_table_formatting(&table, &cells, |e| e.apply_character_properties(&patch)).unwrap();
    let selected = e.table_formatting_summary(&table, &cells).character;
    assert_eq!((selected.italic, selected.font_size_pt), (Some(true), Some(18.0)));
    e.select_cell(&table, 0, 1).unwrap();
    assert_ne!(e.formatting_summary().character.font_size_pt, Some(18.0));
    assert_eq!(e.formatting_summary().character.italic, Some(false));
    assert!(e.undo());
    assert_eq!(e.document, before);
}

#[test]
fn formatting_columns_includes_empty_final_paragraph_and_leaves_other_cells_alone() {
    let mut e = editor("");
    e.insert_table(2, 2).unwrap();
    let table = e.table_cell_context().unwrap().table_id;
    let cells: Vec<_> = e.table_by_id(&table).unwrap().rows.iter().map(|row| row.cells[0].id.clone()).collect();
    let apply = ParagraphProperties { alignment: Some(ParagraphAlignment::Center), ..Default::default() };
    e.with_table_formatting(&table, &cells, |e| e.apply_paragraph_properties(&apply)).unwrap();
    assert_eq!(e.table_formatting_summary(&table, &cells).alignment, Some(ParagraphAlignment::Center));
    e.select_cell(&table, 1, 1).unwrap();
    assert_eq!(e.formatting_summary().alignment, Some(ParagraphAlignment::Left));
}

#[test]
fn header_footer_paragraphs_use_normal_typing_and_escape_target() {
    let mut e=editor("body");
    e.enter_header(HeaderFooterVariant::Default).unwrap();
    assert!(e.is_editing_header_footer());
    e.insert_text("Header").unwrap();
    let header=e.document.sections[0].headers.default.as_ref().unwrap();
    let id=first_paragraph_id(&header.blocks).unwrap();
    assert_eq!(e.paragraph_text(&id).as_deref(),Some("Header"));
    e.exit_header_footer().unwrap();
    assert!(!e.is_editing_header_footer());
}

#[test]
fn section_break_splits_body_and_undo_restores_one_section() {
    let mut e=editor("abcd");
    let id=e.focus_position().unwrap().node_id;
    e.set_caret(id,2);
    let before=e.document.clone();
    e.insert_section_break(SectionStart::Continuous).unwrap();
    assert_eq!(e.document.sections.len(),2);
    assert_eq!(e.document.sections[1].properties.start_on,SectionStart::Continuous);
    let first=first_paragraph_id(&e.document.sections[0].blocks).unwrap();
    let second=first_paragraph_id(&e.document.sections[1].blocks).unwrap();
    assert_eq!(e.paragraph_text(&first).as_deref(),Some("ab"));
    assert_eq!(e.paragraph_text(&second).as_deref(),Some("cd"));
    assert!(e.undo()); assert_eq!(e.document,before);
    assert!(e.redo()); assert_eq!(e.document.sections.len(),2);
}


fn paragraph_style_boundary_editor(reverse: bool, selected_second_bytes: usize) -> (EditorState, NodeId, NodeId) {
    let mut document=Document::default();
    let title=Paragraph::plain("Γενετική μηχανή: ο νέος ορίζοντας");
    let mut body=Paragraph::plain("Πάντα ευχήθηκαν οι άνθρωποι να θεραπεύονται");
    body.properties.space_after_pt=Some(7.0);
    if let Inline::Text(run)=&mut body.content[0] {run.properties.font_size_pt=Some(12.0);}
    let (first,second)=(title.id.clone(),body.id.clone());
    document.sections[0].blocks=vec![Block::Paragraph(title),Block::Paragraph(body)].into();
    let mut editor=EditorState::new(document);
    if reverse {editor.set_caret(second.clone(),selected_second_bytes);editor.extend_selection(first.clone(),0);}
    else {editor.set_caret(first.clone(),0);editor.extend_selection(second.clone(),selected_second_bytes);}
    (editor,first,second)
}

#[test]
fn applying_title_excludes_the_unselected_next_paragraph_in_both_selection_directions() {
    for reverse in [false,true] {
        let (mut editor,first,second)=paragraph_style_boundary_editor(reverse,0);
        let before=editor.document.clone();
        let untouched=editor.paragraph(&second).unwrap().clone();
        let selected=editor.selected_text().unwrap();
        assert!(selected.ends_with('\n'),"the selected paragraph separator must still copy");
        editor.apply_paragraph_style(StyleId::from(STYLE_TITLE)).unwrap();
        assert_eq!(editor.paragraph(&first).unwrap().style,Some(StyleId::from(STYLE_TITLE)));
        assert_eq!(editor.paragraph(&second).unwrap(),&untouched,"the exclusive end paragraph is unselected");
        assert_eq!(editor.formatting_summary().style,Some(StyleId::from(STYLE_TITLE)));
        assert_eq!(editor.document.styles,before.styles,"applying a style must not modify shared definitions");
        assert_eq!(editor.selected_text().unwrap(),selected);
        assert_eq!(editor.copy_fragment().unwrap().plain_text,selected);
        let after=editor.document.clone();
        assert!(editor.undo());assert_eq!(editor.document,before);
        assert!(editor.redo());assert_eq!(editor.document,after);
    }
}

#[test]
fn paragraph_formatting_stops_at_an_exclusive_paragraph_boundary() {
    for reverse in [false,true] {
        let (mut editor,first,second)=paragraph_style_boundary_editor(reverse,0);
        let untouched=editor.paragraph(&second).unwrap().clone();
        editor.apply_paragraph_properties(&ParagraphProperties{alignment:Some(ParagraphAlignment::Center),..Default::default()}).unwrap();
        assert_eq!(editor.paragraph(&first).unwrap().properties.alignment,Some(ParagraphAlignment::Center));
        assert_eq!(editor.paragraph(&second).unwrap(),&untouched);
    }
}

#[test]
fn a_selected_character_in_the_next_paragraph_includes_that_paragraph_in_style_application() {
    for reverse in [false,true] {
        let (mut editor,first,second)=paragraph_style_boundary_editor(reverse,"Π".len());
        editor.apply_paragraph_style(StyleId::from(STYLE_TITLE)).unwrap();
        for id in [first,second] {assert_eq!(editor.paragraph(&id).unwrap().style,Some(StyleId::from(STYLE_TITLE)));}
    }
}

#[test]
fn a_collapsed_caret_at_paragraph_start_applies_style_to_that_paragraph_only() {
    let (mut editor,first,second)=paragraph_style_boundary_editor(false,0);
    editor.set_caret(second.clone(),0);
    let untouched=editor.paragraph(&first).unwrap().clone();
    editor.apply_paragraph_style(StyleId::from(STYLE_TITLE)).unwrap();
    assert_eq!(editor.paragraph(&first).unwrap(),&untouched);
    assert_eq!(editor.paragraph(&second).unwrap().style,Some(StyleId::from(STYLE_TITLE)));
}

#[test]
fn selected_empty_paragraphs_are_styled_but_the_exclusive_end_paragraph_is_not() {
    let (mut editor,first,second)=paragraph_style_boundary_editor(false,0);
    let empty=Paragraph::plain("");let empty_id=empty.id.clone();
    editor.document.sections[0].blocks.insert(1,Block::Paragraph(empty));
    let untouched=editor.paragraph(&second).unwrap().clone();
    let before_text=editor.selected_text().unwrap();
    editor.apply_paragraph_style(StyleId::from(STYLE_TITLE)).unwrap();
    for id in [first,empty_id] {assert_eq!(editor.paragraph(&id).unwrap().style,Some(StyleId::from(STYLE_TITLE)));}
    assert_eq!(editor.paragraph(&second).unwrap(),&untouched);
    assert_eq!(editor.selected_text().unwrap(),before_text);
}

#[test]
fn legacy_multiline_text_has_independent_style_targets_when_opened() {
    let mut document=Document::default();
    let paragraph=Paragraph::plain("Γενετική μηχανή\r\n\nΠάντα ευχήθηκαν\nΟι πρώτοι προσπάθειες");
    let first=paragraph.id.clone();
    document.sections[0].blocks=vec![Block::Paragraph(paragraph)].into();
    for replace in [false,true] {
        let mut e=EditorState::new(if replace {Document::default()} else {document.clone()});
        if replace {e.replace_document(document.clone());}
        let paragraphs=model::document_paragraphs(&e.document);
        assert_eq!(paragraphs.len(),4,"literal newlines must become independent paragraphs");
        assert_eq!(paragraphs[0].id,first);
        let untouched=paragraphs[1..].iter().map(|p|(*p).clone()).collect::<Vec<_>>();
        e.set_caret(first.clone(),0);e.extend_selection(first.clone(),"Γενετική μηχανή".len());
        let before=e.document.clone();let selection=e.selection.clone();
        e.apply_named_style(&StyleId::from(STYLE_HEADING_1),true).unwrap();
        assert_eq!(e.paragraph(&first).unwrap().style,Some(StyleId::from(STYLE_HEADING_1)));
        assert_eq!(model::document_paragraphs(&e.document)[1..].iter().map(|p|(*p).clone()).collect::<Vec<_>>(),untouched);
        assert_eq!(e.document.styles,before.styles);
        assert_eq!(e.selection,selection);
        assert!(e.undo());assert_eq!(e.document,before);assert_eq!(e.selection,selection);
        assert!(e.redo());
    }
}

#[test]
fn multiline_insertion_is_one_undoable_edit_with_independent_paragraph_styles() {
    let mut e=editor("prefix suffix");let first=e.focus_position().unwrap().node_id;
    e.set_caret(first.clone(),"prefix ".len());
    let before=e.document.clone();let selection=e.selection.clone();
    e.insert_text("Γενετική\r\n\r\nΠάντα\rΟι πρώτοι\n").unwrap();
    let paragraphs=model::document_paragraphs(&e.document);
    assert_eq!(paragraphs.iter().map(|p|model::inline_text(&p.content)).collect::<Vec<_>>(),
        ["prefix Γενετική","","Πάντα","Οι πρώτοι","suffix"]);
    assert_eq!(e.focus_position().unwrap().node_id,paragraphs[4].id);
    assert_eq!(e.focus_position().unwrap().byte_offset,0);
    let inserted=e.document.clone();
    assert!(e.undo());assert_eq!(e.document,before);assert_eq!(e.selection,selection);
    assert!(!e.can_undo());assert!(e.redo());assert_eq!(e.document,inserted);
    let untouched=model::document_paragraphs(&e.document)[1..].iter().map(|p|(*p).clone()).collect::<Vec<_>>();
    e.set_caret(first.clone(),0);e.extend_selection(first.clone(),"prefix Γενετική".len());
    e.apply_named_style(&StyleId::from(STYLE_HEADING_1),true).unwrap();
    assert_eq!(model::document_paragraphs(&e.document)[1..].iter().map(|p|(*p).clone()).collect::<Vec<_>>(),untouched);
}

#[test]
fn cell_fill_targets_only_selected_cells_and_is_one_undo_step() {
    let mut e = editor("Outside");
    e.insert_table(2, 2).unwrap();
    let table = e.table_cell_context().unwrap().table_id;
    let ids: Vec<_> = e.table_by_id(&table).unwrap().rows.iter().flat_map(|r| &r.cells).map(|c| c.id.clone()).collect();
    let targets = [ids[0].clone(), ids[3].clone()];
    let before = e.document.clone(); let selection = e.selection.clone();
    e.set_table_cell_fill(&table, &targets, "#a5e7ff").unwrap();
    let fills: Vec<_> = e.table_by_id(&table).unwrap().rows.iter().flat_map(|r| &r.cells).map(|c| c.shading.as_deref()).collect();
    assert_eq!(fills, [Some("#A5E7FF"), None, None, Some("#A5E7FF")]);
    assert_eq!(e.selection, selection);
    assert!(e.undo()); assert_eq!(e.document, before); assert!(e.redo());
    e.set_table_cell_fill(&table, &targets, "none").unwrap();
    assert_eq!(e.table_by_id(&table).unwrap().rows[0].cells[0].shading.as_deref(), Some("none"));
    let before_invalid = e.document.clone();
    assert!(e.set_table_cell_fill(&table, &[ids[1].clone(), NodeId::new()], "#FFFF00").is_err());
    assert!(e.set_table_cell_fill(&table, &targets, "invalid").is_err());
    assert_eq!(e.document, before_invalid);
}

#[test]
fn table_text_colour_and_highlight_are_scoped_to_the_selected_cells() {
    let mut e = editor(""); e.insert_table(1, 2).unwrap();
    let table = e.table_cell_context().unwrap().table_id;
    e.insert_text("Alpha").unwrap(); e.select_cell(&table, 0, 1).unwrap(); e.insert_text("Bravo").unwrap();
    let target = e.table_by_id(&table).unwrap().rows[0].cells[0].id.clone();
    let patch = CharacterProperties { color: Some("#C00000".into()), highlight: Some("#FFFF00".into()), ..Default::default() };
    e.with_table_formatting(&table, &[target.clone()], |e| e.apply_character_properties(&patch)).unwrap();
    assert_eq!(e.table_formatting_summary(&table, &[target]).character.color, patch.color);
    assert_ne!(e.formatting_summary().character.color, patch.color);
    assert_ne!(e.formatting_summary().character.highlight, patch.highlight);
}

#[test]
fn configured_indent_preserves_nesting_hanging_and_undo_for_mixed_selection() {
    let mut document = Document::default();
    let mut paragraphs: Vec<_> = [2.0, 7.0, 12.0].iter().map(|left| {
        let mut p = Paragraph::plain("nested");
        p.properties.left_indent_mm = Some(*left);
        p.properties.first_line_indent_mm = Some(-2.0);
        p
    }).collect();
    let mut e = editor("list"); e.toggle_list(ListFormat::Bullet).unwrap();
    let list_id = e.focus_position().unwrap().node_id;
    let list = e.paragraph(&list_id).unwrap().clone();
    document.lists = e.document.lists.clone();
    paragraphs.push(list);
    let ids: Vec<_> = paragraphs.iter().map(|p| p.id.clone()).collect();
    document.sections[0].blocks = paragraphs.into_iter().map(Block::Paragraph).collect();
    let mut e = EditorState::new(document);
    e.set_caret(ids[0].clone(), 0); e.extend_selection(ids[3].clone(), 4);
    let before = e.document.clone(); let selection = e.selection.clone();
    e.adjust_indent(7.5).unwrap();
    for (id, left) in ids.iter().take(3).zip([9.5, 14.5, 19.5]) {
        let p = e.paragraph(id).unwrap();
        assert_eq!(p.properties.left_indent_mm, Some(left));
        assert_eq!(p.properties.first_line_indent_mm, Some(-2.0));
    }
    let p = e.paragraph(&ids[3]).unwrap();
    assert_eq!(p.properties.list_level, Some(1));
    assert_eq!(p.properties.left_indent_mm, Some(13.85));
    assert_eq!(e.selection, selection);
    assert!(e.undo()); assert_eq!(e.document, before);
    assert!(e.redo()); assert_eq!(e.paragraph(&ids[0]).unwrap().properties.left_indent_mm, Some(9.5));
}
#[test]
fn outdent_at_margin_preserves_relative_indentation() {
    let mut document = Document::default();
    let mut a = Paragraph::plain("parent"); a.properties.left_indent_mm = Some(2.0);
    let mut b = Paragraph::plain("child"); b.properties.left_indent_mm = Some(7.0);
    let (aid, bid) = (a.id.clone(), b.id.clone());
    document.sections[0].blocks = vec![Block::Paragraph(a), Block::Paragraph(b)].into();
    let mut e = EditorState::new(document); e.set_caret(aid.clone(), 0); e.extend_selection(bid.clone(), 5);
    e.adjust_indent(-5.0).unwrap();
    assert_eq!(e.paragraph(&aid).unwrap().properties.left_indent_mm, Some(0.0));
    assert_eq!(e.paragraph(&bid).unwrap().properties.left_indent_mm, Some(5.0));
}

#[test]
fn edited_typst_source_is_undoable_without_altering_graphical_text_or_revisions() {
    let mut e=editor("Graphical text"); let blocks=e.document.sections.clone();
    e.set_track_changes(true, "Writer").unwrap();
    e.set_typst_source(Some("#set text(fill: red)\nEdited source".into())).unwrap();
    assert!(e.dirty);assert_eq!(e.document.sections,blocks);
    assert!(e.document.review.tracked_changes.is_empty());
    assert!(e.undo()); assert_eq!(e.document.typst_source,None);
    assert!(e.redo()); assert!(e.document.typst_source.as_ref().unwrap().contains("Edited source"));
    e.set_typst_source(None).unwrap(); assert!(e.undo());assert!(e.document.typst_source.is_some());
}
#[test]
fn typst_source_typing_after_save_has_its_own_undo_record() {
    let mut e=editor("Body");e.set_typst_source(Some("Saved".into())).unwrap();
    e.mark_snapshot_saved(e.revision);
    e.set_typst_source(Some("Saved plus new".into())).unwrap();
    assert!(e.undo());assert_eq!(e.document.typst_source.as_deref(),Some("Saved"));
    assert!(e.redo());assert_eq!(e.document.typst_source.as_deref(),Some("Saved plus new"));
}

#[test]
fn typst_replace_is_atomic_separate_from_typing_and_graphical_content() {
    let mut e=editor("Graphical text"); let original=e.document.sections.clone();
    e.set_typst_source(Some("word word".into())).unwrap();
    e.replace_typst_source("quote quote".into()).unwrap();
    e.set_typst_source(Some("quote quote!".into())).unwrap();
    assert!(e.undo()); assert_eq!(e.document.typst_source.as_deref(),Some("quote quote"));
    assert!(e.undo()); assert_eq!(e.document.typst_source.as_deref(),Some("word word"));
    assert!(e.redo()); assert_eq!(e.document.typst_source.as_deref(),Some("quote quote"));
    assert_eq!(e.document.sections,original);
}

#[test]
fn kerning_selection_updates_every_paragraph_without_changing_other_properties() {
    let mut document=Document::default();
    let mut paragraphs:Vec<_>=["Ας υποθέσουμε","Έτσι είναι","Όλο αυτό το διάστημα"].into_iter().map(Paragraph::plain).collect();
    let first=paragraphs[0].id.clone();let last=paragraphs[2].id.clone();
    for p in &mut paragraphs {if let Inline::Text(r)=&mut p.content[0] {r.properties.font_family=Some("Arial".into());r.properties.color=Some("#123456".into());r.properties.language=Some("el-GR".into());}}
    document.sections[0].blocks=paragraphs.into_iter().map(Block::Paragraph).collect();
    let mut e=EditorState::new(document);e.set_caret(first,0);e.extend_selection(last,"Όλο αυτό το διάστημα".len());
    let before=e.document.clone();
    for mode in [model::KerningMode::Optical,model::KerningMode::Metrics,model::KerningMode::Off] {
        e.set_kerning_mode(mode).unwrap();
        for block in &e.document.sections[0].blocks {if let Block::Paragraph(p)=block {for inline in p.content.iter() {if let Inline::Text(r)=inline {
            assert_eq!(r.properties.typography.as_ref().unwrap().kerning_mode,mode);
            assert_eq!(r.properties.color.as_deref(),Some("#123456"));assert_eq!(r.properties.language.as_deref(),Some("el-GR"));
        }}}}
    }
    assert!(e.undo());assert!(e.undo());assert!(e.undo());assert_eq!(e.document,before);
}

#[test]
fn ruler_follows_inherited_style_direct_overrides_and_focused_paragraph() {
    let mut e = editor("first");
    let first = e.focus_position().unwrap().node_id;
    let base_id = StyleId::from(model::STYLE_NORMAL);
    let mut child = e.document.styles.get(&base_id).unwrap().clone();
    child.id = StyleId::from("RulerChild");
    child.name = "Ruler child".into();
    child.based_on = Some(base_id.clone());
    child.paragraph = ParagraphProperties { right_indent_mm: Some(8.0), ..Default::default() };
    let child_id = child.id.clone();
    e.document.styles.styles.insert(child_id.clone(), child);
    let base = &mut e.document.styles.styles.get_mut(&base_id).unwrap().paragraph;
    base.left_indent_mm = Some(12.0);
    base.first_line_indent_mm = Some(-3.0);
    base.space_before_pt = Some(9.0);
    base.default_tab_mm = Some(15.0);
    base.tabs = Some(vec![model::TabStop { position_mm: 40.0,
        alignment: model::TabAlignment::Decimal, leader: model::TabLeader::Dots }]);
    let mut p = e.paragraph(&first).unwrap().clone();
    p.style = Some(child_id.clone());
    p.properties.left_indent_mm = Some(20.0);
    p.properties.default_tab_mm = Some(10.0);
    e.replace_paragraph(&p).unwrap();
    let second = Paragraph::plain("second");
    let second_id = second.id.clone();
    e.document.sections[0].blocks.push(Block::Paragraph(Paragraph {
        style: Some(child_id), ..second
    }));
    let before = e.document.clone();
    let props = e.ruler_paragraph_properties_at_caret().unwrap();
    assert_eq!((props.left_indent_mm, props.right_indent_mm, props.first_line_indent_mm),
        (Some(20.0), Some(8.0), Some(-3.0)));
    assert_eq!(props.default_tab_mm, Some(10.0));
    assert_eq!(props.space_before_pt, Some(9.0));
    assert_eq!(props.tabs.unwrap()[0].position_mm, 40.0);
    e.set_caret(second_id, 0);
    let props = e.ruler_paragraph_properties_at_caret().unwrap();
    assert_eq!(props.left_indent_mm, Some(12.0));
    assert_eq!(props.default_tab_mm, Some(15.0));
    assert_eq!(e.document, before, "Reading rulers cannot alter styles or paragraphs");
}

#[test]
fn ruler_edits_affect_only_selection_and_undo_redo() {
    let mut e = editor("first");
    let first = e.focus_position().unwrap().node_id;
    let second = Paragraph::plain("second");
    let second_id = second.id.clone();
    e.document.sections[0].blocks.push(Block::Paragraph(second));
    let before = e.document.clone();
    let sheet = before.styles.clone();
    e.apply_paragraph_properties(&ParagraphProperties {
        left_indent_mm: Some(15.0), first_line_indent_mm: Some(4.0), ..Default::default()
    }).unwrap();
    e.edit_tab_stop(None, Some(model::TabStop { position_mm: 30.0,
        alignment: model::TabAlignment::Right, leader: model::TabLeader::None })).unwrap();
    let after = e.document.clone();
    assert_eq!(e.document.styles, sheet);
    assert_eq!(e.paragraph(&second_id), model::document_paragraphs(&before).into_iter().find(|p| p.id == second_id));
    let props = e.ruler_paragraph_properties_at_caret().unwrap();
    assert_eq!(props.left_indent_mm, Some(15.0));
    assert_eq!(props.tabs.unwrap()[0].position_mm, 30.0);
    for _ in 0..2 { assert!(e.undo()); }
    assert_eq!(e.document, before);
    for _ in 0..2 { assert!(e.redo()); }
    assert_eq!(e.document, after);
    e.set_caret(first, 0);
}

#[test]
fn ruler_default_tabs_fall_back_to_normal_without_ignoring_explicit_empty_stops() {
    let mut e = editor("tabs");
    e.document.styles.styles.get_mut(&StyleId::from(model::STYLE_NORMAL)).unwrap()
        .paragraph.default_tab_mm = Some(18.0);
    assert_eq!(e.ruler_paragraph_properties_at_caret().unwrap().default_tab_mm, Some(18.0));
    e.set_tab_settings(Some(vec![]), Some(6.0)).unwrap();
    let props = e.ruler_paragraph_properties_at_caret().unwrap();
    assert_eq!(props.tabs, Some(vec![]));
    assert_eq!(props.default_tab_mm, Some(6.0));
}

#[test]
fn ruler_resolves_named_list_indents_and_keeps_direct_list_overrides() {
    let mut e = editor("nested item");
    let id = model::NodeId::new();
    e.document.styles.list_styles.insert(id.clone(), model::NamedListStyle {
        name: "Nested list".into(), headings: Default::default(),
        definition: model::ListDefinition { id: id.clone(), levels: vec![model::ListLevel {
            level: 1, format: model::ListFormat::Decimal, text: "%2.".into(), start_at: 1,
            left_indent_mm: 18.0, hanging_indent_mm: 5.0,
        }] },
    });
    e.apply_paragraph_properties(&ParagraphProperties {
        list_id: Some(id), list_level: Some(1), ..Default::default()
    }).unwrap();
    let props = e.ruler_paragraph_properties_at_caret().unwrap();
    assert_eq!((props.left_indent_mm, props.first_line_indent_mm), (Some(18.0),Some(-5.0)));
    e.apply_paragraph_properties(&ParagraphProperties {
        left_indent_mm: Some(22.0), first_line_indent_mm: Some(-3.0), ..Default::default()
    }).unwrap();
    let props = e.ruler_paragraph_properties_at_caret().unwrap();
    assert_eq!((props.left_indent_mm, props.first_line_indent_mm), (Some(22.0),Some(-3.0)));
}
