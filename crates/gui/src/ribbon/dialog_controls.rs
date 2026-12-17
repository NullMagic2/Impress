//! Shared sizing and palette for native ribbon windows.
use super::*;
use crate::i18n::text;
use wxdragon::{
    font::{Font, FontFamily, FontStyle, FontWeight},
    widgets::StaticText,
};

pub(super) fn at(w: &impl WxWidget, x: i32, y: i32, width: i32, height: i32) {
    let d = |n| w.from_dip_int(n);
    w.set_size_with_pos(d(x), d(y), d(width), d(height));
}
pub(super) fn caption(
    parent: &impl WxWidget,
    key: &str,
    x: i32,
    y: i32,
    width: i32,
    heading: bool,
) -> StaticText {
    let label = StaticText::builder(parent).with_label(&text(key)).build();
    theme::palette().label(&label);
    if heading {
        if let Some(font) = Font::new_with_details(
            12,
            FontFamily::Default as i32,
            FontStyle::Normal as i32,
            FontWeight::Bold as i32,
            false,
            "",
        ) {
            label.set_font(&font);
        }
    }
    at(&label, x, y, width, if heading { 29 } else { 22 });
    label
}
pub(super) fn button(parent: &impl WxWidget, key: &str, x: i32, y: i32, w: i32, h: i32) -> Button {
    let b = Button::builder(parent).with_label(&text(key)).build();
    at(&b, x, y, w, h);
    theme::palette().surface(&b);
    b
}
pub(super) fn mark(button: Button, active: bool) {
    let p = theme::palette();
    if active {
        let accent = if p.customized() {
            p.accent
        } else {
            [56, 93, 220]
        };
        button.set_background_color(theme::wx(mix(p.surface, accent, 0.17)));
        button.set_foreground_color(theme::wx(if p.dark() {
            mix(accent, [255; 3], 0.56)
        } else {
            mix(accent, [0; 3], 0.2)
        }));
    } else {
        p.surface(&button)
    }
}
