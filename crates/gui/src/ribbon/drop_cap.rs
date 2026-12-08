use super::*;
use crate::i18n::text;
use model::{DropCap, DropCapPosition};
use wxdragon::{
    dialogs::DialogBuilder,
    id::ID_CANCEL,
    sizers::{BoxSizer, Orientation, SizerFlag},
    widgets::{Choice, SpinCtrl, SpinCtrlDouble, StaticText},
};

pub(super) fn show(ribbon: &Ribbon) -> Result<(), String> {
    let current = ribbon
        .state
        .borrow()
        .editor
        .ruler_paragraph_properties_at_caret()
        .unwrap_or_default()
        .drop_cap
        .unwrap_or_default();
    let window = DialogBuilder::new(&ribbon.ui.main_frame, &text("Drop Cap")).build();
    let dip = |v| window.from_dip_int(v);
    let root = BoxSizer::builder(Orientation::Vertical).build();
    let form = BoxSizer::builder(Orientation::Vertical).build();
    let positions = [
        DropCapPosition::None,
        DropCapPosition::Dropped,
        DropCapPosition::Margin,
    ];
    let position = Choice::builder(&window)
        .with_choices(["None", "Dropped", "In margin"].map(text).to_vec())
        .build();
    position.set_selection(
        positions
            .iter()
            .position(|p| *p == current.position)
            .unwrap_or(0) as u32,
    );
    let lines = SpinCtrl::builder(&window)
        .with_range(2, 10)
        .with_initial_value(i32::from(current.lines))
        .build();
    let gap = SpinCtrlDouble::builder(&window)
        .with_range(0.0, 25.0)
        .with_initial_value(f64::from(current.distance_mm))
        .with_increment(0.5)
        .build();
    gap.set_digits(1);
    let row = |caption: &str| {
        let row = BoxSizer::builder(Orientation::Horizontal).build();
        let label = StaticText::builder(&window)
            .with_label(&text(caption))
            .build();
        row.add(
            &label,
            1,
            SizerFlag::AlignCenterVertical | SizerFlag::Right,
            dip(20),
        );
        form.add_sizer(&row, 0, SizerFlag::Expand | SizerFlag::Bottom, dip(8));
        row
    };
    row("Position").add(&position, 0, SizerFlag::AlignCenterVertical, 0);
    row("Lines to drop").add(&lines, 0, SizerFlag::AlignCenterVertical, 0);
    row("Distance from text (mm)").add(&gap, 0, SizerFlag::AlignCenterVertical, 0);
    position.set_name(&text("Position"));
    lines.set_name(&text("Lines to drop"));
    gap.set_name(&text("Distance from text (mm)"));
    let update = move || {
        let enabled = position.get_selection().unwrap_or(0) != 0;
        lines.enable(enabled);
        gap.enable(enabled);
    };
    update();
    position.on_selection_changed(move |_| update());
    root.add_sizer(&form, 0, SizerFlag::All | SizerFlag::Expand, dip(20));
    dialog_actions::divider(&window, &root, dip(20));
    let footer = BoxSizer::builder(Orientation::Horizontal).build();
    let ok = Button::builder(&window)
        .with_id(ID_OK)
        .with_label(&text("OK"))
        .build();
    let cancel = Button::builder(&window)
        .with_id(ID_CANCEL)
        .with_label(&text("Cancel"))
        .build();
    dialog_actions::pair(&footer, ok, cancel);
    root.add_sizer(&footer, 0, SizerFlag::All | SizerFlag::Expand, dip(16));
    window.set_sizer_and_fit(root, true);
    window.set_escape_id(ID_CANCEL);
    ok.set_default();
    ok.on_click(move |_| window.end_modal(ID_OK));
    cancel.on_click(move |_| window.end_modal(ID_CANCEL));
    crate::placement::centre(&window);
    let accepted = window.show_modal() == ID_OK;
    let settings = DropCap {
        position: positions[position.get_selection().unwrap_or(0) as usize],
        lines: lines.value() as u8,
        distance_mm: gap.get_value() as f32,
    };
    window.destroy();
    if accepted {
        ribbon.edit_formatting(|editor| {
            editor.apply_paragraph_properties(&ParagraphProperties {
                drop_cap: Some(settings),
                ..Default::default()
            })
        })?;
    }
    ribbon.focus_document();
    Ok(())
}
