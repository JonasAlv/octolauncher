use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::config::{Preferences, SERVER, resolve_path_ci};
use crate::core::transfer::{self, DownloadOptions, HashAlgo, HashSpec};
use crate::core::updater::UpdateProgress;
use crate::platform;

#[derive(Debug, Clone, Deserialize)]
pub struct ForeverTorrentInfo {
    pub file: String,
    pub sha1: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForeverPieceFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForeverPiece {
    pub id: String,
    pub base: String,
    #[serde(default)]
    pub files: Vec<ForeverPieceFile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForeverManifest {
    pub version: String,
    pub torrent: ForeverTorrentInfo,
    #[serde(default)]
    pub config: Vec<String>,
    #[serde(default)]
    pub piece: Option<ForeverPiece>,
}

pub fn find_forever_exe(forever_dir: &Path) -> Option<PathBuf> {
    for rel in [
        &["WowClassic.exe"][..],
        &["_classic_era_", "WowClassic.exe"][..],
        &["WoW.exe"][..],
    ] {
        let candidate = resolve_path_ci(forever_dir, rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn is_valid_forever_dir(forever_dir: &Path) -> bool {
    forever_dir.is_dir() && find_forever_exe(forever_dir).is_some()
}

pub async fn fetch_forever_manifest() -> Result<ForeverManifest> {
    let feed_url = SERVER.endpoints.forever_feed_url.trim();
    if feed_url.is_empty() {
        bail!("Forever feed URL is not configured in server.toml");
    }
    let client = reqwest::Client::builder()
        .user_agent("octolauncher/0.1")
        .timeout(Duration::from_secs(12))
        .build()?;
    let resp = client
        .get(feed_url)
        .send()
        .await
        .context("Failed reaching Forever feed")?
        .error_for_status()
        .context("Forever feed returned HTTP error")?;
    let manifest: ForeverManifest = resp
        .json()
        .await
        .context("Failed parsing Forever manifest JSON")?;
    Ok(manifest)
}

fn piece_dir(forever_dir: &Path, piece_id: &str) -> PathBuf {
    forever_dir.join(".octo_piece").join(piece_id)
}

pub async fn sync_forever_client<F>(
    forever_dir: &Path,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(u64, u64)>
where
    F: FnMut(UpdateProgress) + Send,
{
    tokio::fs::create_dir_all(forever_dir).await?;
    let manifest = fetch_forever_manifest().await?;

    let feed_base = SERVER
        .endpoints
        .forever_feed_url
        .rsplit_once('/')
        .map(|(b, _)| b)
        .unwrap_or("http://forever-dl.octowow.st:18081/forever");

    let client = reqwest::Client::builder()
        .user_agent("octolauncher/0.1")
        .connect_timeout(Duration::from_secs(15))
        .build()?;

    let mut total_bytes = manifest.torrent.bytes;
    let mut done_bytes = 0u64;

    if let Some(ref piece) = manifest.piece {
        let p_dir = piece_dir(forever_dir, &piece.id);
        let piece_total = piece.files.len();
        for (idx, pf) in piece.files.iter().enumerate() {
            total_bytes = total_bytes.saturating_add(pf.size);
            let url = format!("{}/{}", piece.base.trim_end_matches('/'), pf.path);
            let dest = p_dir.join(&pf.path);
            on_progress(UpdateProgress {
                current_file: pf.path.clone(),
                files_done: idx,
                files_total: piece_total.max(1),
                bytes_done: done_bytes,
                bytes_total: total_bytes,
                speed: None,
            });
            done_bytes += transfer::download_to_file(
                &client,
                &url,
                &dest,
                DownloadOptions {
                    hash: Some(HashSpec {
                        algo: HashAlgo::Sha256,
                        expected_hex: &pf.sha256,
                    }),
                    expected_size: Some(pf.size),
                    skip_existing: true,
                    cancel: Some(&cancel),
                },
                |_| {},
            )
            .await?;
        }
    }

    let torrent_url = format!("{feed_base}/{}", manifest.torrent.file);
    let torrent_dest = forever_dir.join(".octo_forever.torrent");
    transfer::download_to_file(
        &client,
        &torrent_url,
        &torrent_dest,
        DownloadOptions {
            hash: Some(HashSpec {
                algo: HashAlgo::Sha1,
                expected_hex: &manifest.torrent.sha1,
            }),
            expected_size: None,
            skip_existing: true,
            cancel: Some(&cancel),
        },
        |_| {},
    )
    .await?;

    on_progress(UpdateProgress {
        current_file: format!("Forever {} (BitTorrent)", manifest.version),
        files_done: 0,
        files_total: 1,
        bytes_done: done_bytes,
        bytes_total: total_bytes,
        speed: None,
    });

    crate::core::torrent::download_torrent_url(
        forever_dir,
        &torrent_url,
        false,
        cancel,
        |done, total, _state, speed| {
            on_progress(UpdateProgress {
                current_file: format!("Forever {}", manifest.version),
                files_done: usize::from(done >= total && total > 0),
                files_total: 1,
                bytes_done: done,
                bytes_total: total.max(manifest.torrent.bytes),
                speed,
            });
        },
    )
    .await?;

    if !manifest.config.is_empty() {
        let wtf_dir = resolve_path_ci(forever_dir, &["WTF"]);
        tokio::fs::create_dir_all(&wtf_dir).await?;
        let cfg_path = resolve_path_ci(forever_dir, &["WTF", "Config.wtf"]);
        let existing = tokio::fs::read_to_string(&cfg_path)
            .await
            .unwrap_or_default();
        let mut lines: Vec<String> = existing.lines().map(ToString::to_string).collect();
        for entry in &manifest.config {
            if let Some(key) = entry.split_whitespace().nth(1) {
                lines.retain(|l| l.split_whitespace().nth(1) != Some(key));
            }
            lines.push(entry.clone());
        }
        let body = format!("{}\n", lines.join("\n"));
        tokio::fs::write(&cfg_path, body).await?;
    }

    Ok((manifest.torrent.bytes, total_bytes))
}

pub async fn launch_forever_client(prefs: &Preferences) -> Result<()> {
    let Some(dir_str) = prefs.forever_dir.as_deref() else {
        bail!("Forever client folder is not set");
    };
    let forever_dir = Path::new(dir_str);
    let Some(exe_path) = find_forever_exe(forever_dir) else {
        bail!("Forever executable not found in {}", forever_dir.display());
    };
    let rel_exe = exe_path
        .strip_prefix(forever_dir)
        .unwrap_or(&exe_path)
        .to_string_lossy()
        .into_owned();

    platform::launch_game(
        forever_dir,
        &rel_exe,
        prefs.use_proton,
        prefs.proton_path.as_deref().map(Path::new),
        prefs.proton_wayland,
        prefs.proton_wow64,
        &prefs.launch_args,
    )
    .await
}
