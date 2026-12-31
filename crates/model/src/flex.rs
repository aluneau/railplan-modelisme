//! Flex track drawn by the user: shapes made of arcs and straights that start
//! tangent to an existing end, and either end anywhere or join another end.

use crate::FLEX_SYSTEM;
use catalog::{PartDef, Route};
use geom::{Pose, Segment, Vec2, wrap_angle};
use std::f64::consts::{PI, TAU};

/// Arc (or straight) leaving `p` along `t` and passing through `q`.
pub fn arc_through(p: Vec2, t: Vec2, q: Vec2) -> Option<Segment> {
    let v = q - p;
    if v.length() < 1e-6 {
        return None;
    }
    let n = t.perp();
    let side = v.dot(n);
    if side.abs() < 1e-9 * v.length().max(1.0) {
        return (v.dot(t) > 0.0).then_some(Segment::Line { a: p, b: q });
    }
    // signed radius: positive when the centre is on the left (counter-clockwise travel)
    let r = v.dot(v) / (2.0 * side);
    let c = p + n * r;
    let a0 = (p - c).angle();
    let a1 = (q - c).angle();
    if r > 0.0 {
        let sweep = (a1 - a0).rem_euclid(TAU);
        Some(Segment::Arc { center: c, radius: r, start: a0, sweep })
    } else {
        let sweep = (a0 - a1).rem_euclid(TAU);
        Some(Segment::Arc { center: c, radius: -r, start: a1, sweep })
    }
}

/// Travel direction at the far end of a piece built by [`arc_through`] from `p` along `t`.
fn tangent_at_end(seg: &Segment, p: Vec2, t: Vec2) -> Vec2 {
    match *seg {
        Segment::Line { a, b } => (b - a).normalized(),
        Segment::Arc { center, .. } => {
            let ccw = (p - center).perp().dot(t) > 0.0;
            let q = if seg.start_point().distance(p) < seg.end_point().distance(p) {
                seg.end_point()
            } else {
                seg.start_point()
            };
            let tan = (q - center).perp().normalized();
            if ccw { tan } else { -tan }
        }
    }
}

/// Smooth track from `from` (an open end: track leaves along its heading) to
/// `to` (another open end: track arrives against its heading), as two tangent
/// arcs (a biarc). `None` when the ends face away from each other.
pub fn biarc(from: Pose, to: Pose) -> Option<Vec<Segment>> {
    let (p0, p1) = (from.pos, to.pos);
    let t0 = Vec2::from_angle(from.heading);
    let t1 = Vec2::from_angle(to.heading + PI);
    let v = p1 - p0;
    if v.length() < 1.0 {
        return None;
    }
    let t = t0 + t1;
    let dot = t0.dot(t1);
    let d = if (1.0 - dot).abs() < 1e-9 {
        let vt = v.dot(t);
        if vt <= 1e-9 {
            return None;
        }
        v.dot(v) / (2.0 * vt)
    } else {
        let a = 2.0 * (dot - 1.0);
        let b = -2.0 * v.dot(t);
        let c = v.dot(v);
        let disc = b * b - 4.0 * a * c;
        (-b - disc.max(0.0).sqrt()) / (2.0 * a)
    };
    if d.is_nan() || d <= 0.0 {
        return None;
    }
    let q0 = p0 + t0 * d;
    let q1 = p1 - t1 * d;
    let j = q0.lerp(q1, 0.5);
    let mut out = Vec::new();
    if j.distance(p0) > 1e-6 {
        out.push(arc_through(p0, t0, j)?);
    }
    if j.distance(p1) > 1e-6 {
        out.push(arc_through(p1, -t1, j)?);
    }
    // reject wild shapes: the track must not turn more than once round
    let turn: f64 = out.iter().map(|s| if let Segment::Arc { sweep, .. } = s { *sweep } else { 0.0 }).sum();
    (turn < 1.5 * PI && !out.is_empty()).then_some(out)
}

/// How gradually flexible track goes into its curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Ease {
    /// Plain arcs.
    None,
    /// Short transitions and a wide curve, for little room.
    Short,
    #[default]
    Normal,
    /// Long transitions, for long coaches and speed.
    Long,
}

impl Ease {
    pub const ALL: [Ease; 4] = [Ease::None, Ease::Short, Ease::Normal, Ease::Long];

    pub fn label(self) -> &'static str {
        match self {
            Ease::None => lang::tr!("Sans", "None", "Ohne"),
            Ease::Short => lang::tr!("Courtes", "Short", "Kurz"),
            Ease::Normal => lang::tr!("Normales", "Normal", "Normal"),
            Ease::Long => lang::tr!("Longues", "Long", "Lang"),
        }
    }

    /// How far the track keeps its direction, in parts of the distance to cover.
    pub fn reach(self) -> f64 {
        match self {
            Ease::Short => 0.75,
            Ease::None | Ease::Normal => 1.0,
            Ease::Long => 1.3,
        }
    }
}

/// Smooth track between two open ends with transition curves ("easements"):
/// curvature grows gradually from the straight instead of jumping, as on real
/// railways. Built as a quintic curve with zero curvature at both ends, then
/// approximated by short tangent arcs. `None` when the ends face away.
pub fn eased(from: Pose, to: Pose, reach: f64) -> Option<Vec<Segment>> {
    let (p0, p1) = (from.pos, to.pos);
    let d0 = Vec2::from_angle(from.heading);
    let d1 = Vec2::from_angle(to.heading + PI);
    let chord = p1.distance(p0);
    if chord < 1.0 || (p1 - p0).dot(d0) <= 0.0 || (p1 - p0).dot(d1) <= 0.0 {
        return None;
    }
    let (t0, t1) = (d0 * (chord * reach), d1 * (chord * reach));
    let at = |t: f64| {
        let (t2, t3) = (t * t, t * t * t);
        let (t4, t5) = (t3 * t, t3 * t2);
        let h0 = 1.0 - 10.0 * t3 + 15.0 * t4 - 6.0 * t5;
        let h1 = t - 6.0 * t3 + 8.0 * t4 - 3.0 * t5;
        let h4 = -4.0 * t3 + 7.0 * t4 - 3.0 * t5;
        let h5 = 10.0 * t3 - 15.0 * t4 + 6.0 * t5;
        let g0 = -30.0 * t2 + 60.0 * t3 - 30.0 * t4;
        let g1 = 1.0 - 18.0 * t2 + 32.0 * t3 - 15.0 * t4;
        let g4 = -12.0 * t2 + 28.0 * t3 - 15.0 * t4;
        let g5 = -g0;
        (p0 * h0 + t0 * h1 + t1 * h4 + p1 * h5, p0 * g0 + t0 * g1 + t1 * g4 + p1 * g5)
    };
    let n = ((chord / 40.0).ceil() as usize).clamp(6, 80);
    let mut out = Vec::new();
    let mut prev = Pose::new(p0, from.heading);
    for k in 1..=n {
        let (p, d) = at(k as f64 / n as f64);
        if d.length() < 1e-9 {
            return None;
        }
        let heading = if k == n { to.heading + PI } else { d.angle() };
        let next = Pose::new(if k == n { p1 } else { p }, heading);
        out.extend(biarc(prev, Pose::new(next.pos, next.heading + PI))?);
        prev = next;
    }
    let turn: f64 = out.iter().map(|s| if let Segment::Arc { sweep, .. } = s { *sweep } else { 0.0 }).sum();
    (turn < 1.5 * PI).then_some(out)
}

/// How two open ends are joined: with transition curves when the tightest
/// radius stays comfortable (`comfort`) or close to the plain join's, else
/// with the plain two-arc join.
pub fn join(from: Pose, to: Pose, ease: Ease, comfort: f64) -> Option<Vec<Segment>> {
    let plain = biarc(from, to);
    if ease == Ease::None {
        return plain;
    }
    let Some(soft) = eased(from, to, ease.reach()) else { return plain };
    let r = |s: &Option<Vec<Segment>>| s.as_ref().and_then(|s| min_radius(s)).unwrap_or(f64::INFINITY);
    let ok = r(&Some(soft.clone()));
    if plain.is_none() || ok >= comfort.min(0.85 * r(&plain)) { Some(soft) } else { plain }
}

/// Track leaving `from` and ending at `to`: one arc, or a straight with `straight`.
/// Returns the segments and the outward pose of the far end.
pub fn free_flex(from: Pose, to: Vec2, straight: bool) -> Option<(Vec<Segment>, Pose)> {
    let t0 = Vec2::from_angle(from.heading);
    if straight {
        let len = (to - from.pos).dot(t0);
        if len < 1.0 {
            return None;
        }
        let b = from.pos + t0 * len;
        return Some((vec![Segment::Line { a: from.pos, b }], Pose::new(b, from.heading)));
    }
    let seg = arc_through(from.pos, t0, to)?;
    if let Segment::Arc { sweep, .. } = seg
        && sweep > 1.5 * PI
    {
        return None;
    }
    let t = tangent_at_end(&seg, from.pos, t0);
    Some((vec![seg], Pose::new(to, t.angle())))
}

pub fn min_radius(segs: &[Segment]) -> Option<f64> {
    segs.iter().filter_map(|s| if let Segment::Arc { radius, .. } = s { Some(*radius) } else { None }).reduce(f64::min)
}

pub fn length(segs: &[Segment]) -> f64 {
    segs.iter().map(Segment::length).sum()
}

/// Smallest comfortable radius for flex track in a gauge (H0: 300 mm).
pub fn min_comfortable_radius(gauge: f64) -> f64 {
    (gauge * 18.0).round()
}

/// A flex part from world segments between its two ends (outward poses):
/// the definition, and where to place it.
pub fn flex_part(scale: &str, world: &[Segment], start: Pose, end: Pose) -> (PartDef, Pose) {
    let place = Pose::new(start.pos, wrap_angle(start.heading - PI));
    let inv = place.inverse();
    let segments: Vec<Segment> = world.iter().map(|s| s.transformed(&inv)).collect();
    let ends = vec![Pose::new(Vec2::ZERO, PI), inv.apply_pose(end)];
    let len = length(&segments);
    // the id must be unique per shape: two flex pieces of the same length can differ
    let mut h: u64 = 1469598103934665603;
    for e in &ends {
        for x in [e.pos.x, e.pos.y, e.heading] {
            h = (h ^ ((x * 100.0).round() as i64 as u64)).wrapping_mul(1099511628211);
        }
    }
    let description = lang::trf!("Voie flexible {len:.0} mm", "Flexible track {len:.0} mm", "Flexgleis {len:.0} mm");
    let def = PartDef {
        id: format!("{FLEX_SYSTEM}/{len:.1}mm-{:08x}", h as u32),
        scale: scale.to_owned(),
        system: FLEX_SYSTEM.into(),
        description,
        article: String::new(),
        category: lang::tr!("Voie flexible", "Flexible track", "Flexgleis").into(),
        kind: catalog::classify(2, &segments),
        routes: vec![Route {
            name: lang::tr!("Normal", "Normal", "Normal").into(),
            segments: (0..segments.len()).collect(),
        }],
        segments,
        ends,
        mover: None,
    };
    (def, place)
}

/// Split world segments (walked from `start`) at the point nearest `at`:
/// the two halves and the cut point with the travel direction there.
pub fn split(world: &[Segment], start: Vec2, at: Vec2) -> Option<(Vec<Segment>, Vec<Segment>, Pose)> {
    // orient every segment along the walk
    let mut walk: Vec<(Segment, bool)> = Vec::new();
    let mut cur = start;
    for s in world {
        let rev = s.end_point().distance(cur) < s.start_point().distance(cur);
        cur = if rev { s.start_point() } else { s.end_point() };
        walk.push((*s, rev));
    }
    let (k, s_at) = walk
        .iter()
        .enumerate()
        .map(|(k, (s, _))| {
            let n = 200;
            let (best, d) = (0..=n)
                .map(|i| {
                    let x = s.length() * i as f64 / n as f64;
                    (x, s.point_at(x).distance(at))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            (k, best, d)
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(k, x, _)| (k, x))?;
    let (seg, rev) = walk[k];
    let len = seg.length();
    if s_at < 5.0 && k == 0 && !rev || len - s_at < 5.0 && k == walk.len() - 1 && !rev {
        return None;
    }
    let (first, second) = cut(&seg, s_at)?;
    let (pt, tan) = seg.point_and_tangent_at(s_at);
    let dir = if rev { -tan } else { tan };
    let (head, tail) = if rev { (second, first) } else { (first, second) };
    let mut a: Vec<Segment> = walk[..k].iter().map(|w| w.0).collect();
    a.push(head);
    let mut b = vec![tail];
    b.extend(walk[k + 1..].iter().map(|w| w.0));
    let total_a = length(&a);
    let total_b = length(&b);
    (total_a > 5.0 && total_b > 5.0).then_some((a, b, Pose::new(pt, dir.angle())))
}

/// Cut one segment at arc length `s` (from its start).
fn cut(seg: &Segment, s: f64) -> Option<(Segment, Segment)> {
    let len = seg.length();
    if s <= 0.0 || s >= len {
        return None;
    }
    Some(match *seg {
        Segment::Line { a, b } => {
            let m = a.lerp(b, s / len);
            (Segment::Line { a, b: m }, Segment::Line { a: m, b })
        }
        Segment::Arc { center, radius, start, sweep } => {
            let ds = s / radius;
            (
                Segment::Arc { center, radius, start, sweep: ds },
                Segment::Arc { center, radius, start: start + ds, sweep: sweep - ds },
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Layout;
    use std::sync::Arc;

    fn close(a: Vec2, b: Vec2) -> bool {
        a.distance(b) < 1e-6
    }

    #[test]
    fn arc_through_is_tangent_and_reaches_the_point() {
        let p = Vec2::new(0.0, 0.0);
        let t = Vec2::new(1.0, 0.0);
        for q in [Vec2::new(100.0, 40.0), Vec2::new(100.0, -40.0), Vec2::new(10.0, 300.0)] {
            let s = arc_through(p, t, q).unwrap();
            let pts = [s.start_point(), s.end_point()];
            assert!(pts.iter().any(|x| close(*x, p)) && pts.iter().any(|x| close(*x, q)));
            let Segment::Arc { center, .. } = s else { panic!() };
            assert!((p - center).dot(t).abs() < 1e-6, "tangent at the start");
        }
        assert!(matches!(arc_through(p, t, Vec2::new(50.0, 0.0)), Some(Segment::Line { .. })));
    }

    #[test]
    fn a_biarc_joins_two_ends_smoothly() {
        // an S-bend between two parallel tracks 80 mm apart
        let from = Pose::new(Vec2::new(0.0, 0.0), 0.0);
        let to = Pose::new(Vec2::new(400.0, 80.0), PI);
        let segs = biarc(from, to).unwrap();
        assert_eq!(segs.len(), 2);
        // continuous, starts at `from`, ends at `to`
        let ends: Vec<Vec2> = segs.iter().flat_map(|s| [s.start_point(), s.end_point()]).collect();
        assert!(ends.iter().any(|e| close(*e, from.pos)) && ends.iter().any(|e| close(*e, to.pos)));
        let shared = ends[..2].iter().any(|a| ends[2..].iter().any(|b| close(*a, *b)));
        assert!(shared, "the two arcs meet");
        assert!(min_radius(&segs).unwrap() > 400.0);
        // the result is a part whose ends mate with both
        let (def, place) = flex_part("HO", &segs, Pose::new(from.pos, from.heading + PI), to.reversed());
        let def = Arc::new(def);
        let mut l = Layout::default();
        l.add_part(&def, place);
        let p = &l.parts[0];
        let we = l.world_ends(p);
        assert!(close(we[0].pos, from.pos) && close(we[1].pos, to.pos));
        assert!(we[0].mates_with(&from, 1e-6, 1e-6) && we[1].mates_with(&to, 1e-6, 1e-6));
    }

    #[test]
    fn facing_away_ends_cannot_be_joined() {
        let from = Pose::new(Vec2::new(0.0, 0.0), PI);
        let to = Pose::new(Vec2::new(400.0, 0.0), 0.0);
        assert!(biarc(from, to).is_none());
    }

    #[test]
    fn free_flex_and_split() {
        let from = Pose::new(Vec2::new(0.0, 0.0), 0.0);
        let (segs, end) = free_flex(from, Vec2::new(300.0, 100.0), false).unwrap();
        assert!(close(end.pos, Vec2::new(300.0, 100.0)));
        assert!(end.heading > 0.0, "curving left");
        let (straight, e2) = free_flex(from, Vec2::new(300.0, 100.0), true).unwrap();
        assert!(close(e2.pos, Vec2::new(300.0, 0.0)));
        assert_eq!(straight.len(), 1);
        let (a, b, cut) = split(&segs, from.pos, Vec2::new(150.0, 30.0)).unwrap();
        assert!((length(&a) + length(&b) - length(&segs)).abs() < 1e-6);
        assert!(cut.pos.distance(Vec2::new(150.0, 30.0)) < 20.0);
    }

    #[test]
    fn eased_join_starts_and_ends_straight_and_is_smooth() {
        // an S between two parallel straights offset sideways
        let from = Pose::new(Vec2::new(0.0, 0.0), 0.0);
        let to = Pose::new(Vec2::new(600.0, 120.0), PI);
        let segs = eased(from, to, 1.0).unwrap();
        // continuous position and heading all along
        let mut p = Vec2::new(0.0, 0.0);
        let mut h = 0.0_f64;
        let tangent = |s: &Segment, at_start: bool| {
            let l = s.length();
            let (q, t) = s.point_and_tangent_at(if at_start { 0.0 } else { l });
            (q, t)
        };
        for s in &segs {
            // segments may run either way round: orient by nearest end
            let (a, ta) = tangent(s, true);
            let (b, tb) = tangent(s, false);
            let (start, ts, end, te) = if a.distance(p) < b.distance(p) { (a, ta, b, tb) } else { (b, -tb, a, -ta) };
            assert!(start.distance(p) < 0.01, "gap at {p:?}");
            assert!(crate::flex::tests::ang(ts.angle(), h) < 1e-3, "kink at {p:?}");
            p = end;
            h = te.angle();
        }
        assert!(p.distance(to.pos) < 0.01);
        // gentle at the ends: the first and last arcs are much wider than the tightest one
        let rad = |s: &Segment| if let Segment::Arc { radius, .. } = s { *radius } else { f64::INFINITY };
        let tight = min_radius(&segs).unwrap();
        assert!(
            rad(&segs[0]) > 4.0 * tight && rad(segs.last().unwrap()) > 4.0 * tight,
            "{} {} {}",
            rad(&segs[0]),
            rad(segs.last().unwrap()),
            tight
        );
        // and the join picks it
        assert_eq!(join(from, to, Ease::Normal, 300.0).unwrap().len(), segs.len());
        assert!(join(from, to, Ease::None, 300.0).unwrap().len() <= 2);
        assert!(tight > 300.0, "{tight}");
    }

    pub(super) fn ang(a: f64, b: f64) -> f64 {
        geom::angle_diff(a, b).abs()
    }
}
