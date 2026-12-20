use serde::Deserialize;

const WARCRAFT_TOML: &str = include_str!("../../assets/themes/warcraft.toml");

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
    pub surface_tint_strength: f32,
    pub fixed_accent: Option<String>,
    pub cta_border: String,
    pub cta_hover: String,
    pub display_font: String,
    pub mono_font: String,
    pub heading_uses_accent: bool,
    pub borderless_icon_buttons: bool,
    pub dark: ThemeColors,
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

pub fn load_embedded_theme() -> anyhow::Result<ThemeSpec> {
    let spec: ThemeSpec = toml::from_str(WARCRAFT_TOML)?;
    Ok(spec)
}

/// Loads the embedded Warcraft theme spec (dev-only built-in theme).
pub fn load_theme_spec() -> ThemeSpec {
    load_embedded_theme().unwrap_or_else(|e| {
        tracing::error!("Failed to parse embedded theme 'warcraft': {e}");
        // Should never happen — validated by unit tests.
        ThemeSpec {
            surface_tint_strength: 0.0,
            fixed_accent: Some("#E29F17".to_string()),
            cta_border: "#F6D811".to_string(),
            cta_hover: "#F1B82A".to_string(),
            display_font: "Goodmountain".to_string(),
            mono_font: "JetBrains Mono".to_string(),
            heading_uses_accent: true,
            borderless_icon_buttons: true,
            dark: ThemeColors {
                canvas: "#0E0C0B".to_string(),
                panel: "#14110F".to_string(),
                card: "#1C1815".to_string(),
                elevated: "#27221D".to_string(),
                panel_alpha: 0.78,
                card_alpha: 0.80,
                elevated_alpha: 0.86,
                divider: "#B794432E".to_string(),
                frame_border: "#B7944347".to_string(),
                card_border: "#B7944329".to_string(),
                window_border: "#FFFFFF2E".to_string(),
                text_primary: "#F0ECE1".to_string(),
                text_secondary: "#ADABA8".to_string(),
                text_muted: "#7A7877".to_string(),
                mono_accent: "#9E9EA3".to_string(),
                warning: "#D6B266".to_string(),
                danger: "#DB5757".to_string(),
            },
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_theme_parses_and_has_valid_hex_colors() -> anyhow::Result<()> {
        let spec = load_embedded_theme()?;
        if let Some(ref fixed) = spec.fixed_accent {
            assert!(
                parse_hex_rgba(fixed).is_some(),
                "invalid fixed_accent: {fixed}"
            );
        }
        assert!(parse_hex_rgba(&spec.cta_border).is_some());
        assert!(parse_hex_rgba(&spec.cta_hover).is_some());
        let colors = &spec.dark;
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
        Ok(())
    }
}
