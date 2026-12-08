//! Byte ranges of literal links in paragraph text, shared by layout and hit testing.
use std::ops::Range;

pub fn url_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut consumed = 0;
    for (colon, _) in text.match_indices(':') {
        if colon < consumed { continue; }
        let start = text[..colon].trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
        let scheme = &text[start..colon];
        if !["http", "https", "ftp", "ftps", "mailto"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
            || text[..start].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let rest = &text[colon + 1..];
        let Some(address) = (if scheme.eq_ignore_ascii_case("mailto") { Some(rest) } else { rest.strip_prefix("//") }) else { continue };
        let address_start = text.len() - address.len();
        let mut end = address_start + address.find(|c: char| c.is_whitespace() || c.is_control()
            || matches!(c, '<' | '>' | '"' | '«' | '»' | '“' | '”' | '\u{fffc}')).unwrap_or(address.len());
        let mut open = 0usize;
        let mut close = 0usize;
        for c in text[address_start..end].chars() {
            if c == '(' { open += 1; }
            if c == ')' { close += 1; }
        }
        while let Some(c) = text[address_start..end].chars().next_back() {
            if c == ')' && close > open { close -= 1; }
            else if !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'') { break; }
            end -= c.len_utf8();
        }
        if end > address_start {
            ranges.push(start..end);
            consumed = end;
        }
    }
    ranges
}
