//! Byte ranges of literal links in paragraph text, shared by layout and hit testing.
use std::ops::Range;

const OPENERS: [char; 9] = ['(', '[', '{', '<', '"', '\'', '“', '‘', '«'];
const DOTS: [char; 4] = ['.', '。', '．', '｡'];
const WEB_SCHEME: &str = "https://";

/// Give a bare domain a web destination without changing its display text.
/// Check real DNS suffixes offline, so dotted versions and most filenames
/// don't get mistaken for addresses. URL parsing handles IDN conversion.
pub fn bare_web_link_target(address: &str) -> Option<String> {
    let authority = address.split(['/', '?', '#']).next()?;
    if !authority.contains(DOTS) || authority.contains(['@', '%'])
        || address.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let target = format!("{WEB_SCHEME}{address}");
    let parsed = url::Url::parse(&target).ok()?;
    let host = parsed.domain()?;
    let host = host.strip_suffix('.').unwrap_or(host);
    let (_, tld) = host.rsplit_once('.')?;
    if host.len() > 253 || !host.split('.').all(|label| {
        (1..=63).contains(&label.len()) && !label.starts_with('-') && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) { return None; }
    // IANA publishes this list in sorted ASCII (uppercase). Keep a single
    // index per process rather than scanning the list for every candidate.
    static TLDS: std::sync::LazyLock<Vec<&str>> = std::sync::LazyLock::new(|| {
        include_str!("../data/iana-tlds.txt").lines().filter(|line| !line.starts_with('#')).collect()
    });
    TLDS.binary_search(&tld.to_ascii_uppercase().as_str()).is_ok().then_some(target)
}

/// Find the URL immediately before the caret when a user finishes typing it.
/// Delimiters such as a sentence-ending period stay outside the hyperlink.
pub fn trailing_url(text: &str, caret: usize) -> Option<(Range<usize>, String)> {
    if !text.get(caret..)?.chars().next().is_none_or(char::is_whitespace) {
        return None;
    }
    let prefix = text.get(..caret)?;
    let word = prefix.rsplit(|c: char| c.is_whitespace() || c == '\u{fffc}').next()?;
    let word = word.trim_start_matches(OPENERS);
    let start = caret - word.len();
    let range = url_ranges(word).pop()?;
    if !word.get(range.end..)?.chars().all(|c| trailing_punctuation(c) || matches!(c, ')' | ']' | '}' | '>' | '"' | '”' | '»')) {
        return None;
    }
    let address = word.get(range.clone())?;
    Some((start + range.start..start + range.end, literal_link_target(address)?))
}

pub fn literal_link_target(address: &str) -> Option<String> {
    if address.split_once(':').is_some_and(|(scheme, _)| known_scheme(scheme)) {
        url::Url::parse(address).ok()?;
        return Some(address.to_owned());
    }
    bare_web_link_target(address)
}

fn known_scheme(scheme: &str) -> bool {
    ["http", "https", "ftp", "ftps", "mailto"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
}

fn link_separator(c: char) -> bool {
    c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '«' | '»' | '“' | '”' | '\u{fffc}')
}

fn trailing_punctuation(c: char) -> bool {
    matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '’' | '。' | '．' | '｡')
}

fn trim_link_end(mut address: &str) -> &str {
    // Keep balanced brackets in URI paths, but exclude surrounding prose.
    let (mut round, mut square, mut brace) = (0i32, 0i32, 0i32);
    for c in address.chars() {
        match c { '(' => round += 1, ')' => round -= 1, '[' => square += 1, ']' => square -= 1,
            '{' => brace += 1, '}' => brace -= 1, _ => {} }
    }
    while let Some(c) = address.chars().next_back() {
        match c {
            ')' if round < 0 => round += 1,
            ']' if square < 0 => square += 1,
            '}' if brace < 0 => brace += 1,
            _ if trailing_punctuation(c) => {},
            _ => break,
        }
        address = &address[..address.len() - c.len_utf8()];
    }
    address
}

pub fn url_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut consumed = 0;
    for (colon, _) in text.match_indices(':') {
        if colon < consumed { continue; }
        let start = text[..colon].trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
        let scheme = &text[start..colon];
        if !known_scheme(scheme)
            || text[..start].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let rest = &text[colon + 1..];
        let Some(address) = (if scheme.eq_ignore_ascii_case("mailto") { Some(rest) } else { rest.strip_prefix("//") }) else { continue };
        let address_start = text.len() - address.len();
        let end = address_start + trim_link_end(&address[..address.find(link_separator).unwrap_or(address.len())]).len();
        if end > address_start {
            ranges.push(start..end);
            consumed = end;
        }
    }
    if !text.contains(DOTS) { return ranges; }
    let mut start = 0;
    let mut bare = Vec::new();
    for chunk in text.split_inclusive(link_separator) {
        let word = chunk.trim_end_matches(link_separator);
        let candidate = word.trim_start_matches(OPENERS);
        let offset = start + word.len() - candidate.len();
        start += chunk.len();
        if !candidate.contains(DOTS) { continue; }
        let candidate = trim_link_end(candidate);
        let end = offset + candidate.len();
        let next = ranges.partition_point(|r| r.end <= offset);
        if ranges.get(next).is_some_and(|r| r.start < end) { continue; }
        if bare_web_link_target(candidate).is_some() { bare.push(offset..end); }
    }
    if !bare.is_empty() {
        ranges.extend(bare);
        ranges.sort_unstable_by_key(|r| r.start);
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_domains_keep_case_and_query_and_exclude_sentence_punctuation() {
        let text = "Δες (UOL.com.br/página?q=(a)#ver), www.example.org. https://example.net/x";
        assert_eq!(url_ranges(text).into_iter().map(|r| &text[r]).collect::<Vec<_>>(),
            ["UOL.com.br/página?q=(a)#ver", "www.example.org", "https://example.net/x"]);
        assert_eq!(bare_web_link_target("παράδειγμα.ελ/σελίδα").as_deref(), Some("https://παράδειγμα.ελ/σελίδα"));
        for s in ["report.docx", "v1.2.3", "https://UOL.com.br", "uol..com.br", "fake-.com.br", "user@uol.com.br", "./uol.com.br", "uol.com.br@elsewhere.org"] {
            assert!(bare_web_link_target(s).is_none(), "{s}");
        }
        let text = "Βλ. «UOL.com.br».";
        let (range, target) = trailing_url(text, text.len()).unwrap();
        assert_eq!(&text[range], "UOL.com.br");
        assert_eq!(target, "https://UOL.com.br");
    }
}
