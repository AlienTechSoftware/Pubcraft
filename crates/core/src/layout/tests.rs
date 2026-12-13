use super::*;
use crate::props::NumberStyle;

const LOREM: &str = "The quick brown fox jumps over the lazy dog while the farmer sleeps soundly \
beneath an enormous sycamore tree, undisturbed by extraordinary commotion in neighbouring fields.";

fn tb(text: &str) -> TextBoxData {
    TextBoxData { text: text.to_owned(), margin_pt: 0.0, line_spacing: 1.0, ..Default::default() }
}
fn lay(tb: &TextBoxData, w: f32, h: f32) -> Layout {
    flow(&Story::of_box(tb), &[Frame::of_box(tb, w, h)], tb.rich.drop_cap)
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
    f.exclusions.push(Exclusion { outline: vec![(100.0, 20.0), (200.0, 20.0), (200.0, 90.0), (100.0, 90.0)], gap: 5.0, full_width: false });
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
    b.rich.drop_cap = Some(DropCap { lines: 3, letters: 1 });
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
