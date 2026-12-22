//! The object-selection dock shares the Styles pane's visual language, while
//! listing the whole document (including pages outside the paint window).
use super::*;
use render::{ObjectHitRegion, ObjectKind};
use std::collections::HashSet;
use wxdragon::{
    dc::AutoBufferedPaintDC,
    event::{ScrollEvents, window_events::WindowEvents},
    font::{Font, FontFamily, FontStyle, FontWeight},
    keycode::{WXK_DOWN, WXK_END, WXK_HOME, WXK_PAGEDOWN, WXK_PAGEUP, WXK_UP},
    sizers::{BoxSizer, Orientation, SizerFlag},
    widgets::{
        BitmapButton, ComboBox, StaticText,
        bitmap_button::BitmapButtonStyle, combobox::ComboBoxStyle,
        panel::{Panel, PanelStyle}, scrollbar::{ScrollBar, ScrollBarStyle},
    },
    window::BackgroundStyle, Bitmap, BrushStyle, DeviceContext, PenStyle,
};

const ROW_DIP: i32 = 30;
/// Shape parts are listed under their shape, indented by this much.
const PART_INDENT_DIP: i32 = 20;
const INSET_DIP: i32 = 4;
const FILTERS: [&str; 7] = ["All objects", "Shapes", "Pictures", "Equations", "Tables", "Text boxes", "Embedded objects"];
const ICONS: [&str; 6] = ["shapes", "picture", "equation", "table", "textbox", "package"];
const WHITE: Colour = Colour::rgb(255, 255, 255);
const INK: Colour = Colour::rgb(36, 48, 66);
const MUTED: Colour = Colour::rgb(107, 119, 138);

#[derive(Clone, PartialEq)]
struct Item {
    page: usize,
    region: ObjectHitRegion,
    kind: usize,
    name: String,
    page_label: String,
    /// A separately colourable part of the shape above it.
    part: Option<Part>,
}

#[derive(Clone, PartialEq)]
struct Part { index: usize, color: Option<[u8; 3]>, fill: bool }

pub(super) struct ObjectManager {
    panel: Panel,
    filter: ComboBox,
    list: Panel,
    scroll_bar: ScrollBar,
    items: RefCell<Vec<Item>>,
    visible: RefCell<Vec<usize>>,
    row: Cell<Option<usize>>,
    /// Rows of the other shapes and parts in a Shift+click selection.
    marked: RefCell<Vec<usize>>,
    hover: Cell<Option<usize>>,
    scroll: Cell<usize>,
    layout: RefCell<std::sync::Weak<VectorDocument>>,
    epoch: Cell<Option<u64>>,
    locale: Cell<Option<u8>>,
    title: StaticText,
    close_button: BitmapButton,
    font: Option<Font>,
}

/// The arrow tool owns panel visibility. Opening the dock does not activate
/// a separate window or transfer keyboard focus out of the document.
pub(super) fn sync(ribbon: &Ribbon) {
    let active = ribbon.graphical_editing() && {
        let state = ribbon.state.borrow();
        state.object_select_mode && !state.revisions.is_original()
    };
    let existing = ribbon.object_manager.borrow().clone();
    let manager = match (active, existing) {
        (false, None) => return,
        (_, Some(manager)) => manager,
        (true, None) => {
            let Some(manager) = ObjectManager::new(ribbon) else { return; };
            ribbon.object_manager.replace(Some(manager.clone()));
            manager
        }
    };
    if manager.panel.is_shown() != active {
        manager.panel.show(active);
        ribbon.ui.body_panel.layout();
    }
    if active { manager.sync_selection(ribbon); }
}

fn close(ribbon: &Ribbon) {
    objects_ui::set_selection_mode(&mut ribbon.state.borrow_mut(), false);
    sync(ribbon);
    ribbon.focus_document();
}

fn bind_escape(control: &impl WindowEvents, ribbon: &Ribbon) {
    let owner = ribbon.owner.clone();
    control.on_key_down(move |event| {
        if let WindowEventData::Keyboard(key) = &event && key.get_key_code() == Some(WXK_ESCAPE) {
            if let Some(ribbon) = owner.upgrade() { close(&ribbon); }
            event.skip(false);
        } else { event.skip(true); }
    });
}

impl ObjectManager {
    fn new(ribbon: &Ribbon) -> Option<Rc<Self>> {
        let body = ribbon.ui.body_panel;
        let dock = body.get_sizer()?;
        let panel = Panel::builder(&body).with_style(PanelStyle::BorderSimple | PanelStyle::TabTraversal).build();
        panel.set_background_color(WHITE);
        let dip = |n| panel.from_dip_int(n);
        panel.set_min_size(Size::new(dip(280), -1));
        let root = BoxSizer::builder(Orientation::Vertical).build();
        let header = BoxSizer::builder(Orientation::Horizontal).build();
        let title = StaticText::builder(&panel).build();
        if let Some(font) = Font::new_with_details(11, FontFamily::Default as i32,
            FontStyle::Normal as i32, FontWeight::Bold as i32, false, "Segoe UI")
        {
            title.set_font(&font);
        }
        title.set_foreground_color(INK);
        let close_icon = art::bitmap_from_png(include_bytes!("../../assets/ribbon/x.png"), dip(18) as u32);
        let close_size = Size::new(dip(28), dip(28));
        let close_button = BitmapButton::builder(&panel).with_style(BitmapButtonStyle::BorderNone)
            .with_bitmap(close_icon).with_size(close_size).build();
        close_button.set_min_size(close_size);
        let filter = ComboBox::builder(&panel).with_style(ComboBoxStyle::ReadOnly).build();
        filter.set_min_size(Size::new(0, dip(28)));
        // wxWANTS_CHARS, like Styles, so Home/End and arrow keys reach the list.
        let list = Panel::builder(&panel).with_style(PanelStyle::from_bits_retain(0x0004_0000)).build();
        list.set_background_color(WHITE);
        list.set_background_style(BackgroundStyle::Paint);
        list.set_min_size(Size::new(0, dip(120)));
        let scroll_bar = ScrollBar::builder(&panel).with_style(ScrollBarStyle::Vertical).build();
        theme::palette().scroll_bar(&scroll_bar);
        scroll_bar.hide();
        let rows = BoxSizer::builder(Orientation::Horizontal).build();
        rows.add(&list, 1, SizerFlag::Expand, 0);
        rows.add(&scroll_bar, 0, SizerFlag::Expand, 0);
        let pad = dip(12);
        header.add(&title, 1, SizerFlag::AlignCenterVertical | SizerFlag::Right, pad);
        header.add(&close_button, 0, SizerFlag::AlignCenterVertical, 0);
        root.add_sizer(&header, 0, SizerFlag::All | SizerFlag::Expand, pad);
        root.add(&filter, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand, pad);
        root.add_spacer(dip(8));
        root.add_sizer(&rows, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right, pad);
        root.add_spacer(pad);
        panel.set_sizer(root, true);
        panel.hide();
        dock.add(&panel, 0, SizerFlag::Expand, 0);
        let font = Font::new_with_details(10, FontFamily::Default as i32,
            FontStyle::Normal as i32, FontWeight::Normal as i32, false, "Segoe UI");
        let manager = Rc::new(Self {
            panel, filter, list, scroll_bar, font, title, close_button,
            items: RefCell::new(Vec::new()), visible: RefCell::new(Vec::new()),
            row: Cell::new(None), marked: RefCell::new(Vec::new()), hover: Cell::new(None), scroll: Cell::new(0),
            layout: RefCell::new(std::sync::Weak::new()), epoch: Cell::new(None), locale: Cell::new(None),
        });
        manager.bind(ribbon);
        Some(manager)
    }

    fn bind(self: &Rc<Self>, ribbon: &Ribbon) {
        let weak = Rc::downgrade(self);
        self.list.on_paint(move |_| { if let Some(m) = weak.upgrade() { m.paint(); } });
        let weak = Rc::downgrade(self);
        self.list.on_size(move |event| {
            if let Some(m) = weak.upgrade() { m.set_scroll(m.scroll.get()); }
            event.skip(true);
        });
        let list = self.list;
        list.on_set_focus(move |event| { list.refresh(false, None); event.skip(true); });
        list.on_kill_focus(move |event| { list.refresh(false, None); event.skip(true); });

        let weak = Rc::downgrade(self);
        let owner = ribbon.owner.clone();
        list.on_mouse_left_down(move |event| {
            if let (Some(m), Some(r)) = (weak.upgrade(), owner.upgrade()) {
                if let Some(row) = bar_paint::position(&event).and_then(|(_, y)| m.row_at(y as i32)) {
                    m.pick_with(&r, row, wxdragon::utils::get_key_state(wxdragon::keycode::WXK_SHIFT));
                    list.set_focus();
                }
            }
            event.skip(false);
        });
        let weak = Rc::downgrade(self);
        list.on_mouse_motion(move |event| {
            if let Some(m) = weak.upgrade() {
                let next = bar_paint::position(&event).and_then(|(_, y)| m.row_at(y as i32));
                if m.hover.replace(next) != next { list.refresh(false, None); }
            }
            event.skip(true);
        });
        let weak = Rc::downgrade(self);
        list.on_mouse_leave(move |event| {
            if let Some(m) = weak.upgrade() && m.hover.take().is_some() { list.refresh(false, None); }
            event.skip(true);
        });
        let weak = Rc::downgrade(self);
        list.on_mouse_wheel(move |event| {
            if let (Some(m), Some(mouse)) = (weak.upgrade(), crate::mouse_data(&event)) {
                let skip = (3.0 * mouse.get_wheel_rotation() as f32 / mouse.get_wheel_delta().max(1) as f32).round() as isize;
                if skip != 0 { m.set_scroll(m.scroll.get().saturating_add_signed(-skip)); }
            }
            event.skip(false);
        });
        let weak = Rc::downgrade(self);
        let owner = ribbon.owner.clone();
        list.on_key_down(move |event| {
            let (Some(m), Some(r), WindowEventData::Keyboard(key)) = (weak.upgrade(), owner.upgrade(), &event) else { event.skip(true); return; };
            let current = m.row.get().unwrap_or(m.scroll.get());
            let last = m.visible.borrow().len().saturating_sub(1);
            let row = match key.get_key_code() {
                Some(WXK_ESCAPE) => { close(&r); event.skip(false); return; }
                Some(WXK_UP) => current.saturating_sub(1),
                Some(WXK_DOWN) => if m.row.get().is_some() { current.saturating_add(1) } else { current },
                Some(WXK_HOME) => 0,
                Some(WXK_END) => last,
                Some(WXK_PAGEUP) => current.saturating_sub(m.page_rows()),
                Some(WXK_PAGEDOWN) => current.saturating_add(m.page_rows()),
                _ => { event.skip(true); return; }
            };
            m.pick(&r, row.min(last));
            event.skip(false);
        });
        let bar = self.scroll_bar;
        let weak = Rc::downgrade(self);
        bar.on_thumb_track(move |event| { if let (Some(m), Some(at)) = (weak.upgrade(), event.get_position()) { m.set_scroll(at.max(0) as usize); } });
        let weak = Rc::downgrade(self);
        bar.on_thumb_release(move |event| { if let (Some(m), Some(at)) = (weak.upgrade(), event.get_position()) { m.set_scroll(at.max(0) as usize); } });
        for (up, page) in [(true, false), (false, false), (true, true), (false, true)] {
            let weak = Rc::downgrade(self);
            let step = move |_| if let Some(m) = weak.upgrade() {
                let amount = if page { m.page_rows() } else { 1 };
                let at = m.scroll.get();
                m.set_scroll(if up { at.saturating_sub(amount) } else { at.saturating_add(amount) });
            };
            match (up, page) {
                (true, false) => bar.on_scroll_lineup(step),
                (false, false) => bar.on_scroll_linedown(step),
                (true, true) => bar.on_scroll_pageup(step),
                (false, true) => bar.on_scroll_pagedown(step),
            };
        }
        let weak = Rc::downgrade(self);
        let owner = ribbon.owner.clone();
        self.filter.on_selection_changed(move |_| {
            if let (Some(m), Some(r)) = (weak.upgrade(), owner.upgrade()) {
                m.filter_rows();
                m.sync_selection(&r);
            }
        });
        let owner = ribbon.owner.clone();
        self.close_button.on_click(move |_| { if let Some(r) = owner.upgrade() { close(&r); } });
        bind_escape(&self.filter, ribbon);
        bind_escape(&self.close_button, ribbon);
    }

    fn sync_selection(&self, ribbon: &Ribbon) {
        let language = crate::i18n::language() as u8;
        let translated = self.locale.replace(Some(language)) != Some(language);
        if translated {
            self.title.set_label(&crate::i18n::text("Object Manager"));
            let close_label = crate::i18n::text("Close Object Manager");
            self.close_button.set_tooltip(&close_label);
            self.close_button.set_accessibility_label(&close_label);
            self.list.set_name(&crate::i18n::text("Objects"));
            self.filter.set_name(&crate::i18n::text("Objects to display"));
            let old = self.filter.get_selection().unwrap_or(0);
            self.filter.clear();
            for label in FILTERS { self.filter.append(&crate::i18n::text(label)); }
            self.filter.set_selection(old);
            self.panel.layout();
        }
        let state = ribbon.state.borrow();
        let current = state.display_generation == Some(state.layout_generation);
        let epoch = state.documents.epoch;
        let scene = Arc::downgrade(&state.vector_document);
        let changed_document = self.epoch.get() != Some(epoch);
        let changed = translated || changed_document || !self.layout.borrow().ptr_eq(&scene);
        let selected = objects_ui::selected_object_id(&state).cloned();
        let selected_part = selected.as_ref().and_then(|id| objects_ui::selected_shape_part(&state, id));
        let others: Vec<_> = objects_ui::shape_targets(&state).into_iter().skip(1).collect();
        let updated = (changed && (current || changed_document)).then(|| {
            if current { entries(&state) } else { Vec::new() }
        });
        drop(state);
        if let Some(items) = updated {
            self.epoch.set(Some(epoch));
            self.layout.replace(if current { scene } else { std::sync::Weak::new() });
            // A sparse paint refresh swaps the scene without changing its
            // object geometry. Keep the list's scroll position in that case.
            let needs_rows = translated || changed_document || *self.items.borrow() != items;
            if needs_rows {
                self.items.replace(items);
                self.filter_rows();
            }
        }
        let marked: Vec<usize> = {
            let items = self.items.borrow();
            self.visible.borrow().iter().enumerate().filter(|&(_, &index)| {
                let item = &items[index];
                others.iter().any(|target| objects_ui::object_id(&item.region) == Some(target.id.0.as_str())
                    && item.part.as_ref().map(|part| part.index) == target.part)
            }).map(|(row, _)| row).collect()
        };
        if *self.marked.borrow() != marked { self.marked.replace(marked); self.list.refresh(false, None); }
        if let Some(id) = selected.as_ref() {
            let items = self.items.borrow();
            let row = self.visible.borrow().iter().position(|&index| {
                objects_ui::object_id(&items[index].region) == Some(id.0.as_str())
                    && items[index].part.as_ref().map(|part| part.index) == selected_part
            });
            self.select_row(row);
        } else {
            self.select_row(None);
        }
    }

    fn filter_rows(&self) {
        let filter = self.filter.get_selection().and_then(|i| i.checked_sub(1)).map(|i| i as usize);
        self.visible.replace(self.items.borrow().iter().enumerate()
            .filter_map(|(i, item)| filter.is_none_or(|kind| item.kind == kind).then_some(i)).collect());
        self.hover.set(None);
        self.row.set(None);
        self.set_scroll(0);
    }

    fn item(&self, row: usize) -> Option<Item> {
        let index = *self.visible.borrow().get(row)?;
        self.items.borrow().get(index).cloned()
    }

    fn pick(&self, ribbon: &Ribbon, row: usize) { self.pick_with(ribbon, row, false); }

    /// Selects a row's object; with `add`, a shape or part row joins the
    /// selection instead (or leaves it, when already selected).
    fn pick_with(&self, ribbon: &Ribbon, row: usize, add: bool) {
        let Some(item) = self.item(row) else { return; };
        let mut state = ribbon.state.borrow_mut();
        if self.epoch.get() != Some(state.documents.epoch)
            || !self.layout.borrow().ptr_eq(&Arc::downgrade(&state.vector_document))
            || state.display_generation != Some(state.layout_generation) { return; }
        let result = if item.kind == 0 {
            objects_ui::select_shape_target(&mut state, item.page, &item.region, item.part.as_ref().map(|part| part.index), add)
        } else {
            objects_ui::select_region(&mut state, item.page, &item.region, true)
        };
        if let Err(error) = result { state.action_status = Some(error); return; }
        drop(state);
        // The next poll highlights every selected row; show this one now.
        self.select_row(Some(row));
        ribbon.ui.paper_canvas.refresh(false, None);
    }

    fn select_row(&self, row: Option<usize>) {
        if self.row.replace(row) != row {
            let top = self.scroll.get();
            let page = self.page_rows();
            let wanted = match row {
                Some(row) if row < top => row,
                Some(row) if row >= top + page => row + 1 - page,
                _ => top,
            };
            self.set_scroll(wanted);
        }
    }

    fn dip(&self, n: i32) -> i32 { self.list.from_dip_int(n).max(1) }

    fn page_rows(&self) -> usize {
        ((self.list.get_client_size().height - self.dip(INSET_DIP) * 2) / self.dip(ROW_DIP)).max(1) as usize
    }

    fn row_at(&self, y: i32) -> Option<usize> {
        let inset = self.dip(INSET_DIP);
        if y < inset || y >= self.list.get_client_size().height - inset { return None; }
        let row = self.scroll.get() + ((y - inset) / self.dip(ROW_DIP)) as usize;
        (row < self.visible.borrow().len()).then_some(row)
    }

    fn set_scroll(&self, at: usize) {
        let total = self.visible.borrow().len();
        let page = self.page_rows();
        let overflow = total > page;
        let at = at.min(total.saturating_sub(page));
        self.scroll.set(at);
        if self.scroll_bar.is_shown() != overflow {
            self.scroll_bar.show(overflow);
            self.panel.layout();
        }
        if overflow { self.scroll_bar.set_scrollbar(at as i32, page as i32, total as i32, page as i32, true); }
        self.list.refresh(false, None);
    }

    fn paint(&self) {
        let dc = AutoBufferedPaintDC::new(&self.list);
        let size = self.list.get_client_size();
        if size.width < 2 || size.height < 2 { return; }
        let dip = |n| self.dip(n);
        styles::paint_rounded_surface(&dc, &self.list, WHITE,
            if self.list.has_focus() { Colour::rgb(58, 104, 194) } else { Colour::rgb(223, 228, 236) }, 5);
        if let Some(font) = &self.font { dc.set_font(font); }
        let (h, inset, pad) = (dip(ROW_DIP), dip(INSET_DIP), dip(9));
        let width = size.width - 2 * inset;
        if width <= pad * 2 { return; }
        let right = inset + width - pad;
        dc.set_clipping_region(inset / 2, inset / 2, size.width - inset, size.height - inset);
        let visible = self.visible.borrow();
        let items = self.items.borrow();
        let start = self.scroll.get();
        if visible.is_empty() {
            let label = crate::i18n::text(if items.is_empty() { "No objects in this document." } else { "No objects match this filter." });
            dc.set_text_foreground(MUTED);
            dc.draw_text(&fit_text(&dc, &label, width - 2 * pad), inset + pad,
                inset + (h - dc.get_text_extent(&label).1) / 2);
        }
        let icons = ICONS.map(|name| {
            let side = dip(16) as u32;
            art::raster(name, side, side, false).and_then(|pixels| Bitmap::from_rgba(&pixels, side, side))
        });
        for (n, &index) in visible.iter().skip(start).take(self.page_rows() + 1).enumerate() {
            let row = &items[index];
            let y = inset + n as i32 * h;
            let selected = self.row.get() == Some(start + n) || self.marked.borrow().contains(&(start + n));
            if selected || self.hover.get() == Some(start + n) {
                let (fill, border) = if selected { (Colour::rgb(229, 237, 252), Colour::rgb(181, 200, 238)) }
                    else { (Colour::rgb(238, 242, 248), Colour::rgb(238, 242, 248)) };
                dc.set_brush(fill, BrushStyle::Solid);
                dc.set_pen(border, dip(1), PenStyle::Solid);
                dc.draw_rounded_rectangle(inset, y + 1, width, h - 2, dip(5) as f64);
            }
            let indent = if row.part.is_some() { dip(PART_INDENT_DIP) } else { 0 };
            if let Some(part) = &row.part {
                // A swatch of the part's own colour: a filled square for an
                // area, a bar for a line, and an empty box for no colour.
                let side = dip(12);
                let (x, top) = (inset + pad + indent + dip(2), y + (h - side) / 2);
                let border = Colour::rgb(150, 160, 176);
                match (part.color, part.fill) {
                    (Some([r, g, b]), true) => {
                        dc.set_brush(Colour::rgb(r, g, b), BrushStyle::Solid);
                        dc.set_pen(border, dip(1), PenStyle::Solid);
                        dc.draw_rounded_rectangle(x, top, side, side, dip(2) as f64);
                    }
                    (Some([r, g, b]), false) => {
                        dc.set_brush(Colour::rgb(r, g, b), BrushStyle::Solid);
                        dc.set_pen(Colour::rgb(r, g, b), dip(1), PenStyle::Solid);
                        dc.draw_rectangle(x, top + side / 2 - dip(2), side, dip(3));
                    }
                    (None, _) => {
                        dc.set_brush(WHITE, BrushStyle::Solid);
                        dc.set_pen(border, dip(1), PenStyle::Solid);
                        dc.draw_rounded_rectangle(x, top, side, side, dip(2) as f64);
                        dc.draw_line(x + 1, top + side - 1, x + side - 1, top + 1);
                    }
                }
            } else if let Some(icon) = &icons[row.kind] {
                dc.draw_bitmap(icon, inset + pad, y + (h - dip(16)) / 2, true);
            }
            let (page_width, th) = dc.get_text_extent(&row.page_label);
            let th = if row.page_label.is_empty() { dc.get_text_extent(&row.name).1 } else { th };
            let left = inset + pad + indent + dip(23);
            let label = fit_text(&dc, &row.name, right - page_width - dip(9) - left);
            dc.set_text_foreground(INK);
            dc.draw_text(&label, left, y + (h - th) / 2);
            dc.set_text_foreground(if selected { Colour::rgb(29, 61, 120) } else { MUTED });
            dc.draw_text(&row.page_label, right - page_width, y + (h - th) / 2);
        }
        dc.destroy_clipping_region();
    }
}

fn fit_text(dc: &impl DeviceContext, text: &str, width: i32) -> String {
    if width <= 0 { return String::new(); }
    if dc.get_text_extent(text).0 <= width { return text.to_owned(); }
    let ends: Vec<_> = text.char_indices().map(|(index, _)| index).collect();
    let cut = ends.partition_point(|&end| dc.get_text_extent(&format!("{}…", &text[..end])).0 <= width);
    cut.checked_sub(1).map_or_else(String::new, |i| format!("{}…", text[..ends[i]].trim_end()))
}

fn entries(state: &CanvasState) -> Vec<Item> {
    let mut seen = HashSet::new();
    let mut counts = [0u32; 6];
    let mut items = Vec::new();
    for (page, scene) in state.vector_document.pages.iter().enumerate() {
        let mut regions: Vec<_> = scene.object_regions.iter().filter(|r| objects_ui::object_id(r).is_some()).collect();
        regions.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y).then_with(|| a.rect.x.total_cmp(&b.rect.x)));
        let page_label = crate::i18n::text("Page {page}").replace("{page}", &(page + 1).to_string());
        for region in regions {
            let Some(id) = objects_ui::object_id(region) else { continue; };
            if !seen.insert(id) { continue; }
            let mut shape_parts = None;
            let (kind, idx, name) = match region.kind {
                ObjectKind::Picture { .. } => {
                    let id = NodeId::from(id);
                    let resource = state.editor.picture_resource(&id);
                    let shape = resource.and_then(|r| render::shape_bitmap::picture_shape(r.original_name.as_deref(), &r.data));
                    if let Some(shape) = shape {
                        let name = picture_shapes::name(&shape.preset);
                        shape_parts = Some(shape);
                        ("Shape", 0, name)
                    } else {
                        let name = resource.and_then(|r| r.original_name.as_deref())
                            .and_then(|n| n.rsplit(['/', '\\']).next()).filter(|n| !n.is_empty()).map(|n| n.replace(['\n','\r','\t'], " "));
                        ("Picture", 1, name)
                    }
                }
                ObjectKind::Equation { .. } => ("Equation", 2, None),
                ObjectKind::TableCell(_) => ("Table", 3, None),
                ObjectKind::TextBox { .. } => ("Text box", 4, None),
                ObjectKind::EmbeddedObject { .. } => ("Embedded object", 5, None),
                _ => continue,
            };
            counts[idx] += 1;
            let name = match name {
                Some(name) if idx == 0 => format!("{name} {}", counts[idx]),
                Some(name) => name,
                None => format!("{} {}", crate::i18n::text(kind), counts[idx]),
            };
            items.push(Item { page, region: region.clone(), kind: idx, name, page_label: page_label.clone(), part: None });
            // Each part follows its shape, numbered separately for areas and lines.
            if let Some(shape) = shape_parts {
                let (mut areas, mut lines) = (0, 0);
                for (index, fill) in picture_shapes::parts(&shape).into_iter().enumerate() {
                    let (label, number) = if fill { areas += 1; ("Part {n}", areas) } else { lines += 1; ("Line {n}", lines) };
                    items.push(Item {
                        page, region: region.clone(), kind: idx, page_label: String::new(),
                        name: crate::i18n::text(label).replace("{n}", &number.to_string()),
                        part: Some(Part { index, fill, color: picture_shapes::part_color(&shape, Some(index), fill) }),
                    });
                }
            }
        }
    }
    items
}
