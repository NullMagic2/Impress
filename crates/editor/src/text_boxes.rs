//! Text boxes as Word treats them: one object you can resize from its handles
//! and drag by its border. A box is an inline item in a paragraph. A floating
//! box stays in that paragraph and is anchored to it, so the anchor moves with
//! the paragraph's text through splits and joins.
use super::*;
use model::{AnchorReference, ImageAnchor, ImageWrap, TextBox};

/// Text boxes are resized between these sizes, in millimetres.
const MIN_MM: f32 = 2.0;
const MAX_MM: f32 = 1000.0;

fn box_in_items<'a>(items: &'a [Inline], id: &NodeId) -> Option<&'a TextBox> {
    items.iter().find_map(|item| match item {
        Inline::TextBox(boxed) if &boxed.id == id => Some(boxed),
        Inline::TextBox(boxed) => box_in_blocks(&boxed.blocks, id),
        Inline::Hyperlink(link) => box_in_items(&link.content, id),
        _ => None,
    })
}
fn box_in_blocks<'a>(blocks: &'a [Block], id: &NodeId) -> Option<&'a TextBox> {
    blocks.iter().find_map(|block| match block {
        Block::Paragraph(paragraph) => box_in_items(&paragraph.content, id),
        Block::Table(table) => table.rows.iter().flat_map(|row| &row.cells).find_map(|cell| box_in_blocks(&cell.blocks, id)),
        _ => None,
    })
}
/// Applies `edit` to the box `id` in these items, nested boxes included.
fn edit_box_in_items(items: &mut [Inline], id: &NodeId, edit: &mut impl FnMut(&mut TextBox)) -> bool {
    for item in items {
        match item {
            Inline::TextBox(boxed) if &boxed.id == id => { edit(boxed); return true; }
            Inline::TextBox(boxed) => if edit_box_in_blocks(&mut boxed.blocks, id, edit) { return true; },
            Inline::Hyperlink(link) => if edit_box_in_items(&mut link.content, id, edit) { return true; },
            _ => {}
        }
    }
    false
}
fn edit_box_in_blocks(blocks: &mut [Block], id: &NodeId, edit: &mut impl FnMut(&mut TextBox)) -> bool {
    for block in blocks {
        match block {
            Block::Paragraph(paragraph) => if edit_box_in_items(&mut paragraph.content, id, edit) { return true; },
            Block::Table(table) => for row in &mut table.rows { for cell in &mut row.cells {
                if edit_box_in_blocks(&mut cell.blocks, id, edit) { return true; }
            }},
            _ => {}
        }
    }
    false
}
/// The innermost box among `items` whose story holds `paragraph`.
fn owner_in_items(items: &[Inline], paragraph: &NodeId) -> Option<NodeId> {
    items.iter().find_map(|item| match item {
        Inline::TextBox(boxed) => owner_in_blocks(&boxed.blocks, paragraph).or_else(|| {
            boxed.blocks.iter().any(|b| holds(b, paragraph)).then(|| boxed.id.clone())
        }),
        Inline::Hyperlink(link) => owner_in_items(&link.content, paragraph),
        _ => None,
    })
}
/// The block is the paragraph, or a table holding it outside any box.
fn holds(block: &Block, paragraph: &NodeId) -> bool {
    match block {
        Block::Paragraph(p) => &p.id == paragraph,
        Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).any(|c| c.blocks.iter().any(|b| holds(b, paragraph))),
        _ => false,
    }
}
fn owner_in_blocks(blocks: &[Block], paragraph: &NodeId) -> Option<NodeId> {
    blocks.iter().find_map(|block| match block {
        Block::Paragraph(p) => owner_in_items(&p.content, paragraph),
        Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).find_map(|c| owner_in_blocks(&c.blocks, paragraph)),
        _ => None,
    })
}
fn has_box(items: &[Inline], id: &NodeId) -> bool {
    items.iter().any(|item| match item {
        Inline::TextBox(boxed) => &boxed.id == id,
        Inline::Hyperlink(link) => has_box(&link.content, id),
        _ => false,
    })
}

impl EditorState {
    pub fn text_box(&self, id: &NodeId) -> Option<&TextBox> {
        self.document.sections.iter().find_map(|section| box_in_blocks(&section.blocks, id)
            .or_else(|| section.header_footers().find_map(|hf| box_in_blocks(&hf.stream.blocks, id))))
    }
    /// The text box whose text holds `paragraph`, the innermost one when
    /// boxes are nested.
    pub fn text_box_of(&self, paragraph: &NodeId) -> Option<NodeId> {
        self.document.sections.iter().find_map(|section| owner_in_blocks(&section.blocks, paragraph)
            .or_else(|| section.header_footers().find_map(|hf| owner_in_blocks(&hf.stream.blocks, paragraph))))
    }
    /// The top-level body paragraph holding the box, if it is in one. Only
    /// such boxes can float.
    pub fn text_box_body_paragraph(&self, id: &NodeId) -> Option<NodeId> {
        self.document.sections.iter().flat_map(|s| &s.blocks).find_map(|block| match block {
            Block::Paragraph(p) if has_box(&p.content, id) => Some(p.id.clone()),
            _ => None,
        })
    }
    /// Is the box floating (anchored, with text wrapping round it)?
    pub fn text_box_floats(&self, id: &NodeId) -> bool {
        self.text_box(id).is_some_and(|boxed| boxed.anchor.is_some() && boxed.wrap != ImageWrap::Inline)
    }
    fn edit_text_box(&mut self, label: &'static str, id: &NodeId, mut edit: impl FnMut(&mut TextBox)) -> Result<(), String> {
        self.edit_object_with(label, Vec::new(), |blocks| edit_box_in_blocks(blocks, id, &mut edit))
    }
    pub fn resize_text_box(&mut self, id: &NodeId, width_mm: f32, height_mm: f32) -> Result<(), String> {
        if !width_mm.is_finite() || !height_mm.is_finite() {
            return Err("Text box dimensions must be numbers".into());
        }
        let (width_mm, height_mm) = (width_mm.clamp(MIN_MM, MAX_MM), height_mm.clamp(MIN_MM, MAX_MM));
        self.edit_text_box("Resize text box", id, |boxed| { boxed.width_mm = width_mm; boxed.height_mm = height_mm; })
    }
    /// Floats the box at `x_mm`, `y_mm` from the start of the paragraph that
    /// holds it, with `wrap` round it (or keeps its wrapping if it already
    /// floats). The paragraph must be a top-level body paragraph in a
    /// one-column section.
    pub fn place_text_box(&mut self, id: &NodeId, x_mm: f32, y_mm: f32, wrap: ImageWrap, gap_mm: f32) -> Result<(), String> {
        let paragraph = self.text_box_body_paragraph(id)
            .ok_or("Only text boxes in the body text can float; boxes in tables, headers or other boxes stay in line")?;
        let section = self.document.sections.iter()
            .find(|s| s.blocks.iter().any(|b| matches!(b, Block::Paragraph(p) if p.id == paragraph)))
            .ok_or("Text box paragraph not found")?;
        if section.properties.column_count > 1 { return Err("Floating text boxes need a one-column section".into()); }
        let current = self.text_box(id).ok_or("Text box not found")?;
        let wrap = if current.anchor.is_some() && current.wrap != ImageWrap::Inline { current.wrap } else { wrap };
        let gap_mm = current.anchor.as_ref().map_or(gap_mm, |anchor| anchor.gap_mm);
        let anchor = ImageAnchor { paragraph, reference: AnchorReference::Paragraph, x_mm, y_mm, gap_mm, locked: false };
        anchor.validate()?;
        self.edit_text_box("Move text box", id, |boxed| { boxed.anchor = Some(anchor.clone()); boxed.wrap = wrap; })
    }
    /// Moves a floating box by `dx_mm`, `dy_mm`.
    pub fn move_floating_text_box(&mut self, id: &NodeId, dx_mm: f32, dy_mm: f32) -> Result<(), String> {
        let boxed = self.text_box(id).ok_or("Text box not found")?;
        let anchor = boxed.anchor.clone().filter(|_| boxed.wrap != ImageWrap::Inline).ok_or("The text box is in line with the text")?;
        if anchor.reference != AnchorReference::Paragraph {
            let mut moved = anchor;
            moved.x_mm += dx_mm; moved.y_mm += dy_mm; moved.validate()?;
            return self.edit_text_box("Move text box", id, |boxed| boxed.anchor = Some(moved.clone()));
        }
        self.place_text_box(id, anchor.x_mm + dx_mm, anchor.y_mm + dy_mm, boxed.wrap, anchor.gap_mm)
    }
    pub fn delete_text_box(&mut self, id: &NodeId) -> Result<(), String> {
        fn remove(items: &mut Vec<Inline>, id: &NodeId) -> bool {
            if let Some(at) = items.iter().position(|item| matches!(item, Inline::TextBox(b) if &b.id == id)) { items.remove(at); return true; }
            for item in items.iter_mut() {
                match item {
                    Inline::TextBox(boxed) => if remove_in_blocks(&mut boxed.blocks, id) { return true; },
                    Inline::Hyperlink(link) => if remove(&mut link.content, id) { return true; },
                    _ => {}
                }
            }
            false
        }
        fn remove_in_blocks(blocks: &mut [Block], id: &NodeId) -> bool {
            for block in blocks {
                match block {
                    Block::Paragraph(p) => if remove(&mut p.content, id) {
                        p.content = normalized_content(std::mem::take(&mut p.content)).into(); return true;
                    },
                    Block::Table(t) => for row in &mut t.rows { for cell in &mut row.cells {
                        if remove_in_blocks(&mut cell.blocks, id) { return true; }
                    }},
                    _ => {}
                }
            }
            false
        }
        // The caret may be inside the box; put it where the box was.
        let position = self.text_box_position(id);
        self.selection = position.clone().map(Selection::collapsed);
        self.edit_object_with("Delete text box", Vec::new(), |blocks| remove_in_blocks(blocks, id))?;
        if let Some(position) = position {
            self.set_caret(position.node_id, position.byte_offset);
            if let Some(record) = self.undo.last_mut() { std::sync::Arc::make_mut(record).after_selection = self.selection.clone(); }
        }
        Ok(())
    }
    /// Where the box stands in its paragraph's text.
    fn text_box_position(&self, id: &NodeId) -> Option<DocumentPosition> {
        fn find(items: &[Inline], id: &NodeId, offset: &mut usize) -> bool {
            for item in items {
                if matches!(item, Inline::TextBox(b) if &b.id == id) { return true; }
                if let Inline::Hyperlink(link) = item { if find(&link.content, id, offset) { return true; } }
                else { *offset += flat_content_len(std::slice::from_ref(item)); }
            }
            false
        }
        for section in &self.document.sections {
            let mut paragraphs = Vec::new();
            collect_paragraph_refs(&section.blocks, &mut paragraphs);
            for hf in section.header_footers() { collect_paragraph_refs(&hf.stream.blocks, &mut paragraphs); }
            for p in paragraphs {
                let mut offset = 0;
                if find(&p.content, id, &mut offset) { return Some(DocumentPosition::new(p.id.clone(), offset)); }
            }
        }
        None
    }
}
