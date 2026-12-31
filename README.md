<div align="center">

# railplan

**Design a model railway, see it in 3D, and run trains on it.**

A free track planner for macOS, Windows and Linux, written in Rust. A friendlier successor to XTrackCAD:
it reads the same 337 track libraries and the same files.

![Two trains on a mountain line that climbs over itself](docs/images/trains.gif)

**[Website and film](https://aluneau.github.io/railplan-modelisme/)** · [Download](https://github.com/aluneau/railplan-modelisme/releases/latest) · [Français](README.fr.md) · [User guide](docs/guide.md) · [AI assistants (MCP)](docs/mcp.md) · [Compared with XTrackCAD](docs/parity.md) · [Roadmap](PLAN.md)

</div>

> The application speaks English, French and German; its documentation and its pictures are in English and in French.

## Lay track as fast as you can click

Pieces chain onto each other. Click them in the catalogue or type `S` for a straight and `C` for a curve; railplan
says when the circuit is closed, and shows any joint that does not quite meet.

![An oval laid piece by piece](docs/images/building.gif)

## What it does

| | |
|---|---|
| ![Building](docs/images/build.png) | **Plan.** 5,000+ pieces from 337 libraries (Trix C, Märklin, Peco, Kato…), flexible track with real transition curves, helixes, turntables, traversers, hand-laid turnouts, your own custom pieces. |
| ![3D view](docs/images/3d.png) | **See it in 3D.** Tunnels, bridges, buildings, lights and shadows. Follow a train, or ride in its cab. |
| ![Heights](docs/images/heights.png) | **Climb.** Fix a few heights and the grades follow. Slopes that are too steep and bridges that are too low are flagged. |
| ![Electricity](docs/images/electricity.png) | **Run trains.** Automatic signals, blocks, track detectors, turnout motors, and buttons that set a whole route. If you want it, simulate the electricity too: analog or DCC, short circuits included. |
| ![Wiring diagram](docs/images/wiring.png) | **Wire it.** Live diagrams for the supply, every turnout and every signal. |
| ![Shopping list](docs/images/order.png) | **Buy it.** Parts list with prices and shop searches, less the track you already own, or let an AI assistant compare shops. It never pays: it stops at the basket. |

<p align="center"><img src="docs/images/cab.png" width="49%" alt="In the cab"> <img src="docs/images/dark.png" width="49%" alt="Dark theme"></p>

And also: 19 example layouts, a guided tour, demonstrations you record and play back, uncoupling cars, taking a layout to another scale, centimetres or inches, printing at real size on A4 sheets, wooden frames with their cutting list, layers, labels and dimensions,
SVG, DXF and PNG export, and XTrackCAD `.xtc` files both ways.

## Install

Download it from the [releases page](https://github.com/aluneau/railplan-modelisme/releases/latest):

- **Mac** (Apple silicon and Intel): `railplan-…-macos.zip`. Unpack it and move `railplan` to your Applications. It is not
  signed with an Apple account: the first time, macOS refuses to open it. Go to **System Settings → Privacy & Security**
  and click **Open Anyway**.
- **Windows** (64-bit): `railplan-…-windows.zip`. Unpack the whole folder, then open `railplan.exe` in it. It is not signed
  either: if Windows shows a warning, click **More info**, then **Run anyway**.
- **Linux** (64-bit Intel or AMD; Ubuntu 22.04, Debian 12 or newer): `railplan-…-linux-x86_64.tar.gz`. Unpack it and run
  `railplan/bin/railplan`, or `railplan/install.sh` to add it to your applications menu.

**From the source,** you need [Rust](https://rustup.rs) 1.95 or later.

```sh
git clone https://github.com/aluneau/railplan-modelisme.git
cd railplan-modelisme
cargo run --release -p railplan
```

- **macOS application:** `tools/bundle-macos.sh` makes `dist/railplan.app`.
- **Windows application:** `tools/bundle-windows.sh`, in Git Bash, makes the zip.
- **Linux:** building needs the usual desktop packages; on Debian or Ubuntu:
  `sudo apt install build-essential pkg-config libgtk-3-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev`.
  `tools/install-linux.sh` then installs it for you, with its icon and its entry in the applications menu.

Then follow the [five-minute tour](docs/guide.md#a-first-layout-in-five-minutes).

## Design with an AI assistant

`railplan-mcp` lets an assistant such as Claude search the catalogues, lay track, check the plan, list the parts and
open the result in railplan:

```sh
cargo build --release -p railplan-mcp -p railplan
claude mcp add railplan -- "$PWD/target/release/railplan-mcp"
```

> *“Build me an oval with a siding on a 2 m × 1 m table, and give me the parts list.”*

Tool list and Claude Desktop setup: [docs/mcp.md](docs/mcp.md).

## How complete is it?

XTrackCAD 5.3 has 121 commands, and railplan now has an answer to all of them. That is our own scoring: the
[comparison](docs/parity.md) lists every command, and says where railplan does it differently or stops short.

## Develop

```sh
cargo test --workspace        # model, geometry, and the interface driven by a simulated mouse
tools/pictures.sh             # take every picture of this page again (needs ffmpeg)
```

| Crate | |
|---|---|
| `geom` | points, poses, arcs |
| `catalog` | track libraries, custom pieces, turntables |
| `model` | the layout: joints, heights, trains, signals, electricity, `.xtc` and DXF files |
| `lang` | texts in the three languages |
| `app` | the application (egui) |
| `mcp` | the server for AI assistants |

Every push is tested on macOS, Linux and Windows, and built for them. Pushing a tag such as `v0.1.0`, equal to the version in `Cargo.toml`,
also publishes the application as a GitHub release.

## Licence

GPL-3.0-or-later, see [LICENSE](LICENSE). The track libraries in `assets/params`, the examples in
`assets/examples` and the sample layouts in `tests/fixtures` come from XTrackCAD, under the GPL version 2 or later. railplan is not affiliated with XTrackCAD, nor
with the manufacturers named here; their names belong to them.
