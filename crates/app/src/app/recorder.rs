//! Demonstrations: the work recorded step by step, to be played back like a film, and a guided tour.

use super::operate::Mode;
use super::{RailApp, ToastKind};
use crate::camera::Camera;
use crate::fonts::bold;
use egui::{Align2, Color32, Frame, Margin, RichText, Sense, Stroke};
use geom::{Pose, Vec2};
use model::History;
use model::Layout;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A step, written as what changed in the file since the one before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Step {
    /// Characters kept from the start and from the end of the previous text.
    keep: (usize, usize),
    text: String,
    #[serde(default)]
    mode: Mode,
    /// Seconds it stays on screen.
    seconds: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    caption: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Demo {
    railplan_demo: u32,
    title: String,
    steps: Vec<Step>,
}

/// Longest time a step stays, whatever the pause while recording (s).
const LONGEST: f64 = 3.0;

impl Demo {
    fn push(&mut self, last: &mut String, json: String, mode: Mode, caption: String) {
        let (a, b) = (last.as_bytes(), json.as_bytes());
        let mut start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        while !json.is_char_boundary(start) || !last.is_char_boundary(start) {
            start -= 1;
        }
        let most = a.len().min(b.len()) - start;
        let mut end = a.iter().rev().zip(b.iter().rev()).take(most).take_while(|(x, y)| x == y).count();
        while !json.is_char_boundary(b.len() - end) || !last.is_char_boundary(a.len() - end) {
            end -= 1;
        }
        let text = json[start..b.len() - end].to_owned();
        self.steps.push(Step { keep: (start, end), text, mode, seconds: 1.0, caption });
        *last = json;
    }

    /// Every step as a layout.
    fn layouts(&self) -> Result<Vec<Layout>, String> {
        let broken = || lang::tr!("démonstration abîmée", "damaged demonstration", "beschädigte Vorführung").to_owned();
        let mut last = String::new();
        self.steps
            .iter()
            .map(|s| -> Result<Layout, String> {
                let head = last.get(..s.keep.0).ok_or_else(broken)?;
                let tail = last.len().checked_sub(s.keep.1).and_then(|n| last.get(n..)).ok_or_else(broken)?;
                last = format!("{head}{}{tail}", s.text);
                Layout::from_json(&last).map_err(|e| e.to_string())
            })
            .collect()
    }
}

/// A recording under way.
#[derive(Default)]
pub struct Recording {
    demo: Demo,
    last: String,
    rev: u64,
    mode: Mode,
    /// When the last step was taken.
    since: f64,
    pub caption: String,
}

/// The user's own work, put aside while a demonstration plays.
struct Aside {
    layout: Layout,
    history: History,
    dirty: bool,
    mode: Mode,
    cam: Camera,
    view_3d: bool,
    buttons: super::buttons::ButtonUi,
}

pub struct Player {
    title: String,
    layouts: Vec<Layout>,
    steps: Vec<Step>,
    at: usize,
    playing: bool,
    /// When the step on screen came.
    since: f64,
    aside: Aside,
}

impl Player {
    /// The user's own work, to be saved in case the program stops meanwhile.
    pub fn work(&self) -> Option<&Layout> {
        self.aside.dirty.then_some(&self.aside.layout)
    }
}

impl RailApp {
    // ------------------------------------------------------------------ recording

    pub(super) fn start_recording(&mut self) {
        let mut r = Recording { rev: self.rev, mode: self.mode, since: f64::NAN, ..Default::default() };
        (r.demo.railplan_demo, r.demo.title) = (1, self.layout.name.clone());
        let json = self.document().to_json();
        r.demo.push(&mut r.last, json, self.mode, String::new());
        self.recording = Some(r);
        self.notify(
            lang::tr!(
                "Enregistrement en cours : travaillez comme d'habitude",
                "Recording: work as usual",
                "Aufnahme läuft: Arbeiten Sie wie gewohnt"
            ),
            ToastKind::Info,
        );
    }

    /// Take a step when something changed and the hand is off the mouse.
    pub(super) fn record_step(&mut self, ctx: &egui::Context) {
        let (now, held) = ctx.input(|i| (i.time, i.pointer.any_down()));
        let Some(r) = &mut self.recording else { return };
        if r.since.is_nan() {
            r.since = now;
        }
        if held || (r.rev == self.rev && r.mode == self.mode) {
            return;
        }
        let json = self.document().to_json();
        let Some(r) = &mut self.recording else { return };
        let moved = r.mode != self.mode;
        (r.rev, r.mode) = (self.rev, self.mode);
        if json == r.last && !moved {
            return;
        }
        if let Some(s) = r.demo.steps.last_mut() {
            s.seconds = (now - r.since).clamp(0.3, LONGEST);
        }
        r.since = now;
        r.demo.push(&mut r.last, json, self.mode, std::mem::take(&mut r.caption));
    }

    pub(super) fn recording_bar(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let Some(r) = &mut self.recording else { return };
        let (mut stop, mut cancel) = (false, false);
        let area = self.cam.viewport;
        egui::Area::new(egui::Id::unique("recording"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(area.center_top() + egui::vec2(0.0, 12.0))
            .show(ctx, |ui| {
                Frame::popup(ui.style()).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("●").color(pal.error));
                        let n = r.demo.steps.len();
                        ui.label(lang::trf!(
                            "{n} étape{}",
                            "{n} step{}",
                            "{n} [[Schritt|Schritte]]{0:.0}",
                            super::plural(n)
                        ));
                        let hint = lang::tr!(
                            "Légende de la prochaine étape…",
                            "Caption of the next step…",
                            "Text zum nächsten Schritt…"
                        );
                        ui.add(egui::TextEdit::singleline(&mut r.caption).hint_text(hint).desired_width(230.0));
                        stop = ui.button(lang::tr!("Terminer…", "Finish…", "Beenden…")).clicked();
                        cancel = ui.button(lang::tr!("Abandonner", "Give up", "Verwerfen")).clicked();
                    });
                });
            });
        if cancel {
            self.recording = None;
        }
        if stop {
            self.save_recording();
        }
    }

    fn save_recording(&mut self) {
        let name = format!("{}.railplan-demo", self.layout.name);
        let d = rfd::FileDialog::new()
            .add_filter(
                lang::tr!("Démonstration railplan", "railplan demonstration", "railplan-Vorführung"),
                &["railplan-demo"],
            )
            .set_file_name(name);
        let Some(path) = d.save_file() else { return };
        match self.write_recording(&path) {
            Ok(n) => self.notify(
                lang::trf!(
                    "Démonstration enregistrée : {n} étape{}",
                    "Demonstration saved: {n} step{}",
                    "Vorführung gespeichert: {n} [[Schritt|Schritte]]{0:.0}",
                    super::plural(n)
                ),
                ToastKind::Success,
            ),
            Err(e) => self.notify(
                lang::trf!("Enregistrement impossible : {e}", "Cannot save: {e}", "Speichern nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }

    /// Write the recording and end it. Kept when the file cannot be written.
    pub(super) fn write_recording(&mut self, path: &Path) -> Result<usize, String> {
        let Some(r) = &self.recording else { return Ok(0) };
        let text = serde_json::to_string(&r.demo).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())?;
        let n = r.demo.steps.len();
        self.recording = None;
        Ok(n)
    }

    // ------------------------------------------------------------------ playing

    pub(super) fn open_demo(&mut self) {
        let d = rfd::FileDialog::new().add_filter(
            lang::tr!("Démonstration railplan", "railplan demonstration", "railplan-Vorführung"),
            &["railplan-demo"],
        );
        if let Some(path) = d.pick_file() {
            self.play_file(&path);
        }
    }

    pub(super) fn play_file(&mut self, path: &Path) {
        let read = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Demo>(&t).map_err(|e| e.to_string()));
        if let Err(e) = read.and_then(|d| self.play(d)) {
            self.notify(
                lang::trf!("Lecture impossible : {e}", "Cannot read: {e}", "Lesen nicht möglich: {e}"),
                ToastKind::Error,
            );
        }
    }

    pub(super) fn play(&mut self, demo: Demo) -> Result<(), String> {
        let layouts = demo.layouts()?;
        if layouts.is_empty() {
            return Err(lang::tr!("démonstration vide", "empty demonstration", "leere Vorführung").to_owned());
        }
        self.stop_player();
        self.recording = None;
        let layout = self.document();
        let aside = Aside {
            layout,
            history: std::mem::take(&mut self.history),
            dirty: self.dirty(),
            mode: self.mode,
            cam: self.cam,
            view_3d: self.view3d.on,
            buttons: std::mem::take(&mut self.buttons),
        };
        self.view3d.on = false;
        let (title, steps) = (demo.title, demo.steps);
        self.player = Some(Player { title, layouts, steps, at: 0, playing: true, since: f64::NAN, aside });
        self.show_step(0);
        self.fit_pending = true;
        Ok(())
    }

    fn show_step(&mut self, i: usize) {
        let Some(p) = &mut self.player else { return };
        p.at = i.min(p.layouts.len() - 1);
        p.since = f64::NAN;
        let (l, mode) = (p.layouts[p.at].clone(), p.steps[p.at].mode);
        self.change_document(l);
        if self.mode != mode {
            self.set_mode(mode);
        }
    }

    /// Put another layout on the table, without touching the undo steps.
    fn change_document(&mut self, l: Layout) {
        self.layout = l;
        self.reset_live();
        self.selection.clear();
        (self.build.active_end, self.build.last_attach, self.build.drag) = (None, None, None);
        self.rev += 1;
    }

    /// Back to the user's own work.
    pub(super) fn stop_player(&mut self) {
        let Some(p) = self.player.take() else { return };
        let a = p.aside;
        self.change_document(a.layout);
        self.buttons = a.buttons;
        self.history = a.history;
        self.set_mode(a.mode);
        self.view3d.on = a.view_3d;
        (self.cam, self.fit_pending) = (a.cam, false);
        self.saving.trains_touched = false;
        self.saving.rev = if a.dirty { self.rev.wrapping_sub(1) } else { self.rev };
    }

    /// Go on working from the step on screen: it becomes a new layout, and the work put aside can be
    /// brought back with Undo.
    fn keep_step(&mut self) {
        let Some(l) = self.player.as_ref().map(|p| p.layouts[p.at].clone()) else { return };
        self.stop_player();
        self.replace_document(l);
        self.fit_pending = true;
        self.notify(
            lang::tr!(
                "À vous de continuer · Annuler rend votre réseau",
                "Carry on from here · Undo brings your layout back",
                "Machen Sie hier weiter · Rückgängig holt Ihre Anlage zurück"
            ),
            ToastKind::Success,
        );
    }

    /// The film and its buttons, over the whole window: nothing else can be clicked meanwhile.
    pub(super) fn player_window(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let now = ctx.input(|i| i.time);
        let Some(p) = &mut self.player else { return };
        if p.since.is_nan() {
            p.since = now;
        }
        let last = p.layouts.len() - 1;
        let stay = p.steps[p.at].seconds.clamp(0.2, 20.0);
        let mut go = None;
        if p.playing {
            if p.at == last {
                p.playing = false;
            } else if now - p.since >= stay {
                go = Some(p.at + 1);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(stay - (now - p.since)));
            }
        }
        let none = egui::Modifiers::NONE;
        let key = |k| ctx.input_mut(|i| i.consume_key(none, k));
        let (mut stop, mut keep) = (key(egui::Key::Escape), false);
        if key(egui::Key::Space) {
            p.playing ^= true;
        }
        if key(egui::Key::ArrowLeft) {
            (go, p.playing) = (Some(p.at.saturating_sub(1)), false);
        }
        if key(egui::Key::ArrowRight) {
            (go, p.playing) = (Some((p.at + 1).min(last)), false);
        }
        let all = ctx.content_rect();
        egui::Area::new(egui::Id::unique("demo shield")).order(egui::Order::Middle).fixed_pos(all.min).show(
            ctx,
            |ui| {
                ui.allocate_exact_size(all.size(), Sense::click_and_drag());
            },
        );
        let view = self.cam.viewport;
        egui::Area::new(egui::Id::unique("demo player"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(view.center_bottom() - egui::vec2(0.0, 18.0))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .inner_margin(Margin::symmetric(18, 14))
                    .stroke(Stroke::new(2.0, pal.accent))
                    .show(ui, |ui| {
                        ui.set_width(560.0_f32.min(view.width() - 60.0));
                        ui.horizontal(|ui| {
                            ui.label(bold(&p.title).size(13.0).color(pal.text_weak));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                stop |= ui.button(lang::tr!("Quitter", "Leave", "Verlassen")).clicked();
                                let tip = lang::tr!(
                                    "Continuer vous-même à partir de cette étape",
                                    "Carry on yourself from this step",
                                    "Ab diesem Schritt selbst weitermachen"
                                );
                                keep = ui
                                    .button(lang::tr!("Reprendre d'ici", "Take over", "Übernehmen"))
                                    .on_hover_text(tip)
                                    .clicked();
                            });
                        });
                        let caption = &p.steps[p.at].caption;
                        if !caption.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(super::keys(caption).replace("« ", "«\u{a0}").replace(" »", "\u{a0}»"))
                                    .size(16.0),
                            );
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("◀").clicked() {
                                (go, p.playing) = (Some(p.at.saturating_sub(1)), false);
                            }
                            let face = if p.playing { "⏸" } else { "▶" };
                            let b = egui::Button::new(RichText::new(face).color(Color32::WHITE)).fill(pal.accent);
                            if ui.add(b).clicked() {
                                p.playing ^= true;
                                if p.playing && p.at == last {
                                    go = Some(0);
                                }
                            }
                            if ui.button("▶|").clicked() {
                                (go, p.playing) = (Some((p.at + 1).min(last)), false);
                            }
                            let mut at = p.at + 1;
                            ui.spacing_mut().slider_width = (ui.available_width() - 80.0).max(60.0);
                            if ui.add(egui::Slider::new(&mut at, 1..=last + 1).show_value(false)).changed() {
                                (go, p.playing) = (Some(at - 1), false);
                            }
                            ui.label(RichText::new(format!("{} / {}", p.at + 1, last + 1)).color(pal.text_weak));
                        });
                    });
            });
        if keep {
            self.keep_step();
        } else if stop {
            self.stop_player();
        } else if let Some(i) = go {
            self.show_step(i);
            ctx.request_repaint();
        }
    }

    // ------------------------------------------------------------------ guided tour

    /// A small layout built step by step, with what to do at each.
    pub(super) fn guided_tour(&mut self) {
        let Some(demo) = self.tour() else {
            self.notify(
                lang::tr!(
                    "Le catalogue Trix C n'a pas été trouvé",
                    "The Trix C catalogue was not found",
                    "Der Katalog Trix C wurde nicht gefunden"
                ),
                ToastKind::Error,
            );
            return;
        };
        if let Err(e) = self.play(demo) {
            self.notify(e, ToastKind::Error);
        }
    }

    fn tour(&mut self) -> Option<Demo> {
        use model::decor::{Preset, Shape};
        let i = self.cat.lib.find("Trix C-Track")?;
        let parts = self.cat.lib.get(i).ok()?.parts.clone();
        let find = |k: &str| parts.iter().find(|p| p.article.ends_with(k)).cloned();
        let (straight, curve, turnout, back, bumper) =
            (find("188")?, find("130")?, find("611")?, find("224")?, find("977")?);
        let mut l = Layout::default();
        l.name = lang::tr!("Visite guidée", "Guided tour", "Rundgang").into();
        l.table = model::Table::rect(1900.0, 1000.0);
        let mut demo = Demo { railplan_demo: 1, title: l.name.clone(), steps: Vec::new() };
        let mut last = String::new();
        let mut step = |l: &Layout, mode: Mode, seconds: f64, text: &str| {
            demo.push(&mut last, l.to_json(), mode, text.to_owned());
            demo.steps.last_mut().unwrap().seconds = seconds;
        };
        step(
            &l,
            Mode::Build,
            5.0,
            lang::tr!(
                "Voici une table vide. Sa taille se règle à droite, sous « Table ».",
                "Here is an empty table. Its size is set on the right, under “Table”.",
                "Hier ist eine leere Platte. Ihre Größe wird rechts unter „Platte“ eingestellt."
            ),
        );
        let mut at = Pose::new(Vec2::new(560.0, 180.0), 0.0);
        let first = l.attach_part(&turnout, 0, at);
        at = l.world_end(first, 1)?;
        step(
            &l,
            Mode::Build,
            5.0,
            lang::tr!(
                "Cliquez un aiguillage dans le catalogue, à gauche : il se pose sur la table.",
                "Click a turnout in the catalogue on the left: it is laid on the table.",
                "Klicken Sie links im Katalog eine Weiche an: Sie wird auf die Platte gelegt."
            ),
        );
        let say = lang::tr!(
            "Chaque pièce cliquée ensuite s'accroche à la précédente. Le clavier va plus vite : S pour une droite, C pour une courbe.",
            "Every piece you click next joins the one before. The keyboard is faster: S for a straight, C for a curve.",
            "Jedes weitere angeklickte Teil schließt an das vorige an. Mit der Tastatur geht es \
             schneller: S für eine Gerade, C für einen Bogen."
        );
        let round: Vec<_> = [(&straight, 3), (&curve, 6), (&straight, 4), (&curve, 6)]
            .into_iter()
            .flat_map(|(d, n)| std::iter::repeat_n(d, n))
            .collect();
        for (k, d) in round.iter().enumerate() {
            let id = l.attach_part(d, 0, at);
            at = l.world_end(id, 1)?;
            if k + 1 < round.len() {
                step(&l, Mode::Build, 0.7, say);
            }
        }
        step(
            &l,
            Mode::Build,
            5.0,
            lang::tr!(
                "Le circuit se ferme. À droite, la vérification le confirme et la liste des pièces est à jour.",
                "The loop closes. On the right, the checks confirm it and the parts list is up to date.",
                "Der Kreis schließt sich. Rechts bestätigt es die Prüfung, und die Stückliste ist aktuell."
            ),
        );
        let mut spur = l.world_end(first, 2)?;
        let say = lang::tr!(
            "Cliquez un point orange pour repartir de là : ici, une voie de garage, finie par un heurtoir.",
            "Click an orange dot to carry on from there: here a siding, ended by a buffer stop.",
            "Klicken Sie einen orangen Punkt an, um dort weiterzubauen: hier ein Abstellgleis mit \
             Prellbock am Ende."
        );
        for (d, via, exit) in [(&back, 1, 0), (&straight, 0, 1), (&bumper, 0, 0)] {
            let id = l.attach_part(d, via, spur);
            spur = l.world_end(id, exit)?;
            step(&l, Mode::Build, 2.0, say);
        }
        let middle = l.bounds().center();
        l.add_decor(
            Shape::Rect {
                center: middle + Vec2::new(0.0, -40.0),
                w: 380.0,
                h: 110.0,
                angle: 0.0,
                preset: Preset::Building,
                label: lang::tr!("Gare", "Station", "Bahnhof").into(),
            },
            0,
        );
        step(
            &l,
            Mode::Decor,
            5.0,
            lang::tr!(
                "En mode Décor, dessinez bâtiments, routes et textes.",
                "In Scenery mode, draw buildings, roads and texts.",
                "Zeichnen Sie im Modus Landschaft Gebäude, Straßen und Texte."
            ),
        );
        let net = model::network::Network::build(&l, &l.analyze());
        let mut sim = model::sim::Sim::default();
        let far = l.parts[12].id;
        let place = l.world_segments(l.part(far)?).first()?.point_at(90.0);
        sim.place(&net, place, 3).ok()?;
        l.trains = sim.snapshot(&net);
        step(
            &l,
            Mode::Operate,
            6.0,
            lang::tr!(
                "En mode Exploiter, posez un train et appuyez sur Espace. Cliquez un aiguillage pour le basculer.",
                "In Run mode, place a train and press Space. Click a turnout to throw it.",
                "Setzen Sie im Modus Fahren einen Zug auf und drücken Sie die Leertaste. Klick auf eine \
                 Weiche stellt sie um."
            ),
        );
        step(
            &l,
            Mode::Build,
            6.0,
            lang::tr!(
                "« 3D » montre la maquette, « Commander… » aide à acheter les pièces. À vous : « Reprendre d'ici ».",
                "“3D” shows the model, “Order…” helps you buy the parts. Your turn: “Take over”.",
                "„3D“ zeigt das Modell, „Bestellen…“ hilft beim Kauf der Teile. Jetzt sind Sie dran: \
                 „Übernehmen“."
            ),
        );
        Some(demo)
    }
}
