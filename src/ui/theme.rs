use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, Visuals,
};

use crate::config::theme::{AccentSource, NavStyle, SubTabsStyle, load_theme_spec, parse_hex_rgba};
use crate::config::{LauncherTheme, ThemeMode};

pub const TABLER_FONT_NAME: &str = "tabler-icons";
pub const WOW_FONT_NAME: &str = "Goodmountain";
pub const MONO_FONT_NAME: &str = "JetBrains Mono";

pub mod icons {
    pub const ADD: &str = "\u{eb0b}";
    pub const WARNING: &str = "\u{ea06}";
    pub const SEARCH: &str = "\u{eb1c}";
    pub const TRASH: &str = "\u{eb41}";
    pub const CLOSE: &str = "\u{eb55}";
    pub const MAXIMIZE: &str = "\u{eb2c}";
    pub const MINIMIZE: &str = "\u{eaf2}";
    pub const RESTORE: &str = "\u{ea7a}";
    pub const CLOUD_DOWNLOAD: &str = "\u{ea71}";
    pub const GEAR: &str = "\u{eb20}";
    pub const LINK_EXTERNAL: &str = "\u{ea99}";
    pub const REFRESH: &str = "\u{eb13}";
    pub const HELP_CIRCLE: &str = "\u{f91d}";
    pub const GIT_FORK: &str = "\u{eb8f}";
    pub const STAR: &str = "\u{eb2e}";
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        TABLER_FONT_NAME.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/tabler-icons.ttf"
        ))),
    );
    fonts.font_data.insert(
        WOW_FONT_NAME.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Goodmountain-Regular.otf"
        ))),
    );
    fonts.font_data.insert(
        MONO_FONT_NAME.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/JetBrainsMono-Regular.ttf"
        ))),
    );

    fonts
        .families
        .entry(FontFamily::Name(TABLER_FONT_NAME.into()))
        .or_default()
        .push(TABLER_FONT_NAME.to_owned());

    let first_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .and_then(|v| v.first().cloned())
        .unwrap_or_default();
    fonts
        .families
        .entry(FontFamily::Name(WOW_FONT_NAME.into()))
        .or_default()
        .extend([WOW_FONT_NAME.to_owned(), first_prop]);

    fonts
        .families
        .entry(FontFamily::Name(MONO_FONT_NAME.into()))
        .or_default()
        .push(MONO_FONT_NAME.to_owned());

    // Add tabler-icons as fallback so glyphs never render as boxes if used inline.
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push(TABLER_FONT_NAME.to_owned());

    ctx.set_fonts(fonts);
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub has_background: bool,
    pub heading_uses_accent: bool,
    pub borderless_icon_buttons: bool,
    pub nav_style: NavStyle,
    pub sub_tabs_style: SubTabsStyle,
    pub use_wow_font: bool,
    pub use_mono_font: bool,
    pub cta_border: Color32,
    pub cta_hover: Color32,
    pub canvas: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub elevated: Color32,
    pub divider: Color32,
    pub frame_border: Color32,
    pub card_border: Color32,
    pub window_border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    pub accent_text: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

fn rgba_f32_to_color32(r: f32, g: f32, b: f32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn hex_color(hex: &str) -> Color32 {
    let (r, g, b, a) = parse_hex_rgba(hex).unwrap_or((1.0, 0.0, 1.0, 1.0));
    rgba_f32_to_color32(r, g, b, a)
}

fn to_linear(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(c: Color32) -> f32 {
    0.2126 * to_linear(c.r()) + 0.7152 * to_linear(c.g()) + 0.0722 * to_linear(c.b())
}

fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn mix_rgb(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, a.a())
}

fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn apply_tint(base: Color32, tint: Option<Color32>, strength: f32) -> Color32 {
    match (tint, strength > 0.0) {
        (Some(c), true) => mix_rgb(base, c, strength),
        _ => base,
    }
}

fn on_accent_color(accent: Color32) -> Color32 {
    if relative_luminance(accent) > 0.179 {
        Color32::from_rgb(20, 20, 26)
    } else {
        Color32::WHITE
    }
}

fn contrast_accent_fg(accent: Color32, bg: Color32, is_dark: bool) -> Color32 {
    if contrast_ratio(accent, bg) >= 4.5 {
        return accent;
    }
    let target = if is_dark {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        let cand = mix_rgb(accent, target, mid);
        if contrast_ratio(cand, bg) >= 4.5 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    mix_rgb(accent, target, hi)
}

impl Palette {
    pub fn display_font_id(self, size: f32) -> FontId {
        if self.use_wow_font {
            FontId::new(size, FontFamily::Name(WOW_FONT_NAME.into()))
        } else {
            FontId::proportional(size)
        }
    }

    pub fn mono_font_id(self, size: f32) -> FontId {
        if self.use_mono_font {
            FontId::new(size, FontFamily::Name(MONO_FONT_NAME.into()))
        } else {
            FontId::proportional(size)
        }
    }

    pub fn tabler_font_id(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(TABLER_FONT_NAME.into()))
    }

    pub const fn heading_color(self) -> Color32 {
        if self.heading_uses_accent {
            self.accent_fg
        } else {
            self.text_primary
        }
    }

    pub fn resolve(
        launcher_theme: LauncherTheme,
        modern_theme_mode: ThemeMode,
        bg_accent: Option<(f32, f32, f32)>,
    ) -> Self {
        let spec = load_theme_spec(launcher_theme);
        let is_dark = match &spec.light {
            Some(_) => match modern_theme_mode {
                ThemeMode::Dark => true,
                ThemeMode::Light => false,
                ThemeMode::System => crate::platform::detect_system_dark(),
            },
            None => true,
        };
        let colors = if is_dark {
            &spec.dark
        } else {
            spec.light.as_ref().unwrap_or(&spec.dark)
        };
        let mono = hex_color(&colors.mono_accent);
        let accent = match spec.accent_source {
            AccentSource::Fixed => spec.fixed_accent.as_deref().map(hex_color).unwrap_or(mono),
            AccentSource::System => crate::platform::detect_system_accent()
                .map(|(r, g, b)| rgba_f32_to_color32(r, g, b, 1.0))
                .unwrap_or(mono),
        };
        let accent_text = on_accent_color(accent);
        let strength = spec.surface_tint_strength;
        let tint = if strength > 0.0 {
            bg_accent.map(|(r, g, b)| rgba_f32_to_color32(r, g, b, 1.0))
        } else {
            None
        };

        let canvas = apply_tint(hex_color(&colors.canvas), tint, strength);
        let panel = with_alpha(
            apply_tint(hex_color(&colors.panel), tint, strength),
            colors.panel_alpha,
        );
        let card = with_alpha(
            apply_tint(hex_color(&colors.card), tint, strength),
            colors.card_alpha,
        );
        let elevated = with_alpha(
            apply_tint(hex_color(&colors.elevated), tint, strength),
            colors.elevated_alpha,
        );

        Self {
            is_dark,
            has_background: spec.has_background,
            heading_uses_accent: spec.heading_uses_accent,
            borderless_icon_buttons: spec.borderless_icon_buttons,
            nav_style: spec.nav_style,
            sub_tabs_style: spec.sub_tabs_style,
            use_wow_font: spec.display_font == WOW_FONT_NAME,
            use_mono_font: spec.mono_font == MONO_FONT_NAME,
            cta_border: hex_color(&spec.cta_border),
            cta_hover: hex_color(&spec.cta_hover),
            canvas,
            panel,
            card,
            elevated,
            divider: apply_tint(hex_color(&colors.divider), tint, strength),
            frame_border: apply_tint(hex_color(&colors.frame_border), tint, strength),
            card_border: apply_tint(hex_color(&colors.card_border), tint, strength),
            window_border: apply_tint(hex_color(&colors.window_border), tint, strength),
            text_primary: hex_color(&colors.text_primary),
            text_secondary: hex_color(&colors.text_secondary),
            text_muted: hex_color(&colors.text_muted),
            accent,
            accent_fg: contrast_accent_fg(accent, card, is_dark),
            accent_text,
            warning: hex_color(&colors.warning),
            danger: hex_color(&colors.danger),
        }
    }

    pub fn apply_visuals(self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = self.panel;
        visuals.window_stroke = Stroke::new(1.0, self.window_border);
        visuals.window_corner_radius = CornerRadius::ZERO;
        visuals.extreme_bg_color = self.card;
        visuals.faint_bg_color = self.elevated;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = self.accent;
        visuals.selection.stroke = Stroke::new(1.0, self.accent_text);
        visuals.widgets.noninteractive.bg_fill = self.panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.divider);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::ZERO;

        visuals.widgets.inactive.bg_fill = self.card;
        visuals.widgets.inactive.weak_bg_fill = self.card;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.card_border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = CornerRadius::ZERO;

        visuals.widgets.hovered.bg_fill = self.elevated;
        visuals.widgets.hovered.weak_bg_fill = self.elevated;
        visuals.widgets.hovered.bg_stroke = Stroke::new(
            1.0,
            if self.has_background {
                self.accent_fg
            } else {
                self.divider
            },
        );
        visuals.widgets.hovered.fg_stroke = Stroke::new(
            1.0,
            if self.has_background {
                self.accent_fg
            } else {
                self.text_primary
            },
        );
        visuals.widgets.hovered.corner_radius = CornerRadius::ZERO;

        visuals.widgets.active.bg_fill = self.accent;
        visuals.widgets.active.weak_bg_fill = self.accent;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.accent_text);
        visuals.widgets.active.corner_radius = CornerRadius::ZERO;

        visuals.popup_shadow = Shadow::NONE;
        ctx.set_visuals(visuals);
    }

    pub fn panel_frame(self) -> egui::Frame {
        if self.has_background {
            egui::Frame::new()
                .fill(self.panel)
                .stroke(Stroke::new(1.0, self.frame_border))
                .corner_radius(CornerRadius::ZERO)
        } else {
            egui::Frame::new()
        }
    }

    pub fn modal_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.panel.to_opaque())
            .stroke(Stroke::new(1.0, self.window_border))
            .corner_radius(CornerRadius::ZERO)
    }

    pub fn grouped_card_frame(self) -> egui::Frame {
        if self.has_background {
            egui::Frame::new()
                .fill(self.card)
                .stroke(Stroke::new(1.0, self.card_border))
                .corner_radius(CornerRadius::ZERO)
        } else {
            egui::Frame::new()
        }
    }

    pub fn segmented_bar_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.panel)
            .stroke(Stroke::new(1.0, self.divider))
            .corner_radius(CornerRadius::ZERO)
            .inner_margin(egui::Margin::same(4))
    }
}
