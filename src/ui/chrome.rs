use egui::viewport::ResizeDirection;
use egui::{Align, Layout, Rect, RichText, Sense, Ui, Vec2, ViewportCommand, pos2};

use crate::config::{ClientBranch, ClientLocale, SERVER};
use crate::ui::app::{Message, OctoApp, Tab};
use crate::ui::theme::{self, Palette, icons};
use crate::ui::widgets::{
    accent_label, accent_link, branch_tab_button, ghost_button, icon_button, nav_tab_button,
    outlined_button, primary_cta_button,
};

pub fn header(
    app: &mut OctoApp,
    shell_ui: &mut Ui,
    full_rect: Rect,
    ctx: &egui::Context,
    p: Palette,
) {
    let is_forever = app.prefs.client_branch == ClientBranch::Forever116;

    let (header_rect, _) = shell_ui.allocate_exact_size(
        Vec2::new(shell_ui.available_width(), theme::HEADER_HEIGHT),
        Sense::hover(),
    );
    let e = theme::RESIZE_EDGE;
    let drag_rect = Rect::from_min_max(
        pos2(full_rect.left() + e, full_rect.top() + e),
        pos2(full_rect.right() - e, header_rect.bottom()),
    );

    if let Some(os_max) = ctx.input(|i| i.viewport().maximized) {
        app.is_maximized = os_max;
    }

    let mut tabs_list = vec![("News", Tab::News)];
    if !is_forever {
        tabs_list.push(("Addons", Tab::Addons));
        tabs_list.push(("Mods", Tab::Mods));
    }
    tabs_list.push(("Artworks", Tab::Artworks));

    if !tabs_list.iter().any(|(_, t)| *t == app.active_tab) {
        app.active_tab = Tab::News;
    }

    let nav_rect = Rect::from_min_max(
        header_rect.min,
        pos2(
            (header_rect.right() - 320.0).max(header_rect.left() + 120.0),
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
            ui.spacing_mut().item_spacing.x = theme::SPACE_MD;
            for (label, tab) in &tabs_list {
                if nav_tab_button(ui, label, app.active_tab == *tab, p) {
                    *clicked_tab = Some(*tab);
                }
            }
        });
    };
    draw_tabs(&mut nav_ui, &mut clicked_tab);
    if let Some(tab) = clicked_tab {
        app.select_tab(tab);
    }

    let win_ctrl_w = 104.0;
    let win_ctrl_h = 30.0;
    let win_ctrl_rect = Rect::from_min_max(
        pos2(full_rect.right() - win_ctrl_w - 2.0, full_rect.top() + 2.0),
        pos2(full_rect.right() - 2.0, full_rect.top() + win_ctrl_h + 2.0),
    );
    let mut win_ctrl_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(win_ctrl_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    win_ctrl_ui.spacing_mut().item_spacing.x = 6.0;
    if icon_button(
        &mut win_ctrl_ui,
        icons::CLOSE,
        theme::ICON_LG,
        p.text_primary,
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
        &mut win_ctrl_ui,
        max_glyph,
        theme::ICON_LG,
        p.text_primary,
        p,
    )
    .clicked()
    {
        let next = !ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        app.is_maximized = next;
        ctx.send_viewport_cmd(ViewportCommand::Maximized(next));
    }
    if icon_button(
        &mut win_ctrl_ui,
        icons::MINIMIZE,
        theme::ICON_LG,
        p.text_primary,
        p,
    )
    .clicked()
    {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }

    let ctrl_rect = Rect::from_min_max(
        pos2(header_rect.right() - 420.0, win_ctrl_rect.top()),
        pos2(win_ctrl_rect.left() - 6.0, win_ctrl_rect.bottom()),
    );
    let mut ctrl_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ctrl_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    ctrl_ui.spacing_mut().item_spacing.x = 6.0;
    if icon_button(&mut ctrl_ui, icons::GEAR, theme::ICON_LG, p.text_primary, p)
        .on_hover_text("Settings")
        .clicked()
    {
        app.show_settings = true;
    }
    if icon_button(
        &mut ctrl_ui,
        icons::GIT_FORK,
        theme::ICON_LG,
        p.text_primary,
        p,
    )
    .on_hover_text("GitHub")
    .clicked()
    {
        app.emit(Message::OpenUrl(format!(
            "https://github.com/{}",
            SERVER.github_repo
        )));
    }
    egui::ComboBox::from_id_salt("locale_picker")
        .width(64.0)
        .height(24.0)
        .selected_text(
            RichText::new(app.prefs.locale.tag())
                .size(theme::FONT_CAPTION)
                .color(p.text_primary),
        )
        .show_ui(&mut ctrl_ui, |ui| {
            for loc in ClientLocale::ALL {
                if ui
                    .selectable_label(app.prefs.locale == *loc, loc.tag())
                    .clicked()
                {
                    app.prefs.locale = *loc;
                    app.persist();
                }
            }
        });
    let current_ver = format!("v{}", env!("CARGO_PKG_VERSION"));
    if let Some(new_tag) = app.available_launcher_update.as_deref() {
        let new_ver = if new_tag.starts_with(['v', 'V']) {
            new_tag.to_string()
        } else {
            format!("v{new_tag}")
        };
        let btn = egui::Button::new(
            RichText::new("Update")
                .size(theme::FONT_CAPTION)
                .color(p.accent_fg),
        )
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0, p.card_border))
        .corner_radius(egui::CornerRadius::ZERO)
        .min_size(Vec2::new(0.0, 22.0));
        if ctrl_ui
            .add_enabled(!app.busy, btn)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            app.emit(Message::CheckLauncherUpdate);
        }
        ctrl_ui.label(
            RichText::new(format!("{current_ver} => {new_ver}"))
                .font(p.mono_font_id(theme::FONT_CAPTION))
                .color(p.accent_fg),
        );
    } else {
        ctrl_ui.label(
            RichText::new(current_ver)
                .font(p.mono_font_id(theme::FONT_CAPTION))
                .color(p.text_muted),
        );
    }

    let nav_used = nav_ui.min_rect();
    let win_ctrl_used = win_ctrl_ui.min_rect();
    let ctrl_used = ctrl_ui.min_rect();
    let on_empty_header = ctx.input(|i| {
        i.pointer.interact_pos().is_some_and(|pos| {
            drag_rect.contains(pos)
                && !nav_used.contains(pos)
                && !win_ctrl_used.contains(pos)
                && !ctrl_used.contains(pos)
        })
    });
    if on_empty_header && ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        release_compositor_grab(ctx);
    }
}

fn release_compositor_grab(ctx: &egui::Context) {
    #[cfg(target_os = "linux")]
    {
        ctx.set_cursor_icon(egui::CursorIcon::Default);
        ctx.input_mut(|i| {
            if let Some(pos) = i.pointer.interact_pos() {
                i.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: i.modifiers,
                });
            }
        });
        ctx.request_repaint();
    }
    #[cfg(not(target_os = "linux"))]
    let _ = ctx;
}

pub fn footer(app: &mut OctoApp, shell_ui: &mut Ui, p: Palette) {
    let is_forever = app.prefs.client_branch == ClientBranch::Forever116;

    let (footer_rect, _) = shell_ui.allocate_exact_size(
        Vec2::new(shell_ui.available_width(), theme::FOOTER_HEIGHT),
        Sense::hover(),
    );
    let mut footer_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(footer_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );

    footer_ui.vertical(|ui| {
        ui.set_max_width((footer_rect.width() - 440.0).max(200.0));
        ui.spacing_mut().item_spacing.y = 3.0;
        if let Some(frac) = app.progress {
            let clamped = frac.clamp(0.0, 1.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let bar_width = (ui.available_width() - 38.0).max(80.0);
                let (bar_rect, _) =
                    ui.allocate_exact_size(Vec2::new(bar_width, 8.0), egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(bar_rect, egui::CornerRadius::ZERO, theme::FORGED_GROOVE);
                if clamped > 0.0 {
                    let fill_rect = egui::Rect::from_min_max(
                        bar_rect.min + Vec2::splat(1.0),
                        egui::pos2(
                            (bar_rect.left() + 1.0 + (bar_rect.width() - 2.0) * clamped)
                                .min(bar_rect.right() - 1.0),
                            bar_rect.bottom() - 1.0,
                        ),
                    );
                    let mut mesh = egui::Mesh::default();
                    mesh.colored_vertex(fill_rect.left_top(), theme::FORGED_INNER_BRIGHT);
                    mesh.colored_vertex(fill_rect.right_top(), theme::FORGED_INNER_BRIGHT);
                    mesh.colored_vertex(fill_rect.right_bottom(), theme::CTA_BRONZE_MID);
                    mesh.colored_vertex(fill_rect.left_bottom(), theme::CTA_BRONZE_MID);
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    painter.add(mesh);
                }
                painter.rect_stroke(
                    bar_rect,
                    egui::CornerRadius::ZERO,
                    egui::Stroke::new(1.0, theme::FORGED_OUTER_SUBTLE),
                    egui::StrokeKind::Inside,
                );
                ui.label(
                    RichText::new(format!("{:.0}%", clamped * 100.0))
                        .size(theme::FONT_MICRO)
                        .color(p.accent_fg),
                );
            });
            ui.add(
                egui::Label::new(
                    RichText::new(sanitize_status(&app.status_line))
                        .size(theme::FONT_MICRO)
                        .color(p.text_primary),
                )
                .truncate(),
            );
            if let Some(summary) = format_active_files(&app.active_download_lines) {
                ui.add(
                    egui::Label::new(
                        RichText::new(sanitize_status(&summary))
                            .size(theme::FONT_MICRO)
                            .color(p.text_secondary),
                    )
                    .truncate(),
                );
            }
        } else {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if app.auth_state.is_signed_in() {
                    let label = if app.auth_state.eligible {
                        "Signed in (Priority login)"
                    } else {
                        "Signed in (Standard login)"
                    };
                    accent_label(ui, label, theme::FONT_BODY, p);
                    if ghost_button(ui, "Sign out", p.text_muted, p).clicked() {
                        app.emit(Message::SignOutPriority);
                    }
                } else if accent_link(
                    ui,
                    Some(icons::LINK_EXTERNAL),
                    "Sign in for priority login",
                    theme::FONT_BODY,
                    p,
                )
                .clicked()
                {
                    app.emit(Message::SignInPriority);
                }
            });
            ui.add(
                egui::Label::new(
                    RichText::new(sanitize_status(&app.status_line))
                        .size(theme::FONT_MICRO)
                        .color(p.text_secondary),
                )
                .truncate(),
            );
        }
    });

    let right_rect = Rect::from_min_max(
        pos2(footer_rect.right() - 430.0, footer_rect.top()),
        footer_rect.max,
    );
    let mut right_ui = shell_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    right_ui.spacing_mut().item_spacing.x = theme::SPACE_MD;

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
            ui.spacing_mut().item_spacing.x = theme::SPACE_SM;
            if branch_tab_button(
                ui,
                "Forever (BETA)",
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
        draw_branch(&mut right_ui);
    }
}

pub fn draw_resize_handles(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let e = theme::RESIZE_EDGE;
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
                pos2(rect.right() - e, rect.top() + 36.0),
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
                let resp = ui
                    .interact(r, egui::Id::unique(("resize_edge", i)), Sense::drag())
                    .on_hover_cursor(cursor);
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
                    release_compositor_grab(ctx);
                }
            }
        });
}

fn format_active_files(lines: &[String]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }
    if lines.len() == 1 {
        return Some(lines[0].clone());
    }
    let names: Vec<&str> = lines
        .iter()
        .take(2)
        .map(|l| l.rsplit(['/', '\\']).next().unwrap_or(l.as_str()))
        .collect();
    let extra = lines.len().saturating_sub(2);
    if extra > 0 {
        Some(format!("{} (+{extra} more)", names.join(", ")))
    } else {
        Some(names.join(", "))
    }
}

fn sanitize_status(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(140));
    let mut prev_ws = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    if out.chars().count() > 140 {
        let mut s: String = out.chars().take(139).collect();
        s.push('…');
        s
    } else {
        out
    }
}
