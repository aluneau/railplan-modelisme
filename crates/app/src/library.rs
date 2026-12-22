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
    data_dir("params")
}

/// The layouts to look at that come with the program.
pub fn examples_dir() -> Option<PathBuf> {
    data_dir("examples")
}

/// A folder that comes with the program: beside it, in the Mac application, or installed on Linux.
fn data_dir(name: &str) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if name == "params"
        && let Some(dir) = std::env::var_os("RAILPLAN_PARAMS")
    {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent()
    {
        // cargo has an "examples" folder of its own beside what it builds; ours says where it comes from
        if name == "params" || d.join(name).join("README.md").is_file() {
            candidates.push(d.join(name));
        }
        candidates.push(d.join("../Resources").join(name)); // macOS .app bundle
        candidates.push(d.join("../share/railplan").join(name)); // Linux install
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets").join(name));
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
        let e = self.entries.get_mut(idx).ok_or(lang::tr!("catalogue inconnu", "unknown catalogue"))?;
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

/// The English part descriptions of the C-track files, in the language of the interface.
pub fn describe(desc: &str) -> String {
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
    if lang::en() {
        return tidy_numbers(desc);
    }
    for (en, fr) in WORDS {
        if let Some(rest) = desc.strip_prefix(en) {
            return tidy_numbers(&format!("{fr}{rest}"));
        }
    }
    tidy_numbers(desc)
}

/// Numbers as the language writes them, and a space before mm / cm.
pub fn tidy_numbers(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 4);
    for i in 0..c.len() {
        let digit_before = i > 0 && c[i - 1].is_ascii_digit();
        let digit_after = c.get(i + 1).is_some_and(|d| d.is_ascii_digit());
        if c[i] == '.' && digit_before && digit_after {
            out.push_str(lang::point());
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
    format!("{v:.decimals$}").replace('.', lang::point())
}

/// A number field that shows a decimal comma, and accepts a comma or a point,
/// with or without the unit.
pub fn num<N: egui::emath::Numeric>(v: &mut N) -> egui::DragValue<'_> {
    egui::DragValue::new(v)
        .custom_formatter(|v, decimals| {
            egui::emath::format_with_decimals_in_range(v, decimals).replace('.', lang::point())
        })
        .custom_parser(parse_num)
}

/// Names for the lists that screen readers announce.
pub trait Named {
    fn show_named<R>(
        self,
        ui: &mut egui::Ui,
        name: &str,
        items: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<Option<R>>;
}

impl Named for egui::ComboBox<'_> {
    fn show_named<R>(
        self,
        ui: &mut egui::Ui,
        name: &str,
        items: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        let r = self.show_ui(ui, items);
        ui.ctx().accesskit_node_builder(r.response.id, |n| n.set_label(name));
        r
    }
}

/// A length field in the user's unit (cm or inches). The value and its range are in millimetres.
pub fn len_field(mm: &mut f64, range: std::ops::RangeInclusive<f64>) -> egui::DragValue<'_> {
    unit_field(mm, range, model::units::long(), 1)
}

/// The same for small sizes (mm or inches).
pub fn small_field(mm: &mut f64, range: std::ops::RangeInclusive<f64>) -> egui::DragValue<'_> {
    unit_field(mm, range, model::units::short(), 1)
}

fn unit_field<'a>(
    mm: &'a mut f64,
    range: std::ops::RangeInclusive<f64>,
    (k, unit): (f64, &'static str),
    decimals: usize,
) -> egui::DragValue<'a> {
    let inches = unit == lang::tr!("po", "in");
    egui::DragValue::from_get_set(move |v| {
        if let Some(v) = v {
            *mm = v * k;
        }
        *mm / k
    })
    .range(range.start() / k..=range.end() / k)
    .speed(if inches {
        0.05
    } else if k == 1.0 {
        0.5
    } else {
        0.1
    })
    .max_decimals(if inches { 3 } else { decimals })
    .custom_formatter(|v, d| egui::emath::format_with_decimals_in_range(v, d).replace('.', lang::point()))
    .custom_parser(parse_num)
    .suffix(format!(" {unit}"))
}

fn parse_num(s: &str) -> Option<f64> {
    let s: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            ',' => '.',
            '−' => '-',
            c => c,
        })
        .collect();
    s.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.').parse().ok()
}

/// One line of the wood cutting list: "2×  Longeron 70 × 22 mm — 180 cm".
pub fn cut_text(c: &model::table::CutLine) -> String {
    if c.panel_depth > 0.0 {
        format!("{}×  {} — {}", c.count, c.label, model::units::size(c.length, c.panel_depth))
    } else {
        format!("{}×  {} — {} {}", c.count, c.label, model::units::bare(c.length), model::units::long().1)
    }
}

#[cfg(test)]
mod fr_tests {
    use super::*;

    #[test]
    fn typed_numbers_accept_a_comma_and_a_unit() {
        for (text, v) in
            [("25,5", 25.5), ("25.5", 25.5), ("25,5 cm", 25.5), ("−3", -3.0), ("1 200 mm", 1200.0), ("7,5°", 7.5)]
        {
            assert_eq!(super::parse_num(text), Some(v), "{text}");
        }
        assert_eq!(super::parse_num("abc"), None);
    }

    #[test]
    fn french_numbers() {
        assert_eq!(describe("Straight 188.3mm"), "Droite 188,3 mm");
        assert_eq!(describe("Curved R1=360mm 30°"), "Courbe R1=360 mm 30°");
        assert_eq!(tidy_numbers("v1.2 at 64.3cm"), "v1,2 at 64,3 cm");
        assert_eq!(fr(4.6449, 2), "4,64");
    }
}
