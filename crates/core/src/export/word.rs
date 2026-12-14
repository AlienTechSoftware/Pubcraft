//! The publication's words, tables and the objects in its text as a Word document.

use std::sync::Arc;

use craft_wordmodel as w;
use craft_wordmodel::props::{TextColor, Underline, VertAlign};

use crate::layout::{CharStyle, ParaStyle, Story};
use crate::model::*;
use crate::render::{RenderOptions, Renderer, cell_extent, table_cell};
use crate::scene::Scene;

pub(super) fn document(doc: &Publication) -> w::Document {
    let mut out = w::Document::default();
    let mut styles = w::StyleSheet::builtin();
    styles.add_default_gallery();
    out.styles = Arc::new(styles);
    out.body.clear();
    let mut writer = Writer { doc, out, lists: Vec::new() };
    for o in doc.pages.iter().flat_map(|p| &p.objects) {
        let blocks = match &o.kind {
            PubObjectKind::WordArt(a) => {
                vec![w::Block::Para(w::Paragraph::with_text(&a.text, w::CharProps { size: Some(a.font_size), ..Default::default() }))]
            }
            PubObjectKind::Table(t) => writer.table(t, o.rect_pt),
            _ => crate::ops::text_of(o).filter(|t| !t.text.trim().is_empty()).map(|t| writer.paragraphs(t)).unwrap_or_default(),
        };
        writer.out.body.extend(blocks.into_iter().map(Arc::new));
    }
    writer.out.core.title = doc.title.trim_end_matches(".pubx").to_owned();
    writer.out
}

struct Writer<'a> {
    doc: &'a Publication,
    out: w::Document,
    /// The lists made so far, by how they look.
    lists: Vec<(String, u32)>,
}

impl Writer<'_> {
    fn table(&mut self, t: &TableData, [_, _, width, height]: [f32; 4]) -> Vec<w::Block> {
        let (xs, _) = crate::render::table_grid(t, width, height);
        let (rows, cols) = (t.cells.len().min(w::table::MAX_ROWS), (xs.len() - 1).min(w::table::MAX_COLS));
        if rows == 0 || cols == 0 {
            return Vec::new();
        }
        let mut out = w::table::Table::new(rows, cols, width.max(20.0));
        out.grid = xs.windows(2).take(cols).map(|p| (p[1] - p[0]).max(6.0)).collect();
        for r in 0..rows {
            let mut cells = Vec::new();
            let mut c = 0;
            while c < cols {
                // The cell of a merge that shows: the one above or to the left of it, or itself.
                let home = (0..=r).rev().flat_map(|r0| (0..=c).rev().map(move |c0| (r0, c0))).find_map(|(r0, c0)| {
                    let (r1, c1) = cell_extent(t, r0, c0, t.cells.len(), xs.len() - 1)?;
                    (r1 > r && c1 > c).then_some((r0, c0, r1, c1))
                });
                let (r0, c0, r1, c1) = home.unwrap_or((r, c, r + 1, c + 1));
                let mut cell = w::table::Cell::empty();
                cell.props.span = (c1.min(cols) - c) as u32;
                cell.props.width = Some(xs[c1.min(cols)] - xs[c]);
                cell.props.vmerge = match (r1 - r0 > 1, r == r0) {
                    (false, _) => w::props::VMerge::None,
                    (true, true) => w::props::VMerge::Restart,
                    (true, false) => w::props::VMerge::Continue,
                };
                let style = t.layout.cells.iter().find(|s| (s.0, s.1) == (r0, c0)).map(|s| &s.2);
                let header = t.header_row && r0 == 0;
                let fill = style.and_then(|s| s.fill).unwrap_or(if header { t.header_fill } else { [0; 4] });
                cell.props.shading = (fill[3] > 0).then_some(w::Rgb(fill[0], fill[1], fill[2]));
                if r == r0
                    && let Some(tb) = table_cell(t, r0, c0)
                {
                    cell.blocks = self.paragraphs(&tb).into_iter().map(Arc::new).collect();
                }
                cells.push(cell);
                c = c1.max(c + 1);
                debug_assert!(c0 <= c);
            }
            out.rows[r].cells = cells;
        }
        // Word joins tables that touch.
        vec![w::Block::Table(out), w::Block::Para(w::Paragraph::new())]
    }

    fn paragraphs(&mut self, t: &TextBoxData) -> Vec<w::Block> {
        let story = Story::of_box(t);
        let mut out = Vec::new();
        let mut at = 0;
        for (i, line) in t.text.split('\n').enumerate() {
            let mut p = w::Paragraph::new();
            let st = story.para_style(i);
            self.paragraph(&st, &story.style_at(at), &mut p.props);
            if let Some(d) = t.rich.drop_cap.as_ref().filter(|_| i == 0) {
                p.props.drop_cap = Some(d.lines.clamp(2, 10));
                p.props.drop_cap_font.clone_from(&d.font);
            }
            // Runs change where a span begins or ends.
            let mut cuts = vec![at, at + line.len()];
            cuts.extend(t.rich.spans.iter().flat_map(|s| [s.start, s.end]).filter(|c| *c > at && *c < at + line.len()));
            cuts.sort_unstable();
            cuts.dedup();
            for c in cuts.windows(2) {
                let Some(piece) = t.text.get(c[0]..c[1]) else { continue };
                let cs = story.style_at(c[0]);
                let props = letters(&cs);
                if let Some(o) = &cs.object {
                    if let Some(o) = self.object(o) {
                        p.push_object(o, &props);
                    }
                    continue;
                }
                let text = piece.replace('\u{2028}', "\n").replace(w::para::OBJ, "");
                p.runs.push(w::Run { len: text.len(), props });
                p.text.push_str(&text);
            }
            at += line.len() + 1;
            out.push(w::Block::Para(p));
        }
        out
    }

    fn paragraph(&mut self, st: &ParaStyle, cs: &CharStyle, p: &mut w::ParaProps) {
        p.align = Some(match st.align {
            TextAlign::Left => w::Align::Left,
            TextAlign::Center => w::Align::Center,
            TextAlign::Right => w::Align::Right,
            TextAlign::Justify => w::Align::Justify,
        });
        (p.space_before, p.space_after) = (Some(st.space_before), Some(st.space_after));
        (p.indent_left, p.indent_right) = (Some(st.indent_left), Some(st.indent_right));
        p.indent_first = Some(st.first_line);
        p.line_spacing = Some(w::props::LineSpacing::Multiple((st.line_spacing / 1.2).clamp(0.1, 20.0)));
        let on = |b: bool| b.then_some(true);
        (p.keep_next, p.keep_lines, p.widow_control) = (on(st.keep_next), on(st.keep_lines), Some(st.widows));
        p.tabs = (!st.tabs.is_empty()).then(|| st.tabs.iter().map(tab_stop).collect());
        if let Some(num) = self.list(st, cs.size) {
            p.numbering = Some(w::props::NumRef { num, level: st.level.min(8) });
            (p.indent_left, p.indent_first) = (None, None);
        }
    }

    /// The Word list for a paragraph's bullet or number.
    fn list(&mut self, st: &ParaStyle, size: f32) -> Option<u32> {
        use w::section::NumFormat as F;
        let (format, sign) = match st.list {
            ListKind::None => return None,
            ListKind::Bullet(b) => (F::Bullet, b.glyph()),
            ListKind::Number(n) => {
                let format = match n {
                    NumberStyle::Decimal | NumberStyle::DecimalParen => F::Decimal,
                    NumberStyle::LowerAlpha => F::LowerLetter,
                    NumberStyle::UpperAlpha => F::UpperLetter,
                    NumberStyle::LowerRoman => F::LowerRoman,
                    NumberStyle::UpperRoman => F::UpperRoman,
                    NumberStyle::LeadingZero => F::DecimalZero,
                    NumberStyle::Ordinal => F::Ordinal,
                    NumberStyle::Words => F::CardinalText,
                    NumberStyle::OrdinalWords => F::OrdinalText,
                };
                let paren = n == NumberStyle::DecimalParen;
                (format, st.number_end.unwrap_or(if paren { NumberEnd::Paren } else { NumberEnd::Period }).around("%"))
            }
        };
        let hang = if st.list_indent > 0.0 { st.list_indent } else { size * 1.5 };
        let look = format!("{format:?} {sign} {hang} {} {:?}", st.indent_left, st.number_from);
        if let Some(l) = self.lists.iter().find(|l| l.0 == look) {
            return Some(l.1);
        }
        let levels = (1..=9)
            .map(|n| w::numbering::Level {
                start: st.number_from.unwrap_or(1),
                format,
                text: sign.replace('%', &format!("%{n}")),
                indent: st.indent_left + hang * n as f32,
                hanging: hang,
                chr: w::CharProps { size: Some(size * st.bullet_scale), ..Default::default() },
                ..Default::default()
            })
            .collect();
        let id = Arc::make_mut(&mut self.out.numbering).try_add_levels(None, levels).ok()?;
        self.lists.push((look, id));
        Some(id)
    }

    /// An object in the text, as the picture of it.
    fn object(&mut self, o: &Inline) -> Option<w::para::InlineObject> {
        let [x, y] = o.size();
        let half = o.object.half_outline();
        let mut alone = o.object.clone();
        (alone.rect_pt[0], alone.rect_pt[1]) = (half, half);
        let size = [x + 2.0 * half, y + 2.0 * half];
        let nodes = Renderer::new(self.doc, RenderOptions::default()).object(&alone, 0, &[]);
        let png = super::scene_image(&Scene { size, nodes }, 200.0, super::ImageKind::Png, true).ok()?;
        let media = self.out.add_media(png, "png");
        let float = match o.place {
            InlinePlace::Line => w::para::Float::default(),
            side => w::para::Float {
                wrap: w::para::Wrap::Square,
                h_align: Some(if side == InlinePlace::Left { w::para::FloatAlign::Start } else { w::para::FloatAlign::End }),
                ..Default::default()
            },
        };
        Some(w::para::InlineObject::Image {
            media,
            w: size[0],
            h: size[1],
            alt: o.object.props.alt_text.clone(),
            float,
            crop: [0.0; 4],
            fx: Default::default(),
            ole: None,
        })
    }
}

fn letters(cs: &CharStyle) -> w::CharProps {
    let on = |b: bool| b.then_some(true);
    let effect = |e: TextEffect| on(cs.effect == e);
    w::CharProps {
        font: Some(crate::layout::resolve_face(&cs.font, false, false).family.clone()).filter(|f| !f.is_empty()),
        size: Some(cs.size),
        bold: on(cs.bold),
        italic: on(cs.italic),
        underline: cs.underline.then_some(match cs.underline_style {
            UnderlineStyle::Single => Underline::Single,
            UnderlineStyle::Words => Underline::Words,
            UnderlineStyle::Double => Underline::Double,
            UnderlineStyle::Thick => Underline::Thick,
            UnderlineStyle::Dotted | UnderlineStyle::DottedHeavy => Underline::Dotted,
            UnderlineStyle::Dash | UnderlineStyle::DashHeavy | UnderlineStyle::DashLong | UnderlineStyle::DashLongHeavy => Underline::Dash,
            UnderlineStyle::DotDash | UnderlineStyle::DotDashHeavy => Underline::DotDash,
            UnderlineStyle::DotDotDash | UnderlineStyle::DotDotDashHeavy => Underline::DotDotDash,
            UnderlineStyle::Wavy | UnderlineStyle::WavyHeavy => Underline::Wave,
            UnderlineStyle::WavyDouble => Underline::DoubleWave,
        }),
        strike: on(cs.strike),
        color: Some(TextColor::Rgb(w::Rgb(cs.color[0], cs.color[1], cs.color[2]))),
        shading: cs.highlight.map(|h| w::Rgb(h[0], h[1], h[2])),
        vert_align: match cs.baseline {
            Baseline::Normal => None,
            Baseline::Superscript => Some(VertAlign::Superscript),
            Baseline::Subscript => Some(VertAlign::Subscript),
        },
        caps: on(cs.caps == Caps::AllCaps),
        small_caps: on(cs.caps == Caps::SmallCaps),
        spacing: (cs.tracking.abs() > 0.001).then_some(cs.tracking),
        scale: ((cs.scale - 1.0).abs() > 0.001).then_some(cs.scale * 100.0),
        shadow: effect(TextEffect::Shadow),
        outline: effect(TextEffect::Outline),
        emboss: effect(TextEffect::Emboss),
        engrave: effect(TextEffect::Engrave),
        ligatures: (cs.ligatures != Ligatures::Standard).then(|| w::props::Ligatures {
            standard: cs.ligatures != Ligatures::None,
            contextual: cs.ligatures != Ligatures::None,
            historical: matches!(cs.ligatures, Ligatures::Historical | Ligatures::All),
            discretional: matches!(cs.ligatures, Ligatures::Discretionary | Ligatures::All),
        }),
        lang: Some(cs.lang.clone()).filter(|l| !l.is_empty()),
        link: cs.link.clone().filter(|l| l.contains(':')),
        ..Default::default()
    }
}

fn tab_stop(t: &TabStop) -> w::props::TabStop {
    use w::props::{TabAlign as A, TabLeader as L};
    w::props::TabStop {
        pos: t.at,
        align: match t.align {
            TabAlign::Left => A::Left,
            TabAlign::Center => A::Center,
            TabAlign::Right => A::Right,
            TabAlign::Decimal => A::Decimal,
        },
        leader: match t.leader {
            TabLeader::None => L::None,
            TabLeader::Dots => L::Dot,
            TabLeader::Dashes => L::Hyphen,
            TabLeader::Line => L::Underscore,
        },
    }
}
