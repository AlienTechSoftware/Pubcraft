//! Publication macros: saving, persisting, never auto-running on open, explicit execution,
//! mid-macro failure reporting, and undo boundaries.

use pubcraft_core::model::{Publication, TemplateKind};
use pubcraft_core::session::Session;
use pubcraft_engine::macros::run_macro;
use pubcraft_engine::{Args, run};
use serde_json::{Value, json};

fn exec(s: &mut Session, id: &str, args: Value) -> Value {
    run(s, id, &Args::from_json(&args).unwrap()).unwrap_or_else(|e| panic!("{id} {args}: {e}"))
}

#[test]
fn macro_persists_across_save_reopen_without_autorun_and_runs_explicitly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("with_macro.pubx");

    let mut s = Session::new(Publication::from_template(TemplateKind::BlankLetter));
    let steps = json!([
        { "command": "page.add", "args": { "name": "Back Cover" } },
        { "command": "insert.text_box", "args": { "text": "Macro Banner", "x": 36, "y": 36, "width": 240, "height": 48 } },
        { "command": "design.colors", "args": { "scheme": "metro" } }
    ]);
    exec(
        &mut s,
        "macro.save",
        json!({
            "name": "build_back_cover",
            "description": "Adds a back cover page with a banner",
            "steps": steps.to_string(),
        }),
    );

    let listed = exec(&mut s, "macro.list", json!({}));
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["name"], "build_back_cover");

    // Persist to disk; before running, the publication still has 1 page and 0 objects.
    assert_eq!(s.doc.pages.len(), 1);
    assert_eq!(s.doc.pages[0].objects.len(), 0);
    exec(&mut s, "publication.save", json!({ "path": path.display().to_string() }));

    // Reopen into a fresh session: opening must NEVER execute any macro automatically.
    let mut reopened = Session::new(Publication::from_template(TemplateKind::BlankLetter));
    exec(&mut reopened, "publication.open", json!({ "path": path.display().to_string() }));
    assert!(!reopened.doc.dirty);
    assert_eq!(reopened.doc.pages.len(), 1);
    assert_eq!(reopened.doc.pages[0].objects.len(), 0);
    assert_eq!(reopened.doc.macros.len(), 1);
    assert_eq!(reopened.doc.macros[0].name, "build_back_cover");

    // Now run explicitly via macro.run.
    let report = exec(&mut reopened, "macro.run", json!({ "name": "build_back_cover" }));
    assert_eq!(report["succeeded"], true);
    assert_eq!(report["completed_steps"], 3);
    assert_eq!(report["total_steps"], 3);
    assert_eq!(report["undo_steps_pushed"], 1);
    assert_eq!(report["undo_label"], "Macro: build_back_cover");
    assert_eq!(reopened.doc.pages.len(), 2);
    assert_eq!(reopened.doc.pages[1].name, "Back Cover");
    assert_eq!(reopened.doc.pages[1].objects.len(), 1);

    // One undo reverts the entire macro execution cleanly.
    assert!(reopened.undo());
    assert_eq!(reopened.doc.pages.len(), 1);
    assert_eq!(reopened.doc.pages[0].objects.len(), 0);
}

#[test]
fn macro_failure_mid_run_reports_exact_step_and_undo_boundary() {
    let mut s = Session::new(Publication::from_template(TemplateKind::BlankLetter));
    let steps = json!([
        { "command": "page.add", "args": { "name": "Page Two" } },
        { "command": "insert.text_box", "args": { "text": "Partial Step" } },
        { "command": "object.set", "args": { "id": 999_999, "x": 120 } },
        { "command": "page.add", "args": { "name": "Never Reached" } }
    ]);
    exec(
        &mut s,
        "macro.save",
        json!({
            "name": "partial_fail",
            "steps": steps.to_string(),
        }),
    );

    let before_pages = s.doc.pages.clone();
    let report = run_macro(&mut s, "partial_fail").unwrap();
    assert!(!report.succeeded);
    assert_eq!(report.total_steps, 4);
    assert_eq!(report.completed_steps, 2);
    assert_eq!(report.steps.len(), 3);
    assert!(!report.rolled_back);
    assert_eq!(report.undo_steps_pushed, 1);
    assert_eq!(report.undo_label.as_deref(), Some("Macro: partial_fail"));

    let fail = report.failed.as_ref().expect("failing step reported");
    assert_eq!(fail.step_index, 2);
    assert_eq!(fail.command, "object.set");
    assert!(fail.error.contains("999999"), "unexpected error: {}", fail.error);

    // Steps 0 and 1 applied, step 3 never ran.
    assert_eq!(s.doc.pages.len(), 2);
    assert_eq!(s.doc.pages[1].objects.len(), 1);

    // Undoing `undo_steps_pushed` times (1) restores the exact state before the macro ran.
    for _ in 0..report.undo_steps_pushed {
        assert!(s.undo());
    }
    assert_eq!(s.doc.pages, before_pages);
}

#[test]
fn macro_failure_with_rollback_restores_state_immediately() {
    let mut s = Session::new(Publication::from_template(TemplateKind::BlankLetter));
    let steps = json!([
        { "command": "page.add", "args": { "name": "Temp" } },
        { "command": "object.set", "args": { "id": 123_456, "x": 50 } }
    ]);
    exec(
        &mut s,
        "macro.save",
        json!({
            "name": "rollback_fail",
            "steps": steps.to_string(),
        }),
    );
    // Clear dirty from saving the macro itself to check rollback preserves clean flag.
    s.doc.dirty = false;
    let before = s.doc.clone();

    let report = exec(&mut s, "macro.run", json!({ "name": "rollback_fail", "rollback": true }));
    assert_eq!(report["succeeded"], false);
    assert_eq!(report["completed_steps"], 1);
    assert_eq!(report["rolled_back"], true);
    assert_eq!(report["undo_steps_pushed"], 0);
    assert_eq!(s.doc, before);
}

#[test]
fn macro_blocks_recursion_and_delete_works() {
    let mut s = Session::new(Publication::from_template(TemplateKind::BlankLetter));
    let steps = json!([{ "command": "macro.run", "args": { "name": "self_call" } }]);
    exec(
        &mut s,
        "macro.save",
        json!({
            "name": "self_call",
            "steps": steps.to_string(),
        }),
    );
    let report = run_macro(&mut s, "self_call").unwrap();
    assert!(!report.succeeded);
    assert_eq!(report.undo_steps_pushed, 0);
    assert!(report.failed.unwrap().error.contains("inside a macro"));

    exec(&mut s, "macro.delete", json!({ "name": "self_call" }));
    assert!(s.doc.macros.is_empty());
}
