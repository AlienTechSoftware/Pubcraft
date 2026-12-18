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
| `locale` | text | for calendars: en-US, de-DE, es-ES, fr-FR, pt-BR or zh-CN; defaults to en-US |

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

Write it in another format, chosen by the file's ending: pdf, xps, ps, png, jpg, tif, bmp, gif, html, docx, rtf, txt, zip (Pack and Go) or pubx (a copy) (writes files)

| Parameter | Holds | Meaning |
|---|---|---|
| `path` | text, required | the file |
| `overwrite` | true or false | replace a file that is already there |
| `pages` | text | such as 1-3,5; all of them when left out. For pdf and pictures |
| `dpi` | number | resolution of pictures; 150 when left out |
| `transparent` | true or false | png without the white paper |
| `merge` | true or false | pdf with a copy of the pages for every included recipient |
| `layout` | text | pdf, xps and ps sheets: page, booklet, copies, multiple or tiled |
| `paper` | text | paper for the sheets, such as Letter or A4 |
| `crop_marks` | true or false | pdf with crop marks |
| `bleed` | length | pdf with objects running this far past the edge |
| `grayscale` | true or false | pdf in shades of grey |
| `inks` | text | what the colours of a pdf are made of: rgb, process, spot or process-and-spot; rgb when left out |
| `spots` | text | the spot inks, such as `Gold #b48c28, Navy #0a1e6e`; the publication's own when left out |
| `separations` | true or false | pdf with a sheet for every ink |
| `archive` | true or false | pdf for keeping: PDF/A-2b |
| `password` | text | pdf that opens with this password only |
| `change_password` | text | pdf that can be changed with this password only |
| `allow_printing` | true or false | no: printing takes the password for changing |
| `allow_copying` | true or false | no: copying takes the password for changing |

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

Put a colour or a picture behind a page; white when nothing is given (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `page` | number | the page; the open one when left out |
| `color` | colour | the colour |
| `to` | colour | a second colour to fade into, from top to bottom |
| `picture` | text | path of a picture |
| `texture` | text | one of `list.textures` |
| `fit` | text | for a picture: fill (cut off what does not fit), stretch or tile; fill when left out |
| `transparency` | number | of the picture or texture, in percent |
| `all` | true or false | on every page |
| `master` | true or false | on the page's master, for all pages that have nothing of their own |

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
| `wrap` | text | how text runs around it: none, square, tight, through or top-and-bottom |
| `wrap_side` | text | where text goes on beside it: both, left, right or largest |
| `wrap_gaps` | text | room around it: one length, or `left, top, right, bottom` |

### `object.look`

Give an object fills, lines and effects; what is left out stays (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `gradient` | text | linear, radial or rectangular, from `color` to `color2` |
| `gradient_angle` | number | degrees, for a linear gradient: 0 to the right, 90 down |
| `gradient_from` | text | middle, or the corner a radial or rectangular gradient begins at: top-left, top-right, bottom-left or bottom-right |
| `pattern` | text | one of `list.patterns`, in `color` on `color2` |
| `texture` | text | one of `list.textures` |
| `color` | colour | first colour of a gradient, or a pattern's lines; the fill colour when left out |
| `color2` | colour | second colour, white when left out |
| `dash` | text | solid, dash, dot, dash-dot, dash-dot-dot, long-dash, long-dash-dot, long-dash-dot-dot, square-dot, round-dot, short-dash, short-dash-dot or short-dash-dot-dot |
| `compound` | text | what the outline is made of: single, double, thick-thin, thin-thick or triple |
| `cap` | text | ends of lines and dashes: flat, round or square |
| `join` | text | corners of the outline: miter, round or bevel |
| `arrow_start` | text | none, triangle, stealth, open, diamond or oval |
| `arrow_end` | text | as arrow_start |
| `arrow_size` | text | small, medium or large |
| `border_art` | text | a shape to repeat as a border, such as star5; none for none |
| `border_size` | length | how big those shapes are |
| `shadow` | text | none or one of `list.shadows` |
| `shadow_color` | colour | colour of the shadow |
| `glow` | colour | colour of a glow |
| `glow_size` | length | how far the glow reaches; 0 for none |
| `reflection` | number | how much is mirrored below, in percent; 0 for none |
| `reflection_distance` | length | from the object to its reflection |
| `soft_edge` | length | how far the edges fade; 0 for none |
| `bevel` | text | none, circle, relaxed-inset, cross, cool-slant, angle, soft-round, convex, slope, divot, riblet, hard-edge or art-deco |
| `bevel_size` | length | how wide and high the bevel is |
| `turn` | text | degrees about the line across and the line down, such as `20, -30`, or one of `list.turns` |
| `depth` | length | how far back its body goes; 0 for none |
| `depth_color` | colour | colour of the body |

### `object.into_text`

Put an object into a text, to move with its words (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |
| `to` | number, required | id of the text box |
| `before` | text | the words it goes in front of; at the end when left out |
| `place` | text | line, left or right; line when left out |

### `object.out_of_text`

Put the objects in a text back on the page (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |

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
| `locale` | text | for calendars: en-US, de-DE, es-ES, fr-FR, pt-BR or zh-CN; defaults to en-US |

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
| `underline_style` | text | single, words, double, dotted, thick, dash, dot-dash, dot-dot-dash, wavy, wavy-double, dash-long, and most with -heavy |
| `spacing` | number | points between letters |
| `scaling` | number | width of the letters in percent |
| `caps` | text | none, small-caps or all-caps |
| `ligatures` | text | none, standard, discretionary, historical or all |
| `figures` | text | default, proportional-lining, tabular-lining, proportional-old-style or tabular-old-style |
| `style_set` | number | a stylistic set of the font, 1 to 20; 0 for none |
| `swash` | true or false | the font's swashes |
| `alternates` | true or false | the font's alternate letters |
| `kerning` | true or false | closer letter pairs, as the font has them |
| `outline` | colour | colour of a line around the letters |
| `outline_width` | length | its width |
| `hollow` | true or false | only the outline of the letters |
| `gradient_to` | colour | letters that go from `color` at the top to this |
| `glow` | colour | colour of a glow around the letters |
| `glow_size` | length | how far the glow reaches |
| `shadow` | text | one of `list.shadows` |
| `reflection` | number | how much is mirrored below, in percent |
| `bevel_size` | length | how wide the rounded edge of the letters is |
| `plain` | true or false | without the outline, gradient, glow, shadow, reflection and bevel there were; setting any of them replaces them all |
| `language` | text | the language the words are in, such as de-DE; empty for the publication's |
| `link` | text | a web address the words lead to |
| `align` | text | left, center, right or justify |
| `line_spacing` | number | 1 for single |
| `space_before` | length | space above each paragraph |
| `space_after` | length | space below each paragraph |
| `tabs` | text | tab stops, such as `2in, 6in right dots`: left, center, right or decimal, then dots, dashes or line; `none` for none |
| `on_baselines` | true or false | stand lines on the page's baseline guides |
| `list` | text | none, a bullet such as disc, circle, square, dash, arrow, check, star or diamond, any one character, or a number style such as decimal, lower-alpha, upper-roman, ordinal or words |
| `number_end` | text | the sign with a number: period, plain, paren, parens, colon, square, double-square or hyphens |
| `number_from` | number | the first number of the list |
| `level` | number | how deep in the list, from 1 |
| `list_indent` | length | from the bullet or number to the words |
| `indent_left` | length | indent from the left |
| `indent_right` | length | indent from the right |
| `first_line` | length | indent of the first line; less than 0 hangs it |
| `keep_next` | true or false | keep a paragraph with the next one |
| `keep_lines` | true or false | keep the lines of a paragraph together |
| `widows` | true or false | leave no single first or last line alone |
| `next_box` | true or false | start in the next text box |
| `drop_cap` | number | lines the first letter is high; 0 for none |
| `drop_cap_raised` | number | how many of those lines stand above the text |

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

### `text.unlink`

Break the outgoing link from a text box, or its incoming link if it is the last box (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `id` | number, required | the object's id, from `publication.outline` |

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
| `locale` | text | for calendars: en-US, de-DE, es-ES, fr-FR, pt-BR or zh-CN; defaults to the publication language or en-US |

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

Read recipients from a vCard file or from a CSV, text or Excel list whose first row names the fields (changes the publication)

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

## Macro

### `macro.list`

The macros saved in the publication (reads)

### `macro.save`

Save or replace a named macro of engine commands (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `name` | text, required | the macro's name |
| `description` | text | what the macro does |
| `steps` | text, required | JSON array of {command, args} steps |

### `macro.delete`

Delete a saved macro by name (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `name` | text, required | the macro's name |

### `macro.run`

Run a saved macro explicitly and report steps and undo boundaries (changes the publication)

| Parameter | Holds | Meaning |
|---|---|---|
| `name` | text, required | the macro's name |
| `rollback` | true or false | undo partial changes if a step fails; false when left out |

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

### `list.patterns`

The patterns to fill with (reads)

### `list.textures`

The textures to fill with (reads)

### `list.shadows`

The ready-made shadows (reads)

### `list.turns`

The ready-made turns in space (reads)

### `list.parts`

The page parts (reads)
