//! The language of the interface. Every text is written in both languages where it is used,
//! so that the compiler checks both: `tr!("Voie", "Track")`, `trf!("{n} voies", "{n} tracks")`.

use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Fr,
    En,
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

pub fn en() -> bool {
    get() == Lang::En
}

/// The decimal mark: "12,5" or "12.5".
pub fn point() -> &'static str {
    tr!(",", ".")
}

/// The language of a locale such as "fr_FR.UTF-8": French for French, English for all others.
pub fn of_locale(locale: &str) -> Lang {
    if locale.to_lowercase().starts_with("fr") { Lang::Fr } else { Lang::En }
}

/// A fixed text.
#[macro_export]
macro_rules! tr {
    ($fr:expr, $en:expr $(,)?) => {
        if $crate::en() { $en } else { $fr }
    };
}

/// A text with values in it, like `format!`. Both languages must use every value:
/// `{1:.0}` takes one without showing it, for a plural mark only one of them needs.
#[macro_export]
macro_rules! trf {
    ($fr:literal, $en:literal $(, $($arg:tt)*)?) => {
        if $crate::en() { format!($en $(, $($arg)*)?) } else { format!($fr $(, $($arg)*)?) }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_follow_the_language() {
        let n = 2;
        let text = || (tr!("Voie", "Track"), trf!("{n} libre{}", "{n} free{0:.0}", "s"), point());
        assert_eq!(text(), ("Voie", "2 libres".to_owned(), ","));
        set(Lang::En);
        assert_eq!(text(), ("Track", "2 free".to_owned(), "."));
        assert_eq!((of_locale("fr-CA"), of_locale("de_DE.UTF-8")), (Lang::Fr, Lang::En));
    }
}
