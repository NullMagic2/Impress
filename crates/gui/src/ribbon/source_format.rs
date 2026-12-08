//! Inspect the compiled source instead of showing stale graphical formatting.
use super::*;
use std::ops::Range;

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
impl Ribbon {
    pub(super) fn poll_source_format(&self) {
        if self.graphical_editing() { return; }
        let (start,end)=self.ui.typst_editor.get_selection();
        let key=self.source_key();
        let mut w=self.source_workspace.borrow_mut();
        if w.inspected_selection==Some((start,end)) && w.inspected_revision==Some(key) { return; }
        w.inspected_selection=Some((start,end));w.inspected_revision=Some(key);
        let runs = if w.compiled_revision != Some(key) {
            Vec::new()
        } else if let Some((page,index)) = w.picked {
            w.formatted.get(page).and_then(|p|p.get(index)).into_iter().collect()
        } else {
            let start = source_find::native_byte(&w.text,start);
            let end = source_find::native_byte(&w.text,end);
            nearest(w.formatted.iter().flatten(), start..end)
        };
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
        self.source_reader.set_ruler_edges(markers.filter(|_| self.ui.show_ruler_check.is_checked()));
        if w.format.as_ref()!=Some(&format) {w.format=Some(format);self.last_key.borrow_mut().take();}
    }
    pub(super) fn source_format(&self) -> Option<FormattingSummary> {
        (!self.graphical_editing()).then(||self.source_workspace.borrow().format.clone().unwrap_or_else(empty))
    }
    pub(super) fn source_pick(&self,page:usize,point:render::Point) {
        let key=self.source_key();
        let mut w=self.source_workspace.borrow_mut();
        if w.compiled_revision!=Some(key) { return; }
        let Some(runs)=w.formatted.get(page) else {return;};
        let Some((index,run))=runs.iter().enumerate().find(|(_,r)|point.x>=r.bounds.x&&point.x<=r.bounds.max_x()&&point.y>=r.bounds.y&&point.y<=r.bounds.max_y()) else { return; };
        let range=run.range.clone();
        w.picked=Some((page,index));w.inspected_revision=None;
        if let Some(range)=range {
            self.ui.typst_editor.set_selection(source_find::native_position(&w.text,range.start),source_find::native_position(&w.text,range.end));
        }
        drop(w);self.poll_source_format();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
}
