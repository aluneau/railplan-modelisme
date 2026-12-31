//! Track changed into one flowing curve with transitions, and back into plain curves and straights.

use crate::elevation::HeightMark;
use crate::flex::{self, Ease, flex_part};
use crate::{EndRef, Layout, PartId, PlacedPart, Signal};
use geom::{Pose, Segment, angle_diff, wrap_angle};
use std::f64::consts::PI;
use std::sync::Arc;

/// How far plain curves may stray from the track they replace (mm).
const STRAY: f64 = 0.4;

/// Walk along segments from `start`: each with its pose of travel at the beginning and at the end.
fn walk(world: &[Segment], start: Pose) -> Vec<(Segment, Pose, Pose)> {
    let mut at = start;
    world
        .iter()
        .map(|s| {
            let len = s.length();
            let forward = s.start_point().distance(at.pos) <= s.end_point().distance(at.pos);
            let (p, t) = s.point_and_tangent_at(if forward { len } else { 0.0 });
            let next = Pose::new(p, if forward { t.angle() } else { (-t).angle() });
            let from = std::mem::replace(&mut at, next);
            (*s, from, next)
        })
        .collect()
}

impl Layout {
    /// Pieces in a row, from one free end of the row to the other. `None` when they are not one row
    /// of track with two ends.
    fn row(&self, ids: &[PartId]) -> Option<Vec<(PartId, usize)>> {
        let ends: Vec<(EndRef, Pose)> = ids
            .iter()
            .filter(|id| {
                self.part(**id).is_some_and(|p| self.def_of(p).ends.len() == 2 && self.def_of(p).mover.is_none())
            })
            .flat_map(|&part| (0..2).filter_map(move |end| Some((EndRef { part, end }, self.world_end(part, end)?))))
            .collect();
        if ends.len() != ids.len() * 2 || ids.is_empty() {
            return None;
        }
        let mate = |i: usize| {
            ends.iter().position(|(e, p)| {
                e.part != ends[i].0.part
                    && p.pos.distance(ends[i].1.pos) < 1.5
                    && angle_diff(p.heading, ends[i].1.heading + PI) < 0.05
            })
        };
        let mut i = (0..ends.len()).find(|&i| mate(i).is_none())?;
        let mut out = Vec::new();
        loop {
            out.push((ends[i].0.part, ends[i].0.end));
            match mate(i ^ 1) {
                Some(j) if out.len() < ids.len() => i = j,
                Some(_) => return None,
                None => break,
            }
        }
        (out.len() == ids.len()).then_some(out)
    }

    /// Replace pieces in a row by a single curve that tightens and opens gradually.
    /// Returns the new piece and its tightest radius.
    pub fn soften(&mut self, ids: &[PartId], ease: Ease) -> Result<(PartId, f64), &'static str> {
        let row = self.row(ids).ok_or(lang::tr!(
            "Choisissez des voies qui se suivent, sans aiguillage",
            "Choose tracks in a row, without turnouts",
            "Wählen Sie aufeinanderfolgende Gleise ohne Weichen"
        ))?;
        let ((first, e0), (last, e1)) = (row[0], row[row.len() - 1]);
        let far = 1 - e1;
        let (a, b) = (self.world_end(first, e0).unwrap(), self.world_end(last, far).unwrap());
        let segs = flex::eased(a.reversed(), b.reversed(), ease.reach()).ok_or(lang::tr!(
            "Ces voies tournent trop pour une seule courbe : choisissez-en moins",
            "These tracks turn too much for a single curve: choose fewer",
            "Diese Gleise sind für einen einzigen Bogen zu stark gebogen: Wählen Sie weniger"
        ))?;
        let radius = flex::min_radius(&segs).unwrap_or(f64::INFINITY);
        let old = self.part(first).unwrap().clone();
        let (def, place) = flex_part(&self.def_of(&old).scale.clone(), &segs, a, b);
        let new = self.add_part(&Arc::new(def), place);
        let p = self.parts.last_mut().unwrap();
        *p = PlacedPart { id: new, def: p.def.clone(), transform: p.transform, label: None, ..old };
        for (from, end) in [((first, e0), 0), ((last, far), 1)] {
            for HeightMark { part, end: e, .. } in self.heights.iter_mut().filter(|m| (m.part, m.end) == from) {
                (*part, *e) = (new, end);
            }
            for Signal { part, end: e, .. } in self.signals.iter_mut().filter(|s| (s.part, s.end) == from) {
                (*part, *e) = (new, end);
            }
        }
        for b in &mut self.control.blocks {
            if b.parts.contains(&first) {
                b.parts.push(new);
            }
        }
        self.remove(ids);
        Ok((new, radius))
    }

    /// Replace flexible track by plain curves and straights, as few as follow it closely.
    pub fn plain_curves(&mut self, id: PartId) -> Result<Vec<PartId>, &'static str> {
        let refuse = lang::tr!(
            "Seule la voie flexible se change ainsi",
            "Only flexible track can be changed this way",
            "Nur Flexgleis lässt sich so ändern"
        );
        let p = self.part(id).ok_or(refuse)?;
        let def = self.def_of(p);
        if def.system != crate::FLEX_SYSTEM || def.ends.len() != 2 {
            return Err(refuse);
        }
        let scale = def.scale.clone();
        let (e0, world) = (self.world_end(id, 0).ok_or(refuse)?, self.world_segments(p));
        let steps = walk(&world, e0.reversed());
        let mut plain: Vec<Segment> = Vec::new();
        let mut i = 0;
        while i < steps.len() {
            // the longest stretch from here that one or two plain pieces can follow
            let mut best = (i, vec![steps[i].0]);
            for j in i + 1..steps.len() {
                let Some(fit) = flex::biarc(steps[i].1, steps[j].2.reversed()) else { break };
                let near = steps[i..=j].iter().all(|(s, ..)| {
                    (0..=4).all(|k| {
                        let p = s.point_at(s.length() * f64::from(k) / 4.0);
                        fit.iter().map(|f| f.distance_to(p)).fold(f64::INFINITY, f64::min) < STRAY
                    })
                });
                if near {
                    best = (j, fit);
                } else if j > best.0 + 6 {
                    break;
                }
            }
            i = best.0 + 1;
            plain.extend(best.1);
        }
        let pieces: Vec<_> = walk(&plain, e0.reversed())
            .into_iter()
            .map(|(s, a, b)| flex_part(&scale, &[s], Pose::new(a.pos, wrap_angle(a.heading + PI)), b))
            .collect();
        Ok(self.replace_with(id, pieces, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom::Vec2;

    fn row() -> (Layout, Vec<PartId>) {
        let mut l = Layout::default();
        let mut at = Pose::new(Vec2::ZERO, 0.0);
        let mut ids = Vec::new();
        let r = 360.0;
        let line = Segment::Line { a: Vec2::ZERO, b: Vec2::new(300.0, 0.0) };
        let arc = Segment::Arc { center: Vec2::new(0.0, r), radius: r, start: -PI / 2.0, sweep: PI / 3.0 };
        let end = Pose::new(Vec2::new(0.0, r) + Vec2::from_angle(-PI / 6.0) * r, PI / 3.0);
        for (s, out) in
            [(line, Pose::new(Vec2::new(300.0, 0.0), 0.0)), (arc, end), (line, Pose::new(Vec2::new(300.0, 0.0), 0.0))]
        {
            let (def, _) = flex_part("HO", &[s], Pose::new(Vec2::ZERO, PI), out);
            let id = l.attach_part(&Arc::new(def), 0, at);
            at = l.world_end(id, 1).unwrap();
            ids.push(id);
        }
        (l, ids)
    }

    #[test]
    fn a_row_becomes_one_eased_curve_and_plain_pieces_again() {
        let (mut l, ids) = row();
        let ends = (l.world_end(ids[0], 0).unwrap(), l.world_end(ids[2], 1).unwrap());
        l.set_height(ids[2], 1, 40.0, None);
        let (id, r) = l.soften(&[ids[1], ids[2], ids[0]], Ease::Normal).unwrap();
        assert_eq!(l.parts.len(), 1);
        assert!(r > 200.0 && r < 1000.0, "{r}");
        assert_eq!(l.heights[0].part, id);
        // walked from the first piece given that has a free end
        let now = (l.world_end(id, 1).unwrap(), l.world_end(id, 0).unwrap());
        assert!(now.0.pos.distance(ends.0.pos) < 1e-6 && now.1.pos.distance(ends.1.pos) < 1e-6);
        let before = l.world_segments(l.part(id).unwrap());
        let plain = l.plain_curves(id).unwrap();
        assert!(plain.len() > 2 && plain.len() < before.len() / 2, "{} of {}", plain.len(), before.len());
        assert!(l.analyze().gaps.is_empty());
        assert_eq!(l.analyze().joints.len(), plain.len() - 1);
        for s in &before {
            let p = s.point_at(s.length() / 2.0);
            let d = l.parts.iter().flat_map(|q| l.world_segments(q)).map(|t| t.distance_to(p)).fold(f64::MAX, f64::min);
            assert!(d < STRAY, "{d}");
        }
    }

    #[test]
    fn what_is_not_a_row_is_refused() {
        let (mut l, ids) = row();
        assert!(l.soften(&[ids[0], ids[2]], Ease::Normal).is_err());
        assert!(l.soften(&[], Ease::Normal).is_err());
        assert_eq!(l.parts.len(), 3);
    }
}
