use super::*;
use std::fmt::Write;

const CHART_PROMPT: &str = "Enter one category and value per line, for example A = 12.";
const INVALID_DATA: &str = "Enter between 1 and 32 categories, each with a name and a finite numeric value.";

fn chart_data(input: &str) -> Option<Vec<(&str, f64)>> {
    let mut rows = Vec::new();
    for line in input.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (label, value) = line.rsplit_once('=')?;
        let label = label.trim();
        let value: f64 = value.trim().replace(',', ".").parse().ok()?;
        if label.is_empty() || !value.is_finite() || rows.len() == 32 { return None; }
        rows.push((label, value));
    }
    (!rows.is_empty()).then_some(rows)
}

// Each row has its own viewport so a long category name cannot cover a bar.
fn chart_image(rows: &[(&str, f64)]) -> Result<(Vec<u8>, u32), String> {
    let height = 24 + rows.len() as u32 * 36;
    let magnitude = rows.iter().map(|(_, value)| value.abs()).fold(0.0, f64::max);
    let normalized = |value: f64| if magnitude == 0.0 { 0.0 } else { value / magnitude };
    let min = rows.iter().map(|(_, value)| normalized(*value)).fold(0.0, f64::min);
    let max = rows.iter().map(|(_, value)| normalized(*value)).fold(0.0, f64::max);
    let scale = 340.0 / (max - min).max(1.0);
    let zero = 230.0 - min * scale;
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="720" height="{height}" font-family="Libertinus Serif" font-size="18"><rect width="100%" height="100%" fill="white"/><path d="M{zero} 5 V{height}" stroke="gray"/>"#);
    for (idx, (label, value)) in rows.iter().enumerate() {
        let x = zero + normalized(*value) * scale;
        let left = x.min(zero);
        let width = (x - zero).abs();
        let y = 12 + idx * 36;
        let label = label.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        write!(svg, r#"<svg x="8" y="{y}" width="215" height="30"><text y="21">{label}</text></svg><rect x="{left}" y="{y}" width="{width}" height="24" fill="steelblue"/><text x="584" y="{}">{value}</text>"#, y+19).unwrap();
    }
    svg.push_str("</svg>");
    let mut options = resvg::usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    for font in typst_assets::fonts() { options.fontdb_mut().load_font_data(font.to_vec()); }
    let tree = resvg::usvg::Tree::from_str(&svg, &options).map_err(|e| e.to_string())?;
    let mut pixmap = tiny_skia::Pixmap::new(1440, height * 2).ok_or("Unable to draw chart")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(2.0, 2.0), &mut pixmap.as_mut());
    Ok((pixmap.encode_png().map_err(|error| error.to_string())?, height))
}

pub(super) fn chart(ribbon: &Ribbon) -> Result<(), String> {
    let mut draft = "A = 12\nB = 8\nC = 16".to_owned();
    let mut prompt = CHART_PROMPT;
    loop {
        let Some(input) = input_dialog::text(&ribbon.ui.main_frame, "Chart", prompt, &draft, true) else { return Ok(()) };
        let Some(rows) = chart_data(&input) else { draft = input; prompt = INVALID_DATA; continue };
        let (data, height) = chart_image(&rows)?;
        let width_mm = 130.0;
        ribbon.edit(|editor| editor.insert_inline_image("image/png".into(), Some("chart.png".into()), data, width_mm,
            width_mm * height as f32 / 720.0, Some(input)))?;
        ribbon.focus_document();
        return Ok(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chart_with_signed_values_and_multilingual_labels() {
        let rows = chart_data("Ελλάδα = -8,5\n日本 & <東京> = 16\nC = 0").unwrap();
        assert_eq!(rows[0].1, -8.5);
        let (png, _) = chart_image(&rows).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        for bad in ["", "= 4", "A = NaN", "A = inf", "A = x"] { assert!(chart_data(bad).is_none()); }
    }
}
