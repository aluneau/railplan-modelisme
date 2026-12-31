//! Running trains on the layout.
//!
//! Trains follow the track network, take turnouts as they are set (and throw a
//! turnout they trail through), stop at buffers and at signals showing danger,
//! and keep their distance from the train ahead. Signals work as automatic
//! block signals: a signal shows danger while the track up to the next signal
//! is occupied, caution when the next signal shows danger, clear otherwise.

use crate::network::{Network, Step};
use crate::{EndRef, Layout, PartId, Signal};
use geom::Vec2;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::f64::consts::FRAC_PI_2;

/// Model acceleration and braking (mm/s²), for an H0 train: 0 → 80 km/h in about 4 s.
const ACCEL: f64 = 65.0;
const BRAKE: f64 = 110.0;
/// Where a train stops before a red signal, a buffer or the train ahead (mm).
const SIGNAL_MARGIN: f64 = 18.0;
const BUFFER_MARGIN: f64 = 4.0;
const TRAIN_MARGIN: f64 = 40.0;
/// How far beyond the normal gap two vehicles can still be coupled (mm).
const COUPLING_REACH: f64 = 6.0;
/// How far a train looks ahead (mm), and how far a block is followed.
const HORIZON: f64 = 4000.0;
const BLOCK_STEPS: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aspect {
    Clear,
    Caution,
    Stop,
}

impl Aspect {
    pub fn label(self) -> &'static str {
        match self {
            Aspect::Clear => lang::tr!("voie libre", "clear", "freie Fahrt"),
            Aspect::Caution => lang::tr!("avertissement", "warning", "Vorsicht"),
            Aspect::Stop => lang::tr!("arrêt", "stop", "Halt"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    /// Speed set to zero by the driver.
    Stopped,
    /// Waiting at a red signal.
    AtSignal,
    /// At a buffer or the end of the track.
    AtBuffer,
    /// Waiting behind another train.
    Blocked,
    /// No current in the rails.
    NoPower,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Running => lang::tr!("en marche", "running", "fährt"),
            Status::Stopped => lang::tr!("à l'arrêt", "standing", "steht"),
            Status::AtSignal => lang::tr!("arrêté au signal", "stopped at the signal", "hält am Signal"),
            Status::AtBuffer => lang::tr!("en bout de voie", "at the end of the track", "am Gleisende"),
            Status::Blocked => {
                lang::tr!("attend le train qui précède", "waiting for the train ahead", "wartet auf den Zug davor")
            }
            Status::NoPower => lang::tr!("sans courant", "no power", "ohne Strom"),
        }
    }
}

/// What a vehicle is: it decides how it is drawn and listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VehicleKind {
    #[default]
    Loco,
    /// A passenger coach (« voiture »).
    Coach,
    /// A goods wagon.
    Wagon,
}

impl VehicleKind {
    pub const ALL: [VehicleKind; 3] = [VehicleKind::Loco, VehicleKind::Coach, VehicleKind::Wagon];

    pub fn label(self) -> &'static str {
        match self {
            VehicleKind::Loco => lang::tr!("Locomotive", "Locomotive", "Lokomotive"),
            VehicleKind::Coach => lang::tr!("Voiture", "Coach", "Personenwagen"),
            VehicleKind::Wagon => lang::tr!("Wagon", "Wagon", "Güterwagen"),
        }
    }
}

/// One vehicle of a train, front to back.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vehicle {
    #[serde(default)]
    pub kind: VehicleKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Length over buffers (mm).
    pub length: f64,
    /// Its own colour; `None`: the train's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Facing the rear of the train.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turned: bool,
}

impl Vehicle {
    /// The vehicles of a quick train: a locomotive and `cars` coaches, sized for the gauge.
    pub fn quick(gauge: f64, cars: usize) -> Vec<Vehicle> {
        let v = |kind, length| Vehicle { kind, name: String::new(), length, color: None, turned: false };
        std::iter::once(v(VehicleKind::Loco, gauge * 11.0))
            .chain((0..cars).map(|_| v(VehicleKind::Coach, gauge * 10.0)))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct Train {
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    /// The vehicles, front first.
    pub consist: Vec<Vehicle>,
    pub gauge: f64,
    /// Scale ratio (87 for H0), for speeds in scale km/h.
    pub ratio: f64,
    /// Speed asked by the driver and actual speed (model mm/s).
    pub set_speed: f64,
    pub speed: f64,
    /// Steps covered by the train, head first. The head is `head_s` into the first one.
    pub trail: VecDeque<Step>,
    pub head_s: f64,
    pub status: Status,
    /// Distance run since placed (mm).
    pub odometer: f64,
    /// Current reaches the motor.
    pub powered: bool,
    /// Digital decoder, used when the layout runs in DCC.
    pub decoder: crate::power::Decoder,
}

impl Train {
    pub fn length(&self) -> f64 {
        let n = self.consist.len();
        self.consist.iter().map(|v| v.length).sum::<f64>() + n.saturating_sub(1) as f64 * self.coupling()
    }
    /// Vehicles that are not locomotives.
    pub fn cars(&self) -> usize {
        self.consist.iter().filter(|v| v.kind != VehicleKind::Loco).count()
    }
    /// A rake of cars left on its own goes nowhere.
    pub fn has_engine(&self) -> bool {
        self.consist.iter().any(|v| v.kind == VehicleKind::Loco)
    }
    fn coupling(&self) -> f64 {
        self.gauge * 0.35
    }
    pub fn kmh(&self, model_mm_s: f64) -> f64 {
        model_mm_s * self.ratio * 3.6 / 1000.0
    }
    pub fn mm_s(&self, kmh: f64) -> f64 {
        kmh * 1000.0 / 3.6 / self.ratio
    }
    pub fn speed_kmh(&self) -> f64 {
        self.kmh(self.speed)
    }

    /// World position and direction of travel at `d` mm behind the head.
    pub fn point_behind(&self, net: &Network, d: f64) -> Option<(Vec2, Vec2)> {
        let (st, s) = self.step_behind(net, d)?;
        Some(net.nodes.get(&st.part)?.point_at(st.path, st.forward, s))
    }

    /// The step standing `d` mm behind the head, and the distance into it (in the direction of travel).
    pub fn step_behind(&self, net: &Network, d: f64) -> Option<(Step, f64)> {
        let mut left = d;
        for (i, &st) in self.trail.iter().enumerate() {
            let avail = if i == 0 { self.head_s } else { net.length(st) };
            if left <= avail || i + 1 == self.trail.len() {
                return Some((st, (avail - left).max(0.0)));
            }
            left -= avail;
        }
        None
    }

    /// Distances behind the head of the front and rear of each vehicle.
    pub fn spans(&self) -> Vec<(f64, f64)> {
        let mut d = 0.0;
        self.consist
            .iter()
            .map(|v| {
                let span = (d, d + v.length);
                d = span.1 + self.coupling();
                span
            })
            .collect()
    }

    /// Each vehicle as (front point, rear point, index in the consist).
    pub fn vehicles(&self, net: &Network) -> Vec<(Vec2, Vec2, usize)> {
        let at = |d: f64| self.point_behind(net, d).map(|(p, _)| p);
        self.spans().into_iter().enumerate().filter_map(|(k, (a, b))| Some((at(a)?, at(b)?, k))).collect()
    }

    /// Colour a vehicle is drawn in.
    pub fn vehicle_color(&self, k: usize) -> [u8; 3] {
        self.consist.get(k).and_then(|v| v.color).unwrap_or(self.color)
    }

    /// Whether the train stands over the point `s` mm along `path` of `part` (walked forwards).
    pub fn covers(&self, net: &Network, part: PartId, path: usize, s: f64) -> bool {
        let len = self.length();
        // distance from the head to the front of each step
        let mut before = 0.0;
        for (i, &st) in self.trail.iter().enumerate() {
            let l = net.length(st);
            let front = if i == 0 { self.head_s } else { l };
            if st.part == part && st.path == path {
                let at = if st.forward { s } else { l - s };
                let back = front - (len - before);
                if at <= front + 1e-6 && at >= back - 1e-6 {
                    return true;
                }
            }
            before += front;
            if before >= len {
                break;
            }
        }
        false
    }

    /// The stretch of each step under the train, from the start of its path (walked forwards).
    fn stretches(&self, net: &Network) -> Vec<(Step, f64, f64)> {
        let mut left = self.length();
        let mut out = Vec::new();
        for (i, &st) in self.trail.iter().enumerate() {
            let l = net.length(st);
            let front = if i == 0 { self.head_s } else { l };
            let back = (front - left).max(0.0);
            out.push(if st.forward { (st, back, front) } else { (st, l - front, l - back) });
            left -= front;
            if left <= 0.0 {
                break;
            }
        }
        out
    }

    /// Whether two trains stand on the same rails.
    fn overlaps(&self, other: &Train, net: &Network) -> bool {
        let mine = self.stretches(net);
        other.stretches(net).iter().any(|(b, b0, b1)| {
            // two ways through the same turnout always meet
            mine.iter().any(|(a, a0, a1)| a.part == b.part && (a.path != b.path || (a0.max(*b0) < a1.min(*b1) - 1.0)))
        })
    }

    /// Covered length: from the head back to the far end of the last step.
    fn covered(&self, net: &Network) -> f64 {
        self.head_s + self.trail.iter().skip(1).map(|&s| net.length(s)).sum::<f64>()
    }

    /// Drop steps the tail has left.
    fn trim(&mut self, net: &Network) {
        let len = self.length();
        let mut total = self.covered(net);
        while self.trail.len() > 1 {
            let back = net.length(*self.trail.back().unwrap());
            if total - back >= len {
                total -= back;
                self.trail.pop_back();
            } else {
                break;
            }
        }
    }

    /// Turn the train round: the tail becomes the head.
    pub fn reverse(&mut self, net: &Network) {
        let back = *self.trail.back().unwrap();
        let back_len = net.length(back);
        // distance of the tail into the last step, in the direction of travel
        let tail_s = if self.trail.len() == 1 {
            (self.head_s - self.length()).max(0.0)
        } else {
            (self.covered(net) - self.length()).max(0.0)
        };
        self.trail = self.trail.iter().rev().map(|s| s.reversed()).collect();
        self.head_s = (back_len - tail_s).max(0.0);
        self.speed = 0.0;
        self.trim(net);
    }

    /// Leave the other way without turning round: the last vehicle now leads.
    pub fn back_up(&mut self, net: &Network) {
        self.reverse(net);
        self.consist.reverse();
        // nothing was lifted off the track: what faced the front now faces the rear
        self.consist.iter_mut().for_each(|v| v.turned = !v.turned);
    }

    /// Parts under the train.
    pub fn parts(&self) -> impl Iterator<Item = PartId> + '_ {
        self.trail.iter().map(|s| s.part)
    }
}

/// A turn of a turntable or a slide of a traverser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BridgeMove {
    pub part: PartId,
    /// Bridge positions (routes) before and after.
    pub from: usize,
    pub to: usize,
    /// Rigid motion of the bridge, in the part's local frame.
    pub motion: geom::Pose,
    /// Trains carried round on the bridge.
    pub carried: usize,
}

const COLORS: [[u8; 3]; 6] =
    [[200, 40, 40], [37, 99, 235], [22, 140, 80], [230, 140, 20], [130, 60, 190], [40, 40, 48]];
fn colour_name(k: usize) -> &'static str {
    [
        lang::tr!("Rouge", "Red", "Rot"),
        lang::tr!("Bleu", "Blue", "Blau"),
        lang::tr!("Vert", "Green", "Grün"),
        "Orange",
        lang::tr!("Violet", "Purple", "Violett"),
        lang::tr!("Noir", "Black", "Schwarz"),
    ][k]
}

/// A train as written in the layout file: where its two ends stand.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedTrain {
    pub name: String,
    pub color: [u8; 3],
    /// Cars behind the locomotive; all a quick train needs (files written before compositions).
    pub cars: usize,
    pub head: Vec2,
    pub tail: Vec2,
    /// The vehicles, front first; empty for a quick train of `cars` coaches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consist: Vec<Vehicle>,
    /// Digital decoder, when it was set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decoder: Option<crate::power::Decoder>,
    /// Speed asked by the driver, in scale km/h.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub kmh: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Everything that moves: trains, turnout positions, signal aspects.
#[derive(Debug, Clone, Default)]
pub struct Sim {
    pub trains: Vec<Train>,
    /// Route set on each turnout (0 when absent).
    pub positions: HashMap<PartId, usize>,
    /// Current aspect of each signal, by the end it stands at.
    pub aspects: HashMap<EndRef, Aspect>,
    next_id: u32,
}

impl Sim {
    pub fn position(&self, part: PartId) -> usize {
        self.positions.get(&part).copied().unwrap_or(0)
    }

    /// Throw a turnout to its next position. Refused while a train stands on it.
    pub fn throw(&mut self, net: &Network, part: PartId) -> Result<usize, &'static str> {
        let n = net.nodes.get(&part).map_or(1, |n| n.positions);
        if n < 2 {
            return Err(lang::tr!(
                "cette pièce n'est pas un aiguillage",
                "this piece is not a turnout",
                "dieses Teil ist keine Weiche"
            ));
        }
        if net.nodes[&part].bridge {
            let next = (self.position(part) + 1) % n;
            return self.move_bridge(net, part, next, false).map(|m| m.to);
        }
        if self.trains.iter().any(|t| t.parts().any(|p| p == part)) {
            return Err(lang::tr!(
                "un train est sur l'aiguillage",
                "a train is on the turnout",
                "auf der Weiche steht ein Zug"
            ));
        }
        let next = (self.position(part) + 1) % n;
        self.positions.insert(part, next);
        Ok(next)
    }

    /// Turn a turntable (or slide a traverser) to bridge position `to`, with a
    /// half turn added when `half_turn`. A train standing wholly on the bridge
    /// goes round with it; a train half on it makes the move refused.
    pub fn move_bridge(
        &mut self,
        net: &Network,
        part: PartId,
        to: usize,
        half_turn: bool,
    ) -> Result<BridgeMove, &'static str> {
        let node =
            net.nodes.get(&part).ok_or(lang::tr!("pièce introuvable", "piece not found", "Teil nicht gefunden"))?;
        let mover = node.def.mover.as_ref().ok_or(lang::tr!(
            "cette pièce n'a pas de pont mobile",
            "this piece has no moving bridge",
            "dieses Teil hat keine bewegliche Bühne"
        ))?;
        if to >= node.positions {
            return Err(lang::tr!("position inconnue", "unknown position", "unbekannte Stellung"));
        }
        let from = self.position(part);
        let track = |route: usize| node.def.segments[node.paths[route].segs[0].0];
        let half_turn = half_turn && matches!(mover, catalog::Mover::Turntable { .. });
        let motion = mover.motion(&track(from), &track(to), half_turn);
        let on: Vec<usize> = (0..self.trains.len()).filter(|&i| self.trains[i].parts().any(|p| p == part)).collect();
        if on.iter().any(|&i| self.trains[i].trail.len() > 1) {
            return Err(lang::tr!(
                "un train est à cheval sur le pont : avancez-le ou reculez-le d'abord",
                "a train is half on the bridge: move it forwards or back first",
                "ein Zug steht nur halb auf der Bühne: Fahren Sie ihn zuerst vor oder zurück"
            ));
        }
        // direction of travel along a path, local frame
        let along = |pi: usize| {
            let (si, rev) = node.paths[pi].segs[0];
            let s = &node.def.segments[si];
            let d = (s.end_point() - s.start_point()).normalized();
            if rev { -d } else { d }
        };
        for &i in &on {
            let t = &mut self.trains[i];
            let st = t.trail[0];
            let dir = if st.forward { along(st.path) } else { -along(st.path) };
            let turned = dir.rotate(motion.heading);
            // the train keeps its place on the bridge: same distance from the end it faces away from
            t.trail[0] = Step { part, path: to, forward: turned.dot(along(to)) > 0.0 };
        }
        self.positions.insert(part, to);
        Ok(BridgeMove { part, from, to, motion, carried: on.len() })
    }

    /// Turn a turntable / slide a traverser to line its bridge up with exit `end`.
    /// When it already is and a train stands on it, a turntable makes a half turn
    /// (to turn a locomotive round).
    pub fn bridge_to_exit(&mut self, net: &Network, part: PartId, end: usize) -> Result<BridgeMove, &'static str> {
        let node =
            net.nodes.get(&part).ok_or(lang::tr!("pièce introuvable", "piece not found", "Teil nicht gefunden"))?;
        let route = node
            .paths
            .iter()
            .find(|p| p.has_end(end))
            .ok_or(lang::tr!("sortie inconnue", "unknown exit", "unbekannter Ausgang"))?
            .route;
        let again = route == self.position(part);
        let carrying = self.trains.iter().any(|t| t.trail.len() == 1 && t.trail[0].part == part);
        self.move_bridge(net, part, route, again && carrying)
    }

    /// Put a train with a locomotive and `cars` cars on the track nearest `at`,
    /// heading the way the track was laid.
    pub fn place(&mut self, net: &Network, at: Vec2, cars: usize) -> Result<u32, &'static str> {
        self.place_with(net, at, |gauge| Vehicle::quick(gauge, cars))
    }

    /// Put a train made of `consist` (front first) on the track nearest `at`.
    pub fn place_consist(&mut self, net: &Network, at: Vec2, consist: Vec<Vehicle>) -> Result<u32, &'static str> {
        if consist.is_empty() {
            return Err(lang::tr!(
                "ce train n'a aucun véhicule",
                "this train has no vehicle",
                "dieser Zug hat kein Fahrzeug"
            ));
        }
        self.place_with(net, at, |_| consist)
    }

    fn place_with(
        &mut self,
        net: &Network,
        at: Vec2,
        consist: impl FnOnce(f64) -> Vec<Vehicle>,
    ) -> Result<u32, &'static str> {
        let (step, s) = net.locate(at, 25.0).ok_or(lang::tr!(
            "cliquez sur une voie",
            "click a track",
            "klicken Sie ein Gleis an"
        ))?;
        let node = &net.nodes[&step.part];
        self.next_id += 1;
        let k = (self.next_id as usize - 1) % COLORS.len();
        let gauge = node.gauge;
        let mut train = Train {
            id: self.next_id,
            name: lang::trf!("Train {}", "Train {}", "Zug {}", colour_name(k)),
            color: COLORS[k],
            consist: consist(gauge),
            gauge,
            ratio: catalog::scale_ratio(&node.def.scale),
            set_speed: 0.0,
            speed: 0.0,
            trail: VecDeque::from([step.reversed()]),
            head_s: net.length(step) - s,
            status: Status::Stopped,
            odometer: 0.0,
            powered: true,
            decoder: crate::power::Decoder::default(),
        };
        // lay the train out behind the clicked point, then face it forward
        let len = train.length();
        let positions = self.positions.clone();
        advance(&mut train, net, &mut self.positions, len);
        self.positions = positions;
        train.reverse(net);
        if self.trains.iter().any(|t| t.overlaps(&train, net)) {
            self.next_id -= 1;
            return Err(lang::tr!(
                "il y a déjà un train à cet endroit",
                "there is already a train here",
                "hier steht schon ein Zug"
            ));
        }
        // turnouts under the train are set the way it stands
        for st in &train.trail {
            if net.nodes[&st.part].positions > 1 {
                self.positions.insert(st.part, net.path(*st).unwrap().route);
            }
        }
        self.trains.push(train);
        Ok(self.next_id)
    }

    /// The trains, to write in the layout file.
    pub fn snapshot(&self, net: &Network) -> Vec<SavedTrain> {
        self.trains
            .iter()
            .filter_map(|t| {
                Some(SavedTrain {
                    name: t.name.clone(),
                    color: t.color,
                    cars: t.cars(),
                    head: t.point_behind(net, 0.0)?.0,
                    tail: t.point_behind(net, t.length())?.0,
                    consist: t.consist.clone(),
                    decoder: (t.decoder != Default::default()).then_some(t.decoder),
                    // rounded: a file must not change because of a float's last digit
                    kmh: (t.kmh(t.set_speed) * 10.0).round() / 10.0,
                })
            })
            .collect()
    }

    /// How the turnouts stand, to write in the layout file: those on another route than their first.
    pub fn turnouts(&self) -> BTreeMap<PartId, usize> {
        self.positions.iter().filter(|(_, r)| **r > 0).map(|(p, r)| (*p, *r)).collect()
    }

    /// Set the turnouts as they were saved. Before the trains, which are laid along the routes set.
    pub fn set_turnouts(&mut self, net: &Network, saved: &BTreeMap<PartId, usize>) {
        let there = |(p, r): &(&PartId, &usize)| net.nodes.get(*p).is_some_and(|n| **r < n.positions);
        self.positions.extend(saved.iter().filter(there).map(|(p, r)| (*p, *r)));
    }

    /// Put saved trains back where they stood, facing the same way. Returns how many could not be placed.
    pub fn restore(&mut self, net: &Network, saved: &[SavedTrain]) -> usize {
        let mut lost = 0;
        for st in saved {
            let put = |sim: &mut Sim, at: Vec2| {
                if st.consist.is_empty() {
                    sim.place(net, at, st.cars)
                } else {
                    sim.place_consist(net, at, st.consist.clone())
                }
            };
            // Laid out behind the head, along the way the track was drawn; or behind the tail, then turned
            // round. The one that stands closest to where it was is kept.
            let mut best: Option<(f64, Sim)> = None;
            for from_tail in [false, true] {
                let mut sim = self.clone();
                let Ok(id) = put(&mut sim, if from_tail { st.tail } else { st.head }) else { continue };
                let t = sim.train_mut(id).unwrap();
                if from_tail {
                    t.reverse(net);
                }
                let at = |back: f64| t.point_behind(net, back).map(|(p, _)| p);
                let off = |p: Option<Vec2>, want: Vec2| p.map_or(f64::INFINITY, |p| p.distance(want));
                let error = off(at(0.0), st.head).max(off(at(t.length()), st.tail));
                if best.as_ref().is_none_or(|b| error < b.0) {
                    best = Some((error, sim));
                }
            }
            let Some((_, sim)) = best else {
                lost += 1;
                continue;
            };
            *self = sim;
            let t = self.trains.last_mut().unwrap();
            t.name = st.name.clone();
            t.color = st.color;
            t.decoder = st.decoder.unwrap_or_default();
            t.set_speed = t.mm_s(st.kmh.clamp(0.0, 1000.0));
        }
        lost
    }

    pub fn train_mut(&mut self, id: u32) -> Option<&mut Train> {
        self.trains.iter_mut().find(|t| t.id == id)
    }

    pub fn remove(&mut self, id: u32) {
        self.trains.retain(|t| t.id != id);
    }

    /// Put back a train taken off earlier, where it was, if the track is still there and free.
    pub fn put_back(&mut self, net: &Network, mut t: Train) -> Result<u32, &'static str> {
        if !t.trail.iter().all(|s| net.path(*s).is_some()) {
            return Err(lang::tr!(
                "La voie où se trouvait ce train a changé",
                "The track this train was on has changed",
                "Das Gleis, auf dem dieser Zug stand, hat sich geändert"
            ));
        }
        if self.trains.iter().any(|x| x.overlaps(&t, net)) {
            return Err(lang::tr!(
                "Un autre train occupe cette voie",
                "Another train is on this track",
                "Auf diesem Gleis steht ein anderer Zug"
            ));
        }
        if self.trains.iter().any(|x| x.id == t.id) {
            t.id = self.trains.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        }
        t.speed = 0.0;
        let id = t.id;
        self.trains.push(t);
        Ok(id)
    }

    /// Uncouple a train after vehicle `k` (0: the first). Both halves stay where they are; the one with
    /// the locomotive keeps the name. Returns the other one.
    pub fn uncouple(&mut self, net: &Network, id: u32, k: usize) -> Result<u32, &'static str> {
        let i = self.trains.iter().position(|t| t.id == id).ok_or(lang::tr!(
            "train introuvable",
            "train not found",
            "Zug nicht gefunden"
        ))?;
        let new_id = self.trains.iter().map(|t| t.id).max().unwrap_or(0).max(self.next_id) + 1;
        let t = &mut self.trains[i];
        if t.speed > 0.0 {
            return Err(lang::tr!(
                "Arrêtez le train avant de le dételer",
                "Stop the train before uncoupling it",
                "Halten Sie den Zug an, bevor Sie ihn abkuppeln"
            ));
        }
        if k + 1 >= t.consist.len() {
            return Err(lang::tr!(
                "Il n'y a rien à dételer ici",
                "There is nothing to uncouple here",
                "Hier gibt es nichts abzukuppeln"
            ));
        }
        let start = t.spans()[k + 1].0;
        let mut rear = t.clone();
        rear.consist = t.consist.split_off(k + 1);
        // the rear half begins further back on the same track
        let mut left = start;
        rear.head_s = loop {
            let avail = if rear.trail.len() == t.trail.len() { t.head_s } else { net.length(rear.trail[0]) };
            if left <= avail || rear.trail.len() == 1 {
                break (avail - left).max(0.0);
            }
            left -= avail;
            rear.trail.pop_front();
        };
        rear.trim(net);
        t.trim(net);
        let other = if t.has_engine() || !rear.has_engine() { &mut rear } else { &mut *t };
        other.id = new_id;
        other.name = if other.has_engine() {
            format!("{} (2)", other.name)
        } else {
            lang::trf!("Rame {}", "Cars {}", "Wagen von {0}", other.name)
        };
        other.decoder = Default::default();
        for half in [&mut *t, &mut rear] {
            (half.set_speed, half.status) = (0.0, Status::Stopped);
        }
        self.next_id = new_id;
        self.trains.insert(i + 1, rear);
        Ok(new_id)
    }

    /// Lift a vehicle off the track and put it back facing the other way; the whole train without `k`.
    pub fn turn_round(&mut self, net: &Network, id: u32, k: Option<usize>) -> Result<(), &'static str> {
        let t = self.trains.iter_mut().find(|t| t.id == id).ok_or(lang::tr!(
            "train introuvable",
            "train not found",
            "Zug nicht gefunden"
        ))?;
        if t.speed > 0.0 {
            return Err(lang::tr!(
                "Arrêtez le train avant de le retourner",
                "Stop the train before turning it round",
                "Halten Sie den Zug an, bevor Sie ihn umdrehen"
            ));
        }
        match k {
            Some(k) => {
                let v = t.consist.get_mut(k).ok_or(lang::tr!(
                    "véhicule introuvable",
                    "vehicle not found",
                    "Fahrzeug nicht gefunden"
                ))?;
                v.turned = !v.turned;
            }
            None => {
                t.reverse(net);
                (t.set_speed, t.status) = (0.0, Status::Stopped);
            }
        }
        Ok(())
    }

    /// A train standing close enough to be coupled to this one.
    pub fn coupling_partner(&self, net: &Network, id: u32) -> Option<u32> {
        let t = self.trains.iter().find(|t| t.id == id)?;
        self.trains.iter().filter(|o| o.id != id).find(|o| touching(net, t, o).is_some()).map(|o| o.id)
    }

    /// Couple two trains that stand end to end. The result keeps the name of the one with a locomotive,
    /// and goes the way `id` was facing.
    pub fn couple(&mut self, net: &Network, id: u32, other: u32) -> Result<u32, &'static str> {
        let find = |id: u32| {
            self.trains.iter().position(|t| t.id == id).ok_or(lang::tr!(
                "train introuvable",
                "train not found",
                "Zug nicht gefunden"
            ))
        };
        let (i, j) = (find(id)?, find(other)?);
        let (a, mut b) = (self.trains[i].clone(), self.trains[j].clone());
        if a.speed > 0.0 || b.speed > 0.0 {
            return Err(lang::tr!(
                "Arrêtez les deux trains avant de les atteler",
                "Stop both trains before coupling them",
                "Halten Sie beide Züge an, bevor Sie sie kuppeln"
            ));
        }
        let (a_front, b_front) = touching(net, &a, &b).ok_or(lang::tr!(
            "Ces trains sont trop loin l'un de l'autre",
            "These trains are too far apart",
            "Diese Züge sind zu weit voneinander entfernt"
        ))?;
        if a_front == b_front {
            b.back_up(net);
        }
        let named = if a.has_engine() || !b.has_engine() { &a } else { &b };
        let (id, name, color, decoder) = (named.id, named.name.clone(), named.color, named.decoder);
        // each car keeps the colour it had
        let paint = |t: &Train| {
            t.consist
                .iter()
                .map(|v| Vehicle { color: v.color.or((t.color != color).then_some(t.color)), ..v.clone() })
                .collect::<Vec<_>>()
        };
        let (front, rear) = if a_front { (&b, &a) } else { (&a, &b) };
        let mut whole = front.clone();
        whole.consist = paint(front);
        whole.consist.extend(paint(rear));
        let joined = front.trail.back() == rear.trail.front();
        whole.trail.extend(rear.trail.iter().skip(usize::from(joined)));
        (whole.id, whole.name, whole.color, whole.decoder) = (id, name, color, decoder);
        (whole.speed, whole.set_speed, whole.status) = (0.0, 0.0, Status::Stopped);
        whole.odometer = a.odometer.max(b.odometer);
        whole.trim(net);
        self.trains[i] = whole;
        self.trains.remove(j);
        Ok(id)
    }

    /// Forget trains and turnout positions that no longer match the track.
    pub fn sync(&mut self, net: &Network) {
        self.trains.retain(|t| t.trail.iter().all(|s| net.path(*s).is_some()));
        self.positions.retain(|p, r| net.nodes.get(p).is_some_and(|n| *r < n.positions));
    }

    fn occupancy(&self) -> HashMap<PartId, Vec<u32>> {
        let mut occ: HashMap<PartId, Vec<u32>> = HashMap::new();
        for t in &self.trains {
            for p in t.parts() {
                occ.entry(p).or_default().push(t.id);
            }
        }
        occ
    }

    /// Where every other train stands.
    fn standing(&self, net: &Network, but: usize) -> Standing {
        let mut out = Standing::new();
        for (_, t) in self.trains.iter().enumerate().filter(|(i, _)| *i != but) {
            let rake = !t.has_engine();
            for (st, from, to) in t.stretches(net) {
                out.entry(st.part).or_default().push(Stretch { rake, path: st.path, from, to });
            }
            // the last step may hold only the end of the train
            for st in &t.trail {
                out.entry(st.part).or_default();
            }
        }
        out
    }

    /// Recompute signal aspects from occupancy and turnout positions.
    pub fn update_signals(&mut self, net: &Network, signals: &[Signal]) {
        let occ = self.occupancy();
        let at: HashMap<EndRef, &Signal> = signals.iter().map(|s| (EndRef { part: s.part, end: s.end }, s)).collect();
        let pos = |p: PartId| self.position(p);
        // first pass: danger or not, and which signal comes next
        let mut first: HashMap<EndRef, (bool, Option<EndRef>)> = HashMap::new();
        for (&here, sig) in &at {
            let mut red = sig.closed;
            let mut next_sig = None;
            match net.links.get(&here).and_then(|&into| net.enter(into, &pos)) {
                None => red = true,
                Some((mut step, _)) => {
                    for _ in 0..BLOCK_STEPS {
                        if occ.contains_key(&step.part) {
                            red = true;
                            break;
                        }
                        let Some(exit) = net.exit(step) else { break };
                        if at.contains_key(&exit) {
                            next_sig = Some(exit);
                            break;
                        }
                        match net.next(step, &pos) {
                            Some((s, _)) => step = s,
                            None => break,
                        }
                    }
                }
            }
            first.insert(here, (red, next_sig));
        }
        self.aspects = first
            .iter()
            .map(|(&e, &(red, next))| {
                let a = if red {
                    Aspect::Stop
                } else if next.is_some_and(|n| first.get(&n).is_some_and(|f| f.0)) {
                    Aspect::Caution
                } else {
                    Aspect::Clear
                };
                (e, a)
            })
            .collect();
    }

    pub fn aspect(&self, part: PartId, end: usize) -> Aspect {
        self.aspects.get(&EndRef { part, end }).copied().unwrap_or(Aspect::Clear)
    }

    /// Advance the simulation by `dt` seconds.
    pub fn step(&mut self, net: &Network, signals: &[Signal], dt: f64) {
        self.update_signals(net, signals);
        for i in 0..self.trains.len() {
            if !self.trains[i].has_engine() {
                let t = &mut self.trains[i];
                (t.speed, t.status) = (0.0, Status::Stopped);
                continue;
            }
            let occ = self.standing(net, i);
            let (limit, why) = look_ahead(&self.trains[i], net, &self.positions, &self.aspects, &occ);
            let t = &mut self.trains[i];
            let cap = (2.0 * BRAKE * limit.max(0.0)).sqrt();
            let target = if t.powered { t.set_speed.min(cap) } else { 0.0 };
            t.speed = if t.speed < target {
                (t.speed + ACCEL * dt).min(target)
            } else {
                (t.speed - 2.5 * BRAKE * dt).max(target)
            };
            if limit <= 0.5 {
                t.speed = 0.0;
            }
            let dist = (t.speed * dt).min(limit.max(0.0));
            let mut positions = std::mem::take(&mut self.positions);
            let run = advance(t, net, &mut positions, dist);
            self.positions = positions;
            t.odometer += run;
            t.status = if !t.powered {
                Status::NoPower
            } else if t.set_speed <= 0.0 {
                Status::Stopped
            } else if t.speed < 1.0 && limit < 60.0 {
                why
            } else {
                Status::Running
            };
        }
    }
}

/// Move the head forward by `dist` (mm). Throws turnouts trailed through.
/// Returns the distance actually run (less at the end of the track).
fn advance(t: &mut Train, net: &Network, positions: &mut HashMap<PartId, usize>, dist: f64) -> f64 {
    let start = t.head_s;
    let mut run = 0.0;
    t.head_s += dist;
    loop {
        let front = t.trail[0];
        let len = net.length(front);
        if t.head_s <= len {
            break;
        }
        let pos = |p: PartId| positions.get(&p).copied().unwrap_or(0);
        match net.next(front, &pos) {
            Some((st, thrown)) => {
                if let Some(r) = thrown {
                    positions.insert(st.part, r);
                }
                t.head_s -= len;
                run += len;
                t.trail.push_front(st);
            }
            None => {
                t.head_s = len;
                break;
            }
        }
    }
    run += t.head_s - start;
    t.trim(net);
    run.max(0.0)
}

/// A stretch of track with a train on it, from the start of its path.
struct Stretch {
    rake: bool,
    path: usize,
    from: f64,
    to: f64,
}

type Standing = HashMap<PartId, Vec<Stretch>>;

/// Which ends of two trains face each other within reach of a coupling: (front of `a`, front of `b`).
fn touching(net: &Network, a: &Train, b: &Train) -> Option<(bool, bool)> {
    let ends = |t: &Train| {
        let (h, d) = t.point_behind(net, 0.0)?;
        let (e, f) = t.point_behind(net, t.length())?;
        // each end with the direction it looks out to
        Some([(true, h, d), (false, e, -f)])
    };
    let reach = a.coupling() + COUPLING_REACH;
    let (x, y) = (ends(a)?, ends(b)?);
    x.iter().find_map(|&(fa, p, u)| {
        y.iter().find(|&&(_, q, v)| p.distance(q) <= reach && u.dot(v) < -0.9).map(|&(fb, ..)| (fa, fb))
    })
}

/// Distance the train may still run, and why it must stop there.
fn look_ahead(
    t: &Train,
    net: &Network,
    positions: &HashMap<PartId, usize>,
    aspects: &HashMap<EndRef, Aspect>,
    occ: &Standing,
) -> (f64, Status) {
    let pos = |p: PartId| positions.get(&p).copied().unwrap_or(0);
    let mut step = t.trail[0];
    let mut d = net.length(step) - t.head_s;
    // distance into a step of the nearest train met there, and the room to leave before it
    let nearest = |st: Step, after: f64| {
        let l = net.length(st);
        occ.get(&st.part)?
            .iter()
            .filter(|o| o.path == st.path)
            .map(|o| (if st.forward { o.from } else { l - o.to }, if o.rake { t.coupling() } else { TRAIN_MARGIN }))
            .filter(|(at, _)| *at >= after)
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    if let Some((at, margin)) = nearest(step, t.head_s - 1.0) {
        return (at - t.head_s - margin, Status::Blocked);
    }
    let mut seen = 0;
    while d < HORIZON && seen < BLOCK_STEPS {
        seen += 1;
        let Some(exit) = net.exit(step) else { return (d - BUFFER_MARGIN, Status::AtBuffer) };
        if aspects.get(&exit) == Some(&Aspect::Stop) {
            return (d - SIGNAL_MARGIN, Status::AtSignal);
        }
        let Some((next, _)) = net.next(step, &pos) else { return (d - BUFFER_MARGIN, Status::AtBuffer) };
        match occ.get(&next.part).map(|o| o.iter().all(|x| x.rake && x.path == next.path)) {
            // cars left alone: come up to them, close enough to couple
            Some(true) if let Some((at, margin)) = nearest(next, 0.0) => {
                return (d + at - margin, Status::Blocked);
            }
            Some(_) => return (d - TRAIN_MARGIN, Status::Blocked),
            None => {}
        }
        d += net.length(next);
        step = next;
    }
    (f64::INFINITY, Status::Running)
}

/// Where to draw a signal: the foot of its post beside the track, and the
/// direction of travel it faces.
pub fn signal_marker(layout: &Layout, sig: &Signal) -> Option<(Vec2, Vec2)> {
    let end = layout.world_end(sig.part, sig.end)?;
    let gauge = catalog::gauge_mm(&layout.def_of(layout.part(sig.part)?).scale);
    let dir = Vec2::from_angle(end.heading);
    let right = Vec2::from_angle(end.heading - FRAC_PI_2);
    Some((end.pos - dir * (gauge * 0.8) + right * (gauge * 1.9), dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{Template, build};
    use catalog::{Catalog, PartDef};
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn layout(t: Template) -> Layout {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/params/HO-Trix C-Track.xtp");
        let cat = Catalog::load(&p).unwrap();
        let mut l = Layout::default();
        let find = |k: &str| -> Option<Arc<PartDef>> {
            cat.parts.iter().find(|p| p.article.ends_with(k)).cloned().map(Arc::new)
        };
        build(&mut l, t, find).unwrap();
        l
    }

    fn net(l: &Layout) -> Network {
        Network::build(l, &l.analyze())
    }

    fn run(sim: &mut Sim, net: &Network, l: &Layout, secs: f64) {
        for _ in 0..(secs * 50.0) as usize {
            sim.step(net, &l.signals, 0.02);
        }
    }

    fn on_track(l: &Layout) -> Vec2 {
        let p = &l.parts[2];
        l.world_segments(p)[0].point_at(10.0)
    }

    #[test]
    fn every_part_has_a_way_through() {
        let l = layout(Template::OvalWithPassingLoop);
        let n = net(&l);
        for (id, node) in &n.nodes {
            assert!(!node.paths.is_empty(), "{id}");
            let ways = if node.positions > 1 { node.positions } else { 1 };
            assert_eq!(node.paths.len(), ways, "{}", node.def.description);
        }
    }

    #[test]
    fn a_train_runs_round_the_oval_at_its_speed() {
        let l = layout(Template::Oval);
        let n = net(&l);
        let mut sim = Sim::default();
        let id = sim.place(&n, on_track(&l), 3).unwrap();
        let t = sim.train_mut(id).unwrap();
        assert!((t.covered(&n) - t.length()).abs() < 1.0 || t.trail.len() > 1);
        t.set_speed = t.mm_s(60.0);
        let v = t.set_speed;
        run(&mut sim, &n, &l, 60.0);
        let t = &sim.trains[0];
        assert_eq!(t.status, Status::Running);
        assert!((t.speed - v).abs() < 1e-6);
        // 60 s at 60 km/h scale, minus the run-up
        let expect = v * 60.0 - v * v / (2.0 * ACCEL);
        assert!((t.odometer - expect).abs() < v * 0.02, "{} vs {expect}", t.odometer); // one time step
        // the train still covers exactly its length
        assert!(t.covered(&n) >= t.length() - 1e-6);
        assert!(t.covered(&n) - n.length(*t.trail.back().unwrap()) < t.length() + 1e-6);
    }

    #[test]
    fn reversing_twice_puts_the_train_back() {
        let l = layout(Template::Oval);
        let n = net(&l);
        let mut sim = Sim::default();
        let id = sim.place(&n, on_track(&l), 2).unwrap();
        let t = sim.train_mut(id).unwrap();
        let head = t.point_behind(&n, 0.0).unwrap().0;
        let tail = t.point_behind(&n, t.length()).unwrap().0;
        t.reverse(&n);
        assert!(t.point_behind(&n, 0.0).unwrap().0.distance(tail) < 1e-6);
        t.reverse(&n);
        assert!(t.point_behind(&n, 0.0).unwrap().0.distance(head) < 1e-6);
    }

    #[test]
    fn saved_trains_come_back_where_and_how_they_stood() {
        let mut l = layout(Template::Oval);
        let n = net(&l);
        let mut sim = Sim::default();
        let a = sim.place(&n, on_track(&l), 2).unwrap();
        let far = l.world_segments(&l.parts[12])[0].point_at(10.0);
        let b = sim.place(&n, far, 1).unwrap();
        sim.train_mut(b).unwrap().reverse(&n);
        sim.train_mut(a).unwrap().name = "Mon express".into();
        l.trains = sim.snapshot(&n);
        // through the file format
        let back: Layout = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back.trains, l.trains);
        let mut again = Sim::default();
        assert_eq!(again.restore(&n, &back.trains), 0);
        assert_eq!(again.snapshot(&n).len(), 2);
        for (was, now) in l.trains.iter().zip(again.snapshot(&n)) {
            assert_eq!((was.name.as_str(), was.cars), (now.name.as_str(), now.cars));
            assert!(was.head.distance(now.head) < 1.0 && was.tail.distance(now.tail) < 1.0, "{was:?} vs {now:?}");
        }
    }

    #[test]
    fn each_vehicle_has_its_own_length_and_colour() {
        let l = layout(Template::Oval);
        let n = net(&l);
        let mut sim = Sim::default();
        let v = |kind, length, color| Vehicle { kind, name: String::new(), length, color, turned: false };
        let consist = vec![
            v(VehicleKind::Loco, 200.0, Some([1, 2, 3])),
            v(VehicleKind::Wagon, 100.0, None),
            v(VehicleKind::Coach, 280.0, None),
        ];
        let id = sim.place_consist(&n, on_track(&l), consist).unwrap();
        let t = sim.train_mut(id).unwrap();
        let c = t.coupling();
        assert!((t.length() - (580.0 + 2.0 * c)).abs() < 1e-9);
        assert_eq!(t.cars(), 2);
        let cars = t.vehicles(&n);
        assert_eq!(cars.iter().map(|x| x.2).collect::<Vec<_>>(), vec![0, 1, 2]);
        // chords are a little shorter than the arc on curves
        for ((a, b, k), want) in cars.iter().zip([200.0, 100.0, 280.0]) {
            let d = a.distance(*b);
            assert!(d <= want + 1e-6 && d > want * 0.95, "vehicle {k}: {d} vs {want}");
        }
        assert_eq!(t.vehicle_color(0), [1, 2, 3]);
        assert_eq!(t.vehicle_color(1), t.color);
        assert!(sim.place_consist(&n, on_track(&l), Vec::new()).is_err());
        // the quick train is a locomotive and its coaches
        let q = Vehicle::quick(16.5, 3);
        assert_eq!(q.len(), 4);
        assert_eq!(q[0].kind, VehicleKind::Loco);
    }

    #[test]
    fn a_train_covers_the_track_under_it_only() {
        let l = layout(Template::Oval);
        let n = net(&l);
        let mut sim = Sim::default();
        let id = sim.place(&n, on_track(&l), 2).unwrap();
        let t = sim.train_mut(id).unwrap();
        let head_step = t.trail[0];
        let len = n.length(head_step);
        let s_fwd = |travel: f64| if head_step.forward { travel } else { len - travel };
        assert!(t.covers(&n, head_step.part, head_step.path, s_fwd(t.head_s - 1.0)));
        if t.head_s + 2.0 < len {
            assert!(!t.covers(&n, head_step.part, head_step.path, s_fwd(t.head_s + 2.0)), "ahead of the head");
        }
        let free: Vec<PartId> = l.parts.iter().map(|p| p.id).filter(|p| !t.parts().any(|q| q == *p)).collect();
        assert!(free.iter().all(|&p| !t.covers(&n, p, 0, 10.0)));
    }

    #[test]
    fn compositions_are_saved_with_the_layout() {
        let mut l = layout(Template::Oval);
        let n = net(&l);
        let mut sim = Sim::default();
        let consist = vec![
            Vehicle {
                kind: VehicleKind::Loco,
                name: "BR 218".into(),
                length: 190.0,
                color: Some([200, 0, 0]),
                turned: false,
            },
            Vehicle { kind: VehicleKind::Wagon, name: "Tombereau".into(), length: 110.0, color: None, turned: true },
        ];
        sim.place_consist(&n, on_track(&l), consist.clone()).unwrap();
        l.trains = sim.snapshot(&n);
        assert_eq!(l.trains[0].cars, 1);
        let back = Layout::from_json(&l.to_json()).unwrap();
        let mut again = Sim::default();
        assert_eq!(again.restore(&n, &back.trains), 0);
        assert_eq!(again.trains[0].consist, consist);
        // a file from before compositions: just a number of cars
        let old = r#"{"name":"Rouge","color":[200,40,40],"cars":3,"head":{"x":0,"y":0},"tail":{"x":0,"y":0}}"#;
        let st: SavedTrain = serde_json::from_str(old).unwrap();
        assert!(st.consist.is_empty());
        let mut s2 = Sim::default();
        let mut st = st;
        st.head = l.trains[0].head;
        st.tail = l.trains[0].tail;
        s2.restore(&n, &[st]);
        assert_eq!(s2.trains[0].consist.len(), 4);
    }

    #[test]
    fn cars_are_left_behind_and_picked_up_again() {
        let l = layout(Template::Oval);
        let n = net(&l);
        let mut sim = Sim::default();
        let id = sim.place(&n, on_track(&l), 3).unwrap();
        let before = sim.trains[0].vehicles(&n);
        assert!(sim.uncouple(&n, id, 3).is_err(), "nothing behind the last car");
        let rake = sim.uncouple(&n, id, 1).unwrap();
        let after: Vec<_> = sim.trains.iter().flat_map(|t| t.vehicles(&n)).collect();
        for (a, b) in before.iter().zip(&after) {
            assert!(a.0.distance(b.0) < 1e-6 && a.1.distance(b.1) < 1e-6, "nothing moved");
        }
        assert_eq!((sim.trains[0].consist.len(), sim.trains[1].consist.len()), (2, 2));
        assert_eq!(sim.coupling_partner(&n, id), Some(rake));

        // both halves survive the file, though they share a piece of track
        let saved = sim.snapshot(&n);
        let mut again = Sim::default();
        assert_eq!(again.restore(&n, &saved), 0);
        assert_eq!(
            again.snapshot(&n).iter().map(|t| &t.consist).collect::<Vec<_>>(),
            saved.iter().map(|t| &t.consist).collect::<Vec<_>>()
        );

        // the engine leaves, goes all the way round, and stops against the other end of its cars
        for t in &mut sim.trains {
            t.set_speed = t.mm_s(60.0);
        }
        let still = sim.trains[1].point_behind(&n, 0.0).unwrap().0;
        run(&mut sim, &n, &l, 5.0);
        assert_eq!(sim.coupling_partner(&n, id), None);
        assert!(sim.couple(&n, id, rake).is_err());
        run(&mut sim, &n, &l, 60.0);
        assert_eq!((sim.trains[0].status, sim.trains[0].speed), (Status::Blocked, 0.0));
        assert_eq!(sim.trains[1].point_behind(&n, 0.0).unwrap().0, still, "cars do not move alone");
        assert!(!sim.trains[0].overlaps(&sim.trains[1], &n));
        assert_eq!(sim.coupling_partner(&n, id), Some(rake));
        let whole = sim.couple(&n, id, rake).unwrap();
        assert_eq!((whole, sim.trains.len(), sim.trains[0].consist.len()), (id, 1, 4));
        let kinds: Vec<_> = sim.trains[0].consist.iter().map(|v| v.kind == VehicleKind::Loco).collect();
        assert_eq!(kinds, [false, false, true, false], "the cars are now pushed");
        let spans = sim.trains[0].vehicles(&n);
        assert!(spans[0].0.distance(still) < 200.0 * 3.0);
        sim.trains[0].set_speed = 100.0;
        run(&mut sim, &n, &l, 10.0);
        assert!(sim.trains[0].odometer > 100.0 && sim.trains[0].status == Status::Running);
    }

    #[test]
    fn trains_stop_at_the_buffer() {
        let l = layout(Template::OvalWithSiding);
        let n = net(&l);
        // the bumper and the track just before it
        let bumper = l.parts.iter().find(|p| l.def_of(p).ends.len() == 1).unwrap();
        let joint = l.world_end(bumper.id, 0).unwrap();
        let mut sim = Sim::default();
        // place a short train on the siding, heading for the bumper
        let at = joint.pos + Vec2::from_angle(joint.heading) * 150.0;
        let id = sim.place(&n, at, 0).unwrap();
        let t = sim.train_mut(id).unwrap();
        let (_, dir) = t.point_behind(&n, 0.0).unwrap();
        if dir.dot(Vec2::from_angle(joint.heading)) > 0.0 {
            t.reverse(&n); // was heading away from the bumper
        }
        t.set_speed = t.mm_s(40.0);
        run(&mut sim, &n, &l, 30.0);
        let t = &sim.trains[0];
        assert_eq!(t.status, Status::AtBuffer);
        assert_eq!(t.speed, 0.0);
        assert_eq!(t.trail[0].part, bumper.id);
    }

    #[test]
    fn turnouts_send_trains_their_way_and_trailing_throws_them() {
        let l = layout(Template::OvalWithPassingLoop);
        let n = net(&l);
        let turnouts: Vec<PartId> = n.nodes.iter().filter(|(_, n)| n.positions > 1).map(|(&id, _)| id).collect();
        assert_eq!(turnouts.len(), 2);
        for position in [0, 1] {
            let mut sim = Sim::default();
            let id = sim.place(&n, on_track(&l), 1).unwrap();
            for &t in &turnouts {
                sim.positions.insert(t, position);
            }
            sim.train_mut(id).unwrap().set_speed = 200.0;
            let mut routes_taken = HashSet::new();
            for _ in 0..3000 {
                sim.step(&n, &[], 0.02);
                let head = sim.trains[0].trail[0];
                // from the second turnout on: the train no longer stands where it was put
                if turnouts.contains(&head.part) && sim.trains[0].odometer > 1500.0 {
                    routes_taken.insert(n.path(head).unwrap().route);
                }
            }
            // facing the points: the set route; trailing: the turnout is thrown to let the train through
            assert_eq!(routes_taken, HashSet::from([position]), "position {position}");
            assert!(sim.trains[0].odometer > 5000.0);
        }
    }

    #[test]
    fn block_signals_keep_trains_apart() {
        let mut l = layout(Template::Oval);
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        // four blocks: two trains need at least three to keep moving
        let n0 = net(&l);
        let exit_end = |id: PartId| n0.nodes[&id].paths[0].to.unwrap();
        for k in [0, 5, 10, 15] {
            l.toggle_signal(ids[k], exit_end(ids[k]));
        }
        let n = net(&l);
        let mut sim = Sim::default();
        let p1 = l.world_segments(l.part(ids[3]).unwrap())[0].point_at(20.0);
        let p2 = l.world_segments(l.part(ids[13]).unwrap())[0].point_at(20.0);
        let t1 = sim.place(&n, p1, 1).unwrap();
        let t2 = sim.place(&n, p2, 1).unwrap();
        for id in [t1, t2] {
            let t = sim.train_mut(id).unwrap();
            if !t.trail[0].forward {
                t.reverse(&n);
            }
        }
        sim.train_mut(t1).unwrap().set_speed = 300.0;
        sim.train_mut(t2).unwrap().set_speed = 150.0;
        let mut stops = 0;
        for _ in 0..30_000 {
            sim.step(&n, &l.signals, 0.02);
            let occ = sim.occupancy();
            assert!(occ.values().all(|v| v.len() == 1), "two trains on one part");
            stops += sim.trains.iter().filter(|t| t.status == Status::AtSignal).count();
            for t in &sim.trains {
                assert_ne!(t.status, Status::AtBuffer);
            }
        }
        assert!(stops > 0, "the fast train had to wait at a signal");
        assert!(sim.trains.iter().all(|t| t.odometer > 10_000.0), "both trains kept moving");
    }

    #[test]
    fn two_trains_and_two_blocks_wait_for_each_other() {
        let mut l = layout(Template::Oval);
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let n0 = net(&l);
        for k in [0, 10] {
            l.toggle_signal(ids[k], n0.nodes[&ids[k]].paths[0].to.unwrap());
        }
        let n = net(&l);
        let mut sim = Sim::default();
        for k in [3, 13] {
            let id = sim.place(&n, l.world_segments(l.part(ids[k]).unwrap())[0].point_at(20.0), 1).unwrap();
            let t = sim.train_mut(id).unwrap();
            if !t.trail[0].forward {
                t.reverse(&n);
            }
            t.set_speed = 200.0;
        }
        run(&mut sim, &n, &l, 30.0);
        // as on a real railway: each train waits for the block the other occupies
        assert!(sim.trains.iter().all(|t| t.status == Status::AtSignal));
    }

    #[test]
    fn signal_aspects() {
        let mut l = layout(Template::Oval);
        let ids: Vec<PartId> = l.parts.iter().map(|p| p.id).collect();
        let n0 = net(&l);
        let to = |id: PartId| n0.nodes[&id].paths[0].to.unwrap();
        let (s1, s2) = (ids[0], ids[10]);
        l.toggle_signal(s1, to(s1));
        l.toggle_signal(s2, to(s2));
        let n = net(&l);
        let mut sim = Sim::default();
        sim.update_signals(&n, &l.signals);
        assert_eq!(sim.aspect(s1, to(s1)), Aspect::Clear);
        // a train in the block after s2 → s2 red, s1 (protecting the block before) caution
        sim.place(&n, l.world_segments(l.part(ids[15]).unwrap())[0].point_at(30.0), 0).unwrap();
        sim.update_signals(&n, &l.signals);
        assert_eq!(sim.aspect(s2, to(s2)), Aspect::Stop);
        assert_eq!(sim.aspect(s1, to(s1)), Aspect::Caution);
        l.signals[0].closed = true;
        sim.update_signals(&n, &l.signals);
        assert_eq!(sim.aspect(s1, to(s1)), Aspect::Stop);
    }

    #[test]
    fn throwing_a_turnout_under_a_train_is_refused() {
        let l = layout(Template::OvalWithPassingLoop);
        let n = net(&l);
        let turnout = *n.nodes.iter().find(|(_, n)| n.positions > 1).unwrap().0;
        let mut sim = Sim::default();
        assert_eq!(sim.throw(&n, turnout), Ok(1));
        assert_eq!(sim.throw(&n, turnout), Ok(0));
        let at = l.world_segments(l.part(turnout).unwrap())[0].point_at(30.0);
        sim.place(&n, at, 0).unwrap();
        assert!(sim.throw(&n, turnout).is_err());
    }

    #[test]
    fn signals_follow_their_part_and_vanish_with_it() {
        let mut l = layout(Template::Oval);
        let id = l.parts[0].id;
        assert!(l.toggle_signal(id, 1));
        assert!(signal_marker(&l, &l.signals[0]).is_some());
        let json = l.to_json();
        assert_eq!(Layout::from_json(&json).unwrap().signals.len(), 1);
        l.remove(&[id]);
        assert!(l.signals.is_empty());
    }

    #[test]
    fn turnouts_are_saved_and_trains_come_back_on_the_branch() {
        let mut l = layout(Template::OvalWithPassingLoop);
        let n = net(&l);
        let turnouts: Vec<PartId> = l.parts.iter().map(|p| p.id).filter(|p| n.nodes[p].positions > 1).collect();
        assert_eq!(turnouts.len(), 2);
        for diverging in [vec![], vec![turnouts[0]], turnouts.clone()] {
            // a train on every piece in turn, either way round
            for (k, p) in l.parts.clone().iter().enumerate() {
                let mut sim = Sim::default();
                for &t in &diverging {
                    sim.throw(&n, t).unwrap();
                }
                let id = sim.place(&n, l.world_segments(p)[0].point_at(40.0), 3).unwrap();
                if k % 2 == 1 {
                    sim.train_mut(id).unwrap().reverse(&n);
                }
                l.trains = sim.snapshot(&n);
                l.turnouts = sim.turnouts();
                let back = Layout::from_json(&l.to_json()).unwrap();
                assert_eq!(back, l);
                let mut again = Sim::default();
                again.set_turnouts(&n, &back.turnouts);
                assert_eq!(again.restore(&n, &back.trains), 0);
                let (was, now) = (&l.trains[0], &again.snapshot(&n)[0]);
                assert!(
                    was.head.distance(now.head) < 1.0 && was.tail.distance(now.tail) < 1.0,
                    "{diverging:?}, {}: {was:?} became {now:?}",
                    p.id
                );
                assert_eq!(again.turnouts(), l.turnouts);
            }
        }
        // a position the piece does not have, or a piece that is gone
        let mut sim = Sim::default();
        sim.set_turnouts(&n, &[(turnouts[0], 7), (99_999, 1)].into());
        assert!(sim.turnouts().is_empty());
    }
}
