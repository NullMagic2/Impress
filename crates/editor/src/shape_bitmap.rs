pub use render::shape_bitmap::{OutlinePattern, OutlineWeight, ShapeAppearance, ShapeArrow};

/// Encode zero-rotation artwork with its stored rotation applied.
pub fn encode_shape(shape: &ShapeAppearance, artwork: &image::RgbaImage) -> Result<Vec<u8>, String> {
    if shape.rotation == 0.0 {
        return shape.encode_frame(artwork);
    }
    shape.encode_frame(&super::picture_rotation::rotate_rgba(artwork, shape.rotation)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EditorState;

    #[test]
    fn earlier_shape_metadata_uses_the_original_solid_outline() {
        let earlier = r#"{"preset":"rect","fill":[65,115,190],"outline":[77,77,77],"rotation":0.0}"#;
        assert_eq!(serde_json::from_str::<ShapeAppearance>(earlier).unwrap(), ShapeAppearance::new("rect"));
    }

    #[test]
    fn recoloring_preserves_the_shape_frame_and_is_undoable_after_rotation() {
        let artwork = image::RgbaImage::from_pixel(12, 10, image::Rgba([65, 115, 190, 255]));
        let mut shape = ShapeAppearance::new("rect");
        let original = encode_shape(&shape, &artwork).unwrap();
        assert_eq!(ShapeAppearance::from_png(&original), Some(shape.clone()));

        let mut editor = EditorState::new(model::Document::default());
        let paragraph = model::document_paragraphs(&editor.document)[0].id.clone();
        editor.set_caret(paragraph, 0);
        let id = editor.insert_shape(original, "Rectangle".into()).unwrap();
        editor.resize_picture(&id, 25.0, 40.0).unwrap();
        editor.rotate_picture(&id, 90.0).unwrap();
        let frame = editor.picture_size(&id);
        let resource = editor.picture_resource(&id).unwrap();
        shape = ShapeAppearance::from_png(resource.data.as_slice()).unwrap();
        assert_eq!(shape.rotation, 90.0);
        let previous = shape.clone();
        shape.fill = None;
        shape.outline = Some([20, 80, 180]);
        shape.weight = OutlineWeight::Thick;
        shape.pattern = OutlinePattern::DashDot;
        editor.update_shape_artwork(&id, encode_shape(&shape, &artwork).unwrap()).unwrap();
        assert_eq!(editor.picture_size(&id), frame);

        let appearance = |editor: &EditorState| {
            ShapeAppearance::from_png(editor.picture_resource(&id).unwrap().data.as_slice())
        };
        assert_eq!(appearance(&editor), Some(shape.clone()));
        assert!(editor.undo());
        assert_eq!(appearance(&editor), Some(previous));
        assert!(editor.redo());
        assert_eq!(appearance(&editor), Some(shape));
    }
}
