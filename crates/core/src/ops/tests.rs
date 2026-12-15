use super::*;

fn doc() -> Publication {
    Publication::from_template(TemplateKind::BlankLetter)
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> PubObject {
    blocks::rectangle([x, y, w, h], [10, 20, 30, 255], [0; 4], 0.0)
}
fn text(s: &str) -> PubObject {
    blocks::label([0.0, 0.0, 100.0, 50.0], s, 12.0, [0, 0, 0, 255], TextAlign::Left, VAlign::Top)
}
fn at(d: &Publication, id: u64) -> [f32; 4] {
    d.find_object(id).unwrap().rect_pt
}
fn tb(d: &Publication, id: u64) -> &TextBoxData {
    text_of(d.find_object(id).unwrap()).unwrap()
}

#[test]
fn groups_move_turn_and_stack_together() {
    let mut d = doc();
    let a = d.insert(rect(0.0, 0.0, 10.0, 10.0));
    let b = d.insert(rect(30.0, 0.0, 10.0, 10.0));
    let c = d.insert(rect(100.0, 100.0, 10.0, 10.0));
    assert!(!d.group(&[a]), "one object is no group");
    assert!(d.group(&[a, b]));
    d.move_by(&[a], 5.0, 5.0);
    assert_eq!((at(&d, a)[0], at(&d, b)[0]), (5.0, 35.0));
    d.rotate(&[b], 90.0);
    // Side by side becomes one above the other, around the group's middle (25, 10).
    let (ra, rb) = (at(&d, a), at(&d, b));
    assert!((ra[0] - rb[0]).abs() < 0.01 && (rb[1] - ra[1] - 30.0).abs() < 0.01, "{ra:?} {rb:?}");
    d.reorder(&[a], Order::Front);
    assert_eq!(d.objects().iter().map(|o| o.id).collect::<Vec<_>>(), [c, a, b]);
    d.reorder(&[c], Order::Forward);
    assert_eq!(d.objects()[1].id, c);
    assert_eq!(d.ungroup(&[a]).len(), 2);
    assert!(d.objects().iter().all(|o| o.group_id.is_none()));
}

#[test]
fn locked_objects_stay_put() {
    let mut d = doc();
    let a = d.insert(rect(0.0, 0.0, 10.0, 10.0));
    d.find_object_mut(a).unwrap().locked = true;
    d.move_by(&[a], 5.0, 5.0);
    d.delete_objects(&[a]);
    assert_eq!(at(&d, a)[0], 0.0);
}

#[test]
fn aligning_and_spacing() {
    let mut d = doc();
    let ids: Vec<u64> = [(10.0, 20.0), (50.0, 10.0), (200.0, 30.0)].into_iter().map(|(x, w)| d.insert(rect(x, 5.0, w, 10.0))).collect();
    d.align(&ids, AlignOp::DistributeH, AlignTo::Selection);
    let gaps: Vec<f32> = ids.windows(2).map(|w| at(&d, w[1])[0] - at(&d, w[0])[0] - at(&d, w[0])[2]).collect();
    assert!((gaps[0] - gaps[1]).abs() < 0.01 && (gaps[0] - 80.0).abs() < 0.01, "{gaps:?}");
    d.align(&ids, AlignOp::Right, AlignTo::Selection);
    assert!(ids.iter().all(|i| (at(&d, *i)[0] + at(&d, *i)[2] - 230.0).abs() < 0.01));
    d.align(&ids[..1], AlignOp::Bottom, AlignTo::Selection);
    assert!((at(&d, ids[0])[1] - (792.0 - 36.0 - 10.0)).abs() < 0.01, "one object lines up with the margins");
    d.align(&ids[..1], AlignOp::Left, AlignTo::Page);
    assert_eq!(at(&d, ids[0])[0], 0.0);
}

#[test]
fn flipping_twice_changes_nothing() {
    let mut d = doc();
    let a = d.insert(rect(0.0, 0.0, 30.0, 10.0));
    let b = d.insert(rect(50.0, 0.0, 10.0, 10.0));
    d.find_object_mut(a).unwrap().rotation_deg = 30.0;
    d.group(&[a, b]);
    let before = d.pages.clone();
    d.flip(&[a], true);
    assert_eq!(d.find_object(a).unwrap().rotation_deg, 330.0);
    assert!(at(&d, b)[0] < at(&d, a)[0]);
    d.flip(&[a], true);
    for (x, y) in before[0].objects.iter().zip(d.objects()) {
        assert!(x.rect_pt.iter().zip(y.rect_pt).all(|(p, q)| (p - q).abs() < 0.01));
        assert!((x.rotation_deg - y.rotation_deg).abs() < 0.01 && !y.props.flip_h);
    }
}

#[test]
fn linking_and_unlinking_stories() {
    let mut d = doc();
    let long = "word ".repeat(100);
    let (a, b, c) = (d.insert(text(&long)), d.insert(text("")), d.insert(text("busy")));
    assert!(d.link_boxes(a, c).is_err(), "only empty boxes take text");
    assert!(d.link_boxes(a, a).is_err());
    d.link_boxes(a, b).unwrap();
    assert!(d.link_boxes(a, b).is_err(), "already linked");
    assert_eq!(d.story_head(b), a);
    // Deleting the first box hands the story on.
    d.delete_objects(&[a]);
    assert_eq!(tb(&d, b).text, long);
    assert_eq!((tb(&d, b).linked_prev, tb(&d, b).linked_next), (None, None));
}

#[test]
fn deleting_from_the_middle_joins_the_ends() {
    let mut d = doc();
    let ids: Vec<u64> = ["story", "", ""].iter().map(|s| d.insert(text(s))).collect();
    d.link_boxes(ids[0], ids[1]).unwrap();
    d.link_boxes(ids[1], ids[2]).unwrap();
    d.delete_objects(&[ids[1]]);
    assert_eq!((tb(&d, ids[0]).linked_next, tb(&d, ids[2]).linked_prev), (Some(ids[2]), Some(ids[0])));
    d.break_link(ids[0]);
    assert_eq!(tb(&d, ids[2]).linked_prev, None);
}

#[test]
fn copies_keep_groups_and_links_among_themselves() {
    let mut d = doc();
    let (a, b) = (d.insert(text("one")), d.insert(text("")));
    d.link_boxes(a, b).unwrap();
    d.group(&[a, b]);
    let copy = d.duplicate(&[a]);
    assert_eq!(copy.len(), 2);
    assert_eq!(tb(&d, copy[0]).linked_next, Some(copy[1]));
    let g = |id| d.find_object(id).unwrap().group_id;
    assert!(g(copy[0]) == g(copy[1]) && g(copy[0]) != g(a));
    d.copy_page(0);
    let ids: Vec<u64> = d.pages.iter().flat_map(|p| &p.objects).map(|o| o.id).collect();
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 8, "every id is its own");
    // A copied tail of a chain does not point back into it.
    d.active_page = 0;
    let tail = d.objects()[1].clone();
    let lone = d.paste(&[tail], [0.0, 0.0]);
    assert_eq!(tb(&d, lone[0]).linked_prev, None);
}

#[test]
fn deleting_a_page_keeps_a_story_that_crosses_it() {
    let mut d = doc();
    let a = d.insert(text("story text"));
    d.add_blank_page(0);
    let b = d.insert(text(""));
    d.link_boxes(a, b).unwrap();
    assert!(d.remove_page(0));
    assert_eq!(tb(&d, b).text, "story text");
    assert!(!d.remove_page(0), "the last page stays");
}

#[test]
fn a_building_block_comes_apart_into_the_same_picture() {
    let mut d = Publication::from_template(TemplateKind::Newsletter);
    let draw = |d: &Publication| crate::raster::to_image(&Renderer::new(d, RenderOptions::default()).page(0), 72.0, Some([255; 4])).unwrap();
    let before = draw(&d);
    let blocks: Vec<u64> = d.objects().iter().filter(|o| matches!(o.kind, PubObjectKind::BuildingBlock(_))).map(|o| o.id).collect();
    for b in blocks {
        assert!(d.ungroup(&[b]).len() > 1);
    }
    assert!(!d.objects().iter().any(|o| matches!(o.kind, PubObjectKind::BuildingBlock(_))));
    assert_eq!(before, draw(&d));
}

#[test]
fn find_and_replace_everywhere() {
    let mut d = doc();
    let a = d.insert(text("Cat, cat and CATALOG. İcat"));
    d.find_object_mut(a).map(text_of_mut).unwrap().unwrap().rich.format(5..8, &CharPatch { bold: Some(true), ..Default::default() });
    let mut t = rect(0.0, 0.0, 10.0, 10.0);
    t.kind = PubObjectKind::Table(TableData {
        rows: 1,
        cols: 1,
        cells: vec![vec!["the cat".into()]],
        header_row: false,
        header_fill: [0; 4],
        stripe_fill: [0; 4],
        border_color: [0; 4],
        border_width: 1.0,
        font_size: 10.0,
        layout: TableLayout::default(),
    });
    d.insert(t);
    let loose = FindOptions::default();
    assert_eq!(d.find_text("cat", &loose).len(), 5);
    let word = FindOptions { whole_word: true, match_case: false };
    assert_eq!(d.find_text("cat", &word).len(), 3);
    assert_eq!(d.find_text("cat", &FindOptions { match_case: true, whole_word: true }).len(), 2);
    assert_eq!(d.find_text("", &loose).len(), 0);
    assert_eq!(d.replace_all("cat", "mouse", &word), 3);
    assert_eq!(tb(&d, a).text, "mouse, mouse and CATALOG. İcat");
    assert_eq!(tb(&d, a).rich.spans[0].end - tb(&d, a).rich.spans[0].start, 5, "the new word is bold as the old one was");
    // Replacing a word by something containing it must not go on for ever.
    assert_eq!(d.replace_all("mouse", "mousemouse", &word), 3);
}

#[test]
fn changing_case_keeps_formatting() {
    let mut t = TextBoxData { text: "straße one. two three's".into(), ..Default::default() };
    t.rich.format(0..7, &CharPatch { bold: Some(true), ..Default::default() });
    let end = t.change_case(0..7, CaseOp::Upper);
    assert_eq!((&t.text[..end], end), ("STRASSE", 7));
    assert_eq!((t.rich.spans[0].start, t.rich.spans[0].end), (0, 7));
    let n = t.text.len();
    t.change_case(0..n, CaseOp::Sentence);
    assert_eq!(t.text, "Strasse one. Two three's");
    t.change_case(0..n, CaseOp::Title);
    assert_eq!(t.text, "Strasse One. Two Three's");
    t.change_case(0..3, CaseOp::Toggle);
    assert!(t.text.starts_with("sTR"));
}

#[test]
fn selections_know_their_paragraphs() {
    let t = TextBoxData { text: "a\nbb\nc".into(), ..Default::default() };
    assert_eq!(t.paragraphs_in(0..0), 0..1);
    assert_eq!(t.paragraphs_in(0..2), 0..1, "ending at a paragraph's start leaves it out");
    assert_eq!(t.paragraphs_in(0..3), 0..2);
    assert_eq!(t.paragraphs_in(5..6), 2..3);
}

fn table(rows: usize, cols: usize) -> TableData {
    let cells = (0..rows).map(|r| (0..cols).map(|c| format!("{r}{c}")).collect()).collect();
    TableData {
        rows,
        cols,
        cells,
        header_row: true,
        header_fill: [0; 4],
        stripe_fill: [0; 4],
        border_color: [0; 4],
        border_width: 1.0,
        font_size: 10.0,
        layout: TableLayout::default(),
    }
}

#[test]
fn table_rows_and_columns_carry_their_formatting() {
    let mut t = table(3, 3);
    t.layout.row_heights = vec![1.0, 2.0, 3.0];
    t.style_cell(1, 1, |s| s.fill = Some([1; 4]));
    assert!(t.merge_cells(1, 1, 2, 2));
    assert_eq!(t.cells[1][1], "11\n12\n21\n22");
    t.insert_row(0);
    t.insert_col(2);
    assert_eq!(t.layout.merges[0], CellMerge { row: 2, col: 1, rows: 2, cols: 3 }, "a column inside a merged cell widens it");
    assert_eq!(t.cell_style(2, 1).fill, Some([1; 4]));
    assert_eq!(t.layout.row_heights, [1.0, 1.0, 2.0, 3.0]);
    t.delete_row(3);
    assert_eq!(t.layout.merges[0].rows, 1);
    t.delete_row(2);
    assert!(t.layout.merges.is_empty() && t.cell_style(2, 1).fill.is_none());
    assert_eq!((t.rows, t.cols, t.cells.len(), t.cells[0].len()), (2, 4, 2, 4));
}

#[test]
fn merging_grows_over_partly_covered_cells_and_splits_back() {
    let mut t = table(4, 4);
    t.merge_cells(0, 0, 1, 1);
    assert!(t.merge_cells(1, 1, 2, 2));
    assert_eq!(t.layout.merges, [CellMerge { row: 0, col: 0, rows: 3, cols: 3 }]);
    assert!(!t.merge_cells(3, 3, 3, 3) && !t.merge_cells(0, 0, 9, 9));
    assert!(t.split_cell(2, 2) && !t.split_cell(2, 2));
}

#[test]
fn spreadsheet_cells_paste_into_a_growing_table() {
    let mut t = table(2, 2);
    t.paste_cells(1, 1, "a\tb\r\nc\td\n");
    assert_eq!((t.rows, t.cols), (3, 3));
    assert_eq!((t.cells[1][1].as_str(), t.cells[2][2].as_str()), ("a", "d"));
}

#[test]
fn colour_schemes_replace_only_their_own_colours() {
    let mut d = doc();
    let pal = d.palette();
    let mut a = rect(0.0, 0.0, 10.0, 10.0);
    if let PubObjectKind::Shape(s) = &mut a.kind {
        s.fill = [pal.primary[0], pal.primary[1], pal.primary[2], 99];
    }
    let (a, b) = (d.insert(a), d.insert(rect(0.0, 0.0, 5.0, 5.0)));
    d.set_color_scheme(ColorSchemeId::Berry);
    let fill = |id| match &d.find_object(id).unwrap().kind {
        PubObjectKind::Shape(s) => s.fill,
        _ => unreachable!(),
    };
    let new = ColorSchemeId::Berry.palette().primary;
    assert_eq!(fill(a), [new[0], new[1], new[2], 99], "its transparency stays");
    assert_eq!(fill(b), [10, 20, 30, 255]);
}

#[test]
fn changing_the_template_loses_nothing() {
    let mut d = doc();
    for s in ["first", "second", "third", "fourth", "fifth"] {
        d.insert(text(s));
    }
    d.insert(rect(0.0, 0.0, 10.0, 10.0));
    d.change_template(TemplateKind::EventFlyer);
    let all: Vec<&str> = d.pages.iter().flat_map(|p| &p.objects).filter_map(text_of).map(|t| t.text.as_str()).collect();
    for s in ["first", "second", "third", "fourth", "fifth"] {
        assert!(all.contains(&s), "{s} is gone: {all:?}");
    }
    let ids: Vec<u64> = d.pages.iter().flat_map(|p| &p.objects).map(|o| o.id).collect();
    assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len());
}

#[test]
fn merging_to_a_new_publication_fills_in_every_record() {
    let mut d = doc();
    d.mail_merge = crate::merge::MailMergeState::default();
    d.insert(text("Dear <<First Name>>, page <<Page Number>>"));
    d.mail_merge.rows[1].include = false;
    let m = d.merged();
    let all: Vec<&str> = m.pages.iter().flat_map(|p| &p.objects).filter_map(text_of).map(|t| t.text.as_str()).collect();
    assert_eq!(all, ["Dear Jordan, page <<Page Number>>", "Dear Taylor, page <<Page Number>>"]);
}

#[test]
fn catalog_pages_repeat_the_entry() {
    let mut d = doc();
    d.mail_merge = crate::merge::MailMergeState::default();
    let a = d.insert(text("<<First Name>>"));
    assert!(d.catalog_merge(&[], 2, 1).is_err());
    assert_eq!(d.catalog_merge(&[a], 2, 1).unwrap(), 2, "three records, two to a page");
    let names: Vec<&str> = d.pages[1..].iter().flat_map(|p| &p.objects).filter_map(text_of).map(|t| t.text.as_str()).collect();
    assert_eq!(names, ["Jordan", "Morgan", "Taylor"]);
    let [pw, ..] = d.page_dims_pt();
    assert!(d.pages[1].objects.iter().all(|o| o.rect_pt[0] >= 36.0 && o.rect_pt[0] + o.rect_pt[2] <= pw - 35.9));
}

#[test]
fn growing_boxes_fit_their_text() {
    let mut d = doc();
    let mut o = text(&"many words ".repeat(40));
    text_of_mut(&mut o).unwrap().rich.fit = TextFit::GrowBox;
    let id = d.insert(o);
    d.settle(id);
    assert!(at(&d, id)[3] > 200.0);
    assert!(d.overflowing().is_empty());
}

#[test]
fn master_objects_are_the_active_ones_in_master_view() {
    let mut d = doc();
    d.editing_master = true;
    let id = d.insert(rect(0.0, 0.0, 5.0, 5.0));
    assert_eq!((d.masters[0].objects.len(), d.pages[0].objects.len()), (1, 0));
    d.move_by(&[id], 3.0, 0.0);
    assert_eq!(d.masters[0].objects[0].rect_pt[0], 3.0);
    let m = d.add_master(Some(d.masters[0].id));
    d.pages[0].master_id = Some(m);
    assert!(d.remove_master(m));
    assert_eq!(d.pages[0].master_id, Some(d.masters[0].id));
    assert!(!d.remove_master(d.masters[0].id), "one master always stays");
}

#[test]
fn scaling_the_page_scales_its_text() {
    let mut d = doc();
    let id = d.insert(text("x"));
    d.resize_pages(PageSizePreset::Custom(306.0, 396.0), Orientation::Portrait, true);
    assert_eq!((at(&d, id)[2], tb(&d, id).font_size), (50.0, 6.0));
}

#[test]
fn table_designs_apply_and_clear() {
    let p = ColorSchemeId::Office.palette();
    let mut t = table(3, 3);
    for (f, name) in TableFormat::ALL {
        f.apply(&mut t, &p);
        assert!(t.rows == 3 && t.cells[2][2] == "22", "{name}");
    }
    TableFormat::FirstColumn.apply(&mut t, &p);
    assert_eq!(t.cell_style(1, 0).fill, Some(p.accent2));
    TableFormat::Banded.apply(&mut t, &p);
    assert_eq!(t.cell_style(1, 0).fill, None);
}

#[test]
fn every_page_size_can_be_used() {
    for (kind, sizes) in PageSizePreset::MORE {
        for (name, size) in *sizes {
            let mut d = Publication::from_template(TemplateKind::Newsletter);
            d.resize_pages(PageSizePreset::Custom(size[0], size[1]), Orientation::of(*size), true);
            assert_eq!(d.page_dims_pt(), *size, "{kind}: {name}");
            let m = d.margins;
            assert!(m.left + m.right < size[0] && m.top + m.bottom < size[1], "{kind}: {name} has no room between its margins");
        }
    }
}
