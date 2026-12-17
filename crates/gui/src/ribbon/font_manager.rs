//! Modeless manager for the fonts visible to this user in Impress.
use super::dialog_controls::at;
use super::dialog_skin as controls;
use super::*;
use crate::i18n::text;
use typography::FontCatalog;
use wxdragon::{
    BrushStyle, DeviceContext, PenStyle,
    dialogs::{Dialog, DialogBuilder},
    event::{ScrollEvents, WindowEvents},
    widgets::{
        CheckBox, Choice, Panel, StaticText, TextCtrl,
        scrollbar::{ScrollBar, ScrollBarStyle},
        slider::Slider,
    },
    window::BackgroundStyle,
};
mod library;
mod preview;
use font_preview::{family_name, matching_indices, picker_labels};
use library::Library;

thread_local! {
    static FONTS: RefCell<Library> = RefCell::new(Library::load());
    static OPEN: Cell<Option<Dialog>> = const { Cell::new(None) };
}

pub(crate) fn initialize() {
    FONTS.with_borrow(|f| f.publish());
}

pub(super) fn visible(mut labels: Vec<String>) -> Vec<String> {
    FONTS.with_borrow(|f| {
        labels.retain(|name| !f.hidden.contains(&family_name(name).to_lowercase()))
    });
    labels
}

const STYLES: [&str; 4] = ["Regular", "Italic", "Bold", "Bold Italic"];
const TABS: [&str; 3] = ["All", "System", "Local"];
const SAMPLE: &str = "The art of typography";
const ROW: i32 = 59;
struct Manager {
    owner: std::rc::Weak<Ribbon>,
    window: Dialog,
    search: TextCtrl,
    tabs: [Button; 3],
    scope: Cell<usize>,
    all: RefCell<Vec<String>>,
    rows: RefCell<Vec<String>>,
    list: Panel,
    bar: ScrollBar,
    first: Cell<usize>,
    selected: Cell<usize>,
    detail: Panel,
    name: StaticText,
    toggle: Button,
    remove: Button,
    style: Choice,
    size: Choice,
    count: StaticText,
    slider: Slider,
    sample: TextCtrl,
    preview: Panel,
    kerning: CheckBox,
    ligatures: CheckBox,
    cards: [Panel; 4],
    faces: RefCell<Vec<(usize, typography::ResolvedFont)>>,
    style_counts: RefCell<HashMap<String, usize>>,
    status: StaticText,
}

pub(super) fn show(r: &Ribbon) {
    if let Some(w) = OPEN.with(Cell::get).filter(|w| w.is_valid()) {
        w.show(true);
        w.raise();
        return;
    }
    use controls::{Kind, action, label, panel};
    let window = DialogBuilder::new(&r.ui.main_frame, &text("Font manager"))
        .with_style(wxdragon::dialogs::DialogStyle::from_bits_retain(
            wxdragon::widgets::panel::PanelStyle::BorderNone.bits(),
        ))
        .build();
    let scale = window.from_dip_int(100).max(1);
    let (w, h) = wxdragon::display::Display::from_window(&r.ui.main_frame)
        .map(|d| d.client_area())
        .map(|area| {
            (
                (area.width * 100 / scale - 24).clamp(760, 1152),
                (area.height * 100 / scale - 24).clamp(480, 742),
            )
        })
        .unwrap_or((980, 610));
    window.set_client_size(window.from_dip(Size::new(w, h)));
    let p = theme::palette();
    window.set_background_color(theme::wx(p.edge));
    let head = (h / 9).clamp(56, 76);
    let foot = (h / 10).clamp(50, 66);
    let side = (w * 348 / 1152).max(256);
    let dw = w - side - 2;
    let dh = h - head - foot;
    let pad = ((dw - 400) / 13).clamp(14, 29);
    let width = dw - 2 * pad;
    let bar_top = controls::header(window, w, head, "Font manager", false);
    let add_width =
        (bar_top.get_text_extent(&text("Add fonts…")).width * 100 / scale + 66).max(140);
    let add = action(
        &bar_top,
        "Add fonts…",
        Kind::Primary,
        controls::ADD,
        (w - add_width - 27, (head - 41) / 2, add_width, 39),
    );
    let sidebar = panel(&window, (1, head, side - 1, dh), p.surface);
    let sy = if h >= 640 { 20 } else { 10 };
    let search = controls::field(&sidebar, "Search fonts", 18, sy, side-36, true);
    let mut left = 17;
    let tabs = std::array::from_fn(|i| {
        let width = sidebar.get_text_extent(&text(TABS[i])).width * 100 / scale + 27;
        let b = action(
            &sidebar,
            TABS[i],
            if i == 0 { Kind::Selected } else { Kind::Tab },
            "",
            (left, sy + 49, width, 32),
        );
        left += width + 2;
        b
    });
    let ly = sy + 94;
    let list = panel(&sidebar, (14, ly, side - 36, dh - ly - 10), p.surface);
    list.set_background_style(BackgroundStyle::Paint);
    list.set_name(&text("Fonts"));
    let bar = ScrollBar::builder(&sidebar)
        .with_style(ScrollBarStyle::Vertical)
        .build();
    at(&bar, side - 18, ly, 16, dh - ly - 10);
    let area = panel(&window, (side + 1, head, dw, dh), controls::wash());
    let detail = panel(&area, (0, 0, dw, dh), controls::wash());
    let compact = dh < 500;
    let ty = if compact { 8 } else { 22 };
    let toggle_w = ["Hide from picker", "Show in picker"]
        .into_iter()
        .map(|k| detail.get_text_extent(&text(k)).width * 100 / scale + 60)
        .max()
        .unwrap()
        .max(162);
    let name = label(
        &detail,
        "",
        (pad, ty + 3, width - toggle_w - 8, 34),
        if dw >= 680 { 18 } else { 14 },
        true,
    );
    let toggle = action(
        &detail,
        "Hide from picker",
        Kind::Outline,
        controls::HIDE,
        (dw - pad - toggle_w, ty, toggle_w, 39),
    );
    let tools = if compact { ty + 42 } else { ty + 62 };
    let style = Choice::builder(&detail).build();
    at(&style, pad, tools, 132, 34);
    style.set_name(&text("Font style"));
    let size = Choice::builder(&detail).build();
    for n in 10..=96 {
        size.append(&format!("{n} px"));
    }
    size.set_selection(44);
    at(&size, pad + 141, tools, 84, 34);
    size.set_name(&text("Font size"));
    let slider = Slider::builder(&detail).build();
    slider.set_range(10, 96);
    slider.set_value(54);
    slider.set_name(&text("Font size"));
    let reset_w = detail.get_text_extent(&text("Reset preview")).width * 100 / scale + 44;
    let sw = (width - 240 - reset_w).min(108);
    at(&slider, pad + 229, tools, sw.max(1), 34);
    slider.show(sw >= 70);
    let reset = action(
        &detail,
        "Reset preview",
        Kind::Plain,
        controls::RESET,
        (dw - pad - reset_w, tools, reset_w, 34),
    );
    let py = tools + if compact { 39 } else { 49 };
    let rest = dh - py;
    let ph = (rest * 43 / 100).min(197);
    let preview = panel(&detail, (pad, py, width, ph), p.surface);
    preview.set_background_style(BackgroundStyle::Paint);
    preview.set_tooltip(&text("Click the text to edit"));
    let sample = TextCtrl::builder(&preview)
        .with_value(&text(SAMPLE))
        .build();
    at(&sample, 12, (ph - 44) / 2 - 18, width - 24, 36);
    sample.hide();
    p.surface(&sample);
    p.surface(&style);
    p.surface(&size);
    let mut x = if compact { 12 } else { 22 };
    let mut check = |key: &str| {
        let b = CheckBox::builder(&preview).with_label(&text(key)).build();
        b.set_value(true);
        let len = b.get_best_size().width * 100 / scale + 6;
        at(&b, x, ph - 36, len, 28);
        x += len + 13;
        b.set_background_color(theme::wx(controls::tint()));
        p.label(&b);
        b
    };
    let kerning = check("Kerning");
    let ligatures = check("Ligatures");
    let hint_width = preview
        .get_text_extent(&text("Click the text to edit"))
        .width
        * 100
        / scale
        + 20;
    let edit = action(
        &preview,
        "Click the text to edit",
        Kind::Hint,
        "",
        (width - hint_width - 12, ph - 38, hint_width, 32),
    );
    edit.show(width - hint_width - 12 > x);
    crate::gtk_native::style_manager(&window, &search, &text("Search fonts"), controls::accent());
    let gap = if compact { 6 } else { 10 };
    let cy = py + ph + if compact { 32 } else { 50 };
    label(
        &detail,
        "Available styles",
        (pad, py + ph + if compact { 6 } else { 17 }, width - 128, 23),
        12,
        true,
    );
    let count = label(
        &detail,
        "",
        (dw - pad - 90, cy - if compact { 24 } else { 30 }, 90, 21),
        10,
        false,
    );
    let ch = (dh - cy - gap - if compact { 8 } else { 20 }) / 2;
    let cw = (width - gap) / 2;
    let cards = std::array::from_fn(|n| {
        let card = panel(
            &detail,
            (
                pad + (n % 2) as i32 * (cw + gap),
                cy + (n / 2) as i32 * (ch + gap),
                cw,
                ch,
            ),
            p.surface,
        );
        card.set_background_style(BackgroundStyle::Paint);
        card
    });
    let footer = panel(
        &window,
        (1, h - foot + 1, w - 2, foot - 2),
        controls::tint(),
    );
    footer.set_background_style(BackgroundStyle::Paint);
    footer.on_paint(move |_| {
        let dc = AutoBufferedPaintDC::new(&footer);
        dc.set_background(theme::wx(controls::tint()));
        dc.clear();
        let d = |v| footer.from_dip_int(v);
        controls::draw_glyph(
            footer,
            &dc,
            controls::FOLDER,
            controls::accent(),
            d(26),
            d(foot / 2 - 10),
            d(18),
        );
    });
    let status = label(&footer, "", (56, foot / 2 - 10, w - 376, 24), 10, false);
    let remove = action(
        &footer,
        "Remove",
        Kind::Outline,
        "",
        (w - 308, (foot - 41) / 2, 166, 39),
    );
    let done = action(
        &footer,
        "Done",
        Kind::Done,
        "",
        (w - 129, (foot - 41) / 2, 102, 39),
    );
    window.set_escape_id(wxdragon::id::ID_CANCEL);
    let m = Rc::new(Manager {
        owner: r.owner.clone(),
        window,
        search,
        tabs,
        scope: Cell::new(0),
        all: RefCell::default(),
        rows: RefCell::default(),
        list,
        bar,
        first: Cell::new(0),
        selected: Cell::new(0),
        detail,
        name,
        toggle,
        remove,
        style,
        size,
        count,
        slider,
        sample,
        preview,
        kerning,
        ligatures,
        cards,
        faces: RefCell::default(),
        style_counts: RefCell::default(),
        status,
    });
    m.bind();
    let a = m.clone();
    add.on_click(move |_| a.import());
    let a = m.clone();
    reset.on_click(move |_| {
        a.sample.change_value(&text(SAMPLE));
        a.size.set_selection(44);
        a.slider.set_value(54);
        a.kerning.set_value(true);
        a.ligatures.set_value(true);
        a.style.set_selection(0);
        a.repaint();
    });
    let a = m.clone();
    edit.on_click(move |_| a.edit_sample());
    let close = move || {
        OPEN.with(|o| o.set(None));
        window.destroy();
    };
    done.on_click(move |_| close());
    window.on_close(move |_| close());
    let active = r.ui.font_family_input.get_value();
    m.refresh(font_preview::label(&active));
    OPEN.with(|o| o.set(Some(window)));
    crate::placement::centre(&window);
    window.show(true);
    search.set_focus();
}

impl Manager {
    fn bind(self: &Rc<Self>) {
        let m = self.clone();
        self.search.on_text_updated(move |_| m.filter(""));
        for (i, b) in self.tabs.iter().enumerate() {
            let m = self.clone();
            b.on_click(move |_| {
                m.scope.set(i);
                m.update_tabs();
                m.search.change_value("");
                m.filter(&m.current())
            });
        }
        let m = self.clone();
        self.toggle.on_click(move |_| m.visibility());
        let m = self.clone();
        self.remove.on_click(move |_| m.delete());
        let m = self.clone();
        self.style.on_selection_changed(move |_| m.repaint());
        let m = self.clone();
        self.size.on_selection_changed(move |_| {
            m.slider
                .set_value(m.size.get_selection().unwrap_or(44) as i32 + 10);
            m.repaint()
        });
        let m = self.clone();
        self.slider.on_slider(move |_| {
            m.size.set_selection((m.slider.value() - 10) as u32);
            m.repaint()
        });
        for check in [self.kerning, self.ligatures] {
            let m = self.clone();
            check.on_toggled(move |_| m.repaint());
        }
        let m = self.clone();
        self.preview.on_paint(move |_| m.paint_sample(None));
        let m = self.clone();
        self.preview.on_mouse_left_up(move |_| m.edit_sample());
        let m = self.clone();
        self.sample.on_text_updated(move |_| m.repaint());
        let m = self.clone();
        self.sample.on_kill_focus(move |e| {
            m.end_edit();
            e.skip(true);
        });
        let m = self.clone();
        self.sample.on_key_down(move |e| {
            if let WindowEventData::Keyboard(k) = &e {
                if k.get_key_code() == Some(WXK_RETURN) {
                    m.end_edit();
                    m.search.set_focus();
                    return;
                }
            }
            e.skip(true)
        });
        for (i, card) in self.cards.iter().enumerate() {
            let m = self.clone();
            card.on_paint(move |_| m.paint_sample(Some(i)));
            let m = self.clone();
            card.on_mouse_left_up(move |_| {
                m.style.set_selection(i as u32);
                m.repaint();
            });
        }
        self.bind_list();
    }
    fn current(&self) -> String {
        self.rows
            .borrow()
            .get(self.selected.get())
            .cloned()
            .unwrap_or_default()
    }
    fn refresh(&self, preferred: &str) {
        self.style_counts.borrow_mut().clear();
        let names = picker_labels(FontCatalog::system().family_names());
        // An unavailable document typeface should still open on a useful specimen.
        let first = names
            .iter()
            .find(|n| n.eq_ignore_ascii_case(preferred))
            .cloned()
            .unwrap_or_else(|| "Times New Roman (Gyre)".to_owned());
        self.all.replace(names);
        self.filter(&first);
    }
    fn update_tabs(&self) {
        for (i, b) in self.tabs.iter().enumerate() {
            controls::update(
                *b,
                TABS[i],
                if i == self.scope.get() {
                    controls::Kind::Selected
                } else {
                    controls::Kind::Tab
                },
                "",
            )
        }
    }
    fn filter(&self, preferred: &str) {
        let all = self.all.borrow();
        let rows: Vec<_> = FONTS.with_borrow(|lib| {
            matching_indices(&all, &self.search.get_value())
                .into_iter()
                .map(|i| all[i].clone())
                .filter(|name| match self.scope.get() {
                    1 => !lib.is_local(name),
                    2 => lib.is_local(name),
                    _ => true,
                })
                .collect()
        });
        let pos = rows.iter().position(|s| s == preferred).unwrap_or(0);
        self.rows.replace(rows);
        self.first.set(0);
        self.select(pos);
    }
    fn select(&self, index: usize) {
        self.selected.set(index);
        let top = self
            .first
            .get()
            .min(index)
            .max((index + 1).saturating_sub(self.page()));
        self.scroll(top);
        let name = self.current();
        self.detail.show(!name.is_empty());
        self.remove.show(FONTS.with_borrow(|f| f.is_local(&name)));
        self.summary();
        if name.is_empty() {
            self.status.set_label(&text(
                if self.scope.get() == 2 && self.search.get_value().is_empty() {
                    "Use Add fonts… to add local fonts."
                } else {
                    "No fonts found"
                },
            ));
            return;
        }
        let mut title = name.clone();
        let space =
            self.toggle.get_position().x - self.name.get_position().x - self.detail.from_dip_int(8);
        if self.name.get_text_extent(&title).width > space {
            while !title.is_empty() && self.name.get_text_extent(&format!("{title}…")).width > space
            {
                title.pop();
            }
            title.push('…');
        }
        self.name.set_label(&title.replace('&', "&&"));
        self.name.set_tooltip(&name);
        self.style.clear();
        let faces = family_faces(&FontCatalog::system(), &name);
        let count_text = style_count(faces.len());
        self.count.set_label(&count_text);
        let right = self.toggle.get_position().x + self.toggle.get_size().width;
        self.count.move_window(
            right - self.count.get_text_extent(&count_text).width,
            self.count.get_position().y,
        );
        for (i, _) in &faces {
            self.style.append(&text(STYLES[*i]));
        }
        for (i, c) in self.cards.iter().enumerate() {
            c.show(i < faces.len());
        }
        if !faces.is_empty() {
            self.style.set_selection(0);
        }
        self.faces.replace(faces);
        self.repaint();
    }
    fn summary(&self) {
        let all = self.all.borrow();
        let count = FONTS.with_borrow(|lib| {
            all.iter()
                .filter(|name| !lib.hidden.contains(&family_name(name).to_lowercase()))
                .count()
        });
        let name = self.current();
        let hidden = FONTS.with_borrow(|f| f.hidden.contains(&family_name(&name).to_lowercase()));
        controls::update(
            self.toggle,
            if hidden {
                "Show in picker"
            } else {
                "Hide from picker"
            },
            controls::Kind::Outline,
            if hidden {
                controls::EYE
            } else {
                controls::HIDE
            },
        );
        self.status.set_label(
            &text("{total} families · {visible} visible in the font picker")
                .replace("{visible}", &count.to_string())
                .replace("{total}", &all.len().to_string()),
        );
    }
    fn visibility(&self) {
        let name = self.current();
        if name.is_empty() {
            return;
        }
        let result = FONTS.with_borrow_mut(|f| {
            let hidden = f.hidden.contains(&family_name(&name).to_lowercase());
            f.set_hidden(&name, !hidden)
        });
        if result.is_err() {
            self.status
                .set_label(&text("Could not save font settings."));
            return;
        }
        self.summary();
        self.list.refresh(false, None);
    }
    fn changed(&self, preferred: &str) {
        FONTS.with_borrow(|f| f.publish());
        if let Some(r) = self.owner.upgrade() {
            r.source_workspace.borrow_mut().fonts_changed();
            crate::submit_layout(&mut r.state.borrow_mut());
        }
        self.refresh(preferred);
    }
    fn import(&self) {
        let d = FileDialog::builder(&self.window)
            .with_message(&text("Add fonts…"))
            .with_wildcard(&crate::i18n::wildcard(
                "OpenType and TrueType fonts|*.otf;*.ttf;*.OTF;*.TTF",
            ))
            .with_style(
                FileDialogStyle::Open | FileDialogStyle::FileMustExist | FileDialogStyle::Multiple,
            )
            .build();
        let paths = if d.show_modal() == ID_OK {
            d.get_paths()
        } else {
            Vec::new()
        };
        d.destroy();
        let mut added = None;
        let mut issue = None;
        for path in paths {
            match FONTS.with_borrow_mut(|f| f.add(std::path::Path::new(&path))) {
                Ok(name) => {
                    added = Some(name);
                }
                Err(e) => {
                    issue = Some(if e.kind() == std::io::ErrorKind::AlreadyExists {
                        "Font already available."
                    } else {
                        "Could not add font. Choose a valid OTF or TTF file."
                    })
                }
            }
        }
        if let Some(name) = added {
            self.search.change_value("");
            self.scope.set(2);
            self.update_tabs();
            self.changed(&name);
        }
        if let Some(key) = issue {
            self.status.set_label(&text(key));
        }
    }
    fn delete(&self) {
        let name = self.current();
        if !FONTS.with_borrow(|f| f.is_local(&name)) {
            return;
        }
        let message = text(
            "Remove all local styles of {family} from Impress? Your original files will be kept.",
        )
        .replace("{family}", &name);
        let confirm = MessageDialog::builder(&self.window, &message, &text("Remove font"))
            .with_style(crate::cautious_question())
            .build();
        let yes = confirm.show_modal() == wxdragon::id::ID_YES;
        confirm.destroy();
        if !yes {
            return;
        }
        let result = FONTS.with_borrow_mut(|lib| lib.remove(&name));
        self.changed("");
        if result.is_err() {
            self.status.set_label(&text("Could not remove font."));
        }
    }
    fn edit_sample(&self) {
        self.sample.show(true);
        self.sample.raise();
        self.sample.set_focus();
        self.sample.select_all();
    }
    fn end_edit(&self) {
        self.sample.hide();
        self.repaint();
    }
    fn repaint(&self) {
        self.preview.refresh(false, None);
        for card in self.cards {
            card.refresh(false, None)
        }
    }
}

fn family_faces(fonts: &FontCatalog, name: &str) -> Vec<(usize, typography::ResolvedFont)> {
    let mut faces = Vec::new();
    for i in [0usize, 1, 2, 3] {
        let Some(face) = fonts.resolve(family_name(name), i >= 2, i % 2 == 1) else {
            continue;
        };
        if faces.iter().any(|(_, f)| *f == face) {
            continue;
        }
        let actual = fonts
            .with_face(face, |f| {
                usize::from(f.is_bold() || f.weight().to_number() >= 600) * 2
                    + usize::from(f.is_italic() || f.is_oblique())
            })
            .unwrap_or(i);
        if !faces.iter().any(|(j, _)| *j == actual) {
            faces.push((actual, face));
        }
    }
    faces.sort_by_key(|(i, _)| *i);
    faces
}
fn style_count(n: usize) -> String {
    if n == 1 {
        text("1 style")
    } else {
        text("{n} styles").replace("{n}", &n.to_string())
    }
}
