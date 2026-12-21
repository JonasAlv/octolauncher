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
pub struct ForeverGameInfo {
    #[serde(default)]
    pub folder: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForeverManifest {
    pub version: String,
    #[serde(default)]
    pub game: Option<ForeverGameInfo>,
    pub torrent: ForeverTorrentInfo,
    #[serde(default)]
    pub config: Vec<String>,
    #[serde(default)]
    pub piece: Option<ForeverPiece>,
}

fn resolve_piece_file_url(feed_base: &str, piece_base: &str, rel_path: &str) -> String {
    let base = if piece_base.starts_with("http://") || piece_base.starts_with("https://") {
        piece_base.trim_end_matches('/').to_string()
    } else {
        format!(
            "{}/{}",
            feed_base.trim_end_matches('/'),
            piece_base.trim_matches('/')
        )
    };
    format!("{base}/{}", rel_path.trim_start_matches('/'))
}

pub fn find_forever_exe(forever_dir: &Path) -> Option<PathBuf> {
    for rel in [
        &["_forever_", "Wow.exe"][..],
        &["Wow.exe"][..],
        &["WowClassic.exe"][..],
        &["_classic_era_", "WowClassic.exe"][..],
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
    let client = crate::core::transfer::http_client_builder()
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

    let client = crate::core::transfer::http_client_builder()
        .connect_timeout(Duration::from_secs(15))
        .build()?;

    let mut total_bytes = manifest.torrent.bytes;
    let mut done_bytes = 0u64;

    if let Some(ref piece) = manifest.piece {
        let p_dir = piece_dir(forever_dir, &piece.id);
        let piece_total = piece.files.len();
        for (idx, pf) in piece.files.iter().enumerate() {
            total_bytes = total_bytes.saturating_add(pf.size);
            let url = resolve_piece_file_url(feed_base, &piece.base, &pf.path);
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
        let game_folder = manifest
            .game
            .as_ref()
            .map(|g| g.folder.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("_forever_");
        let game_root = find_forever_exe(forever_dir)
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(|| resolve_path_ci(forever_dir, &[game_folder]));
        let wtf_dir = resolve_path_ci(&game_root, &["WTF"]);
        tokio::fs::create_dir_all(&wtf_dir).await?;
        let cfg_path = resolve_path_ci(&game_root, &["WTF", "Config.wtf"]);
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
    let game_dir = exe_path.parent().unwrap_or(forever_dir);
    let exe_name = exe_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Wow.exe".to_string());

    platform::launch_game(
        game_dir,
        &exe_name,
        prefs.use_proton,
        prefs.proton_path.as_deref().map(Path::new),
        prefs.proton_wayland,
        prefs.proton_wow64,
        &prefs.launch_args,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_piece_url_handles_relative_and_absolute_bases() {
        assert_eq!(
            resolve_piece_file_url(
                "http://forever-dl.octowow.st:18081/forever",
                "piece/PROD70938-abc/",
                "bundle/GWNativeBridge.dll"
            ),
            "http://forever-dl.octowow.st:18081/forever/piece/PROD70938-abc/bundle/GWNativeBridge.dll"
        );
        assert_eq!(
            resolve_piece_file_url(
                "http://forever-dl.octowow.st:18081/forever",
                "https://cdn.example.com/piece/",
                "svptr-install.exe"
            ),
            "https://cdn.example.com/piece/svptr-install.exe"
        );
    }

    #[test]
    fn manifest_parses_live_forever_shape() -> Result<()> {
        let raw = r#"{
            "version": "2026.12.20-b70938-prod8",
            "game": { "folder": "_forever_", "exe": "Wow.exe" },
            "torrent": { "file": "forever.torrent", "sha1": "abc", "bytes": 100 },
            "config": ["SET GxApi \"D3D11\""],
            "piece": {
                "id": "PROD70938",
                "base": "piece/PROD70938/",
                "files": [{ "path": "svptr-install.exe", "size": 10, "sha256": "def" }]
            }
        }"#;
        let m: ForeverManifest = serde_json::from_str(raw)?;
        assert_eq!(
            m.game.as_ref().map(|g| g.folder.as_str()),
            Some("_forever_")
        );
        assert_eq!(m.piece.as_ref().map(|p| p.files.len()), Some(1));
        Ok(())
    }
}
