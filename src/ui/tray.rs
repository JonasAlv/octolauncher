use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::ui::logo::app_icon_rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleVisibility,
    Quit,
}

pub struct AppTray {
    _tray: TrayIcon,
    toggle_item: MenuItem,
    toggle_id: MenuId,
    quit_id: MenuId,
}

impl AppTray {
    pub fn new() -> Option<Self> {
        let menu = Menu::new();
        let toggle_item = MenuItem::new("Hide", true, None);
        let quit_item = MenuItem::new("Quit", true, None);
        let toggle_id = toggle_item.id().clone();
        let quit_id = quit_item.id().clone();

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

        Some(Self {
            _tray: tray,
            toggle_item,
            toggle_id,
            quit_id,
        })
    }

    pub fn set_visible(&self, visible: bool) {
        self.toggle_item
            .set_text(if visible { "Hide" } else { "Show" });
    }

    pub fn poll_action(&self) -> Option<TrayAction> {
        let mut action = None;
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.quit_id {
                return Some(TrayAction::Quit);
            }
            if ev.id == self.toggle_id {
                action = Some(TrayAction::ToggleVisibility);
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if matches!(
                ev,
                TrayIconEvent::Click { .. } | TrayIconEvent::DoubleClick { .. }
            ) && action.is_none()
            {
                action = Some(TrayAction::ToggleVisibility);
            }
        }
        action
    }
}
