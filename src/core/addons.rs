use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct TocData {
    pub title: Option<String>,
    pub notes: Option<String>,
    pub dependencies: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteAddon {
    pub name: String,
    pub git: String,
    pub branch: Option<String>,
    #[serde(default)]
    pub install_dir: Option<String>,
    pub toc: Option<TocData>,
    pub description: Option<String>,
    pub dependencies: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct AddonInfo {
    pub name: String,
    pub display_title: String,
    pub git_url: String,
    pub branch: Option<String>,
    pub install_dir: Option<String>,
    pub installed: bool,
    pub description: Option<String>,
    pub dependencies: Vec<String>,
    pub bundled_addons: Vec<String>,
    pub optional_addons: Vec<String>,
}

impl AddonInfo {
    pub fn folder_name(&self) -> &str {
        self.install_dir.as_deref().unwrap_or(&self.name)
    }
}

use crate::config::resolve_path_ci;

pub fn addons_dir(client_dir: &Path) -> PathBuf {
    resolve_path_ci(client_dir, &["Interface", "AddOns"])
}

pub fn strip_wow_colors(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'|' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'r' {
                i += 2;
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b'n' {
                out.push(' ');
                i += 2;
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b'c' && i + 10 <= bytes.len() {
                i += 10;
                continue;
            }
            if i + 1 < bytes.len()
                && bytes[i + 1] == b'T'
                && let Some(rel_end) = input[i + 2..].find("|t")
            {
                i += 2 + rel_end + 2;
                continue;
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out.trim().to_string()
}

pub fn normalize_description(input: &str) -> String {
    let cleaned = strip_wow_colors(input);
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_dep_list(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

pub fn parse_toc_metadata(addon_dir: &Path) -> TocData {
    let Ok(entries) = std::fs::read_dir(addon_dir) else {
        return TocData::default();
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("toc")
            && let Ok(raw) = std::fs::read_to_string(&path)
        {
            let mut toc = TocData::default();
            for line in raw.lines() {
                let line = line.trim_start_matches('\u{feff}');
                if let Some(rest) = line.strip_prefix("## ")
                    && let Some((k, v)) = rest.split_once(':')
                {
                    let val = v.trim().to_string();
                    match k.trim() {
                        "Title" => toc.title = Some(val),
                        "Notes" => toc.notes = Some(val),
                        "Dependencies" | "RequiredDeps" => toc.dependencies = Some(val),
                        _ => {}
                    }
                }
            }
            return toc;
        }
    }
    TocData::default()
}

pub async fn fetch_addon_catalog(client_dir: Option<&Path>) -> Result<Vec<AddonInfo>> {
    let catalog = crate::core::catalogs::load_addons_catalog();
    let addons_url = crate::config::SERVER.endpoints.addons_url.trim();
    let mut list: Vec<RemoteAddon> = if addons_url.is_empty() {
        Vec::new()
    } else {
        match crate::core::transfer::http_client_builder()
            .build()?
            .get(addons_url)
            .send()
            .await
        {
            Ok(resp) => match resp.error_for_status() {
                Ok(ok) => ok.json::<Vec<RemoteAddon>>().await.unwrap_or_else(|err| {
                    tracing::warn!("Failed to parse remote addons.json, using TOML catalog: {err}");
                    Vec::new()
                }),
                Err(err) => {
                    tracing::warn!("Remote addons.json HTTP error, using TOML catalog: {err}");
                    Vec::new()
                }
            },
            Err(err) => {
                tracing::warn!("Failed to fetch remote addons.json, using TOML catalog: {err}");
                Vec::new()
            }
        }
    };

    let mut bundled_map: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut optional_map: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for custom in catalog.custom_addons {
        if !custom.bundled_addons.is_empty() {
            bundled_map.insert(custom.name.to_ascii_lowercase(), custom.bundled_addons);
        }
        if !custom.optional_addons.is_empty() {
            optional_map.insert(custom.name.to_ascii_lowercase(), custom.optional_addons);
        }
        let remote = RemoteAddon {
            name: custom.name.clone(),
            git: custom.git_url,
            branch: custom.branch,
            install_dir: custom.install_dir,
            toc: None,
            description: custom.description,
            dependencies: None,
        };
        if let Some(pos) = list
            .iter()
            .position(|a| a.name.eq_ignore_ascii_case(&remote.name))
        {
            list[pos] = remote;
        } else {
            list.push(remote);
        }
    }

    let base = client_dir.map(addons_dir);

    let mut dir_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for a in &list {
        let folder = a.install_dir.as_deref().unwrap_or(&a.name);
        *dir_counts.entry(folder.to_ascii_lowercase()).or_insert(0) += 1;
    }

    let out = list
        .into_iter()
        .filter(|a| !matches!(a.name.as_str(), "NampowerSettings" | "UnitXP_SP3_Addon"))
        .map(|a| {
            let folder = a.install_dir.as_deref().unwrap_or(&a.name);
            let shared_dir = dir_counts
                .get(&folder.to_ascii_lowercase())
                .copied()
                .unwrap_or(0)
                > 1;
            let local_dir = base.as_ref().map(|b| b.join(folder));
            let dir_exists = local_dir.as_ref().is_some_and(|d| d.is_dir());
            let installed = if dir_exists && shared_dir {
                local_dir
                    .as_deref()
                    .is_some_and(|d| repo_origin_matches(d, &a.git))
            } else {
                dir_exists
            };
            let local_toc = if installed {
                local_dir
                    .as_deref()
                    .map(parse_toc_metadata)
                    .unwrap_or_default()
            } else {
                TocData::default()
            };
            let remote_toc = a.toc.unwrap_or_default();

            let display_title = if shared_dir && a.install_dir.is_some() {
                a.name.clone()
            } else {
                local_toc
                    .title
                    .or(remote_toc.title)
                    .map(|t| strip_wow_colors(&t))
                    .filter(|t| {
                        !t.is_empty() && !t.to_ascii_lowercase().contains("rename this folder")
                    })
                    .unwrap_or_else(|| a.name.clone())
            };

            let description = local_toc
                .notes
                .filter(|d| {
                    !d.to_ascii_lowercase()
                        .contains("this folder must be called")
                })
                .or(remote_toc.notes)
                .or(a.description)
                .map(|d| normalize_description(&d))
                .filter(|d| !d.is_empty());

            let mut required_deps = a.dependencies.unwrap_or_default();
            if required_deps.is_empty() {
                required_deps = split_dep_list(
                    local_toc
                        .dependencies
                        .as_deref()
                        .or(remote_toc.dependencies.as_deref()),
                );
            }

            let bundled_addons = bundled_map
                .get(&a.name.to_ascii_lowercase())
                .cloned()
                .unwrap_or_default();
            let optional_addons = optional_map
                .get(&a.name.to_ascii_lowercase())
                .cloned()
                .unwrap_or_default();

            AddonInfo {
                name: a.name,
                display_title,
                git_url: a.git,
                branch: a.branch,
                install_dir: a.install_dir,
                installed,
                description,
                dependencies: required_deps,
                bundled_addons,
                optional_addons,
            }
        })
        .collect();

    Ok(out)
}

pub async fn clone_addon(
    client_dir: &Path,
    name: &str,
    git_url: &str,
    branch: Option<&str>,
) -> Result<()> {
    let dest = addons_dir(client_dir).join(name);
    let tmp = addons_dir(client_dir).join(format!(".{name}.octolauncher-tmp"));
    let url = git_url.to_string();
    let branch = branch.map(str::to_string);
    tokio::task::spawn_blocking(move || -> Result<()> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp)?;
        }
        let result = (|| -> Result<()> {
            let mut prepare = gix::prepare_clone(url.as_str(), &tmp)
                .context("Failed to prepare git clone with gix")?
                .with_shallow(gix::remote::fetch::Shallow::DepthAtRemote(
                    std::num::NonZeroU32::MIN,
                ));
            if let Some(ref b) = branch {
                prepare = prepare
                    .with_ref_name(Some(b.as_str()))
                    .context("Invalid addon branch name")?;
            }
            let (mut prepare_checkout, _outcome) = prepare
                .fetch_then_checkout(gix::progress::Discard, &gix::interrupt::IS_INTERRUPTED)
                .context("Failed to fetch addon repository")?;
            let (_repo, _outcome) = prepare_checkout
                .main_worktree(gix::progress::Discard, &gix::interrupt::IS_INTERRUPTED)
                .context("Failed to checkout addon worktree")?;
            Ok(())
        })();
        if let Err(err) = result {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(err);
        }
        if dest.exists() {
            std::fs::remove_dir_all(&dest)?;
        }
        std::fs::rename(&tmp, &dest)?;
        Ok(())
    })
    .await??;
    Ok(())
}

pub fn remove_addon(client_dir: &Path, name: &str) -> Result<()> {
    let dest = addons_dir(client_dir).join(name);
    if dest.is_dir() {
        std::fs::remove_dir_all(&dest)?;
    }
    Ok(())
}

fn check_single_addon_update(addon_dir: &Path, branch: Option<&str>) -> bool {
    let repo = match gix::open(addon_dir) {
        Ok(r) => r,
        Err(err) => {
            tracing::warn!(
                "Addon update check failed to open {}: {err}",
                addon_dir.display()
            );
            return false;
        }
    };
    let local_id = match repo.head_id().map(gix::Id::detach) {
        Ok(id) => id,
        Err(err) => {
            tracing::warn!(
                "Addon update check failed to read HEAD in {}: {err}",
                addon_dir.display()
            );
            return false;
        }
    };
    let head_ref = repo
        .head_name()
        .ok()
        .flatten()
        .map(|n| n.as_bstr().to_string());
    let target_ref = branch.map(|b| format!("refs/heads/{b}")).or(head_ref);
    let Some(Ok(remote)) = repo.find_default_remote(gix::remote::Direction::Fetch) else {
        tracing::warn!(
            "Addon update check found no default remote in {}",
            addon_dir.display()
        );
        return false;
    };
    let conn = match remote.connect(gix::remote::Direction::Fetch) {
        Ok(c) => c,
        Err(err) => {
            tracing::warn!(
                "Addon update check failed to connect remote in {}: {err}",
                addon_dir.display()
            );
            return false;
        }
    };
    let (refs, _) = match conn.ref_map(
        gix::progress::Discard,
        gix::remote::ref_map::Options::default(),
    ) {
        Ok(r) => r,
        Err(err) => {
            tracing::warn!(
                "Addon update check ref_map failed in {}: {err}",
                addon_dir.display()
            );
            return false;
        }
    };
    let mut head_oid = None;
    let mut matched_oid = None;
    for r in &refs.remote_refs {
        let (full_ref_name, oid) = match r {
            gix::protocol::handshake::Ref::Direct {
                full_ref_name,
                object,
            } => (full_ref_name.to_string(), object.to_owned()),
            gix::protocol::handshake::Ref::Symbolic {
                full_ref_name,
                object,
                ..
            } => (full_ref_name.to_string(), object.to_owned()),
            gix::protocol::handshake::Ref::Peeled {
                full_ref_name,
                object,
                ..
            } => (full_ref_name.to_string(), object.to_owned()),
            gix::protocol::handshake::Ref::Unborn { .. } => continue,
        };
        if full_ref_name == "HEAD" {
            head_oid = Some(oid);
        }
        if let Some(ref wanted) = target_ref
            && full_ref_name == *wanted
        {
            matched_oid = Some(oid);
            break;
        }
    }
    let remote_oid = matched_oid.or(head_oid);
    remote_oid.is_some_and(|oid| oid != local_id)
}

fn normalize_git_url(url: &str) -> String {
    url.trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_ascii_lowercase()
}

fn repo_origin_matches(addon_dir: &Path, expected_url: &str) -> bool {
    let Ok(repo) = gix::open(addon_dir) else {
        return false;
    };
    let Some(Ok(remote)) = repo.find_default_remote(gix::remote::Direction::Fetch) else {
        return false;
    };
    let Some(url) = remote.url(gix::remote::Direction::Fetch) else {
        return false;
    };
    normalize_git_url(&url.to_bstring().to_string()) == normalize_git_url(expected_url)
}

pub async fn check_addon_updates(client_dir: &Path, addons: &[AddonInfo]) -> Vec<String> {
    let base = addons_dir(client_dir);
    let targets: Vec<(String, PathBuf, Option<String>)> = addons
        .iter()
        .filter(|a| a.installed)
        .map(|a| (a.name.clone(), base.join(a.folder_name()), a.branch.clone()))
        .collect();
    if targets.is_empty() {
        return Vec::new();
    }
    tokio::task::spawn_blocking(move || {
        targets
            .into_iter()
            .filter(|(_, dir, branch)| check_single_addon_update(dir, branch.as_deref()))
            .map(|(name, _, _)| name)
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_description_strips_wow_codes_and_collapses_whitespace() {
        let raw =
            "  |cff33ff99Shows|r   action\n\tbars|nwith |TInterface\\Icons\\INV_Misc:16|t icons  ";
        assert_eq!(normalize_description(raw), "Shows action bars with icons");
    }
}
