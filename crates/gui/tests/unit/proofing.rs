use super::*;
use model::{Block,Document,Paragraph,CharacterProperties};
fn editor(text:&str)->EditorState {
    let mut document=Document::default();let p=Paragraph::plain(text);let id=p.id.clone();
    document.sections[0].blocks=vec![Block::Paragraph(p)].into();
    let mut editor=EditorState::new(document);editor.set_caret(id,text.len());editor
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
