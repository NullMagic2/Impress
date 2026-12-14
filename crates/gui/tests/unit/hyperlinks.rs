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
fn greek_link_includes_the_trailing_half_of_its_last_character_but_not_neighbors() {
    let(doc,id,start,end)=document();
    let scene=layout::LayoutEngine::default().layout_document(&doc).unwrap();
    let viewport=ViewportState::default();
    for offset in [start,end-2] {
        let p=point(&scene,&viewport,&id,offset,0.85);
        assert_eq!(target_at(&doc,&scene,&viewport,p).as_ref().map(|hit|hit.target.as_str()),Some("https://example.org/real-target"));
    }
    for offset in [start-1,end,end+1] {
        assert_eq!(target_at(&doc,&scene,&viewport,point(&scene,&viewport,&id,offset,0.85)),None);
    }
    let p=point(&scene,&viewport,&id,start,0.5);
    assert_eq!(target_at(&doc,&scene,&viewport,Point::new(p.x,p.y+50.0)),None,"blank paper must not snap to a URL");
}
#[test]
fn wrapped_links_in_table_cells_work_after_zoom_and_scrolling() {
    let(mut doc,id,start,_)=document();
    let paragraph=doc.sections[0].blocks[0].clone();
    let Block::Paragraph(mut p)=paragraph else{unreachable!()};
    let Inline::Hyperlink(h)=&mut p.content[1]else{unreachable!()};
    let label="Ελληνικά ".repeat(40);let label=label.trim_end();
    h.content=vec![Inline::Text(TextRun::plain(label))].into();
    let label_end=start+label.len();
    doc.sections[0].blocks=vec![Block::Table(model::Table{id:NodeId::new(),properties:Default::default(),rows:vec![model::TableRow{
        id:NodeId::new(),cells:vec![model::TableCell{id:NodeId::new(),blocks:vec![Block::Paragraph(p)].into(),column_span:1,row_span:1,width_mm:None,shading:None,borders:None,vertical_alignment:Default::default(), margins: None, text_direction: None}],repeat_as_header:false,allow_break_across_pages:true,height_mm:None,
    }]})].into();
    let scene=layout::LayoutEngine::default().layout_document(&doc).unwrap();
    let viewport=ViewportState{dpi:144.0,zoom:1.7,scroll_px:Point::new(17.0,40.0),..Default::default()};
    assert_eq!(target_at(&doc,&scene,&viewport,point(&scene,&viewport,&id,label_end-2,0.8)).as_ref().map(|hit|hit.target.as_str()),Some("https://example.org/real-target"));
}
#[test]
fn url_validation_keeps_email_and_web_urls_and_rejects_commands() {
    for target in ["https://example.org/a?q=b#part","HTTP://example.org","mailto:person@example.org"] {assert_eq!(browser_url(target).unwrap(),target);}
    for target in ["javascript:alert(1)","data:text/html,test","file:///tmp/program","https://example.org/\n--flag",""] {assert!(browser_url(target).is_err());}
}

#[test]
fn entered_www_address_links_at_the_caret_with_the_typed_label() {
    let label = "www.example.org/λέξη?q=1#part";
    let target = entered_web_address(label).unwrap();
    assert_eq!(target, format!("https://{label}"));
    assert!(entered_web_address("www.example.org@other.example").is_err());
    assert!(entered_web_address("www.").is_err());
    assert_eq!(
        entered_web_address("mailto:person@example.org").unwrap(),
        "mailto:person@example.org"
    );

    let mut doc = Document::default();
    let paragraph = Paragraph::plain("Πριν μετά");
    let id = paragraph.id.clone();
    doc.sections[0].blocks = vec![Block::Paragraph(paragraph)].into();
    let mut editor = editor::EditorState::new(doc);
    let offset = "Πριν ".len();
    editor.set_caret(id.clone(), offset);
    editor.insert_hyperlink_with_label(&target, label).unwrap();

    let paragraphs = model::document_paragraphs(&editor.document);
    let [Inline::Text(before), Inline::Hyperlink(link), Inline::Text(after)] =
        paragraphs[0].content.as_slice()
    else {
        panic!("Expected a link between the existing runs");
    };
    assert_eq!(before.text, "Πριν ");
    assert_eq!(link.target.as_str(), target.as_ref());
    assert_eq!(model::inline_text(&link.content), label);
    assert_eq!(after.text, "μετά");
    assert_eq!(editor.selection.as_ref().unwrap().focus.byte_offset, offset + label.len());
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
fn addresses_with_spaces_keep_their_display_text_and_encode_the_destination() {
    assert_eq!(entered_web_address("UOL.com.br").unwrap(), "https://UOL.com.br");
    assert_eq!(entered_web_address("UOL.com.br/a b").unwrap(), "https://UOL.com.br/a%20b");
    assert!(entered_web_address("worksheet.docx").is_err());
    assert_eq!(
        entered_web_address(" www.example.org/Greek lesson.pdf?q=two words&x=a%20b#page 4 ").unwrap(),
        "https://www.example.org/Greek%20lesson.pdf?q=two%20words&x=a%20b#page%204",
    );
    assert!(entered_web_address("https://exam ple.org/path").is_err());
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
