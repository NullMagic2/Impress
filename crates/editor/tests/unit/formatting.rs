use super::*;
fn editor(text: &str) -> EditorState {
    let mut document = Document::default();
    let p = Paragraph::plain(text);
    let id = p.id.clone();
    document.sections[0].blocks.push(Block::Paragraph(p));
    let mut e = EditorState::new(document); e.set_caret(id, 0); e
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
