//! Derived facts about a layout. Connections are computed from geometry, so
//! they can never go stale: two ends are joined when they coincide and face
//! each other.

use crate::{JOIN_ANGLE, JOIN_DISTANCE, Layout, PartId};
use catalog::PartKind;
use geom::{Bounds, Pose, Vec2, angle_diff};
use std::collections::HashMap;
use std::f64::consts::PI;

/// Ends closer than this but not joined are reported as gaps (mm).
pub const GAP_DISTANCE: f64 = 25.0;
const GAP_ANGLE: f64 = 0.35; // ~20°
/// Parts shorter than this (mm) are joint accessories.
pub const ACCESSORY_LENGTH: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EndRef {
    pub part: PartId,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    pub a: EndRef,
    pub b: EndRef,
    pub at: Vec2,
    pub distance: f64,
    /// Kink in radians (0 = perfectly aligned).
    pub angle: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BomLine {
    pub def: String,
    pub system: String,
    pub article: String,
    pub scale: String,
    pub description: String,
    pub kind: PartKind,
    pub count: usize,
    /// Total track length of these parts (mm).
    pub length: f64,
}

impl BomLine {
    /// Built by hand: nothing to look for in a shop.
    pub fn is_handlaid(&self) -> bool {
        self.system == crate::handlaid::HANDLAID_SYSTEM
    }

    /// What tells the line from the others, for the shelf and the prices: flexible track of two
    /// scales is not the same track.
    pub fn key(&self) -> String {
        if self.is_flex() { format!("{}/{}", self.def, self.scale) } else { self.def.clone() }
    }

    /// What to type in a shop's search box.
    pub fn search(&self) -> String {
        if self.is_flex() {
            return lang::trf!(
                "voie flexible {}",
                "flexible track {}",
                "Flexgleis {0}",
                self.scale.replace("HO", "H0")
            );
        }
        let brand = self.system.split_whitespace().next().unwrap_or("");
        let what = if self.article.is_empty() { catalog::describe(&self.description) } else { self.article.clone() };
        format!("{brand} {what}").trim().to_owned()
    }

    /// Flex track is bought by the metre: all its pieces of one scale share a line.
    pub fn is_flex(&self) -> bool {
        self.system == crate::FLEX_SYSTEM
    }
}

#[derive(Debug, Clone, Default)]
pub struct Analysis {
    pub joints: Vec<(EndRef, EndRef, Vec2)>,
    pub open: Vec<(EndRef, Pose)>,
    pub gaps: Vec<Gap>,
    pub bom: Vec<BomLine>,
    /// Sum of the longest route of every part (mm).
    pub track_length: f64,
    pub bounds: Bounds,
    /// Parts that stick out of the table.
    pub off_table: Vec<PartId>,
}

impl Analysis {
    pub fn is_open(&self, r: EndRef) -> bool {
        self.open.iter().any(|(o, _)| *o == r)
    }
    pub fn part_count(&self) -> usize {
        self.bom.iter().map(|b| b.count).sum()
    }
    /// Open ends that are not part of an imperfect joint: truly free track ends.
    pub fn free_ends(&self) -> impl Iterator<Item = &(EndRef, Pose)> {
        self.open.iter().filter(|(e, _)| !self.gaps.iter().any(|g| g.a == *e || g.b == *e))
    }

    /// Number of physical parts to buy (flex track counts as one item).
    pub fn item_count(&self) -> usize {
        self.bom.iter().map(|b| if b.is_flex() || b.is_handlaid() { 0 } else { b.count }).sum()
    }

    /// True when every end is joined (a closed circuit, possibly with bumpers).
    pub fn is_closed(&self) -> bool {
        self.open.is_empty() && !self.joints.is_empty()
    }
}

pub(crate) fn analyze(layout: &Layout) -> Analysis {
    let mut a = Analysis { bounds: Bounds::EMPTY, ..Default::default() };

    // Collect ends and bucket them on a coarse grid.
    let cell = GAP_DISTANCE;
    let mut ends: Vec<(EndRef, Pose)> = Vec::new();
    for p in &layout.parts {
        // Joint accessories (insulators, contact clips < 1 mm) sit on a joint: they are in
        // the parts list but take no part in connectivity.
        if layout.def_of(p).length() < ACCESSORY_LENGTH {
            continue;
        }
        for (i, e) in layout.world_ends(p).into_iter().enumerate() {
            ends.push((EndRef { part: p.id, end: i }, e));
        }
    }
    let key = |v: Vec2| ((v.x / cell).floor() as i64, (v.y / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, (_, e)) in ends.iter().enumerate() {
        grid.entry(key(e.pos)).or_default().push(i);
    }

    // Candidate pairs, then greedy matching closest-first: a tiny piece (e.g. a 0.25 mm
    // insulator) between two tracks must join both of them, not let them join each other.
    let mut candidates: Vec<(usize, usize, f64, f64)> = Vec::new();
    for i in 0..ends.len() {
        let (ri, ei) = ends[i];
        let (cx, cy) = key(ei.pos);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(bucket) = grid.get(&(cx + dx, cy + dy)) else { continue };
                for &j in bucket {
                    if j <= i || ends[j].0.part == ri.part {
                        continue;
                    }
                    let ej = ends[j].1;
                    let d = ei.pos.distance(ej.pos);
                    let ang = angle_diff(ei.heading, ej.heading + PI);
                    if d <= GAP_DISTANCE && ang <= GAP_ANGLE {
                        candidates.push((i, j, d, ang));
                    }
                }
            }
        }
    }
    // distance first; the angle (radians, scaled to ~mm) breaks ties
    // Then ends with a height go first: above a helix entry stands its exit, and the two
    // approach tracks must join the helix, not each other (compared in 0.01 mm steps).
    let marked = |i: usize| layout.heights.iter().any(|m| m.part == ends[i].0.part && m.end == ends[i].0.end);
    candidates.sort_by_cached_key(|&(i, j, d, ang)| {
        let score = d + ang * 10.0;
        ((score * 100.0).round() as i64, !(marked(i) || marked(j)), (score * 1e6) as i64)
    });
    let mut joined = vec![false; ends.len()];
    for &(i, j, d, ang) in &candidates {
        if d <= JOIN_DISTANCE && ang <= JOIN_ANGLE && !joined[i] && !joined[j] {
            joined[i] = true;
            joined[j] = true;
            a.joints.push((ends[i].0, ends[j].0, ends[i].1.pos.lerp(ends[j].1.pos, 0.5)));
        }
    }
    let mut in_gap = vec![false; ends.len()];
    for &(i, j, d, ang) in &candidates {
        if !joined[i] && !joined[j] && !in_gap[i] && !in_gap[j] {
            in_gap[i] = true;
            in_gap[j] = true;
            a.gaps.push(Gap {
                a: ends[i].0,
                b: ends[j].0,
                at: ends[i].1.pos.lerp(ends[j].1.pos, 0.5),
                distance: d,
                angle: ang,
            });
        }
    }
    a.open = ends.iter().zip(&joined).filter(|(_, j)| !**j).map(|(e, _)| *e).collect();

    // Bill of materials and extents.
    let mut bom: HashMap<(&str, &str), BomLine> = HashMap::new();
    let mut cuts: HashMap<&str, (f64, Vec<f64>)> = HashMap::new();
    for p in &layout.parts {
        let def = layout.def_of(p);
        a.track_length += def.length();
        let b = layout.part_bounds(p);
        if !layout.table.covers(&layout.world_segments(p), 0.5) {
            a.off_table.push(p.id);
        }
        a.bounds = a.bounds.union(b);
        let flex = def.system == crate::FLEX_SYSTEM;
        let cut = crate::pieces::cut_of(&p.def);
        let key: &str = if flex { crate::FLEX_SYSTEM } else { cut.map_or(p.def.as_str(), |c| c.0) };
        let scale = if flex { def.scale.as_str() } else { "" };
        let line = bom.entry((key, scale)).or_insert_with(|| BomLine {
            def: key.to_owned(),
            system: def.system.clone(),
            article: def.article.clone(),
            scale: def.scale.clone(),
            description: if flex {
                lang::tr!("Voie flexible", "Flexible track", "Flexgleis").into()
            } else {
                crate::pieces::whole_description(&def.description).to_owned()
            },
            kind: if flex { PartKind::Other } else { def.kind },
            count: 0,
            length: 0.0,
        });
        line.length += def.length();
        match cut {
            Some((_, whole, left)) => cuts.entry(key).or_insert((whole, Vec::new())).1.push(left),
            None => line.count += 1,
        }
    }
    for (key, (whole, lengths)) in cuts {
        bom.get_mut(&(key, "")).unwrap().count += crate::pieces::pieces_needed(whole, &lengths);
    }
    a.bom = bom.into_values().collect();
    if a.bom.iter().filter(|b| b.is_flex()).count() > 1 {
        for b in a.bom.iter_mut().filter(|b| b.is_flex()) {
            b.description += &format!(" {}", b.scale.replace("HO", "H0"));
        }
    }
    let order = |b: &BomLine| (b.is_flex(), b.kind as u8, b.article.clone(), b.scale.clone());
    a.bom.sort_by_cached_key(order);
    a
}
