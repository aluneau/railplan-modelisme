# railplan comparé à XTrackCAD

[English](parity.md)

Toutes les commandes des menus, barres d'outils et menus contextuels de XTrackCAD 5.3.0, relevées dans son code source.
Les variantes presque identiques (les quatre outils de cercle, les pas de rotation, les niveaux de zoom) comptent pour
une ligne, et les commandes de mise au point sont laissées de côté. Les commandes gardent leur nom anglais, celui de
XTrackCAD.

**121 commandes : 121 couvertes, 0 en partie, 0 absentes.**

C'est notre propre jugement : « couverte » veut dire que le travail peut être fait, pas qu'il se fait de la même façon.
Les remarques disent où railplan diffère ou s'arrête plus tôt.

| Domaine | Commandes | Couvertes | En partie | Absentes | Score |
|---|---|---|---|---|---|
| Poser la voie | 14 | 14 | 0 | 0 | 100 % |
| Modifier la voie | 21 | 21 | 0 | 0 | 100 % |
| Édition et groupes | 18 | 18 | 0 | 0 | 100 % |
| Dessin | 19 | 19 | 0 | 0 | 100 % |
| Affichage | 8 | 8 | 0 | 0 | 100 % |
| Fichier | 13 | 13 | 0 | 0 | 100 % |
| Gestion | 7 | 7 | 0 | 0 | 100 % |
| Trains et commande | 11 | 11 | 0 | 0 | 100 % |
| Options et aide | 10 | 10 | 0 | 0 | 100 % |

Non comptés, car XTrackCAD ne les a pas : la vue 3D, la simulation électrique (analogique et DCC) avec ses schémas de
câblage, les signaux automatiques, la récupération des brouillons, les liens d'achat et le serveur MCP pour assistants IA.

## Poser la voie

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Straight track | oui | pièces du catalogue, ou voie flexible depuis une extrémité |
| Curve from end-point | oui | outil de voie flexible |
| Curve from tangent | oui | départ, direction, arrivée ; ou depuis une extrémité libre |
| Curve from center | oui | jusqu'à un demi-tour ; rayon affiché, arrondi avec ⇧ |
| Curve from chord | oui | les deux bouts, puis le bombement |
| Bezier curve | oui | deux poignées sur la voie flexible |
| Cornu curve | oui | raccords flexibles avec transitions |
| Convert to Cornu | oui | des voies qui se suivent deviennent une seule courbe adoucie |
| Convert from Cornu | oui | la voie flexible devient des arcs et des droites |
| Helix | oui |  |
| Fixed track / turnouts | oui | catalogue avec recherche |
| Hand-laid turnout | oui | construit dans la voie flexible, droite ou courbe |
| Custom turntable | oui | ponts transbordeurs aussi |
| Structure | oui | avec le dessin de la bibliothèque |

## Modifier la voie

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Select | oui |  |
| Modify | oui | voie flexible : poignées, bouts tirés, couper, joindre |
| Move | oui |  |
| Rotate, typed angle, align | oui | sur une autre voie, un trait ou un bord de table |
| Flip | oui |  |
| Join track | oui |  |
| Connect two tracks | oui |  |
| Split track | oui | toute pièce à deux bouts, aiguillages et croisements sur leurs branches ; la liste compte des pièces entières |
| Parallel track | oui |  |
| Elevation | oui |  |
| Profile | oui |  |
| Raise / lower elevations | oui |  |
| Clear elevations | oui |  |
| Recompute elevations | oui | toujours à jour |
| Change scale | oui | avec ou sans redimensionner ; la table aussi |
| Tunnel | oui |  |
| Bridge | oui |  |
| Ties / no ties | oui | sur le plan et en 3D |
| Roadbed | oui | toute largeur, ou aucun |
| Track width on screen | oui | trois épaisseurs de rail |
| Move description | oui | noms des pièces, à glisser où l'on veut |

## Édition et groupes

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Undo | oui |  |
| Redo | oui |  |
| Cut | oui |  |
| Copy | oui |  |
| Paste | oui |  |
| Clone | oui |  |
| Delete | oui |  |
| Select all | oui |  |
| Deselect all | oui | Échap |
| Invert selection | oui |  |
| Select stranded track | oui |  |
| Select by index | oui | par numéro, référence ou nom ; les numéros peuvent s'afficher sur le plan |
| Select current layer | oui |  |
| Move to current layer | oui |  |
| Move to front / back | oui |  |
| Group | oui | voie et décor ensemble |
| Ungroup | oui |  |
| Properties | oui | panneau latéral |

## Dessin

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Line, polyline | oui |  |
| Dashed line styles | oui | tirets, points, tiret-point |
| Curved lines (4 tools) | oui | trois points, centre, corde ou tangente |
| Bezier line | oui | points et poignées ; tout trait peut le devenir |
| Circles (4 tools) | oui | un seul outil, plein ou contour |
| Boxes | oui | plein ou contour |
| Polygons | oui | plein ou contour, droit ou courbe |
| Edit polygon points, round corners | oui | points déplacés, ajoutés, retirés ; coins arrondis au rayon voulu |
| Dimension line | oui |  |
| Benchwork | oui |  |
| Table edge | oui |  |
| Text | oui |  |
| Fonts | oui | toutes les polices de l'ordinateur |
| Join lines | oui |  |
| Parallel line | oui | traits et zones |
| Split drawing | oui |  |
| Trim drawing | oui | jusqu'aux traits qui le croisent |
| Ruler | oui |  |
| Protractor | oui |  |

## Affichage

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Zoom | oui |  |
| Zoom extents | oui |  |
| Pan | oui |  |
| Map window | oui | vue d'ensemble |
| Snap grid | oui | pas réglable |
| Show grid | oui | avec la grille d'accrochage |
| Magnetic snap | oui | activé ou non |
| Background image | oui |  |

## Fichier

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| New | oui |  |
| Open | oui |  |
| Save, save as | oui |  |
| Revert | oui | et cela s'annule |
| Import | oui | .xtc |
| Import module | oui |  |
| Export .xtc | oui | vérifié dans XTrackCAD 5.3 ; sans les signaux ni les itinéraires des boutons |
| Export DXF | oui |  |
| Export SVG | oui |  |
| Export bitmap | oui | le plan jusqu'à 16 000 pixels de large ; la vue 3D à la résolution de l'écran |
| Print at full size, setup | oui | PDF en A4 à A0, Letter, Legal, Tabloid |
| Parameter files | oui |  |
| Notes | oui |  |

## Gestion

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Layers | oui |  |
| Parts list | oui |  |
| Price list | oui |  |
| Car inventory | oui |  |
| Custom parts | oui |  |
| Layout control elements | oui |  |
| Update turnouts and structures | oui | bâtiments compris |

## Trains et commande

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Run trains | oui |  |
| Change direction, stop | oui |  |
| Remove train | oui |  |
| Flip car, flip train | oui |  |
| Uncouple, remove a car | oui | les voitures restent sur la voie et se raccrochent |
| Clearance lines | oui | et là où deux voies sont trop proches |
| Blocks | oui |  |
| Switch motors | oui |  |
| Signals | oui | et automatiques |
| Sensors | oui |  |
| Control objects | oui | boutons d'itinéraire sur le plan ; les scripts pour un programme extérieur sont gardés, pas exécutés |

## Options et aide

| Dans XTrackCAD | railplan | Remarque |
|---|---|---|
| Easements | oui | sans, courtes, normales ou longues |
| Colors | oui | huit couleurs du plan, pour chaque thème |
| Display | oui | noms, traverses, extrémités libres, décor, tunnels, gabarits |
| Command and sticky options | oui | ce que fait un clic, et quels outils de dessin restent en main |
| Preferences (units…) | oui | centimètres ou pouces, taille de l'interface |
| Layout settings | oui | table, hauteur libre, pente maximale |
| Tips and help | oui | aide selon le mode, conseils dans la barre d'état |
| Examples | oui | 19 sur 46, avec leur image |
| Demos: record and play back | oui | avec légendes ; une visite guidée est fournie, les scripts de démonstration de XTrackCAD ne sont pas lus |
| Collect problem info | oui | un rapport que vous relisez avant de le partager |
