//! The commands. Each checks what it was given before it changes anything.

use std::path::Path;

use pubcraft_core::checker::{IssueSeverity, run_design_checker};
use pubcraft_core::dates::Locale;
use pubcraft_core::export::{self, ImageKind};
use pubcraft_core::gallery::{self, PARTS};
use pubcraft_core::import;
use pubcraft_core::looks;
use pubcraft_core::mail::{self, MailOptions};
use pubcraft_core::merge::FilterRule;
use pubcraft_core::model::*;
use pubcraft_core::ops::{AlignOp, AlignTo, FONT_SCHEMES, FindOptions, Order, TableFormat, built_in_styles, text_for_typing, text_of};
use pubcraft_core::outline::{self, Glue, PathNode, Route};
use pubcraft_core::pdf::{self, PdfOptions};
use pubcraft_core::render::{RenderOptions, Renderer};
use pubcraft_core::session::Session;
use pubcraft_core::{sheets, store, textures};
use serde_json::{Value, json};

use crate::describe::{hex, object_json, outline, text};
use crate::{Args, Command, Effect, Kind, Param};

type Done = Result<Value, String>;

const fn need(name: &'static str, kind: Kind, about: &'static str) -> Param {
    Param { name, kind, required: true, about }
}

const fn opt(name: &'static str, kind: Kind, about: &'static str) -> Param {
    Param { name, kind, required: false, about }
}

use Effect::{Changes, Reads, Replaces, Writes};
use Kind::{Color, Flag, Length, Number, Text};

const ID: Param = need("id", Number, "the object's id, from `publication.outline`");
const IDS: Param = need("ids", Text, "ids of objects on one page, with commas between");
const PAGE: Param = opt("page", Number, "the page; the open one when left out");
const PATH: Param = need("path", Text, "the file");
const OVERWRITE: Param = opt("overwrite", Flag, "replace a file that is already there");
const X: Param = opt("x", Length, "left edge; in the middle of the page when left out");
const Y: Param = opt("y", Length, "top edge");
const WIDTH: Param = opt("width", Length, "width");
const HEIGHT: Param = opt("height", Length, "height");

macro_rules! commands {
    ($($id:literal $effect:ident $about:literal [$($p:expr),* $(,)?] $run:expr;)*) => {
        /// Every command there is, by what it is about.
        pub const COMMANDS: &[Command] = &[$(Command { id: $id, about: $about, params: &[$($p),*], effect: $effect, run: $run }),*];
    };
}

commands! {
    "publication.new" Replaces "Start a publication from a template" [
        opt("template", Text, "one of `list.templates`; a blank page when left out"),
        opt("discard", Flag, "give up unsaved changes to the open one"),
        opt("locale", Text, "for calendars: en-US, de-DE, es-ES, fr-FR, pt-BR or zh-CN; defaults to en-US"),
    ] new;
    "publication.open" Replaces "Open a .pubx file, or a .pub file of Microsoft Publisher" [PATH, opt("discard", Flag, "give up unsaved changes to the open one")] open;
    "publication.save" Writes "Save the publication, to another file if one is named" [
        opt("path", Text, "where to; the file it was opened from when left out"), OVERWRITE,
    ] save;
    "publication.info" Reads "Title, page size, colours, fonts and how much is in it" [] |s, _| Ok(info(&s.doc));
    "publication.outline" Reads "Every page and the objects on it, with their ids, places and text" [] |s, _| Ok(outline(&s.doc));
    "publication.check" Reads "What the Design Checker finds" [] |s, _| Ok(findings(&s.doc));
    "publication.fix" Changes "Put right what the Design Checker can put right by itself, except by deleting" [] fix;
    "publication.text" Reads "All text, page after page" [] |s, _| Ok(export::plain_text(&s.doc).into());
    "publication.export" Writes "Write it in another format, chosen by the file's ending: pdf, xps, ps, png, jpg, tif, bmp, gif, html, docx, rtf, txt, zip (Pack and Go) or pubx (a copy)" [
        PATH,
        OVERWRITE,
        opt("pages", Text, "such as 1-3,5; all of them when left out. For pdf and pictures"),
        opt("dpi", Number, "resolution of pictures; 150 when left out"),
        opt("transparent", Flag, "png without the white paper"),
        opt("merge", Flag, "pdf with a copy of the pages for every included recipient"),
        opt("layout", Text, "pdf, xps and ps sheets: page, booklet, copies, multiple or tiled"),
        opt("paper", Text, "paper for the sheets, such as Letter or A4"),
        opt("crop_marks", Flag, "pdf with crop marks"),
        opt("bleed", Length, "pdf with objects running this far past the edge"),
        opt("grayscale", Flag, "pdf in shades of grey"),
        opt("inks", Text, "what the colours of a pdf are made of: rgb, process, spot or process-and-spot; rgb when left out"),
        opt("spots", Text, "the spot inks, such as `Gold #b48c28, Navy #0a1e6e`; the publication's own when left out"),
        opt("separations", Flag, "pdf with a sheet for every ink"),
        opt("archive", Flag, "pdf for keeping: PDF/A-2b"),
        opt("password", Text, "pdf that opens with this password only"),
        opt("change_password", Text, "pdf that can be changed with this password only"),
        opt("allow_printing", Flag, "no: printing takes the password for changing"),
        opt("allow_copying", Flag, "no: copying takes the password for changing"),
    ] export_file;
    "publication.mail" Writes "Write it as an e-mail message (.eml) that a mail program opens; nothing is sent" [
        need("path", Text, "the message file, or with merge an existing folder"),
        OVERWRITE,
        opt("merge", Flag, "a message for every included recipient"),
        opt("to", Text, "the address; with merge a field such as <<Email>>"),
        need("subject", Text, "the subject; with merge it may hold fields"),
        opt("text", Text, "words before the pages"),
        opt("pages", Flag, "the pages in the message; true when left out"),
        opt("pdf", Flag, "the publication attached as a PDF"),
    ] mail_file;
    "publication.properties" Changes "Set what the file says about itself" [
        opt("author", Text, "who made it"),
        opt("subject", Text, "what it is about"),
        opt("keywords", Text, "with commas between"),
        opt("language", Text, "for spelling and hyphenation, such as en-US"),
    ] properties;
    "publication.undo" Changes "Take back the last change" [] |s, _| step(s.undo_label().map(str::to_owned), s.undo());
    "publication.redo" Changes "Do again what was taken back" [] |s, _| step(s.redo_label().map(str::to_owned), s.redo());

    "page.show" Reads "Go to a page" [need("page", Number, "the page")] |s, a| { page(s, a)?; done() };
    "page.picture" Reads "A picture of a page as it will print, as base64 PNG" [
        PAGE, opt("dpi", Number, "resolution; 72 when left out, at most 300"),
    ] picture_of_page;
    "page.add" Changes "Add an empty page after another" [PAGE, opt("name", Text, "its name")] page_add;
    "page.duplicate" Changes "Copy a page after itself" [PAGE] |s, a| {
        let at = page(s, a)?;
        s.change("Duplicate Page", |m| m.doc.copy_page(at));
        Ok(json!({ "page": s.doc.active_page + 1 }))
    };
    "page.move" Changes "Move a page" [need("page", Number, "the page"), need("to", Number, "where it goes")] page_move;
    "page.delete" Changes "Delete a page" [need("page", Number, "the page")] page_delete;
    "page.rename" Changes "Name a page" [PAGE, need("name", Text, "its name")] |s, a| {
        let (at, name) = (page(s, a)?, a.text("name")?.to_owned());
        s.change("Rename Page", |m| m.doc.pages[at].name = name);
        done()
    };
    "page.section" Changes "Start a section at a page, with page numbers of its own, or end one" [
        PAGE,
        opt("on", Flag, "false joins the page to the section before; true when left out"),
        opt("start", Number, "the number of its first page; counts on from the section before when left out"),
        opt("style", Text, "1, i, I, a or A"),
    ] |s, a| {
        let (at, on) = (page(s, a)?, a.flag("on")?.unwrap_or(true));
        let style = match a.get("style").unwrap_or("1") {
            "1" => NumberStyle::Decimal,
            "i" => NumberStyle::LowerRoman,
            "I" => NumberStyle::UpperRoman,
            "a" => NumberStyle::LowerAlpha,
            "A" => NumberStyle::UpperAlpha,
            other => return Err(format!("style must be 1, i, I, a or A, not {other}")),
        };
        let start = a.whole("start")?.map(|n| n.min(99_999) as u32);
        let section = PageSection { start: start.unwrap_or(1), style, goes_on: start.is_none() };
        s.change("Section", |m| m.doc.pages[at].section = on.then_some(section));
        Ok(json!({ "label": s.doc.page_label(at) }))
    };
    "page.background" Changes "Put a colour or a picture behind a page; white when nothing is given" [
        PAGE, opt("color", Color, "the colour"), opt("to", Color, "a second colour to fade into, from top to bottom"),
        opt("picture", Text, "path of a picture"), opt("texture", Text, "one of `list.textures`"),
        opt("fit", Text, "for a picture: fill (cut off what does not fit), stretch or tile; fill when left out"),
        opt("transparency", Number, "of the picture or texture, in percent"),
        opt("all", Flag, "on every page"), opt("master", Flag, "on the page's master, for all pages that have nothing of their own"),
    ] background;
    "page.setup" Changes "Change the size, direction and margins of all pages" [
        opt("size", Text, "one of `list.sizes`"),
        opt("width", Length, "a width of your own, with `height`"),
        opt("height", Length, "a height of your own, with `width`"),
        opt("landscape", Flag, "wider than tall"),
        opt("scale", Flag, "shrink or grow the objects with the page"),
        opt("margins", Length, "all four margins"),
    ] page_setup;
    "page.master" Changes "Work on the master page behind the open page, or go back to the page" [need("on", Flag, "true for the master page")] master;

    "object.get" Reads "One object, with all of its text" [ID] |s, a| Ok(object_json(object(s, a)?, true));
    "object.set" Changes "Move, resize, turn or restyle an object; what is left out stays" [
        ID,
        opt("name", Text, "its name"),
        opt("x", Length, "left edge"),
        opt("y", Length, "top edge"),
        WIDTH,
        HEIGHT,
        opt("rotation", Number, "degrees, clockwise"),
        opt("opacity", Number, "from 0 to 1"),
        opt("visible", Flag, "shown and printed"),
        opt("locked", Flag, "kept from being moved in the window"),
        opt("alt_text", Text, "what it shows, for people who cannot see it"),
        opt("link", Text, "a web address, or #bookmark; empty for none"),
        opt("fill", Color, "fill colour"),
        opt("line", Color, "outline colour"),
        opt("line_width", Length, "outline width"),
        opt("wrap", Text, "how text runs around it: none, square, tight, through or top-and-bottom"),
        opt("wrap_side", Text, "where text goes on beside it: both, left, right or largest"),
        opt("wrap_gaps", Text, "room around it: one length, or `left, top, right, bottom`"),
    ] object_set;
    "object.look" Changes "Give an object fills, lines and effects; what is left out stays" [
        ID,
        opt("gradient", Text, "linear, radial or rectangular, from `color` to `color2`"),
        opt("gradient_angle", Number, "degrees, for a linear gradient: 0 to the right, 90 down"),
        opt("gradient_from", Text, "middle, or the corner a radial or rectangular gradient begins at: top-left, top-right, bottom-left or bottom-right"),
        opt("pattern", Text, "one of `list.patterns`, in `color` on `color2`"),
        opt("texture", Text, "one of `list.textures`"),
        opt("color", Color, "first colour of a gradient, or a pattern's lines; the fill colour when left out"),
        opt("color2", Color, "second colour, white when left out"),
        opt("dash", Text, "solid, dash, dot, dash-dot, dash-dot-dot, long-dash, long-dash-dot, long-dash-dot-dot, square-dot, round-dot, short-dash, short-dash-dot or short-dash-dot-dot"),
        opt("compound", Text, "what the outline is made of: single, double, thick-thin, thin-thick or triple"),
        opt("cap", Text, "ends of lines and dashes: flat, round or square"),
        opt("join", Text, "corners of the outline: miter, round or bevel"),
        opt("arrow_start", Text, "none, triangle, stealth, open, diamond or oval"),
        opt("arrow_end", Text, "as arrow_start"),
        opt("arrow_size", Text, "small, medium or large"),
        opt("border_art", Text, "a shape to repeat as a border, such as star5; none for none"),
        opt("border_size", Length, "how big those shapes are"),
        opt("shadow", Text, "none or one of `list.shadows`"),
        opt("shadow_color", Color, "colour of the shadow"),
        opt("glow", Color, "colour of a glow"),
        opt("glow_size", Length, "how far the glow reaches; 0 for none"),
        opt("reflection", Number, "how much is mirrored below, in percent; 0 for none"),
        opt("reflection_distance", Length, "from the object to its reflection"),
        opt("soft_edge", Length, "how far the edges fade; 0 for none"),
        opt("bevel", Text, "none, circle, relaxed-inset, cross, cool-slant, angle, soft-round, convex, slope, divot, riblet, hard-edge or art-deco"),
        opt("bevel_size", Length, "how wide and high the bevel is"),
        opt("turn", Text, "degrees about the line across and the line down, such as `20, -30`, or one of `list.turns`"),
        opt("depth", Length, "how far back its body goes; 0 for none"),
        opt("depth_color", Color, "colour of the body"),
    ] object_look;
    "object.into_text" Changes "Put an object into a text, to move with its words" [
        ID,
        need("to", Number, "id of the text box"),
        opt("before", Text, "the words it goes in front of; at the end when left out"),
        opt("place", Text, "line, left or right; line when left out"),
    ] into_text;
    "object.out_of_text" Changes "Put the objects in a text back on the page" [ID] out_of_text;
    "object.delete" Changes "Delete objects" [IDS] |s, a| {
        let ids = ids(s, a)?;
        s.change("Delete", |m| m.doc.delete_objects(&ids));
        s.select(Vec::new());
        done()
    };
    "object.duplicate" Changes "Copy objects beside themselves" [IDS] |s, a| {
        let ids = ids(s, a)?;
        let new = s.change("Duplicate", |m| m.doc.duplicate(&ids));
        Ok(json!({ "ids": new }))
    };
    "object.order" Changes "Put objects in front of others or behind them" [IDS, need("to", Text, "front, back, forward or backward")] order;
    "object.align" Changes "Line objects up or space them evenly" [
        IDS,
        need("how", Text, "left, center, right, top, middle, bottom, across or down"),
        opt("to", Text, "selection, margins or page; selection when left out"),
    ] align;
    "object.group" Changes "Group objects, so that they move together" [IDS] |s, a| {
        let ids = ids(s, a)?;
        if s.change("Group", |m| m.doc.group(&ids)) { done() } else { Err("a group needs two objects or more".to_owned()) }
    };
    "object.ungroup" Changes "Take a group apart" [IDS] |s, a| {
        let ids = ids(s, a)?;
        Ok(json!({ "ids": s.change("Ungroup", |m| m.doc.ungroup(&ids)) }))
    };

    "insert.text_box" Changes "Add a text box" [
        PAGE, X, Y, WIDTH, HEIGHT,
        need("text", Text, "what it says; a line break starts a paragraph"),
        opt("font", Text, "font; the scheme's when left out"),
        opt("size", Number, "font size in points"),
        opt("color", Color, "text colour"),
        opt("fill", Color, "fill colour"),
    ] |s, a| {
        let mut o = s.doc.new_text_box([0.0, 0.0, 216.0, 72.0]);
        let (size, color, fill) = (a.number("size")?, a.color("color", &s.doc.palette())?, a.color("fill", &s.doc.palette())?);
        if let Some(t) = text_for_typing(&mut o) {
            a.text("text")?.clone_into(&mut t.text);
            t.font_family = a.get("font").map_or_else(|| t.font_family.clone(), str::to_owned);
            t.font_size = size.unwrap_or(t.font_size).clamp(1.0, 2000.0);
            t.color = color.unwrap_or(t.color);
            t.fill = fill.unwrap_or(t.fill);
        }
        put(s, a, "Text Box", vec![o])
    };
    "insert.text_file" Changes "Add a text box with what a Word, RTF or text file says" [PAGE, X, Y, WIDTH, HEIGHT, PATH] |s, a| {
        let story = import::read_capped(Path::new(a.text("path")?)).and_then(|b| import::story_from_bytes(&b))?;
        let [w, h] = s.doc.page_dims_pt();
        let m = s.doc.margins;
        let mut o = s.doc.new_text_box([m.left, m.top, (w - m.left - m.right).max(36.0), (h - m.top - m.bottom).max(36.0)]);
        if let Some(t) = text_for_typing(&mut o) {
            story.fill(t);
        }
        put(s, a, "Insert Text File", vec![o])
    };
    "insert.shape" Changes "Add an AutoShape" [
        PAGE, X, Y, WIDTH, HEIGHT,
        need("shape", Text, "one of `list.shapes`"),
        opt("fill", Color, "fill colour"),
        opt("line", Color, "outline colour"),
        opt("text", Text, "text in it"),
    ] insert_shape;
    "insert.path" Changes "Draw a line, a curve or a closed outline through points on the page" [
        PAGE,
        need("points", Text, "such as `1in 1in, 2in 3in, 4in 1in`: across and down, with commas between"),
        opt("smooth", Flag, "a curve instead of straight lines"),
        opt("closed", Flag, "join the end to the beginning, so that it can be filled"),
        opt("fill", Color, "fill colour"),
        opt("line", Color, "line colour"),
    ] insert_path;
    "insert.connector" Changes "Join two objects with a line that follows them when they move" [
        need("from", Number, "id of the object it starts at"),
        need("to", Number, "id of the object it ends at, on the same page"),
        opt("kind", Text, "straight, elbow or curved; elbow when left out"),
        opt("from_side", Text, "top, left, bottom or right; the nearest when left out"),
        opt("to_side", Text, "as from_side"),
        opt("arrow", Flag, "an arrowhead at its end"),
        opt("line", Color, "line colour"),
    ] insert_connector;
    "insert.picture" Changes "Add a picture from a file: PNG, JPEG, GIF, BMP, TIFF, WebP, EMF, WMF, PICT or CGM, or the preview of an EPS" [
        PAGE, X, Y, WIDTH, HEIGHT, PATH, opt("alt_text", Text, "what it shows, for people who cannot see it"),
    ] insert_picture;
    "insert.picture_field" Changes "Add a frame that shows the picture a field of the recipient list names" [
        PAGE, X, Y, WIDTH, HEIGHT, need("field", Text, "the field with the file names"),
    ] |s, a| {
        let name = s.doc.mail_merge.columns[field(s, a)?].clone();
        let mut o = s.doc.new_shape("rect", [0.0, 0.0, 144.0, 108.0]);
        o.name.clone_from(&name);
        o.kind = PubObjectKind::Picture(PictureData { field: Some(name), ..PictureData::empty() });
        put(s, a, "Picture Field", vec![o])
    };
    "insert.table" Changes "Add a table" [
        PAGE, X, Y, WIDTH, HEIGHT,
        opt("rows", Number, "rows; as many as the cells need when left out"),
        opt("columns", Number, "columns"),
        opt("cells", Text, "the cells: a tab between columns, a line break between rows"),
        opt("design", Text, "banded, header, grid, lines, contrast, first-column, plain or none"),
    ] insert_table;
    "insert.word_art" Changes "Add WordArt" [PAGE, X, Y, WIDTH, HEIGHT, need("text", Text, "the words"), opt("style", Number, "from 1 to 12")] |s, a| {
        let style = a.whole("style")?.unwrap_or(1).clamp(1, 12) - 1;
        let o = s.doc.new_word_art(a.text("text")?, style);
        put(s, a, "WordArt", vec![o])
    };
    "insert.qr_code" Changes "Add a QR code" [PAGE, X, Y, WIDTH, HEIGHT, need("text", Text, "the address or text it holds")] |s, a| {
        let o = s.doc.new_qr_code(a.text("text")?)?;
        put(s, a, "QR Code", vec![o])
    };
    "insert.part" Changes "Add a page part: a heading, sidebar, calendar, advertisement or border" [
        PAGE, X, Y, WIDTH, HEIGHT, need("part", Text, "one of `list.parts`"),
        opt("locale", Text, "for calendars: en-US, de-DE, es-ES, fr-FR, pt-BR or zh-CN; defaults to en-US"),
    ] |s, a| {
        let want = a.text("part")?;
        let full = |p: &gallery::Part| format!("{}/{}", p.category.label(), p.name);
        let part = PARTS.iter().find(|p| same(&full(p), want)).or_else(|| PARTS.iter().find(|p| same(p.name, want)));
        let part = part.ok_or_else(|| format!("there is no part called {want}; see list.parts"))?;
        let locale = if a.get("locale").is_some() {
            if part.category != gallery::PartCategory::Calendars {
                return Err("locale applies to calendar parts.".to_owned());
            }
            parse_locale(a.get("locale"))?
        } else {
            Locale::default()
        };
        let objects = part.build_with_locale(&s.doc, locale);
        put(s, a, part.name, objects)
    };

    "text.get" Reads "What an object says" [ID] |s, a| {
        let head = s.doc.story_head(id(s, a)?);
        Ok(s.doc.find_object(head).map(text).unwrap_or_default().into())
    };
    "text.set" Changes "Replace what a text box, shape or WordArt says, keeping its look" [ID, need("text", Text, "the new text")] text_set;
    "text.append" Changes "Add to the end of a text box's story" [ID, need("text", Text, "the text to add")] text_append;
    "text.format" Changes "Format text; what is left out stays" [
        ID,
        opt("match", Text, "format only these words, wherever the object has them"),
        opt("font", Text, "font"),
        opt("size", Number, "points"),
        opt("color", Color, "colour"),
        opt("highlight", Color, "colour behind the text"),
        opt("bold", Flag, "bold"),
        opt("italic", Flag, "italic"),
        opt("underline", Flag, "underlined"),
        opt("strike", Flag, "struck through"),
        opt("underline_style", Text, "single, words, double, dotted, thick, dash, dot-dash, dot-dot-dash, wavy, wavy-double, dash-long, and most with -heavy"),
        opt("spacing", Number, "points between letters"),
        opt("scaling", Number, "width of the letters in percent"),
        opt("caps", Text, "none, small-caps or all-caps"),
        opt("ligatures", Text, "none, standard, discretionary, historical or all"),
        opt("figures", Text, "default, proportional-lining, tabular-lining, proportional-old-style or tabular-old-style"),
        opt("style_set", Number, "a stylistic set of the font, 1 to 20; 0 for none"),
        opt("swash", Flag, "the font's swashes"),
        opt("alternates", Flag, "the font's alternate letters"),
        opt("kerning", Flag, "closer letter pairs, as the font has them"),
        opt("outline", Color, "colour of a line around the letters"),
        opt("outline_width", Length, "its width"),
        opt("hollow", Flag, "only the outline of the letters"),
        opt("gradient_to", Color, "letters that go from `color` at the top to this"),
        opt("glow", Color, "colour of a glow around the letters"),
        opt("glow_size", Length, "how far the glow reaches"),
        opt("shadow", Text, "one of `list.shadows`"),
        opt("reflection", Number, "how much is mirrored below, in percent"),
        opt("bevel_size", Length, "how wide the rounded edge of the letters is"),
        opt("plain", Flag, "without the outline, gradient, glow, shadow, reflection and bevel there were; setting any of them replaces them all"),
        opt("language", Text, "the language the words are in, such as de-DE; empty for the publication's"),
        opt("link", Text, "a web address the words lead to"),
        opt("align", Text, "left, center, right or justify"),
        opt("line_spacing", Number, "1 for single"),
        opt("space_before", Length, "space above each paragraph"),
        opt("space_after", Length, "space below each paragraph"),
        opt("tabs", Text, "tab stops, such as `2in, 6in right dots`: left, center, right or decimal, then dots, dashes or line; `none` for none"),
        opt("on_baselines", Flag, "stand lines on the page's baseline guides"),
        opt("list", Text, "none, a bullet such as disc, circle, square, dash, arrow, check, star or diamond, any one character, or a number style such as decimal, lower-alpha, upper-roman, ordinal or words"),
        opt("number_end", Text, "the sign with a number: period, plain, paren, parens, colon, square, double-square or hyphens"),
        opt("number_from", Number, "the first number of the list"),
        opt("level", Number, "how deep in the list, from 1"),
        opt("list_indent", Length, "from the bullet or number to the words"),
        opt("indent_left", Length, "indent from the left"),
        opt("indent_right", Length, "indent from the right"),
        opt("first_line", Length, "indent of the first line; less than 0 hangs it"),
        opt("keep_next", Flag, "keep a paragraph with the next one"),
        opt("keep_lines", Flag, "keep the lines of a paragraph together"),
        opt("widows", Flag, "leave no single first or last line alone"),
        opt("next_box", Flag, "start in the next text box"),
        opt("drop_cap", Number, "lines the first letter is high; 0 for none"),
        opt("drop_cap_raised", Number, "how many of those lines stand above the text"),
    ] text_format;
    "text.style" Changes "Give a text box one of the publication's styles" [ID, need("style", Text, "one of `list.styles`")] |s, a| {
        let (id, want) = (id(s, a)?, a.text("style")?);
        let mut all = s.doc.settings.styles.clone();
        all.extend(built_in_styles(&s.doc));
        let style = all.into_iter().find(|n| same(&n.name, want)).ok_or_else(|| format!("there is no style called {want}; see list.styles"))?;
        s.reveal(id);
        s.apply_style(&style);
        done()
    };
    "text.find" Reads "Every place some text is" [
        need("text", Text, "what to find"), opt("match_case", Flag, "tell capitals apart"), opt("whole_word", Flag, "whole words only"),
    ] |s, a| {
        let found = s.doc.find_text(a.text("text")?, &find_options(a)?);
        Ok(found.iter().map(|f| json!({ "id": f.object, "page": f.page.map(|p| p + 1) })).collect())
    };
    "text.replace" Changes "Replace text everywhere" [
        need("text", Text, "what to find"),
        need("with", Text, "what to put there"),
        opt("match_case", Flag, "tell capitals apart"),
        opt("whole_word", Flag, "whole words only"),
    ] |s, a| {
        let (find, with, opts) = (a.text("text")?.to_owned(), a.text("with")?.to_owned(), find_options(a)?);
        Ok(json!({ "replaced": s.change("Replace All", |m| m.doc.replace_all(&find, &with, &opts)) }))
    };
    "text.link" Changes "Let a text box's story run on in another, empty one" [ID, need("to", Number, "id of the empty text box")] |s, a| {
        let from = id(s, a)?;
        let to = a.whole("to")?.unwrap_or(0) as u64;
        s.change("Link Text Boxes", |m| m.doc.link_boxes(from, to))?;
        done()
    };

    "text.unlink" Changes "Break the outgoing link from a text box, or its incoming link if it is the last box" [ID] |s, a| {
        let from = s.doc.link_to_break(id(s, a)?).ok_or("that box has no text link")?;
        s.change("Break Link", |m| m.doc.break_link(from));
        done()
    };

    "table.get" Reads "The cells of a table, row by row" [ID] |s, a| match &object(s, a)?.kind {
        PubObjectKind::Table(t) => Ok(json!(t.cells)),
        _ => Err("that object is not a table".to_owned()),
    };
    "table.set" Changes "Write into a table, growing it if the cells need it" [
        ID,
        opt("row", Number, "the first row; 1 when left out"),
        opt("column", Number, "the first column; 1 when left out"),
        need("cells", Text, "a tab between columns, a line break between rows"),
    ] |s, a| {
        let (r, c) = (a.whole("row")?.unwrap_or(1).max(1) - 1, a.whole("column")?.unwrap_or(1).max(1) - 1);
        let cells = a.text("cells")?.to_owned();
        table(s, a, "Type in Table", |t, _| {
            if r >= t.rows || c >= t.cols {
                return Err(format!("the table has {} rows and {} columns", t.rows, t.cols));
            }
            t.paste_cells(r, c, &cells);
            Ok(())
        })
    };
    "table.insert" Changes "Insert rows or columns" [
        ID, opt("rows", Number, "how many rows"), opt("columns", Number, "how many columns"), opt("at", Number, "before which; at the end when left out"),
    ] |s, a| {
        let (rows, cols, at) = (a.whole("rows")?.unwrap_or(0).min(200), a.whole("columns")?.unwrap_or(0).min(64), a.whole("at")?);
        table(s, a, "Insert in Table", |t, _| {
            let (r, c) = (at.map_or(t.rows, |n| n.max(1) - 1).min(t.rows), at.map_or(t.cols, |n| n.max(1) - 1).min(t.cols));
            (0..rows).for_each(|_| t.insert_row(r));
            (0..cols).for_each(|_| t.insert_col(c));
            Ok(())
        })
    };
    "table.delete" Changes "Delete a row or a column" [ID, opt("row", Number, "which row"), opt("column", Number, "which column")] |s, a| {
        let (row, col) = (a.whole("row")?, a.whole("column")?);
        table(s, a, "Delete from Table", |t, _| {
            if row.is_some_and(|r| r == 0 || r > t.rows || t.rows < 2) || col.is_some_and(|c| c == 0 || c > t.cols || t.cols < 2) {
                return Err(format!("the table has {} rows and {} columns, and keeps at least one of each", t.rows, t.cols));
            }
            if let Some(r) = row {
                t.delete_row(r - 1);
            }
            if let Some(c) = col {
                t.delete_col(c - 1);
            }
            Ok(())
        })
    };
    "table.design" Changes "Give a table one of the ready-made designs" [
        ID, need("design", Text, "banded, header, grid, lines, contrast, first-column, plain or none"),
    ] |s, a| {
        let f = design(a.text("design")?)?;
        table(s, a, "Table Design", |t, p| { f.apply(t, p); Ok(()) })
    };

    "design.colors" Changes "Change the colour scheme" [need("scheme", Text, "one of `list.colors`")] |s, a| {
        let want = a.text("scheme")?;
        let c = ColorSchemeId::ALL.into_iter().find(|c| same(c.name(), want)).ok_or_else(|| format!("there is no scheme called {want}; see list.colors"))?;
        s.change("Colour Scheme", |m| m.doc.set_color_scheme(c));
        done()
    };
    "design.fonts" Changes "Change the font scheme" [need("scheme", Text, "one of `list.fonts`")] |s, a| {
        let want = a.text("scheme")?;
        let f = FONT_SCHEMES.iter().find(|f| same(f.0, want)).ok_or_else(|| format!("there is no scheme called {want}; see list.fonts"))?;
        s.change("Font Scheme", |m| m.doc.set_font_scheme(f.1));
        done()
    };
    "design.template" Changes "Pour the publication into another template" [
        need("template", Text, "one of `list.templates`"),
        opt("locale", Text, "for calendars: en-US, de-DE, es-ES, fr-FR, pt-BR or zh-CN; defaults to the publication language or en-US"),
    ] |s, a| {
        let t = template(a.text("template")?)?;
        let locale = match a.get("locale") {
            Some(_) => parse_locale(a.get("locale"))?,
            None => Locale::resolve(Some(&s.doc.settings.language)),
        };
        s.change("Change Template", |m| m.doc.change_template_with_locale(t, locale));
        done()
    };
    "design.business" Changes "Set the business information that <<My Name>> and its like stand for" [
        opt("organization", Text, "<<My Organization>>"),
        opt("name", Text, "<<My Name>>"),
        opt("job_title", Text, "<<My Job Title>>"),
        opt("tagline", Text, "<<My Tagline>>"),
        opt("address", Text, "<<My Address>>"),
        opt("phone", Text, "<<My Phone>>"),
        opt("email", Text, "<<My Email>>"),
    ] business;

    "merge.load" Changes "Read recipients from a vCard file or from a CSV, text or Excel list whose first row names the fields" [PATH] |s, a| {
        let path = Path::new(a.text("path")?);
        let (_, missing) = s.load_recipients(path)?;
        let mut all = recipients(&s.doc);
        all["pictures_missing"] = json!(missing);
        Ok(all)
    };
    "merge.pictures" Changes "Read the pictures that the picture fields name, from the folder of the list or of the publication" [] |s, _| {
        let (found, missing) = s.change("Picture Fields", |m| m.doc.gather_merge_pictures());
        Ok(json!({ "pictures": found, "missing": missing }))
    };
    "merge.info" Reads "The recipients' fields and how many are included" [] |s, _| Ok(recipients(&s.doc));
    "merge.filter" Changes "Include only the recipients that pass" [
        need("field", Text, "the field"),
        need("rule", Text, "is, is-not, contains, over, under, blank or not-blank"),
        opt("value", Text, "what to compare with"),
    ] filter;
    "merge.sort" Changes "Sort the recipients" [need("field", Text, "the field"), opt("descending", Flag, "last first")] |s, a| {
        let (c, down) = (field(s, a)?, a.flag("descending")?.unwrap_or(false));
        s.change("Sort Recipients", |m| m.doc.mail_merge.sort_by(c, down));
        done()
    };
    "merge.all" Changes "Include every recipient again, or every one but repeats" [opt("no_repeats", Flag, "leave out repeats")] |s, a| {
        let once = a.flag("no_repeats")?.unwrap_or(false);
        s.change("Include Recipients", |m| {
            m.doc.mail_merge.rows.iter_mut().for_each(|r| r.include = true);
            if once {
                m.doc.mail_merge.exclude_duplicates();
            }
        });
        Ok(recipients(&s.doc))
    };
    "merge.preview" Changes "Show one recipient's values in place of the fields, or the fields again" [opt("record", Number, "which recipient; none when left out")] |s, a| {
        let (n, count) = (a.whole("record")?, s.doc.mail_merge.rows.len());
        if n.is_some_and(|n| n == 0 || n > count) {
            return Err(format!("there are {count} recipients"));
        }
        s.doc.mail_merge.preview = n.is_some();
        s.doc.mail_merge.current_index = n.map_or(0, |n| n - 1);
        s.revision += 1;
        done()
    };
    "merge.finish" Changes "Turn the publication into one with the pages filled in for every included recipient" [] |s, _| {
        if s.doc.mail_merge.included().is_empty() {
            return Err("no recipients are included".to_owned());
        }
        s.change("Merge", |m| m.doc = m.doc.merged());
        Ok(json!({ "pages": s.doc.pages.len() }))
    };
    "merge.catalog" Changes "Repeat some objects for every included recipient, several to a page, on new pages" [
        IDS, opt("columns", Number, "how many side by side; 2 when left out"), opt("rows", Number, "how many one above the other; 4 when left out"),
    ] |s, a| {
        let (list, c, r) = (ids(s, a)?, a.whole("columns")?.unwrap_or(2), a.whole("rows")?.unwrap_or(4));
        Ok(json!({ "pages_added": s.change("Catalog Merge", |m| m.doc.catalog_merge(&list, c, r))? }))
    };

    "macro.list" Reads "The macros saved in the publication" [] |s, _| {
        Ok(crate::macros::list_macros(s).iter().map(crate::macros::macro_json).collect())
    };
    "macro.save" Changes "Save or replace a named macro of engine commands" [
        need("name", Text, "the macro's name"),
        opt("description", Text, "what the macro does"),
        need("steps", Text, "JSON array of {command, args} steps"),
    ] |s, a| {
        let name = a.text("name")?;
        let description = a.get("description").unwrap_or("");
        let steps = crate::macros::parse_steps_json(a.text("steps")?)?;
        let saved = crate::macros::save_macro(s, name, description, steps)?;
        Ok(crate::macros::macro_json(&saved))
    };
    "macro.delete" Changes "Delete a saved macro by name" [need("name", Text, "the macro's name")] |s, a| {
        crate::macros::delete_macro(s, a.text("name")?)?;
        done()
    };
    "macro.run" Changes "Run a saved macro explicitly and report steps and undo boundaries" [
        need("name", Text, "the macro's name"),
        opt("rollback", Flag, "undo partial changes if a step fails; false when left out"),
    ] |s, a| {
        let rollback = a.flag("rollback")?.unwrap_or(false);
        let report = crate::macros::run_macro_with_rollback(s, a.text("name")?, rollback)?;
        Ok(report.to_json())
    };

    "list.templates" Reads "The templates" [] |_, _| Ok(TemplateKind::ALL.iter().map(|k| json!({ "name": template_name(*k), "about": k.label() })).collect());
    "list.sizes" Reads "The page sizes, in points" [] |_, _| Ok(sizes().into_iter().map(|(n, [w, h])| json!({ "name": n, "width": w, "height": h })).collect());
    "list.colors" Reads "The colour schemes" [] |_, _| Ok(ColorSchemeId::ALL.iter().map(|c| c.name()).collect());
    "list.fonts" Reads "The font schemes: heading and body font" [] |_, _| Ok(FONT_SCHEMES.iter().map(|(n, f)| json!({ "name": n, "fonts": f })).collect());
    "list.styles" Reads "The text styles" [] |s, _| {
        Ok(s.doc.settings.styles.iter().cloned().chain(built_in_styles(&s.doc)).map(|n| n.name).collect())
    };
    "list.shapes" Reads "The AutoShapes" [] |_, _| Ok(gallery::SHAPES.iter().map(|i| json!({ "name": i.name, "about": i.label })).collect());
    "list.patterns" Reads "The patterns to fill with" [] |_, _| Ok(PatternKind::ALL.iter().map(|p| json!({ "name": word(p), "about": p.label() })).collect());
    "list.textures" Reads "The textures to fill with" [] |_, _| Ok(textures::NAMES.iter().copied().collect());
    "list.shadows" Reads "The ready-made shadows" [] |_, _| Ok(looks::SHADOWS.iter().flat_map(|g| g.1).map(|s| s.0).collect());
    "list.turns" Reads "The ready-made turns in space" [] |_, _| Ok(looks::TURNS.iter().map(|t| t.0).collect());
    "list.parts" Reads "The page parts" [] |_, _| Ok(PARTS.iter().map(|p| format!("{}/{}", p.category.label(), p.name)).collect());
}

fn done() -> Done {
    Ok(Value::Null)
}

/// Names match however they are spelt: `Tri-Fold Brochure`, `trifold_brochure`.
fn same(a: &str, b: &str) -> bool {
    let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric() || matches!(c, '/' | '#')).flat_map(char::to_lowercase).collect::<String>();
    key(a) == key(b)
}

fn step(label: Option<String>, did: bool) -> Done {
    if did { Ok(json!({ "did": label })) } else { Err("there is nothing to do".to_owned()) }
}

/// The zero-based page the parameters name, which becomes the open one.
fn page(s: &mut Session, a: &Args) -> Result<usize, String> {
    if let Some(n) = a.whole("page")? {
        let count = s.doc.pages.len();
        if n == 0 || n > count {
            return Err(format!("there is no page {n}; the publication has {count}"));
        }
        s.doc.editing_master = false;
        s.go_to_page(n - 1);
    }
    Ok(s.doc.active_page)
}

fn id(s: &Session, a: &Args) -> Result<u64, String> {
    object(s, a).map(|o| o.id)
}

fn object<'s>(s: &'s Session, a: &Args) -> Result<&'s PubObject, String> {
    let n = a.whole("id")?.ok_or("id is missing")? as u64;
    s.doc.find_object(n).ok_or_else(|| format!("there is no object {n}; see publication.outline"))
}

/// The objects named, after going to the page they are on.
fn ids(s: &mut Session, a: &Args) -> Result<Vec<u64>, String> {
    let mut out = Vec::new();
    for w in a.text("ids")?.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        let n: u64 = w.parse().map_err(|_| format!("\u{201c}{w}\u{201d} is not an id"))?;
        s.doc.find_object(n).ok_or_else(|| format!("there is no object {n}; see publication.outline"))?;
        out.push(n);
    }
    let first = *out.first().ok_or("name at least one object")?;
    s.reveal(first);
    if let Some(n) = out.iter().find(|n| !s.doc.objects().iter().any(|o| o.id == **n)) {
        return Err(format!("object {n} is on another page than {first}"));
    }
    s.select(out.clone());
    Ok(out)
}

fn rect_args(a: &Args) -> Result<[Option<f32>; 4], String> {
    let r = [a.length("x")?, a.length("y")?, a.length("width")?, a.length("height")?];
    if r[2].is_some_and(|w| w <= 0.0) || r[3].is_some_and(|h| h <= 0.0) {
        return Err("width and height must be above 0".to_owned());
    }
    Ok(r)
}

/// Add new objects where the parameters say, and answer with their ids.
fn put(s: &mut Session, a: &Args, label: &str, objects: Vec<PubObject>) -> Done {
    let [x, y, w, h] = rect_args(a)?;
    page(s, a)?;
    let new = s.change(label, |m| {
        let new = m.doc.insert_centered(objects, None);
        if let Some(was) = m.doc.bounds_of(&new) {
            // A width alone keeps the proportions of a picture; a text box only gets wider.
            let keep = new.len() == 1 && m.doc.find_object(new[0]).is_some_and(|o| matches!(o.kind, PubObjectKind::Picture(_)));
            let (nw, nh) = match (w, h) {
                (Some(w), None) if keep => (w, was[3] * w / was[2].max(0.01)),
                (None, Some(h)) if keep => (was[2] * h / was[3].max(0.01), h),
                _ => (w.unwrap_or(was[2]), h.unwrap_or(was[3])),
            };
            let to = [x.unwrap_or(was[0] + (was[2] - nw) / 2.0), y.unwrap_or(was[1] + (was[3] - nh) / 2.0), nw, nh];
            m.doc.scale_objects(&new, was, to);
        }
        new
    });
    s.select(new.clone());
    Ok(if let [one] = new[..] { json!({ "id": one }) } else { json!({ "ids": new }) })
}

fn find_options(a: &Args) -> Result<FindOptions, String> {
    if a.text("text")?.is_empty() {
        return Err("text must not be empty".to_owned());
    }
    Ok(FindOptions { match_case: a.flag("match_case")?.unwrap_or(false), whole_word: a.flag("whole_word")?.unwrap_or(false) })
}

// ---------------------------------------------------------------------------------------------
// Publications
// ---------------------------------------------------------------------------------------------

/// `TriFoldBrochure` as `tri-fold-brochure`.
fn template_name(k: TemplateKind) -> String {
    let mut out = String::new();
    for c in format!("{k:?}").chars() {
        if c.is_uppercase() && !out.is_empty() && !out.ends_with(|p: char| p.is_ascii_digit()) {
            out.push('-');
        }
        out.extend(c.to_lowercase());
    }
    out
}

fn template(name: &str) -> Result<TemplateKind, String> {
    let is = |k: &TemplateKind| same(&template_name(*k), name) || same(k.label(), name);
    TemplateKind::ALL.into_iter().find(is).ok_or_else(|| format!("there is no template called {name}; see list.templates"))
}

fn may_replace(s: &Session, a: &Args) -> Result<(), String> {
    if s.doc.dirty && !a.flag("discard")?.unwrap_or(false) {
        return Err("the open publication has unsaved changes; save it first, or pass discard=true".to_owned());
    }
    Ok(())
}

fn parse_locale(tag: Option<&str>) -> Result<Locale, String> {
    match tag {
        Some(tag) => Locale::from_language(tag).ok_or_else(|| format!("unsupported calendar locale {tag}")),
        None => Ok(Locale::default()),
    }
}

fn new(s: &mut Session, a: &Args) -> Done {
    may_replace(s, a)?;
    let kind = a.get("template").map_or(Ok(TemplateKind::BlankLetter), template)?;
    let locale = parse_locale(a.get("locale"))?;
    s.replace(Publication::from_template_with_locale(kind, locale));
    Ok(info(&s.doc))
}

fn open(s: &mut Session, a: &Args) -> Done {
    may_replace(s, a)?;
    let doc = store::open(Path::new(a.text("path")?))?;
    s.replace(doc);
    Ok(info(&s.doc))
}

/// Refuse to write over a file nobody said may go.
fn free(path: &Path, a: &Args) -> Result<(), String> {
    if path.exists() && !a.flag("overwrite")?.unwrap_or(false) {
        return Err(format!("{} is already there; pass overwrite=true to replace it", path.display()));
    }
    Ok(())
}

fn save(s: &mut Session, a: &Args) -> Done {
    let own = s.doc.file_path.clone();
    let path = a.get("path").map(str::to_owned).or_else(|| own.clone()).ok_or("the publication has no file yet; pass path")?;
    if own.as_deref() != Some(path.as_str()) {
        free(Path::new(&path), a)?;
    }
    store::save(&mut s.doc, Path::new(&path))?;
    s.revision += 1;
    Ok(json!({ "file": path }))
}

fn info(doc: &Publication) -> Value {
    let [w, h] = doc.page_dims_pt();
    let p = doc.palette();
    json!({
        "title": doc.title,
        "file": doc.file_path,
        "unsaved": doc.dirty,
        "pages": doc.pages.len(),
        "page_size": doc.page_size.label(),
        "width": w,
        "height": h,
        "objects": doc.pages.iter().map(|p| p.objects.len()).sum::<usize>(),
        "words": doc.word_count(),
        "colors": { "scheme": doc.color_scheme.name(), "primary": hex(p.primary), "secondary": hex(p.secondary),
            "accent1": hex(p.accent1), "accent2": hex(p.accent2), "accent3": hex(p.accent3), "text": hex(p.text_dark), "muted": hex(p.muted) },
        "fonts": doc.font_scheme,
        "recipients": doc.mail_merge.rows.len(),
        "author": doc.settings.author,
        "subject": doc.settings.subject,
        "keywords": doc.settings.keywords,
    })
}

fn findings(doc: &Publication) -> Value {
    run_design_checker(doc)
        .iter()
        .map(|i| {
            json!({
                "page": i.page_index + 1,
                "id": i.object_id,
                "kind": if i.severity == IssueSeverity::Warning { "warning" } else { "note" },
                "title": i.title,
                "detail": i.detail,
                "fix": i.fix.map(|f| f.label()),
            })
        })
        .collect()
}

fn fix(s: &mut Session, _: &Args) -> Done {
    let before = run_design_checker(&s.doc);
    s.change("Fix Design", |m| {
        for i in before.iter().filter(|i| i.fix.is_some_and(|f| f != pubcraft_core::checker::Fix::Delete)) {
            m.doc.apply_fix(i);
        }
    });
    let left = run_design_checker(&s.doc).len();
    Ok(json!({ "fixed": before.len().saturating_sub(left), "left": left }))
}

fn properties(s: &mut Session, a: &Args) -> Done {
    s.change("Properties", |m| {
        let p = &mut m.doc.settings;
        for (name, to) in [("author", &mut p.author), ("subject", &mut p.subject), ("keywords", &mut p.keywords), ("language", &mut p.language)] {
            if let Some(v) = a.get(name) {
                v.clone_into(to);
            }
        }
    });
    done()
}

fn sizes() -> Vec<(String, [f32; 2])> {
    let named = PageSizePreset::ALL_NAMED.iter().map(|p| (format!("{p:?}"), p.size_pt()));
    let more = PageSizePreset::MORE.iter().flat_map(|(kind, list)| list.iter().map(move |(n, size)| (format!("{kind}/{n}"), *size)));
    named.chain(more).collect()
}

/// A named size, and for one of the everyday papers the preset it is.
fn size(name: &str) -> Result<PageSizePreset, String> {
    if let Some(p) = PageSizePreset::ALL_NAMED.into_iter().find(|p| same(&format!("{p:?}"), name) || same(p.label(), name)) {
        return Ok(p);
    }
    let tail = |n: &str| n.split_once('/').map_or(String::new(), |p| p.1.to_owned());
    let all = sizes();
    let hit = all.iter().find(|(n, _)| same(n, name)).or_else(|| all.iter().find(|(n, _)| same(&tail(n), name)));
    hit.map(|(_, [w, h])| PageSizePreset::Custom(*w, *h)).ok_or_else(|| format!("there is no size called {name}; see list.sizes"))
}

fn mail_file(s: &mut Session, a: &Args) -> Done {
    let path = Path::new(a.text("path")?);
    let merge = a.flag("merge")?.unwrap_or(false);
    let o = MailOptions {
        to: a.get("to").unwrap_or(if merge { "<<Email>>" } else { "" }).to_owned(),
        subject: a.text("subject")?.to_owned(),
        text: a.get("text").unwrap_or_default().to_owned(),
        pages: a.flag("pages")?.unwrap_or(true),
        pdf: a.flag("pdf")?.unwrap_or(false),
    };
    let (made, left) = if merge {
        let (made, left) = mail::merge(&s.doc, &o)?;
        (made.into_iter().map(|(n, b)| (path.join(n), b)).collect(), left)
    } else {
        (vec![(path.to_path_buf(), mail::message(&s.doc, &o, None)?)], Vec::new())
    };
    made.iter().try_for_each(|(p, _)| free(p, a))?;
    for (p, bytes) in &made {
        craft_atomic::atomic_write(p, bytes).map_err(|e| format!("{} could not be written: {e}", p.display()))?;
    }
    Ok(json!({ "files": made.iter().map(|(p, _)| p.display().to_string()).collect::<Vec<_>>(), "left_out": left }))
}

/// How the pages go on sheets of paper.
fn sheet_settings(doc: &Publication, a: &Args) -> Result<PrintSettings, String> {
    let layout = match a.get("layout").unwrap_or("page") {
        "page" => SheetLayout::OnePage,
        "booklet" => SheetLayout::Booklet,
        "copies" => SheetLayout::CopiesPerSheet,
        "multiple" => SheetLayout::MultiplePages,
        "tiled" => SheetLayout::Tiled,
        other => return Err(format!("layout must be page, booklet, copies, multiple or tiled, not {other}")),
    };
    Ok(PrintSettings {
        layout,
        paper: a.get("paper").map(size).transpose()?.map(PageSizePreset::size_pt),
        crop_marks: a.flag("crop_marks")?.unwrap_or(false),
        bleed: a.length("bleed")?.unwrap_or(0.0).clamp(0.0, 72.0),
        grayscale: a.flag("grayscale")?.unwrap_or(false),
        spots: doc.settings.print.spots.clone(),
        ..Default::default()
    })
}

fn export_file(s: &mut Session, a: &Args) -> Done {
    let path = Path::new(a.text("path")?).to_path_buf();
    let doc = &s.doc;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let pages = a.get("pages").map(|p| sheets::parse_range(p, doc.pages.len())).transpose()?;
    let write = |path: &Path, bytes: &[u8]| -> Result<String, String> {
        free(path, a)?;
        craft_atomic::atomic_write(path, bytes).map_err(|e| format!("{} could not be written: {e}", path.display()))?;
        Ok(path.display().to_string())
    };
    let mut files = Vec::new();
    if let Some(kind) = ImageKind::from_extension(&ext) {
        let pages = pages.unwrap_or_else(|| (0..doc.pages.len()).collect());
        let (dpi, clear) = (a.number("dpi")?.unwrap_or(150.0), a.flag("transparent")?.unwrap_or(false));
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name = |p: usize| if pages.len() == 1 { path.clone() } else { path.with_file_name(format!("{stem} {}.{ext}", p + 1)) };
        // Nothing is written when one of them may not be.
        pages.iter().try_for_each(|p| free(&name(*p), a))?;
        for p in &pages {
            files.push(write(&name(*p), &export::page_image(doc, *p, dpi, kind, clear)?)?);
        }
        return Ok(json!({ "files": files }));
    }
    let bytes = match ext.as_str() {
        "pdf" => {
            let merge = a.flag("merge")?.unwrap_or(false);
            if merge && doc.mail_merge.included().is_empty() {
                return Err("no recipients are included".to_owned());
            }
            let settings = PrintSettings {
                inks: match a.get("inks").unwrap_or("rgb") {
                    "rgb" => InkMode::Rgb,
                    "process" | "cmyk" => InkMode::Process,
                    "spot" => InkMode::Spot,
                    "process-and-spot" => InkMode::ProcessAndSpot,
                    other => return Err(format!("inks must be rgb, process, spot or process-and-spot, not {other}")),
                },
                spots: match a.get("spots") {
                    Some(list) => spot_inks(list, &doc.palette())?,
                    None => doc.settings.print.spots.clone(),
                },
                separations: a.flag("separations")?.unwrap_or(false),
                ..sheet_settings(doc, a)?
            };
            if settings.inks.has_spots() && settings.spots.is_empty() {
                return Err("spots: name at least one ink, such as `Gold #b48c28`".to_owned());
            }
            let render = RenderOptions::print(if merge { None } else { doc.preview_record() });
            let archive = a.flag("archive")?.unwrap_or(false);
            let lock = pdf::Lock {
                open: a.get("password").unwrap_or_default().to_owned(),
                change: a.get("change_password").unwrap_or_default().to_owned(),
                no_printing: a.flag("allow_printing")? == Some(false),
                no_copying: a.flag("allow_copying")? == Some(false),
            };
            if archive && !lock.is_open() {
                return Err("a pdf for keeping cannot have a password".to_owned());
            }
            if (lock.no_printing || lock.no_copying) && lock.change.is_empty() {
                return Err("allow_printing=no and allow_copying=no need a change_password".to_owned());
            }
            pdf::export_with(doc, &PdfOptions { pages, merge, settings, render, archive, lock }).map_err(|e| e.to_string())?
        }
        "ps" => export::postscript(doc, &sheet_settings(doc, a)?),
        "xps" => export::xps(doc, &sheet_settings(doc, a)?)?,
        "html" | "htm" => export::html(doc)?.into_bytes(),
        "docx" => export::docx(doc)?,
        "rtf" => export::rtf(doc),
        "txt" => export::plain_text(doc).into_bytes(),
        "zip" => export::pack_and_go(doc)?,
        "pubx" => {
            let mut copy = doc.clone();
            copy.file_path = None;
            store::to_bytes(&copy)?
        }
        "pub" => return Err("Publisher's own .pub files cannot be written".to_owned()),
        _ => return Err("the file must end in pdf, png, jpg, tif, bmp, gif, html, docx, rtf, txt, zip or pubx".to_owned()),
    };
    files.push(write(&path, &bytes)?);
    Ok(json!({ "files": files }))
}

// ---------------------------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------------------------

fn picture_of_page(s: &mut Session, a: &Args) -> Done {
    use base64::Engine as _;
    let at = page(s, a)?;
    let dpi = a.number("dpi")?.unwrap_or(72.0).clamp(10.0, 300.0);
    let scene = Renderer::new(&s.doc, RenderOptions::print(s.doc.preview_record())).page(at);
    let png = export::scene_image(&scene, dpi, ImageKind::Png, false)?;
    Ok(json!({ "page": at + 1, "png": base64::engine::general_purpose::STANDARD.encode(png) }))
}

fn page_add(s: &mut Session, a: &Args) -> Done {
    let at = page(s, a)?;
    let name = a.get("name").map(str::to_owned);
    s.change("Insert Page", |m| {
        m.doc.add_blank_page(at);
        if let Some(n) = name {
            m.doc.pages[at + 1].name = n;
        }
    });
    s.select(Vec::new());
    Ok(json!({ "page": at + 2 }))
}

fn page_move(s: &mut Session, a: &Args) -> Done {
    let (from, to, count) = (page(s, a)?, a.whole("to")?.unwrap_or(0), s.doc.pages.len());
    if to == 0 || to > count {
        return Err(format!("there is no page {to}; the publication has {count}"));
    }
    s.change("Move Page", |m| m.doc.move_page(from, to - 1));
    done()
}

fn page_delete(s: &mut Session, a: &Args) -> Done {
    let at = page(s, a)?;
    if s.doc.pages.len() < 2 {
        return Err("a publication keeps at least one page".to_owned());
    }
    s.change("Delete Page", |m| m.doc.remove_page(at));
    s.select(Vec::new());
    done()
}

fn background(s: &mut Session, a: &Args) -> Done {
    let p = s.doc.palette();
    let (from, to) = (a.color("color", &p)?.unwrap_or([255; 4]), a.color("to", &p)?);
    let at = page(s, a)?;
    let mut fill =
        a.get("texture").map(|n| textures::fill(n.trim()).ok_or_else(|| format!("there is no texture called {n}; see list.textures"))).transpose()?;
    if let Some(path) = a.get("picture") {
        let image = ImageBytes::new(import::read_capped(Path::new(path))?);
        pubcraft_core::picture::decode(&image)?;
        fill = Some(match a.get("fit").unwrap_or("fill") {
            "fill" => FillStyle::cover(image),
            "stretch" => FillStyle::picture(image, false),
            "tile" => FillStyle::picture(image, true),
            other => return Err(format!("fit must be fill, stretch or tile, not {other}")),
        });
    }
    if let (Some(FillStyle::Picture { opacity, .. }), Some(t)) = (&mut fill, a.number("transparency")?) {
        *opacity = (1.0 - t / 100.0).clamp(0.0, 1.0);
    }
    let color = to.map_or(PageBackground::Solid(from), |to| PageBackground::TopGradient(from, to));
    let (all, master) = (a.flag("all")?.unwrap_or(false), a.flag("master")?.unwrap_or(false));
    let id = s.doc.pages[at].master_id;
    if master && !s.doc.masters.iter().any(|m| Some(m.id) == id) {
        return Err("the page has no master page".to_owned());
    }
    s.change("Background", |m| {
        if master {
            for m in m.doc.masters.iter_mut().filter(|m| Some(m.id) == id) {
                (m.background, m.background_fill) = (color, fill.clone());
            }
        } else {
            for (_, p) in m.doc.pages.iter_mut().enumerate().filter(|(i, _)| all || *i == at) {
                (p.background, p.background_fill) = (color, fill.clone());
            }
        }
    });
    done()
}

fn page_setup(s: &mut Session, a: &Args) -> Done {
    let new = match (a.get("size"), a.length("width")?, a.length("height")?) {
        (Some(n), None, None) => Some(size(n)?),
        (None, Some(w), Some(h)) if (18.0..=17_280.0).contains(&w) && (18.0..=17_280.0).contains(&h) => Some(PageSizePreset::Custom(w, h)),
        (None, Some(_), Some(_)) => return Err("a page is between 0.25 and 240 inches each way".to_owned()),
        (None, None, None) => None,
        _ => return Err("give size, or width and height together".to_owned()),
    };
    let (wide, scale, margins) = (a.flag("landscape")?, a.flag("scale")?.unwrap_or(false), a.length("margins")?);
    let to = new.unwrap_or(s.doc.page_size);
    let way = match (wide, new) {
        (Some(true), _) => Orientation::Landscape,
        (Some(false), _) => Orientation::Portrait,
        (None, Some(n)) => Orientation::of(n.size_pt()),
        (None, None) => s.doc.orientation,
    };
    let [w, h] = to.size_pt();
    if margins.is_some_and(|m| m < 0.0 || m * 2.0 >= w.min(h)) {
        return Err("the margins leave no room on the page".to_owned());
    }
    s.change("Page Setup", |m| {
        m.doc.resize_pages(to, way, scale);
        if let Some(n) = margins {
            m.doc.margins = Margins { top: n, bottom: n, left: n, right: n };
        }
    });
    Ok(info(&s.doc))
}

fn master(s: &mut Session, a: &Args) -> Done {
    let on = a.flag("on")?.unwrap_or(true);
    let first = s.doc.masters.first().map(|m| m.id).ok_or("the publication has no master page")?;
    s.select(Vec::new());
    s.change("Master Page", |m| {
        if let Some(p) = m.doc.current_page_mut().filter(|_| on) {
            p.master_id = p.master_id.or(Some(first));
        }
        m.doc.editing_master = on;
    });
    done()
}

// ---------------------------------------------------------------------------------------------
// Objects
// ---------------------------------------------------------------------------------------------

fn object_set(s: &mut Session, a: &Args) -> Done {
    let id = id(s, a)?;
    let [x, y, w, h] = rect_args(a)?;
    let p = s.doc.palette();
    let (turn, opacity) = (a.number("rotation")?, a.number("opacity")?);
    let (visible, locked) = (a.flag("visible")?, a.flag("locked")?);
    let (fill, line, width) = (a.color("fill", &p)?, a.color("line", &p)?, a.length("line_width")?);
    let wrap = match a.get("wrap") {
        None => None,
        Some(v) => {
            let mode = WrapMode::ALL.into_iter().find(|m| same(m.label(), v) || same(&format!("{m:?}"), v));
            Some(mode.ok_or_else(|| format!("wrap must be none, square, tight, through or top-and-bottom, not {v}"))?)
        }
    };
    let side = a.one_of("wrap_side", &WrapSide::ALL.map(|s| (word(s), s)))?;
    let gaps = a.get("wrap_gaps").map(|v| sides("wrap_gaps", v)).transpose()?;
    if width.is_some_and(|w| !(0.0..=500.0).contains(&w)) {
        return Err("line_width must be between 0 and 500 points".to_owned());
    }
    s.reveal(id);
    s.change("Format Object", |m| {
        if [x, y, w, h].iter().any(Option::is_some)
            && let Some(was) = m.doc.find_object(id).map(|o| o.rect_pt)
        {
            let to = [x.unwrap_or(was[0]), y.unwrap_or(was[1]), w.unwrap_or(was[2]), h.unwrap_or(was[3])];
            if let Some(o) = m.doc.find_object_mut(id) {
                o.rect_pt = to;
            }
        }
        let Some(o) = m.doc.find_object_mut(id) else { return };
        if let Some(n) = a.get("name") {
            n.clone_into(&mut o.name);
        }
        o.rotation_deg = turn.map_or(o.rotation_deg, |t| t.rem_euclid(360.0));
        o.opacity = opacity.unwrap_or(o.opacity).clamp(0.0, 1.0);
        o.visible = visible.unwrap_or(o.visible);
        o.locked = locked.unwrap_or(o.locked);
        if let Some(t) = a.get("alt_text") {
            t.clone_into(&mut o.props.alt_text);
        }
        if let Some(l) = a.get("link") {
            o.props.link = Some(l.trim().to_owned()).filter(|l| !l.is_empty());
        }
        o.props.wrap = wrap.unwrap_or(o.props.wrap);
        o.props.wrap_side = side.unwrap_or(o.props.wrap_side);
        o.props.wrap_gaps = gaps.or(o.props.wrap_gaps);
        paint(o, fill, line, width);
    });
    Ok(s.doc.find_object(id).map_or(Value::Null, |o| object_json(o, false)))
}

/// The fill the parameters ask for.
fn look_fill(a: &Args, p: &ColorPalette, now: Option<Rgba>) -> Result<Option<FillStyle>, String> {
    let first = a.color("color", p)?.or(now.filter(|c| c[3] > 0)).unwrap_or(p.primary);
    let second = a.color("color2", p)?.unwrap_or([255; 4]);
    let stops = vec![GradientStop { at: 0.0, color: first }, GradientStop { at: 1.0, color: second }];
    let from = match a.get("gradient_from") {
        None | Some("middle") => [0.5, 0.5],
        Some("top-left") => [0.0, 0.0],
        Some("top-right") => [1.0, 0.0],
        Some("bottom-left") => [0.0, 1.0],
        Some("bottom-right") => [1.0, 1.0],
        Some(v) => return Err(format!("gradient_from must be middle or a corner such as top-left, not {v}")),
    };
    let angle = a.number("gradient_angle")?.unwrap_or(90.0).rem_euclid(360.0);
    let gradient = match a.get("gradient") {
        None => None,
        Some("linear") => Some(FillStyle::Linear { angle, stops }),
        Some("radial") => Some(FillStyle::Radial { stops, from }),
        Some("rectangular") => Some(FillStyle::Rectangular { stops, from }),
        Some(v) => return Err(format!("gradient must be linear, radial or rectangular, not {v}")),
    };
    let pattern = a.one_of("pattern", &PatternKind::ALL.map(|k| (word(k), k)))?;
    let texture =
        a.get("texture").map(|n| textures::fill(n.trim()).ok_or_else(|| format!("there is no texture called {n}; see list.textures"))).transpose()?;
    Ok(texture.or(pattern.map(|kind| FillStyle::Pattern { kind, fore: first, back: second })).or(gradient))
}

fn object_look(s: &mut Session, a: &Args) -> Done {
    let target = id(s, a)?;
    let p = s.doc.palette();
    let o = object(s, a)?;
    let now = match &o.kind {
        PubObjectKind::Shape(s) => Some(s.fill),
        PubObjectKind::TextBox(t) => Some(t.fill),
        PubObjectKind::WordArt(w) => Some(w.fill),
        _ => None,
    };
    let fill = look_fill(a, &p, now)?;
    if fill.is_some() && now.is_none() {
        return Err("only shapes, text boxes and WordArt have a fill".to_owned());
    }
    let dash = a.one_of("dash", &DashKind::ALL.map(|d| (word(d), d)))?;
    let compound = a.one_of("compound", &Compound::ALL.map(|d| (word(d), d)))?;
    let cap = a.one_of("cap", &LineCap::ALL.map(|d| (word(d), d)))?;
    let join = a.one_of("join", &LineJoin::ALL.map(|d| (word(d), d)))?;
    let heads = ArrowHead::ALL.map(|d| (word(d), d));
    let (arrow_start, arrow_end) = (a.one_of("arrow_start", &heads)?, a.one_of("arrow_end", &heads)?);
    let arrow_size = a.one_of("arrow_size", &Extent::ALL.map(|d| (word(d), d)))?;
    let border = a
        .get("border_art")
        .map(|n| {
            if n == "none" {
                Ok(None)
            } else if let Some((_, id)) = BorderArt::GALLERY.iter().find(|(name, id)| same(id, n) || same(name, n)) {
                Ok(Some((*id).to_owned()))
            } else {
                shape_info(n).map(|i| Some(i.name.to_owned()))
            }
        })
        .transpose()?;
    let border_size = a.length("border_size")?.map(|v| v.clamp(2.0, 250.0));
    let shadow = match a.get("shadow") {
        None => None,
        Some("none") => Some(None),
        Some(n) => Some(Some(looks::shadow(n.trim()).ok_or_else(|| format!("there is no shadow called {n}; see list.shadows"))?)),
    };
    let shadow_color = a.color("shadow_color", &p)?;
    let (glow, glow_size) = (a.color("glow", &p)?, a.length("glow_size")?.map(|v| v.clamp(0.0, 200.0)));
    let reflection = a.number("reflection")?.map(|v| (v / 100.0).clamp(0.0, 1.0));
    let away = a.length("reflection_distance")?.map(|v| v.clamp(0.0, 500.0));
    let soft = a.length("soft_edge")?.map(|v| v.clamp(0.0, 200.0));
    let mut kinds: Vec<(String, Option<BevelKind>)> = BevelKind::ALL.iter().map(|k| (word(k), Some(*k))).collect();
    kinds.push(("none".to_owned(), None));
    let (bevel, bevel_size) = (a.one_of("bevel", &kinds)?, a.length("bevel_size")?.map(|v| v.clamp(0.0, 200.0)));
    let turn = a.get("turn").map(turned).transpose()?;
    let (depth, depth_color) = (a.length("depth")?.map(|v| v.clamp(0.0, 10_000.0)), a.color("depth_color", &p)?);
    s.reveal(target);
    s.change("Format Object", |m| {
        let Some(o) = m.doc.find_object_mut(target) else { return };
        match &mut o.kind {
            PubObjectKind::Shape(s) => {
                if fill.is_some() {
                    (s.style.fill, s.fill_end) = (fill, None);
                }
                (s.style.dash, s.dashed) = (dash.unwrap_or(s.style.dash), s.dashed && dash.is_none());
                s.style.arrow_start = arrow_start.unwrap_or(s.style.arrow_start);
                s.style.arrow_end = arrow_end.unwrap_or(s.style.arrow_end);
                if let Some(e) = arrow_size {
                    let size = HeadSize { width: e, length: e };
                    (s.style.start_size, s.style.end_size) = (size, size);
                }
            }
            PubObjectKind::WordArt(w) if fill.is_some() => w.style.fill = fill,
            _ => {
                o.props.fill = fill.or(o.props.fill.take());
                o.props.dash = dash.unwrap_or(o.props.dash);
            }
        }
        let props = &mut o.props;
        let line = &mut props.line;
        *line = LineLook { compound: compound.unwrap_or(line.compound), cap: cap.unwrap_or(line.cap), join: join.unwrap_or(line.join) };
        if let Some(b) = border {
            props.border_art = b.map(|shape| BorderArt { shape, size: 12.0, color: p.primary, ..BorderArt::default() });
        }
        if let (Some(b), Some(size)) = (&mut props.border_art, border_size) {
            b.size = size;
        }
        if let Some(new) = shadow {
            (props.shadow, o.shadow) = (new, false);
        }
        if let (Some(s), Some(c)) = (&mut props.shadow, shadow_color) {
            s.color = c;
        }
        if glow.or(glow_size.map(|_| p.primary)).is_some() {
            let was = props.glow.unwrap_or(Glow { color: p.primary, radius: 8.0 });
            props.glow = Some(Glow { color: glow.unwrap_or(was.color), radius: glow_size.unwrap_or(was.radius) }).filter(|g| g.radius > 0.0);
        }
        if reflection.or(away).is_some() {
            let was = props.reflection_fade.unwrap_or_default();
            let size = reflection.unwrap_or(was.size);
            props.reflection = if size > 0.0 { props.reflection.max(0.5) } else { 0.0 };
            props.reflection_fade = (size > 0.0).then(|| Reflection { size, distance: away.unwrap_or(was.distance), ..was });
        }
        props.soft_edge = soft.unwrap_or(props.soft_edge);
        if let Some(b) = bevel {
            props.bevel = b.map(|kind| props.bevel.map_or(Bevel::of(kind), |was| Bevel { kind, ..was }));
        }
        if let (Some(b), Some(size)) = (&mut props.bevel, bevel_size) {
            (b.width, b.height) = (size, size);
        }
        if let Some(d) = depth {
            props.deepen(d);
        }
        if let Some((to, eye)) = turn {
            props.turn_in_space(to, eye);
        }
        if let (Some(s), Some(c)) = (&mut props.solid, depth_color) {
            s.color = Some(c);
        }
    });
    Ok(s.doc.find_object(target).map_or(Value::Null, |o| object_json(o, false)))
}

fn turned(v: &str) -> Result<([f32; 2], f32), String> {
    if let Some(t) = looks::turn(v.trim()) {
        return Ok(t);
    }
    let both = v.split_once(',').and_then(|(x, y)| Some([x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?]));
    let fine = both
        .filter(|t| t.iter().all(|v| v.is_finite()))
        .ok_or_else(|| format!("turn must be two angles such as `20, -30`, or one of list.turns, not {v}"))?;
    Ok((fine.map(|v| v.rem_euclid(360.0)), 0.0))
}

/// One length for every side, or four from the left around.
fn sides(name: &str, v: &str) -> Result<[f32; 4], String> {
    let all = v.split(',').map(|p| crate::args::length(name, p)).collect::<Result<Vec<f32>, _>>()?;
    let four = match all[..] {
        [one] => [one; 4],
        [l, t, r, b] => [l, t, r, b],
        _ => return Err(format!("{name} takes one length or four")),
    };
    Ok(four.map(|g| g.clamp(0.0, 720.0)))
}

fn into_text(s: &mut Session, a: &Args) -> Done {
    let id = id(s, a)?;
    let home = a.whole("to")?.unwrap_or(0) as u64;
    let place = a.one_of("place", &InlinePlace::ALL.map(|p| (word(p), p)))?.unwrap_or_default();
    let head = s.doc.story_head(home);
    let text = s.doc.find_object(head).and_then(text_of).map(|t| t.text.clone()).unwrap_or_default();
    let at = match a.get("before") {
        None => text.len(),
        Some(w) => text.find(w).filter(|_| !w.is_empty()).ok_or_else(|| format!("the text does not say \u{201c}{w}\u{201d}"))?,
    };
    s.stop_editing();
    s.put_object(id, home, at, place)?;
    done()
}

fn out_of_text(s: &mut Session, a: &Args) -> Done {
    let head = s.doc.story_head(id(s, a)?);
    let mut ids = Vec::new();
    while let Some(at) = s.doc.find_object(head).and_then(text_of).and_then(|t| t.text.find(OBJECT)) {
        s.stop_editing();
        s.reveal(head);
        if ids.len() > 1000 || !s.start_editing(head, None) {
            break;
        }
        if let Some(e) = &mut s.edit {
            e.ed.place(at, false);
        }
        match s.move_out_of_text() {
            Some(id) => ids.push(id),
            None => break,
        }
    }
    s.stop_editing();
    if ids.is_empty() { Err("there is no object in that text".to_owned()) } else { Ok(json!({ "ids": ids })) }
}

/// A choice as scripts write it: its name in small letters with hyphens.
fn word(v: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for c in format!("{v:?}").chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.extend(c.to_lowercase());
    }
    out
}

fn paint(o: &mut PubObject, fill: Option<Rgba>, line: Option<Rgba>, width: Option<f32>) {
    let (f, l, w): (Option<&mut Rgba>, &mut Rgba, &mut f32) = match &mut o.kind {
        PubObjectKind::Shape(s) => {
            if fill.is_some() {
                (s.style.fill, s.fill_end) = (None, None);
            }
            (Some(&mut s.fill), &mut s.stroke, &mut s.stroke_width)
        }
        PubObjectKind::TextBox(t) => {
            if fill.is_some() {
                o.props.fill = None;
            }
            (Some(&mut t.fill), &mut t.stroke, &mut t.stroke_width)
        }
        PubObjectKind::WordArt(a) => {
            if fill.is_some() {
                a.style.fill = None;
            }
            (Some(&mut a.fill), &mut a.outline, &mut a.style.outline_width)
        }
        PubObjectKind::Picture(p) => (None, &mut p.border_color, &mut p.border_width),
        PubObjectKind::Table(t) => (None, &mut t.border_color, &mut t.border_width),
        PubObjectKind::BuildingBlock(_) => return,
    };
    if let (Some(to), Some(c)) = (f, fill) {
        *to = c;
    }
    if let Some(c) = line {
        *l = c;
        if *w <= 0.0 && c[3] > 0 {
            *w = 1.0;
        }
    }
    *w = width.unwrap_or(*w);
}

fn order(s: &mut Session, a: &Args) -> Done {
    let to = match a.text("to")? {
        "front" => Order::Front,
        "back" => Order::Back,
        "forward" => Order::Forward,
        "backward" => Order::Backward,
        v => return Err(format!("to must be front, back, forward or backward, not {v}")),
    };
    let ids = ids(s, a)?;
    s.change("Order", |m| m.doc.reorder(&ids, to));
    done()
}

fn align(s: &mut Session, a: &Args) -> Done {
    let how = match a.text("how")? {
        "left" => AlignOp::Left,
        "center" => AlignOp::CenterH,
        "right" => AlignOp::Right,
        "top" => AlignOp::Top,
        "middle" => AlignOp::CenterV,
        "bottom" => AlignOp::Bottom,
        "across" => AlignOp::DistributeH,
        "down" => AlignOp::DistributeV,
        v => return Err(format!("how must be left, center, right, top, middle, bottom, across or down, not {v}")),
    };
    let to = match a.get("to").unwrap_or("selection") {
        "selection" => AlignTo::Selection,
        "margins" => AlignTo::Margins,
        "page" => AlignTo::Page,
        v => return Err(format!("to must be selection, margins or page, not {v}")),
    };
    let ids = ids(s, a)?;
    s.change("Align", |m| m.doc.align(&ids, how, to));
    done()
}

/// The shape called `want`, however it is written.
fn shape_info(want: &str) -> Result<&'static gallery::PresetInfo, String> {
    let exact = gallery::SHAPES.iter().find(|i| i.name == want);
    let info = exact.or_else(|| gallery::SHAPES.iter().find(|i| same(i.name, want) || same(i.label, want)));
    info.ok_or_else(|| format!("there is no shape called {want}; see list.shapes"))
}

fn insert_shape(s: &mut Session, a: &Args) -> Done {
    let info = shape_info(a.text("shape")?)?;
    let p = s.doc.palette();
    let (fill, line) = (a.color("fill", &p)?, a.color("line", &p)?);
    let mut o = s.doc.new_shape(info.name, [0.0, 0.0, 108.0, 108.0]);
    paint(&mut o, fill, line, None);
    if let (Some(words), Some(t)) = (a.get("text"), a.get("text").and_then(|_| text_for_typing(&mut o))) {
        words.clone_into(&mut t.text);
    }
    put(s, a, info.label, vec![o])
}

/// `Gold #b48c28, Navy #0a1e6e`
fn spot_inks(list: &str, p: &ColorPalette) -> Result<Vec<SpotInk>, String> {
    let one = |v: &str| {
        let (name, color) = v.rsplit_once(char::is_whitespace).ok_or_else(|| format!("spots: \u{201c}{v}\u{201d} is not a name and a colour"))?;
        let color = Args::new().with("spots", color).color("spots", p)?.ok_or("spots: a colour is missing")?;
        Ok(SpotInk { name: name.trim().to_owned(), color })
    };
    list.split(',').map(str::trim).filter(|v| !v.is_empty()).map(one).collect()
}

fn insert_path(s: &mut Session, a: &Args) -> Done {
    let mut points = Vec::new();
    for p in a.text("points")?.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let v: Vec<&str> = p.split_whitespace().collect();
        let [x, y] = v[..] else { return Err(format!("points: \u{201c}{p}\u{201d} is not a place such as 1in 2in")) };
        points.push([crate::args::length("points", x)?, crate::args::length("points", y)?]);
    }
    let closed = a.flag("closed")?.unwrap_or(false);
    if points.len() < if closed { 3 } else { 2 } {
        return Err("points: a line needs two of them, and a closed outline three".into());
    }
    let p = s.doc.palette();
    let (fill, line) = (a.color("fill", &p)?, a.color("line", &p)?);
    page(s, a)?;
    let nodes =
        if a.flag("smooth")?.unwrap_or(false) { outline::smooth(&points, closed) } else { points.iter().map(|p| PathNode::corner(*p)).collect() };
    let mut o = s.doc.new_freeform(&nodes, closed).ok_or("points: there is no line through these")?;
    paint(&mut o, fill, line, None);
    Ok(json!({ "id": s.add_at("Freeform", o) }))
}

fn insert_connector(s: &mut Session, a: &Args) -> Done {
    let route = match a.get("kind").unwrap_or("elbow").to_lowercase().as_str() {
        "straight" => Route::Straight,
        "elbow" => Route::Elbow,
        "curved" => Route::Curved,
        k => return Err(format!("kind: \u{201c}{k}\u{201d} is not straight, elbow or curved")),
    };
    let side = |name: &str| match a.get(name).map(str::to_lowercase).as_deref() {
        None => Ok(None),
        Some("top") => Ok(Some([0.0, -1.0])),
        Some("left") => Ok(Some([-1.0, 0.0])),
        Some("bottom") => Ok(Some([0.0, 1.0])),
        Some("right") => Ok(Some([1.0, 0.0])),
        Some(v) => Err(format!("{name}: \u{201c}{v}\u{201d} is not top, left, bottom or right")),
    };
    let (from_side, to_side) = (side("from_side")?, side("to_side")?);
    let (from, to) = (a.whole("from")?.ok_or("from is missing")? as u64, a.whole("to")?.ok_or("to is missing")? as u64);
    if from == to {
        return Err("to: it is the object the connector starts at".into());
    }
    let line = a.color("line", &s.doc.palette())?;
    ids(s, &Args::new().with("ids", format!("{from},{to}")))?;
    let ends = |id: u64, side: Option<[f32; 2]>| -> Vec<(Glue, [f32; 2])> {
        let all = s.doc.find_object(id).map(outline::sites).unwrap_or_default();
        let all = all.into_iter().enumerate().filter(|(_, (_, out))| side.is_none_or(|s| s == *out));
        all.map(|(site, (p, _))| (Glue { object: id, site }, p)).collect()
    };
    let (starts, stops) = (ends(from, from_side), ends(to, to_side));
    let pairs = starts.iter().flat_map(|a| stops.iter().map(move |b| ((a.1[0] - b.1[0]).hypot(a.1[1] - b.1[1]), a.0, b.0)));
    let best = pairs.min_by(|a, b| a.0.total_cmp(&b.0)).ok_or("these objects have nothing to connect to there")?;
    let mut o = s.doc.new_connector(route, [[0.0; 2]; 2], [Some(best.1), Some(best.2)]);
    paint(&mut o, None, line, None);
    if let PubObjectKind::Shape(s) = &mut o.kind
        && a.flag("arrow")?.unwrap_or(false)
    {
        s.style.arrow_end = ArrowHead::Triangle;
    }
    Ok(json!({ "id": s.add_at("Connector", o) }))
}

fn insert_picture(s: &mut Session, a: &Args) -> Done {
    let path = Path::new(a.text("path")?);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut o = s.doc.new_picture(ImageBytes::new(import::read_capped(path)?), &name)?;
    o.name.clone_from(&name);
    a.get("alt_text").unwrap_or_default().clone_into(&mut o.props.alt_text);
    put(s, a, "Picture", vec![o])
}

// ---------------------------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------------------------

fn design(name: &str) -> Result<TableFormat, String> {
    let name = match name {
        "banded" => "Banded rows",
        "header" => "Header row",
        "lines" => "Lines only",
        "none" => "No borders",
        n => n,
    };
    let hit = TableFormat::ALL.iter().find(|f| same(f.1, name));
    hit.map(|f| f.0).ok_or_else(|| format!("design must be banded, header, grid, lines, contrast, first-column, plain or none, not {name}"))
}

fn insert_table(s: &mut Session, a: &Args) -> Done {
    let cells = a.get("cells").unwrap_or_default().trim_end_matches('\n').to_owned();
    let wide = cells.lines().map(|l| l.split('\t').count()).max().unwrap_or(3);
    let tall = if cells.is_empty() { 4 } else { cells.lines().count() };
    let (rows, cols) = (a.whole("rows")?.unwrap_or(tall).clamp(1, 200), a.whole("columns")?.unwrap_or(wide).clamp(1, 64));
    let look = a.get("design").map(design).transpose()?;
    let mut o = s.doc.new_table(rows, cols, [0.0, 0.0, (cols as f32 * 90.0).min(500.0), rows as f32 * 22.0]);
    if let PubObjectKind::Table(t) = &mut o.kind {
        if let Some(f) = look {
            f.apply(t, &s.doc.palette());
        }
        if !cells.is_empty() {
            t.paste_cells(0, 0, &cells);
        }
    }
    put(s, a, "Table", vec![o])
}

fn table(s: &mut Session, a: &Args, label: &str, f: impl FnOnce(&mut TableData, &ColorPalette) -> Result<(), String>) -> Done {
    let PubObjectKind::Table(t) = &object(s, a)?.kind else { return Err("that object is not a table".to_owned()) };
    let (mut t, id, p) = (t.clone(), id(s, a)?, s.doc.palette());
    f(&mut t, &p)?;
    let size = json!({ "rows": t.rows, "columns": t.cols });
    s.reveal(id);
    s.change(label, |m| {
        if let Some(PubObjectKind::Table(old)) = m.doc.find_object_mut(id).map(|o| &mut o.kind) {
            *old = t;
        }
    });
    Ok(size)
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

fn text_set(s: &mut Session, a: &Args) -> Done {
    write_text(s, a, "Type Text", |t, new| t.replace(0..t.text.len(), new))
}

fn text_append(s: &mut Session, a: &Args) -> Done {
    write_text(s, a, "Add Text", |t, new| t.replace(t.text.len()..t.text.len(), new))
}

fn write_text(s: &mut Session, a: &Args, label: &str, f: impl FnOnce(&mut TextBoxData, &str)) -> Done {
    let head = s.doc.story_head(id(s, a)?);
    let new = a.text("text")?.replace("\r\n", "\n");
    let mut o = s.doc.find_object(head).cloned().ok_or("there is no such object")?;
    if let PubObjectKind::WordArt(w) = &mut o.kind {
        let mut t = TextBoxData { text: std::mem::take(&mut w.text), ..Default::default() };
        f(&mut t, &new);
        w.text = t.text;
    } else {
        let t = text_for_typing(&mut o).ok_or("that object holds no text of its own; for a table use table.set")?;
        f(t, &new);
    }
    s.reveal(head);
    s.change(label, |m| {
        if let Some(old) = m.doc.find_object_mut(head) {
            *old = o;
        }
        m.doc.settle(head);
    });
    let left = s.doc.overflowing().iter().find(|f| s.doc.story_head(f.0) == head).map(|f| f.1);
    Ok(left.map_or(Value::Null, |n| json!({ "does_not_fit": n })))
}

fn tab_stops(list: &str) -> Result<Vec<TabStop>, String> {
    if list.trim().is_empty() || same(list.trim(), "none") {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for one in list.split(',') {
        let mut words = one.split_whitespace();
        let at = crate::args::length("tabs", words.next().unwrap_or_default())?;
        let mut stop = TabStop { at, ..TabStop::default() };
        for w in words {
            match w {
                "left" => stop.align = TabAlign::Left,
                "center" => stop.align = TabAlign::Center,
                "right" => stop.align = TabAlign::Right,
                "decimal" => stop.align = TabAlign::Decimal,
                "dots" => stop.leader = TabLeader::Dots,
                "dashes" => stop.leader = TabLeader::Dashes,
                "line" => stop.leader = TabLeader::Line,
                _ => return Err(format!("tabs: {w} is not left, center, right, decimal, dots, dashes or line")),
            }
        }
        out.push(stop);
    }
    Ok(TabStop::tidy(&out))
}

fn list_kind(v: &str) -> Result<ListKind, String> {
    let v = v.trim();
    if same(v, "none") {
        return Ok(ListKind::None);
    }
    if let Some(b) = BulletStyle::ALL.into_iter().find(|b| same(&word(b), v)) {
        return Ok(ListKind::Bullet(b));
    }
    if let Some(n) = NumberStyle::ALL.into_iter().find(|n| same(&word(n), v)) {
        return Ok(ListKind::Number(n));
    }
    let mut chars = v.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_alphanumeric() && !c.is_control() => Ok(ListKind::Bullet(BulletStyle::of_char(c))),
        _ => {
            let names = BulletStyle::ALL.iter().map(word).chain(NumberStyle::ALL.iter().map(word)).collect::<Vec<_>>().join(", ");
            Err(format!("list must be none, one sign, or one of {names}; not {v}"))
        }
    }
}

/// The effects on letters the parameters ask for, or `None` when they ask for none of it.
fn letter_look(a: &Args, p: &ColorPalette) -> Result<Option<TextLook>, String> {
    let width = a.length("outline_width")?.map_or(0.75, |w| w.clamp(0.05, 50.0));
    let shadow =
        a.get("shadow").map(|n| looks::shadow(n.trim()).ok_or_else(|| format!("there is no shadow called {n}; see list.shadows"))).transpose()?;
    let glow_size = a.length("glow_size")?.map_or(8.0, |v| v.clamp(0.0, 200.0));
    let first = a.color("color", p)?.unwrap_or(p.primary);
    let mirror = a.number("reflection")?.map(|v| (v / 100.0).clamp(0.0, 1.0)).filter(|v| *v > 0.0);
    let hollow = a.flag("hollow")?.unwrap_or(false);
    let look = TextLook {
        fill: a.color("gradient_to", p)?.map(|to| FillStyle::two_color(90.0, first, to)),
        hollow,
        // Letters without both would not be there.
        outline: a.color("outline", p)?.or(hollow.then_some(first)).map(|c| (c, width)),
        glow: a.color("glow", p)?.map(|color| Glow { color, radius: glow_size }),
        shadow,
        reflection: mirror.map(|size| (0.5, Reflection { size, ..Reflection::default() })),
        bevel: a.length("bevel_size")?.filter(|v| *v > 0.0).map(|v| Bevel { kind: BevelKind::Circle, width: v.min(50.0), height: v.min(50.0) }),
    };
    Ok((!look.is_plain() || a.flag("plain")? == Some(true)).then_some(look))
}

fn text_format(s: &mut Session, a: &Args) -> Done {
    let target = id(s, a)?;
    let p = s.doc.palette();
    let chars = CharPatch {
        font: a.get("font").map(str::to_owned),
        size: a.number("size")?.map(|n| n.clamp(1.0, 2000.0)),
        color: a.color("color", &p)?,
        highlight: a.color("highlight", &p)?,
        bold: a.flag("bold")?,
        italic: a.flag("italic")?,
        underline: a.flag("underline")?,
        strike: a.flag("strike")?,
        link: a.get("link").map(str::to_owned),
        underline_style: a.one_of("underline_style", &UnderlineStyle::ALL.map(|u| (word(u), u)))?,
        tracking: a.number("spacing")?.map(|n| n.clamp(-50.0, 200.0)),
        scale: a.number("scaling")?.map(|n| (n / 100.0).clamp(0.1, 6.0)),
        caps: a.one_of("caps", &[Caps::None, Caps::SmallCaps, Caps::AllCaps].map(|c| (word(c), c)))?,
        ligatures: a.one_of("ligatures", &Ligatures::ALL.map(|l| (word(l), l)))?,
        figures: a.one_of("figures", &Figures::ALL.map(|f| (word(f), f)))?,
        style_set: a.whole("style_set")?.map(|n| n.min(20) as u8),
        swash: a.flag("swash")?,
        alternates: a.flag("alternates")?,
        kerning: a.flag("kerning")?,
        lang: a.get("language").map(|l| l.trim().chars().take(20).collect()),
        look: letter_look(a, &p)?.map(std::sync::Arc::new),
        ..Default::default()
    };
    let chars = if chars.underline_style.is_some() && chars.underline.is_none() { CharPatch { underline: Some(true), ..chars } } else { chars };
    let list = match a.get("list") {
        None => None,
        Some(v) => Some(list_kind(v)?),
    };
    let cap = a.whole("drop_cap")?;
    let raised = a.whole("drop_cap_raised")?;
    let align = match a.get("align") {
        None => None,
        Some("left") => Some(TextAlign::Left),
        Some("center") => Some(TextAlign::Center),
        Some("right") => Some(TextAlign::Right),
        Some("justify") => Some(TextAlign::Justify),
        Some(v) => return Err(format!("align must be left, center, right or justify, not {v}")),
    };
    let paras = ParaPatch {
        align,
        line_spacing: a.number("line_spacing")?.map(|n| n.clamp(0.5, 10.0)),
        space_before: a.length("space_before")?.map(|n| n.clamp(0.0, 500.0)),
        space_after: a.length("space_after")?.map(|n| n.clamp(0.0, 500.0)),
        tabs: a.get("tabs").map(tab_stops).transpose()?,
        on_baselines: a.flag("on_baselines")?,
        list,
        number_end: a.one_of("number_end", &NumberEnd::ALL.map(|e| (word(e), e)))?,
        number_from: a.whole("number_from")?.map(|n| n.clamp(1, 1_000_000) as u32),
        level: a.whole("level")?.map(|n| n.clamp(1, 9) as u8 - 1),
        list_indent: a.length("list_indent")?.map(|n| n.clamp(0.0, 1000.0)),
        indent_left: a.length("indent_left")?.map(|n| n.clamp(0.0, 5000.0)),
        indent_right: a.length("indent_right")?.map(|n| n.clamp(0.0, 5000.0)),
        first_line: a.length("first_line")?.map(|n| n.clamp(-5000.0, 5000.0)),
        keep_next: a.flag("keep_next")?,
        keep_lines: a.flag("keep_lines")?,
        widows: a.flag("widows")?,
        next_box: a.flag("next_box")?,
        ..Default::default()
    };
    if cap.or(raised).is_some() {
        let head = s.doc.story_head(target);
        s.doc.find_object(head).and_then(text_of).ok_or("drop_cap works in text boxes and shapes")?;
        s.reveal(head);
        s.change("Drop Cap", |m| {
            let Some(t) = m.doc.find_object_mut(head).and_then(pubcraft_core::ops::text_of_mut) else { return };
            let old = t.rich.drop_cap.clone();
            let lines = cap.map_or_else(|| old.as_ref().map_or(3, |d| d.lines), |n| n.min(30) as u8);
            t.rich.drop_cap = (lines > 0).then(|| {
                let new = DropCap { lines, letters: 1, ..DropCap::default() }.like(old.as_ref());
                DropCap { raised: raised.map_or(new.raised, |r| r.min(usize::from(lines)) as u8), ..new }
            });
            m.doc.settle(head);
        });
        if chars.is_empty() && paras.is_empty() {
            return done();
        }
    }
    if chars.is_empty() && paras.is_empty() {
        return Err("say what to change, such as bold=true".to_owned());
    }
    let Some(words) = a.get("match") else {
        s.reveal(target);
        if !chars.is_empty() {
            s.format("Format Text", &chars);
        }
        if !paras.is_empty() {
            s.format_paras("Format Text", &paras);
        }
        return done();
    };
    let head = s.doc.story_head(target);
    let body = s.doc.find_object(head).and_then(text_of).map(|t| t.text.clone()).ok_or("match works in text boxes and shapes")?;
    let hits = pubcraft_core::ops::find_in(&body, words, &FindOptions { match_case: true, whole_word: false });
    if hits.is_empty() {
        return Err(format!("the object does not say \u{201c}{words}\u{201d}"));
    }
    s.reveal(head);
    s.change("Format Text", |m| {
        let Some(t) = m.doc.find_object_mut(head).and_then(pubcraft_core::ops::text_of_mut) else { return };
        for r in &hits {
            t.rich.format(r.clone(), &chars);
            if !paras.is_empty() {
                let lines = t.paragraphs_in(r.clone());
                t.rich.format_paras(lines, &paras);
            }
        }
    });
    Ok(json!({ "places": hits.len() }))
}

// ---------------------------------------------------------------------------------------------
// Mailings
// ---------------------------------------------------------------------------------------------

fn business(s: &mut Session, a: &Args) -> Done {
    s.change("Business Information", |m| {
        let b = &mut m.doc.business_info;
        for (name, to) in [
            ("organization", &mut b.organization),
            ("name", &mut b.individual),
            ("job_title", &mut b.job_title),
            ("tagline", &mut b.tagline),
            ("address", &mut b.address),
            ("phone", &mut b.phone),
            ("email", &mut b.email),
        ] {
            if let Some(v) = a.get(name) {
                v.clone_into(to);
            }
        }
    });
    done()
}

fn recipients(doc: &Publication) -> Value {
    let m = &doc.mail_merge;
    json!({ "recipients": m.rows.len(), "included": m.included().len(), "columns": m.columns, "fields": m.field_names(), "from": m.source })
}

fn field(s: &Session, a: &Args) -> Result<usize, String> {
    let want = a.text("field")?;
    let m = &s.doc.mail_merge;
    m.columns.iter().position(|c| same(c, want)).ok_or_else(|| format!("there is no field called {want}; there are {}", m.columns.join(", ")))
}

fn filter(s: &mut Session, a: &Args) -> Done {
    let c = field(s, a)?;
    let v = || a.get("value").map(str::to_owned).ok_or_else(|| "this rule needs a value".to_owned());
    let rule = match a.text("rule")? {
        "is" => FilterRule::Equals(v()?),
        "is-not" => FilterRule::NotEquals(v()?),
        "contains" => FilterRule::Contains(v()?),
        "over" => FilterRule::GreaterThan(v()?),
        "under" => FilterRule::LessThan(v()?),
        "blank" => FilterRule::IsBlank,
        "not-blank" => FilterRule::IsNotBlank,
        r => return Err(format!("rule must be is, is-not, contains, over, under, blank or not-blank, not {r}")),
    };
    s.change("Filter Recipients", |m| m.doc.mail_merge.filter(c, &rule));
    Ok(recipients(&s.doc))
}
