//! The words: one stream that holds every story of the publication end to end, and tables that say
//! which story a character is in and how it and its paragraph look.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use craft_math::symbol_fonts::symbol_char;

use super::Colors;
use super::tagged::{Fields, index, sized, u16_at, u32_at, utf16};
use crate::model::TextAlign;
use crate::props::*;

const EMU: f32 = 12_700.0;
/// How line spacing counts one line.
const ONE_LINE: f32 = 1_219_200.0;
const PAGE: usize = 512;
/// Most tables the stream may list.
const MAX_PARTS: usize = 100_000;

/// How characters look, with nothing left open.
#[derive(Clone, Debug, PartialEq)]
pub struct CharLook {
    pub font: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Rgba,
    pub baseline: Baseline,
    pub caps: Caps,
    /// Extra space after each character, as a share of the size.
    pub tracking: f32,
    pub scale: f32,
    pub effect: TextEffect,
    pub look: Option<Arc<TextLook>>,
    pub underline_style: UnderlineStyle,
    pub ligatures: Ligatures,
    pub figures: Figures,
    pub style_set: u8,
    pub swash: bool,
    pub alternates: bool,
    /// As `de` or `pt-BR`; empty for English, or where the file does not say.
    pub lang: String,
    /// Points added after each character, beside `tracking`.
    pub kerning: f32,
}

/// Space between the lines of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leading {
    Lines(f32),
    Points(f32),
}

/// How a paragraph looks, with nothing left open.
#[derive(Clone, Debug, PartialEq)]
pub struct ParaLook {
    pub align: TextAlign,
    pub leading: Leading,
    pub space_before: f32,
    pub space_after: f32,
    pub indent_left: f32,
    pub indent_right: f32,
    pub first_line: f32,
    pub list: ListKind,
    pub number_from: Option<u32>,
    pub tabs: Vec<TabStop>,
    pub drop_cap: Option<DropCap>,
    pub number_end: Option<NumberEnd>,
    /// Points a bullet is high, where it is not as the text.
    pub bullet_size: Option<f32>,
    pub on_baselines: bool,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub widows: bool,
    pub next_box: bool,
}

#[derive(Clone, Debug)]
pub struct Piece {
    pub text: String,
    pub look: Rc<CharLook>,
    pub link: Option<String>,
    /// The number of the object that stands here, and the object once it is found.
    pub number: Option<u32>,
    pub object: Option<Inline>,
}

#[derive(Clone, Debug)]
pub struct Para {
    pub pieces: Vec<Piece>,
    pub look: ParaLook,
    /// How the mark that ends it looks, which is how an empty paragraph does.
    pub mark: Rc<CharLook>,
}

/// One story: its paragraphs, and for a table's, how many each cell has.
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub paras: Vec<Para>,
    pub cells: Vec<usize>,
}

impl Story {
    /// A story of one empty paragraph, which is what every text box has, is no story.
    pub fn is_empty(&self) -> bool {
        self.paras.iter().all(|p| p.pieces.iter().all(|x| x.text.is_empty())) && self.paras.len() < 2
    }
}

struct Run<'a> {
    /// In characters of the stream.
    range: Range<u32>,
    props: &'a [u8],
}

/// A stretch of a story that stands for something else.
#[derive(Clone, Debug)]
enum Token {
    PageNumber,
    Link(String),
}

#[derive(Default)]
pub struct Quill<'a> {
    text: &'a [u8],
    /// Where each story is, by its number.
    stories: HashMap<u32, (usize, Range<u32>)>,
    /// Automatic hyphenation, by the story's position in the text stream.
    hyphenation: HashMap<usize, bool>,
    fonts: Vec<String>,
    /// Character and paragraph formatting of each style in turn.
    styles: Vec<&'a [u8]>,
    colors: Vec<Option<Rgba>>,
    chars: Vec<Run<'a>>,
    paras: Vec<Run<'a>>,
    /// Where the cells end, for the stories of tables, by the story's place.
    cells: HashMap<usize, Vec<u32>>,
    tokens: HashMap<usize, Vec<(Range<u32>, Token)>>,
    /// Where objects stand in the stories, and their numbers.
    objects: HashMap<usize, Vec<(u32, u32)>>,
}

impl<'a> Quill<'a> {
    pub fn read(d: &'a [u8], colors: &Colors) -> Self {
        let mut q = Self::default();
        let mut parts: Vec<([u8; 4], u16, usize, &'a [u8])> = Vec::new();
        let mut at = 0x18;
        while let (Some(n), Some(next)) = (u16_at(d, at + 2), u32_at(d, at + 4)) {
            let mut e = at + 8;
            for _ in 0..n {
                let (Some(len), Some(name), Some(id)) = (u16_at(d, e), d.get(e + 2..e + 6), u16_at(d, e + 6)) else { break };
                let (Some(from), Some(size)) = (u32_at(d, e + 16), u32_at(d, e + 20)) else { break };
                let from = index(from);
                if let (Ok(name), Some(body)) = (name.try_into(), from.checked_add(index(size)).and_then(|to| d.get(from..to))) {
                    parts.push((name, id, from, body));
                }
                e += usize::from(len).max(24);
            }
            // Each list is further on than the one before, so this ends.
            let next = index(next);
            if next <= at || parts.len() > MAX_PARTS {
                break;
            }
            at = next;
        }
        let named = |name: &'static [u8; 4]| parts.iter().filter(move |p| &p.0 == name);
        let Some(text) = named(b"TEXT").next() else { return q };
        q.text = text.3;
        let length = u32::try_from(q.text.len() / 2).unwrap_or(0);

        let ids = named(b"SYID").next().map_or_else(Vec::new, |p| numbers(p.3, 8, u32_at(p.3, 4)));
        let lengths = named(b"STRS").next().map_or_else(Vec::new, |p| numbers(p.3, 12, u32_at(p.3, 0)));
        let mut from = 0u32;
        for (place, (id, len)) in ids.into_iter().zip(lengths).enumerate() {
            let to = from.saturating_add(len).min(length);
            q.stories.insert(id, (place, from..to));
            from = to;
        }
        if let Some(p) = named(b"MCLD").next() {
            q.hyphenation = story_hyphenation(p.3);
        }

        if let Some(p) = named(b"FONT").next() {
            q.fonts = offsets(p.3).filter_map(|e| Some(utf16(e.get(2..2 + usize::from(u16_at(e, 0)?) * 2)?))).collect();
        }
        if let Some(p) = named(b"STSH").find(|p| p.1 == 1) {
            q.styles = offsets(p.3).map(|e| sized(e, 2).unwrap_or_default()).collect();
        }
        if let Some(p) = named(b"PL  ").next() {
            let mut at = 12;
            for _ in 0..u32_at(p.3, 0).unwrap_or(0) {
                let Some(r) = sized(p.3, at) else { break };
                q.colors.push(Fields::read(r).num(1).and_then(|c| colors.get(c)));
                at += r.len() + 4;
            }
        }
        for p in named(b"FDPC") {
            runs(d, p.2, text.2, length, &mut q.chars);
        }
        for p in named(b"FDPP") {
            runs(d, p.2, text.2, length, &mut q.paras);
        }
        q.chars.sort_by_key(|r| r.range.start);
        q.paras.sort_by_key(|r| r.range.start);
        for p in named(b"TCD ") {
            q.cells.insert(usize::from(p.1), numbers(p.3, 12, u32_at(p.3, 0).map(|n| n.saturating_add(1))));
        }
        for p in named(b"EOBJ") {
            let n = u32_at(p.3, 0).unwrap_or(0);
            // Their places and the story's end, then their numbers.
            let at = numbers(p.3, 12, Some(n));
            let names = numbers(p.3, 16 + at.len() * 4, Some(n));
            q.objects.insert(usize::from(p.1), at.into_iter().zip(names).collect());
        }
        for p in named(b"TOKN") {
            q.tokens.insert(usize::from(p.1), tokens(p.3));
        }
        q
    }

    pub fn default_font(&self) -> String {
        let look = self.styles.first().map(|s| self.char_look(&[s])).unwrap_or_else(|| self.char_look(&[]));
        look.font
    }

    pub fn hyphenates(&self, id: u32) -> bool {
        self.stories.get(&id).and_then(|(place, _)| self.hyphenation.get(place)).copied().unwrap_or(true)
    }

    pub fn story(&self, id: u32) -> Option<Story> {
        static NONE: Vec<(u32, u32)> = Vec::new();
        let (place, range) = self.stories.get(&id)?;
        let mut out = Story::default();
        let none = Vec::new();
        let tokens = self.tokens.get(place).unwrap_or(&none);
        let ends = self.cells.get(place);
        let objects = self.objects.get(place).unwrap_or(&NONE);
        let mut cell_paras = 0;

        // The formatting in force, read again only where it changes.
        let mut at = None;
        let mut look = self.char_look(&[]).into();
        let mut style = 0;
        let mut pieces: Vec<Piece> = Vec::new();
        let mut units: Vec<u16> = Vec::new();
        let mut linked: Option<String> = None;
        fn flush(units: &mut Vec<u16>, pieces: &mut Vec<Piece>, look: &Rc<CharLook>, link: &Option<String>) {
            if !units.is_empty() {
                pieces.push(Piece {
                    text: tidy(&String::from_utf16_lossy(units)),
                    look: look.clone(),
                    link: link.clone(),
                    number: None,
                    object: None,
                });
                units.clear();
            }
        }
        let find = |runs: &[Run<'_>], cp: u32| runs.partition_point(|r| r.range.start <= cp).wrapping_sub(1);
        for cp in range.clone() {
            let Some(unit) = u16_at(self.text, index(cp) * 2) else { break };
            let (p, c) = (find(&self.paras, cp), find(&self.chars, cp));
            if at != Some((p, c)) {
                flush(&mut units, &mut pieces, &look, &linked);
                if at.is_none_or(|a| a.0 != p) {
                    style = self.paras.get(p).and_then(|r| Fields::read(r.props).num(0x19)).map_or(0, index);
                }
                let own = self.chars.get(c).map_or(&[][..], |r| r.props);
                look = self.char_look(&[self.styles.get(style.saturating_mul(2)).copied().unwrap_or_default(), own]).into();
                at = Some((p, c));
            }
            let local = cp - range.start;
            let token = tokens.get(tokens.partition_point(|t| t.0.start <= local).wrapping_sub(1)).filter(|t| t.0.contains(&local));
            let link = token.and_then(|t| if let Token::Link(l) = &t.1 { Some(l) } else { None });
            if link != linked.as_ref() {
                flush(&mut units, &mut pieces, &look, &linked);
                linked = link.cloned();
            }
            if let Some((r, Token::PageNumber)) = token {
                if r.start == local {
                    units.extend(format!("<<{}>>", crate::fields::PAGE_NUMBER).encode_utf16());
                }
                continue;
            }
            if let Some(o) = objects.iter().find(|o| o.0 == local && unit == 0xfffc) {
                flush(&mut units, &mut pieces, &look, &linked);
                pieces.push(Piece { text: OBJECT.into(), look: look.clone(), link: linked.clone(), number: Some(o.1), object: None });
                continue;
            }
            match unit {
                0x0d => {
                    flush(&mut units, &mut pieces, &look, &linked);
                    let own = self.paras.get(p).map_or(&[][..], |r| r.props);
                    let shared = self.styles.get(style.saturating_mul(2).saturating_add(1)).copied().unwrap_or_default();
                    out.paras.push(Para { pieces: std::mem::take(&mut pieces), look: self.para_look(&[shared, own]), mark: look.clone() });
                    cell_paras += 1;
                    // Each number is where the last paragraph of a cell ends.
                    if ends.and_then(|e| e.get(out.cells.len())).is_some_and(|e| local >= *e) {
                        out.cells.push(std::mem::take(&mut cell_paras));
                    }
                }
                // Line breaks; ends of columns and boxes have none here and at least part the words.
                0x0a..=0x0c | 0x0e => units.push(0x2028),
                0x09 | 0x20.. => units.push(unit),
                _ => {}
            }
        }
        flush(&mut units, &mut pieces, &look, &linked);
        if !pieces.is_empty() {
            let last = self.para_look(&[]);
            out.paras.push(Para { pieces, look: last, mark: look });
            cell_paras += 1;
        }
        // The last one is the length of the story.
        if cell_paras > 0 && ends.is_some() {
            out.cells.push(cell_paras);
        }
        Some(out)
    }

    fn char_look(&self, layers: &[&[u8]]) -> CharLook {
        let mut l = CharLook {
            font: self.fonts.first().cloned().unwrap_or_else(|| "Calibri".to_owned()),
            size: 10.0,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            color: [0, 0, 0, 255],
            baseline: Baseline::Normal,
            caps: Caps::None,
            tracking: 0.0,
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
            kerning: 0.0,
        };
        for f in layers.iter().map(|d| Fields::read(d)) {
            let set = |id, to: &mut bool| {
                if let Some(v) = f.on(id) {
                    *to = v;
                }
            };
            set(0x02, &mut l.bold);
            set(0x03, &mut l.italic);
            set(0x10, &mut l.strike);
            if let Some(v) = f.num(0x1e) {
                l.underline = v & 0xff != 0;
                l.underline_style = underline(v & 0xff);
            }
            if let Some(v) = f.num(0x12) {
                l.lang = language(v);
            }
            if let Some(v) = f.int(0x1b) {
                l.kerning = (v as f32 / EMU).clamp(-100.0, 100.0);
            }
            let on = |id| f.on(id).unwrap_or(false);
            // Each of these is there only where it is on.
            match (on(0x4b), on(0x4d), on(0x4e)) {
                (true, ..) => l.ligatures = Ligatures::None,
                (_, true, true) => l.ligatures = Ligatures::All,
                (_, true, _) => l.ligatures = Ligatures::Discretionary,
                (_, _, true) => l.ligatures = Ligatures::Historical,
                _ => {}
            }
            match (on(0x51), on(0x52), on(0x56), on(0x57)) {
                (true, _, _, true) => l.figures = Figures::TabularOldStyle,
                (true, ..) => l.figures = Figures::ProportionalOldStyle,
                (_, _, _, true) => l.figures = Figures::TabularLining,
                (_, true, ..) | (_, _, true, _) => l.figures = Figures::ProportionalLining,
                _ => {}
            }
            if let Some(v) = f.on(0x53) {
                l.swash = v;
            }
            if let Some(v) = f.num(0x50) {
                l.alternates = v != 0;
            }
            if let Some(v) = f.num(0x55) {
                // A bit for each set; Publisher turns on one at a time.
                l.style_set = if v == 0 { 0 } else { (v.trailing_zeros() + 1).min(20) as u8 };
            }
            if let Some(v) = f.num(0x0c) {
                l.size = (v as f32 / EMU).clamp(0.5, 1000.0);
            }
            if let Some(v) = f.num(0x0f) {
                l.baseline = match v & 0xff {
                    1 => Baseline::Superscript,
                    2 => Baseline::Subscript,
                    _ => Baseline::Normal,
                };
            }
            match (f.on(0x13), f.on(0x14)) {
                (_, Some(true)) => l.caps = Caps::AllCaps,
                (Some(true), _) => l.caps = Caps::SmallCaps,
                (None, None) => {}
                _ => l.caps = Caps::None,
            }
            if let Some(v) = f.num(0x1f) {
                l.tracking = (v as f32 / 1000.0 - 1.0).clamp(-0.9, 10.0);
            }
            if let Some(v) = f.num(0x20) {
                l.scale = (v as f32 / 1000.0).clamp(0.01, 10.0);
            }
            // A font for each script; the Latin one is the one that counts here.
            if let Some(scripts) = f.block(0x24)
                && let Some(n) = scripts.block(0).or_else(|| scripts.block(1)).and_then(|b| b.num(0))
                && let Some(name) = self.fonts.get(index(n)).filter(|n| !n.is_empty())
            {
                l.font.clone_from(name);
            }
            let fill = f.block(0x58);
            let color = fill.as_ref().and_then(|b| b.num(1)).or_else(|| f.block(0x44).and_then(|b| b.num(0)));
            if let Some(c) = color.and_then(|n| self.colors.get(index(n))).copied().flatten() {
                l.color = c;
            }
            // See-through letters need not say their colour.
            if let Some(solid) = fill.and_then(|b| b.num(2)) {
                l.color[3] = (solid.min(100_000) as f32 / 100_000.0 * 255.0).round() as u8;
            }
            self.effects(&f, &mut l);
        }
        l
    }

    /// A colour of the list, and how solid it is.
    fn solid(&self, color: Option<u32>, opacity: Option<u32>) -> Rgba {
        let mut c = color.and_then(|n| self.colors.get(index(n))).copied().flatten().unwrap_or([0, 0, 0, 255]);
        c[3] = (opacity.unwrap_or(100_000).min(100_000) as f32 / 100_000.0 * 255.0).round() as u8;
        c
    }

    fn effects(&self, f: &Fields<'_>, l: &mut CharLook) {
        let points = |v: Option<u32>| v.map_or(0.0, |v| (v.cast_signed() as f32 / EMU).clamp(-500.0, 500.0));
        let share = |v: Option<u32>| v.unwrap_or(0).min(100_000) as f32 / 100_000.0;
        let mut look = l.look.as_deref().cloned().unwrap_or_default();
        let fill = f.block(0x58);
        let hollow = fill.as_ref().and_then(|b| b.num(0)).is_some_and(|v| v & 3 == 0);
        if let Some(b) = &fill {
            look.hollow = hollow;
            look.fill = (b.num(0).unwrap_or(0) & 3 == 2).then(|| self.gradient(b)).flatten();
        }
        let outline = f.block(0x59).filter(|b| b.num(0).is_none_or(|v| v & 1 == 1)).filter(|b| points(b.num(7)) > 0.0);
        let shadow = f.block(0x5c).filter(|b| b.num(1).unwrap_or(0) > 0);
        let thin = outline.as_ref().is_some_and(|b| points(b.num(7)) < 0.8);
        // Embossed, engraved and outlined letters, and those with the plain shadow, are looks of
        // their own here.
        match (&outline, &shadow) {
            // The light comes from the other side.
            (Some(_), Some(s)) if thin => {
                l.effect = if s.num(4).unwrap_or(0) >= 1800 { TextEffect::Emboss } else { TextEffect::Engrave };
            }
            (Some(o), None) if thin && hollow && o.num(1).unwrap_or(0) == 0 => {
                (l.effect, look.hollow) = (TextEffect::Outline, false);
            }
            _ => {
                if let Some(o) = &outline {
                    look.outline = Some((self.solid(o.num(1), o.num(2)), points(o.num(7))));
                }
                if let Some(s) = &shadow {
                    let (far, way) = (points(s.num(3)), (s.num(4).unwrap_or(0) as f32 / 10.0).to_radians());
                    if s.num(2).unwrap_or(0) == 0 && (far - 2.0).abs() < 0.01 && s.num(4) == Some(450) {
                        l.effect = TextEffect::Shadow;
                    } else {
                        look.shadow = Some(Shadow::of(self.solid(s.num(0), s.num(1)), far * way.cos(), far * way.sin(), points(s.num(2))));
                    }
                }
            }
        }
        if let Some(b) = f.block(0x5b) {
            look.glow = Some(Glow { color: self.solid(b.num(0), b.num(1)), radius: points(b.num(2)) }).filter(|g| g.radius > 0.0);
        }
        if let Some(b) = f.block(0x5d) {
            let fade = Reflection { size: share(b.num(3)), distance: points(b.num(5)), blur: points(b.num(4)) };
            look.reflection = Some((share(b.num(0)), fade)).filter(|r| r.0 > 0.0);
        }
        if let Some(b) = f.block(0x5e) {
            look.bevel = bevel(b.num(0).unwrap_or(0) & 0x0f).map(|kind| Bevel { kind, width: points(b.num(1)), height: points(b.num(2)) });
        }
        l.look = (!look.is_plain()).then(|| Arc::new(look));
    }

    /// A gradient over letters: a list of colours, each with how solid it is and where it is.
    fn gradient(&self, b: &Fields<'_>) -> Option<FillStyle> {
        const ONE: usize = 9;
        let list = b.bytes(6)?;
        let stops: Vec<GradientStop> = list
            .get(1..)?
            .as_chunks::<ONE>()
            .0
            .iter()
            .take(usize::from(*list.first()?))
            .map(|s| GradientStop { at: f32::from(s[8]).min(100.0) / 100.0, color: self.solid(u32_at(s, 0), u32_at(s, 4)) })
            .collect();
        (stops.len() > 1).then(|| FillStyle::Linear { angle: b.num(4).unwrap_or(0) as f32 / 10.0, stops })
    }

    fn para_look(&self, layers: &[&[u8]]) -> ParaLook {
        let mut l = ParaLook {
            align: TextAlign::Left,
            leading: Leading::Lines(1.0),
            space_before: 0.0,
            space_after: 0.0,
            indent_left: 0.0,
            indent_right: 0.0,
            first_line: 0.0,
            list: ListKind::None,
            number_from: None,
            tabs: Vec::new(),
            drop_cap: None,
            number_end: None,
            bullet_size: None,
            on_baselines: false,
            keep_next: false,
            keep_lines: false,
            widows: false,
            next_box: false,
        };
        for f in layers.iter().map(|d| Fields::read(d)) {
            if let Some(v) = f.num(0x04) {
                l.align = match v {
                    1 => TextAlign::Right,
                    2 => TextAlign::Center,
                    3..=11 => TextAlign::Justify,
                    _ => TextAlign::Left,
                };
            }
            let set = |id, to: &mut f32| {
                if let Some(v) = f.int(id) {
                    *to = (v as f32 / EMU).clamp(-2000.0, 2000.0);
                }
            };
            set(0x0c, &mut l.first_line);
            set(0x0d, &mut l.indent_left);
            set(0x0e, &mut l.indent_right);
            set(0x12, &mut l.space_before);
            set(0x13, &mut l.space_after);
            if let Some(v) = f.num(0x34) {
                let amount = (v / 8) as f32;
                l.leading = if v & 1 == 1 { Leading::Points(amount / EMU) } else { Leading::Lines(amount * 8.0 / ONE_LINE) };
            }
            if let Some(b) = f.block(0x57) {
                let kind = b.num(0);
                l.list = match kind {
                    Some(23) => ListKind::Bullet(bullet(b.num(1), f.num(0x03).and_then(|n| self.fonts.get(index(n))))),
                    Some(0) => ListKind::Number(NumberStyle::Decimal),
                    Some(1) => ListKind::Number(NumberStyle::UpperRoman),
                    Some(2) => ListKind::Number(NumberStyle::LowerRoman),
                    Some(3) => ListKind::Number(NumberStyle::UpperAlpha),
                    Some(4) => ListKind::Number(NumberStyle::LowerAlpha),
                    Some(5) => ListKind::Number(NumberStyle::Ordinal),
                    Some(6) => ListKind::Number(NumberStyle::Words),
                    Some(7) => ListKind::Number(NumberStyle::OrdinalWords),
                    Some(22) => ListKind::Number(NumberStyle::LeadingZero),
                    // The counting of scripts Pubcraft has no numbers for.
                    Some(8..=59) => ListKind::Number(NumberStyle::Decimal),
                    _ => ListKind::None,
                };
                // Left out, there is nothing around the number.
                l.number_end = Some(match f.num(0x58).map(|v| v >> 16) {
                    Some(0) => NumberEnd::Paren,
                    Some(1) => NumberEnd::Parens,
                    Some(2) => NumberEnd::Period,
                    Some(4) => NumberEnd::Square,
                    Some(5) => NumberEnd::Colon,
                    Some(6) => NumberEnd::DoubleSquare,
                    Some(7) => NumberEnd::Hyphens,
                    _ => NumberEnd::Plain,
                });
                l.bullet_size = f.num(0x02).map(|v| v as f32 / EMU).filter(|v| (0.5..=1000.0).contains(v));
            }
            let flag = |id, to: &mut bool| {
                if let Some(v) = f.on(id) {
                    *to = v;
                }
            };
            flag(0x0a, &mut l.next_box);
            flag(0x17, &mut l.keep_lines);
            flag(0x18, &mut l.keep_next);
            flag(0x1d, &mut l.widows);
            flag(0x5d, &mut l.on_baselines);
            if let Some(v) = f.num(0x15) {
                l.number_from = Some(v);
            }
            if let Some(b) = f.block(0x32) {
                let stops: Vec<TabStop> = b.blocks(0x28).iter().map(|s| s.block(0).unwrap_or_else(|| s.clone())).map(|s| tab(&s)).collect();
                l.tabs = TabStop::tidy(&stops);
            }
            if let Some(lines) = f.num(0x08).filter(|n| (2..=30).contains(n)) {
                let letters = f.num(0x2d).unwrap_or(1).clamp(1, 30);
                l.drop_cap = Some(DropCap {
                    lines: lines as u8,
                    letters: letters as u8,
                    raised: f.num(0x2c).unwrap_or(0).min(lines - 1) as u8,
                    font: f.num(0x53).and_then(|n| self.fonts.get(index(n))).filter(|n| !n.is_empty()).cloned(),
                    bold: f.on(0x54),
                    italic: f.on(0x55),
                    color: f.block(0x56).and_then(|b| b.num(0)).and_then(|n| self.colors.get(index(n))).copied().flatten(),
                });
            }
        }
        l
    }
}

fn tab(f: &Fields<'_>) -> TabStop {
    TabStop {
        at: f.int(0).unwrap_or(0) as f32 / EMU,
        align: match f.num(1).unwrap_or(0) & 3 {
            1 => TabAlign::Right,
            2 => TabAlign::Center,
            3 => TabAlign::Decimal,
            _ => TabAlign::Left,
        },
        leader: match f.num(2).and_then(char::from_u32) {
            Some('.' | '\u{b7}' | '\u{2022}') => TabLeader::Dots,
            Some('-') => TabLeader::Dashes,
            Some('_') => TabLeader::Line,
            _ => TabLeader::None,
        },
    }
}

/// A bullet, which may be one of a font that has signs in place of letters.
fn bullet(c: Option<u32>, font: Option<&String>) -> BulletStyle {
    let c = c.and_then(char::from_u32).unwrap_or('\u{2022}');
    let shown = font.and_then(|f| symbol_char(f, c)).unwrap_or(c);
    BulletStyle::of_char(shown)
}

/// Underlines by the numbers the file has for them.
fn underline(kind: u32) -> UnderlineStyle {
    match kind {
        2 => UnderlineStyle::Words,
        3 => UnderlineStyle::Double,
        4 => UnderlineStyle::Dotted,
        6 => UnderlineStyle::Thick,
        7 => UnderlineStyle::Dash,
        9 => UnderlineStyle::DotDash,
        10 => UnderlineStyle::DotDotDash,
        11 => UnderlineStyle::Wavy,
        16 => UnderlineStyle::WavyHeavy,
        17 => UnderlineStyle::DottedHeavy,
        18 => UnderlineStyle::DashHeavy,
        19 => UnderlineStyle::DotDashHeavy,
        20 => UnderlineStyle::DotDotDashHeavy,
        21 => UnderlineStyle::DashLong,
        22 => UnderlineStyle::DashLongHeavy,
        23 => UnderlineStyle::WavyDouble,
        _ => UnderlineStyle::Single,
    }
}

/// The language of a Windows language number; empty for English and for those not listed.
fn language(n: u32) -> String {
    const PRIMARY: [(u32, &str); 38] = [
        (0x01, "ar"),
        (0x02, "bg"),
        (0x03, "ca"),
        (0x05, "cs"),
        (0x06, "da"),
        (0x07, "de"),
        (0x08, "el"),
        (0x0a, "es"),
        (0x0b, "fi"),
        (0x0c, "fr"),
        (0x0d, "he"),
        (0x0e, "hu"),
        (0x0f, "is"),
        (0x10, "it"),
        (0x13, "nl"),
        (0x14, "nb"),
        (0x15, "pl"),
        (0x16, "pt"),
        (0x18, "ro"),
        (0x19, "ru"),
        (0x1a, "hr"),
        (0x1b, "sk"),
        (0x1c, "sq"),
        (0x1d, "sv"),
        (0x1f, "tr"),
        (0x22, "uk"),
        (0x23, "be"),
        (0x24, "sl"),
        (0x25, "et"),
        (0x26, "lv"),
        (0x27, "lt"),
        (0x2a, "vi"),
        (0x2d, "eu"),
        (0x36, "af"),
        (0x37, "ka"),
        (0x39, "hi"),
        (0x52, "cy"),
        (0x56, "gl"),
    ];
    match n {
        0x0416 => "pt-BR",
        0x0814 => "nn",
        0x0c1a | 0x1c1a | 0x281a | 0x301a => "sr",
        _ => PRIMARY.iter().find(|p| p.0 == n & 0x3ff).map_or("", |p| p.1),
    }
    .to_owned()
}

/// Text without what only a file needs.
fn tidy(s: &str) -> String {
    s.replace('\u{fffc}', "")
}

/// `count` numbers from `at` on, as far as there are any.
fn numbers(d: &[u8], at: usize, count: Option<u32>) -> Vec<u32> {
    let all = d.get(at..).unwrap_or_default().as_chunks::<4>().0;
    all.iter().take(index(count.unwrap_or(0))).map(|b| u32::from_le_bytes(*b)).collect()
}

/// MCLD lists the stories that have layout records by their one-based position.
fn story_hyphenation(d: &[u8]) -> HashMap<usize, bool> {
    let mut found = HashMap::new();
    let Some(count) = u32_at(d, 4).filter(|&n| index(n) <= MAX_PARTS && index(n) <= d.len().saturating_sub(8) / 4) else { return found };
    let mut at = 8 + index(count) * 4;
    'stories: for story in numbers(d, 8, Some(count)) {
        let Some(props) = sized(d, at) else { break };
        if let (Some(place), Some(enabled)) = (story.checked_sub(1), Fields::read(props).on(0)) {
            found.insert(index(place), enabled);
        }
        at += props.len() + 4;
        let Some(frames) = u32_at(d, at) else { break };
        at += 4;
        for _ in 0..frames {
            let Some(frame) = sized(d, at) else { break 'stories };
            at += frame.len() + 4;
        }
    }
    found
}

/// The entries of a list with a table of where each one is.
fn offsets(d: &[u8]) -> impl Iterator<Item = &[u8]> {
    let table = d.get(20..).unwrap_or_default();
    numbers(table, 0, u32_at(d, 4)).into_iter().map(move |o| table.get(index(o)..).unwrap_or_default())
}

/// One page of formatting: where each stretch of the stream starts, and its formatting.
fn runs<'a>(d: &'a [u8], page: usize, text: usize, length: u32, out: &mut Vec<Run<'a>>) {
    let Some(n) = u16_at(d, page).map(usize::from).filter(|n| *n < PAGE / 6) else { return };
    let cp = |i: usize| u32_at(d, page + 4 + 4 * i).map(|at| u32::try_from(index(at).saturating_sub(text) / 2).unwrap_or(length).min(length));
    for i in 0..n {
        let (Some(from), Some(to), Some(at)) = (cp(i), cp(i + 1), u16_at(d, page + 4 + 4 * (n + 1) + 2 * i)) else { return };
        let props = if at == 0 { None } else { sized(d, page + usize::from(at)) };
        if from < to {
            out.push(Run { range: from..to, props: props.unwrap_or_default() });
        }
    }
}

/// The links and page numbers of one story.
fn tokens(d: &[u8]) -> Vec<(Range<u32>, Token)> {
    let n = u32_at(d, 0).unwrap_or(0);
    let starts = numbers(d, 12, Some(n));
    let mut at = 12 + (starts.len() + 1) * 4;
    let mut next = |size: usize| {
        let mut v = Vec::with_capacity(size);
        for _ in 0..size {
            let Some(b) = sized(d, at) else { break };
            at += b.len() + 4;
            v.push(Fields::read(b));
        }
        v
    };
    let kinds = next(starts.len());
    let places = next(starts.len());
    // What links point to, after its own length, its count and twelve bytes.
    let data = d.get(at + 20..).unwrap_or_default();
    let count = u32_at(d, at + 4).unwrap_or(0);
    let targets: Vec<String> = numbers(data, 0, Some(count))
        .into_iter()
        .map(|o| {
            let o = index(o);
            let len = u16_at(data, o).map_or(0, usize::from);
            utf16(data.get(o.saturating_add(2)..o.saturating_add(2 + len * 2)).unwrap_or_default())
        })
        .collect();
    let mut out = Vec::new();
    for (i, (from, kind)) in starts.into_iter().zip(&kinds).enumerate() {
        let range = from..from.saturating_add(kind.num(1).unwrap_or(0));
        match kind.int(2) {
            Some(-5) => out.push((range, Token::PageNumber)),
            Some(1 | 4) => {
                let target = places.get(i).and_then(|p| p.num(0)).and_then(|n| targets.get(index(n)));
                if let Some(t) = target.filter(|t| !t.is_empty()) {
                    out.push((range, Token::Link(t.clone())));
                }
            }
            _ => {}
        }
    }
    out.sort_by_key(|t| t.0.start);
    out
}

/// A bevel by its number in a file.
pub fn bevel(v: u32) -> Option<BevelKind> {
    Some(match v {
        1 => BevelKind::RelaxedInset,
        2 => BevelKind::Circle,
        3 => BevelKind::Slope,
        4 => BevelKind::Cross,
        5 => BevelKind::Angle,
        6 => BevelKind::SoftRound,
        7 => BevelKind::Convex,
        8 => BevelKind::CoolSlant,
        9 => BevelKind::Divot,
        10 => BevelKind::Riblet,
        11 => BevelKind::HardEdge,
        12 => BevelKind::ArtDeco,
        _ => return None,
    })
}
