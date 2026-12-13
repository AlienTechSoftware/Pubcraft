use std::path::Path;

use craft_pdf::write::backend::color::rgb;
use craft_pdf::write::backend::configure::PdfVersion;
use craft_pdf::write::backend::geom::{PathBuilder, Point, Rect, Size};
use craft_pdf::write::backend::page::PageSettings;
use craft_pdf::write::backend::paint::{Fill, Stroke};
use craft_pdf::write::backend::text::{Font, TextDirection};
use craft_pdf::write::{self, Metadata, WriteError, Writer, backend};

use crate::model::{
    BuildingBlockKind, PageBackground, PubObject, PubObjectKind, Publication, ShapeKind, TextAlign,
};
use crate::text_layout::wrap_text_approx;

fn load_system_font() -> Option<Font> {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\calibri.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path)
            && let Ok(font) = write::font(&bytes, 0, None)
        {
            return Some(font);
        }
    }
    None
}

fn to_pdf_color(c: [u8; 4]) -> rgb::Color {
    rgb::Color::new(c[0], c[1], c[2])
}

fn fill_rect(
    surface: &mut backend::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill_rgba: Option<[u8; 4]>,
    stroke_rgba: Option<([u8; 4], f32)>,
) {
    if w <= 0.1 || h <= 0.1 {
        return;
    }
    let Some(rect) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    let Some(path) = pb.finish() else { return };
    surface.set_fill(fill_rgba.filter(|c| c[3] > 0).map(|c| Fill {
        paint: to_pdf_color(c).into(),
        ..Default::default()
    }));
    surface.set_stroke(
        stroke_rgba
            .filter(|(c, sw)| c[3] > 0 && *sw > 0.0)
            .map(|(c, sw)| Stroke {
                paint: to_pdf_color(c).into(),
                width: sw,
                ..Default::default()
            }),
    );
    surface.draw_path(&path);
}

#[allow(clippy::too_many_arguments)]
fn draw_lines(
    surface: &mut backend::surface::Surface<'_>,
    font: Option<&Font>,
    lines: &[String],
    x: f32,
    y_top: f32,
    w: f32,
    font_size: f32,
    line_spacing: f32,
    color: [u8; 4],
    align: TextAlign,
) {
    let Some(font) = font else { return };
    if color[3] == 0 {
        return;
    }
    surface.set_fill(Some(Fill {
        paint: to_pdf_color(color).into(),
        ..Default::default()
    }));
    surface.set_stroke(None);
    let lh = (font_size * line_spacing).max(font_size + 2.0);
    for (idx, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let approx_w = line.chars().count() as f32 * font_size * 0.50;
        let lx = match align {
            TextAlign::Left | TextAlign::Justify => x,
            TextAlign::Center => x + ((w - approx_w) * 0.5).max(0.0),
            TextAlign::Right => x + (w - approx_w).max(0.0),
        };
        let baseline_y = y_top + font_size * 0.85 + idx as f32 * lh;
        surface.draw_text(
            Point::from_xy(lx, baseline_y),
            font.clone(),
            font_size,
            line,
            false,
            TextDirection::Auto,
        );
    }
}

fn draw_object_pdf(
    surface: &mut backend::surface::Surface<'_>,
    font: Option<&Font>,
    pub_doc: &Publication,
    obj: &PubObject,
) {
    if !obj.visible {
        return;
    }
    let [x, y, w, h] = obj.rect_pt;
    match &obj.kind {
        PubObjectKind::TextBox(tb) => {
            fill_rect(
                surface,
                x,
                y,
                w,
                h,
                Some(tb.fill),
                Some((tb.stroke, tb.stroke_width)),
            );
            let pad = tb.margin_pt;
            let resolved = pub_doc.resolve_merge_text(&tb.text);
            let lines = wrap_text_approx(&resolved, tb.font_size, (w - pad * 2.0).max(16.0));
            draw_lines(
                surface,
                font,
                &lines,
                x + pad,
                y + pad,
                (w - pad * 2.0).max(16.0),
                tb.font_size,
                tb.line_spacing,
                tb.color,
                tb.align,
            );
        }
        PubObjectKind::Shape(s) => match s.shape_kind {
            ShapeKind::Line => {
                let mut pb = PathBuilder::new();
                pb.move_to(x, y + h * 0.5);
                pb.line_to(x + w, y + h * 0.5);
                if let Some(path) = pb.finish() {
                    surface.set_fill(None);
                    surface.set_stroke(Some(Stroke {
                        paint: to_pdf_color(s.stroke).into(),
                        width: s.stroke_width.max(1.0),
                        ..Default::default()
                    }));
                    surface.draw_path(&path);
                }
            }
            _ => {
                fill_rect(
                    surface,
                    x,
                    y,
                    w,
                    h,
                    Some(s.fill),
                    Some((s.stroke, s.stroke_width)),
                );
            }
        },
        PubObjectKind::Picture(pic) => {
            fill_rect(
                surface,
                x,
                y,
                w,
                h,
                Some([238, 244, 243, 255]),
                Some((pic.border_color, pic.border_width.max(0.75))),
            );
            let iw = (w - 12.0).max(10.0);
            let ih = if pic.show_caption {
                (h - 28.0).max(10.0)
            } else {
                (h - 12.0).max(10.0)
            };
            let mut drew_img = false;
            if let Some(bytes) = &pic.image_png {
                let data = backend::Data::from(bytes.clone());
                let pdf_img = backend::image::Image::from_png(data.clone(), true)
                    .or_else(|_| backend::image::Image::from_jpeg(data, true));
                if let Ok(img) = pdf_img
                    && let Some(sz) = Size::from_wh(iw, ih)
                {
                    surface.push_transform(&backend::geom::Transform::from_translate(
                        x + 6.0,
                        y + 6.0,
                    ));
                    surface.draw_image(img, sz);
                    surface.pop();
                    drew_img = true;
                }
            }
            if !drew_img {
                fill_rect(
                    surface,
                    x + 8.0,
                    y + 8.0,
                    (w - 16.0).max(10.0),
                    (h - 32.0).max(10.0),
                    Some(pic.tint),
                    None,
                );
            }
            if pic.show_caption {
                draw_lines(
                    surface,
                    font,
                    std::slice::from_ref(&pic.caption),
                    x + 6.0,
                    y + h - 18.0,
                    (w - 12.0).max(10.0),
                    9.0,
                    1.2,
                    [45, 48, 52, 255],
                    TextAlign::Center,
                );
            }
        }
        PubObjectKind::Table(tbl) => {
            let rows = tbl.rows.max(1);
            let cols = tbl.cols.max(1);
            let rh = h / rows as f32;
            let cw = w / cols as f32;
            for r in 0..rows {
                for c in 0..cols {
                    let cx = x + c as f32 * cw;
                    let cy = y + r as f32 * rh;
                    let bg = if tbl.header_row && r == 0 {
                        tbl.header_fill
                    } else if r % 2 == 1 {
                        tbl.stripe_fill
                    } else {
                        [255, 255, 255, 255]
                    };
                    fill_rect(
                        surface,
                        cx,
                        cy,
                        cw,
                        rh,
                        Some(bg),
                        Some((tbl.border_color, tbl.border_width.max(0.5))),
                    );
                    if let Some(cell) = tbl.cells.get(r).and_then(|row| row.get(c)) {
                        let tc = if tbl.header_row && r == 0 {
                            [255, 255, 255, 255]
                        } else {
                            [34, 37, 38, 255]
                        };
                        draw_lines(
                            surface,
                            font,
                            std::slice::from_ref(cell),
                            cx + 4.0,
                            cy + 4.0,
                            (cw - 8.0).max(8.0),
                            tbl.font_size,
                            1.15,
                            tc,
                            TextAlign::Left,
                        );
                    }
                }
            }
        }
        PubObjectKind::WordArt(wa) => {
            draw_lines(
                surface,
                font,
                std::slice::from_ref(&wa.text),
                x,
                y + (h - wa.font_size).max(0.0) * 0.35,
                w,
                wa.font_size,
                1.1,
                wa.fill,
                TextAlign::Center,
            );
        }
        PubObjectKind::BuildingBlock(bb) => {
            fill_rect(
                surface,
                x,
                y,
                w,
                h,
                Some(bb.background),
                Some((bb.accent, 1.25)),
            );
            match bb.block_kind {
                BuildingBlockKind::HeaderBanner => {
                    fill_rect(
                        surface,
                        x,
                        y,
                        w,
                        (h * 0.65).max(24.0),
                        Some(bb.accent),
                        None,
                    );
                    draw_lines(
                        surface,
                        font,
                        std::slice::from_ref(&bb.title),
                        x + 14.0,
                        y + 10.0,
                        w - 28.0,
                        20.0,
                        1.1,
                        bb.text_color,
                        TextAlign::Left,
                    );
                    draw_lines(
                        surface,
                        font,
                        std::slice::from_ref(&bb.body),
                        x + 14.0,
                        y + h * 0.66,
                        w - 28.0,
                        10.0,
                        1.1,
                        bb.text_color,
                        TextAlign::Left,
                    );
                }
                _ => {
                    fill_rect(surface, x, y, w, 24.0, Some(bb.accent), None);
                    draw_lines(
                        surface,
                        font,
                        std::slice::from_ref(&bb.title),
                        x + 8.0,
                        y + 5.0,
                        w - 16.0,
                        11.0,
                        1.1,
                        [255, 255, 255, 255],
                        TextAlign::Left,
                    );
                    let body_lines = wrap_text_approx(&bb.body, 10.5, (w - 16.0).max(12.0));
                    draw_lines(
                        surface,
                        font,
                        &body_lines,
                        x + 8.0,
                        y + 30.0,
                        (w - 16.0).max(12.0),
                        10.5,
                        1.25,
                        bb.text_color,
                        TextAlign::Left,
                    );
                }
            }
        }
    }
}

pub fn render_publication_pdf(pub_doc: &Publication) -> Result<Vec<u8>, WriteError> {
    let [pw, ph] = pub_doc.page_dims_pt();
    let font = load_system_font();
    let metadata = Metadata {
        creator: "Craft Publisher".into(),
        producer: "Craft Publisher (craft-pdf / krilla)".into(),
        title: Some(pub_doc.title.clone()),
        ..Default::default()
    };
    let settings = backend::SerializeSettings {
        compress_content_streams: true,
        configuration: write::configuration(PdfVersion::Pdf16, None)?,
        ..Default::default()
    };
    let mut writer = Writer::new(settings, metadata);

    for (page_idx, page_model) in pub_doc.pages.iter().enumerate() {
        let Some(size) = Size::from_wh(pw, ph) else {
            return Err(WriteError::InvalidProfile);
        };
        let mut pdf_page = writer
            .document_mut()
            .start_page_with(PageSettings::new(size));
        let mut surface = pdf_page.surface();

        let bg = match page_model.background {
            PageBackground::Solid(c) => c,
            PageBackground::TopGradient(top, _) => top,
        };
        fill_rect(&mut surface, 0.0, 0.0, pw, ph, Some(bg), None);

        // Master page header/footer
        if let Some(master_id) = page_model.master_id
            && let Some(master) = pub_doc.masters.iter().find(|m| m.id == master_id)
        {
            if !master.header_text.is_empty() {
                draw_lines(
                    &mut surface,
                    font.as_ref(),
                    std::slice::from_ref(&master.header_text),
                    pub_doc.margins.left,
                    14.0,
                    pw - pub_doc.margins.left - pub_doc.margins.right,
                    8.5,
                    1.1,
                    [110, 118, 122, 255],
                    TextAlign::Right,
                );
            }
            if !master.footer_text.is_empty() || master.show_page_number {
                let footer = if master.show_page_number {
                    if master.footer_text.is_empty() {
                        format!("Page {}", page_idx + 1)
                    } else {
                        format!("{}   |   Page {}", master.footer_text, page_idx + 1)
                    }
                } else {
                    master.footer_text.clone()
                };
                draw_lines(
                    &mut surface,
                    font.as_ref(),
                    &[footer],
                    pub_doc.margins.left,
                    ph - 22.0,
                    pw - pub_doc.margins.left - pub_doc.margins.right,
                    8.5,
                    1.1,
                    [110, 118, 122, 255],
                    TextAlign::Center,
                );
            }
        }

        for obj in &page_model.objects {
            // Only export objects intersecting the page bounds (not parked scratch notes).
            let [ox, oy, ow, oh] = obj.rect_pt;
            if ox + ow > 0.0 && oy + oh > 0.0 && ox < pw && oy < ph {
                draw_object_pdf(&mut surface, font.as_ref(), pub_doc, obj);
            }
        }

        surface.finish();
        pdf_page.finish();
    }

    writer.finish()
}

pub fn export_pdf_to_path(pub_doc: &Publication, path: &Path) -> Result<(), String> {
    let bytes = render_publication_pdf(pub_doc).map_err(|e| e.to_string())?;
    craft_atomic::atomic_write(path, &bytes).map_err(|e| e.to_string())
}
