//! Retained page pixels for the Typst preview. A compile can reflow any
//! portion of the document, but only the changed pixels of the visible page
//! are invalidated. Navigation and the caret are independent of that raster.
use super::*;
use wxdragon::{dc::{BrushStyle, PaintDC, PenStyle, Point as DcPoint, PolygonFillMode}, geometry::{Point, Rect}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Geometry {
    page: usize,
    size: render::Size,
    scale: f32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Geometry {
    fn logical_rect(self, x: i32, y: i32, w: i32, h: i32) -> Rect {
        let left = (x as f32 / self.scale).floor() as i32;
        let top = (y as f32 / self.scale).floor() as i32;
        let right = ((x + w) as f32 / self.scale).ceil() as i32;
        let bottom = ((y + h) as f32 / self.scale).ceil() as i32;
        Rect::new(left, top, right - left, bottom - top)
    }

    fn point(self, p: render::Point) -> Point {
        Point::new(((self.x as f32 + p.x / self.size.width * self.w as f32) / self.scale).round() as i32,
            ((self.y as f32 + p.y / self.size.height * self.h as f32) / self.scale).round() as i32)
    }
}

pub(super) struct Raster { geometry: Geometry, pixels: Pixmap }

/// A page-point rectangle in the page raster's whole physical pixels.
fn selection_pixels(g: Geometry, rect: render::Rect) -> (i32, i32, i32, i32) {
    let (sx, sy) = (g.w as f32 / g.size.width, g.h as f32 / g.size.height);
    let (x0, y0) = ((rect.x * sx).floor() as i32, (rect.y * sy).floor() as i32);
    let (x1, y1) = (((rect.x + rect.width) * sx).ceil() as i32, ((rect.y + rect.height) * sy).ceil() as i32);
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

fn rasterize(svg: &str, g: Geometry) -> Option<Raster> {
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixels = Pixmap::new(g.w as u32, g.h as u32)?;
    pixels.fill(tiny_skia::Color::WHITE);
    let transform = Transform::from_scale(g.w as f32 / tree.size().width(), g.h as f32 / tree.size().height());
    resvg::render(&tree, transform, &mut pixels.as_mut());
    Some(Raster { geometry: g, pixels })
}

/// A bounding rectangle of actual pixel changes, including old ink that
/// needs erasing. Source-only edits can change SVG without changing pixels.
fn damage(old: &Pixmap, new: &Pixmap) -> Option<tiny_skia::IntRect> {
    let (width, height) = (new.width() as usize, new.height() as usize);
    if old.width() != new.width() || old.height() != new.height() {
        return tiny_skia::IntRect::from_xywh(0, 0, new.width(), new.height());
    }
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (y, (a,b)) in old.pixels().chunks_exact(width).zip(new.pixels().chunks_exact(width)).enumerate() {
        if let Some(first) = a.iter().zip(b).position(|(a,b)| a != b) {
            left = left.min(first);
            right = right.max(a.iter().zip(b).rposition(|(a,b)| a != b).unwrap() + 1);
            top = top.min(y);
            bottom = y + 1;
        }
    }
    (left < right && top < bottom).then(|| tiny_skia::IntRect::from_xywh(left as i32, top as i32,
        (right - left) as u32, (bottom - top) as u32)).flatten()
}

impl PagePreview {
    pub(super) fn svg_geometry(&self) -> Option<Geometry> {
        if self.svg_pages.borrow().is_none() { return None; }
        let page = *self.pages.borrow().get(self.index.get())?;
        let size = self.document.borrow().pages.get(page)?.size;
        let panel = self.panel.get_client_size();
        let scale = crate::display_scale::window_scale(&self.panel);
        let physical = |value: i32| (value as f32 * scale).round() as i32;
        let (pw, ph) = (physical(panel.width), physical(panel.height));
        let (pad, nav) = (physical(d(&self.panel, 16)), physical(d(&self.panel, 30)));
        let (aw, ah) = (pw - 2 * pad, ph - 2 * pad - nav);
        if aw < 1 || ah < 1 { return None; }
        let fit = (aw as f32 / size.width).min(ah as f32 / size.height);
        let (w, h) = ((size.width * fit).round().max(1.0) as i32, (size.height * fit).round().max(1.0) as i32);
        Some(Geometry { page, size, scale, w, h, x: (pw - w) / 2, y: pad + (ah - h) / 2 })
    }

    pub(super) fn svg_point(&self, x: i32, y: i32) -> Option<(usize, render::Point)> {
        let g = self.svg_geometry()?;
        let p = render::Point::new((x as f32 * g.scale - g.x as f32) / g.w as f32 * g.size.width,
            (y as f32 * g.scale - g.y as f32) / g.h as f32 * g.size.height);
        (p.x >= 0.0 && p.y >= 0.0 && p.x < g.size.width && p.y < g.size.height).then_some((g.page, p))
    }

    /// The nearest point on the shown page, for a drag that leaves it.
    pub(super) fn clamped_page_point(&self, x: i32, y: i32) -> Option<(usize, render::Point)> {
        let g = self.svg_geometry()?;
        let p = render::Point::new((x as f32 * g.scale - g.x as f32) / g.w as f32 * g.size.width,
            (y as f32 * g.scale - g.y as f32) / g.h as f32 * g.size.height);
        Some((g.page, render::Point::new(p.x.clamp(0.0, g.size.width - 0.01), p.y.clamp(0.0, g.size.height - 0.01))))
    }

    /// Shows selected text as tinted rectangles (page points), repainting
    /// only the areas that change.
    pub(in crate::ribbon) fn set_source_selection(&self, rects: Vec<(usize, render::Rect)>) {
        let old = self.selection.replace(rects);
        let Some(g) = self.svg_geometry() else { return; };
        let new = self.selection.borrow();
        if *new == old { return; }
        for (page, rect) in old.iter().chain(new.iter()) {
            if *page != g.page { continue; }
            let (x, y, w, h) = selection_pixels(g, *rect);
            self.panel.refresh(false, Some(&g.logical_rect(g.x + x, g.y + y, w, h)));
        }
    }

    fn build_svg_raster(&self, geometry: Geometry) -> Option<Raster> {
        rasterize(self.svg_pages.borrow().as_ref()?.get(geometry.page)?, geometry)
    }

    pub(super) fn patch_svg_raster(&self, g: Geometry) {
        let next = self.build_svg_raster(g);
        let mut cache = self.svg_raster.borrow_mut();
        let rect = match (cache.as_ref(), next.as_ref()) {
            (Some(old), Some(new)) if old.geometry == g => damage(&old.pixels, &new.pixels)
                .map(|r| g.logical_rect(g.x + r.x(), g.y + r.y(), r.width() as i32, r.height() as i32)),
            _ => Some(g.logical_rect(g.x, g.y, g.w, g.h)),
        };
        *cache = next;
        drop(cache);
        if let Some(rect) = rect { self.panel.refresh(false, Some(&rect)); }
    }

    pub(super) fn invalidate_navigation(&self) {
        let s = self.panel.get_client_size();
        let h = d(&self.panel, 30);
        self.panel.refresh(false, Some(&Rect::new(0, s.height - h, s.width, h)));
    }

    pub(super) fn invalidate_ruler(&self, edges: Option<(usize, f32, f32)>) {
        let Some((page, a, b)) = edges else { return; };
        let Some(g) = self.svg_geometry().filter(|g| g.page == page) else { return; };
        let pad = d(&self.panel, 8);
        for edge in [a, b] {
            let p = g.point(render::Point::new(edge, 0.0));
            self.panel.refresh(false, Some(&Rect::new(p.x - pad, p.y - 2 * pad, 2 * pad + 1, 2 * pad + 1)));
        }
    }

    pub(in crate::ribbon) fn set_source_caret(&self, caret: Option<(usize, render::Point, render::Point)>) {
        let old = self.source_caret.replace(caret);
        if old == caret { return; }
        // A moved caret shows at once instead of finishing a blink first.
        self.wake_caret();
        self.refresh_caret(old);
        self.refresh_caret(caret);
    }

    /// Repaints only the caret's own small rectangle.
    pub(super) fn refresh_caret(&self, caret: Option<(usize, render::Point, render::Point)>) {
        let Some(g) = self.svg_geometry() else { return; };
        let Some((_, a, b)) = caret.filter(|caret| caret.0 == g.page) else { return; };
        let pad = d(&self.panel, 3);
        let (a, b) = (g.point(a), g.point(b));
        self.panel.refresh(false, Some(&Rect::new(a.x.min(b.x) - pad, a.y.min(b.y) - pad,
            (a.x - b.x).abs() + 2 * pad + 1, (a.y - b.y).abs() + 2 * pad + 1)));
    }

    pub(in crate::ribbon) fn current_source_page(&self) -> Option<usize> {
        self.pages.borrow().get(self.index.get()).copied()
    }

    pub(in crate::ribbon) fn reveal_source_page(&self, page: usize) {
        if page < self.pages.borrow().len() && self.index.replace(page) != page { self.panel.refresh(false, None); }
    }

    pub(super) fn paint_svg(&self) {
        // PaintDC is already clipped to the native dirty region. Never build
        // a panel-size intermediate bitmap just to blink or move a caret.
        let dc = PaintDC::new(&self.panel);
        let s = self.panel.get_client_size();
        let clip = dc.get_clipping_box();
        dc.set_background(crate::ribbon::theme::wx(crate::ribbon::theme::palette().chrome));
        dc.clear();
        let geometry = self.svg_geometry();
        if let Some(g) = geometry {
            let paper = g.logical_rect(g.x, g.y, g.w, g.h);
            let shadow = |grow: i32, shade: (u8, u8, u8)| {
                let grow = d(&self.panel, grow);
                dc.set_pen(colour(shade), 1, PenStyle::Transparent);
                dc.set_brush(colour(shade), BrushStyle::Solid);
                dc.draw_rectangle(paper.x-grow, paper.y-grow+d(&self.panel,2), paper.width+2*grow, paper.height+2*grow);
            };
            shadow(4, (224, 229, 236)); shadow(2, (203, 211, 222)); shadow(1, (174, 185, 200));
            dc.set_pen(Colour::rgb(255,255,255), 1, PenStyle::Transparent);
            dc.set_brush(Colour::rgb(255,255,255), BrushStyle::Solid);
            dc.draw_rectangle(paper.x, paper.y, paper.width, paper.height);
            let phys_start = |at: i32| (at as f32 * g.scale).floor() as i32;
            let phys_end = |at: i32| (at as f32 * g.scale).ceil() as i32;
            let x0 = (phys_start(clip.x) - g.x).max(0);
            let y0 = (phys_start(clip.y) - g.y).max(0);
            let x1 = (phys_end(clip.x + clip.width) - g.x).min(g.w);
            let y1 = (phys_end(clip.y + clip.height) - g.y).min(g.h);
            if x1 > x0 && y1 > y0 {
                let mut cache = self.svg_raster.borrow_mut();
                if cache.as_ref().is_none_or(|r| r.geometry != g) { *cache = self.build_svg_raster(g); }
                let rect = tiny_skia::IntRect::from_xywh(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32).unwrap();
                if let Some(mut patch) = cache.as_ref().and_then(|r| r.pixels.clone_rect(rect)) {
                    let mut tint = tiny_skia::Paint::default();
                    tint.set_color_rgba8(51, 115, 230, 72);
                    for (_, selected) in self.selection.borrow().iter().filter(|(page, _)| *page == g.page) {
                        let (x, y, w, h) = selection_pixels(g, *selected);
                        if let Some(area) = tiny_skia::Rect::from_xywh((x - x0) as f32, (y - y0) as f32, w as f32, h as f32) {
                            patch.fill_rect(area, &tint, Transform::identity(), None);
                        }
                    }
                    if let Some(bitmap) = Bitmap::from_rgba(patch.data(), patch.width(), patch.height()) {
                        let reduction = 1.0 / f64::from(g.scale);
                        dc.set_user_scale(reduction, reduction);
                        dc.draw_bitmap(&bitmap, g.x + x0, g.y + y0, false);
                        dc.set_user_scale(1.0, 1.0);
                    }
                }
            }
            if let Some((_, a, b)) = self.ruler_edges.get().filter(|v| v.0 == g.page) {
                dc.set_brush(Colour::rgb(255,255,255), BrushStyle::Solid);
                dc.set_pen(Colour::rgb(25,30,38), d(&self.panel,1).max(1), PenStyle::Solid);
                for offset in [a,b] {
                    let p = g.point(render::Point::new(offset, 0.0));
                    let y = p.y - d(&self.panel,2);
                    let w = d(&self.panel,5);
                    dc.draw_polygon(&[DcPoint::new(p.x,y), DcPoint::new(p.x-w,y-d(&self.panel,8)),
                        DcPoint::new(p.x+w,y-d(&self.panel,8))], 0, 0, PolygonFillMode::Winding);
                }
            }
            if let Some((_, a, b)) = self.source_caret.get().filter(|v| self.caret_visible.get() && self.caret_on.get() && v.0 == g.page) {
                let (a,b) = (g.point(a),g.point(b));
                // Leave letter overhangs and link underlines intact. A white
                // outline here used to erase the end of a small glyph.
                dc.set_pen(Colour::rgb(32,85,184),d(&self.panel,1).max(1),PenStyle::Solid);
                dc.draw_line(a.x,a.y,b.x,b.y);
            }
        }
        let nav = d(&self.panel, 30);
        if clip.y + clip.height >= s.height - nav {
            self.paint_navigation(&dc, geometry.map(|g| g.page), self.pages.borrow().len(), s.width, s.height, nav);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raster_damage_includes_erased_ink_but_not_unchanged_paragraphs() {
        let mut old = Pixmap::new(100, 100).unwrap();
        let black = tiny_skia::ColorU8::from_rgba(0,0,0,255).premultiply();
        old.pixels_mut()[80 * 100 + 20] = black;
        old.pixels_mut()[15 * 100 + 18] = black;
        let mut new = old.clone();
        new.pixels_mut()[15 * 100 + 18] = tiny_skia::PremultipliedColorU8::TRANSPARENT;
        new.pixels_mut()[17 * 100 + 25] = black;
        assert_eq!(damage(&old, &new), tiny_skia::IntRect::from_xywh(18,15,8,3));
        assert_eq!(damage(&new, &new), None);
    }
}
