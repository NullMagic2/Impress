//! Editing typed on a Typst page rather than in its code.
//!
//! The page is Typst source, but a page editor must behave like Word, not
//! like a text editor on that source:
//! - In Typst markup a single newline is only a space. Enter starts a new
//!   paragraph instead: Impress writes each paragraph as `#block[...]`, so
//!   the block around the caret is split in two, the second keeping the
//!   first's settings and any styles still open at the caret (a heading, a
//!   colour, a link…). An empty paragraph is `#block[]`, which the
//!   generated-spacing rules make one line tall. Shift+Enter is Typst's
//!   line break.
//! - Replacing a selection that crosses paragraphs or styles merges them,
//!   keeping the brackets balanced: the styles open at the start are
//!   closed and those still open at the end are reopened.
//! - Backspace at the start of a paragraph (or Delete at its end) joins it
//!   to its neighbour, and next to markup they remove the nearest visible
//!   character, never a bracket or a `*`.
use typst_syntax::{LinkedNode, Side, Source, SyntaxKind};

/// One replacement in the source, and where the caret goes afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEdit {
    pub start: usize,
    pub end: usize,
    pub text: String,
    /// Caret byte offset in the edited source.
    pub caret: usize,
}

impl SourceEdit {
    pub fn apply(&self, source: &str) -> String {
        format!("{}{}{}", &source[..self.start], self.text, &source[self.end..])
    }
    fn none(caret: usize) -> Self { Self { start: caret, end: caret, text: String::new(), caret } }
}

const INDENT: &str = "\t";
/// Inline functions that can be closed and opened again around a split.
const STYLES: [&str; 14] = ["text", "heading", "title", "link", "underline", "strike",
    "overline", "highlight", "emph", "strong", "super", "sub", "smallcaps", "align"];

/// One level of markup open between a paragraph block and a position.
#[derive(Clone, Debug)]
struct Level { at: usize, open: String, close: &'static str }

/// A paragraph statement: `#block(...)[...]` or `#context block(...)[...]`.
#[derive(Clone, Debug)]
struct Block {
    /// The statement's `#` and its end.
    begin: usize,
    finish: usize,
    /// The call up to its `[`, ready to start another paragraph like it.
    opening: String,
    /// `#set`/`#show` lines at the start of the content.
    settings: Vec<String>,
    /// The visible content, without the settings and surrounding spaces.
    text_start: usize,
    text_end: usize,
    empty: bool,
}

/// What surrounds a position: its paragraph, the paragraphs next to it, and
/// the styles open between the paragraph and the position (innermost first).
struct Located { levels: Vec<Level>, block: Block, prev: Option<Block>, next: Option<Block> }

fn block_of(source: &str, statement: &LinkedNode) -> Option<Block> {
    let call = if statement.kind() == SyntaxKind::Contextual {
        statement.children().find(|c| c.kind() == SyntaxKind::FuncCall)?
    } else { statement.clone() };
    if call.kind() != SyntaxKind::FuncCall { return None; }
    let name = call.children().next().filter(|c| c.kind() == SyntaxKind::Ident)?;
    if name.get().leaf_text() != "block" { return None; }
    let args = call.children().find(|c| c.kind() == SyntaxKind::Args)?;
    let content = args.children().filter(|c| c.kind() == SyntaxKind::ContentBlock).last()?;
    let begin = statement.offset().checked_sub(1).filter(|&at| source.as_bytes()[at] == b'#')?;
    let body = content.range();
    let mut settings = Vec::new();
    let mut text_start = None;
    let mut hash = false;
    if let Some(markup) = content.children().find(|c| c.kind() == SyntaxKind::Markup) {
        for child in markup.children() {
            match child.kind() {
                SyntaxKind::Space | SyntaxKind::Parbreak => {}
                SyntaxKind::Hash => hash = true,
                SyntaxKind::SetRule | SyntaxKind::ShowRule if hash => {
                    settings.push(format!("#{}", &source[child.range()]));
                    hash = false;
                }
                _ => { text_start = Some(child.offset() - usize::from(hash)); break; }
            }
        }
    }
    let text_start = text_start.unwrap_or(body.end - 1);
    let text_end = source[..body.end - 1].trim_end().len().max(text_start);
    // Context-only values (the empty paragraph's height) cannot be copied.
    let opening = &source[call.offset()..body.start + 1];
    let opening = if opening.contains("par.leading") || statement.kind() == SyntaxKind::Contextual {
        "block[".to_owned()
    } else { opening.to_owned() };
    Some(Block { begin, finish: statement.range().end, empty: source[body.start + 1..body.end - 1].trim().is_empty(),
        opening, settings, text_start, text_end })
}

fn locate(source: &str, at: usize) -> Option<Located> {
    let parsed = Source::detached(source);
    let root = LinkedNode::new(parsed.root());
    let leaf = root.leaf_at(at, Side::Before).or_else(|| root.leaf_at(at, Side::After))?;
    let mut levels = Vec::new();
    let mut node = leaf;
    loop {
        let parent = node.parent()?.clone();
        let r = node.range();
        let inside = r.start < at && at < r.end;
        match node.kind() {
            SyntaxKind::Strong | SyntaxKind::Emph if inside => {
                let mark = if node.kind() == SyntaxKind::Strong { "*" } else { "_" };
                levels.push(Level { at: r.start, open: mark.into(), close: mark });
            }
            SyntaxKind::ContentBlock if inside => {
                // `name(args)[content]`: the call is the grandparent.
                let call = parent.parent().filter(|_| parent.kind() == SyntaxKind::Args)?.clone();
                if call.kind() != SyntaxKind::FuncCall { return None; }
                let name = call.children().next().filter(|c| c.kind() == SyntaxKind::Ident)?;
                if name.get().leaf_text() == "block" {
                    let statement = call.parent().filter(|p| p.kind() == SyntaxKind::Contextual).cloned().unwrap_or(call);
                    let block = block_of(source, &statement)?;
                    let siblings: Vec<LinkedNode> = statement.parent()?.children()
                        .filter(|c| !matches!(c.kind(), SyntaxKind::Space | SyntaxKind::Parbreak | SyntaxKind::Hash))
                        .collect();
                    let index = siblings.iter().position(|s| s.offset() == statement.offset())?;
                    let prev = index.checked_sub(1).and_then(|i| block_of(source, &siblings[i]));
                    let next = siblings.get(index + 1).and_then(|s| block_of(source, s));
                    return Some(Located { levels, block, prev, next });
                }
                if !STYLES.contains(&name.get().leaf_text().as_str()) { return None; }
                levels.push(Level { at: r.start, open: format!("#{}", &source[call.offset()..r.start + 1]), close: "]" });
            }
            _ => {}
        }
        node = parent;
    }
}

/// Shift+Enter: a line break inside the paragraph, replacing the selection.
pub fn line_break(start: usize, end: usize) -> SourceEdit {
    let (start, end) = (start.min(end), start.max(end));
    let text = "\\\n".to_owned();
    SourceEdit { start, end, caret: start + text.len(), text }
}

/// Enter: a new paragraph at the caret, replacing the selection.
pub fn paragraph_break(source: &str, start: usize, end: usize) -> SourceEdit {
    let (start, end) = (start.min(end), start.max(end));
    let plain = |at: usize, to: usize| SourceEdit { start: at, end: to, text: "\n\n".into(), caret: at + 2 };
    if !valid(source, start, end) {
        let at = start.min(source.len());
        return plain(at, at);
    }
    // Split the source with the selection already removed, then express the
    // result as one replacement of the original.
    let removed = replace_range(source, start, end, "");
    let rest = removed.apply(source);
    let Some(split) = split_block(&rest, removed.caret) else { return plain(start, end); };
    combine(source, &split.apply(&rest), split.caret, start, end)
}

/// Replaces `start..end` with `text` (typing over a selection, cutting,
/// pasting), merging paragraphs and styles the selection crosses.
pub fn replace_range(source: &str, start: usize, end: usize, text: &str) -> SourceEdit {
    let (start, end) = (start.min(end), start.max(end));
    let plain = SourceEdit { start, end, text: text.into(), caret: start + text.len() };
    if start == end || !valid(source, start, end) { return plain; }
    let (Some(a), Some(b)) = (locate(source, start), locate(source, end)) else { return plain; };
    // Styles both ends share stay open; the rest close and reopen.
    let shared = if a.block.begin == b.block.begin {
        a.levels.iter().rev().zip(b.levels.iter().rev()).take_while(|(x, y)| x.at == y.at).count()
    } else { 0 };
    // Typst opens `*`/`_` only after a non-letter and closes them only
    // before one: an empty `#[]` keeps a marker apart from a word.
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = text.to_owned();
    let last = |out: &str| out.chars().last().or_else(|| source[..start].chars().last());
    let mut closed = false;
    for level in &a.levels[..a.levels.len() - shared] { out.push_str(level.close); closed = true; }
    for level in b.levels[..b.levels.len() - shared].iter().rev() {
        if matches!(level.open.as_str(), "*" | "_") && word(last(&out)) { out.push_str("#[]"); }
        out.push_str(&level.open);
        closed = false;
    }
    if closed && matches!(out.chars().last(), Some('*' | '_')) && word(source[end..].chars().next()) { out.push_str("#[]"); }
    SourceEdit { start, end, text: out, caret: start + text.len() }
}

/// Backspace at `start..end`. `None` leaves it to the text control: an
/// ordinary character inside the text.
pub fn backspace(source: &str, start: usize, end: usize) -> Option<SourceEdit> {
    if start != end { return Some(replace_range(source, start, end, "")); }
    if !valid(source, start, end) { return None; }
    let caret = start;
    let located = locate(source, caret)?;
    let block = &located.block;
    let join = || -> SourceEdit {
        match &located.prev {
            None => SourceEdit::none(caret),
            // An empty paragraph before this one simply goes.
            Some(prev) if prev.empty => SourceEdit { start: prev.begin, end: block.begin, text: String::new(),
                caret: caret - (block.begin - prev.begin) },
            // Join from the end of the text before to the start of this
            // text, wherever the caret is in the space between.
            Some(prev) => replace_range(source, prev.text_end, caret.max(block.text_start), ""),
        }
    };
    if located.levels.is_empty() && caret <= block.text_start { return Some(join()); }
    let plain = plain_positions(source);
    let previous = source[..caret].char_indices().last()?;
    if plain(previous.0) { return None; }
    // Markup before the caret: remove the nearest visible character before it.
    for (at, ch) in source[block.text_start..caret].char_indices().rev() {
        let at = block.text_start + at;
        if plain(at) {
            return Some(SourceEdit { start: at, end: at + ch.len_utf8(), text: String::new(), caret: caret - ch.len_utf8() });
        }
    }
    Some(join())
}

/// Delete at `start..end`, like `backspace` but forwards.
pub fn delete_forward(source: &str, start: usize, end: usize) -> Option<SourceEdit> {
    if start != end { return Some(replace_range(source, start, end, "")); }
    if !valid(source, start, end) { return None; }
    let caret = start;
    let located = locate(source, caret)?;
    let block = &located.block;
    let join = || -> SourceEdit {
        match &located.next {
            None => SourceEdit::none(caret),
            Some(next) if next.empty => SourceEdit { start: block.finish, end: next.finish, text: String::new(), caret },
            Some(next) => replace_range(source, caret.min(block.text_end), next.text_start, ""),
        }
    };
    if located.levels.is_empty() && caret >= block.text_end { return Some(join()); }
    let plain = plain_positions(source);
    if plain(caret) { return None; }
    for (at, ch) in source[caret..block.text_end].char_indices() {
        let at = caret + at;
        if plain(at) { return Some(SourceEdit { start: at, end: at + ch.len_utf8(), text: String::new(), caret }); }
    }
    Some(join())
}

/// Whether the character at a byte offset is visible text, as opposed to
/// markup such as a bracket, a `#` or a `*`.
fn plain_positions(source: &str) -> impl Fn(usize) -> bool + '_ {
    let parsed = Source::detached(source);
    move |at: usize| {
        let root = LinkedNode::new(parsed.root());
        root.leaf_at(at, Side::After).is_some_and(|leaf| leaf.offset() <= at
            && matches!(leaf.kind(), SyntaxKind::Text | SyntaxKind::Space | SyntaxKind::SmartQuote)
            && leaf.parent_kind().is_some_and(|k| matches!(k, SyntaxKind::Markup | SyntaxKind::Strong | SyntaxKind::Emph)))
    }
}

fn valid(source: &str, start: usize, end: usize) -> bool {
    start <= end && end <= source.len() && source.is_char_boundary(start) && source.is_char_boundary(end)
}

/// The smallest replacement turning `source` into `target`, keeping the
/// original selection `start..end` inside the replaced range.
fn combine(source: &str, target: &str, caret: usize, start: usize, end: usize) -> SourceEdit {
    let prefix = source.bytes().zip(target.bytes()).take_while(|(a, b)| a == b).count().min(start);
    let prefix = (0..=prefix).rev().find(|&at| source.is_char_boundary(at) && target.is_char_boundary(at)).unwrap_or(0);
    let longest = (source.len() - end).min(target.len() - prefix);
    let suffix = source.bytes().rev().zip(target.bytes().rev()).take(longest).take_while(|(a, b)| a == b).count();
    let suffix = (0..=suffix).rev().find(|&n| source.is_char_boundary(source.len() - n)
        && target.is_char_boundary(target.len() - n)).unwrap_or(0);
    SourceEdit { start: prefix, end: source.len() - suffix, text: target[prefix..target.len() - suffix].to_owned(), caret }
}

fn split_block(source: &str, caret: usize) -> Option<SourceEdit> {
    let Located { levels: inner, block, .. } = locate(source, caret)?;
    let insert_new = |at: usize, text: &str, caret_in: usize| Some(SourceEdit {
        start: at, end: at, text: text.into(), caret: at + caret_in });
    // An empty paragraph: add another empty one after it.
    if block.empty { return insert_new(block.finish, "\n#block[]", "\n#block[".len()); }
    if inner.is_empty() {
        // At the very start or end of the text the new paragraph is empty.
        if caret <= block.text_start && block.settings.is_empty() {
            return insert_new(block.begin, "#block[]\n", "#block[".len());
        }
        if caret >= block.text_end {
            return insert_new(block.finish, "\n#block[]", "\n#block[".len());
        }
    }
    let mut text = String::new();
    for level in inner.iter() { text.push_str(level.close); }
    text.push_str("\n]\n#");
    text.push_str(&block.opening);
    text.push('\n');
    for rule in &block.settings { text.push_str(INDENT); text.push_str(rule); text.push('\n'); }
    text.push_str(INDENT);
    for level in inner.iter().rev() { text.push_str(&level.open); }
    // Spaces around the caret would end one half or start the other with
    // a space; the split itself already separates the words.
    let spaces = [' ', '\t'];
    let back = source[..caret].len() - source[..caret].trim_end_matches(spaces).len();
    let start = (caret - back).max(block.text_start);
    let skip = source[caret..].len() - source[caret..].trim_start_matches(spaces).len();
    Some(SourceEdit { start, end: caret + skip, caret: start + text.len(), text })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enter(source: &str, at: &str) -> (String, usize) {
        let caret = source.find(at).unwrap() + at.len();
        let edit = paragraph_break(source, caret, caret);
        (edit.apply(source), edit.caret)
    }

    fn ok(source: &str) -> bool { Source::detached(source).root().errors_and_warnings().0.is_empty() }

    #[test]
    fn enter_splits_the_paragraph_block_keeping_its_settings() {
        let source = "#block(above: 6pt)[\n\t#set align(center)\n\tContents here\n]\n";
        let (out, caret) = enter(source, "Cont");
        assert_eq!(out, "#block(above: 6pt)[\n\t#set align(center)\n\tCont\n]\n#block(above: 6pt)[\n\t#set align(center)\n\tents here\n]\n");
        assert_eq!(&out[caret..caret + 4], "ents");
    }

    #[test]
    fn styles_open_at_the_caret_close_and_reopen() {
        let source = "#block[\n\t#heading(level: 1, numbering: none)[Big *bold* title]\n]";
        let (out, _) = enter(source, "*bo");
        assert_eq!(out, "#block[\n\t#heading(level: 1, numbering: none)[Big *bo*]\n]\n#block[\n\t#heading(level: 1, numbering: none)[*ld* title]\n]");
    }

    #[test]
    fn enter_at_either_end_or_in_an_empty_paragraph_adds_an_empty_one() {
        let source = "#block[\n\tText\n]";
        let (out, caret) = enter(source, "Text");
        assert_eq!(out, "#block[\n\tText\n]\n#block[]");
        assert_eq!(&out[caret - 7..caret], "#block[");
        let (out, _) = enter(source, "#block[\n\t");
        assert_eq!(out, "#block[]\n#block[\n\tText\n]");
        let (out, _) = enter("#context block(height: 1em + par.leading)[]", "leading)[");
        assert_eq!(out, "#context block(height: 1em + par.leading)[]\n#block[]");
    }

    #[test]
    fn a_selection_is_replaced_and_plain_markup_gets_a_blank_line() {
        let source = "#block[\n\tone two three\n]";
        let start = source.find("two").unwrap();
        let edit = paragraph_break(source, start, start + 4);
        assert_eq!(edit.apply(source), "#block[\n\tone\n]\n#block[\n\tthree\n]");
        let edit = paragraph_break("Hello world", 5, 5);
        assert_eq!(edit.apply("Hello world"), "Hello\n\n world");
        assert_eq!(line_break(1, 1).apply("ab"), "a\\\nb");
    }

    #[test]
    fn typing_over_a_selection_across_paragraphs_merges_them() {
        let source = "#block[\n\tFirst one\n]\n#block[\n\t#set align(center)\n\tSecond *bold* end\n]";
        let (start, end) = (source.find("one").unwrap(), source.find("old").unwrap());
        let edit = replace_range(source, start, end, "X");
        let out = edit.apply(source);
        assert_eq!(out, "#block[\n\tFirst X#[]*old* end\n]");
        assert!(ok(&out));
        assert_eq!(&out[edit.caret - 1..edit.caret], "X");
        // Out of a style straight into a word.
        let s3 = "#block[\n\tsome *bold*\n]\n#block[\n\tnext\n]";
        let e3 = replace_range(s3, s3.find("ld*").unwrap(), s3.find("ext").unwrap(), "");
        assert_eq!(e3.apply(s3), "#block[\n\tsome *bo*#[]ext\n]");
        assert!(ok(&e3.apply(s3)));
        // Inside one style, a plain replacement.
        let s2 = "#block[\n\tab *cdef* g\n]";
        let e2 = replace_range(s2, s2.find("de").unwrap(), s2.find("f*").unwrap(), "Z");
        assert_eq!(e2.apply(s2), "#block[\n\tab *cZf* g\n]");
    }

    #[test]
    fn backspace_and_delete_join_paragraphs_and_skip_markup() {
        let source = "#block[\n\tOne\n]\n#block[\n\tTwo\n]";
        let at = source.find("Two").unwrap();
        let edit = backspace(source, at, at).unwrap();
        assert_eq!(edit.apply(source), "#block[\n\tOneTwo\n]");
        // From the start of the source line, before the indent: the same join.
        let line = source.find("\tTwo").unwrap();
        assert_eq!(backspace(source, line, line).unwrap().apply(source), "#block[\n\tOneTwo\n]");
        let at = source.find("One").unwrap() + 3;
        assert_eq!(delete_forward(source, at, at).unwrap().apply(source), "#block[\n\tOneTwo\n]");
        // The first paragraph's start: nothing before it to join.
        let first = source.find("One").unwrap();
        assert_eq!(backspace(source, first, first), Some(SourceEdit::none(first)));
        // An empty paragraph before goes away.
        let s = "#block[\n\tA\n]\n#context block(height: 1em + par.leading)[]\n#block[\n\tB\n]";
        let at = s.find('B').unwrap();
        assert_eq!(backspace(s, at, at).unwrap().apply(s), "#block[\n\tA\n]\n#block[\n\tB\n]");
        // Ordinary characters are left to the text control.
        let mid = source.find("ne").unwrap();
        assert_eq!(backspace(source, mid, mid), None);
        // After a closing `*`: the `d` goes, not the star.
        let s = "#block[\n\tsome *bold* x\n]";
        let at = s.find("* x").unwrap() + 1;
        let edit = backspace(s, at, at).unwrap();
        assert_eq!(edit.apply(s), "#block[\n\tsome *bol* x\n]");
        assert_eq!(edit.caret, at - 1);
    }
}
