//! Pictures of pages, web pages, plain text and the Pack and Go archive.

use std::io::Write as _;

use base64::Engine as _;

use crate::model::{Publication, TextAlign};
use crate::pdf::{self, PdfOptions};
use crate::props::{TabAlign, TabLeader, TabStop};
use crate::raster;
use crate::render::{RenderOptions, Renderer};
use crate::scene::{Node, Scene};

/// Largest picture written, in pixels on a side.
const MAX_SIDE: f32 = 16_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImageKind {
    #[default]
    Png,
    Jpeg,
    Tiff,
    Bmp,
    Gif,
}

impl ImageKind {
    pub const ALL: [Self; 5] = [Self::Png, Self::Jpeg, Self::Tiff, Self::Bmp, Self::Gif];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Tiff => "tif",
            Self::Bmp => "bmp",
            Self::Gif => "gif",
        }
    }

    pub fn from_extension(e: &str) -> Option<Self> {
        Some(match e.to_ascii_lowercase().as_str() {
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "tif" | "tiff" => Self::Tiff,
            "bmp" => Self::Bmp,
            "gif" => Self::Gif,
            _ => return None,
        })
    }
}

/// Page `index` as a picture file at `dpi`. `transparent` leaves the paper out of a PNG.
pub fn page_image(doc: &Publication, index: usize, dpi: f32, kind: ImageKind, transparent: bool) -> Result<Vec<u8>, String> {
    let scene = Renderer::new(doc, RenderOptions::print(doc.preview_record())).page(index);
    scene_image(&scene, dpi, kind, transparent)
}

pub fn scene_image(scene: &Scene, dpi: f32, kind: ImageKind, transparent: bool) -> Result<Vec<u8>, String> {
    let dpi = dpi.clamp(10.0, 1200.0);
    if scene.size[0].max(scene.size[1]) * dpi / 72.0 > MAX_SIDE {
        return Err("The picture would be too large. Choose a lower resolution.".to_owned());
    }
    let paper = if transparent && kind == ImageKind::Png { None } else { Some([255; 4]) };
    let img = raster::to_image(scene, dpi, paper).ok_or("The picture would be too large. Choose a lower resolution.")?;
    let mut out = std::io::Cursor::new(Vec::new());
    let failed = |e: image::ImageError| format!("The picture could not be written: {e}");
    match kind {
        ImageKind::Png => {
            img.write_to(&mut out, image::ImageFormat::Png).map_err(failed)?;
            return Ok(png_with_dpi(out.into_inner(), dpi));
        }
        ImageKind::Jpeg => {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
            enc.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(dpi.round() as u16));
            enc.encode_image(&image::DynamicImage::ImageRgba8(img).into_rgb8()).map_err(failed)?;
        }
        ImageKind::Tiff => image::DynamicImage::ImageRgba8(img).into_rgb8().write_to(&mut out, image::ImageFormat::Tiff).map_err(failed)?,
        ImageKind::Bmp => image::DynamicImage::ImageRgba8(img).into_rgb8().write_to(&mut out, image::ImageFormat::Bmp).map_err(failed)?,
        ImageKind::Gif => img.write_to(&mut out, image::ImageFormat::Gif).map_err(failed)?,
    }
    Ok(out.into_inner())
}

/// Put the resolution into a PNG, so programs show it at its printed size.
fn png_with_dpi(mut png: Vec<u8>, dpi: f32) -> Vec<u8> {
    // The signature and the header chunk come first, 33 bytes in all.
    if png.len() < 33 || !png.starts_with(b"\x89PNG") {
        return png;
    }
    let per_metre = (dpi / 0.0254).round() as u32;
    let mut body = b"pHYs".to_vec();
    body.extend(per_metre.to_be_bytes());
    body.extend(per_metre.to_be_bytes());
    body.push(1);
    let crc = !body.iter().fold(u32::MAX, |mut c, b| {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
        c
    });
    let mut chunk = 9u32.to_be_bytes().to_vec();
    chunk.extend(body);
    chunk.extend(crc.to_be_bytes());
    png.splice(33..33, chunk);
    png
}

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The words of a drawn page, a line for each line.
pub(crate) fn scene_text(scene: &Scene) -> String {
    fn walk(nodes: &[Node], out: &mut String, last: &mut f32) {
        for n in nodes {
            match n {
                Node::Glyphs(run) if !run.text.trim().is_empty() => {
                    let y = run.glyphs.first().map_or(*last, |g| g.y);
                    if !out.is_empty() && (y - *last).abs() > 0.5 {
                        out.push('\n');
                    }
                    *last = y;
                    out.push_str(&run.text);
                }
                Node::Group(g) if g.tint.is_none() => walk(&g.nodes, out, last),
                _ => {}
            }
        }
    }
    let (mut out, mut last) = (String::new(), f32::NEG_INFINITY);
    walk(&scene.nodes, &mut out, &mut last);
    // A word divided at the end of a line is one word again.
    out.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").replace("\u{ad}\n", "").replace('\u{ad}', "")
}

/// One self-contained web page: each page as a sharp picture, with its words over it, selectable
/// and searchable, and its links working.
pub fn html(doc: &Publication) -> Result<String, String> {
    let title = escape(doc.title.trim_end_matches(".pubx"));
    let lang = if doc.settings.language.is_empty() { String::new() } else { format!(" lang=\"{}\"", escape(&doc.settings.language)) };
    let mut out = format!(
        "<!DOCTYPE html>\n<html{lang}>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"generator\" content=\"Pubcraft\">\n<title>{title}</title>\n<style>\n\
         body{{margin:0;background:#e6e6e6}}\n\
         .page{{position:relative;margin:24px auto;box-shadow:0 2px 12px #0004;background:#fff;overflow:hidden}}\n\
         .page img{{position:absolute;inset:0;width:100%;height:100%}}\n\
         .page span{{position:absolute;white-space:pre;color:transparent;transform-origin:0 0;line-height:1}}\n\
         .page a{{position:absolute}}\n\
         @media print{{body{{background:none}}.page{{margin:0;box-shadow:none;break-after:page}}}}\n</style>\n</head>\n<body>\n"
    );
    let r = Renderer::new(doc, RenderOptions::print(doc.preview_record()));
    for i in 0..doc.pages.len() {
        let scene = r.page(i);
        let [w, h] = scene.size;
        let png = scene_image(&scene, (4000.0 / w.max(h) * 72.0).min(192.0), ImageKind::Png, false)?;
        let data = base64::engine::general_purpose::STANDARD.encode(png);
        out.push_str(&format!(
            "<div class=\"page\" id=\"page{0}\" style=\"width:{w}pt;height:{h}pt\" role=\"group\" aria-label=\"Page {0}\">\n\
             <img alt=\"\" src=\"data:image/png;base64,{data}\">\n",
            i + 1
        ));
        overlay(&scene.nodes, kurbo::Affine::IDENTITY, doc, &mut out);
        out.push_str("</div>\n");
    }
    out.push_str("</body>\n</html>\n");
    Ok(out)
}

fn overlay(nodes: &[Node], m: kurbo::Affine, doc: &Publication, out: &mut String) {
    for n in nodes {
        match n {
            Node::Glyphs(run) => {
                let (Some(first), Some(last)) = (run.glyphs.first(), run.glyphs.last()) else { continue };
                if run.text.trim().is_empty() {
                    continue;
                }
                let width = last.x + last.advance - first.x;
                let [a, b, c, d, e, f] = (m * kurbo::Affine::translate((f64::from(first.x), f64::from(first.y - run.size * 0.85)))).as_coeffs();
                out.push_str(&format!(
                    "<span style=\"font-size:{:.2}pt;width:{width:.2}pt;transform:matrix({a:.4},{b:.4},{c:.4},{d:.4},{:.2},{:.2})\">{}</span>\n",
                    run.size,
                    // CSS gives a matrix's offsets in pixels.
                    e * 96.0 / 72.0,
                    f * 96.0 / 72.0,
                    escape(&run.text)
                ));
            }
            Node::Link { rect, target } => {
                let r = m.transform_rect_bbox(*rect);
                let href = if let Some(p) = target.strip_prefix("page:") {
                    format!("#page{}", p.trim())
                } else if let Some(b) = target.strip_prefix("bookmark:") {
                    let Some(i) = doc.pages.iter().position(|p| p.objects.iter().any(|o| o.props.bookmark.as_deref() == Some(b))) else { continue };
                    format!("#page{}", i + 1)
                } else if craft_pdf::safe_url(target.trim()) {
                    target.trim().to_owned()
                } else {
                    continue;
                };
                out.push_str(&format!(
                    "<a href=\"{}\" aria-label=\"{0}\" style=\"left:{:.1}pt;top:{:.1}pt;width:{:.1}pt;height:{:.1}pt\"></a>\n",
                    escape(&href),
                    r.x0,
                    r.y0,
                    r.width(),
                    r.height()
                ));
            }
            // A tinted group is a shadow of what is drawn again after it.
            Node::Group(g) if g.tint.is_none() => overlay(&g.nodes, m * g.transform, doc, out),
            _ => {}
        }
    }
}

/// Every story of the publication, page by page.
pub fn plain_text(doc: &Publication) -> String {
    use crate::model::PubObjectKind as K;
    let mut out = String::new();
    for (i, p) in doc.pages.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for o in &p.objects {
            let text = match &o.kind {
                K::WordArt(w) => w.text.clone(),
                K::Table(t) => t.cells.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n"),
                K::BuildingBlock(b) => [b.title.as_str(), b.body.as_str()].join("\n"),
                _ => crate::ops::text_of(o).map(|t| t.text.clone()).unwrap_or_default(),
            };
            if !text.trim().is_empty() {
                out.push_str(text.trim());
                out.push_str("\n\n");
            }
        }
    }
    out
}

/// The publication's text as a Word document.
pub fn docx(doc: &Publication) -> Result<Vec<u8>, String> {
    craft_docx::write(&word(doc)).map_err(|e| format!("The document could not be written: {e}"))
}

pub fn rtf(doc: &Publication) -> Vec<u8> {
    craft_rtf::doc::export_with_generator(&word(doc), "Pubcraft").into_bytes()
}

fn word(doc: &Publication) -> craft_wordmodel::Document {
    use crate::props::{Baseline, Caps};
    use craft_wordmodel as w;
    use craft_wordmodel::props::{TextColor, Underline, VertAlign};
    let mut out = w::Document::default();
    let mut styles = w::StyleSheet::builtin();
    styles.add_default_gallery();
    out.styles = std::sync::Arc::new(styles);
    out.body.clear();
    for o in doc.pages.iter().flat_map(|p| &p.objects) {
        let Some(t) = crate::ops::text_of(o) else {
            if let crate::model::PubObjectKind::WordArt(a) = &o.kind {
                let para = w::Paragraph::with_text(&a.text, w::CharProps { size: Some(a.font_size), ..Default::default() });
                out.body.push(std::sync::Arc::new(w::Block::Para(para)));
            }
            continue;
        };
        if t.text.trim().is_empty() {
            continue;
        }
        let story = crate::layout::Story::of_box(t);
        let mut at = 0;
        for (i, line) in t.text.split('\n').enumerate() {
            let mut p = w::Paragraph::new();
            let st = story.para_style(i);
            p.props.align = Some(match st.align {
                TextAlign::Left => w::Align::Left,
                TextAlign::Center => w::Align::Center,
                TextAlign::Right => w::Align::Right,
                TextAlign::Justify => w::Align::Justify,
            });
            (p.props.space_before, p.props.space_after) = (Some(st.space_before), Some(st.space_after));
            (p.props.indent_left, p.props.indent_right) = (Some(st.indent_left), Some(st.indent_right));
            p.props.indent_first = Some(st.first_line);
            p.props.tabs = (!st.tabs.is_empty()).then(|| {
                use w::props::{TabAlign as A, TabLeader as L};
                let stop = |t: &TabStop| w::props::TabStop {
                    pos: t.at,
                    align: match t.align {
                        TabAlign::Left => A::Left,
                        TabAlign::Center => A::Center,
                        TabAlign::Right => A::Right,
                        TabAlign::Decimal => A::Decimal,
                    },
                    leader: match t.leader {
                        TabLeader::None => L::None,
                        TabLeader::Dots => L::Dot,
                        TabLeader::Dashes => L::Hyphen,
                        TabLeader::Line => L::Underscore,
                    },
                };
                st.tabs.iter().map(stop).collect()
            });
            // Runs change where a span begins or ends.
            let mut cuts = vec![at, at + line.len()];
            cuts.extend(t.rich.spans.iter().flat_map(|s| [s.start, s.end]).filter(|c| *c > at && *c < at + line.len()));
            cuts.sort_unstable();
            cuts.dedup();
            for c in cuts.windows(2) {
                let Some(piece) = t.text.get(c[0]..c[1]) else { continue };
                let cs = story.style_at(c[0]);
                let text = piece.replace('\u{2028}', "\n").replace(w::para::OBJ, "");
                let on = |b: bool| b.then_some(true);
                let props = w::CharProps {
                    font: Some(crate::layout::resolve_face(&cs.font, false, false).family.clone()).filter(|f| !f.is_empty()),
                    size: Some(cs.size),
                    bold: on(cs.bold),
                    italic: on(cs.italic),
                    underline: cs.underline.then_some(Underline::Single),
                    strike: on(cs.strike),
                    color: Some(TextColor::Rgb(w::Rgb(cs.color[0], cs.color[1], cs.color[2]))),
                    vert_align: match cs.baseline {
                        Baseline::Normal => None,
                        Baseline::Superscript => Some(VertAlign::Superscript),
                        Baseline::Subscript => Some(VertAlign::Subscript),
                    },
                    caps: on(cs.caps == Caps::AllCaps),
                    small_caps: on(cs.caps == Caps::SmallCaps),
                    ..Default::default()
                };
                p.runs.push(w::Run { len: text.len(), props });
                p.text.push_str(&text);
            }
            at += line.len() + 1;
            out.body.push(std::sync::Arc::new(w::Block::Para(p)));
        }
    }
    out.core.title = doc.title.trim_end_matches(".pubx").to_owned();
    out
}

/// Pack and Go: the publication, a PDF for the printer, its linked pictures and the fonts'
/// names, in one ZIP file.
pub fn pack_and_go(doc: &Publication) -> Result<Vec<u8>, String> {
    let stem = file_stem(&doc.title);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let plain = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let failed = |e: String| format!("The package could not be written: {e}");
    let mut put = |name: String, bytes: &[u8], o| {
        zip.start_file(name, o).map_err(|e| failed(e.to_string()))?;
        zip.write_all(bytes).map_err(|e| failed(e.to_string()))
    };
    put(format!("{stem}.pubx"), &crate::store::to_bytes(doc)?, plain)?;
    let settings = crate::model::PrintSettings { crop_marks: true, bleed: 9.0, ..Default::default() };
    let printable = pdf::export_with(doc, &PdfOptions { settings, ..Default::default() }).map_err(|e| failed(e.to_string()))?;
    put(format!("{stem} (press).pdf"), &printable, stored)?;
    let mut fonts = std::collections::BTreeSet::new();
    let mut pictures = std::collections::BTreeMap::new();
    let r = Renderer::new(doc, RenderOptions::print(None));
    for i in 0..doc.pages.len() {
        collect(&r.page(i).nodes, &mut fonts, &mut |_| {});
    }
    for o in doc.pages.iter().flat_map(|p| &p.objects) {
        if let crate::model::PubObjectKind::Picture(p) = &o.kind
            && let Some(b) = &p.image_png
        {
            pictures.entry(b.key()).or_insert_with(|| b.clone());
        }
    }
    for (n, b) in pictures.values().enumerate() {
        let ext = image::guess_format(b).ok().and_then(|f| f.extensions_str().first().copied()).unwrap_or("bin");
        put(format!("Pictures/picture{}.{ext}", n + 1), b, stored)?;
    }
    let list: String = fonts.iter().map(|f| format!("  {f}\r\n")).collect();
    let readme = format!(
        "{stem}\r\n\r\n{stem}.pubx          the publication, to open in Pubcraft\r\n{stem} (press).pdf   for the printer: fonts embedded, 9 pt bleed, crop marks\r\n\
         Pictures/            the pictures as they were inserted\r\n\r\nFonts used:\r\n{list}"
    );
    put("Read me.txt".to_owned(), readme.as_bytes(), plain)?;
    Ok(zip.finish().map_err(|e| failed(e.to_string()))?.into_inner())
}

fn collect(nodes: &[Node], fonts: &mut std::collections::BTreeSet<String>, f: &mut impl FnMut(&Node)) {
    for n in nodes {
        f(n);
        match n {
            Node::Glyphs(r) => {
                fonts.insert(r.face.family.clone());
            }
            Node::Group(g) => collect(&g.nodes, fonts, f),
            _ => {}
        }
    }
}

/// A title as a file name without its extension.
pub fn file_stem(title: &str) -> String {
    let t = title.trim().trim_end_matches(".pubx");
    let s: String = t.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(100).collect();
    let s = s.trim().trim_matches('.').to_owned();
    if s.is_empty() { "Publication".to_owned() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;
    use crate::model::{TemplateKind, VAlign};
    use crate::props::CharPatch;

    fn doc(text: &str) -> Publication {
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        d.insert(blocks::label([72.0, 72.0, 300.0, 200.0], text, 14.0, [0, 0, 0, 255], TextAlign::Left, VAlign::Top));
        d
    }

    #[test]
    fn pictures_have_the_right_size_and_resolution() {
        let d = doc("x");
        for k in ImageKind::ALL {
            let b = page_image(&d, 0, 50.0, k, false).unwrap();
            let img = image::load_from_memory(&b).unwrap();
            assert_eq!((img.width(), img.height()), (425, 550), "{k:?}");
        }
        let png = page_image(&d, 0, 300.0, ImageKind::Png, true).unwrap();
        assert_eq!(&png[37..41], b"pHYs");
        assert_eq!(image::load_from_memory(&png).unwrap().into_rgba8().get_pixel(0, 0).0[3], 0, "the paper is clear");
        assert!(page_image(&doc("x"), 0, 99_999.0, ImageKind::Png, false).is_ok(), "the resolution is capped");
    }

    #[test]
    fn web_pages_hold_their_text_safely() {
        let mut d = doc("Tom & <script>alert(1)</script>");
        d.title = "</title><b>".into();
        let o = &mut d.pages[0].objects[0];
        o.props.link = Some("javascript:alert(1)".into());
        let h = html(&d).unwrap();
        assert!(h.contains("&lt;script&gt;") && !h.contains("<script") && !h.contains("javascript:") && !h.contains("</title><b>"), "escaped");
        d.pages[0].objects[0].props.link = Some("https://example.org/?a=1&b=2".into());
        assert!(html(&d).unwrap().contains("href=\"https://example.org/?a=1&amp;b=2\""));
    }

    #[test]
    fn word_export_comes_back_with_its_formatting() {
        let mut d = doc("Plain and bold\nsecond");
        let t = crate::ops::text_of_mut(&mut d.pages[0].objects[0]).unwrap();
        t.rich.format(10..14, &CharPatch { bold: Some(true), ..Default::default() });
        let stop = TabStop { at: 144.0, align: TabAlign::Right, leader: TabLeader::Dots };
        t.rich.format_paras(1..2, &crate::props::ParaPatch { tabs: Some(vec![stop]), ..Default::default() });
        for bytes in [docx(&d).unwrap(), rtf(&d)] {
            let s = crate::import::story_from_bytes(&bytes).unwrap();
            assert_eq!(s.text.trim_end(), "Plain and bold\nsecond");
            if bytes.starts_with(b"PK") {
                assert_eq!(s.rich.para(1).tabs, Some(vec![stop]), "tab stops come back from Word");
            }
            assert_eq!((s.rich.patch_at(11).bold, s.rich.patch_at(0).bold, s.size), (Some(true), None, Some(14.0)));
        }
    }

    #[test]
    fn the_package_holds_what_a_printer_needs() {
        let mut d = Publication::from_template(TemplateKind::EventFlyer);
        d.title = "Spring: Sale/2026.pubx".into();
        let bytes = pack_and_go(&d).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> = z.file_names().map(str::to_owned).collect();
        assert!(names.contains(&"Spring_ Sale_2026.pubx".to_owned()) && names.contains(&"Spring_ Sale_2026 (press).pdf".to_owned()), "{names:?}");
        let mut inner = Vec::new();
        std::io::Read::read_to_end(&mut z.by_name("Spring_ Sale_2026.pubx").unwrap(), &mut inner).unwrap();
        assert!(crate::store::from_bytes(&inner).is_ok());
    }
}
