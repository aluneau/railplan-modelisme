# User guide

The application is in French: names in **bold** are what you see on screen. On Linux, read `Ctrl` for `⌘`.

- [A first layout in five minutes](#a-first-layout-in-five-minutes)
- [The window](#the-window)
- [Laying track](#laying-track)
- [What the plan shows](#what-the-plan-shows)
- [Table and frame](#table-and-frame)
- [Heights, bridges and tunnels](#heights-bridges-and-tunnels)
- [Scenery, labels and layers](#scenery-labels-and-layers)
- [Running trains](#running-trains)
- [Electricity](#electricity)
- [The 3D view](#the-3d-view)
- [Buying the parts](#buying-the-parts)
- [Printing and files](#printing-and-files)
- [Preferences](#preferences)
- [Keyboard](#keyboard)

## A first layout in five minutes

1. **Modèles ▾ → Ovale + voie d'évitement** lays an oval with a passing loop, centred on the table.
2. In the right panel, set the size of your table under **Table**. Pieces that stick out are flagged under **Vérification**.
3. Click **▶ Exploiter**, then **+ Ajouter un train** and a spot on the track. Move the slider: the train leaves.
4. Click a turnout to throw it.
5. Press `M` to see it all in 3D.
6. `⌘S` saves. The parts to buy are in the right panel of **✏ Construire**.

![Build mode](images/build.png)

## The window

Four modes share the same plan: **✏ Construire** (track), **▲ Altitudes** (heights), **■ Décor** (scenery and labels)
and **▶ Exploiter** (trains). Tools are on the left, checks and settings on the right, and the line at the bottom
always says what a click will do.

Scroll to pan, pinch or `⌘` + scroll to zoom, `F` to see everything.

Your work is safe: closing or opening another file asks first, and unsaved work is set aside every 15 seconds, then
brought back at the next start.

## Laying track

**Pieces.** Choose a library at the top left, then click a piece: it attaches to the blue end. Click an orange end to
carry on from there. `Tab` flips the last piece, `⌫` removes it.

**Moving.** Drag a piece, and it snaps when an end comes close to another. `⇧` + drag selects several pieces.
Arrows nudge by 1 mm (10 mm with `⇧`). Right-click for everything else.

**Flexible track** (`V`). Click an open end, then where the track should go. Click another open end to join both with a
smooth curve that tightens gradually, as on real railways. Its tightest radius is shown as you move, in red when too tight.

**Bending track.** Right-click flexible track → **Ajuster la courbe**. Pull the two handles; where the track is joined to
another piece it stays in line with it. The tightest radius is shown all the time.

![Handles on flexible track](images/bend.png)

**Hand-laid turnouts.** Right-click flexible track → **Poser un aiguillage ici…**, then choose the side, the direction and
the angle (1:4 is short and sharp, 1:10 long and gentle). It works on curves too. `Enter` lays it.

![A turnout built into a curve](images/handlaid.png)

**Single curves.** **Courbe libre** lays a curve of any radius: by its centre, by its chord (both ends, then the bulge) or by
its tangent (start, direction, end). Hold `⇧` for round figures.

**Cutting a piece.** Right-click → **✂ Couper ici**. Any piece with two ends can be cut, and a turnout on its branches. The
parts list keeps counting whole pieces, and uses the offcuts.

**Helix.** **Hélicoïde** lays a spiral ramp, and checks its grade and headroom.

**Turntables and traversers.** Choose the size and the number of tracks, then place it like any piece.

**Parallel track, straighten, align, mirror.** Right-click a piece. **Aligner sur…** turns it parallel to the track, line or
table edge you click next. A catalogue piece is used for the parallel track when one fits.

**Édition menu.** Copy, paste (also into another window), duplicate, group, select everything joined to a piece,
bring a track to the active end, and the ruler (`J`) for distances and angles.

**Look.** Under **Apparence de la voie**, in the panel of the selection: with or without sleepers, the width of the ballast,
the thickness of the rails.

**Changing scale.** **Édition → Changer d'échelle…** turns an H0 layout into N, for example, and resizes it to match.
Pieces from the catalogue do not exist at another size, so they become flexible track and hand-laid turnouts.

**Your own pieces.** **+ Créer une pièce…** makes a straight, curve, turnout, crossing, double slip or buffer stop
from a few sizes. It is kept in the **Mes pièces** library.

![Custom piece](images/designer.png)

## What the plan shows

**Affichage**, at the top:

- the names of the pieces, with their length if you like. Drag a name to move it; those that would cover another appear
  when you zoom in;
- sleepers, free ends, scenery, and track in tunnels (faded, normal or hidden);
- **Gabarit des véhicules**: the room a long coach needs in the curves. A red mark shows where two tracks are too close.
  Type the size of your own coach;
- the magnet that makes tracks snap together.

![Clearances and names](images/clearance.png)

## Table and frame

Under **Table**: rectangle, L, U, along the walls, or modules. **Modifier la table sur le plan** lets you drag boards
and their corners. **Cadre** adds a wooden frame, and the wood to cut joins the parts list.

## Heights, bridges and tunnels

In **▲ Altitudes**, click a joint and type the height of the rail. Between two fixed heights the grade is even.
Track is coloured by steepness, and places where one track passes over another are checked for clearance.
Click a track to see its profile.

To put track in a tunnel or on a bridge, right-click it in **✏ Construire** → **La voie passe…**

![Heights](images/heights.png)

## Scenery, labels and layers

**■ Décor** has texts, dimensions, rectangles, polygons, circles and lines, with ready-made styles: building, platform,
road, water, grass, rock. They stand up in 3D. Lines can be solid, dashed or dotted, straight or curved (`C` for a
smooth curve, `A` for an arc), and areas can be drawn as an outline only. Texts have three typefaces and bold.

Click an item to show its points: drag one to move it, drag a small **+** to add one, click one and press `⌫` to remove
it. For a rectangle, choose **Modifier les sommets** first.

To work on lines already drawn: `X` cuts one, `R` trims the piece you click up to the lines that cross it, and `J` joins two.
**Trait parallèle** lays a copy beside, and **Arrondi** rounds the corners.

`⇧` + click chooses several items, track included. `⌘G` groups them: a station then moves with its platforms and its track.

**Bâtiments du commerce** finds buildings of the XTrackCAD libraries, at
their real size (mostly American makes).

**Calques** (layers) can be hidden or locked. **Image de fond** puts a scanned plan under yours: click two points of
known distance to scale it.

![Scenery](images/scenery.png)

## Running trains

- **+ Ajouter un train**, then click the track. **Mon matériel** makes up a train from your own rolling stock
  (**Fichier → Matériel roulant…**).
- To leave cars on the track, choose the train and click **✂** between two of them. To pick them up again, drive up to
  them and click **Atteler**.
- The arrow on a vehicle shows which way it faces: click it to turn it round. **Retourner le train** turns the whole train.
- Trains stop at buffers, at red signals and behind the train ahead.
- **Poser / retirer des signaux**: signals are automatic. Red, the block is occupied; yellow, the next signal is red.
  Click one to hold it at red.
- **Commande du réseau**, on the right: named blocks, detectors that count trains, and motor addresses.

## Electricity

Optional: leave it on **Sans** if you do not need it.

- **Analogique:** a knob per circuit sets the speed and direction of every train on it.
- **DCC:** each train has its address, speed steps and functions. The packets really sent are shown.

Both show where to connect the wires and which joints to insulate, and detect short circuits such as a reversing loop.
**Schémas de câblage…** draws the wiring, live, and saves it as SVG.

![Electricity](images/electricity.png)

> The diagrams explain the principle. Follow the instructions of your own equipment, and never open a transformer.

## The 3D view

`M`, or **3D** at the bottom right. Drag to turn, `⇧` + drag to slide, scroll to zoom. Clicks select pieces, throw
turnouts and hold signals, as on the plan. With trains running, the camera can follow one or ride in its cab.

![Cab view](images/cab.png)

## Buying the parts

**Commander…** gives the quantities, a search link per piece, and room for prices: type each one once to get the total.
**Copier une demande pour un assistant IA** writes a request to paste into an assistant that can browse the web. It
asks for a comparison and a filled basket, and forbids paying.

## Printing and files

| | |
|---|---|
| `⌘P` | PDF at real size, on A4 up to A0 or on American sizes: an overview, then only the sheets that carry track, with alignment marks. Print at 100 % and check the 10 cm bar. |
| `⌘S` / `⌘O` | railplan files (`.json`) |
| `⌘O` on `.xtc` | opens an XTrackCAD layout: track, tunnels, bridges, heights, texts, zones, layers. Detailed buildings become plain blocks. |
| **Fichier → Exporter** | PNG of the whole plan up to poster size (or of the 3D view), SVG at real size, DXF, `.xtc` |
| **Fichier → Revenir à la version enregistrée** | goes back to the last save; `⌘Z` brings your work back |
| **Fichier → Mettre les pièces à jour des catalogues** | gives the pieces the shapes of the libraries now installed |
| **Fichier → Insérer un réseau…** | adds another layout beside yours |

## Preferences

`⌘,` or **Édition → Préférences…**: centimetres or inches, the size of the interface, and the snap grid. **Grille**, at the
bottom right of the plan, turns the grid on and off.

## Keyboard

`H` shows them all in the application.

| Build | | Trains | |
|---|---|---|---|
| `S` / `C` | straight, curve | `Space` | start, pause |
| `G` / `D` | left, right turnout | `↑` / `↓` | speed |
| `Tab` | flip the last piece | `R` | change direction |
| `V` | flexible track | `M` | 2D / 3D |
| `J` | ruler | `F` | see everything |
| `⌘C` / `⌘V` / `⌘D` | copy, paste, duplicate | `⌘Z` / `⇧⌘Z` | undo, redo |
