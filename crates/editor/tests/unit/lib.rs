use super::*;

fn editor_with(text: &str) -> EditorState {
    let mut doc = Document::default();
    let p = Paragraph::plain(text);
    let id = p.id.clone();
    doc.sections[0].blocks.push(Block::Paragraph(p));
    let mut editor = EditorState::new(doc);
    editor.set_caret(id, text.len());
    editor
}

#[test]
fn undo_back_to_saved_history_is_clean() {
    let mut e = editor_with("Hi");
    e.insert_text("!").unwrap();
    e.mark_saved();
    assert!(!e.dirty);
    e.insert_text("?").unwrap();
    assert!(e.dirty);
    assert!(e.undo());
    assert!(!e.dirty);
    assert!(e.redo());
    assert!(e.dirty);
}
