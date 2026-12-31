<div align="center">

# railplan

**Dessinez un réseau de trains miniatures, voyez-le en 3D et faites-y rouler vos trains.**

Un logiciel libre de tracé de voies pour macOS, Windows et Linux, écrit en Rust. Un successeur plus accueillant de XTrackCAD :
il lit les mêmes 337 bibliothèques de voies et les mêmes fichiers.

![Deux trains sur une ligne de montagne qui passe au-dessus d'elle-même](docs/images/trains.gif)

**[Site et film](https://aluneau.github.io/railplan-modelisme/fr/)** · [Télécharger](https://github.com/aluneau/railplan-modelisme/releases/latest) · [English](README.md) · [Guide d'utilisation](docs/guide.fr.md) · [Assistants IA (MCP)](docs/mcp.fr.md) · [Comparé à XTrackCAD](docs/parity.fr.md) · [Feuille de route (en anglais)](PLAN.md)

</div>

> L'application parle français, anglais et allemand ; sa documentation et ses images sont en français et en anglais.

## Posez la voie aussi vite que vous cliquez

Les pièces s'enchaînent toutes seules. Cliquez-les dans le catalogue, ou tapez `S` pour une droite et `C` pour une courbe ;
railplan dit quand le circuit est fermé, et montre tout raccord qui ne tombe pas juste.

![Un ovale posé pièce par pièce](docs/images/fr/building.gif)

## Ce qu'il fait

| | |
|---|---|
| ![Construire](docs/images/fr/build.png) | **Tracer.** Plus de 5 000 pièces de 337 bibliothèques (Trix C, Märklin, Peco, Kato…), de la voie flexible avec de vraies courbes de transition, des hélicoïdes, des plaques tournantes, des ponts transbordeurs, des aiguillages construits sur place, vos propres pièces. |
| ![Vue 3D](docs/images/fr/3d.png) | **Voir en 3D.** Tunnels, ponts, bâtiments, lumières et ombres. Suivez un train, ou montez dans sa cabine. |
| ![Hauteurs](docs/images/fr/heights.png) | **Grimper.** Fixez quelques hauteurs, les pentes suivent. Les rampes trop raides et les ponts trop bas sont signalés. |
| ![Électricité](docs/images/fr/electricity.png) | **Faire rouler.** Signaux automatiques, cantons, détecteurs, moteurs d'aiguillage, et des boutons qui règlent tout un itinéraire. Si vous le voulez, simulez aussi l'électricité : analogique ou DCC, courts-circuits compris. |
| ![Schéma de câblage](docs/images/fr/wiring.png) | **Câbler.** Des schémas en direct pour l'alimentation, chaque aiguillage et chaque signal. |
| ![Liste d'achat](docs/images/fr/order.png) | **Acheter.** La liste des pièces, moins celles que vous avez déjà, avec les prix et des recherches chez les vendeurs, ou un assistant IA qui compare les boutiques. Il ne paie jamais : il s'arrête au panier. |

<p align="center"><img src="docs/images/fr/cab.png" width="49%" alt="Dans la cabine"> <img src="docs/images/fr/dark.png" width="49%" alt="Thème sombre"></p>

Et aussi : 19 réseaux d'exemple, une visite guidée, des démonstrations à enregistrer et à rejouer, le dételage des voitures,
le passage d'un réseau à une autre échelle, centimètres ou pouces, l'impression à taille réelle sur des feuilles A4, des
cadres en bois avec leur liste de coupe, des calques, des textes et des cotes, l'export SVG, DXF et PNG, et les fichiers
`.xtc` de XTrackCAD dans les deux sens.

## Installer

Téléchargez-le depuis la [page des versions](https://github.com/aluneau/railplan-modelisme/releases/latest) :

- **Mac** (Apple silicon et Intel) : `railplan-…-macos.zip`. Ouvrez-le et mettez `railplan` dans vos Applications. Il n'est
  pas signé avec un compte Apple : la première fois, macOS refuse de l'ouvrir. Allez dans **Réglages Système →
  Confidentialité et sécurité** et cliquez **Ouvrir quand même**.
- **Windows** (64 bits) : `railplan-…-windows.zip`. Extrayez tout le dossier, puis ouvrez `railplan.exe`. Il n'est pas signé
  non plus : si Windows affiche un avertissement, cliquez **Informations complémentaires**, puis **Exécuter quand même**.
- **Linux** (64 bits Intel ou AMD ; Ubuntu 22.04, Debian 12 ou plus récent) : `railplan-…-linux-x86_64.tar.gz`.
  Extrayez-le et lancez `railplan/bin/railplan`, ou `railplan/install.sh` pour l'ajouter au menu des applications.

**Depuis les sources,** il faut [Rust](https://rustup.rs) 1.95 ou plus récent.

```sh
git clone https://github.com/aluneau/railplan-modelisme.git
cd railplan-modelisme
cargo run --release -p railplan
```

- **Application macOS :** `tools/bundle-macos.sh` fabrique `dist/railplan.app`.
- **Application Windows :** `tools/bundle-windows.sh`, dans Git Bash, fabrique le zip.
- **Linux :** la compilation demande les paquets habituels ; sur Debian ou Ubuntu :
  `sudo apt install build-essential pkg-config libgtk-3-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev`.
  `tools/install-linux.sh` l'installe ensuite pour vous, avec son icône et son entrée dans le menu des applications.

Suivez ensuite [le premier réseau en cinq minutes](docs/guide.fr.md#un-premier-réseau-en-cinq-minutes).

## Dessiner avec un assistant IA

`railplan-mcp` permet à un assistant comme Claude de chercher dans les catalogues, de poser la voie, de vérifier le plan,
d'établir la liste des pièces et d'ouvrir le résultat dans railplan :

```sh
cargo build --release -p railplan-mcp -p railplan
claude mcp add railplan -- "$PWD/target/release/railplan-mcp"
```

> *« Construis-moi un ovale avec une voie de garage sur une table de 2 m × 1 m, et donne-moi la liste des pièces. »*

La liste des outils et la configuration de Claude Desktop : [docs/mcp.fr.md](docs/mcp.fr.md).

## Est-il complet ?

XTrackCAD 5.3 a 121 commandes, et railplan a maintenant une réponse à chacune. C'est notre propre décompte : la
[comparaison](docs/parity.fr.md) les liste toutes, et dit où railplan fait autrement ou s'arrête plus tôt.

## Développer

```sh
cargo test --workspace        # le modèle, la géométrie, et l'interface pilotée par une souris simulée
tools/pictures.sh             # refaire toutes les images de cette page (demande ffmpeg)
```

| Crate | |
|---|---|
| `geom` | points, poses, arcs |
| `catalog` | bibliothèques de voies, pièces sur mesure, plaques tournantes |
| `model` | le réseau : raccords, hauteurs, trains, signaux, électricité, fichiers `.xtc` et DXF |
| `lang` | les textes dans les trois langues |
| `app` | l'application (egui) |
| `mcp` | le serveur pour assistants IA |

Chaque envoi est testé sur macOS, Linux et Windows, et compilé pour eux. Envoyer une étiquette comme `v0.1.0`, égale à
la version de `Cargo.toml`, publie aussi l'application sur GitHub.

## Licence

GPL-3.0-or-later, voir [LICENSE](LICENSE). Les bibliothèques de voies d'`assets/params`, les exemples d'`assets/examples` et
les réseaux de `tests/fixtures` viennent de XTrackCAD, sous licence GPL version 2 ou ultérieure. railplan n'est lié ni à
XTrackCAD, ni aux fabricants cités ici ; leurs noms leur appartiennent.
