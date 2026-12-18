//! Font, paragraph, object and style dialogs.

use egui::{Ui, vec2};
use pubcraft_core::model::*;
use pubcraft_core::ops::{text_of_mut, whole_para, whole_patch};

use super::{Act, Dialog, answer, field, form, lines, row};
use crate::app::App;
use crate::lang::tr;
use crate::widgets as w;

/// What is different in `now`, so fields left alone do not flatten mixed formatting.
pub fn char_changes(was: &CharPatch, now: &CharPatch) -> CharPatch {
    fn pick<T: PartialEq + Clone>(a: &Option<T>, b: &Option<T>) -> Option<T> {
        if a == b { None } else { b.clone() }
    }
    CharPatch {
        font: pick(&was.font, &now.font),
        size: pick(&was.size, &now.size),
        bold: pick(&was.bold, &now.bold),
        italic: pick(&was.italic, &now.italic),
        underline: pick(&was.underline, &now.underline),
        strike: pick(&was.strike, &now.strike),
        color: pick(&was.color, &now.color),
        highlight: pick(&was.highlight, &now.highlight),
        baseline: pick(&was.baseline, &now.baseline),
        caps: pick(&was.caps, &now.caps),
        tracking: pick(&was.tracking, &now.tracking),
        scale: pick(&was.scale, &now.scale),
        effect: pick(&was.effect, &now.effect),
        look: pick(&was.look, &now.look),
        underline_style: pick(&was.underline_style, &now.underline_style),
        ligatures: pick(&was.ligatures, &now.ligatures),
        figures: pick(&was.figures, &now.figures),
        style_set: pick(&was.style_set, &now.style_set),
        swash: pick(&was.swash, &now.swash),
        alternates: pick(&was.alternates, &now.alternates),
        kerning: pick(&was.kerning, &now.kerning),
        lang: pick(&was.lang, &now.lang),
        link: None,
        object: None,
    }
}

pub fn para_changes(was: &ParaPatch, now: &ParaPatch) -> ParaPatch {
    fn pick<T: PartialEq + Clone>(a: &Option<T>, b: &Option<T>) -> Option<T> {
        if a == b { None } else { b.clone() }
    }
    ParaPatch {
        align: pick(&was.align, &now.align),
        line_spacing: pick(&was.line_spacing, &now.line_spacing),
        space_before: pick(&was.space_before, &now.space_before),
        space_after: pick(&was.space_after, &now.space_after),
        indent_left: pick(&was.indent_left, &now.indent_left),
        indent_right: pick(&was.indent_right, &now.indent_right),
        first_line: pick(&was.first_line, &now.first_line),
        list: pick(&was.list, &now.list),
        level: pick(&was.level, &now.level),
        number_from: pick(&was.number_from, &now.number_from),
        tabs: pick(&was.tabs, &now.tabs),
        on_baselines: pick(&was.on_baselines, &now.on_baselines),
        number_end: pick(&was.number_end, &now.number_end),
        list_indent: pick(&was.list_indent, &now.list_indent),
        bullet_scale: pick(&was.bullet_scale, &now.bullet_scale),
        keep_next: pick(&was.keep_next, &now.keep_next),
        keep_lines: pick(&was.keep_lines, &now.keep_lines),
        widows: pick(&was.widows, &now.widows),
        next_box: pick(&was.next_box, &now.next_box),
    }
}

impl App {
    pub fn open_font(&mut self) {
        if let Some((c, _)) = self.s.text_style() {
            self.dialogs.push(Dialog::Font { was: c.clone(), now: c });
        }
    }

    pub fn open_paragraph(&mut self) {
        if let Some((_, p)) = self.s.text_style() {
            self.dialogs.push(Dialog::Paragraph { was: p.clone(), now: p });
        }
    }

    pub fn open_object(&mut self) {
        if let Some(o) = self.s.selected_objects().next().cloned() {
            self.dialogs.push(Dialog::Object(Box::new((o.clone(), o))));
        }
    }

    /// The stops of a paragraph, one to a line.
    fn tab_stops(&mut self, ui: &mut Ui, tabs: &mut Vec<TabStop>) {
        let mut gone = None;
        for (i, t) in tabs.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                self.length(ui, &mut t.at, 1.0..=10_000.0);
                egui::ComboBox::from_id_salt(("tab align", i)).width(78.0).selected_text(tr(t.align.label())).show_ui(ui, |ui| {
                    TabAlign::ALL.iter().for_each(|a| _ = ui.selectable_value(&mut t.align, *a, tr(a.label())));
                });
                egui::ComboBox::from_id_salt(("tab leader", i)).width(78.0).selected_text(tr(t.leader.label())).show_ui(ui, |ui| {
                    TabLeader::ALL.iter().for_each(|l| _ = ui.selectable_value(&mut t.leader, *l, tr(l.label())));
                });
                if ui.button(tr("Remove")).clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            tabs.remove(i);
        }
        if tabs.len() < 64 && ui.button(tr("Add Tab Stop")).clicked() {
            let last = tabs.iter().map(|t| t.at).fold(0.0, f32::max);
            tabs.push(TabStop { at: last + 72.0, ..TabStop::default() });
        }
    }

    pub(super) fn format_dialog(&mut self, ui: &mut Ui, d: &mut Dialog) -> Act {
        match d {
            Dialog::Font { was, now } => {
                let pal = self.s.doc.palette();
                let t = self.theme;
                form(ui, "font", |ui| {
                    row(ui, "Font", |ui| {
                        if let Some(f) = self.font_picker(ui, "dialog font", &now.font, 200.0) {
                            now.font = f;
                        }
                    });
                    row(ui, "Size", |ui| w::number(ui, &mut now.size, 0.5..=2000.0, 0.25, " pt", 1));
                    row(ui, "Style", |ui| {
                        ui.checkbox(&mut now.bold, tr("Bold"));
                        ui.checkbox(&mut now.italic, tr("Italic"));
                        ui.checkbox(&mut now.underline, tr("Underline"));
                        ui.checkbox(&mut now.strike, tr("Strikethrough"));
                    });
                    row(ui, "Underline", |ui| {
                        egui::ComboBox::from_id_salt("underline").width(200.0).selected_text(tr(now.underline_style.label())).show_ui(ui, |ui| {
                            UnderlineStyle::ALL.iter().for_each(|v| _ = ui.selectable_value(&mut now.underline_style, *v, tr(v.label())));
                        });
                    });
                    row(ui, "Ligatures", |ui| {
                        egui::ComboBox::from_id_salt("ligatures").width(200.0).selected_text(tr(now.ligatures.label())).show_ui(ui, |ui| {
                            Ligatures::ALL.iter().for_each(|v| _ = ui.selectable_value(&mut now.ligatures, *v, tr(v.label())));
                        });
                    });
                    row(ui, "Figures", |ui| {
                        egui::ComboBox::from_id_salt("figures").width(200.0).selected_text(tr(now.figures.label())).show_ui(ui, |ui| {
                            Figures::ALL.iter().for_each(|v| _ = ui.selectable_value(&mut now.figures, *v, tr(v.label())));
                        });
                    });
                    row(ui, "Letter forms", |ui| {
                        ui.label(tr("Stylistic set"));
                        ui.add(egui::DragValue::new(&mut now.style_set).range(0..=20));
                        ui.checkbox(&mut now.swash, tr("Swashes"));
                        ui.checkbox(&mut now.alternates, tr("Alternates"));
                        ui.checkbox(&mut now.kerning, tr("Kerning"));
                    });
                    row(ui, "Colour", |ui| {
                        if let Some(c) = w::color_menu(ui, &t, &pal, ("Font colour", "font_color"), Some(now.color), None) {
                            now.color = c;
                        }
                        ui.label(tr("Highlight"));
                        if let Some(c) = w::color_menu(ui, &t, &pal, ("Highlight", "highlight"), now.highlight, Some("No Highlight")) {
                            now.highlight = (c[3] > 0).then_some(c);
                        }
                    });
                    row(ui, "Position", |ui| {
                        for (b, n) in [(Baseline::Normal, "Normal"), (Baseline::Superscript, "Superscript"), (Baseline::Subscript, "Subscript")] {
                            ui.selectable_value(&mut now.baseline, b, tr(n));
                        }
                    });
                    row(ui, "Capitals", |ui| {
                        for (c, n) in [(Caps::None, "As typed"), (Caps::SmallCaps, "Small caps"), (Caps::AllCaps, "All caps")] {
                            ui.selectable_value(&mut now.caps, c, tr(n));
                        }
                    });
                    row(ui, "Effect", |ui| {
                        for (e, n) in [
                            (TextEffect::None, "None"),
                            (TextEffect::Shadow, "Shadow"),
                            (TextEffect::Outline, "Outline"),
                            (TextEffect::Emboss, "Emboss"),
                            (TextEffect::Engrave, "Engrave"),
                        ] {
                            ui.selectable_value(&mut now.effect, e, tr(n));
                        }
                    });
                    row(ui, "Spacing", |ui| w::number(ui, &mut now.tracking, -50.0..=200.0, 0.05, " pt", 2));
                    let mut k = now.scale * 100.0;
                    if row(ui, "Scaling", |ui| w::number(ui, &mut k, 10.0..=600.0, 1.0, "%", 0)) {
                        now.scale = k / 100.0;
                    }
                });
                let a = answer(ui, "OK", true);
                if a == Some(true) {
                    let mut p = char_changes(&whole_patch(was), &whole_patch(now));
                    if was.highlight.is_some() && now.highlight.is_none() {
                        p.highlight = Some([0; 4]);
                    }
                    self.s.format("Font", &p);
                }
                if a.is_some() { Act::Close } else { Act::Keep }
            }
            Dialog::Paragraph { was, now } => {
                form(ui, "paragraph", |ui| {
                    row(ui, "Alignment", |ui| {
                        for (a, n) in [
                            (TextAlign::Left, "Left"),
                            (TextAlign::Center, "Centred"),
                            (TextAlign::Right, "Right"),
                            (TextAlign::Justify, "Justified"),
                        ] {
                            ui.selectable_value(&mut now.align, a, tr(n));
                        }
                    });
                    row(ui, "Indent left", |ui| self.length(ui, &mut now.indent_left, 0.0..=1000.0));
                    row(ui, "Indent right", |ui| self.length(ui, &mut now.indent_right, 0.0..=1000.0));
                    row(ui, "First line", |ui| self.length(ui, &mut now.first_line, -500.0..=500.0));
                    row(ui, "Before", |ui| w::number(ui, &mut now.space_before, 0.0..=500.0, 0.25, " pt", 1));
                    row(ui, "After", |ui| w::number(ui, &mut now.space_after, 0.0..=500.0, 0.25, " pt", 1));
                    row(ui, "Between lines", |ui| w::number(ui, &mut now.line_spacing, 0.5..=10.0, 0.01, " lines", 2));
                    row(ui, "List", |ui| {
                        let name = match now.list {
                            ListKind::None => tr("None").to_owned(),
                            ListKind::Bullet(b) => b.glyph().to_owned(),
                            ListKind::Number(n) => n.format(1),
                        };
                        egui::ComboBox::from_id_salt("list").selected_text(tr(&name)).show_ui(ui, |ui| {
                            ui.selectable_value(&mut now.list, ListKind::None, tr("None"));
                            for b in BulletStyle::ALL {
                                ui.selectable_value(&mut now.list, ListKind::Bullet(b), b.glyph());
                            }
                            for n in NumberStyle::ALL {
                                ui.selectable_value(&mut now.list, ListKind::Number(n), n.format(1));
                            }
                        });
                        if now.list != ListKind::None {
                            ui.label(tr("Level"));
                            let mut l = now.level + 1;
                            if ui.add(egui::DragValue::new(&mut l).range(1..=9)).changed() {
                                now.level = l - 1;
                            }
                        }
                        if matches!(now.list, ListKind::Number(_)) {
                            ui.label(tr("From"));
                            let mut n = now.number_from.unwrap_or(1);
                            if ui.add(egui::DragValue::new(&mut n).range(1..=9999)).changed() {
                                now.number_from = Some(n);
                            }
                        }
                    });
                    if let ListKind::Number(n) = now.list {
                        row(ui, "Number sign", |ui| {
                            let auto = if n == NumberStyle::DecimalParen { NumberEnd::Paren } else { NumberEnd::Period };
                            let mut end = now.number_end.unwrap_or(auto);
                            egui::ComboBox::from_id_salt("number end").selected_text(end.around("1")).show_ui(ui, |ui| {
                                NumberEnd::ALL.iter().for_each(|v| _ = ui.selectable_value(&mut end, *v, v.around("1")));
                            });
                            if end != now.number_end.unwrap_or(auto) {
                                now.number_end = Some(end);
                            }
                        });
                    }
                    if now.list != ListKind::None {
                        row(ui, "List indent", |ui| self.length(ui, &mut now.list_indent, 0.0..=500.0));
                        let mut k = now.bullet_scale * 100.0;
                        if row(ui, "Sign size", |ui| w::number(ui, &mut k, 10.0..=400.0, 1.0, "%", 0)) {
                            now.bullet_scale = k / 100.0;
                        }
                    }
                    row(ui, "Line breaks", |ui| ui.checkbox(&mut now.widows, tr("No single first or last lines")));
                    row(ui, "", |ui| ui.checkbox(&mut now.keep_next, tr("Keep with the next paragraph")));
                    row(ui, "", |ui| ui.checkbox(&mut now.keep_lines, tr("Keep lines together")));
                    row(ui, "", |ui| ui.checkbox(&mut now.next_box, tr("Start in the next text box")));
                    row(ui, "Baselines", |ui| {
                        ui.checkbox(&mut now.on_baselines, tr("Align lines to the baseline guides"))
                            .on_hover_text(tr("Page Design > Guides sets how far apart they are"));
                    });
                    row(ui, "Tab stops", |ui| ui.vertical(|ui| self.tab_stops(ui, &mut now.tabs)));
                });
                let a = answer(ui, "OK", true);
                if a == Some(true) {
                    now.tabs = TabStop::tidy(&now.tabs);
                    self.s.format_paras("Paragraph", &para_changes(&whole_para(was), &whole_para(now)));
                }
                if a.is_some() { Act::Close } else { Act::Keep }
            }
            Dialog::NewStyle(name) => {
                ui.label(tr("Name of the style made from the selected text:"));
                field(ui, name, "", 240.0);
                let a = answer(ui, "Create", !name.trim().is_empty());
                if let (Some(true), Some((c, p))) = (a, self.s.text_style()) {
                    let style = NamedStyle {
                        name: name.trim().to_owned(),
                        chars: CharPatch { link: None, ..whole_patch(&c) },
                        para: ParaPatch { number_from: None, ..whole_para(&p) },
                    };
                    self.s.change("New Style", |m| {
                        m.doc.settings.styles.retain(|s| s.name != style.name);
                        m.doc.settings.styles.push(style);
                    });
                }
                if a.is_some() { Act::Close } else { Act::Keep }
            }
            Dialog::Object(pair) => {
                let (was, now) = &mut **pair;
                self.object_fields(ui, now);
                let a = answer(ui, "OK", now.rect_pt[2] >= 0.0 && now.rect_pt[3] >= 0.0);
                if a == Some(true) {
                    let many = self.s.selection.len() > 1;
                    self.s.change("Format Object", |m| {
                        let ids = m.selection.clone();
                        m.each(|o| apply_object(o, was, now, many));
                        ids.iter().for_each(|i| m.doc.settle(*i));
                    });
                }
                if a.is_some() { Act::Close } else { Act::Keep }
            }
            _ => Act::Close,
        }
    }

    fn object_fields(&mut self, ui: &mut Ui, o: &mut PubObject) {
        egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
            form(ui, "object", |ui| {
                row(ui, "Name", |ui| ui.add(egui::TextEdit::singleline(&mut o.name).desired_width(220.0)));
                ui.strong(tr("Size"));
                ui.end_row();
                let ratio = o.rect_pt[3] / o.rect_pt[2].max(0.01);
                let key = ui.scope_id().with("keep ratio");
                let mut keep = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(matches!(o.kind, PubObjectKind::Picture(_)));
                if row(ui, "Width", |ui| self.length(ui, &mut o.rect_pt[2], 0.0..=7200.0)) && keep {
                    o.rect_pt[3] = o.rect_pt[2] * ratio;
                }
                if row(ui, "Height", |ui| self.length(ui, &mut o.rect_pt[3], 0.0..=7200.0)) && keep && ratio > 0.0 {
                    o.rect_pt[2] = o.rect_pt[3] / ratio;
                }
                row(ui, "", |ui| ui.checkbox(&mut keep, tr("Keep proportions")));
                ui.data_mut(|d| d.insert_temp(key, keep));
                if row(ui, "Rotation", |ui| w::number(ui, &mut o.rotation_deg, -360.0..=360.0, 1.0, "\u{b0}", 1)) {
                    o.rotation_deg = o.rotation_deg.rem_euclid(360.0);
                }
                ui.strong(tr("Position"));
                ui.end_row();
                row(ui, "Across", |ui| self.length(ui, &mut o.rect_pt[0], -7200.0..=7200.0));
                row(ui, "Down", |ui| self.length(ui, &mut o.rect_pt[1], -7200.0..=7200.0));
                ui.strong(tr("Text around it"));
                ui.end_row();
                row(ui, "Wrapping", |ui| {
                    for m in WrapMode::ALL {
                        ui.selectable_value(&mut o.props.wrap, m, tr(m.label()));
                    }
                });
                row(ui, "Text on", |ui| {
                    for s in WrapSide::ALL {
                        ui.selectable_value(&mut o.props.wrap_side, s, tr(s.label()));
                    }
                });
                row(ui, "Distance", |ui| {
                    let mut gaps = o.props.gaps();
                    let mut changed = false;
                    for (v, tip) in gaps.iter_mut().zip(["left", "top", "right", "bottom"]) {
                        changed |= ui.scope(|ui| self.length(ui, v, 0.0..=144.0)).inner;
                        ui.label(tr(tip));
                    }
                    if changed {
                        o.props.wrap_gaps = Some(gaps);
                    }
                });
                row(ui, "Transparency", |ui| {
                    let mut k = (1.0 - o.opacity) * 100.0;
                    if w::number(ui, &mut k, 0.0..=100.0, 1.0, "%", 0) {
                        o.opacity = 1.0 - k / 100.0;
                    }
                });
                if let Some(t) = text_of_mut(o) {
                    ui.strong(tr("Text inside it"));
                    ui.end_row();
                    let mut inset = t.rich.insets.unwrap_or([t.margin_pt; 4]);
                    let changed = row(ui, "Margins", |ui| {
                        let mut c = false;
                        for (v, tip) in inset.iter_mut().zip(["left", "top", "right", "bottom"]) {
                            c |= ui.scope(|ui| self.length(ui, v, 0.0..=200.0)).inner;
                            ui.label(tr(tip));
                        }
                        c
                    });
                    if changed {
                        t.rich.insets = Some(inset);
                    }
                    row(ui, "Vertically", |ui| {
                        for (v, n) in [(VAlign::Top, "Top"), (VAlign::Middle, "Middle"), (VAlign::Bottom, "Bottom")] {
                            ui.selectable_value(&mut t.rich.valign, v, tr(n));
                        }
                    });
                }
                row(ui, "Alternative text", |ui| lines(ui, &mut o.props.alt_text, 2, 280.0));
                if let PubObjectKind::Picture(p) = &o.kind
                    && let Some(credit) = &p.credit
                {
                    row(ui, "Picture Credit", |ui| ui.vertical(|ui| super::picture_sources::show_picture_credit(ui, credit)));
                }
                row(ui, "", |ui| {
                    ui.checkbox(&mut o.locked, tr("Locked"));
                    ui.checkbox(&mut o.visible, tr("Visible"));
                });
            });
        });
        ui.allocate_space(vec2(0.0, 0.0));
    }
}

/// Give `o` what was changed from `was` to `now`. With several objects selected, each keeps its
/// own place and name.
fn apply_object(o: &mut PubObject, was: &PubObject, now: &PubObject, many: bool) {
    let sizes = if many { 2..4 } else { 0..4 };
    for i in sizes {
        if was.rect_pt[i] != now.rect_pt[i] {
            o.rect_pt[i] = now.rect_pt[i];
        }
    }
    if !many {
        o.name.clone_from(&now.name);
        o.props.alt_text.clone_from(&now.props.alt_text);
    }
    if was.rotation_deg != now.rotation_deg {
        o.rotation_deg = now.rotation_deg;
    }
    if was.opacity != now.opacity {
        o.opacity = now.opacity;
    }
    if was.props.wrap != now.props.wrap {
        o.props.wrap = now.props.wrap;
    }
    if was.props.wrap_gaps != now.props.wrap_gaps {
        o.props.wrap_gaps = now.props.wrap_gaps;
    }
    if was.props.wrap_side != now.props.wrap_side {
        o.props.wrap_side = now.props.wrap_side;
    }
    (o.locked, o.visible) =
        (if was.locked == now.locked { o.locked } else { now.locked }, if was.visible == now.visible { o.visible } else { now.visible });
    let (a, b) = (pubcraft_core::ops::text_of(was).map(|t| t.rich.clone()), pubcraft_core::ops::text_of(now).map(|t| t.rich.clone()));
    if let (Some(a), Some(b), Some(t)) = (a, b, text_of_mut(o)) {
        if a.insets != b.insets {
            t.rich.insets = b.insets;
        }
        if a.valign != b.valign {
            t.rich.valign = b.valign;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_changed_is_applied() {
        let was = pubcraft_core::layout::CharStyle::default();
        let now = pubcraft_core::layout::CharStyle { size: 20.0, ..was.clone() };
        let p = char_changes(&whole_patch(&was), &whole_patch(&now));
        assert_eq!(p, CharPatch { size: Some(20.0), ..Default::default() });
        let was = pubcraft_core::layout::ParaStyle::default();
        assert!(para_changes(&whole_para(&was), &whole_para(&was)).is_empty());
    }

    #[test]
    fn several_objects_keep_their_places() {
        let d = Publication::from_template(TemplateKind::BlankLetter);
        let a = d.new_text_box([10.0, 10.0, 50.0, 50.0]);
        let mut b = d.new_text_box([200.0, 10.0, 90.0, 30.0]);
        let mut now = a.clone();
        (now.rect_pt, now.name) = ([0.0, 0.0, 70.0, 50.0], "x".into());
        apply_object(&mut b, &a, &now, true);
        assert_eq!(b.rect_pt, [200.0, 10.0, 70.0, 30.0]);
        assert_ne!(b.name, "x");
    }
}
