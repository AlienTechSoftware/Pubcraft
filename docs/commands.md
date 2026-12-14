# Commands

Made from the list in `crates/engine`. Do not edit it by hand: `UPDATE_DOCS=1 cargo test -p pubcraft-engine` writes it again.

The command line, the window's [control channel](control-protocol.md) and the [MCP server](mcp.md) all take these. Pages count from 1. Lengths are in points unless they say otherwise (`0.5in`, `12mm`, `2cm`), from the top left corner of the page. Colours are `#RRGGBB`, `#RRGGBBAA`, `none`, or one of the scheme's: `primary`, `secondary`, `accent1`, `accent2`, `accent3`, `text`, `muted`.

## Publication

### `publication.new`

Start a publication from a template (opens another publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `template` | text | one of `list.templates`; a blank page when left out |
| `discard` | true or false | give up unsaved changes to the open one |

### `publication.open`

Open a .pubx file, or a .pub file of Microsoft Publisher (opens another publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `path` | text, required | the file |
| `discard` | true or false | give up unsaved changes to the open one |

### `publication.save`

Save the publication, to another file if one is named (writes files)

| Parameter | Holds | Meaning |
|---|---|---|
| `path` | text | where to; the file it was opened from when left out |
| `overwrite` | true or false | replace a file that is already there |

### `publication.info`

Title, page size, colours, fonts and how much is in it (reads)

### `publication.outline`

Every page and the objects on it, with their ids, places and text (reads)

### `publication.check`

What the Design Checker finds (reads)

### `publication.fix`

Put right what the Design Checker can put right by itself, except by deleting (changes the publication)

### `publication.text`

All text, page after page (reads)

### `publication.export`

Write it in another format, chosen by the file's ending: pdf, png, jpg, tif, bmp, gif, html, docx, rtf, txt, zip (Pack and Go) or pubx (a copy) (writes files)

| Parameter | Holds | Meaning |
|---|---|---|
| `path` | text, required | the file |
| `overwrite` | true or false | replace a file that is already there |
| `pages` | text | such as 1-3,5; all of them when left out. For pdf and pictures |
| `dpi` | number | resolution of pictures; 150 when left out |
| `transparent` | true or false | png without the white paper |
| `merge` | true or false | pdf with a copy of the pages for every included recipient |
| `layout` | text | pdf sheets: page, booklet, copies, multiple or tiled |
| `paper` | text | paper for the sheets, such as Letter or A4 |
| `crop_marks` | true or false | pdf with crop marks |
| `bleed` | length | pdf with objects running this far past the edge |
| `grayscale` | true or false | pdf in shades of grey |
| `inks` | text | what the colours of a pdf are made of: rgb, process, spot or process-and-spot; rgb when left out |
| `spots` | text | the spot inks, such as `Gold #b48c28, Navy #0a1e6e`; the publication's own when left out |
| `separations` | true or false | pdf with a sheet for every ink |
| `archive` | true or false | pdf for keeping: PDF/A-2b |

### `publication.mail`

Write it as an e-mail message (.eml) that a mail program opens; nothing is sent (writes files)

| Parameter | Holds | Meaning |
|---|---|---|
| `path` | text, required | the message file, or with merge an existing folder |
| `overwrite` | true or false | replace a file that is already there |
| `merge` | true or false | a message for every included recipient |
| `to` | text | the address; with merge a field such as <<Email>> |
| `subject` | text, required | the subject; with merge it may hold fields |
| `text` | text | words before the pages |
| `pages` | true or false | the pages in the message; true when left out |
| `pdf` | true or false | the publication attached as a PDF |

### `publication.properties`

Set what the file says about itself (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `author` | text | who made it |
| `subject` | text | what it is about |
| `keywords` | text | with commas between |
| `language` | text | for spelling and hyphenation, such as en-US |

### `publication.undo`

Take back the last change (changes the publication)

### `publication.redo`

Do again what was taken back (changes the publication)

## Page

### `page.show`

Go to a page (reads)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number, required | the page |

### `page.picture`

A picture of a page as it will print, as base64 PNG (reads)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `dpi` | number | resolution; 72 when left out, at most 300 |

### `page.add`

Add an empty page after another (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `name` | text | its name |

### `page.duplicate`

Copy a page after itself (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |

### `page.move`

Move a page (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number, required | the page |
| `to` | number, required | where it goes |

### `page.delete`

Delete a page (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number, required | the page |

### `page.rename`

Name a page (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `name` | text, required | its name |

### `page.section`

Start a section at a page, with page numbers of its own, or end one (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `on` | true or false | false joins the page to the section before; true when left out |
| `start` | number | the number of its first page; counts on from the section before when left out |
| `style` | text | 1, i, I, a or A |

### `page.background`

Colour a page's background (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `color` | colour, required | the colour |
| `to` | colour | a second colour to fade into, from top to bottom |

### `page.setup`

Change the size, direction and margins of all pages (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `size` | text | one of `list.sizes` |
| `width` | length | a width of your own, with `height` |
| `height` | length | a height of your own, with `width` |
| `landscape` | true or false | wider than tall |
| `scale` | true or false | shrink or grow the objects with the page |
| `margins` | length | all four margins |

### `page.master`

Work on the master page behind the open page, or go back to the page (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `on` | true or false, required | true for the master page |

## Object

### `object.get`

One object, with all of its text (reads)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |

### `object.set`

Move, resize, turn or restyle an object; what is left out stays (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `name` | text | its name |
| `x` | length | left edge |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `rotation` | number | degrees, clockwise |
| `opacity` | number | from 0 to 1 |
| `visible` | true or false | shown and printed |
| `locked` | true or false | kept from being moved in the window |
| `alt_text` | text | what it shows, for people who cannot see it |
| `link` | text | a web address, or #bookmark; empty for none |
| `fill` | colour | fill colour |
| `line` | colour | outline colour |
| `line_width` | length | outline width |
| `wrap` | text | how text runs around it: none, square, tight or top-and-bottom |

### `object.delete`

Delete objects (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `ids` | text, required | ids of objects on one page, with commas between |

### `object.duplicate`

Copy objects beside themselves (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `ids` | text, required | ids of objects on one page, with commas between |

### `object.order`

Put objects in front of others or behind them (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `ids` | text, required | ids of objects on one page, with commas between |
| `to` | text, required | front, back, forward or backward |

### `object.align`

Line objects up or space them evenly (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `ids` | text, required | ids of objects on one page, with commas between |
| `how` | text, required | left, center, right, top, middle, bottom, across or down |
| `to` | text | selection, margins or page; selection when left out |

### `object.group`

Group objects, so that they move together (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `ids` | text, required | ids of objects on one page, with commas between |

### `object.ungroup`

Take a group apart (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `ids` | text, required | ids of objects on one page, with commas between |

## Insert

### `insert.text_box`

Add a text box (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `text` | text, required | what it says; a line break starts a paragraph |
| `font` | text | font; the scheme's when left out |
| `size` | number | font size in points |
| `color` | colour | text colour |
| `fill` | colour | fill colour |

### `insert.text_file`

Add a text box with what a Word, RTF or text file says (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `path` | text, required | the file |

### `insert.shape`

Add an AutoShape (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `shape` | text, required | one of `list.shapes` |
| `fill` | colour | fill colour |
| `line` | colour | outline colour |
| `text` | text | text in it |

### `insert.path`

Draw a line, a curve or a closed outline through points on the page (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `points` | text, required | such as `1in 1in, 2in 3in, 4in 1in`: across and down, with commas between |
| `smooth` | true or false | a curve instead of straight lines |
| `closed` | true or false | join the end to the beginning, so that it can be filled |
| `fill` | colour | fill colour |
| `line` | colour | line colour |

### `insert.connector`

Join two objects with a line that follows them when they move (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `from` | number, required | id of the object it starts at |
| `to` | number, required | id of the object it ends at, on the same page |
| `kind` | text | straight, elbow or curved; elbow when left out |
| `from_side` | text | top, left, bottom or right; the nearest when left out |
| `to_side` | text | as from_side |
| `arrow` | true or false | an arrowhead at its end |
| `line` | colour | line colour |

### `insert.picture`

Add a picture from a file: PNG, JPEG, GIF, BMP, TIFF, WebP, EMF, WMF, PICT or CGM, or the preview of an EPS (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `path` | text, required | the file |
| `alt_text` | text | what it shows, for people who cannot see it |

### `insert.picture_field`

Add a frame that shows the picture a field of the recipient list names (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `field` | text, required | the field with the file names |

### `insert.table`

Add a table (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `rows` | number | rows; as many as the cells need when left out |
| `columns` | number | columns |
| `cells` | text | the cells: a tab between columns, a line break between rows |
| `design` | text | banded, header, grid, lines, contrast, first-column, plain or none |

### `insert.word_art`

Add WordArt (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `text` | text, required | the words |
| `style` | number | from 1 to 12 |

### `insert.qr_code`

Add a QR code (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `text` | text, required | the address or text it holds |

### `insert.part`

Add a page part: a heading, sidebar, calendar, advertisement or border (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `x` | length | left edge; in the middle of the page when left out |
| `y` | length | top edge |
| `width` | length | width |
| `height` | length | height |
| `part` | text, required | one of `list.parts` |

## Text

### `text.get`

What an object says (reads)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |

### `text.set`

Replace what a text box, shape or WordArt says, keeping its look (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `text` | text, required | the new text |

### `text.append`

Add to the end of a text box's story (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `text` | text, required | the text to add |

### `text.format`

Format text; what is left out stays (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `match` | text | format only these words, wherever the object has them |
| `font` | text | font |
| `size` | number | points |
| `color` | colour | colour |
| `highlight` | colour | colour behind the text |
| `bold` | true or false | bold |
| `italic` | true or false | italic |
| `underline` | true or false | underlined |
| `strike` | true or false | struck through |
| `link` | text | a web address the words lead to |
| `align` | text | left, center, right or justify |
| `line_spacing` | number | 1 for single |
| `space_before` | length | space above each paragraph |
| `space_after` | length | space below each paragraph |
| `tabs` | text | tab stops, such as `2in, 6in right dots`: left, center, right or decimal, then dots, dashes or line; `none` for none |
| `on_baselines` | true or false | stand lines on the page's baseline guides |

### `text.style`

Give a text box one of the publication's styles (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `style` | text, required | one of `list.styles` |

### `text.find`

Every place some text is (reads)

| Parameter | Holds | Meaning |
|---|---|---|
| `text` | text, required | what to find |
| `match_case` | true or false | tell capitals apart |
| `whole_word` | true or false | whole words only |

### `text.replace`

Replace text everywhere (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `text` | text, required | what to find |
| `with` | text, required | what to put there |
| `match_case` | true or false | tell capitals apart |
| `whole_word` | true or false | whole words only |

### `text.link`

Let a text box's story run on in another, empty one (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `to` | number, required | id of the empty text box |

## Table

### `table.get`

The cells of a table, row by row (reads)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |

### `table.set`

Write into a table, growing it if the cells need it (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `row` | number | the first row; 1 when left out |
| `column` | number | the first column; 1 when left out |
| `cells` | text, required | a tab between columns, a line break between rows |

### `table.insert`

Insert rows or columns (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `rows` | number | how many rows |
| `columns` | number | how many columns |
| `at` | number | before which; at the end when left out |

### `table.delete`

Delete a row or a column (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `row` | number | which row |
| `column` | number | which column |

### `table.design`

Give a table one of the ready-made designs (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `design` | text, required | banded, header, grid, lines, contrast, first-column, plain or none |

## Design

### `design.colors`

Change the colour scheme (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `scheme` | text, required | one of `list.colors` |

### `design.fonts`

Change the font scheme (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `scheme` | text, required | one of `list.fonts` |

### `design.template`

Pour the publication into another template (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `template` | text, required | one of `list.templates` |

### `design.business`

Set the business information that <<My Name>> and its like stand for (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `organization` | text | <<My Organization>> |
| `name` | text | <<My Name>> |
| `job_title` | text | <<My Job Title>> |
| `tagline` | text | <<My Tagline>> |
| `address` | text | <<My Address>> |
| `phone` | text | <<My Phone>> |
| `email` | text | <<My Email>> |

## Merge

### `merge.load`

Read the recipients from a CSV, text or Excel file; its first row names the fields (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `path` | text, required | the file |

### `merge.pictures`

Read the pictures that the picture fields name, from the folder of the list or of the publication (changes the publication)

### `merge.info`

The recipients' fields and how many are included (reads)

### `merge.filter`

Include only the recipients that pass (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `field` | text, required | the field |
| `rule` | text, required | is, is-not, contains, over, under, blank or not-blank |
| `value` | text | what to compare with |

### `merge.sort`

Sort the recipients (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `field` | text, required | the field |
| `descending` | true or false | last first |

### `merge.all`

Include every recipient again, or every one but repeats (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `no_repeats` | true or false | leave out repeats |

### `merge.preview`

Show one recipient's values in place of the fields, or the fields again (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `record` | number | which recipient; none when left out |

### `merge.finish`

Turn the publication into one with the pages filled in for every included recipient (changes the publication)

### `merge.catalog`

Repeat some objects for every included recipient, several to a page, on new pages (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `ids` | text, required | ids of objects on one page, with commas between |
| `columns` | number | how many side by side; 2 when left out |
| `rows` | number | how many one above the other; 4 when left out |

## List

### `list.templates`

The templates (reads)

### `list.sizes`

The page sizes, in points (reads)

### `list.colors`

The colour schemes (reads)

### `list.fonts`

The font schemes: heading and body font (reads)

### `list.styles`

The text styles (reads)

### `list.shapes`

The AutoShapes (reads)

### `list.parts`

The page parts (reads)
