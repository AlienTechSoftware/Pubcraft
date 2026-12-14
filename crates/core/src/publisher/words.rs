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
    points(l.tracking * l.size * TRACKED + l.kerning)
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
        look: (look.look != base.look).then(|| look.look.clone().unwrap_or_default()),
        link: None,
        underline_style: new(&look.underline_style, &base.underline_style),
        ligatures: new(&look.ligatures, &base.ligatures),
        figures: new(&look.figures, &base.figures),
        style_set: new(&look.style_set, &base.style_set),
        swash: new(&look.swash, &base.swash),
        alternates: new(&look.alternates, &base.alternates),
        kerning: None,
        lang: new(&look.lang, &base.lang),
        object: None,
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
    let plain = CharLook {
        baseline: Baseline::Normal,
        caps: Caps::None,
        tracking: 0.0,
        kerning: 0.0,
        scale: 1.0,
        effect: TextEffect::None,
        look: None,
        underline_style: UnderlineStyle::Single,
        ligatures: Ligatures::Standard,
        figures: Figures::Default,
        style_set: 0,
        swash: false,
        alternates: false,
        lang: String::new(),
        ..l.clone()
    };
    difference(l, &plain)
}

/// The words of `paras`, a line to each.
pub fn plain(paras: &[Para]) -> String {
    let lines: Vec<String> =
        paras.iter().map(|p| p.pieces.iter().filter(|x| x.number.is_none() || x.object.is_some()).map(|x| x.text.as_str()).collect()).collect();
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
    let size = p.pieces.first().map_or(p.mark.size, |x| x.look.size);
    // A list moves its words in by itself, by as much as its first line hangs out.
    let hang = points(-l.first_line).max(0.0);
    let own = match listed {
        true if hang >= 1.0 => hang,
        true => (size * 1.5).max(12.0),
        false => 0.0,
    };
    let yes = |b: bool| b.then_some(true);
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
        number_end: l.number_end.filter(|e| *e != NumberEnd::Period && matches!(l.list, ListKind::Number(_))),
        list_indent: (listed && hang >= 1.0).then_some(hang),
        bullet_scale: l.bullet_size.map(|b| points(b / size.max(0.5))).filter(|s| (*s - 1.0).abs() > 0.02 && matches!(l.list, ListKind::Bullet(_))),
        on_baselines: yes(l.on_baselines),
        keep_next: yes(l.keep_next),
        keep_lines: yes(l.keep_lines),
        widows: yes(l.widows),
        next_box: yes(l.next_box),
    }
}

/// `p` without what `base` already says.
fn beyond(p: ParaPatch, base: &ParaPatch) -> ParaPatch {
    fn cut<T: PartialEq>(a: Option<T>, b: &Option<T>) -> Option<T> {
        if a == *b { None } else { a }
    }
    /// What only `base` sets is put back to `usual`.
    fn back<T: PartialEq>(a: Option<T>, b: &Option<T>, usual: T) -> Option<T> {
        if a == *b { None } else { Some(a.unwrap_or(usual)) }
    }
    ParaPatch {
        number_end: back(p.number_end, &base.number_end, NumberEnd::Period),
        list_indent: back(p.list_indent, &base.list_indent, 0.0),
        bullet_scale: back(p.bullet_scale, &base.bullet_scale, 1.0),
        on_baselines: back(p.on_baselines, &base.on_baselines, false),
        keep_next: back(p.keep_next, &base.keep_next, false),
        keep_lines: back(p.keep_lines, &base.keep_lines, false),
        widows: back(p.widows, &base.widows, false),
        next_box: back(p.next_box, &base.next_box, false),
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

/// How the words of a cell look.
pub struct CellWords {
    pub text: CharPatch,
    pub para: ParaPatch,
    pub spans: Vec<TextSpan>,
    pub paras: Vec<ParaPatch>,
}

/// The look of a cell in a table whose words mostly look like `table`.
pub fn cell(own: &[Para], table: Option<&CharLook>) -> CellWords {
    let most = usual(own);
    let aligned = own.first().map(|p| p.look.align);
    let plain = ParaPatch { align: aligned, ..nothing() };
    let patches: Vec<ParaPatch> = own.iter().enumerate().map(|(i, p)| paragraph(p, i.checked_sub(1).map(|i| &own[i].look))).collect();
    let para = patches.first().map(|p| beyond(p.clone(), &plain)).unwrap_or_default();
    let mut paras: Vec<ParaPatch> = patches.iter().map(|p| beyond(p.clone(), &patches[0])).collect();
    while paras.last().is_some_and(ParaPatch::is_empty) {
        paras.pop();
    }
    CellWords {
        text: most.as_deref().zip(table).map(|(l, t)| difference(l, t)).unwrap_or_default(),
        para,
        spans: most.map(|m| set(own, &m).1).unwrap_or_default(),
        paras,
    }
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
    tb.rich.drop_cap = paras.first().and_then(|p| p.look.drop_cap.clone());

    (tb.text, tb.rich.spans) = set(paras, &most);
}

/// The words of `paras`, and where they look other than `most`.
fn set(paras: &[Para], most: &CharLook) -> (String, Vec<TextSpan>) {
    let mut text = String::new();
    let mut spans: Vec<TextSpan> = Vec::new();
    for (i, p) in paras.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        for x in &p.pieces {
            let start = text.len();
            text.push_str(&x.text);
            if x.number.is_some() && x.object.is_none() {
                // What stood here is not known.
                continue;
            }
            let fmt = CharPatch { link: x.link.clone(), object: x.object.clone(), ..difference(&x.look, most) };
            if fmt.is_empty() || start == text.len() {
                continue;
            }
            match spans.last_mut() {
                Some(s) if s.end == start && s.fmt == fmt => s.end = text.len(),
                _ => spans.push(TextSpan { start, end: text.len(), fmt }),
            }
        }
    }
    (text, spans)
}
