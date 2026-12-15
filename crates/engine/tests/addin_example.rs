//! Integration test validating the out-of-process JSON add-in boundary documented in `docs/addins.md`.

use pubcraft_core::model::{ColorSchemeId, Publication, TemplateKind};
use pubcraft_core::session::Session;
use pubcraft_engine::{Args, Effect, commands_json, find, run};
use serde_json::{Value, json};

/// Minimal JSON add-in dispatcher matching `pubcraft-cli script` / `engine.execute`.
struct AddinHarness {
    session: Session,
    undo_steps: usize,
}

impl AddinHarness {
    fn new(template: TemplateKind) -> Self {
        Self { session: Session::new(Publication::from_template(template)), undo_steps: 0 }
    }

    fn call(&mut self, command: &str, params: Value) -> Result<Value, String> {
        let args = Args::from_json(&params)?;
        let out = run(&mut self.session, command, &args)?;
        if find(command).is_some_and(|c| c.effect == Effect::Changes) {
            self.undo_steps += 1;
        }
        Ok(out)
    }

    fn ok(&mut self, command: &str, params: Value) -> Value {
        self.call(command, params).unwrap_or_else(|e| panic!("{command} failed: {e}"))
    }
}

fn master_object_names(outline: &Value) -> Vec<String> {
    outline["masters"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["objects"].as_array().into_iter().flatten())
        .filter_map(|o| o["name"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn addin_boundary_discovery_brand_stamp_undo_redo_and_preflight() {
    // 1. Discovery: every command used by the example add-in is exposed in `commands_json()`.
    let catalog = commands_json();
    let entries = catalog.as_array().expect("commands catalog is an array");
    for (id, expected_effect) in [
        ("publication.info", "reads"),
        ("publication.outline", "reads"),
        ("publication.check", "reads"),
        ("publication.fix", "changes the publication"),
        ("publication.undo", "changes the publication"),
        ("publication.redo", "changes the publication"),
        ("publication.save", "writes files"),
        ("publication.open", "opens another publication"),
        ("design.colors", "changes the publication"),
        ("design.business", "changes the publication"),
        ("page.master", "changes the publication"),
        ("insert.text_box", "changes the publication"),
        ("object.set", "changes the publication"),
    ] {
        let entry = entries.iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("missing command {id}"));
        assert_eq!(entry["effect"], expected_effect, "{id}");
    }

    let mut addin = AddinHarness::new(TemplateKind::Newsletter);
    let original_doc = addin.session.doc.clone();

    // Unknown commands and parameters are refused before mutating anything.
    assert!(addin.call("addin.invalid", json!({})).is_err());
    assert!(addin.call("design.colors", json!({ "colour_scheme": "Bluebird" })).is_err());
    assert!(!addin.session.doc.dirty);

    // 2. Inspect before mutating; read commands must not dirty the publication or push undo steps.
    let info_before = addin.ok("publication.info", json!({}));
    let outline_before = addin.ok("publication.outline", json!({}));
    assert_eq!(info_before["colors"]["scheme"], "Metro");
    assert_eq!(addin.undo_steps, 0);
    assert!(!addin.session.doc.dirty);

    let width = info_before["width"].as_f64().unwrap();
    let height = info_before["height"].as_f64().unwrap();
    let stamp_width = (width - 72.0).max(72.0);
    let footer_y = (height - 28.0).max(36.0);
    let initial_master_count = master_object_names(&outline_before).len();

    // 3. Apply brand color scheme, business metadata, and master-page header/footer stamps.
    addin.ok("design.colors", json!({ "scheme": "Bluebird" }));
    addin.ok("design.business", json!({ "organization": "Northwind Press", "tagline": "Community Print Edition" }));
    addin.ok("page.master", json!({ "on": true }));

    let header_id = addin.ok(
        "insert.text_box",
        json!({
            "x": 36.0,
            "y": 10.0,
            "width": stamp_width,
            "height": 18.0,
            "text": "<<My Organization>> \u{2014} <<My Tagline>>",
            "size": 9,
            "color": "primary"
        }),
    )["id"]
        .as_u64()
        .unwrap();
    addin.ok("object.set", json!({ "id": header_id, "name": "Brand Header Stamp" }));

    let footer_id = addin.ok(
        "insert.text_box",
        json!({
            "x": 36.0,
            "y": footer_y,
            "width": stamp_width,
            "height": 18.0,
            "text": "Prepared by <<My Organization>>",
            "size": 9,
            "color": "muted"
        }),
    )["id"]
        .as_u64()
        .unwrap();
    addin.ok("object.set", json!({ "id": footer_id, "name": "Brand Footer Stamp" }));

    addin.ok("page.master", json!({ "on": false }));
    assert!(!addin.session.doc.editing_master);

    let info_after = addin.ok("publication.info", json!({}));
    let outline_after = addin.ok("publication.outline", json!({}));
    assert_eq!(info_after["colors"]["scheme"], "Bluebird");
    assert_eq!(addin.session.doc.color_scheme, ColorSchemeId::Bluebird);
    assert_eq!(addin.session.doc.business_info.organization, "Northwind Press");
    assert_eq!(addin.session.doc.business_info.tagline, "Community Print Edition");

    let master_names = master_object_names(&outline_after);
    assert_eq!(master_names.len(), initial_master_count + 2);
    assert!(master_names.iter().any(|n| n == "Brand Header Stamp"));
    assert!(master_names.iter().any(|n| n == "Brand Footer Stamp"));

    // 4. Undo / redo verification over the exact number of mutating commands executed.
    let mutating_steps = addin.undo_steps;
    assert_eq!(mutating_steps, 8);
    for _ in 0..mutating_steps {
        let undone = run(&mut addin.session, "publication.undo", &Args::new()).expect("undo step");
        assert!(undone["did"].is_string());
    }
    let mut restored = addin.session.doc.clone();
    restored.dirty = false;
    assert_eq!(restored, original_doc);
    assert!(run(&mut addin.session, "publication.undo", &Args::new()).is_err());

    for _ in 0..mutating_steps {
        let redone = run(&mut addin.session, "publication.redo", &Args::new()).expect("redo step");
        assert!(redone["did"].is_string());
    }
    let outline_redone = addin.ok("publication.outline", json!({}));
    assert_eq!(addin.session.doc.color_scheme, ColorSchemeId::Bluebird);
    assert_eq!(master_object_names(&outline_redone).len(), initial_master_count + 2);

    // 5. Preflight check: detect an overflowing text box via `publication.check` & `publication.outline`, then fix it.
    let overflow_text = "Community announcement copy. ".repeat(40);
    let box_id =
        addin.ok("insert.text_box", json!({ "page": 1, "x": 72.0, "y": 140.0, "width": 120.0, "height": 36.0, "text": overflow_text }))["id"]
            .as_u64()
            .unwrap();

    let issues = addin.ok("publication.check", json!({}));
    assert!(
        issues.as_array().unwrap().iter().any(|i| i["kind"] == "warning" && i["id"].as_u64() == Some(box_id)),
        "expected overflow warning for {box_id}: {issues}"
    );
    let outline_with_overflow = addin.ok("publication.outline", json!({}));
    let overflowing = outline_with_overflow["pages"][0]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"].as_u64() == Some(box_id))
        .expect("inserted box in outline");
    assert!(overflowing["does_not_fit"].as_u64().unwrap() > 0);

    let fixed = addin.ok("publication.fix", json!({}));
    assert!(fixed["fixed"].as_u64().unwrap() >= 1);
    let issues_after_fix = addin.ok("publication.check", json!({}));
    assert!(
        !issues_after_fix.as_array().unwrap().iter().any(|i| i["kind"] == "warning" && i["id"].as_u64() == Some(box_id)),
        "overflow warning should be resolved: {issues_after_fix}"
    );

    // 6. Save & reopen round-trip with overwrite protection.
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("branded.pubx");
    let out_str = out_path.display().to_string();
    addin.ok("publication.save", json!({ "path": out_str }));
    assert!(addin.call("publication.save", json!({ "path": out_str, "overwrite": false })).is_ok(), "saving to same path succeeds");

    let other_path = dir.path().join("copy.pubx");
    std::fs::write(&other_path, b"not empty").unwrap();
    let other_str = other_path.display().to_string();
    assert!(addin.call("publication.save", json!({ "path": other_str })).unwrap_err().contains("overwrite"));
    addin.ok("publication.save", json!({ "path": other_str, "overwrite": true }));

    let mut reopened = AddinHarness::new(TemplateKind::BlankLetter);
    reopened.ok("publication.open", json!({ "path": out_str, "discard": true }));
    assert_eq!(reopened.ok("publication.info", json!({}))["colors"]["scheme"], "Bluebird");
    assert!(master_object_names(&reopened.ok("publication.outline", json!({}))).iter().any(|n| n == "Brand Header Stamp"));
}
