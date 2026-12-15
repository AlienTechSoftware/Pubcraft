//! Color emoji and non-CID glyph rendering in process/spot inks for PDF export.
//!
//! Krilla's built-in Type 3 font path hardcodes `rgb::Color` for `COLR`/`CPAL` palettes and
//! RGB PNG images for `CBDT`/`CBLC`/`sbix` strikes. When exporting a PDF with process or spot
//! inks, color glyphs must instead be emitted in the publication's ink color space while
//! preserving vector gradients, compositing, and alpha transparency.

use std::collections::HashMap;

use craft_pdf::write::backend::blend::BlendMode;
use craft_pdf::write::backend::color::Color;
use craft_pdf::write::backend::geom::{Size, Transform};
use craft_pdf::write::backend::image::Image;
use craft_pdf::write::backend::mask::{Mask, MaskType};
use craft_pdf::write::backend::num::NormalizedF32;
use craft_pdf::write::backend::paint::{Fill, FillRule, LinearGradient, RadialGradient, SpreadMethod, Stop, SweepGradient};
use craft_pdf::write::backend::surface::Surface;
use image::RgbaImage;
use kurbo::{Affine, BezPath};
use pubcraft_fonts::FontFace;
use pubcraft_fonts::skrifa::bitmap::{BitmapData, BitmapFormat, Origin};
use pubcraft_fonts::skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform as ColrTransform};
use pubcraft_fonts::skrifa::instance::{LocationRef, Size as SkrifaSize};
use pubcraft_fonts::skrifa::outline::{DrawSettings, OutlinePen};
use pubcraft_fonts::skrifa::raw::TableProvider as _;
use pubcraft_fonts::skrifa::raw::types::BoundingBox;
use pubcraft_fonts::skrifa::{FontRef, GlyphId, MetadataProvider as _};

use crate::layout::{Glyph, GlyphRun};
use crate::press::Press;
use crate::props::Rgba;

pub(super) fn can_be_cid_font(font: &FontRef<'_>) -> bool {
    font.glyf().is_ok() || font.cff().is_ok() || font.cff2().is_ok()
}

pub(super) fn needs_process_conversion(face: &FontFace, glyphs: &[Glyph]) -> bool {
    let Some(font) = face.skrifa() else { return false };
    let cid_ok = can_be_cid_font(&font);
    if !face.is_color() && cid_ok {
        return false;
    }
    glyphs.iter().any(|g| is_process_glyph(&font, cid_ok, g.gid))
}

pub(super) fn is_process_glyph(font: &FontRef<'_>, cid_ok: bool, gid: u32) -> bool {
    if !cid_ok {
        return true;
    }
    let gid = GlyphId::new(gid);
    has_colr(font, gid) || has_bitmap(font, gid) || has_svg(font, gid)
}

fn has_colr(font: &FontRef<'_>, gid: GlyphId) -> bool {
    font.color_glyphs().get(gid).is_some()
}

fn has_bitmap(font: &FontRef<'_>, gid: GlyphId) -> bool {
    font.bitmap_strikes().glyph_for_size(SkrifaSize::unscaled(), gid).is_some_and(|b| matches!(b.data, BitmapData::Png(_) | BitmapData::Bgra(_)))
}

fn has_svg(font: &FontRef<'_>, gid: GlyphId) -> bool {
    font.svg().ok().and_then(|t| t.glyph_data(gid)).is_some()
}

pub(super) fn draw_process_glyph(
    s: &mut Surface<'_>,
    press: &Press,
    bitmap_cache: &mut HashMap<(u32, u32), Option<Image>>,
    run: &GlyphRun,
    glyph: &Glyph,
) {
    let Some(font) = run.face.skrifa() else { return };
    let upem = run.face.upem as f32;
    if !upem.is_finite() || upem <= 0.0 {
        return;
    }
    let has_opacity = run.color[3] < 255;
    if has_opacity {
        s.push_opacity(super::alpha(f32::from(run.color[3]) / 255.0));
    }
    let unit_x = run.size * run.scale / upem;
    let unit_y = run.size / upem;
    s.push_transform(&Transform::from_row(unit_x, 0.0, 0.0, unit_y, glyph.x, glyph.y));

    let gid = GlyphId::new(glyph.gid);
    let location = run.face.location();
    let drawn = draw_colr_glyph(s, press, &font, location, gid, run.color)
        .or_else(|| draw_bitmap_glyph(s, press, bitmap_cache, run.face.id(), &font, gid, upem))
        .or_else(|| draw_outline_glyph(s, press, &font, location, gid, run.color));
    let _ = drawn;

    s.pop();
    if has_opacity {
        s.pop();
    }
}

fn draw_colr_glyph(
    s: &mut Surface<'_>,
    press: &Press,
    font: &FontRef<'_>,
    location: LocationRef<'_>,
    gid: GlyphId,
    context_color: Rgba,
) -> Option<()> {
    let colr_glyph = font.color_glyphs().get(gid)?;
    let mut builder = ColrBuilder::new(font, location, press, context_color);
    colr_glyph.paint(location, &mut builder).ok()?;
    let instructions = builder.finish()?;

    s.push_transform(&Transform::from_scale(1.0, -1.0));
    interpret(instructions, s);
    s.pop();
    Some(())
}

fn draw_bitmap_glyph(
    s: &mut Surface<'_>,
    press: &Press,
    cache: &mut HashMap<(u32, u32), Option<Image>>,
    face_id: u32,
    font: &FontRef<'_>,
    gid: GlyphId,
    upem: f32,
) -> Option<()> {
    let strikes = font.bitmap_strikes();
    let bitmap_glyph = strikes.glyph_for_size(SkrifaSize::unscaled(), gid)?;
    let key = (face_id, gid.to_u32());
    let image = cache
        .entry(key)
        .or_insert_with(|| decode_bitmap(&bitmap_glyph.data, bitmap_glyph.width, bitmap_glyph.height).and_then(|rgba| press.picture(&rgba)))
        .clone()?;

    let (w, h) = image.size();
    let size = Size::from_wh(w as f32, h as f32)?;
    let scale_x = if bitmap_glyph.ppem_x > 0.0 { upem / bitmap_glyph.ppem_x } else { 1.0 };
    let scale_y = if bitmap_glyph.ppem_y > 0.0 { upem / bitmap_glyph.ppem_y } else { 1.0 };

    let mut tf = Affine::translate((-f64::from(bitmap_glyph.bearing_x), f64::from(bitmap_glyph.bearing_y)))
        * Affine::scale_non_uniform(f64::from(scale_x), f64::from(scale_y))
        * Affine::translate((-f64::from(bitmap_glyph.inner_bearing_x), -f64::from(bitmap_glyph.inner_bearing_y)));
    if bitmap_glyph.placement_origin == Origin::BottomLeft {
        tf *= Affine::translate((0.0, -f64::from(h)));
    }
    if strikes.format() == Some(BitmapFormat::Sbix) {
        tf *= Affine::translate((0.0, 0.128 * f64::from(upem) / f64::from(scale_y)));
    }

    s.push_transform(&super::matrix(tf));
    s.draw_image(image, size);
    s.pop();
    Some(())
}

fn decode_bitmap(data: &BitmapData<'_>, width: u32, height: u32) -> Option<RgbaImage> {
    match data {
        BitmapData::Png(bytes) => image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok().map(|img| img.into_rgba8()),
        BitmapData::Bgra(bytes) => {
            let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
            let slice = bytes.get(..expected)?;
            let mut raw = Vec::with_capacity(expected);
            for [b, g, r, a] in slice.as_chunks::<4>().0.iter().copied() {
                if a == 0 {
                    raw.extend_from_slice(&[0, 0, 0, 0]);
                } else if a == 255 {
                    raw.extend_from_slice(&[r, g, b, 255]);
                } else {
                    let unpre = |c: u8| ((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8;
                    raw.extend_from_slice(&[unpre(r), unpre(g), unpre(b), a]);
                }
            }
            RgbaImage::from_raw(width, height, raw)
        }
        BitmapData::Mask(_) => None,
    }
}

fn draw_outline_glyph(s: &mut Surface<'_>, press: &Press, font: &FontRef<'_>, location: LocationRef<'_>, gid: GlyphId, color: Rgba) -> Option<()> {
    let outline_glyph = font.outline_glyphs().get(gid)?;
    let mut pen = BezOutlinePen::default();
    outline_glyph.draw(DrawSettings::unhinted(SkrifaSize::unscaled(), location), &mut pen).ok()?;
    let path = super::to_path(&pen.0)?;

    let old_fill = s.get_fill().cloned();
    let old_stroke = s.get_stroke().cloned();
    s.push_transform(&Transform::from_scale(1.0, -1.0));
    s.set_fill(Some(Fill { paint: press.color([color[0], color[1], color[2], 255]).into(), opacity: NormalizedF32::ONE, rule: FillRule::NonZero }));
    s.set_stroke(None);
    s.draw_path(&path);
    s.pop();
    s.set_fill(old_fill);
    s.set_stroke(old_stroke);
    Some(())
}

#[derive(Default)]
struct BezOutlinePen(BezPath);

impl OutlinePen for BezOutlinePen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to((f64::from(cx0), f64::from(cy0)), (f64::from(x), f64::from(y)));
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to((f64::from(cx0), f64::from(cy0)), (f64::from(cx1), f64::from(cy1)), (f64::from(x), f64::from(y)));
    }
    fn close(&mut self) {
        self.0.close_path();
    }
}

enum Instruction {
    Layer(CompositeMode, Vec<Instruction>),
    Composite { source: Vec<Instruction>, mode: CompositeMode, backdrop: Vec<Instruction> },
    Filled(Box<Fill>, Vec<BezPath>),
}

fn to_blend_mode(mode: CompositeMode) -> Option<BlendMode> {
    match mode {
        CompositeMode::SrcOver => Some(BlendMode::Normal),
        CompositeMode::Screen => Some(BlendMode::Screen),
        CompositeMode::Overlay => Some(BlendMode::Overlay),
        CompositeMode::Darken => Some(BlendMode::Darken),
        CompositeMode::Lighten => Some(BlendMode::Lighten),
        CompositeMode::ColorDodge => Some(BlendMode::ColorDodge),
        CompositeMode::ColorBurn => Some(BlendMode::ColorBurn),
        CompositeMode::HardLight => Some(BlendMode::HardLight),
        CompositeMode::SoftLight => Some(BlendMode::SoftLight),
        CompositeMode::Difference => Some(BlendMode::Difference),
        CompositeMode::Exclusion => Some(BlendMode::Exclusion),
        CompositeMode::Multiply => Some(BlendMode::Multiply),
        CompositeMode::HslHue => Some(BlendMode::Hue),
        CompositeMode::HslColor => Some(BlendMode::Color),
        CompositeMode::HslLuminosity => Some(BlendMode::Luminosity),
        CompositeMode::HslSaturation => Some(BlendMode::Saturation),
        _ => None,
    }
}

fn to_spread_method(extend: Extend) -> SpreadMethod {
    match extend {
        Extend::Pad | Extend::Unknown => SpreadMethod::Pad,
        Extend::Repeat => SpreadMethod::Repeat,
        Extend::Reflect => SpreadMethod::Reflect,
    }
}

fn interpret(instructions: Vec<Instruction>, s: &mut Surface<'_>) {
    for instruction in instructions {
        match instruction {
            Instruction::Layer(mode, inner) => {
                let blend = to_blend_mode(mode).unwrap_or(BlendMode::Normal);
                s.push_blend_mode(blend);
                s.push_isolated();
                interpret(inner, s);
                s.pop();
                s.pop();
            }
            Instruction::Composite { source, mode, backdrop } => interpret_composite(source, mode, backdrop, s),
            Instruction::Filled(fill, mut clips) => {
                let Some(filled_bez) = clips.pop() else { continue };
                let Some(filled_path) = super::to_path(&filled_bez) else { continue };
                let Some(clip_paths) = clips.iter().map(super::to_path).collect::<Option<Vec<_>>>() else {
                    continue;
                };

                let num_clips = clip_paths.len();
                for clip in &clip_paths {
                    s.push_clip_path(clip, &FillRule::NonZero);
                }

                let old_fill = s.get_fill().cloned();
                let old_stroke = s.get_stroke().cloned();
                s.set_fill(Some(*fill));
                s.set_stroke(None);
                s.draw_path(&filled_path);
                s.set_fill(old_fill);
                s.set_stroke(old_stroke);

                for _ in 0..num_clips {
                    s.pop();
                }
            }
        }
    }
}

fn interpret_composite(source: Vec<Instruction>, mode: CompositeMode, backdrop: Vec<Instruction>, s: &mut Surface<'_>) {
    match mode {
        CompositeMode::Clear => {}
        CompositeMode::Src => {
            s.push_isolated();
            interpret(source, s);
            s.pop();
        }
        CompositeMode::Dest => {
            s.push_isolated();
            interpret(backdrop, s);
            s.pop();
        }
        CompositeMode::SrcOver => {
            s.push_isolated();
            interpret(backdrop, s);
            interpret(source, s);
            s.pop();
        }
        CompositeMode::DestOver => {
            s.push_isolated();
            interpret(source, s);
            interpret(backdrop, s);
            s.pop();
        }
        CompositeMode::SrcIn => interpret_masked(source, backdrop, s),
        CompositeMode::DestIn => interpret_masked(backdrop, source, s),
        _ => match to_blend_mode(mode) {
            Some(blend) => {
                s.push_isolated();
                interpret(backdrop, s);
                s.push_blend_mode(blend);
                s.push_isolated();
                interpret(source, s);
                s.pop();
                s.pop();
                s.pop();
            }
            None => {
                s.push_isolated();
                interpret(backdrop, s);
                interpret(source, s);
                s.pop();
            }
        },
    }
}

fn interpret_masked(visible: Vec<Instruction>, mask: Vec<Instruction>, s: &mut Surface<'_>) {
    let mask_stream = {
        let mut builder = s.stream_builder();
        let mut mask_surface = builder.surface();
        interpret(mask, &mut mask_surface);
        mask_surface.finish();
        builder.finish()
    };
    s.push_mask(Mask::new(mask_stream, MaskType::Alpha));
    interpret(visible, s);
    s.pop();
}

struct ColrBuilder<'a> {
    font: &'a FontRef<'a>,
    location: LocationRef<'a>,
    press: &'a Press,
    context_color: Rgba,
    clips: Vec<Vec<BezPath>>,
    stack: Vec<Vec<Instruction>>,
    layers: Vec<CompositeMode>,
    transforms: Vec<Affine>,
    error: bool,
}

impl<'a> ColrBuilder<'a> {
    fn new(font: &'a FontRef<'a>, location: LocationRef<'a>, press: &'a Press, context_color: Rgba) -> Self {
        Self {
            font,
            location,
            press,
            context_color,
            clips: vec![Vec::new()],
            stack: vec![Vec::new()],
            layers: Vec::new(),
            transforms: vec![Affine::IDENTITY],
            error: false,
        }
    }

    fn finish(mut self) -> Option<Vec<Instruction>> {
        if self.error { None } else { self.stack.pop() }
    }

    fn palette_color(&self, palette_index: u16, alpha: f32) -> Option<(Color, NormalizedF32)> {
        if !alpha.is_finite() {
            return None;
        }
        if palette_index == u16::MAX {
            let c = self.press.color([self.context_color[0], self.context_color[1], self.context_color[2], 255]);
            return Some((c, super::alpha(alpha)));
        }
        let cpal = self.font.cpal().ok()?;
        let base = cpal.color_record_indices().first().map_or(0, |v| v.get() as usize);
        let records = cpal.color_records_array()?.ok()?;
        let rec = records.get(base.checked_add(usize::from(palette_index))?)?;
        let c = self.press.color([rec.red, rec.green, rec.blue, 255]);
        let opacity = super::alpha(alpha * (f32::from(rec.alpha) / 255.0));
        Some((c, opacity))
    }

    fn stops(&self, stops: &[ColorStop]) -> Option<Vec<Stop>> {
        if stops.is_empty() {
            return None;
        }
        let mut out = Vec::with_capacity(stops.len());
        for stop in stops {
            if !stop.offset.is_finite() {
                return None;
            }
            let (color, opacity) = self.palette_color(stop.palette_index, stop.alpha)?;
            out.push(Stop { offset: super::alpha(stop.offset), color, opacity });
        }
        Some(out)
    }
}

impl ColorPainter for ColrBuilder<'_> {
    fn push_transform(&mut self, transform: ColrTransform) {
        let Some(&last) = self.transforms.last() else {
            self.error = true;
            return;
        };
        let next = Affine::new([
            f64::from(transform.xx),
            f64::from(transform.yx),
            f64::from(transform.xy),
            f64::from(transform.yy),
            f64::from(transform.dx),
            f64::from(transform.dy),
        ]);
        self.transforms.push(last * next);
    }

    fn pop_transform(&mut self) {
        if self.transforms.pop().is_none() {
            self.error = true;
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        let Some(mut old) = self.clips.last().cloned() else {
            self.error = true;
            return;
        };
        let Some(&tf) = self.transforms.last() else {
            self.error = true;
            return;
        };
        let mut pen = BezOutlinePen::default();
        if let Some(glyph) = self.font.outline_glyphs().get(glyph_id) {
            if glyph.draw(DrawSettings::unhinted(SkrifaSize::unscaled(), self.location), &mut pen).is_err() {
                self.error = true;
                return;
            }
        } else {
            self.error = true;
            return;
        }
        old.push(tf * pen.0);
        self.clips.push(old);
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let Some(mut old) = self.clips.last().cloned() else {
            self.error = true;
            return;
        };
        let Some(&tf) = self.transforms.last() else {
            self.error = true;
            return;
        };
        let mut path = BezPath::new();
        path.move_to((f64::from(clip_box.x_min), f64::from(clip_box.y_min)));
        path.line_to((f64::from(clip_box.x_min), f64::from(clip_box.y_max)));
        path.line_to((f64::from(clip_box.x_max), f64::from(clip_box.y_max)));
        path.line_to((f64::from(clip_box.x_max), f64::from(clip_box.y_min)));
        path.close_path();
        old.push(tf * path);
        self.clips.push(old);
    }

    fn pop_clip(&mut self) {
        if self.clips.pop().is_none() {
            self.error = true;
        }
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let fill = match brush {
            Brush::Solid { palette_index, alpha } => {
                let Some((color, opacity)) = self.palette_color(palette_index, alpha) else {
                    self.error = true;
                    return;
                };
                Fill { paint: color.into(), opacity, rule: FillRule::NonZero }
            }
            Brush::LinearGradient { p0, p1, color_stops, extend } => {
                let Some(stops) = self.stops(color_stops) else {
                    self.error = true;
                    return;
                };
                let Some(&tf) = self.transforms.last() else {
                    self.error = true;
                    return;
                };
                Fill {
                    paint: LinearGradient {
                        x1: p0.x,
                        y1: p0.y,
                        x2: p1.x,
                        y2: p1.y,
                        transform: super::matrix(tf),
                        spread_method: to_spread_method(extend),
                        stops,
                        anti_alias: false,
                    }
                    .into(),
                    opacity: NormalizedF32::ONE,
                    rule: FillRule::NonZero,
                }
            }
            Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } => {
                let Some(stops) = self.stops(color_stops) else {
                    self.error = true;
                    return;
                };
                let Some(&tf) = self.transforms.last() else {
                    self.error = true;
                    return;
                };
                Fill {
                    paint: RadialGradient {
                        fx: c0.x,
                        fy: c0.y,
                        fr: r0,
                        cx: c1.x,
                        cy: c1.y,
                        cr: r1,
                        transform: super::matrix(tf),
                        spread_method: to_spread_method(extend),
                        stops,
                        anti_alias: false,
                    }
                    .into(),
                    opacity: NormalizedF32::ONE,
                    rule: FillRule::NonZero,
                }
            }
            Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } => {
                let Some(stops) = self.stops(color_stops) else {
                    self.error = true;
                    return;
                };
                let Some(&tf) = self.transforms.last() else {
                    self.error = true;
                    return;
                };
                let tf = tf * Affine::scale_non_uniform(1.0, -1.0);
                Fill {
                    paint: SweepGradient {
                        cx: c0.x,
                        cy: -c0.y,
                        start_angle,
                        end_angle,
                        transform: super::matrix(tf),
                        spread_method: to_spread_method(extend),
                        stops,
                        anti_alias: false,
                    }
                    .into(),
                    opacity: NormalizedF32::ONE,
                    rule: FillRule::NonZero,
                }
            }
        };

        let (Some(clips), Some(stack)) = (self.clips.last().cloned(), self.stack.last_mut()) else {
            self.error = true;
            return;
        };
        stack.push(Instruction::Filled(Box::new(fill), clips));
    }

    fn push_layer(&mut self, composite_mode: CompositeMode) {
        self.layers.push(composite_mode);
        self.stack.push(Vec::new());
    }

    fn pop_layer(&mut self) {
        let (Some(composite), Some(mut instructions)) = (self.layers.pop(), self.stack.pop()) else {
            self.error = true;
            return;
        };
        let Some(stack) = self.stack.last_mut() else {
            self.error = true;
            return;
        };
        if composite == CompositeMode::SrcOver
            && let Some(Instruction::Layer(_, _)) = instructions.last()
            && let Some(Instruction::Layer(mode, source)) = instructions.pop()
        {
            stack.push(Instruction::Composite { source, mode, backdrop: instructions });
            return;
        }
        stack.push(Instruction::Layer(composite, instructions));
    }
}
