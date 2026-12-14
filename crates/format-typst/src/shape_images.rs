//! Export Impress shapes as editable Typst curves.
use crate::text_export::typst_string;
use model::{AnchorReference, BlockImage, Document, ImageAlignment, ImageWrap, InlineImage, ResourceId, SectionProperties};
use render::picture_shapes::{line_ends, shape_elements};
use render::shape_bitmap::{picture_shape, ElementPaint, OutlinePattern, OutlineWeight, ShapeArrow};
use render::{PathVerb, Point};

pub(crate) const HELPER: &str = include_str!("shape.typ");

pub(crate) fn inline(document: Option<&Document>, image: &InlineImage) -> Option<String> {
    shape(document?, &image.resource, image.width_mm, image.height_mm, "")
}

pub(crate) fn block(image: &BlockImage, document: &Document, page: &SectionProperties) -> Option<String> {
    let placement = match &image.anchor {
        Some(anchor) if image.wrap != ImageWrap::Inline && anchor.validate().is_ok() => {
            let (x, y) = (anchor.x_mm, anchor.y_mm);
            match anchor.reference {
                AnchorReference::Paragraph => format!(", reference: \"paragraph\", position: ({x:.3}mm, {y:.3}mm)"),
                AnchorReference::Page => format!(
                    ", reference: \"page\", position: ({x:.3}mm, {y:.3}mm), page-origin: ({:.3}mm, {:.3}mm)",
                    page.margin_left_mm, page.margin_top_mm,
                ),
            }
        }
        _ => {
            let alignment = match image.alignment {
                ImageAlignment::Left => "left",
                ImageAlignment::Center => "center",
                ImageAlignment::Right => "right",
            };
            format!(", reference: \"block\", alignment: {alignment}")
        }
    };
    shape(document, &image.resource, image.width_mm, image.height_mm, &placement)
}

fn shape(document: &Document, id: &ResourceId, width: f32, height: f32, placement: &str) -> Option<String> {
    let resource = document.resources.get(id)?;
    if resource.media_type != "image/png" || !width.is_finite() || width <= 0.0 || !height.is_finite() || height <= 0.0 {
        return None;
    }
    let shape = picture_shape(resource.original_name.as_deref(), resource.data.as_slice())?;
    let geometry = shape_elements(&shape.preset, 1.0)?;
    let ends = if matches!(shape.preset.as_str(), "line" | "lineInv" | "bentConnector3" | "curvedConnector3") {
        let (start, end) = line_ends(&geometry.first()?.path);
        format!(", start-arrow: {}, end-arrow: {}, ends: ({}, {})",
            arrow(shape.start_arrow), arrow(shape.end_arrow), endpoint(start), endpoint(end))
    } else {
        String::new()
    };
    let paths = geometry.iter().enumerate().map(|(index, part)| {
        let commands = part.path.verbs.iter().map(command).collect::<Vec<_>>().join(", ");
        let colors = shape.element_colors(index);
        let fill = if part.fill { element_paint(colors.fill) } else { "none".into() };
        let outline = element_paint(colors.outline);
        format!("  // Element {}\n  (fill: {}, stroke: {}, fill-color: {fill}, outline-color: {outline},\n   draw: p => ({commands},)),", index + 1, part.fill, part.stroke)
    }).collect::<Vec<_>>().join("\n");
    let preset = typst_string(&shape.preset);
    let fill = color(shape.fill);
    let outline = color(shape.outline);
    let pattern = match shape.pattern {
        OutlinePattern::Solid => "solid",
        OutlinePattern::SquareDots => "square-dots",
        OutlinePattern::RoundDots => "round-dots",
        OutlinePattern::ShortDashes => "short-dashes",
        OutlinePattern::LongDashes => "long-dashes",
        OutlinePattern::RoundedDashes => "rounded-dashes",
        OutlinePattern::DashDot => "dash-dot",
        OutlinePattern::DashDotDot => "dash-dot-dot",
    };
    let weight_px = match shape.weight {
        OutlineWeight::Hairline => 1.0,
        OutlineWeight::Thin => 3.0,
        OutlineWeight::Medium => 5.0,
        OutlineWeight::Thick => 9.0,
        OutlineWeight::Heavy => 15.0,
        OutlineWeight::ExtraHeavy => 23.0,
    };
    let weight = width.min(height) * weight_px / 512.0;
    let rotation = shape.rotation.rem_euclid(360.0);
    let placement = if placement.is_empty() { ", reference: \"inline\", position: (0mm, 0mm)" } else { placement };
    Some(format!(
        "#impress-shape(\n  {preset}, width: {width:.3}mm, height: {height:.3}mm{placement},\n  \
         fill: {fill}, outline: {outline}, outline-type: \"{pattern}\", outline-width: {weight:.4}mm, rotation: {rotation:.3}deg{ends},\n  (\n{paths}\n  ),\n)"
    ))
}

fn element_paint(paint: ElementPaint) -> String {
    match paint {
        ElementPaint::Inherit => "auto".into(),
        ElementPaint::None => "none".into(),
        ElementPaint::Color(rgb) => color(Some(rgb)),
    }
}

fn color(value: Option<[u8; 3]>) -> String {
    value.map_or_else(|| "none".into(), |[r, g, b]| format!("rgb(\"#{r:02x}{g:02x}{b:02x}\")"))
}

fn arrow(arrow: ShapeArrow) -> &'static str {
    match arrow {
        ShapeArrow::None => "none",
        ShapeArrow::Open => "\"open\"",
        ShapeArrow::Filled => "\"filled\"",
        ShapeArrow::Diamond => "\"diamond\"",
    }
}

fn endpoint(points: Option<(Point, Point)>) -> String {
    let Some((tip, inward)) = points else { return "none".into(); };
    let (dx, dy) = (inward.x - tip.x, inward.y - tip.y);
    let length = dx.hypot(dy);
    if length <= f32::EPSILON { return "none".into(); }
    format!("({:.6}, {:.6}, {:.6}, {:.6})", tip.x, tip.y, dx / length, dy / length)
}

fn command(verb: &PathVerb) -> String {
    let at = |p: Point| format!("p({:.6}, {:.6})", p.x, p.y);
    match *verb {
        PathVerb::MoveTo(p) => format!("curve.move({})", at(p)),
        PathVerb::LineTo(p) => format!("curve.line({})", at(p)),
        PathVerb::QuadTo { ctrl, to } => format!("curve.quad({}, {})", at(ctrl), at(to)),
        PathVerb::CubicTo { ctrl1, ctrl2, to } => format!("curve.cubic({}, {}, {})", at(ctrl1), at(ctrl2), at(to)),
        PathVerb::Close => "curve.close()".into(),
    }
}
