//! Lenient parser for XTrackCAD `.xtp` parameter files.
//!
//! File conventions (XTrackCAD): lengths in inches, y-up, angles in degrees
//! measured clockwise from north. We convert to mm and radians CCW from +x.

use crate::{Catalog, PartDef, Route};
use geom::{Pose, Segment, Vec2, wrap_angle};
use std::fmt;

pub const MM_PER_INCH: f64 = 25.4;

#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    Io(String),
    NoParts,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Io(e) => {
                write!(f, "{}", lang::trf!("lecture impossible : {e}", "cannot read: {e}", "nicht lesbar: {e}"))
            }
            ParseError::NoParts => {
                write!(
                    f,
                    "{}",
                    lang::tr!(
                        "aucune pièce de voie dans ce fichier",
                        "no track piece in this file",
                        "kein Gleisteil in dieser Datei"
                    )
                )
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// Split a record line into tokens. Double-quoted strings are one token;
/// `""` inside quotes is an escaped quote.
pub fn tokenize(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(c) = chars.next() {
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        s.push('"');
                    } else {
                        break;
                    }
                } else {
                    s.push(c);
                }
            }
            out.push(s);
        } else {
            let mut s = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                s.push(c);
                chars.next();
            }
            out.push(s);
        }
    }
    out
}

/// XTrackCAD angle (degrees, clockwise from north) → radians CCW from +x.
pub fn xtc_angle_to_rad(deg: f64) -> f64 {
    wrap_angle((90.0 - deg).to_radians())
}

fn nums(tokens: &[String], from: usize, n: usize) -> Option<Vec<f64>> {
    let v: Vec<f64> = tokens.iter().skip(from).take(n).map(|t| crate::number(t)).collect::<Option<_>>()?;
    (v.len() == n).then_some(v)
}

fn pt(x: f64, y: f64) -> Vec2 {
    Vec2::new(x * MM_PER_INCH, y * MM_PER_INCH)
}

/// A track segment record (`S …` straight or `C …` arc), converted to mm.
pub fn segment_from_tokens(t: &[String]) -> Option<Segment> {
    match t.first()?.as_str() {
        "S" => nums(t, 3, 4).map(|v| Segment::Line { a: pt(v[0], v[1]), b: pt(v[2], v[3]) }),
        // C color width radius cx cy a0 sweep   (sweep clockwise from a0)
        "C" => nums(t, 3, 5).map(|v| {
            let (a0, sw) = (v[3], v[4].clamp(-360.0, 360.0));
            Segment::Arc {
                center: pt(v[1], v[2]),
                radius: v[0].abs() * MM_PER_INCH,
                start: (90.0 - a0 - sw).to_radians(),
                sweep: sw.abs().to_radians(),
            }
        }),
        _ => None,
    }
}

/// Parse the text of one `.xtp` file.
pub fn parse_xtp(text: &str, source: &str) -> Result<Catalog, ParseError> {
    let mut cat = Catalog { source: source.to_owned(), ..Default::default() };
    let mut category = String::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let indented = line.starts_with([' ', '\t']);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || indented {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("SUBCONTENTS") {
            category = rest.trim().to_owned();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("CONTENTS") {
            if cat.name.is_empty() {
                cat.name = rest.trim().to_owned();
            }
            continue;
        }
        // Gather the indented body of this record, up to END.
        let mut body = Vec::new();
        while i < lines.len() {
            let l = lines[i];
            if l.trim() == "END" {
                i += 1;
                break;
            }
            if !l.starts_with([' ', '\t']) && !l.trim().is_empty() {
                break;
            }
            body.push(l.trim());
            i += 1;
        }
        if trimmed.starts_with("TURNOUT") {
            match parse_turnout(trimmed, &body, &category) {
                Ok(p) => cat.parts.push(p),
                Err(reason) => cat.skipped.push(reason),
            }
        }
    }
    dedupe_ids(&mut cat.parts);
    if cat.name.is_empty() {
        cat.name = source.trim_end_matches(".xtp").to_owned();
    }
    if cat.parts.is_empty() {
        return Err(ParseError::NoParts);
    }
    Ok(cat)
}

fn parse_turnout(header: &str, body: &[&str], category: &str) -> Result<PartDef, String> {
    let tokens = tokenize(header);
    let scale = tokens.get(1).cloned().unwrap_or_default();
    let title = tokens.get(2).cloned().unwrap_or_default();
    let mut fields = title.split('\t').map(str::trim);
    let system = fields.next().unwrap_or_default().to_owned();
    let description = fields.next().unwrap_or_default().to_owned();
    let article = fields.next().unwrap_or_default().to_owned();

    let mut segments = Vec::new();
    let mut ends = Vec::new();
    let mut raw_routes: Vec<(String, Vec<i64>)> = Vec::new();

    for line in body {
        let t = tokenize(line);
        let Some(kind) = t.first() else { continue };
        match kind.as_str() {
            "E" => {
                if let Some(v) = nums(&t, 1, 3) {
                    ends.push(Pose::new(pt(v[0], v[1]), xtc_angle_to_rad(v[2])));
                }
            }
            "S" | "C" => segments.extend(segment_from_tokens(&t)),
            "P" => {
                let name = t.get(1).cloned().unwrap_or_default();
                let idx = t.iter().skip(2).filter_map(|s| s.parse::<i64>().ok()).collect();
                raw_routes.push((name, idx));
            }
            _ => {}
        }
    }

    let label = format!("{system} {description} {article}").trim().to_owned();
    if segments.is_empty() {
        return Err(lang::trf!(
            "{label} : pas de géométrie de voie",
            "{label}: no track shape",
            "{label}: keine Gleisform"
        ));
    }
    if ends.is_empty() {
        return Err(lang::trf!(
            "{label} : pas de point de connexion",
            "{label}: no end to connect",
            "{label}: kein Ende zum Verbinden"
        ));
    }
    // Some files carry parts far from their origin: normalise so end 0 sits at (0, 0).
    let origin = ends[0].pos;
    if origin.length() > 1e-9 {
        let shift = Pose::new(-origin, 0.0);
        ends.iter_mut().for_each(|e| *e = shift.apply_pose(*e));
        segments.iter_mut().for_each(|s| *s = s.transformed(&shift));
    }

    let mut routes: Vec<Route> = raw_routes
        .into_iter()
        .map(|(name, idx)| Route {
            name,
            segments: idx
                .into_iter()
                .filter(|&k| k > 0 && (k as usize) <= segments.len())
                .map(|k| k as usize - 1)
                .collect(),
        })
        .filter(|r| !r.segments.is_empty())
        .collect();
    if routes.is_empty() {
        routes.push(Route {
            name: lang::tr!("Normal", "Normal", "Normal").into(),
            segments: (0..segments.len()).collect(),
        });
    }

    let kind = crate::classify(ends.len(), &segments);

    let id = if article.is_empty() { format!("{system}/{description}") } else { format!("{system}/{article}") };
    Ok(PartDef {
        id,
        scale,
        system,
        description,
        article,
        category: category.to_owned(),
        kind,
        segments,
        routes,
        ends,
        mover: None,
    })
}

fn dedupe_ids(parts: &mut [PartDef]) {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for p in parts.iter_mut() {
        let n = seen.entry(p.id.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            p.id = format!("{}#{}", p.id, n);
        }
    }
}
