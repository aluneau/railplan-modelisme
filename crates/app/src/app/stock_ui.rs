//! « Matériel roulant »: the user's locomotives, coaches and wagons (kept in the
//! app settings, across layouts), and trains made up from them.

use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
use crate::library::Named as _;
use crate::library::fr;
use egui::{Color32, RichText, Sense, Ui, Vec2 as UVec2};
use model::sim::{Vehicle, VehicleKind};
use model::stock::{SortKey, StockItem};

pub struct StockUi {
    pub open: bool,
    pub query: String,
    pub sort: SortKey,
    pub ascending: bool,
    pub selected: Option<u32>,
    /// Items making up the next train, front first.
    pub compose: Vec<u32>,
    /// Place trains from `compose` rather than a quick train of N coaches.
    pub from_stock: bool,
    /// Vehicle whose deletion waits for a second click.
    confirm_delete: Option<u32>,
}

impl Default for StockUi {
    fn default() -> Self {
        StockUi {
            open: false,
            query: String::new(),
            sort: SortKey::Kind,
            ascending: true,
            selected: None,
            compose: Vec::new(),
            from_stock: false,
            confirm_delete: None,
        }
    }
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A small colour swatch.
fn swatch(ui: &mut Ui, c: [u8; 3]) {
    let (r, _) = ui.allocate_exact_size(UVec2::new(14.0, 10.0), Sense::hover());
    ui.painter().rect_filled(r, 2.0, rgb(c));
}

/// Length in cm with a decimal comma.
pub use model::units::len as cm;

impl RailApp {
    /// The vehicles of the composition, front first (items deleted meanwhile are skipped).
    pub(super) fn composition(&self) -> Vec<Vehicle> {
        self.stock.compose.iter().filter_map(|&id| self.settings.stock.get(id)).map(StockItem::vehicle).collect()
    }

    /// The part of the trains section that chooses what the next train is made of.
    pub(super) fn compose_ui(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(lang::tr!("Nouveau train :", "New train:", "Neuer Zug:")).small().color(pal.text_weak),
            );
            if ui
                .add(egui::Button::selectable(!self.stock.from_stock, lang::tr!("Rapide", "Quick", "Schnell")))
                .clicked()
            {
                self.stock.from_stock = false;
            }
            if ui
                .add(egui::Button::selectable(
                    self.stock.from_stock,
                    lang::tr!("Mon matériel", "My stock", "Mein Material"),
                ))
                .on_hover_text(lang::tr!(
                    "Composer le train avec vos locomotives et voitures",
                    "Make up the train from your own locomotives and coaches",
                    "Den Zug aus Ihren eigenen Lokomotiven und Wagen zusammenstellen"
                ))
                .clicked()
            {
                self.stock.from_stock = true;
            }
        });
        let placing = self.run.tool == super::operate::Tool::PlaceTrain;
        if !self.stock.from_stock {
            let unit = if self.run.new_cars < 2 {
                lang::tr!(" voiture", " coach", " Wagen")
            } else {
                lang::tr!(" voitures", " coaches", " Wagen")
            };
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::selectable(
                        placing,
                        lang::tr!("+ Ajouter un train de", "+ Add a train of", "+ Zug hinzufügen mit"),
                    ))
                    .clicked()
                {
                    self.toggle_place_train();
                }
                ui.add(crate::library::num(&mut self.run.new_cars).range(0..=12).suffix(unit)).on_hover_text(
                    lang::tr!("Nombre de voitures ou wagons", "Number of coaches or wagons", "Anzahl der Wagen"),
                );
            });
            return;
        }
        if self.settings.stock.items.is_empty() {
            ui.label(
                RichText::new(lang::tr!(
                    "Votre matériel roulant est vide : ajoutez-y vos locomotives et voitures.",
                    "Your rolling stock is empty: add your locomotives and coaches to it.",
                    "Ihr Rollmaterial ist leer: Fügen Sie Ihre Lokomotiven und Wagen hinzu."
                ))
                .small()
                .color(pal.text_weak),
            );
            if ui
                .button(lang::tr!("Ouvrir le matériel roulant", "Open the rolling stock", "Rollmaterial öffnen"))
                .clicked()
            {
                self.stock.open = true;
            }
            return;
        }
        // the composition, front first
        let mut remove = None;
        let mut swap = None;
        let items: Vec<(usize, StockItem)> = self
            .stock
            .compose
            .iter()
            .enumerate()
            .filter_map(|(k, &id)| Some((k, self.settings.stock.get(id)?.clone())))
            .collect();
        for (k, it) in &items {
            ui.horizontal(|ui| {
                swatch(ui, it.color);
                ui.label(&it.name);
                ui.label(RichText::new(cm(it.length)).small().color(pal.text_weak));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("✕")
                        .on_hover_text(lang::tr!("Retirer du train", "Take out of the train", "Aus dem Zug nehmen"))
                        .clicked()
                    {
                        remove = Some(*k);
                    }
                    if *k > 0
                        && ui
                            .small_button("↑")
                            .on_hover_text(lang::tr!(
                                "Avancer dans le train",
                                "Move forward in the train",
                                "Im Zug nach vorn"
                            ))
                            .clicked()
                    {
                        swap = Some(*k);
                    }
                });
            });
        }
        if let Some(k) = remove {
            self.stock.compose.remove(k);
        }
        if let Some(k) = swap {
            self.stock.compose.swap(k - 1, k);
        }
        let ids = self.settings.stock.list("", SortKey::Kind, true);
        egui::ComboBox::from_id_salt("compose_add")
            .selected_text(if items.is_empty() {
                lang::tr!("Choisir la locomotive…", "Choose the locomotive…", "Lokomotive wählen…")
            } else {
                lang::tr!("+ Ajouter un véhicule…", "+ Add a vehicle…", "+ Fahrzeug hinzufügen…")
            })
            .width(ui.available_width() - 8.0)
            .show_named(ui, lang::tr!("Véhicule à ajouter", "Vehicle to add", "Fahrzeug zum Hinzufügen"), |ui| {
                let mut last = None;
                for id in ids {
                    let Some(it) = self.settings.stock.get(id) else { continue };
                    if last != Some(it.kind) {
                        ui.label(RichText::new(it.kind.label()).small().color(pal.text_weak));
                        last = Some(it.kind);
                    }
                    let text = format!("{}  ·  {}", it.name, cm(it.length));
                    if ui.selectable_label(false, text).clicked() {
                        self.stock.compose.push(id);
                    }
                }
            });
        let consist = self.composition();
        if !consist.is_empty() {
            let len: f64 = consist.iter().map(|v| v.length).sum();
            ui.label(
                RichText::new(lang::trf!(
                    "{} véhicule{} · {} de long",
                    "{} vehicle{} · {} long",
                    "{0} [[Fahrzeug|Fahrzeuge]] · {2} lang{1:.0}",
                    consist.len(),
                    plural(consist.len()),
                    cm(len)
                ))
                .small()
                .color(pal.text_weak),
            );
        }
        ui.horizontal(|ui| {
            let ok = !consist.is_empty();
            if ui
                .add_enabled(
                    ok,
                    egui::Button::selectable(
                        placing,
                        lang::tr!("+ Poser ce train", "+ Place this train", "+ Diesen Zug aufsetzen"),
                    ),
                )
                .clicked()
            {
                self.toggle_place_train();
            }
            if ui.small_button(lang::tr!("Vider", "Empty", "Leeren")).clicked() {
                self.stock.compose.clear();
            }
            if ui
                .small_button(lang::tr!("Matériel…", "Stock…", "Material…"))
                .on_hover_text(lang::tr!(
                    "Ouvrir la liste de votre matériel roulant",
                    "Open the list of your rolling stock",
                    "Liste Ihres Rollmaterials öffnen"
                ))
                .clicked()
            {
                self.stock.open = true;
            }
        });
    }

    fn toggle_place_train(&mut self) {
        use super::operate::Tool;
        self.run.tool = if self.run.tool == Tool::PlaceTrain { Tool::Drive } else { Tool::PlaceTrain };
    }

    /// Put the next train on the track at `at`: the composition, or a quick train.
    pub(super) fn place_next_train(
        &mut self,
        net: &model::network::Network,
        at: geom::Vec2,
    ) -> Result<u32, &'static str> {
        let consist = self.composition();
        if !self.stock.from_stock || consist.is_empty() {
            return self.run.sim.place(net, at, self.run.new_cars);
        }
        let name = consist.iter().find(|v| v.kind == VehicleKind::Loco).map(|v| v.name.clone());
        let id = self.run.sim.place_consist(net, at, consist)?;
        if let Some(n) = name.filter(|n| !n.is_empty()) {
            self.run.sim.train_mut(id).unwrap().name = n;
        }
        Ok(id)
    }

    /// One line describing a train's vehicles.
    pub(super) fn consist_summary(t: &model::sim::Train) -> String {
        let named = t.consist.iter().any(|v| !v.name.is_empty());
        if !named {
            return lang::trf!("{} voiture{}", "{} car{}", "{0} Wagen{1:.0}", t.cars(), plural(t.cars()));
        }
        lang::trf!(
            "{} véhicule{} · {}",
            "{} vehicle{} · {}",
            "{0} [[Fahrzeug|Fahrzeuge]] · {2}{1:.0}",
            t.consist.len(),
            plural(t.consist.len()),
            cm(t.length())
        )
    }

    // ------------------------------------------------------------------ window

    pub(super) fn stock_window(&mut self, ctx: &egui::Context) {
        if !self.stock.open {
            return;
        }
        let mut open = true;
        egui::Window::new(lang::tr!("Matériel roulant", "Rolling stock", "Rollmaterial"))
            .open(&mut open)
            .collapsible(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_width(640.0)
            .default_height(520.0)
            .show(ctx, |ui| self.stock_contents(ui));
        self.stock.open &= open;
    }

    fn stock_contents(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.stock.query)
                    .hint_text(lang::tr!(
                        "Rechercher : nom, fabricant, référence…",
                        "Search: name, maker, article…",
                        "Suchen: Name, Hersteller, Artikelnummer…"
                    ))
                    .desired_width(240.0),
            );
            for kind in VehicleKind::ALL {
                if ui.button(format!("+ {}", kind.label())).clicked() {
                    let id = self.settings.stock.add(StockItem::new(kind));
                    self.stock.selected = Some(id);
                    self.stock.query.clear();
                }
            }
        });
        ui.add_space(4.0);
        let ids = self.settings.stock.list(&self.stock.query, self.stock.sort, self.stock.ascending);
        if self.settings.stock.items.is_empty() {
            ui.add_space(16.0);
            ui.label(
                RichText::new(lang::tr!(
                    "Votre collection est vide. Ajoutez une locomotive, une voiture ou un wagon ci-dessus, \
                     ou importez la liste d'un tableur (CSV).",
                    "Your collection is empty. Add a locomotive, a coach or a wagon above, or import the list from \
a spreadsheet (CSV).",
                    "Ihre Sammlung ist leer. Fügen Sie oben eine Lokomotive oder einen Wagen hinzu, oder \
                     importieren Sie die Liste aus einer Tabelle (CSV)."
                ))
                .color(pal.text_weak),
            );
        } else if ids.is_empty() {
            ui.label(
                RichText::new(lang::tr!(
                    "Aucun véhicule ne correspond à la recherche.",
                    "No vehicle matches the search.",
                    "Kein Fahrzeug passt zur Suche."
                ))
                .color(pal.text_weak),
            );
        }
        if !ids.is_empty() {
            egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("stock").num_columns(6).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    let cols = [
                        (SortKey::Kind, lang::tr!("Type", "Kind", "Art")),
                        (SortKey::Name, lang::tr!("Nom", "Name", "Name")),
                        (SortKey::Maker, lang::tr!("Fabricant", "Maker", "Hersteller")),
                        (SortKey::Article, lang::tr!("Référence", "Article", "Artikelnummer")),
                        (SortKey::Length, lang::tr!("Longueur", "Length", "Länge")),
                        (SortKey::Price, lang::tr!("Prix", "Price", "Preis")),
                    ];
                    for (key, title) in cols {
                        let arrow = match (self.stock.sort == key, self.stock.ascending) {
                            (true, true) => " ↑",
                            (true, false) => " ↓",
                            _ => "",
                        };
                        let b = egui::Button::new(bold(format!("{title}{arrow}")).small()).frame(false);
                        if ui.add(b).on_hover_text(lang::tr!("Trier", "Sort", "Sortieren")).clicked() {
                            if self.stock.sort == key {
                                self.stock.ascending = !self.stock.ascending;
                            } else {
                                self.stock.sort = key;
                                self.stock.ascending = true;
                            }
                        }
                    }
                    ui.end_row();
                    for id in &ids {
                        let Some(it) = self.settings.stock.get(*id) else { continue };
                        let sel = self.stock.selected == Some(*id);
                        ui.horizontal(|ui| {
                            swatch(ui, it.color);
                            ui.label(RichText::new(it.kind.label()).small());
                        });
                        if ui.add(egui::Button::selectable(sel, &it.name)).clicked() {
                            self.stock.selected = if sel { None } else { Some(*id) };
                        }
                        ui.label(&it.maker);
                        ui.label(RichText::new(&it.article).monospace());
                        ui.label(cm(it.length));
                        ui.label(it.price.map(|p| format!("{} €", fr(p, 2))).unwrap_or_default());
                        ui.end_row();
                    }
                });
            });
        }
        let total: f64 = self.settings.stock.items.iter().map(|i| i.length).sum();
        let n = self.settings.stock.items.len();
        if n > 0 {
            let value: f64 = self.settings.stock.items.iter().filter_map(|i| i.price).sum();
            let mut s = lang::trf!(
                "{n} véhicule{} · {} m bout à bout",
                "{n} vehicle{} · {} m end to end",
                "{n} [[Fahrzeug|Fahrzeuge]] · {1} m aneinandergereiht{0:.0}",
                plural(n),
                fr(total / 1000.0, 2)
            );
            if value > 0.0 {
                s += &format!(" · {} €", fr(value, 2));
            }
            ui.label(RichText::new(s).small().color(pal.text_weak));
        }

        if let Some(id) = self.stock.selected {
            ui.separator();
            self.stock_editor(ui, id);
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .button(lang::tr!("Importer un CSV…", "Import a CSV…", "CSV importieren…"))
                .on_hover_text(lang::tr!(
                    "Ajoute les véhicules d'un fichier de tableur",
                    "Adds the vehicles of a spreadsheet file",
                    "Fügt die Fahrzeuge einer Tabellendatei hinzu"
                ))
                .clicked()
            {
                self.import_stock_csv();
            }
            if ui
                .add_enabled(
                    n > 0,
                    egui::Button::new(lang::tr!("Exporter en CSV…", "Export as CSV…", "Als CSV exportieren…")),
                )
                .clicked()
            {
                self.export_stock_csv();
            }
        });
    }

    fn stock_editor(&mut self, ui: &mut Ui, id: u32) {
        let pal = self.pal;
        let Some(mut it) = self.settings.stock.get(id).cloned() else {
            self.stock.selected = None;
            return;
        };
        egui::Grid::new("stock_item").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(lang::tr!("Type", "Kind", "Art"));
            egui::ComboBox::from_id_salt("stock_kind").selected_text(it.kind.label()).show_named(
                ui,
                lang::tr!("Type de véhicule", "Kind of vehicle", "Art des Fahrzeugs"),
                |ui| {
                    for k in VehicleKind::ALL {
                        ui.selectable_value(&mut it.kind, k, k.label());
                    }
                },
            );
            ui.label(lang::tr!("Couleur", "Colour", "Farbe"));
            ui.color_edit_button_srgb(&mut it.color);
            ui.end_row();
            ui.label(lang::tr!("Nom", "Name", "Name"));
            ui.add(egui::TextEdit::singleline(&mut it.name).desired_width(180.0));
            ui.label(lang::tr!("Fabricant", "Maker", "Hersteller"));
            ui.add(
                egui::TextEdit::singleline(&mut it.maker)
                    .hint_text(lang::tr!("Trix, Roco…", "Trix, Roco…", "Trix, Roco…"))
                    .desired_width(140.0),
            );
            ui.end_row();
            ui.label(lang::tr!("Référence", "Article", "Artikelnummer"));
            ui.add(
                egui::TextEdit::singleline(&mut it.article)
                    .hint_text(lang::tr!("n° d'article", "article no.", "Artikelnr."))
                    .desired_width(180.0),
            );
            ui.label(lang::tr!("Longueur", "Length", "Länge"));
            ui.add(crate::library::small_field(&mut it.length, 10.0..=1000.0)).on_hover_text(lang::tr!(
                "Longueur hors tampons",
                "Length over buffers",
                "Länge über Puffer"
            ));
            ui.end_row();
            ui.label(lang::tr!("Prix", "Price", "Preis"));
            let mut price = it.price.unwrap_or(0.0);
            if ui
                .add(
                    crate::library::num(&mut price)
                        .range(0.0..=100_000.0)
                        .speed(1.0)
                        .custom_formatter(|v, _| if v == 0.0 { "—".into() } else { fr(v, 2) })
                        .custom_parser(|s| s.replace(',', ".").trim().parse().ok())
                        .suffix(" €"),
                )
                .changed()
            {
                it.price = (price > 0.0).then_some(price);
            }
            ui.label(lang::tr!("Date", "Date", "Datum"));
            ui.add(
                egui::TextEdit::singleline(&mut it.date)
                    .hint_text(lang::tr!("AAAA-MM-JJ", "YYYY-MM-DD", "JJJJ-MM-TT"))
                    .desired_width(140.0),
            );
            ui.end_row();
        });
        ui.add(
            egui::TextEdit::multiline(&mut it.notes)
                .hint_text(lang::tr!(
                    "Notes : décodeur, état, révision…",
                    "Notes: decoder, condition, service…",
                    "Notizen: Decoder, Zustand, Wartung…"
                ))
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        if self.settings.stock.get(id) != Some(&it)
            && let Some(slot) = self.settings.stock.get_mut(id)
        {
            *slot = it;
        }
        ui.horizontal(|ui| {
            if ui
                .button(lang::tr!("Ajouter au train →", "Add to the train →", "In den Zug →"))
                .on_hover_text(lang::tr!(
                    "Ajouter au prochain train posé",
                    "Add to the next train placed",
                    "Dem nächsten aufgesetzten Zug hinzufügen"
                ))
                .clicked()
            {
                self.stock.compose.push(id);
                self.stock.from_stock = true;
                self.notify(
                    lang::tr!(
                        "Ajouté au prochain train (panneau Trains)",
                        "Added to the next train (Trains panel)",
                        "Dem nächsten Zug hinzugefügt (Bereich Züge)"
                    ),
                    ToastKind::Info,
                );
            }
            if ui.button(lang::tr!("Dupliquer", "Duplicate", "Duplizieren")).clicked() {
                self.stock.selected = self.settings.stock.duplicate(id);
            }
            // the collection is outside undo: ask twice
            let sure = self.stock.confirm_delete == Some(id);
            let text = if sure {
                lang::tr!("Confirmer la suppression", "Confirm deletion", "Löschen bestätigen")
            } else {
                lang::tr!("Supprimer", "Delete", "Löschen")
            };
            let del = egui::Button::new(RichText::new(text).color(pal.error)).frame(sure);
            let del = ui.add(del);
            if del.clicked() && !sure {
                self.stock.confirm_delete = Some(id);
            } else if del.clicked_elsewhere() && sure {
                self.stock.confirm_delete = None;
            } else if del.clicked() {
                self.stock.confirm_delete = None;
                self.settings.stock.remove(id);
                self.stock.compose.retain(|&c| c != id);
                self.stock.selected = None;
            }
        });
    }

    fn import_stock_csv(&mut self) {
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
        match self.settings.stock.import_csv(&text) {
            Ok(n) => self.notify(
                lang::trf!(
                    "{n} véhicule{} importé{}",
                    "{n} vehicle{0} imported{1:.0}",
                    "{n} [[Fahrzeug|Fahrzeuge]] importiert{0:.0}{1:.0}",
                    plural(n),
                    plural(n)
                ),
                ToastKind::Success,
            ),
            Err(e) => self.notify(
                lang::trf!("CSV illisible : {e}", "unreadable CSV: {e}", "unlesbare CSV-Datei: {e}"),
                ToastKind::Error,
            ),
        }
    }

    fn export_stock_csv(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(lang::tr!("materiel-roulant.csv", "rolling-stock.csv", "rollmaterial.csv"))
            .add_filter(lang::tr!("Tableur CSV", "CSV spreadsheet", "CSV-Tabelle"), &["csv"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, self.settings.stock.to_csv()) {
            Ok(()) => self.notify(
                lang::tr!("Matériel roulant exporté", "Rolling stock exported", "Rollmaterial exportiert"),
                ToastKind::Success,
            ),
            Err(e) => self.notify(
                lang::trf!("Écriture impossible : {e}", "Cannot write: {e}", "Schreiben nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }

    /// A few vehicles, for screenshots and tries.
    pub(super) fn demo_stock(&mut self) {
        let mut add = |kind, name: &str, maker: &str, article: &str, length, color, price| {
            let mut it = StockItem::new(kind);
            it.name = name.into();
            it.maker = maker.into();
            it.article = article.into();
            it.length = length;
            it.color = color;
            it.price = price;
            self.settings.stock.add(it)
        };
        let a = add(VehicleKind::Loco, "BR 218", "Trix", "22841", 189.0, [190, 30, 30], Some(229.0));
        let b = add(
            VehicleKind::Coach,
            lang::tr!("Voiture Bnrz", "Bnrz coach", "Personenwagen Bnrz"),
            "Trix",
            "23160",
            282.0,
            [30, 110, 60],
            Some(54.9),
        );
        let c = add(
            VehicleKind::Coach,
            lang::tr!("Voiture ABnrz", "ABnrz coach", "Personenwagen ABnrz"),
            "Trix",
            "23161",
            282.0,
            [30, 110, 60],
            None,
        );
        add(
            VehicleKind::Wagon,
            lang::tr!("Wagon-citerne", "Tank wagon", "Kesselwagen"),
            "Roco",
            "76531",
            115.0,
            [70, 70, 75],
            Some(32.0),
        );
        add(VehicleKind::Loco, "V 100", "Märklin", "37009", 140.0, [150, 20, 30], None);
        self.stock.compose = vec![a, b, c];
        self.stock.from_stock = true;
    }
}
