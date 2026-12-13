//! Spelling and synonyms for the text on the page.

use std::collections::HashMap;
use std::path::PathBuf;

use pubcraft_core::model::Publication;
use pubcraft_proofing::{Catalog, Meaning, Personal, Proofer, Status, Thesaurus};

pub struct Proofing {
    catalog: Option<Catalog>,
    proofer: Option<(String, Proofer)>,
    /// Misspelled byte ranges by text.
    found: HashMap<String, Vec<(usize, usize)>>,
    thesaurus: Option<(String, Option<Thesaurus>)>,
    folder: PathBuf,
}

impl Default for Proofing {
    fn default() -> Self {
        let folder = craft_settings::paths::data_dir("pubcraft").unwrap_or_else(|| PathBuf::from(".")).join("dictionaries");
        Self { catalog: None, proofer: None, found: HashMap::new(), thesaurus: None, folder }
    }
}

impl Proofing {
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

    pub fn proofer(&mut self, doc: &Publication) -> &mut Proofer {
        let tag = self.language(doc);
        let current = self.proofer.take().filter(|(t, _)| *t == tag);
        let entry = current.unwrap_or_else(|| {
            self.found.clear();
            let personal = Personal::load(&self.folder.join("personal.txt"));
            (tag.clone(), Proofer::open(self.catalog(), &tag, personal).0)
        });
        &mut self.proofer.insert(entry).1
    }

    pub fn can_check(&mut self, doc: &Publication) -> bool {
        matches!(self.proofer(doc).status(), Status::Checking { .. })
    }

    /// Byte ranges of the words of `text` that are not in the dictionary. Field codes are passed
    /// over.
    pub fn wrong(&mut self, doc: &Publication, text: &str) -> Vec<(usize, usize)> {
        self.proofer(doc);
        if let Some(f) = self.found.get(text) {
            return f.clone();
        }
        let p = self.proofer.as_ref().map(|p| &p.1);
        let out = p.map(|p| check(p, text)).unwrap_or_default();
        if self.found.len() > 500 {
            self.found.clear();
        }
        self.found.insert(text.to_owned(), out.clone());
        out
    }

    pub fn ignore(&mut self, doc: &Publication, word: &str) {
        self.proofer(doc).ignore(word);
        self.found.clear();
    }

    pub fn learn(&mut self, doc: &Publication, word: &str) -> std::io::Result<()> {
        self.found.clear();
        self.proofer(doc).add(word)
    }

    /// What else could be said for `word`; `None` without a thesaurus for the language.
    pub fn synonyms(&mut self, doc: &Publication, word: &str) -> Option<Vec<Meaning>> {
        let tag = self.language(doc);
        if self.thesaurus.as_ref().is_none_or(|(t, _)| *t != tag) {
            let path = self.catalog().thesaurus(&tag).map(|(_, p)| p.to_path_buf());
            self.thesaurus = Some((tag, path.and_then(|p| Thesaurus::open(&p).ok())));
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
        let wrong = p.wrong(&doc, text);
        let words: Vec<&str> = wrong.iter().map(|(a, b)| &text[*a..*b]).collect();
        assert!(words.contains(&"recieve"), "{words:?}");
        assert!(!words.iter().any(|w| w.contains("Blok") || *w == "house"), "{words:?}");
        p.ignore(&doc, "recieve");
        assert!(!p.wrong(&doc, text).iter().any(|(a, b)| &text[*a..*b] == "recieve"));
    }
}
