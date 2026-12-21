# railplan

A friendly model-railway track planner for macOS and Linux, written in Rust.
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
- **▲ Altitudes**: click a joint to fix its rail height; heights in between are computed for an
  even grade. Track is coloured by grade, crossings are checked for clearance, and clicking a
  track shows its profile. Heights are printed on the PDF sheets.
- **■ Décor**: labels, dimension lines (snapping to track ends), buildings and zones with ready-made
  styles (building, platform, road, water, grass, rock), lines, layers (visible / locked, for track
  pieces too), and a background image scaled by clicking two points of known distance.
- **〰 Voie flexible** (V): draw flex track from an open end, or click another open end to join the two
  with a smooth curve; right-click a flex piece to cut it.
- **Fichier → Commander les pièces…**: search links per article and a ready-made request for an AI
  assistant to compare shops and fill a basket (it stops before payment).
- `⌘O` opens railplan layouts (`.json`) and imports XTrackCAD layouts (`.xtc`): library parts,
  flex track, Cornu/Bézier track; easements are approximated. Turntables and scenery are skipped.

## Develop

```sh
cargo test --workspace                     # 40 tests, including headless UI tests
RAILPLAN_SCREENS=/tmp/shots cargo test -p railplan   # + screenshots
cargo run -p catalog --bin railplan-cli -- list "assets/params/HO-Trix C-Track.xtp"
```

See [PLAN.md](PLAN.md) for the roadmap.

## License

GPL-3.0-or-later. Track libraries in `assets/params` come from XTrackCAD (GPL-2.0-or-later,
see `assets/params/COPYING-XTrackCAD`).
