//! How shapes look: colours, fills, lines, shadows, pictures, WordArt and outlines of their own.

use super::build::Build;
use super::escher::{Props, list};
use super::tagged::{u16_at, u32_at};
use crate::model::*;
use crate::outline::{FreePath, PathNode};

const EMU: f64 = 12_700.0;
/// Most points of one outline, and most figures.
const MAX_POINTS: usize = 20_000;
const MAX_FIGURES: usize = 500;

/// Property `id` as a length in points.
pub fn length(p: &Props<'_>, id: u16, usual: f64) -> f32 {
    p.int(id).map_or(usual, |v| f64::from(v) / EMU).clamp(0.0, 2000.0) as f32
}

impl Build<'_> {
    pub(super) fn color(&self, p: &Props<'_>, id: u16, opacity: u16) -> Option<Rgba> {
        let v = p.num(id)?;
        let mut c = self.colors.get(v)?;
        // Some are another colour of the same shape, made darker or lighter.
        if v >> 24 == 0x10 {
            let of = match v & 0xff {
                0xf1 | 0xf2 => 0x1c0,
                0xf5 => 0x183,
                _ => 0x181,
            };
            let base = p.num(of).filter(|b| b >> 24 != 0x10).and_then(|b| self.colors.get(b)).unwrap_or([128, 128, 128, 255]);
            let k = (v >> 16 & 0xff) as f32 / 255.0;
            c = base.map(|x| match v >> 8 & 0x0f {
                1 => (f32::from(x) * k) as u8,
                2 => (255.0 - (255.0 - f32::from(x)) * k) as u8,
                _ => x,
            });
        }
        c[3] = (p.fixed(opacity).unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(c)
    }

    pub(super) fn line(&self, p: &Props<'_>) -> Option<(Rgba, f32, DashKind)> {
        let color = self.color(p, 0x1c0, 0x1c1).filter(|_| p.on(0x1ff, 8).unwrap_or(true))?;
        let dash = match p.num(0x1ce).unwrap_or(0) {
            1 | 6 => DashKind::Dash,
            2 | 5 => DashKind::Dot,
            3 | 4 | 8 => DashKind::DashDot,
            7 => DashKind::LongDash,
            9 | 10 => DashKind::LongDashDot,
            _ => DashKind::Solid,
        };
        Some((color, length(p, 0x1cb, 0.75), dash))
    }

    pub(super) fn shadow(&self, p: &Props<'_>) -> Option<Shadow> {
        if p.on(0x23f, 2) != Some(true) {
            return None;
        }
        let side = |id| p.int(id).map_or(2.0, |v| (f64::from(v) / EMU).clamp(-500.0, 500.0) as f32);
        Some(Shadow { color: self.color(p, 0x201, 0x204).unwrap_or([128, 128, 128, 255]), dx: side(0x205), dy: side(0x206), blur: 0.0 })
    }

    /// The one colour nearest to a fill, and the fill itself when it is more than that.
    pub(super) fn fill(&self, p: &Props<'_>) -> (Rgba, Option<FillStyle>) {
        const NONE: Rgba = [0; 4];
        if p.on(0x1bf, 0x10) == Some(false) {
            return (NONE, None);
        }
        let fore = self.color(p, 0x181, 0x182);
        let back = self.color(p, 0x183, 0x184).unwrap_or([255; 4]);
        match p.num(0x180).unwrap_or(0) {
            0 => (fore.unwrap_or(NONE), None),
            1 => {
                let fore = fore.unwrap_or(NONE);
                let kind = pattern(&p.text(0x187).unwrap_or_default());
                (fore, Some(FillStyle::Pattern { kind, fore, back }))
            }
            kind @ (2 | 3) => match p.num(0x186).and_then(|n| self.drawings.picture(n)) {
                Some(image) => (fore.unwrap_or([255; 4]), Some(FillStyle::Picture { image, tile: kind == 2 })),
                None => (fore.unwrap_or(NONE), None),
            },
            kind => {
                let fore = fore.unwrap_or(NONE);
                (fore, Some(gradient(p, kind, &self.stops(p, fore, back))))
            }
        }
    }

    /// The colours of a gradient, from the first one to the second.
    fn stops(&self, p: &Props<'_>, fore: Rgba, back: Rgba) -> Vec<GradientStop> {
        let mut own = Vec::new();
        if let Some((8, l)) = p.bytes(0x197).and_then(list) {
            for s in l.take(64) {
                if let (Some(c), Some(at)) = (u32_at(s, 0).and_then(|c| self.colors.get(c)), u32_at(s, 4)) {
                    own.push(GradientStop { at: (at as f32 / 65_536.0).clamp(0.0, 1.0), color: c });
                }
            }
        }
        // Between two colours it mixes light, not numbers, which is brighter halfway.
        if p.num(0x19c).unwrap_or(3) & 1 == 1 && own.len() < 2 {
            let mix = |a: u8, b: u8, k: f32| {
                let light = |v: u8| (f32::from(v) / 255.0).powf(2.2);
                ((light(a) + (light(b) - light(a)) * k).powf(1.0 / 2.2) * 255.0).round() as u8
            };
            return [0.0, 0.25, 0.5, 0.75, 1.0]
                .map(|k| GradientStop {
                    at: k,
                    color: std::array::from_fn(|i| {
                        if i == 3 { (f32::from(fore[3]) * (1.0 - k) + f32::from(back[3]) * k) as u8 } else { mix(fore[i], back[i], k) }
                    }),
                })
                .to_vec();
        }
        if own.len() > 1 { own } else { vec![GradientStop { at: 0.0, color: fore }, GradientStop { at: 1.0, color: back }] }
    }

    pub(super) fn word_art(&self, p: &Props<'_>, warp: &str) -> WordArtData {
        let (fill, style) = self.fill(p);
        let (outline, outline_width) = self.line(p).map_or(([0; 4], 0.0), |l| (l.0, l.1));
        let on = |bit| p.on(0xff, bit).unwrap_or(false);
        WordArtData {
            text: p.text(0xc0).unwrap_or_default().replace("\r\n", "\n").replace('\r', "\n"),
            font_size: p.fixed(0xc3).unwrap_or(36.0).clamp(1.0, 1000.0),
            fill,
            outline,
            shadow_color: [0, 0, 0, 100],
            wave: false,
            style: WordArtStyle {
                warp: warp.to_owned(),
                font: p.text(0xc5),
                bold: on(0x20),
                italic: on(0x10),
                even_height: on(0x80),
                vertical: on(0x2000),
                fill: style,
                outline_width,
                ..WordArtStyle::default()
            },
        }
    }

    pub(super) fn picture(&self, p: &Props<'_>, props: &mut ObjectProps) -> Option<PictureData> {
        let image = self.drawings.picture(p.num(0x104)?)?;
        let cut = |id| p.fixed(id).unwrap_or(0.0);
        let contrast = p.fixed(0x108).unwrap_or(1.0).max(0.0);
        let edit = PictureEdit {
            crop: crate::picture::clean_crop([cut(0x102), cut(0x100), cut(0x103), cut(0x101)]),
            brightness: (p.int(0x109).unwrap_or(0) as f32 / 32_768.0).clamp(-1.0, 1.0),
            contrast: if contrast <= 1.0 { contrast - 1.0 } else { 1.0 - 1.0 / contrast },
            recolor: match (p.on(0x13f, 4), p.on(0x13f, 2)) {
                (Some(true), _) => Recolor::Grayscale,
                (_, Some(true)) => Recolor::BlackAndWhite,
                _ => Recolor::None,
            },
            transparent: p.num(0x107).and_then(|c| self.colors.get(c)).map(|[r, g, b, _]| [r, g, b]),
            ..PictureEdit::default()
        };
        let (border_color, border_width, dash) = self.line(p).unwrap_or(([0; 4], 0.0, DashKind::Solid));
        props.dash = dash;
        Some(PictureData { image_png: Some(image), edit, border_color, border_width, ..PictureData::empty() })
    }
}

pub fn arrow(v: Option<u32>) -> ArrowHead {
    match v {
        Some(1) => ArrowHead::Triangle,
        Some(2) => ArrowHead::Stealth,
        Some(3) => ArrowHead::Diamond,
        Some(4) => ArrowHead::Oval,
        Some(5) => ArrowHead::Open,
        _ => ArrowHead::None,
    }
}

/// The pattern nearest to one of Office's, by its name.
fn pattern(name: &str) -> PatternKind {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["horizontal", "brick"]) {
        PatternKind::Horizontal
    } else if has(&["vertical"]) {
        PatternKind::Vertical
    } else if has(&["upward", "wave", "zig"]) {
        PatternKind::DiagonalUp
    } else if has(&["downward"]) {
        PatternKind::DiagonalDown
    } else if has(&["trellis", "diamond", "weave", "plaid"]) {
        PatternKind::Trellis
    } else if has(&["grid"]) {
        PatternKind::Grid
    } else if has(&["checker", "sphere"]) {
        PatternKind::Checker
    } else {
        PatternKind::Dots
    }
}

/// A gradient of `stops`, which go from the first colour to the second.
fn gradient(p: &Props<'_>, kind: u32, stops: &[GradientStop]) -> FillStyle {
    let focus = p.int(0x18c).unwrap_or(0).clamp(-100, 100) as f32 / 100.0;
    let angle = p.fixed(0x18b).unwrap_or(0.0);
    let inward = matches!(kind, 5 | 6);
    // The second colour lies at the focus and the first at both ends, or the other way round when
    // the focus is below nothing. An angle below nothing turns that round once more.
    let peak = focus.abs();
    let swapped = (focus < 0.0) != (!inward && angle < 0.0);
    let turned = |from_end: bool| {
        let mut v: Vec<GradientStop> = stops.iter().map(|s| GradientStop { at: if from_end { 1.0 - s.at } else { s.at }, ..*s }).collect();
        v.sort_by(|a, b| a.at.total_cmp(&b.at));
        v
    };
    let mut all = Vec::with_capacity(stops.len() * 2);
    if peak > 0.001 {
        all.extend(turned(swapped).into_iter().map(|s| GradientStop { at: s.at * peak, ..s }));
    }
    if peak < 0.999 {
        all.extend(turned(!swapped).into_iter().map(|s| GradientStop { at: peak + s.at * (1.0 - peak), ..s }));
    }
    let to = |id| p.fixed(id).unwrap_or(0.0);
    let corner = |near: f32, far: f32| (near == far && (near == 0.0 || near == 1.0)).then_some(near == 1.0);
    let angle = match (inward, corner(to(0x18d), to(0x18f)), corner(to(0x18e), to(0x190))) {
        (false, ..) => (90.0 - angle).rem_euclid(360.0),
        // From a corner.
        (_, Some(right), Some(bottom)) => match (right, bottom) {
            (false, false) => 45.0,
            (true, false) => 135.0,
            (true, true) => 225.0,
            (false, true) => 315.0,
        },
        // From inside the shape.
        _ => return FillStyle::Radial { stops: all },
    };
    FillStyle::Linear { angle, stops: all }
}

/// An arc's line, and the slice it cuts from its ellipse, in shares of its box. Its handles are the
/// angles of its ends and the ellipse's middle.
pub fn arc(p: &Props<'_>) -> (FreePath, FreePath) {
    const R: f64 = 21_600.0;
    let side = |id, usual: f64| p.int(id).map_or(usual, f64::from);
    let (l, t) = (side(0x140, 0.0), side(0x141, 0.0));
    let (w, h) = ((side(0x142, R) - l).abs().max(1.0), (side(0x143, R) - t).abs().max(1.0));
    let middle = kurbo::Point::new(side(0x149, 0.0), side(0x14a, R));
    let angle = |id, usual: f32| f64::from(p.fixed(id).unwrap_or(usual));
    let (from, to) = (angle(0x147, -90.0), angle(0x148, 0.0));
    let sweep = match (to - from).rem_euclid(360.0) {
        s if s < 0.01 => 360.0,
        s => s,
    };
    let at = |p: kurbo::Point| [((p.x - l) / w) as f32, ((p.y - t) / h) as f32];
    let arc = kurbo::Arc::new(middle, (R, R), from.to_radians(), sweep.to_radians(), 0.0);
    let mut line = FreePath::default();
    for e in kurbo::Shape::path_elements(&arc, 10.0) {
        match e {
            kurbo::PathEl::MoveTo(p) => line.nodes.push(PathNode::corner(at(p))),
            kurbo::PathEl::CurveTo(a, b, p) => {
                if let Some(last) = line.nodes.last_mut() {
                    last.after = Some(at(a));
                }
                line.nodes.push(PathNode { at: at(p), before: Some(at(b)), after: None });
            }
            _ => {}
        }
    }
    let mut slice = line.clone();
    slice.nodes.push(PathNode::corner(at(middle)));
    slice.closed = true;
    (line, slice)
}

/// Add `now` to `out` if it is anything, and start anew.
fn finish(now: &mut FreePath, out: &mut Vec<FreePath>) {
    let mut done = std::mem::take(now);
    // The last point of a closed figure is its first one again.
    if done.closed
        && done.nodes.len() > 2
        && let (Some(a), Some(z)) = (done.nodes.first().copied(), done.nodes.last().copied())
        && (a.at[0] - z.at[0]).abs() < 1e-4
        && (a.at[1] - z.at[1]).abs() < 1e-4
    {
        done.nodes.pop();
        done.nodes[0].before = z.before;
    }
    if done.nodes.len() > 1 && out.len() < MAX_FIGURES {
        out.push(done);
    }
}

/// The figures of an outline of the shape's own, in shares of its box.
pub fn paths(p: &Props<'_>) -> Vec<FreePath> {
    let side = |id, usual: i32| f64::from(p.int(id).unwrap_or(usual));
    let (l, t, r, b) = (side(0x140, 0), side(0x141, 0), side(0x142, 21_600), side(0x143, 21_600));
    let Some((size, points)) = p.bytes(0x145).and_then(list) else { return Vec::new() };
    let part = |v: i32, from: f64, to: f64| if (to - from).abs() < 1e-9 { 0.0 } else { ((f64::from(v) - from) / (to - from)) as f32 };
    let number = |b: &[u8], i: usize| match size {
        8 => u32_at(b, i * 4).map_or(0, u32::cast_signed),
        _ => u16_at(b, i * 2).map_or(0, |v| i32::from(v.cast_signed())),
    };
    let points: Vec<[f32; 2]> = points.take(MAX_POINTS).map(|d| [part(number(d, 0), l, r), part(number(d, 1), t, b)]).collect();
    let steps: Vec<u16> = match p.bytes(0x146).and_then(list) {
        Some((2, l)) => l.take(MAX_POINTS * 2).filter_map(|b| u16_at(b, 0)).collect(),
        // Straight from point to point.
        _ => vec![0x4000, points.len().saturating_sub(1).min(0x1fff) as u16, 0x6001, 0x8000],
    };
    let mut points = points.into_iter();
    let mut out: Vec<FreePath> = Vec::new();
    let mut now = FreePath::default();
    for step in steps {
        let count = usize::from(step & 0x1fff).max(1);
        match step >> 13 {
            0 => now.nodes.extend(points.by_ref().take(count).map(PathNode::corner)),
            1 => {
                for _ in 0..count {
                    let (Some(c), Some(d), Some(at)) = (points.next(), points.next(), points.next()) else { break };
                    if let Some(last) = now.nodes.last_mut() {
                        last.after = Some(c);
                    }
                    now.nodes.push(PathNode { at, before: Some(d), after: None });
                }
            }
            2 => {
                finish(&mut now, &mut out);
                now.nodes.extend(points.next().map(PathNode::corner));
            }
            3 => {
                now.closed = true;
                finish(&mut now, &mut out);
            }
            4 => finish(&mut now, &mut out),
            // Marks for editing, some of which have points of their own.
            _ => points = points.as_slice().get(usize::from(step & 0xff)..).unwrap_or_default().to_vec().into_iter(),
        }
    }
    finish(&mut now, &mut out);
    out
}
