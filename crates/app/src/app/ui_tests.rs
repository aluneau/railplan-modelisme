//! End-to-end UI tests: real egui frames, simulated mouse and keyboard.
//! Set `RAILPLAN_SCREENS=<dir>` to also save rendered screenshots.

use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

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
    let title = &app.lib.entries[app.cat_idx.unwrap()].title;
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
    assert!(h.state().active_end.is_none(), "nothing left to extend");
}

#[test]
fn tab_flips_the_last_curve() {
    let mut h = harness();
    press(&mut h, Key::S);
    press(&mut h, Key::C);
    let app = h.state();
    let e = app.active_end.unwrap();
    let left = app.layout.world_end(e.part, e.end).unwrap();
    press(&mut h, Key::Tab);
    let app = h.state();
    let e = app.active_end.unwrap();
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
    assert_eq!(h.state().active_end.map(|e| e.part), Some(second));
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
    h.state_mut().search = "aiguillage gauche".into();
    h.run_steps(2);
    h.get_by_label_contains("Aiguillage gauche 188.3mm");
    assert!(h.query_by_label_contains("Droite 188.3mm").is_none());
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
    h.state_mut().kind_filter = Some(PartKind::Curve);
    h.run_steps(2);
    h.get_by_label("62130 Courbe R1=360mm 30°").hover();
    h.run_steps(2);
    assert_eq!(h.state().hovered_card.as_ref().map(|d| d.article.as_str()), Some("62130"));
    screenshot(&mut h, "07_ghost_preview");
    h.get_by_label("62130 Courbe R1=360mm 30°").click();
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
    assert!(h.state().selection.is_empty() && h.state().active_end.is_none());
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
    h.state_mut().edit(|l| l.table.width = 1000.0);
    h.run_steps(2);
    assert!(!h.state_mut().analysis().off_table.is_empty());
    h.get_by_label_contains("hors de la table");
}

#[test]
fn every_bundled_catalogue_can_be_browsed_and_built_with() {
    let mut h = harness();
    let n = h.state().lib.entries.len();
    assert!(n > 200);
    let mut used = 0;
    for i in 0..n {
        let app = h.state_mut();
        app.cat_idx = Some(i);
        app.kind_filter = None;
        let parts = app.catalog_parts();
        if parts.is_empty() {
            continue;
        }
        app.layout = Layout::default();
        app.rev += 1;
        app.active_end = None;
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
