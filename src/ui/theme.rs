use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, Visuals,
};

// Warcraft theme palette constants (previously assets/themes/warcraft.toml)
const SURFACE_TINT_STRENGTH: f32 = 0.10;
const ACCENT: Color32 = Color32::from_rgb(0xE2, 0x9F, 0x17);
const CTA_BORDER: Color32 = Color32::from_rgb(0xF6, 0xD8, 0x11);
const CTA_HOVER: Color32 = Color32::from_rgb(0xF1, 0xB8, 0x2A);
const CANVAS: Color32 = Color32::from_rgb(0x0E, 0x0C, 0x0B);
const PANEL: Color32 = Color32::from_rgb(0x14, 0x11, 0x0F);
const CARD: Color32 = Color32::from_rgb(0x1C, 0x18, 0x15);
const ELEVATED: Color32 = Color32::from_rgb(0x27, 0x22, 0x1D);
const PANEL_ALPHA: f32 = 0.78;
const CARD_ALPHA: f32 = 0.80;
const ELEVATED_ALPHA: f32 = 0.86;
const GOLD_BORDER_RGB: (u8, u8, u8) = (0xB7, 0x94, 0x43);
const DIVIDER_ALPHA: u8 = 0x2E;
const FRAME_BORDER_ALPHA: u8 = 0x47;
const CARD_BORDER_ALPHA: u8 = 0x29;
const WINDOW_BORDER_ALPHA: u8 = 0x2E;
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF0, 0xEC, 0xE1);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xAD, 0xAB, 0xA8);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x7A, 0x78, 0x77);
const WARNING: Color32 = Color32::from_rgb(0xD6, 0xB2, 0x66);
const DANGER: Color32 = Color32::from_rgb(0xDB, 0x57, 0x57);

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

    pub fn resolve(bg_accent: Option<(f32, f32, f32)>) -> Self {
        let is_dark = true;
        let accent = ACCENT;
        let accent_text = on_accent_color(accent);
        let strength = SURFACE_TINT_STRENGTH;
        let tint = bg_accent.map(|(r, g, b)| rgba_f32_to_color32(r, g, b, 1.0));

        let canvas = apply_tint(CANVAS, tint, strength);
        let panel = with_alpha(apply_tint(PANEL, tint, strength), PANEL_ALPHA);
        let card = with_alpha(apply_tint(CARD, tint, strength), CARD_ALPHA);
        let elevated = with_alpha(apply_tint(ELEVATED, tint, strength), ELEVATED_ALPHA);

        let (br, bg, bb) = GOLD_BORDER_RGB;
        let divider = Color32::from_rgba_unmultiplied(br, bg, bb, DIVIDER_ALPHA);
        let frame_border = Color32::from_rgba_unmultiplied(br, bg, bb, FRAME_BORDER_ALPHA);
        let card_border = Color32::from_rgba_unmultiplied(br, bg, bb, CARD_BORDER_ALPHA);
        let window_border = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, WINDOW_BORDER_ALPHA);

        Self {
            is_dark,
            has_background: true,
            heading_uses_accent: true,
            borderless_icon_buttons: true,
            use_wow_font: true,
            use_mono_font: true,
            cta_border: CTA_BORDER,
            cta_hover: CTA_HOVER,
            canvas,
            panel,
            card,
            elevated,
            divider: apply_tint(divider, tint, strength),
            frame_border: apply_tint(frame_border, tint, strength),
            card_border: apply_tint(card_border, tint, strength),
            window_border: apply_tint(window_border, tint, strength),
            text_primary: TEXT_PRIMARY,
            text_secondary: TEXT_SECONDARY,
            text_muted: TEXT_MUTED,
            accent,
            accent_fg: contrast_accent_fg(accent, card, is_dark),
            accent_text,
            warning: WARNING,
            danger: DANGER,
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
