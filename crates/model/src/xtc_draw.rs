//! Labels, dimensions, zones and lines in XTrackCAD layout files: `DRAW`
//! records, whose body lists shapes in a local frame (inches, clockwise degrees).

use crate::Layout;
use crate::decor::{Dash, Decor, Join, Preset, Rgba, Shape, Style};
use catalog::xtp_write::{inch, point, quoted};
use catalog::{MM_PER_INCH, xtc_angle_to_rad};
use geom::Vec2;
use std::fmt::Write;

/// Text sizes are in points, 72 to the inch.
const POINT: f64 = MM_PER_INCH / 72.0;
/// Line width of outlines and dimensions, in inches.
const THIN: &str = "0.040000";

/// XTrackCAD's `drawLineType_e`.
fn line_type(d: Dash) -> u8 {
    match d {
        Dash::Solid => 0,
        Dash::Dashed => 1,
        Dash::Dotted => 2,
        Dash::DashDot => 3,
    }
}

fn dash_of(kind: Option<f64>) -> Dash {
    match kind.map(|k| k as i64) {
        Some(1) => Dash::Dashed,
        Some(2) => Dash::Dotted,
        // dash-dot, dash-dot-dot, centre and phantom lines
        Some(3..=6) => Dash::DashDot,
        _ => Dash::Solid,
    }
}

fn color(c: Rgba) -> u32 {
    let [r, g, b, _] = c.0;
    u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

/// From the centre of a text to the left end of its baseline.
fn text_origin(text: &str, size: f64, angle: f64) -> Vec2 {
    Vec2::new(-(text.chars().count() as f64) * size * 0.275, -size * 0.35).rotate(angle)
}

fn text_line(at: Vec2, text: &str, size: f64, angle: f64) -> String {
    let degrees = (-angle.to_degrees()).rem_euclid(360.0);
    format!(
        "Z 0 {} {degrees:.6} 0 {:.6} {}",
        point(at + text_origin(text, size, angle)),
        size / POINT,
        quoted(&text.replace(['\r', '\n'], " "))
    )
}

fn edge_ink(d: &Decor) -> Rgba {
    let [r, g, b] = d.edge_color();
    Rgba([r, g, b, 255])
}

/// A building of the libraries, as a structure.
fn write_building(
    o: &mut String,
    index: usize,
    layer: usize,
    b: &crate::buildings::Drawing,
    (center, size, angle): (Vec2, Vec2, f64),
) {
    let turn = (-angle.to_degrees()).rem_euclid(360.0);
    let scale = if b.scale.is_empty() { "HO" } else { &b.scale };
    let title = quoted(&b.title);
    let _ = writeln!(o, "STRUCTURE {index} {layer} 0 0 0 {scale} 1 {} 0 {turn:.6} {title}", point(center));
    for s in &b.strokes {
        let [r, g, bl] = s.color;
        let c = color(Rgba([r, g, bl, 255]));
        let at = |p: Vec2| point(Vec2::new(p.x * size.x, p.y * size.y));
        for w in s.pts.windows(2) {
            let _ = writeln!(o, "\tL3 {c} {} {} 0 {} 0", inch(s.width), at(w[0]), at(w[1]));
        }
    }
    let _ = writeln!(o, "\tEND$SEGS");
}

/// Write everything of the décor, numbered from `index`. Returns the next free number.
pub(crate) fn write_decor(o: &mut String, layout: &Layout, mut index: usize) -> usize {
    for d in &layout.decor {
        if let (Some(b), Shape::Rect { center, w, h, angle, .. }) = (&d.drawing, &d.shape)
            && !b.strokes.is_empty()
        {
            write_building(o, index, d.layer, b, (*center, Vec2::new(*w, *h), *angle));
            index += 1;
            continue;
        }
        if let (Shape::Line { pts, width, color: c }, Join::Bezier) = (&d.shape, d.style.join)
            && pts.len() >= 4
        {
            // one record for each curve: they are put together again when read
            for k in (0..pts.len() - 3).step_by(3) {
                let p: Vec<String> = pts[k..k + 4].iter().map(|p| point(*p)).collect();
                let (ink, w, dash) = (color(*c), inch(*width), line_type(d.style.dash));
                let head = format!("BZRLIN {index} {} 0 {ink} {w} HO 2", d.layer);
                let _ = writeln!(o, "{head} {} {dash} 0.000000 0.000000 \n\tEND$SEGS", p.join(" "));
                index += 1;
            }
            continue;
        }
        let mut lines: Vec<String> = Vec::new();
        let shape = &*d.drawn();
        match shape {
            Shape::Text { at, text, size, angle } => lines.push(text_line(*at, text, *size, *angle)),
            Shape::Dimension { a, b } => lines.push(format!("M3 0 {THIN} {} 0 {} 0 2", point(*a), point(*b))),
            Shape::Circle { center, radius, .. } if d.style.outline => {
                let ink = color(edge_ink(d));
                lines.push(format!("A3 {ink} {THIN} {} {} 0 0.000000 360.000000", inch(*radius), point(*center)));
            }
            Shape::Rect { .. } | Shape::Polygon { .. } if d.style.outline => {
                let pts = shape.outline();
                lines.push(format!("Y4 {} {THIN} {} 0 ", color(edge_ink(d)), pts.len()));
                lines.extend(pts.iter().map(|p| format!("\t{} 0", point(*p))));
            }
            Shape::Circle { center, radius, preset, .. } => {
                lines.push(format!("G3 {} 0.000000 {} {} 0", color(preset.fill()), inch(*radius), point(*center)));
            }
            Shape::Rect { preset, .. } | Shape::Polygon { preset, .. } => {
                let pts = shape.outline();
                lines.push(format!("F3 {} 0.000000 {}", color(preset.fill()), pts.len()));
                lines.extend(pts.iter().map(|p| format!("\t{} 0", point(*p))));
            }
            Shape::Line { pts, width, color: c } => {
                let w = inch(*width);
                lines.extend(
                    pts.windows(2).map(|s| format!("L3 {} {w} {} 0 {} 0", color(*c), point(s[0]), point(s[1]))),
                );
            }
        }
        if let Shape::Rect { label, .. } | Shape::Polygon { label, .. } | Shape::Circle { label, .. } = &d.shape
            && !label.is_empty()
        {
            lines.push(text_line(d.shape.bounds().center(), label, 12.0, 0.0));
        }
        let _ = writeln!(o, "DRAW {index} {} {} 0 0 0.000000 0.000000 0 0.000000", d.layer, line_type(d.style.dash));
        for l in lines {
            let _ = writeln!(o, "\t{l}");
        }
        let _ = writeln!(o, "\tEND$SEGS");
        index += 1;
    }
    index
}

/// `BZRLIN index layer options colour width scale visible`, four points, then the line type.
pub(crate) fn read_bezier(header: &[String]) -> Option<(Shape, Style)> {
    let num = |i: usize| catalog::number(header.get(i)?);
    let mut pts = Vec::new();
    for k in 0..4 {
        pts.push(Vec2::new(num(8 + 2 * k)?, num(9 + 2 * k)?) * MM_PER_INCH);
    }
    let [_, r, g, b] = (num(4)? as i64 as u32).to_be_bytes();
    let line = Shape::Line { pts, width: (num(5)? * MM_PER_INCH).max(1.0), color: Rgba([r, g, b, 255]) };
    Some((line, Style { join: Join::Bezier, dash: dash_of(num(16)), ..Default::default() }))
}

/// What a `DRAW` record holds: table edges and décor, in millimetres on the layout.
#[derive(Default)]
pub(crate) struct Drawing {
    pub edges: Vec<(Vec2, Vec2)>,
    pub shapes: Vec<Shape>,
    pub style: Style,
}

/// The ready-made look closest to a colour.
fn preset_like(c: [u8; 3]) -> Preset {
    let far = |p: &Preset| -> i32 {
        let f = p.fill().0;
        (0..3).map(|i| (i32::from(f[i]) - i32::from(c[i])).pow(2)).sum()
    };
    Preset::ALL.into_iter().chain([Preset::Custom]).min_by_key(far).unwrap()
}

/// A filled outline: a rectangle when its corners are square.
fn area(pts: Vec<Vec2>, preset: Preset) -> Shape {
    if let [a, b, c, d] = pts[..] {
        let (u, v) = (b - a, c - b);
        let (w, h) = (u.length(), v.length());
        if w > 0.1 && h > 0.1 && (a + v).distance(d) < 0.05 && (u.dot(v) / (w * h)).abs() < 1e-3 {
            return Shape::Rect { center: a.lerp(c, 0.5), w, h, angle: u.y.atan2(u.x), preset, label: String::new() };
        }
    }
    Shape::Polygon { pts, preset, label: String::new() }
}

/// A drawing of one shape, with its name at most: a style applies to a whole item.
fn only_shape(body: &[Vec<String>]) -> bool {
    let is_shape = |t: &Vec<String>| {
        t.first().is_some_and(|k| k.starts_with(|c: char| c.is_ascii_alphabetic()) && k != "Z" && !k.starts_with("END"))
    };
    body.iter().filter(|t| is_shape(t)).count() == 1
}

/// Read a `DRAW` record. Shapes of files older than XTrackCAD 3 are left out, except table edges.
pub(crate) fn read_draw(header: &[String], body: &[Vec<String>]) -> Drawing {
    let num = |t: &[String], i: usize| catalog::number(t.get(i)?);
    // DRAW index layer lineType 0 0 x y elev angle
    let turn = num(header, 9).map_or(0.0, |a| -a.to_radians());
    let origin = Vec2::new(num(header, 6).unwrap_or(0.0), num(header, 7).unwrap_or(0.0)) * MM_PER_INCH;
    let place = |p: Vec2| origin + (p * MM_PER_INCH).rotate(turn);
    let pt = |t: &[String], i: usize| Some(place(Vec2::new(num(t, i)?, num(t, i + 1)?)));

    let mut out = Drawing::default();
    out.style.dash = dash_of(num(header, 3));
    // the ready-made look an outline was drawn from
    let edge_like = |c: [u8; 3]| preset_like(c.map(|x| (f64::from(x) / 0.62).min(255.0) as u8));
    let mut i = 0;
    while i < body.len() {
        let t = &body[i][..];
        i += 1;
        let kind = t.first().map_or("", String::as_str);
        let rgb = num(t, 1).map_or([0; 3], |c| {
            let [_, r, g, b] = (c as i64 as u32).to_be_bytes();
            [r, g, b]
        });
        let width = (num(t, 2).unwrap_or(0.0) * MM_PER_INCH).max(1.0);
        let stroke = |pts: Vec<Vec2>| Shape::Line { pts, width, color: Rgba([rgb[0], rgb[1], rgb[2], 255]) };
        let shape = match kind {
            // table edge; the oldest files have no heights between the points
            "Q3" | "Q" => {
                let j = if t.len() >= 9 { 6 } else { 5 };
                if let (Some(a), Some(b)) = (pt(t, 3), pt(t, j)) {
                    out.edges.push((a, b));
                }
                None
            }
            "Z" => (|| {
                let (at, a, size, text) = (pt(t, 2)?, num(t, 4)?, num(t, 6)? * POINT, t.get(7)?);
                let text = text.replace("\\n", " ").replace('\n', " ").trim().to_owned();
                let angle = turn - a.to_radians();
                (!text.is_empty() && size > 0.0).then(|| Shape::Text {
                    at: at - text_origin(&text, size, angle),
                    text,
                    size,
                    angle,
                })
            })(),
            "M3" => pt(t, 3).zip(pt(t, 6)).map(|(a, b)| Shape::Dimension { a, b }),
            "L3" => match (pt(t, 3).zip(pt(t, 6)), out.shapes.last_mut()) {
                // the next stretch of the same line
                (Some((a, b)), Some(Shape::Line { pts, width: w, color }))
                    if pts.last().is_some_and(|p| p.distance(a) < 0.01)
                        && *w == width
                        && color.0[..3] == rgb
                        && a.distance(b) > 1e-3 =>
                {
                    pts.push(b);
                    None
                }
                (Some((a, b)), _) if a.distance(b) > 1e-3 => Some(stroke(vec![a, b])),
                _ => None,
            },
            "G3" => num(t, 3).zip(pt(t, 4)).filter(|(r, _)| *r > 0.0).map(|(r, center)| Shape::Circle {
                center,
                radius: r * MM_PER_INCH,
                preset: preset_like(rgb),
                label: String::new(),
            }),
            // A3 colour width radius x y elev start sweep, clockwise from north
            "A3" => (|| {
                let (r, c, a, sweep) = (num(t, 3)?.abs() * MM_PER_INCH, pt(t, 4)?, num(t, 7)?, num(t, 8)?);
                let sweep = sweep.clamp(-360.0, 360.0);
                let start = xtc_angle_to_rad(a) + turn;
                let n = (sweep.abs() / 7.5).ceil().max(2.0) as usize;
                let at = |k: usize| c + Vec2::from_angle(start - (sweep * k as f64 / n as f64).to_radians()) * r;
                if r > 0.0 && sweep.abs() >= 360.0 && only_shape(body) {
                    out.style.outline = true;
                    return Some(Shape::Circle { center: c, radius: r, preset: edge_like(rgb), label: String::new() });
                }
                (r > 0.0).then(|| stroke((0..=n).map(at).collect()))
            })(),
            // outline followed by its points, one per line
            "F3" | "F4" | "Y3" | "Y4" => {
                let n = num(t, 3).unwrap_or(0.0).max(0.0) as usize;
                let mut pts: Vec<Vec2> = body[i..].iter().take(n).map_while(|l| pt(l, 0)).collect();
                i += pts.len();
                if pts.len() < 2 {
                    None
                } else if kind.starts_with('F') {
                    (pts.len() > 2).then(|| area(pts, preset_like(rgb)))
                } else if pts.len() > 2 && t.get(4).is_none_or(|k| k != "2") && only_shape(body) {
                    out.style.outline = true;
                    Some(area(pts, edge_like(rgb)))
                } else {
                    // type 2 is an open line
                    if t.get(4).is_none_or(|k| k != "2") {
                        pts.push(pts[0]);
                    }
                    Some(stroke(pts))
                }
            }
            _ => None,
        };
        out.shapes.extend(shape);
    }
    // a zone and one text on it: its name
    if let [zone, Shape::Text { at, text, .. }] = &mut out.shapes[..]
        && zone.is_area()
        && zone.bounds().center().distance(*at) < 1.0
    {
        let name = std::mem::take(text);
        if let Shape::Rect { label, .. } | Shape::Polygon { label, .. } | Shape::Circle { label, .. } = zone {
            *label = name;
        }
        out.shapes.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decor::Layer;
    use crate::xtc::import_xtc;
    use crate::xtc_export::export_xtc;

    #[test]
    fn decor_and_layers_survive_a_round_trip() {
        let mut l = Layout::default();
        l.layers.push(Layer { name: "Décor \"été\"".into(), visible: false, locked: true });
        let v = Vec2::new;
        let label = "Gare".to_string();
        l.add_decor(Shape::Text { at: v(300.0, 200.0), text: "Vers \"Lyon\"".into(), size: 20.0, angle: 0.5 }, 0);
        l.add_decor(Shape::Dimension { a: v(10.0, 20.0), b: v(510.0, 20.0) }, 0);
        l.add_decor(
            Shape::Rect { center: v(400.0, 300.0), w: 180.0, h: 90.0, angle: 0.3, preset: Preset::Building, label },
            1,
        );
        let pts = vec![v(0.0, 0.0), v(100.0, 0.0), v(130.0, 80.0)];
        l.add_decor(Shape::Polygon { pts: pts.clone(), preset: Preset::Water, label: String::new() }, 1);
        l.add_decor(
            Shape::Circle { center: v(700.0, 300.0), radius: 45.0, preset: Preset::Rock, label: "Mont".into() },
            0,
        );
        l.add_decor(Shape::Line { pts, width: 3.0, color: Rgba([200, 30, 40, 255]) }, 0);
        let ring = Shape::Circle { center: v(100.0, 700.0), radius: 40.0, preset: Preset::Grass, label: String::new() };
        l.add_styled(ring, 0, Style { outline: true, dash: Dash::Dotted, ..Default::default() });
        let plot = Shape::Polygon {
            pts: vec![v(10.0, 500.0), v(90.0, 510.0), v(60.0, 590.0)],
            preset: Preset::Water,
            label: "Pré".into(),
        };
        l.add_styled(plot, 0, Style { outline: true, dash: Dash::Dashed, ..Default::default() });
        let (back, _) = import_xtc(&export_xtc(&l));
        assert_eq!(back.layers, l.layers);
        assert_eq!(back.table.boards.len(), 1, "the table is still told apart from the drawings");
        assert_eq!(back.decor.len(), l.decor.len());
        for (a, b) in l.decor.iter().zip(&back.decor) {
            assert_eq!((a.layer, a.style), (b.layer, b.style));
            assert_eq!(a.shape.label(), b.shape.label());
            let (p, q) = (a.shape.bounds(), b.shape.bounds());
            assert!(p.min.distance(q.min) < 0.02 && p.max.distance(q.max) < 0.02, "{a:?} → {b:?}");
            assert_eq!(std::mem::discriminant(&a.shape), std::mem::discriminant(&b.shape));
        }
    }

    #[test]
    fn drawings_are_moved_and_turned_with_their_record() {
        let words = |s: &str| catalog::tokenize(s);
        let d = read_draw(
            &words("DRAW 1 0 0 0 0 10.0 20.0 0 90.0"),
            &[words("Q3 0 0.1 0 0 0 0 5 0"), words("A3 0 0.1 2 0 0 0 0 90")],
        );
        // a quarter turn clockwise: north becomes east
        let (a, b) = d.edges[0];
        assert!(a.distance(Vec2::new(254.0, 508.0)) < 1e-6);
        assert!(b.distance(Vec2::new(381.0, 508.0)) < 1e-6);
        let Shape::Line { pts, .. } = &d.shapes[0] else { panic!() };
        assert!(pts[0].distance(Vec2::new(254.0 + 50.8, 508.0)) < 1e-6);
        assert!(pts.last().unwrap().distance(Vec2::new(254.0, 508.0 - 50.8)) < 1e-6);
    }

    #[test]
    fn bezier_lines_go_through_the_file() {
        let v = Vec2::new;
        let mut l = Layout::default();
        let pts = vec![v(0.0, 0.0), v(100.0, 0.0), v(200.0, 100.0)];
        let id = l.add_decor(Shape::Line { pts, width: 3.0, color: Rgba([200, 30, 40, 255]) }, 0);
        l.decor_mut(id).unwrap().set_join(Join::Bezier);
        l.decor_mut(id).unwrap().style.dash = Dash::Dashed;
        let (back, _) = import_xtc(&export_xtc(&l));
        assert_eq!(back.decor.len(), 1);
        assert_eq!(back.decor[0].style, l.decor[0].style);
        let (a, b) = (l.decor[0].shape.handles(), back.decor[0].shape.handles());
        assert!(a.len() == 7 && b.len() == 7 && a.iter().zip(&b).all(|(p, q)| p.distance(*q) < 0.01));
    }

    #[test]
    fn absurd_numbers_do_not_take_the_program_down() {
        let read = |line: &str| read_draw(&[], &[catalog::tokenize(line)]).shapes;
        // once round and no more, however many turns the file asks for
        let [Shape::Circle { radius, .. }] = read("A3 0 0 2 0 0 0 0 1e18")[..] else { panic!("one circle") };
        assert!((radius - 2.0 * MM_PER_INCH).abs() < 1e-9);
        for bad in ["A3 0 0 nan 0 0 0 0 90", "A3 0 0 2 0 0 0 0 inf", "G3 0 0 inf 0 0", "L3 0 0 nan 0 0 1 1 0"] {
            assert!(read(bad).is_empty(), "{bad}");
        }
    }
}
