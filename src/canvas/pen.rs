//! Drawing curves, freeforms and scribbles; moving the points of an outline; and the ends of
//! connectors.

use egui::{Color32, Key, Modifiers, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};
use pubcraft_core::model::*;
use pubcraft_core::outline::{self, Grip, PathNode, Points, Route};

use super::{Drag, GRAB, Map, Tool};
use crate::app::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pen {
    Curve,
    Freeform,
    Scribble,
}

impl Pen {
    /// With its name in the shape gallery.
    pub const ALL: [(Self, &'static str, &'static str); 3] =
        [(Self::Curve, "curve", "Curve"), (Self::Freeform, "freeform", "Freeform"), (Self::Scribble, "scribble", "Scribble")];

    /// What its button shows, in a box 1 by 1.
    pub fn sample(self) -> (Vec<PathNode>, bool) {
        let p = |v: &[[f32; 2]]| v.to_vec();
        match self {
            Self::Curve => (outline::smooth(&p(&[[0.0, 1.0], [0.3, 0.1], [0.65, 0.9], [1.0, 0.0]]), false), false),
            Self::Freeform => {
                let v = [[0.0, 0.35], [0.45, 0.0], [0.55, 0.4], [1.0, 0.3], [0.75, 1.0], [0.2, 0.9]];
                (v.iter().map(|q| PathNode::corner(*q)).collect(), true)
            }
            Self::Scribble => {
                (outline::smooth(&p(&[[0.0, 0.6], [0.2, 0.1], [0.3, 0.9], [0.5, 0.2], [0.6, 0.8], [0.8, 0.1], [1.0, 0.7]]), false), false)
            }
        }
    }
}

/// The points drawn so far: where, and whether by dragging.
pub type Drawn = Vec<([f32; 2], bool)>;

/// The object whose points are shown, and the point that was clicked last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointEdit {
    pub id: u64,
    pub which: Points,
    pub node: Option<usize>,
}

impl App {
    /// Draw what was picked in the shape gallery.
    pub fn shape_tool(&mut self, name: &'static str) {
        self.view.pen.clear();
        self.tool = Pen::ALL.iter().find(|p| p.1 == name).map_or(Tool::Shape(name), |p| Tool::Pen(p.0));
    }

    pub fn edit_points(&mut self, which: Points) {
        let Some(o) = self.s.selected().filter(|o| !o.locked && outline::has_points(o, which)) else { return };
        let id = o.id;
        if self.view.points.take().is_some_and(|p| p.id == id && p.which == which) {
            return;
        }
        self.view.crop = false;
        let label = if which == Points::Wrap { "Edit Wrap Points" } else { "Edit Points" };
        self.s.update(label, |o| outline::start_points(o, which));
        self.view.points = Some(PointEdit { id, which, node: None });
        self.say("Drag a point to move it, or the line to add one. Delete takes a point out. Esc ends it.");
    }

    /// Is something being drawn or are points being edited, so that keys belong to it?
    pub fn pen_key(&mut self, key: Key) -> bool {
        if matches!(self.tool, Tool::Pen(_)) && !self.view.pen.is_empty() {
            match key {
                Key::Enter => self.finish_pen(false),
                Key::Backspace | Key::Delete => {
                    self.view.pen.pop();
                    while self.view.pen.last().is_some_and(|p| p.1) {
                        self.view.pen.pop();
                    }
                }
                _ => return false,
            }
            return true;
        }
        let Some(PointEdit { id, which, node: Some(i) }) = self.view.points else { return false };
        if !matches!(key, Key::Backspace | Key::Delete) {
            return false;
        }
        self.s.change("Delete Point", |m| m.doc.find_object_mut(id).is_some_and(|o| outline::remove_point(o, which, i)));
        if let Some(p) = &mut self.view.points {
            p.node = None;
        }
        true
    }

    pub(super) fn pen_escape(&mut self) -> bool {
        if !self.view.pen.is_empty() {
            self.view.pen.clear();
            return true;
        }
        self.view.points.take().is_some()
    }

    pub(super) fn press_pen(&mut self, pen: Pen, p: [f32; 2], count: u32) {
        let near = 8.0 / self.view.zoom;
        let first = self.view.pen.first().map(|f| f.0);
        let closes = first.is_some_and(|f| (f[0] - p[0]).hypot(f[1] - p[1]) < near) && self.view.pen.iter().filter(|q| !q.1).count() > 2;
        if closes {
            return self.finish_pen(true);
        }
        if count > 1 && self.view.pen.len() > 1 {
            return self.finish_pen(false);
        }
        self.view.pen.push((p, false));
        if pen != Pen::Curve {
            self.view.drag = Some(Drag::Scribble);
        }
    }

    pub(super) fn drag_pen(&mut self, p: [f32; 2]) {
        let step = 2.0 / self.view.zoom;
        if self.view.pen.len() < 20_000 && self.view.pen.last().is_some_and(|l| (l.0[0] - p[0]).hypot(l.0[1] - p[1]) > step) {
            self.view.pen.push((p, true));
        }
    }

    pub(super) fn release_pen(&mut self) {
        if self.tool == Tool::Pen(Pen::Scribble) {
            self.finish_pen(false);
        } else if let Some(last) = self.view.pen.last_mut() {
            // The end of a drag is a corner the next line starts from.
            last.1 = false;
        }
    }

    fn finish_pen(&mut self, closed: bool) {
        let Tool::Pen(pen) = std::mem::replace(&mut self.tool, Tool::Select) else { return };
        let drawn = std::mem::take(&mut self.view.pen);
        let fine = 1.2 / self.view.zoom;
        let mut points: Vec<[f32; 2]> = Vec::new();
        let mut run: Vec<[f32; 2]> = Vec::new();
        for (p, dragged) in drawn {
            run.push(p);
            if !dragged {
                points.extend(outline::simplify(&run, fine));
                run = vec![p];
            }
        }
        points.extend(outline::simplify(&run, fine));
        points.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.3);
        if pen == Pen::Scribble && points.len() > 3 {
            // Coming back to where it began closes it.
            let (a, b) = (points[0], points[points.len() - 1]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) < 8.0 / self.view.zoom {
                points.pop();
                return self.add_freeform(&outline::smooth(&points, true), true);
            }
        }
        let nodes = if pen == Pen::Freeform { points.iter().map(|p| PathNode::corner(*p)).collect() } else { outline::smooth(&points, closed) };
        self.add_freeform(&nodes, closed);
    }

    fn add_freeform(&mut self, nodes: &[PathNode], closed: bool) {
        let b = outline::bounds(nodes, closed);
        if b.width().max(b.height()) < 2.0 {
            return;
        }
        if let Some(o) = self.s.doc.new_freeform(nodes, closed) {
            self.s.add_at("Freeform", o);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Points
    // -----------------------------------------------------------------------------------------

    /// The points being edited, if their object is still the selected one.
    fn points_now(&self) -> Option<(PointEdit, Vec<PathNode>)> {
        let e = self.view.points?;
        let o = self.s.selected().filter(|o| o.id == e.id)?;
        Some((e, outline::page_points(o, e.which).0))
    }

    /// Whether the press was on a point or the line between two.
    pub(super) fn press_point(&mut self, at: Pos2, p: [f32; 2], m: Modifiers) -> bool {
        let Some((e, nodes)) = self.points_now() else {
            self.view.points = None;
            return false;
        };
        let map = self.view.map;
        let hit = |q: [f32; 2]| (map.screen(q) - at).length() <= GRAB + 2.0;
        let mut grip = None;
        if let Some(i) = e.node
            && let Some(n) = nodes.get(i)
        {
            let sides = [(n.before, Grip::Before(i)), (n.after, Grip::After(i))];
            grip = sides.into_iter().find(|(q, _)| q.is_some_and(hit)).map(|s| s.1);
        }
        let grip = grip.or_else(|| nodes.iter().position(|n| hit(n.at)).map(Grip::Node));
        if let Some(Grip::Node(i)) = grip
            && m.command
        {
            self.s.change("Delete Point", |s| s.doc.find_object_mut(e.id).is_some_and(|o| outline::remove_point(o, e.which, i)));
            self.view.points = Some(PointEdit { node: None, ..e });
            return true;
        }
        let grip = match grip {
            Some(g) => {
                self.s.begin("Move Point");
                g
            }
            None => {
                self.s.begin("Add Point");
                let reach = (GRAB + 1.0) / self.view.zoom;
                match self.s.doc.find_object_mut(e.id).and_then(|o| outline::add_point(o, e.which, p, reach)) {
                    Some(i) => {
                        self.s.touch();
                        Grip::Node(i)
                    }
                    None => {
                        self.s.finish();
                        self.view.points = None;
                        return false;
                    }
                }
            }
        };
        let (Grip::Node(i) | Grip::Before(i) | Grip::After(i)) = grip;
        self.view.points = Some(PointEdit { node: Some(i), ..e });
        self.view.drag = Some(Drag::Point(e.id, e.which, grip));
        true
    }

    pub fn smooth_point(&mut self, on: bool) {
        let Some(PointEdit { id, which: Points::Outline, node: Some(i) }) = self.view.points else { return };
        self.s.change(if on { "Smooth Point" } else { "Corner Point" }, |m| {
            if let Some(o) = m.doc.find_object_mut(id) {
                outline::set_smooth(o, i, on);
            }
        });
    }

    // -----------------------------------------------------------------------------------------
    // Connectors
    // -----------------------------------------------------------------------------------------

    /// Whether the press was on an end of the selected connector.
    pub(super) fn press_end(&mut self, at: Pos2) -> bool {
        let Some(o) = self.s.selected().filter(|o| !o.locked && outline::connector(o).is_some()) else { return false };
        let (id, map) = (o.id, self.view.map);
        let Some(ends) = outline::ends(o) else { return false };
        let Some(n) = (0..2).rev().find(|i| (map.screen(ends[*i]) - at).length() <= GRAB + 2.0) else { return false };
        self.s.begin("Move Connector");
        self.view.drag = Some(Drag::End(id, n));
        true
    }

    /// Move end `n` of connector `id` to `p`, or onto a connection point near it.
    pub(super) fn drag_end(&mut self, id: u64, n: usize, p: [f32; 2], free: bool) {
        let reach = if free { 0.0 } else { 10.0 / self.view.zoom };
        let found = outline::site_near(self.s.doc.objects(), p, reach, Some(id));
        let Some(mut o) = self.s.doc.find_object(id).cloned() else { return };
        let Some(mut ends) = outline::ends(&o) else { return };
        ends[n] = found.map_or(p, |f| f.1);
        if let PubObjectKind::Shape(s) = &mut o.kind
            && let Some(c) = &mut s.style.connector
        {
            *if n == 0 { &mut c.start } else { &mut c.end } = found.map(|f| f.0);
        }
        outline::lay_connector(self.s.doc.objects(), &mut o, ends);
        if let Some(to) = self.s.doc.find_object_mut(id) {
            *to = o;
        }
        self.s.touch();
    }

    pub(super) fn add_connector(&mut self, name: &str, route: Route, a: [f32; 2], b: [f32; 2]) {
        let reach = 10.0 / self.view.zoom;
        let find = |p| outline::site_near(self.s.doc.objects(), p, reach, None);
        let (from, to) = (find(a), find(b).filter(|t| Some(t.0) != find(a).map(|f| f.0)));
        let ends = [from.map_or(a, |f| f.1), to.map_or(b, |t| t.1)];
        let mut o = self.s.doc.new_connector(route, ends, [from.map(|f| f.0), to.map(|t| t.0)]);
        if let PubObjectKind::Shape(s) = &mut o.kind
            && name == "straightConnector1"
        {
            s.style.arrow_end = ArrowHead::Triangle;
        }
        self.s.add_at("Connector", o);
    }

    // -----------------------------------------------------------------------------------------
    // Painting
    // -----------------------------------------------------------------------------------------

    pub(super) fn paint_pen(&self, painter: &Painter, map: &Map) {
        let accent = self.theme.accent;
        let pointer = self.ctx.input(|i| i.pointer.hover_pos());
        let joins = matches!(self.tool, Tool::Shape(n) if outline::route_of(n).is_some()) || matches!(self.view.drag, Some(Drag::End(..)));
        if joins && let Some(at) = pointer {
            // Where a connector can be joined to what is near the pointer.
            for o in self.s.doc.objects().iter().filter(|o| o.visible) {
                let [x, y, w, h] = pubcraft_core::render::object_bounds(o);
                if map.rect([x, y, w, h]).expand(24.0).contains(at) {
                    for (q, _) in outline::sites(o) {
                        let q = map.screen(q);
                        let on = (q - at).length() < 10.0;
                        painter.circle(q, if on { 5.0 } else { 3.5 }, if on { accent } else { Color32::GRAY }, Stroke::new(1.0, Color32::WHITE));
                    }
                }
            }
        }
        if let Tool::Pen(pen) = self.tool
            && let Some(first) = self.view.pen.first()
        {
            let mut pts: Vec<[f32; 2]> = self.view.pen.iter().map(|p| p.0).collect();
            if self.view.drag.is_none() {
                pts.extend(pointer.map(|p| map.page(p)));
            }
            let nodes = if pen == Pen::Freeform { pts.iter().map(|p| PathNode::corner(*p)).collect() } else { outline::smooth(&pts, false) };
            paint_path(painter, map, &nodes, false, Stroke::new(1.5, accent));
            if self.view.pen.len() > 2 {
                painter.circle(map.screen(first.0), 4.0, Color32::WHITE, Stroke::new(1.0, accent));
            }
        }
        if let Some((e, nodes)) = self.points_now() {
            let line = if e.which == Points::Wrap { Color32::from_rgb(210, 60, 50) } else { accent };
            paint_path(painter, map, &nodes, e.which == Points::Wrap || self.closed_now(e), Stroke::new(1.0, line));
            for (i, n) in nodes.iter().enumerate() {
                let p = map.screen(n.at);
                if e.node == Some(i) {
                    for h in [n.before, n.after].into_iter().flatten().map(|h| map.screen(h)) {
                        painter.line_segment([p, h], Stroke::new(1.0, accent));
                        painter.rect(Rect::from_center_size(h, vec2(6.0, 6.0)), 0.0, Color32::WHITE, Stroke::new(1.0, accent), StrokeKind::Middle);
                    }
                }
                let fill = if e.node == Some(i) { accent } else { Color32::BLACK };
                painter.rect(Rect::from_center_size(p, vec2(6.0, 6.0)), 0.0, fill, Stroke::new(1.0, Color32::WHITE), StrokeKind::Outside);
            }
        }
        if let Some(o) = self.s.selected()
            && let (Some(c), Some(ends)) = (outline::connector(o), outline::ends(o))
        {
            for (p, glue) in ends.into_iter().zip([c.start, c.end]) {
                let fill = if glue.is_some() { Color32::from_rgb(70, 170, 80) } else { Color32::WHITE };
                painter.circle(map.screen(p), 4.5, fill, Stroke::new(1.0, accent));
            }
        }
    }

    fn closed_now(&self, e: PointEdit) -> bool {
        self.s.selected().is_some_and(|o| outline::page_points(o, e.which).1)
    }
}

fn paint_path(painter: &Painter, map: &Map, nodes: &[PathNode], closed: bool, s: Stroke) {
    if nodes.len() < 2 {
        return;
    }
    let mut pairs: Vec<(PathNode, PathNode)> = nodes.windows(2).map(|w| (w[0], w[1])).collect();
    if closed {
        pairs.push((nodes[nodes.len() - 1], nodes[0]));
    }
    for (a, b) in pairs {
        let p = [a.at, a.after.unwrap_or(a.at), b.before.unwrap_or(b.at), b.at].map(|q| map.screen(q));
        if a.after.is_none() && b.before.is_none() {
            painter.line_segment([p[0], p[3]], s);
        } else {
            painter.add(Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke(p, false, Color32::TRANSPARENT, s)));
        }
    }
}
