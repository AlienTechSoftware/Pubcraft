//! Page Design and Master Page.

use egui::{Ui, vec2};
use pubcraft_core::dates::Locale;
use pubcraft_core::fields;
use pubcraft_core::model::*;
use pubcraft_core::ops::{AlignTo, FONT_SCHEMES};

use super::looks::shade;
use crate::app::App;
use crate::commands as cmd;
use crate::dialogs::Dialog;
use crate::lang::tr;
use crate::widgets::{self as w, State};

fn scheme_tile(ui: &mut Ui, t: &crate::theme::ThemeTokens, s: ColorSchemeId, size: egui::Vec2, label: &str, on: bool) -> bool {
    let all = s.swatches().map(|c| egui::Color32::from_rgb(c[0], c[1], c[2]));
    w::tile(ui, t, size, label, s.name(), on, |ui, r| w::swatches(ui, t, r, &all)).clicked()
}

impl App {
    pub fn page_design_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        w::group(ui, &t, "Template", None, |ui| {
            let b = w::big(ui, &t, "Change\nTemplate", "template", State::default(), true);
            let locale = self.default_date_locale();
            w::menu(&b, true, |ui| {
                let mut chosen = None;
                w::gallery(ui, 400.0, 420.0, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for k in TemplateKind::ALL {
                            let r = w::tile(ui, &t, vec2(124.0, 110.0), k.label(), k.subtitle(), false, |ui, r| {
                                self.template_picture(ui, r, k, locale);
                            });
                            if r.clicked() {
                                chosen = Some(k);
                            }
                        }
                    });
                });
                if let Some(k) = chosen {
                    self.s.select(Vec::new());
                    self.s.change("Change Template", |m| m.doc.change_template_with_locale(k, locale));
                    self.view.reset();
                    ui.close();
                }
            });
        });
        if w::group(ui, &t, "Page Setup", Some("Page setup..."), |ui| self.page_setup_controls(ui)) {
            self.run(cmd::PAGE_SETUP);
        }
        w::group(ui, &t, "Layout", None, |ui| {
            let b = w::big(ui, &t, "Guides", "guides", State::default(), true);
            w::menu(&b, true, |ui| self.guides_menu(ui));
            let b = w::big(ui, &t, "Align To", "align", State::default(), true);
            w::menu(&b, true, |ui| {
                self.menu_cmd(ui, cmd::SNAP_GUIDES);
                self.menu_cmd(ui, cmd::SNAP_OBJECTS);
                ui.separator();
                for (to, name) in [
                    (AlignTo::Selection, "Align to Selected Objects"),
                    (AlignTo::Margins, "Align to Margin Guides"),
                    (AlignTo::Page, "Align to Page"),
                ] {
                    if w::check(ui, name, self.align_to == to) {
                        self.align_to = to;
                    }
                }
            });
        });
        w::group(ui, &t, "Pages", None, |ui| {
            self.big_cmd(ui, "Delete", "delete", cmd::DELETE_PAGE);
            let b = w::big(ui, &t, "Move", "swap", State::enabled(self.s.doc.pages.len() > 1), true);
            w::menu(&b, false, |ui| {
                let (at, n) = (self.s.doc.active_page, self.s.doc.pages.len());
                for (name, to) in [("Earlier", at.saturating_sub(1)), ("Later", (at + 1).min(n - 1)), ("To the Start", 0), ("To the End", n - 1)] {
                    if ui.add_enabled(to != at, egui::Button::new(tr(name))).clicked() {
                        self.s.change("Move Page", |m| m.doc.move_page(at, to));
                    }
                }
            });
            self.big_cmd(ui, "Options", "pages", cmd::RENAME_PAGE);
        });
        w::group(ui, &t, "Schemes", None, |ui| self.scheme_controls(ui));
        w::group(ui, &t, "Page Background", None, |ui| {
            let b = w::big(ui, &t, "Background", "background", State::default(), true);
            w::menu(&b, true, |ui| self.background_menu(ui));
            let b = w::big(ui, &t, "Master\nPages", "master", State::default(), true);
            w::menu(&b, false, |ui| {
                let now = self.s.doc.current_page().and_then(|p| p.master_id.filter(|_| !p.hide_master));
                let list: Vec<(u64, String)> = self.s.doc.masters.iter().map(|m| (m.id, m.name.clone())).collect();
                if w::check(ui, "None", now.is_none()) {
                    self.use_master(None, false);
                }
                for (id, name) in list {
                    if w::check(ui, &name, now == Some(id)) {
                        self.use_master(Some(id), false);
                    }
                }
                ui.separator();
                self.menu_cmd(ui, cmd::MASTER);
            });
        });
    }

    pub fn use_master(&mut self, id: Option<u64>, all: bool) {
        self.s.change("Apply Master Page", |m| {
            let at = m.doc.active_page;
            for (_, p) in m.doc.pages.iter_mut().enumerate().filter(|(i, _)| all || *i == at) {
                p.hide_master = id.is_none();
                p.master_id = id.or(p.master_id);
            }
        });
    }

    pub fn template_picture(&mut self, ui: &Ui, r: egui::Rect, k: TemplateKind, locale: Locale) {
        let at = self.pics.show(ui, r, &format!("template {k:?}"), locale as u64, false, true, || {
            let d = Publication::from_template_with_locale(k, locale);
            pubcraft_core::render::Renderer::new(&d, Default::default()).page(0)
        });
        ui.painter().rect_stroke(at, 0.0, egui::Stroke::new(1.0, self.theme.hairline), egui::StrokeKind::Outside);
    }

    fn page_setup_controls(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let b = w::big(ui, &t, "Margins", "margins", State::default(), true);
        w::menu(&b, false, |ui| {
            let now = self.s.doc.margins;
            for (name, m) in [("Wide", Margins::wide()), ("Moderate", Margins::moderate()), ("Narrow", Margins::narrow()), ("None", Margins::none())]
            {
                if w::check(ui, &format!("{}  ({})", tr(name), self.prefs.unit.format(m.left)), m == now) {
                    self.s.change("Margins", |s| s.doc.margins = m);
                }
            }
            ui.separator();
            if w::item(ui, "Custom Margins...") {
                self.run(cmd::LAYOUT_GUIDES);
            }
        });
        let b = w::big(ui, &t, "Orientation", "orientation", State::default(), true);
        w::menu(&b, false, |ui| {
            for (o, name) in [(Orientation::Portrait, "Portrait"), (Orientation::Landscape, "Landscape")] {
                if w::check(ui, name, self.s.doc.orientation == o) {
                    self.s.change("Orientation", |m| m.doc.resize_pages(m.doc.page_size, o, false));
                    self.view.zoom_to(crate::canvas::Zoom::Page);
                }
            }
        });
        let b = w::big(ui, &t, "Size", "size", State::default(), true);
        w::menu(&b, false, |ui| {
            for s in PageSizePreset::ALL_NAMED {
                if w::check(ui, s.label(), self.s.doc.page_size == s) {
                    self.s.change("Page Size", |m| m.doc.resize_pages(s, m.doc.orientation, false));
                    self.view.zoom_to(crate::canvas::Zoom::Page);
                }
            }
            ui.separator();
            for (kind, sizes) in PageSizePreset::MORE {
                ui.menu_button(tr(kind), |ui| {
                    for (name, [a, b]) in *sizes {
                        let u = self.prefs.unit;
                        let (s, o) = (PageSizePreset::Custom(*a, *b), Orientation::of([*a, *b]));
                        let on = self.s.doc.page_size == s && self.s.doc.orientation == o;
                        if w::check(ui, &format!("{}   {} \u{d7} {}", tr(name), u.format(*a), u.format(*b)), on) {
                            self.s.change("Page Size", |m| m.doc.resize_pages(s, o, false));
                            self.view.zoom_to(crate::canvas::Zoom::Page);
                        }
                    }
                });
            }
            ui.separator();
            self.menu_cmd(ui, cmd::PAGE_SETUP);
        });
    }

    fn guides_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let [w0, h0] = self.s.doc.page_dims_pt();
        w::heading(ui, &t, "Ready-made ruler guides");
        let v = |k: f32| RulerGuide { axis: GuideAxis::Vertical, pos_pt: w0 * k };
        let h = |k: f32| RulerGuide { axis: GuideAxis::Horizontal, pos_pt: h0 * k };
        let sets = [
            ("None", vec![]),
            ("Halves", vec![v(0.5), h(0.5)]),
            ("Thirds", vec![v(1.0 / 3.0), v(2.0 / 3.0), h(1.0 / 3.0), h(2.0 / 3.0)]),
            ("Quarters", vec![v(0.25), v(0.5), v(0.75), h(0.25), h(0.5), h(0.75)]),
            ("Heading and Two Columns", vec![h(0.2), v(0.5)]),
            ("Golden Section", vec![v(0.382), v(0.618), h(0.382), h(0.618)]),
        ];
        for (name, set) in sets {
            if w::item(ui, name) {
                self.s.change("Ruler Guides", |m| {
                    m.doc.guides.custom_guides = set;
                    m.doc.guides.show_guides = true;
                });
                ui.close();
            }
        }
        ui.separator();
        for (name, axis, at) in [("Add Horizontal Guide", GuideAxis::Horizontal, h0 / 2.0), ("Add Vertical Guide", GuideAxis::Vertical, w0 / 2.0)] {
            if w::item(ui, name) {
                self.s.change("Add Guide", |m| {
                    m.doc.guides.custom_guides.push(RulerGuide { axis, pos_pt: at });
                    m.doc.guides.show_guides = true;
                });
                ui.close();
            }
        }
        ui.separator();
        self.menu_cmd(ui, cmd::LAYOUT_GUIDES);
        self.menu_cmd(ui, cmd::GUIDES);
        self.menu_cmd(ui, cmd::BASELINES);
    }

    fn scheme_controls(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let now = self.s.doc.color_scheme;
        let own = self.s.doc.settings.custom_colors.is_some();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            for row in [0, 4] {
                ui.horizontal(|ui| {
                    for s in &ColorSchemeId::ALL[row..row + 4] {
                        if scheme_tile(ui, &t, *s, vec2(68.0, 29.0), "", now == *s && !own) {
                            self.s.change("Color Scheme", |m| m.doc.set_color_scheme(*s));
                        }
                    }
                });
            }
        });
        let b = w::big(ui, &t, "Colours", "palette", State::default(), true);
        w::menu(&b, true, |ui| {
            let mut chosen = None;
            w::gallery(ui, 336.0, 360.0, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for s in ColorSchemeId::ALL {
                        if scheme_tile(ui, &t, s, vec2(104.0, 26.0), s.name(), now == s && !own) {
                            chosen = Some(s);
                        }
                    }
                });
            });
            if let Some(s) = chosen {
                self.s.change("Color Scheme", |m| m.doc.set_color_scheme(s));
                ui.close();
            }
            ui.separator();
            if w::item(ui, "Create New Colour Scheme...") {
                self.dialogs.push(Dialog::Colors(Box::new(self.s.doc.palette())));
                ui.close();
            }
        });
        let b = w::big(ui, &t, "Fonts", "fonts", State::default(), true);
        w::menu(&b, true, |ui| {
            let now = self.s.doc.font_scheme.clone();
            let mut chosen = None;
            w::gallery(ui, 280.0, 360.0, |ui| {
                for (name, fonts) in FONT_SCHEMES {
                    if w::check(ui, &format!("{}   {fonts}", tr(name)), now == fonts) {
                        chosen = Some(fonts);
                    }
                }
            });
            if let Some(f) = chosen {
                self.s.change("Font Scheme", |m| m.doc.set_font_scheme(f));
                ui.close();
            }
            ui.separator();
            if w::item(ui, "Create New Font Scheme...") {
                let (head, body) = self.s.doc.scheme_fonts();
                self.dialogs.push(Dialog::Fonts { head, body });
                ui.close();
            }
        });
    }

    pub(super) fn background_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let p = self.s.doc.palette();
        let pale = |c: Rgba, k: f32| [0, 1, 2].map(|i| (f32::from(c[i]) + (255.0 - f32::from(c[i])) * k).round() as u8);
        let pale = |c, k| {
            let [r, g, b] = pale(c, k);
            [r, g, b, 255]
        };
        let white = [255u8; 4];
        w::heading(ui, &t, "Solid and gradient backgrounds");
        let mut chosen: Option<(PageBackground, Option<FillStyle>)> = None;
        let mut all = vec![("None", PageBackground::Solid(white))];
        for c in [p.primary, p.accent1, p.accent2] {
            all.extend([
                ("Pale", PageBackground::Solid(pale(c, 0.85))),
                ("Light", PageBackground::Solid(pale(c, 0.65))),
                ("Fade from the top", PageBackground::TopGradient(pale(c, 0.5), white)),
                ("Fade from below", PageBackground::TopGradient(white, pale(c, 0.5))),
            ]);
        }
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(300.0);
            for (name, b) in all {
                let r = w::tile(ui, &t, vec2(40.0, 48.0), "", name, false, |ui, r| {
                    let (a, b) = match b {
                        PageBackground::Solid(c) => (c, c),
                        PageBackground::TopGradient(a, b) => (a, b),
                    };
                    let mut mesh = egui::Mesh::default();
                    mesh.colored_vertex(r.left_top(), w::color(a));
                    mesh.colored_vertex(r.right_top(), w::color(a));
                    mesh.colored_vertex(r.left_bottom(), w::color(b));
                    mesh.colored_vertex(r.right_bottom(), w::color(b));
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(1, 2, 3);
                    ui.painter().add(mesh);
                    ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.0, t.hairline), egui::StrokeKind::Outside);
                });
                if r.clicked() {
                    chosen = Some((b, None));
                }
            }
        });
        let (plain, fill) = self.s.doc.background();
        let now = match plain {
            PageBackground::Solid(c) if fill.is_none() => Some(c),
            _ => None,
        };
        if let Some(c) = w::colors(ui, &t, &p, now, None) {
            chosen = Some((PageBackground::Solid(c), None));
        }
        ui.menu_button(tr("Patterns"), |ui| {
            if let Some(f) = self.pattern_tiles(ui, p.primary) {
                chosen = Some((PageBackground::default(), Some(f)));
            }
        });
        ui.menu_button(tr("Textures"), |ui| {
            if let Some(f) = self.texture_tiles(ui) {
                chosen = Some((PageBackground::default(), Some(f)));
            }
        });
        self.menu_cmd(ui, cmd::BACKGROUND_PICTURE);
        if let Some(FillStyle::Picture { image, tile, cover, opacity }) = fill {
            let with = |tile, cover, opacity| (plain, Some(FillStyle::Picture { image: image.clone(), tile, cover, opacity }));
            for (label, t, c) in [("Fill the Page", false, true), ("Stretch to the Page", false, false), ("Tile", true, false)] {
                if w::check(ui, label, tile == t && (tile || cover == c)) {
                    chosen = Some(with(t, c, opacity));
                }
            }
            let mut k = (1.0 - opacity) * 100.0;
            if shade(ui, "Transparency", &mut k, 0.0..=100.0, 1.0, "%") {
                chosen = Some(with(tile, cover, 1.0 - k / 100.0));
            }
        }
        ui.separator();
        if !self.s.doc.editing_master && w::item(ui, "Use on All Pages") {
            self.s.change("Background", |m| {
                let Some((b, f)) = m.doc.current_page().map(|p| (p.background, p.background_fill.clone())) else { return };
                for p in &mut m.doc.pages {
                    (p.background, p.background_fill) = (b, f.clone());
                }
            });
            ui.close();
        }
        if let Some((b, f)) = chosen {
            self.set_background(b, f);
        }
    }

    pub fn master_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let now = self.s.doc.current_page().and_then(|p| p.master_id);
        w::group(ui, &t, "Master Page", None, |ui| {
            if w::big(ui, &t, "Add", "add_page", State::default(), false).clicked() {
                self.s.change("Add Master Page", |m| {
                    let id = m.doc.add_master(None);
                    if let Some(p) = m.doc.current_page_mut() {
                        p.master_id = Some(id);
                    }
                });
            }
            if w::big(ui, &t, "Duplicate", "duplicate", State::default(), false).clicked() {
                self.s.change("Duplicate Master Page", |m| {
                    let id = m.doc.add_master(now);
                    if let Some(p) = m.doc.current_page_mut() {
                        p.master_id = Some(id);
                    }
                });
            }
            if w::big(ui, &t, "Delete", "delete", State::enabled(self.s.doc.masters.len() > 1), false).clicked()
                && let Some(id) = now
            {
                self.s.select(Vec::new());
                self.s.change("Delete Master Page", |m| m.doc.remove_master(id));
            }
            if w::big(ui, &t, "Rename", "field", State::default(), false).clicked()
                && let Some(m) = self.s.doc.masters.iter().find(|m| Some(m.id) == now)
            {
                self.dialogs.push(Dialog::RenameMaster { id: m.id, name: m.name.clone() });
            }
            let b = w::big(ui, &t, "Apply To", "finish", State::default(), true);
            w::menu(&b, false, |ui| {
                if w::item(ui, "All Pages") {
                    self.use_master(now, true);
                }
                if w::item(ui, "Only This Page") {
                    self.use_master(now, false);
                }
                ui.separator();
                ui.label(tr("Work on"));
                let list: Vec<(u64, String)> = self.s.doc.masters.iter().map(|m| (m.id, m.name.clone())).collect();
                for (id, name) in list {
                    if w::check(ui, &name, now == Some(id)) {
                        self.s.select(Vec::new());
                        self.use_master(Some(id), false);
                    }
                }
            });
        });
        w::group(ui, &t, "Page Background", None, |ui| {
            let b = w::big(ui, &t, "Background", "background", State::default(), true);
            w::menu(&b, true, |ui| self.background_menu(ui));
        });
        w::group(ui, &t, "Header & Footer", None, |ui| {
            if w::big(ui, &t, "Header &\nFooter", "header", State::default(), false).clicked() {
                self.dialogs.push(Dialog::header_footer(&self.s.doc));
            }
            ui.vertical(|ui| {
                for (label, icon, code) in
                    [("Page Number", "page_number", fields::PAGE_NUMBER), ("Date", "date", fields::DATE), ("Time", "date", fields::TIME)]
                {
                    if w::small(ui, &t, label, icon, State::default(), false).clicked() {
                        self.insert_code(label, code);
                    }
                }
            });
        });
        w::group(ui, &t, "Close", None, |ui| {
            if w::big(ui, &t, "Close\nMaster Page", "single_page", State::default(), false).clicked() {
                self.run(cmd::MASTER);
            }
        });
    }
}
