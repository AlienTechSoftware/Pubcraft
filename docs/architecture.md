# How Pubcraft is put together

```
  .pubx  .pub  .docx  .rtf  .csv  .xlsx
     \____________|____________/
        import, publisher, store
                  |
   ops  -->  Publication (model, props)  <--  Session (selection, caret, undo)
                  |                                  ^
               layout  (text into lines)             |
                  |                                  |
               render  -->  Scene                 the window (src/)
                              |                      ^
            +--------+--------+--------+             |
         raster     pdf     sheets   html  ----------+
        (screen,          (booklets,
        pictures)          crop marks)
```

- **`crates/core`** is everything but the window. It runs in tests, without a display.
  - `model` and `props` are what a `.pubx` file holds, as JSON. `store` reads and writes it, and puts
    damaged or old files right.
  - `publisher` reads Microsoft Publisher's files. [What is known of them](pub-format.md) is written down.
  - `ops` changes a publication; `session` adds what is selected, the caret and undo.
  - `layout` sets text: shaping, line breaks, hyphens, columns, linked boxes, text around objects.
  - `render` turns pages into a `Scene`: filled paths, pictures, clips, groups. Nothing after this
    point knows what a text box is. `raster` draws a scene as pixels for the screen and for picture
    files, `pdf` as vectors, and `sheets` puts scenes on paper. `press` turns colours into inks.
  - `outline` is what is drawn by hand: points, curves, wrap points and connectors. `drawing` reads
    EMF, WMF and other vector pictures. `mail` writes a publication as e-mail messages.
- **`crates/fonts`** finds fonts by name, stands in for missing ones with fonts of the same widths, and
  shapes text.
- **`crates/proofing`** checks spelling with the dictionaries on the computer or a built-in English list.
- **`crates/engine`** is the list of commands for scripts: each has an id, parameters and whether it
  reads, changes, replaces or writes. `crates/cli` runs them from a shell, `crates/mcp` offers them to
  an assistant, and `src/control.rs` runs them in an open window. `docs/commands.md` is made from it.
- **`src/`** is the window, in egui. `app` holds the state and runs commands, `canvas` is the page and
  the pointer (`canvas/pen` draws lines and moves points), `blocks` the user's own building blocks, `ribbon`, `panes`, `dialogs` and `backstage` are what is around it. `keytips` marks the ribbon with letters, `versions` keeps what a save replaces.

## Why the same scene everywhere

What is printed must be what was on screen. `crates/core/tests/pdf.rs` draws pages to pixels, writes
them to PDF, draws that PDF with an unrelated reader and compares the two.

## Two revisions of craft-libs

The interface crates are pinned to the last revision with the API the window is written against; the
file-format crates to a newer one. They meet nowhere, and `cargo xtask layers` checks that the core
stays free of interface code. The PDF
crates need the patched readers of craft-libs, which `[patch.crates-io]` in `Cargo.toml` names.
