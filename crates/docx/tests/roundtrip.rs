//! DOCX import and export round trips, run with Cargo.
use model::*;
use editor::EditorState;
use format::DocumentFormat;
use docx::DocxFormat;
use std::io::{Cursor, Write};
const MIXED:&[u8]=include_bytes!("fixtures/mixed.docx");
fn load(bytes:&[u8])->Document{DocxFormat.import(&mut Cursor::new(bytes)).expect("fixture must import")}

fn texts(doc:&Document)->Vec<String>{document_paragraphs(doc).iter().map(|p|inline_text(&p.content)).collect()}
fn find<'a>(doc:&'a Document,text:&str)->&'a Paragraph { document_paragraphs(doc).into_iter().find(|p|inline_text(&p.content)==text).unwrap_or_else(||panic!("Missing paragraph {text:?}: {:?}",texts(doc))) }
fn note_text(doc:&Document)->String{let note=doc.review.footnotes.values().next().unwrap();let mut ps=Vec::new();visit_paragraphs(&note.blocks,&mut ps);ps.iter().map(|p|inline_text(&p.content)).collect::<Vec<_>>().join("\n")}
fn has_link(items:&[Inline],target:&str)->bool{items.iter().any(|i|matches!(i,Inline::Hyperlink(h) if h.target==target||has_link(&h.content,target)))}
fn has_page_ref(items:&[Inline])->bool{items.iter().any(|i|match i{Inline::Field(f)=>matches!(&f.kind,FieldKind::PageReference{bookmark} if bookmark=="Topic"),Inline::Hyperlink(h)=>has_page_ref(&h.content),_=>false})}

#[test]fn mixed_import_preserves_entities_links_styles_and_review(){
    let d=load(MIXED);let heading=find(&d,"Résumé Ελληνικά & α β");
    assert_eq!(heading.style.as_ref().map(|s|s.0.as_str()),Some("Heading1"));
    let Inline::Text(run)=&heading.content[0]else{panic!("text run")};assert_eq!(run.properties.bold,Some(false));
    let normal=d.styles.resolve_character(Some(&StyleId::from("Normal")));assert_eq!(normal.font_size_pt,Some(12.0));assert_eq!(normal.font_family.as_deref(),Some("Arial"));
    assert!(document_paragraphs(&d).iter().any(|p|has_link(&p.content,"https://example.invalid/path?a=1&b=2")));
    assert_eq!(d.review.comments.len(),1);let c=d.review.comments.values().next().unwrap();assert_eq!(c.text,"Check Greek & accents.");assert!(valid_range(&d,c.range.as_ref().unwrap()));
    let b=d.review.bookmarks.values().find(|b|b.name=="Topic").unwrap();assert!(valid_range(&d,b.range.as_ref().unwrap()));
    assert_eq!(d.review.revisions.len(),1);let r=d.review.revisions.values().next().unwrap();assert_eq!(inline_text(&r.before.content),"Track: old");find(&d,"Track: new");
    assert_eq!(note_text(&d),"One note α.");assert_eq!(d.review.footnotes.len(),1);assert_eq!(footnote_references(&d).len(),1);
    assert_eq!(d.review.contents_paragraphs.len(),2);assert!(document_paragraphs(&d).iter().any(|p|has_page_ref(&p.content)));
    assert_eq!(d.sections.len(),2);assert_eq!(d.resources.len(),1);assert_eq!(d.lists.len(),1);
    assert!(d.sections.iter().any(|s|s.blocks.iter().any(|b|matches!(b,Block::PageBreak{..}))));
}
fn document_only(xml:&str)->Vec<u8>{let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));zip.start_file("word/document.xml",zip::write::SimpleFileOptions::default()).unwrap();zip.write_all(xml.as_bytes()).unwrap();zip.finish().unwrap().into_inner()}

#[test]fn xml_doctype_unknown_entity_and_deep_nesting_are_rejected(){
    let ns="http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    for bad in [format!("<!DOCTYPE x [<!ENTITY x 'hidden'>]><w:document xmlns:w=\"{ns}\"><w:body/></w:document>"),format!("<w:document xmlns:w=\"{ns}\"><w:body><w:p><w:r><w:t>&unknown;</w:t></w:r></w:p></w:body></w:document>"),format!("<w:document xmlns:w=\"{ns}\"><w:body>{}text{}</w:body></w:document>","<w:sdt>".repeat(140),"</w:sdt>".repeat(140))] {assert!(DocxFormat.import(&mut Cursor::new(document_only(&bad))).is_err());}
}

fn editor() -> (EditorState,NodeId) {
    let mut d=Document::default();let p=Paragraph::plain("body");let id=p.id.clone();
    d.sections[0].blocks=(vec![Block::Paragraph(p)]).into();let mut e=EditorState::new(d);e.set_caret(id.clone(),4);(e,id)
}

#[test]
fn picture_caption_targets_selected_image_and_survives_native_and_docx() {
    use format_native::NativeImpressFormat;
    for (in_cell, floating) in [(false, false), (true, false), (false, true)] {
        let (mut editor, body) = editor();
        if in_cell { editor.insert_table(1, 1).unwrap(); }
        let owner = editor.selection.as_ref().unwrap().focus.node_id.clone();
        editor.insert_inline_image("image/png".into(), None, vec![137,80,78,71,13,10,26,10],
            24.0, 12.0, None).unwrap();
        let image_paragraph = document_paragraphs(&editor.document).into_iter().find(|p| p.id == owner).unwrap();
        let picture = image_paragraph.content.iter().find_map(|inline| match inline {
            Inline::Image(image) => Some(image.id.clone()), _ => None,
        }).unwrap();
        if floating { editor.set_floating_wrap(&picture, ImageWrap::Square).unwrap(); }
        editor.set_caret(body, 0);
        let before = editor.document.clone();
        let before_caret = editor.selection.clone();
        assert!(editor.insert_picture_caption(&NodeId::new()).is_err());
        assert!(editor.insert_picture_caption(&owner).is_err());
        if let Some(table) = before.sections[0].blocks.iter().find(|b| matches!(b, Block::Table(_))) {
            assert!(editor.insert_picture_caption(block_id(table)).is_err());
        }
        assert_eq!(editor.document, before);
        let text = "Bird on the shore — détail";
        editor.insert_picture_caption(&picture).unwrap();
        let after_caret = editor.selection.clone();
        let focus = &after_caret.as_ref().unwrap().focus;
        assert_eq!(focus.byte_offset, 0);
        let caption = document_paragraphs(&editor.document).into_iter().find(|p| p.id == focus.node_id).unwrap();
        assert!(inline_text(&caption.content).is_empty());
        assert_eq!(editor.document.styles.get(caption.style.as_ref().unwrap()).unwrap().name, "Caption");
        assert_eq!(editor.table_cell_context().is_some(), in_cell);
        assert!(editor.undo());
        assert_eq!(editor.document, before);
        assert_eq!(editor.selection, before_caret);
        assert!(editor.redo());
        assert_eq!(editor.selection, after_caret);
        editor.insert_text(text).unwrap();

        for format in [&NativeImpressFormat as &dyn DocumentFormat, &DocxFormat] {
            let mut out = Cursor::new(Vec::new());
            format.export(&editor.document, &mut out).unwrap();
            out.set_position(0);
            let reopened = format.import(&mut out).unwrap();
            let paragraphs = document_paragraphs(&reopened);
            let index = paragraphs.iter().position(|p| inline_text(&p.content) == text).unwrap();
            let caption = paragraphs[index];
            assert_eq!(reopened.styles.get(caption.style.as_ref().unwrap()).unwrap().name, "Caption");
            if floating {
                assert!(reopened.sections[0].blocks.iter().any(|block| matches!(block,
                    Block::Image(image) if image.anchor.as_ref().is_some_and(|a| a.paragraph == paragraphs[index-1].id))));
            } else {
                assert!(paragraphs[index-1].content.iter().any(|i| matches!(i, Inline::Image(_))));
            }
        }
    }
}
