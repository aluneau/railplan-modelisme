# User guide

[Français](guide.fr.md)

Names in **bold** are what you see on screen. On Linux and Windows, read `Ctrl` for `⌘`.

railplan speaks English, French and German. It starts in the language of your computer; **File → Preferences…** (`⌘,`) changes it.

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
- [Examples and demonstrations](#examples-and-demonstrations)
- [Printing and files](#printing-and-files)
- [Preferences](#preferences)
- [Reporting a problem](#reporting-a-problem)
- [Keyboard](#keyboard)

## A first layout in five minutes

1. **Templates ▾ → Oval + passing loop** lays an oval with a passing loop, centred on the table.
   A template replaces the track and what stands on it; scenery and layers stay.
2. In the right panel, set the size of your table under **Table**. Pieces that stick out are flagged under **Checks**.
3. Click **▶ Run**, then **+ Add a train** and a spot on the track. Move the slider: the train leaves.
4. Click a turnout to throw it.
5. Press `M` to see it all in 3D.
6. `⌘S` saves. The parts to buy are in the right panel of **✏ Build**.

Rather watch first? **? → Guided tour** builds a small layout before your eyes, and lets you take over at any step.

![Build mode](images/build.png)

## The window

Four modes share the same plan: **✏ Build** (track), **▲ Heights** (heights), **■ Scenery** (scenery and labels)
and **▶ Run** (trains). Tools are on the left, checks and settings on the right, and the line at the bottom
always says what a click will do.

Scroll to pan, pinch or `⌘` + scroll to zoom, `F` to see everything.

Your work is safe: closing or opening another file asks first, and unsaved work is set aside every 15 seconds, then
brought back at the next start.

## Laying track

**Pieces.** Choose a library at the top left, then click a piece: it attaches to the blue end. Click an orange end to
carry on from there. `Tab` flips the last piece, `⌫` removes it.

**Moving.** Drag a piece, and it snaps when an end comes close to another. `⇧` + drag selects several pieces.
Arrows nudge by 1 mm (10 mm with `⇧`). Right-click for everything else.
To turn, drag from just outside a corner of the selection, where the pointer becomes a curved arrow (`⇧`: steps of 15°).

**Flexible track** (`V`). Click an open end, then where the track should go. Click another open end to join both with a
smooth curve that tightens gradually, as on real railways. Its tightest radius is shown as you move, in red when too tight.

**Bending track.** Right-click flexible track → **Bend the curve**. Pull the two handles; where the track is joined to
another piece it stays in line with it. The tightest radius is shown all the time.

![Handles on flexible track](images/bend.png)

**Easing curves.** Select tracks in a row, right-click → **Ease the curves**: they become a single curve that tightens and
opens gradually. It takes a little more room, or a tighter middle: the tightest radius is shown. **Replace by plain curves**
does the opposite on flexible track, with arcs and straights that are easy to draw on wood.

**Hand-laid turnouts.** Right-click flexible track → **Lay a turnout here…**, then choose the side, the direction and
the angle (1:4 is short and sharp, 1:10 long and gentle). It works on curves too. `Enter` lays it.

![A turnout built into a curve](images/handlaid.png)

**Single curves.** **Single curve** lays a curve of any radius: by its centre, by its chord (both ends, then the bulge) or by
its tangent (start, direction, end). Hold `⇧` for round figures.

**Cutting a piece.** Right-click → **✂ Cut here**. Any piece with two ends can be cut, and a turnout on its branches. The
parts list keeps counting whole pieces, and uses the offcuts.

**Helix.** **Helix** lays a spiral ramp, and checks its grade and headroom.

**Turntables and traversers.** Choose the size and the number of tracks, then place it like any piece.

**Parallel track, straighten, align, mirror.** Right-click a piece. **Align with…** turns it parallel to the track, line or
table edge you click next. A catalogue piece is used for the parallel track when one fits.

**Edit menu.** Copy, paste (also into another window), duplicate, group, select everything joined to a piece,
bring a track to the active end, and the ruler (`J`) for distances and angles.

**Finding a piece.** `⌘F`, then its number, its article or its name. `Enter` selects the first one and shows it.

**Look.** Under **Look of the track**, in the panel of the selection: with or without sleepers, the width of the ballast,
the thickness of the rails.

**Changing scale.** **Edit → Change scale…** turns an H0 layout into N, for example, and resizes it to match.
Pieces from the catalogue do not exist at another size, so they become flexible track and hand-laid turnouts.

**Your own pieces.** **+ Create a piece…** makes a straight, curve, turnout, crossing, double slip or buffer stop
from a few sizes. It is kept in the **My pieces** library.

![Custom piece](images/designer.png)

## What the plan shows

**View**, at the top:

- the names of the pieces, with their length, or their numbers. Drag a name to move it; those that would cover another appear
  when you zoom in;
- sleepers, free ends, scenery, and track in tunnels (faded, normal or hidden);
- **Clearances**: the room a long coach needs in the curves. A red mark shows where two tracks are too close.
  Type the size of your own coach;
- the magnet that makes tracks snap together.

![Clearances and names](images/clearance.png)

## Table and frame

Under **Table**: rectangle, L, U, along the walls, or modules. **Change the table on the plan** lets you drag boards
and their corners. **Frame** adds a wooden frame, and the wood to cut joins the parts list.

## Heights, bridges and tunnels

In **▲ Heights**, click a joint and type the height of the rail. Between two fixed heights the grade is even.
Track is coloured by steepness, and places where one track passes over another are checked for clearance.
On a flat layout, **Checks** counts the tracks that cross on the same level without a crossing piece.
Click a track to see its profile.

To put track in a tunnel or on a bridge, right-click it in **✏ Build** → **The track runs…**

![Heights](images/heights.png)

## Scenery, labels and layers

**■ Scenery** has texts, dimensions, rectangles, polygons, circles and lines, with ready-made styles: building, platform,
road, water, grass, rock. They stand up in 3D. Lines can be solid, dashed or dotted, straight or curved (`C` for a
smooth curve, `A` for an arc), and areas can be drawn as an outline only. Texts can use any font of your computer.

An arc (`A`) is drawn from three points, by its centre, by its chord or by its tangent: choose under the tools.

Under **Shape**, a line can become a **Bézier** curve. Each point then has two handles, in orange: pull them to bend the line.

Click an item to show its points: drag one to move it, drag a small **+** to add one, click one and press `⌫` to remove
it. For a rectangle, choose **Change the corners** first.

To turn what is chosen, put the pointer just outside one of its corners: it becomes a curved arrow. Drag to turn, with `⇧` for
steps of 15°.

To work on lines already drawn: `X` cuts one, `R` trims the piece you click up to the lines that cross it, and `J` joins two.
**Parallel line** lays a copy beside, and **Rounding** rounds the corners.

`⇧` + click chooses several items, track included. `⌘G` groups them: a station then moves with its platforms and its track.

**Buildings from the shops** finds buildings of the XTrackCAD libraries, at
their real size and with their drawing (mostly American makes).

**Layers** can be hidden or locked: what is on them can then no longer be chosen or changed. **Background picture** puts a scanned plan under yours: click two points of
known distance to scale it.

![Scenery](images/scenery.png)

## Running trains

- **+ Add a train**, then click the track. **My stock** makes up a train from your own rolling stock
  (**File → Rolling stock…**).
- To leave cars on the track, choose the train and click **✂** between two of them. To pick them up again, drive up to
  them and click **Couple**.
- The arrow on a vehicle shows which way it faces: click it to turn it round. **Turn the train round** turns the whole train.
- Trains stop at buffers, at red signals and behind the train ahead.
- **Place / remove signals**: signals are automatic. Red, the block is occupied; yellow, the next signal is red.
  Click one to hold it at red. **Lights** or **Semaphores** chooses their look: the arm of a semaphore is level for
  stop, half raised for caution and upright for clear.
- **Layout control**, on the right: named blocks, detectors that count trains, and motor addresses.

![Semaphores](images/semaphores.png)

**Route buttons.** One click for a whole route:

1. **+ Place a button**, then click the plan beside the track.
2. Set the turnouts and signals the way you want, and click **Memorise**.
3. Click the button on the plan to switch the route on or off. Drag it to move it.

**Outside program** keeps commands for JMRI or the like. railplan saves them, in XTrackCAD files too, but does not run them.

## Electricity

Optional: leave it on **None** if you do not need it.

- **Analog:** a knob per circuit sets the speed and direction of every train on it.
- **DCC:** each train has its address, speed steps and functions. The packets really sent are shown.

Both show where to connect the wires and which joints to insulate, and detect short circuits such as a reversing loop.
**Wiring diagrams…** draws the wiring, live, and saves it as SVG.

![Electricity](images/electricity.png)

> The diagrams explain the principle. Follow the instructions of your own equipment, and never open a transformer.

## The 3D view

`M`, or **3D** at the bottom right. Drag to turn, `⇧` + drag to slide, scroll to zoom. Clicks select pieces, throw
turnouts and hold signals, as on the plan. Scenery hidden in the **View** menu is hidden here too. With trains running, the camera can follow one or ride in its cab.

![Cab view](images/cab.png)

## Buying the parts

**Order…** gives the quantities, a search link per piece, and room for prices: type each one once to get the total.
**Copy a request for an AI assistant** writes a request to paste into an assistant that can browse the web. It
asks for a comparison and a filled basket, and forbids paying.

**Track you already own.** Type it once in the **I have** column: only the rest is counted, priced and asked for. After
buying, **All bought** adds the missing pieces to your track. **File → My track…** shows all of it, adds pieces from the open
catalogue, and reads or writes a CSV file. It is the same stock for all your layouts: railplan does not set pieces aside for
one of them.

![The shopping list](images/order.png)

## Examples and demonstrations

**File → Examples…** shows 19 layouts that come with XTrackCAD. Click one to open it, run trains on it and change it.

![Examples](images/examples.png)

In the **?** menu:

- **Guided tour** builds a small layout step by step.
- **Record a demonstration** keeps your work as you do it. Type a caption before a step to explain it, then **Finish…**
  saves a `.railplan-demo` file.
- **Play a demonstration…** plays such a file. `Space` pauses, `←` and `→` go from step to step, `Esc` brings your own
  layout back. **Take over** carries on from the step on screen.

![Guided tour](images/tour.png)

## Printing and files

| | |
|---|---|
| `⌘P` | PDF at real size, on A4 up to A0 or on American sizes: an overview, then only the sheets that carry track, with alignment marks. Print at 100 % and check the 10 cm bar. |
| `⌘S` / `⌘O` | railplan files (`.json`) |
| `⌘O` on `.xtc` | opens an XTrackCAD layout: track, tunnels, bridges, heights, texts, areas, layers, buildings with their drawing, control buttons. |
| **File → New window** (`⇧⌘N`) | a second railplan beside the first, to compare two layouts or copy track from one to the other. Each window keeps its own unsaved work; preferences, rolling stock and track you own are shared. A layout open in two windows is pointed out: the last one saved replaces the other. |
| **File → Export** | PNG of the whole plan up to poster size (or of the 3D view), SVG at real size, DXF, `.xtc` (without signals and button routes, which that format cannot hold). Hidden layers stay out of the print, the SVG and the DXF. |
| **File → Go back to the saved version** | goes back to the last save; `⌘Z` brings your work back |
| **File → Update the pieces from their catalogues** | gives pieces and buildings the shapes of the libraries now installed |
| **File → Insert a layout…** | adds another layout beside yours |

## Preferences

`⌘,` or **File → Preferences…**:

- the language, centimetres or inches, and the size of the interface;
- the snap grid. **Grid**, at the bottom right of the plan, turns it on and off;
- how gradually flexible track goes into its curves: **None**, **Short**, **Normal** or **Long**;
- what a click does: choose a piece alone or add it, and whether a click beside everything deselects;
- which drawing tools stay in hand once something is drawn;
- the colours of the plan, for the light and the dark theme.

## Reporting a problem

**? → Report a problem…** prepares a short text about your version and your layout. Read it, copy or save it, and attach it
to an [issue on GitHub](https://github.com/aluneau/railplan-modelisme/issues). It holds no file names, prices or rolling
stock, and railplan sends nothing by itself.

## Keyboard

`H` shows them all in the application.

| Build | | Trains | |
|---|---|---|---|
| `S` / `C` | straight, curve | `Space` | start, pause |
| `G` / `D` | left, right turnout | `↑` / `↓` | speed |
| `Tab` | flip the last piece | `R` | change direction |
| `V` | flexible track | `M` | 2D / 3D |
| `J` | ruler | `F` | see everything |
| `⌘F` | find a piece | `⌘,` | preferences |
| `⌘C` / `⌘V` / `⌘D` | copy, paste, duplicate | `⌘Z` / `⇧⌘Z` | undo, redo |
