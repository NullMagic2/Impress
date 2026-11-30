use super::*;
use model::{Equation, EquationNode as N};

#[test]
fn nested_fractions_widen_the_main_bar() {
    let b = |n| Box::new(n);
    let frac = |n: &str, d: &str| N::Fraction { numerator: b(N::ident(n)), denominator: b(N::ident(d)) };
    let nested = Equation::block(N::Fraction { numerator: b(frac("a", "b")), denominator: b(frac("c", "d")) });
    let typesetter = TypstTypesetter::new().with_system_fonts(false);
    let width = |eq: &Equation| typesetter.render_equation_vector(eq, 11.0).expect("renders").size.width;
    let inner = width(&Equation::block(frac("a", "b")));
    assert!(width(&nested) > inner + 11.0 * 0.4, "the main bar overhangs the inner ones");
    // Inline fractions are as tall as display ones: full-size parts.
    let height = |eq: &Equation| typesetter.render_equation_vector(eq, 11.0).expect("renders").size.height;
    // Raw Typst is drawn as written, with Typst's own inline sizes.
    let typst_inline = height(&Equation::inline(N::RawTypst { source: "x / 2".into() }));
    let readable = height(&Equation::inline(frac("x", "2")));
    assert!(readable > typst_inline * 1.15, "readable {readable} vs Typst's inline {typst_inline}");
    // Plain fractions are untouched.
    assert!(typesetter.render_equation_vector(&Equation::inline(frac("x", "2")), 11.0).is_ok());
}

#[test]
fn inline_fraction_baseline_sits_between_numerator_and_denominator() {
    const FONT_SIZES_PT: [f32; 3] = [9.0, 11.0, 24.0];
    const BASELINE_TOLERANCE_PT: f32 = 0.02;
    let fraction = N::Fraction {
        numerator: Box::new(N::number("3")),
        denominator: Box::new(N::number("2")),
    };
    let typesetter = TypstTypesetter::new().with_system_fonts(false);
    let baselines = |fragment: &VectorFragment| -> Vec<f32> {
        fragment.commands.iter().filter_map(|command| {
            let DrawCommand::TextRun(run) = command else { return None; };
            run.glyphs.first().map(|glyph| glyph.transform.ty)
        }).collect()
    };
    for size in FONT_SIZES_PT {
        let fragment = typesetter.render_equation_vector(&Equation::inline(fraction.clone()), size).unwrap();
        let positions = baselines(&fragment);
        assert_eq!(positions.len(), 2);
        assert!(positions[0] < fragment.baseline_pt && fragment.baseline_pt < positions[1],
            "numerator {}, baseline {}, denominator {}", positions[0], fragment.baseline_pt, positions[1]);
        let with_operator = Equation::inline(N::row([fraction.clone(), N::op("+")]));
        let full = typesetter.render_equation_vector(&with_operator, size).unwrap();
        let full_positions = baselines(&full);
        let operator_baseline = *full_positions.last().unwrap();
        assert!((operator_baseline - full.baseline_pt).abs() < BASELINE_TOLERANCE_PT);
        let denominator_offset = positions[1] - fragment.baseline_pt;
        assert!((denominator_offset - (full_positions[1] - operator_baseline)).abs() < BASELINE_TOLERANCE_PT);
    }
}

#[test]
fn editable_source_preview_preserves_colours_and_reports_syntax_errors() {
    let typesetter=TypstTypesetter::new().with_system_fonts(false);
    let pages=typesetter.compile_source_preview("#set page(width: 100pt, height: 100pt, margin: 5pt)\n#rect(width: 20pt, height: 20pt, fill: rgb(255, 0, 0))",None).unwrap();
    assert_eq!(pages.len(),1);assert!((pages[0].size.width-100.0).abs()<0.1);
    assert!(pages[0].svg.contains("#ff0000"),"{}",pages[0].svg);
    assert!(typesetter.compile_source_preview("#set text(",None).is_err());
}

#[test]
fn source_inspection_uses_compiled_fonts_sizes_colours_and_local_overrides() {
    let typesetter=TypstTypesetter::new().with_system_fonts(false);
    let source="#set page(width: 200pt,height: 300pt,margin: 10pt)\n#set text(size: 20pt,fill: rgb(255,0,0),weight: \"bold\")\nGLOBAL\n#parbreak()\n#text(size: 12pt,fill: rgb(0,0,255),style: \"italic\")[LOCAL]\n#parbreak()\n#underline[#highlight(fill: rgb(255,255,0))[MARKED]]";
    let pages=typesetter.compile_source_preview(source,None).unwrap();
    let runs=&pages[0].text;
    let at=|word:&str| {
        let start=source.find(word).unwrap();
        runs.iter().find(|r|r.range.as_ref().is_some_and(|r|r.start<=start&&r.end>start)).unwrap()
    };
    let global=at("GLOBAL");let local=at("LOCAL");let marked=at("MARKED");
    assert_eq!(global.character.font_size_pt,Some(20.0));assert_eq!(global.character.bold,Some(true));
    assert_eq!(global.character.color.as_deref(),Some("#ff0000"));
    assert!(global.character.font_family.as_ref().is_some_and(|name|!name.is_empty()));
    assert_eq!(local.character.font_size_pt,Some(12.0));assert_eq!(local.character.italic,Some(true));
    assert_eq!(local.character.color.as_deref(),Some("#0000ff"));
    assert_eq!(marked.character.underline,Some(true));assert_eq!(marked.character.highlight.as_deref(),Some("#ffff00"));
    assert!(runs.iter().all(|r|r.bounds.width>0.0 && r.bounds.height>0.0));
}

#[test]
fn changing_source_font_preserves_line_paragraph_and_blank_line_spacing() {
    use model::{Block, Paragraph, ParagraphProperties, StyleId, STYLE_NORMAL};
    let typesetter = TypstTypesetter::new().with_system_fonts(false);
    let mut document = model::Document::default();
    document.styles.styles.get_mut(&StyleId::from(STYLE_NORMAL)).unwrap().character.font_family = Some("Libertinus Serif".into());
    document.styles.styles.get_mut(&StyleId::from(STYLE_NORMAL)).unwrap().character.font_size_pt = Some(12.0);
    let mut paragraph = Paragraph::plain("FIRST\nSECOND");
    paragraph.properties = ParagraphProperties { line_spacing: Some(1.5), space_before_pt: Some(7.0),
        space_after_pt: Some(9.0), ..Default::default() };
    let mut blank = Paragraph::plain("");
    blank.properties = ParagraphProperties { line_spacing: Some(1.5), space_before_pt: Some(0.0),
        space_after_pt: Some(0.0), ..Default::default() };
    document.sections[0].blocks = vec![Block::Paragraph(paragraph),
        Block::Paragraph(blank), Block::Paragraph(Paragraph::plain("AFTER"))].into();
    let source = format_typst::export_structured(&document);
    let changed = source.replace("Libertinus Serif", "DejaVu Sans Mono");
    let first = typesetter.compile_source_preview(&source, None).unwrap();
    let second = typesetter.compile_source_preview(&changed, None).unwrap();
    let at = |pages: &[SourcePreviewPage], code: &str, word: &str| {
        let offset = code.find(word).unwrap();
        pages.iter().flat_map(|p| &p.text).find(|r| r.range.as_ref().is_some_and(|r| r.start <= offset && offset < r.end)).unwrap().clone()
    };
    assert_ne!(at(&first, &source, "FIRST").character.font_family, at(&second, &changed, "FIRST").character.font_family);
    for word in ["FIRST", "SECOND", "AFTER"] {
        let before = at(&first, &source, word).bounds.y;
        let after = at(&second, &changed, word).bounds.y;
        assert!((before - after).abs() < 0.02, "{word}: {before} vs {after}");
    }
    let baseline_step = at(&first, &source, "SECOND").bounds.y - at(&first, &source, "FIRST").bounds.y;
    assert!((baseline_step - 18.0).abs() < 0.02, "1.5 × 12 pt: {baseline_step}");
    document.sections[0].blocks.remove(1);
    let no_blank = format_typst::export_structured(&document);
    let without = typesetter.compile_source_preview(&no_blank, None).unwrap();
    let blank_height = at(&first, &source, "AFTER").bounds.y - at(&without, &no_blank, "AFTER").bounds.y;
    assert!((blank_height - 18.0).abs() < 0.02, "Empty paragraph occupies a line: {blank_height}");
}

#[test]
fn existing_generated_drafts_keep_spacing_on_font_changes_without_regeneration() {
    let source = "// Generated by Impress.\n#set text(font: \"Libertinus Serif\", size: 12pt)\n#set block(above: 0pt, below: 9pt)\n#block[FIRST#linebreak()SECOND]\n#block[]\n#block[AFTER]\n";
    let restored = format_typst::preserve_generated_spacing(source, &model::Document::default()).unwrap().source;
    let changed = restored.replace("Libertinus Serif", "DejaVu Sans Mono");
    let typesetter = TypstTypesetter::new().with_system_fonts(false);
    let before = typesetter.compile_source_preview(&restored, None).unwrap();
    let after = typesetter.compile_source_preview(&changed, None).unwrap();
    let y = |pages: &[SourcePreviewPage], code: &str, word: &str| {
        let at = code.find(word).unwrap();
        pages.iter().flat_map(|p| &p.text).find(|t| t.range.as_ref().is_some_and(|r| r.contains(&at))).unwrap().bounds.y
    };
    for word in ["FIRST", "SECOND", "AFTER"] {
        assert!((y(&before, &restored, word) - y(&after, &changed, word)).abs() < 0.02);
    }
    assert!((y(&before, &restored, "SECOND") - y(&before, &restored, "FIRST") - 14.4).abs() < 0.02);
    let no_blank = restored.replace("#context block(height: 1em + par.leading)[]", "");
    let without = typesetter.compile_source_preview(&no_blank, None).unwrap();
    assert!(y(&before, &restored, "AFTER") - y(&without, &no_blank, "AFTER") > 14.3);
}
