use typography::FontCatalog;

#[test]
fn a_missing_family_reports_the_family_layout_draws_instead() {
    let fonts = FontCatalog::installed();
    // Linked into Impress, so present on every machine.
    assert_eq!(fonts.family_in_use("New Computer Modern").as_deref(), Some("New Computer Modern"));
    let missing = "Impress Missing Family 7B1";
    assert_ne!(fonts.family_in_use(missing).as_deref(), Some(missing));
}

#[test]
fn an_installed_family_keeps_the_name_it_was_chosen_by() {
    let fonts = FontCatalog::installed();
    // A style that is its own legacy family names that family, not its
    // typographic one (Arial Black, not Arial).
    for family in fonts.family_names() {
        if fonts.resolve(&family, false, false).is_some_and(|font| fonts.font_covers_text(font, "Aa")) {
            assert_eq!(fonts.family_in_use(&family).as_deref(), Some(family.as_str()), "{family}");
        }
    }
}
