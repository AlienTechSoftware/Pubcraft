//! What the Insert tab makes: new objects at their usual size and colours, and the building block
//! library.

use craft_drawingml::preset;
use qrcodegen::{QrCode, QrCodeEcc};

use crate::blocks::{self, label, rectangle};
use crate::dates::Locale;
use crate::model::*;

pub use craft_drawingml::preset::{CATALOG as SHAPES, Category as ShapeCategory, PresetInfo, is_line_like};
pub use craft_drawingml::warp::CATALOG as WARPS;

const NONE: Rgba = [0; 4];
const WHITE: Rgba = [255; 4];
/// Room kept between a new picture and the text around it: Publisher's 1/8 inch.
const WRAP_GAP: f32 = 9.0;

pub fn object(rect: [f32; 4], name: &str, kind: PubObjectKind) -> PubObject {
    let mut o = rectangle(rect, NONE, NONE, 0.0);
    (o.name, o.kind) = (name.to_owned(), kind);
    o
}

impl Publication {
    pub fn new_text_box(&self, rect: [f32; 4]) -> PubObject {
        let (_, body) = self.scheme_fonts();
        let tb = TextBoxData {
            text: String::new(),
            font_family: body,
            font_size: 11.0,
            color: self.palette().text_dark,
            line_spacing: 1.2,
            margin_pt: 2.88,
            fill: NONE,
            stroke: NONE,
            stroke_width: 0.0,
            ..Default::default()
        };
        object(rect, "Text Box", PubObjectKind::TextBox(tb))
    }

    pub fn new_shape(&self, preset: &str, rect: [f32; 4]) -> PubObject {
        let p = self.palette();
        let info = preset::info(preset);
        let line = is_line_like(preset);
        let s = blocks::shape(preset, if line { NONE } else { p.accent2 }, p.primary, if line { 1.5 } else { 1.0 });
        object(rect, info.map_or("Shape", |i| i.label), PubObjectKind::Shape(s))
    }

    /// A picture at its natural size, made to fit the page.
    pub fn new_picture(&self, bytes: ImageBytes, name: &str) -> Result<PubObject, String> {
        let img = crate::picture::decode(&bytes)?;
        let [pw, ph] = self.page_dims_pt();
        let (w, h) = match crate::drawing::load(&bytes) {
            Some(d) => (d.size[0], d.size[1]),
            None => (img.width() as f32 * 0.48, img.height() as f32 * 0.48),
        };
        let k = (pw * 0.6 / w).min(ph * 0.6 / h).min(1.0);
        let data = PictureData {
            image_png: Some(bytes),
            title: name.to_owned(),
            edit: PictureEdit { source: Some(name.to_owned()), ..Default::default() },
            ..PictureData::empty()
        };
        let mut o = object([0.0, 0.0, (w * k).max(4.0), (h * k).max(4.0)], "Picture", PubObjectKind::Picture(data));
        (o.props.wrap, o.props.wrap_gap) = (WrapMode::Square, WRAP_GAP);
        Ok(o)
    }

    pub fn new_picture_frame(&self, rect: [f32; 4]) -> PubObject {
        let mut o = object(rect, "Picture Placeholder", PubObjectKind::Picture(PictureData::empty()));
        (o.props.wrap, o.props.wrap_gap) = (WrapMode::Square, WRAP_GAP);
        o
    }

    pub fn new_table(&self, rows: usize, cols: usize, rect: [f32; 4]) -> PubObject {
        let p = self.palette();
        let (_, body) = self.scheme_fonts();
        let mut t = TableData { rows, cols, font_size: 10.0, ..TableData::empty() };
        t.square();
        t.layout.font = Some(body);
        t.layout.grow_to_fit = true;
        crate::ops::TableFormat::Banded.apply(&mut t, &p);
        object(rect, "Table", PubObjectKind::Table(t))
    }

    pub fn new_word_art(&self, text: &str, style: usize) -> PubObject {
        let p = self.palette();
        let (head, _) = self.scheme_fonts();
        let (warp, fill, outline, width, gradient): (&str, Rgba, Rgba, f32, Option<FillStyle>) = match style {
            0 => ("textPlain", p.primary, NONE, 0.0, None),
            1 => ("textPlain", NONE, p.primary, 1.5, None),
            2 => ("textPlain", p.primary, p.secondary, 1.0, Some(FillStyle::two_color(90.0, p.accent1, p.primary))),
            3 => ("textArchUp", p.accent1, NONE, 0.0, None),
            4 => ("textWave1", p.primary, NONE, 0.0, Some(FillStyle::two_color(0.0, p.primary, p.accent3))),
            5 => ("textInflate", p.accent1, p.text_dark, 1.0, None),
            6 => ("textSlantUp", p.secondary, NONE, 0.0, None),
            7 => ("textDeflateBottom", p.accent3, p.primary, 1.0, None),
            8 => ("textChevron", p.primary, NONE, 0.0, Some(FillStyle::two_color(90.0, p.accent3, p.secondary))),
            9 => ("textCircle", p.primary, NONE, 0.0, None),
            10 => ("textFadeUp", p.text_dark, NONE, 0.0, Some(FillStyle::two_color(90.0, p.muted, p.text_dark))),
            _ => ("textButton", p.accent1, p.primary, 0.75, None),
        };
        let mut o = object(
            [0.0, 0.0, 260.0, if matches!(warp, "textCircle" | "textButton") { 200.0 } else { 60.0 }],
            "WordArt",
            PubObjectKind::WordArt(WordArtData {
                text: text.to_owned(),
                font_size: 36.0,
                fill,
                outline,
                shadow_color: NONE,
                wave: false,
                style: WordArtStyle {
                    warp: warp.to_owned(),
                    font: Some(head),
                    bold: true,
                    fill: gradient,
                    outline_width: width,
                    ..Default::default()
                },
            }),
        );
        if matches!(style, 0 | 5) {
            o.props.shadow = Some(Shadow::of([0, 0, 0, 90], 2.0, 2.0, 2.0));
        }
        o
    }

    /// A QR code holding `text`.
    pub fn new_qr_code(&self, text: &str) -> Result<PubObject, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Type the address or text the code should hold.".to_owned());
        }
        let qr = QrCode::encode_text(text, QrCodeEcc::Medium).map_err(|_| "The text is too long for a QR code.".to_owned())?;
        // Four clear modules around it, as readers expect.
        let n = qr.size() + 8;
        let k = 12;
        let img = image::GrayImage::from_fn((n * k) as u32, (n * k) as u32, |x, y| {
            let (x, y) = (x as i32 / k - 4, y as i32 / k - 4);
            image::Luma([if qr.get_module(x, y) { 0 } else { 255 }])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        let mut o = self.new_picture(ImageBytes::new(png.into_inner()), "QR code")?;
        (o.rect_pt[2], o.rect_pt[3]) = (108.0, 108.0);
        o.name = "QR Code".to_owned();
        o.props.alt_text = format!("QR code: {text}");
        Ok(o)
    }

    /// Put `o` in the middle of `view` (page points), kept on the page, and add it.
    pub fn insert_centered(&mut self, mut objects: Vec<PubObject>, view: Option<[f32; 4]>) -> Vec<u64> {
        let Some(b) = objects.iter().map(crate::render::object_bounds).reduce(|a, b| {
            let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
            [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
        }) else {
            return Vec::new();
        };
        let [pw, ph] = self.page_dims_pt();
        let v = view.unwrap_or([0.0, 0.0, pw, ph]);
        // The part of the page in view.
        let (x0, y0) = (v[0].clamp(0.0, pw), v[1].clamp(0.0, ph));
        let (x1, y1) = ((v[0] + v[2]).clamp(x0, pw), (v[1] + v[3]).clamp(y0, ph));
        let x = ((x0 + x1 - b[2]) / 2.0).min(pw - b[2]).max(0.0);
        let y = ((y0 + y1 - b[3]) / 2.0).min(ph - b[3]).max(0.0);
        let (dx, dy) = (x - b[0], y - b[1]);
        if objects.len() > 1 {
            let g = objects.len() as u64;
            objects.iter_mut().for_each(|o| o.group_id = Some(g));
        }
        self.paste(&objects, [dx, dy])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartCategory {
    Headings,
    Sidebars,
    Stories,
    PullQuotes,
    Borders,
    Advertisements,
    Calendars,
    Business,
}

impl PartCategory {
    pub const ALL: [Self; 8] =
        [Self::Headings, Self::Sidebars, Self::Stories, Self::PullQuotes, Self::Borders, Self::Advertisements, Self::Calendars, Self::Business];

    pub fn label(self) -> &'static str {
        match self {
            Self::Headings => "Headings",
            Self::Sidebars => "Sidebars",
            Self::Stories => "Stories",
            Self::PullQuotes => "Pull Quotes",
            Self::Borders => "Borders & Accents",
            Self::Advertisements => "Advertisements",
            Self::Calendars => "Calendars",
            Self::Business => "Business Information",
        }
    }
}

/// An entry of the building block library.
pub struct Part {
    pub category: PartCategory,
    pub name: &'static str,
    build: fn(&Publication, Locale) -> Vec<PubObject>,
}

impl Part {
    pub fn build(&self, doc: &Publication) -> Vec<PubObject> {
        self.build_with_locale(doc, Locale::default())
    }

    pub fn build_with_locale(&self, doc: &Publication, locale: Locale) -> Vec<PubObject> {
        let mut out = (self.build)(doc, locale);
        let (head, body) = doc.scheme_fonts();
        for t in out.iter_mut().filter_map(crate::ops::text_of_mut) {
            if t.font_family.is_empty() {
                t.font_family = if t.font_size >= 15.0 { head.clone() } else { body.clone() };
            }
        }
        out
    }
}

fn block(kind: BuildingBlockKind, rect: [f32; 4], title: &str, body: &str, d: &Publication) -> Vec<PubObject> {
    blocks::parts(&block_data(kind, title, body, d), rect)
}

fn block_data(kind: BuildingBlockKind, title: &str, body: &str, d: &Publication) -> BuildingBlockData {
    let p = d.palette();
    let light = matches!(kind, BuildingBlockKind::HeaderBanner);
    BuildingBlockData {
        block_kind: kind,
        title: title.to_owned(),
        body: body.to_owned(),
        accent: p.primary,
        background: if light { p.secondary } else { p.accent2 },
        text_color: if light { WHITE } else { p.text_dark },
        locale: None,
    }
}

fn calendar(d: &Publication, ahead: u32, locale: Locale) -> Vec<PubObject> {
    use chrono::Datelike as _;
    let today = chrono::Local::now().date_naive();
    let day = today.checked_add_months(chrono::Months::new(ahead)).unwrap_or(today);
    let title = locale.dates().year_month(day.year().into(), day.month() as u8);
    let mut data = block_data(BuildingBlockKind::MonthlyCalendar { year: day.year(), month: day.month() }, &title, "", d);
    data.locale = locale.stored_tag();
    blocks::parts_with_locale(&data, [0.0, 0.0, 220.0, 190.0], locale)
}

fn bold(mut o: PubObject) -> PubObject {
    if let Some(t) = crate::ops::text_of_mut(&mut o) {
        t.bold = true;
    }
    o
}

const STORY: &str =
    "Type or paste your story here. Short paragraphs and plain words are easiest to read. Link this box to another to let a longer story run on.";

/// The building block library.
pub const PARTS: &[Part] = &[
    Part {
        category: PartCategory::Headings,
        name: "Banner",
        build: |d, _| {
            block(BuildingBlockKind::HeaderBanner, [0.0, 0.0, 500.0, 80.0], "Title of the Publication", "A line that says what it is about", d)
        },
    },
    Part {
        category: PartCategory::Headings,
        name: "Underlined",
        build: |d, _| {
            let p = d.palette();
            vec![
                bold(label([0.0, 0.0, 400.0, 30.0], "Heading", 22.0, p.primary, TextAlign::Left, VAlign::Bottom)),
                rectangle([0.0, 32.0, 400.0, 2.5], p.accent1, NONE, 0.0),
            ]
        },
    },
    Part {
        category: PartCategory::Headings,
        name: "Between Rules",
        build: |d, _| {
            let p = d.palette();
            vec![
                rectangle([0.0, 0.0, 400.0, 1.0], p.text_dark, NONE, 0.0),
                label([0.0, 5.0, 400.0, 34.0], "Heading", 24.0, p.text_dark, TextAlign::Center, VAlign::Middle),
                rectangle([0.0, 43.0, 400.0, 1.0], p.text_dark, NONE, 0.0),
            ]
        },
    },
    Part {
        category: PartCategory::Headings,
        name: "Side Bar",
        build: |d, _| {
            let p = d.palette();
            vec![
                rectangle([0.0, 0.0, 8.0, 50.0], p.primary, NONE, 0.0),
                bold(label([18.0, 0.0, 380.0, 28.0], "Heading", 20.0, p.text_dark, TextAlign::Left, VAlign::Top)),
                label([18.0, 29.0, 380.0, 20.0], "A line below the heading", 11.0, p.muted, TextAlign::Left, VAlign::Top),
            ]
        },
    },
    Part {
        category: PartCategory::Sidebars,
        name: "Boxed",
        build: |d, _| {
            block(
                BuildingBlockKind::Sidebar,
                [0.0, 0.0, 170.0, 230.0],
                "In this issue",
                "First story  2\nSecond story  3\nThird story  4\nComing events  6",
                d,
            )
        },
    },
    Part {
        category: PartCategory::Sidebars,
        name: "Coloured Column",
        build: |d, _| {
            let p = d.palette();
            vec![
                rectangle([0.0, 0.0, 160.0, 420.0], p.primary, NONE, 0.0),
                bold(label([14.0, 16.0, 132.0, 26.0], "Contents", 16.0, WHITE, TextAlign::Left, VAlign::Top)),
                label(
                    [14.0, 50.0, 132.0, 350.0],
                    "Welcome\nOur work this year\nPeople\nEvents\nHow to reach us",
                    11.0,
                    WHITE,
                    TextAlign::Left,
                    VAlign::Top,
                ),
            ]
        },
    },
    Part {
        category: PartCategory::Sidebars,
        name: "Table of Contents",
        build: |d, _| {
            let p = d.palette();
            let mut t = d.new_table(5, 2, [0.0, 26.0, 200.0, 110.0]);
            if let PubObjectKind::Table(t) = &mut t.kind {
                crate::ops::TableFormat::LinesOnly.apply(t, &p);
                for (i, s) in ["Welcome", "Features", "Interview", "Calendar", "Contact"].iter().enumerate() {
                    t.cells[i] = vec![(*s).to_owned(), (i + 2).to_string()];
                    t.style_cell(i, 1, |c| c.align = Some(TextAlign::Right));
                }
                t.layout.col_widths = vec![5.0, 1.0];
            }
            vec![bold(label([0.0, 0.0, 200.0, 24.0], "Inside", 16.0, p.primary, TextAlign::Left, VAlign::Middle)), t]
        },
    },
    Part {
        category: PartCategory::Stories,
        name: "Two Columns",
        build: |d, _| {
            let p = d.palette();
            let mut body = label([0.0, 34.0, 420.0, 200.0], &[STORY; 4].join("\n"), 10.5, p.text_dark, TextAlign::Left, VAlign::Top);
            if let Some(t) = crate::ops::text_of_mut(&mut body) {
                (t.rich.columns, t.rich.column_gap) = (2, 14.0);
            }
            vec![bold(label([0.0, 0.0, 420.0, 30.0], "Story headline", 20.0, p.primary, TextAlign::Left, VAlign::Middle)), body]
        },
    },
    Part {
        category: PartCategory::Stories,
        name: "With Picture",
        build: |d, _| {
            let p = d.palette();
            let mut pic = d.new_picture_frame([0.0, 34.0, 150.0, 110.0]);
            pic.props.wrap = WrapMode::Square;
            vec![
                bold(label([0.0, 0.0, 400.0, 30.0], "Story headline", 20.0, p.primary, TextAlign::Left, VAlign::Middle)),
                label([0.0, 34.0, 400.0, 180.0], &[STORY; 3].join("\n"), 10.5, p.text_dark, TextAlign::Left, VAlign::Top),
                pic,
            ]
        },
    },
    Part {
        category: PartCategory::PullQuotes,
        name: "Accent Bar",
        build: |d, _| {
            block(
                BuildingBlockKind::PullQuote,
                [0.0, 0.0, 200.0, 90.0],
                "IN THEIR WORDS",
                "Pull out a sentence that makes people want to read the story.",
                d,
            )
        },
    },
    Part {
        category: PartCategory::PullQuotes,
        name: "Large Marks",
        build: |d, _| {
            let p = d.palette();
            vec![
                label([0.0, 0.0, 40.0, 60.0], "\u{201c}", 60.0, p.accent1, TextAlign::Left, VAlign::Top),
                label(
                    [34.0, 12.0, 190.0, 80.0],
                    "Pull out a sentence that makes people want to read the story.",
                    14.0,
                    p.text_dark,
                    TextAlign::Left,
                    VAlign::Top,
                ),
            ]
        },
    },
    Part {
        category: PartCategory::PullQuotes,
        name: "Centred",
        build: |d, _| {
            let p = d.palette();
            vec![
                rectangle([50.0, 0.0, 100.0, 2.0], p.primary, NONE, 0.0),
                label(
                    [0.0, 10.0, 200.0, 70.0],
                    "Pull out a sentence that makes people want to read the story.",
                    14.0,
                    p.primary,
                    TextAlign::Center,
                    VAlign::Middle,
                ),
                rectangle([50.0, 88.0, 100.0, 2.0], p.primary, NONE, 0.0),
            ]
        },
    },
    Part {
        category: PartCategory::Borders,
        name: "Double Frame",
        build: |d, _| {
            let p = d.palette();
            vec![rectangle([0.0, 0.0, 300.0, 200.0], NONE, p.primary, 3.0), rectangle([6.0, 6.0, 288.0, 188.0], NONE, p.primary, 0.75)]
        },
    },
    Part {
        category: PartCategory::Borders,
        name: "Star Border",
        build: |d, _| {
            let p = d.palette();
            let mut o = rectangle([0.0, 0.0, 320.0, 220.0], NONE, NONE, 0.0);
            o.props.border_art = Some(BorderArt { shape: "star5".into(), size: 16.0, color: p.accent1, second: Some(p.primary), pictures: None });
            vec![o]
        },
    },
    Part {
        category: PartCategory::Borders,
        name: "Corner Accents",
        build: |d, _| {
            let p = d.palette();
            [([0.0, 0.0], false, false), ([250.0, 0.0], true, false), ([0.0, 150.0], false, true), ([250.0, 150.0], true, true)]
                .into_iter()
                .map(|([x, y], h, v)| {
                    let mut s = blocks::shape("halfFrame", p.primary, NONE, 0.0);
                    s.style.adjust = vec![12_000.0, 12_000.0];
                    let mut o = object([x, y, 50.0, 50.0], "Corner", PubObjectKind::Shape(s));
                    (o.props.flip_h, o.props.flip_v) = (h, v);
                    o
                })
                .collect()
        },
    },
    Part {
        category: PartCategory::Borders,
        name: "Dotted Bar",
        build: |d, _| {
            let p = d.palette();
            (0..24)
                .map(|i| {
                    object(
                        [i as f32 * 16.0, 0.0, 6.0, 6.0],
                        "Dot",
                        PubObjectKind::Shape(blocks::shape("ellipse", if i % 2 == 0 { p.primary } else { p.accent1 }, NONE, 0.0)),
                    )
                })
                .collect()
        },
    },
    Part {
        category: PartCategory::Borders,
        name: "Colour Band",
        build: |d, _| {
            let p = d.palette();
            [p.primary, p.secondary, p.accent1, p.accent3]
                .into_iter()
                .enumerate()
                .map(|(i, c)| rectangle([i as f32 * 100.0, 0.0, 100.0, 8.0], c, NONE, 0.0))
                .collect()
        },
    },
    Part {
        category: PartCategory::Advertisements,
        name: "Coupon",
        build: |d, _| {
            block(
                BuildingBlockKind::CouponBox,
                [0.0, 0.0, 230.0, 100.0],
                "25% OFF",
                "Any one item in the shop. Bring this coupon with you.\nGood until the end of the month.",
                d,
            )
        },
    },
    Part {
        category: PartCategory::Advertisements,
        name: "Burst",
        build: |d, _| {
            let p = d.palette();
            let mut s = blocks::shape("star16", p.accent1, NONE, 0.0);
            let mut words = label([0.0, 0.0, 1.0, 1.0], "SALE!", 24.0, WHITE, TextAlign::Center, VAlign::Middle);
            if let PubObjectKind::TextBox(t) = std::mem::replace(&mut words.kind, PubObjectKind::Shape(blocks::shape("rect", NONE, NONE, 0.0))) {
                s.style.text = Some(Box::new(TextBoxData { bold: true, ..t }));
            }
            let mut o = object([0.0, 0.0, 150.0, 150.0], "Burst", PubObjectKind::Shape(s));
            o.rotation_deg = 348.0;
            vec![o]
        },
    },
    Part {
        category: PartCategory::Advertisements,
        name: "Price Tag",
        build: |d, _| {
            let p = d.palette();
            vec![
                object([0.0, 0.0, 180.0, 70.0], "Tag", PubObjectKind::Shape(blocks::shape("homePlate", p.primary, NONE, 0.0))),
                bold(label([12.0, 6.0, 130.0, 34.0], "$19.99", 26.0, WHITE, TextAlign::Left, VAlign::Middle)),
                label([12.0, 42.0, 130.0, 18.0], "this week only", 10.5, WHITE, TextAlign::Left, VAlign::Middle),
            ]
        },
    },
    Part {
        category: PartCategory::Advertisements,
        name: "Advertisement",
        build: |d, _| {
            let p = d.palette();
            vec![
                rectangle([0.0, 0.0, 260.0, 180.0], WHITE, p.primary, 2.0),
                rectangle([0.0, 0.0, 260.0, 46.0], p.primary, NONE, 0.0),
                bold(label([10.0, 0.0, 240.0, 46.0], "Your product here", 20.0, WHITE, TextAlign::Center, VAlign::Middle)),
                d.new_picture_frame([12.0, 58.0, 100.0, 80.0]),
                label(
                    [124.0, 58.0, 126.0, 80.0],
                    "Say why people should want it, in a line or two.",
                    11.0,
                    p.text_dark,
                    TextAlign::Left,
                    VAlign::Top,
                ),
                bold(label([12.0, 148.0, 236.0, 22.0], "<<My Organization>>   <<My Phone>>", 10.5, p.primary, TextAlign::Center, VAlign::Middle)),
            ]
        },
    },
    Part { category: PartCategory::Calendars, name: "This Month", build: |d, locale| calendar(d, 0, locale) },
    Part { category: PartCategory::Calendars, name: "Next Month", build: |d, locale| calendar(d, 1, locale) },
    Part {
        category: PartCategory::Business,
        name: "Contact Card",
        build: |d, _| {
            let p = d.palette();
            vec![
                bold(label([0.0, 0.0, 240.0, 22.0], "<<My Organization>>", 15.0, p.primary, TextAlign::Left, VAlign::Top)),
                label([0.0, 22.0, 240.0, 16.0], "<<My Tagline>>", 10.0, p.muted, TextAlign::Left, VAlign::Top),
                label(
                    [0.0, 44.0, 240.0, 70.0],
                    "<<My Name>>, <<My Job Title>>\n<<My Address>>\n<<My Phone>>\n<<My Email>>",
                    10.5,
                    p.text_dark,
                    TextAlign::Left,
                    VAlign::Top,
                ),
            ]
        },
    },
    Part {
        category: PartCategory::Business,
        name: "One Line",
        build: |d, _| {
            vec![label(
                [0.0, 0.0, 460.0, 18.0],
                "<<My Organization>>  \u{2022}  <<My Phone>>  \u{2022}  <<My Email>>",
                10.5,
                d.palette().text_dark,
                TextAlign::Center,
                VAlign::Middle,
            )]
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{RenderOptions, Renderer};

    fn doc() -> Publication {
        Publication::from_template(TemplateKind::BlankLetter)
    }

    #[test]
    fn every_part_draws_on_the_page() {
        for p in PARTS {
            let mut d = doc();
            let objects = p.build(&d);
            assert!(!objects.is_empty(), "{}", p.name);
            let ids = d.insert_centered(objects, None);
            assert_eq!(ids.len(), d.objects().len());
            let opts = RenderOptions { on_screen: true, ..Default::default() };
            assert!(!Renderer::new(&d, opts).page(0).nodes.is_empty(), "{}", p.name);
            assert!(d.overflowing().is_empty(), "{} does not fit its own text", p.name);
            let b = d.bounds_of(&ids).unwrap();
            assert!(b[0] >= -5.0 && b[0] + b[2] <= 617.0, "{}: {b:?}", p.name);
        }
        for c in PartCategory::ALL {
            assert!(PARTS.iter().any(|p| p.category == c), "{} is empty", c.label());
        }
    }

    #[test]
    fn new_objects_land_in_view_and_on_the_page() {
        let mut d = doc();
        let o = d.new_shape("rect", [0.0, 0.0, 100.0, 100.0]);
        let id = d.insert_centered(vec![o.clone()], Some([300.0, 300.0, 200.0, 200.0]))[0];
        assert_eq!(d.find_object(id).unwrap().rect_pt, [350.0, 350.0, 100.0, 100.0]);
        let id = d.insert_centered(vec![o], Some([5000.0, 5000.0, 200.0, 200.0]))[0];
        assert_eq!(d.find_object(id).unwrap().rect_pt, [512.0, 692.0, 100.0, 100.0]);
        assert!(d.insert_centered(Vec::new(), None).is_empty());
    }

    #[test]
    fn qr_codes_hold_their_text() {
        let d = doc();
        assert!(d.new_qr_code(" ").is_err() && d.new_qr_code(&"x".repeat(9000)).is_err());
        let o = d.new_qr_code("https://example.org").unwrap();
        let PubObjectKind::Picture(p) = &o.kind else { unreachable!() };
        let img = crate::picture::decode(p.image_png.as_ref().unwrap()).unwrap();
        assert_eq!((img.get_pixel(0, 0).0[0], img.get_pixel(50, 50).0[0]), (255, 0), "clear edge, then the finder's corner");
    }

    #[test]
    fn large_pictures_fit_the_page() {
        let mut png = Vec::new();
        image::RgbaImage::new(3000, 1000).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let o = doc().new_picture(ImageBytes::new(png), "x.png").unwrap();
        assert!(o.rect_pt[2] <= 612.0 * 0.6 + 0.1 && (o.rect_pt[2] / o.rect_pt[3] - 3.0).abs() < 0.01);
        assert!(doc().new_picture(ImageBytes::new(vec![1, 2, 3]), "x").is_err());
    }

    #[test]
    fn word_art_styles_all_draw() {
        for i in 0..12 {
            let mut d = doc();
            let o = d.new_word_art("Sample", i);
            d.insert_centered(vec![o], None);
            assert!(!Renderer::new(&d, RenderOptions::default()).page(0).nodes.is_empty(), "style {i}");
        }
    }
}
