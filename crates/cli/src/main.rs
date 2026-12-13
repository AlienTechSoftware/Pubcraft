//! `pubcraft-cli`: the commands of `pubcraft-engine` from a terminal or a script.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use pubcraft_core::model::{Publication, TemplateKind};
use pubcraft_core::session::Session;
use pubcraft_engine::{Args, COMMANDS, Effect, find, run};
use pubcraft_mcp::{Backend, Headless, Remote, serve};
use serde_json::{Value, json};

const HELP: &str = "\
pubcraft-cli: make, change, check and export publications without a window

  pubcraft-cli commands [COMMAND]            every command, or one with its parameters
  pubcraft-cli new TEMPLATE FILE             a publication from a template (`list.templates`)
  pubcraft-cli info FILE                     title, size, colours, fonts
  pubcraft-cli outline FILE                  pages and objects with their ids, as JSON
  pubcraft-cli check FILE                    the Design Checker; fails when it finds a warning
  pubcraft-cli export FILE OUT [NAME=VALUE]  pdf, png, jpg, html, docx, rtf, txt, zip, by OUT's ending
  pubcraft-cli run FILE COMMAND [NAME=VALUE] [+ COMMAND ...] [--save | --save-as OUT [--overwrite]]
                                             run commands one after another
  pubcraft-cli script FILE [--save | --save-as OUT [--overwrite]]
                                             run commands from standard input, one JSON object to a line:
                                             {\"command\": \"page.add\", \"params\": {\"name\": \"Back\"}}
  pubcraft-cli mcp [FILE]                    MCP server for an assistant, on standard input and output
  pubcraft-cli mcp --connect PORT            the same for a window started with `pubcraft --control PORT`
  pubcraft-cli window PORT METHOD [NAME=VALUE]
                                             ask that window something, such as ui.inspect

FILE may be - for a blank page. Parameters that hold line breaks or tabs take \\n and \\t.
The commands are described in docs/commands.md.";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match act(&words.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("pubcraft-cli: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Write to standard output; a reader that has had enough, as `head` does, ends the program quietly.
fn say(text: &str) {
    if writeln!(std::io::stdout(), "{text}").is_err() {
        std::process::exit(0);
    }
}

fn show(v: &Value) {
    match v {
        Value::Null => {}
        Value::String(s) => say(s),
        Value::Array(list) if list.iter().all(Value::is_string) => list.iter().filter_map(Value::as_str).for_each(say),
        v => say(&serde_json::to_string_pretty(v).unwrap_or_default()),
    }
}

fn open(file: &str) -> Result<Session, String> {
    if file == "-" {
        return Ok(Session::new(Publication::from_template(TemplateKind::BlankLetter)));
    }
    let mut s = Session::new(Publication::from_template(TemplateKind::BlankLetter));
    run(&mut s, "publication.open", &Args::new().with("path", file))?;
    Ok(s)
}

/// `name=value` words, with `\n` and `\t` as a shell cannot easily write them.
fn args(words: &[&str]) -> Result<Args, String> {
    let plain: Vec<String> = words.iter().map(|w| if w.starts_with("path=") { (*w).to_owned() } else { unescape(w) }).collect();
    Args::from_words(plain.iter().map(String::as_str))
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(o) => out.extend(['\\', o]),
                None => out.push('\\'),
            },
            c => out.push(c),
        }
    }
    out
}

/// What to do with the changes: `--save`, `--save-as OUT` or nothing. Takes the words away.
fn saving<'a>(words: &mut Vec<&'a str>) -> Result<Option<Option<&'a str>>, String> {
    if let Some(i) = words.iter().position(|w| *w == "--save-as") {
        let out = *words.get(i + 1).ok_or("--save-as needs a file")?;
        words.drain(i..=i + 1);
        return Ok(Some(Some(out)));
    }
    let i = words.iter().position(|w| *w == "--save");
    Ok(i.map(|i| {
        words.remove(i);
        None
    }))
}

fn finish(s: &mut Session, save: Option<Option<&str>>, overwrite: bool) -> Result<ExitCode, String> {
    match save {
        Some(to) => {
            let a = to.map_or_else(Args::new, |p| Args::new().with("path", p));
            run(s, "publication.save", &if overwrite { a.with("overwrite", true) } else { a })?;
        }
        None if s.doc.dirty => eprintln!("pubcraft-cli: the changes were not saved; add --save or --save-as FILE to keep them"),
        None => {}
    }
    Ok(ExitCode::SUCCESS)
}

fn describe(id: &str) -> Result<(), String> {
    let c = find(id).ok_or_else(|| format!("there is no command called {id}"))?;
    say(&format!("{}: {} ({})", c.id, c.about, c.effect.label()));
    for p in c.params {
        say(&format!("  {:<14} {}{}. {}", p.name, p.kind.label(), if p.required { ", required" } else { "" }, p.about));
    }
    Ok(())
}

fn act(words: &[&str]) -> Result<ExitCode, String> {
    let ok = Ok(ExitCode::SUCCESS);
    match words {
        [] | ["help" | "--help" | "-h", ..] => {
            say(HELP);
            ok
        }
        ["--version" | "-V"] => {
            say(concat!("pubcraft-cli ", env!("CARGO_PKG_VERSION")));
            ok
        }
        ["commands"] => {
            COMMANDS.iter().for_each(|c| say(&format!("{:<24} {}", c.id, c.about)));
            ok
        }
        ["commands", id] => describe(id).map(|()| ExitCode::SUCCESS),
        ["new", template, file] => {
            let mut s = open("-")?;
            run(&mut s, "publication.new", &Args::new().with("template", template))?;
            run(&mut s, "publication.save", &Args::new().with("path", file))?;
            ok
        }
        ["info", file] => open(file).and_then(|mut s| run(&mut s, "publication.info", &Args::new())).map(|v| {
            show(&v);
            ExitCode::SUCCESS
        }),
        ["outline", file] => open(file).and_then(|mut s| run(&mut s, "publication.outline", &Args::new())).map(|v| {
            show(&v);
            ExitCode::SUCCESS
        }),
        ["check", file] => {
            let found = open(file).and_then(|mut s| run(&mut s, "publication.check", &Args::new()))?;
            let list = found.as_array().cloned().unwrap_or_default();
            for f in &list {
                let w = |k: &str| f[k].as_str().unwrap_or_default().to_owned();
                say(&format!("page {}: {}: {}. {}", f["page"], w("kind"), w("title"), w("detail")));
            }
            Ok(if list.iter().any(|f| f["kind"] == "warning") { ExitCode::FAILURE } else { ExitCode::SUCCESS })
        }
        ["export", file, out, rest @ ..] => {
            let mut s = open(file)?;
            let done = run(&mut s, "publication.export", &args(rest)?.with("path", out))?;
            show(&done["files"]);
            ok
        }
        ["run", file, rest @ ..] => {
            let mut rest = rest.to_vec();
            let overwrite = rest.contains(&"--overwrite");
            rest.retain(|w| *w != "--overwrite");
            let save = saving(&mut rest)?;
            let mut s = open(file)?;
            for part in rest.split(|w| *w == "+") {
                let (id, words) = part.split_first().ok_or("name a command to run; `commands` lists them")?;
                show(&run(&mut s, id, &args(words)?).map_err(|e| format!("{id}: {e}"))?);
            }
            finish(&mut s, save, overwrite)
        }
        ["script", file, rest @ ..] => {
            let mut rest = rest.to_vec();
            let overwrite = rest.contains(&"--overwrite");
            rest.retain(|w| *w != "--overwrite");
            let save = saving(&mut rest)?;
            if let Some(w) = rest.first() {
                return Err(format!("{w} is not understood; see `pubcraft-cli help`"));
            }
            let mut s = open(file)?;
            for (i, line) in std::io::stdin().lock().lines().enumerate() {
                let line = line.map_err(|e| e.to_string())?;
                if line.trim().is_empty() {
                    continue;
                }
                let at = |e: String| format!("line {}: {e}", i + 1);
                let v: Value = serde_json::from_str(&line).map_err(|e| at(e.to_string()))?;
                let id = v["command"].as_str().ok_or_else(|| at("command is missing".into()))?;
                let a = Args::from_json(&v["params"]).map_err(at)?;
                // One answer to a line, so that the output can be read the same way.
                say(&run(&mut s, id, &a).map_err(at)?.to_string());
            }
            finish(&mut s, save, overwrite)
        }
        ["mcp", "--connect", port] => talk(&mut Remote::connect(number(port)?)?),
        ["mcp"] => talk(&mut Headless(open("-")?)),
        ["mcp", file] => talk(&mut Headless(open(file)?)),
        ["window", port, method, rest @ ..] => {
            let given = args(rest)?;
            let mut w = Remote::connect(number(port)?)?;
            let params = given.to_json();
            // A command's id is enough: `window 5000 page.add name=Back`.
            let out = match find(method) {
                Some(c) => w.call("engine.execute", &json!({ "command": c.id, "params": params })),
                None => w.call(method, &params),
            }?;
            show(&out);
            ok
        }
        [w, ..] => Err(match find(w) {
            Some(c) => {
                let file = if c.effect == Effect::Reads && c.id.starts_with("list.") { "-" } else { "FILE" };
                format!("to run that command: pubcraft-cli run {file} {w}")
            }
            None => format!("{} is not understood; see `pubcraft-cli help`", words.join(" ")),
        }),
    }
}

fn number(port: &str) -> Result<u16, String> {
    port.parse().map_err(|_| format!("{port} is not a port"))
}

fn talk(b: &mut dyn Backend) -> Result<ExitCode, String> {
    serve(b, std::io::stdin().lock(), std::io::stdout().lock()).map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks_and_tabs_can_be_written() {
        assert_eq!(unescape(r"a\tb\nc\\n\d\"), "a\tb\nc\\n\\d\\");
        // A Windows path keeps its backslashes.
        assert_eq!(args(&[r"path=C:\new\table.csv"]).unwrap().get("path"), Some(r"C:\new\table.csv"));
    }

    #[test]
    fn saving_is_asked_for_in_so_many_words() {
        let mut w = vec!["page.add", "--save-as", "b.pubx"];
        assert_eq!(saving(&mut w), Ok(Some(Some("b.pubx"))));
        assert_eq!(w, ["page.add"]);
        assert_eq!(saving(&mut vec!["page.add", "--save"]), Ok(Some(None)));
        assert_eq!(saving(&mut vec!["page.add"]), Ok(None));
        assert!(saving(&mut vec!["--save-as"]).is_err());
    }
}
