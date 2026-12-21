//! Pure 2D geometry for track planning.
//!
//! Conventions (everywhere in railplan):
//! - Units are **millimetres**.
//! - The plane is y-up (mathematical orientation). The UI flips y for screen.
//! - Angles are **radians**, counter-clockwise from +x.
//! - An endpoint [`Pose`] heading points **outward**, away from the part, so two
//!   ends connect when they share a position and their headings differ by π.

use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const ZERO: Vec2 = Vec2 { x: 0.0, y: 0.0 };

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn from_angle(a: f64) -> Self {
        Self::new(a.cos(), a.sin())
    }
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn dot(self, o: Vec2) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: Vec2) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }
    pub fn rotate(self, a: f64) -> Self {
        let (s, c) = a.sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }
    /// Left-hand perpendicular.
    pub fn perp(self) -> Self {
        Self::new(-self.y, self.x)
    }
    pub fn distance(self, o: Vec2) -> f64 {
        (self - o).length()
    }
    pub fn normalized(self) -> Self {
        let l = self.length();
        if l == 0.0 { self } else { self * (1.0 / l) }
    }
    pub fn lerp(self, o: Vec2, t: f64) -> Self {
        self + (o - self) * t
    }
}

impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for Vec2 {
    type Output = Vec2;
    fn mul(self, k: f64) -> Vec2 {
        Vec2::new(self.x * k, self.y * k)
    }
}
impl Neg for Vec2 {
    type Output = Vec2;
    fn neg(self) -> Vec2 {
        Vec2::new(-self.x, -self.y)
    }
}

/// Wrap an angle into (-π, π].
pub fn wrap_angle(a: f64) -> f64 {
    let mut a = a.rem_euclid(TAU);
    if a > PI {
        a -= TAU;
    }
    a
}

/// Smallest absolute difference between two angles, in [0, π].
pub fn angle_diff(a: f64, b: f64) -> f64 {
    wrap_angle(a - b).abs()
}

/// A position plus a heading. Also used as a rigid transform
/// (rotate by `heading`, then translate by `pos`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Pose {
    pub pos: Vec2,
    pub heading: f64,
}

impl Pose {
    pub const IDENTITY: Pose = Pose { pos: Vec2::ZERO, heading: 0.0 };

    pub const fn new(pos: Vec2, heading: f64) -> Self {
        Self { pos, heading }
    }

    /// Transform a point from local to world.
    pub fn apply(&self, p: Vec2) -> Vec2 {
        p.rotate(self.heading) + self.pos
    }

    /// Transform a local pose to world.
    pub fn apply_pose(&self, p: Pose) -> Pose {
        Pose::new(self.apply(p.pos), wrap_angle(p.heading + self.heading))
    }

    /// The inverse rigid transform.
    pub fn inverse(&self) -> Pose {
        Pose::new((-self.pos).rotate(-self.heading), wrap_angle(-self.heading))
    }

    /// Transform a world point back into this pose's local frame.
    pub fn inverse_apply(&self, p: Vec2) -> Vec2 {
        (p - self.pos).rotate(-self.heading)
    }

    pub fn compose(&self, inner: &Pose) -> Pose {
        self.apply_pose(*inner)
    }

    /// The pose a mating endpoint must have: same position, opposite heading.
    pub fn reversed(&self) -> Pose {
        Pose::new(self.pos, wrap_angle(self.heading + PI))
    }

    /// Rigid transform that moves local endpoint `local_end` onto the mating
    /// position of the world endpoint `target` (i.e. the two ends face each other).
    pub fn mating_transform(local_end: Pose, target: Pose) -> Pose {
        let heading = wrap_angle(target.heading + PI - local_end.heading);
        let pos = target.pos - local_end.pos.rotate(heading);
        Pose::new(pos, heading)
    }

    /// Rotate this transform around a world pivot.
    pub fn rotated_about(&self, pivot: Vec2, angle: f64) -> Pose {
        Pose::new((self.pos - pivot).rotate(angle) + pivot, wrap_angle(self.heading + angle))
    }

    /// Two endpoints mate when positions coincide and headings are opposite.
    pub fn mates_with(&self, other: &Pose, pos_tol: f64, angle_tol: f64) -> bool {
        self.pos.distance(other.pos) <= pos_tol && angle_diff(self.heading, other.heading + PI) <= angle_tol
    }
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: Vec2,
    pub max: Vec2,
}

impl Default for Bounds {
    fn default() -> Self {
        Bounds::EMPTY
    }
}

impl Bounds {
    pub const EMPTY: Bounds =
        Bounds { min: Vec2::new(f64::INFINITY, f64::INFINITY), max: Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY) };
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }
    pub fn include(&mut self, p: Vec2) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }
    pub fn union(mut self, o: Bounds) -> Bounds {
        if !o.is_empty() {
            self.include(o.min);
            self.include(o.max);
        }
        self
    }
    pub fn expand(self, d: f64) -> Bounds {
        Bounds { min: self.min - Vec2::new(d, d), max: self.max + Vec2::new(d, d) }
    }
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }
    pub fn center(&self) -> Vec2 {
        self.min.lerp(self.max, 0.5)
    }
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
}

/// A piece of track centreline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Segment {
    Line {
        a: Vec2,
        b: Vec2,
    },
    /// Circular arc, counter-clockwise from `start` (radians) by `sweep` (> 0).
    Arc {
        center: Vec2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

impl Segment {
    pub fn length(&self) -> f64 {
        match *self {
            Segment::Line { a, b } => a.distance(b),
            Segment::Arc { radius, sweep, .. } => radius * sweep,
        }
    }

    pub fn transformed(&self, t: &Pose) -> Segment {
        match *self {
            Segment::Line { a, b } => Segment::Line { a: t.apply(a), b: t.apply(b) },
            Segment::Arc { center, radius, start, sweep } => {
                Segment::Arc { center: t.apply(center), radius, start: start + t.heading, sweep }
            }
        }
    }

    pub fn start_point(&self) -> Vec2 {
        self.point_at(0.0)
    }
    pub fn end_point(&self) -> Vec2 {
        self.point_at(self.length())
    }

    /// Point at arc-length `s` from the start.
    pub fn point_at(&self, s: f64) -> Vec2 {
        self.point_and_tangent_at(s).0
    }

    /// Point and unit tangent (direction of increasing `s`) at arc-length `s`.
    pub fn point_and_tangent_at(&self, s: f64) -> (Vec2, Vec2) {
        match *self {
            Segment::Line { a, b } => {
                let l = a.distance(b);
                let t = if l > 0.0 { s / l } else { 0.0 };
                (a.lerp(b, t), (b - a).normalized())
            }
            Segment::Arc { center, radius, start, .. } => {
                let ang = start + if radius > 0.0 { s / radius } else { 0.0 };
                (center + Vec2::from_angle(ang) * radius, Vec2::from_angle(ang).perp())
            }
        }
    }

    /// Segment offset to the left (positive `d`) or right (negative `d`) of the
    /// direction of travel.
    pub fn offset(&self, d: f64) -> Segment {
        match *self {
            Segment::Line { a, b } => {
                let n = (b - a).normalized().perp() * d;
                Segment::Line { a: a + n, b: b + n }
            }
            // Travel is CCW, so "left" points toward the centre.
            Segment::Arc { center, radius, start, sweep } => {
                Segment::Arc { center, radius: (radius - d).max(0.0), start, sweep }
            }
        }
    }

    /// Polyline approximation with chord error at most `tol`.
    pub fn points(&self, tol: f64) -> Vec<Vec2> {
        match *self {
            Segment::Line { a, b } => vec![a, b],
            Segment::Arc { center, radius, start, sweep } => {
                let tol = tol.max(1e-6);
                let step = if radius > tol { 2.0 * (1.0 - tol / radius).acos() } else { sweep };
                let n = ((sweep / step.max(1e-3)).ceil() as usize).clamp(1, 512);
                (0..=n).map(|i| center + Vec2::from_angle(start + sweep * i as f64 / n as f64) * radius).collect()
            }
        }
    }

    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        for p in self.points(0.5) {
            b.include(p);
        }
        b
    }

    /// Shortest distance from `p` to the segment.
    pub fn distance_to(&self, p: Vec2) -> f64 {
        match *self {
            Segment::Line { a, b } => {
                let ab = b - a;
                let l2 = ab.dot(ab);
                let t = if l2 > 0.0 { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
                p.distance(a + ab * t)
            }
            Segment::Arc { center, radius, start, sweep } => {
                let rel = wrap_angle((p - center).angle() - start).rem_euclid(TAU);
                if rel <= sweep {
                    ((p - center).length() - radius).abs()
                } else {
                    let s = center + Vec2::from_angle(start) * radius;
                    let e = center + Vec2::from_angle(start + sweep) * radius;
                    p.distance(s).min(p.distance(e))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const EPS: f64 = 1e-9;

    #[test]
    fn rotate_quarter_turn() {
        let v = Vec2::new(1.0, 0.0).rotate(PI / 2.0);
        assert!(v.distance(Vec2::new(0.0, 1.0)) < EPS);
    }

    #[test]
    fn wrap_angle_range() {
        assert!((wrap_angle(3.0 * PI) - PI).abs() < EPS);
        assert!((wrap_angle(-PI / 2.0) + PI / 2.0).abs() < EPS);
    }

    #[test]
    fn mating_transform_faces_target() {
        let local_end = Pose::new(Vec2::new(0.0, 0.0), PI); // outward = west
        let target = Pose::new(Vec2::new(100.0, 50.0), 0.3);
        let t = Pose::mating_transform(local_end, target);
        let world_end = t.apply_pose(local_end);
        assert!(world_end.mates_with(&target, 1e-9, 1e-9));
    }

    #[test]
    fn arc_length_and_endpoints() {
        let arc = Segment::Arc { center: Vec2::ZERO, radius: 360.0, start: 0.0, sweep: PI / 6.0 };
        assert!((arc.length() - 360.0 * PI / 6.0).abs() < EPS);
        assert!(arc.start_point().distance(Vec2::new(360.0, 0.0)) < EPS);
        let e = arc.end_point();
        assert!((e.length() - 360.0).abs() < EPS);
    }

    #[test]
    fn arc_offset_left_shrinks_radius() {
        let arc = Segment::Arc { center: Vec2::ZERO, radius: 100.0, start: 0.0, sweep: 1.0 };
        match arc.offset(10.0) {
            Segment::Arc { radius, .. } => assert!((radius - 90.0).abs() < EPS),
            _ => unreachable!(),
        }
    }

    #[test]
    fn distance_to_line_and_arc() {
        let l = Segment::Line { a: Vec2::ZERO, b: Vec2::new(10.0, 0.0) };
        assert!((l.distance_to(Vec2::new(5.0, 3.0)) - 3.0).abs() < EPS);
        let arc = Segment::Arc { center: Vec2::ZERO, radius: 10.0, start: 0.0, sweep: PI / 2.0 };
        assert!((arc.distance_to(Vec2::new(0.0, 12.0)) - 2.0).abs() < EPS);
        // outside the sweep: nearest end point
        assert!((arc.distance_to(Vec2::new(0.0, -10.0)) - (200f64).sqrt()).abs() < 1e-6);
    }

    proptest! {
        #[test]
        fn transform_roundtrip(x in -1e4..1e4f64, y in -1e4..1e4f64, h in -10.0..10.0f64,
                               px in -1e3..1e3f64, py in -1e3..1e3f64) {
            let t = Pose::new(Vec2::new(x, y), h);
            let p = Vec2::new(px, py);
            prop_assert!(t.inverse_apply(t.apply(p)).distance(p) < 1e-6);
        }

        #[test]
        fn inverse_undoes(x in -1e4..1e4f64, y in -1e4..1e4f64, h in -10.0..10.0f64,
                          px in -1e3..1e3f64, py in -1e3..1e3f64) {
            let t = Pose::new(Vec2::new(x, y), h);
            let p = Vec2::new(px, py);
            prop_assert!(t.inverse().apply(t.apply(p)).distance(p) < 1e-6);
        }

        #[test]
        fn mating_always_mates(lx in -500.0..500.0f64, ly in -500.0..500.0f64, lh in -4.0..4.0f64,
                               tx in -5e3..5e3f64, ty in -5e3..5e3f64, th in -4.0..4.0f64) {
            let local = Pose::new(Vec2::new(lx, ly), lh);
            let target = Pose::new(Vec2::new(tx, ty), th);
            let t = Pose::mating_transform(local, target);
            prop_assert!(t.apply_pose(local).mates_with(&target, 1e-6, 1e-9));
        }

        #[test]
        fn arc_points_on_circle(r in 1.0..2000.0f64, s in -4.0..4.0f64, sw in 0.01..6.2f64) {
            let arc = Segment::Arc { center: Vec2::new(3.0, -7.0), radius: r, start: s, sweep: sw };
            for p in arc.points(0.1) {
                prop_assert!(((p - Vec2::new(3.0, -7.0)).length() - r).abs() < 1e-6);
            }
        }
    }
}
