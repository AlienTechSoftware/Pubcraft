# Agents contract: Pubcraft

Rules for AI agents, and a fair guide for anyone, working in this repository. Adapted from NoteCraft's.

## What this is

Pubcraft is an open-source, clean-room desktop publishing program that aims to do what Microsoft
Publisher does. How far it has come is in [docs/feature-parity.md](docs/feature-parity.md); how it is
put together is in [docs/architecture.md](docs/architecture.md).

## Hard rules

- **Clean room.** Work from how Publisher behaves and from published documents. Never copy Microsoft's
  code, artwork, templates, fonts or texts.
- **Nothing is claimed that was not checked.** The parity list says "yes" only for what works in the
  window and has a test. What is missing is listed as missing.
- **Old files keep opening.** A field added to the model has `#[serde(default)]`, and a field's meaning
  does not change without a step in `store::repair`. The files in
  `crates/core/tests/fixtures/v0.1` are never regenerated.
- **Never skip the gates.** No `--no-verify`, no editing a check to get past it. A flaky test is a
  failure: find out why.
- **Commit, push, publish and release only when the owner asks.**

## How to work

- **Understand first.** Check the branch and status, read the code and tests concerned, and say what
  the problem is before changing anything. Leave changes you did not make alone.
- **Test first where it can be.** Write down what should happen as a test, see it fail, then make it
  pass. A bug fix comes with the test that would have caught it.
- **Look at it.** After a change to the window or to drawing, take a picture and open it (below).
- **Reuse.** Look in the craft-libs crates and the sister programs (NoteCraft, WordCraft, DeckCraft,
  DesignCraft) before writing something they have. What is copied gets a row in
  [ATTRIBUTION.md](ATTRIBUTION.md).
- **Report plainly.** Say what changed, the commands run and what they showed, and what was not checked.

## Where things go

| Place | Holds | Must not |
|---|---|---|
| `crates/core` | The model, editing, layout, drawing, import, export, printing sheets | know about a window |
| `crates/fonts` | Finding, measuring and shaping fonts | know about a window |
| `crates/proofing` | Spelling and synonyms | know about a window |
| `crates/engine` | The commands for scripts and assistants | know about a window |
| `crates/mcp`, `crates/cli` | The MCP server and the command line | do what no command does |
| `src/` | The window: ribbon, canvas, panes, dialogs | decide what a document means |
| `xtask/` | The gates | |
| `packaging/` | The packages for each system; [releasing](docs/releasing.md) | need a secret to build |

- A change to a publication goes through `Session::change`, which makes it one step to undo.
- The page on screen, in print, in a PDF and in a picture is the same `Scene`. A new look is a new kind
  of node or a new use of one, never something drawn only on screen.
- A new action is an entry in `src/commands.rs`, so it has a shortcut, a menu place and a test.
- What a script should be able to do is a command in `crates/engine`. The command line, the MCP server and
  the [control channel](docs/control-protocol.md) all get it from there, and `docs/commands.md` too.
- UI code is safe Rust; `unsafe` is forbidden outside `crates/proofing`, which calls Windows.
- Files for one platform are named `<feature>.win.rs`, `.mac.rs` or `.lnx.rs` and chosen with `cfg`.

## Commands

```bash
cargo run                                   # the program
cargo xtask ci                              # every gate, as GitHub runs them
cargo xtask                                 # what the gates are
cargo xtask version X.Y.Z                   # set the version everywhere
cargo test -p pubcraft-core                 # the core alone, in seconds
bash .github/scripts/drive-window.sh        # the real window, told what to do by a script
UPDATE_DOCS=1 cargo test -p pubcraft-engine -p pubcraft document   # write the generated documents
cargo run -- --screenshot shots/a.png --scene "template=newsletter,tab=insert"
git config core.hooksPath .githooks         # once per clone: run the gates on commit and push
```

`--scene` takes `template`, `page`, `select`, `edit`, `tab`, `backstage`, `run` (a command's id), `theme`,
`menu` (`fill`, `outline`, `effects`, `letters` and the menus in them), `shortcuts`, `tips` and `update` (the offer of a made-up release, such as `update=0.2.0`), joined by commas. Posing for a picture reads and writes none of the user's settings.
