//! Import XTrackCAD layout files (`.xtc`).
//!
//! Supported: sectional parts (`TURNOUT`, which XTrackCAD uses for every
//! library piece, straights and curves included), flex track (`STRAIGHT`,
//! `CURVE`, and `CORNU`/`BZRTRK` through their stored sub-segments), the room
//! size and title. Easements (`JOINT`) are approximated by a smooth cubic between
//! their ends. Layout control objects come along: blocks (`BLOCK`), switch
//! motors (`SWITCHMOTOR`, the address taken from the first number of their
//! « normal » field or name) and sensors (`SENSOR`, put on the nearest track).
//! Turntables become railplan turntables. Drawings (`DRAW`: texts, dimensions,
//! zones, lines) become décor, on their layers, and structures become buildings of the same size.
//! Hidden track becomes tunnels; bridges and fixed heights are kept.

use crate::decor::{Layer, Shape};
use crate::network::Network;
use crate::{Layout, PartId, Table};
use catalog::{MM_PER_INCH, PartDef, PartKind, Route, segment_from_tokens, tokenize, xtc_angle_to_rad};
use geom::{Pose, Segment, Vec2, angle_diff, wrap_angle};
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// System name given to flex track pieces (grouped in the parts list).
pub const FLEX: &str = crate::FLEX_SYSTEM;

/// Cubic Hermite curve from `a` (leaving against its outward heading) to `b`
/// (arriving along its outward heading), as `n` line segments.
fn hermite(a: Pose, b: Pose, n: usize) -> Vec<Segment> {
    let l = a.pos.distance(b.pos);
    let c1 = a.pos + Vec2::from_angle(a.heading + PI) * (l / 3.0);
    let c2 = b.pos - Vec2::from_angle(b.heading) * (l / 3.0);
    let at = |t: f64| {
        let u = 1.0 - t;
        a.pos * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + b.pos * (t * t * t)
    };
    (0..n).map(|i| Segment::Line { a: at(i as f64 / n as f64), b: at((i + 1) as f64 / n as f64) }).collect()
}

/// What happened during an import.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct XtcReport {
    /// Sectional parts imported.
    pub parts: usize,
    /// Flex track pieces imported.
    pub flex: usize,
    /// Easements drawn as a smooth approximation.
    pub approximated: usize,
    /// Structures kept as buildings of the same size.
    pub buildings: usize,
    /// Track records not supported, by kind (French label → count).
    pub skipped: BTreeMap<String, usize>,
}

impl XtcReport {
    pub fn skipped_total(&self) -> usize {
        self.skipped.values().sum()
    }
}

/// XTrackCAD numbers its layers from 0 to 98.
const MAX_LAYERS: usize = 99;

fn num(t: &[String], i: usize) -> Option<f64> {
    catalog::number(t.get(i)?)
}

fn mm(x: f64, y: f64) -> Vec2 {
    Vec2::new(x * MM_PER_INCH, y * MM_PER_INCH)
}

/// `T idx x y angle …` (connected) or `E x y angle …` (free) endpoint, in world mm.
/// Files from XTrackCAD 5.2+ write `T4` / `E4` with extra trailing fields.
fn endpoint(t: &[String]) -> Option<Pose> {
    let first = match t.first()?.as_str() {
        "T" | "T4" => 2,
        "E" | "E4" => 1,
        _ => return None,
    };
    let (x, y, a) = (num(t, first)?, num(t, first + 1)?, num(t, first + 2)?);
    Some(Pose::new(mm(x, y), xtc_angle_to_rad(a)))
}

/// Height (mm) set at an endpoint, when it is a fixed one.
fn end_height(t: &[String], version: u32) -> Option<f64> {
    // after `x y angle`: option, label offset, height, then in E4/T4: height, shown, kind of height, gap
    let k = match t.first()?.as_str() {
        "T" | "T4" => 5,
        "E" | "E4" => 4,
        _ => return None,
    };
    let (kind, h) = if t[0].ends_with('4') {
        (num(t, k + 6)?, num(t, k + 3)?)
    } else if version < 7 {
        (num(t, k)?, num(t, k + 1)?)
    } else {
        (num(t, k)?, num(t, k + 3)?)
    };
    (kind as i64 & 7 == 1).then_some(h * MM_PER_INCH)
}

/// What a track runs on, from the `visible` field: 1 or 2 shown, 8 on a bridge.
fn structure_of(header: &[String]) -> crate::Structure {
    match header.get(7).and_then(|s| s.parse::<i64>().ok()) {
        Some(v) if v & 8 != 0 => crate::Structure::Bridge,
        Some(v) if v & 3 == 0 => crate::Structure::Tunnel,
        _ => crate::Structure::Ground,
    }
}

/// Sleepers and ballast, from the same field: 4 without sleepers.
fn look_of(header: &[String]) -> crate::pieces::TrackLook {
    let v = header.get(7).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    crate::pieces::TrackLook { no_ties: v & 4 != 0, ..Default::default() }
}

/// A structure as a building (or a flat area, for what trains run over or along) of the same size.
fn building(header: &[String], body: &[Vec<String>]) -> Option<(Shape, crate::buildings::Drawing)> {
    let ti = (8..header.len()).find(|&i| catalog::number(&header[i]).is_none())?;
    let place = Pose::new(mm(num(header, 8)?, num(header, 9)?), wrap_angle(-num(header, ti - 1)?.to_radians()));
    let b = catalog::structures::footprint(body)?;
    let [_, name, _] = catalog::structures::split_title(&header[ti]);
    let drawing = crate::buildings::Drawing {
        title: header[ti].clone(),
        scale: header.get(6).cloned().unwrap_or_default(),
        strokes: crate::buildings::strokes(body),
    };
    let block = Shape::Rect {
        center: place.apply(b.center()),
        w: b.size().x,
        h: b.size().y,
        angle: place.heading,
        preset: crate::decor::Preset::for_structure(&name),
        label: name,
    };
    Some((block, drawing))
}

fn approx_same(a: &PartDef, b: &PartDef) -> bool {
    let close = |p: Vec2, q: Vec2| p.distance(q) < 0.01;
    a.ends.len() == b.ends.len()
        && a.segments.len() == b.segments.len()
        && a.ends.iter().zip(&b.ends).all(|(x, y)| close(x.pos, y.pos) && angle_diff(x.heading, y.heading) < 1e-4)
        && a.segments
            .iter()
            .zip(&b.segments)
            .all(|(x, y)| close(x.start_point(), y.start_point()) && close(x.end_point(), y.end_point()))
}

struct Importer {
    layout: Layout,
    report: XtcReport,
    defs_by_title: BTreeMap<String, Vec<Arc<PartDef>>>,
}

impl Importer {
    /// Reuse an identical definition already seen, so the parts list groups them.
    fn intern(&mut self, mut def: PartDef) -> Arc<PartDef> {
        let same = self.defs_by_title.entry(def.id.clone()).or_default();
        if let Some(d) = same.iter().find(|d| approx_same(d, &def)) {
            return d.clone();
        }
        if !same.is_empty() {
            def.id = format!("{}#{}", def.id, same.len() + 1);
        }
        let d = Arc::new(def);
        same.push(d.clone());
        d
    }

    fn turnout(&mut self, header: &[String], body: &[Vec<String>]) -> Option<()> {
        // TURNOUT index layer options position lineType scale visible x y elev angle "title"
        let scale = header.get(6)?.clone();
        let orig = mm(num(header, 8)?, num(header, 9)?);
        // v9+: … x y elev angle "title"; older files may omit elev. The title is the first
        // non-numeric token after the position, and the angle the one just before it.
        let ti = (10..header.len()).find(|&i| catalog::number(&header[i]).is_none()).unwrap_or(header.len());
        let angle = num(header, ti - 1)?;
        let title = header.get(ti).cloned().unwrap_or_default();
        let place = Pose::new(orig, wrap_angle(-angle.to_radians()));

        let mut segments = Vec::new();
        let mut ends = Vec::new();
        let mut routes = Vec::new();
        for t in body {
            if let Some(s) = segment_from_tokens(t) {
                segments.push(s);
            } else if let Some(e) = endpoint(t) {
                ends.push(Pose::new(place.inverse_apply(e.pos), wrap_angle(e.heading - place.heading)));
            } else if t.first().is_some_and(|k| k == "P") {
                let idx: Vec<usize> = t
                    .iter()
                    .skip(2)
                    .filter_map(|s| s.parse::<usize>().ok())
                    .filter(|&k| k > 0 && k <= 4096)
                    .map(|k| k - 1)
                    .collect();
                routes.push(Route { name: t.get(1).cloned().unwrap_or_default(), segments: idx });
            }
        }
        if segments.is_empty() || ends.is_empty() {
            return None;
        }
        routes.iter_mut().for_each(|r| r.segments.retain(|&i| i < segments.len()));
        routes.retain(|r| !r.segments.is_empty());
        if routes.is_empty() {
            routes.push(Route {
                name: lang::tr!("Normal", "Normal", "Normal").into(),
                segments: (0..segments.len()).collect(),
            });
        }
        let mut fields = title.split('\t').map(str::trim);
        let system = fields.next().unwrap_or_default().to_owned();
        let description = fields.next().unwrap_or_default().to_owned();
        let article = fields.next().unwrap_or_default().to_owned();
        // a traverser written by railplan: rebuilt from its exits
        if system == catalog::TRAVERSER_SYSTEM
            && let Some(m) = traverser_from_ends(&ends)
        {
            let def = self.intern(m.to_def(&scale));
            self.layout.add_part(&def, place);
            self.report.parts += 1;
            return Some(());
        }
        let kind = catalog::classify(ends.len(), &segments);
        let id = if article.is_empty() { format!("{system}/{description}") } else { format!("{system}/{article}") };
        let def = self.intern(PartDef {
            id,
            scale,
            system,
            description,
            article,
            category: "Import XTrackCAD".into(),
            kind,
            segments,
            routes,
            ends,
            mover: None,
        });
        self.layout.add_part(&def, place);
        self.report.parts += 1;
        Some(())
    }

    /// `TURNTABLE index layer 0 0 0 scale visible x y elev radius currentEnd`, then its exits.
    fn turntable(&mut self, header: &[String], body: &[Vec<String>]) -> Option<()> {
        let scale = header.get(6)?.clone();
        let center = mm(num(header, 8)?, num(header, 9)?);
        let radius = num(header, 11)? * MM_PER_INCH;
        let exits: Vec<f64> = body.iter().filter_map(|t| endpoint(t)).map(|e| e.heading.to_degrees()).collect();
        if radius < 1.0 || exits.is_empty() {
            return None;
        }
        let mover = catalog::Mover::Turntable { diameter: 2.0 * radius, exits }.normalized();
        let def = self.intern(mover.to_def(&scale));
        self.layout.add_part(&def, Pose::new(center, 0.0));
        self.report.parts += 1;
        Some(())
    }

    fn flex(&mut self, scale: &str, local: Segment, description: String, kind: PartKind, place: Pose) {
        let ends = match local {
            Segment::Line { b, .. } => vec![Pose::new(Vec2::ZERO, PI), Pose::new(b, 0.0)],
            Segment::Arc { sweep, .. } => vec![Pose::new(Vec2::ZERO, PI), Pose::new(local.end_point(), sweep)],
        };
        let def = self.intern(PartDef {
            id: lang::trf!("Voie flexible/{description}", "Flexible track/{description}", "Flexgleis/{description}"),
            scale: scale.to_owned(),
            system: FLEX.into(),
            description,
            article: String::new(),
            category: "Import XTrackCAD".into(),
            kind,
            segments: vec![local],
            routes: vec![Route { name: lang::tr!("Normal", "Normal", "Normal").into(), segments: vec![0] }],
            ends,
            mover: None,
        });
        self.layout.add_part(&def, place);
        self.report.flex += 1;
    }

    /// Flex track given in world coordinates between two world ends.
    fn flex_world(&mut self, scale: &str, world: &[Segment], e0: Pose, e1: Pose, description: String) {
        let place = Pose::new(e0.pos, wrap_angle(e0.heading - PI));
        let inv = place.inverse();
        let segments: Vec<Segment> = world.iter().map(|s| s.transformed(&inv)).collect();
        let ends = vec![Pose::new(Vec2::ZERO, PI), inv.apply_pose(e1)];
        let kind = catalog::classify(2, &segments);
        let def = self.intern(PartDef {
            id: lang::trf!("Voie flexible/{description}", "Flexible track/{description}", "Flexgleis/{description}"),
            scale: scale.to_owned(),
            system: FLEX.into(),
            description,
            article: String::new(),
            category: "Import XTrackCAD".into(),
            kind,
            routes: vec![Route {
                name: lang::tr!("Normal", "Normal", "Normal").into(),
                segments: (0..segments.len()).collect(),
            }],
            segments,
            ends,
            mover: None,
        });
        self.layout.add_part(&def, place);
        self.report.flex += 1;
    }

    /// Cornu / Bézier track: XTrackCAD stores its exact arcs and lines as sub-segments.
    fn subsegs(&mut self, header: &[String], body: &[Vec<String>]) -> Option<()> {
        let scale = header.get(6)?.clone();
        let ends: Vec<Pose> = body.iter().filter_map(|t| endpoint(t)).collect();
        let [e0, e1] = ends[..] else { return None };
        let world: Vec<Segment> = body.iter().filter_map(|t| segment_from_tokens(t)).collect();
        if world.is_empty() {
            return self.joint(header, body);
        }
        let len: f64 = world.iter().map(Segment::length).sum();
        self.flex_world(
            &scale,
            &world,
            e0,
            e1,
            lang::trf!("Courbe libre {len:.1}mm", "Single curve {len:.1}mm", "Freier Bogen {len:.1}mm"),
        );
        Some(())
    }

    /// Easement (spiral transition): approximated by a smooth cubic between its two ends,
    /// leaving and arriving along the end headings.
    fn joint(&mut self, header: &[String], body: &[Vec<String>]) -> Option<()> {
        let scale = header.get(6)?.clone();
        let ends: Vec<Pose> = body.iter().filter_map(|t| endpoint(t)).collect();
        let [e0, e1] = ends[..] else { return None };
        let world = hermite(e0, e1, 24);
        let len: f64 = world.iter().map(Segment::length).sum();
        self.flex_world(
            &scale,
            &world,
            e0,
            e1,
            lang::trf!("Transition {len:.1}mm", "Transition {len:.1}mm", "Übergangsbogen {len:.1}mm"),
        );
        self.report.approximated += 1;
        Some(())
    }

    fn straight(&mut self, header: &[String], body: &[Vec<String>]) -> Option<()> {
        let scale = header.get(6)?.clone();
        let ends: Vec<Pose> = body.iter().filter_map(|t| endpoint(t)).collect();
        let [a, b] = ends[..] else { return None };
        let len = a.pos.distance(b.pos);
        if len < 0.01 {
            return None;
        }
        let local = Segment::Line { a: Vec2::ZERO, b: Vec2::new(len, 0.0) };
        let place = Pose::new(a.pos, (b.pos - a.pos).angle());
        self.flex(
            &scale,
            local,
            lang::trf!("Droite {len:.1}mm", "Straight {len:.1}mm", "Gerade {len:.1}mm"),
            PartKind::Straight,
            place,
        );
        Some(())
    }

    fn curve(&mut self, header: &[String], body: &[Vec<String>]) -> Option<()> {
        // CURVE index layer options 0 0 scale visible cx cy elev radius …
        let scale = header.get(6)?.clone();
        let center = mm(num(header, 8)?, num(header, 9)?);
        let ends: Vec<Pose> = body.iter().filter_map(|t| endpoint(t)).collect();
        let [e0, e1] = ends[..] else { return None };
        // Walk counter-clockwise from `a` to `b`.
        let ccw_from_e0 = angle_diff(e0.heading + PI, (e0.pos - center).angle() + FRAC_PI_2) < FRAC_PI_2;
        let (a, b) = if ccw_from_e0 { (e0, e1) } else { (e1, e0) };
        let radius = (a.pos.distance(center) + b.pos.distance(center)) / 2.0;
        let sweep = ((b.pos - center).angle() - (a.pos - center).angle()).rem_euclid(TAU);
        if radius < 1.0 || sweep < 1e-6 {
            return None;
        }
        let local = Segment::Arc { center: Vec2::new(0.0, radius), radius, start: -FRAC_PI_2, sweep };
        let place = Pose::mating_transform(Pose::new(Vec2::ZERO, PI), a.reversed());
        let desc = lang::trf!(
            "Courbe R={radius:.1}mm {:.1}°",
            "Curve R={radius:.1}mm {:.1}°",
            "Bogen R={radius:.1}mm {0:.1}°",
            sweep.to_degrees()
        );
        self.flex(&scale, local, desc, PartKind::Curve, place);
        Some(())
    }
}

/// Traverser exits (local frame): facing left (π) or right (0), on two lines across x.
fn traverser_from_ends(ends: &[Pose]) -> Option<catalog::Mover> {
    let (mut left, mut right, mut half) = (Vec::new(), Vec::new(), 0.0f64);
    for e in ends {
        if angle_diff(e.heading, PI) < 1e-6 {
            left.push(e.pos.y);
        } else if angle_diff(e.heading, 0.0) < 1e-6 {
            right.push(e.pos.y);
        } else {
            return None;
        }
        half = half.max(e.pos.x.abs());
    }
    let m = catalog::Mover::Traverser { length: 2.0 * half, left, right }.normalized();
    // only if it really is one: exits back where they were
    let same = m.exits().len() == ends.len() && m.exits().iter().zip(ends).all(|(a, b)| a.pos.distance(b.pos) < 0.05);
    same.then_some(m)
}

/// Import the text of an `.xtc` file.
pub fn import_xtc(text: &str) -> (Layout, XtcReport) {
    let mut imp = Importer { layout: Layout::default(), report: XtcReport::default(), defs_by_title: BTreeMap::new() };
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut table_set = false;
    let mut edges: Vec<(Vec2, Vec2)> = Vec::new();
    let pt = |t: &[String], i: usize, j: usize| Some(Vec2::new(num(t, i)? * MM_PER_INCH, num(t, j)? * MM_PER_INCH));

    // parts made from each track record, by XTrackCAD index
    let mut by_index: BTreeMap<u32, Vec<PartId>> = BTreeMap::new();
    let mut blocks: Vec<(String, Vec<u32>)> = Vec::new();
    let mut motors: Vec<(u32, String, String)> = Vec::new();
    let mut sensors: Vec<(Vec2, String)> = Vec::new();
    // buildings, by their place in what is drawn
    let mut buildings: Vec<(usize, crate::buildings::Drawing)> = Vec::new();
    let mut drawn: Vec<(Shape, usize, crate::decor::Style)> = Vec::new();
    let mut layers: BTreeMap<usize, Layer> = BTreeMap::new();
    let mut version = 12;
    // fixed heights: the part, the place of the end, the height
    let mut heights: Vec<(PartId, Vec2, f64)> = Vec::new();
    let layer_of = |h: &[String]| h.get(2).and_then(|s| s.parse().ok()).filter(|l| *l < MAX_LAYERS).unwrap_or(0);
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if line.starts_with([' ', '\t']) || line.trim().is_empty() {
            continue;
        }
        let header = tokenize(line);
        let mut body = Vec::new();
        while i < lines.len() && lines[i].starts_with([' ', '\t']) {
            let t = lines[i].trim();
            i += 1;
            if t == "END" || t == "END$SEGS" {
                break;
            }
            body.push(tokenize(t));
        }
        let kind = header.first().map(String::as_str).unwrap_or("");
        match kind {
            "VERSION" => version = header.get(1).and_then(|s| s.parse().ok()).unwrap_or(version),
            "TITLE1" => {
                let name = line.trim_start_matches("TITLE1").trim();
                if !name.is_empty() {
                    imp.layout.name = name.to_owned();
                }
            }
            "ROOMSIZE" if !table_set => {
                // ROOMSIZE w x h
                if let (Some(w), Some(h)) = (num(&header, 1), num(&header, 3)) {
                    imp.layout.table = Table::rect(w * MM_PER_INCH, h * MM_PER_INCH);
                    table_set = true;
                }
            }
            "TURNOUT" | "TURNTABLE" | "STRAIGHT" | "CURVE" | "JOINT" | "CORNU" | "BZRTRK" => {
                let before = imp.layout.parts.len();
                let ok = match kind {
                    "TURNOUT" => imp.turnout(&header, &body),
                    "TURNTABLE" => imp.turntable(&header, &body),
                    "STRAIGHT" => imp.straight(&header, &body),
                    "CURVE" => imp.curve(&header, &body),
                    "JOINT" => imp.joint(&header, &body),
                    _ => imp.subsegs(&header, &body),
                };
                if ok.is_none() {
                    let what = match kind {
                        "TURNTABLE" => lang::tr!(
                            "plaques tournantes illisibles",
                            "unreadable turntables",
                            "unlesbare Drehscheiben"
                        ),
                        _ => lang::tr!("pièces illisibles", "unreadable pieces", "unlesbare Teile"),
                    };
                    *imp.report.skipped.entry(what.into()).or_default() += 1;
                }
                let layer = layer_of(&header);
                let (structure, look) = (structure_of(&header), look_of(&header));
                for p in &mut imp.layout.parts[before..] {
                    (p.layer, p.structure, p.look) = (layer, structure, look);
                    let marks = body.iter().filter_map(|t| Some((p.id, endpoint(t)?.pos, end_height(t, version)?)));
                    heights.extend(marks);
                }
                if let Some(idx) = header.get(1).and_then(|s| s.parse::<u32>().ok()) {
                    by_index.entry(idx).or_default().extend(imp.layout.parts[before..].iter().map(|p| p.id));
                }
            }
            // BLOCK index "name" "script", then TRK index lines
            "BLOCK" => {
                let tracks = body
                    .iter()
                    .filter(|t| t.first().is_some_and(|k| k == "TRK"))
                    .filter_map(|t| t.get(1)?.parse().ok())
                    .collect();
                blocks.push((header.get(2).cloned().unwrap_or_default(), tracks));
            }
            // SWITCHMOTOR index turnout "name" "normal" "reverse" "pointsense"
            "SWITCHMOTOR" => {
                if let Some(t) = header.get(2).and_then(|s| s.parse().ok()) {
                    let name = header.get(3).cloned().unwrap_or_default();
                    motors.push((t, name, header.get(4).cloned().unwrap_or_default()));
                }
            }
            // SENSOR index layer scale visible x y "name" "script"
            "SENSOR" if header.len() >= 8 => {
                let n = header.len();
                if let (Some(x), Some(y)) = (num(&header, n - 4), num(&header, n - 3)) {
                    sensors.push((mm(x, y), header[n - 2].clone()));
                }
            }
            // CONTROL index layer scale visible x y "name" "script on" "script off"
            "CONTROL" if header.len() >= 10 => {
                let n = header.len();
                if let (Some(x), Some(y)) = (num(&header, n - 5), num(&header, n - 4)) {
                    let id = imp.layout.control.add_button(mm(x, y));
                    let b = imp.layout.control.button_mut(id).unwrap();
                    if !header[n - 3].is_empty() {
                        b.name = header[n - 3].clone();
                    }
                    (b.on_script, b.off_script) = (header[n - 2].clone(), header[n - 1].clone());
                }
            }
            "TABLEEDGE" => {
                // TABLEEDGE index layer options ... x1 y1 x2 y2
                if let (Some(a), Some(b)) = (pt(&header, 6, 7), pt(&header, 8, 9)) {
                    edges.push((a, b));
                }
            }
            "DRAW" => {
                let d = crate::xtc_draw::read_draw(&header, &body);
                edges.extend(d.edges);
                let layer = layer_of(&header);
                drawn.extend(d.shapes.into_iter().map(|s| (s, layer, d.style)));
            }
            "BZRLIN" => {
                if let Some((s, style)) = crate::xtc_draw::read_bezier(&header) {
                    let layer = layer_of(&header);
                    // the next curve of the same line
                    let joins = match (&s, drawn.last_mut()) {
                        (
                            Shape::Line { pts, width, color },
                            Some((Shape::Line { pts: p, width: w, color: c }, l, t)),
                        ) if (&*w, &*c, *l, *t) == (width, color, layer, style)
                            && p.last().is_some_and(|e| e.distance(pts[0]) < 0.01) =>
                        {
                            p.extend(&pts[1..]);
                            true
                        }
                        _ => false,
                    };
                    if !joins {
                        drawn.push((s, layer, style));
                    }
                }
            }
            "STRUCTURE" => {
                if let Some((s, b)) = building(&header, &body) {
                    buildings.push((drawn.len(), b));
                    drawn.push((s, layer_of(&header), Default::default()));
                    imp.report.buildings += 1;
                }
            }
            // TEXT index layer 0 0 0 x y angle "text" size, in older files: the `Z` of a drawing
            "TEXT" if header.len() > 10 => {
                let z = ["Z", "0", &header[6], &header[7], &header[8], "0", &header[10], &header[9]];
                let d = crate::xtc_draw::read_draw(&[], &[z.map(str::to_owned).to_vec()]);
                let layer = layer_of(&header);
                drawn.extend(d.shapes.into_iter().map(|s| (s, layer, d.style)));
            }
            // LAYERS index visible frozen onMap colour … "name"
            "LAYERS" if header.len() > 5 => {
                if let Some(i) = header[1].parse::<usize>().ok().filter(|i| *i < MAX_LAYERS) {
                    let name = header.last().cloned().unwrap_or_default();
                    layers.insert(i, Layer { name, visible: header[2] != "0", locked: header[3] == "1" });
                }
            }
            _ => {}
        }
    }
    let boards = crate::table::boards_from_edges(&edges, 0.3);
    if !boards.is_empty() {
        imp.layout.table = Table { boards, shape: None, wood: Default::default() };
    }

    let mut layout = imp.layout;
    let mut buildings = buildings.into_iter().peekable();
    for (i, (shape, layer, style)) in drawn.into_iter().enumerate() {
        let id = layout.add_styled(shape, layer, style);
        if let Some((_, b)) = buildings.next_if(|b| b.0 == i) {
            layout.decor_mut(id).unwrap().drawing = Some(b);
        }
    }
    let mut marked: Vec<Vec2> = Vec::new();
    for (id, at, height) in heights {
        // both records of a joint give its height: once is enough
        if marked.iter().any(|p| p.distance(at) < 0.5) {
            continue;
        }
        let ends = layout.part(id).map(|p| layout.world_ends(p)).unwrap_or_default();
        if let Some(end) = ends.iter().position(|e| e.pos.distance(at) < 0.5) {
            layout.heights.push(crate::elevation::HeightMark { part: id, end, height });
            marked.push(at);
        }
    }
    let used = layout.parts.iter().map(|p| p.layer).chain(layout.decor.iter().map(|d| d.layer));
    let count = used.chain(layers.keys().copied()).max().unwrap_or(0) + 1;
    if !layers.is_empty() || count > 1 {
        layout.layers = (0..count)
            .map(|i| {
                let mut l = layers.remove(&i).unwrap_or_else(|| Layer::new(""));
                if l.name.trim().is_empty() {
                    l.name = lang::trf!("Calque {}", "Layer {}", "Ebene {0}", i + 1);
                }
                l
            })
            .collect();
    }
    let parts_of = |i: &u32| by_index.get(i).cloned().unwrap_or_default();
    for (name, tracks) in blocks {
        let id = layout.control.add_block();
        let b = layout.control.block_mut(id).unwrap();
        if !name.trim().is_empty() {
            b.name = name;
        }
        b.parts = tracks.iter().flat_map(parts_of).collect();
    }
    for (turnout, name, normal) in motors {
        let Some(&part) = parts_of(&turnout).first() else { continue };
        let number = |s: &str| {
            let d: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
            d.parse::<u32>().ok()
        };
        let address = number(&normal).or_else(|| number(&name));
        let m = layout.control.motor_mut(part);
        m.name = name;
        if let Some(a) = address {
            m.address = a;
        }
    }
    if !sensors.is_empty() {
        let net = Network::build(&layout, &layout.analyze());
        for (at, name) in sensors {
            if let Some((step, s)) = net.locate(at, 30.0) {
                let id = layout.control.add_sensor(step.part, step.path, s);
                if !name.trim().is_empty() {
                    layout.control.sensors.iter_mut().find(|x| x.id == id).unwrap().name = name;
                }
            }
        }
    }
    (layout, imp.report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn track_with_numbers_that_are_none_is_left_out() {
        let file = |x: &str| {
            format!(
                "VERSION 12\nTURNOUT 1 0 0 0 0 HO 1 {x} 1 0 0 \"T\tS\t1\"\n\tE 1 1 270 0 0\n\tE 5 1 90 0 0\n\
                 \tS 0 0 0 0 4 0\n\tEND\n"
            )
        };
        assert_eq!(import_xtc(&file("1")).0.parts.len(), 1);
        for bad in ["nan", "inf", "-inf"] {
            let (l, report) = import_xtc(&file(bad));
            assert!(l.parts.is_empty(), "{bad}");
            assert_eq!(report.skipped_total(), 1, "{bad}: and said so");
        }
    }

    fn fixtures() -> Vec<(String, String)> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/xtc");
        let mut v: Vec<_> = std::fs::read_dir(&dir)
            .expect("fixtures")
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "xtc"))
            .map(|p| {
                (p.file_name().unwrap().to_string_lossy().into_owned(), catalog::decode(&std::fs::read(&p).unwrap()))
            })
            .collect();
        v.sort();
        v
    }

    /// Free ends (`E` lines) declared in the imported track records of a file.
    fn declared_free_ends(text: &str) -> usize {
        let mut n = 0;
        let mut inside = false;
        for l in text.lines() {
            if !l.starts_with([' ', '\t']) {
                inside = ["TURNOUT", "STRAIGHT", "CURVE", "JOINT", "CORNU", "BZRTRK", "TURNTABLE"]
                    .iter()
                    .any(|k| l.starts_with(k));
            } else if inside && (l.trim_start().starts_with("E ") || l.trim_start().starts_with("E4 ")) {
                n += 1;
            }
        }
        n
    }

    #[test]
    fn imports_every_example_without_losing_joints() {
        let files = fixtures();
        assert!(files.len() >= 40, "{} fixtures", files.len());
        let mut fully_checked = 0;
        for (name, text) in &files {
            let (layout, report) = import_xtc(text);
            assert_eq!(report.skipped.get("pièces illisibles"), None, "{name}");
            let a = layout.analyze();
            // (files with turntables used to be skipped here; some have other, older
            // approximations, and their turntables are checked on their own below)
            let has_turntable = text.lines().any(|l| l.starts_with("TURNTABLE"));
            if report.skipped_total() == 0 && report.parts + report.flex > 0 && !has_turntable {
                // Every joint XTrackCAD recorded is found again: either exact, or reported
                // as an imperfect joint when the file itself has a gap (XTrackCAD tolerates them).
                let unexplained = a.open.iter().filter(|(e, _)| !a.gaps.iter().any(|g| g.a == *e || g.b == *e)).count();
                let declared = declared_free_ends(text);
                assert!(unexplained <= declared, "{name}: {unexplained} open ends, {declared} free in the file");
                assert!(a.open.len() >= declared, "{name}");
                fully_checked += 1;
            }
        }
        assert!(fully_checked >= 10, "only {fully_checked} files fully checked");
    }

    #[test]
    fn marklin_example_matches_its_parts() {
        let (name, text) =
            fixtures().into_iter().find(|(n, _)| n.starts_with("2oval8_mrklnhomde")).expect("Märklin example");
        let (layout, report) = import_xtc(&text);
        let turnouts = text.lines().filter(|l| l.starts_with("TURNOUT")).count();
        assert_eq!(report.parts, turnouts, "{name}");
        assert!(layout.table.size().x > 1000.0);
        let a = layout.analyze();
        // the file has 10 connections with 1.5–5.3 mm play; they show up as imperfect joints
        assert_eq!(a.gaps.len(), 10);
        assert!(a.gaps.iter().all(|g| g.distance < 6.0 && g.angle < 1e-6));
        // identical library pieces are grouped in the parts list
        assert!(a.bom.len() < report.parts);
    }

    fn turntable_links(text: &str) -> usize {
        let mut inside = false;
        let mut n = 0;
        for l in text.lines() {
            if !l.starts_with([' ', '\t']) {
                inside = l.starts_with("TURNTABLE");
            } else if inside && matches!(l.split_whitespace().next(), Some("T" | "T4")) {
                n += 1;
            }
        }
        n
    }

    #[test]
    fn easements_and_cornu_are_imported_and_connected() {
        let (_, text) = fixtures().into_iter().find(|(n, _)| n == "cascade.xtc").expect("cascade");
        let (layout, report) = import_xtc(&text);
        assert!(report.approximated > 50, "{report:?}");
        let a = layout.analyze();
        let free = a.open.iter().filter(|(e, _)| !a.gaps.iter().any(|g| g.a == *e || g.b == *e)).count();
        // free in the file (the turntable's tracks are joined to it)
        let bound = declared_free_ends(&text);
        assert!(free <= bound, "{free} free ends, at most {bound} expected");
    }

    #[test]
    fn turntables_are_imported_with_their_tracks_joined() {
        let mut checked = 0;
        for (name, text) in fixtures() {
            let tables = text.lines().filter(|l| l.starts_with("TURNTABLE")).count();
            if tables == 0 {
                continue;
            }
            let (layout, report) = import_xtc(&text);
            assert_eq!(report.skipped_total(), 0, "{name}: {report:?}");
            let ids: Vec<_> = layout.parts.iter().filter(|p| layout.def_of(p).mover.is_some()).map(|p| p.id).collect();
            assert_eq!(ids.len(), tables, "{name}");
            let a = layout.analyze();
            let linked = a.joints.iter().filter(|(x, y, _)| ids.contains(&x.part) || ids.contains(&y.part)).count();
            let near = a.gaps.iter().filter(|g| ids.contains(&g.a.part) || ids.contains(&g.b.part)).count();
            assert!(linked + near >= turntable_links(&text) * 9 / 10, "{name}: {linked} + {near} joined");
            checked += 1;
        }
        assert!(checked >= 5, "{checked} files with turntables");
    }

    #[test]
    fn flex_curve_follows_its_endpoints() {
        let text = "VERSION 12 5.2.0\nCURVE 1 0 0 0 0 HO 2 0.0 0.0 0 10.0 0 0 0\n\tE 10.0 0.0 180.0\n\tE 0.0 10.0 270.0\n\tEND\n";
        let (layout, report) = import_xtc(text);
        assert_eq!(report.flex, 1);
        let p = &layout.parts[0];
        let ends = layout.world_ends(p);
        let want = [mm(10.0, 0.0), mm(0.0, 10.0)];
        for w in want {
            assert!(ends.iter().any(|e| e.pos.distance(w) < 1e-6), "{ends:?}");
        }
        let def = layout.def_of(p);
        assert!((def.length() - 254.0 * FRAC_PI_2).abs() < 1e-6, "quarter circle of R=254mm");
    }

    #[test]
    fn the_examples_are_read_whole() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/examples");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
            if e.extension().is_some_and(|x| x == "xtc") {
                let (l, r) = import_xtc(&catalog::decode(&std::fs::read(&e).unwrap()));
                assert!(l.parts.len() > 15 && r.skipped_total() == 0, "{e:?}");
                n += 1;
            }
        }
        assert_eq!(n, 19);
    }
}
