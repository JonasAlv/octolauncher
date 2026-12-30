use crate::ui::task::{UiTask as Task, stream_channel};

use crate::core::addons;
use crate::core::catalogs::{self, AddonCatalogEntry};
use crate::core::hd_packs;
use crate::core::mods::{self, ArchiveKind, ModDefinition};
use crate::ui::app::{Message, ModQueueItem, OctoApp};

impl OctoApp {
    fn drain_mod_download_queue(&mut self) -> Task<Message> {
        if self.busy || self.cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
            return Task::none();
        }
        let Some(next) = self.mod_download_queue.pop_front() else {
            return Task::none();
        };
        let msg = match next {
            ModQueueItem::Mod(id) => Message::ToggleMod(id, true),
            ModQueueItem::HdPack(id) => Message::ToggleHdPack(id, true),
            ModQueueItem::HdFile(idx) => Message::ToggleHdFile(idx, true),
        };
        self.handle_addons_mods_message(msg)
            .unwrap_or_else(Task::none)
    }

    pub(in crate::ui) fn handle_addons_mods_message(
        &mut self,
        message: Message,
    ) -> Option<Task<Message>> {
        match message {
            Message::LoadAddons => {
                self.status_line = "Fetching addon catalog...".to_string();
                let dir = self.prefs.client_dir.clone();
                Some(Task::perform(
                    async move {
                        addons::fetch_addon_catalog(dir.as_deref().map(std::path::Path::new))
                            .await
                            .map_err(|e| format!("{e:#}"))
                    },
                    Message::AddonsLoaded,
                ))
            }
            Message::AddonsLoaded(res) => {
                match res {
                    Ok(list) => {
                        self.status_line = format!("Loaded {} addons.", list.len());
                        self.addons = list;
                        if let Some(dir) = self.prefs.client_dir.as_deref()
                            && !self.busy
                        {
                            let custom = catalogs::load_addons_catalog().custom_addons;
                            for entry in custom {
                                let Some(want) = entry.installed else {
                                    continue;
                                };
                                let is_installed = self
                                    .addons
                                    .iter()
                                    .find(|a| a.name.eq_ignore_ascii_case(&entry.name))
                                    .is_some_and(|a| a.installed);
                                if want && !is_installed {
                                    return Some(Task::done(Message::InstallAddon(
                                        entry.name,
                                        entry.git_url,
                                        entry.branch,
                                    )));
                                }
                                if !want && is_installed {
                                    let _ = addons::remove_addon(
                                        std::path::Path::new(dir),
                                        &entry.name,
                                    );
                                    if let Some(a) = self
                                        .addons
                                        .iter_mut()
                                        .find(|a| a.name.eq_ignore_ascii_case(&entry.name))
                                    {
                                        a.installed = false;
                                    }
                                }
                            }
                        }
                        return Some(Task::done(Message::CheckAddonUpdates));
                    }
                    Err(err) => self.status_line = format!("Failed to load addons: {err}"),
                }
                Some(Task::none())
            }
            Message::CheckAddonUpdates => {
                let Some(dir) = self.prefs.client_dir.clone() else {
                    return Some(Task::none());
                };
                let addons = self.addons.clone();
                Some(Task::perform(
                    async move {
                        addons::check_addon_updates(std::path::Path::new(&dir), &addons).await
                    },
                    Message::AddonUpdatesChecked,
                ))
            }
            Message::AddonUpdatesChecked(outdated) => {
                self.addon_updates = outdated.into_iter().collect();
                if !self.addon_updates.is_empty() {
                    self.status_line =
                        format!("{} addon update(s) available.", self.addon_updates.len());
                }
                Some(Task::none())
            }
            Message::SubmitCustomAddon => {
                let url = self.custom_addon_url.trim().to_string();
                let raw_name = self.custom_addon_name.trim().to_string();
                let name = if raw_name.is_empty() {
                    url.trim_end_matches('/')
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .trim_end_matches(".git")
                        .to_string()
                } else {
                    raw_name
                };
                if name.is_empty() || url.is_empty() {
                    self.status_line = "Enter a valid git URL.".to_string();
                    return Some(Task::none());
                }
                let branch = {
                    let b = self.custom_addon_branch.trim();
                    (!b.is_empty()).then(|| b.to_string())
                };
                let description = {
                    let d = self.custom_addon_desc.trim();
                    (!d.is_empty()).then(|| d.to_string())
                };
                let entry = AddonCatalogEntry {
                    name: name.clone(),
                    git_url: url.clone(),
                    branch: branch.clone(),
                    install_dir: None,
                    owner: Some("Custom".to_string()),
                    description,
                    recommended: false,
                    enables_mods: Vec::new(),
                    bundled_addons: Vec::new(),
                    optional_addons: Vec::new(),
                    replaces_addons: Vec::new(),
                    hidden: false,
                    installed: Some(true),
                };
                if let Err(err) = catalogs::append_custom_addon(entry) {
                    self.status_line = format!("Failed saving custom_addons.toml: {err}");
                    return Some(Task::none());
                }
                self.show_custom_addon = false;
                self.custom_addon_name.clear();
                self.custom_addon_url.clear();
                self.custom_addon_branch.clear();
                self.custom_addon_desc.clear();
                Some(Task::done(Message::InstallAddon(name, url, branch)))
            }
            Message::InstallAddon(name, url, branch) => {
                let Some(dir) = self.prefs.client_dir.clone() else {
                    self.status_line = "Set a client directory first.".to_string();
                    return Some(Task::none());
                };
                let _ = catalogs::set_custom_addon_installed(&name, true);
                let catalog_entry = catalogs::load_addons_catalog()
                    .custom_addons
                    .into_iter()
                    .find(|e| e.name.eq_ignore_ascii_case(&name));
                let mut extra_addons: Vec<(String, String, String, Option<String>)> = Vec::new();
                let install_folder = catalog_entry
                    .as_ref()
                    .and_then(|e| e.install_dir.clone())
                    .unwrap_or_else(|| name.clone());
                if let Some(entry) = catalog_entry {
                    for replaced in &entry.replaces_addons {
                        let _ = addons::remove_addon(std::path::Path::new(&dir), replaced);
                    }
                    for mod_id in &entry.enables_mods {
                        if self.mods_catalog.iter().any(|m| m.id == *mod_id) {
                            let item = ModQueueItem::Mod(mod_id.clone());
                            if !self.mod_download_queue.contains(&item) {
                                self.mod_download_queue.push_back(item);
                            }
                        }
                    }
                    for dep_name in &entry.bundled_addons {
                        if let Some(dep) = self
                            .addons
                            .iter()
                            .find(|a| a.name.eq_ignore_ascii_case(dep_name))
                        {
                            self.addon_updates.remove(&dep.name);
                            extra_addons.push((
                                dep.name.clone(),
                                dep.folder_name().to_string(),
                                dep.git_url.clone(),
                                dep.branch.clone(),
                            ));
                        }
                    }
                }
                self.busy = true;
                self.cancel_flag
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                let cancel = std::sync::Arc::clone(&self.cancel_flag);
                self.addon_updates.remove(&name);
                self.status_line = if extra_addons.is_empty() {
                    format!("Cloning {name} via gix...")
                } else {
                    format!(
                        "Cloning {name} bundle ({} addons) via gix...",
                        1 + extra_addons.len()
                    )
                };
                Some(Task::perform(
                    async move {
                        let client_path = std::path::Path::new(&dir);
                        addons::clone_addon(client_path, &install_folder, &url, branch.as_deref())
                            .await
                            .map_err(|e| format!("{e:#}"))?;
                        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                            let _ = addons::remove_addon(client_path, &install_folder);
                            return Ok(format!("Cancelled {name} install."));
                        }
                        let mut cloned_deps: Vec<&str> = Vec::new();
                        for (dep_name, dep_folder, dep_url, dep_branch) in &extra_addons {
                            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                                let _ = addons::remove_addon(client_path, &install_folder);
                                for folder in &cloned_deps {
                                    let _ = addons::remove_addon(client_path, folder);
                                }
                                return Ok(format!("Cancelled {name} install."));
                            }
                            addons::clone_addon(
                                client_path,
                                dep_folder,
                                dep_url,
                                dep_branch.as_deref(),
                            )
                            .await
                            .map_err(|e| format!("{dep_name}: {e:#}"))?;
                            cloned_deps.push(dep_folder.as_str());
                            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                                let _ = addons::remove_addon(client_path, &install_folder);
                                for folder in &cloned_deps {
                                    let _ = addons::remove_addon(client_path, folder);
                                }
                                return Ok(format!("Cancelled {name} install."));
                            }
                        }
                        if extra_addons.is_empty() {
                            Ok(format!("Installed addon {name}"))
                        } else {
                            Ok(format!(
                                "Installed {name} bundle ({} addons)",
                                1 + extra_addons.len()
                            ))
                        }
                    },
                    Message::AddonActionDone,
                ))
            }
            Message::RemoveAddon(name) => {
                if self.busy {
                    self.cancel_flag
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
                let Some(dir) = self.prefs.client_dir.as_deref() else {
                    return Some(Task::none());
                };
                let client_path = std::path::Path::new(dir);
                let cat_entry = catalogs::load_addons_catalog()
                    .custom_addons
                    .into_iter()
                    .find(|e| e.name.eq_ignore_ascii_case(&name));
                let install_folder = cat_entry
                    .as_ref()
                    .and_then(|e| e.install_dir.clone())
                    .unwrap_or_else(|| name.clone());
                let bundled: Vec<String> = cat_entry
                    .map(|e| {
                        e.bundled_addons
                            .into_iter()
                            .chain(e.optional_addons)
                            .collect()
                    })
                    .unwrap_or_default();
                match addons::remove_addon(client_path, &install_folder) {
                    Ok(()) => {
                        for dep_name in &bundled {
                            let _ = addons::remove_addon(client_path, dep_name);
                            let _ = catalogs::set_custom_addon_installed(dep_name, false);
                        }
                        let _ = catalogs::set_custom_addon_installed(&name, false);
                        self.status_line = format!("Removed addon {name}.");
                        return Some(Task::done(Message::LoadAddons));
                    }
                    Err(err) => self.status_line = format!("Failed to remove {name}: {err}"),
                }
                Some(Task::none())
            }
            Message::AddonActionDone(res) => {
                self.busy = false;
                let drain_task = self.drain_mod_download_queue();
                match res {
                    Ok(msg) => {
                        self.status_line = msg;
                        return Some(Task::batch([Task::done(Message::LoadAddons), drain_task]));
                    }
                    Err(err) => self.status_line = format!("Addon failed: {err}"),
                }
                Some(drain_task)
            }
            Message::ToggleMod(id, enable) => {
                let Some(dir) = self.prefs.client_dir.clone() else {
                    self.status_line = "Set a client directory first.".to_string();
                    return Some(Task::none());
                };
                let Some(def) = self.mods_catalog.iter().find(|m| m.id == id).cloned() else {
                    return Some(Task::none());
                };
                let state = self.prefs.mods.entry(id.clone()).or_default();
                state.enabled = enable;
                let _ = catalogs::set_custom_mod_installed(&id, enable);
                if id == "vanillaLoader" {
                    self.prefs.use_vanillaloader = enable;
                    if enable {
                        self.prefs
                            .mods
                            .entry("vanillaFixes".to_string())
                            .or_default()
                            .enabled = false;
                    }
                } else if id == "vanillaFixes" && enable {
                    self.prefs.use_vanillaloader = false;
                    self.prefs
                        .mods
                        .entry("vanillaLoader".to_string())
                        .or_default()
                        .enabled = false;
                }
                self.persist();

                if enable {
                    if self.busy {
                        let item = ModQueueItem::Mod(id);
                        if !self.mod_download_queue.contains(&item) {
                            self.mod_download_queue.push_back(item);
                        }
                        self.status_line = format!(
                            "Queued {} ({} in queue)...",
                            def.name,
                            self.mod_download_queue.len()
                        );
                        return Some(Task::none());
                    }
                    let needs_vf = !self.prefs.use_vanillaloader
                        && def.dll_name.is_some()
                        && !std::path::Path::new(&dir)
                            .join("VanillaFixes.exe")
                            .is_file();
                    if needs_vf {
                        self.prefs
                            .mods
                            .entry("vanillaFixes".to_string())
                            .or_default()
                            .enabled = true;
                        self.persist();
                    }
                    self.busy = true;
                    self.status_line = format!("Installing {}...", def.name);
                    let mod_url = self.mod_releases.get(&id).map(|(_, u)| u.clone());
                    let mod_ver = self
                        .mod_releases
                        .get(&id)
                        .map(|(v, _)| v.clone())
                        .unwrap_or_else(|| def.version.clone());
                    if !mod_ver.is_empty() {
                        self.prefs
                            .mods
                            .entry(id.clone())
                            .or_default()
                            .installed_version = Some(mod_ver);
                        self.persist();
                    }
                    let vf_url = self
                        .mod_releases
                        .get("vanillaFixes")
                        .map(|(_, u)| u.clone());
                    let vf_def = self
                        .mods_catalog
                        .iter()
                        .find(|m| m.id == "vanillaFixes")
                        .cloned();
                    return Some(Task::perform(
                        async move {
                            let client_path = std::path::Path::new(&dir);
                            if needs_vf && let Some(vf) = vf_def.as_ref() {
                                mods::install_mod_with_url(client_path, vf, vf_url.as_deref())
                                    .await
                                    .map_err(|e| format!("{e:#}"))?;
                            }
                            mods::install_mod_with_url(client_path, &def, mod_url.as_deref())
                                .await
                                .map(|_| format!("Installed {}", def.name))
                                .map_err(|e| format!("{e:#}"))
                        },
                        Message::ModActionDone,
                    ));
                }
                match mods::remove_mod(std::path::Path::new(&dir), &def) {
                    Ok(()) => self.status_line = format!("Disabled {}.", def.name),
                    Err(err) => self.status_line = format!("Failed to remove {}: {err}", def.name),
                }
                self.refresh_mod_disk_state();
                Some(Task::none())
            }
            Message::ReloadCatalogs => {
                self.status_line = "Syncing remote catalogs...".to_string();
                Some(Task::perform(catalogs::sync_remote_catalogs(), |_| {
                    Message::RemoteCatalogsSynced(true)
                }))
            }
            Message::RemoteCatalogsSynced(updated) => {
                if updated {
                    let addons_cat = catalogs::load_addons_catalog();
                    self.recommended_addons = addons_cat.recommended;
                    self.mods_catalog = catalogs::load_mods_catalog();
                    self.hd_packs_catalog = catalogs::load_hd_packs_catalog();
                    self.hd_files_catalog =
                        hd_packs::derive_individual_files(&self.hd_packs_catalog);
                    self.refresh_mod_disk_state();
                    self.status_line = format!(
                        "Catalogs synced ({} mods, {} HD packs).",
                        self.mods_catalog.len(),
                        self.hd_packs_catalog.len()
                    );
                    return Some(Task::perform(
                        async {
                            let (mods_map, hd_rel) = tokio::join!(
                                mods::fetch_latest_mod_releases(true),
                                hd_packs::fetch_latest_hd_manifest(true)
                            );
                            (mods_map, hd_rel)
                        },
                        |(m, h)| Message::ModMetadataLoaded(m, h),
                    ));
                }
                Some(Task::none())
            }
            Message::SubmitCustomMod => {
                let name = self.custom_mod_name.trim().to_string();
                let dll = self.custom_mod_dll.trim().to_string();
                let url = self.custom_mod_url.trim().to_string();
                if name.is_empty() || dll.is_empty() || url.is_empty() {
                    self.status_line =
                        "Enter mod name, DLL filename, and download URL.".to_string();
                    return Some(Task::none());
                }
                let id: String = name
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if id.is_empty() {
                    self.status_line = "Mod name must contain ASCII letters or digits.".to_string();
                    return Some(Task::none());
                }
                let entry = ModDefinition {
                    id: id.clone(),
                    name: name.clone(),
                    version: "custom".to_string(),
                    description: format!("Custom mod ({dll})"),
                    recommended: false,
                    default_enabled: false,
                    repo_url: String::new(),
                    dll_name: Some(dll.clone()),
                    download_url: url,
                    archive_kind: ArchiveKind::DirectDll,
                    extract_files: vec![(String::new(), dll)],
                    extract_dirs: Vec::new(),
                    preserve_files: Vec::new(),
                    asset_template: None,
                    load_first: false,
                    sha256: None,
                    companion_addon: None,
                    hidden: false,
                    installed: Some(false),
                    is_custom: true,
                };
                if let Err(err) = catalogs::append_custom_mod(entry) {
                    self.status_line = err.to_string();
                    return Some(Task::none());
                }
                self.mods_catalog = catalogs::load_mods_catalog();
                self.show_custom_mod = false;
                self.custom_mod_name.clear();
                self.custom_mod_dll.clear();
                self.custom_mod_url.clear();
                self.status_line = format!("Added {name} to custom mods.");
                Some(Task::none())
            }
            Message::MoveDllOrder(idx, delta) => {
                if let Some(dir) = self.prefs.client_dir.as_deref() {
                    match mods::move_dll_order(std::path::Path::new(dir), idx, delta) {
                        Ok(updated) => {
                            self.dll_order_inputs =
                                (1..=updated.len()).map(|n| n.to_string()).collect();
                            self.dll_order = updated;
                            self.status_line = "Updated dlls.txt load order.".to_string();
                        }
                        Err(err) => {
                            self.status_line = format!("Failed to update dlls.txt: {err}");
                        }
                    }
                }
                Some(Task::none())
            }
            Message::SetDllOrderPosition(from_idx, to_pos) => {
                if let Some(dir) = self.prefs.client_dir.as_deref() {
                    match mods::set_dll_order_position(std::path::Path::new(dir), from_idx, to_pos)
                    {
                        Ok(updated) => {
                            self.dll_order_inputs =
                                (1..=updated.len()).map(|n| n.to_string()).collect();
                            self.dll_order = updated;
                            self.status_line = "Updated dlls.txt load order.".to_string();
                        }
                        Err(err) => {
                            self.status_line = format!("Failed to update dlls.txt: {err}");
                        }
                    }
                }
                Some(Task::none())
            }
            Message::ApplyDllOrderText(raw) => {
                if let Some(dir) = self.prefs.client_dir.as_deref() {
                    match mods::apply_dll_order_list(std::path::Path::new(dir), &raw) {
                        Ok((updated, matched)) if matched > 0 => {
                            self.dll_order_inputs =
                                (1..=updated.len()).map(|n| n.to_string()).collect();
                            self.dll_order = updated;
                            let msg = format!("Applied pasted load order ({matched} matched).");
                            self.dll_order_note = Some(msg.clone());
                            self.status_line = msg;
                        }
                        Ok(_) => {
                            let msg = "No matching enabled DLLs found in clipboard.".to_string();
                            self.dll_order_note = Some(msg.clone());
                            self.status_line = msg;
                        }
                        Err(err) => {
                            let msg = format!("Failed to update dlls.txt: {err}");
                            self.dll_order_note = Some(msg.clone());
                            self.status_line = msg;
                        }
                    }
                }
                Some(Task::none())
            }
            Message::PickCustomDll => {
                if self.prefs.client_dir.is_none() {
                    self.status_line = "Set a client directory first.".to_string();
                    return Some(Task::none());
                }
                Some(Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("DLL Mod", &["dll"])
                            .set_title("Select Custom DLL Mod")
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::CustomDllSelected,
                ))
            }
            Message::CustomDllSelected(Some(src)) => {
                if let Some(dir) = self.prefs.client_dir.as_deref()
                    && let Some(name) = src.file_name().and_then(|n| n.to_str())
                {
                    let dest = std::path::Path::new(dir).join(name);
                    if src != dest {
                        let _ = std::fs::copy(&src, &dest);
                    }
                    match mods::set_dll_enabled(std::path::Path::new(dir), name, true) {
                        Ok(()) => self.status_line = format!("Added custom DLL {name}."),
                        Err(err) => self.status_line = format!("Failed to add DLL {name}: {err}"),
                    }
                    self.refresh_mod_disk_state();
                }
                Some(Task::none())
            }
            Message::CustomDllSelected(None) => Some(Task::none()),
            Message::ModActionDone(res) => {
                self.busy = false;
                self.refresh_mod_disk_state();
                match res {
                    Ok(msg) => self.status_line = msg,
                    Err(err) => self.status_line = format!("Mod failed: {err}"),
                }
                Some(self.drain_mod_download_queue())
            }
            Message::LoadModMetadata => Some(Task::perform(
                async {
                    let (mods_map, hd_rel) = tokio::join!(
                        mods::fetch_latest_mod_releases(false),
                        hd_packs::fetch_latest_hd_manifest(false)
                    );
                    (mods_map, hd_rel)
                },
                |(m, h)| Message::ModMetadataLoaded(m, h),
            )),
            Message::ModMetadataLoaded(mods_map, hd_rel) => {
                if !mods_map.is_empty() {
                    self.mod_releases = mods_map;
                }
                if hd_rel.is_some() {
                    self.hd_release = hd_rel;
                }
                Some(Task::none())
            }
            Message::ToggleHdPack(id, enable) => {
                let Some(dir) = self.prefs.client_dir.clone() else {
                    self.status_line = "Set a client directory first.".to_string();
                    return Some(Task::none());
                };
                let Some(pack) = self.hd_packs_catalog.iter().find(|p| p.id == id).cloned() else {
                    return Some(Task::none());
                };
                let _ = catalogs::set_custom_hd_pack_installed(&id, enable);
                if !enable {
                    let item = ModQueueItem::HdPack(id.clone());
                    let was_queued = self.mod_download_queue.iter().any(|q| q == &item);
                    self.mod_download_queue.retain(|q| q != &item);
                    if self.busy && self.active_mod_task.as_ref() == Some(&item) {
                        self.cancel_flag
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        self.status_line = format!("Cancelling {}...", pack.name);
                        return Some(Task::none());
                    }
                    if was_queued {
                        self.status_line = format!("Removed {} from queue.", pack.name);
                        return Some(Task::none());
                    }
                    match hd_packs::disable_pack(std::path::Path::new(&dir), &pack) {
                        Ok(()) => {
                            self.status_line =
                                format!("Disabled {} (files kept on disk)", pack.name);
                        }
                        Err(err) => {
                            self.status_line = format!("Failed to disable {}: {err}", pack.name);
                        }
                    }
                    self.refresh_mod_disk_state();
                    return Some(Task::none());
                }
                if self.busy {
                    let item = ModQueueItem::HdPack(id);
                    if !self.mod_download_queue.contains(&item) {
                        self.mod_download_queue.push_back(item);
                    }
                    self.status_line = format!(
                        "Queued {} ({} in queue)...",
                        pack.name,
                        self.mod_download_queue.len()
                    );
                    return Some(Task::none());
                }
                self.busy = true;
                self.active_mod_task = Some(ModQueueItem::HdPack(id));
                self.progress = Some(0.0);
                self.cancel_flag
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                let cancel = self.cancel_flag.clone();
                self.status_line = format!("Installing {}...", pack.name);
                Some(stream_channel(
                    32,
                    move |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        use futures::SinkExt;
                        let pack_name = pack.name.clone();
                        let res = hd_packs::install_pack(
                            std::path::Path::new(&dir),
                            &pack,
                            cancel,
                            |prog| {
                                let _ = output.try_send(Message::HdPackProgress(prog));
                            },
                        )
                        .await
                        .map(|_| format!("Installed {pack_name}"))
                        .map_err(|e| format!("{e:#}"));
                        let _ = output.send(Message::HdPackDone(res)).await;
                    },
                ))
            }
            Message::DeleteHdPack(id) => {
                let Some(dir) = self.prefs.client_dir.clone() else {
                    self.status_line = "Set a client directory first.".to_string();
                    return Some(Task::none());
                };
                let Some(pack) = self.hd_packs_catalog.iter().find(|p| p.id == id) else {
                    return Some(Task::none());
                };
                let item = ModQueueItem::HdPack(id.clone());
                self.mod_download_queue.retain(|q| q != &item);
                if self.busy && self.active_mod_task.as_ref() == Some(&item) {
                    self.cancel_flag
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    self.status_line = format!("Cancelling {} before deleting...", pack.name);
                    return Some(Task::none());
                }
                match hd_packs::delete_pack(std::path::Path::new(&dir), pack) {
                    Ok(()) => self.status_line = format!("Deleted {} from disk.", pack.name),
                    Err(err) => {
                        self.status_line = format!("Failed to delete {}: {err}", pack.name);
                    }
                }
                self.refresh_mod_disk_state();
                Some(Task::none())
            }
            Message::ToggleHdFile(idx, enable) => {
                let Some(dir) = self.prefs.client_dir.clone() else {
                    self.status_line = "Set a client directory first.".to_string();
                    return Some(Task::none());
                };
                let Some(file_def) = self.hd_files_catalog.get(idx).cloned() else {
                    return Some(Task::none());
                };
                if !enable {
                    let item = ModQueueItem::HdFile(idx);
                    let was_queued = self.mod_download_queue.iter().any(|q| q == &item);
                    self.mod_download_queue.retain(|q| q != &item);
                    if self.busy && self.active_mod_task.as_ref() == Some(&item) {
                        self.cancel_flag
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        self.status_line = format!("Cancelling {}...", file_def.install_as);
                        return Some(Task::none());
                    }
                    if was_queued {
                        self.status_line = format!("Removed {} from queue.", file_def.install_as);
                        return Some(Task::none());
                    }
                    match hd_packs::disable_single_file(
                        std::path::Path::new(&dir),
                        &file_def.install_as,
                    ) {
                        Ok(()) => {
                            self.status_line = format!("Disabled {}.", file_def.install_as);
                        }
                        Err(err) => {
                            self.status_line =
                                format!("Failed to disable {}: {err}", file_def.install_as);
                        }
                    }
                    self.refresh_mod_disk_state();
                    return Some(Task::none());
                }
                if self.busy {
                    let item = ModQueueItem::HdFile(idx);
                    if !self.mod_download_queue.contains(&item) {
                        self.mod_download_queue.push_back(item);
                    }
                    self.status_line = format!(
                        "Queued {} ({} in queue)...",
                        file_def.install_as,
                        self.mod_download_queue.len()
                    );
                    return Some(Task::none());
                }
                self.busy = true;
                self.active_mod_task = Some(ModQueueItem::HdFile(idx));
                self.progress = Some(0.0);
                self.cancel_flag
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                let cancel = self.cancel_flag.clone();
                self.status_line = format!("Enabling {}...", file_def.install_as);
                Some(stream_channel(
                    32,
                    move |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        use futures::SinkExt;
                        let file_name = file_def.install_as.clone();
                        let res = hd_packs::enable_single_file(
                            std::path::Path::new(&dir),
                            &file_def,
                            cancel,
                            |prog| {
                                let _ = output.try_send(Message::HdPackProgress(prog));
                            },
                        )
                        .await
                        .map(|_| format!("Enabled {file_name}"))
                        .map_err(|e| format!("{e:#}"));
                        let _ = output.send(Message::HdPackDone(res)).await;
                    },
                ))
            }
            Message::DeleteHdFile(idx) => {
                let Some(dir) = self.prefs.client_dir.clone() else {
                    self.status_line = "Set a client directory first.".to_string();
                    return Some(Task::none());
                };
                let Some(file_def) = self.hd_files_catalog.get(idx) else {
                    return Some(Task::none());
                };
                let item = ModQueueItem::HdFile(idx);
                self.mod_download_queue.retain(|q| q != &item);
                if self.busy && self.active_mod_task.as_ref() == Some(&item) {
                    self.cancel_flag
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    self.status_line =
                        format!("Cancelling {} before deleting...", file_def.install_as);
                    return Some(Task::none());
                }
                match hd_packs::delete_single_file(std::path::Path::new(&dir), &file_def.install_as)
                {
                    Ok(()) => self.status_line = format!("Deleted {}.", file_def.install_as),
                    Err(err) => {
                        self.status_line =
                            format!("Failed to delete {}: {err}", file_def.install_as);
                    }
                }
                self.refresh_mod_disk_state();
                Some(Task::none())
            }
            Message::HdPackProgress(p) => {
                self.progress = Some(p.fraction);
                self.status_line = format!(
                    "Installing {} ({}/{}): {} ({:.0}%)",
                    p.pack_name,
                    p.file_idx,
                    p.file_total,
                    p.file_name,
                    p.fraction * 100.0
                );
                Some(Task::none())
            }
            Message::HdPackDone(res) => {
                self.busy = false;
                self.active_mod_task = None;
                self.progress = None;
                self.refresh_mod_disk_state();
                if res.is_ok()
                    && self
                        .custom_dlls
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case("VanillaHelpers.dll"))
                    && !self
                        .prefs
                        .mods
                        .get("vanillaHelpers")
                        .is_some_and(|m| m.enabled)
                {
                    self.prefs
                        .mods
                        .entry("vanillaHelpers".to_string())
                        .or_default()
                        .enabled = true;
                    self.persist();
                }
                match res {
                    Ok(msg) => self.status_line = msg,
                    Err(err) => self.status_line = format!("HD pack failed: {err}"),
                }
                Some(self.drain_mod_download_queue())
            }
            _ => None,
        }
    }
}
