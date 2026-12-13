//! What is under the pointer, and what dragging handles does to an object.

use craft_drawingml::preset::Handle as Adjust;
use kurbo::{ParamCurveNearest as _, Point, Shape as _};

use crate::model::*;
use crate::render::{object_bounds, object_transform, shape_geometry, table_grid};

/// A page point in the object's own frame: its rectangle's top left is (0, 0), unturned and
/// unflipped.
pub fn to_local(o: &PubObject, p: [f32; 2]) -> [f32; 2] {
    let q = object_transform(o).inverse() * Point::new(f64::from(p[0]), f64::from(p[1]));
    [q.x as f32, q.y as f32]
}

pub fn to_page(o: &PubObject, p: [f32; 2]) -> [f32; 2] {
    let q = object_transform(o) * Point::new(f64::from(p[0]), f64::from(p[1]));
    [q.x as f32, q.y as f32]
}

fn flip(o: &PubObject, [x, y]: [f32; 2]) -> [f32; 2] {
    let [_, _, w, h] = o.rect_pt;
    [if o.props.flip_h { w - x } else { x }, if o.props.flip_v { h - y } else { y }]
}

/// Is the page point `p` on the object, give or take `slack`?
pub fn touches(o: &PubObject, p: [f32; 2], slack: f32) -> bool {
    let [x, y] = to_local(o, p);
    let [_, _, w, h] = o.rect_pt;
    if x < -slack || y < -slack || x > w + slack || y > h + slack {
        return false;
    }
    let PubObjectKind::Shape(s) = &o.kind else { return true };
    let g = shape_geometry(s, w, h);
    let solid = s.fill[3] > 0 || s.fill_end.is_some() || s.style.fill.is_some() || s.style.text.as_ref().is_some_and(|t| !t.text.is_empty());
    let [x, y] = flip(o, [x, y]);
    let at = Point::new(f64::from(x), f64::from(y));
    if solid && g.paths.iter().any(|p| p.fill != craft_drawingml::preset::FillMode::None && p.path.contains(at)) {
        return true;
    }
    let reach = f64::from(slack + s.stroke_width / 2.0).max(0.1);
    g.paths.iter().flat_map(|p| p.path.segments()).any(|seg| seg.nearest(at, 0.1).distance_sq <= reach * reach)
}

/// The topmost object at `p`.
pub fn object_at(objects: &[PubObject], p: [f32; 2], slack: f32) -> Option<&PubObject> {
    objects.iter().rev().find(|o| o.visible && touches(o, p, slack))
}

/// Objects wholly inside the rectangle, as a marquee picks them.
pub fn objects_in(objects: &[PubObject], [x, y, w, h]: [f32; 4]) -> Vec<u64> {
    objects
        .iter()
        .filter(|o| o.visible)
        .filter(|o| {
            let b = object_bounds(o);
            b[0] >= x - 0.5 && b[1] >= y - 0.5 && b[0] + b[2] <= x + w + 0.5 && b[1] + b[3] <= y + h + 0.5
        })
        .map(|o| o.id)
        .collect()
}

/// The table cell at a point of the table's own frame.
pub fn cell_at(t: &TableData, size: [f32; 2], [x, y]: [f32; 2]) -> Option<(usize, usize)> {
    let (xs, ys) = table_grid(t, size[0], size[1]);
    let find = |v: &[f32], at: f32| v.windows(2).position(|w| at >= w[0] && at < w[1]);
    let (r, c) = (find(&ys, y)?, find(&xs, x)?);
    Some(t.layout.merges.iter().find(|m| m.contains(r, c)).map_or((r, c), |m| (m.row, m.col)))
}

/// The rectangle of a cell in the table's frame: x, y, width, height.
pub fn cell_rect(t: &TableData, size: [f32; 2], r: usize, c: usize) -> Option<[f32; 4]> {
    let (xs, ys) = table_grid(t, size[0], size[1]);
    let (r1, c1) = crate::render::cell_extent(t, r, c, ys.len() - 1, xs.len() - 1)?;
    Some([*xs.get(c)?, *ys.get(r)?, *xs.get(c1)? - xs[c], *ys.get(r1)? - ys[r]])
}

/// A line between two columns or rows, for dragging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    Column(usize),
    Row(usize),
}

pub fn border_at(t: &TableData, size: [f32; 2], [x, y]: [f32; 2], slack: f32) -> Option<Border> {
    let (xs, ys) = table_grid(t, size[0], size[1]);
    if x < 0.0 || y < 0.0 || x > size[0] || y > size[1] {
        return None;
    }
    let near = |v: &[f32], at: f32| (1..v.len() - 1).find(|i| (v[*i] - at).abs() <= slack);
    near(&xs, x).map(Border::Column).or_else(|| near(&ys, y).map(Border::Row))
}

/// Drag a border to `at`, taking the room from the neighbour.
pub fn move_border(t: &mut TableData, size: [f32; 2], b: Border, at: f32) {
    let (xs, ys) = table_grid(t, size[0], size[1]);
    let (i, lines, shares) = match b {
        Border::Column(i) => (i, xs, &mut t.layout.col_widths),
        Border::Row(i) => (i, ys, &mut t.layout.row_heights),
    };
    if i == 0 || i + 1 >= lines.len() {
        return;
    }
    let room = (lines[i + 1] - lines[i - 1]).min(8.0) / 2.0;
    let at = at.clamp(lines[i - 1] + room, (lines[i + 1] - room).max(lines[i - 1] + room));
    *shares = lines.windows(2).map(|w| w[1] - w[0]).collect();
    shares[i - 1] = at - lines[i - 1];
    shares[i] = lines[i + 1] - at;
}

// ---------------------------------------------------------------------------------------------
// Handles
// ---------------------------------------------------------------------------------------------

/// Which sides a handle moves: -1 the left or top one, 1 the right or bottom one, 0 neither.
pub type Side = [i8; 2];
pub const HANDLES: [Side; 8] = [[-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0]];

pub fn handle_point([x, y, w, h]: [f32; 4], s: Side) -> [f32; 2] {
    [x + w * (f32::from(s[0]) + 1.0) / 2.0, y + h * (f32::from(s[1]) + 1.0) / 2.0]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resize {
    /// Keep the proportions.
    pub ratio: bool,
    /// Keep the middle where it is instead of the opposite side.
    pub center: bool,
}

/// Rectangle `r` with the side or corner `s` dragged by `d`, in its own frame.
pub fn stretch(r: [f32; 4], s: Side, d: [f32; 2], how: Resize) -> [f32; 4] {
    let [x, y, w, h] = r;
    let k = if how.center { 2.0 } else { 1.0 };
    let mut nw = (w + f32::from(s[0]) * d[0] * k).max(1.0);
    let mut nh = (h + f32::from(s[1]) * d[1] * k).max(if h < 1.0 { 0.0 } else { 1.0 });
    if how.ratio && w > 0.0 && h > 0.0 {
        let f = match s {
            [0, _] => nh / h,
            [_, 0] => nw / w,
            _ => (nw / w).max(nh / h),
        };
        (nw, nh) = (w * f, h * f);
    }
    let place = |at: f32, old: f32, new: f32, side: i8| match side {
        _ if how.center => at + (old - new) / 2.0,
        -1 => at + old - new,
        0 => at + if how.ratio { (old - new) / 2.0 } else { 0.0 },
        _ => at,
    };
    [place(x, w, nw, s[0]), place(y, h, nh, s[1]), nw, nh]
}

/// Drag a handle of a turned object: `from` is its rectangle before, `d` the drag on the page.
/// The opposite side stays where it is on the page.
pub fn resize_turned(from: [f32; 4], degrees: f32, s: Side, d: [f32; 2], how: Resize) -> [f32; 4] {
    let (sin, cos) = (-degrees).to_radians().sin_cos();
    let local = [d[0] * cos - d[1] * sin, d[0] * sin + d[1] * cos];
    let r = stretch(from, s, local, how);
    // The rectangle turns about its middle, which moved in the object's frame, not the page's.
    let old = [from[0] + from[2] / 2.0, from[1] + from[3] / 2.0];
    let shift = [r[0] + r[2] / 2.0 - old[0], r[1] + r[3] / 2.0 - old[1]];
    let (sin, cos) = degrees.to_radians().sin_cos();
    let moved = [old[0] + shift[0] * cos - shift[1] * sin, old[1] + shift[0] * sin + shift[1] * cos];
    [moved[0] - r[2] / 2.0, moved[1] - r[3] / 2.0, r[2], r[3]]
}

/// The yellow handles of an AutoShape: which value each sets, and where it is on the page.
pub fn adjust_handles(o: &PubObject) -> Vec<(usize, [f32; 2])> {
    handles(o).iter().enumerate().map(|(i, h)| (i, to_page(o, flip(o, [h.pos.x as f32, h.pos.y as f32])))).collect()
}

fn handles(o: &PubObject) -> Vec<Adjust> {
    let PubObjectKind::Shape(s) = &o.kind else { return Vec::new() };
    shape_geometry(s, o.rect_pt[2], o.rect_pt[3]).handles
}

/// Move yellow handle `n` to the page point `p`.
pub fn drag_adjust(o: &mut PubObject, n: usize, p: [f32; 2]) {
    let Some(h) = handles(o).into_iter().nth(n) else { return };
    let [x, y] = flip(o, to_local(o, p));
    let v = h.value_at(Point::new(f64::from(x), f64::from(y)));
    let PubObjectKind::Shape(s) = &mut o.kind else { return };
    let name =
        s.style.preset.clone().unwrap_or_else(|| if s.shape_kind == ShapeKind::Callout { "wedgeRoundRectCallout" } else { "roundRect" }.to_owned());
    let defaults = craft_drawingml::preset::adjust_defaults(&name);
    if s.style.adjust.len() < defaults.len() {
        let have = s.style.adjust.len();
        s.style.adjust.extend_from_slice(&defaults[have..]);
    }
    if s.style.preset.is_none() {
        s.style.preset = Some(name);
    }
    if let Some(a) = s.style.adjust.get_mut(h.index) {
        *a = v;
    }
}

// ---------------------------------------------------------------------------------------------
// Snapping
// ---------------------------------------------------------------------------------------------

/// Lines objects snap to, in page points.
#[derive(Clone, Debug, Default)]
pub struct SnapLines {
    pub x: Vec<f32>,
    pub y: Vec<f32>,
}

impl Publication {
    /// What the active page offers for lining up with, leaving `moving` out.
    pub fn snap_lines(&self, moving: &[u64]) -> SnapLines {
        let [w, h] = self.page_dims_pt();
        let mut l = SnapLines::default();
        if self.guides.snap_to_guides {
            let m = self.margins;
            l.x.extend([0.0, m.left, w / 2.0, w - m.right, w]);
            l.y.extend([0.0, m.top, h / 2.0, h - m.bottom, h]);
            let (cols, rows) = self.grid_lines();
            l.x.extend(cols);
            l.y.extend(rows);
            for g in &self.guides.custom_guides {
                match g.axis {
                    GuideAxis::Vertical => l.x.push(g.pos_pt),
                    GuideAxis::Horizontal => l.y.push(g.pos_pt),
                }
            }
            let b = self.settings.baselines;
            if b.show && b.spacing >= 4.0 {
                let mut y = m.top + b.offset;
                while y < h - m.bottom {
                    l.y.push(y);
                    y += b.spacing;
                }
            }
        }
        if self.guides.snap_to_objects {
            for o in self.objects().iter().filter(|o| o.visible && !moving.contains(&o.id)) {
                let [x, y, w, h] = object_bounds(o);
                l.x.extend([x, x + w / 2.0, x + w]);
                l.y.extend([y, y + h / 2.0, y + h]);
            }
        }
        l
    }

    /// The column and row guides inside the margins.
    pub fn grid_lines(&self) -> (Vec<f32>, Vec<f32>) {
        let [w, h] = self.page_dims_pt();
        let (m, g) = (self.margins, &self.guides);
        let lines = |n: u8, gutter: f32, start: f32, room: f32| {
            let n = f32::from(n.max(1));
            let each = (room - gutter * (n - 1.0)) / n;
            let mut out = Vec::new();
            for i in 1..n as usize {
                let at = start + i as f32 * (each + gutter);
                out.extend(if gutter > 0.0 { vec![at - gutter, at] } else { vec![at] });
            }
            out
        };
        (lines(g.columns, g.col_gutter, m.left, w - m.left - m.right), lines(g.rows, g.row_gutter, m.top, h - m.top - m.bottom))
    }
}

/// How far to move so that one of `edges` falls on one of `lines`, and that line.
pub fn snap(edges: &[f32], lines: &[f32], reach: f32) -> Option<(f32, f32)> {
    edges.iter().flat_map(|e| lines.iter().map(move |l| (l - e, *l))).filter(|(d, _)| d.abs() <= reach).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    fn shape(name: &str, rect: [f32; 4], fill: bool) -> PubObject {
        let mut o = blocks::rectangle(rect, [0; 4], [0; 4], 0.0);
        o.kind = PubObjectKind::Shape(blocks::shape(name, if fill { [1, 2, 3, 255] } else { [0; 4] }, [0, 0, 0, 255], 1.0));
        o
    }
    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    #[test]
    fn shapes_are_hit_where_they_are_drawn() {
        let e = shape("ellipse", [0.0, 0.0, 100.0, 100.0], true);
        assert!(touches(&e, [50.0, 50.0], 1.0) && !touches(&e, [3.0, 3.0], 1.0));
        let ring = shape("ellipse", [0.0, 0.0, 100.0, 100.0], false);
        assert!(!touches(&ring, [50.0, 50.0], 3.0) && touches(&ring, [1.0, 50.0], 3.0));
        let line = shape("line", [10.0, 10.0, 100.0, 0.0], false);
        assert!(touches(&line, [60.0, 12.0], 3.0) && !touches(&line, [60.0, 20.0], 3.0));
        let mut arrow = shape("rtTriangle", [0.0, 0.0, 100.0, 100.0], true);
        assert!(touches(&arrow, [10.0, 80.0], 0.0) && !touches(&arrow, [90.0, 20.0], 0.0));
        arrow.props.flip_h = true;
        assert!(touches(&arrow, [90.0, 80.0], 0.0) && !touches(&arrow, [10.0, 20.0], 0.0));
        arrow.props.flip_h = false;
        arrow.rotation_deg = 180.0;
        assert!(touches(&arrow, [90.0, 20.0], 0.0));
    }

    #[test]
    fn the_topmost_visible_object_is_hit() {
        let mut v = vec![shape("rect", [0.0, 0.0, 50.0, 50.0], true), shape("rect", [0.0, 0.0, 50.0, 50.0], true)];
        (v[0].id, v[1].id) = (1, 2);
        assert_eq!(object_at(&v, [5.0, 5.0], 1.0).unwrap().id, 2);
        v[1].visible = false;
        assert_eq!(object_at(&v, [5.0, 5.0], 1.0).unwrap().id, 1);
        assert_eq!(objects_in(&v, [-1.0, -1.0, 60.0, 60.0]), [1]);
        assert!(objects_in(&v, [10.0, 10.0, 60.0, 60.0]).is_empty());
    }

    #[test]
    fn resizing_keeps_the_opposite_side() {
        let r = [10.0, 10.0, 100.0, 50.0];
        assert_eq!(stretch(r, [-1, 0], [20.0, 99.0], Resize::default()), [30.0, 10.0, 80.0, 50.0]);
        assert_eq!(stretch(r, [1, 1], [50.0, 0.0], Resize { ratio: true, center: false }), [10.0, 10.0, 150.0, 75.0]);
        assert_eq!(stretch(r, [1, 0], [10.0, 0.0], Resize { ratio: false, center: true }), [0.0, 10.0, 120.0, 50.0]);
        assert_eq!(stretch(r, [1, 1], [-500.0, -500.0], Resize::default())[2], 1.0, "never inside out");
        // Turned a quarter: dragging down on the page is dragging right in the object.
        let before = shape("rect", r, true);
        let mut o = PubObject { rotation_deg: 90.0, ..before };
        let fixed = to_page(&o, [0.0, 0.0]);
        o.rect_pt = resize_turned(r, 90.0, [1, 1], [0.0, 40.0], Resize::default());
        assert!((o.rect_pt[2] - 140.0).abs() < 0.01 && (o.rect_pt[3] - 50.0).abs() < 0.01, "{:?}", o.rect_pt);
        let now = to_page(&o, [0.0, 0.0]);
        assert!((now[0] - fixed[0]).abs() < 0.01 && (now[1] - fixed[1]).abs() < 0.01, "the far corner did not move");
        assert!(close(resize_turned(r, 0.0, [1, 0], [5.0, 0.0], Resize::default()), [10.0, 10.0, 105.0, 50.0]));
    }

    #[test]
    fn yellow_handles_follow_the_pointer() {
        for flipped in [false, true] {
            let mut o = shape("roundRect", [0.0, 0.0, 100.0, 100.0], true);
            o.props.flip_h = flipped;
            o.rotation_deg = 30.0;
            let (_, at) = adjust_handles(&o)[0];
            let to = [at[0] + if flipped { -8.0 } else { 8.0 }, at[1] + 4.0];
            drag_adjust(&mut o, 0, to);
            let (_, now) = adjust_handles(&o)[0];
            assert!((now[0] - at[0]).abs() > 2.0, "it moved");
            let PubObjectKind::Shape(s) = &o.kind else { unreachable!() };
            assert!(s.style.adjust[0] > 16_667.0);
        }
    }

    #[test]
    fn table_cells_and_borders() {
        let mut t = TableData { rows: 2, cols: 2, cells: vec![vec![String::new(); 2]; 2], ..TableData::empty() };
        let size = [100.0, 40.0];
        assert_eq!(cell_at(&t, size, [60.0, 30.0]), Some((1, 1)));
        assert_eq!(cell_at(&t, size, [160.0, 30.0]), None);
        assert_eq!(border_at(&t, size, [51.0, 10.0], 3.0), Some(Border::Column(1)));
        move_border(&mut t, size, Border::Column(1), 80.0);
        assert!(close(cell_rect(&t, size, 0, 0).unwrap(), [0.0, 0.0, 80.0, 20.0]));
        move_border(&mut t, size, Border::Column(1), 500.0);
        assert!(cell_rect(&t, size, 0, 1).unwrap()[2] > 0.0);
        t.merge_cells(0, 0, 0, 1);
        assert_eq!(cell_at(&t, size, [99.0, 5.0]), Some((0, 0)));
    }

    #[test]
    fn snapping_picks_the_nearest_line() {
        assert_eq!(snap(&[10.0, 50.0], &[12.0, 49.0, 100.0], 4.0), Some((-1.0, 49.0)));
        assert_eq!(snap(&[10.0], &[20.0], 4.0), None);
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        d.guides.columns = 2;
        d.guides.col_gutter = 12.0;
        assert_eq!(d.grid_lines().0.len(), 2);
        let id = d.insert(blocks::rectangle([123.0, 0.0, 10.0, 10.0], [0; 4], [0; 4], 0.0));
        assert!(d.snap_lines(&[]).x.contains(&123.0) && !d.snap_lines(&[id]).x.contains(&123.0));
    }
}
