//! Opening, saving, exporting and everything else that touches files. The system's file dialogs
//! and long exports run beside the window, which collects their results each frame.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use pubcraft_core::export::{self, ImageKind};
use pubcraft_core::import;
use pubcraft_core::mail::{self, MailOptions};
use pubcraft_core::model::*;
use pubcraft_core::pdf::{self, PdfOptions};
use pubcraft_core::store;

use crate::app::App;
use crate::dialogs::Dialog;
use crate::lang::{tr, trf, trn};
use crate::versions;

/// What to do once the publication is saved, or left unsaved.
#[derive(Clone, Debug, PartialEq)]
pub enum After {
    Nothing,
    Close,
    Replace(Box<Publication>),
    OpenDialog,
    OpenFile(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExportAs {
    Pdf(Box<PdfOptionsChoice>),
    Image {
        kind: ImageKind,
        dpi: f32,
        all: bool,
        transparent: bool,
    },
    Html,
    Xps,
    PostScript,
    Word,
    Rtf,
    Text,
    Pack,
    Template,
    /// A message for the mail program.
    Mail(Box<MailOptions>),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct PdfOptionsChoice {
    pub pages: Option<Vec<usize>>,
    pub merge: bool,
    pub archive: bool,
    pub lock: pdf::Lock,
    pub settings: PrintSettings,
}

impl ExportAs {
    fn filter(&self) -> (&'static str, Vec<&'static str>) {
        match self {
            Self::Pdf(_) => ("PDF", vec!["pdf"]),
            Self::Image { kind, .. } => match kind {
                ImageKind::Png => ("PNG picture", vec!["png"]),
                ImageKind::Jpeg => ("JPEG picture", vec!["jpg", "jpeg"]),
                ImageKind::Tiff => ("TIFF picture", vec!["tif", "tiff"]),
                ImageKind::Bmp => ("Bitmap", vec!["bmp"]),
                ImageKind::Gif => ("GIF picture", vec!["gif"]),
            },
            Self::Html => ("Web page", vec!["html"]),
            Self::Xps => ("XPS document", vec!["xps"]),
            Self::PostScript => ("PostScript", vec!["ps"]),
            Self::Word => ("Word document", vec!["docx"]),
            Self::Rtf => ("Rich text", vec!["rtf"]),
            Self::Text => ("Plain text", vec!["txt"]),
            Self::Pack => ("Pack and Go", vec!["zip"]),
            Self::Template => ("Pubcraft template", vec!["pubx"]),
            Self::Mail(_) => ("E-mail message", vec!["eml"]),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    Open,
    SaveAs(After),
    Picture,
    ChangePicture(u64),
    FillPicture,
    BorderPicture,
    BackgroundPicture,
    TextFile,
    Recipients,
    Export(ExportAs),
    /// A folder for a message to each recipient.
    MailFolder(Box<MailOptions>),
}

#[derive(Default)]
pub struct Jobs {
    asked: Option<(Purpose, Receiver<Vec<PathBuf>>)>,
    work: Vec<Receiver<Result<String, String>>>,
}

impl Jobs {
    pub fn busy(&self) -> bool {
        self.asked.is_some() || !self.work.is_empty()
    }
}

/// Run `f` away from the window. The system dialogs of macOS only work on its own thread.
pub(crate) fn beside<T: Send + 'static>(ctx: &egui::Context, on_window: bool, f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    let f = crate::lang::carry(f);
    let run = move || {
        let _ = tx.send(f());
        ctx.request_repaint();
    };
    if on_window {
        run();
    } else {
        std::thread::spawn(run);
    }
    rx
}

/// Write `bytes` without ever leaving a half-written file behind.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    craft_atomic::atomic_write(path, bytes).map_err(|e| trf("{file} could not be written: {error}", &[("file", &path.display()), ("error", &e)]))
}

/// Make the file or files of an export; returns what to tell the user.
pub fn export_to(doc: &Publication, how: &ExportAs, path: &Path) -> Result<String, String> {
    let done = |p: &Path| Ok(trf("Exported to {file}", &[("file", &p.display())]));
    match how {
        ExportAs::Pdf(c) => {
            let mut o = PdfOptions {
                pages: c.pages.clone(),
                merge: c.merge,
                settings: c.settings.clone(),
                archive: c.archive,
                lock: c.lock.clone(),
                ..Default::default()
            };
            if !c.merge {
                o.render.record = doc.preview_record();
            }
            write(path, &pdf::export_with(doc, &o).map_err(|e| e.to_string())?)?;
        }
        ExportAs::Image { kind, dpi, all: true, transparent } => {
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            for i in 0..doc.pages.len() {
                let p = path.with_file_name(format!("{stem} {}.{}", i + 1, kind.extension()));
                write(&p, &export::page_image(doc, i, *dpi, *kind, *transparent)?)?;
            }
            return Ok(trf("Exported {n} pictures beside {file}", &[("n", &doc.pages.len()), ("file", &path.display())]));
        }
        ExportAs::Image { kind, dpi, transparent, .. } => write(path, &export::page_image(doc, doc.active_page, *dpi, *kind, *transparent)?)?,
        ExportAs::Html => write(path, export::html(doc)?.as_bytes())?,
        ExportAs::Xps => write(path, &export::xps(doc, &doc.settings.print)?)?,
        ExportAs::PostScript => write(path, &export::postscript(doc, &doc.settings.print))?,
        ExportAs::Word => write(path, &export::docx(doc)?)?,
        ExportAs::Rtf => write(path, &export::rtf(doc))?,
        ExportAs::Text => write(path, export::plain_text(doc).as_bytes())?,
        ExportAs::Pack => write(path, &export::pack_and_go(doc)?)?,
        ExportAs::Mail(o) => {
            write(path, &mail::message(doc, o, None)?)?;
            return Ok(trf("{file} opens in your mail program", &[("file", &path.display())]));
        }
        ExportAs::Template => {
            let mut copy = doc.clone();
            copy.file_path = None;
            write(path, &store::to_bytes(&copy)?)?;
        }
    }
    done(path)
}

fn mail_to_folder(doc: &Publication, o: &MailOptions, dir: &Path) -> Result<String, String> {
    let (made, left) = mail::merge(doc, o)?;
    if let Some((name, _)) = made.iter().find(|(n, _)| dir.join(n).exists()) {
        return Err(trf("{folder} already has a file called {name}. Choose an empty folder.", &[("folder", &dir.display()), ("name", &name)]));
    }
    for (name, bytes) in &made {
        write(&dir.join(name), bytes)?;
    }
    let skipped = if left.is_empty() { String::new() } else { trf(". Left out, without an address: {n}", &[("n", &left.len())]) };
    Ok(trf("{n} messages are in {folder}", &[("n", &made.len()), ("folder", &dir.display())]) + &skipped)
}

pub fn templates_dir() -> Option<PathBuf> {
    craft_settings::paths::data_dir("pubcraft").map(|d| d.join("templates"))
}

fn recovery_file() -> Option<PathBuf> {
    craft_settings::paths::data_dir("pubcraft").map(|d| d.join("recovery.pubx"))
}

impl App {
    /// Show the system's file dialog for `purpose`.
    pub fn ask_file(&mut self, purpose: Purpose) {
        // Nobody is there to answer when the window only poses for a picture.
        if self.jobs.asked.is_some() || self.snapshot {
            return;
        }
        let mut d = rfd::FileDialog::new();
        let here = self.s.doc.file_path.as_ref().and_then(|p| Path::new(p).parent().map(Path::to_path_buf));
        if let Some(dir) = here.or_else(|| self.prefs.last_folder.clone().map(PathBuf::from)).filter(|d| d.is_dir()) {
            d = d.set_directory(dir);
        }
        let stem = export::file_stem(&self.s.doc.title);
        let pictures = pubcraft_core::picture::EXTENSIONS;
        let mut save = false;
        d = match &purpose {
            Purpose::Open => d.set_title(tr("Open Publication")).add_filter("Publications", &["pubx", "pub"]).add_filter("All files", &["*"]),
            Purpose::SaveAs(_) => {
                save = true;
                d.set_title(tr("Save As")).add_filter("Pubcraft publication", &["pubx"]).set_file_name(format!("{stem}.pubx"))
            }
            Purpose::Picture | Purpose::ChangePicture(_) | Purpose::FillPicture | Purpose::BorderPicture | Purpose::BackgroundPicture => {
                d.set_title(tr("Insert Picture")).add_filter("Pictures", &pictures)
            }
            Purpose::TextFile => d.set_title(tr("Insert Text File")).add_filter("Word, rich text and text files", &import::TEXT_EXTENSIONS),
            Purpose::Recipients => d.set_title(tr("Recipient List")).add_filter(tr("Recipient List"), &import::LIST_EXTENSIONS),
            Purpose::MailFolder(_) => d.set_title(tr("Folder for the Messages")),
            Purpose::Export(how) => {
                save = true;
                let (name, ext) = how.filter();
                let d = if *how == ExportAs::Template {
                    let dir = templates_dir().filter(|t| std::fs::create_dir_all(t).is_ok());
                    dir.map_or(d.clone(), |t| d.set_directory(t))
                } else {
                    d
                };
                d.set_title(tr("Export")).add_filter(name, &ext).set_file_name(format!("{stem}.{}", ext[0]))
            }
        };
        let many = purpose == Purpose::Picture;
        let folder = matches!(purpose, Purpose::MailFolder(_));
        let rx = beside(&self.ctx, cfg!(target_os = "macos"), move || match (save, many) {
            _ if folder => d.pick_folder().into_iter().collect(),
            (true, _) => d.save_file().into_iter().collect(),
            (false, true) => d.pick_files().unwrap_or_default(),
            (false, false) => d.pick_file().into_iter().collect(),
        });
        self.jobs.asked = Some((purpose, rx));
    }

    /// Collect what finished beside the window.
    pub fn poll_jobs(&mut self) {
        let answer = self.jobs.asked.as_ref().map(|(_, rx)| rx.try_recv());
        match answer {
            Some(Ok(paths)) => {
                if let Some((purpose, _)) = self.jobs.asked.take() {
                    if let Some(dir) = paths.first().and_then(|p| p.parent()) {
                        self.prefs.last_folder = Some(dir.display().to_string());
                        self.save_prefs();
                    }
                    for p in paths {
                        self.file_chosen(&purpose, &p);
                    }
                }
            }
            Some(Err(TryRecvError::Disconnected)) => self.jobs.asked = None,
            _ => {}
        }
        let mut said = Vec::new();
        self.jobs.work.retain(|rx| match rx.try_recv() {
            Ok(r) => {
                said.push(r);
                false
            }
            Err(e) => e == TryRecvError::Empty,
        });
        for r in said {
            match r {
                Ok(m) => self.say(m),
                Err(e) => self.fail("Export", e),
            }
        }
    }

    fn file_chosen(&mut self, purpose: &Purpose, path: &Path) {
        match purpose {
            Purpose::Open => self.open_path(path),
            Purpose::SaveAs(after) => {
                let path = if path.extension().is_none() { path.with_extension("pubx") } else { path.to_path_buf() };
                if self.save_to(&path) {
                    self.go_on(after.clone());
                }
            }
            Purpose::Export(how) => {
                let path = if path.extension().is_none() { path.with_extension(how.filter().1[0]) } else { path.to_path_buf() };
                self.export(how.clone(), path);
            }
            Purpose::TextFile => match import::read_capped(path).and_then(|b| import::story_from_bytes(&b)) {
                Ok(story) => self.insert_story(&story),
                Err(e) => self.fail("Insert Text File", e),
            },
            Purpose::Recipients => self.load_recipients(path),
            Purpose::MailFolder(o) => {
                let (doc, o, dir) = (self.s.doc.clone(), o.clone(), path.to_path_buf());
                self.say("Writing the messages...");
                self.jobs.work.push(beside(&self.ctx, false, move || mail_to_folder(&doc, &o, &dir)));
            }
            Purpose::Picture | Purpose::ChangePicture(_) | Purpose::FillPicture | Purpose::BorderPicture | Purpose::BackgroundPicture => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                match import::read_capped(path) {
                    Ok(bytes) => self.use_picture(purpose, ImageBytes::new(bytes), &name),
                    Err(e) => self.fail("Picture", e),
                }
            }
        }
    }

    pub fn use_picture(&mut self, purpose: &Purpose, bytes: ImageBytes, name: &str) {
        self.use_picture_with_credit(purpose, bytes, name, None);
    }

    pub(crate) fn use_picture_with_credit(&mut self, purpose: &Purpose, bytes: ImageBytes, name: &str, credit: Option<PictureCredit>) {
        // Inserting into a selected empty frame uses the same path as replacing its picture.
        let frame = self.s.selected().filter(|o| matches!(&o.kind, PubObjectKind::Picture(p) if p.image_png.is_none()));
        let fill_frame = frame.map(|o| Purpose::ChangePicture(o.id));
        let purpose = if *purpose == Purpose::Picture { fill_frame.as_ref().unwrap_or(purpose) } else { purpose };
        let mut new = match self.s.doc.new_picture(bytes.clone(), name) {
            Ok(o) => o,
            Err(e) => return self.fail("Picture", e),
        };
        match purpose {
            Purpose::ChangePicture(id) => {
                let id = *id;
                self.s.change("Change Picture", |m| {
                    let Some(o) = m.doc.find_object_mut(id) else { return };
                    let was = o.rect_pt;
                    if let (PubObjectKind::Picture(p), PubObjectKind::Picture(n)) = (&mut o.kind, &new.kind) {
                        // The frame keeps its place; the picture keeps its proportions.
                        let k = (was[2] / new.rect_pt[2]).min(was[3] / new.rect_pt[3]);
                        let (w, h) = (new.rect_pt[2] * k, new.rect_pt[3] * k);
                        o.rect_pt = [was[0] + (was[2] - w) / 2.0, was[1] + (was[3] - h) / 2.0, w, h];
                        p.image_png.clone_from(&n.image_png);
                        p.credit = credit;
                        p.art = PlaceholderArt::Empty;
                        p.field = None;
                        p.edit.crop = [0.0; 4];
                        p.edit.source.clone_from(&n.edit.source);
                        p.edit.transparent = None;
                    }
                });
            }
            Purpose::BorderPicture => self.s.update("Border Art", |o| {
                let size = o.props.border_art.as_ref().map_or(24.0, |b| b.size);
                let pictures = Some(BorderPictures::one(name.to_owned(), bytes.clone()));
                o.props.border_art = Some(BorderArt { size, pictures, ..BorderArt::default() });
            }),
            Purpose::FillPicture => self.fill_with(Some(FillStyle::picture(bytes, false))),
            Purpose::BackgroundPicture => self.set_background(PageBackground::default(), Some(FillStyle::cover(bytes))),
            _ => {
                if let PubObjectKind::Picture(p) = &mut new.kind {
                    p.credit = credit;
                }
                new.name = name.to_owned();
                self.add("Picture", vec![new]);
            }
        }
    }

    fn insert_story(&mut self, story: &import::Story) {
        let target = self.s.selected().filter(|o| matches!(o.kind, PubObjectKind::TextBox(_))).map(|o| o.id);
        if self.s.edit.is_some() && target.is_some() {
            return self.s.insert_text("Insert Text File", &story.text, None);
        }
        let empty = target
            .map(|id| self.s.doc.story_head(id))
            .filter(|id| self.s.doc.find_object(*id).and_then(pubcraft_core::ops::text_of).is_some_and(|t| t.text.trim().is_empty()));
        if let Some(id) = empty {
            self.s.change("Insert Text File", |m| {
                if let Some(t) = m.doc.find_object_mut(id).and_then(pubcraft_core::ops::text_of_mut) {
                    story.fill(t);
                }
            });
        } else {
            let [pw, ph] = self.s.doc.page_dims_pt();
            let m = self.s.doc.margins;
            let mut o = self.s.doc.new_text_box([m.left, m.top, (pw - m.left - m.right).max(72.0), (ph - m.top - m.bottom).max(72.0)]);
            if let Some(t) = pubcraft_core::ops::text_of_mut(&mut o) {
                story.fill(t);
            }
            self.s.add_at("Insert Text File", o);
        }
        if !self.s.doc.overflowing().is_empty() {
            self.dialogs.push(Dialog::Autoflow);
        }
    }

    pub fn pictures_missing(&mut self, names: &[String]) {
        if let Some(first) = names.first() {
            let more = if names.len() > 1 { trf(" and {n} more", &[("n", &(names.len() - 1))]) } else { String::new() };
            self.fail(
                "Picture Field",
                trf("{files} could not be found beside the recipient list or the publication.", &[("files", &format!("{first}{more}"))]),
            );
        }
    }

    fn load_recipients(&mut self, path: &Path) {
        match self.s.load_recipients(path) {
            Ok((n, missing)) => {
                self.say(trn(n, "{n} recipient", "{n} recipients"));
                self.pictures_missing(&missing);
                self.dialogs.push(Dialog::recipients());
            }
            Err(e) => self.fail("Recipient List", e),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Publications
    // -----------------------------------------------------------------------------------------

    pub fn open_path(&mut self, path: &Path) {
        if self.s.doc.dirty {
            return self.dialogs.push(Dialog::Unsaved(After::OpenFile(path.to_path_buf())));
        }
        match store::open_with_report(path) {
            Ok((doc, report)) => {
                self.remember(path);
                let copy = doc.file_path.is_none();
                self.show_document(doc);
                if report.has_notices() {
                    self.import_notice = Some(report);
                }
                if copy {
                    self.say("Opened from a Publisher file, which stays as it is. Save keeps your work in a new .pubx file.");
                }
            }
            Err(e) => self.fail("Open", e),
        }
    }

    pub fn show_document(&mut self, doc: Publication) {
        self.s.replace(doc);
        self.backstage = None;
        self.import_notice = None;
        self.import_details = false;
        self.view.reset();
        self.tool = crate::canvas::Tool::Select;
    }

    /// Non-blocking banner summarizing skipped or approximated objects from a `.pub` import.
    pub fn show_import_notice(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.import_notice.as_ref() else { return };
        let grouped = report.grouped();
        if grouped.is_empty() {
            self.import_notice = None;
            return;
        }
        let theme = self.theme;
        let has_details = grouped.iter().any(|g| !g.details.is_empty());
        let parts: Vec<String> = grouped
            .iter()
            .map(|g| {
                let item = tr(if g.count == 1 { g.category.singular_label() } else { g.category.label() });
                if g.pages.is_empty() {
                    format!("{item} ({})", g.count)
                } else {
                    let pages: Vec<String> = g.pages.iter().map(usize::to_string).collect();
                    let joined = pages.join(", ");
                    if g.pages.len() == 1 && !g.has_unpaged {
                        trf("{item} ({n}, page {page})", &[("item", &item), ("n", &g.count), ("page", &joined)])
                    } else if !g.has_unpaged {
                        trf("{item} ({n}, pages {pages})", &[("item", &item), ("n", &g.count), ("pages", &joined)])
                    } else {
                        trf("{item} ({n}, pages {pages}, document)", &[("item", &item), ("n", &g.count), ("pages", &joined)])
                    }
                }
            })
            .collect();
        let summary = trf("Imported with skipped or approximated content: {summary}", &[("summary", &parts.join("; "))]);
        let mut dismiss = false;
        let frame =
            egui::Frame::new().fill(theme.accent_soft).stroke(egui::Stroke::new(1.0, theme.hairline)).inner_margin(egui::Margin::symmetric(10, 5));
        egui::Panel::top("pubcraft_import_notice").frame(frame).show_separator_line(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(summary).color(theme.text).size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("Dismiss")).clicked() {
                        dismiss = true;
                    }
                    if has_details {
                        let label = tr(if self.import_details { "Hide details" } else { "Details" });
                        if ui.small_button(label).clicked() {
                            self.import_details = !self.import_details;
                        }
                    }
                });
            });
            if self.import_details && has_details {
                ui.add_space(4.0);
                for g in &grouped {
                    if g.details.is_empty() {
                        continue;
                    }
                    let item = tr(if g.count == 1 { g.category.singular_label() } else { g.category.label() });
                    ui.label(egui::RichText::new(format!("• {item}: {}", g.details.join(", "))).color(theme.muted_text).size(11.0));
                }
            }
        });
        if dismiss {
            self.import_notice = None;
            self.import_details = false;
        }
    }

    pub fn remember(&mut self, path: &Path) {
        let p = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()).display().to_string();
        self.prefs.recent.retain(|r| *r != p);
        self.prefs.recent.insert(0, p);
        self.prefs.recent.truncate(12);
        self.save_prefs();
    }

    pub fn save(&mut self, after: After) {
        match self.s.doc.file_path.clone() {
            Some(p) => {
                if self.save_to(Path::new(&p)) {
                    self.go_on(after);
                }
            }
            None => self.ask_file(Purpose::SaveAs(after)),
        }
    }

    /// Before `path` is written over. Not being able to must not stop anybody from saving.
    pub fn keep_version(&mut self, path: &Path) {
        if !self.snapshot
            && let Some(root) = versions::root()
            && let Err(e) = versions::keep(&root, path, self.prefs.versions)
        {
            eprintln!("The older version of {} could not be kept: {e}", path.display());
        }
    }

    fn save_to(&mut self, path: &Path) -> bool {
        self.keep_version(path);
        match store::save(&mut self.s.doc, path) {
            Ok(()) => {
                self.remember(path);
                self.say(trf("Saved to {file}", &[("file", &path.display())]));
                self.forget_recovery();
                true
            }
            Err(e) => {
                self.fail("Save", e);
                false
            }
        }
    }

    /// Do `after`, asking first when that would lose changes.
    pub fn leave(&mut self, after: After) {
        if self.s.doc.dirty {
            self.dialogs.retain(|d| !matches!(d, Dialog::Unsaved(_)));
            self.dialogs.push(Dialog::Unsaved(after));
        } else {
            self.go_on(after);
        }
    }

    pub fn go_on(&mut self, after: After) {
        match after {
            After::Nothing => {}
            After::Close => {
                self.closing = true;
                self.forget_recovery();
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            After::Replace(doc) => {
                self.s.doc.dirty = false;
                self.show_document(*doc);
            }
            After::OpenDialog => {
                self.s.doc.dirty = false;
                self.ask_file(Purpose::Open);
            }
            After::OpenFile(p) => {
                self.s.doc.dirty = false;
                self.open_path(&p);
            }
        }
    }

    pub fn export(&mut self, how: ExportAs, path: PathBuf) {
        let doc = self.s.doc.clone();
        self.say("Exporting...");
        let rx = beside(&self.ctx, false, move || export_to(&doc, &how, &path));
        self.jobs.work.push(rx);
        self.backstage = None;
    }

    /// Files dropped on the window.
    pub fn take_drops(&mut self) {
        let files = self.ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        for f in files {
            let path = f.path().to_path_buf();
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let purpose = match ext.as_str() {
                "pubx" | "pub" => Purpose::Open,
                e if import::TEXT_EXTENSIONS.contains(&e) => Purpose::TextFile,
                e if import::LIST_EXTENSIONS.contains(&e) => Purpose::Recipients,
                _ => Purpose::Picture,
            };
            self.file_chosen(&purpose, &path);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Recovery
    // -----------------------------------------------------------------------------------------

    /// Keep a copy of unsaved work every two minutes.
    pub fn auto_recover(&mut self) {
        const EVERY: f64 = 120.0;
        let now = self.ctx.input(|i| i.time);
        if self.snapshot || !self.s.doc.dirty || self.recovered == Some(self.s.revision) {
            self.recover_at = now + EVERY;
            return;
        }
        if now < self.recover_at {
            return self.ctx.request_repaint_after(std::time::Duration::from_secs_f64((self.recover_at - now).max(1.0)));
        }
        self.recover_at = now + EVERY;
        self.recovered = Some(self.s.revision);
        if let Some(path) = recovery_file() {
            let doc = self.s.doc.clone();
            std::thread::spawn(move || {
                let _ = path.parent().map(std::fs::create_dir_all);
                if let Ok(bytes) = store::to_bytes(&doc) {
                    let _ = write(&path, &bytes);
                }
            });
        }
    }

    pub fn forget_recovery(&mut self) {
        if !self.snapshot
            && let Some(p) = recovery_file()
        {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Offer what was left by a run that did not end well.
    pub fn offer_recovery(&mut self) {
        let Some(path) = recovery_file().filter(|p| p.is_file()) else { return };
        if let Ok(mut doc) = store::open(&path) {
            doc.dirty = true;
            self.dialogs.push(Dialog::Recover(Box::new(doc)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_export_writes_its_file() {
        let dir = std::env::temp_dir().join(format!("pubcraft-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = Publication::from_template(TemplateKind::BusinessCard);
        let image = |kind| ExportAs::Image { kind, dpi: 72.0, all: false, transparent: false };
        let mut all = vec![
            ExportAs::Pdf(Box::default()),
            ExportAs::Html,
            ExportAs::Xps,
            ExportAs::PostScript,
            ExportAs::Word,
            ExportAs::Rtf,
            ExportAs::Text,
            ExportAs::Pack,
            ExportAs::Template,
        ];
        all.extend(ImageKind::ALL.map(image));
        for how in all {
            let p = dir.join(format!("out.{}", how.filter().1[0]));
            export_to(&doc, &how, &p).unwrap();
            assert!(std::fs::metadata(&p).unwrap().len() > 20, "{how:?}");
            std::fs::remove_file(&p).unwrap();
        }
        let all = ExportAs::Image { kind: ImageKind::Png, dpi: 40.0, all: true, transparent: true };
        export_to(&doc, &all, &dir.join("card.png")).unwrap();
        assert!(dir.join("card 1.png").is_file());
        assert!(export_to(&doc, &ExportAs::Html, &dir.join("no/such/folder/x.html")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn collect_texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|s| collect_texts(s, out)),
            egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
            _ => {}
        }
    }

    #[test]
    fn import_notice_banner_is_non_blocking_and_silent_on_clean_pub() {
        use pubcraft_core::store::{ImportCategory, ImportReport};

        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut app = App::new(&ctx, crate::app::Startup { screenshot: Some("unused.png".into()), ..Default::default() });
        app.startup.screenshot = None;
        let clean = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("crates/core/tests/fixtures/pub/words.pub");
        app.open_path(&clean);
        assert!(app.import_notice.is_none());
        assert!(app.dialogs.is_empty());

        let mut report = ImportReport::new();
        report.add(ImportCategory::WebForm, Some(1));
        report.add(ImportCategory::WebForm, Some(3));
        report.push(ImportCategory::EmbeddedOle, Some(2), Some("Embedded OLE object".to_owned()));
        app.import_notice = Some(report);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))),
            time: Some(1.0),
            focused: true,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        assert!(app.dialogs.is_empty());
        let mut texts = Vec::new();
        for s in &out.shapes {
            collect_texts(&s.shape, &mut texts);
        }
        assert!(
            texts.iter().any(|t| t.contains("Web forms (2, pages 1, 3)") && t.contains("Embedded OLE object (1, page 2)")),
            "expected import notice banner text, got: {texts:?}"
        );
        assert!(texts.iter().any(|t| t == "Dismiss"), "expected Dismiss button");

        // Opening another clean document clears the previous import notice.
        app.open_path(&clean);
        assert!(app.import_notice.is_none());
    }
}
