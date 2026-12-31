//! Editing whole pieces of a layout: copy and insert, follow the joints, group, bring together.

use crate::decor::DecorId;
use crate::{EndRef, Layout, PartId};
use geom::{Pose, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

impl Layout {
    /// A layout made of some of the parts only, with their heights and signals: what gets copied.
    pub fn extract(&self, ids: &[PartId]) -> Layout {
        let has = |id: PartId| ids.contains(&id);
        let mut l = Layout { layers: self.layers.clone(), ..Default::default() };
        for p in self.parts.iter().filter(|p| has(p.id)) {
            l.defs.insert(p.def.clone(), self.defs[&p.def].clone());
            l.next_id = l.next_id.max(p.id + 1);
            l.parts.push(p.clone());
        }
        l.heights = self.heights.iter().filter(|h| has(h.part)).cloned().collect();
        l.signals = self.signals.iter().filter(|s| has(s.part)).cloned().collect();
        let mates = self.decor_mates(ids);
        l.decor = self.decor.iter().filter(|d| mates.contains(&d.id)).cloned().collect();
        l
    }

    /// Add everything another layout holds, moved by `by`: track, heights, signals, décor, blocks,
    /// sensors and motors. Layers are matched by name. Returns the new parts.
    pub fn insert(&mut self, other: &Layout, by: Vec2) -> Vec<PartId> {
        let layer: Vec<usize> = (other.layers.iter())
            .map(|l| match self.layers.iter().position(|m| m.name == l.name) {
                Some(i) => i,
                None => {
                    self.layers.push(l.clone());
                    self.layers.len() - 1
                }
            })
            .collect();
        let layer = |i: usize| layer.get(i).copied().unwrap_or(0);

        let mut renamed: HashMap<&str, String> = HashMap::new();
        for (key, def) in &other.defs {
            let mut name = key.clone();
            // another part under the same name keeps its own shape
            while self.defs.get(&name).is_some_and(|d| crate::PartDef { id: key.clone(), ..(**d).clone() } != **def) {
                name.push('\'');
            }
            if !self.defs.contains_key(&name) {
                let mut d = (**def).clone();
                d.id = name.clone();
                self.defs.insert(name.clone(), Arc::new(d));
            }
            renamed.insert(key, name);
        }

        let mut ids: HashMap<PartId, PartId> = HashMap::new();
        let mut groups: HashMap<u32, u32> = HashMap::new();
        let first_group = self.free_group();
        let mut new = Vec::new();
        for p in &other.parts {
            let mut q = p.clone();
            q.id = self.next_id;
            self.next_id += 1;
            q.def = renamed[p.def.as_str()].clone();
            q.transform.pos = q.transform.pos + by;
            q.layer = layer(p.layer);
            q.group = p.group.map(|g| {
                let next = first_group + groups.len() as u32;
                *groups.entry(g).or_insert(next)
            });
            ids.insert(p.id, q.id);
            new.push(q);
        }
        let added: Vec<PartId> = new.iter().map(|p| p.id).collect();
        self.parts.extend(new);

        for h in &other.heights {
            if let Some(&part) = ids.get(&h.part) {
                self.heights.push(crate::elevation::HeightMark { part, ..h.clone() });
            }
        }
        for s in &other.signals {
            if let Some(&part) = ids.get(&s.part) {
                self.signals.push(crate::Signal { part, ..s.clone() });
            }
        }
        for d in &other.decor {
            let mut shape = d.shape.clone();
            shape.translate(by);
            let id = self.add_styled(shape, layer(d.layer), d.style);
            if let Some(new) = self.decor_mut(id) {
                (new.drawing, new.font) = (d.drawing.clone(), d.font.clone());
            }
            let group = d.group.map(|g| {
                let next = first_group + groups.len() as u32;
                *groups.entry(g).or_insert(next)
            });
            self.decor_mut(id).unwrap().group = group;
        }
        for b in &other.control.blocks {
            let id = self.control.add_block();
            let n = self.control.block_mut(id).unwrap();
            n.name = b.name.clone();
            n.parts = b.parts.iter().filter_map(|p| ids.get(p).copied()).collect();
            if other.power.reversers.contains(&b.id) {
                self.power.reversers.insert(id);
            }
        }
        for s in &other.control.sensors {
            if let Some(&part) = ids.get(&s.part) {
                let id = self.control.add_sensor(part, s.path, s.s);
                self.control.sensors.iter_mut().find(|x| x.id == id).unwrap().name = s.name.clone();
            }
        }
        for b in &other.control.buttons {
            let id = self.control.add_button(b.at + by);
            let theirs = |v: &[crate::control::Order]| -> Vec<crate::control::Order> {
                use crate::control::Order::{Signal, Turnout};
                v.iter()
                    .filter_map(|o| match *o {
                        Turnout { part, position } => Some(Turnout { part: *ids.get(&part)?, position }),
                        Signal { part, end, closed } => Some(Signal { part: *ids.get(&part)?, end, closed }),
                    })
                    .collect()
            };
            let (on, off) = (theirs(&b.on), theirs(&b.off));
            let n = self.control.button_mut(id).unwrap();
            *n = crate::control::Button { id, at: n.at, on, off, ..b.clone() };
        }
        for m in &other.control.motors {
            if let Some(&part) = ids.get(&m.part) {
                // an address already used here is replaced by a free one
                let taken = self.control.motors.iter().any(|x| x.address == m.address);
                let x = self.control.motor_mut(part);
                x.name = m.name.clone();
                if !taken {
                    x.address = m.address;
                }
            }
        }
        added
    }

    /// The parts reached from some parts by following the joints, themselves included.
    pub fn connected(&self, from: &[PartId]) -> Vec<PartId> {
        let mut next: HashMap<PartId, Vec<PartId>> = HashMap::new();
        for (a, b, _) in &self.analyze().joints {
            next.entry(a.part).or_default().push(b.part);
            next.entry(b.part).or_default().push(a.part);
        }
        let mut seen: HashSet<PartId> = from.iter().copied().collect();
        let mut todo = from.to_vec();
        while let Some(id) = todo.pop() {
            for &n in next.get(&id).into_iter().flatten() {
                if seen.insert(n) {
                    todo.push(n);
                }
            }
        }
        self.parts.iter().map(|p| p.id).filter(|id| seen.contains(id)).collect()
    }

    /// Parts joined to nothing.
    pub fn isolated(&self) -> Vec<PartId> {
        let joined: HashSet<PartId> = self.analyze().joints.iter().flat_map(|(a, b, _)| [a.part, b.part]).collect();
        self.parts.iter().map(|p| p.id).filter(|id| !joined.contains(id)).collect()
    }

    /// Move the track holding the free end `end` so that this end joins `to`.
    pub fn bring(&mut self, end: EndRef, to: EndRef) -> Result<Vec<PartId>, &'static str> {
        let group = self.connected(&[end.part]);
        if group.contains(&to.part) {
            return Err(lang::tr!(
                "Ces deux extrémités sont déjà sur la même voie : reliez-les par une voie flexible",
                "These two ends are already on the same track: join them with flexible track",
                "Diese beiden Enden gehören schon zum selben Gleis: Verbinden Sie sie mit Flexgleis"
            ));
        }
        let (Some(a), Some(b)) = (self.world_end(end.part, end.end), self.world_end(to.part, to.end)) else {
            return Err(lang::tr!(
                "Cette extrémité n'existe plus",
                "This end no longer exists",
                "Dieses Ende gibt es nicht mehr"
            ));
        };
        self.transform_group(&group, Pose::mating_transform(a, b));
        Ok(group)
    }

    fn free_group(&self) -> u32 {
        let track = self.parts.iter().filter_map(|p| p.group);
        track.chain(self.decor.iter().filter_map(|d| d.group)).max().unwrap_or(0) + 1
    }

    /// Scenery grouped with some track.
    pub fn decor_mates(&self, ids: &[PartId]) -> Vec<DecorId> {
        let groups: HashSet<u32> = self.parts.iter().filter(|p| ids.contains(&p.id)).filter_map(|p| p.group).collect();
        self.decor.iter().filter(|d| d.group.is_some_and(|g| groups.contains(&g))).map(|d| d.id).collect()
    }

    /// Copy track and scenery beside themselves. Copies of grouped items are grouped together.
    pub fn duplicate(&mut self, parts: &[PartId], decor: &[DecorId], by: Vec2) -> (Vec<PartId>, Vec<DecorId>) {
        let mut copy = self.extract(parts);
        copy.decor = self.decor.iter().filter(|d| decor.contains(&d.id)).cloned().collect();
        let n = self.decor.len();
        let new = self.insert(&copy, by);
        (new, self.decor[n..].iter().map(|d| d.id).collect())
    }

    /// Everything that goes with some track and scenery, themselves included.
    pub fn with_all_mates(&self, parts: &[PartId], decor: &[DecorId]) -> (Vec<PartId>, Vec<DecorId>) {
        let of_track = self.parts.iter().filter(|p| parts.contains(&p.id)).filter_map(|p| p.group);
        let of_decor = self.decor.iter().filter(|d| decor.contains(&d.id)).filter_map(|d| d.group);
        let groups: HashSet<u32> = of_track.chain(of_decor).collect();
        let tied = |g: Option<u32>| g.is_some_and(|g| groups.contains(&g));
        (
            self.parts.iter().filter(|p| parts.contains(&p.id) || tied(p.group)).map(|p| p.id).collect(),
            self.decor.iter().filter(|d| decor.contains(&d.id) || tied(d.group)).map(|d| d.id).collect(),
        )
    }

    /// Tie track and scenery together, or untie them.
    pub fn group_all(&mut self, parts: &[PartId], decor: &[DecorId], tie: bool) {
        let g = tie.then(|| self.free_group());
        self.parts.iter_mut().filter(|p| parts.contains(&p.id)).for_each(|p| p.group = g);
        self.decor.iter_mut().filter(|d| decor.contains(&d.id)).for_each(|d| d.group = g);
    }

    /// Move track and scenery together. Scenery tied to the track follows it once only.
    pub fn move_all(&mut self, parts: &[PartId], decor: &[DecorId], motion: Pose) {
        let done = self.decor_mates(parts);
        self.transform_group(parts, motion);
        for d in self.decor.iter_mut().filter(|d| decor.contains(&d.id) && !done.contains(&d.id)) {
            d.shape.transform(&motion);
        }
    }

    /// Tie parts together: picking one picks them all.
    pub fn group(&mut self, ids: &[PartId]) {
        let g = self.free_group();
        self.parts.iter_mut().filter(|p| ids.contains(&p.id)).for_each(|p| p.group = Some(g));
    }

    pub fn ungroup(&mut self, ids: &[PartId]) {
        for id in self.decor_mates(ids) {
            self.decor_mut(id).unwrap().group = None;
        }
        self.parts.iter_mut().filter(|p| ids.contains(&p.id)).for_each(|p| p.group = None);
    }

    /// Some parts and those grouped with them.
    pub fn with_groups(&self, ids: &[PartId]) -> Vec<PartId> {
        let groups: HashSet<u32> = self.parts.iter().filter(|p| ids.contains(&p.id)).filter_map(|p| p.group).collect();
        let mut out = ids.to_vec();
        let mates = self.parts.iter().filter(|p| p.group.is_some_and(|g| groups.contains(&g))).map(|p| p.id);
        out.extend(mates.filter(|id| !ids.contains(id)));
        out
    }

    /// Raise or lower every fixed height, never below the table.
    pub fn shift_heights(&mut self, by: f64) {
        self.heights.iter_mut().for_each(|h| h.height = (h.height + by).max(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};

    fn oval() -> Layout {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = catalog::Catalog::load(&p).unwrap();
        let mut l = Layout::default();
        let find = |k: &str| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new);
        build(&mut l, Template::Oval, find).unwrap();
        l
    }

    #[test]
    fn copies_keep_their_joints_heights_and_groups() {
        let mut l = oval();
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        l.set_height(ids[2], 0, 30.0, None);
        l.group(&ids[..3]);
        let clip = Layout::from_json(&l.extract(&ids[..5]).to_json()).unwrap();
        let joints = clip.analyze().joints.len();
        assert!(joints >= 3);
        let before = l.analyze().joints.len();
        let new = l.insert(&clip, Vec2::new(2000.0, 0.0));
        assert_eq!(new.len(), 5);
        assert_eq!(l.analyze().joints.len(), before + joints);
        assert_eq!(l.heights.len(), 2);
        assert_eq!(l.with_groups(&new[..1]), &new[..3], "a copied group is a group of its own");
        assert_eq!(l.with_groups(&ids[..1]), &ids[..3]);
        assert_eq!(l.connected(&new[..1]), new);
        l.ungroup(&new);
        assert_eq!(l.with_groups(&new[..1]).len(), 1);
    }

    #[test]
    fn inserting_a_layout_brings_its_controls_and_keeps_different_parts_apart() {
        let mut l = oval();
        let mut other = oval();
        let id = other.parts[0].id;
        other.control.motor_mut(id).address = 7;
        l.control.motor_mut(l.parts[0].id).address = 7;
        other.control.add_sensor(id, 0, 10.0);
        // same name, another shape
        let key = other.parts[0].def.clone();
        let mut d = (*other.defs[&key]).clone();
        d.description = "autre".into();
        other.defs.insert(key.clone(), Arc::new(d));
        let new = l.insert(&other, Vec2::ZERO);
        assert_eq!(new.len(), other.parts.len());
        assert_eq!(l.def_of(l.part(new[0]).unwrap()).description, "autre");
        assert_ne!(l.def_of(&l.parts[0]).description, "autre");
        assert!(l.control.duplicate_addresses().is_empty());
        assert_eq!(l.control.sensors.len(), 1);
    }

    #[test]
    fn a_track_is_brought_to_another() {
        let mut l = oval();
        let all: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let clip = l.extract(&all[..1]);
        l.remove(&all[1..]);
        let new = l.insert(&clip, Vec2::new(500.0, 300.0));
        assert_eq!(l.isolated().len(), 2);
        let (a, b) = (EndRef { part: new[0], end: 0 }, EndRef { part: all[0], end: 1 });
        assert_eq!(l.bring(a, b).unwrap(), new);
        assert_eq!(l.analyze().joints.len(), 1);
        assert!(l.isolated().is_empty());
        assert!(l.bring(EndRef { part: new[0], end: 1 }, EndRef { part: all[0], end: 0 }).is_err());
    }

    #[test]
    fn scenery_goes_with_the_track_it_is_grouped_with() {
        use crate::decor::{Preset, Shape};
        let mut l = oval();
        let ids: Vec<PartId> = l.parts.iter().take(2).map(|p| p.id).collect();
        let rect = |x: f64| Shape::Rect {
            center: Vec2::new(x, 100.0),
            w: 40.0,
            h: 20.0,
            angle: 0.0,
            preset: Preset::Building,
            label: String::new(),
        };
        let (house, other) = (l.add_decor(rect(0.0), 0), l.add_decor(rect(300.0), 0));
        l.group_all(&ids, &[house], true);
        assert_eq!(l.with_all_mates(&[], &[house]), (ids.clone(), vec![house]));
        // how the house stands from the track must not change
        let seen = |l: &Layout| {
            let t = l.part(ids[0]).unwrap().transform;
            let b = l.decor.iter().find(|d| d.id == house).unwrap().shape.bounds();
            t.inverse_apply(b.center())
        };
        let was = seen(&l);
        l.translate(&ids, Vec2::new(30.0, 40.0));
        l.rotate(&ids, Vec2::new(5.0, 5.0), 0.7);
        l.move_all(&ids, &[house], Pose::new(Vec2::new(-9.0, 3.0), 0.2));
        assert!(seen(&l).distance(was) < 1e-6);
        assert_eq!(l.decor.iter().find(|d| d.id == other).unwrap().shape, rect(300.0));
        let new = l.insert(&l.extract(&ids), Vec2::new(500.0, 0.0));
        assert_eq!((l.decor.len(), l.decor_mates(&new).len(), l.decor_mates(&ids).len()), (3, 1, 1));
        l.ungroup(&ids);
        assert!(l.decor_mates(&ids).is_empty() && l.decor_mates(&new).len() == 1);
    }
}
