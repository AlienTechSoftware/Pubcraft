//! JSON-RPC 2.0, one message to a line: the life of a session, tools and resources.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::backend::Backend;
use crate::tools;

/// The revision of the protocol spoken here, and the older ones it is answered in.
pub const PROTOCOL_VERSION: &str = "2025-06-18";
const SUPPORTED: &[&str] = &[PROTOCOL_VERSION, "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const RESOURCE_NOT_FOUND: i64 = -32002;

/// What the model is told once, at the start.
const INSTRUCTIONS: &str = "\
Pubcraft makes publications: flyers, cards, brochures, newsletters. A publication has pages, and a page \
has objects (text boxes, shapes, pictures, tables, WordArt), each with an id and a place measured in points \
(72 to an inch) from the top left corner of the page.

Every action is a command: `list_commands` shows them with their parameters and `execute` runs one. Start with \
`outline`. Work in the order a designer would: page size, colour and font scheme, then the objects. After placing \
things, look at the page with `view_page` and run `check`, which finds text that does not fit and objects off the page.";

/// Read a request per line and write a reply per line until the input ends.
pub fn serve(backend: &mut dyn Backend, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.lines() {
        if let Some(reply) = handle_line(backend, &line?) {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// The reply to one line. A blank line and a notification get none.
pub fn handle_line(backend: &mut dyn Backend, line: &str) -> Option<String> {
    if line.trim().is_empty() {
        return None;
    }
    let reply = match serde_json::from_str::<Value>(line) {
        Ok(req) => handle(backend, &req)?,
        Err(e) => failure(&Value::Null, PARSE_ERROR, &format!("not valid JSON: {e}")),
    };
    Some(reply.to_string())
}

fn handle(backend: &mut dyn Backend, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let Some(method) = req.get("method").and_then(Value::as_str) else {
        return Some(failure(&id.unwrap_or(Value::Null), INVALID_REQUEST, "a request needs a method"));
    };
    // A notification has no id and is never answered, not even when its method is unknown.
    let id = id?;
    let params = req.get("params").cloned().unwrap_or(json!({}));
    Some(match answer(backend, method, &params) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => failure(&id, code, &message),
    })
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn answer(backend: &mut dyn Backend, method: &str, params: &Value) -> Result<Value, (i64, String)> {
    let word = |name: &str| params.get(name).and_then(Value::as_str).ok_or((INVALID_PARAMS, format!("{name} is missing")));
    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            Ok(json!({
                "protocolVersion": if SUPPORTED.contains(&asked) { asked } else { PROTOCOL_VERSION },
                "capabilities": { "tools": { "listChanged": false }, "resources": { "listChanged": false } },
                "serverInfo": { "name": "pubcraft", "version": env!("CARGO_PKG_VERSION") },
                "instructions": format!("{INSTRUCTIONS}\n\nThese tools work on {}.", backend.describe()),
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::definitions(backend.has_window()) })),
        "tools/call" => {
            let name = word("name")?;
            if !tools::exists(name) {
                return Err((INVALID_PARAMS, format!("there is no tool called {name}")));
            }
            // A tool that fails says so in its result, for the model to read and try something else.
            Ok(match tools::call(backend, name, params.get("arguments").unwrap_or(&Value::Null)) {
                Ok(content) => json!({ "content": [content], "isError": false }),
                Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
            })
        }
        "resources/list" => Ok(json!({ "resources": tools::resources() })),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "resources/read" => {
            let uri = word("uri")?;
            let text = tools::read_resource(backend, uri).map_err(|e| (RESOURCE_NOT_FOUND, e))?;
            Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }] }))
        }
        other => Err((METHOD_NOT_FOUND, format!("there is no method {other}"))),
    }
}
