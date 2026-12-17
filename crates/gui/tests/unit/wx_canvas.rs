use super::*;
use render::{Size, VectorTextRun};

fn typing_page(length: usize) -> Arc<VectorDocument> { typing_doc(length, 1) }

fn typing_doc(length: usize, pages: usize) -> Arc<VectorDocument> {
    let outline = Arc::new(VectorPath { verbs: vec![
        PathVerb::MoveTo(render::Point::new(0.0, 0.0)),
        PathVerb::LineTo(render::Point::new(4.0, 1.0)),
        PathVerb::LineTo(render::Point::new(2.0, 10.0)), PathVerb::Close,
    ] });
    let mut all = Vec::new();
    for _ in 0..pages {
        let mut page = VectorPage::new(Size::new(600.0, 800.0));
        for line in 0..35 {
            let count = if line == 17 { length } else { 70 };
            let glyphs = (0..count).map(|i| render::GlyphVector {
                glyph_id: 1, outline: Arc::clone(&outline), cluster: Some(i),
                transform: Affine2D::translation(40.0 + i as f32 * 7.0, 40.0 + line as f32 * 18.0),
            }).collect();
            page.commands.push(DrawCommand::TextRun(Arc::new(VectorTextRun {
                actual_text: None, source: None, font_family: "Test".into(), font_size_pt: 11.0,
                fill: ScenePaint::Solid(Color::BLACK), glyphs,
                bounds: Rect::new(40.0, 40.0 + line as f32 * 18.0, count as f32 * 7.0, 11.0),
                advance_pt: count as f32 * 7.0,
            })));
        }
        all.push(page);
    }
    Arc::new(VectorDocument { pages: all, ..Default::default() })
}

fn frame(renderer: &mut WxCanvasRenderer, doc: &Arc<VectorDocument>, viewport: &ViewportState,
    overlay: &CanvasOverlay) -> Vec<u8> {
    let (w, h) = (viewport.viewport_px.width as u32, viewport.viewport_px.height as u32);
    renderer.paint(doc, viewport, overlay, w, h).unwrap().data().to_vec()
}

#[test]
fn an_edit_recomposes_only_its_damaged_area_and_still_matches_a_full_repaint() {
    let mut renderer = WxCanvasRenderer::default();
    let mut viewport = ViewportState::default();
    viewport.viewport_px = Size::new(1200.0, 1000.0);
    let overlay = CanvasOverlay::default();
    frame(&mut renderer, &typing_page(20), &viewport, &overlay);
    for count in [21, 22, 5] {
        renderer.composed_pixels = 0.0;
        let doc = typing_page(count);
        let incremental = frame(&mut renderer, &doc, &viewport, &overlay);
        // One edited line touches one row of tiles, not the whole view.
        assert!(renderer.composed_pixels < 1200.0 * 1000.0 * 0.4,
            "{count} glyphs recomposed {} pixels", renderer.composed_pixels);
        assert!(renderer.composed_pixels > 0.0);
        let cold = frame(&mut WxCanvasRenderer::default(), &doc, &viewport, &overlay);
        assert!(incremental == cold, "{count} glyphs");
    }
    // Scrolling still rebuilds the frame as a whole.
    viewport.scroll_by(0.0, 37.0, &typing_page(5));
    renderer.composed_pixels = 0.0;
    frame(&mut renderer, &typing_page(5), &viewport, &overlay);
    assert!(renderer.composed_pixels >= 1200.0 * 1000.0);
}

#[test]
fn an_edit_or_zoom_is_never_shown_half_rasterized_however_short_the_budget() {
    let mut renderer = WxCanvasRenderer::default();
    let mut viewport = ViewportState::default();
    viewport.viewport_px = Size::new(1200.0, 1000.0);
    let overlay = CanvasOverlay::default();
    frame(&mut renderer, &typing_page(20), &viewport, &overlay);
    // A slow machine: no time at all for tiles within a frame.
    renderer.budget = Some(Duration::ZERO);
    let doc = typing_page(60);
    let edited = frame(&mut renderer, &doc, &viewport, &overlay);
    assert!(!renderer.incomplete());
    assert!(edited == frame(&mut WxCanvasRenderer::default(), &doc, &viewport, &overlay));
    viewport.zoom *= 1.5;
    let zoomed = frame(&mut renderer, &doc, &viewport, &overlay);
    assert!(!renderer.incomplete());
    assert!(zoomed == frame(&mut WxCanvasRenderer::default(), &doc, &viewport, &overlay));
}
