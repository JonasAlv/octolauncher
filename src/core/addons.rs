use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct TocData {
    pub title: Option<String>,
    pub author: Option<String>,
    pub notes: Option<String>,
    pub version: Option<String>,
    pub dependencies: Option<String>,
    pub optional_deps: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteAddon {
    pub name: String,
    pub owner: String,
    pub git: String,
    pub branch: Option<String>,
    pub toc: Option<TocData>,
    pub description: Option<String>,
    pub dependencies: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct AddonInfo {
    pub name: String,
    pub display_title: String,
    pub owner: String,
    pub git_url: String,
    pub branch: Option<String>,
    pub installed: bool,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub required_deps: Vec<String>,
    pub optional_deps: Vec<String>,
    pub missing_deps: Vec<String>,
}

use crate::config::resolve_path_ci;

pub fn addons_dir(client_dir: &Path) -> PathBuf {
    resolve_path_ci(client_dir, &["Interface", "AddOns"])
}

/// Strips WoW UI color codes like `|cff33ff99` and `|r` for clean display.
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
            if i + 1 < bytes.len() && bytes[i + 1] == b'c' && i + 10 <= bytes.len() {
                i += 10;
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
                        "Author" => toc.author = Some(val),
                        "Notes" => toc.notes = Some(val),
                        "Version" => toc.version = Some(val),
                        "Dependencies" | "RequiredDeps" => toc.dependencies = Some(val),
                        "OptionalDeps" => toc.optional_deps = Some(val),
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

    for custom in catalog.custom_addons {
        let remote = RemoteAddon {
            name: custom.name.clone(),
            owner: custom.owner.unwrap_or_else(|| "Custom".to_string()),
            git: custom.git_url,
            branch: custom.branch,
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
    let mut installed_names = HashSet::new();
    if let Some(ref b) = base
        && let Ok(entries) = std::fs::read_dir(b)
    {
        for e in entries.flatten() {
            if e.path().is_dir() {
                installed_names.insert(e.file_name().to_string_lossy().to_ascii_lowercase());
            }
        }
    }

    let out = list
        .into_iter()
        .filter(|a| !matches!(a.name.as_str(), "NampowerSettings" | "UnitXP_SP3_Addon"))
        .map(|a| {
            let local_dir = base.as_ref().map(|b| b.join(&a.name));
            let installed = local_dir.as_ref().is_some_and(|d| d.is_dir());
            let local_toc = if installed {
                local_dir
                    .as_deref()
                    .map(parse_toc_metadata)
                    .unwrap_or_default()
            } else {
                TocData::default()
            };
            let remote_toc = a.toc.unwrap_or_default();

            let display_title = local_toc
                .title
                .or(remote_toc.title)
                .map(|t| strip_wow_colors(&t))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| a.name.clone());

            let version = local_toc.version.or(remote_toc.version);
            let author = local_toc.author.or(remote_toc.author);
            let description = local_toc
                .notes
                .or(remote_toc.notes)
                .or(a.description)
                .map(|d| strip_wow_colors(&d))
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
            let optional_deps = split_dep_list(
                local_toc
                    .optional_deps
                    .as_deref()
                    .or(remote_toc.optional_deps.as_deref()),
            );

            let missing_deps = required_deps
                .iter()
                .filter(|dep| !installed_names.contains(&dep.to_ascii_lowercase()))
                .cloned()
                .collect();

            AddonInfo {
                name: a.name,
                display_title,
                owner: a.owner,
                git_url: a.git,
                branch: a.branch,
                installed,
                version,
                author,
                description,
                required_deps,
                optional_deps,
                missing_deps,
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
    let url = git_url.to_string();
    let branch = branch.map(str::to_string);
    tokio::task::spawn_blocking(move || -> Result<()> {
        if dest.exists() {
            std::fs::remove_dir_all(&dest)?;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut prepare = gix::prepare_clone(url.as_str(), &dest)
            .context("Failed to prepare git clone with gix")?;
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
    let Ok(repo) = gix::open(addon_dir) else {
        return false;
    };
    let Ok(local_id) = repo.head_id().map(gix::Id::detach) else {
        return false;
    };
    let Some(Ok(remote)) = repo.find_default_remote(gix::remote::Direction::Fetch) else {
        return false;
    };
    let Ok(conn) = remote.connect(gix::remote::Direction::Fetch) else {
        return false;
    };
    let target_ref = branch.map(|b| format!("refs/heads/{b}"));
    let Ok((refs, _)) = conn.ref_map(
        gix::progress::Discard,
        gix::remote::ref_map::Options::default(),
    ) else {
        return false;
    };
    let remote_oid = refs.remote_refs.iter().find_map(|r| {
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
            gix::protocol::handshake::Ref::Unborn { .. } => return None,
        };
        if let Some(ref wanted) = target_ref {
            (full_ref_name == *wanted).then_some(oid)
        } else {
            (full_ref_name == "HEAD").then_some(oid)
        }
    });
    remote_oid.is_some_and(|oid| oid != local_id)
}

pub async fn check_addon_updates(client_dir: &Path, addons: &[AddonInfo]) -> Vec<String> {
    let base = addons_dir(client_dir);
    let targets: Vec<(String, PathBuf, Option<String>)> = addons
        .iter()
        .filter(|a| a.installed)
        .map(|a| (a.name.clone(), base.join(&a.name), a.branch.clone()))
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
