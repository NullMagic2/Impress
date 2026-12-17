//! An editable chart travels with its fallback artwork, like Impress shapes.
//! The uncompressed UTF-8 iTXt record survives native and DOCX image round trips.
use serde::{Deserialize, Serialize};
use std::io::Cursor;

const KEY: &str = "Impress Chart 1";
const MAX_BYTES: usize = 128 * 1024;
pub const MAX_ROWS: usize = 32;
pub const MAX_SERIES: usize = 6;
pub type Color = [u8; 3];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
    Radar,
    Stacked,
}

impl Kind {
    pub fn slices(self) -> bool {
        matches!(self, Self::Pie | Self::Doughnut)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Chart {
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    /// First row is the field names. First column is the category or x coordinate.
    pub cells: Vec<Vec<String>>,
    pub palette: usize,
    pub series_colors: Vec<Option<Color>>,
    pub slice_colors: Vec<Option<Color>>,
    pub legend: bool,
    pub labels: bool,
    pub grid: bool,
    pub rotation: f32,
}

pub const PALETTES: [[u32; 6]; 6] = [
    [0xed4345, 0x0aac9c, 0x8854da, 0xffb02e, 0x3891df, 0xed5c9e],
    [0xf58235, 0x80b137, 0xf3bb20, 0x239e91, 0xdd515d, 0x784cc5],
    [0x4264e8, 0x12b5a2, 0xff9a54, 0x9063e6, 0xf16383, 0x66bdf6],
    [0xe7463c, 0xffb23e, 0x803ac2, 0xe581ab, 0xd14d89, 0x624779],
    [0x197763, 0x9cc846, 0xeabb44, 0x299e83, 0x68c5b3, 0x4c80a1],
    [0x7053d5, 0xe44566, 0xffa357, 0xac5ed3, 0x438cce, 0x51c0af],
];

pub fn swatch(palette: usize, index: usize) -> Color {
    let [_, r, g, b] = PALETTES[palette][index % 6].to_be_bytes();
    [r, g, b]
}

fn number(s: &str) -> Result<f64, &'static str> {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= 1e12)
        .ok_or("Enter a number between −10¹² and 10¹² in each value cell.")
}

impl Chart {
    pub fn colors_mut(&mut self) -> &mut Vec<Option<Color>> {
        if self.kind.slices() {
            &mut self.slice_colors
        } else {
            &mut self.series_colors
        }
    }
    pub fn color(&self, index: usize) -> Color {
        let overrides = if self.kind.slices() {
            &self.slice_colors
        } else {
            &self.series_colors
        };
        overrides
            .get(index)
            .copied()
            .flatten()
            .unwrap_or_else(|| swatch(self.palette, index))
    }

    pub fn values(&self) -> Result<Vec<Vec<f64>>, &'static str> {
        if !(2..=MAX_ROWS + 1).contains(&self.cells.len())
            || !(2..=MAX_SERIES + 1).contains(&self.cells[0].len())
            || self.cells.iter().any(|r| r.len() != self.cells[0].len())
        {
            return Err("Use a header and 1–32 rows with 1–6 value columns.");
        }
        if self.cells[0].iter().any(|v| v.trim().is_empty())
            || self.cells.iter().any(|r| r[0].trim().is_empty())
        {
            return Err("Enter all field names and categories.");
        }
        if self
            .cells
            .iter()
            .flatten()
            .chain([&self.title, &self.subtitle])
            .any(|v| v.len() > 512 || v.chars().any(char::is_control))
        {
            return Err("Use shorter labels and single-line cells.");
        }
        if self.kind == Kind::Radar && self.cells.len() < 4 {
            return Err("Radar charts need at least three categories.");
        }
        let mut rows = Vec::new();
        for row in &self.cells[1..] {
            if self.kind == Kind::Scatter && number(&row[0]).is_err() {
                return Err("Scatter charts need numbers in the first column.");
            }
            let vals = row[1..]
                .iter()
                .map(|s| number(s))
                .collect::<Result<Vec<_>, _>>()?;
            if (self.kind.slices() && vals[0] < 0.)
                || (self.kind == Kind::Radar && vals.iter().any(|v| *v < 0.))
            {
                return Err("Use nonnegative values for this chart type.");
            }
            rows.push(vals);
        }
        if self.kind.slices() && rows.iter().all(|r| r[0] == 0.) {
            return Err("Enter at least one positive value.");
        }
        Ok(rows)
    }
    pub fn from_png(data: &[u8]) -> Option<Self> {
        if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return None;
        }
        let mut decoder = png::Decoder::new(Cursor::new(data));
        decoder.set_limits(png::Limits {
            bytes: MAX_BYTES * 2,
        });
        let reader = decoder.read_info().ok()?;
        let item = reader
            .info()
            .utf8_text
            .iter()
            .find(|t| t.keyword == KEY && !t.compressed)?;
        let text = item.get_text().ok()?;
        if text.len() > MAX_BYTES {
            return None;
        }
        let chart: Self = serde_json::from_str(&text).ok()?;
        if chart.palette >= PALETTES.len()
            || chart.slice_colors.len() > MAX_ROWS
            || chart.series_colors.len() > MAX_SERIES
            || !chart.rotation.is_finite()
        {
            return None;
        }
        chart.values().ok()?;
        Some(chart)
    }
    pub fn encode_frame(&self, frame: &image::RgbaImage) -> Result<Vec<u8>, String> {
        self.values()?;
        let json = serde_json::to_string(self).map_err(|e| e.to_string())?;
        if json.len() > MAX_BYTES {
            return Err("Use shorter labels and single-line cells.".into());
        }
        let mut bytes = Vec::new();
        let mut enc = png::Encoder::new(&mut bytes, frame.width(), frame.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.add_itxt_chunk(KEY.into(), json)
            .map_err(|e| e.to_string())?;
        let mut out = enc.write_header().map_err(|e| e.to_string())?;
        out.write_image_data(frame.as_raw())
            .map_err(|e| e.to_string())?;
        out.finish().map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}
