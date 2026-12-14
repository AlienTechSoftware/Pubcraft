//! Pages, margins, guides, masters and schemes.

use egui::Ui;
use pubcraft_core::model::*;

use super::{Act, Dialog, answer, field, form, row};
use crate::app::App;
use crate::lang::tr;
use crate::widgets as w;

impl Dialog {
    pub fn page_options(doc: &Publication) -> Self {
        let p = doc.current_page();
        Self::PageOptions { name: p.map(|p| p.name.clone()).unwrap_or_default(), section: p.and_then(|p| p.section) }
    }

    pub fn page_setup(doc: &Publication) -> Self {
        Self::PageSetup { size: doc.page_size, orientation: doc.orientation, scale: false }
    }

    pub fn guides(doc: &Publication) -> Self {
        Self::Guides(Box::new((doc.margins, doc.guides.clone(), doc.settings.baselines)))
    }

    pub fn header_footer(doc: &Publication) -> Self {
        let id = doc.current_page().and_then(|p| p.master_id);
        let m = doc.masters.iter().find(|m| Some(m.id) == id).or(doc.masters.first());
        Self::HeaderFooter {
            master: m.map_or(0, |m| m.id),
            header: m.map(|m| m.header_text.clone()).unwrap_or_default(),
            footer: m.map(|m| m.footer_text.clone()).unwrap_or_default(),
            number: m.is_some_and(|m| m.show_page_number),
        }
    }
}

impl App {
    pub(super) fn page_dialog(&mut self, ui: &mut Ui, d: &mut Dialog) -> Act {
        let mut can = true;
        match d {
            Dialog::InsertPages { count, after, copy } => {
                form(ui, "insert pages", |ui| {
                    row(ui, "Number of pages", |ui| ui.add(egui::DragValue::new(count).range(1..=200)));
                    row(ui, "Where", |ui| {
                        ui.selectable_value(after, false, tr("Before this page"));
                        ui.selectable_value(after, true, tr("After this page"));
                    });
                    row(ui, "Contents", |ui| {
                        ui.selectable_value(copy, false, tr("Blank"));
                        ui.selectable_value(copy, true, tr("Copy of this page"));
                    });
                });
            }
            Dialog::PageOptions { name, section } => {
                form(ui, "page options", |ui| {
                    row(ui, "Page name", |ui| field(ui, name, "", 220.0));
                    let mut on = section.is_some();
                    row(ui, "Section", |ui| ui.checkbox(&mut on, tr("Start a new section here")));
                    *section = if on { Some(section.unwrap_or_default()) } else { None };
                    if let Some(s) = section {
                        row(ui, "Numbering", |ui| ui.checkbox(&mut s.goes_on, tr("Continue from the section before")));
                        row(ui, "Number from", |ui| ui.add_enabled(!s.goes_on, egui::DragValue::new(&mut s.start).range(0..=99_999)));
                        row(ui, "Number style", |ui| {
                            for st in [
                                NumberStyle::Decimal,
                                NumberStyle::LowerRoman,
                                NumberStyle::UpperRoman,
                                NumberStyle::LowerAlpha,
                                NumberStyle::UpperAlpha,
                            ] {
                                ui.selectable_value(&mut s.style, st, st.format(1).trim_end_matches('.'));
                            }
                        });
                    }
                });
            }
            Dialog::PageSetup { size, orientation, scale } => {
                form(ui, "page setup", |ui| {
                    row(ui, "Page size", |ui| {
                        egui::ComboBox::from_id_salt("page size").selected_text(tr(size.label())).width(180.0).show_ui(ui, |ui| {
                            for s in PageSizePreset::ALL_NAMED {
                                ui.selectable_value(size, s, tr(s.label()));
                            }
                        });
                    });
                    let [mut pw, mut ph] = size.size_pt();
                    let a = row(ui, "Width", |ui| self.length(ui, &mut pw, 18.0..=17_280.0));
                    let b = row(ui, "Height", |ui| self.length(ui, &mut ph, 18.0..=17_280.0));
                    if a || b {
                        *size = PageSizePreset::Custom(pw, ph);
                    }
                    row(ui, "Orientation", |ui| {
                        ui.selectable_value(orientation, Orientation::Portrait, tr("Portrait"));
                        ui.selectable_value(orientation, Orientation::Landscape, tr("Landscape"));
                    });
                    row(ui, "Contents", |ui| ui.checkbox(scale, tr("Scale what is on the pages to fit")));
                });
                can = size.size_pt().iter().all(|v| (18.0..=17_280.0).contains(v));
            }
            Dialog::Guides(g) => {
                let (m, g, b) = &mut **g;
                let [pw, ph] = self.s.doc.page_dims_pt();
                form(ui, "guides", |ui| {
                    ui.strong(tr("Margins"));
                    ui.end_row();
                    row(ui, "Left", |ui| self.length(ui, &mut m.left, 0.0..=pw / 2.0));
                    row(ui, "Right", |ui| self.length(ui, &mut m.right, 0.0..=pw / 2.0));
                    row(ui, "Top", |ui| self.length(ui, &mut m.top, 0.0..=ph / 2.0));
                    row(ui, "Bottom", |ui| self.length(ui, &mut m.bottom, 0.0..=ph / 2.0));
                    ui.strong(tr("Grid"));
                    ui.end_row();
                    row(ui, "Columns", |ui| {
                        ui.add(egui::DragValue::new(&mut g.columns).range(1..=50));
                        ui.label(tr("Spacing"));
                        self.length(ui, &mut g.col_gutter, 0.0..=144.0);
                    });
                    row(ui, "Rows", |ui| {
                        ui.add(egui::DragValue::new(&mut g.rows).range(1..=50));
                        ui.label(tr("Spacing"));
                        self.length(ui, &mut g.row_gutter, 0.0..=144.0);
                    });
                    ui.strong(tr("Baselines"));
                    ui.end_row();
                    row(ui, "Show", |ui| ui.checkbox(&mut b.show, tr("Show baselines")));
                    row(ui, "Spacing", |ui| w::number(ui, &mut b.spacing, 3.0..=144.0, 0.25, " pt", 1));
                    row(ui, "Offset", |ui| w::number(ui, &mut b.offset, 0.0..=144.0, 0.25, " pt", 1));
                });
            }
            Dialog::HeaderFooter { header, footer, number, .. } => {
                form(ui, "header", |ui| {
                    for (label, text) in [("Header", &mut *header), ("Footer", &mut *footer)] {
                        row(ui, label, |ui| {
                            ui.add(egui::TextEdit::singleline(text).desired_width(280.0));
                            ui.menu_button(tr("Insert"), |ui| {
                                use pubcraft_core::fields as f;
                                for c in [f::PAGE_NUMBER, f::PAGE_COUNT, f::DATE, f::TIME, f::BUSINESS[0]] {
                                    if w::item(ui, c.trim_start_matches("My ")) {
                                        text.push_str(&format!("<<{c}>>"));
                                    }
                                }
                            });
                        });
                    }
                    row(ui, "Page number", |ui| ui.checkbox(number, tr("Show it in the footer")));
                });
            }
            Dialog::RenameMaster { name, .. } => {
                field(ui, name, "Name", 240.0);
                can = !name.trim().is_empty();
            }
            Dialog::Colors(p) => {
                form(ui, "colours", |ui| {
                    for (name, c) in [
                        ("Main", &mut p.primary),
                        ("Accent 1", &mut p.secondary),
                        ("Accent 2", &mut p.accent1),
                        ("Accent 3", &mut p.accent2),
                        ("Accent 4", &mut p.accent3),
                        ("Text", &mut p.text_dark),
                        ("Grey", &mut p.muted),
                    ] {
                        row(ui, name, |ui| {
                            let mut v = w::color(*c);
                            if ui.color_edit_button_srgba(&mut v).changed() {
                                *c = v.to_srgba_unmultiplied();
                                c[3] = 255;
                            }
                        });
                    }
                });
            }
            Dialog::Fonts { head, body } => {
                form(ui, "fonts", |ui| {
                    for (name, f) in [("Headings", head), ("Body", body)] {
                        row(ui, name, |ui| {
                            if let Some(new) = self.font_picker(ui, name, f, 200.0) {
                                *f = new;
                            }
                        });
                    }
                });
            }
            _ => {}
        }
        match answer(ui, "OK", can) {
            None => return Act::Keep,
            Some(false) => return Act::Close,
            Some(true) => {}
        }
        match d {
            Dialog::InsertPages { count, after, copy } => {
                self.s.select(Vec::new());
                self.s.change("Insert Pages", |m| {
                    let at = m.doc.active_page;
                    for _ in 0..*count {
                        if *copy { m.doc.copy_page(at) } else { m.doc.add_blank_page(at) }
                    }
                    if !*after {
                        // The page they were to go before moves behind them.
                        m.doc.move_page(at, at + *count as usize);
                        m.doc.active_page = at;
                    }
                });
            }
            Dialog::PageOptions { name, section } => self.s.change("Page Options", |m| {
                if let Some(p) = m.doc.current_page_mut() {
                    (p.name, p.section) = (name.trim().to_owned(), *section);
                }
            }),
            Dialog::PageSetup { size, orientation, scale } => {
                self.s.change("Page Setup", |m| m.doc.resize_pages(*size, *orientation, *scale));
                self.view.zoom_to(crate::canvas::Zoom::Page);
            }
            Dialog::Guides(g) => self.s.change("Layout Guides", |m| {
                let custom = std::mem::take(&mut m.doc.guides.custom_guides);
                (m.doc.margins, m.doc.guides, m.doc.settings.baselines) = (**g).clone();
                m.doc.guides.custom_guides = custom;
            }),
            Dialog::HeaderFooter { master, header, footer, number } => self.s.change("Header and Footer", |m| {
                if let Some(x) = m.doc.masters.iter_mut().find(|x| x.id == *master) {
                    (x.header_text, x.footer_text, x.show_page_number) = (header.clone(), footer.clone(), *number);
                }
            }),
            Dialog::RenameMaster { id, name } => self.s.change("Rename Master Page", |m| {
                if let Some(x) = m.doc.masters.iter_mut().find(|x| x.id == *id) {
                    name.trim().clone_into(&mut x.name);
                }
            }),
            Dialog::Colors(p) => self.s.change("Color Scheme", |m| m.doc.set_custom_colors(**p)),
            Dialog::Fonts { head, body } => self.s.change("Font Scheme", |m| m.doc.set_font_scheme(&format!("{head} / {body}"))),
            _ => {}
        }
        Act::Close
    }
}
