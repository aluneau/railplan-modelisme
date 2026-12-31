//! Buttons of a control panel, standing on the plan: one click sets a whole route.

use super::operate::Tool;
use super::{RailApp, ToastKind, plural};
use egui::{Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use geom::Vec2;
use model::control::{Button, Order, carry_out, differences, standing};
use model::network::Network;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ButtonUi {
    /// Those that are on.
    pub lit: HashSet<u32>,
    /// How everything stood when a button was placed, or its route begun again.
    before: HashMap<u32, Vec<Order>>,
    /// Where they were drawn.
    places: Vec<(u32, Rect)>,
    drag: Option<u32>,
}

fn route_text(b: &Button) -> String {
    let count = |f: fn(&Order) -> bool| b.on.iter().filter(|o| f(o)).count();
    let (t, s) = (count(|o| matches!(o, Order::Turnout { .. })), count(|o| matches!(o, Order::Signal { .. })));
    let mut out = Vec::new();
    if t > 0 {
        out.push(lang::trf!("{t} aiguillage{}", "{t} turnout{}", "{t} [[Weiche|Weichen]]{0:.0}", plural(t)));
    }
    if s > 0 {
        out.push(match s {
            1 => lang::tr!("1 signal", "1 signal", "1 Signal").to_owned(),
            _ => lang::trf!("{s} signaux", "{s} signals", "{s} Signale"),
        });
    }
    out.join(" · ")
}

impl RailApp {
    pub(super) fn button_under(&self, at: Option<Pos2>) -> Option<u32> {
        let at = at.filter(|_| !self.view3d.on)?;
        self.buttons.places.iter().rev().find(|(_, r)| r.expand(2.0).contains(at)).map(|p| p.0)
    }

    pub(super) fn place_button(&mut self, net: &Network, at: Vec2) {
        let now = standing(&self.layout, net, &self.run.sim);
        let id = self.edit(|l| l.control.add_button(at));
        self.buttons.before.insert(id, now);
        self.run.tool = Tool::Drive;
        self.notify(
            lang::tr!(
                "Bouton posé : réglez les aiguillages et les signaux, puis « Mémoriser » à droite",
                "Button placed: set the turnouts and signals, then “Memorise” on the right",
                "Taste gesetzt: Stellen Sie Weichen und Signale, dann rechts „Merken“"
            ),
            ToastKind::Success,
        );
    }

    /// Keep how the turnouts and signals stand now as the route of a button.
    pub(super) fn memorise(&mut self, net: &Network, id: u32) {
        let now = standing(&self.layout, net, &self.run.sim);
        let Some(b) = self.layout.control.buttons.iter().find(|b| b.id == id) else { return };
        let before = self.buttons.before.get(&id).cloned().unwrap_or_else(|| {
            // begun in another session: what the button put back is what there was
            let old = |o: &Order| {
                b.off.iter().find(|x| match (o, x) {
                    (Order::Turnout { part: a, .. }, Order::Turnout { part: b, .. }) => a == b,
                    (Order::Signal { part: a, end: e, .. }, Order::Signal { part: b, end: f, .. }) => (a, e) == (b, f),
                    _ => false,
                })
            };
            now.iter().map(|o| *old(o).unwrap_or(o)).collect()
        });
        let (on, off) = differences(&now, &before);
        if on.is_empty() {
            self.notify(
                lang::tr!(
                    "Rien n'a changé : basculez d'abord les aiguillages de l'itinéraire",
                    "Nothing has changed: first throw the turnouts of the route",
                    "Nichts hat sich geändert: Stellen Sie zuerst die Weichen der Fahrstraße"
                ),
                ToastKind::Info,
            );
            return;
        }
        self.edit(|l| {
            if let Some(b) = l.control.button_mut(id) {
                (b.on, b.off) = (on, off);
            }
        });
        self.buttons.lit.insert(id);
        self.buttons.before.insert(id, before);
        self.notify(
            lang::tr!(
                "Itinéraire mémorisé : cliquez le bouton pour l'allumer ou l'éteindre",
                "Route memorised: click the button to switch it on or off",
                "Fahrstraße gemerkt: Klick auf die Taste schaltet sie ein oder aus"
            ),
            ToastKind::Success,
        );
    }

    pub(super) fn press_button(&mut self, net: &Network, id: u32) {
        let Some(b) = self.layout.control.buttons.iter().find(|b| b.id == id).cloned() else { return };
        let on = !self.buttons.lit.contains(&id);
        let orders = if on { &b.on } else { &b.off };
        if orders.is_empty() && b.on_script.is_empty() && b.off_script.is_empty() {
            self.notify(
                lang::tr!(
                    "Ce bouton ne commande rien encore : réglez les aiguillages, puis « Mémoriser » à droite",
                    "This button does nothing yet: set the turnouts, then “Memorise” on the right",
                    "Diese Taste bewirkt noch nichts: Stellen Sie die Weichen, dann rechts „Merken“"
                ),
                ToastKind::Info,
            );
            return;
        }
        let mut signals = Vec::new();
        for o in orders {
            match *o {
                // through the command station, which sends the order and may refuse it
                Order::Turnout { part, position } => {
                    let n = net.nodes.get(&part).map_or(0, |n| n.positions);
                    for _ in 0..n {
                        let was = self.run.sim.position(part);
                        if was == position {
                            break;
                        }
                        self.throw_turnout(net, part);
                        if self.run.sim.position(part) == was {
                            return;
                        }
                    }
                }
                o => signals.push(o),
            }
        }
        if !signals.is_empty() {
            carry_out(&signals, &mut self.layout, net, &mut self.run.sim);
            self.rev += 1;
        }
        if on {
            self.buttons.lit.insert(id);
        } else {
            self.buttons.lit.remove(&id);
        }
    }

    pub(super) fn draw_buttons(&mut self, painter: &egui::Painter, hover: Option<Pos2>) {
        self.buttons.places.clear();
        let pal = self.pal;
        for b in &self.layout.control.buttons {
            let lit = self.buttons.lit.contains(&b.id);
            let g = painter.layout_no_wrap(b.name.clone(), FontId::proportional(12.0), pal.text);
            let size = g.size() + UVec2::new(34.0, 12.0);
            let r = Rect::from_center_size(self.cam.to_screen(b.at), size);
            let hot = hover.is_some_and(|h| r.contains(h));
            let edge = if hot || lit { pal.accent } else { pal.text_weak };
            painter.rect(r, 8.0, pal.card, Stroke::new(if hot { 2.0 } else { 1.2 }, edge), StrokeKind::Inside);
            let lamp = Pos2::new(r.min.x + 14.0, r.center().y);
            let c = if lit { pal.ok } else { pal.border };
            if lit {
                painter.circle_filled(lamp, 8.0, pal.ok.gamma_multiply(0.25));
            }
            painter.circle(lamp, 5.0, c, Stroke::new(1.0, Color32::from_black_alpha(70)));
            painter.galley(Pos2::new(r.min.x + 25.0, r.min.y + 6.0), g, pal.text);
            self.buttons.places.push((b.id, r));
        }
    }

    /// Drag a button to another place. True while one is held.
    pub(super) fn drag_buttons(&mut self, resp: &egui::Response) -> bool {
        if resp.drag_started() {
            let from = resp.ctx.input(|i| i.pointer.press_origin());
            self.buttons.drag = self.button_under(from);
            if self.buttons.drag.is_some() {
                self.history.record(&self.layout);
            }
        }
        let Some(id) = self.buttons.drag else { return false };
        if resp.drag_stopped() {
            self.buttons.drag = None;
        }
        let d = resp.drag_delta();
        if let Some(b) = self.layout.control.button_mut(id) {
            b.at = b.at + Vec2::new(f64::from(d.x), -f64::from(d.y)) * (1.0 / self.cam.scale);
            self.rev += 1;
        }
        true
    }

    pub(super) fn buttons_panel(&mut self, ui: &mut Ui, net: &Network) {
        let pal = self.pal;
        Self::section(ui, &pal, lang::tr!("Boutons d'itinéraire", "Route buttons", "Fahrstraßentasten"));
        let weak = |t: &str| RichText::new(t.to_owned()).small().color(pal.text_weak);
        let all = self.layout.control.buttons.clone();
        if all.is_empty() {
            ui.label(weak(lang::tr!(
                "Un bouton posé sur le plan règle plusieurs aiguillages et signaux d'un seul clic.",
                "A button on the plan sets several turnouts and signals with one click.",
                "Eine Taste auf dem Plan stellt mehrere Weichen und Signale mit einem Klick."
            )));
        }
        for b in &all {
            let id = b.id;
            ui.horizontal(|ui| {
                let (dot, r) = ui.allocate_exact_size(UVec2::splat(14.0), Sense::click());
                let lit = self.buttons.lit.contains(&id);
                ui.painter().circle(
                    dot.center(),
                    5.0,
                    if lit { pal.ok } else { pal.border },
                    Stroke::new(1.0, pal.text_weak),
                );
                if r.on_hover_text(lang::tr!("Allumer ou éteindre", "Switch on or off", "Ein- oder ausschalten"))
                    .clicked()
                {
                    self.press_button(net, id);
                }
                let mut name = b.name.clone();
                if ui.add(egui::TextEdit::singleline(&mut name).desired_width(96.0)).changed() {
                    self.edit_field(ui.ctx(), format!("button {id}"), |l| {
                        if let Some(b) = l.control.button_mut(id) {
                            b.name = name;
                        }
                    });
                }
                if ui
                    .small_button("✕")
                    .on_hover_text(lang::tr!("Supprimer ce bouton", "Delete this button", "Diese Taste löschen"))
                    .clicked()
                {
                    self.edit(|l| l.control.buttons.retain(|b| b.id != id));
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let route = route_text(b);
                if route.is_empty() {
                    ui.label(weak(lang::tr!("sans itinéraire", "no route", "keine Fahrstraße")));
                } else {
                    ui.label(weak(&route));
                }
                let tip = lang::tr!(
                    "Réglez les aiguillages et les signaux comme il faut, puis cliquez ici",
                    "Set the turnouts and signals the way you want, then click here",
                    "Stellen Sie Weichen und Signale wie gewünscht, dann klicken Sie hier"
                );
                if ui.small_button(lang::tr!("Mémoriser", "Memorise", "Merken")).on_hover_text(tip).clicked() {
                    self.memorise(net, id);
                }
            });
            egui::CollapsingHeader::new(weak(lang::tr!("Programme extérieur", "Outside program", "Externes Programm")))
                .id_salt(("button script", id))
                .show(ui, |ui| {
                    ui.label(weak(lang::tr!(
                        "Commandes gardées telles quelles pour JMRI ou un autre programme.",
                        "Commands kept as they are for JMRI or another program.",
                        "Befehle, die unverändert für JMRI oder ein anderes Programm aufbewahrt werden."
                    )));
                    for (k, label) in
                        [lang::tr!("Allumé", "On", "Ein"), lang::tr!("Éteint", "Off", "Aus")].into_iter().enumerate()
                    {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            let mut t = if k == 0 { b.on_script.clone() } else { b.off_script.clone() };
                            if ui.add(egui::TextEdit::singleline(&mut t).desired_width(170.0)).changed() {
                                self.edit_field(ui.ctx(), format!("script {id} {k}"), |l| {
                                    if let Some(b) = l.control.button_mut(id) {
                                        *(if k == 0 { &mut b.on_script } else { &mut b.off_script }) = t;
                                    }
                                });
                            }
                        });
                    }
                });
        }
        let placing = self.run.tool == Tool::Buttons;
        if ui
            .add(egui::Button::selectable(
                placing,
                lang::tr!("+ Poser un bouton", "+ Place a button", "+ Taste setzen"),
            ))
            .clicked()
        {
            self.run.tool = if placing { Tool::Drive } else { Tool::Buttons };
        }
        if placing {
            ui.label(
                RichText::new(lang::tr!(
                    "Cliquez sur le plan, à côté de la voie. Un bouton se déplace en le glissant.",
                    "Click on the plan, beside the track. Drag a button to move it.",
                    "Klicken Sie auf den Plan, neben das Gleis. Eine Taste lässt sich durch Ziehen verschieben."
                ))
                .small()
                .color(pal.accent),
            );
        }
    }
}
