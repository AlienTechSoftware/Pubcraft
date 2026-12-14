//! The tools. Each is a command or two; `execute` reaches all the rest.

use pubcraft_engine::{Param, find};
use serde_json::{Map, Value, json};

use crate::backend::Backend;

struct Tool {
    name: &'static str,
    about: &'static str,
    /// The command it runs, whose parameters it takes; otherwise its own.
    runs: Option<&'static str>,
    params: &'static [(&'static str, &'static str, bool, &'static str)],
    needs_window: bool,
}

const fn command(name: &'static str, id: &'static str, about: &'static str) -> Tool {
    Tool { name, about, runs: Some(id), params: &[], needs_window: false }
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "list_commands",
        about: "Every command with its parameters, or those of one group such as page, insert, text or design.",
        runs: None,
        params: &[("group", "string", false, "the word before the dot in a command's id")],
        needs_window: false,
    },
    Tool {
        name: "execute",
        about: "Run any command by its id, for example insert.text_box.",
        runs: None,
        params: &[("command", "string", true, "the id"), ("params", "object", false, "its parameters by name")],
        needs_window: false,
    },
    command("outline", "publication.outline", "Every page and the objects on it: ids, places in points, text, and which text does not fit."),
    command("view_page", "page.picture", "Look at a page as it will print. Do this after changing how it looks."),
    command(
        "check",
        "publication.check",
        "Run the Design Checker: text that does not fit, objects off the page, coarse pictures, missing descriptions.",
    ),
    command("new_publication", "publication.new", "Start a publication from a template or a blank page."),
    command("open_publication", "publication.open", "Open a .pubx publication, or a .pub file of Microsoft Publisher, from the disk."),
    command("save", "publication.save", "Save the publication to its file, or to the file named."),
    command("export", "publication.export", "Write the publication as a PDF, pictures, a web page, a Word document and more."),
    Tool {
        name: "inspect",
        about: "What the window shows: the open page, what is selected, the ribbon tab and any open dialog.",
        runs: None,
        params: &[],
        needs_window: true,
    },
    Tool {
        name: "press",
        about: "Run one of the window's own commands, as its button or shortcut would, for example view.zoom_fit.",
        runs: None,
        params: &[("command", "string", true, "the id; `inspect` lists them")],
        needs_window: true,
    },
    Tool { name: "screenshot", about: "A picture of the whole window as the person sees it.", runs: None, params: &[], needs_window: true },
];

pub fn exists(name: &str) -> bool {
    TOOLS.iter().any(|t| t.name == name)
}

fn params_of(t: &Tool) -> &'static [Param] {
    t.runs.and_then(find).map_or(&[], |c| c.params)
}

/// The list for `tools/list`. A tool that needs a window is not offered without one.
pub fn definitions(window: bool) -> Vec<Value> {
    let one = |t: &Tool| {
        let mut props = Map::new();
        let mut required: Vec<&str> = Vec::new();
        let taken = params_of(t).iter().map(|p| (p.name, p.kind.schema(), p.required, p.about));
        for (name, kind, need, about) in taken.chain(t.params.iter().copied()) {
            props.insert(name.to_owned(), json!({ "type": kind, "description": about }));
            if need {
                required.push(name);
            }
        }
        json!({
            "name": t.name,
            "description": t.about,
            "inputSchema": { "type": "object", "properties": props, "required": required },
        })
    };
    TOOLS.iter().filter(|t| window || !t.needs_window).map(one).collect()
}

/// A result as something to read.
fn words(v: &Value) -> Value {
    let text = match v {
        Value::Null => "done".to_owned(),
        Value::String(s) => s.clone(),
        v => serde_json::to_string_pretty(v).unwrap_or_default(),
    };
    json!({ "type": "text", "text": text })
}

fn picture(v: &Value) -> Value {
    json!({ "type": "image", "data": v["png"], "mimeType": "image/png" })
}

fn execute(backend: &mut dyn Backend, id: &str, params: &Value) -> Result<Value, String> {
    backend.call("engine.execute", &json!({ "command": id, "params": params }))
}

/// Run a tool; what it answers with, as MCP content.
pub fn call(backend: &mut dyn Backend, name: &str, args: &Value) -> Result<Value, String> {
    let word = |n: &str| args.get(n).and_then(Value::as_str);
    match name {
        "list_commands" => {
            let all = backend.call("engine.commands", &Value::Null)?;
            let Some(g) = word("group") else { return Ok(words(&all)) };
            let some: Vec<&Value> =
                all.as_array().into_iter().flatten().filter(|c| c["id"].as_str().and_then(|i| i.split('.').next()) == Some(g)).collect();
            if some.is_empty() { Err(format!("there is no group called {g}")) } else { Ok(words(&json!(some))) }
        }
        "execute" => {
            let id = word("command").ok_or("command is missing")?;
            let out = execute(backend, id, args.get("params").unwrap_or(&Value::Null))?;
            Ok(if id == "page.picture" { picture(&out) } else { words(&out) })
        }
        "inspect" => backend.call("ui.inspect", &Value::Null).map(|v| words(&v)),
        "press" => backend.call("ui.run", &json!({ "command": word("command").ok_or("command is missing")? })).map(|v| words(&v)),
        "screenshot" => backend.call("ui.screenshot", &Value::Null).map(|v| picture(&v)),
        _ => {
            let id = TOOLS.iter().find(|t| t.name == name).and_then(|t| t.runs).ok_or_else(|| format!("there is no tool called {name}"))?;
            let out = execute(backend, id, args)?;
            Ok(if id == "page.picture" { picture(&out) } else { words(&out) })
        }
    }
}

const OUTLINE: &str = "pubcraft://outline";
const COMMANDS: &str = "pubcraft://commands";

pub fn resources() -> Vec<Value> {
    let one = |uri: &str, name: &str, about: &str| json!({ "uri": uri, "name": name, "description": about, "mimeType": "application/json" });
    vec![one(OUTLINE, "Outline", "Every page and the objects on it"), one(COMMANDS, "Commands", "Every command and its parameters")]
}

pub fn read_resource(backend: &mut dyn Backend, uri: &str) -> Result<String, String> {
    match uri {
        OUTLINE => execute(backend, "publication.outline", &Value::Null),
        COMMANDS => backend.call("engine.commands", &Value::Null),
        _ => Err(format!("there is no resource {uri}")),
    }
    .map(|v| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_runs_a_real_command_or_names_its_parameters() {
        for (i, t) in TOOLS.iter().enumerate() {
            assert!(TOOLS[..i].iter().all(|o| o.name != t.name), "{}", t.name);
            assert!(t.about.ends_with('.') && t.about.len() > 20, "{}", t.name);
            assert!(t.runs.is_none_or(|id| find(id).is_some()), "{} runs nothing", t.name);
        }
        assert_eq!(definitions(true).len(), TOOLS.len());
        assert!(definitions(false).iter().all(|t| t["name"] != "screenshot"));
    }
}
