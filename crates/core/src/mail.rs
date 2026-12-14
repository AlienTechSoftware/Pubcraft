//! A publication as e-mail: message files that the user's own mail program opens and sends. Pubcraft
//! never sends anything itself.

use craft_mime::{Boundaries, Entity, File, encode_unstructured, format_address_list, parse_address_list, write_message};

use crate::export::{self, ImageKind};
use crate::fields::FieldContext;
use crate::model::*;
use crate::pdf::{self, PdfOptions};
use crate::props::RichText;
use crate::render::{RenderOptions, Renderer};
use crate::scene::Node;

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

/// The message for one recipient, or for nobody in particular.
pub fn message(doc: &Publication, o: &MailOptions, record: Option<usize>) -> Result<Vec<u8>, String> {
    let cx = FieldContext { publication: doc, page: 0, record, now: chrono::Local::now() };
    let fill = |t: &str| cx.resolve(t, &RichText::default()).map_or_else(|| t.to_owned(), |r| r.0);
    let to = parse_address_list(&fill(&o.to));
    let to: Vec<_> = to.into_iter().filter(|m| m.email.contains('@')).collect();
    if to.is_empty() && record.is_some() {
        return Err("there is no e-mail address".to_owned());
    }
    let mut parts = Vec::new();
    let mut edges = Boundaries::new("=_pubcraft_");
    let words = fill(&o.text);
    if o.pages {
        let r = Renderer::new(doc, RenderOptions::print(record));
        let (mut html, mut plain, mut files) = (String::new(), words.clone(), Vec::new());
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
            files.push((id, png));
        }
        let page = Entity::text("html", &format!("<!DOCTYPE html>\n<html><body style=\"margin:8px\">\n{html}</body></html>\n"));
        let pictures = files.iter().enumerate().map(|(i, (id, png))| {
            Entity::file(&File { media_type: "image/png", name: &format!("page{}.png", i + 1), inline: true, content_id: id, data: png })
        });
        let whole: Vec<Entity> = std::iter::once(page).chain(pictures).collect();
        let whole = Entity::multipart("related", &[("type", "text/html")], &whole, &mut edges);
        parts.push(Entity::multipart("alternative", &[], &[Entity::text("plain", plain.trim_start()), whole], &mut edges));
    } else {
        parts.push(Entity::text("plain", &words));
    }
    if o.pdf {
        let data = pdf::export_with(doc, &PdfOptions { render: RenderOptions::print(record), ..Default::default() }).map_err(|e| e.to_string())?;
        let name = format!("{}.pdf", export::file_stem(&doc.title));
        parts.push(Entity::file(&File { media_type: "application/pdf", name: &name, data: &data, ..Default::default() }));
    }
    let body = match <[Entity; 1]>::try_from(parts) {
        Ok([one]) => one,
        Err(all) => Entity::multipart("mixed", &[], &all, &mut edges),
    };
    let subject = encode_unstructured("Subject", fill(&o.subject).trim());
    let to = format_address_list(&to);
    let date = chrono::Local::now().to_rfc2822();
    let mut headers = vec![("Date", date.as_str()), ("Subject", subject.as_str())];
    if !to.is_empty() {
        headers.push(("To", &to));
    }
    // Mail programs that know it open the message for writing instead of as one that came in.
    headers.push(("X-Unsent", "1"));
    Ok(write_message(&headers, &body))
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
