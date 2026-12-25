use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ListenerMode, ListenerOptions, Session,
    SessionOptions,
};
use tokio::sync::Mutex;

use crate::config::SERVER;

static TORRENT_SESSION: OnceLock<Mutex<Option<Arc<Session>>>> = OnceLock::new();

fn session_lock() -> &'static Mutex<Option<Arc<Session>>> {
    TORRENT_SESSION.get_or_init(|| Mutex::new(None))
}

fn client_torrent_opts(client_dir: &Path) -> AddTorrentOptions {
    AddTorrentOptions {
        overwrite: true,
        output_folder: Some(client_dir.to_string_lossy().into_owned()),
        ..Default::default()
    }
}

fn seed_only_torrent_opts(client_dir: &Path) -> AddTorrentOptions {
    AddTorrentOptions {
        paused: true,
        overwrite: true,
        output_folder: Some(client_dir.to_string_lossy().into_owned()),
        ..Default::default()
    }
}

async fn create_session(client_dir: &Path) -> Result<Arc<Session>> {
    let opts = SessionOptions {
        listen: Some(ListenerOptions {
            mode: ListenerMode::TcpAndUtp,
            enable_upnp_port_forwarding: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    Session::new_with_opts(client_dir.to_path_buf(), opts)
        .await
        .context("Failed to initialize librqbit session")
}

/// Downloads or verifies the OctoWoW client into `client_dir` via BitTorrent (`librqbit`).
///
/// Resumes partial downloads automatically by piece-hashing existing files on disk.
pub async fn download_client_torrent<F>(
    client_dir: &Path,
    keep_seeding: bool,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<(u64, u64)>
where
    F: FnMut(u64, u64, &str, Option<String>) + Send,
{
    download_torrent_url(
        client_dir,
        &SERVER.endpoints.torrent_url,
        keep_seeding,
        cancel,
        on_progress,
    )
    .await
}

/// Downloads or verifies a client into `client_dir` from an arbitrary `.torrent` URL.
pub async fn download_torrent_url<F>(
    client_dir: &Path,
    torrent_url: &str,
    keep_seeding: bool,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(u64, u64)>
where
    F: FnMut(u64, u64, &str, Option<String>) + Send,
{
    stop_seeding().await;
    tokio::fs::create_dir_all(client_dir).await?;

    tracing::info!(
        "Starting BitTorrent client sync in {}",
        client_dir.display()
    );
    let session = create_session(client_dir).await?;

    let handle = match session
        .add_torrent(
            AddTorrent::from_url(torrent_url),
            Some(client_torrent_opts(client_dir)),
        )
        .await
        .context("Failed to fetch/add OctoWoW client torrent")?
    {
        AddTorrentResponse::Added(_, handle) | AddTorrentResponse::AlreadyManaged(_, handle) => {
            handle
        }
        AddTorrentResponse::ListOnly(_) => bail!("Unexpected list-only torrent response"),
    };

    let (done_bytes, total_bytes) = loop {
        if cancel.load(Ordering::Relaxed) {
            session.stop().await;
            bail!("Update cancelled");
        }

        let stats = handle.stats();
        if let Some(err) = stats.error {
            session.stop().await;
            bail!("Torrent error: {err}");
        }

        let state_label = match stats.state {
            librqbit::TorrentStatsState::Initializing { .. } => {
                "Checking existing files...".to_string()
            }
            librqbit::TorrentStatsState::Live => match stats.live.as_ref() {
                Some(live) => {
                    let peers = live.snapshot.peer_stats.live;
                    format!("Downloading via BitTorrent ({peers} peers)...")
                }
                None => "Downloading via BitTorrent...".to_string(),
            },
            librqbit::TorrentStatsState::Paused => "Paused".to_string(),
            librqbit::TorrentStatsState::Error => "Torrent error".to_string(),
        };
        let speed = stats.live.as_ref().map(|l| l.download_speed.to_string());
        on_progress(stats.progress_bytes, stats.total_bytes, &state_label, speed);

        if stats.finished {
            break (stats.progress_bytes, stats.total_bytes);
        }

        tokio::time::sleep(Duration::from_millis(250)).await;
    };

    if keep_seeding {
        let mut guard = session_lock().lock().await;
        *guard = Some(session);
    } else {
        session.stop().await;
    }

    tracing::info!("BitTorrent client sync complete ({done_bytes}/{total_bytes} bytes)");
    Ok((done_bytes, total_bytes))
}

/// Starts BitTorrent seeding for `client_dir` only if local files already match the torrent.
///
/// Returns `Ok(true)` if seeding started, or `Ok(false)` if skipped (already running, mismatch, or stopped).
pub async fn start_seeding(client_dir: &Path) -> Result<bool> {
    {
        let guard = session_lock().lock().await;
        if guard.is_some() {
            return Ok(true);
        }
    }

    tracing::info!(
        "Starting read-only librqbit check for seeding in {}",
        client_dir.display()
    );
    let session = create_session(client_dir).await?;

    let list_resp = session
        .add_torrent(
            AddTorrent::from_url(&SERVER.endpoints.torrent_url),
            Some(AddTorrentOptions {
                list_only: true,
                ..Default::default()
            }),
        )
        .await
        .context("Failed to inspect OctoWoW client torrent metadata")?;
    if let AddTorrentResponse::ListOnly(info) = list_resp {
        for detail in info.info.iter_file_details() {
            let rel = detail.filename.to_pathbuf();
            let full = client_dir.join(&rel);
            let actual = std::fs::metadata(&full).map(|m| m.len()).ok();
            if actual != Some(detail.len) {
                tracing::warn!(
                    "Skipping P2P seeding before touching disk: {} size mismatch (disk={:?}, torrent={})",
                    rel.display(),
                    actual,
                    detail.len
                );
                session.stop().await;
                return Ok(false);
            }
        }
    }

    let handle = match session
        .add_torrent(
            AddTorrent::from_url(&SERVER.endpoints.torrent_url),
            Some(seed_only_torrent_opts(client_dir)),
        )
        .await
        .context("Failed to add OctoWoW client torrent")?
    {
        AddTorrentResponse::Added(id, handle) => {
            tracing::info!(
                "Torrent #{id} added (paused for check): {:?}",
                handle.name()
            );
            handle
        }
        AddTorrentResponse::AlreadyManaged(id, handle) => {
            tracing::info!("Torrent #{id} already managed");
            handle
        }
        AddTorrentResponse::ListOnly(_) => {
            session.stop().await;
            return Ok(false);
        }
    };

    loop {
        let stats = handle.stats();
        if let Some(err) = stats.error {
            session.stop().await;
            bail!("Torrent check error: {err}");
        }
        if !matches!(
            stats.state,
            librqbit::TorrentStatsState::Initializing { .. }
        ) {
            if stats.finished {
                let mut guard = session_lock().lock().await;
                if guard.is_some() {
                    session.stop().await;
                    return Ok(true);
                }
                session
                    .unpause(&handle)
                    .await
                    .context("Failed to start seeding verified torrent")?;
                tracing::info!("Client matches torrent; seeding enabled");
                *guard = Some(session);
                return Ok(true);
            }
            tracing::warn!(
                "Skipping P2P seeding: local client does not match torrent ({}/{} bytes)",
                stats.progress_bytes,
                stats.total_bytes
            );
            session.stop().await;
            return Ok(false);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Stops the active `librqbit` seeding session.
pub async fn stop_seeding() {
    let mut guard = session_lock().lock().await;
    if let Some(session) = guard.take() {
        session.stop().await;
        tracing::info!("Stopped librqbit seeding session");
    }
}
