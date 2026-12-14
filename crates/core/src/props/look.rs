//! Looks beyond a fill, an outline and a shadow: kinds of lines, reflections, soft edges, bevels,
//! depth, patterns, and effects on letters.

use serde::{Deserialize, Serialize};

use super::{FillStyle, Glow, Rgba, Shadow};

// ---------------------------------------------------------------------------------------------
// Lines
// ---------------------------------------------------------------------------------------------

/// The lines one outline is made of, from the outside in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Compound {
    #[default]
    Single,
    Double,
    ThickThin,
    ThinThick,
    Triple,
}

impl Compound {
    pub const ALL: [Self; 5] = [Self::Single, Self::Double, Self::ThickThin, Self::ThinThick, Self::Triple];

    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Double => "Double",
            Self::ThickThin => "Thick and thin",
            Self::ThinThick => "Thin and thick",
            Self::Triple => "Triple",
        }
    }

    /// Each line's middle and width, as shares of the whole width; the middle counts outwards.
    pub fn bands(self) -> &'static [(f32, f32)] {
        const THIRD: f32 = 1.0 / 3.0;
        const SIXTH: f32 = 1.0 / 6.0;
        match self {
            Self::Single => &[(0.0, 1.0)],
            Self::Double => &[(THIRD, THIRD), (-THIRD, THIRD)],
            Self::ThickThin => &[(0.2, 0.6), (-0.4, 0.2)],
            Self::ThinThick => &[(0.4, 0.2), (-0.2, 0.6)],
            Self::Triple => &[(0.5 - SIXTH / 2.0, SIXTH), (0.0, THIRD), (SIXTH / 2.0 - 0.5, SIXTH)],
        }
    }
}

/// How the ends of a line and its dashes look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LineCap {
    #[default]
    Flat,
    Round,
    Square,
}

impl LineCap {
    pub const ALL: [Self; 3] = [Self::Flat, Self::Round, Self::Square];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::Round => "Round",
            Self::Square => "Square",
        }
    }
}

/// How the corners of an outline look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

impl LineJoin {
    pub const ALL: [Self; 3] = [Self::Miter, Self::Round, Self::Bevel];

    pub fn label(self) -> &'static str {
        match self {
            Self::Miter => "Pointed",
            Self::Round => "Round",
            Self::Bevel => "Cut off",
        }
    }
}

/// What an object's outline looks like beside its colour, width and dash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LineLook {
    pub compound: Compound,
    pub cap: LineCap,
    pub join: LineJoin,
}

impl LineLook {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Extent {
    Small,
    #[default]
    Medium,
    Large,
}

impl Extent {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    /// Times the line's width.
    pub fn times(self) -> f32 {
        match self {
            Self::Small => 2.0,
            Self::Medium => 3.0,
            Self::Large => 5.0,
        }
    }
}

/// The size of an arrow head, for the width of its line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HeadSize {
    pub width: Extent,
    pub length: Extent,
}

// ---------------------------------------------------------------------------------------------
// Effects
// ---------------------------------------------------------------------------------------------

/// A shadow that is not simply its object moved: lying on the ground, larger, or leaning.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowShape {
    /// Across and down.
    pub scale: [f32; 2],
    /// How far a point moves right for each point it lies further down.
    pub lean: f32,
    /// The place that stays where it is, in shares of the object's box.
    pub from: [f32; 2],
}

impl Default for ShadowShape {
    fn default() -> Self {
        Self { scale: [1.0; 2], lean: 0.0, from: [0.5; 2] }
    }
}

/// How a mirror image below an object fades away. Its opacity where it begins is kept apart.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reflection {
    /// How much of the object shows before nothing is left, 0 to 1.
    pub size: f32,
    /// From the object to its reflection, in points.
    pub distance: f32,
    pub blur: f32,
}

impl Default for Reflection {
    fn default() -> Self {
        Self { size: 0.35, distance: 0.0, blur: 0.5 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum BevelKind {
    #[default]
    Circle,
    RelaxedInset,
    Cross,
    CoolSlant,
    Angle,
    SoftRound,
    Convex,
    Slope,
    Divot,
    Riblet,
    HardEdge,
    ArtDeco,
}

impl BevelKind {
    pub const ALL: [Self; 12] = [
        Self::Circle,
        Self::RelaxedInset,
        Self::Cross,
        Self::CoolSlant,
        Self::Angle,
        Self::SoftRound,
        Self::Convex,
        Self::Slope,
        Self::Divot,
        Self::Riblet,
        Self::HardEdge,
        Self::ArtDeco,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Circle => "Circle",
            Self::RelaxedInset => "Relaxed Inset",
            Self::Cross => "Cross",
            Self::CoolSlant => "Cool Slant",
            Self::Angle => "Angle",
            Self::SoftRound => "Soft Round",
            Self::Convex => "Convex",
            Self::Slope => "Slope",
            Self::Divot => "Divot",
            Self::Riblet => "Riblet",
            Self::HardEdge => "Hard Edge",
            Self::ArtDeco => "Art Deco",
        }
    }

    /// How steeply the edge rises at `t`, 0 at the rim and 1 where the flat top begins.
    pub fn slope(self, t: f32) -> f32 {
        let pi = std::f32::consts::PI;
        match self {
            Self::Circle => ((1.0 - t) / (1.0 - (1.0 - t).powi(2)).max(0.05).sqrt()).min(3.0),
            Self::RelaxedInset => -0.9 * (pi * 2.0 * t).sin(),
            Self::Cross => {
                if t < 0.35 || t > 0.65 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::CoolSlant => 0.5 + 0.5 * t,
            Self::Angle => 1.0,
            Self::SoftRound => (pi * t / 2.0).cos() * 1.2,
            Self::Convex => 1.6 * t,
            Self::Slope => 0.6 * (1.0 + (pi * t).cos()),
            Self::Divot => {
                if t < 0.5 {
                    -1.2 * (1.0 - t)
                } else {
                    1.2 * t
                }
            }
            Self::Riblet => {
                if t < 0.5 {
                    1.4
                } else {
                    -1.4
                }
            }
            Self::HardEdge => {
                if t < 0.25 {
                    2.6
                } else {
                    0.15
                }
            }
            Self::ArtDeco => {
                if (0.25..0.4).contains(&t) || (0.7..0.85).contains(&t) {
                    0.0
                } else {
                    1.3
                }
            }
        }
    }
}

/// Edges cut at an angle, so a flat shape looks raised.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bevel {
    pub kind: BevelKind,
    /// How far it reaches into the shape, and how high it rises, in points.
    pub width: f32,
    pub height: f32,
}

impl Bevel {
    pub fn of(kind: BevelKind) -> Self {
        Self { kind, width: 6.0, height: 6.0 }
    }
}

/// A shape with a body behind it, turned in space.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Solid {
    /// How far the body reaches back, in points.
    pub depth: f32,
    /// The body's colour; the shape's own without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgba>,
    /// Turned about the line across its middle, and about the line down its middle, in degrees.
    pub turn: [f32; 2],
    /// Where the lines going back meet, in points from the object's middle.
    pub vanish: [f32; 2],
    /// How far away the eye is, in points; 0 for lines that never meet, which then run towards
    /// `vanish`.
    pub eye: f32,
    /// How much darker the front is, 0 to 1.
    pub shade: f32,
}

impl Default for Solid {
    fn default() -> Self {
        Self { depth: 0.0, color: None, turn: [0.0; 2], vanish: [0.0; 2], eye: 700.0, shade: 0.0 }
    }
}

/// Looks of letters that a colour and a switch cannot give.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TextLook {
    /// Instead of the text's colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<FillStyle>,
    /// Only the outline shows.
    pub hollow: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<(Rgba, f32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    /// Its opacity where it begins, and the rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reflection: Option<(f32, Reflection)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bevel: Option<Bevel>,
}

impl TextLook {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}
