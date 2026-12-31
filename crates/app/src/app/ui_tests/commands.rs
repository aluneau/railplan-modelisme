//! The commands that completed the list: easing, Bézier lines, fonts, buildings, route buttons, finding,
//! examples, demonstrations, colours, habits of the mouse, reports.

use super::*;
use model::decor::{Join, Shape};

fn type_text(h: &mut Harness<'_, RailApp>, t: &str) {
    h.event(egui::Event::Text(t.into()));
    h.run_steps(2);
}

#[test]
fn a_row_of_curves_becomes_one_eased_curve_and_back() {
    let mut h = harness();
    oval(&mut h);
    let n = h.state().layout.parts.len();
    // three curves in a row
    let l = &h.state().layout;
    let curves: Vec<PartId> =
        l.parts.iter().filter(|p| l.def_of(p).min_radius().is_some()).map(|p| p.id).take(3).collect();
    h.state_mut().selection = curves.clone();
    h.state_mut().soften_selection();
    h.run_steps(3);
    assert_eq!(h.state().layout.parts.len(), n - 2);
    assert!(closed_without_gaps(&mut h), "still in its place");
    screenshot(&mut h, "x-eased");
    let id = h.state().selection[0];
    h.state_mut().simplify_flex(id);
    h.run_steps(2);
    assert!(closed_without_gaps(&mut h));
    assert!(h.state().selection.len() > 1);
    command(&mut h, Key::Z);
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.parts.len(), n, "one undo step each");
    // the whole loop has no two ends: refused, and nothing to undo
    h.state_mut().selection = h.state().layout.parts.iter().map(|p| p.id).collect();
    let rev = h.state().rev;
    h.state_mut().soften_selection();
    assert_eq!(h.state().rev, rev);
}

#[test]
fn a_line_is_bent_by_its_handles() {
    let mut h = harness();
    decor_mode(&mut h);
    let c = canvas_rect(&h).center();
    let v = egui::vec2;
    press(&mut h, Key::L);
    click_canvas(&mut h, c - v(150.0, 0.0));
    click_canvas(&mut h, c + v(150.0, 0.0));
    press(&mut h, Key::Enter);
    press(&mut h, Key::Escape);
    h.run_steps(2);
    h.get_by_label("Bézier").click();
    h.run_steps(3);
    let d = h.state().layout.decor[0].clone();
    assert_eq!((d.style.join, d.shape.handles().len()), (Join::Bezier, 4));
    let handle = h.state().cam.to_screen(d.shape.handles()[1]);
    drag(&mut h, handle, handle - v(0.0, 120.0));
    h.run_steps(2);
    let bent = h.state().layout.decor[0].clone();
    assert!(bent.shape.handles()[1].y > d.shape.handles()[1].y + 20.0);
    assert!(bent.drawn().bounds().size().y > 10.0);
    screenshot(&mut h, "x-bezier");
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.decor[0], d);
    h.get_by_label("Droite").click();
    h.run_steps(2);
    assert_eq!(h.state().layout.decor[0].shape.handles().len(), 2);
}

#[test]
fn an_arc_is_drawn_from_its_centre_or_a_direction() {
    let mut h = harness();
    decor_mode(&mut h);
    let c = canvas_rect(&h).center();
    let v = egui::vec2;
    press(&mut h, Key::A);
    h.get_by_label("Par le centre").click();
    h.run_steps(2);
    let cam = h.state().cam;
    for d in [v(0.0, 0.0), v(100.0, 0.0), v(0.0, -100.0)] {
        click_canvas(&mut h, c + d);
    }
    let s = h.state();
    let Shape::Line { pts, .. } = &s.layout.decor[0].shape else { panic!() };
    let (centre, r) = (cam.to_world(c), 100.0 / cam.scale);
    assert!(pts.iter().all(|p| (p.distance(centre) - r).abs() < 1.0), "{pts:?} around {centre:?}");
    h.get_by_label("Par la tangente").click();
    h.run_steps(2);
    let start = h.state().cam.to_world(c + v(-200.0, 0.0));
    for d in [v(-200.0, 0.0), v(-150.0, 0.0), v(-100.0, 100.0)] {
        click_canvas(&mut h, c + d);
    }
    let s = h.state();
    let Shape::Line { pts, .. } = &s.layout.decor[1].shape else { panic!() };
    let first = model::decor::arc_through(pts[0], pts[1], pts[2]);
    let (a, b) = (first[0], first[first.len() - 1]);
    assert!(a.distance(start).min(b.distance(start)) < 1.0);
    // the arrow comes back by itself for those who like it so
    h.state_mut().settings.habits.arrow_after = decor_mode::DecorTool::Arc.bit();
    for d in [v(0.0, 150.0), v(50.0, 150.0), v(100.0, 200.0)] {
        click_canvas(&mut h, c + d);
    }
    assert_eq!(h.state().layout.decor.len(), 3);
    assert!(h.state().decor.tool == decor_mode::DecorTool::Select);
}

#[test]
fn a_text_in_a_font_of_the_computer() {
    let mut h = harness();
    decor_mode(&mut h);
    let ctx = h.ctx.clone();
    let mut names: &[String] = &[];
    for _ in 0..600 {
        names = crate::fonts::names(&ctx);
        if !names.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let wanted = ["Georgia", "DejaVu Serif", "Liberation Serif"];
    let Some(font) = names.iter().find(|n| wanted.contains(&n.as_str())).cloned() else { return };
    let c = canvas_rect(&h).center();
    press(&mut h, Key::T);
    click_canvas(&mut h, c);
    let id = h.state().layout.decor[0].id;
    h.state_mut().edit(|l| {
        let d = l.decor_mut(id).unwrap();
        d.font = Some(font.clone());
        d.style.bold = true;
        if let Shape::Text { size, text, .. } = &mut d.shape {
            (*size, *text) = (60.0, "Gare de Saint-Rail".into());
        }
    });
    h.run_steps(5);
    assert!(crate::fonts::named(&ctx, &font, true).is_some(), "ready after a few frames");
    screenshot(&mut h, "x-font");
    let s = h.state_mut();
    let a = s.analysis().clone();
    assert!(crate::export::layout_svg(&s.layout, &a).contains(&format!("font-family=\"{font}\"")));
    // a font that is not installed here is written in the usual one
    s.layout.decor_mut(id).unwrap().font = Some("No Such Font".into());
    h.run_steps(5);
}

#[test]
fn a_building_shows_its_drawing() {
    let mut h = harness();
    oval(&mut h);
    decor_mode(&mut h);
    let all = h.state_mut().library_buildings();
    let b = all.iter().find(|b| b.scale == "HO" && b.name.contains("Station") && b.body.len() > 8).unwrap().clone();
    h.state_mut().place_building(&b);
    h.run_steps(3);
    let d = h.state().layout.decor[0].clone();
    assert!(d.strokes().count() > 3);
    screenshot(&mut h, "x-building");
    // an old drawing is brought up to date from the libraries
    let id = d.id;
    h.state_mut().layout.decor_mut(id).unwrap().drawing.as_mut().unwrap().strokes.clear();
    h.state_mut().update_from_catalogues();
    assert_eq!(h.state().layout.decor[0], d);
    // copied with everything
    command(&mut h, Key::D);
    assert_eq!(h.state().layout.decor[1].drawing, d.drawing);
}

#[test]
fn a_piece_is_found_by_its_number() {
    let mut h = harness();
    oval(&mut h);
    let id = h.state().layout.parts[7].id;
    h.state_mut().set_mode(Mode::Operate);
    command(&mut h, Key::F);
    h.run_steps(2);
    type_text(&mut h, &id.to_string());
    screenshot(&mut h, "x-find");
    press(&mut h, Key::Enter);
    let s = h.state();
    assert_eq!((s.selection.clone(), s.mode), (vec![id], Mode::Build));
    press(&mut h, Key::Escape);
    assert!(!h.state().finder.open);
}

#[test]
fn an_example_is_opened_from_its_picture() {
    let mut h = harness();
    oval(&mut h);
    h.state_mut().mark_saved();
    h.state_mut().examples.open = true;
    h.run_steps(30);
    screenshot(&mut h, "x-examples");
    h.get_by_label("Iota").click();
    h.run_steps(3);
    let s = h.state();
    assert!(!s.examples.open && s.layout.name == "Iota" && s.layout.parts.len() == 21);
    assert!(!s.dirty() && s.saving.file.is_none(), "looking at one leaves nothing to save");
}

#[test]
fn a_demonstration_is_recorded_played_and_left() {
    let mut h = harness();
    h.state_mut().start_recording();
    for k in [Key::S, Key::C, Key::C] {
        press(&mut h, k);
    }
    h.state_mut().recording.as_mut().unwrap().caption = "Un aiguillage".into();
    press(&mut h, Key::G);
    screenshot(&mut h, "x-recording");
    let path = std::env::temp_dir().join(format!("railplan-{}.railplan-demo", std::process::id()));
    assert_eq!(h.state_mut().write_recording(&path), Ok(5));
    assert!(h.state().recording.is_none());

    press(&mut h, Key::S);
    let mine = h.state().layout.clone();
    h.state_mut().play_file(&path);
    std::fs::remove_file(&path).unwrap();
    // paused, to go through it by hand
    press(&mut h, Key::Space);
    assert!(h.state().layout.parts.is_empty(), "it starts where the recording did");
    // the keys of the plan do nothing, the arrows go from step to step
    press(&mut h, Key::S);
    assert!(h.state().layout.parts.is_empty());
    for _ in 0..4 {
        press(&mut h, Key::ArrowRight);
    }
    assert_eq!(h.state().layout.parts.len(), 4);
    h.get_by_label("Un aiguillage");
    // the program stops meanwhile: it is the user's work that is kept
    assert_eq!(h.state().player.as_ref().unwrap().work(), Some(&mine));
    press(&mut h, Key::Escape);
    assert!(h.state().player.is_none() && h.state().dirty());
    assert_eq!(h.state().layout, mine);
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout.parts.len(), 4, "and it can still be undone");
}

#[test]
fn the_guided_tour_builds_a_sound_layout_to_take_over() {
    let mut h = harness();
    oval(&mut h);
    let mine = h.state().layout.clone();
    h.state_mut().guided_tour();
    h.run_steps(3);
    screenshot(&mut h, "x-tour-1");
    for _ in 0..60 {
        press(&mut h, Key::ArrowRight);
    }
    h.run_steps(3);
    screenshot(&mut h, "x-tour-2");
    let a = h.state_mut().analysis().clone();
    assert!(a.gaps.is_empty() && a.free_ends().count() == 0, "{} free", a.free_ends().count());
    assert!(!h.state_mut().document().trains.is_empty());
    h.get_by_label("Reprendre d'ici").click();
    h.run_steps(3);
    assert!(h.state().player.is_none() && h.state().layout.name == "Visite guidée");
    command(&mut h, Key::Z);
    assert_eq!(h.state().layout, mine);
}

#[test]
fn a_button_on_the_plan_sets_a_route() {
    let mut h = harness();
    h.state_mut().apply_template(Template::OvalWithPassingLoop);
    h.state_mut().set_mode(Mode::Operate);
    h.run_steps(4);
    h.state_mut().run.tool = operate::Tool::Buttons;
    let c = canvas_rect(&h).center();
    click_canvas(&mut h, c);
    assert_eq!(h.state().layout.control.buttons.len(), 1);
    let net = h.state_mut().network().clone();
    let turnouts: Vec<PartId> = net.nodes.iter().filter(|(_, n)| n.positions > 1).map(|(id, _)| *id).collect();
    for t in &turnouts {
        h.state_mut().throw_turnout(&net, *t);
    }
    h.run_steps(2);
    h.get_by_label("Mémoriser").click();
    h.run_steps(3);
    assert_eq!(h.state().layout.control.buttons[0].on.len(), turnouts.len());
    screenshot(&mut h, "x-route");
    let set = |h: &Harness<'_, RailApp>| turnouts.iter().map(|t| h.state().run.sim.position(*t)).collect::<Vec<_>>();
    assert!(set(&h).iter().all(|p| *p == 1));
    click_canvas(&mut h, c);
    assert!(set(&h).iter().all(|p| *p == 0), "off: back as it was");
    click_canvas(&mut h, c);
    assert!(set(&h).iter().all(|p| *p == 1));
    // dragged elsewhere
    let was = h.state().layout.control.buttons[0].at;
    drag(&mut h, c, c + egui::vec2(60.0, 40.0));
    let s = h.state();
    let by = s.layout.control.buttons[0].at - was;
    assert!((by.x * s.cam.scale - 60.0).abs() < 8.0 && (by.y * s.cam.scale + 40.0).abs() < 8.0, "{by:?}");
}

#[test]
fn colours_are_chosen_for_each_theme() {
    let mut h = harness();
    let ctx = h.ctx.clone();
    h.state_mut().settings.colors[0].insert("rails".into(), [200, 10, 20]);
    h.state_mut().apply_theme(&ctx);
    assert_eq!(h.state().pal.rail, Color32::from_rgb(200, 10, 20));
    h.state_mut().settings.dark = true;
    h.state_mut().apply_theme(&ctx);
    assert_eq!(h.state().pal.rail, theme::DARK.rail);
    h.state_mut().settings.dark = false;
    h.state_mut().apply_theme(&ctx);
    h.state_mut().edit_ui.prefs = true;
    h.run_steps(3);
    h.get_by_label("Couleurs du plan").click();
    h.run_steps(20);
    screenshot(&mut h, "x-prefs");
    h.get_by_label("Couleurs d'origine").click();
    h.run_steps(2);
    assert_eq!(h.state().pal.rail, theme::LIGHT.rail);
}

#[test]
fn the_mouse_follows_the_habits_chosen() {
    let mut h = harness();
    oval(&mut h);
    let ids: Vec<PartId> = h.state().layout.parts.iter().map(|p| p.id).collect();
    h.state_mut().settings.habits = Habits { click_adds: true, keep_selection: true, ..Default::default() };
    for id in &ids[..2] {
        let at = on_part(&h, *id, 60.0);
        click_canvas(&mut h, at);
    }
    assert_eq!(h.state().selection, ids[..2]);
    let c = canvas_rect(&h).center();
    click_canvas(&mut h, c);
    assert_eq!(h.state().selection.len(), 2);
    h.state_mut().settings.habits = Habits::default();
    click_canvas(&mut h, c);
    assert!(h.state().selection.is_empty());
}

#[test]
fn a_report_says_nothing_about_the_user() {
    let mut h = harness();
    oval(&mut h);
    let s = h.state_mut();
    s.settings.prices.insert("24188".into(), 4.2);
    s.settings.last_dir = Some("/Users/someone/trains".into());
    s.saving.file = Some("/Users/someone/trains/mine.json".into());
    s.report.open = true;
    let t = s.report_text();
    assert!(t.contains("Trix") && t.contains(env!("CARGO_PKG_VERSION")));
    assert!(!t.contains("someone") && !t.contains("4.2"), "{t}");
    h.run_steps(3);
    screenshot(&mut h, "x-report");
}

#[test]
fn older_settings_keep_their_easements() {
    let s: Settings =
        serde_json::from_str(r#"{"dark":false,"catalog":null,"last_dir":null,"no_easements":true}"#).unwrap();
    assert_eq!(s.ease(), model::flex::Ease::None);
    let mut s: Settings = serde_json::from_str(r#"{"dark":false,"catalog":null,"last_dir":null}"#).unwrap();
    assert_eq!(s.ease(), model::flex::Ease::Normal);
    s.ease = Some(model::flex::Ease::Long);
    let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.ease(), model::flex::Ease::Long);
}
