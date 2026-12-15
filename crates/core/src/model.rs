use serde::{Deserialize, Serialize};

pub use crate::merge::MailMergeState;
pub use crate::props::*;

pub const PT_PER_INCH: f32 = 72.0;
pub const PT_PER_CM: f32 = 28.346_457;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MeasureUnit {
    #[default]
    Inches,
    Centimeters,
    Points,
}

impl MeasureUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Inches => "in",
            Self::Centimeters => "cm",
            Self::Points => "pt",
        }
    }

    #[allow(clippy::wrong_self_convention)]
    pub fn from_pt(self, pt: f32) -> f32 {
        match self {
            Self::Inches => pt / PT_PER_INCH,
            Self::Centimeters => pt / PT_PER_CM,
            Self::Points => pt,
        }
    }

    pub fn to_pt(self, val: f32) -> f32 {
        match self {
            Self::Inches => val * PT_PER_INCH,
            Self::Centimeters => val * PT_PER_CM,
            Self::Points => val,
        }
    }

    pub fn format(self, pt: f32) -> String {
        match self {
            Self::Inches => format!("{:.2} in", self.from_pt(pt)),
            Self::Centimeters => format!("{:.2} cm", self.from_pt(pt)),
            Self::Points => format!("{:.0} pt", pt),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum PageSizePreset {
    #[default]
    Letter,
    Legal,
    Tabloid,
    A4,
    A3,
    A5,
    BusinessCard,
    Postcard,
    Custom(f32, f32),
}

impl PageSizePreset {
    pub const ALL_NAMED: [Self; 8] = [Self::Letter, Self::Legal, Self::Tabloid, Self::A4, Self::A3, Self::A5, Self::BusinessCard, Self::Postcard];

    /// Other sizes by kind of publication, width first as they are used, in points.
    pub const MORE: &[(&str, &[(&str, [f32; 2])])] = &[
        (
            "Envelopes",
            &[
                ("#10", [684.0, 297.0]),
                ("#9", [639.0, 279.0]),
                ("Monarch", [540.0, 279.0]),
                ("A2", [414.0, 315.0]),
                ("A7", [522.0, 378.0]),
                ("DL", [623.62, 311.81]),
                ("C5", [649.13, 459.21]),
                ("C6", [459.21, 323.15]),
            ],
        ),
        (
            "Labels",
            &[
                ("Address", [189.0, 72.0]),
                ("Return address", [126.0, 36.0]),
                ("Shipping", [288.0, 144.0]),
                ("Shipping, large", [288.0, 239.76]),
                ("Name badge", [243.0, 168.0]),
                ("Disc", [333.0, 333.0]),
                ("File folder", [247.5, 48.0]),
            ],
        ),
        (
            "Cards",
            &[
                ("Business card, EU", [240.94, 155.91]),
                ("Greeting card, half fold", [396.0, 612.0]),
                ("Greeting card, quarter fold", [306.0, 396.0]),
                ("Index card", [360.0, 216.0]),
                ("Place card", [252.0, 144.0]),
                ("Postcard, A6", [419.53, 297.64]),
            ],
        ),
        (
            "Posters and banners",
            &[
                ("Poster, 18 \u{d7} 24 in", [1296.0, 1728.0]),
                ("Poster, 24 \u{d7} 36 in", [1728.0, 2592.0]),
                ("Poster, A2", [1190.55, 1683.78]),
                ("Poster, A1", [1683.78, 2383.94]),
                ("Banner, 5 ft", [4320.0, 612.0]),
                ("Banner, 10 ft", [8640.0, 612.0]),
            ],
        ),
        ("Booklets", &[("Half letter", [396.0, 612.0]), ("Half legal", [504.0, 612.0]), ("Pocket", [306.0, 504.0])]),
        ("On screen", &[("Email", [417.6, 792.0]), ("Wide screen", [960.0, 540.0]), ("Square post", [540.0, 540.0])]),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Letter => "Letter (8.5 x 11 in)",
            Self::Legal => "Legal (8.5 x 14 in)",
            Self::Tabloid => "Tabloid (11 x 17 in)",
            Self::A4 => "A4 (210 x 297 mm)",
            Self::A3 => "A3 (297 x 420 mm)",
            Self::A5 => "A5 (148 x 210 mm)",
            Self::BusinessCard => "Business Card (3.5 x 2 in)",
            Self::Postcard => "Postcard (6 x 4 in)",
            Self::Custom(_, _) => "Custom Size",
        }
    }

    pub fn size_pt(self) -> [f32; 2] {
        match self {
            Self::Letter => [612.0, 792.0],
            Self::Legal => [612.0, 1008.0],
            Self::Tabloid => [792.0, 1224.0],
            Self::A4 => [595.28, 841.89],
            Self::A3 => [841.89, 1190.55],
            Self::A5 => [419.53, 595.28],
            Self::BusinessCard => [252.0, 144.0],
            Self::Postcard => [432.0, 288.0],
            Self::Custom(w, h) => [w.max(18.0), h.max(18.0)],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

impl Orientation {
    /// The way up a sheet of `size` is.
    pub fn of(size: [f32; 2]) -> Self {
        if size[0] > size[1] { Self::Landscape } else { Self::Portrait }
    }
}

impl Default for Margins {
    fn default() -> Self {
        Self { top: 36.0, bottom: 36.0, left: 36.0, right: 36.0 }
    }
}

impl Margins {
    pub fn narrow() -> Self {
        Self { top: 24.0, bottom: 24.0, left: 24.0, right: 24.0 }
    }
    pub fn moderate() -> Self {
        Self { top: 36.0, bottom: 36.0, left: 36.0, right: 36.0 }
    }
    pub fn wide() -> Self {
        Self { top: 72.0, bottom: 72.0, left: 72.0, right: 72.0 }
    }
    pub fn none() -> Self {
        Self { top: 0.0, bottom: 0.0, left: 0.0, right: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuideAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RulerGuide {
    pub axis: GuideAxis,
    pub pos_pt: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridGuides {
    pub columns: u8,
    pub rows: u8,
    pub col_gutter: f32,
    pub row_gutter: f32,
    pub show_guides: bool,
    pub show_boundaries: bool,
    pub snap_to_guides: bool,
    pub snap_to_objects: bool,
    pub custom_guides: Vec<RulerGuide>,
}

impl Default for GridGuides {
    fn default() -> Self {
        Self {
            columns: 1,
            rows: 1,
            col_gutter: 14.0,
            row_gutter: 14.0,
            show_guides: true,
            show_boundaries: false,
            snap_to_guides: true,
            snap_to_objects: true,
            custom_guides: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorSchemeId {
    #[default]
    Office,
    Apex,
    Aspect,
    Civic,
    Concourse,
    Equity,
    Flow,
    Foundry,
    Median,
    Metro,
    Module,
    Opulent,
    Oriel,
    Origin,
    Paper,
    Solstice,
    Technic,
    Trek,
    Urban,
    Verve,
    Alpine,
    Aqua,
    Berry,
    Bluebird,
}

impl ColorSchemeId {
    pub const ALL: [Self; 24] = [
        Self::Apex,
        Self::Aspect,
        Self::Office,
        Self::Civic,
        Self::Concourse,
        Self::Equity,
        Self::Flow,
        Self::Foundry,
        Self::Median,
        Self::Metro,
        Self::Module,
        Self::Opulent,
        Self::Oriel,
        Self::Origin,
        Self::Paper,
        Self::Solstice,
        Self::Technic,
        Self::Trek,
        Self::Urban,
        Self::Verve,
        Self::Alpine,
        Self::Aqua,
        Self::Berry,
        Self::Bluebird,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Office => "Office",
            Self::Apex => "Apex",
            Self::Aspect => "Aspect",
            Self::Civic => "Civic",
            Self::Concourse => "Concourse",
            Self::Equity => "Equity",
            Self::Flow => "Flow",
            Self::Foundry => "Foundry",
            Self::Median => "Median",
            Self::Metro => "Metro",
            Self::Module => "Module",
            Self::Opulent => "Opulent",
            Self::Oriel => "Oriel",
            Self::Origin => "Origin",
            Self::Paper => "Paper",
            Self::Solstice => "Solstice",
            Self::Technic => "Technic",
            Self::Trek => "Trek",
            Self::Urban => "Urban",
            Self::Verve => "Verve",
            Self::Alpine => "Alpine",
            Self::Aqua => "Aqua",
            Self::Berry => "Berry",
            Self::Bluebird => "Bluebird",
        }
    }

    pub fn swatches(self) -> [[u8; 3]; 5] {
        let p = self.palette();
        [
            [p.primary[0], p.primary[1], p.primary[2]],
            [p.secondary[0], p.secondary[1], p.secondary[2]],
            [p.accent1[0], p.accent1[1], p.accent1[2]],
            [p.accent3[0], p.accent3[1], p.accent3[2]],
            [p.muted[0], p.muted[1], p.muted[2]],
        ]
    }

    pub fn palette(self) -> ColorPalette {
        match self {
            Self::Office => ColorPalette {
                primary: [68, 114, 196, 255],
                secondary: [47, 85, 151, 255],
                accent1: [237, 125, 49, 255],
                accent2: [236, 241, 249, 255],
                accent3: [112, 173, 71, 255],
                text_dark: [36, 36, 36, 255],
                muted: [165, 165, 165, 255],
            },
            Self::Apex => ColorPalette {
                primary: [112, 130, 86, 255],
                secondary: [92, 84, 72, 255],
                accent1: [206, 104, 86, 255],
                accent2: [242, 244, 236, 255],
                accent3: [154, 178, 108, 255],
                text_dark: [38, 38, 36, 255],
                muted: [186, 178, 152, 255],
            },
            Self::Aspect => ColorPalette {
                primary: [240, 127, 9, 255],
                secondary: [159, 41, 54, 255],
                accent1: [27, 88, 124, 255],
                accent2: [252, 244, 234, 255],
                accent3: [78, 133, 66, 255],
                text_dark: [42, 34, 30, 255],
                muted: [166, 152, 138, 255],
            },
            Self::Civic => ColorPalette {
                primary: [197, 90, 17, 255],
                secondary: [84, 100, 118, 255],
                accent1: [212, 138, 42, 255],
                accent2: [242, 244, 247, 255],
                accent3: [118, 146, 168, 255],
                text_dark: [34, 38, 42, 255],
                muted: [148, 156, 164, 255],
            },
            Self::Concourse => ColorPalette {
                primary: [45, 162, 191, 255],
                secondary: [30, 70, 92, 255],
                accent1: [218, 31, 40, 255],
                accent2: [236, 247, 250, 255],
                accent3: [235, 100, 27, 255],
                text_dark: [30, 36, 40, 255],
                muted: [134, 156, 168, 255],
            },
            Self::Equity => ColorPalette {
                primary: [168, 56, 36, 255],
                secondary: [108, 44, 34, 255],
                accent1: [204, 138, 46, 255],
                accent2: [249, 241, 238, 255],
                accent3: [132, 138, 114, 255],
                text_dark: [44, 32, 28, 255],
                muted: [168, 152, 142, 255],
            },
            Self::Flow => ColorPalette {
                primary: [15, 111, 198, 255],
                secondary: [0, 157, 217, 255],
                accent1: [11, 208, 217, 255],
                accent2: [236, 246, 252, 255],
                accent3: [16, 207, 155, 255],
                text_dark: [26, 36, 46, 255],
                muted: [122, 156, 182, 255],
            },
            Self::Foundry => ColorPalette {
                primary: [114, 163, 118, 255],
                secondary: [68, 84, 72, 255],
                accent1: [176, 204, 176, 255],
                accent2: [240, 246, 241, 255],
                accent3: [154, 128, 104, 255],
                text_dark: [34, 42, 36, 255],
                muted: [142, 152, 144, 255],
            },
            Self::Median => ColorPalette {
                primary: [148, 182, 210, 255],
                secondary: [119, 95, 85, 255],
                accent1: [221, 128, 71, 255],
                accent2: [244, 242, 238, 255],
                accent3: [165, 171, 129, 255],
                text_dark: [44, 38, 34, 255],
                muted: [184, 168, 154, 255],
            },
            Self::Metro => ColorPalette {
                primary: [7, 117, 104, 255],
                secondary: [20, 82, 76, 255],
                accent1: [122, 196, 72, 255],
                accent2: [234, 244, 242, 255],
                accent3: [232, 140, 32, 255],
                text_dark: [34, 37, 38, 255],
                muted: [120, 134, 134, 255],
            },
            Self::Module => ColorPalette {
                primary: [240, 173, 0, 255],
                secondary: [62, 74, 86, 255],
                accent1: [156, 178, 132, 255],
                accent2: [246, 245, 238, 255],
                accent3: [104, 142, 172, 255],
                text_dark: [36, 38, 42, 255],
                muted: [146, 152, 158, 255],
            },
            Self::Opulent => ColorPalette {
                primary: [184, 61, 104, 255],
                secondary: [112, 48, 112, 255],
                accent1: [172, 102, 172, 255],
                accent2: [249, 238, 246, 255],
                accent3: [118, 140, 176, 255],
                text_dark: [42, 30, 42, 255],
                muted: [164, 140, 160, 255],
            },
            Self::Oriel => ColorPalette {
                primary: [254, 134, 55, 255],
                secondary: [117, 152, 217, 255],
                accent1: [179, 44, 22, 255],
                accent2: [252, 244, 238, 255],
                accent3: [245, 205, 45, 255],
                text_dark: [38, 36, 34, 255],
                muted: [162, 156, 152, 255],
            },
            Self::Origin => ColorPalette {
                primary: [114, 127, 163, 255],
                secondary: [70, 70, 83, 255],
                accent1: [157, 212, 204, 255],
                accent2: [240, 242, 248, 255],
                accent3: [224, 156, 78, 255],
                text_dark: [36, 38, 44, 255],
                muted: [144, 148, 162, 255],
            },
            Self::Paper => ColorPalette {
                primary: [165, 181, 146, 255],
                secondary: [68, 77, 38, 255],
                accent1: [243, 164, 71, 255],
                accent2: [246, 248, 242, 255],
                accent3: [231, 188, 41, 255],
                text_dark: [42, 44, 34, 255],
                muted: [160, 164, 146, 255],
            },
            Self::Solstice => ColorPalette {
                primary: [231, 188, 41, 255],
                secondary: [56, 145, 167, 255],
                accent1: [254, 184, 10, 255],
                accent2: [244, 248, 250, 255],
                accent3: [195, 45, 46, 255],
                text_dark: [34, 40, 44, 255],
                muted: [152, 166, 174, 255],
            },
            Self::Technic => ColorPalette {
                primary: [110, 160, 176, 255],
                secondary: [59, 59, 59, 255],
                accent1: [204, 175, 10, 255],
                accent2: [242, 245, 246, 255],
                accent3: [134, 168, 100, 255],
                text_dark: [36, 36, 36, 255],
                muted: [150, 154, 156, 255],
            },
            Self::Trek => ColorPalette {
                primary: [184, 138, 86, 255],
                secondary: [78, 59, 48, 255],
                accent1: [165, 100, 78, 255],
                accent2: [248, 244, 238, 255],
                accent3: [130, 146, 106, 255],
                text_dark: [44, 36, 30, 255],
                muted: [168, 154, 142, 255],
            },
            Self::Urban => ColorPalette {
                primary: [83, 84, 138, 255],
                secondary: [66, 68, 86, 255],
                accent1: [67, 128, 134, 255],
                accent2: [240, 241, 247, 255],
                accent3: [160, 132, 100, 255],
                text_dark: [36, 36, 44, 255],
                muted: [142, 144, 160, 255],
            },
            Self::Verve => ColorPalette {
                primary: [255, 56, 140, 255],
                secondary: [102, 102, 102, 255],
                accent1: [228, 0, 89, 255],
                accent2: [253, 240, 246, 255],
                accent3: [156, 0, 122, 255],
                text_dark: [36, 32, 36, 255],
                muted: [166, 144, 158, 255],
            },
            Self::Alpine => ColorPalette {
                primary: [60, 84, 148, 255],
                secondary: [30, 42, 86, 255],
                accent1: [168, 188, 84, 255],
                accent2: [238, 242, 250, 255],
                accent3: [92, 134, 178, 255],
                text_dark: [30, 36, 48, 255],
                muted: [132, 144, 166, 255],
            },
            Self::Aqua => ColorPalette {
                primary: [34, 150, 180, 255],
                secondary: [22, 92, 114, 255],
                accent1: [104, 198, 214, 255],
                accent2: [236, 249, 252, 255],
                accent3: [68, 172, 146, 255],
                text_dark: [26, 42, 46, 255],
                muted: [130, 166, 176, 255],
            },
            Self::Berry => ColorPalette {
                primary: [176, 42, 146, 255],
                secondary: [110, 28, 94, 255],
                accent1: [230, 92, 180, 255],
                accent2: [250, 238, 248, 255],
                accent3: [124, 100, 184, 255],
                text_dark: [42, 28, 40, 255],
                muted: [168, 138, 162, 255],
            },
            Self::Bluebird => ColorPalette {
                primary: [24, 116, 205, 255],
                secondary: [16, 72, 142, 255],
                accent1: [240, 152, 32, 255],
                accent2: [236, 244, 252, 255],
                accent3: [72, 168, 224, 255],
                text_dark: [26, 34, 46, 255],
                muted: [132, 154, 180, 255],
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorPalette {
    pub primary: [u8; 4],
    pub secondary: [u8; 4],
    pub accent1: [u8; 4],
    pub accent2: [u8; 4],
    pub accent3: [u8; 4],
    pub text_dark: [u8; 4],
    pub muted: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextWrap {
    #[default]
    Square,
    Tight,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    RoundedRect,
    Ellipse,
    Triangle,
    Diamond,
    Star5,
    ArrowRight,
    Callout,
    Line,
}

impl ShapeKind {
    pub const ALL: [Self; 9] =
        [Self::Rectangle, Self::RoundedRect, Self::Ellipse, Self::Triangle, Self::Diamond, Self::Star5, Self::ArrowRight, Self::Callout, Self::Line];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::RoundedRect => "Rounded Rectangle",
            Self::Ellipse => "Oval / Ellipse",
            Self::Triangle => "Triangle",
            Self::Diamond => "Diamond",
            Self::Star5 => "5-Point Star",
            Self::ArrowRight => "Right Arrow",
            Self::Callout => "Callout Box",
            Self::Line => "Line",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceholderArt {
    ScenicMountain,
    EditorialPortrait,
    GeometricAbstract,
    ProductCard,
    /// An empty frame waiting for a picture; it does not print.
    Empty,
}

impl PlaceholderArt {
    pub fn label(self) -> &'static str {
        match self {
            Self::ScenicMountain => "Landscape Illustration",
            Self::EditorialPortrait => "Editorial Portrait",
            Self::GeometricAbstract => "Geometric Artwork",
            Self::ProductCard => "Feature Graphic",
            Self::Empty => "Picture Placeholder",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingBlockKind {
    HeaderBanner,
    PullQuote,
    Sidebar,
    CouponBox,
    MonthlyCalendar { year: i32, month: u32 },
    BadgeRibbon,
}

impl BuildingBlockKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::HeaderBanner => "Header Banner",
            Self::PullQuote => "Pull Quote",
            Self::Sidebar => "Accent Sidebar",
            Self::CouponBox => "Coupon / Offer",
            Self::MonthlyCalendar { .. } => "Monthly Calendar",
            Self::BadgeRibbon => "Corner Badge",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextBoxData {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: [u8; 4],
    pub align: TextAlign,
    pub line_spacing: f32,
    pub bulleted: bool,
    pub margin_pt: f32,
    pub fill: [u8; 4],
    pub stroke: [u8; 4],
    pub stroke_width: f32,
    pub hyphenate: bool,
    pub wrap: TextWrap,
    pub linked_next: Option<u64>,
    pub linked_prev: Option<u64>,
    #[serde(default)]
    pub rich: RichText,
}

impl Default for TextBoxData {
    fn default() -> Self {
        Self {
            text: "Type your text here...".to_owned(),
            font_family: "Sans".to_owned(),
            font_size: 12.0,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            color: [34, 37, 38, 255],
            align: TextAlign::Left,
            line_spacing: 1.25,
            bulleted: false,
            margin_pt: 6.0,
            fill: [0, 0, 0, 0],
            stroke: [180, 184, 188, 255],
            stroke_width: 0.0,
            hyphenate: false,
            wrap: TextWrap::Square,
            linked_next: None,
            linked_prev: None,
            rich: RichText::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeData {
    pub shape_kind: ShapeKind,
    pub fill: [u8; 4],
    pub fill_end: Option<[u8; 4]>,
    pub stroke: [u8; 4],
    pub stroke_width: f32,
    pub dashed: bool,
    pub corner_radius: f32,
    #[serde(default)]
    pub style: ShapeStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureData {
    pub title: String,
    pub caption: String,
    pub art: PlaceholderArt,
    pub tint: [u8; 4],
    pub border_color: [u8; 4],
    pub border_width: f32,
    pub show_caption: bool,
    pub image_png: Option<ImageBytes>,
    /// The field of the recipient list that names the picture shown here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default)]
    pub edit: PictureEdit,
}

impl PictureData {
    /// A frame with no picture yet.
    pub fn empty() -> Self {
        Self {
            title: String::new(),
            caption: String::new(),
            art: PlaceholderArt::Empty,
            tint: [226, 232, 240, 255],
            border_color: [120, 120, 120, 255],
            border_width: 0.0,
            show_caption: false,
            image_png: None,
            field: None,
            edit: PictureEdit::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableData {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<Vec<String>>,
    pub header_row: bool,
    pub header_fill: [u8; 4],
    pub stripe_fill: [u8; 4],
    pub border_color: [u8; 4],
    pub border_width: f32,
    pub font_size: f32,
    #[serde(default)]
    pub layout: TableLayout,
}

impl TableData {
    pub fn empty() -> Self {
        Self {
            rows: 1,
            cols: 1,
            cells: Vec::new(),
            header_row: false,
            header_fill: [0; 4],
            stripe_fill: [255; 4],
            border_color: [120, 120, 120, 255],
            border_width: 0.75,
            font_size: 10.0,
            layout: TableLayout::default(),
        }
    }
}

impl TableData {
    pub fn add_row(&mut self) {
        if self.rows < 20 {
            self.rows += 1;
            self.cells.push(vec![String::new(); self.cols.max(1)]);
        }
    }

    pub fn remove_row(&mut self) {
        if self.rows > 1 {
            self.rows -= 1;
            self.cells.truncate(self.rows);
        }
    }

    pub fn add_col(&mut self) {
        if self.cols < 12 {
            self.cols += 1;
            for row in &mut self.cells {
                row.push(String::new());
            }
        }
    }

    pub fn remove_col(&mut self) {
        if self.cols > 1 {
            self.cols -= 1;
            for row in &mut self.cells {
                row.truncate(self.cols);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BusinessInfo {
    pub organization: String,
    pub individual: String,
    pub job_title: String,
    pub tagline: String,
    pub address: String,
    pub phone: String,
    pub email: String,
}

impl Default for BusinessInfo {
    fn default() -> Self {
        Self {
            organization: "Northwood Press Studio".to_owned(),
            individual: "Alex Rivera".to_owned(),
            job_title: "Publication Designer".to_owned(),
            tagline: "Clear Design for Everyday Print".to_owned(),
            address: "100 Main Street, Suite 200\nSpringfield, OR 97477".to_owned(),
            phone: "(555) 010-2040".to_owned(),
            email: "hello@example.org".to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStylePreset {
    Normal,
    Heading1,
    Heading2,
    Subtitle,
    Quote,
    Caption,
    AccentCallout,
}

impl TextStylePreset {
    pub const ALL: [Self; 7] = [Self::Normal, Self::Heading1, Self::Heading2, Self::Subtitle, Self::Quote, Self::Caption, Self::AccentCallout];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Heading1 => "Heading 1",
            Self::Heading2 => "Heading 2",
            Self::Subtitle => "Subtitle",
            Self::Quote => "Pull Quote",
            Self::Caption => "Caption",
            Self::AccentCallout => "Accent Callout",
        }
    }

    pub fn apply_to(self, tb: &mut TextBoxData, pal: ColorPalette) {
        match self {
            Self::Normal => {
                tb.font_size = 11.5;
                tb.bold = false;
                tb.italic = false;
                tb.color = pal.text_dark;
                tb.fill = [0, 0, 0, 0];
                tb.stroke_width = 0.0;
            }
            Self::Heading1 => {
                tb.font_size = 24.0;
                tb.bold = true;
                tb.italic = false;
                tb.color = pal.primary;
            }
            Self::Heading2 => {
                tb.font_size = 16.0;
                tb.bold = true;
                tb.italic = false;
                tb.color = pal.secondary;
            }
            Self::Subtitle => {
                tb.font_size = 13.0;
                tb.bold = false;
                tb.italic = true;
                tb.color = pal.muted;
            }
            Self::Quote => {
                tb.font_size = 13.5;
                tb.bold = false;
                tb.italic = true;
                tb.color = pal.secondary;
                tb.fill = pal.accent2;
                tb.stroke = pal.primary;
                tb.stroke_width = 1.0;
                tb.margin_pt = 10.0;
            }
            Self::Caption => {
                tb.font_size = 9.0;
                tb.bold = false;
                tb.italic = true;
                tb.color = pal.muted;
            }
            Self::AccentCallout => {
                tb.font_size = 12.0;
                tb.bold = true;
                tb.italic = false;
                tb.color = [255, 255, 255, 255];
                tb.fill = pal.primary;
                tb.stroke = pal.secondary;
                tb.stroke_width = 1.0;
                tb.margin_pt = 10.0;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct FormatBrush {
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: [u8; 4],
    pub align: TextAlign,
    pub fill: [u8; 4],
    pub stroke: [u8; 4],
    pub stroke_width: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordArtData {
    pub text: String,
    pub font_size: f32,
    pub fill: [u8; 4],
    pub outline: [u8; 4],
    pub shadow_color: [u8; 4],
    pub wave: bool,
    #[serde(default)]
    pub style: WordArtStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildingBlockData {
    pub block_kind: BuildingBlockKind,
    pub title: String,
    pub body: String,
    pub accent: [u8; 4],
    pub background: [u8; 4],
    pub text_color: [u8; 4],
}

// Most objects are text boxes, so a box around the largest variant would save little.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PubObjectKind {
    TextBox(TextBoxData),
    Shape(ShapeData),
    Picture(PictureData),
    Table(TableData),
    WordArt(WordArtData),
    BuildingBlock(BuildingBlockData),
}

impl PubObjectKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::TextBox(_) => "Text Box",
            Self::Shape(s) => s.shape_kind.label(),
            Self::Picture(_) => "Picture",
            Self::Table(_) => "Table",
            Self::WordArt(_) => "WordArt",
            Self::BuildingBlock(b) => b.block_kind.label(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PubObject {
    pub id: u64,
    pub name: String,
    /// `[x, y, width, height]` in points relative to the page top-left.
    /// Objects outside `[0..page_w, 0..page_h]` sit on the scratch area.
    pub rect_pt: [f32; 4],
    pub rotation_deg: f32,
    pub opacity: f32,
    pub shadow: bool,
    pub locked: bool,
    pub visible: bool,
    pub group_id: Option<u64>,
    pub kind: PubObjectKind,
    #[serde(default)]
    pub props: ObjectProps,
}

impl PubObject {
    /// How far its outline reaches out of its box: half the line's width.
    pub fn half_outline(&self) -> f32 {
        let (width, color) = match &self.kind {
            PubObjectKind::TextBox(t) => (t.stroke_width, t.stroke),
            PubObjectKind::Shape(s) => (s.stroke_width, s.stroke),
            PubObjectKind::Picture(p) => (p.border_width, p.border_color),
            _ => return 0.0,
        };
        if width.is_finite() && color[3] > 0 { width.clamp(0.0, 200.0) / 2.0 } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageBackground {
    Solid([u8; 4]),
    TopGradient([u8; 4], [u8; 4]),
}

impl PageBackground {
    /// Whether nothing is drawn for it.
    pub fn is_paper(&self) -> bool {
        matches!(self, Self::Solid([255, 255, 255, _] | [_, _, _, 0]))
    }
}

impl Default for PageBackground {
    fn default() -> Self {
        Self::Solid([255, 255, 255, 255])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSection {
    pub start: u32,
    pub style: NumberStyle,
    /// Count on from the section before instead of from `start`.
    #[serde(default)]
    pub goes_on: bool,
}

impl Default for PageSection {
    fn default() -> Self {
        Self { start: 1, style: NumberStyle::Decimal, goes_on: false }
    }
}

/// A colour scheme made in this publication.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomColors(pub ColorPalette);

/// Horizontal baseline guides.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BaselineGuides {
    pub show: bool,
    pub spacing: f32,
    pub offset: f32,
}

impl Default for BaselineGuides {
    fn default() -> Self {
        Self { show: false, spacing: 12.0, offset: 0.0 }
    }
}

/// A named text style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedStyle {
    pub name: String,
    pub chars: CharPatch,
    pub para: ParaPatch,
}

/// How pages are placed on sheets and what is printed around them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SheetLayout {
    #[default]
    OnePage,
    /// Two pages to a side, in folding order.
    Booklet,
    /// As many copies of each page as fit.
    CopiesPerSheet,
    /// Different pages filling each sheet.
    MultiplePages,
    /// Each page split over sheets that are pasted together.
    Tiled,
}

impl SheetLayout {
    pub const ALL: [Self; 5] = [Self::OnePage, Self::Booklet, Self::CopiesPerSheet, Self::MultiplePages, Self::Tiled];

    pub fn label(self) -> &'static str {
        match self {
            Self::OnePage => "One page per sheet",
            Self::Booklet => "Booklet, side-fold",
            Self::CopiesPerSheet => "Multiple copies per sheet",
            Self::MultiplePages => "Multiple pages per sheet",
            Self::Tiled => "Tiled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintSettings {
    pub layout: SheetLayout,
    /// Paper size in points; `None` uses the page's own size (or twice it for a booklet).
    pub paper: Option<[f32; 2]>,
    pub gap: f32,
    pub margin: f32,
    pub crop_marks: bool,
    /// How far objects may run past the trimmed edge.
    pub bleed: f32,
    pub grayscale: bool,
    pub inks: InkMode,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spots: Vec<SpotInk>,
    /// A sheet for every ink instead of one with all of them.
    pub separations: bool,
}

/// What a PDF's colours are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default, Hash)]
pub enum InkMode {
    /// Any colour, for screens and for printers that mix their own.
    #[default]
    Rgb,
    /// Cyan, magenta, yellow and black.
    Process,
    /// Black and the spot inks only.
    Spot,
    ProcessAndSpot,
}

impl InkMode {
    pub const ALL: [Self; 4] = [Self::Rgb, Self::Process, Self::Spot, Self::ProcessAndSpot];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rgb => "Any colour (RGB)",
            Self::Process => "Process colours (CMYK)",
            Self::Spot => "Black and spot colours",
            Self::ProcessAndSpot => "Process and spot colours",
        }
    }

    pub fn has_spots(self) -> bool {
        matches!(self, Self::Spot | Self::ProcessAndSpot)
    }
}

/// An ink mixed beforehand, and how it looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpotInk {
    pub name: String,
    pub color: Rgba,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            layout: SheetLayout::OnePage,
            paper: None,
            gap: 0.0,
            margin: 18.0,
            crop_marks: false,
            bleed: 0.0,
            grayscale: false,
            inks: InkMode::default(),
            spots: Vec::new(),
            separations: false,
        }
    }
}

/// Settings of a publication that came after version 0.1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DocSettings {
    pub baselines: BaselineGuides,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_colors: Option<CustomColors>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<NamedStyle>,
    pub print: PrintSettings,
    /// Proofing language tag; empty means the system's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// Author, subject and keywords written into exported files.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub subject: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub keywords: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PubPage {
    pub id: u64,
    pub name: String,
    pub master_id: Option<u64>,
    pub background: PageBackground,
    pub objects: Vec<PubObject>,
    /// Leave the master page's objects, header and footer off this page.
    #[serde(default)]
    pub hide_master: bool,
    /// A background richer than `background`, drawn over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_fill: Option<FillStyle>,
    /// Page numbering starts afresh here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<PageSection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MasterPage {
    pub id: u64,
    pub name: String,
    pub header_text: String,
    pub footer_text: String,
    pub show_page_number: bool,
    pub accent: [u8; 4],
    pub objects: Vec<PubObject>,
    /// What is behind the pages that have no background of their own.
    #[serde(default, skip_serializing_if = "PageBackground::is_paper")]
    pub background: PageBackground,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_fill: Option<FillStyle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateKind {
    BlankLetter,
    BlankLetterLandscape,
    BlankA4,
    Newsletter,
    EventFlyer,
    TriFoldBrochure,
    BusinessCard,
    GreetingCard,
    ThankYouCard,
    Postcard,
    CalendarPoster,
    GiftCoupons,
}

impl TemplateKind {
    pub const ALL: [Self; 12] = [
        Self::BlankLetter,
        Self::BlankLetterLandscape,
        Self::BlankA4,
        Self::Newsletter,
        Self::EventFlyer,
        Self::TriFoldBrochure,
        Self::BusinessCard,
        Self::GreetingCard,
        Self::ThankYouCard,
        Self::Postcard,
        Self::CalendarPoster,
        Self::GiftCoupons,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::BlankLetter => "Blank 8.5 x 11\"",
            Self::BlankLetterLandscape => "Blank 11 x 8.5\"",
            Self::BlankA4 => "Blank A4 (210 x 297 mm)",
            Self::Newsletter => "Community Newsletter (3 Pages)",
            Self::EventFlyer => "Workshop Event Flyer",
            Self::TriFoldBrochure => "Tri-Fold Brochure (2 Pages)",
            Self::BusinessCard => "Business Card Layout",
            Self::GreetingCard => "Celebration Poster / Card",
            Self::ThankYouCard => "Thank You Cards (2-Up)",
            Self::Postcard => "Event Postcard (6 x 4 in)",
            Self::CalendarPoster => "Monthly Calendar Poster",
            Self::GiftCoupons => "Gift Coupons Sheet",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::BlankLetter => "Portrait US Letter canvas with 0.5 in. margin guides",
            Self::BlankLetterLandscape => "Landscape US Letter canvas with 0.5 in. margin guides",
            Self::BlankA4 => "Clean ISO A4 portrait canvas with standard margin guides",
            Self::Newsletter => "Multi-column editorial layout with masthead, sidebar, table, and calendar",
            Self::EventFlyer => "Bold headline banner, feature graphic, and coupon cutout",
            Self::TriFoldBrochure => "3-column landscape fold guides with front/back spreads",
            Self::BusinessCard => "Compact 3.5 x 2 inch card with monogram stripe and contact block",
            Self::GreetingCard => "Framed decorative card with accent typography and festive border",
            Self::ThankYouCard => "Two side-by-side thank you panels ready for print and cut",
            Self::Postcard => "6 x 4 inch mail-ready postcard with address block merge fields",
            Self::CalendarPoster => "Full-page monthly calendar layout with notes sidebar",
            Self::GiftCoupons => "Grid of six dashed tear-off gift vouchers and offer coupons",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Publication {
    pub title: String,
    pub file_path: Option<String>,
    pub dirty: bool,
    pub page_size: PageSizePreset,
    pub orientation: Orientation,
    pub margins: Margins,
    pub guides: GridGuides,
    pub color_scheme: ColorSchemeId,
    pub font_scheme: String,
    #[serde(default)]
    pub business_info: BusinessInfo,
    #[serde(default)]
    pub mail_merge: MailMergeState,
    pub pages: Vec<PubPage>,
    pub masters: Vec<MasterPage>,
    pub active_page: usize,
    pub two_page_spread: bool,
    pub editing_master: bool,
    pub next_id: u64,
    #[serde(default)]
    pub settings: DocSettings,
}

impl Publication {
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn page_dims_pt(&self) -> [f32; 2] {
        let [w, h] = self.page_size.size_pt();
        match self.orientation {
            Orientation::Portrait => [w.min(h), w.max(h)],
            Orientation::Landscape => [w.max(h), w.min(h)],
        }
    }

    pub fn current_page(&self) -> Option<&PubPage> {
        self.pages.get(self.active_page)
    }

    pub fn current_page_mut(&mut self) -> Option<&mut PubPage> {
        self.pages.get_mut(self.active_page)
    }

    pub fn current_master_mut(&mut self) -> Option<&mut MasterPage> {
        let mid = self.current_page()?.master_id?;
        self.masters.iter_mut().find(|m| m.id == mid)
    }

    pub fn move_page_up(&mut self, idx: usize) {
        if idx > 0 && idx < self.pages.len() {
            self.pages.swap(idx, idx - 1);
            if self.active_page == idx {
                self.active_page = idx - 1;
            }
            self.dirty = true;
        }
    }

    pub fn move_page_down(&mut self, idx: usize) {
        if idx + 1 < self.pages.len() {
            self.pages.swap(idx, idx + 1);
            if self.active_page == idx {
                self.active_page = idx + 1;
            }
            self.dirty = true;
        }
    }

    /// The merge record text is shown with: the previewed one, if preview is on.
    pub fn preview_record(&self) -> Option<usize> {
        let m = &self.mail_merge;
        (m.preview && !m.rows.is_empty()).then(|| m.current_index.min(m.rows.len() - 1))
    }

    pub fn resolve_merge_text(&self, raw: &str) -> String {
        let cx = crate::fields::FieldContext { publication: self, page: self.active_page, record: self.preview_record(), now: chrono::Local::now() };
        cx.resolve(raw, &RichText::default()).map_or_else(|| raw.to_owned(), |r| r.0)
    }

    /// The number page `index` shows, honouring section starts.
    pub fn page_label(&self, index: usize) -> String {
        let mut n = 1i64;
        let mut style = NumberStyle::Decimal;
        for (i, p) in self.pages.iter().enumerate().take(index + 1) {
            if let Some(s) = p.section {
                n = if !s.goes_on {
                    i64::from(s.start)
                } else if i > 0 {
                    n + 1
                } else {
                    1
                };
                style = s.style;
            } else if i > 0 {
                n += 1;
            }
        }
        let label = style.format(n.clamp(0, i64::from(u32::MAX)) as u32);
        label.trim_end_matches(['.', ')']).to_owned()
    }

    /// The pages each section has: the first one, and how many. One section when there are none.
    pub fn sections(&self) -> Vec<(usize, usize)> {
        let mut out = vec![(0, 0)];
        for (i, p) in self.pages.iter().enumerate() {
            if p.section.is_some() && i > 0 {
                out.push((i, 0));
            }
            if let Some(last) = out.last_mut() {
                last.1 += 1;
            }
        }
        out
    }

    /// The colours in force: the publication's own scheme, or the named one.
    pub fn palette(&self) -> ColorPalette {
        match &self.settings.custom_colors {
            Some(c) => c.0,
            None => self.color_scheme.palette(),
        }
    }

    /// The heading and body families of the font scheme.
    pub fn scheme_fonts(&self) -> (String, String) {
        match self.font_scheme.split_once(" / ") {
            Some((h, b)) => (h.trim().to_owned(), b.trim().to_owned()),
            None => (self.font_scheme.clone(), self.font_scheme.clone()),
        }
    }

    /// The page and object with id `id`, on pages and masters alike.
    pub fn find_object(&self, id: u64) -> Option<&PubObject> {
        self.pages.iter().flat_map(|p| &p.objects).chain(self.masters.iter().flat_map(|m| &m.objects)).find(|o| o.id == id)
    }

    pub fn find_object_mut(&mut self, id: u64) -> Option<&mut PubObject> {
        self.pages.iter_mut().flat_map(|p| &mut p.objects).chain(self.masters.iter_mut().flat_map(|m| &mut m.objects)).find(|o| o.id == id)
    }

    pub fn add_blank_page(&mut self, after_idx: usize) {
        let pid = self.alloc_id();
        let master_id = self.masters.first().map(|m| m.id);
        let idx = (after_idx + 1).min(self.pages.len());
        self.pages.insert(
            idx,
            PubPage {
                hide_master: false,
                background_fill: None,
                section: None,
                id: pid,
                name: format!("Page {}", self.pages.len() + 1),
                master_id,
                background: PageBackground::default(),
                objects: Vec::new(),
            },
        );
        self.active_page = idx;
        self.dirty = true;
    }

    pub fn duplicate_page(&mut self, idx: usize) {
        let Some(src) = self.pages.get(idx).cloned() else {
            return;
        };
        let pid = self.alloc_id();
        let mut objects = Vec::with_capacity(src.objects.len());
        for mut obj in src.objects {
            obj.id = self.alloc_id();
            objects.push(obj);
        }
        let insert_at = (idx + 1).min(self.pages.len());
        self.pages.insert(
            insert_at,
            PubPage {
                hide_master: false,
                background_fill: None,
                section: None,
                id: pid,
                name: format!("{} (Copy)", src.name),
                master_id: src.master_id,
                background: src.background,
                objects,
            },
        );
        self.active_page = insert_at;
        self.dirty = true;
    }

    pub fn delete_page(&mut self, idx: usize) {
        if self.pages.len() <= 1 || idx >= self.pages.len() {
            return;
        }
        self.pages.remove(idx);
        if self.active_page >= self.pages.len() {
            self.active_page = self.pages.len() - 1;
        }
        self.dirty = true;
    }

    pub fn apply_color_scheme(&mut self, scheme: ColorSchemeId) {
        self.color_scheme = scheme;
        let pal = scheme.palette();
        for master in &mut self.masters {
            master.accent = pal.primary;
        }
        for page in &mut self.pages {
            for obj in &mut page.objects {
                match &mut obj.kind {
                    PubObjectKind::BuildingBlock(b) => {
                        b.accent = pal.primary;
                        b.background = pal.accent2;
                        b.text_color = pal.text_dark;
                    }
                    PubObjectKind::Table(t) => {
                        t.header_fill = pal.primary;
                        t.stripe_fill = pal.accent2;
                    }
                    PubObjectKind::WordArt(w) => {
                        w.fill = pal.primary;
                        w.outline = pal.secondary;
                    }
                    _ => {}
                }
            }
        }
        self.dirty = true;
    }

    pub fn from_template(kind: TemplateKind) -> Self {
        match kind {
            TemplateKind::BlankLetter => build_blank_template("Publication1", PageSizePreset::Letter, Orientation::Portrait),
            TemplateKind::BlankLetterLandscape => build_blank_template("Publication1", PageSizePreset::Letter, Orientation::Landscape),
            TemplateKind::BlankA4 => build_blank_template("Publication1", PageSizePreset::A4, Orientation::Portrait),
            TemplateKind::Newsletter => build_newsletter_template(),
            TemplateKind::EventFlyer => build_flyer_template(),
            TemplateKind::TriFoldBrochure => build_brochure_template(),
            TemplateKind::BusinessCard => build_business_card_template(),
            TemplateKind::GreetingCard => build_greeting_card_template(),
            TemplateKind::ThankYouCard => build_thank_you_template(),
            TemplateKind::Postcard => build_postcard_template(),
            TemplateKind::CalendarPoster => build_calendar_poster_template(),
            TemplateKind::GiftCoupons => build_gift_coupons_template(),
        }
    }
}

fn build_blank_template(title: &str, page_size: PageSizePreset, orientation: Orientation) -> Publication {
    Publication {
        settings: DocSettings::default(),
        title: title.to_owned(),
        file_path: None,
        dirty: false,
        page_size,
        orientation,
        margins: Margins::moderate(),
        guides: GridGuides::default(),
        color_scheme: ColorSchemeId::Office,
        font_scheme: "Calibri / Cambria".to_owned(),
        business_info: BusinessInfo::default(),
        mail_merge: MailMergeState { columns: crate::merge::standard_columns(), ..MailMergeState::empty() },
        masters: vec![MasterPage {
            background: PageBackground::default(),
            background_fill: None,
            id: 1,
            name: "Master A".to_owned(),
            header_text: String::new(),
            footer_text: String::new(),
            show_page_number: false,
            accent: ColorSchemeId::Office.palette().primary,
            objects: Vec::new(),
        }],
        pages: vec![PubPage {
            hide_master: false,
            background_fill: None,
            section: None,
            id: 2,
            name: "1".to_owned(),
            master_id: Some(1),
            background: PageBackground::default(),
            objects: Vec::new(),
        }],
        active_page: 0,
        two_page_spread: false,
        editing_master: false,
        next_id: 10,
    }
}

fn build_newsletter_template() -> Publication {
    let pal = ColorSchemeId::Metro.palette();
    let master = MasterPage {
        background: PageBackground::default(),
        background_fill: None,
        id: 1,
        name: "Master A".to_owned(),
        header_text: "NORTHWOOD COMMUNITY QUARTERLY".to_owned(),
        footer_text: "Community Bulletin • Issue 14".to_owned(),
        show_page_number: true,
        accent: pal.primary,
        objects: Vec::new(),
    };

    let page1_objects = vec![
        PubObject {
            id: 10,
            name: "Masthead Banner".to_owned(),
            rect_pt: [36.0, 36.0, 540.0, 82.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::HeaderBanner,
                title: "NORTHWOOD CHRONICLE".to_owned(),
                body: "AUTUMN EDITION  •  DESIGN, NEIGHBORHOOD & EVENTS".to_owned(),
                accent: pal.primary,
                background: pal.secondary,
                text_color: [255, 255, 255, 255],
            }),
        },
        PubObject {
            id: 11,
            name: "Lead Story Frame".to_owned(),
            rect_pt: [36.0, 134.0, 344.0, 212.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "Main Street Pavilion Opens This Weekend\n\nAfter fourteen months of timber framing and brickwork, the new civic pavilion opens its doors on Saturday morning. Local growers, printmakers, and acoustic ensembles will host workshops throughout the courtyard.\n\nDouble-click any text frame on the canvas to edit copy directly, adjust column guides, or drag frames onto the gray scratch area to compare alternate layouts.".to_owned(),
                font_family: "Sans".to_owned(),
                font_size: 11.5,
                bold: false,
                italic: false,
                underline: false,
                strikethrough: false,
                color: pal.text_dark,
                align: TextAlign::Left,
                line_spacing: 1.3,
                bulleted: false,
                margin_pt: 8.0,
                fill: [255, 255, 255, 255],
                stroke: [218, 224, 224, 255],
                stroke_width: 0.75,
                hyphenate: true,
                wrap: TextWrap::Square,
                linked_next: None,
                linked_prev: None,
                rich: RichText::default(),
            }),
        },
        PubObject {
            id: 12,
            name: "Hero Illustration".to_owned(),
            rect_pt: [394.0, 134.0, 182.0, 150.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Picture(PictureData {
                title: "Pavilion Courtyard".to_owned(),
                caption: "Morning light across the timber atrium".to_owned(),
                art: PlaceholderArt::ScenicMountain,
                tint: pal.primary,
                border_color: [204, 212, 212, 255],
                border_width: 1.0,
                show_caption: true,
                image_png: None,
                field: None,
                edit: PictureEdit::default(),
            }),
        },
        PubObject {
            id: 13,
            name: "Accent Sidebar".to_owned(),
            rect_pt: [394.0, 298.0, 182.0, 226.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::Sidebar,
                title: "IN THIS ISSUE".to_owned(),
                body: "• Civic Pavilion Schedule\n• Volunteer Garden Roster\n• Saturday Farmers Market\n• Print Studio Open House\n• Library Book Exchange".to_owned(),
                accent: pal.primary,
                background: pal.accent2,
                text_color: pal.text_dark,
            }),
        },
        PubObject {
            id: 14,
            name: "Pull Quote".to_owned(),
            rect_pt: [36.0, 360.0, 344.0, 92.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::PullQuote,
                title: "ARCHITECT'S NOTE".to_owned(),
                body: "\"Good public spaces give neighbors a natural reason to linger, share skills, and build lasting traditions together.\"".to_owned(),
                accent: pal.accent1,
                background: [252, 248, 240, 255],
                text_color: pal.text_dark,
            }),
        },
        PubObject {
            id: 15,
            name: "Weekend Schedule Table".to_owned(),
            rect_pt: [36.0, 466.0, 344.0, 134.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Table(TableData {
                rows: 4,
                cols: 3,
                cells: vec![
                    vec!["Time".into(), "Program".into(), "Location".into()],
                    vec!["09:00 AM".into(), "Ribbon Cutting & Coffee".into(), "North Plaza".into()],
                    vec!["11:30 AM".into(), "Letterpress Demo".into(), "Studio B".into()],
                    vec!["02:00 PM".into(), "Acoustic Quartet".into(), "Main Hall".into()],
                ],
                header_row: true,
                header_fill: pal.primary,
                stripe_fill: pal.accent2,
                border_color: [194, 204, 204, 255],
                border_width: 0.75,
                font_size: 10.0,
                layout: TableLayout::default(),
            }),
        },
        PubObject {
            id: 16,
            name: "Feature Badge".to_owned(),
            rect_pt: [394.0, 538.0, 182.0, 62.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::CouponBox,
                title: "FREE ADMISSION".to_owned(),
                body: "Bring this bulletin for a complimentary workshop pass.".to_owned(),
                accent: pal.accent1,
                background: [255, 255, 255, 255],
                text_color: pal.text_dark,
            }),
        },
        PubObject {
            id: 17,
            name: "Footer Divider Line".to_owned(),
            rect_pt: [36.0, 620.0, 540.0, 6.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Line,
                fill: [0, 0, 0, 0],
                fill_end: None,
                stroke: pal.primary,
                stroke_width: 2.0,
                dashed: false,
                corner_radius: 0.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 18,
            name: "Footer Notes".to_owned(),
            rect_pt: [36.0, 636.0, 540.0, 96.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "Volunteer Sign-Ups & Community Directory\nNeed extra copies for your block association? Stop by the Civic Desk Tuesday through Saturday, 10 AM - 5 PM, or export a print-ready PDF directly from the File menu.".to_owned(),
                font_family: "Sans".to_owned(),
                font_size: 10.5,
                color: pal.muted,
                align: TextAlign::Left,
                margin_pt: 4.0,
                linked_prev: None,
                ..Default::default()
            }),
        },
        // Object parked on the Pubcraft Scratch Area!
        PubObject {
            id: 19,
            name: "Scratch Note (Off-Page)".to_owned(),
            rect_pt: [642.0, 140.0, 150.0, 110.0],
            rotation_deg: -2.5,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Callout,
                fill: [255, 249, 196, 255],
                fill_end: None,
                stroke: [212, 180, 68, 255],
                stroke_width: 1.25,
                dashed: false,
                corner_radius: 8.0,
                style: ShapeStyle::default(),
            }),
        },
    ];

    let page2_objects = vec![
        PubObject {
            id: 20,
            name: "Page 2 WordArt Header".to_owned(),
            rect_pt: [36.0, 44.0, 540.0, 58.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::WordArt(WordArtData {
                text: "EVENTS & CALENDAR".to_owned(),
                font_size: 28.0,
                fill: pal.primary,
                outline: pal.secondary,
                shadow_color: [180, 204, 200, 255],
                wave: false,
                style: WordArtStyle::default(),
            }),
        },
        PubObject {
            id: 21,
            name: "Monthly Calendar".to_owned(),
            rect_pt: [36.0, 118.0, 540.0, 270.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::MonthlyCalendar { year: 2026, month: 12 },
                title: "DECEMBER 2026".to_owned(),
                body: "Community Events".to_owned(),
                accent: pal.primary,
                background: [255, 255, 255, 255],
                text_color: pal.text_dark,
            }),
        },
        PubObject {
            id: 22,
            name: "Column Left Copy".to_owned(),
            rect_pt: [36.0, 408.0, 260.0, 320.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "Winter Craft & Print Fair\n\nLocal illustrators, bookbinders, and ceramicists gather every first Saturday in the Main Hall. Tables are open to first-time exhibitors with sliding-scale booth rates.\n\n• Morning setup begins at 8:00 AM\n• Youth art table from 10:00 AM - 1:00 PM\n• Hot cider served in the courtyard".to_owned(),
                font_family: "Sans".to_owned(),
                font_size: 11.0,
                color: pal.text_dark,
                fill: pal.accent2,
                stroke: pal.primary,
                stroke_width: 0.75,
                margin_pt: 10.0,
                ..Default::default()
            }),
        },
        PubObject {
            id: 23,
            name: "Geometric Showcase".to_owned(),
            rect_pt: [316.0, 408.0, 260.0, 320.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Picture(PictureData {
                title: "Studio Workshop Showcase".to_owned(),
                caption: "Screenprinting & letterpress sessions".to_owned(),
                art: PlaceholderArt::GeometricAbstract,
                tint: pal.accent1,
                border_color: [204, 212, 212, 255],
                border_width: 1.0,
                show_caption: true,
                image_png: None,
                field: None,
                edit: PictureEdit::default(),
            }),
        },
    ];

    let page3_objects = vec![
        PubObject {
            id: 30,
            name: "Directory Header".to_owned(),
            rect_pt: [36.0, 44.0, 540.0, 60.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::RoundedRect,
                fill: pal.primary,
                fill_end: Some(pal.secondary),
                stroke: pal.secondary,
                stroke_width: 0.0,
                dashed: false,
                corner_radius: 10.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 31,
            name: "Directory Title".to_owned(),
            rect_pt: [52.0, 56.0, 508.0, 36.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "NEIGHBORHOOD DIRECTORY & RESOURCES".to_owned(),
                font_size: 16.0,
                bold: true,
                color: [255, 255, 255, 255],
                align: TextAlign::Center,
                ..Default::default()
            }),
        },
        PubObject {
            id: 32,
            name: "Directory Table".to_owned(),
            rect_pt: [36.0, 124.0, 540.0, 240.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Table(TableData {
                rows: 5,
                cols: 3,
                cells: vec![
                    vec!["Service".into(), "Hours".into(), "Contact".into()],
                    vec!["Community Print Lab".into(), "Tue - Sat, 10 - 6".into(), "ext. 204".into()],
                    vec!["Tool Lending Library".into(), "Wed - Sun, 9 - 5".into(), "ext. 118".into()],
                    vec!["Civic Garden Co-op".into(), "Daily Dawn - Dusk".into(), "ext. 312".into()],
                    vec!["Youth Media Studio".into(), "Mon - Fri, 3 - 8".into(), "ext. 405".into()],
                ],
                header_row: true,
                header_fill: pal.primary,
                stripe_fill: pal.accent2,
                border_color: [192, 202, 202, 255],
                border_width: 0.75,
                font_size: 10.5,
                layout: TableLayout::default(),
            }),
        },
        PubObject {
            id: 33,
            name: "Back Cover Star Badge".to_owned(),
            rect_pt: [446.0, 400.0, 120.0, 120.0],
            rotation_deg: 8.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Star5,
                fill: pal.accent1,
                fill_end: None,
                stroke: pal.secondary,
                stroke_width: 1.5,
                dashed: false,
                corner_radius: 0.0,
                style: ShapeStyle::default(),
            }),
        },
    ];

    Publication {
        settings: DocSettings::default(),
        title: "Northwood_Newsletter.pubx".to_owned(),
        file_path: None,
        dirty: false,
        page_size: PageSizePreset::Letter,
        orientation: Orientation::Portrait,
        margins: Margins::moderate(),
        guides: GridGuides { columns: 2, rows: 2, ..Default::default() },
        color_scheme: ColorSchemeId::Metro,
        font_scheme: "Segoe / Calibri".to_owned(),
        business_info: BusinessInfo::default(),
        mail_merge: MailMergeState::default(),
        masters: vec![master],
        pages: vec![
            PubPage {
                hide_master: false,
                background_fill: None,
                section: None,
                id: 2,
                name: "Page 1 (Front)".to_owned(),
                master_id: Some(1),
                background: PageBackground::default(),
                objects: page1_objects,
            },
            PubPage {
                hide_master: false,
                background_fill: None,
                section: None,
                id: 3,
                name: "Page 2 (Events)".to_owned(),
                master_id: Some(1),
                background: PageBackground::default(),
                objects: page2_objects,
            },
            PubPage {
                hide_master: false,
                background_fill: None,
                section: None,
                id: 4,
                name: "Page 3 (Directory)".to_owned(),
                master_id: Some(1),
                background: PageBackground::default(),
                objects: page3_objects,
            },
        ],
        active_page: 0,
        two_page_spread: false,
        editing_master: false,
        next_id: 100,
    }
}

fn build_flyer_template() -> Publication {
    let mut pub_doc = build_blank_template("Workshop_Flyer.pubx", PageSizePreset::Letter, Orientation::Portrait);
    let pal = ColorSchemeId::Equity.palette();
    pub_doc.color_scheme = ColorSchemeId::Equity;
    pub_doc.masters[0].accent = pal.primary;
    pub_doc.pages[0].background = PageBackground::TopGradient([254, 249, 245, 255], [255, 255, 255, 255]);
    pub_doc.pages[0].objects = vec![
        PubObject {
            id: 10,
            name: "Flyer Banner".to_owned(),
            rect_pt: [36.0, 36.0, 540.0, 110.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::HeaderBanner,
                title: "PRINTMAKING WORKSHOP".to_owned(),
                body: "HANDS-ON TYPOGRAPHY, LAYOUT & BOOK ARTS".to_owned(),
                accent: pal.primary,
                background: pal.secondary,
                text_color: [255, 255, 255, 255],
            }),
        },
        PubObject {
            id: 11,
            name: "Feature Visual".to_owned(),
            rect_pt: [36.0, 166.0, 540.0, 240.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Picture(PictureData {
                title: "Open Press Studio".to_owned(),
                caption: "All inks, papers, and press blocks provided".to_owned(),
                art: PlaceholderArt::GeometricAbstract,
                tint: pal.primary,
                border_color: pal.primary,
                border_width: 1.5,
                show_caption: true,
                image_png: None,
                field: None,
                edit: PictureEdit::default(),
            }),
        },
        PubObject {
            id: 12,
            name: "Details Copy".to_owned(),
            rect_pt: [36.0, 426.0, 330.0, 220.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "Saturday, December 12  •  10:00 AM - 4:00 PM\n\nLearn multi-column grid composition, color harmony, and hand-printed poster techniques. Open to beginners and experienced designers alike.".to_owned(),
                font_size: 13.0,
                color: pal.text_dark,
                margin_pt: 8.0,
                ..Default::default()
            }),
        },
        PubObject {
            id: 13,
            name: "RSVP Coupon".to_owned(),
            rect_pt: [382.0, 426.0, 194.0, 220.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::CouponBox,
                title: "EARLY BIRD PASS".to_owned(),
                body: "Reserve your press station by Friday for 20% off studio supplies.".to_owned(),
                accent: pal.accent1,
                background: pal.accent2,
                text_color: pal.text_dark,
            }),
        },
    ];
    pub_doc.next_id = 30;
    pub_doc
}

fn build_brochure_template() -> Publication {
    let mut pub_doc = build_blank_template("TriFold_Brochure.pubx", PageSizePreset::Letter, Orientation::Landscape);
    pub_doc.guides.columns = 3;
    pub_doc.guides.rows = 1;
    pub_doc.guides.col_gutter = 24.0;
    let pal = ColorSchemeId::Flow.palette();
    pub_doc.color_scheme = ColorSchemeId::Flow;
    pub_doc.masters[0].accent = pal.primary;
    pub_doc.pages[0].name = "Outside Panels".to_owned();
    pub_doc.pages[0].objects = vec![
        PubObject {
            id: 10,
            name: "Back Flap Panel".to_owned(),
            rect_pt: [36.0, 36.0, 224.0, 540.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::Sidebar,
                title: "CONTACT & HOURS".to_owned(),
                body: "Riverbend Design Studio\n420 Market Street\nOpen Mon - Sat\n9:00 AM - 6:00 PM".to_owned(),
                accent: pal.primary,
                background: pal.accent2,
                text_color: pal.text_dark,
            }),
        },
        PubObject {
            id: 11,
            name: "Mailing Address Panel".to_owned(),
            rect_pt: [284.0, 36.0, 224.0, 540.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "RETURN ADDRESS\n420 Market Street, Suite 2B\n\n\n\nPOSTAGE STAMP HERE".to_owned(),
                font_size: 11.0,
                align: TextAlign::Center,
                color: pal.muted,
                stroke: [200, 210, 224, 255],
                stroke_width: 0.75,
                margin_pt: 16.0,
                ..Default::default()
            }),
        },
        PubObject {
            id: 12,
            name: "Front Cover Panel".to_owned(),
            rect_pt: [532.0, 36.0, 224.0, 540.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::HeaderBanner,
                title: "RIVERBEND STUDIO".to_owned(),
                body: "ANNUAL DESIGN SERVICES GUIDE".to_owned(),
                accent: pal.primary,
                background: pal.secondary,
                text_color: [255, 255, 255, 255],
            }),
        },
    ];
    pub_doc.pages.push(PubPage {
        hide_master: false,
        background_fill: None,
        section: None,
        id: 2,
        name: "Inside Spread".to_owned(),
        master_id: Some(1),
        background: PageBackground::default(),
        objects: vec![
            PubObject {
                id: 20,
                name: "Inside Left".to_owned(),
                rect_pt: [36.0, 36.0, 224.0, 540.0],
                rotation_deg: 0.0,
                opacity: 1.0,
                shadow: false,
                locked: false,
                visible: true,
                group_id: None,
            props: ObjectProps::default(),
                kind: PubObjectKind::TextBox(TextBoxData {
                    text: "Our Editorial Process\n\nEvery publication begins with clean typography, balanced margins, and consistent brand color palettes.".to_owned(),
                    font_size: 11.5,
                    color: pal.text_dark,
                    ..Default::default()
                }),
            },
            PubObject {
                id: 21,
                name: "Inside Center Graphic".to_owned(),
                rect_pt: [284.0, 36.0, 224.0, 280.0],
                rotation_deg: 0.0,
                opacity: 1.0,
                shadow: true,
                locked: false,
                visible: true,
                group_id: None,
            props: ObjectProps::default(),
                kind: PubObjectKind::Picture(PictureData {
                    title: "Studio Portfolio".to_owned(),
                    caption: "Print & editorial systems".to_owned(),
                    art: PlaceholderArt::ProductCard,
                    tint: pal.primary,
                    border_color: pal.primary,
                    border_width: 1.0,
                    show_caption: true,
                    image_png: None,
                    field: None,
                edit: PictureEdit::default(),
                }),
            },
        ],
    });
    pub_doc.next_id = 40;
    pub_doc
}

fn build_business_card_template() -> Publication {
    let mut pub_doc = build_blank_template("Business_Card.pubx", PageSizePreset::BusinessCard, Orientation::Landscape);
    pub_doc.margins = Margins { top: 14.0, bottom: 14.0, left: 14.0, right: 14.0 };
    pub_doc.guides.columns = 2;
    pub_doc.guides.rows = 1;
    let pal = ColorSchemeId::Foundry.palette();
    pub_doc.color_scheme = ColorSchemeId::Foundry;
    pub_doc.masters[0].show_page_number = false;
    pub_doc.masters[0].header_text.clear();
    pub_doc.masters[0].footer_text.clear();
    pub_doc.pages[0].objects = vec![
        PubObject {
            id: 10,
            name: "Left Accent Stripe".to_owned(),
            rect_pt: [0.0, 0.0, 14.0, 144.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Rectangle,
                fill: pal.primary,
                fill_end: Some(pal.secondary),
                stroke: pal.primary,
                stroke_width: 0.0,
                dashed: false,
                corner_radius: 0.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 11,
            name: "Name & Title".to_owned(),
            rect_pt: [26.0, 20.0, 210.0, 48.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "JORDAN ELLIS\nSenior Publication Designer".to_owned(),
                font_size: 12.0,
                bold: true,
                color: pal.secondary,
                margin_pt: 2.0,
                ..Default::default()
            }),
        },
        PubObject {
            id: 12,
            name: "Contact Details".to_owned(),
            rect_pt: [26.0, 82.0, 210.0, 48.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "studio@example-press.org\n(555) 014-8820  •  Suite 4B".to_owned(),
                font_size: 8.5,
                color: pal.muted,
                margin_pt: 2.0,
                ..Default::default()
            }),
        },
    ];
    pub_doc.next_id = 30;
    pub_doc
}

fn build_greeting_card_template() -> Publication {
    let mut pub_doc = build_blank_template("Celebration_Card.pubx", PageSizePreset::Letter, Orientation::Portrait);
    let pal = ColorSchemeId::Opulent.palette();
    pub_doc.color_scheme = ColorSchemeId::Opulent;
    pub_doc.pages[0].background = PageBackground::TopGradient(pal.accent2, [255, 255, 255, 255]);
    pub_doc.pages[0].objects = vec![
        PubObject {
            id: 10,
            name: "Decorative Border".to_owned(),
            rect_pt: [48.0, 48.0, 516.0, 696.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::RoundedRect,
                fill: [255, 255, 255, 220],
                fill_end: None,
                stroke: pal.primary,
                stroke_width: 3.0,
                dashed: false,
                corner_radius: 18.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 11,
            name: "Festive Star".to_owned(),
            rect_pt: [246.0, 96.0, 120.0, 120.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Star5,
                fill: pal.accent1,
                fill_end: None,
                stroke: pal.primary,
                stroke_width: 2.0,
                dashed: false,
                corner_radius: 0.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 12,
            name: "Greeting Headline".to_owned(),
            rect_pt: [84.0, 248.0, 444.0, 160.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "WARMEST\nCELEBRATIONS!\n\nWishing you joy and memorable moments ahead.".to_owned(),
                font_size: 24.0,
                bold: true,
                color: pal.secondary,
                align: TextAlign::Center,
                line_spacing: 1.3,
                ..Default::default()
            }),
        },
        PubObject {
            id: 13,
            name: "Accent Ribbon".to_owned(),
            rect_pt: [156.0, 540.0, 300.0, 52.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::BadgeRibbon,
                title: "WITH BEST WISHES".to_owned(),
                body: String::new(),
                accent: pal.primary,
                background: pal.primary,
                text_color: [255, 255, 255, 255],
            }),
        },
    ];
    pub_doc.next_id = 30;
    pub_doc
}

fn build_thank_you_template() -> Publication {
    let mut pub_doc = build_blank_template("Thank_You_Cards.pubx", PageSizePreset::Letter, Orientation::Landscape);
    let pal = ColorSchemeId::Aqua.palette();
    pub_doc.color_scheme = ColorSchemeId::Aqua;
    pub_doc.guides.columns = 2;
    pub_doc.guides.col_gutter = 24.0;
    pub_doc.pages[0].objects = vec![
        PubObject {
            id: 10,
            name: "Left Card Frame".to_owned(),
            rect_pt: [36.0, 36.0, 348.0, 540.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Rectangle,
                fill: pal.primary,
                fill_end: None,
                stroke: pal.secondary,
                stroke_width: 2.0,
                dashed: false,
                corner_radius: 0.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 11,
            name: "Left Card Copy".to_owned(),
            rect_pt: [64.0, 220.0, 292.0, 140.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "THANK YOU\n\nFor your generous support and kindness.".to_owned(),
                font_size: 20.0,
                bold: true,
                color: [255, 255, 255, 255],
                align: TextAlign::Center,
                ..Default::default()
            }),
        },
        PubObject {
            id: 12,
            name: "Right Card Frame".to_owned(),
            rect_pt: [408.0, 36.0, 348.0, 540.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Rectangle,
                fill: pal.primary,
                fill_end: None,
                stroke: pal.secondary,
                stroke_width: 2.0,
                dashed: false,
                corner_radius: 0.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 13,
            name: "Right Card Copy".to_owned(),
            rect_pt: [436.0, 220.0, 292.0, 140.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "THANK YOU\n\nFor your generous support and kindness.".to_owned(),
                font_size: 20.0,
                bold: true,
                color: [255, 255, 255, 255],
                align: TextAlign::Center,
                ..Default::default()
            }),
        },
    ];
    pub_doc.next_id = 30;
    pub_doc
}

fn build_postcard_template() -> Publication {
    let mut pub_doc = build_blank_template("Event_Postcard.pubx", PageSizePreset::Postcard, Orientation::Landscape);
    pub_doc.mail_merge = MailMergeState::default();
    let pal = ColorSchemeId::Concourse.palette();
    pub_doc.color_scheme = ColorSchemeId::Concourse;
    pub_doc.margins = Margins::narrow();
    pub_doc.pages[0].objects = vec![
        PubObject {
            id: 10,
            name: "Postcard Left Message".to_owned(),
            rect_pt: [24.0, 24.0, 186.0, 240.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "<<Greeting Line>>\n\nJoin us at the seasonal studio open house this Saturday from 10 AM to 4 PM!\n\nToggle Preview Results on the Mailings tab to step through recipients.".to_owned(),
                font_size: 10.5,
                color: pal.text_dark,
                fill: pal.accent2,
                stroke: pal.primary,
                stroke_width: 0.75,
                margin_pt: 8.0,
                ..Default::default()
            }),
        },
        PubObject {
            id: 11,
            name: "Stamp Box".to_owned(),
            rect_pt: [346.0, 24.0, 62.0, 72.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::Rectangle,
                fill: [255, 255, 255, 255],
                fill_end: None,
                stroke: pal.muted,
                stroke_width: 1.0,
                dashed: true,
                corner_radius: 0.0,
                style: ShapeStyle::default(),
            }),
        },
        PubObject {
            id: 12,
            name: "Recipient Merge Block".to_owned(),
            rect_pt: [228.0, 128.0, 180.0, 120.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::TextBox(TextBoxData {
                text: "<<Address Block>>".to_owned(),
                font_size: 11.0,
                color: pal.text_dark,
                stroke: pal.muted,
                stroke_width: 0.5,
                margin_pt: 6.0,
                ..Default::default()
            }),
        },
    ];
    pub_doc.next_id = 30;
    pub_doc
}

fn build_calendar_poster_template() -> Publication {
    let mut pub_doc = build_blank_template("Monthly_Calendar.pubx", PageSizePreset::Letter, Orientation::Landscape);
    let pal = ColorSchemeId::Metro.palette();
    pub_doc.color_scheme = ColorSchemeId::Metro;
    pub_doc.pages[0].objects = vec![
        PubObject {
            id: 10,
            name: "Calendar Header".to_owned(),
            rect_pt: [36.0, 36.0, 720.0, 74.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::HeaderBanner,
                title: "DECEMBER 2026 SCHEDULE".to_owned(),
                body: "STUDIO MILESTONES, WORKSHOPS & DEADLINES".to_owned(),
                accent: pal.primary,
                background: pal.secondary,
                text_color: [255, 255, 255, 255],
            }),
        },
        PubObject {
            id: 11,
            name: "Full Calendar Grid".to_owned(),
            rect_pt: [36.0, 124.0, 520.0, 444.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::MonthlyCalendar { year: 2026, month: 12 },
                title: "DECEMBER 2026".to_owned(),
                body: String::new(),
                accent: pal.primary,
                background: [255, 255, 255, 255],
                text_color: pal.text_dark,
            }),
        },
        PubObject {
            id: 12,
            name: "Notes Sidebar".to_owned(),
            rect_pt: [572.0, 124.0, 184.0, 444.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::Sidebar,
                title: "KEY DATES".to_owned(),
                body: "• Dec 4 — Print Proofs\n• Dec 12 — Open Studio\n• Dec 18 — Newsletter Press\n• Dec 22 — Holiday Potluck".to_owned(),
                accent: pal.primary,
                background: pal.accent2,
                text_color: pal.text_dark,
            }),
        },
    ];
    pub_doc.next_id = 30;
    pub_doc
}

fn build_gift_coupons_template() -> Publication {
    let mut pub_doc = build_blank_template("Gift_Coupons.pubx", PageSizePreset::Letter, Orientation::Portrait);
    let pal = ColorSchemeId::Oriel.palette();
    pub_doc.color_scheme = ColorSchemeId::Oriel;
    pub_doc.guides.columns = 2;
    pub_doc.guides.rows = 3;
    let titles = [
        ("COFFEE & PASTRY", "Good for one warm beverage and pastry of your choice."),
        ("STUDIO PASS", "Redeem for one afternoon open-press studio session."),
        ("BOOK EXCHANGE", "Bring this coupon for two complimentary paperbacks."),
        ("GARDEN SEED PACK", "Pick up a seasonal native flower seed bundle."),
        ("PRINT POSTER", "One free 11 x 17 inch poster print on matte stock."),
        ("FRIEND INVITE", "Admit two guests to any weekend community workshop."),
    ];
    let mut objects = Vec::new();
    for (i, (title, body)) in titles.iter().enumerate() {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        let x = 36.0 + col * 278.0;
        let y = 44.0 + row * 238.0;
        objects.push(PubObject {
            id: 10 + i as u64,
            name: format!("Coupon {}", i + 1),
            rect_pt: [x, y, 262.0, 214.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            props: ObjectProps::default(),
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::CouponBox,
                title: (*title).to_owned(),
                body: (*body).to_owned(),
                accent: if i % 2 == 0 { pal.primary } else { pal.secondary },
                background: [255, 255, 255, 255],
                text_color: pal.text_dark,
            }),
        });
    }
    pub_doc.pages[0].objects = objects;
    pub_doc.next_id = 30;
    pub_doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_blank_publications_have_no_sample_recipients() {
        for kind in [TemplateKind::BlankLetter, TemplateKind::BlankLetterLandscape, TemplateKind::BlankA4] {
            let mut doc = Publication::from_template(kind);
            assert!(doc.mail_merge.rows.is_empty());
            assert_eq!(doc.mail_merge.columns, crate::merge::standard_columns());
            doc.mail_merge.rows.push(crate::merge::MergeRow::new(vec!["Example".into(), "".into(), "".into(), "".into(), "".into(), "".into()]));
            let bytes = crate::store::to_bytes(&doc).unwrap();
            assert_eq!(crate::store::from_bytes(&bytes).unwrap().mail_merge.rows, doc.mail_merge.rows);
        }
        assert_eq!(Publication::from_template(TemplateKind::Postcard).mail_merge.rows.len(), 3);
    }

    #[test]
    fn mail_merge_substitutes_when_preview_enabled() {
        let mut doc = Publication::from_template(TemplateKind::Postcard);
        let raw = "Dear <<First Name>> at <<Organization>>";
        assert_eq!(doc.resolve_merge_text(raw), raw);
        doc.mail_merge.preview = true;
        doc.mail_merge.current_index = 0;
        let merged = doc.resolve_merge_text(raw);
        assert!(merged.contains("Jordan") && merged.contains("Riverbend Civic Arts"));
    }

    #[test]
    fn page_operations_and_table_mutations() {
        let mut doc = Publication::from_template(TemplateKind::BlankLetter);
        assert_eq!(doc.pages.len(), 1);
        doc.add_blank_page(0);
        assert_eq!(doc.pages.len(), 2);
        doc.duplicate_page(1);
        assert_eq!(doc.pages.len(), 3);
        doc.move_page_up(2);
        doc.move_page_down(1);
        doc.delete_page(2);
        assert_eq!(doc.pages.len(), 2);

        let mut tbl = TableData {
            rows: 2,
            cols: 2,
            cells: vec![vec!["A".into(), "B".into()], vec!["1".into(), "2".into()]],
            header_row: true,
            header_fill: [0, 0, 0, 255],
            stripe_fill: [240, 240, 240, 255],
            border_color: [200, 200, 200, 255],
            border_width: 1.0,
            font_size: 10.0,
            layout: TableLayout::default(),
        };
        tbl.add_row();
        tbl.add_col();
        assert_eq!((tbl.rows, tbl.cols), (3, 3));
        tbl.remove_row();
        tbl.remove_col();
        assert_eq!((tbl.rows, tbl.cols), (2, 2));
    }
}
