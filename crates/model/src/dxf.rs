//! Export a layout as an ASCII DXF drawing (AutoCAD R12, `AC1009`), the
//! simplest version every CAD program reads.
//!
//! Units are millimetres, y up, as in the layout. Layers:
//! - `TABLE`: the table outline (`LINE`s);
//! - `CENTERLINE`: the track centrelines, one `LINE` or `ARC` per segment;
//! - `RAILS`: both rails, offset by half the gauge on each side;
//! - `DECOR`: buildings, zones and drawn lines; `NOTES`: texts and dimensions;
//! - `LABELS`: the article number of each part (`TEXT`), at its middle.

use crate::Layout;
use crate::decor::{Dash, Decor, EDGE_WIDTH, Shape, dimension_text};
use geom::{Segment, Vec2};
use std::fmt::Write;

pub const LAYER_TABLE: &str = "TABLE";
pub const LAYER_CENTERLINE: &str = "CENTERLINE";
pub const LAYER_RAILS: &str = "RAILS";
pub const LAYER_LABELS: &str = "LABELS";
/// Pits of turntables and traversers.
pub const LAYER_PITS: &str = "PITS";

/// Buildings, zones and lines.
pub const LAYER_DECOR: &str = "DECOR";
/// Texts and dimensions.
pub const LAYER_NOTES: &str = "NOTES";

/// Layers with their AutoCAD colour index.
const LAYERS: [(&str, u8); 7] = [
    (LAYER_TABLE, 8),
    (LAYER_CENTERLINE, 1),
    (LAYER_RAILS, 7),
    (LAYER_LABELS, 3),
    (LAYER_PITS, 5),
    (LAYER_DECOR, 4),
    (LAYER_NOTES, 2),
];

/// DXF text, written as `group code` / `value` line pairs.
struct Dxf(String);

impl Dxf {
    fn pair(&mut self, code: u16, value: impl std::fmt::Display) {
        let _ = write!(self.0, "{code}\n{value}\n");
    }

    fn num(&mut self, code: u16, v: f64) {
        // avoid "-0.000000"
        let v = if v.abs() < 5e-7 { 0.0 } else { v };
        self.pair(code, format!("{v:.6}"));
    }

    fn point(&mut self, code: u16, p: Vec2) {
        self.num(code, p.x);
        self.num(code + 10, p.y);
        self.num(code + 20, 0.0);
    }

    fn line(&mut self, layer: &str, a: Vec2, b: Vec2) {
        self.pair(0, "LINE");
        self.pair(8, layer);
        self.point(10, a);
        self.point(11, b);
    }

    /// A centreline segment: `LINE`, or `ARC` (counter-clockwise from its start angle,
    /// in degrees, as in the layout).
    fn segment(&mut self, layer: &str, s: &Segment) {
        match *s {
            Segment::Line { a, b } => self.line(layer, a, b),
            Segment::Arc { center, radius, start, sweep } => {
                let a0 = start.to_degrees().rem_euclid(360.0);
                self.pair(0, "ARC");
                self.pair(8, layer);
                self.point(10, center);
                self.num(40, radius);
                self.num(50, a0);
                self.num(51, (a0 + sweep.to_degrees()).rem_euclid(360.0));
            }
        }
    }

    /// Centred text, turned by `angle` radians.
    fn text(&mut self, layer: &str, at: Vec2, height: f64, angle: f64, text: &str) {
        self.pair(0, "TEXT");
        self.pair(8, layer);
        self.point(10, at);
        self.num(40, height);
        self.pair(1, ascii(text));
        self.num(50, angle.to_degrees());
        self.pair(72, 4); // "middle": centred both ways on the alignment point
        self.point(11, at);
    }

    fn decor(&mut self, d: &Decor) {
        let shape = &*d.drawn();
        let path = |s: &mut Self, pts: &[Vec2], width| {
            for l in d.style.dash.cut(pts, width) {
                l.windows(2).for_each(|w| s.line(LAYER_DECOR, w[0], w[1]));
            }
        };
        match shape {
            Shape::Text { at, text, size, angle } => self.text(LAYER_NOTES, *at, *size, *angle, text),
            Shape::Dimension { a, b } => {
                let along = (*b - *a).normalized();
                let tick = along.perp() * 5.0;
                self.line(LAYER_NOTES, *a, *b);
                for p in [*a, *b] {
                    self.line(LAYER_NOTES, p - tick, p + tick);
                }
                let mut angle = along.y.atan2(along.x);
                if angle.abs() > std::f64::consts::FRAC_PI_2 + 1e-9 {
                    angle += std::f64::consts::PI; // never upside down
                }
                let above = Vec2::from_angle(angle).perp() * 10.0;
                self.text(LAYER_NOTES, a.lerp(*b, 0.5) + above, 10.0, angle, &dimension_text(*a, *b));
            }
            Shape::Circle { center, radius, .. } if d.style.dash == Dash::Solid => {
                self.pair(0, "CIRCLE");
                self.pair(8, LAYER_DECOR);
                self.point(10, *center);
                self.num(40, *radius);
            }
            Shape::Line { pts, width, .. } => path(self, pts, *width),
            _ => path(self, &d.edge(), EDGE_WIDTH),
        }
        for (pts, ..) in d.strokes() {
            pts.windows(2).for_each(|w| self.line(LAYER_DECOR, w[0], w[1]));
        }
        if let Shape::Rect { label, .. } | Shape::Polygon { label, .. } | Shape::Circle { label, .. } = shape
            && !label.is_empty()
        {
            self.text(LAYER_NOTES, shape.bounds().center(), 12.0, 0.0, label);
        }
    }

    fn section(&mut self, name: &str, body: impl FnOnce(&mut Self)) {
        self.pair(0, "SECTION");
        self.pair(2, name);
        body(self);
        self.pair(0, "ENDSEC");
    }
}

/// R12 text is 8-bit: non-ASCII characters are written as AutoCAD `\U+XXXX` escapes.
fn ascii(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            ' '..='~' => out.push(c),
            c if (c as u32) < 0x20 => out.push(' '),
            c => {
                let _ = write!(out, "\\U+{:04X}", c as u32);
            }
        }
    }
    out
}

/// Write the layout as the text of a `.dxf` file, in millimetres.
pub fn export_dxf(layout: &Layout) -> String {
    let mut d = Dxf(String::new());
    let table = layout.table.bounds();
    let extents = table.union(layout.bounds());

    d.section("HEADER", |d| {
        d.pair(9, "$ACADVER");
        d.pair(1, "AC1009");
        d.pair(9, "$INSUNITS");
        d.pair(70, 4); // millimetres
        d.pair(9, "$EXTMIN");
        d.point(10, extents.min);
        d.pair(9, "$EXTMAX");
        d.point(10, extents.max);
    });

    d.section("TABLES", |d| {
        d.pair(0, "TABLE");
        d.pair(2, "LTYPE");
        d.pair(70, 1);
        d.pair(0, "LTYPE");
        d.pair(2, "CONTINUOUS");
        d.pair(70, 0);
        d.pair(3, "Solid line");
        d.pair(72, 65);
        d.pair(73, 0);
        d.num(40, 0.0);
        d.pair(0, "ENDTAB");

        d.pair(0, "TABLE");
        d.pair(2, "LAYER");
        d.pair(70, LAYERS.len());
        for (name, color) in LAYERS {
            d.pair(0, "LAYER");
            d.pair(2, name);
            d.pair(70, 0);
            d.pair(62, color);
            d.pair(6, "CONTINUOUS");
        }
        d.pair(0, "ENDTAB");
    });

    d.section("ENTITIES", |d| {
        for board in &layout.table.boards {
            let outline = board.outline();
            for i in 0..outline.len() {
                d.line(LAYER_TABLE, outline[i], outline[(i + 1) % outline.len()]);
            }
        }
        for m in layout.table.frame_members() {
            d.line(LAYER_TABLE, m.a, m.b);
        }
        for p in layout.visible_parts() {
            let def = layout.def_of(p);
            let half_gauge = catalog::gauge_mm(&def.scale) / 2.0;
            let segments = layout.world_track(p);
            for s in &layout.world_outline(p) {
                d.segment(LAYER_PITS, s);
            }
            for s in &segments {
                d.segment(LAYER_CENTERLINE, s);
            }
            for s in &segments {
                for side in [half_gauge, -half_gauge] {
                    let rail = s.offset(side);
                    if !matches!(rail, Segment::Arc { radius, .. } if radius <= 0.0) {
                        d.segment(LAYER_RAILS, &rail);
                    }
                }
            }
            let label = if def.article.is_empty() { &def.description } else { &def.article };
            if !label.is_empty() && !segments.is_empty() {
                d.text(LAYER_LABELS, layout.part_bounds(p).center(), half_gauge, 0.0, label);
            }
        }
        for item in layout.decor.iter().filter(|x| layout.layer_visible(x.layer)) {
            d.decor(item);
        }
    });

    d.pair(0, "EOF");
    d.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};
    use catalog::Catalog;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn layout(t: Template) -> Layout {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&p).unwrap();
        let mut l = Layout::default();
        build(&mut l, t, |k| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new)).unwrap();
        l
    }

    /// The file as (group code, value) pairs, checking that codes and values alternate.
    fn pairs(text: &str) -> Vec<(u16, String)> {
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len() % 2, 0, "odd number of lines");
        lines
            .chunks(2)
            .map(|c| {
                (c[0].trim().parse::<u16>().unwrap_or_else(|_| panic!("bad group code {:?}", c[0])), c[1].to_owned())
            })
            .collect()
    }

    /// Entities as their (type, group code → value) lists.
    fn entities(p: &[(u16, String)]) -> Vec<(String, Vec<(u16, String)>)> {
        let start = p.iter().position(|(c, v)| *c == 2 && v == "ENTITIES").expect("ENTITIES section") + 1;
        let mut out: Vec<(String, Vec<(u16, String)>)> = Vec::new();
        for (c, v) in &p[start..] {
            if *c == 0 {
                if v == "ENDSEC" {
                    break;
                }
                out.push((v.clone(), Vec::new()));
            } else {
                out.last_mut().expect("entity").1.push((*c, v.clone()));
            }
        }
        out
    }

    fn get(fields: &[(u16, String)], code: u16) -> f64 {
        fields.iter().find(|(c, _)| *c == code).map(|(_, v)| v.parse().unwrap()).expect("group code")
    }

    #[test]
    fn file_is_well_formed() {
        let text = export_dxf(&layout(Template::OvalWithSiding));
        let p = pairs(&text);
        assert_eq!(p.last(), Some(&(0, "EOF".to_owned())));
        let mut open = false;
        let mut sections = Vec::new();
        for (i, (c, v)) in p.iter().enumerate() {
            match (c, v.as_str()) {
                (0, "SECTION") => {
                    assert!(!open, "nested section");
                    open = true;
                    sections.push(p[i + 1].1.clone());
                }
                (0, "ENDSEC") => {
                    assert!(open, "ENDSEC without SECTION");
                    open = false;
                }
                _ => {}
            }
        }
        assert!(!open, "unterminated section");
        assert_eq!(sections, ["HEADER", "TABLES", "ENTITIES"]);
        for (name, _) in LAYERS {
            assert!(p.windows(2).any(|w| w[0] == (0, "LAYER".into()) && w[1] == (2, name.into())), "layer {name}");
        }
        // every entity is on a declared layer
        for (kind, fields) in entities(&p) {
            let layer = &fields.iter().find(|(c, _)| *c == 8).expect("layer").1;
            assert!(LAYERS.iter().any(|(n, _)| n == layer), "{kind} on {layer}");
        }
    }

    #[test]
    fn centerline_matches_the_segments() {
        for t in Template::ALL {
            let l = layout(t);
            let segments: Vec<Segment> = l.parts.iter().flat_map(|p| l.world_segments(p)).collect();
            let ents = entities(&pairs(&export_dxf(&l)));
            let on = |layer: &str| -> Vec<(String, Vec<(u16, String)>)> {
                ents.iter().filter(|(_, f)| f.iter().any(|(c, v)| *c == 8 && v == layer)).cloned().collect()
            };
            let center = on(LAYER_CENTERLINE);
            assert_eq!(center.len(), segments.len(), "{t:?}");
            assert_eq!(on(LAYER_RAILS).len(), 2 * segments.len(), "{t:?}");
            assert_eq!(on(LAYER_TABLE).len(), 4);
            assert_eq!(on(LAYER_LABELS).len(), l.parts.len());
            let mut arcs = 0;
            for ((kind, f), s) in center.iter().zip(&segments) {
                let close = |p: Vec2, q: Vec2| p.distance(q) < 1e-3;
                match (kind.as_str(), s) {
                    ("LINE", Segment::Line { a, b }) => {
                        assert!(close(Vec2::new(get(f, 10), get(f, 20)), *a));
                        assert!(close(Vec2::new(get(f, 11), get(f, 21)), *b));
                    }
                    ("ARC", Segment::Arc { radius, sweep, .. }) => {
                        let c = Vec2::new(get(f, 10), get(f, 20));
                        let r = get(f, 40);
                        let (a0, a1) = (get(f, 50).to_radians(), get(f, 51).to_radians());
                        assert!((r - radius).abs() < 1e-3);
                        assert!(close(c + Vec2::from_angle(a0) * r, s.start_point()), "{t:?}: {f:?} vs {s:?}");
                        assert!(close(c + Vec2::from_angle(a1) * r, s.end_point()), "{t:?}: {f:?} vs {s:?}");
                        let span = (a1 - a0).rem_euclid(std::f64::consts::TAU);
                        assert!((span - sweep).abs() < 1e-5, "{t:?}: counter-clockwise span");
                        arcs += 1;
                    }
                    _ => panic!("{kind} for {s:?}"),
                }
            }
            assert!(arcs >= 12, "{t:?}");
        }
    }

    #[test]
    fn labels_are_ascii() {
        assert_eq!(ascii("Courbe 30°"), "Courbe 30\\U+00B0");
        assert_eq!(ascii("a\tb"), "a b");
    }
}
