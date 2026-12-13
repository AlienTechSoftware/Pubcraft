//! The commands as a script uses them.

use pubcraft_core::model::{Publication, TemplateKind};
use pubcraft_core::session::Session;
use pubcraft_engine::{Args, COMMANDS, Effect, find, markdown, run};
use serde_json::Value;

fn session(k: TemplateKind) -> Session {
    Session::new(Publication::from_template(k))
}

fn ok(s: &mut Session, id: &str, words: &[&str]) -> Value {
    run(s, id, &Args::from_words(words.iter().copied()).unwrap()).unwrap_or_else(|e| panic!("{id} {words:?}: {e}"))
}

fn err(s: &mut Session, id: &str, words: &[&str]) -> String {
    run(s, id, &Args::from_words(words.iter().copied()).unwrap()).expect_err(&format!("{id} {words:?} should fail"))
}

fn new_id(v: &Value) -> String {
    v["id"].as_u64().unwrap().to_string()
}

/// `docs/commands.md` says what the program does. `UPDATE_DOCS=1` writes it again.
#[test]
fn the_commands_document_is_up_to_date() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/commands.md");
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(path, markdown()).unwrap();
    }
    let have = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
    assert!(have == markdown(), "docs/commands.md is out of date: run UPDATE_DOCS=1 cargo test -p pubcraft-engine");
}

#[test]
fn ids_are_unique_grouped_and_described() {
    let mut groups: Vec<&str> = Vec::new();
    for (i, c) in COMMANDS.iter().enumerate() {
        assert!(COMMANDS[..i].iter().all(|o| o.id != c.id), "{} is there twice", c.id);
        assert!(!c.about.is_empty() && !c.about.ends_with('.'), "{}", c.id);
        let g = c.id.split('.').next().unwrap();
        if groups.last() != Some(&g) {
            assert!(!groups.contains(&g), "{} is away from its group", c.id);
            groups.push(g);
        }
        for (i, p) in c.params.iter().enumerate() {
            assert!(c.params[..i].iter().all(|o| o.name != p.name), "{} has {} twice", c.id, p.name);
            assert!(!p.about.contains('|'), "{} {} would break its table", c.id, p.name);
        }
    }
}

/// Every command with junk in every parameter gives an error or an answer, never a crash, and one
/// that only reads leaves the publication as it was.
#[test]
fn no_command_crashes_on_junk() {
    for junk in ["", "0", "1", "-1", "99999999999999999999", "NaN", "x", "\u{1f600}", "a\tb\nc", "1e9in", "true", "#12345g"] {
        for c in COMMANDS.iter().filter(|c| c.effect != Effect::Writes) {
            let mut s = session(TemplateKind::Newsletter);
            let before = s.doc.clone();
            let args = c.params.iter().fold(Args::new(), |a, p| a.with(p.name, junk));
            let result = run(&mut s, c.id, &args);
            if c.effect == Effect::Reads {
                let mut now = s.doc.clone();
                (now.active_page, now.editing_master) = (before.active_page, before.editing_master);
                assert!(now == before, "{} changed the publication", c.id);
            }
            if result.is_err() && c.effect == Effect::Changes {
                assert!(!s.doc.dirty, "{} failed with {junk:?} but left changes", c.id);
            }
        }
    }
}

#[test]
fn unknown_commands_and_parameters_are_refused() {
    let mut s = session(TemplateKind::BlankLetter);
    assert!(err(&mut s, "page.fold", &[]).contains("page.fold"));
    assert!(err(&mut s, "page.rename", &["nam=x"]).contains("nam"));
    assert!(err(&mut s, "page.rename", &[]).contains("name is missing"));
}

#[test]
fn a_flyer_made_by_commands_alone() {
    let mut s = Session::new(Publication::from_template(TemplateKind::BlankLetter));
    ok(&mut s, "page.setup", &["size=a5", "margins=10mm"]);
    ok(&mut s, "design.colors", &["scheme=aqua"]);
    let title = ok(&mut s, "insert.text_box", &["x=0.5in", "y=36", "width=300", "height=50", "text=Summer Fair", "size=32", "color=primary"]);
    let id = new_id(&title);
    ok(&mut s, "text.format", &[&format!("id={id}"), "bold=true", "align=center"]);
    ok(&mut s, "text.format", &[&format!("id={id}"), "match=Fair", "italic=true"]);
    let star = new_id(&ok(&mut s, "insert.shape", &["shape=star5", "x=40", "y=200", "width=80", "height=80", "fill=#ff0000", "text=New!"]));
    let table = ok(&mut s, "insert.table", &["y=300", "cells=Time\tWhat\n10:00\tOpening\n12:00\tLunch", "design=grid"]);
    let got = ok(&mut s, "table.get", &[&format!("id={}", new_id(&table))]);
    assert_eq!(got[1][1], "Opening");

    let o = ok(&mut s, "object.get", &[&format!("id={id}")]);
    assert_eq!((o["x"].as_f64(), o["y"].as_f64(), o["width"].as_f64()), (Some(36.0), Some(36.0), Some(300.0)));
    let o = ok(&mut s, "object.get", &[&format!("id={star}")]);
    assert_eq!((o["fill"].as_str(), o["text"].as_str()), (Some("#ff0000"), Some("New!")));
    ok(&mut s, "object.set", &[&format!("id={star}"), "x=100", "rotation=-15", "link=https://example.org", "wrap=tight"]);
    let o = ok(&mut s, "object.get", &[&format!("id={star}")]);
    assert_eq!((o["x"].as_f64(), o["rotation"].as_f64(), o["width"].as_f64()), (Some(100.0), Some(345.0), Some(80.0)));

    assert_eq!(ok(&mut s, "text.replace", &["text=summer", "with=Winter"])["replaced"], 1);
    assert_eq!(ok(&mut s, "text.get", &[&format!("id={id}")]), "Winter Fair");
    ok(&mut s, "publication.undo", &[]);
    assert_eq!(ok(&mut s, "text.get", &[&format!("id={id}")]), "Summer Fair");
    let png = ok(&mut s, "page.picture", &["dpi=36"]);
    assert!(png["png"].as_str().unwrap().starts_with("iVBOR"));
}

#[test]
fn pages_come_and_go() {
    let mut s = session(TemplateKind::BlankLetter);
    assert_eq!(ok(&mut s, "page.add", &["name=Back"])["page"], 2);
    ok(&mut s, "page.move", &["page=2", "to=1"]);
    assert_eq!(s.doc.pages[0].name, "Back");
    ok(&mut s, "page.delete", &["page=1"]);
    assert!(err(&mut s, "page.delete", &["page=1"]).contains("at least one"));
    assert!(err(&mut s, "page.show", &["page=2"]).contains("has 1"));
}

#[test]
fn a_mail_merge_from_a_list_to_a_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("people.csv");
    std::fs::write(&list, "First Name,Last Name,City\nAda,King,London\nAlan,Turing,Wilmslow\nGrace,Hopper,Arlington\n").unwrap();
    let mut s = session(TemplateKind::BlankLetter);
    let id = new_id(&ok(&mut s, "insert.text_box", &["text=Dear <<First Name>>"]));
    // Templates come with a few made-up recipients to look at.
    assert_eq!(ok(&mut s, "merge.filter", &["field=First Name", "rule=is", "value=nobody"])["included"], 0);
    assert!(err(&mut s, "merge.finish", &[]).contains("recipients"));
    assert_eq!(ok(&mut s, "merge.load", &[&format!("path={}", list.display())])["recipients"], 3);
    assert_eq!(ok(&mut s, "merge.filter", &["field=city", "rule=is-not", "value=London"])["included"], 2);
    let pdf = dir.path().join("letters.pdf");
    let out = format!("path={}", pdf.display());
    ok(&mut s, "publication.export", &[&out, "merge=true"]);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
    assert_eq!(ok(&mut s, "merge.finish", &[])["pages"], 2);
    assert!(s.doc.find_object(id.parse().unwrap()).is_none(), "the filled-in copies are objects of their own");
    assert_eq!(ok(&mut s, "text.find", &["text=Dear Grace"]).as_array().unwrap().len(), 1);
}

#[test]
fn files_are_not_written_over_unasked() {
    let dir = tempfile::tempdir().unwrap();
    let file = |n: &str| format!("path={}", dir.path().join(n).display());
    let mut s = session(TemplateKind::TriFoldBrochure);
    ok(&mut s, "publication.save", &[&file("a.pubx")]);
    ok(&mut s, "publication.save", &[]);
    for name in ["a.pdf", "a.html", "a.docx", "a.rtf", "a.txt", "a.zip", "copy.pubx"] {
        ok(&mut s, "publication.export", &[&file(name)]);
        assert!(err(&mut s, "publication.export", &[&file(name)]).contains("overwrite"));
        ok(&mut s, "publication.export", &[&file(name), "overwrite=true"]);
    }
    let pictures = ok(&mut s, "publication.export", &[&file("p.png"), "dpi=20"]);
    assert_eq!(pictures["files"].as_array().unwrap().len(), 2);
    assert!(dir.path().join("p 2.png").is_file());
    assert_eq!(ok(&mut s, "publication.export", &[&file("one.jpg"), "dpi=20", "pages=2"])["files"].as_array().unwrap().len(), 1);
    assert!(err(&mut s, "publication.export", &[&file("a.pub")]).contains(".pub"));
    assert!(err(&mut s, "publication.export", &[&file("a.xyz")]).contains("must end in"));

    ok(&mut s, "page.add", &[]);
    assert!(err(&mut s, "publication.open", &[&file("a.pubx")]).contains("unsaved"));
    ok(&mut s, "publication.open", &[&file("a.pubx"), "discard=true"]);
    assert_eq!(s.doc.pages.len(), 2);
}

/// What the lists offer is what the commands take.
#[test]
fn everything_listed_can_be_used() {
    let names = |s: &mut Session, id: &str| -> Vec<String> {
        let v = ok(s, id, &[]);
        v.as_array().unwrap().iter().map(|e| e["name"].as_str().or(e.as_str()).unwrap().to_owned()).collect()
    };
    let mut s = session(TemplateKind::BlankLetter);
    let text = new_id(&ok(&mut s, "insert.text_box", &["text=Words"]));
    for (list, command, key) in [
        ("list.colors", "design.colors", "scheme"),
        ("list.fonts", "design.fonts", "scheme"),
        ("list.sizes", "page.setup", "size"),
        ("list.parts", "insert.part", "part"),
        ("list.shapes", "insert.shape", "shape"),
    ] {
        let all = names(&mut s, list);
        assert!(all.len() > 8, "{list}");
        for n in all {
            ok(&mut s, command, &[&format!("{key}={n}")]);
        }
    }
    for n in names(&mut s, "list.styles") {
        ok(&mut s, "text.style", &[&format!("id={text}"), &format!("style={n}")]);
    }
    for n in names(&mut s, "list.templates") {
        ok(&mut s, "publication.new", &[&format!("template={n}"), "discard=true"]);
    }
    assert!(find("list.templates").is_some());
}

#[test]
fn the_checker_reports_and_repairs() {
    let mut s = session(TemplateKind::BlankLetter);
    let words = "Too much to say. ".repeat(60);
    ok(&mut s, "insert.text_box", &["width=100", "height=40", &format!("text={words}")]);
    let found = ok(&mut s, "publication.check", &[]);
    assert!(found.as_array().unwrap().iter().any(|f| f["kind"] == "warning"), "{found}");
    let outline = ok(&mut s, "publication.outline", &[]);
    let o = &outline["pages"][0]["objects"][0];
    assert!(o["does_not_fit"].as_u64().unwrap() > 0 && o["characters"].as_u64().unwrap() > 200);
    assert_eq!(ok(&mut s, "publication.fix", &[])["left"], 0);
}
