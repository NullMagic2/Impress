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
    assert!(!LinkHit { target: url, hyphenation: false }.follows(false, true));
}
