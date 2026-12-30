use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionAddon {
    pub name: String,
    #[serde(default)]
    pub git_url: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub zip_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub default_enabled: bool,
    #[serde(default)]
    pub repo_url: String,
    #[serde(default)]
    pub dll_name: Option<String>,
    pub download_url: String,
    #[serde(default = "default_archive_kind")]
    pub archive_kind: ArchiveKind,
    #[serde(default)]
    pub extract_files: Vec<(String, String)>,
    #[serde(default)]
    pub extract_dirs: Vec<(String, String)>,
    #[serde(default)]
    pub preserve_files: Vec<String>,
    #[serde(default)]
    pub asset_template: Option<String>,
    #[serde(default)]
    pub load_first: bool,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub companion_addon: Option<CompanionAddon>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<bool>,
    #[serde(skip)]
    pub is_custom: bool,
}

fn default_archive_kind() -> ArchiveKind {
    ArchiveKind::DirectDll
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveKind {
    DirectDll,
    Zip,
    TarGz,
}

use crate::config::resolve_path_ci;

pub fn resolve_rel_path_ci(base: &Path, rel: &str) -> PathBuf {
    let parts: Vec<&str> = rel.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        base.to_path_buf()
    } else {
        resolve_path_ci(base, &parts)
    }
}

pub fn list_dlls_txt(client_dir: &Path) -> Vec<String> {
    let path = resolve_path_ci(client_dir, &["dlls.txt"]);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(ToString::to_string)
        .collect()
}

pub fn write_dlls_txt(client_dir: &Path, lines: &[String]) -> Result<()> {
    let path = resolve_path_ci(client_dir, &["dlls.txt"]);
    let body = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    std::fs::write(path, body)?;
    Ok(())
}

pub fn move_dll_order(client_dir: &Path, idx: usize, delta: isize) -> Result<Vec<String>> {
    let mut lines = list_dlls_txt(client_dir);
    let target = idx.checked_add_signed(delta);
    if let Some(new_idx) = target
        && idx < lines.len()
        && new_idx < lines.len()
    {
        lines.swap(idx, new_idx);
        write_dlls_txt(client_dir, &lines)?;
    }
    Ok(lines)
}

pub fn set_dll_order_position(
    client_dir: &Path,
    from_idx: usize,
    to_pos_1based: usize,
) -> Result<Vec<String>> {
    let mut lines = list_dlls_txt(client_dir);
    if from_idx < lines.len() && !lines.is_empty() {
        let target_idx = to_pos_1based.saturating_sub(1).min(lines.len() - 1);
        if target_idx != from_idx {
            let item = lines.remove(from_idx);
            lines.insert(target_idx, item);
            write_dlls_txt(client_dir, &lines)?;
        }
    }
    Ok(lines)
}

fn extract_pasted_dlls(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        for token in trimmed.split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    ',' | ';' | '`' | '\'' | '"' | '(' | ')' | '[' | ']' | '<' | '>' | '*'
                )
        }) {
            let cleaned = token.trim_matches(|c: char| matches!(c, '.' | ':' | '-' | '/'));
            if cleaned.len() > 4
                && cleaned[cleaned.len() - 4..].eq_ignore_ascii_case(".dll")
                && !cleaned.starts_with('#')
            {
                out.push(cleaned.to_string());
            }
        }
    }
    out
}

fn dll_basename(entry: &str) -> &str {
    entry.rsplit(['/', '\\']).next().unwrap_or(entry)
}

pub fn apply_dll_order_list(client_dir: &Path, raw: &str) -> Result<(Vec<String>, usize)> {
    let mut remaining = list_dlls_txt(client_dir);
    if remaining.is_empty() {
        return Ok((remaining, 0));
    }
    let mut reordered = Vec::with_capacity(remaining.len());
    let mut matched = 0usize;
    for wanted in extract_pasted_dlls(raw) {
        let wanted_norm = wanted.replace('\\', "/");
        let exact = remaining
            .iter()
            .position(|entry| entry.replace('\\', "/").eq_ignore_ascii_case(&wanted_norm));
        let found = exact.or_else(|| {
            let wanted_base = dll_basename(&wanted_norm);
            remaining
                .iter()
                .position(|entry| dll_basename(entry).eq_ignore_ascii_case(wanted_base))
        });
        if let Some(pos) = found {
            reordered.push(remaining.remove(pos));
            matched += 1;
        }
    }
    if matched == 0 {
        return Ok((remaining, 0));
    }
    reordered.extend(remaining);
    write_dlls_txt(client_dir, &reordered)?;
    Ok((reordered, matched))
}

pub fn set_dll_enabled_with_order(
    client_dir: &Path,
    dll_name: &str,
    enabled: bool,
    load_first: bool,
) -> Result<()> {
    let mut lines = list_dlls_txt(client_dir);
    let exists = lines.iter().any(|l| l.eq_ignore_ascii_case(dll_name));

    if enabled && !exists {
        if load_first {
            lines.insert(0, dll_name.to_string());
        } else {
            lines.push(dll_name.to_string());
        }
    } else if !enabled && exists {
        lines.retain(|l| !l.eq_ignore_ascii_case(dll_name));
    }

    write_dlls_txt(client_dir, &lines)
}

pub fn set_dll_enabled(client_dir: &Path, dll_name: &str, enabled: bool) -> Result<()> {
    set_dll_enabled_with_order(client_dir, dll_name, enabled, false)
}

pub async fn install_mod(client_dir: &Path, def: &ModDefinition) -> Result<()> {
    install_mod_with_url(client_dir, def, None).await
}

fn is_preserved(def: &ModDefinition, dest_name: &str) -> bool {
    let norm = dest_name.replace('\\', "/");
    def.preserve_files
        .iter()
        .any(|p| p.replace('\\', "/").eq_ignore_ascii_case(&norm))
}

fn should_skip_extract(client_dir: &Path, def: &ModDefinition, dest_name: &str) -> bool {
    is_preserved(def, dest_name) && resolve_rel_path_ci(client_dir, dest_name).is_file()
}

fn safe_rel_suffix(path: &str, prefix: &str) -> Option<String> {
    let norm_path = path.replace('\\', "/");
    let norm_prefix = prefix.replace('\\', "/");
    let trimmed_prefix = norm_prefix.trim_end_matches('/');
    let rel = if trimmed_prefix.is_empty() {
        norm_path.as_str()
    } else if let Some(rest) = norm_path
        .strip_prefix(trimmed_prefix)
        .and_then(|s| s.strip_prefix('/'))
    {
        rest
    } else {
        norm_path
            .split_once(&format!("/{trimmed_prefix}/"))
            .map(|(_, rest)| rest)?
    };
    if rel.is_empty() || rel.starts_with('/') || rel.contains("..") {
        return None;
    }
    Some(rel.to_string())
}

fn render_asset_template(template: &str, tag: &str) -> String {
    let bare = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    template.replace("{tag}", tag).replace("{version}", bare)
}

pub async fn install_mod_with_url(
    client_dir: &Path,
    def: &ModDefinition,
    override_url: Option<&str>,
) -> Result<()> {
    if def.id == "dxvk" {
        let parked = client_dir.join("d3d9.dll.disabled");
        let active = client_dir.join("d3d9.dll");
        let parked_conf = client_dir.join("dxvk.conf.disabled");
        let active_conf = client_dir.join("dxvk.conf");
        if parked_conf.is_file() && !active_conf.is_file() {
            tokio::fs::rename(&parked_conf, &active_conf).await?;
        }
        if parked.is_file() && !active.is_file() {
            tokio::fs::rename(&parked, &active).await?;
            crate::core::patcher::ensure_dxvk_conf(client_dir)?;
            return Ok(());
        }
    }

    let url = override_url.unwrap_or(def.download_url.as_str());
    let bytes = crate::core::transfer::http_client_builder()
        .build()?
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    if url == def.download_url
        && let Some(expected) = def.sha256.as_deref()
    {
        let digest = crate::config::hex_lower(&Sha256::digest(&bytes));
        if !digest.eq_ignore_ascii_case(expected) {
            anyhow::bail!(
                "SHA-256 mismatch for {}: expected {expected}, got {digest}",
                def.name
            );
        }
    }

    match def.archive_kind {
        ArchiveKind::DirectDll => {
            let dest = def
                .extract_files
                .first()
                .map(|(_, d)| d.as_str())
                .or(def.dll_name.as_deref());
            if let Some(dest_name) = dest
                && !should_skip_extract(client_dir, def, dest_name)
            {
                let target = client_dir.join(dest_name);
                if let Some(parent) = target.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                tokio::fs::write(&target, &bytes).await?;
            }
        }
        ArchiveKind::TarGz => {
            let gz = GzDecoder::new(Cursor::new(&bytes));
            let mut archive = tar::Archive::new(gz);
            for entry in archive.entries()? {
                let mut entry = entry?;
                if entry.header().entry_type().is_dir() {
                    continue;
                }
                let path = entry.path()?.to_string_lossy().replace('\\', "/");
                if let Some((_, dest_name)) = def
                    .extract_files
                    .iter()
                    .find(|(inner, _)| inner.replace('\\', "/") == path)
                {
                    if should_skip_extract(client_dir, def, dest_name) {
                        continue;
                    }
                    let target = client_dir.join(dest_name);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    let mut out = std::fs::File::create(&target)?;
                    std::io::copy(&mut entry, &mut out)?;
                } else if let Some((dest_dir, rel)) = def
                    .extract_dirs
                    .iter()
                    .find_map(|(inner, dest)| Some((dest, safe_rel_suffix(&path, inner)?)))
                {
                    let dest_rel = format!("{}/{}", dest_dir.trim_end_matches('/'), rel);
                    if should_skip_extract(client_dir, def, &dest_rel) {
                        continue;
                    }
                    let target = client_dir.join(&dest_rel);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    let mut out = std::fs::File::create(&target)?;
                    std::io::copy(&mut entry, &mut out)?;
                }
            }
        }
        ArchiveKind::Zip => {
            let mut archive =
                zip::ZipArchive::new(Cursor::new(&bytes)).context("Failed to open zip archive")?;
            for (inner_path, dest_name) in &def.extract_files {
                if should_skip_extract(client_dir, def, dest_name) {
                    continue;
                }
                let norm_inner = inner_path.replace('\\', "/");
                let suffix = format!("/{norm_inner}");
                let matched_idx = (0..archive.len()).find(|&i| {
                    archive.by_index(i).ok().is_some_and(|e| {
                        let n = e.name().replace('\\', "/");
                        n == norm_inner || n.ends_with(&suffix)
                    })
                });
                let mut file = match matched_idx {
                    Some(i) => archive.by_index(i)?,
                    None => archive.by_name(inner_path)?,
                };
                let target = client_dir.join(dest_name);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = std::fs::File::create(&target)?;
                std::io::copy(&mut file, &mut out)?;
            }
            if !def.extract_dirs.is_empty() {
                for i in 0..archive.len() {
                    let mut entry = archive.by_index(i)?;
                    if entry.is_dir() {
                        continue;
                    }
                    let path = entry.name().replace('\\', "/");
                    if let Some((dest_dir, rel)) = def
                        .extract_dirs
                        .iter()
                        .find_map(|(inner, dest)| Some((dest, safe_rel_suffix(&path, inner)?)))
                    {
                        let dest_rel = format!("{}/{}", dest_dir.trim_end_matches('/'), rel);
                        if should_skip_extract(client_dir, def, &dest_rel) {
                            continue;
                        }
                        let target = client_dir.join(&dest_rel);
                        if let Some(parent) = target.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        let mut out = std::fs::File::create(&target)?;
                        std::io::copy(&mut entry, &mut out)?;
                    }
                }
            }
        }
    }

    if def.id == "dxvk" {
        crate::core::patcher::ensure_dxvk_conf(client_dir)?;
    }

    if let Some(dll) = def.dll_name.as_deref() {
        set_dll_enabled_with_order(client_dir, dll, true, def.load_first)?;
    }
    if let Some(addon) = &def.companion_addon {
        if let Some(git_url) = addon.git_url.as_deref() {
            crate::core::addons::clone_addon(
                client_dir,
                &addon.name,
                git_url,
                addon.branch.as_deref(),
            )
            .await?;
        } else if let Some(zip_url) = addon.zip_url.as_deref() {
            install_zip_addon(client_dir, &addon.name, zip_url).await?;
        }
    }
    Ok(())
}

async fn install_zip_addon(client_dir: &Path, addon_name: &str, zip_url: &str) -> Result<()> {
    let bytes = crate::core::transfer::http_client_builder()
        .build()?
        .get(zip_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let addons_root = crate::core::addons::addons_dir(client_dir);
    let addon_name_owned = addon_name.to_string();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut archive =
            zip::ZipArchive::new(Cursor::new(&bytes)).context("Failed to open addon zip")?;
        std::fs::create_dir_all(&addons_root)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let rel = entry.name().replace('\\', "/");
            if rel.starts_with('/') || rel.contains("..") {
                continue;
            }
            let out_path = if rel.starts_with(&format!("{addon_name_owned}/")) {
                addons_root.join(&rel)
            } else {
                addons_root.join(&addon_name_owned).join(&rel)
            };
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out)?;
        }
        Ok(())
    })
    .await??;
    Ok(())
}

pub fn remove_mod(client_dir: &Path, def: &ModDefinition) -> Result<()> {
    if def.id == "dxvk" {
        let active = resolve_path_ci(client_dir, &["d3d9.dll"]);
        let parked = client_dir.join("d3d9.dll.disabled");
        if active.is_file() {
            std::fs::rename(&active, &parked)?;
        }
        let active_conf = resolve_path_ci(client_dir, &["dxvk.conf"]);
        let parked_conf = client_dir.join("dxvk.conf.disabled");
        if active_conf.is_file() {
            std::fs::rename(&active_conf, &parked_conf)?;
        }
        return Ok(());
    }

    if let Some(dll) = def.dll_name.as_deref() {
        set_dll_enabled(client_dir, dll, false)?;
    }
    for (_, dest_name) in &def.extract_files {
        if is_preserved(def, dest_name) {
            continue;
        }
        let target = resolve_rel_path_ci(client_dir, dest_name);
        if target.is_file() {
            std::fs::remove_file(target)?;
        }
    }
    for (_, dest_dir) in &def.extract_dirs {
        let target = resolve_rel_path_ci(client_dir, dest_dir);
        if target.is_dir() {
            std::fs::remove_dir_all(target)?;
        }
    }
    if let Some(addon) = &def.companion_addon {
        crate::core::addons::remove_addon(client_dir, &addon.name)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedModRelease {
    version: String,
    download_url: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ModReleaseCache {
    #[serde(default)]
    fetched_at_unix: u64,
    #[serde(default)]
    releases: HashMap<String, CachedModRelease>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct LatestReleaseResp {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn mods_cache_path() -> Result<PathBuf> {
    Ok(crate::config::app_cache_dir()?.join("mods_cache.toml"))
}

fn load_mods_cache_file() -> ModReleaseCache {
    let Ok(path) = mods_cache_path() else {
        return ModReleaseCache::default();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return ModReleaseCache::default();
    };
    toml::from_str(&raw).unwrap_or_default()
}

fn save_mods_cache_file(cache: &ModReleaseCache) {
    let Ok(path) = mods_cache_path() else {
        return;
    };
    let _ = crate::config::save_toml_atomic(&path, cache);
}

pub fn load_cached_mod_releases() -> HashMap<String, (String, String)> {
    load_mods_cache_file()
        .releases
        .into_iter()
        .map(|(k, v)| (k, (v.version, v.download_url)))
        .collect()
}

fn release_api_url(repo_url: &str) -> Option<String> {
    if let Some(slug) = repo_url.strip_prefix("https://github.com/") {
        return Some(format!(
            "https://api.github.com/repos/{}/releases/latest",
            slug.trim_end_matches('/')
        ));
    }
    if let Some(slug) = repo_url.strip_prefix("https://codeberg.org/") {
        return Some(format!(
            "https://codeberg.org/api/v1/repos/{}/releases/latest",
            slug.trim_end_matches('/')
        ));
    }
    if let Some(slug) = repo_url.strip_prefix("https://git.duciel.dev/") {
        return Some(format!(
            "https://git.duciel.dev/api/v1/repos/{}/releases/latest",
            slug.trim_end_matches('/')
        ));
    }
    None
}

fn rewrite_github_release_url(
    def: &ModDefinition,
    repo_path: &str,
    new_tag: &str,
) -> Option<String> {
    if let Some(template) = def.asset_template.as_deref() {
        let asset = render_asset_template(template, new_tag);
        return Some(format!(
            "https://github.com/{repo_path}/releases/download/{new_tag}/{asset}"
        ));
    }
    let url = def.download_url.as_str();
    if url.contains("/releases/latest/download/") {
        return Some(url.to_string());
    }
    let marker = "/releases/download/";
    let (prefix, rest) = url.split_once(marker)?;
    let (old_tag, asset) = rest.split_once('/')?;
    if old_tag.is_empty() || asset.is_empty() {
        return None;
    }
    let old_bare = old_tag.strip_prefix(['v', 'V']).unwrap_or(old_tag);
    if !old_bare.is_empty()
        && asset
            .to_ascii_lowercase()
            .contains(&old_bare.to_ascii_lowercase())
    {
        return None;
    }
    Some(format!("{prefix}{marker}{new_tag}/{asset}"))
}

fn pick_matching_asset(
    def: &ModDefinition,
    tag_name: &str,
    assets: &[ReleaseAsset],
) -> Option<String> {
    if let Some(template) = def.asset_template.as_deref() {
        let rendered = render_asset_template(template, tag_name);
        if let Some(found) = assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&rendered))
        {
            return Some(found.browser_download_url.clone());
        }
    }
    let wanted_ext = match def.archive_kind {
        ArchiveKind::DirectDll => {
            if def.id == "vanillaLoader" {
                ".exe"
            } else {
                ".dll"
            }
        }
        ArchiveKind::TarGz => ".tar.gz",
        ArchiveKind::Zip => ".zip",
    };
    let exact_name = def
        .extract_files
        .first()
        .map(|(_, dest)| dest.as_str())
        .unwrap_or_default();
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(exact_name))
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(wanted_ext))
        })
        .map(|a| a.browser_download_url.clone())
}

pub async fn fetch_latest_mod_releases(_force: bool) -> HashMap<String, (String, String)> {
    let cached = load_mods_cache_file();
    let now = now_unix_secs();

    let Ok(client) = crate::core::transfer::http_client_builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    else {
        return load_cached_mod_releases();
    };

    let no_redirect_client = crate::core::transfer::http_client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .ok();

    let catalog = crate::core::catalogs::load_mods_catalog();
    let futs = catalog.iter().map(|def| {
        let client = client.clone();
        let no_redirect_client = no_redirect_client.clone();
        async move {
            let api_url = release_api_url(&def.repo_url)?;
            if let Ok(resp) = client.get(&api_url).send().await
                && resp.status().is_success()
                && let Ok(rel) = resp.json::<LatestReleaseResp>().await
            {
                let dl = pick_matching_asset(def, &rel.tag_name, &rel.assets)
                    .unwrap_or_else(|| def.download_url.clone());
                let version = if (rel.tag_name.eq_ignore_ascii_case("release")
                    || rel.tag_name.eq_ignore_ascii_case("latest"))
                    && !rel.name.trim().is_empty()
                {
                    rel.name.trim().to_string()
                } else {
                    rel.tag_name
                };
                return Some((
                    def.id.clone(),
                    CachedModRelease {
                        version,
                        download_url: dl,
                    },
                ));
            }

            let redirect_client = no_redirect_client?;
            let repo_path = def
                .repo_url
                .trim_end_matches('/')
                .strip_prefix("https://github.com/")?;
            let redirect_url = format!("https://github.com/{repo_path}/releases/latest");
            let resp = redirect_client.head(&redirect_url).send().await.ok()?;
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)?
                .to_str()
                .ok()?;
            let tag = loc.rsplit('/').next().filter(|s| !s.is_empty())?;
            if tag.eq_ignore_ascii_case("release") || tag.eq_ignore_ascii_case("latest") {
                return None;
            }
            let download_url = rewrite_github_release_url(def, repo_path, tag)?;
            Some((
                def.id.clone(),
                CachedModRelease {
                    version: tag.to_string(),
                    download_url,
                },
            ))
        }
    });

    let results = futures::future::join_all(futs).await;
    let mut next_releases = cached.releases;
    for item in results.into_iter().flatten() {
        next_releases.insert(item.0, item.1);
    }

    if !next_releases.is_empty() {
        let new_cache = ModReleaseCache {
            fetched_at_unix: now,
            releases: next_releases.clone(),
        };
        save_mods_cache_file(&new_cache);
    }

    next_releases
        .into_iter()
        .map(|(k, v)| (k, (v.version, v.download_url)))
        .collect()
}
