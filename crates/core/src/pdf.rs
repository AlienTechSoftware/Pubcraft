//! PDF export: the pages' [`Scene`]s written with their fonts, vector shapes, pictures and links.

mod emoji;
mod tags;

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
use craft_pdf::write::backend::pdf::PdfDocument;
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
    pub lock: Lock,
}

/// Who may open the file, and what those may do who have no more than the password for that.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lock {
    /// To open it. Empty: anyone can.
    pub open: String,
    /// To change it and what may be done with it. Empty: nothing is kept from anyone who can open it.
    pub change: String,
    pub no_printing: bool,
    pub no_copying: bool,
}

impl Lock {
    pub fn is_open(&self) -> bool {
        self.open.is_empty() && self.change.is_empty()
    }

    /// The PDF, encrypted with AES-256.
    fn close(&self, pdf: Vec<u8>) -> Result<Vec<u8>, String> {
        use craft_pdf::cos::{Algorithm, Document, NewEncryption, SaveOptions, write_full};
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|e| format!("This computer gave no random numbers: {e}"))?;
        // ISO 32000, table 22: print, change, copy, annotate, fill in, for a screen reader, put together, print well.
        const ALL: i32 = 0b1111_0011_1100;
        let mut may = ALL;
        if !self.change.is_empty() {
            may &= !(1 << 3 | 1 << 5 | 1 << 10);
            if self.no_printing {
                may &= !(1 << 2 | 1 << 11);
            }
            if self.no_copying {
                may &= !(1 << 4);
            }
        }
        let owner = if self.change.is_empty() { &self.open } else { &self.change };
        let failed = |e: String| format!("The PDF could not be locked: {e}");
        let mut doc = Document::open(std::sync::Arc::new(pdf)).map_err(|e| failed(e.to_string()))?;
        doc.set_encryption(&NewEncryption {
            algorithm: Algorithm::Aes256,
            user_password: &self.open,
            owner_password: owner,
            permissions: may | !0xf3f,
            encrypt_metadata: true,
            seed,
        })
        .map_err(|e| failed(e.to_string()))?;
        write_full(&doc, &SaveOptions::default()).map_err(|e| failed(e.to_string()))
    }
}

/// The publication as its own pages, for reading on screen.
pub fn export(doc: &Publication) -> Result<Vec<u8>, WriteError> {
    let render = RenderOptions { record: doc.preview_record(), ..Default::default() };
    export_with(doc, &PdfOptions { render, ..Default::default() })
}

pub fn export_with(doc: &Publication, opts: &PdfOptions) -> Result<Vec<u8>, WriteError> {
    let pdf = if opts.settings.separations { separated(doc, opts) } else { composite(doc, opts) }?;
    if opts.lock.is_open() { Ok(pdf) } else { opts.lock.close(pdf).map_err(WriteError::BackendPanic) }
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
        // A press reads nothing.
        ink.tags = (!press).then(|| tags::Tags::new(doc));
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
            if let Some(t) = &mut ink.tags {
                t.end_page(&mut surface);
            }
            surface.finish();
            let mut links = Vec::new();
            collect_links(&scene.nodes, Affine::IDENTITY, &mut links);
            for (rect, target) in links {
                let r = PdfRect::from_ltrb(rect.x0 as f32, rect.y0 as f32, rect.x1 as f32, rect.y1 as f32);
                if let (Some(r), Some(t)) = (r, targets.find(&target)) {
                    let note = Annotation::new_link(LinkAnnotation::new(r, t), Some(target.clone()));
                    match &mut ink.tags {
                        Some(tags) => {
                            let id = page.add_tagged_annotation(note);
                            tags.link(&target, id);
                        }
                        None => page.add_annotation(note),
                    }
                }
            }
            if let Some(t) = &mut ink.tags {
                t.finish_page();
            }
            page.finish();
        }
        let mut outline = Outline::new();
        for (name, dest) in targets.bookmarks {
            outline.push_child(OutlineNode::new(name, dest));
        }
        writer.document_mut().set_outline(outline);
        if let Some(t) = ink.tags.take() {
            writer.document_mut().set_tag_tree(t.tree(some(&doc.settings.language)));
        }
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
            Node::Group(g) if !g.is_echo() => collect_links(&g.nodes, m * g.transform, out),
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
    emoji_bitmaps: HashMap<(u32, u32), Option<Image>>,
    tags: Option<tags::Tags>,
    drawings: HashMap<usize, Option<PdfDocument>>,
}

impl Ink {
    fn new(settings: &PrintSettings, archive: bool) -> Self {
        // Mixing inks takes a little program, which PDF/A does not allow.
        let inks = if archive && settings.inks.has_spots() { InkMode::Process } else { settings.inks };
        let press = Press::new(inks, &settings.spots);
        Self {
            press,
            archive,
            marks: false,
            fonts: HashMap::new(),
            images: HashMap::new(),
            emoji_bitmaps: HashMap::new(),
            tags: None,
            drawings: HashMap::new(),
        }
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
            if let Some(t) = self.tags.as_mut().filter(|_| !matches!(n, Node::Link { .. } | Node::Group(_))) {
                t.mark(s, if let Node::Glyphs(r) = n { r.link.as_deref() } else { None });
            }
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
        let was = self.tags.as_mut().map(|t| t.enter(s, g));
        let done = self.group_inside(s, g);
        if let (Some(t), Some(was)) = (&mut self.tags, was) {
            t.leave(s, was);
        }
        done
    }

    fn group_inside(&mut self, s: &mut Surface<'_>, g: &Group) -> Result<(), WriteError> {
        if g.is_effect() {
            if let Some(t) = &mut self.tags {
                t.mark(s, None);
            }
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
        if let Some(t) = &mut self.tags {
            t.pause(s);
        }
        for _ in 0..pushed {
            s.pop();
        }
        drawn
    }

    fn glyphs(&mut self, s: &mut Surface<'_>, run: &crate::layout::GlyphRun) -> Result<(), WriteError> {
        if run.glyphs.is_empty() || run.color[3] == 0 || run.size <= 0.0 || !run.scale.is_finite() || run.scale <= 0.0 {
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
        if !self.press.is_rgb() && emoji::needs_process_conversion(face, &run.glyphs) {
            let Some(skrifa_font) = face.skrifa() else {
                return self.draw_cid_glyphs(s, run, &run.glyphs, font);
            };
            let cid_ok = emoji::can_be_cid_font(&skrifa_font);
            let mut i = 0;
            while i < run.glyphs.len() {
                if emoji::is_process_glyph(&skrifa_font, cid_ok, run.glyphs[i].gid) {
                    emoji::draw_process_glyph(s, &self.press, &mut self.emoji_bitmaps, run, &run.glyphs[i]);
                    i += 1;
                } else {
                    let start = i;
                    while i < run.glyphs.len() && !emoji::is_process_glyph(&skrifa_font, cid_ok, run.glyphs[i].gid) {
                        i += 1;
                    }
                    self.draw_cid_glyphs(s, run, &run.glyphs[start..i], font.clone())?;
                }
            }
            return Ok(());
        }
        self.draw_cid_glyphs(s, run, &run.glyphs, font)
    }

    fn draw_cid_glyphs(
        &self,
        s: &mut Surface<'_>,
        run: &crate::layout::GlyphRun,
        slice: &[crate::layout::Glyph],
        font: Font,
    ) -> Result<(), WriteError> {
        if slice.is_empty() {
            return Ok(());
        }
        s.set_fill(Some(Fill { paint: self.color(run.color).into(), opacity: alpha(f32::from(run.color[3]) / 255.0), ..Default::default() }));
        s.set_stroke(None);
        // Positions are kept in the run's own frame, so a stretched run stretches only its letters.
        let (x0, y0) = (slice[0].x, slice[0].y);
        s.push_transform(&Transform::from_row(run.scale, 0.0, 0.0, 1.0, x0, y0));
        let mut pen = 0.0f32;
        let glyphs: Vec<KrillaGlyph> = slice
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let x = (g.x - x0) / run.scale;
                let next = slice.get(i + 1).map_or(x + g.advance / run.scale, |n| (n.x - x0) / run.scale);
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
        // A drawing goes in as it is. For a press its colours have to become inks first, and what is
        // kept for long must not depend on it.
        if self.press.is_rgb()
            && !self.archive
            && let Some(b) = p.source.as_ref().filter(|b| b.starts_with(b"%PDF"))
        {
            let doc = self.drawings.entry(key).or_insert_with(|| craft_pdf::open_slice(b, None).ok().map(|d| PdfDocument::new(d.into())));
            if let Some(doc) = doc {
                s.push_transform(&Transform::from_translate(r.x0 as f32, r.y0 as f32));
                s.draw_pdf_page(doc, size, 0);
                s.pop();
                return;
            }
        }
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
    /// A shadow, a glow or another effect, drawn as a picture.
    fn effect(&self, s: &mut Surface<'_>, g: &Group) {
        let pad = f64::from(g.blur) * 2.0 + f64::from(g.grow) + 1.0;
        let Some(b) = raster::bounds(&g.nodes, g.transform) else { return };
        let b = b.inflate(pad, pad);
        // What keeps its own colours shows its details.
        let dpi = if g.tint.is_some() { EFFECT_DPI } else { EFFECT_DPI * 1.5 };
        let k = (dpi / 72.0).min(4000.0 / b.width().max(b.height()).max(1.0) as f32);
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
                let Some(lines) = to_path(&crate::patterns::paths(*kind)) else { return };
                let mut sb = s.stream_builder();
                {
                    let mut tile = sb.surface();
                    tile.set_fill(Some(Fill { paint: self.color(*fore).into(), ..Default::default() }));
                    tile.draw_path(&lines);
                    tile.finish();
                }
                let t = crate::patterns::tile(*kind);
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
            line_cap: match st.cap {
                crate::props::LineCap::Flat => LineCap::Butt,
                crate::props::LineCap::Round => LineCap::Round,
                crate::props::LineCap::Square => LineCap::Square,
            },
            line_join: match st.join {
                crate::props::LineJoin::Miter => LineJoin::Miter,
                crate::props::LineJoin::Round => LineJoin::Round,
                crate::props::LineJoin::Bevel => LineJoin::Bevel,
            },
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
