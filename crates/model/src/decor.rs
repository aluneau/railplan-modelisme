//! Everything on the plan that is not track: labels, dimensions, buildings and
//! zones, lines, the layers they and the track sit on, and a background image.

use crate::Layout;
use crate::table::point_in_polygon;
use geom::{Bounds, Vec2};
use serde::{Deserialize, Serialize};

pub type DecorId = u64;

/// sRGB colour with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba(pub [u8; 4]);

/// Ready-made looks for areas, so most users never pick a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    Building,
    Platform,
    Road,
    Water,
    Grass,
    Rock,
    Custom,
}

impl Preset {
    pub const ALL: [Preset; 6] =
        [Preset::Building, Preset::Platform, Preset::Road, Preset::Water, Preset::Grass, Preset::Rock];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Building => lang::tr!("Bâtiment", "Building", "Gebäude"),
            Preset::Platform => lang::tr!("Quai", "Platform", "Bahnsteig"),
            Preset::Road => lang::tr!("Route", "Road", "Straße"),
            Preset::Water => lang::tr!("Eau", "Water", "Wasser"),
            Preset::Grass => lang::tr!("Herbe", "Grass", "Gras"),
            Preset::Rock => lang::tr!("Rocher", "Rock", "Fels"),
            Preset::Custom => lang::tr!("Zone", "Area", "Fläche"),
        }
    }

    /// The kind of area a structure of a library is, from its name (English or German mostly).
    pub fn for_structure(name: &str) -> Preset {
        let n = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if has(&["platform", "bahnsteig", "quai"]) {
            Preset::Platform
        } else if has(&["bridge", "trestle", "viaduct", "brücke", "pier", "abutment", "road", "street", "crossing"]) {
            // flat: a block there would stand in the way of the trains
            Preset::Road
        } else {
            Preset::Building
        }
    }

    /// Fill colour.
    pub fn fill(self) -> Rgba {
        Rgba(match self {
            Preset::Building => [0xC9, 0xA9, 0x8C, 0xF0],
            Preset::Platform => [0xD6, 0xD3, 0xCE, 0xF0],
            Preset::Road => [0x8A, 0x8D, 0x91, 0xE6],
            Preset::Water => [0x7F, 0xB8, 0xE0, 0xD9],
            Preset::Grass => [0x9C, 0xC9, 0x7A, 0xB3],
            Preset::Rock => [0xA8, 0x9F, 0x94, 0xD9],
            Preset::Custom => [0xE2, 0xC8, 0x6E, 0xB3],
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// A label, `size` mm high, rotated by `angle` radians.
    Text {
        at: Vec2,
        text: String,
        size: f64,
        angle: f64,
    },
    /// A dimension line showing the distance between two points.
    Dimension {
        a: Vec2,
        b: Vec2,
    },
    /// A rectangle `w` × `h` centred on `center`, rotated by `angle`.
    Rect {
        center: Vec2,
        w: f64,
        h: f64,
        angle: f64,
        preset: Preset,
        label: String,
    },
    Polygon {
        pts: Vec<Vec2>,
        preset: Preset,
        label: String,
    },
    Circle {
        center: Vec2,
        radius: f64,
        preset: Preset,
        label: String,
    },
    /// An open polyline (wall, fence, cliff edge…), `width` mm wide.
    Line {
        pts: Vec<Vec2>,
        width: f64,
        color: Rgba,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decor {
    pub id: DecorId,
    #[serde(default)]
    pub layer: usize,
    pub shape: Shape,
    #[serde(default, skip_serializing_if = "Style::is_default")]
    pub style: Style,
    /// Items and track with the same number go together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
    /// A building of the libraries: where it comes from and the lines of its drawing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing: Option<crate::buildings::Drawing>,
    /// A font of the computer, by its family name, instead of the usual ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
}

/// How a line, or the edge of an area, is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

impl Dash {
    pub const ALL: [Dash; 4] = [Dash::Solid, Dash::Dashed, Dash::Dotted, Dash::DashDot];

    pub fn label(self) -> &'static str {
        match self {
            Dash::Solid => lang::tr!("Continu", "Solid", "Durchgezogen"),
            Dash::Dashed => lang::tr!("Tirets", "Dashes", "Gestrichelt"),
            Dash::Dotted => lang::tr!("Pointillés", "Dots", "Gepunktet"),
            Dash::DashDot => lang::tr!("Trait-point", "Dash-dot", "Strichpunkt"),
        }
    }

    /// Lengths drawn and left blank in turn (mm), for a line `width` mm wide.
    pub fn pattern(self, width: f64) -> Vec<f64> {
        let w = width.max(1.5);
        match self {
            Dash::Solid => vec![],
            Dash::Dashed => vec![5.0 * w, 3.0 * w],
            Dash::Dotted => vec![w, 2.0 * w],
            Dash::DashDot => vec![6.0 * w, 2.0 * w, w, 2.0 * w],
        }
    }

    /// The stretches of a polyline that are drawn.
    pub fn cut(self, pts: &[Vec2], width: f64) -> Vec<Vec<Vec2>> {
        let pattern = self.pattern(width);
        if pattern.is_empty() {
            return vec![pts.to_vec()];
        }
        let mut out: Vec<Vec<Vec2>> = Vec::new();
        let (mut k, mut left) = (0, pattern[0]);
        let mut now: Vec<Vec2> = pts.first().copied().into_iter().collect();
        for w in pts.windows(2) {
            let len = w[0].distance(w[1]);
            let mut at = 0.0;
            while len - at > left {
                at += left;
                let p = w[0].lerp(w[1], at / len);
                if k % 2 == 0 {
                    now.push(p);
                    out.push(std::mem::take(&mut now));
                    // a plan has better things to do than a million dots
                    if out.len() > 20_000 {
                        return out;
                    }
                } else {
                    now = vec![p];
                }
                k += 1;
                left = pattern[k % pattern.len()];
            }
            left -= len - at;
            if k % 2 == 0 {
                now.push(w[1]);
            }
        }
        if now.len() > 1 {
            out.push(now);
        }
        out
    }
}

/// How the points of a line or polygon are joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Join {
    #[default]
    Straight,
    /// A smooth curve through every point.
    Smooth,
    /// The arc of a circle through three points (of a line).
    Arc,
    /// Bézier curves: a point, two handles, a point, two handles… (of a line).
    Bezier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Typeface {
    #[default]
    Sans,
    Serif,
    Mono,
}

impl Typeface {
    pub const ALL: [Typeface; 3] = [Typeface::Sans, Typeface::Serif, Typeface::Mono];

    pub fn label(self) -> &'static str {
        match self {
            Typeface::Sans => lang::tr!("Bâton", "Sans serif", "Serifenlos"),
            Typeface::Serif => lang::tr!("Empattements", "Serif", "Mit Serifen"),
            Typeface::Mono => lang::tr!("Machine à écrire", "Typewriter", "Schreibmaschine"),
        }
    }
}

/// The look of a décor item, beyond its shape.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub dash: Dash,
    /// Areas: only the edge is drawn.
    pub outline: bool,
    pub join: Join,
    pub font: Typeface,
    pub bold: bool,
    /// Radius of the corners of straight lines and areas (mm); 0: sharp.
    #[serde(skip_serializing_if = "no_radius")]
    pub corner: f64,
}

fn no_radius(r: &f64) -> bool {
    *r <= 0.0
}

impl Style {
    pub fn is_default(&self) -> bool {
        *self == Style::default()
    }
}

/// A smooth curve through points (cubic arcs whose tangents follow the neighbours).
pub fn smooth(pts: &[Vec2], closed: bool) -> Vec<Vec2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let at = |i: isize| {
        let m = n as isize;
        if closed { Some(pts[i.rem_euclid(m) as usize]) } else { (0..m).contains(&i).then(|| pts[i as usize]) }
    };
    // tangent per millimetre, weighted so that uneven spacing makes no loops
    let slope = |i: isize| {
        let p = at(i).unwrap();
        let before = at(i - 1).map(|q| (p - q, q.distance(p).max(1e-6)));
        let after = at(i + 1).map(|q| (q - p, q.distance(p).max(1e-6)));
        match (before, after) {
            (Some((u, a)), Some((v, b))) => (u * (b / a) + v * (a / b)) * (1.0 / (a + b)),
            (Some((u, a)), None) => u * (1.0 / a),
            (None, Some((v, b))) => v * (1.0 / b),
            _ => Vec2::ZERO,
        }
    };
    let mut out = vec![pts[0]];
    for i in 0..(if closed { n } else { n - 1 }) as isize {
        let (a, b) = (at(i).unwrap(), at(i + 1).unwrap());
        let d = a.distance(b);
        let (u, v) = (slope(i) * d, slope(i + 1) * d);
        const STEPS: usize = 14;
        for k in 1..=STEPS {
            let t = k as f64 / STEPS as f64;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                a * (2.0 * t3 - 3.0 * t2 + 1.0) + u * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + v * (t3 - t2),
            );
        }
    }
    if closed {
        out.pop();
    }
    out
}

/// Round the corners of a line or polygon, as far as the sides leave room.
pub fn rounded(pts: &[Vec2], closed: bool, radius: f64) -> Vec<Vec2> {
    let n = pts.len();
    if n < 3 || radius <= 0.0 {
        return pts.to_vec();
    }
    let mut out = Vec::new();
    for i in 0..n {
        let p = pts[i];
        if !closed && (i == 0 || i + 1 == n) {
            out.push(p);
            continue;
        }
        let (a, b) = (pts[(i + n - 1) % n], pts[(i + 1) % n]);
        let (u, v) = ((a - p).normalized(), (b - p).normalized());
        let half = u.dot(v).clamp(-1.0, 1.0).acos() / 2.0;
        // straight on, or folded back: nothing to round
        if !(0.01..std::f64::consts::FRAC_PI_2 - 0.01).contains(&half) {
            out.push(p);
            continue;
        }
        let room = a.distance(p).min(b.distance(p)) / 2.0;
        let back = (radius / half.tan()).min(room);
        let r = back * half.tan();
        let center = p + (u + v).normalized() * (r / half.sin());
        let (from, to) = (p + u * back - center, p + v * back - center);
        let sweep = geom::wrap_angle(to.angle() - from.angle());
        let steps = ((sweep.abs() / 0.12).ceil() as usize).max(3);
        out.extend((0..=steps).map(|k| center + from.rotate(sweep * k as f64 / steps as f64)));
    }
    out
}

/// The arc from `a` to `c` through `b`; straight when they are in line.
pub fn arc_through(a: Vec2, b: Vec2, c: Vec2) -> Vec<Vec2> {
    let (u, v) = (b - a, c - a);
    let cross = 2.0 * u.cross(v);
    // also when points fall together
    if cross.abs() <= 1e-3 * u.length() * v.length() {
        return vec![a, b, c];
    }
    let (uu, vv) = (u.dot(u), v.dot(v));
    let center = a + Vec2::new(v.y * uu - u.y * vv, u.x * vv - v.x * uu) * (1.0 / cross);
    let r = center.distance(a);
    let turn = std::f64::consts::TAU;
    let start = (a - center).angle();
    let mut sweep = ((c - center).angle() - start).rem_euclid(turn);
    let mid = ((b - center).angle() - start).rem_euclid(turn);
    if mid > sweep {
        sweep -= turn;
    }
    let n = ((sweep.abs() / 0.06).ceil() as usize).max(8);
    (0..=n).map(|k| center + Vec2::from_angle(start + sweep * k as f64 / n as f64) * r).collect()
}

/// How many short straights stand for one Bézier curve.
const BEZIER_STEPS: usize = 24;

fn on_bezier(p: &[Vec2], t: f64) -> Vec2 {
    let u = 1.0 - t;
    p[0] * (u * u * u) + p[1] * (3.0 * u * u * t) + p[2] * (3.0 * u * t * t) + p[3] * (t * t * t)
}

/// Points along Bézier curves that follow each other, `steps` for each.
pub fn bezier(pts: &[Vec2], steps: usize) -> Vec<Vec2> {
    if pts.len() < 4 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for k in (0..pts.len() - 3).step_by(3) {
        out.extend((1..=steps).map(|i| on_bezier(&pts[k..k + 4], i as f64 / steps as f64)));
    }
    out
}

/// The points and handles of the Bézier curves that look like a line drawn another way.
pub fn with_handles(pts: &[Vec2], join: Join) -> Vec<Vec2> {
    let n = pts.len();
    if n < 2 || join == Join::Bezier {
        return pts.to_vec();
    }
    if join == Join::Arc && n == 3 {
        let arc = arc_through(pts[0], pts[1], pts[2]);
        // four points are plenty for less than half a turn, a few more for the rest
        let every = (arc.len() - 1).div_ceil(3).max(1);
        let mut some: Vec<Vec2> = arc.iter().step_by(every).copied().collect();
        some.push(arc[arc.len() - 1]);
        some.dedup_by(|a, b| a.distance(*b) < 1e-6);
        return with_handles(&some, Join::Smooth);
    }
    let mut out = vec![pts[0]];
    let curve = (join == Join::Smooth && n > 2).then(|| smooth(pts, false));
    for i in 0..n - 1 {
        let (a, b) = (pts[i], pts[i + 1]);
        let third = a.distance(b) / 3.0;
        let (u, v) = match &curve {
            Some(c) => {
                let s = (c.len() - 1) / (n - 1);
                let (k, m) = (i * s, (i + 1) * s);
                // the slope at a point: between its neighbours, or towards the only one
                let slope = |k: usize| (c[(k + 1).min(c.len() - 1)] - c[k.saturating_sub(1)]).normalized();
                (slope(k), slope(m))
            }
            None => ((b - a).normalized(), (b - a).normalized()),
        };
        out.extend([a + u * third, b - v * third, b]);
    }
    out
}

impl Decor {
    pub fn new(id: DecorId, layer: usize, shape: Shape) -> Decor {
        Decor { id, layer, shape, style: Style::default(), group: None, drawing: None, font: None }
    }

    /// Points along the line as drawn.
    #[cfg(test)]
    fn edge_points(&self) -> Vec<Vec2> {
        match &*self.drawn() {
            Shape::Line { pts, .. } => pts.clone(),
            _ => Vec::new(),
        }
    }

    fn beziers(&self) -> bool {
        self.style.join == Join::Bezier && matches!(&self.shape, Shape::Line { pts, .. } if pts.len() >= 4)
    }

    /// Drag a point. On Bézier curves a point takes its handles along, and the two handles of a point
    /// stay in line so that the curve has no corner.
    pub fn move_handle(&mut self, i: usize, to: Vec2) {
        if !self.beziers() {
            return self.shape.move_handle(i, to);
        }
        let Shape::Line { pts, .. } = &mut self.shape else { return };
        if i >= pts.len() {
            return;
        }
        let by = to - pts[i];
        pts[i] = to;
        if i.is_multiple_of(3) {
            for k in [i.wrapping_sub(1), i + 1] {
                if let Some(p) = pts.get_mut(k) {
                    *p = *p + by;
                }
            }
            return;
        }
        let (point, other) = if i % 3 == 1 { (i - 1, i.wrapping_sub(2)) } else { (i + 1, i + 2) };
        let at = pts[point];
        if let Some(o) = pts.get_mut(other)
            && at.distance(to) > 1e-6
        {
            *o = at + (at - to).normalized() * at.distance(*o);
        }
    }

    /// Where a point can be added, with the number to give to [`Decor::insert_point`].
    pub fn middles(&self) -> Vec<(usize, Vec2)> {
        match (&self.shape, self.style.join) {
            (_, Join::Arc) => Vec::new(),
            (Shape::Line { pts, .. }, Join::Bezier) if self.beziers() => {
                (0..pts.len() - 3).step_by(3).map(|k| (k + 3, on_bezier(&pts[k..k + 4], 0.5))).collect()
            }
            _ => self.shape.middles(),
        }
    }

    /// Add a point. A Bézier curve keeps its shape: it becomes two.
    pub fn insert_point(&mut self, i: usize, at: Vec2) {
        if !self.beziers() {
            return self.shape.insert_point(i, at);
        }
        if let Shape::Line { pts, .. } = &mut self.shape
            && i >= 3
            && i < pts.len()
        {
            let p = [pts[i - 3], pts[i - 2], pts[i - 1], pts[i]];
            let mid = |a: Vec2, b: Vec2| a.lerp(b, 0.5);
            let (a, b, c) = (mid(p[0], p[1]), mid(p[1], p[2]), mid(p[2], p[3]));
            let (d, e) = (mid(a, b), mid(b, c));
            pts.splice(i - 2..i, [a, d, mid(d, e), e, c]);
        }
    }

    /// Point `i` is one of the two handles of a point of a Bézier curve.
    pub fn is_curve_handle(&self, i: usize) -> bool {
        self.beziers() && !i.is_multiple_of(3)
    }

    /// Take a point away, with its handles. Refused when too few would be left.
    pub fn remove_point(&mut self, i: usize) -> bool {
        if !self.beziers() {
            return self.shape.remove_point(i);
        }
        let Shape::Line { pts, .. } = &mut self.shape else { return false };
        if !i.is_multiple_of(3) || pts.len() < 7 || i >= pts.len() {
            return false;
        }
        let from = if i == 0 {
            0
        } else if i + 1 == pts.len() {
            i - 2
        } else {
            i - 1
        };
        pts.drain(from..from + 3);
        true
    }

    /// Change how the points are joined, keeping the look when handles are asked for.
    pub fn set_join(&mut self, join: Join) {
        let old = std::mem::replace(&mut self.style.join, join);
        if let Shape::Line { pts, .. } = &mut self.shape {
            if join == Join::Bezier {
                *pts = with_handles(pts, old);
            } else if old == Join::Bezier {
                *pts = pts.iter().step_by(3).copied().collect();
            }
        }
    }

    /// The shape as drawn: curves become many short straights.
    pub fn drawn(&self) -> std::borrow::Cow<'_, Shape> {
        use std::borrow::Cow;
        match (&self.shape, self.style.join) {
            (Shape::Line { pts, width, color }, Join::Arc) if pts.len() == 3 => {
                Cow::Owned(Shape::Line { pts: arc_through(pts[0], pts[1], pts[2]), width: *width, color: *color })
            }
            (Shape::Line { pts, width, color }, Join::Bezier) => {
                Cow::Owned(Shape::Line { pts: bezier(pts, BEZIER_STEPS), width: *width, color: *color })
            }
            (Shape::Line { pts, width, color }, Join::Smooth | Join::Arc) => {
                Cow::Owned(Shape::Line { pts: smooth(pts, false), width: *width, color: *color })
            }
            (Shape::Polygon { pts, preset, label }, Join::Smooth) => {
                Cow::Owned(Shape::Polygon { pts: smooth(pts, true), preset: *preset, label: label.clone() })
            }
            (Shape::Line { pts, width, color }, Join::Straight) if self.style.corner > 0.0 => {
                Cow::Owned(Shape::Line { pts: rounded(pts, false, self.style.corner), width: *width, color: *color })
            }
            (Shape::Polygon { preset, label, .. } | Shape::Rect { preset, label, .. }, Join::Straight)
                if self.style.corner > 0.0 =>
            {
                let pts = rounded(&self.shape.outline(), true, self.style.corner);
                Cow::Owned(Shape::Polygon { pts, preset: *preset, label: label.clone() })
            }
            _ => Cow::Borrowed(&self.shape),
        }
    }

    /// The edge of an area, as a closed line.
    pub fn edge(&self) -> Vec<Vec2> {
        let mut pts = match &*self.drawn() {
            Shape::Circle { center, radius, .. } => (0..72)
                .map(|k| *center + Vec2::from_angle(f64::from(k) / 72.0 * std::f64::consts::TAU) * *radius)
                .collect(),
            s => s.outline(),
        };
        pts.extend(pts.first().copied());
        pts
    }

    /// Colour of the edge of an area drawn without its fill: its usual colour, darker.
    pub fn edge_color(&self) -> [u8; 3] {
        match &self.shape {
            Shape::Rect { preset, .. } | Shape::Polygon { preset, .. } | Shape::Circle { preset, .. } => {
                let [r, g, b, _] = preset.fill().0;
                [r, g, b].map(|c| (f64::from(c) * 0.62) as u8)
            }
            _ => [0; 3],
        }
    }

    /// True when `p` is on (or within `tol` mm of) the item. An area without fill is held by its edge.
    pub fn hit(&self, p: Vec2, tol: f64) -> bool {
        if self.style.outline && self.shape.is_area() {
            let e = self.edge();
            return e.windows(2).any(|w| geom::Segment::Line { a: w[0], b: w[1] }.distance_to(p) <= tol);
        }
        self.drawn().hit(p, tol)
    }
}

/// Width of the edge of an area without fill (mm).
pub const EDGE_WIDTH: f64 = 2.5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
}

fn yes() -> bool {
    true
}

impl Layer {
    pub fn new(name: impl Into<String>) -> Layer {
        Layer { name: name.into(), visible: true, locked: false }
    }
}

pub fn default_layers() -> Vec<Layer> {
    vec![Layer::new(lang::tr!("Principal", "Main", "Hauptebene"))]
}

/// A scanned plan or photo under the layout, scaled to real size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Background {
    pub path: String,
    /// World position of the image's bottom-left corner (mm).
    pub origin: Vec2,
    /// Real width of the whole image (mm); the height follows the image's proportions.
    pub width: f64,
    /// 0 (invisible) to 1.
    pub opacity: f32,
}

impl Background {
    /// Rescale so that two points picked on the image are `real` mm apart,
    /// keeping the first point where it is.
    pub fn calibrate(&mut self, p1: Vec2, p2: Vec2, real: f64) {
        let d = p1.distance(p2);
        if d < 1e-6 || real <= 0.0 {
            return;
        }
        let k = real / d;
        self.origin = p1 + (self.origin - p1) * k;
        self.width *= k;
    }
}

impl Shape {
    /// The points that can be dragged: corners, ends, or the edge of a circle.
    pub fn handles(&self) -> Vec<Vec2> {
        match self {
            Shape::Text { .. } => Vec::new(),
            Shape::Dimension { a, b } => vec![*a, *b],
            Shape::Circle { center, radius, .. } => vec![*center + Vec2::new(*radius, 0.0)],
            Shape::Rect { .. } => self.outline(),
            Shape::Polygon { pts, .. } | Shape::Line { pts, .. } => pts.clone(),
        }
    }

    /// Drag one of the handles. A rectangle keeps its opposite corner and its angle.
    pub fn move_handle(&mut self, i: usize, to: Vec2) {
        let old = self.outline();
        match self {
            Shape::Dimension { a, b } => *(if i == 0 { a } else { b }) = to,
            Shape::Circle { center, radius, .. } => *radius = center.distance(to).max(2.0),
            Shape::Rect { center, w, h, angle, .. } if old.len() == 4 => {
                let fixed = old[(i + 2) % 4];
                let d = (to - fixed).rotate(-*angle);
                (*w, *h) = (d.x.abs().max(4.0), d.y.abs().max(4.0));
                *center = fixed + (to - fixed) * 0.5;
            }
            Shape::Polygon { pts, .. } | Shape::Line { pts, .. } => {
                if let Some(p) = pts.get_mut(i) {
                    *p = to;
                }
            }
            _ => {}
        }
    }

    /// Where a point can be added: the middle of each side, with the place of the new point.
    pub fn middles(&self) -> Vec<(usize, Vec2)> {
        let (pts, closed) = match self {
            Shape::Polygon { pts, .. } => (pts, true),
            Shape::Line { pts, .. } => (pts, false),
            _ => return Vec::new(),
        };
        let n = pts.len();
        (0..if closed { n } else { n.saturating_sub(1) }).map(|i| (i + 1, pts[i].lerp(pts[(i + 1) % n], 0.5))).collect()
    }

    pub fn insert_point(&mut self, i: usize, at: Vec2) {
        if let Shape::Polygon { pts, .. } | Shape::Line { pts, .. } = self {
            pts.insert(i.min(pts.len()), at);
        }
    }

    /// Take a point away. Refused when too few would be left.
    pub fn remove_point(&mut self, i: usize) -> bool {
        let (pts, least) = match self {
            Shape::Polygon { pts, .. } => (pts, 3),
            Shape::Line { pts, .. } => (pts, 2),
            _ => return false,
        };
        let ok = pts.len() > least && i < pts.len();
        if ok {
            pts.remove(i);
        }
        ok
    }

    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        match self {
            Shape::Text { at, text, size, angle } => {
                let half = text_size(text, *size) * 0.5;
                for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    b.include(*at + Vec2::new(x * half.x, y * half.y).rotate(*angle));
                }
            }
            Shape::Dimension { a, b: c } => {
                b.include(*a);
                b.include(*c);
            }
            Shape::Rect { .. } => self.outline().into_iter().for_each(|p| b.include(p)),
            Shape::Polygon { pts, .. } | Shape::Line { pts, .. } => pts.iter().for_each(|p| b.include(*p)),
            Shape::Circle { center, radius, .. } => {
                b.include(*center - Vec2::new(*radius, *radius));
                b.include(*center + Vec2::new(*radius, *radius));
            }
        }
        b
    }

    /// Corners of a rectangle, or the points of a polygon.
    pub fn outline(&self) -> Vec<Vec2> {
        match self {
            Shape::Rect { center, w, h, angle, .. } => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .iter()
                .map(|(sx, sy)| *center + Vec2::new(sx * w / 2.0, sy * h / 2.0).rotate(*angle))
                .collect(),
            Shape::Polygon { pts, .. } => pts.clone(),
            _ => Vec::new(),
        }
    }

    /// True when `p` is on (or within `tol` mm of) the shape.
    pub fn hit(&self, p: Vec2, tol: f64) -> bool {
        match self {
            Shape::Text { at, text, size, angle } => {
                let (q, half) = ((p - *at).rotate(-angle), text_size(text, *size) * 0.5);
                q.x.abs() <= half.x + tol && q.y.abs() <= half.y + tol
            }
            Shape::Dimension { a, b } => geom::Segment::Line { a: *a, b: *b }.distance_to(p) <= tol,
            Shape::Line { pts, width, .. } => {
                pts.windows(2).any(|w| geom::Segment::Line { a: w[0], b: w[1] }.distance_to(p) <= tol + width / 2.0)
            }
            Shape::Circle { center, radius, .. } => center.distance(p) <= radius + tol,
            Shape::Rect { .. } | Shape::Polygon { .. } => {
                let pts = self.outline();
                point_in_polygon(p, &pts)
                    || pts
                        .iter()
                        .zip(pts.iter().cycle().skip(1))
                        .any(|(a, b)| geom::Segment::Line { a: *a, b: *b }.distance_to(p) <= tol)
            }
        }
    }

    /// Move and turn the shape.
    pub fn transform(&mut self, m: &geom::Pose) {
        match self {
            Shape::Text { at, angle, .. } => {
                *at = m.apply(*at);
                *angle = geom::wrap_angle(*angle + m.heading);
            }
            Shape::Dimension { a, b } => (*a, *b) = (m.apply(*a), m.apply(*b)),
            Shape::Rect { center, angle, .. } => {
                *center = m.apply(*center);
                *angle = geom::wrap_angle(*angle + m.heading);
            }
            Shape::Circle { center, .. } => *center = m.apply(*center),
            Shape::Polygon { pts, .. } | Shape::Line { pts, .. } => pts.iter_mut().for_each(|p| *p = m.apply(*p)),
        }
    }

    pub fn translate(&mut self, d: Vec2) {
        match self {
            Shape::Text { at, .. } => *at = *at + d,
            Shape::Dimension { a, b } => {
                *a = *a + d;
                *b = *b + d;
            }
            Shape::Rect { center, .. } | Shape::Circle { center, .. } => *center = *center + d,
            Shape::Polygon { pts, .. } | Shape::Line { pts, .. } => pts.iter_mut().for_each(|p| *p = *p + d),
        }
    }

    /// Area name shown on the plan and in lists.
    pub fn label(&self) -> String {
        match self {
            Shape::Text { text, .. } => lang::trf!("Texte « {text} »", "Text “{text}”", "Text „{text}“"),
            Shape::Dimension { a, b } => {
                lang::trf!("Cote {}", "Dimension {}", "Maß {0}", crate::units::len(a.distance(*b)))
            }
            Shape::Rect { preset, label, .. }
            | Shape::Polygon { preset, label, .. }
            | Shape::Circle { preset, label, .. } => {
                if label.is_empty() {
                    preset.label().to_owned()
                } else {
                    label.clone()
                }
            }
            Shape::Line { .. } => lang::tr!("Ligne", "Line", "Linie").into(),
        }
    }

    /// Filled areas go under the track; labels and dimensions over it.
    pub fn is_area(&self) -> bool {
        matches!(self, Shape::Rect { .. } | Shape::Polygon { .. } | Shape::Circle { .. })
    }
}

/// Width and height of a text before it is turned, near enough for any font (mm).
pub fn text_size(text: &str, size: f64) -> Vec2 {
    Vec2::new(text.chars().count() as f64 * size * 0.55, size)
}

/// The figure written on a dimension line.
pub fn dimension_text(a: Vec2, b: Vec2) -> String {
    crate::units::len(a.distance(b))
}

impl Layout {
    pub fn add_decor(&mut self, shape: Shape, layer: usize) -> DecorId {
        let id = self.decor.iter().map(|d| d.id + 1).max().unwrap_or(1);
        self.decor.push(Decor::new(id, layer, shape));
        id
    }

    pub fn add_styled(&mut self, shape: Shape, layer: usize, style: Style) -> DecorId {
        let id = self.add_decor(shape, layer);
        self.decor.last_mut().unwrap().style = style;
        id
    }

    pub fn decor_mut(&mut self, id: DecorId) -> Option<&mut Decor> {
        self.decor.iter_mut().find(|d| d.id == id)
    }

    /// Draw an item over all the others, or under them.
    pub fn restack_decor(&mut self, id: DecorId, front: bool) {
        if let Some(i) = self.decor.iter().position(|d| d.id == id) {
            let d = self.decor.remove(i);
            self.decor.insert(if front { self.decor.len() } else { 0 }, d);
        }
    }

    pub fn remove_decor(&mut self, ids: &[DecorId]) {
        self.decor.retain(|d| !ids.contains(&d.id));
    }

    /// Topmost visible, unlocked decor item under `p`.
    pub fn pick_decor(&self, p: Vec2, tol: f64) -> Option<DecorId> {
        // labels first (drawn on top), then areas, last drawn first
        let usable = |d: &&Decor| self.layer_usable(d.layer);
        let over = self.decor.iter().rev().filter(usable).find(|d| !d.shape.is_area() && d.hit(p, tol));
        over.or_else(|| self.decor.iter().rev().filter(usable).find(|d| d.shape.is_area() && d.hit(p, tol)))
            .map(|d| d.id)
    }

    /// Parts on layers that are shown: what a plan shows too.
    pub fn visible_parts(&self) -> impl Iterator<Item = &crate::PlacedPart> {
        self.parts.iter().filter(|p| self.layer_visible(p.layer))
    }

    pub fn layer_visible(&self, layer: usize) -> bool {
        self.layers.get(layer).is_none_or(|l| l.visible)
    }

    /// Visible and not locked: can be picked and edited.
    pub fn layer_usable(&self, layer: usize) -> bool {
        self.layers.get(layer).is_none_or(|l| l.visible && !l.locked)
    }

    pub fn add_layer(&mut self, name: impl Into<String>) -> usize {
        self.layers.push(Layer::new(name));
        self.layers.len() - 1
    }

    /// Delete a layer: its contents move to the first layer.
    pub fn remove_layer(&mut self, layer: usize) {
        if layer == 0 || layer >= self.layers.len() {
            return;
        }
        self.layers.remove(layer);
        let fix = |l: &mut usize| {
            if *l == layer {
                *l = 0;
            } else if *l > layer {
                *l -= 1;
            }
        };
        self.parts.iter_mut().for_each(|p| fix(&mut p.layer));
        self.decor.iter_mut().for_each(|d| fix(&mut d.layer));
        fix(&mut self.current_layer);
    }

    /// The track that can be changed: on a layer neither hidden nor locked.
    pub fn usable_parts(&self) -> Vec<crate::PartId> {
        self.parts.iter().filter(|p| self.layer_usable(p.layer)).map(|p| p.id).collect()
    }

    pub fn set_parts_layer(&mut self, ids: &[crate::PartId], layer: usize) {
        for p in self.parts.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.layer = layer;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_hit_and_move() {
        let r = Shape::Rect {
            center: Vec2::new(100.0, 50.0),
            w: 200.0,
            h: 100.0,
            angle: 0.0,
            preset: Preset::Building,
            label: String::new(),
        };
        assert!(r.hit(Vec2::new(150.0, 60.0), 1.0));
        assert!(!r.hit(Vec2::new(250.0, 60.0), 1.0));
        assert_eq!(r.label(), "Bâtiment");
        let d = Shape::Dimension { a: Vec2::new(0.0, 0.0), b: Vec2::new(1234.0, 0.0) };
        assert_eq!(d.label(), "Cote 123,4 cm");
        assert!(d.hit(Vec2::new(600.0, 2.0), 3.0));
        let mut t = Shape::Text { at: Vec2::new(0.0, 0.0), text: "Gare".into(), size: 20.0, angle: 0.0 };
        t.translate(Vec2::new(10.0, 5.0));
        assert!(t.hit(Vec2::new(10.0, 5.0), 0.0));
        let poly = vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
        assert!(point_in_polygon(Vec2::new(2.0, 2.0), &poly) && !point_in_polygon(Vec2::new(8.0, 8.0), &poly));
    }

    #[test]
    fn dashes_curves_and_points() {
        let v = Vec2::new;
        let cut = Dash::Dashed.cut(&[v(0.0, 0.0), v(100.0, 0.0), v(100.0, 60.0)], 2.0);
        let drawn: f64 = cut.iter().flat_map(|l| l.windows(2).map(|w| w[0].distance(w[1])).collect::<Vec<_>>()).sum();
        assert_eq!(cut.len(), 10);
        assert!((drawn - 100.0).abs() < 1e-6, "10 dashes of 10 mm: {drawn}");
        assert_eq!(Dash::Solid.cut(&[v(0.0, 0.0), v(9.0, 0.0)], 1.0).len(), 1);

        // the arc stays at the same distance from its centre
        let arc = arc_through(v(100.0, 0.0), v(0.0, 100.0), v(-100.0, 0.0));
        assert!(arc.iter().all(|p| (p.length() - 100.0).abs() < 1e-6) && arc.iter().all(|p| p.y > -1e-6));
        let pts = [v(0.0, 0.0), v(100.0, 50.0), v(200.0, 0.0), v(100.0, -80.0)];
        let curve = smooth(&pts, true);
        assert!(pts.iter().all(|p| curve.iter().any(|q| q.distance(*p) < 1e-6)), "through every point");

        let mut l = Layout::default();
        let square = Shape::Rect {
            center: v(0.0, 0.0),
            w: 100.0,
            h: 100.0,
            angle: 0.0,
            preset: Preset::Water,
            label: String::new(),
        };
        let id = l.add_styled(square, 0, Style { outline: true, ..Default::default() });
        assert_eq!(l.pick_decor(v(0.0, 0.0), 3.0), None, "nothing to hold inside an outline");
        assert_eq!(l.pick_decor(v(50.0, 10.0), 3.0), Some(id));
        let s = &mut l.decor_mut(id).unwrap().shape;
        s.move_handle(2, v(150.0, 50.0));
        assert_eq!((s.bounds().min, s.bounds().max), (v(-50.0, -50.0), v(150.0, 50.0)));
        assert_eq!(Layout::from_json(&l.to_json()).unwrap().decor, l.decor);

        let mut line = Shape::Line { pts: vec![v(0.0, 0.0), v(10.0, 0.0)], width: 1.0, color: Rgba([0; 4]) };
        let (i, at) = line.middles()[0];
        line.insert_point(i, at);
        assert_eq!(line.handles(), [v(0.0, 0.0), v(5.0, 0.0), v(10.0, 0.0)]);
        assert!(line.remove_point(1) && !line.remove_point(0));
    }

    #[test]
    fn layers_hide_lock_and_merge_back() {
        let mut l = Layout::default();
        assert_eq!(l.layers.len(), 1);
        let top = l.add_layer("Niveau haut");
        let a = l.add_decor(
            Shape::Circle { center: Vec2::ZERO, radius: 50.0, preset: Preset::Water, label: String::new() },
            top,
        );
        assert_eq!(l.pick_decor(Vec2::new(10.0, 0.0), 1.0), Some(a));
        l.layers[top].locked = true;
        assert_eq!(l.pick_decor(Vec2::new(10.0, 0.0), 1.0), None, "locked layers cannot be picked");
        l.layers[top].locked = false;
        l.layers[top].visible = false;
        assert!(!l.layer_visible(top));
        l.remove_layer(top);
        assert_eq!(l.decor[0].layer, 0);
        assert_eq!(l.layers.len(), 1);
        let json = l.to_json();
        assert_eq!(Layout::from_json(&json).unwrap().decor, l.decor);
    }

    #[test]
    fn calibrating_the_background() {
        let mut b = Background { path: "plan.png".into(), origin: Vec2::new(0.0, 0.0), width: 1000.0, opacity: 0.5 };
        // two points 200 mm apart on screen are really 500 mm apart
        b.calibrate(Vec2::new(100.0, 100.0), Vec2::new(300.0, 100.0), 500.0);
        assert!((b.width - 2500.0).abs() < 1e-9);
        assert!(b.origin.distance(Vec2::new(-150.0, -150.0)) < 1e-9, "the first point stays put");
    }

    #[test]
    fn bezier_lines_are_shaped_by_their_handles() {
        let v = Vec2::new;
        let pts = vec![v(0.0, 0.0), v(100.0, 0.0), v(200.0, 100.0)];
        let line = Shape::Line { pts, width: 2.0, color: Rgba([0, 0, 0, 255]) };
        let mut d = Decor::new(1, 0, line);
        d.style.join = Join::Smooth;
        let before = d.edge_points();
        d.set_join(Join::Bezier);
        assert_eq!(d.shape.handles().len(), 7);
        for p in d.edge_points() {
            let near = before.iter().map(|q| q.distance(p)).fold(f64::MAX, f64::min);
            assert!(near < 6.0, "the look is kept: {near}");
        }
        // a handle turns the one across the point
        d.move_handle(4, v(100.0, 60.0));
        let h = d.shape.handles();
        assert!((h[2] - h[3]).cross(h[4] - h[3]).abs() < 1e-6 && h[2].y < 0.0);
        // a point takes its handles along
        d.move_handle(3, v(110.0, 10.0));
        assert!((d.shape.handles()[4] - v(110.0, 70.0)).length() < 1e-9);
        // a point added changes nothing to see; taken away, the curve is one again
        let before = d.edge_points();
        let (i, at) = d.middles()[0];
        d.insert_point(i, at);
        assert_eq!(d.shape.handles().len(), 10);
        assert!(d.shape.handles()[i].distance(at) < 1e-9);
        for p in d.edge_points() {
            assert!(before.windows(2).any(|w| geom::Segment::Line { a: w[0], b: w[1] }.distance_to(p) < 0.5));
        }
        assert!(d.remove_point(i) && !d.remove_point(1));
        assert!(d.remove_point(0) && !d.remove_point(0));
        d.set_join(Join::Straight);
        assert_eq!(d.shape.handles().len(), 2);
    }

    #[test]
    fn a_turned_text_is_picked_where_it_shows() {
        let t = Shape::Text {
            at: Vec2::ZERO,
            text: "Gare centrale".into(),
            size: 20.0,
            angle: std::f64::consts::FRAC_PI_2,
        };
        assert!(t.hit(Vec2::new(0.0, 60.0), 1.0) && !t.hit(Vec2::new(60.0, 0.0), 1.0));
        let size = t.bounds().size();
        assert!(size.y > 100.0 && size.x < 30.0, "{size:?}");
    }

    #[test]
    fn an_arc_whose_points_fall_together_stays_on_the_plan() {
        let (a, b) = (Vec2::new(10.0, 10.0), Vec2::new(50.0, 20.0));
        for p in [[a, b, a], [a, a, b], [a, b, b], [a, a, a]] {
            let arc = arc_through(p[0], p[1], p[2]);
            assert!(arc.iter().all(|q| q.x.is_finite() && q.y.is_finite()), "{p:?}: {arc:?}");
        }
    }

    #[test]
    fn deleting_a_layer_keeps_the_active_one() {
        let mut l = Layout::default();
        let (a, b) = (l.add_layer("A"), l.add_layer("B"));
        l.current_layer = b;
        l.remove_layer(a);
        assert_eq!(l.layers[l.current_layer].name, "B");
        l.remove_layer(l.current_layer);
        assert_eq!(l.current_layer, 0);
    }
}
