use std::sync::mpsc;
use std::time::{Duration, Instant};

use craft_menu::BarStyle;
use craft_ui::buttons::{ButtonVisuals, IconButtonStyle};
use craft_ui::docking::chrome::ChromeStyle;
use craft_ui::fonts::{I18nScripts, UiFonts};
use craft_ui::layout::ResizeHandleStyle;
use craft_ui::theme::WidgetPalette;
use egui::{Color32, CornerRadius, FontId, Stroke, Visuals};
use serde::{Deserialize, Serialize};

#[cfg(target_os = "windows")]
#[path = "theme.win.rs"]
mod platform;

#[cfg(target_os = "macos")]
#[path = "theme.mac.rs"]
mod platform;

#[cfg(target_os = "linux")]
#[path = "theme.lnx.rs"]
mod platform;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod platform {
    use super::HighContrastPreference;

    pub fn detect_system_high_contrast() -> HighContrastPreference {
        HighContrastPreference::Off
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppTheme {
    #[default]
    PubcraftTeal,
    ClassicGray,
    DarkStudio,
}

impl AppTheme {
    pub const ALL: [Self; 3] = [Self::PubcraftTeal, Self::ClassicGray, Self::DarkStudio];

    pub fn label(self) -> &'static str {
        match self {
            Self::PubcraftTeal => "Pubcraft Teal",
            Self::ClassicGray => "Classic Light Gray",
            Self::DarkStudio => "Dark Studio",
        }
    }
}

/// Active OS or forced high-contrast preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HighContrastPreference {
    #[default]
    Off,
    Dark,
    Light,
}

/// Override for high-contrast mode (used by `--scene` and headless tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ContrastOverride {
    #[default]
    System,
    Off,
    Dark,
    Light,
}

impl ContrastOverride {
    pub fn resolve(self, system: HighContrastPreference) -> HighContrastPreference {
        match self {
            Self::System => system,
            Self::Off => HighContrastPreference::Off,
            Self::Dark => HighContrastPreference::Dark,
            Self::Light => HighContrastPreference::Light,
        }
    }
}

/// Queries the operating system's current high-contrast preference.
pub fn detect_system_high_contrast() -> HighContrastPreference {
    platform::detect_system_high_contrast()
}

/// Use the desktop's text accessibility scale where it is available.
pub fn system_text_scale() -> u16 {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let scale = platform::text_scale();
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let scale = None::<u16>;
    scale.unwrap_or(100).clamp(100, 200)
}

#[cfg(any(target_os = "windows", test))]
fn windows_text_scale(output: &str) -> Option<u16> {
    let mut parts = output.lines().find(|l| l.split_whitespace().next() == Some("TextScaleFactor"))?.split_whitespace();
    match (parts.next(), parts.next(), parts.next()) {
        (Some("TextScaleFactor"), Some("REG_DWORD"), Some(value)) => u16::from_str_radix(value.strip_prefix("0x")?, 16).ok(),
        _ => None,
    }
}

/// Polls a desktop preference without blocking UI frames.
pub struct SystemPreference<T> {
    probe: fn() -> T,
    current: T,
    tx: mpsc::Sender<T>,
    rx: mpsc::Receiver<T>,
    in_flight: bool,
    last_probe: Instant,
    was_focused: bool,
}

impl<T: Copy + PartialEq + Send + 'static> SystemPreference<T> {
    pub fn new(initial: T, probe: fn() -> T) -> Self {
        let (tx, rx) = mpsc::channel();
        Self { probe, current: initial, tx, rx, in_flight: false, last_probe: Instant::now(), was_focused: true }
    }

    pub fn current(&self) -> T {
        self.current
    }

    pub fn poll(&mut self, ctx: &egui::Context, focused: bool) -> T {
        while let Ok(next) = self.rx.try_recv() {
            self.in_flight = false;
            if self.current != next {
                self.current = next;
                ctx.request_repaint();
            }
        }
        let focus_gained = focused && !self.was_focused;
        self.was_focused = focused;
        if !self.in_flight && (focus_gained || self.last_probe.elapsed() >= Duration::from_secs(3)) {
            self.in_flight = true;
            self.last_probe = Instant::now();
            let tx = self.tx.clone();
            let wake = ctx.clone();
            let prev = self.current;
            let probe = self.probe;
            self.in_flight = std::thread::Builder::new()
                .name("system-preference".into())
                .spawn(move || {
                    let next = probe();
                    let _ = tx.send(next);
                    if next != prev {
                        wake.request_repaint();
                    }
                })
                .is_ok();
        }
        self.current
    }
}

/// WCAG 2.1 relative luminance in `[0.0, 1.0]`.
#[cfg(any(target_os = "windows", test))]
pub fn relative_luminance(c: Color32) -> f32 {
    let channel = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// WCAG 2.1 contrast ratio between two opaque colors in `[1.0, 21.0]`.
#[cfg(test)]
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Parses Windows `reg query` output for `HighContrast\Flags` and optional `Colors\Window`.
#[cfg(any(target_os = "windows", test))]
pub fn parse_windows_high_contrast(flags_output: &str, window_color_output: Option<&str>) -> HighContrastPreference {
    let Some(flags) = parse_windows_flags(flags_output) else {
        return HighContrastPreference::Off;
    };
    // HCF_HIGHCONTRASTON is bit 0 (0x1).
    if (flags & 0x1) == 0 {
        return HighContrastPreference::Off;
    }
    match window_color_output.and_then(parse_windows_rgb) {
        Some(bg) if relative_luminance(bg) >= 0.5 => HighContrastPreference::Light,
        _ => HighContrastPreference::Dark,
    }
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows_flags(output: &str) -> Option<u32> {
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        let candidate = if tokens[0].eq_ignore_ascii_case("Flags") || tokens.len() == 1 { tokens.last().copied() } else { None };
        if let Some(raw) = candidate
            && let Some(val) = parse_int_auto(raw)
        {
            return Some(val);
        }
    }
    None
}

#[cfg(any(target_os = "windows", target_os = "linux", test))]
fn parse_int_auto(raw: &str) -> Option<u32> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) { u32::from_str_radix(hex, 16).ok() } else { s.parse::<u32>().ok() }
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows_rgb(output: &str) -> Option<Color32> {
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let n = tokens.len();
        if let (Ok(r), Ok(g), Ok(b)) = (tokens[n - 3].parse::<u8>(), tokens[n - 2].parse::<u8>(), tokens[n - 1].parse::<u8>()) {
            return Some(Color32::from_rgb(r, g, b));
        }
    }
    None
}

/// Parses macOS `defaults read` outputs for `com.apple.universalaccess increaseContrast` and `-g AppleInterfaceStyle`.
#[cfg(any(target_os = "macos", test))]
pub fn parse_macos_high_contrast(increase_contrast: Option<&str>, interface_style: Option<&str>) -> HighContrastPreference {
    let enabled = increase_contrast.map(str::trim).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes"));
    if !enabled {
        return HighContrastPreference::Off;
    }
    let dark = interface_style.map(str::trim).is_some_and(|v| v.eq_ignore_ascii_case("dark"));
    if dark { HighContrastPreference::Dark } else { HighContrastPreference::Light }
}

/// Parses Linux `GTK_THEME`, XDG Desktop Portal `org.freedesktop.appearance` (`contrast`, `color-scheme`),
/// and GNOME `gsettings` (`high-contrast`, `color-scheme`) outputs.
#[cfg(any(target_os = "linux", test))]
pub fn parse_linux_high_contrast(
    gtk_theme: Option<&str>,
    portal_contrast: Option<&str>,
    portal_color_scheme: Option<&str>,
    gsettings_high_contrast: Option<&str>,
    gsettings_color_scheme: Option<&str>,
) -> HighContrastPreference {
    let scheme_is_dark = || {
        if let Some(val) = portal_color_scheme.and_then(parse_portal_u32) {
            return Some(val == 1);
        }
        gsettings_color_scheme.map(|s| s.trim().trim_matches('\'').to_ascii_lowercase()).and_then(|s| match s.as_str() {
            "prefer-dark" => Some(true),
            "prefer-light" => Some(false),
            _ => None,
        })
    };

    if let Some(theme) = gtk_theme {
        let lower = theme.trim().trim_matches('\'').to_ascii_lowercase();
        if lower.contains("highcontrast") || lower.contains("high-contrast") {
            if lower.contains("inverse") || lower.contains("dark") {
                return HighContrastPreference::Dark;
            }
            if lower.contains("light") {
                return HighContrastPreference::Light;
            }
            return if scheme_is_dark() == Some(true) { HighContrastPreference::Dark } else { HighContrastPreference::Light };
        }
    }

    let portal_on = portal_contrast.and_then(parse_portal_u32) == Some(1);
    let gsettings_on = gsettings_high_contrast.map(|s| s.trim().trim_matches('\'')).is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
    if portal_on || gsettings_on {
        return if scheme_is_dark() == Some(true) { HighContrastPreference::Dark } else { HighContrastPreference::Light };
    }

    HighContrastPreference::Off
}

#[cfg(any(target_os = "linux", test))]
fn parse_portal_u32(raw: &str) -> Option<u32> {
    let trimmed = raw.trim().trim_matches(|c| matches!(c, '(' | ')' | ',' | '<' | '>' | ' ' | '\t' | '\n' | '\r'));
    trimmed.split_whitespace().last().and_then(parse_int_auto)
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct ThemeTokens {
    pub dark: bool,
    pub high_contrast: bool,
    pub title_bg: Color32,
    pub title_fg: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub focus_ring: Color32,
    pub ribbon_bg: Color32,
    pub ribbon_group_bg: Color32,
    pub ribbon_tab_active: Color32,
    pub panel_bg: Color32,
    pub workspace_bg: Color32,
    pub ruler_bg: Color32,
    pub ruler_tick: Color32,
    pub hairline: Color32,
    pub text: Color32,
    pub muted_text: Color32,
    pub disabled_text: Color32,
    pub status_bg: Color32,
    pub status_fg: Color32,
}

impl ThemeTokens {
    #[allow(dead_code)]
    pub fn for_theme(theme: AppTheme) -> Self {
        Self::for_choice(theme, HighContrastPreference::Off)
    }

    pub fn for_choice(theme: AppTheme, contrast: HighContrastPreference) -> Self {
        match contrast {
            HighContrastPreference::Dark => return Self::high_contrast_dark(),
            HighContrastPreference::Light => return Self::high_contrast_light(),
            HighContrastPreference::Off => {}
        }
        match theme {
            AppTheme::PubcraftTeal => {
                let text = Color32::from_rgb(38, 38, 38);
                let accent = Color32::from_rgb(7, 117, 104);
                Self {
                    dark: false,
                    high_contrast: false,
                    title_bg: accent,
                    title_fg: Color32::WHITE,
                    accent,
                    accent_fg: Color32::WHITE,
                    accent_hover: Color32::from_rgb(12, 138, 122),
                    accent_soft: Color32::from_rgb(209, 232, 229),
                    focus_ring: accent,
                    ribbon_bg: Color32::from_rgb(243, 243, 243),
                    ribbon_group_bg: Color32::from_rgb(243, 243, 243),
                    ribbon_tab_active: Color32::from_rgb(243, 243, 243),
                    panel_bg: Color32::from_rgb(230, 230, 230),
                    workspace_bg: Color32::from_rgb(240, 240, 240),
                    ruler_bg: Color32::from_rgb(255, 255, 255),
                    ruler_tick: Color32::from_rgb(102, 102, 102),
                    hairline: Color32::from_rgb(212, 212, 212),
                    text,
                    muted_text: Color32::from_rgb(102, 102, 102),
                    disabled_text: text.gamma_multiply(0.35),
                    status_bg: Color32::from_rgb(240, 240, 240),
                    status_fg: Color32::from_rgb(51, 51, 51),
                }
            }
            AppTheme::ClassicGray => {
                let text = Color32::from_rgb(30, 30, 32);
                let accent = Color32::from_rgb(0, 120, 212);
                Self {
                    dark: false,
                    high_contrast: false,
                    title_bg: Color32::from_rgb(64, 68, 74),
                    title_fg: Color32::WHITE,
                    accent,
                    accent_fg: Color32::WHITE,
                    accent_hover: Color32::from_rgb(24, 138, 226),
                    accent_soft: Color32::from_rgb(222, 236, 249),
                    focus_ring: accent,
                    ribbon_bg: Color32::from_rgb(240, 240, 240),
                    ribbon_group_bg: Color32::from_rgb(248, 248, 248),
                    ribbon_tab_active: Color32::from_rgb(240, 240, 240),
                    panel_bg: Color32::from_rgb(246, 246, 246),
                    workspace_bg: Color32::from_rgb(218, 220, 224),
                    ruler_bg: Color32::from_rgb(242, 242, 242),
                    ruler_tick: Color32::from_rgb(100, 104, 110),
                    hairline: Color32::from_rgb(206, 208, 212),
                    text,
                    muted_text: Color32::from_rgb(106, 108, 112),
                    disabled_text: text.gamma_multiply(0.35),
                    status_bg: Color32::from_rgb(232, 234, 236),
                    status_fg: Color32::from_rgb(34, 34, 36),
                }
            }
            AppTheme::DarkStudio => {
                let text = Color32::from_rgb(236, 238, 240);
                let accent = Color32::from_rgb(22, 158, 142);
                Self {
                    dark: true,
                    high_contrast: false,
                    title_bg: Color32::from_rgb(24, 58, 54),
                    title_fg: Color32::from_rgb(240, 246, 245),
                    accent,
                    accent_fg: Color32::WHITE,
                    accent_hover: Color32::from_rgb(32, 180, 162),
                    accent_soft: Color32::from_rgb(24, 72, 66),
                    focus_ring: accent,
                    ribbon_bg: Color32::from_rgb(40, 42, 46),
                    ribbon_group_bg: Color32::from_rgb(48, 50, 55),
                    ribbon_tab_active: Color32::from_rgb(40, 42, 46),
                    panel_bg: Color32::from_rgb(34, 36, 40),
                    workspace_bg: Color32::from_rgb(24, 26, 29),
                    ruler_bg: Color32::from_rgb(38, 40, 44),
                    ruler_tick: Color32::from_rgb(160, 166, 174),
                    hairline: Color32::from_rgb(64, 68, 74),
                    text,
                    muted_text: Color32::from_rgb(164, 168, 174),
                    disabled_text: text.gamma_multiply(0.35),
                    status_bg: Color32::from_rgb(24, 58, 54),
                    status_fg: Color32::from_rgb(240, 246, 245),
                }
            }
        }
    }

    pub fn high_contrast_dark() -> Self {
        Self {
            dark: true,
            high_contrast: true,
            title_bg: Color32::BLACK,
            title_fg: Color32::WHITE,
            accent: Color32::from_rgb(26, 235, 255),
            accent_fg: Color32::BLACK,
            accent_hover: Color32::from_rgb(102, 243, 255),
            accent_soft: Color32::from_rgb(0, 51, 64),
            focus_ring: Color32::from_rgb(255, 255, 0),
            ribbon_bg: Color32::BLACK,
            ribbon_group_bg: Color32::from_rgb(10, 10, 10),
            ribbon_tab_active: Color32::BLACK,
            panel_bg: Color32::BLACK,
            workspace_bg: Color32::BLACK,
            ruler_bg: Color32::BLACK,
            ruler_tick: Color32::WHITE,
            hairline: Color32::from_rgb(212, 212, 212),
            text: Color32::WHITE,
            muted_text: Color32::from_rgb(216, 216, 216),
            disabled_text: Color32::from_rgb(180, 180, 180),
            status_bg: Color32::BLACK,
            status_fg: Color32::WHITE,
        }
    }

    pub fn high_contrast_light() -> Self {
        Self {
            dark: false,
            high_contrast: true,
            title_bg: Color32::BLACK,
            title_fg: Color32::WHITE,
            accent: Color32::from_rgb(0, 51, 153),
            accent_fg: Color32::WHITE,
            accent_hover: Color32::from_rgb(0, 34, 102),
            accent_soft: Color32::from_rgb(220, 235, 255),
            focus_ring: Color32::from_rgb(122, 0, 153),
            ribbon_bg: Color32::WHITE,
            ribbon_group_bg: Color32::from_rgb(245, 245, 245),
            ribbon_tab_active: Color32::WHITE,
            panel_bg: Color32::WHITE,
            workspace_bg: Color32::from_rgb(240, 240, 240),
            ruler_bg: Color32::WHITE,
            ruler_tick: Color32::BLACK,
            hairline: Color32::from_rgb(26, 26, 26),
            text: Color32::BLACK,
            muted_text: Color32::from_rgb(51, 51, 51),
            disabled_text: Color32::from_rgb(76, 76, 76),
            status_bg: Color32::WHITE,
            status_fg: Color32::BLACK,
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context) {
        let mut visuals = if self.dark { Visuals::dark() } else { Visuals::light() };
        visuals.panel_fill = self.panel_bg;
        visuals.window_fill = self.panel_bg;
        visuals.extreme_bg_color = self.workspace_bg;
        visuals.faint_bg_color = self.ribbon_group_bg;
        visuals.window_stroke = Stroke::new(if self.high_contrast { 1.5 } else { 1.0 }, self.hairline);
        visuals.selection.bg_fill = self.accent_soft;
        visuals.selection.stroke = Stroke::new(if self.high_contrast { 2.0 } else { 1.5 }, self.accent);

        let palette = WidgetPalette {
            noninteractive: self.panel_bg,
            inactive: if self.high_contrast {
                if self.dark { Color32::from_rgb(12, 12, 12) } else { Color32::from_rgb(245, 245, 245) }
            } else if self.dark {
                Color32::from_rgb(54, 57, 63)
            } else {
                Color32::from_rgb(236, 236, 236)
            },
            hovered: if self.high_contrast {
                self.accent_soft
            } else if self.dark {
                Color32::from_rgb(68, 72, 79)
            } else {
                Color32::from_rgb(222, 232, 230)
            },
            active: self.accent_soft,
            open: self.accent_soft,
        };
        palette.apply_to(&mut visuals.widgets, CornerRadius::same(4), Stroke::new(1.0, self.text));
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text);
        if self.high_contrast {
            visuals.weak_text_color = Some(self.muted_text);
            visuals.hyperlink_color = self.accent;
            visuals.warn_fg_color = if self.dark { Color32::from_rgb(255, 220, 60) } else { Color32::from_rgb(138, 66, 0) };
            visuals.error_fg_color = if self.dark { Color32::from_rgb(255, 130, 130) } else { Color32::from_rgb(168, 0, 0) };
            visuals.code_bg_color = self.ribbon_group_bg;
            visuals.text_cursor.stroke = Stroke::new(2.0, self.focus_ring);
            visuals.disabled_alpha = 0.70;
            visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.hairline);
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.5, self.hairline);
            visuals.widgets.hovered.bg_stroke = Stroke::new(2.0, self.accent);
            visuals.widgets.active.bg_stroke = Stroke::new(2.5, self.focus_ring);
            visuals.widgets.open.bg_stroke = Stroke::new(2.0, self.accent);
        } else {
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.hairline);
            visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent);
            visuals.widgets.active.bg_stroke = Stroke::new(1.5, self.accent);
        }
        ctx.set_visuals(visuals);
    }

    pub fn icon_button_style(&self) -> IconButtonStyle {
        let edge = if self.high_contrast { 1.5 } else { 1.0 };
        let sel_edge = if self.high_contrast { 2.0 } else { 1.25 };
        let focus_edge = if self.high_contrast { 2.0 } else { 1.0 };
        IconButtonStyle {
            normal: ButtonVisuals { fill: Color32::TRANSPARENT, stroke: Stroke::NONE, icon: self.text },
            hovered: ButtonVisuals { fill: self.accent_soft, stroke: Stroke::new(edge, self.accent), icon: self.text },
            pressed: Some(ButtonVisuals { fill: self.accent, stroke: Stroke::new(edge, self.accent), icon: self.accent_fg }),
            selected: ButtonVisuals { fill: self.accent_soft, stroke: Stroke::new(sel_edge, self.accent), icon: self.accent },
            corner_radius: CornerRadius::same(4),
            focus_stroke: Stroke::new(focus_edge, self.focus_ring),
        }
    }

    #[allow(dead_code)]
    pub fn chrome_style(&self) -> ChromeStyle {
        ChromeStyle {
            background: self.panel_bg,
            stroke: Stroke::new(if self.high_contrast { 1.5 } else { 1.0 }, self.hairline),
            title_background: self.ribbon_bg,
            text: self.text,
            weak_text: self.muted_text,
            accent: self.accent,
            active_background: self.accent_soft,
            font: FontId::proportional(12.0),
            right_to_left: false,
        }
    }

    #[allow(dead_code)]
    pub fn resize_handle_style(&self) -> ResizeHandleStyle {
        ResizeHandleStyle { hovered: self.accent, dragged: self.accent_hover, focused: self.focus_ring }
    }

    pub fn menu_bar_style(&self, style: &egui::Style) -> BarStyle {
        let mut bar = BarStyle::from_style(style);
        bar.title_color = self.title_fg;
        bar.title_padding = egui::vec2(8.0, 4.0);
        bar
    }
}

/// The interface font has no arrows, which the names of keys use. Liberation Sans, bundled for
/// the page, has them. A Mac's names need more, and bring them along.
pub fn add_symbols(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, data: egui::FontData| {
        fonts.font_data.insert(name.to_owned(), std::sync::Arc::new(data));
        fonts.families.values_mut().for_each(|list| list.push(name.to_owned()));
    };
    if let Some(f) = pubcraft_fonts::CRAFT_FONTS.iter().find(|f| f.family == "Liberation Sans") {
        add("arrows", egui::FontData::from_static(f.bytes));
    }
    if cfg!(target_os = "macos")
        && let Ok(bytes) = std::fs::read("/System/Library/Fonts/Apple Symbols.ttf")
    {
        add("keys", egui::FontData::from_owned(bytes));
    }
    let lang = crate::lang::now();
    if matches!(lang, "ja" | "zh") {
        // Their letters come from the fonts of the computer, in the shapes that language has.
        UiFonts::new(&I18nScripts).ui_language(lang).install(ctx);
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    #[test]
    fn desktop_preference_accepts_a_live_scale_update() {
        let ctx = egui::Context::default();
        let mut watcher = super::SystemPreference::new(100, || 150);
        watcher.was_focused = false;
        assert_eq!(watcher.poll(&ctx, true), 100);
        let next = watcher.rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        watcher.tx.send(next).unwrap();
        assert_eq!(watcher.poll(&ctx, true), 150);
    }

    #[test]
    fn windows_text_size_is_read_as_a_percent() {
        assert_eq!(super::windows_text_scale("\n    TextScaleFactor    REG_DWORD    0x96\n"), Some(150));
        assert_eq!(super::windows_text_scale("TextScaleFactor    REG_SZ    0x96"), None);
        assert_eq!(super::windows_text_scale(""), None);
    }

    use super::*;

    #[test]
    fn the_names_of_keys_can_be_shown() {
        let ctx = egui::Context::default();
        add_symbols(&ctx);
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let font = egui::FontId::proportional(12.0);
        let arrows = "\u{2190}\u{2191}\u{2192}\u{2193}\u{2212}";
        let mac = "\u{21e7}\u{2303}\u{2318}\u{2325}\u{232b}\u{2326}\u{238b}\u{21e5}\u{21de}\u{21df}\u{2196}\u{2198}\u{21a9}\u{2324}";
        let needed = arrows.chars().chain(mac.chars().filter(|_| cfg!(target_os = "macos")));
        let missing: String = needed.filter(|c| !ctx.fonts_mut(|f| f.has_glyph(&font, *c))).collect();
        assert_eq!(missing, "");
    }

    #[test]
    fn windows_high_contrast_parser_handles_hex_decimal_and_light_dark() {
        let off_dec = "\r\nHKEY_CURRENT_USER\\Control Panel\\Accessibility\\HighContrast\r\n    Flags    REG_SZ    126\r\n";
        let off_hex = "HKEY_CURRENT_USER\\Control Panel\\Accessibility\\HighContrast\n    Flags    REG_DWORD    0x0000007e\n";
        assert_eq!(parse_windows_high_contrast(off_dec, None), HighContrastPreference::Off);
        assert_eq!(parse_windows_high_contrast(off_hex, None), HighContrastPreference::Off);

        let on_dec = "HKEY_CURRENT_USER\\Control Panel\\Accessibility\\HighContrast\n    Flags    REG_SZ    127\n";
        let on_hex = "HKEY_CURRENT_USER\\Control Panel\\Accessibility\\HighContrast\n    Flags    REG_DWORD    0x1\n";
        let dark_win = "HKEY_CURRENT_USER\\Control Panel\\Colors\n    Window    REG_SZ    0 0 0\n";
        let light_win = "HKEY_CURRENT_USER\\Control Panel\\Colors\n    Window    REG_SZ    255 255 255\n";

        assert_eq!(parse_windows_high_contrast(on_dec, Some(dark_win)), HighContrastPreference::Dark);
        assert_eq!(parse_windows_high_contrast(on_hex, Some(light_win)), HighContrastPreference::Light);
        assert_eq!(parse_windows_high_contrast(on_hex, None), HighContrastPreference::Dark);
        assert_eq!(parse_windows_high_contrast("", None), HighContrastPreference::Off);
    }

    #[test]
    fn macos_high_contrast_parser_handles_increase_contrast_and_style() {
        assert_eq!(parse_macos_high_contrast(None, None), HighContrastPreference::Off);
        assert_eq!(parse_macos_high_contrast(Some("0\n"), Some("Dark\n")), HighContrastPreference::Off);
        assert_eq!(parse_macos_high_contrast(Some("1\n"), None), HighContrastPreference::Light);
        assert_eq!(parse_macos_high_contrast(Some("true"), Some("Dark\n")), HighContrastPreference::Dark);
        assert_eq!(parse_macos_high_contrast(Some("YES"), Some("Light")), HighContrastPreference::Light);
    }

    #[test]
    fn linux_high_contrast_parser_handles_gtk_portal_and_gsettings() {
        assert_eq!(parse_linux_high_contrast(None, None, None, None, None), HighContrastPreference::Off);
        assert_eq!(parse_linux_high_contrast(Some("Adwaita"), Some("(<uint32 0>,)"), None, Some("false\n"), None), HighContrastPreference::Off);
        assert_eq!(parse_linux_high_contrast(Some("HighContrast"), None, None, None, None), HighContrastPreference::Light);
        assert_eq!(parse_linux_high_contrast(Some("HighContrastInverse"), None, None, None, None), HighContrastPreference::Dark);
        assert_eq!(parse_linux_high_contrast(Some("Adwaita:dark-HighContrast"), None, None, None, None), HighContrastPreference::Dark);
        assert_eq!(parse_linux_high_contrast(None, Some("(<uint32 1>,)"), Some("(<uint32 1>,)"), None, None), HighContrastPreference::Dark);
        assert_eq!(parse_linux_high_contrast(None, Some("(<uint32 1>,)"), Some("(<uint32 2>,)"), None, None), HighContrastPreference::Light);
        assert_eq!(parse_linux_high_contrast(None, None, None, Some("true\n"), Some("'prefer-dark'\n")), HighContrastPreference::Dark);
        assert_eq!(parse_linux_high_contrast(None, None, None, Some("true\n"), Some("'prefer-light'\n")), HighContrastPreference::Light);
    }

    fn blend_over(fg: Color32, bg: Color32) -> Color32 {
        let a = f32::from(fg.a()) / 255.0;
        let inv = 1.0 - a;
        let mix = |f: u8, b: u8| (f32::from(f) + f32::from(b) * inv).round().clamp(0.0, 255.0) as u8;
        Color32::from_rgb(mix(fg.r(), bg.r()), mix(fg.g(), bg.g()), mix(fg.b(), bg.b()))
    }

    #[test]
    fn high_contrast_tokens_and_visuals_meet_wcag_aaa_contrast() {
        for pref in [HighContrastPreference::Dark, HighContrastPreference::Light] {
            let tokens = ThemeTokens::for_choice(AppTheme::PubcraftTeal, pref);
            assert!(tokens.high_contrast);

            let ctx = egui::Context::default();
            tokens.apply_to_ctx(&ctx);
            let visuals = ctx.global_style().visuals.clone();

            // Primary chrome & panel text, borders, accents, disabled text, focus ring.
            assert!(contrast_ratio(tokens.title_fg, tokens.title_bg) >= 7.0, "{pref:?} title");
            assert!(contrast_ratio(tokens.text, tokens.panel_bg) >= 7.0, "{pref:?} panel text");
            assert!(contrast_ratio(tokens.muted_text, tokens.panel_bg) >= 7.0, "{pref:?} muted text");
            assert!(contrast_ratio(tokens.disabled_text, tokens.panel_bg) >= 7.0, "{pref:?} disabled text");
            assert!(contrast_ratio(tokens.hairline, tokens.panel_bg) >= 7.0, "{pref:?} hairline");
            assert!(contrast_ratio(tokens.text, tokens.ribbon_bg) >= 7.0, "{pref:?} ribbon text");
            assert!(contrast_ratio(tokens.text, tokens.ribbon_group_bg) >= 7.0, "{pref:?} ribbon group text");
            assert!(contrast_ratio(tokens.status_fg, tokens.status_bg) >= 7.0, "{pref:?} status");
            assert!(contrast_ratio(tokens.ruler_tick, tokens.ruler_bg) >= 7.0, "{pref:?} ruler");
            assert!(contrast_ratio(tokens.accent, tokens.panel_bg) >= 7.0, "{pref:?} accent on panel");
            assert!(contrast_ratio(tokens.accent, tokens.accent_soft) >= 7.0, "{pref:?} accent on accent_soft");
            assert!(contrast_ratio(tokens.text, tokens.accent_soft) >= 7.0, "{pref:?} text on accent_soft");
            assert!(contrast_ratio(tokens.accent_fg, tokens.accent) >= 7.0, "{pref:?} accent_fg on accent");
            assert!(contrast_ratio(tokens.focus_ring, tokens.panel_bg) >= 7.0, "{pref:?} focus on panel");
            assert!(contrast_ratio(tokens.focus_ring, tokens.accent_soft) >= 7.0, "{pref:?} focus on accent_soft");

            // Widget states: noninteractive, inactive, hovered, active/focused, open, selected, disabled.
            for (name, w) in [
                ("noninteractive", &visuals.widgets.noninteractive),
                ("inactive", &visuals.widgets.inactive),
                ("hovered", &visuals.widgets.hovered),
                ("active", &visuals.widgets.active),
                ("open", &visuals.widgets.open),
            ] {
                assert!(contrast_ratio(w.fg_stroke.color, w.bg_fill) >= 7.0, "{pref:?} {name} fg/bg");
                assert!(contrast_ratio(w.bg_stroke.color, visuals.panel_fill) >= 7.0, "{pref:?} {name} border");
            }
            assert!(contrast_ratio(visuals.selection.stroke.color, visuals.selection.bg_fill) >= 7.0, "{pref:?} selection");
            let disabled = blend_over(visuals.disable(visuals.widgets.inactive.fg_stroke.color), visuals.widgets.inactive.bg_fill);
            assert!(contrast_ratio(disabled, visuals.widgets.inactive.bg_fill) >= 7.0, "{pref:?} egui disabled");

            // Icon buttons across all states.
            let icon = tokens.icon_button_style();
            assert!(contrast_ratio(icon.normal.icon, tokens.ribbon_bg) >= 7.0);
            assert!(contrast_ratio(icon.hovered.icon, icon.hovered.fill) >= 7.0);
            assert!(contrast_ratio(icon.hovered.stroke.color, tokens.ribbon_bg) >= 7.0);
            let pressed = icon.pressed.expect("pressed style");
            assert!(contrast_ratio(pressed.icon, pressed.fill) >= 7.0);
            assert!(contrast_ratio(icon.selected.icon, icon.selected.fill) >= 7.0);
            assert!(contrast_ratio(icon.selected.stroke.color, tokens.ribbon_bg) >= 7.0);
            assert!(contrast_ratio(icon.focus_stroke.color, tokens.ribbon_bg) >= 7.0);
        }
    }

    #[test]
    fn high_contrast_selection_and_focus_are_visually_distinct() {
        for pref in [HighContrastPreference::Dark, HighContrastPreference::Light] {
            let tokens = ThemeTokens::for_choice(AppTheme::PubcraftTeal, pref);
            let ctx = egui::Context::default();
            tokens.apply_to_ctx(&ctx);
            let visuals = ctx.global_style().visuals.clone();

            assert_ne!(tokens.focus_ring, tokens.accent);
            assert_ne!(visuals.selection.bg_fill, visuals.panel_fill);
            assert_ne!(visuals.widgets.active.bg_stroke.color, visuals.widgets.inactive.bg_stroke.color);
            assert_ne!(visuals.widgets.active.bg_stroke.color, visuals.widgets.hovered.bg_stroke.color);
            assert!(visuals.widgets.active.bg_stroke.width > visuals.widgets.inactive.bg_stroke.width);
            assert!(tokens.icon_button_style().focus_stroke.width >= 2.0);
        }
    }

    #[test]
    fn high_contrast_mode_leaves_publication_scene_untouched() {
        use pubcraft_core::model::{Publication, TemplateKind};
        use pubcraft_core::raster::{Target, render};
        use pubcraft_core::render::{RenderOptions, Renderer};

        let doc = Publication::from_template(TemplateKind::Newsletter);
        let [pw, ph] = doc.page_dims_pt();
        let target = Target { region: [0.0, 0.0, pw, ph], scale: 0.5, paper: Some([255; 4]), clip_to_page: true };

        let render_with = |contrast: HighContrastPreference| {
            let ctx = egui::Context::default();
            ThemeTokens::for_choice(AppTheme::PubcraftTeal, contrast).apply_to_ctx(&ctx);
            let scene = Renderer::new(&doc, RenderOptions { on_screen: true, ..Default::default() }).page(0);
            let img = render(&scene, &target).expect("render page");
            (format!("{scene:?}"), img.data().to_vec())
        };

        let (normal_scene, normal_pixels) = render_with(HighContrastPreference::Off);
        let (hc_dark_scene, hc_dark_pixels) = render_with(HighContrastPreference::Dark);
        let (hc_light_scene, hc_light_pixels) = render_with(HighContrastPreference::Light);

        assert_eq!(normal_scene, hc_dark_scene);
        assert_eq!(normal_scene, hc_light_scene);
        assert_eq!(normal_pixels, hc_dark_pixels);
        assert_eq!(normal_pixels, hc_light_pixels);
    }
}
