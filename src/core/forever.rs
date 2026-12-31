use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures::stream::{self, StreamExt};
use serde::Deserialize;
use tokio::io::AsyncWriteExt;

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
const FOREVER_PIECE_STAMP: &str = ".octo_forever_piece_id";
const FOREVER_SYNCED_TORRENT: &str = ".octo_forever_synced.torrent";
const SVPTR_INSTALLER: &str = "svptr-install.exe";
const FOREVER_PORTAL_LINE: &str = "SET portal \"127.0.0.1\"";
#[cfg(target_os = "linux")]
const FOREVER_DXVK_OVERRIDES: &str =
    "WINEDLLOVERRIDES=d3d11=n,b;d3d10core=n,b;d3d12=n,b;d3d12core=n,b";
const MAX_CONCURRENT_FOREVER_DOWNLOADS: usize = 8;

fn to_windows_path(path: &Path) -> String {
    #[cfg(target_os = "linux")]
    {
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let raw = abs.to_string_lossy();
        if let Some(rest) = raw.strip_prefix('/') {
            return format!("Z:\\{}", rest.replace('/', "\\"));
        }
        raw.replace('/', "\\")
    }
    #[cfg(not(target_os = "linux"))]
    {
        let raw = path.to_string_lossy();
        if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_string()
        } else {
            raw.into_owned()
        }
    }
}

#[derive(Debug)]
enum Bencode {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<Bencode>),
    Dict(BTreeMap<Vec<u8>, Bencode>),
}

fn decode_bencode(data: &[u8], pos: &mut usize) -> Result<Bencode> {
    let Some(&tag) = data.get(*pos) else {
        bail!("Unexpected end of torrent bencode");
    };
    match tag {
        b'i' => {
            *pos += 1;
            let end = data[*pos..]
                .iter()
                .position(|&b| b == b'e')
                .context("Unterminated bencode integer")?
                + *pos;
            let s = std::str::from_utf8(&data[*pos..end]).context("Invalid bencode integer")?;
            let n: i64 = s.parse().context("Invalid bencode integer value")?;
            *pos = end + 1;
            Ok(Bencode::Int(n))
        }
        b'l' => {
            *pos += 1;
            let mut items = Vec::new();
            while data.get(*pos) != Some(&b'e') {
                items.push(decode_bencode(data, pos)?);
            }
            *pos += 1;
            Ok(Bencode::List(items))
        }
        b'd' => {
            *pos += 1;
            let mut map = BTreeMap::new();
            while data.get(*pos) != Some(&b'e') {
                let Bencode::Bytes(k) = decode_bencode(data, pos)? else {
                    bail!("Bencode dictionary key is not bytes");
                };
                let v = decode_bencode(data, pos)?;
                map.insert(k, v);
            }
            *pos += 1;
            Ok(Bencode::Dict(map))
        }
        b'0'..=b'9' => {
            let colon = data[*pos..]
                .iter()
                .position(|&b| b == b':')
                .context("Unterminated bencode byte string length")?
                + *pos;
            let len_str =
                std::str::from_utf8(&data[*pos..colon]).context("Invalid bencode string length")?;
            let len: usize = len_str.parse().context("Invalid bencode string length")?;
            let start = colon + 1;
            let end = start
                .checked_add(len)
                .filter(|&e| e <= data.len())
                .context("Truncated bencode byte string")?;
            *pos = end;
            Ok(Bencode::Bytes(data[start..end].to_vec()))
        }
        _ => bail!("Unexpected bencode byte 0x{tag:02x} at offset {}", *pos),
    }
}

#[derive(Debug, Clone)]
struct ForeverTorrentFile {
    rel_path: String,
    length: u64,
    offset: u64,
}

#[derive(Debug, Clone)]
struct ParsedForeverTorrent {
    name: String,
    webseed_url: Option<String>,
    piece_length: u64,
    pieces: Vec<[u8; 20]>,
    files: Vec<ForeverTorrentFile>,
}

fn parse_forever_torrent(bytes: &[u8]) -> Result<ParsedForeverTorrent> {
    let mut pos = 0;
    let Bencode::Dict(root) = decode_bencode(bytes, &mut pos)? else {
        bail!("Torrent root is not a dictionary");
    };
    let webseed_url = match root.get(b"url-list".as_slice()) {
        Some(Bencode::Bytes(b)) => String::from_utf8(b.clone()).ok(),
        Some(Bencode::List(list)) => list.iter().find_map(|item| match item {
            Bencode::Bytes(b) => String::from_utf8(b.clone()).ok(),
            _ => None,
        }),
        _ => None,
    };
    let Some(Bencode::Dict(info)) = root.get(b"info".as_slice()) else {
        bail!("Torrent is missing info dictionary");
    };
    let name = match info.get(b"name".as_slice()) {
        Some(Bencode::Bytes(b)) => String::from_utf8(b.clone()).context("Invalid torrent name")?,
        _ => "forever".to_string(),
    };
    let piece_length = match info.get(b"piece length".as_slice()) {
        Some(Bencode::Int(n)) if *n > 0 => *n as u64,
        _ => bail!("Torrent is missing valid piece length"),
    };
    let pieces_raw = match info.get(b"pieces".as_slice()) {
        Some(Bencode::Bytes(b)) if b.len() % 20 == 0 => b,
        _ => bail!("Torrent is missing valid pieces hashes"),
    };
    let pieces: Vec<[u8; 20]> = pieces_raw.as_chunks::<20>().0.to_vec();

    let Some(Bencode::List(file_entries)) = info.get(b"files".as_slice()) else {
        bail!("Forever torrent is missing multi-file list");
    };
    let mut files = Vec::with_capacity(file_entries.len());
    let mut offset = 0u64;
    for entry in file_entries {
        let Bencode::Dict(fd) = entry else {
            continue;
        };
        let length = match fd.get(b"length".as_slice()) {
            Some(Bencode::Int(n)) if *n >= 0 => *n as u64,
            _ => bail!("Torrent file entry missing length"),
        };
        let Some(Bencode::List(parts)) = fd.get(b"path".as_slice()) else {
            bail!("Torrent file entry missing path");
        };
        let mut segments = Vec::with_capacity(parts.len());
        for part in parts {
            let Bencode::Bytes(b) = part else {
                bail!("Torrent path segment is not bytes");
            };
            let seg = String::from_utf8(b.clone()).context("Invalid UTF-8 in torrent path")?;
            if seg.is_empty()
                || seg == "."
                || seg == ".."
                || seg.contains('/')
                || seg.contains('\\')
            {
                bail!("Unsafe path segment in Forever torrent: {seg}");
            }
            segments.push(seg);
        }
        if segments.is_empty() {
            bail!("Empty file path in Forever torrent");
        }
        files.push(ForeverTorrentFile {
            rel_path: segments.join("/"),
            length,
            offset,
        });
        offset = offset.saturating_add(length);
    }

    Ok(ParsedForeverTorrent {
        name,
        webseed_url,
        piece_length,
        pieces,
        files,
    })
}

fn piece_range_for_file(file: &ForeverTorrentFile, piece_length: u64) -> Option<(usize, usize)> {
    if file.length == 0 || piece_length == 0 {
        return None;
    }
    let first = (file.offset / piece_length) as usize;
    let last = ((file.offset + file.length - 1) / piece_length) as usize;
    Some((first, last))
}

fn changed_files_between(
    prev: &ParsedForeverTorrent,
    next: &ParsedForeverTorrent,
) -> HashSet<String> {
    let mut changed = HashSet::new();
    let prev_map: HashMap<String, &ForeverTorrentFile> = prev
        .files
        .iter()
        .map(|f| (f.rel_path.to_ascii_lowercase(), f))
        .collect();
    for nf in &next.files {
        let key = nf.rel_path.to_ascii_lowercase();
        let Some(pf) = prev_map.get(&key) else {
            changed.insert(key);
            continue;
        };
        if pf.length != nf.length {
            changed.insert(key);
            continue;
        }
        if let (Some((p_first, p_last)), Some((n_first, n_last))) = (
            piece_range_for_file(pf, prev.piece_length),
            piece_range_for_file(nf, next.piece_length),
        ) {
            if prev.piece_length != next.piece_length
                || p_last.saturating_sub(p_first) != n_last.saturating_sub(n_first)
            {
                changed.insert(key);
                continue;
            }
            let same_pieces = (p_first..=p_last).zip(n_first..=n_last).all(|(pi, ni)| {
                prev.pieces
                    .get(pi)
                    .zip(next.pieces.get(ni))
                    .is_some_and(|(a, b)| a == b)
            });
            if !same_pieces {
                changed.insert(key);
            }
        }
    }
    changed
}

fn encode_url_path(rel: &str) -> String {
    rel.split('/')
        .map(|seg| {
            let mut out = String::with_capacity(seg.len());
            for b in seg.bytes() {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                    out.push(b as char);
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("/")
}

async fn download_webseed_file(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_len: u64,
    cancel: &AtomicBool,
    on_bytes: impl Fn(u64),
) -> Result<()> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    if expected_len == 0 {
        tokio::fs::write(dest, &[]).await?;
        return Ok(());
    }
    let tmp = dest.with_extension(format!(
        "{}.part",
        dest.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("forever")
    ));
    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Failed requesting {url}"))?
        .error_for_status()
        .with_context(|| format!("HTTP error for {url}"))?;

    let mut file = tokio::fs::File::create(&tmp)
        .await
        .with_context(|| format!("Failed creating {}", tmp.display()))?;
    let mut stream = resp.bytes_stream();
    let mut written = 0u64;
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = tokio::fs::remove_file(&tmp).await;
            bail!("Update cancelled");
        }
        let bytes = chunk.with_context(|| format!("Stream error reading {url}"))?;
        file.write_all(&bytes).await?;
        written = written.saturating_add(bytes.len() as u64);
        on_bytes(bytes.len() as u64);
    }
    file.flush().await?;
    drop(file);
    if written != expected_len {
        let _ = tokio::fs::remove_file(&tmp).await;
        bail!("Size mismatch for {url}: expected {expected_len}, got {written}");
    }
    tokio::fs::rename(&tmp, dest)
        .await
        .with_context(|| format!("Failed moving {} -> {}", tmp.display(), dest.display()))?;
    Ok(())
}

fn format_speed(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1_048_576.0 {
        format!("{:.1} MB/s", bytes_per_sec / 1_048_576.0)
    } else if bytes_per_sec >= 1024.0 {
        format!("{:.0} KB/s", bytes_per_sec / 1024.0)
    } else {
        format!("{:.0} B/s", bytes_per_sec)
    }
}

fn find_installed_svptr(forever_dir: &Path) -> Option<PathBuf> {
    if let Ok(piece_id) = std::fs::read_to_string(forever_dir.join(FOREVER_PIECE_STAMP)) {
        let id = piece_id.trim();
        if !id.is_empty() {
            let candidate = piece_dir(forever_dir, id).join(SVPTR_INSTALLER);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let root = forever_dir.join(".octo_piece");
    let entries = std::fs::read_dir(root).ok()?;
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path().join(SVPTR_INSTALLER);
            if !p.is_file() {
                return None;
            }
            let mtime = std::fs::metadata(&p)
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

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

    let game_arg = to_windows_path(game_dir);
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

pub async fn import_bnet_forever(bnet_path: &Path, dest_dir: &Path) -> Result<ImportOutcome> {
    let (bnet_root, bnet_game) = {
        let nested_game = resolve_path_ci(bnet_path, &["_forever_"]);
        if resolve_path_ci(&nested_game, &["Wow.exe"]).is_file() {
            (bnet_path.to_path_buf(), nested_game)
        } else if resolve_path_ci(bnet_path, &["Wow.exe"]).is_file() {
            let root = bnet_path.parent().unwrap_or(bnet_path).to_path_buf();
            (root, bnet_path.to_path_buf())
        } else {
            (bnet_path.to_path_buf(), nested_game)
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
    let src_build_info = resolve_path_ci(&bnet_root, &[".build.info"]);
    let dst_build_info = dest_dir.join(".build.info");
    let src_data_c = src_data.clone();
    let dst_data_c = dst_data.clone();
    let src_game_c = bnet_game.clone();
    let dst_game_c = dst_game.clone();

    tokio::task::spawn_blocking(move || -> Result<()> {
        clone_dir_recursive(&src_data_c, &dst_data_c, true, &[])?;
        clone_dir_recursive(&src_game_c, &dst_game_c, false, &["Cache", "Logs"])?;
        if src_build_info.is_file() {
            std::fs::copy(&src_build_info, &dst_build_info).with_context(|| {
                format!(
                    "Failed copying {} -> {}",
                    src_build_info.display(),
                    dst_build_info.display()
                )
            })?;
        }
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
        .pool_max_idle_per_host(MAX_CONCURRENT_FOREVER_DOWNLOADS * 2)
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
        } else {
            let _ = tokio::fs::write(dest_dir.join(FOREVER_PIECE_STAMP), &piece.id).await;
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
        .pool_max_idle_per_host(MAX_CONCURRENT_FOREVER_DOWNLOADS * 2)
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

    let torrent_bytes = tokio::fs::read(&torrent_dest)
        .await
        .context("Failed reading downloaded Forever torrent")?;
    let parsed_torrent =
        parse_forever_torrent(&torrent_bytes).context("Failed parsing Forever torrent")?;

    let synced_torrent_path = forever_dir.join(FOREVER_SYNCED_TORRENT);
    let prev_torrent = tokio::fs::read(&synced_torrent_path)
        .await
        .ok()
        .and_then(|b| parse_forever_torrent(&b).ok());

    if let Some(ref prev) = prev_torrent {
        let next_paths: HashSet<String> = parsed_torrent
            .files
            .iter()
            .map(|f| f.rel_path.to_ascii_lowercase())
            .collect();
        for old in &prev.files {
            if !next_paths.contains(&old.rel_path.to_ascii_lowercase()) {
                let target = forever_dir.join(&old.rel_path);
                if target.is_file() {
                    let _ = tokio::fs::remove_file(&target).await;
                }
            }
        }
    }

    let changed_set = prev_torrent
        .as_ref()
        .map(|prev| changed_files_between(prev, &parsed_torrent))
        .unwrap_or_default();

    on_progress(UpdateProgress {
        current_file: format!("Checking Forever {} files...", manifest.version),
        active_lines: Vec::new(),
        files_done: 0,
        files_total: parsed_torrent.files.len().max(1),
        bytes_done: done_bytes,
        bytes_total: total_bytes,
        speed: None,
    });

    let mut to_download: Vec<ForeverTorrentFile> = Vec::new();
    let mut existing_bytes = 0u64;
    for tf in &parsed_torrent.files {
        if cancel.load(Ordering::Relaxed) {
            bail!("Update cancelled");
        }
        let dest = forever_dir.join(&tf.rel_path);
        let key = tf.rel_path.to_ascii_lowercase();
        let size_ok = tokio::fs::metadata(&dest)
            .await
            .ok()
            .is_some_and(|m| m.is_file() && m.len() == tf.length);
        if size_ok && !changed_set.contains(&key) {
            existing_bytes = existing_bytes.saturating_add(tf.length);
        } else if tf.length == 0 {
            if let Some(parent) = dest.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&dest, &[]).await?;
        } else {
            to_download.push(tf.clone());
        }
    }

    let webseed_base = parsed_torrent
        .webseed_url
        .as_deref()
        .map(|u| u.trim_end_matches('/').to_string())
        .unwrap_or_else(|| feed_base.trim_end_matches('/').to_string());
    let torrent_prefix = encode_url_path(&parsed_torrent.name);

    if !to_download.is_empty() {
        to_download.sort_by_key(|f| std::cmp::Reverse(f.length));
        let dl_total_files = to_download.len();
        let dl_total_bytes: u64 = to_download.iter().map(|f| f.length).sum();
        let dl_done_bytes = Arc::new(AtomicU64::new(0));
        let dl_done_files = Arc::new(AtomicUsize::new(0));
        let started_at = Instant::now();
        let active_map: Arc<std::sync::Mutex<Vec<String>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));
        let progress_cb = Arc::new(std::sync::Mutex::new(&mut on_progress));
        let last_emit = Arc::new(std::sync::Mutex::new(Instant::now()));

        let mut futs = stream::iter(to_download.into_iter().map(|tf| {
            let client = client.clone();
            let cancel = cancel.clone();
            let forever_dir = forever_dir.to_path_buf();
            let url = format!(
                "{webseed_base}/{torrent_prefix}/{}",
                encode_url_path(&tf.rel_path)
            );
            let dl_done_bytes = Arc::clone(&dl_done_bytes);
            let dl_done_files = Arc::clone(&dl_done_files);
            let active_map = Arc::clone(&active_map);
            let progress_cb = Arc::clone(&progress_cb);
            let last_emit = Arc::clone(&last_emit);
            let ver = manifest.version.clone();
            async move {
                if let Ok(mut active) = active_map.lock() {
                    active.push(tf.rel_path.clone());
                }
                let dest = forever_dir.join(&tf.rel_path);
                let res =
                    download_webseed_file(&client, &url, &dest, tf.length, &cancel, |chunk_len| {
                        let got = dl_done_bytes.fetch_add(chunk_len, Ordering::Relaxed) + chunk_len;
                        let should_emit = last_emit.lock().ok().is_some_and(|mut t| {
                            if t.elapsed() >= Duration::from_millis(120) {
                                *t = Instant::now();
                                true
                            } else {
                                false
                            }
                        });
                        if should_emit && let Ok(mut cb) = progress_cb.lock() {
                            let elapsed = started_at.elapsed().as_secs_f64().max(0.1);
                            let spd = format_speed(got as f64 / elapsed);
                            let lines = active_map
                                .lock()
                                .ok()
                                .map(|a| a.clone())
                                .unwrap_or_default();
                            (*cb)(UpdateProgress {
                                current_file: format!("Forever {ver} — Downloading..."),
                                active_lines: lines,
                                files_done: dl_done_files.load(Ordering::Relaxed),
                                files_total: dl_total_files,
                                bytes_done: existing_bytes.saturating_add(got),
                                bytes_total: manifest
                                    .torrent
                                    .bytes
                                    .max(existing_bytes + dl_total_bytes),
                                speed: Some(spd),
                            });
                        }
                    })
                    .await;
                if let Ok(mut active) = active_map.lock() {
                    active.retain(|p| p != &tf.rel_path);
                }
                res?;
                let finished_files = dl_done_files.fetch_add(1, Ordering::Relaxed) + 1;
                if let Ok(mut cb) = progress_cb.lock() {
                    let got = dl_done_bytes.load(Ordering::Relaxed);
                    let elapsed = started_at.elapsed().as_secs_f64().max(0.1);
                    let spd = format_speed(got as f64 / elapsed);
                    let lines = active_map
                        .lock()
                        .ok()
                        .map(|a| a.clone())
                        .unwrap_or_default();
                    (*cb)(UpdateProgress {
                        current_file: format!("Forever {ver} — Downloading..."),
                        active_lines: lines,
                        files_done: finished_files,
                        files_total: dl_total_files,
                        bytes_done: existing_bytes.saturating_add(got),
                        bytes_total: manifest.torrent.bytes.max(existing_bytes + dl_total_bytes),
                        speed: Some(spd),
                    });
                }
                Ok::<(), anyhow::Error>(())
            }
        }))
        .buffer_unordered(MAX_CONCURRENT_FOREVER_DOWNLOADS);

        while let Some(res) = futs.next().await {
            res?;
        }
    }

    let _ = tokio::fs::write(&synced_torrent_path, &torrent_bytes).await;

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
            bytes_done: manifest.torrent.bytes,
            bytes_total: manifest.torrent.bytes,
            speed: None,
        });
        ensure_forever_piece(&p_dir, &game_root).await?;
        let _ = tokio::fs::write(forever_dir.join(FOREVER_PIECE_STAMP), &piece.id).await;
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

    #[cfg(target_os = "linux")]
    let launch_args = if prefs.launch_args.trim().is_empty() {
        FOREVER_DXVK_OVERRIDES.to_string()
    } else {
        format!("{FOREVER_DXVK_OVERRIDES}, {}", prefs.launch_args.trim())
    };
    #[cfg(not(target_os = "linux"))]
    let launch_args = prefs.launch_args.trim().to_string();

    if let Some(svptr_path) = find_installed_svptr(forever_dir)
        && let Some(p_dir) = svptr_path.parent()
    {
        let extra = vec!["launch".to_string(), to_windows_path(game_dir)];
        return platform::launch_game_with_args(
            p_dir,
            SVPTR_INSTALLER,
            prefs.use_proton,
            prefs.proton_path.as_deref().map(Path::new),
            prefs.proton_wayland,
            prefs.proton_wow64,
            &launch_args,
            &extra,
        )
        .await;
    }

    platform::launch_game(
        game_dir,
        &exe_name,
        prefs.use_proton,
        prefs.proton_path.as_deref().map(Path::new),
        prefs.proton_wayland,
        prefs.proton_wow64,
        &launch_args,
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

    #[test]
    fn parse_forever_torrent_reads_files_and_webseed() -> Result<()> {
        let mut raw = Vec::new();
        raw.extend_from_slice(
            b"d4:infod5:filesld6:lengthi29e4:pathl9:_forever_12:.flavor.infoeed6:lengthi0e4:pathl4:Data10:.residencyeee4:name7:forever12:piece lengthi16384e6:pieces20:",
        );
        raw.extend_from_slice(&[0xAB; 20]);
        raw.extend_from_slice(b"e8:url-list43:http://forever-dl.octowow.st:18081/forever/e");
        let parsed = parse_forever_torrent(&raw)?;
        assert_eq!(parsed.name, "forever");
        assert_eq!(
            parsed.webseed_url.as_deref(),
            Some("http://forever-dl.octowow.st:18081/forever/")
        );
        assert_eq!(parsed.files.len(), 2);
        assert_eq!(parsed.files[0].rel_path, "_forever_/.flavor.info");
        assert_eq!(parsed.files[0].length, 29);
        assert_eq!(parsed.files[1].rel_path, "Data/.residency");
        assert_eq!(parsed.files[1].length, 0);
        Ok(())
    }
}
