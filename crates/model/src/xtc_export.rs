//! Export a layout as an XTrackCAD layout file (`.xtc`), the reverse of
//! [`crate::xtc::import_xtc`].
//!
//! Turntables are written as `TURNTABLE` records (centre, radius, exits).
//! Every other placed part, flex track and traversers included, is written as a `TURNOUT` record:
//! XTrackCAD stores every library piece that way. A record carries the part's
//! segments in its local frame, its routes (`P`), and its ends in world
//! coordinates: `T4 <index>` when joined to another record, `E4` when free.
//! The file follows the format of XTrackCAD 5.2 (`VERSION 12`): lengths in
//! inches, angles in degrees clockwise from north, the record placed by
//! `x y angle` (the local frame is rotated clockwise by `angle`).

use crate::{EndRef, Layout, PartId};
use catalog::PartDef;
use catalog::xtp_write::{inch, point, quoted, reversed_segments, segment_line, xtc_angle};
use std::collections::HashMap;
use std::fmt::Write;

/// File format version written: the one of XTrackCAD 5.2 and later.
const VERSION: &str = "VERSION 12 5.2.0";

/// Trailing endpoint fields of XTrackCAD 5.2 (elevation options, offsets…), all neutral.
const END_TAIL: &str = "0 0.0 0.0 0.0 0.0 0 0 0 0.000000";

/// The `visible` field: 2 shown, 8 on a bridge; hidden track is a tunnel.
fn visible(s: crate::Structure) -> u8 {
    match s {
        crate::Structure::Ground => 2,
        crate::Structure::Tunnel => 0,
        crate::Structure::Bridge => 2 | 8,
    }
}

/// The same with the look of the track: 4 without sleepers, 16 on a roadbed of its own.
fn shown(p: &crate::PlacedPart) -> u8 {
    let bed = p.look.bed.is_some_and(|w| w > 0.0);
    visible(p.structure) | if p.look.no_ties { 4 } else { 0 } | if bed { 16 } else { 0 }
}

/// Record rotation: degrees clockwise, in [0, 360), of a transform's counter-clockwise heading.
fn rotation(heading: f64) -> f64 {
    let a = (-heading.to_degrees()).rem_euclid(360.0);
    if a >= 360.0 { 0.0 } else { a }
}

/// The record title, `manufacturer<TAB>description<TAB>part number`, as the importer splits it.
fn title(def: &PartDef) -> String {
    quoted(&format!("{}\t{}\t{}", def.system, def.description, def.article))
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

/// What the layout holds that an `.xtc` file has no place for, to tell the user. `None`: nothing.
pub fn left_out(layout: &Layout) -> Option<String> {
    let signals = layout.signals.len();
    let routes = layout.control.buttons.iter().filter(|b| !(b.on.is_empty() && b.off.is_empty())).count();
    let mut what = Vec::new();
    match signals {
        0 => {}
        1 => what.push(lang::tr!("1 signal", "1 signal").to_owned()),
        n => what.push(lang::trf!("{n} signaux", "{n} signals")),
    }
    if routes > 0 {
        what.push(lang::trf!(
            "{routes} itinéraire{0} de bouton",
            "{routes} button route{0}",
            if routes == 1 { "" } else { "s" }
        ));
    }
    (!what.is_empty()).then(|| what.join(", "))
}

/// Write the layout as the text of an `.xtc` file that XTrackCAD 5 can open.
///
/// Tunnels are written as hidden track, bridges with their flag, and fixed heights with their
/// joints. Joints are those found by [`Layout::analyze`]: joined ends are written as
/// connected (`T4`), every other end as free (`E4`). Blocks, switch motors and
/// sensors follow as `BLOCK`, `SWITCHMOTOR` and `SENSOR` records (the motor's
/// address goes in its « normal » field). Labels, dimensions, zones and lines
/// become `DRAW` records, and layers are kept. Signals are not exported.
pub fn export_xtc(layout: &Layout) -> String {
    // XTrackCAD record index of each part, in layout order.
    let index: HashMap<PartId, usize> = layout.parts.iter().enumerate().map(|(i, p)| (p.id, i + 1)).collect();
    let mut joined: HashMap<EndRef, PartId> = HashMap::new();
    let analysis = layout.analyze();
    for (a, b, _) in analysis.joints.iter().copied() {
        joined.insert(a, b.part);
        joined.insert(b, a.part);
    }
    // a fixed height belongs to the joint: written on both of its ends
    let mut fixed: HashMap<EndRef, f64> =
        layout.heights.iter().map(|h| (EndRef { part: h.part, end: h.end }, h.height)).collect();
    for (a, b, _) in &analysis.joints {
        if let Some(h) = fixed.get(a).or(fixed.get(b)).copied() {
            fixed.insert(*a, h);
            fixed.insert(*b, h);
        }
    }

    let mut out = String::new();
    let o = &mut out;
    let _ = writeln!(o, "#XTrackCAD layout exported by railplan {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(o);
    let _ = writeln!(o, "{VERSION}");
    let _ = writeln!(o, "TITLE1 {}", layout.name.replace(['\r', '\n'], " "));
    let _ = writeln!(o, "TITLE2 ");
    let room = layout.table.bounds();
    let room = if room.is_empty() { geom::Vec2::ZERO } else { room.max };
    let _ = writeln!(o, "ROOMSIZE {} x {}", inch(room.x), inch(room.y));
    let _ = writeln!(o, "SCALE {}", main_scale(layout));
    for (i, l) in layout.layers.iter().enumerate() {
        // LAYERS index visible frozen onMap colour … "name"
        let (shown, frozen) = (u8::from(l.visible), u8::from(l.locked));
        let _ = writeln!(o, "LAYERS {i} {shown} {frozen} 1 0 0 0 1 0 {}", quoted(&l.name));
    }
    let _ = writeln!(o, "LAYERS CURRENT 0");
    // XTrackCAD draws records in order: the table goes here, under the track
    let table_at = o.len();

    for p in &layout.parts {
        let def = layout.def_of(p);
        let t = p.transform;
        let ends = |o: &mut String| {
            for (i, e) in layout.world_ends(p).into_iter().enumerate() {
                let me = EndRef { part: p.id, end: i };
                let tail = match fixed.get(&me) {
                    // height (twice, as XTrackCAD does), shown, fixed, no gap
                    Some(h) => format!("1 0.0 0.0 {0} {0} 1 1 0 {0}", inch(*h)),
                    None => END_TAIL.to_owned(),
                };
                let at = format!("{} {:.6} {tail}", point(e.pos), xtc_angle(e.heading));
                match joined.get(&me) {
                    Some(other) => {
                        let _ = writeln!(o, "\tT4 {} {at}", index[other]);
                    }
                    None => {
                        let _ = writeln!(o, "\tE4 {at}");
                    }
                }
            }
        };
        if let Some(catalog::Mover::Turntable { diameter, .. }) = &def.mover {
            // TURNTABLE index layer 0 0 0 scale visible x y elev radius currentEnd
            let _ = writeln!(
                o,
                "TURNTABLE {} {} 0 0 0 {} {} {} 0 {} 0",
                index[&p.id],
                p.layer,
                def.scale,
                visible(p.structure) & 2,
                point(t.pos),
                inch(diameter / 2.0)
            );
            ends(o);
            let _ = writeln!(o, "\tEND$SEGS");
            continue;
        }
        // TURNOUT index layer options position lineType scale visible x y elev angle "title"
        let _ = writeln!(
            o,
            "TURNOUT {} {} 0 0 0 {} {} {} 0 {:.6} {}",
            index[&p.id],
            p.layer,
            def.scale,
            shown(p),
            point(t.pos),
            rotation(t.heading),
            title(def)
        );
        ends(o);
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
    // every record needs its own number: parts, then controls, then the table
    let next = write_control(o, layout, &analysis, &index);
    let next = crate::xtc_draw::write_decor(o, layout, next);
    let mut table = String::new();
    write_table(&mut table, layout, next);
    o.insert_str(table_at, &table);
    let _ = writeln!(o, "END$TRACKS");
    out
}

/// Benchwork option of XTrackCAD (`type << 24 | size << 8 | orientation`):
/// a plain rectangular batten, and an L-girder.
const BENCH_RECT: u32 = 0x0002_0600;
const BENCH_L_GIRDER: u32 = 0x0106_0A00;

/// Board outlines as table edges (`Q3`), frames as benchwork (`B3`), each a `DRAW` record.
fn write_table(o: &mut String, layout: &Layout, first_index: usize) {
    let mut index = first_index;
    let mut draw = |o: &mut String, line: String| {
        let _ = writeln!(o, "DRAW {index} 0 0 0 0 0.000000 0.000000 0 0.000000");
        let _ = writeln!(o, "\t{line}");
        let _ = writeln!(o, "\tEND$SEGS");
        index += 1;
    };
    for b in &layout.table.boards {
        let outline = b.outline();
        for i in 0..outline.len() {
            let (p, q) = (outline[i], outline[(i + 1) % outline.len()]);
            draw(o, format!("Q3 0 0.187500 {} 0 {} 0", point(p), point(q)));
        }
    }
    let width = inch(layout.table.wood.thickness);
    for m in layout.table.frame_members() {
        let option = if m.kind == crate::table::MemberKind::Girder { BENCH_L_GIRDER } else { BENCH_RECT };
        draw(o, format!("B3 16760832 {width} {} 0 {} 0 {option}", point(m.a), point(m.b)));
    }
}

/// Blocks, switch motors and sensors, numbered after the parts. Returns the next free number.
fn write_control(o: &mut String, layout: &Layout, analysis: &crate::Analysis, index: &HashMap<PartId, usize>) -> usize {
    let c = &layout.control;
    let mut next = layout.parts.len();
    let mut new_index = || {
        next += 1;
        next
    };
    for b in &c.blocks {
        let _ = writeln!(o, "BLOCK {} {} \"\"", new_index(), quoted(&b.name));
        for p in b.parts.iter().filter_map(|p| index.get(p)) {
            let _ = writeln!(o, "\tTRK {p}");
        }
        let _ = writeln!(o, "\tEND$BLOCK");
    }
    for m in &c.motors {
        let Some(t) = index.get(&m.part) else { continue };
        let name =
            if m.name.is_empty() { lang::trf!("Aiguillage {}", "Turnout {}", m.address) } else { m.name.clone() };
        let _ = writeln!(o, "SWITCHMOTOR {} {t} {} \"{}\" \"\" \"\"", new_index(), quoted(&name), m.address);
    }
    if !c.sensors.is_empty() {
        let net = crate::network::Network::build(layout, analysis);
        let scale = main_scale(layout);
        for s in &c.sensors {
            let Some(node) = net.nodes.get(&s.part) else { continue };
            if s.path >= node.paths.len() {
                continue;
            }
            let (at, _) = node.point_at(s.path, true, s.s);
            let _ = writeln!(o, "SENSOR {} 0 {scale} 1 {} {} \"\"", new_index(), point(at), quoted(&s.name));
        }
    }
    for b in &c.buttons {
        let scale = main_scale(layout);
        let _ = writeln!(
            o,
            "CONTROL {} 0 {scale} 1 {} {} {} {}",
            new_index(),
            point(b.at),
            quoted(&b.name),
            quoted(&b.on_script),
            quoted(&b.off_script)
        );
    }
    new_index()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};
    use crate::xtc::import_xtc;
    use catalog::Catalog;
    use geom::{Segment, Vec2, angle_diff};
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
        assert!(back.table.bounds().max.distance(layout.table.bounds().max) < 0.01, "{name}");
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
    fn boards_and_frames_survive_a_round_trip() {
        use crate::table::{Frame, Shape, ShapeKind, Table};
        let mut layout = Layout { table: Table::from_shape(Shape::preset(ShapeKind::U)), ..Default::default() };
        layout.table.boards[0].frame = Frame::LGirder;
        layout.table.boards[1].frame = Frame::Box;
        let text = export_xtc(&layout);
        assert!(text.contains("\tQ3 0 0.187500 0.000000 0.000000 0 "), "table edges");
        assert!(text.contains(&format!(" {BENCH_L_GIRDER}\n")), "L-girders");
        assert!(text.contains(&format!(" {BENCH_RECT}\n")), "battens");
        let (back, _) = import_xtc(&text);
        assert_eq!(back.table.boards.len(), 3);
        for (a, b) in layout.table.boards.iter().zip(&back.table.boards) {
            assert!(a.pos.distance(b.pos) < 0.01 && (a.width - b.width).abs() < 0.01, "{a:?} → {b:?}");
            assert!((a.depth - b.depth).abs() < 0.01, "{a:?} → {b:?}");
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
    fn blocks_motors_and_sensors_survive_a_round_trip() {
        let cat = trix();
        let lookup = |k: &str| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new);
        let mut l = Layout::default();
        build(&mut l, Template::OvalWithPassingLoop, lookup).unwrap();
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let b = l.control.add_block();
        l.control.block_mut(b).unwrap().name = "Gare \"Nord\"".into();
        for &p in &ids[2..6] {
            l.control.toggle_block_part(b, p);
        }
        let turnout = l.parts.iter().find(|p| l.def_of(p).routes.len() > 1).unwrap().id;
        let m = l.control.motor_mut(turnout);
        m.address = 17;
        m.name = "Entrée".into();
        l.control.add_sensor(ids[8], 0, 30.0);
        for b in &mut l.table.boards {
            b.frame = crate::table::Frame::Box;
        }
        let text = export_xtc(&l);
        // controls, table edges and frames are numbered in one sequence
        let mut numbers: Vec<&str> = text
            .lines()
            .filter(|l| ["TURNOUT ", "BLOCK ", "SWITCHMOTOR ", "SENSOR ", "DRAW "].iter().any(|k| l.starts_with(k)))
            .map(|l| l.split(' ').nth(1).unwrap())
            .collect();
        let all = numbers.len();
        assert!(all > l.parts.len() + 3);
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), all, "no number is used twice");
        assert!(text.contains("\tEND$BLOCK"));
        let (back, report) = import_xtc(&text);
        assert_eq!(report.skipped_total(), 0);
        assert_eq!(back.table.boards.len(), l.table.boards.len(), "the table comes back with the controls");
        let pos = |layout: &Layout, id: PartId| layout.parts.iter().position(|p| p.id == id).unwrap();
        let bb = &back.control.blocks[0];
        assert_eq!(bb.name, "Gare \"Nord\"");
        assert_eq!(bb.parts.iter().map(|&p| pos(&back, p)).collect::<Vec<_>>(), vec![2, 3, 4, 5]);
        let bm = &back.control.motors[0];
        assert_eq!((bm.address, bm.name.as_str(), pos(&back, bm.part)), (17, "Entrée", pos(&l, turnout)));
        let bs = &back.control.sensors[0];
        assert_eq!((bs.name.as_str(), pos(&back, bs.part)), ("Détecteur 1", 8));
        assert!((bs.s - 30.0).abs() < 3.0, "{}", bs.s);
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
        // every record is closed, the four table edges too, the way version 12 wants it
        let edges = lines.iter().filter(|l| l.starts_with("DRAW ")).count();
        assert_eq!(edges, 4);
        assert_eq!(lines.iter().filter(|l| l.starts_with("\tEND$SEGS")).count(), l.parts.len() + edges);
        assert!(!lines.contains(&"\tEND"));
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
    fn turntables_and_traversers_survive_a_round_trip() {
        let cat = trix();
        let s = Arc::new(cat.parts.iter().find(|p| p.article == "62188").unwrap().clone());
        let mut l = Layout::default();
        let tt = Arc::new(catalog::Mover::turntable(314.0, 15.0, 3, true).to_def("HO"));
        let id = l.add_part(&tt, geom::Pose::new(Vec2::new(400.0, 400.0), 0.0));
        let target = l.world_end(id, 1).unwrap();
        l.attach_part(&s, 0, target);
        let tv = Arc::new(catalog::Mover::traverser(250.0, 60.0, 3, true).to_def("HO"));
        let id = l.add_part(&tv, geom::Pose::new(Vec2::new(1200.0, 400.0), 0.3));
        let target = l.world_end(id, 4).unwrap();
        l.attach_part(&s, 0, target);
        let text = export_xtc(&l);
        assert_eq!(text.lines().filter(|l| l.starts_with("TURNTABLE ")).count(), 1);
        assert!(text.contains("TURNTABLE 1 0 0 0 0 HO 2 15.748031 15.748031 0 6.181102 0"), "{text}");
        assert_round_trip("tables", &l);
        let (back, _) = import_xtc(&text);
        assert_eq!(back.parts.iter().filter(|p| back.def_of(p).mover.is_some()).count(), 2);
        assert_eq!(back.analyze().joints.len(), 2);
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

    #[test]
    fn tunnels_bridges_and_heights_round_trip() {
        use crate::Structure;
        let mut l = Layout::default();
        let cat = trix();
        build(&mut l, Template::Oval, |k| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new))
            .unwrap();
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        l.set_structure(&ids[1..4], Structure::Tunnel);
        l.set_structure(&ids[8..11], Structure::Bridge);
        l.set_height(ids[0], 0, 0.0, None);
        l.set_height(ids[9], 0, 40.0, None);
        let (back, _) = import_xtc(&export_xtc(&l));
        for (p, q) in l.parts.iter().zip(&back.parts) {
            assert_eq!(p.structure, q.structure);
        }
        assert_eq!(back.heights.len(), 2, "one mark per joint");
        let level = |l: &Layout| {
            let e = crate::elevation::Elevations::compute(l, &crate::network::Network::build(l, &l.analyze()));
            l.parts.iter().map(|p| e.height_at(EndRef { part: p.id, end: 1 })).collect::<Vec<_>>()
        };
        for (a, b) in level(&l).iter().zip(level(&back)) {
            assert!((a - b).abs() < 0.01, "{a} came back as {b}");
        }
    }

    #[test]
    fn a_turntable_keeps_its_layer_heights_and_block() {
        let mut l = Layout::default();
        let exits = vec![0.0, 90.0, 180.0];
        let def = Arc::new(catalog::Mover::Turntable { diameter: 310.0, exits }.normalized().to_def("HO"));
        l.current_layer = l.add_layer("Dépôt");
        let id = l.add_part(&def, geom::Pose::new(Vec2::new(500.0, 400.0), 0.0));
        l.set_structure(&[id], crate::Structure::Tunnel);
        l.set_height(id, 1, 42.0, None);
        let b = l.control.add_block();
        l.control.toggle_block_part(b, id);
        let (back, _) = import_xtc(&export_xtc(&l));
        let p = &back.parts[0];
        assert_eq!((p.layer, p.structure), (l.current_layer, crate::Structure::Tunnel));
        assert_eq!(back.heights.len(), 1);
        assert!((back.heights[0].height - 42.0).abs() < 0.01);
        assert_eq!(back.control.blocks[0].parts, [p.id]);
    }

    #[test]
    fn what_the_format_cannot_hold_is_named() {
        let cat = trix();
        let mut l = Layout::default();
        let id = l.add_part(&Arc::new(cat.parts[0].clone()), geom::Pose::IDENTITY);
        l.control.add_button(Vec2::ZERO);
        assert_eq!(left_out(&l), None, "a button without a route loses nothing");
        l.toggle_signal(id, 0);
        assert_eq!(left_out(&l).as_deref(), Some("1 signal"));
        l.toggle_signal(id, 1);
        l.control.buttons[0].on.push(crate::control::Order::Signal { part: id, end: 0, closed: true });
        assert_eq!(left_out(&l).as_deref(), Some("2 signaux, 1 itinéraire de bouton"));
    }
}
