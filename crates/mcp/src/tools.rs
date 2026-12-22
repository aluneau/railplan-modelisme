//! The tools: their JSON Schemas, and their implementation on the current layout.

use crate::library::{DEFAULT_CATALOG, Library, describe_fr, kind_name, turn_angle_deg};
use crate::{launch, shop};
use catalog::{PartDef, PartKind};
use geom::{Bounds, Pose, Vec2};
use model::elevation::Elevations;
use model::network::Network;
use model::table::{Shape, ShapeKind};
use model::templates::{Template, build};
use model::{Analysis, Board, EndRef, Layout, PartId, Table};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Most parts returned by one search.
const MAX_RESULTS: usize = 60;
/// Most items listed inline in an error message.
const MAX_LISTED: usize = 20;

// ---------------------------------------------------------------- definitions

/// Every tool, as listed by `tools/list`.
pub fn definitions() -> Vec<Value> {
    let ids = json!({"type": "array", "items": {"type": "integer", "minimum": 1}, "minItems": 1,
        "description": "Part ids, as given by get_layout."});
    let part = json!({"type": "integer", "minimum": 1, "description": "Id of a placed part (see get_layout)."});
    let end = json!({"type": "integer", "minimum": 0,
        "description": "End number on that part (0-based; a turnout has 0 = common, 1 = straight, 2 = diverging)."});
    let tool = |name: &str, title: &str, description: &str, properties: Value, required: &[&str]| {
        json!({
            "name": name,
            "title": title,
            "description": description,
            "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
        })
    };
    vec![
        tool(
            "list_catalogs",
            "List catalogues",
            "List every available track catalogue (XTrackCAD parameter files): title, scales, number of parts and \
             file name. Use a title (or a distinctive part of it) as `catalog` in other tools.",
            json!({}),
            &[],
        ),
        tool(
            "search_parts",
            "Search parts",
            "Search a catalogue for track parts. Returns article number, description (English and French), kind, \
             length, radius, angle and number of ends. All words of `query` must match (article, description, \
             category). At most 60 results.",
            json!({
                "catalog": {"type": "string", "description": "Catalogue title or part of it. Default: the layout's catalogue (initially Trix C-Track)."},
                "query": {"type": "string", "description": "Words to look for, e.g. \"R2\", \"turnout left\", \"62188\"."},
                "kind": {"type": "string", "enum": ["straight", "curve", "turnout", "crossing", "bumper"], "description": "Only parts of this kind."},
            }),
            &[],
        ),
        tool(
            "new_layout",
            "New layout",
            "Start a new, empty layout (discards the current one). Sets the table (baseboards) and the default \
             catalogue used to find parts by article number. The table is a set of rectangular boards: a ready-made \
             shape (table_shape with its sizes), or explicit `boards`. Parts must lie on the union of the boards.",
            json!({
                "name": {"type": "string", "description": "Layout name."},
                "table_shape": {"type": "string", "enum": ["rectangle", "L", "U", "walls", "modules"], "description": "rectangle (default): one board; L / U: shelves of depth shelf_depth_cm along the bottom and the left (and right) of a width × depth area; walls: shelves along the four walls; modules: module_count boards of width × depth side by side along x."},
                "table_width_cm": {"type": "number", "exclusiveMinimum": 0, "maximum": 10000, "description": "Overall width along x in cm (modules: one module). Default 180 (L/U 300, walls 350, modules 120)."},
                "table_depth_cm": {"type": "number", "exclusiveMinimum": 0, "maximum": 10000, "description": "Overall depth along y in cm (modules: one module). Default 90 (L/U 200, walls 280, modules 60)."},
                "shelf_depth_cm": {"type": "number", "exclusiveMinimum": 0, "maximum": 10000, "description": "Depth of the shelves of L, U and walls shapes. Default 60 (walls 50)."},
                "module_count": {"type": "integer", "minimum": 1, "maximum": 50, "description": "Number of modules. Default 3."},
                "boards": {"type": "array", "description": "Explicit boards instead of a shape: each {x_cm, y_cm, width_cm, depth_cm, angle_deg}; (x, y) is the corner the board is rotated about (angle CCW, default 0).", "items": {"type": "object", "properties": {"x_cm": {"type": "number"}, "y_cm": {"type": "number"}, "width_cm": {"type": "number"}, "depth_cm": {"type": "number"}, "angle_deg": {"type": "number"}}, "required": ["width_cm", "depth_cm"]}},
                "catalog": {"type": "string", "description": "Default catalogue (title or part of it). Default: Trix C-Track."},
            }),
            &[],
        ),
        tool(
            "apply_template",
            "Apply a template",
            "Replace all track with a ready-made closed circuit centred on the table (needs a C-Track catalogue: \
             Trix C or Märklin C). oval: R1 oval, about 150 × 76 cm; oval_with_siding: plus a dead-end siding; \
             oval_with_passing_loop: plus a passing loop for two trains.",
            json!({"template": {"type": "string", "enum": ["oval", "oval_with_siding", "oval_with_passing_loop"]}}),
            &["template"],
        ),
        tool(
            "add_part",
            "Add a free part",
            "Place a part freely, typically the first piece of a layout. Its end 0 is put at (x_mm, y_mm) and the \
             track runs from there in direction heading_deg. Defaults: the centre of the largest board, heading 0 (towards +x). \
             Use attach_part / extend for the following pieces.",
            json!({
                "article": {"type": "string", "description": "Article number (e.g. \"62188\"), unique suffix (\"188\"), or C-Track letter S/C/G/D."},
                "x_mm": {"type": "number"},
                "y_mm": {"type": "number"},
                "heading_deg": {"type": "number", "description": "Degrees counter-clockwise from +x."},
            }),
            &["article"],
        ),
        tool(
            "attach_part",
            "Attach a part",
            "Attach a new part to an open end of the layout: the new part's end `via_end` is joined to end `to_end` \
             of part `to_part`. Returns the new part id and the state of its ends. For a curve, via_end 0 turns \
             left and via_end 1 turns right (seen from the open end).",
            json!({
                "article": {"type": "string", "description": "Article number, unique suffix, or C-Track letter S/C/G/D."},
                "to_part": part,
                "to_end": end,
                "via_end": {"type": "integer", "minimum": 0, "default": 0, "description": "End of the new part that joins the layout."},
            }),
            &["article", "to_part", "to_end"],
        ),
        tool(
            "extend",
            "Lay a run of track",
            "Lay several parts in a row from an open end, each attached to the far end of the previous one. \
             `sequence` is a space-separated list of tokens NAME[@VIA][:EXIT]: NAME is an article number (or unique \
             suffix) or, in C-Track catalogues, S = straight 188.3 mm (…188), C = curve R1 30° (…130), \
             G = left turnout (…611), D = right turnout (…612). @VIA picks the end of the piece that joins \
             (C@1 = curve turning right; default 0, curves turn left). :EXIT picks the end to continue from \
             (default: the other end; for a turnout entered by its common end, the straight end 1; use G:2 to \
             follow the diverging track). Example, a full R1 oval from a first straight: \
             \"S S S C C C C C C S S S S C C C C C C\". All-or-nothing: on error nothing is placed.",
            json!({
                "from_part": part,
                "from_end": end,
                "sequence": {"type": "string", "description": "Tokens separated by spaces, e.g. \"S S C C G:2 S\"."},
            }),
            &["from_part", "from_end", "sequence"],
        ),
        tool(
            "remove_parts",
            "Remove parts",
            "Delete parts (and their signals and height marks).",
            json!({"ids": ids}),
            &["ids"],
        ),
        tool(
            "move_parts",
            "Move parts",
            "Translate parts by (dx_mm, dy_mm). Move a whole connected group to keep its joints.",
            json!({"ids": ids, "dx_mm": {"type": "number"}, "dy_mm": {"type": "number"}}),
            &["ids", "dx_mm", "dy_mm"],
        ),
        tool(
            "rotate_parts",
            "Rotate parts",
            "Rotate parts by angle_deg (counter-clockwise) about a pivot (default: the centre of their bounding box).",
            json!({
                "ids": ids,
                "angle_deg": {"type": "number"},
                "pivot_x_mm": {"type": "number"},
                "pivot_y_mm": {"type": "number"},
            }),
            &["ids", "angle_deg"],
        ),
        tool(
            "center_layout",
            "Centre on the table",
            "Move the whole layout so that its bounding box is centred on the table.",
            json!({}),
            &[],
        ),
        tool(
            "get_layout",
            "Get the layout",
            "Describe the current layout: table, catalogue, and every part with id, article, description, world \
             position and heading, and each end with its position, heading and what it is joined to (or open).",
            json!({}),
            &[],
        ),
        tool(
            "check_layout",
            "Check the layout",
            "Check the layout: whether the circuit is closed, open track ends, imperfect joints (gaps or kinks), \
             tracks crossing each other, parts off the table, total track length, size, and grades when heights \
             are set. Call it after editing.",
            json!({}),
            &[],
        ),
        tool(
            "get_parts_list",
            "Parts list",
            "The bill of materials: quantity, article, description (French), system, length, plus totals. \
             Flex track is summed in metres.",
            json!({}),
            &[],
        ),
        tool(
            "shopping_list",
            "Shopping list",
            "The parts list with, for every article, ready-made search links at search engines, marketplaces and \
             price comparators of a European country, and instructions for an AI shopping agent (compare total \
             price with shipping, prefer one shop, never pay: stop at the basket and hand over to the human).",
            json!({"country": {"type": "string", "enum": shop::COUNTRIES, "default": "FR", "description": "ISO country code."}}),
            &[],
        ),
        tool(
            "set_height",
            "Set a height",
            "Fix the rail-top height above the table at a joint (part end); heights in between are interpolated \
             for an even grade. check_layout then reports the steepest grade.",
            json!({"part": part, "end": end, "height_mm": {"type": "number", "minimum": -1000, "maximum": 1000}}),
            &["part", "end", "height_mm"],
        ),
        tool(
            "add_signal",
            "Add a signal",
            "Put a lineside signal at a part end; it protects the track beyond that end, for trains leaving the \
             part through it.",
            json!({"part": part, "end": end}),
            &["part", "end"],
        ),
        tool(
            "save_layout",
            "Save",
            "Save the layout in railplan's native format. The path must end in .json (e.g. \
             /Users/me/oval.railplan.json); relative paths are taken from the server's working directory.",
            json!({"path": {"type": "string"}}),
            &["path"],
        ),
        tool(
            "open_layout",
            "Open",
            "Open a layout file, replacing the current one: native .json, or an XTrackCAD .xtc (imported).",
            json!({"path": {"type": "string"}}),
            &["path"],
        ),
        tool(
            "open_in_railplan",
            "Show in railplan",
            "Open the layout in the railplan application so the human can see and edit it. Saves first: to `path` \
             if given (.json), else to the file it was last saved to or opened from, else to a file in the temp \
             directory.",
            json!({"path": {"type": "string", "description": "Where to save before opening (.json)."}}),
            &[],
        ),
    ]
}

// ---------------------------------------------------------------- table

/// "table of 2 board(s), 300 × 200 mm overall (x 0..3000, y 0..2000 mm): [0] 3000 × 600 mm at (0, 0), …"
fn table_text(t: &Table) -> String {
    let b = t.bounds();
    if b.is_empty() {
        return "no table".into();
    }
    let mut s = format!(
        "table of {} board(s), {} × {} mm overall (x {}..{}, y {}..{} mm)",
        t.boards.len(),
        r1(b.size().x),
        r1(b.size().y),
        r1(b.min.x),
        r1(b.max.x),
        r1(b.min.y),
        r1(b.max.y)
    );
    if t.boards.len() > 1 || t.boards.iter().any(|b| b.angle != 0.0 || b.outline.is_some()) {
        let list: Vec<String> = t
            .boards
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let mut x = format!("[{i}] {} × {} mm at ({}, {})", r1(b.width), r1(b.depth), r1(b.pos.x), r1(b.pos.y));
                if b.angle != 0.0 {
                    let _ = write!(x, " rotated {}°", r1(b.angle.to_degrees()));
                }
                x
            })
            .collect();
        let _ = write!(s, ": {}", list.join(", "));
    }
    s
}

fn table_json(t: &Table) -> Value {
    let boards: Vec<Value> = t
        .boards
        .iter()
        .map(|b| {
            json!({
                "x_mm": r1(b.pos.x), "y_mm": r1(b.pos.y), "width_mm": r1(b.width), "depth_mm": r1(b.depth),
                "angle_deg": r1(b.angle.to_degrees()),
                "outline_mm": b.outline().iter().map(|p| [r1(p.x), r1(p.y)]).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "width_mm": r1(t.size().x),
        "depth_mm": r1(t.size().y),
        "shape": t.shape.map(|s| s.kind.key()),
        "boards": boards,
    })
}

// ---------------------------------------------------------------- arguments

/// Typed access to a tool's arguments, with readable errors.
struct Args<'a>(&'a Map<String, Value>);

impl<'a> Args<'a> {
    fn get(&self, k: &str) -> Option<&'a Value> {
        self.0.get(k).filter(|v| !v.is_null())
    }

    fn str(&self, k: &str) -> Result<Option<&'a str>, String> {
        match self.get(k) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(v) => Err(format!("`{k}` must be a string, got {v}")),
        }
    }

    fn req_str(&self, k: &str) -> Result<&'a str, String> {
        self.str(k)?.ok_or_else(|| format!("missing required argument `{k}`"))
    }

    fn num(&self, k: &str) -> Result<Option<f64>, String> {
        let v = match self.get(k) {
            None => return Ok(None),
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(s)) => s.trim().parse().ok(),
            Some(_) => None,
        };
        match v {
            Some(x) if x.is_finite() => Ok(Some(x)),
            _ => Err(format!("`{k}` must be a number, got {}", self.0[k])),
        }
    }

    fn req_num(&self, k: &str) -> Result<f64, String> {
        self.num(k)?.ok_or_else(|| format!("missing required argument `{k}`"))
    }

    fn uint(&self, k: &str) -> Result<Option<u64>, String> {
        match self.num(k)? {
            None => Ok(None),
            Some(x) if x >= 0.0 && x.fract() == 0.0 => Ok(Some(x as u64)),
            Some(x) => Err(format!("`{k}` must be a non-negative integer, got {x}")),
        }
    }

    fn req_uint(&self, k: &str) -> Result<u64, String> {
        self.uint(k)?.ok_or_else(|| format!("missing required argument `{k}`"))
    }

    fn ids(&self, k: &str) -> Result<Vec<PartId>, String> {
        let bad = || format!("`{k}` must be a non-empty array of part ids, e.g. [3, 4]");
        let v = self.get(k).ok_or_else(|| format!("missing required argument `{k}`"))?;
        let items: Vec<&Value> = match v {
            Value::Array(a) => a.iter().collect(),
            single => vec![single],
        };
        if items.is_empty() {
            return Err(bad());
        }
        items.into_iter().map(|i| i.as_u64().ok_or_else(bad)).collect()
    }
}

/// Reject argument names the tool does not know, listing the valid ones.
fn check_keys(tool: &Value, args: &Map<String, Value>) -> Result<(), String> {
    let props = tool["inputSchema"]["properties"].as_object().cloned().unwrap_or_default();
    if let Some(k) = args.keys().find(|k| !props.contains_key(*k)) {
        let valid: Vec<&String> = props.keys().collect();
        return Err(format!(
            "unknown argument `{k}` for {}; valid arguments: {}",
            tool["name"].as_str().unwrap_or("?"),
            if valid.is_empty() {
                "none".into()
            } else {
                valid.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            }
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------- formatting

/// Round to 0.1 (mm, degrees, %).
fn r1(x: f64) -> f64 {
    let r = (x * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Heading in degrees, in [0, 360).
fn deg(rad: f64) -> f64 {
    let d = r1(rad.to_degrees().rem_euclid(360.0));
    if d >= 360.0 { 0.0 } else { d }
}

fn kind_from(name: &str) -> Option<PartKind> {
    PartKind::ALL.into_iter().find(|k| kind_name(*k) == name)
}

/// Facts about a catalogue part, for search results.
fn part_json(p: &PartDef) -> Value {
    let mut v = json!({
        "article": p.article,
        "description": p.description,
        "description_fr": describe_fr(&p.description),
        "kind": kind_name(p.kind),
        "length_mm": r1(p.length()),
        "ends": p.ends.len(),
    });
    if let Some(r) = p.min_radius() {
        v["radius_mm"] = json!(r1(r));
    }
    let a = turn_angle_deg(p);
    if a > 0.05 {
        v["angle_deg"] = json!(r1(a));
    }
    v
}

fn part_line(p: &PartDef) -> String {
    let mut s = format!("{}  {}  [{}", p.article, describe_fr(&p.description), kind_name(p.kind));
    let _ = write!(s, ", {} mm", r1(p.length()));
    if let Some(r) = p.min_radius() {
        let _ = write!(s, ", R {} mm", r1(r));
    }
    let a = turn_angle_deg(p);
    if a > 0.05 {
        let _ = write!(s, ", {}°", r1(a));
    }
    let _ = write!(s, ", {} ends]", p.ends.len());
    s
}

/// What a part end is connected to.
#[derive(Debug, Clone, Copy)]
enum Link {
    Open,
    Joined(EndRef),
    /// Close to another end but not aligned well enough to join.
    Gap(EndRef, f64, f64),
    /// Joint accessories (insulators, clips) take no part in connectivity.
    Accessory,
}

fn links(a: &Analysis) -> HashMap<EndRef, Link> {
    let mut m = HashMap::new();
    for (e, _) in &a.open {
        m.insert(*e, Link::Open);
    }
    for g in &a.gaps {
        m.insert(g.a, Link::Gap(g.b, g.distance, g.angle));
        m.insert(g.b, Link::Gap(g.a, g.distance, g.angle));
    }
    for (x, y, _) in &a.joints {
        m.insert(*x, Link::Joined(*y));
        m.insert(*y, Link::Joined(*x));
    }
    m
}

fn link_text(l: Link) -> String {
    match l {
        Link::Open => "open".into(),
        Link::Joined(o) => format!("joined to #{}.{}", o.part, o.end),
        Link::Gap(o, d, ang) => format!("GAP to #{}.{} ({} mm, {}°)", o.part, o.end, r1(d), r1(ang.to_degrees())),
        Link::Accessory => "accessory (not connected)".into(),
    }
}

fn link_json(l: Link) -> Value {
    match l {
        Link::Open => json!("open"),
        Link::Joined(o) => json!({"part": o.part, "end": o.end}),
        Link::Gap(o, d, ang) => {
            json!({"gap_with": {"part": o.part, "end": o.end}, "distance_mm": r1(d), "angle_deg": r1(ang.to_degrees())})
        }
        Link::Accessory => json!("accessory"),
    }
}

fn pose_json(p: Pose) -> Value {
    json!({"x_mm": r1(p.pos.x), "y_mm": r1(p.pos.y), "heading_deg": deg(p.heading)})
}

fn pose_text(p: Pose) -> String {
    format!("({}, {}) {}°", r1(p.pos.x), r1(p.pos.y), deg(p.heading))
}

/// Levenshtein distance, for "did you mean" suggestions.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != *cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The C-Track shortcut letters, as in the GUI.
fn quick_part(parts: &[Arc<PartDef>], key: char) -> Option<Arc<PartDef>> {
    let by_article = |suffix: &str| parts.iter().find(|p| p.article.ends_with(suffix)).cloned();
    let by_kind = |k: PartKind, word: &str| {
        parts.iter().find(|p| p.kind == k && p.description.to_lowercase().contains(word)).cloned()
    };
    let c_track = parts.iter().any(|p| p.system.contains("C-Track"));
    match key {
        'S' if c_track => by_article("188"),
        'C' if c_track => by_article("130"),
        'G' if c_track => by_article("611"),
        'D' if c_track => by_article("612"),
        'S' => parts.iter().find(|p| p.kind == PartKind::Straight).cloned(),
        'C' => parts.iter().find(|p| p.kind == PartKind::Curve).cloned(),
        'G' => by_kind(PartKind::Turnout, "left").or_else(|| by_kind(PartKind::Turnout, "links")),
        'D' => by_kind(PartKind::Turnout, "right").or_else(|| by_kind(PartKind::Turnout, "rechts")),
        _ => None,
    }
}

/// End to continue from after entering a part through `via`.
fn default_exit(ends: usize, via: usize) -> Option<usize> {
    match (ends, via) {
        (3, 0) => Some(1),
        _ => (0..ends).find(|&e| e != via),
    }
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

// ---------------------------------------------------------------- server

/// A tool's successful result: readable text, plus JSON when useful.
struct Output {
    text: String,
    data: Option<Value>,
}

impl Output {
    fn text(text: impl Into<String>) -> Output {
        Output { text: text.into(), data: None }
    }
    fn with(text: impl Into<String>, data: Value) -> Output {
        Output { text: text.into(), data: Some(data) }
    }
}

type ToolResult = Result<Output, String>;

/// A loaded catalogue's parts.
type Parts = Arc<Vec<Arc<PartDef>>>;

/// The MCP server state: one layout being designed.
pub struct Server {
    layout: Layout,
    /// Scanned on first use.
    library: Option<Library>,
    /// Title (or title fragment) of the catalogue parts are looked up in.
    catalog: String,
    /// The `.json` file the layout was last saved to or opened from.
    file: Option<PathBuf>,
    /// Changed since it was last saved or opened.
    dirty: bool,
}

impl Default for Server {
    fn default() -> Self {
        Server::new()
    }
}

impl Server {
    pub fn new() -> Server {
        Server { layout: Layout::default(), library: None, catalog: DEFAULT_CATALOG.into(), file: None, dirty: false }
    }

    /// The layout being designed.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Run a tool. `None` if there is no such tool.
    pub(crate) fn call(&mut self, name: &str, args: &Value) -> Option<Value> {
        let def = definitions().into_iter().find(|t| t["name"] == name)?;
        let empty = Map::new();
        let result = match args {
            Value::Null => self.run(name, &Args(&empty)),
            Value::Object(map) => check_keys(&def, map).and_then(|()| self.run(name, &Args(map))),
            _ => Err("arguments must be a JSON object".into()),
        };
        eprintln!("railplan-mcp: {name} -> {}", if result.is_ok() { "ok" } else { "error" });
        Some(match result {
            Ok(out) => {
                let mut v = json!({"content": [{"type": "text", "text": out.text}], "isError": false});
                if let Some(d) = out.data {
                    v["structuredContent"] = d;
                }
                v
            }
            Err(msg) => json!({"content": [{"type": "text", "text": format!("Error: {msg}")}], "isError": true}),
        })
    }

    fn run(&mut self, name: &str, a: &Args) -> ToolResult {
        match name {
            "list_catalogs" => self.list_catalogs(),
            "search_parts" => self.search_parts(a.str("catalog")?, a.str("query")?, a.str("kind")?),
            "new_layout" => self.new_layout(a),
            "apply_template" => self.apply_template(a.req_str("template")?),
            "add_part" => self.add_part(a),
            "attach_part" => self.attach(a),
            "extend" => self.extend(a.req_uint("from_part")?, a.req_uint("from_end")? as usize, a.req_str("sequence")?),
            "remove_parts" => self.remove_parts(&a.ids("ids")?),
            "move_parts" => self.move_parts(&a.ids("ids")?, a.req_num("dx_mm")?, a.req_num("dy_mm")?),
            "rotate_parts" => self.rotate_parts(a),
            "center_layout" => self.center_layout(),
            "get_layout" => Ok(self.get_layout()),
            "check_layout" => Ok(self.check_layout()),
            "get_parts_list" => Ok(self.parts_list()),
            "shopping_list" => self.shopping_list(a.str("country")?.unwrap_or("FR")),
            "set_height" => self.set_height(a.req_uint("part")?, a.req_uint("end")? as usize, a.req_num("height_mm")?),
            "add_signal" => self.add_signal(a.req_uint("part")?, a.req_uint("end")? as usize),
            "save_layout" => self.save_layout(a.req_str("path")?),
            "open_layout" => self.open_layout(a.req_str("path")?),
            "open_in_railplan" => self.open_in_railplan(a.str("path")?),
            _ => Err(format!("tool {name} is not implemented")),
        }
    }

    // ------------------------------------------------------------ catalogues

    fn library(&mut self) -> &mut Library {
        self.library.get_or_insert_with(Library::scan)
    }

    /// Index of the catalogue `name`, or of the current one.
    fn catalog_index(&mut self, name: Option<&str>) -> Result<usize, String> {
        let name = name.map_or_else(|| self.catalog.clone(), str::to_owned);
        let lib = self.library();
        if lib.entries.is_empty() {
            return Err("no catalogue files found: set RAILPLAN_PARAMS to the folder holding the .xtp files".into());
        }
        lib.find(&name).ok_or_else(|| {
            let similar = lib.similar(&name);
            if similar.is_empty() {
                format!("no catalogue matches \"{name}\"; call list_catalogs to see them all")
            } else {
                format!(
                    "no catalogue matches \"{name}\"; similar: {} (list_catalogs shows them all)",
                    similar.join(" | ")
                )
            }
        })
    }

    fn catalog_parts(&mut self, name: Option<&str>) -> Result<(String, Parts), String> {
        let i = self.catalog_index(name)?;
        let parts = self.library().parts(i)?;
        Ok((self.library().entries[i].title.clone(), parts))
    }

    /// Find a part by article number, part id, unique article suffix or C-Track letter,
    /// in the current catalogue, then among the parts already in the layout.
    fn resolve(&mut self, token: &str) -> Result<Arc<PartDef>, String> {
        let t = token.trim();
        if t.is_empty() {
            return Err("empty article".into());
        }
        let (title, parts) = self.catalog_parts(None)?;
        let mut chars = t.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && let Some(p) = quick_part(&parts, c.to_ascii_uppercase())
        {
            return Ok(p);
        }
        let lower = t.to_lowercase();
        let exact = |p: &&Arc<PartDef>| p.article.to_lowercase() == lower || p.id.to_lowercase() == lower;
        if let Some(p) = parts.iter().find(exact).or_else(|| self.layout.defs.values().find(exact)) {
            return Ok(p.clone());
        }
        let by_suffix: Vec<&Arc<PartDef>> =
            parts.iter().filter(|p| !p.article.is_empty() && p.article.to_lowercase().ends_with(&lower)).collect();
        if by_suffix.len() == 1 {
            return Ok(by_suffix[0].clone());
        }
        let mut scored: Vec<(usize, &Arc<PartDef>)> = parts
            .iter()
            .map(|p| {
                let d = edit_distance(&lower, &p.article.to_lowercase());
                let in_desc = p.search_text().contains(&lower);
                (if in_desc { 0 } else { d + 1 }, p)
            })
            .collect();
        scored.sort_by_key(|(s, _)| *s);
        let close: Vec<String> = scored.iter().take(6).map(|(_, p)| part_line(p)).collect();
        let what = if by_suffix.len() > 1 { "is ambiguous" } else { "was not found" };
        Err(format!(
            "article \"{t}\" {what} in catalogue {title}. Closest parts:\n  {}\nUse search_parts to browse.",
            close.join("\n  ")
        ))
    }

    fn list_catalogs(&mut self) -> ToolResult {
        let current = self.catalog_index(None).ok();
        let lib = self.library();
        let mut text = format!("{} catalogues:\n", lib.entries.len());
        let mut list = Vec::new();
        for (i, e) in lib.entries.iter().enumerate() {
            let mark = if Some(i) == current { "  (current)" } else { "" };
            let _ =
                writeln!(text, "{} — {} — {} parts — {}{mark}", e.title, e.scales.join(","), e.count, e.file_name());
            list.push(json!({"title": e.title, "scales": e.scales, "parts": e.count, "file": e.file_name(), "current": Some(i) == current}));
        }
        Ok(Output::with(text, json!({"catalogs": list})))
    }

    fn search_parts(&mut self, catalog: Option<&str>, query: Option<&str>, kind: Option<&str>) -> ToolResult {
        let kind = match kind {
            None => None,
            Some(k) => Some(kind_from(&k.to_lowercase()).ok_or_else(|| {
                format!("unknown kind \"{k}\"; use one of straight, curve, turnout, crossing, bumper")
            })?),
        };
        let (title, parts) = self.catalog_parts(catalog)?;
        let words: Vec<String> = query.unwrap_or("").to_lowercase().split_whitespace().map(str::to_owned).collect();
        let found: Vec<&Arc<PartDef>> = parts
            .iter()
            .filter(|p| kind.is_none_or(|k| p.kind == k))
            .filter(|p| {
                let hay = format!("{} {}", p.search_text(), describe_fr(&p.description).to_lowercase());
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect();
        let shown = &found[..found.len().min(MAX_RESULTS)];
        let mut text = format!("{title}: {} part(s)", found.len());
        if found.len() > shown.len() {
            let _ = write!(text, ", first {} shown (narrow the query)", shown.len());
        }
        text.push('\n');
        for p in shown {
            let _ = writeln!(text, "{}", part_line(p));
        }
        let list: Vec<Value> = shown.iter().map(|p| part_json(p)).collect();
        Ok(Output::with(text, json!({"catalog": title, "total": found.len(), "parts": list})))
    }

    // ------------------------------------------------------------ document

    fn new_layout(&mut self, a: &Args) -> ToolResult {
        let table = Self::table_arg(a)?;
        if let Some(c) = a.str("catalog")? {
            let i = self.catalog_index(Some(c))?;
            self.catalog = self.library().entries[i].title.clone();
        }
        let (title, _) = self.catalog_parts(None)?;
        self.layout = Layout::default();
        if let Some(n) = a.str("name")? {
            self.layout.name = n.to_owned();
        }
        self.layout.table = table;
        self.file = None;
        self.dirty = false;
        Ok(Output::with(
            format!("New layout \"{}\": {}, catalogue {title}.", self.layout.name, table_text(&self.layout.table)),
            json!({"table": table_json(&self.layout.table)}),
        ))
    }

    /// The table described by `new_layout`'s arguments.
    fn table_arg(a: &Args) -> Result<Table, String> {
        let cm = |k: &str, default: f64| -> Result<f64, String> {
            let v = a.num(k)?.map_or(default, |v| v * 10.0);
            if v > 0.0 && v <= 100_000.0 {
                Ok(v)
            } else {
                Err(format!("`{k}` must be between 0 and 10000 cm, got {}", v / 10.0))
            }
        };
        if let Some(list) = a.get("boards") {
            let items = list.as_array().filter(|l| !l.is_empty()).ok_or("`boards` must be a non-empty array")?;
            let mut boards = Vec::new();
            for (i, item) in items.iter().enumerate() {
                let m = item.as_object().ok_or_else(|| format!("boards[{i}] must be an object"))?;
                let b = Args(m);
                let pos = |k: &str| b.num(k).map(|v| v.unwrap_or(0.0) * 10.0);
                let size = |k: &str| match b.num(k)? {
                    Some(v) if v > 0.0 && v <= 10000.0 => Ok(v * 10.0),
                    _ => Err(format!("boards[{i}].{k} must be between 0 and 10000 cm")),
                };
                let mut board = Board::rect(pos("x_cm")?, pos("y_cm")?, size("width_cm")?, size("depth_cm")?);
                board.angle = b.num("angle_deg")?.unwrap_or(0.0).to_radians();
                boards.push(board);
            }
            return Ok(Table { boards, shape: None, wood: Default::default() });
        }
        let kind = match a.str("table_shape")? {
            None => ShapeKind::Rectangle,
            Some(k) => ShapeKind::from_key(k).ok_or_else(|| format!("unknown table_shape `{k}`"))?,
        };
        let p = Shape::preset(kind);
        let count = a.uint("module_count")?.map_or(p.count, |n| n as usize);
        if !(1..=50).contains(&count) {
            return Err("`module_count` must be between 1 and 50".into());
        }
        Ok(Table::from_shape(Shape {
            kind,
            width: cm("table_width_cm", p.width)?,
            depth: cm("table_depth_cm", p.depth)?,
            shelf: cm("shelf_depth_cm", p.shelf)?,
            count,
        }))
    }

    fn apply_template(&mut self, name: &str) -> ToolResult {
        let t = match name {
            "oval" => Template::Oval,
            "oval_with_siding" => Template::OvalWithSiding,
            "oval_with_passing_loop" => Template::OvalWithPassingLoop,
            _ => {
                return Err(format!(
                    "unknown template \"{name}\"; use oval, oval_with_siding or oval_with_passing_loop"
                ));
            }
        };
        let (title, parts) = self.catalog_parts(None)?;
        build(&mut self.layout, t, |k| parts.iter().find(|p| p.article.ends_with(k)).cloned()).map_err(|e| {
            format!(
                "{e}. Templates need a C-Track catalogue (Trix C-Track or Märklin C-Track); the current one is {title}"
            )
        })?;
        self.dirty = true;
        let check = self.check_layout();
        Ok(Output::with(
            format!("Applied template {} ({}).\n{}", t.title_fr(), t.description_fr(), check.text),
            check.data.unwrap_or_default(),
        ))
    }

    /// Error unless `part` exists and has `end`; with `need_open`, the end must not be joined.
    fn check_end(&self, a: &Analysis, part: PartId, end: usize, need_open: bool) -> Result<Pose, String> {
        let p = self.layout.part(part).ok_or_else(|| self.no_such_part(part))?;
        let def = self.layout.def_of(p);
        let Some(pose) = self.layout.world_end(part, end) else {
            return Err(format!(
                "part #{part} ({} {}) has ends 0 to {}",
                def.article,
                describe_fr(&def.description),
                def.ends.len().saturating_sub(1)
            ));
        };
        if need_open && !a.is_open(EndRef { part, end }) {
            let l = links(a);
            let state = l.get(&EndRef { part, end }).copied().map_or_else(|| "not connectable".into(), link_text);
            let own: Vec<String> =
                (0..def.ends.len()).filter(|&e| a.is_open(EndRef { part, end: e })).map(|e| e.to_string()).collect();
            return Err(format!(
                "end {end} of part #{part} is {state}. Open ends of #{part}: {}. Open ends of the layout: {}",
                if own.is_empty() { "none".into() } else { own.join(", ") },
                self.open_ends_text(a)
            ));
        }
        Ok(pose)
    }

    fn no_such_part(&self, id: PartId) -> String {
        if self.layout.parts.is_empty() {
            return format!("part #{id} does not exist: the layout is empty");
        }
        let ids: Vec<String> = self.layout.parts.iter().take(MAX_LISTED * 2).map(|p| p.id.to_string()).collect();
        let more = if self.layout.parts.len() > ids.len() { ", …" } else { "" };
        format!("part #{id} does not exist; existing ids: {}{more}", ids.join(", "))
    }

    fn open_ends_text(&self, a: &Analysis) -> String {
        if a.open.is_empty() {
            return "none".into();
        }
        let mut v: Vec<String> = a
            .open
            .iter()
            .take(MAX_LISTED)
            .map(|(e, p)| format!("#{}.{} at {}", e.part, e.end, pose_text(*p)))
            .collect();
        if a.open.len() > MAX_LISTED {
            v.push(format!("… {} in all", a.open.len()));
        }
        v.join("; ")
    }

    /// Text and JSON for one placed part and its ends.
    fn describe_part(&self, id: PartId, l: &HashMap<EndRef, Link>) -> (String, Value) {
        let p = self.layout.part(id).expect("part exists");
        let def = self.layout.def_of(p);
        let mut text = format!(
            "#{id} {} {} at ({}, {}) {}°; ends:",
            def.article,
            describe_fr(&def.description),
            r1(p.transform.pos.x),
            r1(p.transform.pos.y),
            deg(p.transform.heading)
        );
        let mut ends = Vec::new();
        for (i, e) in self.layout.world_ends(p).into_iter().enumerate() {
            let link = l.get(&EndRef { part: id, end: i }).copied().unwrap_or(Link::Accessory);
            let _ = write!(text, " {i} {} {};", pose_text(e), link_text(link));
            let mut j = pose_json(e);
            j["end"] = json!(i);
            j["connection"] = link_json(link);
            ends.push(j);
        }
        text.pop();
        let mut data = json!({
            "id": id,
            "article": def.article,
            "description": describe_fr(&def.description),
            "system": def.system,
            "kind": kind_name(def.kind),
            "ends": ends,
        });
        data["position"] = pose_json(p.transform);
        (text, data)
    }

    /// Notes after an edit: closed circuit, new gaps involving `ids`, parts off the table.
    fn edit_notes(&self, a: &Analysis, ids: &[PartId]) -> String {
        let mut s = String::new();
        if a.is_closed() {
            s += "\nThe circuit is now closed (no open ends).";
        }
        for g in a.gaps.iter().filter(|g| ids.contains(&g.a.part) || ids.contains(&g.b.part)) {
            let _ = write!(
                s,
                "\nWarning: imperfect joint between #{}.{} and #{}.{}: {} mm apart, {}° kink.",
                g.a.part,
                g.a.end,
                g.b.part,
                g.b.end,
                r1(g.distance),
                r1(g.angle.to_degrees())
            );
        }
        let off: Vec<String> = a.off_table.iter().filter(|i| ids.contains(i)).map(|i| format!("#{i}")).collect();
        if !off.is_empty() {
            let _ = write!(s, "\nWarning: off the table: {} (center_layout or move_parts may help).", off.join(", "));
        }
        s
    }

    fn add_part(&mut self, a: &Args) -> ToolResult {
        let def = self.resolve(a.req_str("article")?)?;
        let centre = self.layout.table.main_board().map_or(Vec2::ZERO, Board::center);
        let x = a.num("x_mm")?.unwrap_or(centre.x);
        let y = a.num("y_mm")?.unwrap_or(centre.y);
        let heading = a.num("heading_deg")?.unwrap_or(0.0).to_radians();
        let t = Pose::mating_transform(def.ends[0], Pose::new(Vec2::new(x, y), heading));
        let id = self.layout.add_part(&def, t);
        self.dirty = true;
        let an = self.layout.analyze();
        let (text, data) = self.describe_part(id, &links(&an));
        Ok(Output::with(format!("Added {text}{}", self.edit_notes(&an, &[id])), json!({"part": data})))
    }

    fn attach(&mut self, a: &Args) -> ToolResult {
        let to_part = a.req_uint("to_part")?;
        let to_end = a.req_uint("to_end")? as usize;
        let via = a.uint("via_end")?.unwrap_or(0) as usize;
        let an = self.layout.analyze();
        let target = self.check_end(&an, to_part, to_end, true)?;
        let def = self.resolve(a.req_str("article")?)?;
        if via >= def.ends.len() {
            return Err(format!(
                "via_end {via} does not exist: {} has ends 0 to {}",
                def.article,
                def.ends.len().saturating_sub(1)
            ));
        }
        let id = self.layout.attach_part(&def, via, target);
        self.dirty = true;
        let an = self.layout.analyze();
        let (text, data) = self.describe_part(id, &links(&an));
        Ok(Output::with(
            format!("Attached {text}{}", self.edit_notes(&an, &[id])),
            json!({"id": id, "part": data, "closed": an.is_closed()}),
        ))
    }

    fn extend(&mut self, from_part: PartId, from_end: usize, sequence: &str) -> ToolResult {
        let an = self.layout.analyze();
        let mut at = self.check_end(&an, from_part, from_end, true)?;
        let tokens: Vec<&str> = sequence.split([' ', ',', '\t', '\n']).filter(|t| !t.is_empty()).collect();
        if tokens.is_empty() {
            return Err("empty sequence; give tokens such as \"S S C C\"".into());
        }
        let before = self.layout.clone();
        let result = self.lay_tokens(&tokens, &mut at);
        let placed = match result {
            Ok(p) => p,
            Err(e) => {
                self.layout = before;
                return Err(format!("{e}. Nothing was placed."));
            }
        };
        self.dirty = true;
        let an = self.layout.analyze();
        let l = links(&an);
        let ids: Vec<PartId> = placed.iter().map(|(id, _)| *id).collect();
        let mut text = format!("Placed {} part(s):", placed.len());
        let mut list = Vec::new();
        for (id, _) in &placed {
            let p = self.layout.part(*id).expect("just placed");
            let def = self.layout.def_of(p);
            let _ = write!(text, " #{id} {}", def.article);
            list.push(json!({"id": id, "article": def.article, "description": describe_fr(&def.description)}));
        }
        let (last, exit) = *placed.last().expect("at least one token");
        let end_state = match exit {
            Some(e) => {
                let link = l.get(&EndRef { part: last, end: e }).copied().unwrap_or(Link::Accessory);
                let pose = self.layout.world_end(last, e).expect("exit exists");
                format!("\nContinue from #{last}.{e} at {}: {}.", pose_text(pose), link_text(link))
            }
            None => format!("\nThe run ends at #{last} (no further end)."),
        };
        text += &end_state;
        text += &self.edit_notes(&an, &ids);
        let others: Vec<String> = an
            .open
            .iter()
            .filter(|(e, _)| !(Some(e.end) == exit && e.part == last))
            .take(MAX_LISTED)
            .map(|(e, p)| format!("#{}.{} at {}", e.part, e.end, pose_text(*p)))
            .collect();
        if !others.is_empty() {
            let _ = write!(text, "\nOther open ends: {}.", others.join("; "));
        }
        Ok(Output::with(
            text,
            json!({
                "placed": list,
                "last": {"part": last, "exit_end": exit},
                "closed": an.is_closed(),
                "open_ends": an.open.len(),
            }),
        ))
    }

    /// Place each token's part at `at`; returns (part, exit end) for each.
    fn lay_tokens(&mut self, tokens: &[&str], at: &mut Pose) -> Result<Vec<(PartId, Option<usize>)>, String> {
        let mut placed: Vec<(PartId, Option<usize>)> = Vec::new();
        for (n, token) in tokens.iter().enumerate() {
            let here = format!("token {} \"{token}\"", n + 1);
            if let Some((prev, exit)) = placed.last() {
                let Some(exit) = exit else {
                    return Err(format!("{here}: the previous part #{prev} has no end left to continue from"));
                };
                let an = self.layout.analyze();
                if !an.is_open(EndRef { part: *prev, end: *exit }) {
                    let state = links(&an).get(&EndRef { part: *prev, end: *exit }).copied().map(link_text);
                    return Err(format!(
                        "{here}: end {exit} of #{prev} is already {} (the track closed); remove the remaining tokens",
                        state.unwrap_or_default()
                    ));
                }
            }
            let (rest, exit) = match token.rsplit_once(':') {
                Some((r, e)) => {
                    (r, Some(e.parse::<usize>().map_err(|_| format!("{here}: \":{e}\" must be an end number"))?))
                }
                None => (*token, None),
            };
            let (name, via) = match rest.split_once('@') {
                Some((r, v)) => (r, v.parse::<usize>().map_err(|_| format!("{here}: \"@{v}\" must be an end number"))?),
                None => (rest, 0),
            };
            let def = self.resolve(name).map_err(|e| format!("{here}: {e}"))?;
            let n_ends = def.ends.len();
            if via >= n_ends {
                return Err(format!("{here}: {} has ends 0 to {}", def.article, n_ends - 1));
            }
            let exit = match exit {
                Some(e) if e >= n_ends => {
                    return Err(format!("{here}: {} has ends 0 to {}", def.article, n_ends - 1));
                }
                Some(e) if e == via => return Err(format!("{here}: the exit end must differ from the joining end")),
                Some(e) => Some(e),
                None => default_exit(n_ends, via),
            };
            let id = self.layout.attach_part(&def, via, *at);
            if let Some(e) = exit {
                *at = self.layout.world_end(id, e).expect("end exists");
            }
            placed.push((id, exit));
        }
        Ok(placed)
    }

    fn check_ids(&self, ids: &[PartId]) -> Result<(), String> {
        match ids.iter().find(|id| self.layout.part(**id).is_none()) {
            Some(id) => Err(self.no_such_part(*id)),
            None => Ok(()),
        }
    }

    fn ids_text(ids: &[PartId]) -> String {
        ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", ")
    }

    fn remove_parts(&mut self, ids: &[PartId]) -> ToolResult {
        self.check_ids(ids)?;
        self.layout.remove(ids);
        self.dirty = true;
        let an = self.layout.analyze();
        Ok(Output::text(format!(
            "Removed {}. {} part(s) left. Open ends: {}",
            Self::ids_text(ids),
            self.layout.parts.len(),
            self.open_ends_text(&an)
        )))
    }

    fn move_parts(&mut self, ids: &[PartId], dx: f64, dy: f64) -> ToolResult {
        self.check_ids(ids)?;
        self.layout.translate(ids, Vec2::new(dx, dy));
        self.dirty = true;
        let an = self.layout.analyze();
        Ok(Output::text(format!(
            "Moved {} by ({}, {}) mm.{}",
            Self::ids_text(ids),
            r1(dx),
            r1(dy),
            self.edit_notes(&an, ids)
        )))
    }

    fn rotate_parts(&mut self, a: &Args) -> ToolResult {
        let ids = a.ids("ids")?;
        let angle = a.req_num("angle_deg")?;
        self.check_ids(&ids)?;
        let b = self
            .layout
            .parts
            .iter()
            .filter(|p| ids.contains(&p.id))
            .fold(Bounds::EMPTY, |b, p| b.union(self.layout.part_bounds(p)));
        let c = b.center();
        let pivot = Vec2::new(a.num("pivot_x_mm")?.unwrap_or(c.x), a.num("pivot_y_mm")?.unwrap_or(c.y));
        self.layout.rotate(&ids, pivot, angle.to_radians());
        self.dirty = true;
        let an = self.layout.analyze();
        Ok(Output::text(format!(
            "Rotated {} by {}° about ({}, {}).{}",
            Self::ids_text(&ids),
            r1(angle),
            r1(pivot.x),
            r1(pivot.y),
            self.edit_notes(&an, &ids)
        )))
    }

    fn center_layout(&mut self) -> ToolResult {
        if self.layout.parts.is_empty() {
            return Err("the layout is empty".into());
        }
        self.layout.center_on_table();
        self.dirty = true;
        let an = self.layout.analyze();
        let size = an.bounds.size();
        let mut text = format!(
            "Centred on the largest board: the track spans {} × {} mm; {}.",
            r1(size.x),
            r1(size.y),
            table_text(&self.layout.table)
        );
        if !an.off_table.is_empty() {
            let _ = write!(text, " It does not fit: {} part(s) off the table.", an.off_table.len());
        }
        Ok(Output::text(text))
    }

    fn get_layout(&self) -> Output {
        let an = self.layout.analyze();
        let l = links(&an);
        let mut text = format!(
            "Layout \"{}\": {}, default catalogue {}, {} part(s){}.\n",
            self.layout.name,
            table_text(&self.layout.table),
            self.catalog,
            self.layout.parts.len(),
            if an.is_closed() { ", closed circuit" } else { "" }
        );
        let mut parts = Vec::new();
        for p in &self.layout.parts {
            let (line, data) = self.describe_part(p.id, &l);
            text += &line;
            text.push('\n');
            parts.push(data);
        }
        let signals: Vec<Value> = self.layout.signals.iter().map(|s| json!({"part": s.part, "end": s.end})).collect();
        let heights: Vec<Value> = self
            .layout
            .heights
            .iter()
            .map(|h| json!({"part": h.part, "end": h.end, "height_mm": r1(h.height)}))
            .collect();
        if !signals.is_empty() {
            let v: Vec<String> = self.layout.signals.iter().map(|s| format!("#{}.{}", s.part, s.end)).collect();
            let _ = writeln!(text, "Signals at: {}", v.join(", "));
        }
        if !heights.is_empty() {
            let v: Vec<String> =
                self.layout.heights.iter().map(|h| format!("#{}.{} = {} mm", h.part, h.end, r1(h.height))).collect();
            let _ = writeln!(text, "Fixed heights: {}", v.join(", "));
        }
        Output::with(
            text,
            json!({
                "name": self.layout.name,
                "table": table_json(&self.layout.table),
                "catalog": self.catalog,
                "file": self.file.as_ref().map(|f| f.display().to_string()),
                "parts": parts,
                "signals": signals,
                "heights": heights,
            }),
        )
    }

    fn check_layout(&self) -> Output {
        let an = self.layout.analyze();
        let mut text = String::new();
        if self.layout.parts.is_empty() {
            return Output::with("The layout is empty.", json!({"parts": 0, "closed": false}));
        }
        let free: Vec<&(EndRef, Pose)> = an.free_ends().collect();
        let _ = writeln!(
            text,
            "{} part(s), {} joint(s). Closed circuit: {}.",
            self.layout.parts.len(),
            an.joints.len(),
            if an.is_closed() { "yes" } else { "no" }
        );
        if !free.is_empty() {
            let v: Vec<String> = free
                .iter()
                .take(MAX_LISTED)
                .map(|(e, p)| format!("#{}.{} at {}", e.part, e.end, pose_text(*p)))
                .collect();
            let more = if free.len() > MAX_LISTED { format!(" (… {} in all)", free.len()) } else { String::new() };
            let _ = writeln!(text, "Open ends ({}): {}{more}", free.len(), v.join("; "));
        }
        for g in &an.gaps {
            let _ = writeln!(
                text,
                "Imperfect joint #{}.{} – #{}.{} at ({}, {}): {} mm apart, {}° kink.",
                g.a.part,
                g.a.end,
                g.b.part,
                g.b.end,
                r1(g.at.x),
                r1(g.at.y),
                r1(g.distance),
                r1(g.angle.to_degrees())
            );
        }
        let net = Network::build(&self.layout, &an);
        let elev = Elevations::compute(&self.layout, &net);
        let flat = self.layout.heights.is_empty();
        let clashes: Vec<_> = elev.crossings.iter().filter(|c| flat || c.too_low).collect();
        for c in clashes.iter().take(MAX_LISTED) {
            if flat {
                let _ = writeln!(
                    text,
                    "Tracks #{} and #{} cross at ({}, {}) on the same level (use a crossing part, or heights for a bridge).",
                    c.lower,
                    c.upper,
                    r1(c.at.x),
                    r1(c.at.y)
                );
            } else {
                let _ = writeln!(
                    text,
                    "#{} passes over #{} at ({}, {}) with only {} mm clearance (needs {} mm).",
                    c.upper,
                    c.lower,
                    r1(c.at.x),
                    r1(c.at.y),
                    r1(c.clearance),
                    r1(elev.clearance)
                );
            }
        }
        if !an.off_table.is_empty() {
            let _ = writeln!(text, "Off the table: {}.", Self::ids_text(&an.off_table));
        }
        let size = an.bounds.size();
        let _ = writeln!(
            text,
            "Track length {} m. Track spans {} × {} mm, from ({}, {}) to ({}, {}); {}.",
            (an.track_length / 10.0).round() / 100.0,
            r1(size.x),
            r1(size.y),
            r1(an.bounds.min.x),
            r1(an.bounds.min.y),
            r1(an.bounds.max.x),
            r1(an.bounds.max.y),
            table_text(&self.layout.table)
        );
        let mut data = json!({
            "parts": self.layout.parts.len(),
            "closed": an.is_closed(),
            "open_ends": free.iter().map(|(e, p)| {
                let mut j = pose_json(*p);
                j["part"] = json!(e.part);
                j["end"] = json!(e.end);
                j
            }).collect::<Vec<_>>(),
            "gaps": an.gaps.iter().map(|g| json!({
                "a": {"part": g.a.part, "end": g.a.end},
                "b": {"part": g.b.part, "end": g.b.end},
                "distance_mm": r1(g.distance),
                "angle_deg": r1(g.angle.to_degrees()),
            })).collect::<Vec<_>>(),
            "crossings": clashes.iter().map(|c| json!({
                "parts": [c.lower, c.upper], "x_mm": r1(c.at.x), "y_mm": r1(c.at.y), "clearance_mm": r1(c.clearance),
            })).collect::<Vec<_>>(),
            "off_table": an.off_table,
            "track_length_mm": r1(an.track_length),
            "bounds": {"min_x_mm": r1(an.bounds.min.x), "min_y_mm": r1(an.bounds.min.y),
                       "max_x_mm": r1(an.bounds.max.x), "max_y_mm": r1(an.bounds.max.y)},
        });
        if !flat {
            let max = elev.max_grade();
            let limit = self.layout.relief.max_grade;
            let _ = writeln!(
                text,
                "Steepest grade {} % (limit {} %){}; highest rail {} mm.",
                r1(max),
                r1(limit),
                if max > limit + 1e-9 { " — TOO STEEP" } else { "" },
                r1(elev.top())
            );
            data["max_grade_percent"] = json!(r1(max));
            data["grade_limit_percent"] = json!(r1(limit));
        }
        let ok = an.is_closed() && an.gaps.is_empty() && clashes.is_empty() && an.off_table.is_empty();
        text += if ok { "No problem found." } else { "" };
        data["ok"] = json!(ok);
        Output::with(text.trim_end().to_owned(), data)
    }

    /// Parts list lines as JSON, plus the text table.
    fn bom(&self) -> (String, Vec<Value>, Value) {
        let an = self.layout.analyze();
        let mut text = String::new();
        let mut lines = Vec::new();
        for b in &an.bom {
            let desc = describe_fr(&b.description);
            if b.is_flex() {
                let m = (b.length / 1000.0 * 100.0).round() / 100.0;
                let _ = writeln!(text, "{m} m\t{desc} ({} tronçons)", b.count);
                lines.push(json!({"quantity": m, "unit": "m", "article": b.article, "description": desc,
                    "system": b.system, "pieces": b.count, "flex": true}));
            } else {
                let _ = writeln!(text, "{} ×\t{}\t{desc}\t{}", b.count, b.article, b.system);
                lines.push(json!({"quantity": b.count, "unit": "piece", "article": b.article, "description": desc,
                    "system": b.system, "kind": kind_name(b.kind), "length_mm": r1(b.length),
                    "handlaid": b.is_handlaid()}));
            }
        }
        let flex_m: f64 = an.bom.iter().filter(|b| b.is_flex()).map(|b| b.length).sum::<f64>() / 1000.0;
        let totals = json!({
            "items": an.item_count(),
            "articles": an.bom.iter().filter(|b| !b.is_flex()).count(),
            "flex_m": (flex_m * 100.0).round() / 100.0,
            "track_length_m": (an.track_length / 10.0).round() / 100.0,
        });
        let _ = write!(
            text,
            "Total: {} piece(s), {} different article(s), {} m of track",
            totals["items"], totals["articles"], totals["track_length_m"]
        );
        if flex_m > 0.0 {
            let _ = write!(text, " (incl. {} m of flex track)", totals["flex_m"]);
        }
        text.push('.');
        (text, lines, totals)
    }

    fn parts_list(&self) -> Output {
        if self.layout.parts.is_empty() {
            return Output::with("The layout is empty: nothing to buy.", json!({"lines": [], "totals": {"items": 0}}));
        }
        let (text, lines, totals) = self.bom();
        Output::with(
            format!("Liste des pièces — {}\n{text}", self.layout.name),
            json!({"lines": lines, "totals": totals}),
        )
    }

    fn shopping_list(&self, country: &str) -> ToolResult {
        let country = country.trim().to_uppercase();
        let country = if country == "UK" { "GB".to_owned() } else { country };
        if shop::links("", &country).is_none() {
            return Err(format!("unsupported country \"{country}\"; use one of {}", shop::COUNTRIES.join(", ")));
        }
        if self.layout.parts.is_empty() {
            return Err("the layout is empty: build some track first".into());
        }
        let (bom_text, mut lines, totals) = self.bom();
        let mut text = format!("{}\n\nSearch links ({country}):\n", bom_text);
        // hand-laid turnouts are built, not bought
        for line in lines.iter_mut().filter(|l| l["handlaid"] != true) {
            let article = line["article"].as_str().unwrap_or("").to_owned();
            let system = line["system"].as_str().unwrap_or("").to_owned();
            let query = if line["flex"] == true || article.is_empty() {
                format!("{} {}", shop::brand(&system), line["description"].as_str().unwrap_or(""))
            } else {
                format!("{} {article}", shop::brand(&system))
            };
            let links = shop::links(&query, &country).expect("country checked");
            let _ = writeln!(text, "- {query} (× {}):", line["quantity"]);
            for (site, url) in &links {
                let _ = writeln!(text, "    {site}: {url}");
            }
            line["search"] = json!(query);
            line["links"] = links.iter().map(|(site, url)| json!({"site": site, "url": url})).collect();
        }
        text += "\n";
        text += shop::AGENT_INSTRUCTIONS;
        Ok(Output::with(
            text,
            json!({"country": country, "lines": lines, "totals": totals, "instructions": shop::AGENT_INSTRUCTIONS}),
        ))
    }

    fn set_height(&mut self, part: PartId, end: usize, height: f64) -> ToolResult {
        if !(-1000.0..=1000.0).contains(&height) {
            return Err(format!("height_mm must be between -1000 and 1000, got {height}"));
        }
        let an = self.layout.analyze();
        self.check_end(&an, part, end, false)?;
        let partner = match links(&an).get(&EndRef { part, end }) {
            Some(Link::Joined(o)) => Some(*o),
            _ => None,
        };
        self.layout.set_height(part, end, height, partner);
        self.dirty = true;
        let an = self.layout.analyze();
        let elev = Elevations::compute(&self.layout, &Network::build(&self.layout, &an));
        Ok(Output::text(format!(
            "Height at #{part}.{end} set to {} mm ({} fixed height(s)). Steepest grade now {} % (limit {} %).",
            r1(height),
            self.layout.heights.len(),
            r1(elev.max_grade()),
            r1(self.layout.relief.max_grade)
        )))
    }

    fn add_signal(&mut self, part: PartId, end: usize) -> ToolResult {
        let an = self.layout.analyze();
        self.check_end(&an, part, end, false)?;
        if self.layout.signal_at(part, end).is_some() {
            return Ok(Output::text(format!("There is already a signal at #{part}.{end}.")));
        }
        self.layout.toggle_signal(part, end);
        self.dirty = true;
        Ok(Output::text(format!(
            "Signal added at #{part}.{end} ({} signal(s) in the layout).",
            self.layout.signals.len()
        )))
    }

    // ------------------------------------------------------------ files

    fn json_path(path: &str) -> Result<PathBuf, String> {
        let p = PathBuf::from(path.trim());
        if !has_ext(&p, "json") {
            return Err(format!(
                "\"{path}\": layouts are saved as .json (railplan's native format), e.g. my-layout.railplan.json"
            ));
        }
        std::path::absolute(&p).map_err(|e| format!("bad path \"{path}\": {e}"))
    }

    fn save_to(&mut self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent()
            && !dir.as_os_str().is_empty()
            && !dir.is_dir()
        {
            return Err(format!("folder {} does not exist", dir.display()));
        }
        self.layout.save(path).map_err(|e| format!("could not save {}: {e}", path.display()))?;
        self.file = Some(path.to_owned());
        self.dirty = false;
        Ok(())
    }

    fn save_layout(&mut self, path: &str) -> ToolResult {
        let p = Self::json_path(path)?;
        self.save_to(&p)?;
        Ok(Output::with(
            format!("Saved \"{}\" ({} parts) to {}.", self.layout.name, self.layout.parts.len(), p.display()),
            json!({"path": p.display().to_string()}),
        ))
    }

    fn open_layout(&mut self, path: &str) -> ToolResult {
        let p = std::path::absolute(PathBuf::from(path.trim())).map_err(|e| format!("bad path \"{path}\": {e}"))?;
        if !p.is_file() {
            return Err(format!("file {} does not exist", p.display()));
        }
        let mut note = String::new();
        if has_ext(&p, "xtc") {
            let bytes = std::fs::read(&p).map_err(|e| format!("could not read {}: {e}", p.display()))?;
            let (layout, report) = model::xtc::import_xtc(&catalog::decode(&bytes));
            if layout.parts.is_empty() {
                return Err(format!("no importable track in {}", p.display()));
            }
            let _ =
                write!(note, " Imported from XTrackCAD: {} parts, {} flex track sections", report.parts, report.flex);
            if report.approximated > 0 {
                let _ = write!(note, ", {} approximated transitions", report.approximated);
            }
            if report.skipped_total() > 0 {
                let what: Vec<String> = report.skipped.iter().map(|(k, n)| format!("{n} {k}")).collect();
                let _ = write!(note, "; skipped: {}", what.join(", "));
            }
            note += ". Save it with save_layout (.json).";
            self.layout = layout;
            self.file = None;
            self.dirty = true;
        } else if has_ext(&p, "json") {
            self.layout = Layout::load(&p).map_err(|e| format!("could not open {}: {e}", p.display()))?;
            self.file = Some(p.clone());
            self.dirty = false;
        } else {
            return Err(format!("{}: only .json (railplan) and .xtc (XTrackCAD) layouts can be opened", p.display()));
        }
        let an = self.layout.analyze();
        Ok(Output::text(format!(
            "Opened \"{}\" from {}: {} part(s), {}, {}.{note}",
            self.layout.name,
            p.display(),
            self.layout.parts.len(),
            table_text(&self.layout.table),
            if an.is_closed() { "closed circuit" } else { "not closed" }
        )))
    }

    fn open_in_railplan(&mut self, path: Option<&str>) -> ToolResult {
        let target = match (path, &self.file) {
            (Some(p), _) => Self::json_path(p)?,
            (None, Some(f)) => f.clone(),
            (None, None) => {
                let stem: String =
                    self.layout.name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
                std::env::temp_dir().join(format!("{stem}-{}.railplan.json", std::process::id()))
            }
        };
        if self.dirty || path.is_some() || self.file.as_ref() != Some(&target) || !target.is_file() {
            self.save_to(&target)?;
        }
        let how = launch::open_gui(&target)?;
        Ok(Output::with(
            format!("Saved to {} and opened it in railplan ({how}).", target.display()),
            json!({"path": target.display().to_string()}),
        ))
    }
}
