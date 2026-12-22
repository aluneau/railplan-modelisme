use super::*;
use crate::templates::{Template, build};
use catalog::Catalog;
use std::path::PathBuf;

fn trix() -> Catalog {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
    Catalog::load(&p).unwrap()
}

fn lookup(cat: &Catalog) -> impl Fn(&str) -> Option<Arc<PartDef>> + '_ {
    move |k| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new)
}

#[test]
fn every_template_is_a_closed_circuit_on_a_180x90_table() {
    let cat = trix();
    for t in Template::ALL {
        let mut l = Layout::default();
        build(&mut l, t, lookup(&cat)).unwrap();
        let a = l.analyze();
        assert!(a.gaps.is_empty(), "{t:?}: gaps {:?}", a.gaps);
        assert!(a.off_table.is_empty(), "{t:?}: off table, bounds {:?}", a.bounds);
        // only the siding's bumper may be "open"? No: a bumper has one end, which is joined.
        assert!(a.is_closed(), "{t:?}: open ends {:?}", a.open);
    }
}

#[test]
fn oval_bill_of_materials() {
    let cat = trix();
    let mut l = Layout::default();
    build(&mut l, Template::Oval, lookup(&cat)).unwrap();
    let a = l.analyze();
    let count = |art: &str| a.bom.iter().find(|b| b.article == art).map_or(0, |b| b.count);
    assert_eq!(count("62188"), 8);
    assert_eq!(count("62130"), 12);
    assert_eq!(a.part_count(), 20);
    assert_eq!(a.joints.len(), 20);
}

#[test]
fn passing_loop_uses_two_turnouts() {
    let cat = trix();
    let mut l = Layout::default();
    build(&mut l, Template::OvalWithPassingLoop, lookup(&cat)).unwrap();
    let a = l.analyze();
    let count = |art: &str| a.bom.iter().find(|b| b.article == art).map_or(0, |b| b.count);
    assert_eq!(count("62611"), 1);
    assert_eq!(count("62612"), 1);
    assert_eq!(count("62224"), 2);
}

#[test]
fn json_roundtrip_is_lossless() {
    let cat = trix();
    let mut l = Layout::default();
    build(&mut l, Template::OvalWithSiding, lookup(&cat)).unwrap();
    let back = Layout::from_json(&l.to_json()).unwrap();
    assert_eq!(back, l);
    // new ids continue after the loaded ones
    let mut back = back;
    let id = back.add_part(&Arc::new(cat.parts[0].clone()), Pose::IDENTITY);
    assert!(l.parts.iter().all(|p| p.id < id));
}

#[test]
fn removing_a_piece_opens_two_ends_and_snapping_closes_them() {
    let cat = trix();
    let mut l = Layout::default();
    build(&mut l, Template::Oval, lookup(&cat)).unwrap();
    let victim = l.parts[2].clone();
    l.remove(&[victim.id]);
    assert_eq!(l.analyze().open.len(), 2);

    // put it back slightly off, then snap
    let def = Arc::new(cat.parts.iter().find(|p| p.id == victim.def).unwrap().clone());
    let mut t = victim.transform;
    t.pos = t.pos + Vec2::new(6.0, -4.0);
    t.heading += 0.05;
    let id = l.add_part(&def, t);
    assert!(!l.analyze().is_closed());
    assert!(l.snap(&[id], 20.0, 0.3));
    assert!(l.analyze().is_closed());
}

#[test]
fn snapping_ignores_far_ends() {
    let cat = trix();
    let def = Arc::new(cat.parts.iter().find(|p| p.article == "62188").unwrap().clone());
    let mut l = Layout::default();
    let a = l.add_part(&def, Pose::IDENTITY);
    let b = l.add_part(&def, Pose::new(Vec2::new(500.0, 0.0), 0.0));
    assert!(!l.snap(&[b], 20.0, 0.3));
    assert!(l.part(a).is_some());
}

#[test]
fn reattach_cycles_which_end_connects() {
    let cat = trix();
    let curve = Arc::new(cat.parts.iter().find(|p| p.article == "62130").unwrap().clone());
    let mut l = Layout::default();
    let target = Pose::new(Vec2::ZERO, 0.0);
    let id = l.attach_part(&curve, 0, target);
    let left_y = l.world_end(id, 1).unwrap().pos.y;
    l.reattach(id, 1, target);
    let right_y = l.world_end(id, 0).unwrap().pos.y;
    assert!(left_y > 40.0 && right_y < -40.0, "{left_y} {right_y}");
}

#[test]
fn undo_redo() {
    let cat = trix();
    let def = Arc::new(cat.parts[0].clone());
    let mut l = Layout::default();
    let mut h = History::default();
    h.record(&l);
    l.add_part(&def, Pose::IDENTITY);
    assert_eq!(l.parts.len(), 1);
    assert!(h.undo(&mut l));
    assert!(l.parts.is_empty());
    assert!(h.redo(&mut l));
    assert_eq!(l.parts.len(), 1);
    assert!(!h.redo(&mut l));
}

#[test]
fn pick_finds_nearest_part() {
    let cat = trix();
    let mut l = Layout::default();
    build(&mut l, Template::Oval, lookup(&cat)).unwrap();
    let p = &l.parts[0];
    let mid = l.world_segments(p)[0].point_at(50.0);
    assert_eq!(l.pick(mid + Vec2::new(0.0, 3.0), 10.0), Some(p.id));
    assert_eq!(l.pick(Vec2::new(-5000.0, 0.0), 10.0), None);
}

/// Parts made with the designer give trains the expected ways through, and
/// join like catalogue parts.
#[test]
fn designed_parts_have_the_expected_paths() {
    use catalog::custom::{Design, ShapeKind};
    use std::collections::HashSet;
    for (kind, ways) in [
        (ShapeKind::Straight, 1),
        (ShapeKind::Curve, 1),
        (ShapeKind::TurnoutLeft, 2),
        (ShapeKind::TurnoutRight, 2),
        (ShapeKind::Wye, 2),
        (ShapeKind::ThreeWay, 3),
        (ShapeKind::CurvedLeft, 2),
        (ShapeKind::CurvedRight, 2),
        (ShapeKind::Crossing, 2),
        (ShapeKind::DoubleSlip, 4),
        (ShapeKind::Bumper, 1),
    ] {
        let def = Arc::new(Design::new(kind, "HO").build().unwrap());
        let paths = network::paths_of(&def);
        assert_eq!(paths.len(), ways, "{kind:?}: {paths:?}");
        let routes: HashSet<usize> = paths.iter().map(|p| p.route).collect();
        assert_eq!(routes.len(), def.routes.len(), "{kind:?}: every position has a way");
        // a straight attached at every end joins it without a gap
        let straight = Arc::new(Design::new(ShapeKind::Straight, "HO").build().unwrap());
        let mut l = Layout::default();
        let id = l.add_part(&def, geom::Pose::IDENTITY);
        for e in 0..def.ends.len() {
            let at = l.world_end(id, e).unwrap();
            l.attach_part(&straight, 0, at);
        }
        let a = l.analyze();
        assert_eq!(a.joints.len(), def.ends.len(), "{kind:?}");
        assert!(a.gaps.is_empty(), "{kind:?}");
    }
}

#[test]
fn old_files_with_a_rectangle_table_still_open() {
    let cat = trix();
    let mut l = Layout::default();
    build(&mut l, Template::Oval, lookup(&cat)).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&l.to_json()).unwrap();
    v["table"] = serde_json::json!({"width": 2000.0, "depth": 1000.0});
    let back = Layout::from_json(&v.to_string()).unwrap();
    assert_eq!(back.table, table::Table::rect(2000.0, 1000.0));
    assert_eq!(back.parts.len(), l.parts.len());
}

#[test]
fn off_table_uses_the_union_of_boards() {
    let cat = trix();
    let mut l = Layout::default();
    build(&mut l, Template::Oval, lookup(&cat)).unwrap();
    assert!(l.analyze().off_table.is_empty());
    // cut the table in two halves side by side: still all on the table
    let b = l.table.boards[0].clone();
    let mut left = b.clone();
    left.width = 900.0;
    let mut right = b.clone();
    right.pos.x = 900.0;
    right.width = 900.0;
    l.table.boards = vec![left, right.clone()];
    assert!(l.analyze().off_table.is_empty());
    // move the right half away: the parts crossing the gap are off the table
    l.table.boards[1].pos.x += 50.0;
    let off = l.analyze().off_table;
    assert!(!off.is_empty() && off.len() < l.parts.len(), "{off:?}");
}

#[test]
fn centring_uses_the_largest_board() {
    let cat = trix();
    let table = table::Table::from_shape(table::Shape {
        kind: table::ShapeKind::L,
        width: 3000.0,
        depth: 2000.0,
        shelf: 1000.0,
        count: 0,
    });
    let mut l = Layout { table, ..Default::default() };
    build(&mut l, Template::Oval, lookup(&cat)).unwrap();
    let c = l.bounds().center();
    assert!(c.distance(Vec2::new(1500.0, 500.0)) < 1.0, "{c:?}");
}
