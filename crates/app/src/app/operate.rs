//! Operating mode: run trains, throw turnouts, set signals.

use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
use crate::library::Named as _;
use crate::render::{self, PartLook};
use egui::{Align2, Color32, FontId, Pos2, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use geom::Vec2;
use model::network::Network;
use model::power::System;
use model::sim::{Aspect, Status, signal_marker};
use model::{EndRef, PartId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Build,
    Relief,
    Decor,
    Operate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Throw turnouts, open/close signals, pick trains.
    #[default]
    Drive,
    PlaceTrain,
    Signals,
    /// Pick the parts of a block.
    Blocks,
    /// Put sensors on the track or take them away.
    Sensors,
}

/// Top scale speed offered on the throttle (km/h).
const MAX_KMH: f64 = 160.0;
const SPEED_STEP_KMH: f64 = 10.0;

pub fn aspect_color(a: Aspect) -> Color32 {
    match a {
        Aspect::Clear => Color32::from_rgb(0x16, 0xA3, 0x4A),
        Aspect::Caution => Color32::from_rgb(0xF5, 0x9E, 0x0B),
        Aspect::Stop => Color32::from_rgb(0xDC, 0x26, 0x26),
    }
}

/// What stands at a point of the plan: a signal (index), a train, a part, a turnout or bridge.
struct Under {
    signal: Option<usize>,
    train: Option<u32>,
    part: Option<PartId>,
    turnout: Option<PartId>,
}

/// What was clicked in the row of vehicles.
enum Chip {
    Cut(usize),
    Turn(usize),
}

impl RailApp {
    /// The track network, rebuilt when the layout changed.
    pub(super) fn network(&mut self) -> &Network {
        if self.net_rev != self.rev || self.net.nodes.len() != self.layout.parts.len() {
            self.analysis();
            self.net = Network::build(&self.layout, &self.analysis);
            self.net_rev = self.rev;
            self.sim.sync(&self.net);
            if !self.trains_restored {
                self.trains_restored = true;
                let saved = std::mem::take(&mut self.layout.trains);
                let lost = self.sim.restore(&self.net, &saved);
                if lost > 0 {
                    self.notify(
                        if lost == 1 {
                            "Un train n'a pas pu être replacé sur la voie".to_owned()
                        } else {
                            format!("{lost} trains n'ont pas pu être replacés sur la voie")
                        },
                        super::ToastKind::Info,
                    );
                }
            }
        }
        &self.net
    }

    pub(super) fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.tool = Tool::Drive;
        self.selection.clear();
        self.active_end = None;
        self.drag = None;
        self.height_edit = None;
        self.decor_sel = None;
        self.set_decor_tool(super::decor_mode::DecorTool::Select);
        self.stop_shaping();
        self.fit_pending = true;
        if mode != Mode::Operate {
            self.playing = false;
        }
    }

    /// Advance the trains; called once per frame.
    pub(super) fn tick(&mut self, ctx: &egui::Context) {
        if self.mode != Mode::Operate {
            return;
        }
        self.network();
        if self.playing && !self.sim.trains.is_empty() && !self.filming() {
            let dt = (ctx.input(|i| i.stable_dt) as f64).min(0.1) * self.time_factor;
            let n = (dt / 0.02).ceil().max(1.0) as usize;
            for _ in 0..n {
                self.drive_power();
                self.sim.step(&self.net, &self.layout.signals, dt / n as f64);
                self.ctl.watch.update(&self.layout.control, &self.net, &self.sim, true);
            }
            ctx.request_repaint();
        } else {
            self.drive_power();
            self.sim.update_signals(&self.net, &self.layout.signals);
            self.ctl.watch.update(&self.layout.control, &self.net, &self.sim, false);
        }
    }

    pub(super) fn operate_shortcuts(&mut self, ctx: &egui::Context) {
        let none = egui::Modifiers::NONE;
        let take = |k: egui::Key| ctx.input_mut(|i| i.consume_key(none, k));
        if take(egui::Key::Space) {
            self.playing = !self.playing;
        }
        if take(egui::Key::Escape) {
            self.tool = Tool::Drive;
        }
        if take(egui::Key::F) {
            self.see_all();
        }
        let Some(id) = self.selected_train else { return };
        let net = self.network().clone();
        if take(egui::Key::R) {
            self.reverse_train(id, &net);
        }
        if self.electric() == System::Analog {
            for (key, d) in [(egui::Key::ArrowUp, 1.0), (egui::Key::ArrowDown, -1.0)] {
                if take(key) {
                    self.nudge_knob(id, d);
                }
            }
        }
        let Some(t) = self.sim.train_mut(id) else { return };
        let before = t.set_speed;
        if take(egui::Key::ArrowUp) {
            t.set_speed = t.mm_s((t.kmh(t.set_speed) + SPEED_STEP_KMH).min(MAX_KMH));
        }
        if take(egui::Key::ArrowDown) {
            t.set_speed = t.mm_s((t.kmh(t.set_speed) - SPEED_STEP_KMH).max(0.0));
        }
        self.trains_touched |= t.set_speed != before;
        if take(egui::Key::Delete) || take(egui::Key::Backspace) {
            self.remove_train(id);
        }
    }

    /// Take a train off the track; it can be put back from the panel.
    pub(super) fn remove_train(&mut self, id: u32) {
        self.removed_train = self.sim.trains.iter().find(|t| t.id == id).cloned();
        self.sim.remove(id);
        if self.selected_train == Some(id) {
            self.selected_train = None;
        }
        self.rev += 1;
    }

    fn put_train_back(&mut self) {
        let Some(t) = self.removed_train.take() else { return };
        let net = self.network().clone();
        match self.sim.put_back(&net, t.clone()) {
            Ok(id) => {
                self.selected_train = Some(id);
                self.rev += 1;
            }
            Err(e) => {
                self.removed_train = Some(t);
                self.notify(e, super::ToastKind::Error);
            }
        }
    }

    // ------------------------------------------------------------------ panel

    pub(super) fn operate_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.add_space(4.0);
        ui.label(bold("Exploitation").size(18.0));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (label, tip) = if self.playing {
                ("⏸  Pause", "Figer les trains (Espace)")
            } else {
                ("▶  Démarrer", "Faire rouler les trains (Espace)")
            };
            let b =
                egui::Button::new(bold(label).color(Color32::WHITE)).fill(pal.accent).min_size(UVec2::new(120.0, 30.0));
            if ui.add(b).on_hover_text(tip).clicked() {
                self.playing = !self.playing;
            }
            egui::ComboBox::from_id_salt("time")
                .width(60.0)
                .selected_text(format!("×{}", self.time_factor))
                .show_named(ui, "Vitesse du temps", |ui| {
                    for f in [0.5, 1.0, 2.0, 4.0] {
                        ui.selectable_value(&mut self.time_factor, f, format!("×{f}"));
                    }
                })
                .response
                .on_hover_text("Vitesse de la simulation");
        });
        if self.playing && !self.sim.trains.is_empty() && self.no_volts() {
            ui.label(
                RichText::new("Montez un régulateur, à droite, pour faire avancer les trains.")
                    .small()
                    .color(pal.accent),
            );
        }

        if self.layout.parts.is_empty() {
            ui.add_space(12.0);
            ui.label(
                RichText::new("Construisez d'abord un réseau : les trains roulent sur la voie posée.")
                    .color(pal.text_weak),
            );
            return;
        }

        // ---- trains
        super::RailApp::section(ui, &pal, "Trains");
        let net = self.network().clone();
        let mut remove = None;
        let mut turn = None;
        let mut cut = None;
        let mut flip = None;
        let mut join = None;
        let partner = self.selected_train.and_then(|id| Some((id, self.sim.coupling_partner(&net, id)?)));
        let system = self.electric();
        // fixed width: the cards must not push the panel wider
        let card_w = ui.available_width() - 18.0;
        for t in &mut self.sim.trains {
            let selected = self.selected_train == Some(t.id);
            let before = (t.set_speed, t.decoder);
            let frame = egui::Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { pal.accent } else { pal.border }))
                .corner_radius(8)
                .inner_margin(8);
            // the card takes clicks from below its buttons, not over them
            let under = egui::UiBuilder::new().sense(Sense::click());
            let r = ui
                .scope_builder(under, |ui| {
                    frame.show(ui, |ui| {
                        ui.set_width(card_w);
                        // a click on the name chooses the train; it does not select text
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(UVec2::splat(12.0), Sense::hover());
                            ui.painter().circle_filled(
                                dot.center(),
                                6.0,
                                Color32::from_rgb(t.color[0], t.color[1], t.color[2]),
                            );
                            ui.label(bold(&t.name));
                            ui.label(RichText::new(Self::consist_summary(t)).small().color(pal.text_weak));
                        });
                        if selected
                            && t.consist.len() > 1
                            && let Some(chip) = Self::vehicle_chips(ui, &pal, t)
                        {
                            match chip {
                                Chip::Cut(k) => cut = Some((t.id, k)),
                                Chip::Turn(k) => flip = Some((t.id, Some(k))),
                            }
                        }
                        if selected {
                            let tip = "Le prendre et le reposer au même endroit, dans l'autre sens";
                            if ui.button("Retourner le train").on_hover_text(tip).clicked() {
                                flip = Some((t.id, None));
                            }
                        }
                        if let Some((_, other)) = partner.filter(|p| p.0 == t.id && t.speed == 0.0) {
                            let tip = "Un autre train est juste à côté : n'en faire qu'un";
                            if ui.button("Atteler").on_hover_text(tip).clicked() {
                                join = Some((t.id, other));
                            }
                        }
                        if !t.has_engine() {
                            let text = "Sans locomotive : approchez-en une, puis attelez.";
                            ui.label(RichText::new(text).small().color(pal.text_weak));
                            if ui.button("Retirer").clicked() {
                                remove = Some(t.id);
                            }
                            return;
                        }
                        let color = match t.status {
                            Status::Running => pal.ok,
                            Status::Stopped => pal.text_weak,
                            Status::AtSignal | Status::Blocked => pal.warn,
                            Status::AtBuffer | Status::NoPower => pal.error,
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} · vitesse actuelle {:.0} km/h",
                                t.status.label_fr(),
                                t.speed_kmh()
                            ))
                            .small()
                            .color(color),
                        );
                        if system == System::Analog {
                            // the track decides, not the driver
                            ui.label(
                                RichText::new("Vitesse et sens : au régulateur du circuit (à droite).")
                                    .small()
                                    .color(pal.text_weak),
                            );
                            if ui.button("Retirer").clicked() {
                                remove = Some(t.id);
                            }
                            return;
                        }
                        let mut kmh = t.kmh(t.set_speed);
                        ui.spacing_mut().slider_width = (card_w - 90.0).max(60.0);
                        // make the rail visible on the card background
                        ui.visuals_mut().widgets.inactive.bg_fill = pal.border;
                        let s = ui
                            .add(
                                egui::Slider::new(&mut kmh, 0.0..=MAX_KMH)
                                    .step_by(5.0)
                                    .fixed_decimals(0)
                                    .suffix(" km/h"),
                            )
                            .on_hover_text("Vitesse demandée, à l'échelle (↑/↓)");
                        if s.changed() {
                            t.set_speed = t.mm_s(kmh);
                        }
                        ui.horizontal(|ui| {
                            if ui.button("⇄ Inverser").on_hover_text("Changer de sens (R)").clicked() {
                                turn = Some(t.id);
                            }
                            if ui.button("■ Arrêt").clicked() {
                                t.set_speed = 0.0;
                            }
                            if ui.button("Retirer").clicked() {
                                remove = Some(t.id);
                            }
                        });
                        if system == System::Dcc {
                            Self::decoder_row(ui, t);
                        }
                    });
                })
                .response;
            self.trains_touched |= before != (t.set_speed, t.decoder);
            if r.clicked() {
                self.selected_train = Some(t.id);
            }
            ui.add_space(4.0);
        }
        if let Some(id) = turn {
            self.reverse_train(id, &net);
        }
        if let Some(id) = remove {
            self.remove_train(id);
        }
        if let Some((id, k)) = flip {
            match self.sim.turn_round(&net, id, k) {
                Ok(()) => self.rev += 1,
                Err(e) => self.notify(e, ToastKind::Info),
            }
        }
        let done = match (cut, join) {
            (Some((id, k)), _) => Some(self.sim.uncouple(&net, id, k).map(|_| (id, "Train dételé"))),
            (_, Some((id, other))) => Some(self.sim.couple(&net, id, other).map(|id| (id, "Trains attelés"))),
            _ => None,
        };
        match done {
            Some(Ok((id, msg))) => {
                self.selected_train = Some(id);
                self.rev += 1;
                self.notify(msg, ToastKind::Success);
            }
            Some(Err(e)) => self.notify(e, ToastKind::Error),
            None => {}
        }
        if let Some(name) = self.removed_train.as_ref().map(|t| t.name.clone()) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{name} retiré")).small().color(pal.text_weak));
                if ui.small_button("Remettre").on_hover_text("Le remettre où il était").clicked() {
                    self.put_train_back();
                }
            });
        }
        self.compose_ui(ui);
        if self.tool == Tool::PlaceTrain {
            ui.label(RichText::new("Cliquez sur la voie pour y poser le train.").small().color(pal.accent));
        }

        // ---- signals
        super::RailApp::section(ui, &pal, "Signaux");
        let n = self.layout.signals.len();
        ui.label(
            RichText::new(if n == 0 {
                "Aucun signal : les trains ne s'arrêtent qu'en bout de voie ou derrière un autre train.".to_owned()
            } else {
                format!(
                    "{n} {} automatique{}. Rouge : un train avant le signal suivant · jaune : le signal suivant est rouge.",
                    if n > 1 { "signaux" } else { "signal" },
                    plural(n)
                )
            })
            .small()
            .color(pal.text_weak),
        );
        let editing = self.tool == Tool::Signals;
        if ui.add(egui::Button::selectable(editing, "Poser / retirer des signaux")).clicked() {
            self.tool = if editing { Tool::Drive } else { Tool::Signals };
        }
        if editing {
            ui.label(
                RichText::new("Cliquez sur un raccord entre deux rails, du côté d'où arrivent les trains.")
                    .small()
                    .color(pal.accent),
            );
        }
        if self.layout.signals.iter().any(|s| s.closed) && ui.small_button("Ouvrir tous les signaux").clicked() {
            self.layout.signals.iter_mut().for_each(|s| s.closed = false);
            self.rev += 1;
        }

        // ---- turnouts
        super::RailApp::section(ui, &pal, "Aiguillages");
        let turnouts = net.nodes.values().filter(|n| n.positions > 1 && !n.bridge).count();
        let bridges = net.nodes.values().filter(|n| n.bridge).count();
        ui.label(
            RichText::new(if turnouts == 0 {
                "Aucun aiguillage sur ce réseau.".to_owned()
            } else {
                format!(
                    "{turnouts} aiguillage{}. Cliquez dessus pour le basculer ; l'itinéraire actif est surligné.",
                    plural(turnouts)
                )
            })
            .small()
            .color(pal.text_weak),
        );
        if turnouts > 0 && ui.button("Tout en voie directe").clicked() {
            let busy: Vec<PartId> = self.sim.trains.iter().flat_map(|t| t.parts().collect::<Vec<_>>()).collect();
            self.sim.positions.retain(|p, _| busy.contains(p) || net.nodes.get(p).is_some_and(|n| n.bridge));
        }
        if bridges > 0 {
            super::RailApp::section(ui, &pal, "Plaques et ponts");
            ui.label(
                RichText::new(
                    "Cliquez près d'une voie de la fosse pour y amener le pont, ou au milieu pour passer à la suivante. \
                     Une locomotive entièrement sur le pont tourne avec lui ; cliquez la voie où pointe déjà le pont \
                     pour lui faire faire demi-tour.",
                )
                .small()
                .color(pal.text_weak),
            );
        }
    }

    /// The vehicles of a train, with scissors between them. Returns what was clicked.
    fn vehicle_chips(ui: &mut Ui, pal: &crate::theme::Palette, t: &model::sim::Train) -> Option<Chip> {
        let mut done = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = UVec2::new(3.0, 4.0);
            ui.spacing_mut().button_padding = UVec2::splat(2.0);
            for (k, v) in t.consist.iter().enumerate() {
                let [r, g, b] = t.vehicle_color(k);
                let engine = v.kind == model::sim::VehicleKind::Loco;
                let (chip, resp) =
                    ui.allocate_exact_size(UVec2::new(if engine { 30.0 } else { 24.0 }, 14.0), Sense::click());
                let round = if engine { 6.0 } else { 2.0 };
                ui.painter().rect_filled(chip, round, Color32::from_rgb(r, g, b));
                let name = if v.name.is_empty() { v.kind.label_fr() } else { &v.name };
                // which way it faces: the front of the train is on the left
                let (c, s) = (chip.center(), if v.turned { -1.0 } else { 1.0 });
                let tip = [UVec2::new(-4.0 * s, 0.0), UVec2::new(2.5 * s, -3.5), UVec2::new(2.5 * s, 3.5)];
                let ink = Color32::from_white_alpha(200);
                ui.painter().add(egui::Shape::convex_polygon(tip.map(|d| c + d).to_vec(), ink, Stroke::NONE));
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Retourner {name} {}", k + 1))
                });
                if resp.on_hover_text(format!("{name} · clic : retourner")).clicked() {
                    done = Some(Chip::Turn(k));
                }
                if k + 1 < t.consist.len() {
                    let b = egui::Button::new(RichText::new("✂").color(pal.text_weak)).min_size(UVec2::splat(22.0));
                    let r = ui
                        .add_enabled(t.speed == 0.0, b)
                        .on_hover_text("Dételer ici")
                        .on_disabled_hover_text("Arrêtez d'abord le train pour le dételer");
                    if r.clicked() {
                        done = Some(Chip::Cut(k));
                    }
                }
            }
        });
        done
    }

    // ------------------------------------------------------------------ canvas

    /// The side of the joint nearest a point, if close enough.
    fn joint_under(&self, w: Vec2) -> Option<EndRef> {
        let max = 30.0 / self.cam.scale;
        let (a, b, at) = self
            .analysis
            .joints
            .iter()
            .map(|j| (j, j.2.distance(w)))
            .filter(|(_, d)| *d < max.max(15.0))
            .min_by(|x, y| x.1.total_cmp(&y.1))?
            .0;
        // the side of the joint that was clicked is where trains come from
        let ea = self.layout.world_end(a.part, a.end)?;
        Some(if (w - *at).dot(Vec2::from_angle(ea.heading)) < 0.0 { *a } else { *b })
    }

    /// What stands at a point of the plan.
    fn under(&self, net: &Network, hover: Option<Pos2>, world: Option<Vec2>) -> Under {
        let pick_tol = (14.0 / self.cam.scale).max(8.0);
        // what is under the pointer
        let signal_under = hover.and_then(|h| {
            self.layout
                .signals
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    signal_marker(&self.layout, s).map(|(p, _)| (i, self.cam.to_screen(p).distance(h)))
                })
                .filter(|(_, d)| *d < 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        });
        let train_under = world.and_then(|w| {
            self.sim.trains.iter().find_map(|t| {
                let hit = t
                    .vehicles(net)
                    .iter()
                    .any(|&(a, b, _)| geom::Segment::Line { a, b }.distance_to(w) < t.gauge * 1.5);
                hit.then_some(t.id)
            })
        });
        let part_under = world.and_then(|w| self.layout.pick(w, pick_tol));
        let turnout_under = part_under.filter(|id| net.nodes.get(id).is_some_and(|n| n.positions > 1));
        Under { signal: signal_under, train: train_under, part: part_under, turnout: turnout_under }
    }

    /// A click on a point of the layout, from the plan or from the 3D view.
    pub(super) fn operate_click(&mut self, net: &Network, w: Vec2, now: f64) {
        let hover = Some(self.cam.to_screen(w));
        let Under { signal: signal_under, train: train_under, part: part_under, turnout: turnout_under } =
            self.under(net, hover, Some(w));

        match self.tool {
            Tool::Blocks | Tool::Sensors => self.control_click(net, w, part_under, hover),
            Tool::PlaceTrain => match self.place_next_train(net, w) {
                Ok(id) => {
                    self.selected_train = Some(id);
                    self.rev += 1;
                    self.tool = Tool::Drive;
                    self.notify("Train posé — réglez sa vitesse à gauche, puis ▶ Démarrer", ToastKind::Success);
                }
                Err(e) => self.notify(e, ToastKind::Error),
            },
            Tool::Signals => {
                if let Some(i) = signal_under {
                    let s = self.layout.signals[i].clone();
                    self.edit(|l| l.toggle_signal(s.part, s.end));
                    self.notify("Signal retiré", ToastKind::Info);
                } else if let Some(e) = self.joint_under(w) {
                    self.edit(|l| l.toggle_signal(e.part, e.end));
                    self.notify("Signal posé", ToastKind::Success);
                } else {
                    self.notify("Cliquez près d'un raccord entre deux rails", ToastKind::Info);
                }
            }
            Tool::Drive => {
                if let Some(id) = train_under {
                    self.selected_train = Some(id);
                } else if let Some(i) = signal_under {
                    let s = &mut self.layout.signals[i];
                    s.closed = !s.closed;
                    let msg = if s.closed { "Signal fermé (arrêt imposé)" } else { "Signal rendu automatique" };
                    self.rev += 1;
                    self.notify(msg, ToastKind::Info);
                } else if let Some(id) = turnout_under.filter(|id| net.nodes[id].bridge) {
                    self.click_table(net, id, w, now);
                } else if let Some(id) = turnout_under {
                    self.throw_turnout(net, id);
                } else {
                    self.selected_train = None;
                }
            }
        }
        self.sim.update_signals(net, &self.layout.signals);
    }

    pub(super) fn operate_canvas(&mut self, ui: &mut Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        self.cam.viewport = resp.rect;
        let ctx = ui.ctx().clone();
        let pal = self.pal;
        if self.fit_pending && resp.rect.width() > 10.0 {
            let b = self.layout.table.bounds().union(self.layout.bounds()).expand(60.0);
            self.cam.fit(b, 30.0);
            self.fit_pending = false;
        }
        let nav_pos = ctx.pointer_hover_pos().filter(|_| resp.contains_pointer());
        if let Some(hp) = nav_pos {
            let (scroll, zoom) = ctx.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
            if zoom != 1.0 {
                self.cam.zoom_at(hp, zoom as f64);
            } else if scroll != UVec2::ZERO {
                self.cam.pan(scroll);
            }
        }
        if resp.dragged() {
            self.cam.pan(resp.drag_delta());
        }
        let net = self.network().clone();
        let hover = resp.hover_pos().filter(|_| !self.edit_ui.taking_picture());
        self.pointer_world = hover.map(|p| self.cam.to_world(p));
        let world = self.pointer_world;
        let Under { signal: signal_under, train: train_under, part: part_under, turnout: turnout_under } =
            self.under(&net, hover, world);

        if resp.clicked()
            && let Some(w) = world
        {
            self.operate_click(&net, w, ctx.input(|i| i.time));
        }

        // ---- drawing
        let now = ctx.input(|i| i.time);
        if self.bridge_anim_running(now) {
            ctx.request_repaint();
        }
        painter.rect_filled(resp.rect, 0.0, pal.canvas);
        self.draw_backdrop(&painter);
        self.draw_decor_under(&painter, &ctx);
        self.draw_clearance(&painter);
        self.draw_blocks(&painter, part_under);
        for i in self.draw_order() {
            let p = &self.layout.parts[i];
            let look = if turnout_under == Some(p.id) && self.tool == Tool::Drive && train_under.is_none() {
                PartLook { halo: Some(pal.accent.gamma_multiply(0.25)), alpha: 1.0, ..PartLook::NORMAL }
            } else {
                PartLook::NORMAL
            };
            let def = self.layout.def_of(p);
            if def.mover.is_some() {
                let lag = self.bridge_lag(p.id, now).unwrap_or(geom::Pose::IDENTITY);
                let route = self.sim.position(p.id);
                render::draw_mover(&painter, &self.cam, def, &p.transform, &look, &pal, route, lag);
            } else {
                self.draw_track(&painter, p, &look);
            }
        }
        // the way each turnout is set
        let route_w = (self.cam.scale as f32 * 3.0).clamp(1.5, 4.0);
        for (&id, node) in &net.nodes {
            if node.positions < 2 || node.bridge {
                continue;
            }
            let pos = self.sim.position(id);
            for (pi, path) in node.paths.iter().enumerate() {
                if path.route != pos {
                    continue;
                }
                for s in node.path_segments(pi) {
                    let pts: Vec<Pos2> = s.points(0.5).into_iter().map(|p| self.cam.to_screen(p)).collect();
                    painter.add(Shape::line(pts, Stroke::new(route_w, pal.accent)));
                }
            }
        }
        // joints where a signal can go, while editing signals
        if self.tool == Tool::Signals {
            let tip = world.and_then(|w| self.joint_under(w));
            for (a, b, at) in &self.analysis.joints {
                let c = self.cam.to_screen(*at);
                let hot = tip == Some(*a) || tip == Some(*b);
                painter.circle_stroke(
                    c,
                    if hot { 7.0 } else { 4.0 },
                    Stroke::new(1.5, pal.accent.gamma_multiply(if hot { 1.0 } else { 0.5 })),
                );
            }
            if let Some(e) = tip
                && let Some((p, dir)) =
                    signal_marker(&self.layout, &model::Signal { part: e.part, end: e.end, closed: false })
            {
                self.draw_signal(&painter, p, dir, Aspect::Clear, false, 0.45);
            }
        }
        self.draw_names(&painter);
        self.draw_clashes(&painter);
        // signals
        for (i, s) in self.layout.signals.iter().enumerate() {
            if let Some((p, dir)) = signal_marker(&self.layout, s) {
                let a = self.sim.aspect(s.part, s.end);
                self.draw_signal(&painter, p, dir, a, signal_under == Some(i), 1.0);
                if s.closed {
                    let c = self.cam.to_screen(p);
                    painter.text(
                        c + UVec2::new(0.0, -14.0),
                        Align2::CENTER_BOTTOM,
                        "fermé",
                        FontId::proportional(10.0),
                        pal.error,
                    );
                }
            }
        }
        self.draw_glow(&painter, &net);
        self.draw_power(&painter, &net);
        self.draw_control_marks(&painter, &net, hover);
        // trains
        for t in &self.sim.trains {
            let selected = self.selected_train == Some(t.id);
            let half = (t.gauge * 1.0) as f32 * self.cam.scale as f32;
            // a train on a turning bridge goes round with it
            let on_bridge = (t.trail.len() == 1).then(|| t.trail[0].part).filter(|p| net.nodes[p].bridge);
            for (a, b, k) in t.vehicles(&net) {
                let (a, b) = match on_bridge {
                    Some(id) => (self.lagged(id, a, now), self.lagged(id, b, now)),
                    None => (a, b),
                };
                let own = t.consist[k].color.is_some();
                let color = super::stock_ui::rgb(t.vehicle_color(k));
                let loco = k == 0;
                let (sa, sb) = (self.cam.to_screen(a), self.cam.to_screen(b));
                let d = (sa - sb).normalized();
                let n = UVec2::new(-d.y, d.x) * half.max(3.0);
                let inset = d * (half * 0.15);
                let quad = vec![sa + n - inset, sa - n - inset, sb - n + inset, sb + n + inset];
                let fill = if loco || own { color } else { color.gamma_multiply(0.78) };
                let outline = if selected {
                    Stroke::new(2.0, pal.accent)
                } else {
                    Stroke::new(1.0, Color32::from_black_alpha(140))
                };
                painter.add(Shape::convex_polygon(quad, fill, outline));
                if t.consist[k].kind == model::sim::VehicleKind::Loco && half > 3.0 {
                    // the nose, at the end it faces
                    let (nose, back) = if t.consist[k].turned { (sb, d) } else { (sa, -d) };
                    let c = nose + back * (half * 1.1);
                    let ink = Stroke::new((half * 0.22).max(1.0), Color32::from_black_alpha(120));
                    painter.line_segment([c + n * 0.7, c - n * 0.7], ink);
                }
                if loco {
                    // headlight at the front
                    painter.circle_filled(
                        sa - d * (half * 0.5),
                        (half * 0.35).max(1.5),
                        Color32::from_rgb(255, 244, 200),
                    );
                }
            }
            if (selected || train_under == Some(t.id))
                && let Some((head, _)) = t.point_behind(&net, 0.0)
            {
                let c = self.cam.to_screen(head);
                let text = format!("{} · {:.0} km/h", t.name, t.speed_kmh());
                let g = painter.layout_no_wrap(text, FontId::proportional(12.0), pal.text);
                let r = egui::Rect::from_min_size(c + UVec2::new(12.0, -28.0), g.size()).expand2(UVec2::new(7.0, 4.0));
                painter.rect(r, 6.0, pal.card, Stroke::new(1.0, pal.border), StrokeKind::Inside);
                painter.galley(r.min + UVec2::new(7.0, 4.0), g, pal.text);
            }
        }

        // pointer hints
        let hint: Option<String> = match self.tool {
            Tool::PlaceTrain => world.and_then(|w| net.locate(w, 25.0)).map(|_| "Poser le train ici".into()),
            Tool::Signals => None,
            Tool::Blocks => part_under.map(|p| {
                let inside = self
                    .ctl
                    .block_edit
                    .and_then(|b| self.layout.control.block(b))
                    .is_some_and(|b| b.parts.contains(&p));
                if inside { "Retirer du canton" } else { "Ajouter au canton" }.into()
            }),
            Tool::Sensors => {
                if self.sensor_under(&net, hover).is_some() {
                    Some("Retirer ce détecteur".into())
                } else {
                    world
                        .and_then(|w| net.locate(w, (14.0 / self.cam.scale).max(10.0)))
                        .map(|_| "Poser un détecteur ici".into())
                }
            }
            Tool::Drive => {
                if train_under.is_some() {
                    Some("Sélectionner ce train".into())
                } else if signal_under.is_some() {
                    Some("Fermer / ouvrir ce signal".into())
                } else if turnout_under.is_some_and(|id| net.nodes[&id].bridge) {
                    Some("Tourner le pont : vers la voie cliquée, ou à la suivante".into())
                } else if let Some(id) = turnout_under {
                    Some(match self.layout.control.motor(id) {
                        Some(m) if !m.name.is_empty() => format!("Basculer « {} » (adresse {})", m.name, m.address),
                        Some(m) => format!("Basculer l'aiguillage {}", m.address),
                        None => "Basculer l'aiguillage".into(),
                    })
                } else {
                    None
                }
            }
        };
        if let (Some(h), Some(text)) = (hover, hint) {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            let g = painter.layout_no_wrap(text, FontId::proportional(12.0), pal.text);
            let r = egui::Rect::from_min_size(h + UVec2::new(14.0, 18.0), g.size()).expand2(UVec2::new(8.0, 5.0));
            painter.rect(r, 6.0, pal.card, Stroke::new(1.0, pal.border), StrokeKind::Inside);
            painter.galley(r.min + UVec2::new(8.0, 5.0), g, pal.text);
        }

        if self.layout.parts.is_empty() {
            painter.text(
                resp.rect.center(),
                Align2::CENTER_CENTER,
                "Aucune voie : passez en mode Construire pour tracer un réseau",
                FontId::proportional(15.0),
                pal.text_weak,
            );
        } else if self.sim.trains.is_empty() && self.tool == Tool::Drive {
            painter.text(
                resp.rect.center_top() + UVec2::new(0.0, 24.0),
                Align2::CENTER_TOP,
                "Ajoutez un train dans le panneau de gauche, puis cliquez sur la voie",
                FontId::proportional(14.0),
                pal.text_weak,
            );
        }
    }

    pub(super) fn draw_signal(
        &self,
        painter: &egui::Painter,
        foot: Vec2,
        dir: Vec2,
        aspect: Aspect,
        hot: bool,
        alpha: f32,
    ) {
        let c = self.cam.to_screen(foot);
        let r = (self.cam.scale as f32 * 6.0).clamp(4.0, 9.0);
        // mast toward the back, lamp in front
        let back = self.cam.to_screen(foot - dir * 14.0);
        painter.line_segment([back, c], Stroke::new(2.0, Color32::from_gray(60).gamma_multiply(alpha)));
        painter.circle(
            c,
            r,
            aspect_color(aspect).gamma_multiply(alpha),
            Stroke::new(
                if hot { 2.5 } else { 1.5 },
                if hot { self.pal.accent } else { Color32::from_gray(30).gamma_multiply(alpha) },
            ),
        );
    }

    /// Demo state: signals and two trains running on the current layout.
    pub(super) fn demo_trains(&mut self) {
        if self.layout.parts.is_empty() {
            return;
        }
        self.set_mode(Mode::Operate);
        let net = self.network().clone();
        let plain: Vec<PartId> =
            self.layout.parts.iter().map(|p| p.id).filter(|id| net.nodes[id].positions == 1).collect();
        let n = plain.len();
        for k in [0, n / 4, n / 2, 3 * n / 4] {
            let id = plain[k];
            if let Some(to) = net.nodes[&id].paths[0].to {
                self.layout.toggle_signal(id, to);
            }
        }
        self.rev += 1;
        let net = self.network().clone();
        for (k, cars, kmh) in [(2, 3, 90.0), (n / 2 + 2, 2, 50.0)] {
            let Some(p) = self.layout.part(plain[k.min(n - 1)]) else { continue };
            let at = self.layout.world_segments(p)[0].point_at(5.0);
            if let Ok(id) = self.sim.place(&net, at, cars) {
                let t = self.sim.train_mut(id).unwrap();
                if !t.trail[0].forward {
                    t.reverse(&net);
                }
                t.set_speed = t.mm_s(kmh);
                self.selected_train = Some(id);
            }
        }
        for _ in 0..300 {
            self.sim.step(&net, &self.layout.signals, 0.02);
        }
        self.playing = true;
    }

    pub(super) fn operate_status(&self) -> String {
        if let Some(s) = self.control_status() {
            return s;
        }
        match self.tool {
            Tool::PlaceTrain => "Cliquez sur la voie pour poser le train · Échap : annuler".into(),
            Tool::Signals => {
                "Cliquez sur un raccord pour poser un signal, sur un signal pour le retirer · Échap : terminer".into()
            }
            Tool::Drive | Tool::Blocks | Tool::Sensors => {
                let n = self.sim.trains.len();
                if self.electric() == System::Analog {
                    return format!(
                        "{n} train{} · Espace : marche/pause · vitesse et sens aux régulateurs, à droite · clic : aiguillage ou signal",
                        plural(n)
                    );
                }
                format!(
                    "{n} train{} · Espace : marche/pause · ↑/↓ : vitesse · R : inverser · clic : aiguillage ou signal",
                    plural(n)
                )
            }
        }
    }
}
