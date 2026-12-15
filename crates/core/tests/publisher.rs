//! Microsoft Publisher's own files open as what they show in Publisher.
//!
//! The files in `fixtures/pub` were made with Publisher for these tests and stripped of everything
//! Pubcraft does not read; `docs/pub-format.md` says what is known of the format.

use std::path::PathBuf;

use pubcraft_core::model::*;
use pubcraft_core::publisher::{self, ImportCategory};
use pubcraft_core::{hit, raster, render, store};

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

#[test]
fn clean_pub_imports_produce_empty_report() {
    for name in FILES {
        let (doc, report) = store::open_with_report(&path(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!doc.pages.is_empty(), "{name}");
        assert!(report.is_clean(), "{name} had unexpected notices: {}", report.summary());
        assert!(!report.has_notices(), "{name}");
        assert!(report.grouped().is_empty(), "{name}");
        assert!(report.summary().is_empty(), "{name}");
    }
    let plain = Publication::from_template(TemplateKind::BlankLetter);
    let (_, pubx_report) = store::from_bytes_with_report(&store::to_bytes(&plain).unwrap()).unwrap();
    assert!(pubx_report.is_clean());
}

mod synthetic_pub {
    pub fn sized(inner: &[u8]) -> Vec<u8> {
        let total = u32::try_from(inner.len() + 4).unwrap();
        let mut out = total.to_le_bytes().to_vec();
        out.extend_from_slice(inner);
        out
    }

    pub fn tag_on(id: u8, on: bool) -> Vec<u8> {
        vec![id, if on { 1 << 3 } else { 0 }]
    }

    pub fn tag_u32(id: u8, v: u32) -> Vec<u8> {
        let mut out = vec![id, 4 << 3];
        out.extend_from_slice(&v.to_le_bytes());
        out
    }

    pub fn tag_text(id: u8, s: &str) -> Vec<u8> {
        let mut utf16: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
        utf16.extend_from_slice(&[0, 0]);
        let mut out = vec![id, 0x18 << 3];
        out.extend_from_slice(&sized(&utf16));
        out
    }

    pub fn tag_block(id: u8, inner: &[u8]) -> Vec<u8> {
        let mut out = vec![id, 0x10 << 3];
        out.extend_from_slice(&sized(inner));
        out
    }

    pub fn escher_record(ver_inst: u16, kind: u16, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + body.len());
        out.extend_from_slice(&ver_inst.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        out.extend_from_slice(body);
        out
    }

    pub fn escher_shape(form: u16, obj_id: u32, props: &[(u16, u32)]) -> Vec<u8> {
        let mut inner = Vec::new();
        // 0xf00a: fSp (form in instance, flags=0)
        let mut fsp = Vec::new();
        fsp.extend_from_slice(&obj_id.to_le_bytes());
        fsp.extend_from_slice(&0u32.to_le_bytes());
        inner.extend_from_slice(&escher_record((form << 4) | 2, 0xf00a, &fsp));

        // 0xf00b: fOpt
        if !props.is_empty() {
            let mut fopt = Vec::new();
            for &(id, val) in props {
                fopt.extend_from_slice(&id.to_le_bytes());
                fopt.extend_from_slice(&val.to_le_bytes());
            }
            inner.extend_from_slice(&escher_record((u16::try_from(props.len()).unwrap() << 4) | 3, 0xf00b, &fopt));
        }

        // 0xf010: clientAnchor (tagged rect in EMU)
        let emu_inch = 914_400i32;
        let mut anchor = vec![0u8; 4];
        anchor.extend_from_slice(&tag_u32(1, (-emu_inch).cast_unsigned()));
        anchor.extend_from_slice(&tag_u32(2, (-emu_inch).cast_unsigned()));
        anchor.extend_from_slice(&tag_u32(3, emu_inch.cast_unsigned()));
        anchor.extend_from_slice(&tag_u32(4, emu_inch.cast_unsigned()));
        inner.extend_from_slice(&escher_record(0, 0xf010, &anchor));

        // 0xf011: clientData (tagged object id in field 1)
        let mut cdata = vec![0u8; 4];
        cdata.extend_from_slice(&tag_u32(1, obj_id));
        inner.extend_from_slice(&escher_record(0, 0xf011, &cdata));

        escher_record(0x000f, 0xf004, &inner)
    }

    pub fn minimal_quill() -> Vec<u8> {
        // Header: 0x18 bytes, part count = 1 at 0x18 + 2, next = 0 at 0x18 + 4, one 24-byte entry for "TEXT".
        let text_offset = 0x18u32 + 8 + 24;
        let mut out = vec![0u8; text_offset as usize];
        out[0x18 + 2..0x18 + 4].copy_from_slice(&1u16.to_le_bytes());
        let entry = 0x18 + 8;
        out[entry..entry + 2].copy_from_slice(&24u16.to_le_bytes());
        out[entry + 2..entry + 6].copy_from_slice(b"TEXT");
        out[entry + 16..entry + 20].copy_from_slice(&text_offset.to_le_bytes());
        out[entry + 20..entry + 24].copy_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&0x000du16.to_le_bytes());
        out
    }

    pub fn build_pub(extra_streams: &[(&str, &[u8])]) -> Vec<u8> {
        // Contents chunks:
        // 0: DOCUMENT (0x44)
        // 1..=3: PAGE (0x43) for pages 1, 2, 3
        // 4..=9: page objects (kind 1), IDs 4..=9
        // 10: unbacked page object (kind 0x2a), ID 10 (no Escher shape)
        let mut contents = vec![0u8; 0x20];
        contents[0..2].copy_from_slice(&0xace8u16.to_le_bytes());
        contents[2..4].copy_from_slice(&0x002cu16.to_le_bytes());

        let mut push_chunk = |body: &[u8]| -> u32 {
            let off = u32::try_from(contents.len()).unwrap();
            contents.extend_from_slice(&sized(body));
            off
        };

        // Page size block: 612pt x 792pt in EMU (7_772_400 x 10_058_400)
        let mut size_fields = Vec::new();
        size_fields.extend_from_slice(&tag_u32(1, 7_772_400));
        size_fields.extend_from_slice(&tag_u32(2, 10_058_400));
        let mut page_list = Vec::new();
        for (i, pid) in [1u32, 2, 3].into_iter().enumerate() {
            page_list.extend_from_slice(&tag_u32(u8::try_from(i).unwrap(), pid));
        }
        let mut doc_fields = Vec::new();
        doc_fields.extend_from_slice(&tag_block(0x12, &size_fields));
        doc_fields.extend_from_slice(&tag_block(2, &page_list));
        let doc_off = push_chunk(&doc_fields);

        let page_block = |ids: &[u32]| {
            let mut list = Vec::new();
            for (i, &id) in ids.iter().enumerate() {
                list.extend_from_slice(&tag_u32(u8::try_from(i).unwrap(), id));
            }
            tag_block(2, &list)
        };
        let p1_off = push_chunk(&page_block(&[4, 5]));
        let p2_off = push_chunk(&page_block(&[6, 7]));
        let p3_off = push_chunk(&page_block(&[8, 9, 10]));

        let mut obj_offs = Vec::new();
        for _ in 4..=10 {
            obj_offs.push(push_chunk(&[]));
        }

        // Chunk directory block: tag 3 entries, each with tag 2 = kind, tag 4 = offset
        let mut dir_entries = Vec::new();
        let mut add_entry = |kind: u32, off: u32| {
            let mut entry = Vec::new();
            entry.extend_from_slice(&tag_u32(2, kind));
            entry.extend_from_slice(&tag_u32(4, off));
            dir_entries.extend_from_slice(&tag_block(3, &entry));
        };
        add_entry(0x44, doc_off);
        add_entry(0x43, p1_off);
        add_entry(0x43, p2_off);
        add_entry(0x43, p3_off);
        for &off in &obj_offs[..6] {
            add_entry(1, off);
        }
        add_entry(0x2a, obj_offs[6]);

        let dir_block = tag_block(3, &dir_entries);
        let dir_off = u32::try_from(contents.len()).unwrap();
        contents[0x1a..0x1e].copy_from_slice(&dir_off.to_le_bytes());
        contents.extend_from_slice(&sized(&dir_block));

        // EscherStm: drawing 0 with outer group + 6 shapes (IDs 4..=9)
        let mut group_children = Vec::new();
        // Group header shape (first child of 0xf003 is discarded as the outer drawing group)
        group_children.extend_from_slice(&escher_shape(0, 0, &[]));
        // Page 1, obj 4: supported rectangle
        group_children.extend_from_slice(&escher_shape(1, 4, &[]));
        // Page 1, obj 5: Web form control (msosptHostControl = 201)
        group_children.extend_from_slice(&escher_shape(201, 5, &[]));
        // Page 2, obj 6: Embedded OLE object (fPictureActive bit 0x1 in 0x013f, plus rect form=1)
        group_children.extend_from_slice(&escher_shape(1, 6, &[(0x013f, 0x0001_0001)]));
        // Page 2, obj 7: Unsupported shape kind (form = 250, no custom paths)
        group_children.extend_from_slice(&escher_shape(250, 7, &[]));
        // Page 3, obj 8: Another Web form control (form = 201)
        group_children.extend_from_slice(&escher_shape(201, 8, &[]));
        // Page 3, obj 9: Unsupported fill kind (0x180 = 9) + unsupported bevel (0x2bf enable=8, 0x29a = 99)
        group_children.extend_from_slice(&escher_shape(1, 9, &[(0x0180, 9), (0x02bf, 0x0008_0008), (0x029a, 99)]));

        let spgr = escher_record(0x000f, 0xf003, &group_children);
        let dg = escher_record(0x000f, 0xf002, &spgr);
        let mut escher = Vec::new();
        escher.extend_from_slice(&0u32.to_le_bytes());
        escher.extend_from_slice(&dg);

        let quill = minimal_quill();
        let mut streams: Vec<(&str, &[u8])> =
            vec![("Contents", &contents), ("Quill/QuillSub/CONTENTS", &quill), ("Escher/EscherStm", &escher), ("Escher/EscherDelayStm", &[])];
        streams.extend_from_slice(extra_streams);
        craft_cfb::write_streams(craft_cfb::Version::V3, &streams).unwrap()
    }

    fn guide_entry(pos_emu: i32, flags: Option<bool>) -> Vec<u8> {
        let mut entry = tag_u32(1, pos_emu.cast_unsigned());
        if let Some(is_start) = flags {
            entry.extend_from_slice(&tag_on(if is_start { 3 } else { 2 }, true));
            entry.extend_from_slice(&tag_on(4, true));
        }
        entry
    }

    fn guide_chunk(v_guides: &[(i32, Option<bool>)], h_guides: &[(i32, Option<bool>)], w_emu: u32, h_emu: u32) -> Vec<u8> {
        let mut list = Vec::new();
        for &(pos, flags) in v_guides.iter().chain(h_guides.iter()) {
            list.extend_from_slice(&tag_block(0, &guide_entry(pos, flags)));
        }
        let mut size = tag_u32(1, w_emu);
        size.extend_from_slice(&tag_u32(2, h_emu));

        let total = u32::try_from(v_guides.len() + h_guides.len()).unwrap();
        let mut out = tag_u32(1, total);
        out.extend_from_slice(&tag_block(2, &list));
        out.extend_from_slice(&tag_block(3, &size));
        out.extend_from_slice(&tag_u32(4, 45_720));
        out.extend_from_slice(&tag_u32(5, 45_720));
        out.extend_from_slice(&tag_u32(6, u32::try_from(v_guides.len()).unwrap()));
        out.extend_from_slice(&tag_u32(7, u32::try_from(h_guides.len()).unwrap()));
        out
    }

    pub fn build_guides_pub() -> Vec<u8> {
        // US Letter: 612pt x 792pt (7_772_400 x 10_058_400 EMU).
        // Chunks:
        // 0: DOCUMENT (0x44)
        // 1: Master Page A (0x43) -> guide chunk 4
        // 2: Page 1 (0x43) -> guide chunk 5, object 6
        // 3: Page 2 (0x43) -> object 7
        // 4: Master guide chunk (0x4c)
        // 5: Page 1 guide chunk (0x4c)
        // 6..=7: rectangles (kind 1)
        const PT: i32 = 12_700;
        let (w_emu, h_emu) = (7_772_400u32, 10_058_400u32);

        let mut contents = vec![0u8; 0x20];
        contents[0..2].copy_from_slice(&0xace8u16.to_le_bytes());
        contents[2..4].copy_from_slice(&0x002cu16.to_le_bytes());

        let mut push_chunk = |body: &[u8]| -> u32 {
            let off = u32::try_from(contents.len()).unwrap();
            contents.extend_from_slice(&sized(body));
            off
        };

        let mut size_fields = tag_u32(1, w_emu);
        size_fields.extend_from_slice(&tag_u32(2, h_emu));
        let mut page_list = Vec::new();
        for (i, pid) in [1u32, 2, 3].into_iter().enumerate() {
            page_list.extend_from_slice(&tag_u32(u8::try_from(i).unwrap(), pid));
        }
        let mut doc_fields = tag_block(0x12, &size_fields);
        doc_fields.extend_from_slice(&tag_block(2, &page_list));
        let doc_off = push_chunk(&doc_fields);

        let mut master_fields = tag_u32(3, 4);
        master_fields.extend_from_slice(&tag_text(0x0e, "A"));
        master_fields.extend_from_slice(&tag_text(0x0f, "Master Page A"));
        let master_off = push_chunk(&master_fields);

        let mut p1_list = Vec::new();
        p1_list.extend_from_slice(&tag_u32(0, 6));
        let mut p1_fields = tag_block(2, &p1_list);
        p1_fields.extend_from_slice(&tag_u32(3, 5));
        p1_fields.extend_from_slice(&tag_u32(0x0d, 1));
        let p1_off = push_chunk(&p1_fields);

        let mut p2_list = Vec::new();
        p2_list.extend_from_slice(&tag_u32(0, 7));
        let mut p2_fields = tag_block(2, &p2_list);
        p2_fields.extend_from_slice(&tag_u32(0x0d, 1));
        let p2_off = push_chunk(&p2_fields);

        // Master: 0.75" L/R margins (54pt), 1.0" T/B margins (72pt),
        // 3 columns (18pt gutter -> col boundaries 54..210, 228..384, 402..558),
        // 2 rows (24pt gutter -> row boundaries 72..384, 408..720),
        // plus master ruler guides at x=144pt (2.0"), x=468pt (6.5"), y=180pt (2.5").
        let master_guides = guide_chunk(
            &[
                (54 * PT, Some(true)),
                (144 * PT, None),
                (210 * PT, Some(false)),
                (228 * PT, Some(true)),
                (384 * PT, Some(false)),
                (402 * PT, Some(true)),
                (468 * PT, None),
                (558 * PT, Some(false)),
            ],
            &[(72 * PT, Some(true)), (180 * PT, None), (384 * PT, Some(false)), (408 * PT, Some(true)), (720 * PT, Some(false))],
            w_emu,
            h_emu,
        );
        let master_guides_off = push_chunk(&master_guides);

        // Page 1 repeats outer margins plus page-specific ruler guides at
        // x=27pt (0.375"), y=540pt (7.5"), y=648pt (9.0").
        let page1_guides = guide_chunk(
            &[(27 * PT, None), (54 * PT, Some(true)), (558 * PT, Some(false))],
            &[(72 * PT, Some(true)), (540 * PT, None), (648 * PT, None), (720 * PT, Some(false))],
            w_emu,
            h_emu,
        );
        let page1_guides_off = push_chunk(&page1_guides);

        let obj6_off = push_chunk(&[]);
        let obj7_off = push_chunk(&[]);

        let mut dir_entries = Vec::new();
        let mut add_entry = |kind: u32, off: u32| {
            let mut entry = tag_u32(2, kind);
            entry.extend_from_slice(&tag_u32(4, off));
            dir_entries.extend_from_slice(&tag_block(3, &entry));
        };
        add_entry(0x44, doc_off);
        add_entry(0x43, master_off);
        add_entry(0x43, p1_off);
        add_entry(0x43, p2_off);
        add_entry(0x4c, master_guides_off);
        add_entry(0x4c, page1_guides_off);
        add_entry(1, obj6_off);
        add_entry(1, obj7_off);

        let dir_block = tag_block(3, &dir_entries);
        let dir_off = u32::try_from(contents.len()).unwrap();
        contents[0x1a..0x1e].copy_from_slice(&dir_off.to_le_bytes());
        contents.extend_from_slice(&sized(&dir_block));

        let mut group_children = Vec::new();
        group_children.extend_from_slice(&escher_shape(0, 0, &[]));
        group_children.extend_from_slice(&escher_shape(1, 6, &[]));
        group_children.extend_from_slice(&escher_shape(1, 7, &[]));
        let spgr = escher_record(0x000f, 0xf003, &group_children);
        let dg = escher_record(0x000f, 0xf002, &spgr);
        let mut escher = Vec::new();
        escher.extend_from_slice(&0u32.to_le_bytes());
        escher.extend_from_slice(&dg);

        let quill = minimal_quill();
        let streams: Vec<(&str, &[u8])> =
            vec![("Contents", &contents), ("Quill/QuillSub/CONTENTS", &quill), ("Escher/EscherStm", &escher), ("Escher/EscherDelayStm", &[])];
        craft_cfb::write_streams(craft_cfb::Version::V3, &streams).unwrap()
    }
}

#[test]
fn unsupported_pub_objects_report_grouped_notices_with_page_references() {
    let bytes = synthetic_pub::build_pub(&[("Objects/Embed1/\x01Ole10Native", b"ole"), ("CatalogData", b"catalog"), ("VBA/dir", b"vba")]);
    let (doc, report) = publisher::read_with_report(&bytes).unwrap();
    assert_eq!(doc.pages.len(), 3);
    assert!(!report.is_clean());
    assert!(report.has_notices());

    let grouped = report.grouped();
    let find = |cat: ImportCategory| grouped.iter().find(|g| g.category == cat).unwrap_or_else(|| panic!("missing {cat:?} in {grouped:?}"));

    let forms = find(ImportCategory::WebForm);
    assert_eq!(forms.count, 2);
    assert_eq!(forms.pages, vec![1, 3]);

    let ole = find(ImportCategory::EmbeddedOle);
    assert_eq!(ole.count, 1, "page OLE matches CFB Objects/Embed1 without double-counting");
    assert_eq!(ole.pages, vec![2]);

    let shape_notice = find(ImportCategory::UnsupportedShape);
    assert_eq!(shape_notice.count, 1);
    assert_eq!(shape_notice.pages, vec![2]);

    let fill_notice = find(ImportCategory::UnsupportedFill);
    assert_eq!(fill_notice.count, 1);
    assert_eq!(fill_notice.pages, vec![3]);

    let effect_notice = find(ImportCategory::UnsupportedEffect);
    assert_eq!(effect_notice.count, 1);
    assert_eq!(effect_notice.pages, vec![3]);

    let obj_notice = find(ImportCategory::UnsupportedObject);
    assert_eq!(obj_notice.count, 1);
    assert_eq!(obj_notice.pages, vec![3]);

    let catalog = find(ImportCategory::CatalogMerge);
    assert_eq!(catalog.count, 1);
    assert!(catalog.has_unpaged);

    let macros = find(ImportCategory::Macro);
    assert_eq!(macros.count, 1);
    assert!(macros.has_unpaged);

    let summary = report.summary();
    assert!(summary.contains("Web forms (2, pages 1, 3)"), "{summary}");
    assert!(summary.contains("Embedded OLE object (1, page 2)"), "{summary}");
    assert!(summary.contains("Unsupported shape (1, page 2)"), "{summary}");
    assert!(summary.contains("Unsupported fill (1, page 3)"), "{summary}");
    assert!(summary.contains("Unsupported effect (1, page 3)"), "{summary}");
    assert!(summary.contains("Unsupported object (1, page 3)"), "{summary}");

    // Extra CFB OLE storage without a page flag still surfaces an unpaged EmbeddedOle notice.
    let bytes_extra_ole = synthetic_pub::build_pub(&[("Objects/Embed1/\x01Ole10Native", b"ole1"), ("Objects/Embed2/\x01Ole10Native", b"ole2")]);
    let (_, report_extra) = store::from_bytes_with_report(&bytes_extra_ole).unwrap();
    let ole_extra = report_extra.grouped().into_iter().find(|g| g.category == ImportCategory::EmbeddedOle).unwrap();
    assert_eq!(ole_extra.count, 2);
    assert_eq!(ole_extra.pages, vec![2]);
    assert!(ole_extra.has_unpaged);
}

#[test]
fn ruler_guides_and_grid_guides_are_imported_and_snap() {
    let bytes = synthetic_pub::build_guides_pub();
    let (doc, report) = publisher::read_with_report(&bytes).unwrap();
    assert!(report.is_clean(), "{}", report.summary());
    assert_eq!(doc.pages.len(), 2);

    // Margins (0.75" left/right, 1.0" top/bottom)
    assert!((doc.margins.left - 54.0).abs() < 0.01);
    assert!((doc.margins.right - 54.0).abs() < 0.01);
    assert!((doc.margins.top - 72.0).abs() < 0.01);
    assert!((doc.margins.bottom - 72.0).abs() < 0.01);

    // Column & row guide grid (3x2 with 0.25" / 1/3" gutters)
    assert_eq!(doc.guides.columns, 3);
    assert_eq!(doc.guides.rows, 2);
    assert!((doc.guides.col_gutter - 18.0).abs() < 0.01);
    assert!((doc.guides.row_gutter - 24.0).abs() < 0.01);
    assert!(doc.guides.show_guides && doc.guides.snap_to_guides);

    let (col_lines, row_lines) = doc.grid_lines();
    assert_eq!(col_lines, vec![210.0, 228.0, 384.0, 402.0]);
    assert_eq!(row_lines, vec![384.0, 408.0]);

    // Custom ruler guides from master and page, with outer margins & grid lines separated out
    let v_guides: Vec<f32> = doc.guides.custom_guides.iter().filter(|g| g.axis == GuideAxis::Vertical).map(|g| g.pos_pt).collect();
    let h_guides: Vec<f32> = doc.guides.custom_guides.iter().filter(|g| g.axis == GuideAxis::Horizontal).map(|g| g.pos_pt).collect();
    assert_eq!(v_guides, vec![144.0, 468.0, 27.0]);
    assert_eq!(h_guides, vec![180.0, 540.0, 648.0]);

    // Snapping hits imported ruler guides, layout grid lines, and margins
    let lines = doc.snap_lines(&[]);
    assert_eq!(hit::snap(&[141.5], &lines.x, 4.0), Some((2.5, 144.0)));
    assert_eq!(hit::snap(&[29.0], &lines.x, 4.0), Some((-2.0, 27.0)));
    assert_eq!(hit::snap(&[466.0], &lines.x, 4.0), Some((2.0, 468.0)));
    assert_eq!(hit::snap(&[181.5], &lines.y, 4.0), Some((-1.5, 180.0)));
    assert_eq!(hit::snap(&[542.0], &lines.y, 4.0), Some((-2.0, 540.0)));
    assert_eq!(hit::snap(&[646.5], &lines.y, 4.0), Some((1.5, 648.0)));
    assert_eq!(hit::snap(&[226.5], &lines.x, 4.0), Some((1.5, 228.0)));
    assert_eq!(hit::snap(&[406.5], &lines.y, 4.0), Some((1.5, 408.0)));
    assert_eq!(hit::snap(&[55.5], &lines.x, 4.0), Some((-1.5, 54.0)));

    // Survives saving & reopening as .pubx
    let reopened = store::from_bytes(&store::to_bytes(&doc).unwrap()).unwrap();
    assert_eq!(reopened.margins, doc.margins);
    assert_eq!(reopened.guides, doc.guides);
}
