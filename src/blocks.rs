//! Building blocks of the user's own: each is a small publication in a folder named after its kind.

use std::path::{Path, PathBuf};

use pubcraft_core::gallery::PartCategory;
use pubcraft_core::model::*;
use pubcraft_core::store;

use crate::app::App;
use crate::lang::trf;

/// Most blocks that are read from the folder.
const MAX_BLOCKS: usize = 500;

pub struct OwnBlock {
    pub name: String,
    pub category: PartCategory,
    pub objects: Vec<PubObject>,
    path: PathBuf,
}

/// The kinds one can keep blocks under.
pub const KINDS: [PartCategory; 7] = [
    PartCategory::Headings,
    PartCategory::Sidebars,
    PartCategory::Stories,
    PartCategory::PullQuotes,
    PartCategory::Borders,
    PartCategory::Advertisements,
    PartCategory::Business,
];

fn folder(c: PartCategory) -> String {
    c.label().replace('&', "and")
}

pub fn blocks_dir() -> Option<PathBuf> {
    craft_settings::paths::data_dir("pubcraft").map(|d| d.join("blocks"))
}

pub fn read_all(dir: &Path) -> Vec<OwnBlock> {
    let mut out = Vec::new();
    for category in KINDS {
        let files = std::fs::read_dir(dir.join(folder(category))).into_iter().flatten().flatten().map(|e| e.path());
        for path in files.filter(|p| p.extension().is_some_and(|e| e == "pubx")) {
            // One that cannot be read is only left out of the gallery.
            let Ok(doc) = store::open(&path) else { continue };
            let Some(page) = doc.pages.into_iter().next().filter(|p| !p.objects.is_empty()) else { continue };
            let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(OwnBlock { name, category, objects: page.objects, path });
            if out.len() >= MAX_BLOCKS {
                return out;
            }
        }
    }
    out.sort_by_key(|b| b.name.to_lowercase());
    out
}

pub fn keep(dir: &Path, doc: &Publication, ids: &[u64], name: &str, category: PartCategory) -> Result<(), String> {
    let dir = dir.join(folder(category));
    std::fs::create_dir_all(&dir).map_err(|e| trf("{file} could not be made: {error}", &[("file", &dir.display()), ("error", &e)]))?;
    let path = dir.join(format!("{}.pubx", pubcraft_core::export::file_stem(name)));
    crate::files::write(&path, &store::to_bytes(&doc.only(ids, name))?)
}

impl App {
    /// Keep the selection as a building block.
    pub fn keep_block(&mut self, name: &str, category: PartCategory) {
        // A window that only poses for a picture writes nothing.
        let Some(dir) = blocks_dir().filter(|_| !self.snapshot) else { return };
        let ids = self.s.doc.with_groups(&self.s.selection);
        match keep(&dir, &self.s.doc, &ids, name, category) {
            Ok(()) => {
                self.own_blocks = read_all(&dir);
                self.say(trf("\u{201c}{name}\u{201d} is now among the building blocks of the Insert tab", &[("name", &name)]));
            }
            Err(e) => self.fail("Building Block", e),
        }
    }

    pub fn remove_block(&mut self, i: usize) {
        if i >= self.own_blocks.len() {
            return;
        }
        let b = self.own_blocks.remove(i);
        if let Err(e) = std::fs::remove_file(&b.path) {
            self.fail("Building Block", trf("{file} could not be deleted: {error}", &[("file", &b.path.display()), ("error", &e)]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_block_comes_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Publication::from_template(TemplateKind::BlankLetter);
        let a = doc.insert(doc.new_shape("star5", [300.0, 400.0, 80.0, 60.0]));
        let b = doc.insert(doc.new_text_box([320.0, 480.0, 100.0, 20.0]));
        doc.insert(doc.new_shape("rect", [0.0, 0.0, 10.0, 10.0]));
        keep(dir.path(), &doc, &[a, b], "My star: a/b", PartCategory::Borders).unwrap();
        keep(dir.path(), &doc, &[a], "other", PartCategory::Headings).unwrap();
        std::fs::write(dir.path().join("Headings/broken.pubx"), "no").unwrap();
        let all = read_all(dir.path());
        assert_eq!(all.len(), 2, "{:?}", all.iter().map(|b| &b.name).collect::<Vec<_>>());
        let star = all.iter().find(|b| b.category == PartCategory::Borders).unwrap();
        assert_eq!(star.objects.len(), 2);
        assert_eq!(star.objects[0].rect_pt, [0.0, 0.0, 80.0, 60.0], "it begins in the corner");
        assert_eq!(star.objects[1].rect_pt, [20.0, 80.0, 100.0, 20.0]);
    }
}
