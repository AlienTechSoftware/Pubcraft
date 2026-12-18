//! Built-in layouts made with editable publication objects.
use super::*;

const CLEAR: Rgba = [0; 4];

fn text(content: &str, size: f32, color: Rgba, bold: bool) -> TextBoxData {
    TextBoxData { text: content.to_owned(), font_size: size, color, bold, margin_pt: 0.0, ..Default::default() }
}

pub(super) fn letterhead() -> Publication {
    let mut doc = build_blank_template("Studio_Letterhead.pubx", PageSizePreset::Letter, Orientation::Portrait);
    let scheme = ColorSchemeId::Foundry;
    let pal = scheme.palette();
    doc.color_scheme = scheme;
    doc.masters[0].accent = pal.primary;
    doc.masters[0].objects = vec![
        tpl_shape(10, "Masthead square", [42.0, 43.0, 31.0, 31.0], ShapeKind::Rectangle, pal.primary, CLEAR, 0.0),
        tpl_text(11, "Organization", [86.0, 42.0, 470.0, 40.0], text("Alder Letterpress", 27.0, pal.text_dark, true)),
        tpl_shape(12, "Masthead rule", [42.0, 92.0, 528.0, 2.0], ShapeKind::Rectangle, pal.muted, CLEAR, 0.0),
        tpl_shape(13, "Footer rule", [42.0, 722.0, 528.0, 2.0], ShapeKind::Rectangle, pal.muted, CLEAR, 0.0),
        tpl_text(
            14,
            "Contact details",
            [42.0, 736.0, 528.0, 24.0],
            text("Alder Letterpress   /   hello@example.org   /   example.org", 10.0, pal.text_dark, false),
        ),
    ];
    doc.pages[0].objects = vec![tpl_text(
        15,
        "Letter",
        [42.0, 126.0, 528.0, 572.0],
        text(
            "15 April 2027\n\nDear Reader,\n\nWrite your letter here. The masthead and contact details are on the master page.\n\nSincerely,\nYour name",
            12.0,
            pal.text_dark,
            false,
        ),
    )];
    doc.next_id = 16;
    doc
}

pub(super) fn research_poster() -> Publication {
    let mut doc = build_blank_template("Research_Poster.pubx", PageSizePreset::A3, Orientation::Landscape);
    let scheme = ColorSchemeId::Aqua;
    let pal = scheme.palette();
    doc.color_scheme = scheme;
    doc.guides.columns = 3;
    doc.guides.col_gutter = 22.0;
    let white = [255; 4];
    let mut objects = vec![
        tpl_shape(10, "Title band", [36.0, 36.0, 1118.0, 166.0], ShapeKind::Rectangle, pal.secondary, CLEAR, 0.0),
        tpl_text(11, "Poster title", [60.0, 58.0, 1048.0, 66.0], text("A cooler route to school", 49.0, white, true)),
        tpl_text(
            12,
            "Authors and affiliation",
            [62.0, 137.0, 1010.0, 44.0],
            text("Neighborhood Field Lab  /  Outdoor temperature survey", 22.0, white, false),
        ),
    ];
    for (i, heading, body) in [
        (
            0,
            "01   Question",
            "Which walking routes offer the most afternoon shade?\n\nWe compared three routes connecting the library and the school.",
        ),
        (
            1,
            "02   Method",
            "Volunteers measured surface temperatures at each stop between 2 and 4 p.m.\n\nRecord the weather, the surface material, and whether the stop is in full sun.",
        ),
        (2, "03   Results", "Average temperature by route (degrees C). Replace these example readings with your own data."),
    ] {
        let x = 36.0 + i as f32 * 380.0;
        let id = 20 + i * 3;
        objects.extend([
            tpl_shape(id, "Column rule", [x, 228.0, 358.0, 5.0], ShapeKind::Rectangle, pal.primary, CLEAR, 0.0),
            tpl_text(id + 1, heading, [x, 249.0, 358.0, 58.0], text(heading, 29.0, pal.text_dark, true)),
            tpl_text(id + 2, "Column text", [x, 323.0, 340.0, 178.0], text(body, 18.0, pal.text_dark, false)),
        ]);
    }
    for (i, label, value) in [(0, "Park   24", 24.0), (1, "Canal   28", 28.0), (2, "Main Street   33", 33.0)] {
        let y = 508.0 + i as f32 * 64.0;
        objects.push(tpl_text(32 + i * 2, "Route reading", [796.0, y, 350.0, 26.0], text(label, 16.0, pal.text_dark, true)));
        objects.push(tpl_shape(33 + i * 2, "Temperature bar", [796.0, y + 28.0, value * 9.0, 12.0], ShapeKind::Rectangle, pal.primary, CLEAR, 0.0));
    }
    objects.push(tpl_text(
        39,
        "Conclusion",
        [36.0, 740.0, 1118.0, 52.0],
        text("Takeaway  /  The park route was coolest during our afternoon survey.", 23.0, pal.text_dark, true),
    ));
    doc.pages[0].objects = objects;
    doc.next_id = 40;
    doc
}

pub(super) fn name_badges() -> Publication {
    let mut doc = build_blank_template("Name_Badges.pubx", PageSizePreset::Letter, Orientation::Portrait);
    let scheme = ColorSchemeId::Berry;
    let pal = scheme.palette();
    doc.color_scheme = scheme;
    let mut objects = Vec::new();
    for (i, name) in ["Alex Rivera", "Jordan Chen", "Morgan Silva", "Frankie Ali", "Casey Brooks", "Taylor Singh"].into_iter().enumerate() {
        let x = 42.0 + (i % 2) as f32 * 272.0;
        let y = 54.0 + (i / 2) as f32 * 234.0;
        let id = 10 + i as u64 * 5;
        objects.extend([
            tpl_shape(id, "Cut border", [x, y, 256.0, 204.0], ShapeKind::Rectangle, [255; 4], pal.muted, 0.75),
            tpl_shape(id + 1, "Color band", [x + 1.0, y + 1.0, 254.0, 10.0], ShapeKind::Rectangle, pal.primary, CLEAR, 0.0),
            tpl_text(id + 2, "Event", [x + 20.0, y + 29.0, 216.0, 26.0], text("MAKERS EXCHANGE", 11.0, pal.secondary, true)),
            tpl_text(id + 3, "Attendee name", [x + 20.0, y + 70.0, 216.0, 58.0], text(name, 26.0, pal.text_dark, true)),
            tpl_text(id + 4, "Affiliation", [x + 20.0, y + 145.0, 216.0, 32.0], text("Community Workshop", 13.0, pal.text_dark, false)),
        ]);
    }
    doc.pages[0].objects = objects;
    doc.next_id = 40;
    doc
}
