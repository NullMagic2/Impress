use super::*;
use render::{Size, VectorPage};

fn document() -> VectorDocument {
    let mut first = VectorPage::new(Size::new(600.0, 800.0));
    first.margin_rect = Some(Rect::new(70.0, 60.0, 460.0, 670.0));
    let mut second = VectorPage::new(Size::new(800.0, 600.0));
    second.margin_rect = Some(Rect::new(40.0, 30.0, 700.0, 520.0));
    VectorDocument {
        pages: vec![first, second],
        ..Default::default()
    }
}

#[test]
fn indent_arrows_keep_the_paragraphs_device_pixel_positions() {
    use super::super::ruler_indents::{pixel_aligned, Handle, Indents};
    let doc = document();
    let mut legacy_lost_precision = false;
    for screen in [1.0, 2.0] {
        for width in [1199.0, 1200.0, 1201.0] {
            for zoom in [0.75, 1.0, 1.25] {
                let mut viewport = ViewportState::default();
                viewport.dpi = 96.0 * screen;
                viewport.zoom = zoom;
                viewport.set_viewport_px(width * screen, 900.0 * screen);
                viewport.scroll_by(13.0 * screen, 27.0 * screen, &doc);
                let offset = Point::new(34.0, 0.0);
                let ruler = RulerPages::new(&doc, &viewport, screen, offset).unwrap();
                let page = ruler.primary();
                let margins = doc.pages[page.index].margin_rect.unwrap();
                let mm_to_pt = 72.0 / 25.4;
                let indents = Indents { left: 7.3, first: 4.1, right: 5.8 };
                for handle in [Handle::FirstLine, Handle::Hanging, Handle::Left, Handle::Right] {
                    let position = indents.position(handle, margins.width / mm_to_pt);
                    let paragraph = viewport.page_point_to_view(&doc, page.index,
                        Point::new(margins.x + position * mm_to_pt, margins.y)).unwrap();
                    let logical = page.margins.x + position * mm_to_pt * ruler.pixels_per_point;
                    let marker = (pixel_aligned(logical, screen) - offset.x) * screen;
                    assert!((marker - paragraph.x).abs() <= 0.501,
                        "{handle:?} is offset at {screen}×: marker {marker}, paragraph {}", paragraph.x);
                    legacy_lost_precision |= ((logical.round() - offset.x) * screen - paragraph.x).abs() > 0.501;
                }
            }
        }
    }
    assert!(legacy_lost_precision, "fixture must exercise fractional logical coordinates");
}
