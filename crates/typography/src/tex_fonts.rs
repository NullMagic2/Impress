//! Share OpenType fonts between the document canvas and Typst without
//! installing anything, running a TeX executable or loading TeX macros.
use fontdb::{Database, FaceInfo, Source};
use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

/// Unmodified OpenType files shared by the visual editor and Typst.
/// See each vendor directory for the upstream notices and license.
pub const BUNDLED_FONTS: &[&[u8]] = include!("bundled_fonts.rs");

/// Both engines see the same search roots for the lifetime of the application.
pub fn tex_font_dirs() -> &'static [PathBuf] {
    static DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    DIRS.get_or_init(discover)
}

fn discover() -> Vec<PathBuf> {
    let mut trees = Vec::new();
    for name in ["TEXMFHOME", "TEXMFLOCAL", "TEXMFDIST"] {
        if let Some(value) = env::var_os(name) {
            trees.extend(env::split_paths(&value).filter(|path| path.is_absolute()));
        }
    }
    if let Some(home) = env::home_dir() {
        trees.push(home.join("texmf"));
    }
    #[cfg(windows)]
    {
        for name in ["ProgramFiles", "LOCALAPPDATA"] {
            if let Some(root) = env::var_os(name) {
                let root = PathBuf::from(root);
                trees.push(root.join("MiKTeX"));
                trees.push(root.join("Programs/MiKTeX"));
            }
        }
        if let Some(drive) = env::var_os("SystemDrive") {
            let mut root = PathBuf::from(drive);
            root.push(r"\texlive");
            tex_live(&root, &mut trees);
        }
    }
    #[cfg(unix)]
    {
        trees.push("/usr/share/texmf".into());
        trees.push("/usr/share/texlive/texmf-dist".into());
        tex_live(Path::new("/usr/local/texlive"), &mut trees);
    }
    let mut dirs = Vec::new();
    for tree in trees {
        for subdir in ["fonts/opentype", "fonts/truetype"] {
            let Ok(dir) = tree.join(subdir).canonicalize() else {
                continue;
            };
            if dir.is_dir() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

fn tex_live(root: &Path, trees: &mut Vec<PathBuf>) {
    trees.push(root.join("texmf-local"));
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    // Only the newest installed distribution, even when older years remain.
    if let Some(year) = entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| {
            path.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter(|path| path.join("texmf-dist/fonts").is_dir())
        .max()
    {
        trees.push(year.join("texmf-dist"));
    }
}

pub(super) fn add_fonts(db: &mut Database) {
    let mut known: HashSet<_> = db.faces().map(|f| f.post_script_name.clone()).collect();
    let mut extra = Database::new();
    // Use the four text faces already linked into Impress for Typst. Keep
    // equation fonts separate and avoid allocating a second copy of the data.
    for bytes in typst_assets::fonts() {
        let Ok(face) = ttf_parser::Face::parse(bytes, 0) else {
            continue;
        };
        if face.names().into_iter().any(|name| {
            name.name_id == ttf_parser::name_id::POST_SCRIPT_NAME
                && name
                    .to_string()
                    .is_some_and(|name| name.starts_with("NewCM10-"))
        }) {
            extra.load_font_source(Source::Binary(Arc::new(bytes)));
        }
    }
    for &bytes in BUNDLED_FONTS {
        extra.load_font_source(Source::Binary(Arc::new(bytes)));
    }
    for dir in tex_font_dirs() {
        extra.load_fonts_dir(dir);
    }
    // A TeX tree can also be registered through fontconfig. Never replace
    // an installed face with a duplicate from a supplementary directory.
    for face in extra.faces() {
        if known.insert(face.post_script_name.clone()) {
            db.push_face_info(face.clone());
        }
    }
}

/// Use the same display names as Typst. Latin Modern shares a family name
/// across optical masters, so selecting the first file can yield a 5pt
/// caption face for body text. Preserve each explicit size as a choice.
pub(super) fn display_name(face: &FaceInfo) -> Option<String> {
    let (stem, _) = face.post_script_name.split_once('-')?;
    if stem == "NewCM10" {
        return Some("New Computer Modern".into());
    }
    for family in ["Roman", "Sans", "Mono"] {
        if let Some(size) = stem.strip_prefix("LM")?.strip_prefix(family) {
            let size = size.parse::<u8>().ok()?;
            return Some(if size == 10 {
                format!("Latin Modern {family}")
            } else {
                format!("Latin Modern {family} {size}")
            });
        }
    }
    None
}
