//! Shared native controls for the Font Manager and chart wizard.
use super::dialog_controls::at;
use super::*;
use crate::i18n::text;
use wxdragon::{
    BrushStyle, DeviceContext, PenStyle,
    event::WindowEvents,
    widgets::{Panel, StaticText, TextCtrl},
};
use wxdragon::{
    bitmap::Bitmap,
    dc::{BackgroundMode, MemoryDC},
    font::{Font, FontFamily, FontStyle, FontWeight},
    widgets::{button::ButtonStyle, panel::PanelStyle, textctrl::TextCtrlStyle},
};

const CORNER_DIP: i32 = 14;
unsafe extern "C" {
    fn wxd_Dialog_ShapedStyle() -> i32;
    fn wxd_Dialog_RoundCorners(dialog: *mut std::ffi::c_void, radius_dip: i32);
}

pub(super) fn window(parent: &impl WxWidget, key: &str) -> Dialog {
    // The window must be created with the native shaped-window flag.
    let style = unsafe { wxd_Dialog_ShapedStyle() };
    wxdragon::dialogs::DialogBuilder::new(parent, &text(key))
        .with_style(wxdragon::dialogs::DialogStyle::from_bits_retain(style as _))
        .build()
}

// Let the dialog's one-DIP edge show around the outer arc. The inner edge
// stays straight where the header or footer meets the content.
pub(super) fn paint_band(band: Panel, dc: &impl DeviceContext, top: bool) {
    let size = band.get_client_size();
    let radius = band.from_dip_int(CORNER_DIP - 1);
    dc.set_background(theme::wx(theme::palette().edge));
    dc.clear();
    let color = band.get_background_color();
    dc.set_brush(color, BrushStyle::Solid);
    dc.set_pen(color, 1, PenStyle::Solid);
    dc.draw_rounded_rectangle(
        0,
        if top { 0 } else { -radius },
        size.width,
        size.height + radius,
        radius as f64,
    );
}

pub(super) type Rgb = [u8; 3];
pub(super) fn accent() -> Rgb {
    let p = theme::palette();
    if p.customized() {
        p.accent
    } else {
        [52, 94, 214]
    }
}
pub(super) fn muted() -> Rgb {
    let p = theme::palette();
    if p.customized() {
        mix(p.ink, p.surface, 0.26)
    } else {
        [86, 105, 135]
    }
}
pub(super) fn wash() -> Rgb {
    let p = theme::palette();
    if p.customized() {
        mix(p.surface, p.chrome, 0.45)
    } else {
        [245, 248, 252]
    }
}
pub(super) fn tint() -> Rgb {
    let p = theme::palette();
    mix(p.surface, p.chrome, 0.20)
}
pub(super) fn link() -> Rgb {
    let p = theme::palette();
    mix(
        accent(),
        p.ink,
        if theme::contrast_ink(accent()) == theme::contrast_ink(p.surface) {
            0.42
        } else {
            0.10
        },
    )
}
pub(super) fn font(pt: i32, bold: bool) -> Option<Font> {
    Font::new_with_details(
        pt,
        FontFamily::Default as i32,
        FontStyle::Normal as i32,
        if bold {
            FontWeight::Bold
        } else {
            FontWeight::Normal
        } as i32,
        false,
        "",
    )
}
pub(super) fn label(
    parent: &impl WxWidget,
    key: &str,
    rect: (i32, i32, i32, i32),
    pt: i32,
    bold: bool,
) -> StaticText {
    let s = StaticText::builder(parent).with_label(&text(key)).build();
    if let Some(f) = font(pt, bold) {
        s.set_font(&f);
    }
    s.set_background_color(parent.get_background_color());
    s.set_foreground_color(theme::wx(if bold { theme::palette().ink } else { muted() }));
    at(&s, rect.0, rect.1, rect.2, rect.3);
    s
}

pub(super) fn panel(parent: &impl WxWidget, rect: (i32, i32, i32, i32), bg: Rgb) -> Panel {
    let p = Panel::builder(parent).build();
    p.set_background_color(theme::wx(bg));
    at(&p, rect.0, rect.1, rect.2, rect.3);
    p
}

// All glyphs use a 24-unit view box and the current foreground colour.
pub(super) const EYE: &str = "M2 12Q12 -3 22 12Q12 27 2 12Z M15 12a3 3 0 1 1 -6 0a3 3 0 1 1 6 0";
pub(super) const HIDE: &str = "M3 3L21 21M9 5Q16 3 22 12L19 16M6 6L2 12Q8 22 17 18M9 9Q8 16 15 15";
pub(super) const RESET: &str = "M4 4v6h6M4 10a8 8 0 1 1 1 8";
pub(super) const ADD: &str = "M4 12h16M12 4v16";
const SEARCH: &str = "M17 10a7 7 0 1 1 -14 0a7 7 0 1 1 14 0M15 15l6 6";
pub(super) const FOLDER: &str =
    "M3 19V5q0 -1 1 -1h6l3 3h7q1 0 1 1v11q0 1 -1 1H4q-1 0 -1 -1ZM3 10h18";

fn glyph(path: &str, ink: Rgb, n: u32) -> Option<tiny_skia::Pixmap> {
    let [r, g, b] = ink;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path d="{path}" stroke="rgb({r},{g},{b})" fill="none" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).ok()?;
    let mut pix = tiny_skia::Pixmap::new(n, n)?;
    let s = n as f32 / 24.;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(s, s),
        &mut pix.as_mut(),
    );
    Some(pix)
}

pub(super) fn draw_glyph(
    panel: Panel,
    dc: &impl DeviceContext,
    path: &str,
    ink: Rgb,
    x: i32,
    y: i32,
    n: i32,
) {
    let scale = crate::display_scale::window_scale(&panel);
    if let Some(pix) = glyph(path, ink, (n as f32 * scale).round() as u32) {
        if let Some(bitmap) = Bitmap::from_rgba(
            &picture_shapes::straight_rgba(&pix),
            pix.width(),
            pix.height(),
        ) {
            crate::crisp::draw(dc, &bitmap, scale, x, y);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Primary,
    Tab,
    Selected,
    Outline,
    Plain,
    Hint,
    Done,
}

pub(super) fn action(
    parent: &impl WxWidget,
    key: &str,
    kind: Kind,
    icon: &str,
    rect: (i32, i32, i32, i32),
) -> Button {
    let mut builder = Button::builder(parent)
        .with_style(ButtonStyle::BorderNone | ButtonStyle::ExactFit | ButtonStyle::NoText);
    if kind == Kind::Done {
        builder = builder.with_id(wxdragon::id::ID_CANCEL);
    }
    let b = builder.build();
    at(&b, rect.0, rect.1, rect.2, rect.3);

    update(b, key, kind, icon);
    b
}

// Keep native button activation, tab order and accessible names. Supply the
// same resolution-aware state bitmaps used by the Impress ribbon.
pub(super) fn update(b: Button, key: &str, kind: Kind, icon: &str) {
    let title = text(key);
    // Text changes in the search field frequently reselect the same controls.
    // Only rebuild their bitmaps when the label or selected state changes.
    if kind == Kind::Outline && b.get_label() == title {
        return;
    }
    b.set_name(&title);
    b.set_label(&title);
    let c = b.get_parent().unwrap().get_background_color();
    let outside = if kind == Kind::Hint {
        tint()
    } else {
        [c.r, c.g, c.b]
    };
    let p = theme::palette();
    states(b, |w, h, scale, hot, pressed| {
        let (mut fill, ink) = match kind {
            Kind::Primary => (accent(), theme::contrast_ink(accent())),
            Kind::Selected => (mix(p.surface, accent(), 0.12), link()),
            Kind::Plain => (outside, link()),
            Kind::Tab | Kind::Hint => (outside, muted()),
            Kind::Outline | Kind::Done => (p.surface, p.ink),
        };
        if hot {
            fill = mix(
                fill,
                if kind == Kind::Primary {
                    p.ink
                } else {
                    accent()
                },
                if pressed { 0.19 } else { 0.08 },
            );
        }
        let border = if hot {
            accent()
        } else if matches!(kind, Kind::Done | Kind::Outline) {
            mix(p.edge, p.ink, 0.07)
        } else {
            fill
        };
        let mut pixels = face::render(
            w,
            h,
            scale,
            face::Segment::Single,
            face::Palette {
                outside,
                top: fill,
                bottom: fill,
                border,
                text: ink,
            },
        );
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let mut bitmap = Bitmap::from_rgba(&pixels, w, h)?;
        {
            let mut dc = MemoryDC::new();
            dc.select_object(&mut bitmap);
            dc.set_background_mode(BackgroundMode::Transparent);
            let bold = matches!(kind, Kind::Primary | Kind::Selected | Kind::Tab);
            let pt = if matches!(kind, Kind::Plain | Kind::Tab | Kind::Selected | Kind::Hint) {
                9.5
            } else {
                10.0
            };
            if let Some(f) = font((pt * scale).round() as i32, bold) {
                dc.set_font(&f);
            }
            dc.set_text_foreground(theme::wx(ink));
            let (tw, th) = dc.get_text_extent(&title);
            let gap = if icon.is_empty() {
                0
            } else {
                (25. * scale) as i32
            };
            let x = (w as i32 - tw - gap) / 2;
            if !icon.is_empty() {
                let n = (18. * scale).round() as u32;
                let image = glyph(icon, ink, n)?;
                let bmp = Bitmap::from_rgba(&picture_shapes::straight_rgba(&image), n, n)?;
                dc.draw_bitmap(&bmp, x, (h as i32 - n as i32) / 2, true);
            }
            dc.draw_text(&title, x + gap, (h as i32 - th) / 2);
        }
        Some(bitmap)
    });
}

pub(super) fn states(b: Button, paint: impl Fn(u32, u32, f32, bool, bool) -> Option<Bitmap>) {
    let dpi = (b.from_dip_int(96) as f32 * crate::display_scale::window_scale(&b)).round() as i32;
    let scale = dpi as f32 / 96.;
    let sz = b.get_size();
    let px = |n: i32| {
        (n as f32 * crate::display_scale::window_scale(&b))
            .round()
            .max(1.) as u32
    };
    let (w, h) = (px(sz.width), px(sz.height));
    let render = |hot: bool, pressed: bool| {
        let bitmap = paint(w, h, scale, hot, pressed)?;
        let mut rgba = bitmap.get_rgba_data()?;
        for p in rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        Some(skin::face_bundle(&Bitmap::from_rgba(&rgba, w, h)?, dpi))
    };
    if let (Some(normal), Some(hover), Some(pressed)) = (
        render(false, false),
        render(true, false),
        render(true, true),
    ) {
        bitmap_button::set_bundle(&b, &normal, ButtonBitmapPosition::Left);
        b.set_bitmap_bundle_hover(&hover);
        b.set_bitmap_bundle_focus(&hover);
        b.set_bitmap_bundle_pressed(&pressed);
    }
}

pub(super) fn header(
    window: Dialog,
    width: i32,
    height: i32,
    title_key: &'static str,
    logo: bool,
) -> Panel {
    let p = theme::palette();
    // SAFETY: this is a live wxDialog on the UI thread. Its size is set
    // before the header is installed, and it owns the resize handler.
    unsafe { wxd_Dialog_RoundCorners(window.handle_ptr().cast(), CORNER_DIP) };
    let bar = panel(&window, (1, 1, width - 2, height - 2), p.surface);
    bar.set_background_style(BackgroundStyle::Paint);
    bar.on_paint(move |_| {
        let dc = AutoBufferedPaintDC::new(&bar);
        paint_band(bar, &dc, true);
        if let Some(f) = font(if logo { 14 } else { 16 }, true) {
            dc.set_font(&f);
        }
        dc.set_text_foreground(theme::wx(p.ink));
        let title = text(title_key);
        if logo {
            let scale = crate::display_scale::window_scale(&bar);
            let side = bar.from_dip_int(26);
            if let Some(bitmap) = art::bitmap_from_png(
                include_bytes!("../../assets/ribbon/logo.png"),
                (side as f32 * scale).round() as u32,
            ) {
                crate::crisp::draw(
                    &dc,
                    &bitmap,
                    scale,
                    bar.from_dip_int(26),
                    (bar.get_client_size().height - side) / 2,
                );
            }
        }
        let h = dc.get_text_extent(&title).1;
        dc.draw_text(
            &title,
            bar.from_dip_int(if logo { 66 } else { 26 }),
            (bar.get_client_size().height - h) / 2,
        );
    });
    #[cfg(target_os = "linux")]
    bar.on_mouse_left_down(move |_| crate::gtk_native::begin_move(&window));
    #[cfg(not(target_os = "linux"))]
    {
        let start = Rc::new(Cell::new((0, 0)));
        let pos = start.clone();
        bar.on_mouse_left_down(move |_| {
            let m = wxdragon::utils::get_mouse_position();
            let at = window.get_position();
            pos.set((m.x - at.x, m.y - at.y));
            if !bar.has_capture() {
                bar.capture_mouse();
            }
        });
        bar.on_mouse_motion(move |_| {
            if bar.has_capture() {
                let m = wxdragon::utils::get_mouse_position();
                let (x, y) = start.get();
                window.move_window(m.x - x, m.y - y);
            }
        });
        bar.on_mouse_left_up(move |_| {
            if bar.has_capture() {
                bar.release_mouse();
            }
        });
    }
    bar
}

pub(super) fn field(
    parent: &impl WxWidget,
    key: &str,
    x: i32,
    y: i32,
    width: i32,
    search: bool,
) -> TextCtrl {
    let p = theme::palette();
    let field = panel(parent, (x, y, width, 38), p.surface);
    field.set_background_style(BackgroundStyle::Paint);
    let input = TextCtrl::builder(&field)
        .with_style(TextCtrlStyle::from_bits_retain(
            PanelStyle::BorderNone.bits(),
        ))
        .build();
    input.set_name(&text(key));
    p.surface(&input);
    crate::gtk_native::style_font_input(&input);
    let pad = if search { 36 } else { 11 };
    at(&input, pad, 5, width - pad - 12, 28);
    field.on_paint(move |_| {
        let dc = AutoBufferedPaintDC::new(&field);
        let size = field.get_client_size();
        let d = |x| field.from_dip_int(x);
        dc.set_background(theme::wx(p.surface));
        dc.clear();
        dc.set_brush(theme::wx(p.surface), BrushStyle::Solid);
        dc.set_pen(
            theme::wx(if input.has_focus() {
                mix(p.edge, accent(), 0.33)
            } else {
                mix(p.edge, p.ink, 0.08)
            }),
            d(1),
            PenStyle::Solid,
        );
        dc.draw_rounded_rectangle(0, 0, size.width - 1, size.height - 1, d(7) as f64);
        if search {
            draw_glyph(field, &dc, SEARCH, muted(), d(10), d(10), d(18));
        }
    });
    field.on_mouse_left_down(move |_| input.set_focus());
    input.on_set_focus(move |e| {
        field.refresh(false, None);
        e.skip(true);
    });
    input.on_kill_focus(move |e| {
        field.refresh(false, None);
        e.skip(true);
    });
    input
}
