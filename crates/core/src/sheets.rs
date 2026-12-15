//! Places pages on sheets of paper: booklets, copies, several pages to a sheet, tiles, bleeds and
//! crop marks.

use kurbo::Affine;

use crate::model::{PrintSettings, Publication, SheetLayout};
use crate::props::Recolor;
use crate::reading::Meaning;
use crate::render::{RenderOptions, Renderer};
use crate::scene::{Group, Node, Paint, Picture, Scene, rect_path};

/// Room left around a trimmed page for its crop marks.
const MARK_ROOM: f32 = 27.0;
const MARK_LENGTH: f32 = 18.0;
const MARK_GAP: f32 = 4.5;
/// Overlap of neighbouring tiles.
const TILE_OVERLAP: f32 = 18.0;
/// Most sheets one job makes.
pub const MAX_SHEETS: usize = 50_000;

/// One page as printed for one merge record.
pub type PageJob = (usize, Option<usize>);

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub job: PageJob,
    /// Where the trimmed page's top left lands.
    pub at: [f32; 2],
    /// The part of the sheet this page may ink: x, y, width, height.
    pub clip: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub size: [f32; 2],
    pub places: Vec<Place>,
    /// The trimmed page, when the sheet is larger than it.
    pub trim: Option<[f32; 4]>,
}

/// The pages `doc` prints: `pages`, or all of them, once for every record of a merge.
pub fn jobs(doc: &Publication, pages: Option<&[usize]>, merge: bool) -> Vec<PageJob> {
    let all: Vec<usize> = (0..doc.pages.len()).collect();
    let pages: Vec<usize> = pages.unwrap_or(&all).iter().copied().filter(|p| *p < doc.pages.len()).collect();
    if !merge {
        return pages.iter().map(|p| (*p, None)).collect();
    }
    doc.mail_merge.included().into_iter().flat_map(|r| pages.iter().map(move |p| (*p, Some(r)))).take(MAX_SHEETS).collect()
}

/// `"1-3, 5"` as zero-based page numbers.
pub fn parse_range(text: &str, count: usize) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let bad = || format!("\u{201c}{part}\u{201d} is not a page or a range of pages.");
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => {
                let a = if a.trim().is_empty() { 1 } else { a.trim().parse::<usize>().map_err(|_| bad())? };
                let b = if b.trim().is_empty() { count } else { b.trim().parse::<usize>().map_err(|_| bad())? };
                (a, b)
            }
            None => {
                let n = part.parse::<usize>().map_err(|_| bad())?;
                (n, n)
            }
        };
        if a == 0 || b < a || b > count {
            return Err(format!("This publication has pages 1 to {count}."));
        }
        out.extend(a - 1..b);
    }
    if out.is_empty() { Err("Type the pages to use, such as 1-3, 5.".to_owned()) } else { Ok(out) }
}

/// How many `item`s fit in `room` with `gap` between them.
fn fits(room: f32, item: f32, gap: f32) -> usize {
    (((room + gap + 0.01) / (item + gap).max(1.0)).floor().max(0.0) as usize).min(200)
}

/// The paper `settings` print on, turned the way that holds more pages.
fn paper_for(settings: &PrintSettings, page: [f32; 2]) -> [f32; 2] {
    let [a, b] = settings.paper.unwrap_or([612.0, 792.0]).map(|v| if v.is_finite() { v.clamp(72.0, 14_400.0) } else { 612.0 });
    let count = |w: f32, h: f32| {
        let m = settings.margin.max(0.0) * 2.0;
        fits(w - m, page[0], settings.gap.max(0.0)) * fits(h - m, page[1], settings.gap.max(0.0))
    };
    if count(b, a) > count(a, b) { [b, a] } else { [a, b] }
}

pub fn plan(doc: &Publication, settings: &PrintSettings, jobs: &[PageJob]) -> Vec<Sheet> {
    let page = doc.page_dims_pt();
    let [w, h] = page;
    let bleed = if settings.bleed.is_finite() { settings.bleed.clamp(0.0, 72.0) } else { 0.0 };
    let place = |job: PageJob, x: f32, y: f32| Place { job, at: [x, y], clip: [x - bleed, y - bleed, w + 2.0 * bleed, h + 2.0 * bleed] };
    match settings.layout {
        SheetLayout::OnePage => jobs
            .iter()
            .map(|job| {
                let pad = if settings.crop_marks { bleed + MARK_ROOM } else { bleed };
                let size = match settings.paper {
                    Some(p) => {
                        let turn = (p[0] > p[1]) != (w > h);
                        let p = if turn { [p[1], p[0]] } else { p };
                        [p[0].max(72.0), p[1].max(72.0)]
                    }
                    None => [w + 2.0 * pad, h + 2.0 * pad],
                };
                let (x, y) = ((size[0] - w) / 2.0, (size[1] - h) / 2.0);
                let trim = (size != page).then_some([x, y, w, h]);
                Sheet { size, places: vec![place(*job, x, y)], trim }
            })
            .collect(),
        SheetLayout::Booklet => {
            let n = jobs.len().div_ceil(4) * 4;
            let size = settings.paper.map_or([w * 2.0, h], |p| [p[0].max(p[1]), p[0].min(p[1])]);
            let (x, y) = ((size[0] - 2.0 * w) / 2.0, (size[1] - h) / 2.0);
            (0..n / 2)
                .map(|side| {
                    // The outermost sheet holds the last and first pages; its back the next two in.
                    let (low, high) = (side, n - 1 - side);
                    let (left, right) = if side % 2 == 0 { (high, low) } else { (low, high) };
                    let mut places = Vec::new();
                    for (i, p) in [left, right].into_iter().enumerate() {
                        if let Some(job) = jobs.get(p) {
                            let mut pl = place(*job, x + i as f32 * w, y);
                            // Ink must not cross the fold.
                            pl.clip = if i == 0 {
                                [x - bleed, y - bleed, w + bleed, h + 2.0 * bleed]
                            } else {
                                [x + w, y - bleed, w + bleed, h + 2.0 * bleed]
                            };
                            places.push(pl);
                        }
                    }
                    Sheet { size, places, trim: None }
                })
                .collect()
        }
        SheetLayout::CopiesPerSheet | SheetLayout::MultiplePages => {
            let size = paper_for(settings, page);
            let (gap, m) = (settings.gap.clamp(0.0, 720.0), settings.margin.clamp(0.0, 720.0));
            let (cols, rows) = (fits(size[0] - 2.0 * m, w, gap).max(1), fits(size[1] - 2.0 * m, h, gap).max(1));
            let used = [cols as f32 * (w + gap) - gap, rows as f32 * (h + gap) - gap];
            let (x0, y0) = ((size[0] - used[0]) / 2.0, (size[1] - used[1]) / 2.0);
            let spot = |job: PageJob, i: usize| {
                let mut p = place(job, x0 + (i % cols) as f32 * (w + gap), y0 + (i / cols) as f32 * (h + gap));
                // A bleed runs at most halfway to the next copy.
                let b = bleed.min(gap / 2.0);
                p.clip = [p.at[0] - b, p.at[1] - b, w + 2.0 * b, h + 2.0 * b];
                p
            };
            let per = cols * rows;
            if settings.layout == SheetLayout::CopiesPerSheet {
                jobs.iter().map(|j| Sheet { size, places: (0..per).map(|i| spot(*j, i)).collect(), trim: None }).collect()
            } else {
                jobs.chunks(per).map(|c| Sheet { size, places: c.iter().enumerate().map(|(i, j)| spot(*j, i)).collect(), trim: None }).collect()
            }
        }
        SheetLayout::Tiled => {
            let size = settings.paper.unwrap_or([612.0, 792.0]).map(|v| if v.is_finite() { v.clamp(72.0, 14_400.0) } else { 612.0 });
            let m = settings.margin.clamp(0.0, 30.0);
            let inner = [size[0] - 2.0 * m, size[1] - 2.0 * m];
            let count = |len: f32, room: f32| {
                if len <= room { 1 } else { (((len - TILE_OVERLAP) / (room - TILE_OVERLAP).max(1.0)).ceil() as usize).min(200) }
            };
            let (cols, rows) = (count(w, inner[0]), count(h, inner[1]));
            let mut out = Vec::new();
            for job in jobs {
                for r in 0..rows {
                    for c in 0..cols {
                        let x = m - c as f32 * (inner[0] - TILE_OVERLAP);
                        let y = m - r as f32 * (inner[1] - TILE_OVERLAP);
                        let clip = [m, m, inner[0], inner[1]];
                        out.push(Sheet { size, places: vec![Place { job: *job, at: [x, y], clip }], trim: None });
                        if out.len() >= MAX_SHEETS {
                            return out;
                        }
                    }
                }
            }
            out
        }
    }
}

/// Draws planned sheets, keeping the renderer of the record it last drew.
pub struct SheetRenderer<'a> {
    doc: &'a Publication,
    settings: PrintSettings,
    opts: RenderOptions,
    current: Option<(Option<usize>, Renderer<'a>)>,
}

impl<'a> SheetRenderer<'a> {
    pub fn new(doc: &'a Publication, settings: PrintSettings, opts: RenderOptions) -> Self {
        let opts = RenderOptions { bleed: settings.bleed, ..opts };
        Self { doc, settings, opts, current: None }
    }

    pub fn sheet(&mut self, s: &Sheet) -> Scene {
        let page = self.doc.page_dims_pt();
        let mut nodes = Vec::new();
        for p in &s.places {
            let (index, record) = p.job;
            let record = record.or(self.opts.record);
            if self.current.as_ref().is_none_or(|c| c.0 != record) {
                self.current = Some((record, Renderer::new(self.doc, RenderOptions { record, ..self.opts.clone() })));
            }
            let Some((_, r)) = &self.current else { continue };
            let inner = Group {
                transform: Affine::translate((f64::from(p.at[0]), f64::from(p.at[1]))),
                meaning: Some(Meaning::Page),
                ..Group::of(r.page(index).nodes)
            };
            let [x, y, w, h] = p.clip;
            nodes.push(Node::Group(Group { clip: Some(rect_path(x, y, w, h)), ..Group::of(vec![Node::Group(inner)]) }));
        }
        if self.settings.crop_marks {
            for p in s.places.iter().filter(|_| self.settings.layout != SheetLayout::Tiled) {
                let mut lines = Vec::new();
                marks([p.at[0], p.at[1], page[0], page[1]], self.settings.bleed, &mut lines);
                nodes.push(Node::Group(Group { registration: true, ..Group::of(lines) }));
            }
        }
        if self.settings.grayscale {
            grayscale(&mut nodes);
        }
        Scene { size: s.size, nodes }
    }
}

fn marks([x, y, w, h]: [f32; 4], bleed: f32, out: &mut Vec<Node>) {
    let near = MARK_GAP.max(bleed.clamp(0.0, 72.0));
    let far = near + MARK_LENGTH;
    let k = [0, 0, 0, 255];
    for px in [x, x + w] {
        out.push(Node::line((px, y - far), (px, y - near), k, 0.25));
        out.push(Node::line((px, y + h + near), (px, y + h + far), k, 0.25));
    }
    for py in [y, y + h] {
        out.push(Node::line((x - far, py), (x - near, py), k, 0.25));
        out.push(Node::line((x + w + near, py), (x + w + far, py), k, 0.25));
    }
}

/// Take the colour out of everything.
pub fn grayscale(nodes: &mut [Node]) {
    let grey = |c: &mut [u8; 4]| {
        let v = (0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])).round() as u8;
        (c[0], c[1], c[2]) = (v, v, v);
    };
    for n in nodes {
        match n {
            Node::Path { fill, stroke, .. } => {
                match fill {
                    Some(Paint::Solid(c)) => grey(c),
                    Some(Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => stops.iter_mut().for_each(|s| grey(&mut s.color)),
                    Some(Paint::Pattern { fore, back, .. }) => {
                        grey(fore);
                        grey(back);
                    }
                    None => {}
                }
                if let Some(s) = stroke {
                    grey(&mut s.color);
                }
            }
            Node::Glyphs(r) => grey(&mut r.color),
            Node::Image { picture, .. } => {
                let e = crate::props::PictureEdit { recolor: Recolor::Grayscale, ..Default::default() };
                let pixels = crate::picture::adjust(&picture.pixels, &e);
                *picture = Picture { pixels: std::sync::Arc::new(pixels), source: None };
            }
            Node::Group(g) => {
                if let Some(t) = &mut g.tint {
                    grey(t);
                }
                grayscale(&mut g.nodes);
            }
            Node::Link { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TemplateKind;

    fn doc(pages: usize, kind: TemplateKind) -> Publication {
        let mut d = Publication::from_template(kind);
        while d.pages.len() < pages {
            d.add_blank_page(d.pages.len() - 1);
        }
        d
    }
    fn set(layout: SheetLayout) -> PrintSettings {
        PrintSettings { layout, ..Default::default() }
    }
    fn pages(s: &Sheet) -> Vec<usize> {
        s.places.iter().map(|p| p.job.0 + 1).collect()
    }

    #[test]
    fn booklets_fold_in_order() {
        let d = doc(8, TemplateKind::BlankLetter);
        let s = plan(&d, &set(SheetLayout::Booklet), &jobs(&d, None, false));
        assert_eq!(s.iter().map(pages).collect::<Vec<_>>(), [vec![8, 1], vec![2, 7], vec![6, 3], vec![4, 5]]);
        assert_eq!(s[0].size, [1224.0, 792.0]);
        // Five pages make two folded sheets with blanks at the end.
        let d = doc(5, TemplateKind::BlankLetter);
        let s = plan(&d, &set(SheetLayout::Booklet), &jobs(&d, None, false));
        assert_eq!(s.iter().map(pages).collect::<Vec<_>>(), [vec![1], vec![2], vec![3], vec![4, 5]]);
        assert_eq!(s[0].places[0].at[0], 612.0, "the first page is on the right");
    }

    #[test]
    fn business_cards_fill_a_sheet() {
        let d = doc(1, TemplateKind::BusinessCard);
        let s = plan(&d, &set(SheetLayout::CopiesPerSheet), &jobs(&d, None, false));
        assert_eq!((s.len(), s[0].places.len()), (1, 12), "three by four 3.5 x 2 cards on Letter turned sideways");
        for p in &s[0].places {
            assert!(p.at[0] >= 0.0 && p.at[0] + 252.0 <= s[0].size[0] && p.at[1] + 144.0 <= s[0].size[1]);
        }
    }

    #[test]
    fn several_pages_share_a_sheet() {
        let d = doc(14, TemplateKind::BusinessCard);
        let s = plan(&d, &set(SheetLayout::MultiplePages), &jobs(&d, None, false));
        assert_eq!(s.iter().map(|s| s.places.len()).collect::<Vec<_>>(), [12, 2]);
    }

    #[test]
    fn tiles_cover_the_whole_page() {
        let mut d = doc(1, TemplateKind::BlankLetter);
        d.page_size = crate::model::PageSizePreset::Tabloid;
        let s = plan(&d, &set(SheetLayout::Tiled), &jobs(&d, None, false));
        assert_eq!(s.len(), 4);
        let last = &s[3].places[0];
        assert!(last.at[0] + 792.0 <= last.clip[0] + last.clip[2] + 0.01 && last.at[1] + 1224.0 <= last.clip[1] + last.clip[3] + 0.01);
    }

    #[test]
    fn crop_marks_grow_the_sheet_and_stay_off_the_page() {
        let d = doc(1, TemplateKind::BlankLetter);
        let settings = PrintSettings { crop_marks: true, bleed: 9.0, ..Default::default() };
        let s = plan(&d, &settings, &jobs(&d, None, false));
        assert_eq!(s[0].size, [612.0 + 72.0, 792.0 + 72.0]);
        assert_eq!(s[0].trim, Some([36.0, 36.0, 612.0, 792.0]));
        let scene = SheetRenderer::new(&d, settings, RenderOptions::default()).sheet(&s[0]);
        let [_, Node::Group(marks)] = &scene.nodes[..] else { panic!("the page and its marks") };
        assert!(marks.registration && marks.nodes.len() == 8);
    }

    #[test]
    fn merges_print_each_included_record() {
        let mut d = doc(2, TemplateKind::BlankLetter);
        d.mail_merge = crate::merge::MailMergeState::default();
        d.mail_merge.rows[1].include = false;
        assert_eq!(jobs(&d, None, true), [(0, Some(0)), (1, Some(0)), (0, Some(2)), (1, Some(2))]);
        assert_eq!(jobs(&d, Some(&[1, 9]), false), [(1, None)]);
    }

    #[test]
    fn page_ranges() {
        assert_eq!(parse_range("1-3, 5", 5).unwrap(), [0, 1, 2, 4]);
        assert_eq!(parse_range("4-", 5).unwrap(), [3, 4]);
        for bad in ["", "0", "6", "3-1", "x", "1-99999999999999999999999"] {
            assert!(parse_range(bad, 5).is_err(), "{bad}");
        }
    }

    #[test]
    fn grayscale_leaves_no_colour() {
        let d = doc(1, TemplateKind::EventFlyer);
        let settings = PrintSettings { grayscale: true, ..Default::default() };
        let s = plan(&d, &settings, &jobs(&d, None, false));
        let scene = SheetRenderer::new(&d, settings, RenderOptions::default()).sheet(&s[0]);
        let img = crate::raster::to_image(&scene, 36.0, Some([255; 4])).unwrap();
        assert!(img.pixels().all(|p| p.0[0].abs_diff(p.0[1]) <= 1 && p.0[1].abs_diff(p.0[2]) <= 1));
    }
}
