//! Helix, parallel track, mirror, and what the track runs on (ground, tunnel, bridge).

use super::{RailApp, ToastKind};
use crate::library::fr;
use crate::render::{self, PartLook};
use egui::{Color32, RichText, Shape as EShape, Stroke, Ui};
use geom::{Pose, Segment};
use model::shaping::{self, Helix};
use model::{EndRef, PartId, PlacedPart, Structure};

/// Room taken by the board carrying the turn above (mm).
const DECK: f64 = 10.0;

/// Helix and parallel track being set up.
#[derive(Default)]
pub struct ShapingUi {
    pub helix: Option<model::shaping::Helix>,
    /// Distance to the parallel track (mm).
    pub gap: Option<f64>,
    pub preview: Option<Vec<geom::Segment>>,
}

impl RailApp {
    /// A placed part, drawn according to what it runs on.
    pub(super) fn draw_track(&self, painter: &egui::Painter, p: &PlacedPart, look: &PartLook) {
        let def = self.layout.def_of(p);
        let show = &self.settings.show;
        let tunnel = p.structure == Structure::Tunnel;
        if tunnel && show.tunnels == super::arrange::Tunnels::Hidden && look.halo.is_none() {
            return;
        }
        let faded = tunnel && show.tunnels != super::arrange::Tunnels::Plain;
        let alpha = if faded { look.alpha * 0.35 } else { look.alpha };
        let track = model::pieces::TrackLook { no_ties: p.look.no_ties || !show.ties, ..p.look };
        render::draw_part(
            painter,
            &self.cam,
            def,
            &p.transform,
            &PartLook { halo: look.halo, alpha, track },
            &self.pal,
        );
        if p.structure == Structure::Ground {
            return;
        }
        let mouths = self.structure_mouths(p);
        render::draw_structure(painter, &self.cam, def, &p.transform, p.structure, &mouths, &self.pal);
    }

    /// Ends of a part that do not continue into another piece of the same structure.
    pub(super) fn structure_mouths(&self, p: &PlacedPart) -> Vec<usize> {
        let inside = |end: usize| {
            let me = EndRef { part: p.id, end };
            self.analysis.joints.iter().any(|(a, b, _)| {
                let other = if *a == me {
                    b
                } else if *b == me {
                    a
                } else {
                    return false;
                };
                self.layout.part(other.part).is_some_and(|q| q.structure == p.structure)
            })
        };
        (0..self.layout.def_of(p).ends.len()).filter(|e| !inside(*e)).collect()
    }

    pub(super) fn current_scale(&mut self) -> String {
        if let Some(p) = self.layout.parts.first() {
            return self.layout.def_of(p).scale.clone();
        }
        self.catalog_parts().first().map_or_else(|| "HO".to_owned(), |p| p.scale.clone())
    }

    // ------------------------------------------------------------------ context menu

    pub(super) fn shaping_menu(&mut self, ui: &mut Ui, part: Option<PartId>) {
        self.forms.preview = None;
        let Some(id) = part else { return };
        let Some(p) = self.layout.part(id) else { return };
        let structure = p.structure;
        self.parallel_menu(ui, id);
        if ui
            .button(lang::tr!("Redresser", "Straighten", "Gerade ausrichten"))
            .on_hover_text(lang::tr!(
                "Aligne la voie sur les bords de la table",
                "Lines the track up with the edges of the table",
                "Richtet das Gleis an den Plattenkanten aus"
            ))
            .clicked()
        {
            self.straighten_selection(id);
            ui.close();
        }
        let tip = lang::tr!(
            "Mettre parallèle à une autre voie, un trait du décor ou un bord de table",
            "Make it parallel to another track, a line of the scenery or a table edge",
            "Parallel zu einem anderen Gleis, einer Linie der Landschaft oder einer Plattenkante \
             ausrichten"
        );
        if ui.button(lang::tr!("Aligner sur…", "Align with…", "Ausrichten an…")).on_hover_text(tip).clicked() {
            self.start_align();
            ui.close();
        }
        self.easing_menu(ui, id);
        if ui
            .button(lang::tr!("Retourner (miroir)", "Flip (mirror)", "Spiegeln"))
            .on_hover_text(lang::tr!(
                "Échange gauche et droite, aiguillages compris",
                "Swaps left and right, turnouts included",
                "Vertauscht links und rechts, auch bei Weichen"
            ))
            .clicked()
        {
            self.mirror_selection();
            ui.close();
        }
        ui.menu_button(lang::tr!("La voie passe…", "The track runs…", "Das Gleis verläuft…"), |ui| {
            for s in [Structure::Ground, Structure::Tunnel, Structure::Bridge] {
                if ui.selectable_label(structure == s, s.label()).clicked() {
                    let ids = self.selection.clone();
                    self.edit(|l| l.set_structure(&ids, s));
                    ui.close();
                }
            }
        });
    }

    /// From plain curves to one flowing curve, and back.
    fn easing_menu(&mut self, ui: &mut Ui, id: PartId) {
        let ids = self.selection.clone();
        let two_ends = |id: &PartId| self.layout.part(*id).is_some_and(|p| self.layout.def_of(p).ends.len() == 2);
        let (soft, one) = (ids.iter().all(two_ends), two_ends(&id));
        if soft {
            let tip = lang::tr!(
                "Une seule voie flexible aux mêmes bouts, dont la courbe se serre et s'ouvre peu à peu",
                "A single flexible track between the same ends, whose curve tightens and opens little by little",
                "Ein einziges Flexgleis zwischen denselben Enden, dessen Bogen nach und nach enger und \
                 weiter wird"
            );
            if ui
                .button(lang::tr!("Adoucir les courbes", "Ease the curves", "Bögen sanfter machen"))
                .on_hover_text(tip)
                .clicked()
            {
                self.soften_selection();
                ui.close();
            }
        }
        let flex = self.layout.part(id).is_some_and(|p| self.layout.def_of(p).system == model::FLEX_SYSTEM) && one;
        if flex && ids.len() == 1 {
            let tip = lang::tr!(
                "Des arcs et des droites qui suivent la voie au plus près, faciles à tracer sur du bois",
                "Arcs and straights that follow the track closely, easy to draw on wood",
                "Bögen und Geraden, die dem Gleis eng folgen und sich leicht auf Holz anzeichnen lassen"
            );
            let label = lang::tr!(
                "Remplacer par des courbes simples",
                "Replace by plain curves",
                "Durch einfache Bögen ersetzen"
            );
            if ui.button(label).on_hover_text(tip).clicked() {
                self.simplify_flex(id);
                ui.close();
            }
        }
    }

    pub(super) fn soften_selection(&mut self) {
        let mut l = self.layout.clone();
        let ease = match self.settings.ease() {
            model::flex::Ease::None => model::flex::Ease::Normal,
            e => e,
        };
        match l.soften(&self.selection, ease) {
            Ok((id, radius)) => {
                self.edit(|now| *now = l);
                self.selection = vec![id];
                self.build.last_attach = None;
                let r = model::units::len(radius);
                self.notify(
                    if radius.is_finite() {
                        lang::trf!(
                            "Courbe adoucie · rayon le plus serré : {r}",
                            "Curve eased · tightest radius: {r}",
                            "Bogen sanfter gemacht · engster Radius: {r}"
                        )
                    } else {
                        lang::tr!(
                            "Voie droite d'un seul tenant",
                            "Straight track in one piece",
                            "Gerades Gleis aus einem Stück"
                        )
                        .to_owned()
                    },
                    ToastKind::Success,
                );
            }
            Err(e) => self.notify(e, ToastKind::Info),
        }
    }

    pub(super) fn simplify_flex(&mut self, id: PartId) {
        let mut l = self.layout.clone();
        match l.plain_curves(id) {
            Ok(ids) => {
                self.edit(|now| *now = l);
                let n = ids.len();
                self.selection = ids;
                self.notify(
                    lang::trf!(
                        "Remplacée par {n} voie{0} simple{0}",
                        "Replaced by {n} plain track{0}",
                        "Durch {n} [[einfaches Gleis|einfache Gleise]] ersetzt{0:.0}",
                        super::plural(n)
                    ),
                    ToastKind::Success,
                );
            }
            Err(e) => self.notify(e, ToastKind::Info),
        }
    }

    /// The same tools as buttons, in the panel of the selection.
    pub(super) fn shaping_buttons(&mut self, ui: &mut Ui, id: PartId) {
        if !egui::Popup::is_any_open(ui.ctx()) {
            self.forms.preview = None;
        }
        let Some(structure) = self.layout.part(id).map(|p| p.structure) else { return };
        ui.add_space(4.0);
        ui.label(
            RichText::new(lang::tr!("La voie passe", "The track runs", "Das Gleis verläuft"))
                .small()
                .color(self.pal.text_weak),
        );
        ui.horizontal_wrapped(|ui| {
            for s in [Structure::Ground, Structure::Tunnel, Structure::Bridge] {
                if ui.add(egui::Button::selectable(structure == s, s.label())).clicked() && structure != s {
                    let ids = self.selection.clone();
                    self.edit(|l| l.set_structure(&ids, s));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if self.selection.len() == 1 {
                self.parallel_menu(ui, id);
            }
            if ui
                .button(lang::tr!("Redresser", "Straighten", "Gerade ausrichten"))
                .on_hover_text(lang::tr!(
                    "Aligne la voie sur les bords de la table",
                    "Lines the track up with the edges of the table",
                    "Richtet das Gleis an den Plattenkanten aus"
                ))
                .clicked()
            {
                self.straighten_selection(id);
            }
            let tip = lang::tr!(
                "Mettre parallèle à une autre voie, un trait du décor ou un bord de table",
                "Make it parallel to another track, a line of the scenery or a table edge",
                "Parallel zu einem anderen Gleis, einer Linie der Landschaft oder einer Plattenkante \
                 ausrichten"
            );
            if ui.button(lang::tr!("Aligner sur…", "Align with…", "Ausrichten an…")).on_hover_text(tip).clicked()
            {
                self.start_align();
            }
            if ui
                .button(lang::tr!("Miroir", "Mirror", "Spiegeln"))
                .on_hover_text(lang::tr!(
                    "Échange gauche et droite, aiguillages compris",
                    "Swaps left and right, turnouts included",
                    "Vertauscht links und rechts, auch bei Weichen"
                ))
                .clicked()
            {
                self.mirror_selection();
            }
        });
    }

    fn parallel_menu(&mut self, ui: &mut Ui, id: PartId) {
        let Some(p) = self.layout.part(id) else { return };
        let gauge = catalog::gauge_mm(&self.layout.def_of(p).scale);
        if self.layout.def_of(p).ends.len() == 2 {
            ui.menu_button(lang::tr!("Voie parallèle", "Parallel track", "Parallelgleis"), |ui| {
                let mut gap = self.forms.gap.unwrap_or_else(|| shaping::track_spacing(gauge));
                ui.horizontal(|ui| {
                    ui.label(lang::tr!("Entraxe", "Spacing", "Gleisabstand"));
                    let field = crate::library::small_field(&mut gap, gauge..=500.0);
                    if ui.add(field).changed() {
                        self.forms.gap = Some(gap);
                    }
                });
                // hovering shows where the track would go
                for (label, d) in [
                    (lang::tr!("D'un côté", "On one side", "Auf der einen Seite"), gap),
                    (lang::tr!("De l'autre côté", "On the other side", "Auf der anderen Seite"), -gap),
                ] {
                    let r = ui.button(label);
                    if r.hovered() {
                        self.forms.preview = shaping::parallel(&self.layout, id, d).map(|x| x.0);
                    }
                    if r.clicked() {
                        self.lay_parallel(id, d);
                        ui.close();
                    }
                }
            });
        }
    }

    pub(super) fn lay_parallel(&mut self, id: PartId, distance: f64) {
        // checked first, so that a refusal leaves no empty undo step
        if shaping::parallel(&self.layout, id, distance).is_none() {
            self.notify(
                lang::tr!(
                    "Courbe trop serrée pour une voie parallèle à l'intérieur",
                    "Curve too tight for a parallel track inside it",
                    "Bogen zu eng für ein Parallelgleis auf der Innenseite"
                ),
                ToastKind::Error,
            );
            return;
        }
        let cat = self.catalog_parts();
        if let Some(new) = self.edit(|l| shaping::add_parallel(l, id, distance, &cat)) {
            self.selection = vec![new];
        }
        self.forms.preview = None;
    }

    /// Turn the selection by the smallest angle that sets `id` square with the table.
    pub(super) fn straighten_selection(&mut self, id: PartId) {
        let Some(e) = self.layout.world_end(id, 0) else { return };
        let quarter = std::f64::consts::FRAC_PI_2;
        let off = (e.heading / quarter).round() * quarter - e.heading;
        if off.abs() > 1e-9 {
            self.rotate_selection(off);
        }
    }

    pub(super) fn mirror_selection(&mut self) {
        let ids = self.selection.clone();
        let cat = self.catalog_parts();
        let failed = self.edit(|l| shaping::mirror(l, &ids, &cat));
        if failed > 0 {
            self.notify(
                lang::trf!(
                    "{failed} pièce{0} sans équivalent symétrique, laissée{0} en place",
                    "{failed} piece{0} without a mirrored equivalent, left in place",
                    "{failed} [[Teil|Teile]] ohne spiegelbildliches Gegenstück, an Ort und Stelle belassen{0:.0}",
                    super::plural(failed)
                ),
                ToastKind::Info,
            );
        }
    }

    // ------------------------------------------------------------------ helix

    pub(super) fn helix_button(&mut self, ui: &mut Ui) {
        let on = self.forms.helix.is_some();
        let b = egui::Button::selectable(on, lang::tr!("Hélicoïde", "Helix", "Gleiswendel"))
            .min_size(egui::Vec2::new(0.0, 26.0));
        if ui
            .add(b)
            .on_hover_text(lang::tr!(
                "Une rampe en spirale pour changer de niveau",
                "A spiral ramp to change level",
                "Eine Rampe in Spiralform zum Wechsel der Ebene"
            ))
            .clicked()
        {
            self.forms.helix = if on {
                None
            } else {
                let gauge = catalog::gauge_mm(&self.current_scale());
                let rise = (model::elevation::default_clearance(gauge) + DECK).ceil();
                // wide enough for the slope this layout accepts
                let gentle = rise * 100.0 / (std::f64::consts::TAU * self.layout.relief.max_grade.max(0.5));
                Some(Helix { radius: (gentle.max(gauge * 26.5) / 10.0).ceil() * 10.0, turns: 2.25, rise, left: true })
            };
        }
    }

    pub(super) fn helix_panel(&mut self, ui: &mut Ui) {
        let Some(mut h) = self.forms.helix else { return };
        let pal = self.pal;
        let gauge = catalog::gauge_mm(&self.current_scale());
        let need =
            self.layout.relief.min_clearance.unwrap_or_else(|| model::elevation::default_clearance(gauge)) + DECK;
        egui::Grid::new("helix_form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            let length = |ui: &mut Ui, name: &str, v: &mut f64, min: f64, max: f64| {
                ui.label(name);
                ui.add(crate::library::len_field(v, min * 10.0..=max * 10.0));
                ui.end_row();
            };
            length(ui, lang::tr!("Rayon", "Radius", "Radius"), &mut h.radius, 5.0, 300.0);
            length(ui, lang::tr!("Montée par tour", "Climb per turn", "Anstieg je Windung"), &mut h.rise, 0.5, 50.0);
            ui.label(lang::tr!("Tours", "Turns", "Windungen"));
            ui.add(crate::library::num(&mut h.turns).range(0.25..=20.0).speed(0.05));
            ui.end_row();
            ui.label(lang::tr!("Sens", "Direction", "Richtung"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut h.left, true, lang::tr!("à gauche", "to the left", "nach links"));
                ui.selectable_value(&mut h.left, false, lang::tr!("à droite", "to the right", "nach rechts"));
            });
            ui.end_row();
        });
        let steep = h.grade() > self.layout.relief.max_grade;
        ui.label(
            RichText::new(lang::trf!(
                "Pente {} % · monte de {} · {} m de voie",
                "Grade {}% · climbs {} · {} m of track",
                "Steigung {0} % · Anstieg {1} · {2} m Gleis",
                fr(h.grade(), 1),
                model::units::len(h.total_rise()),
                fr(h.length() / 1000.0, 2)
            ))
            .small()
            .color(if steep { pal.warn } else { pal.text_weak }),
        );
        if steep {
            let max = fr(self.layout.relief.max_grade, 1);
            ui.label(
                RichText::new(lang::trf!(
                    "Plus de {max} % : agrandissez le rayon.",
                    "Over {max}%: make the radius larger.",
                    "Über {max} %: Vergrößern Sie den Radius."
                ))
                .small()
                .color(pal.warn),
            );
        }
        if h.turns > 1.0 && h.rise < need {
            let text = lang::trf!(
                "Les trains ne passent pas sous le tour du dessus : il faut {} par tour.",
                "Trains do not fit under the turn above: {} per turn is needed.",
                "Züge passen nicht unter die Windung darüber: {0} je Windung sind nötig.",
                model::units::len(need)
            );
            ui.label(RichText::new(text).small().color(pal.error));
        }
        self.forms.helix = Some(h);
        let from_end = self.build.active_end.is_some();
        ui.label(
            RichText::new(if from_end {
                lang::tr!("Part de l'extrémité active.", "Starts from the active end.", "Beginnt am aktiven Ende.")
            } else {
                lang::tr!(
                    "Se pose au milieu de la vue.",
                    "Laid in the middle of the view.",
                    "Wird in der Mitte der Ansicht verlegt."
                )
            })
            .small()
            .color(pal.text_weak),
        );
        if ui.button(lang::tr!("Poser l'hélicoïde", "Lay the helix", "Gleiswendel verlegen")).clicked() {
            self.place_helix();
        }
        ui.add_space(4.0);
    }

    /// Where the helix starts: the active end, or centred in the view.
    fn helix_start(&self, h: &Helix) -> (Pose, Option<EndRef>) {
        if let Some(e) = self.build.active_end
            && let Some(p) = self.layout.world_end(e.part, e.end)
        {
            return (p, Some(e));
        }
        let c = self.cam.to_world(self.cam.viewport.center());
        let down = if h.left { -h.radius } else { h.radius };
        (Pose::new(geom::Vec2::new(c.x, c.y + down), 0.0), None)
    }

    pub(super) fn place_helix(&mut self) {
        let Some(h) = self.forms.helix.take() else { return };
        let (from, end) = self.helix_start(&h);
        let scale = self.current_scale();
        let id = self.edit(|l| shaping::add_helix(l, &scale, &h, from, end));
        self.selection = vec![id];
        self.build.active_end = Some(EndRef { part: id, end: 1 });
        self.notify(
            lang::tr!(
                "Hélicoïde posé : ses hauteurs sont dans le mode Altitudes",
                "Helix laid: its heights are in Heights mode",
                "Gleiswendel verlegt: Seine Höhen stehen im Modus Höhen"
            ),
            ToastKind::Success,
        );
    }

    // ------------------------------------------------------------------ previews

    pub(super) fn shaping_preview(&self, painter: &egui::Painter) {
        let helix = self.forms.helix.map(|h| h.segments(self.helix_start(&h).0).0);
        for segs in [&helix, &self.forms.preview].into_iter().flatten() {
            self.preview_segments(painter, segs, self.pal.accent);
        }
    }

    fn preview_segments(&self, painter: &egui::Painter, segs: &[Segment], color: Color32) {
        for s in segs {
            let pts = s.points(0.35 / self.cam.scale).into_iter().map(|p| self.cam.to_screen(p)).collect();
            painter.add(EShape::line(pts, Stroke::new(4.0, color.gamma_multiply(0.7))));
        }
    }
}
