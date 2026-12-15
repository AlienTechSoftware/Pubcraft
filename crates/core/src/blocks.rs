//! Building blocks taken apart into ordinary objects.
//!
//! Drawing a block and ungrouping it use the same parts, so a block looks the same before and
//! after it is converted.

use chrono::{Datelike, NaiveDate};

use crate::dates::{Locale, NameLength, Weekday};

use crate::model::*;

fn object(rect_pt: [f32; 4], name: &str, kind: PubObjectKind) -> PubObject {
    PubObject {
        id: 0,
        name: name.to_owned(),
        rect_pt,
        rotation_deg: 0.0,
        opacity: 1.0,
        shadow: false,
        locked: false,
        visible: true,
        group_id: None,
        kind,
        props: ObjectProps::default(),
    }
}

/// A plain rectangle.
pub fn rectangle(rect: [f32; 4], fill: Rgba, stroke: Rgba, width: f32) -> PubObject {
    object(rect, "Rectangle", PubObjectKind::Shape(shape("rect", fill, stroke, width)))
}

pub fn shape(preset: &str, fill: Rgba, stroke: Rgba, stroke_width: f32) -> ShapeData {
    ShapeData {
        shape_kind: ShapeKind::Rectangle,
        fill,
        fill_end: None,
        stroke,
        stroke_width,
        dashed: false,
        corner_radius: 0.0,
        style: ShapeStyle { preset: Some(preset.to_owned()), ..Default::default() },
    }
}

/// A text box without a frame. `size` is the font size.
pub fn label(rect: [f32; 4], text: &str, size: f32, color: Rgba, align: TextAlign, valign: VAlign) -> PubObject {
    let tb = TextBoxData {
        text: text.to_owned(),
        font_family: String::new(),
        font_size: size,
        color,
        align,
        line_spacing: 1.2,
        margin_pt: 0.0,
        rich: RichText { valign, ..Default::default() },
        ..Default::default()
    };
    object(rect, "Text", PubObjectKind::TextBox(tb))
}

const WHITE: Rgba = [255, 255, 255, 255];
const NONE: Rgba = [0, 0, 0, 0];

/// The objects a block placed at `rect` is made of, back to front. Their ids are 0.
pub fn parts(bb: &BuildingBlockData, rect: [f32; 4]) -> Vec<PubObject> {
    parts_with_locale(bb, rect, Locale::resolve(bb.locale.as_deref()))
}

pub(crate) fn parts_with_locale(bb: &BuildingBlockData, rect: [f32; 4], locale: Locale) -> Vec<PubObject> {
    let [x, y, w, h] = rect;
    let mut out = Vec::new();
    match bb.block_kind {
        BuildingBlockKind::HeaderBanner => {
            let top = h * 0.66;
            out.push(rectangle(rect, bb.background, NONE, 0.0));
            out.push(rectangle([x, y, w, top], bb.accent, NONE, 0.0));
            let mut title = label([x + 14.0, y, (w - 28.0).max(1.0), top], &bb.title, 22.0, bb.text_color, TextAlign::Left, VAlign::Middle);
            shrink(&mut title, true);
            out.push(title);
            let mut body = label([x + 14.0, y + top, (w - 28.0).max(1.0), h - top], &bb.body, 9.5, bb.text_color, TextAlign::Left, VAlign::Middle);
            shrink(&mut body, false);
            out.push(body);
        }
        BuildingBlockKind::PullQuote => {
            out.push(rectangle(rect, bb.background, NONE, 0.0));
            out.push(rectangle([x, y, 5.0_f32.min(w), h], bb.accent, NONE, 0.0));
            let mut title = label([x + 12.0, y + 7.0, (w - 20.0).max(1.0), 12.0], &bb.title, 8.5, bb.accent, TextAlign::Left, VAlign::Top);
            shrink(&mut title, true);
            out.push(title);
            let mut body =
                label([x + 12.0, y + 22.0, (w - 20.0).max(1.0), (h - 26.0).max(1.0)], &bb.body, 10.5, bb.text_color, TextAlign::Left, VAlign::Top);
            shrink(&mut body, false);
            if let PubObjectKind::TextBox(t) = &mut body.kind {
                t.italic = true;
            }
            out.push(body);
        }
        BuildingBlockKind::Sidebar => {
            let head = 24.0_f32.min(h * 0.3);
            out.push(rectangle(rect, bb.background, bb.accent, 1.0));
            out.push(rectangle([x, y, w, head], bb.accent, NONE, 0.0));
            let mut title = label([x + 8.0, y, (w - 16.0).max(1.0), head], &bb.title, 10.5, WHITE, TextAlign::Left, VAlign::Middle);
            shrink(&mut title, true);
            out.push(title);
            let mut body = label(
                [x + 8.0, y + head + 8.0, (w - 16.0).max(1.0), (h - head - 12.0).max(1.0)],
                &bb.body,
                9.8,
                bb.text_color,
                TextAlign::Left,
                VAlign::Top,
            );
            shrink(&mut body, false);
            out.push(body);
        }
        BuildingBlockKind::CouponBox => {
            let mut frame = rectangle(rect, bb.background, bb.accent, 1.5);
            if let PubObjectKind::Shape(s) = &mut frame.kind {
                s.style.dash = DashKind::Dash;
            }
            out.push(frame);
            let mut title = label([x + 8.0, y + 12.0, (w - 16.0).max(1.0), 16.0], &bb.title, 11.5, bb.accent, TextAlign::Center, VAlign::Top);
            shrink(&mut title, true);
            out.push(title);
            let mut body =
                label([x + 10.0, y + 32.0, (w - 20.0).max(1.0), (h - 38.0).max(1.0)], &bb.body, 8.8, bb.text_color, TextAlign::Center, VAlign::Top);
            shrink(&mut body, false);
            out.push(body);
        }
        BuildingBlockKind::MonthlyCalendar { year, month } => {
            let head = 28.0_f32.min(h * 0.16);
            out.push(rectangle(rect, bb.background, NONE, 0.0));
            out.push(rectangle([x, y, w, head], bb.accent, NONE, 0.0));
            let mut title = label([x + 6.0, y, (w - 12.0).max(1.0), head], &bb.title, 12.0, WHITE, TextAlign::Center, VAlign::Middle);
            shrink(&mut title, true);
            if let PubObjectKind::TextBox(t) = &mut title.kind {
                t.rich.base.lang = locale.stored_tag();
            }
            out.push(title);
            let days = calendar_table_with_locale(year, month, bb, locale);
            let mut grid = object([x, y + head, w, (h - head).max(1.0)], "Days", PubObjectKind::Table(days));
            grid.name = format!("{} days", bb.title);
            out.push(grid);
        }
        BuildingBlockKind::BadgeRibbon => {
            let mut s = shape("roundRect", bb.accent, WHITE, 1.0);
            s.style.adjust = vec![12_000.0];
            out.push(object(rect, "Badge", PubObjectKind::Shape(s)));
            let mut title = label([x + 4.0, y, (w - 8.0).max(1.0), h], &bb.title, 11.0, WHITE, TextAlign::Center, VAlign::Middle);
            shrink(&mut title, false);
            out.push(title);
        }
    }
    out
}

fn shrink(o: &mut PubObject, bold: bool) {
    if let PubObjectKind::TextBox(t) = &mut o.kind {
        t.rich.fit = TextFit::ShrinkOnOverflow;
        t.bold = bold;
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (y, m) = if month >= 12 { (year.saturating_add(1), 1) } else { (year, month + 1) };
    NaiveDate::from_ymd_opt(y, m, 1).and_then(|d| d.pred_opt()).map_or(30, |d| d.day())
}

/// A month as a table of weeks in the block's locale (Sunday first when none is set).
pub fn calendar_table(year: i32, month: u32, bb: &BuildingBlockData) -> TableData {
    calendar_table_with_locale(year, month, bb, Locale::resolve(bb.locale.as_deref()))
}

fn calendar_table_with_locale(year: i32, month: u32, bb: &BuildingBlockData, locale: Locale) -> TableData {
    let month = month.clamp(1, 12);
    let dates = locale.dates();
    let first_day = dates.first_weekday();
    let first = Weekday::ALL.iter().position(|&d| d == first_day).unwrap_or(0);
    let start = NaiveDate::from_ymd_opt(year, month, 1).map_or(0, |d| (d.weekday().num_days_from_monday() as usize + 7 - first) % 7);
    let days = days_in_month(year, month) as usize;
    let weeks = (start + days).div_ceil(7);
    let names = Weekday::ALL.into_iter().cycle().skip(first).take(7).map(|day| dates.weekday_name(day, NameLength::Abbreviated));
    let mut cells = vec![names.collect()];
    for w in 0..weeks {
        cells.push(
            (0..7)
                .map(|d| {
                    let n = w * 7 + d;
                    if n >= start && n < start + days { (n - start + 1).to_string() } else { String::new() }
                })
                .collect(),
        );
    }
    let rows = weeks + 1;
    let mut layout = TableLayout { text_color: Some(bb.text_color), cell_margin: Some(3.0), ..Default::default() };
    // The weekday row is a narrow band above equal weeks.
    layout.row_heights = std::iter::once(0.45).chain(std::iter::repeat_n(1.0, weeks)).collect();
    for r in 0..rows {
        for c in 0..7 {
            let (align, valign) = if r == 0 { (TextAlign::Center, VAlign::Middle) } else { (TextAlign::Left, VAlign::Top) };
            let fill = if r == 0 { [242, 242, 242, 255] } else { bb.background };
            let lang = if r == 0 { locale.stored_tag() } else { None };
            let text = CharPatch { lang, ..Default::default() };
            layout.cells.push((r, c, CellStyle { align: Some(align), valign: Some(valign), fill: Some(fill), text, ..Default::default() }));
        }
    }
    TableData {
        rows,
        cols: 7,
        cells,
        header_row: false,
        header_fill: bb.accent,
        stripe_fill: bb.background,
        border_color: [208, 208, 208, 255],
        border_width: 0.5,
        font_size: 8.5,
        layout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(block_kind: BuildingBlockKind) -> BuildingBlockData {
        BuildingBlockData {
            block_kind,
            title: "Title".into(),
            body: "Body".into(),
            accent: [1, 2, 3, 255],
            background: WHITE,
            text_color: [0, 0, 0, 255],
            locale: None,
        }
    }

    #[test]
    fn calendars_start_on_the_right_weekday() {
        let t = calendar_table(2026, 12, &block(BuildingBlockKind::MonthlyCalendar { year: 2026, month: 12 }));
        assert_eq!(t.cells[1], ["", "", "1", "2", "3", "4", "5"], "1 December 2026 is a Tuesday");
        assert_eq!(t.cells.last().unwrap()[4], "31");
        assert_eq!((days_in_month(2024, 2), days_in_month(2100, 2), days_in_month(2026, 12)), (29, 28, 31));
        // February 2026 fills exactly four weeks.
        assert_eq!(calendar_table(2026, 2, &block(BuildingBlockKind::BadgeRibbon)).rows, 5);
    }

    #[test]
    fn localized_calendar_rotates_the_weekdays_and_the_dates_together() {
        let bb = block(BuildingBlockKind::MonthlyCalendar { year: 2026, month: 3 });
        let french = calendar_table_with_locale(2026, 3, &bb, Locale::French);
        assert_eq!(french.cells[0], ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."]);
        assert_eq!(french.cells[1], ["", "", "", "", "", "", "1"]);
        assert_eq!(french.cells.last().unwrap(), &["30", "31", "", "", "", "", ""]);
        assert_eq!(french.layout.cells[0].2.text.lang.as_deref(), Some("fr-FR"));
        assert_eq!(calendar_table_with_locale(2026, 3, &bb, Locale::SimplifiedChinese).cells[0][0], "周一");
    }

    #[test]
    fn parts_stay_inside_their_block() {
        for kind in [
            BuildingBlockKind::HeaderBanner,
            BuildingBlockKind::PullQuote,
            BuildingBlockKind::Sidebar,
            BuildingBlockKind::CouponBox,
            BuildingBlockKind::MonthlyCalendar { year: 2026, month: 2 },
            BuildingBlockKind::BadgeRibbon,
        ] {
            let parts = parts(&block(kind), [10.0, 20.0, 200.0, 150.0]);
            assert!(parts.len() >= 2);
            for p in parts {
                let [x, y, w, h] = p.rect_pt;
                assert!(x >= 10.0 && y >= 20.0 && x + w <= 210.01 && y + h <= 170.01, "{kind:?} {:?}", p.rect_pt);
            }
        }
    }
}
