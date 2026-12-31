//! The layout and the films shown in the documentation (`tools/pictures.sh`), started with
//! `RAILPLAN_DEMO=showcase` and `RAILPLAN_DEMO=…,film:<kind>:<frames>:<directory>`.

use super::{Mode, RailApp};
use geom::{Pose, Vec2};
use model::decor::{Preset, Rgba, Shape};
use model::sim::{Vehicle, VehicleKind};
use model::templates::Template;
use model::{PartId, Structure, flex};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type Slot = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

/// A film being taken: one picture of the window per step, at a steady pace whatever the computer does.
pub struct Film {
    kind: String,
    frames: usize,
    dir: PathBuf,
    frame: usize,
    /// Asked for this frame's picture already.
    asked: bool,
    slot: Slot,
}

/// Time between two pictures (s).
pub const FILM_STEP: f64 = 1.0 / 15.0;

impl RailApp {
    /// Two concentric ovals with a siding, a station, a tunnel, a climbing main line and two trains.
    pub(super) fn demo_showcase(&mut self) {
        self.apply_template(Template::Oval);
        let parts = self.catalog_parts();
        let find = |k: &str| parts.iter().find(|p| p.article.ends_with(k)).cloned();
        let (Some(straight), Some(r1), Some(r2), Some(turnout), Some(back), Some(bumper)) =
            (find("188"), find("130"), find("230"), find("611"), find("224"), find("977"))
        else {
            return;
        };
        let l = &mut self.layout;
        l.clear();
        l.name = "Saint-Rail".into();
        l.table = model::Table::rect(2200.0, 1150.0);
        let mut at = Pose::new(Vec2::ZERO, 0.0);
        let put = |l: &mut model::Layout, def: &Arc<catalog::PartDef>, via: usize, exit: usize, at: &mut Pose| {
            let id = l.attach_part(def, via, *at);
            *at = l.world_end(id, exit).unwrap();
            id
        };
        // the inner oval, with its siding
        let t = put(l, &turnout, 0, 1, &mut at);
        let mut inner = vec![t];
        for (def, n) in [(&straight, 4), (&r1, 6), (&straight, 5), (&r1, 6)] {
            inner.extend((0..n).map(|_| put(l, def, 0, 1, &mut at)));
        }
        at = l.world_end(t, 2).unwrap();
        put(l, &back, 1, 0, &mut at);
        for _ in 0..2 {
            put(l, &straight, 0, 1, &mut at);
        }
        put(l, &bumper, 0, 0, &mut at);
        // the outer one
        at = Pose::new(Vec2::new(0.0, -77.5), 0.0);
        let mut outer = Vec::new();
        for (def, n) in [(&straight, 5), (&r2, 6), (&straight, 5), (&r2, 6)] {
            outer.extend((0..n).map(|_| put(l, def, 0, 1, &mut at)));
        }
        l.center_on_table();
        let o = l.world_end(inner[0], 0).unwrap().pos;
        l.set_height(outer[0], 0, 0.0, None);
        l.set_height(outer[13], 1, 50.0, None);
        l.set_structure(&[&inner[6..9], &outer[6..9]].concat(), Structure::Tunnel);
        l.set_structure(&outer[11..16], Structure::Bridge);

        let v = |x: f64, y: f64| o + Vec2::new(x, y);
        let rect = |x, y, w, h, angle, preset, label: &str| Shape::Rect {
            center: v(x, y),
            w,
            h,
            angle,
            preset,
            label: label.into(),
        };
        let line = |pts: Vec<Vec2>, width, c: [u8; 3]| Shape::Line { pts, width, color: Rgba([c[0], c[1], c[2], 255]) };
        let shapes = [
            line(vec![v(-150.0, 330.0), v(150.0, 300.0), v(560.0, 330.0), v(1080.0, 300.0)], 60.0, [0x8A, 0x8D, 0x91]),
            rect(560.0, 128.0, 420.0, 38.0, 0.0, Preset::Platform, ""),
            rect(
                560.0,
                205.0,
                300.0,
                86.0,
                0.0,
                Preset::Building,
                lang::tr!("Gare de Saint-Rail", "Saint-Rail station", "Bahnhof Saint-Rail"),
            ),
            rect(20.0, 440.0, 120.0, 90.0, 0.12, Preset::Building, ""),
            rect(190.0, 470.0, 100.0, 110.0, 0.05, Preset::Building, lang::tr!("Mairie", "Town hall", "Rathaus")),
            rect(20.0, 580.0, 110.0, 80.0, -0.15, Preset::Building, ""),
            rect(350.0, 440.0, 130.0, 80.0, 0.0, Preset::Building, lang::tr!("Café", "Café", "Café")),
            rect(350.0, 590.0, 100.0, 80.0, 0.1, Preset::Building, ""),
            Shape::Polygon {
                pts: [(620, 450), (760, 410), (930, 440), (980, 540), (880, 640), (700, 620), (610, 540)]
                    .map(|(x, y)| v(f64::from(x), f64::from(y)))
                    .to_vec(),
                preset: Preset::Water,
                label: lang::tr!("Étang", "Pond", "Teich").into(),
            },
            rect(850.0, 215.0, 150.0, 70.0, 0.0, Preset::Grass, lang::tr!("Parc", "Park", "Park")),
        ];
        for s in shapes {
            l.add_decor(s, 0);
        }
        for (ids, k) in [(&inner, 3), (&inner, 14), (&outer, 3), (&outer, 14)] {
            l.toggle_signal(ids[k], 1);
        }
        let (a, b) = (l.control.add_block(), l.control.add_block());
        for (block, name, ids) in [
            (a, lang::tr!("Gare", "Station", "Bahnhof"), &inner[..5]),
            (b, lang::tr!("Viaduc", "Viaduct", "Viadukt"), &outer[11..16]),
        ] {
            ids.iter().for_each(|&id| {
                l.control.toggle_block_part(block, id);
            });
            l.control.block_mut(block).unwrap().name = name.into();
        }
        l.control.motor_mut(t);
        self.rev += 1;
        self.fit_pending = true;
        self.demo_showcase_trains(outer[1], inner[13]);
        self.mark_saved();
        self.set_mode(Mode::Build);
    }

    /// A curve being bent, or a turnout being laid in it, seen from near.
    pub(super) fn demo_shaping(&mut self, turnout: bool) {
        self.set_mode(super::Mode::Build);
        let l = &mut self.layout;
        l.clear();
        l.table = model::Table::rect(1300.0, 800.0);
        let pose = |x: f64, y: f64, deg: f64| Pose::new(Vec2::new(x, y), deg.to_radians());
        let line =
            [pose(80.0, 180.0, 0.0), pose(330.0, 180.0, 0.0), pose(1000.0, 480.0, 60.0), pose(1100.0, 720.0, 75.0)];
        let ids: Vec<PartId> = line
            .windows(2)
            .map(|w| {
                let segs = flex::join(w[0], w[1].reversed(), flex::Ease::Normal, 330.0).expect("a gentle curve");
                let (def, place) = flex::flex_part("HO", &segs, w[0].reversed(), w[1]);
                l.add_part(&Arc::new(def), place)
            })
            .collect();
        self.rev += 1;
        self.fit_pending = true;
        if turnout {
            let segs = self.layout.world_segments(self.layout.part(ids[1]).unwrap());
            self.start_turnout(ids[1], segs[segs.len() / 3].start_point());
        } else {
            self.start_bend(ids[1]);
        }
        self.mark_saved();
    }

    /// A main line with a passing loop and a siding, around a mountain line that climbs over itself.
    pub(super) fn demo_mountain(&mut self) {
        self.apply_template(Template::Oval);
        let parts = self.catalog_parts();
        let find = |k: &str| parts.iter().find(|p| p.article.ends_with(k)).cloned();
        let (Some(left), Some(right), Some(bumper)) = (find("611"), find("612"), find("977")) else { return };
        let l = &mut self.layout;
        l.clear();
        l.name = lang::tr!("Ligne de montagne", "Mountain line", "Bergstrecke").into();
        l.table = model::Table::rect(3200.0, 1600.0);
        let pose = |x: f64, y: f64, deg: f64| Pose::new(Vec2::new(x, y), deg.to_radians());
        // flexible track from one place to another, both in the direction of travel
        let lay = |l: &mut model::Layout, from: Pose, to: Pose| -> PartId {
            let segs = flex::join(from, to.reversed(), flex::Ease::Normal, 330.0).expect("a gentle curve");
            let (def, place) = flex::flex_part("HO", &segs, from.reversed(), to);
            l.add_part(&Arc::new(def), place)
        };
        let end = |l: &model::Layout, id: PartId, k: usize| l.world_end(id, k).unwrap();

        // the main line: station at the front, then all the way round
        let t1 = l.attach_part(&left, 0, pose(600.0, 150.0, 0.0));
        let t2 = l.attach_part(&right, 0, pose(2600.0, 150.0, 180.0));
        let (a, b) = (end(l, t1, 1), end(l, t2, 1));
        let mut main = vec![t1, lay(l, a, b.reversed()), t2];
        let round = [
            pose(2600.0, 150.0, 0.0),
            pose(3040.0, 640.0, 90.0),
            pose(3040.0, 960.0, 90.0),
            pose(2560.0, 1450.0, 180.0),
            pose(1900.0, 1390.0, 180.0),
            pose(1300.0, 1450.0, 180.0),
            pose(640.0, 1450.0, 180.0),
            pose(160.0, 960.0, 270.0),
            pose(160.0, 640.0, 270.0),
            pose(600.0, 150.0, 0.0),
        ];
        main.extend(round.windows(2).map(|w| lay(l, w[0], w[1])));
        // the loop track, and a siding from it
        let from = end(l, t1, 2);
        lay(l, from, pose(1010.0, 232.0, 0.0));
        let t3 = l.attach_part(&left, 0, pose(1010.0, 232.0, 0.0));
        let from = end(l, t3, 1);
        lay(l, from, pose(2190.0, 232.0, 0.0));
        let to = end(l, t2, 2).reversed();
        lay(l, pose(2190.0, 232.0, 0.0), to);
        let from = end(l, t3, 2);
        lay(l, from, pose(1420.0, 314.0, 0.0));
        lay(l, pose(1420.0, 314.0, 0.0), pose(1960.0, 314.0, 0.0));
        l.attach_part(&bumper, 0, pose(1960.0, 314.0, 0.0));

        // the mountain line: a figure of eight, over itself in the middle
        let middle = Vec2::new(1600.0, 830.0);
        let along = |deg: f64, d: f64| Pose::new(middle + Vec2::from_angle(deg.to_radians()) * d, deg.to_radians());
        let eight = [
            along(-32.0, -170.0),
            along(-32.0, 170.0),
            pose(2350.0, 425.0, 0.0),
            pose(2775.0, 830.0, 90.0),
            pose(2350.0, 1235.0, 180.0),
            along(212.0, -170.0),
            along(212.0, 170.0),
            pose(850.0, 425.0, 180.0),
            pose(425.0, 830.0, 90.0),
            pose(850.0, 1235.0, 0.0),
            along(-32.0, -170.0),
        ];
        let hill: Vec<PartId> = eight.windows(2).map(|w| lay(l, w[0], w[1])).collect();
        for (k, h) in [(0, 0.0), (1, 0.0), (5, 80.0), (6, 80.0)] {
            l.set_height(hill[k], 0, h, None);
        }
        l.set_structure(&[hill[4], hill[5], hill[6]], Structure::Bridge);
        l.set_structure(&[main[3], main[4], main[9]], Structure::Tunnel);

        let rect = |x, y, w, h, angle, preset, label: &str| Shape::Rect {
            center: Vec2::new(x, y),
            w,
            h,
            angle,
            preset,
            label: label.into(),
        };
        let zone = |pts: &[(f64, f64)], preset| Shape::Polygon {
            pts: pts.iter().map(|&(x, y)| Vec2::new(x, y)).collect(),
            preset,
            label: String::new(),
        };
        let house = Preset::Building;
        for s in [
            rect(1690.0, 358.0, 620.0, 34.0, 0.0, Preset::Platform, ""),
            rect(1690.0, 430.0, 340.0, 86.0, 0.0, house, lang::tr!("Gare", "Station", "Bahnhof")),
            zone(
                &[
                    (2130., 720.),
                    (2260., 650.),
                    (2460., 670.),
                    (2570., 790.),
                    (2500., 960.),
                    (2300., 1010.),
                    (2150., 880.),
                ],
                Preset::Water,
            ),
            rect(740.0, 700.0, 110.0, 90.0, 0.2, house, ""),
            rect(900.0, 680.0, 130.0, 80.0, 0.0, house, ""),
            rect(1060.0, 760.0, 90.0, 110.0, -0.1, house, ""),
            rect(720.0, 880.0, 100.0, 100.0, 0.0, house, ""),
            rect(880.0, 920.0, 140.0, 85.0, 0.1, house, ""),
            zone(&[(1480., 1130.), (1600., 1070.), (1730., 1120.), (1700., 1240.), (1540., 1260.)], Preset::Rock),
            zone(&[(60., 60.), (330., 60.), (240., 170.), (70., 320.)], Preset::Grass),
        ] {
            l.add_decor(s, 0);
        }
        l.control.motor_mut(t1);
        l.control.motor_mut(t2);
        self.rev += 1;
        self.fit_pending = true;
        self.demo_showcase_trains(main[1], hill[2]);
        self.mark_saved();
    }

    fn demo_showcase_trains(&mut self, express_at: PartId, goods_at: PartId) {
        self.set_mode(Mode::Operate);
        let net = self.network().clone();
        let car =
            |kind, length, color| Vehicle { kind, name: String::new(), length, color: Some(color), turned: false };
        let coach = [178, 34, 52];
        let express = vec![
            car(VehicleKind::Loco, 200.0, coach),
            car(VehicleKind::Coach, 190.0, [232, 226, 212]),
            car(VehicleKind::Coach, 190.0, [232, 226, 212]),
            car(VehicleKind::Coach, 190.0, coach),
        ];
        let goods = vec![
            car(VehicleKind::Loco, 170.0, [28, 92, 74]),
            car(VehicleKind::Wagon, 120.0, [122, 84, 58]),
            car(VehicleKind::Wagon, 120.0, [70, 80, 96]),
            car(VehicleKind::Wagon, 120.0, [122, 84, 58]),
        ];
        let runs = [
            (express_at, express, lang::tr!("Express", "Express", "Schnellzug"), 95.0),
            (goods_at, goods, lang::tr!("Marchandises", "Goods", "Güterzug"), 55.0),
        ];
        for (id, consist, name, kmh) in runs {
            let at = self.layout.world_segments(self.layout.part(id).unwrap())[0].point_at(5.0);
            let Ok(train) = self.run.sim.place_consist(&net, at, consist) else { continue };
            let t = self.run.sim.train_mut(train).unwrap();
            if !t.trail[0].forward {
                t.reverse(&net);
            }
            t.name = name.into();
            t.set_speed = t.mm_s(kmh);
            if name == lang::tr!("Express", "Express", "Schnellzug") {
                t.color = coach;
                self.run.selected = Some(train);
            }
        }
        for _ in 0..200 {
            self.run.sim.step(&net, &self.layout.signals, 0.02);
        }
        self.run.playing = true;
    }

    /// `film:<kind>:<frames>:<directory>`
    pub(super) fn start_film(&mut self, spec: &str) {
        let mut f = spec.splitn(3, ':');
        let (Some(kind), Some(frames), Some(dir)) = (f.next(), f.next().and_then(|n| n.parse().ok()), f.next()) else {
            return;
        };
        self.film =
            Some(Film { kind: kind.into(), frames, dir: dir.into(), frame: 0, asked: false, slot: Default::default() });
    }

    /// Move the scene to the next picture once the last one has arrived. Quits at the end.
    pub(super) fn film_step(&mut self, ctx: &egui::Context) {
        let Some(film) = &mut self.film else { return };
        ctx.request_repaint();
        // the first passes settle the layout of the window
        if ctx.cumulative_pass_nr() < 12 {
            return;
        }
        if film.frame == 0 && !film.asked && film.kind == "orbit" {
            self.view3d.zoom(1.22);
        }
        if !film.asked {
            film.asked = true;
            let slot = film.slot.clone();
            let done = egui::ScreenshotCallback::new(move |image| *slot.lock().unwrap() = Some(image));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(done));
            return;
        }
        let Some(image) = film.slot.lock().unwrap().take() else { return };
        let image = if film.kind == "orbit" {
            image.region(&self.cam.viewport, Some(ctx.pixels_per_point()))
        } else {
            (*image).clone()
        };
        let [w, h] = image.resolution();
        let path = film.dir.join(format!("{:04}.png", film.frame));
        if let Err(e) = image::save_buffer(path, image.as_raw(), w as u32, h as u32, image::ColorType::Rgba8) {
            eprintln!("railplan: {e}");
        }
        film.asked = false;
        film.frame += 1;
        let (frame, kind) = (film.frame, film.kind.clone());
        if frame >= film.frames {
            self.film = None;
            self.saving.quit_ok = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        match kind.as_str() {
            // piece by piece, as with the keyboard
            "build" if frame % 3 == 0 => {
                if let Some(k) = "SSSSCCCCCCSSSSCCCCCC".chars().nth(frame / 3 - 1)
                    && let Some(d) = self.quick_part(k)
                {
                    self.place_part(d);
                    self.fit_pending = false;
                }
            }
            "orbit" => {
                self.view3d.turn(0.006);
                self.film_trains();
            }
            "run" => self.film_trains(),
            _ => {}
        }
    }

    fn film_trains(&mut self) {
        let net = self.network().clone();
        for _ in 0..4 {
            self.run.sim.step(&net, &self.layout.signals, FILM_STEP / 4.0);
        }
    }

    /// Where the pointer is irrelevant and time is counted in pictures, not in seconds.
    pub(super) fn filming(&self) -> bool {
        self.film.is_some()
    }

    /// A film of the 3D view alone, without the buttons over it.
    pub(super) fn bare_view(&self) -> bool {
        self.film.as_ref().is_some_and(|f| f.kind == "orbit")
    }
}
