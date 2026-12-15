//! The recipient list and finishing a merge.

use egui::Ui;
use egui_extras::{Column, TableBuilder};
use pubcraft_core::mail::MailOptions;
use pubcraft_core::merge::MergeRow;
use pubcraft_core::model::Publication;

use super::insert::close;
use super::{Act, Dialog, RULES, answer, done, field, form, row};
use crate::app::App;
use crate::backstage::BackstageTab;
use crate::files::{After, ExportAs, Purpose};
use crate::lang::{tr, trf, trn};
use crate::widgets as w;

impl Dialog {
    pub fn recipients() -> Self {
        Self::Recipients { column: 0, rule: 0, value: String::new(), name: String::new() }
    }

    pub fn mail(doc: &Publication, merge: bool) -> Self {
        let mail = |c: &&String| c.to_lowercase().replace('-', "").contains("email");
        let to = doc.mail_merge.columns.iter().find(mail).filter(|_| merge).map(|c| format!("<<{c}>>")).unwrap_or_default();
        let subject = pubcraft_core::export::file_stem(&doc.title);
        Self::Mail { options: Box::new(MailOptions { to, subject, ..Default::default() }), merge }
    }
}

impl App {
    pub(super) fn merge_dialog(&mut self, ui: &mut Ui, d: &mut Dialog) -> Act {
        match d {
            Dialog::Recipients { column, rule, value, name } => {
                self.recipients_table(ui);
                ui.add_space(8.0);
                let columns = self.s.doc.mail_merge.columns.clone();
                *column = (*column).min(columns.len().saturating_sub(1));
                ui.horizontal(|ui| {
                    if ui.button(tr("Add Recipient")).clicked() {
                        self.s.change("Add Recipient", |m| {
                            let n = m.doc.mail_merge.columns.len();
                            m.doc.mail_merge.rows.push(MergeRow::new(vec![String::new(); n]));
                        });
                    }
                    if ui.button(tr("Use a File...")).clicked() {
                        self.ask_file(Purpose::Recipients);
                    }
                    if ui.button(tr("Find Duplicates")).on_hover_text(tr("Untick recipients that appear more than once")).clicked() {
                        let n = self.s.change("Find Duplicates", |m| m.doc.mail_merge.exclude_duplicates());
                        self.say(trn(n, "{n} duplicate was unticked.", "{n} duplicates were unticked."));
                    }
                    if ui.button(tr("Tick All")).clicked() {
                        self.s.change("Tick All", |m| m.doc.mail_merge.rows.iter_mut().for_each(|r| r.include = true));
                    }
                    let m = &self.s.doc.mail_merge;
                    ui.label(trf("{n} of {all} ticked", &[("n", &m.included().len()), ("all", &m.rows.len())]));
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Column"));
                    egui::ComboBox::from_id_salt("merge column").selected_text(columns.get(*column).map_or("", String::as_str)).show_ui(ui, |ui| {
                        for (i, c) in columns.iter().enumerate() {
                            ui.selectable_value(column, i, c);
                        }
                    });
                    for (label, down) in [("Sort A to Z", false), ("Sort Z to A", true)] {
                        if ui.button(tr(label)).clicked() {
                            self.s.change("Sort Recipients", |m| m.doc.mail_merge.sort_by(*column, down));
                        }
                    }
                    ui.separator();
                    egui::ComboBox::from_id_salt("merge rule").selected_text(tr(RULES[*rule].0)).show_ui(ui, |ui| {
                        for (i, r) in RULES.iter().enumerate() {
                            ui.selectable_value(rule, i, tr(r.0));
                        }
                    });
                    ui.add(egui::TextEdit::singleline(value).desired_width(110.0));
                    if ui.button(tr("Filter")).on_hover_text(tr("Tick only the recipients this is true for")).clicked() {
                        let r = RULES[*rule].1(value.clone());
                        self.s.change("Filter Recipients", |m| m.doc.mail_merge.filter(*column, &r));
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(name).hint_text(tr("New column")).desired_width(130.0));
                    if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(tr("Add Column"))).clicked() {
                        self.s.change("Add Column", |m| m.doc.mail_merge.add_column(name.trim()));
                        name.clear();
                    }
                    if ui.add_enabled(columns.len() > 1, egui::Button::new(tr("Delete Column"))).clicked() {
                        self.s.change("Delete Column", |m| m.doc.mail_merge.remove_column(*column));
                    }
                });
                // What is typed here is kept as it is typed, so there is nothing to cancel.
                if done(ui, "Done") { Act::Close } else { Act::Keep }
            }
            Dialog::FinishMerge => {
                ui.label(trn(self.s.doc.mail_merge.included().len(), "{n} recipient is ticked.", "{n} recipients are ticked."));
                let mut act = Act::Keep;
                for (label, to) in
                    [("Print", Some(BackstageTab::Print)), ("Save as PDF", Some(BackstageTab::Export)), ("Make a New Publication", None)]
                {
                    if ui.button(tr(label)).clicked() {
                        match to {
                            Some(t) => {
                                self.back.merge = true;
                                self.backstage = Some(t);
                            }
                            None => {
                                let doc = self.s.doc.merged();
                                self.leave(After::Replace(Box::new(doc)));
                            }
                        }
                        act = Act::Close;
                    }
                }
                if ui.button(tr("E-mail Messages")).clicked() {
                    self.dialogs.push(Dialog::mail(&self.s.doc, true));
                    act = Act::Close;
                }
                if ui.button(tr("Send E-mail Merge...")).clicked() {
                    self.dialogs.push(Dialog::mail_delivery(&self.s.doc, None));
                    act = Act::Close;
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) { Act::Close } else { act }
            }
            Dialog::Mail { options: o, merge } => {
                form(ui, "mail", |ui| {
                    if *merge {
                        row(ui, "To", |ui| {
                            let now = o.to.trim_matches(['<', '>']).to_owned();
                            egui::ComboBox::from_id_salt("mail to").selected_text(&now).width(200.0).show_ui(ui, |ui| {
                                for c in &self.s.doc.mail_merge.columns {
                                    if ui.selectable_label(*c == now, c).clicked() {
                                        o.to = format!("<<{c}>>");
                                    }
                                }
                            });
                        });
                    } else {
                        row(ui, "To", |ui| field(ui, &mut o.to, "name@example.org", 320.0));
                    }
                    row(ui, "Subject", |ui| ui.add(egui::TextEdit::singleline(&mut o.subject).desired_width(320.0)));
                    row(ui, "Publication", |ui| {
                        ui.checkbox(&mut o.pages, tr("In the message"));
                        ui.checkbox(&mut o.pdf, tr("As a PDF attached to it"));
                    });
                });
                ui.add_space(6.0);
                ui.add(egui::TextEdit::multiline(&mut o.text).hint_text(tr("Words before the publication")).desired_width(420.0).desired_rows(4));
                ui.add_space(4.0);
                if *merge {
                    ui.small(tr("Fields such as <<First Name>> can be used in the subject and the text."));
                    ui.small(trf(
                        "One message file is made for each of the {n} ticked recipients.",
                        &[("n", &self.s.doc.mail_merge.included().len())],
                    ));
                }
                ui.small(tr("Pubcraft sends nothing itself: your mail program opens the file, and you send it there."));
                let ready = !o.subject.trim().is_empty() && (!*merge || !o.to.is_empty());
                let a = answer(ui, if *merge { "Choose a Folder..." } else { "Save Message..." }, ready);
                if a == Some(true) {
                    let o = o.clone();
                    self.ask_file(if *merge { Purpose::MailFolder(o) } else { Purpose::Export(ExportAs::Mail(o)) });
                }
                if *merge && ui.add_enabled(ready, egui::Button::new(tr("Review & Send..."))).clicked() {
                    let o = (**o).clone();
                    self.dialogs.push(Dialog::mail_delivery(&self.s.doc, Some(o)));
                    return Act::Close;
                }
                close(a)
            }
            _ => Act::Close,
        }
    }

    fn recipients_table(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let (columns, rows) = (self.s.doc.mail_merge.columns.clone(), self.s.doc.mail_merge.rows.len());
        let mut edits: Vec<(usize, Option<(usize, String)>)> = Vec::new();
        let mut gone = None;
        ui.set_width(820.0);
        egui::ScrollArea::horizontal().show(ui, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .column(Column::exact(24.0))
                .columns(Column::initial(118.0).at_least(40.0).resizable(true).clip(true), columns.len())
                .column(Column::exact(24.0))
                .min_scrolled_height(260.0)
                .max_scroll_height(300.0)
                .header(20.0, |mut h| {
                    h.col(|_| {});
                    for c in &columns {
                        h.col(|ui| {
                            ui.strong(c);
                        });
                    }
                    h.col(|_| {});
                })
                .body(|body| {
                    body.rows(22.0, rows, |mut line| {
                        let i = line.index();
                        let r = &self.s.doc.mail_merge.rows[i];
                        line.col(|ui| {
                            let mut on = r.include;
                            if ui.checkbox(&mut on, "").changed() {
                                edits.push((i, None));
                            }
                        });
                        for c in 0..columns.len() {
                            line.col(|ui| {
                                let mut v = r.values.get(c).cloned().unwrap_or_default();
                                if ui.add(egui::TextEdit::singleline(&mut v).frame(egui::Frame::NONE).desired_width(f32::INFINITY)).changed() {
                                    edits.push((i, Some((c, v))));
                                }
                            });
                        }
                        line.col(|ui| {
                            if ui.small_button("\u{d7}").on_hover_text(tr("Delete this recipient")).clicked() {
                                gone = Some(i);
                            }
                        });
                    });
                });
        });
        for (i, e) in edits {
            self.s.change("Edit Recipients", |m| {
                let Some(r) = m.doc.mail_merge.rows.get_mut(i) else { return };
                match e {
                    None => r.include = !r.include,
                    Some((c, v)) => {
                        if r.values.len() <= c {
                            r.values.resize(c + 1, String::new());
                        }
                        r.values[c] = v;
                    }
                }
            });
        }
        if let Some(i) = gone {
            self.s.change("Delete Recipient", |m| {
                m.doc.mail_merge.rows.remove(i);
                m.doc.mail_merge.step(0);
            });
        }
        if rows == 0 {
            w::heading(ui, &t, "No recipients yet. Add them here or use a list from a file.");
        }
    }
}
