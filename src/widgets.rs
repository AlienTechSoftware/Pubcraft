//! The ribbon's groups, buttons, menus and galleries.

use craft_ui::buttons::{IconButton, IconButtonStyle};
use egui::{Align2, Color32, CornerRadius, FontId, Popup, PopupCloseBehavior, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use pubcraft_core::dates::Locale;
use pubcraft_core::props::Rgba;

use crate::icons::icon_source;
use crate::lang::tr;
use crate::theme::ThemeTokens;

pub fn date_locale_name(locale: Locale) -> &'static str {
    tr(match locale {
        Locale::English => "English",
        Locale::German => "German",
        Locale::Spanish => "Spanish",
        Locale::French => "French",
        Locale::BrazilianPortuguese => "Portuguese (Brazil)",
        Locale::SimplifiedChinese => "Simplified Chinese",
    })
}

pub fn date_locale_picker(ui: &mut Ui, locale: &mut Locale) {
    ui.horizontal(|ui| {
        ui.label(tr("Language"));
        egui::ComboBox::from_id_salt("date language").selected_text(date_locale_name(*locale)).show_ui(ui, |ui| {
            for value in Locale::ALL {
                ui.selectable_value(locale, value, date_locale_name(value));
            }
        });
    });
}

pub fn color(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

pub fn icon(ui: &Ui, name: &str, r: Rect, tint: Color32) {
    egui::Image::new(icon_source(name)).tint(tint).paint_at(ui, r);
}

/// A labelled ribbon group. Returns whether its corner button was pressed, if it has one.
pub fn group(ui: &mut Ui, theme: &ThemeTokens, title: &str, launcher: Option<&str>, contents: impl FnOnce(&mut Ui)) -> bool {
    let mut pressed = false;
    let shown = tr(title);
    let inner = ui.vertical(|ui| {
        ui.set_min_height(62.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            contents(ui);
        });
        ui.add_space(14.0);
    });
    let r = inner.response.rect;
    let y = r.top() + 72.0;
    ui.painter().text(pos2(r.center().x, y), Align2::CENTER_CENTER, shown, FontId::proportional(10.0), theme.muted_text);
    if let Some(tip) = launcher {
        let b = Rect::from_center_size(pos2(r.right() - 4.0, y), vec2(13.0, 12.0));
        let resp = ui.interact(b, ui.scope_id().with(("launcher", title)), Sense::click()).on_hover_text(tr(tip));
        if resp.hovered() {
            ui.painter().rect_filled(b, 1.0, theme.accent_soft);
        }
        let (c, s) = (b.center(), Stroke::new(1.0, theme.muted_text));
        ui.painter().line_segment([pos2(c.x - 3.0, c.y - 3.0), pos2(c.x + 3.0, c.y + 3.0)], s);
        ui.painter().line_segment([pos2(c.x + 3.0, c.y - 1.0), pos2(c.x + 3.0, c.y + 3.0)], s);
        ui.painter().line_segment([pos2(c.x - 1.0, c.y + 3.0), pos2(c.x + 3.0, c.y + 3.0)], s);
        pressed = resp.clicked();
    }
    let (sep, _) = ui.allocate_exact_size(vec2(8.0, 76.0), Sense::hover());
    ui.painter().vline(sep.center().x, sep.top() + 2.0..=sep.bottom() - 2.0, Stroke::new(1.0, theme.hairline));
    pressed
}

#[derive(Clone, Copy, Default)]
pub struct State {
    pub on: bool,
    pub off: bool,
}

impl State {
    pub fn on(on: bool) -> Self {
        Self { on, off: false }
    }
    pub fn enabled(yes: bool) -> Self {
        Self { on: false, off: !yes }
    }
}

fn face(ui: &Ui, theme: &ThemeTokens, r: Rect, resp: &Response, st: State) -> Color32 {
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(resp));
    if st.on || open || (resp.hovered() && !st.off) || resp.has_focus() {
        ui.painter().rect_filled(r, 2.0, theme.accent_soft);
    }
    if resp.has_focus() {
        let width = if theme.high_contrast { 2.0 } else { 1.0 };
        ui.painter().rect_stroke(r, 2.0, Stroke::new(width, theme.focus_ring), StrokeKind::Inside);
    } else if st.on {
        let width = if theme.high_contrast { 1.5 } else { 1.0 };
        ui.painter().rect_stroke(r, 2.0, Stroke::new(width, theme.accent), StrokeKind::Inside);
    }
    match (st.off, st.on) {
        (true, _) => theme.disabled_text,
        (_, true) => theme.accent,
        _ => theme.text,
    }
}

fn describe(ui: &Ui, resp: Response, label: &str, st: State) -> Response {
    let label = label.replace('\n', " ");
    crate::keytips::offer(ui, &resp, &label);
    if ui.ctx().zoom_factor() > 1.0 && resp.gained_focus() && !ui.clip_rect().contains_rect(resp.rect) {
        resp.scroll_to_me(None);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, !st.off, st.on, &label));
    resp
}

pub fn arrow(ui: &Ui, at: egui::Pos2, c: Color32) {
    ui.painter().add(egui::Shape::convex_polygon(
        vec![pos2(at.x - 3.0, at.y - 1.5), pos2(at.x + 3.0, at.y - 1.5), pos2(at.x, at.y + 2.0)],
        c,
        Stroke::NONE,
    ));
}

fn sense(st: State) -> Sense {
    if st.off { Sense::hover() } else { Sense::click() }
}

/// The tall buttons: an icon over one or two lines. `menu` adds the little arrow.
pub fn big(ui: &mut Ui, theme: &ThemeTokens, label: &str, icon_name: &str, st: State, menu: bool) -> Response {
    let label = &two_lines(tr(label));
    let font = FontId::proportional(10.5);
    let wide = label.lines().map(|l| ui.painter().layout_no_wrap(l.to_owned(), font.clone(), theme.text).size().x).fold(0.0_f32, f32::max);
    let (r, resp) = ui.allocate_exact_size(vec2((wide + 10.0).max(44.0), 62.0), sense(st));
    let tint = face(ui, theme, r, &resp, st);
    icon(ui, icon_name, Rect::from_center_size(pos2(r.center().x, r.top() + 15.0), vec2(22.0, 22.0)), tint);
    let words = if st.on { theme.text } else { tint };
    ui.painter().text(pos2(r.center().x, r.top() + 29.0), Align2::CENTER_TOP, label, font, words);
    if menu {
        arrow(ui, pos2(r.center().x, r.bottom() - 5.0), words);
    }
    describe(ui, resp, label, st)
}

/// A long label over two lines, broken at the space nearest its middle.
fn two_lines(label: &str) -> String {
    let middle = label.len() / 2;
    let space = label.match_indices(' ').map(|s| s.0).min_by_key(|i| i.abs_diff(middle));
    match space {
        Some(i) if label.chars().count() > 14 && !label.contains('\n') => format!("{}\n{}", &label[..i], &label[i + 1..]),
        _ => label.to_owned(),
    }
}

/// The one-line buttons stacked three high.
pub fn small(ui: &mut Ui, theme: &ThemeTokens, label: &str, icon_name: &str, st: State, menu: bool) -> Response {
    let label = tr(label);
    let font = FontId::proportional(10.5);
    let wide = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), theme.text).size().x;
    let (r, resp) = ui.allocate_exact_size(vec2(wide + if menu { 36.0 } else { 26.0 }, 19.0), sense(st));
    let tint = face(ui, theme, r, &resp, st);
    icon(ui, icon_name, Rect::from_center_size(pos2(r.left() + 11.0, r.center().y), vec2(14.0, 14.0)), tint);
    let words = if st.on { theme.text } else { tint };
    ui.painter().text(pos2(r.left() + 21.0, r.center().y), Align2::LEFT_CENTER, label, font, words);
    if menu {
        arrow(ui, pos2(r.right() - 7.0, r.center().y), words);
    }
    describe(ui, resp, label, st)
}

pub fn tool(ui: &mut Ui, style: &IconButtonStyle, tip: &str, icon_name: &str, st: State) -> Response {
    let tip = tr(tip);
    ui.add_enabled_ui(!st.off, |ui| {
        let resp = IconButton::new(tip, vec2(23.0, 21.0), style)
            .selected(st.on)
            .show(ui, |ui, r, tint| icon(ui, icon_name, r.shrink(3.5), tint))
            .on_hover_text(tip);
        crate::keytips::offer(ui, &resp, tip);
        resp
    })
    .inner
}

/// Only the little arrow, beside a control it belongs to.
pub fn drop_arrow(ui: &mut Ui, theme: &ThemeTokens, tip: &str) -> Response {
    let tip = tr(tip);
    let (r, resp) = ui.allocate_exact_size(vec2(13.0, 21.0), Sense::click());
    let tint = face(ui, theme, r, &resp, State::default());
    let tint = if ui.is_enabled() { tint } else { tint.gamma_multiply(0.35) };
    arrow(ui, r.center(), tint);
    describe(ui, resp, tip, State::default()).on_hover_text(tip)
}

/// The colours of a scheme side by side.
pub fn swatches(ui: &Ui, theme: &ThemeTokens, r: Rect, all: &[Color32]) {
    let wide = r.width() / all.len().max(1) as f32;
    for (i, c) in all.iter().enumerate() {
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(i as f32 * wide, 0.0), vec2(wide, r.height())), 0.0, *c);
    }
    ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, theme.hairline), StrokeKind::Outside);
}

/// A letter in place of an icon, for what letters say best (x², ab, Aa).
pub fn letter(ui: &mut Ui, theme: &ThemeTokens, tip: &str, text: egui::RichText, st: State) -> Response {
    let tip = tr(tip);
    let (r, resp) = ui.allocate_exact_size(vec2(23.0, 21.0), sense(st));
    let tint = face(ui, theme, r, &resp, st);
    let g = egui::WidgetText::from(text.color(tint)).into_galley(ui, Some(egui::TextWrapMode::Extend), 40.0, egui::TextStyle::Button);
    ui.painter().galley(r.center() - g.size() / 2.0, g, tint);
    describe(ui, resp, tip, st).on_hover_text(tip)
}

/// What opens under a button. `stay` keeps it open while things in it are used.
pub fn menu<R>(resp: &Response, stay: bool, contents: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let close = if stay { PopupCloseBehavior::CloseOnClickOutside } else { PopupCloseBehavior::CloseOnClick };
    Popup::menu(resp).close_behavior(close).gap(2.0).show(contents).map(|r| r.inner)
}

pub fn heading(ui: &mut Ui, theme: &ThemeTokens, text: &str) {
    ui.add_space(3.0);
    ui.label(egui::RichText::new(tr(text)).size(11.0).strong().color(theme.muted_text));
}

pub fn item(ui: &mut Ui, label: &str) -> bool {
    ui.button(tr(label)).clicked()
}

pub fn check(ui: &mut Ui, label: &str, on: bool) -> bool {
    ui.selectable_label(on, tr(label)).clicked()
}

/// A picture tile in a gallery, with its name below when `label` has one.
pub fn tile(ui: &mut Ui, theme: &ThemeTokens, size: egui::Vec2, label: &str, tip: &str, on: bool, paint: impl FnOnce(&Ui, Rect)) -> Response {
    let (label, tip) = (tr(label), tr(tip));
    let text = if label.is_empty() { 0.0 } else { 15.0 };
    let (r, resp) = ui.allocate_exact_size(size + vec2(0.0, text), Sense::click());
    if resp.hovered() || on || resp.has_focus() {
        ui.painter().rect_filled(r, 2.0, theme.accent_soft);
        let edge = if resp.has_focus() {
            Stroke::new(if theme.high_contrast { 2.0 } else { 1.0 }, theme.focus_ring)
        } else {
            Stroke::new(if theme.high_contrast { 1.5 } else { 1.0 }, theme.accent)
        };
        ui.painter().rect_stroke(r, 2.0, edge, StrokeKind::Inside);
    }
    paint(ui, Rect::from_min_size(r.min, size).shrink(4.0));
    if !label.is_empty() {
        ui.painter().with_clip_rect(r).text(
            pos2(r.center().x, r.bottom() - 3.0),
            Align2::CENTER_BOTTOM,
            label,
            FontId::proportional(10.0),
            theme.text,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, if tip.is_empty() { label } else { tip }));
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}

pub fn gallery(ui: &mut Ui, width: f32, height: f32, contents: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        ui.set_width(width);
        contents(ui);
    });
}

const STANDARD: [Rgba; 10] = [
    [192, 0, 0, 255],
    [255, 0, 0, 255],
    [255, 192, 0, 255],
    [255, 255, 0, 255],
    [146, 208, 80, 255],
    [0, 176, 80, 255],
    [0, 176, 240, 255],
    [0, 112, 192, 255],
    [0, 32, 96, 255],
    [112, 48, 160, 255],
];

fn swatch(ui: &mut Ui, c: Rgba, on: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(17.0, 17.0), Sense::click());
    let edge = if resp.hovered() || on || resp.has_focus() {
        Stroke::new(2.0, Color32::from_rgb(240, 140, 30))
    } else {
        Stroke::new(1.0, Color32::from_gray(170))
    };
    ui.painter().rect(r.shrink(1.0), CornerRadius::ZERO, color(c), edge, StrokeKind::Inside);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ColorWell, true, on, tip));
    resp.on_hover_text(tip).clicked()
}

fn mix(c: Rgba, to: u8, k: f32) -> Rgba {
    let f = |v: u8| (f32::from(v) + (f32::from(to) - f32::from(v)) * k).round() as u8;
    [f(c[0]), f(c[1]), f(c[2]), 255]
}

/// Scheme colours with their tints, the standard ones, any other, and none.
pub fn colors(ui: &mut Ui, theme: &ThemeTokens, p: &pubcraft_core::model::ColorPalette, now: Option<Rgba>, none: Option<&str>) -> Option<Rgba> {
    let mut out = None;
    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
    heading(ui, theme, "Scheme colours");
    let base = [
        ("Main", p.primary),
        ("Accent 1", p.secondary),
        ("Accent 2", p.accent1),
        ("Accent 3", p.accent2),
        ("Accent 4", p.accent3),
        ("Text", p.text_dark),
        ("Grey", p.muted),
        ("White", [255; 4]),
        ("Black", [0, 0, 0, 255]),
    ];
    for (shade, to, k) in
        [("", 0, 0.0), (", lighter 75%", 255, 0.75), (", lighter 50%", 255, 0.5), (", darker 25%", 0, 0.25), (", darker 50%", 0, 0.5)]
    {
        ui.horizontal(|ui| {
            for (name, c) in base {
                let c = if k > 0.0 { mix(c, to, k) } else { c };
                if swatch(ui, c, now == Some(c), &format!("{}{}", tr(name), tr(shade))) {
                    out = Some(c);
                }
            }
        });
    }
    heading(ui, theme, "Standard colours");
    ui.horizontal(|ui| {
        for c in STANDARD {
            if swatch(ui, c, now == Some(c), &format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])) {
                out = Some(c);
            }
        }
    });
    ui.add_space(4.0);
    if let Some(label) = none
        && item(ui, label)
    {
        out = Some([0; 4]);
    }
    if out.is_some() {
        ui.close();
    }
    ui.horizontal(|ui| {
        ui.label(tr("Other:"));
        let mut c = color(now.filter(|c| c[3] > 0).unwrap_or([90, 90, 90, 255]));
        if ui.color_edit_button_srgba(&mut c).changed() {
            out = Some(c.to_srgba_unmultiplied());
        }
    });
    out
}

/// A colour button: an icon with the current colour under it, and the colours below.
pub fn color_menu(
    ui: &mut Ui,
    theme: &ThemeTokens,
    p: &pubcraft_core::model::ColorPalette,
    (tip, icon_name): (&str, &str),
    now: Option<Rgba>,
    none: Option<&str>,
) -> Option<Rgba> {
    let tip = tr(tip);
    let (r, resp) = ui.allocate_exact_size(vec2(32.0, 21.0), Sense::click());
    let tint = face(ui, theme, r, &resp, State::default());
    icon(ui, icon_name, Rect::from_min_size(r.min + vec2(4.0, 1.0), vec2(14.0, 14.0)), tint);
    let bar = Rect::from_min_size(r.min + vec2(3.0, 16.0), vec2(17.0, 3.5));
    ui.painter().rect_filled(bar, 0.0, now.filter(|c| c[3] > 0).map_or(theme.hairline, color));
    arrow(ui, pos2(r.right() - 6.0, r.center().y), tint);
    let resp = describe(ui, resp, tip, State::default()).on_hover_text(tip);
    menu(&resp, true, |ui| colors(ui, theme, p, now, none)).flatten()
}

/// A number with its unit. The change counts when the value settles on something new.
pub fn number(ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, speed: f32, suffix: &str, digits: usize) -> bool {
    ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(tr(suffix)).fixed_decimals(digits)).changed()
}
