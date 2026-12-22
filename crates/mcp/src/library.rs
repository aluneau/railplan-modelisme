//! The track catalogues on offer, found the same way as the GUI finds them.
//! Headers are scanned on first use; geometry is parsed when a catalogue is needed.

use catalog::{Catalog, PartDef, PartKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Title fragment of the catalogue used when none is chosen.
pub const DEFAULT_CATALOG: &str = "Trix C-Track";

pub struct Entry {
    pub title: String,
    pub path: PathBuf,
    pub scales: Vec<String>,
    pub count: usize,
    loaded: Option<Result<Arc<Vec<Arc<PartDef>>>, String>>,
}

impl Entry {
    pub fn file_name(&self) -> String {
        self.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Library {
    pub entries: Vec<Entry>,
}

/// Where the bundled parameter files live: `RAILPLAN_PARAMS`, then next to the
/// executable (plain, macOS bundle, Linux install), then the source tree.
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
        // the user's own parts ("Mes pièces", made in the app); tests leave it out
        if !cfg!(test)
            && let Some(p) = catalog::custom::user_catalog_path()
        {
            lib.add_path(&p);
        }
        lib.entries.sort_by_key(|a| a.title.to_lowercase());
        lib
    }

    fn add_path(&mut self, path: &Path) {
        if let Some((title, scales, count)) = catalog::peek(path) {
            self.entries.push(Entry { title, path: path.to_owned(), scales, count, loaded: None });
        }
    }

    /// Find a catalogue by (part of) its title or file name, case ignored.
    /// An exact match wins over a partial one.
    pub fn find(&self, name: &str) -> Option<usize> {
        let n = name.trim().to_lowercase();
        let exact = |e: &Entry| e.title.to_lowercase() == n || e.file_name().to_lowercase() == n;
        let stem = |e: &Entry| e.path.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == n);
        self.entries.iter().position(exact).or_else(|| self.entries.iter().position(stem)).or_else(|| {
            self.entries
                .iter()
                .position(|e| e.title.to_lowercase().contains(&n) || e.file_name().to_lowercase().contains(&n))
        })
    }

    /// Titles that share a word with `name`, to suggest when nothing matched.
    pub fn similar(&self, name: &str) -> Vec<String> {
        let words: Vec<String> = name.to_lowercase().split_whitespace().map(str::to_owned).collect();
        self.entries
            .iter()
            .filter(|e| {
                let t = e.title.to_lowercase();
                words.iter().any(|w| w.len() > 1 && t.contains(w.as_str()))
            })
            .take(8)
            .map(|e| e.title.clone())
            .collect()
    }

    pub fn parts(&mut self, idx: usize) -> Result<Arc<Vec<Arc<PartDef>>>, String> {
        let e = self.entries.get_mut(idx).ok_or("unknown catalogue")?;
        e.loaded
            .get_or_insert_with(|| {
                Catalog::load(&e.path)
                    .map(|c| Arc::new(c.parts.into_iter().map(Arc::new).collect()))
                    .map_err(|err| err.to_string())
            })
            .clone()
    }
}

/// Lower-case name of a part kind, as used by the tools.
pub fn kind_name(k: PartKind) -> &'static str {
    match k {
        PartKind::Straight => "straight",
        PartKind::Curve => "curve",
        PartKind::Turnout => "turnout",
        PartKind::Crossing => "crossing",
        PartKind::Bumper => "bumper",
        PartKind::Other => "other",
    }
}

/// French label for the English part descriptions of the C-track files
/// (same mapping as the GUI's parts list).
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

/// Angle turned by a part from its end 0 to its most diverging other end (degrees).
pub fn turn_angle_deg(def: &PartDef) -> f64 {
    let Some(first) = def.ends.first() else { return 0.0 };
    def.ends
        .iter()
        .skip(1)
        .map(|e| geom::angle_diff(e.heading, first.heading + std::f64::consts::PI).to_degrees())
        .fold(0.0, f64::max)
}
