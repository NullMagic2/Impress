//! Executes the ACTUAL generated source through the pinned Typst engine.
//! Run with `cargo test -p typst-engine --test generated_source`.
use model::*;
use format_typst::export_structured;
use typst_engine::TypstTypesetter;

#[test]
fn generated_title_heading_bold_italic_and_escaped_text_compile() {
    let mut document = Document::default();
    document.styles.styles.get_mut(&StyleId::from(STYLE_NORMAL)).unwrap().character.font_family = Some("New Computer Modern".into());
    let mut title = Paragraph::plain("A title"); title.style = Some(StyleId::from(STYLE_TITLE));
    let mut heading = Paragraph::plain("A heading"); heading.style = Some(StyleId::from(STYLE_HEADING_1));
    let mut paragraph = Paragraph::plain("");
    for (text, bold, italic) in [("Regular ", false, false), ("Bold ", true, false), ("Italic ", false, true),
        ("Both [#not-code] _literal_ \"quoted\" ff ffi ffl", true, true)] {
        let mut run = TextRun::plain(text); run.properties.bold = Some(bold); run.properties.italic = Some(italic);
        run.properties.typography = Some(OpenTypeTypography { ligatures: LigatureMode::Discretionary, ..Default::default() });
        paragraph.content.push(Inline::Text(run));
    }
    document.sections[0].blocks = vec![Block::Paragraph(title), Block::Paragraph(heading), Block::Paragraph(paragraph)].into();
    let source = export_structured(&document);
    assert!(source.contains("#title[")); assert!(source.contains("#heading(level: 1"));
    let pages = TypstTypesetter::new().with_system_fonts(false).compile_document_svg_pages(source).unwrap();
    assert!(!pages.is_empty()); assert!(pages.iter().all(|page| page.contains("<svg")));
}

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

#[test]
fn generated_anchored_connector_and_url_compile() {
    let mut document = Document::default();
    let resource = add_shape(&mut document,
        r#"{"preset":"curvedConnector3","fill":null,"outline":[24,45,84],"rotation":25.0,"pattern":"DashDot","start_arrow":"Open","end_arrow":"Diamond"}"#);
    let mut paragraph = Paragraph::plain("Read ");
    let target = "https://example.org/search?q=%CE%B1#section";
    paragraph.content.push(Inline::Hyperlink(Hyperlink {
        id: NodeId::new(), target: target.into(),
        content: vec![Inline::Text(TextRun::plain("the reference"))].into(),
    }));
    let anchor = paragraph.id.clone();
    let picture = |reference, x_mm, y_mm| Block::Image(BlockImage {
        id: NodeId::new(), resource: resource.clone(), width_mm: 28.0, height_mm: 14.0,
        alt_text: None, effects: Default::default(), wrap: ImageWrap::InFrontOfText,
        alignment: ImageAlignment::Left,
        anchor: Some(ImageAnchor { paragraph: anchor.clone(), reference, x_mm, y_mm, gap_mm: 0.0, locked: false }),
    });
    document.sections[0].properties.margin_left_mm = 13.0;
    let source_blocks = vec![
        Block::Paragraph(paragraph),
        picture(AnchorReference::Page, 30.0, 72.0),
        picture(AnchorReference::Paragraph, 5.0, 8.0),
    ];
    document.sections[0].blocks = source_blocks.into();
    let source = export_structured(&document);
    assert!(source.contains("reference: \"page\", position: (30.000mm, 72.000mm), page-origin: (13.000mm"));
    assert!(source.contains("reference: \"paragraph\", position: (5.000mm, 8.000mm)"));
    assert!(source.contains("start-arrow: \"open\", end-arrow: \"diamond\""));
    assert!(source.contains(&format!("#link(\"{target}\")")));
    assert!(source.contains("#0563c1") && source.contains("the reference"));

    let svg = TypstTypesetter::new().with_system_fonts(false).compile_document_svg_pages(source).unwrap();
    assert_eq!(svg.len(), 1);
    assert!(svg[0].contains("#182d54"));
    assert!(svg[0].contains("#0563c1"));
    assert!(svg[0].contains("stroke-dasharray"));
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
fn generated_shape_element_colors_are_independent_and_editable() {
    let mut document = Document::default();
    let resource = add_shape(&mut document,
        r#"{"preset":"cube","fill":[65,115,190],"outline":[77,77,77],"rotation":0.0,"elements":{"0":{"fill":{"Color":[204,36,90]},"outline":{"Color":[130,22,143]}},"1":{"fill":"None"}}}"#);
    let mut paragraph = Paragraph::plain("");
    paragraph.content.push(Inline::Image(InlineImage {
        id: NodeId::new(), resource, width_mm: 40.0, height_mm: 40.0, alt_text: None, effects: Default::default(),
    }));
    document.sections[0].blocks = vec![Block::Paragraph(paragraph)].into();
    let source = export_structured(&document);
    assert!(source.contains("fill-color: rgb(\"#cc245a\"), outline-color: rgb(\"#82168f\")"));
    assert!(source.contains("fill-color: none, outline-color: auto"));
    let compiler = TypstTypesetter::new().with_system_fonts(false);
    let original = compiler.compile_document_svg_pages(source.clone()).unwrap();
    assert_eq!(original.len(), 1);
    for color in ["#cc245a", "#82168f", "#4173be", "#4d4d4d"] {
        assert!(original[0].contains(color), "{color} missing from the rendered shape");
    }
    let modified = compiler.compile_document_svg_pages(source.replace("#cc245a", "#188450")).unwrap();
    assert!(!modified[0].contains("#cc245a"));
    for color in ["#188450", "#82168f", "#4173be", "#4d4d4d"] {
        assert!(modified[0].contains(color), "{color} missing after editing one face");
    }
}

#[test]
fn generated_text_boxes_keep_inline_and_anchored_sizes_positions_and_styled_text() {
    let mut document = Document::default();
    let mut anchor = Paragraph::plain("The anchor paragraph");
    let mut marker_owner = Paragraph::plain("Before ");
    let boxed = |fill, wrap, box_anchor, text| {
        let mut contents = Paragraph::plain("Πρώτη [γραμμή]");
        let Inline::Text(run) = &mut contents.content[0] else { unreachable!() };
        run.properties.color = Some("#353a9f".into());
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
    assert_eq!(source.matches("#impress-text-box(").count(), 3);
    assert_eq!(source.matches("width: 61.000mm, height: 28.000mm").count(), 3);
    assert!(source.contains("reference: \"inline\", position: (0mm, 0mm)"));
    assert!(source.contains("reference: \"page\", position: (94.000mm, 63.000mm), page-origin: (20.000mm, 15.000mm)"));
    assert!(source.contains("reference: \"paragraph\", position: (15.000mm, 90.000mm)"));
    assert!(source.contains("Πρώτη \\[γραμμή\\]"));
    assert!(source.find("Page-anchored contents") < source.find("The anchor paragraph"));
    let compiler = TypstTypesetter::new().with_system_fonts(false);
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

#[test]
fn pictures_are_drawn_in_the_source_preview_from_the_document() {
    let mut document = Document::default();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[200; 12]).unwrap();
    writer.finish().unwrap();
    let resource = ResourceId::new();
    document.resources.insert(resource.clone(), Resource {
        id: resource.clone(), media_type: "image/png".into(), original_name: Some("photo.png".into()),
        font_faces: Vec::new(), data: bytes.into(),
    });
    let mut paragraph = Paragraph::plain("Before ");
    paragraph.content.push(Inline::Image(InlineImage {
        id: NodeId::new(), resource: resource.clone(), width_mm: 10.0, height_mm: 8.0, alt_text: None, effects: Default::default(),
    }));
    let block = BlockImage {
        id: NodeId::new(), resource, width_mm: 30.0, height_mm: 20.0, alt_text: None, effects: Default::default(),
        wrap: ImageWrap::Inline, alignment: ImageAlignment::Center, anchor: None,
    };
    document.sections[0].blocks = vec![Block::Paragraph(paragraph), Block::Image(block)].into();
    let source = export_structured(&document);
    assert!(!source.contains("[image:"), "{source}");
    assert!(source.contains("#box(image(\"/impress-resources/"), "{source}");
    assert!(source.contains("#align(center, image(\"/impress-resources/"), "{source}");

    let mut session = TypstTypesetter::new().with_system_fonts(false).source_preview_session(None);
    session.set_files(format_typst::preview_files(&document));
    let pages = session.compile(&source).unwrap();
    assert_eq!(pages.iter().map(|page| page.svg.matches("<image").count()).sum::<usize>(), 2);
}

#[test]
fn headers_footers_and_page_geometry_are_part_of_the_generated_source() {
    let mut document = Document::default();
    let section = &mut document.sections[0];
    section.properties.page_width_mm = 150.0;
    section.properties.page_height_mm = 200.0;
    section.properties.margin_top_mm = 30.0;
    section.properties.header_distance_mm = 10.0;
    section.properties.different_first_page = true;
    section.headers.default = Some(HeaderFooter { id: NodeId::new(), blocks: vec![Block::Paragraph(Paragraph::plain("Running head"))].into() });
    section.headers.first = Some(HeaderFooter { id: NodeId::new(), blocks: vec![Block::Paragraph(Paragraph::plain("Title head"))].into() });
    section.footers.default = Some(HeaderFooter { id: NodeId::new(), blocks: vec![Block::Paragraph(Paragraph::plain("Foot"))].into() });
    section.blocks = vec![Block::Paragraph(Paragraph::plain("Body")), Block::PageBreak { id: NodeId::new() }, Block::Paragraph(Paragraph::plain("More"))].into();
    let source = export_structured(&document);
    assert!(source.contains("width: 150.000mm"), "{source}");
    let pages = TypstTypesetter::new().with_system_fonts(false).compile_source_preview(&source, None).unwrap();
    assert_eq!(pages.len(), 2, "{source}");
    let text = |run: &typst_engine::SourceText| run.range.clone().map(|range| source[range].to_owned()).unwrap_or_default();
    let words = |page: usize| pages[page].text.iter().map(text).collect::<Vec<_>>().join(" ");
    assert!(words(0).contains("Title") && !words(0).contains("Running") && words(0).contains("Foot"), "{}", words(0));
    assert!(words(1).contains("Running") && !words(1).contains("Title") && words(1).contains("Foot"), "{}", words(1));
    assert!((pages[0].size.width - 150.0 / 25.4 * 72.0).abs() < 0.5);
    // The header sits `header_distance_mm` below the top edge, above the body.
    let top = |page: usize, word: &str| pages[page].text.iter().find(|run| text(run).contains(word)).map(|run| run.bounds.y).unwrap();
    let mm = 72.0 / 25.4;
    assert!((top(0, "Title") - 10.0 * mm).abs() < 4.0, "{}", top(0, "Title"));
    assert!(top(0, "Body") >= 30.0 * mm - 1.0);
}
