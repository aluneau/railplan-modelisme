//! Turntables and transfer tables (traversers): a pit with a moving bridge.
//!
//! Both are built as an ordinary [`PartDef`] so they snap, move, save, count
//! and export like any part. Each *route* is one position of the bridge: a
//! straight track across the pit, joining the exits it lines up with. The exits
//! are the part's ends, on the edge of the pit, headings pointing outward.
//!
//! Turntable: local origin at the centre of the pit, exits at the angles given
//! (degrees, counter-clockwise from +x). The bridge spans the whole diameter,
//! so exits facing each other (180° apart) are joined by the same position.
//!
//! Traverser: local origin at the centre of the pit, tracks run along x. Exits
//! on the left side (heading π) and the right side (heading 0) at the y offsets
//! given; the bridge, `length` long, slides along y.

use crate::{PartDef, PartKind, Route};
use geom::{Pose, Segment, Vec2, wrap_angle};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const TURNTABLE_SYSTEM: &str = "Plaque tournante";
pub const TRAVERSER_SYSTEM: &str = "Pont transbordeur";

/// Angles closer than this (degrees) are the same exit / bridge position.
const SAME_ANGLE: f64 = 0.01;
/// Offsets closer than this (mm) are the same track of a traverser.
const SAME_OFFSET: f64 = 0.01;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Mover {
    Turntable {
        /// Pit (and bridge) diameter, mm.
        diameter: f64,
        /// Exit angles, degrees counter-clockwise from local +x.
        exits: Vec<f64>,
    },
    Traverser {
        /// Bridge length (= pit length along the tracks), mm.
        length: f64,
        /// Offsets (mm, along local y) of the tracks leaving on the left side…
        left: Vec<f64>,
        /// …and on the right side.
        right: Vec<f64>,
    },
}

/// One position of the bridge.
#[derive(Debug, Clone, PartialEq)]
pub struct BridgePosition {
    /// The bridge track, local frame.
    pub track: Segment,
    /// The exits (end indices) at its two ends: at `track`'s start, and at its end.
    pub at_start: Option<usize>,
    pub at_end: Option<usize>,
}

fn sorted_dedup(mut v: Vec<f64>, tol: f64) -> Vec<f64> {
    v.retain(|x| x.is_finite());
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < tol);
    v
}

impl Mover {
    /// A turntable with `count` exits `step` degrees apart, starting at 0°, and
    /// as many facing them across the pit when `through` is set.
    pub fn turntable(diameter: f64, step: f64, count: usize, through: bool) -> Mover {
        let mut exits: Vec<f64> = (0..count.max(1)).map(|k| k as f64 * step).collect();
        if through {
            exits.extend((0..count.max(1)).map(|k| k as f64 * step + 180.0));
        }
        Mover::Turntable { diameter, exits }.normalized()
    }

    /// A traverser with `tracks` tracks `spacing` mm apart, on one side (the right) or both.
    pub fn traverser(length: f64, spacing: f64, tracks: usize, both_sides: bool) -> Mover {
        let n = tracks.max(1);
        let ys: Vec<f64> = (0..n).map(|k| (k as f64 - (n - 1) as f64 / 2.0) * spacing).collect();
        Mover::Traverser { length, left: if both_sides { ys.clone() } else { Vec::new() }, right: ys }.normalized()
    }

    /// Exits sorted, duplicates removed, angles in [0, 360).
    pub fn normalized(self) -> Mover {
        match self {
            Mover::Turntable { diameter, exits } => {
                let mut e = sorted_dedup(exits.into_iter().map(|a| a.rem_euclid(360.0)).collect(), SAME_ANGLE);
                if e.len() > 1 && (e[0] + 360.0 - e[e.len() - 1]).abs() < SAME_ANGLE {
                    e.pop();
                }
                Mover::Turntable { diameter: diameter.max(20.0), exits: e }
            }
            Mover::Traverser { length, left, right } => Mover::Traverser {
                length: length.max(20.0),
                left: sorted_dedup(left, SAME_OFFSET),
                right: sorted_dedup(right, SAME_OFFSET),
            },
        }
    }

    pub fn system(&self) -> &'static str {
        match self {
            Mover::Turntable { .. } => TURNTABLE_SYSTEM,
            Mover::Traverser { .. } => TRAVERSER_SYSTEM,
        }
    }

    /// The exits, outward poses in the local frame, in end order.
    pub fn exits(&self) -> Vec<Pose> {
        match self {
            Mover::Turntable { diameter, exits } => exits
                .iter()
                .map(|a| {
                    let h = wrap_angle(a.to_radians());
                    Pose::new(Vec2::from_angle(h) * (diameter / 2.0), h)
                })
                .collect(),
            Mover::Traverser { length, left, right } => {
                let x = length / 2.0;
                let l = left.iter().map(|&y| Pose::new(Vec2::new(-x, y), PI));
                l.chain(right.iter().map(|&y| Pose::new(Vec2::new(x, y), 0.0))).collect()
            }
        }
    }

    /// Every bridge position, in route order.
    pub fn positions(&self) -> Vec<BridgePosition> {
        match self {
            Mover::Turntable { diameter, exits } => {
                let r = diameter / 2.0;
                let mut out: Vec<(f64, BridgePosition)> = Vec::new();
                for (i, &a) in exits.iter().enumerate() {
                    let o = a.rem_euclid(180.0);
                    if let Some((_, pos)) =
                        out.iter_mut().find(|(q, _)| (q - o).abs() < SAME_ANGLE || (q - o).abs() > 180.0 - SAME_ANGLE)
                    {
                        pos.at_start.get_or_insert(i);
                        continue;
                    }
                    // the bridge points at the first exit it serves
                    let d = Vec2::from_angle(a.to_radians()) * r;
                    out.push((
                        o,
                        BridgePosition { track: Segment::Line { a: -d, b: d }, at_start: None, at_end: Some(i) },
                    ));
                }
                out.into_iter().map(|(_, p)| p).collect()
            }
            Mover::Traverser { length, left, right } => {
                let x = length / 2.0;
                let ys = sorted_dedup(left.iter().chain(right).copied().collect(), SAME_OFFSET);
                let find = |v: &[f64], y: f64| v.iter().position(|q| (q - y).abs() < SAME_OFFSET);
                ys.into_iter()
                    .map(|y| BridgePosition {
                        track: Segment::Line { a: Vec2::new(-x, y), b: Vec2::new(x, y) },
                        at_start: find(left, y),
                        at_end: find(right, y).map(|k| k + left.len()),
                    })
                    .collect()
            }
        }
    }

    /// Outline of the pit (drawing only), local frame.
    pub fn outline(&self, gauge: f64) -> Vec<Segment> {
        match self {
            Mover::Turntable { diameter, .. } => {
                let radius = diameter / 2.0;
                vec![
                    Segment::Arc { center: Vec2::ZERO, radius, start: 0.0, sweep: PI },
                    Segment::Arc { center: Vec2::ZERO, radius, start: PI, sweep: PI },
                ]
            }
            Mover::Traverser { .. } => {
                let (a, b) = self.pit_rect(gauge);
                let c = [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)];
                (0..4).map(|i| Segment::Line { a: c[i], b: c[(i + 1) % 4] }).collect()
            }
        }
    }

    /// Lower-left and upper-right corners of a traverser pit (local frame).
    pub fn pit_rect(&self, gauge: f64) -> (Vec2, Vec2) {
        match self {
            Mover::Turntable { diameter, .. } => {
                let r = diameter / 2.0;
                (Vec2::new(-r, -r), Vec2::new(r, r))
            }
            Mover::Traverser { length, left, right } => {
                let ys: Vec<f64> = left.iter().chain(right).copied().collect();
                let lo = ys.iter().copied().fold(f64::INFINITY, f64::min).min(0.0);
                let hi = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max).max(0.0);
                let m = gauge * 2.2;
                (Vec2::new(-length / 2.0, lo - m), Vec2::new(length / 2.0, hi + m))
            }
        }
    }

    /// Whether a local point lies inside the pit.
    pub fn contains(&self, p: Vec2, gauge: f64) -> bool {
        match self {
            Mover::Turntable { diameter, .. } => p.length() <= diameter / 2.0,
            Mover::Traverser { .. } => {
                let (a, b) = self.pit_rect(gauge);
                p.x >= a.x && p.x <= b.x && p.y >= a.y && p.y <= b.y
            }
        }
    }

    /// French description, e.g. "Plaque tournante Ø 31,4 cm, 6 voies".
    pub fn description(&self) -> String {
        let cm = |mm: f64| format!("{:.1}", mm / 10.0).replace(".0", "").replace('.', lang::point());
        let n = self.exits().len();
        let voies = |n: usize| {
            lang::trf!("{n} voie{}", "{n} track{}", "{n} [[Gleis|Gleise]]{0:.0}", if n > 1 { "s" } else { "" })
        };
        match self {
            Mover::Turntable { diameter, .. } => {
                lang::trf!(
                    "Plaque tournante Ø {} cm, {}",
                    "Turntable Ø {} cm, {}",
                    "Drehscheibe Ø {0} cm, {1}",
                    cm(*diameter),
                    voies(n)
                )
            }
            Mover::Traverser { length, .. } => {
                lang::trf!(
                    "Pont transbordeur {} cm, {}",
                    "Traverser {} cm, {}",
                    "Schiebebühne {0} cm, {1}",
                    cm(*length),
                    voies(n)
                )
            }
        }
    }

    /// The part definition, for track of `scale`.
    pub fn to_def(&self, scale: &str) -> PartDef {
        let m = self.clone().normalized();
        let positions = m.positions();
        let segments: Vec<Segment> = positions.iter().map(|p| p.track).collect();
        let routes = (0..positions.len())
            .map(|i| Route { name: lang::trf!("Position {}", "Position {}", "Stellung {0}", i + 1), segments: vec![i] })
            .collect();
        // the id names the exact shape, so two different tables never share a definition
        let key = match &m {
            Mover::Turntable { diameter, exits } => {
                let e: Vec<String> = exits.iter().map(|a| format!("{a:.2}")).collect();
                format!("D{diameter:.1}:{}", e.join(","))
            }
            Mover::Traverser { length, left, right } => {
                let f = |v: &[f64]| v.iter().map(|y| format!("{y:.1}")).collect::<Vec<_>>().join(",");
                format!("L{length:.1}:{}|{}", f(left), f(right))
            }
        };
        PartDef {
            id: format!("{}/{scale} {key}", m.system()),
            scale: scale.to_owned(),
            system: m.system().to_owned(),
            description: m.description(),
            article: String::new(),
            category: m.system().to_owned(),
            kind: PartKind::Other,
            segments,
            routes,
            ends: m.exits(),
            mover: Some(m),
        }
    }

    /// Bridge parameter of a position: its angle (turntable, radians) or offset (traverser, mm).
    pub fn bridge_param(&self, track: &Segment) -> f64 {
        let (a, b) = (track.start_point(), track.end_point());
        match self {
            Mover::Turntable { .. } => (b - a).angle(),
            Mover::Traverser { .. } => a.y,
        }
    }

    /// Rigid motion (local frame) taking the bridge from position `from` to `to`:
    /// the shortest turn (a half turn added when `half_turn`), or the slide.
    pub fn motion(&self, from: &Segment, to: &Segment, half_turn: bool) -> Pose {
        match self {
            Mover::Turntable { .. } => {
                let mut d = wrap_angle(self.bridge_param(to) - self.bridge_param(from));
                // the bridge is symmetric: a quarter turn at most lines it up
                if d > PI / 2.0 + 1e-9 {
                    d -= PI;
                } else if d < -PI / 2.0 - 1e-9 {
                    d += PI;
                }
                if half_turn {
                    d = if d > 0.0 { d - PI } else { d + PI };
                }
                Pose::new(Vec2::ZERO, d)
            }
            Mover::Traverser { .. } => Pose::new(Vec2::new(0.0, self.bridge_param(to) - self.bridge_param(from)), 0.0),
        }
    }
}

/// Part of a rigid motion: `k` = 0 is none of it, 1 all of it (for animation).
pub fn partial_motion(m: Pose, k: f64) -> Pose {
    Pose::new(m.pos * k, m.heading * k)
}

/// Turntable diameters offered in the form (mm), with a name.
pub const TURNTABLE_PRESETS: [(&str, f64); 1] = [("Märklin / Trix 7286", 314.0)];

#[cfg(test)]
mod tests {
    use super::*;
    use geom::angle_diff;

    fn close(a: Vec2, b: Vec2) -> bool {
        a.distance(b) < 1e-9
    }

    #[test]
    fn turntable_exits_sit_on_the_rim_facing_out() {
        let m = Mover::turntable(314.0, 7.5, 3, true);
        let def = m.to_def("HO");
        assert_eq!(def.ends.len(), 6);
        let want = [0.0, 7.5, 15.0, 180.0, 187.5, 195.0];
        for (e, a) in def.ends.iter().zip(want) {
            let h = f64::to_radians(a);
            assert!(close(e.pos, Vec2::from_angle(h) * 157.0), "{e:?}");
            assert!(angle_diff(e.heading, h) < 1e-12);
        }
        // one bridge position per pair of facing exits, joining them across the pit
        assert_eq!(def.routes.len(), 3);
        for (i, p) in m.positions().iter().enumerate() {
            let (a, b) = (p.at_start.unwrap(), p.at_end.unwrap());
            assert_eq!((b, a), (i, i + 3));
            assert!(close(p.track.start_point(), def.ends[a].pos) && close(p.track.end_point(), def.ends[b].pos));
            assert!((p.track.length() - 314.0).abs() < 1e-9);
        }
        assert_eq!(def.kind, PartKind::Other);
        assert!(def.description.contains("31,4 cm") && def.description.contains("6 voies"), "{}", def.description);
        let b = def.bounds();
        assert!((b.size().x - 314.0).abs() < 1.0 && (b.size().y - 314.0).abs() < 1.0, "the pit is in the bounds");
    }

    #[test]
    fn a_lone_exit_gets_a_bridge_position_ending_in_the_pit() {
        let m = Mover::turntable(300.0, 30.0, 2, false);
        let p = m.positions();
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].at_start, p[0].at_end), (None, Some(0)));
        assert!(close(p[1].track.end_point(), m.exits()[1].pos));
    }

    #[test]
    fn exits_are_normalised() {
        let m = Mover::Turntable { diameter: 300.0, exits: vec![370.0, 10.0, -90.0, 360.0] }.normalized();
        assert_eq!(m, Mover::Turntable { diameter: 300.0, exits: vec![0.0, 10.0, 270.0] });
        assert_eq!(m.to_def("HO").id, m.clone().to_def("HO").id);
        assert_ne!(m.to_def("HO").id, Mover::turntable(300.0, 10.0, 2, false).to_def("HO").id);
    }

    #[test]
    fn traverser_exits_face_out_on_both_sides() {
        let m = Mover::traverser(250.0, 60.0, 3, true);
        let def = m.to_def("HO");
        assert_eq!(def.ends.len(), 6);
        for k in 0..3 {
            let y = (k as f64 - 1.0) * 60.0;
            assert!(close(def.ends[k].pos, Vec2::new(-125.0, y)) && def.ends[k].heading == PI);
            assert!(close(def.ends[k + 3].pos, Vec2::new(125.0, y)) && def.ends[k + 3].heading == 0.0);
        }
        let p = m.positions();
        assert_eq!(p.len(), 3);
        assert_eq!((p[2].at_start, p[2].at_end), (Some(2), Some(5)));
        assert!(m.contains(Vec2::new(0.0, 70.0), 16.5) && !m.contains(Vec2::new(0.0, 120.0), 16.5));
        // one side only
        let one = Mover::traverser(250.0, 60.0, 2, false);
        assert_eq!(one.exits().len(), 2);
        assert!(one.positions().iter().all(|p| p.at_start.is_none() && p.at_end.is_some()));
    }

    #[test]
    fn motions_turn_the_short_way_and_slide() {
        let m = Mover::turntable(300.0, 30.0, 4, false);
        let p = m.positions();
        let turn = |a: usize, b: usize, half| m.motion(&p[a].track, &p[b].track, half).heading.to_degrees();
        assert!((turn(0, 1, false) - 30.0).abs() < 1e-9);
        assert!((turn(3, 0, false) + 90.0).abs() < 1e-9 || (turn(3, 0, false) - 90.0).abs() < 1e-9);
        assert!((turn(1, 1, true).abs() - 180.0).abs() < 1e-9);
        let t = Mover::traverser(250.0, 60.0, 3, true);
        let q = t.positions();
        let s = t.motion(&q[0].track, &q[2].track, true);
        assert!(close(s.pos, Vec2::new(0.0, 120.0)) && s.heading == 0.0);
        assert!(close(partial_motion(s, 0.5).pos, Vec2::new(0.0, 60.0)));
    }
}
