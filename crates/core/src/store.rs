//! Reading and writing `.pubx` files, and reading Publisher's `.pub` files.

use std::path::Path;

use crate::model::{PubObjectKind, Publication, TextBoxData};
pub use crate::publisher::{GroupedNotice, ImportCategory, ImportNotice, ImportReport};

/// Largest file opened.
const MAX_FILE: u64 = 2 << 30;

pub fn to_bytes(doc: &Publication) -> Result<Vec<u8>, String> {
    let mut doc = doc.clone();
    // Where it was saved and whether it was is not part of the document.
    (doc.file_path, doc.dirty) = (None, false);
    serde_json::to_vec(&doc).map_err(|e| format!("The publication could not be written: {e}"))
}

/// Whether `bytes` start as Publisher's files do (and those of other old Office programs).
fn is_publisher(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0])
}

pub fn from_bytes(bytes: &[u8]) -> Result<Publication, String> {
    from_bytes_with_report(bytes).map(|(doc, _)| doc)
}

/// Read a `.pubx` or `.pub` publication from `bytes`, returning any import notices alongside it.
pub fn from_bytes_with_report(bytes: &[u8]) -> Result<(Publication, ImportReport), String> {
    let (mut doc, report) = if is_publisher(bytes) {
        crate::publisher::read_with_report(bytes)?
    } else {
        let doc = serde_json::from_slice(bytes).map_err(|e| format!("This is not a Pubcraft publication, or it is damaged ({e})."))?;
        (doc, ImportReport::new())
    };
    repair(&mut doc);
    Ok((doc, report))
}

/// Put right what would make a damaged or hand-edited file misbehave.
fn repair(doc: &mut Publication) {
    if doc.pages.is_empty() {
        doc.pages = Publication::from_template(crate::model::TemplateKind::BlankLetter).pages;
    }
    if doc.masters.is_empty() {
        doc.masters = Publication::from_template(crate::model::TemplateKind::BlankLetter).masters;
    }
    doc.active_page = doc.active_page.min(doc.pages.len() - 1);
    doc.editing_master = false;
    let mut seen = std::collections::HashSet::new();
    let mut top = doc.next_id;
    let lists = || doc.pages.iter().map(|p| &p.objects).chain(doc.masters.iter().map(|m| &m.objects));
    for o in lists().flatten() {
        top = top.max(o.id.saturating_add(1)).max(o.group_id.unwrap_or(0).saturating_add(1));
    }
    top = doc.pages.iter().map(|p| p.id).chain(doc.masters.iter().map(|m| m.id)).fold(top, |t, id| t.max(id.saturating_add(1)));
    doc.next_id = top.clamp(1, u64::MAX / 2);
    for o in doc.pages.iter_mut().flat_map(|p| &mut p.objects).chain(doc.masters.iter_mut().flat_map(|m| &mut m.objects)) {
        if !seen.insert(o.id) {
            o.id = doc.next_id;
            doc.next_id += 1;
            seen.insert(o.id);
        }
        for v in &mut o.rect_pt {
            *v = if v.is_finite() { v.clamp(-100_000.0, 100_000.0) } else { 0.0 };
        }
        (o.rect_pt[2], o.rect_pt[3]) = (o.rect_pt[2].max(0.0), o.rect_pt[3].max(0.0));
        if !o.rotation_deg.is_finite() {
            o.rotation_deg = 0.0;
        }
        o.opacity = if o.opacity.is_finite() { o.opacity.clamp(0.0, 1.0) } else { 1.0 };
        if let crate::model::PubObjectKind::Table(t) = &mut o.kind {
            t.square();
        }
    }
    mend_links(doc);
    doc.mail_merge.square();
}

/// Make the two ends of every link between text boxes agree, and keep each chain's words in its
/// first box.
///
/// The newsletter of version 0.1 said its story goes on in a table, and another box that it came
/// from that story; neither was ever so, and that box has words of its own. And in version 0.1 a
/// linked box could have words of its own, shown after what flowed into it.
fn mend_links(doc: &mut Publication) {
    let ids: Vec<u64> = doc.pages.iter().map(|p| &p.objects).chain(doc.masters.iter().map(|m| &m.objects)).flatten().map(|o| o.id).collect();
    let links = |doc: &Publication, id: u64| match doc.find_object(id).map(|o| &o.kind) {
        Some(PubObjectKind::TextBox(t)) => Some((t.linked_prev, t.linked_next, t.text.trim().is_empty())),
        _ => None,
    };
    let set = |doc: &mut Publication, id: u64, f: &dyn Fn(&mut TextBoxData)| {
        if let Some(PubObjectKind::TextBox(t)) = doc.find_object_mut(id).map(|o| &mut o.kind) {
            f(t);
        }
    };
    for &id in &ids {
        let Some((prev, next, empty)) = links(doc, id) else { continue };
        if let Some(n) = next
            && !links(doc, n).is_some_and(|l| n != id && (l.0 == Some(id) || (l.0.is_none() && l.2)))
        {
            set(doc, id, &|t| t.linked_next = None);
        } else if let Some(n) = next {
            set(doc, n, &|t| t.linked_prev = Some(id));
        }
        if let Some(p) = prev
            && !links(doc, p).is_some_and(|l| p != id && (l.1 == Some(id) || (l.1.is_none() && empty)))
        {
            set(doc, id, &|t| t.linked_prev = None);
        } else if let Some(p) = prev {
            set(doc, p, &|t| t.linked_next = Some(id));
        }
    }
    for &id in &ids {
        let head = doc.story_head(id);
        let Some((Some(_), _, false)) = links(doc, id).filter(|_| head != id) else { continue };
        let mut own = String::new();
        if let Some(PubObjectKind::TextBox(t)) = doc.find_object_mut(id).map(|o| &mut o.kind) {
            own = std::mem::take(&mut t.text);
        }
        set(doc, head, &|t| {
            t.text.push('\n');
            t.text.push_str(&own);
        });
    }
}

pub fn open(path: &Path) -> Result<Publication, String> {
    open_with_report(path).map(|(doc, _)| doc)
}

/// Open a `.pubx` or `.pub` publication from `path`, returning any import notices alongside it.
pub fn open_with_report(path: &Path) -> Result<(Publication, ImportReport), String> {
    let size = std::fs::metadata(path).map_err(|e| format!("The file could not be opened: {e}"))?.len();
    if size > MAX_FILE {
        return Err("The file is too large.".to_owned());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("The file could not be read: {e}"))?;
    let (mut doc, report) = from_bytes_with_report(&bytes)?;
    // Publisher's files are only read, so one becomes a new publication that has no file yet.
    // Saving it must never write over the original.
    let (file, name) = if is_publisher(&bytes) { (None, path.file_stem()) } else { (Some(path.display().to_string()), path.file_name()) };
    doc.file_path = file;
    if let Some(n) = name {
        doc.title = n.to_string_lossy().into_owned();
    }
    doc.dirty = false;
    Ok((doc, report))
}

/// Write `doc` to `path` so that a crash midway leaves the old file whole.
pub fn save(doc: &mut Publication, path: &Path) -> Result<(), String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pub")) {
        return Err("Publisher's own .pub files cannot be written. Save it as a .pubx file instead.".to_owned());
    }
    if let Some(n) = path.file_name() {
        doc.title = n.to_string_lossy().into_owned();
    }
    let bytes = to_bytes(doc)?;
    craft_atomic::atomic_write(path, &bytes).map_err(|e| format!("The file could not be saved: {e}"))?;
    doc.file_path = Some(path.display().to_string());
    doc.dirty = false;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TemplateKind;

    #[test]
    fn saving_and_opening_brings_everything_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("news.pubx");
        for k in TemplateKind::ALL {
            let mut d = Publication::from_template(k);
            save(&mut d, &path).unwrap();
            assert!(!d.dirty);
            let back = open(&path).unwrap();
            assert_eq!(serde_json::to_value(&d).unwrap(), serde_json::to_value(&back).unwrap());
        }
    }

    #[test]
    fn unreadable_files_say_why() {
        assert!(from_bytes(b"{}").unwrap_err().contains("not a Pubcraft publication"));
        assert!(from_bytes(&[0xD0, 0xCF, 0x11, 0xE0, 0, 0]).unwrap_err().contains("Publisher"));
        assert!(open(Path::new("/nowhere/at/all.pubx")).is_err());
    }

    #[test]
    fn damaged_files_are_put_right() {
        let mut d = Publication::from_template(TemplateKind::Newsletter);
        let copy = d.pages[0].objects[0].clone();
        d.pages[0].objects.push(copy);
        d.pages[0].objects[1].rect_pt[2] = -5.0;
        d.active_page = 99;
        d.next_id = 1;
        let d = from_bytes(&to_bytes(&d).unwrap()).unwrap();
        let ids: Vec<u64> = d.pages.iter().flat_map(|p| &p.objects).map(|o| o.id).collect();
        assert_eq!(ids.len(), ids.iter().collect::<std::collections::HashSet<_>>().len());
        assert!(ids.iter().all(|i| *i < d.next_id) && d.active_page < d.pages.len());
        assert_eq!(d.pages[0].objects[1].rect_pt[2], 0.0);
        d.pages.iter().enumerate().for_each(|(i, _)| {
            crate::render::Renderer::new(&d, Default::default()).page(i);
        });
    }
}
