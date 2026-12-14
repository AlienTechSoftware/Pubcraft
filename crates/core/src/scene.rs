//! What a page looks like, independent of where it is drawn: the raster, PDF and HTML writers all
//! read this list. Points, y down, origin at the page's top left.

use std::sync::Arc;

use image::RgbaImage;
use kurbo::{Affine, BezPath, Rect, Shape as _};

use crate::layout::GlyphRun;
use crate::props::{GradientStop, ImageBytes, PatternKind, Rgba};

#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Rgba),
    Linear {
        from: (f32, f32),
        to: (f32, f32),
        stops: Vec<GradientStop>,
    },
    /// Ellipse-shaped: `radius` per axis.
    Radial {
        center: (f32, f32),
        radius: (f32, f32),
        stops: Vec<GradientStop>,
    },
    Pattern {
        kind: PatternKind,
        fore: Rgba,
        back: Rgba,
    },
}

#[derive(Clone, Debug)]
pub struct Stroke {
    pub color: Rgba,
    pub width: f32,
    pub dash: Vec<f32>,
    pub round: bool,
}

/// A decoded picture with the file it came from, so a PDF can embed the original.
#[derive(Clone, Debug)]
pub struct Picture {
    pub pixels: Arc<RgbaImage>,
    /// The untouched file, when the pixels are exactly its picture.
    pub source: Option<ImageBytes>,
}

#[derive(Clone, Debug)]
pub enum Node {
    Path {
        path: BezPath,
        fill: Option<Paint>,
        even_odd: bool,
        stroke: Option<Stroke>,
    },
    Glyphs(GlyphRun),
    Image {
        picture: Picture,
        rect: Rect,
    },
    Group(Group),
    /// A hyperlink area.
    Link {
        rect: Rect,
        target: String,
    },
}

#[derive(Clone, Debug)]
pub struct Group {
    pub transform: Affine,
    pub opacity: f32,
    pub clip: Option<BezPath>,
    /// Softens the group's edges, for shadows and glows. Points.
    pub blur: f32,
    /// Draw everything in this one colour, keeping only its shape.
    pub tint: Option<Rgba>,
    /// Marks for the printer, on the plate of every ink.
    pub registration: bool,
    pub nodes: Vec<Node>,
}

impl Default for Group {
    fn default() -> Self {
        Self { transform: Affine::IDENTITY, opacity: 1.0, clip: None, blur: 0.0, tint: None, registration: false, nodes: Vec::new() }
    }
}

impl Group {
    pub fn of(nodes: Vec<Node>) -> Self {
        Self { nodes, ..Self::default() }
    }

    pub fn is_plain(&self) -> bool {
        self.opacity >= 1.0 && self.blur <= 0.0 && self.tint.is_none()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub size: [f32; 2],
    pub nodes: Vec<Node>,
}

pub fn rect_path(x: f32, y: f32, w: f32, h: f32) -> BezPath {
    Rect::new(f64::from(x), f64::from(y), f64::from(x + w), f64::from(y + h)).to_path(0.1)
}

impl Node {
    pub fn fill_rect(x: f32, y: f32, w: f32, h: f32, color: Rgba) -> Self {
        Self::Path { path: rect_path(x, y, w, h), fill: Some(Paint::Solid(color)), even_odd: false, stroke: None }
    }

    pub fn line(a: (f32, f32), b: (f32, f32), color: Rgba, width: f32) -> Self {
        let mut p = BezPath::new();
        p.move_to((f64::from(a.0), f64::from(a.1)));
        p.line_to((f64::from(b.0), f64::from(b.1)));
        Self::Path { path: p, fill: None, even_odd: false, stroke: Some(Stroke { color, width, dash: Vec::new(), round: false }) }
    }
}

/// Every glyph's outline of `run`, placed.
pub fn run_outline(run: &GlyphRun) -> BezPath {
    let db = pubcraft_fonts::FontDb::global();
    let unit = f64::from(run.size) / run.face.upem;
    let mut out = BezPath::new();
    for g in &run.glyphs {
        let place = Affine::translate((f64::from(g.x), f64::from(g.y))) * Affine::scale_non_uniform(unit * f64::from(run.scale), unit);
        out.extend((place * (*db.outline(&run.face, g.gid)).clone()).iter());
    }
    out
}

impl Scene {
    /// All text in the scene, in drawing order, one entry per run.
    pub fn texts(&self) -> Vec<String> {
        fn walk(nodes: &[Node], out: &mut Vec<String>) {
            for n in nodes {
                match n {
                    Node::Glyphs(r) => out.push(r.text.clone()),
                    Node::Group(g) if g.tint.is_none() => walk(&g.nodes, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.nodes, &mut out);
        out
    }
}
