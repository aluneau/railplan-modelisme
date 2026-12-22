//! Use the platform's UI font (SF Pro on macOS, Segoe UI on Windows, Inter/Noto/DejaVu on Linux)
//! with real bold via variable-font weights, and system symbol fonts as fallback
//! so arrows, ⌘ ⇧ ⌫ and friends always render.

use egui::{FontData, FontDefinitions, FontFamily, RichText};
use std::sync::Arc;

const UI: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "C:/Windows/Fonts/segoeui.ttf",
    "/usr/share/fonts/opentype/inter/InterVariable.ttf",
    "/usr/share/fonts/truetype/inter/InterVariable.ttf",
    "/usr/share/fonts/inter/InterVariable.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

const MONO: &[&str] = &[
    "/System/Library/Fonts/SFNSMono.ttf",
    "C:/Windows/Fonts/consola.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
];

const SERIF: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Georgia.ttf",
    "C:/Windows/Fonts/georgia.ttf",
    "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
    "/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf",
    "/usr/share/fonts/noto/NotoSerif-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSerif-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
    "/usr/share/fonts/TTF/DejaVuSerif.ttf",
];

const SYMBOLS: &[&str] = &[
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "C:/Windows/Fonts/seguisym.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
];

fn load_all(paths: &[&str]) -> Vec<(String, Vec<u8>)> {
    paths
        .iter()
        .filter_map(|p| std::fs::read(p).ok().map(|b| (p.rsplit('/').next().unwrap_or(p).to_owned(), b)))
        .collect()
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let mut add = |name: &str, bytes: Vec<u8>, family: FontFamily, front: bool| {
        defs.font_data.entry(name.to_owned()).or_insert_with(|| Arc::new(FontData::from_owned(bytes)));
        let list = defs.families.entry(family).or_default();
        if !list.iter().any(|n| n == name) {
            if front { list.insert(0, name.to_owned()) } else { list.push(name.to_owned()) }
        }
    };
    if let Some((name, bytes)) = load_all(UI).into_iter().next() {
        add(&name, bytes, FontFamily::Proportional, true);
    }
    if let Some((name, bytes)) = load_all(MONO).into_iter().next() {
        add(&name, bytes, FontFamily::Monospace, true);
    }
    if let Some((name, bytes)) = load_all(SERIF).into_iter().next() {
        add(&name, bytes, serif(), true);
    }
    for (name, bytes) in load_all(SYMBOLS) {
        add(&name, bytes.clone(), FontFamily::Proportional, false);
        add(&name, bytes, FontFamily::Monospace, false);
    }
    // letters missing from the serif font, or the whole font, come from the usual one
    let usual = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    defs.families.entry(serif()).or_default().extend(usual);
    ctx.set_fonts(defs);
}

/// The family for labels with serifs.
pub fn serif() -> FontFamily {
    FontFamily::Name("serif".into())
}

pub fn family(f: model::decor::Typeface) -> FontFamily {
    use model::decor::Typeface;
    match f {
        Typeface::Sans => FontFamily::Proportional,
        Typeface::Serif => serif(),
        Typeface::Mono => FontFamily::Monospace,
    }
}

/// Semi-bold text (real weight on variable fonts, colour emphasis otherwise).
pub fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).strong().variation("wght", 620.0)
}

// ------------------------------------------------------------------ fonts of the computer

use std::sync::OnceLock;

static INSTALLED: OnceLock<fontdb::Database> = OnceLock::new();

fn installed() -> &'static fontdb::Database {
    INSTALLED.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// Names of the fonts of the computer, in order. Empty until they have been found: looking for them
/// takes a moment, so it is done aside and the window is redrawn afterwards.
pub fn names(ctx: &egui::Context) -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    static LOOKING: std::sync::Once = std::sync::Once::new();
    if let Some(n) = NAMES.get() {
        return n;
    }
    let ctx = ctx.clone();
    LOOKING.call_once(|| {
        std::thread::spawn(move || {
            let all: std::collections::BTreeSet<String> = installed()
                .faces()
                .filter_map(|f| f.families.first().map(|(n, _)| n.clone()))
                // names with a dot are the system's own
                .filter(|n| !n.starts_with('.'))
                .collect();
            let _ = NAMES.set(all.into_iter().collect());
            ctx.request_repaint();
        });
    });
    &[]
}

/// The file of a font of the computer, and its place in it.
fn file(name: &str, bold: bool) -> Option<(Vec<u8>, u32)> {
    let db = installed();
    let weight = if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL };
    let id = db.query(&fontdb::Query { families: &[fontdb::Family::Name(name)], weight, ..Default::default() })?;
    db.with_face_data(id, |data, index| (data.to_vec(), index))
}

/// A font of the computer, to write with on screen. `None` when it is not installed here, and while it
/// is being made ready.
pub fn named(ctx: &egui::Context, name: &str, bold: bool) -> Option<FontFamily> {
    let key = format!("{name}{}", if bold { " (bold)" } else { "" });
    let family = FontFamily::Name(key.as_str().into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        return Some(family);
    }
    // once per window and font: a missing one is not looked for at every frame
    let asked = egui::Id::unique(("font asked", key.as_str()));
    if !ctx.data(|d| d.get_temp::<bool>(asked).unwrap_or(false))
        && let Some((bytes, index)) = file(name, bold)
    {
        ctx.data_mut(|d| d.insert_temp(asked, true));
        ctx.request_repaint();
        let data = FontData { index, ..FontData::from_owned(bytes) };
        let family =
            egui::epaint::text::InsertFontFamily { family, priority: egui::epaint::text::FontPriority::Highest };
        ctx.add_font(egui::epaint::text::FontInsert::new(&key, data, vec![family]));
    }
    None
}

/// Outlines of a text in a font of the computer, for files that do not carry fonts: closed curves as
/// `m`, `l` and `c` commands with their points, `size` high from the baseline at zero, and the width.
pub struct Outlines {
    pub ops: Vec<(char, Vec<geom::Vec2>)>,
    pub width: f64,
}

impl skrifa::outline::OutlinePen for Outlines {
    fn move_to(&mut self, x: f32, y: f32) {
        self.push('m', &[(x, y)]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.push('l', &[(x, y)]);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        // PDF only knows cubic curves
        let from = self.ops.last().and_then(|o| o.1.last()).copied().unwrap_or(geom::Vec2::ZERO);
        let (c, to) = (self.at(cx, cy), self.at(x, y));
        self.ops.push(('c', vec![from.lerp(c, 2.0 / 3.0), to.lerp(c, 2.0 / 3.0), to]));
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.push('c', &[(ax, ay), (bx, by), (x, y)]);
    }
    fn close(&mut self) {
        self.push('h', &[]);
    }
}

impl Outlines {
    fn at(&self, x: f32, y: f32) -> geom::Vec2 {
        geom::Vec2::new(f64::from(x) + self.width, f64::from(y))
    }
    fn push(&mut self, op: char, pts: &[(f32, f32)]) {
        let pts = pts.iter().map(|p| self.at(p.0, p.1)).collect();
        self.ops.push((op, pts));
    }
}

pub fn outlines(name: &str, bold: bool, text: &str, size: f64) -> Option<Outlines> {
    use skrifa::MetadataProvider;
    use skrifa::instance::{LocationRef, Size};
    let (bytes, index) = file(name, bold)?;
    let font = skrifa::FontRef::from_index(&bytes, index).ok()?;
    let (size, place) = (Size::new(size as f32), LocationRef::default());
    let (map, shapes, metrics) = (font.charmap(), font.outline_glyphs(), font.glyph_metrics(size, place));
    let mut out = Outlines { ops: Vec::new(), width: 0.0 };
    for c in text.chars() {
        let Some(g) = map.map(c) else { continue };
        if let Some(s) = shapes.get(g) {
            s.draw(skrifa::outline::DrawSettings::unhinted(size, place), &mut out).ok()?;
        }
        out.width += f64::from(metrics.advance_width(g).unwrap_or(0.0));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_of_the_computer_give_outlines() {
        // whatever is installed here
        let Some(name) = installed().faces().find_map(|f| {
            let n = f.families.first()?.0.clone();
            outlines(&n, false, "A", 10.0).filter(|o| !o.ops.is_empty()).map(|_| n)
        }) else {
            return;
        };
        let (a, b) = (outlines(&name, false, "A", 10.0).unwrap(), outlines(&name, false, "AA", 10.0).unwrap());
        assert!((b.width - 2.0 * a.width).abs() < 0.01 && a.width > 1.0);
        assert_eq!(b.ops.len(), 2 * a.ops.len());
        assert!(outlines("no such font at all", false, "A", 10.0).is_none());
    }
}
