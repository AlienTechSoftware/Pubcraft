//! The formatting a publication object can carry beyond its basic fields: rich text, fills,
//! outlines, effects, picture adjustments, table layout and WordArt.
//!
//! Every type here has a `Default` that means "as before this existed", and every field that uses
//! one is `#[serde(default)]`, so publications saved by older versions keep opening. The tests in
//! `tests/file_compat.rs` hold that.

mod look;

pub use look::*;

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

/// How an underline is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UnderlineStyle {
    #[default]
    Single,
    /// Under the words, not under the spaces between them.
    Words,
    Double,
    Dotted,
    Thick,
    Dash,
    DotDash,
    DotDotDash,
    Wavy,
    WavyHeavy,
    WavyDouble,
    DottedHeavy,
    DashHeavy,
    DashLong,
    DashLongHeavy,
    DotDashHeavy,
    DotDotDashHeavy,
}

impl UnderlineStyle {
    /// In the order of Publisher's Font dialog.
    pub const ALL: [Self; 17] = [
        Self::Single,
        Self::Words,
        Self::Double,
        Self::Dotted,
        Self::Thick,
        Self::Dash,
        Self::DotDash,
        Self::DotDotDash,
        Self::Wavy,
        Self::WavyHeavy,
        Self::WavyDouble,
        Self::DottedHeavy,
        Self::DashHeavy,
        Self::DashLong,
        Self::DashLongHeavy,
        Self::DotDashHeavy,
        Self::DotDotDashHeavy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Words => "Words only",
            Self::Double => "Double",
            Self::Dotted => "Dotted",
            Self::Thick => "Thick",
            Self::Dash => "Dashes",
            Self::DotDash => "Dot dash",
            Self::DotDotDash => "Dot dot dash",
            Self::Wavy => "Wavy",
            Self::WavyHeavy => "Heavy wave",
            Self::WavyDouble => "Double wave",
            Self::DottedHeavy => "Heavy dots",
            Self::DashHeavy => "Heavy dashes",
            Self::DashLong => "Long dashes",
            Self::DashLongHeavy => "Heavy long dashes",
            Self::DotDashHeavy => "Heavy dot dash",
            Self::DotDotDashHeavy => "Heavy dot dot dash",
        }
    }

    /// Its thickness, as a multiple of the font's own underline.
    pub fn weight(self) -> f32 {
        match self {
            Self::Thick | Self::DottedHeavy | Self::DashHeavy | Self::DashLongHeavy | Self::DotDashHeavy | Self::DotDotDashHeavy => 2.0,
            Self::WavyHeavy => 1.8,
            _ => 1.0,
        }
    }

    /// Lengths of its marks and gaps, as multiples of the font's own underline; empty when it has none.
    pub fn dashes(self) -> &'static [f32] {
        match self {
            Self::Dotted => &[1.5, 1.5],
            Self::DottedHeavy => &[2.0, 2.0],
            Self::Dash | Self::DashHeavy => &[5.0, 3.0],
            Self::DashLong | Self::DashLongHeavy => &[10.0, 4.0],
            Self::DotDash | Self::DotDashHeavy => &[6.0, 2.5, 2.0, 2.5],
            Self::DotDotDash | Self::DotDotDashHeavy => &[6.0, 2.5, 2.0, 2.5, 2.0, 2.5],
            _ => &[],
        }
    }

    pub fn is_wave(self) -> bool {
        matches!(self, Self::Wavy | Self::WavyHeavy | Self::WavyDouble)
    }
}

/// Which of a font's joined letters are used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Ligatures {
    None,
    /// The ones meant for every text, such as fi.
    #[default]
    Standard,
    /// The ones for show as well, such as ct.
    Discretionary,
    /// The standard ones and those of old prints.
    Historical,
    All,
}

impl Ligatures {
    pub const ALL: [Self; 5] = [Self::None, Self::Standard, Self::Discretionary, Self::Historical, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No ligatures",
            Self::Standard => "Standard",
            Self::Discretionary => "Standard and discretionary",
            Self::Historical => "Standard and historical",
            Self::All => "All ligatures",
        }
    }
}

/// How a font's figures look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Figures {
    /// As the font has them.
    #[default]
    Default,
    /// All as high as capitals, each as wide as it needs.
    ProportionalLining,
    /// All as high as capitals and equally wide, for columns.
    TabularLining,
    /// With the ups and downs of small letters.
    ProportionalOldStyle,
    TabularOldStyle,
}

impl Figures {
    pub const ALL: [Self; 5] = [Self::Default, Self::ProportionalLining, Self::TabularLining, Self::ProportionalOldStyle, Self::TabularOldStyle];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::ProportionalLining => "Proportional lining",
            Self::TabularLining => "Tabular lining",
            Self::ProportionalOldStyle => "Proportional old-style",
            Self::TabularOldStyle => "Tabular old-style",
        }
    }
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
    /// Effects beyond those; a plain one removes them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<std::sync::Arc<TextLook>>,
    /// Hyperlink target; empty removes a link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// How the underline looks; it only shows where `underline` is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline_style: Option<UnderlineStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ligatures: Option<Ligatures>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figures: Option<Figures>,
    /// One of the font's stylistic sets, 1 to 20; 0 for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_set: Option<u8>,
    /// The font's letters with flourishes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swash: Option<bool>,
    /// The font's other letter shapes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alternates: Option<bool>,
    /// Letters fitted to each other, as in AV.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kerning: Option<bool>,
    /// The language of the words, as `de` or `pt-BR`, for spelling and hyphenation; empty for the
    /// publication's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// What stands in the text where this is; its character is [`OBJECT`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<Inline>,
}

/// The character an object in the text has.
pub const OBJECT: char = '\u{fffc}';

/// Where an object in the text stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InlinePlace {
    /// On the line, as a letter does.
    #[default]
    Line,
    /// At the left edge below its line, with the text beside it.
    Left,
    Right,
}

impl InlinePlace {
    pub const ALL: [Self; 3] = [Self::Line, Self::Left, Self::Right];

    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "In line with text",
            Self::Left => "Left of the text",
            Self::Right => "Right of the text",
        }
    }
}

/// An object that stands in the text and moves with it. Clones share it.
#[derive(Clone, Debug)]
pub struct Inline(Arc<InlineObject>);

/// Its place on a page in `object` means nothing, its size does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InlineObject {
    #[serde(default)]
    pub place: InlinePlace,
    pub object: crate::model::PubObject,
}

impl Inline {
    pub fn new(place: InlinePlace, object: crate::model::PubObject) -> Self {
        Self(Arc::new(InlineObject { place, object }))
    }

    /// Width and height, as far as they make sense.
    pub fn size(&self) -> [f32; 2] {
        [self.object.rect_pt[2], self.object.rect_pt[3]].map(|v| if v.is_finite() { v.clamp(0.0, 5000.0) } else { 0.0 })
    }
}

impl std::ops::Deref for Inline {
    type Target = InlineObject;
    fn deref(&self) -> &InlineObject {
        &self.0
    }
}

impl PartialEq for Inline {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Serialize for Inline {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Inline {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        InlineObject::deserialize(deserializer).map(|o| Self(Arc::new(o)))
    }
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
        pick!(
            font,
            size,
            bold,
            italic,
            underline,
            strike,
            color,
            highlight,
            baseline,
            caps,
            tracking,
            scale,
            effect,
            look,
            link,
            underline_style,
            ligatures,
            figures,
            style_set,
            swash,
            alternates,
            kerning,
            lang,
            object
        )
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
    /// Any character.
    Own(char),
}

impl BulletStyle {
    pub const ALL: [Self; 8] = [Self::Disc, Self::Circle, Self::Square, Self::Dash, Self::Arrow, Self::Check, Self::Star, Self::Diamond];

    pub fn glyph(self) -> String {
        let one = match self {
            Self::Own(c) => return c.to_string(),
            Self::Disc => "\u{2022}",
            Self::Circle => "\u{25CB}",
            Self::Square => "\u{25AA}",
            Self::Dash => "\u{2013}",
            Self::Arrow => "\u{25BA}",
            Self::Check => "\u{221A}",
            Self::Star => "*",
            Self::Diamond => "\u{25CA}",
        };
        one.to_owned()
    }

    /// The bullet that looks like `c`.
    pub fn of_char(c: char) -> Self {
        match c {
            '\u{2022}' | '\u{b7}' | '\u{22c5}' | '\u{f0b7}' | '\u{25cf}' => Self::Disc,
            '\u{25cb}' => Self::Circle,
            '\u{25aa}' => Self::Square,
            '\u{2013}' => Self::Dash,
            '\u{25ba}' => Self::Arrow,
            '\u{221a}' => Self::Check,
            '*' | '\u{2217}' => Self::Star,
            '\u{25ca}' => Self::Diamond,
            c if c.is_control() || c.is_whitespace() || ('\u{e000}'..='\u{f8ff}').contains(&c) => Self::Disc,
            c => Self::Own(c),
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
    /// 01, 02, 03
    LeadingZero,
    /// 1st, 2nd, 3rd
    Ordinal,
    /// One, Two, Three
    Words,
    /// First, Second, Third
    OrdinalWords,
}

/// What stands around the numbers of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NumberEnd {
    #[default]
    Period,
    Plain,
    Paren,
    Parens,
    Colon,
    Square,
    DoubleSquare,
    Hyphens,
}

impl NumberEnd {
    pub const ALL: [Self; 8] = [Self::Period, Self::Plain, Self::Paren, Self::Parens, Self::Colon, Self::Square, Self::DoubleSquare, Self::Hyphens];

    pub fn around(self, n: &str) -> String {
        match self {
            Self::Period => format!("{n}."),
            Self::Plain => n.to_owned(),
            Self::Paren => format!("{n})"),
            Self::Parens => format!("({n})"),
            Self::Colon => format!("{n}:"),
            Self::Square => format!("{n}]"),
            Self::DoubleSquare => format!("[{n}]"),
            Self::Hyphens => format!("-{n}-"),
        }
    }
}

impl NumberStyle {
    pub const ALL: [Self; 10] = [
        Self::Decimal,
        Self::DecimalParen,
        Self::LowerAlpha,
        Self::UpperAlpha,
        Self::LowerRoman,
        Self::UpperRoman,
        Self::LeadingZero,
        Self::Ordinal,
        Self::Words,
        Self::OrdinalWords,
    ];

    /// The number by itself.
    pub fn plain(self, n: u32) -> String {
        match self {
            Self::Decimal | Self::DecimalParen => n.to_string(),
            Self::LowerAlpha => alpha(n),
            Self::UpperAlpha => alpha(n).to_uppercase(),
            Self::LowerRoman => roman(n),
            Self::UpperRoman => roman(n).to_uppercase(),
            Self::LeadingZero => format!("{n:02}"),
            Self::Ordinal => {
                let end = match (n % 100, n % 10) {
                    (11..=13, _) => "th",
                    (_, 1) => "st",
                    (_, 2) => "nd",
                    (_, 3) => "rd",
                    _ => "th",
                };
                format!("{n}{end}")
            }
            Self::Words => in_words(n, false),
            Self::OrdinalWords => in_words(n, true),
        }
    }

    /// With what stands around it: `end`, or what goes with the style.
    pub fn with(self, n: u32, end: Option<NumberEnd>) -> String {
        match end {
            Some(e) => e.around(&self.plain(n)),
            None => self.format(n),
        }
    }

    pub fn format(self, n: u32) -> String {
        if self == Self::DecimalParen { NumberEnd::Paren } else { NumberEnd::Period }.around(&self.plain(n))
    }
}

/// A number below ten thousand in English words, as `Twenty-one` or `Twenty-first`.
fn in_words(n: u32, ordinal: bool) -> String {
    const ONES: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    if n >= 10_000 {
        return if ordinal { NumberStyle::Ordinal.plain(n) } else { n.to_string() };
    }
    let mut words: Vec<String> = Vec::new();
    let (thousands, hundreds, rest) = (n / 1000, n / 100 % 10, n % 100);
    if thousands > 0 {
        words.extend([ONES[thousands as usize].to_owned(), "thousand".to_owned()]);
    }
    if hundreds > 0 {
        words.extend([ONES[hundreds as usize].to_owned(), "hundred".to_owned()]);
    }
    if rest > 0 || words.is_empty() {
        words.push(match rest {
            0..20 => ONES[rest as usize].to_owned(),
            _ if rest % 10 == 0 => TENS[(rest / 10) as usize].to_owned(),
            _ => format!("{}-{}", TENS[(rest / 10) as usize], ONES[(rest % 10) as usize]),
        });
    }
    let mut text = words.join(" ");
    if ordinal {
        let at = text.rfind([' ', '-']).map_or(0, |i| i + 1);
        let last = match &text[at..] {
            "one" => "first".to_owned(),
            "two" => "second".to_owned(),
            "three" => "third".to_owned(),
            "five" => "fifth".to_owned(),
            "eight" => "eighth".to_owned(),
            "nine" => "ninth".to_owned(),
            "twelve" => "twelfth".to_owned(),
            w if w.ends_with('y') => format!("{}ieth", &w[..w.len() - 1]),
            w => format!("{w}th"),
        };
        text.replace_range(at.., &last);
    }
    text[..1].to_uppercase() + &text[1..]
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
    /// What stands around the numbers; without it, what goes with the list's style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_end: Option<NumberEnd>,
    /// How far a list's text stands in from its bullet or number; 0 for what suits the font size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_indent: Option<f32>,
    /// The bullet's size, as a multiple of the text's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bullet_scale: Option<f32>,
    /// Tab stops; an empty list takes them all away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<Vec<TabStop>>,
    /// Lines stand on the page's baseline guides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_baselines: Option<bool>,
    /// Its last line stays with the paragraph after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_next: Option<bool>,
    /// All its lines stay in one column.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_lines: Option<bool>,
    /// No line of it stands alone at the top or foot of a column.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widows: Option<bool>,
    /// It begins in the next linked box.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_box: Option<bool>,
}

impl ParaPatch {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn merged(&self, over: &Self) -> Self {
        macro_rules! pick {
            ($($f:ident),*) => { Self { $($f: over.$f.clone().or_else(|| self.$f.clone())),* } };
        }
        pick!(
            align,
            line_spacing,
            space_before,
            space_after,
            indent_left,
            indent_right,
            first_line,
            list,
            level,
            number_from,
            number_end,
            list_indent,
            bullet_scale,
            tabs,
            on_baselines,
            keep_next,
            keep_lines,
            widows,
            next_box
        )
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DropCap {
    /// Lines of text the capital is high.
    pub lines: u8,
    /// Letters set large.
    pub letters: u8,
    /// How many of its lines stand above the first line of the text.
    #[serde(skip_serializing_if = "is_zero")]
    pub raised: u8,
    /// Its own look; what is not set is as the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgba>,
}

impl DropCap {
    /// With as many lines as this one, and all else as `old` has it.
    pub fn like(self, old: Option<&Self>) -> Self {
        old.map_or_else(|| self.clone(), |d| Self { lines: self.lines, raised: d.raised.min(self.lines), ..d.clone() })
    }
}

fn is_zero(n: &u8) -> bool {
    *n == 0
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
    /// A word is only divided when more than this would stay empty at the end of the line.
    pub hyphen_zone: f32,
}

impl RichText {
    /// The hyphenation zone Publisher starts with.
    pub const HYPHEN_ZONE: f32 = 18.0;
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
            // What is typed beside an object is not another of it.
            let grows = s.fmt.object.is_none() && (s.start < at && at <= s.end || (at == 0 && s.start == 0 && s.end > 0));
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
    Percent5,
    Percent10,
    Percent20,
    Percent25,
    Percent30,
    Percent40,
    Percent50,
    Percent60,
    Percent70,
    Percent75,
    Percent80,
    Percent90,
    DarkHorizontal,
    DarkVertical,
    DarkDownward,
    DarkUpward,
    SmallChecker,
    WovenTrellis,
    LightHorizontal,
    LightVertical,
    LightDownward,
    LightUpward,
    SmallGrid,
    DottedDiamond,
    WideDownward,
    WideUpward,
    DashedUpward,
    DashedDownward,
    NarrowVertical,
    NarrowHorizontal,
    DashedVertical,
    DashedHorizontal,
    LargeConfetti,
    LargeGrid,
    HorizontalBrick,
    LargeChecker,
    SmallConfetti,
    ZigZag,
    SolidDiamond,
    DiagonalBrick,
    OutlinedDiamond,
    Plaid,
    Sphere,
    Weave,
    DottedGrid,
    Divot,
    Shingle,
    Wave,
}

impl PatternKind {
    /// Drawn with smooth lines, on a larger tile.
    pub const PLAIN: [Self; 8] =
        [Self::Horizontal, Self::Vertical, Self::DiagonalUp, Self::DiagonalDown, Self::Grid, Self::Trellis, Self::Dots, Self::Checker];
    /// The patterns other programs have too, in their usual order.
    pub const NAMED: [Self; 48] = [
        Self::Percent5,
        Self::Percent10,
        Self::Percent20,
        Self::Percent25,
        Self::Percent30,
        Self::Percent40,
        Self::Percent50,
        Self::Percent60,
        Self::Percent70,
        Self::Percent75,
        Self::Percent80,
        Self::Percent90,
        Self::DarkHorizontal,
        Self::DarkVertical,
        Self::DarkDownward,
        Self::DarkUpward,
        Self::SmallChecker,
        Self::WovenTrellis,
        Self::LightHorizontal,
        Self::LightVertical,
        Self::LightDownward,
        Self::LightUpward,
        Self::SmallGrid,
        Self::DottedDiamond,
        Self::WideDownward,
        Self::WideUpward,
        Self::DashedUpward,
        Self::DashedDownward,
        Self::NarrowVertical,
        Self::NarrowHorizontal,
        Self::DashedVertical,
        Self::DashedHorizontal,
        Self::LargeConfetti,
        Self::LargeGrid,
        Self::HorizontalBrick,
        Self::LargeChecker,
        Self::SmallConfetti,
        Self::ZigZag,
        Self::SolidDiamond,
        Self::DiagonalBrick,
        Self::OutlinedDiamond,
        Self::Plaid,
        Self::Sphere,
        Self::Weave,
        Self::DottedGrid,
        Self::Divot,
        Self::Shingle,
        Self::Wave,
    ];
    pub const ALL: [Self; 56] = {
        let mut all = [Self::Horizontal; 56];
        let mut i = 0;
        while i < 56 {
            all[i] = if i < 8 { Self::PLAIN[i] } else { Self::NAMED[i - 8] };
            i += 1;
        }
        all
    };

    pub fn is_plain(self) -> bool {
        Self::PLAIN.contains(&self)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal lines",
            Self::Vertical => "Vertical lines",
            Self::DiagonalUp => "Upward diagonal",
            Self::DiagonalDown => "Downward diagonal",
            Self::Grid => "Grid",
            Self::Trellis => "Crossed diagonals",
            Self::Dots => "Dots",
            Self::Checker => "Checkerboard",
            Self::Percent5 => "5%",
            Self::Percent10 => "10%",
            Self::Percent20 => "20%",
            Self::Percent25 => "25%",
            Self::Percent30 => "30%",
            Self::Percent40 => "40%",
            Self::Percent50 => "50%",
            Self::Percent60 => "60%",
            Self::Percent70 => "70%",
            Self::Percent75 => "75%",
            Self::Percent80 => "80%",
            Self::Percent90 => "90%",
            Self::DarkHorizontal => "Dark horizontal",
            Self::DarkVertical => "Dark vertical",
            Self::DarkDownward => "Dark downward diagonal",
            Self::DarkUpward => "Dark upward diagonal",
            Self::SmallChecker => "Small checkerboard",
            Self::WovenTrellis => "Trellis",
            Self::LightHorizontal => "Light horizontal",
            Self::LightVertical => "Light vertical",
            Self::LightDownward => "Light downward diagonal",
            Self::LightUpward => "Light upward diagonal",
            Self::SmallGrid => "Small grid",
            Self::DottedDiamond => "Dotted diamond",
            Self::WideDownward => "Wide downward diagonal",
            Self::WideUpward => "Wide upward diagonal",
            Self::DashedUpward => "Dashed upward diagonal",
            Self::DashedDownward => "Dashed downward diagonal",
            Self::NarrowVertical => "Narrow vertical",
            Self::NarrowHorizontal => "Narrow horizontal",
            Self::DashedVertical => "Dashed vertical",
            Self::DashedHorizontal => "Dashed horizontal",
            Self::LargeConfetti => "Large confetti",
            Self::LargeGrid => "Large grid",
            Self::HorizontalBrick => "Horizontal brick",
            Self::LargeChecker => "Large checkerboard",
            Self::SmallConfetti => "Small confetti",
            Self::ZigZag => "Zig zag",
            Self::SolidDiamond => "Solid diamond",
            Self::DiagonalBrick => "Diagonal brick",
            Self::OutlinedDiamond => "Outlined diamond",
            Self::Plaid => "Plaid",
            Self::Sphere => "Sphere",
            Self::Weave => "Weave",
            Self::DottedGrid => "Dotted grid",
            Self::Divot => "Divot",
            Self::Shingle => "Shingle",
            Self::Wave => "Wave",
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
    /// From a point out, in ever larger circles.
    Radial {
        stops: Vec<GradientStop>,
        /// That point, in shares of the object's box.
        #[serde(default = "middle", skip_serializing_if = "is_middle")]
        from: [f32; 2],
    },
    /// The same in ever larger rectangles, so from a corner it runs along both sides.
    Rectangular {
        stops: Vec<GradientStop>,
        #[serde(default = "middle")]
        from: [f32; 2],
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
        /// Keep its proportions when it is not tiled, and cut off what does not fit.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cover: bool,
        #[serde(default = "opaque", skip_serializing_if = "is_opaque")]
        opacity: f32,
    },
}

fn middle() -> [f32; 2] {
    [0.5; 2]
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_middle(v: &[f32; 2]) -> bool {
    *v == middle()
}

fn opaque() -> f32 {
    1.0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_opaque(v: &f32) -> bool {
    *v >= 1.0
}

impl FillStyle {
    pub fn two_color(angle: f32, from: Rgba, to: Rgba) -> Self {
        Self::Linear { angle, stops: vec![GradientStop { at: 0.0, color: from }, GradientStop { at: 1.0, color: to }] }
    }

    /// From the middle out.
    pub fn radial(stops: Vec<GradientStop>) -> Self {
        Self::Radial { stops, from: middle() }
    }

    pub fn picture(image: ImageBytes, tile: bool) -> Self {
        Self::Picture { image, tile, cover: false, opacity: 1.0 }
    }

    /// A picture over all of something, its proportions kept.
    pub fn cover(image: ImageBytes) -> Self {
        Self::Picture { image, tile: false, cover: true, opacity: 1.0 }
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
    LongDashDotDot,
    /// Dots as long as the gaps between them.
    SquareDot,
    RoundDot,
    ShortDash,
    ShortDashDot,
    ShortDashDotDot,
}

impl DashKind {
    pub const ALL: [Self; 12] = [
        Self::Solid,
        Self::RoundDot,
        Self::SquareDot,
        Self::Dot,
        Self::ShortDash,
        Self::ShortDashDot,
        Self::ShortDashDotDot,
        Self::Dash,
        Self::DashDot,
        Self::LongDash,
        Self::LongDashDot,
        Self::LongDashDotDot,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Dot => "Dots",
            Self::Dash => "Dashes",
            Self::DashDot => "Dash dot",
            Self::LongDash => "Long dashes",
            Self::LongDashDot => "Long dash dot",
            Self::LongDashDotDot => "Long dash dot dot",
            Self::SquareDot => "Square dots",
            Self::RoundDot => "Round dots",
            Self::ShortDash => "Short dashes",
            Self::ShortDashDot => "Short dash dot",
            Self::ShortDashDotDot => "Short dash dot dot",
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
            Self::LongDashDotDot => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
            Self::SquareDot => &[1.0, 1.0],
            // With round ends a dash of almost nothing is a dot.
            Self::RoundDot => &[0.01, 1.99],
            Self::ShortDash => &[3.0, 1.0],
            Self::ShortDashDot => &[3.0, 1.0, 1.0, 1.0],
            Self::ShortDashDotDot => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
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
    pub start_size: HeadSize,
    pub end_size: HeadSize,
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
    /// Another shape than the object's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<ShadowShape>,
    /// Inside the object, as if it were cut out of the page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inner: bool,
    /// A second one: its colour, and how far it lies across and down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<(Rgba, [f32; 2])>,
}

impl Shadow {
    pub const fn of(color: Rgba, dx: f32, dy: f32, blur: f32) -> Self {
        Self { color, dx, dy, blur, shape: None, inner: false, second: None }
    }
}

impl Default for Shadow {
    fn default() -> Self {
        Self::of([0, 0, 0, 100], 3.0, 3.0, 4.0)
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
    /// Around the object's outline and into the hollows and holes in it.
    Through,
}

/// The sides of an object that text runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WrapSide {
    #[default]
    Both,
    Left,
    Right,
    /// The side with more room.
    Largest,
}

impl WrapSide {
    pub const ALL: [Self; 4] = [Self::Both, Self::Left, Self::Right, Self::Largest];

    pub fn label(self) -> &'static str {
        match self {
            Self::Both => "Both sides",
            Self::Left => "Left only",
            Self::Right => "Right only",
            Self::Largest => "Larger side only",
        }
    }
}

impl WrapMode {
    pub const ALL: [Self; 5] = [Self::None, Self::Square, Self::Tight, Self::Through, Self::TopAndBottom];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Square => "Square",
            Self::Tight => "Tight",
            Self::TopAndBottom => "Top and Bottom",
            Self::Through => "Through",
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
    /// The same at its left, top, right and bottom, where they differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap_gaps: Option<[f32; 4]>,
    pub wrap_side: WrapSide,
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
    /// How it fades; without this it is cut off halfway.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reflection_fade: Option<Reflection>,
    /// How far the object's edges fade out, in points.
    pub soft_edge: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bevel: Option<Bevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solid: Option<Solid>,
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
    /// What else its outline looks like, a shape's too.
    #[serde(skip_serializing_if = "LineLook::is_plain")]
    pub line: LineLook,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_art: Option<BorderArt>,
}

impl ObjectProps {
    /// The space text keeps from the object, at its left, top, right and bottom.
    pub fn gaps(&self) -> [f32; 4] {
        self.wrap_gaps.unwrap_or([self.wrap_gap; 4]).map(|g| if g.is_finite() { g.clamp(0.0, 500.0) } else { 0.0 })
    }
}

/// A frame of small repeated shapes or pictures.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BorderArt {
    /// AutoShape name.
    pub shape: String,
    /// Size of each shape in points.
    pub size: f32,
    pub color: Rgba,
    pub second: Option<Rgba>,
    /// Instead of the shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pictures: Option<BorderPictures>,
}

/// The pictures a border is made of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BorderPictures {
    /// What the border is called.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub images: Vec<ImageBytes>,
    /// Which of them stands at the top left, top, top right, right, bottom right, bottom, bottom
    /// left and left.
    pub places: [usize; 8],
    /// How long one along the top or bottom, and one along a side, is for its thickness.
    pub lengths: [f32; 2],
    /// Stretched so they meet; otherwise they keep their shape, with gaps between them.
    pub stretch: bool,
    /// In shades of the border's colour.
    pub tinted: bool,
}

impl BorderPictures {
    /// One picture all the way round.
    pub fn one(name: String, image: ImageBytes) -> Self {
        Self { name, images: vec![image], places: [0; 8], lengths: [1.0; 2], stretch: true, tinted: false }
    }
}

impl BorderArt {
    /// Original edge-and-corner border designs: name and shape ID.
    pub const DESIGNS: [(&'static str, &'static str); 8] = [
        ("Art Deco", "artDeco"),
        ("Greek Meander", "greekMeander"),
        ("Celtic Interlace", "celticInterlace"),
        ("Laurel", "laurel"),
        ("Scallop Lace", "scallop"),
        ("Diamond Lattice", "diamondLattice"),
        ("Dotted Filigree", "dottedFiligree"),
        ("Stitched Ribbon", "stitchedRibbon"),
    ];

    /// The gallery: name and shape.
    pub const GALLERY: [(&'static str, &'static str); 32] = [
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
        ("Triangles", "triangle"),
        ("Hexagons", "hexagon"),
        ("Octagons", "octagon"),
        ("Rings", "donut"),
        ("Gears", "gear6"),
        ("Faces", "smileyFace"),
        ("Lightning", "lightningBolt"),
        ("Cubes", "cube"),
        ("Small Stars", "star4"),
        ("Six-Pointed Stars", "star6"),
        ("Frames", "frame"),
        ("Waves", "wave"),
        ("Art Deco", "artDeco"),
        ("Greek Meander", "greekMeander"),
        ("Celtic Interlace", "celticInterlace"),
        ("Laurel", "laurel"),
        ("Scallop Lace", "scallop"),
        ("Diamond Lattice", "diamondLattice"),
        ("Dotted Filigree", "dottedFiligree"),
        ("Stitched Ribbon", "stitchedRibbon"),
    ];

    /// Whether `shape` names one of the built-in edge-and-corner designs rather than a repeated AutoShape.
    pub fn is_design(shape: &str) -> bool {
        Self::DESIGNS.iter().any(|(_, id)| *id == shape)
    }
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
    /// Formatting of parts of the cell's text, as in `RichText`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<TextSpan>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paras: Vec<ParaPatch>,
    /// The way the cell's text runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<TextFlowDirection>,
    /// Left, top, right and bottom margins; `None` keeps the table's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insets: Option<[f32; 4]>,
    /// Left, top, right and bottom borders; `None` keeps the table's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub borders: Option<[Option<(Rgba, f32)>; 4]>,
    /// Lines from corner to corner: down to the right, up to the right.
    pub diagonals: [bool; 2],
    /// How they look; `None` is as the borders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagonal: Option<(Rgba, f32)>,
}

impl CellStyle {
    /// Format all of the cell's text.
    pub fn format_all(&mut self, p: &CharPatch) {
        self.text = self.text.merged(p);
        for s in &mut self.spans {
            s.fmt = s.fmt.merged(p);
        }
    }

    pub fn format_all_paras(&mut self, p: &ParaPatch) {
        self.para = self.para.merged(p);
        // `align` is older than `para`, and the one the cell's buttons show.
        (self.align, self.para.align) = (p.align.or(self.para.align).or(self.align), None);
        for q in &mut self.paras {
            *q = q.merged(p);
        }
    }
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
        assert_eq!(f(NumberStyle::LeadingZero, 7), "07.");
        let ends: Vec<_> = [1, 2, 3, 4, 11, 12, 13, 21, 112].map(|n| NumberStyle::Ordinal.plain(n)).to_vec();
        assert_eq!(ends, ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "112th"]);
        let words: Vec<_> = [1, 12, 20, 45, 100, 1066].map(|n| NumberStyle::Words.plain(n)).to_vec();
        assert_eq!(words, ["One", "Twelve", "Twenty", "Forty-five", "One hundred", "One thousand sixty-six"]);
        let words: Vec<_> = [1, 2, 5, 12, 20, 33, 100].map(|n| NumberStyle::OrdinalWords.plain(n)).to_vec();
        assert_eq!(words, ["First", "Second", "Fifth", "Twelfth", "Twentieth", "Thirty-third", "One hundredth"]);
        assert_eq!(NumberStyle::LowerAlpha.with(3, Some(NumberEnd::Parens)), "(c)");
        assert_eq!(NumberStyle::DecimalParen.with(3, Some(NumberEnd::Plain)), "3");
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
