use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures::StreamExt;
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::Sha256;
use tokio::io::AsyncWriteExt;

const IO_BUF_SIZE: usize = 256 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(120);
const DEFAULT_UA: &str = "octolauncher/0.1";
const OCTOWOW_UA: &str = "node-fetch/1.0 (+https://github.com/bitinn/node-fetch)";

pub fn http_client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder().user_agent(DEFAULT_UA)
}

pub fn octowow_http_client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder().user_agent(OCTOWOW_UA)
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

pub async fn download_to_file<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    opts: DownloadOptions<'_>,
    mut on_progress: F,
) -> Result<u64>
where
    F: FnMut(TransferProgress),
{
    if opts.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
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

    let tmp = PathBuf::from(format!("{}.part", dest.display()));
    let existing_part = tokio::fs::metadata(&tmp)
        .await
        .ok()
        .filter(|m| m.is_file() && m.len() > 0 && opts.expected_size.is_none_or(|sz| m.len() < sz))
        .map(|m| m.len())
        .unwrap_or(0);

    let mut req = client.get(url);
    if existing_part > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={existing_part}-"));
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("Failed downloading {}", dest.display()))?
        .error_for_status()
        .with_context(|| format!("HTTP error downloading {}", dest.display()))?;

    let resuming = existing_part > 0 && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let total_bytes = opts
        .expected_size
        .or_else(|| {
            resp.content_length()
                .map(|len| if resuming { existing_part + len } else { len })
        })
        .unwrap_or(0);
    let mut downloaded = if resuming { existing_part } else { 0 };
    if resuming {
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
        tokio::fs::OpenOptions::new()
            .append(true)
            .open(&tmp)
            .await?
    } else {
        tokio::fs::File::create(&tmp).await?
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
        if opts.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            let _ = writer.flush().await;
            bail!("Download cancelled");
        }
        let bytes = chunk?;
        writer.write_all(&bytes).await?;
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
    writer.flush().await?;
    drop(writer);

    if let Some(spec) = opts.hash {
        let actual = if let Some(hasher) = inline_hasher {
            hasher.finalize_hex()
        } else {
            let check_tmp = tmp.clone();
            let algo = spec.algo;
            tokio::task::spawn_blocking(move || file_hash(&check_tmp, algo)).await??
        };
        if !actual.eq_ignore_ascii_case(spec.expected_hex) {
            let _ = tokio::fs::remove_file(&tmp).await;
            bail!(
                "Checksum mismatch for {} (expected {}, got {actual})",
                dest.display(),
                spec.expected_hex
            );
        }
    }

    tokio::fs::rename(&tmp, dest).await?;
    on_progress(TransferProgress {
        delta_bytes: pending_delta,
        fraction: 1.0,
    });
    Ok(newly_downloaded)
}
