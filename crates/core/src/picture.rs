//! Picture decoding and the Picture Tools adjustments.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use image::{ImageReader, Limits, RgbaImage};

use crate::props::{ImageBytes, PictureEdit, Recolor};
use crate::scene::Picture;

/// Largest side of a picture, in pixels.
pub const MAX_SIDE: u32 = 20_000;
/// Most memory one picture may take while it is decoded.
const MAX_BYTES: u64 = 1 << 30;
/// Pixels are kept decoded up to this much in total.
const CACHE_BYTES: usize = 384 << 20;

/// The kinds of picture that can be inserted, by file name.
pub const EXTENSIONS: [&str; 18] =
    ["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp", "emf", "wmf", "emz", "wmz", "eps", "epsf", "cgm", "pct", "pict", "dib"];

pub fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    if crate::drawing::is_drawing(bytes) {
        return crate::drawing::read(bytes)?.pixels().ok_or_else(|| "the drawing cannot be shown".to_owned());
    }
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_BYTES);
    reader.limits(limits);
    use image::ImageDecoder as _;
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let turn = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(turn);
    Ok(img.into_rgba8())
}

struct Cache {
    // The bytes are kept beside the pixels, so a key can't be reused while its entry lives.
    entries: HashMap<(usize, String), (ImageBytes, Arc<RgbaImage>, u64)>,
    clock: u64,
    used: usize,
}

impl Cache {
    fn get(&mut self, key: &(usize, String)) -> Option<Arc<RgbaImage>> {
        self.clock += 1;
        let clock = self.clock;
        self.entries.get_mut(key).map(|e| {
            e.2 = clock;
            e.1.clone()
        })
    }

    fn put(&mut self, key: (usize, String), bytes: &ImageBytes, pixels: Arc<RgbaImage>) {
        self.used += pixels.as_raw().len();
        self.clock += 1;
        if let Some(old) = self.entries.insert(key, (bytes.clone(), pixels, self.clock)) {
            self.used -= old.1.as_raw().len();
        }
        while self.used > CACHE_BYTES && self.entries.len() > 1 {
            let Some(k) = self.entries.iter().min_by_key(|e| e.1.2).map(|e| e.0.clone()) else { break };
            if let Some(old) = self.entries.remove(&k) {
                self.used -= old.1.as_raw().len();
            }
        }
    }
}

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache { entries: HashMap::new(), clock: 0, used: 0 }))
}

/// The picture as it is shown: decoded, cropped and adjusted.
pub fn load(bytes: &ImageBytes, edit: &PictureEdit) -> Option<Picture> {
    let plain = !is_adjusted(edit);
    let key = (bytes.key(), if plain { String::new() } else { adjustment_key(edit) });
    // Each call locks and lets go again, so decoding never holds the cache.
    let find = |key: &(usize, String)| cache().lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(key);
    let keep = |key, pixels| cache().lock().unwrap_or_else(std::sync::PoisonError::into_inner).put(key, bytes, pixels);
    if let Some(pixels) = find(&key) {
        return Some(Picture { pixels, source: (plain && shows_as_is(bytes)).then(|| bytes.clone()) });
    }
    let whole = (bytes.key(), String::new());
    let known = find(&whole);
    let base = match known {
        Some(p) => p,
        None => {
            let p = Arc::new(decode(bytes).ok()?);
            keep(whole, p.clone());
            p
        }
    };
    if plain {
        return Some(Picture { pixels: base, source: shows_as_is(bytes).then(|| bytes.clone()) });
    }
    let out = Arc::new(adjust(&base, edit));
    keep(key, out.clone());
    Some(Picture { pixels: out, source: None })
}

/// Is the file itself the picture shown? A drawing is not, nor is a photograph with a turn flag.
fn shows_as_is(bytes: &ImageBytes) -> bool {
    use image::ImageDecoder as _;
    if crate::drawing::is_drawing(bytes) {
        return false;
    }
    !ImageReader::new(std::io::Cursor::new(&**bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_decoder().ok())
        .and_then(|mut d| d.orientation().ok())
        .is_some_and(|o| o != image::metadata::Orientation::NoTransforms)
}

/// The picture as `edit` shows it, as a file of its own.
pub fn baked(bytes: &ImageBytes, edit: &PictureEdit) -> Option<ImageBytes> {
    if !is_adjusted(edit) {
        return Some(bytes.clone());
    }
    let mut out = std::io::Cursor::new(Vec::new());
    load(bytes, edit)?.pixels.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(ImageBytes::new(out.into_inner()))
}

pub fn is_adjusted(e: &PictureEdit) -> bool {
    e.crop != [0.0; 4] || e.brightness != 0.0 || e.contrast != 0.0 || e.recolor != Recolor::None || e.transparent.is_some()
}

fn adjustment_key(e: &PictureEdit) -> String {
    format!("{:?}|{}|{}|{:?}|{:?}", e.crop, e.brightness, e.contrast, e.recolor, e.transparent)
}

/// `crop` made safe: each side 0..1 and at least 1% left.
pub fn clean_crop(crop: [f32; 4]) -> [f32; 4] {
    let mut c = crop.map(|v| if v.is_finite() { v.clamp(0.0, 0.99) } else { 0.0 });
    for (a, b) in [(0, 2), (1, 3)] {
        if c[a] + c[b] > 0.99 {
            let k = 0.99 / (c[a] + c[b]);
            c[a] *= k;
            c[b] *= k;
        }
    }
    c
}

pub fn adjust(src: &RgbaImage, e: &PictureEdit) -> RgbaImage {
    let (w, h) = src.dimensions();
    let [l, t, r, b] = clean_crop(e.crop);
    let x0 = (l * w as f32).round() as u32;
    let y0 = (t * h as f32).round() as u32;
    let cw = ((1.0 - l - r) * w as f32).round().max(1.0) as u32;
    let ch = ((1.0 - t - b) * h as f32).round().max(1.0) as u32;
    let mut out = image::imageops::crop_imm(src, x0.min(w - 1), y0.min(h - 1), cw.min(w - x0.min(w - 1)), ch.min(h - y0.min(h - 1))).to_image();
    let bright = if e.brightness.is_finite() { e.brightness.clamp(-1.0, 1.0) } else { 0.0 };
    let contrast = if e.contrast.is_finite() { e.contrast.clamp(-1.0, 1.0) } else { 0.0 };
    let gain = if contrast >= 0.0 { 1.0 + contrast * 3.0 } else { 1.0 + contrast };
    let curve: Vec<u8> = (0..256)
        .map(|v| {
            let v = (v as f32 / 255.0 - 0.5) * gain + 0.5 + bright;
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        })
        .collect();
    for p in out.pixels_mut() {
        let [r, g, b, a] = p.0;
        if let Some(t) = e.transparent {
            let near = |x: u8, y: u8| x.abs_diff(y) <= 12;
            if near(r, t[0]) && near(g, t[1]) && near(b, t[2]) {
                p.0 = [r, g, b, 0];
                continue;
            }
        }
        let c = [curve[r as usize], curve[g as usize], curve[b as usize]];
        let grey = 0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2]);
        let mix = |dark: [f32; 3], light: [f32; 3]| -> [u8; 3] {
            let k = grey / 255.0;
            std::array::from_fn(|i| (dark[i] + (light[i] - dark[i]) * k).clamp(0.0, 255.0).round() as u8)
        };
        let c = match e.recolor {
            Recolor::None => c,
            Recolor::Grayscale => [grey.round() as u8; 3],
            Recolor::Sepia => mix([30.0, 16.0, 4.0], [255.0, 240.0, 206.0]),
            Recolor::Washout => c.map(|v| (f32::from(v) * 0.3 + 178.0).min(255.0) as u8),
            Recolor::BlackAndWhite => [if grey >= 128.0 { 255 } else { 0 }; 3],
            Recolor::Tint(t) => {
                mix([t[0], t[1], t[2]].map(|v| f32::from(v) * 0.25), [t[0], t[1], t[2]].map(|v| 255.0 - (255.0 - f32::from(v)) * 0.12))
            }
        };
        p.0 = [c[0], c[1], c[2], a];
    }
    out
}

/// Re-encode at the size it is shown for `dpi`, for Compress Pictures. `None` when it is already
/// small enough, or a drawing.
pub fn compress(bytes: &ImageBytes, shown_pt: [f32; 2], dpi: f32) -> Option<ImageBytes> {
    if crate::drawing::is_drawing(bytes) {
        return None;
    }
    let img = decode(bytes).ok()?;
    let want = [shown_pt[0] / 72.0 * dpi, shown_pt[1] / 72.0 * dpi];
    let k = (want[0] / img.width() as f32).max(want[1] / img.height() as f32);
    if !k.is_finite() || k >= 1.0 {
        return None;
    }
    let (w, h) = (((img.width() as f32 * k).ceil() as u32).max(1), ((img.height() as f32 * k).ceil() as u32).max(1));
    let small = image::imageops::resize(&img, w, h, image::imageops::FilterType::Lanczos3);
    let opaque = small.pixels().all(|p| p.0[3] == 255);
    let mut out = Vec::new();
    if opaque {
        let rgb = image::DynamicImage::ImageRgba8(small).into_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&rgb).ok()?;
    } else {
        small.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
    }
    (out.len() < bytes.len()).then(|| ImageBytes::new(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn png(img: &RgbaImage) -> ImageBytes {
        let mut v = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
        ImageBytes::new(v)
    }
    fn halves() -> RgbaImage {
        RgbaImage::from_fn(10, 4, |x, _| if x < 5 { Rgba([200, 10, 10, 255]) } else { Rgba([10, 10, 200, 255]) })
    }

    #[test]
    fn crop_and_recolour() {
        let e = PictureEdit { crop: [0.5, 0.0, 0.0, 0.5], recolor: Recolor::Grayscale, ..Default::default() };
        let out = adjust(&halves(), &e);
        assert_eq!(out.dimensions(), (5, 2));
        let p = out.get_pixel(0, 0).0;
        assert!(p[0] == p[1] && p[1] == p[2]);
    }

    #[test]
    fn brightness_contrast_and_transparent_colour() {
        let up = adjust(&halves(), &PictureEdit { brightness: 0.2, ..Default::default() });
        assert_eq!(up.get_pixel(0, 0).0, [251, 61, 61, 255]);
        let flat = adjust(&halves(), &PictureEdit { contrast: -1.0, ..Default::default() });
        assert_eq!(flat.get_pixel(0, 0).0[..3], [128; 3]);
        let hole = adjust(&halves(), &PictureEdit { transparent: Some([200, 10, 10]), ..Default::default() });
        assert_eq!((hole.get_pixel(0, 0).0[3], hole.get_pixel(9, 0).0[3]), (0, 255));
    }

    #[test]
    fn impossible_crops_leave_something() {
        for crop in [[0.9, 0.9, 0.9, 0.9], [f32::NAN, -4.0, 7.0, f32::INFINITY]] {
            let out = adjust(&halves(), &PictureEdit { crop, ..Default::default() });
            assert!(out.width() >= 1 && out.height() >= 1);
        }
    }

    #[test]
    fn unadjusted_pictures_keep_their_file() {
        let b = png(&halves());
        assert_eq!(load(&b, &PictureEdit::default()).unwrap().source, Some(b.clone()));
        let e = PictureEdit { brightness: 0.1, ..Default::default() };
        assert!(load(&b, &e).unwrap().source.is_none());
        assert!(load(&ImageBytes::new(b"not a picture".to_vec()), &e).is_none());
    }

    #[test]
    fn compressing_shrinks_to_the_printed_size() {
        let big = png(&RgbaImage::from_fn(600, 600, |x, y| Rgba([(x * 7 % 256) as u8, (y * 13 % 256) as u8, (x * y % 256) as u8, 255])));
        let small = compress(&big, [72.0, 72.0], 100.0).unwrap();
        assert_eq!(decode(&small).unwrap().dimensions(), (100, 100));
        assert!(compress(&big, [720.0, 720.0], 100.0).is_none(), "never enlarged");
    }
}
