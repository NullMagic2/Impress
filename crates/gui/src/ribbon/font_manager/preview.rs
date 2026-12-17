use super::*;
use tiny_skia::{FillRule, Transform};
use typography::{ResolvedFont, ShapeOptions};

thread_local! {
    /// Specimens already drawn. The list repaints every row on each scroll
    /// step and a card on each click; shaping and rasterizing every one again
    /// each time made the manager crawl. Keyed by all that shapes the pixels.
    static SPECIMENS: std::cell::RefCell<std::collections::HashMap<String, Option<wxdragon::Bitmap>>> = Default::default();
}

/// Draw through the same OpenType shaping and outlines as the paper, including
/// private fonts that have no native OS handle.
#[allow(clippy::too_many_arguments)]
fn specimen(
    panel: Panel,
    dc: &impl DeviceContext,
    face: ResolvedFont,
    s: &str,
    rect: (i32, i32, i32, i32),
    options: ShapeOptions,
    background: [u8; 3],
    ink: [u8; 3],
) {
    let (x, y, w, h) = rect;
    let scale = crate::display_scale::window_scale(&panel);
    let key = format!("{face:?}|{s}|{w}x{h}@{scale}|{options:?}|{background:?}|{ink:?}");
    let bitmap = SPECIMENS.with_borrow(|cache| cache.get(&key).cloned()).unwrap_or_else(|| {
        let bitmap = render_specimen(panel, face, s, (w, h), &options, background, ink);
        SPECIMENS.with_borrow_mut(|cache| {
            if cache.len() >= 256 { cache.clear(); }
            cache.insert(key, bitmap.clone());
        });
        bitmap
    });
    if let Some(bitmap) = bitmap { crate::crisp::draw(dc, &bitmap, scale, x, y); }
}

fn render_specimen(panel: Panel, face: ResolvedFont, s: &str, (w, h): (i32, i32),
    options: &ShapeOptions, background: [u8; 3], ink: [u8; 3]) -> Option<wxdragon::Bitmap> {
    let fonts = FontCatalog::system();
    let Some(Ok(run)) = fonts.shape(face, s, options) else {
        return None;
    };
    let (mut pixels, canvas) = crate::crisp::Canvas::new(&panel, w, h)?;
    let [r, g, b] = background;
    pixels.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    let [r, g, b] = ink;
    let paint = bar_paint::paint((r, g, b));
    let scale = options.size_pt / run.units_per_em as f32;
    let mut left = 1.;
    let baseline = h as f32 * 0.5 + options.size_pt * 0.32;
    fonts.with_face(face, |f| {
        for glyph in run.glyphs {
            if left > w as f32 {
                break;
            }
            if let Ok(outline) = render::glyph_outline_from_face(f, glyph.glyph_id) {
                if let Some(path) = render::picture_shapes::skia_path(&outline.path) {
                    let transform = Transform::from_scale(scale, -scale)
                        .post_translate(left + glyph.x_offset_pt, baseline - glyph.y_offset_pt)
                        .post_scale(canvas.scale(), canvas.scale());
                    pixels.fill_path(&path, &paint, FillRule::Winding, transform, None);
                }
            }
            left += glyph.x_advance_pt;
        }
    });
    crate::crisp::bitmap(&pixels)
}

impl Manager {
    pub(super) fn paint_sample(&self, card: Option<usize>) {
        let selected = self.style.get_selection().unwrap_or_default() as usize;
        let panel = card.map_or(self.preview, |i| self.cards[i]);
        let dc = AutoBufferedPaintDC::new(&panel);
        let p = theme::palette();
        let size = panel.get_client_size();
        let (w, h) = (size.width, size.height);
        let d = |v| panel.from_dip_int(v).max(1);
        let active = card == Some(selected);
        dc.set_background(theme::wx(controls::wash()));
        dc.clear();
        dc.set_brush(theme::wx(p.surface), BrushStyle::Solid);
        dc.set_pen(
            theme::wx(if active {
                mix(controls::accent(), p.surface, 0.15)
            } else {
                p.edge
            }),
            d(if active { 2 } else { 1 }),
            PenStyle::Solid,
        );
        dc.draw_rounded_rectangle(1, 1, w - 2, h - 2, d(8) as f64);
        let Some(&(i, face)) = self.faces.borrow().get(card.unwrap_or(selected)) else {
            return;
        };
        let mut opts = ShapeOptions::default();
        opts.typography.kerning = self.kerning.get_value();
        opts.typography.ligatures = if self.ligatures.get_value() {
            LigatureMode::Standard
        } else {
            LigatureMode::None
        };
        let sample = self.sample.get_value();
        let sample = sample.trim().chars().take(150).collect::<String>();
        let content = if sample.is_empty() {
            text(SAMPLE)
        } else {
            sample
        };
        if card.is_some() {
            let inset = d(16);
            if let Some(f) = controls::font(10, active) {
                dc.set_font(&f);
            }
            dc.set_text_foreground(theme::wx(if active {
                controls::link()
            } else {
                controls::muted()
            }));
            let top = ((h - d(57)) / 2).max(d(3));
            dc.draw_text(&text(STYLES[i]), inset, top);
            let body = (h - top - d(20)).min(d(40));
            opts.size_pt = d(24).min(body - d(2)).max(d(10)) as f32;
            let custom = content != text(SAMPLE);
            let line = if custom {
                content
            } else {
                text("Office hours in Lisbon")
            };
            specimen(
                panel,
                &dc,
                face,
                &line,
                (inset, top + d(20), w - 2 * inset, body),
                opts,
                p.surface,
                p.ink,
            );
        } else {
            let inset = d(26);
            let paper = h - d(44);
            dc.set_pen(theme::wx(controls::tint()), d(1), PenStyle::Solid);
            dc.set_brush(theme::wx(controls::tint()), BrushStyle::Solid);
            dc.draw_rounded_rectangle(d(2), paper, w - d(4), h - paper - d(2), d(7) as f64);
            dc.draw_rectangle(d(2), paper, w - d(4), d(13));
            dc.set_pen(theme::wx(p.edge), d(1), PenStyle::Solid);
            dc.draw_line(d(1), paper, w - d(1), paper);
            let alphabet = paper > d(110);
            let body = if alphabet {
                paper - d(49)
            } else {
                paper - d(6)
            };
            opts.size_pt =
                d(self.size.get_selection().unwrap_or(44) as i32 + 10).min(body - d(4)) as f32;
            specimen(
                panel,
                &dc,
                face,
                &content,
                (
                    inset,
                    if alphabet { d(10) } else { d(3) },
                    w - inset * 2,
                    body,
                ),
                opts.clone(),
                p.surface,
                p.ink,
            );
            if alphabet {
                opts.size_pt = d(19) as f32;
                specimen(
                    panel,
                    &dc,
                    face,
                    "Aa Bb Cc Dd Ee Ff Gg Hh Ii Jj Kk Ll Mm   0123456789 & ?",
                    (inset, body + d(1), w - inset * 2, d(32)),
                    opts,
                    p.surface,
                    mix(p.ink, p.surface, 0.18),
                );
            }
        }
    }

    pub(super) fn page(&self) -> usize {
        (self.list.get_client_size().height / self.list.from_dip_int(ROW).max(1)).max(1) as usize
    }
    pub(super) fn scroll(&self, top: usize) {
        let count = self.rows.borrow().len();
        let page = self.page();
        let top = top.min(count.saturating_sub(page));
        self.first.set(top);
        self.bar.set_scrollbar(
            top as i32,
            page.min(count).max(1) as i32,
            count.max(1) as i32,
            page as i32,
            true,
        );
        self.bar.show(count > page);
        self.list.refresh(false, None);
    }
    pub(super) fn bind_list(self: &Rc<Self>) {
        let m = self.clone();
        self.list.on_paint(move |_| m.paint_list());
        let m = self.clone();
        self.list.on_mouse_left_down(move |e| {
            if let Some((x, y)) = bar_paint::position(&e) {
                let i = m.first.get() + y as usize / m.list.from_dip_int(ROW).max(1) as usize;
                if i < m.rows.borrow().len() && i < m.first.get() + m.page() {
                    m.select(i);
                    m.list.set_focus();
                    if x as i32 >= m.list.get_client_size().width - m.list.from_dip_int(33) {
                        m.visibility();
                    }
                }
            }
        });
        let m = self.clone();
        self.list.on_mouse_wheel(move |e| {
            if let Some(mouse) = crate::mouse_data(&e) {
                let amount = 3 * mouse.get_wheel_rotation() / mouse.get_wheel_delta().max(1);
                m.scroll(m.first.get().saturating_add_signed(-amount as isize));
            }
        });
        let m = self.clone();
        self.list.on_key_down(move |e| {
            let WindowEventData::Keyboard(k) = &e else {
                return;
            };
            let i = m.selected.get();
            let last = m.rows.borrow().len().saturating_sub(1);
            let next = match k.get_key_code() {
                Some(WXK_UP) => i.saturating_sub(1),
                Some(WXK_DOWN) => i + 1,
                Some(WXK_PAGEUP) => i.saturating_sub(m.page()),
                Some(WXK_PAGEDOWN) => i + m.page(),
                Some(WXK_HOME) => 0,
                Some(WXK_END) => last,
                Some(WXK_RETURN) => {
                    m.visibility();
                    return;
                }
                _ => {
                    e.skip(true);
                    return;
                }
            };
            m.select(next.min(last));
        });
        let m = self.clone();
        self.bar.on_thumb_track(move |e| {
            if let Some(v) = e.get_position() {
                m.scroll(v.max(0) as usize)
            }
        });
        let m = self.clone();
        self.bar.on_thumb_release(move |e| {
            if let Some(v) = e.get_position() {
                m.scroll(v.max(0) as usize)
            }
        });
        for (up, page) in [(true, false), (false, false), (true, true), (false, true)] {
            let m = self.clone();
            let step = move |_| {
                let amount = if page { m.page() } else { 1 };
                m.scroll(if up {
                    m.first.get().saturating_sub(amount)
                } else {
                    m.first.get() + amount
                });
            };
            match (up, page) {
                (true, false) => self.bar.on_scroll_lineup(step),
                (false, false) => self.bar.on_scroll_linedown(step),
                (true, true) => self.bar.on_scroll_pageup(step),
                (false, true) => self.bar.on_scroll_pagedown(step),
            };
        }
    }
    fn paint_list(&self) {
        let panel = self.list;
        let dc = AutoBufferedPaintDC::new(&panel);
        let p = theme::palette();
        let d = |v| panel.from_dip_int(v).max(1);
        let w = panel.get_client_size().width;
        dc.set_background(theme::wx(p.surface));
        dc.clear();
        let db = FontCatalog::system();
        for (row, name) in self
            .rows
            .borrow()
            .iter()
            .skip(self.first.get())
            .take(self.page())
            .enumerate()
        {
            let selected = self.selected.get() == self.first.get() + row;
            let y = row as i32 * d(ROW);
            let bg = if selected {
                mix(p.surface, controls::accent(), 0.085)
            } else {
                p.surface
            };
            if selected {
                dc.set_brush(theme::wx(bg), BrushStyle::Solid);
                dc.set_pen(
                    theme::wx(mix(p.surface, controls::accent(), 0.48)),
                    d(1),
                    PenStyle::Solid,
                );
                dc.draw_rounded_rectangle(1, y + 1, w - 2, d(ROW) - 2, d(6) as f64);
            }
            let family = family_name(name);
            let (hidden, local) = FONTS.with_borrow(|lib| {
                (
                    lib.hidden.contains(&family.to_lowercase()),
                    lib.is_local(name),
                )
            });
            if let Some(face) = db.resolve(family, false, false) {
                specimen(
                    panel,
                    &dc,
                    face,
                    "Aa",
                    (d(12), y + d(6), d(41), d(46)),
                    ShapeOptions {
                        size_pt: d(25) as f32,
                        ..Default::default()
                    },
                    bg,
                    if selected { controls::link() } else { p.ink },
                );
            }
            let ink = if selected {
                controls::link()
            } else if hidden {
                controls::muted()
            } else {
                p.ink
            };
            dc.set_clipping_region(d(62), y, w - d(96), d(ROW));
            if let Some(f) = controls::font(10, true) {
                dc.set_font(&f);
            }
            dc.set_text_foreground(theme::wx(ink));
            dc.draw_text(name, d(62), y + d(9));
            if let Some(f) = controls::font(9, false) {
                dc.set_font(&f);
            }
            dc.set_text_foreground(theme::wx(controls::muted()));
            let origin = text(if local { "Local" } else { "System" });
            let description = if hidden {
                text("Hidden")
            } else {
                let mut cache = self.style_counts.borrow_mut();
                let count = cache
                    .entry(name.clone())
                    .or_insert_with(|| family_faces(&db, name).len());
                style_count(*count)
            };
            dc.draw_text(&format!("{origin} · {description}"), d(62), y + d(31));
            dc.destroy_clipping_region();
            controls::draw_glyph(
                panel,
                &dc,
                if hidden {
                    controls::HIDE
                } else {
                    controls::EYE
                },
                mix(ink, bg, 0.2),
                w - d(26),
                y + d(21),
                d(16),
            );
        }
    }
}
