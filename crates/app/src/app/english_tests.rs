//! The interface in English and in German: no other language left on any screen.

use super::*;
use egui_kittest::Harness;

/// Every text painted in the last frame.
fn texts(h: &Harness<'_, RailApp>) -> Vec<String> {
    fn walk(s: &egui::Shape, out: &mut Vec<String>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    out
}

fn french(t: &str) -> bool {
    const WORDS: &str = " le la les un une des du au aux et ou pour sur avec dans sans par est sont vers cette ce ces \
                         voie voies pièce pièces droite droites courbe courbes aiguillage heurtoir gauche libre aucun \
                         aucune hauteur longueur largeur rayon pente cliquez glissez choisir retirer poser ajouter \
                         enregistrer ouvrir fermer nouveau tout toute toutes voiture voitures affichage réseau \
                         croisement couper gare bois planche ";
    const NAMES: [&str; 4] = ["Märklin", "Café", "Français", "Langue"];
    let mut t = t.to_owned();
    NAMES.iter().for_each(|n| t = t.replace(n, ""));
    t.chars().any(|c| "éèêàâçîïôùûœÉÈÊÀÇ«».,".contains(c) && c.is_alphabetic() || "«»".contains(c))
        || t.contains(" :")
        || t.to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .any(|w| !w.is_empty() && WORDS.contains(&format!(" {w} ")))
}

const SCREENS: &[&str] = &[
    "",
    "help",
    "showcase",
    "showcase,clearance,select",
    "showcase,heights",
    "showcase,drawing",
    "showcase,operate",
    "showcase,operate,dcc",
    "showcase,operate,analog",
    "showcase,operate,dcc,sheet",
    "showcase,operate,dcc,sheet-turnout",
    "showcase,operate,analog,sheet-turnout",
    "showcase,operate,dcc,sheet-signal",
    "showcase,operate,analog,sheet-signal",
    "showcase,order",
    "showcase,owned,order,shelf",
    "designer",
    "bend",
    "handlaid",
    "oval,shaping",
    "stock,stockwin",
    "loop,control",
    "turntable",
    "turntable-form",
    "traverser-form",
    "oval,decor",
    "prefs",
    "print",
    "rescale",
    "notes",
    "tables",
    "finder",
    "oval,finder",
    "examples",
    "report",
    "tour",
    "recording",
    "loop,route",
];

/// The texts of these screens that `wrong` finds fault with, and the screen.
fn left_over(wrong: fn(&str) -> bool) -> Vec<String> {
    let mut bad = std::collections::BTreeMap::new();
    for &spec in SCREENS {
        // tall, so that whole panels are painted
        let mut h = Harness::builder().with_size(UVec2::new(1500.0, 2600.0)).build_eframe(|cc| RailApp::new(cc));
        h.state_mut().demo(spec);
        h.run_steps(4);
        for t in texts(&h).into_iter().filter(|t| wrong(t)) {
            bad.entry(t).or_insert(spec);
        }
    }
    bad.iter().map(|(t, s)| format!("[{s}] {t}")).collect()
}

#[test]
fn no_french_is_left_in_english() {
    lang::set(lang::Lang::En);
    let list = left_over(french);
    assert!(list.is_empty(), "{} French texts:\n{}", list.len(), list.join("\n"));
}

/// French or English, or a plural left as it is written in the code.
fn not_german(t: &str) -> bool {
    const ENGLISH: &str = " the and of to with without for from is are this on track tracks piece pieces turnout \
                           turnouts curve straight click drag choose remove lay add save open close new all train \
                           trains coach length width height grade layout crossing cut wood board buffer \
                           lights speed direction find print view edit file help scenery heights build run \
                           order none free ends table layer layers block blocks feet inches ";
    const FRENCH: &str = " le la les une du au aux et ou pour sur avec dans sans par est sont vers voie voies \
                          pièce pièces droite courbe aiguillage heurtoir gauche libre aucun hauteur longueur \
                          largeur rayon pente cliquez choisir retirer poser ajouter enregistrer ouvrir fermer \
                          nouveau tout voiture affichage réseau croisement couper gare bois planche ";
    // languages, product ranges, and what is a German word too
    const NAMES: [&str; 7] = ["Français", "Langue", "English", "Language", "C-Track", "Café", "Block"];
    // the examples of XTrackCAD keep their titles, and reports are for the developers
    if ["Maerklin ", "Kato ", "railplan 0."].iter().any(|p| t.starts_with(p)) {
        return false;
    }
    let mut t = t.to_owned();
    NAMES.iter().for_each(|n| t = t.replace(n, ""));
    t.contains("[[")
        || t.contains(['«', '»', '”', 'é', 'è', 'ê', 'à'])
        || t.contains(" :")
        || t.to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .any(|w| !w.is_empty() && [ENGLISH, FRENCH].iter().any(|l| l.contains(&format!(" {w} "))))
}

#[test]
fn no_other_language_is_left_in_german() {
    lang::set(lang::Lang::De);
    let list = left_over(not_german);
    assert!(list.is_empty(), "{} texts not in German:\n{}", list.len(), list.join("\n"));
}

#[test]
fn changing_the_language_renames_what_is_still_untouched() {
    let mut h = Harness::builder().with_size(UVec2::new(1400.0, 900.0)).build_eframe(|cc| RailApp::new(cc));
    assert_eq!(h.state().layout.name, "Nouveau réseau");
    h.state_mut().set_lang(lang::Lang::En);
    h.run_steps(3);
    assert_eq!(h.state().layout.name, "New layout");
    assert!(texts(&h).iter().any(|t| t.contains("Start your layout")));
    h.state_mut().layout.name = "Saint-Rail".into();
    h.state_mut().set_lang(lang::Lang::Fr);
    h.run_steps(3);
    assert_eq!(h.state().layout.name, "Saint-Rail");
    assert!(texts(&h).iter().any(|t| t.contains("Commencez votre réseau")));
}

#[test]
fn exported_and_generated_texts_are_in_english_too() {
    lang::set(lang::Lang::En);
    let mut h = Harness::builder().with_size(UVec2::new(1500.0, 900.0)).build_eframe(|cc| RailApp::new(cc));
    h.state_mut().demo("showcase");
    h.run_steps(3);
    let app = h.state_mut();
    let svg = crate::export::layout_svg(&app.layout, &app.layout.analyze());
    let texts: Vec<&str> =
        svg.split("<text").skip(1).filter_map(|t| t.split_once('>')?.1.split_once("</text>")).map(|t| t.0).collect();
    assert!(texts.iter().any(|t| t.contains("m of track")) && texts.iter().any(|t| t.contains("full size")));
    let own = |t: &&&str| t.contains("track") || t.contains("size") || t.contains("Wood");
    for t in texts.iter().filter(own) {
        assert!(!french(t), "{t}");
    }
    for left in [true, false] {
        let mut l = Layout::default();
        let (a, b) = (Vec2::new(0.0, 0.0), Vec2::new(2000.0, 0.0));
        let ends = (Pose::new(a, std::f64::consts::PI), Pose::new(b, 0.0));
        let (d, at) = model::flex::flex_part("HO", &[geom::Segment::Line { a, b }], ends.0, ends.1);
        let id = l.add_part(&Arc::new(d), at);
        let shape = model::handlaid::Turnout { left, flip: false, number: 9.0 };
        let new = model::handlaid::add_turnout(&mut l, id, Vec2::new(500.0, 0.0), shape).unwrap();
        let d = l.def_of(l.part(new).unwrap()).description.clone();
        assert!(d.contains(if left { "turnout left 1:9 " } else { "turnout right 1:9 " }), "{d}");
    }
}
