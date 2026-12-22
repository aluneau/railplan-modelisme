//! Flex track tool: draw flex track from an open end, join two open ends, cut flex track.

use super::{RailApp, ToastKind};
use crate::render::{self, PartLook};
use egui::{FontId, Rect, Stroke, StrokeKind, Vec2 as UVec2};
use geom::{Pose, Segment, Vec2};
use model::flex;
use model::{EndRef, PartId};
use std::f64::consts::PI;
use std::sync::Arc;

/// What the flex tool would lay for the current pointer.
pub struct FlexPlan {
    pub segments: Vec<Segment>,
    /// Outward pose of the new piece's far end.
    pub end: Pose,
    /// Open end it joins, if any.
    pub joins: Option<EndRef>,
    pub scale: String,
}

impl FlexPlan {
    fn def_and_place(&self, start: Pose) -> (catalog::PartDef, Pose) {
        flex::flex_part(&self.scale, &self.segments, Pose::new(start.pos, start.heading + PI), self.end)
    }
}

fn cm(mm: f64) -> String {
    format!("{:.1} cm", mm / 10.0).replace('.', ",")
}

impl RailApp {
    pub(super) fn toggle_flex(&mut self) {
        self.flex_tool = !self.flex_tool;
        // start from the end being extended, if any
        self.flex_from = if self.flex_tool { self.active_end } else { None };
    }

    pub(super) fn flex_plan(&self, hovered_end: Option<EndRef>, world: Vec2, straight: bool) -> Option<FlexPlan> {
        let from = self.flex_from?;
        let start = self.layout.world_end(from.part, from.end)?;
        let scale = self.layout.def_of(self.layout.part(from.part)?).scale.clone();
        if let Some(e) = hovered_end.filter(|e| *e != from) {
            let to = self.layout.world_end(e.part, e.end)?;
            let comfort = flex::min_comfortable_radius(catalog::gauge_mm(&scale));
            let segments = flex::join(start, to, !self.settings.no_easements, comfort)?;
            return Some(FlexPlan { segments, end: to.reversed(), joins: Some(e), scale });
        }
        let (segments, end) = flex::free_flex(start, world, straight)?;
        Some(FlexPlan { segments, end, joins: None, scale })
    }

    /// A click while the flex tool is on.
    pub(super) fn flex_click(&mut self, hovered_end: Option<EndRef>, world: Option<Vec2>, straight: bool) {
        let Some(from) = self.flex_from else {
            match hovered_end {
                Some(e) => self.flex_from = Some(e),
                None => self.notify("Cliquez d'abord une extrémité libre (point orange)", ToastKind::Info),
            }
            return;
        };
        let Some(w) = world else { return };
        let Some(plan) = self.flex_plan(hovered_end, w, straight) else {
            let msg = if hovered_end.is_some() {
                "Ces deux extrémités ne se font pas face : impossible de les relier en douceur"
            } else {
                "Placez la fin de la voie devant l'extrémité de départ"
            };
            self.notify(msg, ToastKind::Error);
            return;
        };
        let Some(start) = self.layout.world_end(from.part, from.end) else { return };
        let (def, place) = plan.def_and_place(start);
        let def = Arc::new(def);
        let id = self.edit(|l| l.add_part(&def, place));
        if plan.joins.is_some() {
            self.flex_from = None;
            self.notify("Voies reliées par de la voie flexible ✔", ToastKind::Success);
        } else {
            self.flex_from = Some(EndRef { part: id, end: 1 });
        }
        self.active_end = None;
    }

    /// Ghost of the flex track under the pointer, with its length and tightest radius.
    pub(super) fn flex_preview(
        &self,
        painter: &egui::Painter,
        hovered_end: Option<EndRef>,
        world: Option<Vec2>,
        straight: bool,
    ) {
        let pal = self.pal;
        if let Some(from) = self.flex_from
            && let Some(e) = self.layout.world_end(from.part, from.end)
        {
            render::draw_open_end(painter, &self.cam, &e, true, 0.8, &pal);
        }
        let (Some(w), Some(from)) = (world, self.flex_from) else { return };
        let Some(start) = self.layout.world_end(from.part, from.end) else { return };
        let Some(plan) = self.flex_plan(hovered_end, w, straight) else { return };
        let (def, place) = plan.def_and_place(start);
        render::draw_part(
            painter,
            &self.cam,
            &def,
            &place,
            &PartLook { halo: Some(pal.accent.gamma_multiply(0.3)), alpha: 0.6 },
            &pal,
        );
        let gauge = catalog::gauge_mm(&plan.scale);
        let r = flex::min_radius(&plan.segments);
        let tight = r.is_some_and(|r| r < flex::min_comfortable_radius(gauge));
        let mut text = format!("Flexible {}", cm(flex::length(&plan.segments)));
        match r {
            Some(r) if r < 20_000.0 => text += &format!(" · rayon {}", cm(r)),
            _ => text += " · droite",
        }
        if tight {
            text += " — trop serré";
        }
        if plan.joins.is_some() {
            text += " · clic : relier";
        }
        let at = self.cam.to_screen(w) + UVec2::new(16.0, 16.0);
        let color = if tight { pal.error } else { pal.text };
        let g = painter.layout_no_wrap(text, FontId::proportional(12.0), color);
        let rect = Rect::from_min_size(at, g.size()).expand2(UVec2::new(8.0, 5.0));
        painter.rect(
            rect,
            6.0,
            pal.card,
            Stroke::new(1.0, if tight { pal.error } else { pal.border }),
            StrokeKind::Inside,
        );
        painter.galley(rect.min + UVec2::new(8.0, 5.0), g, color);
    }

    /// Cut a flex piece in two at the point nearest `at`.
    pub(super) fn split_flex(&mut self, id: PartId, at: Vec2) {
        let Some(p) = self.layout.part(id) else { return };
        let def = self.layout.def_of(p).clone();
        if def.system != model::FLEX_SYSTEM || def.ends.len() != 2 {
            self.notify("Seule la voie flexible se coupe", ToastKind::Info);
            return;
        }
        let world = self.layout.world_segments(p);
        let (Some(e0), Some(e1)) = (self.layout.world_end(id, 0), self.layout.world_end(id, 1)) else { return };
        let Some((a, b, cut)) = flex::split(&world, e0.pos, at) else {
            self.notify("Coupez un peu plus loin des extrémités", ToastKind::Info);
            return;
        };
        let (da, pa) = flex::flex_part(&def.scale, &a, e0, cut);
        let (db, pb) = flex::flex_part(&def.scale, &b, Pose::new(cut.pos, cut.heading + PI), e1);
        let (da, db) = (Arc::new(da), Arc::new(db));
        self.edit(|l| {
            l.remove(&[id]);
            l.add_part(&da, pa);
            l.add_part(&db, pb);
        });
        self.selection.clear();
        self.notify("Voie coupée en deux", ToastKind::Success);
    }
}
