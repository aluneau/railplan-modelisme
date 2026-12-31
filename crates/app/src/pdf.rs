//! Print the layout at real size on sheets of paper (PDF), to lay out on the baseboard.
//!
//! Page 1 is an overview: the whole plan scaled down, the sheet grid (A1, B1, …)
//! and the parts list. Every other page is one sheet at 1:1 with a 10 mm overlap
//! with its neighbours, alignment marks and a 10 cm bar to check the print scale.
//!
//! The PDF is written by hand (lines and Helvetica text are all we need), so the
//! output is small, deterministic and has no dependency.

use crate::library::describe;
use geom::{Bounds, Segment, Vec2};
use model::{Analysis, Layout};
use std::fmt::Write;

/// A paper size, portrait (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper {
    pub name: &'static str,
    pub size: (f64, f64),
}

impl Paper {
    pub fn label(&self) -> String {
        format!("{} — {} × {} mm", self.name, self.size.0.round(), self.size.1.round())
    }
}

pub const PAPERS: [Paper; 8] = [
    Paper { name: "A4", size: (210.0, 297.0) },
    Paper { name: "A3", size: (297.0, 420.0) },
    Paper { name: "A2", size: (420.0, 594.0) },
    Paper { name: "A1", size: (594.0, 841.0) },
    Paper { name: "A0", size: (841.0, 1189.0) },
    Paper { name: "Letter", size: (215.9, 279.4) },
    Paper { name: "Legal", size: (215.9, 355.6) },
    Paper { name: "Tabloid", size: (279.4, 431.8) },
];

/// The paper of that name; A4 when there is none.
pub fn paper(name: &str) -> Paper {
    PAPERS.into_iter().find(|p| p.name == name).unwrap_or(PAPERS[0])
}
const MARGIN: f64 = 10.0;
const OVERLAP: f64 = 10.0;
const PT_PER_MM: f64 = 72.0 / catalog::MM_PER_INCH;

/// One page's drawing commands, in millimetres from the bottom-left corner.
struct Page {
    size: (f64, f64),
    ops: String,
}

impl Page {
    fn new(size: (f64, f64)) -> Page {
        // draw in mm: scale user space once
        Page { size, ops: format!("{PT_PER_MM:.6} 0 0 {PT_PER_MM:.6} 0 0 cm 1 J 1 j\n") }
    }
    fn stroke_gray(&mut self, g: f64, width: f64) {
        let _ = writeln!(self.ops, "{g:.3} G {width:.3} w");
    }
    fn stroke_rgb(&mut self, (r, g, b): (f64, f64, f64), width: f64) {
        let _ = writeln!(self.ops, "{r:.3} {g:.3} {b:.3} RG {width:.3} w");
    }
    fn fill_gray(&mut self, g: f64) {
        let _ = writeln!(self.ops, "{g:.3} g");
    }
    fn polyline(&mut self, pts: &[Vec2]) {
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(self.ops, "{:.2} {:.2} {} ", p.x, p.y, if i == 0 { "m" } else { "l" });
        }
        self.ops.push_str("S\n");
    }
    /// Closed shape, filled with the current fill colour and outlined.
    fn polygon(&mut self, pts: &[Vec2]) {
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(self.ops, "{:.2} {:.2} {} ", p.x, p.y, if i == 0 { "m" } else { "l" });
        }
        self.ops.push_str("h B\n");
    }
    fn line(&mut self, a: Vec2, b: Vec2) {
        self.polyline(&[a, b]);
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: bool) {
        let _ = writeln!(self.ops, "{x:.2} {y:.2} {w:.2} {h:.2} re {}", if fill { "f" } else { "S" });
    }
    fn dashed(&mut self, on: bool) {
        self.ops.push_str(if on { "[2 1.5] 0 d\n" } else { "[] 0 d\n" });
    }
    fn clip(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let _ = writeln!(self.ops, "q {x:.2} {y:.2} {w:.2} {h:.2} re W n");
    }
    fn unclip(&mut self) {
        self.ops.push_str("Q\n");
    }
    /// Text with its baseline at (x, y); `size` in mm. `anchor`: 0 left, 0.5 centre, 1 right.
    fn text(&mut self, x: f64, y: f64, size: f64, anchor: f64, bold: bool, s: &str) {
        let x = x - anchor * text_width(s, size);
        let font = if bold { "F2" } else { "F1" };
        let _ = writeln!(self.ops, "BT /{font} {size:.2} Tf {x:.2} {y:.2} Td ({}) Tj ET", pdf_string(s));
    }
    /// Text centred on a point, turned by `angle` radians.
    fn text_turned(&mut self, at: Vec2, size: f64, angle: f64, font: &str, s: &str) {
        let width = if font.starts_with("F5") || font.starts_with("F6") {
            0.6 * size * s.chars().count() as f64
        } else {
            text_width(s, size)
        };
        let p = at + Vec2::new(-width / 2.0, -size * 0.35).rotate(angle);
        let (sin, cos) = angle.sin_cos();
        let _ = writeln!(
            self.ops,
            "BT /{font} {size:.2} Tf {cos:.4} {sin:.4} {:.4} {cos:.4} {:.2} {:.2} Tm ({}) Tj ET",
            -sin,
            p.x,
            p.y,
            pdf_string(s)
        );
    }
}

/// A text in a font of the computer, as filled outlines: the file needs no font.
fn outlined(page: &mut Page, at: Vec2, size: f64, angle: f64, d: &model::decor::Decor, text: &str) -> bool {
    let name = d.font.as_deref();
    let Some(o) = name.and_then(|n| crate::fonts::outlines(n, d.style.bold, text, size)) else { return false };
    for (op, pts) in &o.ops {
        for p in pts {
            let p = at + (*p + Vec2::new(-o.width / 2.0, -size * 0.35)).rotate(angle);
            let _ = write!(page.ops, "{:.3} {:.3} ", p.x, p.y);
        }
        let _ = write!(page.ops, "{op} ");
    }
    page.ops.push_str("f\n");
    true
}

/// The font of a label: Helvetica, Times or Courier, all built into every PDF reader.
fn font(s: &model::decor::Style) -> &'static str {
    use model::decor::Typeface;
    match (s.font, s.bold) {
        (Typeface::Sans, false) => "F1",
        (Typeface::Sans, true) => "F2",
        (Typeface::Serif, false) => "F3",
        (Typeface::Serif, true) => "F4",
        (Typeface::Mono, false) => "F5",
        (Typeface::Mono, true) => "F6",
    }
}

/// Approximate Helvetica advance width (average glyph ≈ 0.52 em).
fn text_width(s: &str, size: f64) -> f64 {
    s.chars().count() as f64 * size * 0.52
}

/// Encode as WinAnsi (accents) and escape for a PDF literal string.
fn pdf_string(s: &str) -> String {
    let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(s);
    let mut out = String::new();
    for &b in bytes.iter() {
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            0x20..=0x7e => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out
}

/// Assemble pages into a PDF file.
fn write_pdf(pages: &[Page], title: &str) -> Vec<u8> {
    let mut objs: Vec<String> = Vec::new();
    // 1 catalog, 2 pages, 3 font, 4 bold font, 5 info, then (page, content) pairs
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 10 + 2 * i)).collect();
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
    let fonts = ["Helvetica", "Helvetica-Bold", "Times-Roman", "Times-Bold", "Courier", "Courier-Bold"];
    for f in fonts {
        objs.push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>"));
    }
    objs.push(format!("<< /Title ({}) /Producer (railplan) >>", pdf_string(title)));
    for (i, p) in pages.iter().enumerate() {
        let (w, h) = (p.size.0 * PT_PER_MM, p.size.1 * PT_PER_MM);
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R /F5 7 0 R /F6 8 0 R >> >> /Contents {} 0 R >>",
            11 + 2 * i
        ));
        objs.push(format!("<< /Length {} >>\nstream\n{}endstream", p.ops.len(), p.ops));
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for off in offsets {
        let _ = writeln!(tail, "{off:010} 00000 n ");
    }
    let _ = write!(tail, "trailer\n<< /Size {} /Root 1 0 R /Info 9 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
    out.extend_from_slice(tail.as_bytes());
    out
}

/// How the plan is cut into sheets.
struct Grid {
    /// Page size (mm), portrait or landscape.
    page: (f64, f64),
    /// Distance between two sheet origins (printable area minus overlap).
    step: (f64, f64),
    /// Top-left world corner of sheet A1.
    top_left: Vec2,
    cols: usize,
    rows: usize,
    /// Sheets that carry track, row-major: the others are not printed.
    used: Vec<(usize, usize)>,
}

impl Grid {
    fn for_page(page: (f64, f64), area: Bounds, samples: &[Vec2]) -> Grid {
        let step = (page.0 - 2.0 * MARGIN - OVERLAP, page.1 - 2.0 * MARGIN - OVERLAP);
        let size = area.size();
        let cols = (((size.x - OVERLAP) / step.0).ceil() as usize).max(1);
        let rows = (((size.y - OVERLAP) / step.1).ceil() as usize).max(1);
        // centre the grid on the plan
        let extra = Vec2::new(cols as f64 * step.0 + OVERLAP - size.x, rows as f64 * step.1 + OVERLAP - size.y);
        let top_left = Vec2::new(area.min.x - extra.x / 2.0, area.max.y + extra.y / 2.0);
        let mut grid = Grid { page, step, top_left, cols, rows, used: Vec::new() };
        let mut mark = vec![false; cols * rows];
        for p in samples {
            for (c, r) in grid.sheets_at(*p) {
                mark[r * cols + c] = true;
            }
        }
        grid.used =
            (0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).filter(|&(c, r)| mark[r * cols + c]).collect();
        grid
    }

    /// Fewest sheets, portrait or landscape.
    fn best(paper: Paper, area: Bounds, samples: &[Vec2]) -> Grid {
        let (w, h) = paper.size;
        let portrait = Grid::for_page((w, h), area, samples);
        let landscape = Grid::for_page((h, w), area, samples);
        if landscape.used.len() < portrait.used.len() { landscape } else { portrait }
    }

    /// World rectangle printed on sheet (c, r): (min x, max y) and size.
    fn sheet_origin(&self, c: usize, r: usize) -> Vec2 {
        Vec2::new(self.top_left.x + c as f64 * self.step.0, self.top_left.y - r as f64 * self.step.1)
    }

    /// Every sheet whose printable area contains `p` (up to 4, in the overlaps).
    fn sheets_at(&self, p: Vec2) -> Vec<(usize, usize)> {
        let (pw, ph) = (self.step.0 + OVERLAP, self.step.1 + OVERLAP);
        let mut out = Vec::new();
        for r in 0..self.rows {
            for c in 0..self.cols {
                let o = self.sheet_origin(c, r);
                if p.x >= o.x && p.x <= o.x + pw && p.y <= o.y && p.y >= o.y - ph {
                    out.push((c, r));
                }
            }
        }
        out
    }
}

/// Points along the track (every few mm) and its outer edges, to find the sheets it crosses.
fn track_samples(layout: &Layout) -> Vec<Vec2> {
    let mut out = Vec::new();
    for part in layout.visible_parts() {
        let half = catalog::gauge_mm(&layout.def_of(part).scale) * 1.25;
        for s in layout.world_track(part).into_iter().chain(layout.world_outline(part)) {
            let n = (s.length() / 5.0).ceil().max(1.0) as usize;
            for k in 0..=n {
                let (p, t) = s.point_and_tangent_at(s.length() * k as f64 / n as f64);
                let side = Vec2::new(-t.y, t.x) * half;
                out.extend([p, p + side, p - side]);
            }
        }
    }
    out
}

fn sheet_name(col: usize, row: usize) -> String {
    let mut c = String::new();
    let mut n = col;
    loop {
        c.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    format!("{c}{}", row + 1)
}

/// Draw table + track through a world→page mapping.
fn draw_plan(
    page: &mut Page,
    layout: &Layout,
    analysis: &Analysis,
    to_page: &dyn Fn(Vec2) -> Vec2,
    scale: f64,
    labels: bool,
) {
    // boards and their 10 cm grid
    for board in &layout.table.boards {
        page.fill_gray(0.95);
        page.stroke_gray(0.55, 0.3);
        page.polygon(&board.outline().into_iter().map(to_page).collect::<Vec<_>>());
        page.stroke_gray(0.82, 0.15);
        for (a, b) in board.grid_lines(100.0) {
            page.line(to_page(a), to_page(b));
        }
    }
    // frames, dashed
    let members = layout.table.frame_members();
    if !members.is_empty() {
        page.stroke_gray(0.6, 0.25);
        page.dashed(true);
        for m in &members {
            page.line(to_page(m.a), to_page(m.b));
        }
        page.dashed(false);
    }

    // decor areas under the track, as light tints that also print well in black and white
    use model::decor::Shape;
    for d in layout.decor.iter().filter(|d| layout.layer_visible(d.layer)) {
        let shape = d.drawn();
        let (pts, width) = match &*shape {
            Shape::Line { pts, width, .. } => (pts.clone(), *width),
            s if s.is_area() => (d.edge(), model::decor::EDGE_WIDTH),
            _ => continue,
        };
        if shape.is_area() && !d.style.outline {
            page.fill_gray(0.9);
            page.stroke_gray(if d.style.dash == model::decor::Dash::Solid { 0.45 } else { 0.9 }, 0.25);
            page.polygon(&pts[..pts.len().saturating_sub(1)].iter().map(|p| to_page(*p)).collect::<Vec<_>>());
            for (l, w, _) in d.strokes() {
                page.stroke_gray(0.3, (w * scale).max(0.12));
                page.polyline(&l.into_iter().map(&to_page).collect::<Vec<_>>());
            }
            if d.style.dash == model::decor::Dash::Solid {
                continue;
            }
        }
        page.stroke_gray(0.45, (width * scale).max(0.2));
        for l in d.style.dash.cut(&pts, width) {
            page.polyline(&l.iter().map(|p| to_page(*p)).collect::<Vec<_>>());
        }
    }
    let tol = 0.2 / scale.max(1e-3);
    let pts = |s: &Segment| -> Vec<Vec2> { s.points(tol).into_iter().map(to_page).collect() };
    // turntable and traverser pits
    for part in layout.visible_parts() {
        let outline = layout.world_outline(part);
        if outline.is_empty() {
            continue;
        }
        let ring: Vec<Vec2> = outline.iter().flat_map(&pts).collect();
        page.fill_gray(0.8);
        page.stroke_gray(0.15, (0.35 * scale).max(0.12));
        page.polygon(&ring);
    }
    for part in layout.visible_parts() {
        let bed = part.look.bed_width(catalog::gauge_mm(&layout.def_of(part).scale));
        if bed <= 0.0 {
            continue;
        }
        page.stroke_gray(0.88, bed * scale);
        page.ops.push_str("0 J\n");
        for s in layout.world_track(part) {
            page.polyline(&pts(&s));
        }
        page.ops.push_str("1 J\n");
    }
    for part in layout.visible_parts() {
        page.stroke_gray(0.15, (0.35 * scale).max(0.12) * part.look.thickness());
        let gauge = catalog::gauge_mm(&layout.def_of(part).scale);
        for s in layout.world_track(part) {
            if scale >= 0.5 {
                page.polyline(&pts(&s.offset(gauge / 2.0)));
                page.polyline(&pts(&s.offset(-gauge / 2.0)));
            } else {
                page.polyline(&pts(&s));
            }
        }
    }
    if labels {
        // joints: a tick across the bed where one part meets the next
        page.stroke_gray(0.0, 0.3);
        for (a, _, _) in &analysis.joints {
            let (Some(part), Some(end)) = (layout.part(a.part), layout.world_end(a.part, a.end)) else { continue };
            if !layout.layer_visible(part.layer) {
                continue;
            }
            let half = catalog::gauge_mm(&layout.def_of(part).scale) * 1.2;
            let n = Vec2::from_angle(end.heading + std::f64::consts::FRAC_PI_2) * half;
            page.line(to_page(end.pos - n), to_page(end.pos + n));
        }
        page.fill_gray(0.0);
        for part in layout.visible_parts() {
            let def = layout.def_of(part);
            if def.article.is_empty() {
                continue;
            }
            if let Some(at) = layout.label_pos(part) {
                let p = to_page(at);
                page.text(p.x, p.y - 1.0, 2.8, 0.5, true, &def.article);
            }
        }
        // labels and dimensions of the decor
        page.fill_gray(0.0);
        page.stroke_gray(0.0, 0.25);
        for d in layout.decor.iter().filter(|d| layout.layer_visible(d.layer)) {
            match &d.shape {
                Shape::Text { at, text, size, angle } => {
                    // the sheet may be laid sideways
                    let ahead = to_page(*at + Vec2::from_angle(*angle)) - to_page(*at);
                    let (at, size, angle) = (to_page(*at), size * scale, ahead.y.atan2(ahead.x));
                    if !outlined(page, at, size, angle, d, text) {
                        page.text_turned(at, size, angle, font(&d.style), text);
                    }
                }
                Shape::Dimension { a, b } => {
                    let (pa, pb) = (to_page(*a), to_page(*b));
                    page.line(pa, pb);
                    let m = pa.lerp(pb, 0.5);
                    let label = model::decor::dimension_text(*a, *b);
                    page.text(m.x, m.y + 1.2, 3.0, 0.5, false, &label);
                }
                Shape::Rect { label, .. } | Shape::Polygon { label, .. } | Shape::Circle { label, .. }
                    if !label.is_empty() =>
                {
                    let c = to_page(d.shape.bounds().center());
                    page.text(c.x, c.y - 1.0, 3.0, 0.5, false, label);
                }
                _ => {}
            }
        }
        // rail heights at the joints, to cut the risers
        if !layout.heights.is_empty() {
            let net = model::network::Network::build(layout, analysis);
            let e = model::elevation::Elevations::compute(layout, &net);
            for k in 0..e.pos.len() {
                if e.height[k].abs() < 0.5 && !e.fixed[k] {
                    continue;
                }
                let gauge = 16.5;
                let p = to_page(e.pos[k] + Vec2::new(gauge * 1.6, gauge * 1.6));
                let text = format!("h {}", model::units::len(e.height[k]));
                page.text(p.x, p.y, 2.6, 0.0, e.fixed[k], &text);
            }
        }
    }
}

fn plan(layout: &Layout, analysis: &Analysis, paper: Paper) -> (Bounds, Grid) {
    let area = analysis.bounds.expand(10.0);
    (area, Grid::best(paper, area, &track_samples(layout)))
}

/// Number of sheets at 1:1 (the overview page not included).
pub fn sheet_count(layout: &Layout, analysis: &Analysis, paper: Paper) -> usize {
    plan(layout, analysis, paper).1.used.len()
}

pub fn layout_pdf(layout: &Layout, analysis: &Analysis, paper: Paper) -> Vec<u8> {
    let (track_area, grid) = plan(layout, analysis, paper);
    let area = layout.table.bounds().union(track_area).expand(15.0);
    let total = grid.used.len();
    let mut pages = Vec::new();

    // ---- overview (landscape)
    let land = (paper.size.1, paper.size.0);
    let mut ov = Page::new(land);
    ov.fill_gray(0.0);
    ov.text(MARGIN, land.1 - MARGIN - 4.0, 6.0, 0.0, true, &layout.name);
    ov.text(
        MARGIN,
        land.1 - MARGIN - 10.0,
        3.2,
        0.0,
        false,
        &lang::trf!(
            "Table {} · {} pièces · {:.2} m de voie · {total} feuilles {} {} à l'échelle 1:1",
            "Table {} · {} pieces · {:.2} m of track · {total} {} {} sheets at 1:1",
            "Platte {0} · {1} [[Teil|Teile]] · {2:.2} m Gleis · {total} Blätter {3} {4} im Maßstab 1:1",
            layout.table.describe(),
            analysis.item_count(),
            analysis.track_length / 1000.0,
            paper.name,
            if grid.page.0 > grid.page.1 { lang::tr!("paysage", "landscape", "quer") } else { "portrait" }
        ),
    );
    let plan_box = (MARGIN, MARGIN, land.0 * 0.62, land.1 - 2.0 * MARGIN - 16.0);
    let size = area.size();
    let s = (plan_box.2 / size.x).min(plan_box.3 / size.y);
    let off = Vec2::new(plan_box.0 + (plan_box.2 - size.x * s) / 2.0, plan_box.1 + (plan_box.3 - size.y * s) / 2.0);
    let to_ov = move |p: Vec2| off + (p - area.min) * s;
    draw_plan(&mut ov, layout, analysis, &to_ov, s, false);
    // sheet grid: printed sheets in blue with their name, skipped ones faint
    let (sw, sh) = (grid.step.0 + OVERLAP, grid.step.1 + OVERLAP);
    ov.dashed(true);
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            let used = grid.used.contains(&(c, r));
            let o = grid.sheet_origin(c, r);
            let a = to_ov(Vec2::new(o.x, o.y - sh));
            if used {
                ov.stroke_rgb((0.15, 0.39, 0.92), 0.25);
            } else {
                ov.stroke_gray(0.85, 0.15);
            }
            ov.rect(a.x, a.y, sw * s, sh * s, false);
            if used {
                ov.fill_gray(0.0);
                ov.text(a.x + sw * s / 2.0, a.y + sh * s / 2.0 - 1.0, 3.0, 0.5, true, &sheet_name(c, r));
            }
        }
    }
    ov.dashed(false);
    // parts list
    let lx = plan_box.0 + plan_box.2 + 8.0;
    let mut ly = land.1 - MARGIN - 22.0;
    ov.fill_gray(0.0);
    ov.text(lx, ly, 4.0, 0.0, true, lang::tr!("Liste des pièces", "Parts list", "Stückliste"));
    ly -= 7.0;
    for b in &analysis.bom {
        let (q, what) = if b.is_flex() {
            (
                format!("{:.2} m", b.length / 1000.0),
                lang::trf!(
                    "{} ({} tronçons)",
                    "{} ({} stretches)",
                    "{0} ({1} [[Stück|Stücke]])",
                    b.description,
                    b.count
                ),
            )
        } else {
            (format!("{}×", b.count), format!("{}  {}", b.article, describe(&b.description)))
        };
        ov.text(lx, ly, 3.0, 0.0, true, &q);
        ov.text(lx + 14.0, ly, 3.0, 0.0, false, &what);
        ly -= 4.6;
        if ly < MARGIN {
            break;
        }
    }
    let cuts = layout.table.cut_list();
    if !cuts.is_empty() && ly > MARGIN + 10.0 {
        ly -= 3.0;
        ov.text(lx, ly, 4.0, 0.0, true, lang::tr!("Bois à couper", "Wood to cut", "Holzzuschnitt"));
        ly -= 7.0;
        for c in &cuts {
            ov.text(lx, ly, 3.0, 0.0, false, &crate::library::cut_text(c));
            ly -= 4.6;
            if ly < MARGIN {
                break;
            }
        }
    }
    ly -= 4.0;
    for line in [
        lang::tr!(
            "Imprimer à 100 % (taille réelle, sans ajustement).",
            "Print at 100% (real size, not fitted).",
            "Mit 100 % drucken (Originalgröße, nicht anpassen)."
        ),
        lang::tr!(
            "Vérifier la barre de 10 cm sur chaque feuille.",
            "Check the 10 cm bar on every sheet.",
            "Den 10-cm-Balken auf jedem Blatt nachmessen."
        ),
        lang::tr!(
            "Les feuilles se chevauchent de 1 cm : superposer",
            "Sheets overlap by 1 cm: lay the alignment",
            "Die Blätter überlappen um 1 cm: Passkreuze"
        ),
        lang::tr!(
            "les croix d'alignement, puis scotcher.",
            "crosses over each other, then tape.",
            "übereinanderlegen, dann zusammenkleben."
        ),
        lang::tr!(
            "Un trait en travers de la voie marque chaque raccord.",
            "A line across the track marks each joint.",
            "Ein Strich quer zum Gleis zeigt jede Verbindung."
        ),
    ] {
        if ly < MARGIN {
            break;
        }
        ov.text(lx, ly, 2.8, 0.0, false, line);
        ly -= 4.2;
    }
    pages.push(ov);

    // ---- sheets at 1:1
    let (pw, ph) = (sw, sh);
    let (page_w, page_h) = grid.page;
    let step = grid.step;
    let (cols, rows) = (grid.cols, grid.rows);
    for (n, &(c, r)) in grid.used.iter().enumerate() {
        {
            let o = grid.sheet_origin(c, r);
            let (x0, y_top) = (o.x, o.y);
            let mut p = Page::new(grid.page);
            let to_page = move |w: Vec2| Vec2::new(MARGIN + (w.x - x0), page_h - MARGIN - (y_top - w.y));
            p.clip(MARGIN, MARGIN, pw, ph);
            draw_plan(&mut p, layout, analysis, &to_page, 1.0, true);
            // where the neighbouring sheets start (overlap strips)
            p.stroke_rgb((0.15, 0.39, 0.92), 0.2);
            p.dashed(true);
            if c + 1 < cols {
                p.line(Vec2::new(MARGIN + step.0, MARGIN), Vec2::new(MARGIN + step.0, MARGIN + ph));
            }
            if r + 1 < rows {
                p.line(Vec2::new(MARGIN, page_h - MARGIN - step.1), Vec2::new(MARGIN + pw, page_h - MARGIN - step.1));
            }
            p.dashed(false);
            p.unclip();
            // alignment crosses at the printable corners
            p.stroke_gray(0.0, 0.2);
            for (x, y) in [(MARGIN, MARGIN), (MARGIN + pw, MARGIN), (MARGIN, MARGIN + ph), (MARGIN + pw, MARGIN + ph)] {
                p.line(Vec2::new(x - 4.0, y), Vec2::new(x + 4.0, y));
                p.line(Vec2::new(x, y - 4.0), Vec2::new(x, y + 4.0));
            }
            // header: sheet name and neighbours
            p.fill_gray(0.0);
            let name = sheet_name(c, r);
            p.text(MARGIN, page_h - 6.0, 4.0, 0.0, true, &lang::trf!("Feuille {name}", "Sheet {name}", "Blatt {name}"));
            p.text(
                page_w - MARGIN,
                page_h - 6.0,
                2.6,
                1.0,
                false,
                &format!("{} · page {} / {}", layout.name, n + 2, total + 1),
            );
            let near = |dc: isize, dr: isize, word: &str| {
                let (nc, nr) = (c as isize + dc, r as isize + dr);
                let ok = nc >= 0 && nr >= 0 && (nc as usize) < cols && (nr as usize) < rows;
                (ok && grid.used.contains(&(nc as usize, nr as usize)))
                    .then(|| format!("{word} : {}", sheet_name(nc as usize, nr as usize)))
            };
            let around: Vec<String> = [
                near(-1, 0, lang::tr!("gauche", "left", "links")),
                near(1, 0, lang::tr!("droite", "right", "rechts")),
                near(0, -1, lang::tr!("haut", "top", "oben")),
                near(0, 1, lang::tr!("bas", "bottom", "unten")),
            ]
            .into_iter()
            .flatten()
            .collect();
            p.text(MARGIN, 4.5, 2.6, 0.0, false, &around.join("    "));
            // 10 cm scale bar
            let bx = page_w - MARGIN - 100.0;
            p.stroke_gray(0.0, 0.4);
            p.line(Vec2::new(bx, 5.0), Vec2::new(bx + 100.0, 5.0));
            for k in 0..=10 {
                let h = if k % 5 == 0 { 2.0 } else { 1.0 };
                p.line(Vec2::new(bx + k as f64 * 10.0, 5.0), Vec2::new(bx + k as f64 * 10.0, 5.0 + h));
            }
            p.text(
                bx + 50.0,
                1.8,
                2.4,
                0.5,
                false,
                lang::tr!("10 cm — vérifier l'échelle", "10 cm — check the scale", "10 cm — Maßstab prüfen"),
            );
            pages.push(p);
        }
    }
    write_pdf(&pages, &layout.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::Catalog;
    use model::templates::{Template, build};
    use std::sync::Arc;

    fn layout() -> Layout {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&path).unwrap();
        let mut l = Layout::default();
        build(&mut l, Template::OvalWithPassingLoop, |k| {
            cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new)
        })
        .unwrap();
        l
    }

    #[test]
    fn sheet_names() {
        assert_eq!(sheet_name(0, 0), "A1");
        assert_eq!(sheet_name(2, 4), "C5");
        assert_eq!(sheet_name(26, 0), "AA1");
    }

    #[test]
    fn only_sheets_with_track_are_printed() {
        let l = layout();
        let a = l.analyze();
        let (_, grid) = plan(&l, &a, PAPERS[0]);
        assert!(grid.used.len() < grid.cols * grid.rows, "the inside of the oval is skipped");
        assert!(grid.used.len() <= 30, "{} sheets", grid.used.len());
        // every bit of track lands on a printed sheet
        for p in track_samples(&l) {
            assert!(grid.sheets_at(p).iter().any(|s| grid.used.contains(s)));
        }
    }

    #[test]
    fn sheets_overlap_their_neighbours() {
        let area = Bounds { min: Vec2::ZERO, max: Vec2::new(1000.0, 1000.0) };
        let g = Grid::for_page(PAPERS[0].size, area, &[Vec2::new(500.0, 500.0)]);
        assert_eq!(g.step, (180.0, 267.0));
        let p = g.sheet_origin(1, 0) + Vec2::new(5.0, -5.0); // inside the overlap strip
        assert!(g.sheets_at(p).contains(&(0, 0)) && g.sheets_at(p).contains(&(1, 0)));
    }

    #[test]
    fn pdf_is_well_formed() {
        let l = layout();
        let pdf = layout_pdf(&l, &l.analyze(), PAPERS[0]);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.trim_end().ends_with("%%EOF"));
        let n = sheet_count(&l, &l.analyze(), PAPERS[0]);
        assert!(text.contains(&format!("/Count {} ", n + 1)), "1 overview + {n} sheets");
        // every xref offset points at its object
        let xref_at: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        let xref = &text[xref_at..];
        for (i, line) in xref.lines().skip(3).take_while(|l| l.ends_with(" n ")).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(pdf[off..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "object {}", i + 1);
        }
        // streams declare their exact length
        for part in text.split("<< /Length ").skip(1) {
            let len: usize = part.split(' ').next().unwrap().parse().unwrap();
            let body = part.split_once("stream\n").unwrap().1;
            assert!(body[len..].starts_with("endstream"));
        }
    }

    #[test]
    fn strings_are_winansi_escaped() {
        assert_eq!(pdf_string("a(b)c\\"), "a\\(b\\)c\\\\");
        assert_eq!(pdf_string("é"), "\\351");
    }

    #[test]
    fn larger_paper_takes_fewer_sheets() {
        let l = layout();
        let a = l.analyze();
        let n: Vec<usize> = ["A4", "A3", "A2", "A1", "A0"].map(|p| sheet_count(&l, &a, paper(p))).to_vec();
        assert!(n.windows(2).all(|w| w[0] > w[1] || w[1] == 1), "{n:?}");
        let text = String::from_utf8_lossy(&layout_pdf(&l, &a, paper("A3"))).into_owned();
        assert!(text.contains("1190.55") && text.contains("841.89"), "pages are A3");
        assert_eq!(paper("unknown").name, "A4");
    }
}
