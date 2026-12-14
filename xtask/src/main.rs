//! The repository's own checks: `cargo xtask <task>`. `ci` runs all of them, as GitHub does.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::Value;

type Check = Result<(), String>;

const TASKS: &[(&str, &str, fn() -> Check)] = &[
    ("fmt", "formatting", fmt),
    ("layers", "everything but the window stays free of interface code", layers),
    ("assets", "every bundled file has a row in ATTRIBUTION.md", assets),
    ("docs", "links in the documents lead somewhere, and the parity list names real tests", docs),
    ("clippy", "clippy with warnings as errors", clippy),
    ("test", "every test", test),
];

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    if task == "version" {
        return match std::env::args().nth(2).ok_or_else(|| "cargo xtask version X.Y.Z".to_owned()).and_then(|v| set_version(&v)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    let chosen: Vec<_> = TASKS.iter().filter(|t| task == "ci" || t.0 == task).collect();
    if chosen.is_empty() {
        eprintln!("cargo xtask <task>\n\n  ci        all of these, in order\n  version   set the version, as in `version 0.2.0`");
        TASKS.iter().for_each(|(name, what, _)| eprintln!("  {name:<9} {what}"));
        return ExitCode::from(2);
    }
    for (name, what, run) in chosen {
        println!("== {name}: {what}");
        if let Err(e) = run() {
            eprintln!("\n{name} failed:\n{e}");
            return ExitCode::FAILURE;
        }
    }
    println!("ok");
    ExitCode::SUCCESS
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask is inside the repository").to_path_buf()
}

fn cargo(args: &[&str]) -> Check {
    let status = Command::new(env!("CARGO")).args(args).current_dir(root()).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("cargo {}", args.join(" "))) }
}

/// `manifest` with another version under `[workspace.package]`, the one place it is kept.
fn with_version(manifest: &str, version: &str) -> Result<String, String> {
    let numbers: Vec<&str> = version.split('-').next().unwrap_or_default().split('.').collect();
    let plain = version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if numbers.len() != 3 || numbers.iter().any(|n| n.parse::<u64>().is_err()) || !plain || version.ends_with('-') {
        return Err(format!("'{version}' is not a version like 1.2.3 or 1.2.3-rc.1"));
    }
    let section = manifest.find("[workspace.package]").ok_or("Cargo.toml has no [workspace.package]")?;
    let start = section + manifest[section..].find("\nversion = \"").ok_or("[workspace.package] has no version")? + "\nversion = \"".len();
    let end = start + manifest[start..].find('"').ok_or("the version has no end")?;
    Ok(format!("{}{version}{}", &manifest[..start], &manifest[end..]))
}

fn set_version(version: &str) -> Check {
    let manifest = with_version(&read("Cargo.toml")?, version)?;
    std::fs::write(root().join("Cargo.toml"), manifest).map_err(|e| e.to_string())?;
    // Only this repository's own crates change in Cargo.lock.
    cargo(&["update", "--workspace"])
}

fn fmt() -> Check {
    cargo(&["fmt", "--all", "--", "--check"])
}

fn clippy() -> Check {
    cargo(&["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"])
}

fn test() -> Check {
    cargo(&["test", "--workspace", "--locked"])
}

/// Crates that must build without a window, and what they must never reach.
const HEADLESS: &[&str] = &["pubcraft-core", "pubcraft-fonts", "pubcraft-proofing", "pubcraft-engine", "pubcraft-mcp", "pubcraft-cli"];
const INTERFACE: &[&str] = &["egui", "epaint", "eframe", "winit", "wgpu", "craft-ui", "craft-window", "rfd"];

fn layers() -> Check {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked", "--all-features"])
        .current_dir(root())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let meta: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let bad = reached(&meta);
    if bad.is_empty() { Ok(()) } else { Err(bad.join("\n")) }
}

/// The interface crates each headless crate depends on when it is shipped (not for its tests).
fn reached(meta: &Value) -> Vec<String> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let names: HashMap<String, String> =
        list(&meta["packages"]).iter().filter_map(|p| Some((p["id"].as_str()?.to_owned(), p["name"].as_str()?.to_owned()))).collect();
    let mut needs: HashMap<String, Vec<String>> = HashMap::new();
    for n in list(&meta["resolve"]["nodes"]) {
        let deps = list(&n["deps"])
            .iter()
            .filter(|d| list(&d["dep_kinds"]).iter().any(|k| k["kind"].is_null()))
            .filter_map(|d| d["pkg"].as_str().map(str::to_owned))
            .collect();
        needs.insert(n["id"].as_str().unwrap_or_default().to_owned(), deps);
    }
    let mut bad = Vec::new();
    for want in HEADLESS {
        let Some((id, _)) = names.iter().find(|(_, n)| n == want) else {
            bad.push(format!("there is no crate called {want}"));
            continue;
        };
        let mut seen = BTreeSet::from([id.clone()]);
        let mut queue = vec![(id.clone(), (*want).to_owned())];
        while let Some((id, path)) = queue.pop() {
            for d in needs.get(&id).into_iter().flatten().filter(|d| seen.insert((*d).clone())) {
                let path = format!("{path} -> {}", names[d]);
                if INTERFACE.contains(&names[d].as_str()) {
                    bad.push(path.clone());
                }
                queue.push((d.clone(), path));
            }
        }
    }
    bad
}

/// What git tracks or would track.
fn files() -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .current_dir(root())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    let all = String::from_utf8_lossy(&out.stdout).lines().filter(|f| root().join(f).is_file()).map(str::to_owned).collect();
    Ok(all)
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(root().join(path)).map_err(|e| format!("{path}: {e}"))
}

/// Files that are somebody's work rather than source text.
fn is_asset(f: &str) -> bool {
    const KINDS: &[&str] =
        &["ttf", "otf", "ttc", "woff2", "png", "jpg", "jpeg", "gif", "ico", "icns", "svg", "dic", "aff", "dat", "pub", "pubx", "docx", "xlsx"];
    Path::new(f).extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.contains(&e.to_lowercase().as_str()))
}

fn assets() -> Check {
    let known = read("ATTRIBUTION.md")?;
    // The rows about code name whole crates; what is bundled in them needs its own.
    let known = &known[known.find("## Fonts").ok_or("ATTRIBUTION.md has no Fonts section")?..];
    // A row names the file, or its folder ending in `/`.
    let named = |f: &str| known.contains(&format!("`{f}`")) || f.match_indices('/').any(|(i, _)| known.contains(&format!("`{}`", &f[..=i])));
    let bad: Vec<String> = files()?.into_iter().filter(|f| is_asset(f) && !named(f)).collect();
    if bad.is_empty() { Ok(()) } else { Err(format!("ATTRIBUTION.md says nothing about:\n  {}", bad.join("\n  "))) }
}

/// The targets of `[text](target)` in Markdown, outside code.
fn links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
        }
        if code {
            continue;
        }
        for (i, _) in line.match_indices("](") {
            if let Some(end) = line[i + 2..].find(')') {
                out.push(line[i + 2..i + 2 + end].to_owned());
            }
        }
    }
    out
}

fn docs() -> Check {
    let mut bad = Vec::new();
    let all = files()?;
    for f in all.iter().filter(|f| f.ends_with(".md")) {
        let dir = Path::new(f).parent().unwrap_or(Path::new(""));
        for l in links(&read(f)?) {
            let path = l.split('#').next().unwrap_or_default();
            if !path.is_empty() && !path.contains(':') && !root().join(dir).join(path).exists() {
                bad.push(format!("{f}: {l} does not exist"));
            }
        }
    }
    let mut tests = BTreeSet::new();
    for f in all.iter().filter(|f| f.ends_with(".rs")) {
        let text = read(f)?;
        for part in text.split("#[test]").skip(1) {
            if let Some(name) = part.split("fn ").nth(1).and_then(|s| s.split('(').next()) {
                tests.insert(name.trim().to_owned());
            }
        }
    }
    for name in proofs(&read("docs/feature-parity.md")?) {
        if !tests.contains(&name) {
            bad.push(format!("docs/feature-parity.md: there is no test called {name}"));
        }
    }
    if bad.is_empty() { Ok(()) } else { Err(bad.join("\n")) }
}

/// The tests named in the last column of the parity tables.
fn proofs(text: &str) -> Vec<String> {
    let rows = text.lines().filter(|l| l.starts_with('|'));
    rows.filter_map(|l| l.trim_end_matches('|').rsplit('|').next())
        .flat_map(|c| c.split('`').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_code_is_found_however_deep() {
        let kind = |k: Value| serde_json::json!([{ "kind": k }]);
        let dep = |id: &str, k: Value| serde_json::json!({ "pkg": id, "dep_kinds": kind(k) });
        let packages: Vec<Value> = HEADLESS.iter().chain(&["middle", "egui"]).map(|n| serde_json::json!({ "id": n, "name": n })).collect();
        let meta = |last: Value| {
            serde_json::json!({
                "packages": packages,
                "resolve": { "nodes": [
                    { "id": "pubcraft-core", "deps": [dep("middle", Value::Null)] },
                    { "id": "middle", "deps": [dep("egui", last)] },
                ] },
            })
        };
        assert_eq!(reached(&meta(Value::Null)), ["pubcraft-core -> middle -> egui"]);
        assert!(reached(&meta("dev".into())).is_empty());
    }

    #[test]
    fn only_the_workspace_version_changes() {
        let manifest =
            "[workspace]\n[workspace.package]\nversion = \"0.1.0\"\nrust-version = \"1.95\"\n[dependencies]\na = { version = \"0.1.0\" }\n";
        assert_eq!(with_version(manifest, "0.2.0-rc.1").unwrap(), manifest.replacen("0.1.0", "0.2.0-rc.1", 1));
        for bad in ["", "1.2", "v1.2.3", "1.2.3\"", "1.2.3-", "1.2.x"] {
            assert!(with_version(manifest, bad).is_err(), "{bad}");
        }
        assert!(with_version("[package]\nversion = \"1.0.0\"\n", "1.0.1").is_err());
    }

    #[test]
    fn documents_are_read_as_written() {
        assert_eq!(links("see [a](b.md) and [c](d#e)\n```\n[x](y)\n```"), ["b.md", "d#e"]);
        assert_eq!(proofs("| Tables | yes | `one`, `two` |\ntext `three`"), ["one", "two"]);
        assert!(is_asset("a/b.TTF") && !is_asset("a/b.rs"));
    }
}
