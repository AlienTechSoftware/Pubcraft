//! Formatting whole objects, text styles, the format painter and font schemes.

use crate::layout::{CharStyle, ParaStyle, Story};
use crate::model::*;
use crate::ops::{text_of, text_of_mut};

impl TextBoxData {
    /// Format all of the text, and what is typed into it later.
    pub fn format_all(&mut self, p: &CharPatch) {
        self.rich.base = self.rich.base.merged(p);
        for s in &mut self.rich.spans {
            s.fmt = s.fmt.merged(p);
        }
    }

    pub fn format_all_paras(&mut self, p: &ParaPatch) {
        self.rich.base_para = self.rich.base_para.merged(p);
        for q in &mut self.rich.paras {
            *q = q.merged(p);
        }
    }

    /// Back to the look of plain new text.
    pub fn clear_all(&mut self) {
        self.rich.spans.clear();
        self.rich.paras.clear();
        self.rich.base = CharPatch::default();
        self.rich.base_para = ParaPatch::default();
        (self.bold, self.italic, self.underline, self.strikethrough, self.bulleted) = (false, false, false, false, false);
    }

    /// What every character of the box has in common is not worked out; this is the look of its
    /// first one.
    pub fn first_style(&self) -> (CharStyle, ParaStyle) {
        let s = Story::of_box(self);
        (s.style_at(0), s.para_style(0))
    }
}

/// A named look for paragraphs.
pub fn built_in_styles(doc: &Publication) -> Vec<NamedStyle> {
    let (p, (head, body)) = (doc.palette(), doc.scheme_fonts());
    let style = |name: &str, font: &String, size: f32, bold: bool, italic: bool, color: Rgba, before: f32, after: f32| NamedStyle {
        name: name.to_owned(),
        chars: CharPatch {
            font: Some(font.clone()),
            size: Some(size),
            bold: Some(bold),
            italic: Some(italic),
            underline: Some(false),
            color: Some(color),
            caps: Some(Caps::None),
            tracking: Some(0.0),
            ..Default::default()
        },
        para: ParaPatch {
            align: Some(TextAlign::Left),
            line_spacing: Some(1.2),
            space_before: Some(before),
            space_after: Some(after),
            indent_left: Some(0.0),
            first_line: Some(0.0),
            list: Some(ListKind::None),
            ..Default::default()
        },
    };
    let mut quote = style("Quote", &body, 13.0, false, true, p.secondary, 6.0, 6.0);
    (quote.para.align, quote.para.indent_left, quote.para.indent_right) = (Some(TextAlign::Center), Some(18.0), Some(18.0));
    let mut list = style("List Bullet", &body, 11.0, false, false, p.text_dark, 0.0, 2.0);
    (list.para.list, list.para.indent_left) = (Some(ListKind::Bullet(BulletStyle::Disc)), Some(0.0));
    let mut org = style("Organization Name", &head, 12.0, true, false, p.primary, 0.0, 0.0);
    org.chars.caps = Some(Caps::SmallCaps);
    vec![
        style("Normal", &body, 11.0, false, false, p.text_dark, 0.0, 6.0),
        style("No Spacing", &body, 11.0, false, false, p.text_dark, 0.0, 0.0),
        style("Title", &head, 36.0, true, false, p.primary, 0.0, 6.0),
        style("Subtitle", &head, 16.0, false, false, p.muted, 0.0, 6.0),
        style("Heading 1", &head, 20.0, true, false, p.primary, 12.0, 4.0),
        style("Heading 2", &head, 15.0, true, false, p.secondary, 8.0, 3.0),
        style("Heading 3", &head, 12.0, true, true, p.secondary, 6.0, 2.0),
        style("Accent Text", &body, 11.0, true, false, p.accent1, 0.0, 6.0),
        quote,
        style("Caption", &body, 9.0, false, true, p.muted, 2.0, 2.0),
        list,
        org,
    ]
}

/// What the format painter carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Brush {
    pub chars: Option<CharPatch>,
    pub para: Option<ParaPatch>,
    look: Option<Look>,
}

#[derive(Clone, Debug, PartialEq)]
enum Look {
    Box { fill: Rgba, stroke: Rgba, width: f32, props: Box<ObjectProps> },
    Shape { fill: Rgba, fill_end: Option<Rgba>, stroke: Rgba, width: f32, style: Box<ShapeStyle>, props: Box<ObjectProps> },
    Picture { border: Rgba, width: f32, edit: Box<PictureEdit>, props: Box<ObjectProps> },
    Table { table: Box<TableData> },
    WordArt { fill: Rgba, outline: Rgba, style: Box<WordArtStyle> },
}

/// All of a style, as a patch that sets every field.
pub fn whole_patch(s: &CharStyle) -> CharPatch {
    CharPatch {
        font: Some(s.font.clone()),
        size: Some(s.size),
        bold: Some(s.bold),
        italic: Some(s.italic),
        underline: Some(s.underline),
        strike: Some(s.strike),
        color: Some(s.color),
        highlight: Some(s.highlight.unwrap_or([0; 4])),
        baseline: Some(s.baseline),
        caps: Some(s.caps),
        tracking: Some(s.tracking),
        scale: Some(s.scale),
        effect: Some(s.effect),
        look: Some(s.look.clone().unwrap_or_default()),
        // A link belongs to its words.
        link: None,
        underline_style: Some(s.underline_style),
        ligatures: Some(s.ligatures),
        figures: Some(s.figures),
        style_set: Some(s.style_set),
        swash: Some(s.swash),
        alternates: Some(s.alternates),
        kerning: Some(s.kerning),
        lang: Some(s.lang.clone()),
        object: None,
    }
}

pub fn whole_para(s: &ParaStyle) -> ParaPatch {
    ParaPatch {
        align: Some(s.align),
        line_spacing: Some(s.line_spacing),
        space_before: Some(s.space_before),
        space_after: Some(s.space_after),
        indent_left: Some(s.indent_left),
        indent_right: Some(s.indent_right),
        first_line: Some(s.first_line),
        list: Some(s.list),
        level: Some(s.level),
        number_from: None,
        number_end: s.number_end,
        list_indent: Some(s.list_indent),
        bullet_scale: Some(s.bullet_scale),
        tabs: Some(s.tabs.clone()),
        on_baselines: Some(s.on_baselines),
        keep_next: Some(s.keep_next),
        keep_lines: Some(s.keep_lines),
        widows: Some(s.widows),
        next_box: Some(s.next_box),
    }
}

/// The part of an object's props that is its look and not its place in the document.
fn painted(p: &ObjectProps) -> Box<ObjectProps> {
    Box::new(ObjectProps { link: None, bookmark: None, wrap_points: None, alt_text: String::new(), flip_h: false, flip_v: false, ..p.clone() })
}

fn put(to: &mut ObjectProps, from: &ObjectProps) {
    let mine = std::mem::take(to);
    *to = ObjectProps {
        link: mine.link,
        bookmark: mine.bookmark,
        wrap_points: mine.wrap_points,
        alt_text: mine.alt_text,
        flip_h: mine.flip_h,
        flip_v: mine.flip_v,
        ..from.clone()
    };
}

impl Brush {
    /// The look of text only.
    pub fn of_text(c: &CharStyle, p: &ParaStyle) -> Self {
        Self { chars: Some(whole_patch(c)), para: Some(whole_para(p)), look: None }
    }

    /// The look of an object, its text included.
    pub fn of_object(o: &PubObject) -> Self {
        let text = text_of(o).map(TextBoxData::first_style);
        let look = match &o.kind {
            PubObjectKind::TextBox(t) => Some(Look::Box { fill: t.fill, stroke: t.stroke, width: t.stroke_width, props: painted(&o.props) }),
            PubObjectKind::Shape(s) => Some(Look::Shape {
                fill: s.fill,
                fill_end: s.fill_end,
                stroke: s.stroke,
                width: s.stroke_width,
                style: Box::new(ShapeStyle { text: None, preset: None, path: None, connector: None, adjust: Vec::new(), ..s.style.clone() }),
                props: painted(&o.props),
            }),
            PubObjectKind::Picture(p) => Some(Look::Picture {
                border: p.border_color,
                width: p.border_width,
                edit: Box::new(PictureEdit { crop: [0.0; 4], source: None, transparent: None, ..p.edit.clone() }),
                props: painted(&o.props),
            }),
            PubObjectKind::Table(t) => Some(Look::Table { table: Box::new(TableData { cells: Vec::new(), ..t.clone() }) }),
            PubObjectKind::WordArt(w) => Some(Look::WordArt { fill: w.fill, outline: w.outline, style: Box::new(w.style.clone()) }),
            PubObjectKind::BuildingBlock(_) => None,
        };
        Self { chars: text.as_ref().map(|t| whole_patch(&t.0)), para: text.as_ref().map(|t| whole_para(&t.1)), look }
    }

    /// Give `o` this look, as far as it has the parts.
    pub fn paint(&self, o: &mut PubObject) {
        if o.locked {
            return;
        }
        if let Some(t) = text_of_mut(o) {
            self.chars.iter().for_each(|c| t.format_all(c));
            self.para.iter().for_each(|p| t.format_all_paras(p));
        }
        match (&self.look, &mut o.kind) {
            (Some(Look::Box { fill, stroke, width, props }), PubObjectKind::TextBox(t)) => {
                (t.fill, t.stroke, t.stroke_width) = (*fill, *stroke, *width);
                put(&mut o.props, props);
            }
            (Some(Look::Box { fill, stroke, width, .. }), PubObjectKind::Shape(s)) => {
                (s.fill, s.fill_end, s.stroke, s.stroke_width, s.style.fill) = (*fill, None, *stroke, *width, None);
            }
            (Some(Look::Shape { fill, stroke, width, .. }), PubObjectKind::TextBox(t)) => {
                (t.fill, t.stroke, t.stroke_width) = (*fill, *stroke, *width);
            }
            (Some(Look::Shape { fill, fill_end, stroke, width, style, props }), PubObjectKind::Shape(s)) => {
                (s.fill, s.fill_end, s.stroke, s.stroke_width) = (*fill, *fill_end, *stroke, *width);
                let mine = std::mem::take(&mut s.style);
                s.style = ShapeStyle {
                    preset: mine.preset,
                    path: mine.path,
                    connector: mine.connector,
                    adjust: mine.adjust,
                    text: mine.text,
                    ..(**style).clone()
                };
                put(&mut o.props, props);
            }
            (Some(Look::Picture { border, width, edit, props }), PubObjectKind::Picture(p)) => {
                (p.border_color, p.border_width) = (*border, *width);
                let mine = std::mem::take(&mut p.edit);
                p.edit = PictureEdit { crop: mine.crop, source: mine.source, transparent: mine.transparent, ..(**edit).clone() };
                put(&mut o.props, props);
            }
            (Some(Look::Table { table }), PubObjectKind::Table(t)) => {
                (t.header_row, t.header_fill, t.stripe_fill) = (table.header_row, table.header_fill, table.stripe_fill);
                (t.border_color, t.border_width, t.font_size) = (table.border_color, table.border_width, table.font_size);
                (t.layout.font, t.layout.text_color) = (table.layout.font.clone(), table.layout.text_color);
            }
            (Some(Look::WordArt { fill, outline, style }), PubObjectKind::WordArt(w)) => {
                (w.fill, w.outline, w.style) = (*fill, *outline, (**style).clone());
            }
            _ => {}
        }
    }
}

/// Heading and body fonts that go together, under the names Publisher's gallery uses.
pub const FONT_SCHEMES: [(&str, &str); 18] = [
    ("Office", "Calibri / Cambria"),
    ("Office Classic", "Arial / Times New Roman"),
    ("Office Modern", "Calibri / Calibri"),
    ("Apex", "Lucida Sans / Book Antiqua"),
    ("Aspect", "Verdana / Verdana"),
    ("Civic", "Georgia / Georgia"),
    ("Concourse", "Lucida Sans Unicode / Lucida Sans Unicode"),
    ("Equity", "Franklin Gothic Book / Perpetua"),
    ("Flow", "Calibri / Constantia"),
    ("Foundry", "Rockwell / Rockwell"),
    ("Median", "Tw Cen MT / Tw Cen MT"),
    ("Metro", "Consolas / Corbel"),
    ("Module", "Corbel / Corbel"),
    ("Opulent", "Trebuchet MS / Trebuchet MS"),
    ("Paper", "Constantia / Constantia"),
    ("Archival", "Cambria / Cambria"),
    ("Binary", "Arial / Arial"),
    ("Typewriter", "Courier New / Courier New"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    fn bold() -> CharPatch {
        CharPatch { bold: Some(true), ..Default::default() }
    }

    #[test]
    fn whole_boxes_format_over_their_spans() {
        let mut t = TextBoxData { text: "one two".into(), ..Default::default() };
        t.rich.format(0..3, &CharPatch { bold: Some(false), italic: Some(true), ..Default::default() });
        t.format_all(&bold());
        let (c, _) = t.first_style();
        assert!(c.bold && c.italic);
        assert!(Story::of_box(&t).style_at(5).bold);
        t.rich.format_paras(0..1, &ParaPatch { align: Some(TextAlign::Right), ..Default::default() });
        t.format_all_paras(&ParaPatch { align: Some(TextAlign::Center), ..Default::default() });
        assert_eq!(t.first_style().1.align, TextAlign::Center);
        t.clear_all();
        assert_eq!(t.first_style().1.align, TextAlign::Left);
        assert!(!t.first_style().0.italic);
    }

    #[test]
    fn the_brush_keeps_the_shape_and_its_words() {
        let mut from = blocks::rectangle([0.0; 4], [1, 2, 3, 255], [4, 5, 6, 255], 3.0);
        from.props.shadow = Some(Shadow::default());
        from.props.alt_text = "first".into();
        let mut to = blocks::rectangle([0.0; 4], [9, 9, 9, 255], [0; 4], 0.0);
        if let PubObjectKind::Shape(s) = &mut to.kind {
            s.style.preset = Some("star5".into());
            s.style.text = Some(Box::new(TextBoxData { text: "Hi".into(), ..Default::default() }));
        }
        to.props.alt_text = "second".into();
        Brush::of_object(&from).paint(&mut to);
        let PubObjectKind::Shape(s) = &to.kind else { unreachable!() };
        assert_eq!((s.fill, s.stroke_width, s.style.preset.as_deref()), ([1, 2, 3, 255], 3.0, Some("star5")));
        assert_eq!(s.style.text.as_ref().unwrap().text, "Hi");
        assert!(to.props.shadow.is_some() && to.props.alt_text == "second");
    }

    #[test]
    fn styles_use_the_publications_fonts_and_colours() {
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        d.set_font_scheme("Arial / Georgia");
        let s = built_in_styles(&d);
        let h = s.iter().find(|s| s.name == "Heading 1").unwrap();
        assert_eq!((h.chars.font.as_deref(), h.chars.color), (Some("Arial"), Some(d.palette().primary)));
        for (name, pair) in FONT_SCHEMES {
            assert!(pair.contains(" / "), "{name}");
        }
    }
}
