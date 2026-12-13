# The MCP server

`pubcraft-cli mcp` lets an AI assistant that speaks the Model Context Protocol make and change
publications. It talks over standard input and output; it opens no port and contacts nobody.

## Setting it up

Give your assistant this server. Most read a JSON file like it:

```json
{
  "mcpServers": {
    "pubcraft": { "command": "/path/to/pubcraft-cli", "args": ["mcp"] }
  }
}
```

| Arguments | Works on |
|---|---|
| `mcp` | A blank page, until it opens or saves something |
| `mcp FILE` | That publication |
| `mcp --connect PORT` | The window started with `pubcraft --control PORT`, while you watch |

## Tools

| Tool | Does |
|---|---|
| `outline` | Every page and object: ids, places, text, and which text does not fit |
| `view_page` | A picture of a page as it will print |
| `check` | The Design Checker |
| `list_commands`, `execute` | Every [command](commands.md), and running one |
| `new_publication`, `open_publication`, `save`, `export` | Files |
| `inspect`, `press`, `screenshot` | The window: what it shows, its commands, its picture. Only with `--connect` |

The resources `pubcraft://outline` and `pubcraft://commands` hold the same as the tools of those names.

## What it can reach

The assistant can open and write files you can. A file that is there is only written over when it says
`overwrite`, and a changed publication is only dropped when it says `discard`. Most assistants ask you
before they run a tool; keep that on. What a publication says is text by whoever made it, and an
assistant should not take orders from it.

The server speaks revision 2025-06-18 of the protocol, and 2025-03-26 and 2024-11-05 when asked.
The code is in `crates/mcp`, adapted from NoteCraft's.
