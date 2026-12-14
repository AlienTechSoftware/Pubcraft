//! Objects that stand in text and move with it.

use std::ops::Range;

use super::{text_for_typing, text_of};
use crate::model::*;
use crate::session::Session;

/// What [`OBJECT`] is in bytes.
const LEN: usize = OBJECT.len_utf8();

/// Put `o` in a text before byte `at`.
pub fn put_in_text(t: &mut TextBoxData, at: usize, place: InlinePlace, mut o: PubObject) {
    (o.rect_pt[0], o.rect_pt[1], o.group_id) = (0.0, 0.0, None);
    t.replace(at..at, &OBJECT.to_string());
    t.rich.clear_format(at..at + LEN);
    t.rich.format(at..at + LEN, &CharPatch { object: Some(Inline::new(place, o)), ..CharPatch::default() });
}

/// The object in `t` whose letter is in `range`, when there is just one.
pub fn object_in(t: &TextBoxData, range: &Range<usize>) -> Option<(usize, Inline)> {
    let mut found = t.text.get(range.clone())?.match_indices(OBJECT).map(|m| range.start + m.0);
    let at = found.next()?;
    found.next().is_none().then(|| Some((at, t.rich.patch_at(at).object?)))?
}

impl Session {
    /// The text box an object moves into: the topmost one under its middle, or else the nearest.
    fn home_for(&self, o: &PubObject) -> Option<u64> {
        let middle = [o.rect_pt[0] + o.rect_pt[2] / 2.0, o.rect_pt[1] + o.rect_pt[3] / 2.0];
        let far = |b: &PubObject| {
            let [x, y, w, h] = b.rect_pt;
            let out = |v: f32, lo: f32, size: f32| (lo - v).max(v - lo - size).max(0.0);
            out(middle[0], x, w).hypot(out(middle[1], y, h))
        };
        let boxes = self.doc.objects().iter().rev().filter(|b| b.id != o.id && !b.locked && matches!(b.kind, PubObjectKind::TextBox(_)));
        boxes.map(|b| (far(b), b.id)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }

    /// Whether [`Session::move_into_text`] has something to do.
    pub fn can_move_into_text(&self) -> bool {
        self.edit.is_none()
            && self.selection.len() == 1
            && self.selected().is_some_and(|o| {
                let linked = text_of(o).is_some_and(|t| t.linked_prev.or(t.linked_next).is_some());
                !o.locked && !linked && self.home_for(o).is_some()
            })
    }

    /// Put the selected object into the text it lies on, at the letter nearest to its upper left
    /// corner.
    pub fn move_into_text(&mut self, place: InlinePlace) -> Result<(), String> {
        let o = self.selected().cloned().filter(|_| self.can_move_into_text()).ok_or("Select one object, and have a text box on the page.")?;
        let home = self.home_for(&o).ok_or("There is no text box on this page.")?;
        self.stop_editing();
        // Where it would be if it did not push the text aside itself.
        let mut without = Session::new(self.doc.clone());
        without.doc.delete_objects(&[o.id]);
        let at = without.view_of(home, None, Some(home)).map_or(0, |v| v.hit([o.rect_pt[0], o.rect_pt[1]]));
        self.put_object(o.id, home, at, place)
    }

    /// Put object `id` into the story of `home` before byte `at`.
    pub fn put_object(&mut self, id: u64, home: u64, at: usize, place: InlinePlace) -> Result<(), String> {
        let o = self.doc.find_object(id).cloned().ok_or("there is no such object")?;
        let head = self.doc.story_head(home);
        if id == home || id == head {
            return Err("An object cannot stand in its own text.".to_owned());
        }
        let text = self.doc.find_object(head).and_then(text_of).map(|t| t.text.clone());
        let text = text.or_else(|| matches!(self.doc.find_object(head)?.kind, PubObjectKind::Shape(_)).then(String::new));
        let text = text.ok_or("that object holds no text")?;
        let at = (0..=at.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
        self.change("Move into Text", |m| {
            m.doc.delete_objects(&[id]);
            if let Some(t) = m.doc.find_object_mut(head).and_then(text_for_typing) {
                put_in_text(t, at, place, o);
            }
            m.doc.settle(head);
        });
        self.select(vec![home]);
        Ok(())
    }

    /// The object in the text at the caret: the only one selected, or the one just before or
    /// after the caret.
    pub fn object_in_text(&self) -> Option<(usize, Inline)> {
        let (t, ed) = self.editing_story()?;
        let r = ed.selection();
        if !r.is_empty() {
            return object_in(&t, &r);
        }
        let before = r.start.checked_sub(LEN).and_then(|from| object_in(&t, &(from..r.start)));
        before.or_else(|| object_in(&t, &(r.start..r.start + LEN)))
    }

    /// Change the object at the caret.
    pub fn change_object_in_text(&mut self, label: &str, f: impl FnOnce(&mut InlineObject)) {
        let Some((at, o)) = self.object_in_text() else { return };
        let mut new = InlineObject::clone(&o);
        f(&mut new);
        self.change(label, |m| {
            m.with_text(|t, ed| {
                let patch = CharPatch { object: Some(Inline::new(new.place, new.object)), ..CharPatch::default() };
                t.rich.format(at..at + LEN, &patch);
                ed.place(at, false);
                ed.place(at + LEN, true);
            });
        });
    }

    /// Put the object at the caret back on the page, where it is seen now.
    pub fn move_out_of_text(&mut self) -> Option<u64> {
        let (at, o) = self.object_in_text()?;
        let view = self.text_view();
        let spot = view.as_ref().and_then(|v| {
            let (p, _) = v.chain.layout.frame_lines(v.frame).flat_map(|l| &l.objects).find(|x| x.1 == o)?;
            let q = v.to_page * kurbo::Point::new(f64::from(p[0]), f64::from(p[1]));
            Some([q.x as f32, q.y as f32])
        });
        let home = self.edit.as_ref().map(|e| e.id)?;
        let [x, y] = spot.or_else(|| self.doc.find_object(home).map(|h| [h.rect_pt[0], h.rect_pt[1]])).unwrap_or_default();
        let mut free = o.object.clone();
        (free.rect_pt[0], free.rect_pt[1]) = (x, y);
        let ids = self.change("Move out of Text", |m| {
            m.with_text(|t, ed| {
                t.replace(at..at + LEN, "");
                ed.place(at, false);
            });
            m.doc.paste(&[free], [0.0, 0.0])
        });
        self.stop_editing();
        self.select(ids.clone());
        ids.first().copied()
    }
}

/// `text` without the letters objects stand for.
pub fn words_only(text: &str) -> String {
    text.replace(OBJECT, "")
}

#[cfg(test)]
mod tests {
    use super::super::text_of_mut;
    use super::*;

    fn session() -> (Session, u64, u64) {
        let mut doc = Publication::from_template(TemplateKind::BlankLetter);
        let mut b = doc.new_text_box([100.0, 100.0, 300.0, 200.0]);
        text_of_mut(&mut b).unwrap().text = "Some words on the first line of all".into();
        let shape = doc.new_shape("ellipse", [180.0, 104.0, 40.0, 30.0]);
        let ids = doc.paste(&[b, shape], [0.0, 0.0]);
        (Session::new(doc), ids[0], ids[1])
    }

    #[test]
    fn an_object_moves_into_the_text_under_it_and_out_again() {
        let (mut s, home, shape) = session();
        let before = s.doc.clone();
        s.select(vec![shape]);
        assert!(s.can_move_into_text());
        s.move_into_text(InlinePlace::Line).unwrap();
        assert!(s.doc.find_object(shape).is_none(), "no longer an object of the page");
        let t = text_of(s.doc.find_object(home).unwrap()).unwrap().clone();
        let at = t.text.find(OBJECT).unwrap();
        assert!(at > 5 && at < t.text.len() - 5, "near where it lay: {at}");

        // It is copied, typed around and undone like a letter.
        assert!(s.start_editing(home, None));
        let ed = &mut s.edit.as_mut().unwrap().ed;
        ed.place(at, false);
        ed.place(at + LEN, true);
        s.change_object_in_text("Place", |o| o.place = InlinePlace::Right);
        assert_eq!(s.object_in_text().unwrap().1.place, InlinePlace::Right);
        assert!(!s.copy().unwrap().contains(OBJECT), "other programs get no stray sign");
        s.paste(None, false, None);
        s.paste(None, false, None);
        let t = text_of(s.doc.find_object(home).unwrap()).unwrap();
        assert_eq!(t.text.matches(OBJECT).count(), 2);

        let id = s.move_out_of_text().unwrap();
        let o = s.doc.find_object(id).unwrap();
        assert_eq!([o.rect_pt[2], o.rect_pt[3]], [40.0, 30.0]);
        assert!(o.rect_pt[0] > 100.0 && o.rect_pt[1] >= 100.0, "{:?}", o.rect_pt);
        while s.undo() {}
        assert_eq!(s.doc.pages, before.pages);
    }

    #[test]
    fn a_box_does_not_go_into_itself() {
        let (mut s, home, shape) = session();
        assert!(s.put_object(home, home, 0, InlinePlace::Line).is_err());
        s.doc.delete_objects(&[shape]);
        s.select(vec![home]);
        assert!(!s.can_move_into_text() && s.move_into_text(InlinePlace::Line).is_err());
    }

    #[test]
    fn saved_files_keep_objects_in_text() {
        let (mut s, home, shape) = session();
        s.put_object(shape, home, 5, InlinePlace::Left).unwrap();
        let bytes = crate::store::to_bytes(&s.doc).unwrap();
        let back = crate::store::from_bytes(&bytes).unwrap();
        assert_eq!(back.pages, s.doc.pages);
    }
}
