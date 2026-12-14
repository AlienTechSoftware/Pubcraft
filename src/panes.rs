//! The panes beside the page: page navigation, the graphics manager and the design checker.

use craft_ui::panes::{Edge, PaneContent, PaneState};
use egui::{Align, Color32, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use pubcraft_core::checker::{DesignIssue, IssueSeverity};
use pubcraft_core::model::*;

use crate::app::App;
use crate::commands as cmd;
use crate::files::Purpose;
use crate::lang::{said, tr, trf, trn};
use crate::widgets as w;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppPane {
    PageNavigation,
    Task,
}

/// What the pane on the right shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPane {
    Graphics,
    Checker,
}

fn mark(ui: &mut Ui, icon: &str, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    w::icon(ui, icon, r, color);
}

impl PaneContent<AppPane> for App {
    fn title(&self, pane: &AppPane) -> String {
        let title = match (pane, self.task) {
            (AppPane::PageNavigation, _) => "Pages",
            (_, Some(TaskPane::Graphics)) => "Graphics Manager",
            _ => "Design Checker",
        };
        tr(title).to_owned()
    }

    fn title_bar(&self, pane: &AppPane) -> bool {
        *pane == AppPane::Task
    }

    fn default_state(&self, pane: &AppPane) -> PaneState {
        match pane {
            AppPane::PageNavigation => PaneState::docked(Edge::Start, 142.0),
            AppPane::Task => PaneState::docked(Edge::End, 264.0),
        }
    }

    fn size_range(&self, pane: &AppPane) -> std::ops::RangeInclusive<f32> {
        match pane {
            AppPane::PageNavigation => 116.0..=260.0,
            AppPane::Task => 200.0..=420.0,
        }
    }

    fn body(&mut self, ui: &mut Ui, pane: &AppPane) {
        match (pane, self.task) {
            (AppPane::PageNavigation, _) => self.page_navigation(ui),
            (_, Some(TaskPane::Graphics)) => self.graphics_manager(ui),
            _ => self.design_checker(ui),
        }
    }
}

impl App {
    fn page_navigation(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Pages")).size(16.0).color(t.accent));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("+").on_hover_text(tr("Insert a blank page")).clicked() {
                    self.run(cmd::INSERT_PAGE);
                }
            });
        });
        ui.add_space(4.0);
        let now = ui.input(|i| i.time);
        let wait = !self.view.settled(self.s.revision, now);
        if wait {
            ui.ctx().request_repaint_after_secs(0.4);
        }
        let [pw, ph] = self.s.doc.page_dims_pt();
        let mut go = None;
        let mut moved = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let wide = (ui.available_width() - 12.0).clamp(60.0, 220.0);
            let size = vec2(wide, (wide * ph / pw).min(wide * 1.8));
            let sections = self.s.doc.sections();
            let many = sections.len() > 1;
            let mut folded = false;
            for i in 0..self.s.doc.pages.len() {
                if let Some(n) = sections.iter().position(|s| many && s.0 == i) {
                    let id = self.s.doc.pages[i].id;
                    folded = self.folded.contains(&id);
                    let last = i + sections[n].1 - 1;
                    let name = trf("Section {n}", &[("n", &(n + 1))]);
                    let (r, head) = ui.allocate_exact_size(vec2(wide + 6.0, 20.0), Sense::click());
                    let text = format!("{name}   {}-{}", self.s.doc.page_label(i), self.s.doc.page_label(last));
                    head.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, !folded, &text));
                    if head.hovered() {
                        ui.painter().rect_filled(r, 3.0, t.accent_soft);
                    }
                    let c = r.left_center() + vec2(8.0, 0.0);
                    let tri = if folded {
                        [vec2(-2.5, -4.0), vec2(3.5, 0.0), vec2(-2.5, 4.0)]
                    } else {
                        [vec2(-4.0, -2.5), vec2(4.0, -2.5), vec2(0.0, 3.5)]
                    };
                    ui.painter().add(egui::Shape::convex_polygon(tri.map(|v| c + v).to_vec(), t.muted_text, Stroke::NONE));
                    ui.painter().text(r.left_center() + vec2(18.0, 0.0), egui::Align2::LEFT_CENTER, &text, egui::FontId::proportional(11.5), t.text);
                    let head = head.on_hover_text(tr(if folded { "Show its pages" } else { "Hide its pages" }));
                    if head.clicked() {
                        folded = !folded;
                        if folded {
                            self.folded.insert(id)
                        } else {
                            self.folded.remove(&id)
                        };
                    }
                    ui.add_space(4.0);
                }
                if folded {
                    continue;
                }
                let on = i == self.s.doc.active_page;
                let edge = if on { t.accent.gamma_multiply(0.6) } else { t.hairline };
                let fill = if on { t.accent_soft } else { t.panel_bg };
                let card = Frame::new().fill(fill).stroke(Stroke::new(1.5, edge)).inner_margin(Margin::same(3)).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                        if ui.is_rect_visible(r) {
                            let id = self.s.doc.pages[i].id;
                            self.pics.page(ui, r, &format!("thumb {id}"), self.s.revision ^ (i as u64) << 40, wait, &self.s.doc, i);
                        }
                        let p = &self.s.doc.pages[i];
                        let plain = p.name.trim().is_empty() || p.name.trim() == (i + 1).to_string() || p.name == format!("Page {}", i + 1);
                        let text = if plain { self.s.doc.page_label(i) } else { format!("{}  {}", self.s.doc.page_label(i), p.name) };
                        ui.add(egui::Label::new(RichText::new(text).size(11.0).color(t.text)).truncate().selectable(false));
                        resp
                    })
                    .inner
                });
                let resp = card.inner.on_hover_text(trf("Page {n}", &[("n", &(i + 1))]));
                if resp.clicked() {
                    go = Some(i);
                }
                resp.dnd_set_drag_payload(i);
                if let Some(from) = resp.dnd_hover_payload::<usize>().filter(|f| **f != i) {
                    let r = card.response.rect;
                    let y = if *from < i { r.bottom() + 4.0 } else { r.top() - 4.0 };
                    ui.painter().hline(r.x_range(), y, Stroke::new(2.5, t.accent));
                }
                if let Some(from) = resp.dnd_release_payload::<usize>() {
                    moved = Some((*from, i));
                }
                resp.context_menu(|ui| {
                    self.s.go_to_page(i);
                    for id in [cmd::INSERT_PAGE, cmd::DUPLICATE_PAGE, cmd::DELETE_PAGE, cmd::SECTION, cmd::RENAME_PAGE, cmd::SPREAD] {
                        self.menu_cmd(ui, id);
                    }
                });
                ui.add_space(8.0);
            }
        });
        if let Some(i) = go {
            self.s.go_to_page(i);
        }
        if let Some((from, to)) = moved.filter(|(a, b)| a != b) {
            self.s.change("Move Page", |m| m.doc.move_page(from, to));
        }
    }

    fn graphics_manager(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let list: Vec<(usize, u64, String, PictureData, [f32; 4])> = self
            .s
            .doc
            .pages
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.objects.iter().map(move |o| (i, o)))
            .filter_map(|(i, o)| match &o.kind {
                PubObjectKind::Picture(p) => Some((i, o.id, o.name.clone(), p.clone(), o.rect_pt)),
                _ => None,
            })
            .collect();
        if list.is_empty() {
            ui.label(tr("This publication has no pictures."));
            return;
        }
        ui.label(trn(list.len(), "{n} picture", "{n} pictures"));
        ui.add_space(4.0);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (page, id, name, p, rect) in list {
                let on = self.s.selection.contains(&id);
                let name = p.edit.source.clone().filter(|s| !s.is_empty()).unwrap_or(name);
                let r = ui.selectable_label(on, RichText::new(tr(&name)).strong());
                let detail = match &p.image_png {
                    None if p.art == PlaceholderArt::Empty => tr("No picture yet").to_owned(),
                    None => tr("Drawn illustration, sharp at any size").to_owned(),
                    Some(b) => {
                        let [l, t, r, bt] = pubcraft_core::picture::clean_crop(p.edit.crop);
                        let dims = image::ImageReader::new(std::io::Cursor::new(b.as_slice()))
                            .with_guessed_format()
                            .ok()
                            .and_then(|r| r.into_dimensions().ok());
                        let (iw, ih) = dims.unwrap_or_default();
                        let dpi = (iw as f32 * (1.0 - l - r) / rect[2].max(1.0)).min(ih as f32 * (1.0 - t - bt) / rect[3].max(1.0)) * 72.0;
                        format!("{iw} \u{d7} {ih}, {} KB, {dpi:.0} DPI", b.len().div_ceil(1024))
                    }
                };
                ui.label(RichText::new(format!("{}  \u{2022}  {detail}", trf("Page {n}", &[("n", &(page + 1))]))).size(11.0).color(t.muted_text));
                if r.clicked() {
                    self.s.reveal(id);
                }
                r.context_menu(|ui| {
                    if w::item(ui, "Go to This Picture") {
                        self.s.reveal(id);
                        ui.close();
                    }
                    if w::item(ui, "Replace...") {
                        self.ask_file(Purpose::ChangePicture(id));
                        ui.close();
                    }
                });
                ui.separator();
            }
        });
    }

    fn design_checker(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let now = ui.input(|i| i.time);
        if self.view.settled(self.s.revision, now) {
            self.check_design();
        } else {
            ui.ctx().request_repaint_after_secs(0.4);
        }
        let issues: Vec<DesignIssue> = self.issues.clone();
        let warnings = issues.iter().filter(|i| i.severity == IssueSeverity::Warning).count();
        if issues.is_empty() {
            ui.horizontal(|ui| {
                mark(ui, "checker", t.accent);
                ui.label(RichText::new(tr("No problems were found.")).color(t.accent));
            });
            return;
        }
        ui.label(trf("{problems} problems, {notes} notes", &[("problems", &warnings), ("notes", &(issues.len() - warnings))]));
        ui.add_space(4.0);
        let mut fix = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for i in &issues {
                let (icon, color) = match i.severity {
                    IssueSeverity::Warning => ("warning", Color32::from_rgb(206, 120, 20)),
                    IssueSeverity::Info => ("info", t.accent),
                };
                ui.horizontal(|ui| {
                    mark(ui, icon, color);
                    ui.add(egui::Label::new(RichText::new(said(&i.title)).strong()).wrap());
                });
                ui.label(RichText::new(format!("{}.  {}", trf("Page {n}", &[("n", &(i.page_index + 1))]), said(&i.detail))).size(11.0));
                ui.horizontal(|ui| {
                    if let Some(id) = i.object_id
                        && ui.small_button("Go to it").clicked()
                    {
                        self.s.reveal(id);
                    }
                    if let Some(f) = i.fix
                        && ui.small_button(tr(f.label())).clicked()
                    {
                        fix = Some(i.clone());
                    }
                });
                ui.separator();
            }
        });
        if let Some(i) = fix {
            self.s.change("Fix Design Problem", |m| m.doc.apply_fix(&i));
        }
    }
}
