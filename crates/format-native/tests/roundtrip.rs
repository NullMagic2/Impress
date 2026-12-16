use model::{Block, Document, Paragraph};
use format::DocumentFormat;
use format_native::NativeImpressFormat;
use std::io::Cursor;

#[test]
fn native_roundtrip_keeps_an_edited_typst_draft_and_the_graphical_document() {
    let mut document=Document::default();
    document.styles.default_paragraph_style=Some(model::StyleId::from(model::STYLE_NORMAL));
    document.typst_source=Some("// Δοκιμή\n#set text(fill: red)\nSource draft\n".into());
    assert!(document.has_content());
    document.sections[0].blocks.push(Block::Paragraph(Paragraph::plain("Original graphical paragraph")));
    let mut bytes=Cursor::new(Vec::new());NativeImpressFormat.export(&document,&mut bytes).unwrap();
    bytes.set_position(0);let loaded=NativeImpressFormat.import(&mut bytes).unwrap();
    assert_eq!(loaded.typst_source,document.typst_source);
    assert_eq!(loaded.sections,document.sections);
    assert_eq!(loaded.styles.default_paragraph_style,document.styles.default_paragraph_style);
}
