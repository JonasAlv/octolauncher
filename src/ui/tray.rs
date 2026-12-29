use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::ui::logo::app_icon_rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleVisibility,
    Quit,
}

pub struct AppTray {
    _tray: TrayIcon,
    toggle_item: MenuItem,
    rx: Receiver<TrayAction>,
}

impl AppTray {
    pub fn new(ctx: egui::Context) -> Option<Self> {
        let (tx, rx) = channel();
        Self::create_with_sender("Hide", tx, rx, move || ctx.request_repaint())
    }

    fn create_with_sender(
        toggle_label: &str,
        tx: std::sync::mpsc::Sender<TrayAction>,
        rx: Receiver<TrayAction>,
        on_wake: impl Fn() + Send + Sync + Clone + 'static,
    ) -> Option<Self> {
        let menu = Menu::new();
        let toggle_item = MenuItem::new(toggle_label, true, None);
        let quit_item = MenuItem::new("Quit", true, None);
        let toggle_id: MenuId = toggle_item.id().clone();
        let quit_id: MenuId = quit_item.id().clone();

        if menu.append(&toggle_item).is_err() || menu.append(&quit_item).is_err() {
            return None;
        }

        let (rgba, width, height) = app_icon_rgba();
        let icon = Icon::from_rgba(rgba, width, height).ok()?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("OctoWoW Launcher")
            .with_icon(icon)
            .build()
            .ok()?;

        let tx = Arc::new(Mutex::new(tx));

        let menu_tx = Arc::clone(&tx);
        let menu_wake = on_wake.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
            let action = if ev.id == quit_id {
                Some(TrayAction::Quit)
            } else if ev.id == toggle_id {
                Some(TrayAction::ToggleVisibility)
            } else {
                None
            };
            if let Some(action) = action
                && let Ok(sender) = menu_tx.lock()
            {
                let _ = sender.send(action);
                menu_wake();
            }
        })));

        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            let is_primary_click = matches!(
                ev,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            );
            if is_primary_click && let Ok(sender) = tx.lock() {
                let _ = sender.send(TrayAction::ToggleVisibility);
                on_wake();
            }
        }));

        Some(Self {
            _tray: tray,
            toggle_item,
            rx,
        })
    }

    pub fn set_visible(&self, visible: bool) {
        self.toggle_item
            .set_text(if visible { "Hide" } else { "Show" });
    }

    pub fn poll_action(&self) -> Option<TrayAction> {
        let mut last = None;
        while let Ok(action) = self.rx.try_recv() {
            if action == TrayAction::Quit {
                return Some(TrayAction::Quit);
            }
            last = Some(action);
        }
        last
    }
}

#[cfg(target_os = "linux")]
pub fn run_tray_only(instance: &crate::platform::instance::SingleInstance) -> bool {
    let (tx, rx) = channel();
    let wake_tx = tx.clone();
    instance.set_on_show(move || {
        let _ = wake_tx.send(TrayAction::ToggleVisibility);
    });
    let Some(tray) = AppTray::create_with_sender("Show", tx, rx, || {}) else {
        return true;
    };
    matches!(tray.rx.recv(), Ok(TrayAction::ToggleVisibility))
}
