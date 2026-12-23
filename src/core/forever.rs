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

const FOREVER_MARKER: &str = ".octo-forever";
const SVPTR_INSTALLER: &str = "svptr-install.exe";
const FOREVER_PORTAL_LINE: &str = "SET portal \"127.0.0.1\"";

fn piece_dir(forever_dir: &Path, piece_id: &str) -> PathBuf {
    forever_dir.join(".octo_piece").join(piece_id)
}

fn format_svptr_error(out: &str, fallback: &str) -> String {
    for line in out.lines() {
        let trimmed = line.trim();
        if let Some(detail) = trimmed
            .strip_prefix("svptr: REFUSED:")
            .or_else(|| trimmed.strip_prefix("svptr: VERIFY FAILED:"))
        {
            return format!("{fallback} ({})", detail.trim());
        }
    }
    fallback.to_string()
}

fn format_initial_forever_config(lines: &[String]) -> String {
    let mut out: Vec<String> = lines
        .iter()
        .filter(|l| {
            let mut parts = l.split_whitespace();
            !(parts
                .next()
                .is_some_and(|cmd| cmd.eq_ignore_ascii_case("set"))
                && parts
                    .next()
                    .is_some_and(|key| key.eq_ignore_ascii_case("portal")))
        })
        .cloned()
        .collect();
    out.push(FOREVER_PORTAL_LINE.to_string());
    out.push(String::new());
    out.join("\r\n")
}

async fn ensure_forever_piece(p_dir: &Path, game_dir: &Path) -> Result<()> {
    let installer = p_dir.join(SVPTR_INSTALLER);
    if !installer.is_file() {
        bail!("The Forever client piece has no installer ({SVPTR_INSTALLER}).");
    }

    let game_arg = game_dir.to_string_lossy().into_owned();
    let verify_args = vec!["verify".to_string(), game_arg.clone()];
    let (v_code, v_out) = platform::run_windows_cli(p_dir, &installer, &verify_args).await?;
    if v_code == 0 && v_out.contains("VERIFY OK") {
        return Ok(());
    }

    tracing::info!(
        "Installing Forever client piece into {}",
        game_dir.display()
    );
    let install_args = vec!["install".to_string(), game_arg];
    let (i_code, i_out) = platform::run_windows_cli(p_dir, &installer, &install_args).await?;
    if i_code != 0 {
        bail!(
            "{}",
            format_svptr_error(&i_out, "The Forever client piece could not be installed.")
        );
    }

    let (re_code, re_out) = platform::run_windows_cli(p_dir, &installer, &verify_args).await?;
    if re_code != 0 || !re_out.contains("VERIFY OK") {
        bail!(
            "{}",
            format_svptr_error(&re_out, "The Forever client piece does not verify.")
        );
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportOutcome {
    Ready,
    NeedsDiffSync(String),
}

fn link_or_copy(src: &Path, dst: &Path) -> Result<u64> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let src_len = std::fs::metadata(src)?.len();
    if let Ok(dst_meta) = std::fs::metadata(dst)
        && dst_meta.len() == src_len
    {
        return Ok(0);
    }
    if dst.exists() {
        let _ = std::fs::remove_file(dst);
    }
    #[cfg(target_os = "linux")]
    if std::process::Command::new("cp")
        .arg("--reflink=always")
        .arg(src)
        .arg(dst)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(src_len);
    }
    if std::fs::hard_link(src, dst).is_ok() {
        return Ok(src_len);
    }
    std::fs::copy(src, dst)
        .with_context(|| format!("Failed copying {} -> {}", src.display(), dst.display()))
}

fn clone_dir_recursive(
    src: &Path,
    dst: &Path,
    use_hardlink: bool,
    skip_names: &[&str],
) -> Result<u64> {
    std::fs::create_dir_all(dst)?;
    let mut bytes = 0u64;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if skip_names.iter().any(|s| name_str.eq_ignore_ascii_case(s)) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        let ft = entry.file_type()?;
        if ft.is_dir() {
            bytes += clone_dir_recursive(&from, &to, use_hardlink, skip_names)?;
        } else if ft.is_file() {
            if use_hardlink {
                bytes += link_or_copy(&from, &to)?;
            } else {
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                bytes += std::fs::copy(&from, &to).with_context(|| {
                    format!("Failed copying {} -> {}", from.display(), to.display())
                })?;
            }
        }
    }
    Ok(bytes)
}

async fn download_piece_files(
    client: &reqwest::Client,
    feed_base: &str,
    forever_dir: &Path,
    piece: &ForeverPiece,
    cancel: Option<&AtomicBool>,
) -> Result<u64> {
    let p_dir = piece_dir(forever_dir, &piece.id);
    let mut downloaded = 0u64;
    for pf in &piece.files {
        let url = resolve_piece_file_url(feed_base, &piece.base, &pf.path);
        let dest = p_dir.join(&pf.path);
        downloaded += transfer::download_to_file(
            client,
            &url,
            &dest,
            DownloadOptions {
                hash: Some(HashSpec {
                    algo: HashAlgo::Sha256,
                    expected_hex: &pf.sha256,
                }),
                expected_size: Some(pf.size),
                skip_existing: true,
                cancel,
            },
            |_| {},
        )
        .await?;
    }
    Ok(downloaded)
}

/// Imports an existing Battle.net `World of Warcraft` (`_forever_`) install into `dest_dir`.
/// Prefers CoW reflinks on Linux (`cp --reflink=always`, isolating Blizzard's copy) then
/// hardlinks / regular copy. Returns `NeedsDiffSync` if `svptr-install.exe` reports a build mismatch.
pub async fn import_bnet_forever(bnet_path: &Path, dest_dir: &Path) -> Result<ImportOutcome> {
    let (bnet_root, bnet_game) = {
        let direct_exe = resolve_path_ci(bnet_path, &["Wow.exe"]);
        if direct_exe.is_file() {
            let root = bnet_path.parent().unwrap_or(bnet_path).to_path_buf();
            (root, bnet_path.to_path_buf())
        } else {
            let game = resolve_path_ci(bnet_path, &["_forever_"]);
            (bnet_path.to_path_buf(), game)
        }
    };

    if bnet_root == dest_dir || bnet_game == dest_dir {
        bail!("Source Battle.net folder and destination Forever folder must be different.");
    }

    let src_data = resolve_path_ci(&bnet_root, &["Data"]);
    if !src_data.is_dir() {
        bail!(
            "Battle.net Data/ folder not found in {}",
            bnet_root.display()
        );
    }
    if !resolve_path_ci(&bnet_game, &["Wow.exe"]).is_file() {
        bail!(
            "Forever Wow.exe not found in {} (select World of Warcraft or _forever_)",
            bnet_game.display()
        );
    }

    let dst_data = dest_dir.join("Data");
    let dst_game = dest_dir.join("_forever_");
    let src_data_c = src_data.clone();
    let dst_data_c = dst_data.clone();
    let src_game_c = bnet_game.clone();
    let dst_game_c = dst_game.clone();

    tokio::task::spawn_blocking(move || -> Result<()> {
        clone_dir_recursive(&src_data_c, &dst_data_c, true, &[])?;
        clone_dir_recursive(&src_game_c, &dst_game_c, false, &["Cache", "Logs"])?;
        Ok(())
    })
    .await
    .context("Battle.net import task failed")??;

    let marker_path = dest_dir.join(FOREVER_MARKER);
    if !marker_path.is_file() {
        let _ = tokio::fs::write(&marker_path, "OctoWoW Forever beta\r\n").await;
    }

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

    let mut outcome = ImportOutcome::Ready;
    if let Some(ref piece) = manifest.piece {
        download_piece_files(&client, feed_base, dest_dir, piece, None).await?;
        let p_dir = piece_dir(dest_dir, &piece.id);
        if let Err(err) = ensure_forever_piece(&p_dir, &dst_game).await {
            let msg = err.to_string();
            if msg.contains("not the supported client build") {
                outcome = ImportOutcome::NeedsDiffSync(msg);
            } else {
                return Err(err);
            }
        }
    }

    if !manifest.config.is_empty() {
        let wtf_dir = resolve_path_ci(&dst_game, &["WTF"]);
        tokio::fs::create_dir_all(&wtf_dir).await?;
        let cfg_path = resolve_path_ci(&dst_game, &["WTF", "Config.wtf"]);
        if !cfg_path.is_file() {
            let body = format_initial_forever_config(&manifest.config);
            tokio::fs::write(&cfg_path, body).await?;
        }
    }

    Ok(outcome)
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
    let marker_path = forever_dir.join(FOREVER_MARKER);
    if !marker_path.is_file() {
        let _ = tokio::fs::write(&marker_path, "OctoWoW Forever beta\r\n").await;
    }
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
        on_progress(UpdateProgress {
            current_file: "Downloading Forever client piece...".to_string(),
            active_lines: Vec::new(),
            files_done: 0,
            files_total: piece.files.len().max(1),
            bytes_done: done_bytes,
            bytes_total: total_bytes,
            speed: None,
        });
        total_bytes = total_bytes.saturating_add(piece.files.iter().map(|f| f.size).sum::<u64>());
        done_bytes +=
            download_piece_files(&client, feed_base, forever_dir, piece, Some(&cancel)).await?;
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
        active_lines: Vec::new(),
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
        |done, total, state, speed| {
            on_progress(UpdateProgress {
                current_file: format!("Forever {} — {state}", manifest.version),
                active_lines: Vec::new(),
                files_done: usize::from(done >= total && total > 0),
                files_total: 1,
                bytes_done: done,
                bytes_total: total.max(manifest.torrent.bytes),
                speed,
            });
        },
    )
    .await?;

    let game_folder = manifest
        .game
        .as_ref()
        .map(|g| g.folder.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("_forever_");
    let game_root = find_forever_exe(forever_dir)
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| resolve_path_ci(forever_dir, &[game_folder]));

    if let Some(ref piece) = manifest.piece {
        let p_dir = piece_dir(forever_dir, &piece.id);
        on_progress(UpdateProgress {
            current_file: "Installing Forever client piece...".to_string(),
            active_lines: Vec::new(),
            files_done: 1,
            files_total: 1,
            bytes_done: done_bytes,
            bytes_total: total_bytes,
            speed: None,
        });
        ensure_forever_piece(&p_dir, &game_root).await?;
    }

    if !manifest.config.is_empty() {
        let wtf_dir = resolve_path_ci(&game_root, &["WTF"]);
        tokio::fs::create_dir_all(&wtf_dir).await?;
        let cfg_path = resolve_path_ci(&game_root, &["WTF", "Config.wtf"]);
        if !cfg_path.is_file() {
            let body = format_initial_forever_config(&manifest.config);
            tokio::fs::write(&cfg_path, body).await?;
        }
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

    #[test]
    fn initial_forever_config_replaces_portal_with_crlf() {
        let body = format_initial_forever_config(&[
            "SET GxApi \"D3D11\"".to_string(),
            "SET portal \"us.actual.battle.net\"".to_string(),
        ]);
        assert_eq!(body, "SET GxApi \"D3D11\"\r\nSET portal \"127.0.0.1\"\r\n");
    }

    #[test]
    fn format_svptr_error_extracts_reason() {
        let out = "loading...\nsvptr: REFUSED: wrong build\n";
        assert_eq!(format_svptr_error(out, "Failed"), "Failed (wrong build)");
        assert_eq!(format_svptr_error("no match", "Failed"), "Failed");
    }
}
