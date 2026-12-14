//! Generate a standalone Typst drop cap that measures the narrowed lines at
//! compile time. The capital and the paragraph's rich content stay editable.
use model::{DropCap, DropCapPosition, Inline};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const HELPER: &str = r#"#let impress-drop-cap(initial, words, lines: 3, gap: 1.5mm, in-margin: false, line-height: 1.2em) = layout(size => {
  set block(above: 0pt, below: 0pt)
  set par(spacing: 0pt)
  let line-height = line-height.to-absolute()
  let cap = text(size: 1em + (lines - 1) * line-height / 0.7,
    top-edge: "cap-height", bottom-edge: "baseline", initial)
  let cap-size = measure(cap)
  let reserved = cap-size.width + gap
  let total-height = lines * line-height
  let body = words.join()
  if not in-margin and reserved >= size.width {
    par(initial + body)
  } else if in-margin {
    let offset = if text.dir == rtl { reserved } else { -reserved }
    place(start + top, dx: offset, cap)
    par(body)
    let text-height = measure(block(width: size.width, par(body))).height
    v(calc.max(0pt, total-height - text-height))
  } else {
    let available = size.width - reserved
    let measure-narrow = content => measure(block(width: available, par(content))).height
    let low = 0
    let high = words.len()
    while low < high {
      let mid = calc.floor((low + high + 1) / 2)
      if measure-narrow(words.slice(0, mid).join()) <= total-height {
        low = mid
      } else {
        high = mid - 1
      }
    }
    let beside = words.slice(0, low).join()
    let below = words.slice(low).join()
    place(start + top, cap)
    if low > 0 {
      if text.dir == rtl { pad(right: reserved, par(beside)) }
      else { pad(left: reserved, par(beside)) }
    }
    v(calc.max(0pt, total-height - measure-narrow(beside)))
    if low < words.len() { par(below) }
  }
})"#;

pub(crate) fn export(
    settings: DropCap,
    items: &[Inline],
    line_height: &str,
    write: impl Fn(&[Inline]) -> String,
) -> Option<String> {
    if settings.position == DropCapPosition::None { return None; }
    let source = model::inline_text(items);
    if source.contains([model::PaginationBreakKind::Page.marker(), model::PaginationBreakKind::Column.marker()]) {
        return None;
    }
    let initial = source.graphemes(true).next()?;
    if initial.starts_with(char::is_whitespace) || initial == model::INLINE_OBJECT_MARKER {
        return None;
    }
    let (capital, remainder) = model::split_content(items, initial.len()).ok()?;
    let rest = &source[initial.len()..];
    // Only the prefix can sit alongside the drop cap. Limit the number of
    // possible splits to keep very long paragraphs cheap to generate.
    let ends: Vec<_> = rest.split_word_bound_indices()
        .filter_map(|(offset, segment)| {
            let end = offset + segment.len();
            (end < rest.len() && end <= 4096 && segment.chars().all(|c| c == ' ')).then_some(end)
        }).take(256).collect();
    let limit = ends.last().copied().unwrap_or(0);
    let (mut prefix, tail) = model::split_content(&remainder, limit).ok()?;
    let mut chunks = Vec::with_capacity(ends.len() + 1);
    let mut previous = 0;
    for end in ends {
        let (word, remaining) = model::split_content(&prefix, end - previous).ok()?;
        chunks.push(format!("[{}]", write(&word)));
        prefix = remaining;
        previous = end;
    }
    if !tail.is_empty() { chunks.push(format!("[{}]", write(&tail))); }
    let options = format!(
        "lines: {}, gap: {:.2}mm, in-margin: {}, line-height: {line_height}",
        settings.lines.clamp(2, 10),
        if settings.distance_mm.is_finite() { settings.distance_mm.clamp(0.0, 25.0) } else { 0.0 },
        settings.position == DropCapPosition::Margin,
    );
    let chunks = if chunks.is_empty() { "()".into() } else { format!("({},)", chunks.join(", ")) };
    Some(format!("#impress-drop-cap([{}], {chunks}, {options})", write(&capital)))
}
