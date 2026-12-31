//! Turntables and traversers: the small form in the catalogue that builds one,
//! with a live preview, and the bridge animation of operating mode.

use super::{RailApp, ToastKind};
use crate::fonts::bold;
use crate::library::fr;
use crate::render;
use catalog::{Mover, PartDef, TURNTABLE_PRESETS};
use egui::{Color32, CornerRadius, RichText, Sense, Ui, Vec2 as UVec2};
use geom::Pose;
use model::PartId;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableKind {
    Turntable,
    Traverser,
}

/// What the form is set to. Kept when the form is closed, so it opens as it was left.
#[derive(Debug, Clone, PartialEq)]
pub struct TableForm {
    pub open: Option<TableKind>,
    pub diameter: f64,
    /// Degrees between two exits.
    pub step: f64,
    pub exits: usize,
    /// Exits also on the far side of the pit.
    pub through: bool,
    pub length: f64,
    pub spacing: f64,
    pub tracks: usize,
    pub both_sides: bool,
}

impl Default for TableForm {
    fn default() -> Self {
        TableForm {
            open: None,
            diameter: TURNTABLE_PRESETS[0].1,
            step: 7.5,
            exits: 3,
            through: true,
            length: 250.0,
            spacing: 60.0,
            tracks: 3,
            both_sides: true,
        }
    }
}

impl TableForm {
    pub fn mover(&self, kind: TableKind) -> Mover {
        match kind {
            TableKind::Turntable => {
                // never more exits than fit round the pit
                let max = ((360.0 / self.step.max(1.0)).floor() as usize).max(1);
                Mover::turntable(self.diameter, self.step, self.exits.min(max), self.through)
            }
            TableKind::Traverser => Mover::traverser(self.length, self.spacing, self.tracks, self.both_sides),
        }
    }
}

/// A length field in centimetres, with a decimal comma.
fn cm_field(ui: &mut Ui, mm: &mut f64, range: std::ops::RangeInclusive<f64>) -> egui::Response {
    ui.add(crate::library::len_field(mm, range.start() * 10.0..=range.end() * 10.0))
}

/// How long a bridge move is shown (s): turntables turn slowly, like the real ones.
fn duration(m: &model::sim::BridgeMove) -> f64 {
    let turn = m.motion.heading.abs();
    let slide = m.motion.pos.length();
    (0.35 + turn * 0.45 + slide / 400.0).min(2.0)
}

impl RailApp {
    /// The two buttons of the catalogue panel, and the form under them when one is open.
    pub(super) fn table_tools(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal_wrapped(|ui| {
            for (kind, label, tip) in [
                (
                    TableKind::Turntable,
                    lang::tr!("↻ Plaque tournante", "↻ Turntable", "↻ Drehscheibe"),
                    lang::tr!(
                        "Une fosse ronde et un pont qui tourne vers ses voies",
                        "A round pit and a bridge that turns to its tracks",
                        "Eine runde Grube und eine Bühne, die sich zu ihren Gleisen dreht"
                    ),
                ),
                (
                    TableKind::Traverser,
                    lang::tr!("Pont transbordeur", "Traverser", "Schiebebühne"),
                    lang::tr!(
                        "Un pont qui glisse d'une voie parallèle à l'autre",
                        "A bridge that slides from one parallel track to another",
                        "Eine Bühne, die von einem Parallelgleis zum anderen gleitet"
                    ),
                ),
            ] {
                let on = self.table_form.open == Some(kind);
                if ui
                    .add(egui::Button::selectable(on, label).min_size(UVec2::new(0.0, 26.0)))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.table_form.open = if on { None } else { Some(kind) };
                    if self.flex.on {
                        self.toggle_flex();
                    }
                }
            }
        });
        let Some(kind) = self.table_form.open else { return };
        let mut place = false;
        let frame = egui::Frame::new()
            .fill(pal.card)
            .stroke(egui::Stroke::new(1.0, pal.accent.gamma_multiply(0.6)))
            .corner_radius(10)
            .inner_margin(10);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let f = &mut self.table_form;
            egui::Grid::new("table_form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| match kind {
                TableKind::Turntable => {
                    ui.label(lang::tr!("Diamètre", "Diameter", "Durchmesser"));
                    ui.horizontal(|ui| {
                        cm_field(ui, &mut f.diameter, 10.0..=150.0);
                        for (name, d) in TURNTABLE_PRESETS {
                            if ui
                                .add(egui::Button::selectable((f.diameter - d).abs() < 0.05, "7286"))
                                .on_hover_text(format!("{name} : {}", model::units::len(d)))
                                .clicked()
                            {
                                f.diameter = d;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(lang::tr!("Voies", "Tracks", "Gleise"));
                    ui.add(crate::library::num(&mut f.exits).range(1..=48).speed(0.1));
                    ui.end_row();
                    ui.label(lang::tr!("Écart", "Spacing", "Abstand"));
                    ui.add(
                        crate::library::num(&mut f.step)
                            .range(1.0..=180.0)
                            .speed(0.25)
                            .fixed_decimals(1)
                            .suffix("°")
                            .custom_formatter(|v, _| fr(v, 1))
                            .custom_parser(|s| s.trim().trim_end_matches('°').replace(',', ".").parse().ok()),
                    )
                    .on_hover_text(lang::tr!(
                        "Angle entre deux voies voisines (7,5° sur la 7286)",
                        "Angle between two neighbouring tracks (7.5° on the 7286)",
                        "Winkel zwischen zwei benachbarten Gleisen (7,5° bei der 7286)"
                    ));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(
                        &mut f.through,
                        lang::tr!("Voies aussi en face", "Tracks opposite too", "Auch Gleise gegenüber"),
                    )
                    .on_hover_text(lang::tr!(
                        "Ajoute une voie de l'autre côté de la fosse, en face de chaque voie",
                        "Adds a track on the other side of the pit, opposite each one",
                        "Fügt auf der anderen Seite der Grube gegenüber jedem Gleis eines hinzu"
                    ));
                    ui.end_row();
                }
                TableKind::Traverser => {
                    ui.label(lang::tr!("Longueur du pont", "Length of the bridge", "Länge der Bühne"));
                    cm_field(ui, &mut f.length, 5.0..=150.0);
                    ui.end_row();
                    ui.label(lang::tr!("Voies", "Tracks", "Gleise"));
                    ui.add(crate::library::num(&mut f.tracks).range(1..=16).speed(0.1));
                    ui.end_row();
                    ui.label(lang::tr!("Entraxe", "Spacing", "Gleisabstand"));
                    cm_field(ui, &mut f.spacing, 3.0..=30.0).on_hover_text(lang::tr!(
                        "Distance entre deux voies voisines",
                        "Distance between two neighbouring tracks",
                        "Abstand zwischen zwei benachbarten Gleisen"
                    ));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(
                        &mut f.both_sides,
                        lang::tr!("Voies des deux côtés", "Tracks on both sides", "Gleise auf beiden Seiten"),
                    );
                    ui.end_row();
                }
            });
            let def = self.table_def(kind);
            // live preview
            ui.add_space(6.0);
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(UVec2::new(w, 120.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(6), pal.bg);
            let mut cam = crate::camera::Camera::new();
            cam.viewport = rect.shrink(8.0);
            cam.fit(def.bounds().expand(catalog::gauge_mm(&def.scale) * 2.0), 2.0);
            let painter = ui.painter().with_clip_rect(rect);
            render::draw_part(&painter, &cam, &def, &Pose::IDENTITY, &render::PartLook::NORMAL, &pal);
            let n = def.routes.len();
            let summary = lang::trf!(
                "{} · {n} position{} du pont",
                "{} · {n} bridge position{}",
                "{0} · {n} [[Stellung|Stellungen]] der Bühne{1:.0}",
                crate::library::describe(&def.description),
                super::plural(n)
            );
            ui.label(RichText::new(summary).small().color(pal.text_weak));
            if kind == TableKind::Turntable && self.table_form.exits as f64 * self.table_form.step > 360.0 {
                ui.label(
                    RichText::new(lang::tr!(
                        "Trop de voies pour cet écart : le tour est complet.",
                        "Too many tracks for this spacing: the circle is full.",
                        "Zu viele Gleise für diesen Abstand: Der Kreis ist voll."
                    ))
                    .small()
                    .color(pal.warn),
                );
            }
            ui.add_space(4.0);
            let label = if self.build.active_end.is_some() {
                lang::tr!("Ajouter à l'extrémité active", "Add to the active end", "Am aktiven Ende anfügen")
            } else {
                lang::tr!("Poser", "Lay", "Verlegen")
            };
            let b = egui::Button::new(bold(label).color(Color32::WHITE)).fill(pal.accent);
            place = ui.add(b).clicked();
            ui.label(
                RichText::new(lang::tr!(
                    "Ses voies se raccordent comme les autres pièces · Tab : changer de voie",
                    "Its tracks connect like any other piece · Tab: change track",
                    "Die Gleise lassen sich wie jedes andere Teil verbinden · Tab: Gleis wechseln"
                ))
                .small()
                .color(pal.text_weak),
            );
        });
        if place {
            let def = self.table_def(kind);
            self.table_form.open = None;
            self.place_part(def);
            self.notify(
                lang::tr!(
                    "C'est posé — en mode Exploiter, cliquez une voie de la fosse pour y amener le pont",
                    "Done — in Run mode, click a track of the pit to bring the bridge there",
                    "Fertig — klicken Sie im Modus Fahren ein Gleis der Grube an, um die Bühne dorthin zu bringen"
                ),
                ToastKind::Success,
            );
        }
    }

    /// The part the form describes, for the scale of the current catalogue.
    pub(super) fn table_def(&mut self, kind: TableKind) -> Arc<PartDef> {
        let scale = self.catalog_parts().first().map_or_else(|| "HO".to_owned(), |p| p.scale.clone());
        Arc::new(self.table_form.mover(kind).to_def(&scale))
    }

    /// The part being previewed by the open form, for the ghost at the active end.
    pub(super) fn table_preview(&mut self) -> Option<Arc<PartDef>> {
        let kind = self.table_form.open?;
        Some(self.table_def(kind))
    }

    // ------------------------------------------------------------------ operating mode

    /// Click on a turntable or traverser: to the exit clicked near, or to the next position.
    pub(super) fn click_table(&mut self, net: &model::network::Network, id: PartId, at: geom::Vec2, now: f64) {
        let Some(p) = self.layout.part(id) else { return };
        let def = self.layout.def_of(p).clone();
        let gauge = catalog::gauge_mm(&def.scale);
        let local = p.transform.inverse_apply(at);
        // the exit nearest the click, if the click is by it (in the outer part of the pit, or beyond)
        let near = def
            .ends
            .iter()
            .enumerate()
            .map(|(i, e)| (i, e.pos.distance(local)))
            .filter(|(_, d)| *d < gauge * 4.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        let r = match near {
            Some(end) => self.run.sim.bridge_to_exit(net, id, end),
            None => {
                let n = net.nodes.get(&id).map_or(1, |n| n.positions);
                self.run.sim.move_bridge(net, id, (self.run.sim.position(id) + 1) % n.max(1), false)
            }
        };
        match r {
            Ok(m) if m.motion == Pose::IDENTITY => self.notify(
                lang::tr!(
                    "Le pont est déjà sur cette voie",
                    "The bridge is already on this track",
                    "Die Bühne steht schon an diesem Gleis"
                ),
                ToastKind::Info,
            ),
            Ok(m) => {
                self.run.bridge_anim.retain(|(p, _, _)| *p != id);
                self.run.bridge_anim.push((id, m, now));
                if m.carried > 0 && m.from == m.to {
                    self.notify(
                        lang::tr!(
                            "Demi-tour : la locomotive repartira dans l'autre sens",
                            "Half a turn: the locomotive will leave the other way",
                            "Halbe Drehung: Die Lokomotive fährt andersherum weiter"
                        ),
                        ToastKind::Info,
                    );
                }
            }
            Err(e) => self.notify(e, ToastKind::Error),
        }
    }

    /// The part of a bridge move still to be shown: the local motion that takes
    /// the bridge back from where it now is to where it is drawn.
    pub(super) fn bridge_lag(&self, id: PartId, now: f64) -> Option<Pose> {
        let (_, m, start) = self.run.bridge_anim.iter().find(|(p, _, _)| *p == id)?;
        let k = ((now - start) / duration(m)).clamp(0.0, 1.0);
        // ease in and out
        let k = k * k * (3.0 - 2.0 * k);
        (k < 1.0).then(|| catalog::partial_motion(m.motion, 1.0 - k).inverse())
    }

    /// Forget finished animations; true while one is still running.
    pub(super) fn bridge_anim_running(&mut self, now: f64) -> bool {
        self.run.bridge_anim.retain(|(_, m, start)| now - start < duration(m));
        !self.run.bridge_anim.is_empty()
    }

    /// A world point on a moving bridge, where it is drawn during the animation.
    pub(super) fn lagged(&self, id: PartId, p: geom::Vec2, now: f64) -> geom::Vec2 {
        match (self.bridge_lag(id, now), self.layout.part(id)) {
            (Some(lag), Some(part)) => {
                let t = part.transform;
                t.apply(lag.apply(t.inverse_apply(p)))
            }
            _ => p,
        }
    }

    /// Demo: a turntable with a fan of tracks, and a traverser (screenshots, manual QA).
    pub(super) fn demo_turntable(&mut self, run: bool) {
        let straight = self.quick_part('S');
        let Some(s) = straight else { return };
        let table = self.layout.table.bounds().size();
        self.table_form.exits = 5;
        self.table_form.step = 15.0;
        let tt = self.table_def(TableKind::Turntable);
        let tv = self.table_def(TableKind::Traverser);
        let (tt_id, tv_id) = self.edit(|l| {
            let tt_id = l.add_part(&tt, Pose::new(geom::Vec2::new(table.x * 0.32, table.y * 0.5), 0.0));
            for e in 0..tt.ends.len() {
                if let Some(target) = l.world_end(tt_id, e) {
                    l.attach_part(&s, 0, target);
                }
            }
            let tv_id = l.add_part(&tv, Pose::new(geom::Vec2::new(table.x * 0.75, table.y * 0.5), 0.0));
            for e in 0..tv.ends.len() {
                if let Some(target) = l.world_end(tv_id, e) {
                    l.attach_part(&s, 0, target);
                }
            }
            (tt_id, tv_id)
        });
        self.table_form = TableForm::default();
        if run {
            self.set_mode(super::Mode::Operate);
            let net = self.network().clone();
            if let Some(p) = self.layout.part(tt_id) {
                let at = p.transform.apply(geom::Vec2::new(60.0, 0.0));
                let _ = self.run.sim.place(&net, at, 0);
            }
            let _ = self.run.sim.move_bridge(&net, tt_id, 2, false);
            let _ = self.run.sim.move_bridge(&net, tv_id, 1, false);
        }
    }
}
