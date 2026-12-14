//! PostScript, for printers and print shops that take nothing newer.

use std::fmt::Write as _;

use craft_ps::write as ps;
use kurbo::Affine;

use super::flat::{self, What};
use crate::model::Publication;
use crate::props::{GradientStop, LineCap, LineJoin, Rgba};
use crate::scene::{Paint, run_outline};
use crate::sheets::{self, SheetRenderer};

/// Short names for what is written again and again.
const PROLOG: &str = "/m{moveto}bind def /l{lineto}bind def /c{curveto}bind def /h{closepath}bind def\n\
/f{fill}bind def /f*{eofill}bind def /S{stroke}bind def /W{clip newpath}bind def /W*{eoclip newpath}bind def\n\
/q{gsave}bind def /Q{grestore}bind def /rg{setrgbcolor}bind def /g{setgray}bind def\n\
/w{setlinewidth}bind def /J{setlinecap}bind def /j{setlinejoin}bind def /M{setmiterlimit}bind def /d{setdash}bind def\n";

/// The publication in PostScript Level 3, a sheet for each page unless its print settings say otherwise.
pub fn postscript(doc: &Publication, settings: &crate::model::PrintSettings) -> Vec<u8> {
    let plan = sheets::plan(doc, settings, &sheets::jobs(doc, None, false));
    let render = crate::render::RenderOptions::print(doc.preview_record());
    let mut sheets = SheetRenderer::new(doc, settings.clone(), render);
    let title: String = doc.title.chars().filter(|c| !c.is_control()).take(200).collect();
    let size = plan.first().map_or([612.0, 792.0], |s| s.size);
    let mut out = format!(
        "%!PS-Adobe-3.0\n%%Creator: Pubcraft\n%%Title: {}\n%%LanguageLevel: 3\n%%Pages: {}\n%%BoundingBox: 0 0 {} {}\n\
         %%DocumentData: Clean7Bit\n%%EndComments\n%%BeginProlog\n{PROLOG}%%EndProlog\n",
        ps::string(&title),
        plan.len(),
        size[0].ceil(),
        size[1].ceil()
    );
    for (i, sheet) in plan.iter().enumerate() {
        let [w, h] = sheet.size.map(f64::from);
        let _ = write!(
            out,
            "%%Page: {0} {0}\n%%PageBoundingBox: 0 0 {1} {2}\n%%BeginPageSetup\n<< /PageSize [{3} {4}] >> setpagedevice\n/pubcraft save def\n%%EndPageSetup\n\
             1 0 0 -1 0 {4} 6 array astore concat\n",
            i + 1,
            w.ceil(),
            h.ceil(),
            ps::num(w),
            ps::num(h)
        );
        for part in flat::flatten(&sheets.sheet(sheet)) {
            out.push_str("q\n");
            for c in part.clips.iter() {
                ps::push_path(&mut out, c, SHORT);
                out.push_str("W\n");
            }
            draw(&part.what, part.place, &mut out);
            out.push_str("Q\n");
        }
        out.push_str("pubcraft restore showpage\n");
    }
    out.push_str("%%Trailer\n%%EOF\n");
    out.into_bytes()
}

const SHORT: ps::PathOps = ps::PathOps { moveto: "m", lineto: "l", curveto: "c", closepath: "h" };

fn color([r, g, b, _]: Rgba, out: &mut String) {
    let v = |c: u8| ps::num((f64::from(c) / 255.0 * 1e4).round() / 1e4);
    if r == g && g == b {
        let _ = writeln!(out, "{} g", v(r));
    } else {
        let _ = writeln!(out, "{} {} {} rg", v(r), v(g), v(b));
    }
}

fn stops(list: &[GradientStop]) -> Vec<(f64, Vec<f32>)> {
    list.iter().map(|s| (f64::from(s.at), s.color[..3].iter().map(|c| f32::from(*c) / 255.0).collect())).collect()
}

fn concat(m: Affine, out: &mut String) {
    if m != Affine::IDENTITY {
        let _ = writeln!(out, "{} concat", ps::matrix(m));
    }
}

fn draw(what: &What, place: Affine, out: &mut String) {
    match what {
        What::Fill { path, paint, even_odd } => {
            concat(place, out);
            let fill = if *even_odd { "f*\n" } else { "f\n" };
            match paint {
                Paint::Solid(c) => {
                    color(*c, out);
                    ps::push_path(out, path, SHORT);
                    out.push_str(fill);
                }
                Paint::Linear { from, to, stops: list } => {
                    ps::push_path(out, path, SHORT);
                    out.push_str(if *even_odd { "W*\n" } else { "W\n" });
                    let at = [from.0, from.1, to.0, to.1].map(f64::from);
                    ps::push_shading(out, ps::ShadingKind::Axial, "/DeviceRGB", &at, 3, &stops(list));
                }
                Paint::Radial { center, radius, stops: list } => {
                    ps::push_path(out, path, SHORT);
                    out.push_str(if *even_odd { "W*\n" } else { "W\n" });
                    let oval = [radius.0, 0.0, 0.0, radius.1, center.0, center.1].map(f64::from);
                    concat(Affine::new(oval), out);
                    ps::push_shading(out, ps::ShadingKind::Radial, "/DeviceRGB", &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0], 3, &stops(list));
                }
                // Made into lines before.
                Paint::Pattern { .. } => {}
            }
        }
        What::Line { path, stroke } => {
            concat(place, out);
            color(stroke.color, out);
            let cap = match stroke.cap {
                LineCap::Flat => ps::LineCap::Butt,
                LineCap::Round => ps::LineCap::Round,
                LineCap::Square => ps::LineCap::Square,
            };
            let join = match stroke.join {
                LineJoin::Miter => ps::LineJoin::Miter,
                LineJoin::Round => ps::LineJoin::Round,
                LineJoin::Bevel => ps::LineJoin::Bevel,
            };
            let dash: Vec<f64> = stroke.dash.iter().map(|d| f64::from(d.max(0.0))).collect();
            let dash = Some((&dash[..], 0.0)).filter(|d| d.0.iter().sum::<f64>() > 0.0);
            ps::push_line_style(out, f64::from(stroke.width), cap, join, 8.0, dash);
            ps::push_path(out, path, SHORT);
            out.push_str("S\n");
        }
        What::Glyphs(run) => {
            concat(place, out);
            color(run.color, out);
            ps::push_path(out, &run_outline(run), SHORT);
            out.push_str("f\n");
        }
        What::Image(p, r) => {
            let (w, h) = p.pixels.dimensions();
            concat(place * Affine::new([r.width(), 0.0, 0.0, r.height(), r.x0, r.y0]), out);
            let rgb: Vec<u8> = p.pixels.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
            let dict = format!(
                "<< /ImageType 1 /Width {w} /Height {h} /BitsPerComponent 8 /Decode [0 1 0 1 0 1] /ImageMatrix [{w} 0 0 {h} 0 0] /Interpolate true"
            );
            let data = craft_eps::ascii85::encode(&ps::deflate(&rgb));
            ps::push_inline_image(out, "pixels", "/DeviceRGB setcolorspace\n", &dict, "/FlateDecode", "image", &data);
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
    }
}
