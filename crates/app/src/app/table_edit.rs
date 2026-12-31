//! The table: drawing its boards, the inspector's "Table" section (ready-made
//! shapes with a live preview, frames and the wood cutting list), and editing
//! boards directly on the plan (move, resize by the corners, snap, add, remove).

use super::{RailApp, ToastKind};
use crate::library::Named as _;
use crate::library::{cut_text, fr};
use crate::theme::Palette;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use geom::{Bounds, Vec2};
use model::table::{Board, Frame, Shape, ShapeKind, Table, triangulate};
use std::f64::consts::FRAC_PI_2;

/// Snap distance to other boards' edges, in screen pixels.
const EDGE_SNAP_PX: f64 = 12.0;
/// Positions and sizes round to 1 cm.
const GRID_MM: f64 = 10.0;
/// Smallest board side (mm).
const MIN_SIDE: f64 = 100.0;
/// Corner handles: half size, and pick radius (px).
const HANDLE: f32 = 5.0;
const HANDLE_PICK: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoardDragKind {
    Move,
    /// Resize by dragging this corner (0..4, CCW from the board's origin).
    Corner(usize),
    Pan,
}

#[derive(Debug, Clone)]
pub struct BoardDrag {
    pub index: usize,
    pub kind: BoardDragKind,
    /// Pointer (world) at the start.
    pub start: Vec2,
    pub before: Board,
    pub recorded: bool,
    /// World x / y of an edge the board snapped to, for the guide lines.
    pub guide: (Option<f64>, Option<f64>),
}

/// Table editing state.
#[derive(Debug, Default)]
pub struct TableUi {
    /// "Modifier la table" is on: the canvas edits boards instead of track.
    pub edit: bool,
    pub sel: Option<usize>,
    pub drag: Option<BoardDrag>,
    /// Shape button under the pointer, previewed in the thumbnail.
    pub preview: Option<ShapeKind>,
}

fn rounded(v: f64) -> f64 {
    (v / GRID_MM).round() * GRID_MM
}

/// Shift of `edges` (moving) onto the nearest of `targets`, if within `tol`.
fn snap_shift(edges: &[f64], targets: &[f64], tol: f64) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for &e in edges {
        for &t in targets {
            let d = t - e;
            if d.abs() <= tol && best.is_none_or(|(b, _)| d.abs() < b.abs()) {
                best = Some((d, t));
            }
        }
    }
    best
}

/// Fill a board outline (screen points), concave outlines included.
fn fill_outline(painter: &egui::Painter, pts: &[Pos2], color: Color32) {
    if pts.len() == 4 {
        painter.add(egui::Shape::convex_polygon(pts.to_vec(), color, Stroke::NONE));
        return;
    }
    let world: Vec<Vec2> = pts.iter().map(|p| Vec2::new(p.x as f64, -p.y as f64)).collect();
    let mut mesh = egui::Mesh::default();
    for p in pts {
        mesh.colored_vertex(*p, color);
    }
    for [a, b, c] in triangulate(&world) {
        mesh.add_triangle(a as u32, b as u32, c as u32);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The boards of `table` drawn small inside `rect`.
fn thumbnail(painter: &egui::Painter, rect: Rect, table: &Table, pal: &Palette, label: &str) {
    painter.rect_filled(rect, 8.0, pal.canvas);
    let b = table.bounds();
    if b.is_empty() {
        return;
    }
    let inner = rect.shrink(14.0);
    let s = (inner.width() as f64 / b.size().x).min(inner.height() as f64 / b.size().y);
    let off = inner.center() - UVec2::new((b.size().x * s) as f32 / 2.0, -(b.size().y * s) as f32 / 2.0);
    let to = |p: Vec2| Pos2::new(off.x + ((p.x - b.min.x) * s) as f32, off.y - ((p.y - b.min.y) * s) as f32);
    for board in &table.boards {
        let pts: Vec<Pos2> = board.outline().into_iter().map(to).collect();
        fill_outline(painter, &pts, pal.table);
        painter.add(egui::Shape::closed_line(pts, Stroke::new(1.2, pal.table_edge)));
    }
    painter.text(
        rect.left_bottom() + UVec2::new(8.0, -4.0),
        Align2::LEFT_BOTTOM,
        label,
        FontId::proportional(10.5),
        pal.text_weak,
    );
}

impl RailApp {
    // ------------------------------------------------------------ drawing

    /// The boards, under everything else.
    pub(super) fn draw_table(&self, painter: &egui::Painter) {
        let pal = &self.pal;
        let cam = &self.cam;
        let shadow = Color32::from_black_alpha(if pal.dark { 60 } else { 18 });
        let screen = |b: &Board| -> Vec<Pos2> { b.outline().into_iter().map(|p| cam.to_screen(p)).collect() };
        for b in &self.layout.table.boards {
            let pts: Vec<Pos2> = screen(b).into_iter().map(|p| p + UVec2::new(0.0, 4.0)).collect();
            fill_outline(painter, &pts, shadow);
        }
        for b in &self.layout.table.boards {
            fill_outline(painter, &screen(b), pal.table);
            if cam.len(100.0) >= 12.0 {
                for (a, c) in b.grid_lines(100.0) {
                    painter.line_segment([cam.to_screen(a), cam.to_screen(c)], Stroke::new(1.0, pal.table_grid));
                }
            }
        }
        for b in &self.layout.table.boards {
            painter.add(egui::Shape::closed_line(screen(b), Stroke::new(1.5, pal.table_edge)));
        }
        let bounds = self.layout.table.bounds();
        if !bounds.is_empty() {
            painter.text(
                cam.to_screen(Vec2::new(bounds.min.x, bounds.max.y)) + UVec2::new(2.0, -6.0),
                Align2::LEFT_BOTTOM,
                lang::trf!("Table {}", "Table {}", "Platte {0}", self.layout.table.describe()),
                FontId::proportional(12.0),
                pal.text_weak,
            );
        }
    }

    /// Frames, handles and dimensions while the table is being edited, over the track.
    pub(super) fn draw_table_overlay(&self, painter: &egui::Painter) {
        if !self.table_editing() {
            return;
        }
        let pal = &self.pal;
        let cam = &self.cam;
        // veil the track a little, so the boards are what one edits
        painter.rect_filled(cam.viewport, 0.0, pal.canvas.gamma_multiply(0.35));
        let wood = Color32::from_rgb(0xB0, 0x88, 0x50).gamma_multiply(0.55);
        for m in self.layout.table.frame_members() {
            painter.line_segment(
                [cam.to_screen(m.a), cam.to_screen(m.b)],
                Stroke::new(cam.len(self.layout.table.wood.thickness).max(1.5), wood),
            );
        }
        let dragging = self.table_ui.drag.as_ref().filter(|d| d.kind != BoardDragKind::Pan);
        for (i, b) in self.layout.table.boards.iter().enumerate() {
            let pts: Vec<Pos2> = b.outline().into_iter().map(|p| cam.to_screen(p)).collect();
            let selected = self.table_ui.sel == Some(i);
            let stroke = if selected { Stroke::new(2.5, pal.accent) } else { Stroke::new(1.5, pal.table_edge) };
            painter.add(egui::Shape::closed_line(pts, stroke));
            let big = dragging.is_some_and(|d| d.index == i);
            let text = model::units::size(b.width, b.depth);
            let font = FontId::proportional(if big { 15.0 } else { 12.0 });
            let g = painter.layout_no_wrap(text, font, if selected { pal.accent } else { pal.text });
            let at = cam.to_screen(b.center()) - g.size() / 2.0;
            let r = Rect::from_min_size(at, g.size()).expand2(UVec2::new(7.0, 3.0));
            painter.rect(r, 6.0, pal.card.gamma_multiply(0.92), Stroke::new(1.0, pal.border), StrokeKind::Inside);
            painter.galley(at, g, pal.text);
            if selected {
                for c in b.corners() {
                    let r = Rect::from_center_size(cam.to_screen(c), UVec2::splat(HANDLE * 2.0));
                    painter.rect(r, 2.0, pal.card, Stroke::new(2.0, pal.accent), StrokeKind::Middle);
                }
                if big {
                    // where it is: its corner from the table origin
                    let o = cam.to_screen(b.pos);
                    let t = format!("x {} · y {}", model::units::len(b.pos.x), model::units::len(b.pos.y));
                    painter.text(o + UVec2::new(6.0, 6.0), Align2::LEFT_TOP, t, FontId::proportional(11.5), pal.accent);
                }
            }
        }
        if let Some(d) = dragging {
            let guide = Stroke::new(1.0, pal.accent);
            if let Some(x) = d.guide.0 {
                painter.vline(cam.to_screen(Vec2::new(x, 0.0)).x, cam.viewport.y_range(), guide);
            }
            if let Some(y) = d.guide.1 {
                painter.hline(cam.viewport.x_range(), cam.to_screen(Vec2::new(0.0, y)).y, guide);
            }
        }
    }

    // ------------------------------------------------------------ canvas input

    pub(super) fn table_editing(&self) -> bool {
        self.table_ui.edit && self.mode == super::Mode::Build
    }

    /// Topmost board under a world point.
    fn board_at(&self, p: Vec2) -> Option<usize> {
        self.layout.table.boards.iter().rposition(|b| b.contains(p, 0.0))
    }

    /// Corner handle under a screen point: the selected board first.
    fn handle_at(&self, p: Pos2) -> Option<(usize, usize)> {
        let boards = &self.layout.table.boards;
        let order = self.table_ui.sel.into_iter().chain((0..boards.len()).rev());
        for i in order.filter(|&i| i < boards.len()) {
            for (c, w) in boards[i].corners().into_iter().enumerate() {
                if self.cam.to_screen(w).distance(p) <= HANDLE_PICK {
                    return Some((i, c));
                }
            }
        }
        None
    }

    /// Clicks and drags on the canvas while the table is being edited.
    pub(super) fn table_input(&mut self, resp: &egui::Response, ctx: &egui::Context) {
        let hover = resp.hover_pos().filter(|_| !self.edit_ui.taking_picture());
        if resp.clicked()
            && let Some(p) = hover
        {
            self.table_ui.sel = self.board_at(self.cam.to_world(p));
        }
        if resp.drag_started() {
            let press = ctx.input(|i| i.pointer.press_origin()).or(hover).unwrap_or_default();
            let start = self.cam.to_world(press);
            let (index, kind) = if let Some((i, c)) = self.handle_at(press) {
                (i, BoardDragKind::Corner(c))
            } else if let Some(i) = self.board_at(start) {
                (i, BoardDragKind::Move)
            } else {
                (0, BoardDragKind::Pan)
            };
            if kind != BoardDragKind::Pan {
                self.table_ui.sel = Some(index);
            }
            let before =
                self.layout.table.boards.get(index).cloned().unwrap_or_else(|| Board::rect(0.0, 0.0, 1.0, 1.0));
            self.table_ui.drag = Some(BoardDrag { index, kind, start, before, recorded: false, guide: (None, None) });
        }
        if resp.dragged()
            && let Some(mut d) = self.table_ui.drag.take()
            // the board may have gone meanwhile, with ⌘Z for instance
            && (d.kind == BoardDragKind::Pan || d.index < self.layout.table.boards.len())
        {
            if d.kind == BoardDragKind::Pan {
                self.cam.pan(resp.drag_delta());
            } else if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
                let now = self.cam.to_world(p);
                let (board, guide) = self.dragged_board(&d, now - d.start);
                if self.layout.table.boards.get(d.index) != Some(&board) {
                    if !d.recorded {
                        self.history.record(&self.layout);
                        d.recorded = true;
                    }
                    self.layout.table.boards[d.index] = board;
                    self.layout.table.shape = None;
                    self.rev += 1;
                }
                d.guide = guide;
            }
            self.table_ui.drag = Some(d);
        }
        if resp.drag_stopped() {
            self.table_ui.drag = None;
        }
    }

    /// The board being dragged, after moving the pointer by `delta` (world).
    fn dragged_board(&self, d: &BoardDrag, delta: Vec2) -> (Board, (Option<f64>, Option<f64>)) {
        let tol = EDGE_SNAP_PX / self.cam.scale;
        let others: Vec<Bounds> = self
            .layout
            .table
            .boards
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != d.index)
            .map(|(_, b)| b.bounds())
            .collect();
        let xs: Vec<f64> = others.iter().flat_map(|b| [b.min.x, b.max.x]).collect();
        let ys: Vec<f64> = others.iter().flat_map(|b| [b.min.y, b.max.y]).collect();
        let mut guide = (None, None);
        let mut b = d.before.clone();
        match d.kind {
            BoardDragKind::Pan => {}
            BoardDragKind::Move => {
                b.pos = d.before.pos + delta;
                b.pos = Vec2::new(rounded(b.pos.x), rounded(b.pos.y));
                let bb = b.bounds();
                if let Some((dx, x)) = snap_shift(&[bb.min.x, bb.max.x], &xs, tol) {
                    b.pos.x += dx;
                    guide.0 = Some(x);
                }
                if let Some((dy, y)) = snap_shift(&[bb.min.y, bb.max.y], &ys, tol) {
                    b.pos.y += dy;
                    guide.1 = Some(y);
                }
            }
            BoardDragKind::Corner(c) => {
                let pose = d.before.pose();
                let corners = d.before.local_corners();
                let fixed = corners[(c + 2) % 4];
                let world = pose.apply(corners[c]) + delta;
                let mut q = pose.inverse_apply(world);
                q = fixed + Vec2::new(rounded(q.x - fixed.x), rounded(q.y - fixed.y));
                if d.before.axis_aligned() {
                    let mut w = pose.apply(q);
                    if let Some((dx, x)) = snap_shift(&[w.x], &xs, tol) {
                        w.x += dx;
                        guide.0 = Some(x);
                    }
                    if let Some((dy, y)) = snap_shift(&[w.y], &ys, tol) {
                        w.y += dy;
                        guide.1 = Some(y);
                    }
                    q = pose.inverse_apply(w);
                }
                // never thinner than MIN_SIDE, never turned inside out
                let side = |q: f64, f: f64, other: f64| {
                    let dir = if other > f { 1.0 } else { -1.0 };
                    f + dir * ((q - f) * dir).max(MIN_SIDE)
                };
                let q = Vec2::new(side(q.x, fixed.x, corners[c].x), side(q.y, fixed.y, corners[c].y));
                let (mn, mx) =
                    (Vec2::new(q.x.min(fixed.x), q.y.min(fixed.y)), Vec2::new(q.x.max(fixed.x), q.y.max(fixed.y)));
                b.pos = pose.apply(mn);
                b.width = mx.x - mn.x;
                b.depth = mx.y - mn.y;
                if let Some(o) = &d.before.outline {
                    let (sx, sy) = (b.width / d.before.width, b.depth / d.before.depth);
                    b.outline = Some(o.iter().map(|p| Vec2::new(p.x * sx, p.y * sy)).collect());
                }
            }
        }
        (b, guide)
    }

    pub(super) fn table_status(&self) -> &'static str {
        match self.table_ui.drag.as_ref().map(|d| d.kind) {
            Some(BoardDragKind::Move) => lang::tr!(
                "Déplacement : la planche s'aligne au centimètre et sur les bords des autres",
                "Moving: the board lines up to the centimetre and with the edges of the others",
                "Verschieben: Die Platte richtet sich auf den Zentimeter und an den Kanten der anderen aus"
            ),
            Some(BoardDragKind::Corner(_)) => {
                lang::tr!(
                    "Redimensionnement : au centimètre, aligné sur les bords des autres planches",
                    "Resizing: to the centimetre, lined up with the edges of the other boards",
                    "Größe ändern: auf den Zentimeter, an den Kanten der anderen Platten ausgerichtet"
                )
            }
            _ => {
                lang::tr!(
                    "Glissez une planche pour la déplacer · tirez un coin pour la redimensionner · ⌫ : retirer · Échap : désélectionner, puis terminer",
                    "Drag a board to move it · pull a corner to resize it · ⌫: remove · Esc: deselect, then finish",
                    "Platte ziehen: verschieben · an einer Ecke ziehen: Größe ändern · ⌫: entfernen · Esc: \
                     Auswahl aufheben, dann beenden"
                )
            }
        }
    }

    /// Keys while editing the table. Returns true when it handled the keyboard.
    pub(super) fn table_shortcuts(&mut self, ctx: &egui::Context) -> bool {
        if !self.table_editing() {
            return false;
        }
        let take = |k: egui::Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        if take(egui::Key::Escape) {
            if self.table_ui.sel.is_some() {
                self.table_ui.sel = None;
            } else {
                self.table_ui.edit = false;
            }
        }
        if (take(egui::Key::Delete) || take(egui::Key::Backspace))
            && let Some(i) = self.chosen_board()
        {
            self.remove_board(i);
        }
        if take(egui::Key::R)
            && let Some(i) = self.chosen_board()
        {
            self.rotate_board(i);
        }
        if take(egui::Key::F) {
            self.fit_pending = true;
        }
        true
    }

    /// Demo steps: `table:L` (a shape by its key), `frames`, `tableedit`.
    pub(super) fn demo_table(&mut self, step: &str) -> bool {
        if let Some(kind) = step.strip_prefix("table:").and_then(ShapeKind::from_key) {
            self.layout.table.set_shape(Shape::preset(kind));
            self.fit_pending = true;
        } else if step == "frames" {
            self.layout.table.boards.iter_mut().for_each(|b| b.frame = Frame::Box);
        } else if step == "tableedit" {
            self.table_ui.edit = true;
            self.table_ui.sel = Some(0);
        } else {
            return false;
        }
        self.rev += 1;
        true
    }

    // ------------------------------------------------------------ board operations

    pub(super) fn add_board(&mut self) {
        let t = &self.layout.table;
        let b = t.bounds();
        let frame = t.boards.first().map(|b| b.frame).unwrap_or_default();
        let at = if b.is_empty() { Vec2::ZERO } else { Vec2::new(b.max.x, b.min.y) };
        let mut board = Board::rect(rounded(at.x), rounded(at.y), 1200.0, 600.0);
        board.frame = frame;
        let i = self.edit(|l| {
            l.table.boards.push(board);
            l.table.shape = None;
            l.table.boards.len() - 1
        });
        self.table_ui.edit = true;
        self.table_ui.sel = Some(i);
        self.fit_pending = true;
    }

    fn remove_board(&mut self, i: usize) {
        if self.layout.table.boards.len() <= 1 {
            self.notify(
                lang::tr!(
                    "La table garde au moins une planche",
                    "The table keeps at least one board",
                    "Mindestens eine Platte muss bleiben"
                ),
                ToastKind::Info,
            );
            return;
        }
        self.edit(|l| {
            l.table.boards.remove(i);
            l.table.shape = None;
        });
        self.table_ui.sel = None;
        self.table_ui.drag = None;
    }

    /// Quarter turn about the board's centre.
    fn rotate_board(&mut self, i: usize) {
        self.edit(|l| {
            let Some(b) = l.table.boards.get_mut(i) else { return };
            let c = b.center();
            b.angle = geom::wrap_angle(b.angle + FRAC_PI_2);
            b.pos = c - Vec2::new(b.width / 2.0, b.depth / 2.0).rotate(b.angle);
            b.pos = Vec2::new(rounded(b.pos.x), rounded(b.pos.y));
            l.table.shape = None;
        });
    }

    /// The board chosen, if it is still there: undoing may have taken it away.
    fn chosen_board(&self) -> Option<usize> {
        self.table_ui.sel.filter(|&i| i < self.layout.table.boards.len())
    }

    // ------------------------------------------------------------ inspector

    pub(super) fn table_section(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        Self::section(ui, &pal, lang::tr!("Table", "Table", "Platte"));
        let t = self.layout.table.clone();
        let area = t.area() / 1e6;
        ui.label(format!("{} · {} m²", t.describe(), fr(area, 2)));

        // ready-made shapes
        let current = t.shape.map(|s| s.kind);
        let mut hovered = None;
        ui.horizontal_wrapped(|ui| {
            for kind in ShapeKind::ALL {
                let label = if kind == ShapeKind::Modules {
                    lang::trf!("Modules de {}", "Modules of {}", "Module zu {0}", model::units::size(1200.0, 600.0))
                } else {
                    kind.label().to_owned()
                };
                let r = ui.add(egui::Button::selectable(current == Some(kind), label));
                if r.hovered() {
                    hovered = Some(kind);
                }
                if r.clicked() && current != Some(kind) {
                    self.edit(|l| l.table.set_shape(Shape::preset(kind)));
                    self.table_ui.sel = None;
                    self.fit_pending = true;
                }
            }
        });
        self.table_ui.preview = hovered.filter(|k| Some(*k) != current);

        // dimensions of the current shape
        if let Some(mut s) = self.layout.table.shape {
            let before = s;
            let mut resp: Option<egui::Response> = None;
            let field = |ui: &mut Ui, label: &str, mm: &mut f64, max: f64| {
                ui.label(label);
                let r = ui.add(crate::library::len_field(mm, 100.0..=max * 10.0).speed(1.0));
                r.changed().then_some(r)
            };
            egui::Grid::new("table_dims").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                let (w, d) = if s.kind == ShapeKind::Modules {
                    (
                        lang::tr!("Largeur d'un module", "Width of a module", "Breite eines Moduls"),
                        lang::tr!("Profondeur d'un module", "Depth of a module", "Tiefe eines Moduls"),
                    )
                } else {
                    (lang::tr!("Largeur", "Width", "Breite"), lang::tr!("Profondeur", "Depth", "Tiefe"))
                };
                if let Some(r) = field(ui, w, &mut s.width, 2000.0) {
                    resp = Some(r);
                }
                ui.end_row();
                if let Some(r) = field(ui, d, &mut s.depth, 2000.0) {
                    resp = Some(r);
                }
                ui.end_row();
                if matches!(s.kind, ShapeKind::L | ShapeKind::U | ShapeKind::Walls) {
                    if let Some(r) = field(
                        ui,
                        lang::tr!("Profondeur des étagères", "Depth of the shelves", "Tiefe der Regalbretter"),
                        &mut s.shelf,
                        200.0,
                    ) {
                        resp = Some(r);
                    }
                    ui.end_row();
                }
                if s.kind == ShapeKind::Modules {
                    ui.label(lang::tr!("Nombre de modules", "Number of modules", "Anzahl der Module"));
                    let r = ui.add(crate::library::num(&mut s.count).range(1..=20).speed(0.1));
                    if r.changed() {
                        resp = Some(r);
                    }
                    ui.end_row();
                }
            });
            if resp.is_some() && s != before {
                self.edit_field(ui.ctx(), "table", |l| l.table.set_shape(s));
            }
        } else {
            ui.label(
                RichText::new(lang::tr!(
                    "Forme sur mesure : choisissez une forme ci-dessus pour repartir d'un modèle.",
                    "Made to measure: choose a shape above to start again from a template.",
                    "Eigene Form: Wählen Sie oben eine Form, um wieder mit einer Vorlage zu beginnen."
                ))
                .small()
                .color(pal.text_weak),
            );
        }

        // live preview: the hovered shape, or the table as it is
        let (rect, _) = ui.allocate_exact_size(UVec2::new(ui.available_width(), 110.0), Sense::hover());
        let painter = ui.painter_at(rect);
        match self.table_ui.preview {
            Some(kind) => {
                let p = Table::from_shape(Shape::preset(kind));
                thumbnail(
                    &painter,
                    rect,
                    &p,
                    &pal,
                    &lang::trf!(
                        "Aperçu : {} · cliquer pour l'appliquer",
                        "Preview: {} · click to use it",
                        "Vorschau: {0} · Klick zum Übernehmen",
                        p.describe()
                    ),
                );
            }
            None => thumbnail(
                &painter,
                rect,
                &self.layout.table,
                &pal,
                lang::tr!("Vue d'ensemble", "Overview", "Übersicht"),
            ),
        }

        // edit on the plan
        let editing = self.table_ui.edit;
        let r = ui
            .add(egui::Button::selectable(
                editing,
                lang::tr!(
                    "Modifier la table sur le plan",
                    "Change the table on the plan",
                    "Platte auf dem Plan ändern"
                ),
            ))
            .on_hover_text(lang::tr!(
                "Glisser une planche, tirer ses coins, ajouter ou retirer des planches",
                "Drag a board, pull its corners, add or remove boards",
                "Eine Platte ziehen, an ihren Ecken ziehen, Platten hinzufügen oder entfernen"
            ));
        if r.clicked() {
            self.table_ui.edit = !editing;
            self.table_ui.sel = None;
            if self.table_ui.edit {
                self.set_mode(super::Mode::Build);
                self.selection.clear();
                self.build.active_end = None;
            }
        }
        if self.table_ui.edit {
            ui.horizontal(|ui| {
                if ui.button(lang::tr!("+ Ajouter une planche", "+ Add a board", "+ Platte hinzufügen")).clicked() {
                    self.add_board();
                }
            });
            self.board_fields(ui);
        }

        // frames
        let frames: Vec<Frame> = self.layout.table.boards.iter().map(|b| b.frame).collect();
        let all = frames.first().copied().filter(|f| frames.iter().all(|g| g == f));
        ui.horizontal(|ui| {
            ui.label(lang::tr!("Cadre de toutes les planches", "Frame of all the boards", "Rahmen aller Platten"));
            let text = all.map_or(lang::tr!("Mixte", "Mixed", "Gemischt"), Frame::label);
            egui::ComboBox::from_id_salt("table_frame").selected_text(text).show_named(
                ui,
                lang::tr!("Cadre de la table", "Frame of the table", "Rahmen der Platte"),
                |ui| {
                    for f in Frame::ALL {
                        if ui.selectable_label(all == Some(f), f.label()).clicked() {
                            self.edit(|l| l.table.boards.iter_mut().for_each(|b| b.frame = f));
                        }
                    }
                },
            );
        });
        if frames.iter().any(|f| *f != Frame::None) {
            self.wood_fields(ui);
            ui.label(
                RichText::new(lang::tr!(
                    "Le bois à couper est dans la liste des pièces.",
                    "The wood to cut is in the parts list.",
                    "Der Holzzuschnitt steht in der Stückliste."
                ))
                .small()
                .color(pal.text_weak),
            );
        }

        if !self.layout.parts.is_empty()
            && ui
                .small_button(lang::tr!(
                    "Centrer le réseau sur la table",
                    "Centre the layout on the table",
                    "Anlage auf der Platte zentrieren"
                ))
                .clicked()
        {
            self.edit(|l| l.center_on_table());
        }
    }

    /// Position, size, rotation and frame of the selected board.
    fn board_fields(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some(i) = self.chosen_board() else {
            ui.label(
                RichText::new(lang::tr!(
                    "Cliquez une planche sur le plan pour la régler.",
                    "Click a board on the plan to change it.",
                    "Klicken Sie eine Platte auf dem Plan an, um sie zu ändern."
                ))
                .small()
                .color(pal.text_weak),
            );
            return;
        };
        let mut b = self.layout.table.boards[i].clone();
        let before = b.clone();
        let mut resp: Option<egui::Response> = None;
        ui.label(RichText::new(lang::trf!("Planche {}", "Board {}", "Platte {0}", i + 1)).strong());
        egui::Grid::new("board_fields").num_columns(4).spacing([6.0, 4.0]).show(ui, |ui| {
            let cm_field = |ui: &mut Ui, label: &str, mm: &mut f64, range: std::ops::RangeInclusive<f64>| {
                ui.label(label);
                let r = ui.add(crate::library::len_field(mm, range.start() * 10.0..=range.end() * 10.0).speed(1.0));
                r.changed().then_some(r)
            };
            let mut changed = Vec::new();
            changed.push(cm_field(ui, "X", &mut b.pos.x, -5000.0..=5000.0));
            changed.push(cm_field(ui, "Y", &mut b.pos.y, -5000.0..=5000.0));
            ui.end_row();
            changed.push(cm_field(ui, lang::tr!("Largeur", "Width", "Breite"), &mut b.width, 10.0..=2000.0));
            changed.push(cm_field(ui, lang::tr!("Profondeur", "Depth", "Tiefe"), &mut b.depth, 10.0..=2000.0));
            ui.end_row();
            if let Some(r) = changed.into_iter().flatten().next() {
                resp = Some(r);
            }
            ui.label(lang::tr!("Angle", "Angle", "Winkel"));
            let mut deg = b.angle.to_degrees();
            let r = ui.add(crate::library::num(&mut deg).range(-180.0..=180.0).suffix(" °").speed(1.0));
            if r.changed() {
                b.angle = deg.round().to_radians();
                resp = Some(r);
            }
            ui.end_row();
        });
        if resp.is_some() && b != before {
            if let (Some(o), true) = (&mut b.outline, before.width > 0.0 && before.depth > 0.0) {
                let (sx, sy) = (b.width / before.width, b.depth / before.depth);
                o.iter_mut().for_each(|p| *p = Vec2::new(p.x * sx, p.y * sy));
            }
            self.edit_field(ui.ctx(), format!("board {i}"), |l| {
                l.table.boards[i] = b;
                l.table.shape = None;
            });
        }
        ui.horizontal(|ui| {
            ui.label(lang::tr!("Cadre de cette planche", "Frame of this board", "Rahmen dieser Platte"));
            let cur = self.layout.table.boards[i].frame;
            egui::ComboBox::from_id_salt("board_frame").selected_text(cur.label()).show_named(
                ui,
                lang::tr!("Cadre du plateau", "Frame of the top", "Rahmen der Deckplatte"),
                |ui| {
                    for f in Frame::ALL {
                        if ui.selectable_label(cur == f, f.label()).clicked() {
                            self.edit(|l| l.table.boards[i].frame = f);
                        }
                    }
                },
            );
        });
        ui.horizontal(|ui| {
            if ui.button("↻ 90°").on_hover_text("R").clicked() {
                self.rotate_board(i);
            }
            let removable = self.layout.table.boards.len() > 1;
            if ui
                .add_enabled(
                    removable,
                    egui::Button::new(
                        RichText::new(lang::tr!("Retirer la planche", "Remove the board", "Platte entfernen"))
                            .color(pal.error),
                    ),
                )
                .on_hover_text(lang::tr!("Suppr", "Del", "Entf"))
                .clicked()
            {
                self.remove_board(i);
            }
        });
    }

    fn wood_fields(&mut self, ui: &mut Ui) {
        let mut w = self.layout.table.wood;
        let mut resp = None;
        ui.horizontal(|ui| {
            ui.label(lang::tr!("Tasseaux", "Battens", "Latten"));
            let mut h = w.height;
            let r = ui.add(crate::library::small_field(&mut h, 10.0..=300.0).suffix(""));
            if r.changed() {
                w.height = h;
                resp = Some(r);
            }
            ui.label("×");
            let mut t = w.thickness;
            let r = ui.add(crate::library::small_field(&mut t, 5.0..=100.0));
            if r.changed() {
                w.thickness = t;
                resp = Some(r);
            }
        });
        ui.horizontal(|ui| {
            ui.label(lang::tr!("Traverses tous les", "Cross members every", "Querträger alle"));
            let mut s = w.spacing;
            let r = ui.add(crate::library::len_field(&mut s, 100.0..=1500.0).speed(1.0));
            if r.changed() {
                w.spacing = s;
                resp = Some(r);
            }
        });
        if resp.is_some() && w != self.layout.table.wood {
            self.edit_field(ui.ctx(), "wood", |l| l.table.wood = w);
        }
    }

    /// Wood to cut, under the parts list and in the Table section.
    pub(super) fn cut_list_ui(&self, ui: &mut Ui) {
        let cuts = self.layout.table.cut_list();
        if cuts.is_empty() {
            return;
        }
        let pal = self.pal;
        ui.label(RichText::new(lang::tr!("Bois à couper", "Wood to cut", "Holzzuschnitt")).strong());
        for c in &cuts {
            ui.label(RichText::new(cut_text(c)).small());
        }
        ui.label(
            RichText::new(lang::trf!(
                "{} m de tasseaux au total",
                "{} m of battens in all",
                "{0} m Latten insgesamt",
                fr(self.layout.table.batten_length() / 1000.0, 2)
            ))
            .small()
            .color(pal.text_weak),
        );
    }

    /// The cutting list as text lines, for "Copier la liste".
    pub(super) fn cut_list_text(&self) -> String {
        self.layout.table.cut_list().iter().map(|c| format!("{}\n", cut_text(c).replacen("×  ", "\t", 1))).collect()
    }
}
