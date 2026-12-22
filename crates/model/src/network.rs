//! The track network seen by trains: which way through each part, and what lies
//! beyond each end.
//!
//! Every part is cut into *paths*, one per way through it: a straight has one,
//! a turnout one per route, a crossing two, a bumper one that ends inside the
//! part. Paths are found geometrically from the part's routes, so every catalogue
//! part (and imported flex track) works without per-part knowledge.

use crate::{Analysis, EndRef, Layout, PartId};
use catalog::PartDef;
use geom::{Pose, Segment, Vec2};
use std::collections::HashMap;
use std::sync::Arc;

/// Segment endpoints closer than this belong to the same path (mm).
const CHAIN_TOL: f64 = 0.6;
/// Imperfect joints up to this size still carry trains (imported layouts have a few mm of play).
pub const LINK_GAP: f64 = 6.0;

/// One way through a part, in its local frame, from end `from` to end `to`.
#[derive(Debug, Clone, PartialEq)]
pub struct PathDef {
    pub from: usize,
    /// `None` for a path that stops inside the part (bumper).
    pub to: Option<usize>,
    /// Segments in travel order, with `true` when walked backwards.
    pub segs: Vec<(usize, bool)>,
    pub length: f64,
    /// Index of the route (turnout position) this path belongs to.
    pub route: usize,
}

impl PathDef {
    pub fn has_end(&self, e: usize) -> bool {
        self.from == e || self.to == Some(e)
    }
}

/// Every path through a part definition.
pub fn paths_of(def: &PartDef) -> Vec<PathDef> {
    if def.mover.is_some() {
        return bridge_paths(def);
    }
    let mut out: Vec<PathDef> = Vec::new();
    let near = |a: Vec2, b: Vec2| a.distance(b) < CHAIN_TOL;
    for (ri, route) in def.routes.iter().enumerate() {
        for (ei, end) in def.ends.iter().enumerate() {
            let mut used = vec![false; route.segments.len()];
            let mut at = end.pos;
            let mut segs = Vec::new();
            loop {
                let next = route.segments.iter().enumerate().find_map(|(k, &si)| {
                    let s = def.segments.get(si)?;
                    if used[k] {
                        None
                    } else if near(s.start_point(), at) {
                        Some((k, si, false))
                    } else if near(s.end_point(), at) {
                        Some((k, si, true))
                    } else {
                        None
                    }
                });
                let Some((k, si, rev)) = next else { break };
                used[k] = true;
                let s = &def.segments[si];
                at = if rev { s.start_point() } else { s.end_point() };
                segs.push((si, rev));
                if def.ends.iter().enumerate().any(|(j, e)| j != ei && near(e.pos, at)) {
                    break;
                }
            }
            if segs.is_empty() {
                continue;
            }
            let to = def.ends.iter().enumerate().find(|&(j, e)| j != ei && near(e.pos, at)).map(|(j, _)| j);
            // keep each way once: the reverse of a found path is the same path
            let dup = out
                .iter()
                .any(|p| p.route == ri && ((p.from == ei && p.to == to) || (Some(p.from) == to && p.to == Some(ei))));
            let reversed_elsewhere =
                out.iter().any(|p| Some(p.from) == to && p.to == Some(ei) && same_segments(&p.segs, &segs));
            if dup || reversed_elsewhere || (to.is_none() && def.ends.len() > 1) {
                continue;
            }
            let length = segs.iter().map(|&(si, _)| def.segments[si].length()).sum();
            out.push(PathDef { from: ei, to, segs, length, route: ri });
        }
    }
    out
}

/// Turntable / traverser: one path per bridge position (path index = route index),
/// across the whole bridge. With an exit at one end only, the path stops at the other.
fn bridge_paths(def: &PartDef) -> Vec<PathDef> {
    let Some(m) = &def.mover else { return Vec::new() };
    m.positions()
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let length = p.track.length();
            match (p.at_start, p.at_end) {
                (Some(a), b) => PathDef { from: a, to: b, segs: vec![(i, false)], length, route: i },
                (None, Some(b)) => PathDef { from: b, to: None, segs: vec![(i, true)], length, route: i },
                (None, None) => PathDef { from: 0, to: None, segs: vec![(i, false)], length, route: i },
            }
        })
        .collect()
}

fn same_segments(a: &[(usize, bool)], b: &[(usize, bool)]) -> bool {
    let mut x: Vec<usize> = a.iter().map(|s| s.0).collect();
    let mut y: Vec<usize> = b.iter().map(|s| s.0).collect();
    x.sort_unstable();
    y.sort_unstable();
    x == y
}

/// A part as the network sees it.
#[derive(Debug, Clone)]
pub struct Node {
    pub transform: Pose,
    pub def: Arc<PartDef>,
    pub paths: Arc<Vec<PathDef>>,
    /// Number of turnout positions (routes); > 1 means it can be thrown.
    pub positions: usize,
    /// Turntable or traverser: trains only get on along the bridge's position.
    pub bridge: bool,
    pub gauge: f64,
}

impl Node {
    /// World point and unit direction of travel at `s` along path `pi`,
    /// walked forwards (`from` → `to`) or backwards.
    pub fn point_at(&self, pi: usize, forward: bool, s: f64) -> (Vec2, Vec2) {
        let p = &self.paths[pi];
        let s = if forward { s } else { p.length - s }.clamp(0.0, p.length);
        let mut left = s;
        let mut res = (Vec2::ZERO, Vec2::new(1.0, 0.0));
        for (k, &(si, rev)) in p.segs.iter().enumerate() {
            let seg = &self.def.segments[si];
            let l = seg.length();
            if left <= l || k + 1 == p.segs.len() {
                let left = left.min(l);
                let (pt, t) = if rev {
                    let (pt, t) = seg.point_and_tangent_at(l - left);
                    (pt, -t)
                } else {
                    seg.point_and_tangent_at(left)
                };
                res = (pt, t);
                break;
            }
            left -= l;
        }
        let (pt, t) = res;
        let t = if forward { t } else { -t };
        (self.transform.apply(pt), t.rotate(self.transform.heading))
    }

    /// World segments of a path.
    pub fn path_segments(&self, pi: usize) -> Vec<Segment> {
        self.paths[pi].segs.iter().map(|&(si, _)| self.def.segments[si].transformed(&self.transform)).collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Network {
    pub nodes: HashMap<PartId, Node>,
    /// What each end is connected to.
    pub links: HashMap<EndRef, EndRef>,
}

impl Network {
    pub fn build(layout: &Layout, analysis: &Analysis) -> Network {
        let mut cache: HashMap<&str, Arc<Vec<PathDef>>> = HashMap::new();
        let mut nodes = HashMap::new();
        for p in &layout.parts {
            let def = layout.defs[&p.def].clone();
            let paths = cache.entry(p.def.as_str()).or_insert_with(|| Arc::new(paths_of(&def))).clone();
            let positions = def.routes.len();
            let gauge = catalog::gauge_mm(&def.scale);
            let bridge = def.mover.is_some();
            nodes.insert(p.id, Node { transform: p.transform, def, paths, positions, gauge, bridge });
        }
        let mut links = HashMap::new();
        for (a, b, _) in &analysis.joints {
            links.insert(*a, *b);
            links.insert(*b, *a);
        }
        for g in analysis.gaps.iter().filter(|g| g.distance <= LINK_GAP && g.angle < 0.05) {
            links.entry(g.a).or_insert(g.b);
            links.entry(g.b).or_insert(g.a);
        }
        Network { nodes, links }
    }

    pub fn path(&self, step: Step) -> Option<&PathDef> {
        self.nodes.get(&step.part)?.paths.get(step.path)
    }

    pub fn length(&self, step: Step) -> f64 {
        self.path(step).map_or(0.0, |p| p.length)
    }

    /// End through which a step leaves its part (`None`: dead end inside the part).
    pub fn exit(&self, step: Step) -> Option<EndRef> {
        let p = self.path(step)?;
        let e = if step.forward { p.to? } else { p.from };
        Some(EndRef { part: step.part, end: e })
    }

    /// End through which a step enters its part.
    pub fn entry(&self, step: Step) -> Option<EndRef> {
        let p = self.path(step)?;
        let e = if step.forward { p.from } else { p.to? };
        Some(EndRef { part: step.part, end: e })
    }

    /// The step a train takes after `step`, given the turnout positions.
    /// Entering a turnout from a branch always goes through (the turnout is
    /// trailed); `trailed` reports the position it needs.
    pub fn next(&self, step: Step, positions: &dyn Fn(PartId) -> usize) -> Option<(Step, Option<usize>)> {
        let exit = self.exit(step)?;
        let into = *self.links.get(&exit)?;
        self.enter(into, positions)
    }

    /// The step taken when entering a part at `into`.
    pub fn enter(&self, into: EndRef, positions: &dyn Fn(PartId) -> usize) -> Option<(Step, Option<usize>)> {
        let node = self.nodes.get(&into.part)?;
        let mut candidates = node.paths.iter().enumerate().filter(|(_, p)| p.has_end(into.end)).peekable();
        let first = *candidates.peek()?;
        let want = positions(into.part);
        let all: Vec<(usize, &PathDef)> = candidates.collect();
        if node.bridge {
            // the bridge is lined up with this exit, or the track ends at the pit
            let (pi, p) = all.iter().copied().find(|(_, p)| p.route == want)?;
            return Some((Step { part: into.part, path: pi, forward: p.from == into.end }, None));
        }
        let (pi, p) = all.iter().copied().find(|(_, p)| p.route == want).unwrap_or(first);
        let forward = p.from == into.end;
        let thrown = (node.positions > 1 && p.route != want).then_some(p.route);
        Some((Step { part: into.part, path: pi, forward }, thrown))
    }

    /// Nearest point on any path to `at`: the step (walked forwards) and distance along it.
    pub fn locate(&self, at: Vec2, max_dist: f64) -> Option<(Step, f64)> {
        let mut best: Option<(f64, Step, f64)> = None;
        for (&id, node) in &self.nodes {
            for (pi, p) in node.paths.iter().enumerate() {
                let n = (p.length / 4.0).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let s = p.length * k as f64 / n as f64;
                    let (pt, _) = node.point_at(pi, true, s);
                    let d = pt.distance(at);
                    if d <= max_dist && best.is_none_or(|b| d < b.0) {
                        best = Some((d, Step { part: id, path: pi, forward: true }, s));
                    }
                }
            }
        }
        best.map(|(_, st, s)| (st, s))
    }
}

/// A part walked along one of its paths, in one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Step {
    pub part: PartId,
    pub path: usize,
    pub forward: bool,
}

impl Step {
    pub fn reversed(self) -> Step {
        Step { forward: !self.forward, ..self }
    }
}
