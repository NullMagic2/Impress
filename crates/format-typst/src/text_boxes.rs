//! Editable Typst for text frames, including the nested document content.
use crate::structured::{block_to_typst, Context};
use crate::text_export::{hex_color, indented, paragraph_with_defaults, Defaults};
use model::{AnchorReference, Block, ImageAnchor, ImageWrap, StyleSheet, TextBox};

pub(crate) const HELPER: &str = include_str!("text-box.typ");

pub(crate) fn floating_anchor(boxed: &TextBox) -> Option<&ImageAnchor> {
    boxed.anchor.as_ref().filter(|anchor| boxed.wrap != ImageWrap::Inline && anchor.validate().is_ok())
}

pub(crate) fn source(boxed: &TextBox, styles: &StyleSheet, context: Option<Context<'_>>, floating: bool) -> String {
    let position = match (context, floating.then(|| floating_anchor(boxed)).flatten()) {
        (Some(context), Some(anchor)) => {
            let (x, y) = (anchor.x_mm, anchor.y_mm);
            match anchor.reference {
                AnchorReference::Page => format!(
                    "reference: \"page\", position: ({x:.3}mm, {y:.3}mm), page-origin: ({:.3}mm, {:.3}mm)",
                    context.page.margin_left_mm, context.page.margin_top_mm,
                ),
                AnchorReference::Paragraph => format!("reference: \"paragraph\", position: ({x:.3}mm, {y:.3}mm)"),
            }
        }
        _ => "reference: \"inline\", position: (0mm, 0mm)".into(),
    };
    let paint = |value: Option<&str>| {
        hex_color(value).map_or_else(|| "none".into(), |color| format!("rgb(\"{}\")", color.to_ascii_lowercase()))
    };
    let dimension = |value: f32| if value.is_finite() { value.max(1.412) } else { 1.412 };
    let mut paragraphs = Vec::new();
    model::visit_paragraphs(&boxed.blocks, &mut paragraphs);
    let defaults = Defaults::for_paragraphs(&paragraphs, styles);
    // A text frame is its own story. Reset the surrounding paragraph's
    // formatting so its font/alignment/indents don't leak into the frame.
    let mut body = format!("#set align(left)\n{}", defaults.preamble());
    for block in &boxed.blocks {
        let rendered = if let Some(context) = context {
            block_to_typst(block, &defaults, context.nested())
        } else {
            match block {
                Block::Paragraph(paragraph) => paragraph_with_defaults(paragraph, styles, &defaults, None),
                Block::Equation(equation) => crate::equation_to_typst(equation),
                _ => continue,
            }
        };
        body.push_str("\n\n");
        body.push_str(&rendered);
    }
    format!(
        "#impress-text-box(\n\twidth: {:.3}mm, height: {:.3}mm,\n\t{position},\n\tfill: {}, outline: {},\n)[\n{}\n]",
        dimension(boxed.width_mm), dimension(boxed.height_mm), paint(boxed.fill.as_deref()),
        paint(boxed.line.as_deref()), indented(&body),
    )
}
