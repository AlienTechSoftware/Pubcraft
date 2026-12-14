//! Ready-made looks for the galleries and for scripts: shadows, reflections, edges, turns in space
//! and looks of letters.

use crate::model::*;

/// How soft the shadows are whose colour is this.
const DARK: Rgba = [0, 0, 0, 102];
const GROUND: Rgba = [0, 0, 0, 64];

/// A shadow that lies on the ground, counted from the foot of its object.
const fn lying(high: f32, lean: f32, blur: f32) -> Shadow {
    let shape = ShadowShape { scale: [1.0, high], lean, from: [0.5, 1.0] };
    Shadow { shape: Some(shape), ..Shadow::of(GROUND, 0.0, 0.0, blur) }
}

const fn inside(dx: f32, dy: f32) -> Shadow {
    Shadow { inner: true, ..Shadow::of([0, 0, 0, 128], dx, dy, 5.0) }
}

/// Names and shadows: around, inside and in perspective.
pub const SHADOWS: [(&str, &[(&str, Shadow)]); 3] = [
    (
        "Outside",
        &[
            ("Below Right", Shadow::of(DARK, 3.0, 3.0, 4.0)),
            ("Below", Shadow::of(DARK, 0.0, 4.0, 5.0)),
            ("Below Left", Shadow::of(DARK, -3.0, 3.0, 4.0)),
            ("Right", Shadow::of(DARK, 4.0, 0.0, 5.0)),
            ("All Around", Shadow::of([0, 0, 0, 120], 0.0, 0.0, 8.0)),
            ("Left", Shadow::of(DARK, -4.0, 0.0, 5.0)),
            ("Above Right", Shadow::of(DARK, 3.0, -3.0, 4.0)),
            ("Above", Shadow::of(DARK, 0.0, -4.0, 5.0)),
            ("Above Left", Shadow::of(DARK, -3.0, -3.0, 4.0)),
            ("Hard", Shadow::of([0, 0, 0, 90], 4.0, 4.0, 0.0)),
            ("Far", Shadow::of([0, 0, 0, 70], 9.0, 9.0, 8.0)),
            ("Double", Shadow { second: Some(([0, 0, 0, 45], [8.0, 8.0])), ..Shadow::of([0, 0, 0, 90], 4.0, 4.0, 0.0) }),
        ],
    ),
    (
        "Inside",
        &[
            ("Inside Above Left", inside(3.0, 3.0)),
            ("Inside Above", inside(0.0, 4.0)),
            ("Inside Above Right", inside(-3.0, 3.0)),
            ("Inside Left", inside(4.0, 0.0)),
            ("Inside All Around", inside(0.0, 0.0)),
            ("Inside Right", inside(-4.0, 0.0)),
            ("Inside Below Left", inside(3.0, -3.0)),
            ("Inside Below", inside(0.0, -4.0)),
            ("Inside Below Right", inside(-3.0, -3.0)),
        ],
    ),
    (
        "On the Ground",
        &[
            ("Behind to the Left", lying(0.5, 1.0, 4.0)),
            ("Behind to the Right", lying(0.5, -1.0, 4.0)),
            (
                "Below, Apart",
                Shadow { shape: Some(ShadowShape { scale: [0.9, 0.12], lean: 0.0, from: [0.5, 1.0] }), ..Shadow::of(GROUND, 0.0, 18.0, 6.0) },
            ),
            ("In Front to the Left", lying(-0.4, 1.0, 4.0)),
            ("In Front to the Right", lying(-0.4, -1.0, 4.0)),
        ],
    ),
];

pub fn shadow(name: &str) -> Option<Shadow> {
    SHADOWS.iter().flat_map(|g| g.1).find(|s| s.0.eq_ignore_ascii_case(name)).map(|s| s.1)
}

/// Names, opacities where they begin, and reflections: three sizes at three distances.
pub const REFLECTIONS: [(&str, f32, Reflection); 9] = {
    const fn of(size: f32, distance: f32) -> Reflection {
        Reflection { size, distance, blur: 0.5 }
    }
    [
        ("Small, Touching", 0.5, of(0.35, 0.0)),
        ("Half, Touching", 0.5, of(0.55, 0.0)),
        ("Full, Touching", 0.5, of(0.9, 0.0)),
        ("Small, 4 pt Away", 0.5, of(0.35, 4.0)),
        ("Half, 4 pt Away", 0.5, of(0.55, 4.0)),
        ("Full, 4 pt Away", 0.5, of(0.9, 4.0)),
        ("Small, 8 pt Away", 0.5, of(0.35, 8.0)),
        ("Half, 8 pt Away", 0.5, of(0.55, 8.0)),
        ("Full, 8 pt Away", 0.5, of(0.9, 8.0)),
    ]
};

pub const SOFT_EDGES: [f32; 6] = [1.0, 2.5, 5.0, 10.0, 25.0, 50.0];
pub const GLOWS: [f32; 4] = [5.0, 8.0, 11.0, 18.0];
pub const DEPTHS: [f32; 5] = [0.0, 12.0, 36.0, 72.0, 144.0];

/// Names and turns: about the line across, about the line down, and how far away the eye is.
pub const TURNS: [(&str, [f32; 2], f32); 14] = [
    ("Corner, Left and Above", [30.0, 40.0], 0.0),
    ("Corner, Right and Above", [30.0, -40.0], 0.0),
    ("Corner, Left and Below", [-30.0, 40.0], 0.0),
    ("Corner, Right and Below", [-30.0, -40.0], 0.0),
    ("Slightly Left", [10.0, 20.0], 0.0),
    ("Slightly Right", [10.0, -20.0], 0.0),
    ("From Above", [35.0, 0.0], 0.0),
    ("From Below", [-35.0, 0.0], 0.0),
    ("Near, Left", [0.0, 35.0], 360.0),
    ("Near, Right", [0.0, -35.0], 360.0),
    ("Near, Lying Back", [45.0, 0.0], 360.0),
    ("Near, Leaning Forward", [-45.0, 0.0], 360.0),
    ("Near, Left and Above", [20.0, 35.0], 360.0),
    ("Near, Right and Above", [20.0, -35.0], 360.0),
];

pub fn turn(name: &str) -> Option<([f32; 2], f32)> {
    TURNS.iter().find(|t| t.0.eq_ignore_ascii_case(name)).map(|t| (t.1, t.2))
}

impl ObjectProps {
    /// Turned in space, with the body it already has.
    pub fn turn_in_space(&mut self, turn: [f32; 2], eye: f32) {
        let was = self.solid.unwrap_or(Solid { shade: 0.1, ..Solid::default() });
        self.solid = Some(Solid { turn, eye, vanish: [0.0; 2], ..was }).filter(|s| s.depth > 0.0 || s.turn != [0.0; 2]);
    }

    /// A body `depth` points deep. Seen straight on it goes back to the top right.
    pub fn deepen(&mut self, depth: f32) {
        let was = self.solid.unwrap_or(Solid { shade: 0.1, ..Solid::default() });
        let vanish = if was.turn == [0.0; 2] && was.vanish == [0.0; 2] { [100.0, -100.0] } else { was.vanish };
        self.solid = Some(Solid { depth, vanish, ..was }).filter(|s| s.depth > 0.0 || s.turn != [0.0; 2]);
    }
}

fn mix([r, g, b, a]: Rgba, to: u8, k: f32) -> Rgba {
    let [r, g, b] = [r, g, b].map(|v| (f32::from(v) + (f32::from(to) - f32::from(v)) * k) as u8);
    [r, g, b, a]
}

/// Looks for letters in the scheme's colours, with their names.
pub fn letters(p: &ColorPalette) -> Vec<(String, TextLook)> {
    const WHITE: Rgba = [255; 4];
    let soft = Shadow::of([0, 0, 0, 110], 1.5, 1.5, 2.0);
    let mut out = Vec::new();
    for (name, c) in [("Main", p.primary), ("Second", p.secondary), ("Accent", p.accent1)] {
        let (pale, dark) = (mix(c, 255, 0.55), mix(c, 0, 0.35));
        let blend = FillStyle::two_color(90.0, pale, c);
        out.push((
            format!("{name}, Blend and Shadow"),
            TextLook { fill: Some(blend), outline: Some((dark, 0.5)), shadow: Some(soft), ..Default::default() },
        ));
        out.push((format!("{name}, Outline Only"), TextLook { hollow: true, outline: Some((c, 1.0)), ..Default::default() }));
        out.push((
            format!("{name}, White and Glow"),
            TextLook {
                fill: Some(FillStyle::two_color(90.0, WHITE, WHITE)),
                outline: Some((c, 0.75)),
                glow: Some(Glow { color: mix(c, 255, 0.4), radius: 8.0 }),
                ..Default::default()
            },
        ));
        out.push((
            format!("{name}, Raised"),
            TextLook {
                fill: Some(FillStyle::two_color(90.0, c, c)),
                bevel: Some(Bevel { width: 2.0, height: 2.0, ..Bevel::of(BevelKind::Circle) }),
                shadow: Some(soft),
                ..Default::default()
            },
        ));
        out.push((
            format!("{name}, Reflected"),
            TextLook {
                fill: Some(FillStyle::two_color(90.0, c, dark)),
                reflection: Some((0.5, Reflection { size: 0.6, ..Default::default() })),
                ..Default::default()
            },
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_made_look_has_its_own_name() {
        let mut names: Vec<&str> = SHADOWS.iter().flat_map(|g| g.1).map(|s| s.0).collect();
        names.extend(TURNS.iter().map(|t| t.0));
        let mut once = names.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), names.len());
        assert!(shadow("below right").is_some_and(|s| s.dx > 0.0) && shadow("inside above").is_some_and(|s| s.inner) && turn("from above").is_some());
        assert_eq!(letters(&ColorSchemeId::ALL[0].palette()).len(), 15);
    }

    #[test]
    fn depth_and_turns_keep_each_other() {
        let mut p = ObjectProps::default();
        p.deepen(36.0);
        p.turn_in_space([10.0, 20.0], 0.0);
        assert_eq!(p.solid.map(|s| (s.depth, s.turn)), Some((36.0, [10.0, 20.0])));
        p.deepen(0.0);
        assert_eq!(p.solid.map(|s| s.turn), Some([10.0, 20.0]), "still turned");
        p.turn_in_space([0.0; 2], 0.0);
        assert_eq!(p.solid, None);
    }
}
