//! Drawing track: ballast bed, sleepers and rails, at any zoom.

use crate::camera::Camera;
use crate::theme::Palette;
use catalog::PartDef;
use egui::{Color32, Painter, Pos2, Rect, Stroke};
use geom::{Pose, Segment, Vec2};
use model::pieces::TrackLook;

pub struct PartLook {
    pub halo: Option<Color32>,
    pub alpha: f32,
    pub track: TrackLook,
}

impl PartLook {
    pub const NORMAL: PartLook = PartLook { halo: None, alpha: 1.0, track: TrackLook::NORMAL };
}

fn polyline(cam: &Camera, seg: &Segment) -> Vec<Pos2> {
    let tol = 0.35 / cam.scale;
    seg.points(tol).into_iter().map(|p| cam.to_screen(p)).collect()
}

fn fade(c: Color32, a: f32) -> Color32 {
    if a >= 1.0 { c } else { c.gamma_multiply(a) }
}

/// Draw one part with world transform `t`.
/// Bridge parapets or tunnel walls and portals, drawn over a part.
pub fn draw_structure(
    painter: &Painter,
    cam: &Camera,
    def: &PartDef,
    t: &Pose,
    s: model::Structure,
    mouths: &[usize],
    pal: &Palette,
) {
    let gauge = catalog::gauge_mm(&def.scale);
    let segs: Vec<Segment> = def.segments.iter().map(|s| s.transformed(t)).collect();
    let side = gauge * 1.9;
    match s {
        model::Structure::Ground => {}
        model::Structure::Bridge => {
            let stroke = Stroke::new(cam.len(gauge * 0.32).max(1.5), pal.text.gamma_multiply(0.75));
            for seg in &segs {
                for d in [side, -side] {
                    painter.line(polyline(cam, &seg.offset(d)), stroke);
                }
            }
        }
        model::Structure::Tunnel => {
            let stroke = Stroke::new(1.4, pal.text.gamma_multiply(0.55));
            for seg in &segs {
                for d in [side, -side] {
                    let pts = polyline(cam, &seg.offset(d));
                    painter.extend(egui::Shape::dashed_line(&pts, stroke, 7.0, 5.0));
                }
            }
            // portals where the track comes out
            for e in mouths.iter().filter_map(|i| def.ends.get(*i)) {
                let w = t.apply_pose(*e);
                let n = geom::Vec2::from_angle(w.heading).perp() * (side * 1.25);
                painter.line_segment(
                    [cam.to_screen(w.pos + n), cam.to_screen(w.pos - n)],
                    Stroke::new(cam.len(gauge * 0.45).max(2.0), pal.text.gamma_multiply(0.7)),
                );
            }
        }
    }
}

pub fn draw_part(painter: &Painter, cam: &Camera, def: &PartDef, t: &Pose, look: &PartLook, pal: &Palette) {
    if def.mover.is_some() {
        draw_mover(painter, cam, def, t, look, pal, 0, Pose::IDENTITY);
        return;
    }
    let segs: Vec<Segment> = def.segments.iter().map(|s| s.transformed(t)).collect();
    draw_track(painter, cam, &segs, catalog::gauge_mm(&def.scale), true, look, pal);

    // bumper stop block
    let a = look.alpha;
    let gauge = catalog::gauge_mm(&def.scale);
    if def.kind == catalog::PartKind::Bumper
        && let Some(Segment::Line { a: p0, b: p1 }) = segs.first()
    {
        let dir = (*p1 - *p0).normalized();
        let end = *p1 - dir * (gauge * 0.4);
        let n = dir.perp() * (gauge * 0.9);
        painter.line_segment(
            [cam.to_screen(end + n), cam.to_screen(end - n)],
            Stroke::new(cam.len(gauge * 0.5).max(2.0), fade(pal.error, a)),
        );
    }
}

/// A turntable or traverser: the pit, the bridge positions, and the bridge at
/// position `route`, moved by `offset` (local frame; used while it turns).
#[allow(clippy::too_many_arguments)]
pub fn draw_mover(
    painter: &Painter,
    cam: &Camera,
    def: &PartDef,
    t: &Pose,
    look: &PartLook,
    pal: &Palette,
    route: usize,
    offset: Pose,
) {
    let Some(m) = &def.mover else { return };
    let gauge = catalog::gauge_mm(&def.scale);
    let a = look.alpha;
    let pit = if pal.dark { Color32::from_rgb(0x2A, 0x2C, 0x30) } else { Color32::from_rgb(0x8E, 0x88, 0x7E) };
    let floor = if pal.dark { Color32::from_rgb(0x34, 0x36, 0x3A) } else { Color32::from_rgb(0xA8, 0xA2, 0x97) };
    let edge = Stroke::new(cam.len(gauge * 0.25).max(1.5), fade(pal.ballast_edge, a));
    let to = |p: Vec2| cam.to_screen(t.apply(p));
    match m {
        catalog::Mover::Turntable { diameter, .. } => {
            let c = to(Vec2::ZERO);
            let r = cam.len(diameter / 2.0);
            if let Some(h) = look.halo {
                painter.circle_filled(c, r + 5.0, fade(h, a));
            }
            painter.circle(c, r, fade(pit, a), edge);
            painter.circle_filled(c, cam.len(diameter / 2.0 - gauge * 1.2).max(1.0), fade(floor, a));
            // the ring rail the bridge runs on
            painter.circle_stroke(
                c,
                cam.len(diameter / 2.0 - gauge * 0.6),
                Stroke::new(cam.len(gauge * 0.09).clamp(1.0, 3.0), fade(pal.rail, a * 0.8)),
            );
            painter.circle_filled(c, cam.len(gauge * 0.6).max(2.0), fade(pal.rail, a));
        }
        catalog::Mover::Traverser { .. } => {
            let (lo, hi) = m.pit_rect(gauge);
            let quad = |a0: Vec2, b0: Vec2| vec![to(a0), to(Vec2::new(b0.x, a0.y)), to(b0), to(Vec2::new(a0.x, b0.y))];
            if let Some(h) = look.halo {
                let g = Vec2::new(gauge * 0.4, gauge * 0.4);
                painter.add(egui::Shape::convex_polygon(quad(lo - g, hi + g), fade(h, a), Stroke::NONE));
            }
            painter.add(egui::Shape::convex_polygon(quad(lo, hi), fade(floor, a), edge));
            // the rails the bridge slides on
            let rail = Stroke::new(cam.len(gauge * 0.09).clamp(1.0, 3.0), fade(pal.rail, a * 0.8));
            for x in [lo.x * 0.6, hi.x * 0.6] {
                painter.line_segment([to(Vec2::new(x, lo.y)), to(Vec2::new(x, hi.y))], rail);
            }
        }
    }
    // where the bridge can stop: a short track mark at each exit
    let mark = Stroke::new(cam.len(gauge * 1.4).max(2.0), fade(pal.ballast, a * 0.9));
    for e in &def.ends {
        let d = Vec2::from_angle(e.heading) * (gauge * 1.2);
        painter.line_segment([to(e.pos - d), to(e.pos)], mark);
    }
    // the bridge: a deck with the track on it
    let Some(track) = def.segments.get(route) else { return };
    let track = track.transformed(&offset);
    let (p, q) = (track.start_point(), track.end_point());
    let n = (q - p).normalized().perp() * (gauge * 1.15);
    let deck = vec![to(p + n), to(q + n), to(q - n), to(p - n)];
    let deck_fill = if pal.dark { Color32::from_rgb(0x55, 0x4A, 0x40) } else { Color32::from_rgb(0x7A, 0x66, 0x55) };
    painter.add(egui::Shape::convex_polygon(deck, fade(deck_fill, a), Stroke::new(1.0, fade(pal.rail, a))));
    draw_track(painter, cam, &[track.transformed(t)], gauge, false, look, pal);
}

/// Sleepers and rails along world segments, on a ballast bed when `bed`.
fn draw_track(
    painter: &Painter,
    cam: &Camera,
    segs: &[Segment],
    gauge: f64,
    bed: bool,
    look: &PartLook,
    pal: &Palette,
) {
    let a = look.alpha;
    let bed_w = look.track.bed_width(gauge);
    if !bed {
        return draw_ties_and_rails(painter, cam, segs, gauge, look, pal);
    }

    if let Some(h) = look.halo {
        for s in segs {
            painter.line(polyline(cam, s), Stroke::new(cam.len(bed_w.max(gauge)) + 7.0, fade(h, a)));
        }
    }
    if bed_w <= 0.0 {
        return draw_ties_and_rails(painter, cam, segs, gauge, look, pal);
    }
    // ballast bed with a darker rim
    let bed_px = cam.len(bed_w).max(2.0);
    for s in segs {
        painter.line(polyline(cam, s), Stroke::new(bed_px + 1.2, fade(pal.ballast_edge, a)));
    }
    for s in segs {
        painter.line(polyline(cam, s), Stroke::new(bed_px, fade(pal.ballast, a)));
    }
    draw_ties_and_rails(painter, cam, segs, gauge, look, pal);
}

fn draw_ties_and_rails(painter: &Painter, cam: &Camera, segs: &[Segment], gauge: f64, look: &PartLook, pal: &Palette) {
    let (a, thick) = (look.alpha, look.track.thickness() as f32);
    // sleepers, only when they are big enough to see
    let pitch = gauge * 0.48;
    if cam.len(pitch) > 3.5 && !look.track.no_ties {
        let half_len = gauge * 0.82;
        let width = Stroke::new(cam.len(gauge * 0.16).max(1.0), fade(pal.tie, a));
        for s in segs {
            let l = s.length();
            let n = (l / pitch).floor().max(1.0) as usize;
            let start = (l - (n as f64 - 1.0) * pitch) / 2.0;
            for i in 0..n {
                let (p, tan) = s.point_and_tangent_at(start + i as f64 * pitch);
                let nrm = tan.perp() * half_len;
                painter.line_segment([cam.to_screen(p + nrm), cam.to_screen(p - nrm)], width);
            }
        }
    }

    // rails
    if cam.len(gauge) > 3.0 {
        let rail = Stroke::new(cam.len(gauge * 0.09).clamp(1.0, 4.0) * thick, fade(pal.rail, a));
        for s in segs {
            for side in [gauge / 2.0, -gauge / 2.0] {
                painter.line(polyline(cam, &s.offset(side)), rail);
            }
        }
    } else {
        let rail = Stroke::new(1.2 * thick, fade(pal.rail, a));
        for s in segs {
            painter.line(polyline(cam, s), rail);
        }
    }
}

/// A small, framed drawing of a part for the catalogue.
pub fn draw_thumbnail(painter: &Painter, rect: Rect, def: &PartDef, pal: &Palette) {
    let mut cam = Camera::new();
    cam.viewport = rect;
    let b = def.bounds().expand(catalog::gauge_mm(&def.scale) * 1.3);
    cam.fit(b, 2.0);
    // One shared scale for the whole catalogue, so pieces compare at a glance.
    cam.scale = cam.scale.min(rect.width() as f64 / 250.0);
    cam.center = b.center();
    let painter = painter.with_clip_rect(rect);
    draw_part(&painter, &cam, def, &Pose::IDENTITY, &PartLook::NORMAL, pal);
}

/// Free track end: a ring with an arrow showing which way track continues.
pub fn draw_open_end(painter: &Painter, cam: &Camera, end: &Pose, active: bool, pulse: f32, pal: &Palette) {
    let c = cam.to_screen(end.pos);
    let dir = Vec2::from_angle(end.heading);
    let d = egui::vec2(dir.x as f32, -dir.y as f32);
    let r = if active { 7.5 } else { 5.5 };
    if active {
        painter.circle_filled(c, r + 4.0 + 3.0 * pulse, pal.accent.gamma_multiply(0.18 * (1.0 - pulse) + 0.08));
        painter.circle_filled(c, r, pal.accent);
        painter.circle_stroke(c, r, Stroke::new(2.0, Color32::WHITE));
        painter.arrow(c + d * (r + 2.0), d * 16.0, Stroke::new(2.5, pal.accent));
    } else {
        painter.circle_filled(c, r, pal.open_end);
        painter.circle_stroke(c, r, Stroke::new(1.5, Color32::WHITE));
    }
}
