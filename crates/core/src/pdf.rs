//! PDF export: the pages' [`Scene`]s written with their fonts, vector shapes, pictures and links.

use std::collections::HashMap;

use craft_pdf::write::backend::action::{Action, LinkAction};
use craft_pdf::write::backend::annotation::{Annotation, LinkAnnotation, Target};
use craft_pdf::write::backend::color::Color;
use craft_pdf::write::backend::configure::{Archival, PdfVersion};
use craft_pdf::write::backend::destination::XyzDestination;
use craft_pdf::write::backend::geom::{Path, PathBuilder, Point, Rect as PdfRect, Size, Transform};
use craft_pdf::write::backend::image::{BitsPerComponent, CustomImage, Image, ImageColorspace};
use craft_pdf::write::backend::metadata::DateTime;
use craft_pdf::write::backend::num::NormalizedF32;
use craft_pdf::write::backend::outline::{Outline, OutlineNode};
use craft_pdf::write::backend::page::PageSettings;
use craft_pdf::write::backend::paint::{Fill, FillRule, LineCap, LineJoin, LinearGradient, Pattern, RadialGradient, SpreadMethod, Stop, StrokeDash};
use craft_pdf::write::backend::surface::Surface;
use craft_pdf::write::backend::text::{Font, GlyphId, KrillaGlyph};
use craft_pdf::write::backend::{GroupColorSpace, OutputIntent};
use craft_pdf::write::{self, Metadata, Writer, backend};
use kurbo::{Affine, BezPath, PathEl, Rect};

use crate::model::{InkMode, PrintSettings, Publication};
use crate::press::{self, Press};
use crate::props::{GradientStop, Rgba};
use crate::raster;
use crate::render::{RenderOptions, object_bounds};
use crate::scene::{Group, Node, Paint, Picture, Scene, Stroke};
use crate::sheets::{self, PageJob, SheetRenderer};

pub use craft_pdf::write::WriteError;

/// Resolution of the soft shadows and glows, which a PDF has no way to draw.
const EFFECT_DPI: f32 = 200.0;

#[derive(Clone, Debug, Default)]
pub struct PdfOptions {
    /// Zero-based pages; `None` for all.
    pub pages: Option<Vec<usize>>,
    /// One copy of the pages for every merge recipient.
    pub merge: bool,
    pub settings: PrintSettings,
    pub render: RenderOptions,
    /// For keeping: PDF/A-2b, with everything it needs to look the same in many years.
    pub archive: bool,
}

/// The publication as its own pages, for reading on screen.
pub fn export(doc: &Publication) -> Result<Vec<u8>, WriteError> {
    let render = RenderOptions { record: doc.preview_record(), ..Default::default() };
    export_with(doc, &PdfOptions { render, ..Default::default() })
}

pub fn export_with(doc: &Publication, opts: &PdfOptions) -> Result<Vec<u8>, WriteError> {
    if opts.settings.separations {
        return separated(doc, opts);
    }
    composite(doc, opts)
}

fn metadata(doc: &Publication) -> Metadata {
    let some = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
    Metadata {
        creator: "Pubcraft".into(),
        producer: "Pubcraft".into(),
        title: some(doc.title.trim_end_matches(".pubx")),
        authors: some(&doc.settings.author).into_iter().collect(),
        description: some(&doc.settings.subject),
        keywords: doc.settings.keywords.split(',').filter_map(some).collect(),
        ..Default::default()
    }
}

fn now() -> DateTime {
    use chrono::{Datelike as _, Timelike as _};
    let t = chrono::Utc::now();
    let small = |v: u32| v.min(255) as u8;
    DateTime::new(t.year().clamp(1, 9999) as u16)
        .month(small(t.month()))
        .day(small(t.day()))
        .hour(small(t.hour()))
        .minute(small(t.minute()))
        .second(small(t.second()))
        .utc_offset_hour(0)
        .utc_offset_minute(0)
}

/// A sheet for every ink that prints something, in shades of grey, as a press makes its plates from.
fn separated(doc: &Publication, opts: &PdfOptions) -> Result<Vec<u8>, WriteError> {
    let mut whole = opts.clone();
    (whole.settings.separations, whole.archive) = (false, false);
    if whole.settings.inks == InkMode::Rgb {
        whole.settings.inks = InkMode::Process;
    }
    let pdf = composite(doc, &whole)?;
    let plan = sheets::plan(doc, &opts.settings, &sheets::jobs(doc, opts.pages.as_deref(), opts.merge));
    write::guard(|| {
        let settings = backend::SerializeSettings {
            compress_content_streams: true,
            configuration: write::configuration(PdfVersion::Pdf17, None)?,
            ..Default::default()
        };
        let mut writer = Writer::new(settings, metadata(doc));
        let mut outline = Outline::new();
        let (mut ink, mut made) = (Ink::new(&PrintSettings::default(), false), 0);
        for (n, sheet) in plan.iter().enumerate() {
            let Some(size) = Size::from_wh(sheet.size[0], sheet.size[1]) else { continue };
            let plates = press::plates(&pdf, n).map_err(WriteError::BackendPanic)?;
            // A sheet with nothing on it is written once, as black.
            let blank = plates.iter().all(press::Plate::is_blank);
            for plate in plates {
                if plate.is_blank() && !(blank && plate.ink == "Black") {
                    continue;
                }
                let name = format!("Sheet {}, {}", n + 1, plate.ink);
                let mut page = writer.document_mut().start_page_with(PageSettings::new(size));
                let mut surface = page.surface();
                let k = 72.0 / plate.dpi;
                for (top, strip) in plate.strips {
                    let Some(s) = Size::from_wh(strip.width() as f32 * k, strip.height() as f32 * k) else { continue };
                    surface.push_transform(&Transform::from_translate(0.0, top as f32 * k));
                    if let Ok(img) = Image::from_custom(Grey(std::sync::Arc::new(strip)), false) {
                        surface.draw_image(img, s);
                    }
                    surface.pop();
                }
                if opts.settings.crop_marks {
                    let st = crate::layout::CharStyle { size: 6.0, ..Default::default() };
                    let (run, _) = crate::layout::simple_run(&name, &st, 4.0, sheet.size[1] - 4.0);
                    ink.glyphs(&mut surface, &run)?;
                }
                surface.finish();
                page.finish();
                outline.push_child(OutlineNode::new(name, XyzDestination::new(made, Point::from_xy(0.0, 0.0))));
                made += 1;
            }
        }
        writer.document_mut().set_outline(outline);
        writer.finish()
    })
}

#[derive(Clone)]
struct Grey(std::sync::Arc<image::GrayImage>);

impl std::hash::Hash for Grey {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (self.0.dimensions(), self.0.as_raw()).hash(h);
    }
}

impl CustomImage for Grey {
    fn color_channel(&self) -> &[u8] {
        self.0.as_raw()
    }
    fn alpha_channel(&self) -> Option<&[u8]> {
        None
    }
    fn bits_per_component(&self) -> BitsPerComponent {
        BitsPerComponent::Eight
    }
    fn size(&self) -> (u32, u32) {
        self.0.dimensions()
    }
    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }
    fn color_space(&self) -> ImageColorspace {
        ImageColorspace::Luma
    }
}

fn composite(doc: &Publication, opts: &PdfOptions) -> Result<Vec<u8>, WriteError> {
    write::guard(|| {
        let jobs = sheets::jobs(doc, opts.pages.as_deref(), opts.merge);
        let plan = sheets::plan(doc, &opts.settings, &jobs);
        let some = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
        let press = opts.settings.inks != InkMode::Rgb;
        let profile = if press { Some(press::profile().ok_or(WriteError::InvalidProfile)?) } else { None };
        let mut metadata = metadata(doc);
        if opts.archive {
            metadata.title.get_or_insert_with(|| "Publication".into());
            metadata.created = Some(now());
        }
        let settings = backend::SerializeSettings {
            compress_content_streams: true,
            configuration: write::configuration(PdfVersion::Pdf17, opts.archive.then_some(Archival::A2_B))?,
            no_device_cs: opts.archive,
            group_color_space: if press { GroupColorSpace::Cmyk } else { GroupColorSpace::Rgb },
            cmyk_profile: profile.clone().filter(|_| opts.archive),
            output_intent: profile.filter(|_| !opts.archive).map(|profile| OutputIntent {
                profile,
                condition_identifier: press::CONDITION.into(),
                condition: Some("Offset on coated paper".into()),
                registry_name: Some("http://www.color.org".into()),
                info: None,
            }),
            ..Default::default()
        };
        let mut writer = Writer::new_with_language(settings, metadata, some(&doc.settings.language));
        let mut sheets = SheetRenderer::new(doc, opts.settings.clone(), opts.render.clone());
        let mut ink = Ink::new(&opts.settings, opts.archive);
        let targets = Targets::new(doc, &plan);
        for sheet in &plan {
            let scene = sheets.sheet(sheet);
            let Some(size) = Size::from_wh(sheet.size[0], sheet.size[1]) else { continue };
            let mut page_settings = PageSettings::new(size);
            if let Some([x, y, w, h]) = sheet.trim {
                let b = opts.settings.bleed.clamp(0.0, 72.0);
                page_settings = page_settings.with_trim_box(PdfRect::from_xywh(x, y, w, h)).with_bleed_box(PdfRect::from_xywh(
                    x - b,
                    y - b,
                    w + 2.0 * b,
                    h + 2.0 * b,
                ));
            }
            let mut page = writer.document_mut().start_page_with(page_settings);
            let mut surface = page.surface();
            ink.draw(&mut surface, &scene.nodes)?;
            surface.finish();
            let mut links = Vec::new();
            collect_links(&scene.nodes, Affine::IDENTITY, &mut links);
            for (rect, target) in links {
                let r = PdfRect::from_ltrb(rect.x0 as f32, rect.y0 as f32, rect.x1 as f32, rect.y1 as f32);
                if let (Some(r), Some(t)) = (r, targets.find(&target)) {
                    page.add_annotation(Annotation::new_link(LinkAnnotation::new(r, t), Some(target)));
                }
            }
            page.finish();
        }
        let mut outline = Outline::new();
        for (name, dest) in targets.bookmarks {
            outline.push_child(OutlineNode::new(name, dest));
        }
        writer.document_mut().set_outline(outline);
        writer.finish()
    })
}

/// Where links inside the publication lead.
struct Targets {
    pages: Vec<Option<(usize, Point)>>,
    bookmarks: Vec<(String, XyzDestination)>,
}

impl Targets {
    fn new(doc: &Publication, plan: &[sheets::Sheet]) -> Self {
        let find = |page: usize| {
            plan.iter().enumerate().find_map(|(i, s)| {
                let p = s.places.iter().find(|p| p.job.0 == page)?;
                Some((i, Point::from_xy(p.at[0].max(0.0), p.at[1].max(0.0))))
            })
        };
        let pages: Vec<_> = (0..doc.pages.len()).map(find).collect();
        let mut bookmarks = Vec::new();
        for (i, p) in doc.pages.iter().enumerate() {
            for o in &p.objects {
                if let (Some(name), Some((sheet, at))) = (&o.props.bookmark, pages[i]) {
                    let b = object_bounds(o);
                    let at = Point::from_xy(at.x + b[0].max(0.0), at.y + b[1].max(0.0));
                    bookmarks.push((name.clone(), XyzDestination::new(sheet, at)));
                }
            }
        }
        Self { pages, bookmarks }
    }

    fn find(&self, target: &str) -> Option<Target> {
        if let Some(n) = target.strip_prefix("page:") {
            let (sheet, at) = (*self.pages.get(n.trim().parse::<usize>().ok()?.checked_sub(1)?)?)?;
            return Some(Target::Destination(XyzDestination::new(sheet, at).into()));
        }
        if let Some(n) = target.strip_prefix("bookmark:") {
            let (_, dest) = self.bookmarks.iter().find(|b| b.0 == n)?;
            return Some(Target::Destination(dest.clone().into()));
        }
        craft_pdf::safe_url(target.trim()).then(|| Target::Action(Action::from(LinkAction::new(target.trim().to_owned()))))
    }
}

fn collect_links(nodes: &[Node], m: Affine, out: &mut Vec<(Rect, String)>) {
    for n in nodes {
        match n {
            Node::Link { rect, target } => out.push((m.transform_rect_bbox(*rect), target.clone())),
            Node::Group(g) if g.tint.is_none() => collect_links(&g.nodes, m * g.transform, out),
            _ => {}
        }
    }
}

fn matrix(m: Affine) -> Transform {
    let [a, b, c, d, e, f] = m.as_coeffs();
    Transform::from_row(a as f32, b as f32, c as f32, d as f32, e as f32, f as f32)
}

fn alpha(v: f32) -> NormalizedF32 {
    NormalizedF32::new(v.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE)
}

fn to_path(p: &BezPath) -> Option<Path> {
    let mut b = PathBuilder::new();
    for el in p.elements() {
        let f = |p: kurbo::Point| (p.x as f32, p.y as f32);
        match *el {
            PathEl::MoveTo(p) => b.move_to(f(p).0, f(p).1),
            PathEl::LineTo(p) => b.line_to(f(p).0, f(p).1),
            PathEl::QuadTo(a, p) => b.quad_to(f(a).0, f(a).1, f(p).0, f(p).1),
            PathEl::CurveTo(a, c, p) => b.cubic_to(f(a).0, f(a).1, f(c).0, f(c).1, f(p).0, f(p).1),
            PathEl::ClosePath => b.close(),
        }
    }
    b.finish()
}

/// Resources shared by the pages of one file.
struct Ink {
    press: Press,
    archive: bool,
    /// Drawing the printer's marks.
    marks: bool,
    fonts: HashMap<u32, Font>,
    images: HashMap<usize, (Picture, Image)>,
}

impl Ink {
    fn new(settings: &PrintSettings, archive: bool) -> Self {
        // Mixing inks takes a little program, which PDF/A does not allow.
        let inks = if archive && settings.inks.has_spots() { InkMode::Process } else { settings.inks };
        let press = Press::new(inks, &settings.spots);
        Self { press, archive, marks: false, fonts: HashMap::new(), images: HashMap::new() }
    }

    fn color(&self, c: Rgba) -> Color {
        if self.marks && !self.press.is_rgb() { self.press.registration() } else { self.press.color(c) }
    }

    fn stops(&self, list: &[GradientStop]) -> Vec<Stop> {
        let stop = |(s, color): (&GradientStop, Color)| Stop { offset: alpha(s.at), color, opacity: alpha(f32::from(s.color[3]) / 255.0) };
        list.iter().zip(self.press.stops(list)).map(stop).collect()
    }

    fn draw(&mut self, s: &mut Surface<'_>, nodes: &[Node]) -> Result<(), WriteError> {
        for n in nodes {
            match n {
                Node::Link { .. } => {}
                Node::Path { path, fill, even_odd, stroke } => {
                    let Some(p) = to_path(path) else { continue };
                    if let Some(f) = fill {
                        let rule = if *even_odd { FillRule::EvenOdd } else { FillRule::NonZero };
                        self.fill_path(s, &p, f, rule);
                    }
                    if let Some(st) = stroke {
                        self.stroke_path(s, &p, st);
                    }
                }
                Node::Glyphs(run) => self.glyphs(s, run)?,
                Node::Image { picture, rect } => self.picture(s, picture, *rect),
                Node::Group(g) => self.group(s, g)?,
            }
        }
        Ok(())
    }

    fn group(&mut self, s: &mut Surface<'_>, g: &Group) -> Result<(), WriteError> {
        if g.opacity <= 0.0 {
            return Ok(());
        }
        if g.tint.is_some() || g.blur > 0.0 {
            self.effect(s, g);
            return Ok(());
        }
        s.push_transform(&matrix(g.transform));
        let mut pushed = 1;
        if let Some(c) = &g.clip {
            let Some(p) = to_path(c) else {
                s.pop();
                return Ok(());
            };
            s.push_clip_path(&p, &FillRule::NonZero);
            pushed += 1;
        }
        if g.opacity < 1.0 {
            s.push_opacity(alpha(g.opacity));
            pushed += 1;
        }
        let was = self.marks;
        self.marks |= g.registration;
        let drawn = self.draw(s, &g.nodes);
        self.marks = was;
        for _ in 0..pushed {
            s.pop();
        }
        drawn
    }

    fn glyphs(&mut self, s: &mut Surface<'_>, run: &crate::layout::GlyphRun) -> Result<(), WriteError> {
        if run.glyphs.is_empty() || run.color[3] == 0 || run.size <= 0.0 {
            return Ok(());
        }
        let face = &run.face;
        let font = match self.fonts.get(&face.id()) {
            Some(f) => f.clone(),
            None => {
                let coords = (!face.coords.is_empty()).then_some(face.coords.as_slice());
                let f = write::font(face.data(), face.index(), coords)?;
                self.fonts.insert(face.id(), f.clone());
                f
            }
        };
        s.set_fill(Some(Fill { paint: self.color(run.color).into(), opacity: alpha(f32::from(run.color[3]) / 255.0), ..Default::default() }));
        s.set_stroke(None);
        // Positions are kept in the run's own frame, so a stretched run stretches only its letters.
        let (x0, y0) = (run.glyphs[0].x, run.glyphs[0].y);
        s.push_transform(&Transform::from_row(run.scale, 0.0, 0.0, 1.0, x0, y0));
        let mut pen = 0.0f32;
        let glyphs: Vec<KrillaGlyph> = run
            .glyphs
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let x = (g.x - x0) / run.scale;
                let next = run.glyphs.get(i + 1).map_or(x + g.advance / run.scale, |n| (n.x - x0) / run.scale);
                let advance = next - x;
                let offset = x - pen;
                pen += advance;
                KrillaGlyph::new(GlyphId::new(g.gid), advance / run.size, offset / run.size, -(g.y - y0) / run.size, 0.0, g.cluster.clone(), None)
            })
            .collect();
        s.draw_glyphs(Point::from_xy(0.0, 0.0), &glyphs, font, &run.text, run.size, false);
        s.pop();
        Ok(())
    }

    fn picture(&mut self, s: &mut Surface<'_>, p: &Picture, r: Rect) {
        let Some(size) = Size::from_wh(r.width() as f32, r.height() as f32) else { return };
        let key = std::sync::Arc::as_ptr(&p.pixels) as usize;
        let (_, image) = self.images.entry(key).or_insert_with(|| {
            if let Some(i) = Some(&self.press).filter(|p| !p.is_rgb()).and_then(|press| press.picture(&p.pixels)) {
                return (p.clone(), i);
            }
            // A JPEG goes in as it is, so it loses nothing and stays small.
            let whole = p.source.as_ref().filter(|b| b.starts_with(&[0xff, 0xd8]));
            let image = whole
                .and_then(|b| Image::from_jpeg(b.to_vec().into(), !self.archive).ok())
                .filter(|i| i.size() == p.pixels.dimensions())
                .unwrap_or_else(|| Image::from_rgba8(p.pixels.as_raw().clone(), p.pixels.width(), p.pixels.height()));
            (p.clone(), image)
        });
        let image = image.clone();
        s.push_transform(&Transform::from_translate(r.x0 as f32, r.y0 as f32));
        s.draw_image(image, size);
        s.pop();
    }
}

impl Ink {
    /// A shadow or glow, drawn as a picture.
    fn effect(&self, s: &mut Surface<'_>, g: &Group) {
        let pad = f64::from(g.blur) * 2.0 + 1.0;
        let Some(b) = raster::bounds(&g.nodes, g.transform) else { return };
        let b = b.inflate(pad, pad);
        let k = (EFFECT_DPI / 72.0).min(4000.0 / b.width().max(b.height()).max(1.0) as f32);
        let scene = Scene { size: [0.0; 2], nodes: vec![Node::Group(g.clone())] };
        let region = [b.x0 as f32, b.y0 as f32, b.width() as f32, b.height() as f32];
        let Some(map) = raster::render(&scene, &raster::Target { region, scale: k, paper: None, clip_to_page: false }) else { return };
        let img = raster::unpremultiply(&map);
        let Some(size) = Size::from_wh(region[2], region[3]) else { return };
        let (w, h) = img.dimensions();
        let ink = Some(&self.press).filter(|p| !p.is_rgb()).and_then(|p| p.picture(&img));
        s.push_transform(&Transform::from_translate(region[0], region[1]));
        s.draw_image(ink.unwrap_or_else(|| Image::from_rgba8(img.into_raw(), w, h)), size);
        s.pop();
    }

    fn fill_path(&self, s: &mut Surface<'_>, p: &Path, paint: &Paint, rule: FillRule) {
        let (paint, opacity) = match paint {
            Paint::Solid(c) => (self.color(*c).into(), f32::from(c[3]) / 255.0),
            Paint::Linear { from, to, stops: st } => (
                LinearGradient {
                    x1: from.0,
                    y1: from.1,
                    x2: to.0,
                    y2: to.1,
                    transform: Transform::identity(),
                    spread_method: SpreadMethod::Pad,
                    stops: self.stops(st),
                    anti_alias: true,
                }
                .into(),
                1.0,
            ),
            Paint::Radial { center, radius, stops: st } => (
                RadialGradient {
                    fx: 0.0,
                    fy: 0.0,
                    fr: 0.0,
                    cx: 0.0,
                    cy: 0.0,
                    cr: 1.0,
                    transform: Transform::from_row(radius.0, 0.0, 0.0, radius.1, center.0, center.1),
                    spread_method: SpreadMethod::Pad,
                    stops: self.stops(st),
                    anti_alias: true,
                }
                .into(),
                1.0,
            ),
            Paint::Pattern { kind, fore, back } => {
                if back[3] > 0 {
                    s.set_stroke(None);
                    s.set_fill(Some(Fill { paint: self.color(*back).into(), opacity: alpha(f32::from(back[3]) / 255.0), rule }));
                    s.draw_path(p);
                }
                let Some(lines) = to_path(&raster::pattern_paths(*kind)) else { return };
                let mut sb = s.stream_builder();
                {
                    let mut tile = sb.surface();
                    tile.set_fill(Some(Fill { paint: self.color(*fore).into(), ..Default::default() }));
                    tile.draw_path(&lines);
                    tile.finish();
                }
                let t = raster::PATTERN_TILE;
                let pattern = Pattern { stream: sb.finish(), transform: Transform::identity(), width: t, height: t };
                (pattern.into(), f32::from(fore[3]) / 255.0)
            }
        };
        if opacity <= 0.0 {
            return;
        }
        s.set_stroke(None);
        s.set_fill(Some(Fill { paint, opacity: alpha(opacity), rule }));
        s.draw_path(p);
    }

    fn stroke_path(&self, s: &mut Surface<'_>, p: &Path, st: &Stroke) {
        s.set_fill(None);
        s.set_stroke(Some(backend::paint::Stroke {
            paint: self.color(st.color).into(),
            width: st.width,
            miter_limit: 8.0,
            line_cap: if st.round { LineCap::Round } else { LineCap::Butt },
            line_join: if st.round { LineJoin::Round } else { LineJoin::Miter },
            opacity: alpha(f32::from(st.color[3]) / 255.0),
            dash: (!st.dash.is_empty()).then(|| StrokeDash { array: st.dash.clone(), offset: 0.0 }),
        }));
        s.draw_path(p);
    }
}

/// Pages of `doc` that `opts` writes, for progress and messages.
pub fn page_count(doc: &Publication, opts: &PdfOptions) -> usize {
    let jobs: Vec<PageJob> = sheets::jobs(doc, opts.pages.as_deref(), opts.merge);
    sheets::plan(doc, &opts.settings, &jobs).len()
}
