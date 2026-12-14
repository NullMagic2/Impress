use super::*;

fn sample(size: Option<f32>) -> (EditorState, NodeId) {
    let mut doc = Document::default();
    let mut p = Paragraph::plain("Body αβ");
    if let Inline::Text(run) = &mut p.content[0] {
        run.properties = CharacterProperties { font_size_pt: size, font_family: Some("Neo Aegean".into()),
            italic: Some(true), language: Some("el-GR".into()), ..Default::default() };
    }
    let id = p.id.clone();doc.sections[0].blocks.push(Block::Paragraph(p));
    let mut e = EditorState::new(doc);e.set_caret(id.clone(), "Body αβ".len());(e, id)
}
fn assert_size(e: &EditorState, size: f32) { assert_eq!(e.formatting_summary().character.font_size_pt, Some(size)); }

#[test]
fn enter_keeps_direct_format_on_blank_lines_after_movement_undo_and_reload() {
    let (mut e, first) = sample(Some(18.0));let original = e.document.clone();
    e.split_paragraph().unwrap();let second = e.focus_position().unwrap().node_id;
    let split = e.document.clone();assert_size(&e,18.0);
    e.set_caret(first.clone(), 0);e.set_caret(second.clone(),0);assert_size(&e,18.0);
    assert_eq!(e.typing_properties.font_family.as_deref(),Some("Neo Aegean"));
    assert_eq!(e.typing_properties.language.as_deref(),Some("el-GR"));
    assert!(e.undo());assert_eq!(e.document,original);assert!(!e.can_undo());
    assert!(e.redo());assert_eq!(e.document,split);assert_size(&e,18.0);
    let mut reopened = EditorState::new(e.document.clone());reopened.set_caret(second.clone(),0);assert_size(&reopened,18.0);
    reopened.split_paragraph().unwrap();let third=reopened.focus_position().unwrap().node_id;
    reopened.set_caret(third,0);assert_size(&reopened,18.0);reopened.insert_text("Next").unwrap();assert_size(&reopened,18.0);
    assert_eq!(reopened.paragraph(&first),e.paragraph(&first));
}

#[test]
fn enter_retains_pending_size_and_character_style_without_flattening_paragraph_style() {
    let (mut e, _) = sample(None);
    let mut style = e.document.styles.get(&StyleId::from(STYLE_NORMAL)).unwrap().clone();
    style.character.font_size_pt=Some(16.0);e.put_style(style).unwrap();
    e.split_paragraph().unwrap();assert_size(&e,16.0);
    let id=e.focus_position().unwrap().node_id;e.set_caret(id,0);
    assert_eq!(e.typing_properties.font_size_pt,None,"named size stays linked to the style");
    let mut style=e.document.styles.get(&StyleId::from(STYLE_NORMAL)).unwrap().clone();style.character.font_size_pt=Some(20.0);e.put_style(style).unwrap();assert_size(&e,20.0);
    let character=StyleId::new();let style=model::Style{id:character.clone(),name:"Custom character".into(),kind:model::StyleKind::Character,
        based_on:None,next_style:None,character:CharacterProperties{bold:Some(true),..Default::default()},paragraph:Default::default(),formatting:Default::default()};
    e.put_style(style).unwrap();e.apply_named_style(&character,false).unwrap();
    e.apply_character_properties(&CharacterProperties{font_size_pt:Some(24.0),..Default::default()}).unwrap();
    e.split_paragraph().unwrap();let id=e.focus_position().unwrap().node_id;e.set_caret(id,0);
    assert_size(&e,24.0);assert_eq!(e.typing_style,Some(character));
}

#[test]
fn heading_split_keeps_style_in_the_middle_and_honors_configured_following_style_at_end() {
    let (mut e, first) = sample(Some(14.0));
    let mut p=e.paragraph(&first).unwrap().clone();p.style=Some(StyleId::from(STYLE_HEADING_1));p.properties.left_indent_mm=Some(8.0);e.replace_paragraph(&p).unwrap();
    e.set_caret(first.clone(),5);e.split_paragraph().unwrap();let tail=e.focus_position().unwrap().node_id;
    assert_eq!(e.paragraph(&tail).unwrap().style,p.style);assert_eq!(e.paragraph(&tail).unwrap().properties,p.properties);assert_size(&e,14.0);
    e.set_caret(tail,"αβ".len());e.split_paragraph().unwrap();let body=e.focus_position().unwrap().node_id;
    assert_eq!(e.paragraph(&body).unwrap().style,Some(StyleId::from(STYLE_NORMAL)));assert_size(&e,11.0);
    assert_eq!(e.typing_properties.font_size_pt,None);assert_eq!(e.typing_style,None);
}

#[test]
fn enter_replacing_selected_text_preserves_format_and_is_one_undo() {
    let (mut e,first)=sample(Some(17.0));e.set_caret(first.clone(),5);e.extend_selection(first.clone(),"Body αβ".len());
    let before=e.document.clone();e.split_paragraph().unwrap();let tail=e.focus_position().unwrap().node_id;
    e.set_caret(tail,0);assert_size(&e,17.0);assert_eq!(e.paragraph_text(&first).as_deref(),Some("Body "));
    assert!(e.undo());assert_eq!(e.document,before);assert!(!e.can_undo());
}

#[test]
fn enter_in_tables_and_notes_retains_the_same_blank_paragraph_format() {
    let (mut e,first)=sample(Some(19.0));let p=e.paragraph(&first).unwrap().clone();
    let table=model::Table{id:NodeId::new(),properties:Default::default(),rows:vec![model::TableRow{id:NodeId::new(),repeat_as_header:false,allow_break_across_pages:true,height_mm:None,
        cells:vec![model::TableCell{id:NodeId::new(),blocks:vec![Block::Paragraph(p)].into(),column_span:1,row_span:1,width_mm:None,shading:None,borders:None,vertical_alignment:Default::default(), margins: None, text_direction: None}]}]};
    e.document.sections[0].blocks=vec![Block::Table(table)].into();e.set_caret(first,"Body αβ".len());e.split_paragraph().unwrap();
    let id=e.focus_position().unwrap().node_id;e.set_caret(id,0);assert_size(&e,19.0);
    let (mut e,_) = sample(Some(19.0));e.insert_footnote("note").unwrap();let note=e.document.review.footnotes.keys().next().unwrap().clone();e.enter_footnote(&note).unwrap();
    e.move_end(false);e.apply_character_properties(&CharacterProperties{font_size_pt:Some(21.0),..Default::default()}).unwrap();e.split_paragraph().unwrap();
    let id=e.focus_position().unwrap().node_id;e.set_caret(id,0);assert_size(&e,21.0);assert!(e.undo());assert!(e.redo());assert_size(&e,21.0);
}

#[test]
fn following_style_changes_font_but_keeps_the_active_proofing_language() {
    let (mut e, first) = sample(Some(24.0));
    let mut p = e.paragraph(&first).unwrap().clone(); p.style = Some(StyleId::from(STYLE_HEADING_1));
    e.replace_paragraph(&p).unwrap(); e.set_caret(first, "Body αβ".len());
    e.split_paragraph().unwrap(); let second = e.focus_position().unwrap().node_id;
    assert_eq!(e.paragraph(&second).unwrap().style, Some(StyleId::from(STYLE_NORMAL)));
    assert_size(&e, 11.0);
    assert_eq!(e.typing_properties.language.as_deref(), Some("el-GR"));
    e.insert_text("Ελληνικά").unwrap(); e.split_paragraph().unwrap();
    let third = e.focus_position().unwrap().node_id;
    e.set_caret(third.clone(), 0);
    assert_eq!(e.typing_properties.language.as_deref(), Some("el-GR"));
    let mut reopened = EditorState::new(e.document.clone()); reopened.set_caret(third, 0);
    assert_eq!(reopened.typing_properties.language.as_deref(), Some("el-GR"));
    assert!(e.undo()); assert!(e.redo());
    assert_eq!(e.typing_properties.language.as_deref(), Some("el-GR"));
}
#[test]
fn inferred_language_survives_empty_lines_without_changing_existing_runs() {
    let (mut e, first) = sample(None);
    let mut p = e.paragraph(&first).unwrap().clone();
    if let Inline::Text(run) = &mut p.content[0] { run.properties.language = None; }
    e.replace_paragraph(&p).unwrap(); e.set_caret(first.clone(), "Body αβ".len());
    e.split_paragraph_with_language(Some("el-GR")).unwrap();
    e.split_paragraph().unwrap(); let last = e.focus_position().unwrap().node_id;
    e.set_caret(last, 0);
    assert_eq!(e.typing_properties.proofing_language.as_deref(), Some("el-GR"));
    assert_eq!(e.paragraph(&first).unwrap(), &p);
}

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

#[test]
fn enter_inside_an_address_does_not_link_a_partial_url() {
    let mut doc = Document::default();
    let paragraph = Paragraph::plain("www.example.org/path");
    let id = paragraph.id.clone();
    doc.sections[0].blocks = vec![Block::Paragraph(paragraph)].into();
    let mut editor = EditorState::new(doc);
    editor.set_caret(id.clone(), "www.example.org".len());
    editor.split_paragraph().unwrap();
    assert!(matches!(editor.paragraph(&id).unwrap().content.as_slice(), [Inline::Text(_)]));
}

#[test]
fn a_custom_link_label_replaces_the_selection_in_one_undo_step() {
    let (mut editor, id) = sample(None);
    editor.set_caret(id.clone(), "Body ".len());
    editor.extend_selection(id.clone(), "Body αβ".len());
    let before = editor.document.clone();
    editor.insert_hyperlink_with_label("https://example.org", "Example").unwrap();
    let [Inline::Text(prefix), Inline::Hyperlink(link)] = editor.paragraph(&id).unwrap().content.as_slice()
    else { panic!("Expected a custom link label after the unchanged prefix"); };
    assert_eq!(prefix.text, "Body ");
    assert_eq!(link.target, "https://example.org");
    assert_eq!(model::inline_text(&link.content), "Example");
    assert!(editor.undo());
    assert_eq!(editor.document, before);
}

#[test]
fn typing_space_links_the_finished_url_but_not_the_space() {
    let mut doc = Document::default();
    let text = "Βλ. (www.example.org/Greek%20lesson.pdf).";
    let paragraph = Paragraph::plain(text);
    let id = paragraph.id.clone();
    doc.sections[0].blocks = vec![Block::Paragraph(paragraph)].into();
    let mut editor = EditorState::new(doc.clone());
    editor.set_caret(id.clone(), text.len());
    editor.insert_text(" ").unwrap();
    let [Inline::Text(before), Inline::Hyperlink(link), Inline::Text(after)] =
        editor.paragraph(&id).unwrap().content.as_slice() else { panic!("Expected the URL to be linked"); };
    assert_eq!(before.text, "Βλ. (");
    assert_eq!(link.target, "https://www.example.org/Greek%20lesson.pdf");
    assert_eq!(model::inline_text(&link.content), "www.example.org/Greek%20lesson.pdf");
    assert_eq!(after.text, "). ");
    assert_eq!(editor.focus_position().unwrap().byte_offset, text.len() + 1);
    assert!(editor.undo());
    assert_eq!(editor.document, doc);
    assert!(editor.redo());
}

#[test]
fn removing_a_bare_domain_hyperlink_does_not_recreate_it_on_space_or_enter() {
    let (mut editor, id) = sample(None);
    editor.set_caret(id.clone(), "Body αβ".len());
    editor.insert_text(" UOL.com.br").unwrap();
    editor.insert_text(" ").unwrap();
    let link = editor.paragraph(&id).unwrap().content.iter().find_map(|inline| match inline {
        Inline::Hyperlink(link) => Some(link.id.clone()), _ => None,
    }).unwrap();
    editor.remove_hyperlink(&id, &link).unwrap();
    let at = editor.paragraph_text(&id).unwrap().find("UOL.com.br").unwrap() + "UOL.com.br".len();
    editor.set_caret(id.clone(), at);
    editor.insert_text(" ").unwrap();
    editor.set_caret(id.clone(), at);
    editor.split_paragraph().unwrap();
    assert!(editor.paragraph(&id).unwrap().content.iter().all(|inline| matches!(inline, Inline::Text(_))));
}
