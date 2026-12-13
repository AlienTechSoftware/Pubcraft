# Craft Publisher

A pure-Rust desktop publishing application inspired by Microsoft Publisher and built on top of the [`storytold/craft-libs`](https://github.com/storytold/craft-libs) suite (`craft-ui`, `craft-window`, `craft-menu`, `craft-keymap`, `craft-text`, `craft-pdf`, `craft-print`, `craft-settings`, `craft-quit`, and `craft-atomic`) with `eframe` / `egui`.

## Features

- **Publisher Office Workspace**: Publisher Teal title and ribbon header, flat Home / Insert / Page Design / Mailings / Review / View / Help / Format ribbons, optional classic menu bar (`craft-menu`), dockable `Pages` thumbnail navigation and `Format / Building Blocks / Design Checker` inspector panes (`craft-ui::panes`), light-gray status bar, and full-window Office Backstage (`File` → `Info`, `New`, `Open`, `Save As`, `Print`, `Export`, `Options`).
- **Canvas, Rulers & Guides**: White horizontal and vertical rulers in inches/cm/pt with live page-bound highlights and cursor trackers, infinite pasteboard scratch area, Single Page and Two-Page Spread views, Master Pages, dotted margin guides, column/row grid guides, and dynamic smart snap lines.
- **Rich Page Objects**:
  - **Text Boxes** with inline canvas editing, UAX #14 line breaking & English hyphenation (`craft-text`), text overflow indicator, **linked text-box overflow flow**, Text Styles gallery, and **Format Painter**.
  - **Pictures** with real PNG/JPEG image file import (rendered on canvas and embedded in PDF) plus vector placeholder artwork and captions.
  - **Tables** with header/stripe styling, inline double-click cell editing, and dynamic row/column add/remove controls.
  - **Shapes**, **WordArt**, and **Building Blocks** (Header Banners, Pull Quotes, Sidebars, Coupon Boxes, Monthly Calendars, Corner Badges, Business Information cards).
- **Layout & Productivity Tools**: 12 built-in publication templates, 24 Office color schemes, Find & Replace across all pages, Align & Distribute controls, right-click context menu, Undo/Redo history, Preflight Design Checker, and interactive **Mail Merge** with editable recipient list and live canvas preview.
- **Native PDF Export & Printing**: Vector & text PDF export via `craft-pdf` (`krilla`), system printer discovery and printing via `craft-print` + `craft-ui::printing`, and crash-safe saves via `craft-atomic`.

## Building & Running

Requires Rust 1.95+ (edition 2024):

```bash
cargo run --release
```

To capture an automated screenshot and exit:

```bash
cargo run -- --screenshot shots/preview.png
```
