//! A single SVG scene feeds both the live preview and the saved PNG.
use super::*;
use render::chart::Color;
use std::f64::consts::TAU;
use std::fmt::Write;
pub(super) const WIDTH: u32 = 680;
pub(super) const HEIGHT: u32 = 460;
const INK: &str = "#23334b";
const MUTED: &str = "#53657d";
const RULE: &str = "#dde5f0";

pub(super) fn hex([r, g, b]: Color) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn contrast([r, g, b]: Color) -> &'static str {
    if (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) > 145000 {
        INK
    } else {
        "white"
    }
}
fn number(v: f64) -> String {
    if v == 0. {
        return "0".into();
    }
    if v.abs() >= 1e6 || v.abs() < 0.001 {
        return format!("{v:.2e}");
    }
    if v.fract() == 0. && v.abs() >= 1000. {
        use crate::i18n::{Language, language};
        let separator = match language() {
            Language::English => ',',
            Language::PortuguesePortugal => '\u{202f}',
            _ => '.',
        };
        let value = v.abs() as i64;
        let sign = if v < 0. { "-" } else { "" };
        return format!("{sign}{}{separator}{:03}", value / 1000, value % 1000);
    }
    format!("{v:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}
fn short(t: &str, n: usize) -> String {
    if t.chars().count() > n {
        format!(
            "{}…",
            t.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    } else {
        t.into()
    }
}
fn label(
    s: &mut String,
    x: f64,
    y: f64,
    value: &str,
    size: f64,
    anchor: &str,
    color: &str,
    bold: bool,
) {
    let weight = if bold { "bold" } else { "normal" };
    let escaped = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    write!(s,r#"<text x="{x}" y="{y}" text-anchor="{anchor}" font-size="{size}" font-weight="{weight}" fill="{color}">{escaped}</text>"#).unwrap();
}
fn rect(s: &mut String, x: f64, y: f64, w: f64, h: f64, c: &str) {
    write!(
        s,
        r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="2" fill="{c}"/>"#
    )
    .unwrap();
}
fn dot(s: &mut String, x: f64, y: f64, r: f64, c: &str) {
    write!(
        s,
        r#"<circle cx="{x}" cy="{y}" r="{r}" fill="{c}" stroke="white" stroke-width="1.6"/>"#
    )
    .unwrap();
}
fn path(s: &mut String, d: &str, stroke: &str, width: f64, fill: &str, alpha: f64) {
    write!(s,r#"<path d="{d}" fill="{fill}" fill-opacity="{alpha}" stroke="{stroke}" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round"/>"#).unwrap();
}
fn polar(cx: f64, cy: f64, r: f64, f: f64) -> (f64, f64) {
    let (sin, cos) = (TAU * f).sin_cos();
    (cx + r * sin, cy - r * cos)
}
fn pie(s: &mut String, c: &Chart, rows: &[Vec<f64>]) {
    let total = rows.iter().map(|v| v[0]).sum::<f64>();
    let cx = if c.legend { 193. } else { 340. };
    let cy = 265.;
    let mut start = 0.;
    let ring = c.kind == Kind::Doughnut;
    for (i, v) in rows.iter().enumerate() {
        let part = v[0] / total;
        let color = hex(c.color(i));
        if part >= 1. {
            dot(s, cx, cy, 148., &color)
        } else if part > 0. {
            let (x, y) = polar(cx, cy, 148., start);
            let (u, w) = polar(cx, cy, 148., start + part);
            let arc = u8::from(part > 0.5);
            path(
                s,
                &format!("M{cx} {cy}L{x} {y}A148 148 0 {arc} 1 {u} {w}Z"),
                "white",
                2.6,
                &color,
                1.,
            );
        }
        if c.labels && part >= 0.05 {
            let (x, y) = polar(cx, cy, if ring { 115. } else { 94. }, start + part / 2.);
            label(
                s,
                x,
                y + 5.,
                &format!("{:.0}%", part * 100.),
                14.,
                "middle",
                contrast(c.color(i)),
                true,
            );
        }
        if c.legend {
            let cols = rows.len().div_ceil(16);
            let count = rows.len().div_ceil(cols);
            let w = 294. / cols as f64;
            let x = 362. + w * (i / count) as f64;
            let y = cy
                + ((i % count) as f64 - (count as f64 - 1.) / 2.) * (315. / count as f64).min(39.);
            let size = if cols == 1 { 15. } else { 11. };
            dot(s, x, y, 6., &color);
            label(
                s,
                x + 13.,
                y + 5.,
                &short(&c.cells[i + 1][0], if cols == 1 { 20 } else { 10 }),
                size,
                "start",
                INK,
                false,
            );
            let val = if c.labels {
                number(v[0])
            } else {
                format!("{:.1}%", part * 100.)
            };
            label(s, x + w - 10., y + 5., &val, size, "end", INK, true);
        }
        start += part;
    }
    if ring {
        dot(s, cx, cy, 83., "white");
        label(s, cx, cy + 2., &number(total), 26., "middle", INK, true);
        label(s, cx, cy + 29., &text("Total"), 14., "middle", MUTED, false);
    }
}
fn radar(s: &mut String, c: &Chart, rows: &[Vec<f64>], max: f64) {
    let p = |i: usize, level: f64| polar(340., 244., 118. * level, i as f64 / rows.len() as f64);
    let polygon = |series: Option<usize>, level: f64| {
        let mut d = String::new();
        for (i, row) in rows.iter().enumerate() {
            let (x, y) = p(i, series.map(|j| row[j] / max).unwrap_or(level));
            write!(d, "{}{x} {y}", if i == 0 { "M" } else { "L" }).unwrap();
        }
        d + "Z"
    };
    if c.grid {
        for i in 1..=4 {
            path(s, &polygon(None, i as f64 / 4.), RULE, 1., "none", 1.);
        }
    }
    for i in 0..rows.len() {
        let (x, y) = p(i, 1.);
        if c.grid {
            path(s, &format!("M340 244L{x} {y}"), RULE, 1., "none", 1.);
        }
        let (x, y) = p(i, 1.22);
        label(
            s,
            x,
            y + 4.,
            &short(&c.cells[i + 1][0], 14),
            13.,
            if x < 339. {
                "end"
            } else if x > 341. {
                "start"
            } else {
                "middle"
            },
            INK,
            false,
        );
    }
    for j in 0..rows[0].len() {
        let color = hex(c.color(j));
        path(s, &polygon(Some(j), 1.), &color, 2.6, &color, 0.18);
        for (i, row) in rows.iter().enumerate() {
            let (x, y) = p(i, row[j] / max);
            dot(s, x, y, 4.5, &color);
            if c.labels {
                label(s, x, y - 7., &number(row[j]), 12., "middle", INK, false)
            }
        }
    }
}
fn legend(s: &mut String, c: &Chart) {
    if !c.legend {
        return;
    }
    let n = c.cells[0].len() - 1;
    let cols = if n > 4 { 3 } else { n };
    for (j, name) in c.cells[0][1..].iter().enumerate() {
        let x = 340. + (j as i32 % cols as i32) as f64 * 145. - (cols as f64 - 1.) * 72.5 - 43.;
        let y = if n > 4 {
            412. + (j / 3) as f64 * 24.
        } else {
            422.
        };
        rect(s, x, y - 11., 13., 13., &hex(c.color(j)));
        label(s, x + 20., y, &short(name, 14), 14., "start", INK, false);
    }
}
fn axis_range(rows: &[Vec<f64>], stacked: bool) -> (f64, f64, f64) {
    let (mut min, mut max) = (0f64, 0f64);
    for row in rows {
        let (mut lo, mut hi) = (0f64, 0f64);
        for &v in row {
            if stacked {
                lo += v.min(0.);
                hi += v.max(0.)
            } else {
                lo = lo.min(v);
                hi = hi.max(v)
            }
        }
        min = min.min(lo);
        max = max.max(hi)
    }
    if max == min {
        max = 1.
    }
    let raw = ((max - min) / 4.).max(f64::MIN_POSITIVE);
    let base = 10f64.powf(raw.log10().floor());
    let step = [1., 1.25, 1.5, 2., 2.5, 3., 4., 5., 6., 8., 10.]
        .into_iter()
        .map(|x| x * base)
        .find(|v| *v >= raw)
        .unwrap_or(raw);
    (
        (min / step).floor() * step,
        (max / step).ceil() * step,
        step,
    )
}
fn cartesian(s: &mut String, c: &Chart, rows: &[Vec<f64>]) {
    let n = rows.len();
    let fields = rows[0].len();
    let stack = c.kind == Kind::Stacked;
    let bar = c.kind == Kind::Bar;
    let scatter = c.kind == Kind::Scatter;
    let (lo, hi, step) = axis_range(rows, stack);
    let left = if bar { 128. } else { 85. };
    let right = if bar && c.labels { 615. } else { 642. };
    let top = 108.;
    let bottom = if !c.legend {
        402.
    } else if fields > 4 {
        351.
    } else {
        364.
    };
    let (w, h) = (right - left, bottom - top);
    let x = |v: f64| left + w * (v - lo) / (hi - lo);
    let y = |v: f64| bottom - h * (v - lo) / (hi - lo);
    for i in 0..=((hi - lo) / step).round() as usize {
        let v = lo + step * i as f64;
        let d = if bar {
            label(
                s,
                x(v),
                bottom + 24.,
                &number(v),
                13.,
                "middle",
                MUTED,
                false,
            );
            format!("M{} {top}V{bottom}", x(v))
        } else {
            label(
                s,
                left - 12.,
                y(v) + 5.,
                &number(v),
                14.,
                "end",
                MUTED,
                false,
            );
            format!("M{left} {}H{right}", y(v))
        };
        if c.grid || v == 0. {
            path(
                s,
                &d,
                if v == 0. { "#b9c6d8" } else { RULE },
                1.,
                "none",
                1.,
            )
        }
    }
    let line = matches!(c.kind, Kind::Line | Kind::Area);
    let span = if bar { h } else { w } / n as f64;
    let center = |i: usize| {
        if bar {
            top + span * (i as f64 + 0.5)
        } else if line && n > 1 {
            left + w * i as f64 / (n - 1) as f64
        } else {
            left + span * (i as f64 + 0.5)
        }
    };
    if !scatter {
        let interval = if bar { n.div_ceil(17) } else { n.div_ceil(10) };
        for i in (0..n).step_by(interval) {
            let name = &c.cells[i + 1][0];
            if bar {
                label(
                    s,
                    left - 10.,
                    center(i) + 4.,
                    &short(name, 14),
                    13.,
                    "end",
                    MUTED,
                    false,
                )
            } else {
                label(
                    s,
                    center(i),
                    bottom + 25.,
                    &short(
                        name,
                        ((span * interval as f64 / 8.) as usize)
                            .clamp(4, if line { 8 } else { 16 }),
                    ),
                    14.,
                    "middle",
                    MUTED,
                    false,
                )
            }
        }
    }
    if line || scatter {
        let mut xs = (0..n).map(center).collect::<Vec<_>>();
        if scatter {
            let nums = c.cells[1..]
                .iter()
                .map(|r| r[0].trim().replace(',', ".").parse::<f64>().unwrap())
                .collect::<Vec<_>>();
            let (min, max) = (
                nums.iter().copied().fold(0., f64::min),
                nums.iter().copied().fold(0., f64::max),
            );
            let range = if min == max { 1. } else { max - min };
            xs = nums.iter().map(|v| left + w * (v - min) / range).collect();
            for i in 0..=4 {
                let t = i as f64 / 4.;
                label(
                    s,
                    left + t * w,
                    bottom + 25.,
                    &number(min + t * range),
                    13.,
                    "middle",
                    MUTED,
                    false,
                );
            }
        }
        for j in 0..fields {
            let color = hex(c.color(j));
            if line {
                let mut d = String::new();
                for (i, row) in rows.iter().enumerate() {
                    write!(
                        d,
                        "{}{} {}",
                        if i == 0 { "M" } else { "L" },
                        xs[i],
                        y(row[j])
                    )
                    .unwrap();
                }
                if c.kind == Kind::Area {
                    path(
                        s,
                        &format!("{d}L{} {}H{}Z", xs[n - 1], y(0.), xs[0]),
                        "none",
                        0.,
                        &color,
                        0.22,
                    );
                }
                path(s, &d, &color, 3., "none", 1.);
            }
            for (i, row) in rows.iter().enumerate() {
                dot(s, xs[i], y(row[j]), if scatter { 6.5 } else { 4.5 }, &color);
                if c.labels {
                    label(
                        s,
                        xs[i],
                        y(row[j]) - 10.,
                        &number(row[j]),
                        12.,
                        "middle",
                        INK,
                        false,
                    );
                }
            }
        }
        return;
    }
    let thickness = (span * 0.78 / (if stack { 1. } else { fields as f64 })).min(50.);
    for (i, row) in rows.iter().enumerate() {
        let (mut pos, mut neg) = (0., 0.);
        for (j, &v) in row.iter().enumerate() {
            let offset = if !stack {
                0.
            } else if v < 0. {
                let a = neg;
                neg += v;
                a
            } else {
                let a = pos;
                pos += v;
                a
            };
            let mid = center(i)
                + if stack {
                    0.
                } else {
                    (j as f64 - (fields as f64 - 1.) / 2.) * thickness
                };
            let color = hex(c.color(j));
            let end = v + offset;
            let size = thickness * 0.9;
            if bar {
                rect(
                    s,
                    x(0.).min(x(v)),
                    mid - size / 2.,
                    (x(0.) - x(v)).abs(),
                    size,
                    &color,
                );
                if c.labels {
                    label(
                        s,
                        x(v) + if v < 0. { -5. } else { 5. },
                        mid + 4.,
                        &number(v),
                        thickness.min(12.),
                        if v < 0. { "end" } else { "start" },
                        INK,
                        false,
                    );
                }
            } else {
                rect(
                    s,
                    mid - size / 2.,
                    y(offset).min(y(end)),
                    size,
                    (y(offset) - y(end)).abs(),
                    &color,
                );
                if c.labels {
                    let yy = if stack {
                        y(offset + v / 2.) + 4.
                    } else if v < 0. {
                        y(end) + 13.
                    } else {
                        y(end) - 6.
                    };
                    let val = number(v);
                    label(
                        s,
                        mid,
                        yy,
                        &val,
                        (size * 1.8 / val.chars().count() as f64).min(12.),
                        "middle",
                        if stack { contrast(c.color(j)) } else { INK },
                        true,
                    );
                }
            }
        }
    }
}

pub(super) fn scene(c: &Chart) -> Result<String, &'static str> {
    let rows = c.values()?;
    let mut s = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" font-family="TeX Gyre Heros, CMU Sans Serif, Libertinus Serif"><rect width="100%" height="100%" fill="white"/>"#
    );
    label(
        &mut s,
        32.,
        46.,
        &short(&c.title, 66),
        (950. / c.title.chars().count().clamp(1, 66) as f64).min(26.),
        "start",
        INK,
        true,
    );
    label(
        &mut s,
        33.,
        73.,
        &short(&c.subtitle, 84),
        (1040. / c.subtitle.chars().count().clamp(1, 84) as f64).min(16.),
        "start",
        MUTED,
        false,
    );
    if c.kind.slices() {
        pie(&mut s, c, &rows)
    } else {
        legend(&mut s, c);
        if c.kind == Kind::Radar {
            let max = rows.iter().flatten().copied().fold(0., f64::max);
            radar(&mut s, c, &rows, if max == 0. { 1. } else { max });
        } else {
            cartesian(&mut s, c, &rows)
        }
    }
    s.push_str("</svg>");
    Ok(s)
}
