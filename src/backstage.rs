//! The File screen: information, templates, opening, saving, printing, exporting and options.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use craft_ui::printing::{Discover, Duplex, Feedback, Labels, Printer};
use egui::{Color32, CornerRadius, Frame, Id, Margin, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use pubcraft_core::export::ImageKind;
use pubcraft_core::model::*;
use pubcraft_core::pdf::{self, PdfOptions};
use pubcraft_core::sheets::{self, SheetRenderer};

use crate::app::App;
use crate::commands as cmd;
use crate::dialogs::{form, row};
use crate::files::{After, ExportAs, PdfOptionsChoice, Purpose, templates_dir};
use crate::lang::{tr, trf};
use crate::theme::AppTheme;
use crate::widgets as w;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackstageTab {
    Info,
    New,
    Open,
    Save,
    SaveAs,
    Print,
    Export,
    Options,
}

impl BackstageTab {
    pub const ALL: [Self; 8] = [Self::Info, Self::New, Self::Open, Self::Save, Self::SaveAs, Self::Print, Self::Export, Self::Options];

    pub fn label(self) -> &'static str {
        match self {
            Self::Info => "Info",
            Self::New => "New",
            Self::Open => "Open",
            Self::Save => "Save",
            Self::SaveAs => "Save As",
            Self::Print => "Print",
            Self::Export => "Export",
            Self::Options => "Options",
        }
    }
}

pub struct Backstage {
    search: String,
    /// Pages to print or export, as typed; empty for all.
    range: String,
    pub merge: bool,
    sheet: usize,
    dpi: f32,
    all_pages: bool,
    transparent: bool,
    press: bool,
    archive: bool,
    locked: bool,
    /// Never kept anywhere.
    lock: pdf::Lock,
}

impl Default for Backstage {
    fn default() -> Self {
        Self {
            search: String::new(),
            range: String::new(),
            merge: false,
            sheet: 0,
            dpi: 300.0,
            all_pages: false,
            transparent: false,
            press: false,
            archive: false,
            locked: false,
            lock: pdf::Lock::default(),
        }
    }
}

fn card(ui: &mut Ui, t: &crate::theme::ThemeTokens, icon: &str, title: &str, text: &str) -> bool {
    let mut hit = false;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(78.0, 62.0), egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.set_min_width(78.0);
            hit = w::big(ui, t, title, icon, w::State::default(), false).clicked();
        });
        ui.vertical(|ui| {
            ui.set_max_width(360.0);
            ui.label(RichText::new(tr(title).replace('\n', " ")).size(14.0).color(t.accent));
            ui.label(tr(text));
        });
    });
    ui.add_space(14.0);
    hit
}

fn discover() -> Discover {
    Box::new(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let found = craft_print::printers().into_iter().map(|p| Printer { name: p.name, label: p.description, default: p.default }).collect();
            let _ = tx.send(found);
        });
        rx
    })
}

impl App {
    pub fn show_backstage(&mut self, ui: &mut Ui, tab: BackstageTab) {
        let t = self.theme;
        let rail = Frame::new().fill(t.title_bg).inner_margin(Margin::symmetric(0, 12));
        egui::Panel::left("pubcraft_backstage_rail").exact_size(136.0).resizable(false).frame(rail).show_separator_line(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                ui.painter().circle_stroke(r.center(), 14.0, Stroke::new(1.5, Color32::WHITE));
                let (c, pen) = (r.center(), Stroke::new(1.8, Color32::WHITE));
                for to in [vec2(6.5, 0.0), vec2(-1.0, -5.5), vec2(-1.0, 5.5)] {
                    ui.painter().line_segment([c + vec2(-6.5, 0.0), c + to], pen);
                }
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Back"));
                if resp.on_hover_text(tr("Back to the publication")).clicked() {
                    self.backstage = None;
                }
            });
            ui.add_space(14.0);
            let entry = |ui: &mut Ui, label: &str, on: bool| {
                let b = egui::Button::new(RichText::new(format!("    {}", tr(label))).color(Color32::WHITE).size(13.0))
                    .fill(if on { Color32::from_white_alpha(38) } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::ZERO)
                    .min_size(vec2(136.0, 34.0));
                ui.add(b).clicked()
            };
            for x in BackstageTab::ALL {
                if entry(ui, x.label(), x == tab) {
                    if x == BackstageTab::Save {
                        self.backstage = None;
                        self.run(cmd::SAVE);
                    } else {
                        self.backstage = Some(x);
                    }
                }
            }
            ui.add_space(10.0);
            if entry(ui, "Close", false) {
                self.backstage = None;
            }
        });
        egui::CentralPanel::default().frame(Frame::new().fill(t.panel_bg).inner_margin(Margin::same(28))).show(ui, |ui| {
            ui.label(RichText::new(tr(tab.label())).size(28.0).color(t.text));
            ui.add_space(14.0);
            match tab {
                BackstageTab::Info => self.info(ui),
                BackstageTab::New => self.new_page(ui),
                BackstageTab::Open => self.open_page(ui),
                BackstageTab::Save | BackstageTab::SaveAs => {
                    if let Some(p) = &self.s.doc.file_path {
                        ui.label(trf("Saved at {file}", &[("file", &p)]));
                        ui.add_space(10.0);
                    }
                    if card(ui, &t, "save", "Pubcraft\nPublication", "Keeps everything: pages, pictures, masters, recipients and settings.") {
                        self.ask_file(Purpose::SaveAs(After::Nothing));
                    }
                    if card(ui, &t, "template", "Template", "A starting point that shows up under New.") {
                        self.ask_file(Purpose::Export(ExportAs::Template));
                    }
                }
                BackstageTab::Print => self.print_page(ui),
                BackstageTab::Export => self.export_page(ui),
                BackstageTab::Options => {
                    ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| self.options(ui));
                }
            }
        });
    }

    fn info(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(460.0);
                let b = &self.s.doc.business_info;
                let about = format!("{}\n{}, {}\n{}  {}", b.organization, b.individual, b.job_title, b.phone, b.email);
                if card(ui, &t, "info", "Business\nInformation", &about) {
                    self.run(cmd::BUSINESS_INFO);
                }
                if card(
                    ui,
                    &t,
                    "checker",
                    "Design\nChecker",
                    "Find problems before printing or exporting: text that does not fit, pictures too coarse to print, empty frames.",
                ) {
                    self.backstage = None;
                    self.task = Some(crate::panes::TaskPane::Checker);
                }
                if card(ui, &t, "pack", "Pack and Go", "The publication, a PDF and its pictures in one file for a print shop or another computer.") {
                    self.ask_file(Purpose::Export(ExportAs::Pack));
                }
                self.older_versions(ui);
            });
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(tr("Properties")).size(15.0));
                ui.add_space(8.0);
                form(ui, "properties", |ui| {
                    let mut d = (
                        self.s.doc.title.clone(),
                        self.s.doc.settings.author.clone(),
                        self.s.doc.settings.subject.clone(),
                        self.s.doc.settings.keywords.clone(),
                    );
                    let was = d.clone();
                    for (label, v) in [("Title", &mut d.0), ("Author", &mut d.1), ("Subject", &mut d.2), ("Keywords", &mut d.3)] {
                        row(ui, label, |ui| ui.add(egui::TextEdit::singleline(v).desired_width(230.0)));
                    }
                    if d != was {
                        self.s.change("Properties", |m| {
                            let s = &mut m.doc.settings;
                            (m.doc.title, s.author, s.subject, s.keywords) = d;
                        });
                    }
                    let [pw, ph] = self.s.doc.page_dims_pt();
                    let u = self.prefs.unit;
                    for (label, v) in [
                        ("Pages", self.s.doc.pages.len().to_string()),
                        ("Page size", format!("{} \u{d7} {}", u.format(pw), u.format(ph))),
                        ("Words", self.s.doc.word_count().to_string()),
                        (
                            "Colour scheme",
                            if self.s.doc.settings.custom_colors.is_some() {
                                tr("Custom").to_owned()
                            } else {
                                tr(self.s.doc.color_scheme.name()).to_owned()
                            },
                        ),
                        ("Fonts", self.s.doc.font_scheme.clone()),
                    ] {
                        row(ui, label, |ui| ui.label(v));
                    }
                });
            });
        });
    }

    /// What earlier saves of this file held.
    fn older_versions(&mut self, ui: &mut Ui) {
        let Some(file) = self.s.doc.file_path.clone() else { return };
        let all = crate::versions::root().filter(|_| !self.snapshot).map(|r| crate::versions::list(&r, Path::new(&file))).unwrap_or_default();
        if all.is_empty() {
            return;
        }
        let mut open = None;
        ui.label(RichText::new(tr("Older Versions")).size(14.0).color(self.theme.accent));
        ScrollArea::vertical().id_salt("versions").max_height(120.0).show(ui, |ui| {
            for v in all {
                let label = format!("{}  ({} KB)", v.when.format("%-d %B %Y, %H:%M"), v.bytes.div_ceil(1024));
                if ui.link(label).on_hover_text(tr("Open it as a new publication")).clicked() {
                    open = Some(v);
                }
            }
        });
        ui.add_space(14.0);
        if let Some(v) = open {
            match pubcraft_core::store::open(&v.path) {
                Ok(mut d) => {
                    d.title = format!("{} {}", pubcraft_core::export::file_stem(&self.s.doc.title), v.when.format("%Y-%m-%d %H.%M"));
                    (d.file_path, d.dirty) = (None, true);
                    self.leave(After::Replace(Box::new(d)));
                }
                Err(e) => self.fail("Older Versions", e),
            }
        }
    }

    fn new_page(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.add(egui::TextEdit::singleline(&mut self.back.search).hint_text(tr("Search templates")).desired_width(340.0));
        ui.add_space(12.0);
        let q = self.back.search.to_lowercase();
        let locale = self.ui_locale();
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            w::heading(ui, &t, "Ready-made");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                for k in TemplateKind::ALL {
                    if q.is_empty() || format!("{} {}", tr(k.label()), tr(k.subtitle())).to_lowercase().contains(&q) {
                        let r = w::tile(ui, &t, vec2(156.0, 172.0), k.label(), k.subtitle(), false, |ui, r| self.template_picture(ui, r, k, locale));
                        if r.clicked() {
                            chosen = Some(Ok(k));
                        }
                    }
                }
            });
            let own = own_templates();
            if !own.is_empty() {
                w::heading(ui, &t, "Yours");
                for p in own {
                    let name = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if (q.is_empty() || name.to_lowercase().contains(&q)) && ui.button(&name).clicked() {
                        chosen = Some(Err(p));
                    }
                }
            }
        });
        match chosen {
            Some(Ok(k)) => {
                let mut d = Publication::from_template_with_locale(k, locale);
                if let Some((_, b)) = self.prefs.business.first() {
                    d.business_info = b.clone();
                }
                self.leave(After::Replace(Box::new(d)));
            }
            Some(Err(p)) => match pubcraft_core::store::open(&p) {
                Ok(mut d) => {
                    d.file_path = None;
                    self.leave(After::Replace(Box::new(d)));
                }
                Err(e) => self.fail("Template", e),
            },
            None => {}
        }
    }

    fn open_page(&mut self, ui: &mut Ui) {
        let t = self.theme;
        if card(ui, &t, "open", "Browse", "Open a publication from this computer.") {
            self.run(cmd::OPEN);
        }
        w::heading(ui, &t, "Recent");
        if self.prefs.recent.is_empty() {
            ui.label(tr("Publications you open or save are listed here."));
        }
        let mut open = None;
        for p in &self.prefs.recent {
            let path = Path::new(p);
            let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let there = path.is_file();
            let r = ui.add_enabled(there, egui::Button::new(RichText::new(name).size(14.0)).frame(false));
            ui.label(RichText::new(p).size(11.0).color(t.muted_text));
            ui.add_space(6.0);
            if r.on_disabled_hover_text(tr("This file is no longer there")).clicked() {
                open = Some(path.to_path_buf());
            }
        }
        if let Some(p) = open {
            self.open_path(&p);
        }
    }

    /// The pages typed, the sheets they make, or what is wrong with them.
    fn pages_chosen(&self) -> Result<Option<Vec<usize>>, String> {
        if self.back.range.trim().is_empty() {
            return Ok(None);
        }
        sheets::parse_range(&self.back.range, self.s.doc.pages.len()).map(Some)
    }

    fn sheet_settings(&mut self, ui: &mut Ui) {
        let mut s = self.s.doc.settings.print.clone();
        let was = s.clone();
        form(ui, "sheets", |ui| {
            row(ui, "Pages", |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.back.range).hint_text(tr("All, or 1-3, 5")).desired_width(120.0));
            });
            row(ui, "Layout", |ui| {
                egui::ComboBox::from_id_salt("sheet layout").selected_text(tr(s.layout.label())).width(190.0).show_ui(ui, |ui| {
                    for l in SheetLayout::ALL {
                        ui.selectable_value(&mut s.layout, l, tr(l.label()));
                    }
                });
            });
            row(ui, "Paper", |ui| {
                let sizes = [
                    PageSizePreset::Letter,
                    PageSizePreset::Legal,
                    PageSizePreset::Tabloid,
                    PageSizePreset::A4,
                    PageSizePreset::A3,
                    PageSizePreset::A5,
                ];
                let name = s.paper.map_or("Same as the page", |p| {
                    sizes
                        .iter()
                        .find(|x| {
                            let [a, b] = x.size_pt();
                            [a, b] == p || [b, a] == p
                        })
                        .map_or("Custom", |x| x.label())
                });
                egui::ComboBox::from_id_salt("paper").selected_text(tr(name)).width(190.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.paper, None, tr("Same as the page"));
                    for x in sizes {
                        ui.selectable_value(&mut s.paper, Some(x.size_pt()), tr(x.label()));
                    }
                });
                if let Some(p) = &mut s.paper
                    && ui.button(tr("Turn")).on_hover_text(tr("Portrait or landscape paper")).clicked()
                {
                    p.swap(0, 1);
                }
            });
            if matches!(s.layout, SheetLayout::CopiesPerSheet | SheetLayout::MultiplePages | SheetLayout::Tiled) {
                row(ui, "Gap", |ui| self.length(ui, &mut s.gap, 0.0..=144.0));
                row(ui, "Margin", |ui| self.length(ui, &mut s.margin, 0.0..=144.0));
            }
            row(ui, "For the press", |ui| ui.checkbox(&mut s.crop_marks, tr("Crop marks")));
            row(ui, "Bleed", |ui| self.length(ui, &mut s.bleed, 0.0..=72.0));
            row(ui, "Colour", |ui| ui.checkbox(&mut s.grayscale, tr("Shades of grey")));
            row(ui, "Inks", |ui| {
                egui::ComboBox::from_id_salt("inks").selected_text(tr(s.inks.label())).width(190.0).show_ui(ui, |ui| {
                    for m in InkMode::ALL {
                        ui.selectable_value(&mut s.inks, m, tr(m.label()));
                    }
                });
            });
            if s.inks.has_spots() {
                self.spot_inks(ui, &mut s.spots);
            }
            if s.inks != InkMode::Rgb {
                row(ui, "", |ui| {
                    ui.checkbox(&mut s.separations, tr("Separations"))
                        .on_hover_text(tr("A sheet in shades of grey for every ink, to make the plates from"))
                });
            } else {
                s.separations = false;
            }
            if !self.s.doc.mail_merge.rows.is_empty() {
                row(ui, "Merge", |ui| ui.checkbox(&mut self.back.merge, tr("One copy for every recipient")));
            } else {
                self.back.merge = false;
            }
        });
        if s != was {
            self.s.change("Print Settings", |m| m.doc.settings.print = s);
        }
    }

    fn spot_inks(&mut self, ui: &mut Ui, inks: &mut Vec<SpotInk>) {
        let (t, p) = (self.theme, self.s.doc.palette());
        let mut gone = None;
        for (i, ink) in inks.iter_mut().enumerate() {
            row(ui, if i == 0 { "Spot inks" } else { "" }, |ui| {
                ui.push_id(i, |ui| {
                    if let Some(c) = w::color_menu(ui, &t, &p, ("How the ink looks", "fill"), Some(ink.color), None) {
                        ink.color = [c[0], c[1], c[2], 255];
                    }
                    ui.add(egui::TextEdit::singleline(&mut ink.name).desired_width(110.0).char_limit(60))
                        .on_hover_text(tr("The ink's name at the printer's"));
                    if w::tool(ui, &t.icon_button_style(), "Remove this ink", "delete", w::State::default()).clicked() {
                        gone = Some(i);
                    }
                });
            });
        }
        if let Some(i) = gone {
            inks.remove(i);
        }
        let room = inks.len() < pubcraft_core::press::MAX_SPOTS;
        let add = egui::Button::new(tr("Add an ink"));
        row(ui, "", |ui| {
            if ui.add_enabled(room, add).on_hover_text(tr("Colours that are a tint of an ink are printed with it")).clicked() {
                let used = |c: &Rgba| inks.iter().any(|i| i.color[..3] == c[..3]);
                let color = [p.primary, p.secondary].into_iter().find(|c| !used(c)).unwrap_or([200, 60, 40, 255]);
                inks.push(SpotInk { name: trf("Spot {n}", &[("n", &(inks.len() + 1))]), color });
            }
        });
    }

    fn print_page(&mut self, ui: &mut Ui) {
        let t = self.theme;
        self.print.poll(&self.ctx);
        let pages = self.pages_chosen();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(330.0);
                let can = self.print.ready() && pages.is_ok();
                let b = egui::Button::new(RichText::new(tr("Print")).size(15.0).strong()).min_size(vec2(96.0, 46.0));
                if ui.add_enabled(can, b).clicked() {
                    self.print_now(pages.clone().unwrap_or(None));
                }
                ui.add_space(8.0);
                let labels = Labels {
                    printer: tr("Printer"),
                    select_printer: tr("Select a printer"),
                    refresh: tr("Look again"),
                    copies: tr("Copies"),
                    printer_default: tr("Printer's default"),
                    duplex: tr("Two-sided"),
                    one_sided: tr("One side"),
                    long_edge: tr("Both sides, long edge"),
                    short_edge: tr("Both sides, short edge"),
                    grayscale: tr("Shades of grey"),
                };
                self.print.show(ui, Id::unique("pubcraft_print_ui"), &discover(), &labels);
                if let Some(m) = &self.print.message {
                    ui.label(match m {
                        Feedback::FindingPrinters => tr("Looking for printers...").to_owned(),
                        Feedback::NoPrinters => tr("No printers were found.").to_owned(),
                        Feedback::DiscoveryFailed => tr("The printers could not be listed.").to_owned(),
                        Feedback::Submitting => tr("Sending to the printer...").to_owned(),
                        Feedback::Submitted(s) => format!("{} {s}", tr("Sent to the printer.")),
                        Feedback::Failed(e) => trf("Printing failed: {error}", &[("error", &e)]),
                        Feedback::WorkerStopped => tr("Printing stopped unexpectedly.").to_owned(),
                    });
                }
                ui.separator();
                self.sheet_settings(ui);
                if let Err(e) = &pages {
                    ui.colored_label(Color32::from_rgb(190, 50, 40), e);
                }
            });
            ui.separator();
            ui.vertical_centered(|ui| self.sheet_preview(ui, pages.unwrap_or(None), &t));
        });
    }

    fn sheet_preview(&mut self, ui: &mut Ui, pages: Option<Vec<usize>>, t: &crate::theme::ThemeTokens) {
        let set = self.s.doc.settings.print.clone();
        let jobs = sheets::jobs(&self.s.doc, pages.as_deref(), self.back.merge);
        let plan = sheets::plan(&self.s.doc, &set, &jobs);
        if plan.is_empty() {
            ui.label(tr("There is nothing to print."));
            return;
        }
        self.back.sheet = self.back.sheet.min(plan.len() - 1);
        let sheet = &plan[self.back.sheet];
        let u = self.prefs.unit;
        ui.horizontal(|ui| {
            let style = t.icon_button_style();
            if w::tool(ui, &style, "Previous sheet", "prev", w::State::enabled(self.back.sheet > 0)).clicked() {
                self.back.sheet -= 1;
            }
            ui.label(format!(
                "{}   {} \u{d7} {}",
                trf("Sheet {n} of {all}", &[("n", &(self.back.sheet + 1)), ("all", &plan.len())]),
                u.format(sheet.size[0]),
                u.format(sheet.size[1])
            ));
            if w::tool(ui, &style, "Next sheet", "next", w::State::enabled(self.back.sheet + 1 < plan.len())).clicked() {
                self.back.sheet += 1;
            }
        });
        let room = ui.available_size() - vec2(10.0, 16.0);
        let (r, _) = ui.allocate_exact_size(room.max(vec2(80.0, 80.0)), Sense::hover());
        let mut h = std::hash::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        (self.s.revision, self.back.sheet, self.back.merge, &self.back.range, room.y as i32).hash(&mut h);
        let record = self.s.doc.preview_record();
        let doc = &self.s.doc;
        let at = self.pics.show(ui, r.shrink(6.0), "print preview", h.finish(), false, true, || {
            SheetRenderer::new(doc, set, pubcraft_core::render::RenderOptions { record, ..Default::default() }).sheet(sheet)
        });
        ui.painter().rect_stroke(at, 0.0, Stroke::new(1.0, t.hairline), egui::StrokeKind::Outside);
    }

    fn print_now(&mut self, pages: Option<Vec<usize>>) {
        let mut o = PdfOptions { pages, merge: self.back.merge, settings: self.s.doc.settings.print.clone(), ..Default::default() };
        if !o.merge {
            o.render.record = self.s.doc.preview_record();
        }
        let (doc, s) = (self.s.doc.clone(), self.print.settings.clone());
        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        if self.print.begin(rx).is_err() {
            return;
        }
        std::thread::spawn(move || {
            let job = craft_print::Job {
                printer: (!s.printer.is_empty()).then_some(s.printer),
                copies: s.copies,
                collate: true,
                duplex: s.duplex.map(|d| match d {
                    Duplex::Off => craft_print::Duplex::Off,
                    Duplex::LongEdge => craft_print::Duplex::LongEdge,
                    Duplex::ShortEdge => craft_print::Duplex::ShortEdge,
                }),
                scaling: craft_print::Scaling::ShrinkToFit,
                grayscale: s.grayscale,
                title: doc.title.clone(),
                options: Vec::new(),
            };
            let sent = pdf::export_with(&doc, &o).map_err(|e| e.to_string()).and_then(|b| craft_print::submit(&b, &job).map_err(|e| e.to_string()));
            let _ = tx.send(sent);
            ctx.request_repaint();
        });
    }

    fn export_page(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let pages = self.pages_chosen();
        let mut go = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(430.0);
                    if card(ui, &t, "pdf", "PDF", "Sharp at any size, with its fonts, links and bookmarks. The one to send to a print shop.")
                        && let Ok(p) = &pages
                    {
                        let settings = if self.back.press { self.s.doc.settings.print.clone() } else { PrintSettings::default() };
                        go = Some(ExportAs::Pdf(Box::new(PdfOptionsChoice {
                            pages: p.clone(),
                            merge: self.back.merge,
                            archive: self.back.archive,
                            lock: if self.back.locked && !self.back.archive { self.back.lock.clone() } else { pdf::Lock::default() },
                            settings,
                        })));
                    }
                    ui.checkbox(&mut self.back.archive, tr("For keeping (PDF/A)"))
                        .on_hover_text(tr("PDF/A-2b holds everything it needs to look the same in many years"));
                    if !self.back.archive {
                        ui.checkbox(&mut self.back.locked, tr("Lock with a password"));
                    }
                    if self.back.locked && !self.back.archive {
                        let lock = &mut self.back.lock;
                        let field = |ui: &mut Ui, v: &mut String| ui.add(egui::TextEdit::singleline(v).password(true).desired_width(160.0));
                        form(ui, "pdf lock", |ui| {
                            row(ui, "To open it", |ui| field(ui, &mut lock.open));
                            row(ui, "To change it", |ui| field(ui, &mut lock.change));
                        });
                        ui.add_enabled_ui(!lock.change.is_empty(), |ui| {
                            ui.checkbox(&mut lock.no_printing, tr("Nobody else may print it"));
                            ui.checkbox(&mut lock.no_copying, tr("Nobody else may copy from it"));
                        });
                        ui.label(
                            RichText::new(tr("Nobody can open the file again without the password, Pubcraft neither."))
                                .size(11.0)
                                .color(t.muted_text),
                        );
                    }
                    ui.checkbox(&mut self.back.press, tr("Use these sheet and ink settings"));
                    if self.back.press || !self.s.doc.mail_merge.rows.is_empty() {
                        self.sheet_settings(ui);
                    } else {
                        form(ui, "pdf pages", |ui| {
                            row(ui, "Pages", |ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.back.range).hint_text(tr("All, or 1-3, 5")).desired_width(120.0))
                            });
                        });
                    }
                    if let Err(e) = &pages {
                        ui.colored_label(Color32::from_rgb(190, 50, 40), e);
                    }
                });
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.set_width(430.0);
                    ui.label(RichText::new(tr("Pictures of the pages")).size(14.0).color(t.accent));
                    form(ui, "pictures", |ui| {
                        row(ui, "Resolution", |ui| {
                            for d in [96.0, 150.0, 300.0, 600.0] {
                                ui.selectable_value(&mut self.back.dpi, d, format!("{d:.0} DPI"));
                            }
                        });
                        row(ui, "Pages", |ui| {
                            ui.selectable_value(&mut self.back.all_pages, false, tr("This page"));
                            ui.selectable_value(&mut self.back.all_pages, true, tr("All pages"));
                        });
                        row(ui, "Paper", |ui| ui.checkbox(&mut self.back.transparent, tr("Transparent, where the format can")));
                    });
                    ui.horizontal(|ui| {
                        for k in ImageKind::ALL {
                            if ui.button(k.extension().to_uppercase()).clicked() {
                                go = Some(ExportAs::Image {
                                    kind: k,
                                    dpi: self.back.dpi,
                                    all: self.back.all_pages,
                                    transparent: self.back.transparent,
                                });
                            }
                        }
                    });
                    ui.add_space(16.0);
                    if card(ui, &t, "envelope", "E-mail", "A message with the pages in it or a PDF attached, for your mail program to send.") {
                        self.backstage = None;
                        self.run(cmd::SEND_MAIL);
                    }
                    for (icon, title, text, how) in [
                        ("web", "Web Page", "One file any browser can open.", ExportAs::Html),
                        ("print", "XPS\nDocument", "Pages for the XPS viewer and printers of Windows.", ExportAs::Xps),
                        ("print", "PostScript", "Pages for older printers and print shops.", ExportAs::PostScript),
                        ("file_text", "Word\nDocument", "The text and tables, to go on with in a word processor.", ExportAs::Word),
                        ("file_text", "Rich Text", "The text with its formatting, for other programs.", ExportAs::Rtf),
                        ("file_text", "Plain Text", "Only the words.", ExportAs::Text),
                        ("pack", "Pack and Go", "The publication, a PDF and its pictures in one file.", ExportAs::Pack),
                    ] {
                        if card(ui, &t, icon, title, text) {
                            go = Some(how);
                        }
                    }
                });
            });
        });
        if let Some(how) = go {
            self.ask_file(Purpose::Export(how));
        }
    }

    fn ribbon_options(&mut self, ui: &mut Ui) {
        use crate::ribbon::Tab;
        let mut order = Tab::ordered(&self.prefs.ribbon_order);
        for i in 0..order.len() {
            let tab = order[i];
            let mut visible = tab == Tab::Home || !self.prefs.ribbon_hidden.contains(&tab);
            let (up, down) = ui
                .horizontal(|ui| {
                    if ui.add_enabled(tab != Tab::Home, egui::Checkbox::new(&mut visible, tr(tab.label()))).changed() {
                        self.prefs.ribbon_hidden.retain(|t| *t != tab);
                        if !visible {
                            self.prefs.ribbon_hidden.push(tab);
                        }
                    }
                    (
                        ui.add_enabled(i > 0, egui::Button::new(tr("Up"))).clicked(),
                        ui.add_enabled(i + 1 < order.len(), egui::Button::new(tr("Down"))).clicked(),
                    )
                })
                .inner;
            if up || down {
                order.swap(i, if up { i - 1 } else { i + 1 });
                break;
            }
        }
        self.prefs.ribbon_order = order;
        ui.label(tr("Custom Commands"));
        self.prefs.ribbon_commands.retain(|id| {
            let Some((_, label, _, _)) = cmd::COMMANDS.iter().find(|c| c.0 == id) else { return false };
            !ui.horizontal(|ui| {
                ui.label(tr(label));
                ui.button(tr("Remove")).clicked()
            })
            .inner
        });
        egui::ComboBox::from_id_salt("ribbon command").selected_text(tr("Add Command")).show_ui(ui, |ui| {
            for (id, label, _, _) in cmd::COMMANDS {
                if !self.prefs.ribbon_commands.iter().any(|saved| saved == id) && ui.button(tr(label)).clicked() {
                    self.prefs.ribbon_commands.push((*id).to_owned());
                    ui.close();
                }
            }
        });
        if ui.button(tr("Reset Ribbon")).clicked() {
            self.prefs.ribbon_order = Tab::MAIN.to_vec();
            self.prefs.ribbon_hidden.clear();
            self.prefs.ribbon_commands.clear();
        }
    }

    fn options(&mut self, ui: &mut Ui) {
        let was = self.prefs.clone();
        form(ui, "options", |ui| {
            row(ui, "Theme", |ui| {
                egui::ComboBox::from_id_salt("theme").selected_text(tr(self.prefs.theme.label())).show_ui(ui, |ui| {
                    for t in AppTheme::ALL {
                        ui.selectable_value(&mut self.prefs.theme, t, tr(t.label()));
                    }
                });
            });
            row(ui, "Interface scale", |ui| {
                let label = |scale| match scale {
                    None => tr("System default").to_owned(),
                    Some(n) => format!("{n}%"),
                };
                egui::ComboBox::from_id_salt("interface_scale").selected_text(label(self.prefs.ui_scale)).show_ui(ui, |ui| {
                    for scale in [None, Some(100), Some(125), Some(150), Some(175), Some(200)] {
                        ui.selectable_value(&mut self.prefs.ui_scale, scale, label(scale));
                    }
                });
            });
            row(ui, "Measurements", |ui| {
                for (u, n) in [(MeasureUnit::Inches, "Inches"), (MeasureUnit::Centimeters, "Centimetres"), (MeasureUnit::Points, "Points")] {
                    ui.selectable_value(&mut self.prefs.unit, u, tr(n));
                }
            });
            row(ui, "Language", |ui| {
                let name = |code: &str| crate::lang::all().find(|l| l.0 == code).map_or(tr("The computer\u{2019}s"), |l| l.1);
                egui::ComboBox::from_id_salt("language").selected_text(name(&self.prefs.language)).width(190.0).show_ui(ui, |ui| {
                    for code in std::iter::once("").chain(crate::lang::all().map(|l| l.0)) {
                        ui.selectable_value(&mut self.prefs.language, code.to_owned(), name(code));
                    }
                });
            });
            row(ui, "Spelling", |ui| ui.checkbox(&mut self.prefs.check_spelling, tr("Underline misspelled words")));
            row(ui, "Window", |ui| {
                ui.checkbox(&mut self.prefs.show_rulers, tr("Rulers"));
                ui.checkbox(&mut self.prefs.show_nav_pane, tr("Page navigation"));
                ui.checkbox(&mut self.prefs.show_classic_menu, tr("Menu bar"));
            });
            row(ui, "Older versions", |ui| {
                ui.add(egui::DragValue::new(&mut self.prefs.versions).range(0..=50));
                ui.label(tr("kept of each file when it is saved"));
            });
            row(ui, "Shortcuts", |ui| {
                if ui.button(tr("Change them\u{2026}")).clicked() {
                    self.dialogs.push(crate::dialogs::Dialog::Shortcuts(Box::default()));
                }
            });
            row(ui, "Updates", |ui| self.update_options(ui));
            row(ui, "Recent files", |ui| {
                if ui.button(tr("Forget them")).clicked() {
                    self.prefs.recent.clear();
                }
            });
        });
        egui::CollapsingHeader::new(tr("Customize Ribbon"))
            .default_open(self.snapshot && self.startup.scene.as_deref().is_some_and(|s| s.split(',').any(|p| p == "ribbon-options")))
            .show(ui, |ui| self.ribbon_options(ui));
        if self.prefs.language != was.language {
            crate::lang::set(&self.prefs.language);
            crate::theme::add_symbols(ui.ctx());
        }
        if self.prefs != was {
            self.save_prefs();
        }
    }
}

/// Templates the user saved.
fn own_templates() -> Vec<PathBuf> {
    let Some(dir) = templates_dir() else { return Vec::new() };
    let mut out: Vec<PathBuf> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "pubx")).collect();
    out.sort();
    out
}
