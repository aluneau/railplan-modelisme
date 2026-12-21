//! Export a layout as an XTrackCAD layout file (`.xtc`), the reverse of
//! [`crate::xtc::import_xtc`].
//!
//! Every placed part, flex track included, is written as a `TURNOUT` record:
//! XTrackCAD stores every library piece that way. A record carries the part's
//! segments in its local frame, its routes (`P`), and its ends in world
//! coordinates: `T4 <index>` when joined to another record, `E4` when free.
//! The file follows the format of XTrackCAD 5.2 (`VERSION 12`): lengths in
//! inches, angles in degrees clockwise from north, the record placed by
//! `x y angle` (the local frame is rotated clockwise by `angle`).

use crate::{EndRef, Layout, PartId};
use catalog::{MM_PER_INCH, PartDef};
use geom::{Segment, Vec2};
use std::collections::HashMap;
use std::fmt::Write;

/// File format version written: the one of XTrackCAD 5.2 and later.
const VERSION: &str = "VERSION 12 5.2.0";

/// Trailing endpoint fields of XTrackCAD 5.2 (elevation options, offsets…), all neutral.
const END_TAIL: &str = "0 0.0 0.0 0.0 0.0 0 0 0 0.000000";

/// Radians counter-clockwise from +x → XTrackCAD degrees clockwise from north, in [0, 360).
fn xtc_angle(rad: f64) -> f64 {
    let a = (90.0 - rad.to_degrees()).rem_euclid(360.0);
    // rem_euclid may round up to exactly 360.0
    if a >= 360.0 { 0.0 } else { a }
}

/// Record rotation: degrees clockwise, in [0, 360), of a transform's counter-clockwise heading.
fn rotation(heading: f64) -> f64 {
    let a = (-heading.to_degrees()).rem_euclid(360.0);
    if a >= 360.0 { 0.0 } else { a }
}

/// A string as an XTrackCAD quoted token: `"` is escaped by doubling it.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// The record title, `manufacturer<TAB>description<TAB>part number`, as the importer splits it.
fn title(def: &PartDef) -> String {
    quoted(&format!("{}\t{}\t{}", def.system, def.description, def.article))
}

/// Inches, with the precision XTrackCAD writes.
fn inch(v: f64) -> String {
    format!("{:.6}", v / MM_PER_INCH)
}

fn point(p: Vec2) -> String {
    format!("{} {}", inch(p.x), inch(p.y))
}

/// For each segment, whether it is travelled backwards (end to start) along the
/// routes using it. XTrackCAD follows a route from one segment to the next by
/// their end points, so each segment is written in its direction of travel: the
/// first route through a segment decides.
fn reversed_segments(def: &PartDef) -> Vec<bool> {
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

/// One segment line, in the part's local frame.
fn segment_line(seg: &Segment, reversed: bool) -> String {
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

/// The most common scale among the parts (`HO` for an empty layout).
fn main_scale(layout: &Layout) -> String {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for p in &layout.parts {
        *count.entry(layout.def_of(p).scale.as_str()).or_default() += 1;
    }
    let best = count.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)));
    best.map_or_else(|| "HO".to_owned(), |(s, _)| s.to_owned())
}

/// Write the layout as the text of an `.xtc` file that XTrackCAD 5 can open.
///
/// Joints are those found by [`Layout::analyze`]: joined ends are written as
/// connected (`T4`), every other end as free (`E4`). Signals are not exported.
pub fn export_xtc(layout: &Layout) -> String {
    // XTrackCAD record index of each part, in layout order.
    let index: HashMap<PartId, usize> = layout.parts.iter().enumerate().map(|(i, p)| (p.id, i + 1)).collect();
    let mut joined: HashMap<EndRef, PartId> = HashMap::new();
    for (a, b, _) in layout.analyze().joints {
        joined.insert(a, b.part);
        joined.insert(b, a.part);
    }

    let mut out = String::new();
    let o = &mut out;
    let _ = writeln!(o, "#XTrackCAD layout exported by railplan {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(o);
    let _ = writeln!(o, "{VERSION}");
    let _ = writeln!(o, "TITLE1 {}", layout.name.replace(['\r', '\n'], " "));
    let _ = writeln!(o, "TITLE2 ");
    let _ = writeln!(o, "ROOMSIZE {} x {}", inch(layout.table.width), inch(layout.table.depth));
    let _ = writeln!(o, "SCALE {}", main_scale(layout));
    let _ = writeln!(o, "LAYERS 0 1 0 1 0 0 0 1 0 \"Main\"");
    let _ = writeln!(o, "LAYERS CURRENT 0");

    for p in &layout.parts {
        let def = layout.def_of(p);
        let t = p.transform;
        // TURNOUT index layer options position lineType scale visible x y elev angle "title"
        let _ = writeln!(
            o,
            "TURNOUT {} 0 0 0 0 {} 2 {} 0 {:.6} {}",
            index[&p.id],
            def.scale,
            point(t.pos),
            rotation(t.heading),
            title(def)
        );
        for (i, e) in layout.world_ends(p).into_iter().enumerate() {
            let at = format!("{} {:.6} {END_TAIL}", point(e.pos), xtc_angle(e.heading));
            match joined.get(&EndRef { part: p.id, end: i }) {
                Some(other) => {
                    let _ = writeln!(o, "\tT4 {} {at}", index[other]);
                }
                None => {
                    let _ = writeln!(o, "\tE4 {at}");
                }
            }
        }
        let _ = writeln!(o, "\tD 0.000000 0.000000");
        for r in &def.routes {
            let segs: Vec<String> = r.segments.iter().map(|i| (i + 1).to_string()).collect();
            let _ = writeln!(o, "\tP {} {}", quoted(&r.name), segs.join(" "));
        }
        for (seg, rev) in def.segments.iter().zip(reversed_segments(def)) {
            let _ = writeln!(o, "\t{}", segment_line(seg, rev));
        }
        let _ = writeln!(o, "\tEND$SEGS");
    }
    let _ = writeln!(o, "END$TRACKS");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};
    use crate::xtc::import_xtc;
    use catalog::Catalog;
    use geom::angle_diff;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn trix() -> Catalog {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        Catalog::load(&p).unwrap()
    }

    /// Export, import again, and check that nothing moved.
    fn assert_round_trip(name: &str, layout: &Layout) {
        let text = export_xtc(layout);
        let (back, report) = import_xtc(&text);
        assert_eq!(report.skipped_total(), 0, "{name}: {report:?}");
        assert_eq!(back.parts.len(), layout.parts.len(), "{name}");
        assert_eq!(back.analyze().joints.len(), layout.analyze().joints.len(), "{name}");
        assert!((back.table.width - layout.table.width).abs() < 0.01, "{name}");
        assert!((back.table.depth - layout.table.depth).abs() < 0.01, "{name}");
        for (p, q) in layout.parts.iter().zip(&back.parts) {
            let (a, b) = (layout.world_ends(p), back.world_ends(q));
            assert_eq!(a.len(), b.len(), "{name}");
            for (x, y) in a.iter().zip(&b) {
                assert!(x.pos.distance(y.pos) < 0.01, "{name}: end {x:?} came back at {y:?}");
                assert!(angle_diff(x.heading, y.heading) < 1e-6, "{name}: end {x:?} came back at {y:?}");
            }
            let (a, b) = (layout.world_segments(p), back.world_segments(q));
            assert_eq!(a.len(), b.len(), "{name}");
            for (s, t) in a.iter().zip(&b) {
                let same = |u: Vec2, v: Vec2| u.distance(v) < 0.01;
                assert!(
                    (same(s.start_point(), t.start_point()) && same(s.end_point(), t.end_point()))
                        || (same(s.start_point(), t.end_point()) && same(s.end_point(), t.start_point())),
                    "{name}: segment {s:?} came back as {t:?}"
                );
            }
            let (d, e) = (layout.def_of(p), back.def_of(q));
            assert_eq!((&d.system, &d.description, &d.article), (&e.system, &e.description, &e.article), "{name}");
            assert_eq!(d.scale, e.scale, "{name}");
        }
    }

    #[test]
    fn templates_survive_a_round_trip() {
        let cat = trix();
        let lookup = |k: &str| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new);
        for t in Template::ALL {
            let mut l = Layout::default();
            build(&mut l, t, lookup).unwrap();
            l.name = format!("{t:?}");
            assert_round_trip(&l.name.clone(), &l);
            let (back, _) = import_xtc(&export_xtc(&l));
            assert_eq!(back.name, l.name);
            assert!(back.analyze().is_closed(), "{t:?}");
        }
    }

    #[test]
    fn imported_examples_survive_a_round_trip() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/xtc");
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).expect("fixtures").flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "xtc") {
                continue;
            }
            let (layout, _) = import_xtc(&catalog::decode(&std::fs::read(&path).unwrap()));
            assert_round_trip(&path.display().to_string(), &layout);
            checked += 1;
        }
        assert!(checked >= 40, "{checked} fixtures");
    }

    #[test]
    fn file_has_the_expected_records() {
        let cat = trix();
        let lookup = |k: &str| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new);
        let mut l = Layout::default();
        build(&mut l, Template::OvalWithSiding, lookup).unwrap();
        let text = export_xtc(&l);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.contains(&VERSION));
        assert!(lines.contains(&"SCALE HO"));
        assert!(lines.iter().any(|l| l.starts_with("ROOMSIZE 70.866142 x 35.433071")), "180 × 90 cm");
        assert_eq!(lines.iter().filter(|l| l.starts_with("TURNOUT ")).count(), l.parts.len());
        assert_eq!(lines.iter().filter(|l| l.starts_with("\tEND$SEGS")).count(), l.parts.len());
        assert_eq!(lines.last(), Some(&"END$TRACKS"));
        // a closed circuit: every end is connected
        assert!(!lines.iter().any(|l| l.starts_with("\tE4 ")));
        assert!(text.contains("\"Trix C-Track\tLeft Turnout 188.3mm R2=437.5mm 24.3°\t62611\""));
        // the turnout's curve leaves the straight part, counter-clockwise like in the catalogue
        assert!(lines.iter().any(|l| l.starts_with("\tC 0 0.000000 -14.211787 0.648601 14.211787 155.700000 24.3")));
    }

    #[test]
    fn segments_keep_their_direction_of_travel() {
        let cat = trix();
        let right = cat.parts.iter().find(|p| p.article == "62612").unwrap();
        let rev = reversed_segments(right);
        // the diverging arc of a right turnout is travelled clockwise
        let arc = right.segments.iter().position(|s| matches!(s, Segment::Arc { .. })).unwrap();
        assert!(rev[arc]);
        assert_eq!(
            segment_line(&right.segments[arc], rev[arc]),
            "C 0 0.000000 14.211787 0.648601 -14.211787 0.000000 24.300000"
        );
    }

    #[test]
    fn quotes_in_titles_are_doubled() {
        let cat = trix();
        let mut def = cat.parts[0].clone();
        def.description = "Gerade 3\" \"spezial\"".into();
        def.id = "test/quoted".into();
        let mut l = Layout::default();
        l.add_part(&Arc::new(def.clone()), geom::Pose::IDENTITY);
        let text = export_xtc(&l);
        assert!(text.contains("\"Trix C-Track\tGerade 3\"\" \"\"spezial\"\"\t"), "{text}");
        let (back, _) = import_xtc(&text);
        assert_eq!(back.def_of(&back.parts[0]).description, def.description);
    }

    #[test]
    fn angles_convert_to_xtrackcad_convention() {
        use std::f64::consts::{FRAC_PI_2, PI};
        assert_eq!(xtc_angle(FRAC_PI_2), 0.0);
        assert_eq!(xtc_angle(0.0), 90.0);
        assert_eq!(xtc_angle(PI), 270.0);
        assert!((xtc_angle(-FRAC_PI_2) - 180.0).abs() < 1e-9);
        for k in 0..64 {
            let a = geom::wrap_angle(k as f64 * 0.37);
            assert!(angle_diff(catalog::xtc_angle_to_rad(xtc_angle(a)), a) < 1e-12);
        }
    }
}
