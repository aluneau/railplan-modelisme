//! Pieces of track one by one: how they look, cutting them, laying single curves, lining them up.

use crate::control::Order;
use crate::elevation::HeightMark;
use crate::flex::{self, flex_part};
use crate::network::Network;
use crate::{EndRef, Layout, PartId, PlacedPart, Signal};
use catalog::PartDef;
use geom::{Pose, Segment, Vec2, wrap_angle};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// How a piece of track is drawn, on the plan, on paper and in 3D.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackLook {
    /// Without sleepers: track set in a road or a shed floor.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_ties: bool,
    /// Width of the ballast (mm): 0 for none, `None` for the usual one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bed: Option<f64>,
    /// Thickness of the lines: 0 normal, 1 medium, 2 thick.
    #[serde(skip_serializing_if = "is_thin")]
    pub weight: u8,
}

fn is_thin(w: &u8) -> bool {
    *w == 0
}

impl TrackLook {
    pub const NORMAL: TrackLook = TrackLook { no_ties: false, bed: None, weight: 0 };

    pub fn is_normal(&self) -> bool {
        *self == Self::NORMAL
    }
    /// Width of the ballast in a gauge.
    pub fn bed_width(&self, gauge: f64) -> f64 {
        self.bed.unwrap_or(gauge * 2.45)
    }
    /// How many times thicker than usual the rails are drawn.
    pub fn thickness(&self) -> f64 {
        [1.0, 2.0, 3.5][usize::from(self.weight.min(2))]
    }
}

// ------------------------------------------------------------------ cutting

const CUT: char = '✂';
const CUT_WORDS: [&str; 3] = [", coupée", ", cut", ", gekürzt"];

/// A cut piece: the whole one it comes from, how much track that one has, and how much is left here (mm).
pub fn cut_of(id: &str) -> Option<(&str, f64, f64)> {
    let mut f = id.split(CUT);
    Some((f.next()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?))
}

/// The description of the whole piece.
pub fn whole_description(d: &str) -> &str {
    CUT_WORDS.iter().find_map(|w| d.strip_suffix(w)).unwrap_or(d)
}

/// Whole pieces to buy for some cut ones, the offcuts of one piece being used too.
pub fn pieces_needed(whole: f64, cuts: &[f64]) -> usize {
    let mut cuts = cuts.to_vec();
    cuts.sort_by(|a, b| b.total_cmp(a));
    let mut left: Vec<f64> = Vec::new();
    for c in cuts {
        match left.iter_mut().find(|l| **l >= c - 0.2) {
            Some(l) => *l -= c,
            None => left.push(whole - c),
        }
    }
    left.len()
}

fn track_in(def: &PartDef) -> f64 {
    def.segments.iter().map(Segment::length).sum()
}

/// Give a definition the name of what it was cut from.
fn as_cut(mut def: PartDef, from: &PartDef) -> PartDef {
    let (base, whole) = cut_of(&from.id).map_or((from.id.as_str(), track_in(from)), |(b, w, _)| (b, w));
    // two offcuts of the same length can differ in shape: the shape's own number tells them apart
    let shape = def
        .ends
        .iter()
        .flat_map(|e| [e.pos.x, e.pos.y, e.heading])
        .fold(7u32, |h, x| h.wrapping_mul(31).wrapping_add((x * 100.0).round() as i64 as u32));
    def.id = format!("{base}{CUT}{whole:.1}{CUT}{:.1}{CUT}{shape:08x}", track_in(&def));
    def.system = from.system.clone();
    def.article = from.article.clone();
    def.category = from.category.clone();
    def.description = format!("{}{}", whole_description(&from.description), {
        let [fr, en, de] = CUT_WORDS;
        lang::pick(fr, en, de)
    });
    def
}

/// The stretch of a segment between two distances along it.
fn part_of(s: &Segment, a: f64, b: f64) -> Segment {
    match *s {
        Segment::Line { .. } => Segment::Line { a: s.point_at(a), b: s.point_at(b) },
        Segment::Arc { center, radius, start, .. } => {
            Segment::Arc { center, radius, start: start + a / radius, sweep: (b - a) / radius }
        }
    }
}

impl Layout {
    /// Cut a piece near `at`: track with two ends anywhere, turnouts and crossings on a branch, clear
    /// of the points. Returns the piece that was cut and the new one.
    pub fn cut_part(&mut self, id: PartId, at: Vec2) -> Result<[PartId; 2], &'static str> {
        let p = self.part(id).ok_or(lang::tr!(
            "Cette pièce n'existe plus",
            "This piece no longer exists",
            "Dieses Teil gibt es nicht mehr"
        ))?;
        let def = self.def_of(p).clone();
        if def.mover.is_some() || def.ends.len() < 2 {
            return Err(lang::tr!(
                "Cette pièce ne se coupe pas",
                "This piece cannot be cut",
                "Dieses Teil lässt sich nicht trennen"
            ));
        }
        if def.ends.len() > 2 {
            return self.cut_branch(id, &def, at);
        }
        let world = self.world_segments(p);
        let ends = self.world_end(id, 0).zip(self.world_end(id, 1));
        let (e0, e1) = ends.ok_or(lang::tr!(
            "Cette pièce ne se coupe pas",
            "This piece cannot be cut",
            "Dieses Teil lässt sich nicht trennen"
        ))?;
        let (a, b, cut) = flex::split(&world, e0.pos, at).ok_or(lang::tr!(
            "Coupez un peu plus loin des extrémités",
            "Cut a little farther from the ends",
            "Trennen Sie etwas weiter von den Enden entfernt"
        ))?;
        let halves =
            [flex_part(&def.scale, &a, e0, cut), flex_part(&def.scale, &b, Pose::new(cut.pos, cut.heading + PI), e1)];
        let named = |d: PartDef| if def.system == crate::FLEX_SYSTEM { d } else { as_cut(d, &def) };
        let ids = self.replace_with(id, halves.map(|(d, t)| (named(d), t)).to_vec(), 1);
        Ok([ids[0], ids[1]])
    }

    fn cut_branch(&mut self, id: PartId, def: &PartDef, at: Vec2) -> Result<[PartId; 2], &'static str> {
        let too_close = lang::tr!(
            "Coupez sur une branche, à l'écart du croisement des voies",
            "Cut on a branch, clear of where the tracks cross",
            "Trennen Sie auf einem Zweig, abseits der Stelle, wo sich die Gleise kreuzen"
        );
        let place = self.part(id).unwrap().transform;
        let at = place.inverse_apply(at);
        let (k, seg) = (def.segments.iter().enumerate())
            .min_by(|a, b| a.1.distance_to(at).total_cmp(&b.1.distance_to(at)))
            .ok_or(too_close)?;
        let len = seg.length();
        let s = (0..=400)
            .map(|i| len * f64::from(i) / 400.0)
            .min_by(|a, b| seg.point_at(*a).distance(at).total_cmp(&seg.point_at(*b).distance(at)))
            .unwrap();
        // the end of the piece this segment leads to, on the nearer side
        let touches = |p: Vec2| def.ends.iter().position(|e| e.pos.distance(p) < 0.1);
        let (first, last) = (touches(seg.point_at(0.0)), touches(seg.point_at(len)));
        let to_last = match (first, last) {
            (Some(_), Some(_)) => s > len / 2.0,
            (None, Some(_)) => true,
            (Some(_), None) => false,
            (None, None) => return Err(too_close),
        };
        let end = if to_last { last } else { first }.unwrap();
        if s < 5.0 || len - s < 5.0 {
            return Err(lang::tr!(
                "Coupez un peu plus loin des extrémités",
                "Cut a little farther from the ends",
                "Trennen Sie etwas weiter von den Enden entfernt"
            ));
        }
        let (keep, off) = if to_last {
            (part_of(seg, 0.0, s), part_of(seg, s, len))
        } else {
            (part_of(seg, s, len), part_of(seg, 0.0, s))
        };
        // nothing else may run where the saw goes, nor on what comes off
        let room = catalog::gauge_mm(&def.scale) * 1.2;
        let clear = (0..=20)
            .map(|i| off.point_at(off.length() * f64::from(i) / 20.0))
            .all(|p| def.segments.iter().enumerate().all(|(j, o)| j == k || o.distance_to(p) > room));
        if !clear {
            return Err(too_close);
        }
        let (cut_at, t) = seg.point_and_tangent_at(s);
        let out = Pose::new(cut_at, if to_last { t.angle() } else { (-t).angle() });
        let mut left = def.clone();
        left.segments[k] = keep;
        left.ends[end] = out;
        let left = Arc::new(as_cut(left, def));
        let (piece, spot) = flex_part(
            &def.scale,
            &[off.transformed(&place)],
            place.apply_pose(out.reversed()),
            place.apply_pose(def.ends[end]),
        );
        let piece = Arc::new(as_cut(piece, def));

        self.register(&left);
        let new = self.add_part(&piece, spot);
        let i = self.parts.iter().position(|p| p.id == id).unwrap();
        self.parts[i].def = left.id.clone();
        let old = self.parts[i].clone();
        let p = self.parts.last_mut().unwrap();
        *p = PlacedPart { id: new, def: p.def.clone(), transform: p.transform, label: None, ..old };
        // what stood at the old end stays there
        for HeightMark { part, end: e, .. } in self.heights.iter_mut().filter(|m| m.part == id && m.end == end) {
            (*part, *e) = (new, 1);
        }
        for Signal { part, end: e, .. } in self.signals.iter_mut().filter(|s| s.part == id && s.end == end) {
            (*part, *e) = (new, 1);
        }
        for b in &mut self.control.blocks {
            if b.parts.contains(&id) {
                b.parts.push(new);
            }
        }
        self.prune_defs();
        Ok([id, new])
    }

    /// Take the shapes of a library for the definitions that have the same name and number of ends.
    /// Returns how many changed, and how many the library does not know.
    pub fn update_defs(&mut self, library: &std::collections::HashMap<String, Arc<PartDef>>) -> (usize, usize) {
        let (mut changed, mut unknown) = (0, 0);
        for (key, def) in &mut self.defs {
            if def.system == crate::FLEX_SYSTEM
                || def.system == crate::handlaid::HANDLAID_SYSTEM
                || cut_of(key).is_some()
            {
                continue;
            }
            match library.get(key) {
                Some(new) if new == def => {}
                Some(new) if new.ends.len() == def.ends.len() => {
                    *def = new.clone();
                    changed += 1;
                }
                _ => unknown += 1,
            }
        }
        (changed, unknown)
    }

    /// Give the pieces laid as `old` the shape of `def`. What stood on an end or a route that is no
    /// longer there goes with it.
    pub fn redefine(&mut self, old: &str, def: &Arc<PartDef>) {
        let mut changed: Vec<PartId> = Vec::new();
        for p in self.parts.iter_mut().filter(|p| p.def == old) {
            p.def = def.id.clone();
            changed.push(p.id);
        }
        self.defs.insert(def.id.clone(), def.clone());
        self.prune_defs();
        let net = Network::build(self, &self.analyze());
        let gone = |part: PartId, end: usize| changed.contains(&part) && end >= def.ends.len();
        let fixed = |part: PartId| changed.contains(&part) && net.nodes.get(&part).is_none_or(|n| n.positions < 2);
        self.signals.retain(|s| !gone(s.part, s.end));
        self.heights.retain(|h| !gone(h.part, h.end));
        let c = &mut self.control;
        c.sensors.retain(|s| {
            let path = net.nodes.get(&s.part).and_then(|n| n.paths.get(s.path));
            !changed.contains(&s.part) || path.is_some_and(|p| s.s <= p.length)
        });
        c.motors.retain(|m| !fixed(m.part));
        for b in &mut c.buttons {
            for orders in [&mut b.on, &mut b.off] {
                orders.retain(|o| match *o {
                    Order::Turnout { part, .. } => !fixed(part),
                    Order::Signal { part, end, .. } => !gone(part, end),
                });
            }
        }
    }

    // ------------------------------------------------------------------ look

    pub fn set_look(&mut self, ids: &[PartId], f: impl Fn(&mut TrackLook)) {
        self.parts.iter_mut().filter(|p| ids.contains(&p.id)).for_each(|p| f(&mut p.look));
    }

    /// Where the name of a piece is written.
    pub fn label_pos(&self, p: &PlacedPart) -> Option<Vec2> {
        let track = self.world_track(p);
        let s = track.first()?;
        Some(s.point_at(s.length() / 2.0) + p.label.unwrap_or(Vec2::ZERO))
    }

    /// Draw some pieces over the others, or under them.
    pub fn restack(&mut self, ids: &[PartId], front: bool) {
        let (mut some, mut rest): (Vec<_>, Vec<_>) = self.parts.drain(..).partition(|p| ids.contains(&p.id));
        if front {
            rest.append(&mut some);
            self.parts = rest;
        } else {
            some.append(&mut rest);
            self.parts = some;
        }
    }

    // ------------------------------------------------------------------ lining up

    /// Direction of the track, scenery line, wall or table edge nearest a point.
    pub fn direction_at(&self, at: Vec2, tol: f64, except: &[PartId]) -> Option<f64> {
        let mut best: Option<(f64, f64)> = None;
        let mut offer = |d: f64, a: f64| {
            if d <= tol && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, a));
            }
        };
        for p in self.parts.iter().filter(|p| !except.contains(&p.id) && self.layer_visible(p.layer)) {
            for s in self.world_track(p) {
                let d = s.distance_to(at);
                let a = match s {
                    Segment::Line { a, b } => (b - a).angle(),
                    Segment::Arc { center, .. } => (at - center).angle() + FRAC_PI_2,
                };
                offer(d, a);
            }
        }
        let mut edge = |pts: &[Vec2]| {
            for w in pts.windows(2).filter(|w| w[0].distance(w[1]) > 0.1) {
                offer(Segment::Line { a: w[0], b: w[1] }.distance_to(at), (w[1] - w[0]).angle());
            }
        };
        for d in self.decor.iter().filter(|d| self.layer_visible(d.layer)) {
            match &*d.drawn() {
                crate::decor::Shape::Line { pts, .. } => edge(pts),
                s if s.is_area() => edge(&d.edge()),
                _ => {}
            }
        }
        for b in &self.table.boards {
            let mut o = b.outline();
            o.extend(o.first().copied());
            edge(&o);
        }
        best.map(|b| b.1)
    }

    /// The smallest turn that lines a piece up with a direction.
    pub fn turn_to(&self, id: PartId, direction: f64) -> Option<f64> {
        let e = self.world_end(id, 0)?;
        let off = wrap_angle(direction - e.heading);
        Some(if off > FRAC_PI_2 {
            off - PI
        } else if off < -FRAC_PI_2 {
            off + PI
        } else {
            off
        })
    }
}

// ------------------------------------------------------------------ single curves

/// A curve on its own: the arc and its two ends, headings pointing outward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    pub track: Segment,
    pub ends: [Pose; 2],
}

impl Curve {
    fn arc(center: Vec2, radius: f64, start: f64, sweep: f64) -> Curve {
        // written counter-clockwise, whichever way it was drawn
        let (start, sweep) = if sweep < 0.0 { (start + sweep, -sweep) } else { (start, sweep) };
        let end = |a: f64, h: f64| Pose::new(center + Vec2::from_angle(a) * radius, wrap_angle(a + h));
        Curve {
            track: Segment::Arc { center, radius, start: wrap_angle(start), sweep },
            ends: [end(start, -FRAC_PI_2), end(start + sweep, FRAC_PI_2)],
        }
    }

    fn line(a: Vec2, b: Vec2) -> Curve {
        let h = (b - a).angle();
        Curve { track: Segment::Line { a, b }, ends: [Pose::new(a, wrap_angle(h + PI)), Pose::new(b, h)] }
    }

    /// Radius and angle, unless it is straight.
    pub fn size(&self) -> Option<(f64, f64)> {
        match self.track {
            Segment::Arc { radius, sweep, .. } => Some((radius, sweep)),
            Segment::Line { .. } => None,
        }
    }

    pub fn part(&self, scale: &str) -> (PartDef, Pose) {
        flex_part(scale, &[self.track], self.ends[0], self.ends[1])
    }

    /// Around a centre, from `from` towards the direction of `to`. `round`: radius to the centimetre and
    /// angle to 5 degrees.
    pub fn from_center(center: Vec2, from: Vec2, to: Vec2, round: bool) -> Option<Curve> {
        let (mut r, a) = (center.distance(from), (from - center).angle());
        let mut sweep = wrap_angle((to - center).angle() - a);
        if round {
            r = (r / 10.0).round() * 10.0;
            sweep = round_angle(sweep);
        }
        (r > 1.0 && sweep.abs() * r > 5.0).then(|| Curve::arc(center, r, a, sweep))
    }

    /// Between two points, bulging as far as `through`.
    pub fn from_chord(a: Vec2, b: Vec2, through: Vec2, round: bool) -> Option<Curve> {
        let chord = b - a;
        let half = chord.length() / 2.0;
        if half < 3.0 {
            return None;
        }
        let n = chord.normalized().perp();
        let mid = a.lerp(b, 0.5);
        let rise = (through - mid).dot(n);
        if rise.abs() < half * 0.005 {
            return Some(Curve::line(a, b));
        }
        let mut r = (half * half + rise * rise) / (2.0 * rise.abs());
        if round {
            r = ((r / 10.0).round() * 10.0).max(half);
        }
        // more than half a circle when it bulges further than half the chord
        let deep = rise.abs() > half;
        let down = (r * r - half * half).max(0.0).sqrt() * if deep { 1.0 } else { -1.0 };
        let center = mid + n * (down * rise.signum());
        let half_angle = (half / r).min(1.0).asin();
        let half_angle = if deep { PI - half_angle } else { half_angle };
        Some(Curve::arc(center, r, (a - center).angle(), -2.0 * half_angle * rise.signum()))
    }

    /// Leaving `from` along `dir` and ending at `to`.
    pub fn from_tangent(from: Vec2, dir: Vec2, to: Vec2, round: bool) -> Option<Curve> {
        let dir = dir.normalized();
        match flex::arc_through(from, dir, to)? {
            Segment::Line { a, b } => Some(Curve::line(a, b)),
            Segment::Arc { center, radius, sweep, .. } => {
                let left = (center - from).dot(dir.perp()) > 0.0;
                let (r, w) =
                    if round { ((radius / 10.0).round().max(1.0) * 10.0, round_angle(sweep)) } else { (radius, sweep) };
                if w * r < 5.0 || w >= TAU - 0.02 {
                    return None;
                }
                let side = if left { 1.0 } else { -1.0 };
                let center = from + dir.perp() * (r * side);
                Some(Curve::arc(center, r, (from - center).angle(), w * side))
            }
        }
    }
}

fn round_angle(a: f64) -> f64 {
    let step = 5f64.to_radians();
    (a / step).round() * step
}

/// Where the free end of a piece joins, for a curve that starts from it.
pub fn along_end(layout: &Layout, e: EndRef) -> Option<(Vec2, Vec2)> {
    layout.world_end(e.part, e.end).map(|p| (p.pos, Vec2::from_angle(p.heading)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat() -> catalog::Catalog {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        catalog::Catalog::load(&p).unwrap()
    }
    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    #[test]
    fn any_piece_is_cut_and_bought_once() {
        let cat = cat();
        let find = |k: &str| Arc::new(cat.parts.iter().find(|p| p.article.ends_with(k)).unwrap().clone());
        let mut l = Layout::default();
        let id = l.add_part(&find("188"), Pose::new(v(100.0, 50.0), 0.4));
        let e = [l.world_end(id, 0).unwrap(), l.world_end(id, 1).unwrap()];
        l.set_height(id, 1, 20.0, None);
        let was = l.analyze();
        let [a, b] = l.cut_part(id, e[0].pos.lerp(e[1].pos, 0.25)).unwrap();
        let now = l.analyze();
        assert_eq!((now.joints.len(), now.open.len()), (1, 2));
        assert!((now.track_length - was.track_length).abs() < 1e-6);
        assert!(l.world_end(b, 1).unwrap().pos.distance(e[1].pos) < 1e-6);
        assert_eq!((l.heights[0].part, l.heights[0].end), (b, 1), "the height stays at the outer end");
        assert_eq!((now.bom.len(), now.bom[0].count), (1, 1), "both halves come from one piece");
        assert_eq!(now.bom[0].def, was.bom[0].def);
        // cut again, still the same piece; then a second one is needed
        l.cut_part(b, e[1].pos.lerp(e[0].pos, 0.2)).unwrap();
        assert_eq!(l.analyze().bom[0].count, 1);
        for _ in 0..2 {
            let copy = l.extract(&[b]);
            let copy = if copy.parts.is_empty() { l.extract(&[a]) } else { copy };
            l.insert(&copy, v(0.0, 300.0));
        }
        assert_eq!(l.analyze().bom[0].count, 2);
        assert!(l.cut_part(a, e[0].pos).is_err(), "too close to the end");
        assert_eq!(Layout::from_json(&l.to_json()).unwrap().analyze().bom[0].count, 2);
    }

    #[test]
    fn a_turnout_is_cut_on_its_branches_only() {
        let cat = cat();
        let t = Arc::new(cat.parts.iter().find(|p| p.ends.len() == 3 && p.article.ends_with("611")).unwrap().clone());
        let mut l = Layout::default();
        let id = l.add_part(&t, Pose::new(v(30.0, -20.0), 1.0));
        let was = l.analyze();
        let toe = l.world_end(id, 0).unwrap();
        assert!(l.cut_part(id, toe.pos + Vec2::from_angle(toe.heading + PI) * 20.0).is_err());
        let end = l.world_end(id, 1).unwrap();
        let [kept, new] = l.cut_part(id, end.pos - Vec2::from_angle(end.heading) * 12.0).unwrap();
        let now = l.analyze();
        assert_eq!((kept, now.joints.len(), now.open.len()), (id, 1, 3));
        assert!(l.world_end(new, 1).unwrap().pos.distance(end.pos) < 0.1);
        assert_eq!((now.bom.len(), now.bom[0].count, &now.bom[0].def), (1, 1, &was.bom[0].def));
        // trains still go through it
        let net = crate::network::Network::build(&l, &now);
        assert_eq!(net.nodes[&id].positions, 2);
        l.remove(&[id]);
        assert_eq!(l.analyze().bom[0].count, 1, "the offcut alone still needs a turnout");
    }

    #[test]
    fn curves_from_a_centre_a_chord_and_a_tangent() {
        let near = |a: Vec2, b: Vec2| a.distance(b) < 1e-6;
        let c = Curve::from_center(v(0.0, 0.0), v(300.0, 0.0), v(0.0, 50.0), false).unwrap();
        assert!((c.size().unwrap().1 - FRAC_PI_2).abs() < 1e-9);
        assert!(near(c.ends[0].pos, v(300.0, 0.0)) && near(c.ends[1].pos, v(0.0, 300.0)));
        let other = Curve::from_center(v(0.0, 0.0), v(300.0, 0.0), v(0.0, -50.0), false).unwrap();
        assert!(near(other.ends[0].pos, v(0.0, -300.0)), "the other way round");
        let r = Curve::from_center(v(0.0, 0.0), v(303.0, 0.0), v(100.0, 98.0), true).unwrap().size().unwrap();
        assert!((r.0 - 300.0).abs() < 1e-9 && (r.1 - FRAC_PI_2 / 2.0).abs() < 1e-9);

        for bulge in [40.0, -40.0, 250.0, -250.0] {
            let c = Curve::from_chord(v(-100.0, 0.0), v(100.0, 0.0), v(0.0, bulge), false).unwrap();
            assert!(c.track.distance_to(v(0.0, bulge)) < 1e-6, "{bulge}");
            let e = c.ends.map(|e| e.pos);
            assert!(e.iter().any(|p| near(*p, v(100.0, 0.0))) && e.iter().any(|p| near(*p, v(-100.0, 0.0))), "{bulge}");
        }
        assert!(Curve::from_chord(v(0.0, 0.0), v(100.0, 0.0), v(50.0, 0.0), false).unwrap().size().is_none());

        for y in [80.0, -80.0] {
            let c = Curve::from_tangent(v(10.0, 0.0), v(1.0, 0.0), v(200.0, y), false).unwrap();
            let k = usize::from(!near(c.ends[0].pos, v(10.0, 0.0)));
            assert!(near(c.ends[k].pos, v(10.0, 0.0)) && near(c.ends[1 - k].pos, v(200.0, y)), "{y}");
            assert!(geom::angle_diff(c.ends[k].heading, PI) < 1e-9, "it leaves along the tangent");
            // and it is a piece like any other
            let (def, place) = c.part("HO");
            assert!(near(place.apply_pose(def.ends[1]).pos, c.ends[1].pos));
        }
    }

    #[test]
    fn pieces_line_up_with_what_is_near() {
        let cat = cat();
        let s = Arc::new(cat.parts.iter().find(|p| p.article.ends_with("188")).unwrap().clone());
        let mut l = Layout::default();
        let a = l.add_part(&s, Pose::new(v(0.0, 0.0), 0.3));
        let b = l.add_part(&s, Pose::new(v(0.0, 200.0), 1.2));
        let near = l.world_end(a, 1).unwrap().pos.lerp(l.world_end(a, 0).unwrap().pos, 0.3);
        let dir = l.direction_at(near, 10.0, &[b]).unwrap();
        let turn = l.turn_to(b, dir).unwrap();
        assert!((turn.abs() - 0.9).abs() < 1e-6 && turn < 0.0);
        assert!(l.direction_at(near, 10.0, &[a, b]).is_none());
        l.restack(&[a], true);
        assert_eq!(l.parts.last().unwrap().id, a);
        l.restack(&[a], false);
        assert_eq!(l.parts[0].id, a);
    }
}
