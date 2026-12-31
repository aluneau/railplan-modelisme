//! Parts by name: their description in the language of the interface, and the shortcut letters.

use crate::{PartDef, PartKind};
use std::sync::Arc;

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

/// The part a shortcut letter stands for: S straight, C curve, G and D turnout to the left and right.
pub fn quick_part(parts: &[Arc<PartDef>], key: char) -> Option<Arc<PartDef>> {
    let by_article = |suffix: &str| parts.iter().find(|p| p.article.ends_with(suffix)).cloned();
    let by_kind = |k: PartKind, word: &str| {
        parts.iter().find(|p| p.kind == k && p.description.to_lowercase().contains(word)).cloned()
    };
    let c_track = parts.iter().any(|p| p.system.contains("C-Track"));
    match key {
        'S' if c_track => by_article("188"),
        'C' if c_track => by_article("130"),
        'G' if c_track => by_article("611"),
        'D' if c_track => by_article("612"),
        'S' => parts.iter().find(|p| p.kind == PartKind::Straight).cloned(),
        'C' => parts.iter().find(|p| p.kind == PartKind::Curve).cloned(),
        'G' => by_kind(PartKind::Turnout, "left").or_else(|| by_kind(PartKind::Turnout, "links")),
        'D' => by_kind(PartKind::Turnout, "right").or_else(|| by_kind(PartKind::Turnout, "rechts")),
        _ => None,
    }
}
