use super::*;
fn prepared(spec:&[(NodeId,Vec<f32>)])->PreparedNotes{
    let fragments=spec.iter().map(|(id,heights)|{
        let marker=PreparedMarker{commands:Vec::new(),width:0.0,gap:0.0};
        (id.clone(),PreparedNote{atoms:heights.iter().map(|h|PreparedCellFragment{height:*h,commands:Vec::new(),hit_regions:Vec::new(),object_regions:Vec::new()}).collect(),first:Some(marker.clone()),continued:marker})
    }).collect();PreparedNotes{references:Vec::new(),fragments}
}
#[test]fn long_note_places_every_line_once_in_order(){
    let id=NodeId::new();let p=prepared(&[(id.clone(),vec![20.0;100])]);let g=SectionGeometry::new(&Section::default());
    let plan=p.plan(&[vec![id.clone()]],&g).unwrap();assert!(plan.pages.len()>1);
    let lines=plan.pages.iter().flatten().flat_map(|piece|piece.start..piece.end).collect::<Vec<_>>();assert_eq!(lines,(0..100).collect::<Vec<_>>());
    assert!(plan.reserves.iter().all(|h|*h<=g.column_height()*0.60+0.01));
}

#[test]
fn note_number_shares_the_first_text_line_without_changing_link_offsets() {
    for kind in [model::NoteKind::Footnote, model::NoteKind::Endnote] {
        let mut doc = Document::default();
        let id = NodeId::new();
        let url = format!("https://example.org/{}", "long-path/".repeat(30));
        let mut note = Paragraph::plain("Σύνδεση: ");
        note.content.push(Inline::Hyperlink(model::Hyperlink {
            id: NodeId::new(), target: url.clone(), content: Paragraph::plain(&url).content,
        }));
        let note_id = note.id.clone();
        doc.review.footnotes.insert(id.clone(), Footnote {
            id: id.clone(), kind, blocks: vec![Block::Paragraph(note)].into(),
        });
        let mut body = Paragraph::plain("See note");
        body.content.push(Inline::Field(model::Field {
            id: NodeId::new(), kind: FieldKind::FootnoteReference { note: id },
            display_text: None, color: None,
        }));
        doc.sections[0].blocks.push(Block::Paragraph(body));
        let layout = LayoutEngine::default().layout_document(&doc).unwrap();
        let page = layout.pages.iter().find(|page| page.hit_regions.iter().any(|hit| hit.node_id == note_id.0)).unwrap();
        let hits: Vec<_> = page.hit_regions.iter().filter(|hit| hit.node_id == note_id.0).collect();
        let first = hits.iter().find(|hit| hit.byte_range.start == 0).unwrap();
        let numbers: Vec<_> = page.commands.iter().filter_map(|cmd| match cmd.unclipped().0 {
            DrawCommand::TextRun(run) if run.actual_text.as_deref() == Some("1.") => Some(run.bounds),
            _ => None,
        }).collect();
        assert_eq!(numbers.len(), 1);
        let mark = numbers[0];
        assert!(mark.max_x() <= first.rect.x + 0.1);
        assert!(mark.y < first.rect.max_y() && mark.max_y() > first.rect.y, "{kind:?}: {mark:?}, {:?}", first.rect);
        assert!(hits.iter().any(|hit| hit.visual_line > 0));
        assert_eq!(hits.iter().map(|hit| hit.byte_range.end).max(), Some("Σύνδεση: ".len() + url.len()));
    }
}
