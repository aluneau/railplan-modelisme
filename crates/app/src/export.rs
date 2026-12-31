//! SVG export of a layout at real size (1 SVG unit = 1 mm), so printing at
//! 100 % gives a 1:1 template, with every piece labelled and the parts list.

use crate::library::describe;
use geom::{Segment, Vec2};
use model::decor::{EDGE_WIDTH, Shape, Typeface, dimension_text};
use model::{Analysis, Layout};
use std::fmt::Write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn layout_svg(layout: &Layout, analysis: &Analysis) -> String {
    let table = layout.table.bounds();
    let area = if table.is_empty() { layout.bounds() } else { table };
    let area = if area.is_empty() { geom::Bounds { min: Vec2::ZERO, max: Vec2::new(1000.0, 1000.0) } } else { area };
    let cuts = layout.table.cut_list();
    let bom_rows = (analysis.bom.len() + cuts.len() + if cuts.is_empty() { 0 } else { 1 }) as f64;
    let margin = 40.0;
    let footer = 70.0 + bom_rows * 14.0;
    let size = area.size();
    let (w, h) = (size.x + 2.0 * margin, size.y + 2.0 * margin + footer);
    // world (y-up) → SVG (y-down), with a margin around the table
    let p = |v: Vec2| (v.x - area.min.x + margin, area.max.y - v.y + margin);
    let path = |seg: &Segment| -> String {
        let mut d = String::new();
        for (i, q) in seg.points(0.2).into_iter().enumerate() {
            let (x, y) = p(q);
            let _ = write!(d, "{}{x:.2} {y:.2} ", if i == 0 { "M" } else { "L" });
        }
        d
    };
    let poly = |pts: &[Vec2]| -> String {
        pts.iter().map(|q| p(*q)).map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ")
    };

    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.1}mm" height="{h:.1}mm" viewBox="0 0 {w:.1} {h:.1}" font-family="Helvetica, Arial, sans-serif">"#
    );
    let _ = writeln!(s, r##"<rect x="0" y="0" width="{w:.1}" height="{h:.1}" fill="#ffffff"/>"##);
    // boards, their 10 cm grid, and their frames (dashed, under the top)
    let mut grid = String::new();
    for b in &layout.table.boards {
        let _ = writeln!(
            s,
            r##"<polygon points="{}" fill="#eef3e8" stroke="#8fa47c" stroke-width="1.5"/>"##,
            poly(&b.outline())
        );
        for (a, c) in b.grid_lines(100.0) {
            let ((x0, y0), (x1, y1)) = (p(a), p(c));
            let _ = write!(grid, "M{x0:.1} {y0:.1} L{x1:.1} {y1:.1} ");
        }
    }
    let _ = writeln!(s, r##"<path d="{grid}" stroke="#d3ddc8" stroke-width="0.5" fill="none"/>"##);
    let mut frame = String::new();
    for m in layout.table.frame_members() {
        let ((x0, y0), (x1, y1)) = (p(m.a), p(m.b));
        let _ = write!(frame, "M{x0:.1} {y0:.1} L{x1:.1} {y1:.1} ");
    }
    if !frame.is_empty() {
        let _ = writeln!(
            s,
            r##"<path d="{frame}" stroke="#b08850" stroke-width="{:.1}" stroke-opacity="0.35" fill="none"/>"##,
            layout.table.wood.thickness
        );
    }
    let _ = writeln!(
        s,
        r##"<text x="{margin}" y="{:.1}" font-size="9" fill="#555">{}</text>"##,
        margin - 8.0,
        esc(&lang::trf!(
            "Table {} — échelle 1:1 (imprimer à 100 %)",
            "Table {} — full size, 1:1 (print at 100%)",
            "Platte {0} — Originalgröße 1:1 (mit 100 % drucken)",
            layout.table.describe()
        ))
    );

    // buildings and zones under the track, names, texts and dimensions over it
    let mut notes = String::new();
    for d in layout.decor.iter().filter(|d| layout.layer_visible(d.layer)) {
        let mut note = |at: Vec2, size: f64, angle: f64, text: &str| {
            let (x, y) = p(at);
            let turn = -angle.to_degrees();
            let _ = writeln!(
                notes,
                r#"<text transform="translate({x:.1} {y:.1}) rotate({turn:.1})" font-size="{size:.1}">{}</text>"#,
                esc(text)
            );
        };
        let shape = &*d.drawn();
        let dashes = |width: f64| {
            let p: Vec<String> = d.style.dash.pattern(width).iter().map(|x| format!("{x:.1}")).collect();
            if p.is_empty() { String::new() } else { format!(r#" stroke-dasharray="{}""#, p.join(" ")) }
        };
        match shape {
            Shape::Text { at, text, size, angle } => {
                let (x, y) = p(*at);
                let own = d.font.as_ref().map(|n| format!(r#" font-family="{}""#, esc(n)));
                let family = match d.style.font {
                    _ if own.is_some() => own.as_deref().unwrap_or(""),
                    Typeface::Sans => "",
                    Typeface::Serif => r#" font-family="Georgia, 'Times New Roman', serif""#,
                    Typeface::Mono => r#" font-family="Menlo, 'Courier New', monospace""#,
                };
                let weight = if d.style.bold { r#" font-weight="bold""# } else { "" };
                let _ = writeln!(
                    notes,
                    r#"<text transform="translate({x:.1} {y:.1}) rotate({:.1})" font-size="{size:.1}"{family}{weight}>{}</text>"#,
                    -angle.to_degrees(),
                    esc(text)
                );
            }
            Shape::Dimension { a, b } => {
                let along = (*b - *a).normalized();
                let mut angle = along.y.atan2(along.x);
                if angle.abs() > std::f64::consts::FRAC_PI_2 + 1e-9 {
                    angle += std::f64::consts::PI; // never upside down
                }
                note(a.lerp(*b, 0.5) + Vec2::from_angle(angle).perp() * 9.0, 10.0, angle, &dimension_text(*a, *b));
                let tick = along.perp() * 5.0;
                let mut d = String::new();
                for (u, v) in [(*a, *b), (*a - tick, *a + tick), (*b - tick, *b + tick)] {
                    let ((x0, y0), (x1, y1)) = (p(u), p(v));
                    let _ = write!(d, "M{x0:.1} {y0:.1} L{x1:.1} {y1:.1} ");
                }
                let _ = writeln!(notes, r##"<path d="{d}" fill="none" stroke="#1f4e99" stroke-width="1"/>"##);
            }
            Shape::Line { pts, width, color } => {
                let [r, g, b, a] = color.0;
                let _ = writeln!(
                    s,
                    r##"<polyline points="{}" fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-opacity="{:.2}" stroke-width="{width:.1}" stroke-linejoin="round"{}/>"##,
                    poly(pts),
                    f64::from(a) / 255.0,
                    dashes(*width)
                );
            }
            Shape::Rect { preset, label, .. }
            | Shape::Polygon { preset, label, .. }
            | Shape::Circle { preset, label, .. } => {
                let [r, g, b, a] = preset.fill().0;
                let ink = d.edge_color();
                let look = if d.style.outline {
                    let [r, g, b] = ink;
                    format!(
                        r##"fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-width="{EDGE_WIDTH:.1}"{}"##,
                        dashes(EDGE_WIDTH)
                    )
                } else {
                    format!(
                        r##"fill="#{r:02x}{g:02x}{b:02x}" fill-opacity="{:.2}" stroke="#555555" stroke-width="0.8"{}"##,
                        f64::from(a) / 255.0,
                        dashes(0.8)
                    )
                };
                let _ = if let Shape::Circle { center, radius, .. } = shape {
                    let (cx, cy) = p(*center);
                    writeln!(s, r#"<circle cx="{cx:.1}" cy="{cy:.1}" r="{radius:.1}" {look}/>"#)
                } else {
                    writeln!(s, r#"<polygon points="{}" {look}/>"#, poly(&shape.outline()))
                };
                for (l, w, [r, g, b]) in d.strokes() {
                    let _ = writeln!(
                        s,
                        r##"<polyline points="{}" fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-width="{w:.1}"/>"##,
                        poly(&l)
                    );
                }
                if !label.is_empty() {
                    note(d.shape.bounds().center(), 12.0, 0.0, label);
                }
            }
        }
    }

    // track
    let mut beds = String::new();
    let mut rails = String::new();
    let mut labels = String::new();
    let mut pits = String::new();
    for part in layout.visible_parts() {
        let def = layout.def_of(part);
        let (gauge, look) = (catalog::gauge_mm(&def.scale), part.look);
        for seg in layout.world_outline(part) {
            let _ = write!(pits, "{}", path(&seg));
        }
        for seg in layout.world_track(part) {
            if look.bed_width(gauge) > 0.0 {
                let _ = writeln!(beds, r#"<path d="{}" stroke-width="{:.1}"/>"#, path(&seg), look.bed_width(gauge));
            }
            for side in [gauge / 2.0, -gauge / 2.0] {
                let wide = if look.weight > 0 {
                    format!(r#" stroke-width="{:.1}""#, 0.8 * look.thickness())
                } else {
                    String::new()
                };
                let _ = writeln!(rails, r#"<path d="{}"{wide}/>"#, path(&seg.offset(side)));
            }
        }
        if let Some(at) = layout.label_pos(part) {
            let (lx, ly) = p(at);
            let _ = writeln!(labels, r#"<text x="{lx:.1}" y="{ly:.1}">{}</text>"#, esc(&def.article));
        }
    }
    if !pits.is_empty() {
        // turntable and traverser pits
        let _ = writeln!(s, r##"<path d="{pits}" fill="#d8d4cc" stroke="#4a5058" stroke-width="1.2"/>"##);
    }
    let _ = writeln!(s, r##"<g fill="none" stroke="#c8c2b8" stroke-linecap="butt">{beds}</g>"##);
    let _ = writeln!(s, r##"<g fill="none" stroke="#4a5058" stroke-width="0.8">{rails}</g>"##);
    let _ = writeln!(
        s,
        r##"<g font-size="7" text-anchor="middle" dominant-baseline="central" fill="#1f2328" stroke="#ffffff" stroke-width="2" paint-order="stroke">{labels}</g>"##
    );
    if !notes.is_empty() {
        let _ = writeln!(s, r##"<g text-anchor="middle" dominant-baseline="central" fill="#1f2328">{notes}</g>"##);
    }
    let shown = |id| layout.part(id).is_some_and(|p| layout.layer_visible(p.layer));
    for g in analysis.gaps.iter().filter(|g| shown(g.a.part) && shown(g.b.part)) {
        let (cx, cy) = p(g.at);
        let _ = writeln!(
            s,
            r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="8" fill="none" stroke="#dc2626" stroke-width="1.5"/>"##
        );
    }

    // title and parts list
    let mut y = size.y + 2.0 * margin + 10.0;
    let _ = writeln!(
        s,
        r##"<text x="{margin}" y="{y:.1}" font-size="12" font-weight="bold" fill="#1f2328">{}</text>"##,
        esc(&lang::trf!(
            "{} — {} pièces, {:.2} m de voie",
            "{} — {} pieces, {:.2} m of track",
            "{0} — {1} [[Teil|Teile]], {2:.2} m Gleis",
            layout.name,
            analysis.item_count(),
            analysis.track_length / 1000.0
        ))
    );
    y += 18.0;
    for b in &analysis.bom {
        let text = if b.is_flex() {
            lang::trf!(
                "{:.2} m  {} ({} tronçons)",
                "{:.2} m  {} ({} stretches)",
                "{0:.2} m  {1} ({2} [[Stück|Stücke]])",
                b.length / 1000.0,
                b.description,
                b.count
            )
        } else {
            format!("{}×  {}  {} ({})", b.count, b.article, describe(&b.description), model::system_name(&b.system))
        };
        let _ = writeln!(s, r##"<text x="{margin}" y="{y:.1}" font-size="9" fill="#1f2328">{}</text>"##, esc(&text));
        y += 14.0;
    }
    if !cuts.is_empty() {
        let _ = writeln!(
            s,
            r##"<text x="{margin}" y="{y:.1}" font-size="9" font-weight="bold" fill="#1f2328">{}</text>"##,
            lang::tr!("Bois à couper", "Wood to cut", "Holzzuschnitt")
        );
        y += 14.0;
        for c in &cuts {
            let _ = writeln!(
                s,
                r##"<text x="{margin}" y="{y:.1}" font-size="9" fill="#1f2328">{}</text>"##,
                esc(&crate::library::cut_text(c))
            );
            y += 14.0;
        }
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::Catalog;
    use model::templates::{Template, build};
    use std::sync::Arc;

    #[test]
    fn svg_has_real_size_and_every_part_labelled() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&path).unwrap();
        let mut l = Layout::default();
        build(&mut l, Template::OvalWithSiding, |k| {
            cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new)
        })
        .unwrap();
        let svg = layout_svg(&l, &l.analyze());
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains(r#"width="1880.0mm""#), "table + margins, in mm");
        assert_eq!(svg.matches("<text x=").count() - 2 - l.analyze().bom.len(), l.parts.len());
        assert!(svg.contains("62611"));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(!svg.contains("<polyline"));
    }

    #[test]
    fn annotations_are_in_every_export() {
        use model::decor::{Layer, Preset, Rgba};
        let v = Vec2::new;
        let mut l = Layout::default();
        l.layers.push(Layer { name: "Caché".into(), visible: false, locked: false });
        l.add_decor(Shape::Text { at: v(300.0, 200.0), text: "Vers <Lyon>".into(), size: 20.0, angle: 0.5 }, 0);
        l.add_decor(Shape::Text { at: v(300.0, 200.0), text: "invisible".into(), size: 20.0, angle: 0.0 }, 1);
        l.add_decor(Shape::Dimension { a: v(10.0, 20.0), b: v(510.0, 20.0) }, 0);
        let pts = vec![v(0.0, 0.0), v(100.0, 0.0), v(130.0, 80.0)];
        l.add_decor(Shape::Line { pts: pts.clone(), width: 3.0, color: Rgba([200, 30, 40, 255]) }, 0);
        l.add_decor(Shape::Polygon { pts, preset: Preset::Water, label: "Lac".into() }, 0);
        l.add_decor(
            Shape::Circle { center: v(700.0, 300.0), radius: 45.0, preset: Preset::Rock, label: String::new() },
            0,
        );
        let svg = layout_svg(&l, &l.analyze());
        for x in ["Vers &lt;Lyon&gt;", "rotate(-28.6)", "50,0 cm", "#c81e28", ">Lac<", r#"r="45.0""#] {
            assert!(svg.contains(x), "SVG: {x}");
        }
        let dxf = model::dxf::export_dxf(&l);
        for x in ["Vers <Lyon>", "50,0 cm", "Lac", "CIRCLE", "28.647890"] {
            assert!(dxf.contains(x), "DXF: {x}");
        }
        assert!(!svg.contains("invisible") && !dxf.contains("invisible"), "hidden layers stay out");
    }
}
