use egui::ViewportCommand;

use crate::ui::app::{Message, OctoApp};
use crate::ui::task::UiTask as Task;
use crate::ui::tray::TrayAction;

impl OctoApp {
    fn show_window(&mut self) {
        self.window_hidden = false;
        if let Some(tray) = &self.tray {
            tray.set_visible(true);
        }
        if let Some(ctx) = &self.egui_ctx {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            ctx.request_repaint();
        }
    }

    fn hide_window(&mut self) {
        if self.tray.is_some() {
            #[cfg(target_os = "linux")]
            if !self.busy {
                self.hide_to_tray
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                if let Some(ctx) = &self.egui_ctx {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    ctx.request_repaint();
                }
                return;
            }
            self.window_hidden = true;
            if let Some(tray) = &self.tray {
                tray.set_visible(false);
            }
            if let Some(ctx) = &self.egui_ctx {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint();
            }
        }
    }

    pub(in crate::ui) fn handle_window_message(&mut self, msg: Message) -> Option<Task<Message>> {
        match msg {
            Message::CloseWindow => {
                self.quit_requested = true;
                if let Some(ctx) = &self.egui_ctx {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    ctx.request_repaint();
                }
                Some(Task::none())
            }
            Message::WindowShowReady => {
                self.show_window();
                Some(Task::none())
            }
            Message::WindowHideToTray => {
                self.hide_window();
                Some(Task::none())
            }
            Message::PollTray => {
                let action = self.tray.as_ref().and_then(|tray| tray.poll_action());
                match action {
                    Some(TrayAction::Quit) => {
                        self.quit_requested = true;
                        if let Some(ctx) = &self.egui_ctx {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                            ctx.request_repaint();
                        }
                    }
                    Some(TrayAction::ToggleVisibility) => {
                        if self.window_hidden {
                            self.show_window();
                        } else {
                            self.hide_window();
                        }
                    }
                    None => {}
                }
                Some(Task::none())
            }
            _ => None,
        }
    }
}
