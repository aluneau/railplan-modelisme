//! The language of the interface. Every text is written in all three languages where it is used, so
//! that the compiler checks them: `tr!("Voie", "Track", "Gleis")`,
//! `trf!("{n} voies", "{n} tracks", "{n} [[Gleis|Gleise]]")`.

use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Fr,
    En,
    De,
}

impl Lang {
    /// Each language with its own name.
    pub const ALL: [(Lang, &str); 3] = [(Lang::Fr, "Français"), (Lang::En, "English"), (Lang::De, "Deutsch")];
}

thread_local! {
    // like the units: a matter of display, one interface per thread
    static LANG: Cell<Lang> = const { Cell::new(Lang::Fr) };
}

pub fn set(l: Lang) {
    LANG.set(l);
}

pub fn get() -> Lang {
    LANG.get()
}

/// The one of these for the current language: French, English, German.
pub fn pick<T>(fr: T, en: T, de: T) -> T {
    match get() {
        Lang::Fr => fr,
        Lang::En => en,
        Lang::De => de,
    }
}

/// The decimal mark: "12,5" or "12.5".
pub fn point() -> &'static str {
    tr!(",", ".", ",")
}

/// The language of a locale such as "fr_FR.UTF-8"; English for those railplan does not speak.
pub fn of_locale(locale: &str) -> Lang {
    match locale.to_lowercase().get(..2) {
        Some("fr") => Lang::Fr,
        Some("de") => Lang::De,
        _ => Lang::En,
    }
}

/// Choose between the two forms of a German word, which an added letter cannot do:
/// "3 [[Weiche|Weichen]]" is "3 Weichen". The number is the last one before the word.
pub fn german_plurals(text: String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, (one, many, after))) = rest.split_once("[[").and_then(|(b, r)| {
        let (word, after) = r.split_once("]]")?;
        let (one, many) = word.split_once('|')?;
        Some((b, (one, many, after)))
    }) {
        out.push_str(before);
        let digits = |c: char| c.is_ascii_digit() || c == ',' || c == '.';
        let end = out.rfind(|c: char| c.is_ascii_digit()).map_or(0, |i| i + 1);
        let number = out[..end].rsplit(|c| !digits(c)).next();
        let word = if number == Some("1") { one } else { many };
        out.push_str(word);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A fixed text.
#[macro_export]
macro_rules! tr {
    ($fr:expr, $en:expr, $de:expr $(,)?) => {
        match $crate::get() {
            $crate::Lang::Fr => $fr,
            $crate::Lang::En => $en,
            $crate::Lang::De => $de,
        }
    };
}

/// A text with values in it, like `format!`. Every language must use every value: `{1:.0}` takes one
/// without showing it, for a plural mark that only some of them need. In German, `[[Weiche|Weichen]]`
/// gives the form that goes with the number before it.
#[macro_export]
macro_rules! trf {
    ($fr:literal, $en:literal, $de:literal $(, $($arg:tt)*)?) => {
        match $crate::get() {
            $crate::Lang::Fr => format!($fr $(, $($arg)*)?),
            $crate::Lang::En => format!($en $(, $($arg)*)?),
            $crate::Lang::De => $crate::german_plurals(format!($de $(, $($arg)*)?)),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_follow_the_language() {
        let n = 2;
        let text = || {
            let free = trf!("{n} libre{}", "{n} free{0:.0}", "{n} [[freies|freie]]{0:.0}", "s");
            (tr!("Voie", "Track", "Gleis"), free, point())
        };
        assert_eq!(text(), ("Voie", "2 libres".to_owned(), ","));
        set(Lang::En);
        assert_eq!(text(), ("Track", "2 free".to_owned(), "."));
        set(Lang::De);
        assert_eq!(text(), ("Gleis", "2 freie".to_owned(), ","));
        let of = ["fr-CA", "de_DE.UTF-8", "de", "it_IT", "C", ""].map(of_locale);
        assert_eq!(of, [Lang::Fr, Lang::De, Lang::De, Lang::En, Lang::En, Lang::En]);
    }

    #[test]
    fn german_words_go_with_the_number_before_them() {
        let g = |s: &str| german_plurals(s.to_owned());
        assert_eq!(g("1 [[Weiche|Weichen]] · 11 [[Zug|Züge]]"), "1 Weiche · 11 Züge");
        assert_eq!(g("Größe 21 × 1 [[Teil|Teile]], 0 [[Zug|Züge]]"), "Größe 21 × 1 Teil, 0 Züge");
        assert_eq!(g("1,1 m · ä1 [[Stück|Stücke]]"), "1,1 m · ä1 Stück");
        assert_eq!(g("[[Zug|Züge]]"), "Züge");
        // what somebody typed is left alone
        assert_eq!(g("„[[Tor]]“ und [[x"), "„[[Tor]]“ und [[x");
    }
}
