//! The languages of the window. The English words in the code are what `i18n/*.tsv` translates;
//! one that is not there is shown in English.

use std::cell::Cell;
use std::fmt::Display;
use std::sync::LazyLock;

pub use craft_i18n::Lang;
use craft_i18n::{Embedded, I18n};

/// Code, name in the language itself and catalog. All of them read from left to right.
const LANGUAGES: [(&str, &str, &str); 5] = [
    ("de", "Deutsch", include_str!("../i18n/de.tsv")),
    ("es", "Espa\u{f1}ol", include_str!("../i18n/es.tsv")),
    ("fr", "Fran\u{e7}ais", include_str!("../i18n/fr.tsv")),
    ("pt-br", "Portugu\u{ea}s (Brasil)", include_str!("../i18n/pt-br.tsv")),
    ("zh", "\u{7b80}\u{4f53}\u{4e2d}\u{6587}", include_str!("../i18n/zh.tsv")),
];

static I18N: LazyLock<I18n> = LazyLock::new(|| {
    static ALL: LazyLock<Vec<(&str, &str, &str)>> = LazyLock::new(|| LANGUAGES.iter().map(|l| (l.0, "", l.2)).collect());
    let all: &'static Embedded = &ALL;
    I18n::new(all, &LANGUAGES.map(|l| l.0)).0
});

thread_local! {
    static NOW: Cell<Lang> = const { Cell::new(Lang::EN) };
}

/// Codes and names, English first.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    std::iter::once(("en", "English")).chain(LANGUAGES.iter().map(|l| (l.0, l.1)))
}

/// Shows the window in the language `code`; an empty one is the computer's.
pub fn set(code: &str) {
    let lang = match code {
        "" => I18N.system_lang(),
        "en" => Lang::EN,
        "pseudo" => Lang::PSEUDO,
        c => I18N.from_code(c).unwrap_or(Lang::EN),
    };
    NOW.set(lang);
}

/// The code of the language in use.
pub fn now() -> &'static str {
    I18N.code(NOW.get())
}

/// `work`, speaking the language of this thread on whichever thread runs it.
pub fn carry<R>(work: impl FnOnce() -> R) -> impl FnOnce() -> R {
    let lang = NOW.get();
    move || {
        NOW.set(lang);
        work()
    }
}

/// The words of the list of shortcuts.
pub fn shortcuts() -> craft_keymap::ui::I18nText<'static> {
    craft_keymap::ui::I18nText { i18n: &I18N, lang: NOW.get() }
}

/// `s` in the language of the window.
pub fn tr(s: &str) -> &str {
    if s.is_empty() { s } else { I18N.t(NOW.get(), s) }
}

/// The same for text with `{names}` in it, which stand for what `with` gives.
pub fn trf(s: &str, with: &[(&str, &dyn Display)]) -> String {
    let values: Vec<(&str, String)> = with.iter().map(|(n, v)| (*n, v.to_string())).collect();
    let values: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
    craft_i18n::fmt(tr(s), &values)
}

/// `one` or `other`, by the rules the language has for counting; `{n}` is the number.
pub fn trn(n: usize, one: &str, other: &str) -> String {
    I18N.trn_plain(NOW.get(), n as u64, one, other)
}

/// Language and text for every text asked for while the window spoke the language that marks them,
/// and that a catalog lacks.
#[cfg(test)]
pub fn missing() -> Vec<(&'static str, String)> {
    let asked = I18N.looked_up();
    let lacks = |l: &Lang, t: &str| I18N.get(*l, "", t).is_none();
    let langs = || LANGUAGES.iter().filter_map(|l| Some((l.0, I18N.from_code(l.0)?)));
    let plain = |t: &&String| !SAYINGS.iter().any(|s| filled(s, t).is_some());
    asked.iter().filter(plain).flat_map(|t| langs().filter(|(_, l)| lacks(l, t)).map(|(c, _)| (c, t.clone()))).collect()
}

/// What the core says with a name, a number or an error in it.
const SAYINGS: &[&str] = &[
    "Page {n} is empty",
    "{name} is in the scratch area",
    "{name} runs off the page",
    "{name} is fully transparent",
    "{n} characters do not fit. Enlarge the box, link it to another, or shrink the text.",
    "{name} has text in overflow",
    "{name} is empty",
    "{name} has no picture",
    "{name} cannot be read",
    "It prints at {n} dots per inch; {least} or more look sharp.",
    "{name} is low resolution",
    "{name} is not in proportion",
    "{name} has no alternative text",
    "The document could not be written: {error}",
    "The file could not be opened: {error}",
    "The file could not be read: {error}",
    "The Word document could not be read: {error}",
    "The RTF file could not be read: {error}",
    "The workbook could not be read: {error}",
    "This publication has pages 1 to {n}.",
];

/// A sentence of the core in the language of the window.
pub fn said(text: &str) -> String {
    let known = tr(text);
    if known != text || NOW.get() == Lang::EN {
        return known.to_owned();
    }
    SAYINGS.iter().find_map(|s| filled(s, text).map(|v| craft_i18n::fmt(tr(s), &v))).unwrap_or_else(|| text.to_owned())
}

/// What stands in `text` for each `{name}` of `template`.
fn filled<'a>(template: &'static str, text: &'a str) -> Option<Vec<(&'static str, &'a str)>> {
    let (start, mut rest) = template.split_once('{')?;
    let (mut text, mut found) = (text.strip_prefix(start)?, Vec::new());
    loop {
        let (name, after) = rest.split_once('}')?;
        let (plain, next) = after.split_once('{').map_or((after, None), |(a, b)| (a, Some(b)));
        let end = if next.is_none() { text.strip_suffix(plain)?.len() } else { text.find(plain)? };
        found.push((name, &text[..end]));
        text = &text[end + plain.len()..];
        match next {
            Some(n) => rest = n,
            None => return Some(found),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_can_be_read_and_has_the_same_texts() {
        assert_eq!(I18N.check_all(), Vec::<String>::new());
        let texts = |catalog: &'static str| -> Vec<&str> { catalog.lines().filter_map(|l| l.rsplit_once('\t')).map(|l| l.0).collect() };
        for (code, _, catalog) in &LANGUAGES[1..] {
            assert_eq!(texts(catalog), texts(LANGUAGES[0].2), "{code}");
        }
    }

    /// Chinese is drawn with a font of the computer, which a test cannot count on.
    #[test]
    fn the_interface_font_has_the_letters_of_every_other_language() {
        let ctx = egui::Context::default();
        crate::theme::add_symbols(&ctx);
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let font = egui::FontId::proportional(12.0);
        for (code, _, catalog) in LANGUAGES.iter().filter(|l| l.0 != "zh") {
            let missing: String = catalog.chars().filter(|c| !c.is_whitespace() && !ctx.fonts_mut(|f| f.has_glyph(&font, *c))).collect();
            assert_eq!(missing, "", "{code}");
        }
    }

    #[test]
    fn sentences_with_names_in_them_are_recognised() {
        let dots = "It prints at {n} dots per inch; {least} or more look sharp.";
        assert_eq!(filled(dots, "It prints at 72 dots per inch; 150 or more look sharp."), Some(vec![("n", "72"), ("least", "150")]));
        assert_eq!(filled("{name} is empty", "Title is empty"), Some(vec![("name", "Title")]));
        assert_eq!(filled("{name} is empty", "Title is full"), None);
    }
}
