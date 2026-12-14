//! The shapes: Office's drawing records, which say where every object is and how it is filled and
//! outlined, and hold the pictures.

use std::collections::BTreeMap;

use super::tagged::{Fields, index, u16_at, u32_at, utf16};
use crate::props::ImageBytes;

/// How deep groups go.
const MAX_DEPTH: usize = 32;
/// Largest picture unpacked.
const MAX_PICTURE: u64 = 256 << 20;
const MAX_PICTURES: usize = 100_000;

/// A property's number and, for long ones, its bytes.
type Long<'a> = (u32, &'a [u8]);

/// Shape properties by number. A drawing has defaults of its own for them, but only for new shapes:
/// Publisher writes each shape out in full, and leaves out what is as the format itself has it.
#[derive(Clone, Debug, Default)]
pub struct Props<'a> {
    own: BTreeMap<u16, Long<'a>>,
}

impl<'a> Props<'a> {
    fn add(into: &mut BTreeMap<u16, Long<'a>>, d: &'a [u8], count: u16) {
        let mut long = usize::from(count) * 6;
        for i in 0..usize::from(count) {
            let (Some(id), Some(v)) = (u16_at(d, i * 6), u32_at(d, i * 6 + 2)) else { break };
            let bytes = if id & 0x8000 != 0 {
                let from = long;
                long = long.saturating_add(index(v));
                // Some lists give their length without the six bytes that say what they hold.
                if matches!(id & 0x3fff, 0x145 | 0x146 | 0x151 | 0x197)
                    && let Some(d) = d.get(from..)
                    && let (Some(n @ 1..), Some(size)) = (u16_at(d, 0), item_size(d))
                    && usize::from(n) * size == index(v)
                {
                    long = long.saturating_add(6);
                }
                d.get(from..long).unwrap_or_default()
            } else {
                &[]
            };
            let id = id & 0x3fff;
            // Switches come sixteen to a number, with which of them it sets in the upper half.
            let v = match into.get(&id) {
                Some((old, _)) if id & 0x3f == 0x3f => {
                    let sets = v >> 16;
                    (old | v) & 0xffff_0000 | old & !sets & 0xffff | v & sets
                }
                _ => v,
            };
            into.insert(id, (v, bytes));
        }
    }

    pub fn num(&self, id: u16) -> Option<u32> {
        self.own.get(&id).map(|p| p.0).or(match id {
            // White inside, with a black line.
            0x181 | 0x183 => Some(0x00ff_ffff),
            0x1c0 => Some(0),
            _ => None,
        })
    }

    pub fn int(&self, id: u16) -> Option<i32> {
        self.num(id).map(u32::cast_signed)
    }

    /// A number with sixteen bits after the point.
    pub fn fixed(&self, id: u16) -> Option<f32> {
        self.int(id).map(|v| (f64::from(v) / 65_536.0) as f32)
    }

    /// Is switch `bit` of the group `id` on? `None` when nothing sets it.
    pub fn on(&self, id: u16, bit: u32) -> Option<bool> {
        self.own.get(&id).filter(|p| p.0 & bit << 16 != 0).map(|p| p.0 & bit != 0)
    }

    pub fn bytes(&self, id: u16) -> Option<&'a [u8]> {
        self.own.get(&id).map(|p| p.1).filter(|b| !b.is_empty())
    }

    pub fn text(&self, id: u16) -> Option<String> {
        self.bytes(id).map(utf16).filter(|t| !t.is_empty())
    }
}

/// How long the items of a list property are.
fn item_size(d: &[u8]) -> Option<usize> {
    // Two shorts where it says what could be no size.
    Some(match u16_at(d, 4)? {
        0xfff0 => 4,
        n => usize::from(n),
    })
}

/// A list property: its items, each as long as the list says.
pub fn list(d: &[u8]) -> Option<(usize, impl Iterator<Item = &[u8]>)> {
    let count = usize::from(u16_at(d, 0)?);
    let size = item_size(d)?;
    Some((size, d.get(6..)?.chunks_exact(size.max(1)).take(if size == 0 { 0 } else { count })))
}

#[derive(Clone, Debug, Default)]
pub struct Shape<'a> {
    /// The number of its form among Office's.
    pub form: u16,
    pub flip: [bool; 2],
    pub props: Props<'a>,
    /// Left, top, right and bottom: in EMU from the middle of the page, or for a shape in a group,
    /// in the group's own measure.
    pub place: Option<[f64; 4]>,
    pub in_group: bool,
    /// The measure a group's shapes are placed in.
    pub space: [f64; 4],
    /// The object of the contents this draws.
    pub object: Option<u32>,
    /// What a shape that only shows how part of a table looks belongs to.
    pub part: Part,
    pub children: Vec<Shape<'a>>,
}

/// The cell of a table, by number, or the edge between two of its grid's points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// 0 a cell, 1 a level edge, 2 an upright one.
    pub kind: u32,
    pub table: Option<u32>,
    pub cell: u32,
    /// Row and column of its two ends.
    pub from: [u32; 2],
    pub to: [u32; 2],
}

#[derive(Default)]
pub struct Drawings<'a> {
    /// The shapes on pages and masters, from the back to the front.
    pub shapes: Vec<Shape<'a>>,
    /// What fills whole pages and masters.
    pub backgrounds: Vec<Shape<'a>>,
    /// How the cells and edges of tables look.
    pub parts: Vec<Shape<'a>>,
    pictures: Vec<Option<ImageBytes>>,
}

struct Record<'a> {
    kind: u16,
    /// Eleven bits whose meaning depends on the kind.
    instance: u16,
    body: &'a [u8],
}

/// The record at `at`, and where the next one is.
fn record(d: &[u8], at: usize) -> Option<(Record<'_>, usize)> {
    let head = u16_at(d, at)?;
    let kind = u16_at(d, at + 2)?;
    let from = at + 8;
    let to = from.checked_add(index(u32_at(d, at + 4)?))?.min(d.len());
    Some((Record { kind, instance: head >> 4, body: d.get(from..to)? }, to))
}

fn records(d: &[u8]) -> impl Iterator<Item = Record<'_>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (r, next) = record(d, at)?;
        at = next;
        Some(r)
    })
}

impl<'a> Drawings<'a> {
    pub fn read(d: &'a [u8], delayed: &[u8]) -> Self {
        let mut out = Self::default();
        let mut at = 0;
        let mut which = 0;
        while let Some(lead) = u32_at(d, at) {
            // Each drawing has a number before it that says what it is for.
            if !matches!(lead >> 16, 0xf000 | 0xf002) {
                which = lead;
                at += 4;
                continue;
            }
            let Some((r, next)) = record(d, at) else { break };
            at = next;
            if r.kind == 0xf000 {
                for x in records(r.body).filter(|x| x.kind == 0xf001) {
                    out.pictures = records(x.body).take(MAX_PICTURES).map(|b| picture(b.body, delayed)).collect();
                }
            } else if which <= 2 {
                let mut found = Vec::new();
                for x in records(r.body) {
                    shapes(&x, 0, &mut found);
                }
                // The outermost group is the drawing, not something on a page.
                for s in found {
                    let all = if s.children.is_empty() { vec![s] } else { s.children };
                    match which {
                        0 => out.shapes.extend(all),
                        1 => out.backgrounds.extend(all),
                        _ => out.parts.extend(all.into_iter().filter(|s| s.part.table.is_some())),
                    }
                }
            }
        }
        out
    }

    /// Picture `number`, counted from one.
    pub fn picture(&self, number: u32) -> Option<ImageBytes> {
        self.pictures.get(index(number).checked_sub(1)?).cloned().flatten()
    }
}

/// The shapes of a record: one, or a group with those in it.
fn shapes<'a>(r: &Record<'a>, depth: usize, out: &mut Vec<Shape<'a>>) {
    match r.kind {
        0xf004 => out.push(shape(r.body)),
        0xf003 if depth < MAX_DEPTH => {
            let mut inside = Vec::new();
            for x in records(r.body) {
                shapes(&x, depth + 1, &mut inside);
            }
            // The first is the group itself.
            if !inside.is_empty() {
                let mut group = inside.remove(0);
                group.children = inside;
                out.push(group);
            }
        }
        _ => {}
    }
}

fn shape(d: &[u8]) -> Shape<'_> {
    let mut s = Shape::default();
    let four = |d: &[u8]| {
        let mut v = [0.0; 4];
        for (i, x) in v.iter_mut().enumerate() {
            *x = f64::from(u32_at(d, i * 4)?.cast_signed());
        }
        Some(v)
    };
    for r in records(d) {
        match r.kind {
            0xf00a => {
                s.form = r.instance;
                let flags = u32_at(r.body, 4).unwrap_or(0);
                s.flip = [flags & 0x40 != 0, flags & 0x80 != 0];
            }
            0xf009 => s.space = four(r.body).unwrap_or_default(),
            0xf00f => {
                s.in_group = true;
                s.place = four(r.body);
            }
            0xf00b | 0xf121 | 0xf122 => Props::add(&mut s.props.own, r.body, r.instance),
            0xf010 => {
                let f = Fields::read(r.body.get(4..).unwrap_or_default());
                let n = |id| f.num(id).unwrap_or(0);
                if !s.in_group {
                    s.place = Some([1, 2, 3, 4].map(|id| f64::from(f.int(id).unwrap_or(0))));
                }
                // The same record of a part of a table says which part.
                s.part = Part { kind: n(1), table: f.num(2), cell: n(3), from: [n(4), n(5)], to: [n(6), n(7)] };
            }
            0xf011 => s.object = Fields::read(r.body.get(4..).unwrap_or_default()).num(1),
            _ => {}
        }
    }
    s
}

/// The picture an entry of the picture list is for, as the bytes of a file.
fn picture(entry: &[u8], delayed: &[u8]) -> Option<ImageBytes> {
    // Its bytes are in a stream of their own, or after the entry.
    let place = index(u32_at(entry, 28)?);
    let r = match record(delayed, place).filter(|r| (0xf018..=0xf117).contains(&r.0.kind)) {
        Some(r) => r.0,
        None => record(entry, 36 + usize::from(*entry.get(33)?))?.0,
    };
    // One or two checksums come first; the odd kinds have two.
    let sums = if r.instance & 1 == 1 { 32 } else { 16 };
    let file = match r.kind {
        0xf01a..=0xf01c => {
            let head = r.body.get(sums..sums + 34)?;
            let body = r.body.get(sums + 34..)?;
            let body = if head.get(32) == Some(&0) { unpacked(body)? } else { body.to_vec() };
            match r.kind {
                // A file of this kind has its size in front; the picture's is in the record.
                0xf01b => placeable(head, &body)?,
                // These start after 512 bytes that say nothing.
                0xf01c => [vec![0; 512], body].concat(),
                _ => body,
            }
        }
        0xf01f => bitmap_file(r.body.get(sums + 1..)?)?,
        _ => r.body.get(sums + 1..)?.to_vec(),
    };
    Some(ImageBytes::new(file))
}

fn unpacked(d: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(d).take(MAX_PICTURE).read_to_end(&mut out).ok()?;
    Some(out)
}

/// A Windows metafile with the header that says how large it is.
fn placeable(head: &[u8], body: &[u8]) -> Option<Vec<u8>> {
    if body.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) {
        return Some(body.to_vec());
    }
    let side = |at| u32_at(head, at).map(u32::cast_signed);
    let (l, t, r, b) = (side(4)?, side(8)?, side(12)?, side(16)?);
    let w = side(20)?.max(1);
    // Units to the inch, from the width in the drawing's units and in EMU.
    let across = f64::from(r.saturating_sub(l).unsigned_abs().max(1));
    let inch = (across * 914_400.0 / f64::from(w)).clamp(1.0, 32_767.0);
    let mut words: Vec<u16> = vec![0xcdd7, 0x9ac6, 0];
    words.extend([l, t, r, b].map(|v| v.clamp(-32_768, 32_767) as i16 as u16));
    words.extend([inch as u16, 0, 0]);
    words.push(words.iter().fold(0, |a, w| a ^ w));
    Some(words.iter().flat_map(|w| w.to_le_bytes()).chain(body.iter().copied()).collect())
}

/// A bitmap without its file header, with one.
fn bitmap_file(d: &[u8]) -> Option<Vec<u8>> {
    let head = index(u32_at(d, 0)?);
    let (depth, colors) = if head == 12 { (u16_at(d, 10)?, 0) } else { (u16_at(d, 14)?, u32_at(d, 32)?) };
    let entry = if head == 12 { 3 } else { 4 };
    let colors = if colors == 0 && depth <= 8 { 1 << depth } else { index(colors).min(256) };
    let masks = if head == 40 && u32_at(d, 16) == Some(3) { 12 } else { 0 };
    let size = u32::try_from(d.len().checked_add(14)?).ok()?;
    let start = u32::try_from(head.checked_add(14 + colors * entry + masks)?).ok()?;
    let mut out = b"BM".to_vec();
    out.extend(size.to_le_bytes());
    out.extend([0; 4]);
    out.extend(start.to_le_bytes());
    out.extend(d);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_says_only_which_switches_it_sets() {
        let entry = |v: u32| [&0x01ffu16.to_le_bytes()[..], &v.to_le_bytes()].concat();
        let mut p = Props::default();
        let (a, b) = (entry(0x0008_0008), entry(0x0040_0000));
        Props::add(&mut p.own, &a, 1);
        Props::add(&mut p.own, &b, 1);
        assert_eq!(p.on(0x1ff, 8), Some(true), "the second says nothing about the line");
        assert_eq!(p.on(0x1ff, 0x40), Some(false));
        assert_eq!(p.on(0x1ff, 0x10), None);
        let off = entry(0x0008_0000);
        Props::add(&mut p.own, &off, 1);
        assert_eq!(p.on(0x1ff, 8), Some(false));
    }

    #[test]
    fn a_list_is_whole_whether_or_not_its_length_counts_its_head() {
        let head = [2, 0, 2, 0, 4, 0];
        let items = [1, 0, 2, 0, 3, 0, 4, 0];
        for length in [8u32, 14] {
            let d =
                [&(0x8000u16 | 0x145).to_le_bytes()[..], &length.to_le_bytes(), &0x81u16.to_le_bytes(), &7u32.to_le_bytes(), &head, &items].concat();
            let mut p = Props::default();
            Props::add(&mut p.own, &d, 2);
            let (size, found) = list(p.bytes(0x145).unwrap()).unwrap();
            assert_eq!((size, found.count()), (4, 2), "a length of {length}");
            assert_eq!(p.num(0x81), Some(7));
        }
    }

    #[test]
    fn what_a_shape_leaves_out_is_white_with_a_black_line() {
        let p = Props::default();
        assert_eq!((p.num(0x181), p.num(0x1c0), p.num(0x1cb)), (Some(0x00ff_ffff), Some(0), None));
    }

    #[test]
    fn damaged_records_end_quietly() {
        for d in [&[0u8; 3][..], &[0, 0, 0, 0xf0, 255, 255, 255, 255, 1], &[0x0f, 0, 2, 0xf0, 8, 0, 0, 0, 0x0f, 0, 3, 0xf0, 0, 0, 0, 0]] {
            assert!(Drawings::read(d, d).shapes.is_empty());
        }
    }
}
