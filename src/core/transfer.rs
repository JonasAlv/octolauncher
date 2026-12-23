use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures::StreamExt;
use reqwest::StatusCode;
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::Sha256;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

const IO_BUF_SIZE: usize = 256 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(120);
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(100);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const TCP_KEEPALIVE: Duration = Duration::from_secs(30);
const MAX_CONCURRENT_DOWNLOADS: usize = 3;
const MIN_SPLIT_FILE_BYTES: u64 = 8 * 1024 * 1024;
const SPLIT_CONNECTIONS: usize = 4;
const MAX_TRANSFER_ATTEMPTS: usize = 5;
const RETRY_BACKOFF_SECS: [u64; 4] = [1, 2, 4, 8];
const DEFAULT_UA: &str = "octolauncher/0.1";
const OCTOWOW_UA: &str = "node-fetch/1.0 (+https://github.com/bitinn/node-fetch)";

static DOWNLOAD_SEMAPHORE: OnceLock<Semaphore> = OnceLock::new();

fn download_semaphore() -> &'static Semaphore {
    DOWNLOAD_SEMAPHORE.get_or_init(|| Semaphore::new(MAX_CONCURRENT_DOWNLOADS))
}

fn configured_client_builder(user_agent: &str) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(user_agent)
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .tcp_keepalive(TCP_KEEPALIVE)
}

pub fn http_client_builder() -> reqwest::ClientBuilder {
    configured_client_builder(DEFAULT_UA)
}

pub fn octowow_http_client_builder() -> reqwest::ClientBuilder {
    configured_client_builder(OCTOWOW_UA)
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

fn is_retryable_status(status: StatusCode) -> bool {
    status.is_server_error()
        || status == StatusCode::REQUEST_TIMEOUT
        || status == StatusCode::TOO_MANY_REQUESTS
}

fn retry_delay(attempt: usize) -> Duration {
    let idx = attempt.saturating_sub(1).min(RETRY_BACKOFF_SECS.len() - 1);
    Duration::from_secs(RETRY_BACKOFF_SECS[idx])
}

async fn sleep_or_cancel(duration: Duration, cancel: Option<&AtomicBool>) -> Result<()> {
    let deadline = Instant::now() + duration;
    loop {
        if is_cancelled(cancel) {
            bail!("Download cancelled");
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(());
        }
        tokio::time::sleep((deadline - now).min(CANCEL_POLL_INTERVAL)).await;
    }
}

pub async fn send_get_with_retry(
    client: &reqwest::Client,
    url: &str,
    cancel: Option<&AtomicBool>,
) -> Result<reqwest::Response> {
    let mut last_err = None;
    for attempt in 1..=MAX_TRANSFER_ATTEMPTS {
        if is_cancelled(cancel) {
            bail!("Download cancelled");
        }
        match client.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    return Ok(resp);
                }
                let err = resp
                    .error_for_status()
                    .err()
                    .map(anyhow::Error::from)
                    .unwrap_or_else(|| anyhow::anyhow!("HTTP {status} for {url}"));
                if !is_retryable_status(status) || attempt == MAX_TRANSFER_ATTEMPTS {
                    return Err(err);
                }
                tracing::warn!(
                    "Retryable HTTP {status} for {url} (attempt {attempt}/{MAX_TRANSFER_ATTEMPTS})"
                );
                last_err = Some(err);
            }
            Err(err) => {
                if attempt == MAX_TRANSFER_ATTEMPTS {
                    return Err(err.into());
                }
                tracing::warn!(
                    "Request failed for {url} (attempt {attempt}/{MAX_TRANSFER_ATTEMPTS}): {err}"
                );
                last_err = Some(anyhow::Error::from(err));
            }
        }
        sleep_or_cancel(retry_delay(attempt), cancel).await?;
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("Failed fetching {url}")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlgo {
    Sha1,
    Sha256,
}

#[derive(Debug, Clone, Copy)]
pub struct HashSpec<'a> {
    pub algo: HashAlgo,
    pub expected_hex: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct TransferProgress {
    pub delta_bytes: u64,
    pub fraction: f32,
}

enum InlineHasher {
    Sha1(Sha1),
    Sha256(Sha256),
}

impl InlineHasher {
    fn new(algo: HashAlgo) -> Self {
        match algo {
            HashAlgo::Sha1 => Self::Sha1(Sha1::new()),
            HashAlgo::Sha256 => Self::Sha256(Sha256::new()),
        }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Sha1(h) => h.update(data),
            Self::Sha256(h) => h.update(data),
        }
    }

    fn finalize_hex(self) -> String {
        match self {
            Self::Sha1(h) => crate::config::hex_lower(&h.finalize()),
            Self::Sha256(h) => crate::config::hex_lower(&h.finalize()),
        }
    }
}

pub fn file_hash(path: &Path, algo: HashAlgo) -> Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = InlineHasher::new(algo);
    let mut buf = vec![0u8; IO_BUF_SIZE];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

pub async fn verify_file_hash(path: &Path, spec: HashSpec<'_>) -> Result<bool> {
    let check_path = path.to_path_buf();
    let algo = spec.algo;
    let expected = spec.expected_hex.to_string();
    let actual = tokio::task::spawn_blocking(move || file_hash(&check_path, algo)).await??;
    Ok(actual.eq_ignore_ascii_case(&expected))
}

#[derive(Debug, Clone, Copy)]
pub struct DownloadOptions<'a> {
    pub hash: Option<HashSpec<'a>>,
    pub expected_size: Option<u64>,
    pub skip_existing: bool,
    pub cancel: Option<&'a AtomicBool>,
}

impl<'a> Default for DownloadOptions<'a> {
    fn default() -> Self {
        Self {
            hash: None,
            expected_size: None,
            skip_existing: true,
            cancel: None,
        }
    }
}

enum AttemptOutcome {
    Done(u64),
    Retry {
        newly_downloaded: u64,
        err: anyhow::Error,
    },
    Fatal(anyhow::Error),
}

async fn attempt_download<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    tmp: &Path,
    opts: DownloadOptions<'_>,
    emit_existing_part: bool,
    on_progress: &mut F,
) -> AttemptOutcome
where
    F: FnMut(TransferProgress),
{
    if is_cancelled(opts.cancel) {
        return AttemptOutcome::Fatal(anyhow::anyhow!("Download cancelled"));
    }

    let existing_part = tokio::fs::metadata(tmp)
        .await
        .ok()
        .filter(|m| m.is_file() && m.len() > 0 && opts.expected_size.is_none_or(|sz| m.len() < sz))
        .map(|m| m.len())
        .unwrap_or(0);

    let mut req = client.get(url);
    if existing_part > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={existing_part}-"));
    }

    let resp = match req.send().await {
        Ok(resp) => resp,
        Err(err) => {
            return AttemptOutcome::Retry {
                newly_downloaded: 0,
                err: anyhow::Error::from(err)
                    .context(format!("Failed downloading {}", dest.display())),
            };
        }
    };

    let status = resp.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE && existing_part > 0 {
        let _ = tokio::fs::remove_file(tmp).await;
        return AttemptOutcome::Retry {
            newly_downloaded: 0,
            err: anyhow::anyhow!("Server rejected Range header (416); restarting partial file"),
        };
    }

    if !status.is_success() {
        let err = anyhow::anyhow!("HTTP {status} downloading {}", dest.display());
        return if is_retryable_status(status) {
            AttemptOutcome::Retry {
                newly_downloaded: 0,
                err,
            }
        } else {
            AttemptOutcome::Fatal(err)
        };
    }

    let resuming = existing_part > 0 && status == StatusCode::PARTIAL_CONTENT;
    let total_bytes = opts
        .expected_size
        .or_else(|| {
            resp.content_length()
                .map(|len| if resuming { existing_part + len } else { len })
        })
        .unwrap_or(0);
    let mut downloaded = if resuming { existing_part } else { 0 };
    if resuming && emit_existing_part {
        on_progress(TransferProgress {
            delta_bytes: existing_part,
            fraction: if total_bytes > 0 {
                (downloaded as f32 / total_bytes as f32).clamp(0.0, 1.0)
            } else {
                0.0
            },
        });
    }

    let raw_file = if resuming {
        tokio::fs::OpenOptions::new().append(true).open(tmp).await
    } else {
        tokio::fs::File::create(tmp).await
    };
    let raw_file = match raw_file {
        Ok(file) => file,
        Err(err) => return AttemptOutcome::Fatal(err.into()),
    };

    let mut writer = tokio::io::BufWriter::with_capacity(IO_BUF_SIZE, raw_file);
    let mut inline_hasher = (!resuming)
        .then(|| opts.hash.map(|spec| InlineHasher::new(spec.algo)))
        .flatten();
    let mut stream = resp.bytes_stream();
    let mut last_tick = Instant::now();
    let mut pending_delta = 0u64;
    let mut newly_downloaded = 0u64;

    while let Some(chunk) = stream.next().await {
        if is_cancelled(opts.cancel) {
            let _ = writer.flush().await;
            return AttemptOutcome::Fatal(anyhow::anyhow!("Download cancelled"));
        }
        let bytes = match chunk {
            Ok(bytes) => bytes,
            Err(err) => {
                let _ = writer.flush().await;
                return AttemptOutcome::Retry {
                    newly_downloaded,
                    err: anyhow::Error::from(err).context(format!(
                        "Connection interrupted while downloading {}",
                        dest.display()
                    )),
                };
            }
        };
        if let Err(err) = writer.write_all(&bytes).await {
            let _ = writer.flush().await;
            return AttemptOutcome::Fatal(err.into());
        }
        if let Some(ref mut hasher) = inline_hasher {
            hasher.update(&bytes);
        }
        let n = bytes.len() as u64;
        downloaded += n;
        newly_downloaded += n;
        pending_delta += n;

        if last_tick.elapsed() >= PROGRESS_INTERVAL {
            last_tick = Instant::now();
            let fraction = if total_bytes > 0 {
                (downloaded as f32 / total_bytes as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            on_progress(TransferProgress {
                delta_bytes: pending_delta,
                fraction,
            });
            pending_delta = 0;
        }
    }

    if let Err(err) = writer.flush().await {
        return AttemptOutcome::Fatal(err.into());
    }
    drop(writer);

    if let Some(spec) = opts.hash {
        let actual = if let Some(hasher) = inline_hasher {
            hasher.finalize_hex()
        } else {
            let check_tmp = tmp.to_path_buf();
            let algo = spec.algo;
            match tokio::task::spawn_blocking(move || file_hash(&check_tmp, algo)).await {
                Ok(Ok(hex)) => hex,
                Ok(Err(err)) => return AttemptOutcome::Fatal(err),
                Err(err) => return AttemptOutcome::Fatal(err.into()),
            }
        };
        if !actual.eq_ignore_ascii_case(spec.expected_hex) {
            let _ = tokio::fs::remove_file(tmp).await;
            return AttemptOutcome::Retry {
                newly_downloaded: 0,
                err: anyhow::anyhow!(
                    "Checksum mismatch for {} (expected {}, got {actual})",
                    dest.display(),
                    spec.expected_hex
                ),
            };
        }
    }

    if let Err(err) = tokio::fs::rename(tmp, dest).await {
        return AttemptOutcome::Fatal(err.into());
    }
    on_progress(TransferProgress {
        delta_bytes: pending_delta,
        fraction: 1.0,
    });
    AttemptOutcome::Done(newly_downloaded)
}

async fn supports_range_requests(client: &reqwest::Client, url: &str) -> bool {
    let Ok(resp) = client.head(url).send().await else {
        return false;
    };
    resp.headers()
        .get(reqwest::header::ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("bytes"))
}

fn chunk_path(dest: &Path, idx: usize) -> PathBuf {
    PathBuf::from(format!("{}.part.{idx}", dest.display()))
}

async fn remove_chunk_files(dest: &Path) {
    for idx in 0..SPLIT_CONNECTIONS {
        let _ = tokio::fs::remove_file(chunk_path(dest, idx)).await;
    }
}

struct SplitTransferCtx<'a> {
    client: &'a reqwest::Client,
    url: &'a str,
    total_file_bytes: u64,
    cancel: Option<&'a AtomicBool>,
    progress_cb: std::sync::Mutex<&'a mut (dyn FnMut(TransferProgress) + Send)>,
    downloaded_total: std::sync::atomic::AtomicU64,
}

async fn download_chunk_range(
    ctx: &SplitTransferCtx<'_>,
    path: &Path,
    start: u64,
    end: u64,
) -> Result<u64> {
    let expected_len = end - start + 1;
    let mut newly_downloaded = 0u64;

    for attempt in 1..=MAX_TRANSFER_ATTEMPTS {
        if is_cancelled(ctx.cancel) {
            bail!("Download cancelled");
        }
        let existing = tokio::fs::metadata(path)
            .await
            .ok()
            .filter(|m| m.is_file() && m.len() <= expected_len)
            .map(|m| m.len())
            .unwrap_or(0);

        if existing == expected_len {
            if attempt == 1 && existing > 0 {
                let done = ctx.downloaded_total.fetch_add(existing, Ordering::Relaxed) + existing;
                if let Ok(mut cb) = ctx.progress_cb.lock() {
                    cb(TransferProgress {
                        delta_bytes: existing,
                        fraction: (done as f32 / ctx.total_file_bytes as f32).clamp(0.0, 1.0),
                    });
                }
            }
            return Ok(newly_downloaded);
        }

        if attempt == 1 && existing > 0 {
            let done = ctx.downloaded_total.fetch_add(existing, Ordering::Relaxed) + existing;
            if let Ok(mut cb) = ctx.progress_cb.lock() {
                cb(TransferProgress {
                    delta_bytes: existing,
                    fraction: (done as f32 / ctx.total_file_bytes as f32).clamp(0.0, 1.0),
                });
            }
        }

        let range_start = start + existing;
        let resp = match ctx
            .client
            .get(ctx.url)
            .header(reqwest::header::RANGE, format!("bytes={range_start}-{end}"))
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(err) => {
                if attempt == MAX_TRANSFER_ATTEMPTS {
                    return Err(err.into());
                }
                sleep_or_cancel(retry_delay(attempt), ctx.cancel).await?;
                continue;
            }
        };

        let status = resp.status();
        if status != StatusCode::PARTIAL_CONTENT {
            let err = anyhow::anyhow!("Expected 206 Partial Content for range chunk, got {status}");
            if attempt == MAX_TRANSFER_ATTEMPTS || !is_retryable_status(status) {
                return Err(err);
            }
            sleep_or_cancel(retry_delay(attempt), ctx.cancel).await?;
            continue;
        }

        let raw_file = if existing > 0 {
            tokio::fs::OpenOptions::new()
                .append(true)
                .open(path)
                .await?
        } else {
            tokio::fs::File::create(path).await?
        };
        let mut writer = tokio::io::BufWriter::with_capacity(IO_BUF_SIZE, raw_file);
        let mut stream = resp.bytes_stream();
        let mut last_tick = Instant::now();
        let mut pending_delta = 0u64;
        let mut stream_err = None;

        while let Some(chunk) = stream.next().await {
            if is_cancelled(ctx.cancel) {
                let _ = writer.flush().await;
                bail!("Download cancelled");
            }
            match chunk {
                Ok(bytes) => {
                    writer.write_all(&bytes).await?;
                    let n = bytes.len() as u64;
                    newly_downloaded += n;
                    pending_delta += n;
                    ctx.downloaded_total.fetch_add(n, Ordering::Relaxed);
                    if last_tick.elapsed() >= PROGRESS_INTERVAL {
                        last_tick = Instant::now();
                        let done = ctx.downloaded_total.load(Ordering::Relaxed);
                        if let Ok(mut cb) = ctx.progress_cb.lock() {
                            cb(TransferProgress {
                                delta_bytes: pending_delta,
                                fraction: (done as f32 / ctx.total_file_bytes as f32)
                                    .clamp(0.0, 1.0),
                            });
                        }
                        pending_delta = 0;
                    }
                }
                Err(err) => {
                    stream_err = Some(err);
                    break;
                }
            }
        }

        let _ = writer.flush().await;
        drop(writer);

        if pending_delta > 0 {
            let done = ctx.downloaded_total.load(Ordering::Relaxed);
            if let Ok(mut cb) = ctx.progress_cb.lock() {
                cb(TransferProgress {
                    delta_bytes: pending_delta,
                    fraction: (done as f32 / ctx.total_file_bytes as f32).clamp(0.0, 1.0),
                });
            }
        }

        if let Some(err) = stream_err {
            if attempt == MAX_TRANSFER_ATTEMPTS {
                return Err(err.into());
            }
            sleep_or_cancel(retry_delay(attempt), ctx.cancel).await?;
            continue;
        }

        let final_len = tokio::fs::metadata(path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if final_len == expected_len {
            return Ok(newly_downloaded);
        }
        let _ = tokio::fs::remove_file(path).await;
        if attempt == MAX_TRANSFER_ATTEMPTS {
            bail!(
                "Incomplete chunk for {} (expected {expected_len}, got {final_len})",
                path.display()
            );
        }
        sleep_or_cancel(retry_delay(attempt), ctx.cancel).await?;
    }

    bail!("Exhausted retries for chunk {}", path.display())
}

async fn download_split_to_file<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    tmp: &Path,
    total_bytes: u64,
    opts: DownloadOptions<'_>,
    on_progress: &mut F,
) -> Result<u64>
where
    F: FnMut(TransferProgress) + Send,
{
    let chunk_size = total_bytes.div_ceil(SPLIT_CONNECTIONS as u64);
    let ctx = SplitTransferCtx {
        client,
        url,
        total_file_bytes: total_bytes,
        cancel: opts.cancel,
        progress_cb: std::sync::Mutex::new(on_progress),
        downloaded_total: std::sync::atomic::AtomicU64::new(0),
    };

    let futs = (0..SPLIT_CONNECTIONS).map(|idx| {
        let start = idx as u64 * chunk_size;
        let end = ((idx + 1) as u64 * chunk_size - 1).min(total_bytes - 1);
        let path = chunk_path(dest, idx);
        let ctx_ref = &ctx;
        async move { download_chunk_range(ctx_ref, &path, start, end).await }
    });

    let results = futures::future::try_join_all(futs).await?;
    let total_newly_downloaded: u64 = results.into_iter().sum();

    let raw_out = tokio::fs::File::create(tmp).await?;
    let mut writer = tokio::io::BufWriter::with_capacity(IO_BUF_SIZE, raw_out);
    let mut hasher = opts.hash.map(|spec| InlineHasher::new(spec.algo));
    let mut buf = vec![0u8; IO_BUF_SIZE];

    for idx in 0..SPLIT_CONNECTIONS {
        let path = chunk_path(dest, idx);
        let mut reader = tokio::fs::File::open(&path).await?;
        loop {
            let n = tokio::io::AsyncReadExt::read(&mut reader, &mut buf).await?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n]).await?;
            if let Some(ref mut h) = hasher {
                h.update(&buf[..n]);
            }
        }
    }
    writer.flush().await?;
    drop(writer);

    if let (Some(spec), Some(h)) = (opts.hash, hasher) {
        let actual = h.finalize_hex();
        if !actual.eq_ignore_ascii_case(spec.expected_hex) {
            let _ = tokio::fs::remove_file(tmp).await;
            remove_chunk_files(dest).await;
            bail!(
                "Checksum mismatch for {} (expected {}, got {actual})",
                dest.display(),
                spec.expected_hex
            );
        }
    }

    tokio::fs::rename(tmp, dest).await?;
    remove_chunk_files(dest).await;
    if let Ok(mut cb) = ctx.progress_cb.lock() {
        cb(TransferProgress {
            delta_bytes: 0,
            fraction: 1.0,
        });
    }
    Ok(total_newly_downloaded)
}

pub async fn download_to_file<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    opts: DownloadOptions<'_>,
    mut on_progress: F,
) -> Result<u64>
where
    F: FnMut(TransferProgress) + Send,
{
    if is_cancelled(opts.cancel) {
        bail!("Download cancelled");
    }

    if opts.skip_existing && dest.is_file() {
        let size_ok = opts
            .expected_size
            .is_none_or(|sz| std::fs::metadata(dest).is_ok_and(|m| m.len() == sz));
        let hash_ok = if !size_ok {
            false
        } else if let Some(spec) = opts.hash {
            verify_file_hash(dest, spec).await.unwrap_or(false)
        } else {
            std::fs::metadata(dest).is_ok_and(|m| m.len() > 0)
        };
        if hash_ok {
            on_progress(TransferProgress {
                delta_bytes: 0,
                fraction: 1.0,
            });
            return Ok(0);
        }
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let _permit = download_semaphore()
        .acquire()
        .await
        .context("Download concurrency limiter closed")?;

    let tmp = PathBuf::from(format!("{}.part", dest.display()));
    let has_split_chunks = chunk_path(dest, 0).is_file();
    if let Some(total_bytes) = opts.expected_size
        && total_bytes >= MIN_SPLIT_FILE_BYTES
        && (!tmp.is_file() || has_split_chunks)
        && (has_split_chunks || supports_range_requests(client, url).await)
    {
        return download_split_to_file(
            client,
            url,
            dest,
            &tmp,
            total_bytes,
            opts,
            &mut on_progress,
        )
        .await;
    }

    let mut total_newly_downloaded = 0u64;

    for attempt in 1..=MAX_TRANSFER_ATTEMPTS {
        let emit_existing_part = attempt == 1;
        match attempt_download(
            client,
            url,
            dest,
            &tmp,
            opts,
            emit_existing_part,
            &mut on_progress,
        )
        .await
        {
            AttemptOutcome::Done(n) => return Ok(total_newly_downloaded + n),
            AttemptOutcome::Fatal(err) => return Err(err),
            AttemptOutcome::Retry {
                newly_downloaded,
                err,
            } => {
                total_newly_downloaded += newly_downloaded;
                if attempt == MAX_TRANSFER_ATTEMPTS {
                    return Err(err);
                }
                tracing::warn!(
                    "Download retry {attempt}/{MAX_TRANSFER_ATTEMPTS} for {}: {err}",
                    dest.display()
                );
                sleep_or_cancel(retry_delay(attempt), opts.cancel).await?;
            }
        }
    }

    bail!("Exhausted retries downloading {}", dest.display())
}
