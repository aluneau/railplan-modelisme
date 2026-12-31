//! Track that no shop sells: curves shaped with handles, turnouts built into
//! flexible track, and whole layouts taken to another scale.

use crate::decor::Shape;
use crate::elevation::HeightMark;
use crate::flex::{self, flex_part};
use crate::{EndRef, FLEX_SYSTEM, Layout, PartId, PlacedPart, Signal};
use catalog::{Mover, PartDef, Route};
use geom::{Pose, Segment, Vec2, angle_diff, wrap_angle};
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

pub const HANDLAID_SYSTEM: &str = "Voie faite main";

/// Shorter pieces than this are not worth cutting (mm).
const SCRAP: f64 = 20.0;

// ------------------------------------------------------------------ track as lengths and curvatures

/// A stretch of constant curvature: length (mm), and 1/radius, positive when turning left.
type Bend = (f64, f64);

/// World segments walked from `start`, as bends.
fn bends(world: &[Segment], start: Vec2) -> Vec<Bend> {
    let mut at = start;
    world
        .iter()
        .map(|s| {
            let forward = s.start_point().distance(at) <= s.end_point().distance(at);
            at = if forward { s.end_point() } else { s.start_point() };
            let k = match s {
                Segment::Line { .. } => 0.0,
                Segment::Arc { radius, .. } => (if forward { 1.0 } else { -1.0 }) / radius,
            };
            (s.length(), k)
        })
        .collect()
}

/// Lay bends from `from` (position and direction of travel). Returns the end the same way.
fn trace(from: Pose, bends: &[Bend]) -> (Vec<Segment>, Pose) {
    let mut at = from;
    let mut out = Vec::new();
    for &(len, k) in bends {
        if len < 1e-6 {
            continue;
        }
        let dir = Vec2::from_angle(at.heading);
        if k.abs() < 1e-9 {
            let b = at.pos + dir * len;
            out.push(Segment::Line { a: at.pos, b });
            at.pos = b;
            continue;
        }
        let center = at.pos + dir.perp() * (1.0 / k);
        let (radius, sweep) = (1.0 / k.abs(), len * k.abs());
        let a = (at.pos - center).angle();
        // arcs are kept counter-clockwise
        out.push(Segment::Arc { center, radius, start: wrap_angle(if k > 0.0 { a } else { a - sweep }), sweep });
        at = Pose::new(
            center + Vec2::from_angle(a + sweep * k.signum()) * radius,
            wrap_angle(at.heading + sweep * k.signum()),
        );
    }
    (out, at)
}

fn slice(bends: &[Bend], from: f64, to: f64) -> Vec<Bend> {
    let mut s = 0.0;
    let mut out = Vec::new();
    for &(len, k) in bends {
        let (a, b) = (from.max(s), to.min(s + len));
        if b - a > 1e-6 {
            out.push((b - a, k));
        }
        s += len;
    }
    out
}

// ------------------------------------------------------------------ Bézier curves

/// Track along a cubic Bézier curve, as short tangent arcs.
pub fn bezier(p: [Vec2; 4]) -> Option<Vec<Segment>> {
    let at = |t: f64| {
        let u = 1.0 - t;
        let pos = p[0] * (u * u * u) + p[1] * (3.0 * u * u * t) + p[2] * (3.0 * u * t * t) + p[3] * (t * t * t);
        let d = (p[1] - p[0]) * (u * u) + (p[2] - p[1]) * (2.0 * u * t) + (p[3] - p[2]) * (t * t);
        (pos, d)
    };
    let around: f64 = p.windows(2).map(|w| w[0].distance(w[1])).sum();
    let n = ((around / 40.0).ceil() as usize).clamp(6, 80);
    let mut out = Vec::new();
    let pose = |t: f64| {
        let (pos, d) = at(t);
        (d.length() > 1e-6).then(|| Pose::new(pos, d.angle()))
    };
    let mut prev = pose(0.0)?;
    for k in 1..=n {
        let next = pose(k as f64 / n as f64)?;
        // a cusp cannot be laid
        if angle_diff(next.heading, prev.heading).abs() > 1.2 {
            return None;
        }
        out.extend(flex::biarc(prev, next.reversed())?);
        prev = next;
    }
    Some(out)
}

/// The handles of the Bézier curve closest to a piece of flexible track. `None` when it turns too far
/// for one curve, or is not flexible track.
pub fn handles(layout: &Layout, id: PartId) -> Option<[Vec2; 4]> {
    let p = layout.part(id)?;
    let def = layout.def_of(p);
    if def.system != FLEX_SYSTEM || def.ends.len() != 2 {
        return None;
    }
    let (e0, e1) = (layout.world_end(id, 0)?, layout.world_end(id, 1)?);
    let track = bends(&layout.world_segments(p), e0.pos);
    let turn: f64 = track.iter().map(|(l, k)| (l * k).abs()).sum();
    if turn > 1.2 * PI {
        return None;
    }
    let len: f64 = track.iter().map(|b| b.0).sum();
    let (t0, t1) = (Vec2::from_angle(e0.heading + PI), Vec2::from_angle(e1.heading + PI));
    let curve = |a: f64, b: f64| [e0.pos, e0.pos + t0 * a, e1.pos + t1 * b, e1.pos];
    let samples: Vec<Vec2> =
        (1..12).map(|k| trace(e0.reversed(), &slice(&track, 0.0, len * f64::from(k) / 12.0)).1.pos).collect();
    let miss = |a: f64, b: f64| {
        let [p0, c0, c1, p1] = curve(a, b);
        let pts: Vec<Vec2> = (0..=48)
            .map(|k| {
                let t = f64::from(k) / 48.0;
                let u = 1.0 - t;
                p0 * (u * u * u) + c0 * (3.0 * u * u * t) + c1 * (3.0 * u * t * t) + p1 * (t * t * t)
            })
            .collect();
        samples
            .iter()
            .map(|s| {
                pts.windows(2)
                    .map(|w| Segment::Line { a: w[0], b: w[1] }.distance_to(*s))
                    .fold(f64::INFINITY, f64::min)
                    .powi(2)
            })
            .sum::<f64>()
    };
    let (mut a, mut b, mut step) = (len / 3.0, len / 3.0, len / 8.0);
    let mut best = miss(a, b);
    while step > 0.2 {
        let tries = [(step, 0.0), (-step, 0.0), (0.0, step), (0.0, -step), (step, step), (-step, -step)];
        let found = tries
            .iter()
            .map(|(x, y)| ((a + x).max(5.0), (b + y).max(5.0)))
            .map(|(x, y)| (miss(x, y), x, y))
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .unwrap();
        if found.0 < best - 1e-9 {
            (best, a, b) = found;
        } else {
            step /= 2.0;
        }
    }
    Some(curve(a, b))
}

impl Layout {
    /// Give a piece of flexible track the shape of a Bézier curve. It stays the same piece: its joints,
    /// heights and signals are kept. False when that shape cannot be laid.
    pub fn bend(&mut self, id: PartId, points: [Vec2; 4]) -> bool {
        let Some(i) = self.parts.iter().position(|p| p.id == id) else { return false };
        let scale = self.def_of(&self.parts[i]).scale.clone();
        let Some(segs) = bezier(points) else { return false };
        let out = |tip: Vec2, handle: Vec2| Pose::new(tip, (tip - handle).angle());
        let (def, place) = flex_part(&scale, &segs, out(points[0], points[1]), out(points[3], points[2]));
        let def = Arc::new(def);
        self.register(&def);
        self.parts[i].def = def.id.clone();
        self.parts[i].transform = place;
        self.prune_defs();
        true
    }

    /// Put several pieces in the place of one. The first holds its end 0 and the last its end 1, with
    /// the heights and signals that were there; blocks take in every piece.
    pub fn replace_with(&mut self, id: PartId, pieces: Vec<(PartDef, Pose)>, last_end: usize) -> Vec<PartId> {
        let Some(old) = self.part(id).cloned() else { return Vec::new() };
        let ids: Vec<PartId> = pieces
            .into_iter()
            .map(|(def, place)| {
                let new = self.add_part(&Arc::new(def), place);
                let p = self.parts.last_mut().unwrap();
                *p = PlacedPart { id: new, def: p.def.clone(), transform: p.transform, ..old.clone() };
                new
            })
            .collect();
        let (Some(&first), Some(&last)) = (ids.first(), ids.last()) else { return ids };
        let place = |end: usize| if end == 0 { (first, 0) } else { (last, last_end) };
        for HeightMark { part, end, .. } in self.heights.iter_mut().filter(|m| m.part == id) {
            (*part, *end) = place(*end);
        }
        for Signal { part, end, .. } in self.signals.iter_mut().filter(|s| s.part == id) {
            (*part, *end) = place(*end);
        }
        for b in &mut self.control.blocks {
            if let Some(i) = b.parts.iter().position(|p| *p == id) {
                b.parts.splice(i..=i, ids.iter().copied());
            }
        }
        self.remove(&[id]);
        ids
    }
}

// ------------------------------------------------------------------ hand-laid turnouts

/// A turnout to build into flexible track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turnout {
    /// Diverging to the left, seen from the points.
    pub left: bool,
    /// Points towards end 1 of the track instead of end 0: trains meet them coming the other way.
    pub flip: bool,
    /// Frog number: 6 for a 1:6 frog, one apart for six along.
    pub number: f64,
}

/// The sizes a frog number gives in a gauge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnoutSize {
    /// Radius of the diverging track, from straight track.
    pub radius: f64,
    /// From the points to the frog.
    pub lead: f64,
    /// All of it.
    pub length: f64,
    /// Radians.
    pub angle: f64,
}

impl Turnout {
    pub fn size(&self, gauge: f64) -> TurnoutSize {
        let angle = 2.0 * (0.5 / self.number.max(1.0)).atan();
        // the outer rail of the curve has crossed the whole gauge when it reaches the frog
        let radius = gauge / (1.0 - angle.cos()) - gauge / 2.0;
        let lead = (radius + gauge / 2.0) * angle.sin();
        TurnoutSize { radius, lead, length: lead * 1.5, angle }
    }
}

/// The pieces that a turnout, with its points near `at`, makes of a piece of flexible track:
/// what is left before it, the turnout, and what is left after. Also says which end of the last piece
/// takes the place of end 1.
pub fn turnout_pieces(
    layout: &Layout,
    id: PartId,
    at: Vec2,
    t: Turnout,
) -> Result<(Vec<(PartDef, Pose)>, usize), String> {
    let p = layout.part(id).ok_or(lang::tr!("pièce introuvable", "piece not found", "Teil nicht gefunden"))?;
    let def = layout.def_of(p);
    if def.system != FLEX_SYSTEM || def.ends.len() != 2 {
        return Err(lang::tr!(
            "Un aiguillage fait main se pose dans de la voie flexible",
            "A hand-laid turnout goes into flexible track",
            "Eine Selbstbauweiche wird in Flexgleis eingebaut"
        )
        .into());
    }
    let (e0, e1) = (layout.world_end(id, 0).unwrap(), layout.world_end(id, 1).unwrap());
    let track = bends(&layout.world_segments(p), e0.pos);
    let total: f64 = track.iter().map(|b| b.0).sum();
    let size = t.size(catalog::gauge_mm(&def.scale));
    if total < size.length {
        return Err(lang::trf!(
            "Il faut {} de voie flexible d'un seul tenant",
            "{} of flexible track in one piece is needed",
            "{0} Flexgleis aus einem Stück sind nötig",
            crate::units::len(size.length)
        ));
    }
    // where along the track the click was
    let n = (total / 4.0).ceil() as usize;
    let s = (0..=n)
        .map(|k| total * k as f64 / n as f64)
        .min_by(|a, b| {
            let d = |s: f64| trace(e0.reversed(), &slice(&track, 0.0, s)).1.pos.distance(at);
            d(*a).total_cmp(&d(*b))
        })
        .unwrap();
    let mut from = if t.flip { s - size.length } else { s }.clamp(0.0, total - size.length);
    // no useless scraps at either end
    if from < SCRAP {
        from = 0.0;
    } else if total - from - size.length < SCRAP {
        from = total - size.length;
    }
    let to = from + size.length;
    let (before, start) = trace(e0.reversed(), &slice(&track, 0.0, from));
    let (_, end) = trace(start, &slice(&track, from, to));
    let mut through = slice(&track, from, to);
    let points = if t.flip {
        // walked from the other end
        through.reverse();
        through.iter_mut().for_each(|b| b.1 = -b.1);
        end.reversed()
    } else {
        start
    };
    let extra = if t.left { 1.0 } else { -1.0 } / size.radius;
    let curve = size.angle * size.radius;
    let mut branch: Vec<Bend> = slice(&through, 0.0, curve).into_iter().map(|(l, k)| (l, k + extra)).collect();
    branch.extend(slice(&through, curve, size.length));

    let origin = Pose::new(Vec2::ZERO, 0.0);
    let (mut segments, end1) = trace(origin, &through);
    let split = segments.len();
    let (more, end2) = trace(origin, &branch);
    segments.extend(more);
    let ends = vec![Pose::new(Vec2::ZERO, PI), end1, end2];
    let tight = flex::min_radius(&segments).unwrap_or(size.radius);
    let side = if t.left { lang::tr!("gauche", "left", "links") } else { lang::tr!("droit", "right", "rechts") };
    let number = format!("{:.1}", t.number).replace('.', lang::point());
    let number = number.trim_end_matches(&format!("{}0", lang::point()));
    let description = lang::trf!(
        "Aiguillage fait main {side} 1:{number} R={tight:.0} mm",
        "Hand-laid turnout {side} 1:{number} R={tight:.0} mm",
        "Selbstbauweiche {side} 1:{number} R={tight:.0} mm"
    );
    let turnout = PartDef {
        id: format!("{HANDLAID_SYSTEM}/{description}-{:08x}", stamp(&ends)),
        scale: def.scale.clone(),
        system: HANDLAID_SYSTEM.into(),
        description,
        article: String::new(),
        category: HANDLAID_SYSTEM.into(),
        kind: catalog::classify(3, &segments),
        routes: vec![
            Route { name: lang::tr!("Normal", "Normal", "Normal").into(), segments: (0..split).collect() },
            Route { name: "Reverse".into(), segments: (split..segments.len()).collect() },
        ],
        segments,
        ends,
        mover: None,
    };
    let mut out = Vec::new();
    if from > 0.0 {
        out.push(flex_part(&def.scale, &before, e0, start));
    }
    out.push((turnout, points));
    let after = total - to > 1e-6;
    if after {
        let (rest, _) = trace(end, &slice(&track, to, total));
        out.push(flex_part(&def.scale, &rest, end.reversed(), e1));
    }
    // reversed, the points of the turnout are what faces end 1
    let last_end = if after || !t.flip { 1 } else { 0 };
    Ok((out, last_end))
}

/// Build a turnout into a piece of flexible track. Returns the turnout.
pub fn add_turnout(layout: &mut Layout, id: PartId, at: Vec2, t: Turnout) -> Result<PartId, String> {
    let (pieces, last_end) = turnout_pieces(layout, id, at, t)?;
    let k = pieces.iter().position(|(d, _)| d.system == HANDLAID_SYSTEM).unwrap();
    // reversed and first in line, the far end of the through track is what holds end 0
    let flipped_first = t.flip && k == 0;
    let ids = layout.replace_with(id, pieces, last_end);
    if flipped_first {
        let swap = |part: PartId, end: &mut usize| {
            if part == ids[0] && ids.len() > 1 && *end == 0 {
                *end = 1;
            }
        };
        layout.heights.iter_mut().for_each(|m| swap(m.part, &mut m.end));
        layout.signals.iter_mut().for_each(|s| swap(s.part, &mut s.end));
    }
    Ok(ids[k])
}

/// The open end of a new turnout, where the branch goes on.
pub fn branch_end(turnout: PartId) -> EndRef {
    EndRef { part: turnout, end: 2 }
}

fn stamp(ends: &[Pose]) -> u32 {
    let mut h: u64 = 1469598103934665603;
    for x in ends.iter().flat_map(|e| [e.pos.x, e.pos.y, e.heading]) {
        h = (h ^ ((x * 100.0).round() as i64 as u64)).wrapping_mul(1099511628211);
    }
    h as u32
}

// ------------------------------------------------------------------ another scale

fn scale_segment(s: &Segment, k: f64) -> Segment {
    match *s {
        Segment::Line { a, b } => Segment::Line { a: a * k, b: b * k },
        Segment::Arc { center, radius, start, sweep } => {
            Segment::Arc { center: center * k, radius: radius * k, start, sweep }
        }
    }
}

fn scale_def(def: &PartDef, scale: &str, k: f64) -> PartDef {
    let segments: Vec<Segment> = def.segments.iter().map(|s| scale_segment(s, k)).collect();
    let flexible = def.ends.len() == 2 && def.mover.is_none();
    let (system, description) = if flexible {
        (
            FLEX_SYSTEM,
            lang::trf!(
                "Voie flexible {:.0} mm",
                "Flexible track {:.0} mm",
                "Flexgleis {0:.0} mm",
                flex::length(&segments)
            ),
        )
    } else {
        (HANDLAID_SYSTEM, format!("{} {scale}", def.kind.label()))
    };
    let ends: Vec<Pose> = def.ends.iter().map(|e| Pose::new(e.pos * k, e.heading)).collect();
    let all = |v: &[f64]| v.iter().map(|x| x * k).collect();
    PartDef {
        id: format!("{system}/{scale}/{}", def.id),
        scale: scale.to_owned(),
        system: system.into(),
        description,
        article: String::new(),
        category: system.into(),
        kind: def.kind,
        routes: def.routes.clone(),
        segments,
        ends,
        mover: def.mover.as_ref().map(|m| match m {
            Mover::Turntable { diameter, exits } => Mover::Turntable { diameter: diameter * k, exits: exits.clone() },
            Mover::Traverser { length, left, right } => {
                Mover::Traverser { length: length * k, left: all(left), right: all(right) }
            }
        }),
    }
}

fn scale_shape(s: &mut Shape, k: f64) {
    match s {
        Shape::Text { at, size, .. } => (*at, *size) = (*at * k, *size * k),
        Shape::Dimension { a, b } => (*a, *b) = (*a * k, *b * k),
        Shape::Rect { center, w, h, .. } => (*center, *w, *h) = (*center * k, *w * k, *h * k),
        Shape::Circle { center, radius, .. } => (*center, *radius) = (*center * k, *radius * k),
        Shape::Polygon { pts, .. } => pts.iter_mut().for_each(|p| *p = *p * k),
        Shape::Line { pts, width, .. } => {
            pts.iter_mut().for_each(|p| *p = *p * k);
            *width *= k;
        }
    }
}

impl Layout {
    /// The scale most of the track is in; of two as common, the first in the alphabet.
    pub fn main_scale(&self) -> Option<String> {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for p in &self.parts {
            *count.entry(&self.def_of(p).scale).or_default() += 1;
        }
        count.into_iter().rev().max_by_key(|(_, n)| *n).map(|(s, _)| s.to_owned())
    }

    /// How much smaller or larger everything gets from one scale to another: H0 to N, 0.54.
    pub fn scale_factor(from: &str, to: &str) -> f64 {
        catalog::scale_ratio(from) / catalog::scale_ratio(to)
    }

    /// Take the whole layout to another scale, every size multiplied by `k` (1 to change the gauge
    /// only). Pieces of the trade do not exist at that size: they become flexible or hand-laid track.
    pub fn rescale(&mut self, scale: &str, k: f64, table_too: bool) {
        let defs: Vec<(String, Arc<PartDef>)> =
            self.defs.iter().map(|(key, d)| (key.clone(), Arc::new(scale_def(d, scale, k)))).collect();
        self.defs.clear();
        for (old, def) in &defs {
            for p in self.parts.iter_mut().filter(|p| p.def == *old) {
                p.def = def.id.clone();
            }
            self.defs.insert(def.id.clone(), def.clone());
        }
        self.parts.iter_mut().for_each(|p| p.transform.pos = p.transform.pos * k);
        self.heights.iter_mut().for_each(|m| m.height *= k);
        self.relief.min_clearance = self.relief.min_clearance.map(|c| c * k);
        self.control.sensors.iter_mut().for_each(|s| s.s *= k);
        self.decor.iter_mut().for_each(|d| scale_shape(&mut d.shape, k));
        if let Some(b) = &mut self.background {
            (b.origin, b.width) = (b.origin * k, b.width * k);
        }
        if table_too {
            for b in &mut self.table.boards {
                (b.pos, b.width, b.depth) = (b.pos * k, b.width * k, b.depth * k);
                b.outline.iter_mut().flatten().for_each(|p| *p = *p * k);
            }
            if let Some(s) = &mut self.table.shape {
                (s.width, s.depth, s.shelf) = (s.width * k, s.depth * k, s.shelf * k);
            }
        }
        self.trains.clear();
    }
}

/// Side of the diverging track a click asks for: left of the track, seen from end 0.
pub fn left_of(layout: &Layout, id: PartId, at: Vec2) -> bool {
    let Some(p) = layout.part(id) else { return true };
    let Some(e0) = layout.world_end(id, 0) else { return true };
    let track = bends(&layout.world_segments(p), e0.pos);
    let total: f64 = track.iter().map(|b| b.0).sum();
    let near = (0..=100)
        .map(|k| trace(e0.reversed(), &slice(&track, 0.0, total * f64::from(k) / 100.0)).1)
        .min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
    near.is_none_or(|p| (at - p.pos).dot(Vec2::from_angle(p.heading + FRAC_PI_2)) >= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::Network;
    use crate::templates::{Template, build};
    use catalog::Catalog;

    fn flex(l: &mut Layout, from: Pose, to: Pose) -> PartId {
        let segs = flex::join(from, to.reversed(), flex::Ease::Normal, 300.0).unwrap();
        let (def, place) = flex_part("HO", &segs, from.reversed(), to);
        l.add_part(&Arc::new(def), place)
    }

    fn pose(x: f64, y: f64, h: f64) -> Pose {
        Pose::new(Vec2::new(x, y), h)
    }

    #[test]
    fn a_curve_is_bent_with_its_handles_and_stays_joined() {
        let mut l = Layout::default();
        let a = flex(&mut l, pose(0.0, 0.0, 0.0), pose(500.0, 100.0, 0.0));
        let b = flex(&mut l, pose(500.0, 100.0, 0.0), pose(900.0, 100.0, 0.0));
        l.set_height(a, 1, 50.0, None);
        assert_eq!(l.analyze().joints.len(), 1);
        let h = handles(&l, a).unwrap();
        // unchanged handles give nearly the same track
        let before = l.world_segments(l.part(a).unwrap());
        assert!(l.bend(a, h));
        for s in &before {
            let m = s.point_at(s.length() / 2.0);
            let off =
                l.world_segments(l.part(a).unwrap()).iter().map(|x| x.distance_to(m)).fold(f64::INFINITY, f64::min);
            assert!(off < 6.0, "{off}");
        }
        // longer handles: another shape, the same joint and the same piece
        let mut longer = h;
        longer[2] = h[3] + (h[2] - h[3]) * 1.6;
        assert!(l.bend(a, longer));
        let an = l.analyze();
        assert_eq!((an.joints.len(), l.heights.len(), l.defs.len()), (1, 1, 2));
        assert!(l.part(b).is_some());
        let again = handles(&l, a).unwrap();
        assert!(again[2].distance(longer[2]) < 5.0, "{again:?} {longer:?}");
        // folded back on itself: refused, and nothing changes
        let was = l.clone();
        let fold = [h[0], h[0] + Vec2::new(1000.0, 0.0), h[3] - Vec2::new(-1000.0, 0.0), h[3]];
        l.bend(a, fold);
        assert!(l.parts.len() == was.parts.len());
    }

    #[test]
    fn a_turnout_is_built_into_straight_and_curved_track() {
        let sizes = Turnout { left: true, flip: false, number: 6.0 }.size(16.5);
        assert!((sizes.angle.to_degrees() - 9.53).abs() < 0.01);
        assert!((1150.0..1220.0).contains(&sizes.radius) && (190.0..205.0).contains(&sizes.lead), "{sizes:?}");
        for (to, turn) in [(pose(1200.0, 0.0, 0.0), 0.0), (pose(1000.0, 600.0, 1.0), 1.0)] {
            for left in [true, false] {
                for flip in [true, false] {
                    let mut l = Layout::default();
                    let id = flex(&mut l, pose(0.0, 0.0, 0.0), to);
                    l.set_height(id, 0, 10.0, None);
                    l.set_height(id, 1, 30.0, None);
                    l.control.blocks.push(crate::control::Block {
                        id: 1,
                        name: "A".into(),
                        parts: vec![id],
                        color: [0; 3],
                    });
                    let mid = l.world_segments(l.part(id).unwrap());
                    let mid = mid[mid.len() / 2].start_point();
                    let t = add_turnout(&mut l, id, mid, Turnout { left, flip, number: 6.0 }).unwrap();
                    let an = l.analyze();
                    assert_eq!((l.parts.len(), an.joints.len(), an.gaps.len()), (3, 2, 0), "{turn} {left} {flip}");
                    let net = Network::build(&l, &an);
                    assert_eq!(net.nodes[&t].positions, 2);
                    // it diverges by the frog angle, to the side asked for
                    let (go, off) = (l.world_end(t, 1).unwrap(), l.world_end(t, 2).unwrap());
                    let d = wrap_angle(off.heading - go.heading);
                    assert!((d.abs() - sizes.angle).abs() < 1e-6 && (d > 0.0) == left, "{d}");
                    assert!(off.pos.distance(go.pos) > 24.0, "{}", off.pos.distance(go.pos));
                    // heights stay at the two ends of the line
                    let mut at: Vec<(f64, Vec2)> =
                        l.heights.iter().map(|m| (m.height, l.world_end(m.part, m.end).unwrap().pos)).collect();
                    at.sort_by(|a, b| a.0.total_cmp(&b.0));
                    assert!(at[0].1.length() < 1e-6 && at[1].1.distance(to.pos) < 1e-6, "{at:?}");
                    assert_eq!(l.control.blocks[0].parts.len(), 3);
                }
            }
        }
    }

    #[test]
    fn hand_laid_track_goes_through_xtrackcad_files() {
        let mut l = Layout::default();
        let id = flex(&mut l, pose(100.0, 100.0, 0.0), pose(1100.0, 700.0, 1.0));
        add_turnout(&mut l, id, Vec2::new(500.0, 200.0), Turnout { left: false, flip: true, number: 8.0 }).unwrap();
        let before = l.analyze();
        let (back, _) = crate::xtc::import_xtc(&crate::xtc_export::export_xtc(&l));
        let after = back.analyze();
        assert_eq!((after.joints.len(), after.open.len()), (before.joints.len(), before.open.len()));
        assert!((after.track_length - before.track_length).abs() < 1.0);
    }

    #[test]
    fn a_turnout_that_takes_the_whole_piece_keeps_its_ends() {
        let size = Turnout { left: true, flip: false, number: 6.0 }.size(16.5);
        for flip in [true, false] {
            for extra in [0.5, 200.0] {
                let mut l = Layout::default();
                let far = size.length + extra;
                let id = flex(&mut l, pose(0.0, 0.0, 0.0), pose(far, 0.0, 0.0));
                l.set_height(id, 0, 0.0, None);
                l.set_height(id, 1, 5.0, None);
                l.toggle_signal(id, 1);
                let at = Vec2::new(if flip { far } else { 0.0 }, 0.0);
                add_turnout(&mut l, id, at, Turnout { left: true, flip, number: 6.0 }).unwrap();
                let place = |e: EndRef| l.world_end(e.part, e.end).unwrap().pos.x;
                for m in &l.heights {
                    let x = place(EndRef { part: m.part, end: m.end });
                    assert!((x - if m.height > 1.0 { far } else { 0.0 }).abs() < 1.0, "{flip} {extra} {x}");
                }
                let s = &l.signals[0];
                assert!((place(EndRef { part: s.part, end: s.end }) - far).abs() < 1.0);
            }
        }
        let mut l = Layout::default();
        let id = flex(&mut l, pose(0.0, 0.0, 0.0), pose(100.0, 0.0, 0.0));
        let t = Turnout { left: true, flip: false, number: 6.0 };
        assert!(add_turnout(&mut l, id, Vec2::ZERO, t).unwrap_err().contains("29"));
    }

    #[test]
    fn a_layout_changes_scale_and_stays_closed() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&path).unwrap();
        let mut l = Layout::default();
        let find = |k: &str| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new);
        build(&mut l, Template::OvalWithPassingLoop, find).unwrap();
        l.add_decor(Shape::Dimension { a: Vec2::ZERO, b: Vec2::new(870.0, 0.0) }, 0);
        l.set_height(l.parts[0].id, 0, 87.0, None);
        let before = l.analyze();
        let (table, was) = (l.table.bounds(), l.clone());
        let k = Layout::scale_factor(&l.main_scale().unwrap(), "N");
        assert!((k - 87.0 / 160.0).abs() < 1e-12);
        l.rescale("N", k, true);
        let after = l.analyze();
        assert_eq!((after.joints.len(), after.open.len()), (before.joints.len(), before.open.len()));
        assert!((after.track_length - before.track_length * k).abs() < 1e-6);
        assert!((l.table.bounds().size().x - table.size().x * k).abs() < 1e-6);
        assert!((l.heights[0].height - 87.0 * k).abs() < 1e-9);
        assert_eq!(l.main_scale().as_deref(), Some("N"));
        assert!(l.parts.iter().all(|p| l.def_of(p).article.is_empty()), "nothing to buy under the old numbers");
        assert_eq!(Layout::from_json(&l.to_json()).unwrap(), l);
        // the gauge only
        let mut same = was.clone();
        same.rescale("TT", 1.0, false);
        assert!((same.analyze().track_length - before.track_length).abs() < 1e-6);
        assert_eq!(same.table, was.table);
    }
}
