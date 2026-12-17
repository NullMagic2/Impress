//! The native buttons retain tab navigation, accessible names and activation.
//! Only the face is painted, at the same device scale as the ribbon.
use super::*;
use plot::hex;
use render::chart::Color;
use wxdragon::{
    DeviceContext,
    dc::{BackgroundMode, MemoryDC},
    widgets::button::ButtonStyle,
};

pub(super) fn button(parent: &impl WxWidget, rect: (i32, i32, i32, i32)) -> Button {
    let b = Button::builder(parent)
        .with_style(ButtonStyle::BorderNone | ButtonStyle::ExactFit | ButtonStyle::NoText)
        .build();
    at(&b, rect.0, rect.1, rect.2, rect.3);
    b
}

enum Face<'a> {
    Step(usize, usize),
    Tile(&'a str, bool),
    Colors(&'a [Color], bool),
    Close,
}
fn update(b: Button, title: &str, face: Face<'_>) {
    let p = theme::palette();
    let accent = ui::accent();
    let active = matches!(face, Face::Tile(_, true) | Face::Colors(_, true))
        || matches!(face,Face::Step(i,n) if i==n);
    let card = matches!(face, Face::Tile(..) | Face::Colors(..));
    b.set_name(title);
    b.set_label(&title.replace('&', "&&"));
    b.set_tooltip(title);
    ui::states(b, |w, h, scale, hot, pressed| {
        let width = w as f32 / scale;
        let height = h as f32 / scale;
        let mid = height / 2.;
        let fill = mix(
            p.surface,
            accent,
            if pressed {
                0.16
            } else if hot {
                0.09
            } else if active && card {
                0.06
            } else {
                0.
            },
        );
        let border = if active || hot {
            accent
        } else {
            mix(p.edge, p.ink, 0.045)
        };
        let mut s = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><rect width="100%" height="100%" fill="{}"/>"#,
            hex(p.surface)
        );
        if card || hot {
            let stroke = if active && card { 2. } else { 1. };
            let a = 1. + stroke / 2.;
            s += &format!(
                r#"<rect x="{a}" y="{a}" width="{}" height="{}" rx="7" fill="{}" stroke="{}" stroke-width="{stroke}"/>"#,
                width - 2. * a,
                height - 2. * a,
                hex(fill),
                hex(border)
            );
        }
        let mut ink = if active { ui::link() } else { p.ink };
        let (left, right, cy, center) = match face {
            Face::Step(i, step) => {
                let bg = if active {
                    accent
                } else if i < step {
                    mix(p.surface, accent, 0.13)
                } else {
                    mix(p.surface, p.ink, 0.075)
                };
                ink = if active { ui::link() } else { ui::muted() };
                s += &format!(
                    r#"<circle cx="16" cy="{mid}" r="13.5" fill="{}"/>"#,
                    hex(bg)
                );
                if i < step {
                    s += &check(16., mid, ui::link());
                }
                (39., 3., mid, false)
            }
            Face::Tile(svg, selected) => {
                let y = (height - 80.) / 2.;
                s += &format!(
                    r#"<g transform="translate({} {y})">{}</g>"#,
                    (width - 72.) / 2.,
                    svg.split_once('>')?.1.strip_suffix("</svg>")?
                );
                if selected {
                    let x = width - 15.;
                    s += &format!(r#"<circle cx="{x}" cy="15" r="9" fill="{}"/>"#, hex(accent));
                    s += &check(x, 15., theme::contrast_ink(accent));
                }
                (4., 4., mid + 31., true)
            }
            Face::Colors(colors, _) => {
                let series = colors.len() == 1;
                for (i, &rgb) in colors.iter().enumerate() {
                    let x = 18 + i * 18;
                    let r = if series { 9 } else { 7 };
                    s += &format!(
                        r#"<circle cx="{x}" cy="{mid}" r="{r}" fill="{}" stroke="{}" stroke-opacity=".16"/>"#,
                        hex(rgb),
                        hex(p.ink)
                    );
                }
                if series {
                    s += &format!(
                        r#"<path d="M{} {}l3.5 3.5 3.5 -3.5" stroke="{}" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#,
                        width - 19.,
                        mid - 1.5,
                        hex(p.ink)
                    );
                    (33., 24., mid, false)
                } else {
                    (70., 5., mid, false)
                }
            }
            Face::Close => {
                s += &format!(
                    r#"<path d="M{} {}l10 10m-10 0l10 -10" stroke="{}" stroke-width="1.6" stroke-linecap="round"/>"#,
                    width / 2. - 5.,
                    mid - 5.,
                    hex(ui::muted())
                );
                (0., 0., mid, false)
            }
        };
        s += "</svg>";
        let tree = resvg::usvg::Tree::from_str(&s, &Default::default()).ok()?;
        let mut pix = tiny_skia::Pixmap::new(w, h)?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pix.as_mut(),
        );
        let mut bitmap = Bitmap::from_rgba(&picture_shapes::straight_rgba(&pix), w, h)?;
        if !matches!(face, Face::Close) {
            let mut dc = MemoryDC::new();
            dc.select_object(&mut bitmap);
            dc.set_background_mode(BackgroundMode::Transparent);
            if let Face::Step(i, step) = face {
                if i >= step {
                    dc.set_font(&ui::font((11. * scale).round() as i32, true)?);
                    dc.set_text_foreground(theme::wx(if active {
                        theme::contrast_ink(accent)
                    } else {
                        ink
                    }));
                    let num = (i + 1).to_string();
                    let (tw, th) = dc.get_text_extent(&num);
                    dc.draw_text(&num, (16. * scale) as i32 - tw / 2, h as i32 / 2 - th / 2);
                }
            }
            dc.set_text_foreground(theme::wx(ink));
            let max = ((width - left - right) * scale) as i32;
            let mut label = title.chars().take(100).collect::<String>();
            for points in (8..=10).rev() {
                dc.set_font(&ui::font((points as f32 * scale).round() as i32, active)?);
                if dc.get_text_extent(&label).0 <= max {
                    break;
                }
            }
            if label != title || dc.get_text_extent(&label).0 > max {
                let limit = max - dc.get_text_extent("…").0;
                while !label.is_empty() && dc.get_text_extent(&label).0 > limit {
                    label.pop();
                }
                label.push('…');
            }
            let (tw, th) = dc.get_text_extent(&label);
            dc.draw_text(
                &label,
                if center {
                    (w as i32 - tw) / 2
                } else {
                    (left * scale).round() as i32
                },
                (cy * scale).round() as i32 - th / 2,
            );
        }
        Some(bitmap)
    });
}
fn check(x: f32, y: f32, color: Color) -> String {
    format!(
        r#"<path d="M{} {}l3 3 5 -6" stroke="{}" fill="none" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
        x - 4.,
        y,
        hex(color)
    )
}

pub(super) fn header(dialog: Dialog, w: i32, h: i32, editing: bool) -> [Button; 3] {
    let title = if editing { "Edit chart" } else { "Insert chart" };
    let bar = ui::header(dialog, w, h, title, true);
    let close = button(&bar, (w - 64, (h - 38) / 2, 36, 36));
    update(close, &text("Close"), Face::Close);
    close.on_click(move |_| dialog.end_modal(ID_CANCEL));
    let scale = dialog.from_dip_int(100);
    let widths = STEPS.map(|key| bar.get_text_extent(&text(key)).width * 100 / scale + 49);
    if let Some(font) = ui::font(14, true) {
        bar.set_font(&font);
    }
    let start = (bar.get_text_extent(&text(title)).width * 100 / scale + 82).max(226);
    let available = w - start - 84;
    let total = widths.iter().sum::<i32>();
    let widths = widths.map(|width| {
        if total + 16 > available {
            width * (available - 16) / total
        } else {
            width
        }
    });
    let gap = ((available - widths.iter().sum::<i32>()) / 2).clamp(8, 54);
    let mut x = ((w - widths.iter().sum::<i32>()) / 2 - gap).max(start);
    std::array::from_fn(|i| {
        let b = button(&bar, (x, (h - 42) / 2, widths[i], 40));
        x += widths[i];
        if i < 2 {
            ui::panel(&bar, (x + 3, h / 2 - 1, gap - 6, 1), theme::palette().edge);
        }
        x += gap;
        b
    })
}
pub(super) fn step(b: Button, i: usize, current: usize) {
    update(b, &text(STEPS[i]), Face::Step(i, current));
}
pub(super) fn tile(b: Button, i: usize, selected: bool) {
    let (kind, key, _, palette) = TYPES[i];
    // "Bar" also names a tab stop and "Pie" names a geometric shape.
    let caption = match (crate::i18n::language(), kind) {
        (crate::i18n::Language::English, _) => key,
        (_, Kind::Bar) => "Bar chart",
        (_, Kind::Pie) => "Pie chart",
        _ => key,
    };
    update(
        b,
        &text(caption),
        Face::Tile(&examples::icon(kind, palette), selected),
    );
}
pub(super) fn palette(b: Button, i: usize, selected: bool) {
    update(
        b,
        &text(PRESETS[i]),
        Face::Colors(&[swatch(i, 0), swatch(i, 1), swatch(i, 2)], selected),
    );
}
pub(super) fn series(b: Button, name: &str, color: Color) {
    update(b, name, Face::Colors(&[color], false));
}
