//! Minimal pure-Rust SMTP client over `std::net::TcpStream`.
//!
//! Supports plain TCP connections, `EHLO` (with `HELO` fallback), `AUTH PLAIN` and `AUTH LOGIN`,
//! `MAIL FROM`, `RCPT TO`, `DATA` with RFC 5321 dot-stuffing, `RSET`, and `QUIT`.
//! TLS (`STARTTLS` and implicit TLS) is explicitly rejected rather than silently downgraded.

use std::fmt;
use std::io::{BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use craft_mime::Mailbox;
use craft_mime::base64::STANDARD;

/// Maximum length in bytes of a single SMTP server reply line.
const MAX_REPLY_LINE: usize = 8192;
/// Maximum number of lines in a single multi-line SMTP server reply.
const MAX_REPLY_LINES: usize = 128;

/// Transport security requested for an SMTP connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SmtpSecurity {
    /// Unencrypted TCP (for local relays, mail sinks, or trusted internal hops).
    #[default]
    Plain,
    /// Explicit `STARTTLS` upgrade after `EHLO`.
    StartTls,
    /// Implicit TLS wrapper from the start of the connection (typically port 465).
    ImplicitTls,
}

/// Configuration for the configured outbound SMTP mail account.
#[derive(Clone, PartialEq, Eq)]
pub struct MailAccountConfig {
    pub host: String,
    pub port: u16,
    pub sender_name: String,
    pub sender_email: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub security: SmtpSecurity,
    pub timeout: Duration,
}

impl Default for MailAccountConfig {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 587,
            sender_name: String::new(),
            sender_email: String::new(),
            username: None,
            password: None,
            security: SmtpSecurity::Plain,
            timeout: Duration::from_secs(15),
        }
    }
}

impl fmt::Debug for MailAccountConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MailAccountConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("sender_name", &self.sender_name)
            .field("sender_email", &self.sender_email)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("security", &self.security)
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl MailAccountConfig {
    /// Parse and validate the configured sender mailbox (`From` and `MAIL FROM`).
    pub fn sender_mailbox(&self) -> Result<Mailbox, String> {
        let email = self.sender_email.trim();
        validate_smtp_address(email).map_err(|e| format!("Sender e-mail is invalid: {e}"))?;
        let name = clean_header_text(&self.sender_name);
        Ok(Mailbox { name, email: email.to_owned() })
    }

    /// Validate account settings before opening a connection.
    pub fn validate(&self) -> Result<(), String> {
        match self.security {
            SmtpSecurity::Plain => {}
            SmtpSecurity::StartTls => {
                return Err(
                    "STARTTLS was requested, but TLS encryption is not supported by the built-in SMTP transport. Use a local TLS relay or export .eml files."
                        .to_owned(),
                );
            }
            SmtpSecurity::ImplicitTls => {
                return Err(
                    "Implicit TLS (SMTPS) was requested, but TLS encryption is not supported by the built-in SMTP transport. Use a local TLS relay or export .eml files."
                        .to_owned(),
                );
            }
        }
        let host = self.host.trim();
        if host.is_empty() {
            return Err("SMTP server host is required.".to_owned());
        }
        if host.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err("SMTP server host must not contain spaces or control characters.".to_owned());
        }
        if self.port == 0 {
            return Err("SMTP port must be between 1 and 65535.".to_owned());
        }
        self.sender_mailbox()?;
        if let Some(user) = &self.username
            && user.chars().any(|c| matches!(c, '\r' | '\n' | '\0'))
        {
            return Err("SMTP username contains invalid control characters.".to_owned());
        }
        if let Some(pass) = &self.password
            && pass.chars().any(|c| matches!(c, '\r' | '\n' | '\0'))
        {
            return Err("SMTP password contains invalid control characters.".to_owned());
        }
        Ok(())
    }

    fn ehlo_domain(&self) -> String {
        let raw = self.sender_email.trim().rsplit_once('@').map(|(_, d)| d).unwrap_or("localhost");
        let safe: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).collect();
        if safe.is_empty() { "localhost".to_owned() } else { safe }
    }
}

/// Validate a bare SMTP envelope email address (`local@domain`).
pub(crate) fn validate_smtp_address(addr: &str) -> Result<(), String> {
    if addr.is_empty() {
        return Err("address is empty".to_owned());
    }
    if addr.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '"' | ',' | ';')) {
        return Err("address contains disallowed characters".to_owned());
    }
    if !addr.is_ascii() {
        return Err("address must be plain ASCII for SMTP envelope".to_owned());
    }
    let Some((local, domain)) = addr.split_once('@') else {
        return Err("address must contain '@'".to_owned());
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return Err("address must have both local and domain parts".to_owned());
    }
    Ok(())
}

fn clean_header_text(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\r' | '\n' | '\0')).collect::<String>().trim().to_owned()
}

/// Error from attempting one message transaction on an existing SMTP session.
pub(crate) enum SmtpSendError {
    /// Server rejected an envelope or data command cleanly; `RSET` may keep the session usable.
    Rejected(String),
    /// Socket/I-O failure or unexpected EOF; the session cannot be reused.
    Transport(String),
}

#[derive(Debug)]
struct SmtpReply {
    code: u16,
    lines: Vec<String>,
}

impl SmtpReply {
    fn summary(&self) -> String {
        if self.lines.is_empty() { format!("{}", self.code) } else { format!("{} {}", self.code, self.lines.join(" / ")) }
    }
}

/// Advertised SMTP server capabilities parsed from `EHLO`.
#[derive(Default)]
struct Capabilities {
    auth_plain: bool,
    auth_login: bool,
    starttls: bool,
}

impl Capabilities {
    fn from_ehlo(lines: &[String]) -> Self {
        let mut caps = Self::default();
        for line in lines.iter().skip(1) {
            let upper = line.trim().to_ascii_uppercase();
            let mut parts = upper.split_whitespace();
            match parts.next() {
                Some("STARTTLS") => caps.starttls = true,
                Some("AUTH") => {
                    for mech in parts {
                        match mech {
                            "PLAIN" => caps.auth_plain = true,
                            "LOGIN" => caps.auth_login = true,
                            _ => {}
                        }
                    }
                }
                _ => {
                    if let Some(rest) = upper.strip_prefix("AUTH=") {
                        for mech in rest.split_whitespace() {
                            match mech {
                                "PLAIN" => caps.auth_plain = true,
                                "LOGIN" => caps.auth_login = true,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        caps
    }
}

/// An open, authenticated SMTP session over TCP.
pub(crate) struct SmtpSession {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl SmtpSession {
    /// Connect to the configured SMTP server, greet with `EHLO`, and authenticate if credentials were given.
    pub(crate) fn connect(config: &MailAccountConfig) -> Result<Self, String> {
        config.validate()?;
        let host = config.host.trim();
        let addrs: Vec<_> = (host, config.port).to_socket_addrs().map_err(|e| format!("Could not resolve {host}:{}: {e}", config.port))?.collect();
        if addrs.is_empty() {
            return Err(format!("No network addresses found for {host}:{}.", config.port));
        }

        let mut last_err = None;
        let mut connected = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, config.timeout) {
                Ok(stream) => {
                    connected = Some(stream);
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }
        let writer = connected.ok_or_else(|| match last_err {
            Some(e) => format!("Could not connect to {host}:{}: {e}", config.port),
            None => format!("Could not connect to {host}:{}.", config.port),
        })?;
        writer.set_read_timeout(Some(config.timeout)).map_err(|e| format!("Failed to set read timeout: {e}"))?;
        writer.set_write_timeout(Some(config.timeout)).map_err(|e| format!("Failed to set write timeout: {e}"))?;
        let reader_stream = writer.try_clone().map_err(|e| format!("Failed to clone SMTP socket: {e}"))?;
        let mut session = Self { reader: BufReader::new(reader_stream), writer };

        let greeting = session.read_reply().map_err(|e| format!("Failed reading SMTP greeting: {e}"))?;
        if greeting.code != 220 {
            session.quit();
            return Err(format!("SMTP server rejected connection: {}", greeting.summary()));
        }

        let domain = config.ehlo_domain();
        let caps = match session.command(&format!("EHLO {domain}")) {
            Ok(reply) if reply.code == 250 => Capabilities::from_ehlo(&reply.lines),
            Ok(reply) if matches!(reply.code, 500 | 502) => {
                let helo = session.command(&format!("HELO {domain}")).map_err(|e| format!("SMTP HELO failed: {e}"))?;
                if helo.code != 250 {
                    session.quit();
                    return Err(format!("SMTP HELO rejected: {}", helo.summary()));
                }
                Capabilities::default()
            }
            Ok(reply) => {
                session.quit();
                return Err(format!("SMTP EHLO rejected: {}", reply.summary()));
            }
            Err(e) => return Err(format!("SMTP EHLO failed: {e}")),
        };

        let user = config.username.as_deref().unwrap_or("");
        let pass = config.password.as_deref().unwrap_or("");
        if (!user.is_empty() || !pass.is_empty())
            && let Err(e) = session.authenticate(&caps, user, pass)
        {
            session.quit();
            return Err(e);
        }

        Ok(session)
    }

    fn authenticate(&mut self, caps: &Capabilities, user: &str, pass: &str) -> Result<(), String> {
        if caps.auth_plain {
            let mut raw = Vec::with_capacity(user.len() + pass.len() + 2);
            raw.push(0);
            raw.extend_from_slice(user.as_bytes());
            raw.push(0);
            raw.extend_from_slice(pass.as_bytes());
            let encoded = STANDARD.encode(&raw);
            let reply = self.command(&format!("AUTH PLAIN {encoded}")).map_err(|e| format!("SMTP AUTH PLAIN failed: {e}"))?;
            let reply = if reply.code == 334 { self.command(&encoded).map_err(|e| format!("SMTP AUTH PLAIN response failed: {e}"))? } else { reply };
            if reply.code == 235 {
                return Ok(());
            }
            return Err(format!("SMTP authentication failed: {}", reply.summary()));
        }

        if caps.auth_login {
            let start = self.command("AUTH LOGIN").map_err(|e| format!("SMTP AUTH LOGIN failed: {e}"))?;
            if start.code != 334 {
                return Err(format!("SMTP AUTH LOGIN rejected: {}", start.summary()));
            }
            let u = STANDARD.encode(user.as_bytes());
            let ask_pass = self.command(&u).map_err(|e| format!("SMTP AUTH LOGIN username failed: {e}"))?;
            if ask_pass.code != 334 {
                return Err(format!("SMTP AUTH LOGIN rejected username: {}", ask_pass.summary()));
            }
            let p = STANDARD.encode(pass.as_bytes());
            let done = self.command(&p).map_err(|e| format!("SMTP AUTH LOGIN password failed: {e}"))?;
            if done.code == 235 {
                return Ok(());
            }
            return Err(format!("SMTP authentication failed: {}", done.summary()));
        }

        if caps.starttls {
            Err("SMTP server requires STARTTLS before offering AUTH PLAIN or AUTH LOGIN.".to_owned())
        } else {
            Err("SMTP server does not advertise AUTH PLAIN or AUTH LOGIN.".to_owned())
        }
    }

    /// Send one RFC 5322 message over the active SMTP session.
    pub(crate) fn send_message(&mut self, from_addr: &str, recipients: &[String], rfc5322_bytes: &[u8]) -> Result<String, SmtpSendError> {
        validate_smtp_address(from_addr).map_err(|e| SmtpSendError::Rejected(format!("Invalid sender address: {e}")))?;
        if recipients.is_empty() {
            return Err(SmtpSendError::Rejected("No recipient addresses to send to.".to_owned()));
        }
        for rcpt in recipients {
            validate_smtp_address(rcpt).map_err(|e| SmtpSendError::Rejected(format!("Invalid recipient address '{rcpt}': {e}")))?;
        }

        let mail_reply = self.command(&format!("MAIL FROM:<{from_addr}>")).map_err(SmtpSendError::Transport)?;
        if mail_reply.code != 250 {
            return Err(SmtpSendError::Rejected(format!("MAIL FROM rejected: {}", mail_reply.summary())));
        }

        for rcpt in recipients {
            let rcpt_reply = self.command(&format!("RCPT TO:<{rcpt}>")).map_err(SmtpSendError::Transport)?;
            if !matches!(rcpt_reply.code, 250 | 251) {
                return Err(SmtpSendError::Rejected(format!("RCPT TO <{rcpt}> rejected: {}", rcpt_reply.summary())));
            }
        }

        let data_reply = self.command("DATA").map_err(SmtpSendError::Transport)?;
        if data_reply.code != 354 {
            return Err(SmtpSendError::Rejected(format!("DATA rejected: {}", data_reply.summary())));
        }

        self.write_dot_stuffed(rfc5322_bytes).map_err(SmtpSendError::Transport)?;
        let done_reply = self.read_reply().map_err(SmtpSendError::Transport)?;
        if done_reply.code != 250 {
            return Err(SmtpSendError::Rejected(format!("Message rejected after DATA: {}", done_reply.summary())));
        }
        Ok(done_reply.summary())
    }

    /// Reset the current SMTP mail transaction so the connection can send the next message.
    pub(crate) fn rset(&mut self) -> bool {
        matches!(self.command("RSET"), Ok(reply) if reply.code == 250)
    }

    /// Close the SMTP session politely.
    pub(crate) fn quit(&mut self) {
        let _ = self.write_line("QUIT");
        let _ = self.read_reply();
    }

    fn command(&mut self, line: &str) -> Result<SmtpReply, String> {
        self.write_line(line)?;
        self.read_reply()
    }

    fn write_line(&mut self, line: &str) -> Result<(), String> {
        self.writer.write_all(line.as_bytes()).map_err(|e| format!("SMTP write error: {e}"))?;
        self.writer.write_all(b"\r\n").map_err(|e| format!("SMTP write error: {e}"))?;
        self.writer.flush().map_err(|e| format!("SMTP flush error: {e}"))?;
        Ok(())
    }

    /// Stream RFC 5322 bytes with CRLF normalization and RFC 5321 §4.5.2 dot-stuffing, ending with `<CRLF>.<CRLF>`.
    fn write_dot_stuffed(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut out = Vec::with_capacity(bytes.len() + 64);
        let mut at_line_start = true;
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\r' => {
                    if bytes.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                    out.extend_from_slice(b"\r\n");
                    at_line_start = true;
                }
                b'\n' => {
                    out.extend_from_slice(b"\r\n");
                    at_line_start = true;
                }
                b'.' if at_line_start => {
                    out.extend_from_slice(b"..");
                    at_line_start = false;
                }
                b => {
                    out.push(b);
                    at_line_start = false;
                }
            }
            i += 1;
        }
        if !at_line_start {
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(b".\r\n");
        self.writer.write_all(&out).map_err(|e| format!("SMTP DATA write error: {e}"))?;
        self.writer.flush().map_err(|e| format!("SMTP DATA flush error: {e}"))?;
        Ok(())
    }

    fn read_reply(&mut self) -> Result<SmtpReply, String> {
        let mut expected_code: Option<u16> = None;
        let mut lines = Vec::new();
        for _ in 0..MAX_REPLY_LINES {
            let mut raw = Vec::new();
            let mut buf = [0u8; 1];
            loop {
                let n = self.reader.read(&mut buf).map_err(|e| format!("SMTP read error: {e}"))?;
                if n == 0 {
                    if raw.is_empty() {
                        return Err("SMTP server closed the connection unexpectedly".to_owned());
                    }
                    break;
                }
                if buf[0] == b'\n' {
                    break;
                }
                if buf[0] != b'\r' {
                    if raw.len() >= MAX_REPLY_LINE {
                        return Err("SMTP server reply line exceeded maximum length".to_owned());
                    }
                    raw.push(buf[0]);
                }
            }
            let line = String::from_utf8_lossy(&raw).into_owned();
            let bytes = line.as_bytes();
            if bytes.len() < 3 || !bytes[0..3].iter().all(u8::is_ascii_digit) {
                return Err(format!("Malformed SMTP reply line: {line}"));
            }
            let code: u16 = line[0..3].parse().map_err(|_| format!("Malformed SMTP reply code: {line}"))?;
            if let Some(first) = expected_code
                && first != code
            {
                return Err(format!("Mismatched multi-line SMTP reply code {code} (expected {first})"));
            }
            expected_code = Some(code);
            let sep = bytes.get(3).copied();
            let text = if bytes.len() > 4 { line[4..].to_owned() } else { String::new() };
            lines.push(text);
            match sep {
                Some(b'-') => continue,
                Some(b' ') | None => return Ok(SmtpReply { code, lines }),
                Some(other) => return Err(format!("Malformed SMTP reply separator '{}': {line}", char::from(other))),
            }
        }
        Err("SMTP server multi-line reply exceeded line limit".to_owned())
    }
}
