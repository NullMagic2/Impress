use super::*;
use model::{Block,Document,Paragraph,CharacterProperties,Style,StyleId,StyleKind};
fn editor(text:&str)->EditorState {
    let mut document=Document::default();let p=Paragraph::plain(text);let id=p.id.clone();
    document.sections[0].blocks=vec![Block::Paragraph(p)].into();
    let mut editor=EditorState::new(document);editor.set_caret(id,text.len());editor
}
#[test]
fn greek_text_uses_greek_instead_of_the_inherited_english_default() {
    let e=editor("Γενετική μηχανή: ο νέος ορίζοντας στην αναγεννητική ιατρική");
    let input=snapshot(&e,"en-US",false).unwrap();
    assert!(!input.fragments.is_empty());assert!(input.fragments.iter().all(|f|f.language=="el-GR"));
    assert_eq!(selection_language(&e,"en-US").as_deref(),Some("el-GR"));
}
#[test]
fn mixed_greek_english_and_combining_accents_preserve_the_source_offsets() {
    let text="Hello, μηχανή — ἄνθρωπος μηχανη\u{301} world";
    let e=editor(text);let input=snapshot(&e,"en-US",false).unwrap();
    let restored=input.fragments.iter().map(|f|f.text.as_str()).collect::<String>();assert_eq!(restored,text);
    for f in &input.fragments {assert_eq!(&text[f.start..f.start+f.text.len()],f.text);}
    let greek=input.fragments.iter().find(|f|f.text.contains("μηχανή")).unwrap();assert_eq!(greek.language,"el-GR");
    let english=input.fragments.iter().find(|f|f.text.contains("world")).unwrap();assert_eq!(english.language,"en");
}
#[test]
fn direct_language_choice_is_respected_even_for_greek_characters() {
    let mut e=editor("μηχανή");e.select_all();
    e.apply_character_properties(&CharacterProperties{language:Some("en-GB".into()),..Default::default()}).unwrap();
    let input=snapshot(&e,"el-GR",false).unwrap();assert!(input.fragments.iter().all(|f|f.language=="en-GB"));
    assert_eq!(selection_language(&e,"el-GR").as_deref(),Some("en-GB"));
}
#[test]
fn explicit_language_in_a_named_style_is_respected() {
    let mut e=editor("μηχανή");let id=StyleId::from("test.english");
    e.put_style(Style{id:id.clone(),name:"English quote".into(),kind:StyleKind::Paragraph,based_on:Some(StyleId::from(model::STYLE_NORMAL)),next_style:None,
        character:CharacterProperties{language:Some("en-GB".into()),..Default::default()},paragraph:Default::default(),formatting:Default::default()}).unwrap();
    e.apply_paragraph_style(id).unwrap();
    assert!(snapshot(&e,"el-GR",false).unwrap().fragments.iter().all(|f|f.language=="en-GB"));
}
#[test]
fn selection_clipping_and_caret_language_follow_the_greek_word() {
    let text="Hello μηχανή world";let mut e=editor(text);let id=e.focus_position().unwrap().node_id;
    let start=text.find("μηχανή").unwrap();let end=start+"μηχανή".len();
    e.set_caret(id.clone(),start);e.extend_selection(id.clone(),end);
    let input=snapshot(&e,"en-US",true).unwrap();assert_eq!(input.fragments.len(),1);
    assert_eq!(input.fragments[0].start,start);assert_eq!(input.fragments[0].text,"μηχανή");
    assert_eq!(selection_language(&e,"en-US").as_deref(),Some("el-GR"));
    e.set_caret(id,start+"μη".len());assert_eq!(selection_language(&e,"en-US").as_deref(),Some("el-GR"));
}
#[test]
fn missing_greek_dictionary_never_selects_an_english_dictionary() {
    assert_eq!(installed_language("el-GR",&["en-US".into()]),"el-GR");
    assert_eq!(installed_language("el-GR",&["el".into(),"en-US".into()]),"el");
}
#[cfg(target_os="linux")]
#[test]
fn installed_greek_dictionary_accepts_the_reported_word_and_offers_greek_corrections() {
    let installed=spelling::system_languages().unwrap_or_default();
    if spelling::dictionary_language("el-GR",&installed).is_none(){eprintln!("Greek system dictionary unavailable; provider test skipped");return;}
    let e=editor("μηχανή μηχανννή");let input=snapshot(&e,"en-US",false).unwrap();
    let report=check(input,&Dictionary::default()).unwrap();assert!(report.warnings.is_empty(),"{:?}",report.warnings);
    assert!(!report.issues.iter().any(|i|i.word=="μηχανή"));
    let issue=report.issues.iter().find(|i|i.word=="μηχανννή").expect("Greek typo must be checked");
    assert!(greek_language(&issue.language));
    assert!(issue.suggestions.iter().any(|s|s.chars().any(|c|c.script()==Script::Greek)),"{:?}",issue.suggestions);
    assert_eq!(&"μηχανή μηχανννή"[issue.start..issue.end],issue.word);
}

#[test]
fn choosing_the_language_for_future_typing_is_reflected_at_the_caret() {
    let mut e=editor("Hello");
    e.apply_character_properties(&CharacterProperties{language:Some("el-GR".into()),..Default::default()}).unwrap();
    assert_eq!(selection_language(&e,"en-US").as_deref(),Some("el-GR"));
}

#[test]
fn enter_keeps_inferred_greek_dictionary_on_blank_lines_and_following_style() {
    let mut document=Document::default();let mut p=Paragraph::plain("Ελληνική γλώσσα");
    p.style=Some(model::StyleId::from(model::STYLE_HEADING_1));
    let id=p.id.clone();document.sections[0].blocks.push(model::Block::Paragraph(p));
    let mut e=EditorState::new(document);e.set_caret(id,"Ελληνική γλώσσα".len());
    let language=selection_language(&e,"en-US");assert_eq!(language.as_deref(),Some("el-GR"));
    e.split_paragraph_with_language(language.as_deref()).unwrap();
    assert_eq!(selection_language(&e,"en-US").as_deref(),Some("el-GR"));
    e.insert_text("καλημέρα").unwrap();e.split_paragraph().unwrap();
    assert_eq!(selection_language(&e,"en-US").as_deref(),Some("el-GR"));
}

#[test]
fn imported_default_style_role_does_not_override_greek_detection_or_enter() {
    use format::DocumentFormat;
    use std::io::Cursor;
    let mut document=Document::default();
    let normal=StyleId::from("ArbitraryBodyId");
    let mut base=document.styles.get(&StyleId::from(model::STYLE_NORMAL)).unwrap().clone();
    base.id=normal.clone();base.name="Προεπιλογή".into();base.character.language=Some("en-US".into());
    document.styles.default_paragraph_style=Some(normal.clone());
    document.styles.styles.insert(normal.clone(),base);
    let heading=StyleId::from("ImportedHeading");
    document.styles.styles.insert(heading.clone(),Style{id:heading.clone(),name:"Heading".into(),kind:StyleKind::Paragraph,
        based_on:Some(normal.clone()),next_style:Some(normal),character:CharacterProperties::default(),paragraph:Default::default(),formatting:Default::default()});
    let mut p=Paragraph::plain("Ελληνική γλώσσα");p.style=Some(heading);document.sections[0].blocks=vec![Block::Paragraph(p)].into();
    let mut bytes=Cursor::new(Vec::new());docx::DocxFormat.export(&document,&mut bytes).unwrap();
    let imported=docx::DocxFormat.import(&mut bytes).unwrap();
    let id=model::document_paragraphs(&imported)[0].id.clone();let mut e=EditorState::new(imported);e.set_caret(id,"Ελληνική γλώσσα".len());
    let language=selection_language(&e,"en-US");assert_eq!(language.as_deref(),Some("el-GR"));
    e.split_paragraph_with_language(language.as_deref()).unwrap();
    assert_eq!(selection_language(&e,"en-US").as_deref(),Some("el-GR"));
}

#[test]
fn changing_dictionary_preserves_justified_lines_glyphs_and_caret_stops() {
    let text = "AVoffice Ελληνική γλώσσα internationalization ".repeat(12);
    let mut editor = editor(&text);
    editor.apply_paragraph_properties(&model::ParagraphProperties {
        alignment: Some(model::ParagraphAlignment::Justify),
        ..Default::default()
    }).unwrap();
    editor.select_all();
    editor.apply_character_properties(&CharacterProperties {
        font_size_pt: Some(16.0), bold: Some(true), ..Default::default()
    }).unwrap();
    let typst = format_typst::export_structured(&editor.document);
    let baseline = layout::LayoutEngine::default().layout_document(&editor.document).unwrap();
    assert!(baseline.pages[0].hit_regions.iter().any(|r| r.visual_line > 0));
    let id = editor.focus_position().unwrap().node_id;
    for (start, end, dictionary) in [(1, 4, "fr-FR"), (0, text.len(), "el-GR")] {
        editor.set_caret(id.clone(), start);
        editor.extend_selection(id.clone(), end);
        editor.apply_character_properties(&CharacterProperties {
            proofing_language: Some(dictionary.into()),
            ..Default::default()
        }).unwrap();
        assert_eq!(selection_language(&editor, "en-US").as_deref(), Some(dictionary));
        assert_eq!(format_typst::export_structured(&editor.document), typst);
        let result = layout::LayoutEngine::default().layout_document(&editor.document).unwrap();
        assert_eq!(baseline.pages.len(), result.pages.len());
        for (before, after) in baseline.pages.iter().zip(&result.pages) {
            assert!(before.commands == after.commands, "drawing commands changed");
            assert!(before.hit_regions == after.hit_regions, "line breaks or caret stops changed");
        }
    }
}

#[test]
fn dictionary_and_text_language_are_independent_after_save() {
    use format::DocumentFormat;
    use std::io::Cursor;
    for language in [None, Some("en-GB".to_owned())] {
        let mut editor = editor("AVoffice");
        editor.select_all();
        editor.apply_character_properties(&CharacterProperties {
            language: language.clone(),
            proofing_language: Some("el-GR".into()),
            ..Default::default()
        }).unwrap();
        for format in [&docx::DocxFormat as &dyn DocumentFormat, &format_native::NativeImpressFormat] {
            let mut file = Cursor::new(Vec::new());
            format.export(&editor.document, &mut file).unwrap();
            file.set_position(0);
            let loaded = format.import(&mut file).unwrap();
            let p = model::document_paragraphs(&loaded)[0];
            let model::Inline::Text(run) = &p.content[0] else { panic!("missing text") };
            assert_eq!(run.properties.language, language);
            assert_eq!(run.properties.proofing_language.as_deref(), Some("el-GR"));
        }
    }
}
