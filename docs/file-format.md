# The `.pubx` file

A publication is one JSON file. Everything is in it: pages, pictures (base64), master pages, recipients
and settings. Fonts are not; their names are. The types are in `crates/core/src/model.rs` and
`props.rs`, whose comments say what each field means.

```
title, page_size, orientation, margins, guides, color_scheme, font_scheme
pages[]      id, name, master_id, background, hide_master, section, objects[]
masters[]    id, name, header_text, footer_text, show_page_number, objects[]
objects[]    id, name, rect_pt [x, y, width, height], rotation_deg, opacity,
             locked, visible, group_id, kind, props
kind         TextBox | Shape | Picture | Table | WordArt | BuildingBlock
business_info, mail_merge, settings
next_id      an id nothing uses yet
```

- Lengths are points, 72 to an inch, from the top left corner of the page. An object outside the page
  is on the scratch area and does not print.
- Later objects are in front. Objects with the same `group_id` are a group.
- Formatting inside text is a list of spans over **byte** offsets into the text.
- Codes such as the page number are characters in the text, replaced when a page is drawn.

## Reading old and damaged files

A field that is missing takes its default, and one that is unknown is ignored. `store::repair` then puts
right what would misbehave: ids used twice, places that are not numbers, links between text boxes that
only one end knows of. A file from 0.1 opens with everything in it; `crates/core/tests/fixtures/v0.1`
holds some to prove it.

Saving writes a new file beside the old one and swaps them, so a crash never leaves half a file.

## Beside the publication

| In the program's data folder | |
|---|---|
| `recovery.pubx` | Unsaved work, every two minutes; offered after a crash |
| `versions/` | What earlier saves held, ten to a file unless you choose otherwise under File > Options |
| `templates/` | Templates you saved |

The folder is `~/.local/share/pubcraft` on Linux, `~/Library/Application Support/pubcraft` on macOS and
`%LOCALAPPDATA%\pubcraft` on Windows.
