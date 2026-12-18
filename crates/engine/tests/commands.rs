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
fn unlinking_the_end_of_a_story_keeps_the_text_and_can_be_undone() {
    let mut s = session(TemplateKind::BlankLetter);
    let first = new_id(&ok(&mut s, "insert.text_box", &["text=This is one story"]));
    let last = new_id(&ok(&mut s, "insert.text_box", &["text="]));
    let from = format!("id={first}");
    let to = format!("id={last}");
    ok(&mut s, "text.link", &[&from, &format!("to={last}")]);
    ok(&mut s, "text.unlink", &[&to]);
    assert_eq!(ok(&mut s, "text.get", &[&from]), "This is one story");
    assert_eq!(ok(&mut s, "text.get", &[&to]), "");
    assert!(err(&mut s, "text.unlink", &[&to]).contains("no text link"));
    ok(&mut s, "publication.undo", &[]);
    assert_eq!(s.doc.story_head(last.parse().unwrap()).to_string(), first);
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
fn vcard_contacts_are_merge_recipients() {
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("contacts.VCF");
    std::fs::write(
        &list,
        concat!(
            "BEGIN:VCARD\r\nVERSION:2.1\r\nN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:M=C3=BCller;J=C3=BCrgen\r\n",
            "ORG:Print Shop\r\nADR;WORK:;;Gartenweg 12;Berlin;;10115;Germany\r\nEMAIL:j@example.org\r\nEND:VCARD\r\n",
            "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Print Guild\r\nTEL;VALUE=uri:tel:+1-202-555-0100\r\nEND:VCARD\r\n",
        ),
    )
    .unwrap();
    let mut s = session(TemplateKind::BlankLetter);
    let before = s.doc.mail_merge.clone();
    let path = format!("path={}", list.display());
    assert_eq!(ok(&mut s, "merge.load", &[&path])["recipients"], 2);
    assert_eq!(s.doc.mail_merge.value(0, "Email").as_deref(), Some("j@example.org"));
    assert_eq!(s.doc.mail_merge.value(0, "Address Block").as_deref(), Some("Jürgen Müller\nPrint Shop\nGartenweg 12\nBerlin, 10115\nGermany"));
    assert_eq!(s.doc.mail_merge.value(1, "Recipient Name").as_deref(), Some("Print Guild"));
    assert_eq!(s.doc.mail_merge.value(1, "Phone").as_deref(), Some("+1-202-555-0100"));

    let imported = s.doc.mail_merge.clone();
    std::fs::write(&list, "not a contact file").unwrap();
    err(&mut s, "merge.load", &[&path]);
    assert_eq!(s.doc.mail_merge, imported);
    ok(&mut s, "publication.undo", &[]);
    assert_eq!(s.doc.mail_merge, before);
}

#[test]
fn calendar_parts_can_use_different_locales_in_the_same_publication() {
    use pubcraft_core::model::PubObjectKind;

    let mut s = session(TemplateKind::BlankLetter);
    ok(&mut s, "insert.part", &["part=This Month", "locale=fr-FR"]);
    ok(&mut s, "insert.part", &["part=Next Month", "locale=pt-BR"]);
    let days: Vec<_> = s.doc.pages[0]
        .objects
        .iter()
        .filter_map(|obj| match &obj.kind {
            PubObjectKind::Table(t) => Some(&t.cells[0][..2]),
            _ => None,
        })
        .collect();
    assert_eq!(days, [&["lun.", "mar."][..], &["dom.", "seg."][..]]);
    assert!(err(&mut s, "insert.part", &["part=This Month", "locale=und"]).contains("locale"));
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

/// A Publisher file opens, and what becomes of it is saved beside it, never over it.
#[test]
fn publisher_files_open_and_stay_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("words.pub");
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/pub/words.pub")).unwrap();
    std::fs::write(&original, &bytes).unwrap();
    let mut s = session(TemplateKind::BlankLetter);
    ok(&mut s, "publication.open", &[&format!("path={}", original.display()), "discard=true"]);
    assert!(!ok(&mut s, "text.find", &["text=Bold red 20"]).as_array().unwrap().is_empty());
    err(&mut s, "publication.save", &[]);
    assert!(err(&mut s, "publication.save", &[&format!("path={}", original.display()), "overwrite=true"]).contains(".pubx"));
    ok(&mut s, "publication.save", &[&format!("path={}", dir.path().join("words.pubx").display())]);
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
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

#[test]
fn tab_stops_are_written_in_words() {
    let mut s = session(TemplateKind::BlankLetter);
    let id = format!("id={}", new_id(&ok(&mut s, "insert.text_box", &["text=Soup\t4.50"])));
    ok(&mut s, "text.format", &[&id, "tabs=6in right dots, 2in", "on_baselines=true"]);
    let o = s.doc.find_object(id[3..].parse().unwrap()).unwrap();
    let p = pubcraft_core::layout::Story::of_box(pubcraft_core::ops::text_of(o).unwrap()).para_style(0);
    assert_eq!(p.tabs.iter().map(|t| t.at).collect::<Vec<_>>(), [144.0, 432.0]);
    assert!(p.on_baselines && p.tabs[1].leader.glyph() == Some("."));
    for bad in ["tabs=right 2in", "tabs=2in sideways"] {
        assert!(err(&mut s, "text.format", &[&id, bad]).contains("tabs"));
    }
    ok(&mut s, "text.format", &[&id, "tabs=none"]);
}

#[test]
fn lines_are_drawn_and_objects_joined() {
    let mut s = session(TemplateKind::BlankLetter);
    let line = new_id(&ok(&mut s, "insert.path", &["points=1in 1in, 2in 3in, 4in 1in", "smooth=true", "closed=true", "fill=accent1"]));
    assert!((s.doc.find_object(line.parse().unwrap()).unwrap().rect_pt[1] - 72.0).abs() < 20.0);
    let a = new_id(&ok(&mut s, "insert.shape", &["shape=rect", "x=1in", "y=5in", "width=1in", "height=1in"]));
    let b = new_id(&ok(&mut s, "insert.shape", &["shape=ellipse", "x=5in", "y=7in", "width=1in", "height=1in"]));
    let (from, to) = (format!("from={a}"), format!("to={b}"));
    let c = new_id(&ok(&mut s, "insert.connector", &[&from, &to, "from_side=right", "to_side=left", "arrow=true"]));
    let end = |s: &Session| pubcraft_core::outline::ends(s.doc.find_object(c.parse().unwrap()).unwrap()).unwrap()[1];
    assert!((end(&s)[0] - 360.0).abs() < 0.1 && (end(&s)[1] - 540.0).abs() < 0.1, "{:?}", end(&s));
    ok(&mut s, "object.set", &[&format!("id={b}"), "x=6in"]);
    assert!((end(&s)[0] - 432.0).abs() < 0.1, "it follows: {:?}", end(&s));
    assert!(err(&mut s, "insert.connector", &[&from, &format!("to={a}")]).contains("starts at"));
    assert!(err(&mut s, "insert.path", &["points=1in 1in"]).contains("points"));
    assert!(err(&mut s, "insert.path", &["points=1in, 3in"]).contains("points"));
}

#[test]
fn sections_number_their_pages() {
    let mut s = session(TemplateKind::BlankLetter);
    (0..4).for_each(|_| drop(ok(&mut s, "page.add", &[])));
    ok(&mut s, "page.section", &["page=1", "start=1", "style=i"]);
    ok(&mut s, "page.section", &["page=3", "start=1"]);
    assert_eq!(ok(&mut s, "page.section", &["page=5"])["label"], "3", "it counts on");
    let labels = |s: &Session| (0..5).map(|i| s.doc.page_label(i)).collect::<Vec<_>>();
    assert_eq!(labels(&s), ["i", "ii", "1", "2", "3"]);
    assert_eq!(s.doc.sections(), [(0, 2), (2, 2), (4, 1)]);
    ok(&mut s, "page.section", &["page=3", "on=false"]);
    assert_eq!(labels(&s), ["i", "ii", "iii", "iv", "5"]);
}

#[test]
fn a_pdf_can_be_made_for_a_press() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(TemplateKind::EventFlyer);
    let path = |n: &str| format!("path={}", dir.path().join(n).display());
    ok(&mut s, "publication.export", &[&path("a.pdf"), "inks=process-and-spot", "spots=Gold #b48c28, Deep Navy #0a1e6e", "crop_marks=true"]);
    ok(&mut s, "publication.export", &[&path("b.pdf"), "archive=true"]);
    assert!(err(&mut s, "publication.export", &[&path("c.pdf"), "inks=spot"]).contains("spots"));
    assert!(err(&mut s, "publication.export", &[&path("c.pdf"), "inks=spot", "spots=Gold"]).contains("name and a colour"));
    assert!(!dir.path().join("c.pdf").exists());
}

#[test]
fn recipients_get_their_own_pictures_and_messages() {
    let dir = tempfile::tempdir().unwrap();
    let at = |n: &str| dir.path().join(n).display().to_string();
    let mut s = session(TemplateKind::BlankLetter);
    ok(&mut s, "insert.shape", &["shape=star5"]);
    ok(&mut s, "publication.export", &[&format!("path={}", at("ana.png")), "dpi=20"]);
    std::fs::write(at("list.csv"), "First Name,Email,Photo\nAna,ana@example.org,ana.png\nBo,,bo.png\nCy,cy@example.org,\\\\server\\x.png\n").unwrap();
    ok(&mut s, "merge.load", &[&format!("path={}", at("list.csv"))]);
    ok(&mut s, "insert.picture_field", &["field=photo", "x=72", "y=72", "width=100", "height=200"]);
    let got = ok(&mut s, "merge.pictures", &[]);
    assert_eq!(got["pictures"], 1);
    assert_eq!(got["missing"].as_array().unwrap().len(), 2, "{got}");
    // They travel with the publication, but not where the list was.
    let bytes = String::from_utf8(pubcraft_core::store::to_bytes(&s.doc).unwrap()).unwrap();
    assert!(!bytes.contains(&dir.path().display().to_string()));
    std::fs::create_dir(at("out")).unwrap();
    let out = format!("path={}", at("out"));
    let made = ok(&mut s, "publication.mail", &[&out, "merge=true", "subject=Hello <<First Name>>"]);
    assert_eq!((made["files"].as_array().unwrap().len(), made["left_out"].as_array().unwrap().len()), (2, 1));
    assert!(err(&mut s, "publication.mail", &[&out, "merge=true", "subject=Hello"]).contains("already"));
    ok(&mut s, "merge.finish", &[]);
    let frames: Vec<_> = s
        .doc
        .pages
        .iter()
        .flat_map(|p| &p.objects)
        .filter_map(|o| if let pubcraft_core::model::PubObjectKind::Picture(p) = &o.kind { Some((o.rect_pt, p)) } else { None })
        .collect();
    assert_eq!(frames.len(), 3);
    assert!(frames[0].1.image_png.is_some() && frames[1].1.image_png.is_none() && frames.iter().all(|f| f.1.field.is_none()));
    let [x, y, w, h] = frames[0].0;
    assert!(
        (w - 100.0).abs() < 0.1 && (h - 100.0 * 11.0 / 8.5).abs() < 1.0 && (x - 72.0).abs() < 0.1 && y > 72.0,
        "whole, in the middle: {:?}",
        frames[0].0
    );
}

#[test]
fn every_text_option_can_be_scripted() {
    use pubcraft_core::model::*;
    use pubcraft_core::ops::text_of;
    let mut s = session(TemplateKind::BlankLetter);
    let b = new_id(&ok(&mut s, "insert.text_box", &["text=One 1\nTwo 2", "width=300", "height=200"]));
    let id = format!("id={b}");
    ok(
        &mut s,
        "text.format",
        &[&id, "underline_style=dot-dash", "figures=tabular-old-style", "ligatures=all", "style_set=3", "swash=yes", "language=de-DE"],
    );
    ok(&mut s, "text.format", &[&id, "list=upper-roman", "number_end=parens", "number_from=4", "keep_next=yes", "widows=yes", "indent_left=0.5in"]);
    ok(&mut s, "text.format", &[&id, "match=Two", "list=\u{2665}"]);
    ok(&mut s, "text.format", &[&id, "drop_cap=3", "drop_cap_raised=1"]);
    let t = |s: &Session| text_of(s.doc.find_object(b.parse().unwrap()).unwrap()).unwrap().clone();
    let now = t(&s);
    let story = pubcraft_core::layout::Story::of_box(&now);
    let c = story.style_at(0);
    assert!(c.underline && c.swash);
    assert_eq!((c.underline_style, c.figures, c.ligatures, c.style_set), (UnderlineStyle::DotDash, Figures::TabularOldStyle, Ligatures::All, 3));
    assert_eq!(c.lang, "de-DE");
    let (p, q) = (story.para_style(0), story.para_style(1));
    assert_eq!((p.list, p.number_end, p.number_from), (ListKind::Number(NumberStyle::UpperRoman), Some(NumberEnd::Parens), Some(4)));
    assert!(p.keep_next && p.widows && p.indent_left == 36.0);
    assert_eq!(q.list, ListKind::Bullet(BulletStyle::Own('\u{2665}')));
    assert_eq!(now.rich.drop_cap.as_ref().map(|d| (d.lines, d.raised)), Some((3, 1)));
    assert!(err(&mut s, "text.format", &[&id, "list=nonsense"]).contains("disc"));
    assert!(err(&mut s, "text.format", &[&id, "figures=big"]).contains("tabular-lining"));

    let star = new_id(&ok(&mut s, "insert.shape", &["shape=star5", "width=40", "height=40"]));
    ok(&mut s, "object.set", &[&format!("id={star}"), "wrap=through", "wrap_side=largest", "wrap_gaps=1,2,3,4"]);
    let props = s.doc.find_object(star.parse().unwrap()).unwrap().props.clone();
    assert_eq!((props.wrap, props.wrap_side, props.gaps()), (WrapMode::Through, WrapSide::Largest, [1.0, 2.0, 3.0, 4.0]));
    assert!(err(&mut s, "object.set", &[&format!("id={star}"), "wrap_gaps=1,2"]).contains("four"));
    ok(&mut s, "object.into_text", &[&format!("id={star}"), &format!("to={b}"), "before=Two", "place=left"]);
    assert_eq!(t(&s).text.find(OBJECT), Some(6));
    assert!(!ok(&mut s, "publication.text", &[]).as_str().unwrap().contains(OBJECT));
    assert_eq!(ok(&mut s, "object.out_of_text", &[&id])["ids"].as_array().unwrap().len(), 1);
    assert_eq!(t(&s).text, "One 1\nTwo 2");
    assert!(err(&mut s, "object.out_of_text", &[&id]).contains("no object"));
}

#[test]
fn every_look_can_be_scripted() {
    use pubcraft_core::model::*;
    let mut s = session(TemplateKind::BlankLetter);
    let find = |s: &Session, id: &str| s.doc.find_object(id.parse().unwrap()).unwrap().clone();
    let star = new_id(&ok(&mut s, "insert.shape", &["shape=star5", "width=80", "height=80"]));
    let id = format!("id={star}");
    let all = [
        &id,
        "gradient=radial",
        "gradient_from=top-left",
        "color=#ff0000",
        "color2=#0000ff",
        "dash=dash-dot",
        "compound=double",
        "cap=square",
        "join=bevel",
        "shadow=below right",
        "shadow_color=#00800080",
        "glow=#ffff00",
        "glow_size=6",
        "reflection=40",
        "reflection_distance=3",
        "bevel=cool-slant",
        "bevel_size=4",
        "turn=20,-30",
        "depth=24",
        "depth_color=#336699",
    ];
    ok(&mut s, "object.look", &all);
    let o = find(&s, &star);
    let PubObjectKind::Shape(shape) = &o.kind else { panic!("{o:?}") };
    assert!(matches!(&shape.style.fill, Some(FillStyle::Radial { stops, from: [0.0, 0.0] }) if stops[0].color == [255, 0, 0, 255]));
    assert_eq!(shape.style.dash, DashKind::DashDot);
    assert_eq!(o.props.line, LineLook { compound: Compound::Double, cap: LineCap::Square, join: LineJoin::Bevel });
    assert_eq!(o.props.glow, Some(Glow { color: [255, 255, 0, 255], radius: 6.0 }));
    assert_eq!(o.props.reflection_fade.map(|r| (r.size, r.distance)), Some((0.4, 3.0)));
    assert_eq!(o.props.bevel, Some(Bevel { kind: BevelKind::CoolSlant, width: 4.0, height: 4.0 }));
    let solid = o.props.solid.unwrap();
    assert_eq!((solid.turn, solid.depth, solid.color), ([20.0, 330.0], 24.0, Some([0x33, 0x66, 0x99, 255])));
    assert!(o.props.shadow.is_some_and(|s| s.color[1] == 128));

    // What is not named stays, and all of it can be taken away.
    ok(&mut s, "object.look", &[&id, "soft_edge=5"]);
    assert_eq!(find(&s, &star).props.glow, o.props.glow);
    ok(&mut s, "object.look", &[&id, "shadow=none", "glow_size=0", "reflection=0", "bevel=none", "turn=0,0", "depth=0", "soft_edge=0"]);
    let props = find(&s, &star).props;
    assert!(props.shadow.is_none() && props.glow.is_none() && props.reflection == 0.0 && props.bevel.is_none() && props.soft_edge == 0.0);
    assert!(props.solid.is_none(), "{:?}", props.solid);

    // Every name a list gives is taken.
    let names = |s: &mut Session, list: &str| -> Vec<String> {
        let v = ok(s, list, &[]);
        v.as_array().unwrap().iter().map(|v| v.as_str().or(v["name"].as_str()).unwrap().to_owned()).collect()
    };
    for (list, param, count) in
        [("list.patterns", "pattern", 48), ("list.textures", "texture", 24), ("list.shadows", "shadow", 26), ("list.turns", "turn", 14)]
    {
        let all = names(&mut s, list);
        assert!(all.len() >= count, "{list}: {}", all.len());
        for n in all {
            ok(&mut s, "object.look", &[&id, &format!("{param}={n}")]);
        }
    }
    assert!(err(&mut s, "object.look", &[&id, "texture=gold"]).contains("list.textures"));
    assert!(err(&mut s, "object.look", &[&id, "turn=left"]).contains("list.turns"));
    assert!(err(&mut s, "object.look", &[&id, "gradient=spiral"]).contains("rectangular"));

    let line = new_id(&ok(&mut s, "insert.shape", &["shape=line", "width=80", "height=1"]));
    ok(&mut s, "object.look", &[&format!("id={line}"), "arrow_end=stealth", "arrow_size=large", "arrow_start=oval"]);
    let o = find(&s, &line);
    let PubObjectKind::Shape(shape) = &o.kind else { panic!("{o:?}") };
    assert_eq!((shape.style.arrow_start, shape.style.arrow_end), (ArrowHead::Oval, ArrowHead::Stealth));
    assert_eq!(shape.style.end_size.length, Extent::Large);

    let b = new_id(&ok(&mut s, "insert.text_box", &["text=One Two", "width=300", "height=200"]));
    let id = format!("id={b}");
    ok(&mut s, "object.look", &[&id, "texture=Oak", "border_art=heart", "border_size=20"]);
    let o = find(&s, &b);
    assert!(matches!(o.props.fill, Some(FillStyle::Picture { .. })));
    assert_eq!(o.props.border_art.map(|b| (b.shape, b.size)), Some(("heart".to_owned(), 20.0)));
    ok(&mut s, "object.look", &[&id, "border_art=artDeco", "border_size=16"]);
    assert_eq!(find(&s, &b).props.border_art.map(|b| (b.shape, b.size)), Some(("artDeco".to_owned(), 16.0)));
    ok(
        &mut s,
        "text.format",
        &[&id, "match=Two", "outline=#0000ff", "outline_width=1.5", "glow=#ff0000", "shadow=hard", "reflection=50", "bevel_size=1"],
    );
    let words = pubcraft_core::ops::text_of(&find(&s, &b)).unwrap().clone();
    let story = pubcraft_core::layout::Story::of_box(&words);
    assert!(story.style_at(0).look.is_none());
    let look = story.style_at(5).look.clone().unwrap();
    assert_eq!(look.outline, Some(([0, 0, 255, 255], 1.5)));
    assert!(look.glow.is_some() && look.shadow.is_some() && look.reflection.is_some() && look.bevel.is_some());
    ok(&mut s, "text.format", &[&id, "match=Two", "plain=yes"]);
    let words = pubcraft_core::ops::text_of(&find(&s, &b)).unwrap().clone();
    assert!(pubcraft_core::layout::Story::of_box(&words).style_at(5).look.as_deref().is_none_or(TextLook::is_plain));
}

#[test]
fn a_pdf_can_be_locked() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(TemplateKind::BlankLetter);
    let path = format!("path={}", dir.path().join("locked.pdf").display());
    assert!(err(&mut s, "publication.export", &[&path, "password=a", "archive=yes"]).contains("password"));
    assert!(err(&mut s, "publication.export", &[&path, "password=a", "allow_copying=no"]).contains("change_password"));
    ok(&mut s, "publication.export", &[&path, "password=a", "change_password=b", "allow_copying=no"]);
    let pdf = std::fs::read(dir.path().join("locked.pdf")).unwrap();
    assert!(pdf.windows(8).any(|w| w == b"/Encrypt"));
}

#[test]
fn a_picture_can_go_behind_the_page() {
    use pubcraft_core::model::*;
    let dir = std::env::temp_dir().join(format!("pubcraft-behind-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("dot.bmp");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255])).save(&file).unwrap();
    let picture = format!("picture={}", file.display());
    let mut s = session(TemplateKind::BlankLetter);
    ok(&mut s, "page.background", &[&picture, "transparency=25"]);
    let shown = |s: &Session| s.doc.pages[0].background_fill.clone();
    assert!(matches!(shown(&s), Some(FillStyle::Picture { tile: false, cover: true, opacity: 0.75, .. })));
    ok(&mut s, "page.background", &[&picture, "fit=tile"]);
    assert!(matches!(shown(&s), Some(FillStyle::Picture { tile: true, .. })));
    ok(&mut s, "page.background", &["texture=oak"]);
    ok(&mut s, "page.background", &["color=#ff0000"]);
    assert_eq!((shown(&s), s.doc.pages[0].background), (None, PageBackground::Solid([255, 0, 0, 255])));
    ok(&mut s, "page.background", &[&picture, "master=true"]);
    assert!(s.doc.masters[0].background_fill.is_some());
    assert!(err(&mut s, "page.background", &[&picture, "fit=sideways"]).contains("stretch"));

    // The picture of an object, as it was cut.
    let id = new_id(&ok(&mut s, "insert.picture", &[&format!("path={}", file.display())]));
    s.select(vec![id.parse().unwrap()]);
    s.each(|o| {
        if let PubObjectKind::Picture(p) = &mut o.kind {
            p.edit.crop = [0.5, 0.0, 0.0, 0.0];
        }
    });
    assert!(s.picture_to_background(false));
    let Some(FillStyle::Picture { image, .. }) = shown(&s) else { panic!("no picture") };
    assert_eq!(pubcraft_core::picture::decode(&image).unwrap().dimensions(), (4, 8));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn calendar_templates_accept_locale_and_default_to_english() {
    use pubcraft_core::blocks::calendar_table;
    use pubcraft_core::model::{BuildingBlockKind, PubObjectKind};

    let grid = |s: &Session| {
        s.doc.pages[0]
            .objects
            .iter()
            .find_map(|o| match &o.kind {
                PubObjectKind::BuildingBlock(b) if matches!(b.block_kind, BuildingBlockKind::MonthlyCalendar { .. }) => {
                    Some((b.title.clone(), calendar_table(2026, 12, b)))
                }
                _ => None,
            })
            .expect("calendar block")
    };

    let mut s = session(TemplateKind::BlankLetter);
    ok(&mut s, "publication.new", &["template=calendar-poster"]);
    let (title, table) = grid(&s);
    assert_eq!(title, "December 2026");
    assert_eq!(table.cells[0], ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
    assert_eq!(table.cells[1], ["", "", "1", "2", "3", "4", "5"]);

    ok(&mut s, "publication.new", &["template=calendar-poster", "discard=true", "locale=de-DE"]);
    let (title, table) = grid(&s);
    assert_eq!(title, "Dezember 2026");
    assert_eq!(table.cells[0], ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"]);
    assert_eq!(table.cells[1], ["", "1", "2", "3", "4", "5", "6"]);

    ok(&mut s, "design.template", &["template=calendar-poster", "locale=fr-FR"]);
    let (title, table) = grid(&s);
    assert_eq!(title, "décembre 2026");
    assert_eq!(table.cells[0], ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."]);
    assert_eq!(table.cells[1], ["", "1", "2", "3", "4", "5", "6"]);

    assert!(err(&mut s, "publication.new", &["template=calendar-poster", "discard=true", "locale=und"]).contains("locale"));
}
