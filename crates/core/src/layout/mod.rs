//! Text composition: a story of formatted text flowed through one or more frames.
//!
//! The result holds positioned glyphs, so the canvas, the PDF and the pictures Pubcraft writes all
//! break lines in the same places. Lengths are points, y grows downwards, and every position is in
//! the coordinates of the frame a line sits in.

use std::ops::Range;
use std::sync::Arc;

use craft_typeset::bidi::{Direction, Paragraph};
use craft_typeset::hyphen::{Lang, Limits, hyphen_points_in};
use craft_typeset::segment::{Options as BreakOptions, emergency_breaks, line_breaks};
use pubcraft_fonts::{FontDb, FontFace, ShapeParams, ShapedGlyph, shape_range};

use crate::model::{PubObject, Publication, TextAlign, TextBoxData};
use crate::props::{
    Baseline, BulletStyle, Caps, CharPatch, DropCap, Figures, Inline, InlinePlace, Ligatures, ListKind, NumberEnd, OBJECT, ParaPatch, Rgba, RichText,
    TabAlign, TabLeader, TabStop, TextEffect, TextFit, TextFlowDirection, TextLook, UnderlineStyle, VAlign, WrapSide,
};

/// Longest story laid out, in bytes. A publication file can claim any length; past this the rest
/// counts as overflow.
pub const MAX_STORY: usize = 4 << 20;
/// Narrowest space beside a wrapped object that still gets text.
const MIN_SEGMENT: f32 = 22.0;
/// The same where lines are set as Publisher does.
const MIN_SEGMENT_PUBLISHER: f32 = 8.0;
/// Where tabs stop past the paragraph's own stops.
const TAB_STOP: f32 = 36.0;
const SCRIPT_SIZE: f32 = 0.62;
const SMALL_CAPS_SIZE: f32 = 0.8;

/// Character formatting with nothing left open.
#[derive(Clone, Debug, PartialEq)]
pub struct CharStyle {
    pub font: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Rgba,
    pub highlight: Option<Rgba>,
    pub baseline: Baseline,
    pub caps: Caps,
    pub tracking: f32,
    pub scale: f32,
    pub effect: TextEffect,
    pub look: Option<Arc<TextLook>>,
    pub link: Option<String>,
    pub underline_style: UnderlineStyle,
    pub ligatures: Ligatures,
    pub figures: Figures,
    pub style_set: u8,
    pub swash: bool,
    pub alternates: bool,
    pub kerning: bool,
    /// The language of the words; empty for the publication's.
    pub lang: String,
    /// The object that stands here in place of a letter.
    pub object: Option<Inline>,
}

impl Default for CharStyle {
    fn default() -> Self {
        Self {
            font: "Sans".to_owned(),
            size: 12.0,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            color: [0, 0, 0, 255],
            highlight: None,
            baseline: Baseline::Normal,
            caps: Caps::None,
            tracking: 0.0,
            scale: 1.0,
            effect: TextEffect::None,
            look: None,
            link: None,
            underline_style: UnderlineStyle::Single,
            ligatures: Ligatures::Standard,
            figures: Figures::Default,
            style_set: 0,
            swash: false,
            alternates: false,
            kerning: true,
            lang: String::new(),
            object: None,
        }
    }
}

impl CharStyle {
    #[must_use]
    pub fn patched(&self, p: &CharPatch) -> Self {
        Self {
            font: p.font.clone().unwrap_or_else(|| self.font.clone()),
            size: p.size.unwrap_or(self.size),
            bold: p.bold.unwrap_or(self.bold),
            italic: p.italic.unwrap_or(self.italic),
            underline: p.underline.unwrap_or(self.underline),
            strike: p.strike.unwrap_or(self.strike),
            color: p.color.unwrap_or(self.color),
            highlight: p.highlight.map_or(self.highlight, |c| (c[3] > 0).then_some(c)),
            baseline: p.baseline.unwrap_or(self.baseline),
            caps: p.caps.unwrap_or(self.caps),
            tracking: p.tracking.unwrap_or(self.tracking),
            scale: p.scale.unwrap_or(self.scale),
            effect: p.effect.unwrap_or(self.effect),
            look: p.look.clone().or_else(|| self.look.clone()).filter(|l| !l.is_plain()),
            link: match &p.link {
                Some(l) if l.is_empty() => None,
                Some(l) => Some(l.clone()),
                None => self.link.clone(),
            },
            underline_style: p.underline_style.unwrap_or(self.underline_style),
            ligatures: p.ligatures.unwrap_or(self.ligatures),
            figures: p.figures.unwrap_or(self.figures),
            style_set: p.style_set.unwrap_or(self.style_set),
            swash: p.swash.unwrap_or(self.swash),
            alternates: p.alternates.unwrap_or(self.alternates),
            kerning: p.kerning.unwrap_or(self.kerning),
            lang: p.lang.clone().unwrap_or_else(|| self.lang.clone()),
            object: p.object.clone(),
        }
    }

    /// What the font is asked for beyond its usual letters.
    fn features(&self) -> Vec<pubcraft_fonts::Feature> {
        let mut tags: Vec<&str> = match self.ligatures {
            Ligatures::None => vec!["-liga", "-clig"],
            Ligatures::Standard => Vec::new(),
            Ligatures::Discretionary => vec!["dlig"],
            Ligatures::Historical => vec!["hlig"],
            Ligatures::All => vec!["dlig", "hlig"],
        };
        tags.extend(match self.figures {
            Figures::Default => &[][..],
            Figures::ProportionalLining => &["lnum", "pnum"],
            Figures::TabularLining => &["lnum", "tnum"],
            Figures::ProportionalOldStyle => &["onum", "pnum"],
            Figures::TabularOldStyle => &["onum", "tnum"],
        });
        if self.swash {
            tags.extend(["swsh", "cswh"]);
        }
        if self.alternates {
            tags.push("salt");
        }
        if !self.kerning {
            tags.push("-kern");
        }
        let set = (1..=20).contains(&self.style_set).then(|| format!("ss{:02}", self.style_set));
        tags.into_iter().chain(set.as_deref()).filter_map(pubcraft_fonts::feature).collect()
    }

    pub fn of_box(tb: &TextBoxData) -> Self {
        Self {
            font: tb.font_family.clone(),
            size: tb.font_size,
            bold: tb.bold,
            italic: tb.italic,
            underline: tb.underline,
            strike: tb.strikethrough,
            color: tb.color,
            ..Self::default()
        }
        .patched(&tb.rich.base)
    }

    fn finite(mut self, shrink: f32) -> Self {
        let ok = |v: f32, d: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.size = ok(self.size * shrink, 12.0, 0.5, 2000.0);
        self.tracking = ok(self.tracking, 0.0, -50.0, 200.0);
        self.scale = ok(self.scale, 1.0, 0.1, 6.0);
        self
    }
}

/// The face a family name is drawn with. "Sans", "Serif" and "Mono" are what Pubcraft 0.1 files
/// name their fonts.
pub fn resolve_face(family: &str, bold: bool, italic: bool) -> Arc<FontFace> {
    let family = match family {
        "" | "Sans" => pubcraft_fonts::DEFAULT_FAMILY,
        "Serif" => "Cambria",
        "Mono" | "Monospace" => "Liberation Mono",
        "Display" => "Cambria",
        f => f,
    };
    let style = match (bold, italic) {
        (false, false) => "Regular",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (true, true) => "Bold Italic",
    };
    FontDb::global().document_face(family, style)
}

/// What `c` stands for where `font` is one of the fonts that have signs in place of letters: the
/// sign where `face` is that font, and the character of the same look where it is another.
fn symbol(font: &str, face: &FontFace, c: char) -> char {
    if !craft_math::symbol_fonts::is_symbol_font(font) {
        return c;
    }
    let own = match u32::from(c) {
        n @ 0x20..=0xff => char::from_u32(0xf000 + n).unwrap_or(c),
        _ => c,
    };
    if face.covers(own) { own } else { craft_math::symbol_fonts::symbol_char(font, c).unwrap_or(c) }
}

/// Paragraph formatting with nothing left open.
#[derive(Clone, Debug, PartialEq)]
pub struct ParaStyle {
    pub align: TextAlign,
    pub line_spacing: f32,
    pub space_before: f32,
    pub space_after: f32,
    pub indent_left: f32,
    pub indent_right: f32,
    pub first_line: f32,
    pub list: ListKind,
    pub level: u8,
    pub number_from: Option<u32>,
    pub number_end: Option<NumberEnd>,
    pub list_indent: f32,
    pub bullet_scale: f32,
    pub tabs: Vec<TabStop>,
    pub on_baselines: bool,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub widows: bool,
    pub next_box: bool,
}

impl Default for ParaStyle {
    fn default() -> Self {
        Self {
            align: TextAlign::Left,
            line_spacing: 1.2,
            space_before: 0.0,
            space_after: 0.0,
            indent_left: 0.0,
            indent_right: 0.0,
            first_line: 0.0,
            list: ListKind::None,
            level: 0,
            number_from: None,
            number_end: None,
            list_indent: 0.0,
            bullet_scale: 1.0,
            tabs: Vec::new(),
            on_baselines: false,
            keep_next: false,
            keep_lines: false,
            widows: false,
            next_box: false,
        }
    }
}

impl ParaStyle {
    #[must_use]
    pub fn patched(&self, p: &ParaPatch) -> Self {
        Self {
            align: p.align.unwrap_or(self.align),
            line_spacing: p.line_spacing.unwrap_or(self.line_spacing),
            space_before: p.space_before.unwrap_or(self.space_before),
            space_after: p.space_after.unwrap_or(self.space_after),
            indent_left: p.indent_left.unwrap_or(self.indent_left),
            indent_right: p.indent_right.unwrap_or(self.indent_right),
            first_line: p.first_line.unwrap_or(self.first_line),
            list: p.list.unwrap_or(self.list),
            level: p.level.unwrap_or(self.level),
            number_from: p.number_from.or(self.number_from),
            number_end: p.number_end.or(self.number_end),
            list_indent: p.list_indent.unwrap_or(self.list_indent),
            bullet_scale: p.bullet_scale.unwrap_or(self.bullet_scale),
            tabs: p.tabs.clone().unwrap_or_else(|| self.tabs.clone()),
            on_baselines: p.on_baselines.unwrap_or(self.on_baselines),
            keep_next: p.keep_next.unwrap_or(self.keep_next),
            keep_lines: p.keep_lines.unwrap_or(self.keep_lines),
            widows: p.widows.unwrap_or(self.widows),
            next_box: p.next_box.unwrap_or(self.next_box),
        }
    }

    pub fn of_box(tb: &TextBoxData) -> Self {
        Self {
            align: tb.align,
            line_spacing: tb.line_spacing,
            list: if tb.bulleted { ListKind::Bullet(BulletStyle::Disc) } else { ListKind::None },
            ..Self::default()
        }
        .patched(&tb.rich.base_para)
    }

    fn finite(mut self) -> Self {
        let ok = |v: f32, d: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.line_spacing = ok(self.line_spacing, 1.2, 0.5, 10.0);
        self.space_before = ok(self.space_before, 0.0, 0.0, 1000.0);
        self.space_after = ok(self.space_after, 0.0, 0.0, 1000.0);
        self.indent_left = ok(self.indent_left, 0.0, 0.0, 2000.0);
        self.indent_right = ok(self.indent_right, 0.0, 0.0, 2000.0);
        self.first_line = ok(self.first_line, 0.0, -2000.0, 2000.0);
        self.list_indent = ok(self.list_indent, 0.0, 0.0, 500.0);
        self.bullet_scale = ok(self.bullet_scale, 1.0, 0.1, 10.0);
        self.tabs = TabStop::tidy(&self.tabs);
        self
    }
}

/// Formatted text ready to flow.
#[derive(Clone, Debug)]
pub struct Story<'a> {
    pub text: &'a str,
    pub rich: &'a RichText,
    pub base: CharStyle,
    pub para: ParaStyle,
    pub hyphenate: bool,
    /// Multiplies every font size.
    pub zoom: f32,
}

impl<'a> Story<'a> {
    pub fn of_box(tb: &'a TextBoxData) -> Self {
        Self { text: &tb.text, rich: &tb.rich, base: CharStyle::of_box(tb), para: ParaStyle::of_box(tb), hyphenate: tb.hyphenate, zoom: 1.0 }
    }

    /// The formatting of the character starting at `at`.
    pub fn style_at(&self, at: usize) -> CharStyle {
        self.base.patched(&self.rich.patch_at(at))
    }

    pub fn para_style(&self, index: usize) -> ParaStyle {
        self.para.patched(&self.rich.para(index))
    }
}

/// An obstacle text runs around, as a closed outline in the frame's coordinates.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Exclusion {
    pub outline: Vec<(f32, f32)>,
    /// Space left free at its left, top, right and bottom.
    pub gaps: [f32; 4],
    /// Leave the whole width beside it empty.
    pub full_width: bool,
    /// Text goes into the hollows of its outline.
    pub through: bool,
    pub side: WrapSide,
}

impl Exclusion {
    /// The x range the obstacle takes between `y0` and `y1`.
    fn span(&self, y0: f32, y1: f32) -> Option<(f32, f32)> {
        let (y0, y1) = (y0 - self.gaps[3], y1 + self.gaps[1]);
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        let n = self.outline.len();
        for i in 0..n {
            let (ax, ay) = self.outline[i];
            let (bx, by) = self.outline[(i + 1) % n];
            if ay.max(by) < y0 || ay.min(by) > y1 {
                continue;
            }
            let at = |y: f32| {
                if (by - ay).abs() < 1e-4 { ax } else { ax + (bx - ax) * (y - ay) / (by - ay) }
            };
            for x in [at(ay.clamp(y0, y1)), at(by.clamp(y0, y1))] {
                lo = lo.min(x);
                hi = hi.max(x);
            }
            if (by - ay).abs() < 1e-4 {
                lo = lo.min(bx);
                hi = hi.max(bx);
            }
        }
        if lo > hi {
            return None;
        }
        if self.full_width {
            return Some((f32::NEG_INFINITY, f32::INFINITY));
        }
        Some((lo - self.gaps[0], hi + self.gaps[2]))
    }

    /// What it takes of `lo..hi` between `y0` and `y1`.
    fn taken(&self, lo: f32, hi: f32, y0: f32, y1: f32) -> Vec<(f32, f32)> {
        let Some((a, b)) = self.span(y0, y1) else { return Vec::new() };
        match self.side {
            _ if self.full_width || b <= lo || a >= hi => vec![(a, b)],
            WrapSide::Left => vec![(a, f32::INFINITY)],
            WrapSide::Right => vec![(f32::NEG_INFINITY, b)],
            WrapSide::Largest if a - lo >= hi - b => vec![(a, f32::INFINITY)],
            WrapSide::Largest => vec![(f32::NEG_INFINITY, b)],
            WrapSide::Both if self.through => self.hollows(y0, y1),
            WrapSide::Both => vec![(a, b)],
        }
    }

    /// The stretches of the band between `y0` and `y1` that are inside the outline somewhere.
    fn hollows(&self, y0: f32, y1: f32) -> Vec<(f32, f32)> {
        const LOOKS: usize = 9;
        let (y0, y1) = (y0 - self.gaps[3], y1 + self.gaps[1]);
        let mut parts: Vec<(f32, f32)> = Vec::new();
        for k in 0..LOOKS {
            let y = y0 + (y1 - y0) * (k as f32 + 0.5) / LOOKS as f32;
            let sides = self.outline.iter().zip(self.outline.iter().cycle().skip(1));
            let mut at: Vec<f32> =
                sides.filter(|(a, b)| (a.1 <= y) != (b.1 <= y)).map(|(a, b)| a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1)).collect();
            at.sort_by(f32::total_cmp);
            parts.extend(at.as_chunks::<2>().0.iter().map(|p| (p[0] - self.gaps[0], p[1] + self.gaps[2])));
        }
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<(f32, f32)> = Vec::new();
        for p in parts {
            match out.last_mut() {
                Some(l) if p.0 <= l.1 => l.1 = l.1.max(p.1),
                _ => out.push(p),
            }
        }
        out
    }
}

/// A box text flows through.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub width: f32,
    pub height: f32,
    /// Left, top, right, bottom.
    pub insets: [f32; 4],
    pub columns: u8,
    pub column_gap: f32,
    pub valign: VAlign,
    pub exclusions: Vec<Exclusion>,
    /// Keep adding lines below the bottom edge instead of overflowing.
    pub unbounded: bool,
    /// Distance between the page's baseline guides, and where one of them is in this frame.
    pub baselines: Option<(f32, f32)>,
}

impl Frame {
    /// The frame of a `w` x `h` text box, turned so its text is horizontal.
    pub fn of_box(tb: &TextBoxData, w: f32, h: f32) -> Self {
        let m = tb.margin_pt;
        let [l, t, r, b] = tb.rich.insets.unwrap_or([m; 4]);
        let (width, height, insets) = match tb.rich.direction {
            TextFlowDirection::Horizontal => (w, h, [l, t, r, b]),
            TextFlowDirection::Rotate90 => (h, w, [t, r, b, l]),
            TextFlowDirection::Rotate270 => (h, w, [b, l, t, r]),
        };
        Self {
            width,
            height,
            insets,
            columns: tb.rich.columns.max(1),
            column_gap: if tb.rich.column_gap > 0.0 { tb.rich.column_gap } else { 12.0 },
            valign: tb.rich.valign,
            exclusions: Vec::new(),
            unbounded: false,
            baselines: None,
        }
    }

    /// The frame of `o`'s text with the page's baseline guides in it. Text that is turned has none.
    pub fn of_object(doc: &Publication, o: &PubObject, tb: &TextBoxData) -> Self {
        let mut f = Self::of_box(tb, o.rect_pt[2], o.rect_pt[3]);
        let b = doc.settings.baselines;
        if tb.rich.direction == TextFlowDirection::Horizontal && o.rotation_deg == 0.0 && b.spacing.is_finite() && b.spacing >= 2.0 {
            f.baselines = Some((b.spacing, doc.margins.top + b.offset - o.rect_pt[1]));
        }
        f
    }

    /// How far down `y` has to go to stand on a baseline guide.
    fn to_baseline(&self, y: f32) -> f32 {
        let Some((spacing, guide)) = self.baselines else { return 0.0 };
        let down = (guide - y).rem_euclid(spacing);
        if !down.is_finite() || down < 0.02 || spacing - down < 0.02 { 0.0 } else { down }
    }

    fn column_rects(&self) -> Vec<(f32, f32)> {
        let n = self.columns.clamp(1, 12) as usize;
        let inner = (self.width - self.insets[0] - self.insets[2]).max(1.0);
        let gap = self.column_gap.clamp(0.0, inner / n as f32);
        let w = ((inner - gap * (n - 1) as f32) / n as f32).max(1.0);
        (0..n)
            .map(|i| {
                let x = self.insets[0] + i as f32 * (w + gap);
                (x, x + w)
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub gid: u32,
    /// Pen position in the frame.
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    /// Bytes of the run's own `text`.
    pub cluster: Range<usize>,
}

/// Glyphs of one face, size and colour on one line.
#[derive(Clone, Debug)]
pub struct GlyphRun {
    pub face: Arc<FontFace>,
    pub size: f32,
    pub scale: f32,
    pub color: Rgba,
    pub effect: TextEffect,
    pub look: Option<Arc<TextLook>>,
    pub link: Option<String>,
    pub glyphs: Vec<Glyph>,
    /// The text the glyphs stand for, for PDF text extraction.
    pub text: String,
}

/// A coloured bar: underline, strikethrough or highlight.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub rect: [f32; 4],
    pub color: Rgba,
    /// For an underline that is more than a plain bar.
    pub style: UnderlineStyle,
}

/// Where one character sits on its line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub at: usize,
    pub end: usize,
    pub x: f32,
    pub width: f32,
    pub rtl: bool,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub frame: usize,
    pub column: usize,
    /// Story bytes, trailing spaces and the line end included.
    pub range: Range<usize>,
    pub x: f32,
    pub width: f32,
    pub top: f32,
    pub height: f32,
    pub baseline: f32,
    pub highlights: Vec<Bar>,
    pub runs: Vec<GlyphRun>,
    pub bars: Vec<Bar>,
    /// Objects that stand in the text, with where their left top corners are.
    pub objects: Vec<([f32; 2], Inline)>,
    pub stops: Vec<Stop>,
    /// First line of its paragraph.
    pub first: bool,
    pub para: usize,
    /// In a list, and whether that one counts.
    pub item: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub lines: Vec<Line>,
    /// Byte the first text that does not fit starts at.
    pub overflow: Option<usize>,
    /// The bottom of the lowest line of each frame.
    pub used: Vec<f32>,
    /// What the font sizes were multiplied by to fit.
    pub zoom: f32,
    /// Some lines stand on the page's baseline guides.
    on_baselines: bool,
}

impl Layout {
    pub fn frame_lines(&self, frame: usize) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(move |l| l.frame == frame)
    }

    /// Byte range of the story shown in `frame`.
    pub fn frame_range(&self, frame: usize) -> Option<Range<usize>> {
        let mut it = self.frame_lines(frame);
        let first = it.next()?;
        let end = it.last().unwrap_or(first).range.end;
        Some(first.range.start..end)
    }

    /// The caret before byte `at`: (line index, x). With `at` on a line break the caret goes to
    /// the line it starts.
    pub fn caret(&self, at: usize) -> Option<(usize, f32)> {
        let i = self
            .lines
            .iter()
            .position(|l| l.range.contains(&at))
            .or_else(|| (self.overflow.is_none_or(|o| at < o)).then(|| self.lines.len().checked_sub(1))?)?;
        let line = &self.lines[i];
        if let Some(s) = line.stops.iter().find(|s| s.at <= at && at < s.end) {
            let part = (at - s.at) as f32 / (s.end - s.at).max(1) as f32 * s.width;
            return Some((i, if s.rtl { s.x + s.width - part } else { s.x + part }));
        }
        // After the last character.
        let last = line.stops.iter().max_by_key(|s| s.end);
        Some((i, last.map_or(line.x, |s| if s.rtl { s.x } else { s.x + s.width })))
    }

    /// The byte nearest to a point in `frame`.
    pub fn hit(&self, frame: usize, x: f32, y: f32) -> Option<usize> {
        let dist = |l: &Line| {
            let dy = if y < l.top { l.top - y } else { (y - l.top - l.height).max(0.0) };
            let dx = if x < l.x { l.x - x } else { (x - l.x - l.width).max(0.0) };
            (dy, dx)
        };
        let line = self.frame_lines(frame).min_by(|a, b| dist(a).partial_cmp(&dist(b)).unwrap_or(std::cmp::Ordering::Equal))?;
        Some(line.hit(x))
    }

    pub fn line_of(&self, at: usize) -> Option<usize> {
        self.caret(at).map(|c| c.0)
    }
}

impl Line {
    pub fn hit(&self, x: f32) -> usize {
        let mut best: Option<(f32, usize)> = None;
        for s in &self.stops {
            let (left, right) = if s.rtl { (s.end, s.at) } else { (s.at, s.end) };
            for (edge, at) in [(s.x, left), (s.x + s.width, right)] {
                let d = (x - edge).abs();
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, at));
                }
            }
        }
        best.map_or(self.range.start, |b| b.1)
    }
}

/// One character (grapheme) of a paragraph after shaping.
struct Cell {
    at: usize,
    end: usize,
    width: f32,
    /// Index into `items`.
    item: usize,
    /// Glyphs of the item.
    glyphs: Range<usize>,
    space: bool,
    tab: bool,
}

struct Item {
    range: Range<usize>,
    style: usize,
    face: Arc<FontFace>,
    size: f32,
    rise: f32,
    rtl: bool,
    glyphs: Vec<ShapedGlyph>,
}

struct Shaped {
    /// Bytes of the story.
    range: Range<usize>,
    index: usize,
    style: ParaStyle,
    styles: Vec<CharStyle>,
    items: Vec<Item>,
    /// In logical order.
    cells: Vec<Cell>,
    /// Paragraph-relative byte of each break and whether it is forced.
    breaks: Vec<(usize, bool)>,
    marker: Option<String>,
    gap_above: bool,
}

fn upper(c: char) -> char {
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

impl Shaped {
    fn new(story: &Story<'_>, range: Range<usize>, index: usize, marker: Option<String>, style: ParaStyle) -> Self {
        let text = &story.text[range.clone()];
        let mut styles: Vec<CharStyle> = Vec::new();
        // Style of every byte, as runs.
        let mut runs: Vec<(Range<usize>, usize)> = Vec::new();
        let mut push = |r: Range<usize>, patch: &CharPatch, styles: &mut Vec<CharStyle>| {
            if r.is_empty() {
                return;
            }
            let s = story.base.patched(patch).finite(story.zoom);
            let i = styles.iter().position(|x| *x == s).unwrap_or_else(|| {
                styles.push(s);
                styles.len() - 1
            });
            runs.push((r, i));
        };
        let snap = |p: usize| {
            let mut p = p.clamp(range.start, range.end) - range.start;
            while !text.is_char_boundary(p) {
                p -= 1;
            }
            p
        };
        let none = CharPatch::default();
        let mut at = 0;
        for span in &story.rich.spans {
            let (s, e) = (snap(span.start).max(at), snap(span.end));
            if e <= s {
                continue;
            }
            push(at..s, &none, &mut styles);
            push(s..e, &span.fmt, &mut styles);
            at = e;
        }
        push(at..text.len(), &none, &mut styles);
        if styles.is_empty() {
            styles.push(story.base.patched(&story.rich.patch_at(range.start)).finite(story.zoom));
        }

        let bidi = Paragraph::new(text, Direction::Auto);
        let mut items: Vec<Item> = Vec::new();
        for (r, si) in &runs {
            let st = &styles[*si];
            let face = resolve_face(&st.font, st.bold, st.italic);
            let mut last: Option<(Arc<FontFace>, bool, bool)> = None;
            for (i, c) in text[r.clone()].char_indices() {
                let i = r.start + i;
                let len = c.len_utf8();
                let c = symbol(&st.font, &face, c);
                let rtl = bidi.level_at(i) % 2 == 1;
                let small = st.caps == Caps::SmallCaps && upper(c) != c;
                // A line break has no glyph, so it needs no other font.
                let blank = c == ' ' || c == '\u{2028}' || c == OBJECT || c.is_control();
                let stays = pubcraft_fonts::script::joins_preceding(c) || blank;
                let f = match &last {
                    Some((f, ..)) if stays || f.covers(c) && (f.id() == face.id() || !face.covers(c)) => f.clone(),
                    _ if face.covers(c) || blank => face.clone(),
                    _ => FontDb::global().fallback_for(c, face.id()).unwrap_or_else(|| face.clone()),
                };
                let small = match &last {
                    Some((.., s)) if stays => *s,
                    _ => small,
                };
                let same = last.as_ref().is_some_and(|(lf, lr, ls)| lf.id() == f.id() && *lr == rtl && *ls == small);
                let tab = c == '\t' || text[..i].ends_with('\t');
                if same
                    && !tab
                    && let Some(it) = items.last_mut()
                {
                    it.range.end = i + len;
                } else {
                    let (mut size, mut rise) = (st.size, 0.0);
                    if small {
                        size *= SMALL_CAPS_SIZE;
                    }
                    match st.baseline {
                        Baseline::Normal => {}
                        Baseline::Superscript => {
                            rise = size * 0.36;
                            size *= SCRIPT_SIZE;
                        }
                        Baseline::Subscript => {
                            rise = -size * 0.14;
                            size *= SCRIPT_SIZE;
                        }
                    }
                    items.push(Item { range: i..i + len, style: *si, face: f.clone(), size, rise, rtl, glyphs: Vec::new() });
                }
                last = Some((f, rtl, small));
            }
        }

        let mut cells: Vec<Cell> = Vec::new();
        for (n, it) in items.iter_mut().enumerate() {
            let st = &styles[it.style];
            let raise = st.caps != Caps::None;
            let features = st.features();
            let params = ShapeParams { rtl: it.rtl, features: &features, language: Some(&*st.lang).filter(|l| !l.is_empty()), script: None };
            it.glyphs = shape_range(&it.face, text, it.range.clone(), &params, |c| {
                let c = if matches!(c, '\t' | '\r' | '\u{2028}') { ' ' } else { symbol(&st.font, &it.face, c) };
                if raise { upper(c) } else { c }
            });
            let unit = it.size / it.face.upem as f32 * st.scale;
            // Group the glyphs by cluster, in logical order.
            let mut groups: Vec<(usize, Range<usize>)> = Vec::new();
            for (g, glyph) in it.glyphs.iter().enumerate() {
                match groups.last_mut() {
                    Some((c, r)) if *c == glyph.cluster => r.end = g + 1,
                    _ => groups.push((glyph.cluster, g..g + 1)),
                }
            }
            groups.sort_by_key(|g| g.0);
            for (k, (at, glyphs)) in groups.iter().enumerate() {
                let end = groups.get(k + 1).map_or(it.range.end, |g| g.0);
                let Some(piece) = text.get(*at..end) else { continue };
                let width: f32 = it.glyphs[glyphs.clone()].iter().map(|g| g.x_advance as f32 * unit).sum();
                let (mut width, mut glyphs) = (width + st.tracking, glyphs.clone());
                if piece.starts_with(OBJECT) {
                    width = st.object.as_ref().filter(|o| o.place == InlinePlace::Line).map_or(0.0, |o| room(o)[0]);
                    glyphs = 0..0;
                }
                cells.push(Cell {
                    at: *at,
                    end,
                    width,
                    item: n,
                    glyphs,
                    space: matches!(piece, " " | "\u{a0}" | "\u{2028}"),
                    tab: piece.starts_with('\t'),
                });
            }
        }
        let breaks = line_breaks(text, &BreakOptions::default()).into_iter().map(|b| (b.offset, b.mandatory && b.offset < text.len())).collect();
        Self { range, index, style, styles, items, cells, breaks, marker, gap_above: story.rich.gap_above }
    }

    /// Ascent and descent wanted around the baseline by the characters of `cells`.
    fn line_height(&self, cells: Range<usize>) -> (f32, f32, f32) {
        let (mut size, mut asc, mut desc) = (0.0f32, 0.0f32, 0.0f32);
        let mut seen = usize::MAX;
        for c in &self.cells[cells] {
            if c.item == seen {
                continue;
            }
            seen = c.item;
            let it = &self.items[c.item];
            let st = &self.styles[it.style];
            if st.size >= size {
                size = st.size;
                let (a, d) = self.extent(&it.face, st.size);
                (asc, desc) = (asc.max(a), desc.max(d));
            }
        }
        if size == 0.0 {
            let st = &self.styles[0];
            let f = resolve_face(&st.font, st.bold, st.italic);
            let (a, d) = self.extent(&f, st.size);
            return (st.size, a, d);
        }
        (size, asc, desc)
    }

    /// What the objects among `cells` need above the line's letters, which reach `asc` up.
    fn above(&self, cells: Range<usize>, asc: f32) -> f32 {
        let objects = self.cells[cells].iter().filter(|c| c.glyphs.is_empty()).filter_map(|c| self.styles[self.items[c.item].style].object.as_ref());
        let tall = objects.filter(|o| o.place == InlinePlace::Line).map(|o| room(o)[1]).fold(0.0, f32::max);
        (tall - asc).max(0.0)
    }

    /// How far a list's text stands in from its bullet or number.
    fn hang(&self, size: f32) -> f32 {
        if self.style.list_indent > 0.0 { self.style.list_indent } else { (size * 1.5).max(12.0) }
    }

    /// What a line of `face` takes above and below its baseline.
    fn extent(&self, face: &FontFace, size: f32) -> (f32, f32) {
        if self.gap_above {
            let (a, d) = face.typographic_line();
            return (a as f32 * size, d as f32 * size);
        }
        let u = size / face.upem as f32;
        (face.ascent as f32 * u, -face.descent as f32 * u)
    }

    /// How far down a line `height` high its baseline is.
    fn baseline(&self, height: f32, asc: f32, desc: f32) -> f32 {
        match self.gap_above {
            // A line too low for its letters is pressed together.
            true => asc * (height / (asc + desc).max(0.01)).min(1.0),
            false => (height - asc - desc) / 2.0 + asc,
        }
    }
}

/// What an object in the text takes up, with the space it keeps around it.
fn room(o: &Inline) -> [f32; 2] {
    let ([l, t, r, b], [w, h]) = (around(o), o.size());
    [w + l + r, h + t + b]
}

/// The space an object in the text keeps at its left, top, right and bottom, its outline's included.
fn around(o: &Inline) -> [f32; 4] {
    let half = o.object.half_outline();
    o.object.props.gaps().map(|g| g + half)
}

/// The free stretches of `lo..hi` between `y0` and `y1`.
fn free_segments(lo: f32, hi: f32, y0: f32, y1: f32, exclusions: &[Exclusion], least: f32) -> Vec<(f32, f32)> {
    let mut free = vec![(lo, hi)];
    for (a, b) in exclusions.iter().flat_map(|e| e.taken(lo, hi, y0, y1)) {
        free = free
            .into_iter()
            .flat_map(|(l, r)| if b <= l || a >= r { vec![(l, r)] } else { [(l, a), (b, r)].into_iter().filter(|(l, r)| r - l >= least).collect() })
            .collect();
    }
    free
}

/// How far a line starting at cell `from` reaches in `width`: (end cell, hyphen, forced break).
fn fill(p: &Shaped, text: &str, from: usize, width: f32, x0: f32, zone: Option<f32>, at_start: bool) -> (usize, bool, bool) {
    let n = p.cells.len();
    let mut x = 0.0f32;
    let mut tab: Option<OpenTab> = None;
    let mut good: Option<(usize, bool)> = None;
    let first_byte = p.cells.get(from).map_or(0, |c| c.at);
    let mut brk = p.breaks.partition_point(|b| b.0 <= first_byte);
    let mut i = from;
    while i < n {
        let c = &p.cells[i];
        if c.tab {
            // Past the edge the stops of the next line count.
            if x > width + 0.01 {
                break;
            }
            tab = Some(OpenTab::new(p, x0, x));
            x = tab.as_ref().map_or(x, OpenTab::end);
        } else {
            let end = match &mut tab {
                Some(t) => {
                    let mut next = t.clone();
                    next.add(text, c);
                    let end = next.end();
                    if c.space || end <= width + 0.01 {
                        *t = next;
                    }
                    end
                }
                None => x + c.width,
            };
            if !c.space && end > width + 0.01 {
                break;
            }
            x = end;
        }
        i += 1;
        while brk < p.breaks.len() && p.breaks[brk].0 < c.end {
            brk += 1;
        }
        if brk < p.breaks.len() && p.breaks[brk].0 == c.end {
            if p.breaks[brk].1 {
                return (i, false, true);
            }
            good = Some((i, false));
        }
    }
    if i >= n {
        return (n, false, false);
    }
    // The word that did not fit.
    let start = good.map_or(from, |g| g.0);
    // What would stay empty without dividing the word.
    let spare = good.map_or(f32::INFINITY, |(g, _)| {
        let seen = (from..g).rev().find(|c| !p.cells[*c].space).map_or(from, |c| c + 1);
        width - p.cells[from..seen].iter().map(|c| c.width).sum::<f32>()
    });
    if zone.is_some_and(|z| spare > z) {
        let word_at = p.cells[start].at;
        let word_end = p.breaks.iter().find(|b| b.0 > word_at).map_or(text.len(), |b| b.0);
        if let Some(word) = text.get(word_at..word_end) {
            let word = word.trim_end();
            let lead = word.len() - word.trim_start_matches(|c: char| !c.is_alphanumeric()).len();
            let core = word[lead..].trim_end_matches(|c: char| !c.is_alphanumeric());
            let hyphen = {
                let it = &p.items[p.cells[start].item];
                it.face.advance(it.face.glyph_for('-')) as f32 * it.size / it.face.upem as f32
            };
            let upto = |cell: usize| p.cells[from..cell].iter().map(|c| c.width).sum::<f32>();
            let lang = &p.styles[p.items[p.cells[start].item].style].lang;
            for hp in hyphens(core, lang).into_iter().rev() {
                let byte = word_at + lead + hp;
                if let Ok(k) = p.cells.binary_search_by_key(&byte, |c| c.at)
                    && k > from
                    && upto(k) + hyphen <= width
                {
                    return (k, true, false);
                }
            }
        }
    }
    if let Some((g, _)) = good {
        return (g, false, false);
    }
    if !at_start {
        // Nothing fits beside this obstacle; the caller tries the next stretch.
        return (from, false, false);
    }
    let first = p.cells[from].at;
    let end = p.breaks.iter().find(|b| b.0 > first).map_or(text.len(), |b| b.0);
    for e in emergency_breaks(text, first..end).into_iter().rev() {
        if let Ok(k) = p.cells.binary_search_by_key(&e, |c| c.at)
            && k > from
            && k <= i
        {
            return (k, false, false);
        }
    }
    (i.max(from + 1).min(n), false, false)
}

/// The languages Pubcraft has hyphenation rules for.
pub const HYPHENATED: [&str; 34] = [
    "af", "be", "bg", "ca", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "is", "it", "ka", "ku", "la", "lt", "mn", "nb", "nl",
    "nn", "pl", "pt", "ru", "sl", "sq", "sr", "sv", "tr", "uk",
];

/// Where a hyphen may go in `word`. A language Pubcraft has no rules for is not hyphenated.
pub fn hyphens(word: &str, lang: &str) -> Vec<usize> {
    let rules = if lang.is_empty() { Some(Lang::English) } else { Lang::for_language(lang) };
    rules.map(|l| hyphen_points_in(word, &Limits::default(), l)).unwrap_or_default()
}

/// The stop a tab at `x` goes to.
fn next_tab(x: f32, stops: &[TabStop]) -> TabStop {
    stops.iter().find(|s| s.at > x + 0.05).copied().unwrap_or(TabStop { at: ((x / TAB_STOP + 1e-3).floor() + 1.0) * TAB_STOP, ..TabStop::default() })
}

/// A tab, and the text after it that stands at its stop.
#[derive(Clone, Debug)]
struct OpenTab {
    /// Where the tab begins and the stop it goes to, from where the line starts.
    from: f32,
    stop: f32,
    align: TabAlign,
    leader: TabLeader,
    /// Width of what follows, and of the part of it before the decimal point.
    after: f32,
    whole: Option<f32>,
}

impl OpenTab {
    /// A tab at `x` of a line that starts `x0` into its column.
    fn new(p: &Shaped, x0: f32, x: f32) -> Self {
        let s = next_tab(x0 + x, &p.style.tabs);
        Self { from: x, stop: s.at - x0, align: s.align, leader: s.leader, after: 0.0, whole: None }
    }

    fn add(&mut self, text: &str, c: &Cell) {
        // In 1,234.50 the last of the two is the decimal point.
        if matches!(text.get(c.at..c.end), Some("." | ",")) {
            self.whole = Some(self.after);
        }
        self.after += c.width;
    }

    /// Where the text after the tab begins.
    fn start(&self) -> f32 {
        let before = match self.align {
            TabAlign::Left => 0.0,
            TabAlign::Center => self.after / 2.0,
            TabAlign::Right => self.after,
            TabAlign::Decimal => self.whole.unwrap_or(self.after),
        };
        (self.stop - before).max(self.from)
    }

    fn end(&self) -> f32 {
        self.start() + self.after
    }
}

/// One plain run for markers and hyphens.
pub(crate) fn simple_run(text: &str, st: &CharStyle, x: f32, y: f32) -> (GlyphRun, f32) {
    let mut face = resolve_face(&st.font, st.bold, st.italic);
    if let Some(c) = text.chars().find(|c| !face.covers(*c))
        && let Some(f) = FontDb::global().fallback_for(c, face.id())
    {
        face = f;
    }
    let unit = st.size / face.upem as f32 * st.scale;
    let shaped = pubcraft_fonts::shape(&face, text, &st.features(), |c| c);
    let mut pen = x;
    let mut glyphs = Vec::with_capacity(shaped.len());
    for (i, g) in shaped.iter().enumerate() {
        let end = shaped[i..].iter().find(|n| n.cluster > g.cluster).map_or(text.len(), |n| n.cluster);
        let advance = g.x_advance as f32 * unit;
        glyphs.push(Glyph { gid: g.gid, x: pen + g.x_offset as f32 * unit, y: y - g.y_offset as f32 * unit, advance, cluster: g.cluster..end });
        pen += advance;
    }
    let run = GlyphRun {
        face,
        size: st.size,
        scale: st.scale,
        color: st.color,
        effect: st.effect,
        look: st.look.clone(),
        link: None,
        glyphs,
        text: text.to_owned(),
    };
    (run, pen - x)
}

/// Width of `text` on one line.
pub fn text_width(text: &str, st: &CharStyle) -> f32 {
    simple_run(text, st, 0.0, 0.0).1
}

#[allow(clippy::too_many_arguments)]
fn build_line(
    p: &Shaped,
    (text, bidi): (&str, &Paragraph<'_>),
    cells: Range<usize>,
    hyphen: bool,
    last: bool,
    seg: (f32, f32),
    column: f32,
    baseline: f32,
) -> Line {
    let seg_w = seg.1 - seg.0;
    let mut widths: Vec<f32> = p.cells[cells.clone()].iter().map(|c| c.width).collect();
    let mut tabs: Vec<(usize, TabLeader)> = Vec::new();
    let mut open: Option<(usize, OpenTab)> = None;
    let mut x = 0.0;
    for (i, c) in p.cells[cells.clone()].iter().enumerate() {
        if c.tab {
            if let Some((k, t)) = open.take() {
                widths[k] = t.start() - t.from;
                x = t.end();
            }
            let t = OpenTab::new(p, seg.0 - column, x);
            tabs.push((i, t.leader));
            open = Some((i, t));
        } else if let Some((_, t)) = &mut open {
            t.add(text, c);
        } else {
            x += c.width;
        }
    }
    if let Some((k, t)) = open {
        widths[k] = t.start() - t.from;
    }
    // Trailing spaces hang past the edge. A tab that draws a line to fill in does not.
    let drawn = |i: usize| tabs.iter().any(|t| t.0 == i - cells.start && t.1 != TabLeader::None);
    let mut vis = cells.end;
    while vis > cells.start && (p.cells[vis - 1].space || p.cells[vis - 1].tab && !drawn(vis - 1)) {
        vis -= 1;
    }
    let hyphen_style = (hyphen && vis > cells.start).then(|| p.styles[p.items[p.cells[vis - 1].item].style].clone());
    let hyphen_w = hyphen_style.as_ref().map_or(0.0, |s| text_width("-", s));
    let mut width: f32 = widths[..vis - cells.start].iter().sum::<f32>() + hyphen_w;
    let rtl_para = bidi.is_rtl();
    let align = match p.style.align {
        TextAlign::Left if rtl_para => TextAlign::Right,
        TextAlign::Right if rtl_para => TextAlign::Left,
        a => a,
    };
    if align == TextAlign::Justify && !last {
        // What stands at a tab stop stays there.
        let free = tabs.last().map_or(0, |t| t.0 + 1);
        let spaces = p.cells[cells.start..vis].iter().skip(free).filter(|c| c.space).count();
        let slack = seg_w - width;
        if spaces > 0 && slack > 0.0 {
            let each = slack / spaces as f32;
            for (i, c) in p.cells[cells.start..vis].iter().enumerate().skip(free) {
                if c.space {
                    widths[i] += each;
                }
            }
            width = seg_w;
        }
    }
    let x0 = match align {
        TextAlign::Center => seg.0 + (seg_w - width) / 2.0,
        TextAlign::Right => seg.1 - width,
        TextAlign::Justify if rtl_para && last => seg.1 - width,
        _ => seg.0,
    };

    // Visual order.
    let byte_range = p.cells.get(cells.start).map_or(0..0, |c| c.at..p.cells.get(cells.end.wrapping_sub(1)).map_or(c.at, |e| e.end));
    let mut order: Vec<usize> = Vec::with_capacity(cells.len());
    let runs = bidi.visual_runs(byte_range);
    for r in runs {
        let a = p.cells.partition_point(|c| c.at < r.range.start).max(cells.start);
        let b = p.cells.partition_point(|c| c.at < r.range.end).min(cells.end);
        if r.is_rtl() {
            order.extend((a..b).rev());
        } else {
            order.extend(a..b);
        }
    }

    let mut pen = x0;
    let mut runs: Vec<GlyphRun> = Vec::new();
    let mut highlights: Vec<Bar> = Vec::new();
    let mut bars: Vec<Bar> = Vec::new();
    let mut stops: Vec<Stop> = Vec::with_capacity(order.len());
    let mut last_item = usize::MAX;
    let mut leaders: Vec<GlyphRun> = Vec::new();
    let mut objects = Vec::new();
    for i in order {
        let c = &p.cells[i];
        let w = widths[i - cells.start];
        let it = &p.items[c.item];
        let st = &p.styles[it.style];
        stops.push(Stop { at: p.range.start + c.at, end: p.range.start + c.end, x: pen, width: w, rtl: it.rtl });
        if c.glyphs.is_empty() && text[c.at..c.end].starts_with(OBJECT) {
            if let Some(o) = st.object.as_ref().filter(|o| o.place == InlinePlace::Line) {
                let [left, _, _, below] = around(o);
                objects.push(([pen + left, baseline - below - o.size()[1]], o.clone()));
            }
            pen += w;
            continue;
        }
        let unit = it.size / it.face.upem as f32;
        if i < vis {
            if let Some(color) = st.highlight {
                let a = it.face.ascent as f32 * unit;
                let d = -it.face.descent as f32 * unit;
                join_bar(&mut highlights, Bar { rect: [pen, baseline - it.rise - a, w, a + d], color, style: UnderlineStyle::Single });
            }
            let mut line_at = |top: f64, thick: f64, up: bool, style: UnderlineStyle| {
                let thick = (thick as f32 * unit).max(0.4) * style.weight();
                let off = top as f32 * unit;
                let y = if up { baseline - it.rise - off } else { baseline - it.rise + off };
                join_bar(&mut bars, Bar { rect: [pen, y, w, thick], color: st.color, style });
            };
            let under = if st.underline { st.underline_style } else { UnderlineStyle::Single };
            if (st.underline || st.link.is_some()) && !(under == UnderlineStyle::Words && (c.space || c.tab)) {
                line_at(it.face.underline.0, it.face.underline.1, false, under);
            }
            if st.strike {
                line_at(it.face.strikeout.0, it.face.strikeout.1, true, UnderlineStyle::Single);
            }
            if let Some(sign) = tabs.iter().find(|t| t.0 + cells.start == i).and_then(|t| t.1.glyph()) {
                leaders.extend(leader(sign, st, pen - column, column, w, baseline));
            }
        }
        if c.item != last_item {
            runs.push(GlyphRun {
                face: it.face.clone(),
                size: it.size,
                scale: st.scale,
                color: st.color,
                effect: st.effect,
                look: st.look.clone(),
                link: st.link.clone(),
                glyphs: Vec::new(),
                text: String::new(),
            });
            last_item = c.item;
        }
        if let Some(run) = runs.last_mut() {
            let from = run.text.len();
            run.text.push_str(&text[c.at..c.end].replace(['\t', '\r', '\n', '\u{2028}'], " "));
            let cluster = from..run.text.len();
            if !c.tab {
                let mut gx = pen;
                for g in &it.glyphs[c.glyphs.clone()] {
                    let advance = g.x_advance as f32 * unit * st.scale;
                    run.glyphs.push(Glyph {
                        gid: g.gid,
                        x: gx + g.x_offset as f32 * unit * st.scale,
                        y: baseline - it.rise - g.y_offset as f32 * unit,
                        advance,
                        cluster: cluster.clone(),
                    });
                    gx += advance;
                }
            }
        }
        pen += w;
    }
    runs.retain(|r| !r.glyphs.is_empty());
    runs.extend(leaders);
    if let Some(st) = hyphen_style {
        let (mut run, _) = simple_run("-", &st, x0 + width - hyphen_w, baseline);
        // A soft hyphen in extracted text lets readers rejoin the word.
        run.text = "\u{ad}".to_owned();
        for g in &mut run.glyphs {
            g.cluster = 0..run.text.len();
        }
        runs.push(run);
    }
    Line {
        frame: 0,
        column: 0,
        range: 0..0,
        x: x0,
        width,
        top: 0.0,
        height: 0.0,
        baseline,
        highlights,
        runs,
        bars,
        objects,
        stops,
        first: false,
        para: p.index,
        item: match p.style.list {
            ListKind::None => None,
            ListKind::Bullet(_) => Some(false),
            ListKind::Number(_) => Some(true),
        },
    }
}

/// `sign` over and over between `from` and `from + width` of a column, in step with the lines above
/// and below.
fn leader(sign: &str, st: &CharStyle, from: f32, column: f32, width: f32, baseline: f32) -> Option<GlyphRun> {
    let plain = CharStyle { underline: false, strike: false, ..st.clone() };
    let (one, advance) = simple_run(sign, &plain, 0.0, baseline);
    let glyph = one.glyphs.first()?.clone();
    if advance < 0.1 {
        return None;
    }
    let first = (from / advance).ceil() as i64;
    let end = ((from + width) / advance + 1e-3).floor() as i64;
    let count = (end - first).clamp(0, 4000);
    let mut run = GlyphRun { glyphs: Vec::new(), text: String::new(), ..one };
    for k in 0..count {
        let at = run.text.len();
        run.text.push_str(sign);
        run.glyphs.push(Glyph { x: column + (first + k) as f32 * advance, cluster: at..run.text.len(), ..glyph.clone() });
    }
    (count > 0).then_some(run)
}

fn join_bar(bars: &mut Vec<Bar>, bar: Bar) {
    if let Some(l) = bars.iter_mut().rev().find(|l| {
        l.color == bar.color
            && l.style == bar.style
            && (l.rect[0] + l.rect[2] - bar.rect[0]).abs() < 0.05
            && (l.rect[1] - bar.rect[1]).abs() < 0.05
            && (l.rect[3] - bar.rect[3]).abs() < 0.05
    }) {
        l.rect[2] += bar.rect[2];
        return;
    }
    bars.push(bar);
}

/// The number or bullet in front of each paragraph.
fn markers(story: &Story<'_>, paras: &[Range<usize>]) -> Vec<(ParaStyle, Option<String>)> {
    let mut counters = [0u32; 10];
    let mut kinds: [Option<(ListKind, Option<NumberEnd>)>; 10] = [None; 10];
    paras
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let st = story.para_style(i).finite();
            let level = st.level.min(9) as usize;
            let empty = story.text[r.clone()].trim().is_empty();
            let marker = match st.list {
                ListKind::None => {
                    if !empty {
                        counters = [0; 10];
                        kinds = [None; 10];
                    }
                    None
                }
                _ if empty => None,
                ListKind::Bullet(b) => Some(b.glyph()),
                ListKind::Number(n) => {
                    // Another sign around the number begins another list; no sign at all goes on with any.
                    let goes_on = kinds[level].is_some_and(|k| k.0 == st.list && (k.1 == st.number_end || st.number_end == Some(NumberEnd::Plain)));
                    if !goes_on {
                        counters[level] = 0;
                    }
                    kinds[level] = Some((st.list, st.number_end));
                    counters[level] = match st.number_from {
                        Some(from) if story.rich.para(i).number_from.is_some() => from,
                        Some(from) if counters[level] == 0 => from,
                        _ => counters[level].saturating_add(1),
                    };
                    Some(n.with(counters[level], st.number_end))
                }
            };
            counters[level + 1..].fill(0);
            (st, marker)
        })
        .collect()
}

/// Flow `story` through `frames`.
pub fn flow(story: &Story<'_>, frames: &[Frame], drop_cap: Option<&DropCap>) -> Layout {
    // Where a column has to end early, for lines that belong together.
    let mut breaks = Vec::new();
    let mut out = flow_once(story, frames, drop_cap, &breaks);
    for _ in 0..200 {
        let Some(at) = parted(story, &out, &breaks) else { break };
        breaks.push(at);
        out = flow_once(story, frames, drop_cap, &breaks);
    }
    out
}

/// The line that has to begin a column, so that the first lines that belong together and are not
/// in one column are.
fn parted(story: &Story<'_>, l: &Layout, breaks: &[usize]) -> Option<usize> {
    let lines = &l.lines;
    let column = |k: usize| (lines[k].frame, lines[k].column);
    // Stretches beside an obstacle are one line: where the line `k` is in begins.
    let start_of = |mut k: usize| {
        while k > 0 && lines[k - 1].para == lines[k].para && column(k - 1) == column(k) && lines[k - 1].top == lines[k].top {
            k -= 1;
        }
        k
    };
    // Where the story does not fit, what is left over counts as another column.
    let hidden = l.overflow.map(|at| story.text[..at.min(story.text.len())].matches('\n').count());
    for i in 1..=lines.len() {
        let b = match lines.get(i) {
            Some(_) if column(i - 1) == column(i) => continue,
            Some(line) => line.para,
            None => match hidden {
                Some(para) => para,
                None => break,
            },
        };
        let a = lines[i - 1].para;
        let last = start_of(i - 1);
        let to = if a == b {
            let style = story.para_style(b);
            let first = lines.iter().position(|x| x.para == b).unwrap_or(0);
            let ends = l.overflow.is_none() && lines[i..].iter().all(|x| x.para != b || x.top == lines[i].top);
            match last {
                _ if style.keep_lines => first,
                _ if style.widows && last == first => first,
                // Two lines go over, unless that leaves one behind.
                _ if style.widows && ends => {
                    if start_of(last - 1) == first {
                        first
                    } else {
                        last
                    }
                }
                _ => continue,
            }
        } else if story.para_style(a).keep_next {
            last
        } else {
            continue;
        };
        // What begins a column already cannot go further up.
        let at = lines[to].range.start;
        if to > 0 && column(to - 1) == column(to) && !breaks.contains(&at) {
            return Some(at);
        }
    }
    None
}

fn flow_once(story: &Story<'_>, frames: &[Frame], drop_cap: Option<&DropCap>, breaks: &[usize]) -> Layout {
    let mut out = Layout { used: vec![0.0; frames.len()], zoom: story.zoom, ..Layout::default() };
    if frames.is_empty() {
        out.overflow = (!story.text.is_empty()).then_some(0);
        return out;
    }
    let mut limit = story.text.len().min(MAX_STORY);
    while !story.text.is_char_boundary(limit) {
        limit -= 1;
    }
    let mut paras: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    for (i, _) in story.text[..limit].match_indices('\n') {
        paras.push(start..i);
        start = i + 1;
    }
    paras.push(start..limit);
    let lists = markers(story, &paras);

    let mut at = Cursor::new(frames);
    'story: for (pi, (range, (style, marker))) in paras.iter().zip(lists).enumerate() {
        let p = Shaped::new(story, range.clone(), pi, marker, style);
        out.on_baselines |= p.style.on_baselines;
        if p.style.next_box && pi > 0 && frames.get(at.frame).is_some_and(|f| !f.unbounded) && (at.column > 0 || at.y > at.top() + 0.01) {
            at.frame += 1;
            at.column = 0;
            at.enter(frames);
        }
        let text = &story.text[range.clone()];
        let bidi = Paragraph::new(text, Direction::Auto);
        if pi > 0 && at.y > at.top() + 0.01 || pi == 0 && p.gap_above {
            at.y += p.style.space_before * story.zoom;
        }
        let mut cell = 0;
        let mut first = true;
        let mut snapped = false;
        if pi == 0
            && let Some(dc) = drop_cap.filter(|d| d.lines > 1 && d.letters > 0)
        {
            cell = place_drop_cap(&p, text, dc, &mut at, &mut out, story);
        }
        // The look of the bullet or number, and how wide it is where it can push the words.
        let marker = p.marker.as_ref().map(|m| {
            let mut st = p.styles[p.items.first().map_or(0, |i| i.style)].clone();
            (st.underline, st.object) = (false, None);
            let numbered = matches!(p.style.list, ListKind::Number(_));
            if !numbered {
                st.size *= p.style.bullet_scale;
            }
            let wide = if p.style.list_indent > 0.0 { text_width(m, &st) } else { 0.0 };
            (st, wide)
        });
        loop {
            if at.frame >= frames.len() {
                out.overflow = Some(range.start + p.cells.get(cell).map_or(0, |c| c.at));
                break 'story;
            }
            let frame = &frames[at.frame];
            if at.y > at.top() + 0.01 && !frame.unbounded && breaks.contains(&(range.start + p.cells.get(cell).map_or(0, |c| c.at))) {
                at.next_column(frames);
                continue;
            }
            let (cl, cr) = at.columns[at.column];
            let list_indent = if p.marker.is_some() || p.style.list != ListKind::None {
                p.hang(p.styles[0].size) * (p.style.level.min(9) as f32 + 1.0)
            } else {
                0.0
            };
            let mut l = cl + p.style.indent_left + list_indent;
            if first && p.marker.is_none() {
                l += p.style.first_line;
            }
            if first && let Some((_, wide)) = &marker {
                // A number wider than its room pushes the words on.
                l += (wide - p.hang(p.styles[0].size)).max(0.0);
            }
            let l = l.clamp(cl, (cr - 4.0).max(cl));
            let r = (cr - p.style.indent_right).max(l + 4.0);

            // Guess the height from the next character, then settle it once the line is known.
            let height = |cells: Range<usize>| {
                let (size, asc, desc) = p.line_height(cells);
                match &marker {
                    // A bullet larger than the text makes its line higher.
                    Some((st, _)) if first && st.size > size => {
                        let (a, d) = p.extent(&resolve_face(&st.font, st.bold, st.italic), st.size);
                        (st.size, asc.max(a), desc.max(d))
                    }
                    _ => (size, asc, desc),
                }
            };
            let mut est = height(cell..(cell + 1).min(p.cells.len()));
            let mut above = p.above(cell..(cell + 1).min(p.cells.len()), est.1);
            let mut tries = 0;
            let (segments, parts) = loop {
                let lh = est.0 * p.style.line_spacing + above;
                // What line spacing adds below the letters may run into an object.
                let tall = if p.gap_above { above + est.0 * p.style.line_spacing.min(1.0) } else { lh };
                let least = if p.gap_above { MIN_SEGMENT_PUBLISHER } else { MIN_SEGMENT };
                let segs = free_segments(l, r, at.y, at.y + tall, &at.exclusions, least);
                let mut parts = Vec::new();
                let mut c = cell;
                let wide = segs.iter().map(|s| s.1 - s.0).fold(0.0, f32::max);
                for s in &segs {
                    if c >= p.cells.len() {
                        break;
                    }
                    // Only force a break inside a word where no wider stretch will come.
                    let force = s.1 - s.0 >= wide && segs.len() == 1 || wide >= (cr - cl) * 0.6;
                    let (end, hy, forced) = fill(&p, text, c, s.1 - s.0, s.0 - cl, story.hyphenate.then_some(story.rich.hyphen_zone), force);
                    parts.push((c..end, hy, forced));
                    c = end;
                    if forced {
                        break;
                    }
                }
                let cells = cell..c.max((cell + 1).min(p.cells.len()));
                let real = height(cells.clone());
                let over = p.above(cells, real.1);
                tries += 1;
                if real.0 <= est.0 + 0.01 && over <= above + 0.01 || tries > 3 {
                    break (segs, parts);
                }
                (est, above) = (real, over);
            };
            let (size, asc, desc) = est;
            let lh = size * p.style.line_spacing + above;
            let bottom = frame.height - frame.insets[3];
            if p.style.on_baselines {
                let down = frame.to_baseline(at.y + above + p.baseline(lh - above, asc, desc));
                if down > 0.0 {
                    // The line moves down, where there may be more or less room beside an obstacle.
                    at.y += down;
                    snapped = true;
                    continue;
                }
            }
            // A line may hang over by a little: the space below its descenders is empty.
            if !frame.unbounded && at.y + lh.min(above + asc + desc) > bottom + 0.5 {
                let top = at.top() + if snapped { frame.baselines.map_or(0.0, |b| b.0) } else { 0.01 };
                if (at.y <= top || pi == 0 && p.gap_above)
                    && at.frame + 1 == frames.len()
                    && at.column + 1 == at.columns.len()
                    && out.lines.is_empty()
                {
                    // A box shorter than one line still shows its first line.
                } else {
                    at.next_column(frames);
                    continue;
                }
            }
            let placed = parts.last().map_or(cell, |x| x.0.end);
            if !p.cells.is_empty() && placed == cell {
                // Nothing fits at this height.
                at.y += (lh * 0.25).max(1.0);
                if frame.unbounded && at.y > 1.0e6 {
                    out.overflow = Some(range.start + p.cells[cell].at);
                    break 'story;
                }
                continue;
            }
            let baseline = at.y + above + p.baseline(lh - above, asc, desc);
            if p.cells.is_empty() {
                let seg = segments.first().copied().unwrap_or((l, r));
                let x = match p.style.align {
                    TextAlign::Center => (seg.0 + seg.1) / 2.0,
                    TextAlign::Right => seg.1,
                    _ => seg.0,
                };
                out.lines.push(Line {
                    frame: at.frame,
                    column: at.column,
                    range: range.start..(range.end + 1).min(story.text.len().max(range.end)),
                    x,
                    width: 0.0,
                    top: at.y,
                    height: lh,
                    baseline,
                    highlights: Vec::new(),
                    runs: Vec::new(),
                    bars: Vec::new(),
                    objects: Vec::new(),
                    stops: Vec::new(),
                    first: true,
                    para: pi,
                    item: None,
                });
            }
            let done = placed >= p.cells.len();
            for (k, (cells, hy, forced)) in parts.iter().enumerate() {
                if cells.is_empty() {
                    continue;
                }
                let last = *forced || cells.end >= p.cells.len();
                let mut line = build_line(&p, (text, &bidi), cells.clone(), *hy, last, segments[k], cl, baseline);
                if first
                    && k == 0
                    && let (Some(m), Some((st, _))) = (&p.marker, &marker)
                {
                    let size = p.styles[p.items.first().map_or(0, |i| i.style)].size;
                    let (mut run, w) = simple_run(m, st, 0.0, baseline);
                    let gap = p.hang(size);
                    let x = line.x;
                    let mx = match p.style.list {
                        _ if p.style.list_indent > 0.0 => x - gap.max(w),
                        ListKind::Number(_) => x - gap.max(w + size * 0.35),
                        _ => x - gap + size * 0.35,
                    };
                    for g in &mut run.glyphs {
                        g.x += mx;
                    }
                    run.text.push(' ');
                    line.runs.insert(0, run);
                }
                let end = if cells.end >= p.cells.len() {
                    (range.end + 1).min(story.text.len().max(range.end))
                } else {
                    range.start + p.cells[cells.end].at
                };
                (line.frame, line.column, line.first) = (at.frame, at.column, first && k == 0);
                (line.top, line.height, line.range) = (at.y, lh, range.start + p.cells[cells.start].at..end);
                out.lines.push(line);
            }
            // What spacing adds below the story's last line takes no part in standing text at the bottom.
            let ends = p.gap_above && placed >= p.cells.len() && pi + 1 == paras.len();
            let used = if ends { at.y + lh.min(above + asc + desc) } else { at.y + lh };
            at.y += lh;
            out.used[at.frame] = out.used[at.frame].max(used);
            for c in p.cells[cell..placed].iter().filter(|c| c.glyphs.is_empty()) {
                let Some(o) = p.styles[p.items[c.item].style].object.as_ref().filter(|o| o.place != InlinePlace::Line) else { continue };
                at.stand_beside(o, &mut out);
            }
            cell = placed;
            first = false;
            if done {
                break;
            }
        }
        at.y += p.style.space_after * story.zoom;
        debug_assert!(p.index == pi);
    }
    if out.overflow.is_none() && limit < story.text.len() {
        out.overflow = Some(limit);
    }
    for (f, frame) in frames.iter().enumerate() {
        align_vertically(&mut out, f, frame);
    }
    out
}

struct Cursor {
    frame: usize,
    column: usize,
    y: f32,
    top: f32,
    columns: Vec<(f32, f32)>,
    exclusions: Vec<Exclusion>,
}

impl Cursor {
    fn new(frames: &[Frame]) -> Self {
        let mut c = Self { frame: 0, column: 0, y: 0.0, top: 0.0, columns: Vec::new(), exclusions: Vec::new() };
        c.enter(frames);
        c
    }
    fn top(&self) -> f32 {
        self.top
    }
    fn enter(&mut self, frames: &[Frame]) {
        if let Some(f) = frames.get(self.frame) {
            self.columns = f.column_rects();
            self.exclusions = f.exclusions.clone();
            self.top = f.insets[1];
        }
        self.y = self.top;
    }
    /// Put `o` at the edge of the column, with the lines from here on beside it.
    fn stand_beside(&mut self, o: &Inline, out: &mut Layout) {
        let Some((cl, cr)) = self.columns.get(self.column).copied() else { return };
        let to_left = o.place == InlinePlace::Left;
        // No space is lost between it and the edge, nor above it.
        let ([left, _, right, below], [w, h], half) = (around(o), o.size(), o.object.half_outline());
        let (wide, high, top) = (w + half + if to_left { right } else { left }, h + half + below, half);
        // Under what stands at that edge already.
        let mut y = self.y;
        for _ in 0..self.exclusions.len() {
            let (lo, hi) = if to_left { (cl, cl + wide) } else { (cr - wide, cr) };
            let in_way = self.exclusions.iter().filter(|e| e.span(y + 0.1, y + high - 0.1).is_some_and(|s| s.0 < hi && s.1 > lo));
            let Some(below) = in_way.flat_map(|e| &e.outline).map(|p| p.1).reduce(f32::max).filter(|b| *b > y) else { break };
            y = below;
        }
        let x = if to_left { cl + half } else { cr - half - w };
        let (a, b) = if to_left { (cl - 1.0e4, cl + wide) } else { (cr - wide, cr + 1.0e4) };
        self.exclusions.push(Exclusion { outline: vec![(a, y), (b, y), (b, y + high), (a, y + high)], ..Exclusion::default() });
        if let Some(line) = out.lines.last_mut() {
            line.objects.push(([x, y + top], o.clone()));
        }
        let used = &mut out.used[self.frame];
        *used = used.max(y + top + h);
    }

    fn next_column(&mut self, frames: &[Frame]) {
        self.column += 1;
        if self.column >= self.columns.len() {
            self.column = 0;
            self.frame += 1;
            self.enter(frames);
        } else {
            self.y = self.top;
        }
    }
}

fn place_drop_cap(p: &Shaped, text: &str, dc: &DropCap, at: &mut Cursor, out: &mut Layout, story: &Story<'_>) -> usize {
    let letters = (dc.letters as usize).min(p.cells.len().saturating_sub(1));
    if letters == 0 || p.cells[..letters].iter().any(|c| c.space) {
        return 0;
    }
    let lines = dc.lines.clamp(2, 10) as f32;
    let mut st = p.styles[p.items[p.cells[0].item].style].clone();
    let (size, asc, desc) = p.line_height(0..letters + 1);
    let lh = size * p.style.line_spacing;
    st.font = dc.font.clone().unwrap_or(st.font);
    (st.bold, st.italic, st.color) = (dc.bold.unwrap_or(st.bold), dc.italic.unwrap_or(st.italic), dc.color.unwrap_or(st.color));
    let face = resolve_face(&st.font, st.bold, st.italic);
    let cap = (face.cap_height / face.upem) as f32;
    if cap <= 0.0 {
        return 0;
    }
    // Its top meets the first line's capitals and its foot the last line's baseline.
    st.size = (lh * (lines - 1.0) + cap * size) / cap;
    st.underline = false;
    let top = at.y;
    let baseline = top + p.baseline(lh, asc, desc) + lh * (lines - 1.0);
    let end = p.cells[letters].at;
    let (x0, _) = at.columns[at.column];
    let x0 = x0 + p.style.indent_left;
    let (run, width) = simple_run(&text[..end], &st, x0, baseline);
    let gap = size * 0.3 * story.zoom.max(0.5);
    out.lines.push(Line {
        frame: at.frame,
        column: at.column,
        range: p.range.start..p.range.start + end,
        x: x0,
        width,
        top,
        height: lh * lines,
        baseline,
        highlights: Vec::new(),
        runs: vec![run],
        bars: Vec::new(),
        objects: Vec::new(),
        stops: vec![Stop { at: p.range.start, end: p.range.start + end, x: x0, width, rtl: false }],
        first: true,
        para: 0,
        item: None,
    });
    // The text starts beside its lower lines, and as many lines of it stand beside it as it is high.
    let raised = lh * f32::from(dc.raised.min(dc.lines.clamp(2, 10) - 1));
    let (t, b) = (top + 0.1, top + raised + lh * lines - lh * 0.2);
    at.y += raised;
    at.exclusions
        .push(Exclusion { outline: vec![(x0 - 1.0e4, t), (x0 + width + gap, t), (x0 + width + gap, b), (x0 - 1.0e4, b)], ..Exclusion::default() });
    letters
}

fn align_vertically(out: &mut Layout, f: usize, frame: &Frame) {
    if frame.valign == VAlign::Top || frame.unbounded || !frame.exclusions.is_empty() {
        return;
    }
    let free = (frame.height - frame.insets[3] - out.used[f]).max(0.0);
    let mut dy = if frame.valign == VAlign::Middle { free / 2.0 } else { free };
    if let Some((spacing, _)) = frame.baselines.filter(|_| out.on_baselines) {
        dy = (dy / spacing).floor() * spacing;
    }
    for l in out.lines.iter_mut().filter(|l| l.frame == f) {
        l.top += dy;
        l.baseline += dy;
        for b in l.bars.iter_mut().chain(&mut l.highlights) {
            b.rect[1] += dy;
        }
        for g in l.runs.iter_mut().flat_map(|r| &mut r.glyphs) {
            g.y += dy;
        }
        for o in &mut l.objects {
            o.0[1] += dy;
        }
    }
    out.used[f] += dy;
}

/// Flow with the text sized as `fit` asks.
pub fn flow_fitted(story: &Story<'_>, frames: &[Frame], drop_cap: Option<&DropCap>, fit: TextFit) -> Layout {
    let plain = flow(story, frames, drop_cap);
    let (lo, hi) = match fit {
        TextFit::None | TextFit::GrowBox => return plain,
        TextFit::ShrinkOnOverflow if plain.overflow.is_none() => return plain,
        TextFit::ShrinkOnOverflow => (0.1, 1.0),
        TextFit::BestFit if story.text.trim().is_empty() => return plain,
        TextFit::BestFit if plain.overflow.is_some() => (0.1, 1.0),
        TextFit::BestFit => (1.0, 40.0),
    };
    let (mut lo, mut hi) = (lo, hi);
    let mut best = plain;
    for _ in 0..14 {
        let mid = f32::sqrt(lo * hi);
        let mut s = story.clone();
        s.zoom = story.zoom * mid;
        let l = flow(&s, frames, drop_cap);
        // Best Fit never breaks inside a word to make text larger.
        let split = fit == TextFit::BestFit && splits_word(&l, story.text);
        if l.overflow.is_none() && !split {
            best = l;
            lo = mid;
        } else {
            hi = mid;
        }
    }
    best
}

fn splits_word(l: &Layout, text: &str) -> bool {
    l.lines.iter().any(|line| {
        let e = line.range.end;
        let before = text.get(..e).and_then(|t| t.chars().next_back());
        let after = text.get(e..).and_then(|t| t.chars().next());
        matches!((before, after), (Some(a), Some(b)) if a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric())
    })
}

/// The height `story` needs in a frame `width` wide, margins included.
pub fn needed_height(story: &Story<'_>, mut frame: Frame, drop_cap: Option<&DropCap>) -> f32 {
    frame.unbounded = true;
    frame.valign = VAlign::Top;
    let bottom = frame.insets[3];
    let l = flow(story, &[frame], drop_cap);
    l.used.first().copied().unwrap_or(0.0) + bottom
}

#[cfg(test)]
mod tests;
