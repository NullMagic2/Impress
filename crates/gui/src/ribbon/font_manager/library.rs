//! Private copies live in the user's application data, never in system font folders.
use super::font_preview::{family_name, label};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use typography::FontCatalog;

pub(super) struct LocalFile {
    pub family: String,
    bytes: Arc<[u8]>,
    path: PathBuf,
    postscript: String,
}

fn root() -> io::Result<PathBuf> {
    crate::data_dir::user_data_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join("fonts"))
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}

fn inspect(path: &Path) -> io::Result<LocalFile> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let meta = fs::metadata(path)?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Err(invalid());
    }
    let bytes: Arc<[u8]> = fs::read(path)?.into();
    if !matches!(bytes.get(..4), Some(b"OTTO" | b"\0\x01\0\0" | b"true")) {
        return Err(invalid());
    }
    let face = ttf_parser::Face::parse(&bytes, 0).map_err(|_| invalid())?;
    if face.tables().cmap.is_none() || face.number_of_glyphs() < 2 {
        return Err(invalid());
    }
    let catalog = FontCatalog::from_font_data(bytes.to_vec());
    let record = catalog.database().faces().next().ok_or_else(invalid)?;
    let names = catalog.family_names();
    let family = match names.as_slice() {
        [canonical] => canonical,
        _ => &record.families.first().ok_or_else(invalid)?.0,
    };
    let family = label(family.trim()).to_owned();
    if family.is_empty()
        || family.contains(char::is_control)
        || family.eq_ignore_ascii_case("Times New Roman")
    {
        return Err(invalid());
    }
    let path = root()?.join(format!("{:x}.font", Sha256::digest(&bytes)));
    Ok(LocalFile {
        family,
        bytes,
        path,
        postscript: record.post_script_name.clone(),
    })
}

#[derive(Default)]
pub(super) struct Library {
    pub hidden: BTreeSet<String>,
    pub local: Vec<LocalFile>,
}

impl Library {
    pub fn load() -> Self {
        let mut library = Self::default();
        if let Ok(dir) = root() {
            library.hidden = fs::read(dir.join("hidden.json"))
                .ok()
                .and_then(|s| serde_json::from_slice(&s).ok())
                .unwrap_or_default();
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|ext| ext == "font")
                    && entry.file_type().is_ok_and(|t| t.is_file())
                {
                    if let Ok(font) = inspect(&path) {
                        if font.path == path {
                            library.local.push(font);
                        }
                    }
                }
            }
        }
        library
    }

    pub fn publish(&self) {
        FontCatalog::set_local_fonts(self.local.iter().map(|f| f.bytes.clone()).collect());
    }

    pub fn is_local(&self, name: &str) -> bool {
        self.local
            .iter()
            .any(|f| f.family.eq_ignore_ascii_case(name))
    }

    pub fn set_hidden(&mut self, name: &str, hide: bool) -> io::Result<()> {
        let key = family_name(name).to_lowercase();
        let mut next = self.hidden.clone();
        if hide {
            next.insert(key);
        } else {
            next.remove(&key);
        }
        if next == self.hidden {
            return Ok(());
        }
        let dir = root()?;
        fs::create_dir_all(&dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer_pretty(&mut tmp, &next)?;
        tmp.persist(dir.join("hidden.json"))?;
        self.hidden = next;
        Ok(())
    }

    pub fn add(&mut self, path: &Path) -> io::Result<String> {
        let file = inspect(path)?;
        let system = FontCatalog::installed();
        if system
            .database()
            .faces()
            .any(|f| f.post_script_name == file.postscript)
            || self.local.iter().any(|f| f.postscript == file.postscript)
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let dir = root()?;
        fs::create_dir_all(&dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        tmp.write_all(&file.bytes)?;
        tmp.persist_noclobber(&file.path).map_err(|e| e.error)?;
        let name = file.family.clone();
        self.local.push(file);
        Ok(name)
    }

    pub fn remove(&mut self, name: &str) -> io::Result<()> {
        // Only unlink copies previously identified by their content hash.
        for i in (0..self.local.len()).rev() {
            if self.local[i].family.eq_ignore_ascii_case(name) {
                fs::remove_file(&self.local[i].path)?;
                self.local.remove(i);
            }
        }
        self.set_hidden(name, false)
    }
}
