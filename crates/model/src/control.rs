//! Layout control: named blocks (cantons), track sensors and switch motors.
//!
//! These are what a digital command station or a control panel knows about the
//! layout: which stretch of track is a block, where the detectors are, and the
//! address of each turnout's motor. They are stored in the layout file; what
//! they report while trains run (occupancy, passes counted) lives in [`Watch`].

use crate::network::Network;
use crate::sim::Sim;
use crate::{Layout, PartId};
use geom::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// A named stretch of track: occupied as soon as a train stands on one of its parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: u32,
    pub name: String,
    pub parts: Vec<PartId>,
    pub color: [u8; 3],
}

/// A track detector, at a point along one of the paths through a part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sensor {
    pub id: u32,
    pub name: String,
    pub part: PartId,
    /// Path through the part, and distance along it walked forwards (mm).
    #[serde(default)]
    pub path: usize,
    pub s: f64,
}

/// The motor of a turnout, with its digital (DCC-style) address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwitchMotor {
    pub part: PartId,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub address: u32,
}

/// What a button does to one thing on the layout.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Order {
    Turnout { part: PartId, position: usize },
    Signal { part: PartId, end: usize, closed: bool },
}

impl Order {
    fn part(&self) -> PartId {
        match self {
            Order::Turnout { part, .. } | Order::Signal { part, .. } => *part,
        }
    }

    fn same_thing(&self, o: &Order) -> bool {
        match (self, o) {
            (Order::Turnout { part: a, .. }, Order::Turnout { part: b, .. }) => a == b,
            (Order::Signal { part: a, end: e, .. }, Order::Signal { part: b, end: f, .. }) => (a, e) == (b, f),
            _ => false,
        }
    }
}

/// A button of the control panel, standing on the plan: on and off set a route each.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Button {
    pub id: u32,
    pub name: String,
    pub at: Vec2,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<Order>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<Order>,
    /// Commands for an outside program (JMRI…), kept as written.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub on_script: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub off_script: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Control {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sensors: Vec<Sensor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motors: Vec<SwitchMotor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
}

/// Colours given to new blocks in turn.
pub const BLOCK_COLORS: [[u8; 3]; 8] = [
    [14, 165, 233],
    [234, 88, 12],
    [132, 204, 22],
    [168, 85, 247],
    [236, 72, 153],
    [20, 184, 166],
    [202, 138, 4],
    [99, 102, 241],
];

impl Control {
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty() && self.sensors.is_empty() && self.motors.is_empty() && self.buttons.is_empty()
    }

    // ---------- blocks ----------

    /// A new empty block, « Canton N ». Returns its id.
    pub fn add_block(&mut self) -> u32 {
        let id = self.blocks.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let mut n = self.blocks.len() + 1;
        while self.blocks.iter().any(|b| b.name == lang::trf!("Canton {n}", "Block {n}", "Block {n}")) {
            n += 1;
        }
        let color = BLOCK_COLORS[(id as usize - 1) % BLOCK_COLORS.len()];
        self.blocks.push(Block {
            id,
            name: lang::trf!("Canton {n}", "Block {n}", "Block {n}"),
            parts: Vec::new(),
            color,
        });
        id
    }

    pub fn block(&self, id: u32) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }

    pub fn block_mut(&mut self, id: u32) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|b| b.id == id)
    }

    /// The block a part belongs to.
    pub fn block_of(&self, part: PartId) -> Option<&Block> {
        self.blocks.iter().find(|b| b.parts.contains(&part))
    }

    /// Add a part to a block (taking it out of any other), or take it out if it was there.
    /// Returns true if the part is now in the block.
    pub fn toggle_block_part(&mut self, block: u32, part: PartId) -> bool {
        let was_in = self.block(block).is_some_and(|b| b.parts.contains(&part));
        for b in &mut self.blocks {
            b.parts.retain(|&p| p != part);
        }
        if was_in {
            return false;
        }
        match self.block_mut(block) {
            Some(b) => {
                b.parts.push(part);
                true
            }
            None => false,
        }
    }

    /// See [`Layout::remove_block`], which also forgets its loop module.
    pub(crate) fn remove_block(&mut self, id: u32) {
        self.blocks.retain(|b| b.id != id);
    }

    // ---------- sensors ----------

    /// A new sensor, « Détecteur N ». Returns its id.
    pub fn add_sensor(&mut self, part: PartId, path: usize, s: f64) -> u32 {
        let id = self.sensors.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        let mut n = self.sensors.len() + 1;
        while self.sensors.iter().any(|x| x.name == lang::trf!("Détecteur {n}", "Detector {n}", "Melder {n}")) {
            n += 1;
        }
        self.sensors.push(Sensor {
            id,
            name: lang::trf!("Détecteur {n}", "Detector {n}", "Melder {n}"),
            part,
            path,
            s,
        });
        id
    }

    pub fn remove_sensor(&mut self, id: u32) {
        self.sensors.retain(|s| s.id != id);
    }

    // ---------- buttons ----------

    pub fn add_button(&mut self, at: Vec2) -> u32 {
        let id = self.buttons.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        let name = lang::trf!("Bouton {id}", "Button {id}", "Taste {id}");
        let (on_script, off_script) = Default::default();
        self.buttons.push(Button { id, name, at, on: Vec::new(), off: Vec::new(), on_script, off_script });
        id
    }

    pub fn button_mut(&mut self, id: u32) -> Option<&mut Button> {
        self.buttons.iter_mut().find(|b| b.id == id)
    }

    // ---------- switch motors ----------

    pub fn motor(&self, part: PartId) -> Option<&SwitchMotor> {
        self.motors.iter().find(|m| m.part == part)
    }

    /// The smallest address no motor uses yet (addresses start at 1).
    pub fn free_address(&self) -> u32 {
        let used: HashSet<u32> = self.motors.iter().map(|m| m.address).collect();
        (1..).find(|a| !used.contains(a)).unwrap()
    }

    /// The motor of a turnout, given the next free address if it had none.
    pub fn motor_mut(&mut self, part: PartId) -> &mut SwitchMotor {
        if let Some(i) = self.motors.iter().position(|m| m.part == part) {
            return &mut self.motors[i];
        }
        let address = self.free_address();
        self.motors.push(SwitchMotor { part, name: String::new(), address });
        self.motors.last_mut().unwrap()
    }

    pub fn remove_motor(&mut self, part: PartId) {
        self.motors.retain(|m| m.part != part);
    }

    /// Motors whose address another motor also uses.
    pub fn duplicate_addresses(&self) -> HashSet<u32> {
        let mut seen = HashSet::new();
        self.motors.iter().filter(|m| !seen.insert(m.address)).map(|m| m.address).collect()
    }

    /// Forget what refers to parts that are gone.
    pub fn prune(&mut self, exists: impl Fn(PartId) -> bool) {
        for b in &mut self.blocks {
            b.parts.retain(|&p| exists(p));
        }
        self.sensors.retain(|s| exists(s.part));
        self.motors.retain(|m| exists(m.part));
        for b in &mut self.buttons {
            b.on.retain(|o| exists(o.part()));
            b.off.retain(|o| exists(o.part()));
        }
    }
}

/// How the turnouts and signals stand now, to be set again by a button.
pub fn standing(layout: &Layout, net: &Network, sim: &Sim) -> Vec<Order> {
    let mut parts: Vec<PartId> =
        net.nodes.iter().filter(|(_, n)| n.positions > 1 && !n.bridge).map(|(id, _)| *id).collect();
    parts.sort_unstable();
    let turnouts = parts.into_iter().map(|part| Order::Turnout { part, position: sim.position(part) });
    let signals = layout.signals.iter().map(|s| Order::Signal { part: s.part, end: s.end, closed: s.closed });
    turnouts.chain(signals).collect()
}

/// Of two routes, only what they set differently: the rest is none of the button's business.
pub fn differences(on: &[Order], off: &[Order]) -> (Vec<Order>, Vec<Order>) {
    let differs = |o: &Order, other: &[Order]| !other.contains(o) && other.iter().any(|x| x.same_thing(o));
    (on.iter().filter(|o| differs(o, off)).copied().collect(), off.iter().filter(|o| differs(o, on)).copied().collect())
}

/// Carry out orders. Returns what could not be done, once each.
pub fn carry_out(orders: &[Order], layout: &mut Layout, net: &Network, sim: &mut Sim) -> Vec<&'static str> {
    let mut refused = Vec::new();
    for o in orders {
        match *o {
            Order::Turnout { part, position } => {
                let n = net.nodes.get(&part).map_or(0, |n| n.positions);
                for _ in 0..n {
                    if sim.position(part) == position {
                        break;
                    }
                    if let Err(e) = sim.throw(net, part) {
                        if !refused.contains(&e) {
                            refused.push(e);
                        }
                        break;
                    }
                }
            }
            Order::Signal { part, end, closed } => {
                if let Some(s) = layout.signals.iter_mut().find(|s| s.part == part && s.end == end) {
                    s.closed = closed;
                }
            }
        }
    }
    refused
}

/// Trains standing in a block, by id.
pub fn block_trains(block: &Block, sim: &Sim) -> Vec<u32> {
    sim.trains.iter().filter(|t| t.parts().any(|p| block.parts.contains(&p))).map(|t| t.id).collect()
}

/// What a sensor has seen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SensorState {
    /// A train stands over it now.
    pub active: Option<u32>,
    /// Trains that have passed over it.
    pub count: u32,
    /// Name of the last train seen.
    pub last_train: Option<String>,
}

/// Live reports of the sensors while trains run.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    pub sensors: HashMap<u32, SensorState>,
}

impl Watch {
    /// Look at where the trains stand. With `count`, a train arriving over a
    /// sensor counts one pass (off while trains are only being placed).
    pub fn update(&mut self, control: &Control, net: &Network, sim: &Sim, count: bool) {
        self.sensors.retain(|id, _| control.sensors.iter().any(|s| s.id == *id));
        for s in &control.sensors {
            let over = sim.trains.iter().find(|t| t.covers(net, s.part, s.path, s.s));
            let st = self.sensors.entry(s.id).or_default();
            let now = over.map(|t| t.id);
            if let Some(t) = over
                && st.active != now
            {
                if count {
                    st.count += 1;
                }
                st.last_train = Some(t.name.clone());
            }
            st.active = now;
        }
    }

    pub fn state(&self, id: u32) -> SensorState {
        self.sensors.get(&id).cloned().unwrap_or_default()
    }

    /// Set every pass counter back to zero.
    pub fn reset(&mut self) {
        for s in self.sensors.values_mut() {
            s.count = 0;
            s.last_train = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Layout;
    use crate::templates::{Template, build};
    use catalog::{Catalog, PartDef};
    use std::path::PathBuf;
    use std::sync::Arc;

    fn oval() -> Layout {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&p).unwrap();
        let mut l = Layout::default();
        let find = |k: &str| -> Option<Arc<PartDef>> {
            cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new)
        };
        build(&mut l, Template::Oval, find).unwrap();
        l
    }

    #[test]
    fn a_part_belongs_to_one_block_at_most() {
        let mut c = Control::default();
        let a = c.add_block();
        let b = c.add_block();
        assert_eq!(c.block(b).unwrap().name, "Canton 2");
        assert!(c.toggle_block_part(a, 7));
        assert!(c.toggle_block_part(b, 7));
        assert!(c.block(a).unwrap().parts.is_empty(), "moved to the other block");
        assert_eq!(c.block_of(7).unwrap().id, b);
        assert!(!c.toggle_block_part(b, 7));
        assert!(c.block_of(7).is_none());
    }

    #[test]
    fn motors_get_the_next_free_address() {
        let mut c = Control::default();
        assert_eq!(c.motor_mut(10).address, 1);
        c.motor_mut(11).address = 3;
        assert_eq!(c.motor_mut(12).address, 2);
        assert_eq!(c.motor_mut(13).address, 4);
        c.motor_mut(13).address = 1;
        assert_eq!(c.duplicate_addresses(), HashSet::from([1]));
        c.prune(|p| p != 10);
        assert!(c.motor(10).is_none());
        assert!(c.duplicate_addresses().is_empty());
    }

    #[test]
    fn blocks_report_the_trains_on_them() {
        let mut l = oval();
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let b = l.control.add_block();
        for &p in &ids[0..5] {
            l.control.toggle_block_part(b, p);
        }
        let net = Network::build(&l, &l.analyze());
        let mut sim = Sim::default();
        let far = l.world_segments(l.part(ids[12]).unwrap())[0].point_at(20.0);
        sim.place(&net, far, 1).unwrap();
        assert!(block_trains(l.control.block(b).unwrap(), &sim).is_empty());
        let near = l.world_segments(l.part(ids[2]).unwrap())[0].point_at(20.0);
        let t = sim.place(&net, near, 1).unwrap();
        assert_eq!(block_trains(l.control.block(b).unwrap(), &sim), vec![t]);
    }

    #[test]
    fn a_sensor_counts_each_train_passing_over_it() {
        let mut l = oval();
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let net0 = Network::build(&l, &l.analyze());
        let mid = net0.nodes[&ids[8]].paths[0].length / 2.0;
        let sid = l.control.add_sensor(ids[8], 0, mid);
        let net = Network::build(&l, &l.analyze());
        let mut sim = Sim::default();
        let at = l.world_segments(l.part(ids[2]).unwrap())[0].point_at(20.0);
        let id = sim.place(&net, at, 2).unwrap();
        let mut watch = Watch::default();
        watch.update(&l.control, &net, &sim, false);
        assert_eq!(watch.state(sid), SensorState::default());
        let t = sim.train_mut(id).unwrap();
        if !t.trail[0].forward {
            t.reverse(&net);
        }
        t.set_speed = 300.0;
        let lap: f64 = ids.iter().map(|p| net.nodes[p].paths[0].length).sum();
        let mut was_active = false;
        let mut lit = 0;
        while sim.trains[0].odometer < lap * 2.0 {
            sim.step(&net, &[], 0.02);
            watch.update(&l.control, &net, &sim, true);
            let now = watch.state(sid).active.is_some();
            if now && !was_active {
                lit += 1;
            }
            was_active = now;
        }
        let st = watch.state(sid);
        assert_eq!(st.count, 2, "two laps, two passes");
        assert_eq!(lit, 2);
        assert_eq!(st.last_train.as_deref(), Some(sim.trains[0].name.as_str()));
        watch.reset();
        assert_eq!(watch.state(sid).count, 0);
    }

    #[test]
    fn a_button_sets_a_route_and_back() {
        let cat = catalog::Catalog::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp"),
        )
        .unwrap();
        let mut l = Layout::default();
        let find = |k: &str| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(std::sync::Arc::new);
        crate::templates::build(&mut l, crate::templates::Template::OvalWithPassingLoop, find).unwrap();
        let net = Network::build(&l, &l.analyze());
        let mut sim = Sim::default();
        let plain = l.parts.iter().find(|p| l.def_of(p).ends.len() == 2).unwrap().id;
        l.signals.push(crate::Signal { part: plain, end: 1, closed: false });
        let off = standing(&l, &net, &sim);
        assert_eq!(off.len(), 3, "two turnouts and a signal");
        let t = off.iter().find_map(|o| if let Order::Turnout { part, .. } = o { Some(*part) } else { None }).unwrap();
        sim.throw(&net, t).unwrap();
        l.signals[0].closed = true;
        let (on, off) = differences(&standing(&l, &net, &sim), &off);
        assert_eq!((on.len(), off.len()), (2, 2), "the other turnout is left alone");
        assert!(carry_out(&off, &mut l, &net, &mut sim).is_empty());
        assert_eq!((sim.position(t), l.signals[0].closed), (0, false));
        assert!(carry_out(&on, &mut l, &net, &mut sim).is_empty());
        assert_eq!((sim.position(t), l.signals[0].closed), (1, true));

        let id = l.control.add_button(Vec2::new(120.0, 80.0));
        let b = l.control.button_mut(id).unwrap();
        (b.name, b.on, b.on_script) = ("Voie 2".into(), on, "throw(2)".into());
        let (back, _) = crate::xtc::import_xtc(&crate::xtc_export::export_xtc(&l));
        let c = &back.control.buttons[0];
        assert_eq!((c.name.as_str(), c.on_script.as_str()), ("Voie 2", "throw(2)"));
        assert!(c.at.distance(Vec2::new(120.0, 80.0)) < 0.01);
        assert_eq!(Layout::from_json(&l.to_json()).unwrap().control, l.control);
        l.remove(&[t]);
        assert_eq!(l.control.buttons[0].on.len(), 1, "what is gone is forgotten");
    }

    #[test]
    fn control_survives_the_file_and_follows_removed_parts() {
        let mut l = oval();
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let b = l.control.add_block();
        l.control.toggle_block_part(b, ids[0]);
        l.control.toggle_block_part(b, ids[1]);
        l.control.add_sensor(ids[3], 0, 40.0);
        l.control.motor_mut(ids[4]).name = "Entrée gare".into();
        let back = Layout::from_json(&l.to_json()).unwrap();
        assert_eq!(back.control, l.control);
        l.remove(&[ids[1], ids[3], ids[4]]);
        assert_eq!(l.control.block(b).unwrap().parts, vec![ids[0]]);
        assert!(l.control.sensors.is_empty() && l.control.motors.is_empty());
        // older files have no control section
        let old = l.to_json().replace("\"control\"", "\"ignored\"");
        assert!(Layout::from_json(&old).unwrap().control.blocks.is_empty());
    }

    #[test]
    fn a_refusal_is_told_once() {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&p).unwrap();
        let find = |k: &str| cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new);
        let mut l = Layout::default();
        build(&mut l, Template::OvalWithPassingLoop, find).unwrap();
        let net = Network::build(&l, &l.analyze());
        let mut sim = Sim::default();
        let Order::Turnout { part, .. } = standing(&l, &net, &sim)[0] else { panic!() };
        let straight = l.parts.iter().find(|p| net.nodes[&p.id].positions == 1).unwrap().id;
        let place = net.nodes[&part].point_at(0, true, 90.0).0;
        sim.place(&net, place, 0).unwrap();
        // occupied, not a turnout, occupied again
        let orders = [part, straight, part].map(|part| Order::Turnout { part, position: 1 });
        let refused = carry_out(&orders, &mut l, &net, &mut sim);
        let mut once = refused.clone();
        once.sort_unstable();
        once.dedup();
        assert!(!refused.is_empty() && once.len() == refused.len(), "{refused:?}");
    }
}
