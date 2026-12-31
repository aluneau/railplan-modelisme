//! "Report a problem": what helps to understand it, shown before anything leaves the computer.

use super::{RailApp, ToastKind};
use egui::{Align2, RichText};
use std::fmt::Write as _;

const ISSUES: &str = "https://github.com/aluneau/railplan-modelisme/issues/new";

#[derive(Default)]
pub struct Report {
    pub open: bool,
    with_layout: bool,
}

impl RailApp {
    /// What is written in the report: nothing about the user, their files, prices or rolling stock.
    pub(super) fn report_text(&mut self) -> String {
        let a = self.analysis().clone();
        let s = &self.settings;
        let mut t = format!("railplan {}\n", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(t, "System: {} {}", std::env::consts::OS, std::env::consts::ARCH);
        let _ = writeln!(t, "Language: {:?} · units: {:?} · dark: {}", lang::get(), s.units, s.dark);
        let _ = writeln!(t, "Mode: {:?} · 3D: {}", self.mode, self.view3d.on);
        let _ = writeln!(t, "Grid: {} · snapping: {} · easements: {:?}", s.grid.on, s.show.magnet, s.ease());
        let _ = writeln!(t, "Catalogues: {}", self.cat.lib.entries.len());
        let l = &self.layout;
        let _ = writeln!(
            t,
            "Layout: {} pieces, {} joints, {} free ends, {} gaps, {} scenery items, {} layers, {} signals, {} trains",
            l.parts.len(),
            a.joints.len(),
            a.open.len(),
            a.gaps.len(),
            l.decor.len(),
            l.layers.len(),
            l.signals.len(),
            self.run.sim.trains.len(),
        );
        let systems: std::collections::BTreeSet<&str> = l.defs.values().map(|d| d.system.as_str()).collect();
        let _ = writeln!(t, "Track systems: {}", systems.into_iter().collect::<Vec<_>>().join(", "));
        if self.report.with_layout {
            // the picture under the plan is named by its place on the disk
            let mut l = self.document();
            l.background = None;
            let _ = write!(t, "\n--- layout ---\n{}\n", l.to_json());
        }
        t
    }

    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        if !self.report.open {
            return;
        }
        let pal = self.pal;
        let mut open = true;
        let mut text = self.report_text();
        egui::Window::new(lang::tr!("Signaler un problème", "Report a problem", "Problem melden"))
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.label(lang::tr!(
                    "Voici tout ce que contient le rapport. Rien n'est envoyé : vous le joignez vous-même, avec quelques mots sur ce qui s'est passé.",
                    "This is all the report contains. Nothing is sent: you attach it yourself, with a few words about what happened.", "Das ist alles, was der Bericht enthält. Nichts wird gesendet: Sie hängen ihn selbst an, mit \
                     ein paar Worten dazu, was passiert ist."
                ));
                egui::ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut text.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.checkbox(&mut self.report.with_layout, lang::tr!("Joindre mon réseau", "Include my layout", "Meine Anlage beifügen"))
                    .on_hover_text(lang::tr!(
                        "Le plan, son nom et vos notes, sans l'image de fond",
                        "The plan, its name and your notes, without the background picture", "Der Plan, sein Name und Ihre Notizen, ohne das Hintergrundbild"
                    ));
                ui.horizontal(|ui| {
                    if ui.button(lang::tr!("Copier", "Copy", "Kopieren")).clicked() {
                        ui.ctx().copy_text(std::mem::take(&mut text));
                        self.notify(lang::tr!("Rapport copié", "Report copied", "Bericht kopiert"), ToastKind::Success);
                    }
                    if ui.button(lang::tr!("Enregistrer…", "Save…", "Speichern…")).clicked()
                        && let Some(p) = rfd::FileDialog::new().set_file_name("railplan-report.txt").save_file()
                    {
                        match std::fs::write(p, &text) {
                            Ok(()) => {
                                self.notify(lang::tr!("Rapport enregistré", "Report saved", "Bericht gespeichert"), ToastKind::Success)
                            }
                            Err(e) => self.notify(
                                lang::trf!("Enregistrement impossible : {e}", "Cannot save: {e}", "Speichern nicht möglich: {e}"),
                                ToastKind::Error,
                            ),
                        }
                    }
                    ui.hyperlink_to(lang::tr!("Page des problèmes sur GitHub", "Issues page on GitHub", "Problemseite auf GitHub"), ISSUES);
                });
                ui.label(
                    RichText::new(lang::tr!(
                        "Cette page est publique, et demande un compte GitHub.",
                        "That page is public, and asks for a GitHub account.", "Diese Seite ist öffentlich und verlangt ein GitHub-Konto."
                    ))
                    .small()
                    .color(pal.text_weak),
                );
            });
        self.report.open &= open;
    }
}
