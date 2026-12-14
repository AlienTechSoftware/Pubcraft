//! Colours as ink: process colours through the Coated FOGRA39 printing condition, spot inks, and a
//! sheet for every ink.

use std::hash::{Hash, Hasher};
use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

use craft_cms::{Builtin, Intent, Transform, TransformOptions, builtin, cached};
use craft_pdf::write::backend::color::device_n::{self, Colorant, DeviceNSpace, Process};
use craft_pdf::write::backend::color::separation::{self, SeparationColorant, SeparationSpace};
use craft_pdf::write::backend::color::{Color, RegularColor, cmyk, rgb};
use craft_pdf::write::backend::icc::ICCProfile;
use craft_pdf::write::backend::image::{BitsPerComponent, CustomImage, Image, ImageColorspace};
use craft_prepress::{Options, plates_in_bands};

use crate::model::{InkMode, SpotInk};
use crate::props::{GradientStop, Rgba};

/// The printing condition the process colours are made for.
pub const CONDITION: &str = "FOGRA39";
/// Resolution of the sheets for single inks.
const PLATE_DPI: f32 = 300.0;
/// How near a colour has to be to a tint of an ink to be printed with it alone.
const SAME: f32 = 0.02;
/// Most spot inks of one publication.
pub const MAX_SPOTS: usize = 12;

/// Process ink for sRGB samples.
fn convert(rgb: &[u8]) -> Vec<u8> {
    static TO_INK: OnceLock<Option<Arc<Transform>>> = OnceLock::new();
    let t = TO_INK.get_or_init(|| {
        let how = TransformOptions { intent: Intent::RelativeColorimetric, bpc: true, precise_float: false };
        cached(builtin::srgb(), Builtin::CoatedFogra39.profile(), how).ok()
    });
    let mut out = vec![0; rgb.len() / 3 * 4];
    let done = t.as_ref().is_some_and(|t| t.convert_u8(rgb, 3, &mut out, 4, false).is_ok());
    if !done {
        for (c, o) in rgb.as_chunks::<3>().0.iter().zip(out.as_chunks_mut::<4>().0) {
            let k = 255 - c[0].max(c[1]).max(c[2]);
            *o = [255 - c[0] - k, 255 - c[1] - k, 255 - c[2] - k, k];
        }
    }
    out
}

/// A colour as cyan, magenta, yellow and black. Greys are black ink alone: small black text
/// printed with four inks comes out blurred.
pub fn to_cmyk([r, g, b, _]: Rgba) -> [u8; 4] {
    if r == g && g == b {
        return [0, 0, 0, 255 - r];
    }
    let v = convert(&[r, g, b]);
    [v[0], v[1], v[2], v[3]]
}

pub fn profile() -> Option<ICCProfile<4>> {
    ICCProfile::new(&Builtin::CoatedFogra39.profile().to_bytes())
}

/// Turns the colours of a page into those of a PDF.
pub struct Press {
    mode: InkMode,
    spots: Vec<SpotInk>,
    /// Black and all spots, for what is printed without process colours.
    space: Option<DeviceNSpace>,
}

impl Press {
    pub fn new(mode: InkMode, spots: &[SpotInk]) -> Self {
        let mut list: Vec<SpotInk> = Vec::new();
        for s in spots.iter().filter(|_| mode.has_spots()) {
            let name = s.name.trim();
            let taken = ["cyan", "magenta", "yellow", "black", "all", "none"].contains(&name.to_lowercase().as_str());
            if !name.is_empty() && !taken && !list.iter().any(|l| l.name == name) && list.len() < MAX_SPOTS {
                list.push(SpotInk { name: name.to_owned(), color: s.color });
            }
        }
        let colorants = std::iter::once(Colorant::Process(Process::Black))
            .chain(list.iter().map(|s| Colorant::Spot { name: s.name.clone(), alternate: process(s.color) }));
        let space = if mode == InkMode::Spot { DeviceNSpace::new(colorants) } else { None };
        Self { mode, spots: list, space }
    }

    pub fn is_rgb(&self) -> bool {
        self.mode == InkMode::Rgb
    }

    /// The spot a colour is a tint of, and how strong.
    fn tint(&self, c: Rgba) -> Option<(usize, f32)> {
        self.spots.iter().enumerate().find_map(|(i, s)| {
            let (t, k, off) = mix(c, s.color);
            (t > 0.0 && k < SAME && off < SAME).then_some((i, t))
        })
    }

    /// Black and one spot for a colour: the spot nearest to it.
    fn inks(&self, c: Rgba) -> Vec<u8> {
        let mut out = vec![0; self.spots.len() + 1];
        let neutral = c[0].abs_diff(c[1]).max(c[1].abs_diff(c[2])) < 3;
        let best = self.spots.iter().enumerate().map(|(i, s)| (i, mix(c, s.color))).min_by(|a, b| a.1.2.total_cmp(&b.1.2));
        match best.filter(|b| b.1.2 < SAME || !neutral) {
            Some((i, (t, k, _))) if t > 0.0 => {
                (out[0], out[i + 1]) = (byte(k), byte(t));
            }
            _ => out[0] = 255 - luma(c),
        }
        out
    }

    fn device_n(&self, c: Rgba) -> Option<Color> {
        Some(device_n::Color::new(self.inks(c), self.space.clone()?)?.into())
    }

    fn separation(&self, i: usize, tint: f32) -> Color {
        let s = &self.spots[i];
        let space = SeparationSpace::new(SeparationColorant::Custom(s.name.clone()), RegularColor::Cmyk(process(s.color)));
        separation::Color::new(byte(tint), space).into()
    }

    pub fn color(&self, c: Rgba) -> Color {
        match self.mode {
            InkMode::Rgb => return rgb::Color::new(c[0], c[1], c[2]).into(),
            InkMode::ProcessAndSpot => {
                if let Some((i, t)) = self.tint(c) {
                    return self.separation(i, t);
                }
            }
            InkMode::Spot => {
                let v = self.inks(c);
                // One ink alone is written as that ink.
                let used: Vec<usize> = (1..v.len()).filter(|i| v[*i] > 0).collect();
                match used[..] {
                    [] => return RegularColor::Cmyk(cmyk::Color::new(0, 0, 0, v[0])).into(),
                    [i] if v[0] == 0 => return self.separation(i - 1, f32::from(v[i]) / 255.0),
                    _ => {}
                }
                if let Some(c) = self.device_n(c) {
                    return c;
                }
            }
            InkMode::Process => {}
        }
        RegularColor::Cmyk(process(c)).into()
    }

    /// The colours of a gradient, which have to be made of the same inks.
    pub fn stops(&self, list: &[GradientStop]) -> Vec<Color> {
        match self.mode {
            InkMode::Spot => {
                let all: Option<Vec<Color>> = list.iter().map(|s| self.device_n(s.color)).collect();
                if let Some(all) = all {
                    return all;
                }
            }
            InkMode::ProcessAndSpot => {
                let white = |c: Rgba| c[..3] == [255; 3];
                let tints: Vec<_> = list.iter().map(|s| self.tint(s.color)).collect();
                let ink = tints.iter().flatten().map(|t| t.0).next();
                if let Some(i) = ink
                    && tints.iter().zip(list).all(|(t, s)| t.map_or(white(s.color), |t| t.0 == i))
                {
                    return tints.iter().map(|t| self.separation(i, t.map_or(0.0, |t| t.1))).collect();
                }
            }
            InkMode::Rgb => return list.iter().map(|s| self.color(s.color)).collect(),
            InkMode::Process => {}
        }
        list.iter().map(|s| RegularColor::Cmyk(process(s.color)).into()).collect()
    }

    /// The ink of marks that belong on every plate.
    pub fn registration(&self) -> Color {
        let all = cmyk::Color::new(255, 255, 255, 255);
        separation::Color::new(255, SeparationSpace::new(SeparationColorant::AllColorants, RegularColor::Cmyk(all))).into()
    }

    /// A picture in ink.
    pub fn picture(&self, p: &image::RgbaImage) -> Option<Image> {
        let seen = p.as_raw().as_chunks::<4>().0;
        let inks = match &self.space {
            Some(_) => {
                let mut last: Option<(Rgba, Vec<u8>)> = None;
                let mut out = Vec::with_capacity(seen.len() * (self.spots.len() + 1));
                for c in seen {
                    if last.as_ref().is_none_or(|l| l.0 != *c) {
                        last = Some((*c, self.inks(*c)));
                    }
                    out.extend(last.iter().flat_map(|l| &l.1));
                }
                out
            }
            None if seen.iter().all(|c| c[0] == c[1] && c[1] == c[2]) => seen.iter().flat_map(|c| [0, 0, 0, 255 - c[0]]).collect(),
            None => convert(&seen.iter().flat_map(|c| [c[0], c[1], c[2]]).collect::<Vec<u8>>()),
        };
        let alpha = seen.iter().any(|c| c[3] < 255).then(|| seen.iter().map(|c| c[3]).collect());
        Image::from_custom(InkPicture { size: p.dimensions(), inks: inks.into(), alpha, space: self.space.clone() }, false).ok()
    }
}

/// How much of an ink of colour `s`, and how much black on it, makes `c`, and how far off that is.
fn mix(c: Rgba, s: Rgba) -> (f32, f32, f32) {
    let dark = |v: u8| 1.0 - f32::from(v) / 255.0;
    let (c, s) = ([dark(c[0]), dark(c[1]), dark(c[2])], [dark(s[0]), dark(s[1]), dark(s[2])]);
    let full: f32 = s.iter().map(|v| v * v).sum();
    if full < 1e-4 {
        return (0.0, 0.0, 1.0);
    }
    let error = |t: f32, k: f32| c.iter().zip(s).map(|(c, s)| (1.0 - (1.0 - t * s) * (1.0 - k) - c).abs()).fold(0.0, f32::max);
    // Without black first; with as much as the palest channel allows otherwise.
    let plain = (c.iter().zip(s).map(|(c, s)| c * s).sum::<f32>() / full).clamp(0.0, 1.0);
    if error(plain, 0.0) < SAME {
        return (plain, 0.0, error(plain, 0.0));
    }
    (0..=100)
        .map(|i| {
            let k = i as f32 / 100.0;
            let left = c.map(|c| if k >= 1.0 { 0.0 } else { (1.0 - (1.0 - c) / (1.0 - k)).max(0.0) });
            let t = (left.iter().zip(s).map(|(c, s)| c * s).sum::<f32>() / full).clamp(0.0, 1.0);
            (t, k, error(t, k))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .unwrap_or((plain, 0.0, error(plain, 0.0)))
}

fn luma(c: Rgba) -> u8 {
    (0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])).round() as u8
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn process(c: Rgba) -> cmyk::Color {
    let [c, m, y, k] = to_cmyk(c);
    cmyk::Color::new(c, m, y, k)
}

#[derive(Clone)]
struct InkPicture {
    size: (u32, u32),
    inks: Arc<[u8]>,
    alpha: Option<Arc<[u8]>>,
    space: Option<DeviceNSpace>,
}

impl Hash for InkPicture {
    fn hash<H: Hasher>(&self, h: &mut H) {
        (self.size, &self.inks, &self.alpha, &self.space).hash(h);
    }
}

impl CustomImage for InkPicture {
    fn color_channel(&self) -> &[u8] {
        &self.inks
    }
    fn alpha_channel(&self) -> Option<&[u8]> {
        self.alpha.as_deref()
    }
    fn bits_per_component(&self) -> BitsPerComponent {
        BitsPerComponent::Eight
    }
    fn size(&self) -> (u32, u32) {
        self.size
    }
    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }
    fn color_space(&self) -> ImageColorspace {
        if self.space.is_some() { ImageColorspace::DeviceN } else { ImageColorspace::Cmyk }
    }
    fn device_n_space(&self) -> Option<DeviceNSpace> {
        self.space.clone()
    }
}

/// One ink of one sheet, dark where it prints.
pub struct Plate {
    pub ink: String,
    /// Strips of the sheet from the top down: the first row of each, and its shades of grey.
    pub strips: Vec<(u32, image::GrayImage)>,
    pub dpi: f32,
}

/// The inks of page `page` of a PDF, without the ones that print nothing.
pub fn plates(pdf: &[u8], page: usize) -> Result<Vec<Plate>, String> {
    let mut out: Vec<Plate> = Vec::new();
    plates_in_bands(pdf, page, PLATE_DPI, &Options::default(), |band| {
        let p = band.plates;
        for (i, ((_, ink), plane)) in p.inks.iter().zip(p.planes).enumerate() {
            if out.len() <= i {
                out.push(Plate { ink: ink.name().to_owned(), strips: Vec::new(), dpi: p.dpi });
            }
            if let Some(img) = image::GrayImage::from_raw(p.width, p.height, plane.into_iter().map(|v| 255 - v).collect()) {
                out[i].strips.push((band.top, img));
            }
        }
        ControlFlow::Continue(())
    })
    .map_err(|e| format!("the inks could not be separated: {e}"))?;
    Ok(out)
}

impl Plate {
    /// Does it print anything?
    pub fn is_blank(&self) -> bool {
        self.strips.iter().all(|s| s.1.as_raw().iter().all(|v| *v > 250))
    }

    /// The share of the sheet it covers, from 0 to 1.
    pub fn coverage(&self) -> f32 {
        let (ink, all) = self.strips.iter().fold((0u64, 0u64), |(a, n), s| {
            let raw = s.1.as_raw();
            (a + raw.iter().map(|v| u64::from(255 - v)).sum::<u64>(), n + raw.len() as u64)
        });
        if all == 0 { 0.0 } else { (ink as f64 / all as f64 / 255.0) as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gold() -> SpotInk {
        SpotInk { name: "Gold".into(), color: [180, 140, 40, 255] }
    }

    #[test]
    fn greys_are_black_ink_alone_and_colours_are_not() {
        assert_eq!(to_cmyk([0, 0, 0, 255]), [0, 0, 0, 255]);
        assert_eq!(to_cmyk([255; 4]), [0; 4]);
        let [c, m, y, _] = to_cmyk([220, 30, 40, 255]);
        assert!(m > 200 && y > 150 && c < 60, "red is magenta and yellow: {c} {m} {y}");
    }

    #[test]
    fn tints_of_a_spot_use_it_and_other_colours_do_not() {
        let p = Press::new(InkMode::ProcessAndSpot, &[gold()]);
        assert_eq!(p.tint(gold().color).map(|t| (t.0, byte(t.1))), Some((0, 255)));
        let half = p.tint([218, 198, 148, 255]).expect("half of it");
        assert!((half.1 - 0.5).abs() < 0.02, "{half:?}");
        assert!(p.tint([0, 80, 200, 255]).is_none() && p.tint([0, 0, 0, 255]).is_none());
    }

    #[test]
    fn with_spots_alone_everything_is_black_and_spots() {
        let p = Press::new(InkMode::Spot, &[gold(), SpotInk { name: "Navy".into(), color: [10, 30, 110, 255] }]);
        assert_eq!(p.inks([0, 0, 0, 255]), [255, 0, 0]);
        assert_eq!(p.inks([128, 128, 128, 255]), [127, 0, 0]);
        assert_eq!(p.inks(gold().color), [0, 255, 0]);
        let blue = p.inks([40, 60, 160, 255]);
        assert!(blue[1] == 0 && blue[2] > 100, "blue goes to navy: {blue:?}");
        let brown = p.inks([90, 70, 20, 255]);
        assert!(brown[0] > 80 && brown[1] > 150, "a darker gold has black on it: {brown:?}");
    }

    #[test]
    fn bad_inks_are_left_out() {
        let ink = |n: &str| SpotInk { name: n.into(), color: [1, 2, 3, 255] };
        let p = Press::new(InkMode::Spot, &[ink(""), ink("Black"), ink(" A "), ink("A")]);
        assert_eq!(p.spots.len(), 1);
        assert_eq!(Press::new(InkMode::Process, &[ink("A")]).spots.len(), 0);
    }
}
