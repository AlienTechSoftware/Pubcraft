//! One open publication as it is worked on: what is selected, the text being edited, undo and the
//! clipboard. The window translates input into these calls and draws the result.

use std::ops::Range;
use std::path::Path;

use crate::editor::{Editor, Move};
use crate::hit;
use crate::layout::{CharStyle, ParaStyle};
use crate::model::*;
use crate::ops::{AlignOp, AlignTo, CaseOp, Found, Order, TextPart, text_for_typing, text_of, text_of_mut};
use crate::render::{RenderOptions, Renderer, TextView, table_cell};

const MAX_UNDO: usize = 200;

/// The text with the caret in it.
#[derive(Clone, Debug, PartialEq)]
pub struct TextEdit {
    pub id: u64,
    /// The table cell, for a table.
    pub cell: Option<(usize, usize)>,
    pub ed: Editor,
}

/// What Pubcraft itself copied; other programs see plain text.
#[derive(Clone, Debug)]
pub enum Clip {
    Objects(Vec<PubObject>),
    Text(String, Vec<TextSpan>),
}

struct Step {
    label: String,
    doc: Publication,
    selection: Vec<u64>,
    edit: Option<TextEdit>,
}

pub struct Session {
    pub doc: Publication,
    pub selection: Vec<u64>,
    pub edit: Option<TextEdit>,
    /// Selected cells of the selected table: first row, first column, last row, last column.
    pub cells: Option<[usize; 4]>,
    /// Goes up with every change, so what is drawn can be kept until then.
    pub revision: u64,
    clip: Option<(Clip, String)>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Typing joins the last step while this key stays the same.
    run: Option<&'static str>,
    open_step: bool,
    /// Which press of the pointer is going on, 0 for none. The same change made again during one
    /// press, as when dragging a slider, is one step.
    pub press: u64,
    pressed: (u64, String),
}

impl Session {
    pub fn new(doc: Publication) -> Self {
        Self {
            doc,
            selection: Vec::new(),
            edit: None,
            cells: None,
            revision: 0,
            clip: None,
            undo: Vec::new(),
            redo: Vec::new(),
            run: None,
            open_step: false,
            press: 0,
            pressed: (0, String::new()),
        }
    }

    /// Open another publication in its place; the clipboard stays.
    pub fn replace(&mut self, doc: Publication) {
        let clip = self.clip.take();
        let revision = self.revision + 1;
        *self = Self { clip, revision, ..Self::new(doc) };
    }

    // -----------------------------------------------------------------------------------------
    // Undo
    // -----------------------------------------------------------------------------------------

    /// Note that the publication changed.
    pub fn touch(&mut self) {
        self.doc.reconnect();
        self.revision += 1;
        self.doc.dirty = true;
    }

    fn snapshot(&self, label: &str) -> Step {
        Step { label: label.to_owned(), doc: self.doc.clone(), selection: self.selection.clone(), edit: self.edit.clone() }
    }

    fn push(&mut self, s: Step) {
        self.undo.push(s);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Start a step that several changes make up, such as a drag. [`Session::finish`] ends it.
    pub fn begin(&mut self, label: &str) {
        self.finish();
        let s = self.snapshot(label);
        self.push(s);
        self.open_step = true;
        self.run = None;
    }

    pub fn finish(&mut self) {
        if std::mem::take(&mut self.open_step) {
            self.drop_if_same();
        }
    }

    /// Leave a started step and everything it did.
    pub fn abort(&mut self) {
        if std::mem::take(&mut self.open_step)
            && let Some(s) = self.undo.pop()
        {
            (self.doc, self.selection, self.edit) = (s.doc, s.selection, s.edit);
            self.revision += 1;
        }
    }

    fn drop_if_same(&mut self) {
        let same = self.undo.last().is_some_and(|s| {
            let mut now = s.doc.clone();
            (now.dirty, now.active_page, now.next_id) = (self.doc.dirty, self.doc.active_page, self.doc.next_id);
            now == self.doc
        });
        if same && let Some(s) = self.undo.pop() {
            self.doc.dirty = s.doc.dirty;
        }
    }

    /// One change that can be undone.
    pub fn change<R>(&mut self, label: &str, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.open_step {
            let r = f(self);
            self.touch();
            return r;
        }
        self.run = None;
        if self.press != 0 && self.pressed.0 == self.press && self.pressed.1 == label && !self.undo.is_empty() {
            let r = f(self);
            self.touch();
            self.tidy();
            return r;
        }
        let s = self.snapshot(label);
        self.push(s);
        let before = self.undo.len();
        let r = f(self);
        self.touch();
        self.drop_if_same();
        self.pressed = if self.undo.len() == before { (self.press, label.to_owned()) } else { (0, String::new()) };
        self.tidy();
        r
    }

    /// Like [`Session::change`], joined to the last one while `key` stays the same.
    fn keep_changing<R>(&mut self, label: &str, key: &'static str, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.run == Some(key) && !self.undo.is_empty() {
            let r = f(self);
            self.touch();
            return r;
        }
        let r = self.change(label, f);
        self.run = Some(key);
        r
    }

    /// Make the next typing a step of its own.
    pub fn end_run(&mut self) {
        self.run = None;
    }

    /// Replace the recipient list in one undo step, returning its size and any missing picture files.
    pub fn load_recipients(&mut self, path: &Path) -> Result<(usize, Vec<String>), String> {
        let records = crate::import::read_recipient_list(path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        self.change("Use List", |m| {
            let n = m.doc.mail_merge.load(records, name)?;
            m.doc.mail_merge.folder = path.parent().map(Path::to_path_buf);
            Ok((n, m.doc.gather_merge_pictures().1))
        })
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }

    fn swap(&mut self, s: Step) -> Step {
        let mut now = self.snapshot(&s.label);
        std::mem::swap(&mut now.doc, &mut self.doc);
        // Where it is saved is not part of what is undone.
        let path = now.doc.file_path.clone();
        (self.doc, self.selection, self.edit, self.cells) = (s.doc, s.selection, s.edit, None);
        self.doc.file_path = path;
        self.run = None;
        self.touch();
        self.tidy();
        now
    }

    pub fn undo(&mut self) -> bool {
        self.finish();
        self.pressed.0 = 0;
        let Some(s) = self.undo.pop() else { return false };
        let now = self.swap(s);
        self.redo.push(now);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.finish();
        self.pressed.0 = 0;
        let Some(s) = self.redo.pop() else { return false };
        let now = self.swap(s);
        self.undo.push(now);
        true
    }

    /// Forget selections of things that are gone.
    fn tidy(&mut self) {
        let there: Vec<u64> = self.doc.objects().iter().map(|o| o.id).collect();
        self.selection.retain(|id| there.contains(id));
        if self.edit.as_ref().is_some_and(|e| !there.contains(&e.id)) {
            self.edit = None;
        }
        let table = self.selected().map(|o| match &o.kind {
            PubObjectKind::Table(t) => (t.rows, t.cols),
            _ => (0, 0),
        });
        let (rows, cols) = table.unwrap_or_default();
        self.cells = self.cells.filter(|c| c[2] < rows && c[3] < cols);
        let mut edit = self.edit.take();
        if let Some(e) = &mut edit {
            if e.cell.is_some_and(|(r, c)| r >= rows || c >= cols) {
                return;
            }
            if let Some(t) = self.story_text(e) {
                e.ed.clamp(&t);
            }
        }
        self.edit = edit;
    }

    // -----------------------------------------------------------------------------------------
    // Selection
    // -----------------------------------------------------------------------------------------

    /// The one selected object.
    pub fn selected(&self) -> Option<&PubObject> {
        match self.selection[..] {
            [id] => self.doc.objects().iter().find(|o| o.id == id),
            _ => None,
        }
    }

    pub fn selected_objects(&self) -> impl Iterator<Item = &PubObject> {
        self.doc.objects().iter().filter(|o| self.selection.contains(&o.id))
    }

    pub fn select(&mut self, ids: Vec<u64>) {
        self.stop_editing();
        (self.selection, self.cells) = (ids, None);
    }

    /// A click on an object: its group comes along, `add` keeps the rest.
    pub fn click(&mut self, id: u64, add: bool) {
        let ids = self.doc.with_groups(&[id]);
        if !add {
            self.select(ids);
        } else if ids.iter().all(|i| self.selection.contains(i)) {
            self.stop_editing();
            self.selection.retain(|i| !ids.contains(i));
        } else {
            self.stop_editing();
            let new: Vec<u64> = ids.into_iter().filter(|i| !self.selection.contains(i)).collect();
            self.selection.extend(new);
        }
        self.cells = None;
    }

    pub fn select_all(&mut self) {
        if let Some(e) = &self.edit
            && let Some(text) = self.story_text(e)
        {
            self.edit.iter_mut().for_each(|e| e.ed.select_all(&text));
            return;
        }
        let ids = self.doc.objects().iter().filter(|o| o.visible).map(|o| o.id).collect();
        self.select(ids);
    }

    /// The next object in drawing order, as Tab picks it.
    pub fn select_next(&mut self, back: bool) {
        let ids: Vec<u64> = self.doc.objects().iter().filter(|o| o.visible).map(|o| o.id).collect();
        let at = self.selection.last().and_then(|s| ids.iter().position(|i| i == s));
        let n = ids.len();
        let next = match at {
            _ if n == 0 => return,
            None if back => n - 1,
            None => 0,
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
        };
        self.select(vec![ids[next]]);
    }

    pub fn go_to_page(&mut self, index: usize) {
        if index < self.doc.pages.len() && index != self.doc.active_page {
            self.select(Vec::new());
            self.doc.active_page = index;
        }
    }

    /// Show an object wherever it is, and select it.
    pub fn reveal(&mut self, id: u64) -> bool {
        if let Some(i) = self.doc.pages.iter().position(|p| p.objects.iter().any(|o| o.id == id)) {
            self.doc.editing_master = false;
            self.doc.active_page = i;
        } else if let Some(m) = self.doc.masters.iter().find(|m| m.objects.iter().any(|o| o.id == id)).map(|m| m.id) {
            let Some(i) = self.doc.pages.iter().position(|p| p.master_id == Some(m)) else { return false };
            self.doc.active_page = i;
            self.doc.editing_master = true;
        } else {
            return false;
        }
        self.select(vec![id]);
        true
    }

    /// Go to text that was found and select it.
    pub fn show_found(&mut self, f: &Found) {
        if !self.reveal(f.object) {
            return;
        }
        let cell = match f.part {
            TextPart::Body => None,
            TextPart::Cell(r, c) => Some((r, c)),
            _ => return,
        };
        if self.doc.find_object(f.object).is_some_and(|o| text_of(o).is_some() || cell.is_some()) {
            // The boxes of a chain show the text of its first one.
            self.edit_cell(f.object, cell);
            if let Some(e) = &mut self.edit {
                e.ed.place(f.range.start, false);
                e.ed.place(f.range.end, true);
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Text
    // -----------------------------------------------------------------------------------------

    /// Put the caret in an object's text, at the end or where `p` on the page is.
    pub fn start_editing(&mut self, id: u64, p: Option<[f32; 2]>) -> bool {
        let Some(o) = self.doc.objects().iter().find(|o| o.id == id) else { return false };
        let cell = match &o.kind {
            PubObjectKind::Table(t) => {
                let at = p.map_or([0.0; 2], |p| hit::to_local(o, p));
                let size = [o.rect_pt[2], o.rect_pt[3]];
                Some(hit::cell_at(t, size, at.map(|v| v.max(0.0))).unwrap_or((0, 0)))
            }
            PubObjectKind::TextBox(_) | PubObjectKind::Shape(_) => None,
            _ => return false,
        };
        self.edit_cell(id, cell);
        match p {
            Some(p) => self.place_caret(p, false),
            None => {
                let n = self.edit.as_ref().and_then(|e| self.story_text(e)).map_or(0, |t| t.len());
                self.edit.iter_mut().for_each(|e| e.ed.place(n, false));
            }
        }
        true
    }

    fn edit_cell(&mut self, id: u64, cell: Option<(usize, usize)>) {
        self.finish();
        self.stop_editing();
        (self.selection, self.cells) = (vec![id], None);
        if let Some(PubObjectKind::Shape(_)) = self.doc.find_object(id).map(|o| &o.kind)
            && let Some(o) = self.doc.find_object_mut(id)
        {
            let color = match &o.kind {
                PubObjectKind::Shape(s) if s.style.text.is_none() => Some(readable_on(s.fill)),
                _ => None,
            };
            if let (Some(c), Some(t)) = (color, text_for_typing(o)) {
                t.color = c;
            }
        }
        self.edit = Some(TextEdit { id, cell, ed: Editor::default() });
        self.run = None;
        // The codes show instead of the values while the text is edited.
        self.revision += 1;
    }

    pub fn stop_editing(&mut self) {
        let Some(e) = self.edit.take() else { return };
        self.run = None;
        self.revision += 1;
        if e.cell.is_some() {
            return;
        }
        let head = self.doc.story_head(e.id);
        self.doc.settle(head);
        // A shape whose text was left empty has none.
        if let Some(PubObjectKind::Shape(s)) = self.doc.find_object_mut(e.id).map(|o| &mut o.kind)
            && s.style.text.as_ref().is_some_and(|t| t.text.is_empty())
        {
            s.style.text = None;
        }
    }

    fn story_text(&self, e: &TextEdit) -> Option<String> {
        self.story(e).map(|t| t.text)
    }

    /// The text being edited as a text box of its own: the whole story, or a cell.
    fn story(&self, e: &TextEdit) -> Option<TextBoxData> {
        let o = self.doc.find_object(self.doc.story_head(e.id))?;
        match (&o.kind, e.cell) {
            (PubObjectKind::Table(t), Some((r, c))) => table_cell(t, r, c),
            _ => text_of(o).cloned(),
        }
    }

    pub fn editing_story(&self) -> Option<(TextBoxData, &Editor)> {
        let e = self.edit.as_ref()?;
        Some((self.story(e)?, &e.ed))
    }

    pub(crate) fn with_text<R>(&mut self, f: impl FnOnce(&mut TextBoxData, &mut Editor) -> R) -> Option<R> {
        let mut e = self.edit.take()?;
        let head = self.doc.story_head(e.id);
        let out = match (self.doc.find_object_mut(head).map(|o| &mut o.kind), e.cell) {
            (Some(PubObjectKind::Table(t)), Some((r, c))) => table_cell(t, r, c).map(|mut tb| {
                let out = f(&mut tb, &mut e.ed);
                t.set_cell(r, c, tb);
                out
            }),
            (Some(PubObjectKind::TextBox(t)), None) => Some(f(t, &mut e.ed)),
            (Some(PubObjectKind::Shape(s)), None) => s.style.text.as_deref_mut().map(|t| f(t, &mut e.ed)),
            _ => None,
        };
        self.edit = Some(e);
        out
    }

    /// The text being edited as it is laid out.
    pub fn text_view(&self) -> Option<TextView> {
        let e = self.edit.as_ref()?;
        self.view_of(e.id, e.cell, Some(e.id))
    }

    pub fn view_of(&self, id: u64, cell: Option<(usize, usize)>, raw: Option<u64>) -> Option<TextView> {
        let list = self.doc.objects();
        let i = list.iter().position(|o| o.id == id)?;
        let r = Renderer::new(&self.doc, RenderOptions { record: self.doc.preview_record(), raw, on_screen: true, ..Default::default() });
        r.text_view(&list[i], self.doc.active_page, &list[i + 1..], cell)
    }

    /// Put the caret at a point of the page.
    pub fn place_caret(&mut self, p: [f32; 2], extend: bool) {
        self.run = None;
        let Some(v) = self.text_view() else { return };
        let at = v.hit(p);
        if let Some(e) = &mut self.edit {
            e.ed.place(at, extend);
        }
    }

    pub fn select_word_at(&mut self, p: [f32; 2]) {
        self.select_with(p, Editor::select_word);
    }

    pub fn select_para_at(&mut self, p: [f32; 2]) {
        self.select_with(p, Editor::select_para);
    }

    fn select_with(&mut self, p: [f32; 2], f: impl FnOnce(&mut Editor, &str, usize)) {
        let Some(v) = self.text_view() else { return };
        let at = v.hit(p);
        if let Some(e) = &mut self.edit {
            f(&mut e.ed, &v.chain.text, at);
        }
    }

    pub fn move_caret(&mut self, to: Move, extend: bool) {
        self.run = None;
        let Some(v) = self.text_view() else { return };
        let Some(e) = &mut self.edit else { return };
        e.ed.go(&v.chain.text, &v.chain.layout, to, extend);
        self.follow_caret();
    }

    /// The caret may have run into the next linked box.
    fn follow_caret(&mut self) {
        let Some(v) = self.text_view() else { return };
        let Some(e) = &mut self.edit else { return };
        let Some((line, _)) = v.chain.layout.caret(e.ed.caret) else { return };
        let Some(id) = v.chain.boxes.get(v.chain.layout.lines[line].frame).copied() else { return };
        if id != e.id && self.doc.objects().iter().any(|o| o.id == id) {
            e.id = id;
            self.selection = vec![id];
        }
    }

    pub fn type_text(&mut self, s: &str) {
        self.keep_changing("Typing", "type", |m| {
            m.with_text(|t, ed| ed.insert(t, s));
        });
        self.follow_caret();
    }

    pub fn enter(&mut self) {
        self.keep_changing("Typing", "type", |m| {
            m.with_text(|t, ed| ed.enter(t));
        });
        self.follow_caret();
    }

    /// Backspace and Delete.
    pub fn erase(&mut self, forward: bool, word: bool) {
        if self.edit.is_some() {
            self.keep_changing("Typing", "erase", |m| {
                m.with_text(|t, ed| ed.delete(t, forward, word));
            });
            self.follow_caret();
        } else if let (Some([r0, c0, r1, c1]), Some(id)) = (self.cells, self.selection.first().copied()) {
            self.change("Clear Cells", |m| {
                if let Some(PubObjectKind::Table(t)) = m.doc.find_object_mut(id).map(|o| &mut o.kind) {
                    for r in r0..=r1 {
                        (c0..=c1).for_each(|c| t.clear_cell(r, c));
                    }
                }
            });
        } else if !self.selection.is_empty() {
            let ids = self.selection.clone();
            self.change("Delete", |m| m.doc.delete_objects(&ids));
        }
    }

    /// Tab: a list level, the next cell, or a tab.
    pub fn tab(&mut self, back: bool) {
        let Some(e) = &self.edit else { return self.select_next(back) };
        let (id, Some((r, c))) = (e.id, e.cell) else {
            self.change("Indent", |m| {
                m.with_text(|t, ed| ed.tab(t, back));
            });
            return;
        };
        let Some(PubObjectKind::Table(t)) = self.doc.find_object(id).map(|o| &o.kind) else { return };
        let (rows, cols) = (t.rows, t.cols);
        let covered = |r: usize, c: usize| t.layout.merges.iter().any(|m| m.contains(r, c) && (m.row, m.col) != (r, c));
        let mut at = r * cols + c;
        let next = loop {
            if back && at == 0 {
                return;
            }
            at = if back { at - 1 } else { at + 1 };
            if at >= rows * cols || !covered(at / cols, at % cols) {
                break at;
            }
        };
        if next >= rows * cols {
            // Tab in the last cell makes a new row.
            self.change("Insert Row", |m| {
                if let Some(PubObjectKind::Table(t)) = m.doc.find_object_mut(id).map(|o| &mut o.kind) {
                    t.insert_row(rows);
                }
            });
        }
        self.edit_cell(id, Some((next / cols, next % cols)));
        self.select_all();
    }

    pub fn change_case(&mut self, op: CaseOp) {
        self.change("Change Case", |m| {
            if m.edit.as_ref().is_some_and(|e| e.ed.has_selection()) {
                m.with_text(|t, ed| {
                    let s = ed.selection();
                    let end = t.change_case(s.clone(), op);
                    (ed.anchor, ed.caret) = (s.start, end);
                });
            } else {
                m.each(|o| {
                    if let Some(t) = text_of_mut(o) {
                        let n = t.text.len();
                        t.change_case(0..n, op);
                    }
                });
            }
        });
    }

    /// Formatting for the selected letters, what is typed next, the cells, or whole objects.
    pub fn format(&mut self, label: &str, p: &CharPatch) {
        let typing_only = self.edit.as_ref().is_some_and(|e| !e.ed.has_selection());
        if typing_only {
            self.run = None;
            self.with_text(|t, ed| ed.format(t, p));
            return;
        }
        self.change(label, |m| {
            if m.edit.is_some() {
                m.with_text(|t, ed| ed.format(t, p));
            } else {
                m.each_cell(|t, r, c| t.style_cell(r, c, |s| s.format_all(p)));
                m.each_outside_cells(|o| match &mut o.kind {
                    PubObjectKind::WordArt(w) => format_word_art(w, p),
                    PubObjectKind::Table(_) => {}
                    _ => {
                        if let Some(t) = text_of_mut(o) {
                            t.format_all(p);
                        }
                    }
                });
            }
        });
    }

    pub fn format_paras(&mut self, label: &str, p: &ParaPatch) {
        self.change(label, |m| {
            if m.edit.is_some() {
                m.with_text(|t, ed| ed.format_paras(t, p));
            } else {
                m.each_cell(|t, r, c| t.style_cell(r, c, |s| s.format_all_paras(p)));
                m.each_outside_cells(|o| {
                    if let Some(t) = text_of_mut(o) {
                        t.format_all_paras(p);
                    }
                });
            }
        });
    }

    pub fn clear_formatting(&mut self) {
        self.change("Clear Formatting", |m| {
            if m.edit.is_some() {
                m.with_text(|t, ed| {
                    let s = ed.selection();
                    let range = if s.is_empty() { 0..t.text.len() } else { s };
                    for i in t.paragraphs_in(range.clone()) {
                        if let Some(p) = t.rich.paras.get_mut(i) {
                            *p = ParaPatch::default();
                        }
                    }
                    t.rich.clear_format(range);
                    ed.pending = None;
                });
            } else {
                m.each_cell(|t, r, c| {
                    t.style_cell(r, c, |s| {
                        (s.text, s.para, s.align) = (CharPatch::default(), ParaPatch::default(), None);
                        (s.spans, s.paras) = (Vec::new(), Vec::new());
                    })
                });
                m.each_outside_cells(|o| {
                    if let Some(t) = text_of_mut(o) {
                        t.clear_all();
                    }
                });
            }
        });
    }

    /// Give the paragraphs (and their letters) a named look.
    pub fn apply_style(&mut self, s: &NamedStyle) {
        self.change(&format!("Style: {}", s.name), |m| {
            if m.edit.is_some() {
                m.with_text(|t, ed| {
                    ed.format_paras(t, &s.para);
                    let range = t.paragraphs_in(ed.selection());
                    t.rich.format(bytes_of_paragraphs(&t.text, range), &s.chars);
                    if t.text.is_empty() {
                        t.rich.base = t.rich.base.merged(&s.chars);
                    }
                });
            } else {
                m.each_cell(|t, r, c| {
                    t.style_cell(r, c, |x| {
                        x.format_all(&s.chars);
                        x.format_all_paras(&s.para);
                    });
                });
                m.each_outside_cells(|o| {
                    if let Some(t) = text_of_mut(o) {
                        t.format_all(&s.chars);
                        t.format_all_paras(&s.para);
                    }
                });
            }
        });
    }

    /// The look the Home tab shows: at the caret, of the cell, or of the first selected text.
    pub fn text_style(&self) -> Option<(CharStyle, ParaStyle)> {
        if let Some((t, ed)) = self.editing_story() {
            let para = t.paragraphs_in(ed.selection()).start;
            let s = crate::layout::Story::of_box(&t);
            return Some((ed.style(&t), s.para_style(para)));
        }
        self.selected_objects().find_map(|o| match &o.kind {
            PubObjectKind::Table(t) => {
                let [r, c, ..] = self.cells.unwrap_or([0; 4]);
                table_cell(t, r, c).map(|t| t.first_style())
            }
            PubObjectKind::WordArt(w) => {
                let c = CharStyle {
                    font: w.style.font.clone().unwrap_or_default(),
                    size: w.font_size,
                    bold: w.style.bold,
                    italic: w.style.italic,
                    color: w.fill,
                    ..Default::default()
                };
                Some((c, ParaStyle::default()))
            }
            _ => text_of(o).map(TextBoxData::first_style),
        })
    }

    // -----------------------------------------------------------------------------------------
    // Objects
    // -----------------------------------------------------------------------------------------

    /// Every selected object that is not locked.
    pub fn each(&mut self, mut f: impl FnMut(&mut PubObject)) {
        let ids = self.selection.clone();
        if let Some(list) = self.doc.objects_mut() {
            list.iter_mut().filter(|o| ids.contains(&o.id) && !o.locked).for_each(&mut f);
        }
        for id in ids {
            self.doc.settle(id);
        }
    }

    /// The cells commands act on: the one being edited, the selected ones, or all of the table.
    pub fn cell_range(&self) -> Option<(u64, [usize; 4])> {
        let o = self.selected()?;
        let PubObjectKind::Table(t) = &o.kind else { return None };
        let all = [0, 0, t.rows.saturating_sub(1), t.cols.saturating_sub(1)];
        let one = self.edit.as_ref().and_then(|e| e.cell).map(|(r, c)| [r, c, r, c]);
        Some((o.id, one.or(self.cells).unwrap_or(all)))
    }

    fn each_cell(&mut self, mut f: impl FnMut(&mut TableData, usize, usize)) {
        let Some((id, [r0, c0, r1, c1])) = self.cell_range() else { return };
        let Some(o) = self.doc.find_object_mut(id).filter(|o| !o.locked) else { return };
        if let PubObjectKind::Table(t) = &mut o.kind {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    f(t, r, c);
                }
            }
        }
    }

    fn each_outside_cells(&mut self, f: impl FnMut(&mut PubObject)) {
        if self.cell_range().is_none() {
            self.each(f);
        }
    }

    pub fn style_cells(&mut self, label: &str, f: impl Fn(&mut CellStyle)) {
        self.change(label, |m| m.each_cell(|t, r, c| t.style_cell(r, c, &f)));
    }

    pub fn change_table(&mut self, label: &str, f: impl FnOnce(&mut TableData, [usize; 4])) {
        let Some((id, range)) = self.cell_range() else { return };
        self.change(label, |m| {
            let Some(o) = m.doc.find_object_mut(id).filter(|o| !o.locked) else { return };
            let [w, h] = [o.rect_pt[2], o.rect_pt[3]];
            if let PubObjectKind::Table(t) = &mut o.kind {
                let (rows, cols) = (t.rows.max(1) as f32, t.cols.max(1) as f32);
                f(t, range);
                // New rows and columns are as large as the others, not squeezed in.
                o.rect_pt[2] = w * t.cols as f32 / cols;
                o.rect_pt[3] = h * t.rows as f32 / rows;
            }
        });
    }

    /// Change the selected objects.
    pub fn update(&mut self, label: &str, f: impl FnMut(&mut PubObject)) {
        self.change(label, |m| m.each(f));
    }

    /// Add objects in the middle of `view` and select them.
    pub fn add(&mut self, label: &str, objects: Vec<PubObject>, view: Option<[f32; 4]>) -> Vec<u64> {
        let ids = self.change(label, |m| {
            m.stop_editing();
            m.doc.insert_centered(objects, view)
        });
        self.selection.clone_from(&ids);
        ids
    }

    /// Add one object where it is.
    pub fn add_at(&mut self, label: &str, o: PubObject) -> u64 {
        let id = self.change(label, |m| {
            m.stop_editing();
            m.doc.insert(o)
        });
        self.selection = vec![id];
        id
    }

    /// Type into the story: a field code, a symbol or the date. With no text being edited it gets
    /// a text box of its own.
    pub fn insert_text(&mut self, label: &str, s: &str, view: Option<[f32; 4]>) {
        self.insert_text_with_patch(label, s, &CharPatch::default(), view);
    }

    /// Insert text and format the inserted range in the same undo step.
    pub fn insert_text_with_patch(&mut self, label: &str, s: &str, patch: &CharPatch, view: Option<[f32; 4]>) {
        if self.edit.is_some() {
            self.change(label, |m| {
                m.with_text(|t, ed| {
                    ed.clamp(&t.text);
                    let start = ed.selection().start;
                    ed.insert(t, s);
                    if !patch.is_empty() {
                        t.rich.format(start..ed.caret, patch);
                    }
                });
            });
            self.follow_caret();
            return;
        }
        let mut o = self.doc.new_text_box([0.0, 0.0, 200.0, 36.0]);
        if let Some(t) = text_of_mut(&mut o) {
            s.clone_into(&mut t.text);
            t.rich.base = t.rich.base.merged(patch);
        }
        self.add(label, vec![o], view);
    }

    pub fn nudge(&mut self, dx: f32, dy: f32) {
        let ids = self.selection.clone();
        self.keep_changing("Move", "nudge", |m| m.doc.move_by(&ids, dx, dy));
    }

    /// The selected object's picture behind the whole page, or repeated there at its own size.
    pub fn picture_to_background(&mut self, tile: bool) -> bool {
        let Some(PubObjectKind::Picture(p)) = self.selected().map(|o| &o.kind) else { return false };
        let Some(image) = p.image_png.as_ref().and_then(|b| crate::picture::baked(b, &p.edit)) else { return false };
        let fill = if tile { FillStyle::picture(image, true) } else { FillStyle::cover(image) };
        self.change("Background", |m| m.doc.set_background(PageBackground::default(), Some(fill)));
        true
    }

    pub fn duplicate(&mut self) {
        let ids = self.selection.clone();
        self.stop_editing();
        self.selection = self.change("Duplicate", |m| m.doc.duplicate(&ids));
    }

    pub fn group(&mut self) {
        let ids = self.selection.clone();
        self.change("Group", |m| m.doc.group(&ids));
    }

    /// Ungroup a group, or take a building block apart.
    pub fn ungroup(&mut self) {
        let ids = self.selection.clone();
        let parts = self.change("Ungroup", |m| {
            let mut out = Vec::new();
            for id in &ids {
                out.extend(m.doc.convert_block(*id).unwrap_or_default());
            }
            if out.is_empty() {
                out = m.doc.ungroup(&ids);
            }
            out
        });
        if !parts.is_empty() {
            self.selection = parts;
        }
    }

    pub fn reorder(&mut self, order: Order) {
        let ids = self.selection.clone();
        self.change("Reorder", |m| m.doc.reorder(&ids, order));
    }

    pub fn align(&mut self, op: AlignOp, to: AlignTo) {
        let ids = self.selection.clone();
        let to = if to == AlignTo::Selection && ids.len() < 2 { AlignTo::Margins } else { to };
        self.change("Align", |m| m.doc.align(&ids, op, to));
    }

    pub fn rotate(&mut self, degrees: f32) {
        let ids = self.selection.clone();
        self.change("Rotate", |m| m.doc.rotate(&ids, degrees));
    }

    pub fn flip(&mut self, horizontal: bool) {
        let ids = self.selection.clone();
        self.change("Flip", |m| m.doc.flip(&ids, horizontal));
    }

    // -----------------------------------------------------------------------------------------
    // Clipboard
    // -----------------------------------------------------------------------------------------

    pub fn can_copy(&self) -> bool {
        match &self.edit {
            Some(e) => e.ed.has_selection(),
            None => !self.selection.is_empty(),
        }
    }

    pub fn can_paste(&self) -> bool {
        self.clip.is_some()
    }

    /// Copy the selection; returns the plain text for the computer's clipboard.
    pub fn copy(&mut self) -> Option<String> {
        let (clip, text) = if let Some((t, ed)) = self.editing_story() {
            if !ed.has_selection() {
                return None;
            }
            let (text, spans) = ed.copy(&t);
            let words = crate::ops::words_only(&text);
            // Something has to be there for the paste key to send anything at all.
            let words = if words.is_empty() { "Object".to_owned() } else { words };
            (Clip::Text(text, spans), words)
        } else if let (Some([r0, c0, r1, c1]), Some(PubObjectKind::Table(t))) = (self.cells, self.selected().map(|o| &o.kind)) {
            let rows = t.cells.iter().take(r1 + 1).skip(r0);
            let text = rows.map(|row| row[c0..(c1 + 1).min(row.len())].join("\t")).collect::<Vec<_>>().join("\n");
            (Clip::Text(text.clone(), Vec::new()), text)
        } else {
            let objects: Vec<PubObject> = self.selected_objects().cloned().collect();
            if objects.is_empty() {
                return None;
            }
            let words: Vec<&str> = objects.iter().filter_map(text_of).map(|t| t.text.as_str()).filter(|t| !t.is_empty()).collect();
            // Something has to be there for the paste key to send anything at all.
            let text = if words.is_empty() { objects.iter().map(|o| o.name.as_str()).collect::<Vec<_>>().join("\n") } else { words.join("\n\n") };
            (Clip::Objects(objects), text)
        };
        self.clip = Some((clip, text.clone()));
        Some(text)
    }

    pub fn cut(&mut self) -> Option<String> {
        let text = self.copy()?;
        self.run = None;
        self.erase(true, false);
        self.run = None;
        Some(text)
    }

    /// Paste what the computer's clipboard holds; what Pubcraft put there comes back whole.
    /// `plain` leaves formatting out.
    pub fn paste(&mut self, system: Option<&str>, plain: bool, view: Option<[f32; 4]>) {
        let same = |a: &str, b: &str| a.lines().eq(b.lines());
        let own = self.clip.as_ref().filter(|(_, t)| system.is_none_or(|s| same(s, t))).cloned();
        match own {
            Some((Clip::Objects(objects), _)) if !plain => {
                self.stop_editing();
                // Pasted where it came from, it would hide the original.
                let here = objects.iter().any(|o| self.doc.objects().iter().any(|x| x.rect_pt == o.rect_pt && x.name == o.name));
                let by = if here { [12.0, 12.0] } else { [0.0, 0.0] };
                self.selection = self.change("Paste", |m| m.doc.paste(&objects, by));
            }
            Some((Clip::Text(text, spans), _)) if !plain && self.edit.as_ref().is_some_and(|e| e.cell.is_none() || !text.contains('\t')) => {
                self.change("Paste", |m| {
                    m.with_text(|t, ed| ed.paste_rich(t, &text, &spans));
                });
                self.follow_caret();
            }
            own => {
                let text = system.map(str::to_owned).or(own.map(|o| o.1)).unwrap_or_default();
                let text = text.replace("\r\n", "\n").replace('\r', "\n");
                if !text.is_empty() {
                    self.paste_text(&text, view);
                }
            }
        }
    }

    fn paste_text(&mut self, text: &str, view: Option<[f32; 4]>) {
        let start = match (&self.edit, self.cells) {
            (Some(e), _) => e.cell,
            (None, Some([r, c, ..])) => Some((r, c)),
            _ => None,
        };
        let many = text.contains('\t') || text.trim_end().contains('\n');
        if let (Some((r, c)), Some(id), true) = (start, self.selection.first().copied(), many || self.edit.is_none()) {
            self.change("Paste", |m| {
                if let Some(PubObjectKind::Table(t)) = m.doc.find_object_mut(id).map(|o| &mut o.kind) {
                    t.paste_cells(r, c, text);
                }
            });
        } else if self.edit.is_some() {
            self.change("Paste", |m| {
                m.with_text(|t, ed| ed.insert(t, text));
            });
            self.follow_caret();
        } else {
            let mut o = self.doc.new_text_box([0.0, 0.0, 260.0, 120.0]);
            if let Some(t) = text_of_mut(&mut o) {
                text.clone_into(&mut t.text);
            }
            self.add("Paste", vec![o], view);
        }
    }
}

/// Dark or white, whichever reads better on `c`.
pub fn readable_on(c: Rgba) -> Rgba {
    let light = 0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2]);
    if c[3] > 100 && light < 150.0 { [255; 4] } else { [36, 36, 36, 255] }
}

fn bytes_of_paragraphs(text: &str, range: Range<usize>) -> Range<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let a = starts.get(range.start).copied().unwrap_or(text.len());
    let b = starts.get(range.end).map_or(text.len(), |e| e - 1);
    a..b.max(a)
}

fn format_word_art(w: &mut WordArtData, p: &CharPatch) {
    if let Some(f) = &p.font {
        w.style.font = Some(f.clone());
    }
    w.font_size = p.size.unwrap_or(w.font_size);
    w.style.bold = p.bold.unwrap_or(w.style.bold);
    w.style.italic = p.italic.unwrap_or(w.style.italic);
    w.style.tracking = p.tracking.unwrap_or(w.style.tracking);
    if let Some(c) = p.color {
        (w.fill, w.style.fill) = (c, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    fn blank() -> Session {
        Session::new(Publication::from_template(TemplateKind::BlankLetter))
    }
    fn with_box(text: &str) -> (Session, u64) {
        let mut s = blank();
        let mut o = s.doc.new_text_box([100.0, 100.0, 200.0, 100.0]);
        text_of_mut(&mut o).unwrap().text = text.into();
        let id = s.add_at("Text Box", o);
        (s, id)
    }
    fn text(s: &Session, id: u64) -> String {
        text_of(s.doc.find_object(id).unwrap()).unwrap().text.clone()
    }
    fn red() -> CharPatch {
        CharPatch { color: Some([255, 0, 0, 255]), ..Default::default() }
    }

    #[test]
    fn dragging_a_slider_is_one_step() {
        let mut s = Session::new(Publication::from_template(TemplateKind::BlankLetter));
        let id = s.add_at("Text Box", s.doc.new_text_box([10.0, 10.0, 100.0, 40.0]));
        s.press = 7;
        for w in [110.0, 120.0, 130.0] {
            s.update("Size", |o| o.rect_pt[2] = w);
        }
        s.press = 8;
        s.update("Size", |o| o.rect_pt[2] = 200.0);
        let wide = |s: &Session| s.doc.find_object(id).unwrap().rect_pt[2];
        s.undo();
        assert_eq!(wide(&s), 130.0);
        s.undo();
        assert_eq!(wide(&s), 100.0);
        s.press = 0;
        s.update("Size", |o| o.rect_pt[2] += 1.0);
        s.update("Size", |o| o.rect_pt[2] += 1.0);
        s.undo();
        assert_eq!(wide(&s), 101.0, "separate clicks are separate steps");
    }

    #[test]
    fn typing_is_one_step_until_the_caret_moves() {
        let (mut s, id) = with_box("");
        assert!(s.start_editing(id, None));
        for c in ["H", "e", "y"] {
            s.type_text(c);
        }
        s.move_caret(Move::Start, false);
        s.type_text("Oh ");
        assert_eq!(text(&s, id), "Oh Hey");
        assert!(s.undo());
        assert_eq!(text(&s, id), "Hey");
        assert!(s.undo());
        assert_eq!(text(&s, id), "");
        assert!(s.redo() && s.redo() && !s.redo());
        assert_eq!(text(&s, id), "Oh Hey");
        assert_eq!(s.undo_label(), Some("Typing"));
    }

    #[test]
    fn nothing_changed_leaves_no_step() {
        let (mut s, _) = with_box("x");
        s.doc.dirty = false;
        s.begin("Move");
        s.finish();
        s.change("Nothing", |_| {});
        assert_eq!(s.undo_label(), Some("Text Box"));
        assert!(!s.doc.dirty);
        let before = s.doc.clone();
        s.begin("Move");
        s.each(|o| o.rect_pt[0] = 0.0);
        s.abort();
        assert_eq!(s.doc, before);
    }

    #[test]
    fn formatting_goes_to_the_selection_the_next_letters_or_the_object() {
        let (mut s, id) = with_box("one two");
        s.format("Colour", &red());
        assert_eq!(s.text_style().unwrap().0.color, [255, 0, 0, 255], "the whole box");
        s.undo();
        s.start_editing(id, None);
        let steps = s.undo.len();
        s.format("Bold", &CharPatch { bold: Some(true), ..Default::default() });
        assert_eq!(s.undo.len(), steps, "choosing a look for typing changes nothing yet");
        s.type_text("!");
        s.select_all();
        assert!(!s.text_style().unwrap().0.bold);
        s.move_caret(Move::End, false);
        assert!(s.text_style().unwrap().0.bold);
        s.select_all();
        s.format_paras("Centre", &ParaPatch { align: Some(TextAlign::Center), ..Default::default() });
        assert_eq!(s.text_style().unwrap().1.align, TextAlign::Center);
        s.clear_formatting();
        assert_eq!(s.text_style().unwrap().1.align, TextAlign::Left);
        let h = crate::ops::built_in_styles(&s.doc).into_iter().find(|h| h.name == "Heading 1").unwrap();
        s.apply_style(&h);
        assert_eq!(s.text_style().unwrap().0.size, 20.0);
    }

    #[test]
    fn copies_come_back_whole_and_other_text_comes_in_plain() {
        let (mut s, id) = with_box("one two");
        s.start_editing(id, None);
        s.select_word_at([105.0, 108.0]);
        s.format("Colour", &red());
        assert_eq!(s.copy().as_deref(), Some("one"));
        s.move_caret(Move::End, false);
        s.paste(Some("one"), false, None);
        assert_eq!((text(&s, id).as_str(), s.text_style().unwrap().0.color), ("one twoone", [255, 0, 0, 255]));
        s.paste(Some("A\r\nB"), false, None);
        assert!(text(&s, id).ends_with("A\nB"));

        s.select(vec![id]);
        let shown = s.copy().unwrap();
        s.paste(Some(&shown), false, None);
        assert_eq!(s.doc.objects().len(), 2);
        let new = s.selected().unwrap();
        assert_eq!(new.rect_pt[0], 112.0, "beside the original");
        s.paste(Some("from elsewhere"), false, None);
        assert_eq!(text(&s, s.selection[0]), "from elsewhere");
        s.cut();
        assert_eq!(s.doc.objects().len(), 2);
    }

    #[test]
    fn tables_edit_cell_by_cell() {
        let mut s = blank();
        let t = s.doc.new_table(2, 2, [100.0, 100.0, 200.0, 40.0]);
        let id = s.add_at("Table", t);
        s.start_editing(id, Some([250.0, 110.0]));
        assert_eq!(s.edit.as_ref().unwrap().cell, Some((0, 1)));
        s.type_text("b");
        s.tab(false);
        s.type_text("c");
        s.format("Bold", &CharPatch { bold: Some(true), ..Default::default() });
        assert!(s.text_style().unwrap().0.bold);
        s.tab(false);
        s.tab(false);
        let cells = |s: &Session| match &s.doc.find_object(id).unwrap().kind {
            PubObjectKind::Table(t) => t.cells.clone(),
            _ => unreachable!(),
        };
        assert_eq!(cells(&s).len(), 3, "Tab in the last cell adds a row");
        assert_eq!((cells(&s)[0][1].as_str(), cells(&s)[1][0].as_str()), ("b", "c"));
        s.tab(true);
        assert_eq!(s.edit.as_ref().unwrap().cell, Some((1, 1)));
        s.paste(Some("1\t2\n3\t4"), false, None);
        assert_eq!(cells(&s)[2].len(), 3, "a paste makes room");
        s.select(vec![id]);
        s.cells = Some([0, 0, 1, 1]);
        s.erase(true, false);
        assert!(cells(&s)[0][1].is_empty() && s.doc.find_object(id).is_some());
    }

    #[test]
    fn the_caret_runs_through_linked_boxes() {
        let (mut s, a) = with_box("one\ntwo\nthree\nfour");
        s.each(|o| o.rect_pt[3] = 35.0);
        let other = s.doc.new_text_box([100.0, 300.0, 200.0, 100.0]);
        let b = s.add_at("Text Box", other);
        s.change("Link", |m| m.doc.link_boxes(a, b)).unwrap();
        s.start_editing(a, Some([105.0, 105.0]));
        s.move_caret(Move::End, false);
        assert_eq!(s.edit.as_ref().unwrap().id, b);
        s.type_text("!");
        assert!(text(&s, a).ends_with("four!"));
        s.move_caret(Move::Start, true);
        assert_eq!(s.edit.as_ref().unwrap().id, a);
        assert_eq!(s.text_view().unwrap().patches(0..7).len(), 2);
    }

    #[test]
    fn shapes_take_text_and_lose_it_when_left_empty() {
        let mut s = blank();
        let o = blocks::rectangle([50.0, 50.0, 100.0, 60.0], [10, 20, 90, 255], [0; 4], 0.0);
        let id = s.add_at("Shape", o);
        s.start_editing(id, None);
        assert_eq!(s.text_style().unwrap().0.color, [255; 4], "readable on a dark fill");
        s.stop_editing();
        assert!(text_of(s.doc.find_object(id).unwrap()).is_none());
        s.start_editing(id, None);
        s.type_text("Hi");
        s.stop_editing();
        assert_eq!(text(&s, id), "Hi");
        s.undo();
        assert!(s.edit.is_some() || text_of(s.doc.find_object(id).unwrap()).is_none_or(|t| t.text.is_empty()));
    }

    #[test]
    fn groups_select_together() {
        let mut s = blank();
        let r = |x| blocks::rectangle([x, 0.0, 10.0, 10.0], [0, 0, 0, 255], [0; 4], 0.0);
        let (a, b, c) = (s.add_at("", r(0.0)), s.add_at("", r(20.0)), s.add_at("", r(40.0)));
        s.select(vec![a, b]);
        s.group();
        s.click(a, false);
        assert_eq!(s.selection, [a, b]);
        s.click(c, true);
        assert_eq!(s.selection.len(), 3);
        s.click(b, true);
        assert_eq!(s.selection, [c]);
        s.select(vec![a, b]);
        s.ungroup();
        s.click(a, false);
        assert_eq!(s.selection, [a]);
        s.select_next(false);
        assert_eq!(s.selection, [b]);
        s.undo();
        s.undo();
        assert!(s.doc.objects().iter().all(|o| o.group_id.is_none()));
    }

    #[test]
    fn undo_survives_whatever_is_selected() {
        let (mut s, id) = with_box("text");
        s.start_editing(id, None);
        s.type_text(" more");
        s.select(vec![id]);
        s.erase(true, false);
        assert!(s.doc.objects().is_empty());
        while s.undo() {}
        assert!(s.doc.objects().is_empty() && s.selection.is_empty() && s.edit.is_none());
        while s.redo() {}
        assert!(s.doc.objects().is_empty() && s.selection.is_empty());
    }
}
