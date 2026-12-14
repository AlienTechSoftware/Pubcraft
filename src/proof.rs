//! Spelling and synonyms for the text on the page.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use pubcraft_core::model::Publication;
use pubcraft_proofing::{Catalog, Meaning, Personal, Proofer, Status, Thesaurus};

/// Stretches of a text in a language other than the publication's.
pub type Marked = Vec<(Range<usize>, String)>;

/// The tag of text that is in no language, such as part numbers: it is not checked.
pub const NO_LANGUAGE: &str = "zxx";

pub struct Proofing {
    catalog: Option<Catalog>,
    /// The checkers in use, by language.
    proofers: HashMap<String, Proofer>,
    /// Misspelled byte ranges by publication language, text and the languages marked in it.
    found: HashMap<(String, String, Marked), Vec<(usize, usize)>>,
    thesaurus: Option<(String, Option<Thesaurus>)>,
    folder: PathBuf,
}

impl Default for Proofing {
    fn default() -> Self {
        let folder = craft_settings::paths::data_dir("pubcraft").unwrap_or_else(|| PathBuf::from(".")).join("dictionaries");
        Self { catalog: None, proofers: HashMap::new(), found: HashMap::new(), thesaurus: None, folder }
    }
}

impl Proofing {
    #[cfg(test)]
    pub(crate) fn from_test_folder(folder: PathBuf) -> Self {
        Self { catalog: Some(Catalog::scan(std::slice::from_ref(&folder))), folder, ..Self::default() }
    }

    fn catalog(&mut self) -> &Catalog {
        self.catalog.get_or_insert_with(|| Catalog::of_computer(&self.folder))
    }

    pub fn languages(&mut self) -> Vec<String> {
        self.catalog().languages()
    }

    pub fn language(&mut self, doc: &Publication) -> String {
        if !doc.settings.language.is_empty() {
            return doc.settings.language.clone();
        }
        let system = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).ok();
        let system = system.and_then(|s| pubcraft_proofing::tag_from_name(s.split('.').next().unwrap_or_default()));
        self.catalog().automatic(system.as_deref()).unwrap_or_else(|| "en-US".to_owned())
    }

    /// The language at byte `at` of a text.
    pub fn language_at(&mut self, doc: &Publication, marked: &Marked, at: usize) -> String {
        marked.iter().find(|m| m.0.contains(&at)).map_or_else(|| self.language(doc), |m| m.1.clone())
    }

    pub fn proofer(&mut self, tag: &str) -> &mut Proofer {
        if !self.proofers.contains_key(tag) {
            let personal = Personal::load(&self.folder.join("personal.txt"));
            let p = Proofer::open(self.catalog(), tag, personal).0;
            self.proofers.insert(tag.to_owned(), p);
        }
        self.proofers.entry(tag.to_owned()).or_insert_with(|| Proofer::open(&Catalog::default(), tag, Personal::load(&self.folder.join("-"))).0)
    }

    pub fn can_check(&mut self, doc: &Publication) -> bool {
        let tag = self.language(doc);
        matches!(self.proofer(&tag).status(), Status::Checking { .. })
    }

    /// Byte ranges of the words of `text` that are not in the dictionary of their language. Field
    /// codes are passed over, and so is what there is no dictionary for.
    pub fn wrong(&mut self, doc: &Publication, text: &str, marked: &Marked) -> Vec<(usize, usize)> {
        let key = (self.language(doc), text.to_owned(), marked.clone());
        if let Some(f) = self.found.get(&key) {
            return f.clone();
        }
        let mut out = Vec::new();
        let mut at = 0;
        let parts = marked.iter().map(|(r, l)| (r.clone(), l.as_str())).chain([(text.len()..text.len(), "")]);
        for (r, lang) in parts {
            for (range, lang) in [(at..r.start, key.0.as_str()), (r.clone(), lang)] {
                let Some(part) = text.get(range.clone()).filter(|p| !p.trim().is_empty()) else { continue };
                // Its own checks have no word that reaches over from one language into the next.
                if lang != NO_LANGUAGE {
                    out.extend(check(self.proofer(lang), part).into_iter().map(|(a, b)| (range.start + a, range.start + b)));
                }
            }
            at = r.end;
        }
        if self.found.len() > 500 {
            self.found.clear();
        }
        self.found.insert(key, out.clone());
        out
    }

    pub fn ignore(&mut self, tag: &str, word: &str) {
        self.proofer(tag).ignore(word);
        self.found.clear();
    }

    pub fn learn(&mut self, tag: &str, word: &str) -> std::io::Result<()> {
        self.found.clear();
        let done = self.proofer(tag).add(word);
        // The others read the list again.
        self.proofers.retain(|t, _| t == tag);
        done
    }

    /// What else could be said for `word`; `None` without a thesaurus for the language.
    pub fn synonyms(&mut self, tag: &str, word: &str) -> Option<Vec<Meaning>> {
        if self.thesaurus.as_ref().is_none_or(|(t, _)| t != tag) {
            let path = self.catalog().thesaurus(tag).map(|(_, p)| p.to_path_buf());
            self.thesaurus = Some((tag.to_owned(), path.and_then(|p| Thesaurus::open(&p).ok())));
        }
        self.thesaurus.as_ref().and_then(|t| t.1.as_ref()).map(|t| t.lookup(word))
    }
}

fn check(p: &Proofer, text: &str) -> Vec<(usize, usize)> {
    let at: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
    // The parts between << and >> are codes.
    let chars: Vec<char> = text.chars().collect();
    let (mut prose, mut start, mut i) = (Vec::new(), 0, 0);
    while i + 1 < chars.len() {
        if chars[i..].starts_with(&['<', '<'])
            && let Some(n) = chars[i..].windows(2).position(|w| w == ['>', '>'])
        {
            prose.push((start, i));
            i += n + 2;
            start = i;
        } else {
            i += 1;
        }
    }
    prose.push((start, chars.len()));
    p.misspelled(text, &prose).0.into_iter().map(|(a, b)| (at[a], at[b])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_not_checked_and_offsets_are_bytes() {
        let mut p = Proofing { catalog: Some(Catalog::default()), ..Default::default() };
        let english = Catalog::of_computer(&std::env::temp_dir());
        p.catalog = Some(english);
        let mut doc = Publication::from_template(pubcraft_core::model::TemplateKind::BlankLetter);
        doc.settings.language = "en-US".into();
        if !p.can_check(&doc) {
            return;
        }
        let text = "Caf\u{e9} <<Adress Blok>> the hous\u{2019}s recieve house";
        let wrong = p.wrong(&doc, text, &Vec::new());
        let words: Vec<&str> = wrong.iter().map(|(a, b)| &text[*a..*b]).collect();
        assert!(words.contains(&"recieve"), "{words:?}");
        assert!(!words.iter().any(|w| w.contains("Blok") || *w == "house"), "{words:?}");
        // What is marked as no language is left alone, and other languages are not judged by this one.
        let at = text.find("hous").unwrap();
        let marked = vec![(at..text.len(), NO_LANGUAGE.to_owned())];
        assert!(p.wrong(&doc, text, &marked).iter().all(|w| w.1 <= at));
        assert!(p.wrong(&doc, text, &vec![(at..text.len(), "tlh".to_owned())]).iter().all(|w| w.1 <= at));
        p.ignore("en-US", "recieve");
        assert!(!p.wrong(&doc, text, &Vec::new()).iter().any(|(a, b)| &text[*a..*b] == "recieve"));
    }
}
