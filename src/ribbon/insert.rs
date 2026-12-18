//! Insert and Mailings: what can be put on a page.

use std::hash::{DefaultHasher, Hash, Hasher};

use chrono::Datelike;
use egui::{RichText, Ui, vec2};
use pubcraft_core::dates::Locale;
use pubcraft_core::fields;
use pubcraft_core::gallery::{PARTS, PartCategory};
use pubcraft_core::model::*;

use crate::app::App;
use crate::backstage::BackstageTab;
use crate::canvas::Tool;
use crate::commands as cmd;
use crate::dialogs::Dialog;
use crate::files::Purpose;
use crate::lang::{tr, trf, trn};
use crate::widgets::{self as w, State};

impl App {
    pub fn insert_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        w::group(ui, &t, "Pages", None, |ui| {
            let b = w::big(ui, &t, "Page", "add_page", State::default(), true);
            w::menu(&b, false, |ui| {
                for id in [cmd::INSERT_PAGE, cmd::DUPLICATE_PAGE, cmd::INSERT_PAGES] {
                    self.menu_cmd(ui, id);
                }
            });
            let b = w::big(ui, &t, "Catalog\nPages", "table", State::default(), true);
            w::menu(&b, false, |ui| {
                ui.label(tr("One entry per recipient, in a grid."));
                for (c, r) in [(1, 2), (1, 4), (2, 2), (2, 4), (3, 3), (3, 8)] {
                    if w::item(ui, &trf("{n} entries a page ({columns} \u{d7} {rows})", &[("n", &(c * r)), ("columns", &c), ("rows", &r)])) {
                        self.catalog(c, r);
                    }
                }
            });
        });
        w::group(ui, &t, "Tables", None, |ui| {
            let b = w::big(ui, &t, "Table", "table", State::default(), true);
            w::menu(&b, true, |ui| self.table_menu(ui));
        });
        w::group(ui, &t, "Illustrations", None, |ui| {
            self.big_cmd(ui, "Pictures", "image", cmd::PICTURE);
            ui.vertical(|ui| {
                self.small_cmd(ui, "Online Pictures", "language", cmd::ONLINE_PICTURE);
                #[cfg(target_os = "windows")]
                self.small_cmd(ui, "Scan Picture", "picture", cmd::SCAN_PICTURE);
            });
            let b = w::big(ui, &t, "Shapes", "shapes", State::on(matches!(self.tool, Tool::Shape(_) | Tool::Pen(_))), true);
            if let Some(Some(name)) = w::menu(&b, true, |ui| self.shape_gallery(ui, true)) {
                self.shape_tool(name);
            }
            let on = self.tool == Tool::PictureFrame;
            if w::big(ui, &t, "Picture\nPlaceholder", "picture", State::on(on), false)
                .on_hover_text(tr("Draw a frame to put a picture in later"))
                .clicked()
            {
                self.tool = if on { Tool::Select } else { Tool::PictureFrame };
            }
        });
        w::group(ui, &t, "Building Blocks", None, |ui| {
            use PartCategory as P;
            for (label, icon, cats) in [
                ("Page\nParts", "block", &[P::Headings, P::PullQuotes, P::Sidebars, P::Stories][..]),
                ("Calendars", "calendar", &[P::Calendars]),
                ("Borders &\nAccents", "border", &[P::Borders]),
                ("Advertise-\nments", "megaphone", &[P::Advertisements]),
            ] {
                let b = w::big(ui, &t, label, icon, State::default(), true);
                w::menu(&b, true, |ui| self.parts_gallery(ui, cats));
            }
        });
        w::group(ui, &t, "Text", None, |ui| {
            self.big_cmd(ui, "Draw\nText Box", "textbox", cmd::TEXT_BOX);
            let b = w::big(ui, &t, "Business\nInformation", "info", State::default(), true);
            w::menu(&b, true, |ui| self.business_menu(ui));
            let b = w::big(ui, &t, "WordArt", "wordart", State::default(), true);
            w::menu(&b, true, |ui| self.word_art_gallery(ui));
            ui.vertical(|ui| {
                self.small_cmd(ui, "Insert File", "file_text", cmd::TEXT_FILE);
                self.small_cmd(ui, "Symbol", "symbol", cmd::SYMBOL);
                self.small_cmd(ui, "Date & Time", "date", cmd::DATE_TIME);
            });
        });
        w::group(ui, &t, "Links", None, |ui| {
            self.big_cmd(ui, "Link", "link", cmd::HYPERLINK);
            self.big_cmd(ui, "Bookmark", "bookmark", cmd::BOOKMARK);
        });
        w::group(ui, &t, "Header & Footer", None, |ui| {
            for (label, icon) in [("Header", "header"), ("Footer", "footer")] {
                if w::big(ui, &t, label, icon, State::default(), false).on_hover_text(tr("Text on every page of the master")).clicked() {
                    self.dialogs.push(Dialog::header_footer(&self.s.doc));
                }
            }
            let b = w::big(ui, &t, "Page\nNumber", "page_number", State::default(), true);
            w::menu(&b, false, |ui| self.page_number_menu(ui));
        });
        w::group(ui, &t, "Codes", None, |ui| self.big_cmd(ui, "QR\nCode", "qr", cmd::QR_CODE));
    }

    fn page_number_menu(&mut self, ui: &mut Ui) {
        let places = [
            ("Top Left", TextAlign::Left, false),
            ("Top Center", TextAlign::Center, false),
            ("Top Right", TextAlign::Right, false),
            ("Bottom Left", TextAlign::Left, true),
            ("Bottom Center", TextAlign::Center, true),
            ("Bottom Right", TextAlign::Right, true),
        ];
        for (name, align, foot) in places {
            if w::item(ui, name) {
                let [pw, ph] = self.s.doc.page_dims_pt();
                let m = self.s.doc.margins;
                let y = if foot { (ph - m.bottom * 0.75).min(ph - 24.0) } else { (m.top * 0.3).max(4.0) };
                let mut o = self.s.doc.new_text_box([m.left, y, (pw - m.left - m.right).max(60.0), 20.0]);
                o.name = "Page Number".into();
                if let Some(b) = pubcraft_core::ops::text_of_mut(&mut o) {
                    (b.text, b.align) = (format!("<<{}>>", fields::PAGE_NUMBER), align);
                }
                self.s.change("Page Number", |s| {
                    let Some(page) = s.doc.current_page() else { return };
                    let id = page.master_id.or(s.doc.masters.first().map(|m| m.id));
                    o.id = s.doc.alloc_id();
                    if let Some(m) = s.doc.masters.iter_mut().find(|m| Some(m.id) == id) {
                        m.objects.push(o);
                    }
                    let at = s.doc.active_page;
                    if let Some(p) = s.doc.pages.get_mut(at) {
                        (p.master_id, p.hide_master) = (id, false);
                    }
                });
            }
        }
        ui.separator();
        if w::item(ui, "At the Cursor") {
            self.insert_code("Page Number", fields::PAGE_NUMBER);
        }
        if w::item(ui, "Number of Pages") {
            self.insert_code("Number of Pages", fields::PAGE_COUNT);
        }
        ui.separator();
        self.menu_cmd(ui, cmd::RENAME_PAGE);
        let hidden = self.s.doc.current_page().is_some_and(|p| p.hide_master);
        if w::check(ui, "Hide Master Page Here", hidden) {
            self.s.change("Hide Master Page", |m| {
                if let Some(p) = m.doc.current_page_mut() {
                    p.hide_master = !hidden;
                }
            });
        }
    }

    /// Let the selected picture, or a new one, show the file that a field names.
    pub fn picture_field(&mut self, name: &str) {
        let here = self.s.selected().filter(|o| matches!(o.kind, PubObjectKind::Picture(_))).map(|o| o.id);
        if here.is_none() {
            self.run(cmd::PICTURE_FRAME);
        }
        let Some(id) = here.or_else(|| self.s.selected().map(|o| o.id)) else { return };
        let missing = self.s.change("Picture Field", |m| {
            if let Some(PubObjectKind::Picture(p)) = m.doc.find_object_mut(id).map(|o| &mut o.kind) {
                p.field = Some(name.to_owned());
            }
            m.doc.gather_merge_pictures().1
        });
        self.pictures_missing(&missing);
    }

    pub fn insert_code(&mut self, label: &str, name: &str) {
        let view = self.view.visible_page();
        self.s.insert_text(label, &format!("<<{name}>>"), view);
    }

    fn parts_gallery(&mut self, ui: &mut Ui, cats: &[PartCategory]) {
        let t = self.theme;
        let mut chosen = None;
        let (mut own, mut gone) = (None, None);
        let calendars = cats.contains(&PartCategory::Calendars);
        let language_key = ui.make_persistent_id(("calendar language", self.default_date_locale().tag()));
        let mut locale = ui.data(|d| d.get_temp(language_key)).unwrap_or_else(|| self.default_date_locale());
        w::gallery(ui, 400.0, 430.0, |ui| {
            if calendars {
                ui.label(tr("Language"));
                ui.horizontal_wrapped(|ui| {
                    for choice in Locale::ALL {
                        ui.selectable_value(&mut locale, choice, w::date_locale_name(choice));
                    }
                });
                ui.data_mut(|d| d.insert_temp(language_key, locale));
            }
            for cat in cats {
                if self.own_blocks.iter().any(|b| b.category == *cat) {
                    w::heading(ui, &t, &trf("My {things}", &[("things", &tr(cat.label()))]));
                    ui.horizontal_wrapped(|ui| {
                        for (i, b) in self.own_blocks.iter().enumerate().filter(|(_, b)| b.category == *cat) {
                            let version =
                                b.objects.iter().fold(b.objects.len() as u64, |a, o| a.wrapping_mul(31) ^ u64::from(o.rect_pt[2].to_bits()));
                            let r = w::tile(ui, &t, vec2(124.0, 78.0), &b.name, "", false, |ui, r| {
                                ui.painter().rect_filled(r, 0.0, egui::Color32::WHITE);
                                self.pics.objects(ui, r, &format!("own {} {}", cat.label(), b.name), version, || b.objects.clone());
                            });
                            if r.clicked() {
                                own = Some(i);
                            }
                            r.context_menu(|ui| {
                                if ui.button(tr("Delete from the gallery")).clicked() {
                                    gone = Some(i);
                                    ui.close();
                                }
                            });
                        }
                    });
                }
                w::heading(ui, &t, cat.label());
                ui.horizontal_wrapped(|ui| {
                    for (i, p) in PARTS.iter().enumerate().filter(|(_, p)| p.category == *cat) {
                        let key = self.s.doc.palette();
                        let mut version = key.primary.iter().chain(&key.accent1).fold(0u64, |a, b| a.wrapping_mul(31) + u64::from(*b));
                        if *cat == PartCategory::Calendars {
                            let today = chrono::Local::now().date_naive();
                            let mut revision = DefaultHasher::new();
                            (version, locale.tag(), today.year(), today.month()).hash(&mut revision);
                            version = revision.finish();
                        }
                        let r = w::tile(ui, &t, vec2(124.0, 78.0), p.name, "", false, |ui, r| {
                            let doc = &self.s.doc;
                            ui.painter().rect_filled(r, 0.0, egui::Color32::WHITE);
                            self.pics.objects(ui, r, &format!("part {i}"), version, || p.build_with_locale(doc, locale));
                        });
                        if r.clicked() {
                            chosen = Some(p);
                        }
                    }
                });
            }
        });
        if let Some(b) = own.and_then(|i| self.own_blocks.get(i)) {
            let (name, objects) = (b.name.clone(), b.objects.clone());
            self.add(&name, objects);
            ui.close();
        }
        if let Some(i) = gone {
            self.remove_block(i);
        }
        if let Some(p) = chosen {
            let objects = p.build_with_locale(&self.s.doc, locale);
            self.add(p.name, objects);
            ui.close();
        }
    }

    fn business_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        w::heading(ui, &t, "Fields");
        for name in fields::BUSINESS {
            if w::item(ui, name.trim_start_matches("My ")) {
                self.insert_code("Business Information", name);
                ui.close();
            }
        }
        self.parts_gallery(ui, &[PartCategory::Business]);
        self.menu_cmd(ui, cmd::BUSINESS_INFO);
    }

    fn word_art_gallery(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let mut chosen = None;
        w::gallery(ui, 420.0, 380.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                for i in 0..12 {
                    let r = w::tile(ui, &t, vec2(98.0, 64.0), "", &trf("WordArt style {n}", &[("n", &(i + 1))]), false, |ui, r| {
                        self.word_art_picture(ui, r, i)
                    });
                    if r.clicked() {
                        chosen = Some(i);
                    }
                }
            });
        });
        if let Some(i) = chosen {
            let o = self.s.doc.new_word_art("Your Text Here", i);
            self.add("WordArt", vec![o]);
            self.edit_special();
            ui.close();
        }
    }

    pub fn word_art_picture(&mut self, ui: &Ui, r: egui::Rect, style: usize) {
        let doc = &self.s.doc;
        let p = doc.palette().primary;
        let version = u64::from(u32::from_le_bytes(p));
        ui.painter().rect_filled(r, 0.0, egui::Color32::WHITE);
        self.pics.objects(ui, r, &format!("wordart {style}"), version, || vec![doc.new_word_art("WordArt", style)]);
    }

    fn catalog(&mut self, cols: usize, rows: usize) {
        let ids = self.s.selection.clone();
        let r = self.s.change("Catalog Pages", |m| m.doc.catalog_merge(&ids, cols, rows));
        match r {
            Ok(n) => self.say(trn(n, "{n} catalog page was added at the end.", "{n} catalog pages were added at the end.")),
            Err(e) => self.fail("Catalog Pages", e),
        }
    }

    pub fn mailings_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let some = !self.s.doc.mail_merge.rows.is_empty();
        w::group(ui, &t, "Start", None, |ui| {
            let b = w::big(ui, &t, "Select\nRecipients", "people", State::default(), true);
            w::menu(&b, false, |ui| {
                if w::item(ui, "Use an Existing List...") {
                    self.ask_file(Purpose::Recipients);
                }
                if w::item(ui, "Type a New List...") {
                    self.s.change("New List", |m| m.doc.mail_merge = MailMergeState::empty());
                    self.dialogs.push(Dialog::recipients());
                }
            });
            self.big_cmd(ui, "Edit\nRecipients", "envelope", cmd::MERGE_RECIPIENTS);
        });
        w::group(ui, &t, "Write & Insert Fields", None, |ui| {
            let b = w::big(ui, &t, "Insert\nMerge Field", "field", State::default(), true);
            w::menu(&b, false, |ui| {
                for name in self.s.doc.mail_merge.columns.clone() {
                    if w::item(ui, &name) {
                        self.insert_code("Merge Field", &name);
                    }
                }
                ui.separator();
                ui.menu_button(tr("Picture Named by"), |ui| {
                    for name in self.s.doc.mail_merge.columns.clone() {
                        if w::item(ui, &name) {
                            self.picture_field(&name);
                            ui.close();
                        }
                    }
                });
            });
            ui.vertical(|ui| {
                for (name, icon) in pubcraft_core::merge::COMPOSITE.into_iter().zip(["envelope", "people", "field"]) {
                    if w::small(ui, &t, name, icon, State::default(), false).clicked() {
                        self.insert_code(name, name);
                    }
                }
            });
        });
        w::group(ui, &t, "Preview Results", None, |ui| {
            self.big_cmd(ui, "Preview\nResults", "preview", cmd::MERGE_PREVIEW);
            let m = &self.s.doc.mail_merge;
            let all = m.included();
            let at = all.iter().position(|i| *i == m.current_index).map_or(0, |i| i + 1);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let n = all.len() as isize;
                    for (icon, tip, by) in [("first", "First", -n), ("prev", "Previous", -1), ("next", "Next", 1), ("last", "Last", n)] {
                        if w::tool(ui, &t.icon_button_style(), &format!("{tip} recipient"), icon, State::enabled(some)).clicked() {
                            self.s.doc.mail_merge.step(by);
                            self.s.revision += 1;
                        }
                    }
                });
                ui.label(RichText::new(trf("Recipient {n} of {all}", &[("n", &at), ("all", &all.len())])).size(11.0));
            });
        });
        w::group(ui, &t, "Finish", None, |ui| {
            let b = w::big(ui, &t, "Finish &\nMerge", "finish", State::enabled(some), true);
            w::menu(&b, false, |ui| {
                if w::item(ui, "Merge to Printer...") {
                    self.back.merge = true;
                    self.backstage = Some(BackstageTab::Print);
                }
                if w::item(ui, "Merge to PDF...") {
                    self.back.merge = true;
                    self.backstage = Some(BackstageTab::Export);
                }
                if w::item(ui, "Merge to E-mail...") {
                    self.dialogs.push(Dialog::mail(&self.s.doc, true));
                }
                if w::item(ui, "Send E-mail Merge...") {
                    self.run(cmd::MERGE_SEND);
                }
                if w::item(ui, "Merge to New Publication") {
                    let doc = self.s.doc.merged();
                    self.leave(crate::files::After::Replace(Box::new(doc)));
                }
            });
        });
    }
}
