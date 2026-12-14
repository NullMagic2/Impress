use super::*;

fn a4() -> SectionProperties { SectionProperties::default() }

#[test]
fn margin_presets_match_word_values() {
    let cm = |name: &str| {
        let m = MARGIN_PRESETS.iter().find(|m| m.name == name).unwrap();
        [m.top, m.bottom, m.left, m.right].map(|v| (v / 10.0 * 100.0).round() / 100.0)
    };
    assert_eq!(cm("Normal"), [2.54; 4]);
    assert_eq!(cm("Narrow"), [1.27; 4]);
    assert_eq!(cm("Moderate"), [2.54, 2.54, 1.91, 1.91]);
    assert_eq!(cm("Wide"), [2.54, 2.54, 5.08, 5.08]);
}

#[test]
fn applying_a_margin_preset_changes_only_margins_and_is_recognised() {
    let page = a4();
    assert_eq!(current_margins(&page), Some(0), "the default page has Normal margins");
    let narrow = with_margins(&page, &MARGIN_PRESETS[1]);
    assert_eq!(current_margins(&narrow), Some(1));
    assert_eq!((narrow.page_width_mm, narrow.page_height_mm), (210.0, 297.0));
    assert_eq!(narrow.margin_left_mm, 12.7);
    let odd = SectionProperties { margin_left_mm: 20.0, ..page };
    assert_eq!(current_margins(&odd), None);
}

#[test]
fn orientation_swaps_the_page_sides() {
    let landscape = with_orientation(&a4(), true);
    assert!(is_landscape(&landscape));
    assert_eq!((landscape.page_width_mm, landscape.page_height_mm), (297.0, 210.0));
    assert_eq!(with_orientation(&landscape, true), landscape, "already landscape");
    assert_eq!(with_orientation(&landscape, false), a4());
}

#[test]
fn paper_sizes_keep_the_orientation_and_are_recognised_either_way() {
    let letter = PAPER_SIZES.iter().position(|p| p.name == "Letter").unwrap();
    let portrait = with_paper(&a4(), &PAPER_SIZES[letter]);
    assert_eq!((portrait.page_width_mm, portrait.page_height_mm), (215.9, 279.4));
    let landscape = with_paper(&with_orientation(&a4(), true), &PAPER_SIZES[letter]);
    assert_eq!((landscape.page_width_mm, landscape.page_height_mm), (279.4, 215.9));
    assert_eq!(current_paper(&portrait), Some(letter));
    assert_eq!(current_paper(&landscape), Some(letter));
    assert_eq!(current_paper(&a4()), PAPER_SIZES.iter().position(|p| p.name == "A4"));
    assert_eq!(current_paper(&SectionProperties { page_width_mm: 200.0, ..a4() }), None);
}

#[test]
fn every_preset_leaves_room_to_edit_on_common_papers() {
    // The editor refuses pages with less than 10 mm of text area (Wide on
    // A6 is refused there, as Word refuses it).
    for paper in PAPER_SIZES.iter().filter(|p| p.name != "A6") {
        for landscape in [false, true] {
            let page = with_orientation(&with_paper(&a4(), paper), landscape);
            for preset in &MARGIN_PRESETS {
                let p = with_margins(&page, preset);
                assert!(p.page_width_mm - p.margin_left_mm - p.margin_right_mm >= 10.0, "{} {}", paper.name, preset.name);
                assert!(p.page_height_mm - p.margin_top_mm - p.margin_bottom_mm >= 10.0, "{} {}", paper.name, preset.name);
            }
        }
    }
}

#[test]
fn lengths_are_shown_in_centimetres_without_trailing_zeros() {
    assert_eq!(format_cm(25.4), "2.54 cm");
    assert_eq!(format_cm(210.0), "21 cm");
    assert_eq!(format_cm(297.0), "29.7 cm");
    assert_eq!(format_cm(19.05), "1.91 cm");
}

#[test]
fn choices_apply_to_the_section_and_undo() {
    use editor::EditorState;
    let mut document = model::Document::default();
    let paragraph = model::Paragraph::plain("Text");
    let id = paragraph.id.clone();
    document.sections[0].blocks = vec![model::Block::Paragraph(paragraph)].into();
    let mut editor = EditorState::new(document);
    editor.set_caret(id, 0);
    let before = editor.section_properties_at_caret().unwrap();
    let after = applied(Item::Margins(3), &before).unwrap();
    editor.set_section_properties(after.clone()).unwrap();
    assert_eq!(editor.section_properties_at_caret().unwrap(), after);
    let turned = applied(Item::Orientation(true), &after).unwrap();
    editor.set_section_properties(turned.clone()).unwrap();
    assert!(is_landscape(&editor.section_properties_at_caret().unwrap()));
    assert!(editor.undo());
    assert_eq!(editor.section_properties_at_caret().unwrap(), after);
    assert!(editor.undo());
    assert_eq!(editor.section_properties_at_caret().unwrap(), before);
    assert_eq!(applied(Item::More, &before), None);
}
