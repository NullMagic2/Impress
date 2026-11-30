use format::DocumentFormat;
use format_typst::TypstFormat;
use std::io::Cursor;
#[test]
fn typst_files_roundtrip_the_exact_source_even_when_syntax_is_incomplete() {
    for source in ["// comment\n#let greet(name) = [Γεια #name]\n#greet(\"Μαρία\")\n", "#set text(fill: red\n", ""] {
        let document=TypstFormat.import(&mut Cursor::new(source.as_bytes())).unwrap();
        assert_eq!(document.typst_source.as_deref(),Some(source));
        let mut output=Cursor::new(Vec::new());TypstFormat.export(&document,&mut output).unwrap();
        assert_eq!(output.into_inner(),source.as_bytes());
        assert!(TypstFormat.export_warnings(&document).is_empty());
    }
}
