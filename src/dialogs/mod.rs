//! Dialog boxes. Each keeps what is typed into it until it is confirmed; only finding and
//! spelling and dictionary lookup stay open beside the page.

mod format;
mod insert;
mod language;
mod macros;
mod mail_delivery;
mod merge;
mod page;
mod picture_sources;
mod proof;

use egui::{Align2, Id, Key, Modal, RichText, Ui, vec2};
use pubcraft_core::gallery::PartCategory;
use pubcraft_core::layout::{CharStyle, ParaStyle};
use pubcraft_core::merge::FilterRule;
use pubcraft_core::model::*;
use pubcraft_core::ops::{FindOptions, Found};

use crate::app::App;
use crate::files::After;
use crate::lang::{tr, trf};

pub enum Dialog {
    Message { title: String, text: String },
    Shortcuts(Box<craft_keymap::ui::DialogState>),
    Unsaved(After),
    Recover(Box<Publication>),
    Autoflow,

    GoToPage(String),
    InsertPages { count: u32, after: bool, copy: bool },
    PageOptions { name: String, section: Option<PageSection> },
    PageSetup { size: PageSizePreset, orientation: Orientation, scale: bool },
    Guides(Box<(Margins, GridGuides, BaselineGuides)>),
    HeaderFooter { master: u64, header: String, footer: String, number: bool },
    RenameMaster { id: u64, name: String },
    Colors(Box<ColorPalette>),
    Fonts { head: String, body: String },

    Table { rows: usize, cols: usize },
    OnlinePictures(Box<picture_sources::OnlinePictures>),
    ScanPicture(Box<picture_sources::ScanPicture>),
    QrCode(String),
    Symbol { font: String, block: usize, find: String },
    DateTime { update: bool, locale: pubcraft_core::dates::Locale },
    Hyperlink { text: String, link: String, letters: bool, kind: usize },
    Bookmark { id: Option<u64>, name: String },
    Business(Box<(BusinessInfo, String)>),
    KeepBlock { name: String, category: PartCategory },
    WordArt { id: u64, text: String },
    Block { id: u64, title: String, body: String },

    Font { was: CharStyle, now: CharStyle },
    Paragraph { was: ParaStyle, now: ParaStyle },
    Object(Box<(PubObject, PubObject)>),
    NewStyle(String),

    Recipients { column: usize, rule: usize, value: String, name: String },
    FinishMerge,
    Mail { options: Box<pubcraft_core::mail::MailOptions>, merge: bool },
    MailDelivery(Box<mail_delivery::MailDeliveryState>),

    Find(Box<Find>),
    Spelling(Box<Spelling>),
    Thesaurus { word: String, find: String },
    Dictionary(Box<language::Dictionary>),
    Translation(Box<language::Translation>),
    Macros(Box<macros::MacrosState>),
    Update,
}

#[derive(Default)]
pub struct Find {
    pub text: String,
    pub with: String,
    pub replace: bool,
    pub opts: FindOptions,
    pub at: Option<Found>,
    pub said: String,
}

#[derive(Default)]
pub struct Spelling {
    pub at: Option<Found>,
    pub word: String,
    /// The language it was checked in.
    pub lang: String,
    pub to: String,
    pub suggestions: Vec<String>,
    /// Passed over in this run.
    pub skipped: Vec<(u64, usize)>,
    pub looked: bool,
}

/// What a dialog wants after a frame.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Keep,
    Close,
}

/// The filters of the recipient list, by name.
pub const RULES: [(&str, fn(String) -> FilterRule); 7] = [
    ("Equal to", FilterRule::Equals),
    ("Not equal to", FilterRule::NotEquals),
    ("Contains", FilterRule::Contains),
    ("Is blank", |_| FilterRule::IsBlank),
    ("Is not blank", |_| FilterRule::IsNotBlank),
    ("Greater than", FilterRule::GreaterThan),
    ("Less than", FilterRule::LessThan),
];

/// The only button of a dialog whose changes are already made; Escape does the same.
fn done(ui: &mut Ui, label: &str) -> bool {
    ui.add_space(8.0);
    ui.add(egui::Button::new(tr(label)).min_size(vec2(84.0, 24.0))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
}

/// The OK and Cancel row: `Some(true)` for OK, which Enter presses too.
pub fn answer(ui: &mut Ui, ok: &str, can: bool) -> Option<bool> {
    ui.add_space(10.0);
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter) && !i.modifiers.any(), i.key_pressed(Key::Escape)));
    let mut out = None;
    ui.horizontal(|ui| {
        if ui.add_enabled(can, egui::Button::new(RichText::new(tr(ok)).strong()).min_size(vec2(84.0, 24.0))).clicked() {
            out = Some(true);
        }
        if ui.add(egui::Button::new(tr("Cancel")).min_size(vec2(84.0, 24.0))).clicked() {
            out = Some(false);
        }
    });
    let several_lines = ui.data(|d| d.get_temp::<bool>(Id::unique("typing lines"))).unwrap_or(false);
    ui.data_mut(|d| d.insert_temp(Id::unique("typing lines"), false));
    if escape {
        out = Some(false);
    } else if enter && can && out.is_none() && !several_lines {
        out = Some(true);
    }
    out
}

/// A field with several lines, where Enter is a new line and not OK.
pub fn lines(ui: &mut Ui, text: &mut String, rows: usize, width: f32) -> egui::Response {
    let r = ui.add(egui::TextEdit::multiline(text).desired_rows(rows).desired_width(width));
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(Id::unique("typing lines"), true));
    }
    r
}

/// A field that has the keyboard when its dialog opens.
pub fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    let r = ui.add(egui::TextEdit::singleline(text).hint_text(tr(hint)).desired_width(width));
    let key = r.id.with("opened");
    if !ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false) {
        ui.data_mut(|d| d.insert_temp(key, true));
        r.request_focus();
    }
    r
}

/// A row of a form: the label in front, what it is for after it.
pub fn row<R>(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let l = ui.label(tr(label));
    let r = ui.horizontal(contents);
    r.response.labelled_by(l.id);
    ui.end_row();
    r.inner
}

pub fn form(ui: &mut Ui, id: &str, contents: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing(vec2(14.0, 7.0)).show(ui, contents);
}

impl Dialog {
    /// Whether the page can be worked on while this is open.
    pub fn lets_keys_through(&self) -> bool {
        matches!(self, Self::Find(_) | Self::Spelling(_) | Self::Dictionary(_))
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Message { title, .. } => title,
            Self::Shortcuts(_) => "Keyboard Shortcuts",
            Self::Unsaved(_) => "Save your changes?",
            Self::Recover(_) => "Unsaved work was found",
            Self::Autoflow => "More text than fits",
            Self::GoToPage(_) => "Go to Page",
            Self::InsertPages { .. } => "Insert Pages",
            Self::PageOptions { .. } => "Page Options",
            Self::PageSetup { .. } => "Page Setup",
            Self::Guides(_) => "Layout Guides",
            Self::HeaderFooter { .. } => "Header and Footer",
            Self::RenameMaster { .. } => "Rename Master Page",
            Self::Colors(_) => "Colour Scheme",
            Self::Fonts { .. } => "Font Scheme",
            Self::Table { .. } => "Insert Table",
            Self::OnlinePictures(_) => "Online Pictures",
            Self::ScanPicture(_) => "Scan Picture",
            Self::QrCode(_) => "QR Code",
            Self::Symbol { .. } => "Symbol",
            Self::DateTime { .. } => "Date and Time",
            Self::Hyperlink { .. } => "Hyperlink",
            Self::Bookmark { .. } => "Bookmark",
            Self::Business(_) => "Business Information",
            Self::KeepBlock { .. } => "Save as Building Block",
            Self::WordArt { .. } => "Edit WordArt Text",
            Self::Block { .. } => "Edit Building Block",
            Self::Font { .. } => "Font",
            Self::Paragraph { .. } => "Paragraph",
            Self::Object(_) => "Format Object",
            Self::NewStyle(_) => "New Style",
            Self::Recipients { .. } => "Mail Merge Recipients",
            Self::FinishMerge => "Finish and Merge",
            Self::Mail { .. } => "Send as E-mail",
            Self::MailDelivery(_) => "Send E-mail Merge",
            Self::Find(f) if f.replace => "Find and Replace",
            Self::Find(_) => "Find",
            Self::Spelling(_) => "Spelling",
            Self::Thesaurus { .. } => "Thesaurus",
            Self::Dictionary(_) => "Dictionary",
            Self::Translation(_) => "Translate Selection",
            Self::Macros(_) => "Macros",
            Self::Update => "Pubcraft Updates",
        }
    }
}

impl App {
    pub fn show_dialogs(&mut self) {
        let ctx = self.ctx.clone();
        let list = std::mem::take(&mut self.dialogs);
        let mut kept = Vec::new();
        for (i, mut d) in list.into_iter().enumerate() {
            let title = tr(d.title()).to_owned();
            let act = if d.lets_keys_through() {
                let mut open = true;
                let out = egui::Window::new(&title)
                    .id(Id::unique("beside the page"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(330.0)
                    .anchor(Align2::RIGHT_TOP, vec2(-28.0, 170.0))
                    .show(&ctx, |ui| self.dialog(ui, &mut d));
                if open { out.and_then(|r| r.inner).unwrap_or(Act::Keep) } else { Act::Close }
            } else {
                let frame = egui::Frame::window(&ctx.global_style()).inner_margin(18.0);
                Modal::new(Id::unique(("dialog", i, &title)))
                    .frame(frame)
                    .show(&ctx, |ui| {
                        ui.set_min_width(300.0);
                        ui.label(RichText::new(&title).size(16.0).strong());
                        ui.add_space(8.0);
                        self.dialog(ui, &mut d)
                    })
                    .inner
            };
            if act == Act::Keep {
                kept.push(d);
            }
        }
        // What a dialog opened comes on top.
        kept.append(&mut self.dialogs);
        self.dialogs = kept;
    }

    fn dialog(&mut self, ui: &mut Ui, d: &mut Dialog) -> Act {
        let done = |a: Option<bool>| if a.is_some() { Act::Close } else { Act::Keep };
        match d {
            Dialog::Update => self.update_dialog(ui),
            Dialog::OnlinePictures(state) => self.online_picture_dialog(ui, state),
            Dialog::ScanPicture(state) => self.scan_picture_dialog(ui, state),
            Dialog::Message { text, .. } => {
                ui.set_max_width(420.0);
                ui.label(text.as_str());
                ui.add_space(10.0);
                let key = ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape));
                if ui.add(egui::Button::new(tr("OK")).min_size(vec2(84.0, 24.0))).clicked() || key { Act::Close } else { Act::Keep }
            }
            Dialog::Shortcuts(state) => {
                let size = (ui.ctx().content_rect().size() * 0.75).clamp(vec2(560.0, 360.0), vec2(1000.0, 640.0));
                let options = craft_keymap::ui::Options::default().with(|o| {
                    (o.keyboard, o.summary) = (true, false);
                });
                // The editor fills the place it is given, from the top.
                let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(r));
                let words = crate::lang::shortcuts();
                let editor = craft_keymap::ui::ShortcutsDialog::new(&mut self.keymap, &words).options(&options);
                match editor.ui(ui, state) {
                    Some(craft_keymap::ui::Outcome::Ok) => {
                        self.prefs.shortcuts = self.keymap.overrides().clone();
                        self.save_prefs();
                        Act::Close
                    }
                    Some(craft_keymap::ui::Outcome::Cancel) => Act::Close,
                    _ => Act::Keep,
                }
            }
            Dialog::Unsaved(after) => {
                ui.label(trf("\u{201c}{name}\u{201d} has changes that are not saved.", &[("name", &self.s.doc.title)]));
                ui.add_space(10.0);
                let after = after.clone();
                let mut act = Act::Keep;
                ui.horizontal(|ui| {
                    let b = |t: &str| egui::Button::new(tr(t)).min_size(vec2(84.0, 24.0));
                    if ui.add(b("Save")).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.save(after.clone());
                        act = Act::Close;
                    }
                    if ui.add(b("Don't Save")).clicked() {
                        self.go_on(after);
                        act = Act::Close;
                    }
                    if ui.add(b("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        act = Act::Close;
                    }
                });
                act
            }
            Dialog::Recover(doc) => {
                ui.label(trf(
                    "Pubcraft did not close properly the last time. Open what was kept of \u{201c}{name}\u{201d}?",
                    &[("name", &doc.title)],
                ));
                ui.add_space(10.0);
                let mut act = Act::Keep;
                ui.horizontal(|ui| {
                    if ui.button(tr("Open It")).clicked() {
                        self.show_document((**doc).clone());
                        act = Act::Close;
                    }
                    if ui.button(tr("Throw It Away")).clicked() {
                        self.forget_recovery();
                        act = Act::Close;
                    }
                });
                act
            }
            Dialog::Autoflow => {
                ui.set_max_width(400.0);
                ui.label(tr("The text is longer than its box. Add pages with linked text boxes until all of it fits?"));
                let a = answer(ui, "Add Pages", true);
                if a == Some(true) {
                    self.autoflow();
                }
                done(a)
            }
            Dialog::GoToPage(text) => {
                let n = self.s.doc.pages.len();
                ui.label(trf("Page 1 to {n}:", &[("n", &n)]));
                field(ui, text, "", 100.0);
                let to = text.trim().parse::<usize>().ok().filter(|p| (1..=n).contains(p));
                let a = answer(ui, "Go", to.is_some());
                if let (Some(true), Some(p)) = (a, to) {
                    self.s.go_to_page(p - 1);
                }
                done(a)
            }
            Dialog::InsertPages { .. }
            | Dialog::PageOptions { .. }
            | Dialog::PageSetup { .. }
            | Dialog::Guides(_)
            | Dialog::HeaderFooter { .. }
            | Dialog::RenameMaster { .. }
            | Dialog::Colors(_)
            | Dialog::Fonts { .. } => self.page_dialog(ui, d),
            Dialog::Font { .. } | Dialog::Paragraph { .. } | Dialog::Object(_) | Dialog::NewStyle(_) => self.format_dialog(ui, d),
            Dialog::Recipients { .. } | Dialog::FinishMerge | Dialog::Mail { .. } => self.merge_dialog(ui, d),
            Dialog::MailDelivery(_) => self.mail_delivery_dialog(ui, d),
            Dialog::Find(_) | Dialog::Spelling(_) | Dialog::Thesaurus { .. } => self.proof_dialog(ui, d),
            Dialog::Dictionary(state) => self.dictionary_dialog(ui, state),
            Dialog::Translation(state) => self.translation_dialog(ui, state),
            Dialog::Macros(st) => self.macros_dialog(ui, st),
            _ => self.insert_dialog(ui, d),
        }
    }

    /// Add pages after the last one that has the story, each with a linked box as large as the
    /// margins, until all the text is placed.
    pub fn autoflow(&mut self) {
        self.s.stop_editing();
        self.s.change("Autoflow", |m| {
            for _ in 0..500 {
                let Some((id, _)) = m.doc.overflowing().first().copied() else { return };
                let Some(at) = m.doc.pages.iter().position(|p| p.objects.iter().any(|o| o.id == id)) else { return };
                m.doc.add_blank_page(at);
                let [w, h] = m.doc.page_dims_pt();
                let g = m.doc.margins;
                let o = m.doc.new_text_box([g.left, g.top, (w - g.left - g.right).max(72.0), (h - g.top - g.bottom).max(72.0)]);
                let next = m.doc.insert(o);
                if m.doc.link_boxes(id, next).is_err() {
                    return;
                }
            }
        });
    }
}
