//! Independent-producer input of Word97 documents.
use format::{DocumentFormat, FormatError};
use format_doc::DocFormat;
use model::*;
use std::io::Cursor;

const INDEPENDENT_DOC: &[u8] = include_bytes!("fixtures/libreoffice-word97.doc");

fn import(bytes: &[u8]) -> Result<Document, FormatError> {
    DocFormat.import(&mut Cursor::new(bytes))
}

#[test]
fn independent_word97_import_keeps_text_table_page_setup_and_live_header() {
    let document = import(INDEPENDENT_DOC).expect("independent Word97 fixture");
    let paragraphs = document_paragraphs(&document);
    let heading = paragraphs
        .iter()
        .find(|p| inline_text(&p.content) == "Résumé Ελληνικά & α β")
        .unwrap();
    let Inline::Text(run) = &heading.content[0] else {
        panic!("Greek heading text")
    };
    assert_eq!(run.properties.bold, Some(false));
    let table = document
        .sections
        .iter()
        .flat_map(|section| section.blocks.iter())
        .find_map(|block| {
            if let Block::Table(table) = block {
                Some(table)
            } else {
                None
            }
        })
        .expect("independent native table");
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0].cells.len(), 1);
    let numbered = paragraphs
        .iter()
        .find(|p| inline_text(&p.content) == "Numbered merged cell")
        .unwrap();
    let list_id = numbered
        .properties
        .list_id
        .as_ref()
        .expect("native list reference");
    assert_eq!(
        document.lists[list_id].levels[0].format,
        ListFormat::Decimal
    );
    assert_eq!(document.lists[list_id].levels[0].start_at, 1);
    assert_eq!(document.sections.len(), 2);
    assert!((document.sections[0].properties.page_width_mm - 210.0).abs() < 0.04);
    assert!((document.sections[1].properties.page_width_mm - 215.9).abs() < 0.04);
    assert!((document.sections[1].properties.page_height_mm - 279.4).abs() < 0.04);
    let normal = document.styles.id_by_name("Normal").unwrap();
    let normal = document.styles.resolve_character(Some(&normal));
    assert_eq!(normal.font_family.as_deref(), Some("Arial"));
    assert_eq!(normal.font_size_pt, Some(12.0));
    let header = document.sections[0]
        .headers
        .default
        .as_ref()
        .expect("default header");
    let mut header_paragraphs = Vec::new();
    visit_paragraphs(&header.blocks, &mut header_paragraphs);
    assert!(header_paragraphs
        .iter()
        .flat_map(|p| p.content.iter())
        .any(|inline| matches!(
            inline,
            Inline::Field(Field {
                kind: FieldKind::PageNumber,
                ..
            })
        )));
    let image = paragraphs
        .iter()
        .flat_map(|p| p.content.iter())
        .find_map(|inline| {
            if let Inline::Image(image) = inline {
                Some(image)
            } else {
                None
            }
        })
        .expect("native raster");
    assert!((image.width_mm - 50.8).abs() < 0.04);
    assert!((image.height_mm - 25.4).abs() < 0.04);
    assert!(image::load_from_memory(&document.resources[&image.resource].data).is_ok());
}
