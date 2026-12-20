use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, ColorImage, CornerRadius, Layout, Sense, Stroke, TextureHandle, TextureOptions,
    Vec2,
};

use crate::config::{
    ClientBranch, ClientLocale, LauncherTheme, LogoStyle, Preferences, ServerKind, ThemeMode,
    TrayIconStyle, is_valid_client_dir, save_preferences,
};
use crate::core::addons::AddonInfo;
use crate::core::artwork::{self, ArtworkItem};
use crate::core::auth::{self, AuthState};
use crate::core::news::NewsItem;
use crate::core::torrent;
use crate::core::updater::UpdateProgress;
use crate::platform::{self, ProtonInstall};
use crate::ui::modals;
use crate::ui::tabs;
use crate::ui::task::UiTask as Task;
use crate::ui::theme::{self, Palette};
use crate::ui::tokens;
use crate::ui::tray::AppTray;
use crate::ui::widgets::draw_cover_image;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    News,
    Addons,
    Mods,
    Artworks,
    Theme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonTab {
    Recommended,
    Available,
    Installed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModsTab {
    Mods,
    HdPacks,
    Tweaks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModQueueItem {
    Mod(String),
    HdPack(String),
    HdFile(usize),
}

#[derive(Debug, Clone)]
pub enum Message {
    CloseWindow,
    SyncWindowIcon,
    WindowShowReady,
    WindowHideToTray,
    PollTray,
    ToggleSettings(bool),
    PickClientDir,
    PickClientDirForInstall,
    ClientDirSelected(Option<PathBuf>),
    OpenClientFolder,
    OpenLogFile,
    ToggleDesktopEntry,
    DesktopEntryDone(Result<bool, String>),
    CheckLauncherUpdate,
    LauncherUpdateProgress(f32),
    LauncherUpdateDone(Result<crate::core::self_update::UpdateOutcome, String>),
    SelectServer(ServerKind),
    SelectClientBranch(ClientBranch),
    SelectLocale(ClientLocale),
    SelectProton(String),
    ToggleCleanWdb(bool),
    ToggleMinimizeToTray(bool),
    ToggleShareDownloads(bool),
    ToggleTorrentDownload(bool),
    ToggleExitOnLaunch(bool),
    ToggleSoftwareRendering(bool),
    ToggleProtonWayland(bool),
    ToggleProtonWow64(bool),
    SetLaunchArgs(String),
    ToggleRaidVisuals(bool),
    ToggleLargeAddress(bool),
    ToggleAutoLoot(bool),
    ToggleSoundInBg(bool),
    SetFov(String),
    SetFarClip(String),
    SetFrillDistance(String),
    SetCameraDistance(String),
    SetNameplateRange(String),
    ResetTweaks,
    SetLauncherTheme(LauncherTheme),
    SetModernThemeMode(ThemeMode),
    SetTrayIconStyle(TrayIconStyle),
    SetShortcutIconStyle(TrayIconStyle),
    SetLogoStyle(LogoStyle),
    SetBackgroundArtwork(Option<String>),
    DownloadArtwork(String),
    ArtworkDownloadProgress(String, u8),
    ArtworkLoaded(Result<(String, PathBuf), String>),
    LoadArtworks,
    RefreshArtworks,
    ArtworksLoaded(Result<Vec<ArtworkItem>, String>),
    ArtworkThumbsBatchLoaded(Vec<(String, u32, u32, Vec<u8>)>),
    DownloadAllArtworkThumbs,
    ArtworkAllThumbsProgress(usize, usize),
    ArtworkAllThumbsDone(Result<usize, String>),
    SetArtworkPage(usize),
    PollSystemTheme,
    LoadNews,
    NewsLoaded(Result<(Vec<NewsItem>, Vec<NewsItem>), String>),
    OpenUrl(String),
    SignInPriority,
    SignInCompleted(Result<AuthState, String>),
    SignOutPriority,
    StartVerify,
    CancelVerify,
    VerifyProgress(UpdateProgress),
    VerifyFinished(Result<(u64, u64), String>),
    SeedingStarted(Result<(), String>),
    SeedingStopped,
    LaunchGame,
    GameLaunched(Result<(), String>),
    PollGameStatus,
    GameStatusChecked(bool),
    LoadAddons,
    AddonsLoaded(Result<Vec<AddonInfo>, String>),
    SelectAddonDetail(Option<Box<AddonInfo>>),
    SubmitCustomAddon,
    InstallAddon(String, String, Option<String>),
    RemoveAddon(String),
    AddonActionDone(Result<String, String>),
    ToggleMod(String, bool),
    LoadModMetadata,
    ModMetadataLoaded(HashMap<String, (String, String)>, Option<String>),
    OpenCatalogsDir,
    ReloadCatalogs,
    RemoteCatalogsSynced(bool),
    ToggleCustomModForm,
    SetCustomModName(String),
    SetCustomModDll(String),
    SetCustomModUrl(String),
    SubmitCustomMod,
    ToggleHdPack(String, bool),
    DeleteHdPack(String),
    ToggleHdPackConfig(bool),
    ToggleHdFile(usize, bool),
    DeleteHdFile(usize),
    HdPackProgress(crate::core::hd_packs::HdPackProgress),
    HdPackDone(Result<String, String>),
    PickCustomDll,
    CustomDllSelected(Option<PathBuf>),
    ModActionDone(Result<String, String>),
    Noop,
}

pub struct OctoApp {
    pub(super) rt: Arc<tokio::runtime::Runtime>,
    pub(super) msg_tx: Sender<Message>,
    pub(super) msg_rx: Receiver<Message>,
    pub(super) egui_ctx: Option<egui::Context>,
    pub(super) quit_requested: bool,
    last_tray_poll: Instant,
    last_game_poll: Instant,
    last_theme_poll: Instant,

    pub(super) prefs: Preferences,
    pub(super) auth_state: AuthState,
    pub(super) palette: Palette,
    pub(super) artwork_accent: Option<(f32, f32, f32)>,
    pub(super) default_bg_accent: Option<(f32, f32, f32)>,
    pub(super) background_tex: Option<TextureHandle>,
    pub(super) default_background_tex: TextureHandle,
    pub(super) active_tab: Tab,
    pub(super) show_settings: bool,
    pub(super) pending_install_after_pick: bool,
    pub(super) is_maximized: bool,
    pub(super) window_hidden: bool,
    pub(super) tray: Option<AppTray>,
    pub(super) proton_versions: Vec<ProtonInstall>,
    pub(super) announcements: Vec<NewsItem>,
    pub(super) patch_notes: Vec<NewsItem>,
    pub(super) news_loading: bool,
    pub(super) artworks: Vec<ArtworkItem>,
    pub(super) artworks_loading: bool,
    pub(super) artwork_thumbs: HashMap<String, TextureHandle>,
    pub(super) cached_artwork_ids: HashSet<String>,
    pub(super) missing_artworks_count: usize,
    pub(super) artwork_search: String,
    pub(super) artwork_page: usize,
    pub(super) downloading_artwork: Option<(String, u8, bool)>,
    pub(super) downloading_all_thumbs: Option<(usize, usize)>,
    pub(super) addons: Vec<AddonInfo>,
    pub(super) recommended_addons: Vec<String>,
    pub(super) selected_addon: Option<AddonInfo>,
    pub(super) addon_search: String,
    pub(super) addon_tab: AddonTab,
    pub(super) addon_page: usize,
    pub(super) mods_tab: ModsTab,
    pub(super) mods_catalog: Vec<crate::core::mods::ModDefinition>,
    pub(super) hd_packs_catalog: Vec<crate::core::hd_packs::HdPackDef>,
    pub(super) hd_files_catalog: Vec<crate::core::hd_packs::HdPackFile>,
    pub(super) mod_releases: HashMap<String, (String, String)>,
    pub(super) hd_release: Option<String>,
    pub(super) custom_dlls: Vec<String>,
    pub(super) has_vanilla_fixes: bool,
    pub(super) hd_disk_state: crate::core::hd_packs::HdDiskState,
    pub(super) mod_download_queue: VecDeque<ModQueueItem>,
    pub(super) desktop_entry_installed: bool,
    pub(super) show_hd_pack_config: bool,
    pub(super) show_custom_addon: bool,
    pub(super) custom_addon_name: String,
    pub(super) custom_addon_url: String,
    pub(super) show_custom_mod: bool,
    pub(super) custom_mod_name: String,
    pub(super) custom_mod_dll: String,
    pub(super) custom_mod_url: String,
    pub(super) fov_input: String,
    pub(super) far_clip_input: String,
    pub(super) frill_input: String,
    pub(super) camera_input: String,
    pub(super) nameplate_input: String,
    pub(super) status_line: String,
    pub(super) progress: Option<f32>,
    pub(super) busy: bool,
    pub(super) game_running: bool,
    pub(super) last_game_launch: Option<Instant>,
    pub(super) cancel_flag: Arc<AtomicBool>,
}

fn decode_to_color_image(bytes: &[u8]) -> ColorImage {
    match image::load_from_memory(bytes) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
        }
        Err(_) => ColorImage::filled([1, 1], Color32::TRANSPARENT),
    }
}

impl OctoApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        rt: Arc<tokio::runtime::Runtime>,
        prefs: Preferences,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        theme::install_fonts(ctx);

        let default_bg_bytes = include_bytes!("../../assets/backgrounds/default_bg.jpg");
        let default_bg_accent = artwork::extract_dominant_accent_from_bytes(default_bg_bytes);

        let (background_tex, artwork_accent, pending_artwork) = match prefs
            .background_artwork
            .as_deref()
        {
            Some(id) => match artwork::cached_artwork_path(id) {
                Some(path) => {
                    let accent = artwork::get_or_extract_artwork_accent(id, &path);
                    let tex = match artwork::decode_background_rgba(&path) {
                        Some((w, h, rgba)) => {
                            let img =
                                ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                            Some(ctx.load_texture("custom_bg", img, TextureOptions::LINEAR))
                        }
                        None => std::fs::read(&path).ok().map(|b| {
                            ctx.load_texture(
                                "custom_bg",
                                decode_to_color_image(&b),
                                TextureOptions::LINEAR,
                            )
                        }),
                    };
                    (tex, accent, None)
                }
                None => (None, None, Some(id.to_string())),
            },
            None => (None, None, None),
        };

        let default_background_tex = ctx.load_texture(
            "default_bg",
            decode_to_color_image(default_bg_bytes),
            TextureOptions::LINEAR,
        );
        let palette = Palette::resolve(
            prefs.launcher_theme,
            prefs.modern_theme_mode,
            artwork_accent.or(default_bg_accent),
        );
        palette.apply_visuals(ctx);

        let tray = AppTray::new(palette, prefs.tray_icon_style, prefs.logo_style);
        let proton_versions = platform::list_proton_versions();
        let status_line = match prefs.client_dir.as_deref() {
            Some(dir) => format!("Client: {dir}"),
            None => "No client folder selected — open Settings or click Install".to_string(),
        };
        let (announcements, patch_notes) =
            crate::core::news::load_cached_news().unwrap_or_default();
        let news_loading = announcements.is_empty() && patch_notes.is_empty();
        let addons_catalog = crate::core::catalogs::load_addons_catalog();
        let mods_catalog = crate::core::catalogs::load_mods_catalog();
        let hd_packs_catalog = crate::core::catalogs::load_hd_packs_catalog();
        let hd_files_catalog = crate::core::hd_packs::derive_individual_files(&hd_packs_catalog);

        let (msg_tx, msg_rx) = channel();
        let now = Instant::now();

        let mut app = Self {
            rt,
            msg_tx,
            msg_rx,
            egui_ctx: Some(ctx.clone()),
            quit_requested: false,
            last_tray_poll: now,
            last_game_poll: now,
            last_theme_poll: now,
            fov_input: prefs.config.field_of_view.to_string(),
            far_clip_input: prefs.config.far_clip.to_string(),
            frill_input: prefs.config.frill_distance.to_string(),
            camera_input: prefs.config.camera_distance.to_string(),
            nameplate_input: prefs.config.nameplate_range.to_string(),
            prefs,
            auth_state: auth::load_auth_state(),
            palette,
            artwork_accent,
            default_bg_accent,
            background_tex,
            default_background_tex,
            active_tab: Tab::News,
            show_settings: false,
            pending_install_after_pick: false,
            is_maximized: false,
            window_hidden: false,
            tray,
            proton_versions,
            announcements,
            patch_notes,
            news_loading,
            artworks: Vec::new(),
            artworks_loading: false,
            artwork_thumbs: HashMap::new(),
            cached_artwork_ids: HashSet::new(),
            missing_artworks_count: 0,
            artwork_search: String::new(),
            artwork_page: 0,
            downloading_artwork: None,
            downloading_all_thumbs: None,
            addons: Vec::new(),
            recommended_addons: addons_catalog.recommended,
            selected_addon: None,
            addon_search: String::new(),
            addon_tab: AddonTab::Recommended,
            addon_page: 0,
            mods_tab: ModsTab::Mods,
            mods_catalog,
            hd_packs_catalog,
            hd_files_catalog,
            mod_releases: crate::core::mods::load_cached_mod_releases(),
            hd_release: crate::core::hd_packs::load_cached_hd_release(),
            custom_dlls: Vec::new(),
            has_vanilla_fixes: false,
            hd_disk_state: crate::core::hd_packs::HdDiskState::default(),
            mod_download_queue: VecDeque::new(),
            desktop_entry_installed: platform::is_desktop_entry_installed(),
            show_hd_pack_config: false,
            show_custom_addon: false,
            custom_addon_name: String::new(),
            custom_addon_url: String::new(),
            show_custom_mod: false,
            custom_mod_name: String::new(),
            custom_mod_dll: String::new(),
            custom_mod_url: String::new(),
            status_line,
            progress: None,
            busy: false,
            game_running: platform::is_game_running(),
            last_game_launch: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        };

        app.refresh_mod_disk_state();

        let mut tasks = vec![
            Task::done(Message::LoadNews),
            Task::perform(
                crate::core::catalogs::sync_remote_catalogs(false),
                Message::RemoteCatalogsSynced,
            ),
            Task::perform(
                async {
                    let _ =
                        tokio::task::spawn_blocking(crate::core::self_update::cleanup_old_binary)
                            .await;
                },
                |_| Message::Noop,
            ),
        ];
        if pending_artwork.is_some() {
            tasks.push(Task::done(Message::LoadArtworks));
        }
        if app.desktop_entry_installed {
            let palette = app.palette;
            let shortcut_style = app.prefs.shortcut_icon_style;
            let logo_style = app.prefs.logo_style;
            tasks.push(Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = platform::refresh_desktop_entry_if_moved(
                            || {
                                crate::ui::logo::render_shortcut_rgba(
                                    palette,
                                    shortcut_style,
                                    logo_style,
                                    256,
                                )
                            },
                            256,
                        );
                    })
                    .await;
                },
                |_| Message::Noop,
            ));
        }
        if app.prefs.use_torrent_download
            && app.prefs.share_downloads
            && let Some(dir) = app.prefs.client_dir.clone()
            && is_valid_client_dir(Path::new(&dir))
        {
            tasks.push(Task::perform(
                async move {
                    torrent::start_seeding(Path::new(&dir))
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::SeedingStarted,
            ));
        }
        Task::batch(tasks).execute(&app.rt, &app.msg_tx, Some(ctx));
        app
    }

    pub(in crate::ui) fn emit(&self, msg: Message) {
        let _ = self.msg_tx.send(msg);
        if let Some(ctx) = &self.egui_ctx {
            ctx.request_repaint();
        }
    }

    pub(in crate::ui) fn load_background_tex(&self, path: &Path) -> Option<TextureHandle> {
        let ctx = self.egui_ctx.as_ref()?;
        match artwork::decode_background_rgba(path) {
            Some((w, h, rgba)) => {
                let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                Some(ctx.load_texture("custom_bg", img, TextureOptions::LINEAR))
            }
            None => std::fs::read(path).ok().map(|b| {
                ctx.load_texture(
                    "custom_bg",
                    decode_to_color_image(&b),
                    TextureOptions::LINEAR,
                )
            }),
        }
    }

    pub(in crate::ui) fn refresh_artwork_disk_state(&mut self) {
        self.cached_artwork_ids = self
            .artworks
            .iter()
            .filter(|item| artwork::cached_thumb_path(&item.id).is_some())
            .map(|item| item.id.clone())
            .collect();
        self.missing_artworks_count = artwork::missing_thumb_count(&self.artworks);
    }

    pub(in crate::ui) fn persist(&self) {
        if let Err(err) = save_preferences(&self.prefs) {
            tracing::error!("Failed to save preferences: {err}");
        }
    }

    pub(in crate::ui) fn refresh_mod_disk_state(&mut self) {
        let Some(ref dir) = self.prefs.client_dir else {
            self.custom_dlls.clear();
            self.has_vanilla_fixes = false;
            self.hd_disk_state = crate::core::hd_packs::HdDiskState::default();
            return;
        };
        let path = Path::new(dir);
        self.custom_dlls = crate::core::mods::list_dlls_txt(path);
        self.has_vanilla_fixes =
            crate::config::resolve_path_ci(path, &["VanillaFixes.exe"]).is_file();
        self.hd_disk_state = crate::core::hd_packs::HdDiskState::scan(path);
    }

    pub(in crate::ui) fn refresh_palette(&mut self) {
        self.palette = Palette::resolve(
            self.prefs.launcher_theme,
            self.prefs.modern_theme_mode,
            self.artwork_accent.or(self.default_bg_accent),
        );
        if let Some(ctx) = &self.egui_ctx {
            self.palette.apply_visuals(ctx);
        }
    }

    pub(in crate::ui) fn select_tab(&mut self, tab: Tab) {
        self.active_tab = tab;
        let task = match tab {
            Tab::Addons if self.addons.is_empty() => Task::done(Message::LoadAddons),
            Tab::Artworks if self.artworks.is_empty() => Task::done(Message::LoadArtworks),
            Tab::Mods if self.mod_releases.is_empty() || self.hd_release.is_none() => {
                Task::done(Message::LoadModMetadata)
            }
            _ => Task::none(),
        };
        task.execute(&self.rt, &self.msg_tx, self.egui_ctx.as_ref());
    }

    pub(in crate::ui) fn dispatch(&mut self, msg: Message) {
        if matches!(msg, Message::Noop) {
            return;
        }
        let task = match msg {
            Message::ToggleSettings(open) => {
                self.show_settings = open;
                Task::none()
            }
            other => {
                if let Some(t) = self.handle_window_message(other.clone()) {
                    t
                } else if let Some(t) = self.handle_launcher_message(other.clone()) {
                    t
                } else if let Some(t) = self.handle_settings_message(other.clone()) {
                    t
                } else if let Some(t) = self.handle_addons_mods_message(other) {
                    t
                } else {
                    Task::none()
                }
            }
        };
        task.execute(&self.rt, &self.msg_tx, self.egui_ctx.as_ref());
    }
}

impl eframe::App for OctoApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.egui_ctx = Some(ctx.clone());
        let pending: Vec<Message> = self.msg_rx.try_iter().collect();
        for msg in pending {
            self.dispatch(msg);
        }

        let now = Instant::now();
        let mut next_wake = Duration::from_secs(2);
        if self.tray.is_some() {
            if now.duration_since(self.last_tray_poll) >= Duration::from_millis(250) {
                self.last_tray_poll = now;
                self.dispatch(Message::PollTray);
            }
            next_wake = next_wake.min(Duration::from_millis(250));
        }
        if now.duration_since(self.last_game_poll) >= Duration::from_secs(2) {
            self.last_game_poll = now;
            self.dispatch(Message::PollGameStatus);
        }
        if (self.prefs.launcher_theme == LauncherTheme::Modern
            || self.prefs.tray_icon_style == TrayIconStyle::Monochrome)
            && now.duration_since(self.last_theme_poll) >= Duration::from_secs(2)
        {
            self.last_theme_poll = now;
            self.dispatch(Message::PollSystemTheme);
        }
        ctx.request_repaint_after(next_wake);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let full_rect = ui.max_rect();

        // Background (image cover-fit when theme has background, solid canvas otherwise)
        if p.has_background {
            let bg = self
                .background_tex
                .as_ref()
                .unwrap_or(&self.default_background_tex);
            draw_cover_image(ui.painter(), full_rect, bg.id(), bg.resolution_vec2());
        } else {
            ui.painter()
                .rect_filled(full_rect, CornerRadius::ZERO, p.canvas);
        }
        ui.painter().rect_stroke(
            full_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, p.window_border),
            egui::StrokeKind::Inside,
        );

        // Main padded shell
        let inner = full_rect.shrink2(Vec2::new(22.0, 10.0));
        let mut shell_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::LEFT)),
        );

        // Header (top-left tabs, top-right controls)
        crate::ui::chrome::header(self, &mut shell_ui, &ctx, p);

        shell_ui.add_space(tokens::SPACE_SM);

        // Center tab content
        let center_h =
            (shell_ui.available_height() - tokens::FOOTER_HEIGHT - tokens::SPACE_MD).max(200.0);
        let (center_rect, _) = shell_ui.allocate_exact_size(
            Vec2::new(shell_ui.available_width(), center_h),
            Sense::hover(),
        );
        let mut center_ui = shell_ui.new_child(
            egui::UiBuilder::new()
                .max_rect(center_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        match self.active_tab {
            Tab::News => tabs::news::ui(self, &mut center_ui, p),
            Tab::Addons => tabs::addons::ui(self, &mut center_ui, p),
            Tab::Mods => tabs::mods::ui(self, &mut center_ui, p),
            Tab::Artworks => tabs::artworks::ui(self, &mut center_ui, p),
            Tab::Theme => tabs::theme::ui(self, &mut center_ui, p),
        }

        shell_ui.add_space(tokens::SPACE_MD);

        // Footer action bar
        crate::ui::chrome::footer(self, &mut shell_ui, p);

        // Resize handles along outer edges
        crate::ui::chrome::draw_resize_handles(&ctx);

        // Modals
        if self.show_settings {
            modals::settings::ui(self, &ctx, p);
        } else if self.show_hd_pack_config {
            modals::hd_packs::ui(self, &ctx, p);
        } else if let Some(addon) = self.selected_addon.clone() {
            modals::addon_detail::ui(self, &ctx, &addon, p);
        }
    }
}
