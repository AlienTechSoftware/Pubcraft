//! Pictures that are drawings: Windows metafiles (EMF, WMF and their packed forms), QuickDraw and
//! CGM pictures, and the preview in an EPS file. They become [`Node`]s, so they stay sharp in print.

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::{Arc, Mutex, OnceLock};

use craft_metafile::{Cap, ClipPath, HAlign, Item, Join, Text, Tile, VAlign, bez_path};
use image::RgbaImage;
use kurbo::{Affine, BezPath, Rect, Shape as _};

use crate::layout::{CharStyle, GlyphRun, resolve_face, simple_run};
use crate::props::{ImageBytes, LineCap, LineJoin, Rgba};
use crate::scene::{Group, Node, Paint, Picture, Scene, Stroke, rect_path};

/// Most a packed drawing may unpack to.
const MAX_UNPACKED: u64 = 256 << 20;
/// Longest side of a pattern fill drawn as a picture.
const MAX_TILED: f64 = 4096.0;
/// Drawings kept read.
const CACHED: usize = 32;

#[derive(Debug, Default)]
pub struct Drawing {
    /// Its natural size, in points.
    pub size: [f32; 2],
    /// In points, from its top left corner.
    pub nodes: Vec<Node>,
}

/// Are `bytes` a drawing rather than a picture made of pixels?
pub fn is_drawing(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1f, 0x8b])
        || craft_metafile::is_metafile(bytes)
        || craft_metafile::is_pict(bytes)
        || craft_metafile::is_cgm(bytes)
        || craft_eps::is_eps(bytes)
}

/// The drawing in `bytes`, read once.
pub fn load(bytes: &ImageBytes) -> Option<Arc<Drawing>> {
    if !is_drawing(bytes) {
        return None;
    }
    // The bytes are kept beside what was read from them, so a key can't be reused.
    type Cache = Mutex<HashMap<usize, (ImageBytes, Option<Arc<Drawing>>)>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let lock = || CACHE.get_or_init(Cache::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = lock().get(&bytes.key()) {
        return known.1.clone();
    }
    let new = read(bytes).ok().map(Arc::new);
    let mut cache = lock();
    if cache.len() >= CACHED {
        cache.clear();
    }
    cache.insert(bytes.key(), (bytes.clone(), new.clone()));
    new
}

pub fn read(bytes: &[u8]) -> Result<Drawing, String> {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(bytes).take(MAX_UNPACKED).read_to_end(&mut out).map_err(|e| e.to_string())?;
        if out.starts_with(&[0x1f, 0x8b]) {
            return Err("not a picture".to_owned());
        }
        return read(&out);
    }
    if craft_eps::is_eps(bytes) {
        return eps(bytes);
    }
    let pic = if craft_metafile::is_cgm(bytes) {
        craft_metafile::parse_cgm(bytes, 360.0).map_err(|e| format!("{e:?}"))?.picture
    } else {
        craft_metafile::parse(bytes).map_err(|e| e.to_string())?
    };
    if !pic.has_size() || pic.items.is_empty() {
        return Err("the drawing is empty".to_owned());
    }
    Ok(Drawing { size: [pic.width, pic.height], nodes: nodes(&pic) })
}

/// What an EPS file draws, or the preview it carries when its program cannot be run.
fn eps(bytes: &[u8]) -> Result<Drawing, String> {
    let limits = craft_ps::read::Limits { fallback_font: Some(font_like), ..craft_ps::read::Limits::default() };
    if let Some(d) = craft_ps::read::eps_to_pdf(bytes, limits).ok().and_then(|made| of_pdf(made.pdf)) {
        return Ok(d);
    }
    let parts = craft_eps::sections(bytes).map_err(|e| e.to_string())?;
    let frame = craft_eps::Comments::read(parts.postscript).page_box().map(|[x0, y0, x1, y1]| [(x1 - x0) as f32, (y1 - y0) as f32]);
    let frame = frame.filter(|s| s.iter().all(|v| v.is_finite() && *v >= 1.0 && *v <= 20_000.0));
    if let Some(mut d) = parts.metafile.and_then(|m| read(m).ok()) {
        if let Some(to) = frame {
            let fit = Affine::scale_non_uniform(f64::from(to[0] / d.size[0]), f64::from(to[1] / d.size[1]));
            d = Drawing { size: to, nodes: vec![Node::Group(Group { transform: fit, ..Group::of(d.nodes) })] };
        }
        return Ok(d);
    }
    let pixels = match parts.tiff.map(crate::picture::decode) {
        Some(Ok(p)) => Some(p),
        _ => craft_eps::epsi(parts.postscript).and_then(|b| {
            let raw = b.gray.iter().flat_map(|g| [*g, *g, *g, 255]).collect();
            RgbaImage::from_raw(b.width, b.height, raw)
        }),
    };
    let pixels = pixels.ok_or("this EPS file could not be drawn and has no preview picture in it")?;
    let size = frame.unwrap_or([pixels.width() as f32, pixels.height() as f32]);
    let rect = Rect::new(0.0, 0.0, f64::from(size[0]), f64::from(size[1]));
    Ok(Drawing { size, nodes: vec![Node::Image { picture: Picture { pixels: Arc::new(pixels), source: None }, rect }] })
}

/// A font for an EPS file that uses `name` without bringing it.
fn font_like(name: &[u8]) -> Option<&'static [u8]> {
    /// Few are ever missing, and the files ask for them again and again.
    const KEPT: usize = 24;
    static FONTS: OnceLock<Mutex<HashMap<String, &'static [u8]>>> = OnceLock::new();
    let name = std::str::from_utf8(name).ok().filter(|n| n.len() < 100)?.to_owned();
    let mut fonts = FONTS.get_or_init(Mutex::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = fonts.get(&name) {
        return Some(known);
    }
    let (family, look) = name.split_once(['-', ',']).unwrap_or((&name, ""));
    let look = look.to_lowercase();
    let face = resolve_face(family, look.contains("bold") || look.contains("black"), look.contains("italic") || look.contains("oblique"));
    if fonts.len() >= KEPT || !face.coords.is_empty() || face.index() != 0 {
        return None;
    }
    let data: &'static [u8] = Box::leak(face.data().to_vec().into_boxed_slice());
    fonts.insert(name, data);
    Some(data)
}

/// The page of a PDF. It goes into other PDFs as it is, and is drawn as a fine picture elsewhere.
fn of_pdf(pdf: Vec<u8>) -> Option<Drawing> {
    use craft_pdf::raster;
    let data = ImageBytes::new(pdf);
    let doc = craft_pdf::open_slice(&data, None).ok()?;
    let page = doc.pages().first()?;
    let (w, h) = page.render_dimensions();
    if !(w >= 0.1 && h >= 0.1 && w <= 20_000.0 && h <= 20_000.0) {
        return None;
    }
    let k = (600.0 / 72.0_f32).min(3000.0 / w.max(h));
    let options = raster::Options { scale: [k, k], background: [0; 4], ..raster::Options::default() };
    let map = raster::render(page, &raster::RenderCache::new(), &craft_pdf::interpret::InterpreterSettings::default(), &options).ok()?;
    let mut pixels = RgbaImage::from_raw(map.width, map.height, map.bytes().to_vec())?;
    if pixels.pixels().all(|p| p.0[3] == 0) {
        return None;
    }
    for p in pixels.pixels_mut() {
        let a = u32::from(p.0[3]);
        if a > 0 && a < 255 {
            for c in &mut p.0[..3] {
                *c = (u32::from(*c) * 255 / a).min(255) as u8;
            }
        }
    }
    let rect = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    Some(Drawing { size: [w, h], nodes: vec![Node::Image { picture: Picture { pixels: Arc::new(pixels), source: Some(data) }, rect }] })
}

impl Drawing {
    /// Placed so that what `crop` leaves of it fills `rect`.
    pub fn place(&self, rect: Rect, crop: [f32; 4]) -> Node {
        let [l, t, r, b] = crate::picture::clean_crop(crop).map(f64::from);
        let (w, h) = (f64::from(self.size[0]), f64::from(self.size[1]));
        let (sx, sy) = (rect.width() / (w * (1.0 - l - r)), rect.height() / (h * (1.0 - t - b)));
        let transform = Affine::translate((rect.x0 - l * w * sx, rect.y0 - t * h * sy)) * Affine::scale_non_uniform(sx, sy);
        let inner = Node::Group(Group { transform, ..Group::of(self.nodes.clone()) });
        Node::Group(Group { clip: Some(rect.to_path(0.1)), ..Group::of(vec![inner]) })
    }

    /// As pixels, for thumbnails and the picture adjustments.
    pub fn pixels(&self) -> Option<RgbaImage> {
        let long = self.size[0].max(self.size[1]).max(0.01);
        let scale = (300.0 / 72.0_f32).clamp(1.0 / long, 3000.0 / long);
        let scene = Scene { size: self.size, nodes: self.nodes.clone() };
        crate::raster::to_image(&scene, scale * 72.0, None)
    }
}

/// What an item is clipped to.
type Clip<'a> = (Option<&'a Vec<[f32; 4]>>, &'a [Arc<ClipPath>]);

fn same_clip(a: &Clip<'_>, b: &Clip<'_>) -> bool {
    a.0 == b.0 && a.1.len() == b.1.len() && a.1.iter().zip(b.1).all(|(a, b)| Arc::ptr_eq(a, b))
}

fn nodes(pic: &craft_metafile::Picture) -> Vec<Node> {
    // A pen of no width draws the thinnest line there is.
    let hairline = (pic.width.hypot(pic.height) * 0.0006).max(0.01);
    let mut out = Vec::new();
    let mut run: Option<(Clip<'_>, Vec<Node>)> = None;
    for item in &pic.items {
        let (clip, made) = match item {
            Item::Path { segs, fill, stroke, line, even_odd, region, clips } => {
                let stroke = stroke.filter(|s| s.0[3] > 0).map(|(color, width)| Stroke {
                    color,
                    width: width.max(hairline),
                    dash: if line.dash.len() % 2 == 1 { line.dash.repeat(2) } else { line.dash.clone() },
                    cap: match line.cap {
                        Cap::Round => LineCap::Round,
                        Cap::Square => LineCap::Square,
                        Cap::Flat => LineCap::Flat,
                    },
                    join: match line.join {
                        Join::Round => LineJoin::Round,
                        Join::Bevel => LineJoin::Bevel,
                        Join::Miter => LineJoin::Miter,
                    },
                });
                let node = Node::Path { path: bez_path(segs), fill: fill.map(Paint::Solid), even_odd: *even_odd, stroke };
                ((region.as_ref(), &clips[..]), vec![node])
            }
            Item::Bitmap { transform, width, height, rgba, region, clips, .. } => {
                let Some(pixels) = RgbaImage::from_raw(*width, *height, rgba.clone()) else { continue };
                let image = Node::Image { picture: Picture { pixels: Arc::new(pixels), source: None }, rect: Rect::new(0.0, 0.0, 1.0, 1.0) };
                let node = Node::Group(Group { transform: Affine::new(*transform), ..Group::of(vec![image]) });
                ((region.as_ref(), &clips[..]), vec![node])
            }
            Item::Pattern { segs, tile, region, clips, .. } => ((region.as_ref(), &clips[..]), pattern(&bez_path(segs), tile)),
            Item::Text(t) => ((t.region.as_ref(), &t.clips[..]), text(t)),
        };
        match &mut run {
            Some((c, list)) if same_clip(c, &clip) => list.extend(made),
            _ => {
                if let Some((c, list)) = run.replace((clip, made)) {
                    out.push(clipped(&c, list));
                }
            }
        }
    }
    if let Some((c, list)) = run {
        out.push(clipped(&c, list));
    }
    out
}

fn clipped((region, clips): &Clip<'_>, nodes: Vec<Node>) -> Node {
    let mut g = Group::of(nodes);
    if let Some(rects) = region {
        let mut p = BezPath::new();
        for [x0, y0, x1, y1] in *rects {
            p.extend(rect_path(*x0, *y0, x1 - x0, y1 - y0));
        }
        g.clip = Some(p);
    }
    for c in clips.iter().rev() {
        g = Group { clip: Some(bez_path(&c.segs)), ..Group::of(vec![Node::Group(g)]) };
    }
    Node::Group(g)
}

/// `path` filled with a tile over and over, as one picture clipped to it.
fn pattern(path: &BezPath, tile: &Tile) -> Vec<Node> {
    let Some(small) = RgbaImage::from_raw(tile.width, tile.height, tile.rgba.clone()) else { return Vec::new() };
    let b = path.bounding_box();
    let (cw, ch) = (f64::from(tile.cell[0]).abs(), f64::from(tile.cell[1]).abs());
    let (ox, oy) = (f64::from(tile.origin[0]), f64::from(tile.origin[1]));
    if !(b.is_finite() && cw > 0.0 && ch > 0.0 && tile.width > 0 && tile.height > 0) {
        return Vec::new();
    }
    let (px, py) = (((b.x0 - ox) / cw).floor(), ((b.y0 - oy) / ch).floor());
    let (w, h) = (((b.x1 - ox) / cw).ceil() - px, ((b.y1 - oy) / ch).ceil() - py);
    if !(w >= 1.0 && h >= 1.0) {
        return Vec::new();
    }
    if w > MAX_TILED || h > MAX_TILED || px.abs() > 1e9 || py.abs() > 1e9 {
        // Too fine to see: its average colour.
        return vec![Node::Path { path: path.clone(), fill: Some(Paint::Solid(average(&small))), even_odd: false, stroke: None }];
    }
    let (tw, th) = (i64::from(tile.width), i64::from(tile.height));
    let pixels = RgbaImage::from_fn(w as u32, h as u32, |x, y| {
        let at = |v: u32, from: f64, n: i64| (i64::from(v) + from as i64).rem_euclid(n) as u32;
        *small.get_pixel(at(x, px, tw), at(y, py, th))
    });
    let (x, y) = (ox + px * cw, oy + py * ch);
    let image = Node::Image { picture: Picture { pixels: Arc::new(pixels), source: None }, rect: Rect::new(x, y, x + w * cw, y + h * ch) };
    vec![Node::Group(Group { clip: Some(path.clone()), ..Group::of(vec![image]) })]
}

fn average(img: &RgbaImage) -> Rgba {
    let n = (img.width() as usize * img.height() as usize).max(1);
    let mut sum = [0usize; 4];
    for p in img.pixels() {
        for (s, v) in sum.iter_mut().zip(p.0) {
            *s += usize::from(v);
        }
    }
    sum.map(|s| (s / n) as u8)
}

fn text(t: &Text) -> Vec<Node> {
    let bold = t.font.weight >= 600;
    let face = resolve_face(&t.font.family, bold, t.font.italic);
    let (up, down) = (face.ascent as f32 / face.upem as f32, -face.descent as f32 / face.upem as f32);
    let size = match t.font.height {
        h if h < 0.0 => -h,
        // The height of a character's cell.
        h if h > 0.0 => h / (up + down).max(0.1),
        _ => 12.0,
    };
    if !(size.is_finite() && size > 0.0) || t.text.is_empty() {
        return Vec::new();
    }
    let st = CharStyle { font: t.font.family.clone(), size, bold, italic: t.font.italic, color: t.color, ..CharStyle::default() };
    let mut runs: Vec<GlyphRun> = Vec::new();
    let mut pen = 0.0f32;
    // The file says how far apart characters are. Scripts that join them are set whole.
    let apart = t.dx.len() == t.text.chars().count() && t.text.chars().all(|c| u32::from(c) < 0x590) && t.dx.iter().all(|d| d.is_finite());
    if apart {
        for (c, dx) in t.text.chars().zip(&t.dx) {
            let (run, _) = simple_run(c.encode_utf8(&mut [0; 4]), &st, pen, 0.0);
            match runs.last_mut().filter(|r| r.face.id() == run.face.id()) {
                Some(last) => {
                    let from = last.text.len();
                    last.text.push_str(&run.text);
                    last.glyphs.extend(run.glyphs.into_iter().map(|mut g| {
                        g.cluster = from + g.cluster.start..from + g.cluster.end;
                        g
                    }));
                }
                None => runs.push(run),
            }
            pen += dx;
        }
    } else {
        let (run, w) = simple_run(&t.text, &st, 0.0, 0.0);
        pen = w;
        runs.push(run);
    }
    let x = match t.h_align {
        HAlign::Left => 0.0,
        HAlign::Center => -pen / 2.0,
        HAlign::Right => -pen,
    };
    let y = match t.v_align {
        VAlign::Top => up * size,
        VAlign::Baseline => 0.0,
        VAlign::Bottom => -down * size,
    };
    let mut list = Vec::new();
    if let Some(back) = t.background.filter(|b| b[3] > 0) {
        list.push(Node::fill_rect(0.0, -up * size, pen, (up + down) * size, back));
    }
    list.extend(runs.into_iter().map(Node::Glyphs));
    let thick = size * 0.06;
    for (on, at) in [(t.font.underline, size * 0.1), (t.font.strike, -size * 0.28)] {
        if on {
            list.push(Node::fill_rect(0.0, at, pen, thick, t.color));
        }
    }
    let placed = Node::Group(Group { transform: Affine::new(t.transform) * Affine::translate((f64::from(x), f64::from(y))), ..Group::of(list) });
    match t.clip {
        Some([x0, y0, x1, y1]) => vec![Node::Group(Group { clip: Some(rect_path(x0, y0, x1 - x0, y1 - y0)), ..Group::of(vec![placed]) })],
        None => vec![placed],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_metafile::write;

    fn emf() -> Vec<u8> {
        let ops = [
            write::Op::Fill { path: rect_path(0.0, 0.0, 100.0, 50.0), even_odd: false, rgb: [200, 30, 30] },
            write::Op::Fill { path: rect_path(50.0, 0.0, 50.0, 50.0), even_odd: false, rgb: [30, 30, 200] },
        ];
        write::emf(&ops, Rect::new(0.0, 0.0, 100.0, 50.0), "", "").unwrap()
    }

    #[test]
    fn metafiles_are_drawings_with_a_size() {
        let d = read(&emf()).unwrap();
        assert!((d.size[0] - 100.0).abs() < 0.5 && (d.size[1] - 50.0).abs() < 0.5, "{:?}", d.size);
        let img = d.pixels().unwrap();
        let at = |x: f32| img.get_pixel((img.width() as f32 * x) as u32, img.height() / 2).0;
        assert_eq!((at(0.25), at(0.75)), ([200, 30, 30, 255], [30, 30, 200, 255]));
    }

    #[test]
    fn packed_metafiles_open_and_bombs_do_not() {
        use std::io::Write as _;
        let pack = |b: &[u8]| {
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(b).unwrap();
            z.finish().unwrap()
        };
        assert!(read(&pack(&emf())).is_ok());
        assert!(read(&pack(&pack(&emf()))).is_err(), "only packed once");
        assert!(read(&pack(b"hello")).is_err());
    }

    #[test]
    fn an_eps_file_is_drawn_or_shows_its_preview() {
        let head = "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 10 10 210 110\n%%EndComments\n";
        let program = format!("{head}1 0 0 setrgbcolor 10 10 100 100 rectfill 0 0 1 setrgbcolor 110 10 100 100 rectfill showpage\n");
        let d = read(program.as_bytes()).unwrap();
        assert_eq!(d.size, [200.0, 100.0], "its bounding box is its size");
        let img = d.pixels().unwrap();
        let at = |x: f32| img.get_pixel((img.width() as f32 * x) as u32, img.height() / 2).0;
        assert_eq!((at(0.25), at(0.75)), ([255, 0, 0, 255], [0, 0, 255, 255]));

        // A program that draws nothing, or cannot be run.
        for ps in [format!("{head}showpage\n"), format!("{head}nonsense\n")] {
            let d = read(&craft_eps::wrap(ps.as_bytes(), None, Some(&emf())).unwrap()).unwrap();
            assert_eq!(d.size, [200.0, 100.0]);
            assert_eq!(d.pixels().unwrap().get_pixel(10, 10).0, [200, 30, 30, 255]);
            assert!(read(ps.as_bytes()).unwrap_err().contains("no preview"));
        }
        let epsi = b"%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 8 2\n%%BeginPreview: 8 2 1 2\n%F0\n%0F\n%%EndPreview\n";
        assert_eq!(read(epsi).unwrap().size, [8.0, 2.0]);
    }

    #[test]
    fn damaged_drawings_are_refused_or_cut_short() {
        let whole = emf();
        for cut in (0..whole.len()).step_by(7) {
            let _ = read(&whole[..cut]);
        }
        for i in (0..whole.len()).step_by(5) {
            let mut b = whole.clone();
            b[i] ^= 0xff;
            if let Ok(d) = read(&b) {
                let _ = d.pixels();
            }
        }
    }

    #[test]
    fn a_pattern_is_laid_from_its_origin() {
        let tile = Tile { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 0, 255, 255], cell: [5.0, 5.0], origin: [5.0, 0.0] };
        let nodes = pattern(&rect_path(0.0, 0.0, 20.0, 10.0), &tile);
        let img = crate::raster::to_image(&Scene { size: [20.0, 10.0], nodes }, 72.0, None).unwrap();
        assert_eq!([2, 7, 12, 17].map(|x| img.get_pixel(x, 5).0[0]), [0, 255, 0, 255]);
        let fine = Tile { cell: [1e-6, 1e-6], ..tile };
        assert!(matches!(pattern(&rect_path(0.0, 0.0, 20.0, 10.0), &fine)[..], [Node::Path { .. }]));
    }
}
