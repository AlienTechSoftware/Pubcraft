# Developer guide

[AGENTS.md](AGENTS.md) holds the rules, [docs/architecture.md](docs/architecture.md) the map. This is how to
get going.

## Setting up

Rust comes from [rustup](https://rustup.rs); `rust-toolchain.toml` picks the version.

| System | Also needed |
|---|---|
| Linux (Debian, Ubuntu) | `bash .github/scripts/linux-deps.sh build`, which asks for your password to install packages |
| Windows | Visual Studio Build Tools with "Desktop development with C++" |
| macOS | `xcode-select --install` |

```bash
git config core.hooksPath .githooks     # once: the gates run on commit and push
```

## Every day

```bash
cargo run                                # the window
cargo run -p pubcraft-cli -- help        # the command line
cargo test -p pubcraft-core              # the part most changes are in
cargo xtask ci                           # everything, as CI does
```

The first build takes some minutes; the craft-libs crates come from GitHub.

## Where to change what

| To add | Change |
|---|---|
| A window command with a shortcut | `src/commands.rs`, and what it does in `App::run` |
| A command for scripts and assistants | `crates/engine/src/commands.rs` |
| Something an object can have | `crates/core/src/props.rs` with `#[serde(default)]`, then `render/` |
| A page size, scheme, shape or template | its list in `crates/core/src/` |
| An import or export format | `crates/core/src/import.rs`, `export.rs` |
| A package | `packaging/`, and `.github/workflows/packaging.yml` |
| A ribbon button | `src/ribbon/`, with an icon in `src/icons.rs` |

Then a test, [the parity list](docs/feature-parity.md), and a look at a picture of it:

```bash
cargo run -- --screenshot shots/a.png --scene "template=newsletter,tab=insert"
```
