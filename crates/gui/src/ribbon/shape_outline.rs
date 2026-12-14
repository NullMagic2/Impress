//! The outline dropdown and the stroke renderer shared by its preview and shapes.
use super::*;
use editor::{OutlinePattern, OutlineWeight, ShapeAppearance, ShapeArrow};
use render::{PathVerb, Point, VectorPath};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};
use wxdragon::{
    event::{EventType, WxEvtHandler},
    geometry::Rect,
    sizers::{BoxSizer, FlexGridSizer, Orientation, SizerFlag},
    syssettings::{SystemColour, SystemSettings},
    widgets::{Panel, StaticBitmap, StaticText, bitmaptogglebutton::BitmapToggleButton},
    Bitmap,
};

const WEIGHTS: [(OutlineWeight, &str); 6] = [
    (OutlineWeight::Hairline, "Hairline"),
    (OutlineWeight::Thin, "Thin"),
    (OutlineWeight::Medium, "Medium"),
    (OutlineWeight::Thick, "Thick"),
    (OutlineWeight::Heavy, "Heavy"),
    (OutlineWeight::ExtraHeavy, "Extra heavy"),
];
const PATTERNS: [(OutlinePattern, &str); 8] = [
    (OutlinePattern::Solid, "Solid"),
    (OutlinePattern::SquareDots, "Square dots"),
    (OutlinePattern::RoundDots, "Round dots"),
    (OutlinePattern::ShortDashes, "Short dashes"),
    (OutlinePattern::LongDashes, "Long dashes"),
    (OutlinePattern::RoundedDashes, "Rounded dashes"),
    (OutlinePattern::DashDot, "Dash-dot"),
    (OutlinePattern::DashDotDot, "Dash-dot-dot"),
];
const ARROWS: [(ShapeArrow, &str); 4] = [
    (ShapeArrow::None, "None"),
    (ShapeArrow::Open, "Open arrow"),
    (ShapeArrow::Filled, "Filled arrow"),
    (ShapeArrow::Diamond, "Diamond"),
];

pub(super) fn show(ribbon: &Ribbon, id: NodeId, anchor: Rect, shape: &ShapeAppearance, part: Option<usize>) {
    if part.is_some() {
        // Per-part paint is independent; stroke pattern, thickness and arrow
        // ends continue to describe the whole shape.
        picture_shapes::show_color(ribbon, id, anchor, false, shape, part);
        return;
    }
    let popup = dropdown::create(&ribbon.ui.main_frame, "Shape Outline", Size::new(1, 1));
    let origin = dropdown::origin(&popup);
    let panel = Panel::builder(&popup).with_pos(origin).build();
    panel.set_name("shape_outline_menu");
    panel.set_background_color(SystemSettings::get_colour(SystemColour::Window));
    let pad = panel.from_dip_int(10);
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let body = BoxSizer::builder(Orientation::Vertical).build();
    let color = Button::builder(&panel).with_label(&crate::i18n::text("Color…")).build();
    color.set_name("shape_outline_color");
    let hex = shape.outline.map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"));
    if let Some(swatch) = styles::colour_swatch(&color, hex.as_deref(), true) {
        color.set_bitmap(&swatch, ButtonBitmapPosition::Left);
    }
    let preview = StaticBitmap::builder(&panel).with_bitmap(sample(&panel, shape, 142, 28)).build();
    let toolbar = BoxSizer::builder(Orientation::Horizontal).build();
    toolbar.add(&preview, 0, SizerFlag::AlignCenterVertical | SizerFlag::Right, pad);
    toolbar.add_stretch_spacer(1);
    toolbar.add(&color, 0, SizerFlag::AlignCenterVertical, 0);
    body.add_sizer(&toolbar, 0, SizerFlag::Expand | SizerFlag::Bottom, pad);

    let update: Rc<dyn Fn(OutlineChange)> = {
        let owner = ribbon.owner.clone();
        let id = id.clone();
        Rc::new(move |change| {
            let Some(ribbon) = owner.upgrade() else { return; };
            // Thickness, pattern and arrows describe whole shapes: every
            // selected shape changes, including those with a part selected.
            let mut targets = vec![(id.clone(), None, None)];
            targets.extend(objects_ui::shape_targets(&ribbon.state.borrow()).into_iter()
                .map(|target| (target.id, None, None)));
            if let Err(error) = picture_shapes::update_targets(&ribbon, &targets, |shape, _| change.apply(shape)) {
                ribbon.state.borrow_mut().action_status = Some(error);
                return;
            }
            if let Some(shape) = picture_shapes::appearance(&ribbon.state.borrow().editor, &id) {
                if let Some(bitmap) = sample(&panel, &shape, 142, 28) { preview.set_bitmap(&bitmap); }
            }
        })
    };
    let medium = ShapeAppearance { outline: None, ..ShapeAppearance::new("line") };
    let weight = tiles(&panel, &body, "Thickness", &WEIGHTS, shape.weight, 6, 49, &update, |value| {
        (OutlineChange::Weight(value), ShapeAppearance { weight: value, ..medium.clone() })
    });
    tiles(&panel, &body, "Line pattern", &PATTERNS, shape.pattern, 4, 76, &update, |value| {
        (OutlineChange::Pattern(value), ShapeAppearance { pattern: value, ..medium.clone() })
    });
    if supports_arrows(&shape.preset) {
        tiles(&panel, &body, "Start arrow", &ARROWS, shape.start_arrow, 4, 76, &update, |value| {
            (OutlineChange::StartArrow(value), ShapeAppearance { start_arrow: value, ..medium.clone() })
        });
        tiles(&panel, &body, "End arrow", &ARROWS, shape.end_arrow, 4, 76, &update, |value| {
            (OutlineChange::EndArrow(value), ShapeAppearance { end_arrow: value, ..medium.clone() })
        });
    }
    root.add_sizer(&body, 0, SizerFlag::All | SizerFlag::Expand, pad);
    panel.set_sizer_and_fit(root, true);
    let size = panel.get_size();
    popup.set_size(Size::new(size.width + 2 * origin.x, size.height + 2 * origin.y));
    let owner = ribbon.owner.clone();
    color.on_click(move |_| {
        let Some(ribbon) = owner.upgrade() else { return; };
        let shape = picture_shapes::appearance(&ribbon.state.borrow().editor, &id);
        dropdown::dismiss(popup);
        if let Some(shape) = shape { picture_shapes::show_color(&ribbon, id.clone(), anchor, false, &shape, None); }
    });
    let owner = ribbon.owner.clone();
    popup.bind_internal(EventType::CHAR_HOOK, move |event| {
        if event.get_key_code() == Some(wxdragon::keycode::WXK_ESCAPE) {
            dropdown::dismiss(popup);
            if let Some(ribbon) = owner.upgrade() { ribbon.focus_document(); }
        } else {
            event.skip(true);
        }
    });
    if let Some(weight) = weight {
        dropdown::show_below_rect(popup, anchor, &weight);
    } else {
        dropdown::show_below_rect(popup, anchor, &color);
    }
}

#[derive(Clone, Copy)]
enum OutlineChange {
    Weight(OutlineWeight), Pattern(OutlinePattern), StartArrow(ShapeArrow), EndArrow(ShapeArrow),
}

impl OutlineChange {
    fn apply(self, shape: &mut ShapeAppearance) {
        match self {
            Self::Weight(weight) => shape.weight = weight,
            Self::Pattern(pattern) => shape.pattern = pattern,
            Self::StartArrow(arrow) => shape.start_arrow = arrow,
            Self::EndArrow(arrow) => shape.end_arrow = arrow,
        }
    }
}

/// Native toggle buttons keep the whole set visible with a preview and a
/// checked state for each selected option.
fn tiles<T: Copy + PartialEq + 'static>(
    panel: &Panel,
    body: &BoxSizer,
    name: &str,
    options: &'static [(T, &str)],
    active: T,
    columns: i32,
    tile_width: i32,
    update: &Rc<dyn Fn(OutlineChange)>,
    option: impl Fn(T) -> (OutlineChange, ShapeAppearance),
) -> Option<BitmapToggleButton> {
    let d = |n| panel.from_dip_int(n);
    let title = crate::i18n::text(name);
    let label = StaticText::builder(panel).with_label(&title).build();
    label.set_foreground_color(SystemSettings::get_colour(SystemColour::WindowText));
    body.add(&label, 0, SizerFlag::Top | SizerFlag::Bottom, d(5));
    let grid = FlexGridSizer::builder(0, columns).with_gap(Size::new(d(4), d(4))).build();
    let mut controls = Vec::new();
    let mut current = None;
    for &(value, label) in options {
        let (change, appearance) = option(value);
        let button = BitmapToggleButton::builder(panel)
            .with_bitmap(sample(panel, &appearance, tile_width - 10, 24))
            .with_size(Size::new(d(tile_width), d(33)))
            .build();
        let label = crate::i18n::text(label);
        button.set_tooltip(&label);
        button.set_accessibility_label(&format!("{title} · {label}"));
        button.set_value(value == active);
        if value == active { current = Some(button); }
        controls.push((button, change));
        grid.add(&button, 0, SizerFlag::empty(), 0);
    }
    let peers: Rc<Vec<_>> = Rc::new(controls.iter().map(|(button, _)| *button).collect());
    for (index, (button, change)) in controls.into_iter().enumerate() {
        let update = Rc::clone(update);
        let peers = Rc::clone(&peers);
        button.on_toggle(move |_| {
            update(change);
            for (at, peer) in peers.iter().enumerate() { peer.set_value(at == index); }
        });
    }
    body.add_sizer(&grid, 0, SizerFlag::empty(), 0);
    current
}

fn sample(panel: &Panel, shape: &ShapeAppearance, width_dip: i32, height_dip: i32) -> Option<Bitmap> {
    let d = |value| panel.from_dip_int(value) as f32;
    let (width, height) = (d(width_dip), d(height_dip));
    let mut pixmap = Pixmap::new(width as u32, height as u32)?;
    let ink = SystemSettings::get_colour(SystemColour::WindowText);
    let [r, g, b] = shape.outline.unwrap_or([ink.r, ink.g, ink.b]);
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    paint.anti_alias = true;
    let path = VectorPath { verbs: vec![
        PathVerb::MoveTo(Point::new(d(5), height / 2.0)),
        PathVerb::LineTo(Point::new(width - d(5), height / 2.0)),
    ] };
    paint_stroke(&mut pixmap, &path, &paint, shape, stroke_width(shape.weight) * d(10) / 25.0, Transform::identity());
    Bitmap::from_rgba(&picture_shapes::straight_rgba(&pixmap), width as u32, height as u32)
}

pub(super) fn supports_arrows(preset: &str) -> bool {
    matches!(preset, "line" | "lineInv" | "bentConnector3" | "curvedConnector3")
}

pub(super) fn stroke_width(weight: OutlineWeight) -> f32 {
    match weight {
        OutlineWeight::Hairline => 1.0,
        OutlineWeight::Thin => 3.0,
        OutlineWeight::Medium => 5.0,
        OutlineWeight::Thick => 9.0,
        OutlineWeight::Heavy => 15.0,
        OutlineWeight::ExtraHeavy => 23.0,
    }
}

fn arrow_size(width: f32) -> f32 { width.max(3.0) }

pub(super) fn inset(shape: &ShapeAppearance, width: f32) -> f32 {
    let arrows = supports_arrows(&shape.preset)
        && (shape.start_arrow != ShapeArrow::None || shape.end_arrow != ShapeArrow::None);
    if arrows { arrow_size(width) * 2.6 + 1.0 } else { width / 2.0 + 0.5 }
}

fn patterned_stroke(pattern: OutlinePattern, width: f32) -> Stroke {
    let (cap, multiples): (_, &[f32]) = match pattern {
        OutlinePattern::Solid => (LineCap::Butt, &[]),
        OutlinePattern::SquareDots => (LineCap::Butt, &[1.0, 1.4]),
        OutlinePattern::RoundDots => (LineCap::Round, &[0.05, 2.2]),
        OutlinePattern::ShortDashes => (LineCap::Butt, &[3.0, 2.0]),
        OutlinePattern::LongDashes => (LineCap::Butt, &[7.0, 3.0]),
        OutlinePattern::RoundedDashes => (LineCap::Round, &[4.0, 2.8]),
        OutlinePattern::DashDot => (LineCap::Butt, &[5.0, 2.0, 1.0, 2.0]),
        OutlinePattern::DashDotDot => (LineCap::Butt, &[5.0, 2.0, 1.0, 2.0, 1.0, 2.0]),
    };
    let dash = if multiples.is_empty() { None } else {
        // Keep hairline patterns distinct even after the bitmap is scaled down.
        StrokeDash::new(multiples.iter().map(|value| value * width.max(3.0)).collect(), 0.0)
    };
    let line_join = if width > stroke_width(OutlineWeight::Medium) { LineJoin::Round } else { LineJoin::Miter };
    Stroke { width, line_cap: cap, line_join, dash, ..Default::default() }
}

pub(super) fn paint_stroke(
    pixmap: &mut Pixmap, path: &VectorPath, paint: &Paint, shape: &ShapeAppearance, width: f32, transform: Transform,
) {
    let Some(line) = render::picture_shapes::skia_path(path) else { return; };
    pixmap.stroke_path(&line, paint, &patterned_stroke(shape.pattern, width), transform, None);
    if supports_arrows(&shape.preset) && (shape.start_arrow != ShapeArrow::None || shape.end_arrow != ShapeArrow::None) {
        let (start, end) = render::picture_shapes::line_ends(path);
        for (points, arrow) in [(start, shape.start_arrow), (end, shape.end_arrow)] {
            if let Some((tip, inward)) = points {
                paint_arrow(pixmap, tip, inward, paint, arrow, width, transform);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_image(shape: &ShapeAppearance) -> Pixmap {
        let mut pixmap = Pixmap::new(128, 80).unwrap();
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 255);
        let line = VectorPath { verbs: vec![
            PathVerb::MoveTo(Point::new(10.0, 40.0)),
            PathVerb::LineTo(Point::new(118.0, 40.0)),
        ] };
        paint_stroke(&mut pixmap, &line, &paint, shape, stroke_width(shape.weight), Transform::identity());
        pixmap
    }

    #[test]
    fn thickness_and_patterns_change_the_rendered_line() {
        let mut shape = ShapeAppearance::new("line");
        shape.weight = OutlineWeight::Thin;
        let thin = line_image(&shape);
        shape.weight = OutlineWeight::Thick;
        let thick = line_image(&shape);
        assert_eq!(thin.pixel(20, 43).unwrap().alpha(), 0);
        assert_eq!(thick.pixel(20, 43).unwrap().alpha(), 255);
        shape.pattern = OutlinePattern::RoundDots;
        let dotted = line_image(&shape);
        assert!(dotted.pixel(16, 40).unwrap().alpha() < 255);
        assert!(dotted.pixel(30, 40).unwrap().alpha() > 0);
    }

    #[test]
    fn arrowheads_extend_outside_the_line_with_independent_ends() {
        let mut shape = ShapeAppearance::new("line");
        let before = line_image(&shape);
        shape.end_arrow = ShapeArrow::Filled;
        let after = line_image(&shape);
        assert_eq!(before.pixel(101, 45).unwrap().alpha(), 0);
        assert_eq!(after.pixel(101, 45).unwrap().alpha(), 255);
        assert_eq!(after.pixel(27, 45).unwrap().alpha(), 0);
    }
}

fn paint_arrow(
    pixmap: &mut Pixmap, tip: Point, inward: Point, paint: &Paint, arrow: ShapeArrow, width: f32, transform: Transform,
) {
    if arrow == ShapeArrow::None { return; }
    let (dx, dy) = (inward.x - tip.x, inward.y - tip.y);
    let distance = dx.hypot(dy);
    if distance <= f32::EPSILON { return; }
    let (ux, uy) = (dx / distance, dy / distance);
    let at = |along: f32, across: f32| (tip.x + ux * along - uy * across, tip.y + uy * along + ux * across);
    let scale = arrow_size(width);
    let length = 4.5 * scale;
    let base = if arrow == ShapeArrow::Diamond { length / 2.0 } else { length };
    let (lx, ly) = at(base, 2.1 * scale);
    let (rx, ry) = at(base, -2.1 * scale);
    let mut path = PathBuilder::new();
    path.move_to(lx, ly);
    path.line_to(tip.x, tip.y);
    path.line_to(rx, ry);
    if arrow == ShapeArrow::Diamond {
        let (x, y) = at(length, 0.0);
        path.line_to(x, y);
    }
    if arrow != ShapeArrow::Open { path.close(); }
    if let Some(path) = path.finish() {
        if arrow == ShapeArrow::Open {
            let stroke = Stroke { width, line_cap: LineCap::Round, ..Default::default() };
            pixmap.stroke_path(&path, paint, &stroke, transform, None);
        } else {
            pixmap.fill_path(&path, paint, FillRule::Winding, transform, None);
        }
    }
}
