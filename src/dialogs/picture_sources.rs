//! Picture acquisition dialogs. Network and scanner work stays off the window thread.

use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{ColorImage, Key, ScrollArea, TextureHandle, TextureOptions, Ui};
use pubcraft_core::model::{ImageBytes, PictureCredit};

use super::{Act, Dialog, done, field};
use crate::app::App;
use crate::files::{Purpose, beside};
use crate::lang::tr;
mod commons;

use commons::{Failure, ResultPicture};

#[derive(Default)]
pub struct OnlinePictures {
    query: String,
    pictures: Vec<ResultPicture>,
    picked: Option<usize>,
    thumbnail: Option<TextureHandle>,
    pending: Option<Receiver<OnlineReply>>,
    message: Option<&'static str>,
}

enum OnlineReply {
    Search(Result<Vec<ResultPicture>, Failure>),
    Preview(Result<ColorImage, Failure>),
    Insert(Result<ImageBytes, Failure>, u64, String, PictureCredit),
}

#[cfg(target_os = "windows")]
#[path = "../scan_picture.win.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    pub fn scan() -> Result<Option<super::ImageBytes>, super::ScanError> {
        Err(super::ScanError::Unavailable)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScanError {
    #[cfg(any(target_os = "windows", test))]
    NoDevice,
    Unavailable,
}

#[cfg(any(target_os = "windows", test))]
fn scan_result(code: Option<i32>, file: impl FnOnce() -> Option<ImageBytes>) -> Result<Option<ImageBytes>, ScanError> {
    match code {
        Some(0) => file().map(Some).ok_or(ScanError::Unavailable),
        Some(2) => Ok(None),
        Some(3) => Err(ScanError::NoDevice),
        _ => Err(ScanError::Unavailable),
    }
}

#[derive(Default)]
pub struct ScanPicture {
    pending: Option<Receiver<Result<Option<ImageBytes>, ScanError>>>,
    revision: u64,
    message: Option<&'static str>,
}

impl App {
    pub fn open_online_pictures(&mut self) {
        self.dialogs.push(Dialog::OnlinePictures(Box::default()));
    }

    pub fn open_scan_picture(&mut self) {
        self.dialogs.push(Dialog::ScanPicture(Box::default()));
    }

    pub(super) fn online_picture_dialog(&mut self, ui: &mut Ui, state: &mut OnlinePictures) -> Act {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return Act::Close;
        }
        ui.set_width((ui.ctx().content_rect().width() - 50.0).clamp(270.0, 520.0));
        ui.hyperlink_to(tr("Wikimedia Commons"), "https://commons.wikimedia.org/");
        ui.label(tr("Search sends the words below to Wikimedia Commons."));
        let mut search = false;
        ui.horizontal(|ui| {
            let input = field(ui, &mut state.query, "Search pictures", 260.0);
            let query = state.query.trim();
            let can = state.pending.is_none() && !query.is_empty() && query.len() <= 200;
            search = ui.add_enabled(can, egui::Button::new(tr("Search"))).clicked()
                || (can && input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        });
        if search && !self.snapshot {
            let words = state.query.trim().to_owned();
            state.pictures.clear();
            state.picked = None;
            state.thumbnail = None;
            state.message = Some("Searching Wikimedia Commons…");
            state.pending = Some(beside(ui.ctx(), false, move || OnlineReply::Search(commons::search(&words))));
        }
        match poll(&mut state.pending) {
            Ok(Some(OnlineReply::Search(Ok(pictures)))) => {
                state.message = pictures.is_empty().then_some("No pictures with supported licenses were found.");
                state.pictures = pictures;
            }
            Ok(Some(OnlineReply::Preview(Ok(image)))) => {
                state.thumbnail = Some(ui.ctx().load_texture("commons preview", image, TextureOptions::LINEAR));
                state.message = None;
            }
            Ok(Some(OnlineReply::Insert(Ok(bytes), revision, title, credit))) if self.s.revision == revision => {
                self.use_picture_with_credit(&Purpose::Picture, bytes, &title, Some(credit));
                return Act::Close;
            }
            Ok(Some(OnlineReply::Insert(Ok(_), ..))) => state.message = Some("The publication changed. Choose Insert Picture again."),
            Ok(Some(OnlineReply::Search(Err(_)))) => state.message = Some("Wikimedia Commons could not be reached. Try again."),
            Ok(Some(OnlineReply::Preview(Err(_)))) => state.message = Some("The picture preview is unavailable."),
            Ok(Some(OnlineReply::Insert(Err(Failure::Network), ..))) | Err(()) => {
                state.message = Some("Wikimedia Commons could not be reached. Try again.");
            }
            Ok(Some(OnlineReply::Insert(Err(Failure::Unavailable), ..))) => state.message = Some("This picture is unavailable."),
            Ok(None) => {}
        }

        let screen = ui.ctx().content_rect().height();
        let busy = state.pending.is_some();
        let mut pick = None;
        ScrollArea::vertical().id_salt("commons results").max_height((screen * 0.23).min(180.0)).show(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                for (i, picture) in state.pictures.iter().enumerate() {
                    if ui.selectable_label(state.picked == Some(i), &picture.title).clicked() {
                        pick = Some(i);
                    }
                }
            });
        });
        if let Some(i) = pick {
            state.picked = Some(i);
            state.thumbnail = None;
            state.message = None;
            if !self.snapshot {
                let picture = state.pictures[i].clone();
                state.message = Some("Loading picture preview…");
                state.pending = Some(beside(ui.ctx(), false, move || OnlineReply::Preview(picture.preview())));
            }
        }
        if let Some(i) = state.picked {
            let picture = &state.pictures[i];
            ScrollArea::vertical().id_salt("commons credit").max_height((screen * 0.28).min(200.0)).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    if let Some(texture) = &state.thumbnail {
                        ui.add(egui::Image::new(texture).fit_to_original_size(0.65).max_width(156.0).alt_text(&picture.title));
                    }
                    ui.vertical(|ui| show_picture_credit(ui, &picture.credit));
                });
            });
            if ui.add_enabled(state.pending.is_none(), egui::Button::new(tr("Insert Picture"))).clicked() && !self.snapshot {
                let picture = picture.clone();
                let revision = self.s.revision;
                state.message = Some("Downloading picture…");
                state.pending =
                    Some(beside(ui.ctx(), false, move || OnlineReply::Insert(picture.download(), revision, picture.title, picture.credit)));
            }
        }
        if let Some(message) = state.message {
            ui.label(tr(message));
        }
        if done(ui, "Close") { Act::Close } else { Act::Keep }
    }

    pub(super) fn scan_picture_dialog(&mut self, ui: &mut Ui, state: &mut ScanPicture) -> Act {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return Act::Close;
        }
        ui.label(tr("Choose a scanner in Windows Image Acquisition."));
        let scan = ui.add_enabled(state.pending.is_none(), egui::Button::new(tr("Scan")));
        if scan.clicked() && !self.snapshot {
            state.revision = self.s.revision;
            state.message = Some("Waiting for the scanner…");
            state.pending = Some(beside(ui.ctx(), false, platform::scan));
        }

        match poll(&mut state.pending) {
            Ok(Some(Ok(Some(bytes)))) if self.s.revision == state.revision => {
                self.use_picture(&Purpose::Picture, bytes, tr("Scanned Picture"));
                return Act::Close;
            }
            Ok(Some(Ok(Some(_)))) => state.message = Some("The publication changed. Start the scan again."),
            Ok(Some(Ok(None))) => state.message = Some("Scan canceled."),
            #[cfg(any(target_os = "windows", test))]
            Ok(Some(Err(ScanError::NoDevice))) => state.message = Some("Windows found no scanner. Connect a WIA-compatible scanner and try again."),
            Ok(Some(Err(ScanError::Unavailable))) | Err(()) => state.message = Some("Windows could not acquire a scan."),
            Ok(None) => {}
        }
        if let Some(message) = state.message {
            ui.label(tr(message));
        }
        if done(ui, "Close") { Act::Close } else { Act::Keep }
    }
}

fn poll<T>(pending: &mut Option<Receiver<T>>) -> Result<Option<T>, ()> {
    match pending.as_ref().map(Receiver::try_recv) {
        Some(Ok(result)) => {
            *pending = None;
            Ok(Some(result))
        }
        Some(Err(TryRecvError::Disconnected)) => {
            *pending = None;
            Err(())
        }
        _ => Ok(None),
    }
}

pub(super) fn show_picture_credit(ui: &mut Ui, credit: &PictureCredit) {
    ui.label(&credit.title);
    ui.label(&credit.author);
    ui.horizontal_wrapped(|ui| {
        let label = if credit.license == "Public domain" { tr("Public domain") } else { &credit.license };
        if let Some(link) = credit.license_url.as_deref().and_then(commons::license_link) {
            ui.hyperlink_to(label, link.as_str());
        } else {
            ui.label(label);
        }
        if let Some(link) = commons::source_link(&credit.source) {
            ui.hyperlink_to(tr("Source page"), link.as_str());
        }
    });
    if ui.button(tr("Copy Picture Credit")).clicked() {
        let license = credit.license_url.as_ref().map_or_else(|| credit.license.clone(), |url| format!("{} ({url})", credit.license));
        ui.ctx().copy_text(format!("{} — {} — {license} — {}", credit.title, credit.author, credit.source));
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn png() -> ImageBytes {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbImage::new(16, 10).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        ImageBytes::new(bytes.into_inner())
    }

    #[test]
    fn scanner_distinguishes_a_mock_scan_cancel_and_no_device() {
        assert_eq!(scan_result(Some(0), || Some(png())).unwrap(), Some(png()));
        assert_eq!(scan_result(Some(0), || None), Err(ScanError::Unavailable));
        assert_eq!(scan_result(Some(2), || panic!("cancel does not read a file")), Ok(None));
        assert_eq!(scan_result(Some(3), || panic!("no scanner does not read a file")), Err(ScanError::NoDevice));
    }

    #[test]
    fn the_window_accepts_a_mock_scan_and_reports_failed_commons_requests() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, crate::app::Startup { screenshot: Some("unused.png".into()), ..Default::default() });
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Ok(Some(png()))).unwrap();
        let mut scan = ScanPicture { pending: Some(rx), revision: app.s.revision, message: None };
        ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(app.scan_picture_dialog(ui, &mut scan) == Act::Close);
        })
        .textures_delta
        .clear();
        assert_eq!(app.s.doc.objects().len(), 1);

        for (reply, expected) in [
            (OnlineReply::Search(Err(Failure::Network)), "Wikimedia Commons could not be reached. Try again."),
            (OnlineReply::Preview(Err(Failure::Unavailable)), "The picture preview is unavailable."),
        ] {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(reply).ok().unwrap();
            let mut online = OnlinePictures { pending: Some(rx), ..Default::default() };
            ctx.run_ui(egui::RawInput::default(), |ui| {
                assert!(app.online_picture_dialog(ui, &mut online) == Act::Keep);
            })
            .textures_delta
            .clear();
            assert_eq!(online.message, Some(expected));
            assert_eq!(app.s.doc.objects().len(), 1);
        }
    }

    #[test]
    fn picture_credit_follows_the_inserted_image_through_save_and_undo() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, crate::app::Startup { screenshot: Some("unused.png".into()), ..Default::default() });
        let frame = app.s.doc.new_picture_frame([36.0, 36.0, 180.0, 144.0]);
        let id = app.s.add_at("Picture Placeholder", frame);
        let credit = PictureCredit {
            title: "Test picture".into(),
            author: "Sample author".into(),
            source: "https://commons.wikimedia.org/wiki/File:Test_picture.jpg".into(),
            license: "CC BY 4.0".into(),
            license_url: Some("https://creativecommons.org/licenses/by/4.0".into()),
        };
        app.use_picture_with_credit(&Purpose::Picture, png(), "Test picture", Some(credit.clone()));
        let read = pubcraft_core::store::from_bytes(&pubcraft_core::store::to_bytes(&app.s.doc).unwrap()).unwrap();
        let pubcraft_core::model::PubObjectKind::Picture(p) = &read.find_object(id).unwrap().kind else { panic!("a picture frame") };
        assert_eq!(p.credit.as_ref(), Some(&credit));
        app.use_picture(&Purpose::ChangePicture(id), png(), "Local picture");
        let pubcraft_core::model::PubObjectKind::Picture(p) = &app.s.doc.find_object(id).unwrap().kind else { panic!("a picture frame") };
        assert!(p.credit.is_none());
        assert!(app.s.undo());
        let pubcraft_core::model::PubObjectKind::Picture(p) = &app.s.doc.find_object(id).unwrap().kind else { panic!("a picture frame") };
        assert_eq!(p.credit.as_ref(), Some(&credit));
        assert!(app.s.undo());
        let pubcraft_core::model::PubObjectKind::Picture(p) = &app.s.doc.find_object(id).unwrap().kind else { panic!("a picture frame") };
        assert!(p.image_png.is_none());
    }
}
