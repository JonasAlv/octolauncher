use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::config::SERVER;
use crate::core::torrent;
use crate::core::transfer::{self, DownloadOptions, HashAlgo, HashSpec};

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ManifestNode {
    Del {
        name: String,
    },
    Dir {
        name: String,
        files: Vec<ManifestNode>,
    },
    Mpq {
        name: String,
        hash: String,
        size: u64,
    },
    File {
        name: String,
        hash: String,
        size: u64,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum ManifestEnvelope {
    Wrapped { root: ManifestNode },
    Direct(ManifestNode),
}

impl ManifestEnvelope {
    fn into_root(self) -> ManifestNode {
        match self {
            Self::Wrapped { root } => root,
            Self::Direct(root) => root,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UpdateProgress {
    pub current_file: String,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed: Option<String>,
}

#[derive(Debug, Clone)]
struct FileEntry {
    rel_path: PathBuf,
    hash: String,
    size: u64,
}

fn is_safe_rel_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && !path.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
}

fn flatten_manifest(
    node: &ManifestNode,
    prefix: &Path,
    out: &mut Vec<FileEntry>,
    deletes: &mut Vec<PathBuf>,
) {
    match node {
        ManifestNode::Del { name } => {
            let rel = prefix.join(name);
            if is_safe_rel_path(&rel) {
                deletes.push(rel);
            }
        }
        ManifestNode::Dir { name, files } => {
            let next = if name.is_empty() || name == "." {
                prefix.to_path_buf()
            } else {
                prefix.join(name)
            };
            for child in files {
                flatten_manifest(child, &next, out, deletes);
            }
        }
        ManifestNode::File { name, hash, size } | ManifestNode::Mpq { name, hash, size } => {
            let rel = prefix.join(name);
            if is_safe_rel_path(&rel) {
                out.push(FileEntry {
                    rel_path: rel,
                    hash: hash.clone(),
                    size: *size,
                });
            }
        }
    }
}

fn format_speed(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1024.0 * 1024.0 {
        format!("{:.2} MiB/s", bytes_per_sec / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KiB/s", bytes_per_sec / 1024.0)
    }
}

pub async fn verify_and_update<F>(
    client_dir: &Path,
    version: &str,
    use_torrent: bool,
    keep_seeding: bool,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(u64, u64)>
where
    F: FnMut(UpdateProgress) + Send,
{
    if use_torrent {
        return torrent::download_client_torrent(
            client_dir,
            keep_seeding,
            cancel,
            |done, total, label, speed| {
                on_progress(UpdateProgress {
                    current_file: label.to_string(),
                    files_done: 0,
                    files_total: 0,
                    bytes_done: done,
                    bytes_total: total,
                    speed,
                });
            },
        )
        .await;
    }

    verify_and_update_https(client_dir, version, cancel, on_progress).await
}

async fn verify_and_update_https<F>(
    client_dir: &Path,
    version: &str,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(u64, u64)>
where
    F: FnMut(UpdateProgress) + Send,
{
    let client = transfer::octowow_http_client_builder().build()?;

    let manifest_url = format!(
        "{}/api/file/{version}/manifest.json",
        SERVER.endpoints.base_url
    );
    tracing::info!("Fetching manifest from {manifest_url}");

    let envelope: ManifestEnvelope = client
        .get(&manifest_url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
        .context("Failed to parse client manifest JSON")?;
    let root = envelope.into_root();

    let mut entries = Vec::new();
    let mut deletes = Vec::new();
    flatten_manifest(&root, Path::new(""), &mut entries, &mut deletes);

    for del in deletes {
        if cancel.load(Ordering::Relaxed) {
            bail!("Update cancelled");
        }
        let target = client_dir.join(&del);
        if target.is_file() {
            let _ = std::fs::remove_file(&target);
        } else if target.is_dir() {
            let _ = std::fs::remove_dir_all(&target);
        }
    }

    let mut to_download = Vec::new();
    let mut bytes_total = 0u64;
    let mut last_verify_tick = Instant::now();

    for (idx, entry) in entries.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("Update cancelled");
        }
        let full = client_dir.join(&entry.rel_path);
        let rel_str = entry.rel_path.to_string_lossy().to_string();
        if idx == 0
            || idx + 1 == entries.len()
            || last_verify_tick.elapsed() >= Duration::from_millis(100)
        {
            last_verify_tick = Instant::now();
            on_progress(UpdateProgress {
                current_file: format!("Verifying {rel_str}"),
                files_done: idx,
                files_total: entries.len(),
                bytes_done: 0,
                bytes_total: 0,
                speed: None,
            });
        }

        let size_matches = tokio::fs::metadata(&full)
            .await
            .is_ok_and(|meta| meta.is_file() && meta.len() == entry.size);
        let needs_download = if size_matches {
            !transfer::verify_file_hash(
                &full,
                HashSpec {
                    algo: HashAlgo::Sha1,
                    expected_hex: &entry.hash,
                },
            )
            .await
            .unwrap_or(false)
        } else {
            true
        };

        if needs_download {
            bytes_total += entry.size;
            to_download.push(entry.clone());
        }
    }

    let files_total = to_download.len();
    let mut bytes_done = 0u64;
    let mut last_tick = Instant::now();
    let mut window_bytes = 0u64;
    let mut current_speed: Option<String> = None;

    for (idx, entry) in to_download.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("Update cancelled");
        }
        let rel_unix = entry.rel_path.to_string_lossy().replace('\\', "/");
        let url = format!(
            "{}/api/file/{version}/{rel_unix}",
            SERVER.endpoints.base_url
        );
        let dest = client_dir.join(&entry.rel_path);
        transfer::download_to_file(
            &client,
            &url,
            &dest,
            DownloadOptions {
                hash: Some(HashSpec {
                    algo: HashAlgo::Sha1,
                    expected_hex: &entry.hash,
                }),
                expected_size: Some(entry.size),
                skip_existing: false,
                cancel: Some(&cancel),
            },
            |p| {
                bytes_done += p.delta_bytes;
                window_bytes += p.delta_bytes;

                let elapsed = last_tick.elapsed();
                if elapsed >= Duration::from_millis(250) {
                    let bps = window_bytes as f64 / elapsed.as_secs_f64();
                    current_speed = Some(format_speed(bps));
                    last_tick = Instant::now();
                    window_bytes = 0;
                }

                on_progress(UpdateProgress {
                    current_file: rel_unix.clone(),
                    files_done: idx,
                    files_total,
                    bytes_done,
                    bytes_total,
                    speed: current_speed.clone(),
                });
            },
        )
        .await?;
    }

    Ok((bytes_done, bytes_total))
}

pub async fn sync_raid_visuals(client_dir: &Path, enabled: bool) -> Result<()> {
    if crate::core::hd_packs::is_file_on_disk(client_dir, "patch-Z.mpq") {
        return Ok(());
    }
    let target = client_dir.join("Data").join("patch-O.mpq");
    if !enabled {
        if target.is_file() {
            tokio::fs::remove_file(&target).await?;
            tracing::info!("Removed Updated Raid Visuals ({})", target.display());
        }
        return Ok(());
    }

    if target.is_file() {
        return Ok(());
    }

    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let raid_url = SERVER.endpoints.raid_visuals_url.as_str();
    tracing::info!("Downloading Updated Raid Visuals from {raid_url}");
    let client = transfer::octowow_http_client_builder().build()?;
    transfer::download_to_file(
        &client,
        raid_url,
        &target,
        DownloadOptions {
            skip_existing: false,
            ..Default::default()
        },
        |_| {},
    )
    .await?;
    tracing::info!("Installed Updated Raid Visuals at {}", target.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_envelope_parses_and_flattens() -> Result<()> {
        let raw = r#"{
            "build": 3,
            "buildName": "3",
            "root": {
                "type": "dir",
                "name": "",
                "files": [
                    { "type": "file", "name": "ACE.dll", "hash": "EE7A551341DC375D92613AC087A8752CAD1FFD8F", "size": 1416704 },
                    { "type": "dir", "name": "Data", "files": [
                        { "type": "mpq", "name": "patch-3.MPQ", "hash": "0123456789ABCDEF0123456789ABCDEF01234567", "size": 100 },
                        { "type": "del", "name": "old.MPQ" }
                    ]}
                ]
            }
        }"#;
        let env: ManifestEnvelope = serde_json::from_str(raw)?;
        let root = env.into_root();
        let mut entries = Vec::new();
        let mut deletes = Vec::new();
        flatten_manifest(&root, Path::new(""), &mut entries, &mut deletes);

        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].rel_path, PathBuf::from("ACE.dll"));
        assert_eq!(entries[1].rel_path, PathBuf::from("Data/patch-3.MPQ"));
        assert_eq!(deletes, vec![PathBuf::from("Data/old.MPQ")]);
        Ok(())
    }

    #[test]
    fn file_sha1_computes_expected_digest() -> Result<()> {
        let p = std::env::temp_dir().join(format!("octo_rs_sha1_{}.bin", std::process::id()));
        std::fs::write(&p, b"octowow")?;
        let digest = transfer::file_hash(&p, HashAlgo::Sha1)?;
        let _ = std::fs::remove_file(&p);
        assert_eq!(digest.len(), 40);
        assert_eq!(digest, "2c1dd1d7884f4beae842d4b5845df02261367dd5");
        Ok(())
    }
}
