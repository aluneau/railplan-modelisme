//! The electrical side of a two-rail layout, for those who want it: which
//! stretches of track are fed together, where the rails must be insulated,
//! which way each circuit drives trains, and what makes a short circuit.
//!
//! Sources: NEM 630 and 631 (12 V in H0; the rail on the right in the direction
//! of travel is positive, however the locomotive stands), the Trix start booklet
//! (circuits split by insulated joints, a feed about every two metres), the Roco
//! 10767 manual (a reversing section is insulated at both ends and longer than
//! the longest train) and the RailCommunity standards for DCC (see [`crate::dcc`]).

use crate::dcc::{Packet, Steps};
use crate::network::{Network, Step};
use crate::sim::{Sim, Train, VehicleKind};
use crate::{EndRef, Layout, PartId};
use geom::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

/// Rated voltage in H0 (NEM 630), and what a motor needs to start turning.
pub const MAX_VOLTS: f64 = 12.0;
pub const START_VOLTS: f64 = 2.5;
/// Scale speed at the rated voltage, or on the last DCC step (km/h).
pub const TOP_KMH: f64 = 160.0;
/// Track fed by one pair of wires (mm).
pub const FEED_EVERY: f64 = 2000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum System {
    /// Electricity left aside: trains just run.
    #[default]
    Off,
    /// Direct current: the voltage in the rails sets speed and direction.
    Analog,
    Dcc,
}

/// What is saved with the layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PowerSettings {
    pub system: System,
    /// Blocks fed through a reversing-loop module (DCC).
    pub reversers: BTreeSet<u32>,
    /// Current the booster can give (A).
    pub booster_amps: f64,
}

impl Default for PowerSettings {
    fn default() -> Self {
        PowerSettings { system: System::Off, reversers: BTreeSet::new(), booster_amps: 3.0 }
    }
}

impl PowerSettings {
    pub fn is_default(&self) -> bool {
        *self == PowerSettings::default()
    }
}

/// A circuit: a block, or connected track outside any block (named by its first part).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ZoneId {
    Block(u32),
    Rest(PartId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub id: ZoneId,
    pub name: String,
    pub parts: Vec<PartId>,
    /// Track length (mm).
    pub length: f64,
    /// Where to connect the two wires.
    pub feeds: Vec<PartId>,
    /// The track comes back on itself the other way round inside the zone: its two rails touch.
    pub shorted: bool,
}

/// A joint whose rails must be insulated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub at: Vec2,
    pub ends: (EndRef, EndRef),
    /// The rails swap sides here (reversing loop, triangle).
    pub crossed: bool,
}

/// How the track divides into circuits.
#[derive(Debug, Clone, Default)]
pub struct Wiring {
    pub zones: Vec<Zone>,
    pub cuts: Vec<Cut>,
    zone_of: HashMap<PartId, usize>,
    /// +1 when the positive rail is on the right walking the path forwards, for a positive circuit.
    orient: HashMap<(PartId, usize), i8>,
}

impl Wiring {
    pub fn build(layout: &Layout, net: &Network) -> Wiring {
        let mut ids: Vec<PartId> = net.nodes.keys().copied().collect();
        ids.sort_unstable();
        let block: HashMap<PartId, u32> =
            layout.control.blocks.iter().flat_map(|b| b.parts.iter().map(move |&p| (p, b.id))).collect();
        let bridge = |p: PartId| net.nodes.get(&p).is_some_and(|n| n.bridge);
        // two parts share a circuit unless a block border or a moving bridge lies between them
        let same = |a: PartId, b: PartId| !bridge(a) && !bridge(b) && block.get(&a) == block.get(&b);

        let mut w = Wiring::default();
        // ---- zones: pieces of connected track first
        let mut piece_of: HashMap<PartId, usize> = HashMap::new();
        let mut pieces: Vec<Vec<PartId>> = Vec::new();
        for &first in &ids {
            if piece_of.contains_key(&first) {
                continue;
            }
            let mut queue = VecDeque::from([first]);
            piece_of.insert(first, pieces.len());
            let mut parts = Vec::new();
            while let Some(p) = queue.pop_front() {
                parts.push(p);
                for end in 0..net.nodes[&p].def.ends.len() {
                    if let Some(o) = net.links.get(&EndRef { part: p, end })
                        && same(p, o.part)
                        && !piece_of.contains_key(&o.part)
                    {
                        piece_of.insert(o.part, pieces.len());
                        queue.push_back(o.part);
                    }
                }
            }
            pieces.push(parts);
        }
        let track = |p: PartId| -> f64 {
            // the longest way through: branches of a turnout share their bed
            net.nodes[&p].paths.iter().map(|q| q.length).fold(0.0, f64::max)
        };
        let mut rest = 0;
        for parts in &pieces {
            let mut feeds = vec![parts[0]];
            let mut run = 0.0;
            for &p in parts {
                run += track(p);
                if run > FEED_EVERY {
                    feeds.push(p);
                    run = 0.0;
                }
            }
            let length = parts.iter().map(|&p| track(p)).sum::<f64>();
            let b = block.get(&parts[0]).filter(|_| !bridge(parts[0]));
            let zone = match b.and_then(|&b| w.zones.iter().position(|z| z.id == ZoneId::Block(b))) {
                // a block in several pieces: each needs its own wires
                Some(i) => {
                    let z = &mut w.zones[i];
                    z.parts.extend(parts);
                    z.feeds.extend(feeds);
                    z.length += length;
                    i
                }
                None => {
                    let (id, name) = match b {
                        Some(&b) => (ZoneId::Block(b), layout.control.block(b).unwrap().name.clone()),
                        None if bridge(parts[0]) => {
                            (ZoneId::Rest(parts[0]), lang::tr!("Pont", "Bridge", "Bühne").to_owned())
                        }
                        None => {
                            rest += 1;
                            let name = if rest == 1 {
                                lang::tr!("Voie principale", "Main line", "Hauptstrecke").into()
                            } else {
                                lang::trf!("Voie principale {rest}", "Main line {rest}", "Hauptstrecke {rest}")
                            };
                            (ZoneId::Rest(parts[0]), name)
                        }
                    };
                    w.zones.push(Zone { id, name, parts: parts.clone(), length, feeds, shorted: false });
                    w.zones.len() - 1
                }
            };
            w.zone_of.extend(parts.iter().map(|&p| (p, zone)));
        }

        // ---- polarity: follow the rails, inside the circuits first, then across the cuts
        type Way = (PartId, usize);
        let mut inner: HashMap<Way, Vec<(Way, i8)>> = HashMap::new();
        let mut outer: HashMap<Way, Vec<(Way, i8)>> = HashMap::new();
        // walking out of a path through an end: +1 when that is walking it forwards
        let leaving = |p: PartId, pi: usize, end: usize| if net.nodes[&p].paths[pi].to == Some(end) { 1i8 } else { -1 };
        for &p in &ids {
            let node = &net.nodes[&p];
            for (i, a) in node.paths.iter().enumerate() {
                for (j, _) in node.paths.iter().enumerate().filter(|&(j, _)| j != i && !node.bridge) {
                    // branches of a turnout share the rails of their common end
                    for end in (0..node.def.ends.len()).filter(|&e| a.has_end(e) && node.paths[j].has_end(e)) {
                        let s = leaving(p, i, end) * leaving(p, j, end);
                        inner.entry((p, i)).or_default().push(((p, j), s));
                    }
                }
                for end in 0..node.def.ends.len() {
                    if !a.has_end(end) {
                        continue;
                    }
                    let Some(&o) = net.links.get(&EndRef { part: p, end }) else { continue };
                    let Some(other) = net.nodes.get(&o.part) else { continue };
                    for (j, b) in other.paths.iter().enumerate() {
                        if b.has_end(o.end) {
                            // leaving one is entering the other
                            let s = -leaving(p, i, end) * leaving(o.part, j, o.end);
                            let map = if same(p, o.part) { &mut inner } else { &mut outer };
                            map.entry((p, i)).or_default().push(((o.part, j), s));
                        }
                    }
                }
            }
        }
        let ways: Vec<Way> = ids.iter().flat_map(|&p| (0..net.nodes[&p].paths.len()).map(move |i| (p, i))).collect();
        // each cluster is walked inside its circuit; crossing a cut starts the next one
        for &start in &ways {
            if w.orient.contains_key(&start) {
                continue;
            }
            let mut borders: VecDeque<(Way, i8)> = VecDeque::from([(start, 1)]);
            while let Some((from, sign)) = borders.pop_front() {
                if w.orient.contains_key(&from) {
                    continue;
                }
                w.orient.insert(from, sign);
                let mut queue = VecDeque::from([from]);
                while let Some(a) = queue.pop_front() {
                    let s = w.orient[&a];
                    for &(b, k) in inner.get(&a).into_iter().flatten() {
                        match w.orient.get(&b) {
                            None => {
                                w.orient.insert(b, s * k);
                                queue.push_back(b);
                            }
                            Some(&t) if t != s * k => w.zones[w.zone_of[&a.0]].shorted = true,
                            _ => {}
                        }
                    }
                    borders.extend(outer.get(&a).into_iter().flatten().map(|&(b, k)| (b, s * k)));
                }
            }
        }

        // ---- joints to insulate
        let mut links: Vec<(EndRef, EndRef)> = net.links.iter().map(|(a, b)| (*a, *b)).collect();
        links.retain(|(a, b)| (a.part, a.end) < (b.part, b.end) && w.zone_of[&a.part] != w.zone_of[&b.part]);
        links.sort_by_key(|(a, _)| (a.part, a.end));
        for (a, b) in links {
            if bridge(a.part) || bridge(b.part) {
                continue; // the pit is a gap already
            }
            let Some(at) = layout.world_end(a.part, a.end) else { continue };
            let sign = |e: EndRef| {
                let node = &net.nodes[&e.part];
                node.paths
                    .iter()
                    .position(|p| p.has_end(e.end))
                    .map_or(1, |i| w.orient[&(e.part, i)] * leaving(e.part, i, e.end))
            };
            w.cuts.push(Cut { at: at.pos, ends: (a, b), crossed: sign(a) == sign(b) });
        }
        w
    }

    pub fn zone_of(&self, part: PartId) -> Option<&Zone> {
        self.zones.get(*self.zone_of.get(&part)?)
    }

    pub fn zone(&self, id: ZoneId) -> Option<&Zone> {
        self.zones.iter().find(|z| z.id == id)
    }

    /// +1 when a train on this step runs the way a positive circuit drives it.
    pub fn along(&self, st: Step) -> i8 {
        let o = self.orient.get(&(st.part, st.path)).copied().unwrap_or(1);
        if st.forward { o } else { -o }
    }

    /// Circuits whose rails cross over at one of their borders: reversing sections.
    pub fn crossed_zones(&self) -> BTreeSet<ZoneId> {
        let zone = |e: EndRef| self.zone_of(e.part).map(|z| z.id);
        self.cuts.iter().filter(|c| c.crossed).flat_map(|c| [zone(c.ends.0), zone(c.ends.1)]).flatten().collect()
    }
}

/// Digital side of a train: its decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Decoder {
    pub address: u16,
    pub steps: Steps,
    /// Functions F0 (lights) to F4.
    pub functions: [bool; 5],
    pub forward: bool,
}

impl Default for Decoder {
    /// Decoders leave the factory with address 3.
    fn default() -> Self {
        Decoder { address: 3, steps: Steps::S128, functions: [true, false, false, false, false], forward: true }
    }
}

/// Something to put right, and how.
#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    pub text: String,
    /// It stops trains from running; otherwise a recommendation.
    pub serious: bool,
}

/// A command sent on the rails.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub what: String,
    pub packet: Packet,
}

/// Current drawn by a train (A). A round figure for H0 motors, for the meters only.
pub fn train_amps(t: &Train) -> f64 {
    let engines = t.consist.iter().filter(|v| v.kind == VehicleKind::Loco).count().max(1) as f64;
    let share = (t.speed_kmh() / TOP_KMH).clamp(0.0, 1.0);
    if t.speed > 1.0 { engines * (0.15 + 0.35 * share) } else { 0.02 }
}

/// Live state of the supply. Nothing of it is saved.
#[derive(Debug, Clone)]
pub struct Power {
    /// Analog: voltage given to each circuit, its sign being the direction.
    pub volts: BTreeMap<ZoneId, f64>,
    /// Circuits cut off by their protection after a short circuit.
    pub tripped: BTreeSet<ZoneId>,
    /// DCC: the track signal is on.
    pub on: bool,
    /// Last commands sent, newest first.
    pub sent: VecDeque<Sent>,
    known: HashMap<u32, (Decoder, u8)>,
}

impl Default for Power {
    fn default() -> Self {
        Power {
            volts: BTreeMap::new(),
            tripped: BTreeSet::new(),
            on: true,
            sent: VecDeque::new(),
            known: HashMap::new(),
        }
    }
}

impl Power {
    pub fn volts_of(&self, zone: ZoneId) -> f64 {
        self.volts.get(&zone).copied().unwrap_or(0.0)
    }

    fn send(&mut self, what: String, packet: Packet) {
        self.sent.push_front(Sent { what, packet });
        self.sent.truncate(40);
    }

    /// A turnout or a signal is told to move.
    pub fn send_accessory(&mut self, address: u32, straight: bool, what: String) {
        if self.on
            && let Some(p) = Packet::accessory(address, straight)
        {
            self.send(what, p);
        }
    }

    pub fn amps(&self, sim: &Sim) -> f64 {
        sim.trains.iter().filter(|t| t.powered).map(train_amps).sum()
    }

    /// Turn the knob of a circuit. Back at zero, its breaker closes again.
    pub fn turn(&mut self, zone: ZoneId, volts: f64) {
        self.volts.insert(zone, volts);
        if volts == 0.0 {
            self.tripped.remove(&zone);
        }
    }

    /// Close the breakers again, with the knobs of the circuits that tripped at zero: left where they
    /// were, a train still across the cut would trip them again at once.
    pub fn reset(&mut self) {
        for z in std::mem::take(&mut self.tripped) {
            self.volts.insert(z, 0.0);
        }
        self.on = true;
    }

    /// Give the trains their orders for this instant. Returns the names of circuits that just tripped.
    pub fn drive(&mut self, set: &PowerSettings, w: &Wiring, net: &Network, sim: &mut Sim) -> Vec<String> {
        if set.system == System::Off {
            sim.trains.iter_mut().for_each(|t| t.powered = true);
            return Vec::new();
        }
        self.tripped.retain(|z| w.zone(*z).is_some());
        let mut trips: BTreeSet<ZoneId> = BTreeSet::new();
        // rails that touch
        let fed = |p: &Power, z: ZoneId| match set.system {
            System::Analog => p.volts_of(z).abs() > 0.1 && !p.tripped.contains(&z),
            _ => p.on,
        };
        trips.extend(w.zones.iter().filter(|z| z.shorted && fed(self, z.id)).map(|z| z.id));
        // wheels bridging a cut between rails of opposite polarity
        for t in &sim.trains {
            for (a, b) in t.trail.iter().zip(t.trail.iter().skip(1)) {
                let (Some(za), Some(zb)) = (w.zone_of(a.part), w.zone_of(b.part)) else { continue };
                let moving = net.nodes.get(&a.part).is_some_and(|n| n.bridge)
                    || net.nodes.get(&b.part).is_some_and(|n| n.bridge);
                if za.id == zb.id || moving {
                    continue; // a turntable's bridge changes its polarity as it turns
                }
                let sign = |z: ZoneId, st: Step| {
                    let v = if set.system == System::Analog { self.volts_of(z) } else { 1.0 };
                    f64::from(w.along(st)) * v
                };
                let has_module = |z: ZoneId| {
                    set.system == System::Dcc && matches!(z, ZoneId::Block(b) if set.reversers.contains(&b))
                };
                let live = fed(self, za.id) && fed(self, zb.id);
                if live && sign(za.id, *a) * sign(zb.id, *b) < 0.0 && !has_module(za.id) && !has_module(zb.id) {
                    trips.extend([za.id, zb.id]);
                }
            }
        }
        if set.system == System::Dcc && self.on && self.amps(sim) > set.booster_amps {
            trips.extend(w.zones.iter().map(|z| z.id));
        }
        let mut news = Vec::new();
        for z in trips {
            // one booster feeds everything: a short stops the whole layout
            let fresh = self.tripped.insert(z);
            if fresh && let Some(z) = w.zone(z) {
                news.push(z.name.clone());
            }
        }
        if set.system == System::Dcc && !self.tripped.is_empty() {
            self.on = false;
        }

        match set.system {
            System::Analog => {
                for t in &mut sim.trains {
                    self.drive_analog(w, net, t);
                }
            }
            _ => self.drive_dcc(sim),
        }
        news
    }

    fn drive_analog(&self, w: &Wiring, net: &Network, t: &mut Train) {
        // the locomotive takes its current where it stands
        let engine = t.consist.iter().position(|v| v.kind == VehicleKind::Loco).unwrap_or(0);
        let (a, b) = t.spans()[engine];
        let Some((st, _)) = t.step_behind(net, (a + b) / 2.0) else { return };
        let Some(zone) = w.zone_of(st.part) else { return };
        let v = if self.tripped.contains(&zone.id) { 0.0 } else { self.volts_of(zone.id) };
        t.powered = v.abs() >= START_VOLTS;
        let kmh = ((v.abs() - START_VOLTS) / (MAX_VOLTS - START_VOLTS)).clamp(0.0, 1.0) * TOP_KMH;
        // on a bridge the polarity follows the track it is lined up with: keep the way the train runs
        let bridge = net.nodes.get(&st.part).is_some_and(|n| n.bridge);
        if !t.powered || bridge || f64::from(w.along(st)) * v > 0.0 {
            t.set_speed = if t.powered { t.mm_s(kmh.max(5.0)) } else { 0.0 };
        } else if t.speed < 1.0 {
            t.back_up(net);
        } else {
            t.set_speed = 0.0;
        }
    }

    fn drive_dcc(&mut self, sim: &mut Sim) {
        // what the driver changed, told to every decoder with that address
        let mut news: Vec<(u16, Decoder, f64)> = Vec::new();
        for t in &mut sim.trains {
            t.powered = self.on;
            let step = t.decoder.steps.nearest(t.kmh(t.set_speed) / TOP_KMH);
            let now = (t.decoder, step);
            let old = self.known.insert(t.id, now);
            if old == Some(now) {
                continue;
            }
            if self.on {
                let d = t.decoder;
                let way = if d.forward {
                    lang::tr!("avant", "forward", "vorwärts")
                } else {
                    lang::tr!("arrière", "reverse", "rückwärts")
                };
                if old.is_none_or(|(o, s)| (o.address, o.steps, o.forward, s) != (d.address, d.steps, d.forward, step))
                {
                    let what = if step == 0 {
                        lang::trf!("Loco {} : arrêt", "Loco {}: stop", "Lok {0}: Halt", d.address)
                    } else {
                        lang::trf!(
                            "Loco {} : cran {step}/{}, marche {way}",
                            "Loco {}: step {step}/{}, {way}",
                            "Lok {0}: Fahrstufe {step}/{1}, {way}",
                            d.address,
                            d.steps.count()
                        )
                    };
                    self.send(what, Packet::speed(d.address, d.steps, step, d.forward, d.functions[0]));
                }
                if old.is_none_or(|(o, _)| o.functions != d.functions) {
                    let on: Vec<String> = (0..5).filter(|&i| d.functions[i]).map(|i| format!("F{i}")).collect();
                    let on = if on.is_empty() { lang::tr!("aucune", "none", "keine").into() } else { on.join(" ") };
                    self.send(
                        lang::trf!(
                            "Loco {} : fonctions {on}",
                            "Loco {}: functions {on}",
                            "Lok {0}: Funktionen {on}",
                            d.address
                        ),
                        Packet::functions(d.address, d.functions),
                    );
                }
            }
            if old.is_some() {
                news.push((t.decoder.address, t.decoder, t.set_speed));
            }
        }
        for (address, d, speed) in news {
            for t in sim.trains.iter_mut().filter(|t| t.decoder.address == address) {
                t.decoder.functions = d.functions;
                t.set_speed = speed;
                self.known.insert(t.id, (t.decoder, t.decoder.steps.nearest(t.kmh(speed) / TOP_KMH)));
            }
        }
        let alive: HashSet<u32> = sim.trains.iter().map(|t| t.id).collect();
        self.known.retain(|id, _| alive.contains(id));
    }
}

/// What to put right in the wiring before switching on.
pub fn advice(layout: &Layout, w: &Wiring, net: &Network, sim: &Sim) -> Vec<Advice> {
    let mut out = Vec::new();
    let set = &layout.power;
    if set.system == System::Off {
        return out;
    }
    let mut add = |serious: bool, text: String| out.push(Advice { text, serious });
    let longest = sim.trains.iter().map(Train::length).fold(0.0, f64::max);
    for z in w.zones.iter().filter(|z| z.shorted) {
        add(
            true,
            lang::trf!(
                "Court-circuit dans « {} » : la voie revient sur elle-même en sens inverse. \
                 Mettez la boucle dans un canton à part, isolé à ses deux bouts.",
                "Short circuit in “{}”: the track comes back on itself the other way round. Put the loop in a \
block of its own, insulated at both ends.",
                "Kurzschluss in „{0}“: Das Gleis kommt andersherum zu sich selbst zurück. Legen Sie die \
                 Schleife in einen eigenen, an beiden Enden getrennten Block.",
                z.name
            ),
        );
    }
    let crossed = w.crossed_zones();
    let blocks: Vec<&Zone> =
        w.zones.iter().filter(|z| crossed.contains(&z.id) && matches!(z.id, ZoneId::Block(_))).collect();
    let handled = |z: &Zone| matches!(z.id, ZoneId::Block(b) if set.reversers.contains(&b));
    // each place where the rails cross needs a module on one side: that of another loop is no help
    let mut bare: BTreeSet<ZoneId> = BTreeSet::new();
    for c in w.cuts.iter().filter(|c| c.crossed) {
        let sides: Vec<&Zone> = [c.ends.0, c.ends.1].iter().filter_map(|e| w.zone_of(e.part)).collect();
        if !sides.iter().any(|z| handled(z)) {
            bare.extend(sides.iter().map(|z| z.id).filter(|z| matches!(z, ZoneId::Block(_))));
        }
    }
    if set.system == System::Dcc && !bare.is_empty() {
        let names: Vec<String> = blocks
            .iter()
            .filter(|z| bare.contains(&z.id))
            .map(|z| lang::trf!("« {} »", "“{}”", "„{0}“", z.name))
            .collect();
        add(
            true,
            lang::trf!(
                "Les rails se croisent à l'entrée de {} : cochez « module de boucle » pour la boucle.",
                "The rails cross at the way into {}: tick “loop module” for the loop.",
                "An der Einfahrt in {0} kreuzen sich die Schienen: Kreuzen Sie für die Schleife \
                 „Kehrschleifenmodul“ an.",
                names.join(", ")
            ),
        );
    }
    for z in blocks.iter().filter(|z| set.system == System::Analog || handled(z)) {
        if longest > z.length {
            add(
                true,
                lang::trf!(
                    "« {} » doit être plus long que le plus long train ({:.0} cm).",
                    "“{}” must be longer than the longest train ({:.0} cm).",
                    "„{0}“ muss länger sein als der längste Zug ({1:.0} cm).",
                    z.name,
                    longest / 10.0
                ),
            );
        }
    }
    if set.system == System::Dcc {
        let mut seen: BTreeMap<u16, Vec<&str>> = BTreeMap::new();
        for t in &sim.trains {
            seen.entry(t.decoder.address).or_default().push(&t.name);
        }
        for (a, names) in seen.iter().filter(|(_, n)| n.len() > 1) {
            add(
                false,
                lang::trf!(
                    "{} ont la même adresse {a} : ils obéissent ensemble.",
                    "{} have the same address {a}: they obey together.",
                    "{0} haben dieselbe Adresse {a}: Sie gehorchen gemeinsam.",
                    names.join(lang::tr!(" et ", " and ", " und "))
                ),
            );
        }
        let bare = net
            .nodes
            .iter()
            .filter(|(id, n)| n.positions > 1 && !n.bridge && layout.control.motor(**id).is_none())
            .count();
        if bare > 0 {
            add(
                false,
                if bare == 1 {
                    lang::tr!(
                        "Un aiguillage sans adresse : la centrale ne peut pas le commander.",
                        "One turnout without an address: the command station cannot throw it.",
                        "Eine Weiche ohne Adresse: Die Zentrale kann sie nicht stellen."
                    )
                    .into()
                } else {
                    lang::trf!(
                        "{bare} aiguillages sans adresse : la centrale ne peut pas les commander.",
                        "{bare} turnouts without an address: the command station cannot throw them.",
                        "{bare} Weichen ohne Adresse: Die Zentrale kann sie nicht stellen."
                    )
                },
            );
        }
        if !layout.control.duplicate_addresses().is_empty() {
            add(
                false,
                lang::tr!(
                    "Des aiguillages ont la même adresse : ils basculeront ensemble.",
                    "Some turnouts have the same address: they will be thrown together.",
                    "Einige Weichen haben dieselbe Adresse: Sie werden gemeinsam gestellt."
                )
                .into(),
            );
        }
    } else if w.zones.len() == 1 && sim.trains.len() > 1 {
        add(
            false,
            lang::tr!(
                "Un seul circuit : tous les trains roulent ensemble, dans le même sens. \
             Créez des cantons pour les commander séparément.",
                "A single circuit: all trains run together, in the same direction. Create blocks to control \
them separately.",
                "Ein einziger Stromkreis: Alle Züge fahren gemeinsam in dieselbe Richtung. Legen Sie Blöcke \
                 an, um sie einzeln zu steuern."
            )
            .into(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};
    use catalog::Catalog;
    use geom::Pose;
    use std::sync::Arc;

    fn part(k: &str) -> Arc<catalog::PartDef> {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        thread_local!(static CAT: std::cell::OnceCell<Catalog> = const { std::cell::OnceCell::new() });
        CAT.with(|c| {
            let c = c.get_or_init(|| Catalog::load(&p).unwrap());
            Arc::new(c.parts.iter().find(|p| p.article.ends_with(k)).unwrap().clone())
        })
    }

    fn layout(t: Template) -> Layout {
        let mut l = Layout::default();
        build(&mut l, t, |k| Some(part(k))).unwrap();
        l
    }

    fn net(l: &Layout) -> Network {
        Network::build(l, &l.analyze())
    }

    /// Make a layout whose track comes back on itself: a wye of flex around a turnout.
    fn balloon() -> (Layout, PartId, Vec<PartId>) {
        let mut l = Layout::default();
        let t = l.add_part(&part("62611"), Pose::new(Vec2::ZERO, 0.0));
        let ends = l.world_ends(l.part(t).unwrap());
        // the two branches joined by a wide loop, in three pieces
        let (a, b) = (ends[1], ends[2]);
        let far = ends[1].pos.lerp(ends[2].pos, 0.5) + Vec2::new(900.0, 0.0);
        let stop = |y: f64, h: f64| Pose::new(far + Vec2::new(0.0, y), h);
        let mut loop_parts = Vec::new();
        let (p, q) = (stop(-300.0, -std::f64::consts::FRAC_PI_2), stop(300.0, std::f64::consts::FRAC_PI_2));
        let (low, high) = if a.pos.y < b.pos.y { (a, b) } else { (b, a) };
        for (from, to) in [(low, p), (p.reversed(), q.reversed()), (q, high)] {
            let segs = crate::flex::join(from, to, crate::flex::Ease::None, 0.0).expect("a curve");
            let (s, e) = (from.reversed(), to.reversed());
            let def = crate::flex::flex_part("HO", &segs, s, e);
            loop_parts.push(l.add_part(&Arc::new(def.0), def.1));
        }
        (l, t, loop_parts)
    }

    #[test]
    fn an_oval_is_one_sound_circuit() {
        for t in Template::ALL {
            let l = layout(t);
            let w = Wiring::build(&l, &net(&l));
            assert_eq!(w.zones.len(), 1, "{t:?}");
            assert!(!w.zones[0].shorted, "{t:?}: an oval never shorts, sidings included");
            assert!(w.cuts.is_empty());
            let z = &w.zones[0];
            assert!(z.feeds.len() as f64 >= (z.length / FEED_EVERY).floor(), "{t:?}: a feed every two metres");
        }
    }

    #[test]
    fn a_block_is_cut_off_at_both_ends() {
        let mut l = layout(Template::Oval);
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let b = l.control.add_block();
        ids[2..6].iter().for_each(|&p| {
            l.control.toggle_block_part(b, p);
        });
        let w = Wiring::build(&l, &net(&l));
        assert_eq!((w.zones.len(), w.cuts.len()), (2, 2));
        assert!(w.cuts.iter().all(|c| !c.crossed) && w.zones.iter().all(|z| !z.shorted));
        assert_eq!(w.zone_of(ids[3]).unwrap().id, ZoneId::Block(b));
    }

    #[test]
    fn the_polarity_drives_trains_and_not_the_way_they_stand() {
        let mut l = layout(Template::Oval);
        l.power.system = System::Analog;
        let net = net(&l);
        let w = Wiring::build(&l, &net);
        let mut sim = Sim::default();
        let at = |i: usize| l.part_bounds(&l.parts[i]).center();
        sim.place(&net, at(0), 0).unwrap();
        sim.place(&net, at(10), 0).unwrap();
        sim.trains[1].reverse(&net); // nose to nose
        let mut p = Power::default();
        let z = w.zones[0].id;
        let run = |p: &mut Power, sim: &mut Sim, secs: f64| {
            for _ in 0..(secs / 0.02) as usize {
                p.drive(&l.power, &w, &net, sim);
                sim.step(&net, &[], 0.02);
            }
        };
        run(&mut p, &mut sim, 1.0);
        assert!(sim.trains.iter().all(|t| t.speed == 0.0 && t.status == crate::sim::Status::NoPower));
        for v in [8.0, -8.0] {
            p.volts.insert(z, v);
            run(&mut p, &mut sim, 6.0);
            for t in &sim.trains {
                assert!(t.speed > 50.0, "{} runs at {v} V", t.name);
                assert_eq!(f64::from(w.along(t.trail[0])), v.signum(), "{} follows the polarity", t.name);
            }
        }
        assert!(p.tripped.is_empty());
    }

    #[test]
    fn opposite_circuits_short_when_a_train_bridges_the_cut() {
        let mut l = layout(Template::Oval);
        l.power.system = System::Analog;
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let b = l.control.add_block();
        ids[..10].iter().for_each(|&p| {
            l.control.toggle_block_part(b, p);
        });
        let net = net(&l);
        let w = Wiring::build(&l, &net);
        let mut sim = Sim::default();
        sim.place(&net, l.part_bounds(&l.parts[4]).center(), 1).unwrap();
        for (other, trips) in [(6.0, false), (-6.0, true)] {
            let mut sim = sim.clone();
            let volts = w.zones.iter().map(|z| (z.id, if z.id == ZoneId::Block(b) { 6.0 } else { other })).collect();
            let mut p = Power { volts, ..Default::default() };
            for _ in 0..1500 {
                p.drive(&l.power, &w, &net, &mut sim);
                sim.step(&net, &[], 0.02);
            }
            assert_eq!(!p.tripped.is_empty(), trips, "{other} V beyond the cut");
            assert_eq!(sim.trains[0].speed == 0.0, trips);
        }
    }

    #[test]
    fn a_tripped_circuit_can_be_reset_with_the_train_still_across_the_cut() {
        let mut l = layout(Template::Oval);
        l.power.system = System::Analog;
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let b = l.control.add_block();
        ids[..10].iter().for_each(|&p| {
            l.control.toggle_block_part(b, p);
        });
        let net = net(&l);
        let w = Wiring::build(&l, &net);
        let mut sim = Sim::default();
        sim.place(&net, l.part_bounds(&l.parts[4]).center(), 1).unwrap();
        let mut p = Power::default();
        let run = |p: &mut Power, sim: &mut Sim| {
            for _ in 0..1500 {
                p.drive(&l.power, &w, &net, sim);
                sim.step(&net, &[], 0.02);
            }
        };
        for by_knob in [false, true] {
            p.turn(ZoneId::Block(b), 6.0);
            w.zones.iter().filter(|z| z.id != ZoneId::Block(b)).for_each(|z| p.turn(z.id, -6.0));
            run(&mut p, &mut sim);
            assert_eq!(p.tripped.len(), 2);
            if by_knob {
                w.zones.iter().for_each(|z| p.turn(z.id, 0.0));
            } else {
                p.reset();
            }
            run(&mut p, &mut sim);
            assert!(p.tripped.is_empty(), "stays closed, by knob: {by_knob}");
            // both circuits the same way: the train leaves
            w.zones.iter().for_each(|z| p.turn(z.id, 6.0));
            run(&mut p, &mut sim);
            assert!(p.tripped.is_empty() && sim.trains[0].speed > 50.0, "runs again, by knob: {by_knob}");
        }
    }

    #[test]
    fn a_reversing_loop_needs_its_own_section_and_a_module() {
        let (mut l, _, loop_parts) = balloon();
        l.power.system = System::Dcc;
        assert_eq!(l.analyze().joints.len(), 4, "the loop is closed");
        let n = net(&l);
        let w = Wiring::build(&l, &n);
        assert!(w.zones[0].shorted, "the two rails touch");
        assert!(advice(&l, &w, &n, &Sim::default())[0].serious);
        // the loop in a block of its own
        let b = l.control.add_block();
        loop_parts.iter().for_each(|&p| {
            l.control.toggle_block_part(b, p);
        });
        let w = Wiring::build(&l, &n);
        assert!(w.zones.iter().all(|z| !z.shorted));
        assert_eq!(w.cuts.len(), 2);
        assert_eq!(w.cuts.iter().filter(|c| c.crossed).count(), 1, "right at one end, crossed at the other");
        for module in [false, true] {
            if module {
                l.power.reversers.insert(b);
            }
            let mut sim = Sim::default();
            sim.place(&n, l.part_bounds(l.part(loop_parts[1]).unwrap()).center(), 0).unwrap();
            let mut p = Power::default();
            let mut trips = 0;
            // both ways out of the loop: one of them crosses the rails
            for back in [false, true] {
                if back {
                    sim.trains[0].reverse(&n);
                }
                sim.trains[0].set_speed = sim.trains[0].mm_s(80.0);
                for _ in 0..1200 {
                    trips += p.drive(&l.power, &w, &n, &mut sim).len();
                    sim.step(&n, &[], 0.02);
                }
                p.reset();
                sim.trains.clear();
                sim.place(&n, l.part_bounds(l.part(loop_parts[1]).unwrap()).center(), 0).unwrap();
            }
            assert_eq!(trips == 0, module, "module: {module}, trips: {trips}");
            assert_eq!(advice(&l, &w, &n, &sim).iter().any(|a| a.serious), !module);
        }
    }

    #[test]
    fn decoders_with_one_address_obey_together() {
        let mut l = layout(Template::Oval);
        l.power.system = System::Dcc;
        let n = net(&l);
        let w = Wiring::build(&l, &n);
        let mut sim = Sim::default();
        sim.place(&n, l.part_bounds(&l.parts[0]).center(), 0).unwrap();
        sim.place(&n, l.part_bounds(&l.parts[10]).center(), 0).unwrap();
        let mut p = Power::default();
        p.drive(&l.power, &w, &n, &mut sim);
        sim.trains[1].decoder.address = 7;
        p.drive(&l.power, &w, &n, &mut sim);
        sim.trains[0].set_speed = sim.trains[0].mm_s(80.0);
        p.drive(&l.power, &w, &n, &mut sim);
        assert_eq!(sim.trains[1].set_speed, 0.0);
        assert_eq!(p.sent[0].packet, Packet::speed(3, Steps::S128, 63, true, true));
        sim.trains[1].decoder.address = 3;
        p.drive(&l.power, &w, &n, &mut sim);
        sim.trains[0].set_speed = sim.trains[0].mm_s(40.0);
        p.drive(&l.power, &w, &n, &mut sim);
        assert!((sim.trains[1].kmh(sim.trains[1].set_speed) - 40.0).abs() < 1e-6, "same address, same order");
        // power off: everyone stops, the orders stay
        p.on = false;
        p.drive(&l.power, &w, &n, &mut sim);
        assert!(sim.trains.iter().all(|t| !t.powered && t.set_speed > 0.0));
    }

    #[test]
    fn the_module_of_one_loop_is_no_help_to_another() {
        // the same loop twice
        let (mut l, _, one) = balloon();
        let other = l.clone();
        let copy = l.insert(&other, Vec2::new(0.0, 3000.0));
        let two: Vec<PartId> = copy[1..].to_vec();
        l.power.system = System::Dcc;
        let blocks = [one, two].map(|parts| {
            let b = l.control.add_block();
            parts.into_iter().for_each(|p| {
                l.control.toggle_block_part(b, p);
            });
            b
        });
        let n = net(&l);
        let serious = |l: &Layout| {
            let a = advice(l, &Wiring::build(l, &n), &n, &Sim::default());
            a.into_iter().filter(|a| a.serious).map(|a| a.text).collect::<Vec<_>>()
        };
        let names = blocks.map(|b| l.control.block(b).unwrap().name.clone());
        let both = serious(&l);
        assert!(both.len() == 1 && names.iter().all(|n| both[0].contains(n)), "{both:?}");
        l.power.reversers.insert(blocks[0]);
        let left = serious(&l);
        assert!(left.len() == 1 && left[0].contains(&names[1]) && !left[0].contains(&names[0]), "{left:?}");
        l.power.reversers.insert(blocks[1]);
        assert!(serious(&l).is_empty());
        // a deleted block takes its module with it, a copied one brings it along
        let mut m = Layout::default();
        m.insert(&l, Vec2::ZERO);
        assert_eq!(m.power.reversers.len(), 2);
        m.remove_block(blocks[1]);
        let new = m.control.add_block();
        assert!(!m.power.reversers.contains(&new));
        m.clear();
        assert!(m.power.reversers.is_empty());
    }
}
