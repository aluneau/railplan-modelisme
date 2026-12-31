//! Track generators and transforms: helix, parallel track, mirror.

use crate::control::Order;
use crate::flex::flex_part;
use crate::network::{PathDef, paths_of};
use crate::{Layout, PartId};
use catalog::PartDef;
use geom::{Pose, Segment, Vec2, wrap_angle};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

// ------------------------------------------------------------------ helix

/// A helix (spiral climbing round and round) as one flex piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Helix {
    pub radius: f64,
    /// Number of turns, e.g. 2.25.
    pub turns: f64,
    /// Rise per turn (mm), rail to rail.
    pub rise: f64,
    /// Turning left (counter-clockwise) when climbing.
    pub left: bool,
}

impl Helix {
    pub fn length(&self) -> f64 {
        TAU * self.radius * self.turns
    }
    /// Grade in percent.
    pub fn grade(&self) -> f64 {
        self.rise / (TAU * self.radius) * 100.0
    }
    pub fn total_rise(&self) -> f64 {
        self.rise * self.turns
    }

    /// World segments from the outward pose of the end it starts from, and the far end's outward pose.
    pub fn segments(&self, from: Pose) -> (Vec<Segment>, Pose) {
        let side = if self.left { 1.0 } else { -1.0 };
        let center = from.pos + Vec2::from_angle(from.heading + side * FRAC_PI_2) * self.radius;
        let a0 = (from.pos - center).angle();
        let total = TAU * self.turns.max(0.05);
        let n = (total / FRAC_PI_2).ceil() as usize;
        let step = total / n as f64;
        let mut out = Vec::with_capacity(n);
        for k in 0..n {
            let a = a0 + side * step * k as f64;
            // arcs are stored counter-clockwise
            let start = if self.left { a } else { a - step };
            out.push(Segment::Arc { center, radius: self.radius, start: wrap_angle(start), sweep: step });
        }
        let a_end = a0 + side * total;
        let p = center + Vec2::from_angle(a_end) * self.radius;
        (out, Pose::new(p, wrap_angle(a_end + side * FRAC_PI_2)))
    }

    /// The helix as a part, with its placement.
    pub fn part(&self, scale: &str, from: Pose) -> (PartDef, Pose) {
        let (segs, end) = self.segments(from);
        let (mut def, place) = flex_part(scale, &segs, from.reversed(), end);
        def.description = lang::trf!(
            "Hélicoïde R{:.0} mm, {} tours",
            "Helix R{:.0} mm, {} turns",
            "Gleiswendel R{0:.0} mm, {1} Windungen",
            self.radius,
            fmt_turns(self.turns)
        );
        def.id = format!("{}-helix{:.0}x{:.2}", def.id, self.radius, self.turns);
        (def, place)
    }
}

pub(crate) fn fmt_turns(t: f64) -> String {
    let s = format!("{t:.2}");
    s.trim_end_matches('0').trim_end_matches('.').replace('.', lang::point())
}

/// Add a helix starting from `from` (an open end, or any pose), with heights so
/// that the climb shows in the Altitudes mode. Returns the new part.
pub fn add_helix(layout: &mut Layout, scale: &str, h: &Helix, from: Pose, from_end: Option<crate::EndRef>) -> PartId {
    let (def, place) = h.part(scale, from);
    let id = layout.add_part(&Arc::new(def), place);
    let base = from_end
        .and_then(|e| layout.heights.iter().find(|m| m.part == e.part && m.end == e.end))
        .map_or(0.0, |m| m.height);
    layout.set_height(id, 0, base, from_end);
    layout.set_height(id, 1, base + h.total_rise(), None);
    id
}

// ------------------------------------------------------------------ parallel track

/// Track running alongside a part's main route at `distance` (left of the
/// travel from end 0 when positive), as world segments with the two outward end poses.
pub fn parallel(layout: &Layout, part: PartId, distance: f64) -> Option<(Vec<Segment>, Pose, Pose)> {
    let p = layout.part(part)?;
    let def = layout.def_of(p);
    if def.mover.is_some() {
        return None; // a bridge is not track to run beside
    }
    let route = def.routes.first()?;
    let ends = layout.world_ends(p);
    let start = *ends.first()?;
    let mut at = start.pos;
    let mut out = Vec::new();
    for &i in &route.segments {
        let seg = def.segments.get(i)?.transformed(&p.transform);
        let (a, b) = (seg.start_point(), seg.end_point());
        let forward = a.distance(at) <= b.distance(at);
        let len = seg.length();
        let (mid, t) = seg.point_and_tangent_at(len / 2.0);
        let travel = if forward { t } else { -t };
        let left = travel.perp();
        out.push(match seg {
            Segment::Line { a, b } => Segment::Line { a: a + left * distance, b: b + left * distance },
            Segment::Arc { center, radius, start, sweep } => {
                // moving left goes toward the centre when the left side faces it
                let toward = (center - mid).dot(left) > 0.0;
                let r = if toward { radius - distance } else { radius + distance };
                if r <= 1.0 {
                    return None;
                }
                Segment::Arc { center, radius: r, start, sweep }
            }
        });
        at = if forward { b } else { a };
    }
    // the far end of the route
    let far = ends.iter().copied().min_by(|x, y| x.pos.distance(at).total_cmp(&y.pos.distance(at)))?;
    let shift =
        |e: Pose, travel_heading: f64| Pose::new(e.pos + Vec2::from_angle(travel_heading).perp() * distance, e.heading);
    Some((out, shift(start, start.heading + PI), shift(far, far.heading)))
}

/// Lay track beside a part: the catalogue piece of that exact shape when there
/// is one, else flex track. Returns the new part.
pub fn add_parallel(layout: &mut Layout, part: PartId, distance: f64, candidates: &[Arc<PartDef>]) -> Option<PartId> {
    let (segs, a, b) = parallel(layout, part, distance)?;
    let src = layout.part(part)?;
    let def = layout.def_of(src);
    let (scale, layer, structure) = (def.scale.clone(), src.layer, src.structure);
    let len = crate::flex::length(&segs);
    let exact = candidates
        .iter()
        .filter(|c| c.scale == scale && c.ends.len() == 2 && c.routes.len() == 1)
        .filter(|c| (crate::flex::length(&c.segments) - len).abs() < 0.5)
        .find_map(|c| fit(c, &[a, b]).map(|(u, _)| (c.clone(), u)));
    let (def, place) = exact.unwrap_or_else(|| {
        let (d, p) = flex_part(&scale, &segs, a, b);
        (Arc::new(d), p)
    });
    let id = layout.add_part(&def, place);
    let p = layout.parts.last_mut()?;
    (p.layer, p.structure) = (layer, structure);
    Some(id)
}

/// Usual spacing between parallel tracks for a gauge (H0: 77,5 mm, as Trix/Märklin C-track).
pub fn track_spacing(gauge: f64) -> f64 {
    (gauge * 4.697 * 10.0).round() / 10.0
}

// ------------------------------------------------------------------ mirror

fn mirror_pose(p: Pose, axis: f64) -> Pose {
    Pose::new(Vec2::new(2.0 * axis - p.pos.x, p.pos.y), wrap_angle(PI - p.heading))
}

fn mirror_segment(s: &Segment, axis: f64) -> Segment {
    let m = |v: Vec2| Vec2::new(2.0 * axis - v.x, v.y);
    match *s {
        Segment::Line { a, b } => Segment::Line { a: m(a), b: m(b) },
        Segment::Arc { center, radius, start, sweep } => {
            Segment::Arc { center: m(center), radius, start: wrap_angle(PI - (start + sweep)), sweep }
        }
    }
}

/// A placement of `cand` whose ends land exactly on `targets`, in any order: also gives, for each
/// target, the end that lands on it.
fn fit(cand: &PartDef, targets: &[Pose]) -> Option<(Pose, Vec<usize>)> {
    if cand.ends.len() != targets.len() || cand.ends.is_empty() {
        return None;
    }
    let e0 = cand.ends[0];
    for t in targets {
        let heading = wrap_angle(t.heading - e0.heading);
        let u = Pose::new(t.pos - e0.pos.rotate(heading), heading);
        let mut lands: Vec<Option<usize>> = vec![None; targets.len()];
        let all = cand.ends.iter().enumerate().all(|(i, e)| {
            let w = u.apply_pose(*e);
            let same = |x: &Pose| x.pos.distance(w.pos) < 0.3 && geom::angle_diff(x.heading, w.heading).abs() < 1e-3;
            let k = (0..targets.len()).find(|&k| lands[k].is_none() && same(&targets[k]));
            k.map(|k| lands[k] = Some(i)).is_some()
        });
        if all && let Some(ends) = lands.into_iter().collect() {
            return Some((u, ends));
        }
    }
    None
}

/// Take what stands on a part over to the piece that replaces it: `ends[k]` is where end `k` went.
fn carry_over(layout: &mut Layout, id: PartId, old: &PartDef, new: &PartDef, ends: &[usize]) {
    let to = |e: usize| ends.get(e).copied().unwrap_or(e);
    let (was, now) = (paths_of(old), paths_of(new));
    // the ways through a part at one position, as pairs of ends
    let ways = |paths: &[PathDef], route: usize, to: &dyn Fn(usize) -> usize| {
        let mut v: Vec<(usize, Option<usize>)> = (paths.iter().filter(|p| p.route == route))
            .map(|p| match (to(p.from), p.to.map(to)) {
                (a, Some(b)) => (a.min(b), Some(a.max(b))),
                x => x,
            })
            .collect();
        v.sort_unstable();
        v
    };
    let position = |r: usize| {
        let want = ways(&was, r, &to);
        std::iter::once(r).chain(0..new.routes.len()).find(|&k| ways(&now, k, &|e| e) == want).unwrap_or(r)
    };
    for m in layout.heights.iter_mut().filter(|m| m.part == id) {
        m.end = to(m.end);
    }
    for s in layout.signals.iter_mut().filter(|s| s.part == id) {
        s.end = to(s.end);
    }
    for b in &mut layout.control.buttons {
        for o in b.on.iter_mut().chain(&mut b.off) {
            match o {
                Order::Signal { part, end, .. } if *part == id => *end = to(*end),
                Order::Turnout { part, position: p } if *part == id => *p = position(*p),
                _ => {}
            }
        }
    }
    for s in layout.control.sensors.iter_mut().filter(|s| s.part == id) {
        let Some(p) = was.get(s.path) else { continue };
        let (from, end) = (to(p.from), p.to.map(to));
        let same = |q: &PathDef| (q.from, q.to) == (from, end) || (end == Some(q.from) && q.to == Some(from));
        let route = position(p.route);
        let found = now.iter().position(|q| q.route == route && same(q)).or_else(|| now.iter().position(same));
        if let Some(i) = found {
            s.path = i;
            if now[i].from != from {
                s.s = (now[i].length - s.s).max(0.0);
            }
        }
    }
}

/// Mirror parts left to right about their centre. Sectional pieces are swapped
/// for their mirror twin from `candidates` (left turnout ↔ right turnout), with their
/// heights, signals, sensors and routes;
/// flex pieces are mirrored as they are. Returns how many could not be mirrored.
pub fn mirror(layout: &mut Layout, ids: &[PartId], candidates: &[Arc<PartDef>]) -> usize {
    let mut b = geom::Bounds::default();
    for id in ids {
        if let Some(p) = layout.part(*id) {
            b = b.union(layout.part_bounds(p));
        }
    }
    if b.is_empty() {
        return 0;
    }
    let axis = b.center().x;
    let mut pool: Vec<Arc<PartDef>> = layout.defs.values().cloned().collect();
    pool.extend(candidates.iter().cloned());
    let mut failed = 0;
    for id in ids {
        let Some(p) = layout.part(*id) else { continue };
        let Some(def) = layout.defs.get(&p.def).cloned() else { continue };
        let targets: Vec<Pose> = layout.world_ends(p).into_iter().map(|e| mirror_pose(e, axis)).collect();
        let (new_def, place, ends) = if def.system == crate::FLEX_SYSTEM && targets.len() == 2 {
            let world: Vec<Segment> =
                def.segments.iter().map(|s| mirror_segment(&s.transformed(&p.transform), axis)).collect();
            let (mut d, place) = flex_part(&def.scale, &world, targets[0], targets[1]);
            d.description = def.description.clone();
            (Arc::new(d), place, vec![0, 1])
        } else {
            // prefer the same system and scale, the same piece first (symmetric pieces)
            let same = |c: &&Arc<PartDef>| c.scale == def.scale && c.system == def.system;
            let order = std::iter::once(&def).chain(pool.iter().filter(same)).chain(pool.iter());
            let found = order
                .filter(|c| c.kind == def.kind && c.routes.len() == def.routes.len())
                .find_map(|c| fit(c, &targets).map(|(u, ends)| (c.clone(), u, ends)));
            match found {
                Some(x) => x,
                None => {
                    failed += 1;
                    continue;
                }
            }
        };
        layout.register(&new_def);
        if let Some(p) = layout.parts.iter_mut().find(|p| p.id == *id) {
            p.def = new_def.id.clone();
            p.transform = place;
        }
        carry_over(layout, *id, &def, &new_def, &ends);
    }
    layout.prune_defs();
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helix_climbs_round_and_ends_where_expected() {
        let h = Helix { radius: 400.0, turns: 2.25, rise: 90.0, left: true };
        let from = Pose::new(Vec2::new(0.0, 0.0), 0.0);
        let (segs, end) = h.segments(from);
        let len: f64 = segs.iter().map(Segment::length).sum();
        assert!((len - h.length()).abs() < 1e-6);
        // 2¼ turns left from heading east: a quarter turn round → heading north, at (400, 400)
        assert!(end.pos.distance(Vec2::new(400.0, 400.0)) < 1e-6, "{end:?}");
        assert!(geom::angle_diff(end.heading, FRAC_PI_2).abs() < 1e-9);
        assert!((h.grade() - 90.0 / (TAU * 400.0) * 100.0).abs() < 1e-9);
        // right-hand: mirror image
        let (_, e) = Helix { left: false, ..h }.segments(from);
        assert!(e.pos.distance(Vec2::new(400.0, -400.0)) < 1e-6);
        assert!(geom::angle_diff(e.heading, -FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn helix_part_has_heights_at_both_ends() {
        let mut l = Layout::default();
        let h = Helix { radius: 400.0, turns: 2.0, rise: 90.0, left: true };
        let id = add_helix(&mut l, "HO", &h, Pose::new(Vec2::new(900.0, 100.0), 0.0), None);
        let hs: Vec<f64> = l.heights.iter().filter(|m| m.part == id).map(|m| m.height).collect();
        assert_eq!(hs, vec![0.0, 180.0]);
        // its first end faces back, towards the track it continues
        let e = l.world_end(id, 0).unwrap();
        assert!(e.pos.distance(Vec2::new(900.0, 100.0)) < 1e-6 && geom::angle_diff(e.heading, PI).abs() < 1e-9);
        // a whole number of turns: both ends at the same spot, but never joined to itself
        let a = l.analyze();
        assert_eq!(a.joints.len(), 0);
    }

    #[test]
    fn approaches_join_a_whole_turn_helix_and_not_each_other() {
        let cat = trix();
        let straight = find(&cat, "62188");
        let mut l = Layout::default();
        // both approaches are laid before the helix: the order must not matter
        let from = Pose::new(Vec2::new(900.0, 100.0), 0.0);
        let below = l.attach_part(&straight, 1, from.reversed());
        let above = l.attach_part(&straight, 0, from);
        let h = Helix { radius: 400.0, turns: 2.0, rise: 90.0, left: true };
        let id = add_helix(&mut l, "HO", &h, from, None);
        let a = l.analyze();
        assert_eq!(a.joints.len(), 2, "{:?}", a.joints);
        for p in [below, above] {
            assert!(a.joints.iter().any(|(x, y, _)| [x.part, y.part].contains(&p) && [x.part, y.part].contains(&id)));
        }
    }

    fn trix() -> Vec<Arc<PartDef>> {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        catalog::Catalog::load(&p).unwrap().parts.into_iter().map(Arc::new).collect()
    }

    fn find(c: &[Arc<PartDef>], article: &str) -> Arc<PartDef> {
        c.iter().find(|d| d.article == article).unwrap().clone()
    }

    #[test]
    fn parallel_to_a_curve_is_the_next_radius() {
        let cat = trix();
        let mut l = Layout::default();
        let r1 = find(&cat, "62130");
        let id = l.add_part(&r1, Pose::new(Vec2::new(500.0, 100.0), 0.3));
        let (left, a, b) = parallel(&l, id, 77.5).unwrap();
        let (right, ..) = parallel(&l, id, -77.5).unwrap();
        let radius = |s: &[Segment]| if let Segment::Arc { radius, .. } = s[0] { radius } else { 0.0 };
        let mut rs = [radius(&left), radius(&right)];
        rs.sort_by(f64::total_cmp);
        assert!((rs[0] - 282.5).abs() < 0.01 && (rs[1] - 437.5).abs() < 0.01, "{rs:?}");
        // ends sit 77,5 mm beside the originals, facing the same way
        let e = l.world_ends(l.part(id).unwrap());
        assert!((a.pos.distance(e[0].pos) - 77.5).abs() < 0.01 && (b.pos.distance(e[1].pos) - 77.5).abs() < 0.01);
        assert!(geom::angle_diff(a.heading, e[0].heading).abs() < 1e-9);
        // and the segments start and end at those ends
        let (p0, p1) = (left[0].start_point(), left[0].end_point());
        assert!([p0, p1].iter().any(|p| p.distance(a.pos) < 0.01) && [p0, p1].iter().any(|p| p.distance(b.pos) < 0.01));
        assert_eq!(track_spacing(16.5), 77.5);
        // the catalogue has that very curve: use it rather than flex track
        let outer = if radius(&left) > radius(&right) { 77.5 } else { -77.5 };
        let new = add_parallel(&mut l, id, outer, &cat).unwrap();
        assert_eq!(l.def_of(l.part(new).unwrap()).article, "62230");
        let inner = add_parallel(&mut l, id, -outer, &cat).unwrap();
        assert_eq!(l.def_of(l.part(inner).unwrap()).system, crate::FLEX_SYSTEM);
    }

    #[test]
    fn mirroring_swaps_left_and_right_turnouts() {
        let cat = trix();
        let mut l = Layout::default();
        let left = find(&cat, "62611");
        let curve = find(&cat, "62130");
        let t = l.add_part(&left, Pose::new(Vec2::new(500.0, 300.0), 0.0));
        let target = l.world_end(t, 1).unwrap();
        let c = l.attach_part(&curve, 0, target);
        let joints = l.analyze().joints.len();
        assert_eq!(mirror(&mut l, &[t, c], &cat), 0);
        assert_eq!(l.def_of(l.part(t).unwrap()).article, "62612");
        assert_eq!(l.analyze().joints.len(), joints, "still joined");
        // mirroring twice puts everything back
        let before: Vec<Pose> = l.parts.iter().flat_map(|p| l.world_ends(p)).collect();
        for _ in 0..2 {
            mirror(&mut l, &[t, c], &cat);
        }
        let after: Vec<Pose> = l.parts.iter().flat_map(|p| l.world_ends(p)).collect();
        // (a symmetric piece may come back with its ends swapped)
        assert_eq!(before.len(), after.len());
        for x in &before {
            assert!(
                after
                    .iter()
                    .any(|y| x.pos.distance(y.pos) < 1e-3 && geom::angle_diff(x.heading, y.heading).abs() < 1e-6),
                "{x:?}"
            );
        }
    }

    #[test]
    fn fmt_turns_is_french() {
        assert_eq!(fmt_turns(2.25), "2,25");
        assert_eq!(fmt_turns(3.0), "3");
    }

    #[test]
    fn mirroring_takes_heights_signals_sensors_and_routes_along() {
        use crate::elevation::HeightMark;
        use crate::network::Network;
        let cat = trix();
        // a turnout, and pieces whose twin is themselves the other way round
        for article in ["62611", "62130", "62188", "62624"] {
            let mut l = Layout::default();
            let id = l.add_part(&find(&cat, article), Pose::new(Vec2::new(500.0, 300.0), 0.4));
            let ends = l.world_ends(l.part(id).unwrap());
            for end in 0..ends.len() {
                l.heights.push(HeightMark { part: id, end, height: end as f64 });
                l.toggle_signal(id, end);
                l.signals[end].closed = end == 1;
            }
            let net = Network::build(&l, &l.analyze());
            let node = &net.nodes[&id];
            let spots: Vec<Vec2> = (0..node.paths.len()).map(|p| node.point_at(p, true, 20.0).0).collect();
            for p in 0..spots.len() {
                l.control.add_sensor(id, p, 20.0);
            }
            let button = l.control.add_button(Vec2::ZERO);
            l.control.button_mut(button).unwrap().on = vec![Order::Signal { part: id, end: 0, closed: true }];
            let axis = l.part_bounds(l.part(id).unwrap()).center().x;

            assert_eq!(mirror(&mut l, &[id], &cat), 0, "{article}");
            let at = |p: Vec2| Vec2::new(2.0 * axis - p.x, p.y);
            for (k, e) in ends.iter().enumerate() {
                let m = l.heights.iter().find(|m| m.height == k as f64).unwrap();
                let now = l.world_end(id, m.end).unwrap();
                assert!(now.pos.distance(at(e.pos)) < 0.3, "{article}: height {k} at {now:?}");
                assert_eq!(l.signals[k].end, m.end, "{article}: signal {k}");
            }
            let Order::Signal { end, .. } = l.control.buttons[0].on[0] else { panic!() };
            assert_eq!(end, l.signals[0].end);
            let net = Network::build(&l, &l.analyze());
            for (s, was) in l.control.sensors.iter().zip(&spots) {
                let now = net.nodes[&id].point_at(s.path, true, s.s).0;
                assert!(now.distance(at(*was)) < 0.5, "{article}: sensor {} at {now:?}, not {:?}", s.id, at(*was));
            }
        }
    }
}
