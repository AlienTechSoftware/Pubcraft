# Pubcraft

A pure-Rust desktop publishing application built on top of the [`storytold/craft-libs`](https://github.com/storytold/craft-libs) suite (`craft-ui`, `craft-window`, `craft-menu`, `craft-keymap`, `craft-text`, `craft-pdf`, `craft-print`, `craft-settings`, `craft-quit`, and `craft-atomic`) with `eframe` / `egui`.

It aims to do what Microsoft Publisher does. [Feature parity](docs/feature-parity.md) says, feature by feature, what works, what works in part and what is missing. The largest gap: it cannot open Publisher's own `.pub` files.

## What it does

- **Pages**: paper, envelope, label, card and poster sizes, two-page spreads, master pages, layout and ruler guides with snapping, backgrounds, 24 colour schemes or your own, and 12 templates.
- **Text**: mixed formatting in one box, styles, lists, columns, drop caps, text fit, linked boxes, text flowing around objects, right-to-left text, hyphenation, find and replace, spelling and a thesaurus.
- **Objects**: AutoShapes, pictures with cropping and correction, tables with merged cells, WordArt, calendars, page parts, borders and QR codes, with gradients, patterns, shadows, glows and reflections.
- **Mailings**: recipients from CSV or Excel, sorted and filtered; mail merge and catalog merge to the printer, a PDF or a new publication.
- **Out**: printing with booklets, several pages to a sheet, tiled posters, crop marks and bleed; PDF with live links; PNG, JPEG, TIFF, BMP and GIF; a web page; Word, RTF and text; Pack and Go.
- **Automatic**: a [command line](docs/command-line.md), and an [MCP server](docs/mcp.md) for AI assistants, which can also work in the open window.
- **In**: Word, RTF and text files, and earlier Pubcraft files.

![A newsletter open in Pubcraft](docs/images/newsletter.png)

[How-to guides](docs/how-to/README.md) and [all documents](docs/README.md).

## Building & Running

Requires Rust 1.95+ (edition 2024):

```bash
cargo run --release
```

To capture an automated screenshot and exit:

```bash
cargo run -- --screenshot shots/preview.png
```

`--scene "template=newsletter,tab=insert"` chooses what is in it; [AGENTS.md](AGENTS.md) lists the rest.

## Contributing

[AGENTS.md](AGENTS.md) holds the rules, for people as well as agents, and [docs/architecture.md](docs/architecture.md) how the program is put together. Before a pull request:

```bash
cargo xtask ci
```

What was made by others is listed in [ATTRIBUTION.md](ATTRIBUTION.md).
