//! Décor mode: labels, dimensions, buildings and zones, lines, layers and the
//! background image. Track stays visible but cannot be touched here.

use super::arrange::CurveBy;
use super::operate::Mode;
use super::{RailApp, ToastKind};
use crate::fonts::bold;
use crate::library::Named as _;
use crate::render::PartLook;
use egui::epaint::{Mesh, TextShape, Vertex};
use egui::{
    Align2, Color32, FontId, Key, Pos2, Rect, RichText, Sense, Shape as EShape, Stroke, StrokeKind, Ui, Vec2 as UVec2,
};
use geom::Vec2;
use model::decor::{Background, Dash, Decor, Join, Preset, Rgba, Shape, Style, Typeface};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecorTool {
    #[default]
    Select,
    Text,
    Dimension,
    Rect,
    Polygon,
    Circle,
    Line,
    Curve,
    Arc,
    /// Work on lines already drawn.
    Cut,
    Trim,
    Join,
    Calibrate,
}

impl DecorTool {
    pub fn all() -> [(DecorTool, &'static str, &'static str, Key); 12] {
        [
            (
                DecorTool::Select,
                lang::tr!("Sélection", "Selection", "Auswahl"),
                lang::tr!(
                    "Choisir, déplacer, supprimer (Échap)",
                    "Choose, move, delete (Esc)",
                    "Auswählen, verschieben, löschen (Esc)"
                ),
                Key::Escape,
            ),
            (
                DecorTool::Text,
                lang::tr!("Texte", "Text", "Text"),
                lang::tr!(
                    "Cliquez pour poser un texte (T)",
                    "Click to place a text (T)",
                    "Klicken, um einen Text zu setzen (T)"
                ),
                Key::T,
            ),
            (
                DecorTool::Dimension,
                lang::tr!("Cote", "Dimension", "Maß"),
                lang::tr!(
                    "Cliquez deux points pour afficher leur distance (K)",
                    "Click two points to show their distance (K)",
                    "Zwei Punkte anklicken, um ihren Abstand zu zeigen (K)"
                ),
                Key::K,
            ),
            (
                DecorTool::Rect,
                lang::tr!("Rectangle", "Rectangle", "Rechteck"),
                lang::tr!(
                    "Glissez d'un coin à l'autre ; ⇧ : carré (B)",
                    "Drag from corner to corner; ⇧: square (B)",
                    "Von Ecke zu Ecke ziehen; ⇧: Quadrat (B)"
                ),
                Key::B,
            ),
            (
                DecorTool::Polygon,
                lang::tr!("Polygone", "Polygon", "Vieleck"),
                lang::tr!(
                    "Cliquez chaque sommet ; double-clic ou Entrée pour fermer (P)",
                    "Click each corner; double-click or Enter to close (P)",
                    "Jede Ecke anklicken; Doppelklick oder Eingabe zum Schließen (P)"
                ),
                Key::P,
            ),
            (
                DecorTool::Circle,
                lang::tr!("Cercle", "Circle", "Kreis"),
                lang::tr!(
                    "Glissez du centre vers le bord (O)",
                    "Drag from the centre to the edge (O)",
                    "Von der Mitte zum Rand ziehen (O)"
                ),
                Key::O,
            ),
            (
                DecorTool::Line,
                lang::tr!("Trait", "Line", "Linie"),
                lang::tr!(
                    "Cliquez chaque point ; double-clic ou Entrée pour finir (L)",
                    "Click each point; double-click or Enter to finish (L)",
                    "Jeden Punkt anklicken; Doppelklick oder Eingabe zum Beenden (L)"
                ),
                Key::L,
            ),
            (
                DecorTool::Curve,
                lang::tr!("Courbe", "Curve", "Kurve"),
                lang::tr!(
                    "Une courbe douce par les points cliqués ; double-clic pour finir (C)",
                    "A smooth curve through the points you click; double-click to finish (C)",
                    "Eine weiche Kurve durch die angeklickten Punkte; Doppelklick zum Beenden (C)"
                ),
                Key::C,
            ),
            (
                DecorTool::Arc,
                lang::tr!("Arc", "Arc", "Bogen"),
                lang::tr!(
                    "Un arc de cercle : ses deux bouts, puis son milieu (A)",
                    "An arc of a circle: its two ends, then its middle (A)",
                    "Ein Kreisbogen: beide Enden, dann die Mitte (A)"
                ),
                Key::A,
            ),
            (
                DecorTool::Cut,
                lang::tr!("✂ Couper", "✂ Cut", "✂ Trennen"),
                lang::tr!(
                    "Couper un trait en deux, ou ouvrir une zone, à l'endroit cliqué (X)",
                    "Cut a line in two, or open an area, where you click (X)",
                    "Eine Linie in zwei Stücke trennen oder eine Fläche öffnen, wo Sie klicken (X)"
                ),
                Key::X,
            ),
            (
                DecorTool::Trim,
                lang::tr!("Rogner", "Trim", "Stutzen"),
                lang::tr!(
                    "Enlever le bout de trait cliqué, jusqu'aux traits qui le croisent (R)",
                    "Remove the piece of line you click, up to the lines that cross it (R)",
                    "Das angeklickte Linienstück bis zu den kreuzenden Linien entfernen (R)"
                ),
                Key::R,
            ),
            (
                DecorTool::Join,
                lang::tr!("Joindre", "Join", "Verbinden"),
                lang::tr!(
                    "Faire un seul trait de deux : cliquez l'un, puis l'autre (J)",
                    "Make one line of two: click one, then the other (J)",
                    "Aus zwei Linien eine machen: erst die eine anklicken, dann die andere (J)"
                ),
                Key::J,
            ),
        ]
    }

    /// The tools that draw something new.
    pub const DRAWING: [DecorTool; 8] = [
        DecorTool::Text,
        DecorTool::Dimension,
        DecorTool::Rect,
        DecorTool::Polygon,
        DecorTool::Circle,
        DecorTool::Line,
        DecorTool::Curve,
        DecorTool::Arc,
    ];

    /// Its place in the user's choice of tools that stay.
    pub fn bit(self) -> u32 {
        Self::DRAWING.iter().position(|t| *t == self).map_or(0, |i| 1 << i)
    }

    fn hint(self) -> &'static str {
        match self {
            DecorTool::Select => {
                lang::tr!(
                    "Cliquez un élément pour le choisir · glissez pour le déplacer · tirez ses points pour le modifier · ⌫ : supprimer",
                    "Click an item to choose it · drag to move it · pull its points to change it · ⌫: delete",
                    "Element anklicken: auswählen · ziehen: verschieben · an den Punkten ziehen: ändern · ⌫: \
                     löschen"
                )
            }
            DecorTool::Text => lang::tr!(
                "Cliquez où poser le texte, puis tapez-le à droite",
                "Click where the text goes, then type it on the right",
                "Klicken, wo der Text stehen soll, dann rechts eintippen"
            ),
            DecorTool::Dimension => lang::tr!(
                "Cliquez le premier point, puis le second (les extrémités de voie aimantent)",
                "Click the first point, then the second (track ends attract)",
                "Ersten Punkt anklicken, dann den zweiten (Gleisenden ziehen an)"
            ),
            DecorTool::Rect => {
                lang::tr!(
                    "Glissez d'un coin à l'autre · ⇧ : carré",
                    "Drag from corner to corner · ⇧: square",
                    "Von Ecke zu Ecke ziehen · ⇧: Quadrat"
                )
            }
            DecorTool::Polygon => lang::tr!(
                "Cliquez chaque sommet · double-clic, Entrée ou clic sur le premier point : fermer",
                "Click each corner · double-click, Enter or a click on the first point: close",
                "Jede Ecke anklicken · Doppelklick, Eingabe oder Klick auf den ersten Punkt: schließen"
            ),
            DecorTool::Circle => lang::tr!(
                "Glissez du centre vers le bord",
                "Drag from the centre to the edge",
                "Von der Mitte zum Rand ziehen"
            ),
            DecorTool::Line => lang::tr!(
                "Cliquez chaque point · double-clic ou Entrée : terminer",
                "Click each point · double-click or Enter: finish",
                "Jeden Punkt anklicken · Doppelklick oder Eingabe: fertig"
            ),
            DecorTool::Curve => lang::tr!(
                "Cliquez les points de la courbe · double-clic ou Entrée : terminer",
                "Click the points of the curve · double-click or Enter: finish",
                "Punkte der Kurve anklicken · Doppelklick oder Eingabe: fertig"
            ),
            DecorTool::Arc => lang::tr!(
                "Cliquez les deux bouts de l'arc, puis un point par où il passe",
                "Click both ends of the arc, then a point it goes through",
                "Beide Enden des Bogens anklicken, dann einen Punkt, durch den er geht"
            ),
            DecorTool::Cut => lang::tr!(
                "Cliquez un trait là où le couper · Échap : terminer",
                "Click a line where it should be cut · Esc: finish",
                "Linie dort anklicken, wo sie getrennt werden soll · Esc: fertig"
            ),
            DecorTool::Trim => lang::tr!(
                "Cliquez le bout de trait à enlever : il part jusqu'aux croisements · Échap : terminer",
                "Click the piece of line to remove: it goes up to the crossings · Esc: finish",
                "Linienstück anklicken, das wegsoll: Es endet an den Kreuzungen · Esc: fertig"
            ),
            DecorTool::Join => {
                lang::tr!(
                    "Cliquez deux traits à joindre par leurs bouts les plus proches · deux fois le même : le fermer",
                    "Click two lines to join by their nearest ends · the same one twice: close it",
                    "Zwei Linien anklicken, um sie an den nächsten Enden zu verbinden · zweimal dieselbe: \
                     schließen"
                )
            }
            DecorTool::Calibrate => lang::tr!(
                "Cliquez deux points de l'image dont vous connaissez la distance réelle",
                "Click two points of the picture whose real distance you know",
                "Klicken Sie zwei Punkte des Bildes an, deren wirklichen Abstand Sie kennen"
            ),
        }
    }
}

pub fn color(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0[0], c.0[1], c.0[2], c.0[3])
}

use model::units::len as cm;

/// Triangles of a simple polygon (ear clipping), as index triples.
pub fn triangulate(pts: &[Pos2]) -> Vec<[u32; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let area: f32 = (0..n).map(|i| pts[i].x * pts[(i + 1) % n].y - pts[(i + 1) % n].x * pts[i].y).sum();
    let mut idx: Vec<usize> = (0..n).collect();
    if area < 0.0 {
        idx.reverse();
    }
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 10_000 {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            if cross(pts[a], pts[b], pts[c]) <= 0.0 {
                continue;
            }
            let inside = idx.iter().any(|&k| {
                k != a && k != b && k != c && {
                    let p = pts[k];
                    cross(pts[a], pts[b], p) >= 0.0
                        && cross(pts[b], pts[c], p) >= 0.0
                        && cross(pts[c], pts[a], p) >= 0.0
                }
            });
            if inside {
                continue;
            }
            out.push([a as u32, b as u32, c as u32]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break; // self-intersecting: give up on the rest
        }
    }
    if idx.len() == 3 {
        out.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]);
    }
    out
}

/// A line in dashes or not, `width` and its pattern in millimetres.
fn dashed(painter: &egui::Painter, cam: &crate::camera::Camera, d: Dash, pts: &[Vec2], width: f64, stroke: Stroke) {
    // dashes too small to be told apart are drawn as a plain line
    let d = if d.pattern(width).iter().any(|l| l * cam.scale < 1.5) { Dash::Solid } else { d };
    for l in d.cut(pts, width) {
        painter.add(EShape::line(l.iter().map(|p| cam.to_screen(*p)).collect(), stroke));
    }
}

fn fill_polygon(painter: &egui::Painter, pts: &[Pos2], fill: Color32, stroke: Stroke) {
    let mut mesh = Mesh::default();
    for p in pts {
        mesh.vertices.push(Vertex { pos: *p, uv: Pos2::ZERO, color: fill });
    }
    for t in triangulate(pts) {
        mesh.indices.extend_from_slice(&t);
    }
    painter.add(EShape::mesh(mesh));
    let mut closed = pts.to_vec();
    if let Some(f) = pts.first() {
        closed.push(*f);
    }
    painter.add(EShape::line(closed, stroke));
}

/// Scenery mode: the tool, what is chosen, and what the next item looks like.
pub struct DecorUi {
    pub tool: DecorTool,
    pub preset: model::decor::Preset,
    pub sel: Option<model::decor::DecorId>,
    /// More scenery chosen with ⇧.
    pub more: Vec<model::decor::DecorId>,
    /// Point of the chosen item that was clicked.
    pub point: Option<usize>,
    pub pts: Vec<Vec2>,
    pub drag: Option<super::DecorDrag>,
    pub style: model::decor::Style,
    /// How arcs are drawn: from three points unless chosen otherwise.
    pub arc_by: Option<super::arrange::CurveBy>,
    /// First of two lines to join.
    pub line_to_join: Option<model::decor::DecorId>,
    /// Distance of the next parallel line (mm).
    pub line_gap: f64,
    pub focus_text: bool,
    /// Buildings of the libraries, read when first asked for.
    pub buildings: Option<Vec<catalog::structures::Building>>,
    pub building_query: String,
}

impl Default for DecorUi {
    fn default() -> Self {
        DecorUi {
            tool: DecorTool::Select,
            preset: model::decor::Preset::Building,
            sel: None,
            more: Vec::new(),
            point: None,
            pts: Vec::new(),
            drag: None,
            style: Default::default(),
            arc_by: None,
            line_to_join: None,
            line_gap: 20.0,
            focus_text: false,
            buildings: None,
            building_query: String::new(),
        }
    }
}

/// The background picture and its setting to scale.
pub struct BackdropUi {
    pub tex: Option<(String, egui::TextureHandle, [usize; 2])>,
    /// Background image that could not be read.
    pub missing: Option<String>,
    /// The two points clicked, and the distance between them (mm).
    pub calib: Option<(Vec2, Option<Vec2>)>,
    pub calib_mm: f64,
}

impl Default for BackdropUi {
    fn default() -> Self {
        BackdropUi { tex: None, missing: None, calib: None, calib_mm: 1000.0 }
    }
}

impl RailApp {
    // ------------------------------------------------------------------ drawing (all modes)

    /// Background image, then areas and lines: everything that goes under the track.
    pub(super) fn draw_decor_under(&mut self, painter: &egui::Painter, ctx: &egui::Context) {
        self.draw_background(painter, ctx);
        if !self.settings.show.scenery && self.mode != Mode::Decor {
            return;
        }
        let dim = if matches!(self.mode, Mode::Decor | Mode::Operate) { 1.0 } else { 0.6 };
        for d in &self.layout.decor {
            if !self.layout.layer_visible(d.layer) || !(d.shape.is_area() || matches!(d.shape, Shape::Line { .. })) {
                continue;
            }
            self.draw_decor(painter, d, dim);
        }
    }

    /// Labels and dimensions, over the track.
    pub(super) fn draw_decor_over(&self, painter: &egui::Painter) {
        if !self.settings.show.scenery && self.mode != Mode::Decor {
            return;
        }
        for d in &self.layout.decor {
            if !self.layout.layer_visible(d.layer) || d.shape.is_area() || matches!(d.shape, Shape::Line { .. }) {
                continue;
            }
            self.draw_decor(painter, d, 1.0);
        }
    }

    /// A shape being drawn, as it will look.
    fn draw_shape(&self, painter: &egui::Painter, shape: &Shape, alpha: f32) {
        let d = Decor { style: self.decor.style, ..Decor::new(0, 0, shape.clone()) };
        self.draw_decor(painter, &d, alpha);
    }

    fn draw_decor(&self, painter: &egui::Painter, d: &Decor, alpha: f32) {
        let pal = self.pal;
        let (drawn, style) = (d.drawn(), d.style);
        let shape = &*drawn;
        if shape.is_area() && (style.outline || style.dash != Dash::Solid) {
            let [r, g, b] = d.edge_color();
            let c = Color32::from_rgb(r, g, b).gamma_multiply(alpha);
            let w = model::decor::EDGE_WIDTH;
            dashed(painter, &self.cam, style.dash, &d.edge(), w, Stroke::new((w * self.cam.scale).max(1.2) as f32, c));
        }
        let s = |p: Vec2| self.cam.to_screen(p);
        let px = |mm: f64| (mm * self.cam.scale) as f32;
        let label = |painter: &egui::Painter, at: Pos2, text: &str| {
            if !text.is_empty() {
                painter.text(
                    at,
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(12.0),
                    // the fills are pale in both themes
                    Color32::from_gray(30).gamma_multiply(alpha),
                );
            }
        };
        let border = if style.dash == Dash::Solid && !style.outline { 90.0 } else { 0.0 };
        match shape {
            Shape::Rect { label: l, .. } | Shape::Polygon { label: l, .. } | Shape::Circle { label: l, .. }
                if style.outline =>
            {
                let at = s(shape.bounds().center());
                painter.text(at, Align2::CENTER_CENTER, l, FontId::proportional(12.0), pal.text.gamma_multiply(alpha));
            }
            Shape::Rect { preset, label: l, .. } | Shape::Polygon { preset, label: l, .. } => {
                let pts: Vec<Pos2> = shape.outline().into_iter().map(s).collect();
                let fill = color(preset.fill()).gamma_multiply(alpha);
                fill_polygon(painter, &pts, fill, Stroke::new(1.2, Color32::from_black_alpha((border * alpha) as u8)));
                // the drawing of the library, when there is room for it
                let room = self.cam.len(shape.bounds().size().length()) > 26.0;
                for (l, w, [r, g, b]) in d.strokes().filter(|_| room) {
                    let ink = Stroke::new(px(w).clamp(0.7, 6.0), Color32::from_rgb(r, g, b).gamma_multiply(alpha));
                    painter.add(EShape::line(l.into_iter().map(s).collect(), ink));
                }
                let c = self.cam.to_screen(shape.bounds().center());
                let shown = if l.is_empty() && *preset == Preset::Building { "" } else { l.as_str() };
                if d.drawing.is_some() && !shown.is_empty() {
                    // readable over the lines of the drawing
                    let g = painter.layout_no_wrap(shown.to_owned(), FontId::proportional(12.0), pal.text);
                    painter.rect_filled(Rect::from_center_size(c, g.size() + UVec2::splat(4.0)), 3.0, fill);
                }
                label(painter, c, shown);
            }
            Shape::Circle { center, radius, preset, label: l } => {
                let fill = color(preset.fill()).gamma_multiply(alpha);
                painter.circle(
                    s(*center),
                    px(*radius),
                    fill,
                    Stroke::new(1.2, Color32::from_black_alpha((border * alpha) as u8)),
                );
                label(painter, s(*center), l);
            }
            Shape::Line { pts, width, color: c } => {
                let stroke = Stroke::new(px(*width).max(1.0), color(*c).gamma_multiply(alpha));
                dashed(painter, &self.cam, style.dash, pts, *width, stroke);
            }
            Shape::Text { at, text, size, angle } => {
                let own = d.font.as_ref().and_then(|n| crate::fonts::named(painter.ctx(), n, style.bold));
                let twice = style.bold && own.is_none();
                let family = own.unwrap_or_else(|| crate::fonts::family(style.font));
                let font = FontId::new(px(*size).clamp(4.0, 400.0), family);
                let g = painter.layout_no_wrap(text.clone(), font, pal.text);
                let half = g.size() / 2.0;
                let rot = egui::emath::Rot2::from_angle(-*angle as f32);
                let top_left = s(*at) - rot * half;
                if twice {
                    // these fonts have no bold of their own: drawn twice, a hair apart
                    let step = rot * UVec2::new(px(*size) * 0.035, 0.0);
                    painter.add(TextShape::new(top_left + step, g.clone(), pal.text).with_angle(-*angle as f32));
                }
                painter.add(TextShape::new(top_left, g, pal.text).with_angle(-*angle as f32));
            }
            Shape::Dimension { a, b } => {
                let (pa, pb) = (s(*a), s(*b));
                let ink = if pal.dark { pal.accent } else { Color32::from_rgb(0x1F, 0x4E, 0x99) };
                let d = (pb - pa).normalized();
                let n = UVec2::new(-d.y, d.x) * 6.0;
                painter.line_segment([pa, pb], Stroke::new(1.3, ink));
                for p in [pa, pb] {
                    painter.line_segment([p - n, p + n], Stroke::new(1.3, ink));
                }
                // arrow heads
                for (p, dir) in [(pa, d), (pb, -d)] {
                    painter.add(EShape::convex_polygon(
                        vec![p, p + dir * 8.0 + n * 0.5, p + dir * 8.0 - n * 0.5],
                        ink,
                        Stroke::NONE,
                    ));
                }
                let mid = pa + (pb - pa) / 2.0;
                let g = painter.layout_no_wrap(cm(a.distance(*b)), FontId::proportional(12.0), ink);
                let r = Rect::from_center_size(mid - n * 2.2, g.size()).expand2(UVec2::new(5.0, 2.0));
                painter.rect_filled(r, 4.0, pal.card.gamma_multiply(0.95));
                painter.galley(r.min + UVec2::new(5.0, 2.0), g, ink);
            }
        }
    }

    fn draw_background(&mut self, painter: &egui::Painter, ctx: &egui::Context) {
        let Some(bg) = self.layout.background.clone() else { return };
        if self.backdrop.missing.as_ref() == Some(&bg.path) {
            return;
        }
        if self.backdrop.tex.as_ref().is_none_or(|(p, _, _)| *p != bg.path) {
            self.backdrop.tex = load_texture(ctx, &bg.path).map(|(t, size)| (bg.path.clone(), t, size));
            if self.backdrop.tex.is_none() {
                self.notify(
                    lang::trf!(
                        "Image de fond introuvable : {}",
                        "Background picture not found: {}",
                        "Hintergrundbild nicht gefunden: {0}",
                        bg.path
                    ),
                    ToastKind::Error,
                );
                // the record stays: the file may only be on an unplugged disk
                self.backdrop.missing = Some(bg.path);
                return;
            }
        }
        let Some((_, tex, size)) = &self.backdrop.tex else { return };
        let h = bg.width * size[1] as f64 / size[0] as f64;
        let a = self.cam.to_screen(Vec2::new(bg.origin.x, bg.origin.y + h));
        let b = self.cam.to_screen(Vec2::new(bg.origin.x + bg.width, bg.origin.y));
        let tint = Color32::from_white_alpha((bg.opacity.clamp(0.0, 1.0) * 255.0) as u8);
        painter.image(tex.id(), Rect::from_min_max(a, b), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
    }

    // ------------------------------------------------------------------ panel

    pub(super) fn decor_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.add_space(4.0);
        ui.label(bold(lang::tr!("Décor", "Scenery", "Landschaft")).size(18.0));
        ui.label(
            RichText::new(lang::tr!(
                "Textes, cotes, bâtiments et zones. La voie est verrouillée dans ce mode.",
                "Texts, dimensions, buildings and areas. Track is locked in this mode.",
                "Texte, Maße, Gebäude und Flächen. Gleise sind in diesem Modus gesperrt."
            ))
            .small()
            .color(pal.text_weak),
        );

        Self::section(ui, &pal, lang::tr!("Outils", "Tools", "Werkzeuge"));
        egui::Grid::new("decor_tools").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
            for (k, (tool, label, tip, key)) in DecorTool::all().iter().enumerate() {
                let key_name =
                    if *key == Key::Escape { lang::tr!("Échap", "Esc", "Esc").to_owned() } else { format!("{key:?}") };
                let b = egui::Button::selectable(self.decor.tool == *tool, format!("{label}  ·  {key_name}"))
                    .min_size(UVec2::new(140.0, 28.0));
                if ui.add(b).on_hover_text(super::keys(tip)).clicked() {
                    self.set_decor_tool(*tool);
                }
                if k % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if self.decor.tool == DecorTool::Arc {
            ui.horizontal_wrapped(|ui| {
                let was = self.decor.arc_by;
                let three = lang::tr!("Trois points", "Three points", "Drei Punkte");
                ui.selectable_value(&mut self.decor.arc_by, None, three)
                    .on_hover_text(super::keys(DecorTool::Arc.hint()));
                for (by, name, tip) in CurveBy::all() {
                    ui.selectable_value(&mut self.decor.arc_by, Some(by), name).on_hover_text(tip);
                }
                if was != self.decor.arc_by {
                    self.decor.pts.clear();
                }
            });
        }

        Self::section(ui, &pal, lang::tr!("Style des zones", "Style of areas", "Stil der Flächen"));
        ui.horizontal_wrapped(|ui| {
            for p in Preset::ALL {
                let on = self.decor.preset == p;
                let (r, resp) = ui.allocate_exact_size(UVec2::new(88.0, 26.0), Sense::click());
                ui.painter().rect(
                    r,
                    6.0,
                    color(p.fill()),
                    Stroke::new(if on { 2.5 } else { 1.0 }, if on { pal.accent } else { pal.border }),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    p.label(),
                    FontId::proportional(12.0),
                    Color32::from_gray(30),
                );
                if resp.clicked() {
                    self.decor.preset = p;
                    // restyle the selected area too
                    let area = |id: &u64| self.layout.decor.iter().any(|d| d.id == *id && d.shape.is_area());
                    if let Some(id) = self.decor.sel.filter(area) {
                        self.edit(|l| {
                            if let Some(d) = l.decor_mut(id) {
                                match &mut d.shape {
                                    Shape::Rect { preset, .. }
                                    | Shape::Polygon { preset, .. }
                                    | Shape::Circle { preset, .. } => *preset = p,
                                    _ => {}
                                }
                            }
                        });
                    }
                }
            }
        });

        self.style_section(ui);
        self.buildings_section(ui);
        self.layers_section(ui);
        self.background_section(ui);
    }

    /// Line style and fill, for what is drawn next and for the item chosen.
    fn style_section(&mut self, ui: &mut Ui) {
        let mut style = self.decor.style;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("dash").selected_text(style.dash.label()).width(110.0).show_named(
                ui,
                lang::tr!("Style de trait", "Line style", "Linienstil"),
                |ui| {
                    for d in Dash::ALL {
                        ui.selectable_value(&mut style.dash, d, d.label());
                    }
                },
            );
            ui.checkbox(&mut style.outline, lang::tr!("Contour seul", "Outline only", "Nur Umriss"))
                .on_hover_text(lang::tr!("Zones sans remplissage", "Areas without a fill", "Flächen ohne Füllung"));
        });
        let was = self.decor.style;
        if style != was {
            self.decor.style = style;
            if let Some(id) = self.decor.sel {
                self.edit(|l| {
                    if let Some(d) = l.decor_mut(id) {
                        // only what was changed
                        if style.dash != was.dash {
                            d.style.dash = style.dash;
                        }
                        if style.outline != was.outline {
                            d.style.outline = style.outline;
                        }
                    }
                });
            }
        }
    }

    /// The part of the inspector about how the item is drawn.
    fn style_rows(ui: &mut Ui, shape: &Shape, style: &mut Style, own: &mut Option<String>) -> bool {
        let before = (*style, own.clone());
        if let Shape::Text { .. } = shape {
            ui.label(lang::tr!("Police", "Font", "Schrift"));
            ui.horizontal(|ui| {
                let shown = own.clone().unwrap_or_else(|| style.font.label().to_owned());
                egui::ComboBox::from_id_salt("font")
                    .selected_text(shown)
                    .width(130.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show_named(ui, lang::tr!("Police", "Font", "Schrift"), |ui| Self::font_list(ui, style, own));
                ui.checkbox(&mut style.bold, lang::tr!("Gras", "Bold", "Fett"));
            });
            ui.end_row();
        }
        if !matches!(shape, Shape::Text { .. } | Shape::Dimension { .. }) {
            ui.label(lang::tr!("Trait", "Line", "Linie"));
            egui::ComboBox::from_id_salt("item_dash").selected_text(style.dash.label()).show_named(
                ui,
                lang::tr!("Trait", "Line", "Linie"),
                |ui| {
                    for d in Dash::ALL {
                        ui.selectable_value(&mut style.dash, d, d.label());
                    }
                },
            );
            ui.end_row();
        }
        if shape.is_area() {
            ui.label("");
            ui.checkbox(&mut style.outline, lang::tr!("Contour seul", "Outline only", "Nur Umriss"));
            ui.end_row();
        }
        let points = match shape {
            Shape::Line { pts, .. } if style.join == Join::Bezier => pts.len().div_ceil(3),
            Shape::Line { pts, .. } => pts.len(),
            Shape::Polygon { .. } => 4,
            _ => 0,
        };
        let line = matches!(shape, Shape::Line { .. });
        if points >= 3 || line {
            ui.label(lang::tr!("Forme", "Shape", "Form"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut style.join, Join::Straight, lang::tr!("Droite", "Straight", "Gerade"));
                if points >= 3 {
                    ui.selectable_value(&mut style.join, Join::Smooth, lang::tr!("Courbe", "Curve", "Kurve"));
                }
                if points == 3 && line {
                    ui.selectable_value(&mut style.join, Join::Arc, lang::tr!("Arc", "Arc", "Bogen"))
                        .on_hover_text(lang::tr!("Un arc de cercle", "An arc of a circle", "Ein Kreisbogen"));
                }
                if line {
                    ui.selectable_value(&mut style.join, Join::Bezier, "Bézier").on_hover_text(lang::tr!(
                        "Chaque point a deux poignées qui règlent la direction et la force de la courbe",
                        "Every point has two handles that set the direction and the strength of the curve",
                        "Jeder Punkt hat zwei Griffe, die Richtung und Stärke der Kurve bestimmen"
                    ));
                }
            });
            ui.end_row();
        }
        let corners = matches!(shape, Shape::Rect { .. } | Shape::Polygon { .. }) || points >= 3;
        if corners && style.join == Join::Straight {
            ui.label(lang::tr!("Arrondi", "Rounding", "Rundung"));
            ui.add(crate::library::small_field(&mut style.corner, 0.0..=1000.0)).on_hover_text(lang::tr!(
                "Rayon des coins",
                "Radius of the corners",
                "Radius der Ecken"
            ));
            ui.end_row();
        }
        before != (*style, own.clone())
    }

    /// The usual fonts, then those of the computer, with a field to look for one.
    fn font_list(ui: &mut Ui, style: &mut Style, own: &mut Option<String>) {
        ui.set_min_width(210.0);
        for f in Typeface::ALL {
            if ui.selectable_label(own.is_none() && style.font == f, f.label()).clicked() {
                (style.font, *own) = (f, None);
                ui.close();
            }
        }
        ui.separator();
        let id = ui.scope_id().with("font search");
        let mut query: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let hint = lang::tr!("Polices de l'ordinateur…", "Fonts of the computer…", "Schriften des Computers…");
        if ui.add(egui::TextEdit::singleline(&mut query).hint_text(hint)).changed() {
            ui.data_mut(|d| d.insert_temp(id, query.clone()));
        }
        let all = crate::fonts::names(ui.ctx());
        if all.is_empty() {
            ui.spinner();
        }
        let words = query.to_lowercase();
        for n in all.iter().filter(|n| n.to_lowercase().contains(&words)) {
            if ui.selectable_label(own.as_ref() == Some(n), n).clicked() {
                *own = Some(n.clone());
                ui.close();
            }
        }
    }

    /// Ready-made buildings of the libraries, at their real size.
    fn buildings_section(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        Self::section(
            ui,
            &pal,
            lang::tr!("Bâtiments du commerce", "Buildings from the shops", "Gebäude aus dem Handel"),
        );
        let field = egui::TextEdit::singleline(&mut self.decor.building_query).hint_text("station, church, Walthers…");
        let r = ui.add(field.desired_width(ui.available_width()));
        if r.gained_focus() || !self.decor.building_query.is_empty() {
            self.library_buildings();
        }
        let words: Vec<String> =
            self.decor.building_query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            let hint = lang::tr!(
                "Bâtiments des bibliothèques XTrackCAD, à leurs vraies dimensions. Surtout des marques américaines, \
                        aux noms anglais ; pour les autres, dessinez un rectangle.",
                "Buildings of the XTrackCAD libraries, at their real size. Mostly American makes; for others, \
draw a rectangle.",
                "Gebäude der XTrackCAD-Bibliotheken in Originalgröße. Meist amerikanische Marken mit \
                 englischen Namen; für andere zeichnen Sie ein Rechteck."
            );
            ui.label(RichText::new(hint).small().color(pal.text_weak));
            return;
        }
        let scale = self.current_scale();
        let Some(all) = &self.decor.buildings else { return };
        let found: Vec<&catalog::structures::Building> = (all.iter())
            .filter(|b| b.scale.eq_ignore_ascii_case(&scale))
            .filter(|b| {
                let t = b.search_text();
                words.iter().all(|w| t.contains(w))
            })
            .collect();
        let n = found.len();
        let text = match n {
            0 => lang::trf!(
                "Aucun bâtiment à ce nom à l'échelle {scale}",
                "No building of that name in scale {scale}",
                "Kein Gebäude dieses Namens in Baugröße {scale}"
            ),
            _ => lang::trf!(
                "{n} résultat{} à l'échelle {scale}",
                "{n} result{} in scale {scale}",
                "{n} Treffer in Baugröße {scale}{0:.0}",
                super::plural(n)
            ),
        };
        ui.label(RichText::new(text).small().color(pal.text_weak));
        let mut chosen = None;
        for b in found.into_iter().take(30) {
            let size = format!("{} · {} × {}", b.maker, cm(b.size.x), cm(b.size.y));
            let text = super::two_tone(&format!("{}\n", b.name), &size, &pal);
            let button = egui::Button::new(text).wrap_mode(egui::TextWrapMode::Truncate);
            if ui.add(button.min_size(UVec2::new(ui.available_width(), 0.0))).clicked() {
                chosen = Some(b.clone());
            }
        }
        if n > 30 {
            ui.label(
                RichText::new(lang::tr!(
                    "Précisez la recherche pour voir la suite.",
                    "Search more precisely to see the rest.",
                    "Suchen Sie genauer, um den Rest zu sehen."
                ))
                .small()
                .color(pal.text_weak),
            );
        }
        if let Some(b) = chosen {
            self.place_building(&b);
        }
    }

    /// The buildings of the libraries, read when first needed.
    pub(super) fn library_buildings(&mut self) -> &[catalog::structures::Building] {
        self.decor.buildings.get_or_insert_with(|| {
            crate::library::params_dir().map(|d| catalog::structures::load_dir(&d)).unwrap_or_default()
        })
    }

    pub(super) fn place_building(&mut self, b: &catalog::structures::Building) {
        if !self.layer_ready() {
            return;
        }
        let shape = Shape::Rect {
            center: self.cam.to_world(self.cam.viewport.center()),
            w: b.size.x,
            h: b.size.y,
            angle: 0.0,
            preset: Preset::for_structure(&b.name),
            label: b.name.clone(),
        };
        let layer = self.layout.current_layer;
        let drawing = model::buildings::drawing(b);
        let id = self.edit(|l| {
            let id = l.add_decor(shape, layer);
            if let Some(d) = l.decor_mut(id) {
                d.drawing = Some(drawing);
            }
            id
        });
        self.decor.sel = Some(id);
        self.set_decor_tool(DecorTool::Select);
        self.notify(
            lang::tr!(
                "Bâtiment posé au milieu de la vue : glissez-le à sa place",
                "Building placed in the middle of the view: drag it where it belongs",
                "Gebäude in der Mitte der Ansicht gesetzt: Ziehen Sie es an seinen Platz"
            ),
            ToastKind::Success,
        );
    }

    fn layers_section(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        Self::section(ui, &pal, lang::tr!("Calques", "Layers", "Ebenen"));
        let mut remove = None;
        let n = self.layout.layers.len();
        for i in 0..n {
            ui.horizontal(|ui| {
                let current = self.layout.current_layer == i;
                if ui
                    .radio(current, "")
                    .on_hover_text(lang::tr!(
                        "Calque actif : les nouveaux éléments y vont",
                        "Active layer: new items go there",
                        "Aktive Ebene: Neue Elemente kommen hierher"
                    ))
                    .clicked()
                {
                    self.layout.current_layer = i;
                }
                let mut l = self.layout.layers[i].clone();
                if ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(110.0)).changed() {
                    self.edit_field(ui.ctx(), format!("layer {i}"), |x| x.layers[i].name = l.name.clone());
                }
                if ui.checkbox(&mut l.visible, "").on_hover_text(lang::tr!("Visible", "Visible", "Sichtbar")).changed()
                {
                    self.edit(|x| x.layers[i].visible = l.visible);
                    self.let_go_of_locked();
                }
                let lock = if l.locked {
                    lang::tr!("Verrouillé", "Locked", "Gesperrt")
                } else {
                    lang::tr!("Libre", "Free", "Frei")
                };
                if ui
                    .small_button(lock)
                    .on_hover_text(lang::tr!(
                        "Un calque verrouillé ne peut pas être modifié",
                        "A locked layer cannot be changed",
                        "Eine gesperrte Ebene kann nicht geändert werden"
                    ))
                    .clicked()
                {
                    self.edit(|x| x.layers[i].locked = !l.locked);
                    self.let_go_of_locked();
                }
                if i > 0
                    && ui
                        .small_button("✕")
                        .on_hover_text(lang::tr!(
                            "Supprimer ce calque (son contenu va sur le premier)",
                            "Delete this layer (its content goes to the first one)",
                            "Diese Ebene löschen (ihr Inhalt kommt auf die erste)"
                        ))
                        .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.edit(|l| l.remove_layer(i));
        }
        if ui.button(lang::tr!("+ Nouveau calque", "+ New layer", "+ Neue Ebene")).clicked() {
            let name = lang::trf!("Calque {}", "Layer {}", "Ebene {0}", self.layout.layers.len() + 1);
            self.edit(|l| {
                let i = l.add_layer(name);
                l.current_layer = i;
            });
        }
        ui.label(
            RichText::new(lang::tr!(
                "Les pièces de voie ont aussi un calque (clic droit sur une voie en mode Construire).",
                "Track has layers too (right-click a track in Build mode).",
                "Auch Gleise liegen auf Ebenen (Rechtsklick auf ein Gleis im Modus Bauen)."
            ))
            .small()
            .color(pal.text_weak),
        );
    }

    /// What is on a layer that was just hidden or locked can no longer be chosen.
    fn let_go_of_locked(&mut self) {
        let l = &self.layout;
        self.selection.retain(|id| l.part(*id).is_some_and(|p| l.layer_usable(p.layer)));
        let free = |id: &u64| l.decor.iter().any(|d| d.id == *id && l.layer_usable(d.layer));
        let left: Vec<_> = self.decor_chosen().into_iter().filter(free).collect();
        self.decor.sel = left.first().copied();
        self.decor.more = left.into_iter().skip(1).collect();
        self.decor.point = None;
    }

    fn background_section(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        Self::section(ui, &pal, lang::tr!("Image de fond", "Background picture", "Hintergrundbild"));
        let Some(mut bg) = self.layout.background.clone() else {
            ui.label(
                RichText::new(lang::tr!(
                    "Un plan scanné ou une photo, à décalquer.",
                    "A scanned plan or a photo, to trace over.",
                    "Ein gescannter Plan oder ein Foto zum Nachzeichnen."
                ))
                .small()
                .color(pal.text_weak),
            );
            if ui.button(lang::tr!("Choisir une image…", "Choose a picture…", "Bild wählen…")).clicked() {
                self.pick_background();
            }
            return;
        };
        let name =
            std::path::Path::new(&bg.path).file_name().map_or(bg.path.clone(), |n| n.to_string_lossy().into_owned());
        if self.backdrop.missing.as_ref() == Some(&bg.path) {
            ui.label(
                RichText::new(lang::trf!(
                    "Image introuvable : {name}",
                    "Picture not found: {name}",
                    "Bild nicht gefunden: {name}"
                ))
                .small()
                .color(pal.error),
            );
            ui.horizontal(|ui| {
                if ui.button(lang::tr!("Retrouver le fichier…", "Find the file…", "Datei suchen…")).clicked()
                    && let Some(p) = image_dialog()
                {
                    // same place, same scale
                    self.edit(|l| {
                        if let Some(b) = &mut l.background {
                            b.path = p;
                        }
                    });
                    self.backdrop.missing = None;
                }
                if ui.button(lang::tr!("Retirer", "Remove", "Entfernen")).clicked() {
                    self.edit(|l| l.background = None);
                    self.backdrop.missing = None;
                }
            });
            return;
        }
        ui.label(RichText::new(name).small());
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(lang::tr!("Opacité", "Opacity", "Deckkraft")).small());
            changed |= ui.add(egui::Slider::new(&mut bg.opacity, 0.05..=1.0).show_value(false)).changed();
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(lang::tr!("Largeur réelle", "Real width", "Wirkliche Breite")).small());
            if ui.add(crate::library::len_field(&mut bg.width, 10.0..=50_000.0)).changed() {
                changed = true;
            }
        });
        if changed {
            self.edit_field(ui.ctx(), "background", |l| l.background = Some(bg));
        }
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::selectable(
                    self.decor.tool == DecorTool::Calibrate,
                    lang::tr!("Calibrer (2 points)", "Set the scale (2 points)", "Maßstab festlegen (2 Punkte)"),
                ))
                .on_hover_text(lang::tr!(
                    "Cliquez deux points dont vous connaissez la distance réelle",
                    "Click two points whose real distance you know",
                    "Klicken Sie zwei Punkte an, deren wirklichen Abstand Sie kennen"
                ))
                .clicked()
            {
                self.set_decor_tool(DecorTool::Calibrate);
            }
            if ui.button(lang::tr!("Retirer", "Remove", "Entfernen")).clicked() {
                self.edit(|l| l.background = None);
            }
        });
        ui.label(
            RichText::new(super::keys(lang::tr!(
                "⌥ + glisser : déplacer l'image.",
                "⌥ + drag: move the picture.",
                "⌥ + ziehen: Bild verschieben."
            )))
            .small()
            .color(pal.text_weak),
        );
    }

    fn pick_background(&mut self) {
        let Some(path) = image_dialog() else { return };
        self.backdrop.missing = None;
        let width = self.layout.table.size().x;
        self.edit(|l| l.background = Some(Background { path, origin: Vec2::ZERO, width, opacity: 0.5 }));
        self.set_decor_tool(DecorTool::Calibrate);
        self.notify(
            lang::tr!(
                "Image posée : cliquez maintenant deux points dont vous connaissez la distance",
                "Picture in place: now click two points whose distance you know",
                "Bild eingesetzt: Klicken Sie nun zwei Punkte an, deren Abstand Sie kennen"
            ),
            ToastKind::Info,
        );
    }

    pub(super) fn set_decor_tool(&mut self, tool: DecorTool) {
        self.decor.tool = tool;
        self.decor.line_to_join = None;
        self.decor.pts.clear();
        self.decor.drag = None;
        self.backdrop.calib = None;
    }

    /// Properties of the selected item, in the right-hand panel.
    pub(super) fn decor_inspector(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        Self::section(ui, &pal, lang::tr!("Élément choisi", "Chosen item", "Gewähltes Element"));
        let Some(id) = self.decor.sel else {
            ui.label(
                RichText::new(lang::tr!(
                    "Aucun. Choisissez un outil à gauche, ou cliquez un élément.",
                    "None. Choose a tool on the left, or click an item.",
                    "Keines. Wählen Sie links ein Werkzeug oder klicken Sie ein Element an."
                ))
                .color(pal.text_weak),
            );
            return;
        };
        let Some(d) = self.layout.decor.iter().find(|d| d.id == id).cloned() else {
            self.decor.sel = None;
            return;
        };
        let mut shape = d.shape.clone();
        let mut layer = d.layer;
        let mut style = d.style;
        let mut font = d.font.clone();
        self.group_row(ui);
        let shape_kind = shape.clone();
        ui.label(bold(shape.label()));
        let focus = std::mem::take(&mut self.decor.focus_text);
        let mut changed = false;
        egui::Grid::new("decor_props").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            match &mut shape {
                Shape::Text { text, size, angle, .. } => {
                    ui.label(lang::tr!("Texte", "Text", "Text"));
                    let mut out = egui::TextEdit::singleline(text).desired_width(170.0).show(ui);
                    if focus {
                        // typing replaces the placeholder
                        let all = egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(text.chars().count()),
                        );
                        out.state.cursor.set_char_range(Some(all));
                        out.state.store(ui.ctx(), out.response.id);
                        out.response.request_focus();
                    }
                    changed |= out.response.changed();
                    ui.end_row();
                    ui.label(lang::tr!("Hauteur", "Height", "Höhe"));
                    changed |= ui.add(crate::library::len_field(size, 3.0..=500.0).speed(0.05)).changed();
                    ui.end_row();
                    ui.label(lang::tr!("Angle", "Angle", "Winkel"));
                    let mut deg = angle.to_degrees();
                    if ui.add(crate::library::num(&mut deg).speed(1.0).suffix("°")).changed() {
                        *angle = deg.to_radians();
                        changed = true;
                    }
                    ui.end_row();
                }
                Shape::Rect { w, h, angle, label, .. } => {
                    ui.label(lang::tr!("Nom", "Name", "Name"));
                    changed |= ui.add(egui::TextEdit::singleline(label).desired_width(170.0)).changed();
                    ui.end_row();
                    for (name, v) in
                        [(lang::tr!("Largeur", "Width", "Breite"), w), (lang::tr!("Profondeur", "Depth", "Tiefe"), h)]
                    {
                        ui.label(name);
                        changed |= ui.add(crate::library::len_field(v, 5.0..=20_000.0)).changed();
                        ui.end_row();
                    }
                    ui.label(lang::tr!("Angle", "Angle", "Winkel"));
                    let mut deg = angle.to_degrees();
                    if ui.add(crate::library::num(&mut deg).speed(1.0).suffix("°")).changed() {
                        *angle = deg.to_radians();
                        changed = true;
                    }
                    ui.end_row();
                }
                Shape::Circle { radius, label, .. } => {
                    ui.label(lang::tr!("Nom", "Name", "Name"));
                    changed |= ui.add(egui::TextEdit::singleline(label).desired_width(170.0)).changed();
                    ui.end_row();
                    ui.label(lang::tr!("Diamètre", "Diameter", "Durchmesser"));
                    let mut c = *radius * 2.0;
                    if ui.add(crate::library::len_field(&mut c, 5.0..=20_000.0)).changed() {
                        *radius = c / 2.0;
                        changed = true;
                    }
                    ui.end_row();
                }
                Shape::Polygon { label, .. } => {
                    ui.label(lang::tr!("Nom", "Name", "Name"));
                    changed |= ui.add(egui::TextEdit::singleline(label).desired_width(170.0)).changed();
                    ui.end_row();
                }
                Shape::Line { width, .. } => {
                    ui.label(lang::tr!("Épaisseur", "Thickness", "Stärke"));
                    changed |= ui.add(crate::library::small_field(width, 0.5..=200.0)).changed();
                    ui.end_row();
                }
                Shape::Dimension { a, b } => {
                    ui.label(lang::tr!("Longueur", "Length", "Länge"));
                    ui.label(bold(cm(a.distance(*b))));
                    ui.end_row();
                }
            }
            changed |= Self::style_rows(ui, &shape, &mut style, &mut font);
            ui.label(lang::tr!("Calque", "Layer", "Ebene"));
            egui::ComboBox::from_id_salt("decor_layer")
                .selected_text(self.layout.layers.get(layer).map_or("—".into(), |l| l.name.clone()))
                .show_named(ui, lang::tr!("Calque", "Layer", "Ebene"), |ui| {
                    for (i, l) in self.layout.layers.iter().enumerate() {
                        changed |= ui.selectable_value(&mut layer, i, &l.name).changed();
                    }
                });
            ui.end_row();
        });
        if changed {
            self.edit_field(ui.ctx(), format!("decor {id}"), |l| {
                if let Some(d) = l.decor_mut(id) {
                    let join = d.style.join;
                    (d.shape, d.layer, d.font) = (shape, layer, font);
                    d.style = Style { join, ..style };
                    if join != style.join {
                        d.set_join(style.join);
                    }
                }
            });
        }
        self.points_row(ui, id);
        if !matches!(shape_kind, Shape::Text { .. } | Shape::Dimension { .. }) {
            self.parallel_row(ui, id);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(lang::tr!("Dupliquer", "Duplicate", "Duplizieren")).on_hover_text(super::keys("⌘D")).clicked()
            {
                self.duplicate_decor();
            }
            if ui.button(lang::tr!("Supprimer", "Delete", "Löschen")).on_hover_text("⌫").clicked() {
                self.remove_chosen();
            }
        });
        ui.horizontal(|ui| {
            for (label, front) in [
                (lang::tr!("Premier plan", "To front", "Nach vorn"), true),
                (lang::tr!("Arrière-plan", "To back", "Nach hinten"), false),
            ] {
                if ui
                    .button(label)
                    .on_hover_text(lang::tr!(
                        "Dessiner par-dessus ou par-dessous le reste du décor",
                        "Draw above or below the rest of the scenery",
                        "Über oder unter der übrigen Landschaft zeichnen"
                    ))
                    .clicked()
                {
                    self.edit(|l| l.restack_decor(id, front));
                }
            }
        });
    }

    /// What can be done with the points of the item.
    fn points_row(&mut self, ui: &mut Ui, id: model::decor::DecorId) {
        let Some(d) = self.layout.decor.iter().find(|d| d.id == id) else { return };
        let weak = |t: &str| RichText::new(t.to_owned()).small().color(self.pal.text_weak);
        match &d.shape {
            Shape::Rect { preset, label, .. } => {
                let poly = Shape::Polygon { pts: d.shape.outline(), preset: *preset, label: label.clone() };
                let tip = lang::tr!(
                    "En faire un polygone, dont on peut déplacer et ajouter les sommets",
                    "Make it a polygon, whose corners can be moved and added",
                    "In ein Vieleck umwandeln, dessen Ecken man verschieben und ergänzen kann"
                );
                if ui
                    .button(lang::tr!("Modifier les sommets", "Change the corners", "Ecken ändern"))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.edit(|l| {
                        if let Some(d) = l.decor_mut(id) {
                            d.shape = poly;
                        }
                    });
                }
            }
            Shape::Line { .. } if d.style.join == Join::Bezier => {
                ui.label(weak(lang::tr!(
                    "Tirez un point, ou ses poignées pour courber le trait. Un petit « + » ajoute un point, ⌫ retire celui cliqué.",
                    "Pull a point, or its handles to bend the line. A small “+” adds a point, ⌫ removes the one you clicked.", "Ziehen Sie an einem Punkt oder an seinen Griffen, um die Linie zu biegen. Ein kleines „+“ \
                     fügt einen Punkt hinzu, ⌫ entfernt den angeklickten."
                )));
            }
            Shape::Polygon { .. } | Shape::Line { .. } if d.style.join != Join::Arc => {
                ui.label(weak(lang::tr!(
                    "Tirez un point pour le déplacer, un petit « + » pour en ajouter un. ⌫ retire le point cliqué.",
                    "Pull a point to move it, a small “+” to add one. ⌫ removes the point you clicked.",
                    "Ziehen Sie an einem Punkt, um ihn zu verschieben, an einem kleinen „+“, um einen \
                     hinzuzufügen. ⌫ entfernt den angeklickten Punkt."
                )));
            }
            _ => {}
        }
    }

    /// A click with one of the tools that work on lines already drawn.
    fn rework_line(&mut self, on: Option<model::decor::DecorId>, w: Vec2) {
        let Some(id) = on else {
            self.notify(
                lang::tr!(
                    "Cliquez sur un trait ou le bord d'une zone",
                    "Click a line or the edge of an area",
                    "Klicken Sie eine Linie oder den Rand einer Fläche an"
                ),
                ToastKind::Info,
            );
            return;
        };
        // tried on a copy first: a refusal must not leave an empty undo step
        let mut l = self.layout.clone();
        let done = match self.decor.tool {
            DecorTool::Cut => l.cut_line(id, w).map(|v| v.last().copied()),
            DecorTool::Trim => l.trim_line(id, w).map(|_| None),
            _ => match self.decor.line_to_join.take() {
                None => {
                    self.decor.line_to_join = Some(id);
                    self.decor.sel = Some(id);
                    return;
                }
                Some(first) => l.join_lines(first, id).map(Some),
            },
        };
        match done {
            Ok(sel) => {
                self.edit(|now| *now = l);
                self.decor.sel = sel;
            }
            Err(e) => self.notify(e, ToastKind::Info),
        }
    }

    /// Lay a copy of the item beside it.
    fn parallel_row(&mut self, ui: &mut Ui, id: model::decor::DecorId) {
        ui.horizontal(|ui| {
            let mut d = self.decor.line_gap;
            if ui.add(crate::library::small_field(&mut d, -500.0..=500.0)).changed() {
                self.decor.line_gap = d;
            }
            let tip = lang::tr!(
                "Une copie à cette distance : à gauche d'un trait, autour d'une zone ; négatif : de l'autre côté",
                "A copy at this distance: to the left of a line, around an area; negative: on the other side",
                "Eine Kopie in diesem Abstand: links von einer Linie, um eine Fläche herum; negativ: auf der \
                 anderen Seite"
            );
            if ui.button(lang::tr!("Trait parallèle", "Parallel line", "Parallele Linie")).on_hover_text(tip).clicked()
            {
                let mut l = self.layout.clone();
                match l.parallel_line(id, d) {
                    Ok(new) => {
                        self.edit(|now| *now = l);
                        self.decor.sel = Some(new);
                    }
                    Err(e) => self.notify(e, ToastKind::Info),
                }
            }
        });
    }

    /// Take away the point that was clicked. False when there is none, or too few would be left. The
    /// handles of a curve stay: they go with their point.
    fn remove_decor_point(&mut self) -> bool {
        let (Some(id), Some(k)) = (self.decor.sel, self.decor.point.take()) else { return false };
        let Some(mut item) = self.layout.decor.iter().find(|d| d.id == id).cloned() else { return false };
        if item.is_curve_handle(k) {
            self.decor.point = Some(k);
            return true;
        }
        let ok = item.remove_point(k);
        if ok {
            self.edit(|l| *l.decor_mut(id).unwrap() = item);
        }
        ok
    }

    /// The handle of the chosen item under a point of the screen: its number, and whether it is a new point.
    fn decor_handle_at(&self, at: Pos2) -> Option<(usize, bool)> {
        if self.decor.tool != DecorTool::Select {
            return None;
        }
        let d = self.layout.decor.iter().find(|d| Some(d.id) == self.decor.sel)?;
        if !self.layout.layer_usable(d.layer) {
            return None;
        }
        let near = |p: Vec2| self.cam.to_screen(p).distance(at) < 9.0;
        if let Some(i) = d.shape.handles().into_iter().position(near) {
            return Some((i, false));
        }
        self.new_points(d).into_iter().find(|(_, p)| near(*p)).map(|(i, _)| (i, true))
    }

    /// Places where a point can be added, when there is room to show them.
    fn new_points(&self, d: &Decor) -> Vec<(usize, Vec2)> {
        let h = d.shape.handles();
        let clear = |p: Vec2| h.iter().all(|q| self.cam.to_screen(*q).distance(self.cam.to_screen(p)) > 20.0);
        d.middles().into_iter().filter(|(_, p)| clear(*p)).collect()
    }

    fn draw_handles(&self, painter: &egui::Painter) {
        let Some(d) = self.layout.decor.iter().find(|d| Some(d.id) == self.decor.sel) else { return };
        if self.decor.tool != DecorTool::Select || !self.layout.layer_usable(d.layer) {
            return;
        }
        let pal = self.pal;
        for (_, p) in self.new_points(d) {
            let p = self.cam.to_screen(p);
            painter.circle(p, 5.5, pal.card, Stroke::new(1.0, pal.accent.gamma_multiply(0.7)));
            for v in [UVec2::new(3.0, 0.0), UVec2::new(0.0, 3.0)] {
                painter.line_segment([p - v, p + v], Stroke::new(1.0, pal.accent));
            }
        }
        let all = d.shape.handles();
        let bezier = d.style.join == Join::Bezier && all.len() >= 4;
        for (i, p) in all.iter().enumerate() {
            let on = self.decor.point == Some(i);
            let fill = if on { pal.accent } else { pal.card };
            let c = self.cam.to_screen(*p);
            if bezier && i % 3 != 0 {
                let of = self.cam.to_screen(all[if i % 3 == 1 { i - 1 } else { i + 1 }]);
                painter.line_segment([of, c], Stroke::new(1.0, pal.accent.gamma_multiply(0.7)));
                painter.circle(c, 4.0, if on { pal.accent } else { pal.warn }, Stroke::new(1.0, pal.card));
                continue;
            }
            painter.circle(c, 5.0, fill, Stroke::new(2.0, pal.accent));
        }
    }

    fn remove_chosen(&mut self) {
        let (parts, items) = (std::mem::take(&mut self.selection), self.decor_chosen());
        self.edit(|l| {
            l.remove(&parts);
            l.remove_decor(&items);
        });
        self.choose_decor(None);
    }

    fn duplicate_decor(&mut self) {
        let (parts, items) = (self.selection.clone(), self.decor_chosen());
        if items.is_empty() {
            return;
        }
        let (parts, items) = self.edit(|l| l.duplicate(&parts, &items, Vec2::new(30.0, -30.0)));
        self.selection = parts;
        self.decor.point = None;
        self.decor.sel = items.first().copied();
        self.decor.more = items.into_iter().skip(1).collect();
    }

    pub(super) fn decor_shortcuts(&mut self, ctx: &egui::Context) {
        let none = egui::Modifiers::NONE;
        let take = |k: Key| ctx.input_mut(|i| i.consume_key(none, k));
        if take(Key::Escape) {
            if self.decor.tool != DecorTool::Select || !self.decor.pts.is_empty() {
                self.set_decor_tool(DecorTool::Select);
            } else {
                self.choose_decor(None);
            }
        }
        if take(Key::Enter) {
            self.finish_points();
        }
        for (tool, _, _, key) in DecorTool::all() {
            if key != Key::Escape && take(key) {
                self.set_decor_tool(tool);
            }
        }
        if (take(Key::Delete) || take(Key::Backspace)) && !self.remove_decor_point() && self.decor.sel.is_some() {
            self.remove_chosen();
        }
        for (m, tie) in [(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, false), (egui::Modifiers::COMMAND, true)] {
            if ctx.input_mut(|i| i.consume_key(m, Key::G)) {
                self.group_chosen(tie);
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::D)) {
            self.duplicate_decor();
        }
        if take(Key::F) {
            self.fit_pending = true;
        }
        // nudge
        if self.decor.sel.is_some() {
            let step = if ctx.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
            let mut d = Vec2::ZERO;
            ctx.input_mut(|i| {
                for (k, v) in [
                    (Key::ArrowLeft, Vec2::new(-1.0, 0.0)),
                    (Key::ArrowRight, Vec2::new(1.0, 0.0)),
                    (Key::ArrowUp, Vec2::new(0.0, 1.0)),
                    (Key::ArrowDown, Vec2::new(0.0, -1.0)),
                ] {
                    if i.consume_key(i.modifiers, k) {
                        d = d + v * step;
                    }
                }
            });
            if d.length() > 0.0 {
                let (parts, items) = (self.selection.clone(), self.decor_chosen());
                self.edit(|l| l.move_all(&parts, &items, geom::Pose::new(d, 0.0)));
            }
        }
    }

    /// New elements go to the current layer: say so when they would vanish or be stuck there.
    pub(super) fn layer_ready(&mut self) -> bool {
        let Some(l) = self.layout.layers.get(self.layout.current_layer) else { return true };
        let msg = if !l.visible {
            lang::trf!(
                "Le calque « {} » est masqué : affichez-le ou choisissez-en un autre.",
                "Layer “{}” is hidden: show it or choose another one.",
                "Die Ebene „{0}“ ist ausgeblendet: Blenden Sie sie ein oder wählen Sie eine andere.",
                l.name
            )
        } else if l.locked {
            lang::trf!(
                "Le calque « {} » est verrouillé : libérez-le ou choisissez-en un autre.",
                "Layer “{}” is locked: unlock it or choose another one.",
                "Die Ebene „{0}“ ist gesperrt: Entsperren Sie sie oder wählen Sie eine andere.",
                l.name
            )
        } else {
            return true;
        };
        self.notify(msg, ToastKind::Info);
        false
    }

    /// Close the polygon or end the line being drawn.
    fn finish_points(&mut self) {
        let pts = std::mem::take(&mut self.decor.pts);
        let layer = self.layout.current_layer;
        let shape = match self.decor.tool {
            DecorTool::Polygon if pts.len() >= 3 => {
                Shape::Polygon { pts, preset: self.decor.preset, label: String::new() }
            }
            DecorTool::Line | DecorTool::Curve | DecorTool::Arc if pts.len() >= 2 => {
                Shape::Line { pts, width: 3.0, color: Rgba([0x55, 0x4B, 0x40, 0xFF]) }
            }
            _ => return,
        };
        let join = match self.decor.tool {
            DecorTool::Curve => Join::Smooth,
            DecorTool::Arc => Join::Arc,
            _ => Join::Straight,
        };
        let style = Style { join, ..self.decor.style };
        let id = self.edit(|l| l.add_styled(shape, layer, style));
        self.decor.sel = Some(id);
        self.drawn();
    }

    /// Something was drawn: keep the tool, or take back the arrow, as the user likes.
    fn drawn(&mut self) {
        if self.settings.habits.arrow_after & self.decor.tool.bit() != 0 {
            self.set_decor_tool(DecorTool::Select);
        }
    }

    /// The three points of an arc drawn the way chosen: a start, a point on it and an end.
    fn arc_points(&self, p: &[Vec2], round: bool) -> Option<Vec<Vec2>> {
        let &[a, b, c] = p else { return None };
        let Some(by) = self.decor.arc_by else { return Some(vec![a, c, b]) };
        let s = by.curve(a, b, c, round)?.track;
        let l = s.length();
        Some(vec![s.point_at(0.0), s.point_at(l / 2.0), s.point_at(l)])
    }

    /// The nearest crossing of the grid, when it holds what is drawn.
    pub(super) fn grid_point(&self, w: Vec2) -> Vec2 {
        if !self.settings.grid.on {
            return w;
        }
        let s = self.settings.grid.step.max(1.0);
        Vec2::new((w.x / s).round() * s, (w.y / s).round() * s)
    }

    /// Snap to track ends when close (screen distance).
    pub(super) fn snap_point(&self, w: Vec2) -> Vec2 {
        let mut best = (10.0_f32, self.grid_point(w));
        if !self.settings.show.magnet {
            return best.1;
        }
        for p in &self.layout.parts {
            for e in self.layout.world_ends(p) {
                let d = self.cam.to_screen(e.pos).distance(self.cam.to_screen(w));
                if d < best.0 {
                    best = (d, e.pos);
                }
            }
        }
        best.1
    }

    // ------------------------------------------------------------------ canvas

    pub(super) fn decor_canvas(&mut self, ui: &mut Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        self.cam.viewport = resp.rect;
        let ctx = ui.ctx().clone();
        let pal = self.pal;
        if self.fit_pending && resp.rect.width() > 10.0 {
            let b = self.layout.table.bounds().union(self.layout.bounds()).expand(60.0);
            self.cam.fit(b, 30.0);
            self.fit_pending = false;
        }
        if let Some(hp) = ctx.pointer_hover_pos().filter(|_| resp.contains_pointer()) {
            let (scroll, zoom) = ctx.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
            if zoom != 1.0 {
                self.cam.zoom_at(hp, zoom as f64);
            } else if scroll != UVec2::ZERO {
                self.cam.pan(scroll);
            }
        }
        let hover = resp.hover_pos().filter(|_| !self.edit_ui.taking_picture());
        let world = hover.map(|p| self.cam.to_world(p));
        self.pointer_world = world;
        let tol = (8.0 / self.cam.scale).max(2.0);
        let hovered = world.and_then(|w| self.layout.pick_decor(w, tol));
        let shift = ctx.input(|i| i.modifiers.shift);
        let alt = ctx.input(|i| i.modifiers.alt);

        // ---- clicks
        if resp.double_clicked() && matches!(self.decor.tool, DecorTool::Polygon | DecorTool::Line | DecorTool::Curve) {
            self.finish_points();
        } else if resp.clicked()
            && let Some(w) = world
        {
            let layer = self.layout.current_layer;
            let draws = !matches!(
                self.decor.tool,
                DecorTool::Select | DecorTool::Calibrate | DecorTool::Cut | DecorTool::Trim | DecorTool::Join
            );
            let refused = draws && !self.layer_ready();
            match self.decor.tool {
                _ if refused => self.decor.pts.clear(),
                DecorTool::Cut | DecorTool::Trim | DecorTool::Join => self.rework_line(hovered, w),
                DecorTool::Select => {
                    self.decor.point = hover.and_then(|p| self.decor_handle_at(p)).filter(|h| !h.1).map(|h| h.0);
                    let on_corner = hovered.is_none() && hover.is_some_and(|p| self.turn_corner_at(p).is_some());
                    if self.decor.point.is_none() && !on_corner {
                        if shift || (self.settings.habits.click_adds && hovered.is_some()) {
                            self.choose_more(hovered, w, tol);
                        } else if hovered.is_some() || !self.settings.habits.keep_selection {
                            self.choose_decor(hovered);
                        }
                    }
                }
                DecorTool::Text => {
                    let size = (self.layout.table.size().x / 60.0).clamp(10.0, 60.0);
                    let id = self.edit(|l| {
                        l.add_decor(
                            Shape::Text { at: w, text: lang::tr!("Texte", "Text", "Text").into(), size, angle: 0.0 },
                            layer,
                        )
                    });
                    self.decor.sel = Some(id);
                    self.decor.focus_text = true;
                    self.drawn();
                }
                DecorTool::Dimension => {
                    let p = self.snap_point(w);
                    if let Some(a) = self.decor.pts.pop() {
                        if a.distance(p) > 1.0 {
                            let id = self.edit(|l| l.add_decor(Shape::Dimension { a, b: p }, layer));
                            self.decor.sel = Some(id);
                            self.drawn();
                        }
                    } else {
                        self.decor.pts.push(p);
                    }
                }
                DecorTool::Polygon | DecorTool::Line | DecorTool::Curve | DecorTool::Arc => {
                    let close_first = self.decor.tool == DecorTool::Polygon
                        && self.decor.pts.len() >= 3
                        && self.cam.to_screen(self.decor.pts[0]).distance(self.cam.to_screen(w)) < 10.0;
                    if close_first {
                        self.finish_points();
                    } else {
                        let p = self.snap_point(w);
                        self.decor.pts.push(p);
                        if self.decor.tool == DecorTool::Arc && self.decor.pts.len() == 3 {
                            // three points out of what was clicked: two ends and what lies between
                            match self.arc_points(&self.decor.pts, shift) {
                                Some(pts) => {
                                    self.decor.pts = pts;
                                    self.finish_points();
                                }
                                None => {
                                    self.decor.pts.pop();
                                }
                            }
                        }
                    }
                }
                DecorTool::Calibrate => {
                    if let Some((p1, _)) = self.backdrop.calib {
                        self.backdrop.calib = Some((p1, Some(w)));
                    } else {
                        self.backdrop.calib = Some((w, None));
                    }
                }
                DecorTool::Rect | DecorTool::Circle => {}
            }
        }

        // ---- drags: draw rectangles and circles, move items, or pan
        if resp.drag_started() {
            let press = ctx.input(|i| i.pointer.press_origin()).map(|p| self.cam.to_world(p));
            if let Some(p) = press {
                let on_item = self.layout.pick_decor(p, tol);
                let handle = self.decor_handle_at(self.cam.to_screen(p));
                let tool = self.decor.tool;
                let area = matches!(tool, DecorTool::Rect | DecorTool::Circle);
                self.decor.drag = Some(if area && self.layer_ready() {
                    super::DecorDrag::Create { start: self.grid_point(p) }
                } else if alt && self.layout.background.is_some() {
                    super::DecorDrag::Background { moved: false, last: p }
                } else if let Some((index, new)) = handle {
                    self.history.record(&self.layout);
                    if new && let Some(d) = self.decor.sel.and_then(|id| self.layout.decor_mut(id)) {
                        d.insert_point(index, p);
                    }
                    self.decor.point = Some(index);
                    super::DecorDrag::Handle { index }
                } else if self.turn_corner_at(self.cam.to_screen(p)).is_some() {
                    self.start_turn(self.cam.to_screen(p));
                    super::DecorDrag::Turn
                } else if tool == DecorTool::Select && on_item.is_some() {
                    if self.decor.sel != on_item {
                        self.decor.point = None;
                    }
                    if !on_item.is_some_and(|id| self.decor_chosen().contains(&id)) {
                        self.choose_decor(on_item);
                    }
                    // everything chosen follows the first item, whichever is under the pointer
                    let corner =
                        self.decor.sel.and_then(|id| self.layout.decor_mut(id)).map_or(p, |d| d.shape.bounds().min);
                    super::DecorDrag::Move { moved: false, grab: p - corner }
                } else {
                    super::DecorDrag::Pan
                });
            }
        }
        if resp.dragged() {
            let delta = resp.drag_delta();
            // follow the pointer from where it was pressed, so nothing is lost to the drag threshold
            let step = |last: &mut Vec2| {
                let now = world.unwrap_or(*last);
                let d = now - *last;
                *last = now;
                d
            };
            let place = world.map(|w| match self.decor.drag {
                Some(super::DecorDrag::Move { grab, .. }) => self.grid_point(w - grab),
                Some(super::DecorDrag::Handle { .. }) => self.snap_point(w),
                _ => w,
            });
            match &mut self.decor.drag {
                Some(super::DecorDrag::Handle { index }) => {
                    if let (Some(p), Some(d)) = (place, self.decor.sel.and_then(|id| self.layout.decor_mut(id))) {
                        d.move_handle(*index, p);
                        self.rev += 1;
                    }
                }
                Some(super::DecorDrag::Pan) => self.cam.pan(delta),
                Some(super::DecorDrag::Turn) => {
                    if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
                        self.turn_to(p, shift);
                    }
                }
                Some(super::DecorDrag::Move { moved, .. }) => {
                    if !*moved {
                        self.history.record(&self.layout);
                        *moved = true;
                    }
                    if let Some(id) = self.decor.sel
                        && let Some(x) = self.layout.decor_mut(id)
                        && let Some(p) = place
                    {
                        let d = p - x.shape.bounds().min;
                        let (parts, items) = (self.selection.clone(), self.decor_chosen());
                        self.layout.move_all(&parts, &items, geom::Pose::new(d, 0.0));
                        self.rev += 1;
                    }
                }
                Some(super::DecorDrag::Background { moved, last }) => {
                    let d = step(last);
                    if !*moved {
                        self.history.record(&self.layout);
                        *moved = true;
                    }
                    if let Some(bg) = &mut self.layout.background {
                        bg.origin = bg.origin + d;
                        self.rev += 1;
                    }
                }
                _ => {}
            }
        }
        let creating = match self.decor.drag {
            Some(super::DecorDrag::Create { start }) => world.map(|w| self.new_area(start, self.grid_point(w), shift)),
            _ => None,
        };
        if resp.drag_stopped() {
            if let (Some(super::DecorDrag::Create { .. }), Some(Some(shape))) = (self.decor.drag, creating.clone()) {
                let layer = self.layout.current_layer;
                let style = Style { join: Join::Straight, ..self.decor.style };
                let id = self.edit(|l| l.add_styled(shape, layer, style));
                self.decor.sel = Some(id);
                self.drawn();
            }
            self.decor.drag = None;
            self.turn = None;
        }

        // ---- drawing
        painter.rect_filled(resp.rect, 0.0, pal.canvas);
        self.draw_backdrop(&painter);
        self.draw_decor_under(&painter, &ctx);
        self.draw_clearance(&painter);
        for i in self.draw_order() {
            let p = &self.layout.parts[i];
            if !self.layout.layer_visible(p.layer) {
                continue;
            }
            let halo = self.selection.contains(&p.id).then(|| pal.accent.gamma_multiply(0.45));
            self.draw_track(&painter, p, &PartLook { halo, alpha: 0.55, ..PartLook::NORMAL });
        }
        self.draw_decor_over(&painter);
        self.draw_names(&painter);
        self.draw_clashes(&painter);
        // selection and hover outlines
        let more = self.decor.more.iter().map(|id| (Some(*id), true));
        for (id, strong) in [(hovered, false), (self.decor.sel, true)].into_iter().chain(more) {
            let Some(d) = id.and_then(|id| self.layout.decor.iter().find(|d| d.id == id)) else { continue };
            let b = d.drawn().bounds();
            let r = Rect::from_two_pos(self.cam.to_screen(b.min), self.cam.to_screen(b.max)).expand(4.0);
            painter.rect_stroke(
                r,
                4.0,
                Stroke::new(if strong { 2.0 } else { 1.0 }, pal.accent.gamma_multiply(if strong { 1.0 } else { 0.6 })),
                StrokeKind::Outside,
            );
        }
        self.draw_handles(&painter);
        // the shape being drawn
        if let Some(Some(shape)) = &creating {
            self.draw_shape(&painter, shape, 0.7);
            let b = shape.bounds();
            let text = match shape {
                Shape::Circle { radius, .. } => format!("Ø {}", cm(radius * 2.0)),
                _ => format!("{} × {}", cm(b.size().x), cm(b.size().y)),
            };
            if let Some(h) = hover {
                self.tag(&painter, h + UVec2::new(16.0, 16.0), &text);
            }
        }
        if let Some(w) = world {
            let accent = Stroke::new(2.0, pal.accent);
            match self.decor.tool {
                DecorTool::Polygon | DecorTool::Line | DecorTool::Curve | DecorTool::Arc
                    if !self.decor.pts.is_empty() =>
                {
                    let mut pts = self.decor.pts.clone();
                    let next = self.snap_point(w);
                    pts.push(next);
                    if self.decor.tool == DecorTool::Arc && pts.len() == 3 {
                        pts = self.arc_points(&pts, shift).unwrap_or_default();
                    }
                    let line = match self.decor.tool {
                        DecorTool::Curve => model::decor::smooth(&pts, false),
                        DecorTool::Arc if pts.len() == 3 => model::decor::arc_through(pts[0], pts[1], pts[2]),
                        _ => pts,
                    };
                    painter.add(EShape::line(line.iter().map(|p| self.cam.to_screen(*p)).collect(), accent));
                    for p in &self.decor.pts {
                        painter.circle_filled(self.cam.to_screen(*p), 4.0, pal.accent);
                    }
                }
                DecorTool::Dimension => {
                    let p = self.snap_point(w);
                    painter.circle_stroke(self.cam.to_screen(p), 6.0, accent);
                    if let Some(a) = self.decor.pts.first() {
                        self.draw_shape(&painter, &Shape::Dimension { a: *a, b: p }, 0.8);
                    }
                }
                DecorTool::Calibrate => {
                    if let Some((p1, p2)) = self.backdrop.calib {
                        let end = p2.unwrap_or(w);
                        painter.line_segment(
                            [self.cam.to_screen(p1), self.cam.to_screen(end)],
                            Stroke::new(2.0, pal.warn),
                        );
                        painter.circle_filled(self.cam.to_screen(p1), 5.0, pal.warn);
                        painter.circle_filled(self.cam.to_screen(end), 5.0, pal.warn);
                    }
                }
                _ => {}
            }
        }
        if self.decor.tool == DecorTool::Select && hovered.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        let free = self.decor.drag.is_none() && hover.is_some_and(|p| self.decor_handle_at(p).is_none());
        self.draw_turning(&painter, free);
        self.calibration_popup(&ctx);
    }

    pub(super) fn tag(&self, painter: &egui::Painter, at: Pos2, text: &str) {
        let pal = self.pal;
        let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.0), pal.text);
        let r = Rect::from_min_size(at, g.size()).expand2(UVec2::new(8.0, 5.0));
        painter.rect(r, 6.0, pal.card, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        painter.galley(r.min + UVec2::new(8.0, 5.0), g, pal.text);
    }

    /// A rectangle or circle from a drag.
    fn new_area(&self, start: Vec2, end: Vec2, square: bool) -> Option<Shape> {
        let preset = self.decor.preset;
        match self.decor.tool {
            DecorTool::Rect => {
                let mut d = end - start;
                if square {
                    let m = d.x.abs().max(d.y.abs());
                    d = Vec2::new(m * d.x.signum(), m * d.y.signum());
                }
                (d.x.abs() > 2.0 && d.y.abs() > 2.0).then(|| Shape::Rect {
                    center: start + d * 0.5,
                    w: d.x.abs(),
                    h: d.y.abs(),
                    angle: 0.0,
                    preset,
                    label: String::new(),
                })
            }
            DecorTool::Circle => {
                let r = start.distance(end);
                (r > 2.0).then(|| Shape::Circle { center: start, radius: r, preset, label: String::new() })
            }
            _ => None,
        }
    }

    /// Ask the real distance between the two calibration points.
    fn calibration_popup(&mut self, ctx: &egui::Context) {
        let Some((p1, Some(p2))) = self.backdrop.calib else { return };
        let pal = self.pal;
        let at = self.cam.to_screen(p2) + UVec2::new(14.0, 10.0);
        let mut done = None;
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("calibration")).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(pal.card).show(ui, |ui| {
                ui.label(bold(lang::tr!(
                    "Distance réelle entre ces deux points",
                    "Real distance between these two points",
                    "Wirklicher Abstand zwischen diesen beiden Punkten"
                )));
                ui.horizontal(|ui| {
                    ui.add(crate::library::len_field(&mut self.backdrop.calib_mm, 1.0..=100_000.0));
                    if ui.button("OK").clicked() {
                        done = Some(self.backdrop.calib_mm);
                    }
                    if ui.button(lang::tr!("Annuler", "Cancel", "Abbrechen")).clicked() {
                        cancel = true;
                    }
                });
                ui.label(
                    RichText::new(lang::trf!(
                        "Sur l'image : {}",
                        "On the picture: {}",
                        "Auf dem Bild: {0}",
                        cm(p1.distance(p2))
                    ))
                    .small()
                    .color(pal.text_weak),
                );
            });
        });
        if let Some(real) = done {
            self.edit(|l| {
                if let Some(bg) = &mut l.background {
                    bg.calibrate(p1, p2, real);
                }
            });
            self.set_decor_tool(DecorTool::Select);
            self.notify(
                lang::tr!(
                    "Image de fond mise à l'échelle",
                    "Background picture scaled",
                    "Maßstab des Hintergrundbildes festgelegt"
                ),
                ToastKind::Success,
            );
        } else if cancel {
            self.backdrop.calib = None;
        }
    }

    pub(super) fn decor_status(&self) -> String {
        if let (DecorTool::Arc, Some(by)) = (self.decor.tool, self.decor.arc_by) {
            return super::keys(by.hint(self.decor.pts.len()));
        }
        self.decor.tool.hint().to_owned()
    }
}

fn image_dialog() -> Option<String> {
    let p = rfd::FileDialog::new()
        .add_filter(lang::tr!("Image", "Picture", "Bild"), &["png", "jpg", "jpeg"])
        .pick_file()?;
    Some(p.to_string_lossy().into_owned())
}

/// Load a PNG/JPEG file as a texture.
fn load_texture(ctx: &egui::Context, path: &str) -> Option<(egui::TextureHandle, [usize; 2])> {
    let img = image::open(path).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some((ctx.load_texture(format!("bg:{path}"), color, egui::TextureOptions::LINEAR), size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangulates_a_concave_polygon() {
        // an L shape
        let pts: Vec<Pos2> = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0), (10.0, 20.0), (0.0, 20.0)]
            .iter()
            .map(|&(x, y)| Pos2::new(x, y))
            .collect();
        let tris = triangulate(&pts);
        assert_eq!(tris.len(), 4);
        let area: f32 = tris
            .iter()
            .map(|t| {
                let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
                ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
            })
            .sum();
        assert!((area - 300.0).abs() < 1e-3);
    }
}
