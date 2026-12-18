//! Selection lookup and translation. Opening a dialog only takes a local snapshot.

use std::ops::Range;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use egui::{ComboBox, Key, RichText, ScrollArea, TextEdit, Ui};
use pubcraft_core::dates::Locale;
use pubcraft_core::model::CharPatch;
use pubcraft_core::session::Session;

use super::{Act, Dialog, done, form, row};
use crate::app::App;
use crate::lang::tr;
use crate::language_services::{self as services, Entry, ServiceError};

type Reply<T> = Result<Option<T>, ServiceError>;

enum Request<T> {
    Idle,
    Waiting(Receiver<Reply<T>>),
    Complete(Reply<T>),
}

impl<T: Send + 'static> Request<T> {
    fn start(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Reply<T> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        match std::thread::Builder::new().name("language-service".into()).spawn(move || {
            let _ = tx.send(work());
            wake.request_repaint();
        }) {
            Ok(_) => *self = Self::Waiting(rx),
            Err(_) => *self = Self::Complete(Err(ServiceError::Unavailable)),
        }
    }

    fn poll(&mut self) {
        if let Self::Waiting(rx) = self {
            match rx.try_recv() {
                Ok(reply) => *self = Self::Complete(reply),
                Err(TryRecvError::Disconnected) => *self = Self::Complete(Err(ServiceError::Unavailable)),
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    fn waiting(&self) -> bool {
        matches!(self, Self::Waiting(_))
    }

    fn message(&self, missing: &'static str) -> Option<&'static str> {
        match self {
            Self::Waiting(_) => Some(tr("Waiting for the provider…")),
            Self::Complete(Ok(None)) => Some(tr(missing)),
            Self::Complete(Err(error)) => Some(tr(match error {
                ServiceError::Unavailable => "The provider could not be reached. Try again.",
                ServiceError::RateLimited => "The provider has reached its request limit. Try again later.",
                ServiceError::InvalidReply => "The provider returned an unreadable reply.",
            })),
            _ => None,
        }
    }
}

pub struct Dictionary {
    word: String,
    focus_query: bool,
    result: Request<Vec<Entry>>,
}

impl Dictionary {
    #[cfg(test)]
    pub(crate) fn complete_without_entry(&mut self) {
        self.result = Request::Complete(Ok(None));
    }

    fn new(word: String) -> Self {
        Self { word, focus_query: true, result: Request::Idle }
    }
}

pub struct Translation {
    original: String,
    revision: u64,
    object: u64,
    cell: Option<(usize, usize)>,
    range: Range<usize>,
    from: Locale,
    to: Locale,
    result: Request<String>,
}

impl Translation {
    #[cfg(test)]
    pub(crate) fn complete_with_preview(&mut self, text: &str) {
        self.result = Request::Complete(Ok(Some(text.to_owned())));
    }

    fn capture(session: &Session, from: Locale, to: Locale) -> Option<Self> {
        let edit = session.edit.as_ref()?;
        let (story, editor) = session.editing_story()?;
        let range = editor.selection();
        let original = story.text.get(range.clone())?;
        if original.trim().is_empty() {
            return None;
        }
        Some(Self {
            original: original.to_owned(),
            revision: session.revision,
            object: edit.id,
            cell: edit.cell,
            range,
            from,
            to,
            result: Request::Idle,
        })
    }

    fn still_selected(&self, session: &Session) -> bool {
        session.revision == self.revision
            && session.edit.as_ref().is_some_and(|edit| edit.id == self.object && edit.cell == self.cell && edit.ed.selection() == self.range)
    }

    fn apply(&self, session: &mut Session) -> bool {
        let Request::Complete(Ok(Some(result))) = &self.result else { return false };
        let result = result.trim();
        if !result.chars().any(|c| !c.is_control() && !c.is_whitespace()) || !self.still_selected(session) {
            return false;
        }
        let first = self.original.len() - self.original.trim_start().len();
        let last = self.original.trim_end().len();
        let replacement = format!("{}{result}{}", &self.original[..first], &self.original[last..]);
        session.insert_text_with_patch(
            "Translate Selection",
            &replacement,
            &CharPatch { lang: Some(self.to.tag().to_owned()), ..Default::default() },
            None,
        );
        true
    }
}

impl App {
    pub fn open_dictionary(&mut self) {
        let word = self.s.editing_story().map_or_else(String::new, |(story, editor)| {
            let selection = editor.selected_text(&story.text);
            let candidate = selection.trim().trim_matches(|c: char| !c.is_alphabetic());
            if english_word(candidate) { candidate.to_owned() } else { String::new() }
        });
        self.dialogs.retain(|d| !matches!(d, Dialog::Dictionary(_) | Dialog::Find(_) | Dialog::Spelling(_)));
        self.dialogs.push(Dialog::Dictionary(Box::new(Dictionary::new(word))));
    }

    pub fn open_translation(&mut self) {
        let locale = |tag: &str| Locale::from_language(tag).or_else(|| Locale::from_language(pubcraft_proofing::primary(tag)));
        let from = self
            .s
            .text_style()
            .and_then(|(style, _)| locale(&style.lang))
            .or_else(|| locale(&self.s.doc.settings.language))
            .unwrap_or_else(|| self.ui_locale());
        let preferred = self.ui_locale();
        let to = if preferred != from {
            preferred
        } else if from == Locale::English {
            Locale::Spanish
        } else {
            Locale::English
        };
        if let Some(translation) = Translation::capture(&self.s, from, to) {
            self.dialogs.push(Dialog::Translation(Box::new(translation)));
        }
    }

    pub(super) fn dictionary_dialog(&mut self, ui: &mut Ui, state: &mut Dictionary) -> Act {
        ui.hyperlink_to(tr("Free Dictionary API"), "https://dictionaryapi.dev/");
        ui.label(tr("Look Up sends the English word below to the provider."));
        let input = ui.add(TextEdit::singleline(&mut state.word).hint_text(tr("Word")).desired_width(290.0));
        if std::mem::take(&mut state.focus_query) {
            input.request_focus();
        }
        if input.changed() {
            state.result = Request::Idle;
        }
        let word = state.word.trim();
        let can = english_word(word) && !state.result.waiting();
        let press =
            ui.add_enabled(can, egui::Button::new(tr("Look Up"))).clicked() || (can && input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        if press && !self.snapshot {
            let word = word.to_owned();
            state.result.start(ui.ctx(), move || services::lookup(&word));
        }
        state.result.poll();
        dictionary_result(ui, &state.result);
        if done(ui, "Close") { Act::Close } else { Act::Keep }
    }

    pub(super) fn translation_dialog(&mut self, ui: &mut Ui, state: &mut Translation) -> Act {
        ui.set_max_width(420.0);
        ui.hyperlink_to(tr("MyMemory"), "https://mymemory.translated.net/terms-and-conditions");
        ui.label(tr("Get Translation sends the text below and both languages to MyMemory. The provider may keep the text."));
        let text = state.original.trim();
        let valid = text.len() <= services::TRANSLATION_LIMIT && !text.contains(['\r', '\n', '\u{2028}', '\u{2029}']);
        if valid {
            ScrollArea::vertical().id_salt("selection").max_height(110.0).show(ui, |ui| {
                ui.add(egui::Label::new(text).selectable(true).wrap());
            });
        }
        let mut changed = false;
        form(ui, "translation languages", |ui| {
            changed |= row(ui, "From language", |ui| language_choice(ui, "from", &mut state.from));
            changed |= row(ui, "To language", |ui| language_choice(ui, "to", &mut state.to));
        });
        if changed {
            state.result = Request::Idle;
        }
        if !valid {
            ui.label(tr("Select a single passage of up to 500 UTF-8 bytes."));
        } else if state.from == state.to {
            ui.label(tr("Choose two different languages."));
        }
        let can = valid && state.from != state.to && !state.result.waiting();
        if ui.add_enabled(can, egui::Button::new(tr("Get Translation"))).clicked() && !self.snapshot {
            let (text, from, to) = (text.to_owned(), state.from, state.to);
            state.result.start(ui.ctx(), move || services::translate(&text, from, to));
        }
        state.result.poll();
        if let Some(message) = state.result.message("No translation was returned.") {
            ui.label(message);
        }
        if let Request::Complete(Ok(Some(result))) = &mut state.result {
            let label = ui.label(tr("Translation preview"));
            ui.add(TextEdit::multiline(result).desired_rows(3).desired_width(f32::INFINITY)).labelled_by(label.id);
        }

        let selected = state.still_selected(&self.s);
        if !selected {
            ui.label(tr("The selection has changed. Close this dialog and select the text again."));
        }
        let can_apply = selected && matches!(&state.result, Request::Complete(Ok(Some(result))) if !result.trim().is_empty());
        let (apply, cancel) = ui
            .horizontal(|ui| {
                let apply = ui.add_enabled(can_apply, egui::Button::new(tr("Replace Selection"))).clicked();
                (apply, ui.button(tr("Cancel")).clicked())
            })
            .inner;
        if cancel || ui.input(|i| i.key_pressed(Key::Escape)) || (apply && state.apply(&mut self.s)) { Act::Close } else { Act::Keep }
    }
}

fn english_word(word: &str) -> bool {
    word.len() <= 80 && word.chars().any(char::is_alphabetic) && word.chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
}

fn language_choice(ui: &mut Ui, id: &str, value: &mut Locale) -> bool {
    let before = *value;
    let label = |locale: Locale| match locale {
        Locale::English => tr("English"),
        Locale::German => tr("German"),
        Locale::Spanish => tr("Spanish"),
        Locale::French => tr("French"),
        Locale::BrazilianPortuguese => tr("Portuguese (Brazil)"),
        Locale::SimplifiedChinese => tr("Simplified Chinese"),
    };
    ComboBox::from_id_salt(id).selected_text(label(*value)).show_ui(ui, |ui| {
        for locale in Locale::ALL {
            ui.selectable_value(value, locale, label(locale));
        }
    });
    *value != before
}

fn dictionary_result(ui: &mut Ui, result: &Request<Vec<Entry>>) {
    if let Some(message) = result.message("No dictionary entry was found.") {
        ui.label(message);
    }
    if let Request::Complete(Ok(Some(entries))) = result {
        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for entry in entries {
                ui.heading(&entry.word);
                if let Some(sound) = &entry.phonetic {
                    ui.label(sound);
                }
                for meaning in &entry.meanings {
                    ui.label(RichText::new(&meaning.part_of_speech).italics());
                    for definition in &meaning.definitions {
                        ui.add(egui::Label::new(&definition.definition).selectable(true).wrap());
                        if let Some(example) = &definition.example {
                            ui.label(RichText::new(example).italics());
                        }
                        ui.add_space(4.0);
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    for url in entry.source_urls.iter().filter(|u| u.starts_with("https://en.wiktionary.org/wiki/")) {
                        ui.hyperlink_to(tr("Wiktionary source"), url);
                    }
                    if let Some(license) = &entry.license {
                        if license.url.starts_with("https://creativecommons.org/licenses/") {
                            ui.hyperlink_to(&license.name, &license.url);
                        } else {
                            ui.label(&license.name);
                        }
                    }
                });
                ui.separator();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pubcraft_core::model::{Publication, TemplateKind};

    fn story() -> Session {
        let mut session = Session::new(Publication::from_template(TemplateKind::BlankLetter));
        let box_ = session.doc.new_text_box([36.0, 36.0, 180.0, 60.0]);
        let id = session.add_at("Add Text Box", box_);
        assert!(session.start_editing(id, None));
        session.type_text("A   good morning   B");
        let editor = &mut session.edit.as_mut().unwrap().ed;
        editor.place(1, false);
        editor.place("A   good morning   ".len(), true);
        session
    }

    #[test]
    fn translation_preview_replaces_only_the_selection_as_one_undo_step() {
        let mut s = story();
        let mut translation = Translation::capture(&s, Locale::English, Locale::French).unwrap();
        assert!(!translation.apply(&mut s));
        translation.result = Request::Complete(Ok(Some("bonjour".to_owned())));
        assert!(translation.apply(&mut s));
        let (story, _) = s.editing_story().unwrap();
        assert_eq!(story.text, "A   bonjour   B");
        assert_eq!(s.undo_label(), Some("Translate Selection"));
        assert!(s.undo());
        assert_eq!(s.editing_story().unwrap().0.text, "A   good morning   B");
    }

    #[test]
    fn translation_preview_cannot_replace_a_different_selection() {
        let mut s = story();
        let mut translation = Translation::capture(&s, Locale::English, Locale::French).unwrap();
        translation.result = Request::Complete(Ok(Some("bonjour".to_owned())));
        s.edit.as_mut().unwrap().ed.place(0, false);
        assert!(!translation.apply(&mut s));
        assert_eq!(s.editing_story().unwrap().0.text, "A   good morning   B");
    }

    #[test]
    fn dictionary_distinguishes_no_entry_from_a_provider_failure() {
        assert_eq!(Request::<Vec<Entry>>::Complete(Ok(None)).message("No dictionary entry was found."), Some("No dictionary entry was found."));
        assert_eq!(
            Request::<Vec<Entry>>::Complete(Err(ServiceError::Unavailable)).message("No dictionary entry was found."),
            Some("The provider could not be reached. Try again.")
        );
    }
}
