//! Syntax highlighting for the Typst source view: a small tokenizer for the
//! code Impress generates (and ordinary Typst), and its colours applied to the
//! editable text control as styled ranges.
use wxdragon::{widgets::textctrl::{TextAttr, TextCtrl}, window::WxWidget, Colour};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind { Comment, Text, Number, Keyword, Function, Argument, Constant }

/// Keep syntax legible on both editor backgrounds.
fn colour(kind: Kind) -> Colour {
    if super::theme::palette().dark() {
        return super::theme::wx(match kind {
            Kind::Comment => [130,195,134], Kind::Text => [242,166,140],
            Kind::Number => [139,222,192], Kind::Keyword => [219,157,250],
            Kind::Function => [239,205,133], Kind::Argument => [132,208,250],
            Kind::Constant => [144,174,255],
        });
    }
    match kind {
        Kind::Comment => Colour::rgb(0x3a, 0x80, 0x3a),
        Kind::Text => Colour::rgb(0xa3, 0x15, 0x15),
        Kind::Number => Colour::rgb(0x09, 0x86, 0x58),
        Kind::Keyword => Colour::rgb(0x8f, 0x2b, 0xb8),
        Kind::Function => Colour::rgb(0x79, 0x5e, 0x26),
        Kind::Argument => Colour::rgb(0x00, 0x56, 0x9e),
        Kind::Constant => Colour::rgb(0x00, 0x3b, 0xd6),
    }
}

const KEYWORDS: [&str; 12] = ["set", "show", "let", "import", "include", "if", "else", "for", "while", "return", "context", "in"];
const CONSTANTS: [&str; 4] = ["true", "false", "none", "auto"];
/// More tokens than this are left plain, so a very long source stays quick.
const MAX_TOKENS: usize = 80_000;

/// Where the tokenizer is, as Typst reads it: text (markup), or code after a
/// `#`. Code started by a rule (`#set`, `#show`, `#let`…) runs to the end of
/// its line; code started by a call ends with the call.
#[derive(Clone, Copy, PartialEq)]
enum Mode { Markup, Code { depth: u32, line: bool } }

/// The coloured spans of `source`: (start, end, kind) in characters, as text
/// controls count positions. Only code is coloured; the document's own text
/// (markup) stays plain, whatever words it contains.
pub(super) fn tokens(source: &str) -> Vec<(usize, usize, Kind)> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut stack = vec![Mode::Markup];
    let mut i = 0;
    let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    // After a call's `)` or `]`: the call goes on with `(` or `[`, else ends.
    let ends_call = |stack: &mut Vec<Mode>, next: Option<char>| {
        if let Some(&Mode::Code { depth: 0, line: false }) = stack.last() {
            if !matches!(next, Some('(' | '[')) { stack.pop(); }
        }
    };
    while i < chars.len() && out.len() < MAX_TOKENS {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match *stack.last().unwrap_or(&Mode::Markup) {
            Mode::Markup => match c {
                '\\' => i += 2,
                '/' if next == Some('/') => {
                    let start = i;
                    while i < chars.len() && chars[i] != '\n' { i += 1; }
                    out.push((start, i, Kind::Comment));
                }
                '$' => { i += 1; while i < chars.len() && chars[i] != '$' { i += 1; } i += 1; }
                '#' if next.is_some_and(|n| n.is_alphabetic() || n == '_') => {
                    let start = i;
                    i += 1;
                    let word_start = i;
                    while i < chars.len() && (ident(chars[i]) || chars[i] == '.') { i += 1; }
                    let word: String = chars[word_start..i].iter().collect();
                    let keyword = KEYWORDS.contains(&word.as_str());
                    out.push((start, i, if keyword { Kind::Keyword } else { Kind::Function }));
                    if keyword { stack.push(Mode::Code { depth: 0, line: true }); }
                    else if matches!(chars.get(i), Some('(' | '[')) { stack.push(Mode::Code { depth: 0, line: false }); }
                }
                '#' if next == Some('[') => { stack.push(Mode::Code { depth: 0, line: false }); i += 1; }
                ']' if stack.len() > 1 => { stack.pop(); i += 1; ends_call(&mut stack, chars.get(i).copied()); }
                _ => i += 1,
            },
            Mode::Code { depth, line } => match c {
                '/' if next == Some('/') => {
                    let start = i;
                    while i < chars.len() && chars[i] != '\n' { i += 1; }
                    out.push((start, i, Kind::Comment));
                }
                '"' => {
                    let start = i;
                    i += 1;
                    while i < chars.len() && chars[i] != '"' && chars[i] != '\n' { if chars[i] == '\\' { i += 1; } i += 1; }
                    i = (i + 1).min(chars.len());
                    out.push((start, i, Kind::Text));
                }
                '(' => { if let Some(Mode::Code { depth, .. }) = stack.last_mut() { *depth += 1; } i += 1; }
                ')' => {
                    if let Some(Mode::Code { depth, .. }) = stack.last_mut() { *depth = depth.saturating_sub(1); }
                    i += 1;
                    ends_call(&mut stack, chars.get(i).copied());
                }
                '[' => { stack.push(Mode::Markup); i += 1; }
                '\n' if line && depth == 0 => { stack.pop(); i += 1; }
                _ if c.is_ascii_digit() && (i == 0 || !ident(chars[i - 1])) => {
                    let start = i;
                    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') { i += 1; }
                    // A unit: pt, mm, em, %, fr…
                    while i < chars.len() && (chars[i].is_ascii_alphabetic() || chars[i] == '%') { i += 1; }
                    out.push((start, i, Kind::Number));
                }
                _ if (c.is_alphabetic() || c == '_') && (i == 0 || !ident(chars[i - 1])) => {
                    let start = i;
                    while i < chars.len() && ident(chars[i]) { i += 1; }
                    let word: String = chars[start..i].iter().collect();
                    let after = chars[i..].iter().find(|c| **c != ' ').copied();
                    if CONSTANTS.contains(&word.as_str()) { out.push((start, i, Kind::Constant)); }
                    else if KEYWORDS.contains(&word.as_str()) { out.push((start, i, Kind::Keyword)); }
                    else if matches!(chars.get(i), Some('(' | '[')) { out.push((start, i, Kind::Function)); }
                    else if after == Some(':') { out.push((start, i, Kind::Argument)); }
                }
                _ => i += 1,
            },
        }
    }
    out
}

/// Coloured spans applied per tick: setting many styles at once froze the
/// window (a third of a second for a long document).
const BATCH: usize = 3_000;

thread_local! {
    static STATE: std::cell::RefCell<Highlight> = std::cell::RefCell::new(Highlight::default());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink { Plain, Token(Kind), Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span { start: usize, end: usize, ink: Ink }

#[derive(Default)]
struct Highlight {
    source: String,
    baseline: Vec<Span>,
    target: Vec<Span>,
    pending: Vec<Span>,
    next: usize,
    paused: bool,
}

fn clipped(spans: &[Span], start: usize, end: usize) -> impl Iterator<Item=Span> + '_ {
    spans.iter().filter_map(move |span| {
        let (a,b) = (span.start.max(start), span.end.min(end));
        (a < b).then_some(Span { start:a, end:b, ..*span })
    })
}

fn ink_diff(old: &[Span], new: &[Span], len: usize) -> Vec<Span> {
    let sample = |spans: &[Span], cursor: &mut usize, at| {
        while spans.get(*cursor).is_some_and(|s| s.end <= at) { *cursor += 1; }
        match spans.get(*cursor) {
            Some(s) if s.start <= at => (s.ink, s.end),
            Some(s) => (Ink::Plain, s.start),
            None => (Ink::Plain, len),
        }
    };
    let mut changes: Vec<Span> = Vec::new();
    let (mut at, mut a, mut b) = (0, 0, 0);
    while at < len {
        let (before, end_a) = sample(old, &mut a, at);
        let (ink, end_b) = sample(new, &mut b, at);
        let end = end_a.min(end_b).min(len);
        if before != ink {
            if let Some(last) = changes.last_mut().filter(|last| last.end == at && last.ink == ink) {
                last.end = end;
            } else { changes.push(Span { start: at, end, ink }); }
        }
        at = end;
    }
    changes
}

/// The system's monospaced font, so indentation and alignment read as code.
/// (The layout file names Consolas, which Linux does not have.)
pub(super) fn use_code_font(control: TextCtrl) {
    use wxdragon::font::{Font, FontFamily, FontStyle, FontWeight};
    if let Some(font) = Font::new_with_details(10, FontFamily::Teletype as i32, FontStyle::Normal as i32, FontWeight::Normal as i32, false, "Monospace") {
        control.set_font(&font);
    }
    // The generated source is indented with tabs: show each as 4 characters.
    let width = control.get_text_extent("0000").width;
    crate::gtk_native::set_tab_width(&control, width);
}

fn native_tokens(source:&str,utf16:bool)->Vec<(usize,usize,Kind)> {
    let mut spans=tokens(source);
    if utf16 {
        let mut offsets=vec![0usize];
        for ch in source.chars(){offsets.push(offsets.last().unwrap()+ch.len_utf16());}
        for (start,end,_) in &mut spans {*start=offsets[*start];*end=offsets[*end];}
    }
    spans
}

/// Update colours without changing text, selection or the native caret.
pub(super) fn highlight(control: TextCtrl, source: &str) {
    use super::{source_find::native_position, source_workspace::changed_ranges};
    let target: Vec<_> = native_tokens(source,cfg!(any(target_os="windows",target_os="macos")))
        .into_iter().map(|(start,end,kind)| Span { start, end, ink:Ink::Token(kind) }).collect();
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        let (old, new) = changed_ranges(&state.source, source);
        let a = native_position(&state.source, old.start) as usize;
        let b = native_position(&state.source, old.end) as usize;
        let c = native_position(source, new.end) as usize;
        let painted: Vec<_> = if let Some(next) = state.pending.get(state.next) {
            clipped(&state.target, 0, next.start).chain(clipped(&state.baseline, next.start, usize::MAX)).collect()
        } else { std::mem::take(&mut state.target) };
        let mut baseline: Vec<_> = clipped(&painted, 0, a).collect();
        if c > a { baseline.push(Span { start:a, end:c, ink:Ink::Unknown }); }
        baseline.extend(clipped(&painted, b, usize::MAX)
            .map(|s| Span { start:s.start-b+c, end:s.end-b+c, ..s }));
        let len = control.get_last_position().max(0) as usize;
        state.pending = ink_diff(&baseline, &target, len);
        state.baseline = baseline;
        state.target = target;
        state.source = source.to_owned();
        state.next = 0;
        state.paused = false;
    });
}

/// Samples already painted stay valid. Pending coordinates are rebuilt once
/// the native control has finished its edit notification.
pub(super) fn pause() { STATE.with(|state| state.borrow_mut().paused = true); }

pub(super) fn reset() { STATE.with(|state| *state.borrow_mut() = Highlight::default()); }

/// Colours the next batch of spans.
pub(super) fn poll(control: TextCtrl) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state.paused || state.next == state.pending.len() { return; }
        let end = (state.next + BATCH).min(state.pending.len());
        let mut attrs = Vec::new();
        for &span in &state.pending[state.next..end] {
            let idx = attrs.iter().position(|(ink,_)| *ink == span.ink).unwrap_or_else(|| {
                let mut attr = TextAttr::new();
                attr.set_text_colour(match span.ink { Ink::Token(kind) => colour(kind), _ => super::theme::wx(super::theme::palette().ink) });
                attrs.push((span.ink, attr));
                attrs.len() - 1
            });
            control.set_style(span.start as i64, span.end as i64, &attrs[idx].1);
        }
        state.next = end;
    });
}


#[cfg(test)]
mod native_offset_tests {
    use super::*;
    #[test]
    fn syntax_ranges_after_emoji_use_native_utf16_offsets() {
        let source="😀\n#set text(size: 20pt)";
        let scalar=tokens(source);let native=native_tokens(source,true);
        assert_eq!(scalar.len(),native.len());
        for ((a,b,k),(x,y,l)) in scalar.into_iter().zip(native) {
            assert_eq!(k,l);assert_eq!((x,y),(a+1,b+1));
        }
        assert_eq!(native_tokens(source,false),tokens(source));
    }

    #[test]
    fn style_diff_leaves_unchanged_code_runs_alone() {
        let token = |start,end,kind| Span {start,end,ink:Ink::Token(kind)};
        let old = [token(0,4,Kind::Keyword), Span{start:16,end:17,ink:Ink::Unknown}, token(17,19,Kind::Number)];
        let new = [old[0], token(16,19,Kind::Number)];
        assert_eq!(ink_diff(&old,&new,20), vec![token(16,17,Kind::Number)]);
        assert_eq!(ink_diff(&old,&[old[0]],20),vec![Span{start:16,end:19,ink:Ink::Plain}]);
    }
}
