# railplan

A friendly model-railway track planner for macOS and Linux, written in Rust.
[How it compares with XTrackCAD, command by command](docs/parity.md).
It reads the track libraries of [XTrackCAD](https://sourceforge.net/projects/xtrkcad-fork/)
(337 files, 5,000+ parts) and ships a Trix C-Track (H0) library.

## Run

```sh
cargo run --release -p railplan
```

## Use

- Pick a template (oval, oval + siding, oval + passing loop), or click a part in the catalogue.
- Parts chain onto the **blue** active end. Keys: `S` straight, `C` curve, `G`/`D` left/right
  turnout, `Tab` flip the last part, `⌫` remove it. Click any **orange** end to continue from there.
- Drag a part to move it: it snaps onto nearby ends. Red rings show imperfect joints.
- The right panel checks the circuit and lists the parts to buy. `⌘E` exports a 1:1 SVG plan.
- `⌘P` prints the layout at real size: a PDF with an overview page and only the A4 sheets that
  carry track (1 cm overlap, alignment crosses, a tick at every joint, a 10 cm bar to check the scale).
  Print at 100 %.
- **▶ Exploiter** switches to operating mode: add trains (click on the track), set their speed in
  scale km/h, throw turnouts by clicking them, place automatic block signals on joints (red: block
  occupied, yellow: next signal red; click a signal to hold it at red). Space starts/pauses.
- **2D / 3D** (bottom right, or `M`): the layout as a scale model, with its table, heights, tunnels,
  bridges, buildings, signals and trains. Drag to turn, `⇧` + drag to slide, scroll to zoom; clicks
  select pieces, throw turnouts and hold signals as on the plan. With trains running, the camera can
  also follow one or ride in its cab.
- **▲ Altitudes**: click a joint to fix its rail height; heights in between are computed for an
  even grade. Track is coloured by grade, crossings are checked for clearance, and clicking a
  track shows its profile. Heights are printed on the PDF sheets.
- **■ Décor**: labels, dimension lines (snapping to track ends), buildings and zones with ready-made
  styles (building, platform, road, water, grass, rock), lines, layers (visible / locked, for track
  pieces too), and a background image scaled by clicking two points of known distance.
- **〰 Voie flexible** (V): draw flex track from an open end, or click another open end to join the two
  with a smooth curve; right-click a flex piece to cut it.
  Joins use transition curves (gradually tightening) when there is room.
- **Hélicoïde**: a spiral ramp from an open end, with its grade, rise and headroom checked as you type.
- Right-click a piece: **Voie parallèle** (uses the matching catalogue piece when there is one),
  **Redresser**, **Retourner (miroir)** (left and right turnouts are swapped), and
  **La voie passe…** au sol / en tunnel / sur un pont.
- **Créer une pièce…** (catalogue panel or Fichier menu): design your own straight, curve, turnout
  (left, right, Y, three-way, curved), crossing, double slip or buffer stop from a few sizes, with a
  live preview. Parts are kept in the **Mes pièces** catalogue, an XTrackCAD `.xtp` file in the
  railplan data directory (`RAILPLAN_DATA`, else e.g. `~/Library/Application Support/railplan` or
  `~/.local/share/railplan`); right-click one of them to edit or delete it.
- **Plaque tournante / Pont transbordeur**: set the size and tracks, place it like any piece; when
  operating, click a track to bring the bridge to it, with the locomotive on board.
- **Table** (right panel): rectangle, L, U, along the walls or modules; boards can be moved and resized
  on the plan, with optional wooden frames and the list of wood to cut.
- **Fichier → Matériel roulant…**: your locomotives, coaches and wagons (CSV import and export), to make
  up trains in operating mode.
- **Commande du réseau** (operating mode): named blocks with live occupancy, sensors that count trains,
  and turnout motor addresses.
- **Édition** menu: cut, copy, paste (also between two windows), duplicate, group, select everything joined
  to a piece, stranded pieces or the active layer, bring a track to the active end, and a ruler (`J`) for
  distances and angles. Arrows nudge the selection by 1 mm (`⇧`: 10 mm).
- **Fichier**: insert another layout beside yours, keep project notes, save the current view (2D or 3D) as PNG.
- **Commander…**: type unit prices once to get the total. **Décor** also places the buildings of the XTrackCAD
  libraries at their real size (mostly American makes).
- **Your work is kept**: closing, *Nouveau* and *Ouvrir* ask before losing changes, and unsaved work is set
  aside every 15 s and reopened at the next start (⌘Q, crash, power cut).
- **Électricité** (operating mode, optional): simulate the supply of the track. *Analogique*: a knob per
  circuit sets voltage and direction for every train on it, as NEM 631 defines it. *DCC*: addresses, speed
  steps and functions, with the packets actually sent (RCN-211 to 213). Both show where to connect wires and
  which joints to insulate, detect short circuits (reversing loops, opposite polarities) and draw the wiring
  of the supply, each turnout and each signal, live, with SVG export.
- **Fichier → Commander les pièces…**: search links per article and a ready-made request for an AI
  assistant to compare shops and fill a basket (it stops before payment).
- `⌘O` opens railplan layouts (`.json`) and imports XTrackCAD layouts (`.xtc`): library parts,
  flex track, Cornu/Bézier track; easements are approximated; texts, dimensions, zones
  and lines come along with their layers. Structures become rectangles of the same size and name;
  tunnels, bridges and fixed heights are kept both ways.
- Every export (PDF, SVG, DXF, `.xtc`) includes the annotations.

## Develop

```sh
cargo test --workspace                     # 219 tests, including headless UI tests
RAILPLAN_SCREENS=/tmp/shots cargo test -p railplan   # + screenshots
cargo run -p catalog --bin railplan-cli -- list "assets/params/HO-Trix C-Track.xtp"
```

See [PLAN.md](PLAN.md) for the roadmap.

## License

GPL-3.0-or-later. Track libraries in `assets/params` come from XTrackCAD (GPL-2.0-or-later,
see `assets/params/COPYING-XTrackCAD`).

## Designing with an AI assistant (MCP)

`railplan-mcp` is an MCP server: an assistant such as Claude can search the catalogues, lay track
(`extend` with `S S C C G:2 …`), check the plan, list the parts, prepare a shopping list and open the
result in railplan.

```sh
cargo build --release -p railplan-mcp -p railplan
claude mcp add railplan -- "$PWD/target/release/railplan-mcp"
```

Details, the tool list and the Claude Desktop setup are in [docs/mcp.md](docs/mcp.md).
