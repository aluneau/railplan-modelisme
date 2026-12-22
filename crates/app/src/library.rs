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
    if let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent()
    {
        candidates.push(d.join("params"));
        candidates.push(d.join("../Resources/params")); // macOS .app bundle
        candidates.push(d.join("../share/railplan/params")); // Linux install
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params"));
    candidates.into_iter().find(|d| d.is_dir())
}

/// The user's own parts catalogue ("Mes pièces"), in the railplan data directory.
/// Tests never touch the real one.
pub fn user_parts_path() -> Option<PathBuf> {
    if cfg!(test) { None } else { catalog::custom::user_catalog_path() }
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
        if let Some(p) = user_parts_path() {
            lib.add_path(&p);
        }
        lib.entries.sort_by_key(|a| a.title.to_lowercase());
        lib
    }

    /// Read a file again after it changed on disk (the user's own parts).
    /// Returns its new index, or `None` when it holds no part any more (it is then
    /// removed from the list, and indices after it shift down by one).
    pub fn refresh_path(&mut self, path: &Path) -> Option<usize> {
        let Some(i) = self.entries.iter().position(|e| e.path == path) else { return self.add_path(path) };
        match catalog::peek(path) {
            Some((title, scales, count)) => {
                let e = &mut self.entries[i];
                (e.title, e.scales, e.count, e.loaded) = (title, scales, count, None);
                Some(i)
            }
            None => {
                self.entries.remove(i);
                None
            }
        }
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
            return frenchify(&format!("{fr}{rest}"));
        }
    }
    frenchify(desc)
}

/// French number style: decimal comma, and a space before mm / cm.
pub fn frenchify(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 4);
    for i in 0..c.len() {
        let digit_before = i > 0 && c[i - 1].is_ascii_digit();
        let digit_after = c.get(i + 1).is_some_and(|d| d.is_ascii_digit());
        if c[i] == '.' && digit_before && digit_after {
            out.push(',');
            continue;
        }
        if digit_before && matches!((c[i], c.get(i + 1)), ('m', Some('m')) | ('c', Some('m'))) {
            out.push(' ');
        }
        out.push(c[i]);
    }
    out
}

/// A number with `decimals` places and a decimal comma.
pub fn fr(v: f64, decimals: usize) -> String {
    format!("{v:.decimals$}").replace('.', ",")
}

/// A length in mm shown in cm: "180", or "85,6" when not a whole number.
pub fn cm(mm: f64) -> String {
    let v = (mm.round() / 10.0 * 10.0).round() / 10.0;
    if (v - v.round()).abs() < 1e-9 { format!("{v:.0}") } else { fr(v, 1) }
}

/// One line of the wood cutting list: "2×  Longeron 70 × 22 mm — 180 cm".
pub fn cut_text(c: &model::table::CutLine) -> String {
    if c.panel_depth > 0.0 {
        format!("{}×  {} — {} × {} cm", c.count, c.label, cm(c.length), cm(c.panel_depth))
    } else {
        format!("{}×  {} — {} cm", c.count, c.label, cm(c.length))
    }
}

#[cfg(test)]
mod fr_tests {
    use super::*;

    #[test]
    fn french_numbers() {
        assert_eq!(describe_fr("Straight 188.3mm"), "Droite 188,3 mm");
        assert_eq!(describe_fr("Curved R1=360mm 30°"), "Courbe R1=360 mm 30°");
        assert_eq!(frenchify("v1.2 at 64.3cm"), "v1,2 at 64,3 cm");
        assert_eq!(fr(4.6449, 2), "4,64");
    }
}
