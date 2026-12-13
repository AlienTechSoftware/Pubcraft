use std::path::{Path, PathBuf};
use std::sync::mpsc;

use craft_keymap::{
    Active, CommandRef, Keymap,
    egui::{Dispatcher, platform as keymap_platform},
};
use craft_menu::{Gate, MenuBarUi};
use craft_print::{Duplex as PrintDuplex, Job as PrintJob, Scaling as PrintScaling};
use craft_settings::{Location, Settings, SettingsStore};
use craft_ui::ComboBox;
use craft_ui::buttons::IconButton;
use craft_ui::panes::{Edge, PaneContent, PaneHost, PaneRequest, PaneState, SidePolicy};
use craft_ui::printing::{
    Discover as PrintDiscover, Duplex as UiDuplex, Labels as PrintLabels, Printer as UiPrinter,
    State as PrintState,
};
use craft_ui::tabs::fit_whole;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Rect, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use serde::{Deserialize, Serialize};

use crate::canvas::{ActiveTool, CanvasState, paint_page_thumbnail, show_canvas};
use crate::checker::{DesignIssue, IssueSeverity, run_design_checker};
use crate::commands::*;
use crate::icons::icon_source;
use crate::model::{
    BuildingBlockData, BuildingBlockKind, ColorSchemeId, FormatBrush, MailMergeRecipient, Margins,
    MeasureUnit, Orientation, PageBackground, PageSizePreset, PictureData, PlaceholderArt,
    PubObject, PubObjectKind, Publication, ShapeData, ShapeKind, TableData, TemplateKind,
    TextAlign, TextBoxData, TextStylePreset, WordArtData,
};
use crate::pdf_export::{export_pdf_to_path, render_publication_pdf};
use crate::theme::{AppTheme, ThemeTokens};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPrefs {
    pub theme: AppTheme,
    pub unit: MeasureUnit,
    pub show_rulers: bool,
    pub show_nav_pane: bool,
    pub show_inspector: bool,
    pub nav_width: f32,
    pub inspector_width: f32,
}

impl Default for UserPrefs {
    fn default() -> Self {
        Self {
            theme: AppTheme::PublisherTeal,
            unit: MeasureUnit::Inches,
            show_rulers: true,
            show_nav_pane: true,
            show_inspector: false,
            nav_width: 142.0,
            inspector_width: 264.0,
        }
    }
}

impl Settings for UserPrefs {
    const APP_ID: &'static str = "craft-publisher";
    const SCHEMA_VERSION: u32 = 2;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonTab {
    Home,
    Insert,
    PageDesign,
    Mailings,
    Review,
    View,
    Help,
    Format,
}

impl RibbonTab {
    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Insert => "Insert",
            Self::PageDesign => "Page Design",
            Self::Mailings => "Mailings",
            Self::Review => "Review",
            Self::View => "View",
            Self::Help => "Help",
            Self::Format => "Format",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackstageTab {
    Info,
    New,
    Open,
    SaveAs,
    Print,
    Export,
    Options,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppPane {
    PageNavigation,
    Inspector,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorTab {
    Properties,
    BuildingBlocks,
    DesignChecker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalDialog {
    PageSetup,
    FindReplace,
    InsertPicture,
    MailMergeRecipients,
    BusinessInfoEditor,
    RenamePage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlignOp {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
    DistributeH,
    DistributeV,
}

pub struct PublisherApp {
    pub pub_doc: Publication,
    pub undo_stack: Vec<Publication>,
    pub redo_stack: Vec<Publication>,
    pub clipboard: Vec<PubObject>,
    pub format_brush: Option<FormatBrush>,
    pub canvas: CanvasState,
    pub ribbon_tab: RibbonTab,
    pub backstage: Option<BackstageTab>,
    pub template_search: String,
    pub inspector_tab: InspectorTab,
    pub pane_states: [(AppPane, PaneState); 2],
    pub prefs: UserPrefs,
    pub settings_store: Option<SettingsStore<UserPrefs>>,
    pub keymap: Keymap,
    pub modal: Option<ModalDialog>,
    pub print_state: PrintState,
    pub issues: Vec<DesignIssue>,
    pub path_input: String,
    pub picture_path_input: String,
    pub find_query: String,
    pub replace_with: String,
    pub rename_page_buf: String,
    pub context_menu_pos: Option<egui::Pos2>,
    pub status_toast: Option<String>,
    pub show_classic_menu: bool,
    pub screenshot_target: Option<PathBuf>,
    pub screenshot_frames: u32,
    pub capture_slot: Option<craft_ui::capture::CaptureSlot>,
    pub capture_sent: bool,
    pub screenshot_done: bool,
}

impl PublisherApp {
    pub fn new(screenshot_target: Option<PathBuf>) -> Self {
        let (store, _) = SettingsStore::<UserPrefs>::open(Location::Auto);
        let mut prefs = store.get().clone();
        if screenshot_target.is_some() {
            // Keep clean default reference layout for automated screenshot verification.
            prefs.theme = AppTheme::PublisherTeal;
            prefs.show_nav_pane = true;
            prefs.show_inspector = false;
            prefs.show_rulers = true;
            prefs.nav_width = 142.0;
        }
        let pub_doc = Publication::from_template(TemplateKind::BlankLetter);
        let issues = run_design_checker(&pub_doc);
        let nav_state = PaneState::docked(Edge::Start, prefs.nav_width);
        let insp_state = PaneState::docked(Edge::End, prefs.inspector_width);
        let keymap = build_keymap(craft_keymap::Platform::current());
        let default_dir = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("Publication1.pubx")
            .display()
            .to_string();

        Self {
            pub_doc,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            clipboard: Vec::new(),
            format_brush: None,
            canvas: CanvasState::default(),
            ribbon_tab: RibbonTab::Home,
            backstage: None,
            template_search: String::new(),
            inspector_tab: InspectorTab::Properties,
            pane_states: [
                (AppPane::PageNavigation, nav_state),
                (AppPane::Inspector, insp_state),
            ],
            prefs,
            settings_store: Some(store),
            keymap,
            modal: None,
            print_state: PrintState::default(),
            issues,
            path_input: default_dir,
            picture_path_input: String::new(),
            find_query: String::new(),
            replace_with: String::new(),
            rename_page_buf: String::new(),
            context_menu_pos: None,
            status_toast: None,
            show_classic_menu: false,
            screenshot_target,
            screenshot_frames: 0,
            capture_slot: None,
            capture_sent: false,
            screenshot_done: false,
        }
    }

    fn save_prefs(&mut self) {
        if let Some(store) = &mut self.settings_store {
            let _ = store.update(|p| *p = self.prefs.clone());
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.pub_doc.clone());
        if self.undo_stack.len() > 40 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.issues = run_design_checker(&self.pub_doc);
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.pub_doc.clone());
            self.pub_doc = prev;
            self.canvas.selected_ids.clear();
            self.canvas.inline_edit_id = None;
            self.issues = run_design_checker(&self.pub_doc);
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.pub_doc.clone());
            self.pub_doc = next;
            self.canvas.selected_ids.clear();
            self.canvas.inline_edit_id = None;
            self.issues = run_design_checker(&self.pub_doc);
        }
    }

    fn selected_objects_copy(&self) -> Vec<PubObject> {
        let Some(page) = self.pub_doc.current_page() else {
            return Vec::new();
        };
        page.objects
            .iter()
            .filter(|o| self.canvas.selected_ids.contains(&o.id))
            .cloned()
            .collect()
    }

    fn insert_object_centered(&mut self, mut obj: PubObject) {
        self.push_undo();
        let [pw, ph] = self.pub_doc.page_dims_pt();
        let w = obj.rect_pt[2];
        let h = obj.rect_pt[3];
        obj.rect_pt[0] = ((pw - w) * 0.5).max(self.pub_doc.margins.left);
        obj.rect_pt[1] = ((ph - h) * 0.4).max(self.pub_doc.margins.top);
        let oid = obj.id;
        if let Some(page) = self.pub_doc.current_page_mut() {
            page.objects.push(obj);
        }
        self.canvas.selected_ids = vec![oid];
        self.pub_doc.dirty = true;
        self.issues = run_design_checker(&self.pub_doc);
    }

    fn insert_shape(&mut self, shape_kind: ShapeKind) {
        let id = self.pub_doc.alloc_id();
        let pal = self.pub_doc.color_scheme.palette();
        let h = if shape_kind == ShapeKind::Line {
            8.0
        } else {
            110.0
        };
        let obj = PubObject {
            id,
            name: shape_kind.label().to_owned(),
            rect_pt: [0.0, 0.0, 150.0, h],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::Shape(ShapeData {
                shape_kind,
                fill: if shape_kind == ShapeKind::Line {
                    [0, 0, 0, 0]
                } else {
                    pal.accent2
                },
                fill_end: None,
                stroke: pal.primary,
                stroke_width: 1.5,
                dashed: false,
                corner_radius: if shape_kind == ShapeKind::RoundedRect {
                    10.0
                } else {
                    0.0
                },
            }),
        };
        self.insert_object_centered(obj);
    }

    fn insert_building_block(&mut self, block_kind: BuildingBlockKind) {
        let id = self.pub_doc.alloc_id();
        let pal = self.pub_doc.color_scheme.palette();
        let (size, title, body, bg, tc) = match block_kind {
            BuildingBlockKind::HeaderBanner => (
                [460.0, 76.0],
                "SECTION HEADER BANNER",
                "SUBTITLE OR PUBLICATION TAGLINE",
                pal.secondary,
                [255, 255, 255, 255],
            ),
            BuildingBlockKind::PullQuote => (
                [300.0, 88.0],
                "HIGHLIGHT QUOTE",
                "\"Pull quotes emphasize key insights across multi-column articles.\"",
                [252, 248, 240, 255],
                pal.text_dark,
            ),
            BuildingBlockKind::Sidebar => (
                [190.0, 210.0],
                "SIDEBAR CALLOUT",
                "• Key Highlight One\n• Key Highlight Two\n• Key Highlight Three",
                pal.accent2,
                pal.text_dark,
            ),
            BuildingBlockKind::CouponBox => (
                [200.0, 82.0],
                "SPECIAL OFFER",
                "Present this cutout voucher at registration.",
                [255, 255, 255, 255],
                pal.text_dark,
            ),
            BuildingBlockKind::MonthlyCalendar { year: _, month } => (
                [440.0, 230.0],
                if month == 12 {
                    "DECEMBER 2026"
                } else {
                    "MONTHLY CALENDAR"
                },
                "Monthly Schedule",
                [255, 255, 255, 255],
                pal.text_dark,
            ),
            BuildingBlockKind::BadgeRibbon => (
                [140.0, 38.0],
                "FEATURED",
                "",
                pal.primary,
                [255, 255, 255, 255],
            ),
        };
        let obj = PubObject {
            id,
            name: block_kind.label().to_owned(),
            rect_pt: [0.0, 0.0, size[0], size[1]],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind,
                title: title.to_owned(),
                body: body.to_owned(),
                accent: pal.primary,
                background: bg,
                text_color: tc,
            }),
        };
        self.insert_object_centered(obj);
    }

    fn insert_table(&mut self, rows: usize, cols: usize) {
        let id = self.pub_doc.alloc_id();
        let pal = self.pub_doc.color_scheme.palette();
        let mut cells = Vec::with_capacity(rows);
        for r in 0..rows {
            let mut row = Vec::with_capacity(cols);
            for c in 0..cols {
                if r == 0 {
                    row.push(format!("Header {}", c + 1));
                } else {
                    row.push(format!("Item {r}.{}", c + 1));
                }
            }
            cells.push(row);
        }
        let obj = PubObject {
            id,
            name: format!("Table ({rows}x{cols})"),
            rect_pt: [0.0, 0.0, 340.0, (rows as f32 * 30.0).max(90.0)],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::Table(TableData {
                rows,
                cols,
                cells,
                header_row: true,
                header_fill: pal.primary,
                stripe_fill: pal.accent2,
                border_color: [194, 204, 204, 255],
                border_width: 0.75,
                font_size: 10.0,
            }),
        };
        self.insert_object_centered(obj);
    }

    fn insert_picture(&mut self, art: PlaceholderArt) {
        let id = self.pub_doc.alloc_id();
        let pal = self.pub_doc.color_scheme.palette();
        let obj = PubObject {
            id,
            name: art.label().to_owned(),
            rect_pt: [0.0, 0.0, 220.0, 160.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::Picture(PictureData {
                title: art.label().to_owned(),
                caption: "Picture caption".to_owned(),
                art,
                tint: pal.primary,
                border_color: [204, 212, 212, 255],
                border_width: 1.0,
                show_caption: true,
                image_png: None,
            }),
        };
        self.insert_object_centered(obj);
    }

    fn insert_picture_from_file(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => match image::load_from_memory(&bytes) {
                Ok(img) => {
                    let iw = img.width().max(1) as f32;
                    let ih = img.height().max(1) as f32;
                    let max_w = 280.0;
                    let scale = (max_w / iw).min(240.0 / ih).min(1.0);
                    let w = (iw * scale).max(48.0);
                    let h = (ih * scale).max(48.0);
                    let title = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported Picture")
                        .to_owned();
                    let id = self.pub_doc.alloc_id();
                    let pal = self.pub_doc.color_scheme.palette();
                    let obj = PubObject {
                        id,
                        name: title.clone(),
                        rect_pt: [0.0, 0.0, w, h + 18.0],
                        rotation_deg: 0.0,
                        opacity: 1.0,
                        shadow: false,
                        locked: false,
                        visible: true,
                        group_id: None,
                        kind: PubObjectKind::Picture(PictureData {
                            title: title.clone(),
                            caption: title,
                            art: PlaceholderArt::ScenicMountain,
                            tint: pal.primary,
                            border_color: [198, 204, 208, 255],
                            border_width: 1.0,
                            show_caption: false,
                            image_png: Some(bytes),
                        }),
                    };
                    self.insert_object_centered(obj);
                    self.status_toast = Some(format!("Inserted image {}", path.display()));
                }
                Err(e) => self.status_toast = Some(format!("Unsupported image: {e}")),
            },
            Err(e) => self.status_toast = Some(format!("Could not read image: {e}")),
        }
    }

    fn insert_business_info_card(&mut self) {
        let id = self.pub_doc.alloc_id();
        let pal = self.pub_doc.color_scheme.palette();
        let bi = self.pub_doc.business_info.clone();
        let body = format!(
            "{} — {}\n{}\n{}\n{} • {}",
            bi.individual, bi.job_title, bi.tagline, bi.address, bi.phone, bi.email
        );
        let obj = PubObject {
            id,
            name: "Business Information".to_owned(),
            rect_pt: [0.0, 0.0, 260.0, 128.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::BuildingBlock(BuildingBlockData {
                block_kind: BuildingBlockKind::Sidebar,
                title: bi.organization,
                body,
                accent: pal.primary,
                background: pal.accent2,
                text_color: pal.text_dark,
            }),
        };
        self.insert_object_centered(obj);
    }

    fn insert_merge_field(&mut self, token: &str) {
        if let Some(&sel_id) = self.canvas.selected_ids.first() {
            let mut inserted = false;
            self.push_undo();
            if let Some(page) = self.pub_doc.current_page_mut()
                && let Some(obj) = page.objects.iter_mut().find(|o| o.id == sel_id)
                && let PubObjectKind::TextBox(tb) = &mut obj.kind
            {
                if !tb.text.is_empty() && !tb.text.ends_with([' ', '\n']) {
                    tb.text.push(' ');
                }
                tb.text.push_str(token);
                inserted = true;
            }
            if inserted {
                self.pub_doc.dirty = true;
                return;
            }
        }
        let id = self.pub_doc.alloc_id();
        let obj = PubObject {
            id,
            name: format!("Merge Field {token}"),
            rect_pt: [0.0, 0.0, 220.0, 64.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::TextBox(TextBoxData {
                text: token.to_owned(),
                font_size: 11.5,
                ..Default::default()
            }),
        };
        self.insert_object_centered(obj);
    }

    fn capture_format_brush(&mut self) {
        let Some(&sel_id) = self.canvas.selected_ids.first() else {
            self.status_toast = Some("Select an object first to copy its formatting.".to_owned());
            return;
        };
        let Some(obj) = self
            .pub_doc
            .current_page()
            .and_then(|p| p.objects.iter().find(|o| o.id == sel_id))
        else {
            return;
        };
        let brush = match &obj.kind {
            PubObjectKind::TextBox(tb) => Some(FormatBrush {
                font_family: tb.font_family.clone(),
                font_size: tb.font_size,
                bold: tb.bold,
                italic: tb.italic,
                underline: tb.underline,
                color: tb.color,
                align: tb.align,
                fill: tb.fill,
                stroke: tb.stroke,
                stroke_width: tb.stroke_width,
            }),
            PubObjectKind::Shape(s) => Some(FormatBrush {
                font_family: "Calibri".to_owned(),
                font_size: 11.5,
                bold: false,
                italic: false,
                underline: false,
                color: [34, 37, 38, 255],
                align: TextAlign::Left,
                fill: s.fill,
                stroke: s.stroke,
                stroke_width: s.stroke_width,
            }),
            _ => None,
        };
        if let Some(b) = brush {
            self.format_brush = Some(b);
            self.canvas.active_tool = ActiveTool::FormatPainter;
            self.status_toast =
                Some("Format Painter active: click another object to apply.".to_owned());
        }
    }

    fn apply_format_brush(&mut self, target_id: u64) {
        let Some(b) = self.format_brush.clone() else {
            return;
        };
        self.push_undo();
        if let Some(page) = self.pub_doc.current_page_mut()
            && let Some(obj) = page.objects.iter_mut().find(|o| o.id == target_id)
        {
            match &mut obj.kind {
                PubObjectKind::TextBox(tb) => {
                    tb.font_family = b.font_family;
                    tb.font_size = b.font_size;
                    tb.bold = b.bold;
                    tb.italic = b.italic;
                    tb.underline = b.underline;
                    tb.color = b.color;
                    tb.align = b.align;
                    tb.fill = b.fill;
                    tb.stroke = b.stroke;
                    tb.stroke_width = b.stroke_width;
                }
                PubObjectKind::Shape(s) => {
                    s.fill = b.fill;
                    s.stroke = b.stroke;
                    s.stroke_width = b.stroke_width;
                }
                _ => {}
            }
            self.pub_doc.dirty = true;
            self.status_toast = Some("Applied copied formatting.".to_owned());
        }
    }

    fn link_text_boxes(&mut self, source_id: u64, target_id: u64) {
        if source_id == target_id {
            return;
        }
        self.push_undo();
        if let Some(page) = self.pub_doc.current_page_mut() {
            for obj in &mut page.objects {
                if obj.id == source_id
                    && let PubObjectKind::TextBox(tb) = &mut obj.kind
                {
                    tb.linked_next = Some(target_id);
                } else if obj.id == target_id
                    && let PubObjectKind::TextBox(tb) = &mut obj.kind
                {
                    tb.linked_prev = Some(source_id);
                }
            }
            self.pub_doc.dirty = true;
            self.issues = run_design_checker(&self.pub_doc);
            self.status_toast =
                Some("Linked text boxes: overflow will flow automatically.".to_owned());
        }
    }

    fn break_text_box_link(&mut self, obj_id: u64) {
        self.push_undo();
        if let Some(page) = self.pub_doc.current_page_mut() {
            let next_id =
                page.objects
                    .iter()
                    .find(|o| o.id == obj_id)
                    .and_then(|o| match &o.kind {
                        PubObjectKind::TextBox(tb) => tb.linked_next,
                        _ => None,
                    });
            for obj in &mut page.objects {
                if obj.id == obj_id
                    && let PubObjectKind::TextBox(tb) = &mut obj.kind
                {
                    tb.linked_next = None;
                } else if Some(obj.id) == next_id
                    && let PubObjectKind::TextBox(tb) = &mut obj.kind
                {
                    tb.linked_prev = None;
                }
            }
            self.pub_doc.dirty = true;
            self.issues = run_design_checker(&self.pub_doc);
            self.status_toast = Some("Removed text box link.".to_owned());
        }
    }

    fn align_selected(&mut self, op: AlignOp) {
        if self.canvas.selected_ids.is_empty() {
            return;
        }
        self.push_undo();
        let [pw, ph] = self.pub_doc.page_dims_pt();
        let m = self.pub_doc.margins;
        let sel = self.canvas.selected_ids.clone();
        let Some(page) = self.pub_doc.current_page_mut() else {
            return;
        };

        let mut indices: Vec<usize> = page
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| sel.contains(&o.id) && !o.locked)
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            return;
        }

        // Align relative to selection bounds if >1 object, else relative to page margin bounds
        let (min_x, max_x, min_y, max_y) = if indices.len() > 1 {
            let mut l = f32::INFINITY;
            let mut r = f32::NEG_INFINITY;
            let mut t = f32::INFINITY;
            let mut b = f32::NEG_INFINITY;
            for &i in &indices {
                let rc = page.objects[i].rect_pt;
                l = l.min(rc[0]);
                r = r.max(rc[0] + rc[2]);
                t = t.min(rc[1]);
                b = b.max(rc[1] + rc[3]);
            }
            (l, r, t, b)
        } else {
            (m.left, pw - m.right, m.top, ph - m.bottom)
        };

        match op {
            AlignOp::Left => {
                for &i in &indices {
                    page.objects[i].rect_pt[0] = min_x;
                }
            }
            AlignOp::CenterH => {
                let cx = (min_x + max_x) * 0.5;
                for &i in &indices {
                    let w = page.objects[i].rect_pt[2];
                    page.objects[i].rect_pt[0] = cx - w * 0.5;
                }
            }
            AlignOp::Right => {
                for &i in &indices {
                    let w = page.objects[i].rect_pt[2];
                    page.objects[i].rect_pt[0] = max_x - w;
                }
            }
            AlignOp::Top => {
                for &i in &indices {
                    page.objects[i].rect_pt[1] = min_y;
                }
            }
            AlignOp::CenterV => {
                let cy = (min_y + max_y) * 0.5;
                for &i in &indices {
                    let h = page.objects[i].rect_pt[3];
                    page.objects[i].rect_pt[1] = cy - h * 0.5;
                }
            }
            AlignOp::Bottom => {
                for &i in &indices {
                    let h = page.objects[i].rect_pt[3];
                    page.objects[i].rect_pt[1] = max_y - h;
                }
            }
            AlignOp::DistributeH if indices.len() >= 3 => {
                indices.sort_by(|&a, &b| {
                    page.objects[a].rect_pt[0].total_cmp(&page.objects[b].rect_pt[0])
                });
                let first_x = page.objects[indices[0]].rect_pt[0];
                let last_r = page.objects[*indices.last().unwrap_or(&0)].rect_pt[0]
                    + page.objects[*indices.last().unwrap_or(&0)].rect_pt[2];
                let total_w: f32 = indices.iter().map(|&i| page.objects[i].rect_pt[2]).sum();
                let gap = ((last_r - first_x) - total_w) / (indices.len() - 1) as f32;
                let mut cur = first_x;
                for &i in &indices {
                    page.objects[i].rect_pt[0] = cur;
                    cur += page.objects[i].rect_pt[2] + gap;
                }
            }
            AlignOp::DistributeV if indices.len() >= 3 => {
                indices.sort_by(|&a, &b| {
                    page.objects[a].rect_pt[1].total_cmp(&page.objects[b].rect_pt[1])
                });
                let first_y = page.objects[indices[0]].rect_pt[1];
                let last_b = page.objects[*indices.last().unwrap_or(&0)].rect_pt[1]
                    + page.objects[*indices.last().unwrap_or(&0)].rect_pt[3];
                let total_h: f32 = indices.iter().map(|&i| page.objects[i].rect_pt[3]).sum();
                let gap = ((last_b - first_y) - total_h) / (indices.len() - 1) as f32;
                let mut cur = first_y;
                for &i in &indices {
                    page.objects[i].rect_pt[1] = cur;
                    cur += page.objects[i].rect_pt[3] + gap;
                }
            }
            _ => {}
        }
        self.pub_doc.dirty = true;
    }

    fn find_next(&mut self) {
        let q = self.find_query.trim().to_lowercase();
        if q.is_empty() {
            return;
        }
        let total_pages = self.pub_doc.pages.len();
        for offset in 0..total_pages {
            let p_idx = (self.pub_doc.active_page + offset) % total_pages;
            if let Some(page) = self.pub_doc.pages.get(p_idx) {
                for obj in &page.objects {
                    if let PubObjectKind::TextBox(tb) = &obj.kind
                        && tb.text.to_lowercase().contains(&q)
                    {
                        self.pub_doc.active_page = p_idx;
                        self.canvas.selected_ids = vec![obj.id];
                        self.status_toast =
                            Some(format!("Found '{}' on Page {}", self.find_query, p_idx + 1));
                        return;
                    }
                }
            }
        }
        self.status_toast = Some(format!("No matches for '{}'", self.find_query));
    }

    fn replace_all(&mut self) {
        let q = self.find_query.clone();
        if q.is_empty() {
            return;
        }
        self.push_undo();
        let mut count = 0usize;
        for page in &mut self.pub_doc.pages {
            for obj in &mut page.objects {
                if let PubObjectKind::TextBox(tb) = &mut obj.kind {
                    let matches = tb.text.matches(&q).count();
                    if matches > 0 {
                        tb.text = tb.text.replace(&q, &self.replace_with);
                        count += matches;
                    }
                }
            }
        }
        if count > 0 {
            self.pub_doc.dirty = true;
            self.issues = run_design_checker(&self.pub_doc);
        }
        self.status_toast = Some(format!("Replaced {count} occurrence(s)."));
    }

    fn insert_wordart(&mut self) {
        let id = self.pub_doc.alloc_id();
        let pal = self.pub_doc.color_scheme.palette();
        let obj = PubObject {
            id,
            name: "WordArt".to_owned(),
            rect_pt: [0.0, 0.0, 340.0, 62.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: true,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::WordArt(WordArtData {
                text: "FEATURE HEADLINE".to_owned(),
                font_size: 28.0,
                fill: pal.primary,
                outline: pal.secondary,
                shadow_color: [180, 204, 200, 255],
                wave: false,
            }),
        };
        self.insert_object_centered(obj);
    }

    fn insert_textbox(&mut self) {
        let id = self.pub_doc.alloc_id();
        let pal = self.pub_doc.color_scheme.palette();
        let obj = PubObject {
            id,
            name: format!("Text Box {id}"),
            rect_pt: [0.0, 0.0, 240.0, 110.0],
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::TextBox(TextBoxData {
                color: pal.text_dark,
                stroke: pal.primary,
                stroke_width: 0.5,
                ..Default::default()
            }),
        };
        self.insert_object_centered(obj);
    }

    fn run_command(&mut self, ctx: &egui::Context, cmd: &CommandRef) {
        match cmd.id.as_str() {
            CMD_NEW => self.backstage = Some(BackstageTab::New),
            CMD_OPEN => {
                self.path_input = self
                    .pub_doc
                    .file_path
                    .clone()
                    .unwrap_or_else(|| "Publication1.pubx".to_owned());
                self.backstage = Some(BackstageTab::Open);
            }
            CMD_SAVE => {
                if let Some(path) = self.pub_doc.file_path.clone() {
                    self.save_to_path(&PathBuf::from(path));
                } else {
                    self.path_input =
                        format!("{}.pubx", self.pub_doc.title.trim_end_matches(".pubx"));
                    self.backstage = Some(BackstageTab::SaveAs);
                }
            }
            CMD_SAVE_AS => {
                self.path_input = self.pub_doc.file_path.clone().unwrap_or_else(|| {
                    format!("{}.pubx", self.pub_doc.title.trim_end_matches(".pubx"))
                });
                self.backstage = Some(BackstageTab::SaveAs);
            }
            CMD_EXPORT_PDF => {
                self.path_input = format!("{}.pdf", self.pub_doc.title.trim_end_matches(".pubx"));
                self.backstage = Some(BackstageTab::Export);
            }
            CMD_PRINT => self.backstage = Some(BackstageTab::Print),
            CMD_QUIT => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            CMD_UNDO => self.undo(),
            CMD_REDO => self.redo(),
            CMD_CUT => {
                let copied = self.selected_objects_copy();
                if !copied.is_empty() {
                    self.push_undo();
                    self.clipboard = copied;
                    self.delete_selected();
                }
            }
            CMD_COPY => {
                let copied = self.selected_objects_copy();
                if !copied.is_empty() {
                    self.clipboard = copied;
                    self.status_toast = Some(format!("Copied {} object(s)", self.clipboard.len()));
                }
            }
            CMD_PASTE => {
                if !self.clipboard.is_empty() {
                    self.push_undo();
                    let items = self.clipboard.clone();
                    let mut new_ids = Vec::new();
                    for mut obj in items {
                        obj.id = self.pub_doc.alloc_id();
                        obj.rect_pt[0] += 18.0;
                        obj.rect_pt[1] += 18.0;
                        new_ids.push(obj.id);
                        if let Some(page) = self.pub_doc.current_page_mut() {
                            page.objects.push(obj);
                        }
                    }
                    self.canvas.selected_ids = new_ids;
                    self.pub_doc.dirty = true;
                    self.issues = run_design_checker(&self.pub_doc);
                }
            }
            CMD_DUPLICATE => {
                let copied = self.selected_objects_copy();
                if !copied.is_empty() {
                    self.push_undo();
                    let mut new_ids = Vec::new();
                    for mut obj in copied {
                        obj.id = self.pub_doc.alloc_id();
                        obj.rect_pt[0] += 18.0;
                        obj.rect_pt[1] += 18.0;
                        new_ids.push(obj.id);
                        if let Some(page) = self.pub_doc.current_page_mut() {
                            page.objects.push(obj);
                        }
                    }
                    self.canvas.selected_ids = new_ids;
                    self.pub_doc.dirty = true;
                    self.issues = run_design_checker(&self.pub_doc);
                }
            }
            CMD_DELETE => {
                if !self.canvas.selected_ids.is_empty() {
                    self.push_undo();
                    self.delete_selected();
                }
            }
            CMD_SELECT_ALL => {
                if let Some(page) = self.pub_doc.current_page() {
                    self.canvas.selected_ids = page.objects.iter().map(|o| o.id).collect();
                }
            }
            CMD_TOOL_SELECT => self.canvas.active_tool = ActiveTool::Select,
            CMD_TOOL_TEXTBOX => self.canvas.active_tool = ActiveTool::DrawTextBox,
            CMD_INSERT_PICTURE => self.insert_picture(PlaceholderArt::ScenicMountain),
            CMD_INSERT_TABLE => self.insert_table(4, 3),
            CMD_INSERT_SHAPE => self.insert_shape(ShapeKind::Rectangle),
            CMD_INSERT_WORDART => self.insert_wordart(),
            CMD_INSERT_CALENDAR => self.insert_building_block(BuildingBlockKind::MonthlyCalendar {
                year: 2026,
                month: 12,
            }),
            CMD_INSERT_PAGE => {
                self.push_undo();
                self.pub_doc.add_blank_page(self.pub_doc.active_page);
                self.canvas.selected_ids.clear();
                self.issues = run_design_checker(&self.pub_doc);
            }
            CMD_DUPLICATE_PAGE => {
                self.push_undo();
                self.pub_doc.duplicate_page(self.pub_doc.active_page);
                self.canvas.selected_ids.clear();
                self.issues = run_design_checker(&self.pub_doc);
            }
            CMD_DELETE_PAGE => {
                self.push_undo();
                self.pub_doc.delete_page(self.pub_doc.active_page);
                self.canvas.selected_ids.clear();
                self.issues = run_design_checker(&self.pub_doc);
            }
            CMD_BRING_FRONT => self.reorder_selected(ReorderMode::ToFront),
            CMD_SEND_BACK => self.reorder_selected(ReorderMode::ToBack),
            CMD_BRING_FORWARD => self.reorder_selected(ReorderMode::Forward),
            CMD_SEND_BACKWARD => self.reorder_selected(ReorderMode::Backward),
            CMD_ROTATE_90 => {
                if !self.canvas.selected_ids.is_empty() {
                    self.push_undo();
                    let sel = self.canvas.selected_ids.clone();
                    if let Some(page) = self.pub_doc.current_page_mut() {
                        for obj in &mut page.objects {
                            if sel.contains(&obj.id) {
                                obj.rotation_deg = (obj.rotation_deg + 90.0) % 360.0;
                            }
                        }
                    }
                    self.pub_doc.dirty = true;
                }
            }
            CMD_GROUP => {
                if self.canvas.selected_ids.len() > 1 {
                    self.push_undo();
                    let gid = self.pub_doc.alloc_id();
                    let sel = self.canvas.selected_ids.clone();
                    if let Some(page) = self.pub_doc.current_page_mut() {
                        for obj in &mut page.objects {
                            if sel.contains(&obj.id) {
                                obj.group_id = Some(gid);
                            }
                        }
                    }
                    self.status_toast = Some("Grouped selected objects".to_owned());
                }
            }
            CMD_UNGROUP => {
                if !self.canvas.selected_ids.is_empty() {
                    self.push_undo();
                    let sel = self.canvas.selected_ids.clone();
                    if let Some(page) = self.pub_doc.current_page_mut() {
                        for obj in &mut page.objects {
                            if sel.contains(&obj.id) {
                                obj.group_id = None;
                            }
                        }
                    }
                }
            }
            CMD_TOGGLE_GUIDES => self.pub_doc.guides.show_guides = !self.pub_doc.guides.show_guides,
            CMD_TOGGLE_RULERS => {
                self.prefs.show_rulers = !self.prefs.show_rulers;
                self.save_prefs();
            }
            CMD_TOGGLE_BOUNDARIES => {
                self.pub_doc.guides.show_boundaries = !self.pub_doc.guides.show_boundaries;
            }
            CMD_TOGGLE_SPREAD => {
                self.pub_doc.two_page_spread = !self.pub_doc.two_page_spread;
                self.canvas.request_fit_page = true;
            }
            CMD_TOGGLE_MASTER => {
                self.pub_doc.editing_master = !self.pub_doc.editing_master;
            }
            CMD_TOGGLE_NAV_PANE => {
                self.prefs.show_nav_pane = !self.prefs.show_nav_pane;
                self.save_prefs();
            }
            CMD_TOGGLE_INSPECTOR => {
                self.prefs.show_inspector = !self.prefs.show_inspector;
                self.save_prefs();
            }
            CMD_ZOOM_IN => self.canvas.zoom = (self.canvas.zoom * 1.15).min(4.0),
            CMD_ZOOM_OUT => self.canvas.zoom = (self.canvas.zoom / 1.15).max(0.2),
            CMD_ZOOM_FIT => self.canvas.request_fit_page = true,
            CMD_ZOOM_100 => {
                self.canvas.zoom = 1.0;
                self.canvas.pan_pt = Vec2::ZERO;
            }
            CMD_RUN_CHECKER => {
                self.issues = run_design_checker(&self.pub_doc);
                self.prefs.show_inspector = true;
                self.inspector_tab = InspectorTab::DesignChecker;
            }
            _ => {}
        }
    }

    fn delete_selected(&mut self) {
        let sel = self.canvas.selected_ids.clone();
        if let Some(page) = self.pub_doc.current_page_mut() {
            page.objects.retain(|o| !sel.contains(&o.id));
        }
        self.canvas.selected_ids.clear();
        self.canvas.inline_edit_id = None;
        self.canvas.inline_table_cell = None;
        self.pub_doc.dirty = true;
        self.issues = run_design_checker(&self.pub_doc);
    }

    fn reorder_selected(&mut self, mode: ReorderMode) {
        let Some(&target_id) = self.canvas.selected_ids.first() else {
            return;
        };
        self.push_undo();
        if let Some(page) = self.pub_doc.current_page_mut()
            && let Some(idx) = page.objects.iter().position(|o| o.id == target_id)
        {
            match mode {
                ReorderMode::ToFront => {
                    let item = page.objects.remove(idx);
                    page.objects.push(item);
                }
                ReorderMode::ToBack => {
                    let item = page.objects.remove(idx);
                    page.objects.insert(0, item);
                }
                ReorderMode::Forward => {
                    if idx + 1 < page.objects.len() {
                        page.objects.swap(idx, idx + 1);
                    }
                }
                ReorderMode::Backward => {
                    if idx > 0 {
                        page.objects.swap(idx, idx - 1);
                    }
                }
            }
            self.pub_doc.dirty = true;
        }
    }

    fn save_to_path(&mut self, path: &Path) {
        match serde_json::to_vec_pretty(&self.pub_doc) {
            Ok(bytes) => match craft_atomic::atomic_write(path, &bytes) {
                Ok(()) => {
                    self.pub_doc.file_path = Some(path.display().to_string());
                    if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                        self.pub_doc.title = name.to_owned();
                    }
                    self.pub_doc.dirty = false;
                    self.status_toast = Some(format!("Saved to {}", path.display()));
                }
                Err(e) => self.status_toast = Some(format!("Save failed: {e}")),
            },
            Err(e) => self.status_toast = Some(format!("Serialize failed: {e}")),
        }
    }

    fn load_from_path(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<Publication>(&bytes) {
                Ok(mut loaded) => {
                    loaded.file_path = Some(path.display().to_string());
                    loaded.dirty = false;
                    self.pub_doc = loaded;
                    self.undo_stack.clear();
                    self.redo_stack.clear();
                    self.canvas.selected_ids.clear();
                    self.canvas.request_fit_page = true;
                    self.issues = run_design_checker(&self.pub_doc);
                    self.status_toast = Some(format!("Opened {}", path.display()));
                }
                Err(e) => self.status_toast = Some(format!("Invalid publication file: {e}")),
            },
            Err(e) => self.status_toast = Some(format!("Could not read file: {e}")),
        }
    }

    fn handle_screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(target_path) = self.screenshot_target.clone() else {
            return;
        };
        if self.screenshot_done {
            return;
        }
        self.screenshot_frames += 1;

        if let Some(slot) = &self.capture_slot
            && let Some(res) = slot.take()
        {
            match res {
                Ok(img) => {
                    if let Some(parent) = target_path.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let rgba_bytes: Vec<u8> = img
                        .pixels
                        .iter()
                        .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                        .collect();
                    let _ = image::save_buffer(
                        &target_path,
                        &rgba_bytes,
                        img.size[0] as u32,
                        img.size[1] as u32,
                        image::ColorType::Rgba8,
                    );
                }
                Err(err) => {
                    eprintln!("screenshot capture error: {err}");
                }
            }
            self.screenshot_done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        if self.screenshot_frames >= 120 && !self.capture_sent {
            let (slot, cb) =
                craft_ui::capture::CaptureSlot::new(ctx, egui::ViewportId::ROOT, 64 * 1024 * 1024);
            self.capture_slot = Some(slot);
            self.capture_sent = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
        }
        ctx.request_repaint();
    }
}

#[derive(Clone, Copy)]
enum ReorderMode {
    ToFront,
    ToBack,
    Forward,
    Backward,
}

impl eframe::App for PublisherApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_screenshot_step(&ctx);

        let theme = ThemeTokens::for_theme(self.prefs.theme);
        theme.apply_to_ctx(&ctx);

        let platform = keymap_platform(&ctx);
        if self.keymap.platform() != platform {
            self.keymap = build_keymap(platform);
        }

        let typing = ctx.egui_wants_keyboard_input()
            || self.canvas.inline_edit_id.is_some()
            || self.canvas.inline_table_cell.is_some();

        // Keyboard shortcuts via craft-keymap Dispatcher
        if self.modal.is_none() && self.backstage.is_none() && !typing {
            let mut dispatcher = Dispatcher::new();
            let hits = ctx.input_mut(|i| dispatcher.dispatch(i, &self.keymap, &Active::NONE));
            for hit in hits {
                self.run_command(&ctx, &hit.command);
            }
        }

        // Full-window Office Backstage View (File -> Info / New / Open / Save As / Print / Export / Options)
        if let Some(tab) = self.backstage {
            self.show_backstage_view(&ctx, ui, tab, &theme);
            return;
        }

        let mut pending_cmds: Vec<CommandRef> = Vec::new();

        // 1. Unified MS Publisher Teal Header (Quick Access Bar + Centered Title + Ribbon Tabs)
        self.show_teal_header_and_ribbon(ui, &theme, typing, &mut pending_cmds);

        // 2. Bottom Light Gray MS Publisher Status Bar
        self.show_status_bar(ui, &theme, &mut pending_cmds);

        // 3. Dockable Side Panes via craft_ui::panes::PaneHost
        let mut open_panes = Vec::new();
        if self.prefs.show_nav_pane {
            open_panes.push(AppPane::PageNavigation);
        }
        if self.prefs.show_inspector {
            open_panes.push(AppPane::Inspector);
        }

        let pane_states_snapshot = self.pane_states;
        let pane_out = {
            let mut pane_host_data = HostAdapter {
                app: self,
                theme: &theme,
                pending_cmds: &mut pending_cmds,
            };
            PaneHost::new(Id::unique("mspub_panes"))
                .policy(SidePolicy::Columns)
                .max_fraction(0.35)
                .body_margin(Margin::same(6))
                .show(
                    ui,
                    &open_panes,
                    |p| {
                        pane_states_snapshot
                            .iter()
                            .find(|(pane, _)| pane == p)
                            .map(|(_, s)| *s)
                    },
                    &mut pane_host_data,
                )
        };

        for req in pane_out.requests {
            match req {
                PaneRequest::Close(p) => match p {
                    AppPane::PageNavigation => {
                        self.prefs.show_nav_pane = false;
                        self.save_prefs();
                    }
                    AppPane::Inspector => {
                        self.prefs.show_inspector = false;
                        self.save_prefs();
                    }
                },
                PaneRequest::Place(p, place) => {
                    if let Some((_, st)) = self.pane_states.iter_mut().find(|(pane, _)| *pane == p)
                    {
                        st.place = place;
                    }
                }
                PaneRequest::Resize(p, size) => {
                    if let Some((_, st)) = self.pane_states.iter_mut().find(|(pane, _)| *pane == p)
                    {
                        st.size = Some(size);
                    }
                    match p {
                        AppPane::PageNavigation => self.prefs.nav_width = size,
                        AppPane::Inspector => self.prefs.inspector_width = size,
                    }
                }
                PaneRequest::FloatRect(p, rect) => {
                    if let Some((_, st)) = self.pane_states.iter_mut().find(|(pane, _)| *pane == p)
                    {
                        st.float_rect = Some(rect);
                    }
                }
                PaneRequest::Focus(_) | PaneRequest::Before(..) => {}
            }
        }

        // 4. Central Workspace Canvas (Rulers + Scratch Area + Page + Dotted Blue Margin Guides)
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme.workspace_bg))
            .show(ui, |ui| {
                let canvas_out = show_canvas(
                    ui,
                    &mut self.pub_doc,
                    &mut self.canvas,
                    self.prefs.unit,
                    self.prefs.show_rulers,
                    &theme,
                );
                if canvas_out.changed_snapshot {
                    self.issues = run_design_checker(&self.pub_doc);
                }
                if let Some(target_id) = canvas_out.apply_format_painter_to {
                    self.apply_format_brush(target_id);
                }
                if let Some((src, dst)) = canvas_out.linked_pair {
                    self.link_text_boxes(src, dst);
                }
                if let Some(pos) = canvas_out.context_menu_pos {
                    self.context_menu_pos = Some(pos);
                }
            });

        // Right-click canvas context menu
        if let Some(pos) = self.context_menu_pos {
            let mut close_ctx = false;
            egui::Area::new(Id::unique("mspub_ctx_menu"))
                .fixed_pos(pos)
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(150.0);
                        if ui.button("Cut").clicked() {
                            pending_cmds.push(CommandRef::from(CMD_CUT));
                            close_ctx = true;
                        }
                        if ui.button("Copy").clicked() {
                            pending_cmds.push(CommandRef::from(CMD_COPY));
                            close_ctx = true;
                        }
                        if ui.button("Duplicate").clicked() {
                            pending_cmds.push(CommandRef::from(CMD_DUPLICATE));
                            close_ctx = true;
                        }
                        if ui.button("Delete").clicked() {
                            pending_cmds.push(CommandRef::from(CMD_DELETE));
                            close_ctx = true;
                        }
                        ui.separator();
                        if ui.button("Bring to Front").clicked() {
                            pending_cmds.push(CommandRef::from(CMD_BRING_FRONT));
                            close_ctx = true;
                        }
                        if ui.button("Send to Back").clicked() {
                            pending_cmds.push(CommandRef::from(CMD_SEND_BACK));
                            close_ctx = true;
                        }
                        if let Some(&sel_id) = self.canvas.selected_ids.first() {
                            let is_tb = self
                                .pub_doc
                                .current_page()
                                .and_then(|p| p.objects.iter().find(|o| o.id == sel_id))
                                .is_some_and(|o| matches!(o.kind, PubObjectKind::TextBox(_)));
                            if is_tb {
                                ui.separator();
                                if ui.button("Create Text Box Link...").clicked() {
                                    self.canvas.active_tool = ActiveTool::LinkTextBox(sel_id);
                                    self.status_toast = Some(
                                        "Click a target text box to flow overflow text into it."
                                            .to_owned(),
                                    );
                                    close_ctx = true;
                                }
                                if ui.button("Break Text Box Link").clicked() {
                                    self.break_text_box_link(sel_id);
                                    close_ctx = true;
                                }
                            }
                        }
                        ui.separator();
                        if ui.button("Close Menu").clicked() {
                            close_ctx = true;
                        }
                    });
                });
            if close_ctx || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.context_menu_pos = None;
            }
        }

        // 5. Execute queued commands
        for cmd in pending_cmds {
            self.run_command(&ctx, &cmd);
        }

        if self.canvas.selected_ids.is_empty() && self.ribbon_tab == RibbonTab::Format {
            self.ribbon_tab = RibbonTab::Home;
        }

        // 6. Auxiliary modals (Page Setup)
        self.show_modals(&ctx, &theme);
    }
}

impl PublisherApp {
    fn show_teal_header_and_ribbon(
        &mut self,
        ui: &mut Ui,
        theme: &ThemeTokens,
        typing: bool,
        pending: &mut Vec<CommandRef>,
    ) {
        let has_sel = !self.canvas.selected_ids.is_empty();

        // Top Teal Header Strip: Row 1 (Quick Access + Title) + Row 2 (File + Ribbon Tabs)
        egui::Panel::top("mspub_teal_chrome")
            .frame(Frame::new().fill(theme.title_bg).inner_margin(Margin::ZERO))
            .show_separator_line(false)
            .show(ui, |ui| {
                // Row 1: Quick Access Toolbar (left) + Centered Title ("Publication1 - Publisher")
                Frame::new()
                    .fill(theme.title_bg)
                    .inner_margin(Margin {
                        left: 8,
                        right: 8,
                        top: 4,
                        bottom: 2,
                    })
                    .show(ui, |ui| {
                        let row_rect = ui.available_rect_before_wrap();
                        let qat_style = craft_ui::buttons::IconButtonStyle {
                            normal: craft_ui::buttons::ButtonVisuals {
                                fill: Color32::TRANSPARENT,
                                stroke: Stroke::NONE,
                                icon: theme.title_fg,
                            },
                            hovered: craft_ui::buttons::ButtonVisuals {
                                fill: Color32::from_white_alpha(30),
                                stroke: Stroke::NONE,
                                icon: theme.title_fg,
                            },
                            pressed: Some(craft_ui::buttons::ButtonVisuals {
                                fill: Color32::from_white_alpha(52),
                                stroke: Stroke::NONE,
                                icon: theme.title_fg,
                            }),
                            selected: craft_ui::buttons::ButtonVisuals {
                                fill: Color32::from_white_alpha(44),
                                stroke: Stroke::NONE,
                                icon: theme.title_fg,
                            },
                            corner_radius: CornerRadius::same(2),
                            focus_stroke: Stroke::new(1.0, Color32::WHITE),
                        };

                        ui.horizontal(|ui| {
                            if IconButton::new("Save", vec2(22.0, 20.0), &qat_style)
                                .show(ui, |ui, r, tint| {
                                    egui::Image::new(icon_source("save"))
                                        .tint(tint)
                                        .paint_at(ui, r.shrink(3.5));
                                })
                                .on_hover_text("Save (Ctrl+S)")
                                .clicked()
                            {
                                pending.push(CommandRef::from(CMD_SAVE));
                            }
                            if IconButton::new("Undo", vec2(22.0, 20.0), &qat_style)
                                .show(ui, |ui, r, tint| {
                                    egui::Image::new(icon_source("undo"))
                                        .tint(tint)
                                        .paint_at(ui, r.shrink(3.5));
                                })
                                .on_hover_text("Undo (Ctrl+Z)")
                                .clicked()
                            {
                                pending.push(CommandRef::from(CMD_UNDO));
                            }
                            if IconButton::new("Redo", vec2(22.0, 20.0), &qat_style)
                                .show(ui, |ui, r, tint| {
                                    egui::Image::new(icon_source("redo"))
                                        .tint(tint)
                                        .paint_at(ui, r.shrink(3.5));
                                })
                                .on_hover_text("Redo (Ctrl+Y)")
                                .clicked()
                            {
                                pending.push(CommandRef::from(CMD_REDO));
                            }
                            if IconButton::new("Toggle Classic Menu", vec2(20.0, 20.0), &qat_style)
                                .selected(self.show_classic_menu)
                                .show(ui, |ui, r, tint| {
                                    let c = r.center();
                                    ui.painter().add(egui::Shape::convex_polygon(
                                        vec![
                                            pos2(c.x - 3.5, c.y - 1.5),
                                            pos2(c.x + 3.5, c.y - 1.5),
                                            pos2(c.x, c.y + 3.0),
                                        ],
                                        tint,
                                        Stroke::NONE,
                                    ));
                                })
                                .on_hover_text("Show / Hide Classic Menu Bar")
                                .clicked()
                            {
                                self.show_classic_menu = !self.show_classic_menu;
                            }

                            if self.show_classic_menu {
                                let menu_state = MenuUiState {
                                    can_undo: !self.undo_stack.is_empty(),
                                    can_redo: !self.redo_stack.is_empty(),
                                    has_selection: !self.canvas.selected_ids.is_empty(),
                                    multi_selected: self.canvas.selected_ids.len() > 1,
                                    has_clipboard: !self.clipboard.is_empty(),
                                    can_delete_page: self.pub_doc.pages.len() > 1,
                                    show_guides: self.pub_doc.guides.show_guides,
                                    show_rulers: self.prefs.show_rulers,
                                    show_boundaries: self.pub_doc.guides.show_boundaries,
                                    two_page_spread: self.pub_doc.two_page_spread,
                                    editing_master: self.pub_doc.editing_master,
                                    show_nav_pane: self.prefs.show_nav_pane,
                                    show_inspector: self.prefs.show_inspector,
                                };
                                let bar = build_menu_bar(&self.keymap, menu_state);
                                let gate = Gate {
                                    modal: self.modal.is_some(),
                                    recording_shortcut: false,
                                    text_editing: typing,
                                };
                                let bar_cmds = MenuBarUi::new(&bar)
                                    .gate(gate)
                                    .style(theme.menu_bar_style(ui.style()))
                                    .shrink_to_fit(360.0)
                                    .show(ui);
                                pending.extend(bar_cmds);
                            }
                        });

                        // Centered title matching "Publication1 - Publisher" in reference pictures
                        let dirty = if self.pub_doc.dirty { "*" } else { "" };
                        let title_text = format!("{}{}  -  Publisher", self.pub_doc.title, dirty);
                        ui.painter().text(
                            pos2(row_rect.center().x, row_rect.top() + 10.0),
                            Align2::CENTER_CENTER,
                            title_text,
                            FontId::proportional(12.5),
                            theme.title_fg,
                        );
                    });

                // Row 2: Ribbon Tabs directly on the Teal bar (active tab merges cleanly into #F3F3F3 ribbon)
                let mut tabs = vec![
                    RibbonTab::Home,
                    RibbonTab::Insert,
                    RibbonTab::PageDesign,
                    RibbonTab::Mailings,
                    RibbonTab::Review,
                    RibbonTab::View,
                    RibbonTab::Help,
                ];
                if has_sel {
                    tabs.push(RibbonTab::Format);
                }

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(4.0);

                    // File button on teal bar
                    let file_btn = egui::Button::new(
                        egui::RichText::new("  File  ")
                            .color(Color32::WHITE)
                            .size(12.5),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::ZERO)
                    .min_size(vec2(52.0, 26.0));
                    if ui.add(file_btn).clicked() {
                        self.backstage = Some(BackstageTab::Info);
                    }

                    let widths: Vec<f32> = tabs
                        .iter()
                        .map(|t| t.label().len() as f32 * 7.6 + 22.0)
                        .collect();
                    let sel_idx = tabs.iter().position(|&t| t == self.ribbon_tab).unwrap_or(0);
                    let fit = fit_whole(
                        &widths,
                        sel_idx,
                        (ui.available_width() - 24.0).max(160.0),
                        32.0,
                    );
                    for (idx, w) in fit.shown {
                        let tab = tabs[idx];
                        let active = tab == self.ribbon_tab;
                        let bg = if active {
                            theme.ribbon_bg
                        } else {
                            Color32::TRANSPARENT
                        };
                        let fg = if active { theme.accent } else { Color32::WHITE };
                        let btn = egui::Button::new(
                            egui::RichText::new(tab.label()).color(fg).size(12.5),
                        )
                        .fill(bg)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::ZERO)
                        .min_size(vec2(w, 26.0));
                        if ui.add(btn).clicked() {
                            self.ribbon_tab = tab;
                        }
                    }
                });
            });

        // Ribbon Body Strip (#F3F3F3 flat Office 2016 ribbon)
        egui::Panel::top("mspub_ribbon_body")
            .frame(Frame::new().fill(theme.ribbon_bg).inner_margin(Margin {
                left: 6,
                right: 6,
                top: 6,
                bottom: 3,
            }))
            .show_separator_line(true)
            .show(ui, |ui| {
                let btn_style = theme.icon_button_style();
                ui.set_min_height(84.0);
                match self.ribbon_tab {
                    RibbonTab::Home => self.show_home_ribbon(ui, theme, &btn_style, pending),
                    RibbonTab::Insert => self.show_insert_ribbon(ui, theme, &btn_style, pending),
                    RibbonTab::PageDesign => {
                        self.show_page_design_ribbon(ui, theme, &btn_style, pending)
                    }
                    RibbonTab::Mailings => self.show_mailings_ribbon(ui, theme),
                    RibbonTab::Review => self.show_review_ribbon(ui, theme, &btn_style, pending),
                    RibbonTab::View => self.show_view_ribbon(ui, theme, &btn_style, pending),
                    RibbonTab::Help => self.show_help_ribbon(ui, theme),
                    RibbonTab::Format => self.show_format_ribbon(ui, theme, &btn_style, pending),
                }
            });
    }

    fn show_home_ribbon(
        &mut self,
        ui: &mut Ui,
        theme: &ThemeTokens,
        btn_style: &craft_ui::buttons::IconButtonStyle,
        pending: &mut Vec<CommandRef>,
    ) {
        let first_sel = self.canvas.selected_ids.first().copied();
        let tb_snapshot = first_sel.and_then(|id| {
            self.pub_doc
                .current_page()?
                .objects
                .iter()
                .find(|o| o.id == id)
                .and_then(|o| {
                    if let PubObjectKind::TextBox(tb) = &o.kind {
                        Some(tb.clone())
                    } else {
                        None
                    }
                })
        });

        ui.horizontal(|ui| {
            // Clipboard
            flat_ribbon_group(ui, theme, "Clipboard", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(ui, "Paste", "paste", false, theme, || {
                        pending.push(CommandRef::from(CMD_PASTE));
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if compact_ribbon_row_btn(ui, "Cut", "cut", theme) {
                            pending.push(CommandRef::from(CMD_CUT));
                        }
                        if compact_ribbon_row_btn(ui, "Copy", "copy", theme) {
                            pending.push(CommandRef::from(CMD_COPY));
                        }
                        if compact_ribbon_row_btn(ui, "Format Painter", "wordart", theme) {
                            self.capture_format_brush();
                        }
                    });
                });
            });

            // Font
            flat_ribbon_group(ui, theme, "Font", |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let mut fam = tb_snapshot
                            .as_ref()
                            .map_or_else(|| "Calibri".to_owned(), |t| t.font_family.clone());
                        ComboBox::from_id_salt("home_font_family")
                            .width(96.0)
                            .selected_text(&fam)
                            .show_ui(ui, |ui| {
                                for f in ["Calibri", "Cambria", "Segoe UI", "Georgia", "Arial"] {
                                    if ui.selectable_value(&mut fam, f.to_owned(), f).changed()
                                        && let Some(id) = first_sel
                                    {
                                        self.update_textbox(id, |tb| tb.font_family = f.to_owned());
                                    }
                                }
                            });

                        let mut size_val = tb_snapshot.as_ref().map_or(11.0, |t| t.font_size);
                        ComboBox::from_id_salt("ribbon_font_size")
                            .width(46.0)
                            .selected_text(format!("{size_val:.0}"))
                            .show_ui(ui, |ui| {
                                for s in [
                                    8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0,
                                    36.0, 48.0,
                                ] {
                                    if ui
                                        .selectable_value(&mut size_val, s, format!("{s:.0}"))
                                        .changed()
                                        && let Some(id) = first_sel
                                    {
                                        self.update_textbox(id, |tb| tb.font_size = s);
                                    }
                                }
                            });
                    });

                    ui.horizontal(|ui| {
                        let is_bold = tb_snapshot.as_ref().is_some_and(|t| t.bold);
                        let is_italic = tb_snapshot.as_ref().is_some_and(|t| t.italic);
                        let is_under = tb_snapshot.as_ref().is_some_and(|t| t.underline);
                        ribbon_icon_btn(ui, "Bold", "bold", is_bold, btn_style, || {
                            if let Some(id) = first_sel {
                                self.update_textbox(id, |tb| tb.bold = !tb.bold);
                            }
                        });
                        ribbon_icon_btn(ui, "Italic", "italic", is_italic, btn_style, || {
                            if let Some(id) = first_sel {
                                self.update_textbox(id, |tb| tb.italic = !tb.italic);
                            }
                        });
                        ribbon_icon_btn(ui, "Underline", "underline", is_under, btn_style, || {
                            if let Some(id) = first_sel {
                                self.update_textbox(id, |tb| tb.underline = !tb.underline);
                            }
                        });
                        let pal = self.pub_doc.color_scheme.palette();
                        for (tip, col) in [
                            ("Dark Text", pal.text_dark),
                            ("Scheme Primary", pal.primary),
                            ("Accent", pal.accent1),
                        ] {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(14.0, 14.0), Sense::click());
                            ui.painter().rect_filled(
                                r,
                                2.0,
                                Color32::from_rgb(col[0], col[1], col[2]),
                            );
                            ui.painter().rect_stroke(
                                r,
                                2.0,
                                Stroke::new(0.8, theme.hairline),
                                StrokeKind::Inside,
                            );
                            if resp.on_hover_text(tip).clicked()
                                && let Some(id) = first_sel
                            {
                                self.update_textbox(id, |tb| tb.color = col);
                            }
                        }
                    });
                });
            });

            // Paragraph
            flat_ribbon_group(ui, theme, "Paragraph", |ui| {
                ui.vertical(|ui| {
                    let cur_align = tb_snapshot.as_ref().map(|t| t.align);
                    let is_bullets = tb_snapshot.as_ref().is_some_and(|t| t.bulleted);
                    ui.horizontal(|ui| {
                        ribbon_icon_btn(ui, "Bullets", "bullets", is_bullets, btn_style, || {
                            if let Some(id) = first_sel {
                                self.update_textbox(id, |tb| tb.bulleted = !tb.bulleted);
                            }
                        });
                        if ui
                            .small_button("Hyphen")
                            .on_hover_text("Toggle hyphenation")
                            .clicked()
                            && let Some(id) = first_sel
                        {
                            self.update_textbox(id, |tb| tb.hyphenate = !tb.hyphenate);
                        }
                    });
                    ui.horizontal(|ui| {
                        ribbon_icon_btn(
                            ui,
                            "Align Left",
                            "align_left",
                            cur_align == Some(TextAlign::Left),
                            btn_style,
                            || {
                                if let Some(id) = first_sel {
                                    self.update_textbox(id, |tb| tb.align = TextAlign::Left);
                                }
                            },
                        );
                        ribbon_icon_btn(
                            ui,
                            "Center",
                            "align_center",
                            cur_align == Some(TextAlign::Center),
                            btn_style,
                            || {
                                if let Some(id) = first_sel {
                                    self.update_textbox(id, |tb| tb.align = TextAlign::Center);
                                }
                            },
                        );
                        ribbon_icon_btn(
                            ui,
                            "Align Right",
                            "align_right",
                            cur_align == Some(TextAlign::Right),
                            btn_style,
                            || {
                                if let Some(id) = first_sel {
                                    self.update_textbox(id, |tb| tb.align = TextAlign::Right);
                                }
                            },
                        );
                        ribbon_icon_btn(
                            ui,
                            "Justify",
                            "align_justify",
                            cur_align == Some(TextAlign::Justify),
                            btn_style,
                            || {
                                if let Some(id) = first_sel {
                                    self.update_textbox(id, |tb| tb.align = TextAlign::Justify);
                                }
                            },
                        );
                    });
                });
            });

            // Styles
            flat_ribbon_group(ui, theme, "Styles", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.menu_button("Styles", |ui| {
                        let pal = self.pub_doc.color_scheme.palette();
                        for preset in TextStylePreset::ALL {
                            if ui.button(preset.label()).clicked() {
                                if let Some(id) = first_sel {
                                    self.update_textbox(id, |tb| preset.apply_to(tb, pal));
                                } else {
                                    self.status_toast =
                                        Some("Select a text box to apply a style.".to_owned());
                                }
                                ui.close();
                            }
                        }
                    });
                    if ui.small_button("Inspector").clicked() {
                        self.prefs.show_inspector = !self.prefs.show_inspector;
                        self.inspector_tab = InspectorTab::Properties;
                        self.save_prefs();
                    }
                });
            });

            // Objects (Exact order from picture-2.png: Draw Text Box, Pictures, Table, Shapes)
            flat_ribbon_group(ui, theme, "Objects", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(
                        ui,
                        "Draw\nText Box",
                        "textbox",
                        self.canvas.active_tool == ActiveTool::DrawTextBox,
                        theme,
                        || {
                            self.canvas.active_tool =
                                if self.canvas.active_tool == ActiveTool::DrawTextBox {
                                    ActiveTool::Select
                                } else {
                                    ActiveTool::DrawTextBox
                                };
                        },
                    );
                    tall_ribbon_btn(ui, "Pictures", "picture", false, theme, || {
                        self.modal = Some(ModalDialog::InsertPicture);
                    });
                    tall_ribbon_btn(ui, "Table", "table", false, theme, || {
                        self.insert_table(4, 3);
                    });
                    tall_ribbon_btn(
                        ui,
                        "Shapes",
                        "shapes",
                        matches!(self.canvas.active_tool, ActiveTool::DrawShape(_)),
                        theme,
                        || {
                            self.canvas.active_tool = ActiveTool::DrawShape(ShapeKind::Rectangle);
                        },
                    );
                });
            });

            // Arrange (Exact order from picture-2.png)
            flat_ribbon_group(ui, theme, "Arrange", |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if compact_ribbon_row_btn(ui, "Bring Forward", "bring_front", theme) {
                            pending.push(CommandRef::from(CMD_BRING_FORWARD));
                        }
                        if compact_ribbon_row_btn(ui, "Send Backward", "send_back", theme) {
                            pending.push(CommandRef::from(CMD_SEND_BACKWARD));
                        }
                        ui.menu_button("Align", |ui| {
                            for (lbl, op) in [
                                ("Align Left", AlignOp::Left),
                                ("Align Center", AlignOp::CenterH),
                                ("Align Right", AlignOp::Right),
                                ("Align Top", AlignOp::Top),
                                ("Align Middle", AlignOp::CenterV),
                                ("Align Bottom", AlignOp::Bottom),
                                ("Distribute Horizontally", AlignOp::DistributeH),
                                ("Distribute Vertically", AlignOp::DistributeV),
                            ] {
                                if ui.button(lbl).clicked() {
                                    self.align_selected(op);
                                    ui.close();
                                }
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if compact_ribbon_row_btn(ui, "Group", "block", theme) {
                            pending.push(CommandRef::from(CMD_GROUP));
                        }
                        if compact_ribbon_row_btn(ui, "Ungroup", "pages", theme) {
                            pending.push(CommandRef::from(CMD_UNGROUP));
                        }
                        if compact_ribbon_row_btn(ui, "Rotate", "rotate", theme) {
                            pending.push(CommandRef::from(CMD_ROTATE_90));
                        }
                    });
                });
            });

            // Editing (Exact order from picture-2.png: Find, Replace, Select)
            flat_ribbon_group(ui, theme, "Editing", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if compact_ribbon_row_btn(ui, "Find", "zoom_in", theme) {
                        self.modal = Some(ModalDialog::FindReplace);
                    }
                    if compact_ribbon_row_btn(ui, "Replace", "duplicate", theme) {
                        self.modal = Some(ModalDialog::FindReplace);
                    }
                    if compact_ribbon_row_btn(ui, "Select All", "select", theme) {
                        pending.push(CommandRef::from(CMD_SELECT_ALL));
                    }
                });
            });
        });
    }

    fn show_insert_ribbon(
        &mut self,
        ui: &mut Ui,
        theme: &ThemeTokens,
        _btn_style: &craft_ui::buttons::IconButtonStyle,
        pending: &mut Vec<CommandRef>,
    ) {
        ui.horizontal(|ui| {
            flat_ribbon_group(ui, theme, "Pages", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(ui, "Blank\nPage", "add_page", false, theme, || {
                        pending.push(CommandRef::from(CMD_INSERT_PAGE));
                    });
                    tall_ribbon_btn(ui, "Duplicate\nPage", "duplicate", false, theme, || {
                        pending.push(CommandRef::from(CMD_DUPLICATE_PAGE));
                    });
                });
            });
            flat_ribbon_group(ui, theme, "Tables & Illustrations", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(ui, "Table", "table", false, theme, || {
                        self.insert_table(4, 3);
                    });
                    tall_ribbon_btn(ui, "Pictures", "picture", false, theme, || {
                        self.modal = Some(ModalDialog::InsertPicture);
                    });
                    ui.menu_button("Shapes", |ui| {
                        for sk in ShapeKind::ALL {
                            if ui.button(sk.label()).clicked() {
                                self.insert_shape(sk);
                                ui.close();
                            }
                        }
                    });
                });
            });
            flat_ribbon_group(ui, theme, "Building Blocks", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(ui, "Page\nParts", "block", false, theme, || {
                        self.insert_building_block(BuildingBlockKind::HeaderBanner);
                    });
                    tall_ribbon_btn(ui, "Calendars", "calendar", false, theme, || {
                        self.insert_building_block(BuildingBlockKind::MonthlyCalendar {
                            year: 2026,
                            month: 12,
                        });
                    });
                    ui.vertical(|ui| {
                        if ui.small_button("Pull Quote").clicked() {
                            self.insert_building_block(BuildingBlockKind::PullQuote);
                        }
                        if ui.small_button("Sidebar").clicked() {
                            self.insert_building_block(BuildingBlockKind::Sidebar);
                        }
                        if ui.small_button("Coupon").clicked() {
                            self.insert_building_block(BuildingBlockKind::CouponBox);
                        }
                    });
                });
            });
            flat_ribbon_group(ui, theme, "Text & Business", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(ui, "Draw\nText Box", "textbox", false, theme, || {
                        self.insert_textbox();
                    });
                    tall_ribbon_btn(ui, "WordArt", "wordart", false, theme, || {
                        self.insert_wordart();
                    });
                    tall_ribbon_btn(ui, "Business\nInfo", "inspector", false, theme, || {
                        self.insert_business_info_card();
                    });
                });
            });
        });
    }

    fn show_page_design_ribbon(
        &mut self,
        ui: &mut Ui,
        theme: &ThemeTokens,
        _btn_style: &craft_ui::buttons::IconButtonStyle,
        pending: &mut Vec<CommandRef>,
    ) {
        ui.horizontal(|ui| {
            // Template (matching picture-1.png)
            flat_ribbon_group(ui, theme, "Template", |ui| {
                tall_ribbon_btn(ui, "Change\nTemplate", "new", false, theme, || {
                    self.backstage = Some(BackstageTab::New);
                });
            });

            // Page Setup (matching picture-1.png: Margins, Orientation, Size)
            flat_ribbon_group(ui, theme, "Page Setup", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(ui, "Margins", "guides", false, theme, || {
                        self.modal = Some(ModalDialog::PageSetup);
                    });
                    tall_ribbon_btn(
                        ui,
                        if self.pub_doc.orientation == Orientation::Portrait {
                            "Portrait"
                        } else {
                            "Landscape"
                        },
                        "single_page",
                        false,
                        theme,
                        || {
                            self.push_undo();
                            self.pub_doc.orientation = match self.pub_doc.orientation {
                                Orientation::Portrait => Orientation::Landscape,
                                Orientation::Landscape => Orientation::Portrait,
                            };
                            self.canvas.request_fit_page = true;
                        },
                    );
                    ui.vertical(|ui| {
                        ui.small("Size");
                        let mut cur_size = self.pub_doc.page_size;
                        ComboBox::from_id_salt("page_size_combo")
                            .width(116.0)
                            .selected_text(cur_size.label())
                            .show_ui(ui, |ui| {
                                for p in PageSizePreset::ALL_NAMED {
                                    if ui.selectable_value(&mut cur_size, p, p.label()).changed() {
                                        self.push_undo();
                                        self.pub_doc.page_size = p;
                                        self.canvas.request_fit_page = true;
                                    }
                                }
                            });
                    });
                });
            });

            // Layout (matching picture-1.png: Guides + Align To [x] Guides / [x] Objects)
            flat_ribbon_group(ui, theme, "Layout", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(
                        ui,
                        "Guides",
                        "guides",
                        self.pub_doc.guides.show_guides,
                        theme,
                        || {
                            self.pub_doc.guides.show_guides = !self.pub_doc.guides.show_guides;
                        },
                    );
                    ui.vertical(|ui| {
                        ui.small("Align To");
                        ui.checkbox(&mut self.pub_doc.guides.snap_to_guides, "Guides");
                        ui.checkbox(&mut self.pub_doc.guides.snap_to_objects, "Objects");
                    });
                });
            });

            // Pages (matching picture-1.png: Delete, Move, Rename)
            flat_ribbon_group(ui, theme, "Pages", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if compact_ribbon_row_btn(ui, "Delete", "delete", theme) {
                        pending.push(CommandRef::from(CMD_DELETE_PAGE));
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("Up")
                            .on_hover_text("Move page earlier")
                            .clicked()
                        {
                            self.push_undo();
                            self.pub_doc.move_page_up(self.pub_doc.active_page);
                        }
                        if ui
                            .small_button("Down")
                            .on_hover_text("Move page later")
                            .clicked()
                        {
                            self.push_undo();
                            self.pub_doc.move_page_down(self.pub_doc.active_page);
                        }
                    });
                    if compact_ribbon_row_btn(ui, "Rename", "textbox", theme) {
                        self.rename_page_buf = self
                            .pub_doc
                            .current_page()
                            .map(|p| p.name.clone())
                            .unwrap_or_default();
                        self.modal = Some(ModalDialog::RenamePage);
                    }
                });
            });

            // Schemes multi-column gallery (matching picture-1.png!)
            flat_ribbon_group(ui, theme, "Schemes", |ui| {
                ScrollArea::horizontal().max_width(480.0).show(ui, |ui| {
                    let cols = 6;
                    let rows = 3;
                    egui::Grid::new("scheme_gallery_grid")
                        .spacing(vec2(6.0, 2.0))
                        .show(ui, |ui| {
                            for r in 0..rows {
                                for c in 0..cols {
                                    let idx = c * rows + r;
                                    if let Some(&cs) = ColorSchemeId::ALL.get(idx) {
                                        let active = self.pub_doc.color_scheme == cs;
                                        let (rect, resp) = ui
                                            .allocate_exact_size(vec2(96.0, 18.0), Sense::click());
                                        if active || resp.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                2.0,
                                                if active {
                                                    Color32::from_rgb(208, 218, 216)
                                                } else {
                                                    Color32::from_rgb(228, 232, 232)
                                                },
                                            );
                                        }
                                        let swatches = cs.swatches();
                                        for (si, rgb) in swatches.iter().enumerate() {
                                            let sr = Rect::from_min_size(
                                                pos2(
                                                    rect.left() + 3.0 + si as f32 * 6.5,
                                                    rect.top() + 4.0,
                                                ),
                                                vec2(6.0, 10.0),
                                            );
                                            ui.painter().rect_filled(
                                                sr,
                                                0.0,
                                                Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                                            );
                                        }
                                        ui.painter().text(
                                            pos2(rect.left() + 39.0, rect.center().y),
                                            Align2::LEFT_CENTER,
                                            cs.name(),
                                            FontId::proportional(10.5),
                                            theme.text,
                                        );
                                        if resp.clicked() {
                                            self.push_undo();
                                            self.pub_doc.apply_color_scheme(cs);
                                        }
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
            });

            // Page Background (matching picture-1.png)
            flat_ribbon_group(ui, theme, "Page Background", |ui| {
                ui.horizontal(|ui| {
                    let pal = self.pub_doc.color_scheme.palette();
                    ui.menu_button("Background", |ui| {
                        if ui.button("White").clicked()
                            && let Some(p) = self.pub_doc.current_page_mut()
                        {
                            p.background = PageBackground::Solid([255, 255, 255, 255]);
                            ui.close();
                        }
                        if ui.button("Warm Ivory").clicked()
                            && let Some(p) = self.pub_doc.current_page_mut()
                        {
                            p.background = PageBackground::Solid([253, 250, 242, 255]);
                            ui.close();
                        }
                        if ui.button("Scheme Top Gradient").clicked()
                            && let Some(p) = self.pub_doc.current_page_mut()
                        {
                            p.background =
                                PageBackground::TopGradient(pal.accent2, [255, 255, 255, 255]);
                            ui.close();
                        }
                    });
                    tall_ribbon_btn(
                        ui,
                        "Master\nPages",
                        "master",
                        self.pub_doc.editing_master,
                        theme,
                        || {
                            pending.push(CommandRef::from(CMD_TOGGLE_MASTER));
                        },
                    );
                });
            });
        });
    }

    fn show_mailings_ribbon(&mut self, ui: &mut Ui, theme: &ThemeTokens) {
        ui.horizontal(|ui| {
            flat_ribbon_group(ui, theme, "Start", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(ui, "Select\nRecipients", "table", false, theme, || {
                        self.modal = Some(ModalDialog::MailMergeRecipients);
                    });
                    tall_ribbon_btn(ui, "Address\nBlock", "textbox", false, theme, || {
                        self.insert_merge_field("<<Address Block>>");
                    });
                    tall_ribbon_btn(ui, "Greeting\nLine", "wordart", false, theme, || {
                        self.insert_merge_field("<<Greeting Line>>");
                    });
                });
            });
            flat_ribbon_group(ui, theme, "Write & Insert Fields", |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        for (lbl, tok) in [
                            ("First Name", "<<First Name>>"),
                            ("Last Name", "<<Last Name>>"),
                            ("Organization", "<<Organization>>"),
                        ] {
                            if ui.small_button(lbl).clicked() {
                                self.insert_merge_field(tok);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        for (lbl, tok) in [
                            ("Address", "<<Street Address>>"),
                            ("City/ZIP", "<<City, State ZIP>>"),
                            ("Email", "<<Email>>"),
                        ] {
                            if ui.small_button(lbl).clicked() {
                                self.insert_merge_field(tok);
                            }
                        }
                    });
                });
            });
            flat_ribbon_group(ui, theme, "Preview Results", |ui| {
                let count = self.pub_doc.mail_merge.recipients.len();
                ui.vertical(|ui| {
                    ui.checkbox(&mut self.pub_doc.mail_merge.preview, "Preview Results");
                    ui.horizontal(|ui| {
                        if ui.small_button("<").clicked() && count > 0 {
                            self.pub_doc.mail_merge.current_index =
                                self.pub_doc.mail_merge.current_index.saturating_sub(1);
                        }
                        let shown = if count == 0 {
                            0
                        } else {
                            self.pub_doc.mail_merge.current_index + 1
                        };
                        ui.label(format!("{shown} of {count}"));
                        if ui.small_button(">").clicked() && count > 0 {
                            self.pub_doc.mail_merge.current_index =
                                (self.pub_doc.mail_merge.current_index + 1).min(count - 1);
                        }
                    });
                });
            });
            flat_ribbon_group(ui, theme, "Finish", |ui| {
                tall_ribbon_btn(ui, "Export\nPDF", "pdf", false, theme, || {
                    self.path_input = format!(
                        "{}_merged.pdf",
                        self.pub_doc.title.trim_end_matches(".pubx")
                    );
                    self.backstage = Some(BackstageTab::Export);
                });
            });
        });
    }

    fn show_review_ribbon(
        &mut self,
        ui: &mut Ui,
        theme: &ThemeTokens,
        _btn_style: &craft_ui::buttons::IconButtonStyle,
        pending: &mut Vec<CommandRef>,
    ) {
        ui.horizontal(|ui| {
            flat_ribbon_group(ui, theme, "Preflight", |ui| {
                tall_ribbon_btn(ui, "Design\nChecker", "checker", false, theme, || {
                    pending.push(CommandRef::from(CMD_RUN_CHECKER));
                });
            });
            flat_ribbon_group(ui, theme, "Proofing", |ui| {
                let words: usize = self
                    .pub_doc
                    .pages
                    .iter()
                    .flat_map(|p| p.objects.iter())
                    .map(|o| match &o.kind {
                        PubObjectKind::TextBox(t) => t.text.split_whitespace().count(),
                        _ => 0,
                    })
                    .sum();
                let objects: usize = self.pub_doc.pages.iter().map(|p| p.objects.len()).sum();
                ui.vertical(|ui| {
                    ui.label(format!(
                        "{} page(s)  •  {} object(s)",
                        self.pub_doc.pages.len(),
                        objects
                    ));
                    ui.label(format!(
                        "{words} words  •  {} preflight notes",
                        self.issues.len()
                    ));
                });
            });
        });
    }

    fn show_view_ribbon(
        &mut self,
        ui: &mut Ui,
        theme: &ThemeTokens,
        _btn_style: &craft_ui::buttons::IconButtonStyle,
        pending: &mut Vec<CommandRef>,
    ) {
        ui.horizontal(|ui| {
            // Views (matching picture-6.png: Normal, Master Page)
            flat_ribbon_group(ui, theme, "Views", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(
                        ui,
                        "Normal",
                        "single_page",
                        !self.pub_doc.editing_master,
                        theme,
                        || {
                            self.pub_doc.editing_master = false;
                        },
                    );
                    tall_ribbon_btn(
                        ui,
                        "Master\nPage",
                        "master",
                        self.pub_doc.editing_master,
                        theme,
                        || {
                            self.pub_doc.editing_master = true;
                        },
                    );
                });
            });

            // Layout (matching picture-6.png: Single Page, Two-Page Spread)
            flat_ribbon_group(ui, theme, "Layout", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(
                        ui,
                        "Single\nPage",
                        "single_page",
                        !self.pub_doc.two_page_spread,
                        theme,
                        || {
                            self.pub_doc.two_page_spread = false;
                            self.canvas.request_fit_page = true;
                        },
                    );
                    tall_ribbon_btn(
                        ui,
                        "Two-Page\nSpread",
                        "spread",
                        self.pub_doc.two_page_spread,
                        theme,
                        || {
                            pending.push(CommandRef::from(CMD_TOGGLE_SPREAD));
                        },
                    );
                });
            });

            // Show checkboxes (matching picture-6.png!)
            flat_ribbon_group(ui, theme, "Show", |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.checkbox(&mut self.pub_doc.guides.show_boundaries, "Boundaries");
                        ui.checkbox(&mut self.pub_doc.guides.show_guides, "Guides");
                    });
                    ui.vertical(|ui| {
                        if ui.checkbox(&mut self.prefs.show_rulers, "Rulers").changed() {
                            self.save_prefs();
                        }
                        if ui
                            .checkbox(&mut self.prefs.show_nav_pane, "Page Navigation")
                            .changed()
                        {
                            self.save_prefs();
                        }
                    });
                    ui.vertical(|ui| {
                        if ui
                            .checkbox(&mut self.prefs.show_inspector, "Format Inspector")
                            .changed()
                        {
                            self.save_prefs();
                        }
                        ui.checkbox(&mut self.show_classic_menu, "Classic Menu Bar");
                    });
                });
            });

            // Zoom (matching picture-6.png: 100%, Whole Page, Zoom dropdown, Page Width)
            flat_ribbon_group(ui, theme, "Zoom", |ui| {
                ui.horizontal(|ui| {
                    tall_ribbon_btn(
                        ui,
                        "100%",
                        "zoom_in",
                        (self.canvas.zoom - 1.0).abs() < 0.02,
                        theme,
                        || {
                            pending.push(CommandRef::from(CMD_ZOOM_100));
                        },
                    );
                    tall_ribbon_btn(ui, "Whole\nPage", "zoom_fit", false, theme, || {
                        pending.push(CommandRef::from(CMD_ZOOM_FIT));
                    });
                    ui.vertical(|ui| {
                        let pct = (self.canvas.zoom * 100.0).round() as i32;
                        let mut z_val = self.canvas.zoom;
                        ComboBox::from_id_salt("view_zoom_combo")
                            .width(64.0)
                            .selected_text(format!("{pct}%"))
                            .show_ui(ui, |ui| {
                                for z in [0.5, 0.71, 0.75, 1.0, 1.25, 1.5, 2.0] {
                                    if ui
                                        .selectable_value(
                                            &mut z_val,
                                            z,
                                            format!("{}%", (z * 100.0).round() as i32),
                                        )
                                        .changed()
                                    {
                                        self.canvas.zoom = z;
                                    }
                                }
                            });
                        if ui.small_button("Page Width").clicked() {
                            self.canvas.zoom = 1.15;
                            self.canvas.pan_pt = Vec2::ZERO;
                        }
                    });
                });
            });

            // Window / Units
            flat_ribbon_group(ui, theme, "Preferences", |ui| {
                ui.vertical(|ui| {
                    ComboBox::from_id_salt("units_combo")
                        .width(74.0)
                        .selected_text(self.prefs.unit.label())
                        .show_ui(ui, |ui| {
                            for u in [
                                MeasureUnit::Inches,
                                MeasureUnit::Centimeters,
                                MeasureUnit::Points,
                            ] {
                                if ui
                                    .selectable_value(&mut self.prefs.unit, u, u.label())
                                    .changed()
                                {
                                    self.save_prefs();
                                }
                            }
                        });
                    ComboBox::from_id_salt("app_theme_combo")
                        .width(120.0)
                        .selected_text(self.prefs.theme.label())
                        .show_ui(ui, |ui| {
                            for t in AppTheme::ALL {
                                if ui
                                    .selectable_value(&mut self.prefs.theme, t, t.label())
                                    .changed()
                                {
                                    self.save_prefs();
                                }
                            }
                        });
                });
            });
        });
    }

    fn show_help_ribbon(&mut self, ui: &mut Ui, theme: &ThemeTokens) {
        ui.horizontal(|ui| {
            flat_ribbon_group(ui, theme, "Help & Shortcuts", |ui| {
                ui.vertical(|ui| {
                    ui.label("Craft Publisher — Desktop Publishing built with craft-libs (craft-ui, craft-menu, craft-keymap, craft-text, craft-pdf, craft-print)");
                    ui.small("Shortcuts: Ctrl+N Templates • Ctrl+S Save • Ctrl+E Export PDF • Ctrl+P Print • Ctrl+Z/Y Undo/Redo • Double-click text/table to edit");
                });
            });
        });
    }

    fn show_format_ribbon(
        &mut self,
        ui: &mut Ui,
        theme: &ThemeTokens,
        btn_style: &craft_ui::buttons::IconButtonStyle,
        pending: &mut Vec<CommandRef>,
    ) {
        let Some(sel_id) = self.canvas.selected_ids.first().copied() else {
            ui.label("Select an object on the page to format it.");
            return;
        };
        let Some(obj) = self
            .pub_doc
            .current_page()
            .and_then(|p| p.objects.iter().find(|o| o.id == sel_id))
            .cloned()
        else {
            return;
        };
        let unit = self.prefs.unit;
        ui.horizontal(|ui| {
            flat_ribbon_group(ui, theme, "Size & Position", |ui| {
                let mut x = unit.from_pt(obj.rect_pt[0]);
                let mut y = unit.from_pt(obj.rect_pt[1]);
                let mut w = unit.from_pt(obj.rect_pt[2]);
                let mut h = unit.from_pt(obj.rect_pt[3]);
                ui.horizontal(|ui| {
                    ui.label("X:");
                    if ui.add(egui::DragValue::new(&mut x).speed(0.05)).changed() {
                        self.update_object(sel_id, |o| o.rect_pt[0] = unit.to_pt(x));
                    }
                    ui.label("Y:");
                    if ui.add(egui::DragValue::new(&mut y).speed(0.05)).changed() {
                        self.update_object(sel_id, |o| o.rect_pt[1] = unit.to_pt(y));
                    }
                    ui.label("W:");
                    if ui
                        .add(egui::DragValue::new(&mut w).speed(0.05).range(0.1..=40.0))
                        .changed()
                    {
                        self.update_object(sel_id, |o| o.rect_pt[2] = unit.to_pt(w).max(12.0));
                    }
                    ui.label("H:");
                    if ui
                        .add(egui::DragValue::new(&mut h).speed(0.05).range(0.1..=40.0))
                        .changed()
                    {
                        self.update_object(sel_id, |o| o.rect_pt[3] = unit.to_pt(h).max(8.0));
                    }
                });
            });
            flat_ribbon_group(ui, theme, "Effects & Arrange", |ui| {
                ui.horizontal(|ui| {
                    let mut shadow = obj.shadow;
                    if ui.checkbox(&mut shadow, "Shadow").changed() {
                        self.update_object(sel_id, |o| o.shadow = shadow);
                    }
                    let mut locked = obj.locked;
                    if ui.checkbox(&mut locked, "Lock").changed() {
                        self.update_object(sel_id, |o| o.locked = locked);
                    }
                    ribbon_icon_btn(ui, "Bring Front", "bring_front", false, btn_style, || {
                        pending.push(CommandRef::from(CMD_BRING_FRONT));
                    });
                    ribbon_icon_btn(ui, "Send Back", "send_back", false, btn_style, || {
                        pending.push(CommandRef::from(CMD_SEND_BACK));
                    });
                });
            });
        });
    }

    fn show_status_bar(&mut self, ui: &mut Ui, theme: &ThemeTokens, pending: &mut Vec<CommandRef>) {
        egui::Panel::bottom("mspub_status_bar")
            .frame(
                Frame::new()
                    .fill(theme.status_bg)
                    .inner_margin(Margin::symmetric(8, 3)),
            )
            .show_separator_line(true)
            .show(ui, |ui| {
                let btn_style = theme.icon_button_style();
                ui.horizontal(|ui| {
                    let fg = theme.status_fg;
                    ui.label(
                        egui::RichText::new(format!(
                            "Page: {} of {}",
                            self.pub_doc.active_page + 1,
                            self.pub_doc.pages.len()
                        ))
                        .color(fg)
                        .size(11.0),
                    );
                    ui.separator();

                    let coord = self
                        .canvas
                        .cursor_page_pt
                        .map(|p| {
                            format!(
                                "{:.2}, {:.2} {}.",
                                self.prefs.unit.from_pt(p.x),
                                self.prefs.unit.from_pt(p.y),
                                self.prefs.unit.label()
                            )
                        })
                        .unwrap_or_else(|| "0.00, 0.00 in.".to_owned());
                    let (tri_r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                    let tc = tri_r.center();
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![
                            pos2(tc.x - 2.5, tc.y - 4.0),
                            pos2(tc.x + 3.5, tc.y + 1.0),
                            pos2(tc.x - 1.5, tc.y + 4.0),
                        ],
                        fg,
                        Stroke::NONE,
                    ));
                    ui.label(egui::RichText::new(coord).color(fg).size(11.0));

                    if let Some(sel_id) = self.canvas.selected_ids.first().copied()
                        && let Some(obj) = self
                            .pub_doc
                            .current_page()
                            .and_then(|p| p.objects.iter().find(|o| o.id == sel_id))
                    {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  ({} × {})",
                                obj.name,
                                self.prefs.unit.format(obj.rect_pt[2]),
                                self.prefs.unit.format(obj.rect_pt[3])
                            ))
                            .color(fg)
                            .size(11.0),
                        );
                    }

                    if let Some(toast) = &self.status_toast {
                        ui.separator();
                        ui.label(egui::RichText::new(toast).color(theme.accent).size(11.0));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let zoom_pct = (self.canvas.zoom * 100.0).round() as i32;
                        if IconButton::new("Whole Page", vec2(20.0, 18.0), &btn_style)
                            .show(ui, |ui, r, tint| {
                                egui::Image::new(icon_source("zoom_fit"))
                                    .tint(tint)
                                    .paint_at(ui, r.shrink(3.0));
                            })
                            .on_hover_text("Whole Page")
                            .clicked()
                        {
                            pending.push(CommandRef::from(CMD_ZOOM_FIT));
                        }
                        ui.label(
                            egui::RichText::new(format!("{zoom_pct}%"))
                                .color(fg)
                                .size(11.0),
                        );
                        if ui.small_button("+").clicked() {
                            pending.push(CommandRef::from(CMD_ZOOM_IN));
                        }
                        ui.add(
                            egui::Slider::new(&mut self.canvas.zoom, 0.25..=3.0).show_value(false),
                        );
                        if ui.small_button("−").clicked() {
                            pending.push(CommandRef::from(CMD_ZOOM_OUT));
                        }
                        ui.separator();
                        if IconButton::new("Two-Page Spread", vec2(20.0, 18.0), &btn_style)
                            .selected(self.pub_doc.two_page_spread)
                            .show(ui, |ui, r, tint| {
                                egui::Image::new(icon_source("spread"))
                                    .tint(tint)
                                    .paint_at(ui, r.shrink(3.0));
                            })
                            .on_hover_text("Two-Page Spread")
                            .clicked()
                        {
                            pending.push(CommandRef::from(CMD_TOGGLE_SPREAD));
                        }
                        if IconButton::new("Single Page", vec2(20.0, 18.0), &btn_style)
                            .selected(!self.pub_doc.two_page_spread)
                            .show(ui, |ui, r, tint| {
                                egui::Image::new(icon_source("single_page"))
                                    .tint(tint)
                                    .paint_at(ui, r.shrink(3.0));
                            })
                            .on_hover_text("Single Page")
                            .clicked()
                        {
                            self.pub_doc.two_page_spread = false;
                            self.canvas.request_fit_page = true;
                        }
                    });
                });
            });
    }

    fn show_backstage_view(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        active_tab: BackstageTab,
        theme: &ThemeTokens,
    ) {
        // Left solid Publisher Teal Backstage rail (matching picture-3, picture-4, picture-5!)
        egui::Panel::left("mspub_backstage_rail")
            .exact_size(136.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(theme.title_bg)
                    .inner_margin(Margin::symmetric(0, 12)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                        ui.painter().circle_stroke(
                            r.center(),
                            14.0,
                            Stroke::new(1.5, Color32::WHITE),
                        );
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            "←",
                            FontId::proportional(16.0),
                            Color32::WHITE,
                        );
                        if resp.on_hover_text("Back to Publication").clicked() {
                            self.backstage = None;
                        }
                    });
                    ui.add_space(14.0);

                    let nav_items = [
                        (BackstageTab::Info, "Info"),
                        (BackstageTab::New, "New"),
                        (BackstageTab::Open, "Open"),
                        (BackstageTab::SaveAs, "Save As"),
                        (BackstageTab::Print, "Print"),
                        (BackstageTab::Export, "Export"),
                        (BackstageTab::Options, "Options"),
                    ];
                    for (tab, label) in nav_items {
                        let sel = tab == active_tab;
                        let bg = if sel {
                            Color32::from_white_alpha(38)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let btn = egui::Button::new(
                            egui::RichText::new(format!("    {label}"))
                                .color(Color32::WHITE)
                                .size(13.0),
                        )
                        .fill(bg)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::ZERO)
                        .min_size(vec2(136.0, 34.0));
                        if ui.add(btn).clicked() {
                            self.backstage = Some(tab);
                        }
                    }

                    ui.add_space(10.0);
                    let close_btn = egui::Button::new(
                        egui::RichText::new("    Close Backstage")
                            .color(Color32::WHITE)
                            .size(12.5),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .min_size(vec2(136.0, 32.0));
                    if ui.add(close_btn).clicked() {
                        self.backstage = None;
                    }
                });
            });

        // Right Backstage content panel
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::from_rgb(245, 245, 245)).inner_margin(Margin::same(28)))
            .show(ui, |ui| match active_tab {
                BackstageTab::Info => {
                    ui.label(egui::RichText::new("Info").size(28.0).color(theme.text));
                    ui.add_space(16.0);
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(440.0);
                            let bi = self.pub_doc.business_info.clone();
                            let bi_summary = format!(
                                "Organization: {}\nIndividual: {} ({})\nTagline: {}\nPhone: {}  |  Email: {}",
                                bi.organization, bi.individual, bi.job_title, bi.tagline, bi.phone, bi.email
                            );
                            backstage_action_card(
                                ui,
                                theme,
                                "Edit Business\nInformation",
                                "Business Information",
                                &bi_summary,
                                || {
                                    self.backstage = None;
                                    self.modal = Some(ModalDialog::BusinessInfoEditor);
                                },
                            );
                            ui.add_space(16.0);
                            backstage_action_card(
                                ui,
                                theme,
                                "Run Design\nChecker",
                                "Design Checker",
                                "Use Design Checker to find potential problems in your publication before printing or exporting to PDF.",
                                || {
                                    self.issues = run_design_checker(&self.pub_doc);
                                    self.prefs.show_inspector = true;
                                    self.inspector_tab = InspectorTab::DesignChecker;
                                    self.backstage = None;
                                },
                            );
                            ui.add_space(16.0);
                            backstage_action_card(
                                ui,
                                theme,
                                "Export as\nPDF",
                                "Create PDF Document",
                                "Export this publication as a vector PDF using Craft PDF.",
                                || {
                                    self.backstage = Some(BackstageTab::Export);
                                },
                            );
                        });
                        ui.add_space(36.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Publication Properties").size(15.0).color(theme.text));
                            ui.add_space(8.0);
                            let [pw, ph] = self.pub_doc.page_dims_pt();
                            egui::Grid::new("pub_props_grid").spacing(vec2(18.0, 6.0)).show(ui, |ui| {
                                ui.label("Title");
                                ui.label(&self.pub_doc.title);
                                ui.end_row();
                                ui.label("Color Scheme");
                                ui.label(egui::RichText::new(self.pub_doc.color_scheme.name()).color(theme.accent));
                                ui.end_row();
                                ui.label("Color Mode");
                                ui.label("RGB");
                                ui.end_row();
                                ui.label("Publication Mode");
                                ui.label("Print");
                                ui.end_row();
                                ui.label("Pages");
                                ui.label(self.pub_doc.pages.len().to_string());
                                ui.end_row();
                                ui.label("Page Size");
                                ui.label(format!("{:.2} x {:.2} in.", pw / 72.0, ph / 72.0));
                                ui.end_row();
                            });
                        });
                    });
                }
                BackstageTab::New => {
                    ui.label(egui::RichText::new("New").size(28.0).color(theme.text));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.template_search)
                                .hint_text("Search templates...")
                                .desired_width(340.0),
                        );
                    });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("FEATURED").color(theme.accent).strong());
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("BUILT-IN").color(theme.muted_text));
                    });
                    ui.add_space(12.0);
                    let q = self.template_search.to_lowercase();
                    ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(16.0, 16.0);
                            for tpl in TemplateKind::ALL {
                                if !q.is_empty() && !tpl.label().to_lowercase().contains(&q) {
                                    continue;
                                }
                                Frame::new()
                                    .fill(Color32::WHITE)
                                    .stroke(Stroke::new(1.0, theme.hairline))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.set_width(172.0);
                                        ui.vertical_centered(|ui| {
                                            let preview_doc = Publication::from_template(tpl);
                                            let (rect, resp) = ui.allocate_exact_size(vec2(150.0, 170.0), Sense::click());
                                            paint_page_thumbnail(ui, ui.painter(), rect, &preview_doc, 0);
                                            ui.add_space(6.0);
                                            ui.strong(tpl.label());
                                            ui.small(tpl.subtitle());
                                            if resp.clicked() || ui.button("Create").clicked() {
                                                self.pub_doc = preview_doc;
                                                self.undo_stack.clear();
                                                self.redo_stack.clear();
                                                self.canvas.selected_ids.clear();
                                                self.canvas.request_fit_page = true;
                                                self.issues = run_design_checker(&self.pub_doc);
                                                self.backstage = None;
                                            }
                                        });
                                    });
                            }
                        });
                    });
                }
                BackstageTab::Print => {
                    ui.label(egui::RichText::new("Print").size(28.0).color(theme.text));
                    ui.add_space(12.0);
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(270.0);
                            let discover: PrintDiscover = Box::new(|| {
                                let (tx, rx) = mpsc::channel();
                                std::thread::spawn(move || {
                                    let found: Vec<UiPrinter> = craft_print::printers()
                                        .into_iter()
                                        .map(|p| UiPrinter {
                                            name: p.name,
                                            label: p.description,
                                            default: p.default,
                                        })
                                        .collect();
                                    let _ = tx.send(found);
                                });
                                rx
                            });
                            let labels = PrintLabels {
                                printer: "Printer",
                                select_printer: "Select a printer...",
                                refresh: "Refresh Printers",
                                copies: "Copies of print job",
                                printer_default: "Printer default",
                                duplex: "Duplex",
                                one_sided: "Print One Sided",
                                long_edge: "Two-sided (long edge)",
                                short_edge: "Two-sided (short edge)",
                                grayscale: "Grayscale",
                            };
                            let can_print = self.print_state.ready();
                            if ui
                                .add_enabled(
                                    can_print,
                                    egui::Button::new(egui::RichText::new("Print").size(15.0).strong())
                                        .min_size(vec2(96.0, 56.0)),
                                )
                                .clicked()
                                && let Ok(pdf_bytes) = render_publication_pdf(&self.pub_doc)
                            {
                                let ps = self.print_state.settings.clone();
                                let title = self.pub_doc.title.clone();
                                let (tx, rx) = mpsc::channel();
                                std::thread::spawn(move || {
                                    let job = PrintJob {
                                        printer: if ps.printer.is_empty() { None } else { Some(ps.printer) },
                                        copies: ps.copies,
                                        collate: true,
                                        duplex: ps.duplex.map(|d| match d {
                                            UiDuplex::Off => PrintDuplex::Off,
                                            UiDuplex::LongEdge => PrintDuplex::LongEdge,
                                            UiDuplex::ShortEdge => PrintDuplex::ShortEdge,
                                        }),
                                        scaling: PrintScaling::ShrinkToFit,
                                        grayscale: ps.grayscale,
                                        title,
                                        options: Vec::new(),
                                    };
                                    let res = craft_print::submit(&pdf_bytes, &job).map_err(|e| e.to_string());
                                    let _ = tx.send(res);
                                });
                                let _ = self.print_state.begin(rx);
                            }
                            ui.add_space(10.0);
                            self.print_state.show(ui, Id::unique("mspub_print_ui"), &discover, &labels);
                            if let Some(msg) = &self.print_state.message {
                                ui.add_space(6.0);
                                ui.small(format!("Status: {msg:?}"));
                            }
                        });
                        ui.separator();
                        // Live Print Preview with 8.5" / 11" dimension callouts (matching picture-4.png!)
                        ui.vertical_centered(|ui| {
                            let [pw, ph] = self.pub_doc.page_dims_pt();
                            ui.small(format!("{:.1}\"", pw / 72.0));
                            let avail = ui.available_size();
                            let preview_size = vec2((avail.x - 40.0).clamp(200.0, 440.0), (avail.y - 60.0).clamp(240.0, 560.0));
                            let (rect, _) = ui.allocate_exact_size(preview_size, Sense::hover());
                            paint_page_thumbnail(ui, ui.painter(), rect, &self.pub_doc, self.pub_doc.active_page);
                            ui.small(format!(
                                "Page {} of {}   •   {:.1}\" × {:.1}\"",
                                self.pub_doc.active_page + 1,
                                self.pub_doc.pages.len(),
                                pw / 72.0,
                                ph / 72.0
                            ));
                        });
                    });
                }
                BackstageTab::Open | BackstageTab::SaveAs | BackstageTab::Export => {
                    let (heading, action_lbl) = match active_tab {
                        BackstageTab::Open => ("Open Publication (.pubx)", "Open"),
                        BackstageTab::SaveAs => ("Save Publication As (.pubx)", "Save"),
                        _ => ("Export to PDF", "Export PDF"),
                    };
                    ui.label(egui::RichText::new(heading).size(28.0).color(theme.text));
                    ui.add_space(14.0);
                    ui.label("Destination / File path:");
                    ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(480.0));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button(action_lbl).clicked() {
                            let p = PathBuf::from(self.path_input.trim());
                            match active_tab {
                                BackstageTab::SaveAs => self.save_to_path(&p),
                                BackstageTab::Open => self.load_from_path(&p),
                                _ => match export_pdf_to_path(&self.pub_doc, &p) {
                                    Ok(()) => self.status_toast = Some(format!("Exported PDF to {}", p.display())),
                                    Err(e) => self.status_toast = Some(format!("PDF export failed: {e}")),
                                },
                            }
                            self.backstage = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.backstage = None;
                        }
                    });
                }
                BackstageTab::Options => {
                    ui.label(egui::RichText::new("Options").size(28.0).color(theme.text));
                    ui.add_space(12.0);
                    ui.label("Office Theme:");
                    for t in AppTheme::ALL {
                        if ui.selectable_value(&mut self.prefs.theme, t, t.label()).changed() {
                            self.save_prefs();
                        }
                    }
                    ui.add_space(10.0);
                    ui.label("Measurement Units:");
                    for u in [MeasureUnit::Inches, MeasureUnit::Centimeters, MeasureUnit::Points] {
                        if ui.selectable_value(&mut self.prefs.unit, u, u.label()).changed() {
                            self.save_prefs();
                        }
                    }
                    let _ = ctx;
                }
            });
    }

    fn update_object(&mut self, id: u64, f: impl FnOnce(&mut PubObject)) {
        if let Some(page) = self.pub_doc.current_page_mut()
            && let Some(obj) = page.objects.iter_mut().find(|o| o.id == id)
        {
            f(obj);
            self.pub_doc.dirty = true;
        }
    }

    fn update_textbox(&mut self, id: u64, f: impl FnOnce(&mut TextBoxData)) {
        self.push_undo();
        self.update_object(id, |obj| {
            if let PubObjectKind::TextBox(tb) = &mut obj.kind {
                f(tb);
            }
        });
        self.issues = run_design_checker(&self.pub_doc);
    }

    fn show_modals(&mut self, ctx: &egui::Context, _theme: &ThemeTokens) {
        let Some(modal) = self.modal else { return };
        let mut close_modal = false;
        match modal {
            ModalDialog::PageSetup => {
                egui::Window::new("Page Setup & Margins")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        let unit = self.prefs.unit;
                        let mut top = unit.from_pt(self.pub_doc.margins.top);
                        let mut bottom = unit.from_pt(self.pub_doc.margins.bottom);
                        let mut left = unit.from_pt(self.pub_doc.margins.left);
                        let mut right = unit.from_pt(self.pub_doc.margins.right);

                        ui.horizontal(|ui| {
                            if ui.button("Narrow").clicked() {
                                self.pub_doc.margins = Margins::narrow();
                            }
                            if ui.button("Moderate").clicked() {
                                self.pub_doc.margins = Margins::moderate();
                            }
                            if ui.button("Wide").clicked() {
                                self.pub_doc.margins = Margins::wide();
                            }
                            if ui.button("None").clicked() {
                                self.pub_doc.margins = Margins::none();
                            }
                        });
                        egui::Grid::new("page_setup_margins").show(ui, |ui| {
                            ui.label("Top:");
                            if ui
                                .add(egui::DragValue::new(&mut top).speed(0.05).range(0.0..=5.0))
                                .changed()
                            {
                                self.pub_doc.margins.top = unit.to_pt(top);
                            }
                            ui.label("Bottom:");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut bottom)
                                        .speed(0.05)
                                        .range(0.0..=5.0),
                                )
                                .changed()
                            {
                                self.pub_doc.margins.bottom = unit.to_pt(bottom);
                            }
                            ui.end_row();
                            ui.label("Left:");
                            if ui
                                .add(egui::DragValue::new(&mut left).speed(0.05).range(0.0..=5.0))
                                .changed()
                            {
                                self.pub_doc.margins.left = unit.to_pt(left);
                            }
                            ui.label("Right:");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut right)
                                        .speed(0.05)
                                        .range(0.0..=5.0),
                                )
                                .changed()
                            {
                                self.pub_doc.margins.right = unit.to_pt(right);
                            }
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        if ui.button("OK").clicked() {
                            close_modal = true;
                        }
                    });
            }
            ModalDialog::FindReplace => {
                egui::Window::new("Find & Replace")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .fixed_size(vec2(360.0, 150.0))
                    .show(ctx, |ui| {
                        egui::Grid::new("find_replace_grid").show(ui, |ui| {
                            ui.label("Find what:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.find_query)
                                    .desired_width(240.0),
                            );
                            ui.end_row();
                            ui.label("Replace with:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.replace_with)
                                    .desired_width(240.0),
                            );
                            ui.end_row();
                        });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Find Next").clicked() {
                                self.find_next();
                            }
                            if ui.button("Replace All").clicked() {
                                self.replace_all();
                            }
                            if ui.button("Close").clicked() {
                                close_modal = true;
                            }
                        });
                    });
            }
            ModalDialog::InsertPicture => {
                egui::Window::new("Insert Picture")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .fixed_size(vec2(440.0, 210.0))
                    .show(ctx, |ui| {
                        ui.strong("Import Image File (PNG or JPEG)");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.picture_path_input)
                                    .hint_text("C:\\path\\to\\photo.png")
                                    .desired_width(310.0),
                            );
                            if ui.button("Insert File").clicked() {
                                let p = PathBuf::from(self.picture_path_input.trim());
                                self.insert_picture_from_file(&p);
                                close_modal = true;
                            }
                        });
                        ui.separator();
                        ui.strong("Or Insert Vector Placeholder Artwork");
                        ui.horizontal_wrapped(|ui| {
                            for art in [
                                PlaceholderArt::ScenicMountain,
                                PlaceholderArt::GeometricAbstract,
                                PlaceholderArt::EditorialPortrait,
                                PlaceholderArt::ProductCard,
                            ] {
                                if ui.button(art.label()).clicked() {
                                    self.insert_picture(art);
                                    close_modal = true;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        if ui.button("Cancel").clicked() {
                            close_modal = true;
                        }
                    });
            }
            ModalDialog::MailMergeRecipients => {
                egui::Window::new("Mail Merge Recipient List")
                    .collapsible(false)
                    .resizable(true)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .default_size(vec2(640.0, 340.0))
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("+ Add Recipient").clicked() {
                                self.pub_doc.mail_merge.recipients.push(MailMergeRecipient {
                                    first_name: "Casey".to_owned(),
                                    last_name: "Park".to_owned(),
                                    organization: "Community Center".to_owned(),
                                    address: "210 Elm Street".to_owned(),
                                    city_state_zip: "Salem, OR 97301".to_owned(),
                                    email: "casey@example.org".to_owned(),
                                });
                            }
                            ui.checkbox(
                                &mut self.pub_doc.mail_merge.preview,
                                "Live Preview on Canvas",
                            );
                        });
                        ui.separator();
                        let mut remove_idx = None;
                        ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
                            egui::Grid::new("recipients_grid")
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.strong("First");
                                    ui.strong("Last");
                                    ui.strong("Organization");
                                    ui.strong("Address");
                                    ui.strong("City / State / ZIP");
                                    ui.strong("");
                                    ui.end_row();
                                    for (idx, rec) in
                                        self.pub_doc.mail_merge.recipients.iter_mut().enumerate()
                                    {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut rec.first_name)
                                                .desired_width(72.0),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut rec.last_name)
                                                .desired_width(72.0),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut rec.organization)
                                                .desired_width(120.0),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut rec.address)
                                                .desired_width(120.0),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut rec.city_state_zip)
                                                .desired_width(110.0),
                                        );
                                        if ui.small_button("Del").clicked() {
                                            remove_idx = Some(idx);
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                        if let Some(i) = remove_idx {
                            self.pub_doc.mail_merge.recipients.remove(i);
                        }
                        ui.add_space(8.0);
                        if ui.button("Done").clicked() {
                            close_modal = true;
                        }
                    });
            }
            ModalDialog::BusinessInfoEditor => {
                egui::Window::new("Edit Business Information")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .fixed_size(vec2(420.0, 290.0))
                    .show(ctx, |ui| {
                        let bi = &mut self.pub_doc.business_info;
                        egui::Grid::new("bi_editor_grid").show(ui, |ui| {
                            ui.label("Organization:");
                            ui.add(
                                egui::TextEdit::singleline(&mut bi.organization)
                                    .desired_width(270.0),
                            );
                            ui.end_row();
                            ui.label("Individual:");
                            ui.add(
                                egui::TextEdit::singleline(&mut bi.individual).desired_width(270.0),
                            );
                            ui.end_row();
                            ui.label("Job Title:");
                            ui.add(
                                egui::TextEdit::singleline(&mut bi.job_title).desired_width(270.0),
                            );
                            ui.end_row();
                            ui.label("Tagline:");
                            ui.add(
                                egui::TextEdit::singleline(&mut bi.tagline).desired_width(270.0),
                            );
                            ui.end_row();
                            ui.label("Address:");
                            ui.add(
                                egui::TextEdit::multiline(&mut bi.address)
                                    .desired_rows(2)
                                    .desired_width(270.0),
                            );
                            ui.end_row();
                            ui.label("Phone:");
                            ui.add(egui::TextEdit::singleline(&mut bi.phone).desired_width(270.0));
                            ui.end_row();
                            ui.label("Email:");
                            ui.add(egui::TextEdit::singleline(&mut bi.email).desired_width(270.0));
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Insert on Page").clicked() {
                                self.insert_business_info_card();
                                close_modal = true;
                            }
                            if ui.button("Save & Close").clicked() {
                                self.pub_doc.dirty = true;
                                close_modal = true;
                            }
                        });
                    });
            }
            ModalDialog::RenamePage => {
                egui::Window::new("Rename Page")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .fixed_size(vec2(300.0, 100.0))
                    .show(ctx, |ui| {
                        ui.label("Page name:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rename_page_buf)
                                .desired_width(260.0),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("OK").clicked() {
                                let name = self.rename_page_buf.trim().to_owned();
                                if !name.is_empty()
                                    && let Some(p) = self.pub_doc.current_page_mut()
                                {
                                    p.name = name;
                                    self.pub_doc.dirty = true;
                                }
                                close_modal = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close_modal = true;
                            }
                        });
                    });
            }
        }
        if close_modal {
            self.modal = None;
        }
    }
}

struct HostAdapter<'a> {
    app: &'a mut PublisherApp,
    theme: &'a ThemeTokens,
    pending_cmds: &'a mut Vec<CommandRef>,
}

impl<'a> PaneContent<AppPane> for HostAdapter<'a> {
    fn title(&self, pane: &AppPane) -> String {
        match pane {
            AppPane::PageNavigation => "Pages".to_owned(),
            AppPane::Inspector => match self.app.inspector_tab {
                InspectorTab::Properties => "Format & Properties".to_owned(),
                InspectorTab::BuildingBlocks => "Building Blocks".to_owned(),
                InspectorTab::DesignChecker => "Design Checker".to_owned(),
            },
        }
    }

    fn title_bar(&self, pane: &AppPane) -> bool {
        // Pages pane draws its own clean teal "Pages" heading matching picture-1, picture-2, picture-6
        !matches!(pane, AppPane::PageNavigation)
    }

    fn default_state(&self, pane: &AppPane) -> PaneState {
        match pane {
            AppPane::PageNavigation => PaneState::docked(Edge::Start, 142.0),
            AppPane::Inspector => PaneState::docked(Edge::End, 264.0),
        }
    }

    fn size_range(&self, pane: &AppPane) -> std::ops::RangeInclusive<f32> {
        match pane {
            AppPane::PageNavigation => 116.0..=260.0,
            AppPane::Inspector => 200.0..=380.0,
        }
    }

    fn body(&mut self, ui: &mut Ui, pane: &AppPane) {
        match pane {
            AppPane::PageNavigation => self.draw_page_navigation(ui),
            AppPane::Inspector => self.draw_inspector(ui),
        }
    }
}

impl<'a> HostAdapter<'a> {
    fn draw_page_navigation(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Pages")
                    .size(16.0)
                    .color(self.theme.accent),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button("+")
                    .on_hover_text("Insert Blank Page")
                    .clicked()
                {
                    self.pending_cmds.push(CommandRef::from(CMD_INSERT_PAGE));
                }
            });
        });
        ui.add_space(4.0);

        let page_count = self.app.pub_doc.pages.len();
        let mut click_page = None;
        ScrollArea::vertical().show(ui, |ui| {
            for idx in 0..page_count {
                let is_active = idx == self.app.pub_doc.active_page;
                let border_col = if is_active {
                    Color32::from_rgb(138, 192, 184)
                } else {
                    self.theme.hairline
                };
                let footer_bg = if is_active {
                    Color32::from_rgb(154, 200, 194)
                } else {
                    Color32::from_rgb(218, 218, 218)
                };

                let card = Frame::new()
                    .fill(footer_bg)
                    .stroke(Stroke::new(1.5, border_col))
                    .inner_margin(Margin::same(2))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            let thumb_w = (ui.available_width() - 4.0).clamp(72.0, 118.0);
                            let (thumb_rect, thumb_resp) = ui
                                .allocate_exact_size(vec2(thumb_w, thumb_w * 1.24), Sense::click());
                            paint_page_thumbnail(
                                ui,
                                ui.painter(),
                                thumb_rect,
                                &self.app.pub_doc,
                                idx,
                            );
                            ui.label(
                                egui::RichText::new(format!("{}", idx + 1))
                                    .size(11.0)
                                    .color(self.theme.text),
                            );
                            thumb_resp
                        })
                        .inner
                    })
                    .inner;
                if card.clicked() {
                    click_page = Some(idx);
                }
                ui.add_space(8.0);
            }
        });

        if let Some(idx) = click_page {
            self.app.pub_doc.active_page = idx;
            self.app.canvas.selected_ids.clear();
            self.app.canvas.inline_edit_id = None;
        }
    }

    fn draw_inspector(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (tab, label) in [
                (InspectorTab::Properties, "Format"),
                (InspectorTab::BuildingBlocks, "Blocks"),
                (InspectorTab::DesignChecker, "Check"),
            ] {
                if ui
                    .selectable_label(self.app.inspector_tab == tab, label)
                    .clicked()
                {
                    self.app.inspector_tab = tab;
                }
            }
        });
        ui.separator();

        match self.app.inspector_tab {
            InspectorTab::Properties => self.draw_properties_tab(ui),
            InspectorTab::BuildingBlocks => self.draw_blocks_tab(ui),
            InspectorTab::DesignChecker => self.draw_checker_tab(ui),
        }
    }

    fn draw_properties_tab(&mut self, ui: &mut Ui) {
        let Some(sel_id) = self.app.canvas.selected_ids.first().copied() else {
            ui.strong("Page Properties");
            if let Some(page) = self.app.pub_doc.current_page_mut() {
                ui.label("Page Name:");
                ui.text_edit_singleline(&mut page.name);
            }
            ui.add_space(8.0);
            ui.strong("Master Header & Footer");
            if let Some(master) = self.app.pub_doc.current_master_mut() {
                ui.label("Header:");
                ui.text_edit_singleline(&mut master.header_text);
                ui.label("Footer:");
                ui.text_edit_singleline(&mut master.footer_text);
                ui.checkbox(&mut master.show_page_number, "Show Page Number");
            }
            ui.add_space(8.0);
            ui.strong("Page Background");
            let pal = self.app.pub_doc.color_scheme.palette();
            ui.horizontal(|ui| {
                if ui.button("White").clicked()
                    && let Some(p) = self.app.pub_doc.current_page_mut()
                {
                    p.background = PageBackground::Solid([255, 255, 255, 255]);
                }
                if ui.button("Ivory").clicked()
                    && let Some(p) = self.app.pub_doc.current_page_mut()
                {
                    p.background = PageBackground::Solid([253, 250, 242, 255]);
                }
                if ui.button("Gradient").clicked()
                    && let Some(p) = self.app.pub_doc.current_page_mut()
                {
                    p.background = PageBackground::TopGradient(pal.accent2, [255, 255, 255, 255]);
                }
            });
            return;
        };

        let unit = self.app.prefs.unit;
        let pal = self.app.pub_doc.color_scheme.palette();
        ScrollArea::vertical().show(ui, |ui| {
            let Some(page) = self.app.pub_doc.current_page_mut() else {
                return;
            };
            let Some(obj) = page.objects.iter_mut().find(|o| o.id == sel_id) else {
                return;
            };

            ui.strong(obj.kind.type_name());
            ui.label("Name:");
            ui.text_edit_singleline(&mut obj.name);
            ui.separator();

            let mut x = unit.from_pt(obj.rect_pt[0]);
            let mut y = unit.from_pt(obj.rect_pt[1]);
            let mut w = unit.from_pt(obj.rect_pt[2]);
            let mut h = unit.from_pt(obj.rect_pt[3]);
            egui::Grid::new("insp_geom").show(ui, |ui| {
                ui.label("X:");
                if ui.add(egui::DragValue::new(&mut x).speed(0.05)).changed() {
                    obj.rect_pt[0] = unit.to_pt(x);
                }
                ui.label("Y:");
                if ui.add(egui::DragValue::new(&mut y).speed(0.05)).changed() {
                    obj.rect_pt[1] = unit.to_pt(y);
                }
                ui.end_row();
                ui.label("W:");
                if ui
                    .add(egui::DragValue::new(&mut w).speed(0.05).range(0.1..=40.0))
                    .changed()
                {
                    obj.rect_pt[2] = unit.to_pt(w).max(12.0);
                }
                ui.label("H:");
                if ui
                    .add(egui::DragValue::new(&mut h).speed(0.05).range(0.1..=40.0))
                    .changed()
                {
                    obj.rect_pt[3] = unit.to_pt(h).max(8.0);
                }
                ui.end_row();
            });
            ui.add(egui::Slider::new(&mut obj.opacity, 0.1..=1.0).text("Opacity"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut obj.shadow, "Shadow");
                ui.checkbox(&mut obj.locked, "Locked");
            });
            ui.separator();

            let mut trigger_link_for = None;
            let mut trigger_unlink_for = None;
            let mut open_pic_modal = false;

            match &mut obj.kind {
                PubObjectKind::TextBox(tb) => {
                    ui.strong("Typography");
                    ui.add(egui::Slider::new(&mut tb.font_size, 7.0..=64.0).text("Size pt"));
                    ui.add(egui::Slider::new(&mut tb.line_spacing, 1.0..=2.2).text("Line spacing"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut tb.bulleted, "Bullets");
                        ui.checkbox(&mut tb.hyphenate, "Hyphenate");
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Link Next...").clicked() {
                            trigger_link_for = Some(sel_id);
                        }
                        if tb.linked_next.is_some() && ui.button("Break Link").clicked() {
                            trigger_unlink_for = Some(sel_id);
                        }
                    });
                    ui.label("Content:");
                    ui.add(egui::TextEdit::multiline(&mut tb.text).desired_rows(5));
                }
                PubObjectKind::Shape(s) => {
                    ui.strong("Shape Style");
                    ui.add(egui::Slider::new(&mut s.stroke_width, 0.0..=8.0).text("Outline pt"));
                    ui.horizontal(|ui| {
                        for (lbl, col) in [
                            ("Primary", pal.primary),
                            ("Soft", pal.accent2),
                            ("Accent", pal.accent1),
                            ("Clear", [0, 0, 0, 0]),
                        ] {
                            if ui.button(lbl).clicked() {
                                s.fill = col;
                            }
                        }
                    });
                }
                PubObjectKind::Picture(pic) => {
                    ui.strong("Picture Frame");
                    if ui.button("Import New Image File...").clicked() {
                        open_pic_modal = true;
                    }
                    ui.label("Caption:");
                    ui.text_edit_singleline(&mut pic.caption);
                    ui.checkbox(&mut pic.show_caption, "Show Caption");
                }
                PubObjectKind::Table(tbl) => {
                    ui.strong("Table Options");
                    ui.checkbox(&mut tbl.header_row, "Header Row");
                    ui.add(egui::Slider::new(&mut tbl.font_size, 7.0..=20.0).text("Font pt"));
                    ui.horizontal(|ui| {
                        if ui.small_button("+ Row").clicked() {
                            tbl.add_row();
                        }
                        if ui.small_button("- Row").clicked() {
                            tbl.remove_row();
                        }
                        if ui.small_button("+ Col").clicked() {
                            tbl.add_col();
                        }
                        if ui.small_button("- Col").clicked() {
                            tbl.remove_col();
                        }
                    });
                }
                PubObjectKind::WordArt(wa) => {
                    ui.strong("WordArt");
                    ui.text_edit_singleline(&mut wa.text);
                    ui.add(egui::Slider::new(&mut wa.font_size, 14.0..=54.0).text("Size pt"));
                }
                PubObjectKind::BuildingBlock(bb) => {
                    ui.strong("Building Block");
                    ui.label("Title:");
                    ui.text_edit_singleline(&mut bb.title);
                    ui.label("Body:");
                    ui.add(egui::TextEdit::multiline(&mut bb.body).desired_rows(4));
                }
            }

            if let Some(id) = trigger_link_for {
                self.app.canvas.active_tool = ActiveTool::LinkTextBox(id);
                self.app.status_toast =
                    Some("Click another text box on the page to link.".to_owned());
            }
            if let Some(id) = trigger_unlink_for {
                self.app.break_text_box_link(id);
            }
            if open_pic_modal {
                self.app.modal = Some(ModalDialog::InsertPicture);
            }
        });
    }

    fn draw_blocks_tab(&mut self, ui: &mut Ui) {
        ui.strong("Page Parts & Building Blocks");
        for bk in [
            BuildingBlockKind::HeaderBanner,
            BuildingBlockKind::PullQuote,
            BuildingBlockKind::Sidebar,
            BuildingBlockKind::CouponBox,
            BuildingBlockKind::MonthlyCalendar {
                year: 2026,
                month: 12,
            },
            BuildingBlockKind::BadgeRibbon,
        ] {
            if ui.button(format!("+ {}", bk.label())).clicked() {
                self.app.insert_building_block(bk);
            }
        }
        ui.separator();
        ui.strong("Shapes");
        for sk in ShapeKind::ALL {
            if ui.button(format!("+ {}", sk.label())).clicked() {
                self.app.insert_shape(sk);
            }
        }
    }

    fn draw_checker_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong(format!("Preflight ({} notes)", self.app.issues.len()));
            if ui.button("Re-scan").clicked() {
                self.app.issues = run_design_checker(&self.app.pub_doc);
            }
        });
        ui.separator();
        let issues = self.app.issues.clone();
        if issues.is_empty() {
            ui.label("No layout issues found.");
            return;
        }
        ScrollArea::vertical().show(ui, |ui| {
            for issue in issues {
                let badge = match issue.severity {
                    IssueSeverity::Warning => "WARN",
                    IssueSeverity::Info => "INFO",
                };
                let badge_col = match issue.severity {
                    IssueSeverity::Warning => Color32::from_rgb(196, 84, 24),
                    IssueSeverity::Info => self.theme.accent,
                };
                let resp = Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0, self.theme.hairline))
                    .corner_radius(3.0)
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(badge).color(badge_col).strong().small());
                            ui.label(
                                egui::RichText::new(format!("Page {}", issue.page_index + 1))
                                    .small(),
                            );
                        });
                        ui.strong(&issue.title);
                        ui.small(&issue.detail);
                    })
                    .response;
                if resp.interact(Sense::click()).clicked() {
                    self.app.pub_doc.active_page = issue.page_index;
                    self.app.canvas.selected_ids = issue.object_id.into_iter().collect();
                }
                ui.add_space(4.0);
            }
        });
    }
}

fn flat_ribbon_group(
    ui: &mut Ui,
    theme: &ThemeTokens,
    title: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    let group_resp = ui.vertical(|ui| {
        ui.set_min_height(62.0);
        add_contents(ui);
        ui.add_space(14.0);
    });
    let r = group_resp.response.rect;
    ui.painter().text(
        pos2(r.center().x, r.bottom() - 6.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(10.0),
        theme.muted_text,
    );
    // Subtle Office vertical hairline divider between ribbon groups
    let (sep_rect, _) = ui.allocate_exact_size(vec2(8.0, 76.0), Sense::hover());
    ui.painter().line_segment(
        [
            pos2(sep_rect.center().x, sep_rect.top() + 2.0),
            pos2(sep_rect.center().x, sep_rect.bottom() - 2.0),
        ],
        Stroke::new(1.0, theme.hairline),
    );
}

fn tall_ribbon_btn(
    ui: &mut Ui,
    label: &str,
    icon_name: &str,
    selected: bool,
    theme: &ThemeTokens,
    on_click: impl FnOnce(),
) {
    let (rect, resp) = ui.allocate_exact_size(vec2(52.0, 58.0), Sense::click());
    let bg = if selected {
        theme.accent_soft
    } else if resp.hovered() {
        Color32::from_rgb(224, 232, 231)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 2.0, bg);
    }
    if selected {
        ui.painter().rect_stroke(
            rect,
            2.0,
            Stroke::new(1.0, theme.accent),
            StrokeKind::Inside,
        );
    }
    let icon_rect =
        Rect::from_center_size(pos2(rect.center().x, rect.top() + 18.0), vec2(22.0, 22.0));
    let tint = if selected { theme.accent } else { theme.text };
    egui::Image::new(icon_source(icon_name))
        .tint(tint)
        .paint_at(ui, icon_rect);
    ui.painter().text(
        pos2(rect.center().x, rect.top() + 34.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(10.0),
        theme.text,
    );
    if resp.clicked() {
        on_click();
    }
}

fn compact_ribbon_row_btn(ui: &mut Ui, label: &str, icon_name: &str, theme: &ThemeTokens) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(92.0, 18.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 2.0, Color32::from_rgb(224, 232, 231));
    }
    let icon_r = Rect::from_min_size(pos2(rect.left() + 3.0, rect.top() + 2.0), vec2(14.0, 14.0));
    egui::Image::new(icon_source(icon_name))
        .tint(theme.text)
        .paint_at(ui, icon_r);
    ui.painter().text(
        pos2(rect.left() + 21.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.5),
        theme.text,
    );
    resp.clicked()
}

fn ribbon_icon_btn(
    ui: &mut Ui,
    label: &str,
    icon_name: &str,
    selected: bool,
    style: &craft_ui::buttons::IconButtonStyle,
    on_click: impl FnOnce(),
) {
    let resp = IconButton::new(label, vec2(24.0, 22.0), style)
        .selected(selected)
        .show(ui, |ui, r, tint| {
            egui::Image::new(icon_source(icon_name))
                .tint(tint)
                .paint_at(ui, r.shrink(3.5));
        })
        .on_hover_text(label);
    if resp.clicked() {
        on_click();
    }
}

fn backstage_action_card(
    ui: &mut Ui,
    theme: &ThemeTokens,
    btn_label: &str,
    title: &str,
    desc: &str,
    on_click: impl FnOnce(),
) {
    ui.horizontal_top(|ui| {
        let btn = egui::Button::new(egui::RichText::new(btn_label).size(11.5))
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0, theme.hairline))
            .min_size(vec2(92.0, 74.0));
        if ui.add(btn).clicked() {
            on_click();
        }
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(title).size(15.0).color(theme.text));
            ui.label(egui::RichText::new(desc).size(11.5).color(theme.muted_text));
        });
    });
}
