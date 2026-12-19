//! The window: its state, the frame loop and what each command does.

use std::path::PathBuf;

use craft_keymap::{
    Active, Keymap,
    egui::{Dispatcher, platform as keymap_platform},
};
use craft_settings::{Location, Settings, SettingsStore};
use craft_ui::panes::{Edge, PaneHost, PaneRequest, PaneState, SidePolicy};
use craft_ui::printing::State as PrintState;
use egui::{Frame, Id, Margin, Ui};
use pubcraft_core::checker::{DesignIssue, run_design_checker};
use pubcraft_core::dates::Locale;
use pubcraft_core::model::*;
use pubcraft_core::ops::{AlignTo, Brush, Order};
use pubcraft_core::outline::{Points, has_points};
use pubcraft_core::session::Session;
use serde::{Deserialize, Serialize};

use crate::backstage::{Backstage, BackstageTab};
use crate::canvas::{Tool, View, Zoom};
use crate::commands as cmd;
use crate::dialogs::Dialog;
use crate::files::{After, Jobs, Purpose};
use crate::lang::{said, tr, trf};
use crate::panes::{AppPane, TaskPane};
use crate::proof::Proofing;
use crate::ribbon::Tab;
use crate::theme::{AppTheme, ContrastOverride, HighContrastPreference, SystemPreference, ThemeTokens, detect_system_high_contrast};

pub const DISCORD_URL: &str = "https://discord.gg/pWdJZzVZYd";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPrefs {
    pub theme: AppTheme,
    /// A fixed interface scale in percent. None follows the system text size at startup.
    pub ui_scale: Option<u16>,
    pub unit: MeasureUnit,
    /// The language of the window, by its code; empty for the computer's.
    pub language: String,
    pub show_rulers: bool,
    pub show_nav_pane: bool,
    /// The scratch area around the page shows what lies on it.
    pub show_scratch: bool,
    pub show_classic_menu: bool,
    pub check_spelling: bool,
    pub nav_width: f32,
    pub inspector_width: f32,
    pub recent: Vec<String>,
    pub last_folder: Option<String>,
    pub recent_fonts: Vec<String>,
    /// Sets of business information, by name. New publications start with the first.
    pub business: Vec<(String, BusinessInfo)>,
    /// The commands on the quick access bar.
    pub quick: Vec<String>,
    pub ribbon_order: Vec<Tab>,
    pub ribbon_hidden: Vec<Tab>,
    pub ribbon_commands: Vec<String>,
    /// The user's own shortcuts.
    pub shortcuts: craft_keymap::Overrides,
    /// How many older versions of each file are kept.
    pub versions: usize,
    /// Look for a newer release on GitHub when the window opens.
    pub check_updates: bool,
    /// The tag of a release the user chose to skip; it is not offered again when the window opens.
    pub skipped_update: String,
}

impl Default for UserPrefs {
    fn default() -> Self {
        Self {
            theme: AppTheme::PubcraftTeal,
            ui_scale: None,
            unit: MeasureUnit::Inches,
            language: String::new(),
            show_rulers: true,
            show_nav_pane: true,
            show_scratch: true,
            show_classic_menu: false,
            check_spelling: true,
            nav_width: 142.0,
            inspector_width: 264.0,
            recent: Vec::new(),
            last_folder: None,
            recent_fonts: Vec::new(),
            business: Vec::new(),
            ribbon_order: Tab::MAIN.to_vec(),
            ribbon_hidden: Vec::new(),
            ribbon_commands: Vec::new(),
            quick: [cmd::SAVE, cmd::UNDO, cmd::REDO].map(str::to_owned).to_vec(),
            shortcuts: craft_keymap::Overrides::default(),
            versions: 10,
            check_updates: true,
            skipped_update: String::new(),
        }
    }
}

impl Settings for UserPrefs {
    const APP_ID: &'static str = "pubcraft";
    const SCHEMA_VERSION: u32 = 2;
}

/// What the command line asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Startup {
    pub file: Option<PathBuf>,
    /// Take a picture of the window there and leave.
    pub screenshot: Option<PathBuf>,
    /// Which part of the window to show, for the pictures.
    pub scene: Option<String>,
    /// Answer scripts on this port of this computer.
    pub control: Option<u16>,
}

pub struct App {
    pub ctx: egui::Context,
    pub s: Session,
    pub view: View,
    pub tool: Tool,
    pub brush: Option<Brush>,
    pub own_blocks: Vec<crate::blocks::OwnBlock>,
    /// Sections folded together in the page pane, by their first page.
    pub folded: std::collections::HashSet<u64>,
    pub tab: Tab,
    pub backstage: Option<BackstageTab>,
    pub back: Backstage,
    pub task: Option<TaskPane>,
    pub dialogs: Vec<Dialog>,
    pub jobs: Jobs,
    pub print: PrintState,
    pub proof: Proofing,
    pub prefs: UserPrefs,
    pub theme: ThemeTokens,
    pub contrast_override: ContrastOverride,
    system_ui_scale: SystemPreference<u16>,
    contrast_watcher: SystemPreference<HighContrastPreference>,
    pub pics: crate::pictures::Pictures,
    pub align_to: AlignTo,
    /// Colour and width for table borders.
    pub pen: (Rgba, f32),
    pub issues: Vec<DesignIssue>,
    issues_of: u64,
    toast: Option<(String, f64)>,
    pub import_notice: Option<pubcraft_core::store::ImportReport>,
    pub(crate) import_details: bool,
    pane_states: [(AppPane, PaneState); 2],
    store: Option<SettingsStore<UserPrefs>>,
    pub keymap: Keymap,
    dispatcher: Dispatcher,
    shown: (Vec<u64>, &'static str),
    presses: u64,
    pub closing: bool,
    pub recover_at: f64,
    pub recovered: Option<u64>,
    /// A run that only takes a picture leaves settings and recovery alone.
    pub snapshot: bool,
    pub startup: Startup,
    /// A menu to show by itself, for pictures of it.
    pub posed_menu: Option<String>,
    frames: u32,
    capture: Option<craft_ui::capture::CaptureSlot>,
    pub control: Option<crate::control::Control>,
    pub updater: crate::update::Updater,
}

impl App {
    pub(crate) fn ui_locale(&self) -> Locale {
        Locale::from_language(crate::lang::now()).unwrap_or_default()
    }

    pub(crate) fn default_date_locale(&self) -> Locale {
        Locale::from_language(&self.s.doc.settings.language).unwrap_or_else(|| self.ui_locale())
    }

    pub fn new(ctx: &egui::Context, startup: Startup) -> Self {
        let snapshot = startup.screenshot.is_some();
        let (store, prefs) = if snapshot {
            (None, UserPrefs::default())
        } else {
            let (store, _) = SettingsStore::<UserPrefs>::open(Location::Auto);
            let prefs = store.get().clone();
            (Some(store), prefs)
        };
        // Pictures of the window and tests are the same on every computer.
        crate::lang::set(if snapshot { "en" } else { &prefs.language });
        let nav = PaneState::docked(Edge::Start, prefs.nav_width);
        let task = PaneState::docked(Edge::End, prefs.inspector_width);
        let contrast_override = if snapshot { ContrastOverride::Off } else { ContrastOverride::System };
        let system_contrast = if snapshot { HighContrastPreference::Off } else { detect_system_high_contrast() };
        let mut app = Self {
            ctx: ctx.clone(),
            s: Session::new(Publication::from_template(TemplateKind::BlankLetter)),
            view: View::default(),
            tool: Tool::Select,
            brush: None,
            own_blocks: crate::blocks::blocks_dir().filter(|_| !snapshot).map(|d| crate::blocks::read_all(&d)).unwrap_or_default(),
            folded: Default::default(),
            tab: Tab::Home,
            backstage: None,
            back: Backstage::default(),
            task: None,
            dialogs: Vec::new(),
            jobs: Jobs::default(),
            print: PrintState::default(),
            proof: Proofing::default(),
            theme: ThemeTokens::for_choice(prefs.theme, contrast_override.resolve(system_contrast)),
            contrast_override,
            system_ui_scale: SystemPreference::new(if snapshot { 100 } else { crate::theme::system_text_scale() }, crate::theme::system_text_scale),
            contrast_watcher: SystemPreference::new(system_contrast, detect_system_high_contrast),
            keymap: cmd::build_keymap(craft_keymap::Platform::current()).with_overrides(prefs.shortcuts.clone()),
            prefs,
            pics: crate::pictures::Pictures::default(),
            align_to: AlignTo::Selection,
            pen: ([40, 40, 40, 255], 1.0),
            issues: Vec::new(),
            issues_of: u64::MAX,
            toast: None,
            import_notice: None,
            import_details: false,
            pane_states: [(AppPane::PageNavigation, nav), (AppPane::Task, task)],
            store,
            dispatcher: Dispatcher::new(),
            shown: (Vec::new(), ""),
            presses: 0,
            closing: false,
            recover_at: 0.0,
            recovered: None,
            snapshot,
            startup: startup.clone(),
            posed_menu: None,
            frames: 0,
            capture: None,
            control: None,
            updater: crate::update::Updater::new(snapshot || cfg!(test)),
        };
        if let Some(port) = startup.control {
            match crate::control::start(port, pubcraft_mcp::key_file, ctx) {
                Ok(c) => {
                    println!("Pubcraft answers on 127.0.0.1:{}. The key is in {}", c.port, c.key_file.display());
                    app.control = Some(c);
                }
                Err(e) => app.fail("Control Channel", e),
            }
        }
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        crate::theme::add_symbols(ctx);
        pubcraft_fonts::FontDb::global().scan_in_background();
        if let Some(f) = &startup.file {
            app.open_path(f);
        } else if !snapshot {
            app.offer_recovery();
        }
        // A debug build, which `cargo run` makes, does not look by itself: it would be offered
        // every release. File > Options > Check Now still works in it.
        if !snapshot && app.prefs.check_updates && !cfg!(debug_assertions) {
            app.updater.check(ctx, false);
        }
        if let Some(scene) = &startup.scene {
            app.set_scene(scene);
        }
        app.refresh_theme();
        // The backend has yet to send a viewport size. Pass the initial factor directly so
        // egui sizes the first frame from the window, rather than rescaling its default rect.
        ctx.options_mut(|options| options.zoom_factor = app.interface_scale());
        app
    }

    pub fn save_prefs(&mut self) {
        if let Some(store) = &mut self.store {
            let _ = store.update(|p| *p = self.prefs.clone());
        }
    }

    /// A line in the status bar for a few seconds.
    pub fn say(&mut self, text: impl Into<String>) {
        let now = self.ctx.input(|i| i.time);
        self.toast = Some((said(&text.into()), now + 6.0));
        self.ctx.request_repaint_after_secs(6.1);
    }

    pub fn toast(&self) -> Option<&str> {
        let now = self.ctx.input(|i| i.time);
        self.toast.as_ref().filter(|t| t.1 > now).map(|t| t.0.as_str())
    }

    /// Something went wrong that the user has to know about.
    pub fn fail(&mut self, title: &str, text: impl Into<String>) {
        self.dialogs.push(Dialog::Message { title: title.to_owned(), text: said(&text.into()) });
    }

    /// Add objects where the user is looking.
    pub fn add(&mut self, label: &str, objects: Vec<PubObject>) -> Vec<u64> {
        let view = self.view.visible_page();
        self.tool = Tool::Select;
        self.s.add(label, objects, view)
    }

    /// The design checker's findings for the publication as it is now.
    pub fn check_design(&mut self) {
        if self.issues_of != self.s.revision {
            self.issues = run_design_checker(&self.s.doc);
            self.issues_of = self.s.revision;
        }
    }

    fn patch(&mut self, label: &str, p: CharPatch) {
        self.s.format(label, &p);
    }

    fn toggle(&mut self, label: &str, on: impl Fn(&pubcraft_core::layout::CharStyle) -> bool, make: impl Fn(bool) -> CharPatch) {
        if let Some((c, _)) = self.s.text_style() {
            self.patch(label, make(!on(&c)));
        }
    }

    fn resize_text(&mut self, f: impl Fn(f32) -> f32) {
        if let Some((c, _)) = self.s.text_style() {
            self.patch("Font Size", CharPatch { size: Some(f(c.size).clamp(0.5, 2000.0)), ..Default::default() });
        }
    }

    fn align_text(&mut self, a: TextAlign) {
        self.s.format_paras("Align Text", &ParaPatch { align: Some(a), ..Default::default() });
    }

    /// Whether a command can run now, and for one that toggles whether it is on.
    pub fn state_of(&self, id: &str) -> (bool, Option<bool>) {
        let picked = !self.s.selection.is_empty();
        let text = self.s.text_style().is_some();
        let g = &self.s.doc.guides;
        match id {
            cmd::UNDO => (self.s.undo_label().is_some(), None),
            cmd::REDO => (self.s.redo_label().is_some(), None),
            cmd::CUT | cmd::COPY => (self.s.can_copy(), None),
            cmd::DELETE | cmd::KEEP_BLOCK => (picked, None),
            cmd::SECTION => {
                let d = &self.s.doc;
                (!d.editing_master && d.active_page > 0, Some(d.pages.get(d.active_page).is_some_and(|p| p.section.is_some())))
            }
            cmd::DUPLICATE | cmd::COPY_FORMAT | cmd::OBJECT | cmd::HYPERLINK | cmd::LOCK | cmd::BRING_FRONT | cmd::SEND_BACK | cmd::BRING_FORWARD => {
                (picked, None)
            }
            cmd::SEND_BACKWARD | cmd::ROTATE_LEFT | cmd::ROTATE_RIGHT | cmd::FLIP_H | cmd::FLIP_V | cmd::UNGROUP | cmd::ZOOM_SELECTION => {
                (picked, None)
            }
            cmd::SCAN_PICTURE => (cfg!(target_os = "windows"), None),
            cmd::PICTURE_BEHIND | cmd::PICTURE_TILED => {
                (self.s.selected().is_some_and(|o| matches!(&o.kind, PubObjectKind::Picture(p) if p.image_png.is_some())), None)
            }
            cmd::EDIT_POINTS | cmd::EDIT_WRAP => {
                let which = if id == cmd::EDIT_WRAP { Points::Wrap } else { Points::Outline };
                (self.s.selected().is_some_and(|o| !o.locked && has_points(o, which)), Some(self.view.points.is_some_and(|p| p.which == which)))
            }
            cmd::PASTE_FORMAT => (picked && self.brush.is_some(), None),
            cmd::MOVE_INTO_TEXT => (self.s.can_move_into_text(), None),
            cmd::MOVE_OUT_OF_TEXT => (self.s.object_in_text().is_some(), None),
            cmd::GROUP => (self.s.selection.len() > 1, None),
            cmd::TEXT_BOX => (true, Some(self.tool == Tool::TextBox)),
            cmd::RECTANGLE => (true, Some(self.tool == Tool::Shape("rect"))),
            cmd::BREAK_LINK => (self.s.selected().and_then(|o| self.s.doc.link_to_break(o.id)).is_some(), None),
            cmd::NARROWER | cmd::WIDER | cmd::SHORTER | cmd::TALLER => (
                self.tool == Tool::Select
                    && self.s.edit.is_none()
                    && self.s.selected().is_some_and(|o| !o.locked && matches!(o.kind, PubObjectKind::Shape(_) | PubObjectKind::TextBox(_))),
                None,
            ),
            cmd::FONT | cmd::PARAGRAPH | cmd::CLEAR_FORMAT => (text, None),
            cmd::TRANSLATE => (self.s.edit.as_ref().is_some_and(|e| e.ed.has_selection()), None),
            cmd::DELETE_PAGE => (self.s.doc.pages.len() > 1, None),
            cmd::MASTER => (true, Some(self.s.doc.editing_master)),
            cmd::SPREAD => (true, Some(self.s.doc.two_page_spread)),
            cmd::RULERS => (true, Some(self.prefs.show_rulers)),
            cmd::GUIDES => (true, Some(g.show_guides)),
            cmd::BOUNDARIES => (true, Some(g.show_boundaries)),
            cmd::SNAP_GUIDES => (true, Some(g.snap_to_guides)),
            cmd::SNAP_OBJECTS => (true, Some(g.snap_to_objects)),
            cmd::BASELINES => (true, Some(self.s.doc.settings.baselines.show)),
            cmd::SCRATCH => (true, Some(self.prefs.show_scratch)),
            cmd::NAV_PANE => (true, Some(self.prefs.show_nav_pane)),
            cmd::GRAPHICS => (true, Some(self.task == Some(TaskPane::Graphics))),
            cmd::CHECKER => (true, Some(self.task == Some(TaskPane::Checker))),
            cmd::MERGE_PREVIEW => (!self.s.doc.mail_merge.rows.is_empty(), Some(self.s.doc.mail_merge.preview)),
            cmd::MERGE_SEND => (!self.s.doc.mail_merge.included().is_empty(), None),
            _ => (true, None),
        }
    }

    /// Change a view setting kept in the publication, which is not an edit to undo.
    fn set_view(&mut self, f: impl FnOnce(&mut Publication)) {
        f(&mut self.s.doc);
        self.s.revision += 1;
    }

    pub fn run(&mut self, id: &str) {
        if !self.state_of(id).0 {
            return;
        }
        match id {
            cmd::NEW => self.backstage = Some(BackstageTab::New),
            cmd::OPEN => self.leave(After::OpenDialog),
            cmd::SAVE => self.save(After::Nothing),
            cmd::SAVE_AS => self.ask_file(Purpose::SaveAs(After::Nothing)),
            cmd::EXPORT | cmd::EXPORT_PDF => self.backstage = Some(BackstageTab::Export),
            cmd::PRINT => self.backstage = Some(BackstageTab::Print),
            cmd::CHECK_UPDATES => self.check_for_updates(),
            cmd::QUIT => self.leave(After::Close),

            cmd::UNDO => {
                self.s.undo();
            }
            cmd::REDO => {
                self.s.redo();
            }
            cmd::CUT => {
                if let Some(t) = self.s.cut() {
                    self.ctx.copy_text(t);
                }
            }
            cmd::COPY => {
                if let Some(t) = self.s.copy() {
                    self.ctx.copy_text(t);
                }
            }
            // The text comes back as an event of its own.
            cmd::PASTE => self.ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            cmd::PASTE_PLAIN => {
                self.view.paste_plain = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            cmd::COPY_FORMAT => self.pick_up_format(),
            cmd::PASTE_FORMAT => self.paint_format(),
            cmd::DUPLICATE => self.s.duplicate(),
            cmd::DELETE if self.pen_key(egui::Key::Delete) => {}
            cmd::DELETE => self.s.erase(true, false),
            cmd::SELECT_ALL => self.s.select_all(),
            cmd::FIND => self.open_find(false),
            cmd::REPLACE => self.open_find(true),
            cmd::GO_TO_PAGE => self.dialogs.push(Dialog::GoToPage((self.s.doc.active_page + 1).to_string())),

            cmd::INSERT_PAGE => {
                let at = self.s.doc.active_page;
                self.s.change("Insert Page", |m| m.doc.add_blank_page(at));
                self.s.select(Vec::new());
            }
            cmd::INSERT_PAGES => self.dialogs.push(Dialog::InsertPages { count: 1, after: true, copy: false }),
            cmd::DUPLICATE_PAGE => {
                let at = self.s.doc.active_page;
                self.s.change("Duplicate Page", |m| m.doc.copy_page(at));
            }
            cmd::DELETE_PAGE => {
                let at = self.s.doc.active_page;
                self.s.change("Delete Page", |m| m.doc.remove_page(at));
            }
            cmd::RENAME_PAGE => self.dialogs.push(Dialog::page_options(&self.s.doc)),
            cmd::TEXT_BOX => self.arm_drawing(Tool::TextBox),
            cmd::RECTANGLE => self.arm_drawing(Tool::Shape("rect")),
            cmd::BREAK_LINK => {
                if let Some(from) = self.s.selected().and_then(|o| self.s.doc.link_to_break(o.id)) {
                    self.s.stop_editing();
                    self.s.change("Break Link", |m| m.doc.break_link(from));
                }
            }
            cmd::NARROWER | cmd::WIDER | cmd::SHORTER | cmd::TALLER => {
                let axis = if matches!(id, cmd::NARROWER | cmd::WIDER) { 2 } else { 3 };
                let step = if matches!(id, cmd::NARROWER | cmd::SHORTER) { -9.0 } else { 9.0 };
                self.s.update("Resize", |o| {
                    let size = o.rect_pt[axis];
                    if step > 0.0 || size > 4.0 {
                        o.rect_pt[axis] = (size + step).max(4.0);
                    }
                });
            }
            cmd::PICTURE => self.ask_file(Purpose::Picture),
            cmd::ONLINE_PICTURE => self.open_online_pictures(),
            cmd::SCAN_PICTURE => self.open_scan_picture(),
            cmd::PICTURE_FRAME => {
                let o = self.s.doc.new_picture_frame([0.0, 0.0, 180.0, 130.0]);
                self.add("Picture Placeholder", vec![o]);
            }
            cmd::TABLE => self.dialogs.push(Dialog::Table { rows: 4, cols: 3 }),
            cmd::WORD_ART => {
                let o = self.s.doc.new_word_art("Your Text Here", 0);
                self.add("WordArt", vec![o]);
                self.edit_special();
            }
            cmd::QR_CODE => self.dialogs.push(Dialog::QrCode(String::new())),
            cmd::TEXT_FILE => self.ask_file(Purpose::TextFile),
            cmd::SYMBOL => self.dialogs.push(Dialog::Symbol { font: String::new(), block: 0, find: String::new() }),
            cmd::DATE_TIME => self.dialogs.push(Dialog::DateTime { update: false, locale: self.default_date_locale() }),
            cmd::HYPERLINK => self.open_hyperlink(),
            cmd::BOOKMARK => self.open_bookmark(),
            cmd::BUSINESS_INFO => {
                let now = self.s.doc.business_info.clone();
                let name = self.prefs.business.iter().find(|b| b.1 == now).map(|b| b.0.clone()).unwrap_or_default();
                self.dialogs.push(Dialog::Business(Box::new((now, name))));
            }
            cmd::KEEP_BLOCK => {
                let category = pubcraft_core::gallery::PartCategory::Headings;
                self.dialogs.push(Dialog::KeepBlock { name: String::new(), category });
            }
            cmd::SECTION => {
                let at = self.s.doc.active_page;
                self.s.change("Section", |m| {
                    if let Some(p) = m.doc.pages.get_mut(at) {
                        p.section = if p.section.is_some() { None } else { Some(PageSection::default()) };
                    }
                });
            }

            cmd::FONT => self.open_font(),
            cmd::PARAGRAPH => self.open_paragraph(),
            cmd::OBJECT => self.open_object(),
            cmd::BOLD => self.toggle("Bold", |c| c.bold, |v| CharPatch { bold: Some(v), ..Default::default() }),
            cmd::ITALIC => self.toggle("Italic", |c| c.italic, |v| CharPatch { italic: Some(v), ..Default::default() }),
            cmd::UNDERLINE => self.toggle("Underline", |c| c.underline, |v| CharPatch { underline: Some(v), ..Default::default() }),
            cmd::SUBSCRIPT | cmd::SUPERSCRIPT => {
                let want = if id == cmd::SUBSCRIPT { Baseline::Subscript } else { Baseline::Superscript };
                self.toggle(
                    "Baseline",
                    move |c| c.baseline == want,
                    move |v| CharPatch { baseline: Some(if v { want } else { Baseline::Normal }), ..Default::default() },
                );
            }
            cmd::SMALL_CAPS => {
                self.toggle(
                    "Small Caps",
                    |c| c.caps == Caps::SmallCaps,
                    |v| CharPatch { caps: Some(if v { Caps::SmallCaps } else { Caps::None }), ..Default::default() },
                );
            }
            cmd::LARGER => self.resize_text(|s| TextBoxData::step_size(s, true)),
            cmd::SMALLER => self.resize_text(|s| TextBoxData::step_size(s, false)),
            cmd::POINT_UP => self.resize_text(|s| s + 1.0),
            cmd::POINT_DOWN => self.resize_text(|s| (s - 1.0).max(1.0)),
            cmd::CLEAR_FORMAT => self.s.clear_formatting(),
            cmd::ALIGN_LEFT => self.align_text(TextAlign::Left),
            cmd::ALIGN_CENTER => self.align_text(TextAlign::Center),
            cmd::ALIGN_RIGHT => self.align_text(TextAlign::Right),
            cmd::ALIGN_JUSTIFY => self.align_text(TextAlign::Justify),

            cmd::BRING_FRONT => self.s.reorder(Order::Front),
            cmd::SEND_BACK => self.s.reorder(Order::Back),
            cmd::BRING_FORWARD => self.s.reorder(Order::Forward),
            cmd::SEND_BACKWARD => self.s.reorder(Order::Backward),
            cmd::GROUP => self.s.group(),
            cmd::UNGROUP => self.s.ungroup(),
            cmd::BACKGROUND_PICTURE => self.ask_file(Purpose::BackgroundPicture),
            cmd::PICTURE_BEHIND | cmd::PICTURE_TILED => {
                if !self.s.picture_to_background(id == cmd::PICTURE_TILED) {
                    self.say("Select a picture first.");
                }
            }
            cmd::ROTATE_RIGHT => self.s.rotate(90.0),
            cmd::ROTATE_LEFT => self.s.rotate(-90.0),
            cmd::FLIP_H => self.s.flip(true),
            cmd::FLIP_V => self.s.flip(false),
            cmd::MOVE_INTO_TEXT => {
                if let Err(e) = self.s.move_into_text(InlinePlace::Line) {
                    self.fail("Move into Text", e);
                }
            }
            cmd::MOVE_OUT_OF_TEXT => _ = self.s.move_out_of_text(),
            cmd::EDIT_POINTS => self.edit_points(Points::Outline),
            cmd::EDIT_WRAP => self.edit_points(Points::Wrap),
            cmd::LOCK => {
                let ids = self.s.selection.clone();
                let lock = !self.s.selected_objects().all(|o| o.locked);
                self.s.change(if lock { "Lock" } else { "Unlock" }, |m| {
                    let list = m.doc.objects_mut().into_iter().flatten();
                    list.filter(|o| ids.contains(&o.id)).for_each(|o| o.locked = lock);
                });
            }

            cmd::PAGE_SETUP => self.dialogs.push(Dialog::page_setup(&self.s.doc)),
            cmd::LAYOUT_GUIDES => self.dialogs.push(Dialog::guides(&self.s.doc)),
            cmd::MASTER => {
                self.s.select(Vec::new());
                let at = self.s.doc.active_page;
                let on = !self.s.doc.editing_master;
                let master = self.s.doc.pages.get(at).and_then(|p| p.master_id).or(self.s.doc.masters.first().map(|m| m.id));
                self.set_view(|d| {
                    if let Some(p) = d.pages.get_mut(at) {
                        p.master_id = p.master_id.or(master);
                    }
                    d.editing_master = on;
                });
                self.tab = if on { Tab::Master } else { Tab::Home };
            }
            cmd::SPREAD => {
                self.set_view(|d| d.two_page_spread = !d.two_page_spread);
                self.view.zoom_to(Zoom::Page);
            }
            cmd::RULERS => {
                self.prefs.show_rulers = !self.prefs.show_rulers;
                self.save_prefs();
            }
            cmd::SCRATCH => {
                self.prefs.show_scratch = !self.prefs.show_scratch;
                self.s.revision += 1;
                self.save_prefs();
            }
            cmd::GUIDES => self.set_view(|d| d.guides.show_guides = !d.guides.show_guides),
            cmd::BOUNDARIES => self.set_view(|d| d.guides.show_boundaries = !d.guides.show_boundaries),
            cmd::BASELINES => self.set_view(|d| d.settings.baselines.show = !d.settings.baselines.show),
            cmd::SNAP_GUIDES => self.set_view(|d| d.guides.snap_to_guides = !d.guides.snap_to_guides),
            cmd::SNAP_OBJECTS => self.set_view(|d| d.guides.snap_to_objects = !d.guides.snap_to_objects),
            cmd::NAV_PANE => {
                self.prefs.show_nav_pane = !self.prefs.show_nav_pane;
                self.save_prefs();
            }
            cmd::GRAPHICS => self.toggle_task(TaskPane::Graphics),
            cmd::MACROS => self.open_macros(),
            cmd::CHECKER => self.toggle_task(TaskPane::Checker),
            cmd::ZOOM_IN => self.view.zoom_step(true),
            cmd::ZOOM_OUT => self.view.zoom_step(false),
            cmd::ZOOM_FIT => self.view.zoom_to(Zoom::Page),
            cmd::ZOOM_WIDTH => self.view.zoom_to(Zoom::Width),
            cmd::ZOOM_100 => self.view.zoom_to(Zoom::Percent(100.0)),
            cmd::ZOOM_SELECTION => {
                if let Some(b) = self.s.doc.bounds_of(&self.s.selection) {
                    self.view.zoom_to(Zoom::Area(b));
                }
            }

            cmd::MERGE_RECIPIENTS => self.dialogs.push(Dialog::recipients()),
            cmd::MERGE_PREVIEW => self.set_view(|d| d.mail_merge.preview = !d.mail_merge.preview),
            cmd::SEND_MAIL => self.dialogs.push(Dialog::mail(&self.s.doc, false)),
            cmd::MERGE_FINISH => self.dialogs.push(Dialog::FinishMerge),
            cmd::MERGE_SEND => self.dialogs.push(Dialog::mail_delivery(&self.s.doc, None)),

            cmd::SPELLING => self.open_spelling(),
            cmd::THESAURUS => self.open_thesaurus(),
            cmd::DICTIONARY => self.open_dictionary(),
            cmd::TRANSLATE => self.open_translation(),
            cmd::WORD_COUNT => {
                let d = &self.s.doc;
                let letters: usize = pubcraft_core::export::plain_text(d).chars().filter(|c| !c.is_control()).count();
                let text = trf(
                    "Pages: {pages}\nWords: {words}\nCharacters: {letters}",
                    &[("pages", &d.pages.len()), ("words", &d.word_count()), ("letters", &letters)],
                );
                self.dialogs.push(Dialog::Message { title: "Word Count".into(), text });
            }
            cmd::HELP_DISCORD => self.ctx.open_url(egui::OpenUrl::new_tab(DISCORD_URL)),
            _ => {}
        }
    }

    pub fn toggle_task(&mut self, t: TaskPane) {
        self.task = if self.task == Some(t) { None } else { Some(t) };
    }

    /// Take the look of the selection for the format painter.
    pub fn pick_up_format(&mut self) {
        self.brush = match (&self.s.edit, self.s.text_style()) {
            (Some(_), Some((c, p))) => Some(Brush::of_text(&c, &p)),
            _ => self.s.selected_objects().next().map(Brush::of_object),
        };
    }

    pub fn paint_format(&mut self) {
        let Some(b) = self.brush.clone() else { return };
        if self.s.edit.is_some() {
            if let Some(c) = &b.chars {
                self.s.format("Format Painter", c);
            }
            if let Some(p) = b.para.as_ref().filter(|_| !self.s.edit.as_ref().is_some_and(|e| e.ed.has_selection())) {
                self.s.format_paras("Format Painter", p);
            }
        } else {
            self.s.update("Format Painter", |o| b.paint(o));
        }
    }

    pub fn fill_with(&mut self, fill: Option<FillStyle>) {
        self.s.update("Fill", |o| match &mut o.kind {
            PubObjectKind::Shape(s) => (s.style.fill, s.fill_end) = (fill.clone(), None),
            PubObjectKind::TextBox(_) => o.props.fill = fill.clone(),
            PubObjectKind::WordArt(w) => w.style.fill = fill.clone(),
            _ => {}
        });
    }

    pub fn fill_color(&mut self, c: Rgba) {
        self.s.update("Fill", |o| match &mut o.kind {
            PubObjectKind::Shape(s) => (s.fill, s.style.fill, s.fill_end) = (c, None, None),
            PubObjectKind::TextBox(t) => (t.fill, o.props.fill) = (c, None),
            PubObjectKind::WordArt(w) => (w.fill, w.style.fill) = (c, None),
            _ => {}
        });
    }

    /// Outline colour, width and dashes; what is `None` stays.
    pub fn outline(&mut self, color: Option<Rgba>, width: Option<f32>, dash: Option<DashKind>) {
        let set = |c: &mut Rgba, w: &mut f32| {
            if let Some(n) = color {
                *c = n;
                if *w <= 0.0 && n[3] > 0 {
                    *w = 0.75;
                }
            }
            if let Some(n) = width {
                *w = n;
                if n > 0.0 && c[3] == 0 {
                    *c = [40, 40, 40, 255];
                }
            }
        };
        self.s.update("Outline", |o| match &mut o.kind {
            PubObjectKind::Shape(s) => {
                set(&mut s.stroke, &mut s.stroke_width);
                if let Some(d) = dash {
                    (s.style.dash, s.dashed) = (d, false);
                }
            }
            PubObjectKind::TextBox(t) => {
                set(&mut t.stroke, &mut t.stroke_width);
                o.props.dash = dash.unwrap_or(o.props.dash);
            }
            PubObjectKind::Picture(p) => {
                set(&mut p.border_color, &mut p.border_width);
                o.props.dash = dash.unwrap_or(o.props.dash);
            }
            PubObjectKind::WordArt(w) => set(&mut w.outline, &mut w.style.outline_width),
            PubObjectKind::Table(t) => set(&mut t.border_color, &mut t.border_width),
            PubObjectKind::BuildingBlock(_) => {}
        });
    }

    pub fn set_background(&mut self, color: PageBackground, fill: Option<FillStyle>) {
        self.s.change("Background", |m| {
            m.doc.set_background(color, fill);
        });
    }

    pub fn use_font(&mut self, family: &str) {
        self.patch("Font", CharPatch { font: Some(family.to_owned()), ..Default::default() });
        self.prefs.recent_fonts.retain(|f| f != family);
        self.prefs.recent_fonts.insert(0, family.to_owned());
        self.prefs.recent_fonts.truncate(6);
        self.save_prefs();
    }

    /// The contextual tabs follow what gets selected.
    fn follow_selection(&mut self) {
        let kind = match self.s.selected().map(|o| &o.kind) {
            _ if self.s.selection.is_empty() => "",
            Some(k) => k.type_name(),
            None => "Several",
        };
        if self.shown.0 == self.s.selection && self.shown.1 == kind {
            return;
        }
        self.shown = (self.s.selection.clone(), kind);
        if !Tab::shown_for(self).contains(&self.tab) {
            self.tab = Tab::Home;
        }
    }

    /// Take the keys that belong to the ribbon's key tips.
    fn key_tips(&mut self) {
        use crate::keytips::{Step, begin_frame, suspend};
        if !self.dialogs.is_empty() {
            return suspend(&self.ctx);
        }
        let tabs = Tab::shown_for(self);
        match begin_frame(&self.ctx, |c| tabs.iter().find(|t| t.key() == c).map(|t| t.label())) {
            Some(Step::File) => self.backstage = Some(BackstageTab::Info),
            Some(Step::Tab(name)) => self.tab = tabs.into_iter().find(|t| t.label() == name).unwrap_or(self.tab),
            None => {}
        }
        // A window that poses for a picture is not the one with the keyboard.
        if self.startup.screenshot.is_some() && self.startup.scene.as_deref().is_some_and(|s| s.split(',').any(|p| p == "tips")) {
            crate::keytips::open(&self.ctx, crate::keytips::Level::Commands);
        }
    }

    fn keys(&mut self) {
        // Menus and text fields take the keyboard first.
        if !self.dialogs.iter().all(Dialog::lets_keys_through) || self.ctx.text_edit_focused() || self.backstage.is_some() {
            return;
        }
        // `typing` is for egui's own text fields, which keep Ctrl+Z and Ctrl+A to themselves. Text
        // on the page undoes through the document, so only keys that type stay with it.
        let editing = self.s.edit.is_some();
        let can_resize = self.state_of(cmd::WIDER).0;
        let (d, k) = (&mut self.dispatcher, &self.keymap);
        let hits = self.ctx.input_mut(|i| {
            d.dispatch_filtered(i, k, &Active::NONE, |h| {
                (can_resize || !matches!(h.command.id.as_str(), cmd::NARROWER | cmd::WIDER | cmd::SHORTER | cmd::TALLER))
                    && (!editing || !h.trigger.chord.is_plain() || h.trigger.chord.is_function_key())
            })
        });
        for h in hits {
            self.run(h.command.id.as_str());
        }
    }

    fn refresh_theme(&mut self) {
        let system = if !self.snapshot && self.contrast_override == ContrastOverride::System {
            let focused = self.ctx.input(|i| i.focused);
            self.contrast_watcher.poll(&self.ctx, focused)
        } else {
            self.contrast_watcher.current()
        };
        self.theme = ThemeTokens::for_choice(self.prefs.theme, self.contrast_override.resolve(system));
        self.theme.apply_to_ctx(&self.ctx);
    }

    fn interface_scale(&self) -> f32 {
        f32::from(self.prefs.ui_scale.unwrap_or(self.system_ui_scale.current()).clamp(100, 200)) / 100.0
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = self.ctx.clone();
        self.take_picture();
        self.refresh_theme();
        if !self.snapshot && self.prefs.ui_scale.is_none() && cfg!(any(target_os = "windows", target_os = "linux")) {
            self.system_ui_scale.poll(&ctx, ctx.input(|i| i.focused));
            ctx.request_repaint_after_secs(3.0);
        }
        ctx.set_zoom_factor(self.interface_scale());
        self.view.set_interface_scale(ctx.zoom_factor());
        let platform = keymap_platform(&ctx);
        if self.keymap.platform() != platform {
            self.keymap = cmd::build_keymap(platform).with_overrides(self.prefs.shortcuts.clone());
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing && !self.snapshot && self.s.doc.dirty {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leave(After::Close);
        }
        // What is dragged in one press is one step to undo.
        let (pressed, down) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_down() || i.pointer.any_released()));
        self.presses += u64::from(pressed);
        self.s.press = if down { self.presses } else { 0 };
        self.poll_jobs();
        self.poll_updates();
        self.answer_requests();
        self.auto_recover();
        self.take_drops();
        if self.s.doc.dirty && self.recovered.is_none() && self.recover_at == 0.0 {
            self.recover_at = ctx.input(|i| i.time) + 120.0;
        }

        if let Some(tab) = self.backstage {
            crate::keytips::suspend(&ctx);
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.dialogs.is_empty() {
                self.backstage = None;
            }
            self.show_backstage(ui, tab);
            self.show_dialogs();
            return;
        }
        self.key_tips();
        let edits = self.view.composer.update(&ctx, self.s.edit.is_some() && self.dialogs.iter().all(Dialog::lets_keys_through));
        self.keys();
        self.follow_selection();
        self.show_ribbon(ui);
        self.show_import_notice(ui);
        crate::keytips::paint(&ctx, &self.theme);
        self.show_status_bar(ui);
        self.show_panes(ui);
        egui::CentralPanel::default().frame(Frame::new().fill(self.theme.workspace_bg)).show(ui, |ui| self.show_canvas(ui, edits));
        self.show_dialogs();
        self.show_posed_menu(&ctx);
    }

    fn show_panes(&mut self, ui: &mut Ui) {
        let mut open = Vec::new();
        if self.prefs.show_nav_pane {
            open.push(AppPane::PageNavigation);
        }
        if self.task.is_some() {
            open.push(AppPane::Task);
        }
        let states = self.pane_states;
        let out = PaneHost::new(Id::unique("pubcraft_panes")).policy(SidePolicy::Columns).max_fraction(0.35).body_margin(Margin::same(6)).show(
            ui,
            &open,
            |p| states.iter().find(|(pane, _)| pane == p).map(|(_, s)| *s),
            self,
        );
        for req in out.requests {
            let mut with = |p: AppPane, f: &dyn Fn(&mut PaneState)| {
                if let Some((_, s)) = self.pane_states.iter_mut().find(|(pane, _)| *pane == p) {
                    f(s);
                }
            };
            match req {
                PaneRequest::Close(AppPane::PageNavigation) => {
                    self.prefs.show_nav_pane = false;
                    self.save_prefs();
                }
                PaneRequest::Close(AppPane::Task) => self.task = None,
                PaneRequest::Place(p, place) => with(p, &|s| s.place = place),
                PaneRequest::FloatRect(p, r) => with(p, &|s| s.float_rect = Some(r)),
                PaneRequest::Resize(p, size) => {
                    with(p, &|s| s.size = Some(size));
                    match p {
                        AppPane::PageNavigation => self.prefs.nav_width = size,
                        AppPane::Task => self.prefs.inspector_width = size,
                    }
                }
                PaneRequest::Focus(_) | PaneRequest::Before(..) => {}
            }
        }
    }

    pub fn menu_bar(&self) -> craft_menu::MenuBar {
        cmd::build_menu_bar(&self.keymap, |id| self.state_of(id))
    }

    /// A command's shortcut as shown in tips.
    /// A command's first shortcut, as this computer writes it.
    pub fn keys_of(&self, id: &str) -> Option<String> {
        let first = self.keymap.bindings(&id.into()).into_iter().next()?;
        Some(first.trigger.display(self.keymap.platform()))
    }

    /// A command's name and shortcut.
    pub fn tip(&self, id: &str) -> String {
        let title = if id == cmd::HELP_DISCORD {
            trf("Join the Pubcraft Discord community ({url})", &[("url", &DISCORD_URL)])
        } else {
            cmd::COMMANDS.iter().find(|c| c.0 == id).map_or("", |c| tr(c.1)).trim_end_matches("...").to_owned()
        };
        self.keys_of(id).map_or(title.clone(), |k| format!("{title} ({k})"))
    }

    // -----------------------------------------------------------------------------------------
    // Pictures of the window
    // -----------------------------------------------------------------------------------------

    /// Bring up one part of the window, for `--scene`.
    fn set_scene(&mut self, scene: &str) {
        for part in scene.split(',') {
            if let Some(("lang", value)) = part.split_once('=') {
                crate::lang::set(value);
                crate::theme::add_symbols(&self.ctx);
            }
        }
        for part in scene.split(',') {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            match name {
                "template" => {
                    if let Some(k) = TemplateKind::ALL.iter().find(|k| format!("{k:?}").eq_ignore_ascii_case(value)) {
                        self.show_document(Publication::from_template_with_locale(*k, self.ui_locale()));
                    }
                }
                "lang" => {}
                "ui-scale" if self.snapshot => self.prefs.ui_scale = value.parse().ok(),
                "page" => self.s.go_to_page(value.parse::<usize>().unwrap_or(1).saturating_sub(1)),
                "select" => {
                    let n = value.parse::<usize>().unwrap_or(0);
                    let id = self.s.doc.objects().get(n).map(|o| o.id);
                    self.s.select(id.into_iter().collect());
                    self.follow_selection();
                }
                "edit" => {
                    let n = value.parse::<usize>().unwrap_or(0);
                    if let Some(id) = self.s.doc.objects().get(n).map(|o| o.id) {
                        if self.s.start_editing(id, None) {
                            self.s.select_all();
                        }
                        self.follow_selection();
                    }
                }
                "tab" => {
                    if let Some(t) = Tab::ALL.iter().find(|t| t.label().replace(' ', "").eq_ignore_ascii_case(value)) {
                        self.tab = *t;
                    }
                }
                "backstage" => self.backstage = BackstageTab::ALL.into_iter().find(|t| t.label().replace(' ', "").eq_ignore_ascii_case(value)),
                "run" => self.run(value),
                "shortcuts" => self.dialogs.push(Dialog::Shortcuts(Box::default())),
                "menu" => self.posed_menu = Some(value.to_owned()),
                "theme" => match value {
                    "dark" => self.prefs.theme = AppTheme::DarkStudio,
                    "teal" => self.prefs.theme = AppTheme::PubcraftTeal,
                    "high-contrast" | "high_contrast" | "high-contrast-dark" | "hc-dark" => {
                        self.contrast_override = ContrastOverride::Dark;
                    }
                    "high-contrast-light" | "hc-light" => self.contrast_override = ContrastOverride::Light,
                    _ => self.prefs.theme = AppTheme::ClassicGray,
                },
                "contrast" => match value {
                    "high" | "dark" | "high-dark" | "hc" => self.contrast_override = ContrastOverride::Dark,
                    "high-light" | "light" | "hc-light" => self.contrast_override = ContrastOverride::Light,
                    "normal" | "off" => self.contrast_override = ContrastOverride::Off,
                    "system" | "auto" => self.contrast_override = ContrastOverride::System,
                    _ => {}
                },
                "update" => {
                    self.updater.set(crate::update::Status::Available(Box::new(crate::update::posed(value))));
                    self.dialogs.push(Dialog::Update);
                }
                _ => {}
            }
        }
        self.refresh_theme();
    }

    fn take_picture(&mut self) {
        let Some(target) = self.startup.screenshot.clone() else { return };
        self.frames += 1;
        let ctx = self.ctx.clone();
        if let Some(result) = self.capture.as_ref().and_then(craft_ui::capture::CaptureSlot::take) {
            match result {
                Ok(img) => {
                    let _ = target.parent().filter(|p| !p.as_os_str().is_empty()).map(std::fs::create_dir_all);
                    let bytes: Vec<u8> = img.pixels.iter().flat_map(egui::Color32::to_array).collect();
                    if let Err(e) = image::save_buffer(&target, &bytes, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8) {
                        eprintln!("The picture could not be saved: {e}");
                    }
                }
                Err(e) => eprintln!("The window could not be captured: {e}"),
            }
            (self.startup.screenshot, self.capture) = (None, None);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.frames >= 40 && self.capture.is_none() {
            let (slot, data) = craft_ui::capture::CaptureSlot::new(&ctx, egui::ViewportId::ROOT, 64 << 20);
            self.capture = Some(slot);
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(data));
        }
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_prefs();
        self.updater.finish();
    }
}
