//! The user's own track parts ("Mes pièces").
//!
//! A [`Design`] is a part type (straight, curve, turnout…) plus a few sizes; it
//! builds the [`PartDef`] geometry. Designs are kept in an ordinary XTrackCAD
//! parameter file in the user's data directory, so the parts load like any
//! other catalogue (and in XTrackCAD too). Each record is preceded by a
//! `#railplan-part {json}` comment holding its design, so it can be edited
//! again; XTrackCAD ignores comment lines.

use crate::{PartDef, PartKind, Route, classify, xtp_write};
use geom::{Pose, Segment, Vec2, wrap_angle};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};

/// Title of the catalogue (its `CONTENTS` line).
pub const TITLE: &str = "Mes pièces";
/// File name of the catalogue in the user's data directory.
pub const FILE_NAME: &str = "mes-pieces.xtp";
/// Comment line that carries a design, just before its `TURNOUT` record.
const MARK: &str = "#railplan-part ";

/// Where railplan keeps the user's own files: `RAILPLAN_DATA`, else the
/// platform data directory (`~/Library/Application Support/railplan`,
/// `$XDG_DATA_HOME/railplan` or `~/.local/share/railplan`, `%APPDATA%\railplan`).
pub fn user_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("RAILPLAN_DATA") {
        return Some(PathBuf::from(d));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|h| h.join("Library/Application Support/railplan"));
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("railplan"));
    }
    match std::env::var_os("XDG_DATA_HOME") {
        Some(d) if !d.is_empty() => Some(PathBuf::from(d).join("railplan")),
        _ => home.map(|h| h.join(".local/share/railplan")),
    }
}

/// The user's parts catalogue file (it may not exist yet).
pub fn user_catalog_path() -> Option<PathBuf> {
    user_dir().map(|d| d.join(FILE_NAME))
}

/// The kinds of part the designer can make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Straight,
    Curve,
    TurnoutLeft,
    TurnoutRight,
    Wye,
    ThreeWay,
    Crossing,
    DoubleSlip,
    CurvedLeft,
    CurvedRight,
    Bumper,
}

/// A size a part kind is defined by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Length,
    Radius,
    Radius2,
    Angle,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 11] = [
        ShapeKind::Straight,
        ShapeKind::Curve,
        ShapeKind::TurnoutLeft,
        ShapeKind::TurnoutRight,
        ShapeKind::Wye,
        ShapeKind::ThreeWay,
        ShapeKind::CurvedLeft,
        ShapeKind::CurvedRight,
        ShapeKind::Crossing,
        ShapeKind::DoubleSlip,
        ShapeKind::Bumper,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Straight => lang::tr!("Droite", "Straight", "Gerade"),
            ShapeKind::Curve => lang::tr!("Courbe", "Curve", "Bogen"),
            ShapeKind::TurnoutLeft => lang::tr!("Aiguillage gauche", "Left turnout", "Weiche links"),
            ShapeKind::TurnoutRight => lang::tr!("Aiguillage droit", "Right turnout", "Weiche rechts"),
            ShapeKind::Wye => lang::tr!("Aiguillage Y", "Y turnout", "Y-Weiche"),
            ShapeKind::ThreeWay => lang::tr!("Aiguillage triple", "Three-way turnout", "Dreiwegweiche"),
            ShapeKind::Crossing => lang::tr!("Croisement", "Crossing", "Kreuzung"),
            ShapeKind::DoubleSlip => lang::tr!("Traversée-jonction double", "Double slip", "DKW"),
            ShapeKind::CurvedLeft => lang::tr!("Aig. courbe gauche", "Curved left turnout", "Bogenweiche links"),
            ShapeKind::CurvedRight => lang::tr!("Aig. courbe droit", "Curved right turnout", "Bogenweiche rechts"),
            ShapeKind::Bumper => lang::tr!("Heurtoir", "Buffer stop", "Prellbock"),
        }
    }

    /// The sizes this kind uses, with their French label.
    pub fn fields(self) -> Vec<(Field, &'static str)> {
        use Field::*;
        match self {
            ShapeKind::Straight => vec![(Length, lang::tr!("Longueur", "Length", "Länge"))],
            ShapeKind::Bumper => vec![(Length, lang::tr!("Longueur", "Length", "Länge"))],
            ShapeKind::Curve => {
                vec![(Radius, lang::tr!("Rayon", "Radius", "Radius")), (Angle, lang::tr!("Angle", "Angle", "Winkel"))]
            }
            ShapeKind::TurnoutLeft | ShapeKind::TurnoutRight | ShapeKind::ThreeWay => vec![
                (
                    Length,
                    lang::tr!(
                        "Longueur de la voie droite",
                        "Length of the straight track",
                        "Länge des geraden Gleises"
                    ),
                ),
                (
                    Radius,
                    lang::tr!(
                        "Rayon de la déviation",
                        "Radius of the diverging track",
                        "Radius des abzweigenden Gleises"
                    ),
                ),
                (
                    Angle,
                    lang::tr!(
                        "Angle de la déviation",
                        "Angle of the diverging track",
                        "Winkel des abzweigenden Gleises"
                    ),
                ),
            ],
            ShapeKind::Wye => vec![
                (Radius, lang::tr!("Rayon de chaque branche", "Radius of each branch", "Radius jedes Zweigs")),
                (Angle, lang::tr!("Angle de chaque branche", "Angle of each branch", "Winkel jedes Zweigs")),
            ],
            ShapeKind::Crossing => vec![
                (Length, lang::tr!("Longueur", "Length", "Länge")),
                (Angle, lang::tr!("Angle de croisement", "Crossing angle", "Kreuzungswinkel")),
            ],
            ShapeKind::DoubleSlip => vec![
                (Length, lang::tr!("Longueur", "Length", "Länge")),
                (Angle, lang::tr!("Angle de croisement", "Crossing angle", "Kreuzungswinkel")),
                (Radius, lang::tr!("Rayon des jonctions", "Radius of the slips", "Radius der Verbindungsbögen")),
            ],
            ShapeKind::CurvedLeft | ShapeKind::CurvedRight => vec![
                (Radius, lang::tr!("Rayon intérieur", "Inner radius", "Innerer Radius")),
                (Radius2, lang::tr!("Rayon extérieur", "Outer radius", "Äußerer Radius")),
                (Angle, lang::tr!("Angle", "Angle", "Winkel")),
            ],
        }
    }

    fn mirrored(self) -> bool {
        matches!(self, ShapeKind::TurnoutRight | ShapeKind::CurvedRight)
    }
}

/// A part to make: its kind, its sizes (mm, degrees) and its names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub kind: ShapeKind,
    #[serde(default)]
    pub length: f64,
    #[serde(default)]
    pub radius: f64,
    #[serde(default)]
    pub radius2: f64,
    /// Degrees.
    #[serde(default)]
    pub angle: f64,
    pub scale: String,
    /// Manufacturer / track system; [`TITLE`] when left empty.
    #[serde(default)]
    pub system: String,
    #[serde(default)]
    pub article: String,
    /// Empty: the suggested description is used.
    #[serde(default)]
    pub description: String,
}

/// `188.3` → `188,3`, `360.0` → `360`.
fn num(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").unwrap_or(&s).replace('.', lang::point())
}

/// A name as it can stand in a record, where tabs and line breaks separate things.
fn one_line(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_owned()
}

impl Design {
    /// A part of this kind with sensible sizes for the scale (H0 sizes scaled by gauge).
    pub fn new(kind: ShapeKind, scale: &str) -> Design {
        let mut d = Design {
            kind,
            length: 0.0,
            radius: 0.0,
            radius2: 0.0,
            angle: 0.0,
            scale: scale.to_owned(),
            system: String::new(),
            article: String::new(),
            description: String::new(),
        };
        d.set_defaults();
        d
    }

    /// Reset the sizes to the defaults of the kind.
    pub fn set_defaults(&mut self) {
        let (length, radius, radius2, angle) = match self.kind {
            ShapeKind::Straight => (188.3, 0.0, 0.0, 0.0),
            ShapeKind::Curve => (0.0, 360.0, 0.0, 30.0),
            ShapeKind::TurnoutLeft | ShapeKind::TurnoutRight | ShapeKind::ThreeWay => (188.3, 437.5, 0.0, 24.3),
            ShapeKind::Wye => (0.0, 437.5, 0.0, 15.0),
            ShapeKind::Crossing => (188.3, 0.0, 0.0, 24.3),
            ShapeKind::DoubleSlip => (188.3, 284.3, 0.0, 24.3),
            ShapeKind::CurvedLeft | ShapeKind::CurvedRight => (0.0, 360.0, 437.5, 30.0),
            ShapeKind::Bumper => (77.5, 0.0, 0.0, 0.0),
        };
        let k = crate::gauge_mm(&self.scale) / 16.5;
        let round = |v: f64| (v * k * 10.0).round() / 10.0;
        self.length = round(length);
        self.radius = round(radius);
        self.radius2 = round(radius2);
        self.angle = angle;
    }

    pub fn value(&self, f: Field) -> f64 {
        match f {
            Field::Length => self.length,
            Field::Radius => self.radius,
            Field::Radius2 => self.radius2,
            Field::Angle => self.angle,
        }
    }

    pub fn value_mut(&mut self, f: Field) -> &mut f64 {
        match f {
            Field::Length => &mut self.length,
            Field::Radius => &mut self.radius,
            Field::Radius2 => &mut self.radius2,
            Field::Angle => &mut self.angle,
        }
    }

    /// A French description from the kind and sizes, e.g. `Courbe R=360 mm 30°`.
    pub fn suggested_description(&self) -> String {
        let (l, r, r2, a) = (num(self.length), num(self.radius), num(self.radius2), num(self.angle));
        match self.kind {
            ShapeKind::Straight => lang::trf!("Droite {l} mm", "Straight {l} mm", "Gerade {l} mm"),
            ShapeKind::Curve => lang::trf!("Courbe R={r} mm {a}°", "Curve R={r} mm {a}°", "Bogen R={r} mm {a}°"),
            ShapeKind::TurnoutLeft => {
                lang::trf!(
                    "Aiguillage gauche {l} mm R={r} mm {a}°",
                    "Left turnout {l} mm R={r} mm {a}°",
                    "Weiche links {l} mm R={r} mm {a}°"
                )
            }
            ShapeKind::TurnoutRight => {
                lang::trf!(
                    "Aiguillage droit {l} mm R={r} mm {a}°",
                    "Right turnout {l} mm R={r} mm {a}°",
                    "Weiche rechts {l} mm R={r} mm {a}°"
                )
            }
            ShapeKind::Wye => {
                lang::trf!("Aiguillage symétrique R={r} mm {a}°", "Y turnout R={r} mm {a}°", "Y-Weiche R={r} mm {a}°")
            }
            ShapeKind::ThreeWay => {
                lang::trf!(
                    "Aiguillage triple {l} mm R={r} mm {a}°",
                    "Three-way turnout {l} mm R={r} mm {a}°",
                    "Dreiwegweiche {l} mm R={r} mm {a}°"
                )
            }
            ShapeKind::Crossing => lang::trf!("Croisement {l} mm {a}°", "Crossing {l} mm {a}°", "Kreuzung {l} mm {a}°"),
            ShapeKind::DoubleSlip => {
                lang::trf!(
                    "Traversée-jonction double {l} mm R={r} mm {a}°",
                    "Double slip {l} mm R={r} mm {a}°",
                    "Doppelkreuzungsweiche {l} mm R={r} mm {a}°"
                )
            }
            ShapeKind::CurvedLeft => {
                lang::trf!(
                    "Aiguillage courbe gauche R={r}/{r2} mm {a}°",
                    "Curved left turnout R={r}/{r2} mm {a}°",
                    "Bogenweiche links R={r}/{r2} mm {a}°"
                )
            }
            ShapeKind::CurvedRight => {
                lang::trf!(
                    "Aiguillage courbe droit R={r}/{r2} mm {a}°",
                    "Curved right turnout R={r}/{r2} mm {a}°",
                    "Bogenweiche rechts R={r}/{r2} mm {a}°"
                )
            }
            ShapeKind::Bumper => lang::trf!("Heurtoir {l} mm", "Buffer stop {l} mm", "Prellbock {l} mm"),
        }
    }

    pub fn system_or_default(&self) -> String {
        let s = one_line(&self.system);
        if s.is_empty() { TITLE.to_owned() } else { s }
    }

    pub fn description_or_default(&self) -> String {
        let s = one_line(&self.description);
        if s.is_empty() { self.suggested_description() } else { s }
    }

    /// The description is the suggested one, in any language, or there is none: it follows the sizes.
    pub fn follows_sizes(&self) -> bool {
        let (now, own) = (lang::get(), one_line(&self.description));
        let suggested = |l| {
            lang::set(l);
            self.suggested_description() == own
        };
        let yes = own.is_empty() || lang::Lang::ALL.into_iter().any(|(l, _)| suggested(l));
        lang::set(now);
        yes
    }

    /// The catalogue key the part will have (as the parser makes it).
    pub fn id(&self) -> String {
        let article = one_line(&self.article);
        if article.is_empty() {
            format!("{}/{}", self.system_or_default(), self.description_or_default())
        } else {
            format!("{}/{article}", self.system_or_default())
        }
    }

    /// What is wrong with the sizes, in French, if anything.
    pub fn problem(&self) -> Option<String> {
        for (f, label) in self.kind.fields() {
            let v = self.value(f);
            if !v.is_finite() || v <= 0.0 {
                return Some(lang::trf!(
                    "{label} : indiquez une valeur positive",
                    "{label}: type a value above zero",
                    "{label}: Geben Sie einen Wert über null ein"
                ));
            }
        }
        let max_angle = match self.kind {
            ShapeKind::Curve => 180.0,
            ShapeKind::Crossing => 90.0,
            ShapeKind::Straight | ShapeKind::Bumper => f64::INFINITY,
            _ => 60.0,
        };
        if self.angle > max_angle {
            return Some(lang::trf!(
                "L'angle doit rester sous {}°",
                "The angle must stay under {}°",
                "Der Winkel muss unter {0}° bleiben",
                num(max_angle)
            ));
        }
        if self.kind.fields().iter().any(|(f, _)| *f == Field::Radius) && self.radius < 50.0 {
            return Some(
                lang::tr!(
                    "Le rayon est trop petit (50 mm au moins)",
                    "The radius is too small (at least 50 mm)",
                    "Der Radius ist zu klein (mindestens 50 mm)"
                )
                .into(),
            );
        }
        match self.kind {
            ShapeKind::CurvedLeft | ShapeKind::CurvedRight if self.radius2 < self.radius + 1.0 => Some(
                lang::tr!(
                    "Le rayon extérieur doit être plus grand que le rayon intérieur",
                    "The outer radius must be larger than the inner one",
                    "Der äußere Radius muss größer sein als der innere"
                )
                .into(),
            ),
            ShapeKind::DoubleSlip if slip_tangent(self.radius, self.angle) >= self.length / 2.0 - 1.0 => {
                let max = (self.length / 2.0 - 1.0) / (self.angle.to_radians() / 2.0).tan();
                Some(lang::trf!(
                    "Rayon des jonctions trop grand pour cette longueur (au plus {} mm)",
                    "Radius of the slips too large for this length (at most {} mm)",
                    "Radius der Verbindungsbögen zu groß für diese Länge (höchstens {0} mm)",
                    num(max.floor())
                ))
            }
            _ => None,
        }
    }

    /// The part, in its local frame: end 0 at the origin, track leaving along +x.
    pub fn build(&self) -> Result<PartDef, String> {
        if let Some(p) = self.problem() {
            return Err(p);
        }
        let (mut segments, mut ends, routes) = geometry(self);
        if self.kind.mirrored() {
            segments.iter_mut().for_each(|s| *s = mirror(s));
            ends.iter_mut().for_each(|e| *e = mirror_pose(e));
        }
        let kind = classify(ends.len(), &segments);
        let routes = routes
            .into_iter()
            .map(|(name, segments)| Route { name: name.to_owned(), segments: segments.to_vec() })
            .collect();
        Ok(PartDef {
            mover: None,
            id: self.id(),
            scale: self.scale.clone(),
            system: self.system_or_default(),
            description: self.description_or_default(),
            article: one_line(&self.article),
            category: category(kind).to_owned(),
            kind,
            segments,
            routes,
            ends,
        })
    }
}

fn category(kind: PartKind) -> &'static str {
    kind.label()
}

/// Distance from the crossing centre to where a slip curve leaves the straight.
fn slip_tangent(radius: f64, angle_deg: f64) -> f64 {
    radius * (angle_deg.to_radians() / 2.0).tan()
}

/// An arc leaving `(x, 0)` along +x and turning left by `a` radians; with its end pose.
fn left_arc(x: f64, r: f64, a: f64) -> (Segment, Pose) {
    let seg = Segment::Arc { center: Vec2::new(x, r), radius: r, start: -FRAC_PI_2, sweep: a };
    (seg, Pose::new(Vec2::new(x + r * a.sin(), r * (1.0 - a.cos())), wrap_angle(a)))
}

fn mirror(s: &Segment) -> Segment {
    let m = |p: Vec2| Vec2::new(p.x, -p.y);
    match *s {
        Segment::Line { a, b } => Segment::Line { a: m(a), b: m(b) },
        Segment::Arc { center, radius, start, sweep } => {
            Segment::Arc { center: m(center), radius, start: wrap_angle(-(start + sweep)), sweep }
        }
    }
}

fn mirror_pose(p: &Pose) -> Pose {
    Pose::new(Vec2::new(p.pos.x, -p.pos.y), wrap_angle(-p.heading))
}

type Geometry = (Vec<Segment>, Vec<Pose>, Vec<(&'static str, &'static [usize])>);

/// Segments, ends and routes of the left-handed version of a design.
fn geometry(d: &Design) -> Geometry {
    let start = Pose::new(Vec2::ZERO, PI);
    let a = d.angle.to_radians();
    let line = |p: Vec2, q: Vec2| Segment::Line { a: p, b: q };
    let straight = |l: f64| (line(Vec2::ZERO, Vec2::new(l, 0.0)), Pose::new(Vec2::new(l, 0.0), 0.0));
    match d.kind {
        ShapeKind::Straight => {
            let (s, e) = straight(d.length);
            (vec![s], vec![start, e], vec![(lang::tr!("Normal", "Normal", "Normal"), &[0])])
        }
        ShapeKind::Bumper => {
            let (s, _) = straight(d.length);
            (vec![s], vec![start], vec![(lang::tr!("Normal", "Normal", "Normal"), &[0])])
        }
        ShapeKind::Curve => {
            let (s, e) = left_arc(0.0, d.radius, a);
            (vec![s], vec![start, e], vec![(lang::tr!("Normal", "Normal", "Normal"), &[0])])
        }
        ShapeKind::TurnoutLeft | ShapeKind::TurnoutRight => {
            let (s, e1) = straight(d.length);
            let (c, e2) = left_arc(0.0, d.radius, a);
            (vec![s, c], vec![start, e1, e2], vec![(lang::tr!("Normal", "Normal", "Normal"), &[0]), ("Reverse", &[1])])
        }
        ShapeKind::Wye => {
            let (c, e1) = left_arc(0.0, d.radius, a);
            (vec![c, mirror(&c)], vec![start, e1, mirror_pose(&e1)], vec![("Left", &[0]), ("Right", &[1])])
        }
        ShapeKind::ThreeWay => {
            let (s, e1) = straight(d.length);
            let (c, e2) = left_arc(0.0, d.radius, a);
            (
                vec![s, c, mirror(&c)],
                vec![start, e1, e2, mirror_pose(&e2)],
                vec![(lang::tr!("Normal", "Normal", "Normal"), &[0]), ("Left", &[1]), ("Right", &[2])],
            )
        }
        ShapeKind::CurvedLeft | ShapeKind::CurvedRight => {
            // the outer (wider) curve is the through route
            let (outer, e1) = left_arc(0.0, d.radius2, a);
            let (inner, e2) = left_arc(0.0, d.radius, a);
            (
                vec![outer, inner],
                vec![start, e1, e2],
                vec![(lang::tr!("Normal", "Normal", "Normal"), &[0]), ("Reverse", &[1])],
            )
        }
        ShapeKind::Crossing | ShapeKind::DoubleSlip => {
            let l = d.length;
            let c = Vec2::new(l / 2.0, 0.0);
            let dir = Vec2::from_angle(a);
            let (b0, b1) = (c - dir * (l / 2.0), c + dir * (l / 2.0));
            let ends =
                vec![start, Pose::new(Vec2::new(l, 0.0), 0.0), Pose::new(b0, wrap_angle(a + PI)), Pose::new(b1, a)];
            if d.kind == ShapeKind::Crossing {
                let segs = vec![line(Vec2::ZERO, Vec2::new(l, 0.0)), line(b0, b1)];
                return (segs, ends, vec![(lang::tr!("Normal", "Normal", "Normal"), &[0, 1])]);
            }
            // each straight is cut where the slip curves leave it
            let t = slip_tangent(d.radius, d.angle);
            let (a1, a2) = (c - Vec2::new(t, 0.0), c + Vec2::new(t, 0.0));
            let (q1, q2) = (c - dir * t, c + dir * t);
            let (slip1, _) = left_arc(a1.x, d.radius, a);
            let Segment::Arc { center, radius, start: s0, sweep } = slip1 else { unreachable!() };
            // the other slip is the first one turned half a turn about the centre
            let slip2 = Segment::Arc { center: c * 2.0 - center, radius, start: wrap_angle(s0 + PI), sweep };
            let segs = vec![
                line(Vec2::ZERO, a1),
                line(a1, a2),
                line(a2, Vec2::new(l, 0.0)),
                line(b0, q1),
                line(q1, q2),
                line(q2, b1),
                slip1,
                slip2,
            ];
            let routes: Vec<(&str, &[usize])> =
                vec![("Cross1", &[0, 1, 2]), ("Cross2", &[3, 4, 5]), ("Slip1", &[0, 6, 5]), ("Slip2", &[3, 7, 2])];
            (segs, ends, routes)
        }
    }
}

/// The user's parts file: the designs, plus any record it holds that railplan
/// did not write (kept as they are).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CustomFile {
    pub designs: Vec<Design>,
    pub foreign: Vec<String>,
}

impl CustomFile {
    pub fn parse(text: &str) -> CustomFile {
        let mut file = CustomFile::default();
        let mut mark: Option<&str> = None; // the line that holds the design of the next record
        let mut record: Option<(bool, String)> = None; // (written by railplan, text)
        for line in text.lines() {
            if let Some((ours, buf)) = record.as_mut() {
                if !*ours {
                    buf.push_str(line);
                    buf.push('\n');
                }
                if line.trim() == "END" {
                    let (ours, buf) = record.take().unwrap_or_default();
                    if !ours {
                        file.foreign.push(buf);
                    }
                }
                continue;
            }
            if line.starts_with(MARK) {
                mark = Some(line);
            } else if line.starts_with("TURNOUT") {
                let mark = mark.take();
                let design = mark
                    .and_then(|m| serde_json::from_str::<Design>(m[MARK.len()..].trim()).ok())
                    .filter(|d| d.build().is_ok());
                match design {
                    Some(mut d) => {
                        if d.description.trim().is_empty() {
                            // the name it was given, whatever the language is now
                            let title = crate::tokenize(line).into_iter().nth(2).unwrap_or_default();
                            d.description = title.split('\t').nth(1).unwrap_or_default().to_owned();
                        }
                        file.designs.push(d);
                        record = Some((true, String::new()));
                    }
                    // not ours, or no longer possible to make: kept as it stands
                    None => {
                        let mark = mark.map(|m| format!("{m}\n")).unwrap_or_default();
                        record = Some((false, format!("{mark}{line}\n")));
                    }
                }
            }
        }
        file
    }

    /// Read the file; a missing or unreadable file is an empty one.
    pub fn load(path: &Path) -> std::io::Result<CustomFile> {
        match std::fs::read(path) {
            Ok(b) => Ok(CustomFile::parse(&crate::decode(&b))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(CustomFile::default()),
            // it holds pieces that saving over it would lose
            Err(e) => Err(e),
        }
    }

    /// The text of the parameter file.
    pub fn to_xtp(&self) -> String {
        let mut out = format!(
            "# {TITLE} : pièces de voie créées avec railplan (Fichier > Créer une pièce…).\n\
             # Format XTrackCAD : ce fichier peut aussi être chargé dans XTrackCAD.\n\
             CONTENTS {TITLE}\n"
        );
        for d in &self.designs {
            let Ok(def) = d.build() else { continue };
            out.push_str(&format!("SUBCONTENTS {}\n", def.category));
            out.push_str(MARK);
            out.push_str(&serde_json::to_string(d).unwrap_or_default());
            out.push('\n');
            out.push_str(&xtp_write::part_record(&def));
        }
        for f in &self.foreign {
            out.push_str(f);
        }
        out
    }

    /// Write the file, creating its directory if needed.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, self.to_xtp()).map_err(|e| e.to_string())
    }

    pub fn find(&self, id: &str) -> Option<&Design> {
        self.designs.iter().find(|d| d.id() == id)
    }

    /// Add a design, or replace the one with id `replacing`. Fails if the
    /// design does not build or another part already has its id.
    pub fn upsert(&mut self, mut design: Design, replacing: Option<&str>) -> Result<PartDef, String> {
        let def = design.build()?;
        // the part is known by its description: it must not change with the language
        design.description = def.description.clone();
        let slot = replacing.and_then(|r| self.designs.iter().position(|d| d.id() == r));
        if self.designs.iter().enumerate().any(|(i, d)| Some(i) != slot && d.id() == def.id) {
            return Err(lang::tr!(
                "Une de vos pièces porte déjà ce nom et ce numéro",
                "One of your pieces already has this name and number",
                "Eines Ihrer Teile hat schon diesen Namen und diese Nummer"
            )
            .into());
        }
        match slot {
            Some(i) => self.designs[i] = design,
            None => self.designs.push(design),
        }
        Ok(def)
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let n = self.designs.len();
        self.designs.retain(|d| d.id() != id);
        self.designs.len() != n
    }

    /// Number of parts the file will hold.
    pub fn len(&self) -> usize {
        self.designs.len() + self.foreign.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalog, parse_xtp};
    use geom::angle_diff;

    fn design(kind: ShapeKind) -> Design {
        let mut d = Design::new(kind, "HO");
        d.article = format!("{kind:?}");
        d
    }

    fn same_segment(s: &Segment, t: &Segment) -> bool {
        let near = |u: Vec2, v: Vec2| u.distance(v) < 1e-3;
        let ends_match = (near(s.start_point(), t.start_point()) && near(s.end_point(), t.end_point()))
            || (near(s.start_point(), t.end_point()) && near(s.end_point(), t.start_point()));
        let mid = |x: &Segment| x.point_at(x.length() / 2.0);
        ends_match && near(mid(s), mid(t)) && (s.length() - t.length()).abs() < 1e-3
    }

    /// The part a design builds, and the same part after writing and parsing the file.
    fn round_trip(d: &Design) -> (PartDef, PartDef) {
        let built = d.build().unwrap();
        let file = CustomFile { designs: vec![d.clone()], foreign: vec![] };
        let cat = parse_xtp(&file.to_xtp(), FILE_NAME).unwrap();
        assert_eq!(cat.name, TITLE);
        assert!(cat.skipped.is_empty(), "{:?}", cat.skipped);
        assert_eq!(cat.parts.len(), 1);
        (built, cat.parts[0].clone())
    }

    #[test]
    fn every_kind_survives_the_parameter_file() {
        for kind in ShapeKind::ALL {
            let d = design(kind);
            let (a, b) = round_trip(&d);
            assert_eq!(a.id, b.id, "{kind:?}");
            assert_eq!(
                (&a.system, &a.description, &a.article, &a.scale),
                (&b.system, &b.description, &b.article, &b.scale)
            );
            assert_eq!(a.kind, b.kind, "{kind:?}");
            assert_eq!(a.category, b.category, "{kind:?}");
            assert_eq!(a.ends.len(), b.ends.len(), "{kind:?}");
            for (x, y) in a.ends.iter().zip(&b.ends) {
                assert!(x.pos.distance(y.pos) < 1e-3, "{kind:?}: end {x:?} came back as {y:?}");
                assert!(angle_diff(x.heading, y.heading) < 1e-6, "{kind:?}: end {x:?} came back as {y:?}");
            }
            assert_eq!(a.routes, b.routes, "{kind:?}");
            assert_eq!(a.segments.len(), b.segments.len(), "{kind:?}");
            for (s, t) in a.segments.iter().zip(&b.segments) {
                assert!(same_segment(s, t), "{kind:?}: {s:?} came back as {t:?}");
            }
            assert!((a.length() - b.length()).abs() < 1e-3);
        }
    }

    /// Every route joins two ends (one for a bumper) through connected segments.
    #[test]
    fn routes_join_ends() {
        let near = |u: Vec2, v: Vec2| u.distance(v) < 1e-6;
        for kind in ShapeKind::ALL {
            let p = design(kind).build().unwrap();
            for r in &p.routes {
                let mut chains: Vec<Vec<Vec2>> = Vec::new();
                for &i in &r.segments {
                    let s = &p.segments[i];
                    chains.push(vec![s.start_point(), s.end_point()]);
                }
                // every segment end is an end of the part or meets another segment of the route
                for (i, c) in chains.iter().enumerate() {
                    for &pt in c {
                        let at_end = p.ends.iter().any(|e| near(e.pos, pt));
                        let joined = chains.iter().enumerate().any(|(j, d)| j != i && d.iter().any(|&q| near(q, pt)));
                        let bumper_tip = p.ends.len() == 1;
                        assert!(at_end || joined || bumper_tip, "{kind:?} route {}: loose point {pt:?}", r.name);
                    }
                }
            }
            // each end's heading points out of the part, along its track
            for e in &p.ends {
                let seg = p.segments.iter().find(|s| near(s.start_point(), e.pos) || near(s.end_point(), e.pos));
                let seg = seg.unwrap_or_else(|| panic!("{kind:?}: end {e:?} has no track"));
                let (inside, dir) = if near(seg.start_point(), e.pos) {
                    let (_, t) = seg.point_and_tangent_at(0.0);
                    (seg.point_at(1.0), t * -1.0)
                } else {
                    let (_, t) = seg.point_and_tangent_at(seg.length());
                    (seg.point_at(seg.length() - 1.0), t)
                };
                assert!(angle_diff(dir.angle(), e.heading) < 1e-6, "{kind:?}: end {e:?}");
                assert!((e.pos - inside).dot(Vec2::from_angle(e.heading)) > 0.0);
            }
        }
    }

    #[test]
    fn shapes_have_the_expected_geometry() {
        let curve = design(ShapeKind::Curve).build().unwrap();
        assert_eq!(curve.kind, PartKind::Curve);
        assert!((curve.ends[1].heading - 30f64.to_radians()).abs() < 1e-9);
        assert!((curve.ends[1].pos.x - 180.0).abs() < 1e-9 && curve.ends[1].pos.y > 0.0, "bends left");

        let right = design(ShapeKind::TurnoutRight).build().unwrap();
        assert_eq!(right.kind, PartKind::Turnout);
        assert!(right.ends[2].pos.y < 0.0, "diverges right");
        assert_eq!(right.routes.len(), 2);

        let three = design(ShapeKind::ThreeWay).build().unwrap();
        assert_eq!((three.ends.len(), three.routes.len()), (4, 3));
        assert_eq!(three.kind, PartKind::Turnout);

        let x = design(ShapeKind::Crossing).build().unwrap();
        assert_eq!(x.kind, PartKind::Crossing);
        assert!(x.segments.iter().all(|s| (s.length() - 188.3).abs() < 1e-9));

        let slip = design(ShapeKind::DoubleSlip).build().unwrap();
        assert_eq!((slip.ends.len(), slip.routes.len(), slip.segments.len()), (4, 4, 8));

        let bumper = design(ShapeKind::Bumper).build().unwrap();
        assert_eq!((bumper.kind, bumper.ends.len()), (PartKind::Bumper, 1));

        let curved = design(ShapeKind::CurvedRight).build().unwrap();
        assert_eq!(curved.min_radius(), Some(360.0));
        assert!(curved.ends[1].pos.y < 0.0 && curved.ends[2].pos.y < 0.0);
        assert!(curved.ends[2].pos.distance(Vec2::new(0.0, -437.5)) < 437.5, "inner track inside the outer one");
    }

    #[test]
    fn same_geometry_as_trix_parts() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let trix = Catalog::load(&path).unwrap();
        let curve = trix.parts.iter().find(|p| p.article == "62130").unwrap();
        let mine = design(ShapeKind::Curve).build().unwrap();
        for (a, b) in curve.ends.iter().zip(&mine.ends) {
            assert!(a.pos.distance(b.pos) < 0.01 && angle_diff(a.heading, b.heading) < 1e-6);
        }
        let x = trix.parts.iter().find(|p| p.article == "62640").unwrap();
        let mine = design(ShapeKind::Crossing).build().unwrap();
        // same ends, the crossing line drawn the other way
        let mut theirs: Vec<Vec2> = x.ends.iter().map(|e| Vec2::new(e.pos.x, -e.pos.y)).collect();
        theirs.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut ours: Vec<Vec2> = mine.ends.iter().map(|e| e.pos).collect();
        ours.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (a, b) in theirs.iter().zip(&ours) {
            assert!(a.distance(*b) < 0.05, "{a:?} {b:?}");
        }
    }

    #[test]
    fn descriptions_are_french() {
        assert_eq!(design(ShapeKind::Curve).suggested_description(), "Courbe R=360 mm 30°");
        assert_eq!(design(ShapeKind::Straight).suggested_description(), "Droite 188,3 mm");
        assert_eq!(
            design(ShapeKind::TurnoutLeft).suggested_description(),
            "Aiguillage gauche 188,3 mm R=437,5 mm 24,3°"
        );
        // N scale: sizes follow the gauge
        let n = Design::new(ShapeKind::Straight, "N");
        assert!((n.length - 102.7).abs() < 0.01, "{}", n.length);
    }

    #[test]
    fn bad_sizes_are_explained() {
        let mut d = design(ShapeKind::Curve);
        d.radius = 0.0;
        assert!(d.build().unwrap_err().contains("Rayon"));
        let mut d = design(ShapeKind::CurvedLeft);
        d.radius2 = 300.0;
        assert!(d.problem().unwrap().contains("extérieur"));
        let mut d = design(ShapeKind::DoubleSlip);
        d.radius = 1000.0;
        assert!(d.problem().unwrap().contains("trop grand"));
    }

    #[test]
    fn file_keeps_designs_edits_and_foreign_records() {
        let foreign = "TURNOUT HO \"Other\tStraight 100mm\t1\"\n\tP \"Normal\" 1\n\tE 0.000000 0.000000 270.000000\n\tE 3.937008 0.000000 90.000000\n\tS 0 0.000000 0.000000 0.000000 3.937008 0.000000\n\tEND\n";
        let mut file = CustomFile { designs: vec![], foreign: vec![foreign.to_owned()] };
        let a = file.upsert(design(ShapeKind::Straight), None).unwrap();
        file.upsert(design(ShapeKind::Curve), None).unwrap();
        assert!(file.upsert(design(ShapeKind::Curve), None).is_err(), "same id twice");
        let mut longer = design(ShapeKind::Straight);
        longer.length = 250.0;
        longer.description = "Ma droite \"spéciale\"".into();
        file.upsert(longer.clone(), Some(&a.id)).unwrap();

        let text = file.to_xtp();
        let back = CustomFile::parse(&text);
        assert_eq!(back, file);
        let cat = parse_xtp(&text, FILE_NAME).unwrap();
        assert_eq!(cat.parts.len(), 3);
        let p = cat.part(&longer.id()).unwrap();
        assert_eq!(p.description, "Ma droite \"spéciale\"");
        assert!((p.length() - 250.0).abs() < 1e-3);
        assert_eq!(p.category, "Droites");

        let mut back = back;
        assert!(back.remove(&longer.id()));
        assert_eq!(back.len(), 2);
        let dir = std::env::temp_dir().join(format!("railplan-custom-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        back.save(&path).unwrap();
        assert_eq!(CustomFile::load(&path).unwrap(), back);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_name_with_a_tab_or_a_line_break_is_found_again() {
        let mut d = design(ShapeKind::Straight);
        (d.system, d.article, d.description) = ("A\tB".into(), "".into(), "une\tvoie\nneuve".into());
        let (a, b) = round_trip(&d);
        assert_eq!((a.id, a.description), (b.id, b.description));
    }

    #[test]
    fn a_design_that_cannot_be_built_any_more_is_kept() {
        let mut d = design(ShapeKind::Curve);
        let text = CustomFile { designs: vec![d.clone()], foreign: vec![] }.to_xtp();
        d.radius = 20.0;
        let old = text.replace("\"radius\":360.0", "\"radius\":20.0");
        assert_ne!(old, text);
        let mut file = CustomFile::parse(&old);
        file.upsert(design(ShapeKind::Straight), None).unwrap();
        assert_eq!(parse_xtp(&file.to_xtp(), FILE_NAME).unwrap().parts.len(), 2);
    }
}
