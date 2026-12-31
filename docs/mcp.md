# railplan for AI assistants (MCP server)

[Français](mcp.fr.md)

`railplan-mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server. It lets an AI assistant (Claude
Desktop, Claude Code…) draw a layout with the catalogues of railplan, check it, list the parts, prepare the shopping, and
open the result in railplan.

It speaks JSON-RPC on standard input and output (MCP `2025-06-18`) and keeps one layout in memory. It answers
in English, with the names of the pieces and a few messages in French; the assistant puts it all in your language.

## Building

```sh
cargo build --release -p railplan-mcp -p railplan
# → target/release/railplan-mcp and target/release/railplan
```

The server finds the catalogues as the application does: the `RAILPLAN_PARAMS` variable, then a `params/` folder beside
the program (or `../Resources/params`, `../share/railplan/params`), then `assets/params` of the repository. For
`open_in_railplan`, it looks for the application in `RAILPLAN_GUI`, beside itself, in the `PATH`, then (macOS) for the
"railplan" application.

## Registering it

### Claude Code

```sh
claude mcp add railplan -- /path/to/target/release/railplan-mcp
```

### Claude Desktop

In `claude_desktop_config.json` (macOS: `~/Library/Application Support/Claude/`, Linux: `~/.config/Claude/`):

```json
{
  "mcpServers": {
    "railplan": {
      "command": "/path/to/target/release/railplan-mcp",
      "env": { "RAILPLAN_PARAMS": "/path/to/railplan/assets/params" }
    }
  }
}
```

`env` is not needed when the catalogues are beside the program or in the original repository.

## Tools

| Tool | What it does |
| --- | --- |
| `list_catalogs`, `search_parts` | catalogues available, search for pieces |
| `new_layout`, `apply_template` | new layout (table size, catalogue), ready-made ovals (they replace the track, scenery stays) |
| `add_part`, `attach_part`, `extend` | lay pieces; `extend` lays a series such as `S S C C C C G:2 S` |
| `remove_parts`, `move_parts`, `rotate_parts`, `center_layout` | change |
| `get_layout`, `check_layout` | describe, check (closed circuit, joints, table, grades, tracks crossing on the same level) |
| `get_parts_list`, `shopping_list` | parts list, search links at the shops |
| `set_height`, `add_signal` | heights (grades), signals |
| `save_layout`, `open_layout`, `open_in_railplan` | `.json` files (and `.xtc` import), opening in railplan |

Units: millimetres, x to the right, y up, angles in degrees counter-clockwise. With C track, `S` is a 188.3 mm straight,
`C` an R1 30° curve (to the left; `C@1` to the right), `G`/`D` a left/right turnout (`G:2` to carry on along the
diverging track).

## Things to ask

- "Build me an oval with a siding on a 2 m × 1 m table."
- "Add a passing loop on the right and check that everything is joined."
- "Give me the parts list."
- "Find the cheapest and prepare the basket." The assistant gets search links, and is told to compare the total price with
  delivery, to prefer a single shop and to **never pay**: it stops at the basket and hands over to you.
- "Open the layout in railplan."
