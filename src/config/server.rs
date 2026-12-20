use std::sync::LazyLock;

use serde::Deserialize;

const SERVER_TOML: &str = include_str!("../../assets/server.toml");

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ServerEndpoints {
    pub base_url: String,
    pub live_realmlist: String,
    pub ptr_realmlist: String,
    pub announcements_forum: u8,
    pub patch_notes_forum: u8,
    pub addons_url: String,
    pub artworks_url: String,
    pub torrent_url: String,
    pub raid_visuals_url: String,
    pub hd_index_url: String,
    pub hd_readme_url: String,
    pub hd_manifest_url: String,
    pub hd_switch_zip_url: String,
    pub forever_feed_url: String,
}

impl Default for ServerEndpoints {
    fn default() -> Self {
        Self {
            base_url: "https://octowow.st".to_string(),
            live_realmlist: "play.octowow.st".to_string(),
            ptr_realmlist: "octowow.st".to_string(),
            announcements_forum: 2,
            patch_notes_forum: 4,
            addons_url: "https://octowow.st/api/addons.json".to_string(),
            artworks_url: "https://octowow.st/artworks".to_string(),
            torrent_url: "https://dl.octowow.st/download/client.torrent".to_string(),
            raid_visuals_url: "https://dl.octowow.st/client/latest/Data/patch-O.mpq".to_string(),
            hd_index_url: "https://pub-a854abaa40ad406a86b1fc6390dd259c.r2.dev/index.html".to_string(),
            hd_readme_url: "https://github.com/fmustafayaman/OctoWoW-HD-Switch#readme".to_string(),
            hd_manifest_url: "https://github.com/fmustafayaman/OctoWoW-HD-Switch/releases/latest/download/manifest-v3.json".to_string(),
            hd_switch_zip_url: "https://github.com/fmustafayaman/OctoWoW-HD-Switch/releases/download/v1.2.7/OctoWoW-HD-Switch-v1.2.7.zip".to_string(),
            forever_feed_url: "http://forever-dl.octowow.st:18081/forever/forever.json".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ServerFeatures {
    pub ptr: bool,
    pub forever: bool,
    pub priority_auth: bool,
    pub artworks: bool,
    pub mods: bool,
    pub hd_packs: bool,
    pub client_112_patches: bool,
}

impl Default for ServerFeatures {
    fn default() -> Self {
        Self {
            ptr: true,
            forever: true,
            priority_auth: true,
            artworks: true,
            mods: true,
            hd_packs: true,
            client_112_patches: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ServerProfile {
    pub app_id: String,
    pub name: String,
    pub subtitle: String,
    pub github_repo: String,
    pub catalogs_base_url: String,
    pub endpoints: ServerEndpoints,
    pub features: ServerFeatures,
}

impl Default for ServerProfile {
    fn default() -> Self {
        Self {
            app_id: "octolauncher".to_string(),
            name: "OctoWoW".to_string(),
            subtitle: "Mysteries of Azeroth".to_string(),
            github_repo: "JonasAlv/octolauncher".to_string(),
            catalogs_base_url:
                "https://raw.githubusercontent.com/JonasAlv/octolauncher/main/assets/catalogs"
                    .to_string(),
            endpoints: ServerEndpoints::default(),
            features: ServerFeatures::default(),
        }
    }
}

pub static SERVER: LazyLock<ServerProfile> =
    LazyLock::new(|| toml::from_str(SERVER_TOML).unwrap_or_default());
