//! One native, nonmodal swatch grid for ribbon, table and dialog color controls.
use super::*;
use std::ffi::{c_char, c_void, CStr, CString};
use wxdragon::geometry::Point;
use wxdragon::widgets::BitmapComboBox;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    Highlight,
    TableText,
    CellFill,
}

// The active formatting tool keeps its last explicit choice across selections.
#[derive(Default)]
pub(super) struct ToolColours {
    text: Option<String>,
    highlight: Option<String>,
    fill: Option<String>,
}

impl ToolColours {
    fn file(kind: Kind) -> &'static str {
        match kind {
            Kind::Text | Kind::TableText => "last-text-color.json",
            Kind::Highlight => "last-highlight-color.json",
            Kind::CellFill => "last-cell-fill.json",
        }
    }

    pub(super) fn load() -> Self {
        crate::data_dir::data_dir().map(|dir| Self::load_from(&dir)).unwrap_or_default()
    }

    fn load_from(dir: &std::path::Path) -> Self {
        let read = |kind| {
            let bytes = std::fs::read(dir.join(Self::file(kind))).ok()?;
            let color: String = serde_json::from_slice(&bytes).ok()?;
            (color == "none" || styles::hex_colour(&color).is_some()).then_some(color)
        };
        Self { text: read(Kind::Text), highlight: read(Kind::Highlight), fill: read(Kind::CellFill) }
    }

    pub(super) fn get(&self, kind: Kind) -> Option<&str> {
        match kind {
            Kind::Text | Kind::TableText => self.text.as_deref(),
            Kind::Highlight => self.highlight.as_deref(),
            Kind::CellFill => self.fill.as_deref(),
        }
    }

    fn set(&mut self, kind: Kind, value: &str) {
        let slot = match kind {
            Kind::Text | Kind::TableText => &mut self.text,
            Kind::Highlight => &mut self.highlight,
            Kind::CellFill => &mut self.fill,
        };
        *slot = Some(value.to_owned());
    }

    fn save(dir: &std::path::Path, kind: Kind, value: &str) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
        format::atomic_write(&dir.join(Self::file(kind)), |file| {
            serde_json::to_writer(file, value).map_err(|err| err.to_string())
        })
    }
}

type Callback = unsafe extern "C" fn(*mut c_void, i32, *const c_char) -> i32;
unsafe extern "C" {
    fn wxd_ColourPalette_Show(
        parent: *mut c_void,
        x: i32,
        y: i32,
        selected: *const c_char,
        automatic_rgb: i32,
        chart_field: *const c_char,
        custom: *const c_char,
        recent: *const c_char,
        labels: *const c_char,
        names: *const c_char,
        add_icon: *const c_void,
        add_disabled: *const c_void,
        delete_icon: *const c_void,
        delete_disabled: *const c_void,
        callback: Callback,
        context: *mut c_void,
    );
    fn wxd_ColourPalette_BindCombo(combo: *mut c_void, callback: Callback, context: *mut c_void);
    fn wxd_ColourPalette_RefreshCombo(combo: *mut c_void);
    fn wxd_ColourPalette_ComboAnchor(combo: *mut c_void, x: *mut i32, y: *mut i32);
}
struct Handler(Box<dyn Fn(i32, &str) -> Result<(), String>>);
// C++ owns the handler until Closed, exactly once, including parent teardown.
unsafe extern "C" fn callback(context: *mut c_void, action: i32, color: *const c_char) -> i32 {
    if action == 3 {
        drop(unsafe { Box::from_raw(context.cast::<Handler>()) });
        return 1;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let handler = unsafe { &*context.cast::<Handler>() };
        let value = if color.is_null() {
            ""
        } else {
            unsafe { CStr::from_ptr(color) }.to_str().unwrap_or("")
        };
        (handler.0)(action, value)
    }));
    match result {
        Ok(Ok(())) => 1,
        Ok(Err(error)) => {
            eprintln!("Color palette: {error}");
            0
        }
        Err(_) => {
            eprintln!("Color palette callback failed");
            0
        }
    }
}
pub(super) enum Palette {
    NoColor,
    Automatic,
    Theme([u8; 3]),
    Chart(String),
}

pub(super) fn popup(
    parent: &impl WxWidget,
    anchor: Point,
    selected: Option<&str>,
    palette: Palette,
    apply: impl Fn(Option<String>) -> Result<(), String> + 'static,
) {
    let selected =
        CString::new(selected.filter(|s| *s != "none").unwrap_or("")).unwrap_or_default();
    let custom = CString::new(custom_colours::load().join("\n")).unwrap_or_default();
    let chart_field = match &palette {
        Palette::Chart(name) => Some(CString::new(name.as_str()).unwrap_or_default()),
        _ => None,
    };
    let automatic = match palette {
        Palette::NoColor | Palette::Chart(_) => None,
        Palette::Automatic => Some([0; 3]),
        Palette::Theme(rgb) => Some(rgb),
    };
    // Saved swatches are shared. Theme choices should never displace document colors.
    let use_history = !matches!(palette, Palette::Theme(_) | Palette::Chart(_));
    // A null history selects the compact picker without a history row.
    let recent = use_history
        .then(|| CString::new(custom_colours::recent().join("\n")).unwrap_or_default());
    let labels = CString::new(
        [
            if automatic.is_none() { "No Color" } else { "Automatic" },
            "Standard colors",
            "Custom colors",
            "Add…",
            "Delete",
            "Colors",
            "Recent colors",
            "More colors…",
        ]
        .map(crate::i18n::text)
        .join("\n"),
    )
    .unwrap_or_default();
    let names = CString::new(
        styles::FONT_COLOURS
            .map(|(name, _)| crate::i18n::text(name))
            .join("\n"),
    )
    .unwrap_or_default();
    let handler = Box::new(Handler(Box::new(move |action, color| match action {
        0 => {
            apply((!color.is_empty()).then(|| color.to_owned()))?;
            if use_history && !color.is_empty() {
                if let Err(error) = custom_colours::remember(color) {
                    eprintln!("Could not save recent colors: {error}");
                }
            }
            Ok(())
        }
        1 => custom_colours::add(color),
        2 => custom_colours::remove(color),
        _ => Ok(()),
    })));
    let add_icon = art::load("add", 18, 18);
    let delete_icon = art::load("trash", 18, 18);
    let bundle = |art: &Option<art::ButtonArt>, disabled| art.as_ref().map_or(std::ptr::null(), |art| {
        if disabled { art.disabled.as_ptr().cast() } else { art.normal.as_ptr().cast() }
    });
    unsafe {
        wxd_ColourPalette_Show(
            parent.handle_ptr().cast(),
            anchor.x,
            anchor.y,
            selected.as_ptr(),
            // Negative means "No Color". Otherwise use the actual default
            // swatch without treating Automatic as an explicit colour.
            automatic.map_or(-1, |[r,g,b]| i32::from_be_bytes([0,r,g,b])),
            chart_field.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            custom.as_ptr(),
            recent.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            labels.as_ptr(),
            names.as_ptr(),
            bundle(&add_icon, false),
            bundle(&add_icon, true),
            bundle(&delete_icon, false),
            bundle(&delete_icon, true),
            callback,
            Box::into_raw(handler).cast(),
        );
    }
}
fn table_target(state: &CanvasState) -> Option<(NodeId, Vec<NodeId>)> {
    if let Some(objects_ui::SelectedObject::Cells { table_id, cell_ids }) = &state.selected_object {
        return Some((table_id.clone(), cell_ids.clone()));
    }
    let context = state.editor.table_cell_context()?;
    Some((context.table_id, vec![context.cell_id]))
}
fn current(ribbon: &Ribbon, kind: Kind) -> Option<String> {
    let state = ribbon.state.borrow();
    match kind {
        Kind::Text => state.formatting_summary().character.color,
        Kind::Highlight => state.formatting_summary().character.highlight,
        Kind::TableText => {
            let (table, cells) = table_target(&state)?;
            state
                .editor
                .table_formatting_summary(&table, &cells)
                .character
                .color
        }
        Kind::CellFill => {
            let (id, ids) = table_target(&state)?;
            let table = state.editor.table_by_id(&id)?;
            let mut cells = table
                .rows
                .iter()
                .flat_map(|r| &r.cells)
                .filter(|c| ids.contains(&c.id));
            let fill = cells.next()?.shading.clone();
            cells.all(|c| c.shading == fill).then_some(fill).flatten()
        }
    }
}
fn selected(ribbon: &Ribbon, kind: Kind) -> Option<String> {
    ribbon.tool_colours.borrow().get(kind).map(str::to_owned)
        .or_else(|| current(ribbon, kind))
}

pub(super) fn apply_current(ribbon: &Ribbon, kind: Kind) -> Result<(), String> {
    let color = match kind {
        Kind::TableText | Kind::CellFill => ribbon.tool_colours.borrow().get(kind).map(str::to_owned),
        Kind::Text | Kind::Highlight => selected(ribbon, kind),
    };
    ribbon.focus_document();
    apply(ribbon, kind, color.as_deref())?;
    if let Some(color) = color.as_deref().filter(|c| *c != "none") {
        if let Err(error) = custom_colours::remember(color) {
            eprintln!("Could not save recent colors: {error}");
        }
    }
    Ok(())
}

fn apply(ribbon: &Ribbon, kind: Kind, color: Option<&str>) -> Result<(), String> {
    if ribbon.state.borrow().revisions.is_original() {
        return Err("Close Original to edit the document.".into());
    }
    let choice = color.unwrap_or("none");
    let color = match (kind, choice) {
        (Kind::Text | Kind::TableText, "none") => "#000000",
        _ => choice,
    };
    let patch = if kind == Kind::Highlight {
        CharacterProperties {
            highlight: Some(color.to_owned()),
            ..Default::default()
        }
    } else {
        CharacterProperties {
            color: Some(color.to_owned()),
            ..Default::default()
        }
    };
    let result = if matches!(kind, Kind::TableText | Kind::CellFill) {
        let target = table_target(&ribbon.state.borrow());
        if let Some((table, cells)) = target {
            ribbon.edit_without_focus(|editor| {
                if kind == Kind::CellFill {
                    editor.set_table_cell_fill(&table, &cells, color)
                } else {
                    editor.with_table_formatting(&table, &cells, |editor| {
                        editor.apply_character_properties(&patch)
                    })
                }
            })
        } else {
            return Err("No table cells selected".into());
        }
    } else if !ribbon.graphical_editing() {
        ribbon.source_character(&patch);
        Ok(())
    } else {
        ribbon.edit_canvas(|state| {
            state.apply_formatting(|editor| editor.apply_character_properties(&patch))
        })
    };
    if let Err(error) = &result {
        ribbon.state.borrow_mut().action_status = Some(error.clone());
    } else {
        ribbon.tool_colours.borrow_mut().set(kind, choice);
        ribbon.last_key.borrow_mut().take();
        ribbon.ui.table_context_tools.refresh(false, None);
        if let Err(error) = crate::data_dir::data_dir()
            .and_then(|dir| ToolColours::save(&dir, kind, choice))
        {
            eprintln!("Could not save last tool color: {error}");
        }
    }
    result
}

pub(super) fn show(ribbon: &Ribbon, kind: Kind, anchor: Point) {
    let selected = selected(ribbon, kind);
    let owner = ribbon.owner.clone();
    ribbon.focus_document();
    popup(
        &ribbon.ui.main_frame,
        anchor,
        selected.as_deref(),
        match kind {
            Kind::Highlight | Kind::CellFill => Palette::NoColor,
            Kind::Text | Kind::TableText => Palette::Automatic,
        },
        move |color| match owner.upgrade() {
            Some(ribbon) => apply(&ribbon, kind, color.as_deref()),
            None => Ok(()),
        },
    );
}

pub(super) fn bind_split(ribbon: &Rc<Ribbon>, button: Button, action: Action, kind: Kind) {
    let arrow = Rc::new(Cell::new(false));
    let mouse = arrow.clone();
    button.on_mouse_left_down(move |event| {
        mouse.set(bar_paint::position(&event).is_some_and(|(x, _)| {
            x >= (button.get_client_size().width - button.from_dip_int(16)) as f32
        }));
        event.skip(true);
    });
    let keyboard = arrow.clone();
    let owner = Rc::downgrade(ribbon);
    button.on_key_down(move |event| {
        keyboard.set(false);
        if let WindowEventData::Keyboard(key) = &event {
            if key.alt_down() && key.get_key_code() == Some(wxdragon::keycode::WXK_DOWN) {
                if let Some(ribbon) = owner.upgrade() {
                    show(&ribbon, kind, crate::gtk_native::to_screen(&button, Point::new(0, button.get_size().height)));
                }
                return;
            }
        }
        event.skip(true);
    });
    let owner = Rc::downgrade(ribbon);
    button.on_click(move |_| {
        if let Some(ribbon) = owner.upgrade() {
            if arrow.replace(false) {
                show(&ribbon, kind, crate::gtk_native::to_screen(&button, Point::new(0, button.get_size().height)));
            } else {
                ribbon.run(action);
            }
        }
    });
}
/// Preserve the existing dialog draft/read APIs; replace just the native picker
/// presentation with a swatch button in the same sizer slot.
pub(super) fn bind_combo(combo: BitmapComboBox, parent: Dialog, changed: impl Fn() + 'static) {
    let changed: Rc<dyn Fn()> = Rc::new(changed);
    let handler = Box::new(Handler(Box::new(move |action, _| {
        if action != 4 {
            return Ok(());
        }
        let current = styles::colour_value(&combo.get_value());
        let empty = crate::i18n::source(&combo.get_string(0)) == styles::NO_COLOUR;
        let (mut x, mut y) = (0, 0);
        unsafe {
            wxd_ColourPalette_ComboAnchor(combo.handle_ptr().cast(), &mut x, &mut y);
        }
        let changed = changed.clone();
        popup(
            &parent,
            Point::new(x, y),
            current.as_deref(),
            if empty { Palette::NoColor } else { Palette::Automatic },
            move |color| {
                let none = if empty {
                    styles::NO_COLOUR
                } else {
                    styles::AUTOMATIC
                };
                let label = color
                    .as_deref()
                    .map(|hex| styles::colour_label(Some(hex)))
                    .unwrap_or_else(|| none.into());
                let label = crate::i18n::text(&label);
                let index = (0..combo.get_count())
                    .find(|&i| combo.get_string(i) == label)
                    .unwrap_or_else(|| {
                        let index = combo.get_count();
                        combo.append(
                            &label,
                            styles::colour_swatch(
                                &parent,
                                color.as_deref(),
                                empty && color.is_none(),
                            )
                            .as_ref(),
                        );
                        index
                    });
                combo.set_selection(index as i32);
                refresh_combo(combo);
                changed();
                Ok(())
            },
        );
        Ok(())
    })));
    unsafe {
        wxd_ColourPalette_BindCombo(
            combo.handle_ptr().cast(),
            callback,
            Box::into_raw(handler).cast(),
        );
    }
}
pub(super) fn refresh_combo(combo: BitmapComboBox) {
    unsafe {
        wxd_ColourPalette_RefreshCombo(combo.handle_ptr().cast());
    }
}
