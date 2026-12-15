//! Integration tests for opt-in SMTP mail merge delivery against a local `TcpListener` mock sink.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use craft_mime::base64::STANDARD;
use craft_mime::{Limits, decode_words, parse};
use pubcraft_core::mail::{DeliveryStatus, MailAccountConfig, MailOptions, MergeDeliveryBatch, SmtpSecurity, send_pending};
use pubcraft_core::model::{PubObjectKind, Publication, TemplateKind};

#[derive(Clone, Debug)]
struct ReceivedMessage {
    ehlo: String,
    mail_from: String,
    rcpt_to: Vec<String>,
    data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AuthExpectation {
    None,
    Plain { user: String, pass: String },
    Login { user: String, pass: String },
    RequireStartTls,
}

#[derive(Default)]
struct SinkState {
    auth: Option<AuthExpectation>,
    reject_rcpt: HashMap<String, (u16, String)>,
    received: Vec<ReceivedMessage>,
    connections: usize,
    authenticated_users: Vec<String>,
}

struct MockSmtpSink {
    port: u16,
    state: Arc<Mutex<SinkState>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockSmtpSink {
    fn start(auth: AuthExpectation) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local mock SMTP port");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();

        let state = Arc::new(Mutex::new(SinkState { auth: Some(auth), ..Default::default() }));
        let stop = Arc::new(AtomicBool::new(false));

        let s = Arc::clone(&state);
        let flag = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let s_conn = Arc::clone(&s);
                        thread::spawn(move || handle_client(stream, s_conn));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Self { port, state, stop, handle: Some(handle) }
    }

    fn set_rejection(&self, email: &str, code: u16, msg: &str) {
        self.state.lock().unwrap().reject_rcpt.insert(email.to_owned(), (code, msg.to_owned()));
    }

    fn clear_rejections(&self) {
        self.state.lock().unwrap().reject_rcpt.clear();
    }

    fn received(&self) -> Vec<ReceivedMessage> {
        self.state.lock().unwrap().received.clone()
    }

    fn connections(&self) -> usize {
        self.state.lock().unwrap().connections
    }
}

impl Drop for MockSmtpSink {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_client(stream: TcpStream, state: Arc<Mutex<SinkState>>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    {
        state.lock().unwrap().connections += 1;
    }

    let send = |w: &mut TcpStream, s: &str| {
        let _ = w.write_all(s.as_bytes());
        let _ = w.write_all(b"\r\n");
        let _ = w.flush();
    };

    send(&mut writer, "220 mock-smtp.local ESMTP ready");

    let auth_mode = state.lock().unwrap().auth.clone().unwrap_or(AuthExpectation::None);
    let mut authed = matches!(auth_mode, AuthExpectation::None);
    let mut ehlo = String::new();
    let mut mail_from: Option<String> = None;
    let mut rcpt_to: Vec<String> = Vec::new();
    let mut line = String::new();

    loop {
        line.clear();
        let Ok(n) = reader.read_line(&mut line) else { break };
        if n == 0 {
            break;
        }
        let cmd = line.trim_end_matches(['\r', '\n']);
        let upper = cmd.to_ascii_uppercase();

        if let Some(arg) = cmd.get(5..).filter(|_| upper.starts_with("EHLO ")) {
            ehlo = arg.trim().to_owned();
            send(&mut writer, "250-mock-smtp.local");
            match &auth_mode {
                AuthExpectation::None => send(&mut writer, "250 8BITMIME"),
                AuthExpectation::Plain { .. } => {
                    send(&mut writer, "250-AUTH PLAIN");
                    send(&mut writer, "250 8BITMIME");
                }
                AuthExpectation::Login { .. } => {
                    send(&mut writer, "250-AUTH LOGIN");
                    send(&mut writer, "250 8BITMIME");
                }
                AuthExpectation::RequireStartTls => {
                    send(&mut writer, "250-STARTTLS");
                    send(&mut writer, "250 8BITMIME");
                }
            }
        } else if upper.starts_with("AUTH PLAIN") {
            let b64 = cmd[10..].trim().to_owned();
            let b64 = if b64.is_empty() {
                send(&mut writer, "334 ");
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                line.trim_end_matches(['\r', '\n']).to_owned()
            } else {
                b64
            };
            let decoded = STANDARD.decode(b64.as_bytes()).unwrap_or_default();
            let parts: Vec<&[u8]> = decoded.split(|b| *b == 0).collect();
            let (u, p) = match parts.as_slice() {
                [_, u, p] => (String::from_utf8_lossy(u).into_owned(), String::from_utf8_lossy(p).into_owned()),
                _ => (String::new(), String::new()),
            };
            if matches!(&auth_mode, AuthExpectation::Plain { user, pass } if *user == u && *pass == p) {
                authed = true;
                state.lock().unwrap().authenticated_users.push(u);
                send(&mut writer, "235 2.7.0 Authentication succeeded");
            } else {
                send(&mut writer, "535 5.7.8 Authentication credentials invalid");
            }
        } else if upper == "AUTH LOGIN" {
            send(&mut writer, "334 VXNlcm5hbWU6");
            line.clear();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            let u_bytes = STANDARD.decode(line.trim().as_bytes()).unwrap_or_default();
            let u = String::from_utf8_lossy(&u_bytes).into_owned();
            send(&mut writer, "334 UGFzc3dvcmQ6");
            line.clear();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            let p_bytes = STANDARD.decode(line.trim().as_bytes()).unwrap_or_default();
            let p = String::from_utf8_lossy(&p_bytes).into_owned();
            if matches!(&auth_mode, AuthExpectation::Login { user, pass } if *user == u && *pass == p) {
                authed = true;
                state.lock().unwrap().authenticated_users.push(u);
                send(&mut writer, "235 2.7.0 Authentication succeeded");
            } else {
                send(&mut writer, "535 5.7.8 Authentication credentials invalid");
            }
        } else if upper.starts_with("MAIL FROM:") {
            if !authed {
                send(&mut writer, "530 5.7.0 Authentication required");
                continue;
            }
            let addr = cmd[10..].trim().trim_matches(['<', '>']).to_owned();
            mail_from = Some(addr);
            rcpt_to.clear();
            send(&mut writer, "250 2.1.0 Ok");
        } else if upper.starts_with("RCPT TO:") {
            let addr = cmd[8..].trim().trim_matches(['<', '>']).to_owned();
            let rejected = state.lock().unwrap().reject_rcpt.get(&addr).cloned();
            if let Some((code, msg)) = rejected {
                send(&mut writer, &format!("{code} {msg}"));
            } else {
                rcpt_to.push(addr);
                send(&mut writer, "250 2.1.5 Ok");
            }
        } else if upper == "DATA" {
            if mail_from.is_none() || rcpt_to.is_empty() {
                send(&mut writer, "503 Bad sequence of commands");
                continue;
            }
            send(&mut writer, "354 End data with <CR><LF>.<CR><LF>");
            let mut body = Vec::new();
            loop {
                line.clear();
                let Ok(n) = reader.read_line(&mut line) else { break };
                if n == 0 {
                    break;
                }
                if line == ".\r\n" || line == ".\n" {
                    break;
                }
                let unstuffed = line.strip_prefix("..").map(|rest| format!(".{rest}")).unwrap_or_else(|| line.clone());
                body.extend_from_slice(unstuffed.as_bytes());
            }
            state.lock().unwrap().received.push(ReceivedMessage {
                ehlo: ehlo.clone(),
                mail_from: mail_from.take().unwrap_or_default(),
                rcpt_to: std::mem::take(&mut rcpt_to),
                data: body,
            });
            send(&mut writer, "250 2.0.0 Ok: queued");
        } else if upper == "RSET" {
            mail_from = None;
            rcpt_to.clear();
            send(&mut writer, "250 2.0.0 Ok");
        } else if upper == "QUIT" {
            send(&mut writer, "221 2.0.0 Bye");
            break;
        } else {
            send(&mut writer, "502 Command not implemented");
        }
    }
}

fn sample_doc() -> Publication {
    let mut doc = Publication::from_template(TemplateKind::BlankLetter);
    doc.title = "Spring Newsletter.pubx".into();
    let rows = [
        ["First Name", "Last Name", "Email"],
        ["Ana", "Lopez", "ana@example.org"],
        ["Bo", "Berg", "bo@example.org"],
        ["Cy", "Dee", "cy@example.org"],
    ];
    doc.mail_merge.load(rows.iter().map(|r| r.iter().map(|v| (*v).to_owned()).collect()).collect(), None).unwrap();
    let mut box_obj = doc.new_text_box([72.0, 72.0, 320.0, 80.0]);
    if let PubObjectKind::TextBox(t) = &mut box_obj.kind {
        t.text = "Hello <<First Name>>!".into();
    }
    doc.insert(box_obj);
    doc
}

fn account_for(port: u16) -> MailAccountConfig {
    MailAccountConfig {
        host: "127.0.0.1".into(),
        port,
        sender_name: "Riverbend Arts".into(),
        sender_email: "news@riverbend.example".into(),
        username: None,
        password: None,
        security: SmtpSecurity::Plain,
        timeout: Duration::from_secs(5),
    }
}

#[test]
fn sending_requires_explicit_opt_in_confirmation() {
    let sink = MockSmtpSink::start(AuthExpectation::None);
    let doc = sample_doc();
    let options = MailOptions { to: "<<Email>>".into(), subject: "Update for <<First Name>>".into(), pages: false, text: "Hi".into(), pdf: false };
    let mut batch = MergeDeliveryBatch::prepare(&doc, &options).unwrap();
    assert!(!batch.is_confirmed());
    assert_eq!(batch.items().len(), 3);

    let err = send_pending(&mut batch, &account_for(sink.port)).unwrap_err();
    assert!(err.to_lowercase().contains("confirm"), "{err}");
    assert_eq!(sink.connections(), 0, "unconfirmed batch must never open a network connection");
    assert!(batch.items().iter().all(|i| i.status == DeliveryStatus::Pending));

    batch.confirm();
    batch.revoke_confirmation();
    assert!(send_pending(&mut batch, &account_for(sink.port)).is_err());
    assert_eq!(sink.connections(), 0);
}

#[test]
fn delivers_merged_recipients_and_verifies_envelope_and_rfc5322_payloads() {
    let sink = MockSmtpSink::start(AuthExpectation::None);
    let doc = sample_doc();
    let options = MailOptions {
        to: "<<Email>>".into(),
        subject: "Update for <<First Name>>".into(),
        text: "Dear <<First Name>>,\n.Leading dot line stays intact.".into(),
        pages: true,
        pdf: true,
    };

    let mut batch = MergeDeliveryBatch::prepare(&doc, &options).unwrap();
    assert_eq!(batch.items().len(), 3);
    assert_eq!(batch.items()[0].preview.to_addresses, ["ana@example.org"]);
    assert_eq!(batch.items()[0].preview.subject, "Update for Ana");
    assert!(batch.items()[0].preview.body_preview.contains("Hello Ana!"));
    assert!(batch.items()[0].preview.attachment_summary.contains("inline page image"));
    assert!(batch.items()[0].preview.attachment_summary.contains("Spring Newsletter.pdf"));

    batch.confirm();
    let report = send_pending(&mut batch, &account_for(sink.port)).unwrap();
    assert_eq!((report.total, report.attempted, report.sent_now, report.failed_now, report.skipped), (3, 3, 3, 0, 0));
    assert!(batch.items().iter().all(|i| i.status.is_sent()));

    let received = sink.received();
    assert_eq!(received.len(), 3);
    assert_eq!(received[0].ehlo, "riverbend.example");
    assert_eq!(received[0].mail_from, "news@riverbend.example");
    assert_eq!(received[0].rcpt_to, ["ana@example.org"]);
    assert_eq!(received[1].rcpt_to, ["bo@example.org"]);
    assert_eq!(received[2].rcpt_to, ["cy@example.org"]);

    for (idx, (msg, item)) in received.iter().zip(batch.items()).enumerate() {
        let parsed = parse(&msg.data, &Limits::default()).root;
        let head = |k: &str| parsed.headers.get(k).map(decode_words).unwrap_or_default();
        assert!(head("From").contains("news@riverbend.example"), "{}", head("From"));
        assert!(head("From").contains("Riverbend Arts"), "{}", head("From"));
        assert_eq!(head("To"), item.preview.to_display);
        assert_eq!(head("Subject"), item.preview.subject);
        assert!(head("Message-ID").contains(&item.message_id));
        assert!(parsed.headers.get("X-Unsent").is_none(), "sent SMTP messages must not have X-Unsent");

        let leaves = parsed.leaves();
        let types: Vec<_> = leaves.iter().map(|p| p.media_type()).collect();
        assert_eq!(types, ["text/plain", "text/html", "image/png", "application/pdf"], "recipient {idx}");
        assert!(leaves[0].text().contains(".Leading dot line stays intact."), "{}", leaves[0].text());
    }
}

#[test]
fn partial_failure_and_retry_avoids_double_sending_completed_messages() {
    let sink = MockSmtpSink::start(AuthExpectation::None);
    sink.set_rejection("bo@example.org", 550, "5.1.1 Mailbox unavailable");

    let doc = sample_doc();
    let options = MailOptions {
        to: "<<Email>>".into(),
        subject: "Notice for <<First Name>>".into(),
        text: "Message for <<First Name>>".into(),
        pages: false,
        pdf: false,
    };

    let mut batch = MergeDeliveryBatch::prepare(&doc, &options).unwrap();
    batch.confirm();

    let first = send_pending(&mut batch, &account_for(sink.port)).unwrap();
    assert_eq!((first.attempted, first.sent_now, first.failed_now, first.already_sent), (3, 2, 1, 0));
    assert!(batch.items()[0].status.is_sent());
    assert!(matches!(&batch.items()[1].status, DeliveryStatus::Failed { reason } if reason.contains("550")));
    assert!(batch.items()[2].status.is_sent());

    // Sink should have received #1 (Ana) and #3 (Cy), but not #2 (Bo).
    let after_first: Vec<String> = sink.received().into_iter().flat_map(|m| m.rcpt_to).collect();
    assert_eq!(after_first, ["ana@example.org", "cy@example.org"]);

    // Fix the sink so Bo is now accepted, and retry the same batch.
    sink.clear_rejections();
    let retry = send_pending(&mut batch, &account_for(sink.port)).unwrap();
    assert_eq!((retry.attempted, retry.sent_now, retry.failed_now, retry.already_sent, retry.total_sent), (1, 1, 0, 2, 3));
    assert!(batch.items().iter().all(|i| i.status.is_sent()));

    // Total messages received across both runs: Ana (1), Cy (1), Bo (1) -> zero duplicates!
    let all_rcpts: Vec<String> = sink.received().into_iter().flat_map(|m| m.rcpt_to).collect();
    assert_eq!(all_rcpts, ["ana@example.org", "cy@example.org", "bo@example.org"]);

    // Retrying again when everything is already sent is a no-op with zero network connections.
    let before_conns = sink.connections();
    let noop = send_pending(&mut batch, &account_for(sink.port)).unwrap();
    assert_eq!((noop.attempted, noop.sent_now, noop.already_sent), (0, 0, 3));
    assert_eq!(sink.connections(), before_conns);
}

#[test]
fn skips_recipients_without_valid_email_while_sending_others() {
    let sink = MockSmtpSink::start(AuthExpectation::None);
    let mut doc = sample_doc();
    doc.mail_merge.rows[1].values[2] = "".into();

    let options = MailOptions { to: "<<Email>>".into(), subject: "Hi <<First Name>>".into(), text: "Hello".into(), pages: false, pdf: false };
    let mut batch = MergeDeliveryBatch::prepare(&doc, &options).unwrap();
    assert!(batch.items()[0].status.is_pending());
    assert!(batch.items()[1].status.is_skipped());
    assert!(batch.items()[2].status.is_pending());

    batch.confirm();
    let report = send_pending(&mut batch, &account_for(sink.port)).unwrap();
    assert_eq!((report.attempted, report.sent_now, report.skipped), (2, 2, 1));
    assert_eq!(sink.received().len(), 2);
}

#[test]
fn supports_auth_plain_and_auth_login_and_reports_rejections_and_tls_errors() {
    // AUTH PLAIN success + rejection
    let plain_sink = MockSmtpSink::start(AuthExpectation::Plain { user: "mailer".into(), pass: "secret".into() });
    let doc = sample_doc();
    let options = MailOptions { to: "<<Email>>".into(), subject: "Auth test".into(), text: "Body".into(), pages: false, pdf: false };
    let mut batch = MergeDeliveryBatch::prepare(&doc, &options).unwrap();
    batch.confirm();

    let mut bad_cfg = account_for(plain_sink.port);
    bad_cfg.username = Some("mailer".into());
    bad_cfg.password = Some("wrong".into());
    let err = send_pending(&mut batch, &bad_cfg).unwrap_err();
    assert!(err.contains("535"), "{err}");
    assert!(batch.items().iter().all(|i| i.status.is_pending()), "failed auth should leave items pending");

    let mut good_cfg = bad_cfg;
    good_cfg.password = Some("secret".into());
    let report = send_pending(&mut batch, &good_cfg).unwrap();
    assert_eq!(report.sent_now, 3);
    assert_eq!(plain_sink.state.lock().unwrap().authenticated_users, ["mailer"]);

    // AUTH LOGIN success
    let login_sink = MockSmtpSink::start(AuthExpectation::Login { user: "alice".into(), pass: "pw123".into() });
    let mut login_batch = MergeDeliveryBatch::prepare(&doc, &options).unwrap();
    login_batch.confirm();
    let mut login_cfg = account_for(login_sink.port);
    login_cfg.username = Some("alice".into());
    login_cfg.password = Some("pw123".into());
    let login_report = send_pending(&mut login_batch, &login_cfg).unwrap();
    assert_eq!(login_report.sent_now, 3);
    assert_eq!(login_sink.state.lock().unwrap().authenticated_users, ["alice"]);

    // Explicit STARTTLS / Implicit TLS errors (never downgrade silently)
    let mut tls_batch = MergeDeliveryBatch::prepare(&doc, &options).unwrap();
    tls_batch.confirm();
    for sec in [SmtpSecurity::StartTls, SmtpSecurity::ImplicitTls] {
        let mut cfg = account_for(login_sink.port);
        cfg.security = sec;
        let err = send_pending(&mut tls_batch, &cfg).unwrap_err();
        assert!(err.contains("TLS"), "{err}");
    }

    // Server advertises STARTTLS before AUTH when credentials are supplied
    let starttls_sink = MockSmtpSink::start(AuthExpectation::RequireStartTls);
    let mut cfg = account_for(starttls_sink.port);
    cfg.username = Some("alice".into());
    cfg.password = Some("pw123".into());
    let err = send_pending(&mut tls_batch, &cfg).unwrap_err();
    assert!(err.contains("STARTTLS"), "{err}");
}
