//! Opt-in mail merge review, preview, SMTP account configuration, and delivery dialog.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Color32, RichText, Ui, vec2};
use pubcraft_core::export;
use pubcraft_core::mail::{DeliveryReport, DeliveryStatus, MailAccountConfig, MailOptions, MergeDeliveryBatch, SmtpSecurity, send_pending};
use pubcraft_core::model::Publication;

use super::{Act, Dialog, form, row};
use crate::app::App;
use crate::lang::{tr, trf, trn};

pub struct MailDeliveryState {
    pub options: MailOptions,
    pub account: MailAccountConfig,
    pub username: String,
    pub password: String,
    pub port_text: String,
    pub batch: Option<MergeDeliveryBatch>,
    pub prepare_error: Option<String>,
    pub selected: usize,
    pub dirty: bool,
    pub last_report: Option<DeliveryReport>,
    pub last_error: Option<String>,
    in_flight: Option<Receiver<(MergeDeliveryBatch, Result<DeliveryReport, String>)>>,
}

impl MailDeliveryState {
    pub fn new(doc: &Publication, options: Option<MailOptions>) -> Self {
        let options = options.unwrap_or_else(|| default_options(doc));
        let mut account = MailAccountConfig::default();
        let sender_name = if !doc.business_info.individual.trim().is_empty() {
            doc.business_info.individual.trim().to_owned()
        } else {
            doc.business_info.organization.trim().to_owned()
        };
        account.sender_name = sender_name;
        if doc.business_info.email.contains('@') && doc.business_info.email.trim() != "hello@example.org" {
            account.sender_email = doc.business_info.email.trim().to_owned();
        }
        let port_text = account.port.to_string();
        let mut state = Self {
            options,
            account,
            username: String::new(),
            password: String::new(),
            port_text,
            batch: None,
            prepare_error: None,
            selected: 0,
            dirty: false,
            last_report: None,
            last_error: None,
            in_flight: None,
        };
        state.refresh(doc);
        state
    }

    pub fn refresh(&mut self, doc: &Publication) {
        self.last_report = None;
        self.last_error = None;
        match MergeDeliveryBatch::prepare(doc, &self.options) {
            Ok(batch) => {
                self.selected = self.selected.min(batch.items().len().saturating_sub(1));
                self.batch = Some(batch);
                self.prepare_error = None;
                self.dirty = false;
            }
            Err(err) => {
                self.batch = None;
                self.prepare_error = Some(err);
                self.dirty = false;
            }
        }
    }

    fn sync_account(&mut self) {
        self.account.port = self.port_text.trim().parse::<u16>().unwrap_or(0);
        self.account.username = if self.username.trim().is_empty() { None } else { Some(self.username.trim().to_owned()) };
        self.account.password = if self.password.is_empty() { None } else { Some(self.password.clone()) };
    }

    fn poll(&mut self) {
        let state = self.in_flight.as_ref().map(|rx| rx.try_recv());
        match state {
            Some(Ok((batch, result))) => {
                self.in_flight = None;
                self.selected = self.selected.min(batch.items().len().saturating_sub(1));
                self.batch = Some(batch);
                match result {
                    Ok(report) => {
                        self.last_report = Some(report);
                        self.last_error = None;
                    }
                    Err(err) => {
                        self.last_error = Some(err);
                    }
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.in_flight = None;
                self.last_error = Some(tr("Delivery worker stopped unexpectedly.").to_owned());
            }
            _ => {}
        }
    }

    fn start_send(&mut self, ctx: &egui::Context) {
        self.sync_account();
        if let Err(err) = self.account.validate() {
            self.last_error = Some(err);
            return;
        }
        let Some(mut batch) = self.batch.take() else {
            self.last_error = self.prepare_error.clone().or_else(|| Some(tr("No recipients are ticked.").to_owned()));
            return;
        };
        if !batch.is_confirmed() {
            self.batch = Some(batch);
            self.last_error = Some(tr("Confirm sending after reviewing the recipients and messages.").to_owned());
            return;
        }
        self.last_error = None;
        self.last_report = None;
        let account = self.account.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let job = crate::lang::carry(move || {
            let result = send_pending(&mut batch, &account);
            let _ = tx.send((batch, result));
            ctx.request_repaint();
        });
        std::thread::spawn(job);
        self.in_flight = Some(rx);
    }
}

fn default_options(doc: &Publication) -> MailOptions {
    let is_email = |c: &&String| c.to_lowercase().replace('-', "").contains("email");
    let to = doc.mail_merge.columns.iter().find(is_email).map(|c| format!("<<{c}>>")).unwrap_or_default();
    let subject = export::file_stem(&doc.title);
    MailOptions { to, subject, ..Default::default() }
}

impl Dialog {
    pub fn mail_delivery(doc: &Publication, options: Option<MailOptions>) -> Self {
        Self::MailDelivery(Box::new(MailDeliveryState::new(doc, options)))
    }
}

impl App {
    pub(super) fn mail_delivery_dialog(&mut self, ui: &mut Ui, d: &mut Dialog) -> Act {
        let Dialog::MailDelivery(state) = d else { return Act::Close };
        state.poll();
        let busy = state.in_flight.is_some();
        if busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }

        ui.set_width(760.0);
        let t = self.theme;
        let mut refresh_now = false;

        ui.add_enabled_ui(!busy, |ui| {
            form(ui, "mail delivery options", |ui| {
                row(ui, "To", |ui| {
                    let now = state.options.to.trim_matches(['<', '>']).to_owned();
                    egui::ComboBox::from_id_salt("delivery to").selected_text(&now).width(200.0).show_ui(ui, |ui| {
                        for c in &self.s.doc.mail_merge.columns {
                            if ui.selectable_label(*c == now, c).clicked() {
                                state.options.to = format!("<<{c}>>");
                                state.dirty = true;
                            }
                        }
                    });
                    ui.add_space(12.0);
                    ui.label(tr("Subject"));
                    if ui.add(egui::TextEdit::singleline(&mut state.options.subject).desired_width(300.0)).changed() {
                        state.dirty = true;
                    }
                });
                row(ui, "Publication", |ui| {
                    if ui.checkbox(&mut state.options.pages, tr("In the message")).changed() {
                        state.dirty = true;
                    }
                    if ui.checkbox(&mut state.options.pdf, tr("As a PDF attached to it")).changed() {
                        state.dirty = true;
                    }
                    if state.dirty && ui.button(tr("Update Preview")).clicked() {
                        refresh_now = true;
                    }
                });
            });
            ui.add_space(4.0);
            if ui
                .add(
                    egui::TextEdit::multiline(&mut state.options.text)
                        .hint_text(tr("Words before the publication"))
                        .desired_width(740.0)
                        .desired_rows(2),
                )
                .changed()
            {
                state.dirty = true;
            }
        });

        if refresh_now {
            state.refresh(&self.s.doc);
        }

        if state.dirty {
            ui.add_space(4.0);
            ui.colored_label(Color32::from_rgb(176, 108, 0), tr("Options changed. Update the preview before confirming."));
            if let Some(batch) = state.batch.as_mut() {
                batch.revoke_confirmation();
            }
        }

        if let Some(err) = &state.prepare_error {
            ui.add_space(6.0);
            ui.colored_label(Color32::from_rgb(190, 48, 48), err.as_str());
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Recipient list and rendered preview side by side.
        if let Some(batch) = state.batch.as_ref() {
            let items = batch.items();
            state.selected = state.selected.min(items.len().saturating_sub(1));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(270.0);
                    ui.strong(trf("Recipients ({n})", &[("n", &items.len())]));
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().id_salt("delivery recipients").max_height(175.0).show(ui, |ui| {
                        for (i, item) in items.iter().enumerate() {
                            let badge = status_badge(&item.status);
                            let addr = if item.preview.to_display.is_empty() { tr("No e-mail").to_owned() } else { item.preview.to_display.clone() };
                            let label = format!("{}  [{}]\n{}", item.preview.recipient_name, badge, addr);
                            if ui.selectable_label(state.selected == i, label).clicked() {
                                state.selected = i;
                            }
                        }
                    });
                });

                ui.separator();

                ui.vertical(|ui| {
                    ui.set_width(455.0);
                    ui.strong(tr("Message Preview"));
                    ui.add_space(4.0);
                    if let Some(item) = items.get(state.selected) {
                        let p = &item.preview;
                        egui::Grid::new("preview summary").num_columns(2).spacing(vec2(10.0, 3.0)).show(ui, |ui| {
                            ui.label(RichText::new(tr("To")).color(t.muted_text));
                            ui.label(if p.to_display.is_empty() { tr("None").to_owned() } else { p.to_display.clone() });
                            ui.end_row();

                            ui.label(RichText::new(tr("Subject")).color(t.muted_text));
                            ui.label(&p.subject);
                            ui.end_row();

                            ui.label(RichText::new(tr("Contents")).color(t.muted_text));
                            ui.label(preview_contents_label(p.inline_pages, p.pdf_attachment.as_deref()));
                            ui.end_row();

                            ui.label(RichText::new(tr("Status")).color(t.muted_text));
                            let (status_text, status_color) = preview_status_text(&item.status, t.text);
                            ui.colored_label(status_color, status_text);
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_width(440.0);
                            egui::ScrollArea::vertical().id_salt("delivery body preview").max_height(88.0).show(ui, |ui| {
                                if p.intro_text.trim().is_empty() {
                                    let fallback = if p.inline_pages > 0 {
                                        "No intro text; the publication pages will be embedded inline."
                                    } else {
                                        "No body text."
                                    };
                                    ui.label(RichText::new(tr(fallback)).color(t.muted_text));
                                } else {
                                    ui.label(&p.intro_text);
                                }
                            });
                        });
                    } else {
                        ui.label(tr("Select a recipient to inspect the rendered message."));
                    }
                });
            });
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        ui.strong(tr("Mail Account (SMTP)"));
        ui.add_space(4.0);
        ui.add_enabled_ui(!busy, |ui| {
            form(ui, "smtp account", |ui| {
                row(ui, "SMTP server", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.account.host).hint_text(tr("smtp.example.org")).desired_width(240.0));
                    ui.add_space(10.0);
                    ui.label(tr("Port"));
                    ui.add(egui::TextEdit::singleline(&mut state.port_text).desired_width(64.0));
                });
                row(ui, "From name", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.account.sender_name).hint_text(tr("Optional")).desired_width(180.0));
                    ui.add_space(10.0);
                    ui.label(tr("From e-mail"));
                    ui.add(egui::TextEdit::singleline(&mut state.account.sender_email).hint_text(tr("name@example.org")).desired_width(220.0));
                });
                row(ui, "Username", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.username).hint_text(tr("Optional")).desired_width(180.0));
                    ui.add_space(10.0);
                    ui.label(tr("Password"));
                    ui.add(egui::TextEdit::singleline(&mut state.password).password(true).hint_text(tr("Optional")).desired_width(220.0));
                });
                row(ui, "Security", |ui| {
                    egui::ComboBox::from_id_salt("smtp security").selected_text(security_label(state.account.security)).width(180.0).show_ui(
                        ui,
                        |ui| {
                            for sec in [SmtpSecurity::Plain, SmtpSecurity::StartTls, SmtpSecurity::ImplicitTls] {
                                ui.selectable_value(&mut state.account.security, sec, security_label(sec));
                            }
                        },
                    );
                    ui.small(tr("Built-in sending uses plain SMTP; use a local relay or export .eml files for TLS servers."));
                });
            });
        });

        ui.add_space(8.0);

        let mut confirmed = state.batch.as_ref().is_some_and(MergeDeliveryBatch::is_confirmed);
        let can_confirm = !busy && !state.dirty && state.batch.is_some();
        ui.add_enabled_ui(can_confirm, |ui| {
            if ui.checkbox(&mut confirmed, tr("I have reviewed the recipients and messages and want to send them now.")).changed()
                && let Some(batch) = state.batch.as_mut()
            {
                if confirmed {
                    batch.confirm();
                } else {
                    batch.revoke_confirmation();
                }
            }
        });

        if let Some(report) = &state.last_report {
            ui.add_space(4.0);
            let msg = trf(
                "Sent {sent} of {total} ({failed} failed, {skipped} skipped).",
                &[("sent", &report.total_sent), ("total", &report.total), ("failed", &report.total_failed), ("skipped", &report.skipped)],
            );
            let color = if report.total_failed > 0 { Color32::from_rgb(176, 108, 0) } else { Color32::from_rgb(24, 128, 56) };
            ui.colored_label(color, msg);
        }
        if let Some(err) = &state.last_error {
            ui.add_space(4.0);
            ui.colored_label(Color32::from_rgb(190, 48, 48), err.as_str());
        }

        ui.add_space(8.0);
        let mut send_clicked = false;
        let mut close_clicked = false;

        let (pending_or_failed, failed_count, sent_count) =
            state.batch.as_ref().map_or((0, 0, 0), |b| (b.pending_or_failed_count(), b.failed_count(), b.sent_count()));
        let can_send = !busy && !state.dirty && confirmed && pending_or_failed > 0;
        let show_retry = sent_count > 0 && failed_count > 0;

        ui.horizontal(|ui| {
            if busy {
                ui.add_enabled(false, egui::Button::new(tr("Sending...")).min_size(vec2(120.0, 24.0)));
            } else {
                let primary_label = if show_retry { tr("Retry Failed") } else { tr("Send Messages") };
                if ui.add_enabled(can_send, egui::Button::new(RichText::new(primary_label).strong()).min_size(vec2(120.0, 24.0))).clicked() {
                    send_clicked = true;
                }
            }
            if ui.add_enabled(!busy, egui::Button::new(tr("Close")).min_size(vec2(84.0, 24.0))).clicked() {
                close_clicked = true;
            }
        });

        if send_clicked {
            state.start_send(ui.ctx());
        }

        if !busy && (close_clicked || ui.input(|i| i.key_pressed(egui::Key::Escape))) { Act::Close } else { Act::Keep }
    }
}

fn security_label(sec: SmtpSecurity) -> &'static str {
    match sec {
        SmtpSecurity::Plain => tr("Plain (local relay)"),
        SmtpSecurity::StartTls => tr("STARTTLS"),
        SmtpSecurity::ImplicitTls => tr("Implicit TLS"),
    }
}

fn status_badge(status: &DeliveryStatus) -> &'static str {
    match status {
        DeliveryStatus::Pending => tr("Pending"),
        DeliveryStatus::Sent { .. } => tr("Sent"),
        DeliveryStatus::Failed { .. } => tr("Failed"),
        DeliveryStatus::Skipped { .. } => tr("Skipped"),
    }
}

fn preview_status_text(status: &DeliveryStatus, normal: Color32) -> (String, Color32) {
    match status {
        DeliveryStatus::Pending => (tr("Ready to send").to_owned(), normal),
        DeliveryStatus::Sent { message_id } => (trf("Sent ({id})", &[("id", message_id)]), Color32::from_rgb(24, 128, 56)),
        DeliveryStatus::Failed { reason } => (trf("Failed: {reason}", &[("reason", reason)]), Color32::from_rgb(190, 48, 48)),
        DeliveryStatus::Skipped { reason } => (trf("Skipped: {reason}", &[("reason", reason)]), Color32::from_rgb(140, 110, 0)),
    }
}

fn preview_contents_label(inline_pages: usize, pdf: Option<&str>) -> String {
    match (inline_pages, pdf) {
        (0, None) => tr("Plain text only").to_owned(),
        (n, None) => trn(n, "{n} inline page", "{n} inline pages"),
        (0, Some(name)) => trf("PDF: {name}", &[("name", &name)]),
        (n, Some(name)) => {
            let pages = trn(n, "{n} inline page", "{n} inline pages");
            let pdf = trf("PDF: {name}", &[("name", &name)]);
            format!("{pages}, {pdf}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pubcraft_core::model::TemplateKind;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn mail_delivery_state_requires_confirmation_and_tracks_retries() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(Vec::<String>::new()));
        let rec_clone = Arc::clone(&received);
        let reject_second = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let rej_clone = Arc::clone(&reject_second);

        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut writer = stream.try_clone().unwrap();
                let mut reader = BufReader::new(stream);
                let _ = writer.write_all(b"220 test.local ESMTP\r\n");
                let _ = writer.flush();
                let mut line = String::new();
                let mut current_rcpt = String::new();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    let cmd = line.trim_end_matches(['\r', '\n']);
                    let upper = cmd.to_ascii_uppercase();
                    if upper.starts_with("EHLO") {
                        let _ = writer.write_all(b"250-test.local\r\n250 8BITMIME\r\n");
                    } else if upper.starts_with("MAIL FROM:") || upper == "RSET" {
                        let _ = writer.write_all(b"250 Ok\r\n");
                    } else if upper.starts_with("RCPT TO:") {
                        let addr = cmd[8..].trim().trim_matches(['<', '>']).to_owned();
                        if addr == "morgan@example.org" && rej_clone.load(std::sync::atomic::Ordering::Relaxed) {
                            let _ = writer.write_all(b"450 4.2.1 Try again later\r\n");
                        } else {
                            current_rcpt = addr;
                            let _ = writer.write_all(b"250 Ok\r\n");
                        }
                    } else if upper == "DATA" {
                        let _ = writer.write_all(b"354 End data\r\n");
                        let _ = writer.flush();
                        loop {
                            line.clear();
                            if reader.read_line(&mut line).unwrap_or(0) == 0 || line == ".\r\n" {
                                break;
                            }
                        }
                        rec_clone.lock().unwrap().push(current_rcpt.clone());
                        let _ = writer.write_all(b"250 Ok\r\n");
                    } else if upper == "QUIT" {
                        let _ = writer.write_all(b"221 Bye\r\n");
                        let _ = writer.flush();
                        break;
                    }
                    let _ = writer.flush();
                }
            }
        });

        let mut doc = Publication::from_template(TemplateKind::BlankLetter);
        let rows = [
            ["First Name", "Last Name", "Email"],
            ["Jordan", "Ellis", "jordan@example.org"],
            ["Morgan", "Chen", "morgan@example.org"],
            ["Taylor", "Brooks", "taylor@example.org"],
        ];
        doc.mail_merge.load(rows.iter().map(|r| r.iter().map(|v| (*v).to_owned()).collect()).collect(), None).unwrap();
        let mut state = MailDeliveryState::new(
            &doc,
            Some(MailOptions { to: "<<Email>>".into(), subject: "Hi <<First Name>>".into(), text: "Hello".into(), pages: false, pdf: false }),
        );
        state.account.host = "127.0.0.1".into();
        state.port_text = port.to_string();
        state.account.sender_email = "sender@example.org".into();

        // Must not send without confirmation.
        let ctx = egui::Context::default();
        state.start_send(&ctx);
        assert!(state.in_flight.is_none());
        assert!(state.last_error.is_some());

        // Confirm and send first pass (morgan rejects with 450).
        state.batch.as_mut().unwrap().confirm();
        state.start_send(&ctx);
        while state.in_flight.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            state.poll();
        }
        let first = state.last_report.unwrap();
        assert_eq!((first.sent_now, first.failed_now), (2, 1));

        // Retry after clearing rejection: only morgan is retried.
        reject_second.store(false, std::sync::atomic::Ordering::Relaxed);
        state.start_send(&ctx);
        while state.in_flight.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            state.poll();
        }
        let retry = state.last_report.unwrap();
        assert_eq!((retry.attempted, retry.sent_now, retry.already_sent, retry.total_sent), (1, 1, 2, 3));
        assert_eq!(*received.lock().unwrap(), ["jordan@example.org", "taylor@example.org", "morgan@example.org"]);

        server.join().unwrap();
    }
}
