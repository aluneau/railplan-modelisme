//! Track made by hand: curves bent with two handles, turnouts built into
//! flexible track, and the whole layout taken to another scale.

use super::{RailApp, ToastKind, bold};
use crate::library::Named as _;
use crate::render::{self, PartLook};
use egui::{FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2 as UVec2};
use geom::Vec2;
use model::handlaid::{self, Turnout};
use model::units::len;
use model::{Layout, PartId, flex};

/// What is being shaped, if anything.
#[derive(Default)]
pub struct ShapeUi {
    bend: Option<Bend>,
    turnout: Option<TurnoutForm>,
    pub scale: Option<ScaleForm>,
}

/// A curve and its handles: start, its handle, the handle of the end, end.
struct Bend {
    part: PartId,
    pts: [Vec2; 4],
    /// Shape the handles were made for: another one means that something else changed the track.
    def: String,
    dragged: Option<usize>,
    /// The last place asked for cannot be laid.
    refused: bool,
}

struct TurnoutForm {
    part: PartId,
    at: Vec2,
    shape: Turnout,
}

pub struct ScaleForm {
    to: String,
    resize: bool,
    table: bool,
}

const FROGS: [f64; 5] = [4.0, 5.0, 6.0, 8.0, 10.0];

/// Scales to choose from, with the name people know them by.
const SCALES: [(&str, &str); 8] = [
    ("Z", "Z — 1:220"),
    ("N", "N — 1:160"),
    ("TT", "TT — 1:120"),
    ("HO", "H0 — 1:87"),
    ("HOm", "H0m, voie métrique — 1:87"),
    ("OO", "00 — 1:76"),
    ("S", "S — 1:64"),
    ("O", "0 — 1:43,5"),
];

impl RailApp {
    pub(super) fn shaping(&self) -> bool {
        self.shape.bend.is_some() || self.shape.turnout.is_some()
    }

    pub(super) fn shape_dragging(&self) -> bool {
        self.shape.bend.as_ref().is_some_and(|b| b.dragged.is_some())
    }

    pub(super) fn stop_shaping(&mut self) {
        self.shape.bend = None;
        self.shape.turnout = None;
    }

    pub(super) fn shaping_hint(&self) -> Option<&'static str> {
        if self.shape.bend.is_some() {
            Some("Tirez les poignées pour courber la voie · Échap ou clic ailleurs : terminer")
        } else if self.shape.turnout.is_some() {
            Some("Cliquez sur la voie flexible pour déplacer l'aiguillage · Entrée : poser · Échap : abandonner")
        } else {
            None
        }
    }

    // ------------------------------------------------------------------ curves

    pub(super) fn start_bend(&mut self, id: PartId) {
        self.stop_shaping();
        let Some(pts) = handlaid::handles(&self.layout, id) else {
            self.notify("Cette voie tourne trop pour deux poignées : coupez-la d'abord (✂)", ToastKind::Info);
            return;
        };
        let def = self.layout.part(id).map(|p| p.def.clone()).unwrap_or_default();
        self.selection = vec![id];
        self.shape.bend = Some(Bend { part: id, pts, def, dragged: None, refused: false });
    }

    /// Whether an end of a piece is joined to another one: its place and direction are then kept.
    fn held(&self, part: PartId) -> [bool; 2] {
        [0, 1].map(|end| {
            self.analysis.joints.iter().any(|(a, b, _)| [a, b].iter().any(|e| e.part == part && e.end == end))
        })
    }

    /// Pointer input while something is being shaped. Returns true when it was used.
    pub(super) fn shaping_input(&mut self, resp: &egui::Response, ctx: &egui::Context) -> bool {
        let press = ctx.input(|i| i.pointer.press_origin());
        let now = ctx.input(|i| i.pointer.latest_pos());
        if let Some(t) = &mut self.shape.turnout {
            if resp.clicked()
                && let Some(p) = now
            {
                let w = self.cam.to_world(p);
                if self.layout.pick(w, (12.0 / self.cam.scale).max(10.0)) == Some(t.part) {
                    t.at = w;
                }
                return true;
            }
            return false;
        }
        if self.shape.bend.is_none() {
            return false;
        }
        // undone, or changed by something else: find the handles again
        let part = self.shape.bend.as_ref().unwrap().part;
        match self.layout.part(part).map(|p| p.def.clone()) {
            None => {
                self.shape.bend = None;
                return false;
            }
            Some(d) if d != self.shape.bend.as_ref().unwrap().def => self.start_bend(part),
            _ => {}
        }
        let held = self.held(part);
        let Some(bend) = &mut self.shape.bend else { return false };
        if resp.drag_started()
            && let Some(p) = press
        {
            let cam = &self.cam;
            bend.dragged = [1, 2, 0, 3]
                .into_iter()
                .filter(|&k| !((k == 0 && held[0]) || (k == 3 && held[1])))
                .find(|&k| cam.to_screen(bend.pts[k]).distance(p) < 12.0);
            if bend.dragged.is_some() {
                self.history.record(&self.layout);
            }
        }
        let Some(k) = bend.dragged else {
            if resp.clicked() {
                self.shape.bend = None;
                return true;
            }
            return false;
        };
        if let Some(p) = now.filter(|_| resp.dragged()) {
            let w = self.cam.to_world(p);
            let mut pts = bend.pts;
            // each handle belongs to the end beside it
            let tip = if k <= 1 { 0 } else { 3 };
            let hand = if k <= 1 { 1 } else { 2 };
            if k == tip {
                let d = w - pts[tip];
                (pts[tip], pts[hand]) = (w, pts[hand] + d);
            } else if held[usize::from(tip == 3)] {
                // joined track goes on straight: the handle slides along it
                let t = (pts[hand] - pts[tip]).normalized();
                pts[hand] = pts[tip] + t * (w - pts[tip]).dot(t).max(10.0);
            } else {
                pts[hand] = w;
            }
            bend.refused = !self.layout.bend(part, pts);
            if !bend.refused {
                bend.pts = pts;
                bend.def = self.layout.part(part).map(|p| p.def.clone()).unwrap_or_default();
                self.rev += 1;
            }
        }
        if resp.drag_stopped() {
            bend.dragged = None;
            bend.refused = false;
        }
        true
    }

    // ------------------------------------------------------------------ turnouts

    pub(super) fn start_turnout(&mut self, id: PartId, at: Vec2) {
        self.stop_shaping();
        self.selection.clear();
        let shape = Turnout { left: handlaid::left_of(&self.layout, id, at), flip: false, number: 6.0 };
        self.shape.turnout = Some(TurnoutForm { part: id, at, shape });
    }

    pub(super) fn lay_turnout(&mut self) {
        let Some(t) = self.shape.turnout.take() else { return };
        // tried on a copy first: a refusal must not leave an empty undo step
        let mut l = self.layout.clone();
        match handlaid::add_turnout(&mut l, t.part, t.at, t.shape) {
            Ok(id) => {
                self.edit(|now| *now = l);
                self.selection.clear();
                self.active_end = Some(handlaid::branch_end(id));
                self.notify("Aiguillage posé : continuez depuis la voie déviée", ToastKind::Success);
            }
            Err(e) => {
                self.shape.turnout = Some(t);
                self.notify(e, ToastKind::Error);
            }
        }
    }

    pub(super) fn turnout_window(&mut self, ctx: &egui::Context, canvas: Rect) {
        let Some(t) = &mut self.shape.turnout else { return };
        let Some(p) = self.layout.part(t.part) else {
            self.shape.turnout = None;
            return;
        };
        let gauge = catalog::gauge_mm(&self.layout.def_of(p).scale);
        let pal = self.pal;
        let (mut lay, mut open) = (false, true);
        egui::Window::new("Aiguillage fait main")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(canvas.left_top() + UVec2::splat(14.0))
            .show(ctx, |ui| {
                egui::Grid::new("handlaid").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Voie déviée");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut t.shape.left, true, "À gauche");
                        ui.selectable_value(&mut t.shape.left, false, "À droite");
                    });
                    ui.end_row();
                    ui.label("Sens");
                    if ui.button("⇄ Retourner").on_hover_text("Mettre la pointe de l'autre côté").clicked() {
                        t.shape.flip = !t.shape.flip;
                    }
                    ui.end_row();
                    ui.label("Angle");
                    ui.horizontal(|ui| {
                        for n in FROGS {
                            ui.selectable_value(&mut t.shape.number, n, format!("1:{n}"))
                                .on_hover_text(format!("La voie s'écarte de 1 pour {n} de long"));
                        }
                    });
                    ui.end_row();
                });
                let s = t.shape.size(gauge);
                ui.label(
                    RichText::new(format!("Rayon {} · longueur {}", len(s.radius), len(s.length)))
                        .small()
                        .color(pal.text_weak),
                );
                ui.add_space(4.0);
                lay = ui
                    .add(egui::Button::new(bold("Poser l'aiguillage").color(egui::Color32::WHITE)).fill(pal.accent))
                    .clicked();
            });
        if lay {
            self.lay_turnout();
        } else if !open {
            self.shape.turnout = None;
        }
    }

    // ------------------------------------------------------------------ on the plan

    fn shape_tag(&self, painter: &egui::Painter, at: Pos2, text: String, bad: bool) {
        let pal = self.pal;
        let color = if bad { pal.error } else { pal.text };
        let g = painter.layout_no_wrap(text, FontId::proportional(12.0), color);
        let rect = Rect::from_min_size(at, g.size()).expand2(UVec2::new(8.0, 5.0));
        let border = Stroke::new(1.0, if bad { pal.error } else { pal.border });
        painter.rect(rect, 6.0, pal.card, border, StrokeKind::Inside);
        painter.galley(at, g, color);
    }

    pub(super) fn draw_shaping(&self, painter: &egui::Painter) {
        let pal = self.pal;
        if let Some(t) = &self.shape.turnout {
            match handlaid::turnout_pieces(&self.layout, t.part, t.at, t.shape) {
                Ok((pieces, _)) => {
                    let look = PartLook { halo: Some(pal.accent.gamma_multiply(0.45)), alpha: 1.0, ..PartLook::NORMAL };
                    for (def, place) in pieces.iter().filter(|(d, _)| d.ends.len() == 3) {
                        render::draw_part(painter, &self.cam, def, place, &look, &pal);
                    }
                }
                Err(e) => self.shape_tag(painter, self.cam.to_screen(t.at) + UVec2::new(16.0, 16.0), e, true),
            }
        }
        let Some(b) = &self.shape.bend else { return };
        let Some(p) = self.layout.part(b.part) else { return };
        let held = self.held(b.part);
        let at = b.pts.map(|p| self.cam.to_screen(p));
        for (tip, hand) in [(0, 1), (3, 2)] {
            painter.line_segment([at[tip], at[hand]], Stroke::new(1.5, pal.accent));
            painter.circle(at[hand], 6.5, pal.accent, Stroke::new(2.0, pal.card));
            if !held[usize::from(tip == 3)] {
                painter.circle(at[tip], 6.0, pal.card, Stroke::new(2.0, pal.accent));
            }
        }
        let def = self.layout.def_of(p);
        let r = flex::min_radius(&def.segments);
        let tight = r.is_some_and(|r| r < flex::min_comfortable_radius(catalog::gauge_mm(&def.scale)));
        let mut text = match r {
            Some(r) if r < 20_000.0 => format!("Rayon mini {}", len(r)),
            _ => "Droite".into(),
        };
        text += &format!(" · longueur {}", len(def.length()));
        if b.refused {
            text = "Impossible de poser la voie ainsi".into();
        } else if tight {
            text += " — trop serré";
        }
        let segs = self.layout.world_segments(p);
        let mid = segs[segs.len() / 2].start_point();
        self.shape_tag(painter, self.cam.to_screen(mid) + UVec2::new(18.0, 18.0), text, tight || b.refused);
    }

    // ------------------------------------------------------------------ scale

    pub(super) fn start_scale(&mut self) {
        let from = self.layout.main_scale().unwrap_or_else(|| "HO".into());
        let to = if from == "N" { "HO" } else { "N" };
        self.shape.scale = Some(ScaleForm { to: to.into(), resize: true, table: true });
    }

    pub(super) fn scale_window(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.shape.scale else { return };
        let from = self.layout.main_scale().unwrap_or_default();
        let name = |s: &str| SCALES.iter().find(|x| x.0 == s).map_or(s, |x| x.1).to_owned();
        let pal = self.pal;
        let k = if form.resize { Layout::scale_factor(&from, &form.to) } else { 1.0 };
        let size = self.layout.bounds().size();
        let (mut open, mut go) = (true, false);
        egui::Window::new("Changer d'échelle")
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(400.0);
                egui::Grid::new("rescale").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Échelle actuelle");
                    ui.label(bold(name(&from)));
                    ui.end_row();
                    ui.label("Nouvelle échelle");
                    egui::ComboBox::from_id_salt("rescale_to").selected_text(name(&form.to)).show_named(
                        ui,
                        "Nouvelle échelle",
                        |ui| {
                            for (s, label) in SCALES.iter().filter(|s| s.0 != from) {
                                ui.selectable_value(&mut form.to, (*s).to_owned(), *label);
                            }
                        },
                    );
                    ui.end_row();
                    ui.label("Dimensions");
                    ui.vertical(|ui| {
                        ui.checkbox(&mut form.resize, "Agrandir ou réduire le tracé en proportion");
                        ui.add_enabled(form.resize, egui::Checkbox::new(&mut form.table, "La table aussi"));
                    });
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.label(format!(
                    "Tracé : {} → {}  ({} %)",
                    model::units::size(size.x, size.y),
                    model::units::size(size.x * k, size.y * k),
                    (k * 100.0).round()
                ));
                ui.add_space(4.0);
                ui.label(
                RichText::new(
                    "Les pièces du commerce n'existent pas à une autre taille : elles deviennent de la voie flexible \
                     et des aiguillages faits main. Les trains sont retirés.",
                )
                .small()
                .color(pal.text_weak),
            );
                ui.add_space(6.0);
                go = ui
                    .add(egui::Button::new(bold("Changer d'échelle").color(egui::Color32::WHITE)).fill(pal.accent))
                    .clicked();
            });
        if go {
            let form = self.shape.scale.take().unwrap();
            self.stop_shaping();
            self.edit(|l| l.rescale(&form.to, k, form.resize && form.table));
            self.sim.trains.clear();
            (self.selected_train, self.removed_train) = (None, None);
            self.selection.clear();
            self.active_end = None;
            self.fit_pending = true;
            self.notify(format!("Réseau passé en {}", name(&form.to)), ToastKind::Success);
        } else if !open {
            self.shape.scale = None;
        }
    }

    #[cfg(test)]
    pub(super) fn bend_handles(&self) -> Option<[Vec2; 4]> {
        self.shape.bend.as_ref().map(|b| b.pts)
    }
}
