//! Microsoft Publisher's own files open as what they show in Publisher.
//!
//! The files in `fixtures/pub` were made with Publisher for these tests and stripped of everything
//! Pubcraft does not read; `docs/pub-format.md` says what is known of the format.

use std::path::PathBuf;

use pubcraft_core::model::*;
use pubcraft_core::{raster, render, store};

const FILES: [&str; 10] = ["words", "linked", "shapes", "table", "merged", "pages", "typography", "looks", "backgrounds", "hyphenation"];

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pub").join(format!("{name}.pub"))
}

fn open(name: &str) -> Publication {
    store::open(&path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn text_boxes(doc: &Publication) -> Vec<(&PubObject, &TextBoxData)> {
    let all = doc.pages.iter().flat_map(|p| &p.objects);
    all.filter_map(|o| if let PubObjectKind::TextBox(t) = &o.kind { Some((o, t)) } else { None }).collect()
}

fn tables(doc: &Publication) -> Vec<&TableData> {
    let all = doc.pages.iter().flat_map(|p| &p.objects);
    all.filter_map(|o| if let PubObjectKind::Table(t) = &o.kind { Some(t) } else { None }).collect()
}

fn named<'a>(doc: &'a Publication, name: &str) -> &'a PubObject {
    doc.pages.iter().flat_map(|p| &p.objects).find(|o| o.name == name).unwrap_or_else(|| panic!("there is no {name}"))
}

fn shape<'a>(doc: &'a Publication, name: &str) -> &'a ShapeData {
    match &named(doc, name).kind {
        PubObjectKind::Shape(s) => s,
        k => panic!("{name} is a {}", k.type_name()),
    }
}

/// How the first letter of `words` looks.
fn look(t: &TextBoxData, words: &str) -> CharPatch {
    t.rich.patch_at(t.text.find(words).unwrap_or_else(|| panic!("{words:?} is not in {:?}", t.text)))
}

#[test]
fn words_come_with_their_looks() {
    let doc = open("words");
    assert_eq!(doc.page_size.size_pt(), [612.0, 792.0]);
    let boxes = text_boxes(&doc);
    let first = boxes[0];
    assert_eq!(first.0.rect_pt, [72.0, 72.0, 200.0, 150.0]);
    assert!(first.1.text.starts_with("Plain line\nBold red 20\nItalic Arial\n"), "{}", first.1.text);

    let red = look(first.1, "Bold red");
    assert_eq!((red.bold, red.size, red.color), (Some(true), Some(20.0), Some([255, 0, 0, 255])));
    let arial = look(first.1, "Italic");
    assert_eq!((arial.italic, arial.font.as_deref()), (Some(true), Some("Arial")));
    assert_eq!(look(first.1, "Underline").underline, Some(true));
    assert_eq!(look(first.1, "2O").baseline, Some(Baseline::Subscript));
}

#[test]
fn lists_links_and_fields_are_kept() {
    let doc = open("words");
    let boxes = text_boxes(&doc);
    let lists: Vec<ListKind> = (0..5).map(|i| boxes[2].1.rich.para(i).list.or(boxes[2].1.rich.base_para.list).unwrap_or_default()).collect();
    assert!(matches!(lists[0], ListKind::Bullet(BulletStyle::Disc)), "{lists:?}");
    assert_eq!(lists[2], ListKind::Number(NumberStyle::Decimal));
    assert_eq!(lists[4], ListKind::Number(NumberStyle::LowerAlpha));
    let visit = boxes.iter().find(|b| b.1.text.starts_with("Visit")).unwrap().1;
    assert_eq!(look(visit, "site").link.as_deref(), Some("https://example.org/a"));
    assert_eq!(look(visit, "Visit").link, None);
    assert!(boxes.iter().any(|b| b.1.text.contains("<<Page Number>>")));
}

#[test]
fn a_story_runs_on_through_linked_boxes() {
    let doc = open("linked");
    let boxes = text_boxes(&doc);
    let (from, t) = boxes.iter().find(|b| b.1.linked_next.is_some()).expect("one box is linked to another");
    assert!(!t.text.is_empty());
    let next = t.linked_next.unwrap();
    let (_, to) = boxes.iter().find(|b| b.0.id == next).unwrap();
    assert_eq!((to.linked_prev, to.text.as_str()), (Some(from.id), ""));
}

#[test]
fn hyphenation_is_kept_for_each_publisher_story() {
    let doc = open("hyphenation");
    let mut boxes = text_boxes(&doc);
    boxes.sort_by(|a, b| a.0.rect_pt[1].total_cmp(&b.0.rect_pt[1]));
    assert_eq!(boxes.iter().map(|(_, t)| t.hyphenate).collect::<Vec<_>>(), [true, false, true]);
    let drawn = boxes
        .iter()
        .map(|(object, text)| {
            use pubcraft_core::layout::{Frame, Story, flow};
            let frame = Frame::of_object(&doc, object, text);
            let layout = flow(&Story::of_box(text), &[frame], text.rich.drop_cap.as_ref());
            layout.lines.iter().flat_map(|line| &line.runs).any(|run| run.text == "\u{ad}")
        })
        .collect::<Vec<_>>();
    assert_eq!(drawn, [true, false, true]);
}

#[test]
fn shapes_have_their_form_colour_and_line() {
    let doc = open("shapes");
    assert_eq!(shape(&doc, "Auto1").fill, [0, 0x78, 0xc8, 255]);
    assert_eq!(named(&doc, "Auto1").rect_pt, [40.0, 40.0, 90.0, 60.0]);
    assert!(matches!(shape(&doc, "GradH").style.fill, Some(FillStyle::Linear { .. })) || named(&doc, "GradH").props.fill.is_some());
    assert_eq!(shape(&doc, "HalfGreen").fill[3], 128, "half of it can be seen through");
    assert!(named(&doc, "HalfGreen").rotation_deg > 1.0);
    let plain = shape(&doc, "DashNoFill");
    assert_eq!((plain.fill[3], plain.stroke, plain.stroke_width), (0, [128, 0, 128, 255], 4.0));
    assert_eq!(plain.style.dash, DashKind::Dash);
    assert!(named(&doc, "ShadowOval").props.shadow.is_some());
    assert!(named(&doc, "BackLine").props.flip_h != named(&doc, "ArrowLine").props.flip_h);
}

#[test]
fn groups_stay_together_and_word_art_stays_word_art() {
    let doc = open("shapes");
    let group = named(&doc, "G1").group_id.expect("it is in a group");
    assert_eq!(named(&doc, "G2").group_id, Some(group));
    assert_ne!(named(&doc, "H1").group_id, Some(group));
    let PubObjectKind::WordArt(w) = &named(&doc, "WA").kind else { panic!() };
    assert_eq!(w.text, "WordArt!");
    assert_eq!(w.fill, [255; 4], "what a shape does not say is as the format has it, and that is white");
}

#[test]
fn tables_keep_cells_sizes_and_merges() {
    let doc = open("table");
    let t = tables(&doc);
    assert_eq!((t[0].rows, t[0].cols), (4, 3));
    assert_eq!(t[0].cells[0], ["r1 c1", "r1 c2", "r1 c3"]);
    assert_eq!(t[0].cells[1][1], "two\nlines");
    assert_eq!(t[0].cells[2][0], "r3 c1 r3 c2");
    assert!(t[0].layout.merges.iter().any(|m| (m.row, m.col, m.cols) == (2, 0, 2)));
    assert_eq!((t[0].layout.col_widths.len(), t[0].layout.row_heights.len()), (3, 4));
    assert_eq!(t[1].cells[0][0], "styled");
}

#[test]
fn words_stay_in_their_cell_when_those_before_it_are_empty() {
    let doc = open("merged");
    let t = tables(&doc)[0];
    let found: Vec<(usize, usize, &str)> = t
        .cells
        .iter()
        .enumerate()
        .flat_map(|(r, row)| row.iter().enumerate().map(move |(c, x)| (r, c, x.as_str())))
        .filter(|x| !x.2.is_empty())
        .collect();
    assert_eq!(found, [(0, 2, "big"), (2, 1, "mixed words")]);
}

/// The text box called `name`.
fn words<'a>(doc: &'a Publication, name: &str) -> &'a TextBoxData {
    match &named(doc, name).kind {
        PubObjectKind::TextBox(t) => t,
        other => panic!("{name} is a {}", other.type_name()),
    }
}

#[test]
fn every_underline_and_letter_form_is_read() {
    let doc = open("typography");
    let t = words(&doc, "lines");
    let style = |i: usize| {
        let p = look(t, t.text.lines().nth(i).unwrap());
        p.underline_style.or(t.rich.base.underline_style).unwrap_or_default()
    };
    let all: Vec<UnderlineStyle> = (0..17).map(style).collect();
    assert_eq!(all[..4], [UnderlineStyle::Single, UnderlineStyle::Words, UnderlineStyle::Double, UnderlineStyle::Dotted]);
    let mut different = all.clone();
    different.dedup();
    assert_eq!(different.len(), 17, "{all:?}");

    let t = words(&doc, "letters");
    let at = |i: usize| look(t, &format!("letters {i}"));
    assert_eq!((at(1).ligatures.or(t.rich.base.ligatures), at(2).ligatures), (Some(Ligatures::Discretionary), Some(Ligatures::All)));
    assert_eq!(at(3).figures, Some(Figures::ProportionalLining));
    assert_eq!((at(5).swash, at(6).style_set, at(7).alternates), (Some(true), Some(4), Some(true)));
    assert_eq!(at(9).lang.as_deref(), Some("de"));
    assert!(at(8).tracking.unwrap() > 2.0);
}

#[test]
fn every_list_and_paragraph_setting_is_read() {
    let doc = open("typography");
    let t = words(&doc, "lists");
    let para = |i: usize| t.rich.base_para.merged(&t.rich.para(i - 1));
    use NumberEnd::*;
    let ends: Vec<_> = (1..=8).map(|i| para(i).number_end.unwrap_or_default()).collect();
    assert_eq!(ends, [Paren, Parens, Period, Plain, Square, Colon, DoubleSquare, Hyphens]);
    assert_eq!(para(9).list, Some(ListKind::Bullet(BulletStyle::Own('\u{1f56e}'))));
    assert_eq!(para(9).bullet_scale, Some(2.0));
    assert_eq!(para(10).list, Some(ListKind::Bullet(BulletStyle::Star)));
    assert!((para(10).list_indent.unwrap() - 40.0).abs() < 0.1);
    let p = para(11);
    assert_eq!((p.keep_next, p.keep_lines, p.widows), (Some(true), Some(true), Some(true)));
    assert_eq!(para(12).next_box, Some(true));
    assert_eq!(para(13).on_baselines, Some(true));
}

#[test]
fn a_drop_capital_keeps_its_own_look() {
    let doc = open("typography");
    let dc = words(&doc, "cap").rich.drop_cap.clone().unwrap();
    assert_eq!((dc.lines, dc.letters, dc.raised), (4, 2, 1));
    assert_eq!((dc.font.as_deref(), dc.bold, dc.color), (Some("Arial"), Some(true), Some([255, 0, 0, 255])));
}

#[test]
fn cells_keep_mixed_looks_and_the_line_across() {
    let doc = open("typography");
    let t = tables(&doc)[0];
    let style = |r, c| &t.layout.cells.iter().find(|x| (x.0, x.1) == (r, c)).unwrap().2;
    let spans = &style(0, 0).spans;
    assert!(spans.iter().any(|s| (s.start, s.end, s.fmt.bold) == (6, 10, Some(true))), "{spans:?}");
    assert!(spans.iter().any(|s| (s.start, s.fmt.color) == (15, Some([255, 0, 0, 255]))));
    assert_eq!(style(1, 0).diagonals, [false, true]);
    assert_eq!(style(1, 0).diagonal, Some(([255, 0, 0, 255], 2.0)));
}

#[test]
fn objects_in_text_stay_at_their_letter() {
    let doc = open("typography");
    for (i, place) in [InlinePlace::Line, InlinePlace::Left, InlinePlace::Right].into_iter().enumerate() {
        let t = words(&doc, &format!("in{i}"));
        let at = t.text.find(OBJECT).unwrap();
        assert_eq!(at, 9);
        let o = t.rich.patch_at(at).object.unwrap();
        assert_eq!((o.place, o.size(), o.object.name.as_str()), (place, [40.0, 30.0], format!("oval{i}").as_str()));
        assert!(doc.pages[0].objects.iter().all(|x| x.name != o.object.name), "and nowhere else");
    }
}

#[test]
fn text_wraps_on_the_sides_the_file_says() {
    let doc = open("typography");
    let side = |n: &str| (named(&doc, n).props.wrap, named(&doc, n).props.wrap_side);
    for (n, s) in ["side0", "side1", "side2", "side3"].into_iter().zip([WrapSide::Both, WrapSide::Left, WrapSide::Right, WrapSide::Largest]) {
        assert_eq!(side(n), (WrapMode::Square, s));
    }
    assert_eq!(side("side4").0, WrapMode::TopAndBottom);
    assert_eq!((side("type2").0, side("type3").0), (WrapMode::Tight, WrapMode::Through));
}

#[test]
fn pages_pictures_and_masters_are_there() {
    let doc = open("pages");
    assert_eq!(doc.pages.len(), 3);
    assert_eq!(doc.masters[0].objects.len(), 1);
    let texts: Vec<&str> = doc
        .pages
        .iter()
        .map(|p| p.objects.iter().find_map(|o| if let PubObjectKind::TextBox(t) = &o.kind { Some(t.text.as_str()) } else { None }).unwrap_or(""))
        .collect();
    assert_eq!(texts, ["", "On page two", "On page three"]);
    let PubObjectKind::Picture(p) = &named(&doc, "Pic").kind else { panic!() };
    assert!(p.image_png.as_ref().is_some_and(|b| b.starts_with(b"\x89PNG")));
    let turned = named(&doc, "Turned");
    assert_eq!((turned.rotation_deg, turned.props.alt_text.as_str()), (20.0, "four colours"));
}

#[test]
fn a_publisher_file_is_never_written_over() {
    let mut doc = open("words");
    assert_eq!((doc.file_path.as_deref(), doc.title.as_str(), doc.dirty), (None, "words", false));
    let to = std::env::temp_dir().join(format!("pubcraft-{}.pub", std::process::id()));
    assert!(store::save(&mut doc, &to).unwrap_err().contains(".pubx"));
    assert!(!to.exists());
}

#[test]
fn opened_files_draw_and_survive_saving() {
    for name in FILES {
        let doc = open(name);
        let again = store::from_bytes(&store::to_bytes(&doc).unwrap()).unwrap();
        assert_eq!(again.pages, doc.pages, "{name} changed when it was saved");
        let r = render::Renderer::new(&doc, render::RenderOptions::default());
        for p in 0..doc.pages.len() {
            let img = raster::to_image(&r.page(p), 36.0, Some([255; 4])).unwrap();
            assert!(p > 0 || img.pixels().any(|p| p.0 != [255; 4]), "page {p} of {name} is empty");
        }
    }
}

#[test]
fn other_files_are_turned_down_with_a_reason() {
    let bytes = std::fs::read(path("words")).unwrap();
    // An older Publisher has another number at the start of its contents.
    let at = bytes.windows(4).position(|w| w == [0xe8, 0xac, 0x2c, 0]).unwrap();
    let mut old = bytes.clone();
    old[at + 2] = 0x22;
    assert!(store::from_bytes(&old).unwrap_err().contains("Publisher 2000 or older"));
    // The same kind of file holds the old documents of other programs.
    let name: Vec<u8> = "Contents".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = bytes.windows(name.len()).position(|w| w == name).unwrap();
    let mut other = bytes;
    other[at] = b'K';
    assert!(store::from_bytes(&other).unwrap_err().contains("not a Microsoft Publisher publication"));
}

/// Damaged files are read as far as they go or turned down, and never bring the program down.
#[test]
fn damaged_files_do_no_harm() {
    for name in FILES {
        let bytes = std::fs::read(path(name)).unwrap();
        for part in 1..24 {
            let _ = store::from_bytes(&bytes[..bytes.len() * part / 24]);
        }
        // A fixed sequence, so that a failure can be repeated.
        let mut n = 0x2545_f491_u32;
        let mut next = |below: usize| {
            n ^= n << 13;
            n ^= n >> 17;
            n ^= n << 5;
            n as usize % below
        };
        for round in 0..150 {
            let mut bad = bytes.clone();
            for _ in 0..=round % 40 {
                let at = 512 + next(bad.len() - 512);
                bad[at] = [0, 0xff, 0x7f, 0x80, next(256) as u8][next(5)];
            }
            if let Ok(doc) = store::from_bytes(&bad)
                && round % 10 == 0
            {
                let r = render::Renderer::new(&doc, render::RenderOptions::default());
                r.page(0);
            }
        }
    }
}

#[test]
fn lines_ends_and_arrow_heads_are_read() {
    let doc = open("looks");
    let o = named(&doc, "double");
    assert_eq!((o.props.line.compound, o.props.line.join), (Compound::Double, LineJoin::Round));
    assert_eq!(shape(&doc, "double").style.dash, DashKind::Dash);
    assert_eq!(shape(&doc, "dots").style.dash, DashKind::RoundDot);
    let s = &shape(&doc, "arrow").style;
    assert_eq!((s.arrow_start, s.arrow_end), (ArrowHead::Open, ArrowHead::Oval));
    assert_eq!(s.start_size, HeadSize { width: Extent::Large, length: Extent::Small });
    assert_eq!(s.end_size, HeadSize { width: Extent::Small, length: Extent::Large });
}

#[test]
fn shadows_soft_edges_and_reflections_are_read() {
    let doc = open("looks");
    let shadow = |name: &str| named(&doc, name).props.shadow.unwrap_or_else(|| panic!("{name} has none"));
    let s = shadow("shadow");
    assert_eq!(s.color[..3], [255, 0, 0]);
    assert!(s.shape.is_some_and(|b| b.scale[0] < 1.0), "a smaller one: {s:?}");
    let s = shadow("soft");
    assert!(s.blur > 1.0 && s.dy > 0.5 && !s.inner, "{s:?}");
    let s = shadow("inner");
    // Dark at the top.
    assert!(s.inner && s.dy > 0.5 && s.dx.abs() < 0.1, "{s:?}");
    assert!((named(&doc, "edge").props.soft_edge - 5.0).abs() < 0.1);
    let p = &named(&doc, "mirror").props;
    let fade = p.reflection_fade.unwrap();
    assert!(p.reflection > 0.4 && (0.4..0.7).contains(&fade.size) && (fade.distance - 4.0).abs() < 0.1, "{fade:?}");
}

#[test]
fn bodies_and_gradients_from_corners_are_read() {
    let doc = open("looks");
    let solid = |name: &str| named(&doc, name).props.solid.unwrap_or_else(|| panic!("{name} has no body"));
    let deep = solid("body");
    assert!(deep.depth > 1000.0 && deep.turn == [0.0; 2] && deep.eye > 100.0, "{deep:?}");
    let turned = solid("turned");
    assert!(turned.turn.iter().all(|t| t.abs() > 5.0) && turned.depth > 10.0, "{turned:?}");
    let fill = |name: &str| shape(&doc, name).style.fill.clone().unwrap_or_else(|| panic!("{name} is plain"));
    let from = |name: &str| if let FillStyle::Rectangular { from, .. } = fill(name) { from } else { panic!("{:?}", fill(name)) };
    assert_eq!((from("corner"), from("middle")), ([1.0, 0.0], [0.5, 0.5]));
    // From corner to corner, not at 45 degrees.
    let FillStyle::Linear { angle, .. } = fill("slant") else { panic!() };
    let [_, _, w, h] = named(&doc, "slant").rect_pt;
    assert!((angle.to_radians().tan().abs() - w / h).abs() < 0.02, "{angle}");
}

#[test]
fn looks_of_letters_are_read() {
    let doc = open("looks");
    let t = words(&doc, "letters");
    let at = |w: &str| t.rich.base.merged(&look(t, w));
    let glow = at("glow").look.unwrap().glow.unwrap();
    assert_eq!((glow.color, glow.radius), ([255, 255, 0, 153], 8.0));
    assert!(at("mirror").look.unwrap().reflection.is_some_and(|r| r.0 > 0.5 && r.1.size > 0.8));
    let line = at("outlined").look.unwrap();
    assert_eq!((line.outline, line.hollow), (Some(([255, 0, 0, 255], 1.5)), false));
    let line = at("hollow").look.unwrap();
    assert!(line.hollow && line.outline.is_some());
    assert_eq!(at("clear").color.unwrap()[3], 128);
    assert!(matches!(&at("blend").look.unwrap().fill, Some(FillStyle::Linear { stops, .. }) if stops.len() == 4));
    assert_eq!(at("raised").look.unwrap().bevel.map(|b| b.kind), Some(BevelKind::Cross));
}

#[test]
fn pictures_behind_pages_are_shown() {
    let doc = open("backgrounds");
    let fill = |i: usize| doc.pages[i].background_fill.as_ref();
    assert!(matches!(fill(0), Some(FillStyle::Picture { tile: false, opacity: 1.0, .. })));
    assert!(matches!(fill(1), Some(FillStyle::Picture { tile: true, .. })));
    assert!(matches!(fill(2), Some(FillStyle::Picture { opacity, .. }) if (opacity - 0.4).abs() < 0.01));
    // The last two pages show their master's.
    assert!(fill(3).is_none() && fill(4).is_none());
    assert!(doc.masters.iter().any(|m| m.background_fill.is_some()));
    let r = render::Renderer::new(&doc, render::RenderOptions::default());
    let middle = |i: usize| raster::to_image(&r.page(i), 36.0, Some([255; 4])).unwrap().get_pixel(153, 260).0;
    assert_eq!([middle(0), middle(3)], [[255, 120, 60, 255]; 2], "the disc in the middle of the picture");
    assert_ne!(middle(1), [255; 4]);
    assert!(middle(2)[2] > 150, "it can be seen through: {:?}", middle(2));
}
