//! The tabs for shapes, pictures, text boxes and WordArt.

use egui::{RichText, Ui, vec2};
use pubcraft_core::gallery::WARPS;
use pubcraft_core::model::*;
use pubcraft_core::ops::{text_of, text_of_mut};

use crate::app::App;
use crate::canvas::Tool;
use crate::dialogs::Dialog;
use crate::files::Purpose;
use crate::lang::{tr, trf, trn};
use crate::widgets::{self as w, State};

pub fn fill_of(o: &PubObject) -> Option<Rgba> {
    match &o.kind {
        PubObjectKind::Shape(s) => Some(s.fill),
        PubObjectKind::TextBox(t) => Some(t.fill),
        PubObjectKind::WordArt(w) => Some(w.fill),
        _ => None,
    }
}

pub fn line_of(o: &PubObject) -> Option<(Rgba, f32)> {
    match &o.kind {
        PubObjectKind::Shape(s) => Some((s.stroke, s.stroke_width)),
        PubObjectKind::TextBox(t) => Some((t.stroke, t.stroke_width)),
        PubObjectKind::Picture(p) => Some((p.border_color, p.border_width)),
        PubObjectKind::WordArt(w) => Some((w.outline, w.style.outline_width)),
        PubObjectKind::Table(t) => Some((t.border_color, t.border_width)),
        PubObjectKind::BuildingBlock(_) => None,
    }
}

/// Looks for a shape made from the scheme: fill, fill style, line colour, line width.
fn shape_styles(p: &ColorPalette) -> Vec<(Rgba, Option<FillStyle>, Rgba, f32, bool)> {
    const WHITE: Rgba = [255; 4];
    let mix = |c: Rgba, k: f32| [0, 1, 2, 3].map(|i| if i == 3 { 255 } else { (f32::from(c[i]) + (255.0 - f32::from(c[i])) * k) as u8 });
    let colors = [p.text_dark, p.primary, p.secondary, p.accent1, p.accent2, p.accent3];
    let mut out = Vec::new();
    out.extend(colors.map(|c| (WHITE, None, c, 2.0, false)));
    out.extend(colors.map(|c| (c, None, [0; 4], 0.0, false)));
    out.extend(colors.map(|c| (mix(c, 0.75), None, c, 1.0, false)));
    out.extend(colors.map(|c| (c, Some(FillStyle::two_color(90.0, mix(c, 0.45), c)), [0; 4], 0.0, true)));
    out
}

const SOFT: Shadow = Shadow::of([0, 0, 0, 100], 3.0, 3.0, 4.0);

impl App {
    fn looks(&mut self, ui: &mut Ui, title: &str) {
        let t = self.theme;
        ui.vertical(|ui| {
            for (label, icon) in [("Fill", "fill"), ("Outline", "outline"), ("Effects", "effects")] {
                let b = w::small(ui, &t, &format!("{title} {label}"), icon, State::default(), true);
                w::menu(&b, true, |ui| match label {
                    "Fill" => self.fill_menu(ui),
                    "Outline" => self.outline_menu(ui),
                    _ => self.effects_menu(ui),
                });
            }
        });
    }

    pub fn shape_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some(o) = self.first() else { return };
        w::group(ui, &t, "Insert Shapes", None, |ui| {
            let b = w::big(ui, &t, "Shapes", "shapes", State::default(), true);
            if let Some(Some(name)) = w::menu(&b, true, |ui| self.shape_gallery(ui, true)) {
                self.shape_tool(name);
            }
            let shape = matches!(o.kind, PubObjectKind::Shape(_));
            let b = w::big(ui, &t, "Change\nShape", "swap", State::enabled(shape), true);
            if let Some(Some(name)) = w::menu(&b, true, |ui| self.shape_gallery(ui, false)) {
                self.s.update("Change Shape", |o| {
                    if let PubObjectKind::Shape(s) = &mut o.kind {
                        s.style.preset = Some(name.to_owned());
                        (s.style.path, s.style.connector) = (None, None);
                        s.style.adjust.clear();
                    }
                });
            }
            let (can, on) = self.state_of(crate::commands::EDIT_POINTS);
            if w::big(ui, &t, "Edit\nPoints", "points", State { on: on == Some(true), off: !can }, false).clicked() {
                self.run(crate::commands::EDIT_POINTS);
            }
            if w::big(ui, &t, "Edit\nText", "textbox", State::default(), false).clicked() {
                self.edit_special();
            }
        });
        w::group(ui, &t, "Shape Styles", None, |ui| {
            let styles = shape_styles(&self.s.doc.palette());
            let b = w::big(ui, &t, "Styles", "styles", State::default(), true);
            w::menu(&b, true, |ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for row in styles.chunks(6).enumerate() {
                    ui.horizontal(|ui| {
                        for (i, s) in row.1.iter().enumerate() {
                            let (fill, style, line, width, shadow) = s.clone();
                            let version = u64::from(u32::from_le_bytes(fill)) << 32 | u64::from(u32::from_le_bytes(line));
                            let r = w::tile(ui, &t, vec2(48.0, 36.0), "", &trf("Style {n}", &[("n", &(row.0 * 6 + i + 1))]), false, |ui, r| {
                                self.pics.objects(ui, r, &format!("look {} {i}", row.0), version, || {
                                    let mut o = pubcraft_core::blocks::rectangle([0.0, 0.0, 30.0, 20.0], fill, line, width);
                                    if let PubObjectKind::Shape(s) = &mut o.kind {
                                        s.style.fill.clone_from(&style);
                                    }
                                    vec![o]
                                });
                            });
                            if r.clicked() {
                                self.s.update("Shape Style", |o| {
                                    match &mut o.kind {
                                        PubObjectKind::Shape(s) => {
                                            (s.fill, s.fill_end, s.stroke, s.stroke_width) = (fill, None, line, width);
                                            s.style.fill.clone_from(&style);
                                            if let Some(b) = &mut s.style.text {
                                                b.format_all(&CharPatch {
                                                    color: Some(pubcraft_core::session::readable_on(fill)),
                                                    ..Default::default()
                                                });
                                            }
                                        }
                                        PubObjectKind::TextBox(b) => {
                                            (b.fill, b.stroke, b.stroke_width) = (fill, line, width);
                                            o.props.fill.clone_from(&style);
                                            b.format_all(&CharPatch { color: Some(pubcraft_core::session::readable_on(fill)), ..Default::default() });
                                        }
                                        _ => {}
                                    }
                                    o.props.shadow = shadow.then_some(SOFT);
                                });
                                ui.close();
                            }
                        }
                    });
                }
            });
            self.looks(ui, "Shape");
        });
        self.arrange_group(ui);
        self.size_group(ui);
    }

    fn picture(&mut self, label: &str, f: impl Fn(&mut PictureData)) {
        self.s.update(label, |o| {
            if let PubObjectKind::Picture(p) = &mut o.kind {
                f(p);
            }
        });
    }

    pub fn picture_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some((id, pic, rect)) = self.s.selected_objects().find_map(|o| match &o.kind {
            PubObjectKind::Picture(p) => Some((o.id, p.clone(), o.rect_pt)),
            _ => None,
        }) else {
            return;
        };
        let real = State::enabled(pic.image_png.is_some());
        w::group(ui, &t, "Adjust", None, |ui| {
            let b = w::big(ui, &t, "Corrections", "brightness", State::default(), true);
            w::menu(&b, true, |ui| {
                for (label, v, bright) in [("Brightness", pic.edit.brightness, true), ("Contrast", pic.edit.contrast, false)] {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(70.0, 18.0), egui::Label::new(tr(label)));
                        let mut k = v * 100.0;
                        if ui.add(egui::Slider::new(&mut k, -100.0..=100.0).suffix("%").fixed_decimals(0)).changed() {
                            self.picture(label, |p| *(if bright { &mut p.edit.brightness } else { &mut p.edit.contrast }) = k / 100.0);
                        }
                    });
                }
            });
            let b = w::big(ui, &t, "Recolour", "recolor", State::default(), true);
            w::menu(&b, true, |ui| self.recolor_menu(ui, id, &pic));
            ui.vertical(|ui| {
                let b = w::small(ui, &t, "Compress", "compress", real, true);
                w::menu(&b, false, |ui| {
                    for (dpi, name) in [(96.0, "Web (96 DPI)"), (150.0, "Desktop printing (150 DPI)"), (300.0, "Commercial press (300 DPI)")] {
                        if w::item(ui, name) {
                            self.compress(dpi);
                        }
                    }
                });
                if w::small(ui, &t, "Change Picture", "swap", State::default(), false).clicked() {
                    self.ask_file(Purpose::ChangePicture(id));
                }
                let b = w::small(ui, &t, "Reset Picture", "reset", real, true);
                w::menu(&b, false, |ui| {
                    if w::item(ui, "Reset Corrections") {
                        self.picture("Reset Picture", |p| {
                            p.edit = PictureEdit {
                                crop: p.edit.crop,
                                crop_shape: p.edit.crop_shape.take(),
                                source: p.edit.source.take(),
                                ..Default::default()
                            };
                        });
                    }
                    if w::item(ui, "Reset Corrections and Size") {
                        let fresh = pic.image_png.clone().and_then(|b| self.s.doc.new_picture(b, "").ok());
                        self.s.update("Reset Picture", |o| {
                            if let (PubObjectKind::Picture(p), Some(f)) = (&mut o.kind, &fresh) {
                                p.edit = PictureEdit { source: p.edit.source.take(), ..Default::default() };
                                (o.rect_pt[2], o.rect_pt[3]) = (f.rect_pt[2], f.rect_pt[3]);
                            }
                        });
                    }
                });
            });
        });
        w::group(ui, &t, "Picture Styles", None, |ui| {
            let b = w::big(ui, &t, "Styles", "styles", State::default(), true);
            w::menu(&b, true, |ui| self.picture_styles(ui));
            ui.vertical(|ui| {
                let b = w::small(ui, &t, "Picture Border", "outline", State::default(), true);
                w::menu(&b, true, |ui| self.outline_menu(ui));
                let b = w::small(ui, &t, "Picture Effects", "effects", State::default(), true);
                w::menu(&b, true, |ui| self.effects_menu(ui));
                let b = w::small(ui, &t, "Caption", "caption", State::on(pic.show_caption), true);
                w::menu(&b, true, |ui| {
                    let mut text = pic.caption.clone();
                    if ui.add(egui::TextEdit::singleline(&mut text).hint_text(tr("Caption")).desired_width(220.0)).changed() {
                        self.picture("Caption", |p| {
                            p.show_caption = !text.is_empty();
                            p.caption.clone_from(&text);
                        });
                    }
                    if w::check(ui, "Show the Caption", pic.show_caption) {
                        self.picture("Caption", |p| p.show_caption = !pic.show_caption);
                    }
                });
            });
        });
        w::group(ui, &t, "Swap", None, |ui| {
            let two: Vec<u64> = self.s.selected_objects().filter(|o| matches!(o.kind, PubObjectKind::Picture(_))).map(|o| o.id).collect();
            if w::big(ui, &t, "Swap\nImages", "swap", State::enabled(two.len() == 2), false)
                .on_hover_text(tr("Exchange the two selected pictures"))
                .clicked()
            {
                self.swap_pictures(two[0], two[1]);
            }
        });
        w::group(ui, &t, "Crop", None, |ui| {
            if w::big(ui, &t, "Crop", "crop", State { on: self.view.crop, off: pic.image_png.is_none() }, false).clicked() {
                self.view.crop = !self.view.crop;
            }
            ui.vertical(|ui| {
                let b = w::small(ui, &t, "Crop to Shape", "shapes", State::default(), true);
                if let Some(Some(name)) = w::menu(&b, true, |ui| self.shape_gallery(ui, false)) {
                    let shape = (name != "rect").then(|| name.to_owned());
                    self.picture("Crop to Shape", |p| p.edit.crop_shape.clone_from(&shape));
                }
                for (label, icon, fill) in [("Fit", "fit", false), ("Fill", "fill", true)] {
                    let tip = if fill { "Cover the whole frame, cropping what sticks out" } else { "Show the whole picture inside the frame" };
                    if w::small(ui, &t, label, icon, real, false).on_hover_text(tip).clicked() {
                        self.fit_picture(id, &pic, rect, fill);
                    }
                }
            });
            if w::big(ui, &t, "Clear\nCrop", "clear", real, false).clicked() {
                self.s.update("Clear Crop", |o| {
                    if let PubObjectKind::Picture(p) = &mut o.kind {
                        let [l, t, r, b] = pubcraft_core::picture::clean_crop(p.edit.crop);
                        o.rect_pt[2] /= 1.0 - l - r;
                        o.rect_pt[3] /= 1.0 - t - b;
                        (p.edit.crop, p.edit.crop_shape) = ([0.0; 4], None);
                    }
                });
            }
        });
        self.arrange_group(ui);
        self.size_group(ui);
    }

    fn recolor_menu(&mut self, ui: &mut Ui, id: u64, pic: &PictureData) {
        let p = self.s.doc.palette();
        let all = [
            ("No Recolour", Recolor::None),
            ("Grayscale", Recolor::Grayscale),
            ("Sepia", Recolor::Sepia),
            ("Washout", Recolor::Washout),
            ("Black and White", Recolor::BlackAndWhite),
            ("Main", Recolor::Tint(p.primary)),
            ("Accent 1", Recolor::Tint(p.accent1)),
            ("Accent 2", Recolor::Tint(p.accent2)),
            ("Accent 3", Recolor::Tint(p.accent3)),
        ];
        for (name, r) in all {
            if w::check(ui, name, pic.edit.recolor == r) {
                self.picture("Recolour", |p| p.edit.recolor = r);
                ui.close();
            }
        }
        ui.separator();
        if ui.add_enabled(pic.image_png.is_some(), egui::Button::new(tr("Set Transparent Colour"))).clicked() {
            self.tool = Tool::ClearColor(id);
            ui.close();
        }
        if pic.edit.transparent.is_some() && w::item(ui, "No Transparent Colour") {
            self.picture("Transparent Colour", |p| p.edit.transparent = None);
            ui.close();
        }
    }

    fn compress(&mut self, dpi: f32) {
        let mut saved = 0;
        self.s.update("Compress Pictures", |o| {
            if let PubObjectKind::Picture(p) = &mut o.kind {
                let [l, t, r, b] = pubcraft_core::picture::clean_crop(p.edit.crop);
                let shown = [o.rect_pt[2] / (1.0 - l - r), o.rect_pt[3] / (1.0 - t - b)];
                if let Some(old) = p.image_png.clone()
                    && let Some(new) = pubcraft_core::picture::compress(&old, shown, dpi)
                {
                    saved += old.len() - new.len().min(old.len());
                    p.image_png = Some(new);
                }
            }
        });
        self.say(if saved > 0 { trf("{n} KB smaller", &[("n", &(saved / 1024))]) } else { "The picture is already small enough.".to_owned() });
    }

    fn picture_styles(&mut self, ui: &mut Ui) {
        const WHITE: Rgba = [255; 4];
        const DARK: Rgba = [40, 40, 40, 255];
        const CLEAR: Rgba = [0; 4];
        let t = self.theme;
        let p = self.s.doc.palette();
        let all: [(&str, Rgba, f32, Option<&str>, bool, f32); 10] = [
            ("Plain", CLEAR, 0.0, None, false, 0.0),
            ("Thin black frame", DARK, 1.0, None, false, 0.0),
            ("Thick white frame", WHITE, 7.0, None, true, 0.0),
            ("Thick black frame", DARK, 7.0, None, false, 0.0),
            ("Scheme frame", p.primary, 4.0, None, false, 0.0),
            ("Drop shadow", CLEAR, 0.0, None, true, 0.0),
            ("Rounded", CLEAR, 0.0, Some("roundRect"), true, 0.0),
            ("Oval", CLEAR, 0.0, Some("ellipse"), false, 0.0),
            ("Cut corners", WHITE, 4.0, Some("snip2DiagRect"), true, 0.0),
            ("Reflected", CLEAR, 0.0, Some("roundRect"), false, 0.4),
        ];
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(330.0);
            for (name, line, width, shape, shadow, mirror) in all {
                let paint = |o: &mut PubObject| {
                    if let PubObjectKind::Picture(pic) = &mut o.kind {
                        (pic.border_color, pic.border_width) = (line, width);
                        pic.edit.crop_shape = shape.map(str::to_owned);
                    }
                    (o.props.shadow, o.props.reflection, o.shadow) = (shadow.then_some(SOFT), mirror, false);
                };
                let r = w::tile(ui, &t, vec2(60.0, 50.0), "", name, false, |ui, r| {
                    self.pics.objects(ui, r, &format!("picture style {name}"), u64::from(u32::from_le_bytes(line)), || {
                        let d = Publication::from_template(TemplateKind::BlankLetter);
                        let mut o = d.new_picture_frame([0.0, 0.0, 100.0, 72.0]);
                        if let PubObjectKind::Picture(pic) = &mut o.kind {
                            pic.art = PlaceholderArt::ScenicMountain;
                        }
                        paint(&mut o);
                        vec![o]
                    });
                });
                if r.clicked() {
                    self.s.update("Picture Style", |o| paint(o));
                    ui.close();
                }
            }
        });
    }

    /// Exchange two pictures; each frame keeps its place and the pictures their proportions.
    fn swap_pictures(&mut self, a: u64, b: u64) {
        self.s.change("Swap Images", |m| {
            let (Some(x), Some(y)) = (m.doc.find_object(a).cloned(), m.doc.find_object(b).cloned()) else { return };
            for (id, from, frame) in [(a, &y, x.rect_pt), (b, &x, y.rect_pt)] {
                let k = (frame[2] / from.rect_pt[2]).min(frame[3] / from.rect_pt[3]);
                let (w, h) = (from.rect_pt[2] * k, from.rect_pt[3] * k);
                if let Some(o) = m.doc.find_object_mut(id) {
                    o.kind = from.kind.clone();
                    o.rect_pt = [frame[0] + (frame[2] - w) / 2.0, frame[1] + (frame[3] - h) / 2.0, w, h];
                }
            }
        });
    }

    fn fit_picture(&mut self, id: u64, pic: &PictureData, frame: [f32; 4], fill: bool) {
        let Some(img) = pic.image_png.as_ref().and_then(|b| pubcraft_core::picture::decode(b).ok()) else { return };
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let [x, y, fw, fh] = frame;
        self.s.change(if fill { "Fill Frame" } else { "Fit Picture" }, |m| {
            let Some(o) = m.doc.find_object_mut(id) else { return };
            let PubObjectKind::Picture(p) = &mut o.kind else { return };
            if fill {
                let k = (fw / iw).max(fh / ih);
                let (cx, cy) = ((1.0 - fw / (iw * k)) / 2.0, (1.0 - fh / (ih * k)) / 2.0);
                p.edit.crop = [cx, cy, cx, cy].map(|v| v.max(0.0));
            } else {
                let k = (fw / iw).min(fh / ih);
                p.edit.crop = [0.0; 4];
                o.rect_pt = [x + (fw - iw * k) / 2.0, y + (fh - ih * k) / 2.0, iw * k, ih * k];
            }
        });
    }

    fn words(&mut self, label: &str, f: impl Fn(&mut TextBoxData)) {
        self.s.update(label, |o| {
            if let Some(t) = text_of_mut(o) {
                f(t);
            }
        });
        for id in self.s.selection.clone() {
            self.s.doc.settle(id);
        }
    }

    /// The nine places text can sit in: across and down.
    pub fn nine(&mut self, ui: &mut Ui, a: Option<TextAlign>, v: Option<VAlign>) -> Option<(TextAlign, VAlign)> {
        let t = self.theme;
        let mut out = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
            for (vn, va) in [("top", VAlign::Top), ("centre", VAlign::Middle), ("bottom", VAlign::Bottom)] {
                ui.horizontal(|ui| {
                    for (hn, ha) in [("left", TextAlign::Left), ("middle", TextAlign::Center), ("right", TextAlign::Right)] {
                        let r = w::tile(ui, &t, vec2(24.0, 19.0), "", &format!("Align {vn} {hn}"), a == Some(ha) && v == Some(va), |ui, r| {
                            let r = r.expand(1.0);
                            ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.0, t.hairline), egui::StrokeKind::Inside);
                            let y = match va {
                                VAlign::Top => r.top() + 3.0,
                                VAlign::Middle => r.center().y - 1.5,
                                VAlign::Bottom => r.bottom() - 6.0,
                            };
                            for (i, len) in [9.0, 6.0].into_iter().enumerate() {
                                let x = match ha {
                                    TextAlign::Center => r.center().x - len / 2.0,
                                    TextAlign::Right => r.right() - 3.0 - len,
                                    _ => r.left() + 3.0,
                                };
                                ui.painter().hline(x..=x + len, y + i as f32 * 3.0, egui::Stroke::new(1.0, t.text));
                            }
                        });
                        if r.clicked() {
                            out = Some((ha, va));
                        }
                    }
                });
            }
        });
        out
    }

    pub fn text_box_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some((o, b)) = self.s.selected_objects().find_map(|o| {
            let blank = TextBoxData::default();
            match &o.kind {
                PubObjectKind::TextBox(_) | PubObjectKind::Shape(_) => Some((o.clone(), text_of(o).cloned().unwrap_or(blank))),
                _ => None,
            }
        }) else {
            return;
        };
        let words = State::enabled(text_of(&o).is_some());
        w::group(ui, &t, "Text", None, |ui| {
            let m = w::big(ui, &t, "Text Fit", "fit", words, true);
            w::menu(&m, false, |ui| {
                for (f, name) in [
                    (TextFit::BestFit, "Best Fit"),
                    (TextFit::ShrinkOnOverflow, "Shrink Text on Overflow"),
                    (TextFit::GrowBox, "Grow Text Box to Fit"),
                    (TextFit::None, "Do Not Autofit"),
                ] {
                    if w::check(ui, name, b.rich.fit == f) {
                        self.words("Text Fit", |t| t.rich.fit = f);
                    }
                }
            });
            let m = w::big(ui, &t, "Text\nDirection", "direction", words, true);
            w::menu(&m, false, |ui| {
                for (d, name) in [
                    (TextFlowDirection::Horizontal, "Horizontal"),
                    (TextFlowDirection::Rotate90, "Rotated 90\u{b0}"),
                    (TextFlowDirection::Rotate270, "Rotated 270\u{b0}"),
                ] {
                    if w::check(ui, name, b.rich.direction == d) {
                        self.words("Text Direction", |t| t.rich.direction = d);
                    }
                }
            });
            if w::big(ui, &t, "Hyphen-\nation", "hyphen", State { on: b.hyphenate, ..words }, false).clicked() {
                self.words("Hyphenation", |t| t.hyphenate = !b.hyphenate);
            }
        });
        w::group(ui, &t, "Alignment", None, |ui| {
            let a = self.s.text_style().map(|s| s.1.align);
            if let Some((a, v)) = self.nine(ui, a, Some(b.rich.valign)) {
                self.words("Align Text", |t| {
                    t.format_all_paras(&ParaPatch { align: Some(a), ..Default::default() });
                    t.rich.valign = v;
                });
            }
            let m = w::big(ui, &t, "Columns", "columns", words, true);
            w::menu(&m, true, |ui| {
                for n in 1..=4u8 {
                    if w::check(ui, &trn(n.into(), "{n} column", "{n} columns"), b.rich.columns.max(1) == n) {
                        self.words("Columns", |t| t.rich.columns = n);
                        ui.close();
                    }
                }
                let (mut n, mut gap) = (f32::from(b.rich.columns.max(1)), b.rich.column_gap);
                ui.horizontal(|ui| {
                    ui.label(tr("Number"));
                    if w::number(ui, &mut n, 1.0..=20.0, 0.1, "", 0) {
                        self.words("Columns", |t| t.rich.columns = n as u8);
                    }
                    ui.label(tr("Spacing"));
                    if self.length(ui, &mut gap, 0.0..=200.0) {
                        self.words("Columns", |t| t.rich.column_gap = gap);
                    }
                });
            });
            let m = w::big(ui, &t, "Margins", "margins", words, true);
            w::menu(&m, true, |ui| {
                let now = b.rich.insets.unwrap_or([b.margin_pt; 4]);
                for (name, v) in [("None", 0.0), ("Narrow", 2.88), ("Moderate", 7.2), ("Wide", 14.4)] {
                    if w::check(ui, name, now == [v; 4]) {
                        self.words("Text Box Margins", |t| (t.margin_pt, t.rich.insets) = (v, None));
                        ui.close();
                    }
                }
                let mut new = now;
                let mut changed = false;
                for (label, v) in ["Left", "Top", "Right", "Bottom"].into_iter().zip(&mut new) {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(46.0, 18.0), egui::Label::new(tr(label)));
                        changed |= self.length(ui, v, 0.0..=200.0);
                    });
                }
                if changed {
                    self.words("Text Box Margins", |t| t.rich.insets = Some(new));
                }
            });
        });
        self.linking_group(ui, &o);
        self.letters_group(ui, &b);
        w::group(ui, &t, "Box", None, |ui| self.looks(ui, "Box"));
        self.arrange_group(ui);
        self.size_group(ui);
    }

    fn linking_group(&mut self, ui: &mut Ui, o: &PubObject) {
        let t = self.theme;
        let PubObjectKind::TextBox(b) = &o.kind else { return };
        let (next, prev, id) = (b.linked_next, b.linked_prev, o.id);
        w::group(ui, &t, "Linking", None, |ui| {
            let on = self.tool == Tool::Link(id);
            if next.is_none() {
                if w::big(ui, &t, "Create\nLink", "link", State::on(on), false).on_hover_text(tr("Continue this text in another text box")).clicked()
                {
                    self.tool = if on { Tool::Select } else { Tool::Link(id) };
                }
            } else if w::big(ui, &t, "Break", "unlink", State::default(), false).clicked() {
                self.s.change("Break Link", |m| m.doc.break_link(id));
            }
            ui.vertical(|ui| {
                for (label, icon, to) in [("Previous", "prev", prev), ("Next", "next", next)] {
                    if w::small(ui, &t, label, icon, State::enabled(to.is_some()), false).clicked()
                        && let Some(to) = to
                    {
                        self.s.reveal(to);
                    }
                }
            });
        });
    }

    fn letters_group(&mut self, ui: &mut Ui, b: &TextBoxData) {
        let t = self.theme;
        let Some((c, _)) = self.s.text_style() else { return };
        w::group(ui, &t, "Effects", None, |ui| {
            let b = w::big(ui, &t, "Text\nEffects", "text_fx", State::on(c.look.is_some()), true);
            w::menu(&b, true, |ui| self.letter_looks_menu(ui));
            ui.vertical(|ui| {
                for row in [
                    [("Shadow", TextEffect::Shadow), ("Outline", TextEffect::Outline)],
                    [("Engrave", TextEffect::Engrave), ("Emboss", TextEffect::Emboss)],
                ] {
                    ui.horizontal(|ui| {
                        for (name, e) in row {
                            if w::small(ui, &t, name, "text_fx", State::on(c.effect == e), false).clicked() {
                                let to = if c.effect == e { TextEffect::None } else { e };
                                self.s.format("Text Effect", &CharPatch { effect: Some(to), ..Default::default() });
                            }
                        }
                    });
                }
            });
        });
        w::group(ui, &t, "Typography", None, |ui| {
            let m = w::big(ui, &t, "Drop Cap", "drop_cap", State::on(b.rich.drop_cap.is_some()), true);
            w::menu(&m, true, |ui| {
                if w::check(ui, "None", b.rich.drop_cap.is_none()) {
                    self.words("Drop Cap", |t| t.rich.drop_cap = None);
                }
                for lines in [2, 3, 4, 5] {
                    if w::check(ui, &trf("{n} lines", &[("n", &lines)]), b.rich.drop_cap.as_ref().is_some_and(|d| d.lines == lines)) {
                        self.words("Drop Cap", |t| {
                            t.rich.drop_cap = Some(DropCap { lines, letters: 1, ..DropCap::default() }.like(t.rich.drop_cap.as_ref()))
                        });
                    }
                }
                if let Some(d) = &b.rich.drop_cap {
                    ui.horizontal(|ui| {
                        ui.label(tr("Letters"));
                        let mut n = f32::from(d.letters);
                        if w::number(ui, &mut n, 1.0..=15.0, 0.1, "", 0) {
                            self.words("Drop Cap", |t| t.rich.drop_cap = Some(DropCap { letters: n as u8, ..d.clone() }));
                        }
                        ui.label(tr("Lines up"));
                        let mut up = f32::from(d.raised);
                        if w::number(ui, &mut up, 0.0..=f32::from(d.lines), 0.1, "", 0) {
                            self.words("Drop Cap", |t| t.rich.drop_cap = Some(DropCap { raised: up as u8, ..d.clone() }));
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut own = |label: &str, f: &dyn Fn(&mut DropCap)| {
                            let mut to = d.clone();
                            f(&mut to);
                            self.words(label, |t| t.rich.drop_cap = Some(to.clone()));
                        };
                        let bold = d.bold.unwrap_or(c.bold);
                        if w::check(ui, "Bold", bold) {
                            own("Drop Cap", &|d| d.bold = Some(!bold));
                        }
                        let italic = d.italic.unwrap_or(c.italic);
                        if w::check(ui, "Italic", italic) {
                            own("Drop Cap", &|d| d.italic = Some(!italic));
                        }
                        let pal = self.s.doc.palette();
                        if let Some(to) = w::color_menu(ui, &t, &pal, ("Drop cap colour", "font_color"), d.color, Some("As the text")) {
                            let to = (to[3] > 0).then_some(to);
                            self.words("Drop Cap", |t| t.rich.drop_cap = Some(DropCap { color: to, ..d.clone() }));
                        }
                    });
                    let now = d.font.clone().unwrap_or_else(|| c.font.clone());
                    if let Some(f) = self.font_picker(ui, "drop cap font", &now, 150.0) {
                        self.words("Drop Cap", |t| t.rich.drop_cap = Some(DropCap { font: Some(f.clone()), ..d.clone() }));
                    }
                }
            });
            // Only what the font has does anything.
            let has = pubcraft_fonts::features_of(&pubcraft_core::layout::resolve_face(&c.font, c.bold, c.italic));
            let any = |tags: &[&str]| tags.iter().any(|f| has.contains(*f));
            let format = |app: &mut Self, label: &str, p: CharPatch| app.s.format(label, &p);
            ui.vertical(|ui| {
                let b = w::small(ui, &t, "Number Style", "page_number", State::enabled(any(&["onum", "lnum", "pnum", "tnum"])), true);
                w::menu(&b, false, |ui| {
                    for f in Figures::ALL {
                        if w::check(ui, f.label(), c.figures == f) {
                            format(self, "Number Style", CharPatch { figures: Some(f), ..Default::default() });
                        }
                    }
                });
                let b = w::small(ui, &t, "Ligatures", "typography", State::enabled(any(&["liga", "clig", "dlig", "hlig"])), true);
                w::menu(&b, false, |ui| {
                    for l in Ligatures::ALL {
                        if w::check(ui, l.label(), c.ligatures == l) {
                            format(self, "Ligatures", CharPatch { ligatures: Some(l), ..Default::default() });
                        }
                    }
                });
                let sets: Vec<u8> = (1..=20).filter(|n| has.contains(&format!("ss{n:02}"))).collect();
                let b = w::small(ui, &t, "Stylistic Sets", "typography", State::enabled(!sets.is_empty()), true);
                w::menu(&b, false, |ui| {
                    if w::check(ui, "Default", c.style_set == 0) {
                        format(self, "Stylistic Set", CharPatch { style_set: Some(0), ..Default::default() });
                    }
                    for n in &sets {
                        if w::check(ui, &trf("Set {n}", &[("n", n)]), c.style_set == *n) {
                            format(self, "Stylistic Set", CharPatch { style_set: Some(*n), ..Default::default() });
                        }
                    }
                });
            });
            ui.vertical(|ui| {
                let st = State { on: c.swash, off: !any(&["swsh", "cswh"]) };
                if w::small(ui, &t, "Swash", "text_fx", st, false).clicked() {
                    format(self, "Swash", CharPatch { swash: Some(!c.swash), ..Default::default() });
                }
                let st = State { on: c.alternates, off: !has.contains("salt") };
                if w::small(ui, &t, "Alternates", "text_fx", st, false).on_hover_text(tr("Other forms of the letters")).clicked() {
                    format(self, "Stylistic Alternates", CharPatch { alternates: Some(!c.alternates), ..Default::default() });
                }
            });
        });
    }

    pub fn word_art_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some((id, a)) = self.s.selected_objects().find_map(|o| match &o.kind {
            PubObjectKind::WordArt(a) => Some((o.id, a.clone())),
            _ => None,
        }) else {
            return;
        };
        w::group(ui, &t, "Text", None, |ui| {
            if w::big(ui, &t, "Edit\nText", "wordart", State::default(), false).clicked() {
                self.dialogs.push(Dialog::WordArt { id, text: a.text.clone() });
            }
            let font = a.style.font.clone().unwrap_or_else(|| self.s.doc.scheme_fonts().0);
            ui.vertical(|ui| {
                if let Some(f) = self.font_picker(ui, "wordart font", &font, 130.0) {
                    self.art("Font", |a| a.style.font = Some(f.clone()));
                }
                ui.horizontal(|ui| {
                    let style = t.icon_button_style();
                    if w::tool(ui, &style, "Bold", "bold", State::on(a.style.bold)).clicked() {
                        self.art("Bold", |a| a.style.bold = !a.style.bold);
                    }
                    if w::tool(ui, &style, "Italic", "italic", State::on(a.style.italic)).clicked() {
                        self.art("Italic", |a| a.style.italic = !a.style.italic);
                    }
                    if w::tool(ui, &style, "Even height", "size", State::on(a.style.even_height)).clicked() {
                        self.art("Even Height", |a| a.style.even_height = !a.style.even_height);
                    }
                    if w::tool(ui, &style, "Vertical text", "direction", State::on(a.style.vertical)).clicked() {
                        self.s.update("Vertical Text", |o| {
                            if let PubObjectKind::WordArt(a) = &mut o.kind {
                                a.style.vertical = !a.style.vertical;
                                o.rect_pt.swap(2, 3);
                            }
                        });
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Spacing")).size(11.0));
                    let mut v = a.style.tracking;
                    if w::number(ui, &mut v, -20.0..=100.0, 0.1, " pt", 1) {
                        self.art("Spacing", |a| a.style.tracking = v);
                    }
                });
            });
        });
        w::group(ui, &t, "WordArt Styles", None, |ui| {
            let b = w::big(ui, &t, "Styles", "styles", State::default(), true);
            w::menu(&b, true, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(420.0);
                    for i in 0..12 {
                        if w::tile(ui, &t, vec2(98.0, 60.0), "", &trf("Style {n}", &[("n", &(i + 1))]), false, |ui, r| {
                            self.word_art_picture(ui, r, i)
                        })
                        .clicked()
                        {
                            let new = self.s.doc.new_word_art("", i);
                            self.s.update("WordArt Style", |o| {
                                if let (PubObjectKind::WordArt(a), PubObjectKind::WordArt(n)) = (&mut o.kind, &new.kind) {
                                    let (text, size, font) = (a.text.clone(), a.font_size, a.style.font.clone());
                                    *a = n.clone();
                                    (a.text, a.font_size, a.style.font) = (text, size, font);
                                    o.props.shadow = new.props.shadow;
                                }
                            });
                            ui.close();
                        }
                    }
                });
            });
            let b = w::big(ui, &t, "Change\nShape", "shapes", State::default(), true);
            w::menu(&b, true, |ui| {
                let mut chosen = None;
                w::gallery(ui, 330.0, 380.0, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (id, label) in [("textPlain", "Straight")].into_iter().chain(WARPS.iter().map(|p| (p.id, p.label))) {
                            let dark = t.dark;
                            let r = w::tile(ui, &t, vec2(76.0, 42.0), "", label, a.style.warp == id, |ui, r| {
                                self.pics.objects(ui, r.shrink(1.0), &format!("warp {id} {dark}"), 0, || warp_sample(id, dark));
                            });
                            if r.clicked() {
                                chosen = Some(id);
                            }
                        }
                    });
                });
                if let Some(id) = chosen {
                    self.art("Change Shape", |a| {
                        a.style.warp = id.to_owned();
                        a.style.adjust.clear();
                        a.wave = false;
                    });
                    ui.close();
                }
            });
            self.looks(ui, "WordArt");
        });
        self.arrange_group(ui);
        self.size_group(ui);
    }

    fn art(&mut self, label: &str, f: impl Fn(&mut WordArtData)) {
        self.s.update(label, |o| {
            if let PubObjectKind::WordArt(a) = &mut o.kind {
                f(a);
            }
        });
    }
}

fn warp_sample(id: &str, dark: bool) -> Vec<PubObject> {
    let d = Publication::from_template(TemplateKind::BlankLetter);
    let mut o = d.new_word_art("abcde", 0);
    (o.rect_pt, o.props.shadow) = ([0.0, 0.0, 60.0, 30.0], None);
    if let PubObjectKind::WordArt(a) = &mut o.kind {
        a.style.warp = id.to_owned();
        a.fill = if dark { [235, 235, 235, 255] } else { [50, 54, 60, 255] };
    }
    vec![o]
}
