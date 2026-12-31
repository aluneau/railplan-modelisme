//! What is shown on the plan (names, sleepers, tunnels, clearances), and work on single pieces of
//! track: single curves, cutting, lining up, look. Printing and going back to the saved file too.

use super::{Mode, RailApp, ToastKind, bold, keys, plural};
use crate::library::{Named, fr, small_field};
use crate::render::{self, PartLook};
use egui::{Align2, Color32, FontId, Rect, RichText, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use geom::Vec2;
use model::clearance::{Car, Envelope};
use model::pieces::{Curve, along_end};
use model::{EndRef, Layout, PartId};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Names {
    #[default]
    None,
    Article,
    Length,
    /// The number of each piece, the one it can be found by.
    Number,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum Tunnels {
    #[default]
    Faded,
    Plain,
    Hidden,
}

/// What the user wants to see.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Show {
    pub names: Names,
    /// Size of the names (points).
    pub name_size: f32,
    pub ties: bool,
    pub ends: bool,
    pub scenery: bool,
    pub tunnels: Tunnels,
    /// The room a long car needs.
    pub clearance: bool,
    /// Track moved near a free end jumps to it.
    pub magnet: bool,
    /// Length and width of that car when typed (mm); the usual coach otherwise.
    pub car: Option<(f64, f64)>,
}

impl Default for Show {
    fn default() -> Self {
        Show {
            names: Names::None,
            name_size: 11.0,
            ties: true,
            ends: true,
            scenery: true,
            tunnels: Tunnels::Faded,
            clearance: false,
            magnet: true,
            car: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveBy {
    Center,
    Chord,
    Tangent,
}

impl CurveBy {
    pub fn all() -> [(CurveBy, &'static str, &'static str); 3] {
        [
            (
                CurveBy::Center,
                lang::tr!("Par le centre", "By its centre", "Über den Mittelpunkt"),
                lang::tr!(
                    "Le centre, le départ, puis jusqu'où tourner",
                    "The centre, the start, then how far to turn",
                    "Mittelpunkt, Anfang, dann wie weit der Bogen geht"
                ),
            ),
            (
                CurveBy::Chord,
                lang::tr!("Par la corde", "By its chord", "Über die Sehne"),
                lang::tr!(
                    "Les deux bouts, puis le bombement",
                    "Both ends, then the bulge",
                    "Beide Enden, dann die Wölbung"
                ),
            ),
            (
                CurveBy::Tangent,
                lang::tr!("Par la tangente", "By its tangent", "Über die Tangente"),
                lang::tr!(
                    "Le départ, la direction, puis l'arrivée",
                    "The start, the direction, then the end",
                    "Anfang, Richtung, dann Ende"
                ),
            ),
        ]
    }

    /// The curve out of its three clicks.
    pub(super) fn curve(self, a: Vec2, b: Vec2, c: Vec2, round: bool) -> Option<Curve> {
        match self {
            CurveBy::Center => Curve::from_center(a, b, c, round),
            CurveBy::Chord => Curve::from_chord(a, b, c, round),
            CurveBy::Tangent => Curve::from_tangent(a, b - a, c, round),
        }
    }

    pub(super) fn hint(self, clicked: usize) -> &'static str {
        match (self, clicked) {
            (CurveBy::Center, 0) => {
                lang::tr!(
                    "Courbe : cliquez le centre · Échap : terminer",
                    "Curve: click the centre · Esc: finish",
                    "Bogen: Mittelpunkt anklicken · Esc: fertig"
                )
            }
            (CurveBy::Center, 1) => lang::tr!(
                "Cliquez le départ de la courbe : il donne le rayon",
                "Click the start of the curve: it gives the radius",
                "Anfang des Bogens anklicken: Er bestimmt den Radius"
            ),
            (CurveBy::Center, _) => lang::tr!(
                "Cliquez jusqu'où tourner · ⇧ : rayon au centimètre, angle à 5°",
                "Click how far to turn · ⇧: radius to the centimetre, angle to 5°",
                "Klicken, wie weit der Bogen geht · ⇧: Radius auf den Zentimeter, Winkel auf 5°"
            ),
            (CurveBy::Chord, 0) => {
                lang::tr!(
                    "Courbe : cliquez un bout · Échap : terminer",
                    "Curve: click one end · Esc: finish",
                    "Bogen: ein Ende anklicken · Esc: fertig"
                )
            }
            (CurveBy::Chord, 1) => {
                lang::tr!("Cliquez l'autre bout", "Click the other end", "Das andere Ende anklicken")
            }
            (CurveBy::Chord, _) => lang::tr!(
                "Écartez la souris pour bomber la courbe, puis cliquez · ⇧ : rayon au centimètre",
                "Move the mouse away to bulge the curve, then click · ⇧: radius to the centimetre",
                "Maus wegbewegen, um den Bogen zu wölben, dann klicken · ⇧: Radius auf den Zentimeter"
            ),
            (CurveBy::Tangent, 0) => {
                lang::tr!(
                    "Courbe : cliquez le départ, ou un point orange pour le prolonger · Échap : terminer",
                    "Curve: click the start, or an orange dot to carry it on · Esc: finish",
                    "Bogen: Anfang anklicken, oder einen orangen Punkt zum Weiterbauen · Esc: fertig"
                )
            }
            (CurveBy::Tangent, 1) => {
                lang::tr!(
                    "Cliquez dans la direction du départ",
                    "Click in the direction of the start",
                    "In die Anfangsrichtung klicken"
                )
            }
            (CurveBy::Tangent, _) => lang::tr!(
                "Cliquez l'arrivée · ⇧ : rayon au centimètre, angle à 5°",
                "Click the end · ⇧: radius to the centimetre, angle to 5°",
                "Ende anklicken · ⇧: Radius auf den Zentimeter, Winkel auf 5°"
            ),
        }
    }
}

#[derive(Default)]
pub struct Arrange {
    /// The curve tool, and what was clicked so far.
    pub curve: Option<(CurveBy, Vec<Vec2>)>,
    /// Waiting for a click on what to line the selection up with.
    pub align: bool,
    /// Name being moved, and from the pointer to it.
    drag: Option<(PartId, Vec2)>,
    /// Names as drawn last: what the pointer can take.
    names: Vec<(PartId, Rect)>,
    envelope: Option<(u64, Car, Arc<Envelope>)>,
    pub print: bool,
}

impl Arrange {
    pub fn busy(&self) -> bool {
        self.curve.is_some() || self.align
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

impl RailApp {
    // ------------------------------------------------------------------ view menu

    pub(super) fn show_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(290.0);
        let show = &mut self.settings.show;
        ui.label(bold(lang::tr!("Nom des pièces", "Names of the pieces", "Beschriftung der Teile")));
        ui.horizontal(|ui| {
            for (n, label) in [
                (Names::None, lang::tr!("Aucun", "None", "Keine")),
                (Names::Article, lang::tr!("Référence", "Article", "Artikelnummer")),
                (Names::Length, lang::tr!("Référence et longueur", "Article and length", "Artikelnummer und Länge")),
                (Names::Number, lang::tr!("Numéro", "Number", "Nummer")),
            ] {
                ui.selectable_value(&mut show.names, n, label);
            }
        });
        if show.names != Names::None {
            ui.add(
                egui::Slider::new(&mut show.name_size, 8.0..=20.0)
                    .text(lang::tr!("Taille", "Size", "Größe"))
                    .show_value(false),
            );
            ui.label(
                RichText::new(lang::tr!(
                    "Glissez un nom pour le déplacer.",
                    "Drag a name to move it.",
                    "Beschriftung ziehen, um sie zu verschieben."
                ))
                .small()
                .color(self.pal.text_weak),
            );
        }
        ui.separator();
        ui.checkbox(&mut show.ties, lang::tr!("Traverses", "Sleepers", "Schwellen"));
        ui.checkbox(&mut show.ends, lang::tr!("Extrémités libres", "Free ends", "Freie Enden"));
        ui.checkbox(&mut show.scenery, lang::tr!("Décor", "Scenery", "Landschaft"));
        ui.horizontal(|ui| {
            ui.label(lang::tr!("Voies en tunnel", "Track in tunnels", "Gleise im Tunnel"));
            for (t, label) in [
                (Tunnels::Faded, lang::tr!("estompées", "faded", "blass")),
                (Tunnels::Plain, lang::tr!("normales", "shown", "normal")),
                (Tunnels::Hidden, lang::tr!("cachées", "hidden", "ausgeblendet")),
            ] {
                ui.selectable_value(&mut show.tunnels, t, label);
            }
        });
        ui.separator();
        ui.checkbox(&mut show.clearance, lang::tr!("Gabarit des véhicules", "Clearances", "Lichtraum")).on_hover_text(
            lang::tr!(
                "La place que prend une longue voiture ; en rouge, là où deux voies sont trop proches",
                "The room a long coach takes; in red, where two tracks are too close",
                "Der Platz, den ein langer Wagen braucht; rot, wo zwei Gleise zu nah beieinander liegen"
            ),
        );
        if show.clearance {
            let usual = Car::coach(self.layout.main_scale().map_or(87.0, |s| catalog::scale_ratio(&s)));
            let mut car = show.car.unwrap_or((usual.length, usual.width));
            let was = car;
            ui.horizontal(|ui| {
                ui.label(lang::tr!("Voiture", "Coach", "Wagen"));
                ui.add(small_field(&mut car.0, 40.0..=1500.0)).on_hover_text(lang::tr!("Longueur", "Length", "Länge"));
                ui.label("×");
                ui.add(small_field(&mut car.1, 5.0..=200.0)).on_hover_text(lang::tr!("Largeur", "Width", "Breite"));
                if show.car.is_some()
                    && ui.small_button(lang::tr!("Voiture type", "Usual coach", "Üblicher Wagen")).clicked()
                {
                    show.car = None;
                }
            });
            if car != was {
                show.car = Some(car);
            }
        }
        ui.separator();
        ui.checkbox(
            &mut show.magnet,
            lang::tr!("Aimanter les voies et les tracés", "Snap tracks and lines", "Gleise und Linien einrasten"),
        )
        .on_hover_text(lang::tr!(
            "Ce qu'on approche d'une extrémité s'y raccorde tout seul",
            "What comes near an end joins it by itself",
            "Was einem Ende nahe kommt, verbindet sich von selbst"
        ));
    }

    // ------------------------------------------------------------------ names of the pieces

    /// The names, over the track.
    pub(super) fn draw_names(&mut self, painter: &egui::Painter) {
        self.arrange.names.clear();
        let show = self.settings.show;
        if show.names == Names::None {
            return;
        }
        let pal = self.pal;
        // those placed by hand first
        let (by_hand, usual): (Vec<_>, Vec<_>) = self.layout.parts.iter().partition(|p| p.label.is_some());
        for p in by_hand.into_iter().chain(usual) {
            if !self.layout.layer_visible(p.layer) {
                continue;
            }
            let def = self.layout.def_of(p);
            let long = model::units::small(def.length());
            let text = match show.names {
                Names::Number => format!("{}", p.id),
                Names::Length if !def.article.is_empty() => format!("{} · {long}", def.article),
                _ if def.article.is_empty() => long,
                _ => def.article.clone(),
            };
            // too far away to be read: only those that were placed by hand
            if self.cam.len(def.length()) < 24.0 && p.label.is_none() {
                continue;
            }
            let Some(at) = self.layout.label_pos(p) else { continue };
            let c = self.cam.to_screen(at);
            let g = painter.layout_no_wrap(text, FontId::proportional(show.name_size), pal.text);
            let r = Rect::from_center_size(c, g.size()).expand2(UVec2::new(4.0, 1.0));
            // no name over another: the missing ones come out when zooming in
            if p.label.is_none() && self.arrange.names.iter().any(|(_, o)| o.intersects(r)) {
                continue;
            }
            if let Some(by) = p.label.filter(|l| self.cam.len(l.length()) > 24.0) {
                painter.line_segment([c, self.cam.to_screen(at - by)], Stroke::new(1.0, pal.text_weak));
            }
            painter.rect_filled(r, 4.0, pal.card.gamma_multiply(0.88));
            painter.galley(r.min + UVec2::new(4.0, 1.0), g, pal.text);
            self.arrange.names.push((p.id, r));
        }
    }

    /// Moving a name with the mouse. True when it took the pointer.
    pub(super) fn names_input(&mut self, resp: &egui::Response, ctx: &egui::Context) -> bool {
        let pos = ctx.input(|i| i.pointer.latest_pos());
        if resp.drag_started()
            && let Some(p) = ctx.input(|i| i.pointer.press_origin())
            && let Some(&(id, r)) = self.arrange.names.iter().rev().find(|(_, r)| r.contains(p))
        {
            self.history.record(&self.layout);
            self.arrange.drag = Some((id, self.cam.to_world(r.center()) - self.cam.to_world(p)));
        }
        let Some((id, grab)) = self.arrange.drag else {
            if resp.hover_pos().is_some_and(|p| self.arrange.names.iter().any(|(_, r)| r.contains(p))) {
                ctx.set_cursor_icon(egui::CursorIcon::Grab);
            }
            return false;
        };
        if let Some(w) = pos.map(|p| self.cam.to_world(p) + grab)
            && let Some(p) = self.layout.parts.iter_mut().find(|p| p.id == id)
        {
            let now = p.label.take();
            let home = self.layout.part(id).and_then(|p| self.layout.label_pos(p));
            let by = home.map(|h| w - h).or(now);
            // dropped back home, it is in its usual place again
            let by = by.filter(|b| self.cam.len(b.length()) > 5.0);
            self.layout.parts.iter_mut().filter(|p| p.id == id).for_each(|p| p.label = by);
            self.rev += 1;
        }
        if resp.drag_stopped() || !ctx.input(|i| i.pointer.any_down()) {
            self.arrange.drag = None;
        }
        true
    }

    // ------------------------------------------------------------------ clearances

    /// What a long car sweeps, under the track.
    pub(super) fn draw_clearance(&mut self, painter: &egui::Painter) {
        if !self.settings.show.clearance || self.layout.parts.is_empty() {
            return;
        }
        let usual = Car::coach(self.layout.main_scale().map_or(87.0, |s| catalog::scale_ratio(&s)));
        let car = self.settings.show.car.map_or(usual, |(length, width)| Car { length, width });
        let fresh = self.arrange.envelope.as_ref().is_some_and(|(r, c, _)| *r == self.rev && *c == car);
        if !fresh {
            let heights = self.elevations().clone();
            let net = self.network().clone();
            let e = model::clearance::envelope(&self.layout, &net, &heights, &car);
            self.arrange.envelope = Some((self.rev, car, Arc::new(e)));
        }
        let e = self.arrange.envelope.as_ref().unwrap().2.clone();
        // an opaque tint: the outlines overlap without getting darker
        let [r, g, b, _] = self.pal.accent.to_array();
        let [x, y, z, _] = self.pal.canvas.to_array();
        let mix = |a: u8, b: u8| ((u16::from(a) + 3 * u16::from(b)) / 4) as u8;
        let tint = Color32::from_rgb(mix(r, x), mix(g, y), mix(b, z));
        for q in &e.outlines {
            let pts = q.iter().map(|p| self.cam.to_screen(*p)).collect();
            painter.add(egui::Shape::convex_polygon(pts, tint, Stroke::NONE));
        }
    }

    /// Where two tracks are too close, over the track.
    pub(super) fn draw_clashes(&self, painter: &egui::Painter) {
        if !self.settings.show.clearance {
            return;
        }
        let Some((_, _, e)) = &self.arrange.envelope else { return };
        for c in &e.clashes {
            let at = self.cam.to_screen(*c);
            painter.circle(at, 13.0, self.pal.error.gamma_multiply(0.25), Stroke::new(2.5, self.pal.error));
            painter.text(at, Align2::CENTER_CENTER, "!", FontId::proportional(16.0), self.pal.error);
        }
    }

    // ------------------------------------------------------------------ single curves

    pub(super) fn curve_button(&mut self, ui: &mut Ui) {
        let on = self.arrange.curve.as_ref().map(|c| c.0);
        ui.menu_button(lang::tr!("Courbe libre ▾", "Single curve ▾", "Freier Bogen ▾"), |ui| {
            ui.set_min_width(290.0);
            for (by, label, tip) in CurveBy::all() {
                let text = super::two_tone(&format!("{label}\n"), tip, &self.pal);
                if ui.add(egui::Button::selectable(on == Some(by), text)).clicked() {
                    self.start_curve(by);
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(lang::tr!(
            "Une courbe du rayon voulu, posée n'importe où",
            "A curve of the radius you want, laid anywhere",
            "Ein Bogen mit beliebigem Radius, frei verlegt"
        ));
    }

    pub(super) fn start_curve(&mut self, by: CurveBy) {
        self.flex.on = false;
        self.flex.from = None;
        self.view3d.on = false;
        self.arrange.align = false;
        self.build.active_end = None;
        self.arrange.curve = Some((by, Vec::new()));
    }

    /// The point meant by the pointer: a free end when near one.
    fn curve_point(&self, over: Option<EndRef>, w: Vec2) -> Vec2 {
        match over.filter(|_| self.settings.show.magnet).and_then(|e| along_end(&self.layout, e)) {
            Some((p, _)) => p,
            None => self.grid_point(w),
        }
    }

    fn curve_now(&self, over: Option<EndRef>, w: Vec2, round: bool) -> Option<Curve> {
        let (by, pts) = self.arrange.curve.as_ref()?;
        let &[a, b] = &pts[..] else { return None };
        let c = self.curve_point(over, w);
        by.curve(a, b, c, round)
    }

    pub(super) fn curve_click(&mut self, over: Option<EndRef>, w: Vec2, round: bool) {
        let p = self.curve_point(over, w);
        let onto = over.and_then(|e| along_end(&self.layout, e));
        let curve = self.curve_now(over, w, round);
        let Some((by, pts)) = &mut self.arrange.curve else { return };
        if pts.len() < 2 {
            if pts.last().is_some_and(|q| q.distance(p) < 1.0) {
                return;
            }
            pts.push(p);
            // from a free end the direction is known
            if let (CurveBy::Tangent, 1, Some((p, d))) = (*by, pts.len(), onto) {
                pts.push(p + d * 100.0);
            }
            return;
        }
        let Some(curve) = curve else {
            self.notify(
                lang::tr!(
                    "Cette courbe est impossible : cliquez ailleurs",
                    "This curve is impossible: click somewhere else",
                    "Dieser Bogen ist nicht möglich: Klicken Sie woandershin"
                ),
                ToastKind::Info,
            );
            return;
        };
        if !self.layer_ready() {
            return;
        }
        pts_clear(&mut self.arrange);
        let scale = self.current_scale();
        let (def, place) = curve.part(&scale);
        let id = self.edit(|l| l.add_part(&Arc::new(def), place));
        self.selection = vec![id];
    }

    pub(super) fn curve_hint(&self) -> Option<&'static str> {
        if self.arrange.align {
            return Some(lang::tr!(
                "Cliquez une voie, un trait du décor ou un bord de table auquel s'aligner · Échap : annuler",
                "Click a track, a line of the scenery or a table edge to align with · Esc: cancel",
                "Gleis, Linie der Landschaft oder Plattenkante anklicken, an der ausgerichtet wird · Esc: \
                 abbrechen"
            ));
        }
        self.arrange.curve.as_ref().map(|(by, pts)| by.hint(pts.len()))
    }

    /// Escape: forget the points, then put the tool away. False when there was nothing to stop.
    pub(super) fn stop_arranging(&mut self) -> bool {
        let busy = self.arrange.busy();
        self.arrange.align = false;
        match &mut self.arrange.curve {
            Some((_, pts)) if !pts.is_empty() => pts.clear(),
            c => *c = None,
        }
        busy
    }

    pub(super) fn draw_arranging(
        &mut self,
        painter: &egui::Painter,
        over: Option<EndRef>,
        world: Option<Vec2>,
        round: bool,
    ) {
        let Some(w) = world else { return };
        let pal = self.pal;
        let line = Stroke::new(1.5, pal.accent);
        let at = |p: Vec2| self.cam.to_screen(p);
        if self.arrange.align {
            if let Some(turn) = self.align_turn(w) {
                let dir = self.layout.direction_at(w, self.reach(), &self.selection).unwrap_or(0.0);
                let u = Vec2::from_angle(dir) * (60.0 / self.cam.scale);
                painter.line_segment([at(w - u), at(w + u)], Stroke::new(2.5, pal.accent));
                self.tag(
                    painter,
                    at(w) + UVec2::splat(16.0),
                    &lang::trf!("Pivoter de {}°", "Turn by {}°", "Um {0}° drehen", fr(turn.to_degrees(), 1)),
                );
            }
            return;
        }
        let Some((by, pts)) = &self.arrange.curve else { return };
        let now = self.curve_point(over, w);
        painter.circle_stroke(at(now), 5.0, line);
        for p in pts {
            painter.circle_filled(at(*p), 4.0, pal.accent);
        }
        match (by, &pts[..]) {
            (_, []) => {}
            (CurveBy::Center, [c]) => {
                painter.line_segment([at(*c), at(now)], line);
                painter.circle_stroke(
                    at(*c),
                    self.cam.len(c.distance(now)),
                    Stroke::new(1.0, pal.accent.gamma_multiply(0.4)),
                );
                let text = lang::trf!("Rayon {}", "Radius {}", "Radius {0}", model::units::small(c.distance(now)));
                self.tag(painter, at(now) + UVec2::splat(16.0), &text);
            }
            (_, [a]) => {
                painter.line_segment([at(*a), at(now)], line);
            }
            (_, [a, b, ..]) => {
                painter.line_segment([at(*a), at(*b)], Stroke::new(1.0, pal.accent.gamma_multiply(0.5)));
                let Some(curve) = self.curve_now(over, w, round) else { return };
                let scale = self.layout.main_scale().unwrap_or_else(|| "HO".into());
                let (def, place) = curve.part(&scale);
                let look = PartLook { halo: Some(pal.accent.gamma_multiply(0.3)), alpha: 0.6, ..PartLook::NORMAL };
                render::draw_part(painter, &self.cam, &def, &place, &look, &pal);
                let long = model::units::small(def.length());
                let text = match curve.size() {
                    Some((r, a)) => {
                        lang::trf!(
                            "Rayon {} · {}° · {long}",
                            "Radius {} · {}° · {long}",
                            "Radius {0} · {1}° · {long}",
                            model::units::small(r),
                            fr(a.to_degrees(), 1)
                        )
                    }
                    None => lang::trf!("Droite · {long}", "Straight · {long}", "Gerade · {long}"),
                };
                self.tag(painter, at(now) + UVec2::splat(16.0), &text);
            }
        }
    }

    // ------------------------------------------------------------------ lining up, cutting

    fn reach(&self) -> f64 {
        (16.0 / self.cam.scale).max(8.0)
    }

    pub(super) fn start_align(&mut self) {
        self.stop_arranging();
        self.view3d.on = false;
        self.arrange.align = true;
    }

    fn align_turn(&self, w: Vec2) -> Option<f64> {
        let dir = self.layout.direction_at(w, self.reach(), &self.selection)?;
        self.layout.turn_to(*self.selection.first()?, dir)
    }

    pub(super) fn align_click(&mut self, w: Vec2) {
        match self.align_turn(w) {
            Some(a) => {
                self.arrange.align = false;
                if a.abs() > 1e-9 {
                    self.rotate_selection(a);
                }
                self.notify(lang::tr!("Aligné ✔", "Aligned ✔", "Ausgerichtet ✔"), ToastKind::Success);
            }
            None => self.notify(
                lang::tr!(
                    "Cliquez sur une voie, un trait ou un bord de table",
                    "Click a track, a line or a table edge",
                    "Klicken Sie ein Gleis, eine Linie oder eine Plattenkante an"
                ),
                ToastKind::Info,
            ),
        }
    }

    pub(super) fn cut_here(&mut self, id: PartId, at: Vec2) {
        // tried on a copy first: a refusal must leave no undo step
        let mut l = self.layout.clone();
        match l.cut_part(id, at) {
            Ok(_) => {
                self.edit(|now| *now = l);
                self.selection.clear();
                self.build.last_attach = None;
                self.notify(
                    lang::tr!("Voie coupée en deux", "Track cut in two", "Gleis in zwei Stücke getrennt"),
                    ToastKind::Success,
                );
            }
            Err(e) => self.notify(e, ToastKind::Info),
        }
    }

    // ------------------------------------------------------------------ look of the track

    pub(super) fn look_section(&mut self, ui: &mut Ui, id: PartId) {
        let Some(p) = self.layout.part(id) else { return };
        let gauge = catalog::gauge_mm(&self.layout.def_of(p).scale);
        let was = p.look;
        let mut look = was;
        egui::CollapsingHeader::new(lang::tr!("Apparence de la voie", "Look of the track", "Aussehen der Gleise"))
            .id_salt("look")
            .show(ui, |ui| {
                let mut ties = !look.no_ties;
                ui.checkbox(&mut ties, lang::tr!("Traverses", "Sleepers", "Schwellen")).on_hover_text(lang::tr!(
                    "Sans traverses : une voie noyée dans une rue ou un dépôt",
                    "No sleepers: track sunk in a street or a depot",
                    "Ohne Schwellen: Gleis in einer Straße oder im Betriebswerk"
                ));
                look.no_ties = !ties;
                ui.horizontal(|ui| {
                    let mut bed = look.bed != Some(0.0);
                    ui.checkbox(&mut bed, lang::tr!("Ballast", "Ballast", "Schotter"));
                    if bed != (look.bed != Some(0.0)) {
                        look.bed = if bed { None } else { Some(0.0) };
                    }
                    if bed {
                        let mut w = look.bed_width(gauge);
                        if ui
                            .add(small_field(&mut w, gauge..=gauge * 12.0))
                            .on_hover_text(lang::tr!("Largeur", "Width", "Breite"))
                            .changed()
                        {
                            look.bed = Some(w);
                        }
                        if look.bed.is_some() && ui.small_button(lang::tr!("Normal", "Normal", "Normal")).clicked() {
                            look.bed = None;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(lang::tr!("Trait des rails", "Rails drawn", "Schienenstärke"));
                    for (w, label) in [
                        (0, lang::tr!("fin", "thin", "dünn")),
                        (1, lang::tr!("moyen", "medium", "mittel")),
                        (2, lang::tr!("épais", "thick", "dick")),
                    ] {
                        ui.selectable_value(&mut look.weight, w, label);
                    }
                });
            });
        if look != was {
            let ids = self.selection.clone();
            // only what was changed, so that the other pieces keep the rest of theirs
            self.edit_field(ui.ctx(), "look", |l| {
                l.set_look(&ids, |x| {
                    if look.no_ties != was.no_ties {
                        x.no_ties = look.no_ties;
                    }
                    if look.bed != was.bed {
                        x.bed = look.bed;
                    }
                    if look.weight != was.weight {
                        x.weight = look.weight;
                    }
                });
            });
        }
    }

    // ------------------------------------------------------------------ saved file, libraries

    /// Go back to the file as it was saved last. One undo brings the work back.
    pub(super) fn revert(&mut self) {
        let Some(path) = self.saving.file.clone() else { return };
        match Layout::load(&path) {
            Ok(l) => {
                self.replace_document(l);
                self.mark_saved();
                self.notify(
                    keys(lang::tr!(
                        "Version enregistrée retrouvée · ⌘Z pour reprendre votre travail",
                        "Saved version is back · ⌘Z to return to your work",
                        "Gespeicherte Fassung wieder da · ⌘Z bringt Ihre Arbeit zurück"
                    )),
                    ToastKind::Success,
                );
            }
            Err(e) => self.notify(
                lang::trf!("Ouverture impossible : {e}", "Cannot open: {e}", "Öffnen nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }

    /// Give every piece the shape it has in the catalogues now.
    pub(super) fn update_from_catalogues(&mut self) {
        let systems: std::collections::BTreeSet<String> =
            self.layout.defs.values().map(|d| d.system.clone()).filter(|s| s != model::FLEX_SYSTEM).collect();
        let user = crate::library::user_parts_path();
        let mut found: std::collections::HashMap<String, Arc<catalog::PartDef>> = Default::default();
        for i in 0..self.cat.lib.entries.len() {
            let e = &self.cat.lib.entries[i];
            let own = user.as_ref() == Some(&e.path);
            if !own && !systems.iter().any(|s| e.title.contains(s.as_str()) || s.contains(&e.title)) {
                continue;
            }
            if let Ok(l) = self.cat.lib.get(i) {
                found.extend(l.parts.iter().map(|p| (p.id.clone(), p.clone())));
            }
        }
        let mut l = self.layout.clone();
        let (mut changed, mut unknown) = l.update_defs(&found);
        if l.decor.iter().any(|d| d.drawing.is_some()) {
            let (c, u) = l.update_buildings(self.library_buildings());
            (changed, unknown) = (changed + c, unknown + u);
        }
        if changed > 0 {
            self.edit(|now| *now = l);
        }
        let mut msg = match changed {
            0 => lang::tr!(
                "Toutes les pièces sont déjà à jour",
                "All pieces are up to date already",
                "Alle Teile sind bereits aktuell"
            )
            .to_owned(),
            n => lang::trf!(
                "{n} modèle{0} mis à jour",
                "{n} model{0} updated",
                "{n} [[Teiletyp|Teiletypen]] aktualisiert{0:.0}",
                plural(n)
            ),
        };
        if unknown > 0 {
            msg += &lang::trf!(
                " · {unknown} introuvable{} dans les catalogues",
                " · {unknown} not found{0:.0} in the catalogues",
                " · {unknown} nicht in den Katalogen gefunden{0:.0}",
                plural(unknown)
            );
        }
        self.notify(msg, if changed > 0 { ToastKind::Success } else { ToastKind::Info });
    }

    // ------------------------------------------------------------------ printing

    pub(super) fn print_window(&mut self, ctx: &egui::Context) {
        if !self.arrange.print {
            return;
        }
        let a = self.analysis().clone();
        let mut open = true;
        let mut go = false;
        egui::Window::new(lang::tr!("Imprimer à taille réelle", "Print at real size", "In Originalgröße drucken"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.horizontal(|ui| {
                    ui.label(lang::tr!("Papier", "Paper", "Papier"));
                    let now = crate::pdf::paper(&self.settings.paper);
                    egui::ComboBox::from_id_salt("paper").selected_text(now.label()).width(230.0).show_named(
                        ui,
                        lang::tr!("Papier", "Paper", "Papier"),
                        |ui| {
                            for p in crate::pdf::PAPERS {
                                if ui.selectable_label(p.name == now.name, p.label()).clicked() {
                                    self.settings.paper = p.name.to_owned();
                                }
                            }
                        },
                    );
                });
                let paper = crate::pdf::paper(&self.settings.paper);
                let n = crate::pdf::sheet_count(&self.layout, &a, paper);
                ui.add_space(6.0);
                ui.label(lang::trf!(
                    "{n} feuille{0} à assembler, et une page d'aperçu avec la liste des pièces.",
                    "{n} sheet{0} to put together, and an overview page with the parts list.",
                    "{n} [[Blatt|Blätter]] zum Zusammenkleben und eine Übersichtsseite mit Stückliste.{0:.0}",
                    plural(n)
                ));
                ui.label(
                    RichText::new(lang::tr!(
                        "À l'impression, choisissez 100 % : ni ajusté, ni réduit.",
                        "When printing, choose 100%: neither fitted nor reduced.",
                        "Beim Drucken 100 % wählen: weder anpassen noch verkleinern."
                    ))
                    .small()
                    .color(self.pal.text_weak),
                );
                ui.add_space(8.0);
                go = ui
                    .add_enabled(
                        n > 0,
                        egui::Button::new(lang::tr!("Enregistrer le PDF…", "Save the PDF…", "PDF speichern…")),
                    )
                    .clicked();
            });
        self.arrange.print &= open && !go;
        if go {
            self.export(super::ExportFormat::Pdf);
        }
    }

    // ------------------------------------------------------------------ scenery and track together

    /// Outline the scenery that goes with the chosen track.
    pub(super) fn draw_mates(&self, painter: &egui::Painter) {
        for id in self.layout.decor_mates(&self.selection) {
            let Some(d) = self.layout.decor.iter().find(|d| d.id == id) else { continue };
            let b = d.drawn().bounds();
            let r = Rect::from_two_pos(self.cam.to_screen(b.min), self.cam.to_screen(b.max)).expand(4.0);
            painter.rect_stroke(r, 4.0, Stroke::new(1.5, self.pal.accent.gamma_multiply(0.7)), StrokeKind::Outside);
        }
    }

    /// Everything chosen in scenery mode.
    pub(super) fn decor_chosen(&self) -> Vec<model::decor::DecorId> {
        self.decor.sel.into_iter().chain(self.decor.more.iter().copied()).collect()
    }

    /// Choose one item, with what it is grouped with.
    pub(super) fn choose_decor(&mut self, id: Option<model::decor::DecorId>) {
        self.decor.sel = id;
        let (parts, decor) = self.layout.with_all_mates(&[], id.as_slice());
        self.selection = parts;
        self.decor.more = decor.into_iter().filter(|d| Some(*d) != id).collect();
    }

    /// Add to what is chosen, or take away: scenery first, else the track under the pointer.
    pub(super) fn choose_more(&mut self, decor: Option<model::decor::DecorId>, w: Vec2, tol: f64) {
        let part = if decor.is_none() { self.layout.pick(w, tol) } else { None };
        let (parts, items) = self.layout.with_all_mates(part.as_slice(), decor.as_slice());
        let mut all = self.decor_chosen();
        let on = parts.iter().all(|p| self.selection.contains(p)) && items.iter().all(|d| all.contains(d));
        self.selection.retain(|p| !parts.contains(p));
        all.retain(|d| !items.contains(d));
        if !on {
            self.selection.extend(parts);
            all.extend(items);
        }
        self.decor.sel = all.first().copied();
        self.decor.more = all.into_iter().skip(1).collect();
    }

    pub(super) fn group_chosen(&mut self, tie: bool) {
        let (parts, decor) = (self.selection.clone(), self.decor_chosen());
        let n = parts.len() + decor.len();
        if n < 2 {
            return;
        }
        self.edit(|l| l.group_all(&parts, &decor, tie));
        let msg = if tie {
            lang::tr!(
                "groupés : ils se déplacent ensemble",
                "grouped: they move together",
                "gruppiert: Sie bewegen sich gemeinsam"
            )
        } else {
            lang::tr!("séparés", "ungrouped", "nicht mehr gruppiert")
        };
        self.notify(
            lang::trf!("{n} éléments {msg}", "{n} items {msg}", "{n} [[Element|Elemente]] {msg}"),
            ToastKind::Info,
        );
    }

    pub(super) fn group_row(&mut self, ui: &mut Ui) {
        let n = self.selection.len() + self.decor_chosen().len();
        if n < 2 || self.mode != Mode::Decor {
            return;
        }
        let tied = self.layout.decor.iter().any(|d| d.group.is_some() && Some(d.id) == self.decor.sel);
        ui.horizontal(|ui| {
            ui.label(lang::trf!("{n} éléments choisis", "{n} items chosen", "{n} [[Element|Elemente]] ausgewählt"));
            if !tied && ui.button(lang::tr!("Grouper", "Group", "Gruppieren")).on_hover_text(keys("⌘G")).clicked() {
                self.group_chosen(true);
            }
            if tied
                && ui.button(lang::tr!("Dégrouper", "Ungroup", "Gruppe auflösen")).on_hover_text(keys("⇧⌘G")).clicked()
            {
                self.group_chosen(false);
            }
        });
    }
}

fn pts_clear(a: &mut Arrange) {
    if let Some((_, pts)) = &mut a.curve {
        pts.clear();
    }
}
