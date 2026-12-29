use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::core::transfer::{self, DownloadOptions, HashAlgo, HashSpec};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

fn releases_api_url() -> String {
    format!(
        "https://api.github.com/repos/{}/releases/latest",
        crate::config::SERVER.github_repo
    )
}

#[derive(Debug, Clone)]
pub enum UpdateOutcome {
    UpToDate(String),
    UpdatedAndRestarted,
}

#[derive(Debug, Clone, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LatestRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

pub fn current_binary_path() -> Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(appimage) = std::env::var_os("APPIMAGE")
        && !appimage.is_empty()
    {
        return Ok(PathBuf::from(appimage));
    }
    std::env::current_exe().context("Could not determine launcher executable path")
}

pub fn old_backup_path(bin_path: &Path) -> PathBuf {
    let mut os = OsString::from(bin_path.as_os_str());
    os.push("_old");
    PathBuf::from(os)
}

pub fn cleanup_old_binary() {
    let Ok(bin_path) = current_binary_path() else {
        return;
    };
    let old_path = old_backup_path(&bin_path);
    if !old_path.is_file() {
        return;
    }
    for _ in 0..10 {
        if std::fs::remove_file(&old_path).is_ok() || !old_path.is_file() {
            tracing::info!("Cleaned up old launcher binary: {}", old_path.display());
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn pick_platform_asset(assets: &[ReleaseAsset]) -> Option<&ReleaseAsset> {
    let arch = std::env::consts::ARCH.to_ascii_lowercase();
    let target_ext = if cfg!(target_os = "windows") {
        ".exe"
    } else {
        ".appimage"
    };

    assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(target_ext) && lower.contains(&arch)
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(target_ext))
        })
}

async fn resolve_remote_sha256(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    assets: &[ReleaseAsset],
) -> Option<String> {
    if let Some(ref digest) = asset.digest
        && let Some(hex) = digest.strip_prefix("sha256:")
        && hex.len() == 64
    {
        return Some(hex.to_string());
    }
    let sha_name = format!("{}.sha256", asset.name);
    let sha_asset = assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&sha_name))?;
    let text = client
        .get(&sha_asset.browser_download_url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .text()
        .await
        .ok()?;
    text.split_whitespace()
        .next()
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_string)
}

struct ReleaseCheck {
    client: reqwest::Client,
    bin_path: PathBuf,
    tag_name: String,
    asset: ReleaseAsset,
    remote_sha256: Option<String>,
    is_up_to_date: bool,
}

async fn fetch_release_check() -> Result<ReleaseCheck> {
    let bin_path = current_binary_path()?;
    let local_sha256 = tokio::task::spawn_blocking({
        let p = bin_path.clone();
        move || transfer::file_hash(&p, HashAlgo::Sha256)
    })
    .await??;

    let client = crate::core::transfer::http_client_builder()
        .timeout(Duration::from_secs(30))
        .build()?;

    let release: LatestRelease = match client.get(releases_api_url()).send().await {
        Ok(resp) if resp.status().is_success() => resp
            .json()
            .await
            .context("Failed to parse GitHub release JSON")?,
        _ => {
            let tag_name = fetch_latest_tag_redirect().await?;
            let asset_name = if cfg!(target_os = "windows") {
                "octolauncher.exe"
            } else {
                "octolauncher.AppImage"
            };
            let base = format!(
                "https://github.com/{}/releases/download/{tag_name}",
                crate::config::SERVER.github_repo
            );
            LatestRelease {
                tag_name,
                assets: vec![ReleaseAsset {
                    name: asset_name.to_string(),
                    browser_download_url: format!("{base}/{asset_name}"),
                    digest: None,
                }],
            }
        }
    };

    let asset = pick_platform_asset(&release.assets)
        .with_context(|| {
            format!(
                "No matching release asset found for {} in {}",
                std::env::consts::ARCH,
                release.tag_name
            )
        })?
        .clone();

    let remote_sha256 = resolve_remote_sha256(&client, &asset, &release.assets).await;
    let remote_ver = release.tag_name.trim_start_matches('v');
    let is_up_to_date = match remote_sha256 {
        Some(ref expected) => expected.eq_ignore_ascii_case(&local_sha256),
        None => remote_ver == CURRENT_VERSION,
    };

    Ok(ReleaseCheck {
        client,
        bin_path,
        tag_name: release.tag_name,
        asset,
        remote_sha256,
        is_up_to_date,
    })
}

async fn fetch_latest_tag_redirect() -> Result<String> {
    let url = format!(
        "https://github.com/{}/releases/latest",
        crate::config::SERVER.github_repo
    );
    let client = crate::core::transfer::http_client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()?;
    let resp = client
        .head(&url)
        .send()
        .await
        .context("Failed to check latest GitHub release")?;
    let loc = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .context("Missing redirect Location header from GitHub releases/latest")?;
    let tag = loc
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .context("Could not parse release tag from redirect URL")?;
    Ok(tag.to_string())
}

pub async fn check_for_update() -> Result<Option<String>> {
    let tag = fetch_latest_tag_redirect().await?;
    let remote_ver = tag.trim_start_matches('v');
    Ok((remote_ver != CURRENT_VERSION).then_some(tag))
}

pub async fn check_and_apply_update<F>(mut on_progress: F) -> Result<UpdateOutcome>
where
    F: FnMut(f32) + Send,
{
    let check = fetch_release_check().await?;
    if check.is_up_to_date {
        return Ok(UpdateOutcome::UpToDate(check.tag_name));
    }

    let bin_path = check.bin_path;
    let mut new_os = OsString::from(bin_path.as_os_str());
    new_os.push(".new");
    let new_path = PathBuf::from(new_os);

    transfer::download_to_file(
        &check.client,
        &check.asset.browser_download_url,
        &new_path,
        DownloadOptions {
            hash: check.remote_sha256.as_deref().map(|hex| HashSpec {
                algo: HashAlgo::Sha256,
                expected_hex: hex,
            }),
            expected_size: None,
            skip_existing: false,
            cancel: None,
        },
        |p| on_progress(p.fraction),
    )
    .await?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new_path, std::fs::Permissions::from_mode(0o755))?;
    }

    let old_path = old_backup_path(&bin_path);
    if old_path.is_file() {
        let _ = std::fs::remove_file(&old_path);
    }

    std::fs::rename(&bin_path, &old_path)
        .with_context(|| format!("Failed moving current binary to {}", old_path.display()))?;
    if let Err(err) = std::fs::rename(&new_path, &bin_path) {
        let _ = std::fs::rename(&old_path, &bin_path);
        return Err(err).with_context(|| {
            format!("Failed installing updated binary at {}", bin_path.display())
        });
    }

    let mut cmd = std::process::Command::new(&bin_path);
    cmd.arg("--restarted")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().with_context(|| {
        format!(
            "Updated binary installed, but failed to restart {}",
            bin_path.display()
        )
    })?;

    Ok(UpdateOutcome::UpdatedAndRestarted)
}
