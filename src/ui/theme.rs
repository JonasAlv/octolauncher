use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, Visuals,
};

const SURFACE_TINT_STRENGTH: f32 = 0.10;
const ACCENT: Color32 = Color32::from_rgb(0xE2, 0x9F, 0x17);
const CTA_BORDER: Color32 = Color32::from_rgb(0xF6, 0xD8, 0x11);
const CTA_HOVER: Color32 = Color32::from_rgb(0xF1, 0xB8, 0x2A);
const CARD: Color32 = Color32::from_rgb(0x1C, 0x18, 0x15);
const ELEVATED: Color32 = Color32::from_rgb(0x27, 0x22, 0x1D);
const CARD_ALPHA: f32 = 0.80;
const ELEVATED_ALPHA: f32 = 0.86;
const GOLD_BORDER_RGB: (u8, u8, u8) = (0xB7, 0x94, 0x43);
const DIVIDER_ALPHA: u8 = 0x3D;
const CARD_BORDER_ALPHA: u8 = 0x5A;
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF0, 0xEC, 0xE1);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xAD, 0xAB, 0xA8);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x7A, 0x78, 0x77);
const WARNING: Color32 = Color32::from_rgb(0xD6, 0xB2, 0x66);
const DANGER: Color32 = Color32::from_rgb(0xDB, 0x57, 0x57);

pub const FONT_MICRO: f32 = 11.0;
pub const FONT_CAPTION: f32 = 12.0;
pub const FONT_BODY: f32 = 13.0;
pub const FONT_HEADING: f32 = 14.0;
pub const FONT_NAV_TAB: f32 = 18.0;
pub const FONT_SECTION: f32 = 16.0;
pub const FONT_CTA: f32 = 17.0;
pub const FONT_MODAL_TITLE: f32 = 19.0;
pub const ICON_XS: f32 = 12.0;
pub const ICON_SM: f32 = 13.0;
pub const ICON_MD: f32 = 14.0;
pub const ICON_LG: f32 = 15.0;
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const DEFAULT_WINDOW_WIDTH: f32 = 1000.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 700.0;
pub const RESIZE_EDGE: f32 = 8.0;
pub const INPUT_NUMERIC_WIDTH: f32 = 80.0;
pub const NAV_UNDERLINE_WIDTH: f32 = 28.0;
pub const NAV_UNDERLINE_HEIGHT: f32 = 2.0;
pub const HEADER_HEIGHT: f32 = 44.0;
pub const FOOTER_HEIGHT: f32 = 78.0;
pub const FORGED_OUTER: Color32 = Color32::from_rgb(0x6B, 0x67, 0x5E);
pub const PANEL_SURFACE: Color32 = Color32::from_rgb(0x16, 0x11, 0x0E);
pub const FORGED_OUTER_SUBTLE: Color32 = Color32::from_rgb(0x5B, 0x56, 0x4E);
pub const FORGED_OUTER_HOVER: Color32 = Color32::from_rgb(0x8E, 0x86, 0x76);
pub const FORGED_OUTER_ACTIVE: Color32 = Color32::from_rgb(0x8C, 0x73, 0x3A);
pub const FORGED_GROOVE: Color32 = Color32::from_rgb(0x0F, 0x0C, 0x0A);
pub const FORGED_RIVET_FILL: Color32 = Color32::from_rgb(0x2B, 0x28, 0x24);
pub const FORGED_INNER_GOLD: Color32 = Color32::from_rgb(0x9E, 0x7B, 0x36);
pub const FORGED_INNER_BRONZE: Color32 = Color32::from_rgb(0x52, 0x45, 0x32);
pub const FORGED_INNER_DIM: Color32 = Color32::from_rgb(0x46, 0x3C, 0x2E);
pub const FORGED_INNER_HOVER: Color32 = Color32::from_rgb(0xC9, 0x94, 0x33);
pub const FORGED_INNER_BRIGHT: Color32 = Color32::from_rgb(0xE2, 0x9F, 0x17);
pub const BTN_IRON_TOP: Color32 = Color32::from_rgb(0x28, 0x20, 0x1A);
pub const BTN_IRON_BOT: Color32 = Color32::from_rgb(0x17, 0x12, 0x0E);
pub const BTN_IRON_HOVER_TOP: Color32 = Color32::from_rgb(0x36, 0x2A, 0x20);
pub const BTN_IRON_HOVER_BOT: Color32 = Color32::from_rgb(0x1E, 0x17, 0x11);
pub const BTN_IRON_ACTIVE_TOP: Color32 = Color32::from_rgb(0x1A, 0x14, 0x10);
pub const BTN_IRON_ACTIVE_BOT: Color32 = Color32::from_rgb(0x2A, 0x1E, 0x14);
pub const BTN_IRON_DISABLED_TOP: Color32 = Color32::from_rgb(0x1E, 0x1A, 0x17);
pub const BTN_IRON_DISABLED_BOT: Color32 = Color32::from_rgb(0x14, 0x11, 0x0F);
pub const BTN_IRON_DISABLED_INNER: Color32 = Color32::from_rgb(0x2E, 0x29, 0x24);
pub const CTA_BRONZE_TOP: Color32 = Color32::from_rgb(0x46, 0x23, 0x0E);
pub const CTA_BRONZE_MID: Color32 = Color32::from_rgb(0x78, 0x3B, 0x14);
pub const CTA_BRONZE_BOT: Color32 = Color32::from_rgb(0x29, 0x13, 0x07);
pub const CTA_BRONZE_HOVER_TOP: Color32 = Color32::from_rgb(0x61, 0x30, 0x12);
pub const CTA_BRONZE_HOVER_MID: Color32 = Color32::from_rgb(0xA6, 0x54, 0x1A);
pub const CTA_BRONZE_HOVER_BOT: Color32 = Color32::from_rgb(0x3D, 0x1D, 0x0A);
pub const CTA_BRONZE_HOVER_OUTER: Color32 = Color32::from_rgb(0x9E, 0x96, 0x82);
pub const CTA_BRONZE_ACTIVE_TOP: Color32 = Color32::from_rgb(0x2E, 0x16, 0x09);
pub const CTA_BRONZE_ACTIVE_MID: Color32 = Color32::from_rgb(0x5E, 0x2F, 0x10);
pub const CTA_BRONZE_ACTIVE_BOT: Color32 = Color32::from_rgb(0x3B, 0x1D, 0x0A);
pub const CTA_DISABLED_TOP: Color32 = Color32::from_rgb(0x2A, 0x26, 0x22);
pub const CTA_DISABLED_MID: Color32 = Color32::from_rgb(0x32, 0x2E, 0x29);
pub const CTA_DISABLED_BOT: Color32 = Color32::from_rgb(0x1E, 0x1B, 0x18);
pub const CTA_DISABLED_INNER: Color32 = Color32::from_rgb(0x3D, 0x38, 0x32);

pub const CODICON_FONT_NAME: &str = "codicon";
pub const WOW_FONT_NAME: &str = "Goodmountain";

pub mod icons {
    pub const ADD: &str = "\u{ea60}";
    pub const WARNING: &str = "\u{ea6c}";
    pub const SEARCH: &str = "\u{ea6d}";
    pub const TRASH: &str = "\u{ea81}";
    pub const CLOSE: &str = "\u{eab8}";
    pub const MAXIMIZE: &str = "\u{eab9}";
    pub const MINIMIZE: &str = "\u{eaba}";
    pub const RESTORE: &str = "\u{eabb}";
    pub const GEAR: &str = "\u{eb51}";
    pub const LINK_EXTERNAL: &str = "\u{eb14}";
    pub const REFRESH: &str = "\u{eb37}";
    pub const GIT_FORK: &str = "\u{ea84}";
    pub const STAR: &str = "\u{ea6a}";
    pub const CHEVRON_DOWN: &str = "\u{eab4}";
    pub const CHEVRON_RIGHT: &str = "\u{eab6}";
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        CODICON_FONT_NAME.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/codicon.ttf"
        ))),
    );
    fonts.font_data.insert(
        WOW_FONT_NAME.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Goodmountain-Regular.otf"
        ))),
    );

    fonts
        .families
        .entry(FontFamily::Name(CODICON_FONT_NAME.into()))
        .or_default()
        .push(CODICON_FONT_NAME.to_owned());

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

    ctx.set_fonts(fonts);
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub cta_border: Color32,
    pub cta_hover: Color32,
    pub card: Color32,
    pub elevated: Color32,
    pub divider: Color32,
    pub card_border: Color32,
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

fn contrast_accent_fg(accent: Color32, bg: Color32) -> Color32 {
    if contrast_ratio(accent, bg) >= 4.5 {
        return accent;
    }
    let target = Color32::WHITE;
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
        FontId::new(size, FontFamily::Name(WOW_FONT_NAME.into()))
    }

    pub fn mono_font_id(self, size: f32) -> FontId {
        FontId::monospace(size)
    }

    pub fn icon_font_id(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(CODICON_FONT_NAME.into()))
    }

    pub const fn heading_color(self) -> Color32 {
        self.accent_fg
    }

    pub fn resolve(bg_accent: Option<(f32, f32, f32)>) -> Self {
        let accent = ACCENT;
        let accent_text = on_accent_color(accent);
        let strength = SURFACE_TINT_STRENGTH;
        let tint = bg_accent.map(|(r, g, b)| rgba_f32_to_color32(r, g, b, 1.0));

        let card = with_alpha(apply_tint(CARD, tint, strength), CARD_ALPHA);
        let elevated = with_alpha(apply_tint(ELEVATED, tint, strength), ELEVATED_ALPHA);

        let (br, bg, bb) = GOLD_BORDER_RGB;
        let divider = Color32::from_rgba_unmultiplied(br, bg, bb, DIVIDER_ALPHA);
        let card_border = Color32::from_rgba_unmultiplied(br, bg, bb, CARD_BORDER_ALPHA);

        Self {
            cta_border: CTA_BORDER,
            cta_hover: CTA_HOVER,
            card,
            elevated,
            divider: apply_tint(divider, tint, strength),
            card_border: apply_tint(card_border, tint, strength),
            text_primary: TEXT_PRIMARY,
            text_secondary: TEXT_SECONDARY,
            text_muted: TEXT_MUTED,
            accent,
            accent_fg: contrast_accent_fg(accent, card),
            accent_text,
            warning: WARNING,
            danger: DANGER,
        }
    }

    pub fn apply_visuals(self, ctx: &egui::Context) {
        let mut visuals = Visuals::dark();
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = PANEL_SURFACE;
        visuals.window_stroke = Stroke::new(1.0, FORGED_OUTER_SUBTLE);
        visuals.window_corner_radius = CornerRadius::ZERO;
        visuals.menu_corner_radius = CornerRadius::ZERO;
        visuals.extreme_bg_color = PANEL_SURFACE;
        visuals.faint_bg_color = self.elevated;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = CTA_BRONZE_MID;
        visuals.selection.stroke = Stroke::new(1.0, FORGED_INNER_BRIGHT);
        visuals.widgets.noninteractive.bg_fill = PANEL_SURFACE;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.divider);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::ZERO;

        visuals.widgets.inactive.bg_fill = PANEL_SURFACE;
        visuals.widgets.inactive.weak_bg_fill = PANEL_SURFACE;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, FORGED_OUTER_SUBTLE);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = CornerRadius::ZERO;

        visuals.widgets.hovered.bg_fill = BTN_IRON_HOVER_TOP;
        visuals.widgets.hovered.weak_bg_fill = BTN_IRON_HOVER_TOP;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, FORGED_INNER_HOVER);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.accent_fg);
        visuals.widgets.hovered.corner_radius = CornerRadius::ZERO;

        visuals.widgets.open.bg_fill = BTN_IRON_ACTIVE_TOP;
        visuals.widgets.open.weak_bg_fill = BTN_IRON_ACTIVE_TOP;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, FORGED_INNER_GOLD);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0, self.accent_fg);
        visuals.widgets.open.corner_radius = CornerRadius::ZERO;

        visuals.widgets.active.bg_fill = CTA_BRONZE_ACTIVE_MID;
        visuals.widgets.active.weak_bg_fill = CTA_BRONZE_ACTIVE_MID;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, FORGED_INNER_BRIGHT);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.active.corner_radius = CornerRadius::ZERO;

        visuals.popup_shadow = Shadow::NONE;
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        ctx.set_theme(egui::Theme::Dark);
        ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
        ctx.set_visuals_of(egui::Theme::Light, visuals);
    }

    pub fn panel_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(
                PANEL_SURFACE.r(),
                PANEL_SURFACE.g(),
                PANEL_SURFACE.b(),
                238,
            ))
            .corner_radius(CornerRadius::ZERO)
    }

    pub fn modal_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(PANEL_SURFACE)
            .corner_radius(CornerRadius::ZERO)
    }

    pub fn grouped_card_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(
                PANEL_SURFACE.r(),
                PANEL_SURFACE.g(),
                PANEL_SURFACE.b(),
                242,
            ))
            .stroke(Stroke::new(1.0, FORGED_OUTER))
            .corner_radius(CornerRadius::ZERO)
    }

    pub fn segmented_bar_frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(PANEL_SURFACE)
            .stroke(Stroke::new(1.0, FORGED_OUTER_SUBTLE))
            .corner_radius(CornerRadius::ZERO)
            .inner_margin(egui::Margin::same(4))
    }
}
