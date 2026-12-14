//! Appearance of an Impress shape stored in its PNG, so document formats
//! that preserve picture bytes also preserve the editable appearance.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Cursor};
use crate::picture_shapes::GeometryPath;

const KEYWORD: &str = "Impress Shape";
const MAX_METADATA_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeAppearance {
    pub preset: String,
    pub fill: Option<[u8; 3]>,
    pub outline: Option<[u8; 3]>,
    #[serde(default)]
    pub weight: OutlineWeight,
    #[serde(default)]
    pub pattern: OutlinePattern,
    #[serde(default)]
    pub start_arrow: ShapeArrow,
    #[serde(default)]
    pub end_arrow: ShapeArrow,
    pub rotation: f32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub elements: BTreeMap<usize, ElementColors>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementPaint {
    #[default]
    Inherit,
    None,
    Color([u8; 3]),
}

impl ElementPaint {
    fn resolve(self, base: Option<[u8; 3]>) -> Option<[u8; 3]> {
        match self {
            Self::Inherit => base,
            Self::None => None,
            Self::Color(rgb) => Some(rgb),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ElementColors {
    pub fill: ElementPaint,
    pub outline: ElementPaint,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutlineWeight { Hairline, Thin, #[default] Medium, Thick, Heavy, ExtraHeavy }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutlinePattern {
    #[default]
    Solid,
    SquareDots,
    RoundDots,
    ShortDashes,
    LongDashes,
    RoundedDashes,
    DashDot,
    DashDotDot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeArrow { #[default] None, Open, Filled, Diamond }

impl ShapeAppearance {
    pub fn new(preset: &str) -> Self {
        Self {
            preset: preset.to_owned(),
            fill: Some([65, 115, 190]),
            outline: Some([77, 77, 77]),
            weight: OutlineWeight::default(),
            pattern: OutlinePattern::default(),
            start_arrow: ShapeArrow::None,
            end_arrow: ShapeArrow::None,
            rotation: 0.0,
            elements: BTreeMap::new(),
        }
    }

    pub fn element_colors(&self, index: usize) -> ElementColors {
        self.elements.get(&index).copied().unwrap_or_default()
    }

    pub fn set_element_colors(&mut self, index: usize, colors: ElementColors) {
        if colors == ElementColors::default() {
            self.elements.remove(&index);
        } else {
            self.elements.insert(index, colors);
        }
    }

    pub fn element_fill(&self, index: usize, part: &GeometryPath) -> Option<[u8; 3]> {
        if !part.fill { return None; }
        self.element_colors(index).fill.resolve(self.fill)
    }

    pub fn element_outline(&self, index: usize, part: &GeometryPath) -> Option<[u8; 3]> {
        self.element_colors(index).outline.resolve(self.outline.filter(|_| part.stroke))
    }

    pub fn from_png(bytes: &[u8]) -> Option<Self> {
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return None;
        }
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_limits(png::Limits { bytes: 128 * 1024 });
        let reader = decoder.read_info().ok()?;
        let entry = reader.info().uncompressed_latin1_text.iter().find(|entry| {
            entry.keyword == KEYWORD && entry.text.len() <= MAX_METADATA_BYTES
        })?;
        let shape: Self = serde_json::from_str(&entry.text).ok()?;
        (shape.rotation.is_finite()
            && (1..=64).contains(&shape.preset.len())
            && shape.preset.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(shape)
    }

    pub fn encode_frame(&self, frame: &image::RgbaImage) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, frame.width(), frame.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let metadata = serde_json::to_string(self).map_err(|e| e.to_string())?;
        if metadata.len() > MAX_METADATA_BYTES {
            return Err("Shape appearance metadata is too large".into());
        }
        encoder.add_text_chunk(KEYWORD.to_owned(), metadata).map_err(|e| e.to_string())?;
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(frame.as_raw()).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}

/// Recognize artwork inserted before shape metadata was stored. Compare
/// the bytes so an ordinary image named after a preset stays a picture.
pub fn picture_shape(original_name: Option<&str>, data: &[u8]) -> Option<ShapeAppearance> {
    if let Some(shape) = ShapeAppearance::from_png(data) {
        return Some(shape);
    }
    let preset = original_name?.strip_suffix(".png")?;
    let preset = crate::picture_shapes::preset_names().find(|name| *name == preset)?;
    thread_local! {
        static ORIGINALS: std::cell::RefCell<std::collections::HashMap<&'static str, Vec<u8>>> =
            Default::default();
    }
    ORIGINALS.with(|originals| {
        let mut originals = originals.borrow_mut();
        let bytes = originals.entry(preset).or_insert_with(|| original_shape(preset).unwrap_or_default());
        (!bytes.is_empty() && bytes == data).then(|| ShapeAppearance::new(preset))
    })
}

fn original_shape(preset: &str) -> Option<Vec<u8>> {
    use crate::picture_shapes::{geometry, skia_path};
    use tiny_skia::{FillRule, Paint, Pixmap, Stroke, Transform};

    let shape = ShapeAppearance::new(preset);
    let mut pixmap = Pixmap::new(512, 512)?;
    let geometry = geometry(preset, &Default::default(), 506.0, 506.0)?;
    let paint = |[r, g, b]: [u8; 3]| {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        paint.anti_alias = true;
        paint
    };
    let fill = paint(shape.fill?);
    let outline = paint(shape.outline?);
    let transform = Transform::from_translate(3.0, 3.0);
    for part in geometry.iter().filter(|part| part.fill) {
        if let Some(path) = skia_path(&part.path) {
            pixmap.fill_path(&path, &fill, FillRule::Winding, transform, None);
        }
    }
    let stroke = Stroke { width: 1.0, ..Default::default() };
    for part in geometry.iter().filter(|part| part.stroke) {
        if let Some(path) = skia_path(&part.path) {
            pixmap.stroke_path(&path, &outline, &stroke, transform, None);
        }
    }
    pixmap.encode_png().ok()
}
