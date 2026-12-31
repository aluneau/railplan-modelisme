//! The electrical side, for those who want it: off unless chosen in operating
//! mode. Circuits and their controllers (analog), command station and decoders
//! (DCC), what to insulate and where to connect wires, and wiring diagrams.

use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
use crate::library::Named as _;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use geom::Vec2;
use model::PartId;
use model::dcc::{MAX_LOCO, Steps};
use model::network::Network;
use model::power::{MAX_VOLTS, Power, System, Wiring, ZoneId, advice};
use model::sim::Train;
use model::wiring::{self, Action, Diagram, Ink, Item};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sheet {
    #[default]
    Supply,
    Loop,
    Turnout(PartId),
    Signal(usize),
}

#[derive(Default)]
pub struct PowerUi {
    pub power: Power,
    pub wiring: Wiring,
    key: Option<u64>,
    pub sheets: bool,
    pub sheet: Sheet,
    /// Turnout just thrown, until when its coil carries current.
    pulse: Option<(PartId, f64)>,
    /// One knob for every circuit.
    linked: bool,
    /// The supply cut itself off, as opposed to the user's emergency stop.
    fault: bool,
    /// Track of the row under the pointer, in the panel and in the diagrams window.
    pub glow: Vec<PartId>,
    sheet_glow: Vec<PartId>,
}

fn color(i: Ink) -> Color32 {
    let [r, g, b] = i.rgb();
    Color32::from_rgb(r, g, b)
}

impl RailApp {
    pub(super) fn electric(&self) -> System {
        self.layout.power.system
    }

    /// Give trains their current and orders; called at each frame of the operating mode.
    pub(super) fn drive_power(&mut self) {
        if self.electric() != System::Off && self.elec.key != Some(self.rev) {
            self.elec.wiring = Wiring::build(&self.layout, &self.run.net);
            self.elec.key = Some(self.rev);
        }
        let news = self.elec.power.drive(&self.layout.power, &self.elec.wiring, &self.run.net, &mut self.run.sim);
        if !news.is_empty() {
            let what = if self.electric() == System::Dcc {
                self.elec.fault = true;
                lang::tr!(
                    "Court-circuit ou surcharge : la centrale a coupé le courant",
                    "Short circuit or overload: the command station cut the power",
                    "Kurzschluss oder Überlast: Die Zentrale hat den Strom abgeschaltet"
                )
                .to_owned()
            } else {
                lang::trf!(
                    "Court-circuit : {} hors tension",
                    "Short circuit: {} is off",
                    "Kurzschluss: {0} ohne Strom",
                    news.join(", ")
                )
            };
            self.notify(what, ToastKind::Error);
        }
    }

    /// Change a train's direction, the way its supply allows.
    pub(super) fn reverse_train(&mut self, id: u32, net: &Network) {
        let system = self.electric();
        let Some(address) = self.run.sim.trains.iter().find(|t| t.id == id).map(|t| t.decoder.address) else { return };
        match system {
            System::Off => {
                if let Some(t) = self.run.sim.train_mut(id) {
                    // as on a real line: the locomotive stays at its end, and pushes
                    t.back_up(net);
                }
            }
            System::Analog => {
                self.notify(
                    lang::tr!(
                        "En analogique, le sens se change au régulateur du circuit",
                        "In analog, direction is changed on the circuit's throttle",
                        "Analog wird die Richtung am Fahrregler des Stromkreises gewechselt"
                    ),
                    ToastKind::Info,
                );
            }
            System::Dcc => {
                for t in self.run.sim.trains.iter_mut().filter(|t| t.decoder.address == address && t.has_engine()) {
                    t.back_up(net);
                    t.decoder.forward = !t.decoder.forward;
                }
            }
        }
    }

    fn set_knob(&mut self, id: ZoneId, volts: f64) {
        for z in self.elec.wiring.zones.iter().map(|z| z.id).filter(|z| *z == id || self.elec.linked) {
            self.elec.power.turn(z, volts);
        }
        // turning the knob is what starts the trains
        self.run.playing |= volts != 0.0;
    }

    /// ↑ and ↓ turn the knob of the circuit a train stands on, keeping its direction.
    pub(super) fn nudge_knob(&mut self, train: u32, by: f64) {
        let Some(at) = self.run.sim.trains.iter().find(|t| t.id == train).and_then(|t| t.trail.front()) else { return };
        let Some(id) = self.elec.wiring.zone_of(at.part).map(|z| z.id) else { return };
        let v = self.elec.power.volts_of(id);
        let way = if v < 0.0 { -1.0 } else { 1.0 };
        self.set_knob(id, way * (v.abs() + by).clamp(0.0, MAX_VOLTS));
    }

    /// Analog, with every knob at zero: nothing can move.
    pub(super) fn no_volts(&self) -> bool {
        self.electric() == System::Analog
            && self.elec.wiring.zones.iter().all(|z| self.elec.power.volts_of(z.id).abs() < 0.1)
    }

    /// Throw a turnout, telling its decoder in DCC.
    pub(super) fn throw_turnout(&mut self, net: &Network, id: PartId) {
        match self.run.sim.throw(net, id) {
            Ok(pos) => {
                if self.electric() == System::Dcc
                    && let Some(m) = self.layout.control.motor(id)
                {
                    let way = if pos == 0 {
                        lang::tr!("direct", "straight", "gerade")
                    } else {
                        lang::tr!("dévié", "diverging", "abzweigend")
                    };
                    self.elec.power.send_accessory(
                        m.address,
                        pos == 0,
                        lang::trf!("Aiguillage {} : {way}", "Turnout {}: {way}", "Weiche {0}: {way}", m.address),
                    );
                }
            }
            Err(e) => self.notify(e, ToastKind::Error),
        }
    }

    // ------------------------------------------------------------------ panel

    pub(super) fn power_panel(&mut self, ui: &mut Ui, net: &Network) {
        let pal = self.pal;
        Self::section(ui, &pal, lang::tr!("Électricité", "Electricity", "Elektrik"));
        let system = self.electric();
        ui.horizontal(|ui| {
            for (s, label, tip) in [
                (
                    System::Off,
                    lang::tr!("Sans", "None", "Ohne"),
                    lang::tr!(
                        "Les trains roulent sans s'occuper de l'électricité",
                        "Trains run without any thought for electricity",
                        "Züge fahren, ohne dass man sich um die Elektrik kümmert"
                    ),
                ),
                (
                    System::Analog,
                    lang::tr!("Analogique", "Analog", "Analog"),
                    lang::tr!(
                        "Courant continu : la tension dans les rails règle la vitesse et le sens",
                        "Direct current: the voltage in the rails sets speed and direction",
                        "Gleichstrom: Die Spannung in den Schienen bestimmt Geschwindigkeit und Richtung"
                    ),
                ),
                (
                    System::Dcc,
                    "DCC",
                    lang::tr!(
                        "Numérique : chaque locomotive et chaque aiguillage a son adresse",
                        "Digital: each locomotive and each turnout has its address",
                        "Digital: Jede Lokomotive und jede Weiche hat ihre Adresse"
                    ),
                ),
            ] {
                if ui.add(egui::Button::selectable(system == s, label)).on_hover_text(tip).clicked() && system != s {
                    self.edit(|l| l.power.system = s);
                    self.elec.power = Power::default();
                }
            }
        });
        if self.electric() == System::Off {
            ui.label(
                RichText::new(lang::tr!(
                    "Facultatif : simuler l'alimentation de la voie et voir les schémas de câblage.",
                    "Optional: simulate the power supply of the track and see the wiring diagrams.",
                    "Freiwillig: die Stromversorgung der Gleise simulieren und die Schaltpläne ansehen."
                ))
                .small()
                .color(pal.text_weak),
            );
            return;
        }
        self.drive_power();
        let system = self.electric();
        for a in advice(&self.layout, &self.elec.wiring, net, &self.run.sim) {
            let c = if a.serious { pal.error } else { pal.warn };
            ui.label(RichText::new(a.text).small().color(c));
        }
        match system {
            System::Analog => self.analog_panel(ui),
            _ => self.dcc_panel(ui),
        }
        let (cuts, feeds) =
            (self.elec.wiring.cuts.len(), self.elec.wiring.zones.iter().map(|z| z.feeds.len()).sum::<usize>());
        ui.label(
            RichText::new(lang::trf!(
                "Sur le plan : {feeds} raccordement{} (points rouge et bleu), {cuts} joint{} à isoler (double trait).",
                "On the plan: {feeds} feed{} (red and blue dots), {cuts} joint{} to insulate (double line).",
                "Auf dem Plan: {feeds} [[Einspeisung|Einspeisungen]] (rote und blaue Punkte), {cuts} \
                 [[Trennstelle|Trennstellen]] (doppelter Strich).{0:.0}{1:.0}",
                plural(feeds),
                plural(cuts)
            ))
            .small()
            .color(pal.text_weak),
        );
        if ui.button(lang::tr!("Schémas de câblage…", "Wiring diagrams…", "Schaltpläne…")).clicked() {
            self.elec.sheets = true;
        }
    }

    fn analog_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        // each circuit with the trains it drives
        let zones: Vec<(ZoneId, String)> = (self.elec.wiring.zones.iter())
            .map(|z| {
                let on = self.run.sim.trains.iter().filter(|t| t.parts().any(|p| z.parts.contains(&p)));
                (z.id, on.fold(z.name.clone(), |s, t| s + " · " + &t.name))
            })
            .collect();
        if zones.len() > 1 {
            ui.checkbox(
                &mut self.elec.linked,
                lang::tr!(
                    "Régler tous les circuits ensemble",
                    "Set all circuits together",
                    "Alle Stromkreise gemeinsam einstellen"
                ),
            );
        }
        for (id, name) in zones {
            let tripped = self.elec.power.tripped.contains(&id);
            let mut v = self.elec.power.volts_of(id);
            let head = ui.horizontal(|ui| {
                ui.label(bold(&name).small());
                let state = if tripped {
                    (lang::tr!("disjoncté", "tripped", "abgeschaltet"), pal.error)
                } else if v.abs() < 0.1 {
                    (lang::tr!("hors tension", "off", "aus"), pal.text_weak)
                } else if v > 0.0 {
                    (lang::tr!("sens +", "direction +", "Richtung +"), pal.ok)
                } else {
                    (lang::tr!("sens −", "direction −", "Richtung −"), pal.ok)
                };
                ui.label(RichText::new(state.0).small().color(state.1));
            });
            let knob = ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 120.0).max(70.0);
                ui.visuals_mut().widgets.inactive.bg_fill = pal.border;
                let s = egui::Slider::new(&mut v, -MAX_VOLTS..=MAX_VOLTS)
                    .step_by(0.5)
                    .custom_formatter(|v, _| format!("{v:+.1} V").replace('.', lang::point()));
                let r = ui.add(s).on_hover_text(lang::tr!(
                    "Régulateur : au milieu, l'arrêt ; de chaque côté, un sens de marche",
                    "Throttle: stop in the middle; each side is a direction",
                    "Fahrregler: in der Mitte Halt; jede Seite ist eine Fahrtrichtung"
                ));
                let stop = ui.small_button("0").on_hover_text(lang::tr!("Arrêt", "Stop", "Halt")).clicked();
                if stop {
                    v = 0.0;
                }
                if r.changed() || stop {
                    self.set_knob(id, v);
                }
            });
            if ui.rect_contains_pointer(head.response.rect.union(knob.response.rect))
                && let Some(z) = self.elec.wiring.zone(id)
            {
                self.elec.glow = z.parts.to_vec();
            }
        }
        if !self.elec.power.tripped.is_empty()
            && ui
                .button(lang::tr!("Réarmer", "Reset", "Zurücksetzen"))
                .on_hover_text(lang::tr!(
                    "Remet à zéro les circuits disjonctés. Avant de repartir, donnez le même sens aux deux \
                     circuits sous le train.",
                    "Sets the tripped circuits back to zero. Before starting again, give both circuits under the \
                     train the same direction.",
                    "Stellt die abgeschalteten Stromkreise auf null. Geben Sie vor dem Weiterfahren beiden \
                     Stromkreisen unter dem Zug dieselbe Richtung."
                ))
                .clicked()
        {
            self.elec.power.reset();
        }
    }

    fn dcc_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let on = self.elec.power.on;
        self.elec.fault &= !on;
        if self.elec.fault {
            ui.label(
                RichText::new(lang::tr!(
                    "Courant coupé : court-circuit ou surcharge. Corrigez, puis remettez le courant.",
                    "Power cut: short circuit or overload. Put it right, then switch the power back on.",
                    "Strom abgeschaltet: Kurzschluss oder Überlast. Beheben Sie den Fehler, dann schalten Sie \
                     den Strom wieder ein."
                ))
                .small()
                .color(pal.error),
            );
        }
        ui.horizontal(|ui| {
            let label = if on {
                lang::tr!("■ Couper le courant", "■ Cut the power", "■ Strom abschalten")
            } else {
                lang::tr!("Remettre le courant", "Power back on", "Strom wieder einschalten")
            };
            if ui
                .button(label)
                .on_hover_text(lang::tr!(
                    "Arrêt d'urgence : toute la voie hors tension",
                    "Emergency stop: all track off",
                    "Nothalt: alle Gleise stromlos"
                ))
                .clicked()
            {
                if on {
                    self.elec.power.on = false;
                } else {
                    self.elec.power.reset();
                }
            }
            let (now, max) = (self.elec.power.amps(&self.run.sim), self.layout.power.booster_amps);
            let c = if now > max * 0.8 { pal.warn } else { pal.text_weak };
            ui.label(
                RichText::new(
                    lang::trf!("≈ {now:.1} A sur", "≈ {now:.1} A of", "≈ {now:.1} A von").replace('.', lang::point()),
                )
                .small()
                .color(c),
            )
            .on_hover_text(lang::tr!(
                "Estimation : 0,15 à 0,5 A par locomotive H0 en marche",
                "Estimate: 0.15 to 0.5 A per moving H0 locomotive",
                "Schätzung: 0,15 bis 0,5 A je fahrender H0-Lokomotive"
            ));
            let mut m = max;
            if ui
                .add(crate::library::num(&mut m).range(0.5..=10.0).speed(0.1).suffix(" A"))
                .on_hover_text(lang::tr!(
                    "Courant maximal de votre centrale ou booster",
                    "Highest current of your command station or booster",
                    "Höchster Strom Ihrer Zentrale oder Ihres Boosters"
                ))
                .changed()
            {
                self.edit_field(ui.ctx(), "booster", |l| l.power.booster_amps = m);
            }
        });
        let crossed = self.elec.wiring.crossed_zones();
        for z in &self.elec.wiring.zones.clone() {
            let ZoneId::Block(b) = z.id else { continue };
            let mut module = self.layout.power.reversers.contains(&b);
            if (module || crossed.contains(&z.id))
                && ui
                    .checkbox(
                        &mut module,
                        lang::trf!(
                            "Module de boucle sur « {} »",
                            "Loop module on “{}”",
                            "Kehrschleifenmodul an „{0}“",
                            z.name
                        ),
                    )
                    .changed()
            {
                self.edit(|l| {
                    if module {
                        l.power.reversers.insert(b);
                    } else {
                        l.power.reversers.remove(&b);
                    }
                });
            }
        }
        egui::CollapsingHeader::new(
            RichText::new(lang::tr!(
                "Ordres envoyés sur la voie",
                "Commands sent on the track",
                "Auf das Gleis gesendete Befehle"
            ))
            .small(),
        )
        .id_salt("dcc-log")
        .show(ui, |ui| {
            if self.elec.power.sent.is_empty() {
                ui.label(
                    RichText::new(lang::tr!(
                        "Rien encore : changez une vitesse ou un aiguillage.",
                        "Nothing yet: change a speed or a turnout.",
                        "Noch nichts: Ändern Sie eine Geschwindigkeit oder eine Weiche."
                    ))
                    .small()
                    .color(pal.text_weak),
                );
            }
            for s in self.elec.power.sent.iter().take(8) {
                ui.label(RichText::new(&s.what).small());
                ui.label(RichText::new(s.packet.binary()).monospace().size(9.5).color(pal.text_weak)).on_hover_text(
                    lang::trf!(
                        "{} octets, le dernier vérifie les autres · {:.1} ms sur la voie",
                        "{} bytes, the last one checks the others · {:.1} ms on the track",
                        "{0} Bytes, das letzte prüft die anderen · {1:.1} ms auf dem Gleis",
                        s.packet.0.len(),
                        f64::from(s.packet.micros()) / 1000.0
                    )
                    .replace('.', lang::point()),
                );
            }
        });
    }

    /// The decoder of a train, in its card.
    pub(super) fn decoder_row(ui: &mut Ui, t: &mut Train) {
        ui.horizontal(|ui| {
            ui.add(crate::library::num(&mut t.decoder.address).range(1..=MAX_LOCO).prefix("adr. ")).on_hover_text(
                lang::tr!(
                    "Adresse du décodeur (3 à la sortie d'usine)",
                    "Address of the decoder (3 from the factory)",
                    "Adresse des Decoders (ab Werk 3)"
                ),
            );
            egui::ComboBox::from_id_salt(("steps", t.id))
                .width(52.0)
                .selected_text(t.decoder.steps.label())
                .show_named(ui, lang::tr!("Crans de vitesse", "Speed steps", "Fahrstufen"), |ui| {
                    for s in Steps::ALL {
                        ui.selectable_value(&mut t.decoder.steps, s, s.label());
                    }
                })
                .response
                .on_hover_text(lang::tr!(
                    "Nombre de crans de vitesse",
                    "Number of speed steps",
                    "Anzahl der Fahrstufen"
                ));
            for (i, f) in t.decoder.functions.iter_mut().enumerate() {
                let tip = if i == 0 {
                    lang::tr!("Feux", "Lights", "Licht")
                } else {
                    lang::tr!(
                        "Fonction du décodeur (son, éclairage…)",
                        "Function of the decoder (sound, lighting…)",
                        "Funktion des Decoders (Sound, Beleuchtung…)"
                    )
                };
                if ui.add(egui::Button::selectable(*f, format!("F{i}")).small()).on_hover_text(tip).clicked() {
                    *f = !*f;
                }
            }
        });
    }

    // ------------------------------------------------------------------ plan

    /// The track a row of the panels speaks of, while the pointer is on it.
    pub(super) fn draw_glow(&self, painter: &egui::Painter, net: &Network) {
        for node in self.elec.glow.iter().chain(&self.elec.sheet_glow).filter_map(|p| net.nodes.get(p)) {
            for pi in 0..node.paths.len() {
                for seg in node.path_segments(pi) {
                    let pts: Vec<Pos2> = seg.points(0.5).into_iter().map(|p| self.cam.to_screen(p)).collect();
                    painter.add(egui::Shape::line(pts, Stroke::new(9.0, self.pal.accent.gamma_multiply(0.55))));
                }
            }
        }
    }

    /// Feeds, joints to insulate and dead circuits, over the track.
    pub(super) fn draw_power(&self, painter: &egui::Painter, net: &Network) {
        if self.electric() == System::Off {
            return;
        }
        let w = &self.elec.wiring;
        let s = |p: Vec2| self.cam.to_screen(p);
        for z in w.zones.iter().filter(|z| z.shorted || self.elec.power.tripped.contains(&z.id)) {
            for node in z.parts.iter().filter_map(|p| net.nodes.get(p)) {
                for pi in 0..node.paths.len() {
                    for seg in node.path_segments(pi) {
                        let pts: Vec<Pos2> = seg.points(0.5).into_iter().map(s).collect();
                        painter.add(egui::Shape::line(pts, Stroke::new(3.0, self.pal.error)));
                    }
                }
            }
        }
        for z in &w.zones {
            for node in z.feeds.iter().filter_map(|p| net.nodes.get(p)) {
                let (p, t) = node.point_at(0, true, node.paths[0].length / 2.0);
                let side = t.perp() * (node.gauge / 2.0);
                for (q, ink) in [(p - side, Ink::Red), (p + side, Ink::Blue)] {
                    painter.circle(s(q), 4.0, color(ink), Stroke::new(1.2, Color32::WHITE));
                }
            }
        }
        for c in &w.cuts {
            let Some(end) = self.layout.world_end(c.ends.0.part, c.ends.0.end) else { continue };
            let gauge = net.nodes.get(&c.ends.0.part).map_or(16.5, |n| n.gauge);
            let along = Vec2::from_angle(end.heading);
            let across = along.perp() * (gauge * 1.5);
            let ink = if c.crossed { self.pal.warn } else { self.pal.text };
            for k in [-1.0, 1.0] {
                let q = c.at + along * (k * (2.0 / self.cam.scale));
                painter.line_segment([s(q - across), s(q + across)], Stroke::new(3.5, Color32::WHITE));
                painter.line_segment([s(q - across), s(q + across)], Stroke::new(1.8, ink));
            }
        }
    }

    // ------------------------------------------------------------------ diagrams

    fn turnout_names(&self) -> Vec<(PartId, String)> {
        let mut out: Vec<(PartId, String)> = Vec::new();
        for p in &self.layout.parts {
            let def = self.layout.def_of(p);
            if def.routes.len() < 2 || def.mover.is_some() {
                continue;
            }
            let name = match self.layout.control.motor(p.id) {
                Some(m) if !m.name.is_empty() => format!("{} ({})", m.name, m.address),
                Some(m) => lang::trf!("Aiguillage {}", "Turnout {}", "Weiche {0}", m.address),
                None => lang::trf!(
                    "Aiguillage n° {} · {}",
                    "Turnout no. {} · {}",
                    "Weiche Nr. {0} · {1}",
                    out.len() + 1,
                    def.article
                ),
            };
            out.push((p.id, name));
        }
        out
    }

    fn diagram(&self, net: &Network, sheet: Sheet) -> Diagram {
        match sheet {
            Sheet::Supply => wiring::supply(&self.layout, &self.elec.wiring, &self.elec.power, &self.run.sim),
            Sheet::Loop => wiring::reversing_loop(self.electric()),
            Sheet::Turnout(id) => {
                let name = self.turnout_names().into_iter().find(|t| t.0 == id).map_or(String::new(), |t| t.1);
                let pulse = self.elec.pulse.is_some_and(|p| p.0 == id);
                wiring::turnout(&self.layout, net, &self.run.sim, id, &name, pulse)
            }
            Sheet::Signal(i) => wiring::signal(&self.layout, &self.run.sim, i),
        }
    }

    /// The wiring diagrams are on screen: only while running trains with the electricity on.
    pub(super) fn sheets_shown(&self) -> bool {
        self.elec.sheets && self.mode == super::operate::Mode::Operate && self.electric() != System::Off
    }

    pub(super) fn sheets_window(&mut self, ctx: &egui::Context) {
        if !self.sheets_shown() {
            return;
        }
        let pal = self.pal;
        let net = self.network().clone();
        self.drive_power();
        let turnouts = self.turnout_names();
        let gone = match self.elec.sheet {
            Sheet::Turnout(id) => !turnouts.iter().any(|t| t.0 == id),
            Sheet::Signal(i) => i >= self.layout.signals.len(),
            _ => false,
        };
        if gone {
            self.elec.sheet = Sheet::Supply;
        }
        let mut open = true;
        let mut action = None;
        let mut save = false;
        let sheet = self.elec.sheet;
        let d = self.diagram(&net, sheet);
        let mut glow = Vec::new();
        egui::Window::new(lang::tr!("Schémas de câblage", "Wiring diagrams", "Schaltpläne"))
            .open(&mut open)
            .default_size([940.0, 520.0])
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(180.0);
                        egui::ScrollArea::vertical().id_salt("sheets").max_height(440.0).show(ui, |ui| {
                            let signals = &self.layout.signals;
                            let mut pick = |ui: &mut Ui, s: Sheet, label: &str| {
                                let r = ui.add(egui::Button::selectable(sheet == s, label));
                                if r.hovered() {
                                    glow = match s {
                                        Sheet::Turnout(id) => vec![id],
                                        Sheet::Signal(i) => signals.get(i).map(|s| s.part).into_iter().collect(),
                                        _ => Vec::new(),
                                    };
                                }
                                if r.clicked() {
                                    self.elec.sheet = s;
                                }
                            };
                            pick(ui, Sheet::Supply, lang::tr!("Alimentation de la voie", "Track power supply", "Stromversorgung der Gleise"));
                            pick(ui, Sheet::Loop, lang::tr!("Boucle de retournement", "Reversing loop", "Kehrschleife"));
                            if !turnouts.is_empty() {
                                Self::section(ui, &pal, lang::tr!("Aiguillages", "Turnouts", "Weichen"));
                                turnouts.iter().for_each(|(id, n)| pick(ui, Sheet::Turnout(*id), n));
                            }
                            if !self.layout.signals.is_empty() {
                                Self::section(ui, &pal, lang::tr!("Signaux", "Signals", "Signale"));
                                (0..self.layout.signals.len())
                                    .for_each(|i| pick(ui, Sheet::Signal(i), &lang::trf!("Signal {}", "Signal {}", "Signal {0}", i + 1)));
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(bold(&d.title).size(16.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                save = ui.button(lang::tr!("Enregistrer en SVG…", "Save as SVG…", "Als SVG speichern…")).clicked();
                            });
                        });
                        egui::ScrollArea::vertical().id_salt("sheet").max_height(410.0).show(ui, |ui| {
                            action = self.draw_diagram(ui, &d);
                            for n in &d.notes {
                                ui.label(RichText::new(format!("• {n}")).small());
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    lang::tr!("Schéma de principe (NEM 630 et 631, RCN-210 à 213, notices Märklin 74491, Viessmann 4011, \
                                     Roco 10767). Suivez la notice de votre matériel, et n'ouvrez jamais un transformateur.", "Principle only (NEM 630 and 631, RCN-210 to 213, leaflets Märklin 74491, Viessmann 4011, Roco \
10767). Follow the instructions of your own equipment, and never open a transformer.", "Nur das Prinzip (NEM 630 und 631, RCN-210 bis 213, Anleitungen Märklin 74491, Viessmann \
                                      4011, Roco 10767). Beachten Sie die Anleitung Ihrer Geräte und öffnen Sie niemals einen \
                                      Trafo."),
                                )
                                .small()
                                .color(pal.text_weak),
                            );
                        });
                    });
                });
            });
        self.elec.sheets = open;
        self.elec.sheet_glow = glow;
        let now = ctx.input(|i| i.time);
        if self.elec.pulse.is_some_and(|p| p.1 < now) {
            self.elec.pulse = None;
        }
        let dcc = self.electric() == System::Dcc;
        match action {
            Some(Action::Throw(id, _)) if dcc && self.layout.control.motor(id).is_none() => {
                self.notify(
                    lang::tr!(
                        "Donnez d'abord une adresse à cet aiguillage",
                        "Give this turnout an address first",
                        "Geben Sie dieser Weiche zuerst eine Adresse"
                    ),
                    ToastKind::Info,
                );
            }
            Some(Action::Throw(..)) if dcc && !self.elec.power.on => {
                self.notify(
                    lang::tr!(
                        "Le courant est coupé : la centrale ne peut rien commander",
                        "The power is off: the command station cannot send anything",
                        "Der Strom ist aus: Die Zentrale kann nichts senden"
                    ),
                    ToastKind::Info,
                );
            }
            Some(Action::Throw(id, route)) => {
                self.elec.pulse = Some((id, now + 0.8));
                ctx.request_repaint_after(std::time::Duration::from_millis(850));
                for _ in 0..net.nodes.get(&id).map_or(0, |n| n.positions) {
                    if self.run.sim.position(id) != route {
                        self.throw_turnout(&net, id);
                    }
                }
            }
            Some(Action::Signal(i)) => {
                if let Some(s) = self.layout.signals.get_mut(i) {
                    s.closed = !s.closed;
                    self.rev += 1;
                }
            }
            None => {}
        }
        if save {
            let name = format!("{} - {}.svg", self.layout.name, d.title);
            if let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter("SVG", &["svg"]).save_file() {
                match std::fs::write(&path, wiring::to_svg(&d)) {
                    Ok(()) => self.notify(
                        lang::tr!("Schéma enregistré", "Diagram saved", "Schaltplan gespeichert"),
                        ToastKind::Info,
                    ),
                    Err(e) => self.notify(
                        lang::trf!(
                            "Enregistrement impossible : {e}",
                            "Cannot save: {e}",
                            "Speichern nicht möglich: {e}"
                        ),
                        ToastKind::Error,
                    ),
                }
            }
        }
    }

    fn draw_diagram(&self, ui: &mut Ui, d: &Diagram) -> Option<Action> {
        let pal = self.pal;
        let k = (ui.available_width() / d.size.0).clamp(0.5, 1.2);
        let (rect, _) = ui.allocate_exact_size(UVec2::new(d.size.0, d.size.1) * k, Sense::hover());
        let p = ui.painter_at(rect);
        let at = |(x, y): (f32, f32)| rect.min + UVec2::new(x, y) * k;
        let boxed = |a: (f32, f32), s: (f32, f32)| Rect::from_min_size(at(a), UVec2::new(s.0, s.1) * k);
        let font = |s: f32| FontId::proportional(s * k);
        let mut action = None;
        // a pulse runs along the wires that carry current
        let time = ui.input(|i| i.time) as f32;
        let mut moving = false;
        for it in &d.items {
            match it {
                Item::Wire { pts, ink, live, width } => {
                    let line: Vec<Pos2> = pts.iter().map(|q| at(*q)).collect();
                    let c = color(*ink);
                    let c = if *live || *ink == Ink::Rail { c } else { c.gamma_multiply(0.45) };
                    p.add(egui::Shape::line(line.clone(), Stroke::new(width * k, c)));
                    if *live {
                        moving = true;
                        let total: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
                        let mut s = (time * 40.0) % 28.0;
                        while s < total {
                            let mut left = s;
                            for w in line.windows(2) {
                                let l = w[0].distance(w[1]);
                                if left <= l {
                                    p.circle_filled(w[0].lerp(w[1], left / l.max(0.01)), 3.2 * k, c);
                                    break;
                                }
                                left -= l;
                            }
                            s += 28.0;
                        }
                    }
                }
                Item::Case { at: a, size, title, lines } => {
                    let r = boxed(*a, *size);
                    p.rect(r, 6.0, pal.panel, Stroke::new(1.2, pal.border), StrokeKind::Inside);
                    p.text(
                        r.center_top() + UVec2::new(0.0, 14.0 * k),
                        Align2::CENTER_CENTER,
                        title,
                        font(13.0),
                        pal.text,
                    );
                    for (i, l) in lines.iter().enumerate() {
                        let q = r.center_top() + UVec2::new(0.0, (32.0 + i as f32 * 15.0) * k);
                        p.text(q, Align2::CENTER_CENTER, l, font(10.5), pal.text_weak);
                    }
                }
                Item::Lamp { at: a, ink, lit } => {
                    if *lit {
                        p.circle_filled(at(*a), 16.0 * k, color(*ink).gamma_multiply(0.3));
                    }
                    let fill = if *lit { color(*ink) } else { pal.card };
                    p.circle(at(*a), 9.0 * k, fill, Stroke::new(2.0, color(*ink)));
                }
                Item::Resistor { at: (x, y) } => {
                    let r = boxed((x - 16.0, y - 6.0), (32.0, 12.0));
                    p.rect(r, 1.0, pal.card, Stroke::new(1.3, pal.text), StrokeKind::Inside);
                }
                Item::Diode { at: (x, y) } => {
                    let q = |dx: f32, dy: f32| at((x + dx, y + dy));
                    p.add(egui::Shape::convex_polygon(
                        vec![q(-7.0, -7.0), q(7.0, 0.0), q(-7.0, 7.0)],
                        pal.text,
                        Stroke::NONE,
                    ));
                    p.line_segment([q(7.0, -7.0), q(7.0, 7.0)], Stroke::new(2.0, pal.text));
                }
                Item::Contact { from, to, closed } => {
                    let tip = if *closed { *to } else { (to.0 - 6.0, to.1 - 14.0) };
                    p.line_segment([at(*from), at(tip)], Stroke::new(2.5 * k, pal.text));
                    for q in [from, to] {
                        p.circle_filled(at(*q), 3.0 * k, pal.text);
                    }
                }
                Item::Coil { at: a, size, live } => {
                    let fill = if *live { Color32::from_rgb(0xFF, 0xD9, 0x66) } else { pal.card };
                    p.rect(boxed(*a, *size), 2.0, fill, Stroke::new(1.3, pal.text), StrokeKind::Inside);
                }
                Item::Dot { at: a, ink } => {
                    p.circle_filled(at(*a), 4.0 * k, color(*ink));
                }
                Item::Text { at: a, size, anchor, text } => {
                    let al = match anchor {
                        a if *a < 0.25 => Align2::LEFT_CENTER,
                        a if *a > 0.75 => Align2::RIGHT_CENTER,
                        _ => Align2::CENTER_CENTER,
                    };
                    p.text(at(*a), al, text, font(*size), pal.text);
                }
                Item::Button { at: a, size, label, on, action: act } => {
                    let b = egui::Button::selectable(*on, RichText::new(label).size(11.0 * k));
                    // a child of its own: buttons must not move what follows the drawing
                    let mut spot = ui.new_child(egui::UiBuilder::new().max_rect(boxed(*a, *size)));
                    if spot.put(boxed(*a, *size), b.stroke(Stroke::new(1.0, pal.accent))).clicked() {
                        action = Some(*act);
                    }
                }
            }
        }
        if moving {
            ui.ctx().request_repaint();
        }
        action
    }

    /// Demo state of the electrical side.
    pub(super) fn demo_power(&mut self, system: System) {
        self.layout.power.system = system;
        self.rev += 1;
        self.network();
        self.drive_power();
        for z in self.elec.wiring.zones.clone() {
            self.elec.power.volts.insert(z.id, 7.0);
        }
        for (i, t) in self.run.sim.trains.iter_mut().enumerate() {
            t.decoder.address = 3 + i as u16;
        }
        self.run.playing = true;
    }
}
