//! Deterministic large-publication workload builders shared by `bench_large` and `bench_smoke`.

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};
use pubcraft_core::blocks;
use pubcraft_core::model::{
    ColorSchemeId, Orientation, PageBackground, PageSizePreset, PictureData, PlaceholderArt, PubObject, PubObjectKind, Publication, ShapeData,
    ShapeKind, TableData, TableLayout, TemplateKind, TextAlign, TextBoxData, TextWrap,
};
use pubcraft_core::props::{ImageBytes, ObjectProps, PictureEdit, RichText, ShapeStyle};

/// Workload family to build and measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkloadKind {
    Pages,
    LinkedStory,
    Images,
}

impl WorkloadKind {
    pub const ALL: [Self; 3] = [Self::Pages, Self::LinkedStory, Self::Images];

    pub fn cli_name(self) -> &'static str {
        match self {
            Self::Pages => "pages",
            Self::LinkedStory => "linked-story",
            Self::Images => "images",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Pages => "Many pages",
            Self::LinkedStory => "Long linked stories",
            Self::Images => "Many images",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pages" => Some(Self::Pages),
            "linked-story" | "linked_story" => Some(Self::LinkedStory),
            "images" => Some(Self::Images),
            _ => None,
        }
    }

    pub fn presets(self) -> &'static [(&'static str, usize)] {
        match self {
            Self::Pages => &[("small", 25), ("medium", 100), ("large", 250)],
            Self::LinkedStory => &[("small", 10), ("medium", 40), ("large", 100)],
            Self::Images => &[("small", 20), ("medium", 60), ("large", 150)],
        }
    }
}

const WORDS: &[&str] = &[
    "architecture",
    "publication",
    "typography",
    "newsletter",
    "editorial",
    "paragraph",
    "column",
    "margin",
    "baseline",
    "heading",
    "caption",
    "illustration",
    "catalogue",
    "quarterly",
    "community",
    "workshop",
    "printing",
    "portfolio",
    "presswork",
    "composition",
    "kerning",
    "leading",
    "folio",
    "spread",
    "section",
    "chapter",
    "document",
    "narrative",
    "structure",
    "balance",
    "contrast",
    "alignment",
    "proximity",
    "hierarchy",
    "rhythm",
    "clarity",
    "readable",
    "measured",
    "consistent",
    "flexible",
    "durable",
    "crafted",
    "modern",
    "classic",
    "horizon",
    "pavilion",
    "courtyard",
    "timber",
    "stonework",
    "lantern",
    "archive",
    "edition",
    "chronicle",
    "bulletin",
    "dispatch",
    "schedule",
    "directory",
    "reference",
    "meadow",
    "harbor",
    "summit",
    "valley",
    "bridge",
    "station",
];

/// Generate deterministic English-like prose of `word_count` words with paragraph breaks.
pub fn generate_prose(word_count: usize, seed: usize) -> String {
    if word_count == 0 {
        return String::new();
    }
    let mut out = String::with_capacity(word_count * 8);
    let mut state = (seed as u64).wrapping_mul(6364136223846793005).wrapping_add(1);
    for i in 0..word_count {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let word = WORDS[((state >> 32) as usize + i) % WORDS.len()];
        if i > 0 {
            if i % 64 == 0 {
                out.push_str("\n\n");
            } else {
                out.push(' ');
            }
        }
        if i == 0 || i % 64 == 0 || i % 16 == 0 {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                for up in first.to_uppercase() {
                    out.push(up);
                }
                out.push_str(chars.as_str());
            }
        } else {
            out.push_str(word);
        }
        if i % 16 == 15 || i + 1 == word_count {
            out.push('.');
        } else if i % 8 == 4 {
            out.push(',');
        }
    }
    out
}

fn base_publication(title: &str) -> Publication {
    let mut doc = Publication::from_template(TemplateKind::BlankLetter);
    doc.title = title.to_owned();
    doc.page_size = PageSizePreset::Letter;
    doc.orientation = Orientation::Portrait;
    doc.color_scheme = ColorSchemeId::Metro;
    if let Some(master) = doc.masters.first_mut() {
        master.header_text = format!("PUBCRAFT BENCHMARK  •  {}", title.to_uppercase());
        master.footer_text = "Performance Envelope".to_owned();
        master.show_page_number = true;
        master.accent = ColorSchemeId::Metro.palette().primary;
    }
    doc
}

fn make_object(id: u64, name: String, rect_pt: [f32; 4], kind: PubObjectKind) -> PubObject {
    PubObject {
        id,
        name,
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

fn body_textbox(text: String, font_size: f32, hyphenate: bool) -> TextBoxData {
    TextBoxData {
        text,
        font_family: "Sans".to_owned(),
        font_size,
        bold: false,
        italic: false,
        underline: false,
        strikethrough: false,
        color: [34, 37, 38, 255],
        align: TextAlign::Left,
        line_spacing: 1.25,
        bulleted: false,
        margin_pt: 6.0,
        fill: [255, 255, 255, 255],
        stroke: [210, 214, 218, 255],
        stroke_width: 0.5,
        hyphenate,
        wrap: TextWrap::Square,
        linked_next: None,
        linked_prev: None,
        rich: RichText::default(),
    }
}

/// Build a publication with `page_count` populated pages (headings, two text columns, banner, table, placeholder art).
pub fn build_many_pages(page_count: usize) -> Publication {
    let page_count = page_count.max(1);
    let mut doc = base_publication(&format!("Many Pages ({page_count})"));
    let pal = doc.palette();

    for p in 0..page_count {
        if p > 0 {
            doc.add_blank_page(p - 1);
        }
        let mut objs = Vec::with_capacity(6);

        let mut heading = blocks::label(
            [36.0, 36.0, 540.0, 32.0],
            &format!("Section {}: Quarterly Dispatch — Page {}", (p / 5) + 1, p + 1),
            16.0,
            pal.primary,
            TextAlign::Left,
            pubcraft_core::props::VAlign::Middle,
        );
        heading.id = doc.alloc_id();
        if let PubObjectKind::TextBox(t) = &mut heading.kind {
            t.bold = true;
        }
        objs.push(heading);

        let left_id = doc.alloc_id();
        objs.push(make_object(
            left_id,
            format!("Column A p{}", p + 1),
            [36.0, 78.0, 260.0, 256.0],
            PubObjectKind::TextBox(body_textbox(generate_prose(90, p * 2 + 1), 10.5, true)),
        ));

        let right_id = doc.alloc_id();
        objs.push(make_object(
            right_id,
            format!("Column B p{}", p + 1),
            [316.0, 78.0, 260.0, 256.0],
            PubObjectKind::TextBox(body_textbox(generate_prose(90, p * 2 + 2), 10.5, true)),
        ));

        let banner_id = doc.alloc_id();
        objs.push(make_object(
            banner_id,
            format!("Accent Rule p{}", p + 1),
            [36.0, 348.0, 540.0, 28.0],
            PubObjectKind::Shape(ShapeData {
                shape_kind: ShapeKind::RoundedRect,
                fill: pal.accent2,
                fill_end: None,
                stroke: pal.primary,
                stroke_width: 0.75,
                dashed: false,
                corner_radius: 4.0,
                style: ShapeStyle::default(),
            }),
        ));

        let table_id = doc.alloc_id();
        objs.push(make_object(
            table_id,
            format!("Summary Table p{}", p + 1),
            [36.0, 390.0, 540.0, 128.0],
            PubObjectKind::Table(TableData {
                rows: 4,
                cols: 3,
                cells: vec![
                    vec!["Item".into(), "Region".into(), "Metric".into()],
                    vec![format!("Batch {}", p + 1), "North".into(), format!("{}", (p + 1) * 12)],
                    vec![format!("Issue {}", p + 1), "Central".into(), format!("{}", (p + 1) * 19)],
                    vec![format!("Press {}", p + 1), "South".into(), format!("{}", (p + 1) * 7)],
                ],
                header_row: true,
                header_fill: pal.primary,
                stripe_fill: pal.accent2,
                border_color: [194, 204, 204, 255],
                border_width: 0.75,
                font_size: 9.5,
                layout: TableLayout::default(),
            }),
        ));

        let art_id = doc.alloc_id();
        objs.push(make_object(
            art_id,
            format!("Placeholder Frame p{}", p + 1),
            [36.0, 532.0, 540.0, 196.0],
            PubObjectKind::Picture(PictureData {
                title: format!("Figure {}", p + 1),
                caption: format!("Page {} diagram placeholder", p + 1),
                art: PlaceholderArt::ScenicMountain,
                tint: pal.primary,
                border_color: [188, 196, 200, 255],
                border_width: 0.75,
                show_caption: true,
                image_png: None,
                credit: None,
                field: None,
                edit: PictureEdit::default(),
            }),
        ));

        doc.pages[p].background = PageBackground::default();
        doc.pages[p].objects = objs;
    }

    doc.active_page = 0;
    doc
}

/// Build a publication with `frame_count` linked text frames (1 per page) carrying a single continuous story.
pub fn build_long_linked_story(frame_count: usize) -> Publication {
    let frame_count = frame_count.max(2);
    let mut doc = base_publication(&format!("Linked Story ({frame_count} frames)"));
    let pal = doc.palette();

    // ~750 words per 504x684 pt frame ensures the story flows across the entire chain.
    let total_words = frame_count * 750;
    let full_story = generate_prose(total_words, 42);

    let mut frame_ids = Vec::with_capacity(frame_count);
    for p in 0..frame_count {
        if p > 0 {
            doc.add_blank_page(p - 1);
        }
        let mut heading = blocks::label(
            [54.0, 28.0, 504.0, 20.0],
            &format!("Chapter Flow — Frame {} of {frame_count}", p + 1),
            10.0,
            pal.primary,
            TextAlign::Left,
            pubcraft_core::props::VAlign::Middle,
        );
        heading.id = doc.alloc_id();
        if let PubObjectKind::TextBox(t) = &mut heading.kind {
            t.bold = true;
        }

        let frame_id = doc.alloc_id();
        let text = if p == 0 { full_story.clone() } else { String::new() };
        let frame = make_object(
            frame_id,
            format!("Story Frame {}", p + 1),
            [54.0, 54.0, 504.0, 684.0],
            PubObjectKind::TextBox(body_textbox(text, 11.0, true)),
        );
        doc.pages[p].objects = vec![heading, frame];
        frame_ids.push(frame_id);
    }

    for pair in frame_ids.windows(2) {
        doc.link_boxes(pair[0], pair[1]).expect("linked frame chain should link cleanly");
    }

    doc.active_page = 0;
    doc
}

/// Generate a unique, deterministic JPEG image of size `width x height` for index `idx`.
pub fn generate_jpeg(idx: usize, width: u32, height: u32) -> ImageBytes {
    let mut img = RgbImage::new(width, height);
    let r_off = ((idx * 53) % 180) as u8;
    let g_off = ((idx * 97) % 180) as u8;
    let b_off = ((idx * 139) % 180) as u8;
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let wave = (((x + y + (idx as u32 * 17)) / 16) % 2) as u8 * 24;
        let fine = (((x * 7 + y * 13 + idx as u32) % 19) as u8).saturating_mul(2);
        let r = r_off.saturating_add(((x * 70) / width.max(1)) as u8).saturating_add(wave).saturating_add(fine);
        let g = g_off.saturating_add(((y * 70) / height.max(1)) as u8).saturating_add(fine);
        let b = b_off.saturating_add((((x ^ y) * 30) / width.max(1)) as u8).saturating_add(wave);
        *pixel = Rgb([r, g, b]);
    }
    let mut buf = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, 82);
    encoder.encode_image(&img).expect("JPEG encode succeeds");
    ImageBytes::new(buf)
}

/// Build a publication containing `image_count` distinct embedded JPEG images arranged 4 per page.
pub fn build_many_images(image_count: usize) -> Publication {
    build_many_images_sized(image_count, 640, 480)
}

/// Build a publication containing `image_count` distinct embedded JPEG images of dimensions `img_w x img_h`.
pub fn build_many_images_sized(image_count: usize, img_w: u32, img_h: u32) -> Publication {
    let image_count = image_count.max(1);
    let per_page = 4usize;
    let page_count = image_count.div_ceil(per_page);
    let mut doc = base_publication(&format!("Many Images ({image_count})"));
    let pal = doc.palette();

    let slots = [[36.0, 80.0, 260.0, 290.0], [316.0, 80.0, 260.0, 290.0], [36.0, 390.0, 260.0, 290.0], [316.0, 390.0, 260.0, 290.0]];

    for p in 0..page_count {
        if p > 0 {
            doc.add_blank_page(p - 1);
        }
        let mut objs = Vec::with_capacity(5);
        let mut heading = blocks::label(
            [36.0, 36.0, 540.0, 28.0],
            &format!("Photo Catalogue — Sheet {} of {page_count}", p + 1),
            15.0,
            pal.primary,
            TextAlign::Left,
            pubcraft_core::props::VAlign::Middle,
        );
        heading.id = doc.alloc_id();
        if let PubObjectKind::TextBox(t) = &mut heading.kind {
            t.bold = true;
        }
        objs.push(heading);

        for (slot_idx, &slot_rect) in slots.iter().enumerate() {
            let img_idx = p * per_page + slot_idx;
            if img_idx >= image_count {
                break;
            }
            let bytes = generate_jpeg(img_idx, img_w, img_h);
            let id = doc.alloc_id();
            objs.push(make_object(
                id,
                format!("Plate {}", img_idx + 1),
                slot_rect,
                PubObjectKind::Picture(PictureData {
                    title: format!("Plate {}", img_idx + 1),
                    caption: format!("Embedded plate #{} ({img_w}x{img_h} JPEG)", img_idx + 1),
                    art: PlaceholderArt::Empty,
                    tint: pal.primary,
                    border_color: [190, 196, 200, 255],
                    border_width: 0.75,
                    show_caption: true,
                    image_png: Some(bytes),
                    credit: None,
                    field: None,
                    edit: PictureEdit::default(),
                }),
            ));
        }
        doc.pages[p].objects = objs;
    }

    doc.active_page = 0;
    doc
}
