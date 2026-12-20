use crate::ui::task::{UiTask as Task, stream_channel};
use futures::SinkExt;

use crate::config::{is_valid_client_dir, log_file_path};
use crate::core::{torrent, updater};
use crate::platform;
use crate::ui::app::{Message, OctoApp};

impl OctoApp {
    fn sync_artwork_page_thumbs(&mut self) -> Task<Message> {
        let filtered = crate::ui::tabs::artworks::filtered_artworks(self);
        let total_pages = filtered
            .len()
            .div_ceil(crate::ui::tabs::artworks::ARTWORKS_PER_PAGE)
            .max(1);
        let page = self.artwork_page.min(total_pages - 1);
        let start = page * crate::ui::tabs::artworks::ARTWORKS_PER_PAGE;

        let visible: Vec<(String, String)> = filtered
            .into_iter()
            .skip(start)
            .take(crate::ui::tabs::artworks::ARTWORKS_PER_PAGE)
            .map(|item| (item.id.clone(), item.thumb_url.clone()))
            .collect();
        self.artwork_page = page;

        self.artwork_thumbs
            .retain(|id, _| visible.iter().any(|(vid, _)| vid == id));

        let missing_ids: Vec<String> = visible
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| !self.artwork_thumbs.contains_key(id))
            .collect();

        if missing_ids.is_empty() {
            Task::none()
        } else {
            Task::perform(
                crate::core::artwork::load_cached_thumbs_batch(missing_ids),
                Message::ArtworkThumbsBatchLoaded,
            )
        }
    }

    fn start_artwork_download(
        &mut self,
        item: crate::core::artwork::ArtworkItem,
        apply_background: bool,
    ) -> Task<Message> {
        self.downloading_artwork = Some((item.id.clone(), 0, apply_background));
        self.progress = Some(0.0);
        self.status_line = format!("Downloading {} (0%)...", item.title);
        stream_channel(
            16,
            move |mut output: futures::channel::mpsc::Sender<Message>| async move {
                let prog_id = item.id.clone();
                let thumb_id = item.id.clone();
                let thumb_url = item.thumb_url.clone();
                let res = crate::core::artwork::ensure_artwork_with_progress(
                    item.id,
                    item.full_url,
                    item.thumb_url,
                    |pct| {
                        let _ =
                            output.try_send(Message::ArtworkDownloadProgress(prog_id.clone(), pct));
                    },
                )
                .await;
                if res.is_ok() {
                    let _ =
                        crate::core::artwork::ensure_artwork_file(thumb_id, thumb_url, true).await;
                }
                let _ = output.send(Message::ArtworkLoaded(res)).await;
            },
        )
    }

    fn sync_tray_and_window_icon(&self, update_window_icon: bool) -> Task<Message> {
        if let Some(ref tray) = self.tray {
            tray.update_icon(
                self.palette,
                self.prefs.tray_icon_style,
                self.prefs.logo_style,
            );
        }
        let mut tasks = Vec::new();
        if update_window_icon {
            tasks.push(Task::done(Message::SyncWindowIcon));
        }
        Task::batch(tasks)
    }

    pub(in crate::ui) fn handle_settings_message(
        &mut self,
        message: Message,
    ) -> Option<Task<Message>> {
        match message {
            Message::PickClientDir => {
                self.pending_install_after_pick = false;
                let is_forever =
                    self.prefs.client_branch == crate::config::ClientBranch::Forever116;
                let title = if is_forever {
                    "Select WoW Forever 1.16 Directory"
                } else {
                    "Select WoW 1.12.1 Client Directory"
                };
                Some(Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::ClientDirSelected,
                ))
            }
            Message::PickClientDirForInstall => {
                self.pending_install_after_pick = true;
                let is_forever =
                    self.prefs.client_branch == crate::config::ClientBranch::Forever116;
                let title = if is_forever {
                    "Choose Install Folder for OctoWoW Forever"
                } else {
                    "Choose Install Folder for OctoWoW"
                };
                Some(Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::ClientDirSelected,
                ))
            }
            Message::ClientDirSelected(Some(path)) => {
                let s = path.to_string_lossy().to_string();
                let is_forever =
                    self.prefs.client_branch == crate::config::ClientBranch::Forever116;
                let has_existing = if is_forever {
                    crate::core::forever::is_valid_forever_dir(&path)
                } else {
                    is_valid_client_dir(&path)
                };
                if is_forever {
                    self.prefs.forever_dir = Some(s.clone());
                } else {
                    self.prefs.client_dir = Some(s.clone());
                    self.refresh_mod_disk_state();
                }
                self.persist();

                if self.pending_install_after_pick {
                    self.pending_install_after_pick = false;
                    self.status_line = if has_existing {
                        format!("Existing client found at {s} — verifying...")
                    } else {
                        format!("Empty folder selected ({s}) — downloading client...")
                    };
                    return Some(Task::done(Message::StartVerify));
                }
                self.status_line = if has_existing {
                    format!("Client set: {s}")
                } else {
                    format!("Folder set: {s} (click Verify to download client)")
                };
                Some(Task::none())
            }
            Message::ClientDirSelected(None) => {
                self.pending_install_after_pick = false;
                Some(Task::none())
            }
            Message::OpenClientFolder => {
                let dir = if self.prefs.client_branch == crate::config::ClientBranch::Forever116 {
                    self.prefs.forever_dir.as_deref()
                } else {
                    self.prefs.client_dir.as_deref()
                };
                if let Some(dir) = dir {
                    let _ = open::that_detached(dir);
                }
                Some(Task::none())
            }
            Message::OpenLogFile => {
                match log_file_path() {
                    Ok(path) => {
                        let _ = open::that_detached(path);
                    }
                    Err(err) => self.status_line = format!("Log path error: {err}"),
                }
                Some(Task::none())
            }
            Message::ToggleDesktopEntry => {
                let removing = self.desktop_entry_installed;
                let palette = self.palette;
                let shortcut_style = self.prefs.shortcut_icon_style;
                let logo_style = self.prefs.logo_style;
                Some(Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            if removing {
                                platform::remove_desktop_entry().map(|()| false)
                            } else {
                                let rgba = crate::ui::logo::render_shortcut_rgba(
                                    palette,
                                    shortcut_style,
                                    logo_style,
                                    256,
                                );
                                platform::install_desktop_entry(&rgba, 256).map(|()| true)
                            }
                        })
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e| e.to_string())
                    },
                    Message::DesktopEntryDone,
                ))
            }
            Message::DesktopEntryDone(res) => {
                match res {
                    Ok(installed) => {
                        self.desktop_entry_installed = installed;
                        self.status_line = if installed {
                            "Desktop shortcut installed.".to_string()
                        } else {
                            "Desktop shortcut removed.".to_string()
                        };
                    }
                    Err(err) => {
                        self.status_line = format!("Shortcut error: {err}");
                    }
                }
                Some(Task::none())
            }
            Message::CheckLauncherUpdate => {
                if self.busy {
                    return Some(Task::none());
                }
                self.busy = true;
                self.progress = Some(0.0);
                self.status_line = "Checking for launcher updates...".to_string();
                Some(stream_channel(
                    16,
                    move |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        let res = crate::core::self_update::check_and_apply_update(|frac| {
                            let _ = output.try_send(Message::LauncherUpdateProgress(frac));
                        })
                        .await
                        .map_err(|e| e.to_string());
                        let _ = output.send(Message::LauncherUpdateDone(res)).await;
                    },
                ))
            }
            Message::LauncherUpdateProgress(frac) => {
                self.progress = Some(frac);
                self.status_line = format!("Downloading launcher update ({:.0}%)...", frac * 100.0);
                Some(Task::none())
            }
            Message::LauncherUpdateDone(res) => {
                self.busy = false;
                self.progress = None;
                match res {
                    Ok(crate::core::self_update::UpdateOutcome::UpToDate(tag)) => {
                        self.status_line = format!("Launcher is up to date ({tag}).");
                        Some(Task::none())
                    }
                    Ok(crate::core::self_update::UpdateOutcome::UpdatedAndRestarted) => {
                        Some(Task::done(Message::CloseWindow))
                    }
                    Err(err) => {
                        self.status_line = format!("Launcher update failed: {err}");
                        Some(Task::none())
                    }
                }
            }
            Message::SelectServer(s) => {
                self.prefs.server = s;
                self.persist();
                Some(Task::none())
            }
            Message::SelectLocale(loc) => {
                self.prefs.locale = loc;
                self.persist();
                Some(Task::none())
            }
            Message::SelectProton(name) => {
                if name == "System Wine" {
                    self.prefs.use_proton = false;
                    self.prefs.proton_path = None;
                } else if name == "wine-cachyOS" {
                    self.prefs.use_proton = false;
                    self.prefs.proton_path = Some(platform::WINE_CACHYOS_BIN.to_string());
                } else if name == "Auto (UMU GE-Proton)" {
                    self.prefs.use_proton = true;
                    self.prefs.proton_path = None;
                } else if let Some(found) = self.proton_versions.iter().find(|p| p.name == name) {
                    self.prefs.use_proton = true;
                    self.prefs.proton_path = Some(found.path.to_string_lossy().to_string());
                }
                self.persist();
                Some(Task::none())
            }
            Message::ToggleCleanWdb(v) => {
                self.prefs.clean_wdb = v;
                self.persist();
                Some(Task::none())
            }
            Message::ToggleMinimizeToTray(v) => {
                self.prefs.minimize_to_tray_on_play = v;
                if v {
                    self.prefs.exit_on_launch = false;
                }
                self.persist();
                Some(Task::none())
            }
            Message::ToggleShareDownloads(v) => {
                self.prefs.share_downloads = v;
                self.persist();
                if v {
                    if let Some(dir) = self.prefs.client_dir.clone()
                        && is_valid_client_dir(std::path::Path::new(&dir))
                    {
                        self.status_line = "Starting BitTorrent seeding...".to_string();
                        return Some(Task::perform(
                            async move {
                                torrent::start_seeding(std::path::Path::new(&dir))
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::SeedingStarted,
                        ));
                    }
                    Some(Task::none())
                } else {
                    Some(Task::perform(torrent::stop_seeding(), |_| {
                        Message::SeedingStopped
                    }))
                }
            }
            Message::ToggleTorrentDownload(v) => {
                self.prefs.use_torrent_download = v;
                self.persist();
                Some(Task::none())
            }
            Message::ToggleExitOnLaunch(v) => {
                self.prefs.exit_on_launch = v;
                if v {
                    self.prefs.minimize_to_tray_on_play = false;
                }
                self.persist();
                Some(Task::none())
            }
            Message::ToggleSoftwareRendering(v) => {
                self.prefs.software_rendering = v;
                self.persist();
                self.status_line =
                    "Software rendering setting saved (restart to apply).".to_string();
                Some(Task::none())
            }
            Message::ToggleProtonWayland(v) => {
                self.prefs.proton_wayland = v;
                self.persist();
                Some(Task::none())
            }
            Message::ToggleProtonWow64(v) => {
                self.prefs.proton_wow64 = v;
                self.persist();
                Some(Task::none())
            }
            Message::SetLaunchArgs(s) => {
                self.prefs.launch_args = s;
                self.persist();
                Some(Task::none())
            }
            Message::ToggleRaidVisuals(v) => {
                self.prefs.config.raid_visuals = v;
                self.persist();
                if let Some(dir) = self.prefs.client_dir.clone()
                    && is_valid_client_dir(std::path::Path::new(&dir))
                {
                    self.status_line = if v {
                        "Syncing Updated Raid Visuals (patch-O.mpq)...".to_string()
                    } else {
                        "Removing Updated Raid Visuals...".to_string()
                    };
                    return Some(Task::perform(
                        async move {
                            updater::sync_raid_visuals(std::path::Path::new(&dir), v)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        |res| match res {
                            Ok(()) => Message::Noop,
                            Err(err) => {
                                tracing::warn!("Raid visuals sync failed: {err}");
                                Message::Noop
                            }
                        },
                    ));
                }
                Some(Task::none())
            }
            Message::ToggleLargeAddress(v) => {
                self.prefs.config.large_address = v;
                self.persist();
                Some(Task::none())
            }
            Message::ToggleAutoLoot(v) => {
                self.prefs.config.always_auto_loot = v;
                self.persist();
                Some(Task::none())
            }
            Message::ToggleSoundInBg(v) => {
                self.prefs.config.sound_in_background = v;
                self.persist();
                Some(Task::none())
            }
            Message::SetFov(s) => {
                self.fov_input = s.clone();
                if let Ok(v) = s.trim().parse::<f32>() {
                    self.prefs.config.field_of_view = v.clamp(50.0, 140.0);
                    self.persist();
                }
                Some(Task::none())
            }
            Message::SetFarClip(s) => {
                self.far_clip_input = s.clone();
                if let Ok(v) = s.trim().parse::<f32>() {
                    self.prefs.config.far_clip = v.clamp(177.0, 2000.0);
                    self.persist();
                }
                Some(Task::none())
            }
            Message::SetFrillDistance(s) => {
                self.frill_input = s.clone();
                if let Ok(v) = s.trim().parse::<f32>() {
                    self.prefs.config.frill_distance = v.clamp(30.0, 400.0);
                    self.persist();
                }
                Some(Task::none())
            }
            Message::SetCameraDistance(s) => {
                self.camera_input = s.clone();
                if let Ok(v) = s.trim().parse::<f32>() {
                    self.prefs.config.camera_distance = v.clamp(10.0, 100.0);
                    self.persist();
                }
                Some(Task::none())
            }
            Message::SetNameplateRange(s) => {
                self.nameplate_input = s.clone();
                if let Ok(v) = s.trim().parse::<f32>() {
                    self.prefs.config.nameplate_range = v.clamp(10.0, 100.0);
                    self.persist();
                }
                Some(Task::none())
            }
            Message::ResetTweaks => {
                self.prefs.config = Default::default();
                self.fov_input = self.prefs.config.field_of_view.to_string();
                self.far_clip_input = self.prefs.config.far_clip.to_string();
                self.frill_input = self.prefs.config.frill_distance.to_string();
                self.camera_input = self.prefs.config.camera_distance.to_string();
                self.nameplate_input = self.prefs.config.nameplate_range.to_string();
                self.persist();
                self.status_line = "Tweaks reset to defaults.".to_string();
                Some(Task::none())
            }
            Message::SetLauncherTheme(theme) => {
                self.prefs.launcher_theme = theme;
                self.refresh_palette();
                self.persist();
                Some(self.sync_tray_and_window_icon(true))
            }
            Message::SetModernThemeMode(mode) => {
                self.prefs.modern_theme_mode = mode;
                self.refresh_palette();
                self.persist();
                Some(self.sync_tray_and_window_icon(true))
            }
            Message::SetTrayIconStyle(style) => {
                self.prefs.tray_icon_style = style;
                self.persist();
                Some(self.sync_tray_and_window_icon(false))
            }
            Message::SetShortcutIconStyle(style) => {
                self.prefs.shortcut_icon_style = style;
                self.persist();
                self.status_line =
                    "Shortcut icon style saved (applies on next launch).".to_string();
                Some(Task::none())
            }
            Message::SetLogoStyle(style) => {
                self.prefs.logo_style = style;
                self.persist();
                Some(self.sync_tray_and_window_icon(true))
            }
            Message::SetBackgroundArtwork(opt_id) => {
                self.prefs.background_artwork = opt_id.clone();
                self.persist();
                match opt_id {
                    None => {
                        self.downloading_artwork = None;
                        self.progress = None;
                        self.background_tex = None;
                        self.artwork_accent = None;
                        self.refresh_palette();
                        Some(self.sync_tray_and_window_icon(true))
                    }
                    Some(id) => {
                        if let Some(path) = crate::core::artwork::cached_artwork_path(&id) {
                            self.downloading_artwork = None;
                            self.progress = None;
                            self.artwork_accent =
                                crate::core::artwork::get_or_extract_artwork_accent(&id, &path);
                            self.background_tex = self.load_background_tex(&path);
                            self.refresh_palette();
                            Some(self.sync_tray_and_window_icon(true))
                        } else if let Some(item) =
                            self.artworks.iter().find(|a| a.id == id).cloned()
                        {
                            Some(self.start_artwork_download(item, true))
                        } else {
                            Some(Task::done(Message::LoadArtworks))
                        }
                    }
                }
            }
            Message::DownloadArtwork(id) => {
                if crate::core::artwork::cached_artwork_path(&id).is_some()
                    && crate::core::artwork::cached_thumb_path(&id).is_some()
                {
                    return Some(self.sync_artwork_page_thumbs());
                }
                if let Some(item) = self.artworks.iter().find(|a| a.id == id).cloned() {
                    Some(self.start_artwork_download(item, false))
                } else {
                    Some(Task::done(Message::LoadArtworks))
                }
            }
            Message::ArtworkDownloadProgress(id, pct) => {
                if let Some((d, _, apply_bg)) = self.downloading_artwork.as_ref()
                    && d == &id
                {
                    let apply_bg = *apply_bg;
                    self.downloading_artwork = Some((id, pct, apply_bg));
                    self.progress = Some(pct as f32 / 100.0);
                    self.status_line = format!("Downloading artwork ({pct}%)...");
                }
                Some(Task::none())
            }
            Message::ArtworkLoaded(Ok((id, path))) => {
                self.refresh_artwork_disk_state();
                let was_preview_only = self
                    .downloading_artwork
                    .take()
                    .is_some_and(|(d, _, apply)| d == id && !apply);
                self.progress = None;
                if !was_preview_only
                    && self.prefs.background_artwork.as_deref() == Some(id.as_str())
                {
                    self.artwork_accent =
                        crate::core::artwork::get_or_extract_artwork_accent(&id, &path);
                    self.background_tex = self.load_background_tex(&path);
                    self.status_line = "Background artwork updated.".to_string();
                    self.refresh_palette();
                    let thumb_task = self.sync_artwork_page_thumbs();
                    return Some(Task::batch([
                        self.sync_tray_and_window_icon(true),
                        thumb_task,
                    ]));
                }
                self.status_line = "Artwork cached locally.".to_string();
                Some(self.sync_artwork_page_thumbs())
            }
            Message::ArtworkLoaded(Err(err)) => {
                self.downloading_artwork = None;
                self.progress = None;
                self.status_line = format!("Artwork error: {err}");
                Some(Task::none())
            }
            Message::LoadArtworks => {
                if self.artworks_loading {
                    return Some(Task::none());
                }
                if let Some(cached) = crate::core::artwork::load_cached_artworks_index() {
                    return self.handle_settings_message(Message::ArtworksLoaded(Ok(cached)));
                }
                self.artworks_loading = true;
                Some(Task::perform(
                    crate::core::artwork::fetch_artworks(),
                    Message::ArtworksLoaded,
                ))
            }
            Message::RefreshArtworks => {
                if self.artworks_loading {
                    return Some(Task::none());
                }
                self.artworks_loading = true;
                Some(Task::perform(
                    crate::core::artwork::fetch_artworks(),
                    Message::ArtworksLoaded,
                ))
            }
            Message::ArtworksLoaded(Ok(items)) => {
                self.artworks_loading = false;
                self.artworks = items;
                self.refresh_artwork_disk_state();
                let mut tasks = vec![self.sync_artwork_page_thumbs()];
                if self.background_tex.is_none()
                    && self.downloading_artwork.is_none()
                    && let Some(ref bg_id) = self.prefs.background_artwork
                    && let Some(item) = self.artworks.iter().find(|a| &a.id == bg_id).cloned()
                {
                    tasks.push(Task::perform(
                        crate::core::artwork::ensure_artwork_with_progress(
                            item.id,
                            item.full_url,
                            item.thumb_url,
                            |_| {},
                        ),
                        Message::ArtworkLoaded,
                    ));
                }
                Some(Task::batch(tasks))
            }
            Message::SetArtworkSearch(query) => {
                self.artwork_search = query;
                self.artwork_page = 0;
                Some(self.sync_artwork_page_thumbs())
            }
            Message::SetArtworkPage(page) => {
                self.artwork_page = page;
                Some(self.sync_artwork_page_thumbs())
            }
            Message::ArtworksLoaded(Err(err)) => {
                self.artworks_loading = false;
                self.status_line = format!("Failed to load artworks: {err}");
                Some(Task::none())
            }
            Message::ArtworkThumbsBatchLoaded(thumbs) => {
                let start = self.artwork_page * crate::ui::tabs::artworks::ARTWORKS_PER_PAGE;
                let visible_ids: Vec<String> = crate::ui::tabs::artworks::filtered_artworks(self)
                    .into_iter()
                    .skip(start)
                    .take(crate::ui::tabs::artworks::ARTWORKS_PER_PAGE)
                    .map(|item| item.id.clone())
                    .collect();
                for (id, w, h, rgba) in thumbs {
                    if visible_ids.iter().any(|v| v == &id)
                        && let Some(ctx) = &self.egui_ctx
                    {
                        let img = egui::ColorImage::from_rgba_unmultiplied(
                            [w as usize, h as usize],
                            &rgba,
                        );
                        let tex = ctx.load_texture(
                            format!("art_thumb_{id}"),
                            img,
                            egui::TextureOptions::LINEAR,
                        );
                        self.artwork_thumbs.insert(id, tex);
                    }
                }
                Some(Task::none())
            }
            Message::DownloadAllArtworkThumbs => {
                if self.downloading_all_thumbs.is_some() || self.artworks.is_empty() {
                    return Some(Task::none());
                }
                let items: Vec<(String, String, String)> = self
                    .artworks
                    .iter()
                    .map(|a| (a.id.clone(), a.full_url.clone(), a.thumb_url.clone()))
                    .collect();
                let missing = crate::core::artwork::missing_thumb_count(&self.artworks);
                if missing == 0 {
                    return Some(self.sync_artwork_page_thumbs());
                }
                self.downloading_all_thumbs = Some((0, missing));
                self.progress = Some(0.0);
                self.status_line = format!("Downloading artworks (0/{missing})...");
                Some(stream_channel(
                    16,
                    move |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        let res =
                            crate::core::artwork::download_all_thumbs(items, |done, total| {
                                let _ =
                                    output.try_send(Message::ArtworkAllThumbsProgress(done, total));
                            })
                            .await;
                        let _ = output.send(Message::ArtworkAllThumbsDone(res)).await;
                    },
                ))
            }
            Message::ArtworkAllThumbsProgress(done, total) => {
                self.downloading_all_thumbs = Some((done, total));
                if total > 0 {
                    self.progress = Some(done as f32 / total as f32);
                }
                self.status_line = format!("Downloading artworks ({done}/{total})...");
                Some(Task::none())
            }
            Message::ArtworkAllThumbsDone(res) => {
                self.downloading_all_thumbs = None;
                self.progress = None;
                self.refresh_artwork_disk_state();
                match res {
                    Ok(count) => {
                        self.status_line = format!("Cached {count} artworks locally.");
                    }
                    Err(err) => {
                        self.status_line = format!("Artwork download error: {err}");
                    }
                }
                Some(self.sync_artwork_page_thumbs())
            }
            Message::PollSystemTheme => {
                let next = crate::ui::theme::Palette::resolve(
                    self.prefs.launcher_theme,
                    self.prefs.modern_theme_mode,
                    self.artwork_accent.or(self.default_bg_accent),
                );
                let changed = next.is_dark != self.palette.is_dark
                    || next.accent != self.palette.accent
                    || next.accent_fg != self.palette.accent_fg;
                if changed {
                    self.palette = next;
                    Some(self.sync_tray_and_window_icon(true))
                } else {
                    Some(Task::none())
                }
            }
            _ => None,
        }
    }
}
