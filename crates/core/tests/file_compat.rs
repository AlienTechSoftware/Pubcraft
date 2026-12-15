//! Publications saved by earlier versions still open, and still look like something.
//!
//! The files in `fixtures/v0.1` were written by the code at commit 93086d2, the last one before
//! the core was split out. They are never regenerated: that they are old is the point.

use std::path::PathBuf;

use pubcraft_core::model::*;
use pubcraft_core::{export, ops, pdf, raster, render, store};

fn old_files() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v0.1");
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "pubx")).collect();
    all.sort();
    assert_eq!(all.len(), 4);
    all
}

/// Every string anywhere under a `text` or `cells` key.
fn words(v: &serde_json::Value, under: bool, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) if under && !s.trim().is_empty() => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|v| words(v, under, out)),
        serde_json::Value::Object(m) => m.iter().for_each(|(k, v)| words(v, k == "text" || k == "cells", out)),
        _ => {}
    }
}

#[test]
fn version_0_1_files_open_with_everything_in_them() {
    for path in old_files() {
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let doc = store::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let pages = raw["pages"].as_array().unwrap();
        assert_eq!(doc.pages.len(), pages.len(), "{}", path.display());
        for (new, old) in doc.pages.iter().zip(pages) {
            let old = old["objects"].as_array().unwrap();
            assert_eq!(new.objects.len(), old.len());
            for (n, o) in new.objects.iter().zip(old) {
                assert_eq!(n.name, o["name"].as_str().unwrap());
                let rect: Vec<f32> = o["rect_pt"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
                assert_eq!(n.rect_pt[..], rect[..], "{} in {}", n.name, path.display());
            }
        }
        let mut before = Vec::new();
        words(&raw["pages"], false, &mut before);
        let after: Vec<&str> = doc.texts().map(|t| t.3).collect();
        for text in before {
            assert!(after.contains(&text.as_str()), "{} lost {text:?}", path.display());
        }
    }
}

#[test]
fn version_0_1_files_draw_print_and_export() {
    for path in old_files() {
        let doc = store::open(&path).unwrap();
        let r = render::Renderer::new(&doc, render::RenderOptions::default());
        for p in 0..doc.pages.len() {
            let img = raster::to_image(&r.page(p), 36.0, Some([255; 4])).unwrap();
            let blank = path.ends_with("blank.pubx");
            assert_eq!(img.pixels().all(|p| p.0 == [255; 4]), blank, "page {p} of {}", path.display());
        }
        assert!(pdf::export_with(&doc, &pdf::PdfOptions::default()).unwrap().starts_with(b"%PDF"));
        assert!(export::html(&doc).unwrap().contains("<html"));
    }
}

#[test]
fn pictures_of_version_0_1_survive_being_saved_anew() {
    let mut doc = store::open(&old_files()[2]).unwrap();
    let picture = |d: &Publication| {
        d.pages.iter().flat_map(|p| &p.objects).find_map(|o| match &o.kind {
            PubObjectKind::Picture(p) => p.image_png.clone(),
            _ => None,
        })
    };
    let old = picture(&doc).expect("the newsletter has a picture");
    assert_eq!(image::load_from_memory(old.as_slice()).unwrap().to_rgb8().get_pixel(0, 0).0, [220, 30, 30]);
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("again.pubx");
    store::save(&mut doc, &at).unwrap();
    let again = store::open(&at).unwrap();
    assert_eq!(picture(&again), Some(old));
    assert!(std::fs::metadata(&at).unwrap().len() < std::fs::metadata(&old_files()[2]).unwrap().len());
}

/// The newsletter template of 0.1 linked its story to a table by mistake.
#[test]
fn links_to_nowhere_are_dropped_without_hiding_any_words() {
    let doc = store::open(&old_files()[2]).unwrap();
    for o in &doc.pages[0].objects {
        if let PubObjectKind::TextBox(t) = &o.kind {
            assert_eq!((t.linked_prev, t.linked_next), (None, None), "{}", o.name);
            assert!(!t.text.is_empty());
        }
    }
}

/// 0.1 showed the words of a linked box after those that flowed into it.
#[test]
fn words_of_a_linked_box_join_the_story() {
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&old_files()[2]).unwrap()).unwrap();
    let objects = raw["pages"][0]["objects"].as_array_mut().unwrap();
    objects.iter_mut().find(|o| o["id"] == 11).unwrap()["kind"]["TextBox"]["linked_next"] = 18.into();
    let text = |id: u64| {
        raw["pages"][0]["objects"].as_array().unwrap().iter().find(|o| o["id"] == id).unwrap()["kind"]["TextBox"]["text"].as_str().unwrap().to_owned()
    };
    let doc = store::from_bytes(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let new = |id: u64| ops::text_of(doc.find_object(id).unwrap()).unwrap();
    assert_eq!(new(11).text, format!("{}\n{}", text(11), text(18)));
    assert!(new(18).text.is_empty());
    assert_eq!((new(11).linked_next, new(18).linked_prev), (Some(18), Some(11)));
}

#[test]
fn saved_v0_1_calendar_publications_keep_their_labels_and_sunday_first_grid() {
    for path in [old_files()[1].clone(), old_files()[2].clone()] {
        let mut doc = store::open(&path).unwrap();
        // Changing the proofing language of an existing saved file must not rewrite saved calendars.
        doc.settings.language = "de-DE".into();
        let calendar = doc
            .pages
            .iter()
            .flat_map(|p| &p.objects)
            .find_map(|o| match &o.kind {
                PubObjectKind::BuildingBlock(b) if matches!(b.block_kind, BuildingBlockKind::MonthlyCalendar { .. }) => Some(b),
                _ => None,
            })
            .expect("v0.1 calendar block");
        assert_eq!(calendar.title, "DECEMBER 2026");
        assert_eq!(calendar.locale, None);
        let table = pubcraft_core::blocks::calendar_table(2026, 12, calendar);
        assert_eq!(table.cells[0], ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
        assert_eq!(table.cells[1], ["", "", "1", "2", "3", "4", "5"]);
    }
}

#[test]
fn opening_publication_with_macros_preserves_them_without_executing() {
    use std::collections::BTreeMap;

    let mut doc = Publication::from_template(TemplateKind::BlankLetter);
    let mut args = BTreeMap::new();
    args.insert("name".to_owned(), serde_json::json!("Added By Macro"));
    doc.macros.push(PublicationMacro {
        name: "add_page".to_owned(),
        description: "Should never auto-run on open".to_owned(),
        steps: vec![MacroStep { command: "page.add".to_owned(), args }],
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("macros.pubx");
    store::save(&mut doc, &path).unwrap();

    let reopened = store::open(&path).unwrap();
    assert!(!reopened.dirty);
    assert_eq!(reopened.pages.len(), 1);
    assert_eq!(reopened.macros, doc.macros);
}
