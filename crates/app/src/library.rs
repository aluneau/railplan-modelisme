//! The track catalogues on offer: every bundled `.xtp`, plus files the user opens.
//! Headers are scanned at start-up; geometry is parsed on first use.

use catalog::{Catalog, PartDef};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Entry {
    pub title: String,
    pub path: PathBuf,
    pub scales: Vec<String>,
    pub count: usize,
    loaded: Option<Result<Arc<Loaded>, String>>,
}

pub struct Loaded {
    pub name: String,
    pub parts: Vec<Arc<PartDef>>,
    pub skipped: usize,
}

#[derive(Default)]
pub struct Library {
    pub entries: Vec<Entry>,
}

/// Where the bundled parameter files live.
pub fn params_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os("RAILPLAN_PARAMS") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            candidates.push(d.join("params"));
            candidates.push(d.join("../Resources/params")); // macOS .app bundle
            candidates.push(d.join("../share/railplan/params")); // Linux install
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params"));
    candidates.into_iter().find(|d| d.is_dir())
}

impl Library {
    pub fn scan() -> Library {
        let mut lib = Library::default();
        if let Some(dir) = params_dir() {
            let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xtp")))
                .collect();
            paths.sort();
            for p in paths {
                lib.add_path(&p);
            }
        }
        lib.entries.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        lib
    }

    /// Add a file (if it contains track); returns its index.
    pub fn add_path(&mut self, path: &Path) -> Option<usize> {
        if let Some(i) = self.entries.iter().position(|e| e.path == path) {
            return Some(i);
        }
        let (title, scales, count) = catalog::peek(path)?;
        self.entries.push(Entry { title, path: path.to_owned(), scales, count, loaded: None });
        Some(self.entries.len() - 1)
    }

    pub fn find(&self, title_part: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.title.contains(title_part))
    }

    pub fn get(&mut self, idx: usize) -> Result<Arc<Loaded>, String> {
        let e = self.entries.get_mut(idx).ok_or("catalogue inconnu")?;
        e.loaded
            .get_or_insert_with(|| {
                Catalog::load(&e.path)
                    .map(|c| {
                        Arc::new(Loaded {
                            name: c.name.clone(),
                            skipped: c.skipped.len(),
                            parts: c.parts.into_iter().map(Arc::new).collect(),
                        })
                    })
                    .map_err(|err| err.to_string())
            })
            .clone()
    }
}

/// French label for the English part descriptions of the C-track files.
pub fn describe_fr(desc: &str) -> String {
    const WORDS: &[(&str, &str)] = &[
        ("Curved Left Turnout", "Aiguillage courbe gauche"),
        ("Curved Right Turnout", "Aiguillage courbe droit"),
        ("Left Turnout", "Aiguillage gauche"),
        ("Right Turnout", "Aiguillage droit"),
        ("3-way Turnout", "Aiguillage triple"),
        ("Double Slipswitch", "Traversée-jonction double"),
        ("Double Crossing", "Croisement"),
        ("Wide Angle Crossing", "Croisement faible angle"),
        ("Bumper w/ Lantern", "Heurtoir éclairé"),
        ("Bumper", "Heurtoir"),
        ("Uncoupler", "Voie de dételage"),
        ("Curved", "Courbe"),
        ("Straight", "Droite"),
    ];
    for (en, fr) in WORDS {
        if let Some(rest) = desc.strip_prefix(en) {
            return format!("{fr}{rest}");
        }
    }
    desc.to_owned()
}
