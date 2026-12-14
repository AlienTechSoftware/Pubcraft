//! The formatting a publication object can carry beyond its basic fields: rich text, fills,
//! outlines, effects, picture adjustments, table layout and WordArt.
//!
//! Every type here has a `Default` that means "as before this existed", and every field that uses
//! one is `#[serde(default)]`, so publications saved by older versions keep opening. The tests in
//! `tests/file_compat.rs` hold that.

use std::ops::Range;
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub type Rgba = [u8; 4];

/// Encoded image file bytes (PNG, JPEG, ...). Clones share storage, so undo snapshots of a
/// publication full of photographs stay cheap.
#[derive(Clone)]
pub struct ImageBytes(Arc<[u8]>);

impl ImageBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes.into())
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// Identifies the shared storage, for caches. Two images with different keys may still hold
    /// equal bytes.
    pub fn key(&self) -> usize {
        self.0.as_ptr() as usize
    }
}

impl std::ops::Deref for ImageBytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for ImageBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ImageBytes({} bytes)", self.0.len())
    }
}

impl PartialEq for ImageBytes {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Serialize for ImageBytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use base64::Engine as _;
        serializer.serialize_str(&base64::engine::general_purpose::STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for ImageBytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Version 0.1 wrote the bytes as a JSON array of numbers.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Base64(String),
            Numbers(Vec<u8>),
        }
        match Stored::deserialize(deserializer)? {
            Stored::Numbers(bytes) => Ok(Self::new(bytes)),
            Stored::Base64(text) => {
                use base64::Engine as _;
                base64::engine::general_purpose::STANDARD.decode(text.as_bytes()).map(Self::new).map_err(serde::de::Error::custom)
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Baseline {
    #[default]
    Normal,
    Superscript,
    Subscript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Caps {
    #[default]
    None,
    AllCaps,
    SmallCaps,
}

/// Text effects from the Text Box Tools ribbon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextEffect {
    #[default]
    None,
    Shadow,
    Outline,
    Emboss,
    Engrave,
}

/// Character formatting that overrides the text box's own. `None` leaves a property alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CharPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strike: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgba>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight: Option<Rgba>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Baseline>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caps: Option<Caps>,
    /// Extra space after each character, in points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracking: Option<f32>,
    /// Horizontal scaling, 1.0 = 100%.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<TextEffect>,
    /// Hyperlink target; empty removes a link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl CharPatch {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// `self` with every property `over` sets replaced.
    pub fn merged(&self, over: &Self) -> Self {
        macro_rules! pick {
            ($($f:ident),*) => { Self { $($f: over.$f.clone().or_else(|| self.$f.clone())),* } };
        }
        pick!(font, size, bold, italic, underline, strike, color, highlight, baseline, caps, tracking, scale, effect, link)
    }
}

/// Formatting of the bytes `start..end` of a story.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
    pub fmt: CharPatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ListKind {
    #[default]
    None,
    Bullet(BulletStyle),
    Number(NumberStyle),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BulletStyle {
    #[default]
    Disc,
    Circle,
    Square,
    Dash,
    Arrow,
    Check,
    Star,
    Diamond,
}

impl BulletStyle {
    pub const ALL: [Self; 8] = [Self::Disc, Self::Circle, Self::Square, Self::Dash, Self::Arrow, Self::Check, Self::Star, Self::Diamond];

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Disc => "\u{2022}",
            Self::Circle => "\u{25CB}",
            Self::Square => "\u{25AA}",
            Self::Dash => "\u{2013}",
            Self::Arrow => "\u{25BA}",
            Self::Check => "\u{221A}",
            Self::Star => "*",
            Self::Diamond => "\u{25CA}",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NumberStyle {
    #[default]
    Decimal,
    DecimalParen,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

impl NumberStyle {
    pub const ALL: [Self; 6] = [Self::Decimal, Self::DecimalParen, Self::LowerAlpha, Self::UpperAlpha, Self::LowerRoman, Self::UpperRoman];

    pub fn format(self, n: u32) -> String {
        match self {
            Self::Decimal => format!("{n}."),
            Self::DecimalParen => format!("{n})"),
            Self::LowerAlpha => format!("{}.", alpha(n)),
            Self::UpperAlpha => format!("{}.", alpha(n).to_uppercase()),
            Self::LowerRoman => format!("{}.", roman(n)),
            Self::UpperRoman => format!("{}.", roman(n).to_uppercase()),
        }
    }
}

fn alpha(n: u32) -> String {
    let mut n = n.max(1);
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push((b'a' + (n % 26) as u8) as char);
        n /= 26;
    }
    out.iter().rev().collect()
}

fn roman(n: u32) -> String {
    const TABLE: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut n = n.clamp(1, 3999);
    let mut out = String::new();
    for (value, sign) in TABLE {
        while n >= value {
            out.push_str(sign);
            n -= value;
        }
    }
    out
}

/// Which part of the text after a tab stands at the stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TabAlign {
    #[default]
    Left,
    Center,
    Right,
    /// The decimal point, or the end of a number without one.
    Decimal,
}

impl TabAlign {
    pub const ALL: [Self; 4] = [Self::Left, Self::Center, Self::Right, Self::Decimal];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Center => "Centre",
            Self::Right => "Right",
            Self::Decimal => "Decimal",
        }
    }
}

/// What fills the space a tab leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TabLeader {
    #[default]
    None,
    Dots,
    Dashes,
    Line,
}

impl TabLeader {
    pub const ALL: [Self; 4] = [Self::None, Self::Dots, Self::Dashes, Self::Line];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Dots => "Dots",
            Self::Dashes => "Dashes",
            Self::Line => "Line",
        }
    }

    pub fn glyph(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Dots => Some("."),
            Self::Dashes => Some("-"),
            Self::Line => Some("_"),
        }
    }
}

/// A place the Tab key goes to, measured from the column's left edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TabStop {
    pub at: f32,
    pub align: TabAlign,
    pub leader: TabLeader,
}

impl TabStop {
    /// In order, one to a place, and none that is nowhere.
    pub fn tidy(stops: &[Self]) -> Vec<Self> {
        let mut out: Vec<Self> = stops.iter().filter(|s| s.at.is_finite() && s.at > 0.0 && s.at <= 10_000.0).copied().collect();
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        out.dedup_by(|b, a| (b.at - a.at).abs() < 0.5);
        out.truncate(64);
        out
    }
}

/// Paragraph formatting that overrides the text box's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ParaPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<crate::model::TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_left: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_right: Option<f32>,
    /// Extra indent of the first line; negative hangs it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_line: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<ListKind>,
    /// List level, 0 = outermost.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// The number a numbered list restarts at here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_from: Option<u32>,
    /// Tab stops; an empty list takes them all away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<Vec<TabStop>>,
    /// Lines stand on the page's baseline guides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_baselines: Option<bool>,
}

impl ParaPatch {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn merged(&self, over: &Self) -> Self {
        macro_rules! pick {
            ($($f:ident),*) => { Self { $($f: over.$f.clone().or_else(|| self.$f.clone())),* } };
        }
        pick!(align, line_spacing, space_before, space_after, indent_left, indent_right, first_line, list, level, number_from, tabs, on_baselines)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

/// Text Fit on the Text Box Tools ribbon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextFit {
    #[default]
    None,
    /// Shrinks or grows the text so it just fills the box.
    BestFit,
    /// Shrinks the text only when it would overflow.
    ShrinkOnOverflow,
    /// Grows the box to hold the text.
    GrowBox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextFlowDirection {
    #[default]
    Horizontal,
    /// Turned a quarter clockwise.
    Rotate90,
    /// Turned a quarter anticlockwise.
    Rotate270,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DropCap {
    /// Lines of text the capital spans.
    pub lines: u8,
    /// Letters set large.
    pub letters: u8,
}

/// Everything about a text box's text beyond its base format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RichText {
    /// Character formatting over byte ranges of the text: sorted, not overlapping, never empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<TextSpan>,
    /// Paragraph formatting by paragraph number.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paras: Vec<ParaPatch>,
    /// Formatting of the whole box that the base fields have no place for.
    #[serde(skip_serializing_if = "CharPatch::is_empty")]
    pub base: CharPatch,
    #[serde(skip_serializing_if = "ParaPatch::is_empty")]
    pub base_para: ParaPatch,
    pub columns: u8,
    pub column_gap: f32,
    pub valign: VAlign,
    pub fit: TextFit,
    pub direction: TextFlowDirection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_cap: Option<DropCap>,
    /// Left, top, right and bottom margins, when they are not all `margin_pt`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insets: Option<[f32; 4]>,
    /// Set lines as Publisher does: the gap a font asks for between lines lies above its letters,
    /// and what line spacing adds below them. Otherwise both are shared out evenly.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gap_above: bool,
}

impl RichText {
    /// Lay `patch` over `range`, splitting and joining spans as needed.
    pub fn format(&mut self, range: Range<usize>, patch: &CharPatch) {
        if range.is_empty() || patch.is_empty() {
            return;
        }
        let mut out: Vec<TextSpan> = Vec::with_capacity(self.spans.len() + 2);
        let mut at = range.start;
        for span in std::mem::take(&mut self.spans) {
            if span.end <= range.start || span.start >= range.end {
                if span.start >= range.end && at < range.end {
                    out.push(TextSpan { start: at, end: range.end, fmt: patch.clone() });
                    at = range.end;
                }
                out.push(span);
                continue;
            }
            if span.start < range.start {
                out.push(TextSpan { start: span.start, end: range.start, fmt: span.fmt.clone() });
            }
            let inner = span.start.max(range.start)..span.end.min(range.end);
            if at < inner.start {
                out.push(TextSpan { start: at, end: inner.start, fmt: patch.clone() });
            }
            out.push(TextSpan { start: inner.start, end: inner.end, fmt: span.fmt.merged(patch) });
            at = inner.end;
            if span.end > range.end {
                out.push(TextSpan { start: range.end, end: span.end, fmt: span.fmt });
            }
        }
        if at < range.end {
            out.push(TextSpan { start: at, end: range.end, fmt: patch.clone() });
        }
        self.spans = out;
        self.tidy();
    }

    /// Remove character formatting from `range`.
    pub fn clear_format(&mut self, range: Range<usize>) {
        let mut out = Vec::with_capacity(self.spans.len() + 1);
        for span in std::mem::take(&mut self.spans) {
            if span.end <= range.start || span.start >= range.end {
                out.push(span);
                continue;
            }
            if span.start < range.start {
                out.push(TextSpan { start: span.start, end: range.start, fmt: span.fmt.clone() });
            }
            if span.end > range.end {
                out.push(TextSpan { start: range.end, end: span.end, fmt: span.fmt });
            }
        }
        self.spans = out;
        self.tidy();
    }

    /// The overrides in force for the character starting at byte `at`.
    pub fn patch_at(&self, at: usize) -> CharPatch {
        self.spans.iter().find(|s| s.start <= at && at < s.end).map(|s| s.fmt.clone()).unwrap_or_default()
    }

    /// Set paragraph formatting for paragraphs `range`.
    pub fn format_paras(&mut self, range: Range<usize>, patch: &ParaPatch) {
        if self.paras.len() < range.end {
            self.paras.resize(range.end, ParaPatch::default());
        }
        for p in &mut self.paras[range] {
            *p = p.merged(patch);
        }
        self.tidy();
    }

    pub fn para(&self, index: usize) -> ParaPatch {
        self.paras.get(index).cloned().unwrap_or_default()
    }

    /// Keep formatting in step with replacing `removed` bytes at `at` by `inserted`. Inserted text
    /// takes the formatting of the character before it, as Publisher does.
    pub fn splice(&mut self, old_text: &str, at: usize, removed: usize, inserted: &str) {
        let end = at + removed;
        let delta = inserted.len();
        for s in &mut self.spans {
            let grows = s.start < at && at <= s.end || (at == 0 && s.start == 0 && s.end > 0);
            let map_start = |p: usize| {
                if p <= at && !(p == at && removed == 0) {
                    p
                } else if p >= end {
                    p - removed + delta
                } else {
                    at + delta
                }
            };
            let map_end = |p: usize| {
                if p < at {
                    p
                } else if p == at {
                    if grows { at + delta } else { at }
                } else if p >= end {
                    p - removed + delta
                } else if grows {
                    at + delta
                } else {
                    at
                }
            };
            let start = if grows && s.start <= at { s.start } else { map_start(s.start) };
            s.end = map_end(s.end);
            s.start = start;
        }
        if !self.paras.is_empty() {
            let first = old_text[..at].matches('\n').count();
            let gone = old_text[at..end].matches('\n').count();
            let added = inserted.matches('\n').count();
            if first < self.paras.len() {
                let keep = self.paras[first].clone();
                let to = (first + 1 + gone).min(self.paras.len());
                self.paras.splice(first + 1..to, std::iter::repeat_n(keep, added));
            }
        }
        self.tidy();
    }

    fn tidy(&mut self) {
        self.spans.retain(|s| s.start < s.end && !s.fmt.is_empty());
        self.spans.sort_by_key(|s| s.start);
        let mut out: Vec<TextSpan> = Vec::with_capacity(self.spans.len());
        for span in self.spans.drain(..) {
            match out.last_mut() {
                Some(last) if last.end == span.start && last.fmt == span.fmt => last.end = span.end,
                _ => out.push(span),
            }
        }
        self.spans = out;
        while self.paras.last().is_some_and(ParaPatch::is_empty) {
            self.paras.pop();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Fills, outlines and effects
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    /// 0.0 to 1.0.
    pub at: f32,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternKind {
    Horizontal,
    Vertical,
    DiagonalUp,
    DiagonalDown,
    Grid,
    Trellis,
    Dots,
    Checker,
}

impl PatternKind {
    pub const ALL: [Self; 8] =
        [Self::Horizontal, Self::Vertical, Self::DiagonalUp, Self::DiagonalDown, Self::Grid, Self::Trellis, Self::Dots, Self::Checker];

    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal lines",
            Self::Vertical => "Vertical lines",
            Self::DiagonalUp => "Upward diagonal",
            Self::DiagonalDown => "Downward diagonal",
            Self::Grid => "Grid",
            Self::Trellis => "Trellis",
            Self::Dots => "Dots",
            Self::Checker => "Checkerboard",
        }
    }
}

/// A fill richer than one colour. Objects keep their plain `fill` colour beside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FillStyle {
    /// `angle` in degrees clockwise: 0 runs left to right, 90 top to bottom.
    Linear {
        angle: f32,
        stops: Vec<GradientStop>,
    },
    /// From the centre out.
    Radial {
        stops: Vec<GradientStop>,
    },
    Pattern {
        kind: PatternKind,
        fore: Rgba,
        back: Rgba,
    },
    /// A picture stretched over the object, or tiled at its own size.
    Picture {
        image: ImageBytes,
        tile: bool,
    },
}

impl FillStyle {
    pub fn two_color(angle: f32, from: Rgba, to: Rgba) -> Self {
        Self::Linear { angle, stops: vec![GradientStop { at: 0.0, color: from }, GradientStop { at: 1.0, color: to }] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DashKind {
    #[default]
    Solid,
    Dot,
    Dash,
    DashDot,
    LongDash,
    LongDashDot,
}

impl DashKind {
    pub const ALL: [Self; 6] = [Self::Solid, Self::Dot, Self::Dash, Self::DashDot, Self::LongDash, Self::LongDashDot];

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Dot => "Dots",
            Self::Dash => "Dashes",
            Self::DashDot => "Dash dot",
            Self::LongDash => "Long dashes",
            Self::LongDashDot => "Long dash dot",
        }
    }

    /// On and off lengths for a line `width` points wide; empty for a solid line.
    pub fn lengths(self, width: f32) -> Vec<f32> {
        let w = width.max(0.5);
        let units: &[f32] = match self {
            Self::Solid => &[],
            Self::Dot => &[1.0, 2.0],
            Self::Dash => &[4.0, 3.0],
            Self::DashDot => &[4.0, 3.0, 1.0, 3.0],
            Self::LongDash => &[8.0, 3.0],
            Self::LongDashDot => &[8.0, 3.0, 1.0, 3.0],
        };
        units.iter().map(|u| u * w).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ArrowHead {
    #[default]
    None,
    Triangle,
    Open,
    Stealth,
    Diamond,
    Oval,
}

impl ArrowHead {
    pub const ALL: [Self; 6] = [Self::None, Self::Triangle, Self::Open, Self::Stealth, Self::Diamond, Self::Oval];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No arrow",
            Self::Triangle => "Arrow",
            Self::Open => "Open arrow",
            Self::Stealth => "Stealth arrow",
            Self::Diamond => "Diamond",
            Self::Oval => "Oval",
        }
    }
}

/// Shape formatting beyond a plain fill and outline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ShapeStyle {
    /// An Office AutoShape by its Open XML name (`"heart"`, `"star7"`); it wins over the basic
    /// `shape_kind`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Adjust-handle values; missing ones take the shape's defaults.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub adjust: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<FillStyle>,
    /// An outline drawn by hand; it wins over the preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<crate::outline::FreePath>,
    /// A line between two objects, drawn again when they move.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector: Option<crate::outline::Connector>,
    pub dash: DashKind,
    pub arrow_start: ArrowHead,
    pub arrow_end: ArrowHead,
    /// Text typed into the shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Box<crate::model::TextBoxData>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub color: Rgba,
    pub dx: f32,
    pub dy: f32,
    pub blur: f32,
}

impl Default for Shadow {
    fn default() -> Self {
        Self { color: [0, 0, 0, 100], dx: 3.0, dy: 3.0, blur: 4.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Glow {
    pub color: Rgba,
    pub radius: f32,
}

/// How text in boxes below an object runs around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WrapMode {
    /// Text runs underneath.
    #[default]
    None,
    /// Around the object's rectangle.
    Square,
    /// Around the object's outline.
    Tight,
    /// Above and below only.
    TopAndBottom,
}

impl WrapMode {
    pub const ALL: [Self; 4] = [Self::None, Self::Square, Self::Tight, Self::TopAndBottom];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Square => "Square",
            Self::Tight => "Tight",
            Self::TopAndBottom => "Top and Bottom",
        }
    }
}

/// What every kind of object can have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ObjectProps {
    pub flip_h: bool,
    pub flip_v: bool,
    pub wrap: WrapMode,
    /// Space kept between the object and text that wraps around it.
    pub wrap_gap: f32,
    /// The outline tight text keeps to, when it was edited: fractions of the object's size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap_points: Option<Vec<[f32; 2]>>,
    /// Replaces the plain shadow the object's `shadow` switch gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    /// Opacity of a mirror image below the object, 0 for none.
    pub reflection: f32,
    /// A web address, `mailto:` address, or `page:3` / `bookmark:Name` inside the publication.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The name of a bookmark on this object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bookmark: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alt_text: String,
    /// A text box's fill when it is more than one colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<FillStyle>,
    /// The dash of a text box's or picture's outline.
    pub dash: DashKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_art: Option<BorderArt>,
}

/// A frame of small repeated shapes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BorderArt {
    /// AutoShape name.
    pub shape: String,
    /// Size of each shape in points.
    pub size: f32,
    pub color: Rgba,
    pub second: Option<Rgba>,
}

impl BorderArt {
    /// The gallery: name and shape.
    pub const GALLERY: [(&'static str, &'static str); 12] = [
        ("Stars", "star5"),
        ("Hearts", "heart"),
        ("Diamonds", "diamond"),
        ("Dots", "ellipse"),
        ("Squares", "rect"),
        ("Suns", "sun"),
        ("Moons", "moon"),
        ("Clouds", "cloud"),
        ("Bursts", "star12"),
        ("Arrows", "chevron"),
        ("Crosses", "plus"),
        ("Drops", "teardrop"),
    ];
}

// ---------------------------------------------------------------------------------------------
// Pictures
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Recolor {
    #[default]
    None,
    Grayscale,
    Sepia,
    Washout,
    BlackAndWhite,
    /// Shades of one colour.
    Tint(Rgba),
}

/// Picture Tools adjustments. The original image stays untouched, so Reset Picture is exact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PictureEdit {
    /// Cropped from the left, top, right and bottom, as fractions of the original.
    pub crop: [f32; 4],
    /// Crop to this AutoShape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop_shape: Option<String>,
    /// -1.0 to 1.0.
    pub brightness: f32,
    /// -1.0 to 1.0.
    pub contrast: f32,
    pub recolor: Recolor,
    /// Pixels near this colour become transparent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transparent: Option<[u8; 3]>,
    /// The file the picture was linked from, for the Graphics Manager.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CellStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<Rgba>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<crate::model::TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valign: Option<VAlign>,
    #[serde(skip_serializing_if = "CharPatch::is_empty")]
    pub text: CharPatch,
    #[serde(skip_serializing_if = "ParaPatch::is_empty")]
    pub para: ParaPatch,
    /// Left, top, right and bottom margins; `None` keeps the table's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insets: Option<[f32; 4]>,
    /// Left, top, right and bottom borders; `None` keeps the table's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub borders: Option<[Option<(Rgba, f32)>; 4]>,
    /// Lines from corner to corner: down to the right, up to the right.
    pub diagonals: [bool; 2],
}

/// A cell covering more than one row or column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellMerge {
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
}

impl CellMerge {
    pub fn contains(&self, row: usize, col: usize) -> bool {
        (self.row..self.row + self.rows).contains(&row) && (self.col..self.col + self.cols).contains(&col)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TableLayout {
    /// Column widths as shares of the table's width; empty means equal.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub col_widths: Vec<f32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub row_heights: Vec<f32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub merges: Vec<CellMerge>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<(usize, usize, CellStyle)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Rgba>,
    /// Grow rows so their text fits.
    pub grow_to_fit: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_margin: Option<f32>,
    /// As `RichText::gap_above`, for every cell.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gap_above: bool,
}

// ---------------------------------------------------------------------------------------------
// WordArt
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WordArtStyle {
    /// A DrawingML text warp (`"textArchUp"`); empty sets the text straight.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub warp: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub adjust: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<FillStyle>,
    pub outline_width: f32,
    /// Extra space after each character, in points.
    pub tracking: f32,
    /// Letters stacked top to bottom.
    pub vertical: bool,
    /// Every letter as tall as the capitals.
    pub even_height: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> CharPatch {
        CharPatch { bold: Some(true), ..Default::default() }
    }
    fn red() -> CharPatch {
        CharPatch { color: Some([255, 0, 0, 255]), ..Default::default() }
    }
    fn ranges(r: &RichText) -> Vec<(usize, usize)> {
        r.spans.iter().map(|s| (s.start, s.end)).collect()
    }

    #[test]
    fn formatting_splits_and_joins_spans() {
        let mut r = RichText::default();
        r.format(2..10, &bold());
        r.format(5..7, &red());
        assert_eq!(ranges(&r), [(2, 5), (5, 7), (7, 10)]);
        assert_eq!(r.patch_at(6).bold, Some(true));
        assert_eq!(r.patch_at(6).color, Some([255, 0, 0, 255]));
        assert_eq!(r.patch_at(8).color, None);
        r.clear_format(5..7);
        assert_eq!(ranges(&r), [(2, 5), (7, 10)]);
        r.format(0..12, &bold());
        assert_eq!(ranges(&r), [(0, 12)], "equal neighbours join");
    }

    #[test]
    fn formatting_fills_the_gaps_between_spans() {
        let mut r = RichText::default();
        r.format(2..4, &red());
        r.format(6..8, &red());
        r.format(0..10, &bold());
        assert_eq!(ranges(&r), [(0, 2), (2, 4), (4, 6), (6, 8), (8, 10)]);
        assert!(r.spans.iter().all(|s| s.fmt.bold == Some(true)));
    }

    #[test]
    fn typing_extends_the_span_before_it_and_moves_later_ones() {
        let text = "one two three";
        let mut r = RichText::default();
        r.format(4..7, &bold());
        r.format(8..13, &red());
        // Typing at the end of "two" stays bold; at its start it does not.
        let mut end = r.clone();
        end.splice(text, 7, 0, "xx");
        assert_eq!(ranges(&end), [(4, 9), (10, 15)]);
        let mut start = r.clone();
        start.splice(text, 4, 0, "xx");
        assert_eq!(ranges(&start), [(6, 9), (10, 15)]);
        // Deleting across both spans keeps what is left of each.
        let mut cut = r.clone();
        cut.splice(text, 5, 5, "");
        assert_eq!(ranges(&cut), [(4, 5), (5, 8)]);
    }

    #[test]
    fn paragraph_formats_follow_their_paragraphs() {
        let text = "a\nb\nc";
        let mut r = RichText::default();
        let centred = ParaPatch { align: Some(crate::model::TextAlign::Center), ..Default::default() };
        r.format_paras(1..2, &centred);
        // A new paragraph before moves it down, Enter inside it copies it, deleting it drops it.
        let mut before = r.clone();
        before.splice(text, 0, 0, "x\n");
        assert_eq!(before.para(2), centred);
        let mut inside = r.clone();
        inside.splice(text, 3, 0, "\n");
        assert_eq!((inside.para(1), inside.para(2)), (centred.clone(), centred.clone()));
        let mut gone = r.clone();
        gone.splice(text, 1, 2, "");
        assert!(gone.paras.is_empty());
    }

    #[test]
    fn list_numbers_in_every_style() {
        let f = |s: NumberStyle, n| s.format(n);
        assert_eq!(f(NumberStyle::Decimal, 12), "12.");
        assert_eq!(f(NumberStyle::LowerAlpha, 1), "a.");
        assert_eq!(f(NumberStyle::LowerAlpha, 27), "aa.");
        assert_eq!(f(NumberStyle::UpperAlpha, 52), "AZ.");
        assert_eq!(f(NumberStyle::LowerRoman, 14), "xiv.");
        assert_eq!(f(NumberStyle::UpperRoman, 1994), "MCMXCIV.");
    }

    #[test]
    fn images_read_both_stored_forms() {
        let image = ImageBytes::new(vec![1, 2, 250]);
        let json = serde_json::to_string(&image).unwrap();
        assert_eq!(json, "\"AQL6\"");
        assert_eq!(serde_json::from_str::<ImageBytes>(&json).unwrap(), image);
        assert_eq!(serde_json::from_str::<ImageBytes>("[1,2,250]").unwrap(), image);
    }
}
