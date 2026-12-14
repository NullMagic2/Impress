//! Ribbon formatting applied to Typst source, for the Split view's page.
//!
//! There the page is compiled from the source, so the ribbon edits the
//! source the way a person would: the selected text is wrapped in
//! `#text(…)[…]`, `#underline[…]` or `#highlight(…)[…]`, one wrapper per
//! stretch of text, never across a paragraph or half of another call. An
//! existing wrapper around exactly that text is changed in place, and the
//! same setting inside the selection is removed so the new one shows.
//! Paragraph alignment is a `#set align(…)` rule at the start of each
//! paragraph's `#block[…]`, and page setup is the `#set page(…)` rule.
use std::ops::Range;
use typst_syntax::{LinkedNode, Side, Source, SyntaxKind};

use crate::SourceEdit;

/// A source edit and the selection to show afterwards, in edited bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatEdit {
    pub edit: SourceEdit,
    pub selection: Range<usize>,
}

/// A character format from the ribbon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharFormat {
    /// One `text` setting, such as `weight: "bold"` or `size: 12pt`.
    /// `value` is Typst code.
    Text { key: &'static str, value: String },
    /// `#highlight(fill: …)`, or no highlight.
    Highlight(Option<String>),
    /// `#underline[…]` or `#strike[…]`, on or off.
    Line { func: &'static str, on: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceAlign { Left, Center, Right, Justify }

/// Page size and margins in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    pub width_mm: f32,
    pub height_mm: f32,
    pub left_mm: f32,
    pub right_mm: f32,
    pub top_mm: f32,
    pub bottom_mm: f32,
}

/// Values that undo a text setting: these only wrap text that is
/// otherwise formatted that way.
const RESETS: [&str; 2] = ["\"regular\"", "\"normal\""];
/// Calls that are part of a line of text rather than a paragraph of their own.
const INLINE: [&str; 20] = ["text", "heading", "title", "link", "underline", "strike", "overline",
    "highlight", "emph", "strong", "super", "sub", "smallcaps", "box", "h", "linebreak", "footnote",
    "ref", "cite", "sym"];

struct Edit { start: usize, end: usize, text: String }
fn insert(at: usize, text: impl Into<String>) -> Edit { Edit { start: at, end: at, text: text.into() } }
fn delete(range: Range<usize>) -> Edit { Edit { start: range.start, end: range.end, text: String::new() } }

/// A `#name(args)[body]` call in markup.
struct Call {
    hash: usize,
    /// From the end of the name to the content block: `(…)` or nothing.
    args_span: Range<usize>,
    args: Vec<(Option<String>, String)>,
    /// The content block, brackets included.
    content: Range<usize>,
    /// The body without surrounding spaces.
    body: Range<usize>,
}

impl Call {
    fn inner(&self) -> Range<usize> { self.content.start + 1..self.content.end - 1 }
    fn opening<'a>(&self, source: &'a str) -> &'a str { &source[self.hash..self.content.start + 1] }
    fn unwrap(&self) -> [Edit; 2] {
        [delete(self.hash..self.content.start + 1), delete(self.content.end - 1..self.content.end)]
    }
    fn with_arg(&self, key: &str, value: Option<&str>) -> Edit {
        let mut args: Vec<String> = Vec::new();
        let mut set = false;
        for (name, text) in &self.args {
            if name.as_deref() == Some(key) {
                if let Some(value) = value { args.push(format!("{key}: {value}")); }
                set = true;
            } else { args.push(text.clone()); }
        }
        if !set { if let Some(value) = value { args.push(format!("{key}: {value}")); } }
        let text = if args.is_empty() { String::new() } else { format!("({})", args.join(", ")) };
        Edit { start: self.args_span.start, end: self.args_span.end, text }
    }
    fn has(&self, key: &str) -> bool { self.args.iter().any(|(name, _)| name.as_deref() == Some(key)) }
}

fn name_of(call: &LinkedNode) -> Option<String> {
    call.children().next().filter(|c| c.kind() == SyntaxKind::Ident).map(|c| c.get().leaf_text().to_string())
}

fn args_list(args: &LinkedNode, source: &str) -> Vec<(Option<String>, String)> {
    args.children().filter(|c| !matches!(c.kind(), SyntaxKind::LeftParen | SyntaxKind::RightParen
        | SyntaxKind::Comma | SyntaxKind::Space | SyntaxKind::ContentBlock)
        && !c.kind().is_trivia())
        .map(|c| {
            let name = (c.kind() == SyntaxKind::Named).then(|| c.children().next().map(|n| n.get().leaf_text().to_string())).flatten();
            (name, source[c.range()].to_owned())
        }).collect()
}

fn call_of(source: &str, node: &LinkedNode) -> Option<Call> {
    if node.kind() != SyntaxKind::FuncCall { return None; }
    let hash = node.offset().checked_sub(1).filter(|&at| source.as_bytes()[at] == b'#')?;
    let name = node.children().next().filter(|c| c.kind() == SyntaxKind::Ident)?;
    let args = node.children().find(|c| c.kind() == SyntaxKind::Args)?;
    // Only `name(…)[…]` and `name[…]`: one content block, last.
    let blocks: Vec<_> = args.children().filter(|c| c.kind() == SyntaxKind::ContentBlock).collect();
    let [content] = blocks.as_slice() else { return None; };
    if content.range().end != node.range().end { return None; }
    let content = content.range();
    let inner = &source[content.start + 1..content.end - 1];
    let lead = inner.len() - inner.trim_start().len();
    let body_start = content.start + 1 + lead;
    let body = body_start..(body_start + inner.trim().len());
    Some(Call { hash, args_span: name.range().end..content.start, args: args_list(&args, source), content, body })
}

fn calls_named(source: &str, root: &LinkedNode, name: &str) -> Vec<Call> {
    let mut out = Vec::new();
    fn visit(source: &str, node: &LinkedNode, name: &str, out: &mut Vec<Call>) {
        if node.kind() == SyntaxKind::FuncCall && name_of(node).as_deref() == Some(name) {
            if let Some(call) = call_of(source, node) { out.push(call); }
        }
        for child in node.children() { visit(source, &child, name, out); }
    }
    visit(source, root, name, &mut out);
    out
}

fn nodes_of(root: &LinkedNode, kind: SyntaxKind) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    fn visit(node: &LinkedNode, kind: SyntaxKind, out: &mut Vec<Range<usize>>) {
        if node.kind() == kind { out.push(node.range()); }
        for child in node.children() { visit(&child, kind, out); }
    }
    visit(root, kind, &mut out);
    out
}

fn inline(node: &LinkedNode) -> bool {
    match node.kind() {
        SyntaxKind::Strong | SyntaxKind::Emph => true,
        SyntaxKind::FuncCall => name_of(node).is_some_and(|n| INLINE.contains(&n.as_str())),
        _ => false,
    }
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool { a.start.max(b.start) < a.end.min(b.end) }

/// The stretches of text in `selection` that one wrapper each can hold.
fn runs(source: &str, root: &LinkedNode, selection: &Range<usize>) -> Vec<Range<usize>> {
    fn walk(source: &str, node: &LinkedNode, s: &Range<usize>, out: &mut Vec<Range<usize>>) {
        if node.kind() == SyntaxKind::Markup { return markup(source, node, s, out); }
        for child in node.children() {
            if overlaps(&child.range(), s) { walk(source, &child, s, out); }
        }
    }
    fn markup(source: &str, node: &LinkedNode, s: &Range<usize>, out: &mut Vec<Range<usize>>) {
        let kids: Vec<LinkedNode> = node.children().collect();
        let mut run: Option<Range<usize>> = None;
        let flush = |run: &mut Option<Range<usize>>, out: &mut Vec<Range<usize>>| {
            if let Some(r) = run.take().and_then(|r| trimmed(source, r)) { out.push(r); }
        };
        let mut i = 0;
        while i < kids.len() {
            let start = kids[i].offset();
            if kids[i].kind() == SyntaxKind::Hash && i + 1 < kids.len() { i += 1; }
            let unit = &kids[i];
            i += 1;
            let r = start..unit.range().end;
            if !overlaps(&r, s) { flush(&mut run, out); continue; }
            let inside = s.start <= r.start && r.end <= s.end;
            let mut extend = |a: usize, b: usize| run = Some(run.as_ref().map_or(a, |x| x.start)..b);
            match unit.kind() {
                SyntaxKind::Text | SyntaxKind::Space => extend(r.start.max(s.start), r.end.min(s.end)),
                SyntaxKind::Escape | SyntaxKind::Shorthand | SyntaxKind::SmartQuote | SyntaxKind::Linebreak
                    | SyntaxKind::Raw | SyntaxKind::Equation | SyntaxKind::Link | SyntaxKind::Ref => extend(r.start, r.end),
                _ if inline(unit) && inside => extend(r.start, r.end),
                _ => { flush(&mut run, out); walk(source, unit, s, out); }
            }
        }
        flush(&mut run, out);
    }
    let mut out = Vec::new();
    walk(source, root, selection, &mut out);
    out
}

/// A run without the spaces around it; a closing line break keeps the
/// space that makes it one.
fn trimmed(source: &str, r: Range<usize>) -> Option<Range<usize>> {
    let text = &source[r.clone()];
    let start = r.start + (text.len() - text.trim_start().len());
    let mut end = r.start + text.trim_end().len();
    if start >= end { return None; }
    if source[..end].ends_with('\\') {
        if let Some(c) = source[end..].chars().next().filter(|c| c.is_whitespace()) { end += c.len_utf8(); }
    }
    Some(start..end)
}

/// The word around a caret, when nothing is selected.
fn word_at(source: &str, at: usize) -> Option<Range<usize>> {
    let parsed = Source::detached(source);
    let root = LinkedNode::new(parsed.root());
    let leaf = [Side::Before, Side::After].into_iter().filter_map(|side| root.leaf_at(at, side))
        .find(|leaf| leaf.kind() == SyntaxKind::Text)?;
    let r = leaf.range();
    let word = |c: char| c.is_alphanumeric() || c == '\'' || c == '-';
    let start = source[r.start..at].char_indices().rev().take_while(|(_, c)| word(*c)).last().map_or(at, |(i, _)| r.start + i);
    let end = at + source[at..r.end].char_indices().find(|(_, c)| !word(*c)).map_or(r.end - at, |(i, _)| i);
    (start < end).then_some(start..end)
}

fn selection_or_word(source: &str, start: usize, end: usize) -> Option<Range<usize>> {
    let (start, end) = (start.min(end), start.max(end));
    if end > source.len() || !source.is_char_boundary(start) || !source.is_char_boundary(end) { return None; }
    if start < end { Some(start..end) } else { word_at(source, start) }
}

/// Whether something around `run` other than calls being changed gives it
/// the setting: a strong or emphasised span, a heading, or a `#func(key: …)`.
fn enclosed(source: &str, root: &LinkedNode, run: &Range<usize>, func: &str, key: &str) -> bool {
    let Some(mut node) = root.leaf_at(run.start, Side::After) else { return false; };
    while let Some(parent) = node.parent().cloned() {
        node = parent;
        let r = node.range();
        if !(r.start < run.start || r.end > run.end) { continue; }
        let hit = match node.kind() {
            SyntaxKind::Strong => key == "weight",
            SyntaxKind::Emph => key == "style",
            SyntaxKind::Heading => key == "weight",
            SyntaxKind::FuncCall => name_of(&node).is_some_and(|n| n == func)
                && call_of(source, &node).is_some_and(|c| c.has(key) && overlaps(&c.inner(), run)),
            _ => false,
        };
        if hit { return true; }
    }
    false
}

/// After a closing `]`, a following `(`, `[` or `.name` would continue the
/// call: those characters are escaped.
fn guard_after(source: &str, at: usize, edits: &mut Vec<Edit>) {
    let mut chars = source[at..].chars();
    let next = chars.next();
    let escape = match next {
        Some('(' | '[') => true,
        Some('.') => chars.next().is_some_and(char::is_alphanumeric),
        _ => false,
    };
    if escape { edits.push(Edit { start: at, end: at + 1, text: format!("\\{}", next.unwrap_or_default()) }); }
}

fn wrap(source: &str, run: &Range<usize>, open: &str, edits: &mut Vec<Edit>) {
    edits.push(insert(run.start, open));
    edits.push(insert(run.end, "]"));
    guard_after(source, run.end, edits);
}

/// Applies a character format to the selection (or the word at the caret).
pub fn format_characters(source: &str, start: usize, end: usize, format: &CharFormat) -> Option<FormatEdit> {
    let selection = selection_or_word(source, start, end)?;
    let parsed = Source::detached(source);
    let root = LinkedNode::new(parsed.root());
    let runs = runs(source, &root, &selection);
    if runs.is_empty() { return None; }
    let within = |r: &Range<usize>| selection.start <= r.start && r.end <= selection.end;
    let mut edits = Vec::new();
    match format {
        CharFormat::Text { key, value } => setting(source, &root, &runs, &selection, "text", key, Some(value), &mut edits),
        CharFormat::Highlight(Some(fill)) => setting(source, &root, &runs, &selection, "highlight", "fill", Some(fill), &mut edits),
        CharFormat::Highlight(None) => lines_off(source, &root, &selection, "highlight", &mut edits),
        CharFormat::Line { func, on: true } => {
            let calls = calls_named(source, &root, func);
            for run in &runs {
                if calls.iter().any(|c| c.body == *run) { continue; }
                // The same line inside the selection is now redundant.
                for call in calls.iter().filter(|c| within(&c.body) && run.start <= c.hash && c.content.end <= run.end) {
                    edits.extend(call.unwrap());
                }
                wrap(source, run, &format!("#{func}["), &mut edits);
            }
        }
        CharFormat::Line { func, on: false } => lines_off(source, &root, &selection, func, &mut edits),
    }
    finish(source, edits, selection)
}

/// Sets `func`'s `key` on each run: in place where a call already wraps
/// exactly that run, else in a new wrapper; the same setting on calls inside
/// the selection is removed.
#[allow(clippy::too_many_arguments)]
fn setting(source: &str, root: &LinkedNode, runs: &[Range<usize>], selection: &Range<usize>,
    func: &str, key: &str, value: Option<&String>, edits: &mut Vec<Edit>) {
    let calls = calls_named(source, root, func);
    let reset = value.is_some_and(|v| RESETS.contains(&v.as_str()));
    let mut exact = Vec::new();
    for run in runs {
        if let Some(index) = calls.iter().position(|c| c.body == *run) {
            exact.push(index);
            let call = &calls[index];
            // A reset on a wrapper that only set this goes with it.
            if reset && call.args.len() == 1 && call.has(key) && !enclosed(source, root, &(call.hash..call.content.end), func, key) {
                edits.extend(call.unwrap());
            } else if reset && !enclosed(source, root, &(call.hash..call.content.end), func, key) {
                edits.push(call.with_arg(key, None));
            } else {
                edits.push(call.with_arg(key, value.map(String::as_str)));
            }
            continue;
        }
        if reset && !enclosed(source, root, run, func, key) { continue; }
        let value = value.map(String::as_str).unwrap_or_default();
        wrap(source, run, &format!("#{func}({key}: {value})["), edits);
    }
    let inside = |r: &Range<usize>| selection.start <= r.start && r.end <= selection.end;
    for (index, call) in calls.iter().enumerate() {
        if exact.contains(&index) || !call.has(key) || !inside(&call.body) || call.body.is_empty() { continue; }
        if call.args.len() == 1 { edits.extend(call.unwrap()); } else { edits.push(call.with_arg(key, None)); }
    }
    // `*bold*` and `_italic_` inside the selection take the new setting.
    let marks = match (func, key) {
        ("text", "weight") => nodes_of(root, SyntaxKind::Strong),
        ("text", "style") => nodes_of(root, SyntaxKind::Emph),
        _ => Vec::new(),
    };
    for mark in marks.into_iter().filter(|m| inside(m) && m.end - m.start >= 2) {
        edits.push(delete(mark.start..mark.start + 1));
        edits.push(delete(mark.end - 1..mark.end));
    }
}

/// Removes `func` from the selection: calls inside it are unwrapped, and a
/// call crossing it is closed before it and opened again after it.
fn lines_off(source: &str, root: &LinkedNode, selection: &Range<usize>, func: &str, edits: &mut Vec<Edit>) {
    for call in calls_named(source, root, func) {
        let inner = call.inner();
        if !overlaps(&inner, selection) && call.body != *selection { continue; }
        if selection.start <= call.body.start && call.body.end <= selection.end {
            edits.extend(call.unwrap());
            continue;
        }
        let a = selection.start.max(inner.start);
        let b = selection.end.min(inner.end);
        let opening = call.opening(source).to_owned();
        if a <= call.body.start {
            edits.push(delete(call.hash..call.content.start + 1));
            edits.push(insert(b, opening));
        } else if b >= call.body.end {
            edits.push(delete(call.content.end - 1..call.content.end));
            edits.push(insert(a, "]"));
            guard_after(source, a, edits);
        } else {
            edits.push(insert(a, "]"));
            edits.push(insert(b, opening));
        }
    }
}

/// Where a position lands after the edits. Text inserted right at it goes
/// before it when `after_inserts`.
fn map(edits: &[Edit], p: usize, after_inserts: bool) -> usize {
    let mut delta: isize = 0;
    for e in edits {
        let grow = e.text.len() as isize - (e.end - e.start) as isize;
        if e.end < p || (e.end == p && e.start < p) || (e.start == p && e.end == p && after_inserts) { delta += grow; }
        else if e.start < p && p < e.end { return (e.start as isize + delta) as usize + e.text.len().min(p - e.start); }
    }
    (p as isize + delta) as usize
}

fn finish(source: &str, mut edits: Vec<Edit>, selection: Range<usize>) -> Option<FormatEdit> {
    if edits.is_empty() { return None; }
    // Deletions starting where something is inserted go after the insertion.
    edits.sort_by_key(|e| (e.start, e.end));
    if edits.windows(2).any(|w| w[1].start < w[0].end) { return None; }
    let mut out = String::with_capacity(source.len() + 64);
    let mut at = 0;
    for e in &edits {
        out.push_str(&source[at..e.start]);
        out.push_str(&e.text);
        at = e.end;
    }
    out.push_str(&source[at..]);
    let first = edits.first()?.start;
    let last = edits.iter().map(|e| e.end).max()?;
    let tail = source.len() - last;
    let selection = map(&edits, selection.start, true)..map(&edits, selection.end, false);
    let selection = selection.start.min(selection.end)..selection.end;
    let edit = SourceEdit { start: first, end: last, text: out[first..out.len() - tail].to_owned(), caret: selection.end };
    Some(FormatEdit { edit, selection })
}

/// A `#set name(…)` rule: where it is and its arguments.
struct Rule { range: Range<usize>, args: Vec<(Option<String>, String)> }

fn rules_in(source: &str, markup: &LinkedNode, target: &str) -> Vec<Rule> {
    let kids: Vec<LinkedNode> = markup.children().collect();
    let mut out = Vec::new();
    for (i, kid) in kids.iter().enumerate() {
        if kid.kind() != SyntaxKind::SetRule { continue; }
        let Some(name) = kid.children().find(|c| c.kind() == SyntaxKind::Ident) else { continue; };
        if name.get().leaf_text() != target { continue; }
        let args = kid.children().find(|c| c.kind() == SyntaxKind::Args).map(|a| args_list(&a, source)).unwrap_or_default();
        let hash = i.checked_sub(1).filter(|&h| kids[h].kind() == SyntaxKind::Hash).map(|h| kids[h].offset());
        out.push(Rule { range: hash.unwrap_or(kid.offset())..kid.range().end, args });
    }
    out
}

fn rule_text(target: &str, args: &[(Option<String>, String)], key: &str, value: &str) -> String {
    let mut list: Vec<String> = Vec::new();
    let mut set = false;
    for (name, text) in args {
        if name.as_deref() == Some(key) { list.push(format!("{key}: {value}")); set = true; } else { list.push(text.clone()); }
    }
    if !set { list.push(format!("{key}: {value}")); }
    format!("#set {target}({})", list.join(", "))
}

/// Sets the alignment of the paragraphs the selection touches.
pub fn align_paragraphs(source: &str, start: usize, end: usize, align: SourceAlign) -> Option<FormatEdit> {
    let (start, end) = (start.min(end), start.max(end));
    if end > source.len() { return None; }
    let selection = start..end;
    let touches = |r: &Range<usize>| r.start <= selection.end && selection.start <= r.end;
    let parsed = Source::detached(source);
    let root = LinkedNode::new(parsed.root());
    let value = match align { SourceAlign::Left | SourceAlign::Justify => "left", SourceAlign::Center => "center", SourceAlign::Right => "right" };
    let justify = align == SourceAlign::Justify;
    let mut edits = Vec::new();

    // Paragraph blocks: their innermost markup holding the selection.
    let mut blocks: Vec<(Range<usize>, LinkedNode, Option<Call>)> = Vec::new();
    fn find_blocks<'a>(source: &str, node: &LinkedNode<'a>, out: &mut Vec<(Range<usize>, LinkedNode<'a>, Option<Call>)>) {
        if node.kind() == SyntaxKind::FuncCall && name_of(node).as_deref() == Some("block") {
            if let Some(markup) = node.children().find(|c| c.kind() == SyntaxKind::Args)
                .and_then(|a| a.children().filter(|c| c.kind() == SyntaxKind::ContentBlock).last())
                .and_then(|c| c.children().find(|c| c.kind() == SyntaxKind::Markup)) {
                out.push((node.range(), markup, call_of(source, node)));
            }
        }
        for child in node.children() { find_blocks(source, &child, out); }
    }
    find_blocks(source, &root, &mut blocks);
    let blocks: Vec<_> = blocks.iter().filter(|(_, m, _)| touches(&m.range())).collect();
    let innermost: Vec<_> = blocks.iter().filter(|(outer, _, _)| !blocks.iter().any(|(inner, _, _)| inner != outer
        && outer.start <= inner.start && inner.end <= outer.end)).collect();
    for (_, markup, call) in innermost {
        // A block is only as wide as its text: aligned lines need the full width.
        if let Some(call) = call.as_ref().filter(|c| !c.has("width") && align != SourceAlign::Left) {
            edits.push(call.with_arg("width", Some("100%")));
        }
        let aligns = rules_in(source, markup, "align");
        let pars = rules_in(source, markup, "par");
        let text = format!("#set align({value})");
        let mut add = Vec::new();
        match aligns.last() {
            Some(rule) => edits.push(Edit { start: rule.range.start, end: rule.range.end, text }),
            None => add.push(text),
        }
        let justified = pars.iter().any(|r| r.args.iter().any(|(n, v)| n.as_deref() == Some("justify") && v.contains("true")));
        match pars.last() {
            Some(rule) if justify || justified => edits.push(Edit { start: rule.range.start, end: rule.range.end,
                text: rule_text("par", &rule.args, "justify", if justify { "true" } else { "false" }) }),
            None if justify => add.push("#set par(justify: true)".into()),
            _ => {}
        }
        if add.is_empty() { continue; }
        // New rules go after the paragraph's own rules, before its text.
        let kids: Vec<LinkedNode> = markup.children().collect();
        let rule = |k: SyntaxKind| matches!(k, SyntaxKind::SetRule | SyntaxKind::ShowRule);
        let first_text = (0..kids.len()).find(|&i| match kids[i].kind() {
            SyntaxKind::Space | SyntaxKind::Parbreak => false,
            SyntaxKind::Hash => !kids.get(i + 1).is_some_and(|next| rule(next.kind())),
            kind => !rule(kind),
        });
        let at = first_text.map_or(markup.range().end, |i| kids[i].offset());
        let line_start = source[..at].rfind('\n').map_or(0, |i| i + 1);
        let indent = &source[line_start..at];
        let text = if indent.chars().all(|c| c == ' ' || c == '\t') && line_start > markup.offset() {
            add.iter().map(|rule| format!("{rule}\n{indent}")).collect::<String>()
        } else {
            add.iter().map(|rule| format!("\n\t{rule}")).collect::<String>() + "\n\t"
        };
        edits.push(insert(at, text));
    }

    // Text outside any block becomes a block of its own.
    if let Some(markup) = root.children().next().filter(|_| root.kind() == SyntaxKind::Markup).map(|_| root.clone()) {
        let mut rules = vec![format!("#set align({value})")];
        if justify { rules.push("#set par(justify: true)".into()); }
        for span in bare_paragraphs(source, &markup).into_iter().filter(|s| touches(s)) {
            let mut text = String::from(if align == SourceAlign::Left { "#block[\n" } else { "#block(width: 100%)[\n" });
            for rule in &rules { text.push('\t'); text.push_str(rule); text.push('\n'); }
            text.push('\t');
            text.push_str(&source[span.clone()]);
            text.push_str("\n]");
            edits.push(Edit { start: span.start, end: span.end, text });
        }
    }
    finish(source, edits, selection)
}

/// Paragraphs written straight into the top-level markup.
fn bare_paragraphs(source: &str, markup: &LinkedNode) -> Vec<Range<usize>> {
    let kids: Vec<LinkedNode> = markup.children().collect();
    let mut out = Vec::new();
    let mut run: Option<Range<usize>> = None;
    let push = |run: &mut Option<Range<usize>>, out: &mut Vec<Range<usize>>| {
        if let Some(r) = run.take().and_then(|r| trimmed(source, r)) { out.push(r); }
    };
    let mut i = 0;
    while i < kids.len() {
        let start = kids[i].offset();
        if kids[i].kind() == SyntaxKind::Hash && i + 1 < kids.len() { i += 1; }
        let unit = &kids[i];
        i += 1;
        let text = matches!(unit.kind(), SyntaxKind::Text | SyntaxKind::Space | SyntaxKind::Escape | SyntaxKind::Shorthand
            | SyntaxKind::SmartQuote | SyntaxKind::Linebreak | SyntaxKind::Raw | SyntaxKind::Equation | SyntaxKind::Link
            | SyntaxKind::Ref) || inline(unit) && name_of(unit).is_none_or(|n| n != "heading" && n != "title");
        if text { run = Some(run.as_ref().map_or(start, |r| r.start)..unit.range().end); } else { push(&mut run, &mut out); }
    }
    push(&mut run, &mut out);
    // Only spaces between two statements are not a paragraph.
    out.into_iter().filter(|r| !source[r.clone()].trim().is_empty()).collect()
}

fn mm(value: f32) -> String { format!("{}mm", (value * 100.0).round() / 100.0) }

/// Sets the page size and margins in the source's `#set page(…)` rule,
/// adding one before the content when there is none.
pub fn set_page(source: &str, page: PageSetup, selection: Range<usize>) -> Option<FormatEdit> {
    let parsed = Source::detached(source);
    let root = LinkedNode::new(parsed.root());
    let margin = format!("(left: {}, right: {}, top: {}, bottom: {})",
        mm(page.left_mm), mm(page.right_mm), mm(page.top_mm), mm(page.bottom_mm));
    // The rule of the section holding the selection: the last before it.
    let rules = rules_in(source, &root, "page");
    let at = rules.iter().rposition(|rule| rule.range.start <= selection.start).unwrap_or(0);
    let edit = match rules.into_iter().nth(at) {
        Some(rule) => {
            let mut args = rule.args;
            for (key, value) in [("width", mm(page.width_mm)), ("height", mm(page.height_mm)), ("margin", margin)] {
                let text = rule_text("page", &args, key, &value);
                args = vec![];
                // Re-read the arguments from the rule built so far.
                let inner = &text["#set page(".len()..text.len() - 1];
                args.extend(split_args(inner));
            }
            let list: Vec<String> = args.into_iter().map(|(_, t)| t).collect();
            let inline = format!("#set page({})", list.join(", "));
            // A rule with a header or footer keeps one argument per line.
            let text = if !source[rule.range.clone()].contains('\n') { inline } else {
                format!("#set page(\n{}\n)", list.iter().map(|arg| format!("\t{arg},")).collect::<Vec<_>>().join("\n"))
            };
            Edit { start: rule.range.start, end: rule.range.end, text }
        }
        None => {
            // After leading comments and blank lines.
            let mut at = 0;
            for line in source.split_inclusive('\n') {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with("//") { at += line.len(); } else { break; }
            }
            insert(at, format!("#set page(width: {}, height: {}, margin: {margin})\n", mm(page.width_mm), mm(page.height_mm)))
        }
    };
    finish(source, vec![edit], selection)
}

/// Splits `a: 1, b: (x: 2, y: 3)` into its top-level arguments.
fn split_args(text: &str) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    let (mut depth, mut quoted, mut start) = (0i32, false, 0);
    let mut push = |piece: &str| {
        let piece = piece.trim();
        if piece.is_empty() { return; }
        let name = piece.split_once(':').map(|(n, _)| n.trim()).filter(|n| n.chars().all(|c| c.is_alphanumeric() || c == '-')).map(str::to_owned);
        out.push((name, piece.to_owned()));
    };
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => depth += 1,
            ')' | ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => { push(&text[start..i]); start = i + 1; }
            _ => {}
        }
    }
    push(&text[start..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(source: &str) -> bool { Source::detached(source).root().errors_and_warnings().0.is_empty() }
    fn run(source: &str, selected: &str, format: CharFormat) -> (String, String) {
        let start = source.find(selected).unwrap();
        let edit = format_characters(source, start, start + selected.len(), &format).expect("an edit");
        let out = edit.edit.apply(source);
        assert!(ok(&out), "{out}");
        let shown = out[edit.selection.clone()].to_owned();
        (out, shown)
    }
    fn bold(on: bool) -> CharFormat { CharFormat::Text { key: "weight", value: if on { "\"bold\"" } else { "\"regular\"" }.into() } }

    #[test]
    fn bold_wraps_the_selection_inside_its_paragraph_and_keeps_it_selected() {
        let source = "#block[\n\tHello brave world\n]\n";
        let (out, shown) = run(source, "brave", bold(true));
        assert_eq!(out, "#block[\n\tHello #text(weight: \"bold\")[brave] world\n]\n");
        assert_eq!(shown, "brave");
        // Off again removes the wrapper instead of nesting another.
        let start = out.find("brave").unwrap();
        let edit = format_characters(&out, start, start + 5, &bold(false)).unwrap();
        assert_eq!(edit.edit.apply(&out), source);
    }

    #[test]
    fn a_selection_across_paragraphs_gets_one_wrapper_per_paragraph() {
        let source = "#block[\n\tOne two\n]\n#block[\n\tThree four\n]\naaaa\n";
        let start = source.find("two").unwrap();
        let end = source.find("aa").unwrap() + 2;
        let edit = format_characters(source, start, end, &CharFormat::Text { key: "size", value: "14pt".into() }).unwrap();
        let out = edit.edit.apply(source);
        assert!(ok(&out));
        assert_eq!(out, "#block[\n\tOne #text(size: 14pt)[two]\n]\n#block[\n\t#text(size: 14pt)[Three four]\n]\n#text(size: 14pt)[aa]aa\n");
    }

    #[test]
    fn a_new_size_replaces_the_old_one_instead_of_nesting() {
        let source = "#block[\n\tA #text(size: 12pt, fill: red)[big] word\n]\n";
        let (out, _) = run(source, "big", CharFormat::Text { key: "size", value: "13pt".into() });
        assert_eq!(out, "#block[\n\tA #text(size: 13pt, fill: red)[big] word\n]\n");
        // A wider selection takes the size off the inner call.
        let (out, _) = run(source, "A #text(size: 12pt, fill: red)[big] word", CharFormat::Text { key: "size", value: "9pt".into() });
        assert_eq!(out, "#block[\n\t#text(size: 9pt)[A #text(fill: red)[big] word]\n]\n");
    }

    #[test]
    fn bold_off_inside_strong_text_resets_the_weight_and_strong_marks_go() {
        let source = "#block[\n\t*all bold* here\n]\n";
        let (out, _) = run(source, "bold", bold(false));
        assert_eq!(out, "#block[\n\t*all #text(weight: \"regular\")[bold]* here\n]\n");
        let (out, _) = run(source, "*all bold* here", bold(true));
        assert_eq!(out, "#block[\n\t#text(weight: \"bold\")[all bold here]\n]\n");
    }

    #[test]
    fn underline_toggles_and_splits_around_the_selection() {
        let source = "#block[Plain #underline[one two three] end]\n";
        let (out, _) = run(source, "two", CharFormat::Line { func: "underline", on: false });
        assert_eq!(out, "#block[Plain #underline[one ]two#underline[ three] end]\n");
        let (out, _) = run(source, "Plain", CharFormat::Line { func: "underline", on: true });
        assert_eq!(out, "#block[#underline[Plain] #underline[one two three] end]\n");
        let (out, _) = run(source, "one two three", CharFormat::Line { func: "underline", on: false });
        assert_eq!(out, "#block[Plain one two three end]\n");
    }

    #[test]
    fn the_caret_formats_its_word_and_brackets_after_are_escaped() {
        let source = "#block[say hello(there)]\n";
        let caret = source.find("llo").unwrap();
        let edit = format_characters(source, caret, caret, &CharFormat::Highlight(Some("rgb(\"#ffff00\")".into()))).unwrap();
        let out = edit.edit.apply(source);
        assert!(ok(&out), "{out}");
        assert_eq!(out, "#block[say #highlight(fill: rgb(\"#ffff00\"))[hello]\\(there)]\n");
        assert_eq!(&out[edit.selection], "hello");
    }

    #[test]
    fn alignment_sets_the_block_rule_and_wraps_bare_text() {
        let call = "#block[\n\t#text(weight: \"bold\")[Contents]\n]\n";
        let edit = align_paragraphs(call, 12, 12, SourceAlign::Center).unwrap();
        assert_eq!(edit.edit.apply(call), "#block(width: 100%)[\n\t#set align(center)\n\t#text(weight: \"bold\")[Contents]\n]\n");
        let source = "#block(above: 6pt)[\n\t#set par(leading: 0.5em)\n\tOne\n]\n#block[\n\t#set align(right)\n\tTwo\n]\nThree four\n";
        let start = source.find("One").unwrap();
        let end = source.find("four").unwrap();
        let edit = align_paragraphs(source, start, end, SourceAlign::Center).unwrap();
        let out = edit.edit.apply(source);
        assert!(ok(&out), "{out}");
        assert_eq!(out, "#block(above: 6pt, width: 100%)[\n\t#set par(leading: 0.5em)\n\t#set align(center)\n\tOne\n]\n#block(width: 100%)[\n\t#set align(center)\n\tTwo\n]\n#block(width: 100%)[\n\t#set align(center)\n\tThree four\n]\n");
        let caret = out.find("Two").unwrap();
        let edit = align_paragraphs(&out, caret, caret, SourceAlign::Justify).unwrap();
        let justified = edit.edit.apply(&out);
        assert!(justified.contains("#block(width: 100%)[\n\t#set align(left)\n\t#set par(justify: true)\n\tTwo\n]"), "{justified}");
    }

    #[test]
    fn page_setup_adds_or_updates_the_page_rule() {
        let page = PageSetup { width_mm: 210.0, height_mm: 297.0, left_mm: 12.7, right_mm: 12.7, top_mm: 12.7, bottom_mm: 12.7 };
        let source = "// Generated by Impress.\n\n#set text(size: 11pt)\nHello\n";
        let edit = set_page(source, page, 30..30).unwrap();
        let out = edit.edit.apply(source);
        assert_eq!(out, "// Generated by Impress.\n\n#set page(width: 210mm, height: 297mm, margin: (left: 12.7mm, right: 12.7mm, top: 12.7mm, bottom: 12.7mm))\n#set text(size: 11pt)\nHello\n");
        let wide = PageSetup { left_mm: 38.1, right_mm: 38.1, ..page };
        let again = set_page(&out, wide, 0..0).unwrap().edit.apply(&out);
        assert!(again.contains("#set page(width: 210mm, height: 297mm, margin: (left: 38.1mm, right: 38.1mm, top: 12.7mm, bottom: 12.7mm))\n#set text"), "{again}");
        let custom = "#set page(fill: white, margin: 2cm)\nHi\n";
        let out = set_page(custom, page, 0..0).unwrap().edit.apply(custom);
        assert!(out.starts_with("#set page(fill: white, margin: (left: 12.7mm, right: 12.7mm, top: 12.7mm, bottom: 12.7mm), width: 210mm, height: 297mm)"), "{out}");
    }

    #[test]
    fn page_setup_changes_the_rule_of_the_section_with_the_caret() {
        let page = PageSetup { width_mm: 210.0, height_mm: 297.0, left_mm: 10.0, right_mm: 10.0, top_mm: 10.0, bottom_mm: 10.0 };
        let source = "#set page(\n\twidth: 100mm,\n\theader: block[\n\t\tTop\n\t],\n)\n\nOne\n\n#set page(width: 100mm)\n\nTwo\n";
        let out = set_page(source, page, source.find("Two").unwrap()..source.find("Two").unwrap()).unwrap().edit.apply(source);
        assert!(out.starts_with("#set page(\n\twidth: 100mm,\n\theader: block[\n\t\tTop\n\t],\n)\n\nOne\n\n#set page(width: 210mm, height: 297mm, margin: (left: 10mm"), "{out}");
        let caret = source.find("One").unwrap();
        let out = set_page(source, page, caret..caret).unwrap().edit.apply(source);
        assert!(ok(&out), "{out}");
        assert!(out.starts_with("#set page(\n\twidth: 210mm,\n\theader: block[\n\t\tTop\n\t],\n\theight: 297mm,\n"), "{out}");
    }
}
