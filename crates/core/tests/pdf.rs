//! What is printed has to match what is on screen: each PDF is drawn by a separate PDF renderer and
//! compared with the canvas's own picture of the page.

use image::RgbaImage;
use pubcraft_core::model::*;
use pubcraft_core::pdf::{self, PdfOptions};
use pubcraft_core::render::{RenderOptions, Renderer};
use pubcraft_core::{blocks, raster};

const DPI: f32 = 100.0;

fn page_total(pdf: &[u8]) -> usize {
    hayro::hayro_syntax::Pdf::new(pdf.to_vec()).expect("the PDF opens").pages().len()
}

fn pages_of(pdf: &[u8]) -> Vec<RgbaImage> {
    let file = hayro::hayro_syntax::Pdf::new(pdf.to_vec()).expect("the PDF opens");
    let white = hayro::vello_cpu::color::AlphaColor::from_rgba8(255, 255, 255, 255);
    let settings =
        hayro::RenderSettings { x_scale: DPI / 72.0, y_scale: DPI / 72.0, width: None, height: None, bg_color: white, ..Default::default() };
    file.pages()
        .iter()
        .map(|p| {
            let map = hayro::render(p, &hayro::RenderCache::new(), &Default::default(), &settings);
            let raw = map.data_as_u8_slice().to_vec();
            RgbaImage::from_raw(map.width().into(), map.height().into(), raw).expect("size")
        })
        .collect()
}

fn on_screen(doc: &Publication, page: usize) -> RgbaImage {
    raster::to_image(&Renderer::new(doc, RenderOptions::default()).page(page), DPI, Some([255; 4])).expect("draws")
}

/// The share of the page that differs clearly, ignoring edges one pixel out.
fn difference(a: &RgbaImage, b: &RgbaImage) -> f64 {
    let (w, h) = (a.width().min(b.width()), a.height().min(b.height()));
    assert!(a.width().abs_diff(b.width()) <= 1 && a.height().abs_diff(b.height()) <= 1, "{:?} {:?}", a.dimensions(), b.dimensions());
    let near = |p: [u8; 4], img: &RgbaImage, x: u32, y: u32| {
        (x.saturating_sub(1)..=(x + 1).min(w - 1))
            .any(|x| (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|y| img.get_pixel(x, y).0.iter().zip(p).take(3).all(|(m, n)| m.abs_diff(n) < 48)))
    };
    let mut off = 0u32;
    for y in 0..h {
        for x in 0..w {
            off += u32::from(!near(a.get_pixel(x, y).0, b, x, y) || !near(b.get_pixel(x, y).0, a, x, y));
        }
    }
    f64::from(off) / f64::from(w * h)
}

fn assert_matches(doc: &Publication, what: &str) {
    assert_within(doc, what, 0.002);
}

fn assert_within(doc: &Publication, what: &str, limit: f64) {
    let pdf = pdf::export(doc).expect("exports");
    let pages = pages_of(&pdf);
    assert_eq!(pages.len(), doc.pages.len());
    for (i, page) in pages.iter().enumerate() {
        let screen = on_screen(doc, i);
        let d = difference(&screen, page);
        if d > limit
            && let Ok(dir) = std::env::var("PUBCRAFT_TEST_SHOTS")
        {
            let _ = screen.save(format!("{dir}/{what}-{i}-screen.png"));
            let _ = page.save(format!("{dir}/{what}-{i}-pdf.png"));
        }
        assert!(d <= limit, "{what}, page {}: {:.2}% differs between the screen and the PDF", i + 1, d * 100.0);
    }
}

fn doc_with(objects: Vec<PubObject>) -> Publication {
    let mut d = Publication::from_template(TemplateKind::BlankLetter);
    d.pages[0].objects = objects;
    for (i, o) in d.pages[0].objects.iter_mut().enumerate() {
        o.id = 100 + i as u64;
    }
    d
}

#[test]
fn every_template_prints_as_it_looks() {
    for kind in TemplateKind::ALL {
        assert_matches(&Publication::from_template(kind), &format!("{kind:?}"));
    }
}

#[test]
fn rich_text_prints_as_it_looks() {
    let text = "Rich text: bold, italic, 12 pt H2O and E=mc2, tracking, wide, highlighted, struck, link.\n\
                one\ntwo\nשלום עולם mixed with English\nOffice ligatures: fi fl ffi; small capitals; shadow outline emboss";
    let mut o = blocks::label([60.0, 60.0, 420.0, 500.0], text, 16.0, [20, 20, 20, 255], TextAlign::Justify, VAlign::Top);
    let PubObjectKind::TextBox(t) = &mut o.kind else { unreachable!() };
    let mut put = |word: &str, p: CharPatch| {
        let at = text.find(word).expect(word);
        t.rich.format(at..at + word.len(), &p);
    };
    put("bold", CharPatch { bold: Some(true), ..Default::default() });
    put("italic", CharPatch { italic: Some(true), font: Some("Cambria".into()), ..Default::default() });
    put("2O", CharPatch { baseline: Some(Baseline::Subscript), ..Default::default() });
    put("tracking", CharPatch { tracking: Some(4.0), ..Default::default() });
    put("wide", CharPatch { scale: Some(1.8), ..Default::default() });
    put("highlighted", CharPatch { highlight: Some([255, 240, 0, 255]), size: Some(22.0), ..Default::default() });
    put("struck", CharPatch { strike: Some(true), color: Some([200, 0, 0, 255]), ..Default::default() });
    put("link", CharPatch { link: Some("https://example.org/".into()), ..Default::default() });
    put("small capitals", CharPatch { caps: Some(Caps::SmallCaps), ..Default::default() });
    put("shadow", CharPatch { effect: Some(TextEffect::Shadow), size: Some(28.0), ..Default::default() });
    put("outline", CharPatch { effect: Some(TextEffect::Outline), size: Some(28.0), ..Default::default() });
    put("emboss", CharPatch { effect: Some(TextEffect::Emboss), size: Some(28.0), ..Default::default() });
    t.rich.format_paras(1..3, &ParaPatch { list: Some(ListKind::Number(NumberStyle::UpperRoman)), ..Default::default() });
    let d = doc_with(vec![o]);
    assert_matches(&d, "rich-text");
    // A reader can still copy the words out.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("t.pdf");
    std::fs::write(&file, pdf::export(&d).unwrap()).unwrap();
    if let Ok(out) = std::process::Command::new("pdftotext").arg(&file).arg("-").output() {
        let out = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(out.contains("highlighted") && out.contains("Office ligatures: fi fl ffi"), "{out}");
    }
}

#[test]
fn shapes_fills_and_effects_print_as_they_look() {
    let mut objects = Vec::new();
    let fills = [
        FillStyle::two_color(45.0, [250, 80, 20, 255], [30, 40, 200, 255]),
        FillStyle::Radial { stops: vec![GradientStop { at: 0.0, color: [255, 255, 200, 255] }, GradientStop { at: 1.0, color: [20, 90, 20, 255] }] },
        FillStyle::Pattern { kind: PatternKind::Checker, fore: [0, 0, 0, 255], back: [250, 220, 120, 255] },
    ];
    for (i, name) in ["heart", "star5", "donut", "cube", "cloudCallout", "ribbon2", "gear6", "curvedRightArrow", "frame"].into_iter().enumerate() {
        let (c, r) = ((i % 3) as f32, (i / 3) as f32);
        let mut o = blocks::rectangle([60.0 + c * 170.0, 60.0 + r * 170.0, 130.0, 120.0], [80, 120, 200, 255], [0; 4], 0.0);
        let mut s = blocks::shape(name, [80, 120, 200, 255], [20, 20, 20, 255], 2.0);
        s.style.fill = fills.get(i % 4).cloned();
        if i % 2 == 0 {
            s.style.dash = DashKind::DashDot;
        }
        o.kind = PubObjectKind::Shape(s);
        o.rotation_deg = i as f32 * 20.0;
        o.props.flip_h = i % 3 == 1;
        o.opacity = if i == 4 { 0.5 } else { 1.0 };
        if i == 7 {
            o.props.shadow = Some(Shadow { color: [0, 0, 0, 160], dx: 8.0, dy: 8.0, blur: 6.0 });
        }
        objects.push(o);
    }
    let mut line = blocks::rectangle([60.0, 600.0, 400.0, 60.0], [0; 4], [0; 4], 0.0);
    let mut s = blocks::shape("curvedConnector3", [0; 4], [160, 0, 60, 255], 4.0);
    s.style.arrow_end = ArrowHead::Triangle;
    s.style.arrow_start = ArrowHead::Oval;
    line.kind = PubObjectKind::Shape(s);
    objects.push(line);
    // The PDF renderer smooths the fine checker pattern a little.
    assert_within(&doc_with(objects), "shapes", 0.012);
}

#[test]
fn pictures_print_as_they_look() {
    let img = RgbaImage::from_fn(300, 200, |x, y| image::Rgba([(x * 255 / 300) as u8, (y * 255 / 200) as u8, 120, if x < 30 { 0 } else { 255 }]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut jpg = Vec::new();
    image::DynamicImage::ImageRgba8(img).into_rgb8().write_to(&mut std::io::Cursor::new(&mut jpg), image::ImageFormat::Jpeg).unwrap();
    let jpeg_len = jpg.len();
    let picture = |bytes: Vec<u8>, edit: PictureEdit, rect: [f32; 4]| {
        let mut o = blocks::rectangle(rect, [0; 4], [0; 4], 0.0);
        o.kind = PubObjectKind::Picture(PictureData {
            title: String::new(),
            caption: String::new(),
            art: PlaceholderArt::Empty,
            tint: [0; 4],
            border_color: [0, 0, 0, 255],
            border_width: 1.5,
            show_caption: false,
            image_png: Some(ImageBytes::new(bytes)),
            field: None,
            edit,
        });
        o
    };
    let d = doc_with(vec![
        picture(png.clone(), PictureEdit::default(), [40.0, 40.0, 240.0, 160.0]),
        picture(jpg.clone(), PictureEdit::default(), [320.0, 40.0, 240.0, 160.0]),
        picture(
            png,
            PictureEdit { crop_shape: Some("ellipse".into()), recolor: Recolor::Sepia, crop: [0.2, 0.1, 0.0, 0.0], ..Default::default() },
            [40.0, 240.0, 200.0, 200.0],
        ),
    ]);
    assert_matches(&d, "pictures");
    let pdf = pdf::export(&d).unwrap();
    assert!(pdf.windows(64).any(|w| *w == jpg[jpeg_len / 2..jpeg_len / 2 + 64]), "a JPEG is embedded as it is");
}

#[test]
fn sheets_reach_the_pdf() {
    let mut d = Publication::from_template(TemplateKind::BlankLetter);
    while d.pages.len() < 6 {
        d.add_blank_page(0);
    }
    let count = |settings: PrintSettings| {
        let o = PdfOptions { settings, ..Default::default() };
        let pdf = pdf::export_with(&d, &o).unwrap();
        let n = page_total(&pdf);
        assert_eq!(n, pdf::page_count(&d, &o));
        n
    };
    assert_eq!(count(PrintSettings::default()), 6);
    assert_eq!(count(PrintSettings { layout: SheetLayout::Booklet, ..Default::default() }), 4);
    let merge = PdfOptions { merge: true, pages: Some(vec![0]), ..Default::default() };
    let n = page_total(&pdf::export_with(&d, &merge).unwrap());
    assert_eq!(n, 3, "one letter for each of the three recipients");
    let marked = PdfOptions { settings: PrintSettings { crop_marks: true, bleed: 9.0, ..Default::default() }, ..Default::default() };
    let pdf = pdf::export_with(&d, &marked).unwrap();
    assert!(pdf.windows(8).any(|w| w == b"/TrimBox") && pdf.windows(9).any(|w| w == b"/BleedBox"));
}

#[test]
fn links_and_bookmarks_are_live_and_unsafe_ones_are_not() {
    let mut a = blocks::rectangle([50.0, 50.0, 80.0, 30.0], [1, 2, 3, 255], [0; 4], 0.0);
    a.props.link = Some("https://example.org/a".into());
    let mut b = a.clone();
    b.props.link = Some("bookmark:End".into());
    let mut c = a.clone();
    c.props.link = Some("javascript:alert(1)".into());
    c.props.bookmark = Some("End".into());
    let pdf = pdf::export(&doc_with(vec![a, b, c])).unwrap();
    let count = |needle: &[u8]| pdf.windows(needle.len()).filter(|w| *w == needle).count();
    assert_eq!(count(b"/Subtype /Link") + count(b"/Subtype/Link"), 2);
    assert!(count(b"example.org/a") >= 1 && count(b"javascript") == 0);
}

fn inked(doc: &Publication, inks: InkMode, spots: &[SpotInk], archive: bool) -> Vec<u8> {
    let settings = PrintSettings { inks, spots: spots.to_vec(), crop_marks: true, ..Default::default() };
    pdf::export_with(doc, &PdfOptions { settings, archive, ..Default::default() }).expect("exports")
}

/// How much of each ink a page uses.
fn coverage(pdf: &[u8], page: usize) -> Vec<(String, f32)> {
    let all = pubcraft_core::press::plates(pdf, page).expect("separates");
    all.into_iter().filter(|p| !p.is_blank()).map(|p| (p.ink.clone(), p.coverage())).collect()
}

fn names(v: &[(String, f32)]) -> Vec<&str> {
    v.iter().map(|p| p.0.as_str()).collect()
}

#[test]
fn process_colours_look_the_same_and_keep_black_text_black() {
    for kind in [TemplateKind::TriFoldBrochure, TemplateKind::EventFlyer] {
        let doc = Publication::from_template(kind);
        let settings = PrintSettings { inks: InkMode::Process, ..Default::default() };
        let pdf = pdf::export_with(&doc, &PdfOptions { settings, ..Default::default() }).expect("exports");
        let screen = on_screen(&doc, 0);
        let paper = &pages_of(&pdf)[0];
        let (w, h) = (screen.width().min(paper.width()), screen.height().min(paper.height()));
        let apart = |x, y| (0..3).map(|i| screen.get_pixel(x, y).0[i].abs_diff(paper.get_pixel(x, y).0[i])).max().unwrap_or(0);
        let off: f64 = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| f64::from(apart(x, y))).sum();
        let mean = off / f64::from(w * h);
        assert!(mean < 12.0, "{kind:?} is off by {mean} of 255 on average");
    }
    let mut doc = Publication::from_template(TemplateKind::BlankLetter);
    let mut o = doc.new_text_box([72.0, 72.0, 300.0, 100.0]);
    if let PubObjectKind::TextBox(t) = &mut o.kind {
        (t.text, t.font_size) = ("Plain black words".into(), 40.0);
    }
    doc.insert(o);
    let used = coverage(&pdf_of(&doc, InkMode::Process), 0);
    assert_eq!(names(&used), ["Black"], "{used:?}");
    // The printer's marks are on every plate.
    assert_eq!(names(&coverage(&inked(&doc, InkMode::Process, &[], false), 0)), ["Cyan", "Magenta", "Yellow", "Black"]);
}

fn pdf_of(doc: &Publication, inks: InkMode) -> Vec<u8> {
    let settings = PrintSettings { inks, ..Default::default() };
    pdf::export_with(doc, &PdfOptions { settings, ..Default::default() }).expect("exports")
}

#[test]
fn a_spot_colour_gets_a_plate_of_its_own() {
    let gold = SpotInk { name: "Gold".into(), color: [180, 140, 40, 255] };
    let mut doc = Publication::from_template(TemplateKind::BlankLetter);
    let mut o = doc.new_shape("rect", [100.0, 100.0, 200.0, 200.0]);
    if let PubObjectKind::Shape(s) = &mut o.kind {
        (s.fill, s.stroke_width) = (gold.color, 0.0);
    }
    doc.insert(o);
    let spots = std::slice::from_ref(&gold);
    let export = |inks, separations| {
        let settings = PrintSettings { inks, spots: spots.to_vec(), separations, ..Default::default() };
        pdf::export_with(&doc, &PdfOptions { settings, ..Default::default() }).expect("exports")
    };
    for mode in [InkMode::Spot, InkMode::ProcessAndSpot] {
        let pdf = export(mode, false);
        let used = coverage(&pdf, 0);
        assert_eq!(names(&used), ["Gold"], "{mode:?}");
        assert!((used[0].1 - 200.0 * 200.0 / (612.0 * 792.0)).abs() < 0.002, "{used:?}");
    }
    assert!(names(&coverage(&export(InkMode::Process, false), 0)).len() > 2);
    // As separations: one page, dark where the gold goes.
    let pdf = export(InkMode::Spot, true);
    let pages = pages_of(&pdf);
    assert_eq!(pages.len(), 1);
    let at = |x: f32, y: f32| pages[0].get_pixel((x * DPI / 72.0) as u32, (y * DPI / 72.0) as u32).0[0];
    assert!(at(200.0, 200.0) < 5 && at(50.0, 50.0) > 250);
    assert!(page_total(&export(InkMode::Process, true)) > 2);
}

/// Pictures, gradients, shadows and patterns in every way of printing, and for keeping.
#[test]
fn everything_can_be_printed_with_every_kind_of_ink() {
    let spots = [SpotInk { name: "Gold".into(), color: [180, 140, 40, 255] }, SpotInk { name: "Navy".into(), color: [10, 30, 110, 255] }];
    for kind in TemplateKind::ALL {
        let doc = Publication::from_template(kind);
        for inks in InkMode::ALL {
            for archive in [false, true] {
                let pdf = inked(&doc, inks, &spots, archive);
                assert_eq!(page_total(&pdf), doc.pages.len(), "{kind:?} {inks:?}");
                let has = |what: &[u8]| pdf.windows(what.len()).any(|w| w == what);
                assert_eq!(has(b"pdfaid:part"), archive, "{kind:?} {inks:?}");
            }
        }
    }
}
