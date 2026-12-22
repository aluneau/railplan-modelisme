//! « Matériel roulant »: the user's locomotives, coaches and wagons (kept in the
//! app settings, across layouts), and trains made up from them.

use super::{RailApp, ToastKind, plural};
use crate::fonts::bold;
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
pub fn cm(mm: f64) -> String {
    format!("{} cm", fr(mm / 10.0, 1))
}

impl RailApp {
    /// The vehicles of the composition, front first (items deleted meanwhile are skipped).
    pub(super) fn composition(&self) -> Vec<Vehicle> {
        self.stock.compose.iter().filter_map(|&id| self.settings.stock.get(id)).map(StockItem::vehicle).collect()
    }

    /// The part of the trains section that chooses what the next train is made of.
    pub(super) fn compose_ui(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Nouveau train :").small().color(pal.text_weak));
            if ui.add(egui::Button::selectable(!self.stock.from_stock, "Rapide")).clicked() {
                self.stock.from_stock = false;
            }
            if ui
                .add(egui::Button::selectable(self.stock.from_stock, "Mon matériel"))
                .on_hover_text("Composer le train avec vos locomotives et voitures")
                .clicked()
            {
                self.stock.from_stock = true;
            }
        });
        let placing = self.tool == super::operate::Tool::PlaceTrain;
        if !self.stock.from_stock {
            let unit = if self.new_train_cars < 2 { " voiture" } else { " voitures" };
            ui.horizontal(|ui| {
                if ui.add(egui::Button::selectable(placing, "+ Ajouter un train de")).clicked() {
                    self.toggle_place_train();
                }
                ui.add(crate::library::num(&mut self.new_train_cars).range(0..=12).suffix(unit))
                    .on_hover_text("Nombre de voitures ou wagons");
            });
            return;
        }
        if self.settings.stock.items.is_empty() {
            ui.label(
                RichText::new("Votre matériel roulant est vide : ajoutez-y vos locomotives et voitures.")
                    .small()
                    .color(pal.text_weak),
            );
            if ui.button("Ouvrir le matériel roulant").clicked() {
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
                    if ui.small_button("✕").on_hover_text("Retirer du train").clicked() {
                        remove = Some(*k);
                    }
                    if *k > 0 && ui.small_button("↑").on_hover_text("Avancer dans le train").clicked() {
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
            .selected_text(if items.is_empty() { "Choisir la locomotive…" } else { "+ Ajouter un véhicule…" })
            .width(ui.available_width() - 8.0)
            .show_ui(ui, |ui| {
                let mut last = None;
                for id in ids {
                    let Some(it) = self.settings.stock.get(id) else { continue };
                    if last != Some(it.kind) {
                        ui.label(RichText::new(it.kind.label_fr()).small().color(pal.text_weak));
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
                RichText::new(format!("{} véhicule{} · {} de long", consist.len(), plural(consist.len()), cm(len)))
                    .small()
                    .color(pal.text_weak),
            );
        }
        ui.horizontal(|ui| {
            let ok = !consist.is_empty();
            if ui.add_enabled(ok, egui::Button::selectable(placing, "+ Poser ce train")).clicked() {
                self.toggle_place_train();
            }
            if ui.small_button("Vider").clicked() {
                self.stock.compose.clear();
            }
            if ui.small_button("Matériel…").on_hover_text("Ouvrir la liste de votre matériel roulant").clicked() {
                self.stock.open = true;
            }
        });
    }

    fn toggle_place_train(&mut self) {
        use super::operate::Tool;
        self.tool = if self.tool == Tool::PlaceTrain { Tool::Drive } else { Tool::PlaceTrain };
    }

    /// Put the next train on the track at `at`: the composition, or a quick train.
    pub(super) fn place_next_train(
        &mut self,
        net: &model::network::Network,
        at: geom::Vec2,
    ) -> Result<u32, &'static str> {
        let consist = self.composition();
        if !self.stock.from_stock || consist.is_empty() {
            return self.sim.place(net, at, self.new_train_cars);
        }
        let name = consist.iter().find(|v| v.kind == VehicleKind::Loco).map(|v| v.name.clone());
        let id = self.sim.place_consist(net, at, consist)?;
        if let Some(n) = name.filter(|n| !n.is_empty()) {
            self.sim.train_mut(id).unwrap().name = n;
        }
        Ok(id)
    }

    /// One line describing a train's vehicles.
    pub(super) fn consist_summary(t: &model::sim::Train) -> String {
        let named = t.consist.iter().any(|v| !v.name.is_empty());
        if !named {
            return format!("{} voiture{}", t.cars(), plural(t.cars()));
        }
        format!("{} véhicule{} · {}", t.consist.len(), plural(t.consist.len()), cm(t.length()))
    }

    // ------------------------------------------------------------------ window

    pub(super) fn stock_window(&mut self, ctx: &egui::Context) {
        if !self.stock.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Matériel roulant")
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
                    .hint_text("Rechercher : nom, fabricant, référence…")
                    .desired_width(240.0),
            );
            for kind in VehicleKind::ALL {
                if ui.button(format!("+ {}", kind.label_fr())).clicked() {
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
                RichText::new(
                    "Votre collection est vide. Ajoutez une locomotive, une voiture ou un wagon ci-dessus, \
                     ou importez la liste d'un tableur (CSV).",
                )
                .color(pal.text_weak),
            );
        } else if ids.is_empty() {
            ui.label(RichText::new("Aucun véhicule ne correspond à la recherche.").color(pal.text_weak));
        }
        if !ids.is_empty() {
            egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("stock").num_columns(6).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    let cols = [
                        (SortKey::Kind, "Type"),
                        (SortKey::Name, "Nom"),
                        (SortKey::Maker, "Fabricant"),
                        (SortKey::Article, "Référence"),
                        (SortKey::Length, "Longueur"),
                        (SortKey::Price, "Prix"),
                    ];
                    for (key, title) in cols {
                        let arrow = match (self.stock.sort == key, self.stock.ascending) {
                            (true, true) => " ↑",
                            (true, false) => " ↓",
                            _ => "",
                        };
                        let b = egui::Button::new(bold(format!("{title}{arrow}")).small()).frame(false);
                        if ui.add(b).on_hover_text("Trier").clicked() {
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
                            ui.label(RichText::new(it.kind.label_fr()).small());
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
            let mut s = format!("{n} véhicule{} · {} m bout à bout", plural(n), fr(total / 1000.0, 2));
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
            if ui.button("Importer un CSV…").on_hover_text("Ajoute les véhicules d'un fichier de tableur").clicked()
            {
                self.import_stock_csv();
            }
            if ui.add_enabled(n > 0, egui::Button::new("Exporter en CSV…")).clicked() {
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
            ui.label("Type");
            egui::ComboBox::from_id_salt("stock_kind").selected_text(it.kind.label_fr()).show_ui(ui, |ui| {
                for k in VehicleKind::ALL {
                    ui.selectable_value(&mut it.kind, k, k.label_fr());
                }
            });
            ui.label("Couleur");
            ui.color_edit_button_srgb(&mut it.color);
            ui.end_row();
            ui.label("Nom");
            ui.add(egui::TextEdit::singleline(&mut it.name).desired_width(180.0));
            ui.label("Fabricant");
            ui.add(egui::TextEdit::singleline(&mut it.maker).hint_text("Trix, Roco…").desired_width(140.0));
            ui.end_row();
            ui.label("Référence");
            ui.add(egui::TextEdit::singleline(&mut it.article).hint_text("n° d'article").desired_width(180.0));
            ui.label("Longueur");
            ui.add(
                crate::library::num(&mut it.length)
                    .range(10.0..=1000.0)
                    .speed(0.5)
                    .custom_formatter(|v, _| fr(v, 1))
                    .custom_parser(|s| s.replace(',', ".").trim().parse().ok())
                    .suffix(" mm"),
            )
            .on_hover_text("Longueur hors tampons");
            ui.end_row();
            ui.label("Prix");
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
            ui.label("Date");
            ui.add(egui::TextEdit::singleline(&mut it.date).hint_text("AAAA-MM-JJ").desired_width(140.0));
            ui.end_row();
        });
        ui.add(
            egui::TextEdit::multiline(&mut it.notes)
                .hint_text("Notes : décodeur, état, révision…")
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        if self.settings.stock.get(id) != Some(&it)
            && let Some(slot) = self.settings.stock.get_mut(id)
        {
            *slot = it;
        }
        ui.horizontal(|ui| {
            if ui.button("Ajouter au train →").on_hover_text("Ajouter au prochain train posé").clicked() {
                self.stock.compose.push(id);
                self.stock.from_stock = true;
                self.notify("Ajouté au prochain train (panneau Trains)", ToastKind::Info);
            }
            if ui.button("Dupliquer").clicked() {
                self.stock.selected = self.settings.stock.duplicate(id);
            }
            // the collection is outside undo: ask twice
            let sure = self.stock.confirm_delete == Some(id);
            let text = if sure { "Confirmer la suppression" } else { "Supprimer" };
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
        let Some(path) = rfd::FileDialog::new().add_filter("Tableur CSV", &["csv", "txt"]).pick_file() else {
            return;
        };
        let text = match std::fs::read(&path) {
            Ok(b) => catalog::decode(&b),
            Err(e) => return self.notify(format!("Lecture impossible : {e}"), ToastKind::Error),
        };
        match self.settings.stock.import_csv(&text) {
            Ok(n) => self.notify(format!("{n} véhicule{} importé{}", plural(n), plural(n)), ToastKind::Success),
            Err(e) => self.notify(format!("CSV illisible : {e}"), ToastKind::Error),
        }
    }

    fn export_stock_csv(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("materiel-roulant.csv")
            .add_filter("Tableur CSV", &["csv"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, self.settings.stock.to_csv()) {
            Ok(()) => self.notify("Matériel roulant exporté", ToastKind::Success),
            Err(e) => self.notify(format!("Écriture impossible : {e}"), ToastKind::Error),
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
        let b = add(VehicleKind::Coach, "Voiture Bnrz", "Trix", "23160", 282.0, [30, 110, 60], Some(54.9));
        let c = add(VehicleKind::Coach, "Voiture ABnrz", "Trix", "23161", 282.0, [30, 110, 60], None);
        add(VehicleKind::Wagon, "Wagon-citerne", "Roco", "76531", 115.0, [70, 70, 75], Some(32.0));
        add(VehicleKind::Loco, "V 100", "Märklin", "37009", 140.0, [150, 20, 30], None);
        self.stock.compose = vec![a, b, c];
        self.stock.from_stock = true;
    }
}
