//! How far every pixel of a shape is from its edge.

/// Squared distances from each cell of a row to the nearest of its marked cells, and which that is.
fn nearest(row: &[f32], best: &mut [(f32, usize)], hull: &mut Vec<(usize, f32)>) {
    // The lower edge of the parabolas that stand on the marked cells.
    hull.clear();
    for (q, &f) in row.iter().enumerate().filter(|(_, f)| f.is_finite()) {
        let mut from = f32::NEG_INFINITY;
        while let Some(&(p, start)) = hull.last() {
            from = ((f + (q * q) as f32) - (row[p] + (p * p) as f32)) / (2.0 * (q - p) as f32);
            if from > start {
                break;
            }
            hull.pop();
            from = f32::NEG_INFINITY;
        }
        hull.push((q, from));
    }
    let mut k = 0;
    for (x, b) in best.iter_mut().enumerate() {
        while k + 1 < hull.len() && hull[k + 1].1 < x as f32 {
            k += 1;
        }
        *b = hull.get(k).map_or((f32::INFINITY, x), |&(p, _)| {
            let d = x as f32 - p as f32;
            (d * d + row[p], p)
        });
    }
}

/// For every pixel inside, how far across and down the nearest edge is.
pub fn to_edge(inside: &[bool], w: usize, h: usize) -> Vec<[f32; 2]> {
    let mut hull = Vec::new();
    let mut across = vec![(f32::INFINITY, 0usize); w * h];
    for y in 0..h {
        let row: Vec<f32> = inside[y * w..(y + 1) * w].iter().map(|i| if *i { f32::INFINITY } else { 0.0 }).collect();
        nearest(&row, &mut across[y * w..(y + 1) * w], &mut hull);
    }
    let mut out = vec![[0.0; 2]; w * h];
    let mut best = vec![(0.0, 0); h];
    for x in 0..w {
        let column: Vec<f32> = (0..h).map(|y| across[y * w + x].0).collect();
        nearest(&column, &mut best, &mut hull);
        for (y, (d, at)) in best.iter().enumerate() {
            if d.is_finite() {
                let ex = across[at * w + x].1 as f32;
                out[y * w + x] = [ex - x as f32, *at as f32 - y as f32];
            }
        }
    }
    out
}

/// How far every pixel is from what `cover` shows, or with `inside`, from what it does not.
pub fn field(cover: &[u8], w: usize, h: usize, inside: bool) -> Vec<f32> {
    let marked: Vec<bool> = cover.iter().map(|a| (*a > 127) == inside).collect();
    to_edge(&marked, w, h).iter().map(|[x, y]| x.hypot(*y)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_to_the_nearest_edge() {
        let (w, h) = (9, 7);
        let cover: Vec<u8> = (0..w * h).map(|i| if (2..7).contains(&(i % w)) && (2..5).contains(&(i / w)) { 255 } else { 0 }).collect();
        let (out, inn) = (field(&cover, w, h, false), field(&cover, w, h, true));
        assert_eq!(out[0], 8.0_f32.sqrt());
        assert_eq!((out[3 * w], out[3 * w + 4], inn[3 * w + 4], inn[2 * w + 2]), (2.0, 0.0, 2.0, 1.0));
        assert!(field(&[0; 4], 2, 2, false).iter().all(|d| *d == 0.0), "nothing to be far from");
    }
}
