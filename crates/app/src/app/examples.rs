//! Ready-made layouts to look at: the examples that come with XTrackCAD, with their picture.

use super::{Leave, RailApp};
use crate::fonts::bold;
use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2 as UVec2};
use geom::Vec2;
use std::path::PathBuf;

pub struct Example {
    path: PathBuf,
    name: String,
    /// The track and the table, read one file at a time while the window is open.
    drawing: Option<Drawing>,
}

struct Drawing {
    lines: Vec<Vec<Vec2>>,
    table: Vec<Vec2>,
    pieces: usize,
}

#[derive(Default)]
pub struct Examples {
    pub open: bool,
    list: Option<Vec<Example>>,
}

fn load(path: &std::path::Path) -> Drawing {
    let Ok((l, _)) = RailApp::read_layout(path) else {
        return Drawing { lines: Vec::new(), table: Vec::new(), pieces: 0 };
    };
    let lines = l.parts.iter().flat_map(|p| l.world_segments(p)).map(|s| s.points(4.0)).collect();
    let b = l.table.bounds();
    let table = vec![b.min, Vec2::new(b.max.x, b.min.y), b.max, Vec2::new(b.min.x, b.max.y)];
    Drawing { lines, table, pieces: l.parts.len() }
}

impl RailApp {
    fn example_list(&mut self) -> &mut Vec<Example> {
        self.examples.list.get_or_insert_with(|| {
            let files = crate::library::examples_dir().and_then(|d| std::fs::read_dir(d).ok());
            let mut v: Vec<Example> = (files.into_iter().flatten().flatten())
                .map(|e| e.path())
                .filter(|p| super::is_xtc(p))
                .map(|path| {
                    let name = path.file_stem().map(|n| n.to_string_lossy().replace('_', " ")).unwrap_or_default();
                    Example { path, name, drawing: None }
                })
                .collect();
            v.sort_by(|a, b| a.name.cmp(&b.name));
            v
        })
    }

    pub(super) fn open_example(&mut self, i: usize) {
        let Some(e) = self.example_list().get(i) else { return };
        let (path, name) = (e.path.clone(), e.name.clone());
        let dir = self.settings.last_dir.clone();
        self.open_path(&path);
        // files are looked for where the user keeps them, not among the examples
        self.settings.last_dir = dir;
        if !self.layout.parts.is_empty() {
            self.layout.name = name;
            self.mark_saved();
        }
    }

    pub(super) fn examples_window(&mut self, ctx: &egui::Context) {
        if !self.examples.open {
            return;
        }
        let pal = self.pal;
        self.example_list();
        let mut open = true;
        let mut chosen = None;
        let list = self.examples.list.as_mut().unwrap();
        if let Some(e) = list.iter_mut().find(|e| e.drawing.is_none()) {
            e.drawing = Some(load(&e.path));
            ctx.request_repaint();
        }
        egui::Window::new(lang::tr!("Exemples de réseaux", "Example layouts", "Beispielanlagen"))
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(700.0);
                ui.label(
                    RichText::new(lang::tr!(
                        "Les exemples de XTrackCAD, à ouvrir, faire rouler et modifier. L'original n'est jamais changé.",
                        "The examples of XTrackCAD, to open, run and change. The original is never altered.", "Die Beispiele von XTrackCAD, zum Öffnen, Fahren und Ändern. Das Original bleibt unverändert."
                    ))
                    .color(pal.text_weak),
                );
                if list.is_empty() {
                    ui.label(lang::tr!("Exemples introuvables.", "Examples not found.", "Beispiele nicht gefunden."));
                }
                egui::ScrollArea::vertical().max_height(470.0).show(ui, |ui| {
                    egui::Grid::new("examples").num_columns(3).spacing([12.0, 12.0]).show(ui, |ui| {
                        for (i, e) in list.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(UVec2::new(218.0, 168.0), Sense::click());
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &e.name));
                            card(ui, r, resp.hovered(), e, &pal);
                            if resp.on_hover_text(&e.name).clicked() {
                                chosen = Some(i);
                            }
                            if i % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                });
            });
        self.examples.open &= open;
        if let Some(i) = chosen {
            self.examples.open = false;
            self.leave(ctx, Leave::Example(i));
        }
    }
}

fn card(ui: &egui::Ui, r: Rect, hot: bool, e: &Example, pal: &crate::theme::Palette) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let edge = if hot { Stroke::new(2.0, pal.accent) } else { Stroke::new(1.0, pal.border) };
    p.rect(r, 8.0, pal.card, edge, StrokeKind::Inside);
    let view = Rect::from_min_max(r.min + UVec2::splat(8.0), r.max - UVec2::new(8.0, 46.0));
    if let Some(d) = &e.drawing {
        let mut b = geom::Bounds::EMPTY;
        d.lines.iter().flatten().chain(&d.table).for_each(|p| b.include(*p));
        let size = b.size();
        let k = (f64::from(view.width()) / size.x.max(1.0)).min(f64::from(view.height()) / size.y.max(1.0));
        let at = |q: &Vec2| {
            let q = (*q - b.center()) * k;
            Pos2::new(view.center().x + q.x as f32, view.center().y - q.y as f32)
        };
        p.add(Shape::convex_polygon(d.table.iter().map(at).collect(), pal.table, Stroke::NONE));
        for l in &d.lines {
            p.add(Shape::line(l.iter().map(at).collect(), Stroke::new(1.2, pal.rail)));
        }
        let n = lang::trf!("{} pièce{}", "{} piece{}", "{0} [[Teil|Teile]]{1:.0}", d.pieces, super::plural(d.pieces));
        let at = Pos2::new(r.min.x + 10.0, r.max.y - 8.0);
        p.text(at, Align2::LEFT_BOTTOM, n, egui::FontId::proportional(11.0), pal.text_weak);
    }
    let mut name = bold(&e.name).size(12.5).color(pal.text);
    if hot {
        name = name.color(pal.accent);
    }
    let g = egui::WidgetText::from(name).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        r.width() - 20.0,
        egui::TextStyle::Body,
    );
    p.galley(Pos2::new(r.min.x + 10.0, r.max.y - 40.0), g, Color32::PLACEHOLDER);
}
