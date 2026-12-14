//! Looks made from other looks: lines of several strokes, shadows, reflections, bevels, bodies in
//! space and borders of pictures.

use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use image::RgbaImage;
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _, Vec2};

use crate::layout::GlyphRun;
use crate::model::*;
use crate::scene::{Group, Node, Paint, Picture, Scene, Stroke, rect_path, run_outline};
use crate::{distance, drawing, picture, raster};

type Figure = (Vec<Point>, bool);

/// The figures of `path` as straight lines, and whether each is closed.
fn figures(path: &BezPath, tolerance: f64) -> Vec<Figure> {
    let mut out: Vec<Figure> = Vec::new();
    kurbo::flatten(path, tolerance, |el| match el {
        PathEl::MoveTo(p) => out.push((vec![p], false)),
        PathEl::LineTo(p) => {
            if let Some((pts, _)) = out.last_mut()
                && pts.last().is_none_or(|q| q.distance(p) > 1e-6)
            {
                pts.push(p);
            }
        }
        PathEl::ClosePath => {
            if let Some((pts, closed)) = out.last_mut() {
                *closed = true;
                if pts.len() > 1 && pts[0].distance(pts[pts.len() - 1]) < 1e-6 {
                    pts.pop();
                }
            }
        }
        _ => {}
    });
    out.retain(|(p, _)| p.len() > 1);
    out
}

/// Twice the area of a closed figure: above nothing when it runs clockwise on the page.
fn turning(pts: &[Point]) -> f64 {
    pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum()
}

/// `path` moved outwards by `by`: away from a closed figure's inside, to the left of an open one.
pub(super) fn offset(path: &BezPath, by: f64) -> BezPath {
    let mut out = BezPath::new();
    for (pts, closed) in figures(path, 0.05) {
        let n = pts.len();
        let by = if closed && turning(&pts) < 0.0 { -by } else { by };
        let normal = |i: usize| {
            let d = pts[(i + 1) % n] - pts[i % n];
            let len = d.hypot().max(1e-9);
            Vec2::new(d.y / len, -d.x / len)
        };
        for (i, point) in pts.iter().enumerate() {
            let (a, b) = match (closed, i) {
                (true, _) => (normal((i + n - 1) % n), normal(i)),
                (_, 0) => (normal(0), normal(0)),
                _ if i + 1 == n => (normal(i - 1), normal(i - 1)),
                _ => (normal(i - 1), normal(i)),
            };
            let flat = 1.0 + a.dot(b);
            // A corner too sharp to reach is cut off.
            let m = if flat < 0.12 { b } else { (a + b) / flat };
            let p = *point + m * by;
            if i == 0 { out.move_to(p) } else { out.line_to(p) }
        }
        if closed {
            out.close_path();
        }
    }
    out
}

/// The strokes of an outline `s` wide with the looks of `line`.
pub(super) fn stroke_nodes(path: BezPath, s: Stroke, line: LineLook, out: &mut Vec<Node>) {
    let s = Stroke { cap: if s.cap == LineCap::Flat { line.cap } else { s.cap }, join: line.join, ..s };
    if line.compound == Compound::Single {
        out.push(Node::Path { path, fill: None, even_odd: false, stroke: Some(s) });
        return;
    }
    for (middle, share) in line.compound.bands() {
        let path = if *middle == 0.0 { path.clone() } else { offset(&path, f64::from(middle * s.width)) };
        out.push(Node::Path { path, fill: None, even_odd: false, stroke: Some(Stroke { width: s.width * share, ..s.clone() }) });
    }
}

/// What `nodes` cover, as one path.
pub(super) fn silhouette(nodes: &[Node]) -> BezPath {
    fn walk(nodes: &[Node], m: Affine, lines: bool, out: &mut BezPath) {
        for n in nodes {
            match n {
                Node::Path { path, fill, .. } if lines || fill.is_some() => out.extend((m * path.clone()).iter()),
                Node::Glyphs(r) => out.extend((m * run_outline(r)).iter()),
                Node::Image { rect, .. } => out.extend((m * rect.to_path(0.1)).iter()),
                Node::Group(g) if g.tint.is_none() => match &g.clip {
                    Some(c) => out.extend((m * g.transform * c.clone()).iter()),
                    None => walk(&g.nodes, m * g.transform, lines, out),
                },
                _ => {}
            }
        }
    }
    let mut out = BezPath::new();
    walk(nodes, Affine::IDENTITY, false, &mut out);
    if out.elements().is_empty() {
        walk(nodes, Affine::IDENTITY, true, &mut out);
    }
    out
}

/// The colour most of `nodes` has: that of the first filled part.
fn main_color(nodes: &[Node]) -> Option<Rgba> {
    nodes.iter().find_map(|n| match n {
        Node::Path { fill: Some(p), .. } => match p {
            Paint::Solid(c) => Some(*c),
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => stops.last().map(|s| s.color),
            Paint::Pattern { fore, .. } => Some(*fore),
        },
        Node::Image { picture, .. } => {
            let (w, h) = picture.pixels.dimensions();
            (w > 0 && h > 0).then(|| picture.pixels.get_pixel(w / 2, h / 2).0)
        }
        Node::Glyphs(r) => Some(r.color),
        Node::Group(g) if g.tint.is_none() => main_color(&g.nodes),
        _ => None,
    })
}

/// How light most of `nodes` is, up to 1.
pub(super) fn lightness(nodes: &[Node]) -> f32 {
    main_color(nodes).map_or(1.0, |[r, g, b, _]| (f32::from(r) * 0.3 + f32::from(g) * 0.59 + f32::from(b) * 0.11) / 255.0)
}

fn finite(v: f32, most: f32) -> f64 {
    if v.is_finite() { f64::from(v.clamp(-most, most)) } else { 0.0 }
}

/// The shadow `art`, which is `w` by `h` and lies where `place` puts it, throws.
pub(super) fn shadow(s: &Shadow, art: &[Node], [w, h]: [f32; 2], place: Affine, opacity: f32) -> Vec<Node> {
    // It falls the same way however the object is turned.
    let moved = |dx: f32, dy: f32| Affine::translate((finite(dx, 2000.0), finite(dy, 2000.0)));
    let shape = s.shape.map_or(Affine::IDENTITY, |k| {
        let at = Vec2::new(f64::from(w) * finite(k.from[0], 10.0), f64::from(h) * finite(k.from[1], 10.0));
        let lean = Affine::new([finite(k.scale[0], 20.0), 0.0, finite(k.lean, 20.0), finite(k.scale[1], 20.0), 0.0, 0.0]);
        Affine::translate(at) * lean * Affine::translate(-at)
    });
    let one = |color: Rgba, dx: f32, dy: f32| {
        Node::Group(Group {
            tint: Some(color),
            blur: s.blur.clamp(0.0, 100.0),
            transform: moved(dx, dy) * place * shape,
            opacity,
            ..Group::of(art.to_vec())
        })
    };
    let second = s.second.filter(|s| s.0[3] > 0).map(|(c, [dx, dy])| one(c, dx, dy));
    second.into_iter().chain((s.color[3] > 0).then(|| one(s.color, s.dx, s.dy))).collect()
}

/// The shadow the edge of `shape` throws into it.
pub(super) fn inner_shadow(s: &Shadow, shape: &BezPath) -> Node {
    let b = shape.bounding_box();
    let pad = b.width().max(b.height()) + 300.0;
    let mut around = b.inflate(pad, pad).to_path(0.1);
    around.extend(shape.iter());
    let hole = Node::Path { path: around, fill: Some(Paint::Solid([0, 0, 0, 255])), even_odd: true, stroke: None };
    let soft = Group {
        tint: Some(s.color),
        blur: s.blur.clamp(0.0, 100.0),
        transform: Affine::translate((finite(s.dx, 2000.0), finite(s.dy, 2000.0))),
        ..Group::of(vec![hole])
    };
    Node::Group(Group { clip: Some(shape.clone()), ..Group::of(vec![Node::Group(soft)]) })
}

/// The mirror image of `art` under the line `floor`, `high` points of which would show the whole.
pub(super) fn reflection(r: &Reflection, art: Vec<Node>, floor: f32, high: f32, place: Affine, opacity: f32) -> Node {
    let gone = floor - high * r.size.clamp(0.02, 1.0);
    let mirror = Affine::translate((0.0, 2.0 * f64::from(floor) + finite(r.distance, 2000.0))) * Affine::scale_non_uniform(1.0, -1.0);
    Node::Group(Group {
        transform: place * mirror,
        opacity,
        blur: r.blur.clamp(0.0, 100.0),
        fade: Some(([0.0, floor], [0.0, gone])),
        ..Group::of(art)
    })
}

/// A halo `reach` of whose size is solid and the rest of it soft.
pub(super) fn glow(g: &Glow, reach: f32, art: &[Node], place: Affine, opacity: f32) -> Node {
    let size = g.radius.min(200.0);
    Node::Group(Group { tint: Some(g.color), grow: size * reach, blur: size * reach, transform: place, opacity, ..Group::of(art.to_vec()) })
}

// ---------------------------------------------------------------------------------------------
// Bevels
// ---------------------------------------------------------------------------------------------

type Kept = Vec<(u64, Arc<RgbaImage>)>;

/// Light and shade over the edges of `shape`, as a picture that lies on it. What is dark, as `light`
/// tells, shines less.
pub(super) fn bevel(b: &Bevel, shape: &BezPath, light: f32) -> Option<Node> {
    const KEPT: usize = 48;
    static CACHE: OnceLock<Mutex<Kept>> = OnceLock::new();
    let width = b.width.clamp(0.0, 500.0);
    if width.is_nan() || width < 0.05 || !b.height.is_finite() || shape.elements().is_empty() {
        return None;
    }
    let bounds = shape.bounding_box().inflate(1.0, 1.0);
    if !bounds.is_finite() || bounds.width() > 1.0e4 || bounds.height() > 1.0e4 {
        return None;
    }
    let scale = (1600.0 / bounds.width().max(bounds.height()) as f32).min(4.0);
    let mut key = std::hash::DefaultHasher::new();
    format!("{shape:?}").hash(&mut key);
    (b.kind, b.width.to_bits(), b.height.to_bits(), light.to_bits()).hash(&mut key);
    let key = key.finish();
    let cache = CACHE.get_or_init(Mutex::default);
    let found = cache.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|c| c.0 == key).map(|c| c.1.clone());
    let pixels = match found {
        Some(p) => p,
        None => {
            let p = Arc::new(shaded(b, width, shape, bounds, scale, light)?);
            let mut kept = cache.lock().unwrap_or_else(PoisonError::into_inner);
            if kept.len() >= KEPT {
                kept.remove(0);
            }
            kept.push((key, p.clone()));
            p
        }
    };
    Some(Node::Image { picture: Picture { pixels, source: None }, rect: bounds })
}

fn shaded(b: &Bevel, width: f32, shape: &BezPath, bounds: Rect, scale: f32, light: f32) -> Option<RgbaImage> {
    let ink = Node::Path { path: shape.clone(), fill: Some(Paint::Solid([0, 0, 0, 255])), even_odd: false, stroke: None };
    let region = [bounds.x0 as f32, bounds.y0 as f32, bounds.width() as f32, bounds.height() as f32];
    let map = raster::render(&Scene { size: [0.0; 2], nodes: vec![ink] }, &raster::Target { region, scale, paper: None, clip_to_page: false })?;
    let (w, h) = (map.width() as usize, map.height() as usize);
    let cover: Vec<u8> = map.pixels().iter().map(|p| p.alpha()).collect();
    let inside: Vec<bool> = cover.iter().map(|a| *a > 127).collect();
    let edge = distance::to_edge(&inside, w, h);
    // From the top left, and from above.
    let from = [-0.42_f32, -0.58, 0.7];
    let shine = light.clamp(0.0, 1.0);
    let steep = b.height / width;
    let mut out = RgbaImage::new(w as u32, h as u32);
    for (i, p) in out.pixels_mut().enumerate() {
        if cover[i] == 0 {
            continue;
        }
        let [dx, dy] = edge[i];
        let far = dx.hypot(dy);
        let t = far / scale / width;
        if t >= 1.0 {
            continue;
        }
        let rise = b.kind.slope(t) * steep;
        let (nx, ny) = if far > 0.0 { (dx / far * rise, dy / far * rise) } else { (0.0, 0.0) };
        let len = (nx * nx + ny * ny + 1.0).sqrt();
        let lit = (nx * from[0] + ny * from[1] + from[2]) / len / from[2] - 1.0;
        let k = if lit > 0.0 { (lit * 0.8).min(0.6) * shine } else { (-lit * 0.5).min(0.5) };
        let shade = if lit > 0.0 { 255 } else { 0 };
        *p = image::Rgba([shade, shade, shade, (k * f32::from(cover[i])) as u8]);
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------------
// Bodies
// ---------------------------------------------------------------------------------------------

/// Where a point of a turned body lands on the page. `z` is above nothing in front of the page.
fn cast(s: &Solid, c: Point, p: Point, z: f64) -> Point {
    let (about_x, about_y) = (finite(s.turn[0], 360.0).to_radians(), finite(s.turn[1], 360.0).to_radians());
    let d = p - c;
    let (x1, z1) = (d.x * about_y.cos() - z * about_y.sin(), d.x * about_y.sin() + z * about_y.cos());
    let (y2, z2) = (d.y * about_x.cos() - z1 * about_x.sin(), d.y * about_x.sin() + z1 * about_x.cos());
    let v = Vec2::new(finite(s.vanish[0], 1.0e4), finite(s.vanish[1], 1.0e4));
    let flat = Vec2::new(x1, y2);
    let eye = finite(s.eye, 1.0e5);
    c + if eye > 1.0 {
        v + (flat - v) * (eye / (eye - z2).max(eye * 0.05))
    } else if v.hypot() > 0.0 {
        flat - v / v.hypot() * z2 * 0.5
    } else {
        flat
    }
}

fn darker([r, g, b, a]: Rgba, k: f64) -> Rgba {
    let [r, g, b] = [r, g, b].map(|v| (f64::from(v) * k).clamp(0.0, 255.0) as u8);
    [r, g, b, a]
}

/// `art`, whose outline is `shape`, as the front of a body, and what else lies on that front.
pub(super) fn solid(s: &Solid, art: Vec<Node>, words: Vec<Node>, shape: &BezPath, [w, h]: [f32; 2]) -> Vec<Node> {
    let c = Point::new(f64::from(w) / 2.0, f64::from(h) / 2.0);
    let depth = finite(s.depth, 10_000.0).max(0.0);
    // The front, as the matrix that comes nearest to it.
    let (o, x, y) = (cast(s, c, c, 0.0), cast(s, c, c + Vec2::new(1.0, 0.0), 0.0), cast(s, c, c + Vec2::new(0.0, 1.0), 0.0));
    let front = Affine::new([x.x - o.x, x.y - o.y, y.x - o.x, y.y - o.y, o.x, o.y]) * Affine::translate(-c.to_vec2());
    let mut out = Vec::new();
    if depth > 0.01 {
        let color = s.color.or_else(|| main_color(&art)).unwrap_or([150, 150, 150, 255]);
        let mut sides: Vec<(f64, Node)> = Vec::new();
        for (pts, closed) in figures(shape, 0.15) {
            let n = pts.len();
            let way = turning(&pts).signum();
            for i in 0..if closed { n } else { n - 1 } {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                let (ba, bb) = (cast(s, c, a, -depth), cast(s, c, b, -depth));
                let quad = [front * a, front * b, bb, ba];
                // A side that faces away is hidden.
                if turning(&quad) * way >= 0.0 {
                    continue;
                }
                let d = b - a;
                let paint = darker(color, 0.6 + 0.3 * (d.y / d.hypot().max(1e-9)).powi(2));
                let mut p = BezPath::new();
                p.move_to(quad[0]);
                quad[1..].iter().for_each(|q| p.line_to(*q));
                p.close_path();
                // A hair's breadth wider, so no gap shows between neighbours.
                let edge = Stroke { join: LineJoin::Round, ..Stroke::of(paint, 0.3) };
                let reach = ba.midpoint(bb).distance(o);
                sides.push((reach, Node::Path { path: p, fill: Some(Paint::Solid(paint)), even_odd: false, stroke: Some(edge) }));
            }
        }
        // Those that reach furthest lie behind.
        sides.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.extend(sides.into_iter().map(|s| s.1));
    }
    let mut face = art;
    if s.shade > 0.0 {
        let dark = [0, 0, 0, (s.shade.min(1.0) * 255.0) as u8];
        face.push(Node::Path { path: shape.clone(), fill: Some(Paint::Solid(dark)), even_odd: false, stroke: None });
    }
    face.extend(words);
    if s.eye > 1.0 && s.turn != [0.0; 2] {
        // Seen from nearby, its far side is smaller, which no matrix can do.
        bend(face, Affine::IDENTITY, &|p| cast(s, c, p, 0.0), &mut out);
    } else {
        out.push(Node::Group(Group { transform: front, ..Group::of(face) }));
    }
    out
}

/// `p`, which `m` places, with every point where `to` puts it. Straight lines stay straight, and
/// curves become many short ones.
fn moved(p: &BezPath, m: Affine, to: &impl Fn(Point) -> Point) -> BezPath {
    let mut new = BezPath::new();
    kurbo::flatten(m * p.clone(), 0.05, |e| {
        new.push(match e {
            PathEl::MoveTo(p) => PathEl::MoveTo(to(p)),
            PathEl::LineTo(p) => PathEl::LineTo(to(p)),
            e => e,
        });
    });
    new
}

/// `nodes`, which `m` places, with every point where `to` puts it.
fn bend(nodes: Vec<Node>, m: Affine, to: &impl Fn(Point) -> Point, out: &mut Vec<Node>) {
    const PARTS: u32 = 12;
    let outline = |p: &BezPath| moved(p, m, to);
    let pair = |p: (f32, f32)| {
        let q = to(m * Point::new(f64::from(p.0), f64::from(p.1)));
        (q.x as f32, q.y as f32)
    };
    for n in nodes {
        match n {
            Node::Path { path, fill, even_odd, stroke } => {
                let fill = fill.map(|f| match f {
                    Paint::Linear { from, to, stops } => Paint::Linear { from: pair(from), to: pair(to), stops },
                    Paint::Radial { center, radius, stops } => Paint::Radial { center: pair(center), radius, stops },
                    f => f,
                });
                out.push(Node::Path { path: outline(&path), fill, even_odd, stroke });
            }
            Node::Glyphs(r) => {
                out.push(Node::Path { path: outline(&run_outline(&r)), fill: Some(Paint::Solid(r.color)), even_odd: false, stroke: None });
            }
            Node::Image { picture, rect } => {
                // In small parts, each of which a matrix is right for.
                let at = |x: u32, y: u32| {
                    let share = Vec2::new(f64::from(x) / f64::from(PARTS) * rect.width(), f64::from(y) / f64::from(PARTS) * rect.height());
                    let p = rect.origin() + share;
                    (p, to(m * p))
                };
                for (x, y) in (0..PARTS).flat_map(|y| (0..PARTS).map(move |x| (x, y))) {
                    let [(p, a), (right, b), (down, d), (_, e)] = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                    let (wide, high) = ((right.x - p.x).max(1e-6), (down.y - p.y).max(1e-6));
                    let place = Affine::new([(b.x - a.x) / wide, (b.y - a.y) / wide, (d.x - a.x) / high, (d.y - a.y) / high, a.x, a.y])
                        * Affine::translate(-p.to_vec2());
                    let mut part = BezPath::new();
                    part.move_to(a);
                    [b, e, d].into_iter().for_each(|q| part.line_to(q));
                    part.close_path();
                    let image = Node::Image { picture: picture.clone(), rect };
                    let inner = Node::Group(Group { transform: place, ..Group::of(vec![image]) });
                    // A little over its neighbours, so no gap shows.
                    out.push(Node::Group(Group { clip: Some(offset(&part, 0.15)), ..Group::of(vec![inner]) }));
                }
            }
            Node::Group(g) if !g.is_effect() => {
                let mut inner = Vec::new();
                bend(g.nodes, m * g.transform, to, &mut inner);
                let clip = g.clip.map(|c| moved(&c, m * g.transform, to));
                out.push(Node::Group(Group { transform: Affine::IDENTITY, clip, nodes: inner, ..g }));
            }
            Node::Group(g) => {
                // A blurred thing keeps its shape, moved and sized as its middle is.
                let o = to(Point::ORIGIN);
                let (x, y) = (to(Point::new(1.0, 0.0)) - o, to(Point::new(0.0, 1.0)) - o);
                out.push(Node::Group(Group { transform: Affine::new([x.x, x.y, y.x, y.y, o.x, o.y]) * m * g.transform, ..g }));
            }
            Node::Link { rect, target } => out.push(Node::Link { rect: outline(&rect.to_path(0.1)).bounding_box(), target }),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Fills and borders
// ---------------------------------------------------------------------------------------------

/// A gradient in ever larger rectangles about a point, within `clip`.
pub(super) fn rectangular(stops: &[GradientStop], from: [f32; 2], clip: &BezPath, [x, y, w, h]: [f32; 4]) -> Node {
    let at = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
    let (fx, fy) = (x + w * at(from[0]), y + h * at(from[1]));
    let (r, b) = (x + w, y + h);
    let last = stops.last().map_or([0; 4], |s| s.color);
    let mut nodes = vec![Node::fill_rect(x, y, w, h, last)];
    // One wedge to each side the point is away from, a little wider than it has to be.
    let wedges = [
        ((x, fy), [(x, y), (x, b)], fx - x),
        ((r, fy), [(r, y), (r, b)], r - fx),
        ((fx, y), [(x, y), (r, y)], fy - y),
        ((fx, b), [(x, b), (r, b)], b - fy),
    ];
    for (to, ends, far) in wedges {
        if far <= 0.01 {
            continue;
        }
        let d = ((to.0 - fx) / far, (to.1 - fy) / far);
        let wide = |p: (f32, f32), k: f32| (p.0 + d.1.abs() * k, p.1 + d.0.abs() * k);
        let tip = (fx - d.0 * 0.1, fy - d.1 * 0.1);
        let mut p = BezPath::new();
        for (i, q) in [wide(tip, -0.1), wide(ends[0], -0.1), wide(ends[1], 0.1), wide(tip, 0.1)].into_iter().enumerate() {
            let q = (f64::from(q.0), f64::from(q.1));
            if i == 0 { p.move_to(q) } else { p.line_to(q) }
        }
        p.close_path();
        nodes.push(Node::Path { path: p, fill: Some(Paint::Linear { from: (fx, fy), to, stops: stops.to_vec() }), even_odd: false, stroke: None });
    }
    Node::Group(Group { clip: Some(clip.clone()), ..Group::of(nodes) })
}

/// `nodes` in shades of one colour, from the colour itself for black to white.
fn in_shades(nodes: &mut [Node], to: Rgba) {
    let map = |c: &mut Rgba| {
        let light = (0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])) / 255.0;
        let light = ((light - 0.3) / 0.7).clamp(0.0, 1.0);
        for i in 0..3 {
            c[i] = (f32::from(to[i]) + (255.0 - f32::from(to[i])) * light) as u8;
        }
    };
    for n in nodes {
        match n {
            Node::Path { fill, stroke, .. } => {
                match fill {
                    Some(Paint::Solid(c)) => map(c),
                    Some(Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => stops.iter_mut().for_each(|s| map(&mut s.color)),
                    Some(Paint::Pattern { fore, back, .. }) => {
                        map(fore);
                        map(back);
                    }
                    None => {}
                }
                if let Some(s) = stroke {
                    map(&mut s.color);
                }
            }
            Node::Glyphs(r) => map(&mut r.color),
            Node::Group(g) => in_shades(&mut g.nodes, to),
            Node::Image { .. } | Node::Link { .. } => {}
        }
    }
}

/// A border of pictures around a box.
pub(super) fn border_pictures(b: &BorderArt, p: &BorderPictures, w: f32, h: f32, out: &mut Vec<Node>) {
    const MOST: usize = 2000;
    let size = if b.size.is_finite() { b.size.clamp(1.0, 500.0) } else { 12.0 }.min(w / 2.0).min(h / 2.0);
    if size < 0.5 {
        return;
    }
    let edit = PictureEdit { recolor: if p.tinted { Recolor::Tint(b.color) } else { Recolor::None }, ..PictureEdit::default() };
    let mut put = |place: usize, r: [f32; 4]| {
        let Some(image) = p.images.get(p.places[place]) else { return };
        let rect = Rect::new(f64::from(r[0]), f64::from(r[1]), f64::from(r[0] + r[2]), f64::from(r[1] + r[3]));
        if let Some(d) = drawing::load(image) {
            let mut one = [d.place(rect, [0.0; 4])];
            if p.tinted {
                in_shades(&mut one, b.color);
            }
            out.extend(one);
        } else if let Some(picture) = picture::load(image, &edit) {
            out.push(Node::Image { picture, rect });
        }
    };
    // Where the pictures along one side stand, and how long each is.
    let along = |side: f32, length: f32| -> Vec<(f32, f32)> {
        let room = side - 2.0 * size;
        if room <= 0.01 {
            return Vec::new();
        }
        let length = if length.is_finite() { length.clamp(0.05, 1.0e4) } else { 1.0 };
        let one = size * length;
        // One picture for the whole side.
        if length > 20.0 {
            return vec![(size, room)];
        }
        if p.stretch {
            let n = ((room / one).round() as usize).clamp(1, MOST);
            return (0..n).map(|i| (size + room * i as f32 / n as f32, room / n as f32)).collect();
        }
        let n = ((room / one + 0.01) as usize).min(MOST);
        let gap = (room - one * n as f32) / (n + 1) as f32;
        (0..n).map(|i| (size + gap + (one + gap) * i as f32, one)).collect()
    };
    for (at, long) in along(w, p.lengths[0]) {
        put(1, [at, 0.0, long, size]);
        put(5, [at, h - size, long, size]);
    }
    for (at, long) in along(h, p.lengths[1]) {
        put(3, [w - size, at, size, long]);
        put(7, [0.0, at, size, long]);
    }
    for (place, x, y) in [(0, 0.0, 0.0), (2, w - size, 0.0), (4, w - size, h - size), (6, 0.0, h - size)] {
        put(place, [x, y, size, size]);
    }
}

/// What lies inside a border of pictures `size` thick.
pub(super) fn within(size: f32, w: f32, h: f32, art: Vec<Node>) -> Node {
    let s = size.clamp(0.0, w.min(h) / 2.0);
    Node::Group(Group { clip: Some(rect_path(s, s, w - 2.0 * s, h - 2.0 * s)), ..Group::of(art) })
}

// ---------------------------------------------------------------------------------------------
// Letters
// ---------------------------------------------------------------------------------------------

/// Letters with effects of their own.
pub(super) fn letters(r: &GlyphRun, look: &TextLook, out: &mut Vec<Node>) {
    let path = run_outline(r);
    if path.elements().is_empty() {
        return;
    }
    let mut ink = Vec::new();
    match &look.fill {
        _ if look.hollow => {}
        Some(f) => {
            let b = path.bounding_box();
            super::fill_nodes(f, &path, false, [b.x0 as f32, b.y0 as f32, b.width() as f32, b.height() as f32], &mut ink);
        }
        None => ink.push(Node::Glyphs(r.clone())),
    }
    if let Some((color, width)) = look.outline.filter(|o| o.0[3] > 0 && o.1 > 0.0) {
        ink.push(Node::Path { path: path.clone(), fill: None, even_odd: false, stroke: Some(Stroke::round(color, width.min(50.0))) });
    }
    ink.extend(look.bevel.as_ref().and_then(|b| bevel(b, &path, lightness(&ink))));
    // A copy is a drawing, so the words are there once.
    let copy = || -> Vec<Node> {
        let mut c = ink.clone();
        for n in &mut c {
            if let Node::Glyphs(g) = n {
                *n = Node::Path { path: path.clone(), fill: Some(Paint::Solid(g.color)), even_odd: false, stroke: None };
            }
        }
        c
    };
    if let Some(g) = look.glow.filter(|g| g.radius > 0.0) {
        // Around letters it is half as wide.
        out.push(glow(&g, 0.25, &copy(), Affine::IDENTITY, 1.0));
    }
    let b = path.bounding_box();
    if let Some(s) = look.shadow.filter(|s| !s.inner) {
        let at = Affine::translate((b.x0, b.y0));
        let local = Node::Group(Group { transform: at.inverse(), ..Group::of(copy()) });
        out.extend(shadow(&s, &[local], [b.width() as f32, b.height() as f32], at, 1.0));
    }
    if let Some((opacity, f)) = look.reflection.filter(|r| r.0 > 0.0) {
        let base = r.glyphs.first().map_or(b.y1 as f32, |g| g.y) + r.size * 0.03;
        out.push(reflection(&f, copy(), base, r.size * 0.75, Affine::IDENTITY, opacity.min(1.0)));
    }
    out.extend(ink);
    if let Some(s) = look.shadow.filter(|s| s.inner && s.color[3] > 0) {
        out.push(inner_shadow(&s, &path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_moves_away_from_the_inside_whichever_way_it_runs() {
        let square = Rect::new(0.0, 0.0, 10.0, 10.0).to_path(0.1);
        let mut back = BezPath::new();
        back.move_to((0.0, 0.0));
        for p in [(0.0, 10.0), (10.0, 10.0), (10.0, 0.0)] {
            back.line_to(p);
        }
        back.close_path();
        for p in [square, back] {
            assert_eq!(offset(&p, 2.0).bounding_box(), Rect::new(-2.0, -2.0, 12.0, 12.0));
            assert_eq!(offset(&p, -2.0).bounding_box(), Rect::new(2.0, 2.0, 8.0, 8.0));
        }
    }

    #[test]
    fn a_bevel_is_light_towards_the_light_and_dark_away_from_it() {
        let Some(Node::Image { picture, .. }) = bevel(&Bevel::of(BevelKind::Circle), &rect_path(0.0, 0.0, 60.0, 40.0), 1.0) else { panic!() };
        let (w, h) = picture.pixels.dimensions();
        let at = |x: f32, y: f32| picture.pixels.get_pixel((w as f32 * x) as u32, (h as f32 * y) as u32).0;
        let (top, bottom, middle) = (at(0.5, 0.06), at(0.5, 0.94), at(0.5, 0.5));
        assert!(top[0] == 255 && top[3] > 40, "{top:?}");
        assert!(bottom[0] == 0 && bottom[3] > 40, "{bottom:?}");
        assert_eq!(middle[3], 0);
    }

    #[test]
    fn a_body_shows_only_the_sides_that_face_the_eye() {
        let outline = rect_path(0.0, 0.0, 60.0, 40.0);
        let art = vec![Node::fill_rect(0.0, 0.0, 60.0, 40.0, [200, 0, 0, 255])];
        let sides = |s: Solid| solid(&s, art.clone(), Vec::new(), &outline, [60.0, 40.0]).len() - 1;
        assert_eq!(sides(Solid::default()), 0, "no depth, no sides");
        assert_eq!(sides(Solid { depth: 30.0, vanish: [200.0, -200.0], ..Solid::default() }), 2, "top and right");
        assert_eq!(sides(Solid { depth: 30.0, vanish: [0.0, 200.0], ..Solid::default() }), 1, "bottom");
        assert_eq!(sides(Solid { depth: 30.0, turn: [25.0, 25.0], eye: 0.0, ..Solid::default() }), 2, "bottom and right");
    }

    #[test]
    fn seen_from_nearby_the_far_side_is_smaller() {
        let outline = rect_path(0.0, 0.0, 60.0, 40.0);
        let art = vec![Node::Group(Group::of(vec![Node::fill_rect(0.0, 0.0, 60.0, 40.0, [200, 0, 0, 255])]))];
        let high = |eye: f32| {
            let s = Solid { turn: [0.0, 40.0], eye, ..Solid::default() };
            let shape = silhouette(&solid(&s, art.clone(), Vec::new(), &outline, [60.0, 40.0]));
            let b = shape.bounding_box();
            let at = |x: f64| {
                let ys: Vec<f64> = shape.elements().iter().filter_map(PathEl::end_point).filter(|p| (p.x - x).abs() < 0.5).map(|p| p.y).collect();
                ys.iter().fold(f64::MIN, |a, b| a.max(*b)) - ys.iter().fold(f64::MAX, |a, b| a.min(*b))
            };
            (at(b.x0), at(b.x1))
        };
        let (far, near) = (high(0.0), high(120.0));
        assert!((far.0 - far.1).abs() < 0.01, "{far:?}");
        assert!((near.0 - near.1).abs() > 8.0, "{near:?}");
    }
}
