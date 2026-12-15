# What is known of Publisher's `.pub` files

Microsoft never published this format. What follows was found by making small files in Publisher 2019,
one feature at a time, looking at what changed in them, and comparing what Pubcraft shows with the PDF
Publisher makes of the same file. The drawing records are those of other Office programs, which Microsoft
does describe ([MS-ODRAW](https://learn.microsoft.com/en-us/openspecs/office_file_formats/ms-odraw/)).

The reader is `crates/core/src/publisher/`. It only reads: Pubcraft cannot write `.pub` files.

## The file

A compound file, like an old Word document, with these streams:

| Stream | Holds | Read by |
|---|---|---|
| `Contents` | Pages, and what objects there are on them | `mod.rs`, `build.rs` |
| `Quill/QuillSub/CONTENTS` | All text and its formatting | `quill.rs` |
| `Escher/EscherStm` | Where every object is and what it looks like | `escher.rs`, `looks.rs` |
| `Escher/EscherDelayStm` | Pictures | `escher.rs` |

`Contents` starts with `E8 AC`, then `2C 00`. What Publisher saves for its versions 98 and 2000 has `22 00`
there and another layout throughout; those files are turned down with advice to save them again.

Lengths are in EMU, 12,700 to a point, unless something else is said.

## Tagged values

`Contents` and most of the formatting are blocks of values. A block starts with its length in four bytes,
which count themselves. A value is a number that says what it is, a byte that says how long it is, and the
value. The upper five bits of the second byte count:

| Kind | Value |
|---|---|
| 0, 1 | Off, on; no bytes |
| 0F | Nothing |
| 2, 3 | Two bytes |
| 4, 0B–0E, 17 | Four bytes |
| 5, 7, 9 | 8, 16, 24 bytes |
| 10–16, 19, 1F | Another block |
| 18 | UTF-16 text, with a length like a block's |

## Contents

The number at 1A is where the list of objects is. Its blocks numbered 3 stand for the objects in order,
counted from 0: value 2 is the kind and value 4 where the object is.

**Kind 44, the document.** 12 holds the page size (1 and 2), 2 the list of pages, 22 the number of the
colour scheme, whose blocks 2 have a colour each in value 1.

**Kind 43, a page.** 2 is the list of its objects, 0D its master, 0A the shape that is its background, 7
says that the master is hidden. 0E, a letter, makes it a master, and 0F is that master's name. 3 is the
object with the guides: left, right, top and bottom margins come first. Publisher keeps four empty pages
at the end of the list (objects 10D, 110, 113 and 117) which it never shows.

**Kinds 1 and 10, an object and a table.**

| Value | Meaning |
|---|---|
| 04 | Wrapping: 0 none, 1 or missing square, 2 tight, 3 through |
| 05 | 4 with no 04: top and bottom |
| 27 | Its story |
| 28 | Its place in the story, when linked boxes share one |
| 35 | Text at the top, middle (1) or bottom (2) |
| 66, 67 | Rows and columns of a table |
| 6D | Sizes of the columns, then of the rows, in value 2 |
| 6B | The object, of kind 63, with the cells |

Text runs around what can be seen of an object with "through". Around a text box with neither fill nor
border it does not run at all.

**Cells** are the blocks 2 of kind 63: first and last row (1, 2), first and last column (3, 4), upright
place in the lower two bits of 7, and the margins left, right, top, bottom (0A–0D). What is missing is 0.
Their fills and lines are shapes in a drawing of their own: see below.

## Text

The stream of text has a list of named parts at 18: how many there are (2 bytes, at 2), where the list
goes on (4 bytes), then an entry each with its length, name, number, place and size.

| Part | Holds |
|---|---|
| `TEXT` | Every story after the other, in UTF-16 |
| `SYID`, `STRS` | The numbers of the stories, and their lengths |
| `FONT` | Names of fonts |
| `STSH` 1 | Styles: character formatting and paragraph formatting by turns |
| `PL  ` | Colours, named by their place |
| `FDPC`, `FDPP` | Pages of 512 bytes with formatting of characters and paragraphs |
| `TCD ` | Where each cell of a table's story ends |
| `TOKN` | Page numbers and links |
| `EOBJ` | Positions and identifiers of objects anchored in the text |
| `MCLD` | Story and text frame layout settings, including automatic hyphenation |

A paragraph ends with 0D. Line breaks are 0B, or 0A in some files. The numbers of `TCD` are
the places of the last character of each cell, except the last number, which is the length of the story.

**Hyphenation.** In `MCLD`, the second four-byte word counts the one-based story positions that
follow. Each listed story has a tagged block whose field 0 controls automatic hyphenation. Then
come a frame count and that many length-prefixed frame blocks. Stories without the field use the
Publisher default. The hyphenation zone still uses Pubcraft's Publisher-compatible default.

**Characters:** 02 bold, 03 italic, 0C size, 0F above or below the line, 10 struck out, 13 and 14 small and
all capitals, 1E underline, 1F spacing and 20 width in thousandths, 24 fonts by script, 44 or 58 colour, 59
outline, 5C shadow.

**Paragraphs:** 04 alignment (0 left, 1 right, 2 centre, from 3 on justified), 08 and 2D lines and letters
of a drop cap, 0C first line, 0D and 0E indents, 12 and 13 space before and after, 15 the number to start
at, 32 tabs, 57 the list (0 and 5 numbers, 1 to 4 Roman and letters, 23 a bullet), 34 line spacing. Line
spacing is in eighths: an odd number is an exact height, others count lines.

**Where lines stand.** One line is as high as the font says, and fonts say it in several places. Where the
font's OS/2 table is of version 2 or newer, it is the typographic ascent with the line gap on top, and the
typographic descent. For older fonts it is the `hhea` line or the Windows line, whichever is taller. This
was measured with 42 fonts. Space for more than one line is added below, for an exact height above. Space
before a paragraph counts at the top of a box too. Margins count from the inside of the border.

## Drawing

`EscherStm` holds several drawings, each with a number before it: 0 for the pages, 2 for the parts of
tables. A shape's record F010 holds its box counted from the middle of the page, and F011 the number of the
object it is. What is turned by 45 to 135 degrees has its box lying on its side.

**What a shape leaves out** is as the Office format itself has it: white, with a black line. The drawing
has defaults too, but they are only for new shapes. Lists of points may give their length without their own
first six bytes.

**Colours** are red, green, blue and a byte that says what they are: 08 for a place in the colour scheme,
10 for another colour of the same shape made lighter or darker.

**Parts of tables** say in F010 what they are (1), of which table (2) and which cell (3), and from where to
where they go (4 to 7). Kind 0 is the fill of a cell, 1 a level line, 2 an upright one. A line is kept as a
fill; its width is the line width.

**Old shapes** keep their adjustments in their own measure, 21,600 to a side. `forms.rs` has the shapes by
number and how their adjustments become those of today's shapes.

## What is not read

- Files of Publisher 98 and 2000
- Forms and web objects, catalog and merge data, embedded objects beyond their picture previews
- What files saved by other versions than 2019 do differently, if anything: none was at hand to compare

The [Publisher 2019 fixtures](../crates/core/tests/fixtures/pub/) cover underline styles, numbering,
drop caps, mixed formatting in cells, wrap sides, embedded pictures anchored in text, and picture
backgrounds. They also cover imported bevel and 3-D depth, soft edges, shadows and reflections.
The hyphenation fixture has three independent stories
with hyphenation on, off, and on.
