//! Flex track tool: draw flex track from an open end, join two open ends, cut flex track.

use super::{RailApp, ToastKind};
use crate::render::{self, PartLook};
use egui::{FontId, Rect, Stroke, StrokeKind, Vec2 as UVec2};
use geom::{Pose, Segment, Vec2};
use model::EndRef;
use model::flex;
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

use model::units::len as cm;

/// The flexible track tool.
#[derive(Default)]
pub struct FlexUi {
    pub on: bool,
    pub from: Option<EndRef>,
}

impl RailApp {
    pub(super) fn toggle_flex(&mut self) {
        self.flex.on = !self.flex.on;
        // start from the end being extended, if any
        self.flex.from = if self.flex.on { self.build.active_end } else { None };
    }

    pub(super) fn flex_plan(&self, hovered_end: Option<EndRef>, world: Vec2, straight: bool) -> Option<FlexPlan> {
        let from = self.flex.from?;
        let start = self.layout.world_end(from.part, from.end)?;
        let scale = self.layout.def_of(self.layout.part(from.part)?).scale.clone();
        if let Some(e) = hovered_end.filter(|e| *e != from) {
            let to = self.layout.world_end(e.part, e.end)?;
            let comfort = flex::min_comfortable_radius(catalog::gauge_mm(&scale));
            let segments = flex::join(start, to, self.settings.ease(), comfort)?;
            return Some(FlexPlan { segments, end: to.reversed(), joins: Some(e), scale });
        }
        let (segments, end) = flex::free_flex(start, world, straight)?;
        Some(FlexPlan { segments, end, joins: None, scale })
    }

    /// A click while the flex tool is on.
    pub(super) fn flex_click(&mut self, hovered_end: Option<EndRef>, world: Option<Vec2>, straight: bool) {
        let Some(from) = self.flex.from else {
            match hovered_end {
                Some(e) => self.flex.from = Some(e),
                None => self.notify(
                    lang::tr!(
                        "Cliquez d'abord une extrémité libre (point orange)",
                        "First click a free end (orange dot)",
                        "Klicken Sie zuerst ein freies Ende an (oranger Punkt)"
                    ),
                    ToastKind::Info,
                ),
            }
            return;
        };
        let Some(w) = world else { return };
        let Some(plan) = self.flex_plan(hovered_end, w, straight) else {
            let msg = if hovered_end.is_some() {
                lang::tr!(
                    "Ces deux extrémités ne se font pas face : impossible de les relier en douceur",
                    "These two ends do not face each other: no smooth track can join them",
                    "Diese beiden Enden liegen einander nicht gegenüber: Sie lassen sich nicht sanft verbinden"
                )
            } else {
                lang::tr!(
                    "Placez la fin de la voie devant l'extrémité de départ",
                    "Put the end of the track in front of the start",
                    "Setzen Sie das Ende des Gleises vor den Anfang"
                )
            };
            self.notify(msg, ToastKind::Error);
            return;
        };
        let Some(start) = self.layout.world_end(from.part, from.end) else { return };
        let (def, place) = plan.def_and_place(start);
        let def = Arc::new(def);
        let id = self.edit(|l| l.add_part(&def, place));
        if plan.joins.is_some() {
            self.flex.from = None;
            self.notify(
                lang::tr!(
                    "Voies reliées par de la voie flexible ✔",
                    "Tracks joined by flexible track ✔",
                    "Gleise mit Flexgleis verbunden ✔"
                ),
                ToastKind::Success,
            );
        } else {
            self.flex.from = Some(EndRef { part: id, end: 1 });
        }
        self.build.active_end = None;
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
        if let Some(from) = self.flex.from
            && let Some(e) = self.layout.world_end(from.part, from.end)
        {
            render::draw_open_end(painter, &self.cam, &e, true, 0.8, &pal);
        }
        let (Some(w), Some(from)) = (world, self.flex.from) else { return };
        let Some(start) = self.layout.world_end(from.part, from.end) else { return };
        let Some(plan) = self.flex_plan(hovered_end, w, straight) else { return };
        let (def, place) = plan.def_and_place(start);
        render::draw_part(
            painter,
            &self.cam,
            &def,
            &place,
            &PartLook { halo: Some(pal.accent.gamma_multiply(0.3)), alpha: 0.6, ..PartLook::NORMAL },
            &pal,
        );
        let gauge = catalog::gauge_mm(&plan.scale);
        let r = flex::min_radius(&plan.segments);
        let tight = r.is_some_and(|r| r < flex::min_comfortable_radius(gauge));
        let mut text = lang::trf!("Flexible {}", "Flexible {}", "Flexgleis {0}", cm(flex::length(&plan.segments)));
        match r {
            Some(r) if r < 20_000.0 => text += &format!(" · rayon {}", cm(r)),
            _ => text += lang::tr!(" · droite", " · straight", " · gerade"),
        }
        if tight {
            text += lang::tr!(" — trop serré", " — too tight", " — zu eng");
        }
        if plan.joins.is_some() {
            text += lang::tr!(" · clic : relier", " · click: join", " · Klick: verbinden");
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
}
