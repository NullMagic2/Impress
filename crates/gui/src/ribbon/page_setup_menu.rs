//! Layout > Margins, Orientation and Size, as in Word's Page Setup group.
//! Each opens a painted dropdown: margin presets with a picture of the page
//! and the four values, Portrait and Landscape, and common paper sizes with
//! their dimensions. The current choice is marked. "Custom Margins…" and
//! "More Paper Sizes…" open the Page Setup dialog. Every choice changes the
//! section at the caret as one undoable edit.
use super::*;
use crate::i18n::text;
use tiny_skia::Pixmap;
use wxdragon::{
    dc::AutoBufferedPaintDC,
    dialogs::DialogBuilder,
    event::window_events::WindowEvents,
    font::{Font, FontFamily, FontStyle, FontWeight},
    geometry::{Point, Size},
    id::ID_CANCEL,
    sizers::{BoxSizer, FlexGridSizer, Orientation, SizerFlag},
    widgets::{panel::Panel, Choice, SpinCtrlDouble, StaticText},
    window::BackgroundStyle,
    DeviceContext,
};

/// One of the margin presets, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MarginPreset {
    pub name: &'static str,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// Word's margin presets. Mirrored needs inside/outside margins, which the
/// document model does not have yet.
pub(super) const MARGIN_PRESETS: [MarginPreset; 5] = [
    MarginPreset { name: "Normal", top: 25.4, bottom: 25.4, left: 25.4, right: 25.4 },
    MarginPreset { name: "Narrow", top: 12.7, bottom: 12.7, left: 12.7, right: 12.7 },
    MarginPreset { name: "Moderate", top: 25.4, bottom: 25.4, left: 19.05, right: 19.05 },
    MarginPreset { name: "Wide", top: 25.4, bottom: 25.4, left: 50.8, right: 50.8 },
    MarginPreset { name: "Office 2003 Default", top: 25.4, bottom: 25.4, left: 31.75, right: 31.75 },
];

/// A paper size in portrait, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PaperSize {
    pub name: &'static str,
    pub width: f32,
    pub height: f32,
}

pub(super) const PAPER_SIZES: [PaperSize; 9] = [
    PaperSize { name: "A3", width: 297.0, height: 420.0 },
    PaperSize { name: "A4", width: 210.0, height: 297.0 },
    PaperSize { name: "A5", width: 148.0, height: 210.0 },
    PaperSize { name: "A6", width: 105.0, height: 148.0 },
    PaperSize { name: "B5 (JIS)", width: 182.0, height: 257.0 },
    PaperSize { name: "Letter", width: 215.9, height: 279.4 },
    PaperSize { name: "Legal", width: 215.9, height: 355.6 },
    PaperSize { name: "Executive", width: 184.15, height: 266.7 },
    PaperSize { name: "Tabloid", width: 279.4, height: 431.8 },
];

/// How close two lengths must be to count as the same, in millimetres.
const SAME_MM: f32 = 0.1;

pub(super) fn is_landscape(p: &SectionProperties) -> bool { p.page_width_mm > p.page_height_mm }

pub(super) fn with_margins(p: &SectionProperties, preset: &MarginPreset) -> SectionProperties {
    SectionProperties { margin_top_mm: preset.top, margin_bottom_mm: preset.bottom,
        margin_left_mm: preset.left, margin_right_mm: preset.right, ..p.clone() }
}

/// The page turned to `landscape`; margins stay on the same edges, as in Word.
pub(super) fn with_orientation(p: &SectionProperties, landscape: bool) -> SectionProperties {
    let short = p.page_width_mm.min(p.page_height_mm);
    let long = p.page_width_mm.max(p.page_height_mm);
    let (page_width_mm, page_height_mm) = if landscape { (long, short) } else { (short, long) };
    SectionProperties { page_width_mm, page_height_mm, ..p.clone() }
}

/// `paper` in the section's current orientation.
pub(super) fn with_paper(p: &SectionProperties, paper: &PaperSize) -> SectionProperties {
    let portrait = SectionProperties { page_width_mm: paper.width, page_height_mm: paper.height, ..p.clone() };
    with_orientation(&portrait, is_landscape(p))
}

pub(super) fn current_margins(p: &SectionProperties) -> Option<usize> {
    let same = |a: f32, b: f32| (a - b).abs() < SAME_MM;
    MARGIN_PRESETS.iter().position(|m| same(m.top, p.margin_top_mm) && same(m.bottom, p.margin_bottom_mm)
        && same(m.left, p.margin_left_mm) && same(m.right, p.margin_right_mm))
}

pub(super) fn current_paper(p: &SectionProperties) -> Option<usize> {
    let (short, long) = (p.page_width_mm.min(p.page_height_mm), p.page_width_mm.max(p.page_height_mm));
    PAPER_SIZES.iter().position(|s| (s.width - short).abs() < SAME_MM && (s.height - long).abs() < SAME_MM)
}

/// A length in centimetres with at most two decimals and the interface
/// language's decimal separator: "2.54 cm", "1,9 cm".
pub(super) fn format_cm(mm: f32) -> String {
    // Rounded half up from the stored value, so 19.05 mm shows as 1.91 cm.
    let mut value = format!("{:.2}", ((f64::from(mm) * 10.0) + 1e-3).round() / 100.0);
    while value.contains('.') && (value.ends_with('0') || value.ends_with('.')) { value.pop(); }
    if crate::i18n::language() != crate::i18n::Language::English { value = value.replace('.', ","); }
    format!("{value} cm")
}

fn dimensions(width_mm: f32, height_mm: f32) -> String { format!("{} × {}", format_cm(width_mm), format_cm(height_mm)) }

// ---------------------------------------------------------------------------
// The dropdowns.

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Menu { Margins, Orientation, Size }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item { Margins(usize), Orientation(bool), Paper(usize), More }

// Sizes in device-independent pixels.
const PAD: i32 = 4;
const PICTURE_BOX: i32 = 44;
const SEPARATOR: i32 = 9;
const MORE_ROW: i32 = 30;
const HOVER: (u8, u8, u8) = (226, 236, 253);
const CURRENT_FILL: (u8, u8, u8) = (240, 245, 253);
const CURRENT_EDGE: (u8, u8, u8) = (43, 111, 232);
const INK: (u8, u8, u8) = (36, 48, 66);
const DETAIL_INK: (u8, u8, u8) = (92, 104, 122);
const RULE: (u8, u8, u8) = (223, 228, 236);
const PAPER: (u8, u8, u8) = (255, 255, 255);
const PAGE_EDGE: (u8, u8, u8) = (150, 160, 176);
const TEXT_LINE: (u8, u8, u8) = (172, 182, 196);
const MARGIN_TINT: (u8, u8, u8) = (200, 218, 246);

impl Menu {
    fn title(self) -> &'static str {
        match self { Menu::Margins => "Margins", Menu::Orientation => "Orientation", Menu::Size => "Size" }
    }
    fn width(self) -> i32 { match self { Menu::Margins => 300, Menu::Orientation => 220, Menu::Size => 236 } }
    fn row(self) -> i32 { match self { Menu::Margins => 58, Menu::Orientation => 52, Menu::Size => 50 } }
    fn items(self) -> Vec<Item> {
        match self {
            Menu::Margins => (0..MARGIN_PRESETS.len()).map(Item::Margins).chain([Item::More]).collect(),
            Menu::Orientation => vec![Item::Orientation(false), Item::Orientation(true)],
            Menu::Size => (0..PAPER_SIZES.len()).map(Item::Paper).chain([Item::More]).collect(),
        }
    }
    fn more_label(self) -> &'static str {
        if self == Menu::Size { "More Paper Sizes…" } else { "Custom Margins…" }
    }
    fn height(self) -> i32 {
        self.items().iter().fold(2 * PAD, |sum, item| sum + if *item == Item::More { SEPARATOR + MORE_ROW } else { self.row() })
    }
    fn current(self, p: &SectionProperties) -> Option<Item> {
        match self {
            Menu::Margins => current_margins(p).map(Item::Margins),
            Menu::Orientation => Some(Item::Orientation(is_landscape(p))),
            Menu::Size => current_paper(p).map(Item::Paper),
        }
    }
}

/// Top edge and height of each row, in physical pixels.
fn rows(menu: Menu, surface: Panel) -> Vec<(Item, i32, i32)> {
    let d = |v: i32| surface.from_dip_int(v);
    let mut top = d(PAD);
    menu.items().into_iter().map(|item| {
        if item == Item::More { top += d(SEPARATOR); }
        let height = d(if item == Item::More { MORE_ROW } else { menu.row() });
        let row = (item, top, height);
        top += height;
        row
    }).collect()
}

fn item_at(menu: Menu, surface: Panel, point: Point) -> Option<Item> {
    rows(menu, surface).into_iter().find(|&(_, top, height)| point.y >= top && point.y < top + height).map(|(item, ..)| item)
}

fn fill(pixmap: &mut Pixmap, x: f32, y: f32, width: f32, height: f32, (r, g, b): (u8, u8, u8)) {
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    if let Some(area) = tiny_skia::Rect::from_xywh(x, y, width.max(0.5), height.max(0.5)) {
        pixmap.fill_path(&tiny_skia::PathBuilder::from_rect(area), &paint, tiny_skia::FillRule::Winding, crate::crisp::transform(), None);
    }
}

fn outline(pixmap: &mut Pixmap, x: f32, y: f32, width: f32, height: f32, color: (u8, u8, u8), line: f32) {
    fill(pixmap, x, y, width, line, color);
    fill(pixmap, x, y + height - line, width, line, color);
    fill(pixmap, x, y, line, height, color);
    fill(pixmap, x + width - line, y, line, height, color);
}

/// A page of `width` × `height` pixels centred in the picture box at
/// (`x`, `y`), with its text area inset by the given margins (pixels).
/// `tint` shades the margins, as the Margins menu shows them.
#[allow(clippy::too_many_arguments)]
fn page(pixmap: &mut Pixmap, scale: f32, (x, y, size): (f32, f32, f32), (width, height): (f32, f32),
        (top, bottom, left, right): (f32, f32, f32, f32), tint: bool) {
    let (width, height) = (width.round().max(4.0), height.round().max(4.0));
    let (px, py) = ((x + (size - width) / 2.0).round(), (y + (size - height) / 2.0).round());
    let line = scale.round().max(1.0);
    fill(pixmap, px, py, width, height, if tint { MARGIN_TINT } else { PAPER });
    outline(pixmap, px, py, width, height, PAGE_EDGE, line);
    let (tx, ty) = ((px + left).round(), (py + top).round());
    let (tw, th) = ((width - left - right).round().max(2.0), (height - top - bottom).round().max(2.0));
    if tint {
        fill(pixmap, tx, ty, tw, th, PAPER);
        outline(pixmap, tx, ty, tw, th, CURRENT_EDGE, line);
    }
    let inset = if tint { 2.0 * line } else { 0.0 };
    let (bar, step) = ((1.5 * scale).round().max(1.0), (3.5 * scale).round().max(2.0));
    let mut row_top = ty + inset;
    let mut index = 0;
    while row_top + bar <= ty + th - inset {
        // Every fourth line is short, as at the end of a paragraph.
        let share = if index % 4 == 3 { 0.6 } else { 1.0 };
        fill(pixmap, tx + inset, row_top, ((tw - 2.0 * inset) * share).max(1.0), bar, TEXT_LINE);
        row_top += step;
        index += 1;
    }
}

fn picture(pixmap: &mut Pixmap, surface: Panel, item: Item, section: &SectionProperties, (x, y): (f32, f32)) {
    let size = surface.from_dip_int(PICTURE_BOX) as f32;
    let scale = surface.from_dip_int(100) as f32 / 100.0;
    let (page_width, page_height) = (section.page_width_mm, section.page_height_mm);
    // The tallest page fits the box with a little room.
    let fit = |w: f32, h: f32, longest: f32| { let s = size * 0.9 / longest; (w * s, h * s) };
    match item {
        Item::Margins(index) => {
            let m = &MARGIN_PRESETS[index];
            let longest = page_width.max(page_height);
            let s = size * 0.9 / longest;
            page(pixmap, scale, (x, y, size), (page_width * s, page_height * s), (m.top * s, m.bottom * s, m.left * s, m.right * s), true);
        }
        Item::Orientation(landscape) => {
            let turned = with_orientation(section, landscape);
            let longest = turned.page_width_mm.max(turned.page_height_mm);
            let (w, h) = fit(turned.page_width_mm, turned.page_height_mm, longest);
            let s = w / turned.page_width_mm;
            page(pixmap, scale, (x, y, size), (w, h), (turned.margin_top_mm * s, turned.margin_bottom_mm * s, turned.margin_left_mm * s, turned.margin_right_mm * s), false);
        }
        Item::Paper(index) => {
            // Drawn to one scale, so the sizes compare at a glance.
            let paper = with_paper(section, &PAPER_SIZES[index]);
            let longest = PAPER_SIZES.iter().map(|p| p.height).fold(0.0, f32::max);
            let (w, h) = fit(paper.page_width_mm, paper.page_height_mm, longest);
            let s = w / paper.page_width_mm;
            let margin = 14.0 * s;
            page(pixmap, scale, (x, y, size), (w, h), (margin, margin, margin, margin), false);
        }
        Item::More => {}
    }
}

fn font(points: i32, bold: bool) -> Option<Font> {
    Font::new_with_details(points, FontFamily::Default as i32, FontStyle::Normal as i32,
        if bold { FontWeight::Bold } else { FontWeight::Normal } as i32, false, "")
}

fn title(item: Item) -> String {
    match item {
        Item::Margins(index) => text(MARGIN_PRESETS[index].name),
        Item::Orientation(landscape) => text(if landscape { "Landscape" } else { "Portrait" }),
        Item::Paper(index) => text(PAPER_SIZES[index].name),
        Item::More => String::new(),
    }
}

/// The detail lines under an item's title; margins come in two columns.
fn details(item: Item, section: &SectionProperties) -> Vec<(String, String)> {
    match item {
        Item::Margins(index) => {
            let m = &MARGIN_PRESETS[index];
            let pair = |a: &str, x: f32, b: &str, y: f32| (format!("{} {}", text(a), format_cm(x)), format!("{} {}", text(b), format_cm(y)));
            vec![pair("Top:", m.top, "Bottom:", m.bottom), pair("Left:", m.left, "Right:", m.right)]
        }
        Item::Orientation(landscape) => {
            let turned = with_orientation(section, landscape);
            vec![(dimensions(turned.page_width_mm, turned.page_height_mm), String::new())]
        }
        Item::Paper(index) => {
            let paper = with_paper(section, &PAPER_SIZES[index]);
            vec![(dimensions(paper.page_width_mm, paper.page_height_mm), String::new())]
        }
        Item::More => Vec::new(),
    }
}

fn paint(menu: Menu, surface: Panel, hovered: Option<Item>, current: Option<Item>, section: &SectionProperties) {
    let dc = AutoBufferedPaintDC::new(&surface);
    let size = surface.get_client_size();
    let (width, height) = (size.width.max(1), size.height.max(1));
    let d = |v: i32| surface.from_dip_int(v);
    let Some((mut pixmap, canvas)) = crate::crisp::Canvas::new(&surface, width, height) else { return; };
    pixmap.fill(tiny_skia::Color::WHITE);
    let rows = rows(menu, surface);
    let edge = d(1).max(1) as f32;
    for &(item, top, row_height) in &rows {
        let marked = current == Some(item);
        if hovered == Some(item) || marked {
            let (x, w) = (d(PAD) as f32, (width - 2 * d(PAD)) as f32);
            fill(&mut pixmap, x, top as f32, w, row_height as f32, if hovered == Some(item) { HOVER } else { CURRENT_FILL });
            if marked { outline(&mut pixmap, x, top as f32, w, row_height as f32, CURRENT_EDGE, edge); }
        }
        if item != Item::More {
            let box_top = top as f32 + (row_height - d(PICTURE_BOX)) as f32 / 2.0;
            picture(&mut pixmap, surface, item, section, ((d(PAD) * 2) as f32, box_top));
        }
    }
    if let Some(&(_, more_top, _)) = rows.iter().find(|(item, ..)| *item == Item::More) {
        fill(&mut pixmap, (d(PAD) * 2) as f32, (more_top - d(SEPARATOR) / 2 - 1) as f32, (width - 4 * d(PAD)) as f32, 1.0, RULE);
    }
    canvas.present(&dc, &pixmap, 0, 0);
    dc.set_background_mode(wxdragon::dc::BackgroundMode::Transparent);
    let text_x = d(PAD) * 4 + d(PICTURE_BOX);
    let (title_font, detail_font, more_font) = (font(10, true), font(9, false), font(10, false));
    // The second column of margin values starts after the widest first one.
    if let Some(font) = &detail_font { dc.set_font(font); }
    let second_column = text_x + rows.iter().flat_map(|&(item, ..)| details(item, section))
        .map(|(first, _)| dc.get_text_extent(&first).0).max().unwrap_or(0) + d(16);
    for &(item, top, row_height) in &rows {
        if item == Item::More {
            if let Some(font) = &more_font { dc.set_font(font); }
            dc.set_text_foreground(Colour::rgb(INK.0, INK.1, INK.2));
            let label = text(menu.more_label());
            let (_, h) = dc.get_text_extent(&label);
            dc.draw_text(&label, d(PAD) * 4, top + (row_height - h) / 2);
            continue;
        }
        let lines = details(item, section);
        if let Some(font) = &title_font { dc.set_font(font); }
        let name = title(item);
        let (_, title_height) = dc.get_text_extent(&name);
        if let Some(font) = &detail_font { dc.set_font(font); }
        let (_, detail_height) = dc.get_text_extent("0");
        let block = title_height + d(2) + lines.len() as i32 * detail_height;
        let mut y = top + (row_height - block) / 2;
        if let Some(font) = &title_font { dc.set_font(font); }
        dc.set_text_foreground(Colour::rgb(INK.0, INK.1, INK.2));
        dc.draw_text(&name, text_x, y);
        y += title_height + d(2);
        if let Some(font) = &detail_font { dc.set_font(font); }
        dc.set_text_foreground(Colour::rgb(DETAIL_INK.0, DETAIL_INK.1, DETAIL_INK.2));
        for (first, second) in lines {
            dc.draw_text(&first, text_x, y);
            if !second.is_empty() { dc.draw_text(&second, second_column, y); }
            y += detail_height;
        }
    }
}

/// The section changed as `item` says.
fn applied(item: Item, section: &SectionProperties) -> Option<SectionProperties> {
    match item {
        Item::Margins(index) => Some(with_margins(section, &MARGIN_PRESETS[index])),
        Item::Orientation(landscape) => Some(with_orientation(section, landscape)),
        Item::Paper(index) => Some(with_paper(section, &PAPER_SIZES[index])),
        Item::More => None,
    }
}

fn choose(ribbon: &Ribbon, item: Item) {
    if item == Item::More {
        let weak = ribbon.owner.clone();
        dropdown::after_event(move || {
            let Some(ribbon) = weak.upgrade() else { return; };
            if let Err(error) = show_dialog(&ribbon) { ribbon.state.borrow_mut().action_status = Some(error); }
        });
        return;
    }
    let result = {
        ribbon.edit(|editor| {
            let section = editor.section_properties_at_caret().ok_or("No active section")?;
            match applied(item, &section) {
                Some(after) if after != section => editor.set_section_properties(after),
                _ => Ok(()),
            }
        }).map(|_| ribbon.sync_source_page())
    };
    if let Err(error) = result { ribbon.state.borrow_mut().action_status = Some(error); }
}

pub(super) fn show(ribbon: &Ribbon, menu: Menu, anchor: &impl WxWidget) {
    let Some(section) = ribbon.state.borrow().editor.section_properties_at_caret() else { return; };
    let current = menu.current(&section);
    let scaled = ribbon.ui.main_frame.from_dip(Size::new(menu.width(), menu.height()));
    let popup = dropdown::create(&ribbon.ui.main_frame, menu.title(), scaled);
    let surface = Panel::builder(&popup).with_pos(dropdown::origin(&popup)).with_size(scaled).build();
    surface.set_background_style(BackgroundStyle::Paint);
    surface.set_name(&text(menu.title()));
    let hovered = Rc::new(Cell::new(current));
    let section = Rc::new(section);
    { let hovered = Rc::clone(&hovered); let section = Rc::clone(&section);
      surface.on_paint(move |_| paint(menu, surface, hovered.get(), current, &section)); }
    { let hovered = Rc::clone(&hovered); surface.on_mouse_motion(move |event| {
        let WindowEventData::MouseMotion(m) = &event else { return; };
        let next = m.event.get_position().and_then(|p| item_at(menu, surface, p));
        if hovered.replace(next) != next { surface.refresh(false, None); }
    }); }
    { let hovered = Rc::clone(&hovered); surface.on_mouse_leave(move |_| {
        if hovered.replace(current).is_some() || current.is_some() { surface.refresh(false, None); }
    }); }
    { let weak = ribbon.owner.clone(); surface.on_mouse_left_up(move |event| {
        let WindowEventData::MouseButton(m) = &event else { return; };
        let Some(item) = m.event.get_position().and_then(|p| item_at(menu, surface, p)) else { return; };
        dropdown::dismiss(popup);
        if let Some(ribbon) = weak.upgrade() { choose(&ribbon, item); }
    }); }
    { let hovered = Rc::clone(&hovered); let weak = ribbon.owner.clone();
      dropdown::bind_keys(popup, ribbon.ui.paper_canvas, move |key| {
        use wxdragon::keycode::*;
        let all = menu.items();
        let index = hovered.get().and_then(|item| all.iter().position(|i| *i == item));
        let next = match key {
            WXK_RETURN | WXK_NUMPAD_ENTER | WXK_SPACE => {
                let Some(item) = hovered.get() else { return true; };
                dropdown::dismiss(popup);
                if let Some(ribbon) = weak.upgrade() { choose(&ribbon, item); }
                return true;
            }
            WXK_UP => index.map_or(all.len() - 1, |i| i.saturating_sub(1)),
            WXK_DOWN => index.map_or(0, |i| (i + 1).min(all.len() - 1)),
            WXK_HOME => 0,
            WXK_END => all.len() - 1,
            _ => return false,
        };
        hovered.set(Some(all[next])); surface.refresh(false, None);
        true
    }); }
    dropdown::show(popup, anchor, &surface);
}

// ---------------------------------------------------------------------------
// The Page Setup dialog.

/// Largest page side the dialog accepts, in millimetres (Word's 55.87 cm).
const MAX_PAGE_MM: f64 = 558.7;

fn show_dialog(ribbon: &Ribbon) -> Result<(), String> {
    let Some(section) = ribbon.state.borrow().editor.section_properties_at_caret() else { return Ok(()); };
    let window = DialogBuilder::new(&ribbon.ui.main_frame, &text("Page Setup")).build();
    let dip = |v| window.from_dip_int(v);
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let spin = |value_mm: f32, max_mm: f64, name: &str| {
        let control = SpinCtrlDouble::builder(&window)
            .with_range(0.0, max_mm / 10.0)
            .with_initial_value((f64::from(value_mm) / 10.0 * 100.0).round() / 100.0)
            .with_increment(0.1)
            .with_size(Size::new(dip(120), -1))
            .build();
        control.set_digits(2);
        control.set_name(&text(name));
        control
    };
    let heading = |caption: &str| {
        let label = StaticText::builder(&window).with_label(&text(caption)).build();
        dialog_actions::heading(&label);
        label
    };
    let grid = || FlexGridSizer::builder(0, 4).with_gap(Size::new(dip(10), dip(8))).build();
    let add = |grid: &FlexGridSizer, caption: &str, control: &SpinCtrlDouble| {
        let label = StaticText::builder(&window).with_label(&text(caption)).build();
        grid.add(&label, 0, SizerFlag::AlignCenterVertical, 0);
        grid.add(control, 0, SizerFlag::AlignCenterVertical, 0);
    };

    // Margins.
    let top = spin(section.margin_top_mm, MAX_PAGE_MM, "Top:");
    let bottom = spin(section.margin_bottom_mm, MAX_PAGE_MM, "Bottom:");
    let left = spin(section.margin_left_mm, MAX_PAGE_MM, "Left:");
    let right = spin(section.margin_right_mm, MAX_PAGE_MM, "Right:");
    root.add(&heading("Margins"), 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, dip(20));
    let margins = grid();
    add(&margins, "Top:", &top); add(&margins, "Bottom:", &bottom);
    add(&margins, "Left:", &left); add(&margins, "Right:", &right);
    root.add_sizer(&margins, 0, SizerFlag::All, dip(16));

    // Paper.
    root.add(&heading("Paper"), 0, SizerFlag::Left | SizerFlag::Right, dip(20));
    let mut names: Vec<String> = PAPER_SIZES.iter().map(|p| text(p.name)).collect();
    names.push(text("Custom"));
    let paper = Choice::builder(&window).with_choices(names).build();
    paper.set_name(&text("Paper size:"));
    let orientation = Choice::builder(&window).with_choices(["Portrait", "Landscape"].map(text).to_vec()).build();
    orientation.set_name(&text("Orientation"));
    let width = spin(section.page_width_mm, MAX_PAGE_MM, "Width:");
    let height = spin(section.page_height_mm, MAX_PAGE_MM, "Height:");
    let paper_grid = FlexGridSizer::builder(0, 2).with_gap(Size::new(dip(10), dip(8))).build();
    for (caption, control) in [("Paper size:", &paper), ("Orientation:", &orientation)] {
        let label = StaticText::builder(&window).with_label(&text(caption)).build();
        paper_grid.add(&label, 0, SizerFlag::AlignCenterVertical, 0);
        paper_grid.add(control, 0, SizerFlag::AlignCenterVertical | SizerFlag::Expand, 0);
    }
    root.add_sizer(&paper_grid, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, dip(16));
    let size_grid = grid();
    add(&size_grid, "Width:", &width); add(&size_grid, "Height:", &height);
    root.add_sizer(&size_grid, 0, SizerFlag::All, dip(16));

    // The paper and orientation lists follow the width and height, and the
    // other way round.
    let base = section.clone();
    let read = Rc::new(move || SectionProperties {
        page_width_mm: (width.get_value() * 10.0) as f32, page_height_mm: (height.get_value() * 10.0) as f32,
        margin_top_mm: (top.get_value() * 10.0) as f32, margin_bottom_mm: (bottom.get_value() * 10.0) as f32,
        margin_left_mm: (left.get_value() * 10.0) as f32, margin_right_mm: (right.get_value() * 10.0) as f32,
        ..base.clone()
    });
    // GTK commits a spin field when the dialog is torn down, which would
    // reach these handlers after their widgets are gone.
    let open = Rc::new(Cell::new(true));
    let sync_lists = { let (read, open) = (Rc::clone(&read), Rc::clone(&open)); Rc::new(move || {
        if !open.get() { return; }
        let page = read();
        paper.set_selection(current_paper(&page).unwrap_or(PAPER_SIZES.len()) as u32);
        orientation.set_selection(u32::from(is_landscape(&page)));
    }) };
    sync_lists();
    let set_page = move |page: SectionProperties| {
        width.set_value((f64::from(page.page_width_mm) / 10.0 * 100.0).round() / 100.0);
        height.set_value((f64::from(page.page_height_mm) / 10.0 * 100.0).round() / 100.0);
    };
    { let (read, sync_lists, open) = (Rc::clone(&read), Rc::clone(&sync_lists), Rc::clone(&open)); paper.on_selection_changed(move |_| {
        if !open.get() { return; }
        let Some(index) = paper.get_selection().map(|i| i as usize) else { return; };
        if let Some(size) = PAPER_SIZES.get(index) { set_page(with_paper(&read(), size)); }
        sync_lists();
    }); }
    { let (read, sync_lists, open) = (Rc::clone(&read), Rc::clone(&sync_lists), Rc::clone(&open)); orientation.on_selection_changed(move |_| {
        if !open.get() { return; }
        set_page(with_orientation(&read(), orientation.get_selection() == Some(1)));
        sync_lists();
    }); }
    { let sync_lists = Rc::clone(&sync_lists); width.on_value_changed(move |_| sync_lists()); }
    { let sync_lists = Rc::clone(&sync_lists); height.on_value_changed(move |_| sync_lists()); }

    dialog_actions::divider(&window, &root, dip(20));
    let footer = BoxSizer::builder(Orientation::Horizontal).build();
    let ok = Button::builder(&window).with_id(ID_OK).with_label(&text("OK")).build();
    let cancel = Button::builder(&window).with_id(ID_CANCEL).with_label(&text("Cancel")).build();
    dialog_actions::pair(&footer, ok, cancel);
    root.add_sizer(&footer, 0, SizerFlag::All | SizerFlag::Expand, dip(16));
    window.set_sizer_and_fit(root, true);
    window.set_escape_id(ID_CANCEL);
    ok.set_default();
    ok.on_click(move |_| window.end_modal(ID_OK));
    cancel.on_click(move |_| window.end_modal(ID_CANCEL));
    crate::placement::centre(&window);
    let accepted = window.show_modal() == ID_OK;
    let after = read();
    open.set(false);
    window.destroy();
    let result = if accepted && after != section {
        ribbon.edit(move |editor| editor.set_section_properties(after)).map(|_| ribbon.sync_source_page())
    } else { Ok(()) };
    ribbon.focus_document();
    result
}

#[cfg(test)] #[path = "../../tests/unit/ribbon/page_setup_menu.rs"] mod tests;
