use std::path::Path;

use anyhow::{Result, bail};

use crate::config::{Preferences, ServerKind, resolve_path_ci};
use crate::core::{auth, mods, patcher, updater};
use crate::platform;

pub async fn start_game(prefs: &Preferences) -> Result<()> {
    let Some(dir_str) = prefs.client_dir.as_deref() else {
        bail!("Client directory is not set");
    };
    let client_dir = Path::new(dir_str);
    if !client_dir.is_dir() {
        bail!("Client directory does not exist: {}", client_dir.display());
    }

    if prefs.clean_wdb {
        patcher::clean_wdb(client_dir)?;
    }

    let priority_host = if prefs.server == ServerKind::Live {
        auth::resolve_priority_host_for_launch().await
    } else {
        None
    };

    updater::sync_raid_visuals(client_dir, prefs.config.raid_visuals).await?;
    let mods_catalog = crate::core::catalogs::load_mods_catalog();
    let dxvk_enabled = prefs.mods.get("dxvk").is_some_and(|m| m.enabled);
    if dxvk_enabled
        && !resolve_path_ci(client_dir, &["d3d9.dll"]).is_file()
        && let Some(dxvk) = mods_catalog.iter().find(|m| m.id == "dxvk")
    {
        mods::install_mod(client_dir, dxvk).await?;
    }
    let mod_releases = mods::load_cached_mod_releases();
    for m in &mods_catalog {
        if let Some(dll) = m.dll_name.as_deref()
            && prefs.mods.get(&m.id).is_some_and(|s| s.enabled)
        {
            let dll_missing = !mods::resolve_rel_path_ci(client_dir, dll).is_file();
            let addon_missing = m.companion_addon.as_ref().is_some_and(|a| {
                !crate::core::addons::addons_dir(client_dir)
                    .join(&a.name)
                    .is_dir()
            });
            if dll_missing || addon_missing {
                let url = mod_releases.get(&m.id).map(|(_, u)| u.as_str());
                mods::install_mod_with_url(client_dir, m, url).await?;
            }
        }
    }
    patcher::patch_executable(client_dir, prefs)?;
    patcher::apply_config_wtf(client_dir, prefs.server, prefs.locale, prefs)?;
    patcher::apply_realmlist(client_dir, prefs.server, priority_host.as_deref())?;
    if dxvk_enabled {
        patcher::ensure_dxvk_conf(client_dir)?;
    }

    let vf_path = resolve_path_ci(client_dir, &["VanillaFixes.exe"]);
    let vf_enabled = prefs.mods.get("vanillaFixes").is_none_or(|m| m.enabled);

    let exe_name = if prefs.use_vanillaloader {
        let loader_path = resolve_path_ci(client_dir, &["vanillaloader.exe"]);
        if !loader_path.is_file()
            && let Some(loader_def) = mods_catalog.iter().find(|m| m.id == "vanillaLoader")
        {
            mods::install_mod(client_dir, loader_def).await?;
        }
        "vanillaloader.exe".to_string()
    } else if vf_enabled && vf_path.is_file() {
        vf_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("VanillaFixes.exe")
            .to_string()
    } else {
        resolve_path_ci(client_dir, &["WoW.exe"])
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("WoW.exe")
            .to_string()
    };

    platform::launch_game(
        client_dir,
        &exe_name,
        prefs.use_proton,
        prefs.proton_path.as_deref().map(Path::new),
        prefs.proton_wayland,
        prefs.proton_wow64,
        &prefs.launch_args,
    )
    .await
}
