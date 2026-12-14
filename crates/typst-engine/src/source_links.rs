//! Compiled link hit regions and markup-aware URL paste in the source editor.
use super::*;
use std::ops::Range;
use typst::{model::Destination, syntax::{LinkedNode, Source, SyntaxKind, ast}};

#[derive(Clone, Debug, PartialEq)]
pub enum SourceLinkTarget {
    Url(String),
    Position { page: usize, point: Point },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceLink {
    pub bounds: Rect,
    pub target: SourceLinkTarget,
}

pub(super) fn inspect(frame: &Frame, document: &typst_layout::PagedIntrospector) -> Vec<SourceLink> {
    fn walk(frame: &Frame, parent: Affine2D, document: &typst_layout::PagedIntrospector, out: &mut Vec<SourceLink>) {
        for (point, item) in frame.items() {
            let origin = Affine2D::translation(point.x.to_pt() as f32, point.y.to_pt() as f32).then(parent);
            match item {
                FrameItem::Group(group) => {
                    let t = group.transform;
                    let transform = Affine2D { sx: t.sx.get() as f32, kx: t.kx.get() as f32,
                        ky: t.ky.get() as f32, sy: t.sy.get() as f32,
                        tx: t.tx.to_pt() as f32, ty: t.ty.to_pt() as f32 };
                    walk(&group.frame, transform.then(origin), document, out);
                }
                FrameItem::Link(dest, size) => {
                    let position = |pos: typst::introspection::PagedPosition| SourceLinkTarget::Position {
                        page: pos.page.get() - 1,
                        point: Point::new(pos.point.x.to_pt() as f32, pos.point.y.to_pt() as f32),
                    };
                    let target = match dest {
                        Destination::Url(url) => SourceLinkTarget::Url(url.as_str().to_owned()),
                        Destination::Position(pos) => position(*pos),
                        Destination::Location(loc) => {
                            let Some(pos) = document.position(*loc) else { continue; };
                            position(pos)
                        }
                    };
                    let bounds = source_inspection::rectangle(origin, 0.0, 0.0, size.x.to_pt() as f32, size.y.to_pt() as f32);
                    out.push(SourceLink { bounds, target });
                }
                _ => {}
            }
        }
    }
    let mut links = Vec::new();
    walk(frame, Affine2D::IDENTITY, document, &mut links);
    links
}

/// Turn a single pasted web address into Typst markup only in running text.
/// A URL pasted into a string, existing link, or code gets pasted literally.
/// A multi-line or code snippet is never rewritten.
pub fn prepare_link_paste(source: &str, range: Range<usize>, value: &str) -> Option<String> {
    let label = value.trim_matches([' ', '\t']);
    if label.is_empty() || label.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let target = model::literal_link_target(label)?;
    if !model::url_ranges(label).iter().any(|r| *r == (0..label.len())) { return None; }
    fn is_markup(node: LinkedNode, at: usize, mut markup: bool) -> bool {
        use SyntaxKind::*;
        if node.get().cast::<ast::FuncCall>().is_some_and(|call|
            matches!(call.callee(), ast::Expr::Ident(name) if name.as_str() == "link")) {
            return false;
        }
        match node.kind() {
            Markup | ContentBlock => markup = true,
            Code | CodeBlock | Args | Math | Str | Raw | BlockComment | LineComment | Link => markup = false,
            _ => {}
        }
        let mut after_hash = false;
        for child in node.children() {
            let range = child.range();
            if range.start < at && (at < range.end || at == range.end && child.kind() == LineComment) {
                return is_markup(child, at, markup && !after_hash);
            }
            after_hash = child.kind() == Hash;
            if after_hash && at == range.end { return false; }
        }
        markup
    }
    let source = Source::detached(source);
    if ![range.start, range.end].into_iter().all(|at| is_markup(LinkedNode::new(source.root()), at, true)) { return None; }
    let start = value.len() - value.trim_start_matches([' ', '\t']).len();
    let end = start + label.len();
    Some(format!("{}{}{}", &value[..start], format_typst::literal_hyperlink(label, &target), &value[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_url_paste_in_markup_and_not_in_code_or_existing_links() {
        for source in ["", "#block[]", "See **", "#text(fill: red)[]", "#link(\"https://example.net\")[Existing] "] {
            let at = source.rfind("[]").map(|i| i + 1).unwrap_or(source.len());
            let snippet = prepare_link_paste(source, at..at, "UOL.com.br").unwrap();
            assert!(snippet.starts_with("#link(\"https://UOL.com.br\")["));
        }
        for (source, mark) in [("#link(\"https://example.net\")[Existing]", "example"),
            ("#link(\"https://example.net\")[Existing]", "xisting"), ("// comment", "comment"),
            ("#let target = \"\"", "\"\""), ("$ x + y $", "y"), ("#(state)", "tate")] {
            let at = source.find(mark).unwrap() + usize::from(mark == "\"\"");
            assert!(prepare_link_paste(source, at..at, "UOL.com.br").is_none(), "{source}");
        }
        assert!(prepare_link_paste("", 0..0, "A URL and other text\n").is_none());
    }

    #[test]
    fn preview_contains_the_old_and_pasted_links_and_real_source_carets() {
        let mut compiler = TypstTypesetter::new().with_system_fonts(false).source_preview_session(None);
        let existing = "#link(\"https://example.org\")[Existing]\n\n";
        let old = compiler.compile(existing).unwrap();
        let pasted = prepare_link_paste(existing, existing.len()..existing.len(), "UOL.com.br").unwrap();
        let source = format!("{existing}{pasted}");
        let preview = compiler.compile(&source).unwrap();
        assert_eq!(preview[0].links.len(), 2);
        assert_eq!(preview[0].links[0], old[0].links[0]);
        assert_eq!(preview[0].links[1].target, SourceLinkTarget::Url("https://UOL.com.br".into()));
        assert!(preview[0].links[1].bounds.width > 8.0);
        assert!(preview[0].carets.iter().any(|c| c.byte == source.rfind("UOL.com.br").unwrap() + "UOL.com.br".len()));
    }
}
