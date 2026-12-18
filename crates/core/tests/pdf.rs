//! What is printed has to match what is on screen: each PDF is drawn by a separate PDF renderer and
//! compared with the canvas's own picture of the page.

use image::RgbaImage;
use pubcraft_core::model::*;
use pubcraft_core::pdf::{self, PdfOptions};
use pubcraft_core::render::{RenderOptions, Renderer};
use pubcraft_core::{blocks, export, raster};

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
        FillStyle::radial(vec![GradientStop { at: 0.0, color: [255, 255, 200, 255] }, GradientStop { at: 1.0, color: [20, 90, 20, 255] }]),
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
            o.props.shadow = Some(Shadow::of([0, 0, 0, 160], 8.0, 8.0, 6.0));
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
            credit: None,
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
    d.mail_merge = pubcraft_core::merge::MailMergeState::default();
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

/// The tags of a PDF, each with its children in brackets and what it says in words.
fn outline_of_tags(pdf: &[u8], password: Option<&str>) -> String {
    use craft_pdf::cos::{Document, Object};
    let doc = Document::open_with_password(std::sync::Arc::new(pdf.to_vec()), password).expect("opens");
    fn walk(doc: &Document, o: &Object, out: &mut String) {
        let o = doc.resolve(o);
        if let Object::Array(all) = &*o {
            all.iter().for_each(|o| walk(doc, o, out));
            return;
        }
        let Object::Dict(d) = &*o else { return };
        let Some(Object::Name(kind)) = d.get(b"S").map(|v| (*doc.resolve(v)).clone()) else { return };
        out.push_str(&String::from_utf8_lossy(&kind));
        for key in [&b"Alt"[..], b"ActualText"] {
            if let Some(Object::String(s)) = d.get(key).map(|v| (*doc.resolve(v)).clone()) {
                out.push_str(&format!("'{}'", s.to_text()));
            }
        }
        out.push('(');
        if let Some(k) = d.get(b"K") {
            walk(doc, k, out);
        }
        out.push(')');
    }
    let dict = |o: &Object| if let Object::Dict(d) = &*doc.resolve(o) { d.clone() } else { panic!("not a dictionary: {o:?}") };
    let root = dict(&Object::Ref(doc.root().expect("has a catalog")));
    let tree = dict(root.get(b"StructTreeRoot").expect("is tagged"));
    let mut out = String::new();
    walk(&doc, tree.get(b"K").expect("has tags"), &mut out);
    out
}

#[test]
fn a_screen_reader_hears_headings_lists_tables_and_pictures() {
    let mut d = Publication::from_template(TemplateKind::BlankLetter);
    let mut words = d.new_text_box([50.0, 50.0, 400.0, 300.0]);
    if let PubObjectKind::TextBox(t) = &mut words.kind {
        t.text = "Big news\nSee the plan for more about it, at some length.\nOne\nTwo".into();
        t.rich.format(0..8, &CharPatch { size: Some(30.0), ..Default::default() });
        t.rich.format(17..21, &CharPatch { link: Some("https://example.org/plan".into()), ..Default::default() });
        let item = ParaPatch { list: Some(ListKind::Bullet(BulletStyle::Disc)), ..Default::default() };
        t.rich.paras = vec![ParaPatch::default(), ParaPatch::default(), item.clone(), item];
    }
    let mut table = d.new_table(2, 2, [50.0, 400.0, 300.0, 60.0]);
    if let PubObjectKind::Table(t) = &mut table.kind {
        t.header_row = true;
        t.cells = vec![vec!["Day".into(), "Time".into()], vec!["Monday".into(), String::new()]];
    }
    let mut star = d.new_shape("star5", [50.0, 500.0, 60.0, 60.0]);
    star.props.alt_text = "A star".into();
    let plain = d.new_shape("rect", [150.0, 500.0, 60.0, 60.0]);
    let mut glass = d.new_text_box([50.0, 600.0, 300.0, 40.0]);
    if let PubObjectKind::TextBox(t) = &mut glass.kind {
        t.text = "Seen through".into();
    }
    (glass.opacity, glass.props.reflection) = (0.5, 0.5);
    let sign = d.new_word_art("Welcome", 0);
    d.pages[0].objects = vec![sign, plain, glass, star, table, words];
    for (i, o) in d.pages[0].objects.iter_mut().enumerate() {
        o.id = i as u64 + 1;
    }
    d.pages[0].objects[0].rect_pt = [50.0, 700.0, 300.0, 60.0];
    let pdf = pdf::export(&d).unwrap();
    assert_eq!(
        outline_of_tags(&pdf, None),
        "Document(H1()P(Link'https://example.org/plan'())L(LI(LBody())LI(LBody()))\
         Table(TR(TH(P())TH(P()))TR(TD(P())TD(P())))Figure'A star'()P'Seen through'()P'Welcome'())"
    );
    assert_eq!(pages_of(&pdf).len(), 1);
}

#[test]
fn a_locked_pdf_opens_with_its_password_only() {
    use craft_pdf::cos::Document;
    let d = Publication::from_template(TemplateKind::EventFlyer);
    let lock = pdf::Lock { open: "Schlüssel".into(), change: "owner".into(), no_copying: true, ..Default::default() };
    let pdf = pdf::export_with(&d, &PdfOptions { lock, ..Default::default() }).unwrap();
    let open = |p: Option<&str>| Document::open_with_password(std::sync::Arc::new(pdf.clone()), p);
    assert!(open(None).is_err() && open(Some("schlüssel")).is_err());
    let may = open(Some("Schlüssel")).unwrap().permissions().expect("is encrypted");
    assert!(may.print() && !may.copy() && !may.modify() && may.extract_for_accessibility());
    assert!(open(Some("owner")).unwrap().permissions().is_some_and(|p| p.copy()));
    assert!(outline_of_tags(&pdf, Some("Schlüssel")).starts_with("Document("));
    let title = b"You're Invited";
    assert!(!pdf.windows(title.len()).any(|w| w == title));
}

#[test]
fn an_eps_picture_stays_sharp_in_a_pdf() {
    let eps = b"%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 100 100\n%%EndComments\n0 0.5 0 setrgbcolor 50 50 40 0 360 arc fill\n\
        1 setgray /Helvetica-Bold findfont 24 scalefont setfont 20 42 moveto (Leaf) show showpage\n";
    let mut d = doc_with(Vec::new());
    let mut o = d.new_picture(ImageBytes::new(eps.to_vec()), "leaf.eps").expect("is a picture");
    o.rect_pt = [100.0, 100.0, 300.0, 300.0];
    d.pages[0].objects.push(o);
    assert_within(&d, "an EPS picture", 0.005);
    let pdf = pdf::export(&d).unwrap();
    assert!(pdf.len() < 20_000, "its lines are kept, not its pixels: {} bytes", pdf.len());
}

/// A page with words, a gradient, a pattern, a line, a picture and something to see through.
fn mixed() -> Publication {
    let mut d = doc_with(Vec::new());
    let at = |i: u32| [60.0 + 130.0 * (i % 4) as f32, 80.0 + 130.0 * (i / 4) as f32, 100.0, 100.0];
    let mut all = Vec::new();
    let fills = [
        FillStyle::two_color(30.0, [250, 200, 0, 255], [0, 60, 160, 255]),
        FillStyle::Radial {
            stops: vec![GradientStop { at: 0.0, color: [255; 4] }, GradientStop { at: 1.0, color: [160, 0, 40, 255] }],
            from: [0.5, 0.5],
        },
        FillStyle::Pattern { kind: PatternKind::ALL[20], fore: [0, 90, 0, 255], back: [230, 240, 200, 255] },
    ];
    for (i, f) in fills.into_iter().enumerate() {
        let mut o = d.new_shape("rect", at(i as u32));
        if let PubObjectKind::Shape(s) = &mut o.kind {
            s.style.fill = Some(f);
        }
        all.push(o);
    }
    let mut seen_through = d.new_shape("ellipse", [80.0, 120.0, 300.0, 60.0]);
    seen_through.opacity = 0.5;
    all.push(seen_through);
    let mut turned = d.new_shape("star5", at(5));
    turned.rotation_deg = 20.0;
    all.push(turned);
    let mut words = d.new_text_box([60.0, 400.0, 480.0, 120.0]);
    if let PubObjectKind::TextBox(t) = &mut words.kind {
        t.text = "Words {in} a <file> & more".into();
    }
    all.push(words);
    d.pages[0].objects = all;
    d
}

#[test]
fn postscript_draws_the_pages() {
    let mut d = mixed();
    let print = d.settings.print.clone();
    let ps = export::postscript(&d, &print);
    assert!(ps.is_ascii() && ps.starts_with(b"%!PS-Adobe-3.0\n"));
    let made = craft_ps::read::eps_to_pdf(&ps, craft_ps::read::Limits::default()).unwrap();
    let drawn = pages_of(&made.pdf);
    let off = difference(&on_screen(&d, 0), &drawn[0]);
    assert!(off < 0.01, "{:.2}% differs", off * 100.0);
    d.copy_page(0);
    let ps = String::from_utf8(export::postscript(&d, &print)).unwrap();
    assert_eq!((ps.matches("%%Page: ").count(), ps.matches("showpage").count()), (2, 2));
}

#[test]
fn an_xps_document_holds_pages_fonts_and_words() {
    use std::io::Read as _;
    let d = mixed();
    let file = export::xps(&d, &d.settings.print).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let names: Vec<String> = zip.file_names().map(str::to_owned).collect();
    let mut read = |name: &str| {
        let mut out = Vec::new();
        zip.by_name(name).unwrap_or_else(|e| panic!("{name}: {e}")).read_to_end(&mut out).unwrap();
        out
    };
    for n in names.iter().filter(|n| !n.starts_with("Resources/")) {
        let text = String::from_utf8(read(n)).unwrap();
        roxmltree::Document::parse(&text).unwrap_or_else(|e| panic!("{n}: {e}"));
    }
    let page = String::from_utf8(read("Documents/1/Pages/1.fpage")).unwrap();
    let page = roxmltree::Document::parse(&page).unwrap();
    let said: String = page.descendants().filter_map(|n| n.attribute("UnicodeString")).collect();
    assert_eq!(said, "Words {in} a <file> & more");
    for brush in ["LinearGradientBrush", "RadialGradientBrush", "ImageBrush"] {
        assert!(page.descendants().any(|n| n.tag_name().name() == brush), "no {brush}");
    }
    // Every part a page uses is told of and there.
    let links = String::from_utf8(read("Documents/1/Pages/_rels/1.fpage.rels")).unwrap();
    for n in page.descendants() {
        for part in ["FontUri", "ImageSource"].iter().filter_map(|a| n.attribute(*a)) {
            assert!(names.iter().any(|n| n == &part[1..]) && links.contains(part), "{part}");
        }
    }
    // The font is a font again once its first bytes are put right by its name.
    let font = names.iter().find(|n| n.ends_with(".odttf")).unwrap();
    let mut data = read(font);
    let id: Vec<u8> = font.rsplit('/').next().unwrap().trim_end_matches(".odttf").replace('-', "").into_bytes();
    let id: Vec<u8> = id.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect();
    for i in 0..32 {
        data[i] ^= id[15 - i % 16];
    }
    assert!(matches!(&data[..4], [0, 1, 0, 0] | b"OTTO"), "{:?}", &data[..4]);
}

mod color_emoji_tests {
    use super::*;
    use std::sync::Once;

    struct SfntBuilder {
        tables: Vec<([u8; 4], Vec<u8>)>,
    }

    impl SfntBuilder {
        fn new() -> Self {
            Self { tables: Vec::new() }
        }

        fn push(&mut self, tag: [u8; 4], data: Vec<u8>) {
            self.tables.push((tag, data));
        }

        fn build(mut self) -> Vec<u8> {
            self.tables.sort_by_key(|(t, _)| *t);
            let n = self.tables.len() as u16;
            let mut pow2 = 1u16;
            let mut entry_selector = 0u16;
            while pow2 * 2 <= n {
                pow2 *= 2;
                entry_selector += 1;
            }
            let search_range = pow2 * 16;
            let range_shift = n * 16 - search_range;

            let mut out = Vec::new();
            out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
            out.extend_from_slice(&n.to_be_bytes());
            out.extend_from_slice(&search_range.to_be_bytes());
            out.extend_from_slice(&entry_selector.to_be_bytes());
            out.extend_from_slice(&range_shift.to_be_bytes());

            let dir_len = 12 + self.tables.len() * 16;
            out.resize(dir_len, 0);

            for (i, (tag, data)) in self.tables.iter().enumerate() {
                while out.len() % 4 != 0 {
                    out.push(0);
                }
                let offset = out.len() as u32;
                let len = data.len() as u32;
                out.extend_from_slice(data);
                while out.len() % 4 != 0 {
                    out.push(0);
                }
                let mut sum = 0u32;
                for chunk in out[offset as usize..].as_chunks::<4>().0 {
                    sum = sum.wrapping_add(u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
                }
                let rec = 12 + i * 16;
                out[rec..rec + 4].copy_from_slice(tag);
                out[rec + 4..rec + 8].copy_from_slice(&sum.to_be_bytes());
                out[rec + 8..rec + 12].copy_from_slice(&offset.to_be_bytes());
                out[rec + 12..rec + 16].copy_from_slice(&len.to_be_bytes());
            }
            out
        }
    }

    fn rect_glyf(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<u8> {
        let mut g = Vec::new();
        g.extend_from_slice(&1i16.to_be_bytes()); // numberOfContours
        g.extend_from_slice(&x0.to_be_bytes());
        g.extend_from_slice(&y0.to_be_bytes());
        g.extend_from_slice(&x1.to_be_bytes());
        g.extend_from_slice(&y1.to_be_bytes());
        g.extend_from_slice(&3u16.to_be_bytes()); // endPtsOfContours[0]
        g.extend_from_slice(&0u16.to_be_bytes()); // instructionLength
        // flags: 4 points on-curve, x/y short? Use 16-bit deltas (flag = 1 = on-curve).
        g.extend_from_slice(&[1, 1, 1, 1]);
        // x deltas: x0, (x1-x0), 0, -(x1-x0)
        let dx = x1 - x0;
        let dy = y1 - y0;
        for v in [x0, dx, 0, -dx] {
            g.extend_from_slice(&v.to_be_bytes());
        }
        // y deltas: y0, 0, (y1-y0), 0
        for v in [y0, 0, dy, 0] {
            g.extend_from_slice(&v.to_be_bytes());
        }
        g
    }

    fn base_tables(family: &str, glyphs: &[Vec<u8>], mappings: &[(u32, u16)]) -> SfntBuilder {
        let num_glyphs = glyphs.len() as u16;
        let mut sfnt = SfntBuilder::new();

        // head (54 bytes)
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes()); // upem
        head[36..38].copy_from_slice(&0i16.to_be_bytes());
        head[38..40].copy_from_slice(&(-200i16).to_be_bytes());
        head[40..42].copy_from_slice(&1000i16.to_be_bytes());
        head[42..44].copy_from_slice(&800i16.to_be_bytes());
        head[50..52].copy_from_slice(&0i16.to_be_bytes()); // indexToLocFormat = short
        sfnt.push(*b"head", head);

        // hhea (36 bytes)
        let mut hhea = vec![0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
        hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
        hhea[10..12].copy_from_slice(&1000u16.to_be_bytes());
        hhea[34..36].copy_from_slice(&num_glyphs.to_be_bytes());
        sfnt.push(*b"hhea", hhea);

        // maxp (32 bytes, version 1.0)
        let mut maxp = vec![0u8; 32];
        maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&num_glyphs.to_be_bytes());
        sfnt.push(*b"maxp", maxp);

        // hmtx
        let mut hmtx = Vec::with_capacity(glyphs.len() * 4);
        for _ in glyphs {
            hmtx.extend_from_slice(&1000u16.to_be_bytes());
            hmtx.extend_from_slice(&0i16.to_be_bytes());
        }
        sfnt.push(*b"hmtx", hmtx);

        // loca + glyf
        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        for g in glyphs {
            while glyf.len() % 2 != 0 {
                glyf.push(0);
            }
            loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());
            glyf.extend_from_slice(g);
        }
        while glyf.len() % 2 != 0 {
            glyf.push(0);
        }
        loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());
        sfnt.push(*b"loca", loca);
        sfnt.push(*b"glyf", glyf);

        // OS/2 (78 bytes)
        let mut os2 = vec![0u8; 78];
        os2[0..2].copy_from_slice(&1u16.to_be_bytes());
        os2[2..4].copy_from_slice(&1000i16.to_be_bytes());
        os2[4..6].copy_from_slice(&400u16.to_be_bytes()); // weight
        os2[6..8].copy_from_slice(&5u16.to_be_bytes()); // width
        os2[62..64].copy_from_slice(&0x0040u16.to_be_bytes()); // REGULAR
        os2[68..70].copy_from_slice(&800i16.to_be_bytes()); // sTypoAscender
        os2[70..72].copy_from_slice(&(-200i16).to_be_bytes()); // sTypoDescender
        os2[74..76].copy_from_slice(&800u16.to_be_bytes()); // usWinAscent
        os2[76..78].copy_from_slice(&200u16.to_be_bytes()); // usWinDescent
        sfnt.push(*b"OS/2", os2);

        // post (32 bytes, format 3.0)
        let mut post = vec![0u8; 32];
        post[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());
        sfnt.push(*b"post", post);

        // name: family (ID 1), style "Regular" (ID 2), PS name (ID 6)
        let records = [(1u16, family), (2u16, "Regular"), (6u16, family)];
        let mut strs = Vec::new();
        let mut rec_bytes = Vec::new();
        for (id, text) in records {
            let off = strs.len() as u16;
            for u in text.encode_utf16() {
                strs.extend_from_slice(&u.to_be_bytes());
            }
            let len = strs.len() as u16 - off;
            rec_bytes.extend_from_slice(&3u16.to_be_bytes()); // Windows
            rec_bytes.extend_from_slice(&1u16.to_be_bytes()); // Unicode BMP
            rec_bytes.extend_from_slice(&0x0409u16.to_be_bytes()); // en-US
            rec_bytes.extend_from_slice(&id.to_be_bytes());
            rec_bytes.extend_from_slice(&len.to_be_bytes());
            rec_bytes.extend_from_slice(&off.to_be_bytes());
        }
        let mut name = Vec::new();
        name.extend_from_slice(&0u16.to_be_bytes());
        name.extend_from_slice(&(records.len() as u16).to_be_bytes());
        name.extend_from_slice(&((6 + rec_bytes.len()) as u16).to_be_bytes());
        name.extend_from_slice(&rec_bytes);
        name.extend_from_slice(&strs);
        sfnt.push(*b"name", name);

        // cmap format 12 (supports astral emoji codepoints)
        let mut groups = Vec::new();
        for &(cp, gid) in mappings {
            groups.extend_from_slice(&cp.to_be_bytes());
            groups.extend_from_slice(&cp.to_be_bytes());
            groups.extend_from_slice(&u32::from(gid).to_be_bytes());
        }
        let mut cmap = Vec::new();
        cmap.extend_from_slice(&0u16.to_be_bytes()); // version
        cmap.extend_from_slice(&1u16.to_be_bytes()); // numTables
        cmap.extend_from_slice(&3u16.to_be_bytes()); // platformID = Windows
        cmap.extend_from_slice(&10u16.to_be_bytes()); // encodingID = Unicode full
        cmap.extend_from_slice(&12u32.to_be_bytes()); // offset
        let fmt12_len = 16 + groups.len() as u32;
        cmap.extend_from_slice(&12u16.to_be_bytes()); // format 12
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&fmt12_len.to_be_bytes());
        cmap.extend_from_slice(&0u32.to_be_bytes()); // language
        cmap.extend_from_slice(&(mappings.len() as u32).to_be_bytes());
        cmap.extend_from_slice(&groups);
        sfnt.push(*b"cmap", cmap);

        sfnt
    }

    fn build_colr_test_font() -> Vec<u8> {
        // Glyphs:
        // 0: .notdef
        // 1: 'A' (plain outline)
        // 2: COLRv0 emoji U+1F9E0 (base) -> layers 3 (red), 4 (semi-transparent blue)
        // 3: layer rect (100, 100, 700, 700)
        // 4: layer rect (300, 200, 900, 600)
        // 5: COLRv1 emoji U+1F9E1 (linear gradient + semi-transparent foreground overlay)
        let glyphs = vec![
            rect_glyf(50, 0, 500, 700),
            rect_glyf(100, 0, 600, 700),
            rect_glyf(100, 100, 900, 700),
            rect_glyf(100, 100, 700, 700),
            rect_glyf(300, 200, 900, 600),
            rect_glyf(100, 100, 900, 700),
        ];
        let mut sfnt = base_tables("PubcraftTestColrEmoji", &glyphs, &[(0x0041, 1), (0x1F9E0, 2), (0x1F9E1, 5)]);

        // CPAL v0: 4 entries in BGRA order
        // 0: red opaque (0, 0, 255, 255)
        // 1: blue 50% alpha (255, 40, 0, 128)
        // 2: green opaque (0, 200, 0, 255)
        // 3: yellow 70% alpha (0, 220, 255, 180)
        let palette: [[u8; 4]; 4] = [[0, 0, 255, 255], [255, 40, 0, 128], [0, 200, 0, 255], [0, 220, 255, 180]];
        let mut cpal = Vec::new();
        cpal.extend_from_slice(&0u16.to_be_bytes()); // version
        cpal.extend_from_slice(&(palette.len() as u16).to_be_bytes());
        cpal.extend_from_slice(&1u16.to_be_bytes()); // numPalettes
        cpal.extend_from_slice(&(palette.len() as u16).to_be_bytes()); // numColorRecords
        cpal.extend_from_slice(&14u32.to_be_bytes()); // colorRecordsArrayOffset
        cpal.extend_from_slice(&0u16.to_be_bytes()); // colorRecordIndices[0]
        for c in palette {
            cpal.extend_from_slice(&c);
        }
        sfnt.push(*b"CPAL", cpal);

        // COLR v1 table with v0 baseGlyphRecord for gid 2 and v1 BaseGlyphList for gid 5
        let mut colr = Vec::new();
        let base_records_off = 34u32;
        let layer_records_off = base_records_off + 6;
        let base_list_off = layer_records_off + 8;

        colr.extend_from_slice(&1u16.to_be_bytes()); // version = 1
        colr.extend_from_slice(&1u16.to_be_bytes()); // numBaseGlyphRecords = 1
        colr.extend_from_slice(&base_records_off.to_be_bytes());
        colr.extend_from_slice(&layer_records_off.to_be_bytes());
        colr.extend_from_slice(&2u16.to_be_bytes()); // numLayerRecords = 2
        colr.extend_from_slice(&base_list_off.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes()); // layerListOffset
        colr.extend_from_slice(&0u32.to_be_bytes()); // clipListOffset
        colr.extend_from_slice(&0u32.to_be_bytes()); // varIndexMapOffset
        colr.extend_from_slice(&0u32.to_be_bytes()); // itemVariationStoreOffset

        // BaseGlyphRecord for gid 2: firstLayer=0, numLayers=2
        colr.extend_from_slice(&2u16.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&2u16.to_be_bytes());
        // LayerRecords: gid 3 -> palette 0; gid 4 -> palette 1
        colr.extend_from_slice(&3u16.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&4u16.to_be_bytes());
        colr.extend_from_slice(&1u16.to_be_bytes());

        // BaseGlyphList for gid 5:
        // PaintComposite(SrcOver): backdrop = PaintGlyph(3, PaintLinearGradient), source = PaintGlyph(4, PaintSolid(0xFFFF, 0.5))
        let mut bgl = Vec::new();
        bgl.extend_from_slice(&1u32.to_be_bytes()); // numBaseGlyphPaintRecords
        bgl.extend_from_slice(&5u16.to_be_bytes()); // gid = 5
        bgl.extend_from_slice(&10u32.to_be_bytes()); // paintOffset relative to BaseGlyphList

        let push_u24 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&[(x >> 16) as u8, (x >> 8) as u8, x as u8]);
        // At bgl+10: PaintComposite (8 bytes): fmt=32, src_off=8, mode=3 (SrcOver), backdrop_off=20
        let composite_off = bgl.len() as u32;
        let src_off = composite_off + 8; // at bgl+18
        let src_solid_off = src_off + 6; // at bgl+24
        let backdrop_off = src_solid_off + 5; // at bgl+29
        let grad_off = backdrop_off + 6; // at bgl+35
        let colorline_off = grad_off + 16; // at bgl+51

        bgl.push(32); // PaintComposite
        push_u24(&mut bgl, src_off - composite_off);
        bgl.push(3); // SrcOver
        push_u24(&mut bgl, backdrop_off - composite_off);

        // src: PaintGlyph(gid 4) -> PaintSolid(0xFFFF, 0.5)
        bgl.push(10); // PaintGlyph
        push_u24(&mut bgl, src_solid_off - src_off);
        bgl.extend_from_slice(&4u16.to_be_bytes());
        // PaintSolid (5 bytes)
        bgl.push(2);
        bgl.extend_from_slice(&u16::MAX.to_be_bytes());
        bgl.extend_from_slice(&0x2000i16.to_be_bytes()); // 0.5

        // backdrop: PaintGlyph(gid 3) -> PaintLinearGradient
        bgl.push(10); // PaintGlyph
        push_u24(&mut bgl, grad_off - backdrop_off);
        bgl.extend_from_slice(&3u16.to_be_bytes());
        // PaintLinearGradient (16 bytes)
        bgl.push(4);
        push_u24(&mut bgl, colorline_off - grad_off);
        for v in [100i16, 100, 700, 700, 100, 700] {
            bgl.extend_from_slice(&v.to_be_bytes());
        }
        // ColorLine: extend=0 (Pad), numStops=2
        bgl.push(0);
        bgl.extend_from_slice(&2u16.to_be_bytes());
        // stop 0: 0.0, palette 2 (green), alpha 1.0
        bgl.extend_from_slice(&0i16.to_be_bytes());
        bgl.extend_from_slice(&2u16.to_be_bytes());
        bgl.extend_from_slice(&0x4000i16.to_be_bytes());
        // stop 1: 1.0, palette 3 (yellow 70%), alpha 1.0
        bgl.extend_from_slice(&0x4000i16.to_be_bytes());
        bgl.extend_from_slice(&3u16.to_be_bytes());
        bgl.extend_from_slice(&0x4000i16.to_be_bytes());

        colr.extend_from_slice(&bgl);
        sfnt.push(*b"COLR", colr);
        sfnt.build()
    }

    fn emoji_png() -> Vec<u8> {
        let img = RgbaImage::from_fn(64, 64, |x, y| {
            let dx = x as i32 - 32;
            let dy = y as i32 - 32;
            if dx * dx + dy * dy <= 24 * 24 {
                if x < 32 { image::Rgba([240, 60, 30, 255]) } else { image::Rgba([30, 180, 90, 140]) }
            } else {
                image::Rgba([0, 0, 0, 0])
            }
        });
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        png
    }

    fn build_cbdt_test_font() -> Vec<u8> {
        let png = emoji_png();
        let glyphs = vec![rect_glyf(50, 0, 500, 700), rect_glyf(0, 0, 1000, 800)];
        let mut sfnt = base_tables("PubcraftTestCbdtEmoji", &glyphs, &[(0x1F9E2, 1)]);

        // CBDT v3.0
        let mut cbdt = Vec::new();
        cbdt.extend_from_slice(&3u16.to_be_bytes());
        cbdt.extend_from_slice(&0u16.to_be_bytes());
        let glyph_data_off = cbdt.len() as u32;
        // Format 17: SmallGlyphMetrics (height=64, width=64, bearingX=4, bearingY=60, advance=64)
        cbdt.push(64);
        cbdt.push(64);
        cbdt.push(4i8 as u8);
        cbdt.push(60i8 as u8);
        cbdt.push(64);
        cbdt.extend_from_slice(&(png.len() as u32).to_be_bytes());
        cbdt.extend_from_slice(&png);
        let glyph_data_end = cbdt.len() as u32;
        sfnt.push(*b"CBDT", cbdt);

        // CBLC v3.0
        let mut cblc = Vec::new();
        cblc.extend_from_slice(&3u16.to_be_bytes());
        cblc.extend_from_slice(&0u16.to_be_bytes());
        cblc.extend_from_slice(&1u32.to_be_bytes()); // numSizes = 1
        // BitmapSize (48 bytes) starts at 8, IndexSubTableArray at 56
        let array_off = 56u32;
        let subtable_off = 8u32; // relative to array_off -> at 64
        let subtable_len = 8 + 8u32; // IndexSubTable1 header (8) + 2 offsets (8) = 16
        cblc.extend_from_slice(&array_off.to_be_bytes());
        cblc.extend_from_slice(&(8 + subtable_len).to_be_bytes()); // indexTablesSize
        cblc.extend_from_slice(&1u32.to_be_bytes()); // numberOfIndexSubTables
        cblc.extend_from_slice(&0u32.to_be_bytes()); // colorRef
        cblc.extend_from_slice(&[0u8; 24]); // hori + vert SbitLineMetrics
        cblc.extend_from_slice(&1u16.to_be_bytes()); // startGlyphIndex
        cblc.extend_from_slice(&1u16.to_be_bytes()); // endGlyphIndex
        cblc.push(64); // ppemX
        cblc.push(64); // ppemY
        cblc.push(32); // bitDepth
        cblc.push(1); // flags = horizontal
        // IndexSubTableArray (8 bytes)
        cblc.extend_from_slice(&1u16.to_be_bytes()); // firstGlyphIndex
        cblc.extend_from_slice(&1u16.to_be_bytes()); // lastGlyphIndex
        cblc.extend_from_slice(&subtable_off.to_be_bytes());
        // IndexSubTable1 (at 64)
        cblc.extend_from_slice(&1u16.to_be_bytes()); // indexFormat = 1
        cblc.extend_from_slice(&17u16.to_be_bytes()); // imageFormat = 17
        cblc.extend_from_slice(&glyph_data_off.to_be_bytes()); // imageDataOffset
        cblc.extend_from_slice(&0u32.to_be_bytes()); // glyph 1 start
        cblc.extend_from_slice(&(glyph_data_end - glyph_data_off).to_be_bytes()); // glyph 1 end
        sfnt.push(*b"CBLC", cblc);
        sfnt.build()
    }

    fn build_sbix_test_font() -> Vec<u8> {
        let png = emoji_png();
        let glyphs = vec![rect_glyf(50, 0, 500, 700), rect_glyf(0, 0, 1000, 800)];
        let mut sfnt = base_tables("PubcraftTestSbixEmoji", &glyphs, &[(0x1F9E3, 1)]);

        // sbix table
        let mut sbix = Vec::new();
        sbix.extend_from_slice(&1u16.to_be_bytes()); // version = 1
        sbix.extend_from_slice(&1u16.to_be_bytes()); // flags = 1
        sbix.extend_from_slice(&1u32.to_be_bytes()); // numStrikes = 1
        let strike_off = 12u32;
        sbix.extend_from_slice(&strike_off.to_be_bytes());
        // Strike at 12: ppem=64, ppi=72, 3 glyphDataOffsets (numGlyphs + 1 = 3)
        sbix.extend_from_slice(&64u16.to_be_bytes());
        sbix.extend_from_slice(&72u16.to_be_bytes());
        let g0_off = 4 + 3 * 4u32; // 16 relative to strike
        let g1_off = g0_off; // glyph 0 empty
        let g1_end = g1_off + 8 + png.len() as u32;
        sbix.extend_from_slice(&g0_off.to_be_bytes());
        sbix.extend_from_slice(&g1_off.to_be_bytes());
        sbix.extend_from_slice(&g1_end.to_be_bytes());
        // Glyph 1 data
        sbix.extend_from_slice(&0i16.to_be_bytes()); // originOffsetX
        sbix.extend_from_slice(&0i16.to_be_bytes()); // originOffsetY
        sbix.extend_from_slice(b"png ");
        sbix.extend_from_slice(&png);
        sfnt.push(*b"sbix", sbix);
        sfnt.build()
    }

    fn ensure_test_fonts() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let db = pubcraft_fonts::FontDb::global();
            db.add_font(build_colr_test_font());
            db.add_font(build_cbdt_test_font());
            db.add_font(build_sbix_test_font());
        });
    }

    fn find_rgb_traces(pdf: &[u8]) -> Vec<String> {
        use craft_pdf::cos::{Document, Object};

        let doc = Document::open(std::sync::Arc::new(pdf.to_vec())).expect("opens PDF");
        let mut hits = Vec::new();

        fn check_obj(doc: &Document, where_: &str, obj: &Object, hits: &mut Vec<String>, depth: usize) {
            if depth > 12 {
                return;
            }
            match obj {
                Object::Name(n) if n == b"DeviceRGB" => hits.push(format!("{where_}: /DeviceRGB")),
                Object::Array(arr) => {
                    if let Some(Object::Name(cs)) = arr.first()
                        && cs == b"ICCBased"
                        && let Some(r) = arr.get(1)
                        && let Object::Stream(st) = &*doc.resolve(r)
                        && st.dict.int(b"N") == Some(3)
                    {
                        hits.push(format!("{where_}: ICCBased N=3 (sRGB)"));
                    }
                    for (i, item) in arr.iter().enumerate() {
                        check_obj(doc, &format!("{where_}[{i}]"), item, hits, depth + 1);
                    }
                }
                Object::Dict(d) => {
                    for (k, v) in d.iter() {
                        if k == b"Parent" {
                            continue;
                        }
                        check_obj(doc, &format!("{where_}/{}", String::from_utf8_lossy(k)), v, hits, depth + 1);
                    }
                }
                _ => {}
            }
        }

        fn scan_stream_tokens(raw: &[u8]) -> Vec<String> {
            let mut found = Vec::new();
            let mut i = 0;
            let mut paren_depth = 0usize;
            while i < raw.len() {
                let b = raw[i];
                if paren_depth > 0 {
                    if b == b'\\' {
                        i += 2;
                        continue;
                    } else if b == b'(' {
                        paren_depth += 1;
                    } else if b == b')' {
                        paren_depth -= 1;
                    }
                    i += 1;
                    continue;
                }
                match b {
                    b'(' => {
                        paren_depth = 1;
                        i += 1;
                    }
                    b'%' => {
                        while i < raw.len() && raw[i] != b'\n' && raw[i] != b'\r' {
                            i += 1;
                        }
                    }
                    b'/' => {
                        let start = i;
                        i += 1;
                        while i < raw.len() && !raw[i].is_ascii_whitespace() && !b"()<>[]{}/%".contains(&raw[i]) {
                            i += 1;
                        }
                        if &raw[start..i] == b"/DeviceRGB" {
                            found.push("/DeviceRGB".into());
                        }
                    }
                    _ if b.is_ascii_alphabetic() => {
                        let start = i;
                        while i < raw.len() && raw[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        if matches!(&raw[start..i], b"rg" | b"RG") {
                            found.push(String::from_utf8_lossy(&raw[start..i]).into_owned());
                        }
                    }
                    _ => i += 1,
                }
            }
            found
        }

        for (r, obj) in doc.scan_objects() {
            let label = format!("obj {} {}", r.num, r.generation);
            match &*obj {
                Object::Stream(st) => {
                    check_obj(&doc, &label, &Object::Dict(st.dict.clone()), &mut hits, 0);
                    let is_content = st.dict.is_empty() || st.dict.name(b"Subtype").is_some_and(|s| s == b"Form") || st.dict.contains(b"Resources");
                    if is_content && let Ok(raw) = doc.decoding_view(st).decoded() {
                        for tok in scan_stream_tokens(&raw) {
                            hits.push(format!("{label} stream op: {tok}"));
                        }
                    }
                }
                other => check_obj(&doc, &label, other, &mut hits, 0),
            }
        }
        hits
    }

    fn emoji_doc(family: &str, text: &str, color: [u8; 4], bg: Option<[u8; 4]>) -> Publication {
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        d.pages[0].objects.clear();
        let mut objs = Vec::new();
        if let Some(bg_color) = bg {
            let mut r = d.new_shape("rect", [40.0, 40.0, 260.0, 140.0]);
            if let PubObjectKind::Shape(s) = &mut r.kind {
                (s.fill, s.stroke_width) = (bg_color, 0.0);
            }
            objs.push(r);
        }
        let mut tb = d.new_text_box([50.0, 50.0, 240.0, 120.0]);
        if let PubObjectKind::TextBox(t) = &mut tb.kind {
            t.text = text.into();
            t.rich.base.font = Some(family.into());
            t.font_size = 48.0;
            t.color = color;
        }
        objs.push(tb);
        for (i, o) in objs.iter_mut().enumerate() {
            o.id = 200 + i as u64;
        }
        d.pages[0].objects = objs;
        d
    }

    #[test]
    fn colr_emoji_converts_to_process_inks_with_transparency() {
        ensure_test_fonts();
        let doc = emoji_doc("PubcraftTestColrEmoji", "A\u{1F9E0}\u{1F9E1}", [20, 120, 210, 255], Some([240, 220, 80, 255]));
        for archive in [false, true] {
            let opts = PdfOptions { settings: PrintSettings { inks: InkMode::Process, ..Default::default() }, archive, ..Default::default() };
            let pdf = pdf::export_with(&doc, &opts).expect("exports CMYK PDF");
            let rgb = find_rgb_traces(&pdf);
            assert!(rgb.is_empty(), "archive={archive} residual RGB in CMYK COLR PDF: {rgb:?}");
        }
        let rgb_pdf = pdf_of(&doc, InkMode::Rgb);
        let cmyk_pdf = pdf_of(&doc, InkMode::Process);
        let rgb_img = &pages_of(&rgb_pdf)[0];
        let cmyk_img = &pages_of(&cmyk_pdf)[0];
        let diff = difference(rgb_img, cmyk_img);
        assert!(diff < 0.01, "COLR CMYK differs too much from RGB: {:.2}%", diff * 100.0);
        // Separations must succeed and distribute the emoji across process plates.
        let used = coverage(&cmyk_pdf, 0);
        assert!(names(&used).len() >= 3, "expected CMYK plates for COLR emoji: {used:?}");
        let sep_pdf = pdf::export_with(
            &doc,
            &PdfOptions { settings: PrintSettings { inks: InkMode::Process, separations: true, ..Default::default() }, ..Default::default() },
        )
        .expect("exports separations");
        assert!(page_total(&sep_pdf) >= 3);
        assert!(find_rgb_traces(&sep_pdf).is_empty(), "separations PDF leaked RGB");
    }

    #[test]
    fn colr_v1_radial_gradient_and_blend_convert_to_process_inks() {
        // Test COLRv1 PaintRadialGradient + PaintClipBox + PaintComposite(Multiply)
        let glyphs = vec![rect_glyf(50, 0, 500, 700), rect_glyf(100, 100, 900, 700), rect_glyf(150, 150, 850, 650), rect_glyf(250, 250, 750, 550)];
        let mut sfnt = base_tables("PubcraftTestColrRadial", &glyphs, &[(0x1F9E4, 1)]);
        let palette: [[u8; 4]; 3] = [[40, 200, 240, 255], [220, 40, 80, 200], [60, 180, 40, 180]];
        let mut cpal = Vec::new();
        cpal.extend_from_slice(&0u16.to_be_bytes());
        cpal.extend_from_slice(&(palette.len() as u16).to_be_bytes());
        cpal.extend_from_slice(&1u16.to_be_bytes());
        cpal.extend_from_slice(&(palette.len() as u16).to_be_bytes());
        cpal.extend_from_slice(&14u32.to_be_bytes());
        cpal.extend_from_slice(&0u16.to_be_bytes());
        for c in palette {
            cpal.extend_from_slice(&c);
        }
        sfnt.push(*b"CPAL", cpal);

        let mut colr = Vec::new();
        colr.extend_from_slice(&1u16.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&34u32.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());

        let mut bgl = Vec::new();
        bgl.extend_from_slice(&1u32.to_be_bytes());
        bgl.extend_from_slice(&1u16.to_be_bytes());
        bgl.extend_from_slice(&10u32.to_be_bytes());
        let push_u24 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&[(x >> 16) as u8, (x >> 8) as u8, x as u8]);
        // At bgl+10: PaintComposite(Multiply = 24)
        let comp = 10u32;
        let src = 18u32; // PaintGlyph(3)
        let src_solid = 24u32; // PaintSolid(2)
        let back = 29u32; // PaintGlyph(2)
        let rad = 35u32; // PaintRadialGradient
        let cline = 51u32;
        bgl.push(32);
        push_u24(&mut bgl, src - comp);
        bgl.push(24); // Multiply
        push_u24(&mut bgl, back - comp);

        bgl.push(10);
        push_u24(&mut bgl, src_solid - src);
        bgl.extend_from_slice(&3u16.to_be_bytes());

        bgl.push(2);
        bgl.extend_from_slice(&2u16.to_be_bytes());
        bgl.extend_from_slice(&0x4000i16.to_be_bytes());

        bgl.push(10);
        push_u24(&mut bgl, rad - back);
        bgl.extend_from_slice(&2u16.to_be_bytes());

        bgl.push(6); // PaintRadialGradient (16 bytes)
        push_u24(&mut bgl, cline - rad);
        bgl.extend_from_slice(&500i16.to_be_bytes());
        bgl.extend_from_slice(&400i16.to_be_bytes());
        bgl.extend_from_slice(&20u16.to_be_bytes());
        bgl.extend_from_slice(&500i16.to_be_bytes());
        bgl.extend_from_slice(&400i16.to_be_bytes());
        bgl.extend_from_slice(&320u16.to_be_bytes());

        bgl.push(0); // Pad
        bgl.extend_from_slice(&2u16.to_be_bytes());
        bgl.extend_from_slice(&0i16.to_be_bytes());
        bgl.extend_from_slice(&0u16.to_be_bytes());
        bgl.extend_from_slice(&0x4000i16.to_be_bytes());
        bgl.extend_from_slice(&0x4000i16.to_be_bytes());
        bgl.extend_from_slice(&1u16.to_be_bytes());
        bgl.extend_from_slice(&0x4000i16.to_be_bytes());

        colr.extend_from_slice(&bgl);
        sfnt.push(*b"COLR", colr);
        pubcraft_fonts::FontDb::global().add_font(sfnt.build());

        let doc = emoji_doc("PubcraftTestColrRadial", "\u{1F9E4}", [0, 0, 0, 220], Some([245, 240, 200, 255]));
        for archive in [false, true] {
            let opts = PdfOptions { settings: PrintSettings { inks: InkMode::Process, ..Default::default() }, archive, ..Default::default() };
            let pdf = pdf::export_with(&doc, &opts).expect("exports CMYK PDF");
            let rgb = find_rgb_traces(&pdf);
            assert!(rgb.is_empty(), "archive={archive} residual RGB: {rgb:?}");
        }
        let rgb_img = &pages_of(&pdf_of(&doc, InkMode::Rgb))[0];
        let cmyk_img = &pages_of(&pdf_of(&doc, InkMode::Process))[0];
        let diff = difference(rgb_img, cmyk_img);
        assert!(diff < 0.01, "COLRv1 radial/multiply CMYK differs too much from RGB: {:.2}%", diff * 100.0);
    }

    #[test]
    fn bitmap_emoji_cbdt_and_sbix_convert_to_process_inks_with_alpha() {
        ensure_test_fonts();
        for (family, ch) in [("PubcraftTestCbdtEmoji", "\u{1F9E2}"), ("PubcraftTestSbixEmoji", "\u{1F9E3}")] {
            let doc = emoji_doc(family, ch, [0, 0, 0, 255], Some([240, 230, 100, 255]));
            for archive in [false, true] {
                let opts = PdfOptions { settings: PrintSettings { inks: InkMode::Process, ..Default::default() }, archive, ..Default::default() };
                let pdf = pdf::export_with(&doc, &opts).expect("exports CMYK PDF");
                let rgb = find_rgb_traces(&pdf);
                assert!(rgb.is_empty(), "{family} archive={archive} residual RGB: {rgb:?}");

                // Verify at least one CMYK image with an SMask (alpha channel preserved).
                let cos = craft_pdf::cos::Document::open(std::sync::Arc::new(pdf.clone())).unwrap();
                let has_cmyk_smask_img = cos.scan_objects().any(|(_, obj)| {
                    if let craft_pdf::cos::Object::Stream(st) = &*obj
                        && st.dict.name(b"Subtype") == Some(b"Image")
                        && st.dict.contains(b"SMask")
                    {
                        let cs = st.dict.get(b"ColorSpace").map(|o| cos.resolve(o));
                        return match cs.as_deref() {
                            Some(craft_pdf::cos::Object::Name(n)) => n == b"DeviceCMYK",
                            Some(craft_pdf::cos::Object::Array(a)) => a.first().and_then(|o| o.as_name()) == Some(b"ICCBased"),
                            _ => false,
                        };
                    }
                    false
                });
                assert!(has_cmyk_smask_img, "{family} archive={archive} missing CMYK image with SMask");
            }
            let rgb_img = &pages_of(&pdf_of(&doc, InkMode::Rgb))[0];
            let cmyk_img = &pages_of(&pdf_of(&doc, InkMode::Process))[0];
            let diff = difference(rgb_img, cmyk_img);
            assert!(diff < 0.01, "{family} CMYK differs too much from RGB: {:.2}%", diff * 100.0);
        }
    }

    #[test]
    fn spot_and_process_and_spot_convert_color_emoji_without_rgb() {
        ensure_test_fonts();
        let spot = SpotInk { name: "Teal".into(), color: [0, 150, 140, 255] };
        let doc = emoji_doc("PubcraftTestColrEmoji", "\u{1F9E0}", [0, 150, 140, 200], None);
        for inks in [InkMode::ProcessAndSpot, InkMode::Spot] {
            let pdf = inked(&doc, inks, std::slice::from_ref(&spot), false);
            let rgb = find_rgb_traces(&pdf);
            assert!(rgb.is_empty(), "{inks:?} residual RGB: {rgb:?}");
            let used = coverage(&pdf, 0);
            assert!(!used.is_empty(), "{inks:?} produced no ink coverage");
        }
        let doc_bmp = emoji_doc("PubcraftTestCbdtEmoji", "\u{1F9E2}", [0, 0, 0, 255], None);
        let pdf_spot = inked(&doc_bmp, InkMode::Spot, &[spot], false);
        assert!(find_rgb_traces(&pdf_spot).is_empty(), "Spot bitmap emoji leaked RGB");
    }

    #[test]
    fn system_color_emoji_if_available_converts_without_rgb() {
        let db = pubcraft_fonts::FontDb::global();
        let base = db.face(pubcraft_fonts::DEFAULT_FAMILY, "Regular");
        let face = db.cascade(&['\u{1F600}'], &[base], "Regular");
        if !face.is_color() {
            return;
        }
        let doc = emoji_doc(&face.family, "\u{1F600}\u{1F3A8}", [0, 0, 0, 210], Some([235, 225, 170, 255]));
        let cmyk_pdf = pdf_of(&doc, InkMode::Process);
        let rgb = find_rgb_traces(&cmyk_pdf);
        assert!(rgb.is_empty(), "system color emoji ({}) residual RGB: {rgb:?}", face.family);
        let rgb_img = &pages_of(&pdf_of(&doc, InkMode::Rgb))[0];
        let cmyk_img = &pages_of(&cmyk_pdf)[0];
        let diff = difference(rgb_img, cmyk_img);
        assert!(diff < 0.02, "system emoji ({}) CMYK vs RGB differs by {:.2}%", face.family, diff * 100.0);
        let used = coverage(&cmyk_pdf, 0);
        assert!(names(&used).len() >= 3, "expected CMYK plates for system emoji: {used:?}");
    }
}

#[test]
fn border_art_designs_print_as_they_look() {
    let mut objects = Vec::new();
    let layouts: [([f32; 4], f32, Option<Rgba>); 8] = [
        ([36.0, 36.0, 160.0, 120.0], 16.0, Some([180, 130, 30, 255])),
        ([216.0, 36.0, 160.0, 120.0], 16.0, None),
        ([396.0, 36.0, 180.0, 120.0], 16.0, Some([160, 50, 50, 255])),
        ([36.0, 180.0, 260.0, 48.0], 12.0, Some([40, 120, 60, 255])),
        ([316.0, 180.0, 260.0, 64.0], 14.0, None),
        ([36.0, 270.0, 54.0, 220.0], 12.0, Some([180, 130, 30, 255])),
        ([114.0, 270.0, 220.0, 220.0], 18.0, Some([80, 110, 170, 255])),
        ([360.0, 270.0, 210.0, 150.0], 15.0, None),
    ];
    for ((_, id), (rect, size, second)) in BorderArt::DESIGNS.iter().zip(layouts) {
        let mut o = blocks::rectangle(rect, [0; 4], [0; 4], 0.0);
        o.props.border_art = Some(BorderArt { shape: (*id).to_owned(), size, color: [25, 45, 95, 255], second, pictures: None });
        objects.push(o);
    }
    let d = doc_with(objects);
    assert_matches(&d, "border-art-designs");
    let pdf = pdf::export(&d).expect("exports");
    assert!(pdf.starts_with(b"%PDF"));
    let pages = pages_of(&pdf);
    assert_eq!(pages.len(), 1);
    assert!(pages[0].pixels().any(|p| p.0 != [255, 255, 255, 255]));
}
