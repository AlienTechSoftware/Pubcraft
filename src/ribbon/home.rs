//! Home: clipboard, text formatting, styles, the objects used most, arranging and finding. The
//! pieces other tabs share are here too.

use egui::{RichText, Ui, vec2};
use pubcraft_core::layout::{CharStyle, ParaStyle};
use pubcraft_core::model::*;
use pubcraft_core::ops::{self, AlignOp, AlignTo, CaseOp, TableFormat, built_in_styles};

use crate::app::App;
use crate::canvas::{Pen, Tool};
use crate::commands as cmd;
use crate::lang::{tr, trf};
use crate::widgets::{self as w, State};

pub const SIZES: [f32; 19] = [6.0, 7.0, 8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0, 48.0, 72.0, 96.0, 144.0];

impl App {
    pub fn home_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        w::group(ui, &t, "Clipboard", None, |ui| {
            let b = w::big(ui, &t, "Paste", "paste", State::default(), true);
            w::menu(&b, false, |ui| {
                self.menu_cmd(ui, cmd::PASTE);
                self.menu_cmd(ui, cmd::PASTE_PLAIN);
            });
            ui.vertical(|ui| {
                self.small_cmd(ui, "Cut", "cut", cmd::CUT);
                self.small_cmd(ui, "Copy", "copy", cmd::COPY);
                let on = matches!(self.tool, Tool::Painter { .. });
                let st = State { on, off: !self.state_of(cmd::COPY_FORMAT).0 && !on };
                let b = w::small(ui, &t, "Format Painter", "brush", st, false);
                let b = b.on_hover_text(tr("Copy formatting to what is clicked next. Double-click to keep painting."));
                if b.double_clicked() {
                    self.tool = Tool::Painter { keep: true };
                } else if b.clicked() {
                    if on {
                        self.tool = Tool::Select;
                    } else {
                        self.pick_up_format();
                        self.tool = Tool::Painter { keep: false };
                    }
                }
            });
        });
        let style = self.s.text_style();
        let has = style.is_some();
        let (c, p) = style.unwrap_or_default();
        if w::group(ui, &t, "Font", Some("Font..."), |ui| {
            ui.add_enabled_ui(has, |ui| ui.vertical(|ui| self.font_controls(ui, &c)));
        }) {
            self.run(cmd::FONT);
        }
        if w::group(ui, &t, "Paragraph", Some("Paragraph..."), |ui| {
            ui.add_enabled_ui(has, |ui| ui.vertical(|ui| self.paragraph_controls(ui, &p)));
        }) {
            self.run(cmd::PARAGRAPH);
        }
        w::group(ui, &t, "Styles", None, |ui| {
            let b = w::big(ui, &t, "Styles", "styles", State::enabled(has), true);
            w::menu(&b, true, |ui| self.styles_menu(ui));
        });
        w::group(ui, &t, "Objects", None, |ui| {
            let on = self.tool == Tool::TextBox;
            if w::big(ui, &t, "Draw\nText Box", "textbox", State::on(on), false).clicked() {
                self.tool = if on { Tool::Select } else { Tool::TextBox };
            }
            ui.vertical(|ui| {
                self.small_cmd(ui, "Pictures", "picture", cmd::PICTURE);
                let b = w::small(ui, &t, "Table", "table", State::default(), true);
                w::menu(&b, true, |ui| self.table_menu(ui));
                let b = w::small(ui, &t, "Shapes", "shapes", State::on(matches!(self.tool, Tool::Shape(_) | Tool::Pen(_))), true);
                if let Some(Some(name)) = w::menu(&b, true, |ui| self.shape_gallery(ui, true)) {
                    self.shape_tool(name);
                }
            });
        });
        self.arrange_group(ui);
        w::group(ui, &t, "Editing", None, |ui| {
            ui.vertical(|ui| {
                self.small_cmd(ui, "Find", "find", cmd::FIND);
                self.small_cmd(ui, "Replace", "replace", cmd::REPLACE);
                let b = w::small(ui, &t, "Select", "select", State::default(), true);
                w::menu(&b, false, |ui| {
                    self.menu_cmd(ui, cmd::SELECT_ALL);
                    if w::item(ui, "Same Kind") {
                        let kinds: Vec<_> = self.s.selected_objects().map(|o| o.kind.type_name()).collect();
                        let ids = self.s.doc.objects().iter().filter(|o| kinds.contains(&o.kind.type_name())).map(|o| o.id).collect();
                        self.s.select(ids);
                    }
                    self.menu_cmd(ui, cmd::GRAPHICS);
                });
            });
        });
    }

    pub fn font_controls(&mut self, ui: &mut Ui, c: &CharStyle) {
        let t = self.theme;
        let style = t.icon_button_style();
        ui.horizontal(|ui| {
            if let Some(f) = self.font_picker(ui, "ribbon font", &c.font, 138.0) {
                self.use_font(&f);
            }
            let mut size = c.size;
            let drag = ui.add(egui::DragValue::new(&mut size).range(0.5..=2000.0).speed(0.25).max_decimals(1)).on_hover_text(tr("Font size"));
            if drag.changed() {
                self.s.format("Font Size", &CharPatch { size: Some(size), ..Default::default() });
            }
            let b = w::drop_arrow(ui, &t, "Font sizes");
            w::menu(&b, false, |ui| {
                for s in SIZES {
                    if w::check(ui, &format!("{s}"), (s - c.size).abs() < 0.01) {
                        self.s.format("Font Size", &CharPatch { size: Some(s), ..Default::default() });
                    }
                }
            });
            self.tool_cmd(ui, "grow", cmd::LARGER, false);
            self.tool_cmd(ui, "shrink", cmd::SMALLER, false);
            self.tool_cmd(ui, "clear", cmd::CLEAR_FORMAT, false);
        });
        ui.horizontal(|ui| {
            self.tool_cmd(ui, "bold", cmd::BOLD, c.bold);
            self.tool_cmd(ui, "italic", cmd::ITALIC, c.italic);
            self.tool_cmd(ui, "underline", cmd::UNDERLINE, c.underline);
            let b = w::drop_arrow(ui, &t, "Underline styles");
            w::menu(&b, false, |ui| {
                for s in UnderlineStyle::ALL {
                    if w::check(ui, s.label(), c.underline && c.underline_style == s) {
                        self.s.format("Underline", &CharPatch { underline: Some(true), underline_style: Some(s), ..Default::default() });
                    }
                }
                if w::item(ui, "No Underline") {
                    self.s.format("Underline", &CharPatch { underline: Some(false), ..Default::default() });
                }
            });
            if w::tool(ui, &style, "Strikethrough", "strike", State::on(c.strike)).clicked() {
                self.s.format("Strikethrough", &CharPatch { strike: Some(!c.strike), ..Default::default() });
            }
            for (id, text, on) in [(cmd::SUBSCRIPT, "x\u{2082}", Baseline::Subscript), (cmd::SUPERSCRIPT, "x\u{b2}", Baseline::Superscript)] {
                if w::letter(ui, &t, &self.tip(id), RichText::new(text).size(12.0), State::on(c.baseline == on)).clicked() {
                    self.run(id);
                }
            }
            let b = w::letter(ui, &t, "Change case", RichText::new(tr("Aa")).size(12.0), State::default());
            w::menu(&b, false, |ui| {
                for (op, name) in CaseOp::ALL {
                    if w::item(ui, name) {
                        self.s.change_case(op);
                    }
                }
                ui.separator();
                for (caps, name) in [(Caps::SmallCaps, "Small Caps"), (Caps::AllCaps, "All Caps")] {
                    if w::check(ui, name, c.caps == caps) {
                        let to = if c.caps == caps { Caps::None } else { caps };
                        self.s.format(name, &CharPatch { caps: Some(to), ..Default::default() });
                    }
                }
            });
            let b = w::letter(ui, &t, "Character spacing", RichText::new(tr("AV")).size(9.5), State::default());
            w::menu(&b, false, |ui| {
                for (v, name) in [(-0.06, "Very Tight"), (-0.03, "Tight"), (0.0, "Normal"), (0.05, "Loose"), (0.12, "Very Loose")] {
                    if w::check(ui, name, (c.tracking - v * c.size).abs() < 0.01) {
                        self.s.format("Character Spacing", &CharPatch { tracking: Some(v * c.size), ..Default::default() });
                    }
                }
                ui.separator();
                self.menu_cmd(ui, cmd::FONT);
            });
            let pal = self.s.doc.palette();
            if let Some(h) = w::color_menu(ui, &t, &pal, ("Text highlight", "highlight"), c.highlight, Some("No Highlight")) {
                self.s.format("Highlight", &CharPatch { highlight: Some(h), ..Default::default() });
            }
            if let Some(h) = w::color_menu(ui, &t, &pal, ("Font colour", "font_color"), Some(c.color), None) {
                self.s.format("Font Color", &CharPatch { color: Some(h), ..Default::default() });
            }
        });
    }

    /// A button with the font's name that opens the list, each name drawn in its own font.
    pub fn font_picker(&mut self, ui: &mut Ui, id: &str, now: &str, width: f32) -> Option<String> {
        let t = self.theme;
        let b = egui::Button::new(RichText::new(now).size(12.0)).truncate().min_size(vec2(width, 20.0));
        let b = ui.add_sized(vec2(width, 20.0), b.right_text("  ")).on_hover_text(tr("Font"));
        let tint = if ui.is_enabled() { t.text } else { t.text.gamma_multiply(0.35) };
        w::arrow(ui, b.rect.right_center() - vec2(9.0, 0.0), tint);
        let key = ui.scope_id().with(id);
        w::menu(&b, true, |ui| {
            let mut out = None;
            let mut find = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
            let field = ui.add(egui::TextEdit::singleline(&mut find).hint_text(tr("Search fonts")).desired_width(230.0));
            if !field.has_focus() && ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            let all = pubcraft_fonts::FontDb::global().families();
            let q = find.to_lowercase();
            let mut names: Vec<String> = Vec::new();
            if q.is_empty() {
                let (head, body) = self.s.doc.scheme_fonts();
                names.extend([head, body]);
                names.extend(self.prefs.recent_fonts.iter().cloned());
                names.dedup();
            }
            let near = names.len();
            names.extend(all.into_iter().filter(|f| f.to_lowercase().contains(&q)));
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                out = names.first().cloned();
            }
            egui::ScrollArea::vertical().max_height(340.0).show_rows(ui, 22.0, names.len(), |ui, rows| {
                ui.set_width(236.0);
                for i in rows {
                    let name = &names[i];
                    let ink = if t.dark { [235, 235, 235, 255] } else { [30, 30, 30, 255] };
                    let r = w::tile(ui, &t, vec2(232.0, 22.0), "", "", name == now, |ui, r| {
                        let key = format!("font {name} {}", t.dark);
                        self.pics.objects(ui, egui::Rect::from_min_size(r.min - vec2(0.0, 3.0), vec2(224.0, 20.0)), &key, 0, || {
                            let mut o = pubcraft_core::blocks::label([0.0, 0.0, 168.0, 15.0], name, 10.5, ink, TextAlign::Left, VAlign::Middle);
                            if let Some(b) = ops::text_of_mut(&mut o) {
                                b.font_family.clone_from(name);
                            }
                            vec![o]
                        });
                    });
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                    if r.clicked() {
                        out = Some(name.clone());
                    }
                    if i + 1 == near && near < names.len() {
                        let y = r.rect.bottom() + 1.0;
                        ui.painter().hline(r.rect.x_range(), y, egui::Stroke::new(1.0, t.hairline));
                    }
                }
            });
            if out.is_some() {
                find.clear();
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(key, find));
            out
        })
        .flatten()
    }

    fn para(&mut self, label: &str, p: ParaPatch) {
        self.s.format_paras(label, &p);
    }

    pub fn paragraph_controls(&mut self, ui: &mut Ui, p: &ParaStyle) {
        let t = self.theme;
        let style = t.icon_button_style();
        ui.horizontal(|ui| {
            let lists = matches!(p.list, ListKind::Bullet(_));
            if w::tool(ui, &style, "Bullets", "bullets", State::on(lists)).clicked() {
                let to = if lists { ListKind::None } else { ListKind::Bullet(BulletStyle::Disc) };
                self.para("Bullets", ParaPatch { list: Some(to), ..Default::default() });
            }
            let numbers = matches!(p.list, ListKind::Number(_));
            if w::tool(ui, &style, "Numbering", "numbers", State::on(numbers)).clicked() {
                let to = if numbers { ListKind::None } else { ListKind::Number(NumberStyle::Decimal) };
                self.para("Numbering", ParaPatch { list: Some(to), ..Default::default() });
            }
            let b = w::drop_arrow(ui, &t, "Bullet and number styles");
            w::menu(&b, true, |ui| {
                w::heading(ui, &t, "Bullets");
                ui.horizontal(|ui| {
                    for s in BulletStyle::ALL {
                        if w::letter(ui, &t, &format!("{s:?}"), RichText::new(s.glyph()).size(13.0), State::on(p.list == ListKind::Bullet(s)))
                            .clicked()
                        {
                            self.para("Bullets", ParaPatch { list: Some(ListKind::Bullet(s)), ..Default::default() });
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Any other sign"));
                    let mut own = if let ListKind::Bullet(BulletStyle::Own(c)) = p.list { c.to_string() } else { String::new() };
                    if ui.add(egui::TextEdit::singleline(&mut own).desired_width(28.0)).changed()
                        && let Some(c) = own.chars().rev().find(|c| !c.is_whitespace() && !c.is_control())
                    {
                        self.para("Bullets", ParaPatch { list: Some(ListKind::Bullet(BulletStyle::Own(c))), ..Default::default() });
                    }
                });
                w::heading(ui, &t, "Numbers");
                for s in NumberStyle::ALL {
                    if w::check(ui, &format!("{}  {}  {}", s.format(1), s.format(2), s.format(3)), p.list == ListKind::Number(s)) {
                        self.para("Numbering", ParaPatch { list: Some(ListKind::Number(s)), ..Default::default() });
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(tr("With"));
                    for e in NumberEnd::ALL {
                        if w::check(ui, &e.around("1"), p.number_end == Some(e)) {
                            self.para("Numbering", ParaPatch { number_end: Some(e), ..Default::default() });
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Start at"));
                    let mut n = p.number_from.unwrap_or(1);
                    if ui.add(egui::DragValue::new(&mut n).range(1..=9999)).changed() {
                        self.para("Numbering", ParaPatch { number_from: Some(n), ..Default::default() });
                    }
                });
                if w::item(ui, "No List") {
                    self.para("No List", ParaPatch { list: Some(ListKind::None), ..Default::default() });
                    ui.close();
                }
            });
            for (icon, tip, by) in [("indent_less", "Decrease indent", -18.0), ("indent_more", "Increase indent", 18.0)] {
                if w::tool(ui, &style, tip, icon, State::default()).clicked() {
                    let listed = p.list != ListKind::None;
                    let patch = if listed {
                        ParaPatch { level: Some(if by > 0.0 { (p.level + 1).min(8) } else { p.level.saturating_sub(1) }), ..Default::default() }
                    } else {
                        ParaPatch { indent_left: Some((p.indent_left + by).max(0.0)), ..Default::default() }
                    };
                    self.para("Indent", patch);
                }
            }
        });
        ui.horizontal(|ui| {
            for (icon, id, a) in [
                ("align_left", cmd::ALIGN_LEFT, TextAlign::Left),
                ("align_center", cmd::ALIGN_CENTER, TextAlign::Center),
                ("align_right", cmd::ALIGN_RIGHT, TextAlign::Right),
                ("align_justify", cmd::ALIGN_JUSTIFY, TextAlign::Justify),
            ] {
                self.tool_cmd(ui, icon, id, p.align == a);
            }
            let b = w::tool(ui, &style, "Line and paragraph spacing", "line_spacing", State::default());
            w::menu(&b, false, |ui| {
                for v in [1.0, 1.15, 1.2, 1.5, 2.0, 2.5, 3.0] {
                    if w::check(ui, &format!("{v}"), (p.line_spacing - v).abs() < 0.005) {
                        self.para("Line Spacing", ParaPatch { line_spacing: Some(v), ..Default::default() });
                    }
                }
                ui.separator();
                let (b, a) = (p.space_before > 0.0, p.space_after > 0.0);
                if w::item(ui, if b { "Remove Space Before" } else { "Add Space Before" }) {
                    self.para("Paragraph Spacing", ParaPatch { space_before: Some(if b { 0.0 } else { 9.0 }), ..Default::default() });
                }
                if w::item(ui, if a { "Remove Space After" } else { "Add Space After" }) {
                    self.para("Paragraph Spacing", ParaPatch { space_after: Some(if a { 0.0 } else { 9.0 }), ..Default::default() });
                }
                ui.separator();
                self.menu_cmd(ui, cmd::PARAGRAPH);
            });
        });
    }

    fn styles_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let own = self.s.doc.settings.styles.clone();
        let ready = built_in_styles(&self.s.doc);
        let mut gone = None;
        w::gallery(ui, 250.0, 380.0, |ui| {
            for (title, list, mine) in [("This publication", &own, true), ("Ready-made", &ready, false)] {
                if list.is_empty() {
                    continue;
                }
                w::heading(ui, &t, title);
                for (i, s) in list.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut text = RichText::new(tr(&s.name)).size(s.chars.size.unwrap_or(12.0).clamp(10.0, 20.0));
                        if s.chars.bold == Some(true) {
                            text = text.strong();
                        }
                        if s.chars.italic == Some(true) {
                            text = text.italics();
                        }
                        if ui.add(egui::Button::selectable(false, text)).clicked() {
                            self.s.apply_style(s);
                            ui.close();
                        }
                        if mine && ui.small_button("\u{d7}").on_hover_text(tr("Delete this style")).clicked() {
                            gone = Some(i);
                        }
                    });
                }
            }
            ui.separator();
            if w::item(ui, "New Style from Selection...") {
                self.dialogs.push(crate::dialogs::Dialog::NewStyle(String::new()));
                ui.close();
            }
        });
        if let Some(i) = gone {
            self.s.change("Delete Style", |m| {
                m.doc.settings.styles.remove(i);
            });
        }
    }

    /// The grid that makes a table of the size pointed at, and the ready designs.
    pub fn table_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let key = egui::Id::unique("table size");
        let (rows, cols) = ui.data(|d| d.get_temp::<(usize, usize)>(key)).unwrap_or((0, 0));
        ui.label(if rows > 0 { trf("{rows} \u{d7} {columns} table", &[("rows", &rows), ("columns", &cols)]) } else { tr("Insert table").to_owned() });
        let (r, resp) = ui.allocate_exact_size(vec2(10.0 * 17.0, 8.0 * 17.0), egui::Sense::click());
        let mut now = (0, 0);
        if let Some(p) = resp.hover_pos() {
            now = (((p.y - r.top()) / 17.0) as usize + 1, ((p.x - r.left()) / 17.0) as usize + 1);
        }
        for y in 0..8 {
            for x in 0..10 {
                let cell = egui::Rect::from_min_size(r.min + vec2(x as f32, y as f32) * 17.0, vec2(15.0, 15.0));
                let on = y < now.0 && x < now.1;
                ui.painter().rect(
                    cell,
                    0.0,
                    if on { t.accent_soft } else { t.panel_bg },
                    egui::Stroke::new(1.0, if on { t.accent } else { t.hairline }),
                    egui::StrokeKind::Inside,
                );
            }
        }
        ui.data_mut(|d| d.insert_temp(key, now));
        if resp.clicked() && now.0 > 0 {
            self.insert_table(now.0, now.1, TableFormat::Banded);
            ui.close();
        }
        self.menu_cmd(ui, cmd::TABLE);
    }

    pub fn insert_table(&mut self, rows: usize, cols: usize, look: TableFormat) {
        let [w, _] = self.s.doc.page_dims_pt();
        let wide = (cols as f32 * 72.0).min(w * 0.8);
        let mut o = self.s.doc.new_table(rows, cols, [0.0, 0.0, wide, rows as f32 * 22.0]);
        let p = self.s.doc.palette();
        if let PubObjectKind::Table(t) = &mut o.kind {
            look.apply(t, &p);
        }
        self.add("Table", vec![o]);
    }

    /// All shapes by kind; the one clicked.
    /// The shapes to pick from; with `pens`, the ones drawn by hand as well.
    pub fn shape_gallery(&mut self, ui: &mut Ui, pens: bool) -> Option<&'static str> {
        use pubcraft_core::gallery::{SHAPES, ShapeCategory};
        let t = self.theme;
        let mut out = None;
        w::gallery(ui, 300.0, 420.0, |ui| {
            ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
            for cat in ShapeCategory::ALL {
                w::heading(ui, &t, cat.label());
                ui.horizontal_wrapped(|ui| {
                    for s in SHAPES.iter().filter(|s| s.category == cat) {
                        let r = w::tile(ui, &t, vec2(27.0, 25.0), "", s.label, false, |ui, r| self.shape_picture(ui, r, s.name));
                        if r.clicked() {
                            out = Some(s.name);
                        }
                    }
                    for (_, name, label) in Pen::ALL.into_iter().filter(|_| pens && cat == ShapeCategory::Lines) {
                        if w::tile(ui, &t, vec2(27.0, 25.0), "", label, false, |ui, r| self.shape_picture(ui, r, name)).clicked() {
                            out = Some(name);
                        }
                    }
                });
            }
        });
        if out.is_some() {
            ui.close();
        }
        out
    }

    pub fn shape_picture(&mut self, ui: &Ui, r: egui::Rect, name: &str) {
        let dark = self.theme.dark;
        self.pics.objects(ui, r, &format!("shape {name} {dark}"), 0, || {
            let ink = if dark { [230, 230, 230, 255] } else { [60, 64, 70, 255] };
            let line = pubcraft_core::gallery::is_line_like(name);
            let pen = Pen::ALL.iter().find(|p| p.1 == name).map(|p| p.0.sample());
            let mut s = pubcraft_core::blocks::shape(name, if line { [0; 4] } else { [255, 255, 255, 60] }, ink, 1.0);
            if let Some((nodes, closed)) = pen {
                s.style.path = Some(pubcraft_core::outline::FreePath { nodes, closed });
            }
            if name == "straightConnector1" {
                s.style.arrow_end = ArrowHead::Open;
            }
            vec![pubcraft_core::gallery::object([0.0, 0.0, 17.0, if line { 12.0 } else { 14.0 }], name, PubObjectKind::Shape(s))]
        });
    }

    /// What can be done with the object at the caret.
    pub fn in_text_menu(&mut self, ui: &mut Ui) {
        let Some((_, o)) = self.s.object_in_text() else { return };
        for p in InlinePlace::ALL {
            if w::check(ui, p.label(), o.place == p) {
                self.s.change_object_in_text("Object in Text", |o| o.place = p);
                ui.close();
            }
        }
        self.menu_cmd(ui, cmd::MOVE_OUT_OF_TEXT);
    }

    pub fn arrange_group(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let picked = !self.s.selection.is_empty();
        w::group(ui, &t, "Arrange", None, |ui| {
            let b = w::big(ui, &t, "Wrap\nText", "wrap", State::enabled(picked), true);
            w::menu(&b, true, |ui| {
                let now = self.s.selected_objects().next().map(|o| (o.props.wrap, o.props.wrap_gap));
                for m in WrapMode::ALL {
                    if w::check(ui, m.label(), now.is_some_and(|n| n.0 == m)) {
                        self.s.update("Wrap Text", |o| o.props.wrap = m);
                        ui.close();
                    }
                }
                self.menu_cmd(ui, cmd::EDIT_WRAP);
                self.menu_cmd(ui, cmd::MOVE_INTO_TEXT);
                let side = self.s.selected_objects().next().map(|o| o.props.wrap_side);
                if let Some(side) = side {
                    ui.menu_button(tr("Text on"), |ui| {
                        for s in WrapSide::ALL {
                            if w::check(ui, s.label(), side == s) {
                                self.s.update("Wrap Text", |o| o.props.wrap_side = s);
                            }
                        }
                    });
                }
                if let Some((_, mut gap)) = now {
                    ui.horizontal(|ui| {
                        ui.label(tr("Distance"));
                        if self.length(ui, &mut gap, 0.0..=144.0) {
                            self.s.update("Wrap Text", |o| (o.props.wrap_gap, o.props.wrap_gaps) = (gap, None));
                        }
                    });
                }
            });
            ui.vertical(|ui| {
                let b = w::small(ui, &t, "Bring Forward", "bring_front", State::enabled(picked), true);
                w::menu(&b, false, |ui| {
                    self.menu_cmd(ui, cmd::BRING_FORWARD);
                    self.menu_cmd(ui, cmd::BRING_FRONT);
                });
                let b = w::small(ui, &t, "Send Backward", "send_back", State::enabled(picked), true);
                w::menu(&b, false, |ui| {
                    self.menu_cmd(ui, cmd::SEND_BACKWARD);
                    self.menu_cmd(ui, cmd::SEND_BACK);
                });
                let b = w::small(ui, &t, "Align", "align", State::enabled(picked), true);
                w::menu(&b, true, |ui| self.align_menu(ui));
            });
            ui.vertical(|ui| {
                self.small_cmd(ui, "Group", "group", cmd::GROUP);
                self.small_cmd(ui, "Ungroup", "ungroup", cmd::UNGROUP);
                let b = w::small(ui, &t, "Rotate", "rotate", State::enabled(picked), true);
                w::menu(&b, true, |ui| {
                    for id in [cmd::ROTATE_RIGHT, cmd::ROTATE_LEFT, cmd::FLIP_H, cmd::FLIP_V] {
                        self.menu_cmd(ui, id);
                    }
                    if let Some(mut a) = self.s.selected().map(|o| o.rotation_deg) {
                        ui.horizontal(|ui| {
                            ui.label(tr("Angle"));
                            if w::number(ui, &mut a, -360.0..=360.0, 1.0, "\u{b0}", 1) {
                                self.s.update("Rotate", |o| o.rotation_deg = a.rem_euclid(360.0));
                            }
                        });
                    }
                });
            });
        });
    }

    fn align_menu(&mut self, ui: &mut Ui) {
        for (op, name) in [
            (AlignOp::Left, "Align Left"),
            (AlignOp::CenterH, "Align Center"),
            (AlignOp::Right, "Align Right"),
            (AlignOp::Top, "Align Top"),
            (AlignOp::CenterV, "Align Middle"),
            (AlignOp::Bottom, "Align Bottom"),
            (AlignOp::DistributeH, "Distribute Horizontally"),
            (AlignOp::DistributeV, "Distribute Vertically"),
        ] {
            if w::item(ui, name) {
                // One object has only the page to line up with.
                let to = if self.s.selection.len() < 2 && self.align_to == AlignTo::Selection { AlignTo::Margins } else { self.align_to };
                self.s.align(op, to);
                ui.close();
            }
        }
        ui.separator();
        for (to, name) in [
            (AlignTo::Selection, "Relative to Selected Objects"),
            (AlignTo::Margins, "Relative to Margin Guides"),
            (AlignTo::Page, "Relative to Page"),
        ] {
            if w::check(ui, name, self.align_to == to) {
                self.align_to = to;
            }
        }
    }

    /// A length in the user's unit.
    pub fn length(&self, ui: &mut Ui, pt: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
        let u = self.prefs.unit;
        let mut v = u.from_pt(*pt);
        let speed = if u == MeasureUnit::Points { 0.5 } else { 0.01 };
        let changed = w::number(
            ui,
            &mut v,
            u.from_pt(*range.start())..=u.from_pt(*range.end()),
            speed,
            &format!(" {}", u.label()),
            if u == MeasureUnit::Points { 1 } else { 2 },
        );
        if changed {
            *pt = u.to_pt(v);
        }
        changed
    }

    pub fn size_group(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some([_, _, ow, oh]) = self.s.selected().map(|o| o.rect_pt) else { return };
        let turned = w::group(ui, &t, "Size", Some("Size and position..."), |ui| {
            ui.vertical(|ui| {
                for (label, axis, now) in [("Height", 3, oh), ("Width", 2, ow)] {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(38.0, 18.0), egui::Label::new(RichText::new(tr(label)).size(11.0)));
                        let mut v = now;
                        if self.length(ui, &mut v, 0.0..=7200.0) {
                            let ids = self.s.selection.clone();
                            self.s.update("Size", |o| {
                                // Pictures keep their proportions.
                                if matches!(o.kind, PubObjectKind::Picture(_)) && o.rect_pt[axis] > 0.0 {
                                    let k = v / o.rect_pt[axis];
                                    o.rect_pt[5 - axis] *= k;
                                }
                                o.rect_pt[axis] = v;
                            });
                            ids.iter().for_each(|i| self.s.doc.settle(*i));
                        }
                    });
                }
            });
        });
        if turned {
            self.run(cmd::OBJECT);
        }
    }
}
