use std::sync::atomic::Ordering;

use crate::ui::task::{UiTask as Task, stream_channel};
use futures::SinkExt;

use crate::config::{ClientBranch, is_valid_client_dir};
use crate::core::{auth, forever, launcher, news, updater};
use crate::platform;
use crate::ui::app::{Message, OctoApp};

impl OctoApp {
    pub(in crate::ui) fn handle_launcher_message(
        &mut self,
        message: Message,
    ) -> Option<Task<Message>> {
        match message {
            Message::LoadNews => {
                if self.announcements.is_empty() && self.patch_notes.is_empty() {
                    self.news_loading = true;
                }
                Some(Task::perform(
                    async {
                        let (ann, patch) = tokio::try_join!(
                            news::fetch_news(crate::config::SERVER.endpoints.announcements_forum),
                            news::fetch_news(crate::config::SERVER.endpoints.patch_notes_forum)
                        )
                        .map_err(|e| e.to_string())?;
                        news::save_cached_news(&ann, &patch).await;
                        Ok((ann, patch))
                    },
                    Message::NewsLoaded,
                ))
            }
            Message::NewsLoaded(res) => {
                self.news_loading = false;
                match res {
                    Ok((ann, patch)) => {
                        self.announcements = ann;
                        self.patch_notes = patch;
                    }
                    Err(err) => self.status_line = format!("News fetch failed: {err}"),
                }
                Some(Task::none())
            }
            Message::OpenUrl(url) => {
                let _ = open::that_detached(url);
                Some(Task::none())
            }
            Message::SignInPriority => {
                self.status_line = "Complete sign-in in your browser...".to_string();
                Some(Task::perform(
                    async { auth::sign_in_via_browser().await.map_err(|e| e.to_string()) },
                    Message::SignInCompleted,
                ))
            }
            Message::SignInCompleted(res) => {
                match res {
                    Ok(state) => {
                        self.status_line = if state.eligible {
                            "Signed in — priority login enabled.".to_string()
                        } else {
                            "Signed in (account uses standard login route).".to_string()
                        };
                        self.auth_state = state;
                    }
                    Err(err) => {
                        self.status_line = format!("Sign-in failed: {err}");
                    }
                }
                Some(Task::none())
            }
            Message::SignOutPriority => {
                match auth::sign_out() {
                    Ok(empty) => {
                        self.auth_state = empty;
                        self.status_line = "Signed out of priority login.".to_string();
                    }
                    Err(err) => self.status_line = format!("Sign-out failed: {err}"),
                }
                Some(Task::none())
            }
            Message::SelectClientBranch(branch) => {
                self.prefs.client_branch = branch;
                if branch == ClientBranch::Forever116
                    && self.active_tab == crate::ui::app::Tab::Mods
                {
                    self.active_tab = crate::ui::app::Tab::News;
                }
                self.persist();
                self.status_line = match branch {
                    ClientBranch::Classic112 => self
                        .prefs
                        .client_dir
                        .as_deref()
                        .map(|d| format!("1.12 client: {d}"))
                        .unwrap_or_else(|| {
                            "1.12 selected — open Settings or click Install".to_string()
                        }),
                    ClientBranch::Forever116 => self
                        .prefs
                        .forever_dir
                        .as_deref()
                        .map(|d| format!("Forever 1.16 client: {d}"))
                        .unwrap_or_else(|| {
                            "Forever 1.16 selected — click Install to pick folder".to_string()
                        }),
                };
                Some(Task::none())
            }
            Message::StartVerify => {
                if self.prefs.client_branch == ClientBranch::Forever116 {
                    let Some(dir) = self.prefs.forever_dir.clone() else {
                        return Some(Task::done(Message::PickClientDirForInstall));
                    };
                    self.busy = true;
                    self.progress = Some(0.0);
                    self.cancel_flag.store(false, Ordering::Relaxed);
                    let cancel = self.cancel_flag.clone();
                    self.status_line = "Checking Forever 1.16 manifest...".to_string();
                    return Some(stream_channel(
                        32,
                        move |mut output: futures::channel::mpsc::Sender<Message>| async move {
                            let res = forever::sync_forever_client(
                                std::path::Path::new(&dir),
                                cancel,
                                |p| {
                                    let _ = output.try_send(Message::VerifyProgress(p));
                                },
                            )
                            .await
                            .map_err(|e| format!("{e:#}"));
                            let _ = output.send(Message::VerifyFinished(res)).await;
                        },
                    ));
                }
                let Some(dir) = self.prefs.client_dir.clone() else {
                    return Some(Task::done(Message::PickClientDir));
                };
                self.busy = true;
                self.progress = Some(0.0);
                self.cancel_flag.store(false, Ordering::Relaxed);
                let cancel = self.cancel_flag.clone();
                let version = self
                    .prefs
                    .version
                    .clone()
                    .unwrap_or_else(|| "latest".to_string());
                let use_torrent = self.prefs.use_torrent_download;
                let keep_seeding = self.prefs.share_downloads;
                self.status_line = if use_torrent {
                    "Starting BitTorrent client sync...".to_string()
                } else {
                    "Verifying client files (HTTPS)...".to_string()
                };
                Some(stream_channel(
                    32,
                    move |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        let res = updater::verify_and_update(
                            std::path::Path::new(&dir),
                            &version,
                            use_torrent,
                            keep_seeding,
                            cancel,
                            |p| {
                                let _ = output.try_send(Message::VerifyProgress(p));
                            },
                        )
                        .await
                        .map_err(|e| e.to_string());
                        let _ = output.send(Message::VerifyFinished(res)).await;
                    },
                ))
            }
            Message::VerifyProgress(p) => {
                if p.bytes_total > 0 {
                    let ratio = (p.bytes_done as f32 / p.bytes_total as f32).clamp(0.0, 1.0);
                    self.progress = Some(ratio);
                    self.active_download_lines = p.active_lines;
                    let done = format_bytes(p.bytes_done);
                    let total = format_bytes(p.bytes_total);
                    let mut parts = vec![p.current_file, format!("{done} / {total}")];
                    if p.files_total > 1 {
                        parts.push(format!("{}/{} files", p.files_done, p.files_total));
                    }
                    if let Some(spd) = p.speed {
                        parts.push(spd);
                    }
                    self.status_line = parts.join(" • ");
                } else if p.files_total > 0 {
                    self.active_download_lines.clear();
                    self.progress =
                        Some((p.files_done as f32 / p.files_total as f32).clamp(0.0, 1.0));
                    self.status_line =
                        format!("{} ({}/{})", p.current_file, p.files_done, p.files_total);
                } else {
                    self.active_download_lines.clear();
                    self.status_line = p.current_file;
                }
                Some(Task::none())
            }
            Message::CancelVerify => {
                self.cancel_flag.store(true, Ordering::Relaxed);
                self.mod_download_queue.clear();
                self.status_line = "Cancelling update...".to_string();
                Some(Task::none())
            }
            Message::VerifyFinished(res) => {
                self.busy = false;
                self.progress = None;
                self.active_download_lines.clear();
                match res {
                    Ok((done_bytes, _total_bytes)) => {
                        let mb = done_bytes as f64 / (1024.0 * 1024.0);
                        if self.prefs.use_torrent_download && self.prefs.share_downloads {
                            self.status_line =
                                format!("Client verified ({mb:.1} MB) — seeding via BitTorrent.");
                        } else {
                            self.status_line = format!("Client verified ({mb:.1} MB).");
                        }
                    }
                    Err(err) => self.status_line = format!("Verify failed: {err}"),
                }
                Some(Task::none())
            }
            Message::SeedingStarted(res) => {
                match res {
                    Ok(true) => {
                        self.status_line = "Seeding client via BitTorrent (P2P).".to_string();
                    }
                    Ok(false) => {
                        self.status_line =
                            "P2P seeding skipped (client differs from torrent).".to_string();
                    }
                    Err(err) => {
                        tracing::warn!("Seeding start failed: {err}");
                        self.status_line = format!("Seeding failed: {err}");
                    }
                }
                Some(Task::none())
            }
            Message::SeedingStopped => {
                self.status_line = "P2P seeding stopped.".to_string();
                Some(Task::none())
            }
            Message::LaunchGame => {
                if self.prefs.client_branch == ClientBranch::Forever116 {
                    let Some(dir) = self.prefs.forever_dir.as_deref() else {
                        return Some(Task::done(Message::PickClientDirForInstall));
                    };
                    if !forever::is_valid_forever_dir(std::path::Path::new(dir)) {
                        self.status_line =
                            "Forever client missing — click Verify to install or repair."
                                .to_string();
                        return Some(Task::none());
                    }
                    self.busy = true;
                    self.status_line = "Launching Forever 1.16 client...".to_string();
                    let prefs = self.prefs.clone();
                    return Some(Task::perform(
                        async move {
                            forever::launch_forever_client(&prefs)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::GameLaunched,
                    ));
                }
                let Some(dir) = self.prefs.client_dir.as_deref() else {
                    return Some(Task::done(Message::PickClientDirForInstall));
                };
                if !is_valid_client_dir(std::path::Path::new(dir)) {
                    self.status_line =
                        "Client files missing or incomplete — click Verify to repair.".to_string();
                    return Some(Task::none());
                }
                self.busy = true;
                self.status_line = "Patching and launching WoW...".to_string();
                let prefs = self.prefs.clone();
                Some(Task::perform(
                    async move {
                        launcher::start_game(&prefs)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::GameLaunched,
                ))
            }
            Message::GameLaunched(res) => {
                self.busy = false;
                match res {
                    Ok(()) => {
                        self.game_running = true;
                        self.last_game_launch = Some(std::time::Instant::now());
                        self.status_line = "Game is running.".to_string();
                        if self.prefs.exit_on_launch {
                            return Some(Task::done(Message::CloseWindow));
                        }
                        if self.prefs.minimize_to_tray_on_play && self.tray.is_some() {
                            return Some(Task::done(Message::WindowHideToTray));
                        }
                    }
                    Err(err) => self.status_line = format!("Launch failed: {err}"),
                }
                Some(Task::none())
            }
            Message::PollGameStatus => Some(Task::perform(
                async {
                    tokio::task::spawn_blocking(platform::is_game_running)
                        .await
                        .unwrap_or(false)
                },
                Message::GameStatusChecked,
            )),
            Message::GameStatusChecked(running) => {
                if running {
                    self.last_game_launch = None;
                    if !self.game_running {
                        self.game_running = true;
                        if !self.busy {
                            self.status_line = "Game is running.".to_string();
                        }
                    }
                } else if self.game_running {
                    let in_launch_grace = self
                        .last_game_launch
                        .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(15));
                    if !in_launch_grace {
                        self.game_running = false;
                        self.last_game_launch = None;
                        if self.status_line == "Game is running." {
                            self.status_line = "Ready.".to_string();
                        }
                        if self.window_hidden {
                            return Some(Task::done(Message::WindowShowReady));
                        }
                    }
                }
                Some(Task::none())
            }
            _ => None,
        }
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.0} KB", (b / KB).max(1.0))
    }
}
