//! End-to-end UI tests: real egui frames, simulated mouse and keyboard.
//! Set `RAILPLAN_SCREENS=<dir>` to also save rendered screenshots.

use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

mod commands;

fn harness() -> Harness<'static, RailApp> {
    let mut h = Harness::builder().with_size(UVec2::new(1400.0, 900.0)).build_eframe(|cc| RailApp::new(cc));
    h.run_steps(3);
    h
}

fn screenshot(h: &mut Harness<'_, RailApp>, name: &str) {
    if let Ok(dir) = std::env::var("RAILPLAN_SCREENS") {
        let img = h.render().expect("render");
        img.save(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("save png");
    }
}

fn press(h: &mut Harness<'_, RailApp>, key: Key) {
    h.key_press(key);
    h.run_steps(2);
}

fn closed_without_gaps(h: &mut Harness<'_, RailApp>) -> bool {
    let a = h.state_mut().analysis().clone();
    a.is_closed() && a.gaps.is_empty()
}

#[test]
fn starts_with_trix_c_catalogue_and_empty_state() {
    let mut h = harness();
    let app = h.state();
    let title = &app.cat.lib.entries[app.cat.idx.unwrap()].title;
    assert_eq!(title, "Trix C-Track HO-Scale");
    h.get_by_label_contains("Commencez votre réseau");
    screenshot(&mut h, "01_empty");
}

#[test]
fn clicking_a_template_builds_a_closed_oval() {
    let mut h = harness();
    h.get_by_label_contains("Ovale simple").click();
    h.run_steps(3);
    assert_eq!(h.state().layout.parts.len(), 20);
    assert!(closed_without_gaps(&mut h));
    screenshot(&mut h, "02_oval");
}

#[test]
fn keyboard_builds_a_full_oval() {
    let mut h = harness();
    for k in "SSSSCCCCCCSSSSCCCCCC".chars() {
        press(&mut h, if k == 'S' { Key::S } else { Key::C });
    }
    assert_eq!(h.state().layout.parts.len(), 20);
    assert!(closed_without_gaps(&mut h), "open: {:?}", h.state_mut().analysis().open);
    assert!(h.state().build.active_end.is_none(), "nothing left to extend");
}

#[test]
fn tab_flips_the_last_curve() {
    let mut h = harness();
    press(&mut h, Key::S);
    press(&mut h, Key::C);
    let app = h.state();
    let e = app.build.active_end.unwrap();
    let left = app.layout.world_end(e.part, e.end).unwrap();
    press(&mut h, Key::Tab);
    let app = h.state();
    let e = app.build.active_end.unwrap();
    let right = app.layout.world_end(e.part, e.end).unwrap();
    let start = app.layout.world_end(app.layout.parts[0].id, 1).unwrap();
    assert!(left.pos.y > start.pos.y + 40.0, "first bends left");
    assert!(right.pos.y < start.pos.y - 40.0, "after Tab it bends right");
    assert_eq!(app.layout.parts.len(), 2);
    assert!(h.state_mut().analysis().gaps.is_empty());
    screenshot(&mut h, "03_tab");
}

#[test]
fn backspace_removes_and_building_resumes_at_the_same_joint() {
    let mut h = harness();
    for _ in 0..3 {
        press(&mut h, Key::S);
    }
    let second = h.state().layout.parts[1].id;
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().layout.parts.len(), 2);
    assert_eq!(h.state().build.active_end.map(|e| e.part), Some(second));
    press(&mut h, Key::C);
    let a = h.state_mut().analysis().clone();
    assert_eq!(a.joints.len(), 2);
    assert!(a.gaps.is_empty());
}

#[test]
fn dragging_a_piece_a_little_snaps_it_back() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    let app = h.state();
    let p = &app.layout.parts[2];
    let mid = app.layout.world_segments(p)[0].point_at(90.0);
    let from = app.cam.to_screen(mid);
    let to = from + UVec2::new(9.0, 7.0);

    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for i in 1..=6 {
        h.hover_at(from + (to - from) * (i as f32 / 6.0));
        h.run_steps(1);
    }
    assert!(!closed_without_gaps(&mut h), "moved while dragging");
    h.drop_at(to);
    h.run_steps(2);
    assert!(closed_without_gaps(&mut h), "snapped back on release");
    assert_eq!(h.state().selection.len(), 1);
}

#[test]
fn dragging_far_leaves_the_piece_loose_and_undo_restores_it() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    let app = h.state();
    let p = &app.layout.parts[2];
    let from = app.cam.to_screen(app.layout.world_segments(p)[0].point_at(90.0));
    let to = from + UVec2::new(0.0, 160.0);
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for i in 1..=8 {
        h.hover_at(from + (to - from) * (i as f32 / 8.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(2);
    assert_eq!(h.state_mut().analysis().open.len(), 4);
    screenshot(&mut h, "04_loose_piece");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert!(closed_without_gaps(&mut h));
}

#[test]
fn search_filters_the_catalogue() {
    let mut h = harness();
    h.state_mut().cat.search = "aiguillage gauche".into();
    h.run_steps(2);
    h.get_by_label_contains("Aiguillage gauche 188,3 mm");
    assert!(h.query_by_label_contains("Droite 188,3 mm").is_none());
}

#[test]
fn screenshots_of_main_states() {
    let mut h = harness();
    h.state_mut().apply_template(Template::OvalWithPassingLoop);
    h.run_steps(3);
    screenshot(&mut h, "05_loop_light");
    h.state_mut().demo("dark");
    theme::apply(&h.ctx.clone(), &h.state().pal);
    h.run_steps(3);
    screenshot(&mut h, "06_loop_dark");
}

#[test]
fn hovering_a_card_previews_it_and_clicking_attaches_it() {
    let mut h = harness();
    press(&mut h, Key::S);
    h.state_mut().cat.kind = Some(PartKind::Curve);
    h.run_steps(2);
    h.get_by_label("62130 Courbe R1=360 mm 30°").hover();
    h.run_steps(2);
    assert_eq!(h.state().cat.hovered.as_ref().map(|d| d.article.as_str()), Some("62130"));
    screenshot(&mut h, "07_ghost_preview");
    h.get_by_label("62130 Courbe R1=360 mm 30°").click();
    h.run_steps(2);
    let a = h.state_mut().analysis().clone();
    assert_eq!(h.state().layout.parts.len(), 2);
    assert_eq!(a.joints.len(), 1);
}

// ---------------------------------------------------------------- functional QA

fn oval(h: &mut Harness<'_, RailApp>) {
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
}

fn canvas_rect(h: &Harness<'_, RailApp>) -> Rect {
    h.state().cam.viewport
}

#[test]
fn shift_drag_box_selects_then_delete_clears() {
    let mut h = harness();
    oval(&mut h);
    let r = canvas_rect(&h);
    let (from, to) = (r.min + UVec2::new(8.0, 8.0), r.max - UVec2::new(8.0, 8.0));
    h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for i in 1..=6 {
        h.hover_at(from + (to - from) * (i as f32 / 6.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(2);
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(h.state().selection.len(), 20, "box covers the whole oval");
    press(&mut h, Key::Delete);
    assert!(h.state().layout.parts.is_empty());
}

#[test]
fn right_click_menu_deletes_the_piece_under_the_pointer() {
    let mut h = harness();
    oval(&mut h);
    let app = h.state();
    let target = app.layout.parts[5].id;
    let pos = app.cam.to_screen(app.layout.world_segments(&app.layout.parts[5])[0].point_at(40.0));
    h.hover_at(pos);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert_eq!(h.state().selection, vec![target]);
    h.get_all_by_label("Supprimer").last().expect("menu entry").click();
    h.run_steps(2);
    assert_eq!(h.state().layout.parts.len(), 19);
    assert!(h.state().layout.part(target).is_none());
}

#[test]
fn r_rotates_selection_by_15_degrees_and_escape_clears() {
    let mut h = harness();
    press(&mut h, Key::S);
    let id = h.state().layout.parts[0].id;
    let before = h.state().layout.parts[0].transform.heading;
    press(&mut h, Key::R);
    let after = h.state().layout.part(id).unwrap().transform.heading;
    assert!((geom::wrap_angle(after - before) - ROTATE_STEP).abs() < 1e-9);
    h.key_press_modifiers(Modifiers::SHIFT, Key::R);
    h.run_steps(2);
    let back = h.state().layout.part(id).unwrap().transform.heading;
    assert!(geom::angle_diff(back, before) < 1e-9);
    press(&mut h, Key::Escape);
    assert!(h.state().selection.is_empty() && h.state().build.active_end.is_none());
}

#[test]
fn pinch_zooms_around_the_pointer_and_scroll_pans() {
    let mut h = harness();
    let r = canvas_rect(&h);
    let anchor = r.center() + UVec2::new(120.0, -60.0);
    h.hover_at(anchor);
    h.run_steps(1);
    let world_before = h.state().cam.to_world(anchor);
    let scale_before = h.state().cam.scale;
    h.event(egui::Event::Zoom(1.5));
    h.run_steps(1);
    let cam = h.state().cam;
    assert!((cam.scale / scale_before - 1.5).abs() < 1e-3, "zoomed: {}", cam.scale / scale_before);
    assert!(cam.to_world(anchor).distance(world_before) < 0.5, "point under cursor stays put");

    let center = h.state().cam.center;
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: UVec2::new(0.0, 80.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(20);
    assert!(h.state().cam.center.y > center.y + 1.0, "scrolled content down = view moved up");
}

#[test]
fn shrinking_the_table_flags_pieces_off_table() {
    let mut h = harness();
    oval(&mut h);
    assert!(h.state_mut().analysis().off_table.is_empty());
    h.state_mut().edit(|l| l.table.boards[0].width = 1000.0);
    h.run_steps(2);
    assert!(!h.state_mut().analysis().off_table.is_empty());
    h.get_by_label_contains("hors de la table");
}

#[test]
fn every_bundled_catalogue_can_be_browsed_and_built_with() {
    let mut h = harness();
    let n = h.state().cat.lib.entries.len();
    assert!(n > 200);
    let mut used = 0;
    for i in 0..n {
        let app = h.state_mut();
        app.cat.idx = Some(i);
        app.cat.kind = None;
        let parts = app.catalog_parts();
        if parts.is_empty() {
            continue;
        }
        app.layout = Layout::default();
        app.rev += 1;
        app.build.active_end = None;
        // one of each kind, chained when possible
        for k in PartKind::ALL {
            if let Some(p) = parts.iter().find(|p| p.kind == k) {
                app.place_part(p.clone());
            }
        }
        for c in ['S', 'C', 'G', 'D'] {
            if let Some(p) = app.quick_part(c) {
                app.place_part(p);
            }
        }
        h.run_steps(1); // draws catalogue thumbnails and the canvas
        used += 1;
    }
    assert!(used > 200, "{used} catalogues exercised");
}

// ---------------------------------------------------------------- operating mode

fn click_canvas(h: &mut Harness<'_, RailApp>, pos: Pos2) {
    h.hover_at(pos);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(1);
}

fn operate(h: &mut Harness<'_, RailApp>, t: Template) {
    h.state_mut().apply_template(t);
    h.run_steps(3);
    h.get_by_label("▶ Exploiter").click();
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Operate);
}

/// Screen point on the first segment of a part.
fn on_part(h: &Harness<'_, RailApp>, id: PartId, along: f64) -> Pos2 {
    let app = h.state();
    let p = app.layout.part(id).unwrap();
    app.cam.to_screen(app.layout.world_segments(p)[0].point_at(along))
}

#[test]
fn place_a_train_set_its_speed_and_run_it() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.get_by_label_contains("Ajouter un train").click();
    h.run_steps(2);
    assert_eq!(h.state().run.tool, Tool::PlaceTrain);
    let id = h.state().layout.parts[3].id;
    let at = on_part(&h, id, 50.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().run.sim.trains.len(), 1, "a train was placed");
    assert_eq!(h.state().run.tool, Tool::Drive);
    // throttle with the keyboard, then start
    for _ in 0..6 {
        press(&mut h, Key::ArrowUp);
    }
    let t = &h.state().run.sim.trains[0];
    assert!((t.kmh(t.set_speed) - 60.0).abs() < 1e-6);
    press(&mut h, Key::Space);
    assert!(h.state().run.playing);
    h.run_steps(120);
    let t = &h.state().run.sim.trains[0];
    assert!(t.odometer > 50.0, "the train moved: {}", t.odometer);
    screenshot(&mut h, "20_operate");
    // R turns it round (the head goes to the other end), ⌫ removes it
    let net = h.state_mut().network().clone();
    let t = &h.state().run.sim.trains[0];
    let (head, len) = (t.point_behind(&net, 0.0).unwrap().0, t.length());
    press(&mut h, Key::R);
    let new_head = h.state().run.sim.trains[0].point_behind(&net, 0.0).unwrap().0;
    assert!(new_head.distance(head) > len * 0.7, "head moved to the other end");
    press(&mut h, Key::Backspace);
    assert!(h.state().run.sim.trains.is_empty());
    // back to building stops the clock
    h.get_by_label("✏ Construire").click();
    h.run_steps(2);
    assert!(!h.state().run.playing);
}

#[test]
fn clicking_a_turnout_throws_it() {
    let mut h = harness();
    operate(&mut h, Template::OvalWithPassingLoop);
    let net = h.state_mut().network().clone();
    let id = *net.nodes.iter().find(|(_, n)| n.positions > 1).unwrap().0;
    assert_eq!(h.state().run.sim.position(id), 0);
    let at = on_part(&h, id, 60.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().run.sim.position(id), 1);
    click_canvas(&mut h, at);
    assert_eq!(h.state().run.sim.position(id), 0);
}

#[test]
fn signals_are_placed_on_the_side_clicked_and_removed_again() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.get_by_label("Poser / retirer des signaux").click();
    h.run_steps(2);
    let a = h.state_mut().analysis().clone();
    let (ea, _, at) = a.joints[4];
    let heading = h.state().layout.world_end(ea.part, ea.end).unwrap().heading;
    // a little way back into part `ea`
    let w = at - Vec2::from_angle(heading) * 12.0;
    let pos = h.state().cam.to_screen(w);
    click_canvas(&mut h, pos);
    let sigs = h.state().layout.signals.clone();
    assert_eq!(sigs.len(), 1);
    assert_eq!((sigs[0].part, sigs[0].end), (ea.part, ea.end));
    assert!(h.state().history.can_undo(), "placing a signal can be undone");
    // click the signal itself to take it away
    let (foot, _) = model::sim::signal_marker(&h.state().layout, &sigs[0]).unwrap();
    let pos = h.state().cam.to_screen(foot);
    click_canvas(&mut h, pos);
    assert!(h.state().layout.signals.is_empty());
}

#[test]
fn signals_can_be_semaphores() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    h.run_steps(3);
    h.get_by_label("Sémaphores").click();
    h.run_steps(3);
    assert_eq!(h.state().layout.signal_look, model::SignalLook::Semaphore);
    h.state_mut().layout.signals[0].closed = true;
    h.run_steps(8);
    screenshot(&mut h, "22_semaphores");
    // kept in the file, and undone like the rest
    let json = serde_json::to_string(&h.state().layout).unwrap();
    let back: model::Layout = serde_json::from_str(&json).unwrap();
    assert_eq!(back.signal_look, model::SignalLook::Semaphore);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().layout.signal_look, model::SignalLook::Light);
}

#[test]
fn trains_stop_at_a_closed_signal() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    h.run_steps(2);
    for s in &mut h.state_mut().layout.signals {
        s.closed = true;
    }
    h.state_mut().run.time_factor = 4.0;
    h.run_steps(900);
    let app = h.state();
    assert!(app.run.sim.trains.iter().all(|t| t.speed == 0.0), "everyone waits at a red signal");
    assert!(app.run.sim.trains.iter().all(|t| t.status == model::sim::Status::AtSignal));
    screenshot(&mut h, "21_closed_signals");
}

// ---------------------------------------------------------------- heights mode

#[test]
fn clicking_a_joint_sets_its_height_and_the_grade_follows() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    h.get_by_label("▲ Altitudes").click();
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Relief);
    let e = h.state_mut().elevations().clone();
    let at = h.state().cam.to_screen(e.pos[5]);
    click_canvas(&mut h, at);
    assert!(h.state().relief.edit.is_some(), "the height editor opened");
    h.get_by_label("10").click(); // quick value: 10 cm
    h.run_steps(3);
    assert_eq!(h.state().layout.heights.len(), 1);
    let e = h.state_mut().elevations().clone();
    assert!((e.top() - 100.0).abs() < 1e-9);
    assert!(e.max_grade() > 0.0);
    // the whole loop climbs to it: it is the only fixed point, so everything is at 10 cm
    assert!(e.height.iter().all(|x| (x - 100.0).abs() < 1e-6));
    // undo puts it back flat
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert!(h.state().layout.heights.is_empty());
    screenshot(&mut h, "30_relief");
}

#[test]
fn clicking_a_track_shows_its_profile() {
    let mut h = harness();
    h.state_mut().demo("oval,relief");
    h.state_mut().relief.profile_start = None;
    h.run_steps(3);
    let id = h.state().layout.parts[3].id;
    let at = on_part(&h, id, 60.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().relief.profile_start.map(|s| s.part), Some(id));
    h.get_by_label_contains("Profil en long");
    h.get_by_label("✕").click();
    h.run_steps(2);
    assert!(h.state().relief.profile_start.is_none());
}

// ---------------------------------------------------------------- flex track

#[test]
fn flex_tool_draws_from_an_end_then_joins_another_end() {
    let mut h = harness();
    // two straights in line with a gap between them
    press(&mut h, Key::S);
    h.run_steps(2);
    let first = h.state().layout.parts[0].id;
    let def = h.state().layout.def_of(&h.state().layout.parts[0]).clone();
    let def = Arc::new(def);
    let far = h.state().layout.world_end(first, 1).unwrap();
    let place = Pose::new(far.pos + Vec2::new(600.0, 150.0), 0.0);
    h.state_mut().edit(|l| l.add_part(&def, place));
    h.state_mut().fit_pending = true;
    h.run_steps(3);
    h.get_by_label("〰 Voie flexible").click();
    h.run_steps(2);
    assert!(h.state().flex.on);
    // it starts from the end being extended (the first straight's far end); clicking an end also picks it
    h.state_mut().flex.from = None;
    let a = h.state().cam.to_screen(far.pos);
    click_canvas(&mut h, a);
    assert_eq!(h.state().flex.from, Some(EndRef { part: first, end: 1 }));
    // free flex to a point ahead, then join the second straight's near end
    let mid = h.state().cam.to_screen(far.pos + Vec2::new(250.0, 20.0));
    click_canvas(&mut h, mid);
    assert_eq!(h.state().layout.parts.len(), 3);
    let second = h.state().layout.parts[1].id;
    let target = h.state().layout.world_end(second, 0).unwrap();
    let b = h.state().cam.to_screen(target.pos);
    click_canvas(&mut h, b);
    assert_eq!(h.state().layout.parts.len(), 4);
    assert!(h.state().flex.from.is_none(), "joining ends the run");
    let a = h.state_mut().analysis().clone();
    assert!(a.gaps.is_empty(), "joined exactly: {:?}", a.gaps);
    assert_eq!(a.joints.len(), 3);
    assert_eq!(a.free_ends().count(), 2);
    screenshot(&mut h, "40_flex");
    // the flex pieces are one line in the parts list
    assert!(a.bom.iter().any(|b| b.is_flex() && b.count == 2));
}

#[test]
fn flex_track_can_be_cut() {
    let mut h = harness();
    h.state_mut().flex.on = true;
    press(&mut h, Key::S);
    let first = h.state().layout.parts[0].id;
    let far = h.state().layout.world_end(first, 1).unwrap();
    h.state_mut().flex.from = Some(EndRef { part: first, end: 1 });
    h.state_mut().flex_click(None, Some(far.pos + Vec2::new(400.0, 0.0)), true);
    let flex_id = h.state().layout.parts[1].id;
    h.state_mut().cut_here(flex_id, far.pos + Vec2::new(150.0, 0.0));
    let a = h.state_mut().analysis().clone();
    assert_eq!(h.state().layout.parts.len(), 3);
    assert_eq!(a.joints.len(), 2);
    assert!((a.track_length - (188.3 + 400.0)).abs() < 0.5, "{}", a.track_length);
}

// ---------------------------------------------------------------- décor mode

fn drag(h: &mut Harness<'_, RailApp>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for i in 1..=8 {
        h.hover_at(from + (to - from) * (i as f32 / 8.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(2);
}

fn decor_mode(h: &mut Harness<'_, RailApp>) {
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    h.get_by_label("■ Décor").click();
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Decor);
}

#[test]
fn draw_a_building_label_it_and_move_it() {
    let mut h = harness();
    decor_mode(&mut h);
    press(&mut h, Key::B);
    assert_eq!(h.state().decor.tool, decor_mode::DecorTool::Rect);
    let (a, b) = {
        let app = h.state();
        (app.cam.to_screen(Vec2::new(800.0, 400.0)), app.cam.to_screen(Vec2::new(1000.0, 500.0)))
    };
    drag(&mut h, a, b);
    let d = h.state().layout.decor.clone();
    assert_eq!(d.len(), 1, "one building drawn");
    let model::decor::Shape::Rect { w, h: depth, preset, .. } = d[0].shape.clone() else { panic!("{:?}", d[0]) };
    assert!((w - 200.0).abs() < 3.0 && (depth - 100.0).abs() < 3.0, "{w} × {depth}");
    assert_eq!(preset, model::decor::Preset::Building);
    assert_eq!(h.state().decor.sel, Some(d[0].id));
    // select tool: drag it 10 cm to the right
    press(&mut h, Key::Escape);
    let (c, e) = {
        let app = h.state();
        (app.cam.to_screen(Vec2::new(900.0, 450.0)), app.cam.to_screen(Vec2::new(1000.0, 450.0)))
    };
    drag(&mut h, c, e);
    let model::decor::Shape::Rect { center, .. } = h.state().layout.decor[0].shape.clone() else { panic!() };
    assert!((center.x - 1000.0).abs() < 3.0, "{center:?}");
    // undo the move, then delete with ⌫
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    let model::decor::Shape::Rect { center, .. } = h.state().layout.decor[0].shape.clone() else { panic!() };
    assert!((center.x - 900.0).abs() < 3.0);
    h.state_mut().decor.sel = Some(h.state().layout.decor[0].id);
    press(&mut h, Key::Backspace);
    assert!(h.state().layout.decor.is_empty());
}

#[test]
fn text_dimension_and_polygon_tools() {
    let mut h = harness();
    decor_mode(&mut h);
    // text: one click, then type in the inspector
    press(&mut h, Key::T);
    let p = h.state().cam.to_screen(Vec2::new(900.0, 450.0));
    click_canvas(&mut h, p);
    assert!(matches!(h.state().layout.decor[0].shape, model::decor::Shape::Text { .. }));
    // dimension between two track ends snaps to them (the text field has the keyboard: use the button)
    h.get_by_label("Cote  ·  K").click();
    h.run_steps(2);
    let a = h.state_mut().analysis().clone();
    let (e1, e2) = (a.joints[0].2, a.joints[5].2);
    let (s1, s2) = (h.state().cam.to_screen(e1 + Vec2::new(1.0, 1.0)), h.state().cam.to_screen(e2));
    click_canvas(&mut h, s1);
    click_canvas(&mut h, s2);
    let model::decor::Shape::Dimension { a: da, b: db } = h.state().layout.decor[1].shape.clone() else { panic!() };
    assert!(da.distance(e1) < 0.6 && db.distance(e2) < 0.6, "snapped to the joints");
    // polygon: three clicks and Enter
    press(&mut h, Key::P);
    for (x, y) in [(300.0, 300.0), (500.0, 300.0), (400.0, 500.0)] {
        let s = h.state().cam.to_screen(Vec2::new(x, y));
        click_canvas(&mut h, s);
    }
    press(&mut h, Key::Enter);
    let n = h.state().layout.decor.len();
    assert_eq!(n, 3);
    assert!(matches!(h.state().layout.decor[2].shape, model::decor::Shape::Polygon { ref pts, .. } if pts.len() == 3));
    screenshot(&mut h, "50_decor");
}

#[test]
fn hidden_layers_hide_track_from_picking() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(2);
    let id = h.state().layout.parts[0].id;
    let at = h.state().layout.world_segments(&h.state().layout.parts[0])[0].point_at(50.0);
    h.state_mut().edit(|l| {
        let top = l.add_layer("Niveau 1");
        l.set_parts_layer(&[id], top);
        l.layers[top].visible = false;
    });
    assert_eq!(h.state().layout.pick(at, 5.0), None);
    assert_eq!(h.state_mut().draw_order().len(), 19, "the hidden piece is not drawn");
}

// ---------------------------------------------------------------- helix, parallel, mirror, tunnels

#[test]
fn helix_is_laid_from_the_active_end_with_its_heights() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(2);
    let last = h.state().layout.parts.last().unwrap().id;
    h.state_mut().edit(|l| l.remove(&[last]));
    h.state_mut().build.active_end = None;
    let e = h.state_mut().analysis().open[0].0;
    h.state_mut().build.active_end = Some(e);
    h.get_by_label("Hélicoïde").click();
    h.run_steps(3);
    h.get_by_label("Poser l'hélicoïde").click();
    h.run_steps(3);
    let app = h.state_mut();
    let id = app.layout.parts.last().unwrap().id;
    assert!(app.forms.helix.is_none(), "the form closes");
    assert!(app.analysis().joints.iter().any(|j| j.0.part == id || j.1.part == id), "joined to the track");
    let top = app.layout.heights.iter().find(|m| m.part == id && m.end == 1).unwrap().height;
    assert!(top > 150.0, "{top}");
}

#[test]
fn parallel_mirror_and_tunnel_are_undoable() {
    let mut h = harness();
    h.state_mut().apply_template(Template::OvalWithPassingLoop);
    h.run_steps(2);
    let app = h.state_mut();
    let n = app.layout.parts.len();
    let id = app.layout.parts[0].id;
    app.lay_parallel(id, 77.5);
    assert_eq!(app.layout.parts.len(), n + 1);
    assert!(app.history.undo(&mut app.layout));
    app.rev += 1;
    assert_eq!(app.layout.parts.len(), n);
    // the whole layout mirrored stays fully joined, also after a crooked turn put straight again
    let joints = app.analysis().joints.len();
    app.selection = app.layout.parts.iter().map(|p| p.id).collect();
    app.rotate_selection(0.2);
    app.straighten_selection(id);
    let heading = app.layout.world_end(id, 0).unwrap().heading;
    assert!((heading / std::f64::consts::FRAC_PI_2).fract().abs() < 1e-6, "{heading}");
    assert_eq!(app.analysis().joints.len(), joints);
    app.mirror_selection();
    assert_eq!(app.analysis().joints.len(), joints);
    let ids = app.selection.clone();
    app.edit(|l| l.set_structure(&ids, model::Structure::Tunnel));
    h.run_steps(2);
    let app = h.state_mut();
    assert!(app.layout.parts.iter().all(|p| p.structure == model::Structure::Tunnel));
    assert!(app.history.undo(&mut app.layout));
    assert!(app.layout.parts.iter().all(|p| p.structure == model::Structure::Ground));
}

/// A fresh "Mes pièces" file for one test, never the user's own.
fn own_parts_file(h: &mut Harness<'_, RailApp>, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("railplan-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join(catalog::custom::FILE_NAME);
    h.state_mut().designer.file = Some(path.clone());
    path
}

#[test]
fn designing_a_straight_saves_it_to_my_parts_and_places_it() {
    let mut h = harness();
    let path = own_parts_file(&mut h, "straight");
    h.get_by_label("+ Créer une pièce…").click();
    h.run_steps(3);
    assert!(h.state().designer.open);
    h.get_by_label("Courbe").click();
    h.run_steps(2);
    h.get_by_label("Droite").click();
    h.run_steps(2);
    assert_eq!(h.state().designer.design.kind, catalog::custom::ShapeKind::Straight);
    h.state_mut().designer.design.length = 250.0;
    h.run_steps(2);
    assert_eq!(h.state().designer.design.suggested_description(), "Droite 250 mm");
    h.get_by_label_contains("Encombrement 250,0 mm");
    screenshot(&mut h, "60_part_designer");
    h.get_by_label("Enregistrer et poser").click();
    h.run_steps(3);

    let app = h.state();
    assert!(!app.designer.open);
    assert_eq!(app.layout.parts.len(), 1);
    let def = app.layout.def_of(&app.layout.parts[0]);
    assert_eq!(def.description, "Droite 250 mm");
    assert!((def.length() - 250.0).abs() < 1e-3);
    assert_eq!(app.cat.lib.entries[app.cat.idx.unwrap()].title, "Mes pièces");
    let cat = catalog::Catalog::load(&path).unwrap();
    assert_eq!(cat.parts.len(), 1);
    assert_eq!(cat.parts[0].id, def.id);
    // it is listed and searchable like any other part
    h.state_mut().cat.search = "250".into();
    h.run_steps(2);
    h.get_by_label(" Droite 250 mm").click();
    h.run_steps(2);
    assert_eq!(h.state().layout.parts.len(), 2);
    assert!(h.state_mut().analysis().gaps.is_empty());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn own_parts_can_be_edited_and_deleted() {
    let mut h = harness();
    let path = own_parts_file(&mut h, "edit");
    h.state_mut().open_part_designer(None);
    h.state_mut().designer.design = catalog::custom::Design::new(catalog::custom::ShapeKind::Curve, "HO");
    h.state_mut().designer.design.article = "R9".into();
    h.state_mut().save_designed_part(true);
    h.run_steps(2);
    let id = h.state().layout.parts[0].def.clone();
    assert_eq!(id, "Mes pièces/R9");

    // edit: the placed copy takes the new radius
    h.state_mut().open_part_designer(Some(&id));
    assert_eq!(h.state().designer.editing.as_deref(), Some(id.as_str()));
    h.state_mut().designer.design.radius = 500.0;
    h.run_steps(2);
    h.get_by_label("Enregistrer les modifications").click();
    h.run_steps(2);
    let app = h.state();
    let r = app.layout.def_of(&app.layout.parts[0]).min_radius().unwrap();
    assert!((r - 500.0).abs() < 1e-3, "{r}");
    assert_eq!(catalog::Catalog::load(&path).unwrap().parts[0].description, "Courbe R=500 mm 30°");

    // delete: the catalogue empties and leaves the list; the plan keeps its copy
    h.state_mut().delete_own_part(&id);
    h.run_steps(2);
    let app = h.state();
    assert!(app.cat.lib.entries.iter().all(|e| e.title != "Mes pièces"));
    assert_eq!(app.cat.lib.entries[app.cat.idx.unwrap()].title, "Trix C-Track HO-Scale");
    assert_eq!(app.layout.parts.len(), 1);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

// ---------------------------------------------------------------- table

#[test]
fn table_shapes_and_board_editing_on_the_plan() {
    let mut h = harness();
    // a ready-made L shape from the inspector
    h.get_by_label("En L").click();
    h.run_steps(3);
    assert_eq!(h.state().layout.table.boards.len(), 2);
    h.get_by_label_contains("2 planches");
    // edit on the plan: add a 120 × 60 board to the right
    let button = "Modifier la table sur le plan";
    h.get_by_label(button).scroll_to_me();
    h.run_steps(3);
    h.get_by_label(button).click();
    h.run_steps(2);
    h.get_by_label("+ Ajouter une planche").click();
    h.run_steps(4);
    let n = h.state().layout.table.boards.len();
    assert_eq!(n, 3);
    let added = h.state().layout.table.boards[2].clone();
    assert_eq!((added.pos.x, added.width, added.depth), (3000.0, 1200.0, 600.0));
    // drag it 50 cm right and a bit up: lands on whole centimetres
    let (from, to) = {
        let app = h.state();
        let c = added.center();
        (app.cam.to_screen(c), app.cam.to_screen(c + Vec2::new(503.0, 7.0)))
    };
    drag(&mut h, from, to);
    let b = h.state().layout.table.boards[2].clone();
    assert!(b.pos.x > 3300.0 && b.pos.x % 10.0 == 0.0 && b.pos.y % 10.0 == 0.0, "{b:?}");
    assert!(h.state().layout.table.shape.is_none(), "hand-edited: no longer a preset");
    // drag it back near the long arm: its left edge snaps onto x = 3000
    let (from, to) = {
        let app = h.state();
        let c = b.center();
        (app.cam.to_screen(c), app.cam.to_screen(c - Vec2::new(b.pos.x - 3000.0 - 4.0, 0.0)))
    };
    drag(&mut h, from, to);
    assert_eq!(h.state().layout.table.boards[2].pos.x, 3000.0);
    // resize from its top-right corner: 20 cm wider
    let b = h.state().layout.table.boards[2].clone();
    let (from, to) = {
        let app = h.state();
        let c = b.corners()[2];
        (app.cam.to_screen(c), app.cam.to_screen(c + Vec2::new(200.0, 0.0)))
    };
    drag(&mut h, from, to);
    let r = h.state().layout.table.boards[2].clone();
    assert_eq!((r.pos, r.width, r.depth), (b.pos, 1400.0, 600.0));
    // the selected board goes away with Backspace; undo brings it back
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().layout.table.boards.len(), 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().layout.table.boards.len(), 3);
    // Escape twice leaves table editing
    press(&mut h, Key::Escape);
    press(&mut h, Key::Escape);
    assert!(!h.state().table_ui.edit);
}

#[test]
fn track_off_the_union_of_boards_is_flagged() {
    let mut h = harness();
    oval(&mut h);
    // split the table in two boards with a 5 cm gap
    h.state_mut().edit(|l| {
        l.table.boards[0].width = 900.0;
        let mut right = l.table.boards[0].clone();
        right.pos.x = 950.0;
        l.table.boards.push(right);
    });
    h.run_steps(2);
    assert!(!h.state_mut().analysis().off_table.is_empty());
    h.get_by_label_contains("hors de la table");
}

// ---------------------------------------------------------------- rolling stock and layout control

#[test]
fn a_train_made_up_from_the_rolling_stock() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_stock();
    h.run_steps(2);
    h.get_by_label_contains("3 véhicules");
    h.get_by_label("+ Poser ce train").click();
    h.run_steps(2);
    assert_eq!(h.state().run.tool, Tool::PlaceTrain);
    let id = h.state().layout.parts[3].id;
    let at = on_part(&h, id, 50.0);
    click_canvas(&mut h, at);
    let app = h.state();
    assert_eq!(app.run.sim.trains.len(), 1);
    let t = &app.run.sim.trains[0];
    assert_eq!(t.name, "BR 218");
    assert_eq!(t.consist.iter().map(|v| v.length).collect::<Vec<_>>(), vec![189.0, 282.0, 282.0]);
    screenshot(&mut h, "30_consist");
    // the quick option is still there
    h.get_by_label("Rapide").click();
    h.run_steps(2);
    h.get_by_label("+ Ajouter un train de").click();
    h.run_steps(2);
    let id = h.state().layout.parts[13].id;
    let at = on_part(&h, id, 50.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().run.sim.trains[1].consist.len(), 4, "a locomotive and 3 coaches");
}

#[test]
fn the_rolling_stock_window_adds_duplicates_and_deletes() {
    let mut h = harness();
    h.state_mut().stock.open = true;
    h.run_steps(2);
    h.get_by_label_contains("Votre collection est vide");
    h.get_by_label("+ Wagon").click();
    h.run_steps(2);
    let app = h.state();
    assert_eq!(app.settings.stock.items.len(), 1);
    assert_eq!(app.stock.selected, Some(app.settings.stock.items[0].id));
    h.get_by_label("Dupliquer").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.stock.items.len(), 2);
    assert_eq!(h.state().settings.stock.items[1].name, "Nouveau wagon (copie)");
    h.get_by_label("Ajouter au train →").click();
    h.run_steps(2);
    assert!(h.state().stock.from_stock);
    assert_eq!(h.state().stock.compose.len(), 1);
    screenshot(&mut h, "31_stock");
    h.get_by_label("Supprimer").click();
    h.run_steps(2);
    h.get_by_label("Confirmer la suppression").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.stock.items.len(), 1);
    assert!(h.state().stock.compose.is_empty(), "the deleted wagon leaves the train");
}

#[test]
fn blocks_show_occupancy_and_sensors_count_passing_trains() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.get_by_label("+ Nouveau canton").click();
    h.run_steps(2);
    assert_eq!(h.state().run.tool, Tool::Blocks);
    let ids: Vec<PartId> = h.state().layout.parts.iter().map(|p| p.id).collect();
    for k in [2, 3, 4] {
        let at = on_part(&h, ids[k], 40.0);
        click_canvas(&mut h, at);
    }
    assert_eq!(h.state().layout.control.blocks[0].parts, vec![ids[2], ids[3], ids[4]]);
    assert!(h.state().history.can_undo());
    press(&mut h, Key::Escape);
    assert_eq!(h.state().run.tool, Tool::Drive);
    h.get_by_label("libre");
    // a sensor on the far side
    h.get_by_label("Poser / retirer des détecteurs").click();
    h.run_steps(2);
    let at = on_part(&h, ids[12], 30.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().layout.control.sensors.len(), 1);
    press(&mut h, Key::Escape);
    // a train in the block
    let at = on_part(&h, ids[3], 60.0);
    {
        let app = h.state_mut();
        let net = app.network().clone();
        let id = app.run.sim.place(&net, app.cam.to_world(at), 1).unwrap();
        let t = app.run.sim.train_mut(id).unwrap();
        t.set_speed = t.mm_s(120.0);
        app.run.playing = true;
        app.run.time_factor = 4.0;
    }
    h.run_steps(2);
    h.get_by_label_contains("occupé");
    let sid = h.state().layout.control.sensors[0].id;
    for _ in 0..60 {
        h.run_steps(20);
        if h.state().ctl.watch.state(sid).count > 0 {
            break;
        }
    }
    let st = h.state().ctl.watch.state(sid);
    assert!(st.count >= 1, "the train passed over the sensor");
    assert_eq!(st.last_train.as_deref(), Some(h.state().run.sim.trains[0].name.as_str()));
    screenshot(&mut h, "32_control");
}

#[test]
fn a_turnout_gets_an_address_from_the_inspector() {
    let mut h = harness();
    h.state_mut().apply_template(Template::OvalWithPassingLoop);
    h.run_steps(2);
    let turnout = {
        let l = &h.state().layout;
        l.parts.iter().find(|p| l.def_of(p).routes.len() > 1).unwrap().id
    };
    h.state_mut().selection = vec![turnout];
    h.run_steps(2);
    h.get_by_label_contains("Adresse").click();
    h.run_steps(2);
    let m = h.state().layout.control.motor(turnout).cloned().unwrap();
    assert_eq!(m.address, 1);
    // and it is listed in operating mode, with the other turnout still to number
    h.get_by_label("▶ Exploiter").click();
    h.run_steps(3);
    h.get_by_label("Numéroter les aiguillages sans adresse").click();
    h.run_steps(2);
    let c = &h.state().layout.control;
    assert_eq!(c.motors.len(), 2);
    assert!(c.duplicate_addresses().is_empty());
}

#[test]
fn the_plan_stays_in_view_between_the_side_panels() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(2);
    h.state_mut().set_mode(Mode::Operate);
    h.run_steps(8);
    let app = h.state();
    let b = app.layout.table.bounds();
    for p in [b.min, b.max] {
        assert!(app.cam.viewport.contains(app.cam.to_screen(p)), "{p:?} is outside {:?}", app.cam.viewport);
    }
    // once moved by hand, the view is left alone
    h.state_mut().cam.pan(UVec2::new(40.0, 0.0));
    h.run_steps(2);
    assert!(h.state().fitted.is_none());
}

#[test]
fn a_turntable_is_built_from_the_form_attached_and_turned() {
    let mut h = harness();
    press(&mut h, Key::S);
    h.get_by_label("↻ Plaque tournante").click();
    h.run_steps(2);
    assert_eq!(h.state().table_form.open, Some(tables::TableKind::Turntable));
    {
        let f = &mut h.state_mut().table_form;
        f.exits = 3;
        f.step = 15.0;
        f.through = true;
    }
    h.run_steps(2);
    // live preview at the active end
    let preview = h.state().cat.hovered.clone().expect("ghost preview");
    assert_eq!(preview.ends.len(), 6);
    assert!(preview.mover.is_some());
    screenshot(&mut h, "40_turntable_form");
    h.get_by_label("Ajouter à l'extrémité active").click();
    h.run_steps(3);
    let app = h.state_mut();
    assert_eq!(app.table_form.open, None, "the form closes once placed");
    let tt = app.layout.parts.iter().find(|p| app.layout.def_of(p).mover.is_some()).unwrap().id;
    let a = app.analysis().clone();
    assert_eq!(a.joints.len(), 1, "joined to the straight");
    assert!(a.gaps.is_empty());
    assert!(a.bom.iter().any(|b| b.system == catalog::TURNTABLE_SYSTEM && b.count == 1));
    // building goes on from one of its exits
    assert_eq!(app.build.active_end.map(|e| e.part), Some(tt));

    h.get_by_label("▶ Exploiter").click();
    h.run_steps(3);
    let net = h.state_mut().network().clone();
    assert!(net.nodes[&tt].bridge);
    assert_eq!(h.state().run.sim.position(tt), 0);
    // click just inside the pit, by the 15° exit
    let app = h.state();
    let p = app.layout.part(tt).unwrap();
    let exit = app.layout.def_of(p).ends[1];
    let at = app.cam.to_screen(p.transform.apply(exit.pos - geom::Vec2::from_angle(exit.heading) * 25.0));
    click_canvas(&mut h, at);
    let want = net.nodes[&tt].paths.iter().find(|q| q.has_end(1)).unwrap().route;
    assert_eq!(h.state().run.sim.position(tt), want);
    assert!(!h.state().run.bridge_anim.is_empty(), "the bridge turns, animated");
    h.run_steps(5);
    screenshot(&mut h, "41_turntable_turning");
    // the centre: on to the next position
    let c = h.state().cam.to_screen(p_center(&h, tt));
    click_canvas(&mut h, c);
    assert_eq!(h.state().run.sim.position(tt), (want + 1) % net.nodes[&tt].positions);
}

fn p_center(h: &Harness<'_, RailApp>, id: PartId) -> geom::Vec2 {
    h.state().layout.part(id).unwrap().transform.pos
}

// ---------------------------------------------------------------- 3D view

/// Where a point of the layout shows in the 3D view.
fn in_3d(h: &Harness<'_, RailApp>, w: Vec2, z: f64) -> Pos2 {
    let app = h.state();
    app.view3d.shot().project(crate::scene3d::V3::on(w, z), app.cam.viewport).expect("in view").0
}

#[test]
fn m_switches_to_3d_and_the_whole_layout_is_in_view() {
    let mut h = harness();
    oval(&mut h);
    press(&mut h, Key::M);
    assert!(h.state().view3d.on);
    let r = canvas_rect(&h);
    let b = h.state().layout.table.bounds();
    for c in [b.min, b.max, Vec2::new(b.min.x, b.max.y), Vec2::new(b.max.x, b.min.y)] {
        assert!(r.contains(in_3d(&h, c, 0.0)), "a corner of the table is cut off");
    }
    // dragging turns, F frames everything again
    let before = in_3d(&h, b.min, 0.0);
    h.drag_at(r.center());
    h.run_steps(1);
    h.hover_at(r.center() + UVec2::new(150.0, 40.0));
    h.run_steps(1);
    h.drop_at(r.center() + UVec2::new(150.0, 40.0));
    h.run_steps(2);
    assert!(in_3d(&h, b.min, 0.0).distance(before) > 20.0, "the view turned");
    press(&mut h, Key::F);
    assert!(in_3d(&h, b.min, 0.0).distance(before) < 1.0, "F shows everything again");
    // a drawing tool needs the plan
    press(&mut h, Key::V);
    assert!(!h.state().view3d.on, "the flex tool goes back to the plan");
}

#[test]
fn clicking_in_3d_selects_a_piece_and_throws_a_turnout() {
    let mut h = harness();
    h.state_mut().apply_template(Template::OvalWithPassingLoop);
    h.run_steps(2);
    press(&mut h, Key::M);
    let net = h.state_mut().network().clone();
    let id = *net.nodes.iter().find(|(_, n)| n.positions > 1).unwrap().0;
    let w = net.nodes[&id].point_at(0, true, 60.0).0;
    let at = in_3d(&h, w, 0.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().selection, vec![id]);
    operate(&mut h, Template::OvalWithPassingLoop);
    assert!(h.state().view3d.on, "changing mode keeps the 3D view");
    let net = h.state_mut().network().clone();
    let id = *net.nodes.iter().find(|(_, n)| n.positions > 1).unwrap().0;
    let at = in_3d(&h, net.nodes[&id].point_at(0, true, 60.0).0, 0.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().run.sim.position(id), 1);
}

#[test]
fn the_camera_rides_with_a_train() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    press(&mut h, Key::M);
    h.get_by_label("Suivre le train").click();
    h.run_steps(60);
    let head = |h: &mut Harness<'_, RailApp>| {
        let net = h.state_mut().network().clone();
        let app = h.state();
        let t = app.run.sim.trains.iter().find(|t| Some(t.id) == app.run.selected).unwrap_or(&app.run.sim.trains[0]);
        t.point_behind(&net, 0.0).unwrap().0
    };
    let p = head(&mut h);
    let centre = canvas_rect(&h).center();
    assert!(in_3d(&h, p, 20.0).distance(centre) < 260.0, "the train stays in the middle");
    h.get_by_label("En cabine").click();
    h.run_steps(10);
    let p = head(&mut h);
    let eye = h.state().view3d.shot().eye;
    assert!(eye.xy().distance(p) < 60.0 && eye.z > 20.0, "the eye is in the cab: {eye:?}");
    // the train is taken away: back to the free view
    h.state_mut().run.sim.trains.clear();
    h.run_steps(2);
    assert_eq!(h.state().view3d.view, view3d::View::Free);
}

// ---------------------------------------------------------------- electricity

#[test]
fn electricity_is_optional_and_analog_drives_the_whole_circuit() {
    use model::power::System;
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    h.run_steps(2);
    assert!(h.query_by_label("Schémas de câblage…").is_none(), "nothing electrical until asked for");
    h.get_by_label("Analogique").click();
    h.run_steps(30);
    assert_eq!(h.state().layout.power.system, System::Analog);
    assert!(h.state().run.sim.trains.iter().all(|t| !t.powered), "no voltage yet");
    h.get_by_label_contains("Un seul circuit");
    let z = h.state().elec.wiring.zones[0].id;
    for v in [9.0, -9.0] {
        h.state_mut().elec.power.volts.insert(z, v);
        h.state_mut().run.playing = true;
        h.run_steps(400);
        assert!(h.state().run.sim.trains.iter().any(|t| t.speed > 10.0), "running at {v} V");
        let app = h.state();
        assert!(
            app.run
                .sim
                .trains
                .iter()
                .filter(|t| t.speed > 10.0)
                .all(|t| { f64::from(app.elec.wiring.along(t.trail[0])) * v > 0.0 }),
            "all the same way at {v} V"
        );
    }
    h.get_by_label("Sans").click();
    h.run_steps(3);
    assert!(h.state().run.sim.trains.iter().all(|t| t.powered));
}

#[test]
fn a_tripped_circuit_is_reset_from_the_panel() {
    use model::power::System;
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().edit(|l| l.power.system = System::Analog);
    h.run_steps(3);
    let z = h.state().elec.wiring.zones[0].id;
    for button in ["Réarmer", "0"] {
        h.state_mut().elec.power.volts.insert(z, 6.0);
        h.state_mut().elec.power.tripped.insert(z);
        h.run_steps(2);
        h.get_by_label("disjoncté");
        h.get_by_label(button).click();
        h.run_steps(3);
        assert!(h.query_by_label("disjoncté").is_none(), "{button}");
        assert_eq!(h.state().elec.power.volts_of(z), 0.0, "{button}");
    }
}

#[test]
fn dcc_sends_packets_and_diagrams_throw_turnouts() {
    let mut h = harness();
    operate(&mut h, Template::OvalWithPassingLoop);
    h.state_mut().demo_trains();
    h.run_steps(2);
    h.get_by_label("DCC").click();
    h.run_steps(3);
    let net = h.state_mut().network().clone();
    let id = h.state().layout.parts.iter().find(|p| net.nodes[&p.id].positions > 1).unwrap().id;
    h.state_mut().edit(|l| l.control.motor_mut(id).address = 12);
    h.get_by_label("Schémas de câblage…").click();
    h.state_mut().elec.sheet = power_ui::Sheet::Turnout(id);
    h.run_steps(4);
    h.get_by_label("Dévié").click();
    h.run_steps(3);
    assert_eq!(h.state().run.sim.position(id), 1);
    let sent = h.state().elec.power.sent[0].clone();
    assert_eq!(sent.packet, model::dcc::Packet::accessory(12, false).unwrap());
    // emergency stop
    h.state_mut().elec.sheets = false;
    h.run_steps(2);
    h.get_by_label("■ Couper le courant").click();
    h.run_steps(200);
    assert!(h.state().run.sim.trains.iter().all(|t| t.speed == 0.0));
    // the choice is saved with the layout, and an ordinary layout says nothing of it
    let json = serde_json::to_string(&h.state().layout).unwrap();
    assert!(json.contains("Dcc"));
    assert!(!serde_json::to_string(&Layout::default()).unwrap().contains("power"));
}

// ---------------------------------------------------------------- second UX review

#[test]
fn closing_a_modified_layout_asks_and_a_draft_brings_it_back() {
    let mut h = harness();
    // a table or a drawing alone is work too
    h.state_mut().edit(|l| {
        l.table.boards[0].width += 100.0;
        let at = Vec2::new(300.0, 300.0);
        l.add_decor(model::decor::Shape::Text { at, text: "Gare".into(), size: 20.0, angle: 0.0 }, 0)
    });
    assert!(h.state().dirty());
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::N);
    h.run_steps(3);
    assert_eq!(h.state().saving.leaving, Some(Leave::New));
    press(&mut h, Key::S);
    assert!(h.state().layout.parts.is_empty(), "no key reaches the plan behind the question");
    // the other one is the undo button of the top bar
    h.get_all_by_label("Annuler").last().unwrap().click();
    h.run_steps(3);
    assert_eq!(h.state().saving.leaving, None);
    assert!(h.state().dirty());
    let kept = h.state().layout.clone();
    // what the program keeps aside every few seconds, through the real storage format
    #[derive(Default)]
    struct Mem(std::collections::HashMap<String, String>);
    impl eframe::Storage for Mem {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }
    let mut mem = Mem::default();
    let draft = |m: &Mem| eframe::get_value::<Option<Draft>>(m, "draft").flatten();
    eframe::App::save(h.state_mut(), &mut mem);
    let saved = draft(&mem).expect("a draft of unsaved work");
    h.state_mut().leave(&egui::Context::default(), Leave::New);
    h.run_steps(2);
    h.get_by_label("Ne pas enregistrer").click();
    h.run_steps(3);
    assert!(!h.state().dirty() && h.state().layout != kept);
    eframe::App::save(h.state_mut(), &mut mem);
    assert!(draft(&mem).is_none(), "nothing kept once the user let it go");
    h.state_mut().restore_draft(saved);
    assert!(h.state().dirty() && h.state().layout == kept);
}

#[test]
fn editing_a_text_is_one_undo_step() {
    use model::decor::Shape;
    let mut h = harness();
    h.state_mut().set_mode(Mode::Decor);
    let shape = Shape::Text { at: Vec2::new(300.0, 300.0), text: "Texte".into(), size: 20.0, angle: 0.0 };
    let id = h.state_mut().edit(|l| l.add_decor(shape, 0));
    h.state_mut().decor.sel = Some(id);
    h.state_mut().decor.focus_text = true;
    h.run_steps(3);
    for c in ["G", "a", "r", "e"] {
        h.event(egui::Event::Text(c.into()));
        h.run_steps(1);
    }
    let text = |h: &Harness<'_, RailApp>| match &h.state().layout.decor[0].shape {
        Shape::Text { text, .. } => text.clone(),
        _ => unreachable!(),
    };
    assert_eq!(text(&h), "Gare", "typing replaces the placeholder");
    let app = h.state_mut();
    assert!(app.history.undo(&mut app.layout));
    assert_eq!(text(&h), "Texte");
    // drawing on a hidden layer is refused, with the reason
    h.state_mut().edit(|l| l.layers[0].visible = false);
    assert!(!h.state_mut().layer_ready());
}

#[test]
fn windows_keep_keys_from_the_plan() {
    let mut h = harness();
    oval(&mut h);
    let n = h.state().layout.parts.len();
    h.state_mut().stock.open = true;
    h.run_steps(2);
    press(&mut h, Key::S);
    assert_eq!(h.state().layout.parts.len(), n);
    press(&mut h, Key::Escape);
    assert!(!h.state().stock.open);
    press(&mut h, Key::H);
    assert!(h.state().show_help);
    press(&mut h, Key::H);
    assert!(!h.state().show_help);
}

#[test]
fn removed_trains_come_back_and_arrows_turn_the_knob() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    h.run_steps(2);
    let n = h.state().run.sim.trains.len();
    let id = h.state().run.sim.trains[0].id;
    h.state_mut().run.selected = Some(id);
    press(&mut h, Key::Delete);
    assert_eq!(h.state().run.sim.trains.len(), n - 1);
    h.get_by_label("Remettre").click();
    h.run_steps(3);
    assert_eq!(h.state().run.sim.trains.len(), n);
    h.state_mut().edit(|l| l.power.system = model::power::System::Analog);
    h.state_mut().run.playing = true;
    h.run_steps(3);
    h.get_by_label_contains("Montez un régulateur");
    press(&mut h, Key::ArrowUp);
    let z = h.state().elec.wiring.zones[0].id;
    assert_eq!(h.state().elec.power.volts_of(z), 1.0);
}

#[test]
fn key_names_off_the_mac() {
    assert_eq!(key_names("⇧⌘S"), "Ctrl+Maj+S");
    assert_eq!(key_names("⌘Z / ⇧⌘Z"), "Ctrl+Z / Ctrl+Maj+Z");
    assert_eq!(key_names("Pincer / ⌘ molette"), "Pincer / Ctrl + molette");
    assert_eq!(key_names("⇧ + glisser · ⇧R · ⌥ + glisser"), "Maj + glisser · Maj+R · Alt + glisser");
}

#[test]
fn train_settings_are_unsaved_changes_and_come_back() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    h.run_steps(2);
    h.state_mut().mark_saved();
    let id = h.state().run.sim.trains[0].id;
    h.state_mut().run.selected = Some(id);
    let before = h.state().run.sim.trains[0].kmh(h.state().run.sim.trains[0].set_speed);
    press(&mut h, Key::ArrowUp);
    assert!(h.state().dirty(), "a new speed is worth saving");
    let doc = h.state_mut().document();
    assert!((doc.trains[0].kmh - before - 10.0).abs() < 0.1);
    // reopened: the same speed and decoder
    let json = doc.to_json();
    h.state_mut().restore_draft(Draft { json, file: None });
    h.state_mut().run.sim = Default::default();
    h.state_mut().run.restored = false;
    h.run_steps(3);
    let t = &h.state().run.sim.trains[0];
    assert!((t.kmh(t.set_speed) - before - 10.0).abs() < 0.2);
}

#[test]
fn sensors_are_placed_and_removed_in_3d() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.key_press(Key::M);
    h.run_steps(4);
    h.state_mut().run.tool = operate::Tool::Sensors;
    h.run_steps(2);
    assert!(h.state().view3d.on, "the tool stays in 3D");
    let on_track = {
        let l = &h.state().layout;
        l.part_bounds(&l.parts[0]).center()
    };
    let at = in_3d(&h, on_track, 6.0);
    click_canvas(&mut h, at);
    assert_eq!(h.state().layout.control.sensors.len(), 1);
    // its lamp, beside the track, takes it away (once the view fits the wider panel)
    h.run_steps(8);
    let lamp = h.state_mut().sensor_lamp_3d(0).unwrap();
    click_canvas(&mut h, lamp);
    assert!(h.state().layout.control.sensors.is_empty());
}

fn command(h: &mut Harness<'_, RailApp>, key: Key) {
    h.key_press_modifiers(Modifiers::COMMAND, key);
    h.run_steps(2);
}

#[test]
fn track_is_copied_pasted_duplicated_and_grouped() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    let ids: Vec<_> = h.state().layout.parts.iter().take(3).map(|p| p.id).collect();
    h.state_mut().selection = ids.clone();
    let text = h.state().layout.extract(&ids).to_json();
    h.event(egui::Event::Copy);
    h.run_steps(2);
    h.event(egui::Event::Paste(text));
    h.run_steps(2);
    assert_eq!(h.state().layout.parts.len(), 23);
    assert_eq!(h.state().selection.len(), 3, "what was pasted is selected");
    assert!(ids.iter().all(|id| !h.state().selection.contains(id)));
    h.event(egui::Event::Paste("une phrase quelconque".into()));
    h.run_steps(2);
    assert_eq!(h.state().layout.parts.len(), 23, "other text is ignored");
    command(&mut h, Key::D);
    assert_eq!(h.state().layout.parts.len(), 26);
    command(&mut h, Key::G);
    let one = h.state().selection[0];
    assert_eq!(h.state().layout.with_groups(&[one]).len(), 3);
    h.event(egui::Event::Cut);
    h.run_steps(2);
    assert_eq!(h.state().layout.parts.len(), 23);
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.parts.len(), 26, "one undo brings the cut parts back");
}

#[test]
fn arrows_nudge_the_selection_in_one_undo_step() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    let id = h.state().layout.parts[0].id;
    let x = h.state().layout.parts[0].transform.pos.x;
    h.state_mut().selection = vec![id];
    for _ in 0..3 {
        press(&mut h, Key::ArrowRight);
    }
    assert!((h.state().layout.parts[0].transform.pos.x - x - 3.0).abs() < 1e-6);
    command(&mut h, Key::Z);
    assert!((h.state().layout.parts[0].transform.pos.x - x).abs() < 1e-6);
}

#[test]
fn a_track_is_brought_to_the_active_end() {
    let mut h = harness();
    press(&mut h, Key::S);
    let first = h.state().layout.parts[0].id;
    let clip = h.state().layout.extract(&[first]);
    let new = h.state_mut().edit(|l| l.insert(&clip, Vec2::new(300.0, 200.0)))[0];
    h.state_mut().build.active_end = Some(EndRef { part: first, end: 1 });
    h.state_mut().bring_here(EndRef { part: new, end: 0 });
    h.run_steps(2);
    assert_eq!(h.state_mut().analysis().joints.len(), 1);
    // refused, and nothing to undo, when both ends are on the same track
    let rev = h.state().rev;
    h.state_mut().build.active_end = Some(EndRef { part: first, end: 0 });
    h.state_mut().bring_here(EndRef { part: new, end: 1 });
    assert_eq!(h.state().rev, rev);
}

#[test]
fn the_ruler_takes_clicks_and_escape_puts_it_away() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    press(&mut h, Key::J);
    let c = h.state().cam.viewport.center();
    click_canvas(&mut h, c);
    click_canvas(&mut h, c + UVec2::new(80.0, 0.0));
    assert_eq!(h.state().edit_ui.ruler.as_ref().unwrap().len(), 2);
    assert!(h.state().selection.is_empty(), "measuring selects nothing");
    press(&mut h, Key::Escape);
    assert!(h.state().edit_ui.ruler.is_none());
}

#[test]
fn library_buildings_are_found_and_placed_at_their_size() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.state_mut().set_mode(Mode::Decor);
    h.state_mut().decor.building_query = "walthers".into();
    h.run_steps(3);
    // read when the search is used
    h.get_by_label_contains("résultat");
    let b = {
        let dir = crate::library::params_dir().unwrap();
        catalog::structures::load_dir(&dir).into_iter().find(|b| b.scale == "HO").unwrap()
    };
    h.state_mut().place_building(&b);
    let shape = h.state().layout.decor.last().unwrap().shape.clone();
    let model::decor::Shape::Rect { w, h: depth, label, .. } = shape else { panic!("a rectangle") };
    assert_eq!((w, depth, label), (b.size.x, b.size.y, b.name));
}

#[test]
fn notes_and_an_inserted_layout() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(3);
    let other = h.state().layout.clone();
    h.state_mut().insert_layout(&other);
    h.run_steps(3);
    let s = h.state();
    assert_eq!((s.layout.parts.len(), s.selection.len()), (40, 20));
    assert!(s.layout.analyze().gaps.is_empty(), "set beside, not over");
    h.state_mut().edit_ui.notes = true;
    h.run_steps(3);
    h.get_by_label_contains("Notes du projet");
    press(&mut h, Key::Escape);
    assert!(!h.state().edit_ui.notes);
}

#[test]
fn a_curve_and_an_arc_are_drawn_and_their_points_moved() {
    use model::decor::{Dash, Join, Shape};
    let mut h = harness();
    decor_mode(&mut h);
    let c = canvas_rect(&h).center();
    let v = egui::vec2;
    h.key_press(Key::A);
    h.run_steps(2);
    for d in [v(-150.0, 0.0), v(150.0, 0.0), v(0.0, -80.0)] {
        click_canvas(&mut h, c + d);
    }
    let d = h.state().layout.decor[0].clone();
    assert_eq!(d.style.join, Join::Arc);
    let Shape::Line { pts, .. } = &d.shape else { panic!() };
    assert!(pts[1].y > pts[0].y && (pts[1].x - pts[0].x) * (pts[2].x - pts[1].x) > 0.0, "the bulge is in the middle");

    // drag its middle, in one undo step
    h.key_press(Key::Escape);
    h.run_steps(2);
    h.state_mut().decor.sel = Some(d.id);
    h.run_steps(2);
    let mid = h.state().cam.to_screen(pts[1]);
    drag(&mut h, mid, mid - v(0.0, 60.0));
    let Shape::Line { pts: moved, .. } = h.state().layout.decor[0].shape.clone() else { panic!() };
    assert!(moved[1].y > pts[1].y + 10.0 && moved[0] == pts[0], "{moved:?}");
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.decor[0], d);

    // a smooth line through four points, dashed; one point is then added and one removed
    h.state_mut().decor.style.dash = Dash::Dashed;
    h.key_press(Key::C);
    h.run_steps(2);
    for d in [v(-150.0, 100.0), v(-50.0, 160.0), v(50.0, 100.0), v(150.0, 160.0)] {
        click_canvas(&mut h, c + d);
    }
    h.key_press(Key::Enter);
    h.run_steps(2);
    let id = h.state().layout.decor[1].id;
    assert_eq!(
        h.state().layout.decor[1].style,
        model::decor::Style { dash: Dash::Dashed, join: Join::Smooth, ..Default::default() }
    );
    h.key_press(Key::Escape);
    h.run_steps(2);
    h.state_mut().decor.sel = Some(id);
    h.run_steps(2);
    let (_, middle) = h.state().layout.decor[1].shape.middles()[0];
    let middle = h.state().cam.to_screen(middle);
    drag(&mut h, middle, middle - v(10.0, 50.0));
    assert_eq!(h.state().layout.decor[1].shape.handles().len(), 5);
    let third = h.state().cam.to_screen(h.state().layout.decor[1].shape.handles()[3]);
    click_canvas(&mut h, third);
    h.key_press(Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().layout.decor.len(), 2, "the point goes, not the line");
    assert_eq!(h.state().layout.decor[1].shape.handles().len(), 4);
    screenshot(&mut h, "80_curves");
}

#[test]
fn inches_and_the_grid() {
    let mut h = harness();
    h.state_mut().settings.units = model::units::Units::Inches;
    h.state_mut().settings.grid = super::Grid { on: true, step: 50.0 };
    h.state_mut().edit_ui.prefs = true;
    h.run_steps(2);
    h.get_by_label("Pouces");
    screenshot(&mut h, "81_preferences");
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!h.state().edit_ui.prefs);
    decor_mode(&mut h);
    h.key_press(Key::B);
    h.run_steps(2);
    let c = canvas_rect(&h).center();
    drag(&mut h, c - egui::vec2(133.0, 71.0), c + egui::vec2(97.0, 64.0));
    let b = h.state().layout.decor[0].shape.bounds();
    for x in [b.min.x, b.min.y, b.max.x, b.max.y] {
        assert!((x / 50.0 - (x / 50.0).round()).abs() < 1e-6, "{b:?}");
    }
    model::units::set(model::units::Units::Metric);
}

#[test]
fn an_idle_window_stops_drawing() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    // panics when the interface keeps asking to be drawn again
    h.run();
}

#[test]
fn a_train_is_uncoupled_and_coupled_from_its_card() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    let net = h.state_mut().network().clone();
    let at = h.state().layout.world_segments(&h.state().layout.parts[2])[0].point_at(10.0);
    let id = h.state_mut().run.sim.place(&net, at, 2).unwrap();
    h.state_mut().run.selected = Some(id);
    h.run_steps(3);
    let scissors: Vec<_> = h.get_all_by_label("✂").collect();
    assert_eq!(scissors.len(), 2);
    scissors[1].click();
    h.run_steps(3);
    assert_eq!(h.state().run.sim.trains.iter().map(|t| t.consist.len()).collect::<Vec<_>>(), [2, 1]);
    screenshot(&mut h, "82_uncoupled");
    h.get_by_label("Atteler").click();
    h.run_steps(3);
    assert_eq!(h.state().run.sim.trains.len(), 1);
    assert_eq!(h.state().run.sim.trains[0].consist.len(), 3);
    // the card itself is still clicked to choose a train, and its buttons work
    h.state_mut().run.selected = None;
    h.run_steps(2);
    h.get_by_label("Train Rouge").click();
    h.run_steps(3);
    assert_eq!(h.state().run.selected, Some(id));
    h.get_by_label("Retirer").click();
    h.run_steps(3);
    assert!(h.state().run.sim.trains.is_empty());
}

/// An oval with a piece of flexible track across the middle, between two points of the plan.
fn with_flex(h: &mut Harness<'_, RailApp>) -> PartId {
    let (from, to) = (geom::Pose::new(Vec2::new(500.0, 400.0), 0.0), geom::Pose::new(Vec2::new(1300.0, 500.0), 0.0));
    let segs = model::flex::join(from, to.reversed(), model::flex::Ease::Normal, 300.0).unwrap();
    let (def, place) = model::flex::flex_part("HO", &segs, from.reversed(), to);
    let id = h.state_mut().edit(|l| l.add_part(&std::sync::Arc::new(def), place));
    h.state_mut().fit_pending = true;
    h.run_steps(3);
    id
}

#[test]
fn flexible_track_is_bent_with_its_handles() {
    let mut h = harness();
    let id = with_flex(&mut h);
    h.state_mut().start_bend(id);
    h.run_steps(2);
    let pts = h.state().bend_handles().unwrap();
    let at = h.state().cam.to_screen(pts[2]);
    drag(&mut h, at, at + egui::vec2(-60.0, -90.0));
    let now = h.state().bend_handles().unwrap();
    assert!(now[2].y > pts[2].y + 50.0 && now[3] == pts[3], "{now:?}");
    assert!(h.state().layout.part(id).is_some(), "the same piece");
    screenshot(&mut h, "83_bend");
    // one undo step for the whole drag, and the handles follow
    command(&mut h, Key::Z);
    h.run_steps(2);
    assert!(h.state().bend_handles().unwrap()[2].distance(pts[2]) < 1.0);
    press(&mut h, Key::Escape);
    assert!(h.state().bend_handles().is_none());
}

#[test]
fn a_turnout_is_laid_by_hand_and_the_scale_changed() {
    let mut h = harness();
    let id = with_flex(&mut h);
    let at = h.state().layout.world_segments(h.state().layout.part(id).unwrap())[5].start_point();
    h.state_mut().start_turnout(id, at);
    h.run_steps(3);
    screenshot(&mut h, "84_turnout");
    h.get_by_label("1:4").click();
    h.run_steps(2);
    h.get_by_label("Poser l'aiguillage").click();
    h.run_steps(3);
    assert_eq!(h.state().layout.parts.len(), 3);
    let end = h.state().build.active_end.expect("ready to go on from the branch");
    assert_eq!(h.state().layout.def_of(h.state().layout.part(end.part).unwrap()).ends.len(), 3);

    let before = h.state().layout.analyze().track_length;
    h.state_mut().start_scale();
    // the window centres itself first
    h.run_steps(10);
    screenshot(&mut h, "85_scale");
    // the title and the button say the same: the button comes last
    h.get_all_by_label("Changer d'échelle").last().unwrap().click();
    h.run_steps(3);
    assert_eq!(h.state().layout.main_scale().as_deref(), Some("N"));
    assert!((h.state().layout.analyze().track_length / before - 87.0 / 160.0).abs() < 1e-6);
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.main_scale().as_deref(), Some("HO"));
}

#[test]
fn lines_are_cut_trimmed_and_joined_with_the_mouse() {
    use model::decor::{Rgba, Shape};
    let mut h = harness();
    decor_mode(&mut h);
    let line = |a: (f64, f64), b: (f64, f64)| Shape::Line {
        pts: vec![Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)],
        width: 3.0,
        color: Rgba([0, 0, 0, 255]),
    };
    h.state_mut().edit(|l| {
        l.decor.clear();
        l.add_decor(line((500.0, 450.0), (1300.0, 450.0)), 0);
        l.add_decor(line((700.0, 350.0), (700.0, 550.0)), 0);
        l.add_decor(line((1000.0, 350.0), (1000.0, 550.0)), 0);
    });
    h.run_steps(2);
    let click = |h: &mut Harness<'_, RailApp>, x: f64, y: f64| {
        let p = h.state().cam.to_screen(Vec2::new(x, y));
        click_canvas(h, p);
    };
    press(&mut h, Key::R);
    click(&mut h, 850.0, 450.0);
    assert_eq!(h.state().layout.decor.len(), 4, "the middle is gone");
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.decor.len(), 3, "in one undo step");
    press(&mut h, Key::X);
    click(&mut h, 850.0, 450.0);
    assert_eq!(h.state().layout.decor.len(), 4);
    press(&mut h, Key::J);
    click(&mut h, 600.0, 450.0);
    click(&mut h, 1200.0, 450.0);
    assert_eq!(h.state().layout.decor.len(), 3);
    // the panel settles around the new selection
    h.run_steps(3);
    h.get_by_label("Trait parallèle").click();
    h.run_steps(3);
    assert_eq!(h.state().layout.decor.len(), 4);
}

#[test]
fn the_order_window_copies_and_links_outside_the_app() {
    // without these, eframe keeps copies to itself and ignores links, and says nothing
    let deps = include_str!("../../Cargo.toml").lines().find(|l| l.starts_with("eframe")).unwrap();
    for f in ["clipboard", "links", "accesskit"] {
        assert!(deps.contains(&format!("\"{f}\"")), "{f}");
    }
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.state_mut().show_order = true;
    h.run_steps(4);
    for (button, expected) in [("Copier la liste", "Quantité"), ("Copier une demande pour un assistant IA", "62")] {
        // the parts list has the first button too: the window's comes last
        h.get_all_by_label(button).last().unwrap().click();
        let mut copied = None;
        for _ in 0..4 {
            h.step();
            copied = copied.or(h.output().platform_output.commands.iter().find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            }));
        }
        assert!(copied.is_some_and(|t| t.contains(expected)), "{button}");
    }
}

#[test]
fn curves_are_laid_by_centre_chord_and_tangent() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.state_mut().layout.parts.truncate(1);
    h.state_mut().rev += 1;
    h.run_steps(3);
    let click = |h: &mut Harness<'_, RailApp>, x: f64, y: f64| {
        let p = h.state().cam.to_screen(Vec2::new(x, y));
        click_canvas(h, p);
    };
    for (k, (by, pts)) in [
        (arrange::CurveBy::Center, [(900.0, 700.0), (1100.0, 700.0), (900.0, 860.0)]),
        (arrange::CurveBy::Chord, [(300.0, 700.0), (700.0, 700.0), (500.0, 800.0)]),
        (arrange::CurveBy::Tangent, [(300.0, 300.0), (400.0, 300.0), (600.0, 420.0)]),
    ]
    .into_iter()
    .enumerate()
    {
        h.state_mut().start_curve(by);
        h.run_steps(2);
        for (i, (x, y)) in pts.into_iter().enumerate() {
            if i == 2 {
                h.hover_at(h.state().cam.to_screen(Vec2::new(x, y)));
                h.run_steps(2);
                screenshot(&mut h, &format!("curve{k}"));
            }
            click(&mut h, x, y);
        }
        assert_eq!(h.state().layout.parts.len(), k + 2, "{by:?}");
        assert!(h.state().arrange.curve.is_some(), "ready for another one");
    }
    let l = &h.state().layout;
    let r = l.def_of(&l.parts[1]).min_radius().unwrap();
    assert!((r - 200.0).abs() < 2.0, "{r}");
    press(&mut h, Key::Escape);
    assert!(h.state().arrange.curve.is_none());
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.parts.len(), 3);
}

#[test]
fn names_are_shown_and_moved_and_the_look_changes() {
    let mut h = harness();
    h.state_mut().apply_template(Template::OvalWithSiding);
    h.state_mut().settings.show.names = arrange::Names::Length;
    h.run_steps(4);
    screenshot(&mut h, "names");
    let l = &h.state().layout;
    let id = l.parts[0].id;
    let home = l.label_pos(&l.parts[0]).unwrap();
    let cam = h.state().cam;
    drag(&mut h, cam.to_screen(home), cam.to_screen(home + Vec2::new(0.0, 120.0)));
    let l = &h.state().layout;
    let by = l.parts[0].label.expect("the name was moved, not the track");
    assert!(by.distance(Vec2::new(0.0, 120.0)) < 8.0, "{by:?}");
    command(&mut h, Key::Z);
    assert!(h.state().layout.parts[0].label.is_none());

    let before = h.state().layout.clone();
    h.state_mut().selection = vec![id];
    h.state_mut().edit(|l| l.set_look(&[id], |x| (x.no_ties, x.bed, x.weight) = (true, Some(0.0), 2)));
    h.state_mut().settings.show.clearance = true;
    h.state_mut().settings.show.names = arrange::Names::None;
    h.run_steps(4);
    screenshot(&mut h, "looks");
    let svg = crate::export::layout_svg(&h.state().layout, &h.state().analysis);
    let stretches = before.world_track(&before.parts[0]).len();
    let plain = crate::export::layout_svg(&before, &h.state().analysis);
    let thick = |s: &str| s.matches("stroke-width=\"2.8\"").count();
    assert_eq!(thick(&svg), thick(&plain) + 2 * stretches, "the rails of that piece are thicker");
    let l = Layout::from_json(&h.state().layout.to_json()).unwrap();
    assert!(l.part(id).unwrap().look.no_ties);
    let back = model::xtc::import_xtc(&model::xtc_export::export_xtc(&l)).0;
    assert_eq!(back.parts.iter().filter(|p| p.look.no_ties).count(), 1, "kept through XTrackCAD's format");
}

#[test]
fn a_selection_is_aligned_with_a_click() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    let first = h.state().layout.parts[0].id;
    let part = h.state().layout.part(first).unwrap();
    let def = h.state().layout.defs[&part.def].clone();
    let loose = h.state_mut().edit(|l| l.add_part(&def, Pose::new(Vec2::new(700.0, 450.0), 0.5)));
    h.state_mut().selection = vec![loose];
    h.state_mut().start_align();
    h.run_steps(2);
    let on = on_part(&h, first, 90.0);
    click_canvas(&mut h, on);
    let l = &h.state().layout;
    let (a, b) = (l.world_end(first, 0).unwrap().heading, l.world_end(loose, 0).unwrap().heading);
    let off = geom::angle_diff(a, b);
    assert!(off < 1e-6 || (off - std::f64::consts::PI).abs() < 1e-6, "{off}");
    assert!(!h.state().arrange.align);
}

#[test]
fn scenery_and_track_are_grouped_with_shift() {
    use model::decor::{Preset, Shape};
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    decor_mode(&mut h);
    let house = |x: f64| Shape::Rect {
        center: Vec2::new(x, 450.0),
        w: 120.0,
        h: 80.0,
        angle: 0.0,
        preset: Preset::Building,
        label: String::new(),
    };
    let (a, b) = h.state_mut().edit(|l| (l.add_decor(house(800.0), 0), l.add_decor(house(1000.0), 0)));
    h.run_steps(3);
    let at = |h: &Harness<'_, RailApp>, x: f64| h.state().cam.to_screen(Vec2::new(x, 450.0));
    let p = at(&h, 800.0);
    click_canvas(&mut h, p);
    let part = h.state().layout.parts[0].id;
    for on_track in [false, true] {
        // the side panel grows with what is chosen, and the plan shifts
        let p = if on_track { on_part(&h, part, 90.0) } else { at(&h, 1000.0) };
        let shift = egui::Modifiers::SHIFT;
        h.hover_at(p);
        h.event_modifiers(egui::Event::PointerMoved(p), shift);
        for pressed in [true, false] {
            let button = egui::PointerButton::Primary;
            h.event_modifiers(egui::Event::PointerButton { pos: p, button, pressed, modifiers: shift }, shift);
            h.step();
        }
        h.run_steps(20);
    }
    assert_eq!((h.state().decor_chosen(), h.state().selection.clone()), (vec![a, b], vec![part]));
    screenshot(&mut h, "group");
    h.get_by_label("Grouper").click();
    h.run_steps(3);
    assert_eq!(h.state().layout.decor_mates(&[part]), [a, b]);
    // dragging one house takes the other and the track along
    let was = h.state().layout.world_end(part, 0).unwrap().pos;
    let (from, to) = (at(&h, 800.0), at(&h, 900.0));
    drag(&mut h, from, to);
    let l = &h.state().layout;
    let moved = l.world_end(part, 0).unwrap().pos - was;
    assert!((moved.x - 100.0).abs() < 5.0, "{moved:?}");
    let x = |id| l.decor.iter().find(|d| d.id == id).unwrap().shape.bounds().center().x;
    assert!((x(b) - x(a) - 200.0).abs() < 1e-6);
}

#[test]
fn going_back_to_the_saved_file_can_be_undone() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    let path = std::env::temp_dir().join(format!("railplan-revert-{}.json", std::process::id()));
    h.state().layout.save(&path).unwrap();
    h.state_mut().open_path(&path);
    let n = h.state().layout.parts.len();
    let id = h.state().layout.parts[0].id;
    h.state_mut().edit(|l| l.remove(&[id]));
    assert!(h.state().dirty());
    h.state_mut().revert();
    h.run_steps(3);
    assert!(h.state().layout.parts.len() == n && !h.state().dirty());
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.parts.len(), n - 1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn pieces_take_the_shape_of_the_catalogue_again() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    let key = h.state().layout.parts[0].def.clone();
    let good = h.state().layout.defs[&key].clone();
    let mut old = (*good).clone();
    old.description = "ancienne version".into();
    h.state_mut().layout.defs.insert(key.clone(), std::sync::Arc::new(old));
    h.state_mut().update_from_catalogues();
    assert_eq!(h.state().layout.defs[&key], good);
    assert!(h.state().history.can_undo());
}

#[test]
fn display_menu_print_window_and_magnet() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.get_by_label("Affichage ▾").click();
    h.run_steps(3);
    screenshot(&mut h, "display");
    h.get_by_label("Gabarit des véhicules").click();
    h.run_steps(3);
    assert!(h.state().settings.show.clearance, "the menu stays open for the next choice");
    h.get_by_label("Aimanter les voies et les tracés").click();
    h.run_steps(3);
    assert!(!h.state().settings.show.magnet);
    press(&mut h, Key::Escape);
    // without the magnet, a piece moved a little stays where it was put
    let id = h.state().layout.parts[0].id;
    let from = on_part(&h, id, 90.0);
    drag(&mut h, from, from + UVec2::new(6.0, 14.0));
    assert!(!closed_without_gaps(&mut h));
    command(&mut h, Key::P);
    h.run_steps(3);
    h.get_all_by_label("Papier").last().unwrap().click();
    h.run_steps(3);
    h.get_by_label_contains("A3 —").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.paper, "A3");
    screenshot(&mut h, "print");
}

#[test]
fn vehicles_and_trains_are_turned_round() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().run.tool = Tool::PlaceTrain;
    h.run_steps(2);
    let id = h.state().layout.parts[0].id;
    let p = on_part(&h, id, 90.0);
    click_canvas(&mut h, p);
    let train = h.state().run.sim.trains[0].clone();
    let head = train.point_behind(&h.state().run.net, 0.0).unwrap().0;
    h.get_by_label_contains("Retourner Locomotive").click();
    h.run_steps(3);
    assert!(h.state().run.sim.trains[0].consist[0].turned);
    screenshot(&mut h, "turned");
    h.get_by_label("Retourner le train").click();
    h.run_steps(3);
    let t = &h.state().run.sim.trains[0];
    let now = t.point_behind(&h.state().run.net, 0.0).unwrap().0;
    let tail = t.point_behind(&h.state().run.net, t.length()).unwrap().0;
    assert!(now.distance(head) > 100.0 && tail.distance(head) < 1.0, "same place, other way");
}

#[test]
fn owned_track_is_taken_off_the_order() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(2);
    let bom = h.state_mut().analysis().bom.clone();
    let all: usize = bom.iter().map(model::shelf::needed).sum();
    h.state_mut().settings.owned.set(&bom[0], bom[0].count);
    h.state_mut().show_order = true;
    h.run_steps(4);
    let left = all - bom[0].count;
    h.get_by_label_contains(&format!("{left} pièce"));
    let prompt = order::assistant_prompt(&bom, &h.state().settings.owned, "x");
    assert!(!prompt.contains(&bom[0].article), "what is owned is not asked for");
    screenshot(&mut h, "order_owned");
    h.get_by_label("Tout est acheté").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.owned.total(), all);
    h.get_by_label("Vous avez déjà tout ce qu'il faut.");
    // and the window that lists them adds a piece from the catalogue
    h.state_mut().show_order = false;
    h.state_mut().shelf.open = true;
    h.state_mut().shelf.query = "62611".into();
    h.run_steps(4);
    screenshot(&mut h, "shelf");
    h.get_by_label_contains("+ 62611").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.owned.total(), all + 1);
}

#[test]
fn every_mode_can_be_reached_on_a_small_screen() {
    for width in [960.0, 1024.0, 1280.0] {
        let mut h = Harness::builder().with_size(UVec2::new(width, 700.0)).build_eframe(|cc| RailApp::new(cc));
        h.run_steps(3);
        let help = h.get_by_label("?").rect();
        let run = h.get_all_by_label_contains("Exploiter").next().unwrap();
        assert!(run.rect().right() < help.left(), "{width}: {:?} {help:?}", run.rect());
        run.click();
        h.run_steps(3);
        assert_eq!(h.state().mode, Mode::Operate);
        screenshot(&mut h, &format!("small_{width}"));
    }
}

// ---------------------------------------------------------------- turning with the mouse

/// Drag from an arrow at a corner, a quarter turn anticlockwise about `pivot`.
fn quarter_turn(h: &mut Harness<'_, RailApp>, pivot: Pos2) {
    let from = h.state().turn_arrows().expect("something to turn")[2];
    let r = from - pivot;
    drag(h, from, pivot + UVec2::new(r.y, -r.x));
}

#[test]
fn scenery_turns_by_its_corners() {
    use model::decor::{Preset, Shape};
    let mut h = harness();
    decor_mode(&mut h);
    let center = Vec2::new(900.0, 450.0);
    let shape =
        Shape::Rect { center, w: 300.0, h: 120.0, angle: 0.0, preset: Preset::Building, label: "Gare".to_owned() };
    let id = h.state_mut().edit(|l| l.add_decor(shape.clone(), 0));
    assert!(h.state().turn_arrows().is_none(), "nothing chosen");
    h.state_mut().choose_decor(Some(id));
    h.run_steps(2);
    let pivot = h.state().cam.to_screen(center);
    let arrows = h.state().turn_arrows().unwrap();
    h.hover_at(arrows[2]);
    h.run_steps(2);
    screenshot(&mut h, "turn_scenery");
    // a click there keeps the choice
    click_canvas(&mut h, arrows[2]);
    assert_eq!(h.state().decor.sel, Some(id));
    quarter_turn(&mut h, pivot);
    let Shape::Rect { center: c, w, h: d, angle, .. } = h.state().layout.decor[0].shape.clone() else { panic!() };
    assert!((angle.to_degrees() - 90.0).abs() < 1e-6, "{}", angle.to_degrees());
    assert!(c.distance(center) < 1e-6 && (w, d) == (300.0, 120.0), "turned on the spot, same size");
    assert!(h.state().turn.is_none());
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.decor[0].shape, shape, "a single step to undo");
    // the corner itself still resizes
    let corner = h.state().cam.to_screen(h.state().layout.decor[0].shape.handles()[2]);
    drag(&mut h, corner, corner + UVec2::new(40.0, -40.0));
    let Shape::Rect { w, angle, .. } = h.state().layout.decor[0].shape else { panic!() };
    assert!(w > 310.0 && angle == 0.0);
}

#[test]
fn track_turns_by_its_corners() {
    let mut h = harness();
    oval(&mut h);
    let id = h.state().layout.parts[2].id;
    // away from the rest, so that only its own corners are there
    h.state_mut().selection = vec![id];
    h.state_mut().build.active_end = None;
    h.state_mut().edit(|l| l.translate(&[id], Vec2::new(0.0, 250.0)));
    h.run_steps(3);
    let before = h.state().layout.clone();
    let heading = |h: &Harness<'_, RailApp>| h.state().layout.part(id).unwrap().transform.heading;
    let was = heading(&h);
    let pivot = {
        let app = h.state();
        app.cam.to_screen(app.layout.part_bounds(app.layout.part(id).unwrap()).center())
    };
    let arrows = h.state().turn_arrows().unwrap();
    h.hover_at(arrows[2]);
    h.run_steps(2);
    screenshot(&mut h, "turn_track");
    quarter_turn(&mut h, pivot);
    assert!((geom::wrap_angle(heading(&h) - was).to_degrees() - 90.0).abs() < 1e-6);
    assert_eq!(h.state().selection, vec![id]);
    let others = |l: &Layout| l.parts.iter().filter(|p| p.id != id).cloned().collect::<Vec<_>>();
    assert_eq!(others(&h.state().layout), others(&before), "nothing else moves");
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout, before);
}

#[test]
fn a_file_named_at_the_start_does_not_cost_the_unsaved_work() {
    let dir = std::env::temp_dir().join(format!("railplan-named-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let layout = |name: &str| {
        let mut l = Layout::default();
        l.name = name.into();
        l
    };
    let save = |name: &str| {
        let path = dir.join(format!("{name}.json"));
        layout(name).save(&path).unwrap();
        path
    };
    let (named, other) = (save("named"), save("other"));
    let draft = |file: &PathBuf| Some(Draft { json: layout("work").to_json(), file: Some(file.clone()) });
    let name = |h: &Harness<'_, RailApp>| h.state().layout.name.clone();
    // the work first, the file once the question is answered
    let mut h = harness();
    h.state_mut().begin(draft(&other), Some(named.clone()));
    h.run_steps(2);
    assert_eq!((name(&h).as_str(), h.state().saving.leaving), ("work", Some(Leave::Named)));
    h.get_by_label("Ne pas enregistrer").click();
    h.run_steps(3);
    assert_eq!((name(&h).as_str(), h.state().saving.file.as_ref()), ("named", Some(&named)));
    // unsaved work on that very file: nothing to ask
    let mut h = harness();
    h.state_mut().begin(draft(&named), Some(named.clone()));
    assert_eq!((name(&h).as_str(), h.state().saving.leaving), ("work", None));
    assert!(h.state().dirty());
    // no unsaved work, or none that can be read
    for d in [None, Some(Draft { json: "{".into(), file: None })] {
        let mut h = harness();
        h.state_mut().begin(d, Some(named.clone()));
        assert_eq!((name(&h).as_str(), h.state().dirty()), ("named", false));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hidden_track_is_not_printed_nor_drawn_in_an_svg() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    let app = h.state_mut();
    let a = app.layout.analyze();
    let paper = crate::pdf::paper("");
    let (sheets, svg) = (crate::pdf::sheet_count(&app.layout, &a, paper), crate::export::layout_svg(&app.layout, &a));
    let rails = svg.lines().filter(|l| l.starts_with("<path")).count();
    // the pieces of one half on a layer that is then hidden
    let layer = app.layout.add_layer("Caché");
    app.layout.parts[..10].iter_mut().for_each(|p| p.layer = layer);
    app.layout.layers[layer].visible = false;
    let svg = crate::export::layout_svg(&app.layout, &a);
    assert!(svg.lines().filter(|l| l.starts_with("<path")).count() < rails);
    assert!(crate::pdf::sheet_count(&app.layout, &a, paper) < sheets);
}

#[test]
fn undoing_with_the_button_forgets_the_last_piece_like_the_key() {
    let mut h = harness();
    press(&mut h, Key::S);
    press(&mut h, Key::C);
    assert!(h.state().build.last_attach.is_some());
    h.get_by_label("↶").click();
    h.run_steps(2);
    assert_eq!(h.state().layout.parts.len(), 1);
    assert!(h.state().build.last_attach.is_none());
    h.get_by_label("↷").click();
    h.run_steps(2);
    assert_eq!(h.state().layout.parts.len(), 2);
}

#[test]
fn escape_closes_the_window_on_screen_and_no_other() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.state_mut().arrange.print = true;
    h.run_steps(2);
    press(&mut h, Key::Escape);
    assert!(!h.state().arrange.print, "the print window closes");
    // diagrams left open in another mode are not on screen: the keys go to the plan
    h.state_mut().elec.sheets = true;
    h.run_steps(2);
    assert!(!h.state().window_open());
    let n = h.state().layout.parts.len();
    h.state_mut().selection = [h.state().layout.parts[0].id].into_iter().collect();
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().layout.parts.len(), n - 1);
    assert!(h.state().elec.sheets);
}

#[test]
fn another_layout_does_not_inherit_lit_buttons_or_passes_counted() {
    let mut h = harness();
    operate(&mut h, Template::OvalWithPassingLoop);
    let app = h.state_mut();
    app.buttons.lit.insert(1);
    app.ctl.watch.sensors.insert(1, Default::default());
    app.ctl.block_edit = Some(1);
    app.new_layout();
    assert!(app.buttons.lit.is_empty() && app.ctl.watch.sensors.is_empty() && app.ctl.block_edit.is_none());
}

#[test]
fn the_steepest_grade_allowed_is_an_edit_like_another() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.state_mut().set_mode(Mode::Relief);
    h.run_steps(3);
    h.state_mut().mark_saved();
    let was = h.state().layout.relief.max_grade;
    let field = h.get_by_value("3,0 %");
    field.focus();
    h.run_steps(2);
    press(&mut h, Key::ArrowUp);
    assert!(h.state().layout.relief.max_grade > was);
    assert!(h.state().dirty(), "worth saving");
    h.state_mut().undo();
    assert_eq!(h.state().layout.relief.max_grade, was);
}

#[test]
fn turnouts_are_as_they_were_left_when_the_file_is_opened_again() {
    let mut h = harness();
    operate(&mut h, Template::OvalWithPassingLoop);
    let net = h.state_mut().network().clone();
    let id = *net.nodes.iter().find(|(_, n)| n.positions > 1).unwrap().0;
    h.state_mut().run.sim.throw(&net, id).unwrap();
    let path = std::env::temp_dir().join(format!("railplan-turnouts-{}.json", std::process::id()));
    h.state_mut().document().save(&path).unwrap();
    h.state_mut().new_layout();
    h.state_mut().open_path(&path);
    std::fs::remove_file(&path).unwrap();
    h.run_steps(3);
    assert_eq!(h.state().run.sim.position(id), 1);
    assert!(!h.state().dirty());
}

#[test]
fn a_recording_shows_the_trains() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    h.run_steps(2);
    let n = h.state().run.sim.trains.len();
    assert!(n > 0);
    h.state_mut().start_recording();
    h.state_mut().edit(|l| l.name = "Filmé".into());
    h.run_steps(3);
    let path = std::env::temp_dir().join(format!("railplan-film-{}.railplan-demo", std::process::id()));
    assert_eq!(h.state_mut().write_recording(&path), Ok(2));
    h.state_mut().run.sim.trains.clear();
    h.state_mut().play_file(&path);
    std::fs::remove_file(&path).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().run.sim.trains.len(), n);
}

#[test]
fn a_price_of_flexible_track_typed_before_scales_still_counts() {
    let mut s = Settings::default();
    s.prices.insert(model::FLEX_SYSTEM.into(), 6.5);
    assert_eq!(s.price("Voie flexible/HO"), Some(6.5));
    s.prices.insert("Voie flexible/N".into(), 5.0);
    assert_eq!((s.price("Voie flexible/N"), s.price("Trix C-Track/62188")), (Some(5.0), None));
}

#[test]
fn trains_come_back_where_they_stood_after_going_back_to_the_saved_version() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    let path = std::env::temp_dir().join(format!("railplan-revert-trains-{}.json", std::process::id()));
    h.state().layout.save(&path).unwrap();
    h.state_mut().open_path(&path);
    h.run_steps(2);
    let place = |h: &mut Harness<'_, RailApp>, i: usize| {
        let app = h.state_mut();
        let net = app.network().clone();
        let at = app.layout.world_segments(&app.layout.parts[i])[0].point_at(50.0);
        app.run.sim.place(&net, at, 0).unwrap();
    };
    place(&mut h, 3);
    let stood = |h: &mut Harness<'_, RailApp>| h.state_mut().document().trains;
    let before = stood(&mut h);
    assert_eq!(before.len(), 1);
    h.state_mut().revert();
    h.run_steps(3);
    assert!(h.state().run.sim.trains.is_empty(), "the file has no train");
    place(&mut h, 10);
    let after = stood(&mut h);
    command(&mut h, Key::Z);
    assert_eq!(stood(&mut h), before);
    h.state_mut().redo();
    h.run_steps(2);
    assert_eq!(stood(&mut h), after, "and the way back too");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_template_keeps_the_scenery_and_one_undo_brings_everything_back() {
    let mut h = harness();
    operate(&mut h, Template::Oval);
    h.state_mut().demo_trains();
    h.state_mut().run.playing = false;
    h.state_mut().edit(|l| {
        let shape = model::decor::Shape::Text { at: Vec2::ZERO, text: "Gare".into(), size: 20.0, angle: 0.0 };
        l.add_decor(shape, 0);
        l.control.add_block();
    });
    h.run_steps(2);
    let before = h.state_mut().document();
    assert!(!before.trains.is_empty() && !before.signals.is_empty());
    h.state_mut().apply_template(Template::OvalWithSiding);
    h.run_steps(3);
    let l = &h.state().layout;
    assert_eq!(l.decor, before.decor);
    assert!(l.signals.is_empty() && l.control.is_empty() && h.state().run.sim.trains.is_empty());
    h.state_mut().undo();
    h.run_steps(2);
    let mut after = h.state_mut().document();
    let trains = std::mem::take(&mut after.trains);
    assert_eq!(trains.len(), before.trains.len());
    for (a, b) in trains.iter().zip(&before.trains) {
        assert!(a.name == b.name && a.head.distance(b.head) < 5.0, "{a:?} {b:?}");
    }
    let mut before = before;
    before.trains.clear();
    assert!(after == before);
}

#[test]
fn a_template_that_cannot_be_built_changes_nothing() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(2);
    let app = h.state_mut();
    app.cat.lib.entries.clear();
    app.cat.idx = None;
    let (l, rev) = (app.layout.clone(), app.rev);
    app.apply_template(Template::Oval);
    assert!(app.layout == l && app.rev == rev);
}

#[test]
fn the_paste_menu_asks_the_system_for_its_clipboard() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    let ids: Vec<_> = h.state().layout.parts.iter().take(2).map(|p| p.id).collect();
    let text = h.state().layout.extract(&ids).to_json();
    h.run_steps(2);
    // nothing was copied in this window
    let paste = |h: &mut Harness<'_, RailApp>| {
        h.get_by_label("Édition ▾").click();
        h.run_steps(2);
        h.get_by_label_contains("Coller").click();
        h.step();
        let asked = |c: &egui::ViewportCommand| matches!(c, egui::ViewportCommand::RequestPaste);
        assert!(h.output().viewport_output.values().any(|v| v.commands.iter().any(asked)));
    };
    paste(&mut h);
    h.event(egui::Event::Paste(text));
    h.run_steps(8);
    assert_eq!(h.state().layout.parts.len(), 22);
    paste(&mut h);
    h.run_steps(8);
    assert_eq!(h.state().layout.parts.len(), 22);
    h.get_by_label_contains("Rien à coller");
}

#[test]
fn tracks_crossing_on_the_same_level_are_in_the_checks() {
    let mut h = harness();
    h.state_mut().apply_template(Template::Oval);
    h.run_steps(2);
    assert!(h.query_by_label_contains("même niveau").is_none());
    let id = {
        let app = h.state_mut();
        let straight = app.catalog_parts().iter().find(|p| p.article == "62188").unwrap().clone();
        let p = app.layout.parts[1].clone();
        let mid = app.layout.world_segments(&p)[0].point_at(90.0);
        let at = geom::Pose::new(mid - Vec2::new(0.0, 94.0), std::f64::consts::FRAC_PI_2);
        app.edit(|l| l.add_part(&straight, at))
    };
    h.run_steps(2);
    h.get_by_label_contains("1 croisement de voies au même niveau");
    // on a bridge, its heights are still to be set
    h.state_mut()
        .edit(|l| l.parts.iter_mut().filter(|p| p.id == id).for_each(|p| p.structure = model::Structure::Bridge));
    h.run_steps(2);
    assert!(h.query_by_label_contains("même niveau").is_none());
}

#[test]
fn an_address_out_of_range_is_shown_and_left_alone() {
    let mut h = harness();
    h.state_mut().apply_template(Template::OvalWithPassingLoop);
    let l = &h.state().layout;
    let id = l.parts.iter().find(|p| l.def_of(p).routes.len() > 1).unwrap().id;
    h.state_mut().edit(|l| l.control.motor_mut(id).address = 5000);
    h.state_mut().selection = vec![id];
    h.run_steps(4);
    assert_eq!(h.state().layout.control.motor(id).unwrap().address, 5000, "looking changes nothing");
    h.get_by_label_contains("hors limites (1 à 2048)");
}

// ---------------------------------------------------------------- table, scenery, own pieces, 3D: what a review found

fn edit_table(h: &mut Harness<'_, RailApp>, boards: usize) {
    let button = "Modifier la table sur le plan";
    h.get_by_label(button).scroll_to_me();
    h.run_steps(3);
    h.get_by_label(button).click();
    h.run_steps(2);
    assert!(h.state().table_ui.edit);
    while h.state().layout.table.boards.len() < boards {
        h.state_mut().add_board();
    }
    h.run_steps(4);
}

#[test]
fn deleting_after_undoing_an_added_board_does_not_crash() {
    let mut h = harness();
    edit_table(&mut h, 3);
    assert_eq!(h.state().table_ui.sel, Some(2));
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.table.boards.len(), 2);
    press(&mut h, Key::Backspace);
    press(&mut h, Key::R);
    assert_eq!(h.state().layout.table.boards.len(), 2, "no board is chosen any more");
}

#[test]
fn a_board_removed_while_it_is_dragged_is_let_go() {
    let mut h = harness();
    edit_table(&mut h, 2);
    let at = h.state().cam.to_screen(h.state().layout.table.boards[1].center());
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.hover_at(at + UVec2::new(30.0, 0.0));
    h.run_steps(1);
    press(&mut h, Key::Backspace);
    h.hover_at(at + UVec2::new(60.0, 0.0));
    h.run_steps(2);
    h.drop_at(at + UVec2::new(60.0, 0.0));
    h.run_steps(2);
    assert_eq!(h.state().layout.table.boards.len(), 1);
}

#[test]
fn two_table_fields_dragged_in_turn_are_two_undo_steps() {
    let mut h = harness();
    let before = h.state().layout.table.clone();

    for (label, k) in [("180 cm", 1), ("90 cm", 2)] {
        let r = h.get_by_value(label).rect().center();
        drag(&mut h, r, r + UVec2::new(40.0, 0.0));
        assert_ne!(h.state().layout.table, before, "field {k}");
    }
    let both = h.state().layout.table.clone();
    h.state_mut().undo();
    let one = h.state().layout.table.clone();
    assert!(one != both && one != before, "only the last field goes back");
    h.state_mut().undo();
    assert_eq!(h.state().layout.table, before);
}

#[test]
fn a_board_of_any_outline_is_resized_by_its_corners() {
    let mut h = harness();
    h.state_mut().edit(|l| {
        let l_shape = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 400.0), (400.0, 400.0), (400.0, 800.0), (0.0, 800.0)];
        let pts: Vec<Vec2> = l_shape.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        l.table.boards = vec![model::table::board_from_outline(&pts)];
        l.table.shape = None;
    });
    edit_table(&mut h, 1);
    h.state_mut().table_ui.sel = Some(0);
    h.state_mut().fit_pending = true;
    h.run_steps(3);
    let (from, to) = {
        let cam = &h.state().cam;
        (cam.to_screen(Vec2::new(1000.0, 800.0)), cam.to_screen(Vec2::new(1200.0, 800.0)))
    };
    drag(&mut h, from, to);
    let b = &h.state().layout.table.boards[0];
    assert_eq!((b.pos, b.width, b.depth), (Vec2::ZERO, 1200.0, 800.0));
    assert!((b.outline.as_ref().unwrap()[1].x - 1200.0).abs() < 1e-6);
}

fn two_houses(h: &mut Harness<'_, RailApp>) -> (u64, u64) {
    decor_mode(h);
    let house = |x: f64| model::decor::Shape::Rect {
        center: Vec2::new(x, 450.0),
        w: 120.0,
        h: 80.0,
        angle: 0.0,
        preset: model::decor::Preset::Building,
        label: String::new(),
    };
    let ids = h.state_mut().edit(|l| (l.add_decor(house(700.0), 0), l.add_decor(house(1000.0), 0)));
    h.run_steps(2);
    ids
}

fn decor_center(h: &Harness<'_, RailApp>, id: u64) -> Vec2 {
    h.state().layout.decor.iter().find(|d| d.id == id).unwrap().shape.bounds().center()
}

#[test]
fn dragging_the_second_of_two_chosen_items_does_not_make_them_jump() {
    let mut h = harness();
    let (a, b) = two_houses(&mut h);
    (h.state_mut().decor.sel, h.state_mut().decor.more) = (Some(a), vec![b]);
    h.run_steps(20);
    let (from, to) = {
        let cam = &h.state().cam;
        (cam.to_screen(Vec2::new(1000.0, 450.0)), cam.to_screen(Vec2::new(1050.0, 450.0)))
    };
    drag(&mut h, from, to);
    for (id, x) in [(a, 750.0), (b, 1050.0)] {
        assert!(decor_center(&h, id).distance(Vec2::new(x, 450.0)) < 3.0, "{:?}", decor_center(&h, id));
    }
}

#[test]
fn chosen_scenery_is_duplicated_together() {
    let mut h = harness();
    let (a, b) = two_houses(&mut h);
    h.state_mut().edit(|l| l.group_all(&[], &[a, b], true));
    h.state_mut().choose_decor(Some(a));
    command(&mut h, Key::D);
    let l = &h.state().layout;
    assert_eq!(l.decor.len(), 4);
    let new = h.state().decor_chosen();
    assert!(new.len() == 2 && !new.contains(&a) && !new.contains(&b));
    assert_eq!(l.with_all_mates(&[], &new[..1]).1.len(), 2, "grouped like the first ones, but apart from them");
}

#[test]
fn delete_on_a_handle_of_a_bezier_curve_keeps_the_line() {
    let mut h = harness();
    decor_mode(&mut h);
    let id = h.state_mut().edit(|l| {
        let pts = [(400.0, 400.0), (600.0, 500.0), (800.0, 400.0)].map(|(x, y)| Vec2::new(x, y)).to_vec();
        let shape = model::decor::Shape::Line { pts, width: 3.0, color: model::decor::Rgba([0, 0, 0, 255]) };
        let id = l.add_decor(shape, 0);
        l.decor_mut(id).unwrap().set_join(model::decor::Join::Bezier);
        id
    });
    h.state_mut().decor.sel = Some(id);
    h.state_mut().decor.point = Some(1);
    h.run_steps(1);
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().layout.decor.len(), 1, "a handle is not a point");
    h.state_mut().decor.point = Some(3);
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().layout.decor[0].shape.handles().len(), 4, "a point goes with its handles");
}

#[test]
fn the_line_style_of_the_panel_leaves_the_rest_of_the_item() {
    use model::decor::{Dash, Style};
    let mut h = harness();
    let (a, _) = two_houses(&mut h);
    h.state_mut().edit(|l| l.decor_mut(a).unwrap().style = Style { dash: Dash::Dotted, ..Default::default() });
    h.state_mut().decor.sel = Some(a);
    h.run_steps(3);
    h.get_all_by_label("Contour seul").next().unwrap().click();
    h.run_steps(3);
    let s = h.state().layout.decor[0].style;
    assert!(s.outline && s.dash == Dash::Dotted, "{s:?}");
}

#[test]
fn what_is_on_a_layer_just_locked_is_no_longer_chosen() {
    let mut h = harness();
    let (a, _) = two_houses(&mut h);
    h.state_mut().choose_decor(Some(a));
    h.run_steps(2);
    h.get_by_label("Libre").scroll_to_me();
    h.run_steps(2);
    h.get_by_label("Libre").click();
    h.run_steps(2);
    assert!(h.state().layout.layers[0].locked);
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().layout.decor.len(), 2, "a locked layer cannot be changed");
    // nor by choosing everything in Build mode
    h.state_mut().set_mode(Mode::Build);
    h.run_steps(2);
    command(&mut h, Key::A);
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().layout.parts.len(), 20);
}

#[test]
fn an_own_piece_is_found_again_in_the_other_language() {
    use catalog::custom::{Design, ShapeKind};
    let mut h = harness();
    let path = own_parts_file(&mut h, "language");
    h.state_mut().open_part_designer(None);
    h.state_mut().designer.design = Design::new(ShapeKind::Curve, "HO");
    h.state_mut().save_designed_part(true);
    h.run_steps(2);
    let id = h.state().layout.parts[0].def.clone();
    lang::set(lang::Lang::En);
    h.state_mut().open_part_designer(Some(&id));
    let editing = h.state().designer.editing.clone();
    h.state_mut().designer.design.radius = 500.0;
    h.state_mut().save_designed_part(false);
    lang::set(lang::Lang::Fr);
    assert_eq!(editing.as_deref(), Some(id.as_str()));
    let parts = catalog::Catalog::load(&path).unwrap().parts;
    assert_eq!(parts.len(), 1, "changed, not added");
    assert_eq!(parts[0].description, "Curve R=500 mm 30°", "the description follows the sizes");
    assert_eq!(h.state().layout.parts[0].def, parts[0].id);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn an_own_piece_with_fewer_ends_takes_along_what_stood_on_them() {
    use catalog::custom::{Design, ShapeKind};
    let mut h = harness();
    let path = own_parts_file(&mut h, "ends");
    h.state_mut().open_part_designer(None);
    h.state_mut().designer.design = Design { article: "T1".into(), ..Design::new(ShapeKind::TurnoutLeft, "HO") };
    h.state_mut().save_designed_part(true);
    h.run_steps(2);
    let id = h.state().layout.parts[0].id;
    h.state_mut().edit(|l| {
        l.toggle_signal(id, 2);
        l.toggle_signal(id, 1);
        l.set_height(id, 2, 40.0, None);
        l.control.motor_mut(id);
        l.control.add_sensor(id, 1, 20.0);
    });
    h.run_steps(2);
    let key = h.state().layout.parts[0].def.clone();
    h.state_mut().open_part_designer(Some(&key));
    h.state_mut().designer.design.kind = ShapeKind::Straight;
    h.state_mut().save_designed_part(false);
    h.run_steps(2);
    for mode in [Mode::Relief, Mode::Decor, Mode::Operate] {
        h.state_mut().set_mode(mode);
        h.run_steps(3);
    }
    press(&mut h, Key::M);
    h.run_steps(3);
    let l = &h.state().layout;
    assert_eq!(l.signals.iter().map(|s| s.end).collect::<Vec<_>>(), [1]);
    assert!(l.heights.is_empty() && l.control.motors.is_empty() && l.control.sensors.is_empty());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn an_own_piece_does_not_take_the_place_of_a_piece_of_the_trade() {
    use catalog::custom::{Design, ShapeKind};
    let mut h = harness();
    let path = own_parts_file(&mut h, "clash");
    h.state_mut().apply_template(Template::Oval);
    // one own piece, so that My pieces can be on show
    h.state_mut().open_part_designer(None);
    h.state_mut().designer.design = Design::new(ShapeKind::Straight, "HO");
    h.state_mut().save_designed_part(false);
    assert!(h.state().showing_own_parts());
    let before = h.state().layout.clone();
    let mut d = Design::new(ShapeKind::Straight, "HO");
    (d.system, d.article, d.length) = ("Trix C-Track".into(), "62188".into(), 60.0);
    h.state_mut().open_part_designer(None);
    h.state_mut().designer.design = d;
    h.state_mut().save_designed_part(false);
    assert!(h.state().layout == before, "the oval keeps its track");
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn clicks_in_3d_choose_as_on_the_plan() {
    let mut h = harness();
    oval(&mut h);
    let ids: Vec<PartId> = h.state().layout.parts.iter().map(|p| p.id).collect();
    h.state_mut().edit(|l| {
        l.group(&ids[1..3]);
        let top = l.add_layer("Fixe");
        l.set_parts_layer(&ids[12..13], top);
        l.layers[top].locked = true;
    });
    press(&mut h, Key::M);
    let at = |h: &Harness<'_, RailApp>, i: usize| {
        let l = &h.state().layout;
        in_3d(h, l.world_segments(&l.parts[i])[0].point_at(94.0), 0.0)
    };
    let p = at(&h, 1);
    click_canvas(&mut h, p);
    assert_eq!(h.state().selection.len(), 2, "the group");
    let p = at(&h, 13);
    let shift = egui::Modifiers::SHIFT;
    h.hover_at(p);
    h.event_modifiers(egui::Event::PointerMoved(p), shift);
    for pressed in [true, false] {
        let button = egui::PointerButton::Primary;
        h.event_modifiers(egui::Event::PointerButton { pos: p, button, pressed, modifiers: shift }, shift);
        h.step();
    }
    h.run_steps(2);
    assert_eq!(h.state().selection.len(), 3, "⇧ adds");
    let p = at(&h, 12);
    click_canvas(&mut h, p);
    assert!(!h.state().selection.contains(&ids[12]), "locked");
}

#[test]
fn the_3d_view_follows_the_theme_and_the_view_menu() {
    let mut h = harness();
    two_houses(&mut h);
    h.state_mut().set_mode(Mode::Build);
    h.state_mut().toggle_3d();
    h.run_steps(3);
    let size = |h: &mut Harness<'_, RailApp>| {
        h.state_mut().build_scene();
        (h.state().view3d.mesh().vertices(), h.state().view3d.scenes())
    };
    let (with, n) = size(&mut h);
    h.state_mut().settings.show.scenery = false;
    let (without, _) = size(&mut h);
    assert!(without < with, "hidden scenery is hidden in 3D too");
    let n = n + 1;
    h.state_mut().pal.dark ^= true;
    assert_eq!(size(&mut h).1, n + 1, "the floor takes the colour of the theme");
}

#[test]
fn the_legs_of_a_board_in_l_stand_under_it() {
    let mut h = harness();
    h.state_mut().edit(|l| {
        let l_shape = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 400.0), (400.0, 400.0), (400.0, 800.0), (0.0, 800.0)];
        let pts: Vec<Vec2> = l_shape.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        l.table.boards = vec![model::table::board_from_outline(&pts)];
    });
    h.state_mut().build_scene();
    let leg = |x: f32, y: f32| {
        let on = |v: &[f32]| ((v[0] - x).abs() - 22.0).abs() < 0.1 && ((v[1] - y).abs() - 22.0).abs() < 0.1;
        h.state().view3d.mesh().data.chunks(10).any(on)
    };
    assert!(leg(45.0, 45.0) && leg(955.0, 45.0) && leg(45.0, 755.0));
    assert!(!leg(955.0, 755.0), "there is no board there");
}

#[test]
fn own_pieces_that_cannot_be_read_are_not_written_over() {
    use catalog::custom::{Design, ShapeKind};
    let mut h = harness();
    let path = own_parts_file(&mut h, "unreadable");
    // a folder in its place: there, and impossible to read
    let _ = std::fs::remove_file(&path);
    std::fs::create_dir_all(&path).unwrap();
    h.state_mut().open_part_designer(None);
    h.state_mut().designer.design = Design::new(ShapeKind::Straight, "HO");
    h.state_mut().save_designed_part(false);
    h.run_steps(2);
    h.get_by_label_contains("ne peut pas être lu");
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
