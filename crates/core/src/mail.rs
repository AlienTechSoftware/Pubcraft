//! A publication as e-mail: message files that the user's own mail program opens and sends, and
//! opt-in SMTP delivery of a reviewed mail merge.

pub mod smtp;

use craft_mime::{
    Boundaries, Entity, File, Mailbox, clean_id, encode_unstructured, format_address, format_address_list, parse_address_list, write_message,
};

use crate::export::{self, ImageKind};
use crate::fields::FieldContext;
use crate::model::*;
use crate::pdf::{self, PdfOptions};
use crate::props::RichText;
use crate::render::{RenderOptions, Renderer};
use crate::scene::Node;

pub use smtp::{MailAccountConfig, SmtpSecurity};
use smtp::{SmtpSendError, SmtpSession, validate_smtp_address};

/// Width of the pages inside a message, in CSS pixels: what mail programs show without scrolling.
const WIDTH: f32 = 640.0;

#[derive(Clone, Debug, PartialEq)]
pub struct MailOptions {
    /// An address, or codes such as `<<Email>>`.
    pub to: String,
    pub subject: String,
    /// The words of the message when the pages are not in it.
    pub text: String,
    /// The pages themselves in the message.
    pub pages: bool,
    /// The publication as a PDF attached to it.
    pub pdf: bool,
}

impl Default for MailOptions {
    fn default() -> Self {
        Self { to: String::new(), subject: String::new(), text: String::new(), pages: true, pdf: false }
    }
}

struct ComposedMessage {
    to: Vec<Mailbox>,
    subject_plain: String,
    subject_encoded: String,
    intro_text: String,
    body_preview: String,
    inline_pages: usize,
    pdf_attachment: Option<String>,
    body: Entity,
    date: String,
}

fn compose(doc: &Publication, o: &MailOptions, record: Option<usize>) -> Result<ComposedMessage, String> {
    let cx = FieldContext { publication: doc, page: 0, record, now: chrono::Local::now() };
    let fill = |t: &str| cx.resolve(t, &RichText::default()).map_or_else(|| t.to_owned(), |r| r.0);
    let to: Vec<_> = parse_address_list(&fill(&o.to)).into_iter().filter(|m| m.email.contains('@')).collect();
    if to.is_empty() && record.is_some() {
        return Err("there is no e-mail address".to_owned());
    }
    let mut parts = Vec::new();
    let mut edges = Boundaries::new("=_pubcraft_");
    let words = fill(&o.text);
    let mut inline_pages = 0usize;
    let body_preview;
    if o.pages {
        let r = Renderer::new(doc, RenderOptions::print(record));
        let (mut html, mut plain, mut preview, mut files) = (String::new(), words.clone(), words.clone(), Vec::new());
        if !words.trim().is_empty() {
            html.push_str(&format!("<p style=\"font-family:sans-serif\">{}</p>\n", export::escape(&words).replace('\n', "<br>\n")));
        }
        for i in 0..doc.pages.len() {
            let scene = r.page(i);
            let [w, h] = scene.size;
            let shown = WIDTH.min(w * 96.0 / 72.0);
            // Twice as fine as it is shown, for sharp screens.
            let png = export::scene_image(&scene, shown * 2.0 / w.max(1.0) * 72.0, ImageKind::Png, false)?;
            let text = export::scene_text(&scene);
            let spaced = page_preview_text(&scene);
            let (id, map) = (format!("page{}@pubcraft", i + 1), format!("links{}", i + 1));
            let mut areas = String::new();
            links(&scene.nodes, kurbo::Affine::IDENTITY, shown / w.max(1.0), &mut areas);
            html.push_str(&format!(
                "<p style=\"margin:0 0 16px 0\"><img src=\"cid:{id}\" width=\"{shown:.0}\" height=\"{:.0}\" border=\"0\" alt=\"{}\"{}></p>\n",
                shown * h / w.max(1.0),
                export::escape(text.trim()),
                if areas.is_empty() { String::new() } else { format!(" usemap=\"#{map}\"") }
            ));
            if !areas.is_empty() {
                html.push_str(&format!("<map name=\"{map}\">\n{areas}</map>\n"));
            }
            plain.push_str(&format!("\n{}\n", text.trim()));
            if !spaced.trim().is_empty() {
                if !preview.trim().is_empty() {
                    preview.push_str("\n\n");
                }
                preview.push_str(spaced.trim());
            }
            files.push((id, png));
        }
        inline_pages = files.len();
        body_preview = preview;
        let page = Entity::text("html", &format!("<!DOCTYPE html>\n<html><body style=\"margin:8px\">\n{html}</body></html>\n"));
        let pictures = files.iter().enumerate().map(|(i, (id, png))| {
            Entity::file(&File { media_type: "image/png", name: &format!("page{}.png", i + 1), inline: true, content_id: id, data: png })
        });
        let whole: Vec<Entity> = std::iter::once(page).chain(pictures).collect();
        let whole = Entity::multipart("related", &[("type", "text/html")], &whole, &mut edges);
        parts.push(Entity::multipart("alternative", &[], &[Entity::text("plain", plain.trim_start()), whole], &mut edges));
    } else {
        body_preview = words.clone();
        parts.push(Entity::text("plain", &words));
    }
    let pdf_attachment = if o.pdf {
        let data = pdf::export_with(doc, &PdfOptions { render: RenderOptions::print(record), ..Default::default() }).map_err(|e| e.to_string())?;
        let name = format!("{}.pdf", export::file_stem(&doc.title));
        parts.push(Entity::file(&File { media_type: "application/pdf", name: &name, data: &data, ..Default::default() }));
        Some(name)
    } else {
        None
    };
    let body = match <[Entity; 1]>::try_from(parts) {
        Ok([one]) => one,
        Err(all) => Entity::multipart("mixed", &[], &all, &mut edges),
    };
    let subject_plain = fill(&o.subject).trim().to_owned();
    let subject_encoded = encode_unstructured("Subject", &subject_plain);
    let date = cx.now.to_rfc2822();
    Ok(ComposedMessage { to, subject_plain, subject_encoded, intro_text: words, body_preview, inline_pages, pdf_attachment, body, date })
}

/// The message for one recipient, or for nobody in particular.
pub fn message(doc: &Publication, o: &MailOptions, record: Option<usize>) -> Result<Vec<u8>, String> {
    let composed = compose(doc, o, record)?;
    let to = format_address_list(&composed.to);
    let mut headers = vec![("Date", composed.date.as_str()), ("Subject", composed.subject_encoded.as_str())];
    if !to.is_empty() {
        headers.push(("To", &to));
    }
    // Mail programs that know it open the message for writing instead of as one that came in.
    headers.push(("X-Unsent", "1"));
    Ok(write_message(&headers, &composed.body))
}

/// A message for every included recipient with its file name, and whom none could be written for.
pub fn merge(doc: &Publication, o: &MailOptions) -> Result<(Vec<(String, Vec<u8>)>, Vec<String>), String> {
    let all = doc.mail_merge.included();
    if all.is_empty() {
        return Err("No recipients are ticked.".to_owned());
    }
    let digits = all.len().to_string().len();
    let (mut out, mut left) = (Vec::new(), Vec::new());
    for (i, r) in all.into_iter().enumerate() {
        let who = doc.mail_merge.value(r, "Recipient Name").unwrap_or_default();
        match message(doc, o, Some(r)) {
            Ok(m) => out.push((format!("{:0digits$} {}.eml", i + 1, export::file_stem(&who)), m)),
            Err(e) => left.push(format!("{}: {e}", if who.is_empty() { format!("Recipient {}", r + 1) } else { who })),
        }
    }
    Ok((out, left))
}

/// Outcome for a single recipient in a [`MergeDeliveryBatch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeliveryStatus {
    Pending,
    Sent { message_id: String },
    Failed { reason: String },
    Skipped { reason: String },
}

impl DeliveryStatus {
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Pending)
    }

    pub fn is_sent(&self) -> bool {
        matches!(self, Self::Sent { .. })
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    pub fn is_skipped(&self) -> bool {
        matches!(self, Self::Skipped { .. })
    }

    /// Whether this recipient should be attempted by [`send_pending`].
    pub fn needs_send(&self) -> bool {
        matches!(self, Self::Pending | Self::Failed { .. })
    }
}

/// Reviewed summary of one recipient's rendered message before and after sending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessagePreview {
    pub recipient_name: String,
    pub to_addresses: Vec<String>,
    pub to_display: String,
    pub subject: String,
    pub intro_text: String,
    pub body_preview: String,
    pub attachment_summary: String,
    pub inline_pages: usize,
    pub pdf_attachment: Option<String>,
}

/// One recipient entry in a [`MergeDeliveryBatch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveryItem {
    pub row_index: usize,
    pub message_id: String,
    pub preview: MessagePreview,
    pub status: DeliveryStatus,
    subject_encoded: String,
    date: String,
    body: Option<Entity>,
}

impl DeliveryItem {
    /// Render the outbound RFC 5322 `.eml` bytes for this recipient with the given sender `From` mailbox.
    /// Returns `None` if this item was skipped during preparation.
    pub fn render_eml(&self, from: &Mailbox) -> Option<Vec<u8>> {
        let body = self.body.as_ref()?;
        let from_header = format_address(from)?;
        let msg_id = format!("<{}>", clean_id(&self.message_id));
        let mut headers = vec![
            ("From", from_header.as_str()),
            ("Date", self.date.as_str()),
            ("Subject", self.subject_encoded.as_str()),
            ("Message-ID", msg_id.as_str()),
        ];
        if !self.preview.to_display.is_empty() {
            headers.push(("To", self.preview.to_display.as_str()));
        }
        Some(write_message(&headers, body))
    }
}

/// Summary counts returned by [`MergeDeliveryBatch::summary`] and [`send_pending`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeliveryReport {
    pub total: usize,
    pub attempted: usize,
    pub sent_now: usize,
    pub failed_now: usize,
    pub already_sent: usize,
    pub skipped: usize,
    pub total_sent: usize,
    pub total_failed: usize,
    pub total_pending: usize,
}

/// A prepared mail merge delivery batch with an explicit opt-in confirmation gate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeDeliveryBatch {
    items: Vec<DeliveryItem>,
    confirmed: bool,
}

impl MergeDeliveryBatch {
    /// Prepare messages and previews for every ticked recipient in `doc`.
    ///
    /// Recipients without a valid e-mail address are recorded as [`DeliveryStatus::Skipped`]
    /// so the reviewer sees every ticked row before confirming delivery.
    pub fn prepare(doc: &Publication, o: &MailOptions) -> Result<Self, String> {
        let all = doc.mail_merge.included();
        if all.is_empty() {
            return Err("No recipients are ticked.".to_owned());
        }
        let mut items = Vec::with_capacity(all.len());
        for row_index in all {
            let who = doc.mail_merge.value(row_index, "Recipient Name").unwrap_or_default();
            let recipient_name = if who.trim().is_empty() { format!("Recipient {}", row_index + 1) } else { who.trim().to_owned() };
            let message_id = new_message_id(row_index);
            match compose(doc, o, Some(row_index)) {
                Ok(c) => {
                    let to_addresses: Vec<String> = c.to.iter().map(|m| m.email.trim().to_owned()).collect();
                    let to_display = format_address_list(&c.to);
                    let attachment_summary = format_attachment_summary(c.inline_pages, c.pdf_attachment.as_deref());
                    let invalid = to_addresses.iter().find_map(|addr| validate_smtp_address(addr).err().map(|e| format!("{addr}: {e}")));
                    let (status, body) = if let Some(reason) = invalid {
                        (DeliveryStatus::Skipped { reason: format!("Invalid e-mail address ({reason})") }, None)
                    } else {
                        (DeliveryStatus::Pending, Some(c.body))
                    };
                    items.push(DeliveryItem {
                        row_index,
                        message_id,
                        preview: MessagePreview {
                            recipient_name,
                            to_addresses,
                            to_display,
                            subject: c.subject_plain,
                            intro_text: c.intro_text,
                            body_preview: c.body_preview,
                            attachment_summary,
                            inline_pages: c.inline_pages,
                            pdf_attachment: c.pdf_attachment,
                        },
                        status,
                        subject_encoded: c.subject_encoded,
                        date: c.date,
                        body,
                    });
                }
                Err(reason) => {
                    let cx = FieldContext { publication: doc, page: 0, record: Some(row_index), now: chrono::Local::now() };
                    let fill = |t: &str| cx.resolve(t, &RichText::default()).map_or_else(|| t.to_owned(), |r| r.0);
                    let subject = fill(&o.subject).trim().to_owned();
                    let body_preview = fill(&o.text);
                    let inline_pages = if o.pages { doc.pages.len() } else { 0 };
                    let pdf_attachment = o.pdf.then(|| format!("{}.pdf", export::file_stem(&doc.title)));
                    let attachment_summary = format_attachment_summary(inline_pages, pdf_attachment.as_deref());
                    items.push(DeliveryItem {
                        row_index,
                        message_id,
                        preview: MessagePreview {
                            recipient_name,
                            to_addresses: Vec::new(),
                            to_display: String::new(),
                            subject,
                            intro_text: body_preview.clone(),
                            body_preview,
                            attachment_summary,
                            inline_pages,
                            pdf_attachment,
                        },
                        status: DeliveryStatus::Skipped { reason },
                        subject_encoded: String::new(),
                        date: String::new(),
                        body: None,
                    });
                }
            }
        }
        Ok(Self { items, confirmed: false })
    }

    pub fn items(&self) -> &[DeliveryItem] {
        &self.items
    }

    pub fn is_confirmed(&self) -> bool {
        self.confirmed
    }

    /// Record the user's explicit opt-in confirmation to send this reviewed batch.
    pub fn confirm(&mut self) {
        self.confirmed = true;
    }

    /// Clear the opt-in confirmation so sending is blocked until re-confirmed.
    pub fn revoke_confirmation(&mut self) {
        self.confirmed = false;
    }

    pub fn pending_or_failed_count(&self) -> usize {
        self.items.iter().filter(|i| i.status.needs_send()).count()
    }

    pub fn sent_count(&self) -> usize {
        self.items.iter().filter(|i| i.status.is_sent()).count()
    }

    pub fn failed_count(&self) -> usize {
        self.items.iter().filter(|i| i.status.is_failed()).count()
    }

    pub fn skipped_count(&self) -> usize {
        self.items.iter().filter(|i| i.status.is_skipped()).count()
    }

    pub fn summary(&self) -> DeliveryReport {
        DeliveryReport {
            total: self.items.len(),
            attempted: 0,
            sent_now: 0,
            failed_now: 0,
            already_sent: self.sent_count(),
            skipped: self.skipped_count(),
            total_sent: self.sent_count(),
            total_failed: self.failed_count(),
            total_pending: self.items.iter().filter(|i| i.status.is_pending()).count(),
        }
    }
}

/// Send all `Pending` and `Failed` recipients in `batch` through `config`, skipping `Sent` and
/// `Skipped` recipients so retries never double-send completed messages.
///
/// Refuses to connect or send unless [`MergeDeliveryBatch::confirm`] has been called.
pub fn send_pending(batch: &mut MergeDeliveryBatch, config: &MailAccountConfig) -> Result<DeliveryReport, String> {
    if !batch.is_confirmed() {
        return Err("Sending is not confirmed. Review the recipients and messages and confirm before sending.".to_owned());
    }
    config.validate()?;
    let from = config.sender_mailbox()?;

    let already_sent = batch.sent_count();
    let skipped = batch.skipped_count();
    let targets: Vec<usize> = batch.items.iter().enumerate().filter(|(_, i)| i.status.needs_send()).map(|(idx, _)| idx).collect();

    if targets.is_empty() {
        return Ok(DeliveryReport {
            total: batch.items.len(),
            attempted: 0,
            sent_now: 0,
            failed_now: 0,
            already_sent,
            skipped,
            total_sent: already_sent,
            total_failed: batch.failed_count(),
            total_pending: 0,
        });
    }

    let mut session = Some(SmtpSession::connect(config)?);
    let mut attempted = 0usize;
    let mut sent_now = 0usize;
    let mut failed_now = 0usize;

    for idx in targets {
        let Some(eml) = batch.items[idx].render_eml(&from) else {
            batch.items[idx].status = DeliveryStatus::Skipped { reason: "Message body was not prepared".to_owned() };
            continue;
        };
        let recipients = batch.items[idx].preview.to_addresses.clone();
        attempted += 1;

        if session.is_none() {
            match SmtpSession::connect(config) {
                Ok(s) => session = Some(s),
                Err(reason) => {
                    batch.items[idx].status = DeliveryStatus::Failed { reason };
                    failed_now += 1;
                    continue;
                }
            }
        }

        let active = session.as_mut().expect("session connected above");
        match active.send_message(&from.email, &recipients, &eml) {
            Ok(_) => {
                let message_id = batch.items[idx].message_id.clone();
                batch.items[idx].status = DeliveryStatus::Sent { message_id };
                sent_now += 1;
            }
            Err(SmtpSendError::Rejected(reason)) => {
                batch.items[idx].status = DeliveryStatus::Failed { reason };
                failed_now += 1;
                if !active.rset() {
                    session = None;
                }
            }
            Err(SmtpSendError::Transport(reason)) => {
                batch.items[idx].status = DeliveryStatus::Failed { reason };
                failed_now += 1;
                session = None;
            }
        }
    }

    if let Some(mut s) = session {
        s.quit();
    }

    Ok(DeliveryReport {
        total: batch.items.len(),
        attempted,
        sent_now,
        failed_now,
        already_sent,
        skipped,
        total_sent: batch.sent_count(),
        total_failed: batch.failed_count(),
        total_pending: batch.items.iter().filter(|i| i.status.is_pending()).count(),
    })
}

fn page_preview_text(scene: &crate::scene::Scene) -> String {
    fn walk(nodes: &[Node], m: kurbo::Affine, out: &mut String, last_y: &mut f32, last_end_x: &mut f32) {
        for n in nodes {
            match n {
                Node::Glyphs(run) if !run.text.trim().is_empty() => {
                    let first = run.glyphs.first().map(|g| m * kurbo::Point::new(f64::from(g.x), f64::from(g.y)));
                    let last = run.glyphs.last().map(|g| m * kurbo::Point::new(f64::from(g.x + g.advance), f64::from(g.y)));
                    let (x, y) = first.map_or((*last_end_x, *last_y), |p| (p.x as f32, p.y as f32));
                    let end_x = last.map_or(x, |p| p.x as f32);
                    if !out.is_empty() {
                        if (y - *last_y).abs() > 0.5 || x < *last_end_x - 1.0 {
                            out.push('\n');
                        } else if x - *last_end_x > (run.size * 0.2).max(1.0) && !out.ends_with([' ', '\n']) {
                            out.push(' ');
                        }
                    }
                    *last_y = y;
                    *last_end_x = end_x;
                    out.push_str(&run.text);
                }
                Node::Group(g) if !g.is_echo() => walk(&g.nodes, m * g.transform, out, last_y, last_end_x),
                _ => {}
            }
        }
    }
    let (mut out, mut last_y, mut last_end_x) = (String::new(), f32::NEG_INFINITY, f32::NEG_INFINITY);
    walk(&scene.nodes, kurbo::Affine::IDENTITY, &mut out, &mut last_y, &mut last_end_x);
    out.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").replace("\u{ad}\n", "").replace('\u{ad}', "")
}

fn new_message_id(row_index: usize) -> String {
    let mut rnd = [0u8; 8];
    let _ = getrandom::fill(&mut rnd);
    let hex: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let ts = chrono::Utc::now().timestamp_millis();
    format!("pubcraft-{ts}-{}-{hex}@pubcraft.local", row_index + 1)
}

fn format_attachment_summary(inline_pages: usize, pdf: Option<&str>) -> String {
    let mut parts = Vec::new();
    if inline_pages > 0 {
        let noun = if inline_pages == 1 { "inline page image" } else { "inline page images" };
        parts.push(format!("{inline_pages} {noun}"));
    }
    if let Some(name) = pdf {
        parts.push(name.to_owned());
    }
    if parts.is_empty() { "Plain text only".to_owned() } else { parts.join(", ") }
}

fn links(nodes: &[Node], m: kurbo::Affine, k: f32, out: &mut String) {
    for n in nodes {
        match n {
            Node::Link { rect, target } if craft_pdf::safe_url(target.trim()) => {
                let r = m.transform_rect_bbox(*rect).scale_from_origin(f64::from(k));
                out.push_str(&format!(
                    "<area shape=\"rect\" coords=\"{:.0},{:.0},{:.0},{:.0}\" href=\"{4}\" alt=\"{4}\">\n",
                    r.x0,
                    r.y0,
                    r.x1,
                    r.y1,
                    export::escape(target.trim())
                ));
            }
            Node::Group(g) if g.tint.is_none() => links(&g.nodes, m * g.transform, k, out),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_mime::{Limits, Part, parse};

    fn doc() -> Publication {
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        d.title = "Sp\u{e9}cial offer.pubx".into();
        let rows =
            [["First Name", "Last Name", "Email"], ["Ana", "L\u{f3}pez", "ana@example.org"], ["Bo", "Berg", ""], ["Cy", "Dee", "cy@example.org"]];
        d.mail_merge.load(rows.iter().map(|r| r.iter().map(|v| (*v).to_owned()).collect()).collect(), None).unwrap();
        let mut o = d.new_text_box([72.0, 72.0, 300.0, 60.0]);
        if let PubObjectKind::TextBox(t) = &mut o.kind {
            t.text = "Hello <<First Name>> & friends".into();
        }
        o.props.link = Some("https://example.org/?a=1&b=2".into());
        d.insert(o);
        d
    }

    fn leaves(m: &Part) -> Vec<String> {
        m.leaves().iter().map(|p| p.media_type().to_owned()).collect()
    }

    #[test]
    fn every_recipient_with_an_address_gets_a_message() {
        let o = MailOptions { to: "<<Email>>".into(), subject: "For <<First Name>> \u{2764}".into(), pdf: true, ..Default::default() };
        let (made, left) = merge(&doc(), &o).unwrap();
        assert_eq!(made.len(), 2);
        assert!(left.len() == 1 && left[0].starts_with("Bo Berg"), "{left:?}");
        assert!(made[0].0.starts_with("1 Ana") && made[0].0.ends_with(".eml"), "{}", made[0].0);
        assert!(made[0].1.is_ascii(), "only plain bytes travel");
        let m = parse(&made[0].1, &Limits::default()).root;
        let head = |n: &str| m.headers.get(n).map(craft_mime::decode_words).unwrap_or_default();
        assert_eq!((head("Subject").as_str(), head("To").as_str()), ("For Ana \u{2764}", "ana@example.org"));
        assert_eq!(leaves(&m), ["text/plain", "text/html", "image/png", "application/pdf"]);
        let parts = m.leaves();
        assert!(parts[0].text().contains("Hello Ana & friends"), "{}", parts[0].text());
        let html = parts[1].text();
        assert!(html.contains("cid:page1@pubcraft") && html.contains("alt=\"Hello Ana &amp; friends\""), "{html}");
        assert!(html.contains("href=\"https://example.org/?a=1&amp;b=2\""), "{html}");
        assert!(parts[2].data().starts_with(b"\x89PNG") && parts[3].data().starts_with(b"%PDF"));
        assert!(parts[3].file_name().is_some_and(|n| n.contains("Sp\u{e9}cial")));
    }

    #[test]
    fn nothing_typed_can_add_headers() {
        let o = MailOptions {
            to: "a@example.org\r\nBcc: all@example.org".into(),
            subject: "Hi\r\nBcc: x@example.org".into(),
            pages: false,
            ..Default::default()
        };
        let bytes = message(&doc(), &o, None).unwrap();
        let m = parse(&bytes, &Limits::default()).root;
        assert!(m.headers.get("Bcc").is_none(), "{}", String::from_utf8_lossy(&bytes));
        assert_eq!(leaves(&m), ["text/plain"]);
    }

    #[test]
    fn a_message_to_nobody_is_a_draft() {
        let o = MailOptions { subject: "News".into(), ..Default::default() };
        let m = parse(&message(&doc(), &o, None).unwrap(), &Limits::default()).root;
        assert!(m.headers.get("To").is_none() && m.headers.get("X-Unsent").is_some());
        let mut none = doc();
        none.mail_merge.rows.clear();
        assert!(merge(&none, &o).is_err());
    }
}
