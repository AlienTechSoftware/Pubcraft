//! The page being worked on: drawing it, the rulers and guides, and everything the pointer and
//! the keyboard do to it.

mod pen;

use std::collections::HashMap;

use craft_ui::ime::{Composer, Edit};
use egui::{
    Align2, Color32, CursorIcon, EventFilter, FontId, Id, Key, Modifiers, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};
use pubcraft_core::editor::Move;
use pubcraft_core::hit::{self, Border, Resize, Side, SnapLines};
use pubcraft_core::model::*;
use pubcraft_core::model::{PT_PER_CM, PT_PER_INCH};
use pubcraft_core::ops::text_of;
use pubcraft_core::outline::{self, Grip, Points};
use pubcraft_core::raster::Target;
use pubcraft_core::render::{RenderOptions, Renderer, object_bounds, object_outline};

use crate::app::App;
use crate::commands as cmd;
use crate::files::Purpose;
use crate::lang::{tr, trf};
use crate::pictures::image_of;
use crate::theme::ThemeTokens;
pub use pen::{Pen, PointEdit};

const RULER: f32 = 18.0;
/// Screen points per point at 100%.
const FULL: f32 = 96.0 / 72.0;
const GRAB: f32 = 5.0;
const SNAP: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Select,
    TextBox,
    PictureFrame,
    Shape(&'static str),
    Pen(Pen),
    /// Linking this box to the one clicked next.
    Link(u64),
    Painter {
        keep: bool,
    },
    /// The colour clicked in this picture becomes transparent.
    ClearColor(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    Page,
    Width,
    Percent(f32),
    Area([f32; 4]),
}

/// Where a page is on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Map {
    pub origin: Pos2,
    pub z: f32,
}

impl Map {
    pub fn screen(&self, p: [f32; 2]) -> Pos2 {
        self.origin + vec2(p[0], p[1]) * self.z
    }
    pub fn page(&self, p: Pos2) -> [f32; 2] {
        let v = (p - self.origin) / self.z;
        [v.x, v.y]
    }
    pub fn rect(&self, r: [f32; 4]) -> Rect {
        Rect::from_min_size(self.screen([r[0], r[1]]), vec2(r[2], r[3]) * self.z)
    }
}

enum Drag {
    Pan,
    Marquee {
        from: Pos2,
        add: bool,
    },
    Draw {
        from: [f32; 2],
    },
    Move {
        from: [f32; 2],
        start: Vec<PubObject>,
        bounds: [f32; 4],
        lines: SnapLines,
        moving: bool,
        inside: Option<u64>,
    },
    Resize {
        side: Side,
        from: [f32; 2],
        start: Vec<PubObject>,
        bounds: [f32; 4],
        lines: SnapLines,
    },
    Crop {
        side: Side,
        from: [f32; 2],
        start: Box<PubObject>,
    },
    Rotate {
        center: [f32; 2],
        from: f32,
        start: Vec<PubObject>,
    },
    Adjust(u64, usize),
    Text,
    Cells {
        id: u64,
        from: (usize, usize),
    },
    Border(u64, Border),
    Guide {
        index: usize,
    },
    /// A freeform drawn by dragging.
    Scribble,
    Point(u64, Points, Grip),
    /// One end of a connector.
    End(u64, usize),
}

struct Drawn {
    version: (u64, u64),
    region: [f32; 4],
    scale: f32,
    tex: TextureHandle,
}

#[derive(Clone, Copy, PartialEq)]
enum Badge {
    Overflow(u64),
    Go(u64),
}

pub struct Misspelled {
    pub range: (usize, usize),
    pub word: String,
    pub suggestions: Vec<String>,
    /// The language it was checked in.
    pub lang: String,
}

pub struct View {
    /// Screen points per page point.
    pub zoom: f32,
    interface_scale: f32,
    pan: Vec2,
    want: Option<Zoom>,
    rect: Rect,
    pub map: Map,
    drag: Option<Drag>,
    /// The pointer on the page.
    pub cursor: Option<[f32; 2]>,
    snapped: [Option<f32>; 2],
    drawn: HashMap<u64, Drawn>,
    badges: Vec<(Rect, Badge)>,
    press: (f64, Pos2, u32),
    zoomed_at: f64,
    changed: (u64, f64),
    /// Handles move the picture's cropping instead of its frame.
    pub crop: bool,
    /// What is being drawn with a pen.
    pen: pen::Drawn,
    pub points: Option<PointEdit>,
    pub paste_plain: bool,
    /// Scroll to the caret at the next frame.
    pub show_caret: bool,
    pub composer: Composer,
    pub misspelled: Option<Misspelled>,
    blink: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            interface_scale: 1.0,
            pan: Vec2::ZERO,
            want: Some(Zoom::Page),
            rect: Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)),
            map: Map { origin: Pos2::ZERO, z: 1.0 },
            drag: None,
            cursor: None,
            snapped: [None; 2],
            drawn: HashMap::new(),
            badges: Vec::new(),
            press: (f64::NEG_INFINITY, Pos2::ZERO, 0),
            zoomed_at: f64::NEG_INFINITY,
            changed: (0, 0.0),
            crop: false,
            pen: Vec::new(),
            points: None,
            paste_plain: false,
            show_caret: false,
            composer: Composer::new(),
            misspelled: None,
            blink: 0.0,
        }
    }
}

fn canvas_id() -> Id {
    Id::unique("pubcraft_canvas")
}

/// The pages shown together with the active one.
pub fn spread(doc: &Publication) -> Vec<usize> {
    let at = doc.active_page.min(doc.pages.len().saturating_sub(1));
    if !doc.two_page_spread || doc.editing_master || at == 0 {
        return vec![at];
    }
    let first = (at - 1) / 2 * 2 + 1;
    (first..(first + 2).min(doc.pages.len())).collect()
}

impl View {
    pub fn reset(&mut self) {
        let composer = std::mem::take(&mut self.composer);
        *self = Self { composer, rect: self.rect, interface_scale: self.interface_scale, ..Self::default() };
    }

    pub fn zoom_to(&mut self, z: Zoom) {
        self.want = Some(z);
    }

    pub fn set_interface_scale(&mut self, scale: f32) {
        let ratio = self.interface_scale / scale;
        self.zoom *= ratio;
        self.pan *= ratio;
        self.interface_scale = scale;
    }

    pub fn percent(&self) -> f32 {
        self.zoom * self.interface_scale / FULL * 100.0
    }

    pub fn zoom_step(&mut self, up: bool) {
        const STEPS: [f32; 14] = [10.0, 25.0, 33.0, 50.0, 66.0, 75.0, 100.0, 125.0, 150.0, 200.0, 300.0, 400.0, 600.0, 800.0];
        let now = self.percent();
        let next = if up { STEPS.iter().find(|s| **s > now + 0.5) } else { STEPS.iter().rev().find(|s| **s < now - 0.5) };
        if let Some(n) = next {
            self.want = Some(Zoom::Percent(*n));
        }
    }

    /// The part of the page on screen, in page points.
    pub fn visible_page(&self) -> Option<[f32; 4]> {
        let (a, b) = (self.map.page(self.rect.min), self.map.page(self.rect.max));
        (b[0] > a[0] && b[1] > a[1]).then(|| [a[0], a[1], b[0] - a[0], b[1] - a[1]])
    }

    /// Whether the publication has been left alone for a moment.
    pub fn settled(&mut self, revision: u64, now: f64) -> bool {
        if self.changed.0 != revision {
            self.changed = (revision, now);
        }
        now - self.changed.1 > 0.35
    }

    fn place(&mut self, doc: &Publication) {
        let [pw, ph] = doc.page_dims_pt();
        let shown = spread(doc);
        let total = pw * shown.len() as f32;
        let r = self.rect;
        let full = FULL / self.interface_scale;
        let set = |v: &mut Self, z: f32| v.zoom = z.clamp(0.05 * full, 16.0 * full);
        match self.want.take() {
            Some(Zoom::Page) => {
                set(self, ((r.width() - 56.0) / total).min((r.height() - 48.0) / ph));
                self.pan = Vec2::ZERO;
            }
            Some(Zoom::Width) => {
                set(self, (r.width() - 56.0) / total);
                self.pan = Vec2::ZERO;
            }
            Some(Zoom::Percent(p)) => {
                let mid = self.map.page(r.center());
                set(self, p / 100.0 * full);
                self.center_on(doc, mid);
            }
            Some(Zoom::Area(b)) => {
                set(self, ((r.width() - 80.0) / b[2].max(8.0)).min((r.height() - 80.0) / b[3].max(8.0)).min(8.0 * full));
                self.center_on(doc, [b[0] + b[2] / 2.0, b[1] + b[3] / 2.0]);
            }
            None => {}
        }
        // Keep a little of the page in sight.
        let o = self.base(doc) + self.pan;
        let nth = shown.iter().position(|i| *i == doc.active_page).unwrap_or(0) as f32;
        let left = o.x - nth * pw * self.zoom;
        let keep = 60.0;
        self.pan.x += (r.left() + keep - (left + total * self.zoom)).max(0.0) + (r.right() - keep - left).min(0.0);
        self.pan.y += (r.top() + keep - (o.y + ph * self.zoom)).max(0.0) + (r.bottom() - keep - o.y).min(0.0);
        self.map = Map { origin: self.base(doc) + self.pan, z: self.zoom };
    }

    /// Where the active page starts when nothing is scrolled.
    fn base(&self, doc: &Publication) -> Pos2 {
        let [pw, ph] = doc.page_dims_pt();
        let shown = spread(doc);
        let nth = shown.iter().position(|i| *i == doc.active_page).unwrap_or(0) as f32;
        let (w, h) = (pw * shown.len() as f32 * self.zoom, ph * self.zoom);
        let y = if h + 48.0 < self.rect.height() { (self.rect.height() - h) / 2.0 } else { 24.0 };
        pos2(self.rect.center().x - w / 2.0 + nth * pw * self.zoom, self.rect.top() + y)
    }

    fn center_on(&mut self, doc: &Publication, p: [f32; 2]) {
        self.pan = self.rect.center() - (self.base(doc) + vec2(p[0], p[1]) * self.zoom);
    }

    /// Scroll just enough to show a point of the page.
    fn keep_in_view(&mut self, p: [f32; 2]) {
        let (s, r) = (self.map.screen(p), self.rect.shrink(20.0));
        let by = vec2((r.left() - s.x).max(0.0) + (r.right() - s.x).min(0.0), (r.top() - s.y).max(0.0) + (r.bottom() - s.y).min(0.0));
        self.pan += by;
        self.map.origin += by;
    }
}

fn near_edge(o: &PubObject, p: [f32; 2], slack: f32) -> bool {
    let [x, y] = hit::to_local(o, p);
    let [_, _, w, h] = o.rect_pt;
    let sx = slack.min(w / 4.0);
    let sy = slack.min(h / 4.0);
    x < sx || y < sy || x > w - sx || y > h - sy
}

fn handle_spots(objects: &[&PubObject], map: &Map) -> Vec<(Side, Pos2)> {
    let spot = |s: Side| match objects {
        [o] => map.screen(hit::to_page(o, hit::handle_point([0.0, 0.0, o.rect_pt[2], o.rect_pt[3]], s))),
        _ => map.screen(hit::handle_point(around(objects), s)),
    };
    let small = match objects {
        [o] => [o.rect_pt[2] * map.z < 24.0, o.rect_pt[3] * map.z < 24.0],
        _ => [false; 2],
    };
    hit::HANDLES
        .into_iter()
        // Middle handles of a thin object would cover its corners.
        .filter(|s| !(s[0] == 0 && small[0]) && !(s[1] == 0 && small[1]))
        .map(|s| (s, spot(s)))
        .collect()
}

fn around(objects: &[&PubObject]) -> [f32; 4] {
    objects
        .iter()
        .map(|o| object_bounds(o))
        .reduce(|a, b| {
            let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
            [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
        })
        .unwrap_or([0.0; 4])
}

fn rotate_spot(objects: &[&PubObject], map: &Map) -> Pos2 {
    let (top, mid) = match objects {
        [o] => (hit::to_page(o, [o.rect_pt[2] / 2.0, 0.0]), hit::to_page(o, [o.rect_pt[2] / 2.0, o.rect_pt[3] / 2.0])),
        _ => {
            let b = around(objects);
            ([b[0] + b[2] / 2.0, b[1]], [b[0] + b[2] / 2.0, b[1] + b[3] / 2.0])
        }
    };
    let (t, m) = (map.screen(top), map.screen(mid));
    let up = if (t - m).length() > 0.5 {
        (t - m).normalized()
    } else {
        let turn = objects.first().map_or(0.0, |o| o.rotation_deg.to_radians());
        vec2(turn.sin(), -turn.cos())
    };
    t + up * 20.0
}

fn resize_cursor(side: Side, degrees: f32) -> CursorIcon {
    let a = f32::from(side[1]).atan2(f32::from(side[0])).to_degrees() + degrees;
    match ((a / 45.0).round() as i32).rem_euclid(4) {
        0 => CursorIcon::ResizeHorizontal,
        1 => CursorIcon::ResizeNwSe,
        2 => CursorIcon::ResizeVertical,
        _ => CursorIcon::ResizeNeSw,
    }
}

/// Crop a picture by dragging `side` by `d` on the page. What stays in the frame stays where it
/// is on the page.
fn crop(o: &PubObject, side: Side, d: [f32; 2]) -> PubObject {
    let mut out = o.clone();
    let PubObjectKind::Picture(p) = &o.kind else { return out };
    let [l, t, r, b] = pubcraft_core::picture::clean_crop(p.edit.crop);
    let [_, _, w, h] = o.rect_pt;
    let full = [w / (1.0 - l - r).max(0.01), h / (1.0 - t - b).max(0.01)];
    let wanted = hit::resize_turned(o.rect_pt, o.rotation_deg, side, d, Resize::default());
    let (dw, dh) = ((wanted[2] - w) / full[0], (wanted[3] - h) / full[1]);
    let take = |now: f32, other: f32, by: f32| (now - by).clamp(0.0, (0.98 - other).max(0.0));
    let (hl, hr) = if o.props.flip_h { (side[0] > 0, side[0] < 0) } else { (side[0] < 0, side[0] > 0) };
    let (vt, vb) = if o.props.flip_v { (side[1] > 0, side[1] < 0) } else { (side[1] < 0, side[1] > 0) };
    let new = [
        if hl { take(l, r, dw) } else { l },
        if vt { take(t, b, dh) } else { t },
        if hr { take(r, l, dw) } else { r },
        if vb { take(b, t, dh) } else { b },
    ];
    let size = [full[0] * (1.0 - new[0] - new[2]), full[1] * (1.0 - new[1] - new[3])];
    let grow = [f32::from(side[0]) * (size[0] - w), f32::from(side[1]) * (size[1] - h)];
    let (sin, cos) = o.rotation_deg.to_radians().sin_cos();
    let on_page = [grow[0] * cos - grow[1] * sin, grow[0] * sin + grow[1] * cos];
    out.rect_pt = hit::resize_turned(o.rect_pt, o.rotation_deg, side, on_page, Resize::default());
    if let PubObjectKind::Picture(p) = &mut out.kind {
        p.edit.crop = new;
    }
    out
}

impl App {
    fn put_back(&mut self, start: &[PubObject]) {
        let list = self.s.doc.objects_mut().into_iter().flatten();
        for o in list {
            if let Some(s) = start.iter().find(|s| s.id == o.id) {
                o.clone_from(s);
            }
        }
    }

    fn picked(&self) -> Vec<&PubObject> {
        self.s.selected_objects().collect()
    }

    /// Open what a double click on the selected object opens.
    pub fn edit_special(&mut self) {
        let Some(o) = self.s.selected() else { return };
        let id = o.id;
        match &o.kind {
            PubObjectKind::Picture(p) if p.image_png.is_none() => self.ask_file(Purpose::ChangePicture(id)),
            PubObjectKind::Picture(_) => self.view.crop = !self.view.crop,
            PubObjectKind::WordArt(w) => self.dialogs.push(crate::dialogs::Dialog::WordArt { id, text: w.text.clone() }),
            PubObjectKind::BuildingBlock(b) => self.dialogs.push(crate::dialogs::Dialog::Block { id, title: b.title.clone(), body: b.body.clone() }),
            _ => {
                self.s.start_editing(id, None);
            }
        }
    }

    pub fn arm_drawing(&mut self, tool: Tool) {
        self.tool = if self.tool == tool { Tool::Select } else { tool };
        self.s.stop_editing();
        self.ctx.memory_mut(|m| m.request_focus(canvas_id()));
    }

    pub fn show_canvas(&mut self, ui: &mut Ui, edits: Vec<Edit>) {
        let full = ui.available_rect_before_wrap();
        let edge = if self.prefs.show_rulers { RULER } else { 0.0 };
        let area = Rect::from_min_max(full.min + vec2(edge, edge), full.max);
        if area.width() < 20.0 || area.height() < 20.0 {
            return;
        }
        let ctx = self.ctx.clone();
        self.view.rect = area;
        self.view.place(&self.s.doc);
        let resp = ui.interact(area, canvas_id(), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Page"));
        // The page has the keyboard whenever no field does.
        if resp.clicked() || resp.is_pointer_button_down_on() || ctx.memory(|m| m.focused().is_none()) {
            resp.request_focus();
        }
        ctx.memory_mut(|m| {
            m.set_focus_lock_filter(canvas_id(), EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true });
        });
        if self.view.crop && !matches!(self.s.selected().map(|o| &o.kind), Some(PubObjectKind::Picture(_))) {
            self.view.crop = false;
        }
        if self.view.points.is_some_and(|p| self.s.selection != [p.id]) {
            self.view.points = None;
        }

        self.wheel(&resp);
        let mine = self.dialogs.iter().all(crate::dialogs::Dialog::lets_keys_through) && !ctx.text_edit_focused();
        if mine {
            // Asked first: the Escape that ends the editing must not also drop the selection.
            let editing = self.s.edit.is_some();
            self.type_edits(edits);
            self.other_keys(editing);
        }
        self.pointer(ui, &resp);
        if self.prefs.show_rulers {
            self.ruler_drag(ui, full);
        }
        if std::mem::take(&mut self.view.show_caret)
            && let Some([a, b]) = self.s.text_view().and_then(|v| v.caret(self.s.edit.as_ref()?.ed.caret))
        {
            self.view.keep_in_view(a);
            self.view.keep_in_view(b);
        }
        self.view.place(&self.s.doc);
        self.paint(ui, area);
        self.announce(ui, canvas_id(), area);
        if self.prefs.show_rulers {
            paint_rulers(
                &ui.painter().with_clip_rect(full),
                full,
                RULER,
                self.view.map.origin,
                self.s.doc.page_dims_pt(),
                self.view.zoom,
                self.prefs.unit,
                self.view.cursor.map(|p| pos2(p[0], p[1])),
                &self.theme,
            );
        }
        self.context_menu(&resp);
    }

    fn wheel(&mut self, resp: &Response) {
        if !resp.contains_pointer() {
            return;
        }
        let (scroll, zoom, at, now) = self.ctx.input(|i| (i.smooth_scroll_delta(), i.zoom_delta(), i.pointer.hover_pos(), i.time));
        if (zoom - 1.0).abs() > 1e-4 {
            let at = at.unwrap_or(resp.rect.center());
            let p = self.view.map.page(at);
            let full = FULL / self.view.interface_scale;
            self.view.zoom = (self.view.zoom * zoom).clamp(0.1 * full, 8.0 * full);
            self.view.pan = at - (self.view.base(&self.s.doc) + vec2(p[0], p[1]) * self.view.zoom);
            self.view.zoomed_at = now;
        } else if scroll != Vec2::ZERO {
            self.view.pan += scroll;
        }
        self.view.place(&self.s.doc);
    }

    // -----------------------------------------------------------------------------------------
    // Keyboard
    // -----------------------------------------------------------------------------------------

    fn type_edits(&mut self, edits: Vec<Edit>) {
        if edits.is_empty() {
            return;
        }
        self.view.blink = self.ctx.input(|i| i.time);
        for e in edits {
            match e {
                Edit::Insert(s) => self.s.type_text(&s),
                Edit::LineBreak { .. } => self.s.enter(),
                Edit::Key { key, modifiers, .. } => self.edit_key(key, modifiers),
                Edit::Paste(t) => self.paste(Some(&t)),
                Edit::Copy => self.run(cmd::COPY),
                Edit::Cut => self.run(cmd::CUT),
                Edit::DeleteSurrounding { before_chars, after_chars } => {
                    (0..before_chars).for_each(|_| self.s.erase(false, false));
                    (0..after_chars).for_each(|_| self.s.erase(true, false));
                }
                Edit::DeleteSurroundingBytes { before_bytes, after_bytes } => {
                    let Some((t, ed)) = self.s.editing_story() else { continue };
                    let sel = ed.selection();
                    let (b, a) = craft_ui::ime::surrounding_chars(&t.text[..sel.start], &t.text[sel.end..], before_bytes, after_bytes);
                    (0..b).for_each(|_| self.s.erase(false, false));
                    (0..a).for_each(|_| self.s.erase(true, false));
                }
                Edit::Preedit { .. } => {}
            }
        }
        self.view.show_caret = true;
    }

    fn edit_key(&mut self, key: Key, m: Modifiers) {
        let mac = self.ctx.os().is_mac();
        let word = if mac { m.alt } else { m.command };
        let line = mac && m.command;
        let to = match key {
            Key::Enter if !m.command => return self.s.enter(),
            Key::Tab if !m.command => return self.s.tab(m.shift),
            Key::Backspace => return self.s.erase(false, word),
            Key::Delete if m.command => return self.s.erase(true, true),
            Key::Escape => {
                let id = self.s.edit.as_ref().map(|e| e.id);
                return self.s.select(id.into_iter().collect());
            }
            Key::ArrowLeft if line => Move::LineStart,
            Key::ArrowRight if line => Move::LineEnd,
            Key::ArrowUp if line => Move::Start,
            Key::ArrowDown if line => Move::End,
            Key::ArrowLeft if word => Move::WordLeft,
            Key::ArrowRight if word => Move::WordRight,
            Key::ArrowUp if word => Move::ParaUp,
            Key::ArrowDown if word => Move::ParaDown,
            Key::ArrowLeft => Move::Left,
            Key::ArrowRight => Move::Right,
            Key::ArrowUp => Move::Up,
            Key::ArrowDown => Move::Down,
            Key::Home if m.command => Move::Start,
            Key::End if m.command => Move::End,
            Key::Home => Move::LineStart,
            Key::End => Move::LineEnd,
            Key::PageUp => return self.turn_page(-1),
            Key::PageDown => return self.turn_page(1),
            _ => return,
        };
        self.s.move_caret(to, m.shift);
    }

    fn turn_page(&mut self, by: isize) {
        let step = spread(&self.s.doc).len() as isize * by;
        let to = self.s.doc.active_page.saturating_add_signed(step).min(self.s.doc.pages.len() - 1);
        self.s.go_to_page(to);
        self.view.pan.y = 0.0;
    }

    fn paste(&mut self, text: Option<&str>) {
        let plain = std::mem::take(&mut self.view.paste_plain);
        let view = self.view.visible_page();
        self.s.paste(text, plain, view);
    }

    /// Keys with no text being edited, and pictures pasted at any time.
    fn other_keys(&mut self, editing: bool) {
        let events = self.ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                egui::Event::PasteImage(img) => {
                    let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
                    let mut png = std::io::Cursor::new(Vec::new());
                    let [w, h] = img.size.map(|v| v as u32);
                    if image::RgbaImage::from_raw(w, h, bytes).is_some_and(|i| i.write_to(&mut png, image::ImageFormat::Png).is_ok()) {
                        self.use_picture(&Purpose::Picture, ImageBytes::new(png.into_inner()), "Pasted picture");
                    }
                }
                _ if editing => {}
                egui::Event::Paste(t) => self.paste(Some(&t)),
                egui::Event::Copy => self.run(cmd::COPY),
                egui::Event::Cut => self.run(cmd::CUT),
                egui::Event::Text(t) => {
                    // Typing with a shape or box selected goes into it.
                    let target = self
                        .s
                        .selected()
                        .filter(|o| !o.locked && matches!(o.kind, PubObjectKind::TextBox(_) | PubObjectKind::Shape(_)))
                        .map(|o| o.id);
                    if let Some(id) = target.filter(|_| !t.trim().is_empty())
                        && self.s.start_editing(id, None)
                    {
                        self.s.type_text(&t);
                    }
                }
                egui::Event::Key { key, pressed: true, modifiers: m, .. } => {
                    // An eighth of an inch, or a hair with Alt.
                    let by = if m.alt || m.command { 0.75 } else { 9.0 };
                    let picked = !self.s.selection.is_empty();
                    if self.pen_key(key) {
                        continue;
                    }
                    match key {
                        Key::ArrowLeft if picked => self.s.nudge(-by, 0.0),
                        Key::ArrowRight if picked => self.s.nudge(by, 0.0),
                        Key::ArrowUp if picked => self.s.nudge(0.0, -by),
                        Key::ArrowDown if picked => self.s.nudge(0.0, by),
                        Key::Tab if !m.command => self.s.select_next(m.shift),
                        Key::Backspace if picked => self.s.erase(true, false),
                        Key::Enter if !m.any() && matches!(self.tool, Tool::TextBox | Tool::Shape("rect")) => {
                            let margins = self.s.doc.margins;
                            let at = [margins.left, margins.top];
                            self.finish_drawing(at, at, false);
                            self.view.keep_in_view(at);
                            return;
                        }
                        Key::Enter if picked => self.edit_special(),
                        Key::Escape => self.escape(),
                        Key::PageUp => self.turn_page(-1),
                        Key::PageDown => self.turn_page(1),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn escape(&mut self) {
        if self.view.drag.take().is_some() {
            self.s.abort();
            self.view.snapped = [None; 2];
        } else if self.pen_escape() {
        } else if self.tool != Tool::Select {
            self.tool = Tool::Select;
        } else if self.view.crop {
            self.view.crop = false;
        } else {
            self.s.select(Vec::new());
        }
    }

    // -----------------------------------------------------------------------------------------
    // Pointer
    // -----------------------------------------------------------------------------------------

    fn pointer(&mut self, ui: &Ui, resp: &Response) {
        let i = self.ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.button_pressed(egui::PointerButton::Middle),
                i.modifiers,
                i.time,
                i.pointer.delta(),
            )
        });
        let (at, pressed, down, middle, mods, now, delta) = i;
        let Some(at) = at else {
            self.view.cursor = None;
            return;
        };
        self.view.cursor = Some(self.view.map.page(at));
        let space = !ui.ctx().text_edit_focused() && self.s.edit.is_none() && self.ctx.input(|i| i.key_down(Key::Space));
        if resp.contains_pointer() && middle || (resp.is_pointer_button_down_on() && pressed && space) {
            self.view.drag = Some(Drag::Pan);
        } else if pressed && resp.is_pointer_button_down_on() {
            let again = now - self.view.press.0 < 0.4 && (at - self.view.press.1).length() < 5.0;
            let count = if again { self.view.press.2 % 3 + 1 } else { 1 };
            self.view.press = (now, at, count);
            self.view.blink = now;
            self.press(at, count, mods);
        }
        if resp.contains_pointer() && self.ctx.input(|i| i.pointer.secondary_pressed()) {
            self.right_press(at);
        }
        let held = down || self.ctx.input(|i| i.pointer.middle_down());
        if self.view.drag.is_some() {
            if held {
                self.dragging(at, mods, delta);
            } else {
                self.release(at, mods);
            }
        }
        if resp.contains_pointer() || self.view.drag.is_some() {
            let icon = self.cursor_icon(at, space);
            self.ctx.set_cursor_icon(icon);
        }
    }

    fn cursor_icon(&self, at: Pos2, space: bool) -> CursorIcon {
        match &self.view.drag {
            Some(Drag::Pan) => return CursorIcon::Grabbing,
            Some(Drag::Move { .. }) => return CursorIcon::Move,
            Some(Drag::Rotate { .. }) => return CursorIcon::Grabbing,
            Some(Drag::Text) => return CursorIcon::Text,
            _ => {}
        }
        match self.tool {
            _ if space => return CursorIcon::Grab,
            Tool::Select => {}
            Tool::Link(_) => return CursorIcon::Alias,
            Tool::Painter { .. } => return CursorIcon::Copy,
            _ => return CursorIcon::Crosshair,
        }
        if self.view.badges.iter().any(|b| b.0.contains(at)) {
            return CursorIcon::PointingHand;
        }
        let picked = self.picked();
        if !picked.is_empty() && picked.iter().all(|o| !o.locked) {
            let turn = if let [o] = picked[..] { o.rotation_deg } else { 0.0 };
            if let Some((s, _)) = handle_spots(&picked, &self.view.map).into_iter().find(|(_, p)| (*p - at).length() <= GRAB + 1.0) {
                return resize_cursor(s, turn);
            }
            if (rotate_spot(&picked, &self.view.map) - at).length() <= GRAB + 2.0 {
                return CursorIcon::Grab;
            }
        }
        let p = self.view.map.page(at);
        let slack = 3.0 / self.view.zoom;
        match hit::object_at(self.s.doc.objects(), p, slack) {
            Some(o) if matches!(o.kind, PubObjectKind::TextBox(_) | PubObjectKind::Table(_)) && !near_edge(o, p, GRAB / self.view.zoom) => {
                match &o.kind {
                    PubObjectKind::Table(t) => match hit::border_at(t, [o.rect_pt[2], o.rect_pt[3]], hit::to_local(o, p), slack) {
                        Some(Border::Column(_)) => CursorIcon::ResizeColumn,
                        Some(Border::Row(_)) => CursorIcon::ResizeRow,
                        None => CursorIcon::Text,
                    },
                    _ => CursorIcon::Text,
                }
            }
            Some(o) if self.s.edit.as_ref().is_some_and(|e| e.id == o.id) => CursorIcon::Text,
            Some(_) => CursorIcon::Move,
            None => CursorIcon::Default,
        }
    }

    /// The guide line under the pointer.
    fn guide_at(&self, p: [f32; 2]) -> Option<usize> {
        let slack = 3.0 / self.view.zoom;
        let g = &self.s.doc.guides;
        g.custom_guides.iter().position(|l| {
            g.show_guides
                && match l.axis {
                    GuideAxis::Vertical => (l.pos_pt - p[0]).abs() <= slack,
                    GuideAxis::Horizontal => (l.pos_pt - p[1]).abs() <= slack,
                }
        })
    }

    fn press(&mut self, at: Pos2, count: u32, m: Modifiers) {
        if let Some((_, b)) = self.view.badges.iter().find(|b| b.0.contains(at)).copied() {
            match b {
                Badge::Overflow(id) => {
                    self.tool = Tool::Link(id);
                    self.say("Click the text box the rest of the text should flow into.");
                }
                Badge::Go(id) => {
                    self.s.reveal(id);
                }
            }
            return;
        }
        // The other page of a spread becomes the one being worked on.
        let [pw, ph] = self.s.doc.page_dims_pt();
        let p = self.view.map.page(at);
        let shown = spread(&self.s.doc);
        if let Some(nth) = shown.iter().position(|i| *i == self.s.doc.active_page)
            && hit::object_at(self.s.doc.objects(), p, 2.0).is_none()
            && (0.0..ph).contains(&p[1])
        {
            let other = nth as isize + (p[0] / pw).floor() as isize;
            if other != nth as isize
                && let Some(i) = usize::try_from(other).ok().and_then(|o| shown.get(o))
            {
                self.s.go_to_page(*i);
                self.view.place(&self.s.doc);
            }
        }
        let p = self.view.map.page(at);
        let slack = 3.0 / self.view.zoom;
        let under = hit::object_at(self.s.doc.objects(), p, slack).cloned();
        match self.tool {
            Tool::TextBox | Tool::PictureFrame | Tool::Shape(_) => {
                self.view.drag = Some(Drag::Draw { from: p });
                return;
            }
            Tool::Pen(pen) => return self.press_pen(pen, p, count),
            Tool::Painter { keep } => {
                if let Some(o) = under {
                    self.s.select(vec![o.id]);
                    self.paint_format();
                }
                if !keep {
                    self.tool = Tool::Select;
                }
                return;
            }
            Tool::Link(from) => {
                self.tool = Tool::Select;
                if let Some(to) = under.map(|o| o.id) {
                    let r = self.s.change("Create Link", |s| s.doc.link_boxes(from, to));
                    match r {
                        Ok(()) => self.s.select(vec![to]),
                        Err(e) => self.say(e),
                    }
                }
                return;
            }
            Tool::ClearColor(id) => {
                self.tool = Tool::Select;
                return self.clear_color(id, p);
            }
            Tool::Select => {}
        }
        if self.press_point(at, p, m) || self.press_end(at) || self.press_handle(at, p) {
            return;
        }
        let guide = self.guide_at(p);
        let add = m.shift || m.command;
        let Some(o) = under else {
            if let Some(index) = guide {
                self.s.begin("Move Guide");
                self.view.drag = Some(Drag::Guide { index });
                return;
            }
            if !add {
                self.s.select(Vec::new());
            }
            self.view.drag = Some(Drag::Marquee { from: at, add });
            return;
        };
        let id = o.id;
        let was = self.s.selection.contains(&id);
        let grouped = o.group_id.is_some() && self.s.doc.with_groups(&[id]).len() > 1;
        let sole = self.s.selection == [id];
        let editing = self.s.edit.as_ref().is_some_and(|e| e.id == id);
        let words = match &o.kind {
            PubObjectKind::TextBox(_) | PubObjectKind::Table(_) => !o.locked && (!grouped || sole),
            PubObjectKind::Shape(_) => editing,
            _ => false,
        };
        if words && (!near_edge(&o, p, GRAB / self.view.zoom) || editing && count > 1) && (!add || editing) {
            if let PubObjectKind::Table(t) = &o.kind
                && let Some(b) = hit::border_at(t, [o.rect_pt[2], o.rect_pt[3]], hit::to_local(&o, p), slack)
            {
                self.s.select(vec![id]);
                self.s.begin(if matches!(b, Border::Column(_)) { "Column Width" } else { "Row Height" });
                self.view.drag = Some(Drag::Border(id, b));
                return;
            }
            let cell = match &o.kind {
                PubObjectKind::Table(t) => hit::cell_at(t, [o.rect_pt[2], o.rect_pt[3]], hit::to_local(&o, p)),
                _ => None,
            };
            if editing && self.s.edit.as_ref().and_then(|e| e.cell) == cell {
                match count {
                    2 => self.s.select_word_at(p),
                    3 => self.s.select_para_at(p),
                    _ => self.s.place_caret(p, m.shift),
                }
            } else {
                self.s.start_editing(id, Some(p));
                if count == 2 {
                    self.s.select_word_at(p);
                }
            }
            self.view.drag = Some(match cell {
                Some(from) => Drag::Cells { id, from },
                None => Drag::Text,
            });
            return;
        }
        if count == 2 && !add && !o.locked {
            if grouped && !sole {
                self.s.select(vec![id]);
            }
            return self.edit_special();
        }
        // Pressing a group that is already selected may mean the one object in it.
        let inside = (was && !add && grouped && !sole).then_some(id);
        if !was || add {
            self.s.click(id, add);
        } else if editing {
            self.s.select(vec![id]);
        }
        let start: Vec<PubObject> = self.s.selected_objects().filter(|o| !o.locked).cloned().collect();
        if self.s.selection.contains(&id) && !start.is_empty() {
            let bounds = around(&start.iter().collect::<Vec<_>>());
            self.view.drag = Some(Drag::Move { from: p, start, bounds, lines: SnapLines::default(), moving: false, inside });
        }
    }

    /// Whether the press was on a handle of the selection.
    fn press_handle(&mut self, at: Pos2, p: [f32; 2]) -> bool {
        let picked = self.picked();
        if picked.is_empty() || picked.iter().any(|o| o.locked) || matches!(picked[..], [o] if outline::connector(o).is_some()) {
            return false;
        }
        let map = self.view.map;
        let start: Vec<PubObject> = picked.iter().map(|o| (*o).clone()).collect();
        let bounds = around(&picked);
        if let [o] = picked[..] {
            let yellow = hit::adjust_handles(o).into_iter().find(|(_, q)| (map.screen(*q) - at).length() <= GRAB + 1.0);
            if let Some((n, _)) = yellow {
                let id = o.id;
                self.s.begin("Adjust Shape");
                self.view.drag = Some(Drag::Adjust(id, n));
                return true;
            }
        }
        if (rotate_spot(&picked, &map) - at).length() <= GRAB + 2.0 {
            let center = [bounds[0] + bounds[2] / 2.0, bounds[1] + bounds[3] / 2.0];
            let from = (p[1] - center[1]).atan2(p[0] - center[0]).to_degrees();
            self.s.begin("Rotate");
            self.view.drag = Some(Drag::Rotate { center, from, start });
            return true;
        }
        let side = handle_spots(&picked, &map).into_iter().find(|(_, q)| (*q - at).length() <= GRAB + 1.0).map(|h| h.0);
        let Some(side) = side else { return false };
        if self.view.crop
            && let [o] = &start[..]
        {
            let start = Box::new(o.clone());
            self.s.begin("Crop");
            self.view.drag = Some(Drag::Crop { side, from: p, start });
            return true;
        }
        let ids: Vec<u64> = start.iter().map(|o| o.id).collect();
        let lines = self.s.doc.snap_lines(&ids);
        self.s.begin("Resize");
        self.view.drag = Some(Drag::Resize { side, from: p, start, bounds, lines });
        true
    }

    fn dragging(&mut self, at: Pos2, m: Modifiers, delta: Vec2) {
        let p = self.view.map.page(at);
        let reach = if m.alt { 0.0 } else { SNAP / self.view.zoom };
        let Some(mut drag) = self.view.drag.take() else { return };
        self.view.snapped = [None; 2];
        match &mut drag {
            Drag::Pan => self.view.pan += delta,
            Drag::Marquee { .. } | Drag::Draw { .. } => {}
            Drag::Scribble => self.drag_pen(p),
            Drag::Point(id, which, grip) => {
                if let Some(o) = self.s.doc.find_object_mut(*id) {
                    outline::move_point(o, *which, *grip, p, m.alt);
                }
                self.s.touch();
            }
            Drag::End(id, n) => self.drag_end(*id, *n, p, m.alt),
            Drag::Text => {
                if self.view.press.2 == 1 && delta != Vec2::ZERO {
                    self.s.place_caret(p, true);
                }
            }
            Drag::Move { from, start, bounds, lines, moving, .. } => {
                if !*moving {
                    if (at - self.view.map.screen(*from)).length() < 3.0 {
                        self.view.drag = Some(drag);
                        return;
                    }
                    *moving = true;
                    if m.command {
                        self.s.begin("Copy");
                        let ids: Vec<u64> = start.iter().map(|o| o.id).collect();
                        let new = self.s.doc.paste(&start.iter().filter(|o| ids.contains(&o.id)).cloned().collect::<Vec<_>>(), [0.0, 0.0]);
                        self.s.select(new);
                        *start = self.s.selected_objects().cloned().collect();
                    } else {
                        let edited = self.s.edit.is_some();
                        if edited {
                            let ids = self.s.selection.clone();
                            self.s.select(ids);
                        }
                        self.s.begin("Move");
                    }
                    *lines = self.s.doc.snap_lines(&start.iter().map(|o| o.id).collect::<Vec<_>>());
                }
                let mut d = [p[0] - from[0], p[1] - from[1]];
                if m.shift {
                    if d[0].abs() > d[1].abs() {
                        d[1] = 0.0;
                    } else {
                        d[0] = 0.0;
                    }
                }
                let edges = |a: f32, len: f32| [a, a + len / 2.0, a + len];
                if let Some((by, line)) = hit::snap(&edges(bounds[0] + d[0], bounds[2]), &lines.x, reach) {
                    d[0] += by;
                    self.view.snapped[0] = Some(line);
                }
                if let Some((by, line)) = hit::snap(&edges(bounds[1] + d[1], bounds[3]), &lines.y, reach) {
                    d[1] += by;
                    self.view.snapped[1] = Some(line);
                }
                let ids: Vec<u64> = start.iter().map(|o| o.id).collect();
                self.put_back(start);
                self.s.doc.move_by(&ids, d[0], d[1]);
                self.s.touch();
            }
            Drag::Resize { side, from, start, bounds, lines } => {
                let mut d = [p[0] - from[0], p[1] - from[1]];
                let turned = matches!(&start[..], [o] if o.rotation_deg.rem_euclid(360.0) != 0.0);
                let r = if let [o] = &start[..] { if turned { *bounds } else { o.rect_pt } } else { *bounds };
                if !turned {
                    let at = hit::handle_point(r, *side);
                    if side[0] != 0
                        && let Some((by, l)) = hit::snap(&[at[0] + d[0]], &lines.x, reach)
                    {
                        d[0] += by;
                        self.view.snapped[0] = Some(l);
                    }
                    if side[1] != 0
                        && let Some((by, l)) = hit::snap(&[at[1] + d[1]], &lines.y, reach)
                    {
                        d[1] += by;
                        self.view.snapped[1] = Some(l);
                    }
                }
                let corner = side[0] != 0 && side[1] != 0;
                // Pictures keep their proportions from a corner; Shift turns that around.
                let picture = matches!(&start[..], [o] if matches!(o.kind, PubObjectKind::Picture(_) | PubObjectKind::WordArt(_))) || start.len() > 1;
                let how = Resize { ratio: corner && (picture != m.shift), center: m.command };
                self.put_back(start);
                if let [o] = &start[..] {
                    let new = hit::resize_turned(o.rect_pt, o.rotation_deg, *side, d, how);
                    if let Some(x) = self.s.doc.find_object_mut(o.id) {
                        x.rect_pt = new;
                    }
                } else {
                    let ids: Vec<u64> = start.iter().map(|o| o.id).collect();
                    let to = hit::stretch(*bounds, *side, d, how);
                    self.s.doc.scale_objects(&ids, *bounds, to);
                }
                self.s.touch();
            }
            Drag::Crop { side, from, start } => {
                let new = crop(start, *side, [p[0] - from[0], p[1] - from[1]]);
                self.put_back(&[new]);
                self.s.touch();
            }
            Drag::Rotate { center, from, start } => {
                let now = (p[1] - center[1]).atan2(p[0] - center[0]).to_degrees();
                let mut by = now - *from;
                if let [o] = &start[..] {
                    let to = (o.rotation_deg + by).rem_euclid(360.0);
                    let step = if m.shift { 15.0 } else { 90.0 };
                    let near = (to / step).round() * step;
                    if m.shift || (to - near).abs() < 2.5 {
                        by = near - o.rotation_deg;
                    }
                } else if m.shift {
                    by = (by / 15.0).round() * 15.0;
                }
                let ids: Vec<u64> = start.iter().map(|o| o.id).collect();
                self.put_back(start);
                self.s.doc.rotate(&ids, by);
                self.s.touch();
            }
            Drag::Adjust(id, n) => {
                if let Some(o) = self.s.doc.find_object_mut(*id) {
                    hit::drag_adjust(o, *n, p);
                }
                self.s.touch();
            }
            Drag::Cells { id, from } => {
                let to = self.s.doc.find_object(*id).and_then(|o| match &o.kind {
                    PubObjectKind::Table(t) => hit::cell_at(t, [o.rect_pt[2], o.rect_pt[3]], hit::to_local(o, p)),
                    _ => None,
                });
                if let Some(to) = to.filter(|t| t != from || self.s.cells.is_some()) {
                    if self.s.edit.is_some() {
                        self.s.select(vec![*id]);
                    }
                    self.s.cells = Some([from.0.min(to.0), from.1.min(to.1), from.0.max(to.0), from.1.max(to.1)]);
                } else if self.s.edit.is_some() && self.view.press.2 == 1 && delta != Vec2::ZERO {
                    self.s.place_caret(p, true);
                }
            }
            Drag::Border(id, b) => {
                if let Some(o) = self.s.doc.find_object_mut(*id) {
                    let l = hit::to_local(o, p);
                    let size = [o.rect_pt[2], o.rect_pt[3]];
                    if let PubObjectKind::Table(t) = &mut o.kind {
                        hit::move_border(t, size, *b, if matches!(b, Border::Column(_)) { l[0] } else { l[1] });
                    }
                }
                self.s.touch();
            }
            Drag::Guide { index } => {
                if let Some(g) = self.s.doc.guides.custom_guides.get_mut(*index) {
                    g.pos_pt = if g.axis == GuideAxis::Vertical { p[0] } else { p[1] };
                }
                self.s.touch();
            }
        }
        self.view.drag = Some(drag);
    }

    fn release(&mut self, at: Pos2, m: Modifiers) {
        let p = self.view.map.page(at);
        self.view.snapped = [None; 2];
        match self.view.drag.take() {
            Some(Drag::Marquee { from, add }) => {
                let r = Rect::from_two_pos(from, at);
                if r.width() > 3.0 || r.height() > 3.0 {
                    let (a, b) = (self.view.map.page(r.min), self.view.map.page(r.max));
                    let ids = hit::objects_in(self.s.doc.objects(), [a[0], a[1], b[0] - a[0], b[1] - a[1]]);
                    let mut ids = self.s.doc.with_groups(&ids);
                    if add {
                        ids.extend(self.s.selection.iter().filter(|i| !ids.contains(i)).copied().collect::<Vec<_>>());
                    }
                    self.s.select(ids);
                }
            }
            Some(Drag::Draw { from }) => self.finish_drawing(from, p, m.shift),
            Some(Drag::Scribble) => self.release_pen(),
            Some(Drag::Move { start, moving, inside, .. }) => {
                if moving {
                    self.hand_over(p, &start);
                    self.s.finish();
                } else if let Some(id) = inside {
                    self.s.select(vec![id]);
                }
            }
            Some(Drag::Guide { index }) => {
                let [w, h] = self.s.doc.page_dims_pt();
                let gone = self.s.doc.guides.custom_guides.get(index).is_some_and(|g| match g.axis {
                    GuideAxis::Vertical => !(0.0..=w).contains(&g.pos_pt),
                    GuideAxis::Horizontal => !(0.0..=h).contains(&g.pos_pt),
                });
                if gone {
                    self.s.doc.guides.custom_guides.remove(index);
                    self.s.touch();
                }
                self.s.finish();
            }
            Some(Drag::Resize { start, .. }) => {
                for o in &start {
                    self.s.doc.settle(o.id);
                }
                self.s.finish();
            }
            Some(_) => self.s.finish(),
            None => {}
        }
    }

    /// Objects dropped on the other page of a spread move there.
    fn hand_over(&mut self, p: [f32; 2], start: &[PubObject]) {
        let [pw, ph] = self.s.doc.page_dims_pt();
        let shown = spread(&self.s.doc);
        let here = self.s.doc.active_page;
        let Some(nth) = shown.iter().position(|i| *i == here) else { return };
        let off = (p[0] / pw).floor() as isize;
        let to = usize::try_from(nth as isize + off).ok().and_then(|i| shown.get(i)).copied();
        let Some(to) = to.filter(|t| *t != here && (0.0..ph).contains(&p[1]) && !self.s.doc.editing_master) else { return };
        let ids: Vec<u64> = start.iter().map(|o| o.id).collect();
        let Some(page) = self.s.doc.pages.get_mut(here) else { return };
        let (mut gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut page.objects).into_iter().partition(|o| ids.contains(&o.id));
        page.objects = kept;
        gone.iter_mut().for_each(|o| o.rect_pt[0] -= off as f32 * pw);
        if let Some(page) = self.s.doc.pages.get_mut(to) {
            page.objects.extend(gone);
        }
        self.s.doc.active_page = to;
        self.s.touch();
    }

    fn finish_drawing(&mut self, a: [f32; 2], b: [f32; 2], even: bool) {
        let tool = std::mem::replace(&mut self.tool, Tool::Select);
        let mut d = [b[0] - a[0], b[1] - a[1]];
        let line = matches!(tool, Tool::Shape(s) if pubcraft_core::gallery::is_line_like(s));
        if even && line {
            let len = d[0].hypot(d[1]);
            let turn = (d[1].atan2(d[0]) / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
            d = [len * turn.cos(), len * turn.sin()];
        } else if even {
            let side = d[0].abs().max(d[1].abs());
            d = [side.copysign(d[0]), side.copysign(d[1])];
        }
        let drawn = d[0].abs() > 4.0 || d[1].abs() > 4.0;
        let default = match tool {
            Tool::TextBox => [180.0, 60.0],
            Tool::PictureFrame => [180.0, 130.0],
            _ if line => [108.0, 0.0],
            _ => [90.0, 90.0],
        };
        let r = if drawn { [a[0].min(a[0] + d[0]), a[1].min(a[1] + d[1]), d[0].abs(), d[1].abs()] } else { [a[0], a[1], default[0], default[1]] };
        let doc = &self.s.doc;
        match tool {
            Tool::TextBox => {
                let o = doc.new_text_box([r[0], r[1], r[2].max(12.0), r[3].max(12.0)]);
                let id = self.s.add_at("Text Box", o);
                self.s.start_editing(id, None);
            }
            Tool::PictureFrame => {
                let o = doc.new_picture_frame(r);
                self.s.add_at("Picture Placeholder", o);
            }
            Tool::Shape(name) if outline::route_of(name).is_some() => {
                let route = outline::route_of(name).unwrap_or_default();
                let to = if drawn { [a[0] + d[0], a[1] + d[1]] } else { [a[0] + default[0], a[1]] };
                self.add_connector(name, route, a, to);
            }
            Tool::Shape(name) => {
                let mut o = doc.new_shape(name, r);
                if line && drawn {
                    (o.props.flip_h, o.props.flip_v) = (d[0] < 0.0, d[1] < 0.0);
                }
                self.s.add_at("Shape", o);
            }
            _ => {}
        }
    }

    /// Make the colour at `p` of a picture transparent.
    fn clear_color(&mut self, id: u64, p: [f32; 2]) {
        let Some(o) = self.s.doc.find_object(id) else { return };
        let PubObjectKind::Picture(pic) = &o.kind else { return };
        let Some(img) = pic.image_png.as_ref().and_then(|b| pubcraft_core::picture::decode(b).ok()) else { return };
        let [x, y] = hit::to_local(o, p);
        let [l, t, r, b] = pubcraft_core::picture::clean_crop(pic.edit.crop);
        let (u, v) = (x / o.rect_pt[2], y / o.rect_pt[3]);
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            return;
        }
        let u = if o.props.flip_h { 1.0 - u } else { u };
        let v = if o.props.flip_v { 1.0 - v } else { v };
        let at = |k: f32, a: f32, b: f32, n: u32| (((a + k * (1.0 - a - b)) * n as f32) as u32).min(n - 1);
        let c = img.get_pixel(at(u, l, r, img.width()), at(v, t, b, img.height())).0;
        self.s.update("Set Transparent Color", |o| {
            if let PubObjectKind::Picture(p) = &mut o.kind {
                p.edit.transparent = Some([c[0], c[1], c[2]]);
            }
        });
    }

    fn right_press(&mut self, at: Pos2) {
        let p = self.view.map.page(at);
        self.view.misspelled = None;
        let under = hit::object_at(self.s.doc.objects(), p, 3.0 / self.view.zoom).cloned();
        let Some(o) = under else { return self.s.select(Vec::new()) };
        let inside = !near_edge(&o, p, GRAB / self.view.zoom);
        if inside && !o.locked && matches!(o.kind, PubObjectKind::TextBox(_) | PubObjectKind::Table(_)) {
            let editing = self.s.edit.as_ref().is_some_and(|e| e.id == o.id);
            if self.s.cells.is_some() && self.s.selection == [o.id] {
                return;
            }
            let at = editing.then(|| self.s.text_view().map(|v| v.hit(p))).flatten();
            let kept = at.is_some_and(|a| self.s.edit.as_ref().is_some_and(|e| e.ed.has_selection() && e.ed.selection().contains(&a)));
            if !kept {
                self.s.start_editing(o.id, Some(p));
            }
            let Some((t, ed)) = self.s.editing_story() else { return };
            let caret = ed.caret;
            let doc = &self.s.doc;
            let marked = pubcraft_core::ops::languages(&t.text, &t.rich);
            let wrong = self.proof.wrong(doc, &t.text, &marked).into_iter().find(|(a, b)| (*a..=*b).contains(&caret));
            if let Some(range) = wrong {
                let word = t.text[range.0..range.1].to_owned();
                let lang = self.proof.language_at(doc, &marked, range.0);
                let suggestions = self.proof.proofer(&lang).suggest(&word, 6);
                self.view.misspelled = Some(Misspelled { range, word, suggestions, lang });
            }
        } else if !self.s.selection.contains(&o.id) {
            self.s.click(o.id, false);
        }
    }

    fn context_menu(&mut self, resp: &Response) {
        resp.context_menu(|ui| {
            if let Some(m) = self.view.misspelled.take() {
                let mut used = false;
                for s in &m.suggestions {
                    if ui.button(egui::RichText::new(s).strong()).clicked() {
                        if let Some(e) = &mut self.s.edit {
                            e.ed.place(m.range.0, false);
                            e.ed.place(m.range.1, true);
                        }
                        self.s.type_text(s);
                        used = true;
                    }
                }
                if m.suggestions.is_empty() {
                    ui.label(tr("No suggestions"));
                }
                if ui.button(tr("Ignore All")).clicked() {
                    self.proof.ignore(&m.lang, &m.word);
                    used = true;
                }
                if ui.button(tr("Add to Dictionary")).clicked() {
                    if let Err(e) = self.proof.learn(&m.lang, &m.word) {
                        self.fail("Spelling", trf("The word could not be added: {error}", &[("error", &e)]));
                    }
                    used = true;
                }
                ui.separator();
                if used {
                    ui.close();
                } else {
                    self.view.misspelled = Some(m);
                }
            }
            let picked = !self.s.selection.is_empty();
            let editing = self.s.edit.is_some();
            for id in [cmd::CUT, cmd::COPY, cmd::PASTE, cmd::PASTE_PLAIN] {
                self.menu_cmd(ui, id);
            }
            ui.separator();
            if editing {
                for id in [cmd::FONT, cmd::PARAGRAPH, cmd::HYPERLINK, cmd::SYMBOL, cmd::THESAURUS, cmd::DICTIONARY, cmd::TRANSLATE] {
                    self.menu_cmd(ui, id);
                }
                if self.s.object_in_text().is_some() {
                    ui.separator();
                    self.in_text_menu(ui);
                }
            } else if picked {
                for id in [cmd::DUPLICATE, cmd::DELETE] {
                    self.menu_cmd(ui, id);
                }
                if let Some(PubObjectKind::Picture(_)) = self.s.selected().map(|o| &o.kind)
                    && let Some(id) = self.s.selected().map(|o| o.id)
                    && ui.button(tr("Change Picture...")).clicked()
                {
                    self.ask_file(Purpose::ChangePicture(id));
                    ui.close();
                }
                if let Some(PubObjectKind::Picture(_)) = self.s.selected().map(|o| &o.kind) {
                    ui.menu_button(tr("Apply to Background"), |ui| {
                        for (label, id) in [("Fill", cmd::PICTURE_BEHIND), ("Tile", cmd::PICTURE_TILED)] {
                            if ui.button(tr(label)).clicked() {
                                self.run(id);
                                ui.close();
                            }
                        }
                    });
                }
                ui.separator();
                ui.menu_button(tr("Order"), |ui| {
                    for id in [cmd::BRING_FRONT, cmd::SEND_BACK, cmd::BRING_FORWARD, cmd::SEND_BACKWARD] {
                        self.menu_cmd(ui, id);
                    }
                });
                if self.view.points.is_some_and(|p| p.which == Points::Outline && p.node.is_some()) {
                    for (label, on) in [("Smooth Point", true), ("Corner Point", false)] {
                        if ui.button(tr(label)).clicked() {
                            self.smooth_point(on);
                            ui.close();
                        }
                    }
                }
                for id in
                    [cmd::MOVE_INTO_TEXT, cmd::EDIT_POINTS, cmd::EDIT_WRAP, cmd::GROUP, cmd::UNGROUP, cmd::LOCK, cmd::HYPERLINK, cmd::KEEP_BLOCK]
                {
                    self.menu_cmd(ui, id);
                }
                ui.separator();
            } else {
                for id in [cmd::SELECT_ALL, cmd::INSERT_PAGE, cmd::PAGE_SETUP, cmd::LAYOUT_GUIDES, cmd::BACKGROUND_PICTURE] {
                    self.menu_cmd(ui, id);
                }
            }
            if picked {
                self.menu_cmd(ui, cmd::OBJECT);
            }
        });
    }

    /// Dragging from a ruler makes a guide.
    fn ruler_drag(&mut self, ui: &Ui, full: Rect) {
        let top = Rect::from_min_max(pos2(full.left() + RULER, full.top()), pos2(full.right(), full.top() + RULER));
        let side = Rect::from_min_max(pos2(full.left(), full.top() + RULER), pos2(full.left() + RULER, full.bottom()));
        for (r, axis, icon) in [(top, GuideAxis::Horizontal, CursorIcon::ResizeVertical), (side, GuideAxis::Vertical, CursorIcon::ResizeHorizontal)] {
            let resp = ui.interact(r, ui.scope_id().with(("ruler", axis == GuideAxis::Vertical)), Sense::drag()).on_hover_cursor(icon);
            if resp.drag_started() && self.view.drag.is_none() {
                let at = resp.interact_pointer_pos().map_or([0.0; 2], |p| self.view.map.page(p));
                self.s.begin("Add Guide");
                self.s.doc.guides.show_guides = true;
                self.s.doc.guides.custom_guides.push(RulerGuide { axis, pos_pt: if axis == GuideAxis::Vertical { at[0] } else { at[1] } });
                self.view.drag = Some(Drag::Guide { index: self.s.doc.guides.custom_guides.len() - 1 });
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Drawing
    // -----------------------------------------------------------------------------------------

    /// Draw what is in view of a page again when it changed or the old picture no longer covers it.
    fn refresh(&mut self, key: u64, index: usize, map: &Map) {
        let ppp = self.ctx.pixels_per_point();
        let [pw, ph] = self.s.doc.page_dims_pt();
        let scratch = self.prefs.show_scratch;
        let room = if scratch { 720.0 } else { 0.0 };
        let (a, b) = (map.page(self.view.rect.min), map.page(self.view.rect.max));
        let need = [a[0].max(-room), a[1].max(-room), b[0].min(pw + room), b[1].min(ph + room)];
        if need[2] <= need[0] || need[3] <= need[1] {
            self.view.drawn.remove(&key);
            return;
        }
        let scale = map.z * ppp;
        let now = self.ctx.input(|i| i.time);
        let raw = self.s.edit.as_ref().map_or(0, |e| e.id);
        let version = (self.s.revision, raw);
        let zooming = now - self.view.zoomed_at < 0.15;
        if let Some(d) = self.view.drawn.get(&key) {
            let covers = d.region[0] <= need[0] + 0.01
                && d.region[1] <= need[1] + 0.01
                && d.region[0] + d.region[2] >= need[2] - 0.01
                && d.region[1] + d.region[3] >= need[3] - 0.01;
            if d.version == version && covers && (d.scale - scale).abs() < 1e-4 {
                return;
            }
            if d.version == version && zooming {
                return self.ctx.request_repaint_after_secs(0.16);
            }
        }
        // Some more than is seen, so scrolling a little needs no new picture.
        let more = 160.0 / map.z;
        let snap = |v: f32, up: bool| if up { (v * scale).ceil() / scale } else { (v * scale).floor() / scale };
        let x0 = snap((need[0] - more).max(-room), false);
        let y0 = snap((need[1] - more).max(-room), false);
        let x1 = snap((need[2] + more).min(pw + room), true);
        let y1 = snap((need[3] + more).min(ph + room), true);
        let region = [x0, y0, x1 - x0, y1 - y0];
        let doc = &self.s.doc;
        let r =
            Renderer::new(doc, RenderOptions { record: doc.preview_record(), raw: (raw != 0).then_some(raw), on_screen: true, ..Default::default() });
        let scene = if doc.editing_master {
            let master = doc.pages.get(index).and_then(|p| p.master_id);
            r.master(doc.masters.iter().position(|m| Some(m.id) == master).unwrap_or(0))
        } else {
            r.page(index)
        };
        let t = Target { region, scale, paper: None, clip_to_page: !scratch };
        if let Some(img) = image_of(&scene, &t, self.ctx.input(|i| i.max_texture_side)) {
            let tex = self.ctx.load_texture(format!("page {key}"), img, TextureOptions::LINEAR);
            self.view.drawn.insert(key, Drawn { version, region, scale, tex });
        }
    }

    fn paint(&mut self, ui: &Ui, area: Rect) {
        let painter = ui.painter().with_clip_rect(area);
        let theme = self.theme;
        let [pw, ph] = self.s.doc.page_dims_pt();
        let map = self.view.map;
        let shown = spread(&self.s.doc);
        let nth = shown.iter().position(|i| *i == self.s.doc.active_page).unwrap_or(0) as f32;
        let maps: Vec<Map> = (0..shown.len()).map(|i| Map { origin: map.origin + vec2((i as f32 - nth) * pw * map.z, 0.0), z: map.z }).collect();
        for m in &maps {
            let r = m.rect([0.0, 0.0, pw, ph]);
            painter.rect_filled(r.translate(vec2(2.0, 3.0)), 0.0, Color32::from_black_alpha(if theme.dark { 90 } else { 40 }));
            painter.rect_filled(r, 0.0, Color32::WHITE);
        }
        for (i, m) in shown.iter().zip(&maps) {
            let key = self.s.doc.pages.get(*i).map_or(0, |p| p.id);
            self.refresh(key, *i, m);
            if let Some(d) = self.view.drawn.get(&key) {
                painter.image(d.tex.id(), m.rect(d.region), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            painter.rect_stroke(m.rect([0.0, 0.0, pw, ph]), 0.0, Stroke::new(1.0, theme.hairline), StrokeKind::Outside);
        }
        for m in &maps {
            self.paint_guides(&painter, m);
        }
        if self.s.doc.guides.show_boundaries {
            for o in self.s.doc.objects().iter().filter(|o| o.visible) {
                outline(&painter, &map, o, Stroke::new(0.75, Color32::from_rgb(120, 140, 160)), true);
            }
        }
        if self.prefs.check_spelling {
            self.paint_spelling(&painter, &map);
        }
        self.paint_selection(&painter, &map);
        self.paint_pen(&painter, &map);
        self.paint_drag(&painter, &map);
        if self.s.doc.editing_master {
            let name = self.s.doc.pages.get(self.s.doc.active_page).and_then(|p| p.master_id);
            let name = self.s.doc.masters.iter().find(|m| Some(m.id) == name).map_or("Master", |m| m.name.as_str());
            let at = area.right_top() + vec2(-10.0, 8.0);
            let g = painter.layout_no_wrap(trf("Editing {name}", &[("name", &name)]), FontId::proportional(12.0), theme.accent_fg);
            let r = Rect::from_min_size(at - vec2(g.size().x + 16.0, 0.0), g.size() + vec2(16.0, 8.0));
            painter.rect_filled(r, 3.0, theme.accent);
            painter.galley(r.min + vec2(8.0, 4.0), g, theme.accent_fg);
        }
    }

    fn paint_guides(&self, painter: &Painter, m: &Map) {
        let d = &self.s.doc;
        let [pw, ph] = d.page_dims_pt();
        let mg = d.margins;
        if d.settings.baselines.show && d.settings.baselines.spacing * m.z >= 3.0 {
            let b = d.settings.baselines;
            let mut y = mg.top + b.offset;
            let s = Stroke::new(0.7, Color32::from_rgb(196, 168, 120));
            while y <= ph - mg.bottom {
                painter.line_segment([m.screen([mg.left, y]), m.screen([pw - mg.right, y])], s);
                y += b.spacing.max(2.0);
            }
        }
        if !d.guides.show_guides {
            return;
        }
        let blue = Stroke::new(0.8, Color32::from_rgba_unmultiplied(86, 140, 208, 150));
        let r = [mg.left, mg.top, pw - mg.left - mg.right, ph - mg.top - mg.bottom];
        if r[2] > 0.0 && r[3] > 0.0 {
            let c = [[r[0], r[1]], [r[0] + r[2], r[1]], [r[0] + r[2], r[1] + r[3]], [r[0], r[1] + r[3]], [r[0], r[1]]].map(|p| m.screen(p));
            painter.extend(Shape::dashed_line(&c, blue, 3.0, 2.5));
            let (cols, rows) = d.grid_lines();
            for x in cols {
                painter.extend(Shape::dashed_line(&[m.screen([x, r[1]]), m.screen([x, r[1] + r[3]])], blue, 3.0, 2.5));
            }
            for y in rows {
                painter.extend(Shape::dashed_line(&[m.screen([r[0], y]), m.screen([r[0] + r[2], y])], blue, 3.0, 2.5));
            }
        }
        let green = Stroke::new(1.0, Color32::from_rgb(60, 160, 100));
        for g in &d.guides.custom_guides {
            let ends = match g.axis {
                GuideAxis::Vertical => [[g.pos_pt, 0.0], [g.pos_pt, ph]],
                GuideAxis::Horizontal => [[0.0, g.pos_pt], [pw, g.pos_pt]],
            };
            painter.line_segment(ends.map(|p| m.screen(p)), green);
        }
    }

    fn paint_spelling(&mut self, painter: &Painter, map: &Map) {
        let now = self.ctx.input(|i| i.time);
        // Words are not judged while they are being typed.
        if !self.view.settled(self.s.revision, now) {
            self.ctx.request_repaint_after_secs(0.36);
            return;
        }
        let ids: Vec<u64> = self.s.doc.objects().iter().filter(|o| o.visible && text_of(o).is_some()).map(|o| o.id).collect();
        let raw = self.s.edit.as_ref().map(|e| e.id);
        for id in ids {
            let Some(v) = self.s.view_of(id, None, raw.filter(|r| *r == id)) else { continue };
            let wrong = self.proof.wrong(&self.s.doc, &v.chain.text, &v.chain.languages);
            for (a, b) in wrong {
                for [p, q] in v.underlines(a..b) {
                    let (p, q) = (map.screen(p), map.screen(q));
                    let n = ((q - p).length() / 2.5).round().max(1.0) as usize;
                    let side = (q - p).normalized().rot90();
                    let pts = (0..=n).map(|i| p + (q - p) * (i as f32 / n as f32) + side * if i % 2 == 0 { 0.0 } else { 1.8 }).collect();
                    painter.add(Shape::line(pts, Stroke::new(1.0, Color32::from_rgb(220, 50, 50))));
                }
            }
        }
    }

    fn paint_selection(&mut self, painter: &Painter, map: &Map) {
        let theme = self.theme;
        self.view.badges.clear();
        let accent = Stroke::new(1.0, theme.accent);
        let picked = self.picked();
        for o in picked.iter().filter(|o| picked.len() > 1 || outline::connector(o).is_none()) {
            outline(painter, map, o, accent, o.locked);
        }
        if let (Some([r0, c0, r1, c1]), [o]) = (self.s.cells, &picked[..])
            && let PubObjectKind::Table(t) = &o.kind
        {
            let size = [o.rect_pt[2], o.rect_pt[3]];
            for r in r0..=r1 {
                for c in c0..=c1 {
                    if let Some([x, y, w, h]) = hit::cell_rect(t, size, r, c) {
                        let pts = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|p| map.screen(hit::to_page(o, p)));
                        painter.add(Shape::convex_polygon(pts.to_vec(), theme.accent.gamma_multiply(0.25), Stroke::NONE));
                    }
                }
            }
        }
        if !picked.is_empty() && picked.iter().all(|o| !o.locked) {
            if picked.len() > 1 {
                painter.rect_stroke(map.rect(around(&picked)), 0.0, accent, StrokeKind::Middle);
            }
            let own_handles = self.view.points.is_some() || matches!(picked[..], [o] if outline::connector(o).is_some());
            if own_handles {
                // Points and ends are drawn with them.
            } else if !self.view.crop {
                let top = rotate_spot(&picked, map);
                let spots = handle_spots(&picked, map);
                if let Some(base) = spots.iter().map(|s| s.1).min_by(|a, b| (*a - top).length().total_cmp(&(*b - top).length())) {
                    painter.line_segment([base, top], accent);
                }
                painter.circle(top, 4.5, Color32::from_rgb(120, 200, 120), Stroke::new(1.0, Color32::from_rgb(50, 110, 60)));
                for (s, p) in spots {
                    if s[0] != 0 && s[1] != 0 {
                        painter.circle(p, 4.0, Color32::WHITE, accent);
                    } else {
                        painter.rect(Rect::from_center_size(p, vec2(7.0, 7.0)), 0.0, Color32::WHITE, accent, StrokeKind::Middle);
                    }
                }
                if let [o] = picked[..] {
                    for (_, p) in hit::adjust_handles(o) {
                        let c = map.screen(p);
                        let pts = [vec2(0.0, -5.0), vec2(5.0, 0.0), vec2(0.0, 5.0), vec2(-5.0, 0.0)].map(|v| c + v);
                        painter.add(Shape::convex_polygon(
                            pts.to_vec(),
                            Color32::from_rgb(255, 214, 70),
                            Stroke::new(1.0, Color32::from_rgb(140, 110, 20)),
                        ));
                    }
                }
            } else {
                // Black corner brackets, as everywhere else that crops.
                let mid = map.screen(hit::handle_point(around(&picked), [0, 0]));
                for (s, p) in handle_spots(&picked, map) {
                    let turn = picked[0].rotation_deg.to_radians();
                    let along = |v: Vec2| egui::emath::Rot2::from_angle(turn) * v;
                    let thick = Stroke::new(3.0, Color32::BLACK);
                    let _ = mid;
                    if s[0] != 0 {
                        painter.line_segment([p, p + along(vec2(0.0, if s[1] == 0 { 7.0 } else { -f32::from(s[1]) * 12.0 }))], thick);
                    }
                    if s[0] != 0 && s[1] == 0 {
                        painter.line_segment([p, p + along(vec2(0.0, -7.0))], thick);
                    }
                    if s[1] != 0 {
                        painter.line_segment([p, p + along(vec2(if s[0] == 0 { 7.0 } else { -f32::from(s[0]) * 12.0 }, 0.0))], thick);
                    }
                    if s[1] != 0 && s[0] == 0 {
                        painter.line_segment([p, p + along(vec2(-7.0, 0.0))], thick);
                    }
                }
            }
        }
        // Where the story comes from and goes to, and whether there is more of it than fits.
        let mut badges = Vec::new();
        if let [o] = picked[..]
            && let PubObjectKind::TextBox(t) = &o.kind
        {
            let corner = |x: f32, y: f32| map.screen(hit::to_page(o, [x, y]));
            let [_, _, w, h] = o.rect_pt;
            if let Some(id) = t.linked_prev {
                badges.push((corner(0.0, 0.0) + vec2(-13.0, -13.0), "<", Badge::Go(id), theme.accent));
            }
            if let Some(id) = t.linked_next {
                badges.push((corner(w, h) + vec2(13.0, 13.0), ">", Badge::Go(id), theme.accent));
            } else if self.s.view_of(o.id, None, Some(o.id)).is_some_and(|v| v.chain.layout.overflow.is_some()) {
                badges.push((corner(w, h) + vec2(16.0, 13.0), "A\u{2026}", Badge::Overflow(o.id), Color32::from_rgb(200, 60, 40)));
            }
        }
        for (at, label, b, c) in badges {
            let r = Rect::from_center_size(at, vec2(if label.chars().count() > 1 { 24.0 } else { 18.0 }, 18.0));
            painter.rect(r, 3.0, Color32::WHITE, Stroke::new(1.0, c), StrokeKind::Inside);
            let way = match label {
                "<" => -1.0,
                ">" => 1.0,
                _ => 0.0,
            };
            if way == 0.0 {
                painter.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(11.0), c);
            } else {
                let tri = [vec2(4.0 * way, 0.0), vec2(-3.0 * way, -4.5), vec2(-3.0 * way, 4.5)];
                painter.add(Shape::convex_polygon(tri.map(|p| r.center() + p).to_vec(), c, Stroke::NONE));
            }
            self.view.badges.push((r, b));
        }
        self.paint_caret(painter, map);
    }

    fn paint_caret(&mut self, painter: &Painter, map: &Map) {
        let (Some(v), Some(e)) = (self.s.text_view(), self.s.edit.clone()) else { return };
        if e.ed.has_selection() {
            for c in v.patches(e.ed.selection()) {
                painter.add(Shape::convex_polygon(c.map(|p| map.screen(p)).to_vec(), self.theme.accent.gamma_multiply(0.28), Stroke::NONE));
            }
        }
        let Some([a, b]) = v.caret(e.ed.caret) else { return };
        let (a, b) = (map.screen(a), map.screen(b));
        self.view.composer.set_caret(&self.ctx, Rect::from_two_pos(a, b).expand(0.5));
        if let Some(p) = self.view.composer.preedit() {
            let size = ((b - a).length() * 0.75).clamp(8.0, 200.0);
            let g = painter.layout_no_wrap(p.text.to_owned(), FontId::proportional(size), Color32::BLACK);
            let r = Rect::from_min_size(a, g.size());
            painter.rect_filled(r, 0.0, Color32::from_rgb(255, 252, 230));
            painter.galley(a, g, Color32::BLACK);
            painter.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, Color32::BLACK));
        }
        let now = self.ctx.input(|i| i.time);
        if self.snapshot || (now - self.view.blink) % 1.06 < 0.53 {
            painter.line_segment([a, b], Stroke::new(1.4, Color32::BLACK));
            // Light under dark, so it shows on any fill.
            let side = (b - a).normalized().rot90() * 1.2;
            painter.line_segment([a + side, b + side], Stroke::new(0.8, Color32::from_white_alpha(170)));
        }
        if !self.snapshot {
            self.ctx.request_repaint_after_secs(0.27);
        }
    }

    fn paint_drag(&self, painter: &Painter, map: &Map) {
        let pink = Stroke::new(1.0, Color32::from_rgb(230, 70, 130));
        let r = self.view.rect;
        if let Some(x) = self.view.snapped[0] {
            let x = map.screen([x, 0.0]).x;
            painter.vline(x, r.y_range(), pink);
        }
        if let Some(y) = self.view.snapped[1] {
            let y = map.screen([0.0, y]).y;
            painter.hline(r.x_range(), y, pink);
        }
        let Some(at) = self.ctx.input(|i| i.pointer.hover_pos()) else { return };
        let accent = self.theme.accent;
        match &self.view.drag {
            Some(Drag::Marquee { from, .. }) => {
                painter.rect(Rect::from_two_pos(*from, at), 0.0, accent.gamma_multiply(0.12), Stroke::new(1.0, accent), StrokeKind::Middle);
            }
            Some(Drag::Draw { from }) => {
                let from = map.screen(*from);
                if matches!(self.tool, Tool::Shape(s) if pubcraft_core::gallery::is_line_like(s)) {
                    painter.line_segment([from, at], Stroke::new(1.5, accent));
                } else {
                    painter.rect_stroke(Rect::from_two_pos(from, at), 0.0, Stroke::new(1.0, accent), StrokeKind::Middle);
                }
            }
            Some(Drag::Rotate { .. }) => {
                if let Some(o) = self.s.selected() {
                    painter.text(
                        at + vec2(14.0, 14.0),
                        Align2::LEFT_TOP,
                        format!("{:.0}\u{b0}", o.rotation_deg),
                        FontId::proportional(12.0),
                        self.theme.text,
                    );
                }
            }
            _ => {}
        }
    }
}

fn outline(painter: &Painter, map: &Map, o: &PubObject, s: Stroke, dashed: bool) {
    let mut pts: Vec<Pos2> = object_outline(o, false).iter().map(|p| map.screen([p.x as f32, p.y as f32])).collect();
    if let Some(p) = pts.first().copied() {
        pts.push(p);
    }
    if dashed {
        painter.extend(Shape::dashed_line(&pts, s, 4.0, 3.0));
    } else {
        painter.add(Shape::line(pts, s));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_rulers(
    painter: &Painter,
    full_rect: Rect,
    thick: f32,
    page_origin: Pos2,
    page_dims_pt: [f32; 2],
    zoom: f32,
    unit: MeasureUnit,
    cursor_pt: Option<Pos2>,
    theme: &ThemeTokens,
) {
    let corner = Rect::from_min_size(full_rect.min, vec2(thick, thick));
    let h_ruler = Rect::from_min_max(pos2(full_rect.left() + thick, full_rect.top()), pos2(full_rect.right(), full_rect.top() + thick));
    let v_ruler = Rect::from_min_max(pos2(full_rect.left(), full_rect.top() + thick), pos2(full_rect.left() + thick, full_rect.bottom()));

    let outside_bg = if theme.dark { Color32::from_rgb(32, 34, 38) } else { Color32::from_rgb(238, 238, 238) };
    painter.rect_filled(corner, 0.0, outside_bg);
    painter.rect_filled(h_ruler, 0.0, outside_bg);
    painter.rect_filled(v_ruler, 0.0, outside_bg);

    // Highlight active page span in crisp white on both rulers
    let h_active = Rect::from_min_max(
        pos2((page_origin.x).clamp(h_ruler.left(), h_ruler.right()), h_ruler.top() + 2.0),
        pos2((page_origin.x + page_dims_pt[0] * zoom).clamp(h_ruler.left(), h_ruler.right()), h_ruler.bottom()),
    );
    let v_active = Rect::from_min_max(
        pos2(v_ruler.left() + 2.0, (page_origin.y).clamp(v_ruler.top(), v_ruler.bottom())),
        pos2(v_ruler.right(), (page_origin.y + page_dims_pt[1] * zoom).clamp(v_ruler.top(), v_ruler.bottom())),
    );
    painter.rect_filled(h_active, 0.0, theme.ruler_bg);
    painter.rect_filled(v_active, 0.0, theme.ruler_bg);

    painter.line_segment([h_ruler.left_bottom(), h_ruler.right_bottom()], Stroke::new(1.0, theme.hairline));
    painter.line_segment([v_ruler.right_top(), v_ruler.right_bottom()], Stroke::new(1.0, theme.hairline));
    painter.rect_stroke(corner, 0.0, Stroke::new(1.0, theme.hairline), StrokeKind::Inside);

    let step_pt = match unit {
        MeasureUnit::Inches => PT_PER_INCH,
        MeasureUnit::Centimeters => PT_PER_CM,
        MeasureUnit::Points => 72.0,
    };

    // Horizontal ticks (8 subdivisions per inch)
    let h_clip = painter.with_clip_rect(h_ruler);
    let min_u = ((h_ruler.left() - page_origin.x) / (step_pt * zoom)).floor() as i32 - 1;
    let max_u = ((h_ruler.right() - page_origin.x) / (step_pt * zoom)).ceil() as i32 + 1;
    for u in min_u..=max_u {
        let x = page_origin.x + u as f32 * step_pt * zoom;
        h_clip.line_segment([pos2(x, h_ruler.top() + 2.0), pos2(x, h_ruler.bottom())], Stroke::new(1.0, theme.ruler_tick));
        let label = match unit {
            MeasureUnit::Points => format!("{}", u.abs() * 72),
            _ => format!("{}", u.abs()),
        };
        h_clip.text(pos2(x + 2.0, h_ruler.top() + 2.0), Align2::LEFT_TOP, label, FontId::proportional(9.0), theme.ruler_tick);
        for sub in 1..8 {
            let sx = x + (sub as f32 * 0.125) * step_pt * zoom;
            let th = if sub == 4 {
                7.5
            } else if sub % 2 == 0 {
                5.0
            } else {
                3.0
            };
            h_clip.line_segment([pos2(sx, h_ruler.bottom() - th), pos2(sx, h_ruler.bottom())], Stroke::new(0.8, theme.ruler_tick));
        }
    }

    // Vertical ticks
    let v_clip = painter.with_clip_rect(v_ruler);
    let min_vy = ((v_ruler.top() - page_origin.y) / (step_pt * zoom)).floor() as i32 - 1;
    let max_vy = ((v_ruler.bottom() - page_origin.y) / (step_pt * zoom)).ceil() as i32 + 1;
    for u in min_vy..=max_vy {
        let y = page_origin.y + u as f32 * step_pt * zoom;
        v_clip.line_segment([pos2(v_ruler.left() + 2.0, y), pos2(v_ruler.right(), y)], Stroke::new(1.0, theme.ruler_tick));
        let label = match unit {
            MeasureUnit::Points => format!("{}", u.abs() * 72),
            _ => format!("{}", u.abs()),
        };
        v_clip.text(pos2(v_ruler.left() + 2.0, y + 2.0), Align2::LEFT_TOP, label, FontId::proportional(9.0), theme.ruler_tick);
        for sub in 1..8 {
            let sy = y + (sub as f32 * 0.125) * step_pt * zoom;
            let tw = if sub == 4 {
                7.5
            } else if sub % 2 == 0 {
                5.0
            } else {
                3.0
            };
            v_clip.line_segment([pos2(v_ruler.right() - tw, sy), pos2(v_ruler.right(), sy)], Stroke::new(0.8, theme.ruler_tick));
        }
    }

    // Live cursor tracker lines on rulers
    if let Some(pt) = cursor_pt {
        let sx = page_origin.x + pt.x * zoom;
        let sy = page_origin.y + pt.y * zoom;
        h_clip.line_segment([pos2(sx, h_ruler.top()), pos2(sx, h_ruler.bottom())], Stroke::new(1.2, theme.accent));
        v_clip.line_segment([pos2(v_ruler.left(), sy), pos2(v_ruler.right(), sy)], Stroke::new(1.2, theme.accent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreads_pair_pages_as_a_bound_book_does() {
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        (0..4).for_each(|i| d.add_blank_page(i));
        d.two_page_spread = true;
        let mut at = |p: usize| {
            d.active_page = p;
            spread(&d)
        };
        assert_eq!((at(0), at(1), at(2), at(3), at(4)), (vec![0], vec![1, 2], vec![1, 2], vec![3, 4], vec![3, 4]));
        d.two_page_spread = false;
        assert_eq!(spread(&d), [4]);
    }

    #[test]
    fn cropping_keeps_what_is_left_in_place() {
        let d = Publication::from_template(TemplateKind::BlankLetter);
        let mut o = d.new_picture_frame([100.0, 100.0, 200.0, 100.0]);
        o = crop(&o, [-1, 0], [50.0, 0.0]);
        let PubObjectKind::Picture(p) = &o.kind else { unreachable!() };
        assert!((p.edit.crop[0] - 0.25).abs() < 0.001 && (o.rect_pt[0] - 150.0).abs() < 0.01 && (o.rect_pt[2] - 150.0).abs() < 0.01);
        // Back out further than the picture goes: it stops at the picture's edge.
        let o = crop(&o, [-1, 0], [-500.0, 0.0]);
        let PubObjectKind::Picture(p) = &o.kind else { unreachable!() };
        assert!(p.edit.crop[0] == 0.0 && (o.rect_pt[0] - 100.0).abs() < 0.01 && (o.rect_pt[2] - 200.0).abs() < 0.01);
    }

    #[test]
    fn zooming_in_on_something_puts_it_in_the_middle() {
        let d = Publication::from_template(TemplateKind::BlankLetter);
        let mut v = View::default();
        v.place(&d);
        let page = v.map.rect([0.0, 0.0, 612.0, 792.0]);
        assert!(v.rect.contains_rect(page), "whole page fits");
        v.zoom_to(Zoom::Area([500.0, 700.0, 50.0, 50.0]));
        v.place(&d);
        assert!((v.map.screen([525.0, 725.0]) - v.rect.center()).length() < 1.0);
        v.zoom_to(Zoom::Percent(100.0));
        v.place(&d);
        assert!((v.percent() - 100.0).abs() < 0.01 && (v.map.screen([525.0, 725.0]) - v.rect.center()).length() < 1.0);
    }
}
