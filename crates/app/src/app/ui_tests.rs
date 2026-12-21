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
