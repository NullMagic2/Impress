//! Page-aligned tab ruler. Mouse gestures commit through the semantic editor.
use super::ruler_geometry::{PageScale, RulerPages};
use super::ruler_indents::{self, Handle, Indents};
use super::*;
use model::{TabAlignment, TabLeader, TabStop};
use wxdragon::{
    BrushStyle, DeviceContext, PenStyle, dc::AutoBufferedPaintDC, widgets::panel::Panel,
    window::BackgroundStyle,
};

const SELECTOR_DIP: i32 = 32;
const MARKER_Y_DIP: i32 = 25;
/// Align the measurement scale with the lower edge of the ruler strip.
const SCALE_BOTTOM_INSET_DIP: i32 = 2;
/// Tick heights leave vertical clearance above major ticks for centred labels
/// and keep the right-indent triangle clear of adjacent centimetre ticks.
const MAJOR_TICK_DIP: i32 = 6;
const HALF_TICK_DIP: i32 = 4;
const MINOR_TICK_DIP: i32 = 2;
/// Keep number labels cleanly above the top of major centimetre ticks.
const LABEL_BASELINE_GAP_DIP: i32 = 1;
const HIT_DIP: i32 = 7;
const SNAP_MM: f32 = 1.0;
const FINE_SNAP_MM: f32 = 0.1;
const MM_TO_PT: f32 = 72.0 / 25.4;
const DOUBLE_CLICK_MS: u128 = 400;
/// Keep centimetre labels legible when zoomed out.
const MIN_LABEL_SPACING_DIP: i32 = 36;
/// Avoid drawing subpixel ruler ticks at low zoom.
const MIN_TICK_SPACING_DIP: i32 = 3;
/// Keep at least 10 mm of editable page height when dragging vertical margins.
const MIN_PAGE_CONTENT_MM: f32 = 10.0;
const DEFAULT_TAB_TICK: Colour = Colour::rgb(166, 175, 188);
const MARGIN_GUIDE: render::Color = render::Color { r: 0.45, g: 0.53, b: 0.65, a: 0.55 };
const STYLE_GUIDE: render::Color = render::Color { r: 0.21, g: 0.42, b: 0.76, a: 0.85 };
const ACTIVE_GUIDE: render::Color = render::Color { r: 0.15, g: 0.43, b: 0.88, a: 0.98 };
const SPACING_FILL: render::Color = render::Color { r: 0.21, g: 0.42, b: 0.76, a: 0.11 };
const TYPES: [TabAlignment; 5] = [
    TabAlignment::Left,
    TabAlignment::Center,
    TabAlignment::Right,
    TabAlignment::Decimal,
    TabAlignment::Bar,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VerticalEdge {
    Top,
    Bottom,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RulerGuideState {
    pub visible: bool,
    indent_preview: Option<(Handle, Indents)>,
    tab_preview_mm: Option<f32>,
    vertical_margin_preview: Option<(VerticalEdge, f32)>,
}

impl RulerGuideState {
    pub fn clear(&mut self) -> bool {
        let was_active = self.is_active();
        *self = Self::default();
        was_active
    }

    pub fn is_active(&self) -> bool {
        self.visible
            || self.indent_preview.is_some()
            || self.tab_preview_mm.is_some()
            || self.vertical_margin_preview.is_some()
    }
}

/// Page-height alignment guides and active-style spacing bands shown when the
/// user clicks or drags on either ruler.
pub(crate) fn chrome(state: &CanvasState) -> Vec<render::ChromeShape> {
    if !state.ruler_guide.is_active() || state.vector_document.pages.is_empty() {
        return Vec::new();
    }
    let caret = caret_for_document(state);
    let page_index = caret
        .as_ref()
        .map(|c| c.page_index)
        .or(state.caret_page_hint)
        .filter(|&index| index < state.vector_document.pages.len())
        .unwrap_or(0);
    let Some(page_rect) = state.viewport.page_rect_px(&state.vector_document, page_index) else {
        return Vec::new();
    };
    let page = &state.vector_document.pages[page_index];
    let margins = page.margin_rect.unwrap_or(render::Rect::new(
        0.0,
        0.0,
        page.size.width,
        page.size.height,
    ));
    let scale = state.viewport.points_to_pixels();
    let dip = (state.viewport.dpi / 96.0).max(1.0);
    let width_px = 1.0 * dip;
    let dash_px = 4.0 * dip;
    let snap = |value: f32| {
        if dip <= 1.25 {
            value.round() + 0.5
        } else {
            value.round()
        }
    };
    let (band_start_pt, band_width_pt) =
        editable_band_pt(state, page, margins, caret.as_ref());
    let style_props = state
        .editor
        .ruler_paragraph_properties_at_caret()
        .unwrap_or_default();
    let (active_handle, indents) = match state.ruler_guide.indent_preview {
        Some((handle, live)) => (Some(handle), live),
        None => {
            let base = Indents::from_properties(&style_props);
            (None, state.editor.focus_position().map_or(base, |focus|
                paragraph_markers(page, &focus.node_id.0, band_start_pt, band_width_pt, base)))
        }
    };
    let top_margin_pt = match state.ruler_guide.vertical_margin_preview {
        Some((VerticalEdge::Top, mm)) => mm * MM_TO_PT,
        _ => margins.y,
    };
    let bottom_margin_pt = match state.ruler_guide.vertical_margin_preview {
        Some((VerticalEdge::Bottom, mm)) => (page.size.height - mm * MM_TO_PT).max(top_margin_pt),
        _ => margins.max_y(),
    };

    let mut out = Vec::new();
    let left_pt = band_start_pt + indents.left * MM_TO_PT;
    let right_pt = band_start_pt + band_width_pt - indents.right * MM_TO_PT;
    let first_pt = band_start_pt + (indents.left + indents.first) * MM_TO_PT;

    // Active style's vertical paragraph spacing (before/after) around the focused paragraph.
    if let Some(focus) = state.editor.focus_position() {
        let mut para_top = f32::INFINITY;
        let mut para_bottom = f32::NEG_INFINITY;
        for region in &page.hit_regions {
            if region.node_id == focus.node_id.0 {
                para_top = para_top.min(region.rect.y);
                para_bottom = para_bottom.max(region.rect.max_y());
            }
        }
        if para_top.is_finite() && para_bottom >= para_top {
            let x0 = page_rect.x + left_pt.min(first_pt) * scale;
            let x1 = page_rect.x + right_pt * scale;
            if x1 > x0 {
                let before_pt = style_props.space_before_pt.unwrap_or(0.0).max(0.0);
                if before_pt > 0.1 {
                    let y0 = page_rect.y + (para_top - before_pt).max(top_margin_pt) * scale;
                    let y1 = page_rect.y + para_top * scale;
                    if y1 > y0 {
                        out.push(render::ChromeShape::RoundRect {
                            rect: render::Rect::new(x0, y0, x1 - x0, y1 - y0),
                            radius: 0.0,
                            fill: Some(SPACING_FILL),
                            stroke: None,
                        });
                        let line_y = snap(y0);
                        out.push(render::ChromeShape::DashedLine {
                            from: render::Point::new(x0, line_y),
                            to: render::Point::new(x1, line_y),
                            width: width_px,
                            color: STYLE_GUIDE,
                            dash: dash_px,
                        });
                    }
                }
                let after_pt = style_props.space_after_pt.unwrap_or(0.0).max(0.0);
                if after_pt > 0.1 {
                    let y0 = page_rect.y + para_bottom * scale;
                    let y1 = page_rect.y + (para_bottom + after_pt).min(bottom_margin_pt) * scale;
                    if y1 > y0 {
                        out.push(render::ChromeShape::RoundRect {
                            rect: render::Rect::new(x0, y0, x1 - x0, y1 - y0),
                            radius: 0.0,
                            fill: Some(SPACING_FILL),
                            stroke: None,
                        });
                        let line_y = snap(y1);
                        out.push(render::ChromeShape::DashedLine {
                            from: render::Point::new(x0, line_y),
                            to: render::Point::new(x1, line_y),
                            width: width_px,
                            color: STYLE_GUIDE,
                            dash: dash_px,
                        });
                    }
                }
            }
        }
    }

    // Horizontal page margin guides (top and bottom).
    let top_color = if matches!(state.ruler_guide.vertical_margin_preview, Some((VerticalEdge::Top, _))) {
        ACTIVE_GUIDE
    } else {
        MARGIN_GUIDE
    };
    let bottom_color = if matches!(state.ruler_guide.vertical_margin_preview, Some((VerticalEdge::Bottom, _))) {
        ACTIVE_GUIDE
    } else {
        MARGIN_GUIDE
    };
    for (pt, color) in [(top_margin_pt, top_color), (bottom_margin_pt, bottom_color)] {
        let y = snap(page_rect.y + pt * scale);
        out.push(render::ChromeShape::DashedLine {
            from: render::Point::new(page_rect.x, y),
            to: render::Point::new(page_rect.max_x(), y),
            width: width_px,
            color,
            dash: dash_px,
        });
    }

    // Subtle page left/right margin guides when distinct from the active style's indents.
    for margin_pt in [margins.x, margins.max_x()] {
        if (margin_pt - left_pt).abs() > 0.5 && (margin_pt - right_pt).abs() > 0.5 {
            let x = snap(page_rect.x + margin_pt * scale);
            out.push(render::ChromeShape::DashedLine {
                from: render::Point::new(x, page_rect.y),
                to: render::Point::new(x, page_rect.max_y()),
                width: width_px,
                color: MARGIN_GUIDE,
                dash: dash_px,
            });
        }
    }

    // Active style's left, right, and (when distinct) first-line indent guides.
    let left_color = if matches!(active_handle, Some(Handle::Left | Handle::Hanging)) {
        ACTIVE_GUIDE
    } else {
        STYLE_GUIDE
    };
    let right_color = if active_handle == Some(Handle::Right) {
        ACTIVE_GUIDE
    } else {
        STYLE_GUIDE
    };
    for (pt, color) in [(left_pt, left_color), (right_pt, right_color)] {
        let x = snap(page_rect.x + pt * scale);
        out.push(render::ChromeShape::DashedLine {
            from: render::Point::new(x, page_rect.y),
            to: render::Point::new(x, page_rect.max_y()),
            width: width_px,
            color,
            dash: dash_px,
        });
    }
    if indents.first.abs() > 0.05 || active_handle == Some(Handle::FirstLine) {
        let first_color = if active_handle == Some(Handle::FirstLine) {
            ACTIVE_GUIDE
        } else {
            STYLE_GUIDE
        };
        let x = snap(page_rect.x + first_pt * scale);
        out.push(render::ChromeShape::DashedLine {
            from: render::Point::new(x, page_rect.y),
            to: render::Point::new(x, page_rect.max_y()),
            width: width_px,
            color: first_color,
            dash: dash_px,
        });
    }

    // Live vertical guide for a tab stop being placed or dragged.
    for tab in style_props.tabs.iter().flatten() {
        if state.ruler_guide.tab_preview_mm.is_some_and(|mm| {
            (mm - tab.position_mm).abs() < model::TAB_POSITION_EPSILON_MM
        }) { continue; }
        let x = snap(page_rect.x + (band_start_pt + tab.position_mm * MM_TO_PT) * scale);
        if x >= page_rect.x && x <= page_rect.max_x() {
            out.push(render::ChromeShape::DashedLine {
                from: render::Point::new(x, page_rect.y + top_margin_pt * scale),
                to: render::Point::new(x, page_rect.y + bottom_margin_pt * scale),
                width: width_px,
                color: MARGIN_GUIDE,
                dash: dash_px,
            });
        }
    }
    if let Some(tab_mm) = state.ruler_guide.tab_preview_mm {
        let x = snap(page_rect.x + (band_start_pt + tab_mm * MM_TO_PT) * scale);
        out.push(render::ChromeShape::DashedLine {
            from: render::Point::new(x, page_rect.y),
            to: render::Point::new(x, page_rect.max_y()),
            width: width_px,
            color: ACTIVE_GUIDE,
            dash: dash_px,
        });
    }
    out
}

fn caret_for_document(state: &CanvasState) -> Option<render::OverlayRect> {
    state.overlay.caret.clone().or_else(|| {
        let focus = state.editor.focus_position()?;
        let selection = render::SourceSelection::collapsed(render::SourcePosition {
            node_id: focus.node_id.0,
            byte_offset: focus.byte_offset,
        });
        render::overlay_for_selection_with_caret_line(
            &state.vector_document,
            Some(&selection),
            1.0,
            state.caret_visual_line,
        )
        .caret
    })
}

fn editable_band_pt(
    state: &CanvasState,
    page: &render::VectorPage,
    margins: render::Rect,
    caret: Option<&render::OverlayRect>,
) -> (f32, f32) {
    let mut start = margins.x;
    let mut width = margins.width;
    if let Some(context) = state.editor.table_cell_context() {
        if let Some(cell) = page
            .object_regions
            .iter()
            .find(|region| region.node_id == context.cell_id.0)
        {
            if let Some(table) = state.editor.table_by_id(&context.table_id) {
                if let Some(semantic_cell) = table.rows.get(context.row_index)
                    .and_then(|row| row.cells.get(context.cell_index)) {
                    (start, width) = super::ruler_geometry::table_text_band(cell.rect, table, semantic_cell);
                }
            }
        }
    } else if !state.editor.is_editing_header_footer() {
        if let (Some(section), Some(caret)) = (state.editor.section_properties_at_caret(), caret) {
            let relative = caret.rect.x / MM_TO_PT - section.margin_left_mm;
            if let Some(band) = section.column_bands().into_iter().find(|band| {
                relative >= band.left_mm - 0.1 && relative <= band.left_mm + band.width_mm + 0.1
            }) {
                start += band.left_mm * MM_TO_PT;
                width = band.width_mm * MM_TO_PT;
            }
        }
    }
    (start, width)
}

/// Text bounds stay separate from glyph overhangs and from neighbouring
/// paragraphs. Empty paragraphs have a hit region as well.
pub(super) fn paragraph_span(
    page: &render::VectorPage,
    node_id: &str,
    properties: &ParagraphProperties,
) -> Option<[f32; 4]> {
    let mut top = f32::INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    for region in page.hit_regions.iter().filter(|r| r.node_id == node_id) {
        top = top.min(region.rect.y);
        bottom = bottom.max(region.rect.max_y());
    }
    (top.is_finite() && bottom.is_finite()).then(|| [
        (top - properties.space_before_pt.unwrap_or(0.0).max(0.0)).max(0.0),
        top,
        bottom,
        (bottom + properties.space_after_pt.unwrap_or(0.0).max(0.0)).min(page.size.height),
    ])
}

/// Horizontal edges in page points are measured on the same glyph paths as the canvas.
/// Caret advances include trailing whitespace and are intentionally excluded.
fn paragraph_markers(page: &render::VectorPage, id: &str, start: f32, width: f32, base: Indents) -> Indents {
    let lines: std::collections::HashMap<_, _> = page.hit_regions.iter()
        .filter(|r| r.node_id == id && !r.vertical && r.rect.max_x() >= start && r.rect.x <= start + width)
        .map(|r| ((r.byte_range.start, r.byte_range.end), r.visual_line)).collect();
    let mut first = f32::INFINITY;
    let mut body = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    let mut include = |line, left: f32, end: f32| {
        if line == 0 { first = first.min(left); } else { body = body.min(left); }
        right = right.max(end);
    };
    for command in &page.commands {
        let (command, clip) = command.unclipped();
        let render::DrawCommand::TextRun(run) = command else { continue };
        let Some(source) = run.source.as_ref().filter(|source| source.node_id == id) else { continue };
        let Some(&line) = lines.get(&(source.byte_range.start, source.byte_range.end)) else { continue };
        for glyph in &run.glyphs {
            let t = glyph.transform;
            let transform = tiny_skia::Transform::from_row(t.sx, t.ky, t.kx, t.sy, t.tx, t.ty);
            let Some(bounds) = render::picture_shapes::skia_path(&glyph.outline)
                .and_then(|path| path.transform(transform)).and_then(|path| path.compute_tight_bounds())
                else { continue };
            let rect = render::Rect::new(bounds.x(), bounds.y(), bounds.width(), bounds.height());
            let rect = clip.map_or(rect, |c| rect.intersection(c));
            if !rect.is_empty() { include(line, rect.x, rect.max_x()); }
        }
    }
    for object in &page.object_regions {
        use render::ObjectKind::*;
        let (Picture { source } | Equation { source } | TextBox { source } | EmbeddedObject { source }) = &object.kind else { continue };
        let Some((node, offset)) = source else { continue };
        if node != id { continue; }
        if let Some(region) = page.hit_regions.iter().find(|r| r.node_id == id && r.byte_range.start == *offset
            && lines.contains_key(&(r.byte_range.start, r.byte_range.end))) {
            include(region.visual_line, object.rect.x, object.rect.max_x());
        }
    }
    if !right.is_finite() { return base; }
    let left = if base.first == 0.0 || !body.is_finite() { first.min(body) } else { body };
    let first = if !first.is_finite() || base.first == 0.0 { left } else { first };
    Indents { left: (left - start) / MM_TO_PT, right: (start + width - right) / MM_TO_PT, first: (first - left) / MM_TO_PT }
}

/// Layout uses custom stops first, then the default grid measured from the
/// containing column/cell. Indents restrict the usable part of that grid.
pub(super) fn default_tab_positions(
    stops: &[TabStop], interval: f32, indents: Indents, width: f32,
) -> Vec<f32> {
    let last = stops.iter().filter(|s| s.alignment != TabAlignment::Bar)
        .map(|s| s.position_mm).fold(0.0_f32, f32::max);
    let start = last.max(indents.left.min(indents.left + indents.first)).max(0.0);
    let end = (width - indents.right).min(model::MAX_TAB_POSITION_MM);
    let interval = if interval.is_finite() {
        interval.clamp(model::MIN_TAB_INTERVAL_MM, model::MAX_TAB_INTERVAL_MM)
    } else { model::DEFAULT_TAB_INTERVAL_MM };
    let mut position = ((start / interval).floor() + 1.0) * interval;
    let mut positions = Vec::new();
    while position <= end {
        positions.push(position);
        position += interval;
    }
    positions
}

#[derive(Clone, PartialEq)]
struct Geometry {
    start: f32,
    width: f32,
    pixels_per_mm: f32,
    stops: Option<Vec<TabStop>>,
    default_mm: f32,
    indents: Indents,
    markers: Indents,
    centered: bool,
    page: PageScale,
    vertical: Vec<PageScale>,
    /// Ink bounds and surrounding paragraph spacing, in ruler client pixels.
    paragraph_span: Option<[f32; 4]>,
    editable: bool,
}
struct FormatCache {
    revision: u64,
    selection: Option<Selection>,
    properties: ParagraphProperties,
    markers: Option<(std::sync::Weak<VectorDocument>, usize, f32, f32, Indents)>,
}

struct Drag {
    geometry: Geometry,
    before: Option<f32>,
    stop: TabStop,
    remove: bool,
    revision: u64,
    selection: Option<Selection>,
}

struct IndentDrag {
    geometry: Geometry,
    handle: Handle,
    start_x: i32,
    original: Indents,
    current: Indents,
    revision: u64,
    selection: Option<Selection>,
}

impl IndentDrag {
    fn markers(&self) -> Indents {
        let m = self.geometry.markers;
        if self.geometry.centered {
            let shift = ((self.current.left - self.original.left) - (self.current.right - self.original.right)) / 2.0;
            return Indents { left: m.left + shift, right: m.right - shift,
                first: m.first + (self.current.first - self.original.first) / 2.0 };
        }
        Indents { left: m.left + (self.current.left - self.original.left),
            right: m.right + (self.current.right - self.original.right),
            first: m.first + (self.current.first - self.original.first) }
    }
}

struct VerticalMarginDrag {
    geometry: Geometry,
    page_index: usize,
    edge: VerticalEdge,
    original: SectionProperties,
    current_mm: f32,
    revision: u64,
    moved: bool,
}

pub(super) struct TabRuler {
    ribbon: std::rc::Weak<Ribbon>,
    panel: Panel,
    vertical: Panel,
    format_cache: RefCell<Option<FormatCache>>,
    kind: Cell<usize>,
    geometry: RefCell<Option<Geometry>>,
    drag: RefCell<Option<Drag>>,
    indent_drag: RefCell<Option<IndentDrag>>,
    vertical_drag: RefCell<Option<VerticalMarginDrag>>,
    last_click: Cell<Option<(Instant, i32)>>,
}

pub(super) fn install(ribbon: &Rc<Ribbon>) -> Rc<TabRuler> {
    let panel = ribbon.ui.tab_ruler;
    let ruler = Rc::new(TabRuler {
        ribbon: Rc::downgrade(ribbon),
        panel,
        vertical: ribbon.ui.vertical_ruler,
        format_cache: RefCell::new(None),
        kind: Cell::new(0),
        geometry: RefCell::new(None),
        drag: RefCell::new(None),
        indent_drag: RefCell::new(None),
        vertical_drag: RefCell::new(None),
        last_click: Cell::new(None),
    });
    panel.set_background_style(BackgroundStyle::Paint);
    panel.on_erase_background(|_| {});
    let weak = Rc::downgrade(&ruler);
    panel.on_paint(move |_| {
        if let Some(ruler) = weak.upgrade() {
            ruler.paint();
        }
    });
    let weak = Rc::downgrade(&ruler);
    let vertical = ruler.vertical;
    vertical.set_background_style(BackgroundStyle::Paint);
    vertical.on_erase_background(|_| {});
    let vertical_weak = Rc::downgrade(&ruler);
    vertical.on_paint(move |_| {
        if let Some(ruler) = vertical_weak.upgrade() {
            ruler.paint_vertical();
        }
    });
    let vertical_weak = Rc::downgrade(&ruler);
    vertical.on_mouse_left_down(move |event| {
        if let (Some(ruler), WindowEventData::MouseButton(mouse)) = (vertical_weak.upgrade(), &event)
        {
            if let Some(point) = mouse.event.get_position() {
                ruler.vertical_down(point.y, mouse.event.event.alt_down());
            }
        }
    });
    let vertical_weak = Rc::downgrade(&ruler);
    vertical.on_mouse_motion(move |event| {
        if let (Some(ruler), WindowEventData::MouseMotion(mouse)) = (vertical_weak.upgrade(), &event)
        {
            if let Some(point) = mouse.event.get_position() {
                ruler.vertical_motion(point.y, mouse.event.event.alt_down());
            }
        }
    });
    let vertical_weak = Rc::downgrade(&ruler);
    vertical.on_mouse_left_up(move |event| {
        if let (Some(ruler), WindowEventData::MouseButton(mouse)) = (vertical_weak.upgrade(), &event)
        {
            if let Some(point) = mouse.event.get_position() {
                ruler.vertical_motion(point.y, mouse.event.event.alt_down());
            }
            ruler.vertical_finish();
        }
    });
    let vertical_weak = Rc::downgrade(&ruler);
    vertical.on_key_down(move |event| {
        let Some(ruler) = vertical_weak.upgrade() else {
            return;
        };
        if let WindowEventData::Keyboard(key) = &event {
            if key.get_key_code() == Some(WXK_ESCAPE) {
                ruler.cancel();
                if let Some(ribbon) = ruler.ribbon.upgrade() {
                    ribbon.focus_document();
                }
                event.skip(false);
                return;
            }
        }
        event.skip(true);
    });
    panel.on_mouse_left_down(move |event| {
        if let (Some(ruler), WindowEventData::MouseButton(mouse)) = (weak.upgrade(), &event) {
            if let Some(point) = mouse.event.get_position() {
                ruler.down(point.x, point.y, mouse.event.event.alt_down(), mouse.event.event.shift_down());
            }
        }
    });
    let weak = Rc::downgrade(&ruler);
    panel.on_mouse_motion(move |event| {
        if let (Some(ruler), WindowEventData::MouseMotion(mouse)) = (weak.upgrade(), &event) {
            if let Some(point) = mouse.event.get_position() {
                ruler.motion(point.x, point.y, mouse.event.event.alt_down(), mouse.event.event.shift_down());
            }
        }
    });
    let weak = Rc::downgrade(&ruler);
    panel.on_mouse_left_up(move |event| {
        if let (Some(ruler), WindowEventData::MouseButton(mouse)) = (weak.upgrade(), &event) {
            if let Some(point) = mouse.event.get_position() {
                ruler.motion(point.x, point.y, mouse.event.event.alt_down(), mouse.event.event.shift_down());
            }
            ruler.finish();
        }
    });
    let weak = Rc::downgrade(&ruler);
    panel.on_mouse_right_up(move |_| {
        if let Some(ruler) = weak.upgrade() {
            ruler.open_dialog();
        }
    });
    let weak = Rc::downgrade(&ruler);
    panel.on_key_down(move |event| {
        let Some(ruler) = weak.upgrade() else {
            return;
        };
        if let WindowEventData::Keyboard(key) = &event {
            match key.get_key_code() {
                Some(WXK_ESCAPE) => {
                    ruler.cancel();
                    if let Some(ribbon) = ruler.ribbon.upgrade() {
                        ribbon.focus_document();
                    }
                    event.skip(false);
                    return;
                }
                Some(WXK_RETURN) | Some(WXK_NUMPAD_ENTER) => {
                    ruler.cancel();
                    ruler.open_dialog();
                    event.skip(false);
                    return;
                }
                _ => {}
            }
        }
        event.skip(true);
    });
    let weak = Rc::downgrade(ribbon);
    let check = ribbon.ui.show_ruler_check;
    check.on_toggled(move |_| {
        if let Some(ribbon) = weak.upgrade() {
            ribbon.source_workspace.borrow_mut().inspected_revision = None;
            ribbon.poll_source_format();
            ribbon.ui.tab_ruler.show(check.is_checked());
            ribbon.ui.vertical_ruler.show(check.is_checked());
            ribbon.ui.canvas_container.layout();
        }
    });
    ruler.panel.set_tooltip(&crate::i18n::text(&format!(
        "{} tab. Click to change type; click the ruler to place it.",
        crate::i18n::text(alignment_name(TYPES[0]))
    )));
    ruler.refresh();
    ruler
}

impl TabRuler {
    fn update_guides(&self, update: impl FnOnce(&mut RulerGuideState) -> bool) {
        let Some(ribbon) = self.ribbon.upgrade() else {
            return;
        };
        let changed = {
            let mut state = ribbon.state.borrow_mut();
            let changed = update(&mut state.ruler_guide);
            if changed {
                state.needs_present = true;
            }
            changed
        };
        if changed {
            ribbon.ui.paper_canvas.refresh(false, None);
        }
    }

    pub(super) fn refresh(&self) {
        if ((self.drag.borrow().is_some() || self.indent_drag.borrow().is_some())
            && !self.panel.has_capture())
            || (self.vertical_drag.borrow().is_some() && !self.vertical.has_capture())
        {
            self.cancel();
        }
        let next = self.read_geometry();
        if *self.geometry.borrow() != next {
            self.geometry.replace(next);
            self.panel.refresh(false, None);
            self.vertical.refresh(false, None);
        }
    }

    fn read_geometry(&self) -> Option<Geometry> {
        let ribbon = self.ribbon.upgrade()?;
        let state = ribbon.state.borrow();
        let origin = wxdragon::geometry::Point::new(0, 0);
        let canvas = crate::gtk_native::to_screen(&ribbon.ui.paper_canvas, origin);
        let horizontal = crate::gtk_native::to_screen(&self.panel, origin);
        let vertical = crate::gtk_native::to_screen(&self.vertical, origin);
        let screen = crate::display_scale::window_scale(&ribbon.ui.paper_canvas);
        let pages = RulerPages::new(
            &state.vector_document,
            &state.viewport,
            screen,
            render::Point::new(
                (canvas.x - horizontal.x) as f32,
                (canvas.y - vertical.y) as f32,
            ),
        )?;
        let caret = caret_for_document(&state);
        let page_scale = caret.as_ref().and_then(|caret| {
            pages.pages.iter().find(|page| page.index == caret.page_index)
        }).unwrap_or_else(|| pages.primary()).clone();
        let page = &state.vector_document.pages[page_scale.index];
        // A hidden/offscreen caret must not move the scale to another sheet or
        // expose handles that would edit a paragraph outside the visible page.
        let editable = caret
            .as_ref()
            .is_some_and(|caret| caret.page_index == page_scale.index);
        let scale = pages.pixels_per_point;
        let mut start = page_scale.margins.x;
        let mut width = page_scale.margins.width;
        if editable {
            let margins = page.margin_rect.unwrap_or(render::Rect::new(
                0.0,
                0.0,
                page.size.width,
                page.size.height,
            ));
            let (band_start_pt, band_width_pt) =
                editable_band_pt(&state, page, margins, caret.as_ref());
            start = page_scale.paper.x + band_start_pt * scale;
            width = band_width_pt * scale;
        }
        let mut format_cache = self.format_cache.borrow_mut();
        if format_cache.as_ref().is_none_or(|cache| {
            cache.revision != state.editor.revision || cache.selection != state.editor.selection
        }) {
            let properties = state.editor.ruler_paragraph_properties_at_caret()?;
            *format_cache = Some(FormatCache {
                revision: state.editor.revision,
                selection: state.editor.selection.clone(),
                properties,
                markers: None,
            });
        }
        let cache = format_cache.as_mut()?;
        let indents = Indents::from_properties(&cache.properties);
        let band_start = (start - page_scale.paper.x) / scale;
        let band_width = width / scale;
        let scene = Arc::downgrade(&state.vector_document);
        let markers = if !editable { indents } else if let Some((_, _, _, _, markers)) =
            cache.markers.as_ref().filter(|(doc, index, x, w, _)|
                scene.ptr_eq(doc) && *index == page_scale.index && *x == band_start && *w == band_width) {
            *markers
        } else {
            let id = state.editor.focus_position()?.node_id;
            let markers = paragraph_markers(page, &id.0, band_start, band_width, indents);
            cache.markers = Some((scene, page_scale.index, band_start, band_width, markers));
            markers
        };
        let paragraph_span = if editable {
            let focus = state.editor.focus_position()?;
            paragraph_span(page, &focus.node_id.0, &cache.properties).map(|span| {
                span.map(|y| page_scale.paper.y + y * scale)
            })
        } else { None };
        Some(Geometry {
            start,
            width,
            pixels_per_mm: MM_TO_PT * scale,
            stops: cache.properties.contents_leader.map(|leader| vec![TabStop {
                position_mm: width / (MM_TO_PT * scale),
                alignment: TabAlignment::Right, leader,
            }]).or_else(|| cache.properties.tabs.clone()),
            default_mm: cache.properties.default_tab_mm.unwrap_or(model::DEFAULT_TAB_INTERVAL_MM),
            indents,
            markers,
            centered: cache.properties.alignment == Some(model::ParagraphAlignment::Center),
            page: page_scale,
            vertical: pages.pages,
            paragraph_span,
            editable,
        })
    }

    fn open_dialog(&self) {
        if let Some(ribbon) = self.ribbon.upgrade() {
            if let Err(error) = ribbon.tabs_dialog() {
                ribbon.state.borrow_mut().action_status = Some(error);
            }
        }
    }

    fn vertical_down(&self, y: i32, _fine: bool) {
        let Some(geometry) = self.geometry.borrow().clone() else {
            return;
        };
        let hit_px = self.vertical.from_dip_int(HIT_DIP) as f32;
        if geometry.editable {
            let edge = if (y as f32 - geometry.page.margins.y).abs() <= hit_px {
                Some(VerticalEdge::Top)
            } else if (y as f32 - geometry.page.margins.max_y()).abs() <= hit_px {
                Some(VerticalEdge::Bottom)
            } else {
                None
            };
            if let (Some(edge), Some(ribbon)) = (edge, self.ribbon.upgrade()) {
                let drag_state = {
                    let state = ribbon.state.borrow();
                    state.editor.section_properties_at_caret().map(|section| {
                        let initial = match edge {
                            VerticalEdge::Top => section.margin_top_mm,
                            VerticalEdge::Bottom => section.margin_bottom_mm,
                        };
                        (section, initial, state.editor.revision)
                    })
                };
                if let Some((original, current_mm, revision)) = drag_state {
                    let page_index = geometry.page.index;
                    self.vertical_drag.replace(Some(VerticalMarginDrag {
                        geometry,
                        page_index,
                        edge,
                        original,
                        current_mm,
                        revision,
                        moved: false,
                    }));
                    self.update_guides(|guide| {
                        guide.visible = true;
                        guide.indent_preview = None;
                        guide.tab_preview_mm = None;
                        guide.vertical_margin_preview = Some((edge, current_mm));
                        true
                    });
                    self.vertical.set_focus();
                    self.vertical.capture_mouse();
                    self.vertical.refresh(false, None);
                    return;
                }
            }
        }
        self.update_guides(|guide| {
            guide.visible = !guide.visible;
            guide.indent_preview = None;
            guide.tab_preview_mm = None;
            guide.vertical_margin_preview = None;
            true
        });
    }

    fn vertical_motion(&self, y: i32, fine: bool) {
        let preview = {
            let mut slot = self.vertical_drag.borrow_mut();
            let Some(drag) = slot.as_mut() else {
                return;
            };
            let step = if fine { FINE_SNAP_MM } else { SNAP_MM };
            let raw_mm = match drag.edge {
                VerticalEdge::Top => {
                    (y as f32 - drag.geometry.page.paper.y) / drag.geometry.pixels_per_mm
                }
                VerticalEdge::Bottom => {
                    (drag.geometry.page.paper.max_y() - y as f32) / drag.geometry.pixels_per_mm
                }
            };
            let other = match drag.edge {
                VerticalEdge::Top => drag.original.margin_bottom_mm,
                VerticalEdge::Bottom => drag.original.margin_top_mm,
            };
            let max_mm = (drag.original.page_height_mm - other - MIN_PAGE_CONTENT_MM).max(0.0);
            let snapped = ((raw_mm / step).round() * step).clamp(0.0, max_mm);
            if (snapped - drag.current_mm).abs() > 0.001 {
                drag.moved = true;
                drag.current_mm = snapped;
            }
            let label = match drag.edge {
                VerticalEdge::Top => "Top margin",
                VerticalEdge::Bottom => "Bottom margin",
            };
            self.vertical.set_tooltip(&crate::i18n::text(&format!(
                "{} · {:.1} mm",
                crate::i18n::text(label),
                drag.current_mm
            )));
            Some((drag.edge, drag.current_mm))
        };
        if let Some((edge, value)) = preview {
            self.update_guides(|guide| {
                guide.visible = true;
                guide.vertical_margin_preview = Some((edge, value));
                true
            });
            self.vertical.refresh(false, None);
        }
    }

    fn vertical_finish(&self) {
        let Some(drag) = self.vertical_drag.borrow_mut().take() else {
            return;
        };
        if self.vertical.has_capture() {
            self.vertical.release_mouse();
        }
        self.update_guides(|guide| {
            guide.visible = true;
            guide.vertical_margin_preview = None;
            true
        });
        if let Some(ribbon) = self.ribbon.upgrade() {
            let unchanged = ribbon.state.borrow().editor.revision == drag.revision;
            if unchanged && drag.moved {
                let mut updated = drag.original.clone();
                match drag.edge {
                    VerticalEdge::Top => updated.margin_top_mm = drag.current_mm,
                    VerticalEdge::Bottom => updated.margin_bottom_mm = drag.current_mm,
                }
                if let Err(error) = ribbon.edit(|editor| editor.set_section_properties(updated)) {
                    ribbon.state.borrow_mut().action_status = Some(error);
                }
            } else {
                ribbon.focus_document();
            }
        }
        self.refresh();
        self.vertical.refresh(false, None);
    }

    fn down(&self, x: i32, y: i32, fine: bool, shift: bool) {
        if x < self.panel.from_dip_int(SELECTOR_DIP) {
            self.last_click.set(None);
            self.kind.set((self.kind.get() + 1) % TYPES.len());
            self.panel.set_tooltip(&crate::i18n::text(
                &(&format!(
                    "{} tab. Click to change type; click the ruler to place it.",
                    crate::i18n::text(alignment_name(TYPES[self.kind.get()]))
                )),
            ));
            self.panel.refresh(false, None);
            return;
        }
        if let Some(geometry) = self.geometry.borrow().clone().filter(|g| g.editable) {
            let width = geometry.width / geometry.pixels_per_mm;
            if let Some(handle) = ruler_indents::hit(
                &self.panel,
                geometry.markers,
                geometry.start,
                geometry.pixels_per_mm,
                width,
                x,
                y,
            ) {
                let handle = handle.drag_action(shift);
                if let Some(ribbon) = self.ribbon.upgrade() {
                    let (original, revision, selection) = {
                        let state = ribbon.state.borrow();
                        let original = geometry.indents;
                        (original, state.editor.revision, state.editor.selection.clone())
                    };
                    let markers = geometry.markers;
                    self.indent_drag.replace(Some(IndentDrag {
                        start_x: x,
                        geometry,
                        handle,
                        original,
                        current: original,
                        revision,
                        selection,
                    }));
                    self.update_guides(|guide| {
                        guide.visible = true;
                        guide.indent_preview = Some((handle, markers));
                        guide.tab_preview_mm = None;
                        guide.vertical_margin_preview = None;
                        true
                    });
                    self.last_click.set(None);
                    self.panel.set_focus();
                    self.panel.capture_mouse();
                    self.panel.refresh(false, None);
                }
                return;
            }
        }
        let Some(geometry) = self.geometry.borrow().clone() else {
            return;
        };
        if !geometry.editable
            || (x as f32) < geometry.start
            || x as f32 > geometry.start + geometry.width
        {
            self.last_click.set(None);
            self.update_guides(|guide| {
                guide.visible = !guide.visible;
                guide.indent_preview = None;
                guide.tab_preview_mm = None;
                guide.vertical_margin_preview = None;
                true
            });
            return;
        }
        let now = Instant::now();
        if self
            .last_click
            .replace(Some((now, x)))
            .is_some_and(|(previous, previous_x)| {
                now.duration_since(previous).as_millis() < DOUBLE_CLICK_MS
                    && (previous_x - x).abs() < self.panel.from_dip_int(HIT_DIP)
            })
        {
            self.last_click.set(None);
            self.open_dialog();
            return;
        }
        let existing = geometry
            .stops
            .iter()
            .flatten()
            .min_by(|a, b| {
                (a.position_mm * geometry.pixels_per_mm + geometry.start - x as f32)
                    .abs()
                    .total_cmp(
                        &(b.position_mm * geometry.pixels_per_mm + geometry.start - x as f32).abs(),
                    )
            })
            .filter(|stop| {
                (stop.position_mm * geometry.pixels_per_mm + geometry.start - x as f32).abs()
                    < self.panel.from_dip_int(HIT_DIP) as f32
            })
            .cloned();
        let stop = existing.clone().unwrap_or(TabStop {
            position_mm: position(&geometry, x, fine),
            alignment: TYPES[self.kind.get()],
            leader: TabLeader::None,
        });
        let preview_mm = stop.position_mm;
        let Some(ribbon) = self.ribbon.upgrade() else {
            return;
        };
        let state = ribbon.state.borrow();
        self.drag.replace(Some(Drag {
            geometry,
            before: existing.map(|stop| stop.position_mm),
            stop,
            remove: false,
            revision: state.editor.revision,
            selection: state.editor.selection.clone(),
        }));
        drop(state);
        self.update_guides(|guide| {
            guide.visible = true;
            guide.indent_preview = None;
            guide.tab_preview_mm = Some(preview_mm);
            guide.vertical_margin_preview = None;
            true
        });
        self.panel.set_focus();
        self.panel.capture_mouse();
        self.panel.refresh(false, None);
    }

    fn motion(&self, x: i32, y: i32, fine: bool, shift: bool) {
        let indent_preview = {
            let mut slot = self.indent_drag.borrow_mut();
            if let Some(drag) = slot.as_mut() {
                let width = drag.geometry.width / drag.geometry.pixels_per_mm;
                let step = if fine { FINE_SNAP_MM } else { SNAP_MM };
                let delta = (x - drag.start_x) as f32 / drag.geometry.pixels_per_mm;
                drag.current = if delta == 0.0 { drag.original } else if drag.geometry.centered && drag.handle != Handle::Hanging {
                    drag.original.dragged_centered(drag.handle, delta, width, step, drag.geometry.markers)
                } else {
                    drag.original.dragged(drag.handle, drag.original.position(drag.handle, width) + delta, width, step)
                };
                self.panel.set_tooltip(&crate::i18n::text(&format!(
                    "{} · {:.1} mm",
                    crate::i18n::text(drag.handle.label()),
                    drag.current.value(drag.handle)
                )));
                Some((drag.handle, drag.markers()))
            } else {
                None
            }
        };
        if let Some((handle, current)) = indent_preview {
            self.update_guides(|guide| {
                guide.visible = true;
                guide.indent_preview = Some((handle, current));
                true
            });
            self.panel.refresh(false, None);
            return;
        }
        let tab_preview = {
            let mut slot = self.drag.borrow_mut();
            let Some(drag) = slot.as_mut() else {
                if let Some(geometry) = self.geometry.borrow().as_ref().filter(|g| g.editable) {
                    let handle = ruler_indents::hit(
                        &self.panel,
                        geometry.markers,
                        geometry.start,
                        geometry.pixels_per_mm,
                        geometry.width / geometry.pixels_per_mm,
                        x,
                        y,
                    );
                    let label = handle.map_or_else(
                        || {
                            format!(
                                "{} tab. Click to change type; click the ruler to place it.",
                                crate::i18n::text(alignment_name(TYPES[self.kind.get()]))
                            )
                        },
                        |handle| crate::i18n::text(handle.drag_action(shift).label()),
                    );
                    self.panel.set_tooltip(&crate::i18n::text(&label));
                }
                return;
            };
            drag.remove = y < -self.panel.from_dip_int(HIT_DIP)
                || y > self.panel.get_client_size().height + self.panel.from_dip_int(HIT_DIP);
            drag.stop.position_mm = position(&drag.geometry, x, fine);
            self.panel.set_tooltip(&crate::i18n::text(
                &(&if drag.remove {
                    "Release to remove this tab stop".into()
                } else {
                    format!(
                        "{} tab · {:.1} mm",
                        crate::i18n::text(alignment_name(drag.stop.alignment)),
                        drag.stop.position_mm
                    )
                }),
            ));
            (!drag.remove).then_some(drag.stop.position_mm)
        };
        self.update_guides(|guide| {
            guide.visible = true;
            guide.tab_preview_mm = tab_preview;
            true
        });
        self.panel.refresh(false, None);
    }

    fn finish(&self) {
        let indent_drag = self.indent_drag.borrow_mut().take();
        if let Some(drag) = indent_drag {
            if self.panel.has_capture() {
                self.panel.release_mouse();
            }
            self.update_guides(|guide| {
                guide.visible = true;
                guide.indent_preview = None;
                true
            });
            if let Some(ribbon) = self.ribbon.upgrade() {
                let unchanged = {
                    let state = ribbon.state.borrow();
                    state.editor.revision == drag.revision
                        && state.editor.selection == drag.selection
                };
                if unchanged && drag.current != drag.original {
                    if let Err(error) = ribbon.edit(|editor| {
                        let mut patch = drag.current.patch(drag.handle);
                        if drag.current.left != drag.original.left { patch.left_indent_mm = Some(drag.current.left); }
                        if drag.current.right != drag.original.right { patch.right_indent_mm = Some(drag.current.right); }
                        editor.apply_paragraph_properties(&patch)
                    }) {
                        ribbon.state.borrow_mut().action_status = Some(error);
                    }
                } else {
                    ribbon.focus_document();
                }
            }
            self.refresh();
            self.panel.refresh(false, None);
            return;
        }
        let Some(drag) = self.drag.borrow_mut().take() else {
            if let Some(ribbon) = self.ribbon.upgrade() {
                ribbon.focus_document();
            }
            return;
        };
        if self.panel.has_capture() {
            self.panel.release_mouse();
        }
        self.update_guides(|guide| {
            guide.visible = true;
            guide.tab_preview_mm = None;
            true
        });
        let Some(ribbon) = self.ribbon.upgrade() else {
            return;
        };
        let unchanged = {
            let state = ribbon.state.borrow();
            state.editor.revision == drag.revision && state.editor.selection == drag.selection
        };
        if unchanged && !(drag.before.is_none() && drag.remove) {
            if let Err(error) = ribbon.edit(|editor| {
                editor.edit_tab_stop(drag.before, (!drag.remove).then_some(drag.stop))
            }) {
                ribbon.state.borrow_mut().action_status = Some(error);
            }
        }
        self.refresh();
        self.panel.refresh(false, None);
    }

    fn cancel(&self) {
        self.drag.borrow_mut().take();
        self.indent_drag.borrow_mut().take();
        self.vertical_drag.borrow_mut().take();
        if self.panel.has_capture() {
            self.panel.release_mouse();
        }
        if self.vertical.has_capture() {
            self.vertical.release_mouse();
        }
        self.update_guides(RulerGuideState::clear);
        self.panel.refresh(false, None);
        self.vertical.refresh(false, None);
    }

    fn paint_vertical(&self) {
        let dc = AutoBufferedPaintDC::new(&self.vertical);
        dc.set_background(super::theme::wx(super::theme::palette().ruler_margin()));
        dc.clear();
        dc.set_background_mode(wxdragon::dc::BackgroundMode::Transparent);
        if let Some(font) = self.vertical.get_font() {
            dc.set_font(&font);
        }
        let size = self.vertical.get_client_size();
        let d = |value| self.vertical.from_dip_int(value);
        let active_vertical = self.vertical_drag.borrow();
        let mut labels_to_draw = Vec::new();
        if let Some(geometry) = self.geometry.borrow().as_ref() {
            if let Some((mut pixels, canvas)) =
                crate::crisp::Canvas::new(&self.vertical, size.width, size.height)
            {
                let scale = canvas.scale();
                let tick_w = (d(1) as f32).max(1.0);
                for page in &geometry.vertical {
                    let mut margin_top = page.margins.y;
                    let mut margin_bottom = page.margins.max_y();
                    let mut active_line_y = None;
                    if let Some(drag) = active_vertical.as_ref().filter(|drag| drag.page_index == page.index) {
                        match drag.edge {
                            VerticalEdge::Top => {
                                margin_top = page.paper.y + drag.current_mm * geometry.pixels_per_mm;
                                active_line_y = Some(margin_top);
                            }
                            VerticalEdge::Bottom => {
                                margin_bottom =
                                    page.paper.max_y() - drag.current_mm * geometry.pixels_per_mm;
                                active_line_y = Some(margin_bottom);
                            }
                        }
                    }
                    let top = ruler_indents::pixel_aligned(margin_top.max(0.0), scale);
                    let bottom =
                        ruler_indents::pixel_aligned(margin_bottom.min(size.height as f32), scale);
                    if bottom > top {
                        fill_crisp_rect(
                            &mut pixels,
                            0.0,
                            top,
                            (size.width - 1).max(0) as f32,
                            bottom - top,
                            super::theme::wx(super::theme::palette().surface),
                        );
                    }
                    let first = ((page.paper.y.max(0.0) - margin_top) / geometry.pixels_per_mm)
                        .ceil() as i32;
                    let last = ((page.paper.max_y().min(size.height as f32) - margin_top)
                        / geometry.pixels_per_mm)
                        .floor() as i32;
                    let labels = measurement_step(
                        d(MIN_LABEL_SPACING_DIP) as f32 / geometry.pixels_per_mm,
                        10,
                    );
                    let ticks = measurement_step(
                        d(MIN_TICK_SPACING_DIP) as f32 / geometry.pixels_per_mm,
                        1,
                    );
                    for mm in first..=last {
                        if mm % ticks != 0 {
                            continue;
                        }
                        let raw_y = margin_top + mm as f32 * geometry.pixels_per_mm;
                        let ty = centered_line_start(raw_y, tick_w, scale);
                        let tick = if mm % 10 == 0 {
                            MAJOR_TICK_DIP
                        } else if mm % 5 == 0 {
                            HALF_TICK_DIP
                        } else {
                            MINOR_TICK_DIP
                        };
                        let tick_len = d(tick) as f32;
                        let right = (size.width - d(2)) as f32;
                        fill_crisp_rect(
                            &mut pixels,
                            right - tick_len,
                            ty,
                            tick_len,
                            tick_w,
                            super::theme::wx(super::theme::palette().ink),
                        );
                        if mm % labels == 0 {
                            labels_to_draw.push((raw_y.round() as i32, (mm / 10).to_string()));
                        }
                    }
                    if let Some(y) = active_line_y {
                        let line_w = (d(2) as f32).max(1.0);
                        let ly = centered_line_start(y, line_w, scale);
                        fill_crisp_rect(
                            &mut pixels,
                            0.0,
                            ly,
                            (size.width - 1).max(0) as f32,
                            line_w,
                            super::theme::wx(super::theme::palette().accent),
                        );
                    }
                }
                if let Some([before, top, bottom, after]) = geometry.paragraph_span {
                    let left = d(1) as f32;
                    let right = (size.width - d(2)).max(d(1)) as f32;
                    for (start, end, colour) in [
                        (before, top, DEFAULT_TAB_TICK), (top, bottom, super::theme::wx(super::theme::palette().accent)),
                        (bottom, after, DEFAULT_TAB_TICK),
                    ] {
                        let start = start.max(0.0);
                        let end = end.min(size.height as f32);
                        if end > start {
                            fill_crisp_rect(&mut pixels, left, start, d(2).max(1) as f32,
                                end - start, colour);
                        }
                    }
                    // The brackets mark exact paragraph boundaries; the muted
                    // extensions identify spacing before and after the text.
                    for y in [top, bottom] {
                        if y >= 0.0 && y <= size.height as f32 {
                            fill_crisp_rect(&mut pixels, left,
                                centered_line_start(y, tick_w, scale), right - left,
                                tick_w, super::theme::wx(super::theme::palette().accent));
                        }
                    }
                }
                canvas.present(&dc, &pixels, 0, 0);
            }
            dc.set_text_foreground(super::theme::wx(super::theme::palette().ink));
            for (y, label) in labels_to_draw {
                let text = crate::i18n::text(&label);
                let extent = dc.get_text_extent(&text);
                dc.draw_text(&text, (size.width - d(10) - extent.0).max(0), y - extent.1 / 2);
            }
        }
        dc.set_pen(super::theme::wx(super::theme::palette().edge), 1, PenStyle::Solid);
        dc.draw_line(size.width - 1, 0, size.width - 1, size.height);
    }

    fn paint(&self) {
        let dc = AutoBufferedPaintDC::new(&self.panel);
        dc.set_background(super::theme::wx(super::theme::palette().ruler_margin()));
        dc.clear();
        dc.set_background_mode(wxdragon::dc::BackgroundMode::Transparent);
        if let Some(font) = self.panel.get_font() {
            dc.set_font(&font);
        }
        let size = self.panel.get_client_size();
        let d = |value| self.panel.from_dip_int(value);
        let geometry = self.geometry.borrow();
        if let Some(geometry) = geometry.as_ref() {
            let min_tick_mm = ((geometry.page.paper.x.max(d(SELECTOR_DIP) as f32)
                - geometry.page.margins.x)
                / geometry.pixels_per_mm)
                .ceil() as i32;
            let max_tick_mm = ((geometry.page.paper.max_x().min(size.width as f32)
                - geometry.page.margins.x)
                / geometry.pixels_per_mm)
                .floor() as i32;
            let labels =
                measurement_step(d(MIN_LABEL_SPACING_DIP) as f32 / geometry.pixels_per_mm, 10);
            let ticks =
                measurement_step(d(MIN_TICK_SPACING_DIP) as f32 / geometry.pixels_per_mm, 1);
            let label_indents = self
                .indent_drag
                .borrow()
                .as_ref()
                .map_or(geometry.markers, IndentDrag::markers);
            let tick_baseline = size.height - d(SCALE_BOTTOM_INSET_DIP);
            let major_tick_top = tick_baseline - d(MAJOR_TICK_DIP);
            let label_height = dc.get_text_extent(&crate::i18n::text("0123456789")).1;
            let label_top = horizontal_label_top(
                major_tick_top,
                label_height,
                d(LABEL_BASELINE_GAP_DIP),
                d(1),
            );
            let mut labels_to_draw = Vec::new();
            if let Some((mut pixels, canvas)) =
                crate::crisp::Canvas::new(&self.panel, size.width, size.height)
            {
                let scale = canvas.scale();
                let tick_w = (d(1) as f32).max(1.0);
                // Paint the white margin area and ticks on the same device-pixel
                // grid as page text and paragraph indent handles.
                let margin_left = ruler_indents::pixel_aligned(geometry.page.margins.x, scale);
                let margin_right =
                    ruler_indents::pixel_aligned(geometry.page.margins.max_x(), scale);
                if margin_right > margin_left {
                    fill_crisp_rect(
                        &mut pixels,
                        margin_left,
                        0.0,
                        margin_right - margin_left,
                        (size.height - d(1)).max(0) as f32,
                        super::theme::wx(super::theme::palette().surface),
                    );
                }
                for mm in min_tick_mm..=max_tick_mm {
                    if mm % ticks != 0 {
                        continue;
                    }
                    let raw_x = geometry.page.margins.x + mm as f32 * geometry.pixels_per_mm;
                    if raw_x < d(SELECTOR_DIP) as f32 || raw_x >= size.width as f32 {
                        continue;
                    }
                    let tick = if mm % 10 == 0 {
                        MAJOR_TICK_DIP
                    } else if mm % 5 == 0 {
                        HALF_TICK_DIP
                    } else {
                        MINOR_TICK_DIP
                    };
                    let tick_h = d(tick) as f32;
                    let tx = centered_line_start(raw_x, tick_w, scale);
                    fill_crisp_rect(
                        &mut pixels,
                        tx,
                        tick_baseline as f32 - tick_h,
                        tick_w,
                        tick_h,
                        super::theme::wx(super::theme::palette().ink),
                    );
                    if mm % labels == 0 {
                        labels_to_draw.push((raw_x.round() as i32, (mm / 10).to_string()));
                    }
                }
                if geometry.editable {
                    let tab_top = (size.height - d(3)).max(0) as f32;
                    let tab_h = d(2).max(1) as f32;
                    for mm in default_tab_positions(
                        geometry.stops.as_deref().unwrap_or_default(), geometry.default_mm,
                        self.indent_drag.borrow().as_ref().map_or(geometry.indents, |drag| drag.current), geometry.width / geometry.pixels_per_mm,
                    ) {
                        let raw_x = geometry.start + mm * geometry.pixels_per_mm;
                        let tx = centered_line_start(raw_x, tick_w, scale);
                        fill_crisp_rect(&mut pixels, tx, tab_top, tick_w, tab_h, DEFAULT_TAB_TICK);
                    }
                }
                canvas.present(&dc, &pixels, 0, 0);
            }
            dc.set_text_foreground(super::theme::wx(super::theme::palette().ink));
            for (x, label) in labels_to_draw {
                let label_width = dc.get_text_extent(&label).0;
                let left = x - label_width / 2;
                // Number labels identify the tick itself, not the space to its
                // right. An indent handle already marks its exact position; do
                // not print a number through that handle.
                let covered = geometry.editable
                    && [
                        Handle::FirstLine,
                        Handle::Hanging,
                        Handle::Left,
                        Handle::Right,
                    ]
                    .into_iter()
                    .any(|handle| {
                        let center = geometry.start
                            + label_indents
                                .position(handle, geometry.width / geometry.pixels_per_mm)
                                * geometry.pixels_per_mm;
                        left as f32 <= center + d(7) as f32
                            && (left + label_width) as f32 >= center - d(7) as f32
                    });
                if !covered && left >= d(SELECTOR_DIP) && left + label_width < size.width {
                    dc.draw_text(&label, left, label_top);
                }
            }
            if geometry.editable {
                let drag = self.drag.borrow();
                for stop in geometry.stops.iter().flatten() {
                    if drag
                        .as_ref()
                        .is_some_and(|drag| drag.before == Some(stop.position_mm))
                    {
                        continue;
                    }
                    marker(
                        &dc,
                        &self.panel,
                        (geometry.start + stop.position_mm * geometry.pixels_per_mm).round() as i32,
                        stop.alignment,
                        super::theme::wx(super::theme::palette().ink),
                    );
                }
                if let Some(drag) = drag.as_ref().filter(|drag| !drag.remove) {
                    marker(
                        &dc,
                        &self.panel,
                        (geometry.start + drag.stop.position_mm * geometry.pixels_per_mm).round()
                            as i32,
                        drag.stop.alignment,
                        super::theme::wx(super::theme::palette().accent),
                    );
                }
                let indent_drag = self.indent_drag.borrow();
                let indents = indent_drag
                    .as_ref()
                    .map_or(geometry.markers, IndentDrag::markers);
                ruler_indents::paint(
                    &dc,
                    &self.panel,
                    indents,
                    geometry.start,
                    geometry.pixels_per_mm,
                    geometry.width / geometry.pixels_per_mm,
                    indent_drag.as_ref().map(|drag| drag.handle),
                );
            }
        }
        dc.set_pen(super::theme::wx(super::theme::palette().edge), 1, PenStyle::Solid);
        dc.draw_line(0, size.height - 1, size.width, size.height - 1);
        dc.set_brush(super::theme::wx(super::theme::palette().ruler_margin()), BrushStyle::Solid);
        dc.set_pen(super::theme::wx(super::theme::palette().edge), 1, PenStyle::Solid);
        dc.draw_rectangle(0, 0, d(SELECTOR_DIP), size.height);
        marker(
            &dc,
            &self.panel,
            d(SELECTOR_DIP / 2),
            TYPES[self.kind.get()],
            super::theme::wx(super::theme::palette().ink),
        );
    }
}

/// Top y-coordinate of horizontal ruler labels so digits clear the major ticks.
pub(super) fn horizontal_label_top(
    major_tick_top: i32,
    label_height: i32,
    gap: i32,
    min_top: i32,
) -> i32 {
    (major_tick_top - label_height - gap).max(min_top)
}

/// Device-pixel-aligned start coordinate for a line of `thickness` logical pixels
/// centred on `center` logical pixels at `scale`.
pub(super) fn centered_line_start(center: f32, thickness: f32, scale: f32) -> f32 {
    let s = scale.max(1.0);
    let px_width = (thickness * s).round().max(1.0);
    let px_center = (center * s).round();
    (px_center - (px_width * 0.5).floor()) / s
}

fn fill_crisp_rect(
    pixels: &mut tiny_skia::Pixmap,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    colour: Colour,
) {
    let Some(rect) = tiny_skia::Rect::from_xywh(x, y, width, height) else {
        return;
    };
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(colour.r, colour.g, colour.b, colour.a);
    pixels.fill_rect(rect, &paint, crate::crisp::transform(), None);
}

fn measurement_step(minimum_mm: f32, base: i32) -> i32 {
    let mut magnitude = base;
    loop {
        for factor in [1, 2, 5] {
            let step = magnitude * factor;
            if step as f32 >= minimum_mm {
                return step;
            }
        }
        magnitude *= 10;
    }
}

fn position(geometry: &Geometry, x: i32, fine: bool) -> f32 {
    let step = if fine { FINE_SNAP_MM } else { SNAP_MM };
    (((x as f32 - geometry.start) / geometry.pixels_per_mm / step).round() * step).clamp(
        0.0,
        (geometry.width / geometry.pixels_per_mm).min(model::MAX_TAB_POSITION_MM),
    )
}

fn alignment_name(alignment: TabAlignment) -> &'static str {
    match alignment {
        TabAlignment::Left => "Left",
        TabAlignment::Center => "Center",
        TabAlignment::Right => "Right",
        TabAlignment::Decimal => "Decimal",
        TabAlignment::Bar => "Bar",
    }
}

fn marker(
    dc: &AutoBufferedPaintDC,
    panel: &Panel,
    x: i32,
    alignment: TabAlignment,
    colour: Colour,
) {
    let y = panel.from_dip_int(MARKER_Y_DIP);
    let unit = panel.from_dip_int(5);
    dc.set_pen(colour, panel.from_dip_int(2).max(1), PenStyle::Solid);
    dc.draw_line(x, y - unit, x, y + unit);
    match alignment {
        TabAlignment::Left => dc.draw_line(x, y + unit, x + unit, y + unit),
        TabAlignment::Right => dc.draw_line(x - unit, y + unit, x, y + unit),
        TabAlignment::Center | TabAlignment::Decimal => {
            dc.draw_line(x - unit, y + unit, x + unit, y + unit)
        }
        TabAlignment::Bar => {}
    }
    if alignment == TabAlignment::Decimal {
        dc.set_brush(colour, BrushStyle::Solid);
        dc.draw_circle(
            x + unit + panel.from_dip_int(2),
            y + unit,
            panel.from_dip_int(1).max(1),
        );
    }
}
