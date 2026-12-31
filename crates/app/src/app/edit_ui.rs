//! The « Édition » menu and what it starts: copy and paste, selection by what is joined,
//! groups, bringing two tracks together, the ruler, notes and pictures of the view.

use super::decor_mode::DecorTool;
use super::{Mode, RailApp, ToastKind, bold, keys, plural};
use crate::library::fr;
use egui::{Align2, Color32, FontId, Rect, RichText, Stroke, Ui, Vec2 as UVec2};
use geom::Vec2;
use model::units::Units;
use model::{EndRef, Layout, PartId};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Frames the system may take to hand over its clipboard.
const PASTE_WAIT: u8 = 5;

#[derive(Default)]
pub struct EditUi {
    /// Frames left for the clipboard asked for from the menu to come: it may hold nothing.
    pasting: u8,
    /// Points clicked with the ruler: a distance, then an angle.
    pub ruler: Option<Vec<Vec2>>,
    /// Waiting for a click on the end of the track to bring to the active end.
    pub bring: bool,
    /// Free end under the last right click.
    pub context_end: Option<EndRef>,
    pub notes: bool,
    pub prefs: bool,
    angle: f64,
    /// Picture being taken: where it goes, and frames drawn without the buttons over the view.
    pub picture: Option<(PathBuf, u8)>,
    /// A picture larger than the screen: what is asked, then the work.
    pub picture_form: Option<super::big_picture::Form>,
    pub big: Option<super::big_picture::Big>,
    pub poster: Option<(PathBuf, u8)>,
    /// Where the window's image arrives.
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl EditUi {
    /// Ask for the window's image; it comes a frame or two later.
    pub fn take_shot(&self, ctx: &egui::Context) {
        let slot = self.shot.clone();
        slot.lock().unwrap().take();
        let done = egui::ScreenshotCallback::new(move |image| *slot.lock().unwrap() = Some(image));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(done));
    }

    pub fn shot(&self) -> Option<Arc<egui::ColorImage>> {
        self.shot.lock().unwrap().take()
    }

    pub fn taking_picture(&self) -> bool {
        self.picture.is_some() || self.big.is_some() || self.poster.is_some()
    }
}

impl RailApp {
    pub(super) fn edit_menu(&mut self, ui: &mut Ui) {
        let build = self.mode == Mode::Build;
        let some = build && !self.selection.is_empty();
        let track = build && !self.layout.parts.is_empty();
        let item = |ui: &mut Ui, on: bool, title: &str, key: &str| {
            let b = egui::Button::new(title).shortcut_text(keys(key)).min_size(UVec2::new(270.0, 0.0));
            let r = ui.add_enabled(on, b);
            if r.clicked() {
                ui.close();
            }
            r.clicked()
        };
        if !build {
            ui.label(
                RichText::new(lang::tr!(
                    "Pour modifier la voie, passez en mode Construire.",
                    "To change the track, go to Build mode.",
                    "Um Gleise zu ändern, wechseln Sie in den Modus Bauen."
                ))
                .small()
                .color(self.pal.text_weak),
            );
        }
        if item(ui, some, lang::tr!("Couper", "Cut", "Ausschneiden"), "⌘X") {
            self.copy_selection(ui.ctx());
            self.delete_selection();
        }
        if item(ui, some, lang::tr!("Copier", "Copy", "Kopieren"), "⌘C") {
            self.copy_selection(ui.ctx());
        }
        if item(ui, build && !self.table_editing(), lang::tr!("Coller", "Paste", "Einfügen"), "⌘V") {
            // the system's clipboard, as with the keys: the copy may be from before the program was last closed
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            self.edit_ui.pasting = PASTE_WAIT;
        }
        if item(ui, some, lang::tr!("Dupliquer", "Duplicate", "Duplizieren"), "⌘D") {
            self.duplicate_selection();
        }
        if item(
            ui,
            !self.layout.parts.is_empty(),
            lang::tr!("Trouver une pièce…", "Find a piece…", "Teil suchen…"),
            "⌘F",
        ) {
            self.open_finder();
        }
        ui.separator();
        let mut select = None;
        if item(ui, track, lang::tr!("Tout sélectionner", "Select all", "Alles auswählen"), "⌘A") {
            select = Some(self.layout.usable_parts());
        }
        if item(ui, some, lang::tr!("Toute la voie raccordée", "All connected track", "Alle verbundenen Gleise"), "") {
            select = Some(self.layout.connected(&self.selection));
        }
        if item(ui, track, lang::tr!("Inverser la sélection", "Invert the selection", "Auswahl umkehren"), "") {
            let sel = &self.selection;
            select = Some(self.layout.parts.iter().map(|p| p.id).filter(|id| !sel.contains(id)).collect());
        }
        if item(ui, track, lang::tr!("Pièces isolées", "Pieces on their own", "Einzelne Teile ohne Anschluss"), "") {
            select = Some(self.layout.isolated());
        }
        if self.layout.layers.len() > 1
            && item(
                ui,
                track,
                lang::tr!("Pièces du calque actif", "Pieces of the active layer", "Teile der aktiven Ebene"),
                "",
            )
        {
            let layer = self.layout.current_layer;
            select = Some(self.layout.parts.iter().filter(|p| p.layer == layer).map(|p| p.id).collect());
        }
        if let Some(mut ids) = select {
            // locked and hidden track stays out of reach
            let usable = self.layout.usable_parts();
            ids.retain(|id| usable.contains(id));
            let n = ids.len();
            self.selection = ids;
            self.notify(
                lang::trf!(
                    "{n} pièce{0} sélectionnée{0}",
                    "{n} piece{0} selected",
                    "{n} [[Teil|Teile]] ausgewählt{0:.0}",
                    plural(n)
                ),
                ToastKind::Info,
            );
        }
        ui.separator();
        if item(ui, build && self.selection.len() > 1, lang::tr!("Grouper", "Group", "Gruppieren"), "⌘G") {
            self.group_selection();
        }
        let grouped = self.layout.parts.iter().any(|p| p.group.is_some() && self.selection.contains(&p.id));
        if item(ui, some && grouped, lang::tr!("Dégrouper", "Ungroup", "Gruppe auflösen"), "⇧⌘G") {
            self.ungroup_selection();
        }
        for (label, front) in [
            (lang::tr!("Voie au premier plan", "Track to front", "Gleis nach vorn"), true),
            (lang::tr!("Voie à l'arrière-plan", "Track to back", "Gleis nach hinten"), false),
        ] {
            if item(ui, some, label, "") {
                let ids = self.selection.clone();
                self.edit(|l| l.restack(&ids, front));
            }
        }
        if item(
            ui,
            some,
            lang::tr!("Aligner la sélection sur…", "Align the selection with…", "Auswahl ausrichten an…"),
            "",
        ) {
            self.start_align();
        }
        if item(ui, track, lang::tr!("Changer d'échelle…", "Change scale…", "Baugröße ändern…"), "") {
            self.start_scale();
        }
        if item(
            ui,
            track,
            lang::tr!(
                "Amener une voie à l'extrémité active…",
                "Bring a track to the active end…",
                "Gleis zum aktiven Ende holen…"
            ),
            "",
        ) {
            self.start_bring();
        }
        if item(
            ui,
            build,
            lang::tr!(
                "Mesurer une distance ou un angle",
                "Measure a distance or an angle",
                "Abstand oder Winkel messen"
            ),
            "J",
        ) {
            self.toggle_ruler();
        }
    }

    // ------------------------------------------------------------------ copy, paste, groups

    pub(super) fn copy_selection(&mut self, ctx: &egui::Context) {
        if self.selection.is_empty() {
            return;
        }
        let clip = self.layout.extract(&self.selection);
        // as text, so that it can still be pasted once the program was closed and opened again
        ctx.copy_text(clip.to_json());
        let n = clip.parts.len();
        self.notify(
            lang::trf!("{n} pièce{0} copiée{0}", "{n} piece{0} copied", "{n} [[Teil|Teile]] kopiert{0:.0}", plural(n)),
            ToastKind::Info,
        );
    }

    /// Paste under the pointer, or a little beside the original.
    pub(super) fn paste(&mut self, clip: &Layout) {
        let b = clip.bounds();
        let by = match self.pointer_world.filter(|_| !self.view3d.on) {
            Some(p) => p - b.center(),
            None => Vec2::new(60.0, -60.0),
        };
        self.selection = self.edit(|l| l.insert(clip, by));
        self.build.active_end = None;
        self.build.last_attach = None;
    }

    pub(super) fn duplicate_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let clip = self.layout.extract(&self.selection);
        self.selection = self.edit(|l| l.insert(&clip, Vec2::new(60.0, -60.0)));
    }

    pub(super) fn group_selection(&mut self) {
        if self.selection.len() > 1 {
            let ids = self.selection.clone();
            self.edit(|l| l.group(&ids));
            self.notify(
                lang::trf!(
                    "{} pièces groupées : un clic les prend toutes",
                    "{} pieces grouped: one click takes them all",
                    "{0} [[Teil|Teile]] gruppiert: Ein Klick nimmt alle",
                    ids.len()
                ),
                ToastKind::Info,
            );
        }
    }

    pub(super) fn ungroup_selection(&mut self) {
        let ids = self.selection.clone();
        self.edit(|l| l.ungroup(&ids));
    }

    /// Build-mode keys of this file. The system sends copy, cut and paste as events of their own.
    pub(super) fn edit_shortcuts(&mut self, ctx: &egui::Context) {
        let (mut copy, mut cut, mut paste) = (false, false, None);
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Copy => copy = true,
                    egui::Event::Cut => cut = true,
                    egui::Event::Paste(t) => paste = Some(t.clone()),
                    _ => {}
                }
            }
        });
        if copy || cut {
            self.copy_selection(ctx);
        }
        if cut {
            self.delete_selection();
        }
        if let Some(clip) = paste.and_then(|t| Layout::from_json(&t).ok()).filter(|l| !l.parts.is_empty()) {
            self.edit_ui.pasting = 0;
            self.paste(&clip);
        } else if self.edit_ui.pasting > 0 {
            self.edit_ui.pasting -= 1;
            ctx.request_repaint();
            if self.edit_ui.pasting == 0 {
                self.notify(
                    lang::tr!(
                        "Rien à coller : copiez d'abord de la voie",
                        "Nothing to paste: copy some track first",
                        "Nichts einzufügen: Kopieren Sie zuerst Gleise"
                    ),
                    ToastKind::Info,
                );
            }
        }
        let (cmd, none) = (egui::Modifiers::COMMAND, egui::Modifiers::NONE);
        let take = |m: egui::Modifiers, k: egui::Key| ctx.input_mut(|i| i.consume_key(m, k));
        if take(cmd | egui::Modifiers::SHIFT, egui::Key::G) {
            self.ungroup_selection();
        }
        if take(cmd, egui::Key::G) {
            self.group_selection();
        }
        if take(cmd, egui::Key::D) {
            self.duplicate_selection();
        }
        if take(none, egui::Key::J) {
            self.toggle_ruler();
        }
        // nudge
        if !self.selection.is_empty() {
            let step = if ctx.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
            let mut d = Vec2::ZERO;
            ctx.input_mut(|i| {
                for (k, v) in [
                    (egui::Key::ArrowLeft, Vec2::new(-1.0, 0.0)),
                    (egui::Key::ArrowRight, Vec2::new(1.0, 0.0)),
                    (egui::Key::ArrowUp, Vec2::new(0.0, 1.0)),
                    (egui::Key::ArrowDown, Vec2::new(0.0, -1.0)),
                ] {
                    if i.consume_key(i.modifiers, k) {
                        d = d + v * step;
                    }
                }
            });
            if d.length() > 0.0 {
                let ids = self.selection.clone();
                self.edit_field(ctx, "nudge", |l| l.translate(&ids, d));
                self.build.last_attach = None;
            }
        }
    }

    /// Turn the selection by a typed angle.
    pub(super) fn angle_field(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(crate::library::num(&mut self.edit_ui.angle).range(-360.0..=360.0).speed(0.5).suffix("°"));
            if ui
                .button(lang::tr!("Pivoter", "Turn", "Drehen"))
                .on_hover_text(lang::tr!("Positif : vers la gauche", "Positive: to the left", "Positiv: nach links"))
                .clicked()
                && self.edit_ui.angle != 0.0
            {
                self.rotate_selection(self.edit_ui.angle.to_radians());
            }
        });
    }

    // ------------------------------------------------------------------ bring two tracks together

    fn start_bring(&mut self) {
        self.view3d.on = false;
        if self.build.active_end.is_none() {
            self.notify(
                lang::tr!(
                    "Cliquez d'abord le point orange où la voie doit arriver",
                    "First click the orange dot the track should reach",
                    "Klicken Sie zuerst den orangen Punkt an, zu dem das Gleis soll"
                ),
                ToastKind::Info,
            );
            return;
        }
        self.edit_ui.bring = true;
    }

    /// Move the track of this free end to the active end.
    pub(super) fn bring_here(&mut self, end: EndRef) {
        self.edit_ui.bring = false;
        let Some(to) = self.build.active_end else { return };
        // tried on a copy first: a refusal must leave no undo step
        match self.layout.clone().bring(end, to) {
            Ok(_) => {
                self.edit(|l| l.bring(end, to)).ok();
                self.build.active_end = None;
                self.build.last_attach = None;
                self.notify(lang::tr!("Raccordé ✔", "Connected ✔", "Verbunden ✔"), ToastKind::Success);
            }
            Err(e) => self.notify(e, ToastKind::Info),
        }
    }

    // ------------------------------------------------------------------ ruler

    pub(super) fn toggle_ruler(&mut self) {
        self.edit_ui.ruler = if self.edit_ui.ruler.is_some() { None } else { Some(Vec::new()) };
        if self.edit_ui.ruler.is_some() {
            self.flex.on = false;
            self.flex.from = None;
            self.view3d.on = false;
        }
    }

    pub(super) fn ruler_click(&mut self, at: Vec2) {
        let at = self.snap_point(at);
        if let Some(pts) = &mut self.edit_ui.ruler {
            if pts.len() == 3 {
                pts.clear();
            }
            pts.push(at);
        }
    }

    pub(super) fn draw_ruler(&self, painter: &egui::Painter, pointer: Option<Vec2>) {
        let Some(pts) = &self.edit_ui.ruler else { return };
        let pal = self.pal;
        let mut line = pts.clone();
        if line.len() < 3
            && let Some(p) = pointer
        {
            line.push(self.snap_point(p));
        }
        let on: Vec<_> = line.iter().map(|p| self.cam.to_screen(*p)).collect();
        painter.add(egui::Shape::line(on.clone(), Stroke::new(2.0, pal.accent)));
        for p in &on {
            painter.circle(*p, 4.0, pal.card, Stroke::new(2.0, pal.accent));
        }
        let tag = |at: egui::Pos2, text: String| {
            let g = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::WHITE);
            let r = Align2::CENTER_CENTER.anchor_size(at, g.size()).expand2(UVec2::new(7.0, 4.0));
            painter.rect_filled(r, 6.0, pal.accent);
            painter.galley(r.min + UVec2::new(7.0, 4.0), g, Color32::WHITE);
        };
        for (w, s) in line.windows(2).zip(on.windows(2)) {
            let d = w[0].distance(w[1]);
            if d > 0.5 {
                tag(s[0].lerp(s[1], 0.5) + UVec2::new(0.0, -14.0), model::units::len(d));
            }
        }
        if let (Some(a), [p, q, ..]) = (ruler_angle(&line), &on[..]) {
            // the angle at the corner, or from the horizontal while there is a single line
            let at = if line.len() == 3 { *q } else { *p };
            tag(at + UVec2::new(0.0, 20.0), format!("{}°", fr(a, 1)));
        }
    }

    // ------------------------------------------------------------------ insert, notes, pictures

    pub(super) fn insert_file(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter(
            lang::tr!(
                "Réseaux (railplan, XTrackCAD)",
                "Layouts (railplan, XTrackCAD)",
                "Anlagen (railplan, XTrackCAD)"
            ),
            &["json", "xtc"],
        );
        if let Some(dir) = &self.settings.last_dir {
            d = d.set_directory(dir);
        }
        let Some(path) = d.pick_file() else { return };
        match Self::read_layout(&path) {
            Ok((l, _)) if l.parts.is_empty() && l.decor.is_empty() => {
                self.notify(
                    lang::tr!(
                        "Ce fichier ne contient rien à insérer",
                        "This file has nothing to insert",
                        "Diese Datei enthält nichts zum Einfügen"
                    ),
                    ToastKind::Info,
                );
            }
            Ok((l, _)) => self.insert_layout(&l),
            Err(e) => self.notify(
                lang::trf!("Ouverture impossible : {e}", "Cannot open: {e}", "Öffnen nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }

    /// Add another layout beside this one, selected and ready to be dragged into place.
    pub(super) fn insert_layout(&mut self, other: &Layout) {
        self.set_mode(Mode::Build);
        self.view3d.on = false;
        let (mine, theirs) = (self.layout.bounds(), other.bounds());
        let by = if self.layout.parts.is_empty() || theirs.is_empty() {
            Vec2::ZERO
        } else {
            Vec2::new(mine.max.x + 100.0 - theirs.min.x, mine.min.y - theirs.min.y)
        };
        let new: Vec<PartId> = self.edit(|l| l.insert(other, by));
        self.selection = new;
        self.fit_pending = true;
        self.notify(
            lang::tr!(
                "Réseau inséré à côté du vôtre : glissez-le pour le raccorder",
                "Layout inserted beside yours: drag it to connect it",
                "Anlage neben Ihrer eingefügt: Ziehen Sie sie zum Verbinden heran"
            ),
            ToastKind::Success,
        );
    }

    pub(super) fn notes_window(&mut self, ctx: &egui::Context) {
        let mut open = self.edit_ui.notes;
        if !open {
            return;
        }
        egui::Window::new(lang::tr!("Notes du projet", "Project notes", "Projektnotizen"))
            .open(&mut open)
            .collapsible(false)
            .default_size([460.0, 300.0])
            .show(ctx, |ui| {
                let mut text = self.layout.notes.clone();
                let field = egui::TextEdit::multiline(&mut text)
                    .hint_text(lang::tr!(
                        "Idées, choses à acheter, câblage… Les notes sont enregistrées avec le réseau.",
                        "Ideas, things to buy, wiring… The notes are saved with the layout.",
                        "Ideen, Einkäufe, Verkabelung… Die Notizen werden mit der Anlage gespeichert."
                    ))
                    .desired_rows(14)
                    .desired_width(f32::INFINITY);
                if egui::ScrollArea::vertical().show(ui, |ui| ui.add(field)).inner.changed() {
                    self.edit_field(ui.ctx(), "notes", |l| l.notes = text);
                }
            });
        self.edit_ui.notes &= open;
    }

    /// Change the language of the interface. The names railplan itself gave to an empty layout follow.
    pub(super) fn set_lang(&mut self, l: lang::Lang) {
        let old = Layout::default();
        lang::set(l);
        self.settings.lang = Some(l);
        let new = Layout::default();
        if self.layout.name == old.name {
            self.layout.name = new.name;
        }
        for (x, (a, b)) in self.layout.layers.iter_mut().zip(old.layers.iter().zip(&new.layers)) {
            if x.name == a.name {
                x.name = b.name.clone();
            }
        }
        self.toast = None;
    }

    pub(super) fn prefs_window(&mut self, ctx: &egui::Context) {
        if !self.edit_ui.prefs {
            return;
        }
        let mut open = true;
        let weak = self.pal.text_weak;
        egui::Window::new(lang::tr!("Préférences", "Preferences", "Einstellungen"))
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(470.0);
                egui::Grid::new("prefs").num_columns(2).spacing([18.0, 12.0]).show(ui, |ui| {
                    // in every language, for whoever cannot read the current one
                    ui.label("Langue / Language / Sprache");
                    ui.horizontal(|ui| {
                        for (l, name) in lang::Lang::ALL {
                            if ui.add(egui::Button::selectable(lang::get() == l, name)).clicked() {
                                self.set_lang(l);
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(lang::tr!("Longueurs", "Lengths", "Längen"));
                    ui.horizontal(|ui| {
                        for (u, name) in [
                            (Units::Metric, lang::tr!("Centimètres", "Centimetres", "Zentimeter")),
                            (Units::Inches, lang::tr!("Pouces", "Inches", "Zoll")),
                        ] {
                            ui.selectable_value(&mut self.settings.units, u, name);
                        }
                    });
                    ui.end_row();

                    ui.label(lang::tr!("Grille d'accrochage", "Snap grid", "Fangraster"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.settings.grid.on, lang::tr!("Activée", "On", "Ein"));
                        ui.add(crate::library::len_field(&mut self.settings.grid.step, 1.0..=1000.0));
                        let ready: [f64; 3] = match self.settings.units {
                            Units::Metric => [10.0, 50.0, 100.0],
                            Units::Inches => [25.4, 50.8, 152.4],
                        };
                        for mm in ready {
                            if ui.small_button(model::units::bare(mm)).on_hover_text(model::units::len(mm)).clicked() {
                                self.settings.grid.step = mm;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.vertical(|ui| {
                        for t in [
                            lang::tr!(
                                "Les pièces et le décor s'y alignent.",
                                "Pieces and scenery line up with it.",
                                "Teile und Landschaft richten sich daran aus."
                            ),
                            lang::tr!(
                                "Les raccords de voie restent prioritaires.",
                                "Track joints still come first.",
                                "Gleisverbindungen haben weiterhin Vorrang."
                            ),
                        ] {
                            ui.label(RichText::new(t).small().color(weak));
                        }
                    });
                    ui.end_row();

                    ui.label(lang::tr!("Taille de l'interface", "Size of the interface", "Größe der Oberfläche"));
                    ui.horizontal(|ui| {
                        for (z, name) in [
                            (0.85, lang::tr!("Petite", "Small", "Klein")),
                            (1.0, lang::tr!("Normale", "Normal", "Normal")),
                            (1.2, lang::tr!("Grande", "Large", "Groß")),
                            (1.45, lang::tr!("Très grande", "Very large", "Sehr groß")),
                        ] {
                            let on = (ctx.zoom_factor() - z).abs() < 0.01;
                            if ui.add(egui::Button::selectable(on, name)).clicked() {
                                ctx.set_zoom_factor(z);
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(lang::tr!("Voie flexible", "Flexible track", "Flexgleis"));
                    self.ease_choice(ui);
                    ui.end_row();

                    ui.label(lang::tr!("Clic sur une pièce", "Click on a piece", "Klick auf ein Teil"));
                    let habits = &mut self.settings.habits;
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut habits.click_adds,
                            false,
                            lang::tr!("La choisit seule", "Chooses it alone", "Wählt nur dieses"),
                        );
                        ui.selectable_value(
                            &mut habits.click_adds,
                            true,
                            lang::tr!("L'ajoute au choix", "Adds it", "Nimmt es zur Auswahl hinzu"),
                        )
                        .on_hover_text(super::keys(lang::tr!(
                            "⇧ fait l'inverse",
                            "⇧ does the opposite",
                            "⇧ bewirkt das Gegenteil"
                        )));
                    });
                    ui.end_row();
                    ui.label(lang::tr!("Clic dans le vide", "Click beside", "Klick daneben"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut habits.keep_selection,
                            false,
                            lang::tr!("Désélectionne", "Deselects", "Hebt die Auswahl auf"),
                        );
                        ui.selectable_value(
                            &mut habits.keep_selection,
                            true,
                            lang::tr!("Ne change rien", "Changes nothing", "Ändert nichts"),
                        );
                    });
                    ui.end_row();
                    ui.label(lang::tr!("Après un dessin", "After drawing", "Nach dem Zeichnen"));
                    ui.horizontal(|ui| {
                        let all = DecorTool::DRAWING.iter().fold(0, |a, t| a | t.bit());
                        let mask = &mut habits.arrow_after;
                        let text = DecorTool::Text.bit();
                        let keep = lang::tr!("Garder l'outil", "Keep the tool", "Werkzeug behalten");
                        ui.selectable_value(mask, text, keep).on_hover_text(lang::tr!(
                            "Sauf pour un texte, qu'on tape aussitôt",
                            "Except for a text, which is typed at once",
                            "Außer beim Text, den man gleich eintippt"
                        ));
                        let back = lang::tr!("Revenir à la sélection", "Back to selection", "Zurück zur Auswahl");
                        ui.selectable_value(mask, all, back);
                        ui.menu_button("…", |ui| {
                            ui.label(RichText::new(back).small().color(weak));
                            for (tool, name, ..) in DecorTool::all().into_iter().filter(|t| t.0.bit() != 0) {
                                let mut on = *mask & tool.bit() != 0;
                                if ui.checkbox(&mut on, name).changed() {
                                    *mask ^= tool.bit();
                                }
                            }
                        })
                        .response
                        .on_hover_text(lang::tr!(
                            "Outil par outil",
                            "Tool by tool",
                            "Je Werkzeug"
                        ));
                    });
                    ui.end_row();
                });
                let title = lang::tr!("Couleurs du plan", "Colours of the plan", "Farben des Plans");
                egui::CollapsingHeader::new(title).show(ui, |ui| self.colour_rows(ui));
            });
        self.edit_ui.prefs &= open;
    }

    pub(super) fn ease_choice(&mut self, ui: &mut Ui) {
        let mut ease = self.settings.ease();
        ui.horizontal(|ui| {
            ui.label(lang::tr!("Transitions", "Transitions", "Übergangsbögen")).on_hover_text(lang::tr!(
                "La courbe se serre peu à peu au lieu de changer d'un coup : les trains y entrent sans à-coup",
                "The curve tightens little by little instead of all at once: trains enter it smoothly",
                "Der Bogen wird nach und nach enger statt auf einmal: Züge fahren ruhig hinein"
            ));
            for e in model::flex::Ease::ALL {
                ui.selectable_value(&mut ease, e, e.label());
            }
        });
        if ease != self.settings.ease() {
            self.settings.ease = Some(ease);
        }
    }

    /// One colour after the other, for the theme in use.
    fn colour_rows(&mut self, ui: &mut Ui) {
        let dark = usize::from(self.settings.dark);
        let mut change = None;
        let mut now = self.pal;
        egui::Grid::new("colours").num_columns(4).spacing([14.0, 8.0]).show(ui, |ui| {
            for (k, (name, c)) in now.plan().into_iter().enumerate() {
                ui.label(crate::theme::Palette::plan_label(name));
                let mut rgb = [c.r(), c.g(), c.b()];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    change = Some((name, rgb));
                }
                if k % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if let Some((name, rgb)) = change {
            self.settings.colors[dark].insert(name.to_owned(), rgb);
            self.apply_theme(ui.ctx());
        }
        ui.horizontal(|ui| {
            let changed = !self.settings.colors[dark].is_empty();
            let b = egui::Button::new(lang::tr!("Couleurs d'origine", "Original colours", "Ursprüngliche Farben"));
            if ui.add_enabled(changed, b).clicked() {
                self.settings.colors[dark].clear();
                self.apply_theme(ui.ctx());
            }
            let t = if dark == 1 {
                lang::tr!("pour le thème sombre", "for the dark theme", "für das dunkle Design")
            } else {
                lang::tr!("pour le thème clair", "for the light theme", "für das helle Design")
            };
            ui.label(RichText::new(t).small().color(self.pal.text_weak));
        });
    }

    pub(super) fn apply_theme(&mut self, ctx: &egui::Context) {
        self.pal = crate::theme::palette(self.settings.dark, &self.settings.colors);
        crate::theme::apply(ctx, &self.pal);
    }

    pub(super) fn picture_path(&self) -> Option<PathBuf> {
        let mut d = rfd::FileDialog::new()
            .set_file_name(format!("{}.png", self.layout.name))
            .add_filter(lang::tr!("Image PNG", "PNG picture", "PNG-Bild"), &["png"]);
        if let Some(dir) = &self.settings.last_dir {
            d = d.set_directory(dir);
        }
        d.save_file()
    }

    pub(super) fn picture_dialog(&mut self) {
        self.edit_ui.picture = self.picture_path().map(|p| (p, 0));
    }

    /// Take the picture asked for: a frame without buttons, then the window's image cut to the view.
    pub(super) fn picture_step(&mut self, ctx: &egui::Context, view: Rect) {
        let Some((_, frames)) = &mut self.edit_ui.picture else { return };
        ctx.request_repaint();
        *frames = frames.saturating_add(1);
        if *frames == 2 {
            self.edit_ui.take_shot(ctx);
        }
        let shot = self.edit_ui.shot();
        let Some((path, frames)) = &self.edit_ui.picture else { return };
        let result = match shot {
            Some(image) => {
                let cut = image.region(&view, Some(ctx.pixels_per_point()));
                let [w, h] = cut.resolution();
                image::save_buffer(path, cut.as_raw(), w as u32, h as u32, image::ColorType::Rgba8)
                    .map_err(|e| e.to_string())
            }
            None if *frames > 120 => Err(lang::tr!(
                "le système n'a pas fourni l'image",
                "the system did not provide the picture",
                "das System hat kein Bild geliefert"
            )
            .to_owned()),
            None => return,
        };
        self.edit_ui.picture = None;
        match result {
            Ok(()) => {
                self.notify(lang::tr!("Image enregistrée", "Picture saved", "Bild gespeichert"), ToastKind::Success)
            }
            Err(e) => self.notify(
                lang::trf!("Image impossible : {e}", "Cannot make the picture: {e}", "Bild nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }

    // ------------------------------------------------------------------ prices

    /// Unit price of an article, kept for every layout.
    pub(super) fn price_field(&mut self, ui: &mut Ui, article: &str) {
        let mut v = self.settings.price(article).unwrap_or(0.0);
        let field = crate::library::num(&mut v)
            .range(0.0..=100_000.0)
            .speed(0.05)
            .custom_formatter(|v, _| if v == 0.0 { "—".into() } else { format!("{} €", fr(v, 2)) });
        if ui
            .add(field)
            .on_hover_text(lang::tr!(
                "Prix à l'unité, à saisir une fois : il est retenu",
                "Unit price, typed once: it is remembered",
                "Stückpreis, nur einmal einzugeben: Er wird gemerkt"
            ))
            .changed()
        {
            if v > 0.0 {
                self.settings.prices.insert(article.to_owned(), v);
            } else {
                self.settings.prices.remove(article);
                if article.starts_with(model::FLEX_SYSTEM) {
                    self.settings.prices.remove(model::FLEX_SYSTEM);
                }
            }
        }
    }

    /// Total of what is priced, and how many lines have no price yet.
    pub(super) fn total_label(&self, ui: &mut Ui, lines: &[(String, usize)]) {
        let price = |a: &String| self.settings.price(a);
        let total: f64 = lines.iter().filter_map(|(a, n)| Some(price(a)? * *n as f64)).sum();
        let missing = lines.iter().filter(|(a, _)| price(a).is_none()).count();
        if total > 0.0 {
            ui.label(bold(lang::trf!("Total : {} €", "Total: €{}", "Summe: {0} €", fr(total, 2))));
            if missing > 0 {
                let t = lang::trf!(
                    "sans {missing} référence{0} dont le prix manque",
                    "without {missing} article{0} whose price is missing",
                    "ohne {missing} Artikel, deren Preis fehlt{0:.0}",
                    plural(missing)
                );
                ui.label(RichText::new(t).small().color(self.pal.warn));
            }
        }
    }
}

/// Degrees: between the two legs of three points, or of one line from the horizontal.
fn ruler_angle(p: &[Vec2]) -> Option<f64> {
    let far = |a: Vec2, b: Vec2| a.distance(b) > 0.5;
    match p {
        [a, b] if far(*a, *b) => Some((*b - *a).angle().to_degrees()),
        [a, b, c] if far(*a, *b) && far(*b, *c) => {
            Some(geom::angle_diff((*a - *b).angle(), (*c - *b).angle()).to_degrees())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ruler_measures_angles() {
        let v = Vec2::new;
        assert!((ruler_angle(&[v(0.0, 0.0), v(10.0, 10.0)]).unwrap() - 45.0).abs() < 1e-9);
        assert!((ruler_angle(&[v(10.0, 0.0), v(0.0, 0.0), v(0.0, 5.0)]).unwrap() - 90.0).abs() < 1e-9);
        assert_eq!(ruler_angle(&[v(1.0, 1.0)]), None);
    }
}
