use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use crate::config::{SERVER, resolve_path_ci};
use crate::core::transfer::{self, DownloadOptions, HashAlgo, HashSpec};

const HD_CACHE_TTL_SECS: u64 = 6 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedHdFile {
    url: String,
    sha256: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct HdManifestCache {
    #[serde(default)]
    fetched_at_unix: u64,
    #[serde(default)]
    release: String,
    #[serde(default)]
    switch_zip_url: String,
    #[serde(default)]
    files: HashMap<String, CachedHdFile>,
}

#[derive(Debug, Deserialize)]
struct RemoteManifestFile {
    asset: String,
    #[serde(default)]
    url: Option<String>,
    sha256: String,
}

#[derive(Debug, Deserialize)]
struct RemoteManifestComponent {
    #[serde(default)]
    files: Vec<RemoteManifestFile>,
}

#[derive(Debug, Deserialize)]
struct RemoteManifest {
    release: String,
    #[serde(default)]
    components: Vec<RemoteManifestComponent>,
}

fn hd_cache_path() -> Result<PathBuf> {
    Ok(crate::config::app_cache_dir()?.join("hd_packs_cache.toml"))
}

fn load_hd_cache_file() -> HdManifestCache {
    let Ok(path) = hd_cache_path() else {
        return HdManifestCache::default();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return HdManifestCache::default();
    };
    toml::from_str(&raw).unwrap_or_default()
}

fn save_hd_cache_file(cache: &HdManifestCache) {
    let Ok(path) = hd_cache_path() else {
        return;
    };
    let _ = crate::config::save_toml_atomic(&path, cache);
}

pub fn load_cached_hd_release() -> Option<String> {
    let r = load_hd_cache_file().release;
    (!r.is_empty()).then_some(r)
}

pub async fn fetch_latest_hd_manifest(force: bool) -> Option<String> {
    let cached = load_hd_cache_file();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if !force
        && !cached.release.is_empty()
        && now.saturating_sub(cached.fetched_at_unix) < HD_CACHE_TTL_SECS
    {
        return Some(cached.release);
    }

    let client = crate::core::transfer::http_client_builder()
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;
    let resp = client
        .get(&SERVER.endpoints.hd_manifest_url)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return (!cached.release.is_empty()).then_some(cached.release);
    }
    let manifest: RemoteManifest = resp.json().await.ok()?;
    let mut files = HashMap::new();
    for comp in manifest.components {
        for f in comp.files {
            if let Some(url) = f.url {
                files.insert(
                    f.asset,
                    CachedHdFile {
                        url,
                        sha256: f.sha256,
                    },
                );
            }
        }
    }
    let release = manifest.release;
    let switch_zip_url = format!(
        "https://github.com/fmustafayaman/OctoWoW-HD-Switch/releases/download/{release}/OctoWoW-HD-Switch-{release}.zip"
    );
    let next = HdManifestCache {
        fetched_at_unix: now,
        release: release.clone(),
        switch_zip_url,
        files,
    };
    save_hd_cache_file(&next);
    Some(release)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HdPackFile {
    pub label: String,
    pub install_as: String,
    #[serde(default)]
    pub size_label: String,
    pub url: String,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HdPackDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub size_label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub includes_hd_switch: bool,
    #[serde(default)]
    pub requires_vanilla_helpers: bool,
    #[serde(default)]
    pub replaces: Vec<String>,
    #[serde(default)]
    pub files: Vec<HdPackFile>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<bool>,
    #[serde(skip)]
    pub is_custom: bool,
}

#[derive(Debug, Clone)]
pub struct HdPackProgress {
    pub pack_name: String,
    pub file_name: String,
    pub file_idx: usize,
    pub file_total: usize,
    pub fraction: f32,
}

pub fn derive_individual_files(packs: &[HdPackDef]) -> Vec<HdPackFile> {
    let mut out = Vec::new();
    for pack in packs {
        for file in &pack.files {
            out.push(file.clone());
        }
    }
    out
}

#[derive(Debug, Default, Clone)]
pub struct HdDiskState {
    active_lower: HashSet<String>,
    parked_lower: HashSet<String>,
}

impl HdDiskState {
    pub fn scan(client_dir: &Path) -> Self {
        let mut state = Self::default();
        let data_dir = resolve_path_ci(client_dir, &["Data"]);
        let Ok(entries) = std::fs::read_dir(data_dir) else {
            return state;
        };
        for entry in entries.flatten() {
            if !entry.path().is_file() {
                continue;
            }
            let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if let Some(base) = lower.strip_suffix(".disabled") {
                state.parked_lower.insert(base.to_string());
            } else {
                state.active_lower.insert(lower);
            }
        }
        state
    }

    pub fn is_file_active(&self, install_as: &str) -> bool {
        self.active_lower.contains(&install_as.to_ascii_lowercase())
    }

    pub fn is_file_parked(&self, install_as: &str) -> bool {
        self.parked_lower.contains(&install_as.to_ascii_lowercase())
    }

    pub fn is_file_on_disk(&self, install_as: &str) -> bool {
        self.is_file_active(install_as) || self.is_file_parked(install_as)
    }

    pub fn is_pack_installed(&self, pack: &HdPackDef) -> bool {
        if pack.id == "ultra-hd" {
            return self.is_file_active("patch-U.mpq") && self.is_file_active("Patch-V.mpq");
        }
        pack.files
            .iter()
            .all(|f| self.is_file_active(&f.install_as))
    }

    pub fn is_pack_on_disk(&self, pack: &HdPackDef) -> bool {
        if pack.id == "ultra-hd" {
            return self.is_file_on_disk("patch-U.mpq") || self.is_file_on_disk("Patch-V.mpq");
        }
        pack.files
            .iter()
            .any(|f| self.is_file_on_disk(&f.install_as))
    }
}

pub fn is_file_active(client_dir: &Path, install_as: &str) -> bool {
    resolve_path_ci(client_dir, &["Data", install_as]).is_file()
}

pub fn is_file_parked(client_dir: &Path, install_as: &str) -> bool {
    let disabled = format!("{install_as}.disabled");
    resolve_path_ci(client_dir, &["Data", &disabled]).is_file()
}

pub fn is_file_on_disk(client_dir: &Path, install_as: &str) -> bool {
    is_file_active(client_dir, install_as) || is_file_parked(client_dir, install_as)
}

struct FileSyncCtx<'a> {
    client_dir: &'a Path,
    data_dir: &'a Path,
    client: &'a reqwest::Client,
    cancel: &'a AtomicBool,
    cache: &'a HdManifestCache,
}

fn resolve_file_source<'a>(
    cache: &'a HdManifestCache,
    file_def: &'a HdPackFile,
) -> (&'a str, &'a str) {
    let asset_key = if file_def.install_as == "patch-T.mpq" && file_def.label.contains("Ultra") {
        "patch-T-ultra.mpq"
    } else {
        file_def.install_as.as_str()
    };
    if let Some(entry) = cache.files.get(asset_key) {
        (entry.url.as_str(), entry.sha256.as_str())
    } else {
        (file_def.url.as_str(), file_def.sha256.as_str())
    }
}

const MAX_CONCURRENT_HD_DOWNLOADS: usize = 3;
const PATCH_T_STANDARD_BACKUP: &str = "patch-T.mpq.standard";
const PATCH_T_ULTRA_BACKUP: &str = "patch-T.mpq.ultra";

fn original_backup_name(install_as: &str) -> String {
    format!("{install_as}.original")
}

fn should_backup_original(install_as: &str) -> bool {
    !install_as.eq_ignore_ascii_case("patch-T.mpq")
}

async fn backup_original_if_needed(
    client_dir: &Path,
    data_dir: &Path,
    install_as: &str,
    existing: &Path,
    hash: Option<HashSpec<'_>>,
) -> Result<bool> {
    if !should_backup_original(install_as) || !existing.is_file() {
        return Ok(false);
    }
    let backup_name = original_backup_name(install_as);
    let backup_existing = resolve_path_ci(client_dir, &["Data", &backup_name]);
    if backup_existing.is_file() {
        return Ok(false);
    }
    if let Some(spec) = hash
        && transfer::verify_file_hash(existing, spec)
            .await
            .unwrap_or(false)
    {
        return Ok(false);
    }
    let backup_dest = data_dir.join(backup_name);
    tokio::fs::rename(existing, &backup_dest).await?;
    tracing::info!(
        "Backed up original client file {} -> {}",
        existing.display(),
        backup_dest.display()
    );
    Ok(true)
}

async fn ensure_single_file<F>(
    ctx: &FileSyncCtx<'_>,
    file_def: &HdPackFile,
    on_file_progress: F,
) -> Result<()>
where
    F: Fn(f32) + Send + Sync,
{
    let FileSyncCtx {
        client_dir,
        data_dir,
        client,
        cancel,
        cache,
    } = *ctx;
    let (file_url, expected_sha256) = resolve_file_source(cache, file_def);
    let dest = data_dir.join(&file_def.install_as);
    let disabled_name = format!("{}.disabled", file_def.install_as);
    let parked = resolve_path_ci(client_dir, &["Data", &disabled_name]);
    let existing = resolve_path_ci(client_dir, &["Data", &file_def.install_as]);
    let hash = (!expected_sha256.is_empty()).then_some(HashSpec {
        algo: HashAlgo::Sha256,
        expected_hex: expected_sha256,
    });

    if parked.is_file() {
        if existing.is_file() {
            let backed_up = backup_original_if_needed(
                client_dir,
                data_dir,
                &file_def.install_as,
                &existing,
                hash,
            )
            .await?;
            if backed_up || !existing.is_file() {
                tokio::fs::rename(&parked, &dest).await?;
            }
        } else {
            tokio::fs::rename(&parked, &dest).await?;
        }
    }

    let current = resolve_path_ci(client_dir, &["Data", &file_def.install_as]);
    if current.is_file()
        && let Some(spec) = hash
        && transfer::verify_file_hash(&current, spec)
            .await
            .unwrap_or(false)
    {
        on_file_progress(1.0);
        return Ok(());
    }

    let backed_up =
        backup_original_if_needed(client_dir, data_dir, &file_def.install_as, &current, hash)
            .await?;
    let download_result = transfer::download_to_file(
        client,
        file_url,
        &dest,
        DownloadOptions {
            hash,
            expected_size: None,
            skip_existing: false,
            cancel: Some(cancel),
        },
        |p| on_file_progress(p.fraction),
    )
    .await;
    if let Err(err) = download_result {
        if backed_up && !dest.is_file() {
            let backup_name = original_backup_name(&file_def.install_as);
            let backup_path = resolve_path_ci(client_dir, &["Data", &backup_name]);
            if backup_path.is_file() {
                let _ = tokio::fs::rename(&backup_path, &current).await;
            }
        }
        return Err(err);
    }
    if current.is_file() && current != dest {
        let _ = tokio::fs::remove_file(&current).await;
    }
    Ok(())
}

fn is_ultra_active(client_dir: &Path) -> bool {
    is_file_active(client_dir, "patch-U.mpq") || is_file_active(client_dir, "Patch-V.mpq")
}

async fn prepare_patch_t_for_pack(
    client_dir: &Path,
    data_dir: &Path,
    pack: &HdPackDef,
    cache: &HdManifestCache,
) -> Result<()> {
    if pack
        .replaces
        .iter()
        .any(|r| r.eq_ignore_ascii_case("patch-T.mpq"))
    {
        let active_t = resolve_path_ci(client_dir, &["Data", "patch-T.mpq"]);
        let ultra_sha = pack
            .files
            .iter()
            .find(|f| f.install_as.eq_ignore_ascii_case("patch-T.mpq"))
            .map(|f| resolve_file_source(cache, f).1)
            .unwrap_or("");
        if active_t.is_file() && !ultra_sha.is_empty() {
            let is_already_ultra = transfer::verify_file_hash(
                &active_t,
                HashSpec {
                    algo: HashAlgo::Sha256,
                    expected_hex: ultra_sha,
                },
            )
            .await
            .unwrap_or(false);
            if !is_already_ultra {
                let backup = data_dir.join(PATCH_T_STANDARD_BACKUP);
                let _ = tokio::fs::rename(&active_t, &backup).await;
            }
        }
        let parked_ultra = resolve_path_ci(client_dir, &["Data", PATCH_T_ULTRA_BACKUP]);
        let current_t = resolve_path_ci(client_dir, &["Data", "patch-T.mpq"]);
        if parked_ultra.is_file() && !current_t.is_file() {
            let _ = tokio::fs::rename(&parked_ultra, data_dir.join("patch-T.mpq")).await;
        }
    } else if pack.id == "octowow-hd-core" && !is_ultra_active(client_dir) {
        let parked_std = resolve_path_ci(client_dir, &["Data", PATCH_T_STANDARD_BACKUP]);
        let current_t = resolve_path_ci(client_dir, &["Data", "patch-T.mpq"]);
        if parked_std.is_file() && !current_t.is_file() {
            let _ = tokio::fs::rename(&parked_std, data_dir.join("patch-T.mpq")).await;
        }
    }
    Ok(())
}

async fn ensure_vanilla_helpers_enabled(client_dir: &Path) -> Result<()> {
    let dll = resolve_path_ci(client_dir, &["VanillaHelpers.dll"]);
    if dll.is_file() {
        crate::core::mods::set_dll_enabled(client_dir, "VanillaHelpers.dll", true)?;
        return Ok(());
    }
    if let Some(def) = crate::core::catalogs::load_mods_catalog()
        .into_iter()
        .find(|m| m.id == "vanillaHelpers")
    {
        crate::core::mods::install_mod(client_dir, &def).await?;
    }
    Ok(())
}

pub async fn install_pack<F>(
    client_dir: &Path,
    pack: &HdPackDef,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<()>
where
    F: FnMut(HdPackProgress) + Send,
{
    let data_dir = resolve_path_ci(client_dir, &["Data"]);
    tokio::fs::create_dir_all(&data_dir).await?;

    let client = crate::core::transfer::http_client_builder().build()?;
    let cache = load_hd_cache_file();
    prepare_patch_t_for_pack(client_dir, &data_dir, pack, &cache).await?;

    let files_to_sync: Vec<HdPackFile> = pack
        .files
        .iter()
        .filter(|f| {
            !(pack.id == "octowow-hd-core"
                && f.install_as.eq_ignore_ascii_case("patch-T.mpq")
                && is_ultra_active(client_dir))
        })
        .cloned()
        .collect();
    let total_files = files_to_sync.len();

    let ctx = FileSyncCtx {
        client_dir,
        data_dir: &data_dir,
        client: &client,
        cancel: &cancel,
        cache: &cache,
    };

    let progress_state = std::sync::Mutex::new((vec![0.0_f32; total_files], on_progress));
    let mut stream = futures::stream::iter(files_to_sync.into_iter().enumerate())
        .map(|(idx, file_def)| {
            let ctx = &ctx;
            let progress_state = &progress_state;
            let pack_name = pack.name.as_str();
            async move {
                ensure_single_file(ctx, &file_def, |file_frac| {
                    if let Ok(mut guard) = progress_state.lock() {
                        guard.0[idx] = file_frac;
                        let sum: f32 = guard.0.iter().sum();
                        let done = guard.0.iter().filter(|&&f| f >= 1.0).count();
                        let overall = sum / total_files.max(1) as f32;
                        (guard.1)(HdPackProgress {
                            pack_name: pack_name.to_string(),
                            file_name: file_def.install_as.clone(),
                            file_idx: done.min(total_files),
                            file_total: total_files,
                            fraction: overall.clamp(0.0, 1.0),
                        });
                    }
                })
                .await
            }
        })
        .buffer_unordered(MAX_CONCURRENT_HD_DOWNLOADS);

    while let Some(res) = stream.next().await {
        res?;
    }

    if pack.includes_hd_switch {
        let zip_url = if cache.switch_zip_url.is_empty() {
            SERVER.endpoints.hd_switch_zip_url.as_str()
        } else {
            cache.switch_zip_url.as_str()
        };
        install_hd_switch(client_dir, &client, zip_url).await?;
    }

    if pack.requires_vanilla_helpers {
        ensure_vanilla_helpers_enabled(client_dir).await?;
    }

    Ok(())
}

pub async fn enable_single_file<F>(
    client_dir: &Path,
    file_def: &HdPackFile,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<()>
where
    F: FnMut(HdPackProgress) + Send,
{
    let data_dir = resolve_path_ci(client_dir, &["Data"]);
    tokio::fs::create_dir_all(&data_dir).await?;
    let client = crate::core::transfer::http_client_builder().build()?;
    let cache = load_hd_cache_file();
    let ctx = FileSyncCtx {
        client_dir,
        data_dir: &data_dir,
        client: &client,
        cancel: &cancel,
        cache: &cache,
    };
    let cb = std::sync::Mutex::new(on_progress);
    ensure_single_file(&ctx, file_def, |frac| {
        if let Ok(mut guard) = cb.lock() {
            guard(HdPackProgress {
                pack_name: file_def.label.to_string(),
                file_name: file_def.install_as.to_string(),
                file_idx: usize::from(frac >= 1.0),
                file_total: 1,
                fraction: frac,
            });
        }
    })
    .await
}

fn restore_original_if_present(client_dir: &Path, data_dir: &Path, install_as: &str) -> Result<()> {
    if !should_backup_original(install_as) {
        return Ok(());
    }
    let backup_name = original_backup_name(install_as);
    let backup = resolve_path_ci(client_dir, &["Data", &backup_name]);
    let active = resolve_path_ci(client_dir, &["Data", install_as]);
    if backup.is_file() && !active.is_file() {
        std::fs::rename(&backup, data_dir.join(install_as))?;
        tracing::info!("Restored original client file {install_as}");
    }
    Ok(())
}

fn is_hd_core_active(client_dir: &Path) -> bool {
    is_file_active(client_dir, "patch-C.mpq")
        || is_file_active(client_dir, "Patch-H.mpq")
        || is_file_active(client_dir, "patch-Z.mpq")
}

pub fn disable_single_file(client_dir: &Path, install_as: &str) -> Result<()> {
    let data_dir = resolve_path_ci(client_dir, &["Data"]);
    let active = resolve_path_ci(client_dir, &["Data", install_as]);
    if active.is_file() {
        let disabled_name = format!("{install_as}.disabled");
        let parked = resolve_path_ci(client_dir, &["Data", &disabled_name]);
        if parked.is_file() && parked != active {
            let active_len = std::fs::metadata(&active).map(|m| m.len()).unwrap_or(0);
            let parked_len = std::fs::metadata(&parked).map(|m| m.len()).unwrap_or(0);
            if parked_len > active_len {
                std::fs::remove_file(&active)?;
            } else {
                std::fs::remove_file(&parked)?;
                let parent = active.parent().unwrap_or(&data_dir);
                std::fs::rename(&active, parent.join(disabled_name))?;
            }
        } else {
            let parent = active.parent().unwrap_or(&data_dir);
            std::fs::rename(&active, parent.join(disabled_name))?;
        }
    }
    restore_original_if_present(client_dir, &data_dir, install_as)?;
    Ok(())
}

pub fn delete_single_file(client_dir: &Path, install_as: &str) -> Result<()> {
    let data_dir = resolve_path_ci(client_dir, &["Data"]);
    let active = resolve_path_ci(client_dir, &["Data", install_as]);
    if active.is_file() {
        std::fs::remove_file(&active)?;
    }
    let disabled_name = format!("{install_as}.disabled");
    let parked = resolve_path_ci(client_dir, &["Data", &disabled_name]);
    if parked.is_file() {
        std::fs::remove_file(&parked)?;
    }
    restore_original_if_present(client_dir, &data_dir, install_as)?;
    Ok(())
}

async fn install_hd_switch(
    client_dir: &Path,
    client: &reqwest::Client,
    zip_url: &str,
) -> Result<()> {
    let bytes = client
        .get(zip_url)
        .send()
        .await
        .context("Failed downloading OctoWoW-HD-Switch")?
        .error_for_status()
        .context("HTTP error downloading OctoWoW-HD-Switch")?
        .bytes()
        .await?;

    let client_dir_owned = client_dir.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes))
            .context("Failed to open OctoWoW-HD-Switch zip")?;
        let addon_dir = crate::core::addons::addons_dir(&client_dir_owned).join("HDSwitch");
        std::fs::create_dir_all(&addon_dir)?;

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().replace('\\', "/");
            if let Some((_, rel_addon)) = name.split_once("/Interface/AddOns/HDSwitch/")
                && !rel_addon.is_empty()
                && !rel_addon.contains("..")
            {
                let out_path = addon_dir.join(rel_addon);
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = std::fs::File::create(&out_path)?;
                std::io::copy(&mut entry, &mut out)?;
            } else if name.ends_with("/mods/HDToggle.dll") {
                let mods_dir = resolve_path_ci(&client_dir_owned, &["mods"]);
                std::fs::create_dir_all(&mods_dir)?;
                let mut out = std::fs::File::create(mods_dir.join("HDToggle.dll"))?;
                std::io::copy(&mut entry, &mut out)?;
            }
        }
        let legacy_dll = resolve_path_ci(&client_dir_owned, &["HDToggle.dll"]);
        if legacy_dll.is_file() {
            let _ = std::fs::remove_file(&legacy_dll);
        }
        let _ = crate::core::mods::set_dll_enabled(&client_dir_owned, "HDToggle.dll", false);
        crate::core::mods::set_dll_enabled(&client_dir_owned, "mods/HDToggle.dll", true)?;
        Ok(())
    })
    .await??;

    Ok(())
}

pub fn disable_pack(client_dir: &Path, pack: &HdPackDef) -> Result<()> {
    if pack.id == "ultra-hd" {
        disable_single_file(client_dir, "patch-U.mpq")?;
        disable_single_file(client_dir, "Patch-V.mpq")?;
        let active_t = resolve_path_ci(client_dir, &["Data", "patch-T.mpq"]);
        let data_dir = resolve_path_ci(client_dir, &["Data"]);
        if active_t.is_file() {
            let backup_ultra = data_dir.join(PATCH_T_ULTRA_BACKUP);
            if backup_ultra.is_file() {
                let _ = std::fs::remove_file(&backup_ultra);
            }
            std::fs::rename(&active_t, backup_ultra)?;
        }
        let parked_std = resolve_path_ci(client_dir, &["Data", PATCH_T_STANDARD_BACKUP]);
        if parked_std.is_file() && is_hd_core_active(client_dir) {
            std::fs::rename(&parked_std, data_dir.join("patch-T.mpq"))?;
        }
        return Ok(());
    }
    let ultra_on = is_ultra_active(client_dir);
    for file_def in &pack.files {
        if pack.id == "octowow-hd-core"
            && ultra_on
            && file_def.install_as.eq_ignore_ascii_case("patch-T.mpq")
        {
            continue;
        }
        disable_single_file(client_dir, &file_def.install_as)?;
    }
    if pack.includes_hd_switch {
        let _ = crate::core::mods::set_dll_enabled(client_dir, "HDToggle.dll", false);
        let _ = crate::core::mods::set_dll_enabled(client_dir, "mods/HDToggle.dll", false);
        let _ = crate::core::addons::remove_addon(client_dir, "HDSwitch");
    }
    Ok(())
}

pub fn delete_pack(client_dir: &Path, pack: &HdPackDef) -> Result<()> {
    if pack.id == "ultra-hd" {
        delete_single_file(client_dir, "patch-U.mpq")?;
        delete_single_file(client_dir, "Patch-V.mpq")?;
        let parked_ultra = resolve_path_ci(client_dir, &["Data", PATCH_T_ULTRA_BACKUP]);
        if parked_ultra.is_file() {
            std::fs::remove_file(&parked_ultra)?;
        }
        let active_t = resolve_path_ci(client_dir, &["Data", "patch-T.mpq"]);
        let parked_std = resolve_path_ci(client_dir, &["Data", PATCH_T_STANDARD_BACKUP]);
        let data_dir = resolve_path_ci(client_dir, &["Data"]);
        if parked_std.is_file() && is_hd_core_active(client_dir) {
            if active_t.is_file() {
                std::fs::remove_file(&active_t)?;
            }
            std::fs::rename(&parked_std, data_dir.join("patch-T.mpq"))?;
        } else if active_t.is_file() {
            let cache = load_hd_cache_file();
            let ultra_sha = pack
                .files
                .iter()
                .find(|f| f.install_as.eq_ignore_ascii_case("patch-T.mpq"))
                .map(|f| resolve_file_source(&cache, f).1)
                .unwrap_or("");
            if !ultra_sha.is_empty()
                && transfer::file_hash(&active_t, HashAlgo::Sha256)
                    .is_ok_and(|h| h.eq_ignore_ascii_case(ultra_sha))
            {
                std::fs::remove_file(&active_t)?;
            }
        }
        return Ok(());
    }
    let ultra_on = is_ultra_active(client_dir);
    for file_def in &pack.files {
        if pack.id == "octowow-hd-core"
            && ultra_on
            && file_def.install_as.eq_ignore_ascii_case("patch-T.mpq")
        {
            let parked_std = resolve_path_ci(client_dir, &["Data", PATCH_T_STANDARD_BACKUP]);
            if parked_std.is_file() {
                std::fs::remove_file(&parked_std)?;
            }
            continue;
        }
        delete_single_file(client_dir, &file_def.install_as)?;
    }
    if pack.includes_hd_switch {
        let _ = crate::core::mods::set_dll_enabled(client_dir, "HDToggle.dll", false);
        let _ = crate::core::mods::set_dll_enabled(client_dir, "mods/HDToggle.dll", false);
        for rel in [&["mods", "HDToggle.dll"][..], &["HDToggle.dll"][..]] {
            let dll = resolve_path_ci(client_dir, rel);
            if dll.is_file() {
                std::fs::remove_file(&dll)?;
            }
        }
        crate::core::addons::remove_addon(client_dir, "HDSwitch")?;
    }
    Ok(())
}
