//! The program as it is run from a terminal.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn cli(dir: &Path, words: &[&str], input: &str) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pubcraft-cli"));
    c.args(words).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn ok(dir: &Path, words: &[&str], input: &str) -> String {
    let out = cli(dir, words, input);
    assert!(out.status.success(), "{words:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn fails(dir: &Path, words: &[&str]) -> String {
    let out = cli(dir, words, "");
    assert!(!out.status.success(), "{words:?} should fail");
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn a_publication_is_made_changed_and_exported_in_a_shell() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    ok(dir, &["new", "event-flyer", "fair.pubx"], "");
    assert!(fails(dir, &["new", "event-flyer", "fair.pubx"]).contains("already there"));
    let words =
        ["run", "fair.pubx", "page.add", "name=Back", "+", "insert.text_box", r"text=See\nyou there", "+", "text.find", "text=you there", "--save"];
    assert!(ok(dir, &words, "").contains("\"page\": 2"));
    assert!(ok(dir, &["outline", "fair.pubx"], "").contains(r"See\nyou there"));
    assert!(ok(dir, &["export", "fair.pubx", "fair.pdf"], "").contains("fair.pdf"));
    assert!(std::fs::read(dir.join("fair.pdf")).unwrap().starts_with(b"%PDF"));
    ok(dir, &["run", "fair.pubx", "page.delete", "page=2", "--save-as", "front.pubx"], "");
    assert!(ok(dir, &["info", "front.pubx"], "").contains("\"pages\": 1"));
    assert!(ok(dir, &["info", "fair.pubx"], "").contains("\"pages\": 2"));
}

#[test]
fn a_script_answers_line_by_line_and_stops_at_a_mistake() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    let script = "{\"command\":\"page.add\"}\n\n{\"command\":\"insert.shape\",\"params\":{\"shape\":\"heart\",\"page\":1,\"width\":50}}\n";
    let out = ok(dir, &["script", "-", "--save-as", "a.pubx"], script);
    assert_eq!(out.lines().count(), 2);
    assert!(dir.join("a.pubx").is_file());
    let out = cli(dir, &["script", "-", "--save-as", "b.pubx"], "{\"command\":\"page.add\"}\n{\"command\":\"page.fold\"}\n");
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("line 2"));
    assert!(!dir.join("b.pubx").exists(), "a script that failed saves nothing");
}

#[test]
fn the_checker_decides_how_it_ends() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    ok(dir, &["new", "blank-letter", "a.pubx"], "");
    ok(dir, &["check", "a.pubx"], "");
    ok(dir, &["run", "a.pubx", "insert.shape", "shape=rect", "x=580", "y=100", "width=100", "--save"], "");
    let out = cli(dir, &["check", "a.pubx"], "");
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stdout).contains("runs off the page"));
}

#[test]
fn help_and_mistakes() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    assert!(ok(dir, &[], "").contains("pubcraft-cli commands"));
    assert!(ok(dir, &["commands", "page.add"], "").contains("its name"));
    assert!(fails(dir, &["page.add"]).contains("pubcraft-cli run FILE page.add"));
    assert!(fails(dir, &["info", "nothing.pubx"]).contains("could not be opened"));
    assert!(fails(dir, &["frobnicate"]).contains("not understood"));
    assert!(fails(dir, &["mcp", "--connect", "x"]).contains("not a port"));
}

#[test]
fn an_assistant_is_answered() {
    let t = tempfile::tempdir().unwrap();
    let out = ok(t.path(), &["mcp"], "{\"id\":1,\"method\":\"tools/list\"}\n");
    assert_eq!(out.lines().count(), 1);
    assert!(out.contains("view_page"));
}
