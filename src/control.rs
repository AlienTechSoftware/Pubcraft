//! The control channel: a running window answers requests on a port of this computer, one JSON
//! object to a line. `--control PORT` starts it; `docs/control-protocol.md` describes it. Every
//! connection needs the key the window writes beside its data. Adapted from NoteCraft's.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use craft_ui::capture::CaptureSlot;
use pubcraft_engine::{Effect, find};
use serde_json::{Value, json};

use crate::app::App;
use crate::backstage::BackstageTab;
use crate::commands::COMMANDS;
use crate::dialogs::Dialog;
use crate::ribbon::Tab;

type Answer = Result<Value, String>;

/// A request waiting for the window.
pub struct Request {
    pub method: String,
    pub params: Value,
    reply: Sender<Answer>,
}

impl Request {
    fn respond(self, a: Answer) {
        // The other end may be gone; that is its own business.
        let _ = self.reply.send(a);
    }
}

/// The listener. Its key file goes with it.
pub struct Control {
    pub port: u16,
    #[cfg_attr(not(test), allow(dead_code))]
    pub key: String,
    pub key_file: PathBuf,
    requests: Receiver<Request>,
    /// A picture of the window on its way.
    picture: Option<(CaptureSlot, Request)>,
    /// Asked for while something was still changing.
    waiting: Option<Request>,
}

impl Drop for Control {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.key_file);
    }
}

const MAX_LINE: usize = 8 << 20;
const IDLE: Duration = Duration::from_secs(60);

/// 256 random bits. `RandomState` takes its seed from the system.
fn random_key() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let part = |i: u64| {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        format!("{:016x}", h.finish())
    };
    (0..4).map(part).collect()
}

/// Compared in the same time wherever they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)?.write_all(text.as_bytes())
}

/// Listen on `port` of this computer only; 0 takes a free one. `key_file` says where its key goes.
pub fn start(port: u16, key_file: impl Fn(u16) -> Option<PathBuf>, ctx: &egui::Context) -> Result<Control, String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("port {port} cannot be used: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let key_file = key_file(port).ok_or("this computer has no folder for the program's data")?;
    let key = random_key();
    let _ = key_file.parent().map(std::fs::create_dir_all);
    write_private(&key_file, &key).map_err(|e| format!("{} could not be written: {e}", key_file.display()))?;
    let (tx, requests) = channel();
    let (ctx, k) = (ctx.clone(), key.clone());
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let (tx, k, ctx) = (tx.clone(), k.clone(), ctx.clone());
            std::thread::spawn(move || serve(s, &k, &tx, &ctx));
        }
    });
    Ok(Control { port, key, key_file, requests, picture: None, waiting: None })
}

fn send(s: &mut TcpStream, id: &Value, a: Answer) -> bool {
    let body = match a {
        Ok(v) => json!({ "id": id, "ok": true, "result": v }),
        Err(e) => json!({ "id": id, "ok": false, "error": e }),
    };
    writeln!(s, "{body}").and_then(|()| s.flush()).is_ok()
}

fn serve(mut s: TcpStream, key: &str, tx: &Sender<Request>, ctx: &egui::Context) {
    let _ = s.set_write_timeout(Some(IDLE));
    let Ok(read) = s.try_clone() else { return };
    let mut reader = BufReader::new(read);
    let mut known = false;
    loop {
        // Only somebody with the key may keep a connection open without saying anything.
        let _ = s.set_read_timeout((!known).then_some(IDLE));
        let mut line = String::new();
        match reader.by_ref().take(MAX_LINE as u64 + 1).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(n) if n > MAX_LINE => {
                send(&mut s, &Value::Null, Err("the line is too long".into()));
                return;
            }
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            send(&mut s, &Value::Null, Err("not valid JSON".into()));
            return;
        };
        let id = req["id"].clone();
        if !known && !same(req["key"].as_str().unwrap_or_default(), key) {
            send(&mut s, &id, Err("unauthorized".into()));
            return;
        }
        known = true;
        let method = req["method"].as_str().unwrap_or_default().to_owned();
        let answer = if method == "auth" {
            Ok(json!({}))
        } else {
            let (reply, rx) = channel();
            if tx.send(Request { method, params: req["params"].clone(), reply }).is_err() {
                send(&mut s, &id, Err("the window is closing".into()));
                return;
            }
            ctx.request_repaint();
            rx.recv_timeout(IDLE).unwrap_or_else(|_| Err("the window did not answer in time".into()))
        };
        if !send(&mut s, &id, answer) {
            return;
        }
    }
}

impl App {
    /// Answer what came in since the last frame.
    pub fn answer_requests(&mut self) {
        let Some(mut c) = self.control.take() else { return };
        if let Some((slot, req)) = c.picture.take() {
            match slot.take() {
                Some(Ok(img)) => req.respond(png(&img)),
                Some(Err(e)) => req.respond(Err(format!("the window could not be captured: {e}"))),
                None => c.picture = Some((slot, req)),
            }
        }
        // A change in the middle of somebody's drag would become part of it.
        if !self.ctx.input(|i| i.pointer.any_down()) {
            while c.picture.is_none()
                && let Some(req) = c.waiting.take().or_else(|| c.requests.try_recv().ok())
            {
                if req.method == "ui.screenshot" {
                    // The small page pictures follow a change a moment later.
                    let now = self.ctx.input(|i| i.time);
                    if !self.view.settled(self.s.revision, now) {
                        c.waiting = Some(req);
                        break;
                    }
                    let (slot, data) = CaptureSlot::new(&self.ctx, egui::ViewportId::ROOT, 64 << 20);
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(data));
                    c.picture = Some((slot, req));
                } else {
                    let a = self.answer(&req.method, &req.params);
                    req.respond(a);
                }
            }
        }
        if c.picture.is_some() || c.waiting.is_some() {
            self.ctx.request_repaint();
        }
        self.control = Some(c);
    }

    pub fn answer(&mut self, method: &str, params: &Value) -> Answer {
        let word = |n: &str| params[n].as_str().ok_or_else(|| format!("{n} is missing"));
        match method {
            "engine.execute" => self.execute(params),
            "ui.inspect" => Ok(self.inspect()),
            "ui.run" => {
                let id = word("command")?;
                if !COMMANDS.iter().any(|c| c.0 == id) {
                    return Err(format!("the window has no command {id}; ui.inspect lists them"));
                }
                self.no_dialog()?;
                if !self.state_of(id).0 {
                    return Err(format!("{id} cannot be used now"));
                }
                self.run(id);
                Ok(self.inspect())
            }
            "ui.tab" => {
                let want = word("name")?.replace(' ', "");
                let is = |label: &str| label.replace(' ', "").eq_ignore_ascii_case(&want);
                if let Some(t) = Tab::shown_for(self).into_iter().find(|t| is(t.label())) {
                    (self.tab, self.backstage) = (t, None);
                } else if let Some(t) = BackstageTab::ALL.into_iter().find(|t| is(t.label())) {
                    self.backstage = Some(t);
                } else {
                    return Err(format!("there is no tab {want} now"));
                }
                Ok(self.inspect())
            }
            "ui.close_dialog" => {
                let d = self.dialogs.pop().ok_or("no dialog is open")?;
                Ok(json!({ "closed": d.title() }))
            }
            _ => pubcraft_mcp::engine(&mut self.s, method, params).unwrap_or_else(|| Err(format!("there is no method {method}"))),
        }
    }

    /// A dialog holds a copy of what it changes, and would undo what is done behind its back.
    fn no_dialog(&self) -> Result<(), String> {
        match self.dialogs.iter().find(|d| !d.lets_keys_through()) {
            Some(d) => Err(format!("the dialog \u{201c}{}\u{201d} is open; ui.close_dialog closes it", d.title())),
            None => Ok(()),
        }
    }

    fn execute(&mut self, params: &Value) -> Answer {
        let effect = params["command"].as_str().and_then(find).map(|c| c.effect);
        if effect.is_some_and(|e| e != Effect::Reads) {
            self.no_dialog()?;
            self.s.stop_editing();
        }
        if params["command"] == "publication.save"
            && let Some(p) = params["params"]["path"].as_str().map(str::to_owned).or_else(|| self.s.doc.file_path.clone())
        {
            self.keep_version(Path::new(&p));
        }
        let a = pubcraft_mcp::engine(&mut self.s, "engine.execute", params).unwrap_or_else(|| Err("there is no such method".into()))?;
        if effect == Some(Effect::Replaces) {
            self.backstage = None;
            self.view.reset();
            self.tool = crate::canvas::Tool::Select;
        }
        if matches!(params["command"].as_str(), Some("publication.open" | "publication.save"))
            && let Some(p) = self.s.doc.file_path.clone()
        {
            self.remember(Path::new(&p));
        }
        Ok(a)
    }

    fn inspect(&self) -> Value {
        let commands: Vec<Value> = COMMANDS
            .iter()
            .map(|c| {
                let (enabled, on) = self.state_of(c.0);
                json!({ "id": c.0, "title": c.1, "enabled": enabled, "on": on })
            })
            .collect();
        json!({
            "file": self.s.doc.file_path,
            "unsaved": self.s.doc.dirty,
            "page": self.s.doc.active_page + 1,
            "pages": self.s.doc.pages.len(),
            "master_page": self.s.doc.editing_master,
            "selected": self.s.selection,
            "typing": self.s.edit.is_some(),
            "zoom_percent": self.view.percent().round(),
            "tab": self.backstage.map_or(self.tab.label(), BackstageTab::label),
            "tabs": Tab::shown_for(self).into_iter().map(Tab::label).collect::<Vec<_>>(),
            "dialogs": self.dialogs.iter().map(Dialog::title).collect::<Vec<_>>(),
            "message": self.toast(),
            "commands": commands,
        })
    }
}

fn png(img: &egui::ColorImage) -> Answer {
    use base64::Engine as _;
    let bytes: Vec<u8> = img.pixels.iter().flat_map(egui::Color32::to_array).collect();
    let buf = image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, bytes).ok_or("the picture is empty")?;
    let mut out = std::io::Cursor::new(Vec::new());
    buf.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(json!({ "width": buf.width(), "height": buf.height(), "png": base64::engine::general_purpose::STANDARD.encode(out.into_inner()) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A listener whose requests are answered with their own method, and refused when that is `fail`.
    fn echo(name: &str) -> (u16, String, PathBuf) {
        let dir = std::env::temp_dir().join(format!("pubcraft-control-{}-{name}", std::process::id()));
        let mut c = start(0, |p| Some(dir.join(format!("key-{p}"))), &egui::Context::default()).unwrap();
        let out = (c.port, c.key.clone(), c.key_file.clone());
        let requests = std::mem::replace(&mut c.requests, channel().1);
        std::thread::spawn(move || {
            let _keep = c;
            while let Ok(r) = requests.recv() {
                let a = if r.method == "fail" { Err("boom".to_owned()) } else { Ok(json!([r.method, r.params])) };
                r.respond(a);
            }
        });
        out
    }

    fn talk(port: u16, lines: &[String]) -> Vec<Value> {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut out = Vec::new();
        for l in lines {
            let mut reply = String::new();
            if writeln!(s, "{l}").is_err() || r.read_line(&mut reply).unwrap_or(0) == 0 {
                break;
            }
            out.push(serde_json::from_str(&reply).unwrap());
        }
        out
    }

    #[test]
    fn a_connection_needs_the_key_once() {
        let (port, key, file) = echo("key");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), key);
        assert!(key.len() == 64 && key != random_key());
        let first = format!(r#"{{"id":1,"key":"{key}","method":"a","params":{{"x":1}}}}"#);
        let r = talk(port, &[first, r#"{"id":2,"method":"fail"}"#.into()]);
        assert_eq!((&r[0]["ok"], &r[0]["id"], &r[0]["result"]), (&json!(true), &json!(1), &json!(["a", {"x": 1}])));
        assert_eq!((&r[1]["ok"], &r[1]["error"]), (&json!(false), &json!("boom")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "nobody else may read the key");
        }
    }

    #[test]
    fn strangers_and_junk_are_shown_out() {
        let (port, _, _) = echo("strangers");
        for (line, why) in [
            (r#"{"id":1,"key":"nope","method":"x"}"#, "unauthorized"),
            (r#"{"id":1,"method":"x"}"#, "unauthorized"),
            ("GET / HTTP/1.1", "not valid JSON"),
        ] {
            let r = talk(port, &[line.into(), r#"{"id":2,"method":"x"}"#.into()]);
            assert_eq!((r.len(), &r[0]["error"]), (1, &json!(why)), "{line}");
        }
    }

    #[test]
    fn the_key_goes_when_the_window_does() {
        let dir = std::env::temp_dir().join(format!("pubcraft-control-{}-gone", std::process::id()));
        let file = |p: u16| Some(dir.join(format!("key-{p}")));
        let c = start(0, file, &egui::Context::default()).unwrap();
        assert!(start(c.port, file, &egui::Context::default()).is_err(), "a port in use is refused");
        let key = c.key_file.clone();
        assert!(key.is_file());
        drop(c);
        assert!(!key.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
