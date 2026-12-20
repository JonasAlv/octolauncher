use egui::ViewportCommand;

use crate::ui::app::{Message, OctoApp};
use crate::ui::logo::crest_window_icon;
use crate::ui::task::UiTask as Task;
use crate::ui::tray::TrayAction;

impl OctoApp {
    pub(in crate::ui) fn handle_window_message(&mut self, msg: Message) -> Option<Task<Message>> {
        match msg {
            Message::CloseWindow => {
                self.quit_requested = true;
                if let Some(ctx) = &self.egui_ctx {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Some(Task::none())
            }
            Message::SyncWindowIcon => {
                if let Some(ctx) = &self.egui_ctx {
                    let icon = crest_window_icon(self.palette, self.prefs.logo_style, 64);
                    ctx.send_viewport_cmd(ViewportCommand::Icon(Some(std::sync::Arc::new(icon))));
                }
                Some(Task::none())
            }
            Message::WindowShowReady => {
                self.window_hidden = false;
                if let Some(tray) = &self.tray {
                    tray.set_visible(true);
                }
                if let Some(ctx) = &self.egui_ctx {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Some(Task::none())
            }
            Message::WindowHideToTray => {
                if self.tray.is_some() {
                    self.window_hidden = true;
                    if let Some(tray) = &self.tray {
                        tray.set_visible(false);
                    }
                    if let Some(ctx) = &self.egui_ctx {
                        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                    }
                }
                Some(Task::none())
            }
            Message::PollTray => {
                if let Some(tray) = &self.tray {
                    match tray.poll_action() {
                        Some(TrayAction::Quit) => {
                            self.quit_requested = true;
                            if let Some(ctx) = &self.egui_ctx {
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                        }
                        Some(TrayAction::ToggleVisibility) => {
                            if self.window_hidden {
                                return Some(Task::done(Message::WindowShowReady));
                            } else {
                                return Some(Task::done(Message::WindowHideToTray));
                            }
                        }
                        None => {}
                    }
                }
                Some(Task::none())
            }
            _ => None,
        }
    }
}
