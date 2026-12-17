//! Chart wizard. Keep edits local until Insert or Apply, including pasted data.
use super::dialog_controls::{at, caption};
use super::dialog_skin as ui;
use super::*;
mod controls;
use crate::i18n::text;
use render::chart::{Chart, Kind, MAX_ROWS, MAX_SERIES, swatch};
use wxdragon::{
    BrushStyle, DeviceContext, PenStyle,
    event::{EventType, WxEvtHandler, window_events::WindowEvents},
    id::ID_CANCEL,
    widgets::{
        CheckBox, Choice, Grid, Panel, StaticText, TextCtrl,
        scrolled_window::{ScrollBarConfig, ScrolledWindow, ScrolledWindowStyle},
    },
};
mod examples;
mod plot;
use examples::{NAMES, PRESETS, TYPES};
const FIELD_WIDTH: i32 = 341;
const SIDE: i32 = 394;
const STEPS: [&str; 3] = ["Chart type", "Data", "Design"];
const NEW: usize = 0;
const DATA: usize = 1;
const DESIGN: usize = 2;

pub(super) fn chart(ribbon: &Ribbon) -> Result<(), String> {
    run(ribbon, None)
}
pub(super) fn selected(ribbon: &Ribbon) -> Option<NodeId> {
    let state = ribbon.state.borrow();
    let objects_ui::SelectedObject::Picture(id) = state.selected_object.as_ref()? else {
        return None;
    };
    Chart::from_png(state.editor.picture_resource(id)?.data.as_slice()).map(|_| id.clone())
}
pub(super) fn edit(ribbon: &Ribbon, id: NodeId) -> Result<(), String> {
    let Some(chart) = ribbon
        .state
        .borrow()
        .editor
        .picture_resource(&id)
        .and_then(|r| Chart::from_png(r.data.as_slice()))
    else {
        return Ok(());
    };
    run(ribbon, Some((id, chart)))
}

fn run(ribbon: &Ribbon, original: Option<(NodeId, Chart)>) -> Result<(), String> {
    let initial = original
        .as_ref()
        .map(|(_, c)| c.clone())
        .unwrap_or_else(|| examples::sample(0, Kind::Column, 0));
    let wizard = Wizard::new(ribbon, initial, original.is_some());
    wizard.bind();
    wizard.load_table();
    wizard.show_step(if original.is_some() { DATA } else { NEW });
    crate::placement::centre(&wizard.dialog);
    let accepted = wizard.dialog.show_modal() == ID_OK;
    wizard.dialog.destroy();
    ribbon.focus_document();
    if !accepted {
        return Ok(());
    }
    let draft = wizard.draft.borrow();
    if original.as_ref().is_some_and(|(_, c)| *c == *draft) {
        return Ok(());
    }
    let scene = wizard.scene.borrow();
    let tree = scene.as_ref().ok_or("Unable to draw chart")?;
    let (w, h) = (plot::WIDTH * 3, plot::HEIGHT * 3);
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or("Unable to draw chart")?;
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(3., 3.),
        &mut pix.as_mut(),
    );
    let frame = image::RgbaImage::from_raw(w, h, pix.take()).ok_or("Unable to draw chart")?;
    if let Some((id, _)) = original {
        ribbon.edit(|editor| editor.update_chart(&id, &draft, &frame))
    } else {
        let data = draft.encode_frame(&frame)?;
        ribbon.edit(|editor| {
            let width = editor
                .section_properties_at_caret()
                .map(|p| p.text_width_mm())
                .unwrap_or(130.)
                .clamp(1., 150.);
            editor.insert_inline_image(
                "image/png".into(),
                Some("chart.png".into()),
                data,
                width,
                width * h as f32 / w as f32,
                Some(text("Chart")),
            )
        })
    }
}

struct Wizard {
    dialog: Dialog,
    pages: [ScrolledWindow; 3],
    steps: [Button; 3],
    page: Cell<usize>,
    editing: bool,
    keep_data: Cell<bool>,
    draft: RefCell<Chart>,
    initial: Chart,
    options: resvg::usvg::Options<'static>,
    scene: RefCell<Option<resvg::usvg::Tree>>,
    preview: Panel,
    message: StaticText,
    example: Choice,
    tiles: Vec<Button>,
    grid: Grid,
    actions: Vec<Button>,
    title: TextCtrl,
    subtitle: TextCtrl,
    palettes: Vec<Button>,
    color_heading: StaticText,
    colors: Vec<Button>,
    reset: Button,
    divider: Panel,
    checks: [CheckBox; 3],
    back: Button,
    next: Button,
    cancel: Button,
}
impl Wizard {
    fn new(ribbon: &Ribbon, initial: Chart, editing: bool) -> Rc<Self> {
        let dialog = ui::window(
            &ribbon.ui.main_frame,
            if editing {
                "Edit chart"
            } else {
                "Insert chart"
            },
        );
        let p = theme::palette();
        dialog.set_background_color(theme::wx(p.edge));
        p.label(&dialog);
        let area =
            wxdragon::display::Display::from_window(&ribbon.ui.main_frame).map(|d| d.client_area());
        let (w, h) = area
            .map(|a| {
                let scale = dialog.from_dip_int(100).max(1);
                (
                    (a.width * 100 / scale - 24).clamp(720, 1140),
                    (a.height * 100 / scale - 24).clamp(390, 722),
                )
            })
            .unwrap_or((1000, 630));
        dialog.set_client_size(dialog.from_dip(Size::new(w, h)));
        let head = (h / 9).clamp(54, 75);
        let foot = (h / 9).clamp(52, 74);
        let body = h - head - foot;
        let steps = controls::header(dialog, w, head, editing);
        let pages = std::array::from_fn(|_| {
            let page = ScrolledWindow::builder(&dialog)
                .with_style(ScrolledWindowStyle::VScroll)
                .build();
            p.surface(&page);
            at(&page, 1, head, SIDE - 1, body);
            page
        });
        let gallery = pages[NEW];
        caption(&gallery, "Chart type", 26, 24, FIELD_WIDTH, true);
        ui::label(
            &gallery,
            "Select a chart to preview an example.",
            (26, 57, FIELD_WIDTH, 32),
            10,
            false,
        );
        let tiles = (0..TYPES.len())
            .map(|i| {
                controls::button(
                    &gallery,
                    (
                        26 + (i % 3) as i32 * 117,
                        92 + (i / 3) as i32 * 122,
                        107,
                        111,
                    ),
                )
            })
            .collect();
        let hint = caption(
            &gallery,
            "Change the sample values in Data, then customize colors in Design.",
            26,
            468,
            FIELD_WIDTH,
            false,
        );
        hint.wrap(gallery.from_dip_int(FIELD_WIDTH));
        hint.set_foreground_color(theme::wx(ui::muted()));
        at(&hint, 26, 468, FIELD_WIDTH, 70);
        let data = pages[DATA];
        caption(&data, "Edit data", 26, 24, FIELD_WIDTH, true);
        let help = caption(
            &data,
            "Edit the first row to rename fields. Paste a spreadsheet with its column headings.",
            26,
            55,
            FIELD_WIDTH,
            false,
        );
        help.wrap(data.from_dip_int(FIELD_WIDTH));
        help.set_foreground_color(theme::wx(ui::muted()));
        at(&help, 26, 55, FIELD_WIDTH, 60);
        let grid = Grid::builder(&data).with_rows(2).with_cols(2).build();
        at(&grid, 26, 119, FIELD_WIDTH, 274);
        grid.set_name("chart_data");
        grid.hide_col_labels();
        grid.hide_row_labels();
        grid.set_default_row_size(data.from_dip_int(32), true);
        grid.set_default_cell_background_colour(&theme::wx(p.surface));
        grid.set_default_cell_text_colour(&theme::wx(p.ink));
        grid.set_grid_line_colour(&theme::wx(p.edge));
        let actions = [
            "Add row",
            "Remove row",
            "Add field",
            "Remove field",
            "Paste data",
            "Reset data",
        ]
        .iter()
        .enumerate()
        .map(|(i, key)| {
            ui::action(
                &data,
                key,
                ui::Kind::Outline,
                "",
                (
                    26 + 175 * (i % 2) as i32,
                    406 + 41 * (i / 2) as i32,
                    166,
                    35,
                ),
            )
        })
        .collect();
        let design = pages[DESIGN];
        caption(&design, "Chart design", 26, 26, FIELD_WIDTH, true);
        let field = |key: &str, y| {
            caption(&design, key, 26, y, FIELD_WIDTH, false);
            ui::field(&design, key, 26, y + 23, FIELD_WIDTH, false)
        };
        let title = field("Title", 65);
        let subtitle = field("Subtitle", 141);
        crate::gtk_native::style_manager(&dialog, &title, "", ui::accent());
        caption(&design, "Color palette", 26, 217, FIELD_WIDTH, false);
        let palettes = (0..PRESETS.len())
            .map(|i| {
                controls::button(
                    &design,
                    (
                        26 + 175 * (i % 2) as i32,
                        239 + 40 * (i / 2) as i32,
                        166,
                        34,
                    ),
                )
            })
            .collect();
        let color_heading = caption(&design, "Series colors", 26, 368, 177, false);
        let reset = ui::action(
            &design,
            "Reset colors",
            ui::Kind::Plain,
            ui::RESET,
            (201, 361, 166, 31),
        );
        let divider = ui::panel(&design, (26, 444, FIELD_WIDTH, 1), p.edge);
        let checks = std::array::from_fn(|i| {
            let b = CheckBox::builder(&design)
                .with_label(&text(["Legend", "Data labels", "Gridlines"][i]))
                .build();
            p.label(&b);
            b
        });
        let colors = (0..MAX_ROWS)
            .map(|i| {
                controls::button(
                    &design,
                    (
                        26 + 116 * (i % 3) as i32,
                        392 + 41 * (i / 3) as i32,
                        109,
                        35,
                    ),
                )
            })
            .collect();
        let rw = w - SIDE - 2;
        let right = ui::panel(&dialog, (SIDE + 1, head, rw, body), ui::wash());
        let pad = ((rw - 240) / 16).clamp(10, 30);
        let pick_w = if rw < 510 { 135 } else { 160 };
        let show_example = rw >= 510;
        let heading_w = rw - 2 * pad - pick_w - if show_example { 100 } else { 5 };
        ui::label(
            &right,
            "Live preview",
            (pad, 32, heading_w, 28),
            if rw < 450 { 10 } else { 12 },
            true,
        );
        if show_example {
            let key = text("Example");
            let len = right.get_text_extent(&key).width * 100 / right.from_dip_int(100) + 4;
            ui::label(
                &right,
                "Example",
                (rw - pad - pick_w - len - 12, 35, len, 24),
                10,
                false,
            );
        }
        let mut names = NAMES.map(text).to_vec();
        names.push(text(if editing {
            "Original chart"
        } else {
            "Custom data"
        }));
        let example = Choice::builder(&right).with_choices(names).build();
        at(&example, rw - pad - pick_w, 26, pick_w, 37);
        example.set_name(&text("Example"));
        p.surface(&example);
        example.set_selection(if editing { NAMES.len() as u32 } else { 0 });
        let card = ui::panel(&right, (pad, 81, rw - 2 * pad, body - 81 - pad), [255; 3]);
        card.set_background_style(BackgroundStyle::Paint);
        card.on_paint(move |_| {
            let dc = AutoBufferedPaintDC::new(&card);
            dc.set_background(theme::wx(ui::wash()));
            dc.clear();
            let size = card.get_client_size();
            dc.set_brush(theme::wx([255; 3]), BrushStyle::Solid);
            dc.set_pen(theme::wx(p.edge), card.from_dip_int(1), PenStyle::Solid);
            dc.draw_rounded_rectangle(
                0,
                0,
                size.width - 1,
                size.height - 1,
                card.from_dip_int(10) as f64,
            );
        });
        let preview = Panel::builder(&card).build();
        preview.set_background_style(BackgroundStyle::Paint);
        at(&preview, 5, 5, rw - 2 * pad - 10, body - 91 - pad);
        let footer = ui::panel(&dialog, (1, h - foot + 1, w - 2, foot - 2), p.surface);
        footer.set_background_style(BackgroundStyle::Paint);
        footer.on_paint(move |_| ui::paint_band(footer, &AutoBufferedPaintDC::new(&footer), false));
        let y = (foot - 40) / 2;
        let cancel = ui::action(&footer, "Cancel", ui::Kind::Done, "", (26, y, 98, 38));
        // Reserve the widest action across steps so navigation stays in place.
        let finish = if editing { "Apply" } else { "Insert chart" };
        let scale = footer.from_dip_int(100);
        let action_width = ["Next", finish]
            .into_iter()
            .map(|key| footer.get_text_extent(&text(key)).width * 100 / scale + 42)
            .fold(142, i32::max);
        let next_x = w - 28 - action_width;
        let back = ui::action(&footer, "Back", ui::Kind::Plain, "", (next_x - 98, y, 90, 38));
        let next = ui::action(
            &footer,
            "Next",
            ui::Kind::Primary,
            "",
            (next_x, y, action_width, 38),
        );
        let message = caption(&footer, "", 141, 5, next_x - 250, false);
        message.set_foreground_color(theme::wx(if p.dark() {
            [255, 167, 132]
        } else {
            [169, 60, 29]
        }));
        let mut options = resvg::usvg::Options::default();
        // Share the bundled font data across chart dialogs.
        use resvg::usvg::fontdb::{Database, Source};
        use std::sync::{Arc, OnceLock};
        static CHART_FONTS: OnceLock<Arc<Database>> = OnceLock::new();
        options.fontdb = CHART_FONTS
            .get_or_init(|| {
                let mut db = Database::new();
                for bytes in typography::BUNDLED_FONTS
                    .iter()
                    .copied()
                    .chain(typst_assets::fonts())
                {
                    db.load_font_source(Source::Binary(Arc::new(bytes)));
                }
                Arc::new(db)
            })
            .clone();
        for page in pages {
            Self::scroll(page, 540)
        }
        Rc::new(Self {
            dialog,
            pages,
            steps,
            page: Cell::new(0),
            editing,
            keep_data: Cell::new(editing),
            draft: RefCell::new(initial.clone()),
            initial,
            options,
            scene: RefCell::new(None),
            preview,
            message,
            example,
            tiles,
            grid,
            actions,
            title,
            subtitle,
            palettes,
            color_heading,
            colors,
            reset,
            divider,
            checks,
            back,
            next,
            cancel,
        })
    }
    fn scroll(page: ScrolledWindow, height: i32) {
        let step = page.from_dip_int(12);
        page.set_scrollbars(ScrollBarConfig {
            pixels_per_unit_x: 0,
            pixels_per_unit_y: step,
            no_units_x: 0,
            no_units_y: (height + 11) / 12,
            x_pos: 0,
            y_pos: 0,
            no_refresh: false,
        });
    }
    fn load_table(&self) {
        let c = self.draft.borrow();
        let g = self.grid;
        let (n, m) = (c.cells.len() as i32, c.cells[0].len() as i32);
        g.begin_batch();
        let (dr, dc) = (n - g.get_number_rows(), m - g.get_number_cols());
        if dr > 0 {
            g.append_rows(dr, true);
        } else if dr < 0 {
            g.delete_rows(n, -dr, true);
        }
        if dc > 0 {
            g.append_cols(dc, true);
        } else if dc < 0 {
            g.delete_cols(m, -dc, true);
        }
        let p = theme::palette();
        for j in 0..m {
            g.set_col_size(
                j,
                self.dialog.from_dip_int(((FIELD_WIDTH - 20) / m).max(83)),
            );
            g.set_cell_background_colour(0, j, &theme::wx(mix(p.surface, ui::accent(), 0.12)));
        }
        for (i, row) in c.cells.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                g.set_cell_value(i as i32, j as i32, v);
            }
        }
        g.end_batch();
        self.title.change_value(&c.title);
        self.subtitle.change_value(&c.subtitle);
        for (b, v) in self.checks.iter().zip([c.legend, c.labels, c.grid]) {
            b.set_value(v)
        }
        self.actions[0].enable(n <= MAX_ROWS as i32);
        self.actions[1].enable(n > 2);
        self.actions[2].enable(m <= MAX_SERIES as i32);
        self.actions[3].enable(m > 2);
    }
    fn commit_cell(&self) {
        if self.grid.is_cell_edit_control_enabled() {
            self.grid.save_edit_control_value();
            self.grid.disable_cell_edit_control();
        }
    }
    fn error(&self, error: &str) {
        self.message.set_label(&text(error));
        let w = self.back.get_position().x
            - self.message.get_position().x
            - self.dialog.from_dip_int(11);
        self.message.wrap(w);
        self.message
            .set_size(Size::new(w, self.dialog.from_dip_int(52)));
    }
    fn redraw(&self) {
        let chart = self.draft.borrow();
        let scene = plot::scene(&chart).and_then(|svg| {
            resvg::usvg::Tree::from_str(&svg, &self.options).map_err(|_| "Unable to draw chart")
        });
        let valid = scene.is_ok();
        self.error(scene.as_ref().err().copied().unwrap_or(
            if chart.kind.slices() && chart.cells[0].len() > 2 {
                "Slices use the first value column."
            } else {
                ""
            },
        ));
        self.next.enable(valid || self.page.get() == NEW);
        self.steps[DESIGN].enable(valid);
        self.scene.replace(scene.ok());
        self.preview.refresh(false, None);
    }
    fn paint(&self) {
        let dc = AutoBufferedPaintDC::new(&self.preview);
        let size = self.preview.get_client_size();
        let Some((mut pix, canvas)) =
            crate::crisp::Canvas::new(&self.preview, size.width, size.height)
        else {
            return;
        };
        pix.fill(tiny_skia::Color::WHITE);
        if let Some(tree) = self.scene.borrow().as_ref() {
            let (w, h) = (pix.width() as f32, pix.height() as f32);
            let scale = (w / plot::WIDTH as f32).min(h / plot::HEIGHT as f32);
            let t = tiny_skia::Transform::from_scale(scale, scale).post_translate(
                (w - plot::WIDTH as f32 * scale) / 2.,
                (h - plot::HEIGHT as f32 * scale) / 2.,
            );
            resvg::render(tree, t, &mut pix.as_mut());
        }
        canvas.present(&dc, &pix, 0, 0)
    }
    fn show_step(&self, page: usize) {
        self.commit_cell();
        if page == DESIGN && self.draft.borrow().values().is_err() {
            self.redraw();
            return;
        }
        self.page.set(page);
        for (i, b) in self.steps.iter().enumerate() {
            controls::step(*b, i, page);
            self.pages[i].show(i == page);
        }
        self.back.show(page > NEW);
        ui::update(
            self.next,
            if page != DESIGN {
                "Next"
            } else if self.editing {
                "Apply"
            } else {
                "Insert chart"
            },
            ui::Kind::Primary,
            "",
        );
        if page == NEW {
            for (i, b) in self.tiles.iter().enumerate() {
                controls::tile(*b, i, self.draft.borrow().kind == TYPES[i].0);
            }
        }
        if page == DESIGN {
            self.design(true)
        }
        self.redraw();
    }
    fn design(&self, layout: bool) {
        let c = self.draft.borrow();
        let slices = c.kind.slices();
        self.checks[2].show(!slices);
        self.color_heading.set_label(&text(if slices {
            "Slice colors"
        } else {
            "Series colors"
        }));
        for (i, b) in self.palettes.iter().enumerate() {
            controls::palette(*b, i, i == c.palette);
        }
        let names: Vec<_> = if slices {
            c.cells.iter().skip(1).map(|r| &r[0]).collect()
        } else {
            c.cells[0][1..].iter().collect()
        };
        for (i, b) in self.colors.iter().enumerate() {
            b.show(i < names.len());
            if let Some(name) = names.get(i) {
                controls::series(*b, name, c.color(i));
            }
        }
        let overrides = if slices {
            &c.slice_colors
        } else {
            &c.series_colors
        };
        self.reset.show(overrides.iter().any(Option::is_some));
        if layout {
            // Reset the scroll origin before moving controls below the series grid.
            Self::scroll(self.pages[DESIGN], 540);
            let mut y = 403 + 41 * names.len().div_ceil(3) as i32;
            at(&self.divider, 26, y, FIELD_WIDTH, 1);
            y += 12;
            let mut x = 26;
            for b in self.checks {
                let width = b.get_best_size().width * 100 / b.from_dip_int(100) + 14;
                if x + width > 380 {
                    x = 26;
                    y += 30
                }
                at(&b, x, y, width, 28);
                x += width;
            }
            Self::scroll(self.pages[DESIGN], y + 40);
        }
    }
    fn data_action(&self, index: usize) {
        self.commit_cell();
        let g = self.grid;
        let mut c = self.draft.borrow_mut();
        let mut row = g.get_grid_cursor_row().max(1) as usize;
        let mut col = g.get_grid_cursor_col().max(1) as usize;
        let n = c.cells.len();
        let m = c.cells[0].len();
        match index {
            0 if n <= MAX_ROWS => {
                row = n;
                let mut cells = vec!["0".to_string(); m];
                cells[0] = if c.kind == Kind::Scatter {
                    n.to_string()
                } else {
                    format!("{} {n}", text("Item"))
                };
                c.cells.push(cells)
            }
            1 if n > 2 && row < n => {
                c.cells.remove(row);
                if row <= c.slice_colors.len() {
                    c.slice_colors.remove(row - 1);
                }
            }
            2 if m <= MAX_SERIES => {
                col = m;
                c.cells[0].push(format!("{} {m}", text("Series")));
                for r in &mut c.cells[1..] {
                    r.push("0".into())
                }
            }
            3 if m > 2 && col < m => {
                for r in &mut c.cells {
                    r.remove(col);
                }
                if col <= c.series_colors.len() {
                    c.series_colors.remove(col - 1);
                }
            }
            4 => {
                let input = Clipboard::get().get_text().unwrap_or_default();
                let rows: Vec<Vec<_>> = input
                    .lines()
                    .take(MAX_ROWS + 2)
                    .map(|l| {
                        l.split('\t')
                            .take(MAX_SERIES + 2)
                            .map(|s| s.trim().to_owned())
                            .collect()
                    })
                    .collect();
                if !(2..=MAX_ROWS + 1).contains(&rows.len())
                    || !(2..=MAX_SERIES + 1).contains(&rows[0].len())
                    || rows.iter().any(|r| r.len() != rows[0].len())
                {
                    self.error("Paste a header and 1–32 rows of tab-separated values.");
                    return;
                }
                c.slice_colors.truncate(rows.len() - 1);
                c.series_colors.truncate(rows[0].len() - 1);
                c.cells = rows;
            }
            5 => {
                let example = self.example.get_selection().unwrap_or(0) as usize;
                c.cells = if example == NAMES.len() {
                    self.initial.cells.clone()
                } else {
                    examples::sample(example, c.kind, c.palette).cells
                };
                c.series_colors.clear();
                c.slice_colors.clear();
            }
            _ => return,
        }
        let target = (
            row.min(c.cells.len() - 1) as i32,
            col.min(c.cells[0].len() - 1) as i32,
        );
        drop(c);
        self.keep_data.set(true);
        self.load_table();
        self.redraw();
        g.go_to_cell(target.0, target.1);
    }
    fn choose_color(self: &Rc<Self>, i: usize) {
        let b = self.colors[i];
        let anchor = crate::gtk_native::to_screen(&b, wxdragon::geometry::Point::new(0, 0));
        let chart = self.draft.borrow();
        let name = if chart.kind.slices() {
            chart.cells[i + 1][0].clone()
        } else {
            chart.cells[0][i + 1].clone()
        };
        let selected = plot::hex(chart.color(i));
        drop(chart);
        let weak = Rc::downgrade(self);
        colour_menu::popup(
            &self.pages[DESIGN],
            anchor,
            Some(&selected),
            colour_menu::Palette::Chart(name),
            move |hex| {
                let Some(wizard) = weak.upgrade() else {
                    return Ok(());
                };
                let mut c = wizard.draft.borrow_mut();
                let colors = c.colors_mut();
                if colors.len() <= i {
                    colors.resize(i + 1, None)
                }
                colors[i] = hex
                    .as_deref()
                    .and_then(styles::hex_colour)
                    .map(|v| [v.r, v.g, v.b]);
                drop(c);
                wizard.keep_data.set(true);
                wizard.design(false);
                wizard.redraw();
                Ok(())
            },
        );
    }
    fn bind(self: &Rc<Self>) {
        let wizard = self.clone();
        self.preview.on_paint(move |_| wizard.paint());
        for (i, b) in self.steps.iter().enumerate() {
            let wizard = self.clone();
            b.on_click(move |_| wizard.show_step(i));
        }
        let wizard = self.clone();
        self.back
            .on_click(move |_| wizard.show_step(wizard.page.get().saturating_sub(1)));
        let wizard = self.clone();
        self.next.on_click(move |_| {
            if wizard.page.get() == DESIGN {
                if wizard.scene.borrow().is_some() {
                    wizard.dialog.end_modal(ID_OK)
                }
            } else {
                wizard.show_step(wizard.page.get() + 1)
            }
        });
        let window = self.dialog;
        self.cancel.on_click(move |_| window.end_modal(ID_CANCEL));
        window.set_escape_id(ID_CANCEL);
        for (b, (kind, _, example, pal)) in self.tiles.iter().zip(TYPES) {
            let wizard = self.clone();
            b.on_click(move |_| {
                if wizard.keep_data.get() {
                    wizard.draft.borrow_mut().kind = kind;
                } else {
                    wizard.draft.replace(examples::sample(example, kind, pal));
                    wizard.example.set_selection(example as u32);
                    wizard.load_table();
                }
                wizard.show_step(NEW)
            });
        }
        let wizard = self.clone();
        self.example.on_selection_changed(move |_| {
            wizard.commit_cell();
            let i = wizard.example.get_selection().unwrap_or(0) as usize;
            if i == NAMES.len() {
                if wizard.editing {
                    wizard.draft.replace(wizard.initial.clone());
                }
                wizard.keep_data.set(true);
            } else {
                let mut c = wizard.draft.borrow_mut();
                let rotation = c.rotation;
                let kind = if c.kind == Kind::Scatter && i != 4 {
                    Kind::Line
                } else {
                    c.kind
                };
                *c = examples::sample(i, kind, c.palette);
                c.rotation = rotation;
                wizard.keep_data.set(true);
            }
            wizard.load_table();
            wizard.show_step(wizard.page.get())
        });
        let wizard = self.clone();
        self.grid.on_cell_changed(move |e| {
            let (row, col) = (e.get_row(), e.get_col());
            if let Some(cell) = wizard
                .draft
                .borrow_mut()
                .cells
                .get_mut(row as usize)
                .and_then(|r| r.get_mut(col as usize))
            {
                *cell = wizard.grid.get_cell_value(row, col);
            }
            wizard.keep_data.set(true);
            wizard.redraw()
        });
        let wizard = self.clone();
        self.dialog.bind_internal(EventType::CHAR_HOOK, move |e| {
            if wizard.page.get() == DATA
                && e.control_down()
                && matches!(e.get_key_code(), Some(86 | 118))
                && Clipboard::get()
                    .get_text()
                    .is_some_and(|t| t.contains('\t'))
            {
                wizard.data_action(4);
                e.skip(false)
            } else {
                e.skip(true)
            }
        });
        for (i, b) in self.actions.iter().enumerate() {
            let wizard = self.clone();
            b.on_click(move |_| wizard.data_action(i));
        }
        for (i, b) in self.palettes.iter().enumerate() {
            let wizard = self.clone();
            b.on_click(move |_| {
                let mut c = wizard.draft.borrow_mut();
                c.palette = i;
                c.slice_colors.clear();
                c.series_colors.clear();
                drop(c);
                wizard.keep_data.set(true);
                wizard.design(false);
                wizard.redraw();
            });
        }
        for (i, b) in self.colors.iter().enumerate() {
            let wizard = self.clone();
            b.on_click(move |_| wizard.choose_color(i));
        }
        let wizard = self.clone();
        self.reset.on_click(move |_| {
            wizard.draft.borrow_mut().colors_mut().clear();
            wizard.design(false);
            wizard.redraw();
        });
        for b in self.checks {
            let wizard = self.clone();
            b.on_toggled(move |_| {
                let mut c = wizard.draft.borrow_mut();
                c.legend = wizard.checks[0].get_value();
                c.labels = wizard.checks[1].get_value();
                c.grid = wizard.checks[2].get_value();
                drop(c);
                wizard.keep_data.set(true);
                wizard.redraw();
            });
        }
        for f in [self.title, self.subtitle] {
            let wizard = self.clone();
            f.on_text_updated(move |_| {
                let mut c = wizard.draft.borrow_mut();
                c.title = wizard.title.get_value();
                c.subtitle = wizard.subtitle.get_value();
                drop(c);
                wizard.keep_data.set(true);
                wizard.redraw();
            });
        }
    }
}
