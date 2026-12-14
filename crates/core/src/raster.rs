//! Draws a [`Scene`] into pixels: the canvas, page thumbnails, PNG and JPEG export.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use image::RgbaImage;
use kurbo::{Affine, BezPath, PathEl, Rect, Shape as _};
use tiny_skia as ts;

use crate::props::{GradientStop, LineCap, LineJoin, PatternKind, Rgba};
use crate::scene::{Group, Node, Paint, Scene, Stroke, run_outline};
use crate::{distance, patterns};

/// Largest side of a rendered picture.
pub const MAX_SIDE: u32 = 16_384;
/// How finely one pattern tile is drawn.
const TILE_PX: u32 = 64;

#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// The part of the page to draw, in points: x, y, width, height.
    pub region: [f32; 4],
    /// Pixels per point.
    pub scale: f32,
    /// What lies under the page; transparent when `None`.
    pub paper: Option<Rgba>,
    /// Draw nothing outside the page.
    pub clip_to_page: bool,
}

impl Target {
    pub fn page(scene: &Scene, scale: f32) -> Self {
        Self { region: [0.0, 0.0, scene.size[0], scene.size[1]], scale, paper: Some([255; 4]), clip_to_page: true }
    }
}

/// Premultiplied RGBA pixels.
pub fn render(scene: &Scene, t: &Target) -> Option<ts::Pixmap> {
    let [x, y, w, h] = t.region;
    let px = |v: f32| {
        let v = (v * t.scale).round();
        (v.is_finite() && v >= 0.0 && v <= MAX_SIDE as f32).then_some((v as u32).max(1))
    };
    let mut map = ts::Pixmap::new(px(w)?, px(h)?)?;
    if let Some(c) = t.paper {
        map.fill(color(c));
    }
    let m = Affine::scale(f64::from(t.scale)) * Affine::translate((-f64::from(x), -f64::from(y)));
    let mask = t.clip_to_page.then(|| {
        let page = Rect::new(0.0, 0.0, f64::from(scene.size[0]), f64::from(scene.size[1])).to_path(0.1);
        clip_mask(None, &page, m, map.width(), map.height())
    });
    draw(&scene.nodes, &mut map, m, mask.flatten().as_ref());
    Some(map)
}

/// Draw `scene` at `dpi` as ordinary (not premultiplied) pixels.
pub fn to_image(scene: &Scene, dpi: f32, paper: Option<Rgba>) -> Option<RgbaImage> {
    let map = render(scene, &Target { paper, ..Target::page(scene, dpi / 72.0) })?;
    Some(unpremultiply(&map))
}

pub fn unpremultiply(map: &ts::Pixmap) -> RgbaImage {
    let mut raw = Vec::with_capacity(map.data().len());
    for p in map.pixels() {
        let c = p.demultiply();
        raw.extend([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    RgbaImage::from_raw(map.width(), map.height(), raw).unwrap_or_default()
}

fn color(c: Rgba) -> ts::Color {
    ts::Color::from_rgba8(c[0], c[1], c[2], c[3])
}

fn matrix(m: Affine) -> ts::Transform {
    let [a, b, c, d, e, f] = m.as_coeffs();
    ts::Transform::from_row(a as f32, b as f32, c as f32, d as f32, e as f32, f as f32)
}

fn to_path(p: &BezPath) -> Option<ts::Path> {
    let mut b = ts::PathBuilder::new();
    for el in p.elements() {
        let f = |p: kurbo::Point| (p.x as f32, p.y as f32);
        match *el {
            PathEl::MoveTo(p) => b.move_to(f(p).0, f(p).1),
            PathEl::LineTo(p) => b.line_to(f(p).0, f(p).1),
            PathEl::QuadTo(a, p) => b.quad_to(f(a).0, f(a).1, f(p).0, f(p).1),
            PathEl::CurveTo(a, c, p) => b.cubic_to(f(a).0, f(a).1, f(c).0, f(c).1, f(p).0, f(p).1),
            PathEl::ClosePath => b.close(),
        }
    }
    b.finish()
}

fn clip_mask(old: Option<&ts::Mask>, path: &BezPath, m: Affine, w: u32, h: u32) -> Option<ts::Mask> {
    let mut mask = match old {
        Some(o) => o.clone(),
        None => {
            let mut full = ts::Mask::new(w, h)?;
            full.data_mut().fill(255);
            full
        }
    };
    match to_path(path) {
        Some(p) => mask.intersect_path(&p, ts::FillRule::Winding, true, matrix(m)),
        // An empty outline lets nothing through.
        None => mask.data_mut().fill(0),
    }
    Some(mask)
}

fn draw(nodes: &[Node], map: &mut ts::Pixmap, m: Affine, mask: Option<&ts::Mask>) {
    for n in nodes {
        match n {
            Node::Link { .. } => {}
            Node::Path { path, fill, even_odd, stroke } => {
                let Some(p) = to_path(path) else { continue };
                if let Some(f) = fill {
                    let rule = if *even_odd { ts::FillRule::EvenOdd } else { ts::FillRule::Winding };
                    fill_path(map, &p, f, rule, m, mask);
                }
                if let Some(s) = stroke {
                    stroke_path(map, &p, s, m, mask);
                }
            }
            Node::Glyphs(run) => {
                let Some(p) = to_path(&run_outline(run)) else { continue };
                fill_path(map, &p, &Paint::Solid(run.color), ts::FillRule::Winding, m, mask);
            }
            Node::Image { picture, rect } => draw_picture(map, &picture.pixels, *rect, m, mask),
            Node::Group(g) => group(g, map, m, mask),
        }
    }
}

fn group(g: &Group, map: &mut ts::Pixmap, m: Affine, mask: Option<&ts::Mask>) {
    let inner = m * g.transform;
    let own = match &g.clip {
        Some(p) => match clip_mask(mask, p, inner, map.width(), map.height()) {
            Some(k) => Some(k),
            None => return,
        },
        None => None,
    };
    let mask = own.as_ref().or(mask);
    if g.is_plain() {
        draw(&g.nodes, map, inner, mask);
        return;
    }
    if g.opacity <= 0.0 {
        return;
    }
    // Draw apart from the page, then lay the result over it.
    let scale = inner.determinant().abs().sqrt() as f32;
    let sigma = g.blur.max(0.0) * scale / 2.0;
    let soft = g.soft.max(0.0) * scale;
    let grow = if g.tint.is_some() { g.grow.max(0.0) * scale } else { 0.0 };
    let pad = f64::from(sigma.max(soft * SOFT_BLUR) * 3.0 + grow + 2.0);
    let Some(b) = bounds(&g.nodes, inner) else { return };
    let b = b.inflate(pad, pad).intersect(Rect::new(-pad, -pad, f64::from(map.width()) + pad, f64::from(map.height()) + pad));
    if b.width() < 1.0 || b.height() < 1.0 {
        return;
    }
    let (x0, y0) = (b.x0.floor(), b.y0.floor());
    let (w, h) = ((b.x1.ceil() - x0) as u32, (b.y1.ceil() - y0) as u32);
    let Some(mut layer) = ts::Pixmap::new(w.min(MAX_SIDE * 2), h.min(MAX_SIDE * 2)) else { return };
    draw(&g.nodes, &mut layer, Affine::translate((-x0, -y0)) * inner, None);
    if let Some(t) = g.tint {
        tint(&mut layer, t, grow, sigma);
    } else if sigma > 0.3 {
        blur(&mut layer, sigma);
    }
    if soft > 0.1 {
        soften(&mut layer, soft);
    }
    if let Some((from, to)) = g.fade {
        fade(&mut layer, Affine::translate((-x0, -y0)) * inner, from, to);
    }
    let paint = ts::PixmapPaint { opacity: g.opacity.clamp(0.0, 1.0), ..Default::default() };
    map.draw_pixmap(x0 as i32, y0 as i32, layer.as_ref(), &paint, ts::Transform::identity(), mask);
}

/// Keep only the layer's coverage, softened, in one colour.
fn tint(layer: &mut ts::Pixmap, c: Rgba, grow: f32, sigma: f32) {
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    let mut a: Vec<u8> = layer.pixels().iter().map(|p| p.alpha()).collect();
    if grow > 0.2 {
        let far = distance::field(&a, w, h, false);
        for (a, far) in a.iter_mut().zip(far) {
            *a = (*a).max(((grow + 0.5 - far).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
    if sigma > 0.3 {
        spread(&mut a, w, h, sigma);
    }
    for (p, a) in layer.pixels_mut().iter_mut().zip(a) {
        let a = (u32::from(a) * u32::from(c[3]) + 127) / 255;
        *p = ts::ColorU8::from_rgba(c[0], c[1], c[2], a as u8).premultiply();
    }
}

/// Blur one value of every pixel.
fn spread(a: &mut [u8], w: usize, h: usize, sigma: f32) {
    // Three box blurs come close to a Gaussian.
    let r = ((sigma * 1.88 / 2.0).round() as usize).clamp(1, 400);
    let mut tmp = vec![0u8; a.len()];
    for _ in 0..3 {
        box_blur(a, &mut tmp, w, h, r);
        // The pass transposes, so a second one blurs the other way and turns it back.
        box_blur(&tmp, a, h, w, r);
    }
}

/// Blur the layer, its colours too.
fn blur(layer: &mut ts::Pixmap, sigma: f32) {
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    for i in 0..4 {
        let mut one: Vec<u8> = layer.data().iter().skip(i).step_by(4).copied().collect();
        spread(&mut one, w, h, sigma);
        for (d, v) in layer.data_mut().iter_mut().skip(i).step_by(4).zip(one) {
            *d = v;
        }
    }
    // Rounding may leave a colour stronger than its opacity allows.
    for p in layer.data_mut().as_chunks_mut::<4>().0 {
        let a = p[3];
        p[..3].iter_mut().for_each(|v| *v = (*v).min(a));
    }
}

/// Multiply a pixel by a share of 255.
fn thin(p: &mut [u8; 4], by: u32) {
    for v in p {
        *v = ((u32::from(*v) * by + 127) / 255) as u8;
    }
}

/// Of how far soft edges reach: where they are half there, and how much that is blurred.
const SOFT_HALF: f32 = 0.75;
const SOFT_BLUR: f32 = 0.3;

/// Let the layer's edges fade out inwards, over `reach` pixels.
fn soften(layer: &mut ts::Pixmap, reach: f32) {
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    let cover: Vec<u8> = layer.pixels().iter().map(|p| p.alpha()).collect();
    let far = distance::field(&cover, w, h, true);
    let mut a: Vec<u8> = far.iter().map(|d| ((d - reach * SOFT_HALF).clamp(0.0, 1.0) * 255.0) as u8).collect();
    if reach * SOFT_BLUR > 0.3 {
        spread(&mut a, w, h, reach * SOFT_BLUR);
    }
    for (p, a) in layer.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(a) {
        thin(p, u32::from(a));
    }
}

/// Let the layer fade from `from`, which `m` places, to nothing at `to`.
fn fade(layer: &mut ts::Pixmap, m: Affine, from: [f32; 2], to: [f32; 2]) {
    let at = |p: [f32; 2]| m * kurbo::Point::new(f64::from(p[0]), f64::from(p[1]));
    let (a, b) = (at(from), at(to));
    let d = b - a;
    let len = d.hypot2().max(1e-9);
    let w = layer.width() as usize;
    for (i, p) in layer.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if p[3] > 0 {
            let q = kurbo::Point::new((i % w) as f64 + 0.5, (i / w) as f64 + 0.5) - a;
            thin(p, ((1.0 - q.dot(d) / len).clamp(0.0, 1.0) * 255.0) as u32);
        }
    }
}

/// Blur the rows of `src` (`w` by `h`) into the columns of `dst`.
fn box_blur(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let n = (2 * r + 1) as u32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let mut sum: u32 = row.iter().take(r).map(|v| u32::from(*v)).sum();
        for x in 0..w {
            if let Some(v) = row.get(x + r) {
                sum += u32::from(*v);
            }
            if x > r {
                sum -= u32::from(row[x - r - 1]);
            }
            dst[x * h + y] = (sum / n) as u8;
        }
    }
}

fn gradient_stops(stops: &[GradientStop]) -> Vec<ts::GradientStop> {
    stops.iter().map(|s| ts::GradientStop::new(s.at, color(s.color))).collect()
}

fn fill_path(map: &mut ts::Pixmap, p: &ts::Path, paint: &Paint, rule: ts::FillRule, m: Affine, mask: Option<&ts::Mask>) {
    let tf = matrix(m);
    let mut pt = ts::Paint { anti_alias: true, ..Default::default() };
    let tile;
    match paint {
        Paint::Solid(c) => pt.set_color(color(*c)),
        Paint::Linear { from, to, stops } => {
            let last = stops.last().map_or([0; 4], |s| s.color);
            match ts::LinearGradient::new(from_xy(*from), from_xy(*to), gradient_stops(stops), ts::SpreadMode::Pad, ts::Transform::identity()) {
                Some(s) => pt.shader = s,
                None => pt.set_color(color(last)),
            }
        }
        Paint::Radial { center, radius, stops } => {
            let last = stops.last().map_or([0; 4], |s| s.color);
            let squash = ts::Transform::from_row(radius.0, 0.0, 0.0, radius.1, center.0, center.1);
            let zero = ts::Point::from_xy(0.0, 0.0);
            match ts::RadialGradient::new(zero, zero, 1.0, gradient_stops(stops), ts::SpreadMode::Pad, squash) {
                Some(s) => pt.shader = s,
                None => pt.set_color(color(last)),
            }
        }
        Paint::Pattern { kind, fore, back } => {
            let Some(t) = pattern_tile(*kind, *fore, *back) else { return };
            tile = t;
            let k = patterns::tile(*kind) / TILE_PX as f32;
            pt.shader = ts::Pattern::new(tile.as_ref(), ts::SpreadMode::Repeat, ts::FilterQuality::Bilinear, 1.0, ts::Transform::from_scale(k, k));
        }
    }
    map.fill_path(p, &pt, rule, tf, mask);
}

fn from_xy(p: (f32, f32)) -> ts::Point {
    ts::Point::from_xy(p.0, p.1)
}

fn stroke_path(map: &mut ts::Pixmap, p: &ts::Path, s: &Stroke, m: Affine, mask: Option<&ts::Mask>) {
    let mut pt = ts::Paint { anti_alias: true, ..Default::default() };
    pt.set_color(color(s.color));
    let dash = if s.dash.len() >= 2 && s.dash.len().is_multiple_of(2) { ts::StrokeDash::new(s.dash.clone(), 0.0) } else { None };
    let st = ts::Stroke {
        width: s.width,
        line_cap: match s.cap {
            LineCap::Flat => ts::LineCap::Butt,
            LineCap::Round => ts::LineCap::Round,
            LineCap::Square => ts::LineCap::Square,
        },
        line_join: match s.join {
            LineJoin::Miter => ts::LineJoin::Miter,
            LineJoin::Round => ts::LineJoin::Round,
            LineJoin::Bevel => ts::LineJoin::Bevel,
        },
        miter_limit: 8.0,
        dash,
    };
    map.stroke_path(p, &pt, &st, matrix(m), mask);
}

fn pattern_tile(kind: PatternKind, fore: Rgba, back: Rgba) -> Option<ts::Pixmap> {
    let mut map = ts::Pixmap::new(TILE_PX, TILE_PX)?;
    if back[3] > 0 {
        map.fill(color(back));
    }
    let mut pt = ts::Paint { anti_alias: true, ..Default::default() };
    pt.set_color(color(fore));
    let k = TILE_PX as f32 / patterns::tile(kind);
    map.fill_path(&to_path(&patterns::paths(kind))?, &pt, ts::FillRule::Winding, ts::Transform::from_scale(k, k), None);
    Some(map)
}

type Levels = Vec<Arc<ts::Pixmap>>;

/// A picture and its halvings, so it stays smooth when drawn small.
fn level(img: &Arc<RgbaImage>, want: f32) -> Option<Arc<ts::Pixmap>> {
    static CACHE: OnceLock<Mutex<HashMap<usize, (Weak<RgbaImage>, Levels)>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Mutex::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.retain(|_, (w, _)| w.strong_count() > 0);
    let key = Arc::as_ptr(img) as usize;
    let (_, levels) = cache.entry(key).or_insert_with(|| (Arc::downgrade(img), Vec::new()));
    if levels.is_empty() {
        let mut p = ts::Pixmap::new(img.width(), img.height())?;
        for (d, s) in p.pixels_mut().iter_mut().zip(img.pixels()) {
            *d = ts::ColorU8::from_rgba(s.0[0], s.0[1], s.0[2], s.0[3]).premultiply();
        }
        levels.push(Arc::new(p));
    }
    let mut at = 0;
    // The smallest level that still has a pixel for each one drawn.
    while levels[at].width() > 1 && levels[at].height() > 1 && (levels[at].width() / 2) as f32 >= want {
        if at + 1 == levels.len() {
            let half = halve(&levels[at])?;
            levels.push(Arc::new(half));
        }
        at += 1;
    }
    Some(levels[at].clone())
}

fn halve(p: &ts::Pixmap) -> Option<ts::Pixmap> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = ts::Pixmap::new(nw as u32, nh as u32)?;
    let src = p.data();
    for (i, d) in out.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % nw * 2, i / nw * 2);
        let (x1, y1) = ((x + 1).min(w - 1), (y + 1).min(h - 1));
        for (c, v) in d.iter_mut().enumerate() {
            let s = |x: usize, y: usize| u16::from(src[(y * w + x) * 4 + c]);
            *v = ((s(x, y) + s(x1, y) + s(x, y1) + s(x1, y1) + 2) / 4) as u8;
        }
    }
    Some(out)
}

fn draw_picture(map: &mut ts::Pixmap, img: &Arc<RgbaImage>, r: Rect, m: Affine, mask: Option<&ts::Mask>) {
    if r.width() <= 0.0 || r.height() <= 0.0 || img.width() == 0 || img.height() == 0 {
        return;
    }
    let [a, b, ..] = m.as_coeffs();
    let want = (r.width() * a.hypot(b)) as f32;
    let Some(p) = level(img, want) else { return };
    // Filled as a path, so the picture's edge is smooth and no sampling shows past it.
    let fit = ts::Transform::from_row(r.width() as f32 / p.width() as f32, 0.0, 0.0, r.height() as f32 / p.height() as f32, r.x0 as f32, r.y0 as f32);
    let paint = ts::Paint {
        anti_alias: true,
        shader: ts::Pattern::new((*p).as_ref(), ts::SpreadMode::Pad, ts::FilterQuality::Bilinear, 1.0, fit),
        ..Default::default()
    };
    if let Some(path) = to_path(&r.to_path(0.1)) {
        map.fill_path(&path, &paint, ts::FillRule::Winding, matrix(m), mask);
    }
}

/// The box around `nodes` once `m` has moved them.
pub fn bounds(nodes: &[Node], m: Affine) -> Option<Rect> {
    let mut out: Option<Rect> = None;
    let mut add = |r: Rect| out = Some(out.map_or(r, |o| o.union(r)));
    for n in nodes {
        match n {
            Node::Path { path, stroke, .. } if !path.elements().is_empty() => {
                let grow = stroke.as_ref().map_or(0.0, |s| f64::from(s.width) * 2.0);
                add(m.transform_rect_bbox(path.bounding_box().inflate(grow, grow)));
            }
            Node::Glyphs(r) => {
                for g in &r.glyphs {
                    let s = f64::from(r.size) * 1.5;
                    let (x, y) = (f64::from(g.x), f64::from(g.y));
                    add(m.transform_rect_bbox(Rect::new(x - s * 0.3, y - s, x + f64::from(g.advance) + s * 0.3, y + s * 0.5)));
                }
            }
            Node::Image { rect, .. } => add(m.transform_rect_bbox(*rect)),
            Node::Group(g) => {
                if let Some(b) = bounds(&g.nodes, m * g.transform) {
                    let pad = (f64::from(g.blur) * 2.0 + f64::from(g.grow)) * m.determinant().abs().sqrt();
                    add(b.inflate(pad, pad));
                }
            }
            _ => {}
        }
    }
    out.filter(|r| r.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::rect_path;

    fn scene(nodes: Vec<Node>) -> Scene {
        Scene { size: [20.0, 20.0], nodes }
    }
    fn at(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
        img.get_pixel(x, y).0
    }
    const RED: Rgba = [255, 0, 0, 255];

    #[test]
    fn fills_land_where_they_should() {
        let img = to_image(&scene(vec![Node::fill_rect(5.0, 5.0, 10.0, 10.0, RED)]), 144.0, Some([255; 4])).unwrap();
        assert_eq!(img.dimensions(), (40, 40));
        assert_eq!(at(&img, 20, 20), RED);
        assert_eq!(at(&img, 5, 5), [255; 4]);
    }

    #[test]
    fn groups_turn_clip_and_fade() {
        let inner = Node::fill_rect(-5.0, -5.0, 10.0, 10.0, RED);
        let mut g = Group::of(vec![inner]);
        g.transform = Affine::translate((10.0, 10.0)) * Affine::rotate(std::f64::consts::FRAC_PI_4);
        let img = to_image(&scene(vec![Node::Group(g.clone())]), 72.0, None).unwrap();
        assert_eq!(at(&img, 10, 4), RED, "the corner points up");
        assert_eq!(at(&img, 5, 5)[3], 0);
        g.opacity = 0.5;
        let img = to_image(&scene(vec![Node::Group(g.clone())]), 72.0, None).unwrap();
        assert!((126..=129).contains(&at(&img, 10, 10)[3]));
        g.clip = Some(rect_path(-5.0, -5.0, 2.0, 2.0));
        let img = to_image(&scene(vec![Node::Group(g)]), 72.0, None).unwrap();
        assert_eq!(at(&img, 10, 10)[3], 0);
    }

    #[test]
    fn shadows_are_soft_and_one_colour() {
        let g = Group { tint: Some([0, 0, 0, 255]), blur: 4.0, ..Group::of(vec![Node::fill_rect(8.0, 8.0, 4.0, 4.0, RED)]) };
        let img = to_image(&scene(vec![Node::Group(g)]), 72.0, None).unwrap();
        let (mid, edge, far) = (at(&img, 10, 10), at(&img, 6, 10), at(&img, 0, 0));
        assert_eq!(mid[0], 0, "the tint replaces the colour");
        assert!(mid[3] > edge[3] && edge[3] > 0 && far[3] == 0);
    }

    #[test]
    fn gradients_run_between_their_stops() {
        let stops = vec![GradientStop { at: 0.0, color: RED }, GradientStop { at: 1.0, color: [0, 0, 255, 255] }];
        let paint = Paint::Linear { from: (0.0, 0.0), to: (20.0, 0.0), stops: stops.clone() };
        let n = Node::Path { path: rect_path(0.0, 0.0, 20.0, 20.0), fill: Some(paint), even_odd: false, stroke: None };
        let img = to_image(&scene(vec![n]), 72.0, None).unwrap();
        assert!(at(&img, 0, 5)[0] > 240 && at(&img, 19, 5)[2] > 240);
        let round = Paint::Radial { center: (10.0, 10.0), radius: (10.0, 10.0), stops };
        let n = Node::Path { path: rect_path(0.0, 0.0, 20.0, 20.0), fill: Some(round), even_odd: false, stroke: None };
        let img = to_image(&scene(vec![n]), 72.0, None).unwrap();
        assert!(at(&img, 10, 10)[0] > 220 && at(&img, 0, 0)[2] > 240);
    }

    #[test]
    fn small_pictures_average_their_pixels() {
        let img = Arc::new(RgbaImage::from_fn(256, 256, |x, y| image::Rgba(if (x + y) % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] })));
        let pic = crate::scene::Picture { pixels: img, source: None };
        let s = scene(vec![Node::Image { picture: pic, rect: Rect::new(0.0, 0.0, 20.0, 20.0) }]);
        let out = to_image(&s, 72.0, None).unwrap();
        assert!(at(&out, 10, 10)[0].abs_diff(128) < 8, "a fine checkerboard turns grey");
    }

    #[test]
    fn every_pattern_draws_both_colours() {
        for kind in PatternKind::ALL {
            let paint = Paint::Pattern { kind, fore: RED, back: [0, 255, 0, 255] };
            let n = Node::Path { path: rect_path(0.0, 0.0, 20.0, 20.0), fill: Some(paint), even_odd: false, stroke: None };
            let img = to_image(&scene(vec![n]), 144.0, None).unwrap();
            assert!(img.pixels().any(|p| p.0[0] > 200) && img.pixels().any(|p| p.0[1] > 200), "{kind:?}");
        }
    }

    #[test]
    fn absurd_sizes_are_refused() {
        assert!(to_image(&Scene { size: [1.0e9, 10.0], nodes: Vec::new() }, 72.0, None).is_none());
        assert!(to_image(&Scene { size: [f32::NAN, 10.0], nodes: Vec::new() }, 72.0, None).is_none());
    }
}
