//! The railplan window: catalogue (left), canvas (centre), inspector (right).

use crate::camera::Camera;
use crate::fonts::bold;
use crate::library::Named as _;
use crate::library::{Library, describe};
use crate::render::{self, PartLook};
use crate::theme::{self, Palette};
use catalog::{PartDef, PartKind};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Key, Layout as ULayout, Margin, Modifiers, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2 as UVec2,
};
use geom::{Bounds, Pose, Vec2};
use model::network::Step;
use model::templates::{self, Template};
use model::{Analysis, EndRef, History, Layout, PartId};
use operate::{Mode, Tool};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

const SNAP_PX: f64 = 18.0;
const SNAP_ANGLE: f64 = 0.35;
const ROTATE_STEP: f64 = std::f64::consts::PI / 12.0; // 15°

/// What a drag does in Décor mode.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DecorDrag {
    Create {
        start: Vec2,
    },
    Move {
        moved: bool,
        grab: Vec2,
    },
    /// A point of the chosen item.
    Handle {
        index: usize,
    },
    Background {
        moved: bool,
        last: Vec2,
    },
    Pan,
    /// Turning what is chosen; the rest is in `RailApp::turn`.
    Turn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportFormat {
    Pdf,
    Svg,
    Dxf,
    Xtc,
}

impl ExportFormat {
    fn filter(self) -> (&'static str, &'static str) {
        match self {
            ExportFormat::Pdf => (
                lang::tr!(
                    "PDF à imprimer (A4, taille réelle)",
                    "PDF to print (A4, real size)",
                    "PDF zum Drucken (A4, Originalgröße)"
                ),
                "pdf",
            ),
            ExportFormat::Svg => (lang::tr!("Image SVG 1:1", "SVG picture 1:1", "SVG-Bild 1:1"), "svg"),
            ExportFormat::Dxf => (lang::tr!("Dessin DXF", "DXF drawing", "DXF-Zeichnung"), "dxf"),
            ExportFormat::Xtc => (lang::tr!("Réseau XTrackCAD", "XTrackCAD layout", "XTrackCAD-Anlage"), "xtc"),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    dark: bool,
    catalog: Option<String>,
    last_dir: Option<PathBuf>,
    /// Older settings: flexible track without transitions.
    #[serde(default, skip_serializing)]
    no_easements: bool,
    #[serde(default)]
    ease: Option<model::flex::Ease>,
    #[serde(default)]
    colors: theme::Chosen,
    #[serde(default)]
    habits: Habits,

    /// The user's rolling stock, kept across layouts.
    #[serde(default)]
    stock: model::stock::Inventory,

    /// The track the user already owns.
    #[serde(default)]
    owned: model::shelf::Shelf,

    /// Unit prices typed by the user, by article.
    #[serde(default)]
    prices: std::collections::BTreeMap<String, f64>,

    /// The language chosen; the system's until then.
    #[serde(default)]
    lang: Option<lang::Lang>,
    #[serde(default)]
    units: model::units::Units,
    #[serde(default)]
    grid: Grid,
    /// What the plan shows.
    #[serde(default)]
    show: arrange::Show,
    /// Paper to print on, by name; A4 when empty.
    #[serde(default)]
    paper: String,
}

impl Settings {
    /// Price typed for an article. Those of flexible track were once kept without their scale.
    fn price(&self, key: &str) -> Option<f64> {
        let old = || self.prices.get(model::FLEX_SYSTEM).filter(|_| key.starts_with(model::FLEX_SYSTEM));
        self.prices.get(key).or_else(old).copied()
    }

    fn ease(&self) -> model::flex::Ease {
        use model::flex::Ease;
        self.ease.unwrap_or(if self.no_easements { Ease::None } else { Ease::Normal })
    }
}

/// How the mouse behaves, for those who are used to something else.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Habits {
    /// A click adds to the selection instead of replacing it.
    click_adds: bool,
    /// A click beside everything leaves the selection alone.
    keep_selection: bool,
    /// Drawing tools that give way to the arrow once something is drawn, one bit each.
    arrow_after: u32,
}

impl Default for Habits {
    fn default() -> Self {
        // a text is typed at once: its tool has done its work
        Habits { click_adds: false, keep_selection: false, arrow_after: decor_mode::DecorTool::Text.bit() }
    }
}

/// The grid that holds what is moved and drawn.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Grid {
    on: bool,
    /// Millimetres between two lines.
    step: f64,
}

impl Default for Grid {
    fn default() -> Self {
        Grid { on: false, step: 50.0 }
    }
}

/// The joint the last placed part hangs from, so Tab can flip it.
#[derive(Clone, Copy)]
struct LastAttach {
    part: PartId,
    via: usize,
    target: Pose,
}

enum Drag {
    /// `grab`: from the first end of what is moved to the pointer.
    Move {
        moved: bool,
        snap: Option<Pose>,
        grab: Vec2,
    },
    Pan,
    /// Turning what is chosen; the rest is in `RailApp::turn`.
    Turn,
    Box {
        start: Pos2,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum ToastKind {
    Info,
    Success,
    Error,
}

/// What waits for the answer about unsaved changes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Leave {
    Quit,
    New,
    Open,
    /// One of the examples, by its place in the list.
    Example(usize),
    /// The file named when the program was started.
    Named,
}

/// Unsaved work, kept aside in case the program stops without asking (⌘Q, crash, power cut).
#[derive(serde::Serialize, serde::Deserialize)]
struct Draft {
    json: String,
    file: Option<PathBuf>,
}

pub struct RailApp {
    /// Its place among the windows that are open; none for a demonstration.
    window: Option<windows::Window>,
    pal: Palette,
    settings: Settings,

    /// The catalogues and what the panel shows of them.
    cat: catalogue::CatalogPanel,

    layout: Layout,
    history: History,
    rev: u64,
    /// What stands between the work and its file.
    saving: saving::Saving,
    analysis: Analysis,
    analysis_rev: u64,

    cam: Camera,
    fit_pending: bool,
    view3d: view3d::View3d,
    /// The view as last fitted, until it is moved.
    fitted: Option<Camera>,
    selection: Vec<PartId>,
    /// Laying track: where it goes on, and what the mouse holds.
    build: building::BuildUi,
    toast: Option<(String, f64, ToastKind)>,
    /// Started for a demonstration: leaves the user's draft alone.
    demo: bool,
    /// The field being edited and the revision it left, so that one edit is one undo step.
    field_edit: Option<(String, Option<egui::Id>, u64)>,
    show_help: bool,
    /// Window title last asked for.
    title: String,
    pointer_world: Option<Vec2>,

    // operating mode
    mode: Mode,
    /// Running trains: what moves, and what is chosen.
    run: operate::RunUi,
    stock: stock_ui::StockUi,
    ctl: control_ui::ControlUi,
    elec: power_ui::PowerUi,
    edit_ui: edit_ui::EditUi,
    film: Option<showcase::Film>,
    buttons: buttons::ButtonUi,
    recording: Option<recorder::Recording>,
    player: Option<recorder::Player>,
    finder: finder::Finder,
    examples: examples::Examples,
    report: report::Report,

    /// Heights mode: the heights computed, and the one being edited.
    relief: relief::ReliefUi,

    /// The flexible track tool.
    flex: flex_tool::FlexUi,
    shape: track_shape::ShapeUi,
    show_order: bool,
    shelf: shelf_ui::ShelfUi,

    /// Helix and parallel track being set up.
    forms: shaping_tools::ShapingUi,

    /// Scenery mode: the tool, what is chosen, and what the next item looks like.
    decor: decor_mode::DecorUi,
    turn: Option<turning::Turn>,
    arrange: arrange::Arrange,
    /// The background picture and its setting to scale.
    backdrop: decor_mode::BackdropUi,

    /// "Créer une pièce" window.
    designer: part_designer::PartDesigner,

    // table editing
    table_ui: table_edit::TableUi,
    // turntables and traversers
    table_form: tables::TableForm,
}

impl RailApp {
    #[cfg(test)]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::in_window(cc, None)
    }

    pub fn in_window(cc: &eframe::CreationContext<'_>, mut window: Option<windows::Window>) -> Self {
        // a demonstration neither reads nor changes what the user has set
        let demo = std::env::var_os("RAILPLAN_DEMO").is_some();
        let stored = cc.storage.filter(|_| !demo).and_then(|s| eframe::get_value(s, "settings"));
        let shared = window.as_ref().and_then(|w| w.read_settings());
        let settings: Settings = shared.or(stored).unwrap_or_default();
        if let Some(w) = &mut window {
            w.starts_with(&settings);
        }
        let asked = std::env::var("RAILPLAN_DEMO").unwrap_or_default();
        for (word, l) in [("english", lang::Lang::En), ("german", lang::Lang::De)] {
            if asked.split(',').any(|s| s == word) {
                lang::set(l);
            }
        }
        if let Some(l) = settings.lang {
            lang::set(l);
        } else if !demo && !cfg!(test) {
            lang::set(sys_locale::get_locale().map_or(lang::Lang::En, |l| lang::of_locale(&l)));
        }
        let pal = theme::palette(settings.dark, &settings.colors);
        crate::fonts::install(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, &pal);
        let lib = Library::scan();
        let cat_idx = settings
            .catalog
            .as_deref()
            .and_then(|t| lib.entries.iter().position(|e| e.title == t))
            .or_else(|| lib.find("Trix C-Track"))
            .or(if lib.entries.is_empty() { None } else { Some(0) });
        let mut app = RailApp {
            window,
            pal,
            settings,
            cat: catalogue::CatalogPanel::new(lib, cat_idx),
            layout: Layout::default(),
            history: History::default(),
            rev: 0,
            saving: Default::default(),
            analysis: Analysis::default(),
            analysis_rev: u64::MAX,
            cam: Camera::new(),
            fit_pending: true,
            view3d: Default::default(),
            fitted: None,
            selection: Vec::new(),
            build: Default::default(),
            toast: None,
            demo,
            field_edit: None,
            show_help: false,
            title: String::new(),
            pointer_world: None,
            mode: Mode::Build,
            run: Default::default(),
            stock: Default::default(),
            ctl: Default::default(),
            elec: Default::default(),
            edit_ui: Default::default(),
            film: None,
            buttons: Default::default(),
            recording: None,
            player: None,
            finder: Default::default(),
            examples: Default::default(),
            report: Default::default(),
            relief: Default::default(),
            flex: Default::default(),
            shape: Default::default(),
            show_order: false,
            shelf: Default::default(),
            forms: Default::default(),
            decor: Default::default(),
            turn: None,
            arrange: Default::default(),
            backdrop: Default::default(),
            designer: part_designer::PartDesigner::new(),

            table_ui: Default::default(),
            table_form: tables::TableForm::default(),
        };
        if app.cat.lib.entries.is_empty() {
            app.notify(
                lang::tr!(
                    "Aucun catalogue trouvé : ouvrez un fichier .xtp",
                    "No catalogue found: open an .xtp file",
                    "Kein Katalog gefunden: Öffnen Sie eine .xtp-Datei"
                ),
                ToastKind::Error,
            );
        }
        let named = std::env::args_os().skip(1).map(PathBuf::from).find(|p| p.is_file());
        let own = app.window.as_mut().and_then(|w| w.read_draft());
        // where it was kept before there were several windows
        let old = || cc.storage.and_then(|s| eframe::get_value::<Option<Draft>>(s, "draft")).flatten();
        let draft = own.or_else(old);
        app.begin(draft.filter(|_| !app.demo), named);
        if let Ok(demo) = std::env::var("RAILPLAN_DEMO") {
            app.demo(&demo);
        }
        app
    }

    /// Put the app in a known state at start-up (screenshots, manual QA).
    /// `RAILPLAN_DEMO=oval|siding|loop|build|dark` (comma-separated).
    fn demo(&mut self, spec: &str) {
        for step in spec.split(',') {
            match step.trim() {
                "oval" => self.apply_template(Template::Oval),
                "siding" => self.apply_template(Template::OvalWithSiding),
                "loop" => self.apply_template(Template::OvalWithPassingLoop),
                "dark" => {
                    self.settings.dark = true;
                    self.pal = theme::palette(true, &self.settings.colors);
                }
                "build" => {
                    for k in "SSCCCCCCSSG".chars() {
                        if let Some(d) = self.quick_part(k) {
                            self.place_part(d);
                        }
                    }
                }
                "showcase" => self.demo_showcase(),
                "semaphores" => self.layout.signal_look = model::SignalLook::Semaphore,
                "signal" => {
                    // from near, a little beside the track
                    let s = self.layout.signals.last().cloned();
                    if let Some((at, dir)) = s.and_then(|s| model::sim::signal_marker(&self.layout, &s)) {
                        self.view3d.look_at(at, dir);
                        self.fit_pending = false;
                    }
                }
                "mountain" => self.demo_mountain(),
                "bend" => self.demo_shaping(false),
                "handlaid" => self.demo_shaping(true),
                "operate" => {
                    self.set_mode(Mode::Operate);
                    self.run.playing = true;
                }
                "near" => self.view3d.zoom(1.45),
                "clearance" => {
                    (self.settings.show.clearance, self.settings.show.names) = (true, arrange::Names::Article);
                }
                "heights" => self.set_mode(Mode::Relief),
                "drawing" => self.set_mode(Mode::Decor),
                s if s.starts_with("film:") => self.start_film(&s[5..]),
                "ruler" => {
                    self.edit_ui.ruler =
                        Some(vec![Vec2::new(500.0, 300.0), Vec2::new(1100.0, 300.0), Vec2::new(1300.0, 650.0)]);
                }
                s if s.starts_with("poster:") => {
                    self.edit_ui.poster = Some((s[7..].into(), 0));
                }
                s if s.starts_with("png:") => self.edit_ui.picture = Some((s[4..].into(), 0)),
                "order" => self.show_order = true,
                "owned" => {
                    let bom = self.analysis().bom.clone();
                    for (b, n) in bom.iter().zip([12, 12, 1]) {
                        self.settings.owned.set(b, n);
                    }
                }
                "shelf" => self.shelf.open = true,
                "select" => self.selection = self.layout.parts.iter().take(3).map(|p| p.id).collect(),
                "help" => self.show_help = true,
                "finder" => self.open_finder(),
                "examples" => self.examples.open = true,
                "report" => self.report.open = true,
                "tour" => self.guided_tour(),
                "recording" => self.start_recording(),
                "route" => {
                    self.set_mode(Mode::Operate);
                    let net = self.network().clone();
                    let b = self.layout.table.bounds();
                    self.place_button(&net, Vec2::new(b.center().x, b.center().y));
                }
                "trains" => self.demo_trains(),
                "designer" => self.open_part_designer(None),
                "shaping" => {
                    use model::Structure;
                    let ids: Vec<PartId> = self.layout.parts.iter().map(|p| p.id).collect();
                    self.layout.set_structure(&ids[1..4], Structure::Tunnel);
                    self.layout.set_structure(&ids[10..13], Structure::Bridge);
                    self.rev += 1;
                    self.lay_parallel(ids[6], -77.5);
                    self.build.active_end = None;
                    self.forms.helix =
                        Some(model::shaping::Helix { radius: 250.0, turns: 2.25, rise: 90.0, left: true });
                }

                "3d" => self.toggle_3d(),
                "close" => self.view3d.zoom(3.2),
                "follow" | "cab" => {
                    if !self.view3d.on {
                        self.toggle_3d();
                    }
                    self.set_camera(if step.trim() == "cab" { view3d::View::Cab } else { view3d::View::Follow });
                }
                "analog" => self.demo_power(model::power::System::Analog),
                "dcc" => self.demo_power(model::power::System::Dcc),
                "sheet" => self.elec.sheets = true,
                "sheet-turnout" | "sheet-signal" => {
                    self.elec.sheets = true;
                    let t = self.layout.parts.iter().find(|p| self.layout.def_of(p).routes.len() > 1).map(|p| p.id);
                    self.elec.sheet = match t {
                        Some(id) if step.trim() == "sheet-turnout" => power_ui::Sheet::Turnout(id),
                        _ => power_ui::Sheet::Signal(0),
                    };
                }
                "stock" => self.demo_stock(),
                "stockwin" => self.stock.open = true,
                "control" => self.demo_control(),
                "prefs" => self.edit_ui.prefs = true,
                "notes" => self.edit_ui.notes = true,
                "print" => self.arrange.print = true,
                "rescale" => self.start_scale(),
                "tables" => self.table_ui.edit = true,
                "turntable" => self.demo_turntable(false),
                "turntable-run" => self.demo_turntable(true),
                "turntable-form" => self.table_form.open = Some(tables::TableKind::Turntable),
                "traverser-form" => self.table_form.open = Some(tables::TableKind::Traverser),
                "decor" => {
                    use model::decor::{Preset, Shape};
                    let l = &mut self.layout;
                    let c = |x, y| Vec2::new(x, y);
                    let none = String::new;
                    l.add_decor(
                        Shape::Rect {
                            center: c(900.0, 540.0),
                            w: 260.0,
                            h: 90.0,
                            angle: 0.0,
                            preset: Preset::Building,
                            label: lang::tr!("Gare", "Station", "Bahnhof").into(),
                        },
                        0,
                    );
                    l.add_decor(
                        Shape::Rect {
                            center: c(900.0, 600.0),
                            w: 520.0,
                            h: 30.0,
                            angle: 0.0,
                            preset: Preset::Platform,
                            label: none(),
                        },
                        0,
                    );
                    l.add_decor(
                        Shape::Circle {
                            center: c(560.0, 450.0),
                            radius: 110.0,
                            preset: Preset::Water,
                            label: lang::tr!("Étang", "Pond", "Teich").into(),
                        },
                        0,
                    );
                    l.add_decor(
                        Shape::Polygon {
                            pts: vec![c(1150.0, 330.0), c(1400.0, 300.0), c(1450.0, 520.0), c(1250.0, 560.0)],
                            preset: Preset::Grass,
                            label: none(),
                        },
                        0,
                    );
                    l.add_decor(
                        Shape::Text { at: c(900.0, 450.0), text: "Saint-Rail".into(), size: 40.0, angle: 0.0 },
                        0,
                    );
                    l.add_decor(Shape::Dimension { a: c(0.0, -60.0), b: c(1800.0, -60.0) }, 0);
                    self.rev += 1;
                    self.set_mode(Mode::Decor);
                }
                "relief" => {
                    // a ramp: flat on one side, 6 cm up on the other
                    let ids: Vec<PartId> = self.layout.parts.iter().map(|p| p.id).collect();
                    if ids.len() > 12 {
                        self.layout.set_height(ids[0], 0, 0.0, None);
                        self.layout.set_height(ids[12], 0, 60.0, None);
                        self.rev += 1;
                    }
                    self.set_mode(Mode::Relief);
                    self.relief.profile_start = ids.first().map(|&part| Step { part, path: 0, forward: true });
                }
                s if self.demo_table(s) => {}
                s if s.starts_with("open:") => self.open_path(std::path::Path::new(&s[5..])),
                _ => {}
            }
        }
        if !spec.contains("open:") {
            self.toast = None;
        }
    }

    // ------------------------------------------------------------------ state

    fn analysis(&mut self) -> &Analysis {
        if self.analysis_rev != self.rev {
            self.analysis = self.layout.analyze();
            self.analysis_rev = self.rev;
            if let Some(e) = self.build.active_end
                && !self.analysis.is_open(e)
            {
                self.build.active_end = None;
            }
            self.selection.retain(|id| self.layout.part(*id).is_some());
        }
        &self.analysis
    }

    /// Run a change to the document, with undo.
    fn edit<R>(&mut self, f: impl FnOnce(&mut Layout) -> R) -> R {
        self.history.record(&self.layout);
        let r = f(&mut self.layout);
        self.rev += 1;
        r
    }

    /// Change a value from a field: one undo step per edit, however many keys or pixels it takes.
    fn edit_field<R>(&mut self, ctx: &egui::Context, key: impl Into<String>, f: impl FnOnce(&mut Layout) -> R) -> R {
        let (key, hand) = (key.into(), ctx.memory(|m| m.focused()).or(ctx.dragged_id()));
        if self.field_edit.as_ref() != Some(&(key.clone(), hand, self.rev)) {
            self.history.record(&self.layout);
        }
        let r = f(&mut self.layout);
        self.rev += 1;
        self.field_edit = Some((key, hand, self.rev));
        r
    }

    /// Put another layout in place of the whole document, trains included, in one undo step.
    fn replace_document(&mut self, l: Layout) {
        let before = self.document();
        self.history.record_whole(before);
        self.layout = l;
        self.rev += 1;
        self.other_document();
    }

    /// Another document is on the table: nothing chosen or running in the last one is of use.
    fn other_document(&mut self) {
        self.reset_live();
        self.selection.clear();
        self.build.active_end = None;
        self.build.last_attach = None;
        self.decor.sel = None;
        self.decor.more.clear();
    }

    fn undo(&mut self) {
        self.step_history(self.history.undo_is_whole(), History::undo);
    }

    fn redo(&mut self) {
        self.step_history(self.history.redo_is_whole(), History::redo);
    }

    fn step_history(&mut self, whole: bool, step: fn(&mut History, &mut Layout) -> bool) {
        if whole {
            // the trains stand where they are now, to be found again on the way back
            self.layout = self.document();
        }
        if step(&mut self.history, &mut self.layout) {
            self.rev += 1;
            // the piece it would flip or replace may be gone
            self.build.last_attach = None;
            if whole {
                self.other_document();
            }
        }
    }

    fn dirty(&self) -> bool {
        self.rev != self.saving.rev || self.saving.trains_touched
    }

    fn mark_saved(&mut self) {
        self.saving.rev = self.rev;
        self.saving.trains_touched = false;
    }

    fn notify(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.toast = Some((msg.into(), f64::NAN, kind));
    }

    fn catalog_parts(&mut self) -> Vec<Arc<PartDef>> {
        match self.cat.idx.map(|i| self.cat.lib.get(i)) {
            Some(Ok(l)) => l.parts.clone(),
            _ => Vec::new(),
        }
    }

    /// The part a quick key stands for, in the current catalogue.
    fn quick_part(&mut self, key: char) -> Option<Arc<PartDef>> {
        catalog::quick_part(&self.catalog_parts(), key)
    }

    // ------------------------------------------------------------------ editing

    /// The end of a freshly attached part where building should continue.
    fn continuation(&mut self, part: PartId, via: usize) {
        let n = self.layout.part(part).map_or(0, |p| self.layout.def_of(p).ends.len());
        let order: Vec<usize> = match (n, via) {
            (3, 0) => vec![1, 2],
            (3, _) => vec![0, 1, 2],
            _ => (0..n).filter(|&e| e != via).collect(),
        };
        self.analysis();
        self.build.active_end =
            order.into_iter().filter(|&e| e != via).map(|end| EndRef { part, end }).find(|r| self.analysis.is_open(*r));
    }

    fn place_part(&mut self, def: Arc<PartDef>) {
        self.analysis();
        let target = self.build.active_end.and_then(|e| self.layout.world_end(e.part, e.end));
        let closed_before = self.analysis.is_closed();
        let id = if let Some(target) = target {
            let id = self.edit(|l| l.attach_part(&def, 0, target));
            self.build.last_attach = Some(LastAttach { part: id, via: 0, target });
            id
        } else {
            let anchor = if self.layout.parts.is_empty() {
                let b =
                    self.layout.table.main_board().cloned().unwrap_or_else(|| model::Board::rect(0.0, 0.0, 1.0, 1.0));
                b.pose().apply(Vec2::new(b.width * 0.3, b.depth * 0.15))
            } else {
                self.cam.center
            };
            let b = def.bounds();
            let t = Pose::new(anchor - b.center() + Vec2::new(b.center().x, 0.0), 0.0);
            self.build.last_attach = None;
            self.edit(|l| l.add_part(&def, t))
        };
        self.selection = vec![id];
        self.continuation(id, 0);
        self.after_place(closed_before);
    }

    fn after_place(&mut self, closed_before: bool) {
        let (closed, any_open) = {
            let a = self.analysis();
            (a.is_closed(), !a.open.is_empty())
        };
        if closed && !closed_before {
            self.notify(lang::tr!("Circuit fermé ✔", "Loop closed ✔", "Kreis geschlossen ✔"), ToastKind::Success);
        } else if self.build.active_end.is_none() && any_open && self.build.last_attach.is_some() {
            self.notify(lang::tr!("Raccordé ✔", "Connected ✔", "Verbunden ✔"), ToastKind::Success);
        }
    }

    /// Tab: flip the last placed part by connecting it through its next end.
    fn cycle_orientation(&mut self) {
        let Some(mut la) = self.build.last_attach else {
            self.notify(
                lang::tr!(
                    "Tab change le sens de la dernière pièce posée",
                    "Tab turns the last piece round",
                    "Tab dreht das zuletzt gelegte Teil um"
                ),
                ToastKind::Info,
            );
            return;
        };
        let Some(n) = self.layout.part(la.part).map(|p| self.layout.def_of(p).ends.len()) else { return };
        if n < 2 {
            return;
        }
        let closed_before = self.analysis().is_closed();
        la.via = (la.via + 1) % n;
        self.edit(|l| l.reattach(la.part, la.via, la.target));
        self.build.last_attach = Some(la);
        self.continuation(la.part, la.via);
        self.after_place(closed_before);
    }

    fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        // Keep building from where the deleted track was attached.
        let a = self.analysis().clone();
        let sel = self.selection.clone();
        let reopen = a.joints.iter().rev().find_map(|(x, y, _)| match (sel.contains(&x.part), sel.contains(&y.part)) {
            (true, false) => Some(*y),
            (false, true) => Some(*x),
            _ => None,
        });
        self.edit(|l| {
            // scenery grouped with the track goes with it
            let mates = l.decor_mates(&sel);
            l.remove(&sel);
            l.remove_decor(&mates);
        });
        self.selection.clear();
        self.build.last_attach = None;
        self.build.active_end = reopen;
        self.analysis();
        if let Some(r) = reopen {
            self.build.active_end = Some(r);
        }
    }

    fn rotate_selection(&mut self, angle: f64) {
        if self.selection.is_empty() {
            return;
        }
        let sel = self.selection.clone();
        let b = sel
            .iter()
            .filter_map(|id| self.layout.part(*id))
            .fold(Bounds::EMPTY, |b, p| b.union(self.layout.part_bounds(p)));
        self.edit(|l| l.rotate(&sel, b.center(), angle));
        self.build.last_attach = None;
    }

    fn apply_template(&mut self, t: Template) {
        let parts = self.catalog_parts();
        let parts = if parts.iter().any(|p| p.system.contains("C-Track") && p.article.ends_with("188")) {
            parts
        } else if let Some(i) = self.cat.lib.find("Trix C-Track") {
            self.cat.idx = Some(i);
            self.catalog_parts()
        } else {
            parts
        };
        let replaced = !self.layout.parts.is_empty();
        let mut l = self.layout.clone();
        match templates::build(&mut l, t, |k| parts.iter().find(|p| p.article.ends_with(k)).cloned()) {
            Ok(()) => {
                self.replace_document(l);
                self.fit_pending = true;
                let back = if replaced {
                    lang::tr!(
                        " · Annuler rend le réseau précédent",
                        " · Undo brings the previous layout back",
                        " · Rückgängig holt die vorherige Anlage zurück"
                    )
                } else {
                    ""
                };
                self.notify(
                    lang::trf!(
                        "Modèle « {} » créé{back}",
                        "Template “{}” created{back}",
                        "Vorlage „{0}“ angelegt{back}",
                        t.title_fr()
                    ),
                    ToastKind::Success,
                );
            }
            Err(e) => self.notify(e, ToastKind::Error),
        }
    }

    // ------------------------------------------------------------------ files

    /// Do something that closes the current layout, asking first if it has unsaved changes.
    fn leave(&mut self, ctx: &egui::Context, what: Leave) {
        if self.dirty() {
            self.saving.leaving = Some(what);
        } else {
            self.leave_now(ctx, what);
        }
    }

    fn leave_now(&mut self, ctx: &egui::Context, what: Leave) {
        self.saving.leaving = None;
        match what {
            Leave::Quit => {
                self.saving.quit_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Leave::New => self.new_layout(),
            Leave::Open => self.open(),
            Leave::Example(i) => self.open_example(i),
            Leave::Named => {
                if let Some(path) = self.saving.named.take() {
                    self.open_path(&path);
                }
            }
        }
    }

    fn leave_window(&mut self, ctx: &egui::Context) {
        let Some(what) = self.saving.leaving else { return };
        let pal = self.pal;
        let title = match what {
            Leave::Quit => {
                lang::tr!(
                    "Enregistrer les modifications avant de quitter ?",
                    "Save your changes before quitting?",
                    "Änderungen vor dem Beenden speichern?"
                )
            }
            Leave::New => lang::tr!(
                "Enregistrer les modifications avant de commencer un nouveau réseau ?",
                "Save your changes before starting a new layout?",
                "Änderungen speichern, bevor eine neue Anlage begonnen wird?"
            ),
            Leave::Open | Leave::Example(_) | Leave::Named => lang::tr!(
                "Enregistrer les modifications avant d'ouvrir un autre réseau ?",
                "Save your changes before opening another layout?",
                "Änderungen speichern, bevor eine andere Anlage geöffnet wird?"
            ),
        };
        let modal = egui::Modal::new(egui::Id::unique("leave")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(bold(title).size(15.0));
            ui.add_space(4.0);
            ui.label(
                RichText::new(lang::tr!(
                    "Sinon, les changements faits depuis le dernier enregistrement seront perdus.",
                    "Otherwise, everything changed since the last save will be lost.",
                    "Sonst geht alles verloren, was seit dem letzten Speichern geändert wurde."
                ))
                .color(pal.text_weak),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let save = egui::Button::new(bold(lang::tr!("Enregistrer", "Save", "Speichern")).color(Color32::WHITE))
                    .fill(pal.accent);
                if ui.add(save).clicked() {
                    self.save(false);
                    // cancelling the file dialog keeps everything as it was
                    if self.dirty() {
                        self.saving.leaving = None;
                    } else {
                        self.leave_now(ui.ctx(), what);
                    }
                }
                if ui
                    .button(
                        RichText::new(lang::tr!("Ne pas enregistrer", "Don't save", "Nicht speichern"))
                            .color(pal.error),
                    )
                    .clicked()
                {
                    self.leave_now(ui.ctx(), what);
                }
                if ui.button(lang::tr!("Annuler", "Cancel", "Abbrechen")).clicked() {
                    self.saving.leaving = None;
                }
            });
        });
        if modal.should_close() {
            self.saving.leaving = None;
        }
    }

    /// The layout as it is saved: with the trains on the track.
    fn document(&mut self) -> Layout {
        let mut l = self.layout.clone();
        if self.run.restored {
            self.network();
            l.trains = self.run.sim.snapshot(&self.run.net);
            l.turnouts = self.run.sim.turnouts();
        }
        l
    }

    /// What to start on: the work left unsaved last time, and the file the program was given to open.
    /// With both, the work comes first and the file waits until something was decided about it.
    fn begin(&mut self, draft: Option<Draft>, named: Option<PathBuf>) {
        let full = |p: &PathBuf| p.canonicalize().unwrap_or_else(|_| p.clone());
        let same = draft.as_ref().and_then(|d| d.file.as_ref()).map(full) == named.as_ref().map(full);
        let kept = draft.is_some_and(|d| self.restore_draft(d));
        match named {
            Some(path) if !kept => self.open_path(&path),
            // the unsaved work is on another file
            Some(path) if !same => (self.saving.named, self.saving.leaving) = (Some(path), Some(Leave::Named)),
            _ => {}
        }
    }

    /// Returns false when it cannot be read.
    fn restore_draft(&mut self, d: Draft) -> bool {
        let Ok(l) = Layout::from_json(&d.json) else { return false };
        self.layout = l;
        self.saving.file = d.file;
        self.rev += 1;
        self.fit_pending = true;
        self.notify(
            lang::tr!(
                "Votre travail non enregistré a été retrouvé et rouvert. Pensez à l'enregistrer.",
                "Your unsaved work was found and opened again. Remember to save it.",
                "Ihre nicht gespeicherte Arbeit wurde gefunden und wieder geöffnet. Denken Sie daran, sie zu \
                 speichern."
            ),
            ToastKind::Info,
        );
        true
    }

    /// Forget what belongs to the layout that was open and is not in its file: another one takes its place.
    fn reset_live(&mut self) {
        self.run.sim = Default::default();
        self.elec = Default::default();
        self.buttons = Default::default();
        self.ctl = Default::default();
        self.run.removed = None;
        self.run.restored = false;
    }

    fn new_layout(&mut self) {
        let table = self.layout.table.clone();
        self.layout = Layout::default();
        self.layout.table = table;
        self.reset_live();
        self.history.clear();
        self.saving.file = None;
        self.rev += 1;
        self.mark_saved();
        self.selection.clear();
        self.build.active_end = None;
        self.build.last_attach = None;
        self.fit_pending = true;
    }

    fn file_dialog(&self) -> rfd::FileDialog {
        let d = rfd::FileDialog::new()
            .add_filter(lang::tr!("Réseau railplan", "railplan layout", "railplan-Anlage"), &["json"]);
        match &self.settings.last_dir {
            Some(dir) => d.set_directory(dir),
            None => d,
        }
    }

    fn open(&mut self) {
        let mut d = rfd::FileDialog::new()
            .add_filter(
                lang::tr!(
                    "Réseaux (railplan, XTrackCAD)",
                    "Layouts (railplan, XTrackCAD)",
                    "Anlagen (railplan, XTrackCAD)"
                ),
                &["json", "xtc"],
            )
            .add_filter(lang::tr!("Réseau railplan", "railplan layout", "railplan-Anlage"), &["json"])
            .add_filter(lang::tr!("Réseau XTrackCAD", "XTrackCAD layout", "XTrackCAD-Anlage"), &["xtc"]);
        if let Some(dir) = &self.settings.last_dir {
            d = d.set_directory(dir);
        }
        let Some(path) = d.pick_file() else { return };
        self.open_path(&path);
    }

    fn read_layout(path: &std::path::Path) -> Result<(Layout, model::xtc::XtcReport), String> {
        if is_xtc(path) {
            std::fs::read(path).map_err(|e| e.to_string()).map(|b| model::xtc::import_xtc(&catalog::decode(&b)))
        } else {
            Layout::load(path).map(|l| (l, Default::default())).map_err(|e| e.to_string())
        }
    }

    /// Open a native `.json` layout, or import an XTrackCAD `.xtc` one.
    fn open_path(&mut self, path: &std::path::Path) {
        let is_xtc = is_xtc(path);
        let (layout, report) = match Self::read_layout(path) {
            Ok(x) => x,
            Err(e) => {
                self.notify(
                    lang::trf!("Ouverture impossible : {e}", "Cannot open: {e}", "Öffnen nicht möglich: {e}"),
                    ToastKind::Error,
                );
                return;
            }
        };
        if is_xtc && layout.parts.is_empty() {
            self.notify(
                lang::tr!(
                    "Aucune voie importable dans ce fichier",
                    "No track to import in this file",
                    "In dieser Datei gibt es kein Gleis zum Importieren"
                ),
                ToastKind::Error,
            );
            return;
        }
        self.layout = layout;
        self.reset_live();
        self.history.clear();
        self.rev += 1;
        self.settings.last_dir = path.parent().map(Into::into);
        if is_xtc {
            // an import is a new document: saving writes railplan's own format
            self.saving.file = None;
            let mut msg = lang::trf!(
                "Importé : {} pièces, {} tronçons de voie flexible",
                "Imported: {} pieces, {} stretches of flexible track",
                "Importiert: {0} [[Teil|Teile]], {1} [[Flexgleisstück|Flexgleisstücke]]",
                report.parts,
                report.flex
            );
            if report.buildings > 0 {
                msg += &lang::trf!(
                    ", {} bâtiment{}",
                    ", {} building{}",
                    ", {0} Gebäude{1:.0}",
                    report.buildings,
                    plural(report.buildings)
                );
            }
            if report.approximated > 0 {
                msg += &lang::trf!(
                    " ({} transitions approchées)",
                    " ({} transitions approximated)",
                    " ({0} [[Übergangsbogen|Übergangsbögen]] angenähert)",
                    report.approximated
                );
            }
            if report.skipped_total() > 0 {
                let what: Vec<String> = report.skipped.iter().map(|(k, n)| format!("{n} {k}")).collect();
                msg += &lang::trf!(
                    " — non pris en charge : {}",
                    " — not supported: {}",
                    " — nicht unterstützt: {0}",
                    what.join(", ")
                );
            }
            self.notify(msg, if report.skipped_total() > 0 { ToastKind::Info } else { ToastKind::Success });
        } else {
            self.mark_saved();
            self.saving.file = Some(path.to_owned());
        }
        self.selection.clear();
        self.build.active_end = None;
        self.build.last_attach = None;
        self.fit_pending = true;
    }

    fn save(&mut self, save_as: bool) {
        let path = match (&self.saving.file, save_as) {
            (Some(p), false) => p.clone(),
            _ => {
                let name = format!("{}.railplan.json", self.layout.name);
                match self.file_dialog().set_file_name(name).save_file() {
                    Some(p) => p,
                    None => return,
                }
            }
        };
        let result = self.document().save(&path);
        match result {
            Ok(()) => {
                self.settings.last_dir = path.parent().map(Into::into);
                self.saving.file = Some(path);
                self.mark_saved();
                self.notify(lang::tr!("Enregistré", "Saved", "Gespeichert"), ToastKind::Success);
            }
            Err(e) => self.notify(
                lang::trf!("Enregistrement impossible : {e}", "Cannot save: {e}", "Speichern nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }

    /// Export the plan in one of the output formats.
    fn export(&mut self, fmt: ExportFormat) {
        if self.layout.parts.is_empty() {
            self.notify(
                lang::tr!(
                    "Rien à exporter : le réseau est vide",
                    "Nothing to export: the layout is empty",
                    "Nichts zu exportieren: Die Anlage ist leer"
                ),
                ToastKind::Info,
            );
            return;
        }
        let (label, ext) = fmt.filter();
        let mut d =
            rfd::FileDialog::new().set_file_name(format!("{}.{ext}", self.layout.name)).add_filter(label, &[ext]);
        if let Some(dir) = &self.settings.last_dir {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        let analysis = self.analysis().clone();
        let (bytes, done) = match fmt {
            ExportFormat::Pdf => {
                let paper = crate::pdf::paper(&self.settings.paper);
                let sheets = crate::pdf::sheet_count(&self.layout, &analysis, paper);
                (
                    crate::pdf::layout_pdf(&self.layout, &analysis, paper),
                    lang::trf!(
                        "PDF prêt : aperçu + {sheets} feuille{} {} à imprimer à 100 %",
                        "PDF ready: overview + {sheets} {1} sheet{0}, to print at 100%",
                        "PDF fertig: Übersicht + {sheets} [[Blatt|Blätter]] {1}, mit 100 % zu drucken{0:.0}",
                        plural(sheets),
                        paper.name
                    ),
                )
            }
            ExportFormat::Svg => (
                crate::export::layout_svg(&self.layout, &analysis).into_bytes(),
                lang::tr!("Plan exporté (SVG 1:1)", "Plan exported (SVG 1:1)", "Plan exportiert (SVG 1:1)").to_owned(),
            ),
            ExportFormat::Dxf => (
                model::dxf::export_dxf(&self.layout).into_bytes(),
                lang::tr!(
                    "Dessin DXF exporté (calques TABLE, CENTERLINE, RAILS, LABELS)",
                    "DXF drawing exported (layers TABLE, CENTERLINE, RAILS, LABELS)",
                    "DXF-Zeichnung exportiert (Ebenen TABLE, CENTERLINE, RAILS, LABELS)"
                )
                .to_owned(),
            ),
            ExportFormat::Xtc => (
                model::xtc_export::export_xtc(&self.layout).into_bytes(),
                match model::xtc_export::left_out(&self.layout) {
                    None => lang::tr!(
                        "Réseau enregistré pour XTrackCAD (.xtc)",
                        "Layout saved for XTrackCAD (.xtc)",
                        "Anlage für XTrackCAD gespeichert (.xtc)"
                    )
                    .to_owned(),
                    Some(what) => lang::trf!(
                        "Réseau enregistré pour XTrackCAD (.xtc), sans {what} : ce format ne les connaît pas",
                        "Layout saved for XTrackCAD (.xtc), without {what}: the format has no place for them",
                        "Anlage für XTrackCAD gespeichert (.xtc), ohne {what}: Das Format kennt sie nicht"
                    ),
                },
            ),
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => self.notify(done, ToastKind::Success),
            Err(e) => self.notify(
                lang::trf!("Export impossible : {e}", "Cannot export: {e}", "Export nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }

    fn open_catalog_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(lang::tr!("Catalogue XTrackCAD", "XTrackCAD catalogue", "XTrackCAD-Katalog"), &["xtp"])
            .pick_file()
        else {
            return;
        };
        match self.cat.lib.add_path(&path) {
            Some(i) => match self.cat.lib.get(i) {
                Ok(l) => {
                    self.cat.idx = Some(i);
                    self.notify(
                        lang::trf!(
                            "Catalogue « {} » : {} pièces",
                            "Catalogue “{}”: {} pieces",
                            "Katalog „{0}“: {1} [[Teil|Teile]]",
                            l.name,
                            l.parts.len()
                        ),
                        ToastKind::Success,
                    );
                }
                Err(e) => self.notify(e, ToastKind::Error),
            },
            None => self.notify(
                lang::tr!(
                    "Ce fichier ne contient aucune pièce de voie",
                    "This file has no track pieces",
                    "Diese Datei enthält keine Gleisteile"
                ),
                ToastKind::Error,
            ),
        }
    }

    fn bom_text(&mut self) -> String {
        let a = self.analysis().clone();
        let mut s = String::from(lang::tr!(
            "Quantité\tRéférence\tDésignation\n",
            "Quantity\tArticle\tDescription\n",
            "Anzahl\tArtikelnummer\tBezeichnung\n"
        ));
        for b in &a.bom {
            if b.is_flex() {
                s += &format!("{:.2} m\t\t{}\n", b.length / 1000.0, b.description);
            } else {
                s += &format!("{}\t{}\t{}\n", b.count, b.article, describe(&b.description));
            }
        }
        let cuts = self.cut_list_text();
        if !cuts.is_empty() {
            s += lang::tr!("\nBois à couper\n", "\nWood to cut\n", "\nHolzzuschnitt\n");
            s += &cuts;
        }
        s
    }

    // ------------------------------------------------------------------ keyboard

    fn window_open(&self) -> bool {
        self.show_help
            || self.edit_ui.notes
            || self.edit_ui.prefs
            || self.shape.scale.is_some()
            || self.show_order
            || self.designer.open
            || self.stock.open
            || self.shelf.open
            || self.arrange.print
            || self.edit_ui.picture_form.is_some()
            || self.sheets_shown()
            || self.examples.open
            || self.report.open
    }

    /// Close one window, the last drawn first.
    fn close_window(&mut self) {
        let mut hidden = false;
        let sheets = if self.sheets_shown() { &mut self.elec.sheets } else { &mut hidden };
        let open = [
            &mut self.report.open,
            &mut self.examples.open,
            sheets,
            &mut self.shelf.open,
            &mut self.stock.open,
            &mut self.designer.open,
            &mut self.show_order,
            &mut self.edit_ui.notes,
            &mut self.edit_ui.prefs,
            &mut self.arrange.print,
            &mut self.show_help,
        ];
        if let Some(w) = open.into_iter().find(|w| **w) {
            *w = false;
        } else if self.edit_ui.picture_form.take().is_none() {
            self.shape.scale = None;
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let take = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        // a question or a film has the keys
        if self.saving.leaving.is_some() || self.player.is_some() {
            return;
        }
        if self.finder.open && take(Modifiers::NONE, Key::Escape) {
            self.finder.open = false;
            return;
        }
        if take(cmd, Key::F) && !self.layout.parts.is_empty() {
            self.open_finder();
        }
        if take(cmd_shift, Key::S) {
            self.save(true);
        }
        if take(cmd, Key::S) {
            self.save(false);
        }
        if take(cmd, Key::E) {
            self.export(ExportFormat::Svg);
        }
        if take(cmd, Key::P) {
            self.arrange.print = true;
        }
        if take(cmd, Key::O) {
            self.leave(ctx, Leave::Open);
        }
        if take(cmd_shift, Key::N) {
            self.new_window();
        }
        if take(cmd, Key::N) {
            self.leave(ctx, Leave::New);
        }
        // in a text field these keys are for the text
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if take(cmd_shift, Key::Z) || take(cmd, Key::Y) {
            self.redo();
        }
        if take(cmd, Key::Z) {
            self.undo();
        }
        if self.mode == Mode::Build && take(cmd, Key::A) {
            self.selection = self.layout.usable_parts();
        }
        let none = Modifiers::NONE;
        // a window is open: Échap closes it, and the plan behind takes no keys
        if self.window_open() {
            if take(none, Key::Escape) {
                self.close_window();
            } else if self.show_help && (take(none, Key::Questionmark) || take(none, Key::H)) {
                self.show_help = false;
            } else if self.elec.sheets && !self.show_help && self.mode == Mode::Operate {
                self.operate_shortcuts(ctx);
            }
            return;
        }
        if take(none, Key::M) {
            self.toggle_3d();
        }
        if self.mode == Mode::Decor {
            self.decor_shortcuts(ctx);
            if take(none, Key::Questionmark) || take(none, Key::H) {
                self.show_help = !self.show_help;
            }
            return;
        }
        if self.mode == Mode::Relief {
            if take(none, Key::Escape) {
                self.relief.edit = None;
                self.relief.profile_start = None;
            }
            if take(none, Key::F) {
                self.fit_pending = true;
            }
            if take(none, Key::Questionmark) || take(none, Key::H) {
                self.show_help = !self.show_help;
            }
            return;
        }
        if self.mode == Mode::Operate {
            self.operate_shortcuts(ctx);
            if take(none, Key::Questionmark) || take(none, Key::H) {
                self.show_help = !self.show_help;
            }
            return;
        }
        if self.table_shortcuts(ctx) {
            if take(none, Key::Questionmark) || take(none, Key::H) {
                self.show_help = !self.show_help;
            }
            return;
        }
        self.edit_shortcuts(ctx);
        if take(none, Key::Tab) {
            self.cycle_orientation();
        }
        if take(none, Key::Delete) || take(none, Key::Backspace) {
            self.delete_selection();
        }
        if self.shaping() && take(none, Key::Enter) {
            self.lay_turnout();
        }
        if take(none, Key::Escape) {
            if self.stop_arranging() {
                // a curve or a direction was being chosen
            } else if self.shaping() {
                self.stop_shaping();
            } else if self.edit_ui.ruler.is_some() || self.edit_ui.bring {
                self.edit_ui.ruler = None;
                self.edit_ui.bring = false;
            } else if self.forms.helix.is_some() || self.table_form.open.is_some() {
                self.forms.helix = None;
                self.table_form.open = None;
            } else if self.flex.from.is_some() {
                self.flex.from = None;
            } else if self.flex.on {
                self.flex.on = false;
            } else {
                self.selection.clear();
                self.build.active_end = None;
                self.build.last_attach = None;
            }
        }
        if take(none, Key::V) {
            self.toggle_flex();
        }
        if take(Modifiers::SHIFT, Key::R) {
            self.rotate_selection(-ROTATE_STEP);
        }
        if take(none, Key::R) {
            self.rotate_selection(ROTATE_STEP);
        }
        if take(none, Key::F) {
            self.fit_pending = true;
        }
        for (key, c) in [(Key::S, 'S'), (Key::C, 'C'), (Key::G, 'G'), (Key::D, 'D')] {
            if take(none, key)
                && let Some(def) = self.quick_part(c)
            {
                self.place_part(def);
            }
        }
        if take(none, Key::Questionmark) || take(none, Key::H) {
            self.show_help = !self.show_help;
        }
    }

    // ------------------------------------------------------------------ panels

    fn top_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new("◆").size(20.0).color(pal.accent));
            ui.label(bold("railplan").size(17.0));
            ui.add_space(10.0);
            ui.menu_button(lang::tr!("Fichier ▾", "File ▾", "Datei ▾"), |ui| {
                ui.set_min_width(270.0);
                let item = |ui: &mut Ui, title: &str, key: &str| {
                    ui.add(egui::Button::new(title).shortcut_text(keys(key)).min_size(UVec2::new(250.0, 0.0))).clicked()
                };
                if item(ui, lang::tr!("Nouveau", "New", "Neu"), "⌘N") {
                    self.leave(ui.ctx(), Leave::New);
                    ui.close();
                }
                if item(ui, lang::tr!("Nouvelle fenêtre", "New window", "Neues Fenster"), "⇧⌘N") {
                    self.new_window();
                    ui.close();
                }
                if item(ui, lang::tr!("Ouvrir…", "Open…", "Öffnen…"), "⌘O") {
                    self.leave(ui.ctx(), Leave::Open);
                    ui.close();
                }
                if item(ui, lang::tr!("Exemples…", "Examples…", "Beispiele…"), "") {
                    self.examples.open = true;
                    ui.close();
                }
                if item(ui, lang::tr!("Insérer un réseau…", "Insert a layout…", "Anlage einfügen…"), "") {
                    self.insert_file();
                    ui.close();
                }
                if item(ui, lang::tr!("Enregistrer", "Save", "Speichern"), "⌘S") {
                    self.save(false);
                    ui.close();
                }
                if item(ui, lang::tr!("Enregistrer sous…", "Save as…", "Speichern unter…"), "⇧⌘S") {
                    self.save(true);
                    ui.close();
                }
                let can = self.saving.file.is_some() && self.dirty();
                let b = egui::Button::new(lang::tr!(
                    "Revenir à la version enregistrée",
                    "Go back to the saved version",
                    "Zur gespeicherten Fassung zurück"
                ))
                .min_size(UVec2::new(270.0, 0.0));
                if ui.add_enabled(can, b).clicked() {
                    self.revert();
                    ui.close();
                }
                ui.separator();
                if item(ui, lang::tr!("Préférences…", "Preferences…", "Einstellungen…"), "⌘,") {
                    self.edit_ui.prefs = true;
                    ui.close();
                }
                if item(ui, lang::tr!("Notes du projet…", "Project notes…", "Projektnotizen…"), "") {
                    self.edit_ui.notes = true;
                    ui.close();
                }
                if item(ui, lang::tr!("Mes voies…", "My track…", "Meine Gleise…"), "") {
                    self.shelf.open = true;
                    ui.close();
                }
                if item(ui, lang::tr!("Matériel roulant…", "Rolling stock…", "Rollmaterial…"), "") {
                    self.stock.open = true;
                    ui.close();
                }
                if item(
                    ui,
                    lang::tr!(
                        "Imprimer à taille réelle (PDF)…",
                        "Print at real size (PDF)…",
                        "In Originalgröße drucken (PDF)…"
                    ),
                    "⌘P",
                ) {
                    self.arrange.print = true;
                    ui.close();
                }
                ui.menu_button(lang::tr!("Exporter", "Export", "Exportieren"), |ui| {
                    ui.set_min_width(260.0);
                    let text = two_tone(
                        lang::tr!("Image PNG…\n", "PNG picture…\n", "PNG-Bild…\n"),
                        lang::tr!(
                            "Tout le réseau ou la vue actuelle, jusqu'à la taille d'une affiche",
                            "The whole layout or the current view, up to poster size",
                            "Die ganze Anlage oder die aktuelle Ansicht, bis zur Postergröße"
                        ),
                        &pal,
                    );
                    if ui.add(egui::Button::new(text)).clicked() {
                        self.ask_picture();
                        ui.close();
                    }
                    for (fmt, title, sub) in [
                        (
                            ExportFormat::Svg,
                            lang::tr!("Plan SVG 1:1", "SVG plan 1:1", "SVG-Plan 1:1"),
                            lang::tr!(
                                "Image vectorielle avec la liste des pièces (⌘E)",
                                "Vector picture with the parts list (⌘E)",
                                "Vektorbild mit Stückliste (⌘E)"
                            ),
                        ),
                        (
                            ExportFormat::Dxf,
                            lang::tr!("Dessin DXF", "DXF drawing", "DXF-Zeichnung"),
                            lang::tr!(
                                "Pour un logiciel de CAO ou une découpe laser",
                                "For CAD software or laser cutting",
                                "Für CAD-Programme oder den Laserschnitt"
                            ),
                        ),
                        (
                            ExportFormat::Xtc,
                            lang::tr!("Fichier XTrackCAD (.xtc)", "XTrackCAD file (.xtc)", "XTrackCAD-Datei (.xtc)"),
                            lang::tr!(
                                "Pour ouvrir le réseau dans XTrackCAD",
                                "To open the layout in XTrackCAD",
                                "Zum Öffnen der Anlage in XTrackCAD"
                            ),
                        ),
                    ] {
                        if ui.add(egui::Button::new(two_tone(&format!("{title}\n"), &keys(sub), &pal))).clicked() {
                            self.export(fmt);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if item(ui, lang::tr!("Créer une pièce…", "Create a piece…", "Teil erstellen…"), "") {
                    self.open_part_designer(None);
                    ui.close();
                }
                if item(
                    ui,
                    lang::tr!(
                        "Mettre les pièces à jour des catalogues",
                        "Update the pieces from their catalogues",
                        "Teile aus ihren Katalogen aktualisieren"
                    ),
                    "",
                ) {
                    self.update_from_catalogues();
                    ui.close();
                }
                if item(ui, lang::tr!("Commander les pièces…", "Order the parts…", "Teile bestellen…"), "") {
                    self.show_order = true;
                    ui.close();
                }
            });
            ui.menu_button(lang::tr!("Édition ▾", "Edit ▾", "Bearbeiten ▾"), |ui| self.edit_menu(ui));
            let stay =
                egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            egui::containers::menu::MenuButton::new(lang::tr!("Affichage ▾", "View ▾", "Ansicht ▾"))
                .config(stay)
                .ui(ui, |ui| self.show_menu(ui));
            ui.menu_button(lang::tr!("Modèles ▾", "Templates ▾", "Vorlagen ▾"), |ui| {
                ui.set_min_width(300.0);
                for t in Template::ALL {
                    let r =
                        ui.add(egui::Button::new(two_tone(&format!("{}\n", t.title_fr()), t.description_fr(), &pal)));
                    if r.clicked() {
                        self.apply_template(t);
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui
                .add_enabled(self.history.can_undo(), egui::Button::new("↶"))
                .on_hover_text(keys(lang::tr!("Annuler (⌘Z)", "Undo (⌘Z)", "Rückgängig (⌘Z)")))
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(self.history.can_redo(), egui::Button::new("↷"))
                .on_hover_text(keys(lang::tr!("Rétablir (⇧⌘Z)", "Redo (⇧⌘Z)", "Wiederholen (⇧⌘Z)")))
                .clicked()
            {
                self.redo();
            }

            // the modes, as one segmented control in the middle
            let modes = [
                (
                    Mode::Build,
                    lang::tr!("✏ Construire", "✏ Build", "✏ Bauen"),
                    lang::tr!("Poser et modifier la voie", "Lay and change the track", "Gleise verlegen und ändern"),
                ),
                (
                    Mode::Relief,
                    lang::tr!("▲ Altitudes", "▲ Heights", "▲ Höhen"),
                    lang::tr!(
                        "Hauteurs, pentes, ponts et profil en long",
                        "Heights, grades, bridges and side view",
                        "Höhen, Steigungen, Brücken und Höhenprofil"
                    ),
                ),
                (
                    Mode::Decor,
                    lang::tr!("■ Décor", "■ Scenery", "■ Landschaft"),
                    lang::tr!(
                        "Textes, cotes, bâtiments, zones, calques et image de fond",
                        "Texts, dimensions, buildings, areas, layers and background picture",
                        "Texte, Maße, Gebäude, Flächen, Ebenen und Hintergrundbild"
                    ),
                ),
                (
                    Mode::Operate,
                    lang::tr!("▶ Exploiter", "▶ Run", "▶ Fahren"),
                    lang::tr!(
                        "Faire rouler des trains, manœuvrer aiguillages et signaux",
                        "Run trains, throw turnouts and set signals",
                        "Züge fahren, Weichen und Signale stellen"
                    ),
                ),
            ];
            let seg_w = 128.0 * modes.len() as f32 + 8.0;
            let free = ui.available_width() - 90.0;
            ui.add_space(((free - seg_w) / 2.0).max(8.0));
            // on a small screen the tabs get narrower, then lose their signs
            let narrow = free < seg_w + 8.0;
            let tab_w = if narrow { ((free - 24.0) / modes.len() as f32 - 2.0).max(40.0) } else { 124.0 };
            let signs = free > 350.0;
            egui::Frame::new().fill(pal.bg).corner_radius(9).inner_margin(3).stroke(Stroke::new(1.0, pal.border)).show(
                ui,
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if narrow {
                        ui.spacing_mut().button_padding.x = 5.0;
                    }
                    for (m, label, tip) in modes {
                        let label = if signs { label } else { label.split_once(' ').map_or(label, |(_, l)| l) };
                        let on = self.mode == m;
                        let text = bold(label).color(if on { Color32::WHITE } else { pal.text });
                        let b = egui::Button::new(text)
                            .fill(if on { pal.accent } else { Color32::TRANSPARENT })
                            .stroke(Stroke::NONE)
                            .corner_radius(7)
                            .min_size(UVec2::new(tab_w, 26.0));
                        if ui.add(b).on_hover_text(tip).clicked() && !on {
                            self.set_mode(m);
                        }
                    }
                },
            );
            ui.with_layout(ULayout::right_to_left(Align::Center), |ui| {
                let icon = if pal.dark { "☀" } else { "🌙" };
                if ui
                    .button(RichText::new(icon).size(16.0))
                    .on_hover_text(lang::tr!("Thème clair / sombre", "Light / dark theme", "Helles / dunkles Design"))
                    .clicked()
                {
                    self.settings.dark = !self.settings.dark;
                    self.apply_theme(ui.ctx());
                }
                ui.menu_button("?", |ui| self.help_menu(ui)).response.on_hover_text(lang::tr!("Aide", "Help", "Hilfe"));
            });
        });
    }

    fn help_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(300.0);
        let pal = self.pal;
        let recording = self.recording.is_some();
        let items = [
            (
                lang::tr!("Raccourcis clavier", "Keyboard shortcuts", "Tastenkürzel"),
                lang::tr!(
                    "Ceux de ce que vous êtes en train de faire (H)",
                    "Those for what you are doing now (H)",
                    "Die für das, was Sie gerade tun (H)"
                ),
            ),
            (
                lang::tr!("Visite guidée", "Guided tour", "Rundgang"),
                lang::tr!(
                    "Un petit réseau construit sous vos yeux",
                    "A small layout built before your eyes",
                    "Eine kleine Anlage entsteht vor Ihren Augen"
                ),
            ),
            (
                lang::tr!("Exemples de réseaux…", "Example layouts…", "Beispielanlagen…"),
                lang::tr!(
                    "À ouvrir, faire rouler et modifier",
                    "To open, run and change",
                    "Zum Öffnen, Fahren und Ändern"
                ),
            ),
            (
                lang::tr!("Lire une démonstration…", "Play a demonstration…", "Vorführung abspielen…"),
                lang::tr!("Un fichier .railplan-demo", "A .railplan-demo file", "Eine .railplan-demo-Datei"),
            ),
            (
                lang::tr!("Enregistrer une démonstration", "Record a demonstration", "Vorführung aufnehmen"),
                lang::tr!(
                    "Votre travail étape par étape, avec vos légendes",
                    "Your work step by step, with your captions",
                    "Ihre Arbeit Schritt für Schritt, mit Ihren Texten"
                ),
            ),
            (
                lang::tr!("Signaler un problème…", "Report a problem…", "Problem melden…"),
                lang::tr!(
                    "Prépare un rapport que vous relisez d'abord",
                    "Prepares a report that you read first",
                    "Bereitet einen Bericht vor, den Sie zuerst lesen"
                ),
            ),
        ];
        for (k, (title, sub)) in items.into_iter().enumerate() {
            let b = egui::Button::new(two_tone(&format!("{title}\n"), sub, &pal));
            if !ui.add_enabled(k != 4 || !recording, b.min_size(UVec2::new(290.0, 0.0))).clicked() {
                continue;
            }
            match k {
                0 => self.show_help = true,
                1 => self.guided_tour(),
                2 => self.examples.open = true,
                3 => self.open_demo(),
                4 => self.start_recording(),
                _ => self.report.open = true,
            }
            ui.close();
        }
    }

    /// Zoom buttons floating in the bottom-right corner of the canvas.
    fn zoom_overlay(&mut self, ctx: &egui::Context, canvas: Rect) {
        let pal = self.pal;
        egui::Area::new(egui::Id::unique("zoom"))
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(canvas.right_bottom() - UVec2::splat(12.0))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(8)
                    .inner_margin(4)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let anchor = canvas.center();
                            let on = self.view3d.on;
                            for (v, label, tip) in [
                                (
                                    false,
                                    "2D",
                                    lang::tr!(
                                        "Le plan, vu de dessus (M)",
                                        "The plan, seen from above (M)",
                                        "Der Plan von oben (M)"
                                    ),
                                ),
                                (
                                    true,
                                    "3D",
                                    lang::tr!(
                                        "La maquette en relief (M)",
                                        "The layout in 3D (M)",
                                        "Die Anlage in 3D (M)"
                                    ),
                                ),
                            ] {
                                if ui.add(egui::Button::selectable(on == v, label)).on_hover_text(tip).clicked()
                                    && on != v
                                {
                                    self.toggle_3d();
                                }
                            }
                            if !on {
                                let step = model::units::len(self.settings.grid.step);
                                let tip = lang::trf!(
                                    "Aimanter à une grille de {step} · clic droit : la régler",
                                    "Snap to a grid of {step} · right-click: set it up",
                                    "Am Raster von {step} einrasten · Rechtsklick: einstellen"
                                );
                                let r = ui
                                    .add(egui::Button::selectable(
                                        self.settings.grid.on,
                                        lang::tr!("Grille", "Grid", "Raster"),
                                    ))
                                    .on_hover_text(tip);
                                if r.clicked() {
                                    self.settings.grid.on ^= true;
                                }
                                if r.secondary_clicked() {
                                    self.edit_ui.prefs = true;
                                }
                            }
                            ui.separator();
                            let cab = on && self.view3d.in_cab();
                            let b = egui::Button::new(RichText::new("−").size(15.0));
                            if ui
                                .add_enabled(!cab, b)
                                .on_hover_text(lang::tr!("Dézoomer", "Zoom out", "Verkleinern"))
                                .clicked()
                            {
                                if on { self.view3d.zoom(0.8) } else { self.cam.zoom_at(anchor, 0.8) }
                            }
                            let b = egui::Button::new(RichText::new("+").size(15.0));
                            if ui
                                .add_enabled(!cab, b)
                                .on_hover_text(lang::tr!("Zoomer", "Zoom in", "Vergrößern"))
                                .clicked()
                            {
                                if on { self.view3d.zoom(1.25) } else { self.cam.zoom_at(anchor, 1.25) }
                            }
                            if ui
                                .button(lang::tr!("Ajuster", "Fit", "Einpassen"))
                                .on_hover_text(lang::tr!(
                                    "Voir tout le réseau (F)",
                                    "See the whole layout (F)",
                                    "Ganze Anlage zeigen (F)"
                                ))
                                .clicked()
                            {
                                self.see_all();
                            }
                        });
                    });
            });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let empty = self.layout.parts.is_empty();
        ui.horizontal_centered(|ui| {
            let operate_hint = match self.mode {
                // a tool in hand says what to do, in 3D too
                Mode::Operate if self.view3d.on && self.run.tool != Tool::Drive => Some(self.operate_status()),
                _ if self.view3d.on => Some(self.status_3d().to_owned()),
                Mode::Operate => Some(self.operate_status()),
                Mode::Relief => Some(
                    lang::tr!("Cliquez un raccord pour fixer sa hauteur · cliquez une voie pour son profil · F : tout voir", "Click a joint to set its height · click a track for its side view · F: see everything", "Klick auf eine Verbindung: Höhe festlegen · Klick auf ein Gleis: Höhenprofil · F: alles \
                     zeigen").to_owned(),
                ),
                Mode::Decor => Some(self.decor_status()),
                Mode::Build if self.table_editing() => Some(self.table_status().to_owned()),
                Mode::Build => None,
            };
            let hint = if let Some(h) = &operate_hint {
                h.as_str()
            } else if self.edit_ui.ruler.is_some() {
                lang::tr!("Règle : cliquez deux points pour la distance, un troisième pour l'angle · Échap : ranger la règle", "Ruler: click two points for the distance, a third for the angle · Esc: put the ruler away", "Lineal: zwei Punkte für den Abstand, ein dritter für den Winkel · Esc: Lineal weglegen")
            } else if self.edit_ui.bring {
                lang::tr!("Cliquez le point orange de la voie à amener ici · Échap : annuler", "Click the orange dot of the track to bring here · Esc: cancel", "Orangen Punkt des Gleises anklicken, das hierher soll · Esc: abbrechen")
            } else if let Some(h) = self.curve_hint().or_else(|| self.shaping_hint()) {
                h
            } else if self.build.active_end.is_some() {
                lang::tr!("Cliquez une pièce du catalogue — ou S droite · C courbe · G/D aiguillage · Tab : changer le sens · ⌫ : retirer", "Click a piece in the catalogue — or S straight · C curve · G/D turnout left/right · Tab: turn \
round · ⌫: remove", "Teil im Katalog anklicken — oder S Gerade · C Bogen · G/D Weiche links/rechts · Tab: \
                 umdrehen · ⌫: entfernen")
            } else if empty {
                lang::tr!("Choisissez un modèle, ou cliquez une pièce du catalogue pour commencer", "Choose a template, or click a piece in the catalogue to begin", "Zum Anfangen eine Vorlage wählen oder ein Teil im Katalog anklicken")
            } else if !self.selection.is_empty() {
                lang::tr!("Clic droit : plus d'actions · R : pivoter · ⌫ : supprimer · glissez pour déplacer · Échap : désélectionner", "Right-click: more actions · R: turn · ⌫: delete · drag to move · Esc: deselect", "Rechtsklick: weitere Aktionen · R: drehen · ⌫: löschen · ziehen: verschieben · Esc: Auswahl \
                 aufheben")
            } else {
                lang::tr!("Cliquez un point orange pour prolonger la voie · glissez une pièce pour la déplacer · ⇧ + glisser : sélection", "Click an orange dot to carry on the track · drag a piece to move it · ⇧ + drag: select", "Orangen Punkt anklicken, um dort weiterzubauen · Teil ziehen: verschieben · ⇧ + ziehen: \
                 auswählen")
            };
            ui.label(RichText::new(keys(hint)).color(pal.text_weak).small());
            ui.with_layout(ULayout::right_to_left(Align::Center), |ui| {
                let flat = !self.view3d.on;
                if flat {
                    ui.label(
                        RichText::new(format!("{:.0} %", self.cam.scale * 100.0 / 0.5)).small().color(pal.text_weak),
                    );
                }
                if let Some(p) = self.pointer_world.filter(|_| flat) {
                    ui.label(
                        RichText::new(format!("x {}   y {}", model::units::len(p.x), model::units::len(p.y)))
                            .small()
                            .monospace()
                            .color(pal.text_weak),
                    );
                }
                if self.dirty() {
                    ui.label(RichText::new(lang::tr!("● non enregistré", "● not saved", "● nicht gespeichert")).small().color(pal.warn));
                }
            });
        });
    }

    fn catalog_panel(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.add_space(6.0);

        ui.label(bold(lang::tr!("Catalogue", "Catalogue", "Katalog")).heading());
        ui.add_space(2.0);

        // catalogue chooser
        let current =
            self.cat.idx.and_then(|i| self.cat.lib.entries.get(i)).map_or("—".to_owned(), |e| e.title.clone());
        let mut chosen = None;
        egui::ComboBox::from_id_salt("catalog")
            .selected_text(current)
            .width(ui.available_width())
            .height(420.0)
            .show_named(ui, lang::tr!("Catalogue", "Catalogue", "Katalog"), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.cat.query).hint_text(lang::tr!(
                    "Filtrer les marques…",
                    "Filter the makes…",
                    "Marken filtern…"
                )));
                let q = self.cat.query.to_lowercase();
                for (i, e) in self.cat.lib.entries.iter().enumerate() {
                    if !q.is_empty() && !e.title.to_lowercase().contains(&q) {
                        continue;
                    }
                    let label = two_tone(
                        &e.title,
                        &lang::trf!(
                            "   {} · {} pièces",
                            "   {} · {} pieces",
                            "   {0} · {1} [[Teil|Teile]]",
                            e.scales.join(", "),
                            e.count
                        ),
                        &pal,
                    );
                    if ui.selectable_label(Some(i) == self.cat.idx, label).clicked() {
                        chosen = Some(i);
                    }
                }
            });
        if let Some(i) = chosen {
            self.cat.idx = Some(i);
            self.cat.kind = None;
            self.settings.catalog = self.cat.lib.entries.get(i).map(|e| e.title.clone());
        }
        ui.horizontal(|ui| {
            if ui
                .small_button(lang::tr!("Ouvrir un catalogue .xtp…", "Open an .xtp catalogue…", ".xtp-Katalog öffnen…"))
                .clicked()
            {
                self.open_catalog_file();
            }
            if ui
                .small_button(lang::tr!("+ Créer une pièce…", "+ Create a piece…", "+ Teil erstellen…"))
                .on_hover_text(lang::tr!(
                    "Dessiner une pièce sur mesure : droite, courbe, aiguillage, croisement…",
                    "Draw a piece to measure: straight, curve, turnout, crossing…",
                    "Teil nach Maß zeichnen: Gerade, Bogen, Weiche, Kreuzung…"
                ))
                .clicked()
            {
                self.open_part_designer(None);
            }
        });
        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.cat.search)
                .hint_text(lang::tr!("🔍  62188, R2, aiguillage…", "🔍  62188, R2, turnout…", "🔍  62188, R2, Weiche…"))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::selectable(
                        self.flex.on,
                        lang::tr!("〰 Voie flexible", "〰 Flexible track", "〰 Flexgleis"),
                    )
                    .min_size(UVec2::new(0.0, 26.0)),
                )
                .on_hover_text(lang::tr!(
                    "Tracer de la voie flexible depuis une extrémité, ou relier deux extrémités (V)",
                    "Draw flexible track from an end, or join two ends (V)",
                    "Flexgleis von einem Ende aus zeichnen oder zwei Enden verbinden (V)"
                ))
                .clicked()
            {
                self.toggle_flex();
            }
            self.curve_button(ui);
            self.helix_button(ui);
        });
        self.helix_panel(ui);
        self.table_tools(ui);
        if self.flex.on {
            ui.label(
                RichText::new(if self.flex.from.is_none() {
                    lang::tr!("Cliquez une extrémité libre pour commencer.", "Click a free end to begin.", "Zum Beginnen ein freies Ende anklicken.").to_owned()
                } else {
                    keys(lang::tr!("Cliquez où finir la voie, ou sur une autre extrémité pour les relier. ⇧ : droite · Échap : terminer.", "Click where the track should end, or another end to join them. ⇧: straight · Esc: finish.", "Klicken Sie dorthin, wo das Gleis enden soll, oder auf ein anderes Ende, um beide zu \
                     verbinden. ⇧: gerade · Esc: fertig."))
                })
                .small()
                .color(pal.accent),
            );
            self.ease_choice(ui);
        }

        let parts = match self.cat.idx.map(|i| self.cat.lib.get(i)) {
            Some(Ok(l)) => {
                if l.skipped > 0 {
                    ui.label(
                        RichText::new(lang::trf!(
                            "{0} pièce{1} non lisible{1} ignorée{1}",
                            "{0} unreadable piece{1} left out",
                            "{0} [[unlesbares Teil|unlesbare Teile]] ausgelassen{1:.0}",
                            l.skipped,
                            plural(l.skipped)
                        ))
                        .small()
                        .color(pal.text_weak),
                    );
                }
                l.parts.clone()
            }
            Some(Err(e)) => {
                ui.colored_label(pal.error, e);
                return;
            }
            None => return,
        };
        let kinds: Vec<PartKind> = PartKind::ALL.into_iter().filter(|k| parts.iter().any(|p| p.kind == *k)).collect();
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui.selectable_label(self.cat.kind.is_none(), lang::tr!("Tout", "All", "Alle")).clicked() {
                self.cat.kind = None;
            }
            for k in &kinds {
                if ui.selectable_label(self.cat.kind == Some(*k), k.label()).clicked() {
                    self.cat.kind = if self.cat.kind == Some(*k) { None } else { Some(*k) };
                }
            }
        });
        ui.add_space(4.0);

        let q = self.cat.search.to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        let visible: Vec<&Arc<PartDef>> = parts
            .iter()
            .filter(|p| self.cat.kind.is_none_or(|k| p.kind == k))
            .filter(|p| {
                let hay = format!("{} {}", p.search_text(), describe(&p.description).to_lowercase());
                words.iter().all(|w| hay.contains(w))
            })
            .collect();

        let own = self.showing_own_parts();
        if own {
            ui.label(
                RichText::new(lang::tr!(
                    "Clic droit sur une pièce : modifier ou supprimer",
                    "Right-click a piece: change or delete it",
                    "Rechtsklick auf ein Teil: ändern oder löschen"
                ))
                .small()
                .color(pal.text_weak),
            );
        }
        let mut hovered = None;
        let mut clicked = None;
        let mut edit_own: Option<(String, bool)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if visible.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(lang::tr!(
                            "Aucune pièce ne correspond",
                            "No piece matches",
                            "Kein passendes Teil"
                        ))
                        .color(pal.text_weak),
                    )
                });
            }
            for kind in &kinds {
                let group: Vec<_> = visible.iter().filter(|p| p.kind == *kind).collect();
                if group.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                ui.label(bold(kind.label().to_uppercase()).small().color(pal.text_weak));
                for p in group {
                    let r = self.part_card(ui, p);
                    if r.hovered() {
                        hovered = Some((*p).clone());
                    }
                    if r.clicked() {
                        clicked = Some((*p).clone());
                    }
                    if own {
                        r.context_menu(|ui| {
                            if ui.button(lang::tr!("Modifier…", "Change…", "Ändern…")).clicked() {
                                edit_own = Some((p.id.clone(), false));
                            }
                            ui.menu_button(
                                lang::tr!(
                                    "Supprimer de Mes pièces",
                                    "Delete from My pieces",
                                    "Aus „Meine Teile“ löschen"
                                ),
                                |ui| {
                                    if ui
                                        .button(
                                            RichText::new(lang::tr!(
                                                "Confirmer la suppression",
                                                "Confirm deletion",
                                                "Löschen bestätigen"
                                            ))
                                            .color(pal.error),
                                        )
                                        .clicked()
                                    {
                                        edit_own = Some((p.id.clone(), true));
                                        ui.close();
                                    }
                                },
                            );
                        });
                    }
                }
            }
        });
        // the turntable / traverser form shows its part at the active end while open
        self.cat.hovered = hovered.or_else(|| self.table_preview());
        if let Some(p) = clicked {
            self.place_part(p);
        }
        match edit_own {
            Some((id, false)) => self.open_part_designer(Some(&id)),
            Some((id, true)) => self.delete_own_part(&id),
            None => {}
        }
    }

    fn part_card(&self, ui: &mut Ui, p: &PartDef) -> egui::Response {
        let pal = &self.pal;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(UVec2::new(w, 58.0), Sense::click());
        let fill = if resp.hovered() { pal.card_hover } else { pal.card };
        let stroke = if resp.hovered() { pal.accent } else { pal.border };
        ui.painter().rect(rect, CornerRadius::same(10), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        let thumb = Rect::from_min_size(rect.min + UVec2::new(6.0, 6.0), UVec2::new(76.0, 46.0));
        ui.painter().rect_filled(thumb, CornerRadius::same(6), pal.bg);
        render::draw_thumbnail(ui.painter(), thumb.shrink(3.0), p, pal);
        let x = thumb.max.x + 10.0;
        // what it is first, the article number second
        let desc = describe(&p.description);
        let max_chars = ((rect.max.x - x - 8.0) / 7.2) as usize;
        let desc = if desc.chars().count() > max_chars {
            format!("{}…", desc.chars().take(max_chars.saturating_sub(1)).collect::<String>())
        } else {
            desc
        };
        let mut job = egui::text::LayoutJob::default();
        let mut fmt = egui::TextFormat { font_id: FontId::proportional(13.5), color: pal.text, ..Default::default() };
        fmt.coords.push("wght", 600.0);
        job.append(&desc, 0.0, fmt);
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(x, rect.min.y + 11.0), galley, pal.text);
        let article = if p.article.is_empty() {
            model::system_name(&p.system).to_owned()
        } else {
            format!("{}  ·  {}", p.article, model::system_name(&p.system))
        };
        ui.painter().text(
            Pos2::new(x, rect.min.y + 32.0),
            Align2::LEFT_TOP,
            article,
            FontId::proportional(11.5),
            pal.text_weak,
        );
        ui.add_space(4.0);
        let tip = if self.build.active_end.is_some() {
            lang::tr!(
                "Cliquer : ajouter à l'extrémité active",
                "Click: add to the active end",
                "Klick: am aktiven Ende anfügen"
            )
        } else {
            lang::tr!("Cliquer : poser la pièce", "Click: lay the piece", "Klick: Teil verlegen")
        };
        let label = format!("{} {}", p.article, describe(&p.description));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        resp.on_hover_text(format!("{}\n{}\n{}", describe(&p.description), model::system_name(&p.system), tip))
    }

    fn section(ui: &mut Ui, pal: &Palette, title: &str) {
        ui.add_space(10.0);
        ui.label(bold(title.to_uppercase()).small().color(pal.text_weak));
        ui.add_space(2.0);
    }

    fn inspector(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let a = self.analysis().clone();
        let flat = self.layout.heights.is_empty();
        let relief = self.elevations().clone();
        let clashes = relief.faults(&self.layout).len();
        let max_grade = self.layout.relief.max_grade;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            Self::section(ui, &pal, lang::tr!("Vérification", "Checks", "Prüfung"));
            if self.layout.parts.is_empty() {
                ui.label(RichText::new(lang::tr!("Aucune voie pour l'instant", "No track yet", "Noch kein Gleis")).color(pal.text_weak));
            } else {
                let badge = |ui: &mut Ui, color: Color32, icon: &str, text: String| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon).color(color).strong());
                        ui.label(text);
                    });
                };
                if a.is_closed() {
                    badge(
                        ui,
                        pal.ok,
                        "✔",
                        lang::tr!("Circuit fermé, tout est raccordé", "Loop closed, everything is connected", "Kreis geschlossen, alles ist verbunden").into(),
                    );
                } else {
                    let n = a.free_ends().count();
                    if n > 0 {
                        badge(
                            ui,
                            pal.warn,
                            "●",
                            lang::trf!("{n} extrémité{} libre{}", "{n} free end{0}{1:.0}", "{n} [[freies Ende|freie Enden]]{0:.0}{1:.0}", plural(n), plural(n)),
                        );
                    }
                }
                if !a.gaps.is_empty() {
                    let worst = a.gaps.iter().map(|g| g.distance).fold(0.0, f64::max);
                    let n = a.gaps.len();
                    badge(
                        ui,
                        pal.error,
                        "✖",
                        lang::trf!(
                            "{n} raccord{} imparfait{} (jusqu'à {worst:.1} mm)",
                            "{n} imperfect joint{0} (up to {worst:.1} mm){1:.0}", "{n} [[ungenaue Verbindung|ungenaue Verbindungen]] (bis {worst:.1} mm){0:.0}{1:.0}",
                            plural(n),
                            plural(n)
                        ),
                    );
                }
                if !a.off_table.is_empty() {
                    let n = a.off_table.len();
                    badge(
                        ui,
                        pal.error,
                        "✖",
                        lang::trf!("{n} pièce{} hors de la table", "{n} piece{} off the table", "{n} [[Teil|Teile]] außerhalb der Platte{0:.0}", plural(n)),
                    );
                }
                if !flat {
                    let g = relief.max_grade();
                    let text =
                        lang::trf!("Pente maximale {:.1} %", "Steepest grade {:.1}%", "Größte Steigung {0:.1} %", g).replace('.', lang::point());
                    if g > max_grade {
                        badge(ui, pal.error, "✖", text);
                    } else {
                        badge(ui, pal.ok, "✔", text);
                    }
                }
                if clashes > 0 {
                    let (n, s) = (clashes, plural(clashes));
                    let text = if flat {
                        lang::trf!(
                            "{n} croisement{s} de voies au même niveau : posez une pièce de croisement, ou un pont (▲ Altitudes)",
                            "{n} track crossing{s} on the same level: use a crossing piece, or a bridge (▲ Heights)", "{n} [[Gleiskreuzung|Gleiskreuzungen]] auf gleicher Höhe: Kreuzung oder Brücke verwenden (▲ \
                             Höhen)"
                        )
                    } else {
                        lang::trf!("{n} croisement{s} trop bas", "{n} crossing{s} too low", "{n} [[Überführung|Überführungen]] zu niedrig")
                    };
                    let (color, icon) = if flat { (pal.warn, "●") } else { (pal.error, "✖") };
                    badge(ui, color, icon, text);
                }
                if a.gaps.is_empty() && a.off_table.is_empty() {
                    badge(ui, pal.ok, "✔", lang::tr!("Aucun défaut de raccord", "No faulty joint", "Keine fehlerhafte Verbindung").into());
                }
            }

            Self::section(ui, &pal, lang::tr!("Liste des pièces", "Parts list", "Stückliste"));
            if a.bom.is_empty() {
                ui.label(
                    RichText::new(lang::tr!(
                        "La liste se remplit au fil du tracé",
                        "The list fills up as you lay track", "Die Liste füllt sich beim Verlegen"
                    ))
                    .color(pal.text_weak),
                );
            } else {
                egui::Grid::new("bom").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    for b in &a.bom {
                        if b.is_flex() {
                            ui.label(bold(format!("{} m", crate::library::fr(b.length / 1000.0, 2))));
                            ui.label(RichText::new("flexible").monospace());
                            let t = lang::trf!(
                                "{} ({} tronçon{})",
                                "{} ({} stretch{})", "{0} ({1} [[Stück|Stücke]]){2:.0}",
                                b.description,
                                b.count,
                                plural(b.count)
                            );
                            ui.label(RichText::new(t).small().color(pal.text_weak));
                        } else {
                            ui.label(bold(format!("{}×", b.count)));
                            ui.label(RichText::new(&b.article).monospace());
                            ui.label(RichText::new(describe(&b.description)).small().color(pal.text_weak));
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(4.0);
                ui.label(bold(lang::trf!(
                    "{} pièce{} · {} m de voie",
                    "{} piece{} · {} m of track", "{0} [[Teil|Teile]] · {2} m Gleis{1:.0}",
                    a.item_count(),
                    plural(a.item_count()),
                    crate::library::fr(a.track_length / 1000.0, 2)
                )));
                if !self.settings.owned.is_empty() {
                    let n: usize = a.bom.iter().map(|b| self.settings.owned.missing(b)).sum();
                    let t = if n == 0 {
                        lang::tr!("Vous avez déjà tout", "You already have everything", "Sie haben schon alles").to_owned()
                    } else {
                        lang::trf!("{n} à acheter, vous avez le reste", "{n} to buy, you have the rest", "{n} zu kaufen, den Rest haben Sie")
                    };
                    ui.label(RichText::new(t).small().color(if n == 0 { pal.ok } else { pal.text_weak }));
                }
                if ui
                    .button(lang::tr!("Commander…", "Order…", "Bestellen…"))
                    .on_hover_text(lang::tr!(
                        "Liens de recherche par article, demande pour un assistant IA",
                        "Search links for each article, request for an AI assistant", "Suchlinks für jeden Artikel, Anfrage für einen KI-Assistenten"
                    ))
                    .clicked()
                {
                    self.show_order = true;
                }
                if ui.small_button(lang::tr!("Copier la liste", "Copy the list", "Liste kopieren")).clicked() {
                    let t = self.bom_text();
                    ui.ctx().copy_text(t);
                    self.notify(
                        lang::tr!("Liste copiée dans le presse-papiers", "List copied to the clipboard", "Liste in die Zwischenablage kopiert"),
                        ToastKind::Info,
                    );
                }
            }
            self.cut_list_ui(ui);

            if !self.selection.is_empty() {
                Self::section(ui, &pal, lang::tr!("Sélection", "Selection", "Auswahl"));
                if let [id] = self.selection[..] {
                    if let Some(p) = self.layout.part(id) {
                        let d = self.layout.def_of(p);
                        ui.label(bold(format!("{}  {}", d.article, describe(&d.description))));
                        ui.label(RichText::new(model::system_name(&d.system)).small().color(pal.text_weak));
                        let mut info = lang::trf!("Longueur {}", "Length {}", "Länge {0}", model::units::small(d.length()));
                        if let Some(r) = d.min_radius() {
                            info += &lang::trf!(" · rayon {}", " · radius {}", " · Radius {0}", model::units::small(r));
                        }
                        ui.label(RichText::new(info).small().color(pal.text_weak));
                    }
                    self.motor_inspector(ui, id);
                } else {
                    ui.label(lang::trf!("{} pièces sélectionnées", "{} pieces selected", "{0} [[Teil|Teile]] ausgewählt", self.selection.len()));
                }
                ui.horizontal(|ui| {
                    if ui.button("⟲ 15°").on_hover_text("R").clicked() {
                        self.rotate_selection(ROTATE_STEP);
                    }
                    if ui.button("⟳ 15°").on_hover_text(keys("⇧R")).clicked() {
                        self.rotate_selection(-ROTATE_STEP);
                    }
                    if ui
                        .button(RichText::new(lang::tr!("Supprimer", "Delete", "Löschen")).color(pal.error))
                        .on_hover_text(lang::tr!("Suppr", "Del", "Entf"))
                        .clicked()
                    {
                        self.delete_selection();
                    }
                });
                self.angle_field(ui);
                if let Some(&id) = self.selection.first() {
                    self.shaping_buttons(ui, id);
                    self.look_section(ui, id);
                }
            }

            self.table_section(ui);
        });
    }

    // ------------------------------------------------------------------ canvas

    /// A click on a piece: it is chosen with its group, or added to what is chosen with ⇧.
    fn click_part(&mut self, id: PartId, shift: bool) {
        let mates = self.layout.with_groups(&[id]);
        if shift == self.settings.habits.click_adds {
            self.selection = mates;
        } else if self.selection.contains(&id) {
            self.selection.retain(|s| !mates.contains(s));
        } else {
            self.selection.extend(mates);
        }
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        self.cam.viewport = resp.rect;
        let ctx = ui.ctx().clone();
        let pal = self.pal;

        if self.fit_pending && resp.rect.width() > 10.0 {
            let b = self.layout.table.bounds().union(self.layout.bounds()).expand(60.0);
            self.cam.fit(b, 30.0);
            self.fit_pending = false;
        }

        // --- navigation: trackpad scroll pans, pinch / ⌘-scroll zooms
        let hover = resp.hover_pos().filter(|_| !self.edit_ui.taking_picture());
        self.pointer_world = hover.map(|p| self.cam.to_world(p));
        // Navigate whenever the pointer is over the canvas, even above overlays like the start card.
        let nav_pos = ctx.pointer_hover_pos().filter(|_| resp.contains_pointer());
        if let Some(hp) = nav_pos {
            let (scroll, zoom) = ctx.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
            if zoom != 1.0 {
                self.cam.zoom_at(hp, zoom as f64);
            } else if scroll != UVec2::ZERO {
                self.cam.pan(scroll);
            }
        }

        self.analysis();
        let a = self.analysis.clone();
        let world = hover.map(|p| self.cam.to_world(p));
        let end_under = |me: &Self, p: Pos2| -> Option<EndRef> {
            a.open
                .iter()
                .map(|(r, e)| (r, me.cam.to_screen(e.pos).distance(p)))
                .filter(|(_, d)| *d < 11.0)
                .min_by(|x, y| x.1.total_cmp(&y.1))
                .map(|(r, _)| *r)
        };
        let pick_tol = (14.0 / self.cam.scale).max(8.0);
        let hovered_end = hover.and_then(|p| end_under(self, p));
        let hovered_part = if hovered_end.is_none() { world.and_then(|w| self.layout.pick(w, pick_tol)) } else { None };

        // --- clicks
        let shift_now = ctx.input(|i| i.modifiers.shift);
        let edit_table = self.table_editing();
        let can_turn = !edit_table
            && !self.arrange.busy()
            && !self.shaping()
            && !self.flex.on
            && self.edit_ui.ruler.is_none()
            && !self.edit_ui.bring;
        let turn_at = |me: &Self, p: Pos2| can_turn && end_under(me, p).is_none() && me.turn_corner_at(p).is_some();
        if edit_table {
            self.table_input(&resp, &ctx);
        } else if self.arrange.busy() {
            if let Some(w) = world.filter(|_| resp.clicked()) {
                if self.arrange.align {
                    self.align_click(w);
                } else {
                    self.curve_click(hovered_end, w, shift_now);
                }
            }
        } else if self.shaping_input(&resp, &ctx) || self.names_input(&resp, &ctx) {
            // a handle, a turnout or a name took the pointer
        } else if resp.clicked() && self.flex.on {
            self.flex_click(hovered_end, world, shift_now);
        } else if resp.clicked() && self.edit_ui.ruler.is_some() {
            if let Some(w) = world {
                self.ruler_click(w);
            }
        } else if resp.clicked() && self.edit_ui.bring {
            if let Some(e) = hovered_end {
                self.bring_here(e);
            }
        } else if resp.clicked() {
            let shift = shift_now;
            if let Some(e) = hovered_end {
                self.build.active_end = Some(e);
                self.build.last_attach = None;
            } else if let Some(id) = hovered_part {
                self.click_part(id, shift);
            } else if !self.settings.habits.keep_selection && !hover.is_some_and(|p| turn_at(self, p)) {
                self.selection.clear();
            }
        }
        if !edit_table && resp.secondary_clicked() {
            self.build.menu_part = hovered_part;
            self.edit_ui.context_end = hovered_end;
            self.build.menu_at = world;
            if let Some(id) = hovered_part
                && !self.selection.contains(&id)
            {
                self.selection = self.layout.with_groups(&[id]);
            }
        }

        // --- drags
        let shaped = self.shape_dragging() || self.arrange.dragging();
        if !edit_table && !shaped && resp.drag_started() {
            let shift = ctx.input(|i| i.modifiers.shift);
            let press = ctx.input(|i| i.pointer.press_origin()).or(hover);
            let on_part = press.and_then(|p| self.layout.pick(self.cam.to_world(p), pick_tol));
            self.build.drag = Some(if shift {
                Drag::Box { start: press.unwrap_or_default() }
            } else if let Some(p) = press.filter(|p| turn_at(self, *p)) {
                self.start_turn(p);
                Drag::Turn
            } else if let Some(id) = on_part {
                if !self.selection.contains(&id) {
                    self.selection = self.layout.with_groups(&[id]);
                }
                let first = self.selection.first().and_then(|id| self.layout.world_end(*id, 0)).map(|e| e.pos);
                let at = press.map(|p| self.cam.to_world(p)).unwrap_or_default();
                Drag::Move { moved: false, snap: None, grab: at - first.unwrap_or(at) }
            } else {
                Drag::Pan
            });
        }
        if resp.dragged() {
            let delta = resp.drag_delta();
            let now = ctx.input(|i| i.pointer.latest_pos()).map(|p| self.cam.to_world(p));
            let place = now.map(|w| match self.build.drag {
                Some(Drag::Move { grab, .. }) => self.grid_point(w - grab),
                _ => w,
            });
            match &mut self.build.drag {
                Some(Drag::Pan) => self.cam.pan(delta),
                Some(Drag::Turn) => {
                    if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
                        self.turn_to(p, shift_now);
                    }
                }
                Some(Drag::Move { moved, snap, .. }) => {
                    if !*moved {
                        self.history.record(&self.layout);
                        *moved = true;
                    }
                    let sel = self.selection.clone();
                    let first = sel.first().and_then(|id| self.layout.world_end(*id, 0)).map(|e| e.pos);
                    let d = place.zip(first).map_or(Vec2::ZERO, |(p, f)| p - f);
                    self.layout.translate(&sel, d);
                    *snap = (self.settings.show.magnet)
                        .then(|| self.layout.find_snap(&sel, SNAP_PX / self.cam.scale, SNAP_ANGLE))
                        .flatten();
                    self.rev += 1;
                    self.build.last_attach = None;
                }
                _ => {}
            }
        }
        if resp.drag_stopped() {
            self.turn = None;
            match self.build.drag.take() {
                Some(Drag::Move { moved: true, snap: Some(m), .. }) => {
                    let sel = self.selection.clone();
                    self.layout.transform_group(&sel, m);
                    self.rev += 1;
                    self.notify(lang::tr!("Raccordé ✔", "Connected ✔", "Verbunden ✔"), ToastKind::Success);
                }
                Some(Drag::Box { start }) => {
                    if let Some(end) = hover.or(ctx.input(|i| i.pointer.latest_pos())) {
                        let mut b = Bounds::EMPTY;
                        b.include(self.cam.to_world(start));
                        b.include(self.cam.to_world(end));
                        self.selection = self.layout.with_groups(&self.layout.parts_in(b));
                    }
                }
                _ => {}
            }
        }
        let a = self.analysis().clone();

        // --- drawing
        painter.rect_filled(resp.rect, 0.0, pal.canvas);
        self.draw_backdrop(&painter);

        self.draw_decor_under(&painter, &ctx);
        self.draw_clearance(&painter);
        let on_corner = hover.is_some_and(|p| turn_at(self, p));
        let hl_part = if self.build.drag.is_none() && !edit_table && !on_corner { hovered_part } else { None };
        for i in self.draw_order() {
            let p = &self.layout.parts[i];
            let look = if self.selection.contains(&p.id) {
                PartLook { halo: Some(pal.accent.gamma_multiply(0.45)), alpha: 1.0, ..PartLook::NORMAL }
            } else if hl_part == Some(p.id) {
                PartLook { halo: Some(pal.accent.gamma_multiply(0.18)), alpha: 1.0, ..PartLook::NORMAL }
            } else {
                PartLook::NORMAL
            };
            self.draw_track(&painter, p, &look);
        }

        for s in &self.layout.signals {
            if let Some((p, dir)) = model::sim::signal_marker(&self.layout, s) {
                let aspect = if s.closed { model::sim::Aspect::Stop } else { model::sim::Aspect::Clear };
                self.draw_signal(&painter, p, dir, aspect, false, 0.8);
            }
        }

        self.draw_decor_over(&painter);
        self.draw_mates(&painter);
        self.draw_names(&painter);
        self.draw_clashes(&painter);
        self.shaping_preview(&painter);
        self.draw_arranging(&painter, hovered_end, world, shift_now);

        self.draw_table_overlay(&painter);
        self.draw_ruler(&painter, world);

        // ghost preview of the catalogue card under the mouse
        if let (Some(def), Some(e)) = (&self.cat.hovered, self.build.active_end)
            && let Some(target) = self.layout.world_end(e.part, e.end)
        {
            let t = Pose::mating_transform(def.ends[0], target);
            render::draw_part(
                &painter,
                &self.cam,
                def,
                &t,
                &PartLook { halo: Some(pal.accent.gamma_multiply(0.25)), alpha: 0.55, ..PartLook::NORMAL },
                &pal,
            );
        }

        // gaps
        for g in &a.gaps {
            let c = self.cam.to_screen(g.at);
            painter.circle_stroke(c, 11.0, Stroke::new(2.5, pal.error));
            painter.text(
                c + UVec2::new(14.0, -14.0),
                Align2::LEFT_BOTTOM,
                crate::library::tidy_numbers(&format!("{:.1} mm · {:.1}°", g.distance, g.angle.to_degrees())),
                FontId::proportional(11.5),
                pal.error,
            );
        }

        self.draw_shaping(&painter);
        // open ends
        let t = ctx.input(|i| i.time);
        let pulse = ((t * 2.2).sin() * 0.5 + 0.5) as f32;
        for (r, e) in a.free_ends() {
            let active = self.build.active_end == Some(*r);
            if !active && (self.settings.show.ends || hovered_end == Some(*r)) {
                render::draw_open_end(&painter, &self.cam, e, false, 0.0, &pal);
                if hovered_end == Some(*r) {
                    painter.circle_stroke(self.cam.to_screen(e.pos), 9.0, Stroke::new(2.0, pal.accent));
                }
            }
        }
        if let Some(e) = self.build.active_end.and_then(|e| self.layout.world_end(e.part, e.end)) {
            render::draw_open_end(&painter, &self.cam, &e, true, pulse, &pal);
            // what to do next, right where the user is looking
            if self.cat.hovered.is_none() && self.build.drag.is_none() && !self.flex.on {
                let at = self.cam.to_screen(e.pos) + UVec2::new(18.0, -34.0);
                let text = lang::tr!(
                    "Choisissez une pièce à gauche — S droite · C courbe · G/D aiguillage · Tab : sens",
                    "Choose a piece on the left — S straight · C curve · G/D turnout · Tab: turn round",
                    "Links ein Teil wählen — S Gerade · C Bogen · G/D Weiche links/rechts · Tab: umdrehen"
                );
                let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.0), Color32::WHITE);
                let r = Rect::from_min_size(at, g.size()).expand2(UVec2::new(10.0, 6.0));
                painter.rect_filled(r, 12.0, pal.accent.gamma_multiply(0.92));
                painter.galley(r.min + UVec2::new(10.0, 6.0), g, Color32::WHITE);
            }
            ctx.request_repaint();
        }

        if self.flex.on {
            self.flex_preview(&painter, hovered_end, world, shift_now);
        }

        // snap preview while dragging
        if let Some(Drag::Move { snap: Some(m), .. }) = &self.build.drag {
            let sel = self.selection.clone();
            if let Some(&(_, e)) = a.open.iter().find(|(r, e)| {
                sel.contains(&r.part)
                    && a.open.iter().any(|(o, oe)| !sel.contains(&o.part) && m.apply_pose(*e).mates_with(oe, 0.5, 0.02))
            }) {
                let c = self.cam.to_screen(m.apply_pose(e).pos);
                painter.circle_stroke(c, 12.0, Stroke::new(3.0, pal.ok));
            }
        }

        if let Some(Drag::Box { start }) = &self.build.drag
            && let Some(h) = hover
        {
            let r = Rect::from_two_pos(*start, h);
            painter.rect_filled(r, 4.0, pal.accent_soft);
            painter.rect_stroke(r, 4.0, Stroke::new(1.0, pal.accent), StrokeKind::Inside);
        }

        let free = can_turn && self.build.drag.is_none() && hover.is_some() && hovered_end.is_none();
        self.draw_turning(&painter, free);

        // tooltip-like label for hovered part
        if let (Some(id), Some(hp), None) = (hl_part, hover, &self.build.drag)
            && let Some(p) = self.layout.part(id)
        {
            let d = self.layout.def_of(p);
            let text = format!("{}  {}", d.article, describe(&d.description));
            let pos = hp + UVec2::new(14.0, 18.0);
            let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), pal.text);
            let r = Rect::from_min_size(pos, galley.size()).expand2(UVec2::new(8.0, 5.0));
            painter.rect(r, 6.0, pal.card, Stroke::new(1.0, pal.border), StrokeKind::Inside);
            painter.galley(pos, galley, pal.text);
        }

        // context menu
        let ctx_part = self.build.menu_part;
        resp.context_menu(|ui| {
            if ctx_part.is_none() {
                if let Some(e) = self.edit_ui.context_end {
                    let other = self.build.active_end.is_some_and(|a| a != e);
                    let b = egui::Button::new(lang::tr!(
                        "Amener cette voie à l'extrémité active",
                        "Bring this track to the active end",
                        "Dieses Gleis zum aktiven Ende holen"
                    ));
                    if ui
                        .add_enabled(other, b)
                        .on_disabled_hover_text(lang::tr!(
                            "Cliquez d'abord l'extrémité d'arrivée",
                            "First click the end it should reach",
                            "Klicken Sie zuerst das Ende an, zu dem es soll"
                        ))
                        .clicked()
                    {
                        self.bring_here(e);
                        ui.close();
                    }
                    return;
                }
                ui.label(
                    RichText::new(lang::tr!("Aucune pièce ici", "No piece here", "Hier liegt kein Teil"))
                        .color(pal.text_weak),
                );
                if ui.button(lang::tr!("Ajuster la vue", "Fit the view", "Ansicht einpassen")).clicked() {
                    self.fit_pending = true;
                    ui.close();
                }
                return;
            }
            if ui.button(lang::tr!("Pivoter de 15° ⟲", "Turn by 15° ⟲", "Um 15° drehen ⟲")).clicked() {
                self.rotate_selection(ROTATE_STEP);
                ui.close();
            }
            if ui.button(lang::tr!("Pivoter de 15° ⟳", "Turn by 15° ⟳", "Um 15° drehen ⟳")).clicked() {
                self.rotate_selection(-ROTATE_STEP);
                ui.close();
            }
            if ui.button(lang::tr!("Faire demi-tour (180°)", "Turn right round (180°)", "Umkehren (180°)")).clicked()
            {
                self.rotate_selection(std::f64::consts::PI);
                ui.close();
            }
            let cuts = ctx_part
                .and_then(|id| self.layout.part(id))
                .is_some_and(|p| self.layout.def_of(p).ends.len() > 1 && self.layout.def_of(p).mover.is_none());
            if cuts
                && let (Some(id), Some(w)) = (ctx_part, self.build.menu_at)
                && ui.button(lang::tr!("✂ Couper ici", "✂ Cut here", "✂ Hier trennen")).clicked()
            {
                self.cut_here(id, w);
                ui.close();
            }
            let is_flex = ctx_part
                .and_then(|id| self.layout.part(id))
                .is_some_and(|p| self.layout.def_of(p).system == model::FLEX_SYSTEM);
            if is_flex && let (Some(id), Some(w)) = (ctx_part, self.build.menu_at) {
                let tip = lang::tr!(
                    "Deux poignées pour donner à la voie la forme voulue",
                    "Two handles to give the track the shape you want",
                    "Zwei Griffe, mit denen Sie das Gleis in die gewünschte Form bringen"
                );
                if ui
                    .button(lang::tr!("Ajuster la courbe", "Bend the curve", "Bogen anpassen"))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.start_bend(id);
                    ui.close();
                }
                let tip = lang::tr!(
                    "Construire un aiguillage dans cette voie",
                    "Build a turnout into this track",
                    "Eine Weiche in dieses Gleis einbauen"
                );
                if ui
                    .button(lang::tr!("Poser un aiguillage ici…", "Lay a turnout here…", "Hier Weiche einbauen…"))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.start_turnout(id, w);
                    ui.close();
                }
            }
            if self.layout.layers.len() > 1 {
                ui.menu_button(lang::tr!("Mettre sur le calque", "Put on layer", "Auf Ebene legen"), |ui| {
                    let names: Vec<String> = self.layout.layers.iter().map(|l| l.name.clone()).collect();
                    for (i, name) in names.iter().enumerate() {
                        if ui.button(name).clicked() {
                            let sel = self.selection.clone();
                            self.edit(|l| l.set_parts_layer(&sel, i));
                            ui.close();
                        }
                    }
                });
            }
            self.shaping_menu(ui, ctx_part);
            if ui
                .button(lang::tr!("Toute la voie raccordée", "All connected track", "Alle verbundenen Gleise"))
                .on_hover_text(lang::tr!(
                    "Sélectionner ce qui y est joint",
                    "Select everything joined to it",
                    "Alles auswählen, was daran hängt"
                ))
                .clicked()
            {
                self.selection = self.layout.connected(&self.selection);
                ui.close();
            }
            ui.separator();
            if ui.button(RichText::new(lang::tr!("Supprimer", "Delete", "Löschen")).color(pal.error)).clicked() {
                self.delete_selection();
                ui.close();
            }
        });

        if self.layout.parts.is_empty() && !edit_table {
            self.empty_state(ui, resp.rect);
        }
    }

    fn draw_backdrop(&self, painter: &egui::Painter) {
        let pal = &self.pal;
        let cam = &self.cam;
        // dot grid every 10 cm (or 1 m when zoomed out)
        let step = if cam.len(100.0) >= 14.0 { 100.0 } else { 1000.0 };
        let vis = cam.visible_world();
        let (x0, x1) = ((vis.min.x / step).floor() as i64, (vis.max.x / step).ceil() as i64);
        let (y0, y1) = ((vis.min.y / step).floor() as i64, (vis.max.y / step).ceil() as i64);
        if (x1 - x0) * (y1 - y0) < 40_000 {
            for i in x0..=x1 {
                for j in y0..=y1 {
                    painter.circle_filled(
                        cam.to_screen(Vec2::new(i as f64 * step, j as f64 * step)),
                        1.1,
                        pal.canvas_dots,
                    );
                }
            }
        }
        // the grid that holds things, when it is on and wide enough to be seen
        let s = self.settings.grid.step.max(1.0);
        if self.settings.grid.on && !self.view3d.on && cam.len(s) >= 5.0 {
            self.draw_table(painter);
            let line = Stroke::new(1.0, pal.accent.gamma_multiply(0.16));
            for i in (vis.min.x / s).floor() as i64..=(vis.max.x / s).ceil() as i64 {
                let x = i as f64 * s;
                painter.line_segment(
                    [cam.to_screen(Vec2::new(x, vis.min.y)), cam.to_screen(Vec2::new(x, vis.max.y))],
                    line,
                );
            }
            for j in (vis.min.y / s).floor() as i64..=(vis.max.y / s).ceil() as i64 {
                let y = j as f64 * s;
                painter.line_segment(
                    [cam.to_screen(Vec2::new(vis.min.x, y)), cam.to_screen(Vec2::new(vis.max.x, y))],
                    line,
                );
            }
            return;
        }
        self.draw_table(painter);
    }

    fn empty_state(&mut self, ui: &mut Ui, canvas: Rect) {
        let pal = self.pal;
        let size = UVec2::new(420.0, 250.0);
        let rect = Rect::from_center_size(canvas.center(), size);
        let mut chosen = None;
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            egui::Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(14)
                .inner_margin(Margin::same(20))
                .shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(30) })
                .show(ui, |ui| {
                    ui.set_width(size.x - 40.0);
                    ui.label(bold(lang::tr!("Commencez votre réseau", "Start your layout", "Beginnen Sie Ihre Anlage")).heading());
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(lang::tr!("Partez d'un modèle, ou cliquez une pièce du catalogue : elle se pose, puis les suivantes s'enchaînent toutes seules.", "Begin with a template, or click a piece in the catalogue: it is laid, then the next ones \
follow on by themselves.", "Beginnen Sie mit einer Vorlage oder klicken Sie ein Teil im Katalog an: Es wird verlegt, \
                         und die nächsten schließen von selbst an."))
                            .color(pal.text_weak),
                    );
                    ui.add_space(10.0);
                    for t in Template::ALL {
                        let b = egui::Button::new(two_tone(t.title_fr(), &format!("  —  {}", t.description_fr()), &pal))
                            .min_size(UVec2::new(ui.available_width(), 30.0));
                        if ui.add(b).clicked() {
                            chosen = Some(t);
                        }
                    }
                });
        });
        if let Some(t) = chosen {
            self.apply_template(t);
        }
    }

    /// The current message, over everything; long ones and errors stay longer and can be closed.
    fn toast_area(&mut self, ctx: &egui::Context, canvas: Rect) {
        let now = ctx.input(|i| i.time);
        let Some((msg, born, kind)) = &mut self.toast else { return };
        if born.is_nan() {
            *born = now;
        }
        let lasting = *kind == ToastKind::Error || msg.chars().count() > 70;
        let left = *born + if lasting { 9.0 } else { 2.8 } - now;
        if left <= 0.0 {
            self.toast = None;
            return;
        }
        let pal = self.pal;
        let color = match kind {
            ToastKind::Info => pal.text,
            ToastKind::Success => pal.ok,
            ToastKind::Error => pal.error,
        };
        let msg = msg.clone();
        let mut close = false;
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Foreground)
            // a passing message must not catch clicks meant for the layout
            .interactable(lasting)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(canvas.center().x, canvas.max.y - 64.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).fill(pal.card).corner_radius(14).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let room = (canvas.width() * 0.6).clamp(220.0, 760.0);
                        let g = ui.painter().layout(msg, FontId::proportional(13.5), color, room);
                        ui.add(egui::Label::new(g).selectable(false));
                        if lasting {
                            close = ui
                                .small_button("✕")
                                .on_hover_text(lang::tr!(
                                    "Fermer ce message",
                                    "Close this message",
                                    "Diese Meldung schließen"
                                ))
                                .clicked();
                        }
                    });
                });
            });
        if close {
            self.toast = None;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        let pal = self.pal;
        let own = |v: &[(&str, &str)]| -> Vec<(String, String)> {
            v.iter().map(|(k, t)| (keys(k), (*t).to_owned())).collect()
        };
        let (title, rows) = match self.mode {
            Mode::Build if self.table_editing() => (
                lang::tr!("Édition de la table", "Changing the table", "Platte ändern"),
                own(&[
                    (
                        lang::tr!("Glisser", "Drag", "Ziehen"),
                        lang::tr!(
                            "Déplacer une planche ou la redimensionner par un coin",
                            "Move a board, or resize it by a corner",
                            "Platte verschieben oder an einer Ecke in der Größe ändern"
                        ),
                    ),
                    (
                        "R",
                        lang::tr!(
                            "Tourner la planche d'un quart de tour",
                            "Turn the board by a quarter turn",
                            "Platte um eine Vierteldrehung drehen"
                        ),
                    ),
                    (
                        lang::tr!("Suppr / ⌫", "Del / ⌫", "Entf / ⌫"),
                        lang::tr!("Retirer la planche", "Remove the board", "Platte entfernen"),
                    ),
                    (
                        lang::tr!("Échap", "Esc", "Esc"),
                        lang::tr!(
                            "Désélectionner, puis terminer",
                            "Deselect, then finish",
                            "Auswahl aufheben, dann beenden"
                        ),
                    ),
                ]),
            ),
            Mode::Build => (
                lang::tr!("Construire", "Build", "Bauen"),
                own(&[
                    (
                        "S / C",
                        lang::tr!(
                            "Poser une droite / une courbe",
                            "Lay a straight / a curve",
                            "Gerade / Bogen verlegen"
                        ),
                    ),
                    (
                        "G / D",
                        lang::tr!(
                            "Poser un aiguillage à gauche / à droite",
                            "Lay a left / right turnout",
                            "Weiche links / rechts verlegen"
                        ),
                    ),
                    (
                        "Tab",
                        lang::tr!(
                            "Changer le sens de la dernière pièce",
                            "Turn the last piece round",
                            "Letztes Teil umdrehen"
                        ),
                    ),
                    (
                        "V",
                        lang::tr!(
                            "Voie flexible : tracer ou relier deux extrémités",
                            "Flexible track: draw, or join two ends",
                            "Flexgleis: zeichnen oder zwei Enden verbinden"
                        ),
                    ),
                    ("R / ⇧R", lang::tr!("Pivoter de 15°", "Turn by 15°", "Um 15° drehen")),
                    (
                        lang::tr!("Glisser un coin", "Drag a corner", "Ecke ziehen"),
                        lang::tr!(
                            "Pivoter, juste à l'extérieur du coin (⇧ : par 15°)",
                            "Turn, just outside the corner (⇧: by 15°)",
                            "Drehen, knapp außerhalb der Ecke (⇧: um je 15°)"
                        ),
                    ),
                    (
                        lang::tr!("Suppr / ⌫", "Del / ⌫", "Entf / ⌫"),
                        lang::tr!(
                            "Supprimer (et reprendre à l'extrémité)",
                            "Delete (and carry on from the end)",
                            "Löschen (und am Ende weiterbauen)"
                        ),
                    ),
                    ("⌘A", lang::tr!("Tout sélectionner", "Select all", "Alles auswählen")),
                    (
                        "⌘X / ⌘C / ⌘V",
                        lang::tr!(
                            "Couper, copier, coller (aussi d'une fenêtre à l'autre)",
                            "Cut, copy, paste (from one window to another too)",
                            "Ausschneiden, kopieren, einfügen (auch in ein anderes Fenster)"
                        ),
                    ),
                    ("⌘D", lang::tr!("Dupliquer", "Duplicate", "Duplizieren")),
                    ("⌘G / ⇧⌘G", lang::tr!("Grouper, dégrouper", "Group, ungroup", "Gruppieren, Gruppe auflösen")),
                    (
                        lang::tr!("Flèches", "Arrows", "Pfeile"),
                        lang::tr!(
                            "Décaler de 1 mm (⇧ : 10 mm)",
                            "Nudge by 1 mm (⇧: 10 mm)",
                            "Um 1 mm verschieben (⇧: 10 mm)"
                        ),
                    ),
                    (
                        "J",
                        lang::tr!(
                            "Règle : distances et angles",
                            "Ruler: distances and angles",
                            "Lineal: Abstände und Winkel"
                        ),
                    ),
                    (
                        lang::tr!("Clic droit", "Right-click", "Rechtsklick"),
                        lang::tr!(
                            "Couper, aligner, tunnel, pont, voie parallèle, miroir ; voie flexible : courber, aiguillage",
                            "Cut, align, tunnel, bridge, parallel track, mirror; flexible track: bend, turnout",
                            "Trennen, ausrichten, Tunnel, Brücke, Parallelgleis, spiegeln; Flexgleis: biegen, Weiche"
                        ),
                    ),
                    (
                        lang::tr!("Glisser", "Drag", "Ziehen"),
                        lang::tr!(
                            "Déplacer une pièce (aimantée) ou la vue",
                            "Move a piece (it snaps) or the view",
                            "Teil (rastet ein) oder Ansicht verschieben"
                        ),
                    ),
                    (
                        lang::tr!("⇧ + glisser", "⇧ + drag", "⇧ + ziehen"),
                        lang::tr!("Sélection rectangle", "Select with a rectangle", "Mit einem Rechteck auswählen"),
                    ),
                    (
                        lang::tr!("Échap", "Esc", "Esc"),
                        lang::tr!(
                            "Quitter l'outil, puis désélectionner",
                            "Leave the tool, then deselect",
                            "Werkzeug verlassen, dann Auswahl aufheben"
                        ),
                    ),
                ]),
            ),
            Mode::Relief => (
                lang::tr!("Altitudes", "Heights", "Höhen"),
                own(&[
                    (
                        lang::tr!("Clic", "Click", "Klick"),
                        lang::tr!(
                            "Sur un raccord : fixer sa hauteur · sur une voie : son profil",
                            "A joint: set its height · a track: its side view",
                            "Verbindung: Höhe festlegen · Gleis: Höhenprofil"
                        ),
                    ),
                    (
                        lang::tr!("Échap", "Esc", "Esc"),
                        lang::tr!(
                            "Abandonner la saisie ou le profil",
                            "Give up typing, or close the side view",
                            "Eingabe abbrechen oder Höhenprofil schließen"
                        ),
                    ),
                ]),
            ),
            Mode::Decor => {
                let mut rows: Vec<(String, String)> = decor_mode::DecorTool::all()
                    .iter()
                    .filter(|t| t.3 != Key::Escape)
                    .map(|(_, label, _, key)| (format!("{key:?}"), (*label).to_owned()))
                    .collect();
                rows.extend(own(&[
                    (
                        lang::tr!("Entrée", "Enter", "Eingabe"),
                        lang::tr!(
                            "Finir le polygone ou la ligne",
                            "Finish the polygon or line",
                            "Vieleck oder Linie abschließen"
                        ),
                    ),
                    (
                        lang::tr!("⇧ + clic", "⇧ + click", "⇧ + Klick"),
                        lang::tr!(
                            "Choisir plusieurs éléments, voie comprise",
                            "Choose several items, track included",
                            "Mehrere Elemente wählen, auch Gleise"
                        ),
                    ),
                    ("⌘G / ⇧⌘G", lang::tr!("Grouper, dégrouper", "Group, ungroup", "Gruppieren, Gruppe auflösen")),
                    ("⌘D", lang::tr!("Dupliquer l'élément", "Duplicate the item", "Element duplizieren")),
                    (
                        lang::tr!("Glisser un coin", "Drag a corner", "Ecke ziehen"),
                        lang::tr!(
                            "Pivoter, juste à l'extérieur du coin (⇧ : par 15°)",
                            "Turn, just outside the corner (⇧: by 15°)",
                            "Drehen, knapp außerhalb der Ecke (⇧: um je 15°)"
                        ),
                    ),
                    (
                        lang::tr!("Flèches", "Arrows", "Pfeile"),
                        lang::tr!(
                            "Décaler de 1 mm (⇧ : 10 mm)",
                            "Nudge by 1 mm (⇧: 10 mm)",
                            "Um 1 mm verschieben (⇧: 10 mm)"
                        ),
                    ),
                    (
                        lang::tr!("Suppr / ⌫", "Del / ⌫", "Entf / ⌫"),
                        lang::tr!("Supprimer l'élément", "Delete the item", "Element löschen"),
                    ),
                    (
                        lang::tr!("⌥ + glisser", "⌥ + drag", "⌥ + ziehen"),
                        lang::tr!(
                            "Déplacer l'image de fond",
                            "Move the background picture",
                            "Hintergrundbild verschieben"
                        ),
                    ),
                    (
                        lang::tr!("Échap", "Esc", "Esc"),
                        lang::tr!("Revenir à la sélection", "Back to selecting", "Zurück zur Auswahl"),
                    ),
                ]));
                (lang::tr!("Décor", "Scenery", "Landschaft"), rows)
            }
            Mode::Operate => (
                lang::tr!("Exploiter", "Run", "Fahren"),
                own(&[
                    (
                        lang::tr!("Espace", "Space", "Leertaste"),
                        lang::tr!("Marche / pause des trains", "Start / pause the trains", "Züge starten / anhalten"),
                    ),
                    (
                        "↑ / ↓",
                        lang::tr!(
                            "Vitesse du train sélectionné, ou son régulateur en analogique",
                            "Speed of the selected train, or its throttle in analog",
                            "Geschwindigkeit des gewählten Zuges, analog sein Fahrregler"
                        ),
                    ),
                    (
                        "R",
                        lang::tr!(
                            "Inverser le train sélectionné",
                            "Reverse the selected train",
                            "Fahrtrichtung des gewählten Zuges wechseln"
                        ),
                    ),
                    (
                        lang::tr!("Suppr / ⌫", "Del / ⌫", "Entf / ⌫"),
                        lang::tr!(
                            "Retirer le train sélectionné",
                            "Take the selected train away",
                            "Gewählten Zug entfernen"
                        ),
                    ),
                    (
                        lang::tr!("Clic", "Click", "Klick"),
                        lang::tr!(
                            "Basculer un aiguillage, fermer/ouvrir un signal, choisir un train",
                            "Throw a turnout, close/open a signal, choose a train",
                            "Weiche stellen, Signal schließen/öffnen, Zug wählen"
                        ),
                    ),
                    (
                        lang::tr!("Échap", "Esc", "Esc"),
                        lang::tr!("Quitter l'outil en cours", "Leave the current tool", "Aktuelles Werkzeug verlassen"),
                    ),
                ]),
            ),
        };
        let view = own(&[
            (
                lang::tr!("Glisser", "Drag", "Ziehen"),
                lang::tr!(
                    "Tourner autour (⇧ : déplacer la vue)",
                    "Turn around it (⇧: slide the view)",
                    "Um die Anlage drehen (⇧: Ansicht verschieben)"
                ),
            ),
            (
                lang::tr!("Molette / pincer", "Wheel / pinch", "Mausrad / Zoomgeste"),
                lang::tr!("Approcher, éloigner", "Closer, farther", "Näher heran, weiter weg"),
            ),
        ]);
        let everywhere = own(&[
            ("F", lang::tr!("Voir tout le réseau", "See the whole layout", "Ganze Anlage zeigen")),
            ("M", lang::tr!("Plan 2D / maquette 3D", "2D plan / 3D model", "2D-Plan / 3D-Modell")),
            (lang::tr!("Pincer / ⌘ molette", "Pinch / ⌘ wheel", "Zoomgeste / ⌘ Mausrad"), "Zoom"),
            ("⌘Z / ⇧⌘Z", lang::tr!("Annuler / rétablir", "Undo / redo", "Rückgängig / wiederholen")),
            ("⌘S / ⇧⌘S", lang::tr!("Enregistrer / enregistrer sous", "Save / save as", "Speichern / speichern unter")),
            ("⌘O / ⌘N", lang::tr!("Ouvrir / nouveau", "Open / new", "Öffnen / neu")),
            ("⇧⌘N", lang::tr!("Nouvelle fenêtre", "New window", "Neues Fenster")),
            (
                "⌘P",
                lang::tr!(
                    "Imprimer à taille réelle (PDF, feuilles A4)",
                    "Print at real size (PDF, A4 sheets)",
                    "In Originalgröße drucken (PDF, A4-Blätter)"
                ),
            ),
            ("⌘E", lang::tr!("Exporter le plan (SVG 1:1)", "Export the plan (SVG 1:1)", "Plan exportieren (SVG 1:1)")),
            (
                "? / H",
                lang::tr!(
                    "Afficher ou fermer cette aide",
                    "Show or close this help",
                    "Diese Hilfe zeigen oder schließen"
                ),
            ),
            (lang::tr!("Échap", "Esc", "Esc"), lang::tr!("Fermer une fenêtre", "Close a window", "Fenster schließen")),
        ]);
        egui::Window::new(lang::tr!("Raccourcis", "Shortcuts", "Tastenkürzel"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, UVec2::ZERO)
            .show(ctx, |ui| {
                let mut sections = vec![(title, rows)];
                if self.view3d.on {
                    sections.push((lang::tr!("Vue 3D", "3D view", "3D-Ansicht"), view));
                }
                sections.push((lang::tr!("Partout", "Everywhere", "Überall"), everywhere));
                let room = ui.ctx().content_rect().height() - 130.0;
                egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                    for (title, rows) in sections {
                        Self::section(ui, &pal, title);
                        egui::Grid::new(title).num_columns(2).min_col_width(130.0).spacing([18.0, 6.0]).show(
                            ui,
                            |ui| {
                                for (k, v) in rows {
                                    ui.label(RichText::new(k).monospace().strong());
                                    ui.label(v);
                                    ui.end_row();
                                }
                            },
                        );
                    }
                });
            });
        self.show_help = open && self.show_help;
    }
}

/// Key names as printed on this computer's keyboard: the Mac signs, or their names elsewhere.
fn keys(s: &str) -> String {
    if cfg!(target_os = "macos") { s.to_owned() } else { key_names(s) }
}

fn key_names(s: &str) -> String {
    let mut s = s
        .replace("⇧⌘", lang::tr!("Ctrl+Maj+", "Ctrl+Shift+", "Strg+Umschalt+"))
        .replace("⌘ ", lang::tr!("Ctrl + ", "Ctrl + ", "Strg + "));
    for (sign, name) in
        [('⌘', lang::tr!("Ctrl", "Ctrl", "Strg")), ('⇧', lang::tr!("Maj", "Shift", "Umschalt")), ('⌥', "Alt")]
    {
        // lang::tr!("⇧ + glisser", "⇧ + drag") keeps its plus, "⇧R" gets one
        let mut out = String::new();
        let mut rest = s.chars().peekable();
        while let Some(c) = rest.next() {
            if c == sign {
                out += name;
                if rest.peek().is_some_and(|n| n.is_alphanumeric()) {
                    out.push('+');
                }
            } else {
                out.push(c);
            }
        }
        s = out;
    }
    s
}

/// A strong label followed by a weaker one, in one widget.
fn two_tone(main: &str, weak: &str, pal: &Palette) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let fmt = |size: f32, color: Color32| egui::TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    let mut strong = fmt(13.5, pal.text);
    strong.coords.push("wght", 600.0);
    job.append(main, 0.0, strong);
    job.append(weak, 0.0, fmt(12.0, pal.text_weak));
    job
}

fn is_xtc(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xtc"))
}

fn plural(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

impl eframe::App for RailApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.cumulative_pass_nr() == 0 {
            theme::apply(&ctx, &self.pal);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.stop_player();
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.saving.quit_ok {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.saving.leaving = Some(Leave::Quit);
        }
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.field_edit = None;
        }
        if self.rev != self.saving.draft_rev || self.saving.trains_touched {
            // wake up for the next automatic save, even if nothing moves meanwhile
            ctx.request_repaint_after(self.auto_save_interval());
        }
        self.window_step(&ctx);
        self.shortcuts(&ctx);
        self.record_step(&ctx);
        self.film_step(&ctx);
        model::units::set(self.settings.units);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Comma)) {
            self.edit_ui.prefs ^= true;
        }
        let pal = self.pal;

        let title = format!(
            "{}{} — railplan",
            if self.dirty() { "● " } else { "" },
            self.saving
                .file
                .as_ref()
                .and_then(|p| p.file_name())
                .map_or(lang::tr!("Sans titre", "Untitled", "Ohne Titel").into(), |n| n.to_string_lossy().into_owned())
        );
        // a command wakes the window up: sent every time, it would redraw for ever
        if title != self.title {
            self.title.clone_from(&title);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }

        egui::Panel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(pal.panel)
                    .inner_margin(Margin::symmetric(12, 8))
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(pal.panel).inner_margin(Margin::symmetric(12, 4)))
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("catalog")
            .default_size(320.0)
            .size_range(280.0..=420.0)
            .frame(egui::Frame::new().fill(pal.panel).inner_margin(Margin::symmetric(12, 6)))
            .show(ui, |ui| match self.mode {
                Mode::Build => self.catalog_panel(ui),
                Mode::Relief => {
                    egui::ScrollArea::vertical().show(ui, |ui| self.relief_panel(ui));
                }
                Mode::Decor => {
                    egui::ScrollArea::vertical().show(ui, |ui| self.decor_panel(ui));
                }
                Mode::Operate => {
                    egui::ScrollArea::vertical().show(ui, |ui| self.operate_panel(ui));
                }
            });
        if self.mode == Mode::Operate {
            egui::Panel::right("control")
                .default_size(290.0)
                .size_range(240.0..=420.0)
                .frame(egui::Frame::new().fill(pal.panel).inner_margin(Margin::symmetric(14, 6)))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.control_panel(ui));
                });
        } else {
            egui::Panel::right("inspector")
                .default_size(290.0)
                .size_range(240.0..=420.0)
                .frame(egui::Frame::new().fill(pal.panel).inner_margin(Margin::symmetric(14, 6)))
                .show(ui, |ui| {
                    if self.mode == Mode::Decor {
                        egui::ScrollArea::vertical().show(ui, |ui| self.decor_inspector(ui));
                    } else {
                        self.inspector(ui);
                    }
                });
        }
        self.tick(&ctx);
        if self.has_profile() {
            egui::Panel::bottom("profile")
                .default_size(190.0)
                .size_range(120.0..=400.0)
                .resizable(true)
                .frame(egui::Frame::new().fill(pal.panel).inner_margin(Margin::symmetric(12, 8)))
                .show(ui, |ui| self.relief_profile(ui));
        }
        let fitting = self.fit_pending;
        self.leave_3d_for_tools();
        egui::CentralPanel::no_frame().show(ui, |ui| match self.mode {
            _ if self.view3d.on => self.canvas_3d(ui),
            Mode::Build => self.canvas(ui),
            Mode::Relief => self.relief_canvas(ui),
            Mode::Decor => self.decor_canvas(ui),
            Mode::Operate => self.operate_canvas(ui),
        });
        // a view nobody moved since it was fitted stays fitted when its room changes
        // (side panels settling, window resized)
        if fitting && !self.fit_pending {
            self.fitted = Some(self.cam);
        } else if let Some(f) = self.fitted {
            if self.view3d.on || f.center != self.cam.center || f.scale != self.cam.scale {
                self.fitted = None;
            } else if (f.viewport.size() - self.cam.viewport.size()).length() > 1.0 {
                self.fit_pending = true;
                ctx.request_repaint();
            }
        }
        let picture = self.edit_ui.taking_picture() || self.bare_view();
        if (!self.layout.parts.is_empty() || self.view3d.on) && !picture {
            let canvas = self.cam.viewport;
            if self.view3d.on {
                self.camera_overlay(&ctx, canvas);
            }
            self.zoom_overlay(&ctx, canvas);
            if self.mode == Mode::Build && !self.view3d.on {
                self.turnout_window(&ctx, canvas);
            }
        }

        self.help_window(&ctx);
        self.order_window(&ctx);
        self.print_window(&ctx);
        self.picture_window(&ctx);
        self.part_designer_window(&ctx);

        self.stock_window(&ctx);
        self.shelf_window(&ctx);
        self.sheets_window(&ctx);
        self.leave_window(&ctx);
        self.notes_window(&ctx);
        self.prefs_window(&ctx);
        self.scale_window(&ctx);
        self.finder_window(&ctx);
        self.examples_window(&ctx);
        self.report_window(&ctx);
        self.recording_bar(&ctx);
        self.player_window(&ctx);
        if picture {
            self.picture_step(&ctx, self.cam.viewport);
            self.big_picture_step(&ctx);
        } else {
            self.toast_area(&ctx, self.cam.viewport);
        }
    }

    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(15)
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if !self.demo {
            eframe::set_value(storage, "settings", &self.settings);
            // while a demonstration plays, the work put aside is what matters
            let json = match &self.player {
                Some(p) => p.work().map(Layout::to_json),
                None => (self.dirty() && !self.saving.quit_ok).then(|| self.document().to_json()),
            };
            let draft = json.map(|json| Draft { json, file: self.saving.file.clone() });
            if let Some(w) = &mut self.window {
                w.write_draft(draft.as_ref());
                w.share(&self.settings);
                eframe::set_value(storage, "draft", &None::<Draft>);
            } else {
                eframe::set_value(storage, "draft", &draft);
            }
            self.saving.draft_rev = self.rev;
        }
    }
}

mod arrange;
mod big_picture;
mod building;
mod buttons;
mod catalogue;
mod control_ui;
mod decor_mode;
mod edit_ui;
mod examples;
mod finder;
mod flex_tool;
mod operate;
mod order;
mod part_designer;
mod power_ui;
mod recorder;
mod relief;
mod report;
mod saving;
mod shaping_tools;
mod shelf_ui;
mod showcase;
mod track_shape;
mod turning;

mod table_edit;
mod view3d;
pub mod windows;

#[cfg(test)]
mod english_tests;
mod stock_ui;
mod tables;
#[cfg(test)]
mod ui_tests;
