//! Tables, codes, symbols, dates, links and the texts of WordArt and building blocks.

use egui::{RichText, Ui, vec2};
use pubcraft_core::fields;
use pubcraft_core::model::*;
use pubcraft_core::ops::TableFormat;

use super::{Act, Dialog, answer, field, form, lines, row};
use crate::app::App;
use crate::lang::tr;
use crate::widgets as w;

const BLOCKS: [(&str, u32, u32); 18] = [
    ("Latin-1", 0xa1, 0xff),
    ("Latin Extended", 0x100, 0x24f),
    ("Greek", 0x370, 0x3ff),
    ("Cyrillic", 0x400, 0x4ff),
    ("Punctuation", 0x2010, 0x205e),
    ("Superscripts", 0x2070, 0x209c),
    ("Currency", 0x20a0, 0x20bf),
    ("Letterlike", 0x2100, 0x214f),
    ("Fractions", 0x2150, 0x218b),
    ("Arrows", 0x2190, 0x21ff),
    ("Mathematics", 0x2200, 0x22ff),
    ("Technical", 0x2300, 0x23ff),
    ("Circled", 0x2460, 0x24ff),
    ("Boxes", 0x2500, 0x259f),
    ("Shapes", 0x25a0, 0x25ff),
    ("Symbols", 0x2600, 0x26ff),
    ("Dingbats", 0x2700, 0x27bf),
    ("Basic Latin", 0x21, 0x7e),
];

const FORMATS: [&str; 10] =
    ["%B %-d, %Y", "%-m/%-d/%Y", "%A, %B %-d, %Y", "%-d %B %Y", "%d.%m.%Y", "%Y-%m-%d", "%b %-d, %Y", "%-I:%M %p", "%H:%M", "%-m/%-d/%Y %-I:%M %p"];

/// What a link goes to, as stored.
const LINK_KINDS: [(&str, &str); 4] = [("Web page", "https://"), ("E-mail", "mailto:"), ("Page", "page:"), ("Bookmark", "bookmark:")];

impl App {
    pub fn open_hyperlink(&mut self) {
        let letters = self.s.edit.as_ref().is_some_and(|e| e.ed.has_selection());
        let (text, link) = if self.s.edit.is_some() {
            let text = self.s.editing_story().map(|(t, e)| e.selected_text(&t.text).to_owned()).unwrap_or_default();
            (text, self.s.text_style().and_then(|s| s.0.link))
        } else {
            (String::new(), self.s.selected().and_then(|o| o.props.link.clone()))
        };
        let link = link.unwrap_or_else(|| "https://".into());
        let kind = LINK_KINDS.iter().rposition(|k| link.starts_with(k.1)).unwrap_or(0);
        self.dialogs.push(Dialog::Hyperlink { text, link, letters, kind });
    }

    pub fn open_bookmark(&mut self) {
        let o = self.s.selected();
        self.dialogs.push(Dialog::Bookmark { id: o.map(|o| o.id), name: o.and_then(|o| o.props.bookmark.clone()).unwrap_or_default() });
    }

    fn bookmarks(&self) -> Vec<(u64, String)> {
        self.s.doc.pages.iter().flat_map(|p| &p.objects).filter_map(|o| Some((o.id, o.props.bookmark.clone()?))).collect()
    }

    fn link_fields(&mut self, ui: &mut Ui, text: &mut String, link: &mut String, letters: bool, kind: &mut usize) {
        form(ui, "link", |ui| {
            row(ui, "Link to", |ui| {
                for (i, (name, prefix)) in LINK_KINDS.iter().enumerate() {
                    if ui.selectable_label(*kind == i, tr(name)).clicked() && *kind != i {
                        *kind = i;
                        (*prefix).clone_into(link);
                    }
                }
            });
            if self.s.edit.is_some() && !letters {
                row(ui, "Text to show", |ui| ui.add(egui::TextEdit::singleline(text).desired_width(280.0)));
            }
            match *kind {
                2 => row(ui, "Page", |ui| {
                    let mut n = link.trim_start_matches("page:").parse::<usize>().unwrap_or(1);
                    ui.add(egui::DragValue::new(&mut n).range(1..=self.s.doc.pages.len()));
                    *link = format!("page:{n}");
                }),
                3 => row(ui, "Bookmark", |ui| {
                    let marks = self.bookmarks();
                    if marks.is_empty() {
                        ui.label(tr("There are no bookmarks yet."));
                    }
                    for (_, name) in marks {
                        let to = format!("bookmark:{name}");
                        if ui.selectable_label(*link == to, &name).clicked() {
                            *link = to;
                        }
                    }
                }),
                _ => {
                    row(ui, "Address", |ui| field(ui, link, "", 280.0));
                }
            }
        });
    }

    fn set_link(&mut self, text: &str, link: Option<String>, letters: bool) {
        // An empty link takes it away.
        let patch = CharPatch { link: Some(link.clone().unwrap_or_default()), ..Default::default() };
        if self.s.edit.is_some() {
            if letters || link.is_none() {
                return self.s.format("Hyperlink", &patch);
            }
            let shown = if text.trim().is_empty() { link.clone().unwrap_or_default() } else { text.to_owned() };
            self.s.format("Hyperlink", &patch);
            self.s.insert_text("Hyperlink", &shown, None);
            self.s.format("Hyperlink", &CharPatch { link: Some(String::new()), ..Default::default() });
        } else {
            self.s.update("Hyperlink", |o| o.props.link.clone_from(&link));
        }
    }

    pub(super) fn insert_dialog(&mut self, ui: &mut Ui, d: &mut Dialog) -> Act {
        match d {
            Dialog::Table { rows, cols } => {
                form(ui, "table", |ui| {
                    row(ui, "Rows", |ui| ui.add(egui::DragValue::new(rows).range(1..=pubcraft_core::ops::MAX_ROWS)));
                    row(ui, "Columns", |ui| ui.add(egui::DragValue::new(cols).range(1..=pubcraft_core::ops::MAX_COLS)));
                });
                let a = answer(ui, "Insert", true);
                if a == Some(true) {
                    self.insert_table(*rows, *cols, TableFormat::Banded);
                }
                close(a)
            }
            Dialog::QrCode(text) => {
                ui.label(tr("Web address or text in the code:"));
                field(ui, text, "https://", 320.0);
                let made = (!text.trim().is_empty()).then(|| self.s.doc.new_qr_code(text.trim()));
                if let Some(Err(e)) = &made {
                    ui.colored_label(egui::Color32::from_rgb(190, 50, 40), e);
                }
                let a = answer(ui, "Insert", matches!(made, Some(Ok(_))));
                if let (Some(true), Some(Ok(o))) = (a, made) {
                    self.add("QR Code", vec![o]);
                }
                close(a)
            }
            Dialog::Symbol { font, block, find } => self.symbols(ui, font, block, find),
            Dialog::DateTime { update } => {
                let now = chrono::Local::now();
                let mut chosen = None;
                ui.checkbox(update, tr("Update automatically"));
                ui.add_space(4.0);
                if *update {
                    for (name, f) in [(fields::DATE, FORMATS[0]), (fields::TIME, FORMATS[7])] {
                        if ui.button(now.format(f).to_string()).clicked() {
                            chosen = Some(format!("<<{name}>>"));
                        }
                    }
                } else {
                    for f in FORMATS {
                        let text = now.format(f).to_string();
                        if ui.button(&text).clicked() {
                            chosen = Some(text);
                        }
                    }
                }
                if let Some(t) = chosen {
                    let view = self.view.visible_page();
                    self.s.insert_text("Date and Time", &t, view);
                    return Act::Close;
                }
                cancel(ui)
            }
            Dialog::Hyperlink { text, link, letters, kind } => {
                let had = self.s.text_style().is_some_and(|s| s.0.link.is_some()) || self.s.selected().is_some_and(|o| o.props.link.is_some());
                self.link_fields(ui, text, link, *letters, kind);
                if had && ui.button(tr("Remove Link")).clicked() {
                    self.set_link("", None, *letters);
                    return Act::Close;
                }
                let can = LINK_KINDS.iter().all(|k| link.trim() != k.1) && !link.trim().is_empty();
                let a = answer(ui, "OK", can);
                if a == Some(true) {
                    self.set_link(text, Some(link.trim().to_owned()), *letters);
                }
                close(a)
            }
            Dialog::Bookmark { id, name } => {
                let marks = self.bookmarks();
                if !marks.is_empty() {
                    ui.label(tr("In this publication:"));
                }
                for (at, n) in &marks {
                    ui.horizontal(|ui| {
                        if ui.button(n).on_hover_text(tr("Go there")).clicked() {
                            self.s.reveal(*at);
                        }
                        if ui.small_button("\u{d7}").on_hover_text(tr("Delete this bookmark")).clicked() {
                            self.s.change("Delete Bookmark", |m| {
                                if let Some(o) = m.doc.find_object_mut(*at) {
                                    o.props.bookmark = None;
                                }
                            });
                        }
                    });
                }
                let Some(id) = *id else {
                    ui.label(tr("Select an object to give it a bookmark."));
                    return cancel(ui);
                };
                ui.label(tr("Name for the selected object:"));
                field(ui, name, "", 240.0);
                let taken = marks.iter().any(|(i, n)| *i != id && n == name.trim());
                if taken {
                    ui.label(tr("That name is already used."));
                }
                let a = answer(ui, "Set", !name.trim().is_empty() && !taken);
                if a == Some(true) {
                    self.s.change("Bookmark", |m| {
                        if let Some(o) = m.doc.find_object_mut(id) {
                            o.props.bookmark = Some(name.trim().to_owned());
                        }
                    });
                }
                close(a)
            }
            Dialog::KeepBlock { name, category } => {
                form(ui, "keep block", |ui| {
                    row(ui, "Name", |ui| field(ui, name, "", 240.0));
                    row(ui, "Gallery", |ui| {
                        egui::ComboBox::from_id_salt("block kind").selected_text(tr(category.label())).width(200.0).show_ui(ui, |ui| {
                            for k in crate::blocks::KINDS {
                                ui.selectable_value(category, k, tr(k.label()));
                            }
                        });
                    });
                });
                let taken = self.own_blocks.iter().any(|b| b.category == *category && b.name == name.trim());
                if taken {
                    ui.label(tr("It replaces the one that has this name."));
                }
                let a = answer(ui, if taken { "Replace" } else { "Save" }, !name.trim().is_empty());
                if a == Some(true) {
                    self.keep_block(name.trim(), *category);
                }
                close(a)
            }
            Dialog::Business(both) => {
                let (b, name) = &mut **both;
                let sets = &mut self.prefs.business;
                let mut kept = None;
                form(ui, "business sets", |ui| {
                    row(ui, "Set", |ui| {
                        if !sets.is_empty() {
                            let now = if sets.iter().any(|s| s.0 == *name) { name.as_str() } else { "Choose a set" };
                            egui::ComboBox::from_id_salt("business set").selected_text(now).width(150.0).show_ui(ui, |ui| {
                                for (n, info) in sets.iter() {
                                    if ui.selectable_label(n == name, n).clicked() {
                                        (*name, *b) = (n.clone(), info.clone());
                                    }
                                }
                            });
                        }
                        ui.add(egui::TextEdit::singleline(name).hint_text(tr("Name of a set")).desired_width(120.0).char_limit(60));
                        let at = sets.iter().position(|s| s.0 == name.trim());
                        let named = !name.trim().is_empty();
                        if ui.add_enabled(named, egui::Button::new(tr(if at.is_some() { "Update" } else { "Keep" }))).clicked() {
                            kept = Some((at, true));
                        }
                        if at.is_some() && ui.button(tr("Delete")).clicked() {
                            kept = Some((at, false));
                        }
                    });
                });
                if let Some((at, keep)) = kept {
                    match at {
                        Some(i) if keep => sets[i].1 = b.clone(),
                        Some(i) => drop(sets.remove(i)),
                        None => sets.push((name.trim().to_owned(), b.clone())),
                    }
                    self.save_prefs();
                }
                ui.small(tr("New publications start with the first set."));
                ui.separator();
                form(ui, "business", |ui| {
                    for (label, v) in [
                        ("Organization", &mut b.organization),
                        ("Name", &mut b.individual),
                        ("Job title", &mut b.job_title),
                        ("Tagline", &mut b.tagline),
                        ("Phone", &mut b.phone),
                        ("E-mail", &mut b.email),
                    ] {
                        row(ui, label, |ui| ui.add(egui::TextEdit::singleline(v).desired_width(280.0)));
                    }
                    row(ui, "Address", |ui| lines(ui, &mut b.address, 3, 280.0));
                });
                let a = answer(ui, "Save", true);
                if a == Some(true) {
                    self.s.change("Business Information", |m| m.doc.business_info = b.clone());
                }
                close(a)
            }
            Dialog::WordArt { id, text } => {
                lines(ui, text, 2, 340.0);
                let a = answer(ui, "OK", !text.trim().is_empty());
                if a == Some(true) {
                    self.s.change("Edit WordArt Text", |m| {
                        if let Some(PubObjectKind::WordArt(w)) = m.doc.find_object_mut(*id).map(|o| &mut o.kind) {
                            text.trim_end().clone_into(&mut w.text);
                        }
                    });
                }
                close(a)
            }
            Dialog::Block { id, title, body } => {
                form(ui, "block", |ui| {
                    row(ui, "Title", |ui| ui.add(egui::TextEdit::singleline(title).desired_width(320.0)));
                    row(ui, "Text", |ui| lines(ui, body, 5, 320.0));
                });
                ui.small(tr("Ungroup a building block to format its parts one by one."));
                let a = answer(ui, "OK", true);
                if a == Some(true) {
                    self.s.change("Edit Building Block", |m| {
                        if let Some(PubObjectKind::BuildingBlock(b)) = m.doc.find_object_mut(*id).map(|o| &mut o.kind) {
                            (b.title, b.body) = (title.clone(), body.clone());
                        }
                    });
                }
                close(a)
            }
            _ => Act::Close,
        }
    }

    fn symbols(&mut self, ui: &mut Ui, font: &mut String, block: &mut usize, find: &mut String) -> Act {
        let t = self.theme;
        if font.is_empty() {
            *font = self.s.text_style().map_or_else(|| self.s.doc.scheme_fonts().1, |s| s.0.font);
        }
        ui.horizontal(|ui| {
            ui.label(tr("Font"));
            if let Some(f) = self.font_picker(ui, "symbol font", font, 170.0) {
                *font = f;
            }
            ui.label(tr("Set"));
            egui::ComboBox::from_id_salt("symbol set").selected_text(tr(BLOCKS[*block].0)).width(120.0).show_ui(ui, |ui| {
                for (i, b) in BLOCKS.iter().enumerate() {
                    ui.selectable_value(block, i, tr(b.0));
                }
            });
            ui.label(tr("Code"));
            ui.add(egui::TextEdit::singleline(find).hint_text("2603").desired_width(60.0));
        });
        ui.add_space(6.0);
        let face = pubcraft_fonts::FontDb::global().face(font, "Regular");
        let code = u32::from_str_radix(find.trim().trim_start_matches("U+"), 16).ok().and_then(char::from_u32).filter(|c| !c.is_control());
        let (_, a, b) = BLOCKS[*block];
        let all: Vec<char> = match code {
            Some(c) => vec![c],
            None => (a..=b).filter_map(char::from_u32).filter(|c| face.covers(*c)).collect(),
        };
        let mut chosen = None;
        let ink = if t.dark { [235, 235, 235, 255] } else { [30, 30, 30, 255] };
        w::gallery(ui, 440.0, 260.0, |ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            if all.is_empty() {
                ui.label(tr("This font has none of these."));
            }
            ui.horizontal_wrapped(|ui| {
                for c in &all {
                    let r = w::tile(ui, &t, vec2(30.0, 30.0), "", &format!("{c}  U+{:04X}", u32::from(*c)), false, |ui, r| {
                        self.pics.objects(ui, r.expand(3.0), &format!("symbol {font} {c} {}", t.dark), 0, || {
                            let mut o =
                                pubcraft_core::blocks::label([0.0, 0.0, 20.0, 20.0], &c.to_string(), 13.0, ink, TextAlign::Center, VAlign::Middle);
                            if let Some(b) = pubcraft_core::ops::text_of_mut(&mut o) {
                                b.font_family.clone_from(font);
                            }
                            vec![o]
                        });
                    });
                    if r.clicked() {
                        chosen = Some(*c);
                    }
                }
            });
        });
        ui.label(RichText::new(tr("Click a symbol to insert it. The dialog stays open for more.")).small());
        if let Some(c) = chosen {
            let view = self.view.visible_page();
            let was = self.s.text_style().map(|s| s.0.font);
            let patch = |f: &str| CharPatch { font: Some(f.to_owned()), ..Default::default() };
            if self.s.edit.is_some() && was.as_deref() != Some(font) {
                self.s.format("Symbol", &patch(font));
            }
            self.s.insert_text("Symbol", &c.to_string(), view);
            if self.s.edit.is_some()
                && let Some(f) = was.filter(|f| f != font)
            {
                self.s.format("Symbol", &patch(&f));
            }
            if self.s.edit.is_none()
                && let Some(id) = self.s.selected().map(|o| o.id)
            {
                self.s.start_editing(id, None);
            }
        }
        cancel(ui)
    }
}

pub(super) fn close(a: Option<bool>) -> Act {
    if a.is_some() { Act::Close } else { Act::Keep }
}

fn cancel(ui: &mut Ui) -> Act {
    ui.add_space(10.0);
    let key = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if ui.add(egui::Button::new(tr("Close")).min_size(vec2(84.0, 24.0))).clicked() || key { Act::Close } else { Act::Keep }
}
