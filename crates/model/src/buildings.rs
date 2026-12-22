//! Buildings of the libraries on the plan: their outline as a block, and the lines of their drawing.

use crate::Layout;
use crate::decor::{Decor, Shape};
use catalog::structures::{Building, footprint};
use geom::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A line of the drawing, in parts of the width and depth of the block, from its middle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub pts: Vec<Vec2>,
    /// Millimetres.
    pub width: f64,
    pub color: [u8; 3],
}

/// Where a block of the scenery comes from, and how it is drawn.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Drawing {
    /// Maker, name and article, separated by tabs, as in the libraries.
    pub title: String,
    pub scale: String,
    pub strokes: Vec<Stroke>,
}

/// Drawings with more lines than this are shown as a plain block.
const MOST: usize = 1500;

/// The lines of a structure of a library.
pub fn strokes(body: &[Vec<String>]) -> Vec<Stroke> {
    let Some(b) = footprint(body) else { return Vec::new() };
    let (c, size) = (b.center(), b.size());
    let small = |pts: Vec<Vec2>| -> Vec<Vec2> {
        pts.into_iter().map(|p| p - c).map(|p| Vec2::new(p.x / size.x, p.y / size.y)).collect()
    };
    let out: Vec<Stroke> = crate::xtc_draw::read_draw(&[], body)
        .shapes
        .into_iter()
        .filter_map(|s| match s {
            Shape::Line { pts, width, color } => {
                Some(Stroke { pts: small(pts), width, color: [color.0[0], color.0[1], color.0[2]] })
            }
            Shape::Text { .. } | Shape::Dimension { .. } => None,
            area => {
                let d = Decor::new(0, 0, area);
                Some(Stroke { pts: small(d.edge()), width: 0.6, color: d.edge_color() })
            }
        })
        .filter(|s| s.pts.len() > 1)
        .collect();
    if out.len() > MOST { Vec::new() } else { out }
}

pub fn drawing(b: &Building) -> Drawing {
    Drawing { title: b.title(), scale: b.scale.clone(), strokes: strokes(&b.body) }
}

impl Decor {
    /// The lines of the drawing, on the layout.
    pub fn strokes(&self) -> impl Iterator<Item = (Vec<Vec2>, f64, [u8; 3])> + '_ {
        let place = match &self.shape {
            Shape::Rect { center, w, h, angle, .. } => Some((*center, *w, *h, *angle)),
            _ => None,
        };
        let lines = self.drawing.as_ref().map_or(&[][..], |d| &d.strokes);
        place.into_iter().flat_map(move |(c, w, h, a)| {
            lines.iter().map(move |s| {
                (s.pts.iter().map(|p| c + Vec2::new(p.x * w, p.y * h).rotate(a)).collect(), s.width, s.color)
            })
        })
    }
}

impl Layout {
    /// Give the buildings the size and drawing of the libraries. Returns how many changed, and how many
    /// the libraries do not know.
    pub fn update_buildings(&mut self, library: &[Building]) -> (usize, usize) {
        let known: HashMap<(String, &str), &Building> =
            library.iter().map(|b| ((b.title(), b.scale.as_str()), b)).collect();
        let (mut changed, mut unknown) = (0, 0);
        for d in &mut self.decor {
            let Some(old) = &d.drawing else { continue };
            let Some(b) = known.get(&(old.title.clone(), old.scale.as_str())) else {
                unknown += 1;
                continue;
            };
            let new = drawing(b);
            if let Shape::Rect { w, h, .. } = &mut d.shape
                && (*old != new || (*w - b.size.x).abs() > 0.01 || (*h - b.size.y).abs() > 0.01)
            {
                (*w, *h) = (b.size.x, b.size.y);
                d.drawing = Some(new);
                changed += 1;
            }
        }
        (changed, unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decor::Preset;

    fn shed(depth: f64) -> Building {
        let text = format!(
            "STRUCTURE HO \"Faller\tShed\t110\"\n\tL3 0 0 0 0 0 4 0 0\n\tL3 0 0 4 0 0 4 {depth} 0\n\tF3 255 0 4\n\t\t1 1 0\n\t\t2 1 0\n\t\t2 2 0\n\t\t1 2 0\n\tA3 0 0 0.5 3 1 0 0 360\n\tEND\n"
        );
        catalog::structures::parse(&text).remove(0)
    }

    #[test]
    fn a_building_keeps_its_drawing_when_moved_and_is_updated() {
        let b = shed(2.0);
        let mut l = Layout::default();
        let rect = Shape::Rect {
            center: Vec2::new(500.0, 300.0),
            w: b.size.x,
            h: b.size.y,
            angle: 0.0,
            preset: Preset::Building,
            label: b.name.clone(),
        };
        let id = l.add_decor(rect, 0);
        l.decor_mut(id).unwrap().drawing = Some(drawing(&b));
        let d = l.decor_mut(id).unwrap();
        let lines: Vec<_> = d.strokes().collect();
        assert_eq!(lines.len(), 3, "the wall, the filled part and the round one");
        assert!(lines[0].0[0].distance(Vec2::new(500.0 - 50.8, 300.0 - 25.4)) < 1e-6);
        d.shape.translate(Vec2::new(10.0, 0.0));
        assert!(d.strokes().next().unwrap().0[0].distance(Vec2::new(510.0 - 50.8, 300.0 - 25.4)) < 1e-6);
        assert_eq!(l.update_buildings(&[shed(2.0)]), (0, 0));
        assert_eq!(l.update_buildings(&[shed(3.0)]), (1, 0));
        assert!((l.decor[0].shape.bounds().size().y - 76.2).abs() < 1e-6);
        assert_eq!(l.update_buildings(&[]), (0, 1));
        let back = Layout::from_json(&l.to_json()).unwrap();
        assert_eq!(back.decor, l.decor);
        // and through a file of XTrackCAD, turned
        if let Shape::Rect { angle, .. } = &mut l.decor[0].shape {
            *angle = 0.7;
        }
        let (back, _) = crate::xtc::import_xtc(&crate::xtc_export::export_xtc(&l));
        let (a, b) = (&l.decor[0], &back.decor[0]);
        assert_eq!(a.drawing.as_ref().unwrap().title, b.drawing.as_ref().unwrap().title);
        let ends = |d: &Decor| d.strokes().map(|s| s.0[0]).collect::<Vec<_>>();
        assert_eq!(ends(a).len(), ends(b).len());
        for (p, q) in ends(a).into_iter().zip(ends(b)) {
            assert!(p.distance(q) < 0.05, "{p:?} {q:?}");
        }
    }
}
