use super::*;
#[test]
fn inserting_a_paragraph_before_a_picture_anchor_follows_the_original_text() {
    let paragraph = Paragraph::plain("Photo description");
    let owner = paragraph.id.clone();
    let mut doc = Document::default();
    doc.sections[0].blocks = vec![Block::Paragraph(paragraph)].into();
    let mut editor = EditorState::new(doc);
    editor.set_caret(owner.clone(), 0);
    editor.insert_inline_image("image/png".into(), None, vec![137,80,78,71,13,10,26,10], 20.0, 10.0, None).unwrap();
    let picture = match &editor.document.sections[0].blocks[0] {
        Block::Paragraph(p) => p.content.iter().find_map(|i| match i {
            Inline::Image(image) => Some(image.id.clone()), _ => None,
        }).unwrap(),
        _ => unreachable!(),
    };
    editor.set_floating_wrap(&picture, model::ImageWrap::TopAndBottom).unwrap();
    editor.set_caret(owner.clone(), 0);
    editor.split_paragraph().unwrap();
    let new_owner = editor.selection.as_ref().unwrap().focus.node_id.clone();
    assert_ne!(new_owner, owner);
    assert_eq!(editor.picture_anchor(&picture).unwrap().paragraph, new_owner);
    assert!(editor.undo());
    assert_eq!(editor.picture_anchor(&picture).unwrap().paragraph, owner);
    assert!(editor.redo());
    assert_eq!(editor.picture_anchor(&picture).unwrap().paragraph, new_owner);
}
