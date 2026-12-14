//! Reuse the source tree, font catalog, and unchanged page artwork during
//! live preview. Typst still resolves global dependencies such as counters.
use super::*;
use std::{borrow::Cow, collections::HashMap, path::{Path, PathBuf}, sync::{Arc, RwLock}};
use typst::{diag::{FileError, FileResult}, foundations::Bytes, syntax::{FileId, Source}, utils::hash128};
use typst_as_lib::{TypstTemplateCollection, file_resolver::{FileResolver, FileSystemResolver}};

/// Picture bytes shared with the document, readable by Typst.
struct Shared(Arc<Vec<u8>>);
impl AsRef<[u8]> for Shared { fn as_ref(&self) -> &[u8] { &self.0 } }

/// The document's pictures by virtual path (without a leading slash).
type Files = HashMap<String, (Arc<Vec<u8>>, Bytes)>;

struct MainFile { id: FileId, source: Arc<RwLock<Source>>, files: Arc<RwLock<Files>> }
impl FileResolver for MainFile {
    fn resolve_binary(&self, id: FileId) -> FileResult<Cow<'_, Bytes>> {
        let missing = || FileError::NotFound(PathBuf::from(id.vpath().get_with_slash()));
        if *id.root() != typst::syntax::VirtualRoot::Project { return Err(missing()); }
        let files = self.files.read().map_err(|_| FileError::AccessDenied)?;
        files.get(id.vpath().get_without_slash()).map(|(_, bytes)| Cow::Owned(bytes.clone())).ok_or_else(missing)
    }
    fn resolve_source(&self, id: FileId) -> FileResult<Cow<'_, Source>> {
        if id == self.id {
            Ok(Cow::Owned(self.source.read().map_err(|_| FileError::AccessDenied)?.clone()))
        } else { Err(FileError::NotFound(PathBuf::new())) }
    }
}

pub struct SourcePreviewSession {
    root: Option<PathBuf>,
    main: Arc<RwLock<Source>>,
    id: FileId,
    files: Arc<RwLock<Files>>,
    engine: TypstEngine<TypstTemplateCollection>,
    artwork: Vec<(u128, Arc<str>)>,
}

impl SourcePreviewSession {
    pub(super) fn new(system_fonts: bool, root: Option<&Path>) -> Self {
        let source = Source::detached("");
        let id = source.id();
        let main = Arc::new(RwLock::new(source));
        let files = Arc::new(RwLock::new(Files::new()));
        let mut builder = TypstEngine::builder()
            .search_fonts_with(TypstKitFontOptions::default().include_system_fonts(system_fonts).include_embedded_fonts(true))
            .add_file_resolver(MainFile { id, source: Arc::clone(&main), files: Arc::clone(&files) });
        // A retained engine must still see changes to included files and images.
        if let Some(root) = root { builder = builder.add_file_resolver(FileSystemResolver::new(root.to_owned())); }
        builder.comemo_evict_max_age(Some(4));
        Self { root: root.map(Path::to_owned), main, id, files, engine: builder.build(), artwork: Vec::new() }
    }

    pub fn root(&self) -> Option<&Path> { self.root.as_deref() }

    /// Makes these files (the document's pictures, by path without a leading
    /// slash) readable from the source. Unchanged data is not hashed again.
    pub fn set_files(&mut self, files: Vec<(String, Arc<Vec<u8>>)>) {
        let Ok(mut current) = self.files.write() else { return; };
        let mut next = Files::with_capacity(files.len());
        for (path, data) in files {
            let bytes = current.remove(&path).filter(|(old, _)| Arc::ptr_eq(old, &data))
                .map(|(_, bytes)| bytes).unwrap_or_else(|| Bytes::new(Shared(Arc::clone(&data))));
            next.insert(path, (data, bytes));
        }
        *current = next;
    }

    pub fn compile(&mut self, source: &str) -> Result<Vec<SourcePreviewPage>, TypesetError> {
        self.main.write().map_err(|_| TypesetError::Compilation("Could not update Typst source.".into()))?.replace(source);
        let previous = &self.artwork;
        let mut output = self.engine.with_world(self.id, |world| {
            let document: PagedDocument = typst::compile(world).output.map_err(|diagnostics| {
                TypesetError::Compilation(diagnostics.iter().map(|diagnostic| {
                    let mut message = diagnostic.message.to_string();
                    for hint in &diagnostic.hints { message.push_str("\n  "); message.push_str(&hint.v); }
                    message
                }).collect::<Vec<_>>().join("\n"))
            })?;
            let paragraphs = source_inspection::paragraph_index(world);
            Ok::<_, TypesetError>(document.pages().iter().enumerate().map(|(i,page)| {
                // Page metadata (bleed, fill and frame) affects the SVG. Text
                // source ranges are always inspected against the new tree.
                let key = hash128(page);
                let svg = previous.get(i).filter(|(old,_)| *old == key)
                    .map(|(_,svg)| Arc::clone(svg)).unwrap_or_else(|| Arc::from(crate::page_svg(page)));
                let (text, carets) = source_inspection::inspect(&page.frame, world, &paragraphs);
                (key, SourcePreviewPage {
                    size: Size::new(page.frame.size().x.to_pt() as f32, page.frame.size().y.to_pt() as f32),
                    svg, text, carets,
                    links: source_links::inspect(&page.frame, document.introspector()),
                })
            }).collect::<Vec<_>>())
        }).map_err(|e| TypesetError::Compilation(e.to_string()))??;
        // Empty documents have no glyphs to hit-test. Measure an insertion
        // position using the current page and text rules, without putting the
        // measuring character into the document or its artwork.
        if output.iter().all(|(_, page)| page.carets.is_empty()) {
            let probe = format!("{source}\nM");
            self.main.write().map_err(|_| TypesetError::Compilation("Could not update Typst source.".into()))?.replace(&probe);
            let measured = self.engine.with_world(self.id, |world| {
                let document: PagedDocument = typst::compile(world).output.ok()?;
                let paragraphs = source_inspection::paragraph_index(world);
                document.pages().iter().enumerate().find_map(|(index, page)| {
                    let (_, carets) = source_inspection::inspect(&page.frame, world, &paragraphs);
                    carets.into_iter().find(|caret| caret.byte == source.len() + 1)
                        .map(|mut caret| { caret.byte = source.len(); (index, caret) })
                })
            }).ok().flatten();
            self.main.write().map_err(|_| TypesetError::Compilation("Could not update Typst source.".into()))?.replace(source);
            if let Some((index, caret)) = measured {
                if let Some((_, page)) = output.get_mut(index) { page.carets.push(caret); }
            }
        }
        self.artwork = output.iter().map(|(key, page)| (*key, Arc::clone(&page.svg))).collect();
        Ok(output.into_iter().map(|(_,page)| page).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_sheet_has_a_measured_caret_without_visible_probe_text() {
        let mut session = TypstTypesetter::new().with_system_fonts(false).source_preview_session(None);
        let source = "#set page(width: 200pt, height: 200pt, margin: 28pt)\n#set text(size: 20pt)\n// Empty document";
        let pages = session.compile(source).unwrap();
        assert_eq!(pages.len(), 1);
        assert!(pages[0].text.is_empty());
        let caret = pages[0].carets.first().expect("blank paper must accept a click");
        assert_eq!(caret.byte, source.len());
        assert!((caret.top.x - 28.0).abs() < 0.1);
        assert!(caret.bottom.y > caret.top.y);
        let edited = session.compile(&format!("{source}\nTyped text")).unwrap();
        assert!(!edited[0].text.is_empty());
    }
    #[test]
    fn a_local_source_change_reuses_the_unaffected_page_and_updates_byte_carets() {
        let mut session = TypstTypesetter::new().with_system_fonts(false).source_preview_session(None);
        let source = "#set page(width: 200pt, height: 200pt)\nFirst line\n#pagebreak()\nΔεύτερη σελίδα";
        let old = session.compile(source).unwrap();
        let updated = source.replace("First line", "First edited line");
        let new = session.compile(&updated).unwrap();
        assert_eq!(old.len(), 2);
        assert_ne!(old[0].svg, new[0].svg);
        assert!(Arc::ptr_eq(&old[1].svg, &new[1].svg));
        let start = updated.find('Δ').unwrap();
        assert!(new[1].carets.iter().any(|c| c.byte == start));
        assert!(new[1].carets.iter().any(|c| c.byte == updated.len()));
        assert!(new[1].carets.iter().all(|c| updated.is_char_boundary(c.byte)));
    }
}
