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
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size / self.ctx.zoom_factor())),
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
        let lent = |c: char| {
            matches!(c, '\u{27e6}' | '\u{27e7}' | '\u{22ef}')
                || self.ctx.os().is_mac() && cfg!(not(target_os = "macos")) && ('\u{21d0}'..'\u{2400}').contains(&c)
        };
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
fn every_look_in_the_menus_can_be_picked_and_undone() {
    const MENUS: [&str; 15] = [
        "fill",
        "outline",
        "border",
        "gradients",
        "patterns",
        "textures",
        "letters",
        "Shadow",
        "Reflection",
        "Glow",
        "Soft Edges",
        "Bevel",
        "3-D Rotation",
        "3-D Depth",
        "effects",
    ];
    for menu in MENUS {
        let mut w = Window::new("template=blankletter,tab=home");
        let mut o = w.app.s.doc.new_shape("rect", [100.0, 100.0, 120.0, 80.0]);
        if menu == "letters" {
            o = w.app.s.doc.new_text_box([100.0, 100.0, 120.0, 80.0]);
            if let pubcraft_core::model::PubObjectKind::TextBox(t) = &mut o.kind {
                t.text = "Words".into();
            }
        }
        let id = w.app.s.add("Shape", vec![o], None)[0];
        w.app.s.select(vec![id]);
        w.frames(2);
        let plain = w.buttons(2000.0);
        w.app.posed_menu = Some(menu.to_owned());
        let before = w.app.s.doc.find_object(id).cloned();
        let shown: Vec<_> = w.buttons(2000.0).into_iter().filter(|b| !plain.contains(b)).collect();
        assert!(shown.len() > 4, "{menu}: {shown:?}");
        let mut changed = 0;
        for (label, at) in shown {
            // These ask for a file or open a window of the system.
            if label.ends_with("...") {
                continue;
            }
            w.click(at);
            if w.app.s.doc.find_object(id).cloned() != before {
                changed += 1;
                while w.app.s.doc.find_object(id).cloned() != before && w.app.s.undo() {}
                assert_eq!(w.app.s.doc.find_object(id).cloned(), before, "{menu}: {label} could not be undone");
                w.app.s.select(vec![id]);
            }
            w.key(egui::Key::Escape, Modifiers::NONE);
            w.app.s.select(vec![id]);
            w.frames(2);
        }
        // These mostly open the others.
        let few = matches!(menu, "effects" | "fill" | "outline");
        assert!(few || changed > 3, "{menu}: only {changed} did anything");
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
fn high_contrast_mode_draws_controls_focus_and_leaves_pages_unchanged() {
    use pubcraft_core::raster::{Target, render};
    use pubcraft_core::render::{RenderOptions, Renderer};

    let render_page = |w: &Window| {
        let [pw, ph] = w.app.s.doc.page_dims_pt();
        let scene = Renderer::new(&w.app.s.doc, RenderOptions { on_screen: true, ..Default::default() }).page(0);
        let img = render(&scene, &Target { region: [0.0, 0.0, pw, ph], scale: 0.5, paper: Some([255; 4]), clip_to_page: true }).unwrap();
        img.data().to_vec()
    };

    let baseline = Window::new("template=newsletter");
    assert!(!baseline.app.theme.high_contrast);
    let baseline_pixels = render_page(&baseline);

    for (scene, expect_dark) in [("template=newsletter,contrast=high", true), ("template=newsletter,contrast=high-light", false)] {
        let mut w = Window::new(scene);
        assert!(w.app.theme.high_contrast);
        assert_eq!(w.app.theme.dark, expect_dark);
        assert_eq!(render_page(&w), baseline_pixels);

        // Select an object and tab through controls so selection and keyboard focus paint cleanly.
        let id = w.app.s.doc.pages[0].objects[0].id;
        w.app.s.select(vec![id]);
        w.key(egui::Key::Tab, Modifiers::NONE);
        w.key(egui::Key::Tab, Modifiers::NONE);
        assert!(w.ctx.memory(|m| m.focused().is_some()));

        for tab in Tab::ALL {
            w.app.tab = tab;
            w.frames(2);
        }
        for page in BackstageTab::ALL {
            w.app.backstage = Some(page);
            w.frames(2);
        }
        w.app.backstage = None;
        for task in [crate::panes::TaskPane::Graphics, crate::panes::TaskPane::Checker] {
            w.app.task = Some(task);
            w.frames(4);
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

/// Everything a screen reader is told, as its kind and what it says.
fn told(w: &mut Window) -> Vec<(Role, String, egui::accesskit::NodeId, egui::accesskit::Node)> {
    let tree = w.frames(2).platform_output.accesskit_update.expect("accessibility is on");
    tree.nodes.into_iter().map(|(id, n)| (n.role(), n.label().or_else(|| n.value()).unwrap_or_default().to_owned(), id, n)).collect()
}

#[test]
fn a_screen_reader_is_told_what_is_on_the_page() {
    let mut w = Window::new("template=blankletter");
    let mut low = w.app.s.doc.new_text_box([72.0, 400.0, 300.0, 100.0]);
    let mut high = w.app.s.doc.new_shape("star5", [72.0, 72.0, 80.0, 80.0]);
    high.props.alt_text = "A gold star".into();
    if let pubcraft_core::model::PubObjectKind::TextBox(t) = &mut low.kind {
        t.text = "First line\nand the second".into();
    }
    w.app.s.doc.pages[0].objects.clear();
    let ids = w.app.s.add("Objects", vec![low, high], None);
    w.app.s.select(Vec::new());
    let all = told(&mut w);
    let at = |text: &str| all.iter().position(|n| n.1.contains(text)).unwrap_or_else(|| panic!("nothing says {text:?}"));
    let page = &all[at("Page 1 of 1")].3;
    let order: Vec<&str> = page
        .children()
        .iter()
        .chain(all.iter().filter(|n| page.children().contains(&n.2)).flat_map(|n| n.3.children()))
        .filter_map(|c| all.iter().find(|n| n.2 == *c))
        .map(|n| n.1.as_str())
        .filter(|t| !t.is_empty())
        .collect();
    assert!(order.len() == 2 && order[0].ends_with("A gold star") && order[1].contains("and the second"), "{order:?}");

    // Pressed once it is selected, and again its text is edited.
    let press = |w: &mut Window| {
        let target_node = told(w).into_iter().find(|n| n.1.contains("and the second")).unwrap().2;
        w.frame(vec![Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node,
            data: None,
        })]);
    };
    press(&mut w);
    assert_eq!(w.app.s.selection, [ids[0]]);
    assert!(told(&mut w).iter().any(|n| n.3.value().is_some_and(|v| v.contains("First line"))), "the selection is told");
    press(&mut w);
    assert!(w.app.s.edit.is_some());

    w.app.s.edit.as_mut().unwrap().ed.caret = 15;
    w.app.s.edit.as_mut().unwrap().ed.anchor = 11;
    let all = told(&mut w);
    let run = |text: &str| all.iter().find(|n| n.0 == Role::TextRun && n.3.value() == Some(text)).expect("every line is told");
    let runs = [run("First line\n"), run("and the second")];
    let text = all.iter().find(|n| n.0 == Role::MultilineTextInput).expect("the page is a text field now");
    let s = text.3.text_selection().expect("has a caret");
    assert_eq!((s.anchor.node, s.anchor.character_index, s.focus.character_index), (runs[1].2, 0, 4));
    assert_eq!(runs[1].3.word_starts(), [0, 4, 8]);
    let widths = runs[1].3.character_widths().unwrap();
    assert!(widths.len() == 14 && widths.iter().all(|w| *w > 0.0));

    // It can move the caret.
    let to = egui::accesskit::TextPosition { node: runs[0].2, character_index: 6 };
    w.frame(vec![Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action: egui::accesskit::Action::SetTextSelection,
        target_tree: egui::accesskit::TreeId::ROOT,
        target_node: text.2,
        data: Some(egui::accesskit::ActionData::SetTextSelection(egui::accesskit::TextSelection { anchor: to, focus: to })),
    })]);
    assert_eq!(w.app.s.edit.as_ref().unwrap().ed.caret, 6);
}

#[test]
fn online_pictures_opens_without_inserting_a_picture() {
    let mut w = Window::new("tab=insert");
    w.app.run("insert.online_picture");
    assert!(w.app.dialogs.iter().any(|d| d.title() == "Online Pictures"));
    assert!(w.app.s.doc.objects().is_empty());
}

#[test]
fn scanner_command_opens_only_on_windows() {
    let mut w = Window::new("tab=insert");
    w.app.run("insert.scan_picture");
    assert_eq!(w.app.dialogs.iter().any(|d| d.title() == "Scan Picture"), cfg!(target_os = "windows"));
    assert!(w.app.s.doc.objects().is_empty());
}

#[test]
fn a_picture_goes_behind_the_page_from_the_window() {
    let mut w = Window::new("template=blankletter,tab=home");
    let dot = pubcraft_core::textures::image("Oak").unwrap();
    let o = w.app.s.doc.new_picture(dot, "oak.png").unwrap();
    let id = w.app.s.add("Picture", vec![o], None)[0];
    for (cmd, tiled) in [(crate::commands::PICTURE_BEHIND, false), (crate::commands::PICTURE_TILED, true)] {
        w.app.s.select(vec![id]);
        w.app.run(cmd);
        assert!(matches!(w.app.s.doc.background().1, Some(pubcraft_core::model::FillStyle::Picture { tile, .. }) if tile == tiled));
    }
    w.app.s.select(Vec::new());
    w.frames(2);
    let plain = w.buttons(2000.0);
    w.app.posed_menu = Some("background".to_owned());
    let shown: Vec<_> = w.buttons(2000.0).into_iter().filter(|b| !plain.contains(b)).collect();
    let mut seen = Vec::new();
    for name in ["Fill the Page", "Stretch to the Page", "Tile"] {
        let (_, at) = shown.iter().find(|b| b.0 == name).unwrap_or_else(|| panic!("{name} is not in {shown:?}"));
        w.click(*at);
        w.frames(2);
        seen.push(match w.app.s.doc.background().1 {
            Some(pubcraft_core::model::FillStyle::Picture { tile, cover, .. }) => (tile, cover),
            f => panic!("{f:?}"),
        });
    }
    assert_eq!(seen, [(false, true), (false, false), (true, false)]);
}

/// The texts on the screen.
fn texts(s: &Shape, found: &mut std::collections::BTreeSet<String>) {
    match s {
        Shape::Vec(all) => all.iter().for_each(|s| texts(s, found)),
        Shape::Text(t) => _ = found.insert(t.galley.job.text.clone()),
        _ => {}
    }
}

/// The words of `text` outside the marks of the language that marks what went through `lang`.
fn unmarked(text: &str) -> String {
    let mut depth = 0;
    let plain = text.chars().filter(|c| {
        match c {
            '\u{27e6}' => depth += 1,
            '\u{27e7}' => depth -= 1,
            _ => {}
        }
        depth == 0 && *c != '\u{27e7}'
    });
    plain.collect()
}

/// Everything the window can show, through `see`.
fn look_at_everything(w: &mut Window, see: &mut dyn FnMut(&FullOutput)) {
    let kinds = w.app.s.doc.pages[0].objects.len();
    for pick in 0..kinds {
        let id = w.app.s.doc.pages[0].objects[pick].id;
        for edit in [false, true] {
            w.app.s.stop_editing();
            w.app.s.select(vec![id]);
            if edit {
                w.app.s.start_editing(id, None);
            }
            for tab in Tab::ALL {
                w.app.tab = tab;
                see(&w.frames(2));
                if edit || pick > 0 && !matches!(tab, Tab::Shape | Tab::Picture | Tab::TextBox | Tab::TableDesign | Tab::TableLayout | Tab::WordArt) {
                    continue;
                }
                for (_, at) in w.buttons(140.0) {
                    let (doc, tab) = (w.app.s.doc.clone(), w.app.tab);
                    see(&w.frame(vec![Event::PointerMoved(at)]));
                    w.time += 1.0;
                    w.frame(Vec::new());
                    see(&w.frame(Vec::new()));
                    see(&w.click(at));
                    w.key(egui::Key::Escape, Modifiers::NONE);
                    w.key(egui::Key::Escape, Modifiers::NONE);
                    w.app.dialogs.clear();
                    if w.app.s.doc.pages.len() != doc.pages.len() || w.app.s.doc.pages[0].objects.len() != doc.pages[0].objects.len() {
                        w.app.s.doc = doc;
                    }
                    w.app.backstage = None;
                    w.app.s.stop_editing();
                    w.app.s.select(vec![id]);
                    w.app.tab = tab;
                }
            }
        }
    }
    for c in COMMANDS {
        if matches!(c.0, crate::commands::QUIT) {
            continue;
        }
        w.app.run(c.0);
        see(&w.frames(2));
        w.app.dialogs.clear();
        w.app.backstage = None;
    }
    for tab in BackstageTab::ALL {
        w.app.backstage = Some(tab);
        see(&w.frames(2));
    }
}

#[test]
fn dropping_a_vcard_opens_the_recipient_list() {
    #[derive(Debug)]
    struct DroppedPath(std::path::PathBuf);
    impl egui::DroppedFile for DroppedPath {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            pubcraft_core::import::read_capped(&self.0)
        }
    }

    let mut w = Window::new("template=blankletter,tab=mailings");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("contacts.vcf");
    std::fs::write(&path, "BEGIN:VCARD\nVERSION:3.0\nFN:Ada King\nN:King;Ada;;;\nEMAIL:ada@example.org\nEND:VCARD\n").unwrap();
    w.ctx.input_mut(|i| i.raw.dropped_files.push(std::sync::Arc::new(DroppedPath(path))));
    w.app.take_drops();
    assert_eq!(w.app.s.doc.mail_merge.rows.len(), 1);
    assert!(matches!(w.app.dialogs.last(), Some(crate::dialogs::Dialog::Recipients { .. })));
    let out = w.frames(2);
    let mut shown = std::collections::BTreeSet::new();
    out.shapes.iter().for_each(|s| texts(&s.shape, &mut shown));
    assert!(shown.contains("ada@example.org"), "{shown:?}");
}

#[test]
fn inserting_dates_and_calendars_uses_the_chosen_language() {
    use pubcraft_core::dates::Locale;
    use pubcraft_core::fields::DateField;
    use pubcraft_core::model::PubObjectKind;

    let mut w = Window::new("template=blankletter,tab=insert");
    w.app.s.doc.settings.language = "fr-FR".into();
    w.app.run(crate::commands::DATE_TIME);
    let buttons = w.buttons(860.0);
    w.click(buttons.iter().find(|(label, _)| label == "Update automatically").unwrap().1);
    let buttons = w.buttons(860.0);
    let date = DateField::Date.format(Locale::French, chrono::Local::now());
    w.click(buttons.iter().find(|(label, _)| *label == date).unwrap().1);
    assert!(w.app.s.doc.pages[0].objects.iter().filter_map(pubcraft_core::ops::text_of).any(|t| t.text == "<<Date:fr-FR>>"));

    w.app.s.stop_editing();
    w.app.tab = Tab::Insert;
    let buttons = w.buttons(160.0);
    w.click(buttons.iter().find(|(label, _)| label == "Calendars").unwrap().1);
    let buttons = w.buttons(860.0);
    w.click(buttons.iter().find(|(label, _)| label == "Portuguese (Brazil)").unwrap().1);
    let buttons = w.buttons(860.0);
    w.click(buttons.iter().find(|(label, _)| label == "This Month").unwrap().1);
    assert!(w.app.s.doc.pages[0].objects.iter().any(|o| matches!(&o.kind, PubObjectKind::Table(t) if t.cells[0][0] == "dom.")));
}

#[test]
fn new_calendar_template_uses_active_ui_locale() {
    use pubcraft_core::blocks::calendar_table;
    use pubcraft_core::model::{BuildingBlockKind, PubObjectKind, TemplateKind};

    let mut w = Window::new("template=blankletter");
    crate::lang::set("de");
    w.app.backstage = Some(BackstageTab::New);
    let subtitle = crate::lang::tr(TemplateKind::CalendarPoster.subtitle()).to_owned();
    let buttons = w.buttons(860.0);
    let poster = buttons.iter().find(|(label, _)| *label == subtitle).unwrap().1;
    w.click(poster);
    crate::lang::set("en");

    let (title, table) = w.app.s.doc.pages[0]
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            PubObjectKind::BuildingBlock(b) if matches!(b.block_kind, BuildingBlockKind::MonthlyCalendar { .. }) => {
                Some((b.title.clone(), calendar_table(2026, 12, b)))
            }
            _ => None,
        })
        .expect("calendar block");
    assert_eq!(title, "Dezember 2026");
    assert_eq!(table.cells[0], ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"]);
    assert_eq!(table.cells[1], ["", "1", "2", "3", "4", "5", "6"]);
}

#[test]
fn new_templates_preview_and_open_from_backstage_and_page_design() {
    use pubcraft_core::model::{Publication, TemplateKind};

    let added = [
        TemplateKind::Menu,
        TemplateKind::Certificate,
        TemplateKind::Program,
        TemplateKind::Invoice,
        TemplateKind::Resume,
        TemplateKind::Ticket,
        TemplateKind::Letterhead,
        TemplateKind::ResearchPoster,
        TemplateKind::NameBadges,
    ];
    let mut w = Window::new("template=blankletter");
    w.size = vec2(1360.0, 1200.0);
    for kind in added {
        w.app.backstage = Some(BackstageTab::New);
        let subtitle = kind.subtitle().to_owned();
        let buttons = w.buttons(1200.0);
        let tile = buttons.iter().find(|(label, _)| *label == subtitle).unwrap_or_else(|| panic!("missing backstage tile for {kind:?}")).1;
        w.click(tile);
        assert!(w.app.backstage.is_none());
        assert_eq!(w.app.s.doc.title, Publication::from_template(kind).title);
    }

    w.app.tab = Tab::PageDesign;
    let buttons = w.buttons(160.0);
    let change = buttons.iter().find(|(label, _)| label == "Change Template").expect("Change Template button").1;
    w.click(change);
    let gallery = w.buttons(860.0);
    assert!(gallery.iter().any(|(label, _)| label == TemplateKind::BlankLetter.subtitle()));
    let menu_tile = gallery.iter().find(|(label, _)| label == TemplateKind::Menu.subtitle()).expect("Menu tile in Change Template").1;
    w.click(menu_tile);
    assert!(w.app.s.doc.pages[0].objects.len() >= 5);
}

#[test]
fn every_word_on_the_screen_can_be_translated() {
    let mut w = everything();
    // Spelling suggestions are document data. Use a fixed dictionary so the audit still opens
    // the spelling dialog and can identify its data on any runner.
    let dictionaries = tempfile::tempdir().unwrap();
    let dictionary_word = "Prescreening";
    std::fs::write(dictionaries.path().join("en_US.aff"), "SET UTF-8\n").unwrap();
    std::fs::write(dictionaries.path().join("en_US.dic"), format!("1\n{dictionary_word}\n")).unwrap();
    w.app.proof = crate::proof::Proofing::from_test_folder(dictionaries.path().to_owned());
    w.app.s.doc.settings.language = "en-US".into();
    assert!(w.app.proof.can_check(&w.app.s.doc));
    let mine = serde_json::to_string(&w.app.s.doc).unwrap() + &serde_json::to_string(&pubcraft_core::model::BusinessInfo::default()).unwrap();
    crate::lang::set("pseudo");
    w.app.prefs.show_classic_menu = true;
    let mut seen = std::collections::BTreeSet::new();
    let started = chrono::Local::now();
    look_at_everything(&mut w, &mut |out| out.shapes.iter().for_each(|s| texts(&s.shape, &mut seen)));
    crate::lang::set("en");
    let dates: Vec<_> = [started, chrono::Local::now()].into_iter().flat_map(|time| pubcraft_core::dates::Locale::English.examples(time)).collect();
    // Names of keys, fonts, files and the program, and placeholders for document text.
    let names = "Pubcraft DPI BMP GIF JPG PNG TIF WordArt Wordart https Hello Segoe Calibri Sans January December Monday pubx Untitled Your Text Here \
        Ctrl Shift Alt Super Ins Del Home End PgUp PgDn Esc Space Backspace Enter Tab Caps Lock";
    // This computer's own printers.
    let mine = w.app.print.printers.iter().fold(mine, |all, p| all + &p.name + &p.label);
    let known = |word: &str| word.chars().count() < 3 || mine.contains(word) || names.contains(word) || word.eq_ignore_ascii_case(dictionary_word);
    let plain: Vec<String> =
        seen.iter().filter(|t| !dates.contains(t) && !unmarked(t).split(|c: char| !c.is_alphabetic()).all(known)).cloned().collect();
    assert!(plain.is_empty(), "not given to lang::tr:\n{}", plain.join("\n"));

    // Texts that are the same in every language, and the names of symbols, masters and dictionaries.
    let kept: Vec<&str> = include_str!("../i18n/kept.txt").lines().collect();
    let named = |t: &str| t.contains("U+") || t.contains('@') || t.starts_with("Master ") || t.ends_with(')') && t.chars().rev().nth(3) == Some('(');
    let missing: Vec<String> = crate::lang::missing()
        .into_iter()
        .filter(|(_, t)| t.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() > 1))
        .filter(|(_, t)| !t.contains('\u{27e6}') && !kept.contains(&t.as_str()) && !named(t) && !mine.contains(&*serde_json::to_string(t).unwrap()))
        .map(|(code, t)| format!("{code}\t{t:?}"))
        .collect();
    assert!(missing.is_empty(), "i18n/<language>.tsv lacks:\n{}", missing.join("\n"));
}

#[test]
fn discord_ribbon_button_opens_the_community_invite() {
    let urls = |out: &FullOutput| -> Vec<(String, bool)> {
        out.platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some((u.url.clone(), u.new_tab)),
                _ => None,
            })
            .collect()
    };
    let click_at = |w: &mut Window, at: Pos2| -> Vec<(String, bool)> {
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        w.frame(vec![Event::PointerMoved(at)]);
        w.frame(vec![press(true)]);
        urls(&w.frame(vec![press(false)]))
    };

    assert!(COMMANDS.iter().any(|c| c.0 == crate::commands::HELP_DISCORD));

    // The Discord link button sits on the right side of the ribbon tab strip on any tab.
    let mut w = Window::new("template=blankletter,tab=home");
    assert!(w.app.tip(crate::commands::HELP_DISCORD).contains(crate::app::DISCORD_URL));
    let tree = w.frames(2).platform_output.accesskit_update.expect("accessibility is on");
    let strip_at = tree
        .nodes
        .iter()
        .filter_map(|(_, n)| {
            if n.role() == Role::Button && n.label() == Some("Discord") {
                n.bounds().map(|b| pos2((b.x0 + b.x1) as f32 * 0.5, (b.y0 + b.y1) as f32 * 0.5)).filter(|p| p.y < 56.0)
            } else {
                None
            }
        })
        .next()
        .expect("Discord button in the ribbon tab strip");
    assert_eq!(click_at(&mut w, strip_at), vec![("https://discord.gg/pWdJZzVZYd".to_owned(), true)]);

    // It also appears in the Help tab's Community group.
    w.app.tab = Tab::Help;
    let buttons = w.buttons(140.0);
    let help_at = buttons.iter().find(|(label, _)| label == "Discord").expect("Discord button in Help tab").1;
    assert_eq!(click_at(&mut w, help_at), vec![("https://discord.gg/pWdJZzVZYd".to_owned(), true)]);

    // Running the command directly opens the same URL.
    w.app.run(crate::commands::HELP_DISCORD);
    let out = w.frame(Vec::new());
    assert_eq!(urls(&out), vec![("https://discord.gg/pWdJZzVZYd".to_owned(), true)]);
}

#[test]
fn break_link_is_available_from_the_last_box_and_is_undoable() {
    let mut w = Window::new("");
    let from = w.app.s.doc.new_text_box([40.0, 40.0, 180.0, 60.0]);
    let from = w.app.s.add_at("First box", from);
    let to = w.app.s.doc.new_text_box([40.0, 140.0, 180.0, 60.0]);
    let to = w.app.s.add_at("Second box", to);
    w.app.s.doc.link_boxes(from, to).unwrap();
    w.app.tab = Tab::TextBox;
    let buttons = w.buttons(160.0);
    let (_, at) = buttons.iter().find(|(label, _)| label == "Break Link").expect("Break Link on the receiving box");
    w.click(*at);
    assert_eq!(w.app.s.doc.story_head(to), to);
    assert!(w.app.s.doc.find_object(from).is_some() && w.app.s.doc.find_object(to).is_some());
    w.key(egui::Key::Z, w.cmd());
    assert_eq!(w.app.s.doc.story_head(to), from);
}

#[test]
fn place_move_and_resize_text_boxes_and_rectangles_with_the_keyboard() {
    use egui::Key;
    use pubcraft_core::model::PubObjectKind;

    for (key, text_box) in [(Key::T, true), (Key::R, false)] {
        let mut w = Window::new("");
        let cmd = w.cmd();
        w.key(key, cmd | Modifiers::SHIFT);
        w.key(Key::Enter, Modifiers::NONE);
        let o = w.app.s.selected().expect("keyboard placed an object");
        assert_eq!(matches!(o.kind, PubObjectKind::TextBox(_)), text_box);
        let before = o.rect_pt;
        if text_box {
            assert!(w.app.s.edit.is_some());
            w.key(Key::Escape, Modifiers::NONE);
        }
        w.key(Key::ArrowRight, Modifiers::NONE);
        let moved = w.app.s.selected().unwrap().rect_pt;
        assert_eq!(moved[0], before[0] + 9.0);
        w.key(Key::ArrowRight, Modifiers::SHIFT);
        let wide = w.app.s.selected().unwrap().rect_pt;
        assert_eq!(wide, [moved[0], moved[1], moved[2] + 9.0, moved[3]]);
        w.key(Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(w.app.s.selected().unwrap().rect_pt[3], wide[3] + 9.0);
        w.key(Key::Z, cmd);
        assert_eq!(w.app.s.selected().unwrap().rect_pt, wide);
        w.key(Key::Z, cmd);
        assert_eq!(w.app.s.selected().unwrap().rect_pt, moved);
        w.key(Key::Z, cmd);
        assert_eq!(w.app.s.selected().unwrap().rect_pt, before);
        w.key(Key::Z, cmd);
        assert!(w.app.s.doc.pages[0].objects.is_empty());
    }
}

#[test]
fn enlarged_interface_preserves_document_zoom() {
    let initial = Window::new("ui-scale=150,tab=insert");
    assert_eq!(initial.ctx.zoom_factor(), 1.5);
    assert!(initial.app.view.percent() < 100.0);

    let mut w = Window::new("run=view.zoom_100");
    let original_scale = w.app.view.zoom * w.ctx.pixels_per_point();
    for scale in [125u16, 150, 200, 100] {
        w.app.backstage = Some(BackstageTab::Options);
        w.app.prefs.ui_scale = Some(scale);
        w.frames(3);
        assert_eq!(w.ctx.zoom_factor(), f32::from(scale) / 100.0);
        w.key(egui::Key::Escape, Modifiers::NONE);
        w.frames(2);
        assert!((w.app.view.percent() - 100.0).abs() < 0.01);
        assert!((w.app.view.zoom * w.ctx.pixels_per_point() - original_scale).abs() < 0.01);
    }
}

fn select_words() -> Window {
    let mut w = Window::new("");
    let o = w.app.s.doc.new_text_box([40.0, 40.0, 180.0, 60.0]);
    let id = w.app.s.add_at("Add Text Box", o);
    assert!(w.app.s.start_editing(id, None));
    w.app.s.type_text("Good morning");
    w.app.s.select_all();
    w.frames(2);
    w
}

#[test]
fn selection_translation_opens_from_the_keyboard_without_applying_an_edit() {
    let mut w = select_words();
    let (_, before) = w.app.s.editing_story().expect("editing the heading");
    assert!(before.has_selection());
    let revision = w.app.s.revision;
    w.key(egui::Key::F7, w.cmd() | Modifiers::SHIFT);
    assert!(w.app.dialogs.iter().any(|d| d.title() == "Translate Selection"));
    assert_eq!(w.app.s.revision, revision);
    w.key(egui::Key::Escape, Modifiers::NONE);
    assert!(w.app.dialogs.is_empty());
    assert_eq!(w.app.s.revision, revision);
}

#[test]
fn dictionary_opens_from_the_keyboard_and_keeps_the_page_editable() {
    let mut w = select_words();
    w.app.s.edit.as_mut().unwrap().ed.place("Good".len(), true);
    w.key(egui::Key::F7, w.cmd());
    let dialog = w.app.dialogs.iter().find(|d| d.title() == "Dictionary").expect("Dictionary from its shortcut");
    assert!(dialog.lets_keys_through());
    assert!(w.app.s.edit.is_some());
}

#[test]
fn replace_selection_applies_the_preview_in_the_window() {
    let mut w = select_words();
    w.key(egui::Key::F7, w.cmd() | Modifiers::SHIFT);
    assert!(!w.buttons(860.0).iter().any(|(name, _)| name == "Replace Selection"));
    let Some(crate::dialogs::Dialog::Translation(state)) = w.app.dialogs.last_mut() else {
        panic!("translation should be open");
    };
    state.complete_with_preview("Buenos días");
    let buttons = w.buttons(860.0);
    let replace = buttons.iter().find(|(name, _)| name == "Replace Selection").expect("enabled preview button");
    assert_eq!(w.app.s.editing_story().unwrap().0.text, "Good morning");
    w.click(replace.1);
    assert!(w.app.dialogs.is_empty());
    assert_eq!(w.app.s.editing_story().unwrap().0.text, "Buenos días");
    w.key(egui::Key::Z, w.cmd());
    assert_eq!(w.app.s.editing_story().unwrap().0.text, "Good morning");
}

#[test]
fn no_dictionary_entry_keeps_the_document_editable() {
    let mut w = select_words();
    w.app.s.edit.as_mut().unwrap().ed.place("Good".len(), true);
    w.key(egui::Key::F7, w.cmd());
    let Some(crate::dialogs::Dialog::Dictionary(state)) = w.app.dialogs.last_mut() else {
        panic!("dictionary should be open");
    };
    state.complete_without_entry();
    let mut seen = std::collections::BTreeSet::new();
    w.frames(2).shapes.iter().for_each(|s| texts(&s.shape, &mut seen));
    assert!(seen.iter().any(|text| text.contains("No dictionary entry was found")));
    let at = w.app.view.map.screen([72.0, 54.0]);
    w.click(at);
    w.frame(vec![Event::Text("test".to_owned())]);
    assert!(w.app.s.editing_story().unwrap().0.text.contains("test"));
    assert!(w.app.dialogs.iter().any(|d| d.title() == "Dictionary"));
}

#[test]
fn ribbon_preferences_keep_visible_tabs_and_custom_commands_keyboard_accessible() {
    let mut w = Window::new("");
    w.app.prefs.ribbon_order = vec![Tab::View, Tab::Home, Tab::View];
    w.app.prefs.ribbon_hidden = vec![Tab::PageDesign];
    w.app.prefs.ribbon_commands = vec![crate::commands::ZOOM_IN.to_owned()];
    let saved = serde_json::to_string(&w.app.prefs).unwrap();
    w.app.prefs = serde_json::from_str(&saved).unwrap();
    let tabs = Tab::shown_for(&w.app);
    assert_eq!(&tabs[..2], &[Tab::View, Tab::Home]);
    assert!(!tabs.contains(&Tab::PageDesign));
    assert!(w.buttons(150.0).iter().any(|(label, _)| label == "Zoom In"));
    w.key(egui::Key::F10, Modifiers::NONE);
    w.key(egui::Key::W, Modifiers::NONE);
    assert_eq!(w.app.tab, Tab::View);
}
