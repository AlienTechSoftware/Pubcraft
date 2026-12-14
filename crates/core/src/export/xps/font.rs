//! One font as a file of its own, with the outlines of the glyphs in use only.

use std::collections::{BTreeMap, BTreeSet};

fn u16_at(d: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(*d.get(at..)?.first_chunk()?)))
}

fn u32_at(d: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_be_bytes(*d.get(at..)?.first_chunk()?)).ok()
}

/// Font `index` of a file that may hold several. `whole` keeps every outline.
pub(super) fn alone(file: &[u8], index: u32, used: &BTreeSet<u32>, whole: bool) -> Option<Vec<u8>> {
    /// What only helps to choose glyphs, and that is done; and a signature that no longer fits.
    const NOT_NEEDED: [&[u8; 4]; 8] = [b"DSIG", b"GSUB", b"GPOS", b"GDEF", b"BASE", b"kern", b"morx", b"hdmx"];
    let head = if file.starts_with(b"ttcf") { u32_at(file, 12 + 4 * usize::try_from(index).ok()?)? } else { 0 };
    let kind = file.get(head..head + 4)?;
    let mut tables: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
    for i in 0..u16_at(file, head + 4)? {
        let at = head + 12 + 16 * i;
        let tag: [u8; 4] = *file.get(at..)?.first_chunk()?;
        let from = u32_at(file, at + 8)?;
        let data = file.get(from..from.checked_add(u32_at(file, at + 12)?)?)?;
        if !NOT_NEEDED.contains(&&tag) {
            tables.insert(tag, data.to_vec());
        }
    }
    if !whole && tables.contains_key(b"glyf") {
        blank_others(&mut tables, used)?;
    }
    Some(put_together(kind, &mut tables))
}

/// Fills the outlines of all glyphs but `used`, and the ones they are made of, with nothing. They
/// keep their numbers and places, and nothing packs very small.
fn blank_others(tables: &mut BTreeMap<[u8; 4], Vec<u8>>, used: &BTreeSet<u32>) -> Option<()> {
    let wide = u16_at(tables.get(b"head")?, 50)? != 0;
    let count = u16_at(tables.get(b"maxp")?, 4)?;
    let loca = tables.get(b"loca")?;
    let place = |g: usize| if wide { u32_at(loca, 4 * g) } else { u16_at(loca, 2 * g).map(|v| v * 2) };
    let places: Vec<usize> = (0..=count).map(place).collect::<Option<_>>()?;
    let glyf = tables.get(b"glyf")?;
    let mut keep = vec![false; count];
    // The first stands for a letter the font does not have.
    let mut todo: Vec<usize> = used.iter().filter_map(|g| usize::try_from(*g).ok()).chain([0]).collect();
    while let Some(g) = todo.pop() {
        if g >= count || std::mem::replace(&mut keep[g], true) {
            continue;
        }
        let Some(d) = glyf.get(places[g]..places[g + 1]).filter(|d| u16_at(d, 0).is_some_and(|n| n >= 0x8000)) else { continue };
        let mut at = 10;
        while let (Some(flags), Some(part)) = (u16_at(d, at), u16_at(d, at + 2)) {
            todo.push(part);
            at += 4 + if flags & 1 != 0 { 4 } else { 2 };
            at += match flags {
                f if f & 0x08 != 0 => 2,
                f if f & 0x40 != 0 => 4,
                f if f & 0x80 != 0 => 8,
                _ => 0,
            };
            if flags & 0x20 == 0 {
                break;
            }
        }
    }
    let glyf = tables.get_mut(b"glyf")?;
    for g in (0..count).filter(|g| !keep[*g]) {
        if let Some(d) = glyf.get_mut(places[g]..places[g + 1]) {
            d.fill(0);
        }
    }
    Some(())
}

fn put_together(kind: &[u8], tables: &mut BTreeMap<[u8; 4], Vec<u8>>) -> Vec<u8> {
    let sum = |d: &[u8]| {
        d.chunks(4).fold(0u32, |s, c| {
            let mut four = [0; 4];
            four[..c.len()].copy_from_slice(c);
            s.wrapping_add(u32::from_be_bytes(four))
        })
    };
    // The whole file's sum is put here at the end.
    if let Some(d) = tables.get_mut(b"head").and_then(|h| h.get_mut(8..12)) {
        d.fill(0);
    }
    let n = tables.len();
    let biggest = n.max(1).ilog2();
    let range = 16usize << biggest;
    let mut out = kind.to_vec();
    for v in [n, range, biggest as usize, n * 16 - range.min(n * 16)] {
        out.extend((v as u16).to_be_bytes());
    }
    let mut at = 12 + 16 * n;
    let mut head = None;
    for (tag, d) in tables.iter() {
        if tag == b"head" {
            head = Some(at);
        }
        out.extend(tag);
        for v in [sum(d), at as u32, d.len() as u32] {
            out.extend(v.to_be_bytes());
        }
        at += d.len().next_multiple_of(4);
    }
    for d in tables.values() {
        out.extend(d);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let all = 0xb1b0_afba_u32.wrapping_sub(sum(&out));
    if let Some(d) = head.and_then(|h| out.get_mut(h + 8..h + 12)) {
        d.copy_from_slice(&all.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_keeps_the_letters_in_use() {
        let face = crate::layout::resolve_face("Liberation Serif", false, false);
        let font = |d: &[u8]| skrifa_glyphs(d);
        let (whole, used) = (face.data(), BTreeSet::from([40, 200]));
        let made = alone(whole, face.index(), &used, false).unwrap();
        let (before, after) = (font(whole), font(&made));
        assert_eq!(before.len(), after.len());
        for g in used {
            assert_eq!(before[g as usize], after[g as usize], "glyph {g}");
            assert!(before[g as usize].iter().any(|b| *b != 0));
        }
        assert!(after[41].iter().all(|b| *b == 0), "one that is not in use");
        assert_eq!(font(&alone(whole, face.index(), &BTreeSet::new(), true).unwrap()), before);
        for cut in [0, 11, 40, 400, 4000] {
            let _ = alone(&whole[..cut], 0, &BTreeSet::from([5]), false);
        }
    }

    /// The outline of each glyph of a font that stands alone.
    fn skrifa_glyphs(d: &[u8]) -> Vec<Vec<u8>> {
        let d = alone(d, 0, &BTreeSet::new(), true).unwrap();
        let table = |tag: &[u8; 4]| {
            (0..u16_at(&d, 4).unwrap()).map(|i| 12 + 16 * i).find(|at| d[*at..].starts_with(tag)).map(|at| {
                let from = u32_at(&d, at + 8).unwrap();
                &d[from..from + u32_at(&d, at + 12).unwrap()]
            })
        };
        let (head, loca, glyf) = (table(b"head").unwrap(), table(b"loca").unwrap(), table(b"glyf").unwrap());
        let place = |g| if u16_at(head, 50) == Some(0) { u16_at(loca, 2 * g).unwrap() * 2 } else { u32_at(loca, 4 * g).unwrap() };
        (0..u16_at(table(b"maxp").unwrap(), 4).unwrap()).map(|g| glyf[place(g)..place(g + 1)].to_vec()).collect()
    }
}
