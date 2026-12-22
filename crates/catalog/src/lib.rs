//! Track part catalogues.
//!
//! Reads XTrackCAD parameter files (`.xtp`): every `TURNOUT` block is a sectional
//! part (straights and curves included). Drawing-only records are ignored: the
//! app renders track itself from the centreline geometry.

pub mod custom;
mod mover;
pub mod structures;
mod xtp;
pub mod xtp_write;

pub use mover::{BridgePosition, Mover, TRAVERSER_SYSTEM, TURNTABLE_PRESETS, TURNTABLE_SYSTEM, partial_motion};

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
            PartKind::Straight => lang::tr!("Droites", "Straights"),
            PartKind::Curve => lang::tr!("Courbes", "Curves"),
            PartKind::Turnout => lang::tr!("Aiguillages", "Turnouts"),
            PartKind::Crossing => lang::tr!("Croisements", "Crossings"),
            PartKind::Bumper => lang::tr!("Heurtoirs", "Buffer stops"),
            PartKind::Other => lang::tr!("Divers", "Others"),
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

/// Scale ratio (87 for H0) for a scale name, to convert model speeds to scale km/h.
pub fn scale_ratio(scale: &str) -> f64 {
    let s = scale.to_ascii_uppercase().replace('0', "O");
    let starts = |p: &str| s.starts_with(p);
    if starts("HO") || s == "EM" || s == "P4" {
        87.0
    } else if s == "OO" {
        76.2
    } else if starts("TT") {
        120.0
    } else if starts("N") {
        160.0
    } else if starts("Z") {
        220.0
    } else if starts("S") {
        64.0
    } else if starts("O") {
        43.5
    } else if starts("G") || starts("F") || s == "A" || s == "B" {
        22.5
    } else {
        87.0
    }
}

/// Track gauge in mm for a scale name (used for drawing).
pub fn gauge_mm(scale: &str) -> f64 {
    let s = scale.to_ascii_uppercase().replace('0', "O");
    let starts = |p: &str| s.starts_with(p);
    if starts("HOM") {
        12.0
    } else if starts("HOE") || starts("HON") {
        9.0
    } else if starts("HO") || s == "OO" || s == "EM" || s == "P4" {
        16.5
    } else if starts("TT") {
        12.0
    } else if starts("N") {
        9.0
    } else if starts("Z") {
        6.5
    } else if starts("S") {
        22.5
    } else if starts("O") {
        32.0
    } else if starts("G") || s == "1" {
        45.0
    } else {
        16.5
    }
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
