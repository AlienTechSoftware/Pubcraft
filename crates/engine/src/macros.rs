//! Named sequences of engine commands stored in a publication and run only when asked.

use std::collections::BTreeMap;

use pubcraft_core::model::{MacroStep, PublicationMacro};
use pubcraft_core::session::Session;
use serde_json::{Value, json};

use crate::{Args, Effect, find};

#[derive(Clone, Debug, PartialEq)]
pub struct MacroStepResult {
    pub index: usize,
    pub command: String,
    pub ok: bool,
    pub output: Option<Value>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroFailure {
    pub step_index: usize,
    pub command: String,
    pub error: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MacroRunReport {
    pub macro_name: String,
    pub total_steps: usize,
    pub completed_steps: usize,
    pub succeeded: bool,
    pub failed: Option<MacroFailure>,
    /// Number of undo steps pushed onto the session by this macro run (0 or 1).
    pub undo_steps_pushed: usize,
    /// Label of the undo step pushed onto the session, if any.
    pub undo_label: Option<String>,
    /// Whether partial changes were rolled back via `Session::abort` on failure.
    pub rolled_back: bool,
    pub steps: Vec<MacroStepResult>,
}

impl MacroRunReport {
    pub fn to_json(&self) -> Value {
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|s| {
                let mut item = json!({
                    "index": s.index,
                    "command": s.command,
                    "ok": s.ok,
                });
                if let Some(out) = &s.output {
                    item["output"] = out.clone();
                }
                if let Some(err) = &s.error {
                    item["error"] = json!(err);
                }
                item
            })
            .collect();
        let failed = self.failed.as_ref().map(|f| {
            json!({
                "step_index": f.step_index,
                "command": f.command,
                "error": f.error,
            })
        });
        json!({
            "macro_name": self.macro_name,
            "total_steps": self.total_steps,
            "completed_steps": self.completed_steps,
            "succeeded": self.succeeded,
            "failed": failed,
            "undo_steps_pushed": self.undo_steps_pushed,
            "undo_label": self.undo_label,
            "rolled_back": self.rolled_back,
            "steps": steps,
        })
    }
}

pub fn macro_json(m: &PublicationMacro) -> Value {
    let steps: Vec<Value> = m
        .steps
        .iter()
        .map(|s| {
            let args: serde_json::Map<String, Value> = s.args.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            json!({
                "command": s.command,
                "args": Value::Object(args),
            })
        })
        .collect();
    json!({
        "name": m.name,
        "description": m.description,
        "steps": steps,
    })
}

/// Whether `command` may appear inside a publication macro without breaking recursion or undo boundaries.
pub fn is_allowed_step_command(command: &str) -> Result<(), String> {
    let cmd = command.trim();
    if cmd.is_empty() {
        return Err("command must not be empty".to_owned());
    }
    if cmd == "macro.run" {
        return Err("macro.run cannot be called inside a macro".to_owned());
    }
    if matches!(cmd, "publication.undo" | "publication.redo") {
        return Err(format!("{cmd} cannot be called inside a macro"));
    }
    if find(cmd).is_some_and(|c| c.effect == Effect::Replaces) {
        return Err(format!("{cmd} cannot be called inside a macro"));
    }
    Ok(())
}

/// Parse a JSON array of `{ "command": "...", "args": { ... } }` macro steps.
pub fn parse_steps_json(raw: &str) -> Result<Vec<MacroStep>, String> {
    let val: Value = serde_json::from_str(raw).map_err(|e| format!("steps must be valid JSON: {e}"))?;
    let items = val.as_array().ok_or_else(|| "steps must be a JSON array".to_owned())?;
    let mut steps = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let obj = item.as_object().ok_or_else(|| format!("step {} must be a JSON object", i + 1))?;
        let command = obj
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or_else(|| format!("step {} needs a non-empty command", i + 1))?
            .to_owned();
        let args = match obj.get("args").or_else(|| obj.get("params")) {
            None | Some(Value::Null) => BTreeMap::new(),
            Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            Some(_) => return Err(format!("step {} args must be a JSON object", i + 1)),
        };
        steps.push(MacroStep { command, args });
    }
    Ok(steps)
}

pub fn list_macros(session: &Session) -> &[PublicationMacro] {
    &session.doc.macros
}

pub fn save_macro(session: &mut Session, name: &str, description: &str, steps: Vec<MacroStep>) -> Result<PublicationMacro, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("macro name must not be empty".to_owned());
    }
    let normalized: Vec<MacroStep> = steps
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let cmd = s.command.trim();
            if cmd.is_empty() {
                return Err(format!("step {} needs a non-empty command", i + 1));
            }
            Ok(MacroStep { command: cmd.to_owned(), args: s.args })
        })
        .collect::<Result<_, _>>()?;
    let entry = PublicationMacro { name: trimmed.to_owned(), description: description.trim().to_owned(), steps: normalized };
    session.change("Save Macro", |m| {
        if let Some(existing) = m.doc.macros.iter_mut().find(|x| x.name == entry.name) {
            *existing = entry.clone();
        } else {
            m.doc.macros.push(entry.clone());
        }
    });
    Ok(entry)
}

pub fn delete_macro(session: &mut Session, name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if !session.doc.macros.iter().any(|m| m.name == trimmed) {
        return Err(format!("there is no macro called {name}"));
    }
    session.change("Delete Macro", |m| m.doc.macros.retain(|x| x.name != trimmed));
    Ok(())
}

/// Run the named macro explicitly via the engine command dispatcher.
pub fn run_macro(session: &mut Session, name: &str) -> Result<MacroRunReport, String> {
    run_macro_with_rollback(session, name, false)
}

/// Run the named macro explicitly, grouping all completed steps into one undo boundary (or aborting
/// all partial changes when `rollback_on_failure` is true and a step fails).
pub fn run_macro_with_rollback(session: &mut Session, name: &str, rollback_on_failure: bool) -> Result<MacroRunReport, String> {
    let trimmed = name.trim();
    let macro_def = session.doc.macros.iter().find(|m| m.name == trimmed).cloned().ok_or_else(|| format!("there is no macro called {name}"))?;

    let total_steps = macro_def.steps.len();
    if total_steps == 0 {
        return Ok(MacroRunReport {
            macro_name: macro_def.name,
            total_steps: 0,
            completed_steps: 0,
            succeeded: true,
            failed: None,
            undo_steps_pushed: 0,
            undo_label: None,
            rolled_back: false,
            steps: Vec::new(),
        });
    }

    let before_doc = session.doc.clone();
    let label = format!("Macro: {}", macro_def.name);
    session.begin(&label);

    let mut steps = Vec::with_capacity(total_steps);
    let mut completed_steps = 0;
    let mut failed = None;

    for (index, step) in macro_def.steps.iter().enumerate() {
        match execute_step(session, step) {
            Ok(output) => {
                completed_steps += 1;
                steps.push(MacroStepResult { index, command: step.command.clone(), ok: true, output: Some(output), error: None });
            }
            Err(error) => {
                steps.push(MacroStepResult { index, command: step.command.clone(), ok: false, output: None, error: Some(error.clone()) });
                failed = Some(MacroFailure { step_index: index, command: step.command.clone(), error });
                break;
            }
        }
    }

    let (undo_steps_pushed, undo_label, rolled_back) = if failed.is_some() && rollback_on_failure {
        session.abort();
        (0, None, true)
    } else {
        session.finish();
        let changed = {
            let mut expected = before_doc;
            (expected.dirty, expected.active_page, expected.next_id) = (session.doc.dirty, session.doc.active_page, session.doc.next_id);
            expected != session.doc
        };
        let pushed = usize::from(changed);
        let undo_label = changed.then(|| session.undo_label().map(str::to_owned)).flatten();
        (pushed, undo_label, false)
    };

    Ok(MacroRunReport {
        macro_name: macro_def.name,
        total_steps,
        completed_steps,
        succeeded: failed.is_none(),
        failed,
        undo_steps_pushed,
        undo_label,
        rolled_back,
        steps,
    })
}

fn execute_step(session: &mut Session, step: &MacroStep) -> Result<Value, String> {
    let cmd = step.command.trim();
    is_allowed_step_command(cmd)?;
    let obj: serde_json::Map<String, Value> = step.args.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let args = Args::from_json(&Value::Object(obj))?;
    crate::run(session, cmd, &args)
}
