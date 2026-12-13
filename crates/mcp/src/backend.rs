//! Where the tools land: a publication opened here, or a running window.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

use pubcraft_core::session::Session;
use pubcraft_engine::{Args, commands_json, run};
use serde_json::{Value, json};

/// What a tool call reaches. The methods are the control channel's, so a tool works the same
/// whether a window is running or not.
pub trait Backend {
    /// Runs one method, such as `engine.execute` or `ui.inspect`.
    fn call(&mut self, method: &str, params: &Value) -> Result<Value, String>;

    /// A window is on the other end, so the `ui.*` methods work.
    fn has_window(&self) -> bool;

    /// For the model: what these tools change.
    fn describe(&self) -> String;
}

/// Answer an `engine.*` method; `None` when `method` is another kind.
pub fn engine(s: &mut Session, method: &str, params: &Value) -> Option<Result<Value, String>> {
    Some(match method {
        "engine.commands" => Ok(commands_json()),
        "engine.execute" => params
            .get("command")
            .and_then(Value::as_str)
            .ok_or_else(|| "command is missing".to_owned())
            .and_then(|id| run(s, id, &Args::from_json(params.get("params").unwrap_or(&Value::Null))?)),
        _ => return None,
    })
}

/// A publication held by the server itself.
pub struct Headless(pub Session);

impl Backend for Headless {
    fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        engine(&mut self.0, method, params).unwrap_or_else(|| {
            let needs = "that needs a running window: start one with `pubcraft --control 0` and connect with `pubcraft-cli mcp --connect PORT`";
            Err(if method.starts_with("ui.") { needs.to_owned() } else { format!("there is no method {method}") })
        })
    }

    fn has_window(&self) -> bool {
        false
    }

    fn describe(&self) -> String {
        "a publication held by this server. No window is running, and nothing is kept until `save`".to_owned()
    }
}

/// Where the window listening on `port` keeps its key.
pub fn key_file(port: u16) -> Option<PathBuf> {
    craft_settings::paths::data_dir("pubcraft").map(|d| d.join(format!("control-key.local-{port}")))
}

/// A running window, over its control channel.
pub struct Remote {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
    port: u16,
    next_id: u64,
    key: Option<String>,
}

impl Remote {
    /// Connect with the key the window wrote beside its data, or the one in `PUBCRAFT_CONTROL_KEY`.
    pub fn connect(port: u16) -> Result<Self, String> {
        let key = match std::env::var("PUBCRAFT_CONTROL_KEY") {
            Ok(k) if !k.trim().is_empty() => k,
            _ => {
                let file = key_file(port).ok_or("this computer has no folder for the program's data")?;
                std::fs::read_to_string(&file).map_err(|e| format!("no key for port {port} ({e}). Is Pubcraft running with --control {port}?"))?
            }
        };
        Self::connect_with(port, key.trim())
    }

    pub fn connect_with(port: u16, key: &str) -> Result<Self, String> {
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("127.0.0.1:{port} could not be reached: {e}"))?;
        stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
        let reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut out = Self { stream, reader, port, next_id: 1, key: Some(key.to_owned()) };
        out.call("auth", &Value::Null)?;
        Ok(out)
    }
}

impl Backend for Remote {
    fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let mut req = json!({ "id": self.next_id, "method": method, "params": params });
        self.next_id += 1;
        // A connection needs the key once.
        if let Some(key) = self.key.take() {
            req["key"] = key.into();
        }
        writeln!(self.stream, "{req}").and_then(|()| self.stream.flush()).map_err(|e| format!("the window could not be asked: {e}"))?;
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => return Err("the window closed the connection".to_owned()),
            Ok(_) => {}
            Err(e) => return Err(format!("the window did not answer: {e}")),
        }
        let reply: Value = serde_json::from_str(&line).map_err(|e| format!("the window sent something that is not JSON: {e}"))?;
        if reply["ok"] == true { Ok(reply["result"].clone()) } else { Err(reply["error"].as_str().unwrap_or("the window refused").to_owned()) }
    }

    fn has_window(&self) -> bool {
        true
    }

    fn describe(&self) -> String {
        format!("the publication open in the Pubcraft window on 127.0.0.1:{}, which the person is looking at. They can undo each change", self.port)
    }
}
