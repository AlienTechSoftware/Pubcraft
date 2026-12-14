//! Two-colour patterns: small tiles, drawn from rules.

use kurbo::{BezPath, Rect, Shape as _};

use crate::props::PatternKind;

/// The side of a pattern's tile in points.
pub fn tile(kind: PatternKind) -> f32 {
    if kind.is_plain() { 8.0 } else { 6.0 }
}

/// The front colour's part of one tile.
pub fn paths(kind: PatternKind) -> BezPath {
    if kind.is_plain() { plain(kind) } else { dotted(kind) }
}

fn bar(p: &mut BezPath, r: Rect) {
    p.extend(r.path_elements(0.1));
}

/// The patterns drawn with smooth lines.
fn plain(kind: PatternKind) -> BezPath {
    let t = f64::from(tile(kind));
    let mut p = BezPath::new();
    let slant = |p: &mut BezPath, up: bool| {
        // One band through the tile, and the corners of its neighbours.
        for k in [-1.0, 0.0, 1.0] {
            let (d, w) = (k * t, 1.4);
            let pts = [(d - 1.0, -1.0), (d - 1.0 + w, -1.0), (d + t + 1.0 + w, t + 1.0), (d + t + 1.0, t + 1.0)];
            for (i, (x, y)) in pts.into_iter().enumerate() {
                let y = if up { t - y } else { y };
                if i == 0 { p.move_to((x, y)) } else { p.line_to((x, y)) }
            }
            p.close_path();
        }
    };
    match kind {
        PatternKind::Horizontal => bar(&mut p, Rect::new(0.0, 0.0, t, 1.0)),
        PatternKind::Vertical => bar(&mut p, Rect::new(0.0, 0.0, 1.0, t)),
        PatternKind::Grid => {
            bar(&mut p, Rect::new(0.0, 0.0, t, 0.8));
            bar(&mut p, Rect::new(0.0, 0.0, 0.8, t));
        }
        PatternKind::DiagonalUp => slant(&mut p, true),
        PatternKind::DiagonalDown => slant(&mut p, false),
        PatternKind::Trellis => {
            slant(&mut p, true);
            slant(&mut p, false);
        }
        PatternKind::Dots => {
            for (x, y) in [(t * 0.25, t * 0.25), (t * 0.75, t * 0.75)] {
                p.extend(kurbo::Circle::new((x, y), 1.1).path_elements(0.02));
            }
        }
        _ => {
            bar(&mut p, Rect::new(0.0, 0.0, t / 2.0, t / 2.0));
            bar(&mut p, Rect::new(t / 2.0, t / 2.0, t, t));
        }
    }
    p
}

/// Cells in a row of a tile drawn in squares.
const CELLS: i32 = 8;

fn dotted(kind: PatternKind) -> BezPath {
    let side = f64::from(tile(kind)) / f64::from(CELLS);
    let mut p = BezPath::new();
    for y in 0..CELLS {
        let mut x = 0;
        while x < CELLS {
            let start = x;
            while x < CELLS && inked(kind, x, y) {
                x += 1;
            }
            if x > start {
                let (a, b, top) = (f64::from(start) * side, f64::from(x) * side, f64::from(y) * side);
                bar(&mut p, Rect::new(a, top, b, top + side));
            }
            x += 1;
        }
    }
    p
}

/// Whether more than `share` of the cells, spread evenly, take in this one.
fn spread(share: f32, x: i32, y: i32) -> bool {
    // The order cells fill up in: each step goes as far from the others as it can.
    let (mut order, mut a, mut b) = (0, x ^ y, y);
    for _ in 0..3 {
        order = order << 2 | (a & 1) << 1 | (b & 1);
        (a, b) = (a >> 1, b >> 1);
    }
    (order as f32 + 0.5) / 64.0 < share
}

fn inked(kind: PatternKind, x: i32, y: i32) -> bool {
    use PatternKind as P;
    let (down, up) = ((x - y).rem_euclid(CELLS), (x + y).rem_euclid(CELLS));
    let odd = |v: i32| v.rem_euclid(2) == 1;
    match kind {
        P::Percent5 => spread(0.04, x, y),
        P::Percent10 => spread(0.1, x, y),
        P::Percent20 => spread(0.2, x, y),
        P::Percent25 => spread(0.25, x, y),
        P::Percent30 => spread(0.3, x, y),
        P::Percent40 => spread(0.4, x, y),
        P::Percent50 => spread(0.5, x, y),
        P::Percent60 => spread(0.6, x, y),
        P::Percent70 => spread(0.7, x, y),
        P::Percent75 => spread(0.75, x, y),
        P::Percent80 => spread(0.8, x, y),
        P::Percent90 => spread(0.9, x, y),
        P::LightHorizontal => y % 4 == 0,
        P::LightVertical => x % 4 == 0,
        P::LightDownward => down % 4 == 0,
        P::LightUpward => up % 4 == 0,
        P::NarrowHorizontal => y % 2 == 0,
        P::NarrowVertical => x % 2 == 0,
        P::DarkHorizontal => y % 4 < 2,
        P::DarkVertical => x % 4 < 2,
        P::DarkDownward => down % 4 < 2,
        P::DarkUpward => up % 4 < 2,
        P::WideDownward => down < 3,
        P::WideUpward => up < 3,
        P::DashedDownward => down % 4 == 0 && y < 4,
        P::DashedUpward => up % 4 == 0 && y < 4,
        P::DashedHorizontal => (y == 0 && x < 4) || (y == 4 && x >= 4),
        P::DashedVertical => (x == 0 && y < 4) || (x == 4 && y >= 4),
        P::SmallConfetti => (x * 5 + 3) % CELLS == y,
        P::LargeConfetti => [(0, 0), (3, 1), (6, 3), (1, 4), (4, 5), (7, 6)].iter().any(|&(a, b)| {
            let near = |v: i32, at: i32| (v - at).rem_euclid(CELLS) < 2;
            near(x, a) && near(y, b)
        }),
        P::SmallGrid => x % 4 == 0 || y % 4 == 0,
        P::LargeGrid => x == 0 || y == 0,
        P::DottedGrid => (x == 0 && !odd(y)) || (y == 0 && !odd(x)),
        P::SmallChecker => odd(x / 2 + y / 2),
        P::LargeChecker => odd(x / 4 + y / 4),
        P::OutlinedDiamond => down == 0 || up == 0,
        P::DottedDiamond => (down == 0 || up == 0) && !odd(x),
        P::SolidDiamond => (x - 4).abs() + (y - 4).abs() < 4,
        P::HorizontalBrick => y % 4 == 0 || x == if y < 4 { 0 } else { 4 },
        P::DiagonalBrick => up == 0 || (down == 0 && y < 4),
        P::Weave => (down == 0 && y % 4 != 3) || (up == 4 && y % 4 != 1) || (up == 0 && y < 3),
        P::Plaid => (y < 4 && odd(x + y)) || (y >= 4 && x < 4),
        P::Divot => (x == 1 && (1..4).contains(&y) && y != 2) || (x == 2 && y == 2) || (x == 6 && (y == 5 || y == 7)) || (x == 5 && y == 6),
        P::Shingle => up == 7 || (down == 4 && y >= 4 && x < 4),
        P::WovenTrellis => y % 2 == 0 || (x + y / 2 * 2) % 4 < 2,
        P::Sphere => {
            let (a, b) = if y < 4 { (x, y) } else { ((x + 4) % CELLS, y - 4) };
            !(matches!((a, b), (0, 0 | 3) | (3, 0)) || (b == 1 && (1..3).contains(&a))) && a < 5
        }
        P::ZigZag => y % 4 == if x % 8 < 4 { x % 4 } else { 3 - x % 4 },
        P::Wave => y % 4 == [1, 0, 0, 1, 2, 2, 2, 2][x as usize] && !(x == 5 && y % 4 == 2) || (x == 5 && y % 4 == 3),
        P::Horizontal | P::Vertical | P::DiagonalUp | P::DiagonalDown | P::Grid | P::Trellis | P::Dots | P::Checker => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(kind: PatternKind) -> f32 {
        (0..CELLS).flat_map(|y| (0..CELLS).map(move |x| (x, y))).filter(|&(x, y)| inked(kind, x, y)).count() as f32 / 64.0
    }

    #[test]
    fn every_pattern_draws_something_of_its_own() {
        let mut seen = std::collections::HashSet::new();
        for k in PatternKind::ALL {
            let p = paths(k);
            assert!(!p.elements().is_empty(), "{k:?}");
            let b = p.bounding_box();
            assert!(k.is_plain() || (b.x0 >= 0.0 && b.x1 <= f64::from(tile(k)) + 1e-6), "{k:?} stays in its tile");
            assert!(seen.insert(format!("{p:?}")), "{k:?} looks like another one");
        }
        assert_eq!(PatternKind::NAMED.len(), 48);
    }

    #[test]
    fn percentages_cover_that_much() {
        for (k, want) in [
            (PatternKind::Percent10, 0.1),
            (PatternKind::Percent25, 0.25),
            (PatternKind::Percent50, 0.5),
            (PatternKind::Percent75, 0.75),
            (PatternKind::Percent90, 0.9),
        ] {
            assert!((share(k) - want).abs() < 0.03, "{k:?} {}", share(k));
        }
    }
}
