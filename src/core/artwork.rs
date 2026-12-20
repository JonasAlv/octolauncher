use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;

use serde::{Deserialize, Serialize};

use crate::config::SERVER;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtworkItem {
    pub id: String,
    pub title: String,
    pub artist_name: String,
    pub artist_url: Option<String>,
    pub thumb_url: String,
    pub full_url: String,
}

pub fn artworks_dir() -> Result<PathBuf> {
    Ok(crate::config::app_config_dir()?.join("artworks"))
}

fn thumbs_dir() -> Result<PathBuf> {
    Ok(artworks_dir()?.join("thumbs"))
}

#[derive(Serialize, Deserialize)]
struct ArtworkIndex {
    items: Vec<ArtworkItem>,
}

fn index_file_path() -> Result<PathBuf> {
    Ok(artworks_dir()?.join("index.toml"))
}

pub fn load_cached_artworks_index() -> Option<Vec<ArtworkItem>> {
    let path = index_file_path().ok()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let idx: ArtworkIndex = toml::from_str(&raw).ok()?;
    (!idx.items.is_empty()).then_some(idx.items)
}

async fn save_artworks_index(items: &[ArtworkItem]) {
    let Ok(path) = index_file_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let idx = ArtworkIndex {
        items: items.to_vec(),
    };
    if let Ok(raw) = toml::to_string_pretty(&idx) {
        let tmp = path.with_extension("tmp");
        if tokio::fs::write(&tmp, raw).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &path).await;
        }
    }
}

fn abs_url(raw: &str) -> String {
    if raw.starts_with("http://") || raw.starts_with("https://") {
        raw.to_string()
    } else if raw.starts_with('/') {
        format!("{}{raw}", SERVER.endpoints.base_url)
    } else {
        format!("{}/{raw}", SERVER.endpoints.base_url)
    }
}

fn ext_from_url(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.ends_with(".webp") {
        "webp"
    } else if lower.ends_with(".png") {
        "png"
    } else {
        "jpg"
    }
}

fn slug_from_url(url: &str) -> String {
    let file = url.rsplit('/').next().unwrap_or("artwork");
    let stem = file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file);
    stem.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub fn cached_artwork_path(id: &str) -> Option<PathBuf> {
    let dir = artworks_dir().ok()?;
    for ext in ["jpg", "png", "webp"] {
        let p = dir.join(format!("{id}.{ext}"));
        if let Ok(meta) = std::fs::metadata(&p)
            && meta.is_file()
            && meta.len() > 0
        {
            return Some(p);
        }
    }
    None
}

pub fn cached_thumb_path(id: &str) -> Option<PathBuf> {
    let dir = thumbs_dir().ok()?;
    for ext in ["webp", "jpg", "png"] {
        let p = dir.join(format!("{id}.{ext}"));
        if let Ok(meta) = std::fs::metadata(&p)
            && meta.is_file()
            && meta.len() > 0
        {
            return Some(p);
        }
    }
    None
}

fn http_client() -> Result<reqwest::Client, String> {
    crate::core::transfer::octowow_http_client_builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

async fn download_to_cache<F: FnMut(u8)>(
    id: &str,
    url: &str,
    is_thumb: bool,
    on_progress: &mut F,
) -> Result<(String, PathBuf), String> {
    let dir = if is_thumb {
        thumbs_dir()
    } else {
        artworks_dir()
    }
    .map_err(|e| e.to_string())?;
    let path = dir.join(format!("{id}.{}", ext_from_url(url)));

    if is_thumb && let Some(existing) = cached_thumb_path(id) {
        on_progress(100);
        return Ok((id.to_string(), existing));
    }

    let client = http_client()?;
    let mut last_pct: u8 = 0;
    crate::core::transfer::download_to_file(
        &client,
        url,
        &path,
        crate::core::transfer::DownloadOptions::default(),
        |p| {
            let pct = (p.fraction * 100.0).round().clamp(0.0, 100.0) as u8;
            if pct != last_pct {
                last_pct = pct;
                on_progress(pct);
            }
        },
    )
    .await
    .map_err(|e| format!("Failed to download artwork {id}: {e}"))?;

    let final_path = if is_thumb {
        let p = path.clone();
        tokio::task::spawn_blocking(move || normalize_thumb_on_disk(&p))
            .await
            .ok()
            .flatten()
            .unwrap_or(path)
    } else {
        path
    };

    on_progress(100);
    Ok((id.to_string(), final_path))
}

pub async fn ensure_artwork_file(
    id: String,
    url: String,
    is_thumb: bool,
) -> Result<(String, PathBuf), String> {
    download_to_cache(&id, &url, is_thumb, &mut |_| {}).await
}

pub async fn ensure_artwork_with_progress<F: FnMut(u8)>(
    id: String,
    primary_url: String,
    fallback_url: String,
    mut on_progress: F,
) -> Result<(String, PathBuf), String> {
    match download_to_cache(&id, &primary_url, false, &mut on_progress).await {
        Ok(ok) => Ok(ok),
        Err(err) if fallback_url != primary_url => {
            download_to_cache(&id, &fallback_url, false, &mut on_progress)
                .await
                .map_err(|_| err)
        }
        Err(err) => Err(err),
    }
}

pub fn decode_background_rgba(path: &std::path::Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?;
    let (w, h) = (img.width(), img.height());
    let resized = if w > 1920 || h > 1080 {
        img.thumbnail(1920, 1080)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let (rw, rh) = rgba.dimensions();
    Some((rw, rh, rgba.into_raw()))
}

const THUMB_WIDTH: u32 = 220;
const THUMB_HEIGHT: u32 = 110;

fn save_resized_thumb_jpg(
    img: &image::DynamicImage,
    orig_path: &std::path::Path,
) -> Option<PathBuf> {
    let jpg_path = orig_path.with_extension("jpg");
    let tmp_path = orig_path.with_extension("thumb.tmp");
    let rgb = img.to_rgb8();
    let mut file = std::fs::File::create(&tmp_path).ok()?;
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 88);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    drop(file);
    std::fs::rename(&tmp_path, &jpg_path).ok()?;
    if orig_path != jpg_path {
        let _ = std::fs::remove_file(orig_path);
    }
    Some(jpg_path)
}

fn normalize_thumb_on_disk(path: &std::path::Path) -> Option<PathBuf> {
    let img = image::open(path).ok()?;
    if img.width() == THUMB_WIDTH && img.height() == THUMB_HEIGHT {
        return Some(path.to_path_buf());
    }
    let resized = img.resize_to_fill(
        THUMB_WIDTH,
        THUMB_HEIGHT,
        image::imageops::FilterType::Triangle,
    );
    save_resized_thumb_jpg(&resized, path)
}

pub fn decode_thumb_rgba(path: &std::path::Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?;
    let final_img = if img.width() == THUMB_WIDTH && img.height() == THUMB_HEIGHT {
        img
    } else {
        let resized = img.resize_to_fill(
            THUMB_WIDTH,
            THUMB_HEIGHT,
            image::imageops::FilterType::Triangle,
        );
        let _ = save_resized_thumb_jpg(&resized, path);
        resized
    };
    let rgba = final_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

pub fn missing_thumb_count(items: &[ArtworkItem]) -> usize {
    items
        .iter()
        .filter(|item| {
            cached_thumb_path(&item.id).is_none() || cached_artwork_path(&item.id).is_none()
        })
        .count()
}

pub async fn load_cached_thumbs_batch(ids: Vec<String>) -> Vec<(String, u32, u32, Vec<u8>)> {
    let paths: Vec<(String, PathBuf)> = ids
        .into_iter()
        .filter_map(|id| cached_thumb_path(&id).map(|p| (id, p)))
        .collect();
    if paths.is_empty() {
        return Vec::new();
    }

    tokio::task::spawn_blocking(move || {
        std::thread::scope(|s| {
            let handles: Vec<_> = paths
                .into_iter()
                .map(|(id, path)| {
                    s.spawn(move || decode_thumb_rgba(&path).map(|(w, h, rgba)| (id, w, h, rgba)))
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().ok().flatten())
                .collect()
        })
    })
    .await
    .unwrap_or_default()
}

pub async fn download_all_thumbs<F: FnMut(usize, usize)>(
    items: Vec<(String, String, String)>,
    mut on_progress: F,
) -> Result<usize, String> {
    use futures::StreamExt;
    let missing: Vec<(String, String, String)> = items
        .into_iter()
        .filter(|(id, _, _)| cached_thumb_path(id).is_none() || cached_artwork_path(id).is_none())
        .collect();
    let total = missing.len();
    if total == 0 {
        return Ok(0);
    }
    on_progress(0, total);
    let mut done = 0usize;
    let mut downloaded = 0usize;
    let mut stream = futures::stream::iter(missing.into_iter().map(
        |(id, full_url, thumb_url)| async move {
            let full_ok = if cached_artwork_path(&id).is_some() {
                true
            } else {
                ensure_artwork_with_progress(id.clone(), full_url, thumb_url.clone(), |_| {})
                    .await
                    .is_ok()
            };
            let thumb_ok = if cached_thumb_path(&id).is_some() {
                true
            } else {
                ensure_artwork_file(id, thumb_url, true).await.is_ok()
            };
            full_ok && thumb_ok
        },
    ))
    .buffer_unordered(4);

    while let Some(ok) = stream.next().await {
        done += 1;
        if ok {
            downloaded += 1;
        }
        on_progress(done, total);
    }
    Ok(downloaded)
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let delta = max - min;
    if delta < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
    let mut h = if (max - r).abs() < f32::EPSILON {
        ((g - b) / delta) % 6.0
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    if h < 0.0 {
        h += 6.0;
    }
    (h / 6.0, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s < 1e-5 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        hue2rgb(h + 1.0 / 3.0).clamp(0.0, 1.0),
        hue2rgb(h).clamp(0.0, 1.0),
        hue2rgb(h - 1.0 / 3.0).clamp(0.0, 1.0),
    )
}

#[derive(Serialize, Deserialize, Default)]
struct AccentCache {
    accents: HashMap<String, [f32; 3]>,
}

fn accents_file_path() -> Result<PathBuf> {
    Ok(artworks_dir()?.join("accents.toml"))
}

fn load_accent_cache() -> AccentCache {
    let Ok(path) = accents_file_path() else {
        return AccentCache::default();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return AccentCache::default();
    };
    toml::from_str(&raw).unwrap_or_default()
}

fn save_accent_cache(cache: &AccentCache) {
    let Ok(path) = accents_file_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(raw) = toml::to_string_pretty(cache) {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Returns the cached dominant accent for `id` from `artworks/accents.toml`, or computes and caches it once.
pub fn get_or_extract_artwork_accent(id: &str, path: &std::path::Path) -> Option<(f32, f32, f32)> {
    let mut cache = load_accent_cache();
    if let Some(&[r, g, b]) = cache.accents.get(id) {
        return Some((r, g, b));
    }
    let (r, g, b) = extract_dominant_accent(path)?;
    cache.accents.insert(id.to_string(), [r, g, b]);
    save_accent_cache(&cache);
    Some((r, g, b))
}

/// Extracts a vibrant dominant accent color `(r, g, b)` in `0.0..=1.0` from a cached artwork file.
pub fn extract_dominant_accent(path: &std::path::Path) -> Option<(f32, f32, f32)> {
    let img = image::open(path).ok()?;
    extract_dominant_accent_from_image(img)
}

/// Extracts a vibrant dominant accent color `(r, g, b)` in `0.0..=1.0` from encoded image bytes.
pub fn extract_dominant_accent_from_bytes(bytes: &[u8]) -> Option<(f32, f32, f32)> {
    let img = image::load_from_memory(bytes).ok()?;
    extract_dominant_accent_from_image(img)
}

fn extract_dominant_accent_from_image(img: image::DynamicImage) -> Option<(f32, f32, f32)> {
    let thumb = img.thumbnail(64, 64).to_rgb8();

    // 24 fine hue buckets (15° each) weighted by chroma & saturation so vivid focal colors
    // win over dark shadowy backgrounds, then normalized into a crisp UI accent range.
    let mut buckets = [(0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32); 24];
    let mut sum_all = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);

    for px in thumb.pixels() {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;
        sum_all.0 += r;
        sum_all.1 += g;
        sum_all.2 += b;
        sum_all.3 += 1.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let chroma = max - min;
        let (h, sat, l) = rgb_to_hsl(r, g, b);
        if max < 0.22 || l > 0.88 || chroma < 0.12 || sat < 0.20 {
            continue;
        }

        let idx = ((h * 24.0) as usize).min(23);
        let mid_lum = (1.0 - (l - 0.52).abs() * 1.5).max(0.15);
        let weight = chroma * sat * sat * mid_lum;
        if let Some(slot) = buckets.get_mut(idx) {
            slot.0 += r * weight;
            slot.1 += g * weight;
            slot.2 += b * weight;
            slot.3 += weight;
        }
    }

    let best = buckets
        .iter()
        .copied()
        .filter(|b| b.3 > 0.0)
        .max_by(|a, b| a.3.total_cmp(&b.3));

    if let Some((r, g, b, w)) = best {
        let (h, s, l) = rgb_to_hsl(r / w, g / w, b / w);
        // Keep the artwork's hue while ensuring vibrant, non-muddy UI accent saturation/lightness.
        Some(hsl_to_rgb(h, s.max(0.50), l.clamp(0.48, 0.64)))
    } else if sum_all.3 > 0.0 {
        let (h, s, l) = rgb_to_hsl(
            sum_all.0 / sum_all.3,
            sum_all.1 / sum_all.3,
            sum_all.2 / sum_all.3,
        );
        Some(hsl_to_rgb(h, s.clamp(0.25, 0.55), l.clamp(0.48, 0.62)))
    } else {
        None
    }
}

fn unescape_html(s: &str) -> String {
    s.replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    unescape_html(out.trim())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub async fn fetch_artworks() -> Result<Vec<ArtworkItem>, String> {
    let html = http_client()?
        .get(&SERVER.endpoints.artworks_url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch artworks: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Artworks HTTP error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed reading artworks page: {e}"))?;
    let items = parse_artworks_html(&html);
    if !items.is_empty() {
        save_artworks_index(&items).await;
    }
    Ok(items)
}

fn parse_artworks_html(html: &str) -> Vec<ArtworkItem> {
    let mut items = Vec::new();
    let mut cursor = 0;

    while let Some(rel_modal) = html[cursor..].find("openModal('") {
        let modal_start = cursor + rel_modal + "openModal('".len();
        let Some(rel_end) = html[modal_start..].find('\'') else {
            break;
        };
        let full_raw = &html[modal_start..modal_start + rel_end];
        let full_url = abs_url(full_raw);

        // Look backwards in a small window for the matching <img src="...">
        let lookback_start = (cursor + rel_modal).saturating_sub(320);
        let lookback = &html[lookback_start..cursor + rel_modal];
        let thumb_url = lookback
            .rsplit("src=\"")
            .next()
            .and_then(|s| s.split('"').next())
            .map(abs_url)
            .unwrap_or_else(|| full_url.clone());

        // Look forward for the caption div (orange-text)
        let after_modal = modal_start + rel_end;
        let Some(rel_cap_cls) = html[after_modal..].find("orange-text") else {
            cursor = after_modal;
            continue;
        };
        let cap_tag_start = after_modal + rel_cap_cls;
        let Some(rel_gt) = html[cap_tag_start..].find('>') else {
            cursor = cap_tag_start;
            continue;
        };
        let cap_inner_start = cap_tag_start + rel_gt + 1;
        let Some(rel_div_end) = html[cap_inner_start..].find("</div>") else {
            cursor = cap_inner_start;
            continue;
        };
        let cap_inner = &html[cap_inner_start..cap_inner_start + rel_div_end];
        cursor = cap_inner_start + rel_div_end + "</div>".len();

        let title_raw = cap_inner.split("<br").next().unwrap_or(cap_inner);
        let title = strip_tags(title_raw)
            .trim_end_matches(',')
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }

        let (artist_name, artist_url) = if let Some((_, after_href)) =
            cap_inner.split_once("href=\"")
            && let Some((href, rest)) = after_href.split_once('"')
            && let Some((_, link_body_start)) = rest.split_once('>')
            && let Some((link_text, _)) = link_body_start.split_once("</a>")
        {
            (strip_tags(link_text), Some(unescape_html(href.trim())))
        } else {
            let after_br = cap_inner.split_once("<br").map(|(_, r)| r).unwrap_or("");
            let name = strip_tags(after_br.trim_start_matches('>'));
            (
                if name.is_empty() {
                    "OctoWoW".to_string()
                } else {
                    name
                },
                None,
            )
        };

        let id = slug_from_url(full_raw);
        if !items.iter().any(|existing: &ArtworkItem| existing.id == id) {
            items.push(ArtworkItem {
                id,
                title,
                artist_name,
                artist_url,
                thumb_url,
                full_url,
            });
        }
    }

    items
}

#[cfg(test)]
mod tests {
    use super::parse_artworks_html;

    #[test]
    fn parse_artworks_html_extracts_title_artist_and_urls() {
        let html = r#"
            <div class="framed">
                <img src="/turtle_assets/build/assets/Moonwhisper_Coast-zwq7qELD.webp" onclick="openModal('/turtle_assets/build/assets/Moonwhisper_Coast-Be-tD1Vx.jpg')">
            </div>
            <div class="mb-5 text-center orange-text mt-2">Moonwhisper Coast, <br><a href="https://lionelschramm.carrd.co/" target="_blank">Lionel Schramm</a></div>
        "#;
        let items = parse_artworks_html(html);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Moonwhisper Coast");
        assert_eq!(items[0].artist_name, "Lionel Schramm");
        assert_eq!(
            items[0].artist_url.as_deref(),
            Some("https://lionelschramm.carrd.co/")
        );
        assert_eq!(
            items[0].thumb_url,
            "https://octowow.st/turtle_assets/build/assets/Moonwhisper_Coast-zwq7qELD.webp"
        );
        assert_eq!(
            items[0].full_url,
            "https://octowow.st/turtle_assets/build/assets/Moonwhisper_Coast-Be-tD1Vx.jpg"
        );
    }
}
