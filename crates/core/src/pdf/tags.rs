//! What a PDF says to a screen reader: its headings, paragraphs, lists, tables and pictures, in
//! the order they are read.

use std::collections::HashMap;
use std::num::{NonZeroU16, NonZeroU32};

use craft_pdf::write::backend::surface::Surface;
use craft_pdf::write::backend::tagging::{
    Artifact, ArtifactType, ContentTag, Identifier, ListNumbering, Node as Branch, TableHeaderScope, Tag, TagGroup, TagTree,
};

use crate::model::Publication;
use crate::reading::{self, Cell, Meaning, Paragraph};
use crate::scene::{Group, Scene};

/// What is open in the page's drawing.
#[derive(Clone, Debug, PartialEq)]
enum Open {
    Nothing,
    /// Not to be read.
    Artifact,
    /// A part, with the address its words lead to.
    Part(usize, Option<String>),
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Paragraph(Paragraph, Option<Cell>),
    /// A cell with nothing in it.
    Cell(Cell),
    Figure(String),
    Words(String),
    Link(String),
}

enum Item {
    Leaf(Identifier),
    Link(String, Vec<Identifier>),
}

struct Part {
    /// Page on the sheet, and object on the page.
    place: (usize, usize),
    kind: Kind,
    items: Vec<Item>,
}

pub(super) struct Tags {
    places: HashMap<u64, usize>,
    tree: TagTree,
    parts: Vec<Part>,
    open: Open,
    /// Something whole is open, whatever is in it.
    whole: bool,
    page: usize,
    object: usize,
    cell: Option<Cell>,
    paragraph: Option<usize>,
}

/// What to put back at the end of a group.
pub(super) struct Was {
    ends: bool,
    object: usize,
    cell: Option<Cell>,
    paragraph: Option<usize>,
}

impl Tags {
    pub(super) fn new(doc: &Publication) -> Self {
        let mut places = HashMap::new();
        for p in &doc.pages {
            for (n, i) in reading::order(&p.objects).into_iter().enumerate() {
                places.insert(p.objects[i].id, n + 1);
            }
        }
        Self { places, tree: TagTree::new(), parts: Vec::new(), open: Open::Nothing, whole: false, page: 0, object: 0, cell: None, paragraph: None }
    }

    fn part(&mut self, kind: Kind) -> usize {
        let place = (self.page, self.object);
        // A story goes on in the next box, and its paragraph with it.
        let same = |p: &Part| p.place.0 == place.0 && matches!(kind, Kind::Paragraph(..) | Kind::Cell(_)) && alike(&p.kind, &kind);
        self.parts.iter().position(same).unwrap_or_else(|| {
            self.parts.push(Part { place, kind, items: Vec::new() });
            self.parts.len() - 1
        })
    }

    fn start(&mut self, s: &mut Surface<'_>, what: Open) {
        self.close(s);
        match &what {
            Open::Nothing => {}
            Open::Artifact => {
                s.start_tagged(ContentTag::Artifact(Artifact::with_kind(ArtifactType::Other)));
            }
            Open::Part(i, link) => {
                let id = s.start_tagged(ContentTag::Other);
                let items = &mut self.parts[*i].items;
                match (link, items.last_mut()) {
                    (Some(l), Some(Item::Link(was, ids))) if was == l => ids.push(id),
                    (Some(l), _) => items.push(Item::Link(l.clone(), vec![id])),
                    (None, _) => items.push(Item::Leaf(id)),
                }
            }
        }
        self.open = what;
    }

    fn close(&mut self, s: &mut Surface<'_>) {
        if self.open != Open::Nothing {
            s.end_tagged();
            self.open = Open::Nothing;
        }
    }

    /// Something is about to be drawn, which may lead to `link`.
    pub(super) fn mark(&mut self, s: &mut Surface<'_>, link: Option<&str>) {
        if self.whole {
            return;
        }
        let want = self.paragraph.map_or(Open::Artifact, |p| Open::Part(p, link.map(str::to_owned)));
        if self.open != want {
            self.start(s, want);
        }
    }

    /// Before anything of `g` is drawn.
    pub(super) fn enter(&mut self, s: &mut Surface<'_>, g: &Group) -> Was {
        let was = Was { ends: false, object: self.object, cell: self.cell, paragraph: self.paragraph };
        if self.whole {
            return was;
        }
        self.close(s);
        let mut whole = None;
        match &g.meaning {
            Some(Meaning::Page) => self.page += 1,
            Some(Meaning::Decor | Meaning::Echo) => whole = Some(Open::Artifact),
            Some(Meaning::Object(id)) => self.enter_object(*id),
            Some(Meaning::Paragraph(p)) => self.paragraph = Some(self.part(Kind::Paragraph(*p, self.cell))),
            Some(Meaning::Cell(c)) => {
                self.cell = Some(*c);
                if g.nodes.is_empty() {
                    let part = self.part(Kind::Cell(*c));
                    whole = Some(Open::Part(part, None));
                }
            }
            Some(Meaning::Figure(id, text)) => {
                self.enter_object(*id);
                let part = self.part(Kind::Figure(text.clone()));
                whole = Some(Open::Part(part, None));
            }
            Some(Meaning::Words(id, text)) => {
                self.enter_object(*id);
                let part = self.part(Kind::Words(text.clone()));
                whole = Some(Open::Part(part, None));
            }
            None => {}
        }
        if whole.is_none() && g.opacity < 1.0 {
            // What can be seen through is drawn apart from the page, where nothing can be marked.
            let words = Scene { nodes: g.nodes.clone(), ..Scene::default() };
            let words = crate::export::scene_text(&words);
            whole = Some(if let Some(p) = self.paragraph {
                Open::Part(p, None)
            } else if words.trim().is_empty() {
                Open::Artifact
            } else {
                Open::Part(self.part(Kind::Words(words)), None)
            });
        }
        if let Some(what) = whole {
            self.start(s, what);
            self.whole = true;
            return Was { ends: true, ..was };
        }
        was
    }

    fn enter_object(&mut self, id: u64) {
        // What stands inside another object is read with that one.
        if let Some(n) = self.places.get(&id) {
            self.object = *n;
        }
    }

    /// Before what `g` pushed is taken back.
    pub(super) fn pause(&mut self, s: &mut Surface<'_>) {
        if !self.whole {
            self.close(s);
        }
    }

    pub(super) fn leave(&mut self, s: &mut Surface<'_>, was: Was) {
        if was.ends {
            self.whole = false;
        }
        if !self.whole {
            self.close(s);
            (self.object, self.cell, self.paragraph) = (was.object, was.cell, was.paragraph);
        }
    }

    /// The page is drawn, and its links are known.
    pub(super) fn end_page(&mut self, s: &mut Surface<'_>) {
        self.close(s);
    }

    pub(super) fn link(&mut self, target: &str, note: Identifier) {
        // Beside the words that lead there; those that have theirs already end with it.
        for p in &mut self.parts {
            for i in &mut p.items {
                if let Item::Link(t, ids) = i
                    && t == target
                {
                    ids.push(note);
                    // The same address may come again, with a place of its own.
                    t.push('\0');
                    return;
                }
            }
        }
        let last = self.parts.len();
        self.parts.push(Part { place: (usize::MAX, last), kind: Kind::Link(target.to_owned()), items: vec![Item::Leaf(note)] });
    }

    pub(super) fn finish_page(&mut self) {
        let mut parts = std::mem::take(&mut self.parts);
        parts.sort_by_key(|p| p.place);
        (self.page, self.object) = (0, 0);
        let mut parts = parts.into_iter().filter(|p| !p.items.is_empty()).peekable();
        while let Some(p) = parts.next() {
            match p.kind {
                Kind::Paragraph(_, Some(c)) | Kind::Cell(c) => {
                    let mut cells = vec![(c, p)];
                    while let Some(next) = parts.next_if(|n| matches!(n.kind, Kind::Paragraph(_, Some(n)) | Kind::Cell(n) if n.table == c.table)) {
                        let at = match next.kind {
                            Kind::Paragraph(_, Some(n)) | Kind::Cell(n) => n,
                            _ => c,
                        };
                        cells.push((at, next));
                    }
                    self.tree.push(table(cells));
                }
                Kind::Paragraph(Paragraph { item: Some(counts), story, .. }, None) => {
                    let mut list = TagGroup::new(Tag::L(if counts { ListNumbering::Decimal } else { ListNumbering::Disc }));
                    list.push(list_item(p));
                    let same =
                        |n: &Part| matches!(n.kind, Kind::Paragraph(Paragraph { item: Some(c), story: s, .. }, None) if c == counts && s == story);
                    while let Some(next) = parts.next_if(same) {
                        list.push(list_item(next));
                    }
                    self.tree.push(list);
                }
                _ => self.tree.push(branch(p)),
            }
        }
    }

    pub(super) fn tree(self, language: Option<String>) -> TagTree {
        self.tree.with_lang(language)
    }
}

/// The same part, whatever its first lines said of it.
fn alike(a: &Kind, b: &Kind) -> bool {
    match (a, b) {
        (Kind::Paragraph(p, c), Kind::Paragraph(q, d)) => p.story == q.story && p.index == q.index && c == d,
        _ => a == b,
    }
}

fn children(items: Vec<Item>) -> Vec<Branch> {
    let one = |i: Item| match i {
        Item::Leaf(id) => Branch::Leaf(id),
        Item::Link(target, ids) => {
            let target = target.trim_end_matches('\0').to_owned();
            Branch::Group(TagGroup::with_children(Tag::Link.with_alt_text(Some(target)), ids.into_iter().map(Branch::Leaf).collect()))
        }
    };
    items.into_iter().map(one).collect()
}

fn branch(p: Part) -> TagGroup {
    let inner = children(p.items);
    let some = |s: String| (!s.trim().is_empty()).then(|| s.trim().to_owned());
    match p.kind {
        Kind::Paragraph(Paragraph { level, .. }, _) => match NonZeroU16::new(u16::from(level)) {
            Some(n) => TagGroup::with_children(Tag::Hn(n, None), inner),
            None => TagGroup::with_children(Tag::P, inner),
        },
        Kind::Figure(alt) => TagGroup::with_children(Tag::Figure(some(alt)), inner),
        Kind::Words(text) => TagGroup::with_children(Tag::P.with_actual_text(some(text)), inner),
        Kind::Link(to) => TagGroup::with_children(Tag::Link.with_alt_text(some(to)), inner),
        Kind::Cell(_) => TagGroup::with_children(Tag::P, inner),
    }
}

fn list_item(p: Part) -> TagGroup {
    TagGroup::with_children(Tag::LI, vec![Branch::Group(TagGroup::with_children(Tag::LBody, children(p.items)))])
}

fn table(cells: Vec<(Cell, Part)>) -> TagGroup {
    let mut out = TagGroup::new(Tag::Table);
    let mut row: Option<(usize, TagGroup)> = None;
    let mut cells = cells.into_iter().peekable();
    while let Some((c, p)) = cells.next() {
        let mut inner = vec![Branch::Group(branch(p))];
        while let Some((_, more)) = cells.next_if(|n| n.0.at == c.at) {
            inner.push(Branch::Group(branch(more)));
        }
        let span = |n: usize| NonZeroU32::new(n as u32).filter(|n| n.get() > 1);
        let (down, across) = (span(c.span.0), span(c.span.1));
        let cell = if c.header {
            TagGroup::with_children(Tag::TH(TableHeaderScope::Column).with_row_span(down).with_col_span(across), inner)
        } else {
            TagGroup::with_children(Tag::TD.with_row_span(down).with_col_span(across), inner)
        };
        match &mut row {
            Some((r, group)) if *r == c.at.0 => group.push(cell),
            _ => {
                if let Some((_, done)) = row.take() {
                    out.push(done);
                }
                row = Some((c.at.0, TagGroup::with_children(Tag::TR, vec![Branch::Group(cell)])));
            }
        }
    }
    if let Some((_, done)) = row {
        out.push(done);
    }
    out
}
