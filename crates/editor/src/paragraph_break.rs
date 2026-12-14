//! An empty paragraph still owns the character format of its paragraph mark.
//! Keep that format semantic so caret movement, Undo and saving don't lose it.
use super::*;

impl EditorState {
    pub(super) fn split_paragraph_pair(&self, before: &Paragraph, at: usize, language: Option<&str>) -> Result<(Paragraph, Paragraph), String> {
        let (mut left, right) = split_content(&before.content, at)?;
        if let Some(linked) = link_at_terminator(&left, &paragraph_flat_text(before), at) {
            left = linked;
        }
        // A split inside existing text continues the same paragraph style.
        // The configured following style applies when starting a new one at
        // the end, e.g. Heading 1 -> Normal, or Body -> Body.
        let style = if at >= flat_content_len(&before.content) {
            self.following_style(before.style.as_ref())
        } else { before.style.clone() };
        let same_style = style == before.style;
        let mut head = before.clone();
        head.content = self.split_content_with_mark(left, true, language).into();
        let mut tail = Paragraph {
            id: NodeId::new(), style,
            properties: if same_style { before.properties.clone() } else { Default::default() },
            content: self.split_content_with_mark(right, same_style, language).into(),
        };
        if before.properties.drop_cap.is_some() {
            if at == 0 && !before.content.is_empty() {
                head.properties.drop_cap = None;
            } else {
                tail.properties.drop_cap = None;
            }
        }
        Ok((head, tail))
    }

    pub(super) fn split_content_with_mark(&self, content: Vec<Inline>, inherit: bool, language: Option<&str>) -> Vec<Inline> {
        if flat_content_len(&content) != 0 { return normalized_content(content); }
        let mut mark = TextRun::plain("");
        if inherit {
            mark.style = self.typing_style.clone();
            mark.properties = self.typing_properties.clone();
        }
        if !inherit {
            mark.properties.language = self.typing_properties.language.clone();
        }
        if let Some(language) = language { mark.properties.proofing_language = Some(language.to_owned()); }
        vec![Inline::Text(mark)]
    }
}

/// Link a completed address without rewriting its text or nesting hyperlinks.
pub(super) fn link_at_terminator(items: &[Inline], text: &str, at: usize) -> Option<Vec<Inline>> {
    let (range, target) = model::trailing_url(text, at)?;
    let (through_link, suffix) = split_content(items, range.end).ok()?;
    let (mut prefix, label) = split_content(&through_link, range.start).ok()?;
    if !label.iter().all(|item| matches!(item, Inline::Text(run) if !run.properties.suppress_implicit_link)) {
        return None;
    }
    prefix.push(Inline::Hyperlink(model::Hyperlink {
        id: NodeId::new(), target, content: label.into(),
    }));
    prefix.extend(suffix);
    Some(prefix)
}

#[cfg(test)] #[path = "../tests/unit/paragraph_break.rs"] mod tests;
