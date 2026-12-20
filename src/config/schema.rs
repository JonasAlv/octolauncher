use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LauncherTheme {
    #[default]
    Warcraft,
    ModernSolid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TrayIconStyle {
    Accent,
    #[default]
    Monochrome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LogoStyle {
    #[default]
    #[serde(alias = "skull", alias = "cthulhu", alias = "cthulhu_skull")]
    Silhouette,
    Octopus,
    Cute,
    Sticker,
}

impl LogoStyle {
    pub const ALL: &'static [Self] = &[Self::Silhouette, Self::Octopus, Self::Cute, Self::Sticker];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Octopus => "Octopus",
            Self::Silhouette => "Silhouette",
            Self::Cute => "Cute",
            Self::Sticker => "Sticker",
        }
    }
}

impl std::fmt::Display for LogoStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClientBranch {
    #[default]
    Classic112,
    Forever116,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ServerKind {
    #[default]
    Live,
    Ptr,
}

impl ServerKind {
    pub fn realm_list(self) -> &'static str {
        match self {
            Self::Live => crate::config::SERVER.endpoints.live_realmlist.as_str(),
            Self::Ptr => crate::config::SERVER.endpoints.ptr_realmlist.as_str(),
        }
    }

    pub fn patch_list(self) -> &'static str {
        crate::config::SERVER.endpoints.ptr_realmlist.as_str()
    }

    pub fn realm_name(self) -> &'static str {
        match self {
            Self::Live => "OctoWoW",
            Self::Ptr => "OctoWoW PTR",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ClientLocale {
    #[default]
    #[serde(rename = "enUS")]
    EnUS,
    #[serde(rename = "deDE")]
    DeDE,
    #[serde(rename = "zhCN")]
    ZhCN,
    #[serde(rename = "esES")]
    EsES,
    #[serde(rename = "ptBR")]
    PtBR,
    #[serde(rename = "ruRU")]
    RuRU,
    #[serde(rename = "koKR")]
    KoKR,
    #[serde(rename = "frFR")]
    FrFR,
}

impl ClientLocale {
    pub fn tag(self) -> &'static str {
        match self {
            Self::EnUS => "enUS",
            Self::DeDE => "deDE",
            Self::ZhCN => "zhCN",
            Self::EsES => "esES",
            Self::PtBR => "ptBR",
            Self::RuRU => "ruRU",
            Self::KoKR => "koKR",
            Self::FrFR => "frFR",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::EnUS => 0,
            Self::KoKR => 1,
            Self::FrFR => 2,
            Self::DeDE => 3,
            Self::ZhCN => 4,
            Self::RuRU => 5,
            Self::EsES => 6,
            Self::PtBR => 7,
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::EnUS,
        Self::DeDE,
        Self::ZhCN,
        Self::EsES,
        Self::PtBR,
        Self::RuRU,
        Self::KoKR,
        Self::FrFR,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigWtf {
    #[serde(default)]
    pub vanilla_fixes: bool,
    #[serde(default)]
    pub raid_visuals: bool,
    #[serde(default = "default_true")]
    pub large_address: bool,
    #[serde(default = "default_nameplate_range")]
    pub nameplate_range: f32,
    #[serde(default)]
    pub always_auto_loot: bool,
    #[serde(default = "default_fov")]
    pub field_of_view: f32,
    #[serde(default = "default_far_clip")]
    pub far_clip: f32,
    #[serde(default = "default_frill_distance")]
    pub frill_distance: f32,
    #[serde(default = "default_camera_distance")]
    pub camera_distance: f32,
    #[serde(default = "default_true")]
    pub sound_in_background: bool,
}

impl Default for ConfigWtf {
    fn default() -> Self {
        Self {
            vanilla_fixes: false,
            raid_visuals: false,
            large_address: true,
            nameplate_range: default_nameplate_range(),
            always_auto_loot: false,
            field_of_view: default_fov(),
            far_clip: default_far_clip(),
            frill_distance: default_frill_distance(),
            camera_distance: default_camera_distance(),
            sound_in_background: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModState {
    #[serde(default)]
    pub enabled: bool,
    pub installed_version: Option<String>,
    #[serde(default)]
    pub installed_files: Vec<String>,
    #[serde(default)]
    pub ignore_updates: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    #[serde(default)]
    pub server: ServerKind,
    #[serde(default)]
    pub client_branch: ClientBranch,
    pub client_dir: Option<String>,
    #[serde(default)]
    pub forever_dir: Option<String>,
    pub version: Option<String>,
    #[serde(default = "default_true")]
    pub clean_wdb: bool,
    #[serde(default)]
    pub locale: ClientLocale,
    #[serde(default)]
    pub config: ConfigWtf,
    #[serde(default)]
    pub mods: HashMap<String, ModState>,
    #[serde(default = "default_true")]
    pub use_proton: bool,
    pub proton_path: Option<String>,
    #[serde(default)]
    pub proton_wayland: bool,
    #[serde(default)]
    pub proton_wow64: bool,
    #[serde(default)]
    pub exit_on_launch: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray_on_play: bool,
    #[serde(default)]
    pub launcher_theme: LauncherTheme,
    #[serde(default)]
    pub modern_theme_mode: ThemeMode,
    #[serde(default)]
    pub tray_icon_style: TrayIconStyle,
    #[serde(default)]
    pub shortcut_icon_style: TrayIconStyle,
    #[serde(default)]
    pub logo_style: LogoStyle,
    #[serde(default)]
    pub background_artwork: Option<String>,
    #[serde(default)]
    pub software_rendering: bool,
    #[serde(default)]
    pub launch_args: String,
    #[serde(default = "default_true")]
    pub share_downloads: bool,
    #[serde(default)]
    pub use_torrent_download: bool,
    #[serde(default = "default_true")]
    pub use_octoloader: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        let mut mods = HashMap::new();
        for m in crate::core::catalogs::load_mods_catalog() {
            if m.default_enabled {
                mods.insert(
                    m.id,
                    ModState {
                        enabled: true,
                        ..Default::default()
                    },
                );
            }
        }
        Self {
            server: ServerKind::Live,
            client_branch: ClientBranch::Classic112,
            client_dir: None,
            forever_dir: None,
            version: None,
            clean_wdb: true,
            locale: ClientLocale::EnUS,
            config: ConfigWtf::default(),
            mods,
            use_proton: cfg!(target_os = "linux"),
            proton_path: None,
            proton_wayland: false,
            proton_wow64: false,
            exit_on_launch: false,
            minimize_to_tray_on_play: true,
            launcher_theme: LauncherTheme::Warcraft,
            modern_theme_mode: ThemeMode::Dark,
            tray_icon_style: TrayIconStyle::Monochrome,
            shortcut_icon_style: TrayIconStyle::Monochrome,
            logo_style: LogoStyle::Silhouette,
            background_artwork: None,
            software_rendering: false,
            launch_args: String::new(),
            share_downloads: true,
            use_torrent_download: false,
            use_octoloader: true,
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_nameplate_range() -> f32 {
    41.0
}
fn default_fov() -> f32 {
    110.0
}
fn default_far_clip() -> f32 {
    1500.0
}
fn default_frill_distance() -> f32 {
    70.0
}
fn default_camera_distance() -> f32 {
    50.0
}
