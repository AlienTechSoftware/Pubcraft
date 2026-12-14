use super::*;
use crate::props::NumberStyle;

const LOREM: &str = "The quick brown fox jumps over the lazy dog while the farmer sleeps soundly \
beneath an enormous sycamore tree, undisturbed by extraordinary commotion in neighbouring fields.";

fn tb(text: &str) -> TextBoxData {
    TextBoxData { text: text.to_owned(), margin_pt: 0.0, line_spacing: 1.0, ..Default::default() }
}
fn lay(tb: &TextBoxData, w: f32, h: f32) -> Layout {
    flow(&Story::of_box(tb), &[Frame::of_box(tb, w, h)], tb.rich.drop_cap.as_ref())
}
fn shown(l: &Layout, text: &str) -> Vec<String> {
    l.lines.iter().map(|x| text[x.range.clone()].trim_end().to_owned()).collect()
}

#[test]
fn lines_stay_inside_the_frame_and_cover_the_text() {
    let b = tb(LOREM);
    let l = lay(&b, 150.0, 400.0);
    assert!(l.lines.len() > 4);
    assert_eq!(l.overflow, None);
    assert!(l.lines.iter().all(|x| x.width <= 150.1), "no line is wider than the box");
    let joined: String = l.lines.iter().map(|x| &LOREM[x.range.clone()]).collect();
    assert_eq!(joined, LOREM, "every character is on exactly one line");
    assert!(shown(&l, LOREM).iter().all(|s| !s.starts_with(' ')));
}

#[test]
fn overflow_names_the_first_byte_that_does_not_fit() {
    let b = tb(LOREM);
    let l = lay(&b, 150.0, 30.0);
    let at = l.overflow.expect("two lines cannot hold it");
    assert_eq!(at, l.lines.last().unwrap().range.end);
    assert!(l.used[0] <= 30.0);
}

#[test]
fn bold_and_larger_text_take_more_room() {
    let plain = lay(&tb("measure me"), 500.0, 100.0);
    let mut bold = tb("measure me");
    bold.bold = true;
    let wide = lay(&bold, 500.0, 100.0);
    assert!(wide.lines[0].width > plain.lines[0].width, "bold uses the bold face");
    let mut mixed = tb("measure me");
    mixed.rich.format(8..10, &CharPatch { size: Some(30.0), ..Default::default() });
    let tall = lay(&mixed, 500.0, 100.0);
    assert_eq!(tall.lines[0].height, 30.0, "the largest character sets the line height");
    assert_eq!(tall.lines[0].runs.len(), 2);
}

#[test]
fn alignment_places_lines() {
    let mut b = tb("short");
    let left = lay(&b, 200.0, 50.0).lines[0].clone();
    b.align = TextAlign::Right;
    let right = lay(&b, 200.0, 50.0).lines[0].clone();
    b.align = TextAlign::Center;
    let mid = lay(&b, 200.0, 50.0).lines[0].clone();
    assert_eq!(left.x, 0.0);
    assert!((right.x + right.width - 200.0).abs() < 0.01);
    assert!((mid.x + mid.width / 2.0 - 100.0).abs() < 0.01);
}

#[test]
fn justified_lines_reach_both_edges_except_the_last() {
    let mut b = tb(LOREM);
    b.align = TextAlign::Justify;
    let l = lay(&b, 160.0, 400.0);
    let (last, rest) = l.lines.split_last().unwrap();
    assert!(rest.iter().all(|x| (x.width - 160.0).abs() < 0.05));
    assert!(last.width < 159.0);
}

#[test]
fn hyphenation_breaks_long_words_with_a_hyphen() {
    let mut b = tb("an extraordinary commotion");
    b.hyphenate = true;
    let l = lay(&b, 75.0, 200.0);
    let first = &l.lines[0];
    assert!(first.runs.last().unwrap().text == "\u{ad}", "{:?}", shown(&l, &b.text));
    b.hyphenate = false;
    let l = lay(&b, 75.0, 200.0);
    assert!(l.lines.iter().all(|x| x.runs.iter().all(|r| r.text != "\u{ad}")));
}

#[test]
fn a_word_wider_than_the_box_is_split_not_lost() {
    let b = tb("incomprehensibilities");
    let l = lay(&b, 40.0, 400.0);
    assert!(l.lines.len() > 2);
    assert!(l.lines.iter().all(|x| x.width <= 40.1));
}

#[test]
fn columns_fill_one_after_the_other() {
    let mut b = tb(LOREM);
    b.rich.columns = 2;
    b.rich.column_gap = 10.0;
    let l = lay(&b, 210.0, 80.0);
    assert!(l.lines.iter().any(|x| x.column == 1));
    for x in &l.lines {
        let lo = x.column as f32 * 110.0;
        assert!(x.x >= lo - 0.01 && x.x + x.width <= lo + 100.1);
    }
    assert!(l.lines.windows(2).all(|w| w[0].column <= w[1].column));
}

#[test]
fn linked_frames_carry_on_where_the_last_stopped() {
    let b = tb(LOREM);
    let f = Frame::of_box(&b, 150.0, 40.0);
    let l = flow(&Story::of_box(&b), &[f.clone(), Frame { height: 400.0, width: 90.0, ..f }], None);
    let (a, z) = (l.frame_range(0).unwrap(), l.frame_range(1).unwrap());
    assert_eq!(a.end, z.start);
    assert_eq!(z.end, LOREM.len());
    assert!(l.frame_lines(1).all(|x| x.width <= 90.1));
}

#[test]
fn text_runs_around_an_obstacle() {
    let b = tb(&LOREM.repeat(3));
    let mut f = Frame::of_box(&b, 300.0, 800.0);
    f.exclusions.push(Exclusion {
        outline: vec![(100.0, 20.0), (200.0, 20.0), (200.0, 90.0), (100.0, 90.0)],
        gaps: [5.0; 4],
        ..Exclusion::default()
    });
    let l = flow(&Story::of_box(&b), &[f.clone()], None);
    let beside: Vec<_> = l.lines.iter().filter(|x| x.top + x.height > 15.0 && x.top < 95.0).collect();
    assert!(beside.iter().any(|x| x.x < 95.0) && beside.iter().any(|x| x.x >= 205.0), "both sides");
    assert!(beside.iter().all(|x| x.x + x.width <= 95.1 || x.x >= 204.9), "nothing on top of it");
    f.exclusions[0].full_width = true;
    let l = flow(&Story::of_box(&b), &[f], None);
    assert!(l.lines.iter().all(|x| x.top + x.height <= 15.1 || x.top >= 94.9), "top and bottom");
}

#[test]
fn numbered_lists_count_and_bullets_hang() {
    let mut b = tb("one\ntwo\n\nthree");
    b.rich.base_para.list = Some(ListKind::Number(NumberStyle::Decimal));
    let l = lay(&b, 200.0, 400.0);
    let marks: Vec<_> = l.lines.iter().filter_map(|x| x.runs.first()).map(|r| r.text.trim().to_owned()).collect();
    assert_eq!(marks, ["1.", "2.", "3."], "blank lines do not restart the list");
    let mut b = tb(LOREM);
    b.bulleted = true;
    let l = lay(&b, 200.0, 400.0);
    assert_eq!(l.lines[0].runs[0].text.trim(), "\u{2022}");
    assert_eq!(l.lines[0].x, l.lines[1].x, "wrapped lines align with the first");
    assert!(l.lines[0].runs[0].glyphs[0].x < l.lines[0].x);
}

#[test]
fn drop_capital_pushes_the_first_lines_aside() {
    let mut b = tb(LOREM);
    b.rich.drop_cap = Some(DropCap { lines: 3, letters: 1, ..DropCap::default() });
    let l = lay(&b, 200.0, 400.0);
    let cap = &l.lines[0];
    assert_eq!(&LOREM[cap.range.clone()], "T");
    let body: Vec<_> = l.lines[1..].iter().collect();
    assert!(body[0].x >= cap.width && body[2].x >= cap.width);
    assert_eq!(body[3].x, 0.0);
    assert!((cap.baseline - body[2].baseline).abs() < 0.01, "its foot sits on the third baseline");
}

#[test]
fn vertical_alignment_moves_text_down() {
    let mut b = tb("one line");
    b.rich.valign = VAlign::Bottom;
    let l = lay(&b, 200.0, 100.0);
    assert!((l.lines[0].top + l.lines[0].height - 100.0).abs() < 0.01);
    b.rich.valign = VAlign::Middle;
    let l = lay(&b, 200.0, 100.0);
    assert!((l.lines[0].top + l.lines[0].height / 2.0 - 50.0).abs() < 0.01);
}

#[test]
fn shrink_on_overflow_and_best_fit_fill_the_box() {
    let b = tb(LOREM);
    let f = [Frame::of_box(&b, 120.0, 60.0)];
    let l = flow_fitted(&Story::of_box(&b), &f, None, TextFit::ShrinkOnOverflow);
    assert!(l.overflow.is_none() && l.zoom < 1.0 && l.used[0] > 45.0);
    let s = tb("Big");
    let f = [Frame::of_box(&s, 200.0, 100.0)];
    let l = flow_fitted(&Story::of_box(&s), &f, None, TextFit::BestFit);
    assert!(l.zoom > 3.0 && l.overflow.is_none());
}

#[test]
fn right_to_left_text_is_set_from_the_right() {
    let b = tb("שלום עולם");
    let l = lay(&b, 200.0, 50.0);
    let line = &l.lines[0];
    assert!((line.x + line.width - 200.0).abs() < 0.01);
    let first = line.stops.iter().find(|s| s.at == 0).unwrap();
    assert!(line.stops.iter().all(|s| s.x <= first.x), "the first letter is rightmost");
}

#[test]
fn carets_and_hits_agree() {
    let mut b = tb("alpha beta\ngamma\n");
    b.rich.format(2..8, &CharPatch { bold: Some(true), ..Default::default() });
    let l = lay(&b, 300.0, 200.0);
    for (at, _) in b.text.char_indices() {
        let (i, x) = l.caret(at).unwrap();
        let line = &l.lines[i];
        assert_eq!(l.hit(0, x, line.top + 1.0), Some(at), "byte {at}");
    }
    // After a final line break the caret is on the empty last line.
    let (i, _) = l.caret(b.text.len()).unwrap();
    assert_eq!(i, 2);
    // Far outside, the nearest line wins.
    assert_eq!(l.hit(0, 900.0, 1.0), Some(10));
}

#[test]
fn superscript_caps_and_tracking() {
    let mut b = tb("x2");
    b.rich.format(1..2, &CharPatch { baseline: Some(Baseline::Superscript), ..Default::default() });
    let l = lay(&b, 100.0, 50.0);
    let (x, two) = (&l.lines[0].runs[0], &l.lines[0].runs[1]);
    assert!(two.size < x.size && two.glyphs[0].y < x.glyphs[0].y);
    let mut caps = tb("abc");
    caps.rich.base.caps = Some(Caps::AllCaps);
    let up = lay(&tb("ABC"), 100.0, 50.0).lines[0].width;
    assert!((lay(&caps, 100.0, 50.0).lines[0].width - up).abs() < 0.01);
    caps.rich.base.tracking = Some(2.0);
    assert!((lay(&caps, 100.0, 50.0).lines[0].width - up - 6.0).abs() < 0.01);
}

#[test]
fn hostile_numbers_do_not_hang_or_panic() {
    let mut b = tb(LOREM);
    b.font_size = f32::NAN;
    b.line_spacing = -3.0;
    b.rich.insets = Some([f32::INFINITY, f32::NAN, -1.0e30, 5.0]);
    b.rich.base_para.first_line = Some(f32::NEG_INFINITY);
    b.rich.spans.push(crate::props::TextSpan { start: 999, end: 5, fmt: CharPatch { bold: Some(true), ..Default::default() } });
    let _ = lay(&b, 0.0, -5.0);
    let _ = lay(&b, f32::NAN, f32::INFINITY);
    let _ = needed_height(&Story::of_box(&b), Frame::of_box(&b, 1.0, 1.0), None);
}

fn glyph_x(l: &Layout, line: usize, text: &str, word: &str) -> (f32, f32) {
    let at = text.find(word).unwrap();
    let stop = |p: usize| *l.lines[line].stops.iter().find(|s| s.at == p).unwrap();
    let (a, b) = (stop(at), stop(at + word.len() - 1));
    (a.x, b.x + b.width)
}

#[test]
fn tabs_go_to_their_own_stops() {
    let text = "a\there\tmid\tend\t12.5";
    let mut b = tb(text);
    let stop = |at, align| TabStop { at, align, ..TabStop::default() };
    b.rich.base_para.tabs =
        Some(vec![stop(300.0, TabAlign::Right), stop(60.0, TabAlign::Left), stop(150.0, TabAlign::Center), stop(400.0, TabAlign::Decimal)]);
    let l = lay(&b, 500.0, 50.0);
    assert_eq!(l.lines.len(), 1);
    assert!((glyph_x(&l, 0, text, "here").0 - 60.0).abs() < 0.1);
    let (lo, hi) = glyph_x(&l, 0, text, "mid");
    assert!(((lo + hi) / 2.0 - 150.0).abs() < 0.1, "{lo} {hi}");
    assert!((glyph_x(&l, 0, text, "end").1 - 300.0).abs() < 0.1);
    assert!((glyph_x(&l, 0, text, ".").0 - 400.0).abs() < 0.1, "the point stands at the stop");
}

#[test]
fn stops_are_measured_from_the_column_not_the_indent() {
    let text = "one\ttwo";
    let mut b = tb(text);
    b.rich.base_para.indent_left = Some(50.0);
    b.rich.base_para.tabs = Some(vec![TabStop { at: 120.0, ..TabStop::default() }]);
    assert!((glyph_x(&lay(&b, 300.0, 50.0), 0, text, "two").0 - 120.0).abs() < 0.1);
}

#[test]
fn a_leader_fills_the_gap() {
    let text = "Soup\t4.50\nSalad\t3.00";
    let mut b = tb(text);
    b.rich.base_para.tabs = Some(vec![TabStop { at: 200.0, align: TabAlign::Right, leader: TabLeader::Dots }]);
    let l = lay(&b, 220.0, 80.0);
    assert_eq!(l.lines.len(), 2, "a right tab does not break the line");
    let dots = |i: usize| l.lines[i].runs.iter().find(|r| r.text.starts_with("...")).expect("dots").clone();
    let (first, second) = (dots(0), dots(1));
    let word = glyph_x(&l, 0, text, "Soup").1;
    let price = glyph_x(&l, 0, text, "4.50").0;
    assert!(first.glyphs.iter().all(|g| g.x >= word - 0.1 && g.x + g.advance <= price + 0.1));
    let step = |x: f32| (x / first.glyphs[0].advance).fract();
    assert!((step(first.glyphs[3].x) - step(second.glyphs[3].x)).abs() < 0.01, "dots line up from line to line");
}

#[test]
fn hostile_tab_stops_do_no_harm() {
    let mut b = tb("\t\t\ta\t\tb\t");
    let stop = |at| TabStop { at, align: TabAlign::Right, leader: TabLeader::Line };
    b.rich.base_para.tabs = Some([f32::NAN, f32::INFINITY, -5.0, 0.0, 1e9, 40.0, 40.1].map(stop).to_vec());
    let l = lay(&b, 100.0, 200.0);
    assert_eq!(l.lines.iter().map(|l| l.range.len()).sum::<usize>(), b.text.len());
    assert_eq!(Story::of_box(&b).para_style(0).finite().tabs.len(), 1);
}

#[test]
fn lines_stand_on_the_baseline_guides() {
    let mut b = tb(LOREM);
    b.font_size = 11.0;
    b.rich.base_para.on_baselines = Some(true);
    let frame = Frame { baselines: Some((16.0, 5.0)), ..Frame::of_box(&b, 150.0, 400.0) };
    let on = |l: &Layout| l.lines.iter().all(|l| ((l.baseline - 5.0) / 16.0).round().mul_add(-16.0, l.baseline - 5.0).abs() < 0.05);
    let l = flow(&Story::of_box(&b), std::slice::from_ref(&frame), None);
    assert!(l.lines.len() > 3 && on(&l));
    assert!(l.lines.windows(2).all(|w| (w[1].baseline - w[0].baseline - 16.0).abs() < 0.05), "no guide is skipped");
    let low = flow(&Story::of_box(&b), &[Frame { valign: VAlign::Middle, ..frame.clone() }], None);
    assert!(low.lines[0].baseline > l.lines[0].baseline && on(&low), "centred text keeps to them");
    b.rich.base_para.on_baselines = None;
    assert!(!on(&flow(&Story::of_box(&b), &[frame], None)));
}

/// Publisher keeps what a paragraph asks for above its first line, and leaves what its last line
/// asks for below the letters out of the reckoning.
#[test]
fn text_from_publisher_stands_where_publisher_puts_it() {
    let mut b = tb("one\ntwo");
    b.font_size = 20.0;
    b.line_spacing = 2.0;
    b.rich.base_para.space_before = Some(12.0);
    let usual = lay(&b, 200.0, 300.0);
    b.rich.gap_above = true;
    let l = lay(&b, 200.0, 300.0);
    let (up, down) = resolve_face(&b.font_family, false, false).typographic_line();
    let (up, down) = (up as f32 * 20.0, down as f32 * 20.0);
    let close = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} is not {b}");
    close(l.lines[0].baseline, 12.0 + up);
    close(l.lines[1].baseline - l.lines[0].baseline, 2.0 * 20.0 + 12.0);
    close(l.used[0], l.lines[1].baseline + down);
    assert!(usual.lines[0].baseline < l.lines[0].baseline, "other text has no room above its first line");
}

#[test]
fn a_line_break_shows_nothing() {
    let l = lay(&tb("the\u{2028}book"), 200.0, 100.0);
    assert_eq!(shown(&l, "the\u{2028}book"), ["the", "book"]);
    let plain = lay(&tb("the "), 200.0, 100.0);
    assert_eq!(l.lines[0].runs[0].glyphs.last().map(|g| g.gid), plain.lines[0].runs[0].glyphs.last().map(|g| g.gid), "it is drawn as a space");
}

fn marks(b: &TextBoxData) -> Vec<String> {
    lay(b, 300.0, 900.0).lines.iter().filter(|l| l.first).filter_map(|x| x.runs.first()).map(|r| r.text.trim().to_owned()).collect()
}

fn listed(words: &str, styles: &[(NumberStyle, NumberEnd)]) -> TextBoxData {
    let mut b = tb(words);
    b.rich.paras = styles.iter().map(|(s, e)| ParaPatch { list: Some(ListKind::Number(*s)), number_end: Some(*e), ..Default::default() }).collect();
    b
}

#[test]
fn list_numbers_come_with_every_sign_around_them() {
    use NumberEnd::*;
    let ends = [Period, Plain, Paren, Parens, Colon, Square, DoubleSquare, Hyphens];
    for (end, shown) in ends.into_iter().zip(["1.", "1", "1)", "(1)", "1:", "1]", "[1]", "-1-"]) {
        assert_eq!(marks(&listed("a", &[(NumberStyle::Decimal, end)])), [shown]);
    }
    // Another sign begins another list; a number without one carries on.
    let d = NumberStyle::Decimal;
    assert_eq!(marks(&listed("a\nb\nc\nd", &[(d, Paren), (d, Period), (d, Plain), (d, Colon)])), ["1)", "1.", "2", "1:"]);
}

#[test]
fn list_numbers_can_be_words() {
    let all = [NumberStyle::LeadingZero, NumberStyle::Ordinal, NumberStyle::Words, NumberStyle::OrdinalWords];
    for (style, shown) in all.into_iter().zip([["01", "02"], ["1st", "2nd"], ["One", "Two"], ["First", "Second"]]) {
        let got = marks(&listed("a\nb", &[(style, NumberEnd::Plain); 2]));
        assert!(got.iter().zip(shown).all(|(g, s)| g.eq_ignore_ascii_case(s)), "{got:?}");
    }
}

#[test]
fn bullets_can_be_any_sign_and_larger_than_the_words() {
    let mut b = tb("a\nb");
    let l0 = lay(&b, 300.0, 300.0);
    b.rich.base_para = ParaPatch { list: Some(ListKind::Bullet(BulletStyle::Own('\u{2665}'))), bullet_scale: Some(2.0), ..Default::default() };
    let l = lay(&b, 300.0, 300.0);
    let m = &l.lines[0].runs[0];
    assert_eq!((m.text.trim(), m.size), ("\u{2665}", 2.0 * l.lines[0].runs[1].size));
    assert!(l.lines[0].height > l0.lines[0].height * 1.5, "its line grows");
}

fn columns_of(b: &TextBoxData, w: f32, h: f32) -> Vec<(usize, usize)> {
    let frames = [Frame::of_box(b, w, h), Frame::of_box(b, w, h)];
    flow(&Story::of_box(b), &frames, None).lines.iter().map(|l| (l.para, l.frame)).collect()
}

#[test]
fn paragraphs_stay_whole_or_with_the_next_when_asked() {
    // Four lines in the first paragraph, three in the second; five lines have room.
    let mut b = tb("a\u{2028}a\u{2028}a\u{2028}a\nb\u{2028}b\u{2028}b");
    let lh = lay(&b, 100.0, 900.0).lines[0].height;
    let h = lh * 5.0 + 1.0;
    let first_of_b = |b: &TextBoxData| columns_of(b, 100.0, h).into_iter().filter(|l| l.0 == 1 && l.1 == 0).count();
    assert_eq!(first_of_b(&b), 1);
    b.rich.paras = vec![ParaPatch::default(), ParaPatch { keep_lines: Some(true), ..Default::default() }];
    assert_eq!(first_of_b(&b), 0, "kept whole");
    b.rich.paras[1] = ParaPatch { widows: Some(true), ..Default::default() };
    assert_eq!(first_of_b(&b), 0, "no line alone at the foot");
    b.rich.paras = vec![ParaPatch { keep_next: Some(true), ..Default::default() }, ParaPatch { next_box: Some(true), ..Default::default() }];
    let at = columns_of(&b, 100.0, h);
    assert!(at.iter().filter(|l| l.0 == 1).all(|l| l.1 == 1), "starts in the next box: {at:?}");
    assert!(at.iter().any(|l| l.0 == 0 && l.1 == 1), "what is kept with it goes along: {at:?}");
}

#[test]
fn a_raised_capital_stands_above_the_first_line() {
    let mut b = tb(LOREM);
    b.rich.drop_cap = Some(DropCap { lines: 3, letters: 1, raised: 1, color: Some([255, 0, 0, 255]), bold: Some(true), ..DropCap::default() });
    let l = lay(&b, 200.0, 400.0);
    let (cap, first) = (&l.lines[0], &l.lines[1]);
    assert_eq!(cap.runs[0].color, [255, 0, 0, 255]);
    assert!(first.top >= cap.top + first.height * 0.9, "one line lower");
    assert!(l.lines[3].x > 0.0 && l.lines[4].x == 0.0, "three lines beside it");
}

#[test]
fn every_underline_is_drawn_its_own_way() {
    let mut seen = Vec::new();
    for style in UnderlineStyle::ALL {
        let mut b = tb("two words");
        b.rich.base = CharPatch { underline: Some(true), underline_style: Some(style), ..Default::default() };
        let l = lay(&b, 200.0, 50.0);
        assert!(!l.lines[0].bars.is_empty(), "{style:?}");
        let look = format!("{:?}", l.lines[0].bars);
        assert!(!seen.contains(&look), "{style:?} looks like another");
        seen.push(look);
    }
}

#[test]
fn letters_change_with_what_is_asked_of_the_font() {
    // Sans has ligatures but few other features, so only they can be seen here.
    let glyphs = |p: CharPatch| {
        let mut b = tb("office fi AVAVA 0123");
        b.rich.base = p;
        lay(&b, 300.0, 50.0).lines[0].runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (g.gid, g.x.to_bits()))).collect::<Vec<_>>()
    };
    let usual = glyphs(CharPatch::default());
    assert_ne!(glyphs(CharPatch { kerning: Some(false), ..Default::default() }), usual, "without kerning");
    let tags = |p: CharPatch| CharStyle::default().patched(&p).features().len();
    assert_eq!(tags(CharPatch::default()), 0);
    assert_eq!(tags(CharPatch { ligatures: Some(Ligatures::None), ..Default::default() }), 2);
    assert_eq!(tags(CharPatch { figures: Some(Figures::TabularOldStyle), style_set: Some(4), swash: Some(true), ..Default::default() }), 5);
}

#[test]
fn words_are_divided_by_the_rules_of_their_language() {
    let parts = |lang| hyphens("Silbentrennung", lang);
    assert!(!hyphens("предложение", "ru-RU").is_empty() && hyphens("предложение", "en-US").is_empty());
    assert!(parts("de-DE").contains(&3), "Sil-ben: {:?}", parts("de-DE"));
    assert!(parts("xx").is_empty());
}

#[test]
fn a_word_is_divided_only_when_much_would_stay_empty() {
    let mut b = tb("see extraordinary");
    b.hyphenate = true;
    let width = lay(&tb("see extraordi"), 900.0, 50.0).lines[0].width;
    let first = |b: &TextBoxData| shown(&lay(b, width, 100.0), &b.text)[0].trim().to_owned();
    assert_ne!(first(&b), "see");
    b.rich.hyphen_zone = 300.0;
    assert_eq!(first(&b), "see");
}

/// An object of 40 by 30 points to stand in text.
fn inline(place: InlinePlace) -> CharPatch {
    let mut o = crate::blocks::rectangle([5.0, 5.0, 40.0, 30.0], [9; 4], [0; 4], 0.0);
    o.props.wrap_gap = 2.0;
    CharPatch { object: Some(Inline::new(place, o)), ..Default::default() }
}

#[test]
fn an_object_on_the_line_makes_room_for_itself() {
    let mut b = tb(&format!("ab{OBJECT}cd\nnext"));
    let plain = lay(&tb("abcd"), 300.0, 300.0);
    b.rich.format(2..2 + OBJECT.len_utf8(), &inline(InlinePlace::Line));
    let l = lay(&b, 300.0, 300.0);
    let line = &l.lines[0];
    assert!((line.width - plain.lines[0].width - 44.0).abs() < 0.1, "40 wide and 2 free at each side");
    assert!(line.height > 34.0 && l.lines[1].height < 30.0);
    let ([x, y], _) = line.objects[0].clone();
    let (a, _) = glyph_x(&l, 0, &b.text, "c");
    assert!((x + 42.0 - a).abs() < 1.0, "{x} {a}");
    assert!((y + 32.0 - line.baseline).abs() < 0.1, "it stands on the line");
    // Typing beside it does not make another of it.
    let old = b.text.clone();
    let at = old.find('c').unwrap();
    b.text.insert(at, 'x');
    b.rich.splice(&old, at, 0, "x");
    assert!(b.rich.patch_at(at).object.is_none() && b.rich.patch_at(2).object.is_some());
}

#[test]
fn an_object_beside_the_text_takes_the_edge() {
    for (place, left) in [(InlinePlace::Left, true), (InlinePlace::Right, false)] {
        let mut b = tb(&format!("ab{OBJECT}cd {}", LOREM.repeat(2)));
        b.rich.format(2..2 + OBJECT.len_utf8(), &inline(place));
        let l = lay(&b, 200.0, 600.0);
        let ([x, y], _) = l.lines[0].objects[0].clone();
        assert_eq!(x, if left { 0.0 } else { 160.0 });
        assert!((y - l.lines[1].top).abs() < 0.01, "it begins below its line");
        assert_eq!(l.lines[0].x, 0.0);
        let beside = l.lines[1..].iter().filter(|l| l.top < y + 30.0);
        assert!(beside.clone().count() > 0);
        assert!(beside.clone().all(|l| if left { l.x >= 42.0 } else { l.x + l.width <= 158.1 }));
        assert_eq!(l.lines.last().unwrap().x, 0.0);
    }
}

#[test]
fn text_keeps_to_the_chosen_side() {
    let b = tb(&LOREM.repeat(2));
    let beside = |side, x: f32| {
        let mut f = Frame::of_box(&b, 300.0, 900.0);
        f.exclusions.push(Exclusion { outline: vec![(x, 20.0), (x + 60.0, 20.0), (x + 60.0, 90.0), (x, 90.0)], side, ..Exclusion::default() });
        let l = flow(&Story::of_box(&b), &[f], None);
        let at: Vec<f32> = l.lines.iter().filter(|l| l.top + l.height > 25.0 && l.top < 85.0).map(|l| l.x).collect();
        (at.iter().any(|v| *v < x), at.iter().any(|v| *v >= x + 60.0))
    };
    assert_eq!(beside(WrapSide::Both, 120.0), (true, true));
    assert_eq!(beside(WrapSide::Left, 120.0), (true, false));
    assert_eq!(beside(WrapSide::Right, 120.0), (false, true));
    assert_eq!(beside(WrapSide::Largest, 60.0), (false, true));
    assert_eq!(beside(WrapSide::Largest, 180.0), (true, false));
}

#[test]
fn text_goes_into_the_hollows_of_an_object() {
    let b = tb(&LOREM.repeat(3));
    // The shape of a U, open above.
    let outline = vec![(40.0, 0.0), (60.0, 0.0), (60.0, 100.0), (240.0, 100.0), (240.0, 0.0), (260.0, 0.0), (260.0, 120.0), (40.0, 120.0)];
    let inside = |through| {
        let mut f = Frame::of_box(&b, 300.0, 900.0);
        f.exclusions.push(Exclusion { outline: outline.clone(), through, ..Exclusion::default() });
        flow(&Story::of_box(&b), &[f], None).lines.iter().any(|l| l.x >= 60.0 && l.x + l.width <= 240.1 && l.top < 80.0)
    };
    assert!(inside(true) && !inside(false));
}

#[test]
fn every_language_listed_has_hyphenation_rules() {
    let without: Vec<&str> = HYPHENATED.into_iter().filter(|l| craft_typeset::hyphen::Lang::for_language(l).is_none()).collect();
    assert!(without.is_empty(), "{without:?}");
    assert!(hyphens("Silbentrennung", "zxx").is_empty(), "words in no language stay whole");
}
