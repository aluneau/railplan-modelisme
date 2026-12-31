//! The table (benchwork): a set of boards. Each board is a rectangle placed by
//! its lower-left corner and a rotation, or an optional polygon in the same
//! local frame, so L- and U-shapes, shelves around a room and modules are easy.
//! A board can carry a frame (box frame or L-girders) from which a list of wood
//! lengths to cut is derived.

use geom::{Bounds, Pose, Segment, Vec2};
use serde::{Deserialize, Serialize};

/// How a board is held up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Frame {
    /// No framing drawn or counted.
    #[default]
    None,
    /// Box frame (cadre) of battens around the edge, with cross members.
    Box,
    /// Two L-girders along the length, with joists across (XTrackCAD's L-girder).
    LGirder,
}

impl Frame {
    pub const ALL: [Frame; 3] = [Frame::None, Frame::Box, Frame::LGirder];
    pub fn label(self) -> &'static str {
        match self {
            Frame::None => lang::tr!("Aucun", "None", "Ohne"),
            Frame::Box => lang::tr!("Cadre en tasseaux", "Frame of battens", "Lattenrahmen"),
            Frame::LGirder => lang::tr!("Poutres en L", "L-girders", "L-Träger"),
        }
    }
}

/// One baseboard. Local frame: x along `width`, y along `depth`, origin at a corner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Board {
    /// World position of the local origin (lower-left corner when not rotated).
    pub pos: Vec2,
    pub width: f64,
    pub depth: f64,
    /// Rotation about `pos`, radians CCW.
    #[serde(default)]
    pub angle: f64,
    /// Optional outline in the local frame, replacing the rectangle
    /// (which then is its bounding box, from (0,0) to (width, depth)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Vec<Vec2>>,
    #[serde(default)]
    pub frame: Frame,
}

impl Board {
    pub fn rect(x: f64, y: f64, width: f64, depth: f64) -> Board {
        Board { pos: Vec2::new(x, y), width, depth, angle: 0.0, outline: None, frame: Frame::None }
    }

    pub fn pose(&self) -> Pose {
        Pose::new(self.pos, self.angle)
    }

    /// Corners of the rectangle in the local frame, CCW from the origin.
    pub fn local_corners(&self) -> [Vec2; 4] {
        [Vec2::ZERO, Vec2::new(self.width, 0.0), Vec2::new(self.width, self.depth), Vec2::new(0.0, self.depth)]
    }

    /// Outline in the local frame.
    pub fn local_outline(&self) -> Vec<Vec2> {
        match &self.outline {
            Some(p) if p.len() >= 3 => p.clone(),
            _ => self.local_corners().to_vec(),
        }
    }

    /// Outline in world coordinates.
    pub fn outline(&self) -> Vec<Vec2> {
        let t = self.pose();
        self.local_outline().into_iter().map(|p| t.apply(p)).collect()
    }

    /// World corners of the bounding rectangle.
    pub fn corners(&self) -> [Vec2; 4] {
        let t = self.pose();
        self.local_corners().map(|p| t.apply(p))
    }

    pub fn center(&self) -> Vec2 {
        self.pose().apply(Vec2::new(self.width / 2.0, self.depth / 2.0))
    }

    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        for p in self.outline() {
            b.include(p);
        }
        b
    }

    pub fn area(&self) -> f64 {
        polygon_area(&self.local_outline()).abs()
    }

    /// Is `p` on the board, or within `tol` of its edge?
    pub fn contains(&self, p: Vec2, tol: f64) -> bool {
        let q = self.pose().inverse_apply(p);
        if self.outline.as_ref().is_none_or(|o| o.len() < 3) {
            return q.x >= -tol && q.y >= -tol && q.x <= self.width + tol && q.y <= self.depth + tol;
        }
        let poly = self.local_outline();
        point_in_polygon(q, &poly) || distance_to_polygon(q, &poly) <= tol
    }

    /// Is the rectangle aligned with the world axes (rotation a multiple of 90°)?
    pub fn axis_aligned(&self) -> bool {
        let q = self.angle / std::f64::consts::FRAC_PI_2;
        (q - q.round()).abs() < 1e-9
    }

    /// Grid lines every `step` mm across a rectangular board, in world
    /// coordinates, measured from its corner (none for a polygon board).
    pub fn grid_lines(&self, step: f64) -> Vec<(Vec2, Vec2)> {
        if self.outline.is_some() || step <= 0.0 {
            return Vec::new();
        }
        let t = self.pose();
        let mut out = Vec::new();
        let mut x = step;
        while x < self.width - 1e-6 {
            out.push((t.apply(Vec2::new(x, 0.0)), t.apply(Vec2::new(x, self.depth))));
            x += step;
        }
        let mut y = step;
        while y < self.depth - 1e-6 {
            out.push((t.apply(Vec2::new(0.0, y)), t.apply(Vec2::new(self.width, y))));
            y += step;
        }
        out
    }

    /// Wooden members of the frame, as centrelines in world coordinates.
    pub fn frame_members(&self, wood: &Wood) -> Vec<Member> {
        // members along the longer side
        let swap = self.depth > self.width;
        let (w, d, t) =
            if swap { (self.depth, self.width, wood.thickness) } else { (self.width, self.depth, wood.thickness) };
        let tr = self.pose();
        let map = |p: Vec2| if swap { Vec2::new(p.y, p.x) } else { p };
        let mut local = Vec::new();
        match self.frame {
            Frame::None => {}
            Frame::Box => {
                local.push((Vec2::new(0.0, t / 2.0), Vec2::new(w, t / 2.0), MemberKind::Side));
                local.push((Vec2::new(0.0, d - t / 2.0), Vec2::new(w, d - t / 2.0), MemberKind::Side));
                local.push((Vec2::new(t / 2.0, t), Vec2::new(t / 2.0, d - t), MemberKind::End));
                local.push((Vec2::new(w - t / 2.0, t), Vec2::new(w - t / 2.0, d - t), MemberKind::End));
                let n = ((w / wood.spacing).ceil() as usize).saturating_sub(1);
                for k in 1..=n {
                    let x = w * k as f64 / (n + 1) as f64;
                    local.push((Vec2::new(x, t), Vec2::new(x, d - t), MemberKind::Joist));
                }
            }
            Frame::LGirder => {
                for y in [d * 0.2, d * 0.8] {
                    local.push((Vec2::new(0.0, y), Vec2::new(w, y), MemberKind::Girder));
                }
                let n = ((w / wood.spacing).ceil() as usize).max(1);
                for k in 0..=n {
                    let x = t / 2.0 + (w - t) * k as f64 / n as f64;
                    local.push((Vec2::new(x, 0.0), Vec2::new(x, d), MemberKind::Joist));
                }
            }
        }
        local.into_iter().map(|(a, b, kind)| Member { a: tr.apply(map(a)), b: tr.apply(map(b)), kind }).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MemberKind {
    /// Long side of a box frame.
    Side,
    /// Short side of a box frame, between the long sides.
    End,
    /// Cross member or joist.
    Joist,
    /// L-girder (web + flange: two lengths of wood each).
    Girder,
}

impl MemberKind {
    pub fn label(self) -> &'static str {
        match self {
            MemberKind::Side => lang::tr!("Longeron", "Side rail", "Längsträger"),
            MemberKind::End => lang::tr!("Traverse d'about", "End rail", "Stirnträger"),
            MemberKind::Joist => lang::tr!("Traverse", "Cross member", "Querträger"),
            MemberKind::Girder => {
                lang::tr!("Poutre en L (âme + semelle)", "L-girder (web + flange)", "L-Träger (Steg + Gurt)")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Member {
    pub a: Vec2,
    pub b: Vec2,
    pub kind: MemberKind,
}

/// Wood used for the frames (mm).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Wood {
    /// Batten section: height (seen from the side)…
    pub height: f64,
    /// …and thickness (seen from above).
    pub thickness: f64,
    /// Greatest distance between cross members.
    pub spacing: f64,
}

impl Default for Wood {
    fn default() -> Self {
        Wood { height: 70.0, thickness: 22.0, spacing: 400.0 }
    }
}

/// One line of the cutting list.
#[derive(Debug, Clone, PartialEq)]
pub struct CutLine {
    pub label: String,
    /// Length to cut (mm). For a panel, its width.
    pub length: f64,
    /// Panel depth (mm); 0 for battens.
    pub panel_depth: f64,
    pub count: usize,
}

/// A ready-made shape for the whole table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShapeKind {
    #[default]
    Rectangle,
    L,
    U,
    /// Shelves along the four walls of a room.
    Walls,
    /// A row of modules.
    Modules,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 5] =
        [ShapeKind::Rectangle, ShapeKind::L, ShapeKind::U, ShapeKind::Walls, ShapeKind::Modules];
    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => lang::tr!("Rectangle", "Rectangle", "Rechteck"),
            ShapeKind::L => lang::tr!("En L", "L-shaped", "L-förmig"),
            ShapeKind::U => lang::tr!("En U", "U-shaped", "U-förmig"),
            ShapeKind::Walls => lang::tr!("Le long des murs", "Along the walls", "An den Wänden entlang"),
            ShapeKind::Modules => lang::tr!("Modules", "Modules", "Module"),
        }
    }
    /// Name used by the MCP server.
    pub fn key(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "rectangle",
            ShapeKind::L => "L",
            ShapeKind::U => "U",
            ShapeKind::Walls => "walls",
            ShapeKind::Modules => "modules",
        }
    }
    pub fn from_key(s: &str) -> Option<ShapeKind> {
        ShapeKind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s))
    }
}

/// Parameters of a ready-made shape (mm).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub kind: ShapeKind,
    /// Overall width (x). For modules: width of one module.
    pub width: f64,
    /// Overall depth (y). For modules: depth of one module.
    pub depth: f64,
    /// Depth of the shelves of L, U and wall shapes.
    pub shelf: f64,
    /// Number of modules.
    pub count: usize,
}

impl Default for Shape {
    fn default() -> Self {
        Shape::rectangle(1800.0, 900.0)
    }
}

impl Shape {
    pub fn rectangle(width: f64, depth: f64) -> Shape {
        Shape { kind: ShapeKind::Rectangle, width, depth, shelf: 600.0, count: 3 }
    }

    /// Sensible starting dimensions for a kind.
    pub fn preset(kind: ShapeKind) -> Shape {
        match kind {
            ShapeKind::Rectangle => Shape::rectangle(1800.0, 900.0),
            ShapeKind::L => Shape { kind, width: 3000.0, depth: 2000.0, shelf: 600.0, count: 3 },
            ShapeKind::U => Shape { kind, width: 3000.0, depth: 2000.0, shelf: 600.0, count: 3 },
            ShapeKind::Walls => Shape { kind, width: 3500.0, depth: 2800.0, shelf: 500.0, count: 3 },
            ShapeKind::Modules => Shape { kind, width: 1200.0, depth: 600.0, shelf: 600.0, count: 3 },
        }
    }

    /// The boards of the shape, from the origin.
    pub fn boards(&self) -> Vec<Board> {
        let (w, d) = (self.width.max(1.0), self.depth.max(1.0));
        // shelves never deeper than half the room
        let s = self.shelf.clamp(1.0, (w / 2.0).min(d / 2.0).max(1.0));
        let mut boards = match self.kind {
            ShapeKind::Rectangle => vec![Board::rect(0.0, 0.0, w, d)],
            ShapeKind::L => vec![Board::rect(0.0, 0.0, w, s), Board::rect(0.0, s, s, d - s)],
            ShapeKind::U => {
                vec![Board::rect(0.0, 0.0, w, s), Board::rect(0.0, s, s, d - s), Board::rect(w - s, s, s, d - s)]
            }
            ShapeKind::Walls => vec![
                Board::rect(0.0, 0.0, w, s),
                Board::rect(0.0, s, s, d - 2.0 * s),
                Board::rect(w - s, s, s, d - 2.0 * s),
                Board::rect(0.0, d - s, w, s),
            ],
            ShapeKind::Modules => (0..self.count.clamp(1, 50)).map(|i| Board::rect(i as f64 * w, 0.0, w, d)).collect(),
        };
        // shelves that meet in the middle leave nothing between them
        boards.retain(|b| b.width > 0.5 && b.depth > 0.5);
        boards
    }
}

/// The table: a union of boards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "TableFile")]
pub struct Table {
    pub boards: Vec<Board>,
    /// The ready-made shape the boards come from, until they are edited by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    #[serde(default)]
    pub wood: Wood,
}

/// What a `table` may look like in a file: boards, or the single rectangle of
/// older versions.
#[derive(Deserialize)]
#[serde(untagged)]
enum TableFile {
    Boards {
        boards: Vec<Board>,
        #[serde(default)]
        shape: Option<Shape>,
        #[serde(default)]
        wood: Wood,
    },
    Rect {
        width: f64,
        depth: f64,
    },
}

impl From<TableFile> for Table {
    fn from(f: TableFile) -> Table {
        match f {
            TableFile::Boards { boards, shape, wood } => Table { boards, shape, wood },
            TableFile::Rect { width, depth } => Table::rect(width, depth),
        }
    }
}

impl Default for Table {
    fn default() -> Self {
        Table::rect(1800.0, 900.0)
    }
}

impl Table {
    /// One rectangular board with its lower-left corner at the origin.
    pub fn rect(width: f64, depth: f64) -> Table {
        Table::from_shape(Shape::rectangle(width, depth))
    }

    pub fn from_shape(shape: Shape) -> Table {
        Table { boards: shape.boards(), shape: Some(shape), wood: Wood::default() }
    }

    /// Replace the boards by a ready-made shape, keeping each board's frame
    /// choice when there is one to keep.
    pub fn set_shape(&mut self, shape: Shape) {
        let frame = self.boards.first().map(|b| b.frame).unwrap_or_default();
        self.boards = shape.boards();
        for b in &mut self.boards {
            b.frame = frame;
        }
        self.shape = Some(shape);
    }

    /// Bounding box of all boards.
    pub fn bounds(&self) -> Bounds {
        self.boards.iter().fold(Bounds::EMPTY, |b, x| b.union(x.bounds()))
    }

    /// Overall size (bounding box).
    pub fn size(&self) -> Vec2 {
        let b = self.bounds();
        if b.is_empty() { Vec2::ZERO } else { b.size() }
    }

    pub fn area(&self) -> f64 {
        self.boards.iter().map(Board::area).sum()
    }

    /// The largest board, where track is put first.
    pub fn main_board(&self) -> Option<&Board> {
        self.boards.iter().max_by(|a, b| a.area().total_cmp(&b.area()))
    }

    /// Is `p` on one of the boards (within `tol` of an edge)?
    pub fn contains(&self, p: Vec2, tol: f64) -> bool {
        self.boards.iter().any(|b| b.contains(p, tol))
    }

    /// Does the union of boards cover the whole of these segments?
    pub fn covers(&self, segments: &[Segment], tol: f64) -> bool {
        const STEP: f64 = 5.0;
        segments.iter().all(|s| {
            let len = s.length();
            let n = ((len / STEP).ceil() as usize).max(1);
            (0..=n).all(|i| self.contains(s.point_at(len * i as f64 / n as f64), tol))
        })
    }

    /// "180 × 90 cm" for one board, "3 planches · 300 × 200 cm" otherwise.
    pub fn describe(&self) -> String {
        let s = self.size();
        let dims = crate::units::size(s.x, s.y);
        match self.boards.len() {
            1 => dims,
            n => lang::trf!(
                "{n} planches · {dims} hors tout",
                "{n} boards · {dims} overall",
                "{n} [[Platte|Platten]] · {dims} gesamt"
            ),
        }
    }

    /// All frame members of all boards.
    pub fn frame_members(&self) -> Vec<Member> {
        self.boards.iter().flat_map(|b| b.frame_members(&self.wood)).collect()
    }

    /// Wood to buy and cut: battens grouped by kind and length (rounded to the
    /// millimetre), then one top panel per board.
    pub fn cut_list(&self) -> Vec<CutLine> {
        let mut battens: std::collections::BTreeMap<(MemberKind, i64), usize> = Default::default();
        for m in self.frame_members() {
            let pieces = if m.kind == MemberKind::Girder { 2 } else { 1 };
            *battens.entry((m.kind, m.a.distance(m.b).round() as i64)).or_default() += pieces;
        }
        let mut out: Vec<CutLine> = battens
            .into_iter()
            .map(|((kind, len), count)| CutLine {
                label: format!("{} {} × {} mm", kind.label(), self.wood.height, self.wood.thickness),
                length: len as f64,
                panel_depth: 0.0,
                count,
            })
            .collect();
        let mut panels: std::collections::BTreeMap<(i64, i64), usize> = Default::default();
        for b in self.boards.iter().filter(|b| b.frame != Frame::None) {
            *panels.entry((b.width.round() as i64, b.depth.round() as i64)).or_default() += 1;
        }
        out.extend(panels.into_iter().map(|((w, d), count)| CutLine {
            label: lang::tr!("Plateau (contreplaqué)", "Top (plywood)", "Deckplatte (Sperrholz)").into(),
            length: w as f64,
            panel_depth: d as f64,
            count,
        }));
        out
    }

    /// Total length of battens (mm).
    pub fn batten_length(&self) -> f64 {
        self.cut_list().iter().filter(|c| c.panel_depth == 0.0).map(|c| c.length * c.count as f64).sum()
    }
}

/// Signed area (positive when CCW).
pub fn polygon_area(p: &[Vec2]) -> f64 {
    let n = p.len();
    (0..n).map(|i| p[i].cross(p[(i + 1) % n])).sum::<f64>() / 2.0
}

/// Even-odd point in polygon test.
pub fn point_in_polygon(q: Vec2, poly: &[Vec2]) -> bool {
    let n = poly.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

pub fn distance_to_polygon(q: Vec2, poly: &[Vec2]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| Segment::Line { a: poly[i], b: poly[(i + 1) % n] }.distance_to(q)).fold(f64::INFINITY, f64::min)
}

/// Triangles covering a simple polygon (ear clipping), as index triples.
pub fn triangulate(poly: &[Vec2]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    let ccw = polygon_area(poly) >= 0.0;
    let mut idx: Vec<usize> = if ccw { (0..n).collect() } else { (0..n).rev().collect() };
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if (b - a).cross(c - b) <= 0.0 {
                continue; // reflex
            }
            let tri = [a, b, c];
            let blocked = idx.iter().any(|&j| j != ia && j != ib && j != ic && point_in_polygon(poly[j], &tri));
            if !blocked {
                out.push([ia, ib, ic]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// Boards from loose table edges (as XTrackCAD stores them): edges are chained
/// end to end into closed outlines; a rectangle becomes a plain board, any other
/// outline a polygon board.
pub fn boards_from_edges(edges: &[(Vec2, Vec2)], tol: f64) -> Vec<Board> {
    let mut left: Vec<(Vec2, Vec2)> = edges.iter().copied().filter(|(a, b)| a.distance(*b) > tol).collect();
    let mut boards = Vec::new();
    // in file order: the edges of one board usually follow each other
    while !left.is_empty() {
        let (start, mut at) = left.remove(0);
        let mut pts = vec![start];
        loop {
            if at.distance(start) <= tol {
                break;
            }
            pts.push(at);
            let Some(i) = left.iter().position(|(a, b)| a.distance(at) <= tol || b.distance(at) <= tol) else {
                pts.clear();
                break;
            };
            let (a, b) = left.remove(i);
            at = if a.distance(at) <= tol { b } else { a };
        }
        if pts.len() >= 3 {
            boards.push(board_from_outline(&pts));
        }
    }
    boards
}

/// A board for a closed outline in world coordinates.
pub fn board_from_outline(pts: &[Vec2]) -> Board {
    let mut pts = pts.to_vec();
    if polygon_area(&pts) < 0.0 {
        pts.reverse();
    }
    // a rectangle: four right angles
    if pts.len() == 4 {
        let right = (0..4).all(|i| {
            let (a, b, c) = (pts[i], pts[(i + 1) % 4], pts[(i + 2) % 4]);
            (b - a).normalized().dot((c - b).normalized()).abs() < 1e-6
        });
        if right {
            // origin at the corner whose first side points closest to +x
            let i = (0..4)
                .max_by(|&i, &j| {
                    let d = |k: usize| (pts[(k + 1) % 4] - pts[k]).normalized().x;
                    d(i).total_cmp(&d(j))
                })
                .unwrap_or(0);
            let (o, x, y) = (pts[i], pts[(i + 1) % 4], pts[(i + 3) % 4]);
            return Board {
                pos: o,
                width: o.distance(x),
                depth: o.distance(y),
                angle: (x - o).angle(),
                outline: None,
                frame: Frame::None,
            };
        }
    }
    let mut b = Bounds::EMPTY;
    for p in &pts {
        b.include(*p);
    }
    let local = pts.iter().map(|p| *p - b.min).collect();
    Board { pos: b.min, width: b.size().x, depth: b.size().y, angle: 0.0, outline: Some(local), frame: Frame::None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_rectangle_table_still_reads() {
        let t: Table = serde_json::from_str(r#"{"width": 2000.0, "depth": 1000.0}"#).unwrap();
        assert_eq!(t.boards.len(), 1);
        assert_eq!(t.boards[0].pos, Vec2::ZERO);
        assert_eq!((t.boards[0].width, t.boards[0].depth), (2000.0, 1000.0));
        assert_eq!(t.shape, Some(Shape::rectangle(2000.0, 1000.0)));
        // and boards survive a round trip
        let l = Table::from_shape(Shape::preset(ShapeKind::U));
        let back: Table = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back, l);
    }

    #[test]
    fn default_is_one_180_by_90_board() {
        let t = Table::default();
        assert_eq!(t.boards, vec![Board::rect(0.0, 0.0, 1800.0, 900.0)]);
        assert_eq!(t.describe(), "180 × 90 cm");
    }

    #[test]
    fn point_in_union_of_an_l() {
        let t = Table::from_shape(Shape { kind: ShapeKind::L, width: 3000.0, depth: 2000.0, shelf: 600.0, count: 0 });
        assert!(t.contains(Vec2::new(2500.0, 300.0), 0.0), "long arm");
        assert!(t.contains(Vec2::new(300.0, 1800.0), 0.0), "short arm");
        assert!(t.contains(Vec2::new(300.0, 600.0), 0.0), "on the seam");
        assert!(!t.contains(Vec2::new(1500.0, 1200.0), 0.0), "the inside corner is empty");
        assert!(t.contains(Vec2::new(3000.4, 300.0), 0.5), "tolerance");
        assert_eq!(t.describe(), "2 planches · 300 × 200 cm hors tout");
        // a straight crossing the seam is covered; one going through the empty corner is not
        let across = Segment::Line { a: Vec2::new(300.0, 300.0), b: Vec2::new(300.0, 1900.0) };
        assert!(t.covers(&[across], 0.5));
        let diagonal = Segment::Line { a: Vec2::new(2500.0, 300.0), b: Vec2::new(300.0, 1900.0) };
        assert!(!t.covers(&[diagonal], 0.5));
    }

    #[test]
    fn rotated_and_polygon_boards() {
        let mut b = Board::rect(1000.0, 0.0, 1000.0, 500.0);
        b.angle = std::f64::consts::FRAC_PI_2; // now spans x 500..1000, y 0..1000
        assert!(b.contains(Vec2::new(750.0, 900.0), 0.0));
        assert!(!b.contains(Vec2::new(1200.0, 100.0), 0.0));
        let bb = b.bounds();
        assert!((bb.min.x - 500.0).abs() < 1e-9 && (bb.max.y - 1000.0).abs() < 1e-9);
        // a triangle
        let mut tri = Board::rect(0.0, 0.0, 1000.0, 1000.0);
        tri.outline = Some(vec![Vec2::ZERO, Vec2::new(1000.0, 0.0), Vec2::new(0.0, 1000.0)]);
        assert!(tri.contains(Vec2::new(200.0, 200.0), 0.0));
        assert!(!tri.contains(Vec2::new(800.0, 800.0), 0.0));
        assert!((tri.area() - 500_000.0).abs() < 1e-6);
    }

    #[test]
    fn ear_clipping_covers_an_l_polygon() {
        let l = [
            Vec2::ZERO,
            Vec2::new(30.0, 0.0),
            Vec2::new(30.0, 10.0),
            Vec2::new(10.0, 10.0),
            Vec2::new(10.0, 20.0),
            Vec2::new(0.0, 20.0),
        ];
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let area: f64 = tris.iter().map(|t| polygon_area(&[l[t[0]], l[t[1]], l[t[2]]]).abs()).sum();
        assert!((area - polygon_area(&l)).abs() < 1e-9);
    }

    #[test]
    fn edges_chain_into_boards() {
        let t = Table::from_shape(Shape::preset(ShapeKind::U));
        let mut edges = Vec::new();
        for b in &t.boards {
            let o = b.outline();
            for i in 0..o.len() {
                // shuffled direction, as in any file
                if i % 2 == 0 {
                    edges.push((o[i], o[(i + 1) % o.len()]));
                } else {
                    edges.push((o[(i + 1) % o.len()], o[i]));
                }
            }
        }
        let back = boards_from_edges(&edges, 0.1);
        assert_eq!(back.len(), 3);
        for (a, b) in t.boards.iter().zip(&back) {
            assert!(a.pos.distance(b.pos) < 1e-6 && (a.width - b.width).abs() < 1e-6, "{a:?} {b:?}");
            assert!(b.angle.abs() < 1e-9 && b.outline.is_none());
        }
        // a triangle becomes a polygon board
        let tri = [Vec2::ZERO, Vec2::new(100.0, 0.0), Vec2::new(0.0, 100.0)];
        let back = boards_from_edges(&[(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])], 0.1);
        assert_eq!(back[0].outline.as_ref().map(Vec::len), Some(3));
    }

    #[test]
    fn box_frame_cut_list() {
        let mut t = Table::default();
        t.boards[0].frame = Frame::Box;
        let cuts = t.cut_list();
        let get = |label: &str, len: f64| cuts.iter().find(|c| c.label.starts_with(label) && c.length == len);
        assert_eq!(get("Longeron", 1800.0).unwrap().count, 2);
        assert_eq!(get("Traverse d'about", 856.0).unwrap().count, 2);
        // 1800 mm at most 400 mm apart: 4 cross members
        assert_eq!(get("Traverse 70", 856.0).unwrap().count, 4);
        assert_eq!(get("Plateau", 1800.0).unwrap().panel_depth, 900.0);
        assert!((t.batten_length() - (2.0 * 1800.0 + 6.0 * 856.0)).abs() < 1e-6);
    }

    #[test]
    fn every_shape_tiles_its_outline() {
        for kind in ShapeKind::ALL {
            let s = Shape::preset(kind);
            let t = Table::from_shape(s);
            let b = t.bounds();
            assert!(b.min.distance(Vec2::ZERO) < 1e-9, "{kind:?}");
            // boards never overlap: total area equals the sum of the parts
            for (i, x) in t.boards.iter().enumerate() {
                for y in &t.boards[i + 1..] {
                    let (bx, by) = (x.bounds(), y.bounds());
                    let ox = (bx.max.x.min(by.max.x) - bx.min.x.max(by.min.x)).max(0.0);
                    let oy = (bx.max.y.min(by.max.y) - bx.min.y.max(by.min.y)).max(0.0);
                    assert!(ox * oy < 1e-6, "{kind:?}: boards overlap");
                }
            }
        }
    }

    #[test]
    fn shelves_that_fill_the_room_leave_no_empty_board() {
        let s = Shape { kind: ShapeKind::Walls, width: 2000.0, depth: 1000.0, shelf: 500.0, count: 1 };
        for s in [s, Shape { width: 1000.0, depth: 2000.0, ..s }, Shape { kind: ShapeKind::U, width: 1000.0, ..s }] {
            let b = s.boards();
            assert!(b.iter().all(|b| b.width > 1.0 && b.depth > 1.0), "{b:?}");
            assert!((b.iter().map(Board::area).sum::<f64>() - s.width * s.depth).abs() < 1.0, "{b:?}");
        }
    }
}
