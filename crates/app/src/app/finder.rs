//! "Find a piece": by its number, article or name.

use super::operate::Mode;
use super::{RailApp, two_tone};
use crate::library::describe;
use egui::{Align2, Key, RichText, Vec2 as UVec2};
use model::PartId;

#[derive(Default)]
pub struct Finder {
    pub open: bool,
    query: String,
}

impl RailApp {
    pub(super) fn open_finder(&mut self) {
        self.finder = Finder { open: true, query: String::new() };
    }

    /// Pieces that match, the one with that very number first.
    fn find_pieces(&self, query: &str) -> Vec<PartId> {
        let query = query.trim().trim_start_matches(['#', 'T', 't']).to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut found: Vec<PartId> = (self.layout.parts.iter())
            .filter(|p| {
                let d = self.layout.def_of(p);
                let text = format!("{} {} {}", p.id, d.article, describe(&d.description)).to_lowercase();
                words.iter().all(|w| text.contains(w))
            })
            .map(|p| p.id)
            .collect();
        found.sort_by_key(|id| (id.to_string() != query, *id));
        found
    }

    pub(super) fn show_piece(&mut self, id: PartId) {
        let Some(p) = self.layout.part(id) else { return };
        let mut b = geom::Bounds::EMPTY;
        for s in self.layout.world_segments(p) {
            s.points(1.0).into_iter().for_each(|p| b.include(p));
        }
        if self.mode != Mode::Build {
            self.set_mode(Mode::Build);
        }
        self.view3d.on = false;
        self.selection = vec![id];
        // near enough to be seen, without jumping about when it is already
        self.cam.center = b.center();
        self.cam.scale = self.cam.scale.max(0.6);
        self.fit_pending = false;
    }

    pub(super) fn finder_window(&mut self, ctx: &egui::Context) {
        if !self.finder.open {
            return;
        }
        let pal = self.pal;
        let mut open = true;
        let mut chosen = None;
        egui::Window::new(lang::tr!("Trouver une pièce", "Find a piece", "Teil suchen"))
            .pivot(Align2::CENTER_TOP)
            .default_pos(self.cam.viewport.center_top() + UVec2::new(0.0, 24.0))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(340.0);
                let hint = lang::tr!(
                    "Numéro, référence ou nom…",
                    "Number, article or name…",
                    "Nummer, Artikelnummer oder Name…"
                );
                let field = egui::TextEdit::singleline(&mut self.finder.query).hint_text(hint);
                let r = ui.add(field.desired_width(f32::INFINITY));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if !enter && !r.has_focus() {
                    r.request_focus();
                }
                let found = self.find_pieces(&self.finder.query);
                let weak = |t: String| RichText::new(t).small().color(pal.text_weak);
                let n = found.len();
                ui.label(weak(match n {
                    0 => lang::tr!("Aucune pièce", "No piece", "Kein Teil").to_owned(),
                    _ => lang::trf!(
                        "{n} pièce{0} · Entrée : la première",
                        "{n} piece{0} · Enter: the first",
                        "{n} [[Teil|Teile]] · Eingabe: das erste{0:.0}",
                        super::plural(n)
                    ),
                }));
                if enter {
                    chosen = found.first().copied();
                }
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for id in found.into_iter().take(100) {
                        let Some(d) = self.layout.part(id).map(|p| self.layout.def_of(p)) else { continue };
                        let text =
                            two_tone(&format!("{id}  "), &format!("{} {}", d.article, describe(&d.description)), &pal);
                        let b = egui::Button::selectable(self.selection.contains(&id), text);
                        if ui.add(b.wrap_mode(egui::TextWrapMode::Truncate)).clicked() {
                            chosen = Some(id);
                        }
                    }
                });
                ui.label(weak(
                    lang::tr!(
                        "Affichage → Nom des pièces → Numéro les montre tous sur le plan.",
                        "View → Names of the pieces → Number shows them all on the plan.",
                        "Ansicht → Beschriftung der Teile → Nummer zeigt alle auf dem Plan."
                    )
                    .to_owned(),
                ));
            });
        if let Some(id) = chosen {
            self.show_piece(id);
        }
        self.finder.open &= open;
    }
}
