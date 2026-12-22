//! Use the platform's UI font (SF Pro on macOS, Inter/Noto/DejaVu on Linux)
//! with real bold via variable-font weights, and system symbol fonts as fallback
//! so arrows, ⌘ ⇧ ⌫ and friends always render.

use egui::{FontData, FontDefinitions, FontFamily, RichText};
use std::sync::Arc;

const UI: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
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
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
];

const SERIF: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Georgia.ttf",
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
