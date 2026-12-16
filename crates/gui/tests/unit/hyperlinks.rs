use super::*;
use model::{Block,Hyperlink,Inline,Paragraph,TextRun};

fn document()->(Document,String,usize,usize) {
    let mut document=Document::default();
    let mut paragraph=Paragraph::plain("");let id=paragraph.id.0.clone();
    let prefix="Before ";let label="Ελληνικά";
    paragraph.content=vec![Inline::Text(TextRun::plain(prefix)),Inline::Hyperlink(Hyperlink {
        id:NodeId::new(),target:"https://example.org/real-target".into(),
        content:vec![Inline::Text(TextRun::plain(label))].into(),
    }),Inline::Text(TextRun::plain(" after"))].into();
    document.sections[0].blocks=vec![Block::Paragraph(paragraph)].into();
    (document,id,prefix.len(),prefix.len()+label.len())
}
fn point(scene:&render::VectorDocument,viewport:&ViewportState,id:&str,offset:usize,fraction:f32)->Point {
    for (page,p) in scene.pages.iter().enumerate(){for region in &p.hit_regions {
        if region.node_id!=id{continue;}
        if let Some(pair)=region.caret_stops.windows(2).find(|p|p[0].byte_offset==offset){
            let x=pair[0].x_pt+(pair[1].x_pt-pair[0].x_pt)*fraction;
            return viewport.page_point_to_view(scene,page,Point::new(x,region.rect.y+region.rect.height/2.0)).unwrap();
        }
    }}
    panic!("No rendered glyph at {offset}");
}
#[test]
fn bare_url_wraps_after_a_label_but_copies_and_opens_as_one_address() {
    let url = format!("https://example.org/{}?utm_source=test#page=8", "abcdef12345".repeat(30));
    let prefix = "Σύνδεση: ";
    let mut doc = Document::default();
    let mut paragraph = Paragraph::plain(&format!("{prefix}{url}."));
    paragraph.properties.hyphenation = Some(true);
    let id = paragraph.id.clone();
    doc.sections[0].blocks = vec![Block::Paragraph(paragraph)].into();
    let scene = layout::LayoutEngine::default().layout_document(&doc).unwrap();
    let viewport = ViewportState::default();
    let start = point(&scene, &viewport, &id.0, prefix.len(), 0.4);
    assert_eq!(point(&scene, &viewport, &id.0, 0, 0.4).y, start.y);
    let last = point(&scene, &viewport, &id.0, prefix.len() + url.len() - 1, 0.4);
    assert!(last.y > start.y);
    let hit = target_at(&doc, &scene, &viewport, last).unwrap();
    assert_eq!(hit.target, url);
    assert!(hit.follows(false, true));
    let mut editor = editor::EditorState::new(doc);
    editor.set_caret(id.clone(), prefix.len());
    editor.extend_selection(id, prefix.len() + url.len());
    assert_eq!(editor.selected_text().as_deref(), Some(url.as_str()));
    assert!(!LinkHit { target: url, hyphenation: false, location: None }.follows(false, true));
}

#[test]
fn right_click_identity_edits_and_unlinks_a_url_without_losing_its_format() {
    use format::DocumentFormat;
    let url = "https://example.org/real-target";
    let (mut doc, id, start, _) = document();
    let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] else { unreachable!() };
    let Inline::Hyperlink(h) = &mut p.content[1] else { unreachable!() };
    let Inline::Text(run) = &mut h.content[0] else { unreachable!() };
    run.text = url.into();
    run.properties.bold = Some(true);
    let scene = layout::LayoutEngine::default().layout_document(&doc).unwrap();
    let viewport = ViewportState::default();
    let hit = target_at(&doc, &scene, &viewport, point(&scene, &viewport, &id, start + 3, 0.5)).unwrap();
    let link = hit.location.unwrap();
    let mut editor = editor::EditorState::new(doc);
    editor.set_caret(link.paragraph.clone(), start + 2);
    editor.update_hyperlink(&link.paragraph, &link.link, url, "Νέα ετικέτα").unwrap();
    let edited = link.resolve(&editor.document).unwrap();
    assert_eq!(model::inline_text(&edited.content), "Νέα ετικέτα");
    assert!(matches!(&edited.content[0], Inline::Text(run) if run.properties.bold == Some(true)));
    assert!(editor.undo());
    editor.remove_hyperlink(&link.paragraph, &link.link).unwrap();
    assert!(link.resolve(&editor.document).is_none());
    let text = format!("Before {url} after");
    assert_eq!(editor.paragraph_text(&link.paragraph).as_deref(), Some(text.as_str()));
    let format = docx::DocxFormat;
    let mut bytes = std::io::Cursor::new(Vec::new());
    format.export(&editor.document, &mut bytes).unwrap();
    bytes.set_position(0);
    let reopened = format.import(&mut bytes).unwrap();
    for doc in [&editor.document, &reopened] {
        let para = model::document_paragraphs(doc)[0];
        assert!(matches!(&para.content[1], Inline::Text(run) if run.text == url && run.properties.bold == Some(true)
            && run.properties.suppress_implicit_link));
        let scene = layout::LayoutEngine::default().layout_document(doc).unwrap();
        assert!(target_at(doc, &scene, &viewport, point(&scene, &viewport, &para.id.0, start + 3, 0.5)).is_none());
    }
    assert!(editor.undo());
    assert!(link.resolve(&editor.document).is_some());
}
