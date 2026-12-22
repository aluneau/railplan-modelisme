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
    pub cm: f64,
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

fn cm(mm: f64) -> String {
    format!("{:.1} cm", mm / 10.0).replace('.', ",")
}

fn pct(g: f64) -> String {
    format!("{:.1} %", g.abs()).replace('.', ",")
}

impl RailApp {
    /// Heights, grades and crossings, recomputed when the layout changed.
    pub(super) fn elevations(&mut self) -> &Elevations {
        if self.elev_rev != self.rev {
            self.network();
            self.elev = Elevations::compute(&self.layout, &self.net);
            self.elev_rev = self.rev;
        }
        &self.elev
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
        ui.label(bold("Altitudes").size(18.0));
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Cliquez sur un raccord pour fixer sa hauteur. Entre deux hauteurs fixées, la pente est calculée \
                 pour être régulière.",
            )
            .color(pal.text_weak),
        );
        if self.layout.parts.is_empty() {
            return;
        }
        let e = self.elevations().clone();
        let max = self.layout.relief.max_grade;

        Self::section(ui, &pal, "Résumé");
        let fixed = e.fixed.iter().filter(|f| **f).count();
        if e.is_flat() {
            ui.label(RichText::new("Le réseau est entièrement à plat.").color(pal.text_weak));
        } else {
            let g = e.max_grade();
            ui.horizontal(|ui| {
                ui.label("Pente la plus forte");
                ui.label(bold(pct(g)).color(grade_color(g, max)));
            });
            ui.horizontal(|ui| {
                ui.label("Point le plus haut");
                ui.label(bold(cm(e.top())));
            });
        }
        ui.label(
            RichText::new(format!("{fixed} hauteur{} fixée{}", plural(fixed), plural(fixed)))
                .small()
                .color(pal.text_weak),
        );

        if !self.layout.heights.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Tout déplacer").small());
                for (label, by) in [("▲ 1 cm", 10.0), ("▼ 1 cm", -10.0)] {
                    let tip = "Monter ou descendre toutes les hauteurs fixées, sans passer sous la table";
                    if ui.small_button(label).on_hover_text(tip).clicked() {
                        self.edit(|l| l.shift_heights(by));
                    }
                }
            });
        }

        Self::section(ui, &pal, "Pentes");
        for (label, g) in
            [("à plat", 0.0), ("douce", max * 0.5), ("forte, à la limite", max * 0.9), ("trop forte", max * 1.5)]
        {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(UVec2::new(22.0, 6.0), Sense::hover());
                ui.painter().rect_filled(r, 3.0, grade_color(g, max));
                ui.label(RichText::new(label).small());
            });
        }
        ui.label(RichText::new("Les flèches sur la voie montrent le sens de la montée.").small().color(pal.text_weak));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pente maximale admise").small());
            ui.add(crate::library::num(&mut self.layout.relief.max_grade).range(0.5..=8.0).speed(0.1).suffix(" %"))
                .on_hover_text("Au-delà, la voie est en rouge. 2 à 3 % conviennent à la plupart des trains H0.");
        });

        Self::section(ui, &pal, "Croisements");
        if e.crossings.is_empty() {
            ui.label(RichText::new("Aucune voie ne passe au-dessus d'une autre.").small().color(pal.text_weak));
        }
        let mut goto = None;
        for c in &e.crossings {
            let (icon, color, text) = if c.too_low {
                ("✖", pal.error, format!("Trop bas : {} (il faut {})", cm(c.clearance), cm(e.clearance)))
            } else {
                ("✔", pal.ok, format!("Passage à {}", cm(c.clearance)))
            };
            if ui
                .add(egui::Button::new(RichText::new(format!("{icon}  {text}")).color(color)).frame(false))
                .on_hover_text("Voir ce croisement")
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
        let mut clear_cm = e.clearance / 10.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Hauteur libre minimale").small());
            let r = ui
                .add(crate::library::num(&mut clear_cm).range(2.0..=30.0).speed(0.1).fixed_decimals(1).suffix(" cm"))
                .on_hover_text("D'un rail à l'autre, tablier compris");
            if r.changed() {
                self.layout.relief.min_clearance = Some(clear_cm * 10.0);
                self.rev += 1;
            }
        });
        if self.layout.relief.min_clearance.is_some()
            && ui.small_button(format!("Valeur usuelle ({})", cm(default_clearance(gauge)))).clicked()
        {
            self.layout.relief.min_clearance = None;
            self.rev += 1;
        }

        if !self.layout.heights.is_empty() {
            ui.add_space(10.0);
            if ui.button("Tout remettre à plat").clicked() {
                self.edit(|l| l.heights.clear());
                self.notify("Toutes les hauteurs ont été effacées", ToastKind::Info);
            }
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new("Astuce : cliquez sur une voie pour voir son profil en long.").small().color(pal.text_weak),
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
        let hover = resp.hover_pos();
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
                self.height_edit = Some(HeightEdit {
                    end: e.end_of[k],
                    cm: e.height[k] / 10.0,
                    at: self.cam.to_screen(e.pos[k]) + UVec2::new(14.0, -10.0),
                });
            } else if let Some(id) = part_under {
                self.height_edit = None;
                self.profile_start = Some(Step { part: id, path: 0, forward: true });
            } else {
                self.height_edit = None;
            }
        }

        // ---- drawing
        painter.rect_filled(resp.rect, 0.0, pal.canvas);
        self.draw_backdrop(&painter);
        self.draw_decor_under(&painter, &ctx);
        for i in self.draw_order() {
            let p = &self.layout.parts[i];
            let look = if part_under == Some(p.id) {
                PartLook { halo: Some(pal.accent.gamma_multiply(0.2)), alpha: 1.0 }
            } else {
                PartLook::NORMAL
            };
            self.draw_track(&painter, p, &look);
        }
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
                format!("{} {}", if c.too_low { "trop bas :" } else { "pont" }, cm(c.clearance)),
                FontId::proportional(11.5),
                color,
            );
        }
        // joints with their heights
        let show_all = self.cam.scale > 0.55;
        for k in 0..e.pos.len() {
            let c = self.cam.to_screen(e.pos[k]);
            let hot = node_under == Some(k) || self.height_edit.is_some_and(|h| e.node(h.end) == Some(k));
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
            Some("Fixer la hauteur de ce raccord")
        } else if part_under.is_some() {
            Some("Voir le profil en long depuis ici")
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
        let Some(mut ed) = self.height_edit else { return };
        let pal = self.pal;
        let fixed = self.elevations().is_fixed(ed.end);
        let partner = self.net.links.get(&ed.end).copied();
        let mut close = false;
        let mut commit = None;
        let mut clear = false;
        egui::Area::new(egui::Id::unique("height_editor")).fixed_pos(ed.at).order(egui::Order::Foreground).show(
            ctx,
            |ui| {
                egui::Frame::popup(ui.style()).fill(pal.card).show(ui, |ui| {
                    ui.label(bold("Hauteur du rail"));
                    ui.horizontal(|ui| {
                        let r = ui.add(
                            crate::library::num(&mut ed.cm)
                                .range(-30.0..=200.0)
                                .speed(0.1)
                                .fixed_decimals(1)
                                .suffix(" cm"),
                        );
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            commit = Some(ed.cm);
                        }
                        if ui.button("✔ Fixer").clicked() {
                            commit = Some(ed.cm);
                        }
                    });
                    ui.horizontal(|ui| {
                        for v in [0.0, 5.0, 8.0, 10.0, 15.0] {
                            if ui.small_button(format!("{v:.0}")).on_hover_text(format!("{v:.0} cm")).clicked() {
                                commit = Some(v);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if fixed
                            && ui.button("Calcul automatique").on_hover_text("Ne plus fixer cette hauteur").clicked()
                        {
                            clear = true;
                        }
                        if ui.button("Fermer").clicked() {
                            close = true;
                        }
                    });
                });
            },
        );
        self.height_edit = Some(ed);
        if let Some(v) = commit {
            self.edit(|l| l.set_height(ed.end.part, ed.end.end, v * 10.0, partner));
            self.height_edit = None;
        } else if clear {
            self.edit(|l| l.clear_height(ed.end.part, ed.end.end, partner));
            self.height_edit = None;
        } else if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.height_edit = None;
        }
    }

    // ------------------------------------------------------------------ profile

    pub(super) fn has_profile(&self) -> bool {
        self.mode == Mode::Relief && self.profile_start.is_some()
    }

    pub(super) fn relief_profile(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some(start) = self.profile_start else { return };
        let net = self.network().clone();
        if net.path(start).is_none() {
            self.profile_start = None;
            return;
        }
        let e = self.elevations().clone();
        let positions = self.sim.positions.clone();
        let prof = e.profile(&net, start, &|p| positions.get(&p).copied().unwrap_or(0), 50_000.0);
        let max = self.layout.relief.max_grade;
        ui.horizontal(|ui| {
            ui.label(bold("Profil en long"));
            ui.label(
                RichText::new(format!(
                    "{} m de voie, en suivant les aiguillages tels qu'ils sont réglés",
                    crate::library::fr(prof.last().map_or(0.0, |p| p.0) / 1000.0, 2)
                ))
                .small()
                .color(pal.text_weak),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("✕").on_hover_text("Fermer le profil").clicked() {
                    self.profile_start = None;
                }
                if ui.button("⇄ Sens inverse").clicked()
                    && let Some(s) = self.profile_start
                {
                    self.profile_start = Some(s.reversed());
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
