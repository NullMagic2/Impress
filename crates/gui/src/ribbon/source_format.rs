//! Inspect the compiled source instead of showing stale graphical formatting.
use super::*;
use std::ops::Range;
use typst_engine::SourceCaret;

pub(super) fn empty() -> FormattingSummary {
    FormattingSummary { character:Default::default(),ligatures:None,kerning_mode:None,
        alignment:None,direction:None,style:None,line_spacing:None,space_before_pt:None,space_after_pt:None,tabs:None }
}
fn common(runs: &[&typst_engine::SourceText]) -> FormattingSummary {
    let mut summary=empty();let Some(first)=runs.first() else { return summary; };
    summary.character=first.character.clone();
    macro_rules! shared { ($($field:ident),*) => { $(if !runs.iter().all(|r|r.character.$field==summary.character.$field){summary.character.$field=None;})* }; }
    shared!(font_family,font_size_pt,color,bold,italic,underline,highlight,language);
    summary
}
fn nearest<'a>(runs: impl Iterator<Item=&'a typst_engine::SourceText>+Clone, selection: Range<usize>) -> Vec<&'a typst_engine::SourceText> {
    let matches:Vec<_>=runs.clone().filter(|r|r.range.as_ref().is_some_and(|r|
        if selection.is_empty(){r.start<=selection.start&&selection.start<r.end}
        else {r.start<selection.end&&r.end>selection.start})).collect();
    if !matches.is_empty(){return matches;}
    runs.filter(|r|r.range.is_some()).min_by_key(|r| {
        let range=r.range.as_ref().unwrap();
        if selection.start<range.start{range.start-selection.start}else{selection.start.saturating_sub(range.end)}
    }).into_iter().collect()
}

fn caret_at_byte(pages: &[Vec<SourceCaret>], byte: usize, visible: Option<usize>) -> Option<(usize,SourceCaret)> {
    pages.iter().enumerate().flat_map(|(page, carets)| carets.iter().map(move |&c| (page, c)))
        .min_by_key(|(page, caret)| (caret.byte.abs_diff(byte), Some(*page) != visible, !caret.leading))
}

fn pick_caret(carets: &[SourceCaret], point: render::Point) -> Option<SourceCaret> {
    let distance = |caret: &SourceCaret| {
        let a = caret.top; let b = caret.bottom;
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let t = (((point.x - a.x) * dx + (point.y - a.y) * dy) / (dx * dx + dy * dy).max(0.01)).clamp(0.0, 1.0);
        ((point.x - a.x - t * dx).powi(2) + (point.y - a.y - t * dy).powi(2)).sqrt()
    };
    // White space on the paper belongs to the closest text line too. Use
    // vertical distance first, so a short line wins over a longer adjacent
    // line when clicking beyond its end.
    let line_distance = |caret: &SourceCaret| {
        (caret.top.y.min(caret.bottom.y) - point.y).max(0.0)
            + (point.y - caret.top.y.max(caret.bottom.y)).max(0.0)
    };
    carets.iter().copied().min_by(|a,b|
        line_distance(a).total_cmp(&line_distance(b))
            .then_with(|| distance(a).total_cmp(&distance(b))))
}

impl Ribbon {
    pub(super) fn follow_source_link(&self, page: usize, point: render::Point) -> bool {
        let target = self.source_workspace.borrow().links.get(page).and_then(|links| {
            links.iter().rev().find(|link| {
                let r = link.bounds;
                point.x >= r.x && point.x < r.max_x() && point.y >= r.y && point.y < r.max_y()
            }).map(|link| link.target.clone())
        });
        match target {
            Some(typst_engine::SourceLinkTarget::Url(url)) => {
                if let Err(error) = crate::hyperlinks::entered_web_address(&url)
                    .and_then(|target| crate::hyperlinks::follow(&self.state, &target)) {
                    self.state.borrow_mut().action_status = Some(error);
                }
            }
            Some(typst_engine::SourceLinkTarget::Position { page, point }) => {
                self.source_reader.reveal_source_page(page);
                self.source_pick(page, point);
            }
            None => return false,
        }
        true
    }

    pub(super) fn poll_source_format(&self) {
        if self.graphical_editing() { return; }
        self.source_reader.set_caret_visible(self.source_reader.input().has_focus());
        let control = self.source_control();
        let (start,end)=control.get_selection();
        let key=self.source_key();
        let mut w=self.source_workspace.borrow_mut();
        if w.inspected_selection==Some((start,end)) && w.inspected_revision==Some(key) { return; }
        let moved = w.inspected_selection.is_some_and(|old| old != (start, end));
        if moved { w.picked = None; }
        w.inspected_selection=Some((start,end));w.inspected_revision=Some(key);
        let remap = (w.compiled_revision != Some(key))
            .then(|| source_workspace::changed_ranges(&w.text, &w.rendered_source));
        let to_rendered = |position| {
            let byte = source_find::native_byte(&w.text, position);
            let Some((old,new)) = remap.as_ref() else { return byte; };
            if byte < old.start { byte }
            else if byte >= old.end { new.end + byte - old.end }
            else { new.start }
        };
        let selection = to_rendered(start)..to_rendered(end);
        let caret = w.picked.or_else(|| caret_at_byte(&w.carets, selection.end, self.source_reader.current_source_page()));
        let reveal = moved && w.compiled_revision == Some(key) && control.has_focus();
        let runs = nearest(w.formatted.iter().flatten(), selection.clone());
        let format = common(&runs);
        let markers = runs.first().and_then(|active| {
            let page = w.picked.map(|(page,_)| page).or_else(|| w.formatted.iter()
                .position(|page| page.iter().any(|r| std::ptr::eq(r,*active))))?;
            let edges = w.formatted[page].iter()
                .filter(|r| std::ptr::eq(*r,*active) || active.paragraph.is_some() && r.paragraph == active.paragraph)
                .filter_map(|r| r.ink_edges)
                .reduce(|(left,right),(x,end)| (left.min(x),right.max(end)))?;
            Some((page, edges.0, edges.1))
        });
        if w.format.as_ref()!=Some(&format) {w.format=Some(format);self.last_key.borrow_mut().take();}
        drop(w);
        if self.ui.typst_preview_panel.is_shown() {
            let selected = if selection.is_empty() { Vec::new() }
                else { selection_rects(&self.source_workspace.borrow().carets, selection.clone()) };
            self.source_reader.set_source_selection(selected);
            self.source_reader.set_ruler_edges(markers.filter(|_| self.ui.show_ruler_check.is_checked()));
            if let Some((page, caret)) = caret {
                if reveal { self.source_reader.reveal_source_page(page); }
                self.source_reader.set_source_caret(Some((page, caret.top, caret.bottom)));
            } else { self.source_reader.set_source_caret(None); }
        }
    }
    pub(super) fn source_format(&self) -> Option<FormattingSummary> {
        (!self.graphical_editing()).then(||self.source_workspace.borrow().format.clone().unwrap_or_else(empty))
    }
    /// Drag across the page: select the source from where the drag began to
    /// the caret stop under the pointer.
    pub(super) fn source_drag(&self, anchor: (usize, render::Point), current: (usize, render::Point)) {
        let position = |(page, point): (usize, render::Point)| {
            let w = self.source_workspace.borrow();
            let caret = w.carets.get(page).and_then(|carets| pick_caret(carets, point))?;
            let byte = source_workspace::map_source_byte(&w.rendered_source, &w.text, caret.byte);
            Some((caret, source_find::native_position(&w.text, byte)))
        };
        let (Some((_, from)), Some((caret, to))) = (position(anchor), position(current)) else { return; };
        self.source_workspace.borrow_mut().preview_active = true;
        let source = self.source_reader.input();
        if !source.has_focus() { source.set_focus(); }
        if source.get_selection() != (from.min(to), from.max(to)) {
            source.set_selection(from, to);
        }
        let mut w = self.source_workspace.borrow_mut();
        w.picked = Some((current.0, caret));
        w.inspected_revision = None;
        drop(w);
        self.poll_source_format();
    }

    pub(super) fn source_pick(&self,page:usize,point:render::Point) {
        let (caret, position, needs_newline) = {
            let w = self.source_workspace.borrow();
            let Some(caret) = w.carets.get(page).and_then(|carets| pick_caret(carets, point)) else { return; };
            let byte = source_workspace::map_source_byte(&w.rendered_source, &w.text, caret.byte);
            let needs_newline = byte == w.text.len() && !w.text.is_empty()
                && !w.text.ends_with('\n') && w.formatted.iter().all(Vec::is_empty);
            (caret, source_find::native_position(&w.text, byte), needs_newline)
        };
        self.source_workspace.borrow_mut().preview_active = true;
        let source = self.source_reader.input();
        // Focus inspection can reveal the caret's page immediately. Place
        // the clicked caret first, before that handler sees the old position.
        source.set_insertion_point(position);
        source.set_focus();
        // End a preamble rule or a trailing comment before typing on an
        // otherwise empty sheet. Preserve the existing source verbatim.
        if needs_newline { source.write_text("\n"); }
        let position = source.get_insertion_point();
        source.show_position(position);
        let mut w = self.source_workspace.borrow_mut();
        w.picked = Some((page,caret));
        w.source_click_pending = true;
        w.inspected_selection = Some((position, position));
        w.inspected_revision = None;
        drop(w);
        self.poll_source_format();
    }
}
/// Selected text as one rectangle per visual line, spanning the caret stops
/// inside `range` (rendered source bytes).
fn selection_rects(pages: &[Vec<SourceCaret>], range: std::ops::Range<usize>) -> Vec<(usize, render::Rect)> {
    let mut rects = Vec::new();
    for (page, carets) in pages.iter().enumerate() {
        let mut inside: Vec<&SourceCaret> = carets.iter().filter(|c| range.contains(&c.byte) || c.byte == range.end).collect();
        inside.sort_by(|a, b| a.top.y.total_cmp(&b.top.y).then(a.top.x.total_cmp(&b.top.x)));
        let mut line: Option<(f32, f32, f32, f32)> = None;
        let mut flush = |line: &mut Option<(f32, f32, f32, f32)>| {
            if let Some((x0, x1, top, bottom)) = line.take() {
                if x1 - x0 > 0.1 { rects.push((page, render::Rect::new(x0, top, x1 - x0, bottom - top))); }
            }
        };
        for caret in inside {
            match line.as_mut() {
                // Stops on one visual line share their top edge.
                Some((x0, x1, top, bottom)) if (caret.top.y - *top).abs() < 0.5 => {
                    *x0 = x0.min(caret.top.x); *x1 = x1.max(caret.top.x); *bottom = bottom.max(caret.bottom.y);
                }
                _ => { flush(&mut line); line = Some((caret.top.x, caret.top.x, caret.top.y, caret.bottom.y)); }
            }
        }
        flush(&mut line);
    }
    rects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_paints_one_rectangle_per_line_between_its_caret_stops() {
        let at = |byte, x, y| SourceCaret { byte, leading: false,
            top: render::Point::new(x, y), bottom: render::Point::new(x, y + 10.0) };
        // Two lines: bytes 0..4 at y 0, bytes 5..9 at y 20.
        let page = vec![at(0,10.0,0.0), at(2,20.0,0.0), at(4,30.0,0.0), at(5,10.0,20.0), at(7,20.0,20.0), at(9,30.0,20.0)];
        let rects = selection_rects(&[page.clone()], 2..7);
        assert_eq!(rects, vec![(0, render::Rect::new(20.0, 0.0, 10.0, 10.0)), (0, render::Rect::new(10.0, 20.0, 10.0, 10.0))]);
        assert!(selection_rects(&[page], 4..4).is_empty());
    }
    #[test]
    fn compiled_properties_and_mixed_selection_replace_old_ribbon_values() {
        let a=typst_engine::SourceText {range:Some(0..2),bounds:render::Rect::default(),paragraph:Some(0),ink_edges:None,character:CharacterProperties {
            font_size_pt:Some(20.0),font_family:Some("Arial".into()),color:Some("#ff0000".into()),bold:Some(true),..Default::default() }};
        let mut b=a.clone();b.range=Some(3..5);b.character.font_size_pt=Some(12.0);
        let runs=[a,b];
        assert_eq!(common(&nearest(runs.iter(),1..1)).character.font_size_pt,Some(20.0));
        let mixed=common(&nearest(runs.iter(),0..5));
        assert_eq!(mixed.character.font_size_pt,None);assert_eq!(mixed.character.color.as_deref(),Some("#ff0000"));
        assert_eq!(mixed.style,None);assert_eq!(mixed.alignment,None);
    }

    #[test]
    fn preview_click_picks_insertion_boundary_and_wrapped_line_has_affinity() {
        let at = |byte, x, y, leading| SourceCaret { byte, leading,
            top: render::Point::new(x,y), bottom: render::Point::new(x,y+11.0) };
        let end = at(8,100.0,30.0,false);
        let start = at(8,30.0,45.0,true);
        let pages = vec![vec![end, start, at(10,38.0,45.0,false)]];
        assert_eq!(caret_at_byte(&pages,8,Some(0)),Some((0,start)));
        assert_eq!(pick_caret(&pages[0],render::Point::new(98.0,35.0)),Some(end));
        assert_eq!(pick_caret(&pages[0],render::Point::new(39.0,51.0)),Some(pages[0][2]));
        assert_eq!(pick_caret(&pages[0],render::Point::new(300.0,51.0)),Some(pages[0][2]));
        assert_eq!(pick_caret(&pages[0],render::Point::new(10.0,200.0)),Some(start));
    }
}
