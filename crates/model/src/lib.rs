//! The layout document: placed track parts, the table, editing operations,
//! and analysis (connections, open ends, gaps, bill of materials).

mod analysis;
pub mod buildings;
pub mod clearance;
pub mod control;
pub mod decor;
pub mod dxf;
pub mod easing;
pub mod edit;
pub mod elevation;
pub mod flex;
pub mod handlaid;
mod history;
pub mod linework;
pub mod network;
pub mod pieces;
pub mod shaping;
pub mod sim;
pub mod table;
pub mod units;

pub mod dcc;
pub mod power;
pub mod shelf;
pub mod stock;
pub mod templates;
pub mod wiring;
pub mod xtc;
mod xtc_draw;
pub mod xtc_export;

pub use analysis::{Analysis, BomLine, EndRef, Gap};
pub use history::History;
pub use table::{Board, Table};

use catalog::PartDef;
use geom::{Bounds, Pose, Segment, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Two ends are joined when closer than this (mm)…
pub const JOIN_DISTANCE: f64 = 0.5;
/// …and their headings are opposite within this (radians, 1°).
pub const JOIN_ANGLE: f64 = 0.017_453_3;

/// File format version of the native `.railplan.json` document.
pub const FORMAT_VERSION: u32 = 1;

pub type PartId = u64;

/// System name of flex track pieces; they are grouped as one line in the parts list.
pub const FLEX_SYSTEM: &str = "Voie flexible";

/// The name of a range of pieces as shown. Ours are kept in French in the files, whatever the language.
pub fn system_name(system: &str) -> &str {
    match system {
        FLEX_SYSTEM => lang::tr!(FLEX_SYSTEM, "Flexible track", "Flexgleis"),
        handlaid::HANDLAID_SYSTEM => lang::tr!(handlaid::HANDLAID_SYSTEM, "Hand-laid track", "Selbstbaugleis"),
        catalog::TURNTABLE_SYSTEM => lang::tr!(catalog::TURNTABLE_SYSTEM, "Turntable", "Drehscheibe"),
        catalog::TRAVERSER_SYSTEM => lang::tr!(catalog::TRAVERSER_SYSTEM, "Traverser", "Schiebebühne"),
        catalog::custom::TITLE => lang::tr!(catalog::custom::TITLE, "My pieces", "Meine Teile"),
        _ => system,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedPart {
    pub id: PartId,
    /// Key into [`Layout::defs`].
    pub def: String,
    /// Local → world transform.
    pub transform: Pose,
    #[serde(default)]
    pub layer: usize,
    #[serde(default, skip_serializing_if = "Structure::is_ground")]
    pub structure: Structure,
    /// Parts with the same number are picked together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
    #[serde(default, skip_serializing_if = "pieces::TrackLook::is_normal")]
    pub look: pieces::TrackLook,
    /// How far its name was moved from the middle of the piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<Vec2>,
}

/// What the track runs on: drawn differently, so hidden track stays readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Structure {
    #[default]
    Ground,
    Tunnel,
    Bridge,
}

impl Structure {
    pub fn is_ground(&self) -> bool {
        *self == Structure::Ground
    }
    pub fn label(self) -> &'static str {
        match self {
            Structure::Ground => lang::tr!("Au sol", "On the ground", "Auf dem Boden"),
            Structure::Tunnel => lang::tr!("En tunnel", "In a tunnel", "Im Tunnel"),
            Structure::Bridge => lang::tr!("Sur un pont", "On a bridge", "Auf einer Brücke"),
        }
    }
}

/// A lineside signal at one end of a part. It protects the track beyond that
/// end, for trains leaving the part through it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Signal {
    pub part: PartId,
    pub end: usize,
    /// Held at danger by the operator.
    #[serde(default)]
    pub closed: bool,
}

/// What the signals of a layout look like. They all work the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SignalLook {
    #[default]
    Light,
    /// A mast with an arm: level for stop, half raised for caution, upright for clear.
    Semaphore,
}

impl SignalLook {
    fn is_light(&self) -> bool {
        *self == SignalLook::Light
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub format: u32,
    pub name: String,
    pub table: Table,
    pub parts: Vec<PlacedPart>,
    /// Definitions of every part used, so a file opens even without its catalogue.
    pub defs: BTreeMap<String, Arc<PartDef>>,
    #[serde(default)]
    pub signals: Vec<Signal>,
    #[serde(default, skip_serializing_if = "SignalLook::is_light")]
    pub signal_look: SignalLook,
    /// Heights fixed by the user; the others are computed.
    #[serde(default)]
    pub heights: Vec<elevation::HeightMark>,
    #[serde(default)]
    pub relief: elevation::ReliefSettings,
    #[serde(default)]
    pub decor: Vec<decor::Decor>,
    /// Trains standing on the track, put back when the layout is opened.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trains: Vec<sim::SavedTrain>,
    /// Route set on each turnout and position of each bridge when the layout was saved, the first
    /// one left out: put back when it is opened.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub turnouts: BTreeMap<PartId, usize>,
    #[serde(default = "decor::default_layers")]
    pub layers: Vec<decor::Layer>,
    /// Layer new parts and decor go on.
    #[serde(default)]
    pub current_layer: usize,
    #[serde(default)]
    pub background: Option<decor::Background>,
    /// Blocks, sensors and switch motors.
    #[serde(default, skip_serializing_if = "control::Control::is_empty")]
    pub control: control::Control,
    /// Electrical side, when the user wants it.
    #[serde(default, skip_serializing_if = "power::PowerSettings::is_default")]
    pub power: power::PowerSettings,
    /// Free notes about the project.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    next_id: PartId,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            format: FORMAT_VERSION,
            name: lang::tr!("Nouveau réseau", "New layout", "Neue Anlage").into(),
            table: Table::default(),
            parts: Vec::new(),
            defs: BTreeMap::new(),
            signals: Vec::new(),
            signal_look: SignalLook::default(),
            heights: Vec::new(),
            relief: elevation::ReliefSettings::default(),
            decor: Vec::new(),
            trains: Vec::new(),
            turnouts: BTreeMap::new(),
            layers: decor::default_layers(),
            current_layer: 0,
            background: None,
            control: control::Control::default(),
            power: Default::default(),
            notes: String::new(),
            next_id: 1,
        }
    }
}

/// Largest number a piece may have in a file: room is left to add others.
const MAX_ID: PartId = PartId::MAX / 2;

#[derive(Debug)]
pub enum FileError {
    Io(std::io::Error),
    Format(serde_json::Error),
    TooNew(u32),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::Io(e) => write!(f, "{e}"),
            FileError::Format(e) => {
                write!(f, "{}", lang::trf!("fichier invalide : {e}", "not a valid file: {e}", "ungültige Datei: {e}"))
            }
            FileError::TooNew(v) => write!(
                f,
                "{}",
                lang::trf!(
                    "fichier créé par une version plus récente (format {v})",
                    "file made by a newer version (format {v})",
                    "Datei aus einer neueren Version (Format {v})"
                )
            ),
        }
    }
}

impl std::error::Error for FileError {}

impl Layout {
    // ---------- persistence ----------

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("layout serialises")
    }

    pub fn from_json(s: &str) -> Result<Layout, FileError> {
        let mut l: Layout = serde_json::from_str(s).map_err(FileError::Format)?;
        if l.format > FORMAT_VERSION {
            return Err(FileError::TooNew(l.format));
        }
        let last = l.parts.iter().map(|p| p.id).max().unwrap_or(0);
        if last.max(l.next_id) > MAX_ID {
            let why = lang::tr!(
                "numéro de pièce hors limites",
                "piece number out of range",
                "Teilenummer außerhalb des Bereichs"
            );
            return Err(FileError::Format(serde::de::Error::custom(why)));
        }
        l.next_id = l.next_id.max(last + 1);
        // a piece that joins nothing, or that has no track, cannot be laid
        l.defs.retain(|_, d| {
            let track = d.mover.as_ref().map_or(1, |m| m.positions().len().max(1));
            !d.ends.is_empty() && d.segments.len() >= track
        });
        l.parts.retain(|p| l.defs.contains_key(&p.def));
        l.prune_signals();
        l.power.reversers.retain(|b| l.control.block(*b).is_some());
        Ok(l)
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), FileError> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, self.to_json()).map_err(FileError::Io)?;
        std::fs::rename(&tmp, path).map_err(FileError::Io)
    }

    pub fn load(path: &std::path::Path) -> Result<Layout, FileError> {
        Layout::from_json(&std::fs::read_to_string(path).map_err(FileError::Io)?)
    }

    // ---------- queries ----------

    pub fn part(&self, id: PartId) -> Option<&PlacedPart> {
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn def_of(&self, p: &PlacedPart) -> &PartDef {
        &self.defs[&p.def]
    }

    /// World poses of a part's ends.
    pub fn world_ends(&self, p: &PlacedPart) -> Vec<Pose> {
        self.def_of(p).ends.iter().map(|e| p.transform.apply_pose(*e)).collect()
    }

    pub fn world_end(&self, id: PartId, end: usize) -> Option<Pose> {
        let p = self.part(id)?;
        self.def_of(p).ends.get(end).map(|e| p.transform.apply_pose(*e))
    }

    pub fn world_segments(&self, p: &PlacedPart) -> Vec<Segment> {
        self.def_of(p).segments.iter().map(|s| s.transformed(&p.transform)).collect()
    }

    /// Track to draw on plans: every segment, except for a turntable or a
    /// traverser, whose bridge is shown at its first position only.
    pub fn world_track(&self, p: &PlacedPart) -> Vec<Segment> {
        let def = self.def_of(p);
        let n = if def.mover.is_some() { 1 } else { def.segments.len() };
        def.segments.iter().take(n).map(|s| s.transformed(&p.transform)).collect()
    }

    /// Drawing-only outline of a part (the pit of a turntable or traverser).
    pub fn world_outline(&self, p: &PlacedPart) -> Vec<Segment> {
        self.def_of(p).outline().iter().map(|s| s.transformed(&p.transform)).collect()
    }

    pub fn part_bounds(&self, p: &PlacedPart) -> Bounds {
        self.world_segments(p).iter().chain(&self.world_outline(p)).fold(Bounds::EMPTY, |b, s| b.union(s.bounds()))
    }

    pub fn bounds(&self) -> Bounds {
        self.parts.iter().fold(Bounds::EMPTY, |b, p| b.union(self.part_bounds(p)))
    }

    /// Closest part whose centreline is within `tol` of `at`.
    pub fn pick(&self, at: Vec2, tol: f64) -> Option<PartId> {
        self.parts
            .iter()
            .filter(|p| self.layer_usable(p.layer))
            .filter_map(|p| {
                let def = self.def_of(p);
                let inside = def
                    .mover
                    .as_ref()
                    .is_some_and(|m| m.contains(p.transform.inverse_apply(at), catalog::gauge_mm(&def.scale)));
                // inside a pit counts as on it, a little behind its bridge tracks
                let d = if inside {
                    tol * 0.5
                } else {
                    self.world_segments(p).iter().map(|s| s.distance_to(at)).fold(f64::INFINITY, f64::min)
                };
                (d <= tol).then_some((d, p.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Parts entirely inside a rectangle.
    pub fn parts_in(&self, rect: Bounds) -> Vec<PartId> {
        self.parts
            .iter()
            .filter(|p| {
                let b = self.part_bounds(p);
                self.layer_usable(p.layer) && rect.contains(b.min) && rect.contains(b.max)
            })
            .map(|p| p.id)
            .collect()
    }

    pub fn analyze(&self) -> Analysis {
        analysis::analyze(self)
    }

    // ---------- editing ----------

    pub(crate) fn register(&mut self, def: &Arc<PartDef>) {
        self.defs.entry(def.id.clone()).or_insert_with(|| def.clone());
    }

    pub fn set_structure(&mut self, ids: &[PartId], s: Structure) {
        for p in self.parts.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.structure = s;
        }
    }

    pub fn add_part(&mut self, def: &Arc<PartDef>, transform: Pose) -> PartId {
        self.register(def);
        let id = self.next_id;
        self.next_id += 1;
        self.parts.push(PlacedPart {
            id,
            def: def.id.clone(),
            transform,
            layer: self.current_layer,
            structure: Structure::Ground,
            group: None,
            look: Default::default(),
            label: None,
        });
        id
    }

    /// Add `def` with its end `via` mated to the world pose `target`.
    pub fn attach_part(&mut self, def: &Arc<PartDef>, via: usize, target: Pose) -> PartId {
        let t = Pose::mating_transform(def.ends[via.min(def.ends.len() - 1)], target);
        self.add_part(def, t)
    }

    /// Re-attach an existing part to `target` through another of its ends.
    pub fn reattach(&mut self, id: PartId, via: usize, target: Pose) {
        let Some(idx) = self.parts.iter().position(|p| p.id == id) else { return };
        let def = self.defs[&self.parts[idx].def].clone();
        self.parts[idx].transform = Pose::mating_transform(def.ends[via % def.ends.len()], target);
    }

    /// Swap a placed part for another definition, keeping the joint at `keep_end`.
    pub fn replace_def(&mut self, id: PartId, def: &Arc<PartDef>, keep_end: usize) {
        let Some(target) = self.world_end(id, keep_end).map(|e| e.reversed()) else { return };
        self.register(def);
        if let Some(p) = self.parts.iter_mut().find(|p| p.id == id) {
            p.def = def.id.clone();
            p.transform = Pose::mating_transform(def.ends[keep_end.min(def.ends.len() - 1)], target);
        }
        self.prune_defs();
    }

    pub fn remove(&mut self, ids: &[PartId]) {
        self.parts.retain(|p| !ids.contains(&p.id));
        self.prune_defs();
        self.prune_signals();
    }

    /// Drop signals whose part is gone.
    fn prune_signals(&mut self) {
        let parts = &self.parts;
        self.signals.retain(|s| parts.iter().any(|p| p.id == s.part));
        self.heights.retain(|m| parts.iter().any(|p| p.id == m.part));
        self.control.prune(|id| parts.iter().any(|p| p.id == id));
    }

    pub fn signal_at(&self, part: PartId, end: usize) -> Option<&Signal> {
        self.signals.iter().find(|s| s.part == part && s.end == end)
    }

    /// Add a signal, or remove the one already there. Returns true if added.
    pub fn toggle_signal(&mut self, part: PartId, end: usize) -> bool {
        if let Some(i) = self.signals.iter().position(|s| s.part == part && s.end == end) {
            self.signals.remove(i);
            false
        } else {
            self.signals.push(Signal { part, end, closed: false });
            true
        }
    }

    pub fn clear(&mut self) {
        self.parts.clear();
        self.defs.clear();
        self.signals.clear();
        self.heights.clear();
        self.decor.clear();
        self.trains.clear();
        self.turnouts.clear();
        self.control = control::Control::default();
        self.power.reversers.clear();
    }

    /// Take all the track away with what goes with it: signals, heights, trains, blocks, sensors, motors
    /// and the routes of the buttons. Scenery, layers, table, background and notes stay.
    pub fn clear_track(&mut self) {
        self.parts.clear();
        self.trains.clear();
        self.turnouts.clear();
        // a button that only set a route has nothing left to do
        self.control
            .buttons
            .retain(|b| b.on.is_empty() && b.off.is_empty() || !b.on_script.is_empty() || !b.off_script.is_empty());
        self.prune_defs();
        self.prune_signals();
        self.control.blocks.clear();
        self.power.reversers.clear();
    }

    /// Delete a block, and its loop module with it: the next block may take its number.
    pub fn remove_block(&mut self, id: u32) {
        self.control.remove_block(id);
        self.power.reversers.remove(&id);
    }

    pub(crate) fn prune_defs(&mut self) {
        let used: std::collections::HashSet<&String> = self.parts.iter().map(|p| &p.def).collect();
        self.defs.retain(|k, _| used.contains(k));
    }

    /// Scenery grouped with some track goes where it goes.
    fn move_mates(&mut self, ids: &[PartId], motion: &Pose) {
        for d in self.decor_mates(ids) {
            if let Some(d) = self.decor_mut(d) {
                d.shape.transform(motion);
            }
        }
    }

    pub fn translate(&mut self, ids: &[PartId], delta: Vec2) {
        for p in self.parts.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.transform.pos = p.transform.pos + delta;
        }
        self.move_mates(ids, &Pose::new(delta, 0.0));
    }

    pub fn rotate(&mut self, ids: &[PartId], pivot: Vec2, angle: f64) {
        for p in self.parts.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.transform = p.transform.rotated_about(pivot, angle);
        }
        self.move_mates(ids, &Pose::IDENTITY.rotated_about(pivot, angle));
    }

    /// Apply a rigid motion to a group of parts.
    pub fn transform_group(&mut self, ids: &[PartId], motion: Pose) {
        for p in self.parts.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.transform = motion.compose(&p.transform);
        }
        self.move_mates(ids, &motion);
    }

    /// Find the best snap for a group being moved: one of its free ends close to
    /// a free end outside the group, roughly facing it. Returns the rigid motion
    /// that makes them join exactly.
    pub fn find_snap(&self, ids: &[PartId], radius: f64, max_angle: f64) -> Option<Pose> {
        let analysis = self.analyze();
        let free: Vec<&(EndRef, Pose)> = analysis.open.iter().collect();
        let (inside, outside): (Vec<_>, Vec<_>) = free.into_iter().partition(|(r, _)| ids.contains(&r.part));
        let mut best: Option<(f64, Pose)> = None;
        for (_, g) in &inside {
            for (_, o) in &outside {
                let d = g.pos.distance(o.pos);
                if d <= radius
                    && geom::angle_diff(g.heading, o.heading + std::f64::consts::PI) <= max_angle
                    && best.is_none_or(|(bd, _)| d < bd)
                {
                    best = Some((d, Pose::mating_transform(*g, *o)));
                }
            }
        }
        best.map(|(_, m)| m)
    }

    /// Snap a group in place if a free end is close enough. Returns true if it snapped.
    pub fn snap(&mut self, ids: &[PartId], radius: f64, max_angle: f64) -> bool {
        match self.find_snap(ids, radius, max_angle) {
            Some(m) => {
                self.transform_group(ids, m);
                true
            }
            None => false,
        }
    }

    /// Centre the whole layout on the table (its largest board).
    pub fn center_on_table(&mut self) {
        let b = self.bounds();
        if b.is_empty() {
            return;
        }
        let Some(board) = self.table.main_board() else { return };
        let delta = board.center() - b.center();
        let ids: Vec<PartId> = self.parts.iter().map(|p| p.id).collect();
        self.translate(&ids, delta);
    }
}

#[cfg(test)]
mod mover_tests;
#[cfg(test)]
mod tests;
