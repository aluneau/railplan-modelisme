//! "Créer une pièce" window: design a track part from its type and a few
//! sizes, with a live preview, and keep it in the user's "Mes pièces"
//! catalogue (an XTrackCAD parameter file in the railplan data directory).

use super::{RailApp, ToastKind};
use crate::camera::Camera;
use crate::fonts::bold;
use crate::library::Named as _;
use crate::library::{fr, user_parts_path};
use crate::render::{self, PartLook};
use catalog::PartDef;
use catalog::custom::{CustomFile, Design, Field, ShapeKind, TITLE};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout as ULayout, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
};
use geom::{Pose, Vec2};
use std::path::PathBuf;
use std::sync::Arc;

pub(super) struct PartDesigner {
    pub open: bool,
    pub design: Design,
    /// The description follows the sizes until the user types one.
    auto_description: bool,
    /// Id of the part being edited, `None` for a new one.
    pub editing: Option<String>,
    /// The user's parts file.
    pub file: Option<PathBuf>,
    confirm_delete: bool,
    /// Type tiles, drawn once per scale.
    thumbs: Option<(String, Vec<(ShapeKind, PartDef)>)>,
}

impl PartDesigner {
    pub fn new() -> Self {
        PartDesigner {
            open: false,
            design: Design::new(ShapeKind::Straight, "HO"),
            auto_description: true,
            editing: None,
            file: user_parts_path(),
            confirm_delete: false,
            thumbs: None,
        }
    }
}

/// `188,3` for 188.3, `360` for 360.0.
fn short(v: f64) -> String {
    let s = fr(v, 1);
    s.strip_suffix(
        [',', '.'].map(|c| format!("{c}0")).iter().find(|e| s.ends_with(e.as_str())).map_or(",0", |e| e.as_str()),
    )
    .map(str::to_owned)
    .unwrap_or(s)
}

/// Accepts `188,3`, `188.3`, `188,3 mm`.
fn parse_number(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-')).collect();
    t.replace(',', ".").parse().ok()
}

/// French name of a route of a designed part.
fn route_fr(name: &str, routes: usize) -> &str {
    match name {
        "Normal" if routes == 1 => lang::tr!("Longueur", "Length", "Länge"),
        "Normal" => lang::tr!("Voie directe", "Straight track", "Gerades Gleis"),
        "Reverse" => lang::tr!("Voie déviée", "Diverging track", "Abzweigendes Gleis"),
        "Left" => lang::tr!("Branche gauche", "Left branch", "Linker Zweig"),
        "Right" => lang::tr!("Branche droite", "Right branch", "Rechter Zweig"),
        "Cross1" | "Cross2" => lang::tr!("Traversée", "Crossing", "Kreuzung"),
        "Slip1" | "Slip2" => lang::tr!("Jonction", "Slip", "Verbindungsbogen"),
        other => other,
    }
}

impl RailApp {
    /// Open the designer, for a new part or to edit one of "Mes pièces".
    pub(super) fn open_part_designer(&mut self, edit: Option<&str>) {
        let d = &mut self.designer;
        d.confirm_delete = false;
        if let Some(id) = edit
            && let Some(path) = &d.file
            && let Ok(file) = CustomFile::load(path)
            && let Some(found) = file.find(id)
        {
            d.design = found.clone();
            d.auto_description = d.design.follows_sizes();
            d.editing = Some(id.to_owned());
            d.open = true;
            return;
        }
        let scale = self
            .cat
            .idx
            .and_then(|i| self.cat.lib.entries.get(i))
            .and_then(|e| e.scales.first().cloned())
            .unwrap_or_else(|| "HO".into());
        let d = &mut self.designer;
        if d.design.scale != scale || d.editing.is_some() {
            let kind = if d.editing.is_some() { ShapeKind::Straight } else { d.design.kind };
            d.design = Design::new(kind, &scale);
            d.auto_description = true;
        }
        d.editing = None;
        d.open = true;
    }

    /// Whether the catalogue on show is the user's own parts.
    pub(super) fn showing_own_parts(&self) -> bool {
        let entry = self.cat.idx.and_then(|i| self.cat.lib.entries.get(i));
        entry.is_some_and(|e| self.designer.file.as_ref() == Some(&e.path))
    }

    /// The file of "Mes pièces", or `None`, said on screen, when it is there but cannot be read.
    fn read_own_parts(&mut self, path: &std::path::Path) -> Option<CustomFile> {
        let file = CustomFile::load(path);
        if let Err(e) = &file {
            let text = lang::trf!(
                "Mes pièces ne peut pas être lu : {e}",
                "My pieces cannot be read: {e}",
                "„Meine Teile“ kann nicht gelesen werden: {e}"
            );
            self.notify(text, ToastKind::Error);
        }
        file.ok()
    }

    /// Write the parts file and show the "Mes pièces" catalogue again.
    fn write_own_parts(&mut self, file: &CustomFile) -> Result<Option<usize>, String> {
        let path = self.designer.file.clone().ok_or(lang::tr!(
            "Dossier de données introuvable",
            "Data folder not found",
            "Datenordner nicht gefunden"
        ))?;
        file.save(&path).map_err(|e| {
            lang::trf!("Enregistrement impossible : {e}", "Cannot save: {e}", "Speichern nicht möglich: {e}")
        })?;
        let before = self.cat.idx;
        let shown = self.showing_own_parts();
        let idx = self.cat.lib.refresh_path(&path);
        match idx {
            Some(i) => {
                self.cat.idx = Some(i);
                self.cat.kind = None;
                self.settings.catalog = Some(TITLE.to_owned());
            }
            // the file is empty and left the list: show another catalogue
            None if shown => {
                self.cat.idx =
                    self.cat.lib.find("Trix C-Track").or(if self.cat.lib.entries.is_empty() { None } else { Some(0) })
            }
            None => self.cat.idx = before,
        }
        Ok(idx)
    }

    /// Save the design to "Mes pièces"; with `place`, also put it on the plan.
    pub(super) fn save_designed_part(&mut self, place: bool) {
        let Some(path) = self.designer.file.clone() else {
            self.notify(
                lang::tr!(
                    "Dossier de données introuvable : la pièce ne peut pas être enregistrée",
                    "Data folder not found: the piece cannot be saved",
                    "Datenordner nicht gefunden: Das Teil kann nicht gespeichert werden"
                ),
                ToastKind::Error,
            );
            return;
        };
        let mut design = self.designer.design.clone();
        if self.designer.auto_description {
            design.description.clear();
        }
        // a part of another catalogue with the same key would be mistaken for this one
        let id = design.id();
        if !self.showing_own_parts() && self.catalog_parts().iter().any(|p| p.id == id) {
            self.notify(
                lang::tr!(
                    "Ce fabricant et ce numéro existent déjà dans le catalogue affiché",
                    "This maker and number already exist in the catalogue shown",
                    "Diesen Hersteller mit dieser Nummer gibt es im angezeigten Katalog schon"
                ),
                ToastKind::Error,
            );
            return;
        }
        // nor may it change the shape of pieces already laid that are not one of these
        let editing = self.designer.editing.as_deref() == Some(id.as_str());
        let differs = |d: &Arc<PartDef>| !design.build().is_ok_and(|new| new.same_shape(d));
        if !editing && self.layout.defs.get(&id).is_some_and(differs) {
            self.notify(
                lang::tr!(
                    "Une autre pièce du plan porte déjà ce fabricant et ce numéro",
                    "Another piece of the plan already has this maker and number",
                    "Ein anderes Teil des Plans hat schon diesen Hersteller und diese Nummer"
                ),
                ToastKind::Error,
            );
            return;
        }
        let Some(mut file) = self.read_own_parts(&path) else { return };
        let def = match file.upsert(design, self.designer.editing.as_deref()) {
            Ok(def) => def,
            Err(e) => {
                self.notify(e, ToastKind::Error);
                return;
            }
        };
        let idx = match self.write_own_parts(&file) {
            Ok(i) => i,
            Err(e) => {
                self.notify(e, ToastKind::Error);
                return;
            }
        };
        // the version from the catalogue, so the plan and the list share it
        let def = idx
            .and_then(|i| self.cat.lib.get(i).ok())
            .and_then(|l| l.parts.iter().find(|p| p.id == def.id).cloned())
            .unwrap_or_else(|| Arc::new(def));
        // parts already on the plan take the new shape
        let old = self.designer.editing.clone().unwrap_or_else(|| def.id.clone());
        if self.layout.defs.contains_key(&def.id) || self.layout.defs.contains_key(&old) {
            let d = def.clone();
            self.edit(|l| l.redefine(&old, &d));
        }
        let what = if self.designer.editing.is_some() {
            lang::tr!("modifiée", "changed", "geändert")
        } else {
            lang::tr!("ajoutée à Mes pièces", "added to My pieces", "zu „Meine Teile“ hinzugefügt")
        };
        self.notify(
            lang::trf!("Pièce « {} » {what}", "Piece “{}” {what}", "Teil „{0}“ {what}", def.description),
            ToastKind::Success,
        );
        self.designer.open = false;
        self.designer.editing = None;
        if place {
            self.place_part(def);
        }
    }

    /// Remove a part from "Mes pièces" (copies already on the plan stay).
    pub(super) fn delete_own_part(&mut self, id: &str) {
        let Some(path) = self.designer.file.clone() else { return };
        let Some(mut file) = self.read_own_parts(&path) else { return };
        if !file.remove(id) {
            return;
        }
        match self.write_own_parts(&file) {
            Ok(_) => self.notify(
                lang::tr!(
                    "Pièce supprimée de Mes pièces",
                    "Piece deleted from My pieces",
                    "Teil aus „Meine Teile“ gelöscht"
                ),
                ToastKind::Info,
            ),
            Err(e) => self.notify(e, ToastKind::Error),
        }
        if self.designer.editing.as_deref() == Some(id) {
            self.designer.open = false;
            self.designer.editing = None;
        }
    }

    pub(super) fn part_designer_window(&mut self, ctx: &egui::Context) {
        if !self.designer.open {
            return;
        }
        let mut open = true;
        let title = if self.designer.editing.is_some() {
            lang::tr!("Modifier une pièce", "Change a piece", "Teil ändern")
        } else {
            lang::tr!("Créer une pièce", "Create a piece", "Teil erstellen")
        };
        let mut action = None;
        egui::Window::new(title)
            .id(egui::Id::unique("part_designer"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_width(760.0)
            .show(ctx, |ui| action = self.designer_contents(ui));
        if !open {
            self.designer.open = false;
            self.designer.editing = None;
        }
        match action {
            Some(Action::Save) => self.save_designed_part(false),
            Some(Action::SaveAndPlace) => self.save_designed_part(true),
            Some(Action::Delete(id)) => self.delete_own_part(&id),
            Some(Action::Cancel) => {
                self.designer.open = false;
                self.designer.editing = None;
            }
            None => {}
        }
    }

    fn designer_contents(&mut self, ui: &mut Ui) -> Option<Action> {
        let pal = self.pal;
        let scales = self.known_scales();
        let d = &mut self.designer;
        let mut action = None;

        // ---- type
        ui.label(bold(lang::tr!("TYPE DE PIÈCE", "KIND OF PIECE", "ART DES TEILS")).small().color(pal.text_weak));
        ui.add_space(2.0);
        let scale = d.design.scale.clone();
        if d.thumbs.as_ref().is_none_or(|(s, _)| *s != scale) {
            let tiles =
                ShapeKind::ALL.iter().filter_map(|&k| Design::new(k, &scale).build().ok().map(|p| (k, p))).collect();
            d.thumbs = Some((scale.clone(), tiles));
        }
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for (kind, thumb) in d.thumbs.as_ref().map(|t| &t.1[..]).unwrap_or_default() {
                let on = d.design.kind == *kind;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(100.0, 74.0), Sense::click());
                let fill = if on {
                    pal.accent_soft
                } else if resp.hovered() {
                    pal.card_hover
                } else {
                    pal.card
                };
                let stroke = if on || resp.hovered() { pal.accent } else { pal.border };
                ui.painter().rect(rect, CornerRadius::same(8), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
                let img = Rect::from_min_size(rect.min + egui::vec2(8.0, 5.0), egui::vec2(84.0, 44.0));
                render::draw_thumbnail(ui.painter(), img, thumb, &pal);
                ui.painter().text(
                    egui::pos2(rect.center().x, rect.max.y - 13.0),
                    Align2::CENTER_CENTER,
                    kind.label(),
                    FontId::proportional(11.5),
                    if on { pal.accent } else { pal.text },
                );
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, kind.label()));
                if resp.clicked() && !on {
                    picked = Some(*kind);
                }
            }
        });
        if let Some(k) = picked {
            d.design.kind = k;
            d.design.set_defaults();
            d.confirm_delete = false;
        }
        ui.add_space(8.0);

        // ---- sizes and names | preview
        let built = d.design.build();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(330.0);
                ui.label(bold(lang::tr!("DIMENSIONS", "SIZES", "MASSE")).small().color(pal.text_weak));
                egui::Grid::new("designer_sizes").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    for (field, label) in d.design.kind.fields() {
                        ui.label(label);
                        let angle = field == Field::Angle;
                        let v = d.design.value_mut(field);
                        let drag = if angle {
                            crate::library::num(v)
                                .speed(0.1)
                                .range(0.1..=180.0)
                                .custom_formatter(|v, _| short(v))
                                .custom_parser(parse_number)
                                .suffix("°")
                        } else {
                            crate::library::small_field(v, 1.0..=10_000.0).max_decimals(3)
                        };
                        ui.add(drag);
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
                ui.label(bold(lang::tr!("NOM", "NAME", "NAME")).small().color(pal.text_weak));
                egui::Grid::new("designer_names").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(lang::tr!("Fabricant / gamme", "Maker / range", "Hersteller / Sortiment"));
                    ui.add(
                        egui::TextEdit::singleline(&mut d.design.system)
                            .hint_text(model::system_name(TITLE))
                            .desired_width(200.0),
                    );
                    ui.end_row();
                    ui.label(lang::tr!("Référence", "Article", "Artikelnummer"));
                    ui.add(
                        egui::TextEdit::singleline(&mut d.design.article)
                            .hint_text(lang::tr!("facultative", "optional", "freiwillig"))
                            .desired_width(200.0),
                    );
                    ui.end_row();
                    ui.label(lang::tr!("Description", "Description", "Bezeichnung"));
                    ui.horizontal(|ui| {
                        let mut text = if d.auto_description {
                            d.design.suggested_description()
                        } else {
                            d.design.description.clone()
                        };
                        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(200.0));
                        if r.changed() {
                            d.auto_description = text.trim().is_empty();
                            d.design.description = text;
                        }
                        if !d.auto_description
                            && ui
                                .small_button("↻")
                                .on_hover_text(lang::tr!(
                                    "Reprendre la description proposée",
                                    "Use the suggested description",
                                    "Vorgeschlagene Bezeichnung verwenden"
                                ))
                                .clicked()
                        {
                            d.auto_description = true;
                            d.design.description.clear();
                        }
                    });
                    ui.end_row();
                    ui.label(lang::tr!("Échelle", "Scale", "Baugröße"));
                    egui::ComboBox::from_id_salt("designer_scale")
                        .selected_text(lang::trf!(
                            "{}  (voie {} mm)",
                            "{}  ({} mm gauge)",
                            "{0}  (Spurweite {1} mm)",
                            d.design.scale,
                            short(catalog::gauge_mm(&d.design.scale))
                        ))
                        .show_named(ui, lang::tr!("Échelle", "Scale", "Baugröße"), |ui| {
                            for s in &scales {
                                ui.selectable_value(&mut d.design.scale, s.clone(), s);
                            }
                        });
                    ui.end_row();
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.label(bold(lang::tr!("APERÇU", "PREVIEW", "VORSCHAU")).small().color(pal.text_weak));
                let (rect, _) = ui.allocate_exact_size(egui::vec2(380.0, 230.0), Sense::hover());
                ui.painter().rect(
                    rect,
                    CornerRadius::same(8),
                    pal.canvas,
                    Stroke::new(1.0, pal.border),
                    StrokeKind::Inside,
                );
                match &built {
                    Ok(p) => {
                        preview(ui, rect, p, &pal);
                        ui.add_space(2.0);
                        ui.label(RichText::new(sizes_text(p)).small().color(pal.text_weak));
                    }
                    Err(e) => {
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            e,
                            FontId::proportional(13.0),
                            pal.error,
                        );
                    }
                }
            });
        });

        // ---- actions
        ui.add_space(8.0);
        ui.separator();
        let ok = built.is_ok();
        ui.horizontal(|ui| {
            let editing = d.editing.clone();
            let main = if editing.is_some() {
                lang::tr!("Enregistrer les modifications", "Save the changes", "Änderungen speichern")
            } else {
                lang::tr!("Enregistrer dans Mes pièces", "Save in My pieces", "In „Meine Teile“ speichern")
            };
            let b =
                egui::Button::new(bold(main).color(Color32::WHITE)).fill(pal.accent).min_size(egui::vec2(0.0, 28.0));
            if ui.add_enabled(ok, b).clicked() {
                action = Some(Action::Save);
            }
            if ui
                .add_enabled(
                    ok,
                    egui::Button::new(lang::tr!("Enregistrer et poser", "Save and lay", "Speichern und verlegen"))
                        .min_size(egui::vec2(0.0, 28.0)),
                )
                .on_hover_text(lang::tr!(
                    "Enregistrer la pièce puis la poser sur le plan",
                    "Save the piece, then lay it on the plan",
                    "Teil speichern und dann auf dem Plan verlegen"
                ))
                .clicked()
            {
                action = Some(Action::SaveAndPlace);
            }
            if ui.button(lang::tr!("Annuler", "Cancel", "Abbrechen")).clicked() {
                action = Some(Action::Cancel);
            }
            if let Some(id) = editing {
                ui.with_layout(ULayout::right_to_left(Align::Center), |ui| {
                    let label = if d.confirm_delete {
                        lang::tr!("Confirmer la suppression", "Confirm deletion", "Löschen bestätigen")
                    } else {
                        lang::tr!("Supprimer", "Delete", "Löschen")
                    };
                    let text = RichText::new(label).color(if d.confirm_delete { pal.error } else { pal.text_weak });
                    if ui.add(egui::Button::new(text).frame(d.confirm_delete)).clicked() {
                        if d.confirm_delete {
                            action = Some(Action::Delete(id));
                        } else {
                            d.confirm_delete = true;
                        }
                    }
                });
            }
        });
        if let Some(path) = &d.file {
            let mut shown = path.display().to_string();
            if let Some(home) = std::env::var_os("HOME").map(|h| h.to_string_lossy().into_owned())
                && !home.is_empty()
                && let Some(rest) = shown.strip_prefix(&home)
            {
                shown = format!("~{rest}");
            }
            ui.label(
                RichText::new(lang::trf!(
                    "Enregistrée dans le catalogue « {TITLE} » ({shown}), au format XTrackCAD",
                    "Saved in the catalogue “My pieces” ({shown}), in XTrackCAD format",
                    "Gespeichert im Katalog „Meine Teile“ ({shown}), im XTrackCAD-Format"
                ))
                .small()
                .color(pal.text_weak),
            );
        }
        action
    }

    /// Every scale of the catalogues on offer, the current one first.
    fn known_scales(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![self.designer.design.scale.clone()];
        for e in &self.cat.lib.entries {
            for s in &e.scales {
                if !v.contains(s) {
                    v.push(s.clone());
                }
            }
        }
        v[1..].sort();
        v
    }
}

enum Action {
    Save,
    SaveAndPlace,
    Delete(String),
    Cancel,
}

/// Overall size, track lengths and smallest radius of a part.
fn sizes_text(p: &PartDef) -> String {
    let size = p.bounds().size();
    let mut s = if size.y < 0.5 {
        lang::trf!("Encombrement {}", "Overall size {}", "Gesamtgröße {0}", model::units::small(size.x))
    } else {
        lang::trf!(
            "Encombrement {} × {}",
            "Overall size {} × {}",
            "Gesamtgröße {0} × {1}",
            model::units::small(size.x),
            model::units::small(size.y)
        )
    };
    let mut seen: Vec<&str> = Vec::new();
    for r in &p.routes {
        let name = route_fr(&r.name, p.routes.len());
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let len: f64 = r.segments.iter().filter_map(|&i| p.segments.get(i)).map(|s| s.length()).sum();
        s += &format!("  ·  {name} {}", model::units::small(len));
    }
    if let Some(r) = p.min_radius() {
        s += &lang::trf!(
            "  ·  rayon mini {}",
            "  ·  smallest radius {}",
            "  ·  kleinster Radius {0}",
            model::units::small(r)
        );
    }
    s
}

/// The part drawn to fit `rect`, with its ends numbered and a scale bar.
fn preview(ui: &Ui, rect: Rect, p: &PartDef, pal: &crate::theme::Palette) {
    let painter = ui.painter().with_clip_rect(rect);
    let mut cam = Camera::new();
    cam.viewport = rect;
    cam.fit(p.bounds().expand(catalog::gauge_mm(&p.scale) * 1.5), 34.0);
    render::draw_part(&painter, &cam, p, &Pose::IDENTITY, &PartLook::NORMAL, pal);
    for (i, e) in p.ends.iter().enumerate() {
        render::draw_open_end(&painter, &cam, e, false, 0.0, pal);
        let dir = Vec2::from_angle(e.heading);
        let at = cam.to_screen(e.pos) + egui::vec2(dir.x as f32, -dir.y as f32) * 16.0;
        painter.text(at, Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(12.0), pal.accent);
    }
    // a scale bar: the largest round length under a third of the width
    let max_mm = rect.width() as f64 / 3.0 / cam.scale;
    let bar = [10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0].into_iter().rev().find(|&m| m <= max_mm).unwrap_or(10.0);
    let y = rect.max.y - 12.0;
    let x0 = rect.min.x + 12.0;
    let x1 = x0 + cam.len(bar);
    let s = Stroke::new(1.5, pal.text_weak);
    painter.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], s);
    painter.line_segment([egui::pos2(x0, y - 4.0), egui::pos2(x0, y + 1.0)], s);
    painter.line_segment([egui::pos2(x1, y - 4.0), egui::pos2(x1, y + 1.0)], s);
    let label = if bar >= 10.0 { model::units::len(bar) } else { model::units::small(bar) };
    painter.text(egui::pos2(x1 + 6.0, y - 2.0), Align2::LEFT_CENTER, label, FontId::proportional(11.0), pal.text_weak);
}
