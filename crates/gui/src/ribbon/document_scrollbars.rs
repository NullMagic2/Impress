//! Reserve scrollbar space only when document content needs it.
use super::*;

/// Solve both axes together, starting with all space available. Otherwise
/// two visible bars can keep each other visible after zooming back to fit.
fn needed(content: render::Size, available: render::Size, gutter: render::Size) -> (bool, bool) {
    let (mut horizontal, mut vertical) = (false, false);
    for _ in 0..3 {
        let width = available.width - if vertical { gutter.width } else { 0.0 };
        let height = available.height - if horizontal { gutter.height } else { 0.0 };
        let next = (content.width > width + 0.5, content.height > height + 0.5);
        if next == (horizontal, vertical) { break; }
        (horizontal, vertical) = next;
    }
    (horizontal, vertical)
}

impl Ribbon {
    pub(super) fn sync_document_scrollbars(&self) {
        if !self.ui.canvas_container.is_shown() { return; }
        let horizontal = self.ui.horizontal_scroll;
        let vertical = self.ui.vertical_scroll;
        let (content, mut available, scale) = {
            let state = self.state.borrow();
            (state.viewport.canvas_size_px(&state.vector_document), state.viewport.viewport_px, state.pixel_scale)
        };
        let gutter = render::Size::new(vertical.get_best_size().width.max(1) as f32 * scale,
            horizontal.get_best_size().height.max(1) as f32 * scale);
        if vertical.is_shown() { available.width += gutter.width; }
        if horizontal.is_shown() { available.height += gutter.height; }
        let (show_horizontal, show_vertical) = needed(content, available, gutter);
        if horizontal.is_shown() != show_horizontal || vertical.is_shown() != show_vertical {
            horizontal.show(show_horizontal);
            vertical.show(show_vertical);
            self.last_scroll.set(None);
            // Layout emits the normal canvas resize event, which clamps the
            // scroll offset and reuses the current page tiles at the same zoom.
            self.ui.canvas_container.layout();
        }
    }
}
