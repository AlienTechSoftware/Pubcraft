//! XPS (ECMA-388): pages whose text can be selected, for the document viewers and printers of
//! Windows.

mod font;

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;

use kurbo::{Affine, BezPath, PathEl, Point};
use zip::write::SimpleFileOptions;

use super::flat::{self, Placed, What};
use super::{escape, failed_to_write};
use pubcraft_fonts::FontFace;

use crate::layout::GlyphRun;
use crate::model::Publication;
use crate::props::{GradientStop, LineCap, LineJoin, Rgba};
use crate::scene::{Paint, Picture, run_outline};
use crate::sheets::{self, SheetRenderer};

/// XPS counts in 96ths of an inch.
const UNIT: f64 = 96.0 / 72.0;
/// Letters of larger fonts go in as outlines.
const LARGEST_FONT: usize = 12 << 20;
const RELATIONS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const XPS: &str = "http://schemas.microsoft.com/xps/2005/06";

struct FontPart {
    face: Arc<FontFace>,
    id: [u8; 16],
    name: String,
    used: BTreeSet<u32>,
}

struct Package<'a> {
    zip: zip::ZipWriter<std::io::Cursor<Vec<u8>>>,
    doc: &'a Publication,
    /// By the face's number; nothing for one that cannot be in a document.
    fonts: HashMap<u32, Option<FontPart>>,
    pictures: HashMap<usize, (Picture, String)>,
}

impl Package<'_> {
    fn put(&mut self, name: &str, bytes: &[u8], packed: bool) -> Result<(), String> {
        let how = if packed { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
        self.zip.start_file(name, SimpleFileOptions::default().compression_method(how)).map_err(|e| failed_to_write(&e))?;
        self.zip.write_all(bytes).map_err(|e| failed_to_write(&e))
    }

    /// The part that holds a run's font, if it can be in one.
    fn font(&mut self, run: &GlyphRun) -> Result<Option<String>, String> {
        let face = &run.face;
        if let Some(known) = self.fonts.get_mut(&face.id()) {
            return Ok(known.as_mut().map(|f| {
                f.used.extend(run.glyphs.iter().map(|g| g.gid));
                f.name.clone()
            }));
        }
        if !face.may_be_embedded() || !face.coords.is_empty() || face.data().len() > LARGEST_FONT {
            self.fonts.insert(face.id(), None);
            return Ok(None);
        }
        let mut id = [0u8; 16];
        getrandom::fill(&mut id).map_err(|e| failed_to_write(&e))?;
        // A version 4 GUID.
        (id[6], id[8]) = (id[6] & 0x0f | 0x40, id[8] & 0x3f | 0x80);
        let hex: String = id.iter().map(|b| format!("{b:02X}")).collect();
        let name = format!("Resources/Fonts/{}-{}-{}-{}-{}.odttf", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]);
        let used = run.glyphs.iter().map(|g| g.gid).collect();
        self.fonts.insert(face.id(), Some(FontPart { face: face.clone(), id, name: name.clone(), used }));
        Ok(Some(name))
    }

    fn put_fonts(&mut self) -> Result<(), String> {
        let mut fonts: Vec<FontPart> = std::mem::take(&mut self.fonts).into_values().flatten().collect();
        fonts.sort_by(|a, b| a.name.cmp(&b.name));
        for f in fonts {
            let mut data = font::alone(f.face.data(), f.face.index(), &f.used, f.face.is_embedded_whole())
                .filter(|d| d.len() > 32)
                .ok_or_else(|| format!("The font {} is damaged.", f.face.family))?;
            // The first 32 bytes are mixed with the number, read from its end.
            for (i, b) in data[..32].iter_mut().enumerate() {
                *b ^= f.id[15 - i % 16];
            }
            self.put(&f.name, &data, true)?;
        }
        Ok(())
    }

    fn picture(&mut self, p: &Picture) -> Result<String, String> {
        let key = std::sync::Arc::as_ptr(&p.pixels) as usize;
        if let Some((_, name)) = self.pictures.get(&key) {
            return Ok(name.clone());
        }
        let jpeg = p.source.as_ref().filter(|b| b.starts_with(&[0xff, 0xd8]));
        let (bytes, ending) = match jpeg {
            Some(b) => (b.to_vec(), "jpg"),
            None => {
                let mut out = std::io::Cursor::new(Vec::new());
                p.pixels.write_to(&mut out, image::ImageFormat::Png).map_err(|e| failed_to_write(&e))?;
                // Without it, its size would count in the program that shows it.
                (super::png_with_dpi(out.into_inner(), 96.0), "png")
            }
        };
        let name = format!("Resources/Images/{}.{ending}", self.pictures.len() + 1);
        self.put(&name, &bytes, false)?;
        self.pictures.insert(key, (p.clone(), name.clone()));
        Ok(name)
    }
}

pub fn xps(doc: &Publication, settings: &crate::model::PrintSettings) -> Result<Vec<u8>, String> {
    let plan = sheets::plan(doc, settings, &sheets::jobs(doc, None, false));
    let render = crate::render::RenderOptions::print(doc.preview_record());
    let mut sheets = SheetRenderer::new(doc, settings.clone(), render);
    let zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut p = Package { zip, doc, fonts: HashMap::new(), pictures: HashMap::new() };
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
    p.put(
        "[Content_Types].xml",
        format!(
            "{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
             <Default Extension=\"fdseq\" ContentType=\"application/vnd.ms-package.xps-fixeddocumentsequence+xml\"/>\
             <Default Extension=\"fdoc\" ContentType=\"application/vnd.ms-package.xps-fixeddocument+xml\"/>\
             <Default Extension=\"fpage\" ContentType=\"application/vnd.ms-package.xps-fixedpage+xml\"/>\
             <Default Extension=\"odttf\" ContentType=\"application/vnd.ms-package.obfuscated-opentype\"/>\
             <Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/></Types>"
        )
        .as_bytes(),
        true,
    )?;
    p.put(
        "_rels/.rels",
        format!(
            "{head}<Relationships xmlns=\"{RELATIONS}\">\
             <Relationship Id=\"R1\" Type=\"{XPS}/fixedrepresentation\" Target=\"/FixedDocSeq.fdseq\"/>\
             <Relationship Id=\"R2\" Type=\"{RELATIONS}/metadata/core-properties\" Target=\"/docProps/core.xml\"/></Relationships>"
        )
        .as_bytes(),
        true,
    )?;
    let about = format!(
        "{head}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>",
        plain(p.doc.title.trim_end_matches(".pubx")),
        plain(&p.doc.settings.author)
    );
    p.put("docProps/core.xml", about.as_bytes(), true)?;
    p.put(
        "FixedDocSeq.fdseq",
        format!("{head}<FixedDocumentSequence xmlns=\"{XPS}\"><DocumentReference Source=\"/Documents/1/FixedDoc.fdoc\"/></FixedDocumentSequence>")
            .as_bytes(),
        true,
    )?;
    let mut pages = String::new();
    for (i, sheet) in plan.iter().enumerate() {
        let n = i + 1;
        let _ = write!(pages, "<PageContent Source=\"Pages/{n}.fpage\"/>");
        let [w, h] = sheet.size.map(|v| f64::from(v) * UNIT);
        let mut used = Vec::new();
        let mut body = String::new();
        for part in flat::flatten(&sheets.sheet(sheet)) {
            draw(&mut p, &part, &mut body, &mut used)?;
        }
        let lang = Some(p.doc.settings.language.trim()).filter(|l| !l.is_empty()).unwrap_or("en-US");
        let page = format!(
            "{head}<FixedPage xmlns=\"{XPS}\" Width=\"{}\" Height=\"{}\" xml:lang=\"{}\">\
             <Canvas RenderTransform=\"{UNIT:.6},0,0,{UNIT:.6},0,0\">{body}</Canvas></FixedPage>",
            num(w),
            num(h),
            plain(lang)
        );
        p.put(&format!("Documents/1/Pages/{n}.fpage"), page.as_bytes(), true)?;
        used.sort();
        used.dedup();
        let links: String = used
            .iter()
            .enumerate()
            .map(|(i, t)| format!("<Relationship Id=\"R{}\" Type=\"{XPS}/required-resource\" Target=\"/{t}\"/>", i + 1))
            .collect();
        p.put(
            &format!("Documents/1/Pages/_rels/{n}.fpage.rels"),
            format!("{head}<Relationships xmlns=\"{RELATIONS}\">{links}</Relationships>").as_bytes(),
            true,
        )?;
    }
    p.put_fonts()?;
    p.put("Documents/1/FixedDoc.fdoc", format!("{head}<FixedDocument xmlns=\"{XPS}\">{pages}</FixedDocument>").as_bytes(), true)?;
    Ok(p.zip.finish().map_err(|e| failed_to_write(&e))?.into_inner())
}

/// Text that XML can hold.
fn plain(s: &str) -> String {
    let fine = |c: &char| !c.is_control() || matches!(c, '\t' | '\n');
    escape(&s.chars().filter(fine).filter(|c| !matches!(c, '\u{fffe}' | '\u{ffff}')).collect::<String>())
}

fn num(v: f64) -> String {
    craft_ps::write::num(v)
}

fn matrix(m: Affine) -> String {
    let one = |v: f64| {
        let mut s = String::new();
        craft_ps::write::push_num_places(&mut s, v, 8);
        s
    };
    m.as_coeffs().map(one).join(",")
}

fn hex([r, g, b, _]: Rgba) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A path in the short form XAML has for it.
fn geometry(p: &BezPath, even_odd: bool) -> String {
    let mut s = if even_odd { "F0".to_owned() } else { "F1".to_owned() };
    let at = |p: &Point| format!("{},{}", num(p.x), num(p.y));
    for e in p.elements() {
        let _ = match e {
            PathEl::MoveTo(p) => write!(s, " M {}", at(p)),
            PathEl::LineTo(p) => write!(s, " L {}", at(p)),
            PathEl::QuadTo(a, p) => write!(s, " Q {} {}", at(a), at(p)),
            PathEl::CurveTo(a, b, p) => write!(s, " C {} {} {}", at(a), at(b), at(p)),
            PathEl::ClosePath => write!(s, " Z"),
        };
    }
    s
}

fn stops(list: &[GradientStop]) -> String {
    list.iter().map(|s| format!("<GradientStop Color=\"{}\" Offset=\"{}\"/>", hex(s.color), num(f64::from(s.at)))).collect()
}

fn draw(p: &mut Package<'_>, part: &Placed, out: &mut String, used: &mut Vec<String>) -> Result<(), String> {
    for c in part.clips.iter() {
        let _ = write!(out, "<Canvas Clip=\"{}\">", geometry(c, false));
    }
    let place = if part.place == Affine::IDENTITY { String::new() } else { format!(" RenderTransform=\"{}\"", matrix(part.place)) };
    match &part.what {
        What::Fill { path, .. } | What::Line { path, .. } if flat::is_empty(path) => {}
        What::Fill { path, paint, even_odd } => {
            let data = geometry(path, *even_odd);
            let brush = match paint {
                Paint::Solid(c) => {
                    let _ = write!(out, "<Path{place} Fill=\"{}\" Data=\"{data}\"/>", hex(*c));
                    None
                }
                Paint::Linear { from, to, stops: list } => Some(format!(
                    "<LinearGradientBrush MappingMode=\"Absolute\" StartPoint=\"{},{}\" EndPoint=\"{},{}\"><LinearGradientBrush.GradientStops>{}</LinearGradientBrush.GradientStops></LinearGradientBrush>",
                    num(from.0.into()),
                    num(from.1.into()),
                    num(to.0.into()),
                    num(to.1.into()),
                    stops(list)
                )),
                Paint::Radial { center, radius, stops: list } => {
                    let c = format!("{},{}", num(center.0.into()), num(center.1.into()));
                    Some(format!(
                        "<RadialGradientBrush MappingMode=\"Absolute\" Center=\"{c}\" GradientOrigin=\"{c}\" RadiusX=\"{}\" RadiusY=\"{}\"><RadialGradientBrush.GradientStops>{}</RadialGradientBrush.GradientStops></RadialGradientBrush>",
                        num(radius.0.into()),
                        num(radius.1.into()),
                        stops(list)
                    ))
                }
                // Made into lines before.
                Paint::Pattern { .. } => None,
            };
            if let Some(b) = brush {
                let _ = write!(out, "<Path{place} Data=\"{data}\"><Path.Fill>{b}</Path.Fill></Path>");
            }
        }
        What::Line { path, stroke } => {
            let cap = match stroke.cap {
                LineCap::Flat => "Flat",
                LineCap::Round => "Round",
                LineCap::Square => "Square",
            };
            let join = match stroke.join {
                LineJoin::Miter => "Miter",
                LineJoin::Round => "Round",
                LineJoin::Bevel => "Bevel",
            };
            let _ = write!(
                out,
                "<Path{place} Stroke=\"{}\" StrokeThickness=\"{}\" StrokeStartLineCap=\"{cap}\" StrokeEndLineCap=\"{cap}\" StrokeDashCap=\"{cap}\" StrokeLineJoin=\"{join}\" StrokeMiterLimit=\"8\"",
                hex(stroke.color),
                num(stroke.width.into())
            );
            if stroke.dash.iter().sum::<f32>() > 0.0 {
                // Counted in widths of the line.
                let dash: Vec<String> = stroke.dash.iter().map(|d| num(f64::from(d.max(0.0) / stroke.width))).collect();
                let _ = write!(out, " StrokeDashArray=\"{}\"", dash.join(" "));
            }
            let _ = write!(out, " Data=\"{}\"/>", geometry(path, false));
        }
        What::Glyphs(run) => {
            let level = run.glyphs.iter().all(|g| (g.y - run.glyphs[0].y).abs() < 0.01);
            match p.font(run)? {
                Some(font) if level => {
                    glyphs(run, &font, part.place, out);
                    used.push(font);
                }
                _ => {
                    let _ = write!(out, "<Path{place} Fill=\"{}\" Data=\"{}\"/>", hex(run.color), geometry(&run_outline(run), false));
                }
            }
        }
        What::Image(picture, r) => {
            let name = p.picture(picture)?;
            let (w, h) = picture.pixels.dimensions();
            let (w, h) = (f64::from(w), f64::from(h));
            let fit = part.place * Affine::new([r.width() / w, 0.0, 0.0, r.height() / h, r.x0, r.y0]);
            let _ = write!(
                out,
                "<Path RenderTransform=\"{}\" Data=\"F1 M 0,0 L {1},0 L {1},{2} L 0,{2} Z\"><Path.Fill><ImageBrush ImageSource=\"/{name}\" \
                 TileMode=\"None\" ViewboxUnits=\"Absolute\" ViewportUnits=\"Absolute\" Viewbox=\"0,0,{1},{2}\" Viewport=\"0,0,{1},{2}\"/></Path.Fill></Path>",
                matrix(fit),
                num(w),
                num(h)
            );
            used.push(name);
        }
    }
    for _ in part.clips.iter() {
        out.push_str("</Canvas>");
    }
    Ok(())
}

/// A run as text. Where each letter stands is told in hundredths of the size.
fn glyphs(run: &GlyphRun, font: &str, place: Affine, out: &mut String) {
    let (x0, y0) = (run.glyphs[0].x, run.glyphs[0].y);
    let (size, k) = (f64::from(run.size), 100.0 / f64::from(run.size * run.scale));
    // Letters that run to the left are told by their shapes alone.
    let forward = run.glyphs.windows(2).all(|g| g[0].cluster.start <= g[1].cluster.start);
    let mut told = String::new();
    let mut i = 0;
    let mut done = 0.0f64;
    while i < run.glyphs.len() {
        let from = run.glyphs[i].cluster.start;
        let n = run.glyphs[i..].iter().take_while(|g| g.cluster.start == from).count();
        let to = run.glyphs.get(i + n).map_or(run.text.len(), |g| g.cluster.start);
        let letters = run.text.get(from..to.max(from)).map_or(1, |t| t.encode_utf16().count());
        for j in 0..n {
            let g = &run.glyphs[i + j];
            if !told.is_empty() {
                told.push(';');
            }
            if forward && j == 0 && (letters != 1 || n != 1) {
                let _ = write!(told, "({}:{n})", letters.max(1));
            }
            // Rounded so that the errors do not add up.
            let end = run.glyphs.get(i + j + 1).map_or(g.x + g.advance, |n| n.x) - x0;
            let step = (f64::from(end) * k - done).mul_add(100.0, 0.0).round() / 100.0;
            done += step;
            let _ = write!(told, "{},{}", g.gid, num(step.max(0.0)));
        }
        i += n;
    }
    let at = place * Affine::translate((f64::from(x0), f64::from(y0))) * Affine::scale_non_uniform(f64::from(run.scale), 1.0);
    let words = plain(&run.text);
    let text = if forward && !words.is_empty() && run.glyphs[0].cluster.start == 0 {
        // A brace at the front would begin a command.
        format!(" UnicodeString=\"{}{words}\"", if words.starts_with('{') { "{}" } else { "" })
    } else {
        String::new()
    };
    let _ = write!(
        out,
        "<Glyphs RenderTransform=\"{}\" FontUri=\"/{font}\" FontRenderingEmSize=\"{}\" OriginX=\"0\" OriginY=\"0\" Fill=\"{}\"{text} Indices=\"{told}\"/>",
        matrix(at),
        num(size),
        hex(run.color)
    );
}
