//! Follow semantic hyperlinks without turning a normal editing click into navigation.
use crate::*;
use std::borrow::Cow;

/// Use the glyph interval under the pointer, rather than its nearest caret:
/// the trailing half of a link's last character still belongs to that link.
#[derive(Debug, PartialEq)]
pub struct LinkHit {
    pub target: String,
    pub hyphenation: bool,
    pub location: Option<LinkLocation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkLocation {
    pub paragraph: NodeId,
    pub link: NodeId,
}

impl LinkLocation {
    pub fn resolve<'a>(&self, document: &'a Document) -> Option<&'a model::Hyperlink> {
        fn find<'a>(items: &'a [model::Inline], id: &NodeId) -> Option<&'a model::Hyperlink> {
            items.iter().find_map(|item| match item {
                model::Inline::Hyperlink(link) if &link.id == id => Some(link),
                model::Inline::Hyperlink(link) => find(&link.content, id),
                _ => None,
            })
        }
        let p = model::document_paragraphs(document).into_iter().find(|p| p.id == self.paragraph)?;
        find(&p.content, &self.link)
    }
}
impl LinkHit {
    pub fn follows(&self, ctrl: bool, alt: bool) -> bool {
        (ctrl && !alt) || (alt && !ctrl && self.hyphenation)
    }
}

pub fn target_at(document: &Document, scene: &render::VectorDocument, viewport: &ViewportState,
    point: Point) -> Option<LinkHit> {
    let scale=viewport.points_to_pixels();
    let (page,rect)=viewport.page_rects_px(scene).into_iter().enumerate()
        .find(|(_,r)|contains(*r,point))?;
    let local=Point::new((point.x-rect.x)/scale,(point.y-rect.y)/scale);
    for region in scene.pages[page].hit_regions.iter().rev().filter(|r|contains(r.rect,local)) {
        let coordinate = region.inline_coordinate(local);
        let offset=region.caret_stops.windows(2).find_map(|pair| {
            let (a,b)=(&pair[0],&pair[1]);
            (coordinate>=a.x_pt.min(b.x_pt) && coordinate<a.x_pt.max(b.x_pt))
                .then_some(a.byte_offset.min(b.byte_offset))
        }).or_else(||region.caret_stops.is_empty().then_some(region.byte_range.start));
        // A discretionary hyphen has a painted width and an empty source range.
        let Some(offset) = offset.filter(|v| region.byte_range.contains(v)).or_else(|| {
            (region.byte_range.is_empty() && region.caret_stops.len() == 1)
                .then(|| region.byte_range.start.checked_sub(1)).flatten()
        }) else { continue; };
        let paragraph=model::document_paragraphs(document).into_iter().find(|p|p.id.0==region.node_id)?;
        let explicit = inline_target(&paragraph.content,offset);
        let target = explicit.map(|link| link.target.clone()).or_else(|| {
            let text = model::inline_text(&paragraph.content);
            model::url_ranges(&text).into_iter().find(|range| range.contains(&offset))
                .filter(|range| {
                    let mut start = 0;
                    !paragraph.content.iter().any(|item| {
                        let end = start + model::inline_flat_len(item);
                        let suppress = start < range.end && range.start < end
                            && matches!(item, model::Inline::Text(run) if run.properties.suppress_implicit_link);
                        start = end;
                        suppress
                    })
                })
                .and_then(|range| model::literal_link_target(&text[range]))
        });
        if let Some(target) = target {
            let style = document.styles.resolve_paragraph_with_direct(paragraph.style.as_ref(), &paragraph.properties);
            return Some(LinkHit { target, hyphenation: style.hyphenation.unwrap_or(false), location: explicit.map(|link|
                LinkLocation { paragraph: paragraph.id.clone(), link: link.id.clone() }) });
        }
    }
    None
}

fn contains(rect:render::Rect,p:Point)->bool {
    p.x>=rect.x && p.x<rect.max_x() && p.y>=rect.y && p.y<rect.max_y()
}

fn inline_target(items:&[model::Inline],offset:usize)->Option<&model::Hyperlink> {
    let mut start=0;
    for item in items {
        let end=start+model::inline_flat_len(item);
        if (start..end).contains(&offset) {
            return if let model::Inline::Hyperlink(link)=item {
                inline_target(&link.content,offset-start).or(Some(link))
            }else{None};
        }
        start=end;
    }
    None
}

pub fn under(state:&CanvasState,point:Point)->Option<LinkHit> {
    if equation_ui::previewing(state) || state.display_generation!=Some(state.layout_generation) {return None;}
    target_at(&state.editor.document,&state.vector_document,&state.viewport,point)
}

/// Restrict browser navigation to URL schemes; document bookmarks stay internal.
pub(crate) fn browser_url(target: &str) -> Result<Cow<'_, str>, String> {
    const INVALID: &str = "This hyperlink does not contain a supported web or email URL.";
    let url = target.trim();
    let scheme = url.split_once(':').map(|(scheme, _)| scheme.to_ascii_lowercase());
    if url.chars().any(char::is_control)
        || !matches!(scheme.as_deref(), Some("http" | "https" | "mailto" | "ftp" | "ftps"))
    {
        return Err(INVALID.into());
    }
    if url.contains(' ') {
        // Encode the destination, never the visible label. Leave any existing
        // percent escapes alone rather than escaping them a second time.
        let encoded = url.replace(' ', "%20");
        return url::Url::parse(&encoded).map(|_| Cow::Owned(encoded)).map_err(|_| INVALID.into());
    }
    Ok(Cow::Borrowed(url))
}

/// Allow a web address pasted or typed without its HTTPS scheme.
pub(crate) fn entered_web_address(address: &str) -> Result<Cow<'_, str>, String> {
    let address = address.trim();
    browser_url(address).or_else(|error| {
        model::bare_web_link_target(&address.replace(' ', "%20"))
            .map(Cow::Owned).ok_or(error)
    })
}

pub fn follow(state:&Rc<RefCell<CanvasState>>,target:&str)->Result<(),String> {
    if let Some(name)=target.strip_prefix('#') {
        let mut s=state.borrow_mut();
        let range=s.editor.document.review.bookmarks.values().find(|b|b.name==name)
            .and_then(|b|b.range.clone()).ok_or("The hyperlink's bookmark is no longer available.")?;
        s.editor.go_to_range(&range)?;
        s.selected_object=None;s.preferred_caret_x_pt=None;s.caret_visual_line=None;s.caret_page_hint=None;
        refresh_overlay(&mut s);reveal_review_caret(&mut s);wake_caret(&mut s);
        return Ok(());
    }
    // Launch outside a CanvasState borrow: native launchers can dispatch events.
    if wxdragon::utils::launch_default_browser(browser_url(target)?.as_ref(),wxdragon::utils::BrowserLaunchFlags::Default) {
        Ok(())
    }else{Err("Could not open the hyperlink in your default browser.".into())}
}

#[cfg(test)] #[path="../tests/unit/hyperlinks.rs"] mod tests;
