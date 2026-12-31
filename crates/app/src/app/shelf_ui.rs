//! « Mes voies »: the track the user already owns, taken off the shopping list.

use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
use crate::library::describe;
use egui::{RichText, Ui};

#[derive(Default)]
pub(super) struct ShelfUi {
    pub open: bool,
    pub query: String,
}

/// How many catalogue pieces a search shows.
const RESULTS: usize = 6;

impl RailApp {
    pub(super) fn shelf_window(&mut self, ctx: &egui::Context) {
        if !self.shelf.open {
            return;
        }
        let mut open = true;
        egui::Window::new(lang::tr!("Mes voies", "My track", "Meine Gleise"))
            .open(&mut open)
            .collapsible(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_width(560.0)
            .show(ctx, |ui| self.shelf_contents(ui));
        self.shelf.open &= open;
    }

    fn shelf_contents(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.label(
            RichText::new(lang::tr!(
                "Les voies que vous avez déjà, pour tous vos réseaux. La commande ne demande que ce qui manque.",
                "The track you already have, for all your layouts. The order only asks for what is missing.",
                "Die Gleise, die Sie schon haben, für alle Ihre Anlagen. Bestellt wird nur, was fehlt."
            ))
            .color(pal.text_weak),
        );
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.shelf.query)
                .hint_text(lang::tr!(
                    "Ajouter : référence ou nom, dans le catalogue ouvert…",
                    "Add: article or name, in the open catalogue…",
                    "Hinzufügen: Artikelnummer oder Name, im geöffneten Katalog…"
                ))
                .desired_width(f32::INFINITY),
        );
        let words = self.shelf.query.to_lowercase();
        if !words.trim().is_empty() {
            let found: Vec<_> = self
                .catalog_parts()
                .into_iter()
                .filter(|p| {
                    let text = format!("{} {} {}", p.article, p.description, describe(&p.description)).to_lowercase();
                    words.split_whitespace().all(|w| text.contains(w))
                })
                .take(RESULTS)
                .collect();
            if found.is_empty() {
                ui.label(
                    RichText::new(lang::tr!(
                        "Rien de tel dans ce catalogue.",
                        "Nothing like it in this catalogue.",
                        "Nichts Passendes in diesem Katalog."
                    ))
                    .color(pal.text_weak),
                );
            }
            for p in found {
                if ui.button(format!("+ {}  {}", p.article, describe(&p.description))).clicked() {
                    self.settings.owned.add(&p, 1);
                }
            }
        }
        ui.separator();
        if self.settings.owned.is_empty() {
            ui.label(
                RichText::new(lang::tr!(
                    "Rien pour l'instant. Cherchez une pièce ci-dessus, ou remplissez la colonne « J'ai » de la commande.",
                    "Nothing yet. Look for a piece above, or fill in the “I have” column of the order.", "Noch nichts. Suchen Sie oben ein Teil oder füllen Sie die Spalte „Vorhanden“ der Bestellung \
                     aus."
                ))
                .color(pal.text_weak),
            );
        } else {
            let mut gone = None;
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                egui::Grid::new("shelf").num_columns(4).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                    for (id, o) in &mut self.settings.owned.items {
                        ui.add(crate::library::num(&mut o.count).range(1..=9999).speed(0.1));
                        ui.label(RichText::new(if o.is_flex() { "—" } else { &o.article }).monospace());
                        ui.label(if o.is_flex() {
                            lang::trf!(
                                "{}, longueurs de 90 cm",
                                "{}, 90 cm lengths",
                                "{0}, Längen zu 90 cm",
                                flex_name(id)
                            )
                        } else {
                            format!("{} · {}", describe(&o.description), model::system_name(&o.system))
                        });
                        if ui.small_button("✕").on_hover_text(lang::tr!("Retirer", "Remove", "Entfernen")).clicked() {
                            gone = Some(id.clone());
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(id) = gone {
                self.settings.owned.items.remove(&id);
            }
            let n = self.settings.owned.total();
            ui.add_space(4.0);
            ui.label(bold(lang::trf!(
                "{n} pièce{} en tout",
                "{n} piece{} in all",
                "{n} [[Teil|Teile]] insgesamt{0:.0}",
                plural(n)
            )));
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .button(lang::tr!("Importer un CSV…", "Import a CSV…", "CSV importieren…"))
                .on_hover_text(lang::tr!(
                    "Un tableau avec au moins une colonne Quantité et une colonne Référence",
                    "A table with at least a Quantity and an Article column",
                    "Eine Tabelle mit mindestens den Spalten Anzahl und Artikelnummer"
                ))
                .clicked()
            {
                self.import_shelf();
            }
            let some = !self.settings.owned.is_empty();
            if ui
                .add_enabled(
                    some,
                    egui::Button::new(lang::tr!("Exporter en CSV…", "Export as CSV…", "Als CSV exportieren…")),
                )
                .clicked()
            {
                self.export_shelf();
            }
        });
    }

    fn import_shelf(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(lang::tr!("Tableur CSV", "CSV spreadsheet", "CSV-Tabelle"), &["csv", "txt"])
            .pick_file()
        else {
            return;
        };
        let text = match std::fs::read(&path) {
            Ok(b) => catalog::decode(&b),
            Err(e) => {
                return self.notify(
                    lang::trf!("Lecture impossible : {e}", "Cannot read: {e}", "Lesen nicht möglich: {e}"),
                    ToastKind::Error,
                );
            }
        };
        let parts = self.catalog_parts();
        let find = |a: &str| parts.iter().find(|p| p.article.eq_ignore_ascii_case(a)).map(|p| (**p).clone());
        match self.settings.owned.import_csv(&text, find) {
            Ok((n, unknown)) if unknown.is_empty() => self.notify(
                lang::trf!("{n} référence{0} lue{0}", "{n} article{0} read", "{n} Artikel gelesen{0:.0}", plural(n)),
                ToastKind::Success,
            ),
            Ok((n, unknown)) => {
                let some = unknown.iter().take(5).map(String::as_str).collect::<Vec<_>>().join(", ");
                self.notify(
                    lang::trf!(
                        "{n} lues, {} non trouvées dans le catalogue ouvert : {some}",
                        "{n} read, {} not found in the open catalogue: {some}",
                        "{n} gelesen, {0} nicht im geöffneten Katalog gefunden: {some}",
                        unknown.len()
                    ),
                    ToastKind::Error,
                );
            }
            Err(e) => self.notify(
                lang::trf!("CSV illisible : {e}", "unreadable CSV: {e}", "unlesbare CSV-Datei: {e}"),
                ToastKind::Error,
            ),
        }
    }

    fn export_shelf(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(lang::tr!("mes-voies.csv", "my-track.csv", "meine-gleise.csv"))
            .add_filter(lang::tr!("Tableur CSV", "CSV spreadsheet", "CSV-Tabelle"), &["csv"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, self.settings.owned.to_csv()) {
            Ok(()) => self.notify(
                lang::tr!("Liste de vos voies exportée", "Your track list exported", "Liste Ihrer Gleise exportiert"),
                ToastKind::Success,
            ),
            Err(e) => self.notify(
                lang::trf!("Écriture impossible : {e}", "Cannot write: {e}", "Schreiben nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }
}

/// Flexible track by the key it is kept under, which ends with its scale.
fn flex_name(key: &str) -> String {
    let scale = key.rsplit('/').next().unwrap_or("").replace("HO", "H0");
    lang::trf!("Voie flexible {scale}", "Flexible track {scale}", "Flexgleis {scale}")
}
