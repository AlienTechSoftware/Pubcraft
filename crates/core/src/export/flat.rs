//! A drawn page as simple opaque parts, for formats that know no transparency: what can be seen
//! through becomes a picture together with what is behind it.

use std::sync::Arc;

use kurbo::{Affine, BezPath, PathEl, Rect, Shape as _};

use crate::layout::GlyphRun;
use crate::patterns;
use crate::raster;
use crate::scene::{Group, Node, Paint, Picture, Scene, Stroke};

/// How fine such a picture is.
const DPI: f32 = 300.0;
/// The most pixels on a side of one.
const MAX_SIDE: f64 = 6000.0;
/// The most tiles of a pattern drawn as lines.
const MAX_TILES: f64 = 20_000.0;

pub(super) enum What {
    Fill { path: BezPath, paint: Paint, even_odd: bool },
    Line { path: BezPath, stroke: Stroke },
    Glyphs(GlyphRun),
    Image(Picture, Rect),
}

pub(super) struct Placed {
    /// From its own points to the page.
    pub place: Affine,
    /// On the page.
    pub clips: Arc<Vec<BezPath>>,
    pub what: What,
}

struct Flat {
    size: [f32; 2],
    /// Everything so far, to show through.
    behind: Vec<Node>,
    out: Vec<Placed>,
}

pub(super) fn flatten(scene: &Scene) -> Vec<Placed> {
    let mut f = Flat { size: scene.size, behind: Vec::new(), out: Vec::new() };
    f.walk(&scene.nodes, Affine::IDENTITY, &Arc::default());
    f.out
}

fn solid(p: &Paint) -> bool {
    match p {
        Paint::Solid(c) => c[3] == 255,
        Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => stops.iter().all(|s| s.color[3] == 255),
        Paint::Pattern { fore, back, .. } => fore[3] == 255 && (back[3] == 255 || back[3] == 0),
    }
}

impl Flat {
    fn walk(&mut self, nodes: &[Node], m: Affine, clips: &Arc<Vec<BezPath>>) {
        for n in nodes {
            let mut made = Vec::new();
            let clear = match n {
                Node::Link { .. } => continue,
                Node::Group(g) if g.opacity <= 0.0 => continue,
                Node::Group(g) if g.is_plain() => {
                    let m = m * g.transform;
                    let mut all = clips.clone();
                    if let Some(c) = &g.clip {
                        Arc::make_mut(&mut all).push(m * c.clone());
                    }
                    self.walk(&g.nodes, m, &all);
                    continue;
                }
                Node::Group(_) => true,
                Node::Path { path, fill, even_odd, stroke } => {
                    let seen = |c: [u8; 4]| c[3] > 0;
                    let fill = fill.as_ref().filter(|f| !matches!(f, Paint::Solid(c) if !seen(*c)));
                    let stroke = stroke.as_ref().filter(|s| seen(s.color) && s.width > 0.0);
                    let mut clear = fill.is_some_and(|f| !solid(f)) || stroke.is_some_and(|s| s.color[3] < 255);
                    match fill {
                        Some(Paint::Pattern { kind, fore, back }) if !clear => {
                            if back[3] == 255 {
                                made.push((clips.clone(), What::Fill { path: path.clone(), paint: Paint::Solid(*back), even_odd: *even_odd }));
                            }
                            match tiled(*kind, path.bounding_box()) {
                                // A path that holds itself in is its own clip.
                                Some(lines) if !*even_odd => {
                                    let mut all = clips.clone();
                                    Arc::make_mut(&mut all).push(m * path.clone());
                                    made.push((all, What::Fill { path: lines, paint: Paint::Solid(*fore), even_odd: false }));
                                }
                                _ => clear = true,
                            }
                        }
                        Some(f) => made.push((clips.clone(), What::Fill { path: path.clone(), paint: f.clone(), even_odd: *even_odd })),
                        None => {}
                    }
                    if let Some(s) = stroke {
                        made.push((clips.clone(), What::Line { path: path.clone(), stroke: s.clone() }));
                    }
                    clear
                }
                Node::Glyphs(r) => {
                    if r.color[3] == 0 || r.glyphs.is_empty() {
                        continue;
                    }
                    made.push((clips.clone(), What::Glyphs(r.clone())));
                    r.color[3] < 255 || r.face.is_color()
                }
                Node::Image { picture, rect } => {
                    made.push((clips.clone(), What::Image(picture.clone(), *rect)));
                    picture.pixels.pixels().any(|p| p.0[3] < 255)
                }
            };
            let mut whole = Node::Group(Group { transform: m, ..Group::of(vec![n.clone()]) });
            for c in clips.iter().rev() {
                whole = Node::Group(Group { clip: Some(c.clone()), ..Group::of(vec![whole]) });
            }
            let area = if clear { self.area(&whole, clips) } else { None };
            self.behind.push(whole);
            if !clear {
                self.out.extend(made.into_iter().map(|(clips, what)| Placed { place: m, clips, what }));
            } else if let Some(r) = area {
                self.picture(r);
            }
        }
    }

    /// Where on the page `n` can be seen.
    fn area(&self, n: &Node, clips: &[BezPath]) -> Option<Rect> {
        fn pad(n: &Node) -> f64 {
            match n {
                Node::Group(g) => {
                    let own = f64::from(g.blur) * 3.0 + f64::from(g.grow) + 2.0;
                    let k = g.transform.determinant().abs().sqrt().clamp(0.01, 100.0);
                    (own + g.nodes.iter().map(pad).fold(0.0, f64::max)) * k
                }
                _ => 2.0,
            }
        }
        let mut r = raster::bounds(std::slice::from_ref(n), Affine::IDENTITY)?.inflate(pad(n), pad(n));
        r = r.intersect(Rect::new(0.0, 0.0, f64::from(self.size[0]), f64::from(self.size[1])));
        for c in clips {
            r = r.intersect(c.bounding_box());
        }
        (r.width() > 0.0 && r.height() > 0.0).then_some(r)
    }

    /// All there is so far within `r`, as a picture.
    fn picture(&mut self, r: Rect) {
        let k = (f64::from(DPI) / 72.0).min(MAX_SIDE / r.width().max(r.height()));
        // On whole pixels, so that neighbours meet.
        let r = Rect::new((r.x0 * k).floor() / k, (r.y0 * k).floor() / k, (r.x1 * k).ceil() / k, (r.y1 * k).ceil() / k);
        let scene = Scene { size: self.size, nodes: self.behind.clone() };
        let region = [r.x0 as f32, r.y0 as f32, r.width() as f32, r.height() as f32];
        let target = raster::Target { region, scale: k as f32, paper: Some([255; 4]), clip_to_page: false };
        let Some(map) = raster::render(&scene, &target) else { return };
        let picture = Picture { pixels: Arc::new(raster::unpremultiply(&map)), source: None };
        self.out.push(Placed { place: Affine::IDENTITY, clips: Arc::default(), what: What::Image(picture, r) });
    }
}

/// The lines of a pattern all over `b`.
fn tiled(kind: crate::props::PatternKind, b: Rect) -> Option<BezPath> {
    let t = f64::from(patterns::tile(kind));
    let (x0, y0, x1, y1) = ((b.x0 / t).floor(), (b.y0 / t).floor(), (b.x1 / t).ceil(), (b.y1 / t).ceil());
    let count = (x1 - x0) * (y1 - y0);
    if !(count.is_finite() && count <= MAX_TILES) {
        return None;
    }
    let one = patterns::paths(kind);
    let mut out = BezPath::new();
    for y in y0 as i64..y1 as i64 {
        for x in x0 as i64..x1 as i64 {
            let by = kurbo::Vec2::new(x as f64 * t, y as f64 * t);
            out.extend(one.elements().iter().map(|e| Affine::translate(by) * *e));
        }
    }
    Some(out)
}

/// Whether a path says anything at all.
pub(super) fn is_empty(p: &BezPath) -> bool {
    !p.elements().iter().any(|e| !matches!(e, PathEl::MoveTo(_) | PathEl::ClosePath))
}
