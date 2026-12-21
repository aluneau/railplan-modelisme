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
