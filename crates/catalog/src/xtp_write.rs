//! Writing XTrackCAD records: the reverse of [`crate::xtp`].
//!
//! Shared by the parameter file writer ([`part_record`], used for the user's own
//! parts) and the layout exporter of the `model` crate. Lengths are written in
//! inches, angles in degrees clockwise from north.

use crate::{MM_PER_INCH, PartDef};
use geom::{Segment, Vec2};
use std::fmt::Write;

/// Radians counter-clockwise from +x → XTrackCAD degrees clockwise from north, in [0, 360).
pub fn xtc_angle(rad: f64) -> f64 {
    let a = (90.0 - rad.to_degrees()).rem_euclid(360.0);
    // rem_euclid may round up to exactly 360.0
    if a >= 360.0 { 0.0 } else { a }
}

/// A string as an XTrackCAD quoted token: `"` is escaped by doubling it.
pub fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Inches, with the precision XTrackCAD writes.
pub fn inch(v: f64) -> String {
    format!("{:.6}", v / MM_PER_INCH)
}

/// A point as `x y` in inches.
pub fn point(p: Vec2) -> String {
    format!("{} {}", inch(p.x), inch(p.y))
}

/// For each segment, whether it is travelled backwards (end to start) along the
/// routes using it. XTrackCAD follows a route from one segment to the next by
/// their end points, so each segment is written in its direction of travel: the
/// first route through a segment decides.
pub fn reversed_segments(def: &PartDef) -> Vec<bool> {
    let mut reversed: Vec<Option<bool>> = vec![None; def.segments.len()];
    let nearest_end = |p: Vec2| def.ends.iter().map(|e| e.pos.distance(p)).fold(f64::INFINITY, f64::min);
    for route in &def.routes {
        let mut at: Option<Vec2> = None;
        for (i, seg) in route.segments.iter().filter_map(|&i| def.segments.get(i).map(|s| (i, s))) {
            let (p, q) = (seg.start_point(), seg.end_point());
            let back = match at {
                Some(a) => a.distance(q) < a.distance(p),
                None => nearest_end(q) < nearest_end(p),
            };
            let back = *reversed[i].get_or_insert(back);
            at = Some(if back { p } else { q });
        }
    }
    reversed.into_iter().map(|r| r.unwrap_or(false)).collect()
}

/// One segment line (`S …` or `C …`), in the part's local frame.
pub fn segment_line(seg: &Segment, reversed: bool) -> String {
    match *seg {
        Segment::Line { a, b } => {
            let (p, q) = if reversed { (b, a) } else { (a, b) };
            format!("S 0 0.000000 {} {}", point(p), point(q))
        }
        // C color width radius cx cy a0 a1: the arc spans a0 → a0 + a1 clockwise from north,
        // i.e. it starts (counter-clockwise) at a0 + a1. A negative radius means it is
        // travelled counter-clockwise, which is our own direction.
        Segment::Arc { center, radius, start, sweep } => {
            let a0 = xtc_angle(start + sweep);
            let r = if reversed { radius } else { -radius };
            format!("C 0 0.000000 {} {} {:.6} {:.6}", inch(r), point(center), a0, sweep.to_degrees())
        }
    }
}

/// The `TURNOUT … END` record of a part, as it appears in a parameter file (`.xtp`).
pub fn part_record(def: &PartDef) -> String {
    let mut o = String::new();
    let title = format!("{}\t{}\t{}", def.system, def.description, def.article).replace(['\r', '\n'], " ");
    let _ = writeln!(o, "TURNOUT {} {}", def.scale, quoted(&title));
    for r in &def.routes {
        let segs: Vec<String> = r.segments.iter().map(|i| (i + 1).to_string()).collect();
        let _ = writeln!(o, "\tP {} {}", quoted(&r.name), segs.join(" "));
    }
    for e in &def.ends {
        let _ = writeln!(o, "\tE {} {:.6}", point(e.pos), xtc_angle(e.heading));
    }
    for (seg, rev) in def.segments.iter().zip(reversed_segments(def)) {
        let _ = writeln!(o, "\t{}", segment_line(seg, rev));
    }
    let _ = writeln!(o, "\tEND");
    o
}
