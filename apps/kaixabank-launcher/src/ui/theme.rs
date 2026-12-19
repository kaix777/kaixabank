//! Visual theme tokens and `egui` style setup for Kaixabank Launcher.

use eframe::egui::{self, Color32, CornerRadius, FontId, Shadow, Stroke};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn egui_theme(self) -> egui::Theme {
        match self {
            Self::Dark => egui::Theme::Dark,
            Self::Light => egui::Theme::Light,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub canvas: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub card_elevated: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub accent: Color32,
    pub accent_bright: Color32,
    pub accent_soft: Color32,
    pub toggle_on: Color32,
    pub toggle_knob_on: Color32,
    pub toggle_knob_off: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub good: Color32,
    pub good_bg: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub bad: Color32,
    pub bad_bg: Color32,
    pub shadow: Color32,
    pub play_text: Color32,
}

impl Palette {
    pub const DARK: Self = Self {
        canvas: Color32::from_rgb(13, 15, 20),
        sidebar: Color32::from_rgb(16, 18, 23),
        card: Color32::from_rgb(20, 22, 27),
        card_elevated: Color32::from_rgb(25, 28, 34),
        control: Color32::from_rgb(29, 31, 36),
        control_hover: Color32::from_rgb(40, 42, 48),
        border: Color32::from_rgb(38, 40, 46),
        border_subtle: Color32::from_rgb(30, 32, 38),
        accent: Color32::from_rgb(56, 189, 248),
        accent_bright: Color32::from_rgb(103, 214, 255),
        accent_soft: Color32::from_rgb(18, 44, 58),
        toggle_on: Color32::from_rgb(243, 245, 249),
        toggle_knob_on: Color32::from_rgb(24, 25, 29),
        toggle_knob_off: Color32::from_rgb(125, 128, 136),
        text_primary: Color32::from_rgb(243, 245, 249),
        text_secondary: Color32::from_rgb(174, 177, 184),
        text_muted: Color32::from_rgb(116, 120, 130),
        good: Color32::from_rgb(34, 197, 94),
        good_bg: Color32::from_rgb(16, 48, 34),
        warn: Color32::from_rgb(245, 158, 11),
        warn_bg: Color32::from_rgb(56, 40, 16),
        bad: Color32::from_rgb(244, 114, 124),
        bad_bg: Color32::from_rgb(60, 24, 30),
        shadow: Color32::from_black_alpha(72),
        play_text: Color32::from_rgb(10, 14, 20),
    };

    pub const LIGHT: Self = Self {
        canvas: Color32::from_rgb(242, 243, 246),
        sidebar: Color32::from_rgb(248, 249, 251),
        card: Color32::from_rgb(254, 254, 255),
        card_elevated: Color32::from_rgb(255, 255, 255),
        control: Color32::from_rgb(234, 236, 240),
        control_hover: Color32::from_rgb(224, 227, 233),
        border: Color32::from_rgb(218, 221, 228),
        border_subtle: Color32::from_rgb(230, 232, 238),
        accent: Color32::from_rgb(14, 132, 199),
        accent_bright: Color32::from_rgb(2, 108, 168),
        accent_soft: Color32::from_rgb(224, 242, 254),
        toggle_on: Color32::from_rgb(28, 32, 42),
        toggle_knob_on: Color32::from_rgb(254, 254, 255),
        toggle_knob_off: Color32::from_rgb(254, 254, 255),
        text_primary: Color32::from_rgb(22, 24, 29),
        text_secondary: Color32::from_rgb(78, 82, 92),
        text_muted: Color32::from_rgb(126, 131, 142),
        good: Color32::from_rgb(20, 148, 92),
        good_bg: Color32::from_rgb(220, 247, 234),
        warn: Color32::from_rgb(196, 116, 8),
        warn_bg: Color32::from_rgb(254, 243, 218),
        bad: Color32::from_rgb(212, 58, 68),
        bad_bg: Color32::from_rgb(253, 232, 234),
        shadow: Color32::from_black_alpha(26),
        play_text: Color32::from_rgb(255, 255, 255),
    };

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::DARK,
            ThemeMode::Light => Self::LIGHT,
        }
    }

    pub fn card_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: self.shadow,
        }
    }

    pub fn dock_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 0,
            color: self.shadow,
        }
    }
}

#[inline]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}

#[inline]
pub fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

pub fn apply_palette(ctx: &egui::Context, mode: ThemeMode) {
    let pal = Palette::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    visuals.window_fill = pal.card;
    visuals.panel_fill = pal.canvas;
    visuals.extreme_bg_color = pal.control;
    visuals.faint_bg_color = pal.card_elevated;
    visuals.override_text_color = Some(pal.text_primary);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0, pal.border);
    visuals.window_shadow = pal.card_shadow();
    visuals.popup_shadow = pal.dock_shadow();

    let radius = CornerRadius::same(8);
    visuals.widgets.noninteractive.bg_fill = pal.card;
    visuals.widgets.noninteractive.weak_bg_fill = pal.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text_secondary);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = pal.control;
    visuals.widgets.inactive.weak_bg_fill = pal.control;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = pal.control_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.control_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.hovered.corner_radius = radius;

    visuals.widgets.active.bg_fill = pal.accent;
    visuals.widgets.active.weak_bg_fill = pal.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent_bright);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.play_text);
    visuals.widgets.active.corner_radius = radius;

    visuals.widgets.open.bg_fill = pal.control_hover;
    visuals.widgets.open.weak_bg_fill = pal.control_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, pal.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.open.corner_radius = radius;

    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, pal.accent_bright);

    let egui_theme = mode.egui_theme();
    ctx.set_theme(egui_theme);
    ctx.set_visuals_of(egui_theme, visuals);

    let mut style = (*ctx.style_of(egui_theme)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 26.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;
    style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Small, FontId::proportional(11.0));
    ctx.set_style_of(egui_theme, style);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_color_endpoints_and_midpoint() {
        let a = Color32::from_rgb(0, 100, 200);
        let b = Color32::from_rgb(100, 200, 0);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        assert_eq!(lerp_color(a, b, 0.5), Color32::from_rgb(50, 150, 100));
    }

    #[test]
    fn theme_mode_toggles_cleanly() {
        assert_eq!(ThemeMode::Dark.toggled(), ThemeMode::Light);
        assert_eq!(ThemeMode::Light.toggled(), ThemeMode::Dark);
    }
}
