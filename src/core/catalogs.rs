use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::{SERVER, app_cache_dir, app_config_dir};

pub const BUILTIN_ADDONS_TOML: &str = include_str!("../../assets/catalogs/addons.toml");
pub const BUILTIN_MODS_TOML: &str = include_str!("../../assets/catalogs/mods.toml");
pub const BUILTIN_HD_PACKS_TOML: &str = include_str!("../../assets/catalogs/hd_packs.toml");

pub fn catalogs_dir() -> Result<PathBuf> {
    Ok(app_config_dir()?.join("catalogs"))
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
    let cache = app_cache_dir()?;
    std::fs::create_dir_all(&dir)?;
    std::fs::create_dir_all(&cache)?;

    for stale in [
        "builtin_addons.toml",
        "builtin_mods.toml",
        "builtin_hd_packs.toml",
        "remote_addons.toml",
        "remote_mods.toml",
        "remote_hd_packs.toml",
        "remote_cache_meta.toml",
    ] {
        let _ = std::fs::remove_file(dir.join(stale));
    }
    for stale in [
        "remote_addons.toml",
        "remote_mods.toml",
        "remote_hd_packs.toml",
        "remote_cache_meta.toml",
    ] {
        let _ = std::fs::remove_file(cache.join(stale));
    }
    if let Ok(root) = app_config_dir() {
        for stale in ["hd_packs_cache.toml", "mods_cache.toml", "news_cache.toml"] {
            let _ = std::fs::remove_file(root.join(stale));
        }
    }

    for name in [
        "custom_addons.toml",
        "custom_mods.toml",
        "custom_hd_packs.toml",
    ] {
        let path = dir.join(name);
        if !path.exists() {
            let _ = std::fs::write(&path, "");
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

pub async fn sync_remote_catalogs() -> bool {
    let base_url = SERVER.catalogs_base_url.trim();
    if base_url.is_empty() {
        return false;
    }
    let Ok(_dir) = ensure_catalog_files() else {
        return false;
    };
    let Ok(cache_dir) = app_cache_dir() else {
        return false;
    };
    let _ = std::fs::remove_file(cache_dir.join("catalogs_meta.toml"));

    let Ok(client) = crate::core::transfer::http_client_builder()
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
    for (cache_name, maybe_body) in [
        ("addons.toml", addons_raw),
        ("mods.toml", mods_raw),
        ("hd_packs.toml", hd_raw),
    ] {
        if let Some(body) = maybe_body {
            let dest = cache_dir.join(cache_name);
            if std::fs::read_to_string(&dest).ok().as_deref() != Some(body.as_str()) {
                let _ = std::fs::write(&dest, body);
                updated = true;
            }
        }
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
    pub install_dir: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub enables_mods: Vec<String>,
    #[serde(default)]
    pub bundled_addons: Vec<String>,
    #[serde(default)]
    pub optional_addons: Vec<String>,
    #[serde(default)]
    pub replaces_addons: Vec<String>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<bool>,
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
    let cache = app_cache_dir().ok();
    let base_raw = cache
        .as_deref()
        .map(|d| {
            read_validated_base::<AddonsCatalogFile>(d, "addons.toml", BUILTIN_ADDONS_TOML, |_| {
                true
            })
        })
        .unwrap_or_else(|| BUILTIN_ADDONS_TOML.to_string());
    let builtin: AddonsCatalogFile = toml::from_str(&base_raw).unwrap_or_default();
    let mut recommended = builtin.recommended;
    for entry in &builtin.addons {
        if entry.recommended
            && !recommended
                .iter()
                .any(|r| r.eq_ignore_ascii_case(&entry.name))
        {
            recommended.push(entry.name.clone());
        }
    }
    let mut merged = builtin.addons;

    if let Some(ref d) = dir
        && let Ok(raw) = std::fs::read_to_string(d.join("custom_addons.toml"))
        && let Ok(custom) = toml::from_str::<AddonsCatalogFile>(&raw)
    {
        for mut entry in custom.addons {
            entry.recommended = false;
            if merged
                .iter()
                .any(|e| e.name.eq_ignore_ascii_case(&entry.name))
            {
                continue;
            }
            merged.push(entry);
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
    let builtin: AddonsCatalogFile = toml::from_str(BUILTIN_ADDONS_TOML).unwrap_or_default();
    if builtin
        .addons
        .iter()
        .any(|e| e.name.eq_ignore_ascii_case(&entry.name))
    {
        bail!("Addon '{}' already exists in built-in addons.", entry.name);
    }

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
    std::fs::write(&path, body)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModsCatalogFile {
    #[serde(default)]
    pub mods: Vec<crate::core::mods::ModDefinition>,
}

pub fn load_mods_catalog() -> Vec<crate::core::mods::ModDefinition> {
    let dir = ensure_catalog_files().ok();
    let cache = app_cache_dir().ok();
    let base_raw = cache
        .as_deref()
        .map(|d| {
            read_validated_base::<ModsCatalogFile>(d, "mods.toml", BUILTIN_MODS_TOML, |f| {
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
    std::fs::write(&path, body)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HdPacksCatalogFile {
    #[serde(default)]
    pub packs: Vec<crate::core::hd_packs::HdPackDef>,
}

pub fn load_hd_packs_catalog() -> Vec<crate::core::hd_packs::HdPackDef> {
    let dir = ensure_catalog_files().ok();
    let cache = app_cache_dir().ok();
    let base_raw = cache
        .as_deref()
        .map(|d| {
            read_validated_base::<HdPacksCatalogFile>(
                d,
                "hd_packs.toml",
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

pub fn set_custom_addon_installed(name: &str, installed: bool) -> Result<()> {
    let dir = ensure_catalog_files()?;
    let path = dir.join("custom_addons.toml");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let Ok(mut file) = toml::from_str::<AddonsCatalogFile>(&raw) else {
        return Ok(());
    };
    let Some(entry) = file
        .addons
        .iter_mut()
        .find(|e| e.name.eq_ignore_ascii_case(name))
    else {
        return Ok(());
    };
    if entry.installed == Some(installed) {
        return Ok(());
    }
    entry.installed = Some(installed);
    let body = toml::to_string_pretty(&file).context("Failed to serialize custom_addons.toml")?;
    std::fs::write(&path, body)?;
    Ok(())
}

pub fn set_custom_mod_installed(id: &str, installed: bool) -> Result<()> {
    let dir = ensure_catalog_files()?;
    let path = dir.join("custom_mods.toml");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let Ok(mut file) = toml::from_str::<ModsCatalogFile>(&raw) else {
        return Ok(());
    };
    let Some(entry) = file.mods.iter_mut().find(|m| m.id.eq_ignore_ascii_case(id)) else {
        return Ok(());
    };
    if entry.installed == Some(installed) {
        return Ok(());
    }
    entry.installed = Some(installed);
    let body = toml::to_string_pretty(&file).context("Failed to serialize custom_mods.toml")?;
    std::fs::write(&path, body)?;
    Ok(())
}

pub fn set_custom_hd_pack_installed(id: &str, installed: bool) -> Result<()> {
    let dir = ensure_catalog_files()?;
    let path = dir.join("custom_hd_packs.toml");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let Ok(mut file) = toml::from_str::<HdPacksCatalogFile>(&raw) else {
        return Ok(());
    };
    let Some(entry) = file
        .packs
        .iter_mut()
        .find(|p| p.id.eq_ignore_ascii_case(id))
    else {
        return Ok(());
    };
    if entry.installed == Some(installed) {
        return Ok(());
    }
    entry.installed = Some(installed);
    let body = toml::to_string_pretty(&file).context("Failed to serialize custom_hd_packs.toml")?;
    std::fs::write(&path, body)?;
    Ok(())
}

fn merge_catalog_items<T>(
    mut base: Vec<T>,
    custom: Vec<T>,
    id_of: impl Fn(&T) -> &str,
    is_hidden: impl Fn(&T) -> bool,
    mark_custom: impl Fn(&mut T),
) -> Vec<T> {
    for mut item in custom {
        let id = id_of(&item).to_string();
        if base.iter().any(|b| id_of(b).eq_ignore_ascii_case(&id)) {
            continue;
        }
        mark_custom(&mut item);
        base.push(item);
    }
    base.retain(|item| !is_hidden(item));
    base
}
