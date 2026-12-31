//! Ready-made starting layouts for C-track systems (Trix C, Märklin C).
//!
//! Parts are looked up by the last three digits of their article number,
//! which are shared by both systems (62188 / 24188 → "188").

use crate::{Layout, PartId};
use catalog::PartDef;
use geom::{Pose, Vec2};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    /// R1 oval.
    Oval,
    /// R1 oval with a dead-end siding inside.
    OvalWithSiding,
    /// R1 oval with a passing loop (two trains can cross).
    OvalWithPassingLoop,
}

impl Template {
    pub const ALL: [Template; 3] = [Template::Oval, Template::OvalWithSiding, Template::OvalWithPassingLoop];

    pub fn title_fr(self) -> &'static str {
        match self {
            Template::Oval => lang::tr!("Ovale simple", "Simple oval", "Einfaches Oval"),
            Template::OvalWithSiding => lang::tr!("Ovale + voie de garage", "Oval + siding", "Oval + Abstellgleis"),
            Template::OvalWithPassingLoop => {
                lang::tr!("Ovale + voie d'évitement", "Oval + passing loop", "Oval + Ausweichgleis")
            }
        }
    }

    pub fn description_fr(self) -> &'static str {
        match self {
            Template::Oval => {
                lang::tr!(
                    "Le classique : rayon R1, environ 150 × 76 cm.",
                    "The classic: radius R1, about 150 × 76 cm.",
                    "Der Klassiker: Radius R1, etwa 150 × 76 cm."
                )
            }
            Template::OvalWithSiding => lang::tr!(
                "Un aiguillage et une voie en impasse pour garer un train.",
                "One turnout and a dead-end track to park a train.",
                "Eine Weiche und ein Stumpfgleis zum Abstellen eines Zuges."
            ),
            Template::OvalWithPassingLoop => lang::tr!(
                "Deux aiguillages : deux trains peuvent se croiser.",
                "Two turnouts: two trains can pass each other.",
                "Zwei Weichen: Zwei Züge können einander ausweichen."
            ),
        }
    }
}

struct Chain<'l> {
    layout: &'l mut Layout,
    at: Pose,
}

impl Chain<'_> {
    fn put(&mut self, def: &Arc<PartDef>, via: usize, exit: usize) -> PartId {
        let id = self.layout.attach_part(def, via, self.at);
        self.at = self.layout.world_end(id, exit).expect("exit end exists");
        id
    }
    fn repeat(&mut self, def: &Arc<PartDef>, n: usize) {
        for _ in 0..n {
            self.put(def, 0, 1);
        }
    }
}

/// Replace the layout's track with a template, centred on the table. The scenery stays; nothing
/// changes when a piece is missing.
/// `part("188")` must return the C-track part whose article ends in 188.
pub fn build(
    layout: &mut Layout,
    template: Template,
    part: impl Fn(&str) -> Option<Arc<PartDef>>,
) -> Result<(), String> {
    let get = |k: &str| {
        part(k).ok_or_else(|| {
            lang::trf!(
                "pièce …{k} introuvable dans le catalogue",
                "piece …{k} not found in the catalogue",
                "Teil …{k} nicht im Katalog gefunden"
            )
        })
    };
    let straight = get("188")?;
    let curve = get("130")?;
    // every piece is looked up before anything is taken away
    let more = |names: &[&str]| names.iter().map(|k| get(k)).collect::<Result<Vec<_>, _>>();
    let special = more(match template {
        Template::Oval => &[],
        Template::OvalWithSiding => &["611", "224", "977"],
        Template::OvalWithPassingLoop => &["611", "612", "224", "172"],
    })?;
    layout.clear_track();
    let mut c = Chain { layout, at: Pose::new(Vec2::ZERO, 0.0) };

    match template {
        Template::Oval => {
            c.repeat(&straight, 4);
            c.repeat(&curve, 6);
            c.repeat(&straight, 4);
            c.repeat(&curve, 6);
        }
        Template::OvalWithSiding => {
            let [turnout, complement, bumper] = &special[..] else { unreachable!() };
            let t1 = c.put(turnout, 0, 1);
            c.repeat(&straight, 3);
            c.repeat(&curve, 6);
            c.repeat(&straight, 4);
            c.repeat(&curve, 6);
            c.at = c.layout.world_end(t1, 2).expect("diverging end");
            c.put(complement, 1, 0);
            c.repeat(&straight, 2);
            c.put(bumper, 0, 0);
        }
        Template::OvalWithPassingLoop => {
            let [left, right, complement, short] = &special[..] else { unreachable!() };
            let t1 = c.put(left, 0, 1);
            c.put(short, 0, 1);
            c.repeat(&straight, 1);
            c.put(short, 0, 1);
            let t2 = c.put(right, 1, 0);
            c.repeat(&curve, 6);
            c.put(short, 0, 1);
            c.repeat(&straight, 3);
            c.put(short, 0, 1);
            c.repeat(&curve, 6);
            // the loop track, from both turnouts
            c.at = c.layout.world_end(t1, 2).expect("diverging end");
            c.put(complement, 1, 0);
            c.repeat(&straight, 1);
            c.at = c.layout.world_end(t2, 2).expect("diverging end");
            c.put(complement, 0, 1); // turns the other way to meet the loop
        }
    }
    layout.center_on_table();
    Ok(())
}
