//! Stories as the text of a box or a cell: what most of the words look like becomes the box's own
//! formatting, and the rest is set over it.

use std::collections::HashMap;
use std::rc::Rc;

use super::quill::{CharLook, Leading, Para, ParaLook};
use crate::layout::resolve_face;
use crate::model::{TextAlign, TextBoxData};
use crate::props::*;

/// Tracking counts shares of this much of the size for each character.
const TRACKED: f32 = 0.5;

fn points(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn tracking(l: &CharLook) -> f32 {
    points(l.tracking * l.size * TRACKED)
}

/// What sets `look` apart from `base`.
pub fn difference(look: &CharLook, base: &CharLook) -> CharPatch {
    fn new<T: PartialEq + Clone>(a: &T, b: &T) -> Option<T> {
        (a != b).then(|| a.clone())
    }
    CharPatch {
        font: new(&look.font, &base.font),
        size: new(&look.size, &base.size),
        bold: new(&look.bold, &base.bold),
        italic: new(&look.italic, &base.italic),
        underline: new(&look.underline, &base.underline),
        strike: new(&look.strike, &base.strike),
        color: new(&look.color, &base.color),
        highlight: None,
        baseline: new(&look.baseline, &base.baseline),
        caps: new(&look.caps, &base.caps),
        tracking: new(&tracking(look), &tracking(base)),
        scale: new(&look.scale, &base.scale),
        effect: new(&look.effect, &base.effect),
        link: None,
    }
}

/// The look most characters of `paras` have.
pub fn usual(paras: &[Para]) -> Option<Rc<CharLook>> {
    let mut seen: Vec<(Rc<CharLook>, usize)> = Vec::new();
    let pieces = paras.iter().flat_map(|p| p.pieces.iter().map(|x| (&x.look, x.text.len() * 8)).chain([(&p.mark, 1)]));
    for (look, weight) in pieces {
        if let Some(s) = seen.iter_mut().find(|s| Rc::ptr_eq(&s.0, look) || s.0 == *look) {
            s.1 += weight;
        } else if seen.len() < 64 {
            // Past this many looks one more hardly matters.
            seen.push((look.clone(), weight));
        }
    }
    // The first of equals.
    seen.into_iter().rev().max_by_key(|s| s.1).map(|s| s.0)
}

/// `size`, `bold` and the like for a box whose words mostly look like `l`, beside what a text box
/// has fields for.
pub fn base(l: &CharLook) -> CharPatch {
    let plain = CharLook { baseline: Baseline::Normal, caps: Caps::None, tracking: 0.0, scale: 1.0, effect: TextEffect::None, ..l.clone() };
    difference(l, &plain)
}

/// The words of `paras`, a line to each.
pub fn plain(paras: &[Para]) -> String {
    let lines: Vec<String> = paras.iter().map(|p| p.pieces.iter().map(|x| x.text.as_str()).collect()).collect();
    lines.join("\n")
}

fn paragraph(p: &Para, after: Option<&ParaLook>) -> ParaPatch {
    let l = &p.look;
    let biggest = p.pieces.iter().map(|x| &x.look).max_by(|a, b| a.size.total_cmp(&b.size)).unwrap_or(&p.mark);
    let (up, down) = resolve_face(&biggest.font, biggest.bold, biggest.italic).typographic_line();
    let natural = (up + down) as f32;
    let line_spacing = match l.leading {
        Leading::Lines(n) => n * natural,
        Leading::Points(v) => v / biggest.size.max(0.5),
    };
    // Publisher puts what an exact height adds to a line above it, not below.
    let above = match l.leading {
        Leading::Lines(_) => 0.0,
        Leading::Points(v) => (v - natural * biggest.size).max(0.0),
    };
    let listed = l.list != ListKind::None;
    // A list moves its words in by itself, as `layout` does it.
    let own = if listed { (p.pieces.first().map_or(p.mark.size, |x| x.look.size) * 1.5).max(12.0) } else { 0.0 };
    // Numbers start again after a bullet, and where the file says with which.
    let restarts = matches!(after, Some(ParaLook { list: ListKind::Bullet(_), .. }));
    let begins = after.is_none_or(|a| a.list != l.list);
    let number_from = l.number_from.filter(|n| *n != 1).or(restarts.then_some(1));
    ParaPatch {
        align: Some(l.align),
        line_spacing: Some((line_spacing.clamp(0.5, 10.0) * 1000.0).round() / 1000.0),
        space_before: Some(points(l.space_before + above)),
        space_after: Some(points((l.space_after - above).max(0.0))),
        indent_left: Some(points((l.indent_left - own).max(0.0))),
        indent_right: Some(points(l.indent_right)),
        first_line: Some(if listed { 0.0 } else { points(l.first_line) }),
        list: Some(l.list),
        level: None,
        number_from: number_from.filter(|_| matches!(l.list, ListKind::Number(_)) && begins),
        tabs: Some(l.tabs.clone()),
        on_baselines: None,
    }
}

/// `p` without what `base` already says.
fn beyond(p: ParaPatch, base: &ParaPatch) -> ParaPatch {
    fn cut<T: PartialEq>(a: Option<T>, b: &Option<T>) -> Option<T> {
        if a == *b { None } else { a }
    }
    ParaPatch {
        align: cut(p.align, &base.align),
        line_spacing: cut(p.line_spacing, &base.line_spacing),
        space_before: cut(p.space_before, &base.space_before),
        space_after: cut(p.space_after, &base.space_after),
        indent_left: cut(p.indent_left, &base.indent_left),
        indent_right: cut(p.indent_right, &base.indent_right),
        first_line: cut(p.first_line, &base.first_line),
        list: cut(p.list, &base.list),
        tabs: cut(p.tabs, &base.tabs),
        ..p
    }
}

/// What a cell's paragraphs have in common: the look of the first.
pub fn cell_paragraph(paras: &[Para]) -> ParaPatch {
    paras.first().map(|p| beyond(paragraph(p, None), &ParaPatch { align: Some(p.look.align), ..nothing() })).unwrap_or_default()
}

/// A paragraph with nothing set.
fn nothing() -> ParaPatch {
    ParaPatch {
        space_before: Some(0.0),
        space_after: Some(0.0),
        indent_left: Some(0.0),
        indent_right: Some(0.0),
        first_line: Some(0.0),
        list: Some(ListKind::None),
        tabs: Some(Vec::new()),
        ..ParaPatch::default()
    }
}

/// Put `paras` in `tb`, in place of what it holds.
pub fn pour(paras: &[Para], tb: &mut TextBoxData) {
    let Some(most) = usual(paras) else {
        tb.text.clear();
        return;
    };
    (tb.font_family, tb.font_size, tb.color) = (most.font.clone(), most.size, most.color);
    (tb.bold, tb.italic, tb.underline, tb.strikethrough) = (most.bold, most.italic, most.underline, most.strike);
    tb.rich.base = base(&most);

    let mut patches = Vec::with_capacity(paras.len());
    for (i, p) in paras.iter().enumerate() {
        patches.push(paragraph(p, i.checked_sub(1).map(|i| &paras[i].look)));
    }
    let mut counts: HashMap<String, (usize, usize)> = HashMap::new();
    for (i, p) in patches.iter().enumerate() {
        counts.entry(format!("{:?}", ParaPatch { number_from: None, ..p.clone() })).or_insert((0, i)).0 += 1;
    }
    let usual = counts
        .into_values()
        .max_by_key(|(n, first)| (*n, std::cmp::Reverse(*first)))
        .map(|c| ParaPatch { number_from: None, ..patches[c.1].clone() });
    let usual = usual.unwrap_or_default();

    tb.align = usual.align.unwrap_or(TextAlign::Left);
    tb.line_spacing = usual.line_spacing.unwrap_or(1.2);
    let plain = ParaPatch { align: usual.align, line_spacing: usual.line_spacing, ..nothing() };
    tb.rich.base_para = beyond(usual.clone(), &plain);
    tb.rich.paras = patches.into_iter().map(|p| beyond(p, &usual)).collect();
    while tb.rich.paras.last().is_some_and(ParaPatch::is_empty) {
        tb.rich.paras.pop();
    }
    tb.rich.drop_cap = paras.first().and_then(|p| p.look.drop_cap);

    let mut text = String::new();
    let mut spans: Vec<TextSpan> = Vec::new();
    for (i, p) in paras.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        for x in &p.pieces {
            let start = text.len();
            text.push_str(&x.text);
            let fmt = CharPatch { link: x.link.clone(), ..difference(&x.look, &most) };
            if fmt.is_empty() || start == text.len() {
                continue;
            }
            match spans.last_mut() {
                Some(s) if s.end == start && s.fmt == fmt => s.end = text.len(),
                _ => spans.push(TextSpan { start, end: text.len(), fmt }),
            }
        }
    }
    (tb.text, tb.rich.spans) = (text, spans);
}
