//! World (mm, y-up) ↔ screen (points, y-down) mapping.

use egui::{Pos2, Rect};
use geom::{Bounds, Vec2};

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// World point shown at the centre of the canvas.
    pub center: Vec2,
    /// Screen points per millimetre.
    pub scale: f64,
    pub viewport: Rect,
}

impl Camera {
    pub const MIN_SCALE: f64 = 0.02;
    pub const MAX_SCALE: f64 = 20.0;

    pub fn new() -> Self {
        Camera { center: Vec2::new(900.0, 450.0), scale: 0.5, viewport: Rect::NOTHING }
    }

    pub fn to_screen(&self, p: Vec2) -> Pos2 {
        let c = self.viewport.center();
        Pos2::new(
            c.x + ((p.x - self.center.x) * self.scale) as f32,
            c.y - ((p.y - self.center.y) * self.scale) as f32,
        )
    }

    pub fn to_world(&self, p: Pos2) -> Vec2 {
        let c = self.viewport.center();
        Vec2::new(
            self.center.x + (p.x - c.x) as f64 / self.scale,
            self.center.y - (p.y - c.y) as f64 / self.scale,
        )
    }

    /// Screen length of a world length.
    pub fn len(&self, mm: f64) -> f32 {
        (mm * self.scale) as f32
    }

    /// Pan by a screen-space delta.
    pub fn pan(&mut self, d: egui::Vec2) {
        self.center = self.center - Vec2::new(d.x as f64 / self.scale, -d.y as f64 / self.scale);
    }

    /// Zoom by `factor`, keeping the world point under `anchor` fixed.
    pub fn zoom_at(&mut self, anchor: Pos2, factor: f64) {
        let before = self.to_world(anchor);
        self.scale = (self.scale * factor).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        let after = self.to_world(anchor);
        self.center = self.center + (before - after);
    }

    /// Frame a world rectangle with a margin (screen points).
    pub fn fit(&mut self, b: Bounds, margin: f32) {
        if b.is_empty() || self.viewport.width() <= 0.0 {
            return;
        }
        let size = b.size();
        let w = (self.viewport.width() - 2.0 * margin).max(50.0) as f64;
        let h = (self.viewport.height() - 2.0 * margin).max(50.0) as f64;
        self.scale = (w / size.x.max(1.0)).min(h / size.y.max(1.0)).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        self.center = b.center();
    }

    pub fn visible_world(&self) -> Bounds {
        let mut b = Bounds::EMPTY;
        b.include(self.to_world(self.viewport.min));
        b.include(self.to_world(self.viewport.max));
        b
    }
}
