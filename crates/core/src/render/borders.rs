//! Original procedural edge-and-corner BorderArt designs.
//!
//! Each design defines a corner square `[0..s, 0..s]` (with outer corner at `(0, 0)` and inner
//! corner at `(s, s)`) and an edge unit `[0..len, 0..s]` (with outer boundary at `y = 0` and inner
//! boundary at `y = s`). Corners and edges share exact seam coordinates so every rectangle aspect
//! ratio joins cleanly around all four sides.

use std::f64::consts::{FRAC_PI_2, PI};

use kurbo::{Affine, BezPath, Circle, CubicBez, ParamCurve as _, Point, Rect, Shape as _};

use crate::props::{BorderArt, LineCap, LineJoin, Rgba};
use crate::scene::{Node, Paint, Stroke};

/// Maximum edge segments per side to guard against extreme aspect ratios.
const MAX_SEGMENTS: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Design {
    ArtDeco,
    GreekMeander,
    CelticInterlace,
    Laurel,
    ScallopLace,
    DiamondLattice,
    DottedFiligree,
    StitchedRibbon,
}

impl Design {
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        match id {
            "artDeco" => Some(Self::ArtDeco),
            "greekMeander" => Some(Self::GreekMeander),
            "celticInterlace" => Some(Self::CelticInterlace),
            "laurel" => Some(Self::Laurel),
            "scallop" => Some(Self::ScallopLace),
            "diamondLattice" => Some(Self::DiamondLattice),
            "dottedFiligree" => Some(Self::DottedFiligree),
            "stitchedRibbon" => Some(Self::StitchedRibbon),
            _ => None,
        }
    }

    /// Natural edge-unit length as a multiple of border thickness `s`.
    fn aspect(self) -> f64 {
        match self {
            Self::ArtDeco | Self::CelticInterlace | Self::DottedFiligree => 1.5,
            Self::Laurel => 1.4,
            Self::GreekMeander | Self::ScallopLace | Self::StitchedRibbon => 1.2,
            Self::DiamondLattice => 1.0,
        }
    }

    fn corner(self, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
        match self {
            Self::ArtDeco => art_deco_corner(s, primary, accent),
            Self::GreekMeander => greek_meander_corner(s, primary, accent),
            Self::CelticInterlace => celtic_corner(s, primary, accent),
            Self::Laurel => laurel_corner(s, primary, accent),
            Self::ScallopLace => scallop_corner(s, primary, accent),
            Self::DiamondLattice => diamond_lattice_corner(s, primary, accent),
            Self::DottedFiligree => dotted_filigree_corner(s, primary, accent),
            Self::StitchedRibbon => stitched_ribbon_corner(s, primary, accent),
        }
    }

    fn edge(self, len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
        match self {
            Self::ArtDeco => art_deco_edge(len, s, primary, accent),
            Self::GreekMeander => greek_meander_edge(len, s, primary, accent),
            Self::CelticInterlace => celtic_edge(len, s, primary, accent),
            Self::Laurel => laurel_edge(len, s, primary, accent),
            Self::ScallopLace => scallop_edge(len, s, primary, accent),
            Self::DiamondLattice => diamond_lattice_edge(len, s, primary, accent),
            Self::DottedFiligree => dotted_filigree_edge(len, s, primary, accent),
            Self::StitchedRibbon => stitched_ribbon_edge(len, s, primary, accent),
        }
    }
}

/// Draw an edge-and-corner BorderArt design if `b.shape` names one. Returns `true` if handled.
pub(super) fn draw(b: &BorderArt, w: f32, h: f32, out: &mut Vec<Node>) -> bool {
    let Some(design) = Design::from_id(&b.shape) else { return false };
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return true;
    }
    let requested = if b.size.is_finite() { b.size.clamp(3.0, 144.0) } else { 12.0 };
    let (w, h) = (f64::from(w), f64::from(h));
    let s = f64::from(requested).min(w * 0.5).min(h * 0.5);
    if s < 0.5 {
        return true;
    }
    let primary = b.color;
    let accent = b.second.unwrap_or(b.color);
    let corner = design.corner(s, primary, accent);

    // 4 corners rotated clockwise around the box so every outgoing/incoming seam matches.
    for (tx, ty, angle) in [(0.0, 0.0, 0.0), (w, 0.0, FRAC_PI_2), (w, h, PI), (0.0, h, -FRAC_PI_2)] {
        let m = Affine::translate((tx, ty)) * Affine::rotate(angle);
        emit(&corner, m, out);
    }

    // Horizontal edges (top left->right, bottom right->left).
    let room_h = w - 2.0 * s;
    if room_h > 0.01 {
        let n = ((room_h / (s * design.aspect())).round() as usize).clamp(1, MAX_SEGMENTS);
        let step = room_h / n as f64;
        let edge = design.edge(step, s, primary, accent);
        for i in 0..n {
            let off = i as f64 * step;
            emit(&edge, Affine::translate((s + off, 0.0)), out);
            emit(&edge, Affine::translate((w - s - off, h)) * Affine::rotate(PI), out);
        }
    }

    // Vertical edges (right top->bottom, left bottom->top).
    let room_v = h - 2.0 * s;
    if room_v > 0.01 {
        let n = ((room_v / (s * design.aspect())).round() as usize).clamp(1, MAX_SEGMENTS);
        let step = room_v / n as f64;
        let edge = design.edge(step, s, primary, accent);
        for i in 0..n {
            let off = i as f64 * step;
            emit(&edge, Affine::translate((w, s + off)) * Affine::rotate(FRAC_PI_2), out);
            emit(&edge, Affine::translate((0.0, h - s - off)) * Affine::rotate(-FRAC_PI_2), out);
        }
    }

    true
}

fn emit(nodes: &[Node], m: Affine, out: &mut Vec<Node>) {
    for n in nodes {
        if let Node::Path { path, fill, even_odd, stroke } = n {
            out.push(Node::Path { path: m * path.clone(), fill: fill.clone(), even_odd: *even_odd, stroke: stroke.clone() });
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Shared geometry helpers
// -------------------------------------------------------------------------------------------------

fn fill_node(path: BezPath, color: Rgba) -> Node {
    Node::Path { path, fill: Some(Paint::Solid(color)), even_odd: false, stroke: None }
}

fn stroke_node(path: BezPath, color: Rgba, width: f64, round: bool) -> Node {
    let stroke = if round {
        Stroke::round(color, width as f32)
    } else {
        Stroke { cap: LineCap::Flat, join: LineJoin::Miter, ..Stroke::of(color, width as f32) }
    };
    Node::Path { path, fill: None, even_odd: false, stroke: Some(stroke) }
}

fn rect_fill(x0: f64, y0: f64, x1: f64, y1: f64, color: Rgba) -> Node {
    fill_node(Rect::new(x0, y0, x1, y1).to_path(0.05), color)
}

fn poly_fill(pts: &[(f64, f64)], color: Rgba) -> Node {
    let mut p = BezPath::new();
    for (i, &pt) in pts.iter().enumerate() {
        if i == 0 { p.move_to(pt) } else { p.line_to(pt) }
    }
    p.close_path();
    fill_node(p, color)
}

fn polyline(pts: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, &pt) in pts.iter().enumerate() {
        if i == 0 { p.move_to(pt) } else { p.line_to(pt) }
    }
    p
}

fn disc(cx: f64, cy: f64, r: f64, color: Rgba) -> Node {
    fill_node(Circle::new((cx, cy), r).to_path(0.02), color)
}

/// Corner L-shaped rail spanning `[0..s, 0..s]` from `(a, s+eps)` around `(a, a)` to `(s+eps, a)`,
/// of thickness `b - a`.
fn corner_l_rail(a: f64, b: f64, s: f64, color: Rgba) -> Node {
    let eps = s * 0.004;
    poly_fill(&[(a, s + eps), (a, a), (s + eps, a), (s + eps, b), (b, b), (b, s + eps)], color)
}

/// Edge horizontal rail spanning `[-eps..len+eps]` at `y ∈ [a..b]`.
fn edge_rail(a: f64, b: f64, len: f64, s: f64, color: Rgba) -> Node {
    let eps = s * 0.004;
    rect_fill(-eps, a, len + eps, b, color)
}

/// An almond-shaped leaf from `(x0, y0)` pointing in direction `angle` with length `len` and
/// half-width `half_w`.
fn leaf(x0: f64, y0: f64, angle: f64, len: f64, half_w: f64, color: Rgba) -> Node {
    let (ca, sa) = (angle.cos(), angle.sin());
    let pt = |u: f64, v: f64| Point::new(x0 + u * ca - v * sa, y0 + u * sa + v * ca);
    let mut p = BezPath::new();
    p.move_to(pt(0.0, 0.0));
    p.curve_to(pt(len * 0.32, -half_w), pt(len * 0.72, -half_w * 0.7), pt(len, 0.0));
    p.curve_to(pt(len * 0.72, half_w * 0.7), pt(len * 0.32, half_w), pt(0.0, 0.0));
    p.close_path();
    fill_node(p, color)
}

// -------------------------------------------------------------------------------------------------
// 1. Art Deco
// -------------------------------------------------------------------------------------------------

fn art_deco_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let mut out = vec![
        corner_l_rail(0.06 * s, 0.16 * s, s, primary),
        corner_l_rail(0.84 * s, 0.94 * s, s, primary),
        // Middle rail stubs connecting to the central stepped motif.
        rect_fill(0.70 * s, 0.46 * s, s + eps, 0.54 * s, primary),
        rect_fill(0.46 * s, 0.70 * s, 0.54 * s, s + eps, primary),
        // Outer stepped ziggurat bracket.
        poly_fill(
            &[(0.22 * s, 0.74 * s), (0.22 * s, 0.22 * s), (0.74 * s, 0.22 * s), (0.74 * s, 0.31 * s), (0.31 * s, 0.31 * s), (0.31 * s, 0.74 * s)],
            primary,
        ),
        // Inner keystone square at the elbow.
        rect_fill(0.64 * s, 0.64 * s, 0.78 * s, 0.78 * s, primary),
    ];
    // 3 geometric sunburst rays radiating from the elbow into the corner pocket.
    for ray in [
        [(0.66 * s, 0.66 * s), (0.35 * s, 0.62 * s), (0.35 * s, 0.50 * s)],
        [(0.66 * s, 0.66 * s), (0.37 * s, 0.45 * s), (0.45 * s, 0.37 * s)],
        [(0.66 * s, 0.66 * s), (0.50 * s, 0.35 * s), (0.62 * s, 0.35 * s)],
    ] {
        out.push(poly_fill(&ray, accent));
    }
    out
}

fn art_deco_edge(len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let cx = len * 0.5;
    let cy = s * 0.5;
    let dx = (len * 0.17).min(s * 0.32);
    let dy = s * 0.24;
    // Outer lozenge with concentric inner diamond cutout (`even_odd`).
    let mut diamond = BezPath::new();
    for (kx, ky) in [(1.0, 1.0), (0.46, 0.46)] {
        diamond.move_to((cx, cy - dy * ky));
        diamond.line_to((cx + dx * kx, cy));
        diamond.line_to((cx, cy + dy * ky));
        diamond.line_to((cx - dx * kx, cy));
        diamond.close_path();
    }
    vec![
        edge_rail(0.06 * s, 0.16 * s, len, s, primary),
        edge_rail(0.84 * s, 0.94 * s, len, s, primary),
        // Middle rail interrupted by vertical stepped ticks flanking the central diamond.
        rect_fill(-eps, 0.46 * s, len * 0.26, 0.54 * s, primary),
        rect_fill(len * 0.74, 0.46 * s, len + eps, 0.54 * s, primary),
        rect_fill(len * 0.22, 0.30 * s, len * 0.28, 0.70 * s, primary),
        rect_fill(len * 0.72, 0.30 * s, len * 0.78, 0.70 * s, primary),
        Node::Path { path: diamond, fill: Some(Paint::Solid(accent)), even_odd: true, stroke: None },
    ]
}

// -------------------------------------------------------------------------------------------------
// 2. Greek Meander
// -------------------------------------------------------------------------------------------------

fn greek_meander_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let key = polyline(&[(0.28 * s, s + eps), (0.28 * s, 0.72 * s), (0.72 * s, 0.72 * s), (0.72 * s, 0.28 * s), (s + eps, 0.28 * s)]);
    // Outer-corner interlocking square pocket.
    let pocket = polyline(&[(0.50 * s, 0.28 * s), (0.28 * s, 0.28 * s), (0.28 * s, 0.50 * s), (0.50 * s, 0.50 * s)]);
    vec![
        corner_l_rail(0.06 * s, 0.15 * s, s, primary),
        corner_l_rail(0.85 * s, 0.94 * s, s, primary),
        stroke_node(key, primary, 0.095 * s, false),
        stroke_node(pocket, accent, 0.085 * s, false),
    ]
}

fn greek_meander_edge(len: f64, s: f64, primary: Rgba, _accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let fret = polyline(&[
        (-eps, 0.28 * s),
        (0.62 * len, 0.28 * s),
        (0.62 * len, 0.51 * s),
        (0.24 * len, 0.51 * s),
        (0.24 * len, 0.72 * s),
        (0.84 * len, 0.72 * s),
        (0.84 * len, 0.28 * s),
        (len + eps, 0.28 * s),
    ]);
    vec![edge_rail(0.06 * s, 0.15 * s, len, s, primary), edge_rail(0.85 * s, 0.94 * s, len, s, primary), stroke_node(fret, primary, 0.095 * s, false)]
}

// -------------------------------------------------------------------------------------------------
// 3. Celtic Interlace
// -------------------------------------------------------------------------------------------------

fn cubic_path(c: CubicBez) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(c.p0);
    p.curve_to(c.p1, c.p2, c.p3);
    p
}

fn celtic_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let w = 0.11 * s;
    // Inner strand connects (0.31s, s) to (s, 0.31s); outer loop connects (0.69s, s) around (0.22s, 0.22s) to (s, 0.69s).
    let inner = CubicBez::new((0.31 * s, s + eps), (0.31 * s, 0.55 * s), (0.55 * s, 0.31 * s), (s + eps, 0.31 * s));
    let loop_a = CubicBez::new((0.69 * s, s + eps), (0.50 * s, 0.66 * s), (0.19 * s, 0.48 * s), (0.25 * s, 0.25 * s));
    let loop_b = CubicBez::new((0.25 * s, 0.25 * s), (0.48 * s, 0.19 * s), (0.66 * s, 0.50 * s), (s + eps, 0.69 * s));

    // Weave: loop_a passes OVER inner (gap on inner at t in 0.20..0.46), then loop_b passes UNDER inner.
    let inner_1 = inner.subsegment(0.0..0.19);
    let inner_2 = inner.subsegment(0.47..1.0);
    let loop_b_1 = loop_b.subsegment(0.0..0.42);
    let loop_b_2 = loop_b.subsegment(0.72..1.0);

    vec![
        corner_l_rail(0.06 * s, 0.13 * s, s, primary),
        corner_l_rail(0.87 * s, 0.94 * s, s, primary),
        stroke_node(cubic_path(inner_1), primary, w, true),
        stroke_node(cubic_path(inner_2), primary, w, true),
        stroke_node(cubic_path(loop_a), accent, w, true),
        stroke_node(cubic_path(loop_b_1), accent, w, true),
        stroke_node(cubic_path(loop_b_2), accent, w, true),
    ]
}

fn celtic_edge(len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let w = 0.11 * s;
    let (hi, lo) = (0.31 * s, 0.69 * s);
    let mid = 0.5 * len;
    // Strand A: hi -> lo -> hi. Strand B: lo -> hi -> lo.
    let a1 = CubicBez::new((-eps, hi), (0.22 * len, hi), (0.28 * len, lo), (mid, lo));
    let a2 = CubicBez::new((mid, lo), (0.72 * len, lo), (0.78 * len, hi), (len + eps, hi));
    let b1 = CubicBez::new((-eps, lo), (0.22 * len, lo), (0.28 * len, hi), (mid, hi));
    let b2 = CubicBez::new((mid, hi), (0.72 * len, hi), (0.78 * len, lo), (len + eps, lo));

    // Over/under weave: a1 OVER b1, then b2 OVER a2.
    vec![
        edge_rail(0.06 * s, 0.13 * s, len, s, primary),
        edge_rail(0.87 * s, 0.94 * s, len, s, primary),
        stroke_node(cubic_path(b1.subsegment(0.0..0.32)), accent, w, true),
        stroke_node(cubic_path(b1.subsegment(0.68..1.0)), accent, w, true),
        stroke_node(cubic_path(a1), primary, w, true),
        stroke_node(cubic_path(a2.subsegment(0.0..0.32)), primary, w, true),
        stroke_node(cubic_path(a2.subsegment(0.68..1.0)), primary, w, true),
        stroke_node(cubic_path(b2), accent, w, true),
    ]
}

// -------------------------------------------------------------------------------------------------
// 4. Laurel
// -------------------------------------------------------------------------------------------------

fn laurel_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let mut stem = BezPath::new();
    stem.move_to((0.50 * s, s + eps));
    stem.quad_to((0.50 * s, 0.50 * s), (s + eps, 0.50 * s));

    let (cx, cy) = (0.44 * s, 0.44 * s);
    let mut out = vec![stroke_node(stem, primary, 0.07 * s, false)];
    // 4-petal botanical corner rosette.
    for angle in [-3.0 * FRAC_PI_2 / 2.0, -FRAC_PI_2 / 2.0, FRAC_PI_2 / 2.0, 3.0 * FRAC_PI_2 / 2.0] {
        out.push(leaf(cx, cy, angle, 0.36 * s, 0.12 * s, primary));
    }
    out.push(disc(cx, cy, 0.10 * s, accent));
    out
}

fn laurel_edge(len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let stem = polyline(&[(-eps, 0.50 * s), (len + eps, 0.50 * s)]);
    let leaf_len = (len * 0.36).min(s * 0.46);
    let leaf_w = 0.12 * s;
    let mut out = vec![stroke_node(stem, primary, 0.07 * s, false)];
    for at in [0.18 * len, 0.64 * len] {
        out.push(leaf(at, 0.50 * s, -0.72, leaf_len, leaf_w, primary));
        out.push(leaf(at, 0.50 * s, 0.72, leaf_len, leaf_w, primary));
    }
    for at in [0.12 * len, 0.60 * len] {
        out.push(disc(at, 0.24 * s, 0.065 * s, accent));
        out.push(disc(at, 0.76 * s, 0.065 * s, accent));
    }
    out
}

// -------------------------------------------------------------------------------------------------
// 5. Scallop Lace
// -------------------------------------------------------------------------------------------------

fn scallop_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    // Symmetric cubic sweeping from (0.68s, s) around outer corner to (s, 0.68s).
    let mut outer = BezPath::new();
    outer.move_to((0.68 * s, s));
    outer.curve_to((0.02 * s, 0.48 * s), (0.48 * s, 0.02 * s), (s, 0.68 * s));

    let mut out = vec![
        corner_l_rail(0.84 * s, 0.94 * s, s, primary),
        stroke_node(outer, primary, 0.09 * s, true),
        disc(0.68 * s, s, 0.055 * s, primary),
        disc(s, 0.68 * s, 0.055 * s, primary),
    ];
    for target in [(0.34 * s, 0.58 * s), (0.31 * s, 0.31 * s), (0.58 * s, 0.34 * s)] {
        out.push(stroke_node(polyline(&[(0.66 * s, 0.66 * s), target]), primary, 0.048 * s, true));
    }
    out.push(disc(0.64 * s, 0.64 * s, 0.095 * s, accent));
    out
}

fn scallop_edge(len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let mut outer = BezPath::new();
    outer.move_to((0.0, 0.68 * s));
    outer.curve_to((0.18 * len, 0.02 * s), (0.82 * len, 0.02 * s), (len, 0.68 * s));

    let mut inner = BezPath::new();
    inner.move_to((0.12 * len, 0.70 * s));
    inner.curve_to((0.28 * len, 0.26 * s), (0.72 * len, 0.26 * s), (0.88 * len, 0.70 * s));

    vec![
        edge_rail(0.84 * s, 0.94 * s, len, s, primary),
        stroke_node(outer, primary, 0.09 * s, true),
        stroke_node(inner, primary, 0.045 * s, true),
        disc(0.0, 0.68 * s, 0.055 * s, primary),
        disc(len, 0.68 * s, 0.055 * s, primary),
        disc(0.5 * len, 0.55 * s, 0.085 * s, accent),
    ]
}

// -------------------------------------------------------------------------------------------------
// 6. Diamond Lattice
// -------------------------------------------------------------------------------------------------

fn diamond_lattice_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let outer_frame = polyline(&[(0.20 * s, s + eps), (0.20 * s, 0.20 * s), (s + eps, 0.20 * s)]);
    let inner_frame = polyline(&[(0.80 * s, s + eps), (0.80 * s, 0.80 * s), (s + eps, 0.80 * s)]);
    let mut diamond = polyline(&[(0.50 * s, 0.24 * s), (0.76 * s, 0.50 * s), (0.50 * s, 0.76 * s), (0.24 * s, 0.50 * s)]);
    diamond.close_path();

    vec![
        corner_l_rail(0.06 * s, 0.14 * s, s, primary),
        corner_l_rail(0.86 * s, 0.94 * s, s, primary),
        stroke_node(outer_frame, primary, 0.08 * s, false),
        stroke_node(inner_frame, primary, 0.08 * s, false),
        stroke_node(diamond, primary, 0.065 * s, false),
        poly_fill(&[(0.50 * s, 0.36 * s), (0.64 * s, 0.50 * s), (0.50 * s, 0.64 * s), (0.36 * s, 0.50 * s)], accent),
    ]
}

fn diamond_lattice_edge(len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let cx = 0.5 * len;
    let cy = 0.5 * s;
    let gx = (0.14 * len).min(0.20 * s);
    let gy = 0.16 * s;
    vec![
        edge_rail(0.06 * s, 0.14 * s, len, s, primary),
        edge_rail(0.86 * s, 0.94 * s, len, s, primary),
        stroke_node(polyline(&[(-eps, 0.20 * s), (len + eps, 0.80 * s)]), primary, 0.08 * s, false),
        stroke_node(polyline(&[(-eps, 0.80 * s), (len + eps, 0.20 * s)]), primary, 0.08 * s, false),
        poly_fill(&[(cx, cy - gy), (cx + gx, cy), (cx, cy + gy), (cx - gx, cy)], accent),
    ]
}

// -------------------------------------------------------------------------------------------------
// 7. Dotted Filigree
// -------------------------------------------------------------------------------------------------

fn dotted_filigree_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let w = 0.065 * s;
    let mut main_scroll = BezPath::new();
    main_scroll.move_to((0.50 * s, s + eps));
    main_scroll.curve_to((0.46 * s, 0.62 * s), (0.62 * s, 0.46 * s), (s + eps, 0.50 * s));

    // Symmetrical corner volutes curling inward from the main scroll.
    let mut curl_a = BezPath::new();
    curl_a.move_to((0.52 * s, 0.64 * s));
    curl_a.curve_to((0.28 * s, 0.68 * s), (0.22 * s, 0.44 * s), (0.36 * s, 0.44 * s));
    let mut curl_b = BezPath::new();
    curl_b.move_to((0.64 * s, 0.52 * s));
    curl_b.curve_to((0.68 * s, 0.28 * s), (0.44 * s, 0.22 * s), (0.44 * s, 0.36 * s));

    vec![
        corner_l_rail(0.06 * s, 0.11 * s, s, primary),
        corner_l_rail(0.89 * s, 0.94 * s, s, primary),
        stroke_node(main_scroll, primary, w, true),
        stroke_node(curl_a, primary, w * 0.85, true),
        stroke_node(curl_b, primary, w * 0.85, true),
        disc(0.23 * s, 0.23 * s, 0.075 * s, accent),
        disc(0.20 * s, 0.38 * s, 0.048 * s, accent),
        disc(0.38 * s, 0.20 * s, 0.048 * s, accent),
        disc(0.68 * s, 0.68 * s, 0.052 * s, accent),
    ]
}

fn dotted_filigree_edge(len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    let eps = s * 0.004;
    let w = 0.065 * s;
    let mut wave = BezPath::new();
    wave.move_to((-eps, 0.50 * s));
    wave.curve_to((0.12 * len, 0.24 * s), (0.38 * len, 0.24 * s), (0.50 * len, 0.50 * s));
    wave.curve_to((0.62 * len, 0.76 * s), (0.88 * len, 0.76 * s), (len + eps, 0.50 * s));

    let mut curl_top = BezPath::new();
    curl_top.move_to((0.25 * len, 0.29 * s));
    curl_top.curve_to((0.36 * len, 0.29 * s), (0.38 * len, 0.44 * s), (0.28 * len, 0.44 * s));

    let mut curl_bot = BezPath::new();
    curl_bot.move_to((0.75 * len, 0.71 * s));
    curl_bot.curve_to((0.64 * len, 0.71 * s), (0.62 * len, 0.56 * s), (0.72 * len, 0.56 * s));

    vec![
        edge_rail(0.06 * s, 0.11 * s, len, s, primary),
        edge_rail(0.89 * s, 0.94 * s, len, s, primary),
        stroke_node(wave, primary, w, true),
        stroke_node(curl_top, primary, w * 0.82, true),
        stroke_node(curl_bot, primary, w * 0.82, true),
        disc(0.25 * len, 0.73 * s, 0.065 * s, accent),
        disc(0.11 * len, 0.75 * s, 0.04 * s, accent),
        disc(0.39 * len, 0.75 * s, 0.04 * s, accent),
        disc(0.75 * len, 0.27 * s, 0.065 * s, accent),
        disc(0.61 * len, 0.25 * s, 0.04 * s, accent),
        disc(0.89 * len, 0.25 * s, 0.04 * s, accent),
    ]
}

// -------------------------------------------------------------------------------------------------
// 8. Stitched Ribbon
// -------------------------------------------------------------------------------------------------

fn stitched_ribbon_corner(s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    vec![
        corner_l_rail(0.06 * s, 0.18 * s, s, primary),
        corner_l_rail(0.24 * s, 0.28 * s, s, primary),
        corner_l_rail(0.72 * s, 0.76 * s, s, primary),
        corner_l_rail(0.82 * s, 0.94 * s, s, primary),
        // Miter crease lines at the outer & inner fold.
        stroke_node(polyline(&[(0.18 * s, 0.18 * s), (0.28 * s, 0.28 * s)]), primary, 0.045 * s, false),
        stroke_node(polyline(&[(0.72 * s, 0.72 * s), (0.82 * s, 0.82 * s)]), primary, 0.045 * s, false),
        // Cross-stitch corner motif.
        stroke_node(polyline(&[(0.38 * s, 0.38 * s), (0.62 * s, 0.62 * s)]), accent, 0.105 * s, true),
        stroke_node(polyline(&[(0.62 * s, 0.38 * s), (0.38 * s, 0.62 * s)]), accent, 0.105 * s, true),
    ]
}

fn stitched_ribbon_edge(len: f64, s: f64, primary: Rgba, accent: Rgba) -> Vec<Node> {
    vec![
        edge_rail(0.06 * s, 0.18 * s, len, s, primary),
        edge_rail(0.24 * s, 0.28 * s, len, s, primary),
        edge_rail(0.72 * s, 0.76 * s, len, s, primary),
        edge_rail(0.82 * s, 0.94 * s, len, s, primary),
        stroke_node(polyline(&[(0.12 * len, 0.50 * s), (0.38 * len, 0.50 * s)]), accent, 0.11 * s, true),
        stroke_node(polyline(&[(0.62 * len, 0.50 * s), (0.88 * len, 0.50 * s)]), accent, 0.11 * s, true),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;
    use crate::model::{PubObject, Publication, TemplateKind};
    use crate::raster;
    use crate::render::{RenderOptions, Renderer};

    const NAVY: Rgba = [20, 50, 110, 255];
    const GOLD: Rgba = [190, 140, 30, 255];
    const WHITE: Rgba = [255, 255, 255, 255];

    fn doc_with(objects: Vec<PubObject>) -> Publication {
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        d.pages[0].objects = objects;
        for (i, o) in d.pages[0].objects.iter_mut().enumerate() {
            o.id = 100 + i as u64;
        }
        d
    }

    fn framed_box(rect: [f32; 4], shape: &str, size: f32, second: Option<Rgba>) -> PubObject {
        let mut o = blocks::rectangle(rect, [0; 4], [0; 4], 0.0);
        o.props.border_art = Some(BorderArt { shape: shape.to_owned(), size, color: NAVY, second, pictures: None });
        o
    }

    fn nodes_bounds(nodes: &[Node]) -> Option<Rect> {
        let mut out: Option<Rect> = None;
        for n in nodes {
            if let Node::Path { path, stroke, .. } = n {
                let pad = f64::from(stroke.as_ref().map_or(0.0, |s| s.width)) * 0.5;
                let b = path.bounding_box().inflate(pad, pad);
                out = Some(out.map_or(b, |r| r.union(b)));
            }
        }
        out
    }

    /// True if any path segment or endpoint crosses/touches the line `x = target` within `y ∈ [y0, y1]`.
    fn crosses_vertical_seam(nodes: &[Node], target: f64, y0: f64, y1: f64) -> bool {
        let tol = 0.25;
        nodes.iter().any(|n| {
            let Node::Path { path, stroke, .. } = n else { return false };
            let pad = f64::from(stroke.as_ref().map_or(0.0, |s| s.width)) * 0.5;
            let b = path.bounding_box().inflate(pad, pad);
            b.x0 <= target + tol && b.x1 >= target - tol && b.y1 >= y0 && b.y0 <= y1
        })
    }

    /// True if any path segment or endpoint crosses/touches the line `y = target` within `x ∈ [x0, x1]`.
    fn crosses_horizontal_seam(nodes: &[Node], target: f64, x0: f64, x1: f64) -> bool {
        let tol = 0.25;
        nodes.iter().any(|n| {
            let Node::Path { path, stroke, .. } = n else { return false };
            let pad = f64::from(stroke.as_ref().map_or(0.0, |s| s.width)) * 0.5;
            let b = path.bounding_box().inflate(pad, pad);
            b.y0 <= target + tol && b.y1 >= target - tol && b.x1 >= x0 && b.x0 <= x1
        })
    }

    #[test]
    fn designs_match_border_art_gallery_list() {
        for (name, id) in BorderArt::DESIGNS {
            assert!(Design::from_id(id).is_some(), "{id} missing from borders::Design::from_id");
            assert!(BorderArt::GALLERY.contains(&(name, id)), "{name} ({id}) missing from GALLERY");
            assert!(BorderArt::is_design(id), "{id} not marked as design");
        }
    }

    #[test]
    fn every_new_border_design_joins_corners_and_edges_cleanly() {
        let (w, h, size) = (240.0_f32, 160.0_f32, 16.0_f32);
        let s = f64::from(size);
        let (w64, h64) = (f64::from(w), f64::from(h));

        for (name, id) in BorderArt::DESIGNS {
            let b = BorderArt { shape: id.to_owned(), size, color: NAVY, second: Some(GOLD), pictures: None };
            let mut nodes = Vec::new();
            assert!(draw(&b, w, h, &mut nodes), "{name}");
            assert!(!nodes.is_empty(), "{name} emitted no nodes");

            let bounds = nodes_bounds(&nodes).expect("bounds");
            assert!(
                bounds.x0 >= -0.6 && bounds.y0 >= -0.6 && bounds.x1 <= w64 + 0.6 && bounds.y1 <= h64 + 0.6,
                "{name} overshot box [0..{w}, 0..{h}]: {bounds:?}"
            );

            // Split into corner nodes (first 4 corner transforms) vs edge nodes to verify both sides meet every seam.
            let corner_count = Design::from_id(id).unwrap().corner(s, NAVY, GOLD).len() * 4;
            let (corners, edges) = nodes.split_at(corner_count);
            assert!(!edges.is_empty(), "{name} had no edge nodes");

            // Top-left & top-right corner-to-edge seams at x = s and x = w - s, y in [0..s].
            for seam_x in [s, w64 - s] {
                assert!(crosses_vertical_seam(corners, seam_x, 0.0, s), "{name} top corner misses seam x={seam_x}");
                assert!(crosses_vertical_seam(edges, seam_x, 0.0, s), "{name} top edge misses seam x={seam_x}");
                assert!(crosses_vertical_seam(corners, seam_x, h64 - s, h64), "{name} bottom corner misses seam x={seam_x}");
                assert!(crosses_vertical_seam(edges, seam_x, h64 - s, h64), "{name} bottom edge misses seam x={seam_x}");
            }
            // Left & right corner-to-edge seams at y = s and y = h - s.
            for seam_y in [s, h64 - s] {
                assert!(crosses_horizontal_seam(corners, seam_y, 0.0, s), "{name} left corner misses seam y={seam_y}");
                assert!(crosses_horizontal_seam(edges, seam_y, 0.0, s), "{name} left edge misses seam y={seam_y}");
                assert!(crosses_horizontal_seam(corners, seam_y, w64 - s, w64), "{name} right corner misses seam y={seam_y}");
                assert!(crosses_horizontal_seam(edges, seam_y, w64 - s, w64), "{name} right edge misses seam y={seam_y}");
            }
        }
    }

    #[test]
    fn every_new_border_design_scales_across_small_wide_and_tall_rectangles() {
        let cases = [
            ("tiny", [10.0, 10.0, 18.0, 18.0], 12.0),
            ("exact_2x", [10.0, 10.0, 24.0, 24.0], 12.0),
            ("thumbnail", [10.0, 10.0, 44.0, 34.0], 10.5),
            ("wide", [10.0, 10.0, 400.0, 38.0], 14.0),
            ("tall", [10.0, 10.0, 38.0, 400.0], 14.0),
            ("large", [20.0, 20.0, 360.0, 260.0], 20.0),
        ];

        for (name, id) in BorderArt::DESIGNS {
            for (kind, rect, size) in cases {
                let obj = framed_box(rect, id, size, None);
                let doc = doc_with(vec![obj]);
                let scene = Renderer::new(&doc, RenderOptions::default()).page(0);
                assert!(!scene.nodes.is_empty(), "{name} ({kind}) produced empty scene");

                let img = raster::to_image(&scene, 72.0, Some(WHITE)).expect("rasterizes");
                let ink = img.pixels().filter(|p| p.0 != WHITE).count();
                assert!(ink > 20, "{name} ({kind}) rendered too little ink ({ink} px)");

                // When the rectangle has a real hollow interior, verify the middle stays clean.
                let s = size.min(rect[2] * 0.5).min(rect[3] * 0.5);
                if rect[2] > 2.0 * s + 8.0 && rect[3] > 2.0 * s + 8.0 {
                    let cx = (rect[0] + rect[2] * 0.5) as u32;
                    let cy = (rect[1] + rect[3] * 0.5) as u32;
                    assert_eq!(img.get_pixel(cx, cy).0, WHITE, "{name} ({kind}) spilled into interior");
                }
            }
        }
    }

    #[test]
    fn every_new_border_design_renders_distinctly_on_canvas() {
        let mut images = Vec::new();
        for (name, id) in BorderArt::DESIGNS {
            let obj = framed_box([20.0, 20.0, 140.0, 100.0], id, 16.0, Some(GOLD));
            let doc = doc_with(vec![obj]);
            let scene = Renderer::new(&doc, RenderOptions::default()).page(0);
            let img = raster::to_image(&scene, 72.0, Some(WHITE)).expect("rasterizes");
            assert!(img.pixels().any(|p| p.0 != WHITE), "{name} drew nothing");
            // Check all 4 corner regions contain ink.
            for (rx, ry) in [(22..38, 22..38), (142..158, 22..38), (22..38, 102..118), (142..158, 102..118)] {
                let corner_ink = ry.clone().flat_map(|y| rx.clone().map(move |x| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0 != WHITE).count();
                assert!(corner_ink > 10, "{name} missing ink in corner {rx:?}x{ry:?}");
            }
            images.push((name, img));
        }

        // Verify all 8 designs look visually distinct from each other.
        for i in 0..images.len() {
            for j in (i + 1)..images.len() {
                let diff = images[i].1.pixels().zip(images[j].1.pixels()).filter(|(a, b)| a.0 != b.0).count();
                assert!(diff > 100, "{} and {} rendered nearly identically ({diff} px diff)", images[i].0, images[j].0);
            }
        }
    }
}
