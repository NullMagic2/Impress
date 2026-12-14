//! Pictures as `image(...)` calls on virtual files. The bytes never leave the
//! document: the source preview serves them from `Document.resources` under
//! `/impress-resources/`, so the generated source stays short and readable.
use crate::text_export::typst_string;
use model::{Document, ImageAlignment, Resource, ResourceId};
use std::sync::Arc;

/// The virtual folder that holds the document's pictures.
pub const RESOURCE_FOLDER: &str = "impress-resources";

fn extension(media_type: &str) -> Option<&'static str> {
    Some(match media_type {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        _ => return None,
    })
}

/// The path, without its leading slash, of a resource Typst can draw.
fn file_name(resource: &Resource) -> Option<String> {
    let extension = extension(&resource.media_type)?;
    if resource.data.is_empty() { return None; }
    let stem: String = resource.id.0.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    Some(format!("{RESOURCE_FOLDER}/{stem}.{extension}"))
}

/// Every picture the generated source can refer to, by its virtual path.
pub fn preview_files(document: &Document) -> Vec<(String, Arc<Vec<u8>>)> {
    document.resources.values()
        .filter_map(|resource| Some((file_name(resource)?, Arc::clone(&resource.data))))
        .collect()
}

/// `image("/impress-resources/…", width: …, height: …)` for a picture.
pub(crate) fn image(document: &Document, id: &ResourceId, width_mm: f32, height_mm: f32) -> Option<String> {
    let path = file_name(document.resources.get(id)?)?;
    let size = |value: f32| (value.is_finite() && value > 0.0).then(|| format!("{value:.3}mm"));
    let mut args = vec![typst_string(&format!("/{path}"))];
    if let Some(width) = size(width_mm) { args.push(format!("width: {width}")); }
    if let Some(height) = size(height_mm) { args.push(format!("height: {height}")); }
    if args.len() == 3 { args.push("fit: \"stretch\"".into()); }
    Some(format!("image({})", args.join(", ")))
}

/// A picture in running text.
pub(crate) fn inline(document: &Document, id: &ResourceId, width_mm: f32, height_mm: f32) -> Option<String> {
    image(document, id, width_mm, height_mm).map(|image| format!("#box({image})"))
}

/// A picture on its own line, aligned as in the document.
pub(crate) fn block(document: &Document, id: &ResourceId, width_mm: f32, height_mm: f32, alignment: ImageAlignment) -> Option<String> {
    let image = image(document, id, width_mm, height_mm)?;
    Some(match alignment {
        ImageAlignment::Left => format!("#{image}"),
        ImageAlignment::Center => format!("#align(center, {image})"),
        ImageAlignment::Right => format!("#align(right, {image})"),
    })
}
