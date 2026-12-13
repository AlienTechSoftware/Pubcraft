//! Conversations with the server as a client has them.

use pubcraft_core::model::{Publication, TemplateKind};
use pubcraft_core::session::Session;
use pubcraft_mcp::{Backend, Headless, PROTOCOL_VERSION, Remote, handle_line, serve};
use serde_json::{Value, json};

fn backend() -> Headless {
    Headless(Session::new(Publication::from_template(TemplateKind::BlankLetter)))
}

fn ask(b: &mut dyn Backend, req: &Value) -> Value {
    serde_json::from_str(&handle_line(b, &req.to_string()).expect("a reply")).expect("JSON")
}

fn tool(b: &mut dyn Backend, name: &str, args: &Value) -> Value {
    ask(b, &json!({ "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }))["result"].clone()
}

#[test]
fn it_starts_the_way_the_protocol_says() {
    let mut b = backend();
    let start = |b: &mut Headless, v: &str| ask(b, &json!({ "id": 1, "method": "initialize", "params": { "protocolVersion": v } }))["result"].clone();
    let r = start(&mut b, PROTOCOL_VERSION);
    assert_eq!((r["protocolVersion"].as_str(), r["serverInfo"]["name"].as_str()), (Some(PROTOCOL_VERSION), Some("pubcraft")));
    assert!(r["instructions"].as_str().unwrap().contains("No window is running"));
    // An older client is answered in its own revision, an unknown one in ours.
    assert_eq!(start(&mut b, "2024-11-05")["protocolVersion"], "2024-11-05");
    assert_eq!(start(&mut b, "3000-01-01")["protocolVersion"], PROTOCOL_VERSION);
}

#[test]
fn notifications_are_not_answered_and_junk_is() {
    let mut b = backend();
    assert!(handle_line(&mut b, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    assert!(handle_line(&mut b, "  ").is_none());
    let code = |b: &mut Headless, line: &str| serde_json::from_str::<Value>(&handle_line(b, line).unwrap()).unwrap()["error"]["code"].clone();
    assert_eq!(code(&mut b, "{not json"), -32700);
    assert_eq!(code(&mut b, r#"{"id":1}"#), -32600);
    assert_eq!(code(&mut b, r#"{"id":1,"method":"nope"}"#), -32601);
    assert_eq!(code(&mut b, r#"{"id":1,"method":"tools/call","params":{"name":"erase_disk"}}"#), -32602);
    assert_eq!(code(&mut b, r#"{"id":1,"method":"resources/read","params":{"uri":"pubcraft://x"}}"#), -32002);
}

#[test]
fn a_card_is_made_looked_at_and_saved_through_the_tools() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = backend();
    assert_eq!(tool(&mut b, "new_publication", &json!({ "template": "business-card" }))["isError"], false);
    let params = json!({ "text": "Ada King", "x": 20, "y": "0.5in", "size": 18, "color": "primary" });
    let made = tool(&mut b, "execute", &json!({ "command": "insert.text_box", "params": params }));
    assert_eq!(made["isError"], false, "{made}");
    let outline = tool(&mut b, "outline", &json!({}));
    assert!(outline["content"][0]["text"].as_str().unwrap().contains("Ada King"));
    let page = tool(&mut b, "view_page", &json!({ "page": 1 }));
    assert_eq!((page["content"][0]["type"].as_str(), page["content"][0]["mimeType"].as_str()), (Some("image"), Some("image/png")));
    let path = dir.path().join("card.pubx");
    assert_eq!(tool(&mut b, "save", &json!({ "path": path }))["isError"], false);
    assert!(path.is_file());
}

#[test]
fn a_tool_that_fails_says_why() {
    let mut b = backend();
    let r = tool(&mut b, "view_page", &json!({ "page": 9 }));
    assert_eq!(r["isError"], true);
    assert!(r["content"][0]["text"].as_str().unwrap().contains("there is no page 9"));
    assert!(b.call("ui.inspect", &Value::Null).unwrap_err().contains("--control"));
    assert!(tool(&mut b, "list_commands", &json!({ "group": "table" }))["content"][0]["text"].as_str().unwrap().contains("table.set"));
    assert_eq!(tool(&mut b, "list_commands", &json!({ "group": "chairs" }))["isError"], true);
}

#[test]
fn a_conversation_goes_through_a_pipe() {
    let input = "{\"id\":1,\"method\":\"ping\"}\n\n{\"method\":\"notifications/initialized\"}\n{\"id\":2,\"method\":\"tools/list\"}\n";
    let mut out = Vec::new();
    serve(&mut backend(), input.as_bytes(), &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 2);
    let tools = lines[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"));
    assert!(tools.iter().any(|t| t["name"] == "execute") && tools.iter().all(|t| t["name"] != "inspect"));
}

#[test]
fn a_port_with_no_window_is_reported() {
    // Bound and let go again, so nothing listens there.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert!(Remote::connect_with(port, "key").err().unwrap().contains("could not be reached"));
}
