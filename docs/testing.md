# Testing Pubcraft

```bash
cargo xtask ci                        # everything below that runs on one computer
cargo test -p pubcraft-core layout    # one part, in seconds
```

| What | Where | Shows |
|---|---|---|
| Units | beside the code, `#[cfg(test)]` | Single functions |
| Editing, text, objects, merge | `crates/core/tests/` | Operations on whole publications, without a window |
| What is printed is what is seen | `crates/core/tests/pdf.rs` | Pages drawn as pixels and as PDF, read back by an unrelated PDF reader, look the same |
| Old files | `crates/core/tests/fixtures/v0.1/` | Files of version 0.1 open with everything in them |
| Commands | `crates/engine/tests/` | Every command, on real publications; `docs/commands.md` is current |
| Command line | `crates/cli/tests/` | The program as run from a shell |
| MCP | `crates/mcp/tests/` | Conversations as a client has them |
| The window | `src/smoke.rs` | Every tab, button, command and File page, driven with a pointer and keys but no display |
| The window, for real | CI, Linux | The program opens in a virtual display, is driven over the control channel and photographed |

There are no golden pictures in the repository: they break with every font and renderer. Tests compare two
ways of drawing the same thing, or ask what is in a picture.

## Rules

- A fixed bug comes with the test that would have caught it, seen failing first.
- A test that fails now and then is a bug.
- Tests use no network, none of the user's settings and only temporary folders.
- `cargo xtask docs` fails when [feature-parity.md](feature-parity.md) names a test that does not exist.

## Generated documents

[commands.md](commands.md) and [keyboard-shortcuts.md](keyboard-shortcuts.md) are written by tests, which
fail when they are out of date:

```bash
UPDATE_DOCS=1 cargo test -p pubcraft-engine -p pubcraft document
```

## What is not tested

Real printers, real Windows and macOS windows (they are built and their headless tests run), screen
readers, and input methods other than by simulated events.
