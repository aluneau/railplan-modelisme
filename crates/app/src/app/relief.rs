//! Heights mode: fix joint heights, see grades, clearances and the profile.

use super::operate::Mode;
use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
use crate::render::PartLook;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2 as UVec2};
use model::EndRef;
use model::elevation::{Elevations, default_clearance};
use model::network::Step;

/// Height being edited: which joint, the value in cm, where the editor shows.
#[derive(Debug, Clone, Copy)]
pub struct HeightEdit {
    pub end: EndRef,
    pub mm: f64,
    pub at: Pos2,
}

pub fn grade_color(grade: f64, max: f64) -> Color32 {
    let g = grade.abs();
    if g < 0.05 {
        Color32::from_rgb(0x64, 0x74, 0x8B)
    } else if g <= max * 0.67 {
        Color32::from_rgb(0x16, 0xA3, 0x4A)
    } else if g <= max {
        Color32::from_rgb(0xF5, 0x9E, 0x0B)
    } else {
        Color32::from_rgb(0xDC, 0x26, 0x26)
    }
}

use model::units::len as cm;

fn pct(g: f64) -> String {
    format!("{:.1} %", g.abs()).replace('.', lang::point())
}

/// Heights mode: the heights computed, and the one being edited.
pub struct ReliefUi {
    pub elev: Elevations,
    pub elev_rev: u64,
    pub edit: Option<HeightEdit>,
    pub profile_start: Option<Step>,
}

impl Default for ReliefUi {
    fn default() -> Self {
        ReliefUi { elev: Elevations::default(), elev_rev: u64::MAX, edit: None, profile_start: None }
    }
}

impl RailApp {
    /// Heights, grades and crossings, recomputed when the layout changed.
    pub(super) fn elevations(&mut self) -> &Elevations {
        if self.relief.elev_rev != self.rev {
            self.network();
            self.relief.elev = Elevations::compute(&self.layout, &self.run.net);
            self.relief.elev_rev = self.rev;
        }
        &self.relief.elev
    }

    /// Part indices in drawing order: lower tracks first, so bridges show on top.
    pub(super) fn draw_order(&mut self) -> Vec<usize> {
        // parts on hidden layers are not drawn
        let mut order: Vec<usize> =
            (0..self.layout.parts.len()).filter(|&i| self.layout.layer_visible(self.layout.parts[i].layer)).collect();
        if self.layout.heights.is_empty() {
            return order;
        }
        let e = self.elevations().clone();
        let h: Vec<f64> =
            self.layout.parts.iter().map(|p| e.part_height(p.id, self.layout.def_of(p).ends.len())).collect();
        order.sort_by(|&a, &b| h[a].total_cmp(&h[b]));
        order
    }

    // ------------------------------------------------------------------ panel

    pub(super) fn relief_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.add_space(4.0);
        ui.label(bold(lang::tr!("Altitudes", "Heights", "Höhen")).size(18.0));
        ui.add_space(4.0);
        ui.label(
            RichText::new(lang::tr!(
                "Cliquez sur un raccord pour fixer sa hauteur. Entre deux hauteurs fixées, la pente est calculée \
                 pour être régulière.",
                "Click a joint to set its height. Between two set heights, the grade is worked out to be even.",
                "Klicken Sie eine Verbindung an, um ihre Höhe festzulegen. Zwischen zwei festen Höhen wird \
                 die Steigung gleichmäßig berechnet."
            ))
            .color(pal.text_weak),
        );
        if self.layout.parts.is_empty() {
            return;
        }
        let e = self.elevations().clone();
        let max = self.layout.relief.max_grade;

        Self::section(ui, &pal, lang::tr!("Résumé", "Summary", "Übersicht"));
        let fixed = e.fixed.iter().filter(|f| **f).count();
        if e.is_flat() {
            ui.label(
                RichText::new(lang::tr!(
                    "Le réseau est entièrement à plat.",
                    "The layout is completely flat.",
                    "Die Anlage ist völlig eben."
                ))
                .color(pal.text_weak),
            );
        } else {
            let g = e.max_grade();
            ui.horizontal(|ui| {
                ui.label(lang::tr!("Pente la plus forte", "Steepest grade", "Größte Steigung"));
                ui.label(bold(pct(g)).color(grade_color(g, max)));
            });
            ui.horizontal(|ui| {
                ui.label(lang::tr!("Point le plus haut", "Highest point", "Höchster Punkt"));
                ui.label(bold(cm(e.top())));
            });
        }
        ui.label(
            RichText::new(lang::trf!(
                "{fixed} hauteur{} fixée{}",
                "{fixed} set height{0}{1:.0}",
                "{fixed} [[feste Höhe|feste Höhen]]{0:.0}{1:.0}",
                plural(fixed),
                plural(fixed)
            ))
            .small()
            .color(pal.text_weak),
        );

        if !self.layout.heights.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(lang::tr!("Tout déplacer", "Move everything", "Alles verschieben")).small());
                // a centimetre, or half an inch
                let step = if model::units::get() == model::units::Units::Metric { 10.0 } else { 12.7 };
                for (label, by) in [(format!("▲ {}", cm(step)), step), (format!("▼ {}", cm(step)), -step)] {
                    let tip = lang::tr!(
                        "Monter ou descendre toutes les hauteurs fixées, sans passer sous la table",
                        "Raise or lower all the set heights, without going under the table",
                        "Alle festen Höhen anheben oder absenken, ohne unter die Platte zu geraten"
                    );
                    if ui.small_button(label).on_hover_text(tip).clicked() {
                        self.edit(|l| l.shift_heights(by));
                    }
                }
            });
        }

        Self::section(ui, &pal, lang::tr!("Pentes", "Grades", "Steigungen"));
        for (label, g) in [
            (lang::tr!("à plat", "flat", "eben"), 0.0),
            (lang::tr!("douce", "gentle", "sanft"), max * 0.5),
            (lang::tr!("forte, à la limite", "steep, at the limit", "steil, an der Grenze"), max * 0.9),
            (lang::tr!("trop forte", "too steep", "zu steil"), max * 1.5),
        ] {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(UVec2::new(22.0, 6.0), Sense::hover());
                ui.painter().rect_filled(r, 3.0, grade_color(g, max));
                ui.label(RichText::new(label).small());
            });
        }
        ui.label(
            RichText::new(lang::tr!(
                "Les flèches sur la voie montrent le sens de la montée.",
                "The arrows on the track point uphill.",
                "Die Pfeile auf dem Gleis zeigen bergauf."
            ))
            .small()
            .color(pal.text_weak),
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(lang::tr!(
                    "Pente maximale admise",
                    "Steepest grade allowed",
                    "Größte zulässige Steigung"
                ))
                .small(),
            );
            let mut max = self.layout.relief.max_grade;
            let r = ui.add(crate::library::num(&mut max).range(0.5..=8.0).speed(0.1).suffix(" %")).on_hover_text(
                lang::tr!(
                    "Au-delà, la voie est en rouge. 2 à 3 % conviennent à la plupart des trains H0.",
                    "Beyond it, track is red. 2 to 3% suits most H0 trains.",
                    "Darüber wird das Gleis rot. 2 bis 3 % passen für die meisten H0-Züge."
                ),
            );
            if r.changed() {
                self.edit_field(ui.ctx(), "max grade", |l| l.relief.max_grade = max);
            }
        });

        Self::section(ui, &pal, lang::tr!("Croisements", "Crossings", "Überführungen"));
        if e.crossings.is_empty() {
            ui.label(
                RichText::new(lang::tr!(
                    "Aucune voie ne passe au-dessus d'une autre.",
                    "No track passes over another.",
                    "Kein Gleis führt über ein anderes."
                ))
                .small()
                .color(pal.text_weak),
            );
        }
        let mut goto = None;
        for c in &e.crossings {
            let (icon, color, text) = if c.too_low {
                (
                    "✖",
                    pal.error,
                    lang::trf!(
                        "Trop bas : {} (il faut {})",
                        "Too low: {} ({} needed)",
                        "Zu niedrig: {0} ({1} nötig)",
                        cm(c.clearance),
                        cm(e.clearance)
                    ),
                )
            } else {
                ("✔", pal.ok, lang::trf!("Passage à {}", "Passes at {}", "Durchfahrt {0}", cm(c.clearance)))
            };
            if ui
                .add(egui::Button::new(RichText::new(format!("{icon}  {text}")).color(color)).frame(false))
                .on_hover_text(lang::tr!("Voir ce croisement", "See this crossing", "Diese Stelle zeigen"))
                .clicked()
            {
                goto = Some(c.at);
            }
        }
        if let Some(at) = goto {
            let px = self.cam.to_screen(at);
            self.cam.pan(self.cam.viewport.center() - px);
        }
        let gauge = self.layout.parts.first().map_or(16.5, |p| catalog::gauge_mm(&self.layout.def_of(p).scale));
        let mut clear = e.clearance;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(lang::tr!("Hauteur libre minimale", "Smallest headroom", "Kleinste Durchfahrtshöhe"))
                    .small(),
            );
            let r = ui.add(crate::library::len_field(&mut clear, 20.0..=300.0)).on_hover_text(lang::tr!(
                "D'un rail à l'autre, tablier compris",
                "From rail to rail, bridge deck included",
                "Von Schiene zu Schiene, mit Brückenplatte"
            ));
            if r.changed() {
                self.layout.relief.min_clearance = Some(clear);
                self.rev += 1;
            }
        });
        if self.layout.relief.min_clearance.is_some()
            && ui
                .small_button(lang::trf!(
                    "Valeur usuelle ({})",
                    "Usual value ({})",
                    "Üblicher Wert ({0})",
                    cm(default_clearance(gauge))
                ))
                .clicked()
        {
            self.layout.relief.min_clearance = None;
            self.rev += 1;
        }

        if !self.layout.heights.is_empty() {
            ui.add_space(10.0);
            if ui.button(lang::tr!("Tout remettre à plat", "Make everything flat", "Alles eben machen")).clicked() {
                self.edit(|l| l.heights.clear());
                self.notify(
                    lang::tr!(
                        "Toutes les hauteurs ont été effacées",
                        "All heights were cleared",
                        "Alle Höhen wurden gelöscht"
                    ),
                    ToastKind::Info,
                );
            }
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(lang::tr!(
                "Astuce : cliquez sur une voie pour voir son profil en long.",
                "Tip: click a track to see its side view.",
                "Tipp: Klicken Sie ein Gleis an, um sein Höhenprofil zu sehen."
            ))
            .small()
            .color(pal.text_weak),
        );
    }

    // ------------------------------------------------------------------ canvas

    pub(super) fn relief_canvas(&mut self, ui: &mut Ui) {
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
        let e = self.elevations().clone();
        let max = self.layout.relief.max_grade;
        let hover = resp.hover_pos().filter(|_| !self.edit_ui.taking_picture());
        self.pointer_world = hover.map(|p| self.cam.to_world(p));
        let node_under = hover.and_then(|h| {
            e.pos
                .iter()
                .enumerate()
                .map(|(k, p)| (k, self.cam.to_screen(*p).distance(h)))
                .filter(|(_, d)| *d < 11.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(k, _)| k)
        });
        let part_under = if node_under.is_none() {
            self.pointer_world.and_then(|w| self.layout.pick(w, (14.0 / self.cam.scale).max(8.0)))
        } else {
            None
        };

        if resp.clicked() {
            if let Some(k) = node_under {
                self.relief.edit = Some(HeightEdit {
                    end: e.end_of[k],
                    mm: e.height[k],
                    at: self.cam.to_screen(e.pos[k]) + UVec2::new(14.0, -10.0),
                });
            } else if let Some(id) = part_under {
                self.relief.edit = None;
                self.relief.profile_start = Some(Step { part: id, path: 0, forward: true });
            } else {
                self.relief.edit = None;
            }
        }

        // ---- drawing
        painter.rect_filled(resp.rect, 0.0, pal.canvas);
        self.draw_backdrop(&painter);
        self.draw_decor_under(&painter, &ctx);
        self.draw_clearance(&painter);
        for i in self.draw_order() {
            let p = &self.layout.parts[i];
            let look = if part_under == Some(p.id) {
                PartLook { halo: Some(pal.accent.gamma_multiply(0.2)), alpha: 1.0, ..PartLook::NORMAL }
            } else {
                PartLook::NORMAL
            };
            self.draw_track(&painter, p, &look);
        }
        self.draw_clashes(&painter);
        // grade along each piece, with an arrow uphill
        let width = (self.cam.scale as f32 * 4.0).clamp(2.0, 5.0);
        for g in &e.grades {
            let Some(node) = net.nodes.get(&g.part) else { continue };
            let color = grade_color(g.grade(), max);
            for s in node.path_segments(g.path) {
                let pts: Vec<Pos2> = s.points(0.5).into_iter().map(|p| self.cam.to_screen(p)).collect();
                painter.add(Shape::line(pts, Stroke::new(width, color.gamma_multiply(0.9))));
            }
            let screen_len = g.length * self.cam.scale;
            if g.grade().abs() >= 0.05 && screen_len > 40.0 {
                let up = g.grade() > 0.0;
                let (mid, dir) = node.point_at(g.path, up, g.length / 2.0);
                let c = self.cam.to_screen(mid);
                let d = UVec2::new(dir.x as f32, -dir.y as f32);
                let n = UVec2::new(-d.y, d.x);
                let tip = c + d * 6.0;
                painter.add(Shape::convex_polygon(
                    vec![tip, c - d * 4.0 + n * 5.0, c - d * 4.0 - n * 5.0],
                    color,
                    Stroke::new(1.0, Color32::WHITE),
                ));
                if screen_len > 90.0 {
                    let off = n * 16.0;
                    painter.text(c + off, Align2::CENTER_CENTER, pct(g.grade()), FontId::proportional(11.0), color);
                }
            }
        }
        // crossings
        for c in &e.crossings {
            let p = self.cam.to_screen(c.at);
            let color = if c.too_low { pal.error } else { pal.ok };
            painter.circle_stroke(p, 12.0, Stroke::new(2.5, color));
            painter.text(
                p + UVec2::new(15.0, -15.0),
                Align2::LEFT_BOTTOM,
                format!(
                    "{} {}",
                    if c.too_low {
                        lang::tr!("trop bas :", "too low:", "zu niedrig:")
                    } else {
                        lang::tr!("pont", "bridge", "Brücke")
                    },
                    cm(c.clearance)
                ),
                FontId::proportional(11.5),
                color,
            );
        }
        // joints with their heights
        let show_all = self.cam.scale > 0.55;
        for k in 0..e.pos.len() {
            let c = self.cam.to_screen(e.pos[k]);
            let hot = node_under == Some(k) || self.relief.edit.is_some_and(|h| e.node(h.end) == Some(k));
            if e.fixed[k] {
                painter.circle(c, if hot { 8.0 } else { 6.5 }, pal.accent, Stroke::new(2.0, Color32::WHITE));
            } else {
                painter.circle(c, if hot { 6.0 } else { 3.5 }, pal.card, Stroke::new(1.5, pal.text_weak));
            }
            if e.fixed[k] || hot || (show_all && e.height[k].abs() > 0.05) {
                let text = cm(e.height[k]);
                let font = FontId::proportional(if e.fixed[k] { 12.5 } else { 11.0 });
                let color = if e.fixed[k] { pal.text } else { pal.text_weak };
                let g = painter.layout_no_wrap(text, font, color);
                let r =
                    Rect::from_min_size(c + UVec2::new(9.0, -g.size().y - 6.0), g.size()).expand2(UVec2::new(4.0, 1.0));
                painter.rect_filled(r, 4.0, pal.card.gamma_multiply(0.9));
                painter.galley(r.min + UVec2::new(4.0, 1.0), g, color);
            }
        }

        // hints
        let hint = if node_under.is_some() {
            Some(lang::tr!(
                "Fixer la hauteur de ce raccord",
                "Set the height of this joint",
                "Höhe dieser Verbindung festlegen"
            ))
        } else if part_under.is_some() {
            Some(lang::tr!(
                "Voir le profil en long depuis ici",
                "See the side view from here",
                "Höhenprofil ab hier ansehen"
            ))
        } else {
            None
        };
        if let (Some(h), Some(text)) = (hover, hint) {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.0), pal.text);
            let r = Rect::from_min_size(h + UVec2::new(14.0, 18.0), g.size()).expand2(UVec2::new(8.0, 5.0));
            painter.rect(r, 6.0, pal.card, Stroke::new(1.0, pal.border), StrokeKind::Inside);
            painter.galley(r.min + UVec2::new(8.0, 5.0), g, pal.text);
        }
        self.height_editor(&ctx);
    }

    /// Small floating editor next to the clicked joint.
    fn height_editor(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.relief.edit else { return };
        let pal = self.pal;
        let fixed = self.elevations().is_fixed(ed.end);
        let partner = self.run.net.links.get(&ed.end).copied();
        let mut close = false;
        let mut commit = None;
        let mut clear = false;
        egui::Area::new(egui::Id::unique("height_editor")).fixed_pos(ed.at).order(egui::Order::Foreground).show(
            ctx,
            |ui| {
                egui::Frame::popup(ui.style()).fill(pal.card).show(ui, |ui| {
                    ui.label(bold(lang::tr!("Hauteur du rail", "Height of the rail", "Höhe der Schiene")));
                    ui.horizontal(|ui| {
                        let r = ui.add(crate::library::len_field(&mut ed.mm, -300.0..=2000.0));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            commit = Some(ed.mm);
                        }
                        if ui.button(lang::tr!("✔ Fixer", "✔ Set", "✔ Festlegen")).clicked() {
                            commit = Some(ed.mm);
                        }
                    });
                    ui.horizontal(|ui| {
                        for v in [0.0, 50.0, 80.0, 100.0, 150.0] {
                            if ui.small_button(model::units::bare(v)).on_hover_text(cm(v)).clicked() {
                                commit = Some(v);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if fixed
                            && ui
                                .button(lang::tr!(
                                    "Calcul automatique",
                                    "Worked out automatically",
                                    "Automatisch berechnet"
                                ))
                                .on_hover_text(lang::tr!(
                                    "Ne plus fixer cette hauteur",
                                    "No longer set this height",
                                    "Diese Höhe nicht mehr festlegen"
                                ))
                                .clicked()
                        {
                            clear = true;
                        }
                        if ui.button(lang::tr!("Fermer", "Close", "Schließen")).clicked() {
                            close = true;
                        }
                    });
                });
            },
        );
        self.relief.edit = Some(ed);
        if let Some(v) = commit {
            self.edit(|l| l.set_height(ed.end.part, ed.end.end, v, partner));
            self.relief.edit = None;
        } else if clear {
            self.edit(|l| l.clear_height(ed.end.part, ed.end.end, partner));
            self.relief.edit = None;
        } else if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.relief.edit = None;
        }
    }

    // ------------------------------------------------------------------ profile

    pub(super) fn has_profile(&self) -> bool {
        self.mode == Mode::Relief && self.relief.profile_start.is_some()
    }

    pub(super) fn relief_profile(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some(start) = self.relief.profile_start else { return };
        let net = self.network().clone();
        if net.path(start).is_none() {
            self.relief.profile_start = None;
            return;
        }
        let e = self.elevations().clone();
        let positions = self.run.sim.positions.clone();
        let prof = e.profile(&net, start, &|p| positions.get(&p).copied().unwrap_or(0), 50_000.0);
        let max = self.layout.relief.max_grade;
        ui.horizontal(|ui| {
            ui.label(bold(lang::tr!("Profil en long", "Side view", "Höhenprofil")));
            ui.label(
                RichText::new(lang::trf!(
                    "{} m de voie, en suivant les aiguillages tels qu'ils sont réglés",
                    "{} m of track, following the turnouts as they are set",
                    "{0} m Gleis, den Weichen folgend, wie sie gestellt sind",
                    crate::library::fr(prof.last().map_or(0.0, |p| p.0) / 1000.0, 2)
                ))
                .small()
                .color(pal.text_weak),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("✕")
                    .on_hover_text(lang::tr!("Fermer le profil", "Close the side view", "Höhenprofil schließen"))
                    .clicked()
                {
                    self.relief.profile_start = None;
                }
                if ui.button(lang::tr!("⇄ Sens inverse", "⇄ Other direction", "⇄ Andere Richtung")).clicked()
                    && let Some(s) = self.relief.profile_start
                {
                    self.relief.profile_start = Some(s.reversed());
                }
            });
        });
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, pal.card);
        if prof.len() < 2 {
            return;
        }
        let plot = rect.shrink2(UVec2::new(46.0, 16.0));
        let total = prof.last().unwrap().0.max(1.0);
        let lo = prof.iter().map(|p| p.1).fold(f64::INFINITY, f64::min).min(0.0);
        let hi = prof.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max).max(lo + 50.0);
        let to = |d: f64, h: f64| {
            Pos2::new(
                plot.left() + (d / total) as f32 * plot.width(),
                plot.bottom() - ((h - lo) / (hi - lo)) as f32 * plot.height(),
            )
        };
        // grid: heights every 5 cm, distance every metre
        let mut h = (lo / 50.0).floor() * 50.0;
        while h <= hi {
            let y = to(0.0, h).y;
            painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(0.5, pal.border));
            painter.text(
                Pos2::new(plot.left() - 6.0, y),
                Align2::RIGHT_CENTER,
                cm(h),
                FontId::proportional(10.0),
                pal.text_weak,
            );
            h += 50.0;
        }
        let mut d = 0.0;
        while d <= total {
            let x = to(d, lo).x;
            painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(0.5, pal.border));
            painter.text(
                Pos2::new(x, plot.bottom() + 2.0),
                Align2::CENTER_TOP,
                format!("{:.0} m", d / 1000.0),
                FontId::proportional(10.0),
                pal.text_weak,
            );
            d += 1000.0;
        }
        for w in prof.windows(2) {
            let ((d0, h0, _), (d1, h1, _)) = (w[0], w[1]);
            let grade = if d1 > d0 { (h1 - h0) / (d1 - d0) * 100.0 } else { 0.0 };
            painter.line_segment([to(d0, h0), to(d1, h1)], Stroke::new(3.0, grade_color(grade, max)));
        }
        for &(d, h, fixed) in &prof {
            if fixed {
                painter.circle(to(d, h), 4.5, pal.accent, Stroke::new(1.5, Color32::WHITE));
            }
        }
    }
}
