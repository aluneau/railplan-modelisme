# railplan compared with XTrackCAD

Every command of the menus, tool bars and context menus of XTrackCAD 5.3.0, taken from its source.
Near-identical variants (the four circle tools, the fixed rotation steps, the zoom levels) count as one line, and
debugging commands are left out. How well each one is covered is our own judgement.

**121 commands: 106 covered, 8 partly, 7 missing.
88% fully covered, 91% when a partly covered one counts for half.**

| Area | Commands | Covered | Partly | Missing | Score |
|---|---|---|---|---|---|
| Add track | 14 | 11 | 1 | 2 | 82% |
| Change track | 21 | 21 | 0 | 0 | 100% |
| Edit and groups | 18 | 17 | 0 | 1 | 94% |
| Draw | 19 | 16 | 3 | 0 | 92% |
| View | 8 | 8 | 0 | 0 | 100% |
| File | 13 | 13 | 0 | 0 | 100% |
| Manage | 7 | 6 | 1 | 0 | 93% |
| Trains and control | 11 | 10 | 0 | 1 | 91% |
| Options and help | 10 | 4 | 3 | 3 | 55% |

Not counted, because XTrackCAD does not have them: the 3D view, the electrical simulation (analog and DCC) with its
wiring diagrams, automatic signals, draft recovery, shopping links, and the MCP server for AI assistants.

## Add track

| XTrackCAD | railplan | Note |
|---|---|---|
| Straight track | yes | catalogue pieces, or flex drawn from an end |
| Curve from end-point | yes | flex tool |
| Curve from tangent | yes | start, direction, end; or from a free end |
| Curve from center | yes | up to half a turn; radius shown, rounded with ⇧ |
| Curve from chord | yes | both ends, then the bulge |
| Bezier curve | yes | two handles on flexible track |
| Cornu curve | yes | flex joins with transitions |
| Convert to Cornu | no |  |
| Convert from Cornu | no |  |
| Helix | yes |  |
| Fixed track / turnouts | yes | catalogue with search |
| Hand-laid turnout | yes | built into flexible track, straight or curved |
| Custom turntable | yes | also traversers |
| Structure | partly | name and footprint, not the detailed drawing |

## Change track

| XTrackCAD | railplan | Note |
|---|---|---|
| Select | yes |  |
| Modify | yes | flex: handles, free ends pulled, cut, join |
| Move | yes |  |
| Rotate, typed angle, align | yes | to another track, a drawn line or a table edge |
| Flip | yes |  |
| Join track | yes |  |
| Connect two tracks | yes |  |
| Split track | yes | any piece with two ends, turnouts and crossings on their branches; the parts list counts whole pieces |
| Parallel track | yes |  |
| Elevation | yes |  |
| Profile | yes |  |
| Raise / lower elevations | yes |  |
| Clear elevations | yes |  |
| Recompute elevations | yes | always live |
| Change scale | yes | with or without resizing; the table too |
| Tunnel | yes |  |
| Bridge | yes |  |
| Ties / no ties | yes | on the plan and in 3D |
| Roadbed | yes | any width, or none |
| Track width on screen | yes | three thicknesses of rail |
| Move description | yes | names of the pieces, dragged where wanted |

## Edit and groups

| XTrackCAD | railplan | Note |
|---|---|---|
| Undo | yes |  |
| Redo | yes |  |
| Cut | yes |  |
| Copy | yes |  |
| Paste | yes |  |
| Clone | yes |  |
| Delete | yes |  |
| Select all | yes |  |
| Deselect all | yes | Esc |
| Invert selection | yes |  |
| Select stranded track | yes |  |
| Select by index | no | no use: parts have no visible number |
| Select current layer | yes |  |
| Move to current layer | yes |  |
| Move to front / back | yes |  |
| Group | yes | track and scenery together |
| Ungroup | yes |  |
| Properties | yes | side panel |

## Draw

| XTrackCAD | railplan | Note |
|---|---|---|
| Line, polyline | yes |  |
| Dashed line styles | yes | dashes, dots, dash-dot |
| Curved lines (4 tools) | partly | an arc through three points |
| Bezier line | partly | a smooth curve through the points, no handles |
| Circles (4 tools) | yes | one tool, filled or outline |
| Boxes | yes | filled or outline |
| Polygons | yes | filled or outline, straight or smooth |
| Edit polygon points, round corners | yes | points moved, added, removed; corners rounded by radius |
| Dimension line | yes |  |
| Benchwork | yes |  |
| Table edge | yes |  |
| Text | yes |  |
| Fonts | partly | three typefaces and bold, not every font of the system |
| Join lines | yes |  |
| Parallel line | yes | lines and areas |
| Split drawing | yes |  |
| Trim drawing | yes | up to the lines that cross it |
| Ruler | yes |  |
| Protractor | yes |  |

## View

| XTrackCAD | railplan | Note |
|---|---|---|
| Zoom | yes |  |
| Zoom extents | yes |  |
| Pan | yes |  |
| Map window | yes | overview |
| Snap grid | yes | adjustable step |
| Show grid | yes | with the snap grid |
| Magnetic snap | yes | on or off |
| Background image | yes |  |

## File

| XTrackCAD | railplan | Note |
|---|---|---|
| New | yes |  |
| Open | yes |  |
| Save, save as | yes |  |
| Revert | yes | and it can be undone |
| Import | yes | .xtc |
| Import module | yes |  |
| Export .xtc | yes | checked in XTrackCAD 5.3 |
| Export DXF | yes |  |
| Export SVG | yes |  |
| Export bitmap | yes | the plan up to 16,000 pixels wide; the 3D view at screen resolution |
| Print at full size, setup | yes | PDF on A4 to A0, Letter, Legal, Tabloid |
| Parameter files | yes |  |
| Notes | yes |  |

## Manage

| XTrackCAD | railplan | Note |
|---|---|---|
| Layers | yes |  |
| Parts list | yes |  |
| Price list | yes |  |
| Car inventory | yes |  |
| Custom parts | yes |  |
| Layout control elements | yes |  |
| Update turnouts and structures | partly | track pieces; buildings are plain blocks without a library |

## Trains and control

| XTrackCAD | railplan | Note |
|---|---|---|
| Run trains | yes |  |
| Change direction, stop | yes |  |
| Remove train | yes |  |
| Flip car, flip train | yes |  |
| Uncouple, remove a car | yes | cars stay on the track and can be coupled again |
| Clearance lines | yes | and where two tracks are too close |
| Blocks | yes |  |
| Switch motors | yes |  |
| Signals | yes | and automatic |
| Sensors | yes |  |
| Control objects | no |  |

## Options and help

| XTrackCAD | railplan | Note |
|---|---|---|
| Easements | partly | on or off |
| Colors | partly | light and dark themes |
| Display | yes | names, sleepers, free ends, scenery, tunnels, clearances |
| Command and sticky options | no | not needed: tools stay on until Esc |
| Preferences (units…) | yes | centimetres or inches, interface size |
| Layout settings | yes | table, clearance, steepest grade |
| Tips and help | yes | help by mode, hints in the status bar |
| Examples | partly | templates |
| Demos: record and play back | no |  |
| Collect problem info | no |  |
