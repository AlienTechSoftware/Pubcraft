use craft_menu::BarStyle;
use craft_ui::buttons::{ButtonVisuals, IconButtonStyle};
use craft_ui::docking::chrome::ChromeStyle;
use craft_ui::fonts::{I18nScripts, UiFonts};
use craft_ui::layout::ResizeHandleStyle;
use craft_ui::theme::WidgetPalette;
use egui::{Color32, CornerRadius, FontId, Stroke, Visuals};
use serde::{Deserialize, Serialize};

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

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct ThemeTokens {
    pub dark: bool,
    pub title_bg: Color32,
    pub title_fg: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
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
    pub status_bg: Color32,
    pub status_fg: Color32,
}

impl ThemeTokens {
    pub fn for_theme(theme: AppTheme) -> Self {
        match theme {
            AppTheme::PubcraftTeal => Self {
                dark: false,
                title_bg: Color32::from_rgb(7, 117, 104),
                title_fg: Color32::WHITE,
                accent: Color32::from_rgb(7, 117, 104),
                accent_hover: Color32::from_rgb(12, 138, 122),
                accent_soft: Color32::from_rgb(209, 232, 229),
                ribbon_bg: Color32::from_rgb(243, 243, 243),
                ribbon_group_bg: Color32::from_rgb(243, 243, 243),
                ribbon_tab_active: Color32::from_rgb(243, 243, 243),
                panel_bg: Color32::from_rgb(230, 230, 230),
                workspace_bg: Color32::from_rgb(240, 240, 240),
                ruler_bg: Color32::from_rgb(255, 255, 255),
                ruler_tick: Color32::from_rgb(102, 102, 102),
                hairline: Color32::from_rgb(212, 212, 212),
                text: Color32::from_rgb(38, 38, 38),
                muted_text: Color32::from_rgb(102, 102, 102),
                status_bg: Color32::from_rgb(240, 240, 240),
                status_fg: Color32::from_rgb(51, 51, 51),
            },
            AppTheme::ClassicGray => Self {
                dark: false,
                title_bg: Color32::from_rgb(64, 68, 74),
                title_fg: Color32::WHITE,
                accent: Color32::from_rgb(0, 120, 212),
                accent_hover: Color32::from_rgb(24, 138, 226),
                accent_soft: Color32::from_rgb(222, 236, 249),
                ribbon_bg: Color32::from_rgb(240, 240, 240),
                ribbon_group_bg: Color32::from_rgb(248, 248, 248),
                ribbon_tab_active: Color32::from_rgb(240, 240, 240),
                panel_bg: Color32::from_rgb(246, 246, 246),
                workspace_bg: Color32::from_rgb(218, 220, 224),
                ruler_bg: Color32::from_rgb(242, 242, 242),
                ruler_tick: Color32::from_rgb(100, 104, 110),
                hairline: Color32::from_rgb(206, 208, 212),
                text: Color32::from_rgb(30, 30, 32),
                muted_text: Color32::from_rgb(106, 108, 112),
                status_bg: Color32::from_rgb(232, 234, 236),
                status_fg: Color32::from_rgb(34, 34, 36),
            },
            AppTheme::DarkStudio => Self {
                dark: true,
                title_bg: Color32::from_rgb(24, 58, 54),
                title_fg: Color32::from_rgb(240, 246, 245),
                accent: Color32::from_rgb(22, 158, 142),
                accent_hover: Color32::from_rgb(32, 180, 162),
                accent_soft: Color32::from_rgb(24, 72, 66),
                ribbon_bg: Color32::from_rgb(40, 42, 46),
                ribbon_group_bg: Color32::from_rgb(48, 50, 55),
                ribbon_tab_active: Color32::from_rgb(40, 42, 46),
                panel_bg: Color32::from_rgb(34, 36, 40),
                workspace_bg: Color32::from_rgb(24, 26, 29),
                ruler_bg: Color32::from_rgb(38, 40, 44),
                ruler_tick: Color32::from_rgb(160, 166, 174),
                hairline: Color32::from_rgb(64, 68, 74),
                text: Color32::from_rgb(236, 238, 240),
                muted_text: Color32::from_rgb(164, 168, 174),
                status_bg: Color32::from_rgb(24, 58, 54),
                status_fg: Color32::from_rgb(240, 246, 245),
            },
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context) {
        let mut visuals = if self.dark { Visuals::dark() } else { Visuals::light() };
        visuals.panel_fill = self.panel_bg;
        visuals.window_fill = self.panel_bg;
        visuals.extreme_bg_color = self.workspace_bg;
        visuals.faint_bg_color = self.ribbon_group_bg;
        visuals.window_stroke = Stroke::new(1.0, self.hairline);
        visuals.selection.bg_fill = self.accent_soft;
        visuals.selection.stroke = Stroke::new(1.5, self.accent);

        let palette = WidgetPalette {
            noninteractive: self.panel_bg,
            inactive: if self.dark { Color32::from_rgb(54, 57, 63) } else { Color32::from_rgb(236, 236, 236) },
            hovered: if self.dark { Color32::from_rgb(68, 72, 79) } else { Color32::from_rgb(222, 232, 230) },
            active: self.accent_soft,
            open: self.accent_soft,
        };
        palette.apply_to(&mut visuals.widgets, CornerRadius::same(4), Stroke::new(1.0, self.text));
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.hairline);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.bg_stroke = Stroke::new(1.5, self.accent);
        ctx.set_visuals(visuals);
    }

    pub fn icon_button_style(&self) -> IconButtonStyle {
        IconButtonStyle {
            normal: ButtonVisuals { fill: Color32::TRANSPARENT, stroke: Stroke::NONE, icon: self.text },
            hovered: ButtonVisuals { fill: self.accent_soft, stroke: Stroke::new(1.0, self.accent), icon: self.text },
            pressed: Some(ButtonVisuals { fill: self.accent, stroke: Stroke::new(1.0, self.accent), icon: Color32::WHITE }),
            selected: ButtonVisuals { fill: self.accent_soft, stroke: Stroke::new(1.25, self.accent), icon: self.accent },
            corner_radius: CornerRadius::same(4),
            focus_stroke: Stroke::new(1.0, self.accent),
        }
    }

    #[allow(dead_code)]
    pub fn chrome_style(&self) -> ChromeStyle {
        ChromeStyle {
            background: self.panel_bg,
            stroke: Stroke::new(1.0, self.hairline),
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
        ResizeHandleStyle { hovered: self.accent, dragged: self.accent_hover, focused: self.accent }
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
    fn the_names_of_keys_can_be_shown() {
        let ctx = egui::Context::default();
        super::add_symbols(&ctx);
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let font = egui::FontId::proportional(12.0);
        let arrows = "\u{2190}\u{2191}\u{2192}\u{2193}\u{2212}";
        let mac = "\u{21e7}\u{2303}\u{2318}\u{2325}\u{232b}\u{2326}\u{238b}\u{21e5}\u{21de}\u{21df}\u{2196}\u{2198}\u{21a9}\u{2324}";
        let needed = arrows.chars().chain(mac.chars().filter(|_| cfg!(target_os = "macos")));
        let missing: String = needed.filter(|c| !ctx.fonts_mut(|f| f.has_glyph(&font, *c))).collect();
        assert_eq!(missing, "");
    }
}
