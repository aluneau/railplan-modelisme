//! Operating mode: run trains, throw turnouts, set signals.

use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
use crate::library::Named as _;
use crate::render::{self, PartLook};
use egui::{Align2, Color32, FontId, Pos2, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use geom::Vec2;
use model::SignalLook;
use model::network::Network;
use model::power::System;
use model::sim::{Aspect, Sim, Status, signal_marker};
use model::{EndRef, PartId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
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
    /// Put a route button on the plan.
    Buttons,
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

/// How far the arm of a semaphore is raised, in radians. It takes a moment to move.
pub(super) fn arm_raised(ctx: &egui::Context, view: &str, foot: Vec2, aspect: Aspect) -> f32 {
    let quarter = std::f32::consts::FRAC_PI_2;
    let to = match aspect {
        Aspect::Stop => 0.0,
        Aspect::Caution => quarter / 2.0,
        Aspect::Clear => quarter,
    };
    let id = egui::Id::unique(("semaphore", view, foot.x.round() as i64, foot.y.round() as i64));
    ctx.animate_value_with_time(id, to, 0.4)
}

/// Running trains: what moves, and what is chosen.
pub struct RunUi {
    pub tool: Tool,
    pub sim: Sim,
    pub net: Network,
    pub net_rev: u64,
    pub playing: bool,
    pub time_factor: f64,
    pub new_cars: usize,
    pub selected: Option<u32>,
    /// The train last taken off the track, to put it back.
    pub removed: Option<model::sim::Train>,
    /// Trains saved in the layout have been put on the track.
    pub restored: bool,
    pub bridge_anim: Vec<(PartId, model::sim::BridgeMove, f64)>,
}

impl Default for RunUi {
    fn default() -> Self {
        RunUi {
            tool: Tool::Drive,
            sim: Sim::default(),
            net: Network::default(),
            net_rev: u64::MAX,
            playing: false,
            time_factor: 1.0,
            new_cars: 3,
            selected: None,
            removed: None,
            restored: false,
            bridge_anim: Vec::new(),
        }
    }
}

impl RailApp {
    /// The track network, rebuilt when the layout changed.
    pub(super) fn network(&mut self) -> &Network {
        if self.run.net_rev != self.rev || self.run.net.nodes.len() != self.layout.parts.len() {
            self.analysis();
            self.run.net = Network::build(&self.layout, &self.analysis);
            self.run.net_rev = self.rev;
            self.run.sim.sync(&self.run.net);
            if !self.run.restored {
                self.run.restored = true;
                self.run.sim.set_turnouts(&self.run.net, &std::mem::take(&mut self.layout.turnouts));
                let saved = std::mem::take(&mut self.layout.trains);
                let lost = self.run.sim.restore(&self.run.net, &saved);
                if lost > 0 {
                    self.notify(
                        if lost == 1 {
                            lang::tr!(
                                "Un train n'a pas pu être replacé sur la voie",
                                "One train could not be put back on the track",
                                "Ein Zug konnte nicht wieder auf das Gleis gesetzt werden"
                            )
                            .to_owned()
                        } else {
                            lang::trf!(
                                "{lost} trains n'ont pas pu être replacés sur la voie",
                                "{lost} trains could not be put back on the track",
                                "{lost} Züge konnten nicht wieder auf das Gleis gesetzt werden"
                            )
                        },
                        super::ToastKind::Info,
                    );
                }
            }
        }
        &self.run.net
    }

    pub(super) fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.run.tool = Tool::Drive;
        self.selection.clear();
        self.build.active_end = None;
        self.build.drag = None;
        self.relief.edit = None;
        self.decor.sel = None;
        self.set_decor_tool(super::decor_mode::DecorTool::Select);
        self.stop_shaping();
        self.fit_pending = true;
        if mode != Mode::Operate {
            self.run.playing = false;
        }
    }

    /// Advance the trains; called once per frame.
    pub(super) fn tick(&mut self, ctx: &egui::Context) {
        if self.mode != Mode::Operate {
            return;
        }
        self.network();
        if self.run.playing && !self.run.sim.trains.is_empty() && !self.filming() {
            let dt = (ctx.input(|i| i.stable_dt) as f64).min(0.1) * self.run.time_factor;
            let n = (dt / 0.02).ceil().max(1.0) as usize;
            for _ in 0..n {
                self.drive_power();
                self.run.sim.step(&self.run.net, &self.layout.signals, dt / n as f64);
                self.ctl.watch.update(&self.layout.control, &self.run.net, &self.run.sim, true);
            }
            ctx.request_repaint();
        } else {
            self.drive_power();
            self.run.sim.update_signals(&self.run.net, &self.layout.signals);
            self.ctl.watch.update(&self.layout.control, &self.run.net, &self.run.sim, false);
        }
    }

    pub(super) fn operate_shortcuts(&mut self, ctx: &egui::Context) {
        let none = egui::Modifiers::NONE;
        let take = |k: egui::Key| ctx.input_mut(|i| i.consume_key(none, k));
        if take(egui::Key::Space) {
            self.run.playing = !self.run.playing;
        }
        if take(egui::Key::Escape) {
            self.run.tool = Tool::Drive;
        }
        if take(egui::Key::F) {
            self.see_all();
        }
        let Some(id) = self.run.selected else { return };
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
        let Some(t) = self.run.sim.train_mut(id) else { return };
        let before = t.set_speed;
        if take(egui::Key::ArrowUp) {
            t.set_speed = t.mm_s((t.kmh(t.set_speed) + SPEED_STEP_KMH).min(MAX_KMH));
        }
        if take(egui::Key::ArrowDown) {
            t.set_speed = t.mm_s((t.kmh(t.set_speed) - SPEED_STEP_KMH).max(0.0));
        }
        self.saving.trains_touched |= t.set_speed != before;
        if take(egui::Key::Delete) || take(egui::Key::Backspace) {
            self.remove_train(id);
        }
    }

    /// Take a train off the track; it can be put back from the panel.
    pub(super) fn remove_train(&mut self, id: u32) {
        self.run.removed = self.run.sim.trains.iter().find(|t| t.id == id).cloned();
        self.run.sim.remove(id);
        if self.run.selected == Some(id) {
            self.run.selected = None;
        }
        self.rev += 1;
    }

    fn put_train_back(&mut self) {
        let Some(t) = self.run.removed.take() else { return };
        let net = self.network().clone();
        match self.run.sim.put_back(&net, t.clone()) {
            Ok(id) => {
                self.run.selected = Some(id);
                self.rev += 1;
            }
            Err(e) => {
                self.run.removed = Some(t);
                self.notify(e, super::ToastKind::Error);
            }
        }
    }

    // ------------------------------------------------------------------ panel

    pub(super) fn operate_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.add_space(4.0);
        ui.label(bold(lang::tr!("Exploitation", "Operation", "Fahrbetrieb")).size(18.0));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (label, tip) = if self.run.playing {
                (
                    "⏸  Pause",
                    lang::tr!("Figer les trains (Espace)", "Freeze the trains (Space)", "Züge anhalten (Leertaste)"),
                )
            } else {
                (
                    lang::tr!("▶  Démarrer", "▶  Start", "▶  Start"),
                    lang::tr!(
                        "Faire rouler les trains (Espace)",
                        "Run the trains (Space)",
                        "Züge fahren lassen (Leertaste)"
                    ),
                )
            };
            let b =
                egui::Button::new(bold(label).color(Color32::WHITE)).fill(pal.accent).min_size(UVec2::new(120.0, 30.0));
            if ui.add(b).on_hover_text(tip).clicked() {
                self.run.playing = !self.run.playing;
            }
            egui::ComboBox::from_id_salt("time")
                .width(60.0)
                .selected_text(format!("×{}", self.run.time_factor))
                .show_named(ui, lang::tr!("Vitesse du temps", "Speed of time", "Zeitablauf"), |ui| {
                    for f in [0.5, 1.0, 2.0, 4.0] {
                        ui.selectable_value(&mut self.run.time_factor, f, format!("×{f}"));
                    }
                })
                .response
                .on_hover_text(lang::tr!(
                    "Vitesse de la simulation",
                    "Speed of the simulation",
                    "Geschwindigkeit der Simulation"
                ));
        });
        if self.run.playing && !self.run.sim.trains.is_empty() && self.no_volts() {
            ui.label(
                RichText::new(lang::tr!(
                    "Montez un régulateur, à droite, pour faire avancer les trains.",
                    "Turn up a throttle, on the right, to move the trains.",
                    "Drehen Sie rechts einen Fahrregler auf, damit die Züge fahren."
                ))
                .small()
                .color(pal.accent),
            );
        }

        if self.layout.parts.is_empty() {
            ui.add_space(12.0);
            ui.label(
                RichText::new(lang::tr!(
                    "Construisez d'abord un réseau : les trains roulent sur la voie posée.",
                    "Build a layout first: trains run on the track you lay.",
                    "Bauen Sie zuerst eine Anlage: Die Züge fahren auf den verlegten Gleisen."
                ))
                .color(pal.text_weak),
            );
            return;
        }

        // ---- trains
        super::RailApp::section(ui, &pal, lang::tr!("Trains", "Trains", "Züge"));
        let net = self.network().clone();
        let mut remove = None;
        let mut turn = None;
        let mut cut = None;
        let mut flip = None;
        let mut join = None;
        let partner = self.run.selected.and_then(|id| Some((id, self.run.sim.coupling_partner(&net, id)?)));
        let system = self.electric();
        // fixed width: the cards must not push the panel wider
        let card_w = ui.available_width() - 18.0;
        for t in &mut self.run.sim.trains {
            let selected = self.run.selected == Some(t.id);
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
                            let tip = lang::tr!(
                                "Le prendre et le reposer au même endroit, dans l'autre sens",
                                "Lift it and put it back in the same place, the other way round",
                                "Zug abheben und an derselben Stelle andersherum aufsetzen"
                            );
                            if ui
                                .button(lang::tr!("Retourner le train", "Turn the train round", "Zug umdrehen"))
                                .on_hover_text(tip)
                                .clicked()
                            {
                                flip = Some((t.id, None));
                            }
                        }
                        if let Some((_, other)) = partner.filter(|p| p.0 == t.id && t.speed == 0.0) {
                            let tip = lang::tr!(
                                "Un autre train est juste à côté : n'en faire qu'un",
                                "Another train is right next to it: make one of both",
                                "Ein anderer Zug steht direkt daneben: aus beiden einen machen"
                            );
                            if ui.button(lang::tr!("Atteler", "Couple", "Kuppeln")).on_hover_text(tip).clicked() {
                                join = Some((t.id, other));
                            }
                        }
                        if !t.has_engine() {
                            let text = lang::tr!(
                                "Sans locomotive : approchez-en une, puis attelez.",
                                "No locomotive: bring one near, then couple.",
                                "Ohne Lokomotive: Fahren Sie eine heran, dann kuppeln."
                            );
                            ui.label(RichText::new(text).small().color(pal.text_weak));
                            if ui.button(lang::tr!("Retirer", "Remove", "Entfernen")).clicked() {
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
                            RichText::new(lang::trf!(
                                "{} · vitesse actuelle {:.0} km/h",
                                "{} · current speed {:.0} km/h",
                                "{0} · aktuelle Geschwindigkeit {1:.0} km/h",
                                t.status.label(),
                                t.speed_kmh()
                            ))
                            .small()
                            .color(color),
                        );
                        if system == System::Analog {
                            // the track decides, not the driver
                            ui.label(
                                RichText::new(lang::tr!(
                                    "Vitesse et sens : au régulateur du circuit (à droite).",
                                    "Speed and direction: on the circuit's throttle (on the right).",
                                    "Geschwindigkeit und Richtung: am Fahrregler des Stromkreises (rechts)."
                                ))
                                .small()
                                .color(pal.text_weak),
                            );
                            if ui.button(lang::tr!("Retirer", "Remove", "Entfernen")).clicked() {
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
                            .on_hover_text(lang::tr!(
                                "Vitesse demandée, à l'échelle (↑/↓)",
                                "Speed wanted, to scale (↑/↓)",
                                "Gewünschte Geschwindigkeit, maßstäblich (↑/↓)"
                            ));
                        if s.changed() {
                            t.set_speed = t.mm_s(kmh);
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .button(lang::tr!("⇄ Inverser", "⇄ Reverse", "⇄ Umkehren"))
                                .on_hover_text(lang::tr!(
                                    "Changer de sens (R)",
                                    "Change direction (R)",
                                    "Fahrtrichtung wechseln (R)"
                                ))
                                .clicked()
                            {
                                turn = Some(t.id);
                            }
                            if ui.button(lang::tr!("■ Arrêt", "■ Stop", "■ Halt")).clicked() {
                                t.set_speed = 0.0;
                            }
                            if ui.button(lang::tr!("Retirer", "Remove", "Entfernen")).clicked() {
                                remove = Some(t.id);
                            }
                        });
                        if system == System::Dcc {
                            Self::decoder_row(ui, t);
                        }
                    });
                })
                .response;
            self.saving.trains_touched |= before != (t.set_speed, t.decoder);
            if r.clicked() {
                self.run.selected = Some(t.id);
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
            match self.run.sim.turn_round(&net, id, k) {
                Ok(()) => self.rev += 1,
                Err(e) => self.notify(e, ToastKind::Info),
            }
        }
        let done = match (cut, join) {
            (Some((id, k)), _) => Some(
                self.run
                    .sim
                    .uncouple(&net, id, k)
                    .map(|_| (id, lang::tr!("Train dételé", "Train uncoupled", "Zug abgekuppelt"))),
            ),
            (_, Some((id, other))) => Some(
                self.run
                    .sim
                    .couple(&net, id, other)
                    .map(|id| (id, lang::tr!("Trains attelés", "Trains coupled", "Züge gekuppelt"))),
            ),
            _ => None,
        };
        match done {
            Some(Ok((id, msg))) => {
                self.run.selected = Some(id);
                self.rev += 1;
                self.notify(msg, ToastKind::Success);
            }
            Some(Err(e)) => self.notify(e, ToastKind::Error),
            None => {}
        }
        if let Some(name) = self.run.removed.as_ref().map(|t| t.name.clone()) {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang::trf!("{name} retiré", "{name} taken away", "{name} entfernt"))
                        .small()
                        .color(pal.text_weak),
                );
                if ui
                    .small_button(lang::tr!("Remettre", "Put back", "Zurücksetzen"))
                    .on_hover_text(lang::tr!(
                        "Le remettre où il était",
                        "Put it back where it was",
                        "Wieder dorthin setzen, wo er stand"
                    ))
                    .clicked()
                {
                    self.put_train_back();
                }
            });
        }
        self.compose_ui(ui);
        if self.run.tool == Tool::PlaceTrain {
            ui.label(
                RichText::new(lang::tr!(
                    "Cliquez sur la voie pour y poser le train.",
                    "Click the track to put the train on it.",
                    "Klicken Sie auf das Gleis, um den Zug daraufzusetzen."
                ))
                .small()
                .color(pal.accent),
            );
        }

        // ---- signals
        super::RailApp::section(ui, &pal, lang::tr!("Signaux", "Signals", "Signale"));
        let n = self.layout.signals.len();
        ui.label(
            RichText::new(if n == 0 {
                lang::tr!("Aucun signal : les trains ne s'arrêtent qu'en bout de voie ou derrière un autre train.", "No signal: trains only stop at the end of the track or behind another train.", "Kein Signal: Züge halten nur am Gleisende oder hinter einem anderen Zug.").to_owned()
            } else {
                lang::trf!(
                    "{n} {} automatique{}. Rouge : un train avant le signal suivant · jaune : le signal suivant est rouge.", "{n} automatic {0}{1:.0}. Red: a train before the next signal · yellow: the next signal is red.", "{n} [[automatisches Signal|automatische Signale]]. Rot: ein Zug vor dem nächsten Signal · \
                     gelb: Das nächste Signal ist rot.{0:.0}{1:.0}",
                    if n > 1 { lang::tr!("signaux", "signals", "Signale") } else { "signal" },
                    plural(n)
                )
            })
            .small()
            .color(pal.text_weak),
        );
        let editing = self.run.tool == Tool::Signals;
        if ui
            .add(egui::Button::selectable(
                editing,
                lang::tr!("Poser / retirer des signaux", "Place / remove signals", "Signale setzen / entfernen"),
            ))
            .clicked()
        {
            self.run.tool = if editing { Tool::Drive } else { Tool::Signals };
        }
        if editing || !self.layout.signals.is_empty() {
            let mut look = self.layout.signal_look;
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut look, SignalLook::Light, lang::tr!("Lumineux", "Lights", "Lichtsignale"));
                ui.selectable_value(
                    &mut look,
                    SignalLook::Semaphore,
                    lang::tr!("Sémaphores", "Semaphores", "Formsignale"),
                )
                .on_hover_text(lang::tr!(
                    "Bras horizontal : arrêt · levé à moitié : prudence · dressé : voie libre",
                    "Arm level: stop · half raised: caution · upright: clear",
                    "Flügel waagerecht: Halt · halb gehoben: Vorsicht · senkrecht: freie Fahrt"
                ));
            });
            if look != self.layout.signal_look {
                self.edit(|l| l.signal_look = look);
            }
        }
        if editing {
            ui.label(
                RichText::new(lang::tr!(
                    "Cliquez sur un raccord entre deux rails, du côté d'où arrivent les trains.",
                    "Click a joint between two rails, on the side the trains come from.",
                    "Klicken Sie eine Verbindung zwischen zwei Gleisen an, auf der Seite, von der die Züge \
                     kommen."
                ))
                .small()
                .color(pal.accent),
            );
        }
        if self.layout.signals.iter().any(|s| s.closed)
            && ui
                .small_button(lang::tr!("Ouvrir tous les signaux", "Open all signals", "Alle Signale öffnen"))
                .clicked()
        {
            self.layout.signals.iter_mut().for_each(|s| s.closed = false);
            self.rev += 1;
        }

        // ---- turnouts
        super::RailApp::section(ui, &pal, lang::tr!("Aiguillages", "Turnouts", "Weichen"));
        let turnouts = net.nodes.values().filter(|n| n.positions > 1 && !n.bridge).count();
        let bridges = net.nodes.values().filter(|n| n.bridge).count();
        ui.label(
            RichText::new(if turnouts == 0 {
                lang::tr!(
                    "Aucun aiguillage sur ce réseau.",
                    "No turnout on this layout.",
                    "Keine Weiche auf dieser Anlage."
                )
                .to_owned()
            } else {
                lang::trf!(
                    "{turnouts} aiguillage{}. Cliquez dessus pour le basculer ; l'itinéraire actif est surligné.",
                    "{turnouts} turnout{}. Click one to throw it; the active route is highlighted.",
                    "{turnouts} [[Weiche|Weichen]]. Klick stellt sie um; der aktive Fahrweg ist \
                     hervorgehoben.{0:.0}",
                    plural(turnouts)
                )
            })
            .small()
            .color(pal.text_weak),
        );
        if turnouts > 0
            && ui.button(lang::tr!("Tout en voie directe", "All set straight", "Alle auf gerade stellen")).clicked()
        {
            let busy: Vec<PartId> = self.run.sim.trains.iter().flat_map(|t| t.parts().collect::<Vec<_>>()).collect();
            self.run.sim.positions.retain(|p, _| busy.contains(p) || net.nodes.get(p).is_some_and(|n| n.bridge));
        }
        if bridges > 0 {
            super::RailApp::section(
                ui,
                &pal,
                lang::tr!("Plaques et ponts", "Turntables and traversers", "Drehscheiben und Schiebebühnen"),
            );
            ui.label(
                RichText::new(
                    lang::tr!("Cliquez près d'une voie de la fosse pour y amener le pont, ou au milieu pour passer à la suivante. \
                     Une locomotive entièrement sur le pont tourne avec lui ; cliquez la voie où pointe déjà le pont \
                     pour lui faire faire demi-tour.", "Click near a track of the pit to bring the bridge there, or in the middle to go to the next \
one. A locomotive wholly on the bridge turns with it; click the track the bridge already \
points to and it turns right round.", "Klicken Sie nahe an ein Gleis der Grube, um die Bühne dorthin zu bringen, oder in die Mitte \
                      für das nächste. Eine Lokomotive, die ganz auf der Bühne steht, dreht sich mit; klicken Sie \
                      das Gleis an, auf das die Bühne schon zeigt, dreht sie sich ganz herum."),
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
                let name = if v.name.is_empty() { v.kind.label() } else { &v.name };
                // which way it faces: the front of the train is on the left
                let (c, s) = (chip.center(), if v.turned { -1.0 } else { 1.0 });
                let tip = [UVec2::new(-4.0 * s, 0.0), UVec2::new(2.5 * s, -3.5), UVec2::new(2.5 * s, 3.5)];
                let ink = Color32::from_white_alpha(200);
                ui.painter().add(egui::Shape::convex_polygon(tip.map(|d| c + d).to_vec(), ink, Stroke::NONE));
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        lang::trf!("Retourner {name} {}", "Turn {name} round {}", "{name} {0} umdrehen", k + 1),
                    )
                });
                if resp
                    .on_hover_text(lang::trf!(
                        "{name} · clic : retourner",
                        "{name} · click: turn round",
                        "{name} · Klick: umdrehen"
                    ))
                    .clicked()
                {
                    done = Some(Chip::Turn(k));
                }
                if k + 1 < t.consist.len() {
                    let b = egui::Button::new(RichText::new("✂").color(pal.text_weak)).min_size(UVec2::splat(22.0));
                    let r = ui
                        .add_enabled(t.speed == 0.0, b)
                        .on_hover_text(lang::tr!("Dételer ici", "Uncouple here", "Hier abkuppeln"))
                        .on_disabled_hover_text(lang::tr!(
                            "Arrêtez d'abord le train pour le dételer",
                            "Stop the train first to uncouple it",
                            "Halten Sie den Zug zum Abkuppeln zuerst an"
                        ));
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
            self.run.sim.trains.iter().find_map(|t| {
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

        match self.run.tool {
            Tool::Blocks | Tool::Sensors => self.control_click(net, w, part_under, hover),
            Tool::Buttons => self.place_button(net, w),
            Tool::PlaceTrain => match self.place_next_train(net, w) {
                Ok(id) => {
                    self.run.selected = Some(id);
                    self.rev += 1;
                    self.run.tool = Tool::Drive;
                    self.notify(
                        lang::tr!(
                            "Train posé — réglez sa vitesse à gauche, puis ▶ Démarrer",
                            "Train placed — set its speed on the left, then ▶ Start",
                            "Zug aufgesetzt — links Geschwindigkeit einstellen, dann ▶ Start"
                        ),
                        ToastKind::Success,
                    );
                }
                Err(e) => self.notify(e, ToastKind::Error),
            },
            Tool::Signals => {
                if let Some(i) = signal_under {
                    let s = self.layout.signals[i].clone();
                    self.edit(|l| l.toggle_signal(s.part, s.end));
                    self.notify(lang::tr!("Signal retiré", "Signal removed", "Signal entfernt"), ToastKind::Info);
                } else if let Some(e) = self.joint_under(w) {
                    self.edit(|l| l.toggle_signal(e.part, e.end));
                    self.notify(lang::tr!("Signal posé", "Signal placed", "Signal gesetzt"), ToastKind::Success);
                } else {
                    self.notify(
                        lang::tr!(
                            "Cliquez près d'un raccord entre deux rails",
                            "Click near a joint between two rails",
                            "Klicken Sie nahe an eine Verbindung zwischen zwei Gleisen"
                        ),
                        ToastKind::Info,
                    );
                }
            }
            Tool::Drive => {
                if let Some(id) = self.button_under(hover) {
                    self.press_button(net, id);
                } else if let Some(id) = train_under {
                    self.run.selected = Some(id);
                } else if let Some(i) = signal_under {
                    let s = &mut self.layout.signals[i];
                    s.closed = !s.closed;
                    let msg = if s.closed {
                        lang::tr!("Signal fermé (arrêt imposé)", "Signal closed (stop)", "Signal geschlossen (Halt)")
                    } else {
                        lang::tr!("Signal rendu automatique", "Signal automatic again", "Signal wieder automatisch")
                    };
                    self.rev += 1;
                    self.notify(msg, ToastKind::Info);
                } else if let Some(id) = turnout_under.filter(|id| net.nodes[id].bridge) {
                    self.click_table(net, id, w, now);
                } else if let Some(id) = turnout_under {
                    self.throw_turnout(net, id);
                } else {
                    self.run.selected = None;
                }
            }
        }
        self.run.sim.update_signals(net, &self.layout.signals);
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
        if !self.drag_buttons(&resp) && resp.dragged() {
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
            let look = if turnout_under == Some(p.id) && self.run.tool == Tool::Drive && train_under.is_none() {
                PartLook { halo: Some(pal.accent.gamma_multiply(0.25)), alpha: 1.0, ..PartLook::NORMAL }
            } else {
                PartLook::NORMAL
            };
            let def = self.layout.def_of(p);
            if def.mover.is_some() {
                let lag = self.bridge_lag(p.id, now).unwrap_or(geom::Pose::IDENTITY);
                let route = self.run.sim.position(p.id);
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
            let pos = self.run.sim.position(id);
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
        if self.run.tool == Tool::Signals {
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
                let a = self.run.sim.aspect(s.part, s.end);
                self.draw_signal(&painter, p, dir, a, signal_under == Some(i), 1.0);
                if s.closed {
                    let c = self.cam.to_screen(p);
                    painter.text(
                        c + UVec2::new(0.0, -14.0),
                        Align2::CENTER_BOTTOM,
                        lang::tr!("fermé", "closed", "geschlossen"),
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
        for t in &self.run.sim.trains {
            let selected = self.run.selected == Some(t.id);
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

        self.draw_buttons(&painter, hover);

        // pointer hints
        let hint: Option<String> = match self.run.tool {
            Tool::PlaceTrain => world
                .and_then(|w| net.locate(w, 25.0))
                .map(|_| lang::tr!("Poser le train ici", "Put the train here", "Zug hier aufsetzen").into()),
            Tool::Signals => None,
            Tool::Buttons => Some(lang::tr!("Poser le bouton ici", "Put the button here", "Taste hier setzen").into()),
            Tool::Blocks => part_under.map(|p| {
                let inside = self
                    .ctl
                    .block_edit
                    .and_then(|b| self.layout.control.block(b))
                    .is_some_and(|b| b.parts.contains(&p));
                if inside {
                    lang::tr!("Retirer du canton", "Take out of the block", "Aus dem Block entfernen")
                } else {
                    lang::tr!("Ajouter au canton", "Add to the block", "Zum Block hinzufügen")
                }
                .into()
            }),
            Tool::Sensors => {
                if self.sensor_under(&net, hover).is_some() {
                    Some(lang::tr!("Retirer ce détecteur", "Remove this detector", "Diesen Melder entfernen").into())
                } else {
                    world.and_then(|w| net.locate(w, (14.0 / self.cam.scale).max(10.0))).map(|_| {
                        lang::tr!("Poser un détecteur ici", "Place a detector here", "Hier einen Melder setzen").into()
                    })
                }
            }
            Tool::Drive => {
                if self.button_under(hover).is_some() {
                    Some(
                        lang::tr!(
                            "Allumer ou éteindre cet itinéraire",
                            "Switch this route on or off",
                            "Diese Fahrstraße ein- oder ausschalten"
                        )
                        .into(),
                    )
                } else if train_under.is_some() {
                    Some(lang::tr!("Sélectionner ce train", "Select this train", "Diesen Zug wählen").into())
                } else if signal_under.is_some() {
                    Some(
                        lang::tr!(
                            "Fermer / ouvrir ce signal",
                            "Close / open this signal",
                            "Dieses Signal schließen / öffnen"
                        )
                        .into(),
                    )
                } else if turnout_under.is_some_and(|id| net.nodes[&id].bridge) {
                    Some(
                        lang::tr!(
                            "Tourner le pont : vers la voie cliquée, ou à la suivante",
                            "Turn the bridge: to the track clicked, or to the next",
                            "Bühne bewegen: zum angeklickten Gleis oder zum nächsten"
                        )
                        .into(),
                    )
                } else if let Some(id) = turnout_under {
                    Some(match self.layout.control.motor(id) {
                        Some(m) if !m.name.is_empty() => {
                            lang::trf!(
                                "Basculer « {} » (adresse {})",
                                "Throw “{}” (address {})",
                                "„{0}“ stellen (Adresse {1})",
                                m.name,
                                m.address
                            )
                        }
                        Some(m) => {
                            lang::trf!("Basculer l'aiguillage {}", "Throw turnout {}", "Weiche {0} stellen", m.address)
                        }
                        None => lang::tr!("Basculer l'aiguillage", "Throw the turnout", "Weiche stellen").into(),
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
                lang::tr!(
                    "Aucune voie : passez en mode Construire pour tracer un réseau",
                    "No track: go to Build mode to lay some",
                    "Kein Gleis: Wechseln Sie in den Modus Bauen, um welches zu verlegen"
                ),
                FontId::proportional(15.0),
                pal.text_weak,
            );
        } else if self.run.sim.trains.is_empty() && self.run.tool == Tool::Drive {
            painter.text(
                resp.rect.center_top() + UVec2::new(0.0, 24.0),
                Align2::CENTER_TOP,
                lang::tr!(
                    "Ajoutez un train dans le panneau de gauche, puis cliquez sur la voie",
                    "Add a train in the left panel, then click the track",
                    "Fügen Sie links einen Zug hinzu, dann klicken Sie auf das Gleis"
                ),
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
        if self.layout.signal_look == SignalLook::Semaphore {
            let raised = arm_raised(painter.ctx(), "2d", foot, aspect);
            return self.draw_semaphore(painter, c, dir, r, raised, aspect, hot, alpha);
        }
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

    /// The mast laid flat on the plan, as the driver sees it: the arm is on the right.
    #[allow(clippy::too_many_arguments)]
    fn draw_semaphore(
        &self,
        painter: &egui::Painter,
        pivot: Pos2,
        dir: Vec2,
        r: f32,
        raised: f32,
        aspect: Aspect,
        hot: bool,
        alpha: f32,
    ) {
        let up = UVec2::new(dir.x as f32, -dir.y as f32);
        let right = UVec2::new(-up.y, up.x);
        let ink = if hot { self.pal.accent } else { Color32::from_gray(45) }.gamma_multiply(alpha);
        let foot = pivot - up * (3.0 * r);
        painter.line_segment([foot, pivot + up * (0.6 * r)], Stroke::new(if hot { 3.0 } else { 2.0 }, ink));
        painter.line_segment([foot - right * (0.7 * r), foot + right * (0.7 * r)], Stroke::new(2.0, ink));
        let along = right * raised.cos() + up * raised.sin();
        let across = UVec2::new(-along.y, along.x);
        let blade = |a: f32, b: f32, w: f32| {
            vec![
                pivot + along * a - across * w,
                pivot + along * b - across * w,
                pivot + along * b + across * w,
                pivot + along * a + across * w,
            ]
        };
        let (len, w) = (3.4 * r, 0.42 * r);
        let red = aspect_color(Aspect::Stop).gamma_multiply(alpha);
        painter.add(egui::Shape::convex_polygon(blade(0.0, len, w), red, Stroke::new(1.0, ink)));
        let white = Color32::WHITE.gamma_multiply(alpha);
        painter.add(egui::Shape::convex_polygon(blade(0.62 * len, 0.8 * len, w), white, Stroke::NONE));
        painter.circle(pivot, 0.6 * r, aspect_color(aspect).gamma_multiply(alpha), Stroke::new(1.5, ink));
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
            if let Ok(id) = self.run.sim.place(&net, at, cars) {
                let t = self.run.sim.train_mut(id).unwrap();
                if !t.trail[0].forward {
                    t.reverse(&net);
                }
                t.set_speed = t.mm_s(kmh);
                self.run.selected = Some(id);
            }
        }
        for _ in 0..300 {
            self.run.sim.step(&net, &self.layout.signals, 0.02);
        }
        self.run.playing = true;
    }

    pub(super) fn operate_status(&self) -> String {
        if let Some(s) = self.control_status() {
            return s;
        }
        match self.run.tool {
            Tool::PlaceTrain => lang::tr!(
                "Cliquez sur la voie pour poser le train · Échap : annuler",
                "Click the track to place the train · Esc: cancel",
                "Gleis anklicken, um den Zug aufzusetzen · Esc: abbrechen"
            )
            .into(),
            Tool::Signals => lang::tr!(
                "Cliquez sur un raccord pour poser un signal, sur un signal pour le retirer · Échap : terminer",
                "Click a joint to place a signal, a signal to remove it · Esc: finish",
                "Verbindung anklicken, um ein Signal zu setzen, Signal anklicken, um es zu entfernen · Esc: \
                 fertig"
            )
            .into(),
            Tool::Buttons => lang::tr!(
                "Cliquez sur le plan pour poser le bouton · Échap : annuler",
                "Click the plan to place the button · Esc: cancel",
                "Plan anklicken, um die Taste zu setzen · Esc: abbrechen"
            )
            .into(),
            Tool::Drive | Tool::Blocks | Tool::Sensors => {
                let n = self.run.sim.trains.len();
                if self.electric() == System::Analog {
                    return lang::trf!(
                        "{n} train{} · Espace : marche/pause · vitesse et sens aux régulateurs, à droite · clic : aiguillage ou signal",
                        "{n} train{} · Space: start/pause · speed and direction on the throttles, on the right · click: \
turnout or signal",
                        "{n} [[Zug|Züge]] · Leertaste: Start/Pause · Geschwindigkeit und Richtung rechts an den \
                         Fahrreglern · Klick: Weiche oder Signal{0:.0}",
                        plural(n)
                    );
                }
                lang::trf!(
                    "{n} train{} · Espace : marche/pause · ↑/↓ : vitesse · R : inverser · clic : aiguillage ou signal",
                    "{n} train{} · Space: start/pause · ↑/↓: speed · R: reverse · click: turnout or signal",
                    "{n} [[Zug|Züge]] · Leertaste: Start/Pause · ↑/↓: Geschwindigkeit · R: umkehren · Klick: \
                     Weiche oder Signal{0:.0}",
                    plural(n)
                )
            }
        }
    }
}
