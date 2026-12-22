pub mod schema;
pub mod server;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result};
use directories::BaseDirs;

pub use schema::{ClientBranch, ClientLocale, Preferences, ServerKind};
pub use server::SERVER;

pub fn app_config_dir() -> Result<PathBuf> {
    let base = BaseDirs::new().context("Could not determine OS config directory")?;
    Ok(base.config_dir().join("octolauncher"))
}

pub fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn config_file_path() -> Result<PathBuf> {
    Ok(app_config_dir()?.join("preferences.toml"))
}

static ACTIVE_LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init_log_file_path() -> Result<PathBuf> {
    if let Some(existing) = ACTIVE_LOG_PATH.get() {
        return Ok(existing.clone());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = app_config_dir()?
        .join("logs")
        .join(format!("octolauncher-{stamp}.log"));
    let _ = ACTIVE_LOG_PATH.set(path.clone());
    Ok(path)
}

pub fn prune_old_logs(logs_dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(logs_dir) else {
        return;
    };
    let mut logs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            if !(name.starts_with("octolauncher-") && name.ends_with(".log")) {
                return None;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((modified, path))
        })
        .collect();

    logs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, old_path) in logs.into_iter().skip(keep) {
        let _ = std::fs::remove_file(old_path);
    }
}

pub fn log_file_path() -> Result<PathBuf> {
    if let Some(existing) = ACTIVE_LOG_PATH.get() {
        return Ok(existing.clone());
    }
    init_log_file_path()
}

#[cfg(target_os = "linux")]
pub fn prefix_dir(kind: &str) -> Result<PathBuf> {
    Ok(app_config_dir()?.join("prefix").join(kind))
}

pub fn load_preferences() -> Preferences {
    let Ok(path) = config_file_path() else {
        return Preferences::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(raw) => toml::from_str(&raw).unwrap_or_else(|err| {
            tracing::warn!("Failed to parse preferences at {}: {err}", path.display());
            Preferences::default()
        }),
        Err(_) => Preferences::default(),
    }
}

pub fn save_toml_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = toml::to_string_pretty(value)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save_preferences(prefs: &Preferences) -> Result<()> {
    let path = config_file_path()?;
    save_toml_atomic(&path, prefs)
}

/// Resolves a relative path case-insensitively on Linux (ext4/btrfs) when an existing
/// directory/file has different casing (e.g. `wow.exe` or `interface/addons`), falling
/// back to the canonical casing if it doesn't exist yet.
pub fn resolve_path_ci(base: &Path, parts: &[&str]) -> PathBuf {
    let mut cur = base.to_path_buf();
    for part in parts {
        let exact = cur.join(part);
        if exact.exists() {
            cur = exact;
            continue;
        }
        let matched = std::fs::read_dir(&cur).ok().and_then(|entries| {
            entries.flatten().find_map(|e| {
                let name = e.file_name();
                name.to_string_lossy()
                    .eq_ignore_ascii_case(part)
                    .then(|| e.path())
            })
        });
        cur = matched.unwrap_or(exact);
    }
    cur
}

pub fn is_valid_client_dir(dir: &Path) -> bool {
    let wow_exe = resolve_path_ci(dir, &["WoW.exe"]);
    let exe_ok = std::fs::metadata(&wow_exe)
        .map(|m| m.is_file() && m.len() >= 4_620_000)
        .unwrap_or(false);
    exe_ok && resolve_path_ci(dir, &["Data"]).is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_toml_roundtrip() -> anyhow::Result<()> {
        let prefs = Preferences::default();
        let encoded = toml::to_string_pretty(&prefs)?;
        let decoded: Preferences = toml::from_str(&encoded)?;
        assert_eq!(decoded.locale, prefs.locale);
        assert_eq!(decoded.server, prefs.server);
        assert_eq!(decoded.config.far_clip, prefs.config.far_clip);
        Ok(())
    }

    #[test]
    fn resolve_path_ci_and_valid_client_dir() -> anyhow::Result<()> {
        let base = std::env::temp_dir().join(format!("octo_rs_cfg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("data"))?;
        let wow = base.join("wow.exe");
        std::fs::write(&wow, vec![0u8; 1024])?;

        let resolved_wow = resolve_path_ci(&base, &["WoW.exe"]);
        let resolved_data = resolve_path_ci(&base, &["Data"]);
        assert!(resolved_wow.is_file());
        assert!(resolved_data.is_dir());
        assert!(
            resolved_wow
                .to_string_lossy()
                .eq_ignore_ascii_case(&wow.to_string_lossy())
        );
        assert!(
            resolved_data
                .to_string_lossy()
                .eq_ignore_ascii_case(&base.join("data").to_string_lossy())
        );
        #[cfg(not(windows))]
        {
            assert_eq!(resolved_wow, wow);
            assert_eq!(resolved_data, base.join("data"));
        }
        assert!(!is_valid_client_dir(&base));

        std::fs::write(&wow, vec![0u8; 4_700_000])?;
        assert!(is_valid_client_dir(&base));

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }

    #[test]
    fn prune_old_logs_keeps_ten_most_recent() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("octo_rs_logs_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;

        for i in 1..=13 {
            let name = format!("octolauncher-2026-12-{i:02}_00-00-00.log");
            std::fs::write(dir.join(name), b"log")?;
        }
        std::fs::write(dir.join("unrelated.txt"), b"keep")?;

        prune_old_logs(&dir, 10);

        let remaining: Vec<String> = std::fs::read_dir(&dir)?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("octolauncher-"))
            .collect();
        assert_eq!(remaining.len(), 10);
        assert!(!dir.join("octolauncher-2026-12-01_00-00-00.log").exists());
        assert!(!dir.join("octolauncher-2026-12-02_00-00-00.log").exists());
        assert!(!dir.join("octolauncher-2026-12-03_00-00-00.log").exists());
        assert!(dir.join("octolauncher-2026-12-13_00-00-00.log").exists());
        assert!(dir.join("unrelated.txt").exists());

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
