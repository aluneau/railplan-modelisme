# railplan compared with XTrackCAD

Every command of the menus, tool bars and context menus of XTrackCAD 5.3.0, taken from its source.
Near-identical variants (the four circle tools, the fixed rotation steps, the zoom levels) count as one line, and
debugging commands are left out. How well each one is covered is our own judgement.

**121 commands: 70 covered, 20 partly, 31 missing.
58% fully covered, 66% when a partly covered one counts for half.**

| Area | Commands | Covered | Partly | Missing | Score |
|---|---|---|---|---|---|
| Add track | 14 | 6 | 4 | 4 | 57% |
| Change track | 21 | 13 | 3 | 5 | 69% |
| Edit and groups | 18 | 14 | 3 | 1 | 86% |
| Draw | 19 | 7 | 3 | 9 | 45% |
| View | 8 | 5 | 2 | 1 | 75% |
| File | 13 | 10 | 2 | 1 | 85% |
| Manage | 7 | 6 | 0 | 1 | 86% |
| Trains and control | 11 | 7 | 0 | 4 | 64% |
| Options and help | 10 | 2 | 3 | 5 | 35% |

Not counted, because XTrackCAD does not have them: the 3D view, the electrical simulation (analog and DCC) with its
wiring diagrams, automatic signals, draft recovery, shopping links, and the MCP server for AI assistants.

## Add track

| XTrackCAD | railplan | Note |
|---|---|---|
| Straight track | yes | catalogue pieces, or flex drawn from an end |
| Curve from end-point | yes | flex tool |
| Curve from tangent | partly | flex tool only |
| Curve from center | partly | parallel track or flex, not from a center |
| Curve from chord | partly | flex tool only |
| Bezier curve | no | flex joins cover most uses |
| Cornu curve | yes | flex joins with transitions |
| Convert to Cornu | no |  |
| Convert from Cornu | no |  |
| Helix | yes |  |
| Fixed track / turnouts | yes | catalogue with search |
| Hand-laid turnout | no | a custom part can be designed |
| Custom turntable | yes | also traversers |
| Structure | partly | name and footprint, not the detailed drawing |

## Change track

| XTrackCAD | railplan | Note |
|---|---|---|
| Select | yes |  |
| Modify | partly | flex: cut, join, redraw; no direct pulling of an end |
| Move | yes |  |
| Rotate, typed angle, align | partly | typed angle and straighten; no align to another object |
| Flip | yes |  |
| Join track | yes |  |
| Connect two tracks | yes |  |
| Split track | partly | flex only |
| Parallel track | yes |  |
| Elevation | yes |  |
| Profile | yes |  |
| Raise / lower elevations | yes |  |
| Clear elevations | yes |  |
| Recompute elevations | yes | always live |
| Change scale | no |  |
| Tunnel | yes |  |
| Bridge | yes |  |
| Ties / no ties | no |  |
| Roadbed | no |  |
| Track width on screen | no |  |
| Move description | no | descriptions are not printed on the plan |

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
| Move to front / back | partly | décor only |
| Group | partly | track only |
| Ungroup | partly | track only |
| Properties | yes | side panel |

## Draw

| XTrackCAD | railplan | Note |
|---|---|---|
| Line, polyline | yes |  |
| Dashed line styles | no |  |
| Curved lines (4 tools) | no |  |
| Bezier line | no |  |
| Circles (4 tools) | partly | one tool, filled |
| Boxes | partly | filled only |
| Polygons | partly | filled only |
| Edit polygon points, round corners | no | moved or redrawn whole |
| Dimension line | yes |  |
| Benchwork | yes |  |
| Table edge | yes |  |
| Text | yes |  |
| Fonts | no |  |
| Join lines | no |  |
| Parallel line | no |  |
| Split drawing | no |  |
| Trim drawing | no |  |
| Ruler | yes |  |
| Protractor | yes |  |

## View

| XTrackCAD | railplan | Note |
|---|---|---|
| Zoom | yes |  |
| Zoom extents | yes |  |
| Pan | yes |  |
| Map window | yes | overview |
| Snap grid | no | snaps to track ends |
| Show grid | partly | always shown |
| Magnetic snap | partly | always on |
| Background image | yes |  |

## File

| XTrackCAD | railplan | Note |
|---|---|---|
| New | yes |  |
| Open | yes |  |
| Save, save as | yes |  |
| Revert | no | undo, or open again |
| Import | yes | .xtc |
| Import module | yes |  |
| Export .xtc | yes | checked in XTrackCAD 5.3 |
| Export DXF | yes |  |
| Export SVG | yes |  |
| Export bitmap | partly | the current view, at screen resolution |
| Print at full size, setup | partly | A4 PDF; no other paper sizes |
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
| Update turnouts and structures | no |  |

## Trains and control

| XTrackCAD | railplan | Note |
|---|---|---|
| Run trains | yes |  |
| Change direction, stop | yes |  |
| Remove train | yes |  |
| Flip car, flip train | no |  |
| Uncouple, remove a car | no | trains are edited as a whole |
| Clearance lines | no |  |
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
| Display | no |  |
| Command and sticky options | no | not needed: tools stay on until Esc |
| Preferences (units…) | no | metric only |
| Layout settings | yes | table, clearance, steepest grade |
| Tips and help | yes | help by mode, hints in the status bar |
| Examples | partly | templates |
| Demos: record and play back | no |  |
| Collect problem info | no |  |
