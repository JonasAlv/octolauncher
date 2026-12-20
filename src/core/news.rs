use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsItem {
    pub title: String,
    pub date: String,
    pub body: String,
    pub url: Option<String>,
    pub author: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct NewsFeed {
    items: Vec<NewsItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NewsCache {
    announcements: Vec<NewsItem>,
    patch_notes: Vec<NewsItem>,
}

fn news_cache_path() -> Result<PathBuf> {
    Ok(crate::config::app_config_dir()?.join("news_cache.toml"))
}

pub fn load_cached_news() -> Option<(Vec<NewsItem>, Vec<NewsItem>)> {
    let path = news_cache_path().ok()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let cache: NewsCache = toml::from_str(&raw).ok()?;
    Some((cache.announcements, cache.patch_notes))
}

pub async fn save_cached_news(announcements: &[NewsItem], patch_notes: &[NewsItem]) {
    let Ok(path) = news_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let cache = NewsCache {
        announcements: announcements.to_vec(),
        patch_notes: patch_notes.to_vec(),
    };
    if let Ok(raw) = toml::to_string_pretty(&cache) {
        let tmp = path.with_extension("tmp");
        if tokio::fs::write(&tmp, raw).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &path).await;
        }
    }
}

pub async fn fetch_news(forum: u8) -> Result<Vec<NewsItem>> {
    let base = crate::config::SERVER
        .endpoints
        .base_url
        .trim_end_matches('/');
    let url = format!("{base}/forum/octonews.php?mode=list&forum={forum}&limit=5");
    let resp = crate::core::transfer::octowow_http_client_builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()?
        .get(&url)
        .send()
        .await?
        .error_for_status()?;

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let body = resp.text().await?;
    if !content_type.contains("json") && body.trim_start().starts_with('<') {
        bail!("Blocked by octowow.st firewall challenge on /forum/octonews.php");
    }

    let feed: NewsFeed = serde_json::from_str(&body).context("Failed to parse news feed JSON")?;
    Ok(feed.items)
}
