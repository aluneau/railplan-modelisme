use super::*;

/// Send one request and return its response.
fn rpc(s: &mut Server, method: &str, params: Value) -> Value {
    s.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})).expect("a response")
}

/// Call a tool and return its result object.
fn call(s: &mut Server, name: &str, args: Value) -> Value {
    let r = rpc(s, "tools/call", json!({"name": name, "arguments": args}));
    assert!(r.get("error").is_none(), "{name}: {r}");
    r["result"].clone()
}

/// Call a tool that must succeed; returns (text, structuredContent).
fn ok(s: &mut Server, name: &str, args: Value) -> (String, Value) {
    let r = call(s, name, args);
    let text = r["content"][0]["text"].as_str().unwrap().to_owned();
    assert_eq!(r["isError"], false, "{name}: {text}");
    (text, r["structuredContent"].clone())
}

/// Call a tool that must fail; returns its message.
fn fails(s: &mut Server, name: &str, args: Value) -> String {
    let r = call(s, name, args);
    assert_eq!(r["isError"], true, "{name} should fail: {r}");
    r["content"][0]["text"].as_str().unwrap().to_owned()
}

const OVAL: &str = "S S S C C C C C C S S S S C C C C C C";

/// A fresh server with an R1 oval built by hand: one straight, then `extend`.
fn oval() -> Server {
    let mut s = Server::new();
    ok(&mut s, "new_layout", json!({"name": "Test", "table_width_cm": 200, "table_depth_cm": 100}));
    let (_, d) = ok(&mut s, "add_part", json!({"article": "62188", "x_mm": 300, "y_mm": 100}));
    assert_eq!(d["part"]["id"], 1);
    ok(&mut s, "extend", json!({"from_part": 1, "from_end": 1, "sequence": OVAL}));
    s
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("railplan-mcp-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn initialize_reports_server_and_capabilities() {
    let mut s = Server::new();
    let r = rpc(&mut s, "initialize", json!({"protocolVersion": PROTOCOL_VERSION, "capabilities": {}}));
    assert_eq!(r["jsonrpc"], "2.0");
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSION);
    assert_eq!(r["result"]["serverInfo"]["name"], "railplan");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    assert!(r["result"]["instructions"].as_str().unwrap().contains("extend"));
    // the initialized notification gets no answer; ping gets an empty result
    assert!(s.handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
    assert_eq!(rpc(&mut s, "ping", json!({}))["result"], json!({}));
}

#[test]
fn protocol_errors() {
    let mut s = Server::new();
    assert_eq!(rpc(&mut s, "resources/list", json!({}))["error"]["code"], -32601);
    let unknown = rpc(&mut s, "tools/call", json!({"name": "fly", "arguments": {}}));
    assert_eq!(unknown["error"]["code"], -32602);
    assert!(unknown["error"]["message"].as_str().unwrap().contains("extend"));
    let parse: Value = serde_json::from_str(&s.handle_line("{not json").unwrap()).unwrap();
    assert_eq!(parse["error"]["code"], -32700);
    assert!(s.handle_line("   ").is_none());
}

#[test]
fn every_tool_is_listed_with_a_valid_schema() {
    let mut s = Server::new();
    let r = rpc(&mut s, "tools/list", json!({}));
    let tools = r["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for expected in [
        "list_catalogs",
        "search_parts",
        "new_layout",
        "apply_template",
        "add_part",
        "attach_part",
        "extend",
        "remove_parts",
        "move_parts",
        "rotate_parts",
        "center_layout",
        "get_layout",
        "check_layout",
        "get_parts_list",
        "shopping_list",
        "set_height",
        "add_signal",
        "save_layout",
        "open_layout",
        "open_in_railplan",
    ] {
        assert!(names.contains(&expected), "{expected} missing");
    }
    for t in tools {
        assert!(t["description"].as_str().unwrap().len() > 20, "{}", t["name"]);
        let schema = &t["inputSchema"];
        assert_eq!(schema["type"], "object");
        let props = schema["properties"].as_object().unwrap();
        for req in schema["required"].as_array().unwrap() {
            assert!(props.contains_key(req.as_str().unwrap()), "{}: required {req} not a property", t["name"]);
        }
        for (k, p) in props {
            assert!(p["type"].is_string(), "{}.{k} has no type", t["name"]);
        }
    }
}

#[test]
fn catalogues_and_search() {
    let mut s = Server::new();
    let (text, d) = ok(&mut s, "list_catalogs", json!({}));
    assert!(text.contains("Trix C-Track"));
    assert!(d["catalogs"].as_array().unwrap().len() > 50);

    let (_, d) = ok(&mut s, "search_parts", json!({"kind": "turnout", "query": "left"}));
    let parts = d["parts"].as_array().unwrap();
    assert!(parts.iter().any(|p| p["article"] == "62611"));
    assert!(parts.iter().all(|p| p["kind"] == "turnout"));
    let (_, d) = ok(&mut s, "search_parts", json!({"query": "62130"}));
    assert_eq!(d["parts"][0]["radius_mm"], 360.0);
    assert_eq!(d["parts"][0]["angle_deg"], 30.0);
    assert_eq!(d["parts"][0]["description_fr"], "Courbe R1=360 mm 30°");

    let (_, d) = ok(&mut s, "search_parts", json!({"catalog": "Marklin C", "query": "188"}));
    assert_eq!(d["parts"][0]["article"], "24188");
    assert!(fails(&mut s, "search_parts", json!({"kind": "tunnel"})).contains("straight"));
    assert!(fails(&mut s, "search_parts", json!({"catalog": "nothing like this"})).contains("list_catalogs"));
}

#[test]
fn extend_builds_a_closed_oval() {
    let mut s = oval();
    let (text, d) = ok(&mut s, "check_layout", json!({}));
    assert_eq!(d["closed"], true, "{text}");
    assert_eq!(d["gaps"].as_array().unwrap().len(), 0, "{text}");
    assert_eq!(d["parts"], 20);
    ok(&mut s, "center_layout", json!({}));
    let (text, d) = ok(&mut s, "check_layout", json!({}));
    assert_eq!(d["ok"], true, "{text}");

    let (text, d) = ok(&mut s, "get_parts_list", json!({}));
    let count =
        |art: &str| d["lines"].as_array().unwrap().iter().find(|l| l["article"] == art).unwrap()["quantity"].clone();
    assert_eq!(count("62188"), 8, "{text}");
    assert_eq!(count("62130"), 12);
    assert_eq!(d["totals"]["items"], 20);
    assert!(text.contains("Courbe R1"), "{text}");
}

#[test]
fn templates_and_shopping_list() {
    let mut s = Server::new();
    let (text, d) = ok(&mut s, "apply_template", json!({"template": "oval_with_siding"}));
    assert_eq!(d["ok"], true, "{text}");
    let (text, d) = ok(&mut s, "shopping_list", json!({}));
    assert!(text.contains("https://www.amazon.fr/s?k=Trix+62611"), "{text}");
    assert!(text.contains("never"), "{text}");
    assert!(d["lines"][0]["links"].as_array().unwrap().len() >= 5);
    ok(&mut s, "shopping_list", json!({"country": "de"}));
    assert!(fails(&mut s, "shopping_list", json!({"country": "US"})).contains("FR"));
}

#[test]
fn attaching_reports_the_new_part_and_checks_ends() {
    let mut s = Server::new();
    ok(&mut s, "add_part", json!({"article": "S", "x_mm": 100, "y_mm": 100, "heading_deg": 90}));
    let (text, d) = ok(&mut s, "attach_part", json!({"article": "D", "to_part": 1, "to_end": 1}));
    assert_eq!(d["id"], 2, "{text}");
    let ends = d["part"]["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 3);
    assert_eq!(ends[0]["connection"], json!({"part": 1, "end": 1}));
    assert_eq!(ends[1]["connection"], "open");
    // the straight is heading up: the turnout's straight end is right above it
    assert!((ends[1]["heading_deg"].as_f64().unwrap() - 90.0).abs() < 0.1);

    let busy = fails(&mut s, "attach_part", json!({"article": "S", "to_part": 1, "to_end": 1}));
    assert!(busy.contains("joined to #2.0") && busy.contains("Open ends of #1: 0"), "{busy}");
    let unknown = fails(&mut s, "attach_part", json!({"article": "62189", "to_part": 2, "to_end": 1}));
    assert!(unknown.contains("62188"), "{unknown}");
    assert!(fails(&mut s, "attach_part", json!({"article": "S", "to_part": 9, "to_end": 0})).contains("1, 2"));
    assert!(fails(&mut s, "attach_part", json!({"article": "S", "to_part": 2, "to_end": 5})).contains("0 to 2"));
    assert!(fails(&mut s, "add_part", json!({"article": "S", "colour": "red"})).contains("x_mm"));

    // extend down the diverging track; a failing token leaves nothing behind
    let (text, _) = ok(&mut s, "extend", json!({"from_part": 2, "from_end": 2, "sequence": "C@1 S"}));
    assert!(text.contains("Placed 2"), "{text}");
    let n = s.layout().parts.len();
    let err = fails(&mut s, "extend", json!({"from_part": 2, "from_end": 1, "sequence": "S S zzz"}));
    assert!(err.contains("token 3") && err.contains("Nothing was placed"), "{err}");
    assert_eq!(s.layout().parts.len(), n);
}

#[test]
fn editing_heights_and_signals() {
    let mut s = oval();
    ok(&mut s, "move_parts", json!({"ids": [1, 2], "dx_mm": 10, "dy_mm": 0}));
    let (_, d) = ok(&mut s, "check_layout", json!({}));
    assert_eq!(d["closed"], false);
    ok(&mut s, "move_parts", json!({"ids": [1, 2], "dx_mm": -10, "dy_mm": 0}));
    let all: Vec<u64> = s.layout().parts.iter().map(|p| p.id).collect();
    ok(&mut s, "rotate_parts", json!({"ids": all, "angle_deg": 90}));
    let (_, d) = ok(&mut s, "check_layout", json!({}));
    assert_eq!(d["closed"], true);

    ok(&mut s, "set_height", json!({"part": 1, "end": 0, "height_mm": 0}));
    let (text, _) = ok(&mut s, "set_height", json!({"part": 11, "end": 0, "height_mm": 40}));
    assert!(text.contains("Steepest grade"), "{text}");
    let (_, d) = ok(&mut s, "check_layout", json!({}));
    assert!(d["max_grade_percent"].as_f64().unwrap() > 0.5);
    ok(&mut s, "add_signal", json!({"part": 3, "end": 1}));
    let (text, _) = ok(&mut s, "add_signal", json!({"part": 3, "end": 1}));
    assert!(text.contains("already"));
    assert_eq!(s.layout().signals.len(), 1);

    let (text, _) = ok(&mut s, "remove_parts", json!({"ids": [5]}));
    assert!(text.contains("#4.1") && text.contains("#6.0"), "{text}");
    let (text, d) = ok(&mut s, "get_layout", json!({}));
    assert_eq!(d["parts"].as_array().unwrap().len(), 19);
    assert!(text.contains("#4 62188") && text.contains("open"), "{text}");
}

#[test]
fn save_and_open_roundtrip() {
    let dir = temp_dir("roundtrip");
    let mut s = oval();
    let path = dir.join("oval.railplan.json");
    ok(&mut s, "save_layout", json!({"path": path.to_str().unwrap()}));
    let before = s.layout().clone();
    assert!(fails(&mut s, "save_layout", json!({"path": dir.join("oval.xtc").to_str().unwrap()})).contains(".json"));

    let mut t = Server::new();
    let (text, _) = ok(&mut t, "open_layout", json!({"path": path.to_str().unwrap()}));
    assert!(text.contains("20 part(s)") && text.contains("closed circuit"), "{text}");
    assert_eq!(t.layout(), &before);
    assert!(
        fails(&mut t, "open_layout", json!({"path": dir.join("missing.json").to_str().unwrap()})).contains("exist")
    );

    // XTrackCAD import
    let sample = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/xtc/3oval2loops_mrklnhomde_v1_2013_04.xtc");
    let (text, _) = ok(&mut t, "open_layout", json!({"path": sample.to_str().unwrap()}));
    assert!(text.contains("Imported"), "{text}");
    assert!(!t.layout().parts.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn new_layout_takes_a_table_shape() {
    let mut s = Server::new();
    let (text, d) = ok(&mut s, "new_layout", json!({"table_shape": "L", "table_width_cm": 300, "table_depth_cm": 200}));
    assert!(text.contains("table of 2 board(s), 3000 × 2000 mm overall"), "{text}");
    assert_eq!(d["table"]["shape"], "L");
    assert_eq!(d["table"]["boards"][1]["width_mm"], 600.0);
    let (_, d) = ok(&mut s, "get_layout", json!({}));
    assert_eq!(d["table"]["boards"].as_array().unwrap().len(), 2);
    // explicit boards
    let boards = json!([{"x_cm": 0, "y_cm": 0, "width_cm": 120, "depth_cm": 60}, {"x_cm": 120, "y_cm": 0, "width_cm": 120, "depth_cm": 60, "angle_deg": 90}]);
    let (text, _) = ok(&mut s, "new_layout", json!({"boards": boards}));
    assert!(text.contains("rotated 90°"), "{text}");
    assert!(fails(&mut s, "new_layout", json!({"table_shape": "star"})).contains("table_shape"));
    assert!(fails(&mut s, "new_layout", json!({"boards": [{"width_cm": -1, "depth_cm": 60}]})).contains("width_cm"));
}

#[test]
fn a_climb_that_is_too_steep_is_a_problem() {
    let mut s = oval();
    ok(&mut s, "center_layout", json!({}));
    let (_, d) = ok(&mut s, "check_layout", json!({}));
    assert_eq!(d["ok"], true);
    ok(&mut s, "set_height", json!({"part": 1, "end": 0, "height_mm": 0}));
    ok(&mut s, "set_height", json!({"part": 11, "end": 0, "height_mm": 200}));
    let (text, d) = ok(&mut s, "check_layout", json!({}));
    assert!(text.contains("TOO STEEP") && !text.contains("No problem found"), "{text}");
    assert_eq!(d["ok"], false);
}

#[test]
fn flexible_track_is_searched_for_by_name_and_scale() {
    let (a, b) = (geom::Vec2::new(0.0, 100.0), geom::Vec2::new(800.0, 100.0));
    let ends = (geom::Pose::new(a, std::f64::consts::PI), geom::Pose::new(b, 0.0));
    let (d, at) = model::flex::flex_part("HO", &[geom::Segment::Line { a, b }], ends.0, ends.1);
    let mut l = model::Layout::default();
    l.add_part(&std::sync::Arc::new(d), at);
    let dir = temp_dir("flex");
    let path = dir.join("flex.json");
    l.save(&path).unwrap();
    let mut s = Server::new();
    ok(&mut s, "open_layout", json!({"path": path}));
    let (text, d) = ok(&mut s, "shopping_list", json!({}));
    assert_eq!(d["lines"][0]["search"], "voie flexible H0", "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}
