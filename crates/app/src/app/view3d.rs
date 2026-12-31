//! The 3D view: the same layout and trains, seen from anywhere, from behind a
//! train or from its cab. A switch on the plan, not a mode: panels, shortcuts
//! and clicks on the track work as in 2D.

use super::operate::{Mode, Tool, aspect_color};
use super::relief::grade_color;
use super::{RailApp, decor_mode};
use crate::scene3d::{Frame3, Gpu, Mesh, Picture, Shot, V3, v3};
use eframe::egui_glow;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2 as UVec2};
use geom::{Pose, Segment, Vec2};
use model::decor::{Preset, Shape};
use model::elevation::Elevations;
use model::network::{Network, Node};
use model::sim::{Aspect, Train, VehicleKind, signal_marker};
use model::{EndRef, PartId, Structure};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Free,
    Follow,
    Cab,
}

/// The floor, below the table top (mm).
const FLOOR: f64 = -750.0;
const BOARD: f64 = 18.0;

pub struct View3d {
    pub on: bool,
    pub view: View,
    target: V3,
    /// Where the camera stands, seen from the target: angle and height angle.
    yaw: f64,
    pitch: f64,
    dist: f64,
    /// Moved by hand since the last fit.
    moved: bool,
    /// Size of the canvas at the last fit.
    fitted: UVec2,
    /// Head turned by the driver in the cab view.
    glance: (f64, f64),
    cab: Option<(V3, V3)>,
    key: Option<u64>,
    built: u64,
    fixed: Arc<Mesh>,
    glass: Arc<Mesh>,
    /// Points along the tracks, to find what is under the pointer.
    points: Vec<(PartId, V3)>,
    gpu: Arc<Mutex<Option<Result<Gpu, String>>>>,
}

impl View3d {
    #[cfg(test)]
    pub(super) fn mesh(&self) -> &Mesh {
        &self.fixed
    }

    /// How many times the scenery was built.
    #[cfg(test)]
    pub(super) fn scenes(&self) -> u64 {
        self.built
    }

    /// Walk round the layout.
    pub(super) fn turn(&mut self, by: f64) {
        self.yaw += by;
        self.moved = true;
    }
}

impl Default for View3d {
    fn default() -> Self {
        View3d {
            on: false,
            view: View::Free,
            target: V3::default(),
            yaw: -1.9,
            pitch: 0.62,
            dist: 2000.0,
            moved: false,
            fitted: UVec2::ZERO,
            glance: (0.0, 0.0),
            cab: None,
            key: None,
            built: 0,
            fixed: Default::default(),
            glass: Default::default(),
            points: Vec::new(),
            gpu: Default::default(),
        }
    }
}

impl View3d {
    fn eye_from(&self, target: V3) -> V3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        target + v3(cp * cy, cp * sy, sp) * self.dist
    }

    pub fn shot(&self) -> Shot {
        if self.view == View::Cab
            && let Some((eye, dir)) = self.cab
        {
            let a = dir.y.atan2(dir.x) + self.glance.0;
            let p = dir.z.clamp(-0.9, 0.9).asin() + self.glance.1;
            let look = v3(p.cos() * a.cos(), p.cos() * a.sin(), p.sin());
            return Shot { eye, at: eye + look * 100.0, fov: 1.05, near: 3.0, far: 20_000.0 };
        }
        let eye = self.eye_from(self.target);
        Shot { eye, at: self.target, fov: 0.7, near: (self.dist * 0.02).max(3.0), far: self.dist + 30_000.0 }
    }

    pub fn in_cab(&self) -> bool {
        self.view == View::Cab
    }

    /// Stand a little behind a place of the plan, looking along `dir`.
    pub fn look_at(&mut self, at: Vec2, dir: Vec2) {
        self.target = V3::on(at, 50.0);
        (self.yaw, self.pitch, self.dist) = ((-dir).angle() + 0.35, 0.22, 420.0);
        self.moved = true;
    }

    pub fn zoom(&mut self, k: f64) {
        self.dist = (self.dist / k).clamp(80.0, 40_000.0);
        self.moved = true;
    }
}

/// A track centre line: points with their direction of travel.
type Line = Vec<(V3, Vec2)>;

/// Heights of the rail table along every path, looked up quickly.
struct Heights(HashMap<(PartId, usize), (f64, f64, f64)>);

impl Heights {
    fn new(e: &Elevations) -> Heights {
        Heights(e.grades.iter().map(|g| ((g.part, g.path), (g.from_h, g.to_h, g.length.max(1e-9)))).collect())
    }
    /// Height `s` mm from the start of a path; dead ends keep the height of their entry.
    fn at(&self, e: &Elevations, node: &Node, part: PartId, path: usize, s: f64) -> f64 {
        match self.0.get(&(part, path)) {
            Some((a, b, l)) => a + (b - a) * (s / l).clamp(0.0, 1.0),
            None if node.bridge => e.part_height(part, node.def.ends.len()),
            None => e.height_at(EndRef { part, end: node.paths[path].from }),
        }
    }
}

/// Points along `from..to` of a path, close enough together for its curves.
fn path_line(node: &Node, h: &dyn Fn(f64) -> f64, path: usize, from: f64, to: f64, curved: bool) -> Line {
    let n = if curved { ((to - from) / (node.gauge * 0.8)).ceil().max(2.0) as usize } else { 1 };
    (0..=n)
        .map(|k| {
            let s = from + (to - from) * k as f64 / n as f64;
            let (p, t) = node.point_at(path, true, s);
            (V3::on(p, h(s)), t)
        })
        .collect()
}

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

const SLEEPER: Color32 = Color32::from_rgb(0x5A, 0x48, 0x3B);
const RAIL: Color32 = Color32::from_rgb(0xA8, 0xAE, 0xB5);
const STONE: Color32 = Color32::from_rgb(0x8E, 0x88, 0x80);
const CONCRETE: Color32 = Color32::from_rgb(0xB9, 0xB5, 0xAD);
const STEEL: Color32 = Color32::from_rgb(0x6B, 0x2F, 0x2A);
const WOOD: Color32 = Color32::from_rgb(0xC9, 0xA5, 0x74);

/// Height of the rail tops over the track's own height, in gauges.
const RAIL_TOP: f64 = 0.54;
const BED_TOP: f64 = 0.32;

/// Sleepers and rails on a line whose points stand at the track's own height.
fn rails(m: &mut Mesh, line: &Line, g: f64) {
    let top = RAIL_TOP * g;
    for side in [-1.0, 1.0] {
        let (a, b) = (side * g * 0.5, side * g * 0.58);
        m.sweep(line, &[(a, BED_TOP * g), (a, top), (b, top), (b, BED_TOP * g)], RAIL);
    }
}

fn sleepers(m: &mut Mesh, at: &dyn Fn(f64) -> (V3, Vec2), from: f64, to: f64, g: f64) {
    let pitch = g * 0.48;
    let n = ((to - from) / pitch).floor().max(1.0) as usize;
    let first = from + (to - from - (n as f64 - 1.0) * pitch) / 2.0;
    for k in 0..n {
        let (p, t) = at(first + k as f64 * pitch);
        let f = Frame3::flat(p, t);
        m.block(&f, v3(-0.1 * g, -0.82 * g, BED_TOP * g * 0.6), v3(0.1 * g, 0.82 * g, (BED_TOP + 0.07) * g), SLEEPER);
    }
}

/// The tube around a tunnel: offset and height, from one foot to the other.
fn arch(g: f64, width: f64, height: f64) -> Vec<(f64, f64)> {
    let mut out = vec![(width * g, 0.0)];
    for k in 0..=10 {
        let a = std::f64::consts::PI * k as f64 / 10.0;
        out.push((width * g * a.cos(), height * g * (0.55 + 0.45 * a.sin())));
    }
    out.push((-width * g, 0.0));
    out
}

impl RailApp {
    pub(super) fn toggle_3d(&mut self) {
        self.view3d.on = !self.view3d.on;
        if self.view3d.on {
            // drawing tools work on the flat plan
            self.flex.on = false;
            self.flex.from = None;
            self.table_ui.edit = false;
            self.forms.helix = None;
            self.relief.edit = None;
            self.set_decor_tool(decor_mode::DecorTool::Select);
            if !self.view3d.moved {
                self.fit_3d();
            }
        } else {
            self.fit_pending = true;
        }
    }

    /// A tool that draws on the plan was picked: show the plan.
    pub(super) fn leave_3d_for_tools(&mut self) {
        let drawing = self.flex.on
            || self.table_editing()
            || self.forms.helix.is_some()
            || (self.mode == Mode::Decor && self.decor.tool != decor_mode::DecorTool::Select);
        if self.view3d.on && drawing {
            self.view3d.on = false;
            self.fit_pending = true;
        }
    }

    pub(super) fn fit_3d(&mut self) {
        let b = self.layout.table.bounds().union(self.layout.bounds());
        let top = self.elevations().top();
        let room = self.cam.viewport;
        let v = &mut self.view3d;
        v.target = V3::on(b.center(), top / 2.0);
        (v.yaw, v.pitch) = (-1.78, 0.68);
        v.moved = false;
        v.view = View::Free;
        v.fitted = room.size();
        // step back until every corner shows, clear of the buttons over the view
        let inner = room.shrink2(UVec2::new(room.width() * 0.05, room.height() * 0.1));
        v.dist = 300.0;
        while v.dist < 40_000.0 {
            let shot = v.shot();
            let seen = |p: V3| shot.project(p, room).is_some_and(|(q, _)| inner.contains(q));
            let corners = [b.min, b.max, Vec2::new(b.min.x, b.max.y), Vec2::new(b.max.x, b.min.y)];
            if room.width() < 10.0 || corners.iter().all(|c| seen(V3::on(*c, 0.0)) && seen(V3::on(*c, top))) {
                break;
            }
            v.dist *= 1.04;
        }
    }

    fn scene_key(&self) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        self.rev.hash(&mut h);
        self.selection.hash(&mut h);
        self.settings.show.ties.hash(&mut h);
        (self.scenery_shown(), self.pal.dark).hash(&mut h);
        (self.mode == Mode::Relief, self.layout.parts.len(), self.layout.decor.len()).hash(&mut h);
        for l in &self.layout.layers {
            l.visible.hash(&mut h);
        }
        for b in &self.layout.table.boards {
            for v in [b.pos.x, b.pos.y, b.width, b.depth, b.angle] {
                v.to_bits().hash(&mut h);
            }
            (b.frame as u8).hash(&mut h);
        }
        h.finish()
    }

    /// Rebuild the scenery when something in it changed.
    pub(super) fn build_scene(&mut self) {
        let key = self.scene_key();
        if self.view3d.key == Some(key) {
            return;
        }
        let elev = self.elevations().clone();
        let net = self.network().clone();
        let heights = Heights::new(&elev);
        let mut m = Mesh::default();
        let mut glass = Mesh::default();
        self.build_table(&mut m);
        if self.scenery_shown() {
            self.build_decor(&mut m);
        }

        // centre lines first: supports must avoid the tracks below
        let mut points: Vec<(PartId, V3)> = Vec::new();
        let visible: Vec<&model::PlacedPart> =
            self.layout.parts.iter().filter(|p| self.layout.layer_visible(p.layer)).collect();
        for p in &visible {
            let Some(node) = net.nodes.get(&p.id) else { continue };
            for (pi, path) in node.paths.iter().enumerate() {
                let n = (path.length / 15.0).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let s = path.length * k as f64 / n as f64;
                    let h = heights.at(&elev, node, p.id, pi, s);
                    points.push((p.id, V3::on(node.point_at(pi, true, s).0, h)));
                }
            }
        }
        let tunnels: HashSet<PartId> =
            visible.iter().filter(|p| p.structure == Structure::Tunnel).map(|p| p.id).collect();
        for p in &visible {
            let Some(node) = net.nodes.get(&p.id) else { continue };
            if node.bridge {
                self.build_pit(&mut m, node, elev.part_height(p.id, node.def.ends.len()));
                continue;
            }
            let g = node.gauge;
            let mut done = HashSet::new();
            for (pi, path) in node.paths.iter().enumerate() {
                let bed = if self.selection.contains(&p.id) {
                    self.pal.accent
                } else if self.mode == Mode::Relief {
                    let grade = heights.0.get(&(p.id, pi)).map_or(0.0, |(a, b, l)| (b - a) / l * 100.0);
                    grade_color(grade, self.layout.relief.max_grade)
                } else {
                    Color32::from_rgb(0xA9, 0xA4, 0x9B)
                };
                let h = |s: f64| heights.at(&elev, node, p.id, pi, s);
                let mut s0 = 0.0;
                for &(si, _) in &path.segs {
                    let seg = &node.def.segments[si];
                    let (a, b) = (s0, s0 + seg.length());
                    s0 = b;
                    if !done.insert(si) || b - a < 1e-6 {
                        continue;
                    }
                    let line = path_line(node, &h, pi, a, b, matches!(seg, Segment::Arc { .. }));
                    let (w, top) = (p.look.bed_width(g) / 2.0, BED_TOP * g);
                    if w > 0.0 {
                        let flat = (w - 0.22 * g).max(0.3 * g);
                        m.sweep(&line, &[(w, 0.0), (flat, top), (-flat, top), (-w, 0.0)], bed);
                    }
                    rails(&mut m, &line, g);
                    if !p.look.no_ties && self.settings.show.ties {
                        sleepers(
                            &mut m,
                            &|s| {
                                let (q, t) = node.point_at(pi, true, s);
                                (V3::on(q, h(s)), t)
                            },
                            a,
                            b,
                            g,
                        );
                    }
                    self.build_support(&mut m, &line, g, p.structure);
                    self.build_piers(&mut m, node, &h, pi, (a, b), &points);
                    if p.structure == Structure::Tunnel {
                        let tube = arch(g, 2.0, 3.7);
                        glass.sweep_with(
                            &line,
                            |q| tube.iter().map(|&(o, z)| (o, if z == 0.0 { -q.z.max(0.0) } else { z })).collect(),
                            Color32::from_rgba_unmultiplied(0x7E, 0x8F, 0x66, 0x88),
                            false,
                        );
                    }
                }
            }
            if tunnels.contains(&p.id) {
                let (inner, outer) = (arch(g, 2.0, 3.7), arch(g, 2.7, 4.5));
                for e in self.structure_mouths(p) {
                    let w = p.transform.apply_pose(node.def.ends[e]);
                    let f = Frame3::flat(
                        V3::on(w.pos, elev.height_at(EndRef { part: p.id, end: e })),
                        Vec2::from_angle(w.heading),
                    );
                    for k in 1..inner.len() {
                        let at = |q: (f64, f64), x: f64| f.at(v3(x, q.0, q.1));
                        let (i0, i1, o0, o1) = (inner[k - 1], inner[k], outer[k - 1], outer[k]);
                        for x in [-0.25 * g, 0.25 * g] {
                            m.quad(at(i0, x), at(i1, x), at(o1, x), at(o0, x), STONE);
                        }
                        m.quad(at(o0, -0.25 * g), at(o1, -0.25 * g), at(o1, 0.25 * g), at(o0, 0.25 * g), STONE);
                    }
                }
            }
        }
        let v = &mut self.view3d;
        v.key = Some(key);
        v.built += 1;
        v.fixed = Arc::new(m);
        v.glass = Arc::new(glass);
        v.points = points;
    }

    fn build_table(&self, m: &mut Mesh) {
        let b = self.layout.table.bounds();
        let grass = Color32::from_rgb(0x8F, 0xAE, 0x6C);
        for board in &self.layout.table.boards {
            m.prism(&board.outline(), -BOARD, 0.0, WOOD, grass);
            let inset = 45.0;
            for (x, y) in [
                (inset, inset),
                (board.width - inset, inset),
                (board.width - inset, board.depth - inset),
                (inset, board.depth - inset),
            ] {
                let foot = board.pose().apply(Vec2::new(x, y));
                if !board.contains(foot, 0.0) {
                    continue; // outside a board that is not a rectangle
                }
                let f = Frame3::flat(V3::on(foot, 0.0), Vec2::from_angle(board.angle));
                m.block(&f, v3(-22.0, -22.0, FLOOR), v3(22.0, 22.0, -BOARD), shade(WOOD, 0.8));
            }
        }
        let wood = &self.layout.table.wood;
        for w in self.layout.table.frame_members() {
            let f = Frame3::flat(V3::on(w.a, -BOARD), w.b - w.a);
            let half = wood.thickness / 2.0;
            m.block(&f, v3(0.0, -half, -wood.height), v3((w.b - w.a).length(), half, 0.0), shade(WOOD, 0.9));
        }
        let floor =
            if self.pal.dark { Color32::from_rgb(0x3A, 0x3D, 0x42) } else { Color32::from_rgb(0xD9, 0xD6, 0xD0) };
        let r = b.size().length() * 6.0 + 4000.0;
        let c = b.center();
        let at = |x: f64, y: f64| v3(c.x + x * r, c.y + y * r, FLOOR);
        m.quad(at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0), floor);
    }

    /// The View menu can hide the scenery, but not from who works on it.
    fn scenery_shown(&self) -> bool {
        self.settings.show.scenery || self.mode == Mode::Decor
    }

    /// Millimetres on the layout for one metre in reality.
    fn metre(&self) -> f64 {
        1000.0 / catalog::scale_ratio(&self.layout.main_scale().unwrap_or_else(|| "HO".into()))
    }

    fn build_decor(&self, m: &mut Mesh) {
        let metre = self.metre();
        for (i, d) in self.layout.decor.iter().enumerate() {
            if !self.layout.layer_visible(d.layer) {
                continue;
            }
            // flat things never lie at exactly the same height
            let lift = 0.4 + i as f64 * 0.02;
            let shape = d.drawn();
            let ribbon = |m: &mut Mesh, pts: &[Vec2], width: f64, c| {
                for l in d.style.dash.cut(pts, width) {
                    for w in l.windows(2) {
                        let t = (w[1] - w[0]).normalized();
                        let line = vec![(V3::on(w[0], 0.0), t), (V3::on(w[1], 0.0), t)];
                        m.sweep(&line, &[(width / 2.0, lift), (-width / 2.0, lift)], c);
                    }
                }
            };
            if d.style.outline && shape.is_area() {
                ribbon(m, &d.edge(), model::decor::EDGE_WIDTH, rgb(d.edge_color()));
                continue;
            }
            let preset = match &*shape {
                Shape::Rect { preset, .. } | Shape::Polygon { preset, .. } | Shape::Circle { preset, .. } => *preset,
                Shape::Line { pts, width, color } => {
                    let c = rgb([color.0[0], color.0[1], color.0[2]]);
                    ribbon(m, pts, *width, c);
                    continue;
                }
                _ => continue,
            };
            let outline: Vec<Vec2> = match &*shape {
                Shape::Circle { center, radius, .. } => (0..40)
                    .map(|k| *center + Vec2::from_angle(k as f64 / 40.0 * std::f64::consts::TAU) * *radius)
                    .collect(),
                s => s.outline(),
            };
            let fill = preset.fill().0;
            let c = rgb([fill[0], fill[1], fill[2]]);
            match (preset, &*shape) {
                (Preset::Building, Shape::Rect { center, w, h, angle, .. }) => {
                    m.prism(&outline, 0.0, 6.0 * metre, c, c);
                    // a pitched roof along the longer side
                    let along = if w >= h { *angle } else { angle + std::f64::consts::FRAC_PI_2 };
                    let (l, s) = (w.max(*h) / 2.0, w.min(*h) / 2.0);
                    let f = Frame3::flat(V3::on(*center, 6.0 * metre), Vec2::from_angle(along));
                    let (e, rise) = (0.5 * metre, (s * 0.7).min(4.0 * metre));
                    let roof = Color32::from_rgb(0x9A, 0x4B, 0x3C);
                    for y in [-1.0, 1.0] {
                        let eave = y * (s + e);
                        let low = -rise * e / s.max(1.0);
                        m.quad(
                            f.at(v3(-l - e, eave, low)),
                            f.at(v3(l + e, eave, low)),
                            f.at(v3(l + e, 0.0, rise)),
                            f.at(v3(-l - e, 0.0, rise)),
                            roof,
                        );
                    }
                    for x in [-l, l] {
                        m.tri(f.at(v3(x, -s, 0.0)), f.at(v3(x, s, 0.0)), f.at(v3(x, 0.0, rise)), c);
                    }
                    self.build_windows(m, &outline, metre);
                }
                (Preset::Building, _) => {
                    m.prism(&outline, 0.0, 6.0 * metre, c, shade(c, 0.7));
                    self.build_windows(m, &outline, metre);
                }
                (Preset::Platform, _) => m.prism(&outline, 0.0, 0.9 * metre, shade(c, 0.85), c),
                (Preset::Rock, _) => {
                    // three shrinking steps
                    let mid = outline.iter().fold(Vec2::ZERO, |a, p| a + *p) * (1.0 / outline.len().max(1) as f64);
                    for (k, z0, z1) in [(1.0, 0.0, 2.0), (0.78, 2.0, 4.2), (0.5, 4.2, 6.0)] {
                        let ring: Vec<Vec2> = outline.iter().map(|p| mid.lerp(*p, k)).collect();
                        m.prism(&ring, z0 * metre, z1 * metre, shade(c, 0.9), c);
                    }
                }
                _ => m.prism(&outline, 0.0, lift, c, c),
            }
        }
    }

    fn build_windows(&self, m: &mut Mesh, outline: &[Vec2], metre: f64) {
        let glass = Color32::from_rgb(0x3E, 0x4C, 0x5A);
        let mid = outline.iter().fold(Vec2::ZERO, |a, p| a + *p) * (1.0 / outline.len().max(1) as f64);
        for i in 0..outline.len() {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            let len = a.distance(b);
            let n = (len / (3.0 * metre)).floor() as usize;
            if n == 0 {
                continue;
            }
            let t = (b - a).normalized();
            let mut out = t.perp();
            if out.dot(a - mid) < 0.0 {
                out = -out;
            }
            for k in 0..n {
                let c = a + t * (len * (k as f64 + 0.5) / n as f64) + out * 0.3;
                for floor in [1.0, 3.8] {
                    let q = |x: f64, z: f64| V3::on(c + t * (x * metre), z * metre);
                    m.quad(q(-0.5, floor), q(0.5, floor), q(0.5, floor + 1.4), q(-0.5, floor + 1.4), glass);
                }
            }
        }
    }

    /// What carries raised track: a bank when low, a deck when high, girders on bridges.
    fn build_support(&self, m: &mut Mesh, line: &Line, g: f64, structure: Structure) {
        let high = line.iter().map(|(p, _)| p.z).fold(0.0, f64::max);
        if high < 0.3 {
            return;
        }
        let bridge = structure == Structure::Bridge;
        if high <= 1.6 * g && !bridge {
            let slope = |q: V3| vec![(1.3 * g, 0.0), (1.4 * g + q.z.max(0.0) * 0.5, -q.z.max(0.0))];
            let bank = Color32::from_rgb(0x7F, 0x98, 0x5E);
            m.sweep_with(line, slope, bank, false);
            m.sweep_with(line, |q| slope(q).into_iter().map(|(o, z)| (-o, z)).collect(), bank, false);
            return;
        }
        let (w, d) = (1.45 * g, -0.4 * g);
        m.sweep(line, &[(w, 0.0), (w, d), (-w, d), (-w, 0.0), (w, 0.0)], CONCRETE);
        if bridge {
            for s in [-1.0, 1.0] {
                let (a, b) = (s * 1.45 * g, s * 1.62 * g);
                m.sweep(line, &[(a, -0.9 * g), (a, 0.75 * g), (b, 0.75 * g), (b, -0.9 * g), (a, -0.9 * g)], STEEL);
            }
        }
    }

    /// Posts under high track, beside the tracks that run below.
    fn build_piers(
        &self,
        m: &mut Mesh,
        node: &Node,
        h: &dyn Fn(f64) -> f64,
        path: usize,
        (a, b): (f64, f64),
        tracks: &[(PartId, V3)],
    ) {
        let g = node.gauge;
        let n = ((b - a) / (g * 11.0)).ceil().max(1.0) as usize;
        for k in 0..n {
            let s = a + (b - a) * (k as f64 + 0.5) / n as f64;
            let z = h(s);
            if z <= 1.6 * g {
                continue;
            }
            let (p, t) = node.point_at(path, true, s);
            let left = t.perp();
            let free = |o: f64| {
                let q = p + left * o;
                !tracks.iter().any(|(_, c)| c.z < z - 0.5 * g && c.xy().distance(q) < 1.9 * g)
            };
            let Some(o) = [0.0, 2.3 * g, -2.3 * g].into_iter().find(|o| free(*o)) else { continue };
            let foot = if self.layout.table.contains(p + left * o, 1.0) { 0.0 } else { FLOOR };
            let f = Frame3::flat(V3::on(p, 0.0), t);
            let r = 0.32 * g;
            let deck = z - 0.4 * g;
            m.block(&f, v3(-r, o - r, foot), v3(r, o + r, deck), CONCRETE);
            if o != 0.0 {
                // an arm from the post to under the track
                m.block(&f, v3(-r, o.min(0.0) - r, deck - 0.3 * g), v3(r, o.max(0.0) + r, deck), CONCRETE);
            }
        }
    }

    fn build_pit(&self, m: &mut Mesh, node: &Node, h: f64) {
        let Some(mover) = &node.def.mover else { return };
        let g = node.gauge;
        let mut outline: Vec<Vec2> = Vec::new();
        for s in mover.outline(g) {
            let pts = s.points(0.4);
            outline.extend(pts.iter().take(pts.len().saturating_sub(1)).map(|p| node.transform.apply(*p)));
        }
        let floor = Color32::from_rgb(0x6F, 0x6B, 0x66);
        m.prism(&outline, h.min(0.0), h + 0.8, STONE, floor);
        let line: Line = (0..=outline.len())
            .map(|i| {
                let n = outline.len();
                (V3::on(outline[i % n], h), (outline[(i + 1) % n] - outline[(i + n - 1) % n]).normalized())
            })
            .collect();
        let top = BED_TOP * g;
        m.sweep(&line, &[(0.0, 0.0), (0.0, top), (-0.25 * g, top), (-0.25 * g, 0.0)], STONE);
    }

    // ------------------------------------------------------------------ what moves

    fn build_moving(&self, ctx: &egui::Context, net: &Network, elev: &Elevations, now: f64) -> Mesh {
        let mut m = Mesh::default();
        let heights = Heights::new(elev);
        let operate = self.mode == Mode::Operate;
        for p in self.layout.parts.iter().filter(|p| self.layout.layer_visible(p.layer)) {
            let Some(node) = net.nodes.get(&p.id) else { continue };
            let (g, pos) = (node.gauge, self.run.sim.position(p.id));
            if node.bridge {
                let lag = self.bridge_lag(p.id, now).unwrap_or(Pose::IDENTITY);
                let seg = node.def.segments[pos].transformed(&lag).transformed(&p.transform);
                let h = elev.part_height(p.id, node.def.ends.len());
                let (a, b) = (seg.start_point(), seg.end_point());
                let t = (b - a).normalized();
                let line = vec![(V3::on(a, h), t), (V3::on(b, h), t)];
                let (w, top) = (1.25 * g, BED_TOP * g);
                m.sweep(&line, &[(w, 1.0), (w, top), (-w, top), (-w, 1.0)], Color32::from_rgb(0x5B, 0x4A, 0x40));
                rails(&mut m, &line, g);
                for s in [-1.0, 1.0] {
                    let (x, y) = (s * w, s * (w - 0.12 * g));
                    m.sweep(&line, &[(x, top), (x, 0.75 * g), (y, 0.75 * g), (y, top)], STEEL);
                }
            } else if operate && node.positions > 1 {
                // the way the turnout is set
                for (pi, path) in node.paths.iter().enumerate().filter(|(_, q)| q.route == pos) {
                    let h = |s: f64| heights.at(elev, node, p.id, pi, s);
                    let line = path_line(node, &h, pi, 0.0, path.length, true);
                    m.strip(&line, -0.2 * g, 0.2 * g, 0.42 * g, self.pal.accent);
                }
            }
        }
        if operate {
            let busy: HashSet<PartId> =
                self.run.sim.trains.iter().flat_map(|t| t.parts().collect::<Vec<_>>()).collect();
            for b in &self.layout.control.blocks {
                let color = if b.parts.iter().any(|p| busy.contains(p)) { self.pal.error } else { rgb(b.color) };
                for id in &b.parts {
                    let Some(node) = net.nodes.get(id) else { continue };
                    let g = node.gauge;
                    for (pi, path) in node.paths.iter().enumerate() {
                        let h = |s: f64| heights.at(elev, node, *id, pi, s);
                        let line = path_line(node, &h, pi, 0.0, path.length, true);
                        for s in [-1.0, 1.0] {
                            m.strip(&line, s * 1.32 * g, s * 1.55 * g, 0.06 * g, color);
                        }
                    }
                }
            }
        }
        if operate {
            // sensors: a lamp on a short post beside the track
            for s in &self.layout.control.sensors {
                let Some((foot, t, z, g)) = self.sensor_3d(net, elev, &heights, s) else { continue };
                let lit = self.ctl.watch.state(s.id).active.is_some();
                let f = Frame3::flat(V3::on(foot, z), t);
                let r = 0.3 * g;
                m.block(&f, v3(-0.07 * g, -0.07 * g, 0.0), v3(0.07 * g, 0.07 * g, 0.9 * g), Color32::from_gray(0x90));
                let (lo, hi) = (v3(-r, -r, 0.9 * g), v3(r, r, 0.9 * g + 2.0 * r));
                if lit {
                    m.glow_block(&f, lo, hi, Color32::from_rgb(250, 204, 21));
                } else {
                    m.block(&f, lo, hi, Color32::from_gray(0x46));
                }
            }
            if self.electric() != model::power::System::Off {
                self.build_wiring(&mut m, net, elev, &heights);
            }
        }
        for s in &self.layout.signals {
            let aspect = if s.closed {
                Aspect::Stop
            } else if operate {
                self.run.sim.aspect(s.part, s.end)
            } else {
                Aspect::Clear
            };
            let Some((at, dir)) = signal_marker(&self.layout, s) else { continue };
            let g = net.nodes.get(&s.part).map_or(16.5, |n| n.gauge);
            // it faces the trains that come
            let f = Frame3::flat(V3::on(at, elev.height_at(EndRef { part: s.part, end: s.end })), -dir);
            let dark = Color32::from_rgb(0x26, 0x29, 0x2E);
            if f.o.z > 0.5 * g {
                // above the ground, a bracket holds it to the track
                m.block(&f, v3(-0.3 * g, -g, -0.2 * g), v3(0.3 * g, 0.35 * g, 0.0), Color32::from_gray(0x70));
            }
            if self.layout.signal_look == model::SignalLook::Semaphore {
                let raised = f64::from(super::operate::arm_raised(ctx, "3d", at, aspect));
                build_semaphore(&mut m, &f, g, raised, aspect_color(aspect));
                continue;
            }
            m.block(&f, v3(-0.08 * g, -0.08 * g, 0.0), v3(0.08 * g, 0.08 * g, 3.0 * g), Color32::from_gray(0x90));
            m.block(&f, v3(-0.12 * g, -0.32 * g, 2.6 * g), v3(0.12 * g, 0.32 * g, 4.4 * g), dark);
            for (k, a) in [Aspect::Stop, Aspect::Caution, Aspect::Clear].into_iter().enumerate() {
                let z = (2.95 + 0.52 * k as f64) * g;
                let c = if a == aspect { aspect_color(a) } else { Color32::from_gray(0x40) };
                m.glow_block(&f, v3(0.12 * g, -0.17 * g, z - 0.17 * g), v3(0.17 * g, 0.17 * g, z + 0.17 * g), c);
            }
        }
        let in_cab = (self.view3d.view == View::Cab).then(|| self.camera_train()).flatten().map(|t| t.id);
        for t in &self.run.sim.trains {
            let last = t.consist.len().saturating_sub(1);
            for (k, a, b) in self.vehicle_ends(t, net, elev, &heights, now) {
                if in_cab == Some(t.id) && k == 0 {
                    continue;
                }
                let lit = t.powered && (self.electric() != model::power::System::Dcc || t.decoder.functions[0]);
                let (first, end) = (lit && k == 0, lit && k == last);
                build_vehicle(&mut m, t.consist[k].kind, a, b, t.gauge, rgb(t.vehicle_color(k)), first, end);
            }
        }
        m
    }

    /// Foot of a sensor's post, its direction, height and the gauge.
    fn sensor_3d(
        &self,
        net: &Network,
        elev: &Elevations,
        heights: &Heights,
        s: &model::control::Sensor,
    ) -> Option<(Vec2, Vec2, f64, f64)> {
        let node = net.nodes.get(&s.part).filter(|n| s.path < n.paths.len())?;
        let (p, t) = node.point_at(s.path, true, s.s);
        let z = heights.at(elev, node, s.part, s.path, s.s);
        Some((p + t.perp() * (1.75 * node.gauge), t, z, node.gauge))
    }

    fn sensor_under_3d(&self, net: &Network, elev: &Elevations, shot: &Shot, rect: Rect, at: Pos2) -> Option<Vec2> {
        let heights = Heights::new(elev);
        let near = |s: &model::control::Sensor| {
            let (foot, _, z, g) = self.sensor_3d(net, elev, &heights, s)?;
            let (q, _) = shot.project(V3::on(foot, z + 1.2 * g), rect)?;
            // the plan's own click wants the point on the track
            (q.distance(at) < 13.0).then_some((q.distance(at), Self::sensor_point(net, s)?))
        };
        let best = self.layout.control.sensors.iter().filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0));
        best.map(|(_, p)| p)
    }

    #[cfg(test)]
    pub(super) fn sensor_lamp_3d(&mut self, i: usize) -> Option<Pos2> {
        let (net, elev) = (self.network().clone(), self.elevations().clone());
        let (foot, _, z, g) = self.sensor_3d(&net, &elev, &Heights::new(&elev), self.layout.control.sensors.get(i)?)?;
        self.view3d.shot().project(V3::on(foot, z + 1.2 * g), self.cam.viewport).map(|(q, _)| q)
    }

    /// Where the wires go (red and blue studs on the rails) and the joints to insulate (white bars).
    fn build_wiring(&self, m: &mut Mesh, net: &Network, elev: &Elevations, heights: &Heights) {
        let stud = |m: &mut Mesh, at: V3, t: Vec2, half: Vec2, h: f64, c: Color32| {
            m.glow_block(&Frame3::flat(at, t), v3(-half.x, -half.y, 0.0), v3(half.x, half.y, h), c);
        };
        for z in &self.elec.wiring.zones {
            for id in &z.feeds {
                let Some(node) = net.nodes.get(id) else { continue };
                let s = node.paths[0].length / 2.0;
                let (p, t) = node.point_at(0, true, s);
                let (g, h) = (node.gauge, heights.at(elev, node, *id, 0, s));
                for (k, ink) in [(-1.0, model::wiring::Ink::Red), (1.0, model::wiring::Ink::Blue)] {
                    let q = p + t.perp() * (k * 0.75 * g);
                    let [r, gr, b] = ink.rgb();
                    stud(m, V3::on(q, h), t, Vec2::new(0.22 * g, 0.22 * g), 0.75 * g, Color32::from_rgb(r, gr, b));
                }
            }
        }
        for c in &self.elec.wiring.cuts {
            let Some(end) = self.layout.world_end(c.ends.0.part, c.ends.0.end) else { continue };
            let g = net.nodes.get(&c.ends.0.part).map_or(16.5, |n| n.gauge);
            let t = Vec2::from_angle(end.heading);
            let color = if c.crossed { self.pal.warn } else { Color32::WHITE };
            for k in [-1.0, 1.0] {
                let q = V3::on(c.at + t * (k * 0.14 * g), elev.height_at(c.ends.0));
                stud(m, q, t, Vec2::new(0.05 * g, 1.3 * g), 0.6 * g, color);
            }
        }
    }

    /// Front and rear of each vehicle, on the rail tops.
    fn vehicle_ends(
        &self,
        t: &Train,
        net: &Network,
        elev: &Elevations,
        heights: &Heights,
        now: f64,
    ) -> Vec<(usize, V3, V3)> {
        let riding =
            (t.trail.len() == 1).then(|| t.trail[0].part).filter(|p| net.nodes.get(p).is_some_and(|n| n.bridge));
        let at = |d: f64| -> Option<V3> {
            let (st, s) = t.step_behind(net, d)?;
            let node = net.nodes.get(&st.part)?;
            let (p, _) = node.point_at(st.path, st.forward, s);
            let along = if st.forward { s } else { net.length(st) - s };
            let z = heights.at(elev, node, st.part, st.path, along) + RAIL_TOP * t.gauge;
            Some(V3::on(riding.map_or(p, |id| self.lagged(id, p, now)), z))
        };
        t.spans().into_iter().enumerate().filter_map(|(k, (a, b))| Some((k, at(a)?, at(b)?))).collect()
    }

    fn camera_train(&self) -> Option<&Train> {
        self.run.sim.trains.iter().find(|t| Some(t.id) == self.run.selected).or(self.run.sim.trains.first())
    }

    /// Move the camera with its train.
    fn aim(&mut self, net: &Network, elev: &Elevations, now: f64, dt: f64, ctx: &egui::Context) {
        if self.view3d.view == View::Free {
            return;
        }
        let heights = Heights::new(elev);
        let found = self
            .camera_train()
            .and_then(|t| self.vehicle_ends(t, net, elev, &heights, now).first().copied().map(|v| (v, t.gauge)));
        let Some(((_, front, rear), g)) = found else {
            self.view3d.view = View::Free;
            return;
        };
        let v = &mut self.view3d;
        let k = 1.0 - (-dt * 7.0).exp();
        let dir = (front - rear).normalized();
        let goal = front.lerp(rear, 0.5) + V3::UP * (1.2 * g);
        if (goal - v.target).length() > 0.5 {
            ctx.request_repaint();
        }
        v.target = v.target.lerp(goal, k);
        // the driver sits near the front, the head turns a little after the engine
        let seat = front - dir * (1.2 * g) + V3::UP * (2.0 * g);
        let look = v.cab.map_or(dir, |(_, old)| if old.dot(dir) < 0.0 { dir } else { old.lerp(dir, k).normalized() });
        v.cab = Some((seat, look));
    }

    // ------------------------------------------------------------------ the canvas

    /// The track point under the pointer: its part, place in the scene and distance on screen.
    pub(super) fn track_under(&self, at: Pos2, rect: Rect, max: f32) -> Option<(PartId, V3)> {
        let shot = self.view3d.shot();
        self.view3d
            .points
            .iter()
            .filter_map(|&(id, p)| {
                let (s, far) = shot.project(p, rect)?;
                let d = s.distance(at);
                // among points as close on screen, the nearest to the eye is the one seen
                (d < max).then_some((d as f64 + far * 0.02, id, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id, p)| (id, p))
    }

    pub(super) fn canvas_3d(&mut self, ui: &mut Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.cam.viewport = rect;
        if self.fit_pending && rect.width() > 10.0 {
            let b = self.layout.table.bounds().union(self.layout.bounds()).expand(60.0);
            self.cam.fit(b, 30.0);
            self.fit_pending = false;
            // a camera travelling with a train keeps its place
            if self.view3d.view == View::Free {
                self.fit_3d();
            }
        } else if self.view3d.view == View::Free
            && !self.view3d.moved
            && (self.view3d.fitted - rect.size()).length() > 1.0
        {
            self.fit_3d();
        }

        // ---- moving the eye
        let (scroll, pinch, shift, dt) =
            ctx.input(|i| (i.smooth_scroll_delta(), i.zoom_delta(), i.modifiers.shift, i.stable_dt as f64));
        if resp.contains_pointer() {
            let k = pinch as f64 * (scroll.y as f64 * 0.0025).exp();
            if (k - 1.0).abs() > 1e-6 && self.view3d.view != View::Cab {
                self.view3d.zoom(k);
            }
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            let v = &mut self.view3d;
            let slide = shift || !resp.dragged_by(egui::PointerButton::Primary);
            match v.view {
                View::Cab => {
                    v.glance.0 = (v.glance.0 + d.x as f64 * 0.004).clamp(-2.6, 2.6);
                    v.glance.1 = (v.glance.1 + d.y as f64 * 0.003).clamp(-0.6, 0.6);
                }
                View::Free if slide => {
                    let k = v.dist * 2.0 * 0.35_f64.tan() / rect.height().max(1.0) as f64;
                    let ahead = -Vec2::from_angle(v.yaw);
                    let step = ahead.perp() * (d.x as f64 * k) + ahead * (d.y as f64 * k / v.pitch.sin().max(0.35));
                    v.target = v.target + V3::on(step, 0.0);
                    v.moved = true;
                }
                _ => {
                    v.yaw -= d.x as f64 * 0.006;
                    v.pitch = (v.pitch + d.y as f64 * 0.005).clamp(0.03, 1.55);
                    v.moved = true;
                }
            }
        }

        // ---- the scene
        self.build_scene();
        let net = self.network().clone();
        let elev = self.elevations().clone();
        self.aim(&net, &elev, now, dt.min(0.1), &ctx);
        if self.bridge_anim_running(now) {
            ctx.request_repaint();
        }
        let shot = self.view3d.shot();
        let moving = self.build_moving(&ctx, &net, &elev, now);
        self.click_3d(&resp, &painter, &net, &elev, &shot, now);

        let b = self.layout.table.bounds().union(self.layout.bounds());
        let background =
            if self.pal.dark { Color32::from_rgb(0x1E, 0x22, 0x28) } else { Color32::from_rgb(0xDC, 0xE6, 0xEE) };
        let picture = Mutex::new(Picture {
            shot,
            fixed: self.view3d.fixed.clone(),
            rev: self.view3d.built,
            moving,
            glass: self.view3d.glass.clone(),
            background,
            dark: self.pal.dark,
            focus: (V3::on(b.center(), 0.0), b.size().length() / 2.0 + 250.0),
        });
        let gpu = self.view3d.gpu.clone();
        painter.add(egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, p| {
                let mut gpu = gpu.lock().unwrap();
                if let Ok(g) = gpu.get_or_insert_with(|| Gpu::new(p.gl())) {
                    g.draw(p.gl(), &picture.lock().unwrap(), info.viewport_in_pixels(), p.intermediate_fbo());
                }
            })),
        });
        let failed = self.view3d.gpu.lock().unwrap().as_ref().and_then(|r| r.as_ref().err().cloned());
        if let Some(e) = failed {
            self.view3d.on = false;
            self.fit_pending = true;
            self.notify(
                lang::trf!(
                    "La vue 3D n'est pas possible sur cet ordinateur : {e}",
                    "The 3D view does not work on this computer: {e}",
                    "Die 3D-Ansicht funktioniert auf diesem Computer nicht: {e}"
                ),
                super::ToastKind::Error,
            );
        }
        // over the picture
        let front = ui.painter_at(rect);
        self.labels_3d(&front, &net, &elev, &shot, rect, now);
        self.pointer_3d(&resp, &front, &shot);
    }

    fn signal_under(&self, elev: &Elevations, shot: &Shot, rect: Rect, at: Pos2) -> Option<Vec2> {
        self.layout
            .signals
            .iter()
            .filter_map(|s| {
                let (foot, _) = signal_marker(&self.layout, s)?;
                let z = elev.height_at(EndRef { part: s.part, end: s.end });
                let g = self.layout.part(s.part).map_or(16.5, |p| catalog::gauge_mm(&self.layout.def_of(p).scale));
                let near = [0.0, 1.8, 3.5]
                    .iter()
                    .filter_map(|k| shot.project(V3::on(foot, z + k * g), rect))
                    .map(|(q, _)| q.distance(at))
                    .fold(f32::INFINITY, f32::min);
                (near < 13.0).then_some((near, foot))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p)
    }

    fn train_under(
        &self,
        net: &Network,
        elev: &Elevations,
        shot: &Shot,
        rect: Rect,
        at: Pos2,
        now: f64,
    ) -> Option<u32> {
        let heights = Heights::new(elev);
        let mut best: Option<(f32, u32)> = None;
        for t in &self.run.sim.trains {
            for (_, a, b) in self.vehicle_ends(t, net, elev, &heights, now) {
                let up = V3::UP * (1.3 * t.gauge);
                let Some((_, far)) = shot.project(a, rect) else { continue };
                // half the height of a coach, on screen
                let size = (1.6 * t.gauge / far / (shot.fov / 2.0).tan()) as f32 * rect.height() / 2.0;
                for k in 0..=6 {
                    let Some((q, _)) = shot.project(a.lerp(b, k as f64 / 6.0) + up, rect) else { continue };
                    let d = q.distance(at);
                    if d < size.max(12.0) && best.is_none_or(|(e, _)| d < e) {
                        best = Some((d, t.id));
                    }
                }
            }
        }
        best.map(|(_, id)| id)
    }

    fn click_3d(
        &mut self,
        resp: &egui::Response,
        _painter: &egui::Painter,
        net: &Network,
        elev: &Elevations,
        shot: &Shot,
        now: f64,
    ) {
        let Some(at) = resp.hover_pos().filter(|_| resp.clicked()) else { return };
        let rect = resp.rect;
        let track = self.track_under(at, rect, 26.0);
        match self.mode {
            Mode::Operate => {
                if self.run.tool == Tool::Drive
                    && let Some(id) = self.train_under(net, elev, shot, rect, at, now)
                {
                    self.run.selected = Some(id);
                    return;
                }
                let signal = matches!(self.run.tool, Tool::Drive | Tool::Signals)
                    .then(|| self.signal_under(elev, shot, rect, at))
                    .flatten();
                let sensor =
                    (self.run.tool == Tool::Sensors).then(|| self.sensor_under_3d(net, elev, shot, rect, at)).flatten();
                match signal.or(sensor).or(track.map(|(_, p)| p.xy())) {
                    // the plan's own click, at the same place on the layout
                    Some(w) => self.operate_click(net, w, now),
                    None if self.run.tool == Tool::Drive => self.run.selected = None,
                    None => {}
                }
            }
            Mode::Build => {
                let end = self
                    .analysis()
                    .open
                    .clone()
                    .into_iter()
                    .filter_map(|(r, p)| {
                        let (q, _) = shot.project(V3::on(p.pos, elev.height_at(r)), rect)?;
                        (q.distance(at) < 14.0).then_some((q.distance(at), r))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, e)) = end {
                    self.build.active_end = Some(e);
                    self.build.last_attach = None;
                } else if let Some((id, _)) = track {
                    if self.layout.usable_parts().contains(&id) {
                        self.click_part(id, resp.ctx.input(|i| i.modifiers.shift));
                    }
                } else if !self.settings.habits.keep_selection {
                    self.selection.clear();
                }
            }
            Mode::Relief | Mode::Decor => {}
        }
    }

    fn pointer_3d(&self, resp: &egui::Response, painter: &egui::Painter, shot: &Shot) {
        let active = matches!(self.mode, Mode::Build | Mode::Operate);
        let Some(at) = resp.hover_pos().filter(|_| active && !resp.dragged()) else { return };
        if let Some((_, p)) = self.track_under(at, resp.rect, 26.0)
            && let Some((q, _)) = shot.project(p + V3::UP * 6.0, resp.rect)
        {
            painter.circle(q, 6.0, self.pal.accent.gamma_multiply(0.35), Stroke::new(2.0, self.pal.accent));
            painter.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    fn labels_3d(&self, painter: &egui::Painter, net: &Network, elev: &Elevations, shot: &Shot, rect: Rect, now: f64) {
        let pal = self.pal;
        let tag = |at: V3, text: &str, fill: Color32, fg: Color32| {
            let Some((q, _)) = shot.project(at, rect) else { return };
            let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.0), fg);
            let r = Align2::CENTER_BOTTOM.anchor_size(q, g.size()).expand2(UVec2::new(6.0, 3.0));
            painter.rect_filled(r, 5.0, fill);
            painter.galley(r.min + UVec2::new(6.0, 3.0), g, fg);
        };
        if self.view3d.view != View::Cab {
            let metre = self.metre();
            let shown = |d: &&model::decor::Decor| self.scenery_shown() && self.layout.layer_visible(d.layer);
            for d in self.layout.decor.iter().filter(shown) {
                let (at, text) = match &d.shape {
                    Shape::Text { at, text, .. } => (V3::on(*at, 2.0), text),
                    Shape::Rect { label, preset, .. }
                    | Shape::Polygon { label, preset, .. }
                    | Shape::Circle { label, preset, .. } => {
                        let z = if *preset == Preset::Building { 11.0 * metre } else { metre };
                        (V3::on(d.shape.bounds().center(), z), label)
                    }
                    _ => continue,
                };
                if !text.is_empty() {
                    tag(at, text, pal.card.gamma_multiply(0.85), pal.text);
                }
            }
            if self.mode == Mode::Operate {
                let heights = Heights::new(elev);
                for t in &self.run.sim.trains {
                    if let Some(&(_, a, b)) = self.vehicle_ends(t, net, elev, &heights, now).first() {
                        let chosen = self.run.selected == Some(t.id);
                        let text = format!("{} · {:.0} km/h", t.name, t.speed_kmh());
                        let (fill, fg) = if chosen { (pal.accent, Color32::WHITE) } else { (pal.card, pal.text) };
                        tag(a.lerp(b, 0.5) + V3::UP * (3.6 * t.gauge), &text, fill.gamma_multiply(0.9), fg);
                    }
                }
            }
        }
        if self.mode == Mode::Build {
            for (r, p) in self.analysis.free_ends() {
                if !self.settings.show.ends && self.build.active_end != Some(*r) {
                    continue;
                }
                if let Some((q, _)) = shot.project(V3::on(p.pos, elev.height_at(*r) + 6.0), rect) {
                    let active = self.build.active_end == Some(*r);
                    let c = if active { pal.accent } else { pal.open_end };
                    painter.circle(q, if active { 7.0 } else { 5.0 }, c, Stroke::new(2.0, Color32::WHITE));
                }
            }
        }
    }

    pub(super) fn status_3d(&self) -> &'static str {
        match (self.view3d.view, self.mode) {
            (View::Cab, _) => lang::tr!(
                "Dans la cabine : glissez pour regarder autour · M : revenir au plan",
                "In the cab: drag to look around · M: back to the plan",
                "Im Führerstand: ziehen, um sich umzusehen · M: zurück zum Plan"
            ),
            (View::Follow, _) => {
                lang::tr!(
                    "La caméra suit le train : glissez pour tourner autour · molette : approcher · M : plan",
                    "The camera follows the train: drag to turn around it · wheel: closer · M: plan",
                    "Die Kamera folgt dem Zug: ziehen, um ihn zu umkreisen · Mausrad: näher · M: Plan"
                )
            }
            (_, Mode::Operate) => {
                lang::tr!(
                    "Glissez : tourner · ⇧ + glisser : déplacer · molette : approcher · clic : aiguillage, signal, train · M : plan",
                    "Drag: turn · ⇧ + drag: slide · wheel: closer · click: turnout, signal, train · M: plan",
                    "Ziehen: drehen · ⇧ + ziehen: verschieben · Mausrad: näher · Klick: Weiche, Signal, Zug · M: \
                     Plan"
                )
            }
            (_, Mode::Relief) => {
                lang::tr!(
                    "Glissez : tourner autour · molette : approcher · M : revenir au plan pour régler les hauteurs",
                    "Drag: turn around · wheel: closer · M: back to the plan to set heights",
                    "Ziehen: umkreisen · Mausrad: näher · M: zurück zum Plan, um Höhen festzulegen"
                )
            }
            (_, Mode::Decor) => {
                lang::tr!(
                    "Glissez : tourner autour · molette : approcher · M : revenir au plan pour modifier le décor",
                    "Drag: turn around · wheel: closer · M: back to the plan to change the scenery",
                    "Ziehen: umkreisen · Mausrad: näher · M: zurück zum Plan, um die Landschaft zu ändern"
                )
            }
            _ => lang::tr!(
                "Glissez : tourner autour · ⇧ + glisser : déplacer · molette : approcher · F : tout voir · M : plan",
                "Drag: turn around · ⇧ + drag: slide · wheel: closer · F: see everything · M: plan",
                "Ziehen: umkreisen · ⇧ + ziehen: verschieben · Mausrad: näher · F: alles zeigen · M: Plan"
            ),
        }
    }

    /// Camera choice, at the top of the 3D view.
    pub(super) fn camera_overlay(&mut self, ctx: &egui::Context, canvas: Rect) {
        if self.run.sim.trains.is_empty() || self.mode != Mode::Operate {
            if self.view3d.view != View::Free {
                self.view3d.view = View::Free;
            }
            return;
        }
        let pal = self.pal;
        egui::Area::new(egui::Id::unique("camera3d"))
            .fixed_pos(canvas.left_top() + UVec2::new(14.0, 14.0))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(8)
                    .inner_margin(4)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(lang::tr!("Caméra", "Camera", "Kamera")).small().color(pal.text_weak),
                            );
                            for (v, label, tip) in [
                                (
                                    View::Free,
                                    lang::tr!("Libre", "Free", "Frei"),
                                    lang::tr!(
                                        "Tourner autour du réseau",
                                        "Turn around the layout",
                                        "Um die Anlage kreisen"
                                    ),
                                ),
                                (
                                    View::Follow,
                                    lang::tr!("Suivre le train", "Follow the train", "Dem Zug folgen"),
                                    lang::tr!(
                                        "La caméra accompagne le train choisi",
                                        "The camera goes along with the chosen train",
                                        "Die Kamera begleitet den gewählten Zug"
                                    ),
                                ),
                                (
                                    View::Cab,
                                    lang::tr!("En cabine", "In the cab", "Im Führerstand"),
                                    lang::tr!(
                                        "Conduire depuis la locomotive",
                                        "Drive from the locomotive",
                                        "Von der Lokomotive aus fahren"
                                    ),
                                ),
                            ] {
                                let b = egui::Button::selectable(self.view3d.view == v, label);
                                if ui.add(b).on_hover_text(tip).clicked() {
                                    self.set_camera(v);
                                }
                            }
                        });
                    });
            });
    }

    /// See the whole layout again (F, « Ajuster »).
    pub(super) fn see_all(&mut self) {
        self.fit_pending = true;
        self.view3d.view = View::Free;
    }

    pub(super) fn set_camera(&mut self, v: View) {
        let old = std::mem::replace(&mut self.view3d.view, v);
        self.view3d.glance = (0.0, 0.0);
        self.view3d.cab = None;
        match v {
            View::Follow => {
                self.view3d.dist = 520.0;
                self.view3d.pitch = 0.38;
                self.view3d.moved = true;
            }
            View::Free if old != View::Free => self.fit_3d(),
            _ => {}
        }
    }
}

/// A lattice mast and its arm, on the right of the driver, who looks at the face `f.x`.
fn build_semaphore(m: &mut Mesh, f: &Frame3, g: f64, raised: f64, lamp: Color32) {
    let (steel, top) = (Color32::from_gray(0x8A), 5.2 * g);
    m.block(f, v3(-0.3 * g, -0.3 * g, 0.0), v3(0.3 * g, 0.3 * g, 0.15 * g), Color32::from_gray(0x70));
    for s in [-1.0, 1.0] {
        let y = s * 0.15 * g;
        m.block(f, v3(-0.05 * g, y - 0.04 * g, 0.0), v3(0.05 * g, y + 0.04 * g, top), steel);
    }
    for k in 0..9 {
        let z = (0.5 + 0.55 * f64::from(k)) * g;
        m.block(f, v3(-0.04 * g, -0.15 * g, z), v3(0.04 * g, 0.15 * g, z + 0.06 * g), steel);
    }
    // the arm turns about a point near the top, in front of the mast
    let (sin, cos) = raised.sin_cos();
    let arm =
        Frame3 { o: f.at(v3(0.09 * g, 0.0, 4.7 * g)), x: f.x, y: f.y * cos + f.z * sin, z: f.z * cos - f.y * sin };
    let (len, w) = (1.5 * g, 0.17 * g);
    let (red, white) = (Color32::from_rgb(0xD3, 0x2F, 0x2F), Color32::from_gray(0xF2));
    for (a, b, c) in [(-0.3 * g, 0.62 * len, red), (0.62 * len, 0.8 * len, white), (0.8 * len, len, red)] {
        m.block(&arm, v3(0.0, a, -w), v3(0.06 * g, b, w), c);
    }
    m.glow_block(f, v3(0.05 * g, -0.45 * g, 4.05 * g), v3(0.17 * g, -0.15 * g, 4.35 * g), lamp);
}

/// One vehicle between two points of the rails, front first.
#[allow(clippy::too_many_arguments)]
fn build_vehicle(
    m: &mut Mesh,
    kind: VehicleKind,
    front: V3,
    rear: V3,
    gauge: f64,
    color: Color32,
    first: bool,
    last: bool,
) {
    let u = gauge / 16.5; // sizes below are H0 millimetres
    let f = Frame3::along(front.lerp(rear, 0.5), front - rear);
    let half = (front - rear).length() / 2.0;
    let dark = Color32::from_rgb(0x2B, 0x2D, 0x31);
    let glass = Color32::from_rgb(0x2C, 0x3A, 0x48);
    let roof = Color32::from_rgb(0x8B, 0x90, 0x96);
    let q = |x: f64, y: f64, z: f64| v3(x, y * u, z * u);
    // bogies
    for s in [-1.0, 1.0] {
        let c = s * (half - 24.0 * u).max(half * 0.4);
        m.block(&f, q(c - 13.0 * u, -11.0, 1.0), q(c + 13.0 * u, 11.0, 9.0), dark);
    }
    m.block(&f, q(-half * 0.94, -13.0, 8.0), q(half * 0.94, 13.0, 11.0), dark);
    let round_roof = |m: &mut Mesh, z: f64, w: f64, l: f64| {
        let arc: Vec<(f64, f64)> = (0..=8)
            .map(|k| {
                let a = std::f64::consts::PI * k as f64 / 8.0;
                (w * a.cos(), z + 5.5 * a.sin())
            })
            .collect();
        for k in 1..arc.len() {
            let ((y0, z0), (y1, z1)) = (arc[k - 1], arc[k]);
            m.quad(f.at(q(-l, y0, z0)), f.at(q(l, y0, z0)), f.at(q(l, y1, z1)), f.at(q(-l, y1, z1)), roof);
            for x in [-l, l] {
                m.tri(f.at(q(x, 0.0, z)), f.at(q(x, y0, z0)), f.at(q(x, y1, z1)), roof);
            }
        }
    };
    match kind {
        VehicleKind::Loco => {
            let l = half * 0.97;
            m.block(&f, q(-l, -16.5, 10.0), q(l, 16.5, 38.0), color);
            m.block(&f, q(-l - 0.2, -16.8, 14.0), q(l + 0.2, 16.8, 17.0), Color32::from_gray(0xE8));
            round_roof(m, 38.0, 16.5, l);
            for s in [-1.0, 1.0] {
                // windscreen, driver's side windows, roof gear
                let e = s * (l + 0.35);
                m.block(&f, q(e.min(0.0).max(e - 0.4), -13.0, 26.0), q(e.max(e - 0.4), 13.0, 35.5), glass);
                let c = s * (l - 13.0 * u);
                m.block(&f, q(c - 6.0 * u, -16.9, 26.0), q(c + 6.0 * u, 16.9, 35.0), glass);
                let r = s * l * 0.5;
                m.block(&f, q(r - 9.0 * u, -7.0, 42.0), q(r + 9.0 * u, 7.0, 45.5), dark);
            }
        }
        VehicleKind::Coach => {
            let l = half * 0.99;
            m.block(&f, q(-l, -16.5, 10.0), q(l, 16.5, 37.0), color);
            round_roof(m, 37.0, 16.5, l);
            let n = (l * 2.0 / (17.0 * u)).floor().max(1.0) as usize;
            for k in 0..n {
                let c = -l + 2.0 * l * (k as f64 + 0.5) / n as f64;
                m.block(&f, q(c - 5.5 * u, -16.8, 22.5), q(c + 5.5 * u, 16.8, 32.5), glass);
            }
        }
        VehicleKind::Wagon => {
            let l = half * 0.97;
            m.block(&f, q(-l, -16.0, 10.0), q(l, 16.0, 22.0), dark);
            for s in [-1.0, 1.0] {
                m.block(&f, q(-l, s * 16.0 - 0.8, 10.0), q(l, s * 16.0 + 0.8, 27.0), color);
                m.block(&f, q(s * l - 0.8 * u, -16.0, 10.0), q(s * l + 0.8 * u, 16.0, 27.0), color);
            }
        }
    }
    // white lights ahead, red ones behind
    for (on, x, c) in [
        (first, half * 0.97 + 0.4, Color32::from_rgb(0xFF, 0xF6, 0xD8)),
        (last, -half * 0.99 - 0.4, Color32::from_rgb(0xFF, 0x3B, 0x30)),
    ] {
        for y in [-10.5, 10.5] {
            if on {
                m.glow_block(&f, q(x - 0.5, y - 1.8, 18.5), q(x + 0.5, y + 1.8, 22.0), c);
            }
        }
    }
}
