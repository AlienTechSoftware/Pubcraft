//! The whole window, run without one: every ribbon tab, button and menu, every command, every
//! File page. Catches panics, icons nobody drew and characters the interface font cannot show.

use egui::accesskit::Role;
use egui::os::OperatingSystem;
use egui::{Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, pos2, vec2};

use crate::app::{App, Startup};
use crate::backstage::BackstageTab;
use crate::commands::COMMANDS;
use crate::ribbon::Tab;

struct Window {
    ctx: egui::Context,
    app: App,
    time: f64,
    size: egui::Vec2,
}

impl Window {
    /// Opened for a picture, so that it neither reads nor writes anything of the user's.
    fn new(scene: &str) -> Self {
        Self::on(OperatingSystem::Nix, scene)
    }

    /// As on `os`, whichever this is: a Mac has other keys.
    fn on(os: OperatingSystem, scene: &str) -> Self {
        let ctx = egui::Context::default();
        ctx.set_os(os);
        egui_extras::install_image_loaders(&ctx);
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, Startup { file: None, screenshot: Some("unused.png".into()), scene: Some(scene.into()), control: None });
        app.startup.screenshot = None;
        let mut w = Self { ctx, app, time: 0.0, size: vec2(1360.0, 860.0) };
        w.frames(3);
        w
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 0.1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            focused: true,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        for s in &out.shapes {
            self.check_letters(&s.shape);
        }
        out
    }

    fn frames(&mut self, n: usize) -> FullOutput {
        let mut out = self.frame(Vec::new());
        for _ in 1..n {
            out = self.frame(Vec::new());
        }
        out
    }

    fn check_letters(&self, s: &Shape) {
        // The signs on a Mac's keys come from a font only a Mac has; `theme` tests them there.
        let lent = |c: char| self.ctx.os().is_mac() && cfg!(not(target_os = "macos")) && ('\u{21d0}'..'\u{2400}').contains(&c);
        match s {
            Shape::Vec(all) => all.iter().for_each(|s| self.check_letters(s)),
            Shape::Text(t) => {
                let job = &t.galley.job;
                for part in &job.sections {
                    for c in job.text[part.byte_range.start.0..part.byte_range.end.0].chars().filter(|c| !c.is_whitespace() && !lent(*c)) {
                        let has = self.ctx.fonts_mut(|f| f.has_glyph(&part.format.font_id, c));
                        assert!(has, "the interface font has no {c:?} (in {:?})", job.text);
                    }
                }
            }
            _ => {}
        }
    }

    /// Press and release, with `modifiers` held meanwhile.
    fn key(&mut self, key: egui::Key, modifiers: Modifiers) {
        let press = |pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers };
        self.frame(vec![Event::ModifiersChanged(modifiers), press(true)]);
        self.frame(vec![press(false), Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// What its shortcuts are pressed with.
    fn cmd(&self) -> Modifiers {
        if self.ctx.os().is_mac() { Modifiers::COMMAND | Modifiers::MAC_CMD } else { Modifiers::COMMAND | Modifiers::CTRL }
    }

    fn click(&mut self, at: Pos2) -> FullOutput {
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        self.frames(2)
    }

    /// The middle of every button above `bottom`.
    fn buttons(&mut self, bottom: f32) -> Vec<(String, Pos2)> {
        let out = self.frames(2);
        let tree = out.platform_output.accesskit_update.expect("accessibility is on");
        let mut all = Vec::new();
        for (_, n) in &tree.nodes {
            if !matches!(n.role(), Role::Button | Role::CheckBox) || n.is_disabled() {
                continue;
            }
            if let Some(b) = n.bounds() {
                let at = pos2((b.x0 + b.x1) as f32 * 0.5, (b.y0 + b.y1) as f32 * 0.5);
                if at.y > 56.0 && at.y < bottom {
                    all.push((n.label().or_else(|| n.value()).unwrap_or_default().to_owned(), at));
                }
            }
        }
        all
    }
}

const SYSTEMS: [OperatingSystem; 2] = [OperatingSystem::Nix, OperatingSystem::Mac];

/// One of everything, so that every contextual tab shows.
fn everything() -> Window {
    let mut w = Window::new("template=newsletter");
    let art = w.app.s.doc.new_word_art("Hello", 0);
    w.app.s.doc.pages[0].objects.push(art);
    w
}

#[test]
fn every_tab_draws_for_every_kind_of_object() {
    let mut w = everything();
    let ids: Vec<u64> = w.app.s.doc.pages[0].objects.iter().map(|o| o.id).collect();
    for id in ids {
        for edit in [false, true] {
            w.app.s.stop_editing();
            w.app.s.select(vec![id]);
            if edit {
                w.app.s.start_editing(id, None);
            }
            for tab in Tab::ALL {
                w.app.tab = tab;
                w.frames(2);
            }
        }
    }
}

#[test]
fn every_ribbon_button_can_be_pressed() {
    let kinds = everything().app.s.doc.pages[0].objects.len();
    for tab in Tab::ALL {
        for pick in 0..kinds {
            let contextual = matches!(tab, Tab::Shape | Tab::Picture | Tab::TextBox | Tab::TableDesign | Tab::TableLayout | Tab::WordArt);
            if !contextual && pick > 0 {
                continue;
            }
            let start = |tab: Tab| {
                let mut w = everything();
                let id = w.app.s.doc.pages[0].objects[pick].id;
                w.app.s.select(vec![id]);
                if tab == Tab::Master {
                    w.app.run(crate::commands::MASTER);
                }
                w.app.tab = tab;
                w.frames(2);
                w
            };
            let mut w = start(tab);
            if w.app.tab != tab {
                continue;
            }
            let count = w.buttons(140.0).len();
            for i in 0..count {
                let mut w = start(tab);
                let Some((_, at)) = w.buttons(140.0).get(i).cloned() else { continue };
                w.click(at);
            }
            if contextual {
                break;
            }
        }
    }
}

#[test]
fn every_command_runs_and_can_be_undone() {
    for select in [false, true] {
        for (id, ..) in COMMANDS {
            let mut w = everything();
            if select {
                let id = w.app.s.doc.pages[0].objects[1].id;
                w.app.s.select(vec![id]);
            }
            let before = pubcraft_core::store::to_bytes(&w.app.s.doc).unwrap();
            w.app.run(id);
            w.frames(3);
            let steps = w.app.s.undo_label().is_some();
            while w.app.s.undo_label().is_some() {
                w.app.s.undo();
            }
            if steps {
                assert!(pubcraft_core::store::to_bytes(&w.app.s.doc).unwrap() == before, "undoing {id} does not bring everything back");
            }
        }
    }
}

#[test]
fn every_file_page_draws_in_every_theme() {
    for theme in crate::theme::AppTheme::ALL {
        let mut w = everything();
        w.app.prefs.theme = theme;
        for page in BackstageTab::ALL {
            w.app.backstage = Some(page);
            w.frames(2);
        }
        w.app.backstage = None;
        for task in [crate::panes::TaskPane::Graphics, crate::panes::TaskPane::Checker] {
            w.app.task = Some(task);
            w.frames(8);
        }
    }
}

#[test]
fn the_smallest_window_still_works() {
    let mut w = everything();
    w.size = vec2(900.0, 600.0);
    for tab in Tab::ALL {
        w.app.tab = tab;
        w.frames(2);
    }
}

#[test]
fn typing_lands_in_the_text() {
    for os in SYSTEMS {
        let mut w = Window::on(os, "template=blank");
        let o = w.app.s.doc.new_text_box([72.0, 72.0, 300.0, 200.0]);
        let id = w.app.s.add_at("Text Box", o);
        w.app.s.start_editing(id, None);
        w.frames(2);
        w.frame(vec![Event::Text("Hello".into())]);
        w.frame(vec![Event::Text(" there".into())]);
        let text = |w: &Window| pubcraft_core::ops::text_of(w.app.s.doc.objects().iter().find(|o| o.id == id).unwrap()).unwrap().text.clone();
        assert_eq!(text(&w), "Hello there");
        w.key(egui::Key::Backspace, Modifiers::NONE);
        assert_eq!(text(&w), "Hello ther");
        let ctrl = w.cmd();
        w.key(egui::Key::Z, ctrl);
        assert_eq!(text(&w), "Hello there");
        w.key(egui::Key::A, ctrl);
        w.frame(vec![Event::Text("New".into())]);
        assert_eq!(text(&w), "New", "select all works in text");
        w.key(egui::Key::Escape, Modifiers::NONE);
        assert!(w.app.s.edit.is_none());
        w.key(egui::Key::Delete, Modifiers::NONE);
        assert!(!w.app.s.doc.objects().iter().any(|o| o.id == id), "Delete removes the box once its text is left");
        w.key(egui::Key::Z, ctrl);
        assert_eq!(text(&w), "New");
    }
}

impl Window {
    /// Press at one place on the page, move in steps, and let go at another.
    fn drag(&mut self, from: [f32; 2], to: [f32; 2]) {
        let map = &self.app.view.map;
        let (a, b) = (map.screen(from), map.screen(to));
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![Event::PointerMoved(a)]);
        self.frame(vec![button(a, true)]);
        for i in 1..=6 {
            self.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 6.0))]);
        }
        self.frame(vec![button(b, false)]);
        self.frames(2);
    }
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.5)
}

#[test]
fn the_pointer_draws_moves_sizes_and_edits() {
    for os in SYSTEMS {
        let mut w = Window::on(os, "template=blankletter");
        w.app.s.doc.guides.snap_to_guides = false;
        w.app.s.doc.guides.snap_to_objects = false;
        w.app.run(crate::commands::TEXT_BOX);
        w.drag([100.0, 100.0], [300.0, 220.0]);
        let rect = |w: &Window| w.app.s.doc.objects().last().unwrap().rect_pt;
        assert!(near(rect(&w), [100.0, 100.0, 200.0, 120.0]), "drawn at {:?}", rect(&w));
        let id = w.app.s.doc.objects().last().unwrap().id;
        w.frame(vec![Event::Text("Typed".into())]);
        assert_eq!(pubcraft_core::ops::text_of(w.app.s.doc.find_object(id).unwrap()).unwrap().text, "Typed");
        w.key(egui::Key::Escape, Modifiers::NONE);

        // By its edge, as a box with text is.
        w.drag([160.0, 100.0], [210.0, 150.0]);
        assert!(near(rect(&w), [150.0, 150.0, 200.0, 120.0]), "moved to {:?}", rect(&w));
        w.drag([350.0, 270.0], [400.0, 300.0]);
        assert!(near(rect(&w), [150.0, 150.0, 250.0, 150.0]), "sized to {:?}", rect(&w));

        // Each drag was one step.
        let cmd = w.cmd();
        w.key(egui::Key::Z, cmd);
        assert!(near(rect(&w), [150.0, 150.0, 200.0, 120.0]), "{:?}", rect(&w));
        let cmd = w.cmd();
        w.key(egui::Key::Z, cmd);
        assert!(near(rect(&w), [100.0, 100.0, 200.0, 120.0]), "{:?}", rect(&w));

        // Clicking beside it lets go, dragging around it takes it again.
        let beside = w.app.view.map.screen([500.0, 600.0]);
        w.click(beside);
        assert!(w.app.s.selection.is_empty());
        w.drag([60.0, 60.0], [420.0, 420.0]);
        assert_eq!(w.app.s.selection, [id]);
    }
}

#[test]
fn pens_draw_and_points_move() {
    use pubcraft_core::outline::{Points, page_points};
    let mut w = Window::new("template=blankletter");
    (w.app.s.doc.guides.snap_to_guides, w.app.s.doc.guides.snap_to_objects) = (false, false);
    let at = |w: &Window, p: [f32; 2]| w.app.view.map.screen(p);
    w.app.shape_tool("curve");
    for p in [[100.0, 300.0], [200.0, 200.0], [300.0, 300.0], [400.0, 200.0]] {
        let p = at(&w, p);
        w.click(p);
    }
    w.key(egui::Key::Backspace, Modifiers::NONE);
    w.key(egui::Key::Enter, Modifiers::NONE);
    let shape = |w: &Window| w.app.s.doc.objects().last().unwrap().clone();
    assert_eq!(page_points(&shape(&w), Points::Outline).0.len(), 3, "Backspace took the last point back");

    // A freeform closes where it began.
    w.app.shape_tool("freeform");
    for p in [[100.0, 400.0], [250.0, 400.0], [250.0, 500.0], [100.0, 400.0]] {
        let p = at(&w, p);
        w.click(p);
    }
    let (nodes, closed) = page_points(&shape(&w), Points::Outline);
    assert!(closed && nodes.len() == 3, "{nodes:?}");
    w.app.run(crate::commands::EDIT_POINTS);
    w.frames(2);
    w.drag([250.0, 500.0], [300.0, 560.0]);
    assert!(near(shape(&w).rect_pt, [100.0, 400.0, 200.0, 160.0]), "{:?}", shape(&w).rect_pt);
    w.drag([175.0, 400.0], [175.0, 370.0]);
    assert_eq!(page_points(&shape(&w), Points::Outline).0.len(), 4, "dragging the line adds a point");
    w.key(egui::Key::Delete, Modifiers::NONE);
    assert_eq!(page_points(&shape(&w), Points::Outline).0.len(), 3, "Delete takes the point, not the shape");
    w.key(egui::Key::Escape, Modifiers::NONE);
    assert!(w.app.view.points.is_none() && !w.app.s.selection.is_empty());

    w.app.shape_tool("scribble");
    w.drag([400.0, 500.0], [500.0, 600.0]);
    assert!(w.app.s.doc.objects().len() == 3 && w.app.tool == crate::canvas::Tool::Select);
}

#[test]
fn connectors_join_objects_and_follow_them() {
    use pubcraft_core::outline::{connector, ends};
    let mut w = Window::new("template=blankletter");
    (w.app.s.doc.guides.snap_to_guides, w.app.s.doc.guides.snap_to_objects) = (false, false);
    for r in [[100.0, 100.0, 100.0, 60.0], [350.0, 300.0, 100.0, 60.0]] {
        let o = w.app.s.doc.new_shape("rect", r);
        w.app.s.add_at("Shape", o);
    }
    w.frames(2);
    w.app.shape_tool("bentConnector3");
    w.drag([203.0, 132.0], [347.0, 328.0]);
    let c = w.app.s.selected().unwrap().clone();
    let joined = connector(&c).unwrap();
    assert!(joined.start.is_some() && joined.end.is_some(), "{joined:?}");
    let end = |w: &Window| ends(w.app.s.doc.find_object(c.id).unwrap()).unwrap()[1];
    assert!((end(&w)[0] - 350.0).abs() < 0.1 && (end(&w)[1] - 330.0).abs() < 0.1, "{:?}", end(&w));
    w.drag([400.0, 340.0], [400.0, 440.0]);
    assert!((end(&w)[1] - 430.0).abs() < 1.5, "it followed: {:?}", end(&w));
    // Pull the end off.
    let away = w.app.view.map.screen([500.0, 600.0]);
    w.click(away);
    w.app.s.select(vec![c.id]);
    w.frames(2);
    let from = end(&w);
    w.drag(from, [300.0, 600.0]);
    assert!(connector(w.app.s.doc.find_object(c.id).unwrap()).unwrap().end.is_none() && (end(&w)[1] - 600.0).abs() < 1.5);
}

/// A script and the person at the window work on the same publication, one at a time.
#[test]
fn scripts_reach_the_window() {
    use serde_json::{Value, json};
    let mut w = Window::new("template=blankletter");
    let ask = |w: &mut Window, method: &str, params: Value| {
        let a = w.app.answer(method, &params);
        w.frames(2);
        a
    };
    let run = |c: &str, p: Value| json!({ "command": c, "params": p });
    let made = ask(&mut w, "engine.execute", run("insert.text_box", json!({ "text": "Hello", "x": 72, "y": 72 }))).unwrap();
    assert_eq!(w.app.s.selection, [made["id"].as_u64().unwrap()]);
    assert_eq!(ask(&mut w, "ui.inspect", Value::Null).unwrap()["unsaved"], true);
    ask(&mut w, "ui.run", json!({ "command": "edit.undo" })).unwrap();
    assert!(w.app.s.doc.pages[0].objects.is_empty(), "what a script does can be undone in the window");
    assert!(ask(&mut w, "ui.run", json!({ "command": "arrange.group" })).unwrap_err().contains("cannot be used now"));

    // While a dialog is open only looking is allowed.
    ask(&mut w, "ui.run", json!({ "command": "page.setup" })).unwrap();
    assert!(ask(&mut w, "engine.execute", run("page.add", Value::Null)).unwrap_err().contains("ui.close_dialog"));
    assert!(ask(&mut w, "engine.execute", run("publication.outline", Value::Null)).is_ok());
    ask(&mut w, "ui.close_dialog", Value::Null).unwrap();
    ask(&mut w, "engine.execute", run("page.add", Value::Null)).unwrap();
    assert_eq!(w.app.s.doc.active_page, 1);

    assert_eq!(ask(&mut w, "ui.tab", json!({ "name": "Page Design" })).unwrap()["tab"], "Page Design");
    ask(&mut w, "ui.tab", json!({ "name": "print" })).unwrap();
    assert!(w.app.backstage.is_some());
    assert!(ask(&mut w, "ui.tab", json!({ "name": "Table Design" })).is_err(), "no table is selected");
    assert!(ask(&mut w, "engine.execute", run("publication.new", Value::Null)).unwrap_err().contains("unsaved"));
    ask(&mut w, "engine.execute", run("publication.new", json!({ "template": "newsletter", "discard": true }))).unwrap();
    assert!(w.app.backstage.is_none() && w.app.s.doc.pages.len() == 3);
    assert!(ask(&mut w, "disk.format", Value::Null).is_err());
}

#[test]
fn alt_marks_the_ribbon_and_its_letters_press_it() {
    use crate::keytips::{Level, level, shown};
    let mut w = Window::new("template=blankletter");
    let tap_alt = |w: &mut Window| {
        w.frame(vec![Event::ModifiersChanged(Modifiers::ALT)]);
        w.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    };
    tap_alt(&mut w);
    assert_eq!(level(&w.ctx), Level::Tabs);
    w.key(egui::Key::W, Modifiers::NONE);
    w.frames(2);
    assert_eq!((w.app.tab, level(&w.ctx)), (Tab::View, Level::Commands));
    let tips = shown(&w.ctx);
    assert!(tips.iter().all(|t| !t.1.is_empty()), "{tips:?}");
    let before = w.app.prefs.show_rulers;
    let tip = tips.iter().find(|t| t.0 == "Rulers").map(|t| t.1.clone()).expect("Rulers has a tip");
    for c in tip.chars() {
        w.key(egui::Key::from_name(&c.to_string()).unwrap(), Modifiers::NONE);
    }
    w.frames(2);
    assert_eq!((w.app.prefs.show_rulers, level(&w.ctx)), (!before, Level::Off));
    // Escape leaves them, and File has one too.
    tap_alt(&mut w);
    w.key(egui::Key::Escape, Modifiers::NONE);
    assert_eq!(level(&w.ctx), Level::Off);
    tap_alt(&mut w);
    w.key(egui::Key::F, Modifiers::NONE);
    assert!(w.app.backstage.is_some());
    let letters: std::collections::HashSet<char> = Tab::ALL.iter().map(|t| t.key()).chain(['F']).collect();
    assert_eq!(letters.len(), Tab::ALL.len() + 1, "every tab has a letter of its own");
}

#[test]
fn shortcuts_can_be_changed() {
    for os in SYSTEMS {
        let mut w = Window::on(os, "template=blankletter");
        let cmd = |id: &str| craft_keymap::CommandRef::from(id);
        let f8 = craft_keymap::Binding::parse("F8").unwrap();
        w.app.keymap.assign(&cmd("page.insert"), f8, craft_keymap::Policy::default()).unwrap();
        w.key(egui::Key::F8, Modifiers::NONE);
        assert_eq!(w.app.s.doc.pages.len(), 2);
        let keys = if os.is_mac() { "\u{21e7}\u{2318}N" } else { "Ctrl+Shift+N" };
        assert!(w.app.tip("page.insert").contains(keys), "{}", w.app.tip("page.insert"));
        // They survive in the settings, as text.
        w.app.prefs.shortcuts = w.app.keymap.overrides().clone();
        let kept: crate::app::UserPrefs = serde_json::from_str(&serde_json::to_string(&w.app.prefs).unwrap()).unwrap();
        assert!(kept == w.app.prefs);
        w.app.dialogs.push(crate::dialogs::Dialog::Shortcuts(Box::default()));
        w.frames(4);
        assert_eq!(w.app.dialogs.len(), 1);
    }
}

/// The Option key of a Mac types letters, so only F10 marks the ribbon there.
#[test]
fn f10_marks_the_ribbon_on_every_system() {
    use crate::keytips::{Level, level};
    for os in SYSTEMS {
        let mut w = Window::on(os, "template=blankletter");
        w.frame(vec![Event::ModifiersChanged(Modifiers::ALT)]);
        w.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        assert_eq!(level(&w.ctx) == Level::Off, os.is_mac());
        if !os.is_mac() {
            w.key(egui::Key::Escape, Modifiers::NONE);
        }
        w.key(egui::Key::F10, Modifiers::NONE);
        assert_eq!(level(&w.ctx), Level::Tabs, "{os:?}");
        w.key(egui::Key::N, Modifiers::NONE);
        assert_eq!((w.app.tab, level(&w.ctx)), (Tab::Insert, Level::Commands));
    }
}

#[test]
fn sections_fold_and_the_selection_is_kept_as_a_block() {
    let mut w = Window::new("template=newsletter");
    w.app.s.go_to_page(1);
    w.app.run(crate::commands::SECTION);
    w.frames(3);
    assert_eq!(w.app.s.doc.sections().len(), 2);
    let id = w.app.s.doc.pages[1].id;
    w.app.folded.insert(id);
    w.frames(3);
    w.app.s.go_to_page(0);
    let first = w.app.s.doc.pages[0].objects[0].id;
    w.app.s.select(vec![first]);
    w.app.run(crate::commands::KEEP_BLOCK);
    w.frames(3);
    assert_eq!(w.app.dialogs.len(), 1);
    w.key(egui::Key::Escape, Modifiers::NONE);
    w.app.run(crate::commands::BUSINESS_INFO);
    w.app.prefs.business = vec![("Shop".into(), w.app.s.doc.business_info.clone()), ("Home".into(), Default::default())];
    w.frames(3);
}

#[test]
fn a_message_is_made_ready() {
    let mut w = Window::new("template=flyer");
    for id in [crate::commands::SEND_MAIL, crate::commands::MERGE_FINISH] {
        w.app.run(id);
        w.frames(3);
        assert_eq!(w.app.dialogs.len(), 1);
        w.key(egui::Key::Escape, Modifiers::NONE);
        assert!(w.app.dialogs.is_empty());
    }
    w.app.dialogs.push(crate::dialogs::Dialog::mail(&w.app.s.doc, true));
    w.frames(3);
    w.key(egui::Key::Escape, Modifiers::NONE);
    w.app.picture_field("Email");
    w.frames(3);
    let field = |w: &Window| {
        w.app.s.selected().and_then(|o| if let pubcraft_core::model::PubObjectKind::Picture(p) = &o.kind { p.field.clone() } else { None })
    };
    assert_eq!(field(&w).as_deref(), Some("Email"));
}
