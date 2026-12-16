use super::*;
use model::Paragraph;

#[test]
fn drop_cap_keeps_accent_and_wraps_only_the_requested_lines() {
    use model::{DropCap, DropCapPosition};
    let first = "Α\u{301}";
    let text = format!("{first}{}", "λφα testing paragraph flow ".repeat(35));
    let mut doc = Document::default();
    for position in [DropCapPosition::Dropped, DropCapPosition::Margin] {
        let mut p = Paragraph::plain(&text);
        p.properties.drop_cap = Some(DropCap { position, lines: 3, distance_mm: 2.0 });
        doc.sections[0].blocks = vec![Block::Paragraph(p)].into();
        let scene = LayoutEngine::default().layout_document(&doc).unwrap();
        let regions = &scene.pages[0].hit_regions;
        let cap = regions.iter().find(|r| r.byte_range == (0..first.len())).unwrap();
        let line_start = |line| regions.iter()
            .filter(|r| r.visual_line == line && r.byte_range.start >= first.len())
            .map(|r| r.rect.x).reduce(f32::min).unwrap();
        assert!(cap.rect.height > 2.0 * regions.iter().find(|r| r.visual_line == 3).unwrap().rect.height);
        let normal = line_start(3);
        for line in 0..3 {
            let start = line_start(line);
            assert!((start - cap.rect.max_x() - 2.0 * MM_TO_PT).abs() < 1.0, "{position:?}, line {line}: {start}, {cap:?}");
            if position == DropCapPosition::Margin { assert!((start - normal).abs() < 1.0); }
            else { assert!(start > normal); }
        }
        assert_eq!(regions.iter().map(|r| r.byte_range.end).max(), Some(text.len()));
    }
}
