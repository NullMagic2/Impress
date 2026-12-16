//! Shape insertion, crop presets, and editable shape appearance.
use super::*;
use editor::ShapeAppearance;
use wxdragon::event::{EventType, WxEvtHandler};
use wxdragon::geometry::Point;
use wxdragon::syssettings::{SystemColour, SystemSettings};
use wxdragon::widgets::{StaticText, BitmapButton};
use wxdragon::{
    bitmap_bundle::BitmapBundle,
    dialogs::{DialogBuilder, DialogStyle},
    id::ID_CANCEL,
    sizers::{BoxSizer, FlexGridSizer, Orientation, SizerFlag},
    widgets::{
        bitmaptogglebutton::BitmapToggleButton,
        combobox::ComboBoxStyle,
        scrolled_window::{ScrollBarConfig, ScrolledWindow, ScrolledWindowStyle},
    },
    window::WxWidget,
    Bitmap,
};
#[path = "picture_shape_choices.rs"]
mod choices;
#[path = "picture_shape_icons.rs"]
mod icons;

/// Fixed initial gallery dimensions, in logical display pixels.
const WIDTH_DIP: i32 = 430;
const HEIGHT_DIP: i32 = 390;
const GAP_DIP: i32 = 8;
const BUTTON_SIZE_DIP: i32 = 42;
const GRID_COLUMNS: i32 = 8;
const SCROLL_STEP_DIP: i32 = 16;
/// Shape previews reserve space for their outlines.
const PREVIEW_SIZE_DIP: i32 = 30;
/// The first raster defines the logical size; larger rasters retain detail at high DPI.
const PREVIEW_SCALES: [u32; 3] = [1, 2, 3];
const PREVIEW_INSET_DIP: f32 = 2.0;
const PREVIEW_FILL_RGB: (u8, u8, u8) = (255, 255, 255);
const PREVIEW_LINE_RGB: (u8, u8, u8) = (77, 77, 77);
const SHAPE_SIDE: u32 = 512;
const SHAPE_INSET: f32 = 3.0;
const LINE_GROUP: &str = "Lines and connectors";
const GROUPS: [&str; 9] = [
    "Rectangles",
    LINE_GROUP,
    "Basic shapes",
    "Block arrows",
    "Equation shapes",
    "Flowchart",
    "Stars and banners",
    "Callouts",
    "Action buttons",
];
struct Choice {
    preset: &'static str,
    label: &'static str,
    group: &'static str,
}

pub(super) fn show(ribbon: &Ribbon) {
    let (picture, current) = {
        let state = ribbon.state.borrow();
        let Some(objects_ui::SelectedObject::Picture(id)) = &state.selected_object else {
            return;
        };
        (
            id.clone(),
            state.editor.picture_shape(id).cloned().unwrap_or_default(),
        )
    };
    if let Some(choice) = choose(ribbon, "Crop to Shape", &current) {
        let shape = model::ImageShape { preset: choice.preset.into(), adjustments: Default::default() };
        if let Err(error) = ribbon.edit(|editor| editor.set_picture_shape(&picture, shape)) {
            ribbon.state.borrow_mut().action_status = Some(error);
        }
    }
}

pub(super) fn show_insert(ribbon: &Ribbon) {
    let anchor = ribbon.ui.shapes_button;
    let dip = |value| anchor.from_dip_int(value);
    let size = Size::new(dip(WIDTH_DIP), dip(290));
    let popup = dropdown::create(&ribbon.ui.main_frame, "Shapes", size);
    let scroll = ScrolledWindow::builder(&popup)
        .with_pos(dropdown::origin(&popup))
        .with_size(size)
        .with_style(ScrolledWindowStyle::VScroll)
        .build();
    scroll.set_name("shapes_gallery");
    scroll.set_background_color(SystemSettings::get_colour(SystemColour::Window));
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let mut first = None;
    let mut height = 0;
    for group in GROUPS {
        let heading = StaticText::builder(&scroll).with_label(&crate::i18n::text(group)).build();
        heading.set_foreground_color(SystemSettings::get_colour(SystemColour::WindowText));
        let grid = FlexGridSizer::builder(0, GRID_COLUMNS)
            .with_gap(Size::new(dip(GAP_DIP), dip(GAP_DIP))).build();
        let mut count = 0;
        for choice in choices::CHOICES.iter().filter(|choice| choice.group == group) {
            let Some(bitmap) = preview_for(choice.preset, &scroll) else { continue; };
            let button = BitmapButton::builder(&scroll)
                .with_bitmap(Some(bitmap))
                .with_size(Size::new(dip(BUTTON_SIZE_DIP), dip(BUTTON_SIZE_DIP))).build();
            let label = crate::i18n::text(choice.label);
            button.set_accessibility_label(&label);
            button.set_tooltip(&label);
            button.set_name(&format!("insert_shape_{}", choice.preset));
            let weak = ribbon.owner.clone();
            button.on_click(move |_| {
                let Some(ribbon) = weak.upgrade() else { return; };
                dropdown::dismiss(popup);
                if let Err(error) = insert(&ribbon, choice) {
                    ribbon.state.borrow_mut().action_status = Some(error);
                }
            });
            first.get_or_insert(button);
            grid.add(&button, 0, SizerFlag::empty(), 0);
            count += 1;
        }
        if count > 0 {
            root.add(&heading, 0, SizerFlag::Top | SizerFlag::Left, dip(GAP_DIP));
            root.add_sizer(&grid, 0, SizerFlag::All, dip(GAP_DIP));
            let rows = (count + GRID_COLUMNS - 1) / GRID_COLUMNS;
            height += heading.get_best_size().height + dip((rows + 2) * GAP_DIP + rows * BUTTON_SIZE_DIP);
        }
    }
    scroll.set_sizer(root, true);
    let step = dip(SCROLL_STEP_DIP).max(1);
    scroll.set_scrollbars(ScrollBarConfig {
        pixels_per_unit_x: 0,
        pixels_per_unit_y: step,
        no_units_x: 0,
        no_units_y: (height + step - 1) / step,
        x_pos: 0,
        y_pos: 0,
        no_refresh: false,
    });
    popup.bind_internal(EventType::CHAR_HOOK, move |event| {
        if event.get_key_code() == Some(wxdragon::keycode::WXK_ESCAPE) {
            dropdown::dismiss(popup);
            anchor.set_focus();
        } else {
            event.skip(true);
        }
    });
    if let Some(first) = first {
        dropdown::show(popup, &anchor, &first);
    } else {
        dropdown::dismiss(popup);
    }
}

fn insert(ribbon: &Ribbon, choice: &Choice) -> Result<(), String> {
    let data = shape_png(&ShapeAppearance::new(choice.preset))?;
    ribbon.edit_canvas(|state| {
        let id = state.editor.insert_shape(data, crate::i18n::text(choice.label))?;
        state.selected_object = Some(objects_ui::SelectedObject::Picture(id));
        Ok(())
    })?;
    ribbon.focus_document();
    Ok(())
}

pub(super) fn name(preset: &str) -> Option<String> {
    choices::CHOICES.iter().find(|choice| choice.preset == preset)
        .map(|choice| crate::i18n::text(choice.label))
}

pub(crate) fn appearance(editor: &EditorState, id: &NodeId) -> Option<ShapeAppearance> {
    let resource = editor.picture_resource(id)?;
    if resource.media_type != "image/png" { return None; }
    let shape = render::shape_bitmap::picture_shape(resource.original_name.as_deref(), resource.data.as_slice())?;
    choices::CHOICES.iter().any(|choice| choice.preset == shape.preset).then_some(shape)
}

pub(super) fn part_color(shape: &ShapeAppearance, part: Option<usize>, fill: bool) -> Option<[u8; 3]> {
    let Some(part) = part else { return if fill { shape.fill } else { shape.outline }; };
    let geometry = render::picture_shapes::shape_elements(&shape.preset, 1.0)?;
    let path = geometry.get(part)?;
    if fill { shape.element_fill(part, path) } else { shape.element_outline(part, path) }
}

pub(super) fn part_has_fill(shape: &ShapeAppearance, part: usize) -> bool {
    render::picture_shapes::shape_elements(&shape.preset, 1.0)
        .is_some_and(|items| items.get(part).is_some_and(|item| item.fill))
}

pub(super) fn show_color(ribbon: &Ribbon, id: NodeId, screen: wxdragon::geometry::Rect, fill: bool, shape: &ShapeAppearance, part: Option<usize>) {
    let color = part_color(shape, part, fill);
    let preset = shape.preset.clone();
    // Shift+clicked shapes and parts change together with the selected one.
    let others: Vec<_> = objects_ui::shape_targets(&ribbon.state.borrow()).into_iter()
        .filter(|target| target.id != id || target.part != part).collect();
    let color = color.map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"));
    let weak = ribbon.owner.clone();
    colour_menu::popup(&ribbon.ui.main_frame, Point::new(screen.x, screen.y + screen.height), color.as_deref(), colour_menu::Palette::NoColor, move |value| {
        let Some(ribbon) = weak.upgrade() else { return Ok(()); };
        let color = value.as_deref().map(|value| {
            let color = styles::hex_colour(value).ok_or_else(|| crate::i18n::text("Invalid color"))?;
            Ok::<_, String>([color.r, color.g, color.b])
        }).transpose()?;
        let mut targets = vec![(id.clone(), part, Some(preset.clone()))];
        targets.extend(others.iter().map(|target| (target.id.clone(), target.part, None)));
        update_targets(&ribbon, &targets, |shape, part| set_color(shape, part, fill, color))
    });
}

/// Changes several shapes, or parts of shapes, as one edit (one undo step).
/// A target with a preset is changed only while it still has that preset.
pub(super) fn update_targets(ribbon: &Ribbon, targets: &[(NodeId, Option<usize>, Option<String>)],
    change: impl Fn(&mut ShapeAppearance, Option<usize>)) -> Result<(), String>
{
    ribbon.edit_without_focus(|editor| {
        let mut seen = std::collections::HashSet::new();
        let mut changes = Vec::new();
        for (id, _, _) in targets.iter().filter(|(id, _, _)| seen.insert(id.clone())) {
            let Some(before) = appearance(editor, id) else { continue; };
            let mut after = before.clone();
            for (_, part, preset) in targets.iter().filter(|(target, _, _)| target == id) {
                if preset.as_ref().is_none_or(|preset| *preset == after.preset) { change(&mut after, *part); }
            }
            if after != before { changes.push((id.clone(), shape_png(&after)?)); }
        }
        editor.update_shape_artworks(changes)
    })
}

fn set_color(shape: &mut ShapeAppearance, part: Option<usize>, fill: bool, color: Option<[u8; 3]>) {
    if let Some(part) = part {
        use render::shape_bitmap::ElementPaint;
        let mut colors = shape.element_colors(part);
        let value = color.map_or(ElementPaint::None, ElementPaint::Color);
        if fill { colors.fill = value; } else { colors.outline = value; }
        shape.set_element_colors(part, colors);
    } else if fill { shape.fill = color; } else { shape.outline = color; }
}

/// Pick the topmost painted component using the same path order, inset and
/// winding rule as the artwork. Empty fills remain selectable for recoloring.
pub(crate) fn part_at(shape: &ShapeAppearance, fx: f32, fy: f32, tolerance: f32) -> Option<usize> {
    use render::picture_shapes::{shape_elements, skia_path};
    use tiny_skia::{FillRule, Paint, Pixmap, Stroke, Transform};
    let side = SHAPE_SIDE as f32;
    let width = shape_outline::stroke_width(shape.weight);
    let inset = shape_inset(shape, width);
    let parts = shape_elements(&shape.preset, side - 2.0 * inset)?;
    if parts.len() < 2 { return None; }
    let (sin, cos) = shape.rotation.to_radians().sin_cos();
    let extent = (side * (sin.abs() + cos.abs())).round();
    let (dx, dy) = ((fx - 0.5) * extent, (fy - 0.5) * extent);
    let (x, y) = (cos * dx + sin * dy + side / 2.0 - inset, -sin * dx + cos * dy + side / 2.0 - inset);
    let mut pixel = Pixmap::new(1, 1)?;
    let paint = Paint::default();
    let transform = Transform::from_translate(0.5 - x, 0.5 - y);
    let stroke = Stroke { width: width.max(tolerance.clamp(2.0, 20.0)), ..Default::default() };
    for kind in [0, 1, 2] {
        for (index, item) in parts.iter().enumerate().rev() {
            let Some(path) = skia_path(&item.path) else { continue; };
            match kind {
                0 if !item.fill && item.stroke => pixel.stroke_path(&path, &paint, &stroke, transform, None),
                1 if item.fill && shape.element_fill(index, item).is_some() => pixel.fill_path(&path, &paint, FillRule::Winding, transform, None),
                2 if item.fill => pixel.fill_path(&path, &paint, FillRule::Winding, transform, None),
                _ => continue,
            }
            if pixel.pixels()[0].alpha() > 100 { return Some(index); }
            pixel.pixels_mut()[0] = tiny_skia::PremultipliedColorU8::TRANSPARENT;
        }
    }
    None
}

/// The separately selectable parts of a shape, as whether each one has a
/// fill. Shapes drawn as one part have none: the shape itself is the part.
pub(crate) fn parts(shape: &ShapeAppearance) -> Vec<bool> {
    render::picture_shapes::shape_elements(&shape.preset, 1.0)
        .filter(|items| items.len() >= 2)
        .map(|items| items.iter().map(|item| item.fill).collect())
        .unwrap_or_default()
}

/// The outline of one part as polylines in fractions of the picture frame,
/// matching the artwork's inset and rotation (the inverse of `part_at`).
pub(crate) fn part_outline(shape: &ShapeAppearance, index: usize) -> Option<Vec<Vec<(f32, f32)>>> {
    use render::{PathVerb, Point};
    const STEPS: usize = 12;
    let side = SHAPE_SIDE as f32;
    let width = shape_outline::stroke_width(shape.weight);
    let inset = shape_inset(shape, width);
    let parts = render::picture_shapes::shape_elements(&shape.preset, side - 2.0 * inset)?;
    if parts.len() < 2 { return None; }
    let part = parts.get(index)?;
    let (sin, cos) = shape.rotation.to_radians().sin_cos();
    let extent = (side * (sin.abs() + cos.abs())).round();
    let frame = |p: Point| {
        let (x, y) = (p.x + inset - side / 2.0, p.y + inset - side / 2.0);
        ((cos * x - sin * y) / extent + 0.5, (sin * x + cos * y) / extent + 0.5)
    };
    let mut lines: Vec<Vec<(f32, f32)>> = Vec::new();
    let (mut current, mut start) = (Point::new(0.0, 0.0), Point::new(0.0, 0.0));
    for verb in &part.path.verbs {
        let points: Vec<Point> = match *verb {
            PathVerb::MoveTo(p) => { current = p; start = p; lines.push(vec![frame(p)]); continue; }
            PathVerb::LineTo(p) => vec![p],
            PathVerb::Close => vec![start],
            PathVerb::QuadTo { ctrl, to } => (1..=STEPS).map(|i| {
                let t = i as f32 / STEPS as f32; let u = 1.0 - t;
                Point::new(u * u * current.x + 2.0 * u * t * ctrl.x + t * t * to.x,
                    u * u * current.y + 2.0 * u * t * ctrl.y + t * t * to.y)
            }).collect(),
            PathVerb::CubicTo { ctrl1, ctrl2, to } => (1..=STEPS).map(|i| {
                let t = i as f32 / STEPS as f32; let u = 1.0 - t;
                let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                Point::new(a * current.x + b * ctrl1.x + c * ctrl2.x + d * to.x,
                    a * current.y + b * ctrl1.y + c * ctrl2.y + d * to.y)
            }).collect(),
        };
        if let Some(&last) = points.last() { current = last; }
        if lines.is_empty() { lines.push(Vec::new()); }
        lines.last_mut()?.extend(points.into_iter().map(frame));
    }
    lines.retain(|line| line.len() >= 2);
    (!lines.is_empty()).then_some(lines)
}

pub(super) fn shape_inset(shape: &ShapeAppearance, width: f32) -> f32 {
    if shape.outline.is_some() || shape.elements.values().any(|element|
        matches!(element.outline, render::shape_bitmap::ElementPaint::Color(_)))
    {
        shape_outline::inset(shape, width).max(SHAPE_INSET)
    } else {
        SHAPE_INSET
    }
}

fn shape_png(shape: &ShapeAppearance) -> Result<Vec<u8>, String> {
    let width = shape_outline::stroke_width(shape.weight);
    let inset = shape_inset(shape, width);
    let pixmap = draw_shape(shape, SHAPE_SIDE, inset, width)
        .ok_or_else(|| crate::i18n::text("Unable to draw shape"))?;
    let frame = image::RgbaImage::from_raw(SHAPE_SIDE, SHAPE_SIDE, straight_rgba(&pixmap))
        .ok_or_else(|| crate::i18n::text("Unable to draw shape"))?;
    editor::encode_shape(shape, &frame)
}

fn choose(ribbon: &Ribbon, title: &str, current: &model::ImageShape) -> Option<&'static Choice> {
    let window = DialogBuilder::new(&ribbon.ui.main_frame, &crate::i18n::text(title))
        .with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
        .build();
    let dip = |value| window.from_dip_int(value);
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let groups: Vec<_> = GROUPS.into_iter().filter(|group| *group != LINE_GROUP).collect();
    let category = ComboBox::builder(&window)
        .with_style(ComboBoxStyle::ReadOnly)
        .with_choices(
            groups
                .iter()
                .map(|label| crate::i18n::text(label))
                .collect(),
        )
        .build();
    category.set_name("picture_crop_category");
    category.set_accessibility_label(&crate::i18n::text(title));
    let initial_group = choices::CHOICES
        .iter()
        .find(|choice| choice.preset == current.preset && render::picture_shapes::is_crop_shape(choice.preset))
        .and_then(|choice| groups.iter().position(|group| *group == choice.group))
        .unwrap_or_default();
    category.set_selection(initial_group as u32);
    root.add(
        &category,
        0,
        SizerFlag::All | SizerFlag::Expand,
        dip(GAP_DIP),
    );
    let selected = Rc::new(Cell::new(None));
    let mut pages = Vec::new();
    for (group_index, group) in groups.iter().enumerate() {
        let page = ScrolledWindow::builder(&window)
            .with_style(ScrolledWindowStyle::VScroll)
            .build();
        page.set_name(&format!("picture_crop_group_{group_index}"));
        let grid = FlexGridSizer::builder(0, GRID_COLUMNS)
            .with_gap(Size::new(dip(GAP_DIP), dip(GAP_DIP)))
            .build();
        let mut count = 0;
        for (index, choice) in choices::CHOICES
            .iter()
            .enumerate()
            .filter(|(_, choice)| choice.group == *group)
        {
            let Some(bitmap) = preview_for(choice.preset, &page) else {
                continue;
            };
            let button = BitmapToggleButton::builder(&page)
                .with_bitmap(Some(bitmap))
                .with_size(Size::new(dip(BUTTON_SIZE_DIP), dip(BUTTON_SIZE_DIP)))
                .build();
            crate::gtk_native::style_compact_bitmap_button(&button);
            let label = crate::i18n::text(choice.label);
            button.set_name(&format!("picture_crop_{}", choice.preset));
            button.set_accessibility_label(&label);
            button.set_tooltip(&label);
            button.set_value(choice.preset == current.preset);
            let selected = Rc::clone(&selected);
            button.on_toggle(move |_| {
                selected.set(Some(index));
                window.end_modal(ID_OK);
            });
            grid.add(&button, 0, SizerFlag::empty(), 0);
            count += 1;
        }
        page.set_sizer(grid, true);
        let rows = (count + GRID_COLUMNS - 1) / GRID_COLUMNS;
        let height = dip(rows * (BUTTON_SIZE_DIP + GAP_DIP));
        let step = dip(SCROLL_STEP_DIP).max(1);
        page.set_scrollbars(ScrollBarConfig {
            pixels_per_unit_x: 0,
            pixels_per_unit_y: step,
            no_units_x: 0,
            no_units_y: (height + step - 1) / step,
            x_pos: 0,
            y_pos: 0,
            no_refresh: false,
        });
        page.show(group_index == initial_group);
        root.add(
            &page,
            1,
            SizerFlag::Left | SizerFlag::Right | SizerFlag::Expand,
            dip(GAP_DIP),
        );
        pages.push(page);
    }
    let footer = BoxSizer::builder(Orientation::Horizontal).build();
    footer.add_stretch_spacer(1);
    let close = Button::builder(&window)
        .with_label(&crate::i18n::text("Close"))
        .build();
    close.on_click(move |_| window.end_modal(ID_CANCEL));
    dialog_actions::size(close);
    footer.add(&close, 0, SizerFlag::empty(), 0);
    footer.add_stretch_spacer(1);
    dialog_actions::divider(&window, &root, dip(GAP_DIP));
    root.add_sizer(&footer, 0, SizerFlag::All | SizerFlag::Expand, dip(GAP_DIP));
    window.set_sizer(root, true);
    window.set_size(Size::new(dip(WIDTH_DIP), dip(HEIGHT_DIP)));
    window.set_min_size(window.get_size());
    window.set_escape_id(close.get_id());
    category.on_selection_changed(move |_| {
        let selected = category.get_selection().unwrap_or_default() as usize;
        for (index, page) in pages.iter().enumerate() {
            page.show(index == selected);
        }
        window.layout();
    });
    window.centre();
    let accepted = window.show_modal() == ID_OK;
    window.destroy();
    if accepted { selected.get().and_then(|index| choices::CHOICES.get(index)) } else { None }
}

fn preview_for(preset: &str, window: &impl WxWidget) -> Option<Bitmap> {
    let bitmaps = PREVIEW_SCALES
        .iter()
        .map(|scale| preview(preset, PREVIEW_SIZE_DIP as u32 * scale))
        .collect::<Option<Vec<_>>>()?;
    BitmapBundle::from_bitmaps(&bitmaps).get_bitmap_for(window)
}

fn preview(preset: &str, side: u32) -> Option<Bitmap> {
    if let Some(bitmap) = icons::png(preset).and_then(|png| art::bitmap_from_png(png, side)) {
        return Some(bitmap);
    }
    // Preserve a recognizable icon for Word presets without matching LibreOffice artwork.
    let inset = PREVIEW_INSET_DIP * side as f32 / PREVIEW_SIZE_DIP as f32;
    let rgb = |(r, g, b)| Some([r, g, b]);
    let mut shape = ShapeAppearance::new(preset);
    shape.fill = rgb(PREVIEW_FILL_RGB);
    shape.outline = rgb(PREVIEW_LINE_RGB);
    let pixmap = draw_shape(&shape, side, inset, 1.0)?;
    Bitmap::from_rgba(&straight_rgba(&pixmap), side, side)
}

pub(super) fn straight_rgba(pixmap: &tiny_skia::Pixmap) -> Vec<u8> {
    // wx expects straight RGBA; Skia stores premultiplied components.
    pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect()
}

pub(super) fn draw_shape(shape: &ShapeAppearance, side: u32, inset: f32, outline_width: f32) -> Option<tiny_skia::Pixmap> {
    let mut pixmap = tiny_skia::Pixmap::new(side, side)?;
    let size = side as f32 - 2.0 * inset;
    let geometry = render::picture_shapes::shape_elements(&shape.preset, size)?;
    let paint = |[r, g, b]: [u8; 3]| {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        paint.anti_alias = true;
        paint
    };
    let transform = tiny_skia::Transform::from_translate(inset, inset);
    // Fill first: chart-marker presets put a filled hit area after their strokes.
    // Drawing each path's fill/stroke in order would hide those marker icons.
    for (index, part) in geometry.iter().enumerate() {
        if let Some(fill) = shape.element_fill(index, part).map(paint)
            && let Some(path) = render::picture_shapes::skia_path(&part.path)
        {
            pixmap.fill_path(&path, &fill, tiny_skia::FillRule::Winding, transform, None);
        }
    }
    // Paint customized outlines over shared perimeter lines.
    use render::shape_bitmap::ElementPaint;
    for inherited in [true, false] {
        for (index, part) in geometry.iter().enumerate() {
            if (shape.element_colors(index).outline == ElementPaint::Inherit) == inherited
                && let Some(line) = shape.element_outline(index, part).map(paint)
            {
                shape_outline::paint_stroke(&mut pixmap, &part.path, &line, shape, outline_width, transform);
            }
        }
    }
    Some(pixmap)
}

#[cfg(test)]
mod direct_part_tests {
    use super::*;

    #[test]
    fn bevel_faces_hit_independently_and_keep_their_colors_after_rotation() {
        let mut shape = ShapeAppearance::new("bevel");
        let center = part_at(&shape, 0.5, 0.5, 5.0).unwrap();
        let top = part_at(&shape, 0.5, 0.06, 5.0).unwrap();
        assert_ne!(center, top);
        assert_ne!(part_at(&shape, 0.06, 0.5, 5.0), Some(top));
        set_color(&mut shape, Some(top), true, Some([255, 0, 0]));
        set_color(&mut shape, Some(top), false, Some([0, 255, 0]));
        assert_eq!(part_color(&shape, Some(top), true), Some([255, 0, 0]));
        assert_eq!(part_color(&shape, Some(top), false), Some([0, 255, 0]));
        assert_eq!(part_color(&shape, Some(center), true), shape.fill);
        shape.rotation = 90.0;
        assert_eq!(part_at(&shape, 0.94, 0.5, 5.0), Some(top));
        let png = shape_png(&shape).unwrap();
        let stored = ShapeAppearance::from_png(&png).unwrap();
        assert_eq!(stored, shape);
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(481, 256).0, [255, 0, 0, 255]);
    }

    #[test]
    fn listed_parts_trace_outlines_that_hit_the_same_part_even_rotated() {
        let mut smiley = ShapeAppearance::new("smileyFace");
        // Face, two eyes, mouth, and the face border (its own stroke-only path).
        assert_eq!(parts(&smiley), vec![true, true, true, false, false]);
        assert!(parts(&ShapeAppearance::new("rect")).is_empty());
        for rotation in [0.0, 30.0] {
            smiley.rotation = rotation;
            // The eyes are small closed contours: their outline centre is inside them.
            for eye in [1, 2] {
                let outline = part_outline(&smiley, eye).unwrap();
                let points: Vec<_> = outline.iter().flatten().collect();
                let n = points.len() as f32;
                let (cx, cy) = points.iter().fold((0.0, 0.0), |(x, y), p| (x + p.0 / n, y + p.1 / n));
                assert_eq!(part_at(&smiley, cx, cy, 5.0), Some(eye), "rotation {rotation}");
            }
            // The mouth is an open line: a point on it hits the line.
            let mouth = part_outline(&smiley, 3).unwrap();
            let middle = mouth[0][mouth[0].len() / 2];
            assert_eq!(part_at(&smiley, middle.0, middle.1, 5.0), Some(3), "rotation {rotation}");
        }
        assert!(part_outline(&smiley, 9).is_none());
    }
}
