//! Outlines drawn by hand: curves, freeforms and scribbles, their points, the points text wraps
//! around, and connectors that stay joined to the objects at their ends.

use kurbo::{BezPath, ParamCurve as _, ParamCurveNearest as _, PathEl, PathSeg, Point, Rect, Shape as _, Vec2};
use serde::{Deserialize, Serialize};

use crate::gallery::object;
use crate::hit::{to_local, to_page};
use crate::model::*;
use crate::render::{object_outline, shape_geometry};

/// Most points of one outline.
const MAX_NODES: usize = 20_000;
/// How far a connector runs straight out of an object before it turns.
const STUB: f64 = 18.0;

/// A point of an outline. Everything is in fractions of the object's width and height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct PathNode {
    pub at: [f32; 2],
    /// Where the curve that arrives here is pulled to; a straight line arrives without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<[f32; 2]>,
}

impl PathNode {
    pub fn corner(at: [f32; 2]) -> Self {
        Self { at, ..Self::default() }
    }

    fn map(self, f: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        Self { at: f(self.at), before: self.before.map(&f), after: self.after.map(&f) }
    }

    fn is_finite(&self) -> bool {
        [Some(self.at), self.before, self.after].into_iter().flatten().flatten().all(|v| v.is_finite() && v.abs() < 1e6)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct FreePath {
    pub nodes: Vec<PathNode>,
    #[serde(default)]
    pub closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Route {
    #[default]
    Straight,
    Elbow,
    Curved,
}

/// The end of a connector on an object: its connection point by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Glue {
    pub object: u64,
    pub site: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Connector {
    pub route: Route,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Glue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Glue>,
}

fn pt(p: [f32; 2]) -> Point {
    Point::new(f64::from(p[0]), f64::from(p[1]))
}

fn xy(p: Point) -> [f32; 2] {
    [p.x as f32, p.y as f32]
}

fn bez(nodes: &[PathNode], closed: bool) -> BezPath {
    let mut p = BezPath::new();
    let Some(first) = nodes.first() else { return p };
    p.move_to(pt(first.at));
    let mut join = |a: &PathNode, b: &PathNode| match (a.after, b.before) {
        (None, None) => p.line_to(pt(b.at)),
        (c, d) => p.curve_to(pt(c.unwrap_or(a.at)), pt(d.unwrap_or(b.at)), pt(b.at)),
    };
    nodes.windows(2).for_each(|w| join(&w[0], &w[1]));
    if closed && nodes.len() > 1 {
        join(&nodes[nodes.len() - 1], first);
        p.close_path();
    }
    p
}

impl FreePath {
    /// The outline of a shape `w` by `h`.
    pub fn to_path(&self, w: f32, h: f32) -> BezPath {
        let nodes: Vec<PathNode> = self.nodes.iter().take(MAX_NODES).filter(|n| n.is_finite()).map(|n| n.map(|[x, y]| [x * w, y * h])).collect();
        bez(&nodes, self.closed)
    }

    /// From points on a page: the box around them, and the outline in it.
    pub fn fit(nodes: &[PathNode], closed: bool) -> Option<([f32; 4], Self)> {
        let nodes: Vec<PathNode> = nodes.iter().take(MAX_NODES).filter(|n| n.is_finite()).copied().collect();
        if nodes.len() < 2 {
            return None;
        }
        let b = bez(&nodes, closed).bounding_box();
        let (x, y, w, h) = (b.x0 as f32, b.y0 as f32, b.width() as f32, b.height() as f32);
        // A straight line across has no height to take fractions of.
        let part = |v: f32, from: f32, size: f32| if size > 0.01 { (v - from) / size } else { 0.0 };
        let nodes = nodes.iter().map(|n| n.map(|p| [part(p[0], x, w), part(p[1], y, h)])).collect();
        Some(([x, y, w, h], Self { nodes, closed }))
    }

    /// The one figure of `path`, or `None` when it has more than one.
    fn of_path(path: &BezPath, [w, h]: [f32; 2]) -> Option<Self> {
        let mut nodes: Vec<PathNode> = Vec::new();
        let mut closed = false;
        for el in path.elements() {
            if closed {
                return None;
            }
            let last = nodes.last_mut();
            match *el {
                PathEl::MoveTo(p) if last.is_none() => nodes.push(PathNode::corner(xy(p))),
                PathEl::MoveTo(_) => return None,
                PathEl::LineTo(p) => nodes.push(PathNode::corner(xy(p))),
                PathEl::QuadTo(c, p) => {
                    let from = last?;
                    let a = pt(from.at);
                    from.after = Some(xy(a + (c - a) * (2.0 / 3.0)));
                    nodes.push(PathNode { at: xy(p), before: Some(xy(p + (c - p) * (2.0 / 3.0))), after: None });
                }
                PathEl::CurveTo(c, d, p) => {
                    last?.after = Some(xy(c));
                    nodes.push(PathNode { at: xy(p), before: Some(xy(d)), after: None });
                }
                PathEl::ClosePath => closed = true,
            }
            if nodes.len() > MAX_NODES {
                return None;
            }
        }
        if closed
            && nodes.len() > 2
            && let (Some(a), Some(z)) = (nodes.first().copied(), nodes.last().copied())
            && (pt(a.at) - pt(z.at)).hypot() < 0.01
        {
            nodes.pop();
            nodes[0].before = z.before;
        }
        let part = |v: f32, size: f32| if size > 0.01 { v / size } else { 0.0 };
        let nodes: Vec<PathNode> = nodes.iter().map(|n| n.map(|p| [part(p[0], w), part(p[1], h)])).collect();
        (nodes.len() > 1).then_some(Self { nodes, closed })
    }
}

/// A smooth curve through `points`.
pub fn smooth(points: &[[f32; 2]], closed: bool) -> Vec<PathNode> {
    let n = points.len();
    (0..n)
        .map(|i| {
            let get = |k: isize| {
                let k = i as isize + k;
                if closed { Some(points[k.rem_euclid(n as isize) as usize]) } else { usize::try_from(k).ok().and_then(|k| points.get(k)).copied() }
            };
            let at = points[i];
            let (a, b) = (get(-1).unwrap_or(at), get(1).unwrap_or(at));
            let pull = [(b[0] - a[0]) / 6.0, (b[1] - a[1]) / 6.0];
            let handle = |s: f32| [at[0] + pull[0] * s, at[1] + pull[1] * s];
            PathNode { at, before: (closed || i > 0).then(|| handle(-1.0)), after: (closed || i + 1 < n).then(|| handle(1.0)) }
        })
        .collect()
}

/// Leave out the points that are within `tolerance` of the line the others make.
pub fn simplify(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    (keep[0], keep[points.len() - 1]) = (true, true);
    let mut todo = vec![(0, points.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let line = kurbo::Line::new(pt(points[a]), pt(points[b]));
        let far = (a + 1..b).map(|i| (line.nearest(pt(points[i]), 1e-6).distance_sq, i)).max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, i)) = far.filter(|f| f.0 > f64::from(tolerance).powi(2)) {
            let _ = d;
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    points.iter().zip(keep).filter(|p| p.1).map(|p| *p.0).collect()
}

// ---------------------------------------------------------------------------------------------
// Editing points
// ---------------------------------------------------------------------------------------------

/// Which points of an object are being edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Points {
    Outline,
    Wrap,
}

/// One thing to take hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Node(usize),
    Before(usize),
    After(usize),
}

fn flip(o: &PubObject, [x, y]: [f32; 2]) -> [f32; 2] {
    let [_, _, w, h] = o.rect_pt;
    [if o.props.flip_h { w - x } else { x }, if o.props.flip_v { h - y } else { y }]
}

/// Can the points of `o` be edited?
pub fn has_points(o: &PubObject, which: Points) -> bool {
    match (which, &o.kind) {
        (Points::Wrap, _) => true,
        (Points::Outline, PubObjectKind::Shape(s)) => s.style.connector.is_none() && (s.style.path.is_some() || free_path(o).is_some()),
        _ => false,
    }
}

fn free_path(o: &PubObject) -> Option<FreePath> {
    let PubObjectKind::Shape(s) = &o.kind else { return None };
    if let Some(p) = &s.style.path {
        return Some(p.clone());
    }
    let [_, _, w, h] = o.rect_pt;
    match &shape_geometry(s, w, h).paths[..] {
        [one] => FreePath::of_path(&one.path, [w, h]),
        _ => None,
    }
}

/// Give `o` points of its own to edit, made from how it looks now.
pub fn start_points(o: &mut PubObject, which: Points) {
    match which {
        Points::Outline => {
            let path = free_path(o);
            if let (Some(path), PubObjectKind::Shape(s)) = (path, &mut o.kind) {
                (s.style.path, s.style.preset) = (Some(path), None);
                s.style.adjust.clear();
            }
        }
        Points::Wrap if o.props.wrap_points.is_none() => {
            let mut page: Vec<[f32; 2]> = object_outline(o, true).into_iter().map(xy).collect();
            page.dedup_by(|a, b| (pt(*a) - pt(*b)).hypot() < 0.5);
            let first = page.first().copied();
            page.extend(first);
            let mut points = simplify(&page, 1.5);
            points.pop();
            let [_, _, w, h] = o.rect_pt.map(|v| v.max(0.01));
            o.props.wrap_points = Some(points.into_iter().map(|p| flip(o, to_local(o, p))).map(|p| [p[0] / w, p[1] / h]).collect());
            o.props.wrap = WrapMode::Tight;
        }
        Points::Wrap => o.props.wrap = WrapMode::Tight,
    }
}

/// The points being edited, where they are on the page.
pub fn page_points(o: &PubObject, which: Points) -> (Vec<PathNode>, bool) {
    let [_, _, w, h] = o.rect_pt;
    let place = |p: [f32; 2]| to_page(o, flip(o, [p[0] * w, p[1] * h]));
    match (which, &o.kind) {
        (Points::Wrap, _) => (o.props.wrap_points.iter().flatten().map(|p| PathNode::corner(place(*p))).collect(), true),
        (Points::Outline, PubObjectKind::Shape(s)) => match &s.style.path {
            Some(p) => (p.nodes.iter().map(|n| n.map(place)).collect(), p.closed),
            None => (Vec::new(), false),
        },
        _ => (Vec::new(), false),
    }
}

/// The lines between the points on the page.
pub fn page_path(o: &PubObject, which: Points) -> BezPath {
    let (nodes, closed) = page_points(o, which);
    bez(&nodes, closed)
}

fn put_points(o: &mut PubObject, which: Points, nodes: &[PathNode], closed: bool) {
    // In the object's own frame.
    let local: Vec<PathNode> = nodes.iter().map(|n| n.map(|p| flip(o, to_local(o, p)))).collect();
    if which == Points::Wrap {
        let [_, _, w, h] = o.rect_pt.map(|v| v.max(0.01));
        o.props.wrap_points = Some(local.iter().map(|n| [n.at[0] / w, n.at[1] / h]).collect());
        return;
    }
    let Some(([x, y, w, h], path)) = FreePath::fit(&local, closed) else { return };
    // The middle the object turns about moves with its box.
    let middle = to_page(o, flip(o, [x + w / 2.0, y + h / 2.0]));
    if let PubObjectKind::Shape(s) = &mut o.kind {
        s.style.path = Some(path);
        o.rect_pt = [middle[0] - w / 2.0, middle[1] - h / 2.0, w, h];
    }
}

/// Move a point, or what pulls the curve at it, to `p` on the page. A point takes its curve along.
pub fn move_point(o: &mut PubObject, which: Points, grip: Grip, p: [f32; 2], alone: bool) {
    let (mut nodes, closed) = page_points(o, which);
    let (Grip::Node(i) | Grip::Before(i) | Grip::After(i)) = grip;
    let Some(n) = nodes.get_mut(i) else { return };
    let was = *n;
    // On a smooth point the other side stays opposite.
    let opposite = |here: [f32; 2], other: Option<[f32; 2]>| -> Option<[f32; 2]> {
        let (other, at) = (pt(other?), pt(was.at));
        let (a, b) = (pt(here) - at, other - at);
        let straight = a.hypot() > 0.01 && b.hypot() > 0.01 && a.cross(b).abs() < 0.02 * a.hypot() * b.hypot() && a.dot(b) < 0.0;
        let d = pt(p) - at;
        Some(if straight && !alone && d.hypot() > 0.01 { xy(at - d * (b.hypot() / d.hypot())) } else { xy(other) })
    };
    match grip {
        Grip::Node(_) => {
            let by = [p[0] - n.at[0], p[1] - n.at[1]];
            *n = n.map(|q| [q[0] + by[0], q[1] + by[1]]);
        }
        Grip::Before(_) => {
            n.after = was.before.and_then(|h| opposite(h, was.after)).or(was.after);
            n.before = Some(p);
        }
        Grip::After(_) => {
            n.before = was.after.and_then(|h| opposite(h, was.before)).or(was.before);
            n.after = Some(p);
        }
    }
    put_points(o, which, &nodes, closed);
}

/// Put a new point on the outline where it is nearest to `p`, if that is within `reach`.
pub fn add_point(o: &mut PubObject, which: Points, p: [f32; 2], reach: f32) -> Option<usize> {
    let (mut nodes, closed) = page_points(o, which);
    if nodes.len() >= MAX_NODES {
        return None;
    }
    let path = bez(&nodes, closed);
    let (i, seg, near) = path
        .segments()
        .enumerate()
        .take(nodes.len())
        .map(|(i, s)| (i, s, s.nearest(pt(p), 1e-3)))
        .min_by(|a, b| a.2.distance_sq.total_cmp(&b.2.distance_sq))?;
    if near.distance_sq > f64::from(reach).powi(2) {
        return None;
    }
    let mut new = PathNode::corner(xy(seg.eval(near.t)));
    if let PathSeg::Cubic(c) = seg {
        let (a, b) = (c.subsegment(0.0..near.t), c.subsegment(near.t..1.0));
        (new.before, new.after) = (Some(xy(a.p2)), Some(xy(b.p1)));
        let next = (i + 1) % nodes.len();
        nodes[i].after = Some(xy(a.p1));
        nodes[next].before = Some(xy(b.p2));
    }
    nodes.insert(i + 1, new);
    put_points(o, which, &nodes, closed);
    Some(i + 1)
}

/// Take a point out. The last ones that make an outline stay.
pub fn remove_point(o: &mut PubObject, which: Points, i: usize) -> bool {
    let (mut nodes, closed) = page_points(o, which);
    if i >= nodes.len() || nodes.len() <= if closed { 3 } else { 2 } {
        return false;
    }
    nodes.remove(i);
    put_points(o, which, &nodes, closed);
    true
}

/// Make the curve at a point smooth, or a sharp corner.
pub fn set_smooth(o: &mut PubObject, i: usize, on: bool) {
    let (mut nodes, closed) = page_points(o, Points::Outline);
    if i >= nodes.len() {
        return;
    }
    if on {
        let all: Vec<[f32; 2]> = nodes.iter().map(|n| n.at).collect();
        nodes[i] = smooth(&all, closed)[i];
    } else {
        (nodes[i].before, nodes[i].after) = (None, None);
    }
    put_points(o, Points::Outline, &nodes, closed);
}

// ---------------------------------------------------------------------------------------------
// Connectors
// ---------------------------------------------------------------------------------------------

/// Where connectors can join `o`: places on the page, and the way out of the object there.
pub fn sites(o: &PubObject) -> Vec<([f32; 2], [f32; 2])> {
    let [_, _, w, h] = o.rect_pt;
    let own = match &o.kind {
        PubObjectKind::Shape(s) if s.style.connector.is_some() => return Vec::new(),
        PubObjectKind::Shape(s) => shape_geometry(s, w, h).sites.iter().map(|p| xy(*p)).collect(),
        _ => Vec::new(),
    };
    let list = if own.is_empty() { vec![[w / 2.0, 0.0], [0.0, h / 2.0], [w / 2.0, h], [w, h / 2.0]] } else { own };
    list.into_iter()
        .map(|p| {
            let p = flip(o, p);
            let room = [(p[1] / h.max(0.01), [0.0, -1.0]), (p[0] / w.max(0.01), [-1.0, 0.0])]
                .into_iter()
                .flat_map(|(v, out)| [(v, out), (1.0 - v, [-out[0], -out[1]])])
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map_or([1.0, 0.0], |r| r.1);
            let (at, to) = (to_page(o, p), to_page(o, [p[0] + room[0], p[1] + room[1]]));
            // Connectors run along the page, so the nearest way along it will do.
            let d = [to[0] - at[0], to[1] - at[1]];
            let out = if d[0].abs() >= d[1].abs() { [d[0].signum(), 0.0] } else { [0.0, d[1].signum()] };
            (at, out)
        })
        .collect()
}

/// The connection point nearest to `p` within `reach`.
pub fn site_near(objects: &[PubObject], p: [f32; 2], reach: f32, not: Option<u64>) -> Option<(Glue, [f32; 2])> {
    objects
        .iter()
        .rev()
        .filter(|o| o.visible && Some(o.id) != not)
        .flat_map(|o| sites(o).into_iter().enumerate().map(|(site, (at, _))| (Glue { object: o.id, site }, at)))
        .map(|(g, at)| ((pt(at) - pt(p)).hypot(), g, at))
        .filter(|x| x.0 <= f64::from(reach))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| (x.1, x.2))
}

/// The way from `a` to `b`, leaving each in its direction when it has one.
fn route(kind: Route, a: Point, b: Point, out_a: Option<Vec2>, out_b: Option<Vec2>) -> Vec<PathNode> {
    if kind == Route::Straight {
        return vec![PathNode::corner(xy(a)), PathNode::corner(xy(b))];
    }
    let d = b - a;
    let along = if d.x.abs() >= d.y.abs() { Vec2::new(d.x.signum(), 0.0) } else { Vec2::new(0.0, d.y.signum()) };
    let (da, db) = match (out_a, out_b) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, -a),
        (None, Some(b)) => (-b, b),
        (None, None) => (along, -along),
    };
    // Worked out as if it began to the right or left.
    let turned = da.x == 0.0;
    let t = |p: Point| if turned { Point::new(p.y, p.x) } else { p };
    let tv = |v: Vec2| if turned { Vec2::new(v.y, v.x) } else { v };
    let (a, b, da, db) = (t(a), t(b), tv(da), tv(db));
    let mut mid: Vec<Point> = Vec::new();
    if db.y == 0.0 {
        if da.x == db.x {
            let x = if da.x > 0.0 { a.x.max(b.x) } else { a.x.min(b.x) } + da.x * STUB;
            mid.extend([Point::new(x, a.y), Point::new(x, b.y)]);
        } else if (b.x - a.x) * da.x >= 0.0 {
            let x = (a.x + b.x) / 2.0;
            mid.extend([Point::new(x, a.y), Point::new(x, b.y)]);
        } else {
            let (x0, x1, y) = (a.x + da.x * STUB, b.x + db.x * STUB, (a.y + b.y) / 2.0);
            mid.extend([Point::new(x0, a.y), Point::new(x0, y), Point::new(x1, y), Point::new(x1, b.y)]);
        }
    } else if (b.x - a.x) * da.x >= 0.0 && (a.y - b.y) * db.y >= 0.0 {
        mid.push(Point::new(b.x, a.y));
    } else {
        let (x, y) = (a.x + da.x * STUB, b.y + db.y * STUB);
        mid.extend([Point::new(x, a.y), Point::new(x, y), Point::new(b.x, y)]);
    }
    let all: Vec<Point> = std::iter::once(a).chain(mid).chain([b]).map(t).collect();
    if kind == Route::Elbow {
        let mut out: Vec<PathNode> = all.into_iter().map(|p| PathNode::corner(xy(p))).collect();
        out.dedup_by(|a, b| (pt(a.at) - pt(b.at)).hypot() < 0.01);
        if out.len() < 2 {
            out.push(PathNode::corner(xy(t(b))));
        }
        return out;
    }
    // Each bend becomes a curve between the middles of the lines it joins.
    let mut out = vec![PathNode::corner(xy(all[0]))];
    let n = all.len();
    for i in 1..n - 1 {
        let to = if i + 1 == n - 1 { all[i + 1] } else { all[i].midpoint(all[i + 1]) };
        if let Some(last) = out.last_mut() {
            last.after = Some(xy(pt(last.at).lerp(all[i], 2.0 / 3.0)));
        }
        out.push(PathNode { at: xy(to), before: Some(xy(to.lerp(all[i], 2.0 / 3.0))), after: None });
    }
    out
}

impl Publication {
    /// An outline through points on the page.
    pub fn new_freeform(&self, nodes: &[PathNode], closed: bool) -> Option<PubObject> {
        let (rect, path) = FreePath::fit(nodes, closed)?;
        let mut o = self.new_shape(if closed { "rect" } else { "line" }, rect);
        "Freeform".clone_into(&mut o.name);
        if let PubObjectKind::Shape(s) = &mut o.kind {
            (s.style.path, s.style.preset) = (Some(path), None);
        }
        Some(o)
    }

    pub fn new_connector(&self, route: Route, ends: [[f32; 2]; 2], glue: [Option<Glue>; 2]) -> PubObject {
        let mut o = self.new_shape("line", [0.0; 4]);
        let mut c = object(o.rect_pt, "Connector", std::mem::replace(&mut o.kind, PubObjectKind::Picture(PictureData::empty())));
        if let PubObjectKind::Shape(s) = &mut c.kind {
            s.style.preset = None;
            s.style.connector = Some(Connector { route, start: glue[0], end: glue[1] });
        }
        lay_connector(self.objects(), &mut c, ends);
        c
    }

    /// Bring every connector back to what it joins.
    pub fn reconnect(&mut self) {
        let lists = self.pages.iter_mut().map(|p| &mut p.objects).chain(self.masters.iter_mut().map(|m| &mut m.objects));
        for list in lists {
            for i in 0..list.len() {
                let Some(c) = connector(&list[i]).filter(|c| c.start.is_some() || c.end.is_some()) else { continue };
                let Some(now) = ends(&list[i]) else { continue };
                let off = [c.start, c.end]
                    .into_iter()
                    .zip(now)
                    .any(|(g, at)| g.is_some_and(|g| site_of(list, g).is_none_or(|s| (pt(s.0) - pt(at)).hypot() > 0.02)));
                if off {
                    let mut o = list[i].clone();
                    lay_connector(list, &mut o, now);
                    list[i] = o;
                }
            }
        }
    }

    /// Connectors in `ids` let go of what does not move with them.
    pub fn let_go(&mut self, ids: &[u64]) {
        for id in ids {
            if let Some(PubObjectKind::Shape(s)) = self.find_object_mut(*id).map(|o| &mut o.kind)
                && let Some(c) = &mut s.style.connector
            {
                c.start = c.start.filter(|g| ids.contains(&g.object));
                c.end = c.end.filter(|g| ids.contains(&g.object));
            }
        }
    }
}

fn site_of(objects: &[PubObject], g: Glue) -> Option<([f32; 2], [f32; 2])> {
    objects.iter().find(|o| o.id == g.object).and_then(|o| sites(o).get(g.site).copied())
}

/// Draw connector `o` between `ends`, each on the point it is joined to if that is among `objects`.
pub fn lay_connector(objects: &[PubObject], o: &mut PubObject, ends: [[f32; 2]; 2]) {
    let PubObjectKind::Shape(s) = &mut o.kind else { return };
    let Some(c) = &mut s.style.connector else { return };
    let find = |g: &mut Option<Glue>| {
        let site = g.and_then(|g| site_of(objects, g));
        if site.is_none() {
            // What it was joined to is gone, or on another page.
            *g = None;
        }
        site
    };
    let (a, b) = (find(&mut c.start), find(&mut c.end));
    let way = |s: Option<([f32; 2], [f32; 2])>| s.map(|s| Vec2::new(f64::from(s.1[0]), f64::from(s.1[1])));
    let nodes = route(c.route, pt(a.map_or(ends[0], |s| s.0)), pt(b.map_or(ends[1], |s| s.0)), way(a), way(b));
    if let Some((rect, path)) = FreePath::fit(&nodes, false) {
        s.style.path = Some(path);
        (o.rect_pt, o.rotation_deg, o.props.flip_h, o.props.flip_v) = (rect, 0.0, false, false);
    }
}

pub fn connector(o: &PubObject) -> Option<&Connector> {
    match &o.kind {
        PubObjectKind::Shape(s) => s.style.connector.as_ref(),
        _ => None,
    }
}

/// Where a connector begins and ends on the page.
pub fn ends(o: &PubObject) -> Option<[[f32; 2]; 2]> {
    let (nodes, _) = page_points(o, Points::Outline);
    Some([nodes.first()?.at, nodes.last()?.at])
}

/// A connector of the shape gallery by its Open XML name.
pub fn route_of(name: &str) -> Option<Route> {
    match name {
        "line" | "straightConnector1" => Some(Route::Straight),
        n if n.starts_with("bentConnector") => Some(Route::Elbow),
        n if n.starts_with("curvedConnector") => Some(Route::Curved),
        _ => None,
    }
}

/// The outline text keeps clear of when its points were set by hand.
pub fn wrap_outline(o: &PubObject) -> Option<Vec<Point>> {
    let points = o.props.wrap_points.as_ref()?;
    let [_, _, w, h] = o.rect_pt;
    let good = points.iter().take(MAX_NODES).filter(|p| p.iter().all(|v| v.is_finite() && v.abs() < 1e4));
    let out: Vec<Point> = good.map(|p| pt(to_page(o, flip(o, [p[0] * w, p[1] * h])))).collect();
    (out.len() >= 3).then_some(out)
}

/// The box around `nodes` on the page.
pub fn bounds(nodes: &[PathNode], closed: bool) -> Rect {
    bez(nodes, closed).bounding_box()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Publication {
        Publication::from_template(TemplateKind::BlankLetter)
    }
    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05
    }

    #[test]
    fn a_curve_goes_through_the_points_it_was_drawn_with() {
        let points = [[100.0, 100.0], [150.0, 60.0], [220.0, 140.0], [300.0, 90.0]];
        for closed in [false, true] {
            let o = doc().new_freeform(&smooth(&points, closed), closed).unwrap();
            let (nodes, c) = page_points(&o, Points::Outline);
            assert!(c == closed && nodes.iter().zip(points).all(|(n, p)| near(n.at, p)));
            let b = page_path(&o, Points::Outline).bounding_box();
            assert!((b.x0 as f32 - o.rect_pt[0]).abs() < 0.1 && (b.height() as f32 - o.rect_pt[3]).abs() < 0.1, "the box is its bounds");
        }
        let flat = doc().new_freeform(&[PathNode::corner([10.0, 50.0]), PathNode::corner([90.0, 50.0])], false).unwrap();
        assert_eq!(flat.rect_pt, [10.0, 50.0, 80.0, 0.0]);
    }

    #[test]
    fn scribbles_keep_their_corners_and_lose_the_rest() {
        let mut p: Vec<[f32; 2]> = (0..100).map(|i| [i as f32, 0.0]).collect();
        p.extend((0..100).map(|i| [99.0, i as f32]));
        assert_eq!(simplify(&p, 0.5), [[0.0, 0.0], [99.0, 0.0], [99.0, 99.0]]);
    }

    #[test]
    fn points_stay_put_while_others_move_on_a_turned_and_flipped_shape() {
        let mut o = doc().new_shape("triangle", [100.0, 100.0, 120.0, 80.0]);
        (o.rotation_deg, o.props.flip_h) = (30.0, true);
        assert!(has_points(&o, Points::Outline));
        start_points(&mut o, Points::Outline);
        let (before, closed) = page_points(&o, Points::Outline);
        assert!(closed && before.len() == 3);
        move_point(&mut o, Points::Outline, Grip::Node(0), [260.0, 40.0], false);
        let (after, _) = page_points(&o, Points::Outline);
        assert!(near(after[0].at, [260.0, 40.0]), "{after:?}");
        assert!(near(after[1].at, before[1].at) && near(after[2].at, before[2].at), "{before:?} {after:?}");
    }

    #[test]
    fn points_are_added_on_the_line_and_removed_down_to_the_last() {
        let mut o = doc().new_shape("ellipse", [100.0, 100.0, 100.0, 100.0]);
        start_points(&mut o, Points::Outline);
        let was = page_path(&o, Points::Outline);
        let n = page_points(&o, Points::Outline).0.len();
        let on = was.segments().next().unwrap().eval(0.4);
        let i = add_point(&mut o, Points::Outline, xy(on), 2.0).unwrap();
        assert!(near(page_points(&o, Points::Outline).0[i].at, xy(on)));
        assert!((page_path(&o, Points::Outline).area().abs() - was.area().abs()).abs() < 1.0, "a new point changes nothing yet");
        assert!(add_point(&mut o, Points::Outline, [400.0, 400.0], 2.0).is_none());
        assert_eq!((0..20).filter(|_| remove_point(&mut o, Points::Outline, 0)).count(), n + 1 - 3);
    }

    #[test]
    fn text_keeps_to_the_wrap_points() {
        let mut o = doc().new_shape("rect", [100.0, 100.0, 100.0, 100.0]);
        start_points(&mut o, Points::Wrap);
        assert_eq!((o.props.wrap, o.props.wrap_points.as_ref().unwrap().len()), (WrapMode::Tight, 4));
        let (p, _) = page_points(&o, Points::Wrap);
        let i = p.iter().position(|n| near(n.at, [200.0, 200.0])).unwrap();
        move_point(&mut o, Points::Wrap, Grip::Node(i), [150.0, 150.0], false);
        assert_eq!(o.rect_pt, [100.0, 100.0, 100.0, 100.0], "the object itself stays");
        assert!(object_outline(&o, true).iter().any(|q| near(xy(*q), [150.0, 150.0])));
    }

    #[test]
    fn connectors_follow_what_they_join() {
        let mut d = doc();
        let a = d.insert(d.new_shape("rect", [100.0, 100.0, 60.0, 40.0]));
        let b = d.insert(d.new_shape("rect", [300.0, 250.0, 60.0, 40.0]));
        let pick = |d: &Publication, id: u64, out: [f32; 2]| {
            let i = sites(d.find_object(id).unwrap()).iter().position(|s| s.1 == out).unwrap();
            Some(Glue { object: id, site: i })
        };
        let glue = [pick(&d, a, [1.0, 0.0]), pick(&d, b, [-1.0, 0.0])];
        for kind in [Route::Straight, Route::Elbow, Route::Curved] {
            let c = d.insert(d.new_connector(kind, [[0.0; 2]; 2], glue));
            let at = |d: &Publication| ends(d.find_object(c).unwrap()).unwrap();
            assert!(near(at(&d)[0], [160.0, 120.0]) && near(at(&d)[1], [300.0, 270.0]), "{kind:?} {:?}", at(&d));
            d.find_object_mut(b).unwrap().rect_pt[1] += 50.0;
            d.reconnect();
            assert!(near(at(&d)[0], [160.0, 120.0]) && near(at(&d)[1], [300.0, 320.0]), "{kind:?}");
            let steady = d.clone();
            d.reconnect();
            assert!(steady == d, "nothing moves by itself");
            d.find_object_mut(b).unwrap().rect_pt[1] -= 50.0;
            d.reconnect();
            d.let_go(&[c]);
            d.find_object_mut(b).unwrap().rect_pt[1] += 90.0;
            d.reconnect();
            assert!(near(at(&d)[1], [300.0, 270.0]), "moved by itself it lets go");
            d.find_object_mut(b).unwrap().rect_pt[1] -= 90.0;
            d.delete_objects(&[c]);
        }
        let c = d.insert(d.new_connector(Route::Elbow, [[0.0; 2]; 2], glue));
        d.delete_objects(&[b]);
        d.reconnect();
        assert_eq!(connector(d.find_object(c).unwrap()).unwrap().end, None, "what it joined is gone");
    }

    #[test]
    fn elbows_turn_at_right_angles_and_leave_the_right_way() {
        let ways = [Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)];
        let a = Point::new(100.0, 100.0);
        for b in [Point::new(300.0, 200.0), Point::new(-50.0, 130.0), Point::new(100.0, 10.0), Point::new(105.0, 101.0)] {
            for da in ways {
                for db in ways {
                    let n = route(Route::Elbow, a, b, Some(da), Some(db));
                    assert!(near(n[0].at, xy(a)) && near(n[n.len() - 1].at, xy(b)));
                    for w in n.windows(2) {
                        let d = pt(w[1].at) - pt(w[0].at);
                        assert!(d.x.abs() < 0.01 || d.y.abs() < 0.01, "{da:?} {db:?} {n:?}");
                    }
                    assert!((pt(n[1].at) - a).dot(da) >= -0.01, "leaves {da:?}: {n:?}");
                    assert!((pt(n[n.len() - 2].at) - b).dot(db) >= -0.01, "arrives from {db:?}: {n:?}");
                }
            }
        }
    }

    #[test]
    fn hostile_outlines_do_no_harm() {
        let bad = FreePath { nodes: vec![PathNode::corner([f32::NAN, 0.0]), PathNode::corner([f32::INFINITY, 1.0])], closed: true };
        assert!(bad.to_path(100.0, 100.0).elements().is_empty());
        assert!(FreePath::fit(&bad.nodes, true).is_none() && FreePath::fit(&[], false).is_none());
        assert!(smooth(&[], true).is_empty() && simplify(&[], 1.0).is_empty());
        let mut o = doc().new_shape("rect", [0.0, 0.0, 10.0, 10.0]);
        o.props.wrap_points = Some(vec![[f32::NAN; 2]; 5]);
        assert!(wrap_outline(&o).is_none());
        move_point(&mut o, Points::Outline, Grip::After(9), [0.0; 2], false);
        assert!(!remove_point(&mut o, Points::Wrap, 99));
    }
}
