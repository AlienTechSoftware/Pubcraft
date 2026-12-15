//! The publication, from what the streams say.

use std::collections::{HashMap, HashSet};

use kurbo::{Affine, Point};

use super::escher::{Drawings, Part, Props, Shape};
use super::looks::{self, length};
use super::quill::{Para, Quill, Story};
use super::report::{ImportCategory, ImportReport};
use super::tagged::{Fields, index};
use super::{Colors, Contents, forms, words};
use crate::model::*;

const EMU: f64 = 12_700.0;
const MAX_PAGES: usize = 5000;
/// Most objects, and most cells of tables, in one publication.
const MAX_OBJECTS: usize = 200_000;
const MAX_CELLS: usize = 1_000_000;
const MAX_SIDE: usize = 500;
/// How deep groups go.
const MAX_DEPTH: usize = 32;

/// Objects of the contents, by what they are.
const PAGE: u32 = 0x43;
const DOCUMENT: u32 = 0x44;
/// The borders made of pictures.
const BORDERS: u32 = 0x46;
/// Where the first picture of a border begins, as its places count.
const FIRST_PICTURE: usize = 0x6c;
const TABLE: u32 = 0x10;
/// The numbers of the objects that stand in text.
const INLINE: u32 = 0x70;

/// Publisher keeps four more pages than it shows, at the end of the list, with nothing on them.
/// Nothing else sets them apart, but every publication is made with them and so they always have
/// the same numbers.
const SPARE_PAGES: [u32; 4] = [0x10d, 0x110, 0x113, 0x117];

pub fn publication(contents: &Contents<'_>, quill: &[u8], shapes: &[u8], pictures: &[u8], report: &mut ImportReport) -> Option<(Publication, usize)> {
    let main = contents.fields(contents.first(DOCUMENT)?);
    let size = main.block(0x12)?;
    let [w, h] = [size.num(1)?, size.num(2)?].map(|v| (f64::from(v) / EMU) as f32);
    if !(1.0..=20_000.0).contains(&w) || !(1.0..=20_000.0).contains(&h) {
        return None;
    }
    let mut doc = Publication::from_template(TemplateKind::BlankLetter);
    let named = PageSizePreset::ALL_NAMED.into_iter().find(|p| {
        let [a, b] = p.size_pt();
        (a.min(b) - w.min(h)).abs() < 0.5 && (a.max(b) - w.max(h)).abs() < 0.5
    });
    doc.page_size = named.unwrap_or(PageSizePreset::Custom(w, h));
    doc.orientation = Orientation::of([w, h]);

    let mut colors = Colors::default();
    if let Some(scheme) = main.num(0x22).map(|n| contents.fields(n)) {
        for (to, c) in colors.0.iter_mut().zip(scheme.blocks(2)) {
            *to = super::bgr(c.num(1).unwrap_or(0));
        }
        let c = colors.0;
        let palette = ColorPalette { primary: c[1], secondary: c[2], accent1: c[3], accent2: c[4], accent3: c[5], text_dark: c[0], muted: c[6] };
        doc.settings.custom_colors = Some(CustomColors(palette));
    }
    let quill = Quill::read(quill, &colors);
    let font = quill.default_font();
    doc.font_scheme = format!("{font} / {font}");

    let mut drawings = Drawings::read(shapes, pictures);
    let mut on_page = HashMap::new();
    let behind = std::mem::take(&mut drawings.backgrounds);
    for (i, s) in behind.into_iter().chain(std::mem::take(&mut drawings.shapes)).enumerate() {
        if let Some(n) = s.object {
            on_page.insert(n, (i, s));
        }
    }
    let mut parts: HashMap<u32, Vec<&Shape<'_>>> = HashMap::new();
    for s in &drawings.parts {
        parts.entry(s.part.table.unwrap_or(0)).or_default().push(s);
    }
    let mut b = Build {
        contents,
        quill: &quill,
        drawings: &drawings,
        colors,
        parts,
        next: 1,
        cells: 0,
        boxes: HashMap::new(),
        inline: HashMap::new(),
        borders: borders(contents),
        report,
        current_page: None,
        page_ole_count: 0,
    };
    let mut inline_ids = HashSet::new();
    for e in contents.first(INLINE).map(|n| contents.fields(n).blocks(2)).unwrap_or_default() {
        if let (Some(number), Some(n)) = (e.num(1), e.num(3))
            && let Some((_, s)) = on_page.get(&n)
            && let Some(o) = b.standing_in_text(s)
        {
            b.inline.insert(number, o);
            inline_ids.insert(n);
            on_page.remove(&n);
        }
    }

    let (mut masters, mut pages) = (Vec::new(), Vec::new());
    for n in main.numbers(2).into_iter().take(MAX_PAGES) {
        if contents.kind(n) != Some(PAGE) {
            continue;
        }
        let page = contents.fields(n);
        let is_master = page.text(0x0e).is_some();
        let spare_empty = !is_master && SPARE_PAGES.contains(&n) && page.numbers(2).is_empty() && page.num(0x0a).is_none();
        if spare_empty {
            continue;
        }
        b.current_page = (!is_master).then_some(pages.len() + 1);
        // Back to front is the order of the drawing, not of the page's own list.
        let mut own = Vec::new();
        for s in page.numbers(2) {
            if let Some(found) = on_page.remove(&s) {
                own.push(found);
            } else if !inline_ids.contains(&s) {
                let kind = contents.kind(s);
                let detail = kind.map(|k| format!("Page object kind {k:#x}"));
                b.report.push(ImportCategory::UnsupportedObject, b.current_page, detail);
            }
        }
        own.sort_by_key(|s| s.0);
        let mut objects = Vec::new();
        for (_, s) in &own {
            b.object(s, &Ground::page([f64::from(w), f64::from(h)]), None, 0, &mut objects);
        }
        let background = page.num(0x0a).and_then(|s| on_page.remove(&s)).map(|s| {
            b.audit_fill(&s.1.props);
            b.fill(&s.1.props)
        });
        if let Some(letter) = page.text(0x0e) {
            let master = MasterPage {
                id: b.id(),
                name: page.text(0x0f).unwrap_or_else(|| format!("Master {letter}")),
                header_text: String::new(),
                footer_text: String::new(),
                show_page_number: false,
                accent: colors.0[1],
                objects,
                background: paper(background.as_ref()),
                background_fill: background.and_then(|b| b.1),
            };
            masters.push((n, page.num(3), master));
        } else if !(objects.is_empty() && background.is_none() && SPARE_PAGES.contains(&n)) {
            pages.push((page, background, objects));
        }
    }
    b.current_page = None;
    if pages.is_empty() {
        pages.push(Default::default());
    }

    let mut margins = None;
    let mut grid: Option<(u8, u8, Option<f32>, Option<f32>)> = None;
    let mut custom_guides = Vec::new();
    let mut seen_guides = HashSet::new();
    let mut apply_guides = |gid: u32, is_master: bool| {
        if !seen_guides.insert(gid) {
            return;
        }
        let g = parse_guides(contents, gid, [w, h], is_master);
        if margins.is_none() {
            margins = g.margins;
        }
        if grid.is_none() && (g.columns > 1 || g.rows > 1) {
            grid = Some((g.columns, g.rows, g.col_gutter, g.row_gutter));
        }
        for rg in g.ruler {
            push_unique_guide(&mut custom_guides, rg);
        }
    };
    doc.pages.clear();
    for (i, (page, background, objects)) in pages.into_iter().enumerate() {
        let master = page.num(0x0d).and_then(|n| masters.iter().find(|m| m.0 == n));
        let hidden = page.on(7).unwrap_or(false);
        if let Some(gid) = master.and_then(|m| m.1) {
            apply_guides(gid, true);
        }
        if let Some(gid) = page.num(3) {
            apply_guides(gid, false);
        }
        doc.pages.push(PubPage {
            id: b.id(),
            name: (i + 1).to_string(),
            master_id: master.map(|m| m.2.id),
            background: paper(background.as_ref()),
            objects,
            hide_master: hidden,
            background_fill: background.and_then(|b| b.1),
            section: None,
        });
    }
    for (_, gid, _) in &masters {
        if let Some(gid) = *gid {
            apply_guides(gid, true);
        }
    }
    if let Some(m) = margins {
        doc.margins = m;
    }
    if let Some((cols, rows, cg, rg)) = grid {
        doc.guides.columns = cols;
        doc.guides.rows = rows;
        if let Some(cg) = cg {
            doc.guides.col_gutter = cg;
        }
        if let Some(rg) = rg {
            doc.guides.row_gutter = rg;
        }
    }
    doc.guides.custom_guides = custom_guides;
    doc.masters = masters.into_iter().map(|m| m.2).collect();
    b.fill_boxes(&mut doc);
    doc.next_id = b.next;
    let page_ole_count = b.page_ole_count;
    Some((doc, page_ole_count))
}

/// The plain colour of a background.
fn paper(b: Option<&(Rgba, Option<FillStyle>)>) -> PageBackground {
    // One that is more than a colour covers the paper by itself.
    b.filter(|b| b.1.is_none() && b.0[3] > 0).map_or_else(PageBackground::default, |b| PageBackground::Solid(b.0))
}

#[derive(Clone, Copy)]
struct GuideEntry {
    pos: f32,
    is_start: bool,
    is_layout: bool,
}

struct AxisLayout {
    margins: Option<(f32, f32)>,
    count: u8,
    gutter: Option<f32>,
    ruler: Vec<f32>,
}

struct ImportedGuides {
    margins: Option<Margins>,
    columns: u8,
    rows: u8,
    col_gutter: Option<f32>,
    row_gutter: Option<f32>,
    ruler: Vec<RulerGuide>,
}

fn push_unique_guide(out: &mut Vec<RulerGuide>, guide: RulerGuide) {
    if !out.iter().any(|g| g.axis == guide.axis && (g.pos_pt - guide.pos_pt).abs() < 0.01) {
        out.push(guide);
    }
}

/// Parse margins, column/row grid guides, and custom ruler guides from a Publisher `0x4c` chunk.
fn parse_guides(contents: &Contents<'_>, guides: u32, [w, h]: [f32; 2], is_master: bool) -> ImportedGuides {
    let f = contents.fields(guides);
    let blocks = f.blocks(2);
    let (v_blocks, h_blocks): (&[Fields<'_>], &[Fields<'_>]) = match (f.num(6).map(index), f.num(7).map(index)) {
        (Some(vc), hc) if vc <= blocks.len() => {
            let h_end = hc.map_or(blocks.len(), |n| vc.saturating_add(n).min(blocks.len()));
            (&blocks[..vc], &blocks[vc..h_end])
        }
        (None, None) if blocks.len() >= 4 => (&blocks[..2], &blocks[2..4]),
        _ => (&[], &[]),
    };
    let v = parse_axis(v_blocks, w, is_master);
    let h = parse_axis(h_blocks, h, is_master);
    let margins = match (v.margins, h.margins) {
        (Some((left, right)), Some((top, bottom))) => Some(Margins { top, bottom, left, right }),
        _ => None,
    };
    let mut ruler = Vec::new();
    for pos_pt in v.ruler {
        push_unique_guide(&mut ruler, RulerGuide { axis: GuideAxis::Vertical, pos_pt });
    }
    for pos_pt in h.ruler {
        push_unique_guide(&mut ruler, RulerGuide { axis: GuideAxis::Horizontal, pos_pt });
    }
    ImportedGuides { margins, columns: v.count, rows: h.count, col_gutter: v.gutter, row_gutter: h.gutter, ruler }
}

fn parse_axis(blocks: &[Fields<'_>], extent: f32, is_master: bool) -> AxisLayout {
    let entries: Vec<GuideEntry> = blocks
        .iter()
        .filter_map(|b| {
            let pos = (f64::from(b.int(1)?) / EMU) as f32;
            (pos.is_finite() && (-20_000.0..=20_000.0).contains(&pos)).then(|| {
                let is_start = b.on(3) == Some(true);
                let is_end = b.on(2) == Some(true);
                let is_layout = b.on(4) == Some(true) || is_start || is_end;
                GuideEntry { pos, is_start, is_layout }
            })
        })
        .collect();
    let mut layout = Vec::new();
    let mut ruler = Vec::new();
    if is_master && entries.iter().all(|e| !e.is_layout) && entries.len() >= 2 {
        layout.extend_from_slice(&entries[..2]);
        ruler.extend(entries[2..].iter().map(|e| e.pos));
    } else {
        for e in entries {
            if e.is_layout {
                layout.push(e);
            } else {
                ruler.push(e.pos);
            }
        }
    }
    if layout.len() < 2 {
        return AxisLayout { margins: None, count: 1, gutter: None, ruler };
    }
    // Sort by position; at equal coordinates an end guide precedes the next start guide (0 gutter).
    layout.sort_by(|a, b| a.pos.total_cmp(&b.pos).then_with(|| a.is_start.cmp(&b.is_start)));
    let start = layout[0].pos;
    let end = extent - layout[layout.len() - 1].pos;
    if !(start >= -0.01 && end >= -0.01 && start + end < extent) {
        return AxisLayout { margins: None, count: 1, gutter: None, ruler };
    }
    let margins = Some((start.max(0.0), end.max(0.0)));
    let (count, gutter) = grid_from_layout(&layout, &mut ruler);
    AxisLayout { margins, count, gutter, ruler }
}

fn grid_from_layout(layout: &[GuideEntry], ruler: &mut Vec<f32>) -> (u8, Option<f32>) {
    const TOL: f32 = 0.5;
    if layout.len() <= 2 {
        return (1, None);
    }
    if layout.len().is_multiple_of(2) {
        let n = layout.len() / 2;
        if let Ok(count) = u8::try_from(n)
            && (2..=64).contains(&count)
        {
            let first_w = layout[1].pos - layout[0].pos;
            let first_g = layout[2].pos - layout[1].pos;
            let cells_ok = (0..n).all(|i| {
                let w = layout[2 * i + 1].pos - layout[2 * i].pos;
                w > 0.5 && (w - first_w).abs() <= TOL
            });
            let mut gutter_sum = 0.0_f32;
            let gutters_ok = (0..n - 1).all(|i| {
                let g = layout[2 * i + 2].pos - layout[2 * i + 1].pos;
                gutter_sum += g;
                g >= -0.01 && (g - first_g).abs() <= TOL
            });
            if cells_ok && gutters_ok {
                let avg_gutter = (gutter_sum / f32::from(count - 1)).max(0.0);
                return (count, Some(avg_gutter));
            }
        }
    }
    if let Ok(count) = u8::try_from(layout.len() - 1)
        && (2..=64).contains(&count)
    {
        let first_w = layout[1].pos - layout[0].pos;
        let cells_ok = (0..layout.len() - 1).all(|i| {
            let w = layout[i + 1].pos - layout[i].pos;
            w > 0.5 && (w - first_w).abs() <= TOL
        });
        if cells_ok {
            return (count, Some(0.0));
        }
    }
    ruler.extend(layout[1..layout.len() - 1].iter().map(|e| e.pos));
    (1, None)
}

/// What a shape is placed on: the page, or the group it is in.
struct Ground {
    /// From the measure its places are in to points on the page.
    to_page: Affine,
    /// Points to one of that measure, across and down.
    scale: [f64; 2],
    turn: f64,
    flip: [bool; 2],
}

impl Ground {
    /// Places count from the middle of the page.
    fn page([w, h]: [f64; 2]) -> Self {
        Self { to_page: Affine::translate((w / 2.0, h / 2.0)) * Affine::scale(1.0 / EMU), scale: [1.0 / EMU; 2], turn: 0.0, flip: [false; 2] }
    }
}

/// A shape's box on the page before it is turned, its turn in degrees and its flips.
struct Spot {
    center: Point,
    size: [f64; 2],
    turn: f64,
    flip: [bool; 2],
}

impl Spot {
    fn of(s: &Shape<'_>, on: &Ground) -> Option<Self> {
        let [l, t, r, b] = s.place?;
        let mut turn = f64::from(s.props.fixed(4).unwrap_or(0.0));
        // What is flipped one way is kept with its turn the other way round.
        if s.flip[0] != s.flip[1] {
            turn = -turn;
        }
        let mut size = [(r - l).abs() * on.scale[0], (b - t).abs() * on.scale[1]];
        // The box of what is turned nearer to its side than to upright is kept lying on that side.
        if (45.0..135.0).contains(&turn.rem_euclid(180.0)) {
            size.swap(0, 1);
        }
        if on.flip[0] != on.flip[1] {
            turn = -turn;
        }
        let flip = [s.flip[0] != on.flip[0], s.flip[1] != on.flip[1]];
        Some(Self { center: on.to_page * Point::new((l + r) / 2.0, (t + b) / 2.0), size, turn: (on.turn + turn).rem_euclid(360.0), flip })
    }

    /// For the shapes in a group here, whose places are in `space`.
    fn ground(&self, [l, t, r, b]: [f64; 4]) -> Ground {
        let part = |size: f64, from: f64, to: f64| if (to - from).abs() > 0.5 { size / (to - from).abs() } else { 1.0 / EMU };
        let scale = [part(self.size[0], l, r), part(self.size[1], t, b)];
        let sign = self.flip.map(|f| if f { -1.0 } else { 1.0 });
        let to_page = Affine::translate(self.center.to_vec2())
            * Affine::rotate(self.turn.to_radians())
            * Affine::scale_non_uniform(sign[0] * scale[0], sign[1] * scale[1])
            * Affine::translate((-(l + r) / 2.0, -(t + b) / 2.0));
        Ground { to_page, scale, turn: self.turn, flip: self.flip }
    }

    fn rect(&self) -> [f32; 4] {
        let [w, h] = self.size;
        [self.center.x - w / 2.0, self.center.y - h / 2.0, w, h].map(|v| v as f32)
    }
}

pub(super) struct Build<'a> {
    contents: &'a Contents<'a>,
    quill: &'a Quill<'a>,
    pub(super) drawings: &'a Drawings<'a>,
    pub(super) colors: Colors,
    /// How each table's cells and edges look.
    parts: HashMap<u32, Vec<&'a Shape<'a>>>,
    next: u64,
    cells: usize,
    /// The text boxes each story runs through: their place in it, and which they are.
    boxes: HashMap<u32, Vec<(u32, u64)>>,
    /// The objects that stand in text, by their numbers there.
    inline: HashMap<u32, Inline>,
    /// The borders of pictures the publication has.
    pub(super) borders: Vec<BorderPictures>,
    report: &'a mut ImportReport,
    current_page: Option<usize>,
    page_ole_count: usize,
}

/// A drawing of a border as one that fills the place it is given, whichever way up it counts. It
/// leaves that to whoever draws it.
fn stretched(wmf: &[u8]) -> Vec<u8> {
    const HEADER: usize = 18;
    /// Four words: to set how places are mapped, to any scale both ways.
    const ANY_SCALE: [u8; 8] = [4, 0, 0, 0, 3, 1, 8, 0];
    if wmf.len() < HEADER || !wmf.starts_with(&[1, 0, 9, 0]) {
        return wmf.to_vec();
    }
    [&wmf[..HEADER], &ANY_SCALE, &wmf[HEADER..]].concat()
}

/// The borders in a publication, each with its pictures.
fn borders(contents: &Contents<'_>) -> Vec<BorderPictures> {
    let list = contents.first(BORDERS).map(|n| contents.fields(n).blocks(2)).unwrap_or_default();
    list.iter()
        .map(|b| {
            let mut images = Vec::new();
            // Places name a picture by how far into them all it begins, with a header before each.
            let mut starts = Vec::new();
            let mut at = FIRST_PICTURE;
            for picture in b.blocks(0x0a).iter().filter_map(|p| p.bytes(1)) {
                starts.push(at);
                at += picture.len();
                images.push(ImageBytes::new(stretched(picture)));
            }
            let at = b.numbers(8);
            let place = |i: usize| at.get(i).and_then(|v| starts.iter().position(|s| *s == index(*v))).unwrap_or(0);
            let usual = b.num(4).unwrap_or(1).max(1) as f32;
            let length = |id| b.num(id).map_or(1.0, |v| (v as f32 / usual).clamp(0.05, 1000.0));
            BorderPictures {
                name: b.text(3).unwrap_or_default().replace("...", ", "),
                images,
                places: std::array::from_fn(place),
                lengths: [length(5), length(6)],
                stretch: true,
                tinted: false,
            }
        })
        .collect()
}

impl Build<'_> {
    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next - 1
    }

    /// An object that stands in text. One that becomes several stays on the page.
    fn standing_in_text(&mut self, s: &Shape<'_>) -> Option<Inline> {
        let mut out = Vec::new();
        self.object(s, &Ground::page([0.0; 2]), None, 0, &mut out);
        let [o] = out.as_mut_slice() else { return None };
        if let PubObjectKind::TextBox(tb) = &mut o.kind {
            let story = self.boxes.iter().find(|b| b.1.iter().any(|x| x.1 == o.id)).map(|b| *b.0)?;
            self.boxes.remove(&story);
            words::pour(&self.story(story)?.paras, tb);
        }
        (o.rect_pt[0], o.rect_pt[1]) = (0.0, 0.0);
        let place = match s.props.num(0x38f) {
            Some(1) => InlinePlace::Left,
            Some(3) => InlinePlace::Right,
            _ => InlinePlace::Line,
        };
        Some(Inline::new(place, out.pop()?))
    }

    /// A story with the objects that stand in it.
    fn story(&self, id: u32) -> Option<Story> {
        let mut s = self.quill.story(id)?;
        for x in s.paras.iter_mut().flat_map(|p| &mut p.pieces) {
            x.object = x.number.and_then(|n| self.inline.get(&n)).cloned();
        }
        Some(s)
    }

    /// Audit fill properties for unsupported fill kinds or missing fill pictures.
    fn audit_fill(&mut self, p: &Props<'_>) {
        if p.on(0x1bf, 0x10) == Some(false) {
            return;
        }
        if let Some(kind) = p.num(0x180) {
            if matches!(kind, 2 | 3) && p.num(0x186).and_then(|n| self.drawings.picture(n)).is_none() {
                self.report.push(ImportCategory::MissingPicture, self.current_page, Some("Fill picture missing".to_owned()));
            } else if kind >= 8 {
                self.report.push(ImportCategory::UnsupportedFill, self.current_page, Some(format!("Fill kind {kind}")));
            }
        }
    }

    /// Audit effect properties for unsupported bevel or effect kinds.
    fn audit_effects(&mut self, p: &Props<'_>) {
        if p.on(0x2bf, 8) == Some(true)
            && let Some(v) = p.num(0x29a)
            && v != 0
            && super::quill::bevel(v).is_none()
        {
            self.report.push(ImportCategory::UnsupportedEffect, self.current_page, Some(format!("Bevel kind {v}")));
        }
    }

    /// The objects shape `s` becomes, added to `out`.
    fn object(&mut self, s: &Shape<'_>, on: &Ground, group: Option<u64>, depth: usize, out: &mut Vec<PubObject>) {
        let Some(mut spot) = Spot::of(s, on) else {
            self.report.push(ImportCategory::UnsupportedObject, self.current_page, Some("Object missing geometry bounds".to_owned()));
            return;
        };
        if out.len() >= MAX_OBJECTS || depth > MAX_DEPTH {
            self.report.push(ImportCategory::Approximation, self.current_page, Some("Object or group limit exceeded".to_owned()));
            return;
        }
        if !s.children.is_empty() {
            // Only one level of groups here, so what is in inner ones joins the outer.
            let id = group.unwrap_or_else(|| self.id());
            let ground = spot.ground(s.space);
            for c in &s.children {
                self.object(c, &ground, Some(id), depth + 1, out);
            }
            return;
        }
        let about = s.object.map(|n| self.contents.fields(n)).unwrap_or_default();
        let p = &s.props;
        // The old one is wide at the top.
        if forms::name(s.form) == Some("trapezoid") {
            spot.flip[1] = !spot.flip[1];
        }
        // WordArt with upright letters under each other is kept as a line of letters on their backs,
        // turned. Here it stands in a box that is not turned.
        if forms::warp(s.form).is_some() && s.props.on(0xff, 0x2000) == Some(true) && (45.0..135.0).contains(&spot.turn) {
            spot.turn -= 90.0;
            spot.size.swap(0, 1);
        }
        let is_table = s.object.is_some_and(|n| self.contents.kind(n) == Some(TABLE));
        let boxy = s.form == 202 || is_table;
        if p.on(0x13f, 1) == Some(true) {
            self.page_ole_count += 1;
            self.report.push(ImportCategory::EmbeddedOle, self.current_page, Some("Embedded OLE object".to_owned()));
        }
        if s.form == 201 && !is_table {
            self.report.push(ImportCategory::WebForm, self.current_page, Some("Form or web control".to_owned()));
        }
        let gaps = [0x384, 0x385, 0x386, 0x387].map(|id| length(p, id, 2.88));
        let mut props = ObjectProps {
            flip_h: spot.flip[0],
            flip_v: spot.flip[1],
            wrap: match (about.num(4), about.num(5)) {
                (Some(0), _) => WrapMode::None,
                (None, Some(4)) => WrapMode::TopAndBottom,
                (None | Some(1), _) => WrapMode::Square,
                // Text goes around what there is to see of the object, which for a bare box is nothing.
                (Some(3), _) if s.form == 202 && self.fill(p) == ([0; 4], None) && self.line(p).is_none() => WrapMode::None,
                _ if boxy => WrapMode::Square,
                (Some(3), _) => WrapMode::Through,
                _ => WrapMode::Tight,
            },
            wrap_gap: gaps[0],
            wrap_gaps: gaps.iter().any(|g| (g - gaps[0]).abs() > 0.005).then_some(gaps),
            wrap_side: match about.num(5) {
                Some(1) => WrapSide::Left,
                Some(2) => WrapSide::Right,
                Some(3) => WrapSide::Largest,
                _ => WrapSide::Both,
            },
            alt_text: p.text(0x381).unwrap_or_default(),
            ..ObjectProps::default()
        };
        self.effects(p, spot.size, &mut props);
        self.audit_effects(p);
        props.border_art = about.num(9).and_then(|n| self.border_art(p, n, about.get(7).is_none()));
        let bare = props.border_art.is_some();
        let mut together = group;
        let kinds = if is_table {
            self.table(s.object.unwrap_or(0), &about).map(PubObjectKind::Table).into_iter().collect()
        } else if let Some(warp) = forms::warp(s.form) {
            self.audit_fill(p);
            vec![PubObjectKind::WordArt(self.word_art(p, warp))]
        } else if let Some(pic) = self.picture(p, &mut props) {
            vec![PubObjectKind::Picture(pic)]
        } else {
            if p.num(0x104).is_some() {
                self.report.push(ImportCategory::MissingPicture, self.current_page, Some("Picture data missing or unsupported".to_owned()));
            }
            if boxy {
                self.audit_fill(p);
                let mut tb = self.frame(p, &about);
                (tb.fill, props.fill) = self.fill(p);
                tb.rich.columns = p.num(0x8c).unwrap_or(0).min(60) as u8;
                tb.rich.column_gap = if tb.rich.columns > 1 { length(p, 0x8d, 5.76) } else { 0.0 };
                if let Some(line) = self.line(p) {
                    (tb.stroke, tb.stroke_width, props.dash) = line;
                }
                vec![PubObjectKind::TextBox(tb)]
            } else {
                self.audit_fill(p);
                if s.form != 0 && s.form != 201 && forms::name(s.form).is_none() && looks::paths(p).is_empty() {
                    self.report.push(ImportCategory::UnsupportedShape, self.current_page, Some(format!("Shape kind {}", s.form)));
                }
                let shapes = self.shape(s, &about, spot.size);
                // An outline of several figures becomes several shapes that belong together.
                if shapes.len() > 1 && group.is_none() {
                    together = Some(self.id());
                }
                shapes.into_iter().map(PubObjectKind::Shape).collect()
            }
        };
        props.fill = props.fill.take().map(|f| Self::fitted(p, f, spot.size));
        for mut kind in kinds {
            if let PubObjectKind::Shape(s) = &mut kind {
                s.style.fill = s.style.fill.take().map(|f| Self::fitted(p, f, spot.size));
            }
            if bare {
                // Its border is all of pictures.
                match &mut kind {
                    PubObjectKind::TextBox(t) => {
                        t.stroke_width = 0.0;
                        let more = props.border_art.as_ref().map_or(0.0, |b| b.size / 2.0);
                        t.rich.insets = Some(t.rich.insets.unwrap_or([t.margin_pt; 4]).map(|i| i + more));
                    }
                    PubObjectKind::Shape(s) => s.stroke_width = 0.0,
                    PubObjectKind::Picture(p) => p.border_width = 0.0,
                    _ => {}
                }
            }
            let id = self.id();
            if let (PubObjectKind::TextBox(_), Some(story)) = (&kind, about.num(0x27)) {
                self.boxes.entry(story).or_default().push((about.num(0x28).unwrap_or(0), id));
            }
            out.push(PubObject {
                id,
                name: p.text(0x380).unwrap_or_else(|| format!("{} {id}", kind.type_name())),
                rect_pt: spot.rect(),
                rotation_deg: spot.turn as f32,
                opacity: 1.0,
                shadow: false,
                locked: false,
                visible: true,
                group_id: together,
                kind,
                props: props.clone(),
            });
        }
    }

    /// An empty text box with the margins and direction a shape gives its words.
    fn frame(&self, p: &Props<'_>, about: &Fields<'_>) -> TextBoxData {
        // Margins count from the inside of the border.
        let border = self.line(p).map_or(0.0, |l| l.1 / 2.0);
        let insets = [(0x81, 7.2), (0x82, 3.6), (0x83, 7.2), (0x84, 3.6)].map(|(id, usual)| length(p, id, usual) + border);
        let mut tb = TextBoxData {
            text: String::new(),
            font_family: self.quill.default_font(),
            font_size: 10.0,
            color: self.colors.0[0],
            margin_pt: insets[0],
            fill: [0; 4],
            stroke: [0; 4],
            hyphenate: about.num(0x27).is_none_or(|story| self.quill.hyphenates(story)),
            ..TextBoxData::default()
        };
        tb.rich.gap_above = true;
        tb.rich.hyphen_zone = RichText::HYPHEN_ZONE;
        tb.rich.insets = insets.iter().any(|i| *i != insets[0]).then_some(insets);
        tb.rich.valign = valign(about.num(0x35));
        tb.rich.direction = match p.num(0x88) {
            Some(1 | 3 | 5) => TextFlowDirection::Rotate90,
            Some(2) => TextFlowDirection::Rotate270,
            _ => TextFlowDirection::Horizontal,
        };
        tb
    }

    fn shape(&self, s: &Shape<'_>, about: &Fields<'_>, [w, h]: [f64; 2]) -> Vec<ShapeData> {
        let p = &s.props;
        let preset = forms::name(s.form);
        let name = preset.unwrap_or("rect");
        let (fill, style) = self.fill(p);
        let (stroke, stroke_width, dash) = self.line(p).unwrap_or(([0; 4], 0.0, DashKind::Solid));
        let story = about.num(0x27).and_then(|n| self.story(n)).filter(|s| !s.is_empty());
        let text = story.map(|s| {
            let mut tb = self.frame(p, about);
            words::pour(&s.paras, &mut tb);
            Box::new(tb)
        });
        let data = ShapeData {
            shape_kind: ShapeKind::Rectangle,
            fill,
            fill_end: None,
            stroke,
            stroke_width,
            dashed: false,
            corner_radius: 0.0,
            style: ShapeStyle {
                preset: Some(name.to_owned()),
                adjust: forms::adjust(name, &std::array::from_fn(|i| p.int(0x147 + i as u16)), w, h),
                fill: style,
                dash,
                arrow_start: looks::arrow(p.num(0x1d0)),
                arrow_end: looks::arrow(p.num(0x1d1)),
                start_size: looks::head_size(p.num(0x1d2), p.num(0x1d3)),
                end_size: looks::head_size(p.num(0x1d4), p.num(0x1d5)),
                text,
                ..ShapeStyle::default()
            },
        };
        if name == "arc" {
            // Its line, and what it fills on its own: a slice.
            let (line, slice) = looks::arc(p);
            let with =
                |path, data: ShapeData| ShapeData { style: ShapeStyle { path: Some(path), preset: None, adjust: Vec::new(), ..data.style }, ..data };
            let filled = data.fill[3] > 0 || data.style.fill.is_some();
            let slice = filled.then(|| with(slice, ShapeData { stroke: [0; 4], stroke_width: 0.0, ..data.clone() }));
            return slice
                .into_iter()
                .chain([with(line, ShapeData { fill: [0; 4], style: ShapeStyle { fill: None, ..data.style.clone() }, ..data })])
                .collect();
        }
        let paths = if preset.is_none() { looks::paths(p) } else { Vec::new() };
        if paths.is_empty() {
            return vec![data];
        }
        let mut data = data;
        (data.style.preset, data.style.adjust) = (None, Vec::new());
        let with = |path| ShapeData { style: ShapeStyle { path: Some(path), ..data.style.clone() }, ..data.clone() };
        paths.into_iter().map(with).collect()
    }

    fn table(&mut self, n: u32, about: &Fields<'_>) -> Option<TableData> {
        let side = |id| about.num(id).map(index).filter(|n| (1..=MAX_SIDE).contains(n));
        let (rows, cols) = (side(0x66)?, side(0x67)?);
        self.cells += rows * cols;
        if self.cells > MAX_CELLS {
            self.report.push(ImportCategory::Approximation, self.current_page, Some("Table exceeded maximum cell limit".to_owned()));
            return None;
        }
        let points = |v: u32| (f64::from(v) / EMU) as f32;
        // Columns first, then rows.
        let sizes: Vec<f32> = about.blocks(0x6d).iter().map(|s| points(s.num(2).unwrap_or(0))).collect();
        let look = about.num(0x6b).map(|n| self.contents.fields(n)).unwrap_or_default();
        let cells = look.blocks(2);
        let story = about.num(0x27).and_then(|s| self.story(s)).unwrap_or_default();
        let usual = words::usual(&story.paras);

        let mut t =
            TableData { rows, cols, cells: vec![vec![String::new(); cols]; rows], border_width: 0.0, stripe_fill: [0; 4], ..TableData::empty() };
        t.layout.col_widths = sizes.iter().take(cols).copied().collect();
        t.layout.row_heights = sizes.iter().skip(cols).take(rows).copied().collect();
        if let Some(l) = &usual {
            (t.font_size, t.layout.font, t.layout.text_color) = (l.size, Some(l.font.clone()), Some(l.color));
        }
        t.layout.gap_above = true;

        let none = Vec::new();
        let mut fills: HashMap<u32, Rgba> = HashMap::new();
        // The line that starts at a point of the grid and goes right, or down.
        let mut lines: [HashMap<(u32, u32), (Rgba, f32)>; 2] = Default::default();
        let mut across: HashMap<(u32, u32), (Rgba, f32)> = HashMap::new();
        for s in self.parts.get(&n).unwrap_or(&none) {
            let Part { kind, cell, from, to, .. } = s.part;
            let width = length(&s.props, 0x1cb, 0.75);
            // A cell's line from corner to corner is a real one.
            if kind == 3
                && let Some((c, width, _)) = self.line(&s.props)
            {
                across.insert((from[0], from[1]), (c, width));
            }
            match (kind, self.color(&s.props, 0x181, 0x182)) {
                (0, _) => {
                    fills.insert(cell, self.fill(&s.props).0);
                }
                // A line is kept as a fill as wide as it is.
                (1, Some(c)) if width > 0.0 => lines[0].extend((from[1]..to[1]).take(MAX_SIDE).map(|i| ((from[0], i), (c, width)))),
                (2, Some(c)) if width > 0.0 => lines[1].extend((from[0]..to[0]).take(MAX_SIDE).map(|i| ((i, from[1]), (c, width)))),
                _ => {}
            }
        }

        let mut paras = story.paras.as_slice();
        let mut done = HashSet::new();
        for (i, c) in cells.iter().enumerate() {
            let mut own: &[Para] = &[];
            if let Some(n) = story.cells.get(i) {
                (own, paras) = paras.split_at((*n).min(paras.len()));
            }
            let at = |id| index(c.num(id).unwrap_or(0));
            let (r0, r1, c0, c1) = (at(1), at(2).max(at(1)).min(rows - 1), at(3), at(4).max(at(3)).min(cols - 1));
            if r0 >= rows || c0 >= cols {
                continue;
            }
            if !done.insert((r0, c0)) {
                // The other half of a cell with a line across it: its words follow the first half's.
                let rest = words::plain(own);
                if !rest.trim().is_empty() {
                    let text = &mut t.cells[r0][c0];
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&rest);
                }
                continue;
            }
            if r1 > r0 || c1 > c0 {
                t.layout.merges.push(CellMerge { row: r0, col: c0, rows: r1 - r0 + 1, cols: c1 - c0 + 1 });
            }
            t.cells[r0][c0] = words::plain(own);
            let line = |way: usize, r: usize, c: usize| lines[way].get(&(r as u32, c as u32)).copied();
            let borders = [line(1, r0, c0), line(0, r0, c0), line(1, r0, c1 + 1), line(0, r1 + 1, c0)];
            let look = words::cell(own, usual.as_deref());
            let style = CellStyle {
                fill: Some(fills.get(&(i as u32)).copied().unwrap_or([0; 4])),
                align: own.first().map(|p| p.look.align).filter(|a| *a != TextAlign::Left),
                valign: Some(valign(c.num(7).map(|v| v & 3))),
                text: look.text,
                para: look.para,
                spans: look.spans,
                paras: look.paras,
                direction: None,
                insets: Some(std::array::from_fn(|i| {
                    // Kept as left, right, top, bottom, and counted from the inside of a border.
                    let margin = c.num([0x0a, 0x0c, 0x0b, 0x0d][i]).map_or(0.0, points);
                    (margin + borders[i].map_or(0.0, |b| b.1 / 2.0)).clamp(0.0, 500.0)
                })),
                borders: Some(borders),
                // Down to the right, up to the right.
                diagonals: match c.num(5).map_or(0, |v| v & 5) {
                    5 => [false, true],
                    1 => [true, false],
                    _ => [false; 2],
                },
                diagonal: c.num(5).is_some_and(|v| v & 1 != 0).then(|| across.get(&(r0 as u32, c0 as u32)).copied().unwrap_or(([0; 4], 0.0))),
            };
            t.layout.cells.push((r0, c0, style));
        }
        Some(t)
    }

    /// Put each story in the first of its boxes, and join them in order.
    fn fill_boxes(&mut self, doc: &mut Publication) {
        struct Link {
            story: Option<Story>,
            ends: [Option<u64>; 2],
        }
        let mut links: HashMap<u64, Link> = HashMap::new();
        for (story, mut boxes) in std::mem::take(&mut self.boxes) {
            boxes.sort_unstable();
            for (i, (_, id)) in boxes.iter().enumerate() {
                let other = |i: Option<usize>| i.and_then(|i| boxes.get(i)).map(|b| b.1);
                let story = if i == 0 { self.story(story) } else { None };
                links.insert(*id, Link { story, ends: [other(i.checked_sub(1)), other(Some(i + 1))] });
            }
        }
        let objects = doc.pages.iter_mut().flat_map(|p| &mut p.objects).chain(doc.masters.iter_mut().flat_map(|m| &mut m.objects));
        for o in objects {
            if let (PubObjectKind::TextBox(tb), Some(link)) = (&mut o.kind, links.remove(&o.id)) {
                [tb.linked_prev, tb.linked_next] = link.ends;
                if let Some(s) = link.story {
                    words::pour(&s.paras, tb);
                }
            }
        }
    }
}

fn valign(v: Option<u32>) -> VAlign {
    match v {
        Some(1) => VAlign::Middle,
        Some(2) => VAlign::Bottom,
        _ => VAlign::Top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drawing of one black box, with its window's height below nothing if `up`.
    fn drawing(up: bool) -> Vec<u8> {
        let mut d: Vec<u8> = [1u16, 9, 0x300, 0, 0, 1, 12, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut record = |func: u16, args: &[i16]| {
            d.extend(u32::try_from(3 + args.len()).unwrap().to_le_bytes());
            d.extend(func.to_le_bytes());
            d.extend(args.iter().flat_map(|v| v.to_le_bytes()));
        };
        record(0x020b, &[if up { 100 } else { 0 }, 0]);
        record(0x020c, &[if up { -100 } else { 100 }, 100]);
        // A black brush, then a box over the first quarter of the height.
        record(0x02fc, &[0, 0, 0, 0]);
        record(0x012d, &[0]);
        record(0x041b, &[25, 100, 0, 0]);
        record(0, &[]);
        d
    }

    #[test]
    fn a_drawing_for_a_border_stands_the_way_its_window_does() {
        let ink = |up| {
            let d = crate::drawing::read(&stretched(&drawing(up))).unwrap();
            let px = crate::raster::to_image(&crate::scene::Scene { size: d.size, nodes: d.nodes }, 72.0, None).unwrap();
            let (w, h) = px.dimensions();
            [h / 8, h - 1 - h / 8].map(|y| px.get_pixel(w / 2, y).0[3] > 100)
        };
        assert_eq!((ink(false), ink(true)), ([true, false], [false, true]));
    }
}
