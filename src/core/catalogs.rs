use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::{SERVER, app_config_dir};

pub const BUILTIN_ADDONS_TOML: &str = include_str!("../../assets/catalogs/addons.toml");
pub const BUILTIN_MODS_TOML: &str = include_str!("../../assets/catalogs/mods.toml");
pub const BUILTIN_HD_PACKS_TOML: &str = include_str!("../../assets/catalogs/hd_packs.toml");
const CATALOG_CACHE_TTL_SECS: u64 = 6 * 3600;

const REFERENCE_HEADER: &str = "# Read-only reference — overwritten automatically when the launcher updates.\n# To add new entries or override built-in ones by id, edit the matching custom_*.toml file.\n\n";

const CUSTOM_ADDONS_TEMPLATE: &str = "# Custom Git addons merged into the Addons catalog.\n\
# Entries added via the launcher UI ('Add custom git addon') are saved here automatically.\n\n\
# recommended = [\"MyFavoriteAddon\"]\n\n\
# [[addons]]\n\
# name = \"MyAddon\"\n\
# git_url = \"https://github.com/user/MyAddon.git\"\n\
# branch = \"main\"\n\
# owner = \"user\"\n\
# description = \"Optional description\"\n";

const CUSTOM_MODS_TEMPLATE: &str = "# Custom DLL / archive mods merged into the Mods catalog.\n\
# Entries added via the launcher UI ('Add custom mod') are saved here automatically.\n\
# Matching an existing `id` from builtin_mods.toml overrides it; set `hidden = true` to hide one.\n\n\
# [[mods]]\n\
# id = \"myCustomMod\"\n\
# name = \"MyCustomMod\"\n\
# version = \"v1.0\"\n\
# description = \"Custom dlls.txt mod\"\n\
# repo_url = \"https://github.com/user/MyCustomMod\"\n\
# dll_name = \"MyCustomMod.dll\"\n\
# download_url = \"https://github.com/user/MyCustomMod/releases/latest/download/MyCustomMod.dll\"\n\
# archive_kind = \"direct_dll\"\n\
# extract_files = [[\"\", \"MyCustomMod.dll\"]]\n";

const CUSTOM_HD_PACKS_TEMPLATE: &str = "# Custom MPQ packs merged into the HD Mod Packs catalog.\n\
# Matching an existing `id` from builtin_hd_packs.toml overrides it; set `hidden = true` to hide one.\n\n\
# [[packs]]\n\
# id = \"my-custom-mpq\"\n\
# name = \"My Custom MPQ\"\n\
# version = \"v1.0\"\n\
# size_label = \"1 file · 12 MB\"\n\
# description = \"Custom Data/patch-K.mpq pack\"\n\
# [[packs.files]]\n\
# label = \"Custom Patch K\"\n\
# install_as = \"patch-K.mpq\"\n\
# size_label = \"12 MB\"\n\
# url = \"https://example.com/patch-K.mpq\"\n\
# sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"\n";

pub fn catalogs_dir() -> Result<PathBuf> {
    Ok(app_config_dir()?.join("catalogs"))
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RemoteCatalogMeta {
    #[serde(default)]
    fetched_at_unix: u64,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_validated_base<T: serde::de::DeserializeOwned>(
    dir: &std::path::Path,
    remote_file: &str,
    embedded: &'static str,
    is_valid: impl Fn(&T) -> bool,
) -> String {
    let remote_path = dir.join(remote_file);
    if let Ok(raw) = std::fs::read_to_string(remote_path)
        && let Ok(parsed) = toml::from_str::<T>(&raw)
        && is_valid(&parsed)
    {
        return raw;
    }
    embedded.to_string()
}

pub fn ensure_catalog_files() -> Result<PathBuf> {
    let dir = catalogs_dir()?;
    std::fs::create_dir_all(&dir)?;

    let addons_base = read_validated_base::<AddonsCatalogFile>(
        &dir,
        "remote_addons.toml",
        BUILTIN_ADDONS_TOML,
        |_| true,
    );
    let mods_base =
        read_validated_base::<ModsCatalogFile>(&dir, "remote_mods.toml", BUILTIN_MODS_TOML, |f| {
            !f.mods.is_empty()
        });
    let hd_base = read_validated_base::<HdPacksCatalogFile>(
        &dir,
        "remote_hd_packs.toml",
        BUILTIN_HD_PACKS_TOML,
        |f| !f.packs.is_empty(),
    );

    for (name, body) in [
        ("builtin_addons.toml", addons_base),
        ("builtin_mods.toml", mods_base),
        ("builtin_hd_packs.toml", hd_base),
    ] {
        let path = dir.join(name);
        let content = format!("{REFERENCE_HEADER}{body}");
        if std::fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
            let _ = std::fs::write(&path, content);
        }
    }

    for (name, template) in [
        ("custom_addons.toml", CUSTOM_ADDONS_TEMPLATE),
        ("custom_mods.toml", CUSTOM_MODS_TEMPLATE),
        ("custom_hd_packs.toml", CUSTOM_HD_PACKS_TEMPLATE),
    ] {
        let path = dir.join(name);
        if !path.exists() {
            let _ = std::fs::write(&path, template);
        }
    }

    Ok(dir)
}

async fn fetch_and_validate_remote(
    client: &reqwest::Client,
    base_url: &str,
    file_name: &str,
    validate: impl Fn(&str) -> bool,
) -> Option<String> {
    let url = format!("{}/{file_name}", base_url.trim_end_matches('/'));
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    validate(&body).then_some(body)
}

pub async fn sync_remote_catalogs(force: bool) -> bool {
    let base_url = SERVER.catalogs_base_url.trim();
    if base_url.is_empty() {
        return false;
    }
    let Ok(dir) = ensure_catalog_files() else {
        return false;
    };
    let meta_path = dir.join("remote_cache_meta.toml");
    let now = now_unix_secs();
    if !force
        && let Ok(raw) = std::fs::read_to_string(&meta_path)
        && let Ok(meta) = toml::from_str::<RemoteCatalogMeta>(&raw)
        && now.saturating_sub(meta.fetched_at_unix) < CATALOG_CACHE_TTL_SECS
    {
        return false;
    }

    let Ok(client) = reqwest::Client::builder()
        .user_agent("octolauncher/0.1")
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return false;
    };

    let (addons_raw, mods_raw, hd_raw) = tokio::join!(
        fetch_and_validate_remote(&client, base_url, "addons.toml", |s| {
            toml::from_str::<AddonsCatalogFile>(s).is_ok()
        }),
        fetch_and_validate_remote(&client, base_url, "mods.toml", |s| {
            toml::from_str::<ModsCatalogFile>(s).is_ok_and(|f| !f.mods.is_empty())
        }),
        fetch_and_validate_remote(&client, base_url, "hd_packs.toml", |s| {
            toml::from_str::<HdPacksCatalogFile>(s).is_ok_and(|f| !f.packs.is_empty())
        }),
    );

    let mut updated = false;
    for (remote_name, maybe_body) in [
        ("remote_addons.toml", addons_raw),
        ("remote_mods.toml", mods_raw),
        ("remote_hd_packs.toml", hd_raw),
    ] {
        if let Some(body) = maybe_body {
            let dest = dir.join(remote_name);
            if std::fs::read_to_string(&dest).ok().as_deref() != Some(body.as_str()) {
                let _ = std::fs::write(&dest, body);
                updated = true;
            }
        }
    }

    if let Ok(meta_toml) = toml::to_string_pretty(&RemoteCatalogMeta {
        fetched_at_unix: now,
    }) {
        let _ = std::fs::write(&meta_path, meta_toml);
    }
    let _ = ensure_catalog_files();
    updated
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AddonCatalogEntry {
    pub name: String,
    pub git_url: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AddonsCatalogFile {
    #[serde(default)]
    pub recommended: Vec<String>,
    #[serde(default)]
    pub addons: Vec<AddonCatalogEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct LoadedAddonsCatalog {
    pub recommended: Vec<String>,
    pub custom_addons: Vec<AddonCatalogEntry>,
}

pub fn load_addons_catalog() -> LoadedAddonsCatalog {
    let dir = ensure_catalog_files().ok();
    let base_raw = dir
        .as_deref()
        .map(|d| {
            read_validated_base::<AddonsCatalogFile>(
                d,
                "remote_addons.toml",
                BUILTIN_ADDONS_TOML,
                |_| true,
            )
        })
        .unwrap_or_else(|| BUILTIN_ADDONS_TOML.to_string());
    let builtin: AddonsCatalogFile = toml::from_str(&base_raw).unwrap_or_default();
    let mut recommended = builtin.recommended;
    let mut merged = builtin.addons;

    if let Some(ref d) = dir
        && let Ok(raw) = std::fs::read_to_string(d.join("custom_addons.toml"))
        && let Ok(custom) = toml::from_str::<AddonsCatalogFile>(&raw)
    {
        for rec in custom.recommended {
            if !recommended.iter().any(|r| r.eq_ignore_ascii_case(&rec)) {
                recommended.push(rec);
            }
        }
        for entry in custom.addons {
            if let Some(pos) = merged
                .iter()
                .position(|e| e.name.eq_ignore_ascii_case(&entry.name))
            {
                merged[pos] = entry;
            } else {
                merged.push(entry);
            }
        }
    }

    merged.retain(|e| !e.hidden);
    LoadedAddonsCatalog {
        recommended,
        custom_addons: merged,
    }
}

pub fn append_custom_addon(entry: AddonCatalogEntry) -> Result<()> {
    let dir = ensure_catalog_files()?;
    let path = dir.join("custom_addons.toml");
    let mut file: AddonsCatalogFile = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or_default();

    if let Some(pos) = file
        .addons
        .iter()
        .position(|e| e.name.eq_ignore_ascii_case(&entry.name))
    {
        file.addons[pos] = entry;
    } else {
        file.addons.push(entry);
    }

    let body = toml::to_string_pretty(&file).context("Failed to serialize custom_addons.toml")?;
    std::fs::write(
        &path,
        format!("# Custom Git addons merged into the Addons catalog.\n\n{body}"),
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModsCatalogFile {
    #[serde(default)]
    pub mods: Vec<crate::core::mods::ModDefinition>,
}

pub fn load_mods_catalog() -> Vec<crate::core::mods::ModDefinition> {
    let dir = ensure_catalog_files().ok();
    let base_raw = dir
        .as_deref()
        .map(|d| {
            read_validated_base::<ModsCatalogFile>(d, "remote_mods.toml", BUILTIN_MODS_TOML, |f| {
                !f.mods.is_empty()
            })
        })
        .unwrap_or_else(|| BUILTIN_MODS_TOML.to_string());
    let builtin: Vec<crate::core::mods::ModDefinition> =
        toml::from_str::<ModsCatalogFile>(&base_raw)
            .map(|f| f.mods)
            .unwrap_or_default();

    let mut custom_list = Vec::new();
    if let Some(ref d) = dir
        && let Ok(raw) = std::fs::read_to_string(d.join("custom_mods.toml"))
        && let Ok(parsed) = toml::from_str::<ModsCatalogFile>(&raw)
    {
        custom_list = parsed.mods;
    }

    merge_catalog_items(
        builtin,
        custom_list,
        |m| m.id.as_str(),
        |m| m.hidden,
        |m| m.is_custom = true,
    )
}

pub fn append_custom_mod(mut entry: crate::core::mods::ModDefinition) -> Result<()> {
    let dir = ensure_catalog_files()?;
    let builtin: Vec<crate::core::mods::ModDefinition> =
        toml::from_str::<ModsCatalogFile>(BUILTIN_MODS_TOML)
            .map(|f| f.mods)
            .unwrap_or_default();
    if builtin.iter().any(|m| m.id.eq_ignore_ascii_case(&entry.id)) {
        bail!("Mod id '{}' already exists in built-in mods.", entry.id);
    }

    let path = dir.join("custom_mods.toml");
    let mut file: ModsCatalogFile = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or(ModsCatalogFile { mods: Vec::new() });

    if file
        .mods
        .iter()
        .any(|m| m.id.eq_ignore_ascii_case(&entry.id))
    {
        bail!("Mod id '{}' already exists in custom_mods.toml.", entry.id);
    }

    entry.is_custom = false;
    file.mods.push(entry);
    let body = toml::to_string_pretty(&file).context("Failed to serialize custom_mods.toml")?;
    std::fs::write(
        &path,
        format!("# Custom DLL / archive mods merged into the Mods catalog.\n\n{body}"),
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HdPacksCatalogFile {
    #[serde(default)]
    pub packs: Vec<crate::core::hd_packs::HdPackDef>,
}

pub fn load_hd_packs_catalog() -> Vec<crate::core::hd_packs::HdPackDef> {
    let dir = ensure_catalog_files().ok();
    let base_raw = dir
        .as_deref()
        .map(|d| {
            read_validated_base::<HdPacksCatalogFile>(
                d,
                "remote_hd_packs.toml",
                BUILTIN_HD_PACKS_TOML,
                |f| !f.packs.is_empty(),
            )
        })
        .unwrap_or_else(|| BUILTIN_HD_PACKS_TOML.to_string());
    let builtin: Vec<crate::core::hd_packs::HdPackDef> =
        toml::from_str::<HdPacksCatalogFile>(&base_raw)
            .map(|f| f.packs)
            .unwrap_or_default();

    let mut custom_list = Vec::new();
    if let Some(ref d) = dir
        && let Ok(raw) = std::fs::read_to_string(d.join("custom_hd_packs.toml"))
        && let Ok(parsed) = toml::from_str::<HdPacksCatalogFile>(&raw)
    {
        custom_list = parsed.packs;
    }

    merge_catalog_items(
        builtin,
        custom_list,
        |p| p.id.as_str(),
        |p| p.hidden,
        |p| p.is_custom = true,
    )
}

fn merge_catalog_items<T>(
    mut base: Vec<T>,
    custom: Vec<T>,
    id_of: impl Fn(&T) -> &str,
    is_hidden: impl Fn(&T) -> bool,
    mark_custom: impl Fn(&mut T),
) -> Vec<T> {
    for mut item in custom {
        mark_custom(&mut item);
        let id = id_of(&item).to_string();
        if let Some(pos) = base.iter().position(|b| id_of(b).eq_ignore_ascii_case(&id)) {
            base[pos] = item;
        } else {
            base.push(item);
        }
    }
    base.retain(|item| !is_hidden(item));
    base
}
