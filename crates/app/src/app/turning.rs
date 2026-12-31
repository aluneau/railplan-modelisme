//! Turning what is chosen with the mouse: just outside its corners the pointer
//! becomes a curved arrow, and dragging turns track and scenery alike.

use super::RailApp;
use super::decor_mode::DecorTool;
use super::operate::Mode;
use egui::{Color32, Pos2, Stroke, Vec2 as UVec2};
use geom::{Bounds, Pose, Vec2, wrap_angle};
use model::decor::Shape;

/// How far outside a corner its arrow stands, along each side (px).
const OUT: f64 = 14.0;
/// How close to the arrow the pointer must be (px).
const REACH: f32 = 13.0;
/// The arrows show when the pointer is this close to what is chosen (px).
const NEAR: f64 = 70.0;
const BIG_STEP: f64 = 15.0;

/// The box around what is chosen, turned with it when it is a single item.
struct Frame {
    center: Vec2,
    half: Vec2,
    angle: f64,
    /// The angle is that of an item, not just of the box: it is the one to show.
    own: bool,
}

/// A turn under way.
#[derive(Debug, Clone, Copy)]
pub(super) struct Turn {
    pivot: Vec2,
    /// Direction from the pivot to where the pointer was pressed.
    from: f64,
    /// Angle of the item before the turn; 0 for several.
    base: f64,
    own: bool,
    /// How far it has turned.
    done: f64,
    moved: bool,
}

/// A curved arrow with two heads, bulging towards `dir`.
fn arrow(painter: &egui::Painter, at: Pos2, dir: UVec2, size: f32, stroke: Stroke) {
    let mid = dir.y.atan2(dir.x);
    let center = at - dir * size * 0.8;
    let on = |a: f32| center + UVec2::angled(a) * size;
    let spread = 0.9;
    let pts: Vec<Pos2> = (0..=12).map(|k| on(mid - spread + 2.0 * spread * k as f32 / 12.0)).collect();
    painter.add(egui::Shape::line(pts, stroke));
    for side in [-1.0, 1.0] {
        let (tip, out) = (on(mid + side * spread), UVec2::angled(mid + side * spread));
        let ahead = UVec2::new(-out.y, out.x) * side;
        let (l, w) = (size * 0.5, size * 0.4);
        let head = vec![tip + ahead * l, tip + out * w, tip - out * w];
        painter.add(egui::Shape::convex_polygon(head, stroke.color, Stroke::new(stroke.width - 2.0, stroke.color)));
    }
}

impl RailApp {
    /// What can be turned now, and the box around it.
    fn turn_frame(&self) -> Option<Frame> {
        let decor = match self.mode {
            Mode::Decor if self.decor.tool == DecorTool::Select && self.decor.sel.is_some() => self.decor_chosen(),
            Mode::Build => Vec::new(),
            _ => return None,
        };
        let items: Vec<_> = self.layout.decor.iter().filter(|d| decor.contains(&d.id)).collect();
        let parts: Vec<_> = self.layout.parts.iter().filter(|p| self.selection.contains(&p.id)).collect();
        if items.iter().map(|d| d.layer).chain(parts.iter().map(|p| p.layer)).any(|l| !self.layout.layer_usable(l)) {
            return None;
        }
        if let ([d], []) = (&items[..], &parts[..]) {
            match &d.shape {
                Shape::Rect { center, w, h, angle, .. } => {
                    return Some(Frame { center: *center, half: Vec2::new(*w, *h) * 0.5, angle: *angle, own: true });
                }
                Shape::Text { at, angle, text, size } => {
                    let half = model::decor::text_size(text, *size) * 0.5;
                    return Some(Frame { center: *at, half, angle: *angle, own: true });
                }
                // round: it would not show
                Shape::Circle { .. } => return None,
                _ => {}
            }
        }
        if items.is_empty() && parts.is_empty() {
            return None;
        }
        let b = items.iter().fold(Bounds::EMPTY, |b, d| b.union(d.drawn().bounds()));
        let b = parts.iter().fold(b, |b, p| b.union(self.layout.part_bounds(p)));
        Some(Frame { center: b.center(), half: b.size() * 0.5, angle: 0.0, own: false })
    }

    /// Where the arrows stand on the screen, and which way they bulge.
    fn turn_corners(&self, f: &Frame) -> [(Pos2, UVec2); 4] {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| {
            let out = OUT / self.cam.scale;
            let corner = Vec2::new(x * (f.half.x + out), y * (f.half.y + out)).rotate(f.angle);
            let dir = Vec2::new(x, y).rotate(f.angle).normalized();
            (self.cam.to_screen(f.center + corner), UVec2::new(dir.x as f32, -dir.y as f32))
        })
    }

    /// The arrow under a point of the screen: which way it bulges.
    pub(super) fn turn_corner_at(&self, at: Pos2) -> Option<UVec2> {
        let f = self.turn_frame()?;
        self.turn_corners(&f).into_iter().find(|(p, _)| p.distance(at) < REACH).map(|(_, dir)| dir)
    }

    #[cfg(test)]
    pub(super) fn turn_arrows(&self) -> Option<[Pos2; 4]> {
        self.turn_frame().map(|f| self.turn_corners(&f).map(|(p, _)| p))
    }

    pub(super) fn start_turn(&mut self, press: Pos2) {
        self.turn = self.turn_frame().map(|f| Turn {
            pivot: f.center,
            from: (self.cam.to_world(press) - f.center).angle(),
            base: if f.own { f.angle } else { 0.0 },
            own: f.own,
            done: 0.0,
            moved: false,
        });
    }

    /// Follow the pointer, by whole degrees, or by 15° steps.
    pub(super) fn turn_to(&mut self, at: Pos2, big_steps: bool) {
        let Some(mut t) = self.turn else { return };
        let step = if big_steps { BIG_STEP } else { 1.0_f64 }.to_radians();
        let to = t.base + wrap_angle((self.cam.to_world(at) - t.pivot).angle() - t.from);
        let target = (to / step).round() * step - t.base;
        let by = wrap_angle(target - t.done);
        if by.abs() < 1e-9 {
            return;
        }
        if !t.moved {
            self.history.record(&self.layout);
            t.moved = true;
        }
        let (parts, items) =
            (self.selection.clone(), if self.mode == Mode::Decor { self.decor_chosen() } else { Vec::new() });
        self.layout.move_all(&parts, &items, Pose::IDENTITY.rotated_about(t.pivot, by));
        t.done = target;
        self.turn = Some(t);
        self.rev += 1;
        self.build.last_attach = None;
    }

    /// The arrows, the pointer, and the angle while turning. `free`: nothing else is under the pointer.
    pub(super) fn draw_turning(&self, painter: &egui::Painter, free: bool) {
        let Some(at) = painter.ctx().input(|i| i.pointer.latest_pos()) else { return };
        let pal = self.pal;
        let pointer = |dir: UVec2| {
            // no system has such a pointer: draw it, edged in white to show on anything
            painter.ctx().set_cursor_icon(egui::CursorIcon::None);
            arrow(painter, at, dir, 11.0, Stroke::new(5.0, Color32::WHITE));
            arrow(painter, at, dir, 11.0, Stroke::new(2.2, Color32::from_gray(25)));
        };
        if let Some(t) = &self.turn {
            let c = self.cam.to_screen(t.pivot);
            painter.line_segment([c, at], Stroke::new(1.0, pal.accent.gamma_multiply(0.6)));
            painter.circle(c, 3.5, pal.accent, Stroke::new(1.0, pal.card));
            if painter.clip_rect().contains(at) {
                pointer((at - c).normalized());
            }
            let deg = wrap_angle(t.base + t.done).to_degrees().round() + 0.0;
            let text = if t.own { format!("{deg:.0}°") } else { format!("{deg:+.0}°") };
            self.tag(painter, at + UVec2::new(20.0, 18.0), &text);
            return;
        }
        if !free {
            return;
        }
        let Some(f) = self.turn_frame() else { return };
        let p = (self.cam.to_world(at) - f.center).rotate(-f.angle);
        let near = NEAR / self.cam.scale;
        if p.x.abs() > f.half.x + near || p.y.abs() > f.half.y + near {
            return;
        }
        let under = self.turn_corner_at(at);
        for (p, dir) in self.turn_corners(&f) {
            if under != Some(dir) {
                arrow(painter, p, dir, 7.0, Stroke::new(2.0, pal.accent.gamma_multiply(0.7)));
            }
        }
        if let Some(dir) = under {
            pointer(dir);
        }
    }
}
