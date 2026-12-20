use serde::Deserialize;

use crate::config::LauncherTheme;

const WARCRAFT_TOML: &str = include_str!("../../assets/themes/warcraft.toml");
const MODERN_SOLID_TOML: &str = include_str!("../../assets/themes/modern_solid.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentSource {
    Fixed,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavStyle {
    Underline,
    PillBar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubTabsStyle {
    Titles,
    PillBar,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ThemeColors {
    pub canvas: String,
    pub panel: String,
    pub card: String,
    pub elevated: String,
    pub panel_alpha: f32,
    pub card_alpha: f32,
    pub elevated_alpha: f32,
    pub divider: String,
    pub frame_border: String,
    pub card_border: String,
    pub window_border: String,
    pub text_primary: String,
    pub text_secondary: String,
    pub text_muted: String,
    pub mono_accent: String,
    pub warning: String,
    pub danger: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ThemeSpec {
    pub id: String,
    pub name: String,
    pub surface_tint_strength: f32,
    pub has_background: bool,
    pub accent_source: AccentSource,
    pub fixed_accent: Option<String>,
    pub cta_border: String,
    pub cta_hover: String,
    pub display_font: String,
    pub mono_font: String,
    pub heading_uses_accent: bool,
    pub borderless_icon_buttons: bool,
    pub nav_style: NavStyle,
    pub sub_tabs_style: SubTabsStyle,
    pub dark: ThemeColors,
    pub light: Option<ThemeColors>,
}

/// Parses `#RRGGBB` or `#RRGGBBAA` into normalized `(r, g, b, a)` floats.
pub fn parse_hex_rgba(hex: &str) -> Option<(f32, f32, f32, f32)> {
    let h = hex.trim().strip_prefix('#')?;
    match h.len() {
        6 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            Some((r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0))
        }
        8 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            let a = u8::from_str_radix(&h[6..8], 16).ok()?;
            Some((
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
                a as f32 / 255.0,
            ))
        }
        _ => None,
    }
}

pub fn load_embedded_theme(theme: LauncherTheme) -> anyhow::Result<ThemeSpec> {
    let raw = match theme {
        LauncherTheme::Warcraft => WARCRAFT_TOML,
        LauncherTheme::ModernSolid => MODERN_SOLID_TOML,
    };
    let spec: ThemeSpec = toml::from_str(raw)?;
    Ok(spec)
}

/// Loads an embedded theme spec (dev-only built-in themes).
pub fn load_theme_spec(theme: LauncherTheme) -> ThemeSpec {
    let id = match theme {
        LauncherTheme::Warcraft => "warcraft",
        LauncherTheme::ModernSolid => "modern_solid",
    };
    let spec = load_embedded_theme(theme).unwrap_or_else(|e| {
        tracing::error!("Failed to parse embedded theme '{id}': {e}");
        // Should never happen — validated by unit tests.
        ThemeSpec {
            id: id.to_string(),
            name: id.to_string(),
            surface_tint_strength: 0.0,
            has_background: false,
            accent_source: AccentSource::System,
            fixed_accent: None,
            cta_border: "#00000000".to_string(),
            cta_hover: "#00000000".to_string(),
            display_font: "system".to_string(),
            mono_font: "system".to_string(),
            heading_uses_accent: false,
            borderless_icon_buttons: false,
            nav_style: NavStyle::PillBar,
            sub_tabs_style: SubTabsStyle::PillBar,
            dark: ThemeColors {
                canvas: "#151516".to_string(),
                panel: "#1D1D1E".to_string(),
                card: "#262627".to_string(),
                elevated: "#313133".to_string(),
                panel_alpha: 1.0,
                card_alpha: 1.0,
                elevated_alpha: 1.0,
                divider: "#FFFFFF1F".to_string(),
                frame_border: "#FFFFFF1F".to_string(),
                card_border: "#FFFFFF1F".to_string(),
                window_border: "#FFFFFF2E".to_string(),
                text_primary: "#EDEDEF".to_string(),
                text_secondary: "#ABABB2".to_string(),
                text_muted: "#787880".to_string(),
                mono_accent: "#9E9EA3".to_string(),
                warning: "#D6B266".to_string(),
                danger: "#DB5757".to_string(),
            },
            light: None,
        }
    });
    tracing::debug!("Loaded theme '{}' ({})", spec.name, spec.id);
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_colors_valid(colors: &ThemeColors) {
        for hex in [
            &colors.canvas,
            &colors.panel,
            &colors.card,
            &colors.elevated,
            &colors.divider,
            &colors.frame_border,
            &colors.card_border,
            &colors.window_border,
            &colors.text_primary,
            &colors.text_secondary,
            &colors.text_muted,
            &colors.mono_accent,
            &colors.warning,
            &colors.danger,
        ] {
            assert!(parse_hex_rgba(hex).is_some(), "invalid hex color: {hex}");
        }
    }

    #[test]
    fn embedded_themes_parse_and_have_valid_hex_colors() -> anyhow::Result<()> {
        for theme in [LauncherTheme::Warcraft, LauncherTheme::ModernSolid] {
            let spec = load_embedded_theme(theme)?;
            if let Some(ref fixed) = spec.fixed_accent {
                assert!(
                    parse_hex_rgba(fixed).is_some(),
                    "invalid fixed_accent: {fixed}"
                );
            }
            assert!(parse_hex_rgba(&spec.cta_border).is_some());
            assert!(parse_hex_rgba(&spec.cta_hover).is_some());
            assert_colors_valid(&spec.dark);
            if let Some(ref light) = spec.light {
                assert_colors_valid(light);
            }
        }
        Ok(())
    }
}
