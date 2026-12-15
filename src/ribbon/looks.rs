//! The menus for fills, outlines and effects, of objects and of letters.

use std::sync::Arc;

use egui::{Ui, vec2};
use pubcraft_core::looks;
use pubcraft_core::model::*;
use pubcraft_core::textures;

use super::format::{fill_of, line_of};
use crate::app::App;
use crate::files::Purpose;
use crate::lang::{tr, trf};
use crate::widgets as w;

/// The menus in the effects menu.
const EFFECTS: [&str; 7] = ["Shadow", "Reflection", "Glow", "Soft Edges", "Bevel", "3-D Rotation", "3-D Depth"];

fn pale(c: Rgba) -> Rgba {
    [0, 1, 2, 3].map(|i| if i == 3 { 255 } else { c[i] / 4 + 191 })
}

/// Gradients from colour `c`, with their names.
fn gradients(c: Rgba, p: &ColorPalette) -> Vec<(String, FillStyle)> {
    let pale = pale(c);
    let two = |a, b| vec![GradientStop { at: 0.0, color: a }, GradientStop { at: 1.0, color: b }];
    let mut all: Vec<(String, FillStyle)> =
        [0.0, 45.0, 90.0, 135.0].map(|a| (trf("Linear {n}\u{b0}", &[("n", &a)]), FillStyle::two_color(a, pale, c))).into();
    all.push(("Linear to the scheme's second colour".into(), FillStyle::two_color(90.0, c, p.secondary)));
    let middle = vec![GradientStop { at: 0.0, color: c }, GradientStop { at: 0.5, color: pale }, GradientStop { at: 1.0, color: c }];
    all.push(("Towards the middle".into(), FillStyle::Linear { angle: 90.0, stops: middle }));
    all.push(("From the centre".into(), FillStyle::radial(two(pale, c))));
    all.push(("To the centre".into(), FillStyle::radial(two(c, pale))));
    for (name, from) in
        [("top left corner", [0.0, 0.0]), ("top right corner", [1.0, 0.0]), ("bottom left corner", [0.0, 1.0]), ("bottom right corner", [1.0, 1.0])]
    {
        all.push((format!("Round from the {name}"), FillStyle::Radial { stops: two(pale, c), from }));
        all.push((format!("Square from the {name}"), FillStyle::Rectangular { stops: two(pale, c), from }));
    }
    all.push(("Square from the middle".into(), FillStyle::Rectangular { stops: two(pale, c), from: [0.5; 2] }));
    all.push(("Square to the middle".into(), FillStyle::Rectangular { stops: two(c, pale), from: [0.5; 2] }));
    all
}

pub(super) fn shade(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f32, unit: &str) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized(vec2(64.0, 18.0), egui::Label::new(tr(label)));
        w::number(ui, v, range, speed, unit, usize::from(speed < 1.0))
    })
    .inner
}

/// A button for any colour.
fn any_color(ui: &mut Ui, label: &str, c: &mut Rgba) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized(vec2(64.0, 18.0), egui::Label::new(tr(label)));
        let mut now = w::color(*c);
        let changed = ui.color_edit_button_srgba(&mut now).changed();
        if changed {
            *c = now.to_srgba_unmultiplied();
        }
        changed
    })
    .inner
}

impl App {
    pub(super) fn first(&self) -> Option<PubObject> {
        self.s.selected_objects().next().cloned()
    }

    pub fn pattern_tiles(&mut self, ui: &mut Ui, fore: Rgba) -> Option<FillStyle> {
        self.fill_tiles(ui, 12, fore, PatternKind::ALL.map(|kind| (kind.label().to_owned(), FillStyle::Pattern { kind, fore, back: [255; 4] })))
    }

    pub fn texture_tiles(&mut self, ui: &mut Ui) -> Option<FillStyle> {
        self.fill_tiles(ui, 8, [255; 4], textures::NAMES.iter().filter_map(|n| Some(((*n).to_owned(), textures::fill(n)?))))
    }

    /// Rows of `across` fills to pick from.
    fn fill_tiles(&mut self, ui: &mut Ui, across: usize, c: Rgba, all: impl IntoIterator<Item = (String, FillStyle)>) -> Option<FillStyle> {
        let mut out = None;
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        let all: Vec<(String, FillStyle)> = all.into_iter().collect();
        for row in all.chunks(across) {
            ui.horizontal(|ui| {
                for (name, f) in row {
                    if self.fill_tile(ui, &format!("fill {name}"), c, name, f) {
                        out = Some(f.clone());
                    }
                }
            });
        }
        if out.is_some() {
            ui.close();
        }
        out
    }

    fn fill_tile(&mut self, ui: &mut Ui, key: &str, c: Rgba, tip: &str, f: &FillStyle) -> bool {
        self.look_tile(ui, vec2(34.0, 34.0), key, u64::from(u32::from_le_bytes(c)), (tip, false), || {
            let mut o = pubcraft_core::blocks::rectangle([0.0, 0.0, 24.0, 24.0], c, [150, 150, 150, 255], 0.5);
            if let PubObjectKind::Shape(s) = &mut o.kind {
                s.style.fill = Some(f.clone());
            }
            vec![o]
        })
    }

    /// A button with a picture of the object `make` gives. `tip` says what it is, and whether it is
    /// chosen.
    fn look_tile(
        &mut self,
        ui: &mut Ui,
        size: egui::Vec2,
        key: &str,
        version: u64,
        tip: (&str, bool),
        make: impl FnOnce() -> Vec<PubObject>,
    ) -> bool {
        let t = self.theme;
        w::tile(ui, &t, size, "", tip.0, tip.1, |ui, r| self.pics.objects(ui, r, key, version, make)).clicked()
    }

    /// Tiles of the sample shape with the looks `set` gives it. What was picked.
    fn prop_tiles<T: Clone>(
        &mut self,
        ui: &mut Ui,
        across: usize,
        kind: &str,
        all: &[(String, bool, T)],
        set: impl Fn(&mut PubObject, &T),
    ) -> Option<T> {
        let c = self.s.doc.palette().primary;
        let mut out = None;
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        for row in all.chunks(across) {
            ui.horizontal(|ui| {
                for (name, on, v) in row {
                    let hit = self.look_tile(ui, vec2(54.0, 46.0), &format!("{kind} {name}"), u64::from(u32::from_le_bytes(c)), (name, *on), || {
                        // The room around the sample is for what its effect adds.
                        let room = pubcraft_core::blocks::rectangle([0.0, 0.0, 64.0, 54.0], [0; 4], [0; 4], 0.0);
                        let mut o = pubcraft_core::blocks::rectangle([14.0, 13.0, 36.0, 24.0], c, [0; 4], 0.0);
                        set(&mut o, v);
                        vec![room, o]
                    });
                    if hit {
                        out = Some(v.clone());
                    }
                }
            });
        }
        out
    }

    pub fn fill_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let p = self.s.doc.palette();
        let first = self.first();
        let now = first.as_ref().and_then(fill_of);
        if let Some(c) = w::colors(ui, &t, &p, now, Some("No Fill")) {
            self.fill_color(c);
        }
        let c = now.filter(|c| c[3] > 0).unwrap_or(p.primary);
        let mut pick = None;
        ui.menu_button(tr("Gradients"), |ui| pick = self.fill_tiles(ui, 6, c, gradients(c, &p)));
        ui.menu_button(tr("Patterns"), |ui| pick = self.pattern_tiles(ui, c).or(pick.take()));
        ui.menu_button(tr("Textures"), |ui| pick = self.texture_tiles(ui).or(pick.take()));
        if pick.is_some() {
            self.fill_with(pick);
        }
        if w::item(ui, "Picture...") {
            self.ask_file(Purpose::FillPicture);
            ui.close();
        }
        let style = first.as_ref().and_then(|o| match &o.kind {
            PubObjectKind::Shape(s) => s.style.fill.clone(),
            PubObjectKind::WordArt(w) => w.style.fill.clone(),
            _ => o.props.fill.clone(),
        });
        match style {
            Some(FillStyle::Picture { image, tile, cover, opacity }) => {
                let mut k = (1.0 - opacity) * 100.0;
                if shade(ui, "Transparency", &mut k, 0.0..=100.0, 1.0, "%") {
                    self.fill_with(Some(FillStyle::Picture { image: image.clone(), tile, cover, opacity: 1.0 - k / 100.0 }));
                }
                if w::check(ui, "Repeat the Picture", tile) {
                    self.fill_with(Some(FillStyle::Picture { image: image.clone(), tile: !tile, cover, opacity }));
                }
                if !tile && w::check(ui, "Keep Its Proportions", cover) {
                    self.fill_with(Some(FillStyle::Picture { image, tile, cover: !cover, opacity }));
                }
            }
            Some(FillStyle::Linear { mut angle, stops }) => {
                if shade(ui, "Angle", &mut angle, 0.0..=359.0, 1.0, "\u{b0}") {
                    self.fill_with(Some(FillStyle::Linear { angle, stops }));
                }
            }
            Some(FillStyle::Pattern { kind, mut fore, mut back }) => {
                if any_color(ui, "Lines", &mut fore) | any_color(ui, "Behind", &mut back) {
                    self.fill_with(Some(FillStyle::Pattern { kind, fore, back }));
                }
            }
            Some(_) => {}
            None => {
                if let Some(mut k) = now.filter(|c| c[3] > 0).map(|c| 100.0 - f32::from(c[3]) / 2.55)
                    && shade(ui, "Transparency", &mut k, 0.0..=100.0, 1.0, "%")
                {
                    let mut c = c;
                    c[3] = ((100.0 - k) * 2.55).round() as u8;
                    self.fill_color(c);
                }
            }
        }
    }

    pub fn outline_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let p = self.s.doc.palette();
        let first = self.first();
        let now = first.as_ref().and_then(line_of);
        if let Some(c) = w::colors(ui, &t, &p, now.map(|n| n.0), Some("No Outline")) {
            self.outline(Some(c), None, None);
        }
        ui.horizontal(|ui| {
            ui.label(tr("Width"));
            let mut v = now.map_or(0.0, |n| n.1);
            if w::number(ui, &mut v, 0.0..=100.0, 0.1, " pt", 2) {
                self.outline(None, Some(v), None);
            }
            for v in [0.5, 1.0, 2.0, 4.0] {
                if ui.small_button(format!("{v}")).clicked() {
                    self.outline(None, Some(v), None);
                }
            }
        });
        let line = first.as_ref().map(|o| o.props.line).unwrap_or_default();
        ui.menu_button(tr("Dashes"), |ui| {
            for d in DashKind::ALL {
                if w::item(ui, d.label()) {
                    self.outline(None, None, Some(d));
                }
            }
        });
        ui.menu_button(tr("Lines"), |ui| {
            for k in Compound::ALL {
                if w::check(ui, k.label(), line.compound == k) {
                    self.s.update("Lines", |o| o.props.line.compound = k);
                    // Too thin, all kinds look the same.
                    if k != Compound::Single && now.is_some_and(|n| n.1 < 3.0) {
                        self.outline(None, Some(if k == Compound::Triple { 6.0 } else { 4.5 }), None);
                    }
                }
            }
        });
        ui.menu_button(tr("Corners"), |ui| {
            for k in LineJoin::ALL {
                if w::check(ui, k.label(), line.join == k) {
                    self.s.update("Corners", |o| o.props.line.join = k);
                }
            }
        });
        ui.menu_button(tr("Ends of Lines and Dashes"), |ui| {
            for k in LineCap::ALL {
                if w::check(ui, k.label(), line.cap == k) {
                    self.s.update("Ends of Lines", |o| o.props.line.cap = k);
                }
            }
        });
        if let Some(PubObjectKind::Shape(s)) = first.as_ref().map(|o| &o.kind) {
            self.arrow_menus(ui, &s.style);
        }
        let border = first.as_ref().and_then(|o| o.props.border_art.as_ref());
        ui.menu_button(tr("Border Art"), |ui| self.border_items(ui, border));
    }

    fn arrow_menus(&mut self, ui: &mut Ui, s: &ShapeStyle) {
        for (name, end, now, size) in
            [("Arrow at the Start", false, s.arrow_start, s.start_size), ("Arrow at the End", true, s.arrow_end, s.end_size)]
        {
            ui.menu_button(tr(name), |ui| {
                let mut set = |kind: ArrowHead, size: HeadSize| {
                    self.s.update("Arrows", |o| {
                        if let PubObjectKind::Shape(s) = &mut o.kind {
                            let s = &mut s.style;
                            *(if end { &mut s.arrow_end } else { &mut s.arrow_start }) = kind;
                            *(if end { &mut s.end_size } else { &mut s.start_size }) = size;
                        }
                    });
                };
                for a in ArrowHead::ALL {
                    if w::check(ui, a.label(), a == now) {
                        set(a, size);
                    }
                }
                ui.separator();
                for (label, long) in [("Width", false), ("Length", true)] {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(46.0, 18.0), egui::Label::new(tr(label)));
                        for e in Extent::ALL {
                            if w::check(ui, e.label(), e == if long { size.length } else { size.width }) {
                                set(now, if long { HeadSize { length: e, ..size } } else { HeadSize { width: e, ..size } });
                            }
                        }
                    });
                }
            });
        }
    }

    /// Borders to pick from, and the settings of the one there is.
    fn border_items(&mut self, ui: &mut Ui, now: Option<&BorderArt>) {
        let t = self.theme;
        let c = self.s.doc.palette().primary;
        for row in BorderArt::GALLERY.chunks(8) {
            ui.horizontal(|ui| {
                for (name, shape) in row {
                    let on = now.is_some_and(|b| b.pictures.is_none() && b.shape == *shape);
                    let hit = w::tile(ui, &t, vec2(44.0, 36.0), "", name, on, |ui, r| {
                        if BorderArt::is_design(shape) {
                            self.border_picture(ui, r, shape);
                        } else {
                            self.shape_picture(ui, r, shape);
                        }
                    });
                    if hit.clicked() {
                        let (size, color) = now.map_or((12.0, c), |b| (b.size, b.color));
                        self.s.update("Border Art", |o| {
                            o.props.border_art = Some(BorderArt { shape: (*shape).to_owned(), size, color, ..BorderArt::default() })
                        });
                    }
                }
            });
        }
        if w::item(ui, "From a Picture...") {
            self.ask_file(Purpose::BorderPicture);
            ui.close();
        }
        if let Some(b) = now {
            let mut b = b.clone();
            let mut changed = shade(ui, "Size", &mut b.size, 2.0..=250.0, 0.5, " pt");
            changed |= any_color(ui, "Colour", &mut b.color);
            if let Some(p) = &mut b.pictures {
                if w::check(ui, "Stretch to Fit", p.stretch) {
                    (p.stretch, changed) = (!p.stretch, true);
                }
                if w::check(ui, "In One Colour", p.tinted) {
                    (p.tinted, changed) = (!p.tinted, true);
                }
            }
            if changed {
                self.s.update("Border Art", |o| o.props.border_art = Some(b.clone()));
            }
        }
        if w::item(ui, "No Border Art") {
            self.s.update("Border Art", |o| o.props.border_art = None);
        }
    }

    fn border_picture(&mut self, ui: &Ui, r: egui::Rect, shape: &str) {
        let dark = self.theme.dark;
        self.pics.objects(ui, r, &format!("border {shape} {dark}"), 0, || {
            let ink = if dark { [230, 230, 230, 255] } else { [50, 54, 60, 255] };
            let mut o = pubcraft_core::blocks::rectangle([0.0, 0.0, 42.0, 34.0], [0; 4], [0; 4], 0.0);
            o.props.border_art = Some(BorderArt { shape: shape.to_owned(), size: 10.5, color: ink, ..BorderArt::default() });
            vec![o]
        });
    }

    fn shadow_menu(&mut self, ui: &mut Ui, now: Option<Shadow>) -> Option<Option<Shadow>> {
        let mut out = None;
        if w::check(ui, "No Shadow", now.is_none()) {
            out = Some(None);
        }
        let t = self.theme;
        for (title, all) in looks::SHADOWS {
            w::heading(ui, &t, title);
            let all: Vec<_> = all.iter().map(|(n, s)| ((*n).to_owned(), now == Some(*s), *s)).collect();
            if let Some(s) = self.prop_tiles(ui, 9, "shadow", &all, |o, s| o.props.shadow = Some(*s)) {
                out = Some(Some(s));
            }
        }
        if let Some(mut s) = now {
            ui.separator();
            let mut changed = shade(ui, "Across", &mut s.dx, -100.0..=100.0, 0.25, " pt");
            changed |= shade(ui, "Down", &mut s.dy, -100.0..=100.0, 0.25, " pt");
            changed |= shade(ui, "Blur", &mut s.blur, 0.0..=100.0, 0.25, " pt");
            if let Some(b) = &mut s.shape {
                changed |= shade(ui, "Lean", &mut b.lean, -5.0..=5.0, 0.05, "");
                changed |= shade(ui, "Height", &mut b.scale[1], -3.0..=3.0, 0.05, "");
            }
            changed |= any_color(ui, "Colour", &mut s.color);
            if changed {
                out = Some(Some(s));
            }
        }
        out
    }

    fn reflection_menu(&mut self, ui: &mut Ui, now: Option<(f32, Reflection)>) -> Option<Option<(f32, Reflection)>> {
        let mut out = None;
        if w::check(ui, "No Reflection", now.is_none()) {
            out = Some(None);
        }
        let all = looks::REFLECTIONS.map(|(n, k, r)| (n.to_owned(), now == Some((k, r)), (k, r)));
        if let Some(r) = self.prop_tiles(ui, 3, "mirror", &all, |o, r| (o.props.reflection, o.props.reflection_fade) = (r.0, Some(r.1))) {
            out = Some(Some(r));
        }
        if let Some((k, mut r)) = now {
            let (mut clear, mut size) = ((1.0 - k) * 100.0, r.size * 100.0);
            let mut changed = shade(ui, "Transparency", &mut clear, 0.0..=100.0, 1.0, "%");
            changed |= shade(ui, "Size", &mut size, 1.0..=100.0, 1.0, "%");
            changed |= shade(ui, "Distance", &mut r.distance, 0.0..=100.0, 0.5, " pt");
            changed |= shade(ui, "Blur", &mut r.blur, 0.0..=50.0, 0.5, " pt");
            if changed {
                out = Some(Some((1.0 - clear / 100.0, Reflection { size: size / 100.0, ..r })));
            }
        }
        out
    }

    fn glow_menu(&mut self, ui: &mut Ui, now: Option<Glow>) -> Option<Option<Glow>> {
        let p = self.s.doc.palette();
        let mut out = None;
        if w::check(ui, "No Glow", now.is_none()) {
            out = Some(None);
        }
        let colors = [("Main", p.primary), ("Second", p.secondary), ("Accent 1", p.accent1), ("Accent 2", p.accent2), ("Accent 3", p.accent3)];
        let all: Vec<_> = looks::GLOWS
            .iter()
            .flat_map(|radius| colors.map(|(n, [r, g, b, _])| (format!("{}, {radius} pt", tr(n)), Glow { color: [r, g, b, 153], radius: *radius })))
            .map(|(n, g)| (n, now == Some(g), g))
            .collect();
        if let Some(g) = self.prop_tiles(ui, colors.len(), "glow", &all, |o, g| o.props.glow = Some(*g)) {
            out = Some(Some(g));
        }
        if let Some(mut g) = now {
            let changed = shade(ui, "Size", &mut g.radius, 0.0..=100.0, 0.5, " pt");
            if any_color(ui, "Colour", &mut g.color) | changed {
                out = Some(Some(g));
            }
        }
        out
    }

    fn bevel_menu(&mut self, ui: &mut Ui, now: Option<Bevel>) -> Option<Option<Bevel>> {
        let mut out = None;
        if w::check(ui, "No Bevel", now.is_none()) {
            out = Some(None);
        }
        let size = now.map_or([6.0; 2], |b| [b.width, b.height]);
        let all = BevelKind::ALL.map(|k| (k.label().to_owned(), now.is_some_and(|b| b.kind == k), k));
        if let Some(kind) = self.prop_tiles(ui, 4, "bevel", &all, |o, k| o.props.bevel = Some(Bevel::of(*k))) {
            out = Some(Some(Bevel { kind, width: size[0], height: size[1] }));
        }
        if let Some(mut b) = now {
            let changed = shade(ui, "Width", &mut b.width, 0.0..=200.0, 0.5, " pt");
            if shade(ui, "Height", &mut b.height, 0.0..=200.0, 0.5, " pt") | changed {
                out = Some(Some(b));
            }
        }
        out
    }

    fn turn_menu(&mut self, ui: &mut Ui, now: Option<Solid>) {
        if w::check(ui, "No Rotation", now.is_none_or(|s| s.turn == [0.0; 2])) {
            self.s.update("3-D Rotation", |o| o.props.turn_in_space([0.0; 2], 700.0));
        }
        let all = looks::TURNS.map(|(n, turn, eye)| (n.to_owned(), now.is_some_and(|s| (s.turn, s.eye) == (turn, eye)), (turn, eye)));
        let sample = |o: &mut PubObject, v: &([f32; 2], f32)| {
            o.props.deepen(10.0);
            o.props.turn_in_space(v.0, if v.1 > 0.0 { 60.0 } else { 0.0 });
        };
        if let Some((turn, eye)) = self.prop_tiles(ui, 6, "turn", &all, sample) {
            self.s.update("3-D Rotation", |o| o.props.turn_in_space(turn, eye));
        }
        let was = now.unwrap_or_default();
        let mut turn = was.turn;
        let changed = shade(ui, "Back", &mut turn[0], -180.0..=180.0, 1.0, "\u{b0}");
        if shade(ui, "Sideways", &mut turn[1], -180.0..=180.0, 1.0, "\u{b0}") | changed {
            let eye = if now.is_some() { was.eye } else { 0.0 };
            self.s.update("3-D Rotation", |o| o.props.turn_in_space(turn, eye));
        }
    }

    fn depth_menu(&mut self, ui: &mut Ui, now: Option<Solid>) {
        let was = now.unwrap_or_default();
        for d in looks::DEPTHS {
            if w::check(ui, &if d > 0.0 { format!("{d} pt") } else { tr("No Depth").to_owned() }, (was.depth - d).abs() < 0.01) {
                self.s.update("3-D Depth", |o| o.props.deepen(d));
            }
        }
        let mut depth = was.depth;
        if shade(ui, "Depth", &mut depth, 0.0..=5000.0, 1.0, " pt") {
            self.s.update("3-D Depth", |o| o.props.deepen(depth));
        }
        if was.depth > 0.0 {
            let first = self.first();
            let mut c = was.color.or(first.as_ref().and_then(fill_of)).unwrap_or([128, 128, 128, 255]);
            if any_color(ui, "Colour", &mut c) {
                self.s.update("3-D Colour", |o| o.props.solid.iter_mut().for_each(|s| s.color = Some(c)));
            }
            if was.turn == [0.0; 2] {
                ui.label(tr("Goes back towards"));
                ui.horizontal(|ui| {
                    for (name, to) in
                        [("Up left", [-100.0, -100.0]), ("Up right", [100.0, -100.0]), ("Down left", [-100.0, 100.0]), ("Down right", [100.0, 100.0])]
                    {
                        if w::check(ui, name, was.vanish == to) {
                            self.s.update("3-D Direction", |o| o.props.solid.iter_mut().for_each(|s| s.vanish = to));
                        }
                    }
                });
            }
        }
    }

    /// One of the menus in the effects menu.
    fn effect(&mut self, ui: &mut Ui, name: &str, o: &PubObject) {
        match name {
            "Shadow" => {
                if let Some(s) = self.shadow_menu(ui, o.props.shadow) {
                    self.s.update("Shadow", |o| (o.props.shadow, o.shadow) = (s, false));
                }
            }
            "Reflection" => {
                let now = (o.props.reflection > 0.0).then(|| (o.props.reflection, o.props.reflection_fade.unwrap_or_default()));
                if let Some(r) = self.reflection_menu(ui, now) {
                    self.s.update("Reflection", |o| (o.props.reflection, o.props.reflection_fade) = r.map_or((0.0, None), |r| (r.0, Some(r.1))));
                }
            }
            "Glow" => {
                if let Some(g) = self.glow_menu(ui, o.props.glow) {
                    self.s.update("Glow", |o| o.props.glow = g);
                }
            }
            "Soft Edges" => {
                if w::check(ui, "No Soft Edges", o.props.soft_edge <= 0.0) {
                    self.s.update("Soft Edges", |o| o.props.soft_edge = 0.0);
                }
                for v in looks::SOFT_EDGES {
                    if w::check(ui, &format!("{v} pt"), (o.props.soft_edge - v).abs() < 0.01) {
                        self.s.update("Soft Edges", |o| o.props.soft_edge = v);
                    }
                }
                let mut v = o.props.soft_edge;
                if shade(ui, "Size", &mut v, 0.0..=100.0, 0.5, " pt") {
                    self.s.update("Soft Edges", |o| o.props.soft_edge = v);
                }
            }
            "Bevel" => {
                if let Some(b) = self.bevel_menu(ui, o.props.bevel) {
                    self.s.update("Bevel", |o| o.props.bevel = b);
                }
            }
            "3-D Rotation" => self.turn_menu(ui, o.props.solid),
            _ => self.depth_menu(ui, o.props.solid),
        }
    }

    /// The menu `--scene menu=` asks for, in a window of its own.
    pub fn show_posed_menu(&mut self, ctx: &egui::Context) {
        let Some(name) = self.posed_menu.clone() else { return };
        let frame = egui::Frame::popup(&ctx.global_style());
        egui::Area::new(egui::Id::unique("posed menu")).order(egui::Order::Foreground).fixed_pos([60.0, 150.0]).show(ctx, |ui| {
            frame.show(ui, |ui| {
                let effect = EFFECTS.iter().find(|e| e.eq_ignore_ascii_case(&name));
                match (effect, name.as_str()) {
                    (Some(e), _) => {
                        if let Some(o) = self.first() {
                            self.effect(ui, e, &o);
                        }
                    }
                    (_, "fill") => self.fill_menu(ui),
                    (_, "outline") => self.outline_menu(ui),
                    (_, "effects") => self.effects_menu(ui),
                    (_, "background") => self.background_menu(ui),
                    (_, "letters") => self.letter_looks_menu(ui),
                    (_, "border") => {
                        let now = self.first().and_then(|o| o.props.border_art);
                        self.border_items(ui, now.as_ref());
                    }
                    (_, kind) => {
                        let c = self.s.doc.palette().primary;
                        let p = self.s.doc.palette();
                        let pick = match kind {
                            "patterns" => self.pattern_tiles(ui, c),
                            "textures" => self.texture_tiles(ui),
                            _ => self.fill_tiles(ui, 6, c, gradients(c, &p)),
                        };
                        if pick.is_some() {
                            self.fill_with(pick);
                        }
                    }
                }
            });
        });
    }

    pub fn effects_menu(&mut self, ui: &mut Ui) {
        let Some(o) = self.first() else { return };
        for name in EFFECTS {
            ui.menu_button(tr(name), |ui| self.effect(ui, name, &o));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Transparency"));
            let mut k = (1.0 - o.opacity) * 100.0;
            if w::number(ui, &mut k, 0.0..=100.0, 1.0, "%", 0) {
                self.s.update("Transparency", |o| o.opacity = 1.0 - k / 100.0);
            }
        });
    }

    /// Looks for the selected letters.
    pub fn letter_looks_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let p = self.s.doc.palette();
        let Some((c, _)) = self.s.text_style() else { return };
        let now = c.look.as_deref().cloned().unwrap_or_default();
        let mut new = now.clone();
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        let all = looks::letters(&p);
        for row in all.chunks(5) {
            ui.horizontal(|ui| {
                for (name, look) in row {
                    let version = [p.primary, p.secondary, p.accent1].iter().fold(0, |v, c| v * 31 + u64::from(u32::from_le_bytes(*c)));
                    let hit = self.look_tile(ui, vec2(50.0, 42.0), &format!("letters {name}"), version, (name, *look == now), || {
                        let mut t = TextBoxData { text: "A".into(), ..Default::default() };
                        (t.font_size, t.bold, t.margin_pt, t.fill, t.stroke_width) = (30.0, true, 2.0, [0; 4], 0.0);
                        t.align = TextAlign::Center;
                        t.format_all(&CharPatch { look: Some(Arc::new(look.clone())), ..Default::default() });
                        vec![pubcraft_core::gallery::object([0.0, 0.0, 36.0, 42.0], name, PubObjectKind::TextBox(t))]
                    });
                    if hit {
                        new = look.clone();
                        ui.close();
                    }
                }
            });
        }
        ui.menu_button(tr("Fill"), |ui| {
            if let Some(c) = w::colors(ui, &t, &p, None, Some("No Fill")) {
                new.hollow = c[3] == 0;
                new.fill = None;
                if c[3] > 0 {
                    self.s.format("Text Colour", &CharPatch { color: Some(c), ..Default::default() });
                }
            }
            if let Some(f) = self.fill_tiles(ui, 6, c.color, gradients(c.color, &p)) {
                (new.fill, new.hollow) = (Some(f), false);
            }
        });
        ui.menu_button(tr("Outline"), |ui| {
            if let Some(c) = w::colors(ui, &t, &p, now.outline.map(|o| o.0), Some("No Outline")) {
                new.outline = (c[3] > 0).then(|| (c, now.outline.map_or(0.75, |o| o.1)));
            }
            if let Some((c, mut width)) = now.outline
                && shade(ui, "Width", &mut width, 0.05..=20.0, 0.05, " pt")
            {
                new.outline = Some((c, width));
            }
        });
        ui.menu_button(tr("Shadow"), |ui| new.shadow = self.shadow_menu(ui, now.shadow).unwrap_or(new.shadow));
        ui.menu_button(tr("Reflection"), |ui| new.reflection = self.reflection_menu(ui, now.reflection).unwrap_or(new.reflection));
        ui.menu_button(tr("Glow"), |ui| new.glow = self.glow_menu(ui, now.glow).unwrap_or(new.glow));
        ui.menu_button(tr("Bevel"), |ui| new.bevel = self.bevel_menu(ui, now.bevel).unwrap_or(new.bevel));
        if w::item(ui, "Plain Letters") {
            new = TextLook::default();
            ui.close();
        }
        if new != now {
            self.s.format("Text Effects", &CharPatch { look: Some(Arc::new(new)), ..Default::default() });
        }
    }
}
