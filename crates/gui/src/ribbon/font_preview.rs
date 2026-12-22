//! Compact font picker with a bounded, owner-painted font-name list.
use super::*;
use wxdragon::{
    BrushStyle, DeviceContext, PenStyle,
    dc::AutoBufferedPaintDC,
    event::{scroll_events::ScrollEvents, window_events::WindowEvents},
    font::{Font, FontFamily, FontStyle, FontWeight},
    geometry::{Point, Size},
    widgets::textctrl::TextCtrl,
    widgets::{
        combobox::ComboBox,
        panel::Panel,
        scrollbar::{ScrollBar, ScrollBarStyle},
    },
    window::BackgroundStyle,
};

// The picker label stays local to the UI. Documents and native font APIs
// always receive the actual OpenType family name.
// Some OpenType files also expose a legacy family record.
const PICKER_NAMES: [(&str, &str, &str); 3] = [
    ("TeX Gyre Heros", "TeXGyreHeros", "Arial (Gyre)"),
    ("TeX Gyre Termes", "TeXGyreTermes", "Times New Roman (Gyre)"),
    ("GFS Neohellenic", "GFS Neohellenic Rg", "GFS Neohellenic"),
];

pub(super) fn label(family: &str) -> &str {
    PICKER_NAMES
        .iter()
        .find(|(name, legacy, _)| {
            family.eq_ignore_ascii_case(name) || family.eq_ignore_ascii_case(legacy)
        })
        .map_or(family, |&(_, _, label)| label)
}

pub(super) fn family_name(label: &str) -> &str {
    PICKER_NAMES
        .iter()
        .find(|(_, _, shown)| label.eq_ignore_ascii_case(shown))
        .map_or(label, |&(name, _, _)| name)
}

pub(super) fn picker_labels(mut families: Vec<String>) -> Vec<String> {
    // Existing documents can still request their original installed font.
    families.retain(|name| !name.eq_ignore_ascii_case("Times New Roman"));
    for name in &mut families {
        let display = label(name);
        if display != name {
            *name = display.to_owned();
        }
    }
    families.sort_by_cached_key(|name| name.to_lowercase());
    families.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    families
}

const FIELD_WIDTH: i32 = 194;
const POPUP_WIDTH: i32 = 270;
const ROW_HEIGHT: i32 = 28;
const MAX_ROWS: usize = 11;
fn rounded_surface(panel: Panel, background: Colour, radius: i32) {
    panel.set_background_style(BackgroundStyle::Paint);
    panel.on_paint(move |_| {
        let dc = AutoBufferedPaintDC::new(&panel);
        let size = panel.get_client_size();
        dc.set_background(background);
        dc.clear();
        dc.set_brush(
            super::theme::wx(super::theme::palette().surface),
            BrushStyle::Solid,
        );
        dc.set_pen(
            super::theme::wx(super::theme::palette().edge),
            panel.from_dip_int(1).max(1),
            PenStyle::Solid,
        );
        dc.draw_rounded_rectangle(
            0,
            0,
            size.width - 1,
            size.height - 1,
            panel.from_dip_int(radius) as f64,
        );
    });
}

thread_local! {
    /// The field's name before it was edited.
    static RESTING: RefCell<String> = const { RefCell::new(String::new()) };
}

// Keep one native editor for the entire interaction. In particular, never
// move focus or create another text entry from a text-change notification.
pub(super) struct FontList {
    popup: Panel,
    picker: Rc<RefCell<Picker>>,
    surface: Panel,
    manage: Button,
    bar: ScrollBar,
    visible: usize,
}
impl FontList {
    fn refresh(&self) {
        update_bar(self.bar, &self.picker.borrow(), self.visible);
        self.surface.refresh(false, None);
    }
}

fn finish(ribbon: &Ribbon, choice: Option<String>, return_focus: bool) {
    // The field shows the chosen name before the list closes: closing paints
    // what the list covered, the field included, in one go. Applying the
    // font comes after; the field showed the old name while it ran.
    let input = ribbon.ui.font_family_input;
    let list = ribbon.font_list.borrow_mut().take();
    let field = ribbon.ui.font_family_combo.get_handle();
    let areas = match &list { Some(list) => vec![field, list.popup.get_handle()], None => vec![field] };
    crate::placement::paint_at_once(&ribbon.ui.font_family_combo, &areas, || {
        input.hide();
        // Left without a choice, the field shows its name again at once, not
        // what was typed until the next update.
        match &choice {
            Some(name) => input.change_value(name),
            None => {
                let resting = RESTING.with(|name| name.take());
                if !resting.is_empty() { input.change_value(&resting); }
            }
        }
        ribbon.ui.font_family_combo.refresh(false, None);
        if let Some(list) = list { dropdown::dismiss(list.popup); }
    });
    {
        let mut state = ribbon.state.borrow_mut();
        // The caret shows again on the next present, which repaints just it.
        state.font_edit_started = None;
        state.needs_present = true;
    }
    if let Some(name) = choice {
        ribbon.commit_field_value(family_name(&name).to_owned(), Field::Family);
    }
    ribbon.last_key.borrow_mut().take();
    if return_focus {
        ribbon.focus_document();
    }
}

pub(super) fn poll(ribbon: &Ribbon) {
    let input = ribbon.ui.font_family_input;
    if !input.is_shown() {
        return;
    }
    let active = ribbon
        .font_list
        .borrow()
        .as_ref()
        .map_or(input.has_focus(), |list| {
            dropdown::is_open(list.popup)
                && (input.has_focus()
                    || list.bar.has_focus()
                    || list.surface.has_focus()
                    || list.manage.has_focus())
        });
    // Blank areas of the ribbon can receive a press without taking focus.
    let outside = ribbon.font_list.borrow().is_none()
        && ribbon
            .state
            .borrow()
            .font_edit_started
            .and_then(dropdown::press_since)
            .is_some_and(|at| !dropdown::contains(&ribbon.ui.font_family_combo, at));
    if outside || !active || !ribbon.ui.ribbon_home.is_shown() {
        finish(ribbon, None, input.has_focus());
    }
}

pub(super) fn install(ribbon: &Rc<Ribbon>) {
    let panel = ribbon.ui.font_family_combo;
    let input = ribbon.ui.font_family_input;
    panel.set_background_style(BackgroundStyle::Paint);
    #[cfg(windows)]
    clip_children(panel);
    panel.set_tooltip(&crate::i18n::text(&("")));
    input.set_tooltip(&crate::i18n::text(&("")));
    crate::gtk_native::style_font_input(&input);
    // wx can give the first text control focus when a page is shown.
    // Paint the resting value and expose the native caret only on activation.
    input.hide();
    panel.on_paint(move |_| paint_field(panel, input));
    panel.on_size(move |event| {
        layout_input(panel, input);
        panel.refresh(false, None);
        event.skip(true);
    });
    layout_input(panel, input);
    let size_combo = ribbon.ui.font_size_combo;
    size_combo.on_size(move |event| {
        align_allocated_height(panel, size_combo);
        event.skip(true);
    });
    let weak = Rc::downgrade(ribbon);
    // Opening during mouse-down lets the panel's native focus handling steal
    // activation straight back from the new dropdown. Finish the click first.
    panel.on_mouse_left_up(move |event| {
        let Some(r) = weak.upgrade() else {
            return;
        };
        let arrow = mouse_position(&event)
            .is_some_and(|p| p.x >= panel.get_client_size().width - panel.from_dip_int(24));
        if arrow && r.font_list.borrow().is_some() {
            finish(&r, None, true);
            return;
        }
        // The current family stays, selected: typing replaces it, as in
        // Word. Emptied, the name vanished on the click as if it had glitched.
        if !input.is_shown() { RESTING.with(|name| name.replace(input.get_value())); }
        input.show(true);
        {
            let mut state = r.state.borrow_mut();
            state.font_edit_started = Some(Instant::now());
            state.needs_present = true;
        }
        layout_input(panel, input);
        input.set_focus();
        input.set_selection(0, input.get_last_position());
        panel.refresh(false, None);
        if arrow {
            // The name, selected, shows while the list is made.
            crate::placement::paint_now(&panel);
            show_picker(&r, false);
        }
    });
    let weak = Rc::downgrade(ribbon);
    input.on_text_updated(move |_| {
        let Some(r) = weak.upgrade() else {
            return;
        };
        if r.syncing.get() || !input.is_shown() || !input.has_focus() {
            return;
        }
        if r.font_list.borrow().is_none() {
            show_picker(&r, true);
        } else if let Some(list) = r.font_list.borrow().as_ref() {
            list.picker.borrow_mut().filter(&input.get_value());
            list.refresh();
        }
    });
}

// Intercept navigation before wx can send the focus to the next ribbon row.
pub(super) fn handle_key(r: &Ribbon, key: i32) -> bool {
    use wxdragon::keycode::*;
    let input = r.ui.font_family_input;
    if !input.is_shown() || !input.has_focus() {
        return false;
    }
    match key {
        WXK_F4 | WXK_UP | WXK_DOWN | WXK_PAGEUP | WXK_PAGEDOWN => {
            if r.font_list.borrow().is_none() {
                show_picker(r, false);
            }
            if let Some(list) = r.font_list.borrow().as_ref() {
                if list.picker.borrow_mut().navigate(key, list.visible) {
                    list.refresh();
                }
            }
        }
        WXK_ESCAPE | WXK_TAB => finish(r, None, true),
        WXK_RETURN | WXK_NUMPAD_ENTER => {
            let selected = r.font_list.borrow().as_ref().and_then(|list| {
                let state = list.picker.borrow();
                state
                    .name()
                    .cloned()
                    .or_else(|| state.matches.first().map(|&i| state.families[i].clone()))
            });
            finish(r, selected, true);
        }
        _ => return false,
    }
    true
}

fn layout_input(panel: Panel, input: wxdragon::widgets::textctrl::TextCtrl) {
    let size = panel.get_client_size();
    let dip = |v| panel.from_dip_int(v);
    let height = (input.get_text_extent("Ag").height + dip(2)).min((size.height - dip(2)).max(1));
    input.set_size_with_pos(
        dip(7),
        (size.height - height).max(0) / 2,
        (size.width - dip(29)).max(dip(20)),
        height,
    );
}

fn paint_field(panel: Panel, input: TextCtrl) {
    let dc = AutoBufferedPaintDC::new(&panel);
    let size = panel.get_client_size();
    let dip = |v| panel.from_dip_int(v);
    dc.set_background(panel.get_parent().map_or(
        super::theme::wx(super::theme::palette().surface),
        |parent| parent.get_background_color(),
    ));
    dc.clear();
    dc.set_brush(
        super::theme::wx(super::theme::palette().surface),
        BrushStyle::Solid,
    );
    dc.set_pen(
        super::theme::wx(super::theme::palette().edge),
        dip(1).max(1),
        PenStyle::Solid,
    );
    dc.draw_rounded_rectangle(
        0,
        0,
        size.width - 1,
        size.height - 1,
        panel.from_dip_int(6) as f64,
    );
    if !input.is_shown() {
        if let Some(font) = input.get_font() {
            dc.set_font(&font);
        }
        dc.set_text_foreground(super::theme::wx(super::theme::palette().ink));
        dc.set_clipping_region(dip(7), 0, size.width - dip(30), size.height);
        dc.draw_text(
            &input.get_value(),
            dip(7),
            (size.height - dc.get_text_extent("Ag").1) / 2,
        );
        dc.destroy_clipping_region();
    }
    let x = size.width - dip(13);
    let y = size.height / 2;
    dc.set_pen(
        super::theme::wx(super::theme::palette().ink),
        dip(1).max(1),
        PenStyle::Solid,
    );
    dc.draw_line(x - dip(4), y - dip(2), x, y + dip(2));
    dc.draw_line(x, y + dip(2), x + dip(4), y - dip(2));
}

pub(super) fn align_with_size(panel: Panel, size_combo: ComboBox, spacing_combo: ComboBox) {
    // Native editable combo boxes may clamp their height. Match the resulting
    // control, rather than forcing a larger minimum that only the panel obeys.
    // The width is the one generated.rs gave the size box (room for "10.5"
    // beside GTK's dropdown button).
    let width = size_combo.get_min_size().width;
    size_combo.set_min_size(Size::new(width, -1));
    spacing_combo.set_min_size(Size::new(width, -1));
    let height = size_combo
        .get_best_size()
        .height
        .max(spacing_combo.get_best_size().height)
        .max(1);
    spacing_combo.set_min_size(Size::new(width, height));
    size_combo.set_min_size(Size::new(width, height));
    panel.set_min_size(Size::new(panel.from_dip_int(FIELD_WIDTH), height));
    panel.set_size(Size::new(
        panel.get_size().width.max(panel.from_dip_int(FIELD_WIDTH)),
        height,
    ));
}

// GTK may allocate a native combo slightly taller than its reported best size.
// Follow that final allocation so both controls and their button rows line up.
fn align_allocated_height(panel: Panel, size_combo: ComboBox) {
    let height = size_combo.get_size().height.max(1);
    let minimum = Size::new(panel.from_dip_int(FIELD_WIDTH), height);
    if panel.get_min_size() != minimum {
        panel.set_min_size(minimum);
        if let Some(parent) = panel.get_parent() {
            parent.layout();
        }
    }
    if panel.get_size().height != height {
        panel.set_size(Size::new(panel.get_size().width, height));
    }
}

#[derive(Default)]
struct Picker {
    families: Vec<String>,
    matches: Vec<usize>,
    first: usize,
    selected: Option<usize>,
    hovered: Option<usize>,
}
impl Picker {
    fn filter(&mut self, query: &str) {
        self.matches = matching_indices(&self.families, query);
        self.first = 0;
        self.selected = None;
        self.hovered = None;
    }
    fn name(&self) -> Option<&String> {
        self.selected
            .and_then(|index| self.matches.get(index))
            .and_then(|index| self.families.get(*index))
    }
    fn scroll_limit(&self, visible: usize) -> usize {
        self.matches.len().saturating_sub(visible)
    }
    fn navigate(&mut self, key: i32, visible: usize) -> bool {
        use wxdragon::keycode::*;
        if self.matches.is_empty() {
            return matches!(key, WXK_UP | WXK_DOWN | WXK_PAGEUP | WXK_PAGEDOWN);
        }
        let index = self.selected.unwrap_or(self.first);
        let next = if self.selected.is_none()
            && matches!(key, WXK_UP | WXK_DOWN | WXK_PAGEUP | WXK_PAGEDOWN)
        {
            if key == WXK_UP {
                self.matches.len() - 1
            } else {
                self.first.min(self.matches.len() - 1)
            }
        } else {
            match key {
                WXK_UP => index.saturating_sub(1),
                WXK_DOWN => (index + 1).min(self.matches.len() - 1),
                WXK_PAGEUP => index.saturating_sub(visible),
                WXK_PAGEDOWN => (index + visible).min(self.matches.len() - 1),
                _ => return false,
            }
        };
        self.hovered = None;
        self.selected = Some(next);
        if next < self.first {
            self.first = next;
        }
        if next >= self.first + visible {
            self.first = next + 1 - visible;
        }
        true
    }
}
/// Prefix matches come first; every typed word must occur in the family name.
pub(super) fn matching_indices(families: &[String], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let words = query.split_whitespace().collect::<Vec<_>>();
    let mut matches = families
        .iter()
        .enumerate()
        .filter(|(_, name)| {
            let label = name.to_lowercase();
            let canonical = family_name(name);
            let canonical = (canonical != name.as_str()).then(|| canonical.to_lowercase());
            words.iter().all(|word| {
                label.contains(word) || canonical.as_ref().is_some_and(|s| s.contains(word))
            })
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    matches.sort_by_key(|index| !families[*index].to_lowercase().starts_with(&query));
    matches
}
fn update_bar(bar: ScrollBar, picker: &Picker, visible: usize) {
    let count = picker.matches.len();
    bar.set_scrollbar(
        picker.first as i32,
        visible.min(count).max(1) as i32,
        count.max(1) as i32,
        visible as i32,
        true,
    );
    bar.show(count > visible);
}
fn show_picker(ribbon: &Ribbon, search_typed: bool) {
    let families = {
        let state = ribbon.state.borrow();
        let mut families =
            typography::FontCatalog::for_resources(&state.editor.document.resources).family_names();
        for resource in state.editor.document.resources.values() {
            for face in &resource.font_faces {
                if !families
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&face.family))
                {
                    families.push(face.family.clone());
                }
            }
        }
        families
    };
    let families = font_manager::visible(picker_labels(families));
    let field = ribbon.ui.font_family_combo;
    let input = ribbon.ui.font_family_input;
    let typed = input.get_value();
    let visible = families.len().clamp(1, MAX_ROWS);
    let mut state = Picker {
        families,
        ..Default::default()
    };
    state.filter(if search_typed { &typed } else { "" });
    if !search_typed {
        let active = state
            .matches
            .iter()
            .position(|index| state.families[*index].eq_ignore_ascii_case(typed.trim()))
            .unwrap_or(0);
        state.selected = Some(active);
        state.first = active.saturating_sub(3).min(state.scroll_limit(visible));
    }
    let picker = Rc::new(RefCell::new(state));
    let width = field.from_dip_int(POPUP_WIDTH);
    let height = field.from_dip_int(ROW_HEIGHT * visible as i32 + 4);
    let scroll_width = field.from_dip_int(16);
    let popup = dropdown::create(
        &ribbon.ui.main_frame,
        "Fonts",
        Size::new(width, height + field.from_dip_int(50)),
    );
    let inside = dropdown::origin(&popup);
    rounded_surface(
        popup,
        popup.get_parent().map_or(
            super::theme::wx(super::theme::palette().surface),
            |parent| parent.get_background_color(),
        ),
        6,
    );
    let inset = field.from_dip_int(6);
    let surface = Panel::builder(&popup)
        .with_pos(Point::new(inside.x + inset, inside.y + inset))
        .with_size(Size::new(width - scroll_width - 2 * inset, height))
        .build();
    surface.set_background_style(BackgroundStyle::Paint);
    let bar = ScrollBar::builder(&popup)
        .with_style(ScrollBarStyle::Vertical)
        .build();
    super::theme::palette().scroll_bar(&bar);
    bar.set_size_with_pos(
        inside.x + width - scroll_width - inset,
        inside.y + inset,
        scroll_width,
        height,
    );
    update_bar(bar, &picker.borrow(), visible);
    {
        let picker = picker.clone();
        surface.on_paint(move |_| paint_list(surface, &picker.borrow(), visible));
    }
    {
        let picker = picker.clone();
        let weak = ribbon.owner.clone();
        surface.on_mouse_left_up(move |event| {
            if let Some(point) = mouse_position(&event) {
                let row = point.y / surface.from_dip_int(ROW_HEIGHT);
                let name = {
                    let state = picker.borrow();
                    if row < 0 || (row as usize) >= visible {
                        None
                    } else {
                        state
                            .matches
                            .get(state.first + row as usize)
                            .map(|index| state.families[*index].clone())
                    }
                };
                if let Some(name) = name {
                    // Finish the native click before hiding its target. Otherwise
                    // GTK can refocus a ribbon button underneath the popup.
                    let weak = weak.clone();
                    dropdown::after_event(move || {
                        if let Some(ribbon) = weak.upgrade() {
                            if dropdown::is_open(popup) {
                                finish(&ribbon, Some(name), true);
                            }
                        }
                    });
                }
            }
        });
    }
    {
        let picker = picker.clone();
        surface.on_mouse_motion(move |event| {
            let mut state = picker.borrow_mut();
            let next = mouse_position(&event)
                .and_then(|p| {
                    let row = p.y / surface.from_dip_int(ROW_HEIGHT);
                    (row >= 0 && (row as usize) < visible).then_some(state.first + row as usize)
                })
                .filter(|index| *index < state.matches.len());
            if state.hovered != next {
                state.hovered = next;
                surface.refresh(false, None);
            }
        });
    }
    {
        let picker = picker.clone();
        surface.on_mouse_wheel(move |event| {
            let (rotation, delta) = match &event {
                WindowEventData::MouseButton(m) => {
                    (m.event.get_wheel_rotation(), m.event.get_wheel_delta())
                }
                WindowEventData::MouseMotion(m) => {
                    (m.event.get_wheel_rotation(), m.event.get_wheel_delta())
                }
                _ => (0, 0),
            };
            if rotation != 0 {
                let mut state = picker.borrow_mut();
                let steps = (rotation.abs() / delta.max(1)).max(1) as usize * 3;
                state.first = if rotation > 0 {
                    state.first.saturating_sub(steps)
                } else {
                    (state.first + steps).min(state.scroll_limit(visible))
                };
                update_bar(bar, &state, visible);
                surface.refresh(false, None);
            }
        });
    }
    {
        let picker = picker.clone();
        bar.on_thumb_track(move |event| {
            if let Some(position) = event.get_position() {
                let mut state = picker.borrow_mut();
                state.first = (position.max(0) as usize).min(state.scroll_limit(visible));
                surface.refresh(false, None);
            }
        });
    }
    for (event_type, step) in [
        (wxdragon::event::ScrollEventType::LineUp, -1),
        (wxdragon::event::ScrollEventType::LineDown, 1),
        (wxdragon::event::ScrollEventType::PageUp, -(visible as i32)),
        (wxdragon::event::ScrollEventType::PageDown, visible as i32),
    ] {
        let picker = picker.clone();
        ScrollEvents::bind_category_event(&bar, event_type, move |_| {
            let mut state = picker.borrow_mut();
            state.first =
                (state.first as i32 + step).clamp(0, state.scroll_limit(visible) as i32) as usize;
            update_bar(bar, &state, visible);
            surface.refresh(false, None);
        });
    }
    let manage = Button::builder(&popup)
        .with_label(&crate::i18n::text("Manage fonts…"))
        .build();
    theme::palette().surface(&manage);
    manage.set_size_with_pos(
        inside.x + inset,
        inside.y + height + field.from_dip_int(10),
        width - 2 * inset,
        field.from_dip_int(34),
    );
    let owner = ribbon.owner.clone();
    manage.on_click(move |_| {
        let owner = owner.clone();
        dropdown::after_event(move || {
            if let Some(r) = owner.upgrade() {
                finish(&r, None, false);
                // Building the manager keeps the event loop away: the closed
                // list stayed drawn on the window until it opened.
                crate::placement::paint_now(&r.ui.main_frame);
                font_manager::show(&r);
            }
        });
    });
    #[cfg(windows)]
    {
        // Loads the fonts of the rows shown first, so the list appears whole
        // rather than empty while Windows loads each font's file.
        let dc = wxdragon::dc::ScreenDC::new();
        let state = picker.borrow();
        for index in state.matches.iter().skip(state.first).take(visible) {
            let name = &state.families[*index];
            if let Some(font) = row_font(name) { dc.set_font(&font); dc.get_text_extent(name); }
        }
    }
    ribbon.font_list.replace(Some(FontList {
        manage,
        popup,
        picker,
        surface,
        bar,
        visible,
    }));
    dropdown::show(popup, &field, &input);
    if search_typed {
        // A native focus notification may select the entire search string.
        let end = input.get_last_position();
        input.set_selection(end, end);
    }
}

fn mouse_position(event: &WindowEventData) -> Option<Point> {
    match event {
        WindowEventData::MouseButton(m) => m.event.get_position(),
        WindowEventData::MouseMotion(m) => m.event.get_position(),
        _ => None,
    }
}

thread_local! {
    /// The native font of each family's row. Made anew on every paint, each
    /// hover and scroll step made one font per row.
    static ROW_FONTS: RefCell<std::collections::HashMap<String, Option<Font>>> = Default::default();
}

fn row_font(name: &str) -> Option<Font> {
    ROW_FONTS.with_borrow_mut(|fonts| {
        if fonts.len() >= 512 { fonts.clear(); }
        fonts.entry(name.to_owned()).or_insert_with(|| Font::new_with_details(
            11,
            FontFamily::Default as i32,
            FontStyle::Normal as i32,
            FontWeight::Normal as i32,
            false,
            family_name(name),
        )).clone()
    })
}

/// wxWidgets on Windows lets a panel paint over its child windows: the
/// field's own painting covered the text box in it until that repainted,
/// blanking the name for a frame whenever the field repainted.
#[cfg(windows)]
fn clip_children(panel: Panel) {
    use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_STYLE, WS_CLIPCHILDREN}};
    // SAFETY: a live window of this thread.
    unsafe {
        let hwnd = panel.get_handle() as HWND;
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style | WS_CLIPCHILDREN as isize);
    }
}

fn paint_list(surface: Panel, picker: &Picker, visible: usize) {
    let dc = AutoBufferedPaintDC::new(&surface);
    let size = surface.get_client_size();
    let row_height = surface.from_dip_int(ROW_HEIGHT);
    let dip = |v| surface.from_dip_int(v);
    dc.set_background(super::theme::wx(super::theme::palette().surface));
    dc.clear();
    if picker.matches.is_empty() {
        dc.set_text_foreground(super::theme::wx(super::theme::palette().ink));
        dc.draw_text(&crate::i18n::text("No fonts found"), dip(9), dip(7));
    }
    for row in 0..visible {
        let index = picker.first + row;
        let Some(name) = picker
            .matches
            .get(index)
            .and_then(|index| picker.families.get(*index))
        else {
            break;
        };
        let y = row as i32 * row_height;
        if picker.selected == Some(index) || picker.hovered == Some(index) {
            dc.set_brush(
                super::theme::wx(super::theme::palette().band),
                BrushStyle::Solid,
            );
            dc.set_pen(
                super::theme::wx(super::theme::palette().edge),
                dip(1).max(1),
                PenStyle::Solid,
            );
            dc.draw_rectangle(0, y, size.width, row_height);
        }
        if let Some(font) = row_font(name) {
            dc.set_font(&font);
        }
        dc.set_text_foreground(super::theme::wx(super::theme::palette().ink));
        let mut label = name.clone();
        while dc.get_text_extent(&label).0 > size.width - dip(18) && label.chars().count() > 2 {
            label.pop();
        }
        if label != *name {
            label.pop();
            label.push('…');
        }
        let text_height = dc.get_text_extent(&label).1;
        dc.draw_text(&label, dip(9), y + (row_height - text_height) / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_finds_prefix_and_substring_without_changing_fonts() {
        let names = picker_labels(vec![
            "Arial".into(),
            "TeX Gyre Heros".into(),
            "TeXGyreHeros".into(),
            "Times New Roman".into(),
            "TeX Gyre Termes".into(),
            "TeXGyreTermes".into(),
        ]);
        assert_eq!(
            picker_labels(vec!["GFS Neohellenic Rg".into(), "GFS Neohellenic".into()]),
            ["GFS Neohellenic"]
        );
        assert_eq!(names, ["Arial", "Arial (Gyre)", "Times New Roman (Gyre)"]);
        assert_eq!(matching_indices(&names, "Arial"), [0, 1]);
        assert_eq!(matching_indices(&names, "tex heros"), [1]);
        assert_eq!(matching_indices(&names, "Times New Roman"), [2]);
        assert_eq!(matching_indices(&names, "termes"), [2]);
        assert_eq!(family_name(&names[0]), "Arial");
        assert_eq!(family_name(&names[1]), "TeX Gyre Heros");
        assert_eq!(family_name(&names[2]), "TeX Gyre Termes");
        assert_eq!(
            picker_labels(vec!["TeX Gyre Heros".into()]),
            ["Arial (Gyre)"]
        );
        let families = vec![
            "Aegean Legacy".into(),
            "Neo Aegean".into(),
            "Neo Aegean Compact".into(),
            "Neo Aegean Compact Light".into(),
            "Noto Sans".into(),
        ];
        assert_eq!(matching_indices(&families, "NEO"), vec![1, 2, 3]);
        assert_eq!(matching_indices(&families, "aegean"), vec![0, 1, 2, 3]);
        assert_eq!(matching_indices(&families, "compact light"), vec![3]);
        assert!(matching_indices(&families, "unavailable").is_empty());
        let mut picker = Picker {
            families,
            ..Default::default()
        };
        picker.filter("neo");
        assert!(picker.name().is_none());
        assert!(picker.navigate(wxdragon::keycode::WXK_DOWN, 2));
        assert_eq!(picker.name().map(String::as_str), Some("Neo Aegean"));
        assert!(picker.navigate(wxdragon::keycode::WXK_DOWN, 2));
        assert_eq!(
            picker.name().map(String::as_str),
            Some("Neo Aegean Compact")
        );
        picker.filter("unavailable");
        assert!(picker.name().is_none());
        assert_eq!(picker.scroll_limit(11), 0);
    }
}
