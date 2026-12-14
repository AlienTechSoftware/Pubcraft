//! In which order a page is read, and what its parts are to those who cannot see them.

use crate::layout::Story;
use crate::model::*;
use crate::ops::{text_of, words_only};

/// What a part of a scene is, besides its looks.
#[derive(Clone, Debug, PartialEq)]
pub enum Meaning {
    /// Nothing: a background, or what a master page puts on every page.
    Decor,
    /// Something once more, for its looks: a shadow, a reflection.
    Echo,
    /// One page on a sheet of paper.
    Page,
    /// An object, by its number, with more in it.
    Object(u64),
    Paragraph(Paragraph),
    Cell(Cell),
    /// A picture or a drawing, and what it shows.
    Figure(u64, String),
    /// Words that are drawn as shapes.
    Words(u64, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paragraph {
    /// The object its story begins in.
    pub story: u64,
    pub index: usize,
    /// 1 for the largest headings; 0 for text.
    pub level: u8,
    /// In a list, and whether that one counts.
    pub item: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub table: u64,
    pub at: (usize, usize),
    /// How many rows and columns it goes over.
    pub span: (usize, usize),
    pub header: bool,
}

/// `objects` in the order they are read: from the top, column by column, and a story through its
/// boxes.
pub fn order(objects: &[PubObject]) -> Vec<usize> {
    let mut out = Vec::new();
    cut((0..objects.len()).collect(), objects, &mut out, 0);
    let mut i = 0;
    while i < out.len() {
        if let PubObjectKind::TextBox(TextBoxData { linked_next: Some(next), .. }) = &objects[out[i]].kind
            && let Some(at) = out.iter().position(|o| objects[*o].id == *next).filter(|at| *at > i + 1)
        {
            let o = out.remove(at);
            out.insert(i + 1, o);
        }
        i += 1;
    }
    out
}

fn bounds(o: &PubObject) -> [f32; 4] {
    let [x, y, w, h] = crate::render::object_bounds(o).map(|v| if v.is_finite() { v } else { 0.0 });
    [x, y, x + w.max(0.0), y + h.max(0.0)]
}

fn cut(mut list: Vec<usize>, objects: &[PubObject], out: &mut Vec<usize>, depth: usize) {
    if list.len() > 1 && depth < 64 {
        // What lies behind everything else comes first.
        let whole = list.iter().map(|i| bounds(&objects[*i])).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        let [l, t, r, b] = whole.unwrap_or_default();
        let behind = |i: &usize| {
            let o = bounds(&objects[*i]);
            (o[2] - o[0]) * (o[3] - o[1]) > 0.6 * (r - l) * (b - t)
        };
        if list.iter().any(behind) && !list.iter().all(behind) {
            let (back, rest) = list.into_iter().partition(behind);
            out.extend::<Vec<usize>>(back);
            return cut(rest, objects, out, depth + 1);
        }
        for side in [1, 0] {
            list.sort_by(|a, b| bounds(&objects[*a])[side].total_cmp(&bounds(&objects[*b])[side]));
            let (mut groups, mut end): (Vec<Vec<usize>>, f32) = (Vec::new(), f32::NEG_INFINITY);
            for i in &list {
                let o = bounds(&objects[*i]);
                // Things that only just touch are still apart.
                match groups.last_mut() {
                    Some(g) if o[side] < end - 2.0 => g.push(*i),
                    _ => groups.push(vec![*i]),
                }
                end = end.max(o[side + 2]);
            }
            if groups.len() > 1 {
                groups.into_iter().for_each(|g| cut(g, objects, out, depth + 1));
                return;
            }
        }
        let key = |i: &usize| bounds(&objects[*i]);
        list.sort_by(|a, b| key(a)[1].total_cmp(&key(b)[1]).then(key(a)[0].total_cmp(&key(b)[0])));
    }
    out.extend(list);
}

/// The sizes of the publication's headings, the largest first.
#[derive(Clone, Debug, Default)]
pub struct Headings(Vec<f32>);

impl Headings {
    pub fn of(doc: &Publication) -> Self {
        let mut sizes: Vec<(f32, usize, bool)> = Vec::new();
        for t in doc.pages.iter().flat_map(|p| &p.objects).filter_map(text_of) {
            let story = Story::of_box(t);
            let mut at = 0;
            for line in t.text.split('\n') {
                let n = line.trim().chars().count();
                if n > 0 {
                    let size = story.style_at(at).size;
                    match sizes.iter_mut().find(|s| (s.0 - size).abs() < 0.25) {
                        Some(s) => (s.1, s.2) = (s.1 + n, s.2 | (n <= 120)),
                        None => sizes.push((size, n, n <= 120)),
                    }
                }
                at += line.len() + 1;
            }
        }
        let body = sizes.iter().max_by_key(|s| s.1).map_or(0.0, |s| s.0);
        let mut large: Vec<f32> = sizes.iter().filter(|s| s.2 && s.0 >= body * 1.25).map(|s| s.0).collect();
        large.sort_by(|a, b| b.total_cmp(a));
        large.truncate(6);
        Self(large)
    }

    pub fn level(&self, size: f32) -> u8 {
        self.0.iter().position(|s| size >= s * 0.97).map_or(0, |i| i as u8 + 1)
    }
}

/// What an object is and what it says, in words.
pub fn describe(o: &PubObject) -> (&'static str, String) {
    let alt = o.props.alt_text.trim();
    let words = match &o.kind {
        PubObjectKind::WordArt(w) => w.text.clone(),
        PubObjectKind::Table(t) => {
            let row = |r: &Vec<String>| r.iter().map(|c| words_only(c)).collect::<Vec<_>>().join(", ");
            format!("{} rows, {} columns. {}", t.rows, t.cols, t.cells.iter().map(row).collect::<Vec<_>>().join("; "))
        }
        PubObjectKind::BuildingBlock(b) => format!("{} {}", b.title, b.body),
        PubObjectKind::Picture(p) if p.show_caption => p.caption.clone(),
        _ => text_of(o).map(|t| words_only(&t.text)).unwrap_or_default(),
    };
    let words = words.trim();
    let says = match (alt.is_empty(), words.is_empty()) {
        (false, false) => format!("{alt}. {words}"),
        (false, true) => alt.to_owned(),
        _ => words.to_owned(),
    };
    (o.kind.type_name(), says)
}

/// What a whole object means.
pub(crate) fn meaning(o: &PubObject) -> Meaning {
    let alt = o.props.alt_text.trim();
    let has_text = text_of(o).is_some_and(|t| !t.text.trim().is_empty());
    match &o.kind {
        PubObjectKind::WordArt(w) => Meaning::Words(o.id, if alt.is_empty() { w.text.clone() } else { alt.to_owned() }),
        PubObjectKind::Picture(p) if p.image_png.is_some() || p.field.is_some() || !alt.is_empty() => Meaning::Figure(o.id, describe(o).1),
        PubObjectKind::Shape(_) if !has_text => {
            if alt.is_empty() {
                Meaning::Decor
            } else {
                Meaning::Figure(o.id, alt.to_owned())
            }
        }
        _ => Meaning::Object(o.id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: u64, rect: [f32; 4]) -> PubObject {
        let mut o = crate::blocks::rectangle(rect, [0; 4], [0; 4], 0.0);
        o.id = id;
        o
    }

    #[test]
    fn a_page_is_read_from_the_top_and_column_by_column() {
        let page = [
            at(1, [300.0, 120.0, 200.0, 300.0]),
            at(2, [50.0, 300.0, 200.0, 120.0]),
            at(3, [50.0, 40.0, 450.0, 60.0]),
            at(4, [50.0, 120.0, 200.0, 150.0]),
            at(5, [0.0, 0.0, 612.0, 792.0]),
            at(6, [50.0, 440.0, 450.0, 60.0]),
        ];
        let ids: Vec<u64> = order(&page).into_iter().map(|i| page[i].id).collect();
        assert_eq!(ids, [5, 3, 4, 2, 1, 6]);
    }

    #[test]
    fn a_story_is_read_through_its_boxes() {
        let d = Publication::from_template(TemplateKind::BlankLetter);
        let mut page: Vec<PubObject> =
            [[50.0, 50.0], [50.0, 300.0], [300.0, 50.0]].iter().map(|p| d.new_text_box([p[0], p[1], 200.0, 200.0])).collect();
        for (i, o) in page.iter_mut().enumerate() {
            o.id = i as u64 + 1;
        }
        if let PubObjectKind::TextBox(t) = &mut page[0].kind {
            t.linked_next = Some(3);
        }
        assert_eq!(order(&page), [0, 2, 1]);
        let far: Vec<PubObject> = (0..3000).map(|i| at(i, [0.0, f32::NAN, 1.0, 1.0])).collect();
        assert_eq!(order(&far).len(), 3000);
    }
}
