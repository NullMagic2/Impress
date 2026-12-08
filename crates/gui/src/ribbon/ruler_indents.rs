//! Paragraph-indent ruler handles; dragging produces a semantic property patch.
use super::*;
use wxdragon::{
    dc::AutoBufferedPaintDC,
    widgets::panel::Panel,
};

const HALF_WIDTH_DIP: i32 = 5;
const HIT_WIDTH_DIP: i32 = 7;
const FIRST_TOP_DIP: i32 = 2;
const FIRST_BOTTOM_DIP: i32 = 10;
const HANGING_TOP_DIP: i32 = 15;
const HANGING_BOTTOM_DIP: i32 = 23;
const BOX_TOP_DIP: i32 = 24;
const BOX_HEIGHT_DIP: i32 = 7;
/// Keep a usable text width while moving either boundary.
const MIN_TEXT_WIDTH_MM: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Indents {
    pub left: f32,
    pub right: f32,
    pub first: f32,
}
impl Indents {
    pub fn from_properties(properties: &ParagraphProperties) -> Self {
        Self {
            left: properties.left_indent_mm.unwrap_or(0.0),
            right: properties.right_indent_mm.unwrap_or(0.0),
            first: properties.first_line_indent_mm.unwrap_or(0.0),
        }
    }
    pub fn position(self, handle: Handle, width: f32) -> f32 {
        match handle {
            Handle::FirstLine => self.left + self.first,
            Handle::Hanging | Handle::Left => self.left,
            Handle::Right => width - self.right,
        }
    }
    pub fn moved(self, handle: Handle, position: f32, width: f32) -> Self {
        let mut after = self;
        let right = (width - self.right).max(MIN_TEXT_WIDTH_MM);
        let first = (self.left + self.first).clamp(0.0, right);
        match handle {
            Handle::FirstLine => after.first = position.clamp(0.0, right) - self.left,
            Handle::Hanging => {
                after.left = position.clamp(0.0, (right - MIN_TEXT_WIDTH_MM).max(0.0));
                after.first = first - after.left;
            }
            Handle::Left => {
                after.left = position.clamp(
                    (-self.first).max(0.0),
                    (right - MIN_TEXT_WIDTH_MM - self.first.max(0.0)).max((-self.first).max(0.0)),
                );
            }
            Handle::Right => {
                after.right = width
                    - position.clamp(
                        (self.left + self.first.max(0.0) + MIN_TEXT_WIDTH_MM).min(width),
                        width,
                    )
            }
        }
        after
    }
    /// Snap the value represented by the handle. Right indents are measured
    /// from the right boundary; first-line indents are relative to the body.
    pub fn dragged(self, handle: Handle, position: f32, width: f32, step: f32) -> Self {
        let (origin, direction) = match handle {
            Handle::Right => (width, -1.0),
            Handle::FirstLine => (self.left, 1.0),
            Handle::Hanging | Handle::Left => (0.0, 1.0),
        };
        let amount = (position - origin) * direction;
        let snapped = origin + (amount / step).round() * step * direction;
        self.moved(handle, snapped, width)
    }
    pub fn dragged_centered(self, handle: Handle, delta: f32, width: f32, step: f32, markers: Self) -> Self {
        // Center alignment places ink halfway between the two indent boundaries.
        let shift = (delta / step).round() * step;
        if handle == Handle::FirstLine {
            let start = markers.position(handle, width);
            let max_first = (width - self.left - self.right - MIN_TEXT_WIDTH_MM).max(self.first);
            let change = (2.0 * shift.max(-start)).min(max_first - self.first);
            return Self { first: self.first + change, ..self };
        }
        // Use the opposite inset once the near inset reaches zero. This also
        // allows moving a centered title outward from its original zero indents.
        let shift = shift.clamp(-markers.left.max(0.0), markers.right.max(0.0));
        let common = self.left.min(self.right);
        let limit = (width - 2.0 * common - self.first.max(0.0) - MIN_TEXT_WIDTH_MM).max(0.0);
        let difference = (self.left - self.right + 2.0 * shift).clamp(-limit, limit);
        Self { left: common + difference.max(0.0), right: common + (-difference).max(0.0), ..self }
    }
    pub fn value(self, handle: Handle) -> f32 {
        match handle {
            Handle::FirstLine => self.first,
            Handle::Right => self.right,
            Handle::Hanging | Handle::Left => self.left,
        }
    }
    pub fn patch(self, handle: Handle) -> ParagraphProperties {
        let mut patch = ParagraphProperties::default();
        match handle {
            Handle::FirstLine => patch.first_line_indent_mm = Some(self.first),
            Handle::Hanging => {
                patch.left_indent_mm = Some(self.left);
                patch.first_line_indent_mm = Some(self.first);
            }
            Handle::Left => patch.left_indent_mm = Some(self.left),
            Handle::Right => patch.right_indent_mm = Some(self.right),
        }
        patch
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    FirstLine,
    Hanging,
    Left,
    Right,
}
impl Handle {
    pub fn drag_action(self, shift: bool) -> Self {
        if self == Self::Hanging && !shift { Self::Left } else { self }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::FirstLine => "First-line indent",
            Self::Hanging => "Hanging indent",
            Self::Left => "Left indent",
            Self::Right => "Right indent",
        }
    }
}

pub(super) fn hit(
    panel: &Panel,
    indents: Indents,
    start: f32,
    pixels_per_mm: f32,
    width: f32,
    x: i32,
    y: i32,
) -> Option<Handle> {
    [
        Handle::Left,
        Handle::FirstLine,
        Handle::Hanging,
        Handle::Right,
    ]
    .into_iter()
    .find(|&handle| {
        let center = start + indents.position(handle, width) * pixels_per_mm;
        let (top, bottom) = match handle {
            Handle::FirstLine => (FIRST_TOP_DIP, FIRST_BOTTOM_DIP),
            Handle::Hanging | Handle::Right => (HANGING_TOP_DIP, HANGING_BOTTOM_DIP),
            Handle::Left => (BOX_TOP_DIP, BOX_TOP_DIP + BOX_HEIGHT_DIP),
        };
        (x as f32 - center).abs() <= panel.from_dip_int(HIT_WIDTH_DIP) as f32
            && y >= panel.from_dip_int(top)
            && y <= panel.from_dip_int(bottom)
    })
}
pub(super) fn paint(
    dc: &AutoBufferedPaintDC,
    panel: &Panel,
    indents: Indents,
    start: f32,
    pixels_per_mm: f32,
    width: f32,
    active: Option<Handle>,
) {
    let size = panel.get_client_size();
    let Some((mut pixels, canvas)) = crate::crisp::Canvas::new(panel, size.width, size.height) else { return; };
    let d = |v| panel.from_dip_int(v) as f32;
    let mut ink = tiny_skia::Paint::default();
    ink.set_color_rgba8(0, 0, 0, 255);
    let mut paper = tiny_skia::Paint::default();
    paper.set_color_rgba8(255, 255, 255, 255);
    for handle in [Handle::FirstLine, Handle::Hanging, Handle::Left, Handle::Right] {
        // Page text is rasterized in device pixels. Rounding here in logical
        // pixels moved the left/right markers inward by a device pixel on
        // HiDPI displays, even though their page coordinates were correct.
        let x = pixel_aligned(start + indents.position(handle, width) * pixels_per_mm, canvas.scale());
        let half = d(HALF_WIDTH_DIP);
        let mut path = tiny_skia::PathBuilder::new();
        if handle == Handle::Left {
            let top = d(BOX_TOP_DIP);
            path.move_to(x - half, top);
            path.line_to(x + half, top);
            path.line_to(x + half, top + d(BOX_HEIGHT_DIP));
            path.line_to(x - half, top + d(BOX_HEIGHT_DIP));
        } else {
            let (top, bottom) = if handle == Handle::FirstLine {
                (d(FIRST_TOP_DIP), d(FIRST_BOTTOM_DIP))
            } else { (d(HANGING_TOP_DIP), d(HANGING_BOTTOM_DIP)) };
            if handle == Handle::FirstLine {
                path.move_to(x - half, top);
                path.line_to(x + half, top);
                path.line_to(x, bottom);
            } else {
                path.move_to(x, top);
                path.line_to(x + half, bottom);
                path.line_to(x - half, bottom);
            }
        }
        path.close();
        let Some(path) = path.finish() else { continue; };
        pixels.fill_path(&path, if active == Some(handle) || (active == Some(Handle::Left) && handle == Handle::Hanging) { &ink } else { &paper },
            tiny_skia::FillRule::Winding, crate::crisp::transform(), None);
        pixels.stroke_path(&path, &ink, &tiny_skia::Stroke { width: d(1).max(1.0), ..Default::default() },
            crate::crisp::transform(), None);
    }
    canvas.present(dc, &pixels, 0, 0);
}

/// Retain half-logical-pixel positions on a 2× monitor, just as the page
/// renderer does. `wxDC`'s integer polygon coordinates cannot represent them.
pub(super) fn pixel_aligned(position: f32, device_scale: f32) -> f32 {
    let scale = device_scale.max(1.0);
    (position * scale).round() / scale
}
