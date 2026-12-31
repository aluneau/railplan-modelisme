//! The room vehicles need: what a long car sweeps in the curves, and where two tracks are too close.

use crate::elevation::Elevations;
use crate::network::{Network, Step};
use crate::{EndRef, Layout, PartId};
use geom::Vec2;
use std::collections::{HashMap, HashSet};

/// The car to make room for (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Car {
    pub length: f64,
    pub width: f64,
}

impl Car {
    /// Over the pivots of the bogies, where the car sits on the track.
    pub fn wheelbase(&self) -> f64 {
        self.length * 0.72
    }
    /// A main line coach, 26.4 m long and 3 m wide.
    pub fn coach(ratio: f64) -> Car {
        Car { length: 26_400.0 / ratio, width: 3_000.0 / ratio }
    }
}

/// What a car sweeps all along the track.
#[derive(Debug, Clone, Default)]
pub struct Envelope {
    /// The car's outline at every step.
    pub outlines: Vec<[Vec2; 4]>,
    /// Places where cars on two tracks would touch.
    pub clashes: Vec<Vec2>,
}

/// The point `d` further on from `s` along a step, and whether there is track that far.
fn along(net: &Network, mut step: Step, mut s: f64, mut d: f64) -> (Vec2, bool) {
    loop {
        let len = net.length(step);
        if s + d <= len {
            return (net.nodes[&step.part].point_at(step.path, step.forward, s + d).0, true);
        }
        d -= len - s;
        match net.next(step, &|_| 0) {
            Some((n, _)) => (step, s) = (n, 0.0),
            None => {
                let (p, t) = net.nodes[&step.part].point_at(step.path, step.forward, len);
                return (p + t * d, false);
            }
        }
    }
}

fn outline(front: Vec2, rear: Vec2, car: &Car) -> [Vec2; 4] {
    let u = (front - rear).normalized();
    let (c, n) = (front.lerp(rear, 0.5), u.perp() * (car.width / 2.0));
    let l = u * (car.length / 2.0);
    [c + l + n, c - l + n, c - l - n, c + l - n]
}

fn overlap(a: &[Vec2; 4], b: &[Vec2; 4]) -> bool {
    let apart = |a: &[Vec2; 4], b: &[Vec2; 4]| {
        [(a[0] - a[1]).normalized(), (a[1] - a[2]).normalized()].into_iter().any(|axis| {
            let span = |q: &[Vec2; 4]| {
                q.iter().map(|p| p.dot(axis)).fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)))
            };
            let ((a0, a1), (b0, b1)) = (span(a), span(b));
            a1 <= b0 || b1 <= a0
        })
    };
    !apart(a, b) && !apart(b, a)
}

/// Pieces that can be reached from one within a distance along the track.
fn within(net: &Network, from: PartId, reach: f64) -> HashSet<PartId> {
    let mut seen: HashMap<PartId, f64> = HashMap::from([(from, 0.0)]);
    let mut todo = vec![(from, 0.0)];
    while let Some((id, d)) = todo.pop() {
        for e in 0..net.nodes.get(&id).map_or(0, |n| n.def.ends.len()) {
            let Some(to) = net.links.get(&EndRef { part: id, end: e }) else { continue };
            let after = if id == from { 0.0 } else { d + net.nodes[&id].def.length() };
            if after <= reach && seen.get(&to.part).is_none_or(|x| after < *x) {
                seen.insert(to.part, after);
                todo.push((to.part, after));
            }
        }
    }
    seen.into_keys().collect()
}

pub fn envelope(layout: &Layout, net: &Network, heights: &Elevations, car: &Car) -> Envelope {
    let mut out = Envelope::default();
    // whose track it is, and whether a car can stand there: not across a buffer stop
    let mut owner: Vec<(PartId, bool)> = Vec::new();
    let half = car.wheelbase() / 2.0;
    for p in layout.parts.iter().filter(|p| layout.layer_visible(p.layer)) {
        let Some(node) = net.nodes.get(&p.id).filter(|n| !n.bridge) else { continue };
        for (pi, path) in node.paths.iter().enumerate() {
            let n = (path.length / (car.length / 12.0)).ceil().max(1.0) as usize;
            let step = Step { part: p.id, path: pi, forward: true };
            for k in 0..=n {
                let s = path.length * k as f64 / n as f64;
                let back = (step.reversed(), path.length - s);
                let front = along(net, step, s, half).0;
                let rear = along(net, back.0, back.1, half).0;
                out.outlines.push(outline(front, rear, car));
                let nose = car.length / 2.0 - 1.0;
                owner.push((p.id, along(net, step, s, nose).1 && along(net, back.0, back.1, nose).1));
            }
        }
    }
    // a car never stands across a buffer stop; pieces all too short for one are shown all the same
    if owner.iter().any(|o| o.1) {
        let mut fits = owner.iter().map(|o| o.1);
        out.outlines.retain(|_| fits.next().unwrap());
        owner.retain(|o| o.1);
    }
    // compare only what is close: outlines sorted into squares as wide as a car is long
    let mid = |q: &[Vec2; 4]| q[0].lerp(q[2], 0.5);
    let key = |p: Vec2| ((p.x / car.length).floor() as i64, (p.y / car.length).floor() as i64);
    let mut squares: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, q) in out.outlines.iter().enumerate() {
        squares.entry(key(mid(q))).or_default().push(i);
    }
    let mut near: HashMap<PartId, HashSet<PartId>> = HashMap::new();
    let height = |id: PartId| heights.part_height(id, net.nodes[&id].def.ends.len());
    for (i, q) in out.outlines.iter().enumerate() {
        let (x, y) = key(mid(q));
        for j in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (x + a, y + b))).filter_map(|k| squares.get(&k)).flatten()
        {
            let ((a, fits), (b, other_fits)) = (owner[i], owner[*j]);
            if *j <= i || !fits || !other_fits || a == b || !overlap(q, &out.outlines[*j]) {
                continue;
            }
            // tracks that part at a turnout are close for a while, as they must be
            if near.entry(a).or_insert_with(|| within(net, a, car.length * 1.5)).contains(&b) {
                continue;
            }
            // the height the user asks for where tracks cross, less the deck of the bridge
            let usual = || crate::elevation::default_clearance(net.nodes[&a].gauge);
            if (height(a) - height(b)).abs() > layout.relief.min_clearance.unwrap_or_else(usual) * 0.7 {
                continue;
            }
            let at = mid(q).lerp(mid(&out.outlines[*j]), 0.5);
            if out.clashes.iter().all(|c| c.distance(at) > car.length / 3.0) {
                out.clashes.push(at);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flex::flex_part;
    use geom::{Pose, Segment};
    use std::f64::consts::PI;
    use std::sync::Arc;

    fn check(l: &Layout, car: &Car) -> Envelope {
        let net = Network::build(l, &l.analyze());
        envelope(l, &net, &Elevations::compute(l, &net), car)
    }
    fn ring(l: &mut Layout, r: f64) {
        for k in 0..4 {
            let start = f64::from(k) * PI / 2.0;
            let end = |a: f64, h: f64| Pose::new(Vec2::from_angle(a) * r, a + h);
            let seg = Segment::Arc { center: Vec2::ZERO, radius: r, start, sweep: PI / 2.0 };
            let (d, t) = flex_part("HO", &[seg], end(start, -PI / 2.0), end(start + PI / 2.0, PI / 2.0));
            l.add_part(&Arc::new(d), t);
        }
    }

    #[test]
    fn long_cars_cut_the_corner_and_swing_out() {
        let car = Car { length: 303.0, width: 34.0 };
        let mut l = Layout::default();
        ring(&mut l, 360.0);
        let e = check(&l, &car);
        let all: Vec<f64> = e.outlines.iter().flatten().map(|p| p.length()).collect();
        // worked out by hand: the bogies are on the circle, the car is a straight box between them
        let inner = 360.0 * (car.wheelbase() / 2.0 / 360.0).cos();
        let corner = ((inner + 17.0).powi(2) + (car.length / 2.0).powi(2)).sqrt();
        assert!((all.iter().copied().fold(0.0, f64::max) - corner).abs() < 0.01);
        assert!(e.clashes.is_empty());

        // a second circle too close, then one far enough, then too close but high above
        for (gap, bad) in [(40.0, true), (77.5, false)] {
            let mut m = l.clone();
            ring(&mut m, 360.0 + gap);
            assert_eq!(!check(&m, &car).clashes.is_empty(), bad, "{gap}");
            if bad {
                for p in m.parts[4..].iter().map(|p| p.id).collect::<Vec<_>>() {
                    m.set_height(p, 0, 120.0, None);
                }
                assert!(check(&m, &car).clashes.is_empty(), "one above the other");
            }
        }
    }

    #[test]
    fn a_car_does_not_stand_across_a_buffer_stop() {
        let straight = |x0: f64, x1: f64, y: f64| {
            let (a, b) = (Vec2::new(x0, y), Vec2::new(x1, y));
            flex_part("HO", &[Segment::Line { a, b }], Pose::new(a, PI), Pose::new(b, 0.0))
        };
        let car = Car { length: 300.0, width: 34.0 };
        for (x, bad) in [(1005.0, false), (700.0, true)] {
            let mut l = Layout::default();
            // a siding that ends at x = 1000, and a track on the same line or just beside
            for (d, t) in [straight(0.0, 1000.0, 0.0), straight(x, 2000.0, 20.0)] {
                l.add_part(&Arc::new(d), t);
            }
            let e = check(&l, &car);
            assert_eq!(!e.clashes.is_empty(), bad, "{x}");
            let siding = e.outlines.iter().flatten().filter(|p| p.y < 2.0).map(|p| p.x);
            assert!(siding.fold(0.0, f64::max) < 1000.0 + 2.0, "nothing past the end of the track");
        }
    }

    #[test]
    fn the_clearance_asked_for_is_the_one_checked() {
        let car = Car { length: 303.0, width: 34.0 };
        let mut l = Layout::default();
        ring(&mut l, 360.0);
        ring(&mut l, 400.0);
        for p in l.parts[4..].iter().map(|p| p.id).collect::<Vec<_>>() {
            l.set_height(p, 0, 50.0, None);
        }
        assert!(!check(&l, &car).clashes.is_empty(), "50 mm is little in H0");
        l.relief.min_clearance = Some(50.0);
        assert!(check(&l, &car).clashes.is_empty(), "but enough for low stock");
        l.relief.min_clearance = Some(100.0);
        assert!(!check(&l, &car).clashes.is_empty());
    }
}
