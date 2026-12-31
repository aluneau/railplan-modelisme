//! Track part catalogues.
//!
//! Reads XTrackCAD parameter files (`.xtp`): every `TURNOUT` block is a sectional
//! part (straights and curves included). Drawing-only records are ignored: the
//! app renders track itself from the centreline geometry.

pub mod custom;
mod mover;
mod names;
pub mod structures;
mod xtp;
pub mod xtp_write;

pub use mover::{BridgePosition, Mover, TRAVERSER_SYSTEM, TURNTABLE_PRESETS, TURNTABLE_SYSTEM, partial_motion};
pub use names::{describe, quick_part, tidy_numbers};

pub use xtp::{MM_PER_INCH, ParseError, parse_xtp, segment_from_tokens, tokenize, xtc_angle_to_rad};

use geom::{Bounds, Pose, Segment};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What a part is, for icons, filtering and keyboard shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PartKind {
    Straight,
    Curve,
    Turnout,
    Crossing,
    Bumper,
    Other,
}

impl PartKind {
    pub fn label(self) -> &'static str {
        match self {
            PartKind::Straight => lang::tr!("Droites", "Straights", "Geraden"),
            PartKind::Curve => lang::tr!("Courbes", "Curves", "Bögen"),
            PartKind::Turnout => lang::tr!("Aiguillages", "Turnouts", "Weichen"),
            PartKind::Crossing => lang::tr!("Croisements", "Crossings", "Kreuzungen"),
            PartKind::Bumper => lang::tr!("Heurtoirs", "Buffer stops", "Prellböcke"),
            PartKind::Other => lang::tr!("Divers", "Others", "Sonstige"),
        }
    }
    pub const ALL: [PartKind; 6] =
        [PartKind::Straight, PartKind::Curve, PartKind::Turnout, PartKind::Crossing, PartKind::Bumper, PartKind::Other];
}

/// One route through a part (a turnout has two or more).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub name: String,
    /// Indices into [`PartDef::segments`].
    pub segments: Vec<usize>,
}

/// A sectional track part, in its own local frame (millimetres).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartDef {
    /// Unique key: `"<system>/<article>"`, or `"<system>/<description>"` without article.
    pub id: String,
    /// Model scale as written in the file (`HO`, `N`, `Z`, …).
    pub scale: String,
    /// Track system / manufacturer, e.g. `"Trix C-Track"`.
    pub system: String,
    pub description: String,
    /// Manufacturer article number, e.g. `"62188"` (may be empty).
    pub article: String,
    /// Section in the file (`SUBCONTENTS`).
    pub category: String,
    pub kind: PartKind,
    pub segments: Vec<Segment>,
    pub routes: Vec<Route>,
    /// Connection points, headings pointing outward.
    pub ends: Vec<Pose>,
    /// Turntable or traverser: the pit, its bridge positions are the routes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mover: Option<Mover>,
}

impl PartDef {
    /// The same track, to within the rounding of the files.
    pub fn same_shape(&self, o: &PartDef) -> bool {
        self.scale == o.scale
            && self.segments.len() == o.segments.len()
            && self.ends.len() == o.ends.len()
            && self.ends.iter().zip(&o.ends).all(|(a, b)| a.pos.distance(b.pos) < 0.05)
            && (self.length() - o.length()).abs() < 0.05
    }

    pub fn bounds(&self) -> Bounds {
        self.segments.iter().chain(&self.outline()).fold(Bounds::EMPTY, |b, s| b.union(s.bounds()))
    }

    /// Drawing-only outline (the pit of a turntable or traverser), local frame.
    pub fn outline(&self) -> Vec<Segment> {
        self.mover.as_ref().map_or_else(Vec::new, |m| m.outline(gauge_mm(&self.scale)))
    }

    /// Track length of the longest route (mm).
    pub fn length(&self) -> f64 {
        self.routes
            .iter()
            .map(|r| r.segments.iter().filter_map(|&i| self.segments.get(i)).map(Segment::length).sum())
            .fold(0.0, f64::max)
    }

    /// Smallest arc radius in the part, if any (mm).
    pub fn min_radius(&self) -> Option<f64> {
        self.segments
            .iter()
            .filter_map(|s| match s {
                Segment::Arc { radius, .. } => Some(*radius),
                _ => None,
            })
            .reduce(f64::min)
    }

    /// Text used by catalogue search.
    pub fn search_text(&self) -> String {
        format!("{} {} {} {}", self.article, self.description, self.category, self.system).to_lowercase()
    }
}

/// One parameter file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    /// Title from the `CONTENTS` line.
    pub name: String,
    /// File name it was loaded from.
    pub source: String,
    pub parts: Vec<PartDef>,
    /// Parts that could not be used, with the reason.
    pub skipped: Vec<String>,
}

impl Catalog {
    pub fn load(path: &Path) -> Result<Catalog, ParseError> {
        let bytes = std::fs::read(path).map_err(|e| ParseError::Io(e.to_string()))?;
        let text = decode(&bytes);
        let source = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        parse_xtp(&text, &source)
    }

    pub fn part(&self, id: &str) -> Option<&PartDef> {
        self.parts.iter().find(|p| p.id == id)
    }

    /// Scales present in this catalogue.
    pub fn scales(&self) -> Vec<String> {
        let mut v: Vec<String> = self.parts.iter().map(|p| p.scale.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
}

/// Decode a parameter file: UTF-8, falling back to Windows-1252 (old files).
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// A number from a file: `nan` and `inf`, which Rust reads too, are no measure of anything.
pub fn number(s: &str) -> Option<f64> {
    s.parse().ok().filter(|v: &f64| v.is_finite())
}

/// Quick header scan: the `CONTENTS` title and the scales of a file, without
/// parsing its geometry. Used to list hundreds of catalogues instantly.
pub fn peek(path: &Path) -> Option<(String, Vec<String>, usize)> {
    let bytes = std::fs::read(path).ok()?;
    let text = decode(&bytes);
    let mut title = None;
    let mut scales: Vec<String> = Vec::new();
    let mut count = 0;
    for line in text.lines() {
        if title.is_none()
            && let Some(t) = line.strip_prefix("CONTENTS")
        {
            title = Some(t.trim().to_owned());
        }
        if line.starts_with("TURNOUT") {
            count += 1;
            if let Some(s) = line.split_whitespace().nth(1)
                && !scales.iter().any(|x| x == s)
            {
                scales.push(s.to_owned());
            }
        }
    }
    if count == 0 {
        return None;
    }
    let title = title.unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    Some((title, scales, count))
}

/// Ratio (87 for H0) and track gauge in mm of a scale name, as the catalogues write them: `HO`, `On30`, `7-1/4"`.
fn scale_of(scale: &str) -> Option<(f64, f64)> {
    // H0 and HO, 0n30 and On30 are the same: zeros read as the letter
    let s = scale.trim().to_ascii_uppercase().replace('0', "O");
    // the gauges of the narrow lines come before the scale they belong to
    const NAMES: &[(&str, f64, f64)] = &[
        ("EM", 76.2, 18.2),
        ("P4", 76.2, 18.83),
        ("1", 32.0, 45.0),
        ("1/32", 32.0, 16.5),
        ("A", 29.0, 45.0),
        ("F", 20.3, 45.0),
        ("T", 450.0, 3.0),
        ("LEGO", 38.0, 37.5),
        ("5\"", 11.3, 127.0),
        ("7-1/4\"", 8.0, 184.15),
        ("7-1/2\"", 8.0, 190.5),
    ];
    const STARTS: &[(&str, f64, f64)] = &[
        ("HOM", 87.0, 12.0),
        ("HOE", 87.0, 9.0),
        ("HOF", 87.0, 6.5),
        ("HOI", 87.0, 6.5),
        ("HON3O", 87.0, 9.0),
        ("HON3", 87.0, 10.5),
        ("HON2", 87.0, 7.0),
        ("HO", 87.0, 16.5),
        ("OO9", 76.2, 9.0),
        ("OO", 76.2, 16.5),
        ("TTM", 120.0, 9.0),
        ("TTE", 120.0, 6.5),
        ("TTI", 120.0, 6.5),
        ("TT", 120.0, 12.0),
        ("NN3", 160.0, 6.5),
        ("NM", 160.0, 6.5),
        ("N", 160.0, 9.0),
        ("Z", 220.0, 6.5),
        ("SN3", 64.0, 14.3),
        ("S", 64.0, 22.5),
        ("ON3O", 48.0, 16.5),
        ("ON3", 48.0, 19.05),
        ("ON2", 48.0, 12.7),
        ("ON14MM", 43.5, 14.0),
        ("OM", 43.5, 22.2),
        ("OE", 43.5, 16.5),
        ("O", 43.5, 32.0),
        ("GN15", 24.0, 16.5),
        ("G", 22.5, 45.0),
    ];
    let whole = NAMES.iter().find(|n| n.0 == s);
    whole.or_else(|| STARTS.iter().find(|n| s.starts_with(n.0))).map(|&(_, ratio, gauge)| (ratio, gauge))
}

/// Scale ratio (87 for H0) for a scale name, to convert model speeds to scale km/h. H0 when unknown.
pub fn scale_ratio(scale: &str) -> f64 {
    scale_of(scale).map_or(87.0, |s| s.0)
}

/// Track gauge in mm for a scale name (used for drawing). H0 when unknown.
pub fn gauge_mm(scale: &str) -> f64 {
    scale_of(scale).map_or(16.5, |s| s.1)
}

#[cfg(test)]
mod tests;

pub mod trix;

/// Kind of a part from its number of ends and whether it has curved track.
pub fn classify(ends: usize, segments: &[Segment]) -> PartKind {
    let has_arc = segments.iter().any(|s| matches!(s, Segment::Arc { .. }));
    match ends {
        1 => PartKind::Bumper,
        2 if has_arc => PartKind::Curve,
        2 => PartKind::Straight,
        3 => PartKind::Turnout,
        4 if has_arc => PartKind::Turnout,
        4 => PartKind::Crossing,
        _ => PartKind::Other,
    }
}
