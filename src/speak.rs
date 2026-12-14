//! What a screen reader is told of the page: its objects in the order they are read, the one that
//! is selected, and the text being edited, letter by letter.

use egui::accesskit::{self, Action, Role, TextDirection, TextPosition, TextSelection};
use egui::{Id, Rect, Sense, Ui, UiBuilder};
use pubcraft_core::reading;
use pubcraft_core::render::TextView;

use crate::app::App;
use crate::lang::{tr, trf};

/// The most letters one piece of a line may have, as their numbers are bytes.
const RUN: usize = 255;

/// A piece of a line that runs one way.
struct Piece {
    /// Where each letter begins in the text, and the end of the last.
    at: Vec<usize>,
    value: String,
    lengths: Vec<u8>,
    /// From the piece's left edge, and how wide.
    places: Vec<(f32, f32)>,
    rtl: bool,
    /// Left, top, width and height within the frame.
    rect: [f32; 4],
}

fn pieces(v: &TextView) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for l in v.chain.layout.frame_lines(v.frame) {
        let Some(text) = v.chain.text.get(l.range.clone()) else { continue };
        let mut line: Vec<Piece> = Vec::new();
        let mut end = l.x;
        for (i, c) in text.char_indices() {
            let at = l.range.start + i;
            let stop = l.stops.iter().find(|s| s.at <= at && at < s.end);
            let rtl = stop.map_or_else(|| line.last().is_some_and(|p| p.rtl), |s| s.rtl);
            // Several letters drawn as one share its place.
            let (x, w) = stop.map_or((end, 0.0), |s| if s.at == at { (s.x, s.width) } else { (s.x + s.width, 0.0) });
            if stop.is_some() {
                end = if rtl { x } else { x + w };
            }
            if line.last().is_none_or(|p| p.rtl != rtl || p.lengths.len() == RUN) {
                line.push(Piece {
                    at: Vec::new(),
                    value: String::new(),
                    lengths: Vec::new(),
                    places: Vec::new(),
                    rtl,
                    rect: [x, l.top, 0.0, l.height],
                });
            }
            let Some(p) = line.last_mut() else { continue };
            p.at.push(at);
            p.value.push(if c == '\u{b}' { '\n' } else { c });
            p.lengths.push(c.len_utf8() as u8);
            p.places.push((x, w));
        }
        if line.is_empty() {
            line.push(Piece {
                at: Vec::new(),
                value: String::new(),
                lengths: Vec::new(),
                places: Vec::new(),
                rtl: false,
                rect: [l.x, l.top, 0.0, l.height],
            });
        }
        for p in &mut line {
            let (lo, hi) = p.places.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), (x, w)| (a.min(*x), b.max(x + w)));
            if lo < hi {
                (p.rect[0], p.rect[2]) = (lo, hi - lo);
            }
            for (x, w) in &mut p.places {
                *x = if p.rtl { p.rect[0] + p.rect[2] - *x - *w } else { *x - p.rect[0] };
            }
            let last = p.at.last().map_or(l.range.start, |a| a + p.lengths.last().map_or(0, |n| usize::from(*n)));
            p.at.push(last);
        }
        out.extend(line);
    }
    out
}

impl App {
    /// Tell of the page, when someone listens. `canvas` is what has the keyboard.
    pub fn announce(&mut self, ui: &mut Ui, canvas: Id, area: Rect) {
        let (page, pages) = (self.s.doc.active_page + 1, self.s.doc.pages.len());
        let label = if self.s.doc.editing_master { tr("Master page").to_owned() } else { trf("Page {n} of {all}", &[("n", &page), ("all", &pages)]) };
        let selected: Vec<String> = self.s.selected_objects().map(say).collect();
        let view = self.s.text_view();
        let told = ui.ctx().accesskit_node_builder(canvas, |n| {
            if view.is_some() {
                n.set_role(Role::MultilineTextInput);
                n.set_label(format!("{label}, {}", tr("text")));
                n.add_action(Action::SetTextSelection);
            } else {
                n.set_label(label);
                if !selected.is_empty() {
                    n.set_value(selected.join(", "));
                }
            }
        });
        if told.is_none() {
            return;
        }
        let inner = ui.new_child(UiBuilder::new().id_salt("spoken page").max_rect(area).accessibility_parent(canvas));
        if let Some(v) = view {
            self.announce_text(&inner, canvas, &v);
            return;
        }
        let objects = self.s.doc.objects();
        let mut press = None;
        for i in reading::order(objects) {
            let o = &objects[i];
            if !o.visible {
                continue;
            }
            let id = canvas.with(("object", o.id));
            let rect = self.view.map.rect(pubcraft_core::render::object_bounds(o));
            inner.interact(rect, id, Sense::hover());
            let chosen = self.s.selection.contains(&o.id);
            ui.ctx().accesskit_node_builder(id, |n| {
                n.set_role(match &o.kind {
                    pubcraft_core::model::PubObjectKind::Picture(_) => Role::Image,
                    pubcraft_core::model::PubObjectKind::Table(_) => Role::Table,
                    _ => Role::Group,
                });
                n.set_label(say(o));
                n.set_selected(chosen);
                n.add_action(Action::Click);
                n.set_bounds(accesskit::Rect { x0: rect.min.x.into(), y0: rect.min.y.into(), x1: rect.max.x.into(), y1: rect.max.y.into() });
            });
            if ui.ctx().input(|i| i.has_accesskit_action_request(id, Action::Click)) {
                press = Some((o.id, chosen));
            }
        }
        match press {
            // Again, to type in it.
            Some((id, true)) => {
                self.s.start_editing(id, None);
            }
            Some((id, false)) => self.s.select(vec![id]),
            None => {}
        }
    }

    fn announce_text(&mut self, ui: &Ui, canvas: Id, v: &TextView) {
        let all = pieces(v);
        let name = |i: usize| canvas.with(("words", i));
        for (i, p) in all.iter().enumerate() {
            let c = v.corners(p.rect).map(|c| self.view.map.screen(c));
            let rect = Rect::from_points(&c);
            ui.interact(rect, name(i), Sense::hover());
            ui.ctx().accesskit_node_builder(name(i), |n| {
                n.set_role(Role::TextRun);
                n.set_text_direction(if p.rtl { TextDirection::RightToLeft } else { TextDirection::LeftToRight });
                n.set_bounds(accesskit::Rect { x0: rect.min.x.into(), y0: rect.min.y.into(), x1: rect.max.x.into(), y1: rect.max.y.into() });
                let same = |o: Option<&Piece>| o.is_some_and(|o| o.rect[1] == p.rect[1] && o.at.last() == p.at.first());
                if i > 0 && same(all.get(i - 1)) {
                    n.set_previous_on_line(name(i - 1).accesskit_id());
                }
                if all.get(i + 1).is_some_and(|o| o.rect[1] == p.rect[1] && o.at.first() == p.at.last()) {
                    n.set_next_on_line(name(i + 1).accesskit_id());
                }
                n.set_value(p.value.clone());
                n.set_character_lengths(p.lengths.clone());
                n.set_character_positions(p.places.iter().map(|c| c.0 * self.view.map.z).collect::<Vec<_>>());
                n.set_character_widths(p.places.iter().map(|c| c.1 * self.view.map.z).collect::<Vec<_>>());
                let mut words = Vec::new();
                let mut before = ' ';
                for (k, c) in p.value.chars().enumerate() {
                    if c.is_alphanumeric() && !before.is_alphanumeric() && before != '\'' && before != '\u{2019}' {
                        words.push(k as u8);
                    }
                    before = c;
                }
                n.set_word_starts(words);
            });
        }
        let Some(e) = self.s.edit.as_ref() else { return };
        let place = |byte: usize| {
            let i = all.iter().position(|p| p.at.len() > 1 && p.at[0] <= byte && byte < *p.at.last().unwrap_or(&0));
            let i = i.unwrap_or_else(|| all.iter().rposition(|p| p.at.first().is_some_and(|a| *a <= byte)).unwrap_or(0));
            let letter = all.get(i).map_or(0, |p| p.at.iter().position(|a| *a >= byte).unwrap_or(p.lengths.len()));
            TextPosition { node: name(i).accesskit_id(), character_index: letter }
        };
        if !all.is_empty() {
            let (anchor, focus) = (place(e.ed.anchor), place(e.ed.caret));
            ui.ctx().accesskit_node_builder(canvas, |n| n.set_text_selection(TextSelection { anchor, focus }));
        }
        // A screen reader may put the caret somewhere.
        let byte = |p: &TextPosition| {
            let i = (0..all.len()).find(|i| name(*i).accesskit_id() == p.node)?;
            all[i].at.get(p.character_index).copied()
        };
        let asked = ui.ctx().input(|i| {
            i.accesskit_action_requests(canvas, Action::SetTextSelection).find_map(|r| match &r.data {
                Some(accesskit::ActionData::SetTextSelection(s)) => Some((byte(&s.anchor)?, byte(&s.focus)?)),
                _ => None,
            })
        });
        if let (Some((anchor, caret)), Some(e)) = (asked, self.s.edit.as_mut()) {
            (e.ed.anchor, e.ed.caret) = (anchor, caret);
        }
    }
}

/// An object in words: what it is, then what it says.
fn say(o: &pubcraft_core::model::PubObject) -> String {
    let (kind, words) = reading::describe(o);
    let kind = crate::lang::tr(kind);
    if words.is_empty() { kind.to_owned() } else { format!("{kind}: {words}") }
}
