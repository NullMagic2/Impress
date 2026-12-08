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
fn ruler_margins_match_canvas_coordinates_across_zoom_dpi_and_scroll() {
    let doc = document();
    for screen in [1.0, 2.0] {
        for dpi in [96.0, 144.0] {
            for zoom in [0.5, 1.0, 2.0] {
                let mut viewport = ViewportState::default();
                viewport.dpi = dpi * screen;
                viewport.zoom = zoom;
                viewport.set_viewport_px(1200.0 * screen, 900.0 * screen);
                viewport.scroll_by(200.0 * screen, 300.0 * screen, &doc);
                let offset = Point::new(34.0, 7.0);
                let rulers = RulerPages::new(&doc, &viewport, screen, offset).unwrap();
                for page in &rulers.pages {
                    let margin = doc.pages[page.index].margin_rect.unwrap();
                    let point = viewport
                        .page_point_to_view(&doc, page.index, Point::new(margin.x, margin.y))
                        .unwrap();
                    assert!((page.margins.x - (offset.x + point.x / screen)).abs() < 0.001);
                    assert!((page.margins.y - (offset.y + point.y / screen)).abs() < 0.001);
                    let right = viewport
                        .page_point_to_view(
                            &doc,
                            page.index,
                            Point::new(margin.max_x(), margin.max_y()),
                        )
                        .unwrap();
                    assert!((page.margins.max_x() - (offset.x + right.x / screen)).abs() < 0.001);
                    assert!((page.margins.max_y() - (offset.y + right.y / screen)).abs() < 0.001);
                }
            }
        }
    }
}

#[test]
fn scrolling_uses_visible_sheet_with_its_own_size_and_margins() {
    let doc = document();
    let mut viewport = ViewportState::default();
    viewport.set_viewport_px(1200.0, 700.0);
    viewport.scroll_by(0.0, 1120.0, &doc);
    let rulers = RulerPages::new(&doc, &viewport, 1.0, Point::new(34.0, 0.0)).unwrap();
    assert_eq!(rulers.primary, 1);
    assert_eq!(rulers.pages.len(), 1);
    let page = rulers.primary();
    assert!((page.margins.x - page.paper.x - 40.0 * rulers.pixels_per_point).abs() < 0.001);
    assert!((page.margins.y - page.paper.y - 30.0 * rulers.pixels_per_point).abs() < 0.001);
    // Scale increases downward and restarts at this sheet, independent of any caret.
    assert!((page.margins.y - 48.0).abs() < 0.1);
    assert!(page.margins.max_y() > page.margins.y);
}

#[test]
fn two_visible_sheets_have_separate_vertical_origins_and_a_gap() {
    let doc = document();
    let mut viewport = ViewportState::default();
    viewport.set_viewport_px(1200.0, 700.0);
    viewport.scroll_by(0.0, 750.0, &doc);
    let rulers = RulerPages::new(&doc, &viewport, 1.0, Point::new(34.0, 0.0)).unwrap();
    assert_eq!(rulers.pages.len(), 2);
    assert_eq!(rulers.primary, 1);
    let a = &rulers.pages[0];
    let b = &rulers.pages[1];
    assert!(a.paper.max_y() < b.paper.y);
    assert!(a.margins.y < 0.0 && b.margins.y > 0.0);
    assert!(
        (b.paper.y - a.paper.max_y() - viewport.page_gap_pt * viewport.points_to_pixels()).abs()
            < 1.0
    );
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

#[test]
fn dragging_snaps_indent_values_to_their_own_paragraph_boundaries() {
    use super::super::ruler_indents::{Handle, Indents};
    let indents = Indents { left: 7.3, first: 4.1, right: 0.0 };
    let width = 159.2;
    let right = indents.dragged(Handle::Right, width - 10.02, width, 1.0);
    assert!((right.right - 10.0).abs() < 0.001);
    assert_eq!(right.left, indents.left);
    let first = indents.dragged(Handle::FirstLine, indents.left + 5.02, width, 1.0);
    assert!((first.first - 5.0).abs() < 0.001);
    let hanging = indents.dragged(Handle::FirstLine, indents.left - 5.02, width, 1.0);
    assert!((hanging.first + 5.0).abs() < 0.001);
    let fine = indents.dragged(Handle::Right, width - 10.23, width, 0.1);
    assert!((fine.right - 10.2).abs() < 0.001);
    assert_eq!(right.value(Handle::Right), right.right);
    assert_eq!(first.value(Handle::FirstLine), first.first);
}

#[test]
fn horizontal_labels_clear_major_ticks_and_ticks_align_on_device_pixels() {
    use super::super::ruler_indents::pixel_aligned;
    use super::super::tab_ruler::{centered_line_start, horizontal_label_top};

    // On a 34-DIP ruler with 2-DIP inset and 6-DIP major ticks, major ticks start at y = 26.
    let major_tick_top = 34 - 2 - 6;
    for label_height in [12, 14, 16, 18] {
        let top = horizontal_label_top(major_tick_top, label_height, 1, 1);
        assert!(
            top + label_height <= major_tick_top,
            "label bottom ({}) must not overlap major tick top ({major_tick_top})",
            top + label_height
        );
    }

    // At 2× scale, a 1-DIP tick centred at 125.5 logical px spans device pixels [250, 252],
    // centred on device pixel 251 (matching pixel_aligned(125.5, 2.0)).
    let aligned = pixel_aligned(125.5, 2.0);
    let start = centered_line_start(125.5, 1.0, 2.0);
    assert!((start + 0.5 - aligned).abs() < 0.001);
    assert!((centered_line_start(125.2, 1.0, 1.0) - 125.0).abs() < 0.001);
}

#[test]
fn default_tab_marks_follow_active_interval_custom_stops_and_indents() {
    use super::super::ruler_indents::Indents;
    use super::super::tab_ruler::default_tab_positions;
    use model::{TabAlignment, TabLeader, TabStop};
    let indents = Indents { left: 12.0, right: 13.0, first: -2.0 };
    assert_eq!(default_tab_positions(&[], 7.5, indents, 60.0), vec![15.0,22.5,30.0,37.5,45.0]);
    let stop = TabStop { position_mm: 31.0, alignment: TabAlignment::Center, leader: TabLeader::None };
    assert_eq!(default_tab_positions(&[stop.clone()], 10.0, indents, 60.0), vec![40.0]);
    // Bar tabs draw a rule and do not suppress default alignment stops.
    assert_eq!(default_tab_positions(&[TabStop { alignment: TabAlignment::Bar, ..stop }],
        10.0, indents, 60.0), vec![20.0,30.0,40.0]);
    assert!(default_tab_positions(&[], f32::NAN, indents, 60.0).iter().all(|v|v.is_finite()));
}

#[test]
fn vertical_paragraph_marks_use_only_active_paragraph_and_include_spacing() {
    use super::super::tab_ruler::paragraph_span;
    let mut page = VectorPage::new(Size::new(600.0,800.0));
    for (id, y) in [("active",100.0),("active",116.0),("other",400.0)] {
        page.hit_regions.push(render::TextHitRegion { node_id:id.into(), visual_line:0,
            byte_range:0..1, rect:Rect::new(70.0,y,100.0,14.0), vertical:false, caret_stops:vec![] });
    }
    let props = model::ParagraphProperties { space_before_pt:Some(8.0),
        space_after_pt:Some(10.0), ..Default::default() };
    assert_eq!(paragraph_span(&page,"active",&props),Some([92.0,100.0,130.0,140.0]));
    assert_eq!(paragraph_span(&page,"missing",&props),None);
}

#[test]
fn cell_ruler_uses_asymmetric_inherited_padding_and_narrow_cell_clamp() {
    let mut table = model::Table { id:model::NodeId::new(), rows:vec![], properties:Default::default() };
    table.properties.cell_margins = Some(model::TableCellMargins {
        left_mm:Some(4.0), right_mm:Some(2.0), ..Default::default()
    });
    let cell = model::TableCell { id:model::NodeId::new(), blocks:vec![].into(),
        column_span:1, row_span:1, width_mm:None, shading:None, borders:None,
        vertical_alignment:Default::default(), text_direction:None,
        margins:Some(model::TableCellMargins { left_mm:Some(6.0), ..Default::default() }) };
    let (start,width) = table_text_band(Rect::new(80.0,20.0,160.0,60.0),&table,&cell);
    assert!((start-(80.0+6.0*72.0/25.4)).abs()<0.001);
    assert!((width-(160.0-8.0*72.0/25.4)).abs()<0.001);
    let (start,width) = table_text_band(Rect::new(80.0,20.0,10.0,60.0),&table,&cell);
    assert!((start-86.75).abs()<0.001);
    assert!((width-1.0).abs()<0.001);
}
