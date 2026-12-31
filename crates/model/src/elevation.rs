//! Track heights, grades and clearances.
//!
//! The user fixes the height of a few joints; every other joint gets the height
//! that gives an even grade between fixed points (a weighted average of its
//! neighbours by track distance, which is exactly linear interpolation along a
//! line of track). From that come the grade of each piece, the profile along a
//! route, and the clearance wherever two tracks cross.

use crate::network::{Network, Step};
use crate::{EndRef, Layout, PartId, Structure};
use geom::{Bounds, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A height fixed by the user at one end of a part (and so at its joint).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeightMark {
    pub part: PartId,
    pub end: usize,
    /// Rail-top height above the table (mm).
    pub height: f64,
}

/// Limits used to flag problems; saved with the layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReliefSettings {
    /// Steepest acceptable grade (%).
    pub max_grade: f64,
    /// Smallest rail-to-rail height difference where tracks cross (mm); `None`: from the scale.
    pub min_clearance: Option<f64>,
}

impl Default for ReliefSettings {
    fn default() -> Self {
        ReliefSettings { max_grade: 3.0, min_clearance: None }
    }
}

/// Usual rail-to-rail clearance for a gauge: loading gauge plus the upper deck (H0: 76 mm).
pub fn default_clearance(gauge: f64) -> f64 {
    (gauge * 4.6).round()
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathGrade {
    pub part: PartId,
    pub path: usize,
    pub from_h: f64,
    pub to_h: f64,
    pub length: f64,
}

impl PathGrade {
    /// Grade in % (positive uphill from `from` to `to`).
    pub fn grade(&self) -> f64 {
        if self.length > 0.0 { (self.to_h - self.from_h) / self.length * 100.0 } else { 0.0 }
    }
}

/// Two tracks crossing in plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Crossing {
    pub at: Vec2,
    pub lower: PartId,
    pub upper: PartId,
    /// Rail-to-rail height difference (mm).
    pub clearance: f64,
    pub too_low: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Elevations {
    node_of: HashMap<EndRef, usize>,
    pub height: Vec<f64>,
    pub fixed: Vec<bool>,
    /// World position of each node (a joint or a free end).
    pub pos: Vec<Vec2>,
    /// One end of the parts meeting at each node, to address it.
    pub end_of: Vec<EndRef>,
    pub grades: Vec<PathGrade>,
    pub crossings: Vec<Crossing>,
    pub clearance: f64,
}

impl Elevations {
    pub fn compute(layout: &Layout, net: &Network) -> Elevations {
        let mut e = Elevations::default();
        // nodes: ends joined together share one
        for p in &layout.parts {
            for (i, pose) in layout.world_ends(p).into_iter().enumerate() {
                let r = EndRef { part: p.id, end: i };
                if e.node_of.contains_key(&r) {
                    continue;
                }
                let n = e.pos.len();
                e.pos.push(pose.pos);
                e.end_of.push(r);
                e.node_of.insert(r, n);
                if let Some(other) = net.links.get(&r) {
                    e.node_of.insert(*other, n);
                }
            }
        }
        let n = e.pos.len();
        e.height = vec![0.0; n];
        e.fixed = vec![false; n];
        for m in &layout.heights {
            if let Some(&k) = e.node_of.get(&EndRef { part: m.part, end: m.end }) {
                e.height[k] = m.height;
                e.fixed[k] = true;
            }
        }
        // edges: every way through every part
        let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        let mut edges = Vec::new();
        for (&id, node) in &net.nodes {
            for (pi, p) in node.paths.iter().enumerate() {
                let Some(to) = p.to else { continue };
                let (Some(&a), Some(&b)) =
                    (e.node_of.get(&EndRef { part: id, end: p.from }), e.node_of.get(&EndRef { part: id, end: to }))
                else {
                    continue;
                };
                if a != b && p.length > 1e-6 {
                    adj[a].push((b, p.length));
                    adj[b].push((a, p.length));
                }
                edges.push((id, pi, a, b, p.length));
            }
        }
        // free nodes take the distance-weighted mean of their neighbours (SOR)
        for _ in 0..20_000 {
            let mut change: f64 = 0.0;
            for k in 0..n {
                if e.fixed[k] || adj[k].is_empty() {
                    continue;
                }
                let (mut num, mut den) = (0.0, 0.0);
                for &(m, len) in &adj[k] {
                    num += e.height[m] / len;
                    den += 1.0 / len;
                }
                let target = num / den;
                let next = e.height[k] + 1.7 * (target - e.height[k]);
                change = change.max((next - e.height[k]).abs());
                e.height[k] = next;
            }
            if change < 1e-7 {
                break;
            }
        }
        e.grades = edges
            .iter()
            .map(|&(part, path, a, b, length)| PathGrade { part, path, from_h: e.height[a], to_h: e.height[b], length })
            .collect();
        let gauge = layout.parts.first().map_or(16.5, |p| catalog::gauge_mm(&layout.def_of(p).scale));
        e.clearance = layout.relief.min_clearance.unwrap_or_else(|| default_clearance(gauge));
        e.crossings = e.find_crossings(net);
        e
    }

    pub fn node(&self, r: EndRef) -> Option<usize> {
        self.node_of.get(&r).copied()
    }

    pub fn height_at(&self, r: EndRef) -> f64 {
        self.node(r).map_or(0.0, |k| self.height[k])
    }

    pub fn is_fixed(&self, r: EndRef) -> bool {
        self.node(r).is_some_and(|k| self.fixed[k])
    }

    /// Height at `s` mm along path `path` of `part`, from its `from` end.
    pub fn height_along(&self, part: PartId, path: usize, s: f64) -> f64 {
        self.grades
            .iter()
            .find(|g| g.part == part && g.path == path)
            .map_or(0.0, |g| g.from_h + (g.to_h - g.from_h) * (s / g.length.max(1e-9)).clamp(0.0, 1.0))
    }

    pub fn max_grade(&self) -> f64 {
        self.grades.iter().map(|g| g.grade().abs()).fold(0.0, f64::max)
    }

    pub fn top(&self) -> f64 {
        self.height.iter().copied().fold(0.0, f64::max)
    }

    pub fn is_flat(&self) -> bool {
        self.height.iter().all(|h| h.abs() < 1e-9)
    }

    /// Mean height of a part (for drawing upper tracks last).
    pub fn part_height(&self, part: PartId, ends: usize) -> f64 {
        if ends == 0 {
            return 0.0;
        }
        (0..ends).map(|end| self.height_at(EndRef { part, end })).sum::<f64>() / ends as f64
    }

    fn find_crossings(&self, net: &Network) -> Vec<Crossing> {
        // centre line of every path as a polyline with distances
        struct Line {
            part: PartId,
            path: usize,
            pts: Vec<(Vec2, f64)>,
            bounds: Bounds,
        }
        let mut lines = Vec::new();
        for (&id, node) in &net.nodes {
            for pi in 0..node.paths.len() {
                let mut pts = Vec::new();
                let mut s0 = 0.0;
                for seg in node.path_segments(pi) {
                    let mut seg_pts = seg.points(0.5);
                    // walk each segment the way the path does
                    let forward_start = node.point_at(pi, true, s0).0;
                    if seg_pts.last().is_some_and(|l| l.distance(forward_start) < seg_pts[0].distance(forward_start)) {
                        seg_pts.reverse();
                    }
                    let len = seg.length();
                    let k = seg_pts.len().max(2) - 1;
                    for (j, p) in seg_pts.into_iter().enumerate() {
                        pts.push((p, s0 + len * j as f64 / k as f64));
                    }
                    s0 += len;
                }
                let mut bounds = Bounds::EMPTY;
                pts.iter().for_each(|(p, _)| bounds.include(*p));
                lines.push(Line { part: id, path: pi, pts, bounds });
            }
        }
        // the map gives them in any order: the list must not change from one look to the next
        lines.sort_by_key(|l| (l.part, l.path));
        // the end of a part that stands at a point
        let end_near = |part: PartId, p: Vec2| {
            (0..net.nodes[&part].def.ends.len())
                .map(|end| EndRef { part, end })
                .find(|r| self.node(*r).is_some_and(|k| self.pos[k].distance(p) < 2.0))
        };
        let linked = |a: EndRef, b: PartId| net.links.get(&a).is_some_and(|o| o.part == b);
        // where the tracks of two parts meet without crossing: at their joint, or where one of them ends
        let meet = |a: PartId, b: PartId, p: Vec2| {
            let (x, y) = (end_near(a, p), end_near(b, p));
            let stops = |e: Option<EndRef>| e.is_some_and(|e| !net.links.contains_key(&e));
            stops(x) || stops(y) || (y.is_some() && x.is_some_and(|x| linked(x, b)))
        };
        // the same track: one part, or the next one when the crossing falls on their joint
        let same_track = |a: PartId, b: PartId, p: Vec2| a == b || end_near(a, p).is_some_and(|e| linked(e, b));
        let mut out: Vec<Crossing> = Vec::new();
        for i in 0..lines.len() {
            for j in i + 1..lines.len() {
                let (a, b) = (&lines[i], &lines[j]);
                if a.part == b.part || !overlaps(a.bounds, b.bounds) {
                    continue;
                }
                for wa in a.pts.windows(2) {
                    for wb in b.pts.windows(2) {
                        let Some((ta, tb)) = intersect(wa[0].0, wa[1].0, wb[0].0, wb[1].0) else { continue };
                        let at = wa[0].0.lerp(wa[1].0, ta);
                        let known = |c: &Crossing| {
                            let same = |x, y| same_track(x, y, at);
                            c.at.distance(at) < 5.0
                                && ((same(c.lower, a.part) && same(c.upper, b.part))
                                    || (same(c.lower, b.part) && same(c.upper, a.part)))
                        };
                        if meet(a.part, b.part, at) || out.iter().any(known) {
                            continue;
                        }
                        let ha = self.height_along(a.part, a.path, wa[0].1 + (wa[1].1 - wa[0].1) * ta);
                        let hb = self.height_along(b.part, b.path, wb[0].1 + (wb[1].1 - wb[0].1) * tb);
                        let (lower, upper) = if ha <= hb { (a.part, b.part) } else { (b.part, a.part) };
                        let clearance = (ha - hb).abs();
                        out.push(Crossing { at, lower, upper, clearance, too_low: clearance < self.clearance });
                    }
                }
            }
        }
        out
    }

    /// The crossings to report. On a layout with heights, those too low. On a flat one, tracks that
    /// cross on the same level, unless one was said to run on a bridge or in a tunnel: its heights are
    /// still to come.
    pub fn faults(&self, layout: &Layout) -> Vec<&Crossing> {
        let flat = layout.heights.is_empty();
        let apart = |id: PartId| layout.part(id).is_some_and(|p| p.structure != Structure::default());
        self.crossings.iter().filter(|c| c.too_low && !(flat && (apart(c.lower) || apart(c.upper)))).collect()
    }

    /// Heights along the way a train would go from `start`, until the track
    /// ends, loops back or `max_len` is reached: (distance, height, fixed node?).
    pub fn profile(
        &self,
        net: &Network,
        start: Step,
        positions: &dyn Fn(PartId) -> usize,
        max_len: f64,
    ) -> Vec<(f64, f64, bool)> {
        let mut out = Vec::new();
        let mut step = start;
        let mut d = 0.0;
        let mut seen = std::collections::HashSet::new();
        if let Some(entry) = net.entry(step) {
            out.push((0.0, self.height_at(entry), self.is_fixed(entry)));
        }
        while seen.insert(step) && d < max_len {
            let len = net.length(step);
            d += len;
            match net.exit(step) {
                Some(exit) => out.push((d, self.height_at(exit), self.is_fixed(exit))),
                None => break,
            }
            match net.next(step, positions) {
                Some((next, _)) => step = next,
                None => break,
            }
        }
        out
    }
}

fn overlaps(a: Bounds, b: Bounds) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

/// Intersection of segments p1p2 and q1q2, their very ends included: parameters along each.
fn intersect(p1: Vec2, p2: Vec2, q1: Vec2, q2: Vec2) -> Option<(f64, f64)> {
    let r = p2 - p1;
    let s = q2 - q1;
    let den = r.cross(s);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (q1 - p1).cross(s) / den;
    let u = (q1 - p1).cross(r) / den;
    // a hair of play, or a track over the joint of another could slip between the two pieces
    let on = |t: f64, along: Vec2| {
        let play = 1e-3 / along.length();
        (-play..=1.0 + play).contains(&t)
    };
    (on(t, r) && on(u, s)).then(|| (t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
}

impl Layout {
    /// Fix the height of the joint at `part`/`end` (both sides of the joint share it).
    pub fn set_height(&mut self, part: PartId, end: usize, height: f64, partner: Option<EndRef>) {
        self.heights.retain(|m| {
            !((m.part == part && m.end == end) || partner.is_some_and(|p| p.part == m.part && p.end == m.end))
        });
        self.heights.push(HeightMark { part, end, height });
    }

    /// Let the joint's height be computed again.
    pub fn clear_height(&mut self, part: PartId, end: usize, partner: Option<EndRef>) {
        self.heights.retain(|m| {
            !((m.part == part && m.end == end) || partner.is_some_and(|p| p.part == m.part && p.end == m.end))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};
    use catalog::{Catalog, PartDef};
    use std::sync::Arc;

    fn layout(t: Template) -> Layout {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&p).unwrap();
        let mut l = Layout::default();
        build(&mut l, t, |k: &str| -> Option<Arc<PartDef>> {
            cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new)
        })
        .unwrap();
        l
    }

    fn elev(l: &Layout) -> (Network, Elevations) {
        let net = Network::build(l, &l.analyze());
        let e = Elevations::compute(l, &net);
        (net, e)
    }

    #[test]
    fn flat_by_default() {
        let l = layout(Template::Oval);
        let (_, e) = elev(&l);
        assert!(e.is_flat());
        assert_eq!(e.max_grade(), 0.0);
        assert_eq!(e.pos.len(), 20, "one node per joint");
        assert_eq!(e.clearance, 76.0);
    }

    #[test]
    fn heights_between_fixed_points_give_an_even_grade() {
        let mut l = layout(Template::Oval);
        // fix two joints half way round from each other
        let (a, b) = (l.parts[0].id, l.parts[10].id);
        l.set_height(a, 0, 0.0, None);
        l.set_height(b, 0, 60.0, None);
        let (net, e) = elev(&l);
        // both ways round are the same length here: every piece climbs at the same rate
        let total: f64 = net.nodes.values().map(|n| n.paths[0].length).sum();
        let expect = 60.0 / (total / 2.0) * 100.0;
        for g in &e.grades {
            assert!((g.grade().abs() - expect).abs() < 1e-4, "{} vs {expect}", g.grade());
        }
        assert!((e.max_grade() - expect).abs() < 1e-4);
        assert!((e.top() - 60.0).abs() < 1e-9);
    }

    #[test]
    fn a_figure_eight_crossing_reports_its_clearance() {
        // two straights crossing at right angles, one raised
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&p).unwrap();
        let s = Arc::new(cat.parts.iter().find(|p| p.article == "62188").unwrap().clone());
        let mut l = Layout::default();
        let a = l.add_part(&s, geom::Pose::new(Vec2::new(0.0, 0.0), 0.0));
        let b = l.add_part(&s, geom::Pose::new(Vec2::new(94.0, -94.0), std::f64::consts::FRAC_PI_2));
        l.set_height(b, 0, 50.0, None);
        l.set_height(b, 1, 50.0, None);
        let (_, e) = elev(&l);
        assert_eq!(e.crossings.len(), 1);
        let c = &e.crossings[0];
        assert_eq!((c.lower, c.upper), (a, b));
        assert!((c.clearance - 50.0).abs() < 1e-6);
        assert!(c.too_low, "50 mm is not enough in H0");
        l.set_height(b, 0, 90.0, None);
        l.set_height(b, 1, 90.0, None);
        let (_, e) = elev(&l);
        assert!(!e.crossings[0].too_low);
    }

    #[test]
    fn a_profile_follows_the_track() {
        let mut l = layout(Template::Oval);
        let a = l.parts[0].id;
        l.set_height(a, 0, 40.0, None);
        let (net, e) = elev(&l);
        let start = Step { part: a, path: 0, forward: true };
        let prof = e.profile(&net, start, &|_| 0, 100_000.0);
        assert_eq!(prof.len(), 21, "back to the start after 20 pieces");
        assert!((prof[0].1 - 40.0).abs() < 1e-9 && prof[0].2);
        assert!(prof.windows(2).all(|w| w[1].0 > w[0].0));
    }

    #[test]
    fn marks_are_shared_by_both_sides_of_a_joint_and_saved() {
        let mut l = layout(Template::Oval);
        let a = l.analyze();
        let (x, y, _) = a.joints[3];
        l.set_height(x.part, x.end, 30.0, Some(y));
        l.set_height(y.part, y.end, 45.0, Some(x));
        assert_eq!(l.heights.len(), 1, "setting one side replaces the other");
        let (_, e) = elev(&l);
        assert_eq!(e.height_at(x), 45.0);
        let back = Layout::from_json(&l.to_json()).unwrap();
        assert_eq!(back.heights, l.heights);
        l.remove(&[y.part]);
        assert!(l.heights.is_empty());
    }

    fn straight() -> Arc<PartDef> {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        Arc::new(Catalog::load(&p).unwrap().parts.into_iter().find(|p| p.article == "62188").unwrap())
    }

    /// A straight through `at` at half its length, on a level of its own.
    fn across(l: &mut Layout, at: Vec2, heading: f64, height: f64) -> PartId {
        let s = straight();
        let half = s.ends[1].pos.length() / 2.0;
        let id = l.add_part(&s, geom::Pose::new(at - Vec2::from_angle(heading) * half, heading));
        l.set_height(id, 0, height, None);
        l.set_height(id, 1, height, None);
        id
    }

    #[test]
    fn three_tracks_at_one_point_are_three_crossings() {
        let mut l = Layout::default();
        let at = Vec2::new(300.0, 300.0);
        let ids = [(0.0, 0.0), (1.0, 40.0), (2.0, 100.0)].map(|(a, h)| across(&mut l, at, a, h));
        let first = elev(&l).1.crossings;
        let found: Vec<_> = first.iter().map(|c| (c.lower, c.upper, c.clearance.round(), c.too_low)).collect();
        let want = [(ids[0], ids[1], 40.0, true), (ids[0], ids[2], 100.0, false), (ids[1], ids[2], 60.0, true)];
        assert_eq!(found, want);
        for _ in 0..20 {
            assert_eq!(elev(&l).1.crossings, first, "the same list at every look");
        }
    }

    #[test]
    fn a_track_over_a_joint_is_one_crossing() {
        let s = straight();
        let mut l = Layout::default();
        let a = l.add_part(&s, geom::Pose::new(Vec2::new(0.0, 300.0), 0.0));
        let joint = l.world_end(a, 1).unwrap();
        let b = l.attach_part(&s, 0, joint);
        assert!(elev(&l).1.crossings.is_empty(), "a joint is no crossing");
        let over = across(&mut l, joint.pos, 1.2, 50.0);
        let c = elev(&l).1.crossings;
        assert_eq!(c.len(), 1, "{c:?}");
        assert!([a, b].contains(&c[0].lower) && c[0].upper == over && c[0].too_low);
        // joint over joint
        l.remove(&[over]);
        let up = Vec2::from_angle(1.2);
        let c0 = l.add_part(&s, geom::Pose::new(joint.pos - up * s.ends[1].pos.length(), 1.2));
        let far = l.world_end(c0, 1).unwrap();
        let c1 = l.attach_part(&s, 0, far);
        for id in [c0, c1] {
            l.set_height(id, 0, 50.0, None);
            l.set_height(id, 1, 50.0, None);
        }
        // analysis joins two of the four ends at most twice over: tell the levels apart by hand
        let mut a4 = l.analyze();
        a4.joints = vec![
            (EndRef { part: a, end: 1 }, EndRef { part: b, end: 0 }, joint.pos),
            (EndRef { part: c0, end: 1 }, EndRef { part: c1, end: 0 }, joint.pos),
        ];
        a4.gaps.clear();
        let net = Network::build(&l, &a4);
        let c = Elevations::compute(&l, &net).crossings;
        assert_eq!(c.len(), 1, "{c:?}");
        // a track that only comes up to another one does not cross it
        let mut l = Layout::default();
        let mid = Vec2::new(300.0, 300.0);
        across(&mut l, mid, 0.0, 0.0);
        l.add_part(&s, geom::Pose::new(mid, std::f64::consts::FRAC_PI_2));
        assert!(elev(&l).1.crossings.is_empty());
    }
}
