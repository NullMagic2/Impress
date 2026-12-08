//! Picture captions live in the same text stream as their picture. They are
//! ordinary styled paragraphs, so the page editor, DOCX and print share them.
use super::*;
use model::{ParagraphProperties, Style, StyleKind, StyleSheet};

impl EditorState {
    pub fn insert_picture_caption(&mut self, picture: &NodeId) -> Result<(), String> {
        let mut staged = self.clone();
        let mut changes = Vec::new();
        staged.insert_caption_into(picture, &mut changes)?;
        staged.commit("Insert caption", changes, self.selection.clone(), None)?;
        *self = staged;
        Ok(())
    }

    pub fn insert_figure(&mut self, media: String, name: Option<String>, data: Vec<u8>, width: f32, height: f32) -> Result<(), String> {
        let mut staged = self.clone();
        let mut changes = Vec::new();
        let picture = staged.insert_inline_image_into(media, name.clone(), data, width, height, name, &mut changes)?;
        staged.insert_caption_into(&picture, &mut changes)?;
        staged.commit("Insert figure", changes, self.selection.clone(), None)?;
        *self = staged;
        Ok(())
    }

    fn insert_caption_into(&mut self, picture: &NodeId, changes: &mut Vec<Mutation>) -> Result<(), String> {
        let mut caption = Paragraph::plain("");
        caption.style = Some(caption_style(&mut self.document.styles, changes));
        let container = self
            .insert_caption_paragraph(picture, &caption)
            .ok_or("The selected object is no longer in the document")?;
        changes.push(container);
        self.set_caret(caption.id, 0);
        Ok(())
    }

    fn insert_caption_paragraph(
        &mut self,
        picture: &NodeId,
        caption: &Paragraph,
    ) -> Option<Mutation> {
        for section in &mut self.document.sections {
            let Some(sibling) = caption_sibling(&section.blocks, picture).or_else(|| {
                section
                    .header_footers()
                    .find_map(|stream| caption_sibling(&stream.stream.blocks, picture))
            }) else {
                continue;
            };
            let mut after = section.clone();
            if insert_paragraph_after_in_section(&mut after, &sibling, caption.clone()) {
                let before = std::mem::replace(section, after.clone());
                return Some(Mutation::SectionChanged {
                    section_id: after.id.clone(),
                    before,
                    after,
                });
            }
        }
        for (id, note) in &mut self.document.review.footnotes {
            let Some(sibling) = caption_sibling(&note.blocks, picture) else {
                continue;
            };
            let mut after = note.clone();
            if insert_paragraph_after_in_blocks(&mut after.blocks, &sibling, caption.clone()) {
                let before = std::mem::replace(note, after.clone());
                return Some(Mutation::FootnoteChanged {
                    id: id.clone(),
                    before,
                    after,
                });
            }
        }
        None
    }
}

/// Resolve only actual image IDs, including pictures in text boxes and linked runs.
fn caption_sibling(blocks: &[Block], picture: &NodeId) -> Option<NodeId> {
    fn inlines(items: &[Inline], owner: &NodeId, picture: &NodeId) -> Option<NodeId> {
        items.iter().find_map(|item| match item {
            Inline::Image(image) if &image.id == picture => Some(owner.clone()),
            Inline::Hyperlink(link) => inlines(&link.content, owner, picture),
            Inline::TextBox(text_box) => caption_sibling(&text_box.blocks, picture),
            _ => None,
        })
    }
    blocks.iter().find_map(|block| match block {
        Block::Image(image) if &image.id == picture => Some(
            image
                .anchor
                .as_ref()
                .map_or(&image.id, |anchor| &anchor.paragraph)
                .clone(),
        ),
        Block::Paragraph(paragraph) => inlines(&paragraph.content, &paragraph.id, picture),
        Block::Table(table) => table
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .find_map(|cell| caption_sibling(&cell.blocks, picture)),
        _ => None,
    })
}

fn caption_style(sheet: &mut StyleSheet, changes: &mut Vec<Mutation>) -> StyleId {
    // Imported documents can already define a paragraph or character style
    // called Caption. Reuse a paragraph style and preserve conflicting styles.
    let mut index = 1;
    let (id, name) = loop {
        let (id, name) = if index == 1 {
            (StyleId::from("Caption"), "Caption".to_string())
        } else {
            (
                StyleId(format!("Caption{index}")),
                format!("Caption {index}"),
            )
        };
        let named = sheet.id_by_name(&name);
        for candidate in [Some(&id), named.as_ref()].into_iter().flatten() {
            if let Some(style) = sheet
                .get(candidate)
                .filter(|style| style.kind == StyleKind::Paragraph)
            {
                return style.id.clone();
            }
        }
        if !sheet.styles.contains_key(&id) && named.is_none() {
            break (id, name);
        }
        index += 1;
    };
    let before = sheet.clone();
    let base = sheet
        .default_paragraph_style
        .clone()
        .unwrap_or_else(|| StyleId::from(STYLE_NORMAL));
    sheet.styles.insert(
        id.clone(),
        Style {
            id: id.clone(),
            name,
            kind: StyleKind::Paragraph,
            based_on: Some(base.clone()),
            next_style: Some(base),
            character: CharacterProperties {
                italic: Some(true),
                ..Default::default()
            },
            paragraph: ParagraphProperties {
                keep_lines_together: Some(true),
                ..Default::default()
            },
            formatting: Default::default(),
        },
    );
    changes.push(Mutation::StylesChanged {
        before,
        after: sheet.clone(),
    });
    id
}
