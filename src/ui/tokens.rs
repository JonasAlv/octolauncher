//! Shared UI sizing, typography, spacing, and padding tokens.

use egui::Color32;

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
pub const FOOTER_HEIGHT: f32 = 54.0;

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
