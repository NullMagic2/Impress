use typography::FontCatalog;

#[test]
fn a_missing_family_reports_the_family_layout_draws_instead() {
    let fonts = FontCatalog::installed();
    // Linked into Impress, so present on every machine.
    assert_eq!(fonts.family_in_use("New Computer Modern").as_deref(), Some("New Computer Modern"));
    let missing = "Impress Missing Family 7B1";
    assert_ne!(fonts.family_in_use(missing).as_deref(), Some(missing));
}
