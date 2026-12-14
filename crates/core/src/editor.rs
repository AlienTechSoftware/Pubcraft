//! Typing in a text box: the caret, the selection and what keys do, without a window.
//!
//! Positions are byte offsets into the story, always on grapheme boundaries. The window looks up
//! where the caret is drawn with [`Layout::caret`] and turns clicks into positions with
//! [`Layout::hit`].

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::layout::{CharStyle, Layout, Story};
use crate::model::TextBoxData;
use crate::props::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Editor {
    pub caret: usize,
    /// The other end of the selection.
    pub anchor: usize,
    /// Formatting chosen with nothing selected, for what is typed next.
    pub pending: Option<CharPatch>,
    /// Where up and down keep to.
    goal_x: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
    ParaUp,
    ParaDown,
    Start,
    End,
}

/// The grapheme boundary before or after `at`.
pub fn neighbour(text: &str, at: usize, forward: bool) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    if forward {
        // A few characters are enough for any cluster people type; a longer one is cut.
        let tail = window(text, at, true);
        at + tail.graphemes(true).next().map_or(0, |g| g.len())
    } else {
        let head = window(text, at, false);
        at - head.graphemes(true).next_back().map_or(0, |g| g.len())
    }
}

fn window(text: &str, at: usize, forward: bool) -> &str {
    const ROOM: usize = 256;
    if forward {
        let mut e = (at + ROOM).min(text.len());
        while !text.is_char_boundary(e) {
            e -= 1;
        }
        &text[at..e]
    } else {
        let mut s = at.saturating_sub(ROOM);
        while !text.is_char_boundary(s) {
            s += 1;
        }
        // Start at a paragraph so a cluster is not seen from its middle.
        let s = text[s..at].rfind('\n').filter(|i| s + i + 1 < at).map_or(s, |i| s + i + 1);
        &text[s..at]
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || matches!(c, '\'' | '\u{2019}')
}

/// The word, run of spaces or mark at `at`.
pub fn word_at(text: &str, at: usize) -> Range<usize> {
    let at = at.min(text.len());
    let kind = |c: char| {
        if is_word(c) {
            0
        } else if c == '\n' {
            1
        } else if c.is_whitespace() {
            2
        } else {
            3
        }
    };
    let k = match (text[at..].chars().next().map(kind), text[..at].chars().next_back().map(kind)) {
        // A click at the end of a word means that word.
        (Some(1..) | None, Some(0)) => 0,
        (Some(1) | None, _) => return at..at,
        (Some(k), _) => k,
    };
    let start = text[..at].char_indices().rev().take_while(|(_, c)| kind(*c) == k).last().map_or(at, |(i, _)| i);
    let end = text[at..].char_indices().find(|(_, c)| kind(*c) != k).map_or(text.len(), |(i, _)| at + i);
    start..end
}

impl Editor {
    pub fn at(caret: usize) -> Self {
        Self { caret, anchor: caret, ..Default::default() }
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    /// Keep both ends inside `text`, after something else changed it.
    pub fn clamp(&mut self, text: &str) {
        for p in [&mut self.caret, &mut self.anchor] {
            *p = (*p).min(text.len());
            while !text.is_char_boundary(*p) {
                *p -= 1;
            }
        }
    }

    pub fn place(&mut self, at: usize, extend: bool) {
        self.caret = at;
        if !extend {
            self.anchor = at;
        }
        self.pending = None;
        self.goal_x = None;
    }

    pub fn select_all(&mut self, text: &str) {
        (self.anchor, self.caret, self.pending) = (0, text.len(), None);
    }

    pub fn select_word(&mut self, text: &str, at: usize) {
        let w = word_at(text, at);
        (self.anchor, self.caret, self.pending) = (w.start, w.end, None);
    }

    pub fn select_para(&mut self, text: &str, at: usize) {
        let at = at.min(text.len());
        let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
        (self.anchor, self.caret, self.pending) = (start, end, None);
    }

    pub fn go(&mut self, text: &str, layout: &Layout, to: Move, extend: bool) {
        self.clamp(text);
        let sel = self.selection();
        let at = self.caret;
        // Left and right first drop a selection at its edge.
        let collapse = !extend && !sel.is_empty();
        let next = match to {
            Move::Left if collapse => sel.start,
            Move::Right if collapse => sel.end,
            Move::Left => neighbour(text, at, false),
            Move::Right => neighbour(text, at, true),
            Move::WordLeft => {
                let head = text[..at].trim_end_matches(|c: char| !is_word(c));
                head.char_indices().rev().take_while(|(_, c)| is_word(*c)).last().map_or(head.len().min(at), |(i, _)| i)
            }
            Move::WordRight => {
                let rest = &text[at..];
                let word = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
                at + rest[word..].find(is_word).map_or(rest.len(), |i| word + i)
            }
            Move::ParaUp => {
                let head = &text[..at];
                head.strip_suffix('\n').unwrap_or(head).rfind('\n').map_or(0, |i| i + 1)
            }
            Move::ParaDown => text[at..].find('\n').map_or(text.len(), |i| at + i + 1),
            Move::Start => 0,
            Move::End => text.len(),
            Move::LineStart | Move::LineEnd => match layout.line_of(at) {
                Some(l) if to == Move::LineStart => layout.lines[l].range.start,
                Some(l) => {
                    let r = &layout.lines[l].range;
                    // Before the space or break that ends the line, not at the start of the next.
                    let shown = text[r.clone()].trim_end_matches(['\n', '\u{2028}']);
                    let wrapped = r.end < text.len() && shown.len() == r.len();
                    r.start + if wrapped { shown.trim_end_matches(' ').len() } else { shown.len() }
                }
                None => at,
            },
            Move::Up | Move::Down => {
                let Some((l, x)) = layout.caret(at) else {
                    return self.settle(if to == Move::Up { 0 } else { text.len() }, extend);
                };
                let x = *self.goal_x.get_or_insert(x);
                let target = if to == Move::Up { l.checked_sub(1) } else { (l + 1 < layout.lines.len()).then_some(l + 1) };
                let next = match target {
                    Some(t) => {
                        let hit = layout.lines[t].hit(x);
                        // Past the end of a wrapped line is the next line's start.
                        let r = &layout.lines[t].range;
                        if hit >= r.end && t + 1 < layout.lines.len() && hit > r.start { neighbour(text, r.end, false).max(r.start) } else { hit }
                    }
                    None if to == Move::Up => 0,
                    None => text.len(),
                };
                let keep = self.goal_x;
                self.settle(next, extend);
                self.goal_x = keep;
                return;
            }
        };
        self.settle(next, extend);
    }

    fn settle(&mut self, at: usize, extend: bool) {
        self.place(at, extend);
    }

    // -----------------------------------------------------------------------------------------
    // Changes
    // -----------------------------------------------------------------------------------------

    /// Type or paste `s` over the selection.
    pub fn insert(&mut self, tb: &mut TextBoxData, s: &str) {
        self.clamp(&tb.text);
        let clean: String = s
            .replace("\r\n", "\n")
            .chars()
            .map(|c| if c == '\r' { '\n' } else { c })
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        let sel = self.selection();
        if clean.is_empty() && sel.is_empty() {
            return;
        }
        let pending = self.pending.take();
        tb.replace(sel.clone(), &clean);
        if let Some(p) = pending.filter(|_| !clean.is_empty()) {
            tb.rich.format(sel.start..sel.start + clean.len(), &p);
        }
        self.place(sel.start + clean.len(), false);
    }

    /// Enter: a new paragraph, or out of the list from an empty item.
    pub fn enter(&mut self, tb: &mut TextBoxData) {
        self.clamp(&tb.text);
        let para = tb.paragraphs_in(self.caret..self.caret).start;
        let style = Story::of_box(tb).para_style(para);
        let text = &tb.text;
        let start = text[..self.caret].rfind('\n').map_or(0, |i| i + 1);
        let empty = text[start..].split('\n').next().is_none_or(str::is_empty);
        if !self.has_selection() && empty && style.list != ListKind::None {
            let patch = ParaPatch { list: Some(ListKind::None), level: Some(0), ..Default::default() };
            tb.rich.format_paras(para..para + 1, &patch);
            return;
        }
        let keep = self.pending.clone();
        self.insert(tb, "\n");
        self.pending = keep;
        // A list that was told where to start counts on from there.
        let next = tb.rich.para(para + 1);
        if next.number_from.is_some()
            && let Some(p) = tb.rich.paras.get_mut(para + 1)
        {
            p.number_from = None;
        }
    }

    /// Delete the selection, or what is before or after the caret.
    pub fn delete(&mut self, tb: &mut TextBoxData, forward: bool, word: bool) {
        self.clamp(&tb.text);
        if !self.has_selection() {
            let at = self.caret;
            if !forward && !word {
                // At the start of a list item, the first press takes it out of the list.
                let start = tb.text[..at].rfind('\n').map_or(0, |i| i + 1);
                let para = tb.paragraphs_in(at..at).start;
                if start == at && tb.rich.para(para).list.is_some_and(|l| l != ListKind::None) {
                    tb.rich.format_paras(para..para + 1, &ParaPatch { list: Some(ListKind::None), level: Some(0), ..Default::default() });
                    return;
                }
            }
            self.anchor = if word {
                let mut e = Self::at(at);
                e.go(&tb.text, &Layout::default(), if forward { Move::WordRight } else { Move::WordLeft }, false);
                e.caret
            } else if forward {
                neighbour(&tb.text, at, true)
            } else if tb.text[..at].ends_with('\n') || !tb.text[..at].ends_with(|c: char| !c.is_ascii()) {
                neighbour(&tb.text, at, false)
            } else {
                // Backspace takes one accent or joined sign at a time, not the whole cluster.
                let c = tb.text[..at].chars().next_back();
                let cluster = neighbour(&tb.text, at, false);
                match c {
                    Some(c) if ('\u{300}'..='\u{36f}').contains(&c) || ('\u{590}'..='\u{6ff}').contains(&c) => at - c.len_utf8(),
                    _ => cluster,
                }
            };
        }
        let sel = self.selection();
        if sel.is_empty() {
            return;
        }
        // What is typed next looks like what was deleted.
        let look = tb.rich.patch_at(sel.start);
        tb.replace(sel.clone(), "");
        self.place(sel.start, false);
        if tb.text.is_empty() && !look.is_empty() {
            self.pending = Some(look);
        }
    }

    /// Tab and Shift+Tab in a list change its level; elsewhere Tab types a tab. Returns whether
    /// anything changed.
    pub fn tab(&mut self, tb: &mut TextBoxData, back: bool) -> bool {
        self.clamp(&tb.text);
        let paras = tb.paragraphs_in(self.selection());
        let story = Story::of_box(tb);
        let listed: Vec<(usize, u8)> =
            paras.clone().map(|p| (p, story.para_style(p))).filter(|(_, s)| s.list != ListKind::None).map(|(p, s)| (p, s.level)).collect();
        if listed.is_empty() {
            if !back {
                self.insert(tb, "\t");
            }
            return !back;
        }
        for (p, level) in listed {
            let level = if back { level.saturating_sub(1) } else { (level + 1).min(8) };
            tb.rich.format_paras(p..p + 1, &ParaPatch { level: Some(level), ..Default::default() });
        }
        true
    }

    /// Format the selection, or with none what is typed next.
    pub fn format(&mut self, tb: &mut TextBoxData, p: &CharPatch) {
        self.clamp(&tb.text);
        let sel = self.selection();
        if sel.is_empty() {
            let mut now = self.pending.take().unwrap_or_default();
            now = now.merged(p);
            self.pending = Some(now);
        } else {
            tb.rich.format(sel, p);
        }
    }

    pub fn format_paras(&mut self, tb: &mut TextBoxData, p: &ParaPatch) {
        self.clamp(&tb.text);
        let paras = tb.paragraphs_in(self.selection());
        tb.rich.format_paras(paras, p);
    }

    /// The look of the selection's start, or of what would be typed.
    pub fn style(&self, tb: &TextBoxData) -> CharStyle {
        let sel = self.selection();
        let at = sel.start.min(tb.text.len());
        let story = Story::of_box(tb);
        // Between two looks, typing takes the one before the caret.
        let look = if sel.is_empty() && at > 0 && !tb.text[..at].ends_with('\n') { neighbour(&tb.text, at, false) } else { at };
        let st = story.style_at(look);
        match &self.pending {
            Some(p) => st.patched(p),
            None => st,
        }
    }

    pub fn selected_text<'t>(&self, text: &'t str) -> &'t str {
        text.get(self.selection()).unwrap_or("")
    }

    /// The selection with its formatting, for pasting elsewhere in Pubcraft.
    pub fn copy(&self, tb: &TextBoxData) -> (String, Vec<TextSpan>) {
        copy_range(tb, self.selection())
    }

    /// Paste text copied with [`Editor::copy`].
    pub fn paste_rich(&mut self, tb: &mut TextBoxData, text: &str, spans: &[TextSpan]) {
        self.clamp(&tb.text);
        let at = self.selection().start;
        self.insert(tb, text);
        if self.caret - at != text.len() {
            return;
        }
        tb.rich.clear_format(at..at + text.len());
        for s in spans.iter().filter(|s| s.end <= text.len()) {
            tb.rich.format(at + s.start..at + s.end, &s.fmt);
        }
    }
}

/// `range` of a box's text with its spans counted from the start of it.
pub fn copy_range(tb: &TextBoxData, range: Range<usize>) -> (String, Vec<TextSpan>) {
    let text = tb.text.get(range.clone()).unwrap_or("").to_owned();
    let spans = tb
        .rich
        .spans
        .iter()
        .filter(|s| s.end > range.start && s.start < range.end)
        .map(|s| TextSpan { start: s.start.max(range.start) - range.start, end: s.end.min(range.end) - range.start, fmt: s.fmt.clone() })
        .collect();
    (text, spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Frame, flow};

    fn tb(text: &str) -> TextBoxData {
        TextBoxData { text: text.into(), font_size: 12.0, ..Default::default() }
    }
    fn lay(t: &TextBoxData, w: f32) -> Layout {
        flow(&Story::of_box(t), &[Frame::of_box(t, w, 500.0)], None)
    }
    const BOLD: CharPatch = CharPatch {
        bold: Some(true),
        font: None,
        size: None,
        italic: None,
        underline: None,
        strike: None,
        color: None,
        highlight: None,
        baseline: None,
        caps: None,
        tracking: None,
        scale: None,
        effect: None,
        link: None,
        underline_style: None,
        ligatures: None,
        figures: None,
        style_set: None,
        swash: None,
        alternates: None,
        kerning: None,
        lang: None,
        object: None,
        look: None,
    };

    #[test]
    fn typing_replaces_the_selection_and_takes_its_look() {
        let mut t = tb("one two");
        t.rich.format(4..7, &BOLD);
        let mut e = Editor { anchor: 4, caret: 7, ..Default::default() };
        e.insert(&mut t, "three\r\n");
        assert_eq!((t.text.as_str(), e.caret), ("one three\n", 10));
        assert!(Story::of_box(&t).style_at(5).bold);
        e.insert(&mut t, "\u{7}");
        assert_eq!(t.text.len(), 10, "control characters do not get in");
    }

    #[test]
    fn formatting_with_nothing_selected_waits_for_typing() {
        let mut t = tb("ab");
        let mut e = Editor::at(1);
        e.format(&mut t, &BOLD);
        assert!(t.rich.spans.is_empty() && e.style(&t).bold);
        e.insert(&mut t, "X");
        let st = |i| Story::of_box(&t).style_at(i).bold;
        assert_eq!([st(0), st(1), st(2)], [false, true, false]);
        e.place(0, false);
        assert!(!e.style(&t).bold);
    }

    #[test]
    fn whole_clusters_move_and_delete() {
        let family = "👨‍👩‍👧";
        let mut t = tb(&format!("a{family}b"));
        let l = lay(&t, 300.0);
        let mut e = Editor::at(1);
        e.go(&t.text, &l, Move::Right, false);
        assert_eq!(e.caret, 1 + family.len());
        e.delete(&mut t, false, false);
        assert_eq!(t.text, "ab");
        let mut t = tb("e\u{301}");
        let mut e = Editor::at(3);
        e.delete(&mut t, false, false);
        assert_eq!(t.text, "e", "backspace takes the accent first");
    }

    #[test]
    fn words_and_paragraphs() {
        let text = "The quick, don't stop\nnext line";
        let l = Layout::default();
        let mut e = Editor::at(0);
        let mut stops = Vec::new();
        for _ in 0..6 {
            e.go(text, &l, Move::WordRight, false);
            stops.push(e.caret);
        }
        assert_eq!(stops, [4, 11, 17, 22, 27, 31]);
        e.go(text, &l, Move::WordLeft, false);
        assert_eq!(e.caret, 27);
        e.select_word(text, 13);
        assert_eq!(e.selected_text(text), "don't");
        e.select_para(text, 3);
        assert_eq!(e.selected_text(text), "The quick, don't stop\n");
        assert_eq!(word_at(text, 3), 0..3, "just after a word is that word");
        assert_eq!(word_at("", 0), 0..0);
    }

    #[test]
    fn up_and_down_keep_their_column() {
        let t = tb("a long first line\nab\nanother long line here");
        let l = lay(&t, 400.0);
        let mut e = Editor::at(12);
        e.go(&t.text, &l, Move::Down, false);
        assert_eq!(e.caret, 20, "the end of the short line");
        e.go(&t.text, &l, Move::Down, false);
        assert!((31..=35).contains(&e.caret), "{}", e.caret);
        e.go(&t.text, &l, Move::Up, false);
        e.go(&t.text, &l, Move::Up, false);
        assert_eq!(e.caret, 12);
        e.go(&t.text, &l, Move::Up, false);
        assert_eq!(e.caret, 0);
    }

    #[test]
    fn line_ends_stay_on_their_line() {
        let t = tb("some words that wrap over several lines of the box");
        let l = lay(&t, 90.0);
        assert!(l.lines.len() > 2);
        let mut e = Editor::at(l.lines[1].range.start + 1);
        e.go(&t.text, &l, Move::LineEnd, true);
        assert_eq!(l.line_of(e.caret), Some(1));
        assert!(e.has_selection());
        e.go(&t.text, &l, Move::LineStart, false);
        assert_eq!(e.caret, l.lines[1].range.start);
    }

    #[test]
    fn lists_end_with_an_empty_item() {
        let mut t = tb("one");
        t.rich.format_paras(0..1, &ParaPatch { list: Some(ListKind::Number(NumberStyle::Decimal)), number_from: Some(5), ..Default::default() });
        let mut e = Editor::at(3);
        e.enter(&mut t);
        assert_eq!(t.rich.para(1).list, Some(ListKind::Number(NumberStyle::Decimal)), "the list goes on");
        assert_eq!(t.rich.para(1).number_from, None, "and counts on");
        assert!(e.tab(&mut t, false));
        assert_eq!(t.rich.para(1).level, Some(1));
        e.enter(&mut t);
        assert_eq!((t.text.as_str(), t.rich.para(1).list), ("one\n", Some(ListKind::None)));
        e.place(0, false);
        e.delete(&mut t, false, false);
        assert_eq!(t.rich.para(0).list, Some(ListKind::None), "backspace at its start takes an item out of the list");
    }

    #[test]
    fn copied_text_keeps_its_formatting() {
        let mut t = tb("plain bold plain");
        t.rich.format(6..10, &BOLD);
        let e = Editor { anchor: 3, caret: 8, ..Default::default() };
        let (s, spans) = e.copy(&t);
        let mut u = tb("xy");
        let mut f = Editor::at(1);
        f.paste_rich(&mut u, &s, &spans);
        assert_eq!(u.text, "xin boy");
        let st = |i| Story::of_box(&u).style_at(i).bold;
        assert_eq!((st(3), st(4), st(5), st(6)), (false, true, true, false));
    }

    /// Random keys never break the text, the spans or the caret.
    #[test]
    fn random_editing_stays_sound() {
        let mut seed = 12345u64;
        let mut rnd = move |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n
        };
        let pieces = ["a", "é", "\n", "e\u{301}", "👩‍🚀", " ", "שלום", "\u{200d}", "word", "\t", "日本"];
        let moves = [
            Move::Left,
            Move::Right,
            Move::WordLeft,
            Move::WordRight,
            Move::Up,
            Move::Down,
            Move::LineStart,
            Move::LineEnd,
            Move::ParaUp,
            Move::ParaDown,
        ];
        let mut t = tb("");
        let mut e = Editor::default();
        for step in 0..1500 {
            match rnd(8) {
                0..=2 => e.insert(&mut t, pieces[rnd(pieces.len())]),
                3 => e.delete(&mut t, rnd(2) == 0, rnd(3) == 0),
                4 => e.format(&mut t, &BOLD),
                5 => e.enter(&mut t),
                _ => {
                    let l = lay(&t, 80.0);
                    let m = moves[rnd(moves.len())];
                    e.go(&t.text, &l, m, rnd(2) == 0);
                }
            }
            assert!(t.text.is_char_boundary(e.caret) && t.text.is_char_boundary(e.anchor), "step {step}");
            let mut last = 0;
            for s in &t.rich.spans {
                assert!(s.start >= last && s.start < s.end && s.end <= t.text.len(), "step {step}: {:?}", t.rich.spans);
                assert!(t.text.is_char_boundary(s.start) && t.text.is_char_boundary(s.end));
                last = s.end;
            }
            assert!(t.rich.paras.len() <= t.text.split('\n').count(), "step {step}");
            if t.text.len() > 600 {
                e.select_all(&t.text);
                e.delete(&mut t, true, false);
            }
        }
    }
}
