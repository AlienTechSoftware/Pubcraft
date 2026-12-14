//! Textures to fill shapes with: paper, cloth, stone and wood, worked out from noise. Each repeats
//! without a seam, and is the same on every computer.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use image::{Rgba, RgbaImage};

use crate::props::{FillStyle, ImageBytes};

/// Pixels across and down, which are 3/4 point each.
const SIDE: u32 = 192;

pub const NAMES: [&str; 24] = [
    "Plain Paper",
    "Recycled Paper",
    "Wrapping Paper",
    "Parchment",
    "Rice Paper",
    "Newsprint",
    "Blue Tissue",
    "Pink Tissue",
    "Canvas",
    "Linen",
    "Denim",
    "Woven Straw",
    "Felt",
    "Purple Mesh",
    "White Marble",
    "Green Marble",
    "Brown Marble",
    "Granite",
    "Sand",
    "Cork",
    "Oak",
    "Walnut",
    "Pine",
    "Raindrops",
];

/// The texture of that name as a picture to repeat.
pub fn image(name: &str) -> Option<ImageBytes> {
    static MADE: [OnceLock<ImageBytes>; NAMES.len()] = [const { OnceLock::new() }; NAMES.len()];
    let i = NAMES.iter().position(|n| n.eq_ignore_ascii_case(name))?;
    Some(MADE[i].get_or_init(|| png(&draw(i))).clone())
}

pub fn fill(name: &str) -> Option<FillStyle> {
    image(name).map(|i| FillStyle::picture(i, true))
}

fn png(px: &RgbaImage) -> ImageBytes {
    let mut out = std::io::Cursor::new(Vec::new());
    // Nothing can fail when writing to memory.
    let _ = px.write_to(&mut out, image::ImageFormat::Png);
    ImageBytes::new(out.into_inner())
}

/// A number from 0 to 1 that belongs to a place.
fn chance(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = x.cast_unsigned().wrapping_mul(0x9e37_79b1) ^ y.cast_unsigned().wrapping_mul(0x85eb_ca77) ^ seed.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    ((h ^ h >> 15) >> 8) as f32 / 16_777_216.0
}

/// Smooth noise over the square from 0 to 1, with `across` by `down` waves, that meets itself at
/// the edges.
fn noise(u: f32, v: f32, [across, down]: [i32; 2], seed: u32) -> f32 {
    let (x, y) = (u * across as f32, v * down as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - x0), ease(y - y0));
    let at = |dx: i32, dy: i32| chance((x0 as i32 + dx).rem_euclid(across), (y0 as i32 + dy).rem_euclid(down), seed);
    let row = |dy| at(0, dy) + (at(1, dy) - at(0, dy)) * fx;
    row(0) + (row(1) - row(0)) * fy
}

/// Noise of several sizes over each other, from 0 to 1.
fn layers(u: f32, v: f32, [across, down]: [i32; 2], count: u32, seed: u32) -> f32 {
    let (mut sum, mut all) = (0.0, 0.0);
    for i in 0..count {
        let k = 0.5_f32.powi(i as i32);
        sum += noise(u, v, [across << i, down << i], seed + i) * k;
        all += k;
    }
    sum / all
}

type Color = [f32; 3];

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn lit(c: Color, k: f32) -> Color {
    c.map(|v| v * k)
}

/// Paper: a colour with clouds in it, grain, and fibres of another colour.
fn paper(p: [f32; 2], base: Color, clouds: f32, grain: f32, fibre: Option<(Color, f32)>, seed: u32) -> Color {
    let [u, v] = p;
    let k = 1.0 + (layers(u, v, [4, 4], 3, seed) - 0.5) * clouds + (layers(u, v, [48, 48], 2, seed + 9) - 0.5) * grain;
    let mut c = lit(base, k);
    if let Some((color, how_much)) = fibre {
        // Thin crooked lines where two noises are equal.
        let a = layers(u, v, [9, 9], 2, seed + 20);
        let line = 1.0 - ((a - 0.5).abs() * 60.0).min(1.0);
        let broken = noise(u, v, [17, 17], seed + 30);
        c = mix(c, color, line * ((broken - 0.45) * 4.0).clamp(0.0, 1.0) * how_much);
    }
    c
}

/// Threads over and under each other, `n` each way.
fn weave(u: f32, v: f32, n: i32, across: Color, down: Color, depth: f32, seed: u32) -> Color {
    let (x, y) = (u * n as f32, v * n as f32);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x.fract(), y.fract());
    let over = (ix + iy).rem_euclid(2) == 0;
    let (along, side, number, color) = if over { (fx, fy, iy, across) } else { (fy, fx, ix, down) };
    let round = (side * std::f32::consts::PI).sin().powf(0.6);
    let bend = (along * std::f32::consts::PI).sin();
    let own = 0.9 + 0.2 * chance(number, i32::from(over), seed);
    let rough = 0.94 + 0.12 * noise(u, v, [n * 3, n * 3], seed + 5);
    lit(color, (1.0 - depth + depth * round * (0.55 + 0.45 * bend)) * own * rough)
}

/// Veins through stone.
fn marble(u: f32, v: f32, stone: Color, vein: Color, cloud: Color, seed: u32) -> Color {
    let bend = layers(u, v, [3, 3], 5, seed);
    let wave = ((u + v + bend * 1.6) * TAU).sin().abs();
    let second = ((u * 2.0 - v + layers(u, v, [4, 4], 4, seed + 40) * 1.5) * TAU).sin().abs();
    let mut c = mix(stone, cloud, layers(u, v, [4, 4], 4, seed + 80) * 1.2 - 0.2);
    c = mix(c, vein, (1.0 - wave * 3.5).max(0.0) * 0.75);
    mix(c, vein, (1.0 - second * 8.0).max(0.0) * 0.45)
}

/// Boards seen along the grain.
fn wood(u: f32, v: f32, light: Color, dark: Color, rings: f32, seed: u32) -> Color {
    let bend = layers(u, v, [2, 3], 3, seed);
    let ring = ((v * rings + bend * 3.2) * TAU).sin() * 0.5 + 0.5;
    let fine = layers(u, v, [4, 96], 2, seed + 7);
    let pores = if noise(u, v, [12, 160], seed + 11) > 0.82 { 0.25 } else { 0.0 };
    let mut c = mix(light, dark, ring.powf(2.2) * 0.65 + (fine - 0.5) * 0.5);
    c = mix(c, lit(dark, 0.7), pores);
    c
}

fn draw(which: usize) -> RgbaImage {
    let mut out = RgbaImage::new(SIDE, SIDE);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let (u, v) = ((x as f32 + 0.5) / SIDE as f32, (y as f32 + 0.5) / SIDE as f32);
        let at = [u, v];
        let c: Color = match which {
            0 => paper(at, [250.0, 248.0, 242.0], 0.03, 0.05, None, 1),
            1 => paper(at, [226.0, 219.0, 203.0], 0.08, 0.10, Some(([120.0, 105.0, 90.0], 0.7)), 2),
            2 => {
                let c = paper(at, [196.0, 154.0, 108.0], 0.06, 0.06, Some(([160.0, 118.0, 76.0], 0.5)), 3);
                lit(c, 0.98 + 0.04 * (v * 24.0 * TAU).sin())
            }
            3 => {
                let stain = layers(u, v, [3, 3], 4, 4);
                mix([247.0, 234.0, 200.0], [214.0, 184.0, 132.0], (stain - 0.35) * 1.8)
            }
            4 => paper(at, [246.0, 243.0, 233.0], 0.05, 0.04, Some(([206.0, 198.0, 176.0], 1.0)), 5),
            5 => {
                let dot = chance(x.cast_signed(), y.cast_signed(), 6);
                let c = paper(at, [222.0, 221.0, 214.0], 0.05, 0.08, None, 6);
                lit(c, if dot > 0.96 { 0.8 } else { 1.0 })
            }
            6 | 7 => {
                let creases = layers(u, v, [5, 5], 4, if which == 6 { 7 } else { 8 });
                let fold = 1.0 - ((creases - 0.5).abs() * 14.0).min(1.0);
                let (a, b) = if which == 6 { ([196.0, 222.0, 240.0], [150.0, 192.0, 222.0]) } else { ([250.0, 214.0, 222.0], [234.0, 172.0, 188.0]) };
                mix(mix(a, b, creases), [255.0; 3], fold * 0.45)
            }
            8 => weave(u, v, 32, [226.0, 212.0, 180.0], [214.0, 198.0, 164.0], 0.45, 9),
            9 => weave(u, v, 64, [236.0, 231.0, 220.0], [222.0, 216.0, 203.0], 0.30, 10),
            10 => {
                // Twill: the threads step sideways from row to row.
                let n = 64.0;
                let slant = ((u + v) * n / 2.0 * TAU).sin() * 0.5 + 0.5;
                let thread = 0.85 + 0.3 * chance((u * n) as i32, 0, 11) + (noise(u, v, [64, 12], 12) - 0.5) * 0.25;
                lit(mix([52.0, 78.0, 122.0], [116.0, 146.0, 186.0], slant * 0.7), thread)
            }
            11 => weave(u, v, 8, [214.0, 176.0, 110.0], [188.0, 146.0, 82.0], 0.6, 13),
            12 => {
                let k = 0.8 + 0.4 * layers(u, v, [24, 24], 4, 14);
                lit([92.0, 128.0, 96.0], k)
            }
            13 => {
                let hole = (u * 24.0 * TAU).sin() * (v * 24.0 * TAU).sin();
                mix([206.0, 186.0, 224.0], [92.0, 62.0, 130.0], (hole + 0.35) * 1.5)
            }
            14 => marble(u, v, [248.0, 247.0, 245.0], [150.0, 152.0, 160.0], [226.0, 226.0, 228.0], 15),
            15 => marble(u, v, [34.0, 84.0, 62.0], [196.0, 222.0, 206.0], [18.0, 54.0, 42.0], 16),
            16 => marble(u, v, [146.0, 98.0, 66.0], [236.0, 214.0, 186.0], [104.0, 62.0, 40.0], 17),
            17 => {
                let grain = layers(u, v, [40, 40], 2, 18);
                let c = mix([196.0, 190.0, 188.0], [128.0, 122.0, 124.0], (noise(u, v, [30, 30], 19) - 0.4) * 5.0);
                let c = if grain > 0.66 { [58.0, 56.0, 60.0] } else { c };
                if noise(u, v, [36, 36], 20) > 0.82 { [232.0, 212.0, 202.0] } else { c }
            }
            18 => {
                let k = 0.82 + 0.3 * chance(x.cast_signed(), y.cast_signed(), 21) + (layers(u, v, [5, 5], 3, 22) - 0.5) * 0.12;
                lit([226.0, 200.0, 156.0], k)
            }
            19 => {
                let c = mix([206.0, 160.0, 104.0], [176.0, 126.0, 74.0], layers(u, v, [20, 20], 3, 23));
                let bit = noise(u, v, [26, 26], 24);
                if bit > 0.78 { lit(c, 0.62) } else { lit(c, 0.92 + 0.2 * chance(x.cast_signed(), y.cast_signed(), 25)) }
            }
            20 => wood(u, v, [222.0, 182.0, 126.0], [172.0, 122.0, 70.0], 4.0, 26),
            21 => wood(u, v, [132.0, 88.0, 56.0], [68.0, 42.0, 26.0], 5.0, 27),
            22 => wood(u, v, [242.0, 212.0, 160.0], [208.0, 158.0, 98.0], 3.0, 28),
            _ => drops(u, v),
        };
        *p = Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255]);
    }
    out
}

/// Drops of water on something blue.
fn drops(u: f32, v: f32) -> Color {
    const CELLS: i32 = 9;
    let ground = mix([150.0, 190.0, 214.0], [112.0, 160.0, 192.0], layers(u, v, [3, 3], 3, 30));
    let (x, y) = (u * CELLS as f32, v * CELLS as f32);
    let mut c = ground;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cell = [x.floor() as i32 + dx, y.floor() as i32 + dy];
            let own = |seed| chance(cell[0].rem_euclid(CELLS), cell[1].rem_euclid(CELLS), seed);
            let size = 0.12 + 0.34 * own(31);
            let at = [cell[0] as f32 + 0.5 + (own(32) - 0.5) * 0.5 - x, cell[1] as f32 + 0.5 + (own(33) - 0.5) * 0.5 - y];
            let far = at[0].hypot(at[1]) / size;
            if far < 1.0 {
                // Bright at the bottom, where the light comes out, with a spot where it goes in.
                let slope = -at[1] / size;
                c = lit(ground, 1.0 + slope * 0.28 - far.powi(6) * 0.25);
                let spot = (at[0] - size * 0.3).hypot(at[1] - size * 0.4) / size;
                c = mix(c, [255.0; 3], (1.0 - spot * 4.0) * 1.5);
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_texture_is_its_own_and_meets_itself_at_the_edges() {
        let all: Vec<RgbaImage> = (0..NAMES.len()).map(draw).collect();
        for (i, px) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|o| o != px), "{}", NAMES[i]);
            // A step over the edge is no bigger than the steps beside it.
            let step = |a: u32, b: u32| -> f32 {
                let diff = |p: &Rgba<u8>, q: &Rgba<u8>| (0..3).map(|k| f32::from(p.0[k].abs_diff(q.0[k]))).sum::<f32>();
                (0..SIDE).map(|y| diff(px.get_pixel(a, y), px.get_pixel(b, y)) + diff(px.get_pixel(y, a), px.get_pixel(y, b))).sum::<f32>()
                    / SIDE as f32
            };
            let usual = (0..SIDE - 1).map(|x| step(x, x + 1)).fold(0.0, f32::max);
            assert!(step(SIDE - 1, 0) <= usual * 1.3 + 4.0, "{} has a seam: {} beside {usual}", NAMES[i], step(SIDE - 1, 0));
        }
    }

    #[test]
    fn textures_are_found_by_name() {
        assert!(matches!(fill("canvas"), Some(FillStyle::Picture { tile: true, .. })));
        assert_eq!(image("Oak").unwrap().key(), image("oak").unwrap().key(), "made once");
        assert!(image("Glass").is_none());
    }
}
