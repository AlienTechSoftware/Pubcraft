use super::*;
use crate::raster;

fn doc_with(objects: Vec<PubObject>) -> Publication {
    let mut d = Publication::from_template(TemplateKind::BlankLetter);
    d.pages[0].objects = objects;
    for (i, o) in d.pages[0].objects.iter_mut().enumerate() {
        if o.id == 0 {
            o.id = 100 + i as u64;
        }
    }
    d
}
fn pixel(d: &Publication, x: f32, y: f32) -> [u8; 4] {
    let s = Renderer::new(d, RenderOptions::default()).page(0);
    raster::to_image(&s, 72.0, Some([255; 4])).unwrap().get_pixel(x as u32, y as u32).0
}
const RED: Rgba = [255, 0, 0, 255];
const WHITE: Rgba = [255; 4];

fn red(preset: &str, rect: [f32; 4]) -> PubObject {
    let mut o = blocks::rectangle(rect, RED, [0; 4], 0.0);
    o.kind = PubObjectKind::Shape(blocks::shape(preset, RED, [0; 4], 0.0));
    o
}

#[test]
fn every_template_renders_with_ink_on_it() {
    for t in TemplateKind::ALL {
        let d = Publication::from_template(t);
        for p in 0..d.pages.len() {
            let s = Renderer::new(&d, RenderOptions::default()).page(p);
            let img = raster::to_image(&s, 36.0, Some(WHITE)).unwrap();
            let ink = img.pixels().filter(|p| p.0 != WHITE).count();
            let blank = matches!(t, TemplateKind::BlankLetter | TemplateKind::BlankLetterLandscape | TemplateKind::BlankA4);
            assert_eq!(ink == 0, blank, "{t:?} page {p}");
        }
    }
}

#[test]
fn shapes_take_their_own_outline() {
    let d = doc_with(vec![red("heart", [100.0, 100.0, 100.0, 100.0])]);
    assert_eq!(pixel(&d, 150.0, 150.0), RED);
    assert_eq!(pixel(&d, 102.0, 198.0), WHITE, "the corner is outside a heart");
}

#[test]
fn every_autoshape_draws_something() {
    for info in preset::CATALOG {
        let mut o = red(info.name, [10.0, 10.0, 80.0, 60.0]);
        if let PubObjectKind::Shape(s) = &mut o.kind {
            (s.stroke, s.stroke_width) = ([0, 0, 0, 255], 1.0);
        }
        let d = doc_with(vec![o]);
        let s = Renderer::new(&d, RenderOptions::default()).page(0);
        assert!(raster::bounds(&s.nodes, Affine::IDENTITY).is_some_and(|b| b.width() > 1.0), "{}", info.name);
    }
}

#[test]
fn rotation_turns_about_the_middle() {
    let mut o = red("rect", [100.0, 140.0, 100.0, 20.0]);
    o.rotation_deg = 90.0;
    let d = doc_with(vec![o.clone()]);
    assert_eq!(pixel(&d, 150.0, 110.0), RED);
    assert_eq!(pixel(&d, 110.0, 150.0), WHITE);
    let b = object_bounds(&o);
    assert!((b[0] - 140.0).abs() < 0.01 && (b[3] - 100.0).abs() < 0.01);
}

#[test]
fn flipping_mirrors_shapes_but_not_their_text() {
    let mut o = red("rtTriangle", [100.0, 100.0, 100.0, 100.0]);
    if let PubObjectKind::Shape(s) = &mut o.kind {
        s.style.text = Some(Box::new(TextBoxData { text: "Go".into(), ..Default::default() }));
    }
    let d = doc_with(vec![o.clone()]);
    assert_eq!((pixel(&d, 105.0, 120.0), pixel(&d, 195.0, 120.0)), (RED, WHITE));
    o.props.flip_h = true;
    let d = doc_with(vec![o]);
    assert_eq!((pixel(&d, 105.0, 120.0), pixel(&d, 195.0, 120.0)), (WHITE, RED));
    let s = Renderer::new(&d, RenderOptions::default()).page(0);
    assert_eq!(s.texts(), ["Go"], "text stays readable: it is outside the mirrored group");
}

#[test]
fn opacity_shadow_and_hidden_objects() {
    let mut o = red("rect", [100.0, 100.0, 50.0, 50.0]);
    o.opacity = 0.5;
    let [r, g, ..] = pixel(&doc_with(vec![o.clone()]), 120.0, 120.0);
    assert!(r == 255 && (126..=129).contains(&g));
    o.opacity = 1.0;
    o.props.shadow = Some(Shadow::of([0, 0, 0, 255], 20.0, 20.0, 0.0));
    assert_eq!(pixel(&doc_with(vec![o.clone()]), 165.0, 165.0), [0, 0, 0, 255]);
    o.visible = false;
    assert_eq!(pixel(&doc_with(vec![o]), 120.0, 120.0), WHITE);
}

fn boxed(id: u64, rect: [f32; 4], text: &str) -> PubObject {
    let mut o = blocks::label(rect, text, 12.0, [0, 0, 0, 255], TextAlign::Left, VAlign::Top);
    o.id = id;
    o
}
fn tb(o: &mut PubObject) -> &mut TextBoxData {
    match &mut o.kind {
        PubObjectKind::TextBox(t) => t,
        _ => panic!("not a text box"),
    }
}

#[test]
fn linked_boxes_share_one_story() {
    let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu";
    let mut a = boxed(1, [0.0, 0.0, 70.0, 30.0], words);
    let mut b = boxed(2, [200.0, 0.0, 70.0, 400.0], "");
    tb(&mut a).linked_next = Some(2);
    tb(&mut b).linked_prev = Some(1);
    let d = doc_with(vec![a, b]);
    let r = Renderer::new(&d, RenderOptions::default());
    let c = r.chain(2).unwrap();
    assert_eq!(c.boxes, [1, 2]);
    assert!(c.layout.overflow.is_none());
    let second = c.layout.frame_range(1).unwrap();
    assert!(second.start > 0 && second.end == words.len());
    assert!(r.page(0).texts().join(" ").contains("lambda"));
}

#[test]
fn links_that_loop_or_dangle_do_no_harm() {
    let mut a = boxed(1, [0.0, 0.0, 70.0, 30.0], "one");
    let mut b = boxed(2, [0.0, 50.0, 70.0, 30.0], "two");
    tb(&mut a).linked_next = Some(2);
    tb(&mut a).linked_prev = Some(2);
    tb(&mut b).linked_next = Some(1);
    tb(&mut b).linked_prev = Some(1);
    let mut c = boxed(3, [0.0, 90.0, 70.0, 30.0], "three");
    tb(&mut c).linked_next = Some(999);
    let d = doc_with(vec![a, b, c]);
    let t = Renderer::new(&d, RenderOptions::default()).page(0).texts().concat();
    assert!(t.contains("three"), "{t}");
}

#[test]
fn text_wraps_only_around_objects_in_front() {
    let long = "word ".repeat(200);
    let text = boxed(1, [0.0, 0.0, 300.0, 300.0], &long);
    let mut block = red("rect", [100.0, 20.0, 100.0, 100.0]);
    block.id = 2;
    block.props.wrap = WrapMode::Square;
    let lines = |d: &Publication| {
        let r = Renderer::new(d, RenderOptions::default());
        let i = d.pages[0].objects.iter().position(|o| o.id == 1).unwrap();
        r.box_layout(&d.pages[0].objects[i], 0, &d.pages[0].objects[i + 1..]).unwrap().0.layout.lines.len()
    };
    let front = lines(&doc_with(vec![text.clone(), block.clone()]));
    let behind = lines(&doc_with(vec![block.clone(), text.clone()]));
    assert!(front > behind);
    block.props.wrap = WrapMode::None;
    assert_eq!(lines(&doc_with(vec![text, block])), behind);
}

#[test]
fn page_numbers_come_out_on_every_page() {
    let mut d = Publication::from_template(TemplateKind::BlankLetter);
    d.masters[0].show_page_number = true;
    d.masters[0].header_text = "Head".into();
    d.add_blank_page(0);
    d.add_blank_page(1);
    let r = Renderer::new(&d, RenderOptions::default());
    for p in 0..3 {
        let t = r.page(p).texts().concat();
        assert!(t.contains("Head") && t.contains(&format!("Page {}", p + 1)), "{t}");
    }
    d.pages[1].hide_master = true;
    d.pages[2].section = Some(PageSection { start: 4, style: NumberStyle::LowerRoman, goes_on: false });
    let r = Renderer::new(&d, RenderOptions::default());
    assert!(r.page(1).texts().is_empty());
    assert!(r.page(2).texts().concat().contains("Page iv"));
}

#[test]
fn merged_cells_cover_their_neighbours() {
    let mut t = blocks::calendar_table(
        2026,
        1,
        &BuildingBlockData {
            block_kind: BuildingBlockKind::BadgeRibbon,
            title: String::new(),
            body: String::new(),
            accent: RED,
            background: WHITE,
            text_color: RED,
            locale: None,
        },
    );
    t.layout.merges.push(CellMerge { row: 0, col: 0, rows: 1, cols: 3 });
    assert_eq!(cell_extent(&t, 0, 0, t.rows, t.cols), Some((1, 3)));
    assert_eq!(cell_extent(&t, 0, 2, t.rows, t.cols), None);
    t.cells[0][0] = "Wide".into();
    let mut o = red("rect", [0.0, 0.0, 300.0, 200.0]);
    o.kind = PubObjectKind::Table(t);
    let text = Renderer::new(&doc_with(vec![o]), RenderOptions::default()).page(0).texts().concat();
    assert!(text.contains("Wide") && !text.contains("Mon"), "{text}");
}

#[test]
fn table_tracks_follow_their_shares() {
    let mut t = blocks::calendar_table(
        2026,
        1,
        &BuildingBlockData {
            block_kind: BuildingBlockKind::BadgeRibbon,
            title: String::new(),
            body: String::new(),
            accent: RED,
            background: WHITE,
            text_color: RED,
            locale: None,
        },
    );
    t.cols = 2;
    t.layout.col_widths = vec![3.0, 1.0];
    let (xs, _) = table_grid(&t, 100.0, 50.0);
    assert_eq!(xs, [0.0, 75.0, 100.0]);
    t.layout.col_widths = vec![f32::NAN, -1.0];
    assert_eq!(table_grid(&t, 100.0, 50.0).0, [0.0, 50.0, 100.0], "nonsense shares count as equal");
}

fn art(text: &str, warp: &str) -> PubObject {
    let mut o = red("rect", [50.0, 50.0, 300.0, 120.0]);
    o.kind = PubObjectKind::WordArt(WordArtData {
        text: text.into(),
        font_size: 36.0,
        fill: RED,
        outline: [0, 0, 0, 255],
        shadow_color: [0, 0, 0, 80],
        wave: false,
        style: WordArtStyle { warp: warp.into(), ..Default::default() },
    });
    o
}

#[test]
fn every_wordart_warp_fills_its_box() {
    for w in warp::CATALOG {
        let d = doc_with(vec![art("Grand Opening", w.id)]);
        let s = Renderer::new(&d, RenderOptions::default()).page(0);
        let b = raster::bounds(&s.nodes, Affine::IDENTITY).unwrap_or_else(|| panic!("{} draws nothing", w.id));
        assert!(b.width() > 60.0 && b.height() > 30.0, "{} {b:?}", w.id);
    }
    let plain = Renderer::new(&doc_with(vec![art("Hi", "textPlain")]), RenderOptions::default()).page(0);
    let b = raster::bounds(&plain.nodes, Affine::IDENTITY).unwrap();
    assert!((b.width() - 300.0).abs() < 6.0 && (b.height() - 120.0).abs() < 6.0, "plain WordArt stretches to the box: {b:?}");
}

#[test]
fn empty_picture_frames_show_on_screen_only() {
    let mut o = red("rect", [50.0, 50.0, 100.0, 100.0]);
    o.kind = PubObjectKind::Picture(PictureData {
        title: String::new(),
        caption: String::new(),
        art: PlaceholderArt::Empty,
        tint: RED,
        border_color: [0; 4],
        border_width: 0.0,
        show_caption: false,
        image_png: None,
        credit: None,
        field: None,
        edit: PictureEdit::default(),
    });
    let d = doc_with(vec![o]);
    assert_eq!(Renderer::new(&d, RenderOptions::default()).page(0).nodes.len(), 0);
    let on = RenderOptions { on_screen: true, ..Default::default() };
    assert_eq!(Renderer::new(&d, on).page(0).nodes.len(), 1);
}

#[test]
fn nonsense_geometry_is_skipped() {
    let mut a = red("star5", [f32::NAN, 0.0, 10.0, 10.0]);
    a.rotation_deg = f32::INFINITY;
    let b = red("gear9", [0.0, 0.0, -5.0, 10.0]);
    let mut c = art("x", "textWave1");
    c.rect_pt = [10.0, 10.0, 0.0, 0.0];
    let d = doc_with(vec![a, b, c]);
    let _ = raster::to_image(&Renderer::new(&d, RenderOptions::default()).page(0), 72.0, None);
}

#[test]
fn objects_of_any_size_draw_without_trouble() {
    for kind in TemplateKind::ALL {
        for (w, h) in [(0.0, 0.0), (0.5, 400.0), (400.0, 0.5), (5.0, 5.0), (11.0, 3.0), (9_000.0, 9_000.0)] {
            let mut d = Publication::from_template(kind);
            for o in d.pages.iter_mut().flat_map(|p| &mut p.objects) {
                (o.rect_pt[2], o.rect_pt[3]) = (w, h);
                o.rotation_deg = 33.0;
            }
            for i in 0..d.pages.len() {
                let scene = Renderer::new(&d, RenderOptions::default()).page(i);
                let _ = crate::raster::to_image(&scene, 20.0, Some([255; 4]));
            }
        }
    }
}

#[test]
fn a_picture_fills_the_page_and_its_bleed() {
    // Twice as wide as high: red on the left, green in the middle half, blue on the right.
    let px = image::RgbaImage::from_fn(80, 40, |x, _| {
        image::Rgba(if x < 20 {
            [255, 0, 0, 255]
        } else if x < 60 {
            [0, 255, 0, 255]
        } else {
            [0, 0, 255, 255]
        })
    });
    let mut file = std::io::Cursor::new(Vec::new());
    px.write_to(&mut file, image::ImageFormat::Png).unwrap();
    let image = ImageBytes::new(file.into_inner());
    let mut d = Publication::from_template(TemplateKind::BlankLetter);
    let at = |d: &Publication, x: u32| {
        let r = Renderer::new(d, RenderOptions::default());
        crate::raster::to_image(&r.page(0), 36.0, Some([255; 4])).unwrap().get_pixel(x, 100).0
    };
    d.set_background(PageBackground::default(), Some(FillStyle::picture(image.clone(), false)));
    assert_eq!([at(&d, 5), at(&d, 150), at(&d, 300)], [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]], "stretched");
    d.set_background(PageBackground::default(), Some(FillStyle::cover(image.clone())));
    assert_eq!([at(&d, 5), at(&d, 150), at(&d, 300)], [[0, 255, 0, 255]; 3], "its proportions are kept, so its sides are cut off");

    // On the master it is behind every page that has nothing of its own.
    d.set_background(PageBackground::default(), None);
    assert_eq!(at(&d, 150), [255; 4]);
    d.editing_master = true;
    d.set_background(PageBackground::default(), Some(FillStyle::cover(image.clone())));
    d.editing_master = false;
    assert_eq!(at(&d, 150), [0, 255, 0, 255]);
    d.pages[0].background = PageBackground::Solid([9, 9, 9, 255]);
    assert_eq!(at(&d, 150), [9, 9, 9, 255]);

    d.set_background(PageBackground::default(), Some(FillStyle::picture(image.clone(), false)));
    for (tile, fill) in [(false, FillStyle::picture(image.clone(), false)), (true, FillStyle::picture(image, true))] {
        d.set_background(PageBackground::default(), Some(fill));
        let settings = PrintSettings { bleed: 18.0, ..Default::default() };
        let plan = crate::sheets::plan(&d, &settings, &crate::sheets::jobs(&d, None, false));
        let sheet = crate::sheets::SheetRenderer::new(&d, settings, RenderOptions::default()).sheet(&plan[0]);
        let map = crate::raster::to_image(&sheet, 36.0, Some([255; 4])).unwrap();
        let (w, h) = map.dimensions();
        for (x, y) in [(1, 1), (w - 2, h - 2), (1, h / 2), (w / 2, 1)] {
            assert_ne!(map.get_pixel(x, y).0, [255; 4], "paper shows at {x}, {y} of {w} by {h}, tile {tile}");
        }
    }
}
