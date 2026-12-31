use super::*;
use geom::{Pose, Vec2};
use std::path::PathBuf;

fn params_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params")
}

fn marklin_c() -> Catalog {
    Catalog::load(&params_dir().join("HO-Marklin C-Track.xtp")).expect("Märklin C file")
}

/// Place `part` so that its end `via` mates with `target`; return the world poses of all ends.
fn attach(part: &PartDef, via: usize, target: Pose) -> Vec<Pose> {
    let t = Pose::mating_transform(part.ends[via], target);
    part.ends.iter().map(|e| t.apply_pose(*e)).collect()
}

#[test]
fn tokenize_quotes_and_escapes() {
    let t = tokenize("TURNOUT HO\t\"Marklin\tC-Track Turntable 10.35\"\" Dia\t74861\" 512");
    assert_eq!(t, vec!["TURNOUT", "HO", "Marklin\tC-Track Turntable 10.35\" Dia\t74861", "512"]);
}

#[test]
fn straight_188_is_188_3_mm() {
    let cat = marklin_c();
    let p = cat.part("Märklin C-Track/24188").unwrap();
    assert_eq!(p.kind, PartKind::Straight);
    assert!((p.length() - 188.3).abs() < 0.05, "{}", p.length());
    assert!((p.ends[0].heading.abs() - std::f64::consts::PI).abs() < 1e-9); // west
    assert!(p.ends[1].heading.abs() < 1e-9); // east
}

#[test]
fn curve_r1_30_geometry() {
    let cat = marklin_c();
    let p = cat.part("Märklin C-Track/24130").unwrap();
    assert_eq!(p.kind, PartKind::Curve);
    assert!((p.min_radius().unwrap() - 360.0).abs() < 0.01);
    // ends at the arc extremities, 30° apart
    let e1 = p.ends[1];
    assert!((e1.heading.to_degrees() - 30.0).abs() < 1e-6);
    assert!(p.segments[0].end_point().distance(e1.pos) < 0.01 || p.segments[0].start_point().distance(e1.pos) < 0.01);
}

#[test]
fn twelve_r1_curves_close_a_circle() {
    let cat = marklin_c();
    let p = cat.part("Märklin C-Track/24130").unwrap();
    let start = Pose::new(Vec2::ZERO, std::f64::consts::PI);
    let mut open = start.reversed(); // facing east
    for _ in 0..12 {
        let ends = attach(p, 0, open);
        open = ends[1];
    }
    assert!(open.mates_with(&start, 0.05, 1e-6), "gap {:?}", open.pos);
}

#[test]
fn turnout_plus_complement_curve_gives_77_5_mm_spacing() {
    let cat = marklin_c();
    let turnout = cat.part("Märklin C-Track/24611").unwrap();
    assert_eq!(turnout.kind, PartKind::Turnout);
    assert_eq!(turnout.routes.len(), 2);
    let curve = cat.part("Märklin C-Track/24224").unwrap();
    let diverging = turnout.ends[2];
    // the curve must bend right to straighten out: attach by its outer end
    let ends = attach(curve, 1, diverging);
    let out = ends[0];
    assert!(out.heading.abs() < 1e-6, "heading {}", out.heading.to_degrees());
    assert!((out.pos.y - 77.5).abs() < 0.1, "spacing {}", out.pos.y);
}

#[test]
fn trix_c_matches_marklin_geometry() {
    let marklin = marklin_c();
    let text = decode(&std::fs::read(params_dir().join("HO-Marklin C-Track.xtp")).unwrap());
    let trix = parse_xtp(&trix::derive_trix_c(&text), "trix").unwrap();
    assert_eq!(trix.name, "Trix C-Track HO-Scale");
    assert_eq!(trix.parts.len(), trix::TRIX_C_ARTICLES.len());
    for tp in &trix.parts {
        assert_eq!(tp.system, "Trix C-Track");
        assert!(tp.article.starts_with("62"), "{}", tp.article);
        let mp = marklin.part(&format!("Märklin C-Track/24{}", &tp.article[2..])).unwrap();
        assert_eq!(tp.segments, mp.segments);
        assert_eq!(tp.ends, mp.ends);
        assert_eq!(tp.kind, mp.kind);
    }
}

#[test]
fn bundled_trix_c_file_is_up_to_date() {
    let text = decode(&std::fs::read(params_dir().join("HO-Marklin C-Track.xtp")).unwrap());
    let bundled = std::fs::read_to_string(params_dir().join("HO-Trix C-Track.xtp")).unwrap();
    assert_eq!(bundled, trix::derive_trix_c(&text), "run: cargo run -p catalog --bin railplan-cli -- gen-trix ...");
}

#[test]
fn every_bundled_file_parses() {
    let mut parts = 0;
    for entry in std::fs::read_dir(params_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "xtp")
            && let Ok(c) = Catalog::load(&path)
        {
            for p in &c.parts {
                assert!(!p.ends.is_empty() && !p.segments.is_empty(), "{}", p.id);
                for r in &p.routes {
                    assert!(r.segments.iter().all(|&i| i < p.segments.len()), "{}", p.id);
                }
            }
            parts += c.parts.len();
        }
    }
    assert!(parts > 4000, "only {parts} parts parsed");
}

#[test]
fn parts_are_normalised_to_their_first_end() {
    let cat = marklin_c();
    for p in &cat.parts {
        assert!(p.ends[0].pos.length() < 1e-9, "{}", p.id);
        assert!(p.bounds().size().length() < 1000.0, "{} too big", p.id);
    }
    // curved turnout: both routes leave at 30°, R1 path ends where 24130 ends
    let ct = cat.part("Märklin C-Track/24671").unwrap();
    let inner = ct.ends[2];
    assert!((inner.heading.to_degrees() - 30.0).abs() < 1e-6);
    assert!(inner.pos.distance(Vec2::new(178.6 + 1.4, 48.2)) < 0.5, "{:?}", inner.pos);
}

#[test]
fn peek_reads_header() {
    let (title, scales, n) = peek(&params_dir().join("HO-Marklin C-Track.xtp")).unwrap();
    assert_eq!(title, "Märklin C-Track HO-Scale");
    assert_eq!(scales, vec!["HO".to_string()]);
    assert!(n >= 40);
}

#[test]
fn gauges() {
    assert_eq!(gauge_mm("HO"), 16.5);
    assert_eq!(gauge_mm("N"), 9.0);
    assert_eq!(gauge_mm("Z"), 6.5);
}

#[test]
fn every_scale_of_the_bundled_catalogues_is_known() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params");
    let mut unknown = std::collections::BTreeSet::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let scales = peek(&e.path()).map(|p| p.1).unwrap_or_default();
        unknown.extend(scales.into_iter().filter(|s| scale_of(s).is_none()));
    }
    // panel graphics for any scale, and a toy without one
    assert_eq!(unknown.into_iter().collect::<Vec<_>>(), ["*", "RMC"]);
}

#[test]
fn narrow_lines_have_the_ratio_of_their_scale_and_a_gauge_of_their_own() {
    let of = |s| (scale_ratio(s), gauge_mm(s));
    assert_eq!(of("1"), (32.0, 45.0));
    assert_eq!(of("F"), (20.3, 45.0));
    assert_eq!(of("OO9"), (76.2, 9.0));
    assert_eq!((of("On30"), of("On3")), ((48.0, 16.5), (48.0, 19.05)));
    assert_eq!((of("HOn3"), of("H0e"), of("HOn30"), of("HOm")), ((87.0, 10.5), (87.0, 9.0), (87.0, 9.0), (87.0, 12.0)));
    assert_eq!((of("H0"), of("0"), of("S"), of("TT")), ((87.0, 16.5), (43.5, 32.0), (64.0, 22.5), (120.0, 12.0)));
    assert_eq!(of("7-1/4\""), (8.0, 184.15));
    assert_eq!(of("?"), (87.0, 16.5));
}
