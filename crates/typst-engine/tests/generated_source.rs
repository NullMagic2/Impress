//! Executes the ACTUAL generated source through the pinned Typst engine.
//! Run with `cargo test -p typst-engine --test generated_source`.
use model::*;
use format_typst::export_structured;
use typst_engine::TypstTypesetter;

#[test]
fn generated_drop_caps_and_editable_shapes_compile_without_external_files() {
    let mut document = Document::default();
    let resource = add_shape(&mut document,
        r#"{"preset":"rect","fill":[65,115,190],"outline":[77,77,77],"rotation":0.0,"weight":"Heavy","pattern":"RoundDots"}"#);
    let mut shape = Paragraph::plain("Before ");
    shape.content.push(Inline::Image(InlineImage {
        id: NodeId::new(), resource, width_mm: 12.0, height_mm: 9.0, alt_text: Some("A rectangle".into()),
        effects: Default::default(),
    }));
    shape.content.push(Inline::Text(TextRun::plain(" after")));
    let capped = |position| {
        let mut p = Paragraph::plain("Ε\u{301}να κείμενο με ένα αρχικό γράμμα. ".repeat(8));
        p.properties.drop_cap = Some(DropCap { position, lines: 3, distance_mm: 2.0 });
        Block::Paragraph(p)
    };
    document.sections[0].blocks = vec![capped(DropCapPosition::Dropped), capped(DropCapPosition::Margin), Block::Paragraph(shape)].into();
    let source = export_structured(&document);
    assert!(source.contains("#impress-drop-cap([Ε\u{301}]"));
    assert!(source.contains("in-margin: true"));
    assert!(source.contains("#impress-shape("));
    assert!(!source.contains("[image:"));
    assert!(source.contains("fill: rgb(\"#4173be\")"));
    assert!(source.contains("outline-type: \"round-dots\""));

    let compiler = TypstTypesetter::new().with_system_fonts(false);
    let pages = compiler.compile_source_preview(&source, None).unwrap();
    assert!(!pages.iter().any(|page| page.svg.contains("<image")));
    assert!(pages.iter().any(|page| page.svg.contains("#4173be") && page.svg.contains("stroke-dasharray")));
    assert!(pages.iter().flat_map(|page| &page.text)
        .filter(|run| run.character.font_size_pt.is_some_and(|size| size > 25.0)).count() >= 2);

    let moved = source.replace("position: (0mm, 0mm)", "position: (5mm, 7mm)");
    let moved = compiler.compile_source_preview(&moved, None).unwrap();
    assert!(pages.iter().zip(&moved).any(|(before, after)| before.svg != after.svg));
    let restyled = source.replace("#4173be", "#b2136e").replace("#4d4d4d", "#981233")
        .replace("outline-type: \"round-dots\"", "outline-type: \"solid\"");
    let restyled = compiler.compile_source_preview(&restyled, None).unwrap();
    assert!(restyled.iter().any(|page| page.svg.contains("#b2136e") && page.svg.contains("#981233")));
    assert!(!restyled.iter().any(|page| page.svg.contains("stroke-dasharray")));
}

fn add_shape(document: &mut Document, metadata: &str) -> ResourceId {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
    encoder.set_color(png::ColorType::Rgb);
    encoder.add_text_chunk("Impress Shape".into(), metadata.into()).unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[128; 12]).unwrap();
    writer.finish().unwrap();

    let resource = ResourceId::new();
    document.resources.insert(resource.clone(), Resource {
        id: resource.clone(), media_type: "image/png".into(), original_name: None,
        font_faces: Vec::new(), data: bytes.into(),
    });
    resource
}

#[test]
fn generated_text_boxes_keep_inline_and_anchored_sizes_positions_and_styled_text() {
    let mut document = Document::default();
    let mut anchor = Paragraph::plain("The anchor paragraph");
    for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut run = TextRun::plain(" AV ffi ação");
        run.properties.set_font_family(Some("TeX Gyre Heros".into()));
        run.properties.bold = Some(bold);
        run.properties.italic = Some(italic);
        anchor.content.push(Inline::Text(run));
    }
    for family in ["TeX Gyre Termes", "GFS Neohellenic"] {
        let mut run = TextRun::plain(" AV ffi");
        run.properties.set_font_family(Some(family.into()));
        anchor.content.push(Inline::Text(run));
    }
    let mut marker_owner = Paragraph::plain("Before ");
    let boxed = |fill, wrap, box_anchor, text| {
        let mut contents = Paragraph::plain("Πρώτη [γραμμή]");
        let Inline::Text(run) = &mut contents.content[0] else { unreachable!() };
        run.properties.color = Some("#353a9f".into());
        let (family, bold, italic) = match text {
            "Inline contents" => ("New Computer Modern", true, false),
            "Page-anchored contents" => ("CMU Sans Serif", false, true),
            _ => ("CMU Typewriter Text", true, true),
        };
        run.properties.set_font_family(Some(family.into()));
        run.properties.bold = Some(bold);
        run.properties.italic = Some(italic);
        TextBox {
            id: NodeId::new(), width_mm: 61.0, height_mm: 28.0,
            blocks: vec![Block::Paragraph(contents), Block::Paragraph(Paragraph::plain(text))].into(),
            fill: Some(fill), line: Some("#5019a6".into()), anchor: box_anchor, wrap,
        }
    };
    let relative = |reference, x_mm, y_mm| Some(ImageAnchor {
        paragraph: anchor.id.clone(), reference, x_mm, y_mm, gap_mm: 0.0, locked: false,
    });
    marker_owner.content.push(Inline::TextBox(boxed("#d2e1f3".into(), ImageWrap::Inline, None, "Inline contents")));
    marker_owner.content.push(Inline::Text(TextRun::plain(" after")));
    marker_owner.content.push(Inline::TextBox(boxed("#d7e6bf".into(), ImageWrap::InFrontOfText,
        relative(AnchorReference::Page, 94.0, 63.0), "Page-anchored contents")));
    let paragraph_box = boxed("#eddacb".into(), ImageWrap::InFrontOfText,
        relative(AnchorReference::Paragraph, 15.0, 90.0), "Paragraph-anchored contents");
    anchor.content.push(Inline::TextBox(paragraph_box));
    document.sections[0].properties.margin_left_mm = 20.0;
    document.sections[0].properties.margin_top_mm = 15.0;
    document.sections[0].blocks = vec![Block::Paragraph(anchor), Block::Paragraph(marker_owner)].into();

    let source = export_structured(&document);
    assert!(source.contains("TeX Gyre Heros"));
    assert!(!source.contains("Arial (Gyre)"));
    assert_eq!(source.matches("#impress-text-box(").count(), 3);
    assert_eq!(source.matches("width: 61.000mm, height: 28.000mm").count(), 3);
    assert!(source.contains("reference: \"inline\", position: (0mm, 0mm)"));
    assert!(source.contains("reference: \"page\", position: (94.000mm, 63.000mm), page-origin: (20.000mm, 15.000mm)"));
    assert!(source.contains("reference: \"paragraph\", position: (15.000mm, 90.000mm)"));
    assert!(source.contains("Πρώτη \\[γραμμή\\]"));
    assert!(source.find("Page-anchored contents") < source.find("The anchor paragraph"));
    let compiler = TypstTypesetter::new().with_system_fonts(false);
    let preview = compiler.compile_source_preview(&source, None).unwrap();
    let fonts = typography::FontCatalog::system();
    for name in ["TeX Gyre Termes", "GFS Neohellenic"] {
        assert!(preview[0].text.iter().any(|run| run.character.font_family.as_deref() == Some(name)), "{name}");
        assert_eq!(fonts.family_names().iter().filter(|s| **s == name).count(), 1);
    }
    for (family, bold, italic) in [
        ("New Computer Modern", true, false),
        ("CMU Sans Serif", false, true),
        ("CMU Typewriter Text", true, true),
        ("TeX Gyre Heros", false, false),
        ("TeX Gyre Heros", true, false),
        ("TeX Gyre Heros", false, true),
        ("TeX Gyre Heros", true, true),
    ] {
        assert!(preview[0].text.iter().any(|run| {
            let props = &run.character;
            props.font_family.as_deref() == Some(family)
                && props.bold == Some(bold) && props.italic == Some(italic)
        }), "{family}");
        let face = fonts.resolve(&family.to_lowercase(), bold, italic).unwrap();
        assert_eq!(Some(face), fonts.resolve(family, bold, italic));
        let styles = fonts.with_font_data(face, typography::embedded_face_bindings).unwrap();
        assert!(styles.iter().any(|style| style.bold == bold && style.italic == italic));
        let sample = if family == "TeX Gyre Heros" { "AV ffi ação" } else { "Πρώτη [γραμμή]" };
        assert!(fonts.font_covers_text(face, sample));
        // Exercise the actual font tables, including the selected style.
        let mut props = CharacterProperties::default();
        props.set_font_family(Some(family.into()));
        let on = typography::ShapeOptions::from_character_properties(&props);
        props.typography = Some(OpenTypeTypography {
            kerning_mode: KerningMode::Off, ligatures: LigatureMode::None, ..Default::default()
        });
        let off = typography::ShapeOptions::from_character_properties(&props);
        assert!(!off.typography.kerning);
        let shape = |s, options| fonts.shape(face, s, options).unwrap().unwrap();
        if family == "CMU Typewriter Text" {
            assert_eq!(shape("AV ffi", &on), shape("AV ffi", &off));
        } else {
            assert!(shape("AV", &on).advance_pt < shape("AV", &off).advance_pt);
            assert_eq!(shape("ffi", &on).glyphs.len(), 1);
            assert_eq!(shape("ffi", &off).glyphs.len(), 3);
        }
    }
    let compile = |source| compiler.compile_document_svg_pages(source).unwrap();
    let rendered = compile(source.clone());
    assert_eq!(rendered.len(), 1);
    for color in ["#d2e1f3", "#d7e6bf", "#eddacb", "#5019a6", "#353a9f"] {
        assert!(rendered[0].contains(color), "missing rendered paint: {color}");
    }
    for (from, to) in [("94.000mm, 63.000mm", "103.000mm, 69.000mm"),
        ("61.000mm", "53.000mm"), ("Inline contents", "Edited contents")] {
        assert_ne!(compile(source.replace(from, to)), rendered, "editing {from} must change the preview");
    }
}
