//! Working on drawn lines: cut, trim at the crossings, join, and lines alongside.

use crate::decor::{Decor, DecorId, Join, Shape, Style};
use crate::{Layout, decor};
use geom::Vec2;

/// Lengths along a polyline, one for each point.
fn lengths(pts: &[Vec2]) -> Vec<f64> {
    let mut s = 0.0;
    let mut out = vec![0.0];
    for w in pts.windows(2) {
        s += w[0].distance(w[1]);
        out.push(s);
    }
    out
}

fn point_at(pts: &[Vec2], s: f64) -> Vec2 {
    let l = lengths(pts);
    let i = l.iter().rposition(|x| *x <= s).unwrap_or(0).min(pts.len().saturating_sub(2));
    let d = l[i + 1] - l[i];
    if d < 1e-9 { pts[i] } else { pts[i].lerp(pts[i + 1], ((s - l[i]) / d).clamp(0.0, 1.0)) }
}

/// Where along a polyline the nearest point to `p` is, and how far away.
fn nearest(pts: &[Vec2], p: Vec2) -> (f64, f64) {
    let l = lengths(pts);
    pts.windows(2)
        .zip(&l)
        .map(|(w, s)| {
            let d = w[1] - w[0];
            let t = if d.length() < 1e-9 { 0.0 } else { ((p - w[0]).dot(d) / d.dot(d)).clamp(0.0, 1.0) };
            (s + t * d.length(), p.distance(w[0].lerp(w[1], t)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0.0, f64::INFINITY))
}

/// Places along `a` where it crosses `b`.
fn crossings(a: &[Vec2], b: &[Vec2]) -> Vec<f64> {
    let l = lengths(a);
    let mut out = Vec::new();
    for (i, u) in a.windows(2).enumerate() {
        for v in b.windows(2) {
            let (d, e) = (u[1] - u[0], v[1] - v[0]);
            let c = d.cross(e);
            if c.abs() < 1e-12 {
                continue;
            }
            let w = v[0] - u[0];
            let (t, k) = (w.cross(e) / c, w.cross(d) / c);
            if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&k) {
                out.push(l[i] + t * d.length());
            }
        }
    }
    out
}

/// What a line or the edge of an area runs along, as drawn.
fn path(d: &Decor) -> Option<Vec<Vec2>> {
    match &*d.drawn() {
        Shape::Line { pts, .. } => Some(pts.clone()),
        s if s.is_area() => Some(d.edge()),
        _ => None,
    }
}

fn pen(d: &Decor) -> (f64, decor::Rgba) {
    match &d.shape {
        Shape::Line { width, color, .. } => (*width, *color),
        _ => {
            let [r, g, b] = d.edge_color();
            (decor::EDGE_WIDTH, decor::Rgba([r, g, b, 255]))
        }
    }
}

/// The stretch of a line from `s0` to `s1` (mm along it), with as few points as keep its shape.
/// For the edge of an area, `s1` may go past the start again.
fn stretch(d: &Decor, s0: f64, s1: f64) -> Option<(Shape, Style)> {
    let all = path(d)?;
    let total = *lengths(&all).last()?;
    let closed = d.shape.is_area();
    if s1 - s0 < 0.5 {
        return None;
    }
    let at = |s: f64| point_at(&all, if closed && s > total { s - total } else { s });
    let (width, color) = pen(d);
    let mut style = Style { outline: false, corner: 0.0, ..d.style };
    let circle = matches!(d.shape, Shape::Circle { .. });
    if style.join == Join::Arc && !closed || circle && s1 - s0 < total * 0.99 {
        style.join = Join::Arc;
        let pts = vec![at(s0), at((s0 + s1) / 2.0), at(s1)];
        return Some((Shape::Line { pts, width, color }, style));
    }
    // the points to keep: those of the drawing, and for a curve a few more between them
    let mut keep: Vec<f64> = if circle {
        style.join = Join::Smooth;
        (0..12).map(|k| total * f64::from(k) / 12.0).collect()
    } else if style.join == Join::Straight {
        lengths(&all)
    } else {
        // the ends of the stretch count as points: the curve bends most evenly between close ones
        let every = if style.join == Join::Bezier { 3 } else { 1 };
        if style.join == Join::Bezier {
            style.join = Join::Smooth;
        }
        let mut v: Vec<f64> = d.shape.handles().iter().step_by(every).map(|p| nearest(&all, *p).0).collect();
        v.extend([s0, s1]);
        v.sort_by(f64::total_cmp);
        let between: Vec<f64> =
            v.windows(2).flat_map(|w| [0.25, 0.5, 0.75].map(|t| w[0] + (w[1] - w[0]) * t)).collect();
        v.extend(between);
        v
    };
    if closed {
        keep.extend(keep.clone().iter().map(|s| s + total));
    }
    keep.retain(|s| *s > s0 + 0.5 && *s < s1 - 0.5);
    keep.sort_by(f64::total_cmp);
    keep.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    let pts = std::iter::once(s0).chain(keep).chain([s1]).map(at).collect();
    Some((Shape::Line { pts, width, color }, style))
}

impl Layout {
    fn drawing(&self, id: DecorId) -> Option<&Decor> {
        self.decor.iter().find(|d| d.id == id)
    }

    /// Put stretches of a line in its place, at the same depth.
    fn put_stretches(&mut self, id: DecorId, parts: Vec<(Shape, Style)>) -> Vec<DecorId> {
        let Some(i) = self.decor.iter().position(|d| d.id == id) else { return Vec::new() };
        let Decor { layer, group, .. } = self.decor.remove(i);
        parts
            .into_iter()
            .enumerate()
            .map(|(k, (shape, style))| {
                let new = self.add_styled(shape, layer, style);
                let d = self.decor.pop().unwrap();
                self.decor.insert(i + k, Decor { group, ..d });
                new
            })
            .collect()
    }

    /// Cut a line in two near `at`. An area is opened there and becomes a line.
    pub fn cut_line(&mut self, id: DecorId, at: Vec2) -> Result<Vec<DecorId>, &'static str> {
        let d = self.drawing(id).ok_or(lang::tr!(
            "Cet élément n'existe plus",
            "This item no longer exists",
            "Dieses Element gibt es nicht mehr"
        ))?;
        let pts = path(d).ok_or(lang::tr!(
            "Seuls les traits et les zones se coupent",
            "Only lines and areas can be cut",
            "Nur Linien und Flächen lassen sich trennen"
        ))?;
        let total = *lengths(&pts).last().unwrap();
        let s = nearest(&pts, at).0;
        let parts = if d.shape.is_area() {
            vec![stretch(d, s, s + total)]
        } else if s < 1.0 || s > total - 1.0 {
            return Err(lang::tr!(
                "Coupez un peu plus loin du bout",
                "Cut a little farther from the end",
                "Trennen Sie etwas weiter vom Ende entfernt"
            ));
        } else {
            vec![stretch(d, 0.0, s), stretch(d, s, total)]
        };
        let parts = parts.into_iter().flatten().collect();
        Ok(self.put_stretches(id, parts))
    }

    /// Take away the piece of a line under `at`, up to where other drawings cross it on either side.
    pub fn trim_line(&mut self, id: DecorId, at: Vec2) -> Result<Vec<DecorId>, &'static str> {
        let d = self.drawing(id).ok_or(lang::tr!(
            "Cet élément n'existe plus",
            "This item no longer exists",
            "Dieses Element gibt es nicht mehr"
        ))?;
        let pts = path(d).ok_or(lang::tr!(
            "Seuls les traits et les zones se rognent",
            "Only lines and areas can be trimmed",
            "Nur Linien und Flächen lassen sich stutzen"
        ))?;
        let total = *lengths(&pts).last().unwrap();
        let s = nearest(&pts, at).0;
        let mut cuts: Vec<f64> = self
            .decor
            .iter()
            .filter(|o| o.id != id && self.layer_visible(o.layer))
            .filter_map(path)
            .flat_map(|o| crossings(&pts, &o))
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        let before = cuts.iter().copied().rfind(|c| *c <= s);
        let after = cuts.iter().copied().find(|c| *c > s);
        let parts = if d.shape.is_area() {
            if cuts.len() < 2 {
                return Err(lang::tr!(
                    "Il faut que deux traits croisent ce contour",
                    "Two lines must cross this outline",
                    "Zwei Linien müssen diesen Umriss kreuzen"
                ));
            }
            // what stays runs from the crossing after the click, round to the one before it
            let from = after.unwrap_or(cuts[0] + total);
            let to = before.unwrap_or(cuts[cuts.len() - 1] - total);
            vec![stretch(d, from.rem_euclid(total), from.rem_euclid(total) + (total - (from - to)))]
        } else {
            if cuts.is_empty() {
                return Err(lang::tr!(
                    "Aucun autre trait ne croise celui-ci",
                    "No other line crosses this one",
                    "Keine andere Linie kreuzt diese"
                ));
            }
            vec![before.and_then(|b| stretch(d, 0.0, b)), after.and_then(|a| stretch(d, a, total))]
        };
        let parts = parts.into_iter().flatten().collect();
        Ok(self.put_stretches(id, parts))
    }

    /// Make one line of two, by their closest ends. A line joined to itself is closed.
    pub fn join_lines(&mut self, a: DecorId, b: DecorId) -> Result<DecorId, &'static str> {
        let line = |id| match self.drawing(id) {
            Some(d @ Decor { shape: Shape::Line { pts, .. }, .. }) => Ok((d, pts.clone())),
            _ => Err(lang::tr!(
                "Seuls les traits se joignent",
                "Only lines can be joined",
                "Nur Linien lassen sich verbinden"
            )),
        };
        let ((da, mut pa), (db, mut pb)) = (line(a)?, line(b)?);
        let mut style = da.style;
        if a == b {
            if pa.len() < 3 {
                return Err(lang::tr!(
                    "Il faut au moins trois points pour fermer un trait",
                    "Closing a line takes at least three points",
                    "Zum Schließen braucht eine Linie mindestens drei Punkte"
                ));
            }
            if style.join == Join::Arc {
                pa = arc_points(&pa);
                style.join = Join::Smooth;
            } else if style.join == Join::Bezier {
                pa = decor::bezier(&pa, 4);
                style.join = Join::Smooth;
            }
            if pa[0].distance(pa[pa.len() - 1]) < 1.0 {
                pa.pop();
            }
            style.outline = true;
            let shape = Shape::Polygon { pts: pa, preset: decor::Preset::Grass, label: String::new() };
            return Ok(self.put_stretches(a, vec![(shape, style)])[0]);
        }
        if style.join != db.style.join || matches!(style.join, Join::Arc | Join::Bezier) {
            for (p, s) in [(&mut pa, da.style.join), (&mut pb, db.style.join)] {
                *p = match s {
                    Join::Arc => arc_points(p),
                    // corners have to stay corners when a straight line meets a curve
                    Join::Straight => dense(p),
                    Join::Smooth => p.clone(),
                    Join::Bezier => decor::bezier(p, 4),
                };
            }
            style.join = Join::Smooth;
        }
        let (width, color) = pen(da);
        let ends = |p: &[Vec2]| (p[0], p[p.len() - 1]);
        let ((a0, a1), (b0, b1)) = (ends(&pa), ends(&pb));
        let best = [(a1, b0, false, false), (a1, b1, false, true), (a0, b0, true, false), (a0, b1, true, true)]
            .into_iter()
            .min_by(|x, y| x.0.distance(x.1).total_cmp(&y.0.distance(y.1)))
            .unwrap();
        if best.2 {
            pa.reverse();
        }
        if best.3 {
            pb.reverse();
        }
        let touch = best.0.distance(best.1) < 1.0;
        pa.extend(pb.into_iter().skip(usize::from(touch)));
        self.remove_decor(&[b]);
        Ok(self.put_stretches(a, vec![(Shape::Line { pts: pa, width, color }, style)])[0])
    }

    /// A copy of a line or area at a distance: left of a line, outside an area, when positive.
    pub fn parallel_line(&mut self, id: DecorId, distance: f64) -> Result<DecorId, &'static str> {
        let d = self.drawing(id).ok_or(lang::tr!(
            "Cet élément n'existe plus",
            "This item no longer exists",
            "Dieses Element gibt es nicht mehr"
        ))?;
        let too_far = lang::tr!(
            "Trop près : la copie se replierait sur elle-même",
            "Too close: the copy would fold over itself",
            "Zu nah: Die Kopie würde sich selbst überschneiden"
        );
        let shape = match &d.shape {
            Shape::Circle { center, radius, preset, label } => {
                if radius + distance < 1.0 {
                    return Err(too_far);
                }
                Shape::Circle { center: *center, radius: radius + distance, preset: *preset, label: label.clone() }
            }
            Shape::Rect { center, w, h, angle, preset, label } => {
                let (w, h) = (w + 2.0 * distance, h + 2.0 * distance);
                if w < 1.0 || h < 1.0 {
                    return Err(too_far);
                }
                Shape::Rect { center: *center, w, h, angle: *angle, preset: *preset, label: label.clone() }
            }
            Shape::Line { pts, width, color } => {
                let pts = match d.style.join {
                    Join::Arc => beside_arc(pts, distance),
                    Join::Bezier => beside(&decor::bezier(pts, 4), distance, false),
                    _ => beside(pts, distance, false),
                };
                Shape::Line { pts: pts.ok_or(too_far)?, width: *width, color: *color }
            }
            Shape::Polygon { pts, preset, label } => {
                let area: f64 = (0..pts.len()).map(|i| pts[i].cross(pts[(i + 1) % pts.len()])).sum();
                let pts = beside(pts, -distance * area.signum(), true).ok_or(too_far)?;
                Shape::Polygon { pts, preset: *preset, label: label.clone() }
            }
            _ => {
                return Err(lang::tr!(
                    "Seuls les traits et les zones ont une parallèle",
                    "Only lines and areas have a parallel",
                    "Nur Linien und Flächen haben eine Parallele"
                ));
            }
        };
        let (layer, mut style) = (d.layer, d.style);
        if style.join == Join::Bezier {
            style.join = Join::Smooth;
        }
        Ok(self.add_styled(shape, layer, style))
    }
}

/// An arc given by three points, with enough of them to be drawn as a smooth curve.
fn arc_points(p: &[Vec2]) -> Vec<Vec2> {
    if p.len() != 3 {
        return p.to_vec();
    }
    let all = decor::arc_through(p[0], p[1], p[2]);
    let total = *lengths(&all).last().unwrap();
    (0..=6).map(|k| point_at(&all, total * f64::from(k) / 6.0)).collect()
}

/// A straight line with points close to its corners, so that a smooth curve hardly rounds them.
fn dense(p: &[Vec2]) -> Vec<Vec2> {
    let mut out = vec![p[0]];
    for w in p.windows(2) {
        out.extend([w[0].lerp(w[1], 0.02), w[0].lerp(w[1], 0.98), w[1]]);
    }
    out
}

fn beside(pts: &[Vec2], d: f64, closed: bool) -> Option<Vec<Vec2>> {
    let n = pts.len();
    let dir = |i: usize, j: usize| (pts[j] - pts[i]).normalized();
    let out: Vec<Vec2> = (0..n)
        .map(|i| {
            let before = (closed || i > 0).then(|| dir((i + n - 1) % n, i));
            let after = (closed || i + 1 < n).then(|| dir(i, (i + 1) % n));
            let (u, v) = (before.or(after).unwrap(), after.or(before).unwrap());
            let m = (u.perp() + v.perp()).normalized();
            // on a sharp corner the point is not thrown away to infinity
            pts[i] + m * (d / m.dot(u.perp()).max(0.25))
        })
        .collect();
    // a side that turned round means there was no room
    let sides = if closed { n } else { n - 1 };
    (0..sides).all(|i| (out[(i + 1) % n] - out[i]).dot(pts[(i + 1) % n] - pts[i]) > 0.0).then_some(out)
}

fn beside_arc(pts: &[Vec2], d: f64) -> Option<Vec<Vec2>> {
    let [a, b, c] = *pts else { return beside(pts, d, false) };
    let all = decor::arc_through(a, b, c);
    if all.len() == 3 {
        return beside(&[a, c], d, false);
    }
    let n = all.len();
    // the tangent at each point is square to the radius
    let normal = |i: usize| {
        let (p, q) = (all[i.saturating_sub(1)], all[(i + 1).min(n - 1)]);
        (q - p).normalized().perp()
    };
    let mid = n / 2;
    let m = normal(mid);
    let u = a - all[mid];
    // centre on the line through the middle, along its normal
    let r = u.dot(u) / (2.0 * u.dot(m));
    let center = all[mid] + m * r;
    if r.abs() - d * r.signum() < 1.0 {
        return None;
    }
    let k = (r.abs() - d * r.signum()) / r.abs();
    Some([a, all[mid], c].iter().map(|p| center + (*p - center) * k).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decor::{Preset, Rgba};

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }
    fn line(l: &mut Layout, pts: &[Vec2], join: Join) -> DecorId {
        let shape = Shape::Line { pts: pts.to_vec(), width: 2.0, color: Rgba([0, 0, 0, 255]) };
        l.add_styled(shape, 0, Style { join, ..Default::default() })
    }
    fn pts(l: &Layout, id: DecorId) -> Vec<Vec2> {
        l.drawing(id).unwrap().shape.handles()
    }
    /// How far the drawing `id` strays from a curve.
    fn stray(l: &Layout, id: DecorId, from: &[Vec2]) -> f64 {
        path(l.drawing(id).unwrap()).unwrap().iter().map(|p| nearest(from, *p).1).fold(0.0, f64::max)
    }

    #[test]
    fn lines_are_cut_trimmed_and_joined_again() {
        let mut l = Layout::default();
        let a = line(&mut l, &[v(0.0, 0.0), v(100.0, 0.0), v(100.0, 100.0)], Join::Straight);
        let two = l.cut_line(a, v(40.0, 3.0)).unwrap();
        assert_eq!(pts(&l, two[0]), [v(0.0, 0.0), v(40.0, 0.0)]);
        assert_eq!(pts(&l, two[1]), [v(40.0, 0.0), v(100.0, 0.0), v(100.0, 100.0)]);
        let one = l.join_lines(two[1], two[0]).unwrap();
        assert_eq!((l.decor.len(), pts(&l, one).len()), (1, 4));

        // two uprights: the click between them takes that piece only
        for x in [20.0, 60.0] {
            line(&mut l, &[v(x, -10.0), v(x, 10.0)], Join::Straight);
        }
        assert!(l.cut_line(one, v(0.0, 0.0)).is_err());
        let left = l.trim_line(one, v(50.0, 1.0)).unwrap();
        assert_eq!(left.len(), 2);
        let mut ends: Vec<f64> = left.iter().flat_map(|i| pts(&l, *i)).filter(|p| p.y == 0.0).map(|p| p.x).collect();
        ends.sort_by(f64::total_cmp);
        assert!(ends.contains(&20.0) && ends.contains(&60.0) && !ends.contains(&40.0), "{ends:?}");
        let alone = line(&mut l, &[v(500.0, 0.0), v(600.0, 0.0)], Join::Straight);
        assert!(l.trim_line(alone, v(550.0, 0.0)).is_err(), "nothing crosses it");
    }

    #[test]
    fn curves_and_areas_keep_their_shape_when_cut() {
        for join in [Join::Arc, Join::Smooth] {
            let mut l = Layout::default();
            let p = [v(-100.0, 0.0), v(0.0, 60.0), v(100.0, 0.0)];
            let id = line(&mut l, &p, join);
            let was = path(l.drawing(id).unwrap()).unwrap();
            let two = l.cut_line(id, v(30.0, 60.0)).unwrap();
            assert!(two.iter().all(|i| stray(&l, *i, &was) < 1.0), "{join:?}");
            let one = l.join_lines(two[0], two[1]).unwrap();
            assert!(stray(&l, one, &was) < 1.5, "{join:?} {}", stray(&l, one, &was));
        }
        // a circle crossed by a line loses the side that was clicked
        let mut l = Layout::default();
        let c = l.add_decor(
            Shape::Circle { center: v(0.0, 0.0), radius: 50.0, preset: Preset::Water, label: String::new() },
            0,
        );
        line(&mut l, &[v(0.0, -80.0), v(0.0, 80.0)], Join::Straight);
        for (click, side) in [(v(50.0, 5.0), -1.0), (v(-50.0, 5.0), 1.0)] {
            let mut l = l.clone();
            let half = l.trim_line(c, click).unwrap();
            let d = path(l.drawing(half[0]).unwrap()).unwrap();
            assert!(d.iter().all(|p| p.x * side > -0.5 && (p.length() - 50.0).abs() < 0.5), "{side}");
        }
        let opened = l.cut_line(c, v(50.0, 0.0)).unwrap();
        assert_eq!(opened.len(), 1);
        let closed = l.join_lines(opened[0], opened[0]).unwrap();
        assert!(l.drawing(closed).unwrap().shape.is_area());
    }

    #[test]
    fn parallel_lines_keep_their_distance() {
        let mut l = Layout::default();
        for join in [Join::Straight, Join::Arc] {
            for d in [10.0, -10.0] {
                let p = [v(-100.0, 0.0), v(0.0, 60.0), v(100.0, 0.0)];
                let id = line(&mut l, &p, join);
                let was = path(l.drawing(id).unwrap()).unwrap();
                let new = l.parallel_line(id, d).unwrap();
                let far = path(l.drawing(new).unwrap()).unwrap();
                let mid = point_at(&far, *lengths(&far).last().unwrap() * 0.3);
                assert!((nearest(&was, mid).1 - 10.0).abs() < 0.2, "{join:?} {d}: {}", nearest(&was, mid).1);
                // left of a line going right is above it
                assert_eq!(mid.y > point_at(&was, *lengths(&was).last().unwrap() * 0.3).y, d > 0.0);
            }
        }
        let square = [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 100.0), v(0.0, 100.0)];
        for turned in [false, true] {
            let mut p = square.to_vec();
            if turned {
                p.reverse();
            }
            let id = l.add_decor(Shape::Polygon { pts: p, preset: Preset::Road, label: String::new() }, 0);
            let out = l.parallel_line(id, 10.0).unwrap();
            assert!((l.drawing(out).unwrap().shape.bounds().size().x - 120.0).abs() < 1e-9);
            assert!(l.parallel_line(id, -60.0).is_err(), "no room inside");
        }
    }

    #[test]
    fn corners_are_rounded() {
        let mut l = Layout::default();
        let shape =
            Shape::Rect { center: v(0.0, 0.0), w: 100.0, h: 60.0, angle: 0.0, preset: Preset::Road, label: "".into() };
        let id = l.add_styled(shape, 0, Style { corner: 20.0, ..Default::default() });
        let d = l.drawing(id).unwrap();
        let out = d.drawn().outline();
        assert!(out.len() > 20);
        // the corner itself is cut off by r(√2 − 1), the sides stay
        let corner = out.iter().map(|p| p.distance(v(50.0, 30.0))).fold(f64::INFINITY, f64::min);
        assert!((corner - 20.0 * (2f64.sqrt() - 1.0)).abs() < 0.2, "{corner}");
        assert!((d.drawn().bounds().size().x - 100.0).abs() < 1e-6);
        // too large a radius takes what room there is
        l.decor_mut(id).unwrap().style.corner = 500.0;
        assert!((l.drawing(id).unwrap().drawn().bounds().size().y - 60.0).abs() < 1e-6);
        assert_eq!(Layout::from_json(&l.to_json()).unwrap(), l);
    }

    #[test]
    fn the_pieces_of_a_line_stay_in_its_group() {
        let mut l = Layout::default();
        let a = line(&mut l, &[v(0.0, 0.0), v(100.0, 0.0)], Join::Straight);
        let b = line(&mut l, &[v(0.0, 50.0), v(100.0, 50.0)], Join::Straight);
        l.group_all(&[], &[a, b], true);
        let two = l.cut_line(a, v(40.0, 0.0)).unwrap();
        assert_eq!(l.with_all_mates(&[], &[b]).1.len(), 3);
        l.join_lines(two[0], two[1]).unwrap();
        assert_eq!(l.with_all_mates(&[], &[b]).1.len(), 2);
    }
}
