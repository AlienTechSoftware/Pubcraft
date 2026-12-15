# Add-ins and automation boundary

Pubcraft does not load Microsoft Publisher COM add-ins, VSTO assemblies, or VBA macros. Instead,
add-ins run **out of process** against a single typed JSON command boundary backed by
[`crates/engine`](../crates/engine/src/lib.rs).

## Decision record

In Microsoft Publisher, add-ins are Windows COM DLLs (or .NET VSTO libraries) loaded into the
editor process alongside VBA macros embedded in `.pub` files. Pubcraft rejects that model for three
reasons:

1. **Cross-platform portability.** Pubcraft runs on Linux, macOS, and Windows from one Rust
   codebase ([architecture](architecture.md)). Windows COM and VSTO binaries cannot run on Linux or
   macOS.
2. **Memory safety.** The workspace enforces `unsafe_code = "forbid"` in `Cargo.toml`, and UI code
   must remain safe Rust. Loading foreign in-process DLLs over raw COM vtables would defeat that
   guarantee and allow any add-in bug to corrupt the editor's memory.
3. **Fault isolation and stability.** Running add-ins in separate processes over a versioned JSON
   command surface keeps a crashing or slow add-in from taking down the window, avoids ABI
   breakage across Pubcraft releases, and lets add-ins be written in any language (Rust, Python,
   shell scripts, or AI assistants).

## Inventory of Publisher add-in workflows

Common Publisher add-in workflows map onto Pubcraft's existing engine as follows. Nothing here claims
support that is not already implemented in [`crates/engine`](../crates/engine/src/commands.rs).

| Workflow | Covered by the existing engine | Non-goals and boundaries |
|---|---|---|
| **Batch document generation** | `publication.new`, `publication.open`, `page.setup`, `page.add`, `page.duplicate`, `page.move`, `page.rename`, `page.section`, `publication.save`, `publication.export` | Cannot write `.pub` files. No in-process print-spooler hooks beyond `publication.export` sheet layouts (`page`, `booklet`, `copies`, `multiple`, `tiled`). |
| **Template and brand-kit styling** | `design.colors`, `design.fonts`, `design.template`, `design.business`, `page.master`, `page.background`, `insert.part`, `insert.shape`, `insert.text_box`, `text.style`, `text.format`, `object.set`, `object.look` | `design.colors` and `design.fonts` pick from `list.colors` and `list.fonts` rather than registering new named schemes dynamically; custom brand colors are passed as `#RRGGBB` / `#RRGGBBAA` on objects and text. |
| **Content injection and mail merge** | `merge.load` (CSV, TXT, Excel `.xlsx`, vCard `.vcf`), `merge.pictures`, `merge.info`, `merge.filter`, `merge.sort`, `merge.all`, `merge.preview`, `merge.finish`, `merge.catalog`, `insert.picture_field`, `insert.text_file` (DOCX, RTF, TXT), `insert.table`, `table.*`, `text.*`, `insert.qr_code`, `publication.mail` | No direct Outlook, Access, or ODBC/SQL connectors ([gaps](gaps.md)). Add-ins fetch external data in their own process and pass files or `text.*` / `table.*` commands. `publication.mail` writes `.eml` files rather than sending mail directly. |
| **Preflight and design checks** | `publication.info`, `publication.outline` (includes bounds and `does_not_fit` overflow counts), `publication.text`, `object.get`, `publication.check`, `publication.fix`, `page.picture` (base64 PNG raster preview) | Custom organization rules (such as brand-copy checks) are evaluated by the add-in over `publication.outline` and `publication.check` JSON output rather than plugged into the built-in Design Checker pane. |
| **Custom export and packaging** | `publication.export` (RGB/CMYK/spot PDF, separations, crop marks, bleed, PDF/A-2b, encrypted PDF, XPS, PS, PNG/JPEG/TIFF/BMP/GIF, HTML, DOCX, RTF, TXT, Pack-and-Go `.zip`, `.pubx`) and `publication.mail` | Third-party exporters cannot register custom items in the window's `File > Export` dialog; post-processors consume exported files on disk. |
| **Window automation** | `ui.inspect`, `ui.run`, `ui.tab`, `ui.close_dialog`, `ui.screenshot` over the [control channel](control-protocol.md), and `inspect`, `press`, `screenshot` over [MCP](mcp.md) | **Explicit non-goals:** custom ribbon tabs, custom toolbar buttons, docked UI panels, modal dialog injection, OLE object servers, VBA macros, and auto-run triggers on document open. |

## Supported integration boundary

Every add-in uses the same command catalog documented in [commands.md](commands.md). Each command
has a unique `id`, typed parameters (`text`, `number`, `true or false`, `length` with
`pt`/`in`/`mm`/`cm` units, `colour` as hex or scheme token), and an explicit effect classification:
`reads`, `changes the publication`, `opens another publication`, or `writes files`.

### Transports

An add-in can target Pubcraft through any of four equivalent entry points:

1. **Headless batch script (`pubcraft-cli script`).** Reads one JSON object per line on standard
   input (`{"command": "page.add", "params": {"name": "Back"}}`), writes one JSON result per line
   on standard output, and stops at the first error without saving unless `--save` or `--save-as`
   was requested ([command-line.md](command-line.md)).
2. **One-shot CLI (`pubcraft-cli run`).** Runs `+`-delimited commands against a `.pubx` or `.pub`
   file or `-` for a blank publication.
3. **Live window ([control-protocol.md](control-protocol.md)).** When started with
   `pubcraft --control PORT`, the editor listens on `127.0.0.1:PORT` for authenticated
   line-delimited JSON requests (`engine.commands`, `engine.execute`, and `ui.*`), or accepts
   `pubcraft-cli window PORT ...`.
4. **AI assistant bridge ([mcp.md](mcp.md)).** `pubcraft-cli mcp [FILE]` or
   `pubcraft-cli mcp --connect PORT` exposes the same commands and resources (`pubcraft://outline`,
   `pubcraft://commands`) over stdio JSON-RPC.

### Wire format

Discovery and execution share one request/response contract:

```json
{"id": 1, "key": "...", "method": "engine.commands", "params": null}
{"id": 2, "method": "engine.execute", "params": {"command": "design.colors", "params": {"scheme": "Bluebird"}}}
```

In `pubcraft-cli script`, each input line omits the outer envelope:

```json
{"command": "design.colors", "params": {"scheme": "Bluebird"}}
{"command": "publication.check", "params": {}}
```

Unknown commands, unknown parameter names, and missing required parameters are rejected before any
state changes.

### Undo and session semantics

- Every command with effect `changes the publication` mutates the document through
  `Session::change`, pushing a snapshot onto the undo stack (up to 200 steps in `Session`).
- Each mutating command executed by an add-in creates one undo step (`publication.undo` /
  `publication.redo`, or `Ctrl+Z` / `Ctrl+Y` in the window). Add-ins that apply multiple steps can
  either record the count of mutating steps to roll back cleanly or run headlessly with
  `pubcraft-cli script` without `--save` until preflight passes.
- Commands with effect `reads` leave the publication unmodified (`unsaved` stays unchanged and no
  undo step is pushed).
- In a live window ([src/control.rs](../src/control.rs)), mutating commands and `ui.run` are refused
  while a modal dialog is open, deferred while a pointer drag is active, and commit any open text
  editor before running.

### Security model

- **Explicit user invocation only.** Opening a `.pubx` or `.pub` file never runs scripts, macros,
  or add-ins. The control channel is disabled unless `--control PORT` is explicitly passed.
- **Localhost and per-launch secret.** The control listener binds `127.0.0.1` only and requires the
  256-bit random hex key written to the user-private `control-key.local-PORT` file on startup (and
  removed on normal shutdown).
- **Non-destructive defaults.** `publication.save` and `publication.export` refuse to overwrite
  existing files unless `overwrite=true` (or `--overwrite`); `publication.new` and
  `publication.open` refuse to discard unsaved edits unless `discard=true`.
- **Untrusted document content.** Text returned by `publication.outline`, `publication.text`, or
  `object.get` is user or external data and must never be interpreted as commands.

## Example add-in and validation

A self-contained reference add-in lives in
[`crates/engine/examples/brand_stamp_addin.rs`](../crates/engine/examples/brand_stamp_addin.rs). It
acts as a "Brand Stamp & Preflight" add-in speaking the JSON command contract:

1. Inspects the open publication with `publication.info` and `publication.outline`.
2. Applies a color scheme (`design.colors`), sets business metadata (`design.business`), switches to
   the master page (`page.master` `on=true`), inserts branded header and footer text boxes
   (`insert.text_box` + `object.set`), and exits master editing (`page.master` `on=false`).
3. Runs `publication.check` and re-reads `publication.outline` to check for overflowing text and
   verify that the master page holds the stamped objects, emitting a JSON report to stdout.

Run the example directly:

```bash
cargo run -p pubcraft-engine --example brand_stamp_addin
```

Or validate the full boundary (JSON command dispatch, undo/redo round-trip, and preflight checks)
with the integration test in
[`crates/engine/tests/addin_example.rs`](../crates/engine/tests/addin_example.rs):

```bash
cargo test -p pubcraft-engine --test addin_example
```

For feature parity status, see [feature-parity.md](feature-parity.md).
