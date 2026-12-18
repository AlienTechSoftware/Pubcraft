//! Finding, replacing, spelling and synonyms.

use egui::{RichText, Ui};
use pubcraft_core::ops::Found;

use super::{Act, Dialog, Find, Spelling, done, field, form, row};
use crate::app::App;
use crate::lang::{tr, trf};

impl App {
    pub fn open_find(&mut self, replace: bool) {
        let picked = self.s.editing_story().map(|(t, e)| e.selected_text(&t.text).to_owned()).filter(|t| !t.contains('\n') && !t.is_empty());
        let old = self.dialogs.iter().position(|d| matches!(d, Dialog::Find(_))).map(|i| self.dialogs.remove(i));
        let mut f = match old {
            Some(Dialog::Find(f)) => f,
            _ => Box::default(),
        };
        f.replace = replace;
        if let Some(t) = picked {
            f.text = t;
        }
        self.dialogs.retain(|d| !matches!(d, Dialog::Spelling(_) | Dialog::Dictionary(_)));
        self.dialogs.push(Dialog::Find(f));
    }

    pub fn open_spelling(&mut self) {
        if !self.proof.can_check(&self.s.doc) {
            let tag = self.proof.language(&self.s.doc);
            let name = pubcraft_proofing::display_name(&tag);
            return self.fail(
                "Spelling",
                trf(
                    "No dictionary for {language} was found on this computer. Choose another language under Review, Language.",
                    &[("language", &name)],
                ),
            );
        }
        self.dialogs.retain(|d| !matches!(d, Dialog::Find(_) | Dialog::Spelling(_) | Dialog::Dictionary(_)));
        self.dialogs.push(Dialog::Spelling(Box::default()));
    }

    pub fn open_thesaurus(&mut self) {
        if let Some(id) = self.s.edit.as_ref().filter(|e| !e.ed.has_selection()).map(|e| (e.ed.caret, e.id)) {
            let text = self.s.editing_story().map(|(t, _)| t.text).unwrap_or_default();
            if let Some(e) = &mut self.s.edit {
                e.ed.select_word(&text, id.0);
            }
        }
        let word = self.s.editing_story().map(|(t, e)| e.selected_text(&t.text).trim().to_owned()).unwrap_or_default();
        self.dialogs.push(Dialog::Thesaurus { find: word.clone(), word });
    }

    pub(super) fn proof_dialog(&mut self, ui: &mut Ui, d: &mut Dialog) -> Act {
        match d {
            Dialog::Find(f) => self.find_fields(ui, f),
            Dialog::Spelling(s) => self.spelling_fields(ui, s),
            Dialog::Thesaurus { word, find } => {
                field(ui, find, "Word", 260.0);
                let mut chosen = None;
                let here = self.s.text_style().map(|s| s.0.lang).filter(|l| !l.is_empty());
                let lang = here.unwrap_or_else(|| self.proof.language(&self.s.doc));
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| match self.proof.synonyms(&lang, find.trim()) {
                    None => {
                        ui.label(tr("No thesaurus for this language was found on this computer."));
                    }
                    Some(all) if all.is_empty() => {
                        ui.label(tr(if find.trim().is_empty() { "Type a word to look up." } else { "Nothing was found for this word." }));
                    }
                    Some(all) => {
                        for m in all {
                            ui.label(RichText::new(&m.part).italics());
                            ui.horizontal_wrapped(|ui| {
                                ui.set_max_width(340.0);
                                for w in &m.words {
                                    if ui.button(w).clicked() {
                                        chosen = Some(w.clone());
                                    }
                                }
                            });
                        }
                    }
                });
                if let Some(w) = chosen {
                    if word.is_empty() || self.s.edit.is_none() {
                        *find = w;
                        return Act::Keep;
                    }
                    self.s.type_text(&w);
                    return Act::Close;
                }
                if done(ui, "Close") { Act::Close } else { Act::Keep }
            }
            _ => Act::Close,
        }
    }

    /// The next match after `f.at`, or after the caret.
    fn find_next(&mut self, f: &mut Find) {
        let all = self.s.doc.find_text(&f.text, &f.opts);
        let next = match &f.at {
            Some(at) => {
                let here = all.iter().position(|x| x.object == at.object && x.part == at.part && x.range.start >= at.range.end);
                // The rest of this text, then the texts after it.
                here.or_else(|| {
                    let order: Vec<_> = self.s.doc.texts().map(|t| (t.1, t.2)).collect();
                    let mine = order.iter().position(|o| *o == (at.object, at.part))?;
                    all.iter().position(|x| order.iter().position(|o| *o == (x.object, x.part)).is_some_and(|i| i > mine))
                })
            }
            None => None,
        };
        let from_the_start = next.is_none() && f.at.is_some();
        f.at = next.or((!all.is_empty()).then_some(0)).and_then(|i| all.get(i)).cloned();
        f.said = match &f.at {
            None => "Nothing was found.".into(),
            Some(_) if from_the_start => trf("{n} found; started again at the beginning.", &[("n", &all.len())]),
            Some(_) => trf("{n} found.", &[("n", &all.len())]),
        };
        if let Some(at) = &f.at {
            self.s.show_found(at);
            self.view.show_caret = true;
        }
    }

    fn find_fields(&mut self, ui: &mut Ui, f: &mut Find) -> Act {
        let before = (f.text.clone(), f.opts.clone());
        let mut go = false;
        form(ui, "find", |ui| {
            row(ui, "Find", |ui| {
                let r = field(ui, &mut f.text, "", 220.0);
                go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if go {
                    r.request_focus();
                }
            });
            if f.replace {
                row(ui, "Replace with", |ui| ui.add(egui::TextEdit::singleline(&mut f.with).desired_width(220.0)));
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut f.opts.match_case, tr("Match case"));
            ui.checkbox(&mut f.opts.whole_word, tr("Whole words"));
        });
        if before != (f.text.clone(), f.opts.clone()) {
            (f.at, f.said) = (None, String::new());
        }
        let can = !f.text.is_empty();
        ui.horizontal(|ui| {
            go |= ui.add_enabled(can, egui::Button::new(tr("Find Next"))).clicked();
            if f.replace {
                if ui.add_enabled(can && f.at.is_some(), egui::Button::new(tr("Replace"))).clicked()
                    && let Some(at) = f.at.clone()
                {
                    self.s.change("Replace", |m| m.doc.replace_found(&at, &f.with));
                    let end = at.range.start + f.with.len();
                    f.at = Some(Found { range: at.range.start..end, ..at });
                    go = true;
                }
                if ui.add_enabled(can, egui::Button::new(tr("Replace All"))).clicked() {
                    let n = self.s.change("Replace All", |m| m.doc.replace_all(&f.text, &f.with, &f.opts));
                    (f.at, f.said) = (None, trf("{n} replaced.", &[("n", &n)]));
                }
            } else if ui.button(tr("Replace...")).clicked() {
                f.replace = true;
            }
        });
        if go && can {
            self.find_next(f);
        }
        ui.label(&f.said);
        let escape = ui.ctx().text_edit_focused() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape { Act::Close } else { Act::Keep }
    }

    fn next_mistake(&mut self, s: &mut Spelling) {
        s.looked = true;
        s.at = None;
        let texts: Vec<_> = self.s.doc.texts().map(|(p, o, part, t)| (p, o, part, t.to_owned())).collect();
        for (page, object, part, text) in texts {
            // A linked story is checked once, in its first box.
            if self.s.doc.story_head(object) != object {
                continue;
            }
            let marked = self.s.doc.languages_in(object, part);
            let wrong = self.proof.wrong(&self.s.doc, &text, &marked);
            let Some((a, b)) = wrong.into_iter().find(|(a, _)| !s.skipped.contains(&(object, *a))) else { continue };
            let word = text[a..b].to_owned();
            s.lang = self.proof.language_at(&self.s.doc, &marked, a);
            s.suggestions = self.proof.proofer(&s.lang).suggest(&word, 8);
            s.to = s.suggestions.first().cloned().unwrap_or_default();
            s.word = word;
            let at = Found { page, object, part, range: a..b };
            self.s.show_found(&at);
            self.view.show_caret = true;
            s.at = Some(at);
            return;
        }
    }

    fn spelling_fields(&mut self, ui: &mut Ui, s: &mut Spelling) -> Act {
        if !s.looked {
            self.next_mistake(s);
        }
        let Some(at) = s.at.clone() else {
            ui.label(tr("The spelling check is complete."));
            return if ui.button(tr("Close")).clicked() { Act::Close } else { Act::Keep };
        };
        ui.horizontal(|ui| {
            ui.label(tr("Not in the dictionary:"));
            ui.label(RichText::new(&s.word).strong().color(egui::Color32::from_rgb(200, 50, 50)));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Change to"));
            ui.add(egui::TextEdit::singleline(&mut s.to).desired_width(200.0));
        });
        for w in s.suggestions.clone() {
            if ui.selectable_label(s.to == w, &w).clicked() {
                s.to = w;
            }
        }
        if s.suggestions.is_empty() {
            ui.label(tr("No suggestions."));
        }
        let mut next = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(!s.to.is_empty(), egui::Button::new(tr("Change"))).clicked() {
                self.s.change("Spelling", |m| m.doc.replace_found(&at, &s.to));
                // What was passed over further on has moved.
                let by = s.to.len() as isize - at.range.len() as isize;
                for (o, p) in &mut s.skipped {
                    if *o == at.object && *p > at.range.start {
                        *p = p.saturating_add_signed(by);
                    }
                }
                next = true;
            }
            if ui.add_enabled(!s.to.is_empty(), egui::Button::new(tr("Change All"))).clicked() {
                let opts = pubcraft_core::ops::FindOptions { match_case: true, whole_word: true };
                self.s.change("Spelling", |m| m.doc.replace_all(&s.word, &s.to, &opts));
                next = true;
            }
        });
        ui.horizontal(|ui| {
            if ui.button(tr("Ignore")).clicked() {
                s.skipped.push((at.object, at.range.start));
                next = true;
            }
            if ui.button(tr("Ignore All")).clicked() {
                self.proof.ignore(&s.lang, &s.word);
                next = true;
            }
            if ui.button(tr("Add to Dictionary")).clicked() {
                if let Err(e) = self.proof.learn(&s.lang, &s.word) {
                    self.fail("Spelling", trf("The word could not be added: {error}", &[("error", &e)]));
                }
                next = true;
            }
        });
        if next {
            self.next_mistake(s);
        }
        Act::Keep
    }
}
