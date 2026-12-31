# Guide d'utilisation

[English](guide.md)

Les noms en **gras** sont ceux que vous voyez à l'écran. Sous Linux et Windows, lisez `Ctrl` au lieu de `⌘` et `Maj` au lieu de `⇧`.

railplan parle français, anglais et allemand. Il démarre dans la langue de l'ordinateur ; **Fichier → Préférences…** (`⌘,`) en change.

- [Un premier réseau en cinq minutes](#un-premier-réseau-en-cinq-minutes)
- [La fenêtre](#la-fenêtre)
- [Poser la voie](#poser-la-voie)
- [Ce que montre le plan](#ce-que-montre-le-plan)
- [Table et cadre](#table-et-cadre)
- [Hauteurs, ponts et tunnels](#hauteurs-ponts-et-tunnels)
- [Décor, textes et calques](#décor-textes-et-calques)
- [Faire rouler les trains](#faire-rouler-les-trains)
- [Électricité](#électricité)
- [La vue 3D](#la-vue-3d)
- [Acheter les pièces](#acheter-les-pièces)
- [Exemples et démonstrations](#exemples-et-démonstrations)
- [Impression et fichiers](#impression-et-fichiers)
- [Préférences](#préférences)
- [Signaler un problème](#signaler-un-problème)
- [Clavier](#clavier)

## Un premier réseau en cinq minutes

1. **Modèles ▾ → Ovale + voie d'évitement** pose un ovale avec une voie d'évitement, centré sur la table.
   Un modèle remplace la voie et ce qui s'y trouve ; le décor et les calques restent.
2. Dans le panneau de droite, réglez la taille de votre table sous **Table**. Les pièces qui dépassent sont signalées sous
   **Vérification**.
3. Cliquez **▶ Exploiter**, puis **+ Ajouter un train** et un endroit de la voie. Bougez le curseur : le train part.
4. Cliquez un aiguillage pour le basculer.
5. Appuyez sur `M` pour tout voir en 3D.
6. `⌘S` enregistre. Les pièces à acheter sont dans le panneau de droite de **✏ Construire**.

Vous préférez regarder d'abord ? **? → Visite guidée** construit un petit réseau sous vos yeux, et vous laisse prendre la
suite à n'importe quelle étape.

![Le mode Construire](images/fr/build.png)

## La fenêtre

Quatre modes partagent le même plan : **✏ Construire** (la voie), **▲ Altitudes** (les hauteurs), **■ Décor** (décor et
textes) et **▶ Exploiter** (les trains). Les outils sont à gauche, les vérifications et les réglages à droite, et la ligne
du bas dit toujours ce que fera un clic.

Faites défiler pour vous déplacer, pincez ou utilisez `⌘` + défilement pour zoomer, `F` pour tout voir.

Votre travail est à l'abri : avant de fermer ou d'ouvrir un autre fichier, railplan demande s'il faut enregistrer. Ce qui
ne l'est pas est mis de côté toutes les 15 secondes, puis retrouvé au démarrage suivant.

## Poser la voie

**Les pièces.** Choisissez une bibliothèque en haut à gauche, puis cliquez une pièce : elle s'attache à l'extrémité bleue.
Cliquez une extrémité orange pour repartir de là. `Tab` retourne la dernière pièce, `⌫` la retire.

**Déplacer.** Glissez une pièce : elle s'aimante quand une extrémité approche d'une autre. `⇧` + glisser sélectionne
plusieurs pièces. Les flèches déplacent de 1 mm (10 mm avec `⇧`). Le clic droit donne tout le reste.
Pour pivoter, glissez depuis l'extérieur d'un coin de la sélection, là où le pointeur devient une flèche courbe (`⇧` : par 15°).

**La voie flexible** (`V`). Cliquez une extrémité libre, puis l'endroit où la voie doit aller. Cliquez une autre extrémité
libre pour relier les deux par une courbe qui se serre peu à peu, comme sur un vrai réseau. Son rayon le plus serré
s'affiche pendant que vous bougez, en rouge quand il l'est trop.

**Courber la voie.** Clic droit sur une voie flexible → **Ajuster la courbe**. Tirez les deux poignées ; là où la voie est
raccordée, elle reste dans l'alignement de sa voisine. Le rayon le plus serré reste affiché.

![Les poignées de la voie flexible](images/fr/bend.png)

**Adoucir des courbes.** Sélectionnez des voies qui se suivent, clic droit → **Adoucir les courbes** : elles deviennent une
seule courbe qui se serre et s'ouvre peu à peu. Il faut un peu plus de place, ou un milieu plus serré : le rayon le plus
serré est indiqué. **Remplacer par des courbes simples** fait l'inverse sur une voie flexible, avec des arcs et des droites
faciles à tracer sur du bois.

**Les aiguillages construits sur place.** Clic droit sur une voie flexible → **Poser un aiguillage ici…**, puis choisissez
le côté, le sens et l'angle (1:4 est court et serré, 1:10 long et doux). Cela marche aussi en courbe. `Entrée` le pose.

![Un aiguillage construit dans une courbe](images/fr/handlaid.png)

**Les courbes libres.** **Courbe libre** pose une courbe de n'importe quel rayon : par le centre, par la corde (les deux
bouts, puis le bombement) ou par la tangente (départ, direction, arrivée). Tenez `⇧` pour des valeurs rondes.

**Couper une pièce.** Clic droit → **✂ Couper ici**. Toute pièce à deux bouts se coupe, et un aiguillage sur ses branches.
La liste continue de compter des pièces entières, et utilise les chutes.

**L'hélicoïde.** **Hélicoïde** pose une rampe en spirale, et vérifie sa pente et sa hauteur libre.

**Plaques tournantes et ponts transbordeurs.** Choisissez la taille et le nombre de voies, puis posez-les comme une pièce.

**Voie parallèle, redresser, aligner, retourner.** Clic droit sur une pièce. **Aligner sur…** la met parallèle à la voie, au
trait ou au bord de table que vous cliquez ensuite. La voie parallèle utilise une pièce du catalogue quand il en existe une.

**Le menu Édition.** Copier, coller (aussi dans une autre fenêtre), dupliquer, grouper, sélectionner tout ce qui est joint à
une pièce, amener une voie à l'extrémité active, et la règle (`J`) pour les distances et les angles.

**Trouver une pièce.** `⌘F`, puis son numéro, sa référence ou son nom. `Entrée` choisit la première et la montre.

**L'apparence.** Sous **Apparence de la voie**, dans le panneau de la sélection : avec ou sans traverses, la largeur du
ballast, l'épaisseur des rails.

**Changer d'échelle.** **Édition → Changer d'échelle…** fait passer un réseau de H0 en N, par exemple, et le redimensionne.
Les pièces d'un catalogue n'existent pas à une autre taille : elles deviennent de la voie flexible et des aiguillages
construits sur place.

**Vos propres pièces.** **+ Créer une pièce…** fait une droite, une courbe, un aiguillage, un croisement, une traversée-jonction
double ou un heurtoir à partir de quelques cotes. Elle est gardée dans la bibliothèque **Mes pièces**.

![Une pièce sur mesure](images/fr/designer.png)

## Ce que montre le plan

**Affichage**, en haut :

- le nom des pièces, avec leur longueur, ou leur numéro. Glissez un nom pour le déplacer ; ceux qui en couvriraient un autre
  apparaissent quand vous zoomez ;
- les traverses, les extrémités libres, le décor, et la voie en tunnel (estompée, normale ou cachée) ;
- **Gabarit des véhicules** : la place que prend une longue voiture dans les courbes. Une marque rouge montre où deux voies
  sont trop proches. Vous pouvez taper la taille de votre propre voiture ;
- l'aimant qui raccorde les voies toutes seules.

![Gabarits et noms](images/fr/clearance.png)

## Table et cadre

Sous **Table** : rectangle, L, U, le long des murs, ou modules. **Modifier la table sur le plan** permet de tirer les
planches et leurs coins. **Cadre** ajoute un cadre en bois, et le bois à couper rejoint la liste des pièces.

## Hauteurs, ponts et tunnels

Dans **▲ Altitudes**, cliquez un raccord et tapez la hauteur du rail. Entre deux hauteurs fixées, la pente est régulière.
La voie est colorée selon la pente, et la hauteur libre est vérifiée là où une voie passe au-dessus d'une autre.
Sur un réseau plat, **Vérification** compte les voies qui se croisent au même niveau sans pièce de croisement.
Cliquez une voie pour voir son profil.

Pour mettre une voie en tunnel ou sur un pont, clic droit dans **✏ Construire** → **La voie passe…**

![Les hauteurs](images/fr/heights.png)

## Décor, textes et calques

**■ Décor** a des textes, des cotes, des rectangles, des polygones, des cercles et des traits, avec des styles tout prêts :
bâtiment, quai, route, eau, herbe, rocher. Ils prennent du relief en 3D. Les traits sont continus, en tirets ou en points,
droits ou courbes (`C` pour une courbe douce, `A` pour un arc), et une zone peut n'avoir que son contour. Les textes
utilisent toutes les polices de votre ordinateur.

Un arc (`A`) se trace par trois points, par son centre, par sa corde ou par sa tangente : le choix est sous les outils.

Sous **Forme**, un trait peut devenir une courbe de **Bézier**. Chaque point a alors deux poignées, en orange : tirez-les
pour courber le trait.

Cliquez un élément pour montrer ses points : glissez-en un pour le déplacer, un petit **+** pour en ajouter un, cliquez-en un
et appuyez sur `⌫` pour le retirer. Pour un rectangle, choisissez d'abord **Modifier les sommets**.

Pour faire pivoter ce qui est choisi, placez le pointeur juste à l'extérieur d'un coin : il devient une flèche courbe. Glissez
pour tourner, avec `⇧` par pas de 15°.

Pour travailler des traits déjà faits : `X` en coupe un, `R` enlève le bout cliqué jusqu'aux traits qui le croisent, et `J`
en joint deux. **Trait parallèle** pose une copie à côté, et **Arrondi** arrondit les coins.

`⇧` + clic choisit plusieurs éléments, voie comprise. `⌘G` les groupe : une gare se déplace alors avec ses quais et ses voies.

**Bâtiments du commerce** trouve les bâtiments des bibliothèques de XTrackCAD, à leur vraie taille et avec leur dessin
(surtout des marques américaines).

Les **Calques** se cachent ou se verrouillent : ce qui s'y trouve ne peut alors plus être choisi ni changé. **Image de fond** met un plan scanné sous le vôtre : cliquez deux points dont
vous connaissez la distance pour le mettre à l'échelle.

![Le décor](images/fr/scenery.png)

## Faire rouler les trains

- **+ Ajouter un train**, puis cliquez la voie. **Mon matériel** compose un train avec votre propre matériel
  (**Fichier → Matériel roulant…**).
- Pour laisser des voitures sur la voie, choisissez le train et cliquez **✂** entre deux d'entre elles. Pour les reprendre,
  approchez-vous et cliquez **Atteler**.
- La flèche d'un véhicule montre son sens : cliquez-la pour le retourner. **Retourner le train** retourne le train entier.
- Les trains s'arrêtent aux heurtoirs, aux signaux rouges et derrière le train qui les précède.
- **Poser / retirer des signaux** : les signaux sont automatiques. Rouge, le canton est occupé ; jaune, le signal suivant est
  rouge. Cliquez-en un pour le garder au rouge. **Lumineux** ou **Sémaphores** choisit leur aspect : le bras d'un
  sémaphore est horizontal pour l'arrêt, levé à moitié pour la prudence et dressé quand la voie est libre.
- **Commande du réseau**, à droite : cantons nommés, détecteurs qui comptent les trains, adresses des moteurs.

![Les sémaphores](images/fr/semaphores.png)

**Les boutons d'itinéraire.** Un seul clic pour tout un itinéraire :

1. **+ Poser un bouton**, puis cliquez le plan à côté de la voie.
2. Réglez les aiguillages et les signaux comme il faut, puis cliquez **Mémoriser**.
3. Cliquez le bouton sur le plan pour allumer ou éteindre l'itinéraire. Glissez-le pour le déplacer.

**Programme extérieur** garde des commandes pour JMRI ou un autre programme. railplan les enregistre, aussi dans les fichiers
XTrackCAD, mais ne les exécute pas.

## Électricité

Facultatif : laissez **Sans** si vous n'en avez pas besoin.

- **Analogique** : un bouton par circuit règle la vitesse et le sens de tous les trains qui s'y trouvent.
- **DCC** : chaque train a son adresse, ses crans de vitesse et ses fonctions. Les paquets réellement envoyés sont affichés.

Les deux montrent où brancher les fils et quels raccords isoler, et détectent les courts-circuits, comme dans une boucle de
retournement. **Schémas de câblage…** dessine le câblage, en direct, et l'enregistre en SVG.

![L'électricité](images/fr/electricity.png)

> Les schémas expliquent le principe. Suivez la notice de votre matériel, et n'ouvrez jamais un transformateur.

## La vue 3D

`M`, ou **3D** en bas à droite. Glissez pour tourner, `⇧` + glisser pour vous décaler, faites défiler pour zoomer. Les clics
sélectionnent les pièces, basculent les aiguillages et ferment les signaux, comme sur le plan. Le décor caché dans le menu **Affichage** l'est ici aussi. Quand des trains roulent, la
caméra peut en suivre un ou monter dans sa cabine.

![Vue de la cabine](images/fr/cab.png)

## Acheter les pièces

**Commander…** donne les quantités, un lien de recherche par pièce, et de la place pour les prix : tapez chacun une fois pour
avoir le total. **Copier une demande pour un assistant IA** écrit une demande à coller dans un assistant qui sait naviguer sur
le web. Elle réclame une comparaison et un panier rempli, et interdit de payer.

**Les voies que vous avez déjà.** Tapez-les une fois dans la colonne **J'ai** : seul le reste est compté, chiffré et demandé.
Après l'achat, **Tout est acheté** ajoute à vos voies ce qui manquait. **Fichier → Mes voies…** les montre toutes, en ajoute
depuis le catalogue ouvert, et lit ou écrit un fichier CSV. C'est le même stock pour tous vos réseaux : railplan ne réserve
pas de pièces pour l'un d'eux.

![La liste d'achat](images/fr/order.png)

## Exemples et démonstrations

**Fichier → Exemples…** montre 19 réseaux fournis avec XTrackCAD. Cliquez-en un pour l'ouvrir, y faire rouler des trains et le
modifier.

![Les exemples](images/fr/examples.png)

Dans le menu **?** :

- **Visite guidée** construit un petit réseau étape par étape.
- **Enregistrer une démonstration** garde votre travail à mesure que vous le faites. Tapez une légende avant une étape pour
  l'expliquer, puis **Terminer…** enregistre un fichier `.railplan-demo`.
- **Lire une démonstration…** joue un tel fichier. `Espace` met en pause, `←` et `→` passent d'une étape à l'autre, `Échap`
  rend votre propre réseau. **Reprendre d'ici** vous laisse continuer à partir de l'étape affichée.

![La visite guidée](images/fr/tour.png)

## Impression et fichiers

| | |
|---|---|
| `⌘P` | PDF à taille réelle, de l'A4 à l'A0 ou aux formats américains : une vue d'ensemble, puis seulement les feuilles qui portent de la voie, avec des repères. Imprimez à 100 % et vérifiez la barre de 10 cm. |
| `⌘S` / `⌘O` | fichiers railplan (`.json`) |
| `⌘O` sur un `.xtc` | ouvre un réseau XTrackCAD : voie, tunnels, ponts, hauteurs, textes, zones, calques, bâtiments avec leur dessin, boutons de commande. |
| **Fichier → Nouvelle fenêtre** (`⇧⌘N`) | un second railplan à côté du premier, pour comparer deux réseaux ou copier de la voie de l'un à l'autre. Chaque fenêtre garde son propre travail non enregistré ; les préférences, le matériel roulant et vos voies sont communs. Un réseau ouvert dans deux fenêtres est signalé : le dernier enregistrement remplace l'autre. |
| **Fichier → Exporter** | PNG du plan entier jusqu'à la taille d'une affiche (ou de la vue 3D), SVG à taille réelle, DXF, `.xtc` (sans les signaux ni les itinéraires des boutons, que ce format ne connaît pas). Les calques cachés ne sont ni imprimés, ni dans le SVG, ni dans le DXF. |
| **Fichier → Revenir à la version enregistrée** | revient au dernier enregistrement ; `⌘Z` rend votre travail |
| **Fichier → Mettre les pièces à jour des catalogues** | donne aux pièces et aux bâtiments la forme des bibliothèques installées |
| **Fichier → Insérer un réseau…** | ajoute un autre réseau à côté du vôtre |

## Préférences

`⌘,` ou **Fichier → Préférences…** :

- la langue, centimètres ou pouces, et la taille de l'interface ;
- la grille d'accrochage. **Grille**, en bas à droite du plan, l'active ou non ;
- la façon dont la voie flexible entre en courbe : **Sans**, **Courtes**, **Normales** ou **Longues** ;
- ce que fait un clic : choisir une pièce seule ou l'ajouter, et si un clic dans le vide désélectionne ;
- les outils de dessin qui restent en main une fois l'élément dessiné ;
- les couleurs du plan, pour le thème clair et le thème sombre.

## Signaler un problème

**? → Signaler un problème…** prépare un court texte sur votre version et votre réseau. Relisez-le, copiez-le ou
enregistrez-le, et joignez-le à un [ticket sur GitHub](https://github.com/aluneau/railplan-modelisme/issues). Il ne contient
ni nom de fichier, ni prix, ni matériel roulant, et railplan n'envoie rien de lui-même.

## Clavier

`H` les montre tous dans l'application.

| Construire | | Trains | |
|---|---|---|---|
| `S` / `C` | droite, courbe | `Espace` | démarrer, pause |
| `G` / `D` | aiguillage gauche, droit | `↑` / `↓` | vitesse |
| `Tab` | retourner la dernière pièce | `R` | changer de sens |
| `V` | voie flexible | `M` | 2D / 3D |
| `J` | règle | `F` | tout voir |
| `⌘F` | trouver une pièce | `⌘,` | préférences |
| `⌘C` / `⌘V` / `⌘D` | copier, coller, dupliquer | `⌘Z` / `⇧⌘Z` | annuler, rétablir |
