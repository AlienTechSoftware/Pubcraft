# The control channel

A running Pubcraft window can answer scripts, tests and assistants on this computer. It is off unless
asked for:

```bash
pubcraft --control 5000      # or 0 for any free port; the window prints which one it took
```

## Who may connect

The window listens on 127.0.0.1 only. Every connection has to give the key the window writes when it
starts, in a file only you can read:

| System | File |
|---|---|
| Linux | `~/.local/share/pubcraft/control-key.local-PORT` |
| macOS | `~/Library/Application Support/pubcraft/control-key.local-PORT` |
| Windows | `%LOCALAPPDATA%\pubcraft\control-key.local-PORT` |

The key is new each time, and the file goes when the window closes; after a crash it stays behind and is
of no use. Whoever has the key can open and write files as you can, so do not pass it on.

## Requests

One JSON object to a line, answered by one JSON object to a line.

```json
{"id": 1, "key": "…", "method": "engine.execute", "params": {"command": "page.add", "params": {"name": "Back"}}}
{"id": 1, "ok": true, "result": {"page": 2}}
```

A refusal is `{"id": 1, "ok": false, "error": "why"}`. The key is needed in the first request of a
connection. A wrong key and a line that is not JSON end the connection.

| Method | Parameters | Result |
|---|---|---|
| `auth` | | Nothing; for giving the key alone |
| `engine.commands` | | Every command with its parameters |
| `engine.execute` | `command`, `params` | What the [command](commands.md) answers |
| `ui.inspect` | | The open page, the selection, the tabs, open dialogs, and each of the window's own commands with whether it can be used |
| `ui.run` | `command` | Runs one of the window's own commands, such as `view.zoom_fit`; then as `ui.inspect` |
| `ui.tab` | `name` | Opens a ribbon tab or a page of the File screen; then as `ui.inspect` |
| `ui.close_dialog` | | Closes the dialog on top without its changes |
| `ui.screenshot` | | `width`, `height` and `png`, the picture in base64 |

What a command changes is one step the person at the window can undo. While a dialog is open only
commands that read are run, and nothing is run in the middle of a drag.

## From a shell

`pubcraft-cli window` finds the key itself:

```bash
pubcraft-cli window 5000 ui.inspect
pubcraft-cli window 5000 insert.text_box text="Hello" x=1in y=1in
```

Elsewhere, put the key in `PUBCRAFT_CONTROL_KEY`. The code is in `src/control.rs`.
