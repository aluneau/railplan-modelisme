//! Lengths as shown to the user: metric or in inches. Everything is kept in millimetres.

use serde::{Deserialize, Serialize};
use std::cell::Cell;

pub use catalog::MM_PER_INCH as INCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Units {
    #[default]
    Metric,
    Inches,
}

thread_local! {
    // one interface per thread: the choice is a matter of display, not of the document
    static UNITS: Cell<Units> = const { Cell::new(Units::Metric) };
}

pub fn set(u: Units) {
    UNITS.set(u);
}

pub fn get() -> Units {
    UNITS.get()
}

/// Millimetres in the usual unit (cm or inch), and its name.
pub fn long() -> (f64, &'static str) {
    match get() {
        Units::Metric => (10.0, "cm"),
        Units::Inches => (INCH, lang::tr!("po", "in", "Zoll")),
    }
}

/// Millimetres in the unit of small sizes (mm or inch), and its name.
pub fn short() -> (f64, &'static str) {
    match get() {
        Units::Metric => (1.0, "mm"),
        Units::Inches => (INCH, lang::tr!("po", "in", "Zoll")),
    }
}

fn comma(v: f64, decimals: usize) -> String {
    format!("{v:.decimals$}").replace('.', lang::point())
}

/// "12,3 cm", or "4,84 po".
pub fn len(mm: f64) -> String {
    let (k, unit) = long();
    comma(mm / k, if get() == Units::Metric { 1 } else { 2 }) + " " + unit
}

/// "188,3 mm", or "7,41 po".
pub fn small(mm: f64) -> String {
    let (k, unit) = short();
    comma(mm / k, if get() == Units::Metric { 1 } else { 2 }) + " " + unit
}

/// The number alone, without needless decimals: "180", "85,6".
pub fn bare(mm: f64) -> String {
    let (k, _) = long();
    let decimals = if get() == Units::Metric { 1 } else { 2 };
    let s = comma(mm / k, decimals);
    s.trim_end_matches('0').trim_end_matches([',', '.']).to_owned()
}

/// "180 × 90 cm".
pub fn size(w: f64, h: f64) -> String {
    format!("{} × {} {}", bare(w), bare(h), long().1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_and_inches() {
        assert_eq!((len(123.0), bare(1800.0), bare(856.0)), ("12,3 cm".into(), "180".into(), "85,6".into()));
        assert_eq!(bare(0.0), "0");
        set(Units::Inches);
        assert_eq!((len(123.0), size(1828.8, 914.4)), ("4,84 po".into(), "72 × 36 po".into()));
        set(Units::Metric);
    }

    #[test]
    fn whole_numbers_have_no_point_in_english() {
        lang::set(lang::Lang::En);
        let (whole, part) = (bare(1800.0), bare(1805.0));
        lang::set(lang::Lang::Fr);
        assert_eq!((whole.as_str(), part.as_str()), ("180", "180.5"));
    }
}
