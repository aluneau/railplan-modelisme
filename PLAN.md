# PLAN — A modern track planner in Rust (XTrackCAD successor)

Working name: **`railplan`** (placeholder; rename anytime).

## 0. Status (2026-12-22)

| Phase | State |
|---|---|
| 0 Bootstrap | ✅ workspace, git, rustfmt/clippy clean (CI: macOS and Linux builds, clippy and tests) |
| 1 Geometry + catalogue | ✅ 5,286 parts parsed from 337 XTrackCAD files; Trix C library generated (35 parts) |
| 2 Minimal editor | ✅ catalogue + search, click/keyboard building, ghost preview, Tab flip, drag-to-snap, live checks & BOM, undo, JSON save/open, templates |
| 3 Output & polish | 🟡 SVG 1:1 export, **PDF printing on A4 at real size** (only sheets with track, best orientation, overlap + alignment marks, joint ticks, scale bar), **XTrackCAD `.xtc` import**, dark mode, shortcuts window, macOS `.app` bundle, Linux download, English and French, CI done; WASM to do |
| 4–5 | 🟡 **Operating mode**: trains run on the track graph (turnouts set by click, trailed turnouts thrown, buffers, train-ahead protection), **automatic block signals** (red / yellow / green, manual hold), scale km/h throttle; **heights mode** (fix joint heights, even grades computed in between, grade colours and arrows, clearance check at crossings, profile view, heights printed on the PDF, upper tracks drawn on top); **flex track tool** (draw, join two ends with a biarc, cut), **Décor mode** (text, dimensions, buildings/zones with presets, polygons, circles, lines, layers for track and decor, background image calibrated by two points, printed on the PDF), **turntables and traversers** (inline form with live preview, bridge turned by click in operating mode, locomotive carried round, .xtc TURNTABLE import/export), **exports** SVG / PDF / DXF / XTrackCAD .xtc, **order window** with an AI shopping prompt, **MCP server**, transition curves, helix, parallel track, mirror, straighten, tunnels and bridges, **part designer**, **boards** (L, U, shelves, modules, frames, cutting list), **rolling stock inventory**, **blocks, sensors and switch motors**, **3D view** (OpenGL scene with shadows, free / follow / cab cameras, clicks on track), **optional electrical simulation** (analog DC or DCC, polarity and short circuits, live wiring diagrams). Left: see [docs/parity.md](docs/parity.md) |

Decisions taken (§11): **GPL-3.0-or-later**, **egui**, **JSON** native format, working name **railplan**.
Implementation notes: `io` lives in `model` (JSON, `xtc.rs` import) and `app/export.rs` (SVG), `app/pdf.rs`
(hand-written PDF, no dependency); the app uses the
platform UI font (SF Pro / Inter / Noto) with variable-weight bold.

Tests: about 360, passing on macOS and Linux (geometry property tests, catalogue, model, and headless egui UI tests that drive
mouse/keyboard via `egui_kittest`; all 46 XTrackCAD example layouts are imported and checked for
lost joints). `RAILPLAN_SCREENS=<dir> cargo test -p railplan` also saves
screenshots; `tools/shot.sh` captures the real window with `RAILPLAN_DEMO=loop,dark,…`.

**To verify by a human:** Trix article numbers (62xxx) against the Trix catalogue.

## 1. Goal

Build a free, cross-platform (macOS + Linux first, Windows "for free") model railway
track planner in Rust, with a modern, pleasant UI, that:

1. Lets me design a **simple Trix C-track (H0) layout** quickly and correctly — this is
   the first real use case and the yardstick for every early decision.
2. Reuses XTrackCAD's huge, battle-tested **parts libraries** (`.xtp`, 352 files) and can
   **open XTrackCAD layouts** (`.xtc`), so we inherit 25 years of data instead of
   re-entering it.
3. Grows, phase by phase, toward XTrackCAD's feature set where it matters, while being
   far easier to use.

"Perfect" is the direction, not phase 1. XTrackCAD is ~140k lines of C (110k app +
30k UI toolkit) with 145 commands. A full port is years of work; a focused tool for
**sectional track** (Trix C, Märklin C, Roco geoLine, Fleischmann…) is weeks. We build
that first, and make it excellent.

## 2. What XTrackCAD is (findings from the 5.3.1 source)

Source studied: Debian `xtrkcad_5.3.1GA.orig.tar.bz2` (upstream: SourceForge
`xtrkcad-fork`, Mercurial).

| Area | Where | Notes |
|---|---|---|
| Core track model | `app/bin/track.c`, `trkseg.c`, `trkendpt.c` | Tracks = segments (straight `S`, curve `C`, Bézier, Cornu) + endpoints (`T`/`E`) with connections |
| Track types | `tstraigh.c`, `tcurve.c`, `tbezier.c`, `tcornu.c`, `tease.c`, `turnout.c`, `cturntbl.c` | Flex track, easements, sectional pieces ("turnouts" = any library part, even a straight) |
| Commands / tools | `c*.c` (`cselect`, `cjoin`, `cturnout`, `cparalle`, `celev`, `cprofile`, `ctrain`…) | 145 commands; train simulation, elevations, profiles, printing, DXF/SVG export |
| UI toolkit | `app/wlib/gtklib` (GTK2 + Cairo), `wlib/mswlib` (Win32) | **On macOS it runs through GTK** → non-native, dated look; the main UX pain point |
| Parts libraries | `app/lib/params/*.xtp` (352 files) | `mrklnhoc-de.xtp` / `HO-Marklin C-Track.xtp`: 43–45 Märklin C parts. **No Trix C file**, but Trix C has the **same geometry** as Märklin C |
| Layout files | `.xtc` text format, `VERSION 10+` | Records: `TURNOUT`, `STRAIGHT`, `CURVE`, `CORNU`, `JOINT`, `STRUCTURE`, `DRAW`, `TEXT`, `LAYERS`, `ROOMSIZE`, `SCALE`… |
| License | GPL v2 **or later** | See §4 |

### `.xtp` part format (what we must parse)

```
CONTENTS Märklin C-Gleis HO Scale
SUBCONTENTS Märklin C-Gleis Gleisgerade
TURNOUT HO "Märklin C-Gleis\tGerade 188.3mm\t24188"
    U "Gerader Abschnitt" "XtrkCad" "Märklin C-Gleis" "Gerade 188.3mm" "24188" 7.413386
    P "Normal" 1                          # path = ordered list of segment indices
    E 0.000000 0.000000 270.000000        # endpoint x y angle (inches, degrees, 0 = north, clockwise)
    E 7.413386 0.000000 90.000000
    S 0 0.000000 0.000000 0.000000 7.413386 0.000000   # straight: color width x1 y1 x2 y2
    L 8421376 0.03 0 0.7874 7.413386 0.7874           # decoration lines (ties/ballast edges)
    END
```

Curves use `C color width radius cx cy a0 a1`. Units are inches inside the files; the UI
will be metric (mm/cm) by default.

## 3. Why rewrite rather than just use XTrackCAD

- The macOS build depends on GTK: non-native look, no trackpad gestures, odd file dialogs and retina rendering.
- The UI is hard to learn: modal commands, lots of dialogs, a hotbar instead of a searchable catalogue, few visual cues for good or bad joints.
- Sectional-track workflows (click-to-append the next piece, flip a turnout, close a loop) are possible but clumsy.
- C plus a homemade widget toolkit makes contributions hard. Rust gives us memory safety, easy cross-platform builds and a WebAssembly build that runs in a browser.

## 4. Licensing decision

- XTrackCAD is **GPL-2.0-or-later**. Translating its C code to Rust line by line would make a derivative work, so it would have to be GPL as well.
- The `.xtp` libraries are distributed under the same license. If we ship them, our distribution also falls under the GPL.
- **Decision (proposed):** license `railplan` as **GPL-3.0-or-later**, which is compatible with "v2 or later". That lets us study the code closely, port algorithms such as Cornu easements, joining and parallel tracks, and bundle the `.xtp` files. We credit XTrackCAD in the README and the About box.

## 5. Tech stack

| Concern | Choice | Why |
|---|---|---|
| Language | Rust (stable, edition 2024) | Asked for, safe, fast |
| GUI | **egui / eframe** (wgpu backend) | Pure Rust; built for custom canvases (CAD), runs natively on macOS, Linux and Windows **and** as WASM in a browser; fast to build |
| 2D geometry | `glam` (vectors) + our own `Segment` types; `kurbo` for Bézier/arc helpers | Exact control over arcs; we need precise track math, not generic shapes |
| Spatial index | `rstar` (R-tree) | Hit-testing and endpoint snapping on big layouts |
| Parsing | Hand-written line parser (`nom` if it gets hairy) | `.xtp` and `.xtc` are simple line-based formats |
| Native file format | JSON via `serde` (`.railplan.json`), versioned schema | Diff-friendly, easy to inspect; `.xtc` stays as import/export |
| Export | SVG (`svg` crate), PDF (`printpdf`) at 1:1 tiled scale, PNG | Print templates to lay out on the table |
| Undo/redo | Command pattern on an immutable-ish document | Snapshots of the document; the last 500 changes |
| i18n | `fluent` | French, English and German UI (the part names are German) |
| Tests | `cargo test`, `insta` snapshots, `proptest` for geometry | Geometry must be provably correct |
| CI | GitHub Actions: macOS + Linux build, clippy, fmt, tests | |
| Packaging | `cargo-bundle` (`.app`/`.dmg`), AppImage or Flatpak, WASM on a static page | |

Alternatives considered:
- **Tauri** with a web UI: nicer widgets, but the canvas lives in JavaScript, so there are two languages to maintain.
- **iced:** pretty, but canvas performance and the API are less mature for CAD work.
- **Slint:** good for forms, weaker for an infinite zoomable canvas.

We can revisit after Phase 1, because the core stays UI-agnostic.

## 6. Architecture (Cargo workspace)

```
railplan/
├─ crates/
│  ├─ geom/        # pure math: Vec2, Pose (pos+heading), Segment {Line, Arc, Bezier, Cornu},
│  │               #   transforms, length, offset (parallel), intersections, closest point
│  ├─ catalog/     # Part definitions + .xtp parser + catalog search/index; Trix C generator
│  ├─ model/       # Layout document: placed parts, connections graph, layers, room/table,
│  │               #   commands (undo/redo), validation (open ends, bad joints, BOM)
│  ├─ io/          # native JSON load/save, .xtc import (later export), SVG/PDF/PNG export
│  └─ app/         # eframe UI: canvas, tools, panels; thin layer over model
├─ assets/params/  # bundled .xtp (subset first: Märklin C, Trix C, Roco geoLine…)
├─ tests/fixtures/ # sample .xtp/.xtc from XTrackCAD
└─ PLAN.md
```

Rules: `geom`, `catalog`, `model` and `io` have **no UI dependency** and are fully
unit-tested. `app` holds no business logic.

### Core data model (sketch)

```rust
struct Pose { pos: Vec2 /* mm */, heading: f64 /* rad */ }

struct PartDef {            // from catalog
    id: PartId,             // "trix-c/62188"
    system: String,         // "Trix C"
    article: String,        // "62188"
    name: LocalizedText,
    segments: Vec<Segment>, // centreline geometry
    paths: Vec<Vec<usize>>, // routes through the part (turnouts: 2+)
    ends: Vec<Pose>,        // connection points, local coords
    outline: Vec<Shape>,    // drawing (ballast bed, ties)
}

struct PlacedPart { id: Uuid, def: PartId, pose: Pose, flipped: bool, layer: LayerId }

struct Connection { a: (Uuid, usize), b: (Uuid, usize) }  // end-to-end joints

struct Layout { meta, room: Rect, tables: Vec<Polygon>, parts: Vec<PlacedPart>,
                connections: Vec<Connection>, layers: Vec<Layer>, notes: Vec<Note> }
```

Connection tolerance follows XTrackCAD: a joint is "good" when the gap is < 0.1 mm and
the angle error is < 0.5° (configurable). Anything worse shows as a red marker.

## 7. UX principles ("make it perfect")

1. **Sectional-track first.** Select an open end, then pick a part, or press a key such as `S` (straight), `C` (curve), `G` or `D` (turnout to the left or right, *gauche* and *droite*). The part snaps on immediately. `Tab` flips its direction or turnout hand; `Backspace` removes the last piece.
2. **Searchable catalogue panel** with drawings of the parts. Search by name, article number ("62188") or radius ("R2"). Filter to the systems I own.
3. **Live feedback.** Open ends glow, gaps and kinks show in red, a loop flashes green when it closes, and the cursor shows the radius and length.
4. **Bill of materials updates live** (part, article, quantity), with an optional price list and CSV export. Optional "my inventory": warn when the plan uses more pieces than I own.
5. **Real-world canvas.** Table outline in cm, a 1:1 grid, and a ruler/measure tool. Smooth zoom and pan with the trackpad (pinch and two-finger scroll).
6. **Modeless where possible.** Selection is the default tool; dragging a part moves it, and it re-snaps to nearby ends.
7. **Templates / wizards:** "oval on a 180×90 table", "oval + siding", "station with 2 tracks". These generate a starting layout.
8. **Deep undo** (the last 500 changes), autosave, and crash-safe files.
9. **Print 1:1** on A4 tiles with alignment marks, so I can lay the plan on the table.
10. Native macOS feel: standard shortcuts (⌘Z, ⌘S, ⌘O), dark mode, retina display.

## 8. Roadmap

Each phase ends with something usable and demoable.

### Phase 0 — Bootstrap (½ day)
- Rust toolchain: installed (Homebrew, rustc/cargo 1.100.1). `git init`, create the workspace skeleton, CI, `rustfmt` and `clippy` config.
- Copy the relevant XTrackCAD `.xtp` files into `tests/fixtures/`, with their license file.
- ✅ `cargo test` and `cargo run` open an empty eframe window on macOS.

### Phase 1 — Geometry + catalogue (core, no UI)
- `geom`: Pose, Line and Arc segments, transforms, end poses, flip (mirror) and tolerance comparison.
- `catalog`: an `.xtp` parser for `TURNOUT` / `U` / `P` / `E` / `S` / `C` / `L` / `END` records, converting inches to mm.
- **Trix C library:** generated from the Märklin C definition by mapping article numbers 24xxx → 62xxx, for example 24188 → 62188, 24130 → 62130 and 24611 → 62611. Check the mapping against the Trix catalogue, and leave out parts that don't exist for Trix. Store it as our own catalogue file.
- Property tests:
  - 12 × 62130 (R1 30°) close a circle within tolerance.
  - The diverging route of a 62611 turnout plus a 62224 curve equals the parallel track spacing of 77.5 mm.
- ✅ A CLI `railplan-cli list "Trix C"` prints all parts with their end poses.

### Phase 2 — Minimal editor: an oval on a table 🎯 (*first real goal*)
- Infinite canvas with pan, zoom, grid, and an editable table rectangle (e.g. 180 × 90 cm).
- Catalogue panel (Trix C), with click-to-place and click-to-append at the selected open end.
- Automatic snapping to nearby ends, a connection graph, and open-end markers.
- Select, move, rotate (15° steps or free), delete, flip, plus undo/redo.
- Save and load the native JSON format.
- Live BOM panel.
- ✅ I can design an oval with one siding for Trix C on a 180 × 90 table in under 5 minutes, and get the parts list.

### Phase 3 — Output & polish
- Export SVG and PNG, print or PDF at 1:1 on tiles, and add dimension annotations.
- Layout templates (oval, oval + siding, figure-8, 2-track station).
- Validation panel (open ends, kinks, overlaps, clearance between parallel tracks).
- Keyboard-driven building (S/C/G/D, Tab, Backspace), and FR/EN/DE.
- macOS `.app` bundle, Linux AppImage, and a WASM web build.

### Phase 4 — More systems & XTrackCAD compatibility
- Bundle the main H0/N sectional systems (Märklin C/K/M, Roco geoLine, Fleischmann Profi, Piko A, Kato Unitrack…).
- `.xtc` import for `TURNOUT`/`STRAIGHT`/`CURVE`/`JOINT`/`LAYERS`/`ROOMSIZE`, tested on the 40+ example layouts XTrackCAD ships.
- Layers, notes and text, plus a background image (photo of the room) that can be scaled.

### Phase 5 — Advanced (XTrackCAD parity where it pays off)
- Flex track: hand-drawn curves, Cornu/easement transitions, parallel tracks, connecting two ends automatically.
- Elevations, gradients, a profile view and bridges; a 3D preview (wgpu).
- `.xtc` export, DXF export, and structures (buildings, platforms).
- Train run simulation along paths, and electrical blocks or isolation points (useful for Trix DC/DCC wiring).

## 9. Quality bar

- Geometry crates have ≥ 90% test coverage, and every bug fix comes with a regression test.
- Golden tests: parse every bundled `.xtp` without errors, and import every example `.xtc` without panics.
- Performance: 2,000 parts at 60 fps when panning; snap lookup < 1 ms.
- No `unwrap()` in non-test code paths that handle user files.

## 10. Out of scope (for now)

Train control (DCC/JMRI integration), hand-laid track templates (Templot territory),
photorealistic 3D, collaboration/cloud.

## 11. Open decisions

1. **License:** GPL-3.0-or-later (proposed, and needed if we bundle the `.xtp` files or port code) or GPL-2.0-or-later.
2. **GUI:** egui (proposed) or Tauri with a web canvas, if a more "app-like" look matters more than a single language.
3. **Native format:** JSON (proposed) or `.xtc` as the main format.
4. **Name** of the project.

## 12. Risks

| Risk | Mitigation |
|---|---|
| Scope creep toward full XTrackCAD parity | The phases are gated by the "Trix C oval" goal; Phase 5 is optional |
| Trix article numbers wrong in the 24→62 mapping | Check against the Trix catalogue and Märklin track-plan PDFs that list 62xxx parts |
| `.xtc` format quirks (versions 10–13, Latin-1 encoding, e.g. `30�` in old files) | Lenient parser, fixtures from real files, decode with encoding detection |
| egui looks "un-Mac-like" | Custom theme; the core is UI-agnostic, so swapping the UI is possible |
| Floating-point drift in long chains of parts | Compose poses in f64 and snap to the exact end pose on connection |

## 13. Where it stands (December 2026)

Every one of the 121 commands of XTrackCAD has its counterpart ([docs/parity.md](docs/parity.md), our own scoring), and the
interface is in English, French and German, the documentation in English and French. Several windows can be open, each with
its own unsaved work, sharing the preferences. Known limits:

- **German:** the translation has not been read by a German speaker yet.
- **Control buttons:** scripts for an outside program are kept in the file, not run.
- **Demonstrations:** the demo scripts of XTrackCAD itself are not played.
- **3D:** a building of the libraries is a block with a roof; its drawing shows on the plan only.
- **MCP server:** it answers in English, with the names of the pieces and a few messages in French, whatever the language of the interface.
- **`.xtc` export:** signals and the routes of control buttons have no place in the format; the application says what it left out.
