# Attribution

What in this repository was made by others, where it came from and its license. `cargo xtask assets`
fails when a bundled file has no row here.

## Ported code

| Part | From | License |
|---|---|---|
| `crates/proofing/`, the gates in `xtask/`, `.github/`, `packaging/`, `.githooks/`, `AGENTS.md`, `clippy.toml`, `crates/mcp/`, `src/control.rs` and `src/keytips.rs`, adapted; the idea of `crates/engine/` | [NoteCraft](https://github.com/AlienTechSoftware/notecraft) at commit `726d6482de78` | MIT or Apache-2.0: [NoteCraft-MIT.txt](licenses/NoteCraft-MIT.txt), [Apache-2.0.txt](licenses/Apache-2.0.txt) |
| `src/update.rs`, adapted | [NoteCraft](https://github.com/AlienTechSoftware/notecraft) at commit `ab0ceb6d`, `crates/ui-egui/src/update.rs` | MIT or Apache-2.0: [NoteCraft-MIT.txt](licenses/NoteCraft-MIT.txt), [Apache-2.0.txt](licenses/Apache-2.0.txt) |
| `crates/fonts/` | [DeckCraft](https://github.com/storytold/deckcraft) at commit `720c81d951b5` | MIT or Apache-2.0: [DeckCraft-MIT.txt](licenses/DeckCraft-MIT.txt), [Apache-2.0.txt](licenses/Apache-2.0.txt) |
| The `craft-*` crates | [craft-libs](https://github.com/storytold/craft-libs), linked unchanged at the revisions in `Cargo.toml` | MIT or Apache-2.0 |
| `craft-cms`, of those, which holds the colour profile `craft-coated-fogra39.icc` that PDFs with process colours carry | craft-libs, which fitted it to Fogra's characterisation data | CC0-1.0 |
| `krilla`, `hayro` and `vello_cpu` as patched by craft-libs | [craft-libs](https://github.com/storytold/craft-libs), linked through `[patch.crates-io]` | MIT or Apache-2.0 |
| `spellbook` | The Helix project, linked unchanged from crates.io | MPL-2.0: a change to its own files would have to be shared |

## Fonts

Bundled unmodified, so that publications made with the Office fonts keep their line breaks on a computer
without them. Each folder holds the license as `OFL.txt`.

| Files | What | License |
|---|---|---|
| `crates/fonts/assets/carlito/` | Carlito, as wide as Calibri | SIL Open Font License 1.1 |
| `crates/fonts/assets/caladea/` | Caladea, as wide as Cambria | SIL Open Font License 1.1 |
| `crates/fonts/assets/liberation-sans/` | Liberation Sans, as wide as Arial | SIL Open Font License 1.1 |
| `crates/fonts/assets/liberation-serif/` | Liberation Serif, as wide as Times New Roman | SIL Open Font License 1.1 |
| `crates/fonts/assets/liberation-mono/` | Liberation Mono, as wide as Courier New | SIL Open Font License 1.1 |

The files are those in DeckCraft, which took them from
[craft-fonts](https://github.com/storytold/craft-fonts).

## Pictures

| Files | What |
|---|---|
| `docs/images/` | Pictures of Pubcraft's own window, showing its own templates |
| `assets/app-icon/` | Pubcraft's own icon, drawn by `packaging/make-icon.py` |

## Test files

| Files | What |
|---|---|
| `crates/fonts/tests/fixtures/` | Two one-glyph fonts made by `make_legacy_font.py` beside them; from DeckCraft, CC0-1.0 |
| `crates/proofing/tests/fixtures/dicts/` | A few lines of dictionary written for the tests; from NoteCraft |
| `crates/core/tests/fixtures/v0.1/` | Publications written by Pubcraft at commit `93086d2` |
| `crates/core/tests/fixtures/pub/` | Publications made in Microsoft Publisher for these tests, with words, shapes and a picture of our own; `strip.py` beside them takes out what Pubcraft does not read |
