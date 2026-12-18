//! Editing operations on a publication. The window calls these; none of them needs one.
//!
//! "The active objects" are those of the page being edited, or of its master in master view.

mod format;
mod inline;

pub use format::{Brush, FONT_SCHEMES, built_in_styles, whole_para, whole_patch};
pub use inline::{object_in, put_in_text, words_only};

use std::collections::{HashMap, HashSet};

use crate::blocks;
use crate::layout::{Frame, Story, needed_height};
use crate::model::*;
use crate::outline::Glue;
use crate::render::{RenderOptions, Renderer, object_bounds};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Front,
    Back,
    Forward,
    Backward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignOp {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
    DistributeH,
    DistributeV,
}

/// What objects are lined up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AlignTo {
    #[default]
    Selection,
    Margins,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseOp {
    Upper,
    Lower,
    Sentence,
    Title,
    Toggle,
}

impl CaseOp {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Sentence, "Sentence case."),
        (Self::Lower, "lowercase"),
        (Self::Upper, "UPPERCASE"),
        (Self::Title, "Capitalize Each Word"),
        (Self::Toggle, "tOGGLE cASE"),
    ];
}

/// The stretches of a text marked as being in a language of their own. The rest is in the
/// publication's.
pub fn languages(text: &str, rich: &RichText) -> Vec<(std::ops::Range<usize>, String)> {
    let base = rich.base.lang.clone().unwrap_or_default();
    let mut out: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut add = |r: std::ops::Range<usize>, lang: &str| match out.last_mut() {
        _ if r.is_empty() || lang.is_empty() => {}
        Some(l) if l.0.end == r.start && l.1 == lang => l.0.end = r.end,
        _ => out.push((r, lang.to_owned())),
    };
    let mut at = 0;
    for s in &rich.spans {
        add(at..s.start, &base);
        add(s.start..s.end, s.fmt.lang.as_deref().unwrap_or(&base));
        at = s.end;
    }
    add(at..text.len(), &base);
    out
}

pub fn text_of(o: &PubObject) -> Option<&TextBoxData> {
    match &o.kind {
        PubObjectKind::TextBox(t) => Some(t),
        PubObjectKind::Shape(s) => s.style.text.as_deref(),
        _ => None,
    }
}

pub fn text_of_mut(o: &mut PubObject) -> Option<&mut TextBoxData> {
    match &mut o.kind {
        PubObjectKind::TextBox(t) => Some(t),
        PubObjectKind::Shape(s) => s.style.text.as_deref_mut(),
        _ => None,
    }
}

fn boxed(o: &mut PubObject) -> Option<&mut TextBoxData> {
    match &mut o.kind {
        PubObjectKind::TextBox(t) => Some(t),
        _ => None,
    }
}

/// The text the formatting commands act on when an object is selected, made if a shape has none.
pub fn text_for_typing(o: &mut PubObject) -> Option<&mut TextBoxData> {
    match &mut o.kind {
        PubObjectKind::TextBox(t) => Some(t),
        PubObjectKind::Shape(s) => Some(s.style.text.get_or_insert_with(|| {
            Box::new(TextBoxData {
                text: String::new(),
                align: TextAlign::Center,
                margin_pt: 4.0,
                line_spacing: 1.2,
                rich: RichText { valign: VAlign::Middle, ..Default::default() },
                ..Default::default()
            })
        })),
        _ => None,
    }
}

impl Publication {
    /// The active objects.
    pub fn objects(&self) -> &[PubObject] {
        if self.editing_master {
            let master = self.current_page().and_then(|p| p.master_id);
            return self.masters.iter().find(|m| Some(m.id) == master).map_or(&[], |m| &m.objects);
        }
        self.current_page().map_or(&[], |p| &p.objects)
    }

    pub fn objects_mut(&mut self) -> Option<&mut Vec<PubObject>> {
        if self.editing_master {
            return self.current_master_mut().map(|m| &mut m.objects);
        }
        self.current_page_mut().map(|p| &mut p.objects)
    }

    /// What is behind the active objects, on the page or the master being worked on.
    pub fn background(&self) -> (PageBackground, Option<FillStyle>) {
        if self.editing_master {
            let master = self.current_page().and_then(|p| p.master_id);
            let m = self.masters.iter().find(|m| Some(m.id) == master);
            return m.map_or_else(Default::default, |m| (m.background, m.background_fill.clone()));
        }
        self.current_page().map_or_else(Default::default, |p| (p.background, p.background_fill.clone()))
    }

    pub fn set_background(&mut self, color: PageBackground, fill: Option<FillStyle>) {
        if self.editing_master {
            if let Some(m) = self.current_master_mut() {
                (m.background, m.background_fill) = (color, fill);
            }
        } else if let Some(p) = self.current_page_mut() {
            (p.background, p.background_fill) = (color, fill);
        }
    }

    /// `ids` with the rest of every group they belong to.
    pub fn with_groups(&self, ids: &[u64]) -> Vec<u64> {
        let groups: HashSet<u64> = self.objects().iter().filter(|o| ids.contains(&o.id)).filter_map(|o| o.group_id).collect();
        self.objects().iter().filter(|o| ids.contains(&o.id) || o.group_id.is_some_and(|g| groups.contains(&g))).map(|o| o.id).collect()
    }

    fn each(&mut self, ids: &[u64], mut f: impl FnMut(&mut PubObject)) {
        if let Some(list) = self.objects_mut() {
            list.iter_mut().filter(|o| ids.contains(&o.id) && !o.locked).for_each(&mut f);
        }
        self.dirty = true;
    }

    /// Add an object on top, with an id of its own.
    pub fn insert(&mut self, mut o: PubObject) -> u64 {
        o.id = self.alloc_id();
        let id = o.id;
        if let Some(list) = self.objects_mut() {
            list.push(o);
        }
        self.dirty = true;
        id
    }

    /// Add copies of `objects`, moved by `by`. Groups and links among them carry over; links to
    /// anything else do not.
    pub fn paste(&mut self, objects: &[PubObject], by: [f32; 2]) -> Vec<u64> {
        let mut copies = objects.to_vec();
        self.renumber(&mut copies);
        for o in &mut copies {
            o.rect_pt[0] += by[0];
            o.rect_pt[1] += by[1];
        }
        let ids = copies.iter().map(|o| o.id).collect();
        if let Some(list) = self.objects_mut() {
            list.extend(copies);
        }
        self.dirty = true;
        ids
    }

    fn renumber(&mut self, objects: &mut [PubObject]) {
        let mut ids: HashMap<u64, u64> = HashMap::new();
        for o in objects.iter_mut() {
            let id = self.alloc_id();
            ids.insert(o.id, id);
            o.id = id;
        }
        let mut groups: HashMap<u64, u64> = HashMap::new();
        for o in objects.iter_mut() {
            if let Some(g) = o.group_id {
                o.group_id = Some(*groups.entry(g).or_insert_with(|| self.alloc_id()));
            }
            if let Some(t) = boxed(o) {
                t.linked_next = t.linked_next.and_then(|n| ids.get(&n).copied());
                t.linked_prev = t.linked_prev.and_then(|n| ids.get(&n).copied());
            }
            if let PubObjectKind::Shape(s) = &mut o.kind
                && let Some(c) = &mut s.style.connector
            {
                for end in [&mut c.start, &mut c.end] {
                    *end = end.and_then(|g| ids.get(&g.object).map(|n| Glue { object: *n, ..g }));
                }
            }
        }
    }

    pub fn delete_objects(&mut self, ids: &[u64]) {
        let gone: Vec<u64> = self.objects().iter().filter(|o| ids.contains(&o.id) && !o.locked).map(|o| o.id).collect();
        for id in &gone {
            self.unthread(*id);
        }
        if let Some(list) = self.objects_mut() {
            list.retain(|o| !gone.contains(&o.id));
        }
        self.dirty = true;
    }

    /// Take a box out of its chain. The story stays with the boxes that are left.
    fn unthread(&mut self, id: u64) {
        let Some((prev, next)) = self.find_object(id).and_then(|o| match &o.kind {
            PubObjectKind::TextBox(t) => Some((t.linked_prev, t.linked_next)),
            _ => None,
        }) else {
            return;
        };
        if prev.is_none()
            && let Some(n) = next
            && let Some(head) = self.find_object(id).and_then(text_of).cloned()
            && let Some(t) = self.find_object_mut(n).and_then(boxed)
        {
            // Its formatting describes the story, so it goes along; the frame's own stays.
            let frame = (t.rich.columns, t.rich.column_gap, t.rich.valign, t.rich.insets, t.linked_next);
            let look = (t.fill, t.stroke, t.stroke_width, t.margin_pt);
            *t = head;
            (t.rich.columns, t.rich.column_gap, t.rich.valign, t.rich.insets, t.linked_next) = frame;
            (t.fill, t.stroke, t.stroke_width, t.margin_pt) = look;
        }
        if let Some(t) = prev.and_then(|p| self.find_object_mut(p)).and_then(boxed) {
            t.linked_next = next;
        }
        if let Some(t) = next.and_then(|n| self.find_object_mut(n)).and_then(boxed) {
            t.linked_prev = prev;
        }
        if let Some(t) = self.find_object_mut(id).and_then(boxed) {
            (t.linked_prev, t.linked_next) = (None, None);
        }
    }

    /// Let the text of box `from` run on in box `to`.
    pub fn link_boxes(&mut self, from: u64, to: u64) -> Result<(), String> {
        if from == to {
            return Err("Choose a different text box to link to.".to_owned());
        }
        let target = self.find_object(to).and_then(|o| match &o.kind {
            PubObjectKind::TextBox(t) => Some(t),
            _ => None,
        });
        let Some(target) = target else { return Err("Text can only flow into a text box.".to_owned()) };
        if !target.text.trim().is_empty() {
            return Err("The text box to link to must be empty.".to_owned());
        }
        if target.linked_prev.is_some() || target.linked_next.is_some() {
            return Err("That text box is already part of a linked story.".to_owned());
        }
        match self.find_object(from).map(|o| &o.kind) {
            Some(PubObjectKind::TextBox(t)) if t.linked_next.is_none() => {}
            Some(PubObjectKind::TextBox(_)) => return Err("This text box already flows into another one.".to_owned()),
            _ => return Err("Only a text box can be linked.".to_owned()),
        }
        if let Some(t) = self.find_object_mut(from).and_then(boxed) {
            t.linked_next = Some(to);
        }
        if let Some(t) = self.find_object_mut(to).and_then(boxed) {
            t.linked_prev = Some(from);
        }
        self.dirty = true;
        Ok(())
    }

    /// The source of the link to break from a selected box. Prefer the outgoing link;
    /// for the final box in a chain, use its incoming link.
    pub fn link_to_break(&self, id: u64) -> Option<u64> {
        let PubObjectKind::TextBox(t) = &self.find_object(id)?.kind else { return None };
        t.linked_next.map(|_| id).or(t.linked_prev)
    }

    /// End the story at `id`; what follows is left empty.
    pub fn break_link(&mut self, id: u64) {
        let Some(next) = self.find_object_mut(id).and_then(boxed).and_then(|t| t.linked_next.take()) else { return };
        if let Some(t) = self.find_object_mut(next).and_then(boxed) {
            t.linked_prev = None;
        }
        self.dirty = true;
    }

    /// The box holding the story `id` shows a part of.
    pub fn story_head(&self, id: u64) -> u64 {
        let mut at = id;
        let mut seen = HashSet::new();
        while seen.insert(at) {
            match self.find_object(at).map(|o| &o.kind) {
                Some(PubObjectKind::TextBox(TextBoxData { linked_prev: Some(p), .. })) if self.find_object(*p).is_some() => at = *p,
                _ => break,
            }
        }
        at
    }

    pub fn duplicate(&mut self, ids: &[u64]) -> Vec<u64> {
        let all = self.with_groups(ids);
        let copies: Vec<PubObject> = self.objects().iter().filter(|o| all.contains(&o.id)).cloned().collect();
        self.paste(&copies, [12.0, 12.0])
    }

    pub fn group(&mut self, ids: &[u64]) -> bool {
        let all = self.with_groups(ids);
        if all.len() < 2 {
            return false;
        }
        let g = self.alloc_id();
        self.each(&all, |o| o.group_id = Some(g));
        true
    }

    /// Undo a grouping, or take a building block apart into ordinary objects. Returns what is
    /// selected afterwards.
    pub fn ungroup(&mut self, ids: &[u64]) -> Vec<u64> {
        let all = self.with_groups(ids);
        if self.objects().iter().any(|o| all.contains(&o.id) && o.group_id.is_some()) {
            self.each(&all, |o| o.group_id = None);
            return all;
        }
        let mut out = Vec::new();
        for id in all {
            match self.convert_block(id) {
                Some(parts) => out.extend(parts),
                None => out.push(id),
            }
        }
        out
    }

    /// Replace a building block by the group of objects it is drawn from.
    pub fn convert_block(&mut self, id: u64) -> Option<Vec<u64>> {
        let at = self.objects().iter().position(|o| o.id == id)?;
        let old = self.objects()[at].clone();
        let PubObjectKind::BuildingBlock(b) = &old.kind else { return None };
        if old.locked {
            return None;
        }
        let mut parts = blocks::parts(b, old.rect_pt);
        let g = self.alloc_id();
        let pivot = center(old.rect_pt);
        for p in &mut parts {
            p.id = self.alloc_id();
            p.group_id = Some(g);
            p.opacity = old.opacity;
            turn_about(p, old.rotation_deg, pivot);
        }
        if let Some(first) = parts.first_mut() {
            first.shadow = old.shadow;
            first.props.shadow = old.props.shadow;
        }
        let ids = parts.iter().map(|p| p.id).collect();
        self.objects_mut()?.splice(at..=at, parts);
        self.dirty = true;
        Some(ids)
    }

    pub fn reorder(&mut self, ids: &[u64], order: Order) {
        let ids = self.with_groups(ids);
        let Some(list) = self.objects_mut() else { return };
        let picked = |o: &PubObject| ids.contains(&o.id);
        match order {
            // A stable sort keeps the moved objects in their own order.
            Order::Front => list.sort_by_key(|o| picked(o)),
            Order::Back => list.sort_by_key(|o| !picked(o)),
            Order::Forward => {
                for i in (0..list.len().saturating_sub(1)).rev() {
                    if picked(&list[i]) && !picked(&list[i + 1]) {
                        list.swap(i, i + 1);
                    }
                }
            }
            Order::Backward => {
                for i in 1..list.len() {
                    if picked(&list[i]) && !picked(&list[i - 1]) {
                        list.swap(i, i - 1);
                    }
                }
            }
        }
        self.dirty = true;
    }

    pub fn move_by(&mut self, ids: &[u64], dx: f32, dy: f32) {
        let ids = self.with_groups(ids);
        self.let_go(&ids);
        self.each(&ids, |o| {
            o.rect_pt[0] += dx;
            o.rect_pt[1] += dy;
        });
    }

    /// The upright box around `ids`.
    pub fn bounds_of(&self, ids: &[u64]) -> Option<[f32; 4]> {
        union(self.objects().iter().filter(|o| ids.contains(&o.id)).map(object_bounds))
    }

    /// Turn `ids` together by `degrees` clockwise.
    pub fn rotate(&mut self, ids: &[u64], degrees: f32) {
        let ids = self.with_groups(ids);
        let Some(b) = self.bounds_of(&ids) else { return };
        let pivot = center(b);
        self.each(&ids, |o| turn_about(o, degrees, pivot));
    }

    /// Mirror `ids` within the box around them.
    pub fn flip(&mut self, ids: &[u64], horizontal: bool) {
        let ids = self.with_groups(ids);
        let Some(b) = self.bounds_of(&ids) else { return };
        let (cx, cy) = center(b);
        self.each(&ids, |o| {
            if horizontal {
                o.rect_pt[0] = 2.0 * cx - o.rect_pt[0] - o.rect_pt[2];
                o.props.flip_h = !o.props.flip_h;
            } else {
                o.rect_pt[1] = 2.0 * cy - o.rect_pt[1] - o.rect_pt[3];
                o.props.flip_v = !o.props.flip_v;
            }
            o.rotation_deg = (-o.rotation_deg).rem_euclid(360.0);
        });
    }

    /// Stretch `ids` from the box `from` to the box `to`.
    pub fn scale_objects(&mut self, ids: &[u64], from: [f32; 4], to: [f32; 4]) {
        let ids = self.with_groups(ids);
        let (kx, ky) = (to[2] / from[2].max(0.01), to[3] / from[3].max(0.01));
        self.each(&ids, |o| {
            let r = &mut o.rect_pt;
            r[0] = to[0] + (r[0] - from[0]) * kx;
            r[1] = to[1] + (r[1] - from[1]) * ky;
            r[2] = (r[2] * kx).max(1.0);
            r[3] = (r[3] * ky).max(if r[3] < 1.0 { 0.0 } else { 1.0 });
        });
    }

    pub fn align(&mut self, ids: &[u64], op: AlignOp, to: AlignTo) {
        // A group lines up as one piece.
        let ids = self.with_groups(ids);
        let mut pieces: Vec<(Vec<u64>, [f32; 4])> = Vec::new();
        let mut groups: HashMap<u64, usize> = HashMap::new();
        for o in self.objects().iter().filter(|o| ids.contains(&o.id) && !o.locked) {
            let b = object_bounds(o);
            match o.group_id.and_then(|g| groups.get(&g).copied()) {
                Some(i) => {
                    pieces[i].0.push(o.id);
                    pieces[i].1 = union([pieces[i].1, b].into_iter()).unwrap_or(b);
                }
                None => {
                    if let Some(g) = o.group_id {
                        groups.insert(g, pieces.len());
                    }
                    pieces.push((vec![o.id], b));
                }
            }
        }
        let [pw, ph] = self.page_dims_pt();
        let m = self.margins;
        // One object alone has only the page to line up with.
        let to = if to == AlignTo::Selection && pieces.len() < 2 { AlignTo::Margins } else { to };
        let area = match to {
            AlignTo::Selection => union(pieces.iter().map(|p| p.1)),
            AlignTo::Margins => Some([m.left, m.top, pw - m.left - m.right, ph - m.top - m.bottom]),
            AlignTo::Page => Some([0.0, 0.0, pw, ph]),
        };
        let Some([ax, ay, aw, ah]) = area else { return };
        let mut moves: Vec<(Vec<u64>, f32, f32)> = Vec::new();
        match op {
            AlignOp::DistributeH | AlignOp::DistributeV => {
                let i = if op == AlignOp::DistributeH { 0 } else { 1 };
                pieces.sort_by(|a, b| a.1[i].total_cmp(&b.1[i]));
                let (start, room) = if i == 0 { (ax, aw) } else { (ay, ah) };
                let total: f32 = pieces.iter().map(|p| p.1[i + 2]).sum();
                if pieces.len() < 2 || (to == AlignTo::Selection && pieces.len() < 3) {
                    return;
                }
                let gap = (room - total) / (pieces.len() - 1) as f32;
                let mut at = start;
                for (ids, b) in pieces {
                    let d = at - b[i];
                    moves.push(if i == 0 { (ids, d, 0.0) } else { (ids, 0.0, d) });
                    at += b[i + 2] + gap;
                }
            }
            _ => {
                for (ids, [x, y, w, h]) in pieces {
                    let (dx, dy) = match op {
                        AlignOp::Left => (ax - x, 0.0),
                        AlignOp::Right => (ax + aw - x - w, 0.0),
                        AlignOp::CenterH => (ax + (aw - w) / 2.0 - x, 0.0),
                        AlignOp::Top => (0.0, ay - y),
                        AlignOp::Bottom => (0.0, ay + ah - y - h),
                        _ => (0.0, ay + (ah - h) / 2.0 - y),
                    };
                    moves.push((ids, dx, dy));
                }
            }
        }
        for (ids, dx, dy) in moves {
            self.each(&ids, |o| {
                o.rect_pt[0] += dx;
                o.rect_pt[1] += dy;
            });
        }
    }

    /// Make a box whose text fit is Grow tall enough for its text.
    pub fn settle(&mut self, id: u64) {
        let Some(PubObjectKind::TextBox(t)) = self.find_object(id).map(|o| &o.kind) else { return };
        if t.rich.fit != TextFit::GrowBox || t.linked_next.is_some() || t.linked_prev.is_some() {
            return;
        }
        if t.rich.direction != TextFlowDirection::Horizontal {
            return;
        }
        let Some(frame) = self.find_object(id).map(|o| Frame::of_object(self, o, t)) else { return };
        let mut story = Story::of_box(t);
        if story.base.lang.is_empty() {
            story.base.lang.clone_from(&self.settings.language);
        }
        let need = needed_height(&story, frame, t.rich.drop_cap.as_ref());
        if let Some(o) = self.find_object_mut(id) {
            o.rect_pt[3] = need.max(12.0);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Pages
    // -----------------------------------------------------------------------------------------

    pub fn move_page(&mut self, from: usize, to: usize) {
        if from < self.pages.len() && to < self.pages.len() && from != to {
            let p = self.pages.remove(from);
            self.pages.insert(to, p);
            self.active_page = to;
            self.dirty = true;
        }
    }

    /// Copy page `index` after itself.
    pub fn copy_page(&mut self, index: usize) {
        let Some(mut page) = self.pages.get(index).cloned() else { return };
        page.id = self.alloc_id();
        page.section = None;
        let mut objects = std::mem::take(&mut page.objects);
        self.renumber(&mut objects);
        page.objects = objects;
        self.pages.insert(index + 1, page);
        self.active_page = index + 1;
        self.dirty = true;
    }

    /// Delete a page, keeping the stories that run through it whole.
    pub fn remove_page(&mut self, index: usize) -> bool {
        if self.pages.len() < 2 || index >= self.pages.len() {
            return false;
        }
        let ids: Vec<u64> = self.pages[index].objects.iter().map(|o| o.id).collect();
        for id in ids {
            self.unthread(id);
        }
        self.pages.remove(index);
        self.active_page = self.active_page.min(self.pages.len() - 1);
        self.dirty = true;
        true
    }

    /// Change the page size. With `scale`, objects keep their place and proportion.
    pub fn resize_pages(&mut self, size: PageSizePreset, orientation: Orientation, scale: bool) {
        let [w0, h0] = self.page_dims_pt();
        self.page_size = size;
        self.orientation = orientation;
        let [w1, h1] = self.page_dims_pt();
        if scale && (w0, h0) != (w1, h1) {
            let k = (w1 / w0).min(h1 / h0);
            let (dx, dy) = ((w1 - w0 * k) / 2.0, (h1 - h0 * k) / 2.0);
            for o in self.pages.iter_mut().flat_map(|p| &mut p.objects).chain(self.masters.iter_mut().flat_map(|m| &mut m.objects)) {
                scale_object(o, k, dx, dy);
            }
        }
        // Margins meant for a letter leave no room on a label.
        let m = &mut self.margins;
        for (a, b, side) in [(&mut m.left, &mut m.right, w1), (&mut m.top, &mut m.bottom, h1)] {
            if *a + *b > side * 0.5 {
                (*a, *b) = (side * 0.1, side * 0.1);
            }
        }
        self.dirty = true;
    }

    pub fn add_master(&mut self, copy_of: Option<u64>) -> u64 {
        let id = self.alloc_id();
        let letter = (b'A' + (self.masters.len() % 26) as u8) as char;
        let mut m = copy_of.and_then(|c| self.masters.iter().find(|m| m.id == c)).cloned().unwrap_or_else(|| MasterPage {
            id,
            name: String::new(),
            header_text: String::new(),
            footer_text: String::new(),
            show_page_number: false,
            accent: self.palette().primary,
            objects: Vec::new(),
            background: PageBackground::default(),
            background_fill: None,
        });
        m.id = id;
        m.name = format!("Master {letter}");
        let mut objects = std::mem::take(&mut m.objects);
        self.renumber(&mut objects);
        m.objects = objects;
        self.masters.push(m);
        self.dirty = true;
        id
    }

    pub fn remove_master(&mut self, id: u64) -> bool {
        if self.masters.len() < 2 {
            return false;
        }
        self.masters.retain(|m| m.id != id);
        let first = self.masters.first().map(|m| m.id);
        for p in self.pages.iter_mut().filter(|p| p.master_id == Some(id)) {
            p.master_id = first;
        }
        self.dirty = true;
        true
    }

    // -----------------------------------------------------------------------------------------
    // Whole publication
    // -----------------------------------------------------------------------------------------

    /// Recolour everything drawn in the old scheme's colours with `new`'s.
    pub fn recolor(&mut self, new: ColorPalette) {
        let old = self.palette();
        let pairs = [
            (old.primary, new.primary),
            (old.secondary, new.secondary),
            (old.accent1, new.accent1),
            (old.accent2, new.accent2),
            (old.accent3, new.accent3),
            (old.text_dark, new.text_dark),
            (old.muted, new.muted),
        ];
        let map = |c: &mut Rgba| {
            if let Some((_, n)) = pairs.iter().find(|(o, _)| o[..3] == c[..3]) {
                c[..3].copy_from_slice(&n[..3]);
            }
        };
        for m in &mut self.masters {
            map(&mut m.accent);
        }
        let pages = self.pages.iter_mut().map(|p| (&mut p.background, &mut p.background_fill));
        let masters = self.masters.iter_mut().map(|m| (&mut m.background, &mut m.background_fill));
        for (background, fill) in pages.chain(masters) {
            match background {
                PageBackground::Solid(c) => map(c),
                PageBackground::TopGradient(a, b) => {
                    map(a);
                    map(b);
                }
            }
            if let Some(f) = fill {
                map_fill(f, &map);
            }
        }
        for o in self.pages.iter_mut().flat_map(|p| &mut p.objects).chain(self.masters.iter_mut().flat_map(|m| &mut m.objects)) {
            map_object(o, &map);
        }
        self.dirty = true;
    }

    pub fn set_color_scheme(&mut self, scheme: ColorSchemeId) {
        self.recolor(scheme.palette());
        self.color_scheme = scheme;
        self.settings.custom_colors = None;
    }

    pub fn set_custom_colors(&mut self, colors: ColorPalette) {
        self.recolor(colors);
        self.settings.custom_colors = Some(CustomColors(colors));
    }

    /// Text in the old scheme's fonts takes the new scheme's.
    pub fn set_font_scheme(&mut self, scheme: &str) {
        let (h0, b0) = self.scheme_fonts();
        self.font_scheme = scheme.to_owned();
        let (h1, b1) = self.scheme_fonts();
        let map = |f: &mut String, big: bool| {
            let plain = matches!(f.as_str(), "" | "Sans");
            if *f == h0 && h0 != b0 || plain && big {
                f.clone_from(&h1);
            } else if *f == b0 || plain {
                f.clone_from(&b1);
            }
        };
        for o in self.pages.iter_mut().flat_map(|p| &mut p.objects).chain(self.masters.iter_mut().flat_map(|m| &mut m.objects)) {
            if let PubObjectKind::WordArt(w) = &mut o.kind {
                map(w.style.font.get_or_insert_default(), true);
            }
            if let PubObjectKind::Table(t) = &mut o.kind {
                map(t.layout.font.get_or_insert_default(), false);
            }
            if let Some(t) = text_of_mut(o) {
                map(&mut t.font_family, t.font_size >= 16.0);
                for s in &mut t.rich.spans {
                    if let Some(f) = &mut s.fmt.font {
                        map(f, false);
                    }
                }
            }
        }
        self.dirty = true;
    }

    /// A publication with only `ids` in it, from the corner of its page, to keep as a building block.
    pub fn only(&self, ids: &[u64], name: &str) -> Publication {
        let mut new = Self::from_template(TemplateKind::BlankLetter);
        name.clone_into(&mut new.title);
        new.mail_merge.rows.clear();
        new.next_id = new.next_id.max(self.next_id);
        let objects: Vec<PubObject> = self.objects().iter().filter(|o| ids.contains(&o.id)).cloned().collect();
        let [x, y, ..] = union(objects.iter().map(object_bounds)).unwrap_or_default();
        new.paste(&objects, [-x, -y]);
        new
    }

    /// Move the content into another template: its stories fill the template's text boxes in
    /// order, its pictures the picture frames, and what is left over waits beside the first page.
    pub fn change_template(&mut self, kind: TemplateKind) {
        self.change_template_with_locale(kind, crate::dates::Locale::resolve(Some(&self.settings.language)));
    }

    /// Move the content into another template, localizing built-in calendar blocks to `locale`.
    pub fn change_template_with_locale(&mut self, kind: TemplateKind, locale: crate::dates::Locale) {
        let old = self.clone();
        let mut new = Self::from_template_with_locale(kind, locale);
        new.title.clone_from(&old.title);
        new.file_path.clone_from(&old.file_path);
        new.business_info = old.business_info.clone();
        new.mail_merge = old.mail_merge.clone();
        new.settings = old.settings.clone();
        new.next_id = new.next_id.max(old.next_id);
        let mut texts: Vec<PubObject> = Vec::new();
        let mut pictures: Vec<PubObject> = Vec::new();
        let mut rest: Vec<PubObject> = Vec::new();
        for o in old.pages.iter().flat_map(|p| p.objects.iter()) {
            match &o.kind {
                PubObjectKind::TextBox(t) if !t.text.trim().is_empty() => texts.push(o.clone()),
                PubObjectKind::TextBox(_) => {}
                PubObjectKind::Picture(p) if p.image_png.is_some() => pictures.push(o.clone()),
                PubObjectKind::Picture(_) => {}
                _ => rest.push(o.clone()),
            }
        }
        let (mut texts, mut pictures) = (texts.into_iter(), pictures.into_iter());
        for o in new.pages.iter_mut().flat_map(|p| &mut p.objects) {
            match &mut o.kind {
                PubObjectKind::TextBox(t) => {
                    if let Some(PubObjectKind::TextBox(from)) = texts.next().map(|o| o.kind) {
                        t.text = from.text;
                        t.rich.spans = from.rich.spans;
                        t.rich.paras = from.rich.paras;
                    }
                }
                PubObjectKind::Picture(p) => {
                    if let Some(PubObjectKind::Picture(from)) = pictures.next().map(|o| o.kind) {
                        (p.image_png, p.edit, p.caption) = (from.image_png, from.edit, from.caption);
                    }
                }
                _ => {}
            }
        }
        rest.splice(0..0, texts.chain(pictures));
        new.active_page = 0;
        new.renumber(&mut rest);
        let [w, _] = new.page_dims_pt();
        let mut y = 20.0;
        for o in &mut rest {
            (o.rect_pt[0], o.rect_pt[1]) = (w + 36.0, y);
            y += (o.rect_pt[3] + 12.0).min(150.0);
        }
        if let Some(p) = new.pages.first_mut() {
            p.objects.extend(rest);
        }
        new.dirty = true;
        *self = new;
    }

    /// A new publication with the pages repeated and filled in for every included recipient.
    pub fn merged(&self) -> Self {
        let mut out = self.clone();
        out.pages.clear();
        for r in self.mail_merge.included() {
            for (i, page) in self.pages.iter().enumerate() {
                let mut page = page.clone();
                for o in &mut page.objects {
                    self.fill_in(o, i, r);
                }
                page.id = out.alloc_id();
                let mut objects = std::mem::take(&mut page.objects);
                out.renumber(&mut objects);
                page.objects = objects;
                out.pages.push(page);
            }
        }
        if out.pages.is_empty() {
            out.pages = self.pages.clone();
        }
        out.mail_merge = MailMergeState::empty();
        out.active_page = 0;
        out.file_path = None;
        out.title = format!("{} (merged)", self.title.trim_end_matches(".pubx"));
        out.dirty = true;
        out
    }

    /// Read in the pictures that this publication's picture fields name.
    pub fn gather_merge_pictures(&mut self) -> (usize, Vec<String>) {
        let lists = self.pages.iter().map(|p| &p.objects).chain(self.masters.iter().map(|m| &m.objects));
        let fields: HashSet<String> = lists
            .flatten()
            .filter_map(|o| match &o.kind {
                PubObjectKind::Picture(p) => p.field.clone(),
                _ => None,
            })
            .collect();
        let beside = self.file_path.as_ref().and_then(|p| std::path::Path::new(p).parent()).map(std::path::Path::to_path_buf);
        let (mut found, mut missing) = (0, Vec::new());
        for f in fields {
            let (n, m) = self.mail_merge.gather_pictures(&f, beside.as_deref());
            found += n;
            missing.extend(m);
        }
        (found, missing)
    }

    /// Put one record's values into an object for good.
    fn fill_in(&self, o: &mut PubObject, page: usize, record: usize) {
        if let PubObjectKind::Picture(p) = &mut o.kind
            && let Some(name) = p.field.take()
        {
            p.image_png = self.mail_merge.picture(record, &name).cloned();
            p.credit = None;
            if let Some([iw, ih]) = p.image_png.as_ref().and_then(|b| crate::picture::load(b, &p.edit)).map(|p| [p.pixels.width(), p.pixels.height()])
            {
                let [x, y, w, h] = o.rect_pt;
                let k = (w / iw.max(1) as f32).min(h / ih.max(1) as f32);
                let (nw, nh) = (iw as f32 * k, ih as f32 * k);
                o.rect_pt = [x + (w - nw) / 2.0, y + (h - nh) / 2.0, nw, nh];
            }
        }
        let cx = crate::fields::FieldContext { publication: self, page, record: Some(record), now: chrono::Local::now() };
        // Only merge codes: page numbers and dates stay alive.
        let merge_only = |t: &str, r: &RichText| -> Option<(String, RichText)> {
            let mut guarded = t.to_owned();
            for keep in [crate::fields::PAGE_NUMBER, crate::fields::PAGE_COUNT, crate::fields::DATE, crate::fields::TIME] {
                guarded = guarded.replace(&format!("<<{keep}>>"), &format!("\u{1}{}\u{2}", &keep[..keep.len() - 2]));
            }
            let (mut s, r) = cx.resolve(&guarded, r)?;
            for keep in [crate::fields::PAGE_NUMBER, crate::fields::PAGE_COUNT, crate::fields::DATE, crate::fields::TIME] {
                s = s.replace(&format!("\u{1}{}\u{2}", &keep[..keep.len() - 2]), &format!("<<{keep}>>"));
            }
            Some((s, r))
        };
        match &mut o.kind {
            PubObjectKind::Table(t) => {
                let (rows, cols) = (t.rows, t.cols);
                for (r, c) in (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))) {
                    t.with_cell(r, c, |tb| {
                        if let Some((s, rich)) = merge_only(&tb.text, &tb.rich) {
                            (tb.text, tb.rich) = (s, rich);
                        }
                    });
                }
            }
            PubObjectKind::WordArt(w) => {
                if let Some((s, _)) = merge_only(&w.text, &RichText::default()) {
                    w.text = s;
                }
            }
            PubObjectKind::BuildingBlock(b) => {
                for f in [&mut b.title, &mut b.body] {
                    if let Some((s, _)) = merge_only(f, &RichText::default()) {
                        *f = s;
                    }
                }
            }
            _ => {
                if let Some(t) = text_of_mut(o)
                    && let Some((s, r)) = merge_only(&t.text, &t.rich)
                {
                    (t.text, t.rich) = (s, r);
                }
            }
        }
        if let Some(l) = &mut o.props.link
            && let Some((s, _)) = cx.resolve(l, &RichText::default())
        {
            *l = s;
        }
    }

    /// Catalogue pages: the objects `ids` repeated once per recipient in a grid inside the margins,
    /// on new pages at the end. Returns how many pages were added.
    pub fn catalog_merge(&mut self, ids: &[u64], cols: usize, rows: usize) -> Result<usize, String> {
        let ids = self.with_groups(ids);
        let Some(area) = self.bounds_of(&ids) else { return Err("Select the objects that make up one entry first.".to_owned()) };
        let records = self.mail_merge.included();
        if records.is_empty() {
            return Err("The recipient list has no records to merge.".to_owned());
        }
        let (cols, rows) = (cols.clamp(1, 50), rows.clamp(1, 50));
        let sample: Vec<PubObject> = self.objects().iter().filter(|o| ids.contains(&o.id)).cloned().collect();
        let [pw, ph] = self.page_dims_pt();
        let m = self.margins;
        let cell = [(pw - m.left - m.right) / cols as f32, (ph - m.top - m.bottom) / rows as f32];
        let k = (cell[0] * 0.96 / area[2].max(1.0)).min(cell[1] * 0.96 / area[3].max(1.0)).min(1.0);
        let template = self.pages[self.active_page].clone();
        let source = self.active_page;
        let mut added = 0;
        for chunk in records.chunks(cols * rows) {
            let mut objects = Vec::new();
            for (i, r) in chunk.iter().enumerate() {
                let mut entry = sample.clone();
                let x = m.left + (i % cols) as f32 * cell[0] + (cell[0] - area[2] * k) / 2.0;
                let y = m.top + (i / cols) as f32 * cell[1] + (cell[1] - area[3] * k) / 2.0;
                for o in &mut entry {
                    self.fill_in(o, source, *r);
                    scale_object(o, k, x - area[0] * k, y - area[1] * k);
                }
                self.renumber(&mut entry);
                objects.extend(entry);
            }
            let id = self.alloc_id();
            let name = format!("Catalog {}", added + 1);
            self.pages.push(PubPage { id, name, objects, section: None, ..template.clone() });
            added += 1;
        }
        self.dirty = true;
        Ok(added)
    }
}

fn center([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

fn union(it: impl Iterator<Item = [f32; 4]>) -> Option<[f32; 4]> {
    it.reduce(|a, b| {
        let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
        [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
    })
}

fn turn_about(o: &mut PubObject, degrees: f32, (px, py): (f32, f32)) {
    let (s, c) = degrees.to_radians().sin_cos();
    let (cx, cy) = center(o.rect_pt);
    let (dx, dy) = (cx - px, cy - py);
    o.rect_pt[0] += px + dx * c - dy * s - cx;
    o.rect_pt[1] += py + dx * s + dy * c - cy;
    o.rotation_deg = (o.rotation_deg + degrees).rem_euclid(360.0);
}

/// Scale an object with its text and lines, then move it.
fn scale_object(o: &mut PubObject, k: f32, dx: f32, dy: f32) {
    let r = &mut o.rect_pt;
    *r = [r[0] * k + dx, r[1] * k + dy, r[2] * k, r[3] * k];
    if let Some(t) = text_of_mut(o) {
        t.font_size *= k;
        t.margin_pt *= k;
        t.stroke_width *= k;
        for s in &mut t.rich.spans {
            s.fmt.size = s.fmt.size.map(|v| v * k);
        }
    }
    match &mut o.kind {
        PubObjectKind::Table(t) => {
            t.font_size *= k;
            t.border_width *= k;
        }
        PubObjectKind::WordArt(w) => w.font_size *= k,
        PubObjectKind::Shape(s) => s.stroke_width *= k,
        PubObjectKind::Picture(p) => p.border_width *= k,
        _ => {}
    }
}

fn map_fill(f: &mut FillStyle, map: &impl Fn(&mut Rgba)) {
    match f {
        FillStyle::Linear { stops, .. } | FillStyle::Radial { stops, .. } | FillStyle::Rectangular { stops, .. } => {
            stops.iter_mut().for_each(|s| map(&mut s.color))
        }
        FillStyle::Pattern { fore, back, .. } => {
            map(fore);
            map(back);
        }
        FillStyle::Picture { .. } => {}
    }
}

fn map_shadow(s: &mut Shadow, map: &impl Fn(&mut Rgba)) {
    // Its opacity is its own, and the scheme's colours are solid.
    let keep = |c: &mut Rgba| {
        let mut solid = [c[0], c[1], c[2], 255];
        map(&mut solid);
        c[..3].copy_from_slice(&solid[..3]);
    };
    keep(&mut s.color);
    if let Some((c, _)) = &mut s.second {
        keep(c);
    }
}

fn map_look(l: &mut TextLook, map: &impl Fn(&mut Rgba)) {
    if let Some(f) = &mut l.fill {
        map_fill(f, map);
    }
    if let Some((c, _)) = &mut l.outline {
        map(c);
    }
    if let Some(g) = &mut l.glow {
        map(&mut g.color);
    }
    if let Some(s) = &mut l.shadow {
        map_shadow(s, map);
    }
}

fn map_text(t: &mut TextBoxData, map: &impl Fn(&mut Rgba)) {
    for c in [&mut t.color, &mut t.fill, &mut t.stroke] {
        map(c);
    }
    if let Some(c) = t.rich.drop_cap.as_mut().and_then(|d| d.color.as_mut()) {
        map(c);
    }
    for look in t.rich.spans.iter_mut().map(|s| &mut s.fmt.look).chain([&mut t.rich.base.look]).flatten() {
        map_look(std::sync::Arc::make_mut(look), map);
    }
    for s in &mut t.rich.spans {
        for c in [&mut s.fmt.color, &mut s.fmt.highlight].into_iter().flatten() {
            map(c);
        }
        if let Some(o) = &s.fmt.object {
            let mut new = InlineObject::clone(o);
            map_object(&mut new.object, map);
            s.fmt.object = Some(Inline::new(new.place, new.object));
        }
    }
}

fn map_object(o: &mut PubObject, map: &impl Fn(&mut Rgba)) {
    if let Some(f) = &mut o.props.fill {
        map_fill(f, map);
    }
    if let Some(b) = &mut o.props.border_art {
        map(&mut b.color);
        b.second.iter_mut().for_each(map);
    }
    if let Some(s) = &mut o.props.shadow {
        map_shadow(s, map);
    }
    if let Some(g) = &mut o.props.glow {
        map(&mut g.color);
    }
    o.props.solid.iter_mut().filter_map(|s| s.color.as_mut()).for_each(map);
    match &mut o.kind {
        PubObjectKind::TextBox(t) => map_text(t, map),
        PubObjectKind::Shape(s) => {
            map(&mut s.fill);
            map(&mut s.stroke);
            s.fill_end.iter_mut().for_each(map);
            if let Some(f) = &mut s.style.fill {
                map_fill(f, map);
            }
            if let Some(t) = &mut s.style.text {
                map_text(t, map);
            }
        }
        PubObjectKind::Picture(p) => {
            map(&mut p.tint);
            map(&mut p.border_color);
        }
        PubObjectKind::Table(t) => {
            for c in [&mut t.header_fill, &mut t.stripe_fill, &mut t.border_color] {
                map(c);
            }
            for (_, _, s) in &mut t.layout.cells {
                s.fill.iter_mut().for_each(map);
            }
        }
        PubObjectKind::WordArt(w) => {
            map(&mut w.fill);
            map(&mut w.outline);
            if let Some(f) = &mut w.style.fill {
                map_fill(f, map);
            }
        }
        PubObjectKind::BuildingBlock(b) => {
            for c in [&mut b.accent, &mut b.background, &mut b.text_color] {
                map(c);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

impl TextBoxData {
    /// Replace `range` by `with`, keeping the formatting around it.
    pub fn replace(&mut self, range: std::ops::Range<usize>, with: &str) {
        if range.start > range.end || !self.text.is_char_boundary(range.start) || !self.text.is_char_boundary(range.end.min(self.text.len())) {
            return;
        }
        let range = range.start..range.end.min(self.text.len());
        self.rich.splice(&self.text, range.start, range.len(), with);
        self.text.replace_range(range, with);
    }

    /// Paragraphs the byte range touches.
    pub fn paragraphs_in(&self, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let count = |to: usize| self.text.as_bytes()[..to.min(self.text.len())].iter().filter(|b| **b == b'\n').count();
        let first = count(range.start);
        let mut last = count(range.end);
        // A selection ending at the very start of a paragraph does not reach into it.
        if last > first && range.end > 0 && self.text.as_bytes().get(range.end - 1) == Some(&b'\n') {
            last -= 1;
        }
        first..last + 1
    }

    /// Change the case of `range`; returns the new end of it.
    pub fn change_case(&mut self, range: std::ops::Range<usize>, op: CaseOp) -> usize {
        let Some(old) = self.text.get(range.clone()).map(str::to_owned) else { return range.end };
        let mut start_of_sentence = true;
        let mut start_of_word = true;
        let mut at = range.start;
        for c in old.chars() {
            let up = match op {
                CaseOp::Upper => true,
                CaseOp::Lower => false,
                CaseOp::Toggle => c.is_lowercase(),
                CaseOp::Title => start_of_word,
                CaseOp::Sentence => start_of_sentence && c.is_alphabetic(),
            };
            let new: String = if up { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
            if c.is_alphanumeric() {
                (start_of_sentence, start_of_word) = (false, false);
            } else {
                start_of_word = !matches!(c, '\'' | '\u{2019}');
                start_of_sentence |= matches!(c, '.' | '!' | '?' | '\n');
            }
            let len = c.len_utf8();
            if self.text.get(at..at + len) != Some(new.as_str()) {
                // Character by character, so formatting inside a word stays where it is.
                let keep = self.rich.patch_at(at);
                self.replace(at..at + len, &new);
                self.rich.clear_format(at..at + new.len());
                self.rich.format(at..at + new.len(), &keep);
            }
            at += new.len();
        }
        at
    }

    /// The size of the largest text, scaled a step up or down the font size list.
    pub fn step_size(size: f32, up: bool) -> f32 {
        const STEPS: [f32; 24] = [
            6.0, 7.0, 8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 36.0, 48.0, 72.0, 96.0, 120.0, 160.0, 200.0,
            300.0,
        ];
        if up {
            STEPS.into_iter().find(|s| *s > size + 0.01).unwrap_or(size + 50.0)
        } else {
            STEPS.into_iter().rev().find(|s| *s < size - 0.01).unwrap_or((size - 1.0).max(1.0))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Find and replace
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FindOptions {
    pub match_case: bool,
    pub whole_word: bool,
}

/// Text found in an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// `None` on a master page.
    pub page: Option<usize>,
    pub object: u64,
    pub part: TextPart,
    pub range: std::ops::Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextPart {
    Body,
    Cell(usize, usize),
    BlockTitle,
    BlockBody,
    Caption,
}

fn text_parts(o: &PubObject) -> Vec<(TextPart, &str)> {
    match &o.kind {
        PubObjectKind::TextBox(t) => vec![(TextPart::Body, &t.text)],
        PubObjectKind::Shape(s) => s.style.text.iter().map(|t| (TextPart::Body, t.text.as_str())).collect(),
        PubObjectKind::WordArt(w) => vec![(TextPart::Body, &w.text)],
        PubObjectKind::Table(t) => {
            t.cells.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().map(move |(c, s)| (TextPart::Cell(r, c), s.as_str()))).collect()
        }
        PubObjectKind::BuildingBlock(b) => vec![(TextPart::BlockTitle, &b.title), (TextPart::BlockBody, &b.body)],
        PubObjectKind::Picture(p) if p.show_caption => vec![(TextPart::Caption, &p.caption)],
        PubObjectKind::Picture(_) => Vec::new(),
    }
}

/// Where `needle` is in `hay`, compared character by character so byte offsets stay right when
/// letters change length with their case.
pub fn find_in(hay: &str, needle: &str, opts: &FindOptions) -> Vec<std::ops::Range<usize>> {
    let fold = |c: char| if opts.match_case { c } else { c.to_lowercase().next().unwrap_or(c) };
    let want: Vec<char> = needle.chars().map(fold).collect();
    if want.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = hay.char_indices().map(|(i, c)| (i, fold(c))).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + want.len() <= chars.len() {
        if chars[i..i + want.len()].iter().map(|c| c.1).eq(want.iter().copied()) {
            let start = chars[i].0;
            let end = chars.get(i + want.len()).map_or(hay.len(), |c| c.0);
            let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            if !opts.whole_word || !word(hay[..start].chars().next_back()) && !word(hay[end..].chars().next()) {
                out.push(start..end);
                i += want.len();
                continue;
            }
        }
        i += 1;
    }
    out
}

impl Publication {
    /// Every place `needle` is in the publication, in page order.
    pub fn find_text(&self, needle: &str, opts: &FindOptions) -> Vec<Found> {
        let hits = |(page, object, part, text): (Option<usize>, u64, TextPart, &str)| {
            find_in(text, needle, opts).into_iter().map(|range| Found { page, object, part, range }).collect::<Vec<_>>()
        };
        self.texts().flat_map(hits).collect()
    }

    /// Every text there is, with its page (`None` on a master page) and where it is.
    pub fn texts(&self) -> impl Iterator<Item = (Option<usize>, u64, TextPart, &str)> {
        let pages = self.pages.iter().enumerate().map(|(i, p)| (Some(i), &p.objects));
        let lists = pages.chain(self.masters.iter().map(|m| (None, &m.objects)));
        lists.flat_map(|(page, list)| list.iter().flat_map(move |o| text_parts(o).into_iter().map(move |(part, t)| (page, o.id, part, t))))
    }

    /// The languages marked in a text of [`Publication::texts`].
    pub fn languages_in(&self, object: u64, part: TextPart) -> Vec<(std::ops::Range<usize>, String)> {
        let Some(o) = self.find_object(object) else { return Vec::new() };
        match (part, &o.kind) {
            (TextPart::Cell(r, c), PubObjectKind::Table(t)) => {
                crate::render::table_cell(t, r, c).map(|t| languages(&t.text, &t.rich)).unwrap_or_default()
            }
            _ => text_of(o).map(|t| languages(&t.text, &t.rich)).unwrap_or_default(),
        }
    }

    pub fn replace_found(&mut self, f: &Found, with: &str) -> bool {
        let Some(o) = self.find_object_mut(f.object) else { return false };
        let swap = |s: &mut String| {
            let ok = s.get(f.range.clone()).is_some();
            if ok {
                s.replace_range(f.range.clone(), with);
            }
            ok
        };
        let done = match (f.part, &mut o.kind) {
            (TextPart::Body, PubObjectKind::WordArt(w)) => swap(&mut w.text),
            (TextPart::Body, _) => match text_of_mut(o) {
                Some(t) if t.text.get(f.range.clone()).is_some() => {
                    t.replace(f.range.clone(), with);
                    true
                }
                _ => false,
            },
            (TextPart::Cell(r, c), PubObjectKind::Table(t)) => t
                .with_cell(r, c, |tb| {
                    let ok = tb.text.get(f.range.clone()).is_some();
                    tb.replace(f.range.clone(), with);
                    ok
                })
                .unwrap_or_default(),
            (TextPart::BlockTitle, PubObjectKind::BuildingBlock(b)) => swap(&mut b.title),
            (TextPart::BlockBody, PubObjectKind::BuildingBlock(b)) => swap(&mut b.body),
            (TextPart::Caption, PubObjectKind::Picture(p)) => swap(&mut p.caption),
            _ => false,
        };
        self.dirty |= done;
        done
    }

    /// Replace every match; returns how many.
    pub fn replace_all(&mut self, needle: &str, with: &str, opts: &FindOptions) -> usize {
        let found = self.find_text(needle, opts);
        // From the end, so earlier ranges stay right.
        found.iter().rev().filter(|f| self.replace_found(f, with)).count()
    }

    /// Words in all text, for the status bar.
    pub fn word_count(&self) -> usize {
        self.pages.iter().flat_map(|p| &p.objects).flat_map(text_parts).map(|(_, t)| t.split_whitespace().count()).sum()
    }

    /// Text boxes whose text does not fit, with the bytes left over.
    pub fn overflowing(&self) -> Vec<(u64, usize)> {
        let r = Renderer::new(self, RenderOptions { record: self.preview_record(), ..Default::default() });
        let mut out = Vec::new();
        for (i, p) in self.pages.iter().enumerate() {
            for (k, o) in p.objects.iter().enumerate() {
                if let Some((c, at)) = r.box_layout(o, i, &p.objects[k + 1..])
                    && at + 1 == c.boxes.len()
                    && let Some(from) = c.layout.overflow
                {
                    let left = c.text.len() - from;
                    if !c.text[from..].trim().is_empty() {
                        out.push((o.id, left));
                    }
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------------------------

pub const MAX_ROWS: usize = 200;
pub const MAX_COLS: usize = 64;

impl TableData {
    /// Give every row `cols` cells and the table `rows` rows.
    pub fn square(&mut self) {
        self.rows = self.rows.clamp(1, MAX_ROWS);
        self.cols = self.cols.clamp(1, MAX_COLS);
        self.cells.resize_with(self.rows, Vec::new);
        for r in &mut self.cells {
            r.resize_with(self.cols, String::new);
        }
    }

    /// Insert a row before `at`, taking the neighbour's formatting.
    pub fn insert_row(&mut self, at: usize) {
        self.square();
        if self.rows >= MAX_ROWS {
            return;
        }
        let at = at.min(self.rows);
        self.cells.insert(at, vec![String::new(); self.cols]);
        self.rows += 1;
        if !self.layout.row_heights.is_empty() {
            self.layout.row_heights.resize(self.rows - 1, 1.0);
            let like = self.layout.row_heights[at.min(self.rows - 2)];
            self.layout.row_heights.insert(at, like);
        }
        for m in &mut self.layout.merges {
            if m.row >= at {
                m.row += 1;
            } else if m.row + m.rows > at {
                m.rows += 1;
            }
        }
        shift(&mut self.layout.cells, at, |c| &mut c.0, true);
    }

    pub fn insert_col(&mut self, at: usize) {
        self.square();
        if self.cols >= MAX_COLS {
            return;
        }
        let at = at.min(self.cols);
        for r in &mut self.cells {
            r.insert(at, String::new());
        }
        self.cols += 1;
        if !self.layout.col_widths.is_empty() {
            self.layout.col_widths.resize(self.cols - 1, 1.0);
            let like = self.layout.col_widths[at.min(self.cols - 2)];
            self.layout.col_widths.insert(at, like);
        }
        for m in &mut self.layout.merges {
            if m.col >= at {
                m.col += 1;
            } else if m.col + m.cols > at {
                m.cols += 1;
            }
        }
        shift(&mut self.layout.cells, at, |c| &mut c.1, true);
    }

    pub fn delete_row(&mut self, at: usize) {
        self.square();
        if self.rows < 2 || at >= self.rows {
            return;
        }
        self.cells.remove(at);
        self.rows -= 1;
        if at < self.layout.row_heights.len() {
            self.layout.row_heights.remove(at);
        }
        self.layout.merges.retain_mut(|m| {
            if m.row > at {
                m.row -= 1;
            } else if m.row + m.rows > at {
                m.rows -= 1;
            }
            m.rows > 0 && m.rows * m.cols > 1
        });
        self.layout.cells.retain(|c| c.0 != at);
        shift(&mut self.layout.cells, at, |c| &mut c.0, false);
    }

    pub fn delete_col(&mut self, at: usize) {
        self.square();
        if self.cols < 2 || at >= self.cols {
            return;
        }
        for r in &mut self.cells {
            r.remove(at);
        }
        self.cols -= 1;
        if at < self.layout.col_widths.len() {
            self.layout.col_widths.remove(at);
        }
        self.layout.merges.retain_mut(|m| {
            if m.col > at {
                m.col -= 1;
            } else if m.col + m.cols > at {
                m.cols -= 1;
            }
            m.cols > 0 && m.rows * m.cols > 1
        });
        self.layout.cells.retain(|c| c.1 != at);
        shift(&mut self.layout.cells, at, |c| &mut c.1, false);
    }

    /// Join the cells from (r0, c0) to (r1, c1), both included, gathering their text.
    pub fn merge_cells(&mut self, r0: usize, c0: usize, r1: usize, c1: usize) -> bool {
        self.square();
        let (mut r0, mut c0, mut r1, mut c1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
        if r1 >= self.rows || c1 >= self.cols {
            return false;
        }
        // Grow over merged cells that are only partly covered.
        loop {
            let before = (r0, c0, r1, c1);
            for m in &self.layout.merges {
                if m.row <= r1 && m.row + m.rows > r0 && m.col <= c1 && m.col + m.cols > c0 {
                    (r0, c0) = (r0.min(m.row), c0.min(m.col));
                    (r1, c1) = (r1.max(m.row + m.rows - 1), c1.max(m.col + m.cols - 1));
                }
            }
            (r1, c1) = (r1.min(self.rows - 1), c1.min(self.cols - 1));
            if before == (r0, c0, r1, c1) {
                break;
            }
        }
        if (r0, c0) == (r1, c1) {
            return false;
        }
        // The words of all the cells go into the first, each with the look it had.
        let first = self.cell_style(r0, c0).text;
        let (mut text, mut rich) = (String::new(), RichText::default());
        for r in r0..=r1 {
            for c in c0..=c1 {
                let s = std::mem::take(&mut self.cells[r][c]);
                let st = self.cell_style(r, c);
                self.style_cell(r, c, |s| (s.spans, s.paras) = (Vec::new(), Vec::new()));
                if s.trim().is_empty() {
                    continue;
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                let at = text.len();
                let lines = text.matches('\n').count();
                text.push_str(&s);
                if st.text != first {
                    rich.format(at..text.len(), &st.text);
                }
                for span in &st.spans {
                    rich.format(at + span.start..(at + span.end).min(text.len()), &span.fmt);
                }
                for (i, p) in st.paras.iter().enumerate() {
                    rich.format_paras(lines + i..lines + i + 1, p);
                }
            }
        }
        self.cells[r0][c0] = text;
        self.style_cell(r0, c0, |s| (s.spans, s.paras) = (rich.spans, rich.paras));
        self.layout.merges.retain(|m| !(m.row >= r0 && m.row <= r1 && m.col >= c0 && m.col <= c1));
        self.layout.merges.push(CellMerge { row: r0, col: c0, rows: r1 - r0 + 1, cols: c1 - c0 + 1 });
        true
    }

    /// Undo the merge covering (r, c).
    pub fn split_cell(&mut self, r: usize, c: usize) -> bool {
        let n = self.layout.merges.len();
        self.layout.merges.retain(|m| !m.contains(r, c));
        self.layout.merges.len() < n
    }

    pub fn cell_style(&self, r: usize, c: usize) -> CellStyle {
        self.layout.cells.iter().find(|x| (x.0, x.1) == (r, c)).map(|x| x.2.clone()).unwrap_or_default()
    }

    pub fn style_cell(&mut self, r: usize, c: usize, f: impl FnOnce(&mut CellStyle)) {
        let i = match self.layout.cells.iter().position(|x| (x.0, x.1) == (r, c)) {
            Some(i) => i,
            None => {
                self.layout.cells.push((r, c, CellStyle::default()));
                self.layout.cells.len() - 1
            }
        };
        f(&mut self.layout.cells[i].2);
        if self.layout.cells[i].2 == CellStyle::default() {
            self.layout.cells.remove(i);
        }
    }

    /// Change a cell's text as if it were a text box.
    pub fn with_cell<R>(&mut self, r: usize, c: usize, f: impl FnOnce(&mut TextBoxData) -> R) -> Option<R> {
        let mut tb = crate::render::table_cell(self, r, c)?;
        let out = f(&mut tb);
        self.set_cell(r, c, tb);
        Some(out)
    }

    /// Put back a cell's text and its formatting, as `table_cell` gave them.
    pub fn set_cell(&mut self, r: usize, c: usize, tb: TextBoxData) {
        let Some(cell) = self.cells.get_mut(r).and_then(|row| row.get_mut(c)) else { return };
        *cell = tb.text;
        let rich = tb.rich;
        self.style_cell(r, c, |s| (s.text, s.para, s.spans, s.paras) = (rich.base, rich.base_para, rich.spans, rich.paras));
    }

    /// Empty a cell of its words, keeping its look.
    pub fn clear_cell(&mut self, r: usize, c: usize) {
        if let Some(cell) = self.cells.get_mut(r).and_then(|row| row.get_mut(c)) {
            cell.clear();
            self.style_cell(r, c, |s| (s.spans, s.paras) = (Vec::new(), Vec::new()));
        }
    }

    /// Tab-separated cells (as spreadsheets put on the clipboard) into the table from (r, c) on.
    pub fn paste_cells(&mut self, r: usize, c: usize, text: &str) {
        self.square();
        for (i, line) in text.trim_end_matches('\n').lines().enumerate() {
            for (j, v) in line.split('\t').enumerate() {
                while r + i >= self.rows && self.rows < MAX_ROWS {
                    self.insert_row(self.rows);
                }
                while c + j >= self.cols && self.cols < MAX_COLS {
                    self.insert_col(self.cols);
                }
                self.clear_cell(r + i, c + j);
                if let Some(cell) = self.cells.get_mut(r + i).and_then(|x| x.get_mut(c + j)) {
                    v.trim_end_matches('\r').clone_into(cell);
                }
            }
        }
    }
}

type Styled = (usize, usize, CellStyle);

fn shift(cells: &mut [Styled], at: usize, key: impl Fn(&mut Styled) -> &mut usize, insert: bool) {
    for c in cells.iter_mut() {
        let k = key(c);
        if insert && *k >= at {
            *k += 1;
        } else if !insert && *k > at {
            *k -= 1;
        }
    }
}

/// The ready-made table designs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableFormat {
    Plain,
    Header,
    Banded,
    Grid,
    LinesOnly,
    Contrast,
    FirstColumn,
    NoBorders,
}

impl TableFormat {
    pub const ALL: [(Self, &'static str); 8] = [
        (Self::Banded, "Banded rows"),
        (Self::Header, "Header row"),
        (Self::Grid, "Grid"),
        (Self::LinesOnly, "Lines only"),
        (Self::Contrast, "Contrast"),
        (Self::FirstColumn, "First column"),
        (Self::Plain, "Plain"),
        (Self::NoBorders, "No borders"),
    ];

    pub fn apply(self, t: &mut TableData, p: &ColorPalette) {
        const CLEAR: Rgba = [0; 4];
        for (_, _, s) in &mut t.layout.cells {
            (s.fill, s.borders) = (None, None);
        }
        t.layout.text_color = None;
        (t.header_row, t.header_fill, t.stripe_fill, t.border_color, t.border_width) = match self {
            Self::Plain => (false, p.primary, [255; 4], p.muted, 0.75),
            Self::Header => (true, p.primary, [255; 4], p.muted, 0.75),
            Self::Banded => (true, p.primary, p.accent2, p.muted, 0.5),
            Self::Grid => (true, p.secondary, [255; 4], p.secondary, 1.0),
            Self::LinesOnly => (false, p.primary, CLEAR, p.primary, 0.0),
            Self::Contrast => (true, p.accent1, p.accent2, p.accent1, 1.0),
            Self::FirstColumn => (false, p.primary, [255; 4], p.muted, 0.5),
            Self::NoBorders => (false, p.primary, CLEAR, CLEAR, 0.0),
        };
        t.square();
        for r in 0..t.rows {
            match self {
                Self::LinesOnly => {
                    for c in 0..t.cols {
                        let w = if r == 0 { 1.5 } else { 0.5 };
                        t.style_cell(r, c, |s| {
                            s.fill = Some(CLEAR);
                            s.borders = Some([None, None, None, Some((p.primary, w))]);
                        });
                    }
                }
                Self::NoBorders => {
                    for c in 0..t.cols {
                        t.style_cell(r, c, |s| s.fill = Some(CLEAR));
                    }
                }
                Self::FirstColumn => t.style_cell(r, 0, |s| {
                    s.fill = Some(p.accent2);
                    s.text.bold = Some(true);
                }),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
