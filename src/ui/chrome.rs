use egui::viewport::ResizeDirection;
use egui::{Align, Layout, Rect, RichText, Sense, Ui, Vec2, ViewportCommand, pos2};

use crate::config::{ClientBranch, ClientLocale, SERVER};
use crate::ui::app::{Message, OctoApp, Tab};
use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;
use crate::ui::widgets::{
    accent_label, branch_tab_button, ghost_button, icon_button, icon_text, nav_tab_button,
    outlined_button, primary_cta_button,
};

pub fn header(app: &mut OctoApp, shell_ui: &mut Ui, ctx: &egui::Context, p: Palette) {
    let is_forever = app.prefs.client_branch == ClientBranch::Forever116;

    let (header_rect, header_resp) = shell_ui.allocate_exact_size(
        Vec2::new(shell_ui.available_width(), tokens::HEADER_HEIGHT),
        Sense::click_and_drag(),
    );
    if header_resp.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    // Top-left navigation tabs
    let mut tabs_list = vec![("News", Tab::News)];
    if !is_forever {
        tabs_list.push(("Addons", Tab::Addons));
        tabs_list.push(("Mods", Tab::Mods));
    }
    if p.has_background {
        tabs_list.push(("Artworks", Tab::Artworks));
    }
    tabs_list.push(("Theme", Tab::Theme));

    if !tabs_list.iter().any(|(_, t)| *t == app.active_tab) {
        app.active_tab = Tab::News;
    }

    let nav_rect = Rect::from_min_max(
        header_rect.min,
        pos2(
            (header_rect.right() - 228.0).max(header_rect.left() + 120.0),
            header_rect.bottom(),
        ),
    );
    let mut nav_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(nav_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let mut clicked_tab = None;
    let draw_tabs = |ui: &mut Ui, clicked_tab: &mut Option<Tab>| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = if p.has_background {
                tokens::SPACE_MD
            } else {
                4.0
            };
            for (label, tab) in &tabs_list {
                if nav_tab_button(ui, label, app.active_tab == *tab, p) {
                    *clicked_tab = Some(*tab);
                }
            }
        });
    };
    if p.nav_style == crate::config::theme::NavStyle::PillBar {
        p.segmented_bar_frame()
            .show(&mut nav_ui, |ui| draw_tabs(ui, &mut clicked_tab));
    } else {
        draw_tabs(&mut nav_ui, &mut clicked_tab);
    }
    if let Some(tab) = clicked_tab {
        app.select_tab(tab);
    }

    // Top-right locale picker, settings, and window controls
    let ctrl_rect = Rect::from_min_max(
        pos2(header_rect.right() - 220.0, header_rect.top()),
        header_rect.max,
    );
    let mut ctrl_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ctrl_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    ctrl_ui.spacing_mut().item_spacing.x = 6.0;
    if icon_button(
        &mut ctrl_ui,
        icons::CLOSE,
        tokens::ICON_SM,
        p.text_secondary,
        p,
    )
    .clicked()
    {
        app.emit(Message::CloseWindow);
    }
    let max_glyph = if app.is_maximized {
        icons::RESTORE
    } else {
        icons::MAXIMIZE
    };
    if icon_button(
        &mut ctrl_ui,
        max_glyph,
        tokens::ICON_SM,
        p.text_secondary,
        p,
    )
    .clicked()
    {
        let next = !ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        app.is_maximized = next;
        ctx.send_viewport_cmd(ViewportCommand::Maximized(next));
    }
    if icon_button(
        &mut ctrl_ui,
        icons::MINIMIZE,
        tokens::ICON_SM,
        p.text_secondary,
        p,
    )
    .clicked()
    {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    if icon_button(
        &mut ctrl_ui,
        icons::GEAR,
        tokens::ICON_SM,
        p.text_secondary,
        p,
    )
    .clicked()
    {
        app.show_settings = true;
    }
    egui::ComboBox::from_id_salt("locale_picker")
        .width(64.0)
        .selected_text(
            RichText::new(app.prefs.locale.tag())
                .size(tokens::FONT_CAPTION)
                .color(p.text_primary),
        )
        .show_ui(&mut ctrl_ui, |ui| {
            for loc in ClientLocale::ALL {
                if ui
                    .selectable_label(app.prefs.locale == *loc, loc.tag())
                    .clicked()
                {
                    app.emit(Message::SelectLocale(*loc));
                }
            }
        });
}

pub fn footer(app: &mut OctoApp, shell_ui: &mut Ui, p: Palette) {
    let is_forever = app.prefs.client_branch == ClientBranch::Forever116;

    let (footer_rect, _) = shell_ui.allocate_exact_size(
        Vec2::new(shell_ui.available_width(), tokens::FOOTER_HEIGHT),
        Sense::hover(),
    );
    let mut footer_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(footer_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );

    // Left: auth + status / progress bar
    footer_ui.vertical(|ui| {
        ui.set_max_width((footer_rect.width() - 380.0).max(200.0));
        ui.spacing_mut().item_spacing.y = 3.0;
        if let Some(frac) = app.progress {
            ui.add(
                egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                    .fill(p.accent)
                    .desired_height(6.0),
            );
            ui.label(
                RichText::new(&app.status_line)
                    .size(tokens::FONT_MICRO)
                    .color(p.text_secondary),
            );
        } else {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if app.auth_state.is_signed_in() {
                    let label = if app.auth_state.eligible {
                        "Signed in (Priority login)"
                    } else {
                        "Signed in (Standard login)"
                    };
                    accent_label(ui, label, tokens::FONT_BODY, p);
                    if ghost_button(ui, "Sign out", p.text_muted, p).clicked() {
                        app.emit(Message::SignOutPriority);
                    }
                } else {
                    let resp = ui.horizontal(|ui| {
                        ui.label(icon_text(
                            icons::LINK_EXTERNAL,
                            tokens::ICON_SM,
                            p.accent_fg,
                        ));
                        accent_label(ui, "Sign in for priority login", tokens::FONT_BODY, p)
                    });
                    if resp.response.interact(Sense::click()).clicked()
                        || resp.inner.interact(Sense::click()).clicked()
                    {
                        app.emit(Message::SignInPriority);
                    }
                }
            });
            ui.label(
                RichText::new(&app.status_line)
                    .size(tokens::FONT_MICRO)
                    .color(p.text_secondary),
            );
        }
    });

    // Right: branch switcher + Verify/Cancel + Play/Install
    let right_rect = Rect::from_min_max(
        pos2(footer_rect.right() - 370.0, footer_rect.top()),
        footer_rect.max,
    );
    let mut right_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    right_ui.spacing_mut().item_spacing.x = tokens::SPACE_MD;

    let active_dir = if is_forever {
        &app.prefs.forever_dir
    } else {
        &app.prefs.client_dir
    };
    let primary_label = if active_dir.is_none() {
        "Install"
    } else {
        "Play"
    };
    if primary_cta_button(
        &mut right_ui,
        primary_label,
        p,
        !app.busy && !app.game_running,
    )
    .clicked()
    {
        app.emit(Message::LaunchGame);
    }

    if app.busy {
        if outlined_button(&mut right_ui, "Cancel", p, true).clicked() {
            app.emit(Message::CancelVerify);
        }
    } else if outlined_button(&mut right_ui, "Verify", p, !app.game_running).clicked() {
        app.emit(Message::StartVerify);
    }

    if SERVER.features.forever {
        let enabled = !app.busy && !app.game_running;
        let draw_branch = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.x = if p.has_background {
                tokens::SPACE_SM
            } else {
                3.0
            };
            if branch_tab_button(
                ui,
                "Forever",
                app.prefs.client_branch == ClientBranch::Forever116,
                p,
                enabled,
            ) {
                app.emit(Message::SelectClientBranch(ClientBranch::Forever116));
            }
            if branch_tab_button(
                ui,
                "1.12",
                app.prefs.client_branch == ClientBranch::Classic112,
                p,
                enabled,
            ) {
                app.emit(Message::SelectClientBranch(ClientBranch::Classic112));
            }
        };
        if p.nav_style == crate::config::theme::NavStyle::PillBar {
            p.segmented_bar_frame().show(&mut right_ui, |ui| {
                ui.horizontal(|ui| draw_branch(ui));
            });
        } else {
            draw_branch(&mut right_ui);
        }
    }
}

pub fn draw_resize_handles(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let e = tokens::RESIZE_EDGE;
    let zones = [
        (
            Rect::from_min_max(rect.min, pos2(rect.left() + e, rect.top() + e)),
            ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            Rect::from_min_max(
                pos2(rect.right() - e, rect.top()),
                pos2(rect.right(), rect.top() + e),
            ),
            ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            Rect::from_min_max(
                pos2(rect.left(), rect.bottom() - e),
                pos2(rect.left() + e, rect.bottom()),
            ),
            ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            Rect::from_min_max(pos2(rect.right() - e, rect.bottom() - e), rect.max),
            ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            Rect::from_min_max(
                pos2(rect.left() + e, rect.top()),
                pos2(rect.right() - e, rect.top() + e),
            ),
            ResizeDirection::North,
            egui::CursorIcon::ResizeNorth,
        ),
        (
            Rect::from_min_max(
                pos2(rect.left() + e, rect.bottom() - e),
                pos2(rect.right() - e, rect.bottom()),
            ),
            ResizeDirection::South,
            egui::CursorIcon::ResizeSouth,
        ),
        (
            Rect::from_min_max(
                pos2(rect.left(), rect.top() + e),
                pos2(rect.left() + e, rect.bottom() - e),
            ),
            ResizeDirection::West,
            egui::CursorIcon::ResizeWest,
        ),
        (
            Rect::from_min_max(
                pos2(rect.right() - e, rect.top() + e),
                pos2(rect.right(), rect.bottom() - e),
            ),
            ResizeDirection::East,
            egui::CursorIcon::ResizeEast,
        ),
    ];
    egui::Area::new(egui::Id::unique("resize_handles"))
        .fixed_pos(rect.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            for (i, (r, dir, cursor)) in zones.into_iter().enumerate() {
                let resp = ui.interact(r, egui::Id::unique(("resize_edge", i)), Sense::drag());
                if resp.hovered() || resp.dragged() {
                    ctx.set_cursor_icon(cursor);
                }
                if resp.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
                }
            }
        });
}
