//! Knuth–Plass-inspired paragraph composition with conservative pdfTeX-style
//! glyph expansion.

use crate::{MicrotypeOptions, choose_line_adjustment};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineItem {
    Box {
        width: f32,
    },
    Glue {
        width: f32,
        stretch: f32,
        shrink: f32,
    },
    Penalty {
        width: f32,
        penalty: i32,
        flagged: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakPoint {
    /// Item index after which the line ends.
    pub item_index: usize,
    /// TeX-like glue adjustment ratio. Positive stretches spaces; negative shrinks.
    pub ratio: f32,
    /// Horizontal glyph scale chosen by microtypography (normally 0.985–1.015).
    pub glyph_scale: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ComposeOptions {
    pub line_width: f32,
    pub tolerance: f32,
    pub consecutive_flagged_penalty: f64,
    pub microtype: MicrotypeOptions,
}

impl Default for ComposeOptions {
    fn default() -> Self {
        Self {
            line_width: 420.0,
            tolerance: 3.0,
            consecutive_flagged_penalty: 100.0,
            microtype: MicrotypeOptions::default(),
        }
    }
}

/// Keep alternatives ending at the same word when their spacing differs.
/// A slightly more expensive line can avoid a loose/tight pair later.
const FITNESS_CLASSES: usize = 4;
const ADJACENT_PENALTY: f64 = 10_000.0;
const LINE_PENALTY: f64 = 10.0;

fn fitness(ratio: f32) -> usize {
    if ratio < -0.5 {
        0
    } else if ratio <= 0.5 {
        1
    } else if ratio <= 1.0 {
        2
    } else {
        3
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    previous: Option<(usize, usize)>,
    ratio: f32,
    glyph_scale: f32,
    demerits: f64,
    flagged: bool,
}

pub fn compose(items: &[LineItem], options: ComposeOptions) -> Vec<BreakPoint> {
    compose_with_first_width(items, options, options.line_width)
}

/// A first-line indent (including a hanging indent) changes only the first
/// measure. Every following line can use the full paragraph width.
pub fn compose_with_first_width(
    items: &[LineItem],
    options: ComposeOptions,
    first_width: f32,
) -> Vec<BreakPoint> {
    if items.is_empty() || options.line_width <= 0.0 || first_width <= 0.0 {
        return Vec::new();
    }
    let prefix = MetricPrefix::new(items);
    let mut breaks = vec![0];
    for (i, item) in items.iter().enumerate() {
        match item {
            LineItem::Glue { .. } if !matches!(items.get(i + 1), Some(LineItem::Glue { .. })) => {
                breaks.push(i + 1)
            }
            LineItem::Penalty { penalty, .. } if *penalty < 10_000 => breaks.push(i + 1),
            _ => {}
        }
    }
    if breaks.last() != Some(&items.len()) {
        breaks.push(items.len());
    }

    let mut paths = vec![[None; FITNESS_CLASSES]; breaks.len()];
    paths[0][fitness(0.0)] = Some(Candidate {
        previous: None,
        ratio: 0.0,
        glyph_scale: 1.0,
        demerits: 0.0,
        flagged: false,
    });
    for target in 1..breaks.len() {
        let end = breaks[target];
        let terminal = end == items.len();
        let (penalty, flagged) = terminal_penalty(&items[..end]);
        let penalty_cost = f64::from(penalty) * f64::from(penalty).abs();
        let mut best: [Option<Candidate>; FITNESS_CLASSES] = [None; FITNESS_CLASSES];
        for start in (0..target).rev() {
            let metrics = prefix.range(items, breaks[start], end);
            let goal = if start == 0 {
                first_width
            } else {
                options.line_width
            };
            // An earlier start adds more material. Skip expensive expansion
            // calculations once even the most compressed line cannot fit.
            let minimum = metrics.width
                - metrics.shrink
                - metrics.box_width * options.microtype.max_glyph_expansion.clamp(0.0, 0.03);
            if minimum > goal.max(first_width) + 0.001 {
                break;
            }
            if minimum > goal + 0.001 || paths[start].iter().all(Option::is_none) {
                continue;
            }
            let (ratio, scale, badness) = if terminal && metrics.width <= goal {
                (0.0, 1.0, 0.0)
            } else {
                choose_line_adjustment(
                    goal,
                    metrics.width,
                    metrics.box_width,
                    metrics.stretch,
                    metrics.shrink,
                    options.microtype.max_glyph_expansion,
                    options.microtype.glyph_expansion_penalty,
                )
            };
            if !ratio.is_finite() || ratio < -1.0 || ratio > options.tolerance {
                continue;
            }

            let class = fitness(ratio);
            let cost = (LINE_PENALTY + badness).powi(2) + penalty_cost;
            for (previous_class, path) in paths[start].iter().enumerate() {
                let Some(prev) = path else { continue };
                let mut demerits = prev.demerits + cost;
                if class.abs_diff(previous_class) > 1 {
                    demerits += ADJACENT_PENALTY;
                }
                if prev.flagged && flagged {
                    demerits += options.consecutive_flagged_penalty;
                }
                if best[class].is_none_or(|current| demerits < current.demerits) {
                    best[class] = Some(Candidate {
                        previous: Some((start, previous_class)),
                        ratio,
                        glyph_scale: scale,
                        demerits,
                        flagged,
                    });
                }
            }
        }
        paths[target] = best;
    }

    let mut result = Vec::new();
    let mut target = breaks.len() - 1;
    let mut candidate = paths[target]
        .iter()
        .flatten()
        .min_by(|a, b| a.demerits.total_cmp(&b.demerits));
    while let Some(line) = candidate {
        let Some((previous, class)) = line.previous else {
            break;
        };
        result.push(BreakPoint {
            item_index: breaks[target],
            ratio: line.ratio,
            glyph_scale: line.glyph_scale,
        });
        candidate = paths[previous][class].as_ref();
        target = previous;
    }
    result.reverse();
    result
}

#[derive(Clone, Copy, Default)]
struct Metrics {
    width: f32,
    box_width: f32,
    stretch: f32,
    shrink: f32,
}

struct MetricPrefix {
    values: Vec<Metrics>,
}
impl MetricPrefix {
    fn new(items: &[LineItem]) -> Self {
        let mut values = Vec::with_capacity(items.len() + 1);
        let mut m = Metrics::default();
        values.push(m);
        for item in items {
            match *item {
                LineItem::Box { width } => {
                    m.width += width;
                    m.box_width += width;
                }
                LineItem::Glue {
                    width,
                    stretch,
                    shrink,
                } => {
                    m.width += width;
                    m.stretch += stretch;
                    m.shrink += shrink;
                }
                LineItem::Penalty { .. } => {}
            }
            values.push(m);
        }
        Self { values }
    }
    fn range(&self, items: &[LineItem], start: usize, end: usize) -> Metrics {
        // At automatic breaks the canvas keeps the source caret but paints
        // trailing spaces at zero width. They cannot contribute stretch either.
        let mut visible_end = end;
        if end != items.len() {
            while visible_end > start && matches!(items[visible_end - 1], LineItem::Glue { .. }) {
                visible_end -= 1;
            }
        }
        let a = self.values[start];
        let b = self.values[visible_end];
        let mut m = Metrics {
            width: b.width - a.width,
            box_width: b.box_width - a.box_width,
            stretch: b.stretch - a.stretch,
            shrink: b.shrink - a.shrink,
        };
        if let Some(LineItem::Penalty { width, .. }) = items.get(end.saturating_sub(1)) {
            m.width += width;
        }
        m
    }
}

fn terminal_penalty(items: &[LineItem]) -> (i32, bool) {
    match items.last() {
        Some(LineItem::Penalty {
            penalty, flagged, ..
        }) => (*penalty, *flagged),
        _ => (0, false),
    }
}
