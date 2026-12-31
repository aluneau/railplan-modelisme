# railplan pour les assistants IA (serveur MCP)

[English](mcp.md)

`railplan-mcp` est un serveur [Model Context Protocol](https://modelcontextprotocol.io) :
il permet à un assistant IA (Claude Desktop, Claude Code…) de dessiner un réseau avec les
catalogues de railplan, de le vérifier, d'établir la liste des pièces et de préparer les achats,
puis d'ouvrir le résultat dans railplan.

Il communique en JSON-RPC sur l'entrée/sortie standard (protocole MCP `2025-06-18`) et garde un
seul réseau en mémoire. Il répond en anglais, avec les noms des pièces et quelques messages en français ; l'assistant
met le tout dans votre langue.

## Compilation

```sh
cargo build --release -p railplan-mcp -p railplan
# → target/release/railplan-mcp et target/release/railplan
```

Le serveur trouve les catalogues comme l'application : variable `RAILPLAN_PARAMS`, puis dossier
`params/` à côté de l'exécutable (ou `../Resources/params`, `../share/railplan/params`), puis
`assets/params` du dépôt. Pour `open_in_railplan`, il cherche l'application `railplan` dans
`RAILPLAN_GUI`, à côté de lui-même, dans le `PATH`, puis (macOS) l'application « railplan ».

## Enregistrement

### Claude Code

```sh
claude mcp add railplan -- /chemin/vers/target/release/railplan-mcp
```

### Claude Desktop

Dans `claude_desktop_config.json` (macOS : `~/Library/Application Support/Claude/`,
Linux : `~/.config/Claude/`) :

```json
{
  "mcpServers": {
    "railplan": {
      "command": "/chemin/vers/target/release/railplan-mcp",
      "env": { "RAILPLAN_PARAMS": "/chemin/vers/railplan/assets/params" }
    }
  }
}
```

`env` est facultatif quand les catalogues sont à côté de l'exécutable ou dans le dépôt
d'origine.

## Outils

| Outil | Rôle |
| --- | --- |
| `list_catalogs`, `search_parts` | catalogues disponibles, recherche de pièces |
| `new_layout`, `apply_template` | nouveau réseau (taille de table, catalogue), modèles d'ovales (ils remplacent la voie, le décor reste) |
| `add_part`, `attach_part`, `extend` | poser des pièces ; `extend` pose une suite comme `S S C C C C G:2 S` |
| `remove_parts`, `move_parts`, `rotate_parts`, `center_layout` | modifier |
| `get_layout`, `check_layout` | décrire, vérifier (circuit fermé, jonctions, table, pentes, voies qui se croisent au même niveau) |
| `get_parts_list`, `shopping_list` | liste des pièces, liens de recherche chez les vendeurs |
| `set_height`, `add_signal` | hauteurs (pentes), signaux |
| `save_layout`, `open_layout`, `open_in_railplan` | fichiers `.json` (et import `.xtc`), ouverture dans railplan |

Unités : millimètres, x vers la droite, y vers le haut, angles en degrés dans le sens
trigonométrique. Avec la voie C, `S` = droite 188,3 mm, `C` = courbe R1 30° (à gauche ;
`C@1` à droite), `G`/`D` = aiguillage gauche/droit (`G:2` pour continuer sur la voie déviée).

## Exemples de demandes

- « Construis-moi un ovale avec une voie de garage sur une table de 2 m × 1 m. »
- « Ajoute une voie d'évitement sur le côté droit et vérifie que tout est bien raccordé. »
- « Donne-moi la liste des pièces. »
- « Trouve le moins cher et prépare le panier. » — l'agent reçoit des liens de recherche et la
  consigne de comparer le prix total livraison comprise, de préférer une seule boutique et de
  **ne jamais payer** : il s'arrête au panier et vous rend la main.
- « Ouvre le réseau dans railplan. »
