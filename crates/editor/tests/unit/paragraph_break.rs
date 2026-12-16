use super::*;

#[test]
fn enter_turns_a_completed_address_into_an_undoable_hyperlink() {
    for (label, target) in [
        ("www.example.org/λέξη?q=1#part", "https://www.example.org/λέξη?q=1#part"),
        ("UOL.com.br", "https://UOL.com.br"),
        ("https://example.org/λέξη?q=1#part", "https://example.org/λέξη?q=1#part"),
    ] {
        let mut doc = Document::default();
        let text = format!("Πριν ({label}).");
        let paragraph = Paragraph::plain(&text);
        let id = paragraph.id.clone();
        doc.sections[0].blocks = vec![Block::Paragraph(paragraph)].into();
        let mut editor = EditorState::new(doc.clone());
        editor.set_caret(id.clone(), text.len());
        editor.split_paragraph().unwrap();

        let paragraph = editor.paragraph(&id).unwrap();
        let [Inline::Text(before), Inline::Hyperlink(link), Inline::Text(after)] =
            paragraph.content.as_slice()
        else { panic!("Expected the URL between plain text and punctuation"); };
        assert_eq!(before.text, "Πριν (");
        assert_eq!(link.target, target);
        assert_eq!(model::inline_text(&link.content), label);
        assert_eq!(after.text, ").");
        assert_eq!(editor.focus_position().unwrap().byte_offset, 0);
        assert!(editor.undo());
        assert_eq!(editor.document, doc);
        assert!(editor.redo());
    }
}
