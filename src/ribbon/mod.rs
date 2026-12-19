//! The header, the ribbon's tabs and the status bar.

mod format;
mod home;
mod insert;
mod looks;
mod page;
mod table;

use craft_menu::{Gate, MenuBarUi};
use craft_ui::buttons::{ButtonVisuals, IconButton, IconButtonStyle};
use craft_ui::tabs::fit_whole;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui, pos2, vec2};
use pubcraft_core::model::*;

use crate::app::App;
use crate::canvas::{Pen, Tool, Zoom};
use crate::commands as cmd;
use crate::lang::{tr, trf};
use crate::widgets::{self as w, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Tab {
    Home,
    Insert,
    PageDesign,
    Mailings,
    Review,
    View,
    Help,
    Master,
    Shape,
    Picture,
    TextBox,
    TableDesign,
    TableLayout,
    WordArt,
}

impl Tab {
    pub const MAIN: [Self; 7] = [Self::Home, Self::Insert, Self::PageDesign, Self::Mailings, Self::Review, Self::View, Self::Help];

    pub const ALL: [Self; 14] = [
        Self::Home,
        Self::Insert,
        Self::PageDesign,
        Self::Mailings,
        Self::Review,
        Self::View,
        Self::Help,
        Self::Master,
        Self::Shape,
        Self::Picture,
        Self::TextBox,
        Self::TableDesign,
        Self::TableLayout,
        Self::WordArt,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Insert => "Insert",
            Self::PageDesign => "Page Design",
            Self::Mailings => "Mailings",
            Self::Review => "Review",
            Self::View => "View",
            Self::Help => "Help",
            Self::Master => "Master Page",
            Self::Shape => "Shape Format",
            Self::Picture => "Picture Format",
            Self::TextBox => "Text Box",
            Self::TableDesign => "Table Design",
            Self::TableLayout => "Table Layout",
            Self::WordArt => "WordArt Format",
        }
    }

    /// The letter of its key tip. Publisher's, where it has one.
    pub fn key(self) -> char {
        match self {
            Self::Home => 'H',
            Self::Insert => 'N',
            Self::PageDesign => 'P',
            Self::Mailings => 'M',
            Self::Review => 'R',
            Self::View => 'W',
            Self::Help => 'Y',
            Self::Master => 'A',
            Self::Shape => 'S',
            Self::Picture => 'I',
            Self::TextBox => 'T',
            Self::TableDesign => 'D',
            Self::TableLayout => 'L',
            Self::WordArt => 'O',
        }
    }

    pub fn ordered(saved: &[Self]) -> Vec<Self> {
        let mut order = Vec::new();
        for tab in saved.iter().copied().chain(Self::MAIN) {
            if Self::MAIN.contains(&tab) && !order.contains(&tab) {
                order.push(tab);
            }
        }
        order
    }

    /// The usual tabs and those for what is selected.
    pub fn shown_for(app: &App) -> Vec<Self> {
        let mut out = Self::ordered(&app.prefs.ribbon_order);
        out.retain(|t| *t == Self::Home || !app.prefs.ribbon_hidden.contains(t));
        if app.s.doc.editing_master {
            out.push(Self::Master);
        }
        let kinds: Vec<&PubObjectKind> = app.s.selected_objects().map(|o| &o.kind).collect();
        let any = |f: fn(&PubObjectKind) -> bool| kinds.iter().any(|k| f(k));
        if any(|k| matches!(k, PubObjectKind::Shape(_) | PubObjectKind::TextBox(_) | PubObjectKind::BuildingBlock(_))) {
            out.push(Self::Shape);
        }
        if any(|k| matches!(k, PubObjectKind::Picture(_))) {
            out.push(Self::Picture);
        }
        if any(|k| matches!(k, PubObjectKind::TextBox(_) | PubObjectKind::Shape(_))) {
            out.push(Self::TextBox);
        }
        if any(|k| matches!(k, PubObjectKind::Table(_))) {
            out.extend([Self::TableDesign, Self::TableLayout]);
        }
        if any(|k| matches!(k, PubObjectKind::WordArt(_))) {
            out.push(Self::WordArt);
        }
        out
    }
}

/// Buttons on the coloured header.
fn header_style(fg: Color32) -> IconButtonStyle {
    let face = |alpha| ButtonVisuals { fill: Color32::from_white_alpha(alpha), stroke: Stroke::NONE, icon: fg };
    IconButtonStyle {
        normal: ButtonVisuals { fill: Color32::TRANSPARENT, ..face(0) },
        hovered: face(30),
        pressed: Some(face(52)),
        selected: face(44),
        corner_radius: CornerRadius::same(2),
        focus_stroke: Stroke::new(1.0, Color32::WHITE),
    }
}

impl App {
    fn custom_ribbon_group(&mut self, ui: &mut Ui) {
        let commands = self.prefs.ribbon_commands.clone();
        if commands.is_empty() {
            return;
        }
        let theme = self.theme;
        w::group(ui, &theme, "Custom Commands", None, |ui| {
            for column in commands.chunks(3) {
                ui.vertical(|ui| {
                    for id in column {
                        if let Some((_, label, _, _)) = cmd::COMMANDS.iter().find(|c| c.0 == id) {
                            let icon = cmd::QUICK.iter().find(|c| c.0 == id).map_or("info", |c| c.1);
                            self.small_cmd(ui, label, icon, id);
                        }
                    }
                });
            }
        });
    }

    pub fn big_cmd(&mut self, ui: &mut Ui, label: &str, icon: &str, id: &str) {
        let (enabled, on) = self.state_of(id);
        let st = State { on: on == Some(true), off: !enabled };
        if w::big(ui, &self.theme, label, icon, st, false).on_hover_text(self.tip(id)).clicked() {
            self.run(id);
        }
    }

    pub fn small_cmd(&mut self, ui: &mut Ui, label: &str, icon: &str, id: &str) {
        let (enabled, on) = self.state_of(id);
        let st = State { on: on == Some(true), off: !enabled };
        if w::small(ui, &self.theme, label, icon, st, false).on_hover_text(self.tip(id)).clicked() {
            self.run(id);
        }
    }

    pub fn tool_cmd(&mut self, ui: &mut Ui, icon: &str, id: &str, on: bool) {
        let st = State { on, off: !self.state_of(id).0 };
        if w::tool(ui, &self.theme.icon_button_style(), &self.tip(id), icon, st).clicked() {
            self.run(id);
        }
    }

    /// A command as a menu entry, with its tick and shortcut.
    pub fn menu_cmd(&mut self, ui: &mut Ui, id: &str) {
        let (enabled, on) = self.state_of(id);
        let title = cmd::COMMANDS.iter().find(|c| c.0 == id).map_or("", |c| tr(c.1));
        let b = egui::Button::selectable(on == Some(true), title).shortcut_text(self.keys_of(id).unwrap_or_default());
        if ui.add_enabled(enabled, b).clicked() {
            self.run(id);
            ui.close();
        }
    }

    pub fn show_ribbon(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        egui::Panel::top("pubcraft_teal_chrome").frame(Frame::new().fill(theme.title_bg)).show_separator_line(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: 8, right: 8, top: 4, bottom: 2 }).show(ui, |ui| {
                let row = ui.available_rect_before_wrap();
                let style = header_style(theme.title_fg);
                ui.horizontal(|ui| {
                    let quick = self.prefs.quick.clone();
                    for (id, icon) in cmd::QUICK.iter().filter(|q| quick.iter().any(|p| p == q.0)).copied() {
                        let mut tip = self.tip(id);
                        let step = match id {
                            cmd::UNDO => self.s.undo_label(),
                            cmd::REDO => self.s.redo_label(),
                            _ => None,
                        };
                        if let Some(l) = step {
                            tip = tip.replacen(" (", &format!(" {} (", tr(l)), 1);
                        }
                        let on = self.state_of(id).0;
                        let b = ui.add_enabled_ui(on, |ui| {
                            IconButton::new(&tip, vec2(22.0, 20.0), &style)
                                .show(ui, |ui, r, tint| w::icon(ui, icon, r.shrink(3.5), tint))
                                .on_hover_text(&tip)
                        });
                        if b.inner.clicked() {
                            self.run(id);
                        }
                    }
                    let b = IconButton::new(tr("Customize this bar"), vec2(20.0, 20.0), &style);
                    let b = b.show(ui, |ui, r, tint| {
                        let c = r.center();
                        let pts = vec![pos2(c.x - 3.5, c.y - 1.5), pos2(c.x + 3.5, c.y - 1.5), pos2(c.x, c.y + 3.0)];
                        ui.painter().add(egui::Shape::convex_polygon(pts, tint, Stroke::NONE));
                    });
                    let b = b.on_hover_text(tr("Customize this bar"));
                    w::menu(&b, true, |ui| self.quick_menu(ui));
                    if self.prefs.show_classic_menu {
                        let bar = self.menu_bar();
                        let gate = Gate { modal: !self.dialogs.is_empty(), recording_shortcut: false, text_editing: ui.ctx().text_edit_focused() };
                        let run = MenuBarUi::new(&bar).gate(gate).style(theme.menu_bar_style(ui.style())).shrink_to_fit(360.0).show(ui);
                        for c in run {
                            self.run(c.id.as_str());
                        }
                    }
                });
                let title = format!("{}{}  -  Pubcraft", self.s.doc.title, if self.s.doc.dirty { "*" } else { "" });
                ui.painter().text(pos2(row.center().x, row.top() + 10.0), Align2::CENTER_CENTER, title, FontId::proportional(12.5), theme.title_fg);
            });
            self.show_tabs(ui);
        });
        let body = Frame::new().fill(theme.ribbon_bg).inner_margin(Margin { left: 6, right: 6, top: 6, bottom: 3 });
        egui::Panel::top("pubcraft_ribbon_body").frame(body).show_separator_line(true).show(ui, |ui| {
            ui.set_min_height(84.0);
            if ui.ctx().zoom_factor() > 1.0 {
                ui.spacing_mut().scroll.floating = false;
            }
            ScrollArea::horizontal().id_salt(self.tab.label()).auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    match self.tab {
                        Tab::Home => {
                            self.custom_ribbon_group(ui);
                            self.home_tab(ui);
                        }
                        Tab::Insert => self.insert_tab(ui),
                        Tab::PageDesign => self.page_design_tab(ui),
                        Tab::Mailings => self.mailings_tab(ui),
                        Tab::Review => self.review_tab(ui),
                        Tab::View => self.view_tab(ui),
                        Tab::Help => self.help_tab(ui),
                        Tab::Master => self.master_tab(ui),
                        Tab::Shape => self.shape_tab(ui),
                        Tab::Picture => self.picture_tab(ui),
                        Tab::TextBox => self.text_box_tab(ui),
                        Tab::TableDesign => self.table_design_tab(ui),
                        Tab::TableLayout => self.table_layout_tab(ui),
                        Tab::WordArt => self.word_art_tab(ui),
                    }
                });
            });
        });
    }

    /// What the quick access bar shows.
    fn quick_menu(&mut self, ui: &mut Ui) {
        let was = self.prefs.clone();
        w::heading(ui, &self.theme, "Show here");
        for (id, _) in cmd::QUICK {
            let title = cmd::COMMANDS.iter().find(|c| c.0 == *id).map_or("", |c| c.1);
            let at = self.prefs.quick.iter().position(|q| q == id);
            let mut on = at.is_some();
            if ui.checkbox(&mut on, tr(title).trim_end_matches("...")).clicked() {
                match at {
                    Some(i) => drop(self.prefs.quick.remove(i)),
                    None => self.prefs.quick.push((*id).to_owned()),
                }
            }
        }
        ui.separator();
        ui.checkbox(&mut self.prefs.show_classic_menu, tr("Menu bar"));
        if was != self.prefs {
            self.save_prefs();
        }
    }

    /// A tab's letter, while the tips are up or Alt is held.
    fn tab_tip(&self, ui: &Ui, r: egui::Rect, key: char) {
        if crate::keytips::tab_letters_shown(ui.ctx()) && self.dialogs.is_empty() {
            let over = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("tab tips")));
            crate::keytips::badge(&over, pos2(r.center().x, r.bottom() - 3.0), &key.to_string(), &FontId::monospace(11.0), &self.theme);
        }
    }

    fn show_tabs(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        let tabs = Tab::shown_for(self);
        let flat = |text: &str, fg: Color32, bg: Color32, width: f32| {
            egui::Button::new(RichText::new(text).color(fg).size(12.5))
                .fill(bg)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::ZERO)
                .min_size(vec2(width, 26.0))
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(4.0);
            let file = ui.add(flat(&format!("  {}  ", tr("File")), theme.title_fg, Color32::TRANSPARENT, 52.0));
            self.tab_tip(ui, file.rect, 'F');
            if file.clicked() {
                self.backstage = Some(crate::backstage::BackstageTab::Info);
            }
            let widths: Vec<f32> =
                tabs.iter().map(|t| tr(t.label()).chars().map(|c| if c > '\u{2e80}' { 2 } else { 1 }).sum::<usize>() as f32 * 7.0 + 22.0).collect();
            let discord_label = tr("Discord");
            let discord_wide = ui.painter().layout_no_wrap(discord_label.to_owned(), FontId::proportional(12.0), theme.title_fg).size().x + 34.0;
            let at = tabs.iter().position(|t| *t == self.tab).unwrap_or(0);
            let fit = fit_whole(&widths, at, (ui.available_width() - 32.0 - discord_wide).max(160.0), 32.0);
            for (i, width) in fit.shown {
                let t = tabs[i];
                let on = t == self.tab;
                // The tabs that come and go with the selection stand out a little.
                let special = Tab::ALL[7..].contains(&t);
                let bg = if on {
                    theme.ribbon_bg
                } else if special {
                    Color32::from_white_alpha(26)
                } else {
                    Color32::TRANSPARENT
                };
                let fg = if on { theme.accent } else { theme.title_fg };
                let b = ui.add(flat(tr(t.label()), fg, bg, width));
                b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, tr(t.label())));
                self.tab_tip(ui, b.rect, t.key());
                if b.clicked() {
                    self.tab = t;
                }
            }
            if !fit.overflow.is_empty() {
                let b = ui.add(flat("\u{bb}", theme.title_fg, Color32::TRANSPARENT, 28.0)).on_hover_text(tr("More tabs"));
                w::menu(&b, false, |ui| {
                    for i in fit.overflow {
                        if w::item(ui, tabs[i].label()) {
                            self.tab = tabs[i];
                        }
                    }
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(6.0);
                self.discord_tab_button(ui, discord_wide);
            });
        });
    }

    fn discord_tab_button(&mut self, ui: &mut Ui, width: f32) {
        let theme = self.theme;
        let label = tr("Discord");
        let (r, resp) = ui.allocate_exact_size(vec2(width, 22.0), egui::Sense::click());
        let fill = if resp.is_pointer_button_down_on() {
            Color32::from_white_alpha(52)
        } else if resp.hovered() || resp.has_focus() {
            Color32::from_white_alpha(30)
        } else {
            Color32::from_white_alpha(14)
        };
        ui.painter().rect_filled(r, 3.0, fill);
        w::icon(ui, "discord", egui::Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(14.0, 14.0)), theme.title_fg);
        ui.painter().text(pos2(r.left() + 25.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.0), theme.title_fg);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if resp.on_hover_text(self.tip(cmd::HELP_DISCORD)).clicked() {
            self.run(cmd::HELP_DISCORD);
        }
    }

    pub fn show_status_bar(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        let frame = Frame::new().fill(theme.status_bg).inner_margin(Margin::symmetric(8, 3));
        egui::Panel::bottom("pubcraft_status_bar").frame(frame).show_separator_line(true).show(ui, |ui| {
            ui.horizontal(|ui| {
                let text = |s: String| RichText::new(s).color(theme.status_fg).size(11.0);
                let unit = self.prefs.unit;
                let d = &self.s.doc;
                let mut go = false;
                go |= ui
                    .add(
                        egui::Label::new(text(trf("Page: {n} of {all}", &[("n", &(d.active_page + 1)), ("all", &d.pages.len())])))
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text(tr("Go to page"))
                    .clicked();
                ui.separator();
                if ui.available_width() >= 660.0
                    && let Some([x, y]) = self.view.cursor
                {
                    ui.label(text(format!("{:.2}, {:.2} {}", unit.from_pt(x), unit.from_pt(y), unit.label())));
                    ui.separator();
                }
                if ui.available_width() >= 580.0
                    && let Some(o) = self.s.selected()
                {
                    let [_, _, ow, oh] = o.rect_pt;
                    let l = text(format!("{}  ({} \u{d7} {})", tr(&o.name), unit.format(ow), unit.format(oh)));
                    if ui.add(egui::Label::new(l).sense(egui::Sense::click())).on_hover_text(tr("Size and position")).clicked() {
                        self.run(cmd::OBJECT);
                    }
                    ui.separator();
                } else if ui.available_width() >= 380.0 && self.s.selection.len() > 1 {
                    ui.label(text(trf("{n} objects", &[("n", &self.s.selection.len())])));
                    ui.separator();
                }
                if go {
                    self.run(cmd::GO_TO_PAGE);
                }
                if self.jobs.busy() {
                    ui.add(egui::Spinner::new().size(11.0));
                }
                let hint = match self.tool {
                    Tool::Select => None,
                    Tool::TextBox | Tool::Shape("rect") => Some("Drag to draw, or press Enter to place. Esc cancels."),
                    Tool::Link(_) => Some("Click the text box to continue in. Esc cancels."),
                    Tool::Painter { .. } => Some("Click what should get the same formatting. Esc ends it."),
                    Tool::ClearColor(_) => Some("Click the colour to make transparent."),
                    Tool::Pen(Pen::Curve) => Some("Click to place points. Double-click or Enter ends the curve; click the first point to close it."),
                    Tool::Pen(Pen::Freeform) => {
                        Some("Click for corners or drag freehand. Double-click or Enter ends it; click the first point to close it.")
                    }
                    Tool::Shape(n) if pubcraft_core::outline::route_of(n).is_some() => {
                        Some("Drag from one object to another to connect them. Esc cancels.")
                    }
                    _ => Some("Drag on the page to draw it. Esc cancels."),
                };
                let say = self.toast().map(str::to_owned).or(hint.map(|h| tr(h).to_owned()));
                if let Some(t) = say {
                    let width = (ui.available_width() - 285.0).max(0.0);
                    if width >= 45.0 {
                        ui.allocate_ui(vec2(width, 0.0), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(t).color(if theme.dark { theme.status_fg } else { theme.accent }).size(11.0))
                                    .truncate(),
                            );
                        });
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.zoom_controls(ui));
            });
        });
    }

    fn zoom_controls(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        let style =
            IconButtonStyle { normal: ButtonVisuals { icon: theme.status_fg, ..theme.icon_button_style().normal }, ..theme.icon_button_style() };
        self.status_tool(ui, &style, "zoom_fit", cmd::ZOOM_FIT, false);
        let pct = format!("{:.0}%", self.view.percent());
        let b = ui.add(egui::Button::new(RichText::new(pct).size(11.0).color(theme.status_fg)).frame(false).min_size(vec2(38.0, 16.0)));
        w::menu(&b.on_hover_text(tr("Zoom")), false, |ui| self.zoom_menu(ui));
        if ui.small_button("+").on_hover_text(tr("Zoom in")).clicked() {
            self.run(cmd::ZOOM_IN);
        }
        let mut z = self.view.percent().log2();
        ui.spacing_mut().slider_width = (ui.available_width() - 110.0).clamp(48.0, 110.0);
        let slider = egui::Slider::new(&mut z, 10f32.log2()..=800f32.log2()).show_value(false);
        if ui.add(slider).changed() {
            self.view.zoom_to(Zoom::Percent(z.exp2()));
        }
        if ui.small_button("\u{2212}").on_hover_text(tr("Zoom out")).clicked() {
            self.run(cmd::ZOOM_OUT);
        }
        ui.separator();
        let spread = self.s.doc.two_page_spread;
        self.status_tool(ui, &style, "spread", cmd::SPREAD, spread);
        if w::tool(ui, &style, "Single Page", "single_page", State::on(!spread)).clicked() && spread {
            self.run(cmd::SPREAD);
        }
    }

    fn status_tool(&mut self, ui: &mut Ui, style: &IconButtonStyle, icon: &str, id: &str, on: bool) {
        if w::tool(ui, style, &self.tip(id), icon, State::on(on)).clicked() {
            self.run(id);
        }
    }

    pub fn zoom_menu(&mut self, ui: &mut Ui) {
        for p in [25.0, 50.0, 75.0, 100.0, 150.0, 200.0, 400.0, 800.0] {
            if w::item(ui, &format!("{p:.0}%")) {
                self.view.zoom_to(Zoom::Percent(p));
            }
        }
        ui.separator();
        for id in [cmd::ZOOM_FIT, cmd::ZOOM_WIDTH, cmd::ZOOM_SELECTION] {
            self.menu_cmd(ui, id);
        }
    }

    fn view_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        w::group(ui, &t, "Views", None, |ui| {
            let master = self.s.doc.editing_master;
            if w::big(ui, &t, "Normal", "single_page", State::on(!master), false).clicked() && master {
                self.run(cmd::MASTER);
            }
            if w::big(ui, &t, "Master\nPage", "master", State::on(master), false).clicked() && !master {
                self.run(cmd::MASTER);
            }
        });
        w::group(ui, &t, "Layout", None, |ui| {
            let two = self.s.doc.two_page_spread;
            if w::big(ui, &t, "Single\nPage", "single_page", State::on(!two), false).clicked() && two {
                self.run(cmd::SPREAD);
            }
            if w::big(ui, &t, "Two-Page\nSpread", "spread", State::on(two), false).clicked() && !two {
                self.run(cmd::SPREAD);
            }
        });
        w::group(ui, &t, "Show", None, |ui| {
            let sets: [&[(&str, &str)]; 4] = [
                &[("Boundaries", cmd::BOUNDARIES), ("Guides", cmd::GUIDES), ("Baselines", cmd::BASELINES)],
                &[("Page Navigation", cmd::NAV_PANE), ("Scratch Area", cmd::SCRATCH), ("Rulers", cmd::RULERS)],
                &[("Graphics Manager", cmd::GRAPHICS), ("Design Checker", cmd::CHECKER)],
                &[("Snap to Guides", cmd::SNAP_GUIDES), ("Snap to Objects", cmd::SNAP_OBJECTS)],
            ];
            for set in sets {
                ui.vertical(|ui| {
                    for (label, id) in set {
                        let mut on = self.state_of(id).1 == Some(true);
                        let b = ui.checkbox(&mut on, RichText::new(tr(label)).size(11.0)).on_hover_text(self.tip(id));
                        crate::keytips::offer(ui, &b, label);
                        if b.changed() {
                            self.run(id);
                        }
                    }
                });
            }
        });
        w::group(ui, &t, "Zoom", None, |ui| {
            let b = w::big(ui, &t, "Zoom", "zoom_in", State::default(), true);
            w::menu(&b, false, |ui| self.zoom_menu(ui));
            self.big_cmd(ui, "100%", "size", cmd::ZOOM_100);
            self.big_cmd(ui, "Whole\nPage", "zoom_fit", cmd::ZOOM_FIT);
            self.big_cmd(ui, "Page\nWidth", "zoom_width", cmd::ZOOM_WIDTH);
            self.big_cmd(ui, "Selected\nObjects", "select", cmd::ZOOM_SELECTION);
        });
        w::group(ui, &t, "Window", None, |ui| {
            let b = w::big(ui, &t, "Colour\nTheme", "palette", State::default(), true);
            w::menu(&b, false, |ui| {
                for th in crate::theme::AppTheme::ALL {
                    if w::check(ui, th.label(), self.prefs.theme == th) {
                        self.prefs.theme = th;
                        self.save_prefs();
                    }
                }
            });
            let b = w::big(ui, &t, "Units", "ruler", State::default(), true);
            w::menu(&b, false, |ui| self.unit_menu(ui));
        });
        w::group(ui, &t, "Macros", None, |ui| {
            self.big_cmd(ui, "Macros", "macros", cmd::MACROS);
        });
    }

    pub fn unit_menu(&mut self, ui: &mut Ui) {
        for (u, name) in [(MeasureUnit::Inches, "Inches"), (MeasureUnit::Centimeters, "Centimetres"), (MeasureUnit::Points, "Points")] {
            if w::check(ui, name, self.prefs.unit == u) {
                self.prefs.unit = u;
                self.save_prefs();
            }
        }
    }

    fn review_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        w::group(ui, &t, "Proofing", None, |ui| {
            self.big_cmd(ui, "Spelling", "spelling", cmd::SPELLING);
            self.big_cmd(ui, "Thesaurus", "thesaurus", cmd::THESAURUS);
            self.big_cmd(ui, "Word\nCount", "count", cmd::WORD_COUNT);
            let on = self.prefs.check_spelling;
            if w::big(ui, &t, "Mark\nMistakes", "underline", State::on(on), false)
                .on_hover_text(tr("Underline misspelled words as you type"))
                .clicked()
            {
                self.prefs.check_spelling = !on;
                self.save_prefs();
            }
        });
        w::group(ui, &t, "Language", None, |ui| {
            let b = w::big(ui, &t, "Language", "language", State::default(), true);
            w::menu(&b, true, |ui| {
                let now = self.s.doc.settings.language.clone();
                let all = self.proof.languages();
                w::heading(ui, &t, "The publication");
                w::gallery(ui, 220.0, 320.0, |ui| {
                    if w::check(ui, "Automatic", now.is_empty()) {
                        self.s.change("Language", |m| m.doc.settings.language.clear());
                    }
                    for tag in &all {
                        if w::check(ui, &pubcraft_proofing::display_name(tag), now == *tag) {
                            self.s.change("Language", |m| m.doc.settings.language.clone_from(tag));
                        }
                    }
                    if all.is_empty() {
                        ui.label(tr("No dictionaries were found on this computer."));
                    }
                });
            });
            self.big_cmd(ui, "Dictionary", "find", cmd::DICTIONARY);
            self.big_cmd(ui, "Translate", "language", cmd::TRANSLATE);
            let here = self.s.text_style().map(|s| s.0.lang);
            let b = w::big(ui, &t, "Selected\nText", "language", State::enabled(here.is_some()), true);
            let b = b.on_hover_text(tr("The language the selected text is in, for spelling and hyphenation"));
            w::menu(&b, false, |ui| {
                let here = here.unwrap_or_default();
                let mut to = None;
                if w::check(ui, "As the publication", here.is_empty()) {
                    to = Some(String::new());
                }
                if w::check(ui, "Do not check", here == crate::proof::NO_LANGUAGE) {
                    to = Some(crate::proof::NO_LANGUAGE.to_owned());
                }
                let mut all: Vec<String> = self.proof.languages();
                let more = pubcraft_core::layout::HYPHENATED.iter().filter(|h| !all.iter().any(|a| pubcraft_proofing::primary(a) == **h));
                let more: Vec<String> = more.map(|h| (*h).to_owned()).collect();
                all.extend(more);
                all.sort_by_key(|tag| pubcraft_proofing::display_name(tag));
                w::gallery(ui, 220.0, 320.0, |ui| {
                    for tag in &all {
                        if w::check(ui, &pubcraft_proofing::display_name(tag), here == *tag) {
                            to = Some(tag.clone());
                        }
                    }
                });
                if let Some(lang) = to {
                    self.s.format("Language", &CharPatch { lang: Some(lang), ..Default::default() });
                }
            });
        });
        w::group(ui, &t, "Checks", None, |ui| {
            self.big_cmd(ui, "Design\nChecker", "checker", cmd::CHECKER);
        });
    }

    fn help_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        w::group(ui, &t, "Help", None, |ui| {
            if w::big(ui, &t, "Keyboard\nShortcuts", "info", State::default(), false).clicked() {
                self.dialogs.push(crate::dialogs::Dialog::Shortcuts(Box::default()));
            }
            if w::big(ui, &t, "About\nPubcraft", "template", State::default(), false).clicked() {
                let text = format!("Pubcraft {}\n\n{}", env!("CARGO_PKG_VERSION"), tr("Desktop publishing in pure Rust."));
                self.dialogs.push(crate::dialogs::Dialog::Message { title: "About Pubcraft".into(), text });
            }
        });
        w::group(ui, &t, "Community", None, |ui| {
            self.big_cmd(ui, "Discord", "discord", cmd::HELP_DISCORD);
        });
    }
}
