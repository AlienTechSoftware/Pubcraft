//! Example out-of-process-style add-in: "Brand Stamp & Preflight".
//!
//! Speaks Pubcraft's JSON command boundary (`{"command": "...", "params": {...}}`) to inspect a
//! publication, apply a brand color scheme, business metadata, and master-page header/footer
//! stamps, run the built-in Design Checker alongside custom preflight assertions, and emit a JSON
//! report to standard output.
//!
//! Run:
//!   cargo run -p pubcraft-engine --example brand_stamp_addin
//!   cargo run -p pubcraft-engine --example brand_stamp_addin -- input.pubx output.pubx

use std::process::ExitCode;

use pubcraft_core::model::{Publication, TemplateKind};
use pubcraft_core::session::Session;
use pubcraft_engine::{Args, Effect, find, run};
use serde_json::{Value, json};

/// Dispatches JSON command envelopes through `pubcraft_engine::run` and tracks undoable steps.
struct JsonAddinClient<'a> {
    session: &'a mut Session,
    executed: Vec<String>,
    undo_steps: usize,
}

impl<'a> JsonAddinClient<'a> {
    fn new(session: &'a mut Session) -> Self {
        Self { session, executed: Vec::new(), undo_steps: 0 }
    }

    fn dispatch(&mut self, request: Value) -> Result<Value, String> {
        let command = request["command"].as_str().ok_or("request is missing command")?.to_owned();
        let params = request.get("params").unwrap_or(&Value::Null);
        let args = Args::from_json(params)?;
        let result = run(self.session, &command, &args)?;
        if find(&command).is_some_and(|c| c.effect == Effect::Changes) {
            self.undo_steps += 1;
        }
        self.executed.push(command);
        Ok(result)
    }
}

fn master_object_count(outline: &Value) -> usize {
    outline["masters"].as_array().into_iter().flatten().filter_map(|m| m["objects"].as_array()).map(Vec::len).sum()
}

fn overflowing_objects(outline: &Value) -> Vec<Value> {
    outline["pages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|page| {
            let page_num = page["page"].as_u64().unwrap_or(0);
            page["objects"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(move |obj| {
                    let left = obj["does_not_fit"].as_u64().filter(|n| *n > 0)?;
                    Some(json!({
                        "page": page_num,
                        "id": obj["id"],
                        "name": obj["name"],
                        "does_not_fit": left,
                    }))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn master_has_id(outline: &Value, id: u64) -> bool {
    outline["masters"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["objects"].as_array().into_iter().flatten())
        .any(|o| o["id"].as_u64() == Some(id))
}

/// Applies brand styling + master-page stamps and runs Design Checker + custom preflight rules.
fn run_brand_stamp_and_preflight(client: &mut JsonAddinClient<'_>) -> Result<Value, String> {
    let info_before = client.dispatch(json!({ "command": "publication.info", "params": {} }))?;
    let outline_before = client.dispatch(json!({ "command": "publication.outline", "params": {} }))?;

    let width = info_before["width"].as_f64().unwrap_or(612.0);
    let height = info_before["height"].as_f64().unwrap_or(792.0);
    let stamp_width = (width - 72.0).max(72.0);
    let footer_y = (height - 28.0).max(36.0);

    client.dispatch(json!({ "command": "design.colors", "params": { "scheme": "Bluebird" } }))?;
    client.dispatch(json!({
        "command": "design.business",
        "params": {
            "organization": "Northwind Press",
            "tagline": "Community Print Edition"
        }
    }))?;

    client.dispatch(json!({ "command": "page.master", "params": { "on": true } }))?;

    let header = client.dispatch(json!({
        "command": "insert.text_box",
        "params": {
            "x": 36.0,
            "y": 10.0,
            "width": stamp_width,
            "height": 18.0,
            "text": "<<My Organization>> \u{2014} <<My Tagline>>",
            "size": 9,
            "color": "primary"
        }
    }))?;
    let header_id = header["id"].as_u64().ok_or("header insert did not return id")?;
    client.dispatch(json!({
        "command": "object.set",
        "params": { "id": header_id, "name": "Brand Header Stamp" }
    }))?;

    let footer = client.dispatch(json!({
        "command": "insert.text_box",
        "params": {
            "x": 36.0,
            "y": footer_y,
            "width": stamp_width,
            "height": 18.0,
            "text": "Prepared by <<My Organization>>",
            "size": 9,
            "color": "muted"
        }
    }))?;
    let footer_id = footer["id"].as_u64().ok_or("footer insert did not return id")?;
    client.dispatch(json!({
        "command": "object.set",
        "params": { "id": footer_id, "name": "Brand Footer Stamp" }
    }))?;

    client.dispatch(json!({ "command": "page.master", "params": { "on": false } }))?;

    let checker_issues = client.dispatch(json!({ "command": "publication.check", "params": {} }))?;
    let info_after = client.dispatch(json!({ "command": "publication.info", "params": {} }))?;
    let outline_after = client.dispatch(json!({ "command": "publication.outline", "params": {} }))?;

    let issues = checker_issues.as_array().cloned().unwrap_or_default();
    let warnings = issues.iter().filter(|i| i["kind"] == "warning").count();
    let notes = issues.iter().filter(|i| i["kind"] == "note").count();
    let overflowing = overflowing_objects(&outline_after);
    let master_stamped = master_has_id(&outline_after, header_id) && master_has_id(&outline_after, footer_id);

    Ok(json!({
        "addin": "brand-stamp-preflight",
        "protocol": "pubcraft-engine JSON commands",
        "before": {
            "pages": info_before["pages"],
            "objects": info_before["objects"],
            "master_objects": master_object_count(&outline_before),
            "color_scheme": info_before["colors"]["scheme"],
        },
        "after": {
            "pages": info_after["pages"],
            "objects": info_after["objects"],
            "master_objects": master_object_count(&outline_after),
            "color_scheme": info_after["colors"]["scheme"],
            "header_id": header_id,
            "footer_id": footer_id,
            "undo_steps": client.undo_steps,
            "commands_executed": client.executed.len(),
        },
        "design_checker": {
            "warnings": warnings,
            "notes": notes,
            "issues": issues,
        },
        "custom_preflight": {
            "master_stamped": master_stamped,
            "overflowing_objects": overflowing,
        }
    }))
}

fn execute_cli() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let input = args.next();
    let output = args.next();

    let mut session = Session::new(Publication::from_template(TemplateKind::Newsletter));
    let mut client = JsonAddinClient::new(&mut session);

    if let Some(path) = input {
        client.dispatch(json!({
            "command": "publication.open",
            "params": { "path": path, "discard": true }
        }))?;
    }

    let report = run_brand_stamp_and_preflight(&mut client)?;

    if let Some(path) = output {
        client.dispatch(json!({
            "command": "publication.save",
            "params": { "path": path, "overwrite": true }
        }))?;
    }

    let pretty = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    println!("{pretty}");
    Ok(())
}

fn main() -> ExitCode {
    match execute_cli() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("brand_stamp_addin: {err}");
            ExitCode::FAILURE
        }
    }
}
