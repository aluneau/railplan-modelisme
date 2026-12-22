//! Everything on the plan that is not track: labels, dimensions, buildings and
//! zones, lines, the layers they and the track sit on, and a background image.

use crate::Layout;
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

    pub fn label_fr(self) -> &'static str {
        match self {
            Preset::Building => "Bâtiment",
            Preset::Platform => "Quai",
            Preset::Road => "Route",
            Preset::Water => "Eau",
            Preset::Grass => "Herbe",
            Preset::Rock => "Rocher",
            Preset::Custom => "Zone",
        }
    }

    /// Fill colour.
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
}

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
    vec![Layer::new("Principal")]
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
    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        match self {
            Shape::Text { at, text, size, .. } => {
                let w = text.chars().count() as f64 * size * 0.55;
                b.include(*at - Vec2::new(w / 2.0, size / 2.0));
                b.include(*at + Vec2::new(w / 2.0, size / 2.0));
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
            Shape::Text { .. } => self.bounds().expand(tol).contains(p),
            Shape::Dimension { a, b } => geom::Segment::Line { a: *a, b: *b }.distance_to(p) <= tol,
            Shape::Line { pts, width, .. } => {
                pts.windows(2).any(|w| geom::Segment::Line { a: w[0], b: w[1] }.distance_to(p) <= tol + width / 2.0)
            }
            Shape::Circle { center, radius, .. } => center.distance(p) <= radius + tol,
            Shape::Rect { .. } | Shape::Polygon { .. } => {
                let pts = self.outline();
                inside(&pts, p)
                    || pts
                        .iter()
                        .zip(pts.iter().cycle().skip(1))
                        .any(|(a, b)| geom::Segment::Line { a: *a, b: *b }.distance_to(p) <= tol)
            }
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
    pub fn label_fr(&self) -> String {
        match self {
            Shape::Text { text, .. } => format!("Texte « {text} »"),
            Shape::Dimension { a, b } => format!("Cote {:.1} cm", a.distance(*b) / 10.0).replace('.', ","),
            Shape::Rect { preset, label, .. }
            | Shape::Polygon { preset, label, .. }
            | Shape::Circle { preset, label, .. } => {
                if label.is_empty() {
                    preset.label_fr().to_owned()
                } else {
                    label.clone()
                }
            }
            Shape::Line { .. } => "Ligne".into(),
        }
    }

    /// Filled areas go under the track; labels and dimensions over it.
    pub fn is_area(&self) -> bool {
        matches!(self, Shape::Rect { .. } | Shape::Polygon { .. } | Shape::Circle { .. })
    }
}

/// The figure written on a dimension line.
pub fn dimension_text(a: Vec2, b: Vec2) -> String {
    format!("{:.1} cm", a.distance(b) / 10.0).replace('.', ",")
}

/// Point in polygon (even-odd rule).
pub fn inside(poly: &[Vec2], p: Vec2) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
    }
    c
}

impl Layout {
    pub fn add_decor(&mut self, shape: Shape, layer: usize) -> DecorId {
        let id = self.decor.iter().map(|d| d.id + 1).max().unwrap_or(1);
        self.decor.push(Decor { id, layer, shape });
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
        let over = self.decor.iter().rev().filter(usable).find(|d| !d.shape.is_area() && d.shape.hit(p, tol));
        over.or_else(|| self.decor.iter().rev().filter(usable).find(|d| d.shape.is_area() && d.shape.hit(p, tol)))
            .map(|d| d.id)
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
        assert_eq!(r.label_fr(), "Bâtiment");
        let d = Shape::Dimension { a: Vec2::new(0.0, 0.0), b: Vec2::new(1234.0, 0.0) };
        assert_eq!(d.label_fr(), "Cote 123,4 cm");
        assert!(d.hit(Vec2::new(600.0, 2.0), 3.0));
        let mut t = Shape::Text { at: Vec2::new(0.0, 0.0), text: "Gare".into(), size: 20.0, angle: 0.0 };
        t.translate(Vec2::new(10.0, 5.0));
        assert!(t.hit(Vec2::new(10.0, 5.0), 0.0));
        let poly = vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
        assert!(inside(&poly, Vec2::new(2.0, 2.0)) && !inside(&poly, Vec2::new(8.0, 8.0)));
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
}
