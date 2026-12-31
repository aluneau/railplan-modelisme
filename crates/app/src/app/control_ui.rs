//! Layout control in operating mode: blocks (cantons) drawn as coloured bands
//! with live occupancy, sensors that light up and count trains, and the
//! address of each turnout's motor.

use super::operate::Tool;
use super::stock_ui::rgb;
use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
use egui::{Align2, Color32, FontId, Pos2, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use geom::Vec2;
use model::PartId;
use model::control::{Watch, block_trains};
use model::dcc::MAX_ACCESSORY;
use model::network::Network;

#[derive(Default)]
pub struct ControlUi {
    pub watch: Watch,
    /// Block whose parts are being picked.
    pub block_edit: Option<u32>,
}

impl RailApp {
    /// World point of a sensor.
    pub(super) fn sensor_point(net: &Network, s: &model::control::Sensor) -> Option<Vec2> {
        let node = net.nodes.get(&s.part)?;
        (s.path < node.paths.len()).then(|| node.point_at(s.path, true, s.s).0)
    }

    /// Sensor under the pointer (screen position).
    pub(super) fn sensor_under(&self, net: &Network, hover: Option<Pos2>) -> Option<u32> {
        let h = hover?;
        self.layout
            .control
            .sensors
            .iter()
            .filter_map(|s| Some((s.id, self.cam.to_screen(Self::sensor_point(net, s)?).distance(h))))
            .filter(|(_, d)| *d < 10.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// A click on the canvas with the block or sensor tool.
    pub(super) fn control_click(&mut self, net: &Network, w: Vec2, part_under: Option<PartId>, hover: Option<Pos2>) {
        match self.run.tool {
            Tool::Blocks => {
                let Some(b) = self.ctl.block_edit.filter(|&b| self.layout.control.block(b).is_some()) else {
                    self.run.tool = Tool::Drive;
                    return;
                };
                let Some(p) = part_under else {
                    self.notify(
                        lang::tr!(
                            "Cliquez sur une voie pour l'ajouter au canton",
                            "Click a track to add it to the block",
                            "Klicken Sie ein Gleis an, um es dem Block hinzuzufügen"
                        ),
                        ToastKind::Info,
                    );
                    return;
                };
                let added = self.edit(|l| l.control.toggle_block_part(b, p));
                let name = self.layout.control.block(b).map(|b| b.name.clone()).unwrap_or_default();
                let msg = if added {
                    lang::trf!("Voie ajoutée à {name}", "Track added to {name}", "Gleis zu {name} hinzugefügt")
                } else {
                    lang::trf!("Voie retirée de {name}", "Track taken out of {name}", "Gleis aus {name} entfernt")
                };
                self.notify(msg, ToastKind::Info);
            }
            Tool::Sensors => {
                if let Some(id) = self.sensor_under(net, hover) {
                    self.edit(|l| l.control.remove_sensor(id));
                    self.notify(lang::tr!("Détecteur retiré", "Detector removed", "Melder entfernt"), ToastKind::Info);
                } else if let Some((step, s)) = net.locate(w, (14.0 / self.cam.scale).max(10.0)) {
                    self.edit(|l| l.control.add_sensor(step.part, step.path, s));
                    self.notify(lang::tr!("Détecteur posé", "Detector placed", "Melder gesetzt"), ToastKind::Success);
                } else {
                    self.notify(
                        lang::tr!(
                            "Cliquez sur une voie pour y poser un détecteur",
                            "Click a track to put a detector on it",
                            "Klicken Sie ein Gleis an, um dort einen Melder zu setzen"
                        ),
                        ToastKind::Info,
                    );
                }
            }
            _ => {}
        }
    }

    /// Blocks as coloured bands under the track.
    pub(super) fn draw_blocks(&self, painter: &egui::Painter, part_under: Option<PartId>) {
        let pal = self.pal;
        let gauge_px = (16.5 * self.cam.scale) as f32;
        let w = (gauge_px * 4.4).max(10.0);
        let editing = if self.run.tool == Tool::Blocks { self.ctl.block_edit } else { None };
        for b in &self.layout.control.blocks {
            let busy = !block_trains(b, &self.run.sim).is_empty();
            let mut color = if busy { pal.error } else { rgb(b.color) };
            let mut alpha = if busy { 0.55 } else { 0.32 };
            if editing == Some(b.id) {
                alpha = 0.6;
                color = rgb(b.color);
            } else if editing.is_some() {
                alpha *= 0.5;
            }
            for &id in &b.parts {
                let Some(p) = self.layout.part(id) else { continue };
                for s in self.layout.world_segments(p) {
                    let pts: Vec<Pos2> = s.points(0.5).into_iter().map(|q| self.cam.to_screen(q)).collect();
                    painter.add(Shape::line(pts, Stroke::new(w, color.gamma_multiply(alpha))));
                }
            }
        }
        // the part a click would add or take away
        if let (Some(b), Some(id)) = (editing, part_under)
            && let (Some(block), Some(p)) = (self.layout.control.block(b), self.layout.part(id))
        {
            for s in self.layout.world_segments(p) {
                let pts: Vec<Pos2> = s.points(0.5).into_iter().map(|q| self.cam.to_screen(q)).collect();
                painter.add(Shape::line(pts, Stroke::new(w, rgb(block.color).gamma_multiply(0.85))));
            }
        }
    }

    /// Block names, sensors and turnout addresses, over the track.
    pub(super) fn draw_control_marks(&self, painter: &egui::Painter, net: &Network, hover: Option<Pos2>) {
        let pal = self.pal;
        let font = FontId::proportional(11.0);
        let pill = |at: Pos2, text: String, fill: Color32, fg: Color32| {
            let g = painter.layout_no_wrap(text, font.clone(), fg);
            let r = egui::Rect::from_center_size(at, g.size()).expand2(UVec2::new(5.0, 2.0));
            painter.rect(r, 5.0, fill, Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
            painter.galley(r.min + UVec2::new(5.0, 2.0), g, fg);
        };
        // block labels at the middle of their parts
        for b in &self.layout.control.blocks {
            let pts: Vec<Vec2> = b
                .parts
                .iter()
                .filter_map(|&id| self.layout.part(id))
                .map(|p| self.layout.part_bounds(p).center())
                .collect();
            if pts.is_empty() {
                continue;
            }
            let c = pts.iter().fold(Vec2::ZERO, |a, &p| a + p) * (1.0 / pts.len() as f64);
            // on the part nearest that middle, so the label sits on the block
            let at = pts.iter().copied().min_by(|a, b| a.distance(c).total_cmp(&b.distance(c))).unwrap();
            let trains = block_trains(b, &self.run.sim);
            let text = match trains.first().and_then(|&id| self.run.sim.trains.iter().find(|t| t.id == id)) {
                Some(t) => format!("{} · {}", b.name, t.name),
                None => b.name.clone(),
            };
            let fill = if trains.is_empty() { rgb(b.color) } else { pal.error };
            pill(self.cam.to_screen(at) + UVec2::new(0.0, -16.0), text, fill, Color32::WHITE);
        }
        // sensors: a lamp beside the track
        let hot = self.sensor_under(net, hover);
        for s in &self.layout.control.sensors {
            let Some(p) = Self::sensor_point(net, s) else { continue };
            let c = self.cam.to_screen(p);
            let st = self.ctl.watch.state(s.id);
            let r = (self.cam.scale as f32 * 5.0).clamp(4.0, 7.0);
            let lit = st.active.is_some();
            if lit {
                painter.circle_filled(c, r * 2.0, Color32::from_rgba_unmultiplied(250, 204, 21, 70));
            }
            let fill = if lit { Color32::from_rgb(250, 204, 21) } else { Color32::from_gray(70) };
            let edge = if hot == Some(s.id) { Stroke::new(2.5, pal.accent) } else { Stroke::new(1.5, Color32::WHITE) };
            painter.rect(egui::Rect::from_center_size(c, UVec2::splat(r * 2.0)), 2.0, fill, edge, StrokeKind::Middle);
            if st.count > 0 {
                painter.text(
                    c + UVec2::new(r + 3.0, -r - 1.0),
                    Align2::LEFT_BOTTOM,
                    st.count.to_string(),
                    FontId::proportional(10.0),
                    pal.text,
                );
            }
        }
        // switch motor addresses
        for m in &self.layout.control.motors {
            let Some(p) = self.layout.part(m.part) else { continue };
            let at = self.cam.to_screen(self.layout.part_bounds(p).center());
            pill(at + UVec2::new(0.0, 14.0), m.address.to_string(), pal.card, pal.text);
        }
    }

    // ------------------------------------------------------------------ panel

    /// Right panel in operating mode: blocks, sensors, turnout addresses.
    pub(super) fn control_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.add_space(4.0);
        ui.label(bold(lang::tr!("Commande du réseau", "Layout control", "Anlagensteuerung")).size(16.0));
        if self.layout.parts.is_empty() {
            ui.label(RichText::new(lang::tr!("Aucune voie.", "No track.", "Kein Gleis.")).color(pal.text_weak));
            return;
        }
        let net = self.network().clone();
        self.elec.glow.clear();
        self.buttons_panel(ui, &net);
        self.power_panel(ui, &net);

        // ---- blocks
        super::RailApp::section(ui, &pal, lang::tr!("Cantons", "Blocks", "Blöcke"));
        if self.layout.control.blocks.is_empty() {
            ui.label(
                RichText::new(lang::tr!(
                    "Un canton regroupe des voies : il est occupé dès qu'un train s'y trouve.",
                    "A block groups tracks: it is occupied as soon as a train is on it.",
                    "Ein Block fasst Gleise zusammen: Er ist besetzt, sobald ein Zug darauf steht."
                ))
                .small()
                .color(pal.text_weak),
            );
        }
        let blocks = self.layout.control.blocks.clone();
        let mut remove = None;
        for b in &blocks {
            let trains = block_trains(b, &self.run.sim);
            let editing = self.run.tool == Tool::Blocks && self.ctl.block_edit == Some(b.id);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(UVec2::splat(12.0), Sense::hover());
                ui.painter().rect_filled(dot.shrink(1.0), 3.0, rgb(b.color));
                let mut name = b.name.clone();
                if ui.add(egui::TextEdit::singleline(&mut name).desired_width(96.0)).changed() {
                    let id = b.id;
                    self.edit_field(ui.ctx(), format!("block {id}"), |l| {
                        if let Some(x) = l.control.block_mut(id) {
                            x.name = name;
                        }
                    });
                }
                let names: Vec<String> = trains
                    .iter()
                    .filter_map(|&id| self.run.sim.trains.iter().find(|t| t.id == id))
                    .map(|t| t.name.clone())
                    .collect();
                if names.is_empty() {
                    ui.label(RichText::new(lang::tr!("libre", "free", "frei")).small().color(pal.ok));
                } else {
                    ui.label(
                        RichText::new(lang::trf!("occupé · {}", "occupied · {}", "besetzt · {0}", names.join(", ")))
                            .small()
                            .color(pal.error),
                    );
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let n = b.parts.len();
                ui.label(
                    RichText::new(lang::trf!("{n} voie{}", "{n} track{}", "{n} [[Gleis|Gleise]]{0:.0}", plural(n)))
                        .small()
                        .color(pal.text_weak),
                );
                if ui
                    .add(egui::Button::selectable(
                        editing,
                        lang::tr!("Choisir les voies", "Choose its tracks", "Gleise wählen"),
                    ))
                    .clicked()
                {
                    if editing {
                        self.run.tool = Tool::Drive;
                    } else {
                        self.run.tool = Tool::Blocks;
                        self.ctl.block_edit = Some(b.id);
                    }
                }
                if ui
                    .small_button("✕")
                    .on_hover_text(lang::tr!("Supprimer ce canton", "Delete this block", "Diesen Block löschen"))
                    .clicked()
                {
                    remove = Some(b.id);
                }
            });
        }
        if let Some(id) = remove {
            self.edit(|l| l.remove_block(id));
            if self.ctl.block_edit == Some(id) {
                self.run.tool = Tool::Drive;
            }
        }
        if ui.button(lang::tr!("+ Nouveau canton", "+ New block", "+ Neuer Block")).clicked() {
            let id = self.edit(|l| l.control.add_block());
            self.ctl.block_edit = Some(id);
            self.run.tool = Tool::Blocks;
        }
        if self.run.tool == Tool::Blocks {
            ui.label(
                RichText::new(lang::tr!(
                    "Cliquez les voies du canton ; Échap pour terminer.",
                    "Click the tracks of the block; Esc to finish.",
                    "Gleise des Blocks anklicken; Esc zum Beenden."
                ))
                .small()
                .color(pal.accent),
            );
        }

        // ---- sensors
        super::RailApp::section(ui, &pal, lang::tr!("Détecteurs", "Detectors", "Melder"));
        let sensors = self.layout.control.sensors.clone();
        if sensors.is_empty() {
            ui.label(
                RichText::new(lang::tr!(
                    "Un détecteur s'allume au passage d'un train et compte les passages.",
                    "A detector lights up when a train passes, and counts the passes.",
                    "Ein Melder leuchtet auf, wenn ein Zug vorbeifährt, und zählt die Vorbeifahrten."
                ))
                .small()
                .color(pal.text_weak),
            );
        }
        for s in &sensors {
            let st = self.ctl.watch.state(s.id);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(UVec2::splat(12.0), Sense::hover());
                let lit = st.active.is_some();
                let c = if lit { Color32::from_rgb(250, 204, 21) } else { Color32::from_gray(90) };
                ui.painter().rect_filled(dot.shrink(1.5), 2.0, c);
                let mut name = s.name.clone();
                if ui.add(egui::TextEdit::singleline(&mut name).desired_width(96.0)).changed() {
                    let id = s.id;
                    self.edit_field(ui.ctx(), format!("sensor {id}"), |l| {
                        if let Some(x) = l.control.sensors.iter_mut().find(|x| x.id == id) {
                            x.name = name;
                        }
                    });
                }
                ui.label(
                    RichText::new(lang::trf!(
                        "{} passage{}",
                        "{} train{} seen",
                        "{0} [[Zug|Züge]] gezählt{1:.0}",
                        st.count,
                        plural(st.count as usize)
                    ))
                    .small(),
                );
            });
            if let Some(last) = &st.last_train {
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(lang::trf!("dernier : {last}", "last: {last}", "zuletzt: {last}"))
                            .small()
                            .color(pal.text_weak),
                    );
                });
            }
        }
        ui.horizontal(|ui| {
            let placing = self.run.tool == Tool::Sensors;
            if ui
                .add(egui::Button::selectable(
                    placing,
                    lang::tr!(
                        "Poser / retirer des détecteurs",
                        "Place / remove detectors",
                        "Melder setzen / entfernen"
                    ),
                ))
                .clicked()
            {
                self.run.tool = if placing { Tool::Drive } else { Tool::Sensors };
            }
            if !sensors.is_empty()
                && ui
                    .small_button(lang::tr!("Remettre à zéro", "Reset", "Zurücksetzen"))
                    .on_hover_text(lang::tr!("Compteurs de passages", "Pass counters", "Zähler der Vorbeifahrten"))
                    .clicked()
            {
                self.ctl.watch.reset();
            }
        });
        if self.run.tool == Tool::Sensors {
            ui.label(
                RichText::new(lang::tr!(
                    "Cliquez sur la voie pour poser un détecteur, sur un détecteur pour le retirer.",
                    "Click the track to place a detector, a detector to remove it.",
                    "Klick auf das Gleis setzt einen Melder, Klick auf einen Melder entfernt ihn."
                ))
                .small()
                .color(pal.accent),
            );
        }

        // ---- turnouts
        super::RailApp::section(ui, &pal, lang::tr!("Moteurs d'aiguillage", "Turnout motors", "Weichenantriebe"));
        let mut turnouts: Vec<(PartId, Vec2)> = net
            .nodes
            .iter()
            .filter(|(_, n)| n.positions > 1 && !n.bridge)
            .filter_map(|(&id, _)| Some((id, self.layout.part_bounds(self.layout.part(id)?).center())))
            .collect();
        if turnouts.is_empty() {
            ui.label(
                RichText::new(lang::tr!(
                    "Aucun aiguillage sur ce réseau.",
                    "No turnout on this layout.",
                    "Keine Weiche auf dieser Anlage."
                ))
                .small()
                .color(pal.text_weak),
            );
            return;
        }
        // by address, then left to right
        let addr = |me: &Self, id: PartId| me.layout.control.motor(id).map_or(u32::MAX, |m| m.address);
        turnouts.sort_by(|a, b| addr(self, a.0).cmp(&addr(self, b.0)).then(a.1.x.total_cmp(&b.1.x)));
        let dups = self.layout.control.duplicate_addresses();
        for (id, _) in &turnouts {
            let pos = self.run.sim.position(*id);
            let row = ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if pos == 0 {
                        lang::tr!("direct", "straight", "gerade")
                    } else {
                        lang::tr!("dévié", "diverging", "abzweigend")
                    })
                    .small()
                    .color(pal.text_weak),
                )
                .on_hover_text(lang::tr!("Position actuelle", "Current position", "Aktuelle Stellung"));
                self.motor_row(ui, *id, &dups);
            });
            if ui.rect_contains_pointer(row.response.rect) {
                self.elec.glow = vec![*id];
            }
        }
        let missing = turnouts.iter().filter(|(id, _)| self.layout.control.motor(*id).is_none()).count();
        if missing > 0
            && ui
                .small_button(lang::tr!(
                    "Numéroter les aiguillages sans adresse",
                    "Number the turnouts without an address",
                    "Weichen ohne Adresse nummerieren"
                ))
                .clicked()
        {
            let ids: Vec<PartId> = turnouts.iter().map(|t| t.0).collect();
            self.edit(|l| {
                for id in ids {
                    l.control.motor_mut(id);
                }
            });
        }
    }

    /// Name and address of a turnout's motor, editable; a button to give one if it has none.
    pub(super) fn motor_row(&mut self, ui: &mut Ui, id: PartId, dups: &std::collections::HashSet<u32>) {
        let pal = self.pal;
        let Some(m) = self.layout.control.motor(id).cloned() else {
            if ui
                .small_button(lang::tr!("+ Adresse", "+ Address", "+ Adresse"))
                .on_hover_text(lang::tr!(
                    "Donner une adresse au moteur de cet aiguillage",
                    "Give an address to this turnout's motor",
                    "Dem Antrieb dieser Weiche eine Adresse geben"
                ))
                .clicked()
            {
                self.edit(|l| {
                    l.control.motor_mut(id);
                });
            }
            return;
        };
        let mut name = m.name.clone();
        let r = ui.add(
            egui::TextEdit::singleline(&mut name)
                .hint_text(lang::tr!("Aiguillage", "Turnout", "Weiche"))
                .desired_width(84.0),
        );
        let mut address = m.address;
        let a = ui
            .add(crate::library::num(&mut address).range(1..=u32::from(MAX_ACCESSORY)).prefix("adr. "))
            .on_hover_text(lang::tr!(
                "Adresse numérique (DCC) du moteur",
                "Digital (DCC) address of the motor",
                "Digitale Adresse (DCC) des Antriebs"
            ));
        if r.changed() || a.changed() {
            self.edit_field(ui.ctx(), format!("motor {id}"), |l| {
                let x = l.control.motor_mut(id);
                x.name = name;
                x.address = address;
            });
        }
        if !(1..=u32::from(MAX_ACCESSORY)).contains(&m.address) {
            let text = lang::trf!(
                "hors limites (1 à {MAX_ACCESSORY})",
                "out of range (1 to {MAX_ACCESSORY})",
                "außerhalb des Bereichs (1 bis {MAX_ACCESSORY})"
            );
            ui.label(RichText::new(text).small().color(pal.error));
        }
        if dups.contains(&m.address) {
            ui.label(
                RichText::new(lang::tr!("adresse en double", "address used twice", "Adresse doppelt vergeben"))
                    .small()
                    .color(pal.warn),
            );
        }
        if ui
            .small_button("✕")
            .on_hover_text(lang::tr!("Retirer le moteur", "Remove the motor", "Antrieb entfernen"))
            .clicked()
        {
            self.edit(|l| l.control.remove_motor(id));
        }
    }

    /// Build-mode inspector: the motor of the selected turnout.
    pub(super) fn motor_inspector(&mut self, ui: &mut Ui, id: PartId) {
        let Some(p) = self.layout.part(id) else { return };
        let def = self.layout.def_of(p);
        if def.routes.len() < 2 || def.mover.is_some() {
            return;
        }
        Self::section(ui, &self.pal.clone(), lang::tr!("Moteur d'aiguillage", "Turnout motor", "Weichenantrieb"));
        let dups = self.layout.control.duplicate_addresses();
        ui.horizontal(|ui| self.motor_row(ui, id, &dups));
    }

    /// Demo state: two blocks, a sensor and numbered turnouts, trains running.
    pub(super) fn demo_control(&mut self) {
        if self.layout.parts.is_empty() {
            return;
        }
        let ids: Vec<PartId> = self.layout.parts.iter().map(|p| p.id).collect();
        let n = ids.len();
        let l = &mut self.layout;
        let a = l.control.add_block();
        let b = l.control.add_block();
        for (k, &id) in ids.iter().enumerate() {
            if k < n / 3 {
                l.control.toggle_block_part(a, id);
            } else if (n / 2..n / 2 + n / 4).contains(&k) {
                l.control.toggle_block_part(b, id);
            }
            if l.def_of(l.part(id).unwrap()).routes.len() > 1 {
                l.control.motor_mut(id);
            }
        }
        l.control.add_sensor(ids[n / 4], 0, 20.0);
        l.control.add_sensor(ids[3 * n / 4], 0, 20.0);
        self.rev += 1;
        self.demo_trains();
    }

    pub(super) fn control_status(&self) -> Option<String> {
        match self.run.tool {
            Tool::Blocks => {
                let name = self.ctl.block_edit.and_then(|b| self.layout.control.block(b)).map(|b| b.name.clone());
                Some(lang::trf!(
                    "Cliquez une voie pour l'ajouter à « {} » ou l'en retirer · Échap : terminer",
                    "Click a track to add it to “{}” or take it out · Esc: finish",
                    "Gleis anklicken, um es zu „{0}“ hinzuzufügen oder daraus zu entfernen · Esc: fertig",
                    name.unwrap_or_default()
                ))
            }
            Tool::Sensors => Some(
                lang::tr!(
                    "Cliquez sur la voie pour poser un détecteur, sur un détecteur pour le retirer · Échap : terminer",
                    "Click the track to place a detector, a detector to remove it · Esc: finish",
                    "Klick auf das Gleis setzt einen Melder, Klick auf einen Melder entfernt ihn · Esc: fertig"
                )
                .into(),
            ),
            _ => None,
        }
    }
}
