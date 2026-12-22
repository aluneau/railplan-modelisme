//! Turntables and traversers in the layout, the network and the simulation.

use crate::network::Network;
use crate::sim::{Sim, Status};
use crate::{EndRef, Layout, PartId};
use catalog::{Catalog, Mover, PartDef};
use geom::{Pose, Vec2};
use std::path::PathBuf;
use std::sync::Arc;

fn straight() -> Arc<PartDef> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
    let cat = Catalog::load(&p).unwrap();
    Arc::new(cat.parts.iter().find(|p| p.article == "62188").unwrap().clone())
}

/// A turntable at the origin with exits east (0°), at 30° and west (180°), a
/// straight on each, and the turntable's id.
fn yard() -> (Layout, PartId) {
    let tt = Arc::new(Mover::Turntable { diameter: 314.0, exits: vec![0.0, 30.0, 180.0] }.to_def("HO"));
    let mut l = Layout::default();
    let id = l.add_part(&tt, Pose::IDENTITY);
    let s = straight();
    for e in 0..3 {
        let target = l.world_end(id, e).unwrap();
        l.attach_part(&s, 0, target);
    }
    (l, id)
}

fn net(l: &Layout) -> Network {
    Network::build(l, &l.analyze())
}

fn run(sim: &mut Sim, n: &Network, secs: f64) {
    for _ in 0..(secs * 50.0) as usize {
        sim.step(n, &[], 0.02);
    }
}

#[test]
fn exits_are_track_ends_that_join() {
    let (l, id) = yard();
    let a = l.analyze();
    assert_eq!(a.joints.len(), 3);
    assert!(a.joints.iter().all(|(x, y, _)| x.part == id || y.part == id));
    // parts list: one turntable, three straights
    let tt = a.bom.iter().find(|b| b.system == catalog::TURNTABLE_SYSTEM).unwrap();
    assert_eq!(tt.count, 1);
    assert!(tt.description.starts_with("Plaque tournante"));
    // the pit is part of the footprint, and a click inside it picks the turntable
    assert!(l.part_bounds(l.part(id).unwrap()).min.y < -150.0);
    assert_eq!(l.pick(Vec2::new(-20.0, -100.0), 5.0), Some(id));
    assert_eq!(l.world_track(l.part(id).unwrap()).len(), 1);
}

#[test]
fn one_path_per_bridge_position_and_trains_only_enter_where_it_points() {
    let (l, id) = yard();
    let n = net(&l);
    let node = &n.nodes[&id];
    assert!(node.bridge);
    assert_eq!(node.positions, 2);
    assert_eq!(node.paths.len(), 2);
    // position 0 joins east and west; position 1 ends in the pit
    assert_eq!((node.paths[0].from, node.paths[0].to), (2, Some(0)));
    assert_eq!((node.paths[1].from, node.paths[1].to), (1, None));
    assert!((node.paths[0].length - 314.0).abs() < 1e-9);
    let east = EndRef { part: id, end: 0 };
    let at30 = EndRef { part: id, end: 1 };
    let pos = |r: usize| move |_: PartId| r;
    let (step, thrown) = n.enter(east, &pos(0)).unwrap();
    assert_eq!((step.path, step.forward, thrown), (0, false, None));
    assert!(n.enter(at30, &pos(0)).is_none(), "the bridge is not there: the track ends at the pit");
    assert!(n.enter(east, &pos(1)).is_none());
    assert_eq!(n.enter(at30, &pos(1)).unwrap().0.path, 1);
}

/// Put a short train (a locomotive) at `at`, heading `toward`.
fn loco(sim: &mut Sim, n: &Network, at: Vec2, toward: Vec2) -> u32 {
    let id = sim.place(n, at, 0).unwrap();
    let t = sim.train_mut(id).unwrap();
    if t.point_behind(n, 0.0).unwrap().1.dot(toward) < 0.0 {
        t.reverse(n);
    }
    id
}

#[test]
fn trains_cross_the_bridge_when_it_is_lined_up_and_stop_at_the_pit_otherwise() {
    let (l, id) = yard();
    let n = net(&l);
    let west = Vec2::new(-1.0, 0.0);
    for (position, crosses) in [(0, true), (1, false)] {
        let mut sim = Sim::default();
        let t = loco(&mut sim, &n, Vec2::new(157.0 + 186.0, 0.0), west);
        assert_eq!(sim.trains[0].trail.len(), 1, "wholly on the straight");
        sim.positions.insert(id, position);
        sim.train_mut(t).unwrap().set_speed = 150.0;
        run(&mut sim, &n, 20.0);
        let t = &sim.trains[0];
        assert_eq!(t.status, Status::AtBuffer);
        let head = t.point_behind(&n, 0.0).unwrap().0;
        if crosses {
            assert!(head.x < -157.0 - 150.0, "went right across to the far straight: {head:?}");
        } else {
            assert!(head.x > 157.0 && head.x < 165.0, "stopped at the edge of the pit: {head:?}");
        }
    }
}

#[test]
fn the_bridge_turns_with_a_train_on_it_and_refuses_with_one_half_on() {
    let (l, id) = yard();
    let n = net(&l);
    let mut sim = Sim::default();
    // a locomotive wholly on the bridge, heading east
    let t = loco(&mut sim, &n, Vec2::new(60.0, 0.0), Vec2::new(1.0, 0.0));
    assert_eq!(sim.trains[0].trail.len(), 1);
    let before = sim.trains[0].point_behind(&n, 0.0).unwrap().0;
    let m = sim.throw(&n, id);
    assert_eq!(m, Ok(1));
    assert_eq!(sim.position(id), 1);
    let tr = sim.train_mut(t).unwrap();
    let (head, dir) = tr.point_behind(&n, 0.0).unwrap();
    let want = before.rotate(30f64.to_radians());
    assert!(head.distance(want) < 1e-6, "{head:?} vs {want:?}");
    assert!(dir.dot(Vec2::from_angle(30f64.to_radians())) > 0.99, "still heading out toward the exit");
    // asking for the exit the bridge already points at: a half turn, the locomotive turns round
    let half = sim.bridge_to_exit(&n, id, 1).unwrap();
    assert!((half.motion.heading.abs() - std::f64::consts::PI).abs() < 1e-9);
    assert_eq!(half.carried, 1);
    let (head2, dir2) = sim.trains[0].point_behind(&n, 0.0).unwrap();
    assert!(head2.distance(-want) < 1e-6);
    assert!(dir2.dot(Vec2::from_angle(30f64.to_radians())) < -0.99);
    // back to the through position, then drive the locomotive half off the bridge
    sim.bridge_to_exit(&n, id, 0).unwrap();
    let mut sim = Sim::default();
    loco(&mut sim, &n, Vec2::new(-150.0, 0.0), Vec2::new(1.0, 0.0));
    assert!(sim.trains[0].trail.len() > 1, "the locomotive sticks out of the pit");
    assert!(sim.throw(&n, id).is_err());
    assert!(sim.bridge_to_exit(&n, id, 1).is_err());
    assert_eq!(sim.position(id), 0);
}

#[test]
fn a_traverser_slides_its_bridge_and_the_train_on_it() {
    let tv = Arc::new(Mover::traverser(250.0, 60.0, 3, true).to_def("HO"));
    let mut l = Layout::default();
    let id = l.add_part(&tv, Pose::new(Vec2::new(500.0, 300.0), 0.0));
    let n = net(&l);
    assert_eq!(n.nodes[&id].positions, 3);
    let mut sim = Sim::default();
    // a short locomotive on the bottom track
    let t = loco(&mut sim, &n, Vec2::new(500.0 + 100.0, 240.0), Vec2::new(1.0, 0.0));
    assert_eq!(sim.position(id), 0);
    let before = sim.trains[0].point_behind(&n, 0.0).unwrap().0;
    let m = sim.move_bridge(&n, id, 2, false).unwrap();
    assert!(m.motion.pos.distance(Vec2::new(0.0, 120.0)) < 1e-9);
    let after = sim.train_mut(t).unwrap().point_behind(&n, 0.0).unwrap().0;
    assert!(after.distance(before + Vec2::new(0.0, 120.0)) < 1e-6, "{after:?}");
    // the train drives off on the new track
    sim.train_mut(t).unwrap().set_speed = 100.0;
    run(&mut sim, &n, 3.0);
    assert_eq!(sim.trains[0].status, Status::AtBuffer, "no track beyond the exit");
    assert!((sim.trains[0].point_behind(&n, 0.0).unwrap().0.y - 360.0).abs() < 1e-6);
}

#[test]
fn a_layout_with_a_turntable_survives_its_file() {
    let (l, id) = yard();
    let back = Layout::from_json(&l.to_json()).unwrap();
    assert_eq!(back, l);
    assert!(back.def_of(back.part(id).unwrap()).mover.is_some());
    // parts saved before turntables existed carry no `mover` and still open
    let plain = straight();
    assert!(!serde_json::to_string(&*plain).unwrap().contains("mover"));
}
