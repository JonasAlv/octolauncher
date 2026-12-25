use egui::{Align, Color32, Layout, RichText, ScrollArea};

use crate::config::ServerKind;
use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::{self, Palette, icons};
use crate::ui::widgets::{
    ghost_icon_button, outlined_button, pill_tab_button, subtle_rule, toggle_switch,
};

pub fn ui(app: &mut OctoApp, ctx: &egui::Context, p: Palette) {
    let rect = ctx.content_rect();
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Area::new(egui::Id::unique("settings_backdrop"))
        .fixed_pos(rect.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(rect, egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 165),
            );
            if resp.clicked() {
                close = true;
            }
        });

    let modal_resp = egui::Window::new("Settings")
        .id(egui::Id::unique("settings_modal"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(egui::Vec2::new(520.0, 520.0))
        .frame(p.modal_frame().inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Settings")
                        .font(p.display_font_id(theme::FONT_MODAL_TITLE))
                        .color(p.heading_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_icon_button(ui, icons::CLOSE, theme::ICON_SM, p.text_secondary, p)
                        .clicked()
                    {
                        app.show_settings = false;
                    }
                });
            });
            ui.add_space(6.0);
            subtle_rule(ui, p);
            ui.add_space(8.0);

            ScrollArea::vertical()
                .id_salt("settings_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let is_forever =
                        app.prefs.client_branch == crate::config::ClientBranch::Forever116;
                    let active_dir = if is_forever {
                        app.prefs.forever_dir.as_deref()
                    } else {
                        app.prefs.client_dir.as_deref()
                    };
                    let dir_label = if is_forever {
                        "Forever Directory"
                    } else {
                        "Client Directory"
                    };
                    row_label(
                        ui,
                        dir_label,
                        active_dir.unwrap_or("Not selected"),
                        p,
                        |ui| {
                            if outlined_button(ui, "Open", p, active_dir.is_some()).clicked() {
                                app.emit(Message::OpenClientFolder);
                            }
                            if outlined_button(ui, "Browse...", p, true).clicked() {
                                app.emit(Message::PickClientDir);
                            }
                        },
                    );
                    subtle_rule(ui, p);

                    if is_forever {
                        row_label(
                            ui,
                            "Import Battle.net Install",
                            "Hardlinks Data/ (0 extra bytes) and installs the Forever piece.",
                            p,
                            |ui| {
                                if outlined_button(ui, "Import...", p, !app.busy).clicked() {
                                    app.emit(Message::PickBnetForever);
                                }
                            },
                        );
                        subtle_rule(ui, p);
                    }

                    row_label(
                        ui,
                        "Server Realm",
                        "Choose Live or Test server endpoint.",
                        p,
                        |ui| {
                            p.segmented_bar_frame().show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for (label, s) in
                                        [("PTR", ServerKind::Ptr), ("Live", ServerKind::Live)]
                                    {
                                        if pill_tab_button(
                                            ui,
                                            label,
                                            app.prefs.server == s,
                                            p,
                                            [10.0, 4.0],
                                        ) {
                                            app.prefs.server = s;
                                            app.persist();
                                        }
                                    }
                                });
                            });
                        },
                    );
                    subtle_rule(ui, p);

                    #[cfg(target_os = "linux")]
                    {
                        let has_umu = crate::platform::has_umu_run();
                        let has_cachy_wine = crate::platform::has_wine_cachyos();
                        let has_wine = crate::platform::has_system_wine();

                        let mut options: Vec<String> = Vec::new();
                        if has_umu {
                            options.push("Auto (UMU GE-Proton)".to_string());
                        }
                        for pv in &app.proton_versions {
                            options.push(pv.name.clone());
                        }
                        if has_cachy_wine {
                            options.push("wine-cachyOS".to_string());
                        }
                        if has_wine {
                            options.push("System Wine".to_string());
                        }

                        let selected_label = if !app.prefs.use_proton {
                            if app.prefs.proton_path.as_deref()
                                == Some(crate::platform::WINE_CACHYOS_BIN)
                            {
                                "wine-cachyOS".to_string()
                            } else {
                                "System Wine".to_string()
                            }
                        } else if let Some(saved_path) = app.prefs.proton_path.as_deref() {
                            app.proton_versions
                                .iter()
                                .find(|pv| pv.path.to_string_lossy() == saved_path)
                                .map(|pv| pv.name.clone())
                                .unwrap_or_else(|| {
                                    std::path::Path::new(saved_path)
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| saved_path.to_string())
                                })
                        } else if has_umu {
                            "Auto (UMU GE-Proton)".to_string()
                        } else if let Some(first) = app.proton_versions.first() {
                            first.name.clone()
                        } else {
                            "System Wine".to_string()
                        };

                        row_label(
                            ui,
                            "Wine / Proton Runner",
                            "Defaults to umu-run, then Proton, then plain Wine.",
                            p,
                            |ui| {
                                egui::ComboBox::from_id_salt("proton_picker")
                                    .width(185.0)
                                    .selected_text(&selected_label)
                                    .show_ui(ui, |ui| {
                                        for label in &options {
                                            if ui
                                                .selectable_label(selected_label == *label, label)
                                                .clicked()
                                            {
                                                app.emit(Message::SelectProton(label.clone()));
                                            }
                                        }
                                    });
                            },
                        );
                        subtle_rule(ui, p);

                        toggle_setting(
                            ui,
                            "Proton Wayland",
                            "Enable native Wayland driver when supported.",
                            app.prefs.proton_wayland,
                            p,
                            |v| {
                                app.prefs.proton_wayland = v;
                                app.persist();
                            },
                        );
                        subtle_rule(ui, p);

                        toggle_setting(
                            ui,
                            "Proton WoW64",
                            "Use experimental 64-bit WoW64 mode.",
                            app.prefs.proton_wow64,
                            p,
                            |v| {
                                app.prefs.proton_wow64 = v;
                                app.persist();
                            },
                        );
                        subtle_rule(ui, p);
                    }

                    toggle_setting(
                        ui,
                        "Clean WDB Cache",
                        "Clear WDB folder before launching.",
                        app.prefs.clean_wdb,
                        p,
                        |v| {
                            app.prefs.clean_wdb = v;
                            app.persist();
                        },
                    );
                    subtle_rule(ui, p);

                    toggle_setting(
                        ui,
                        "Minimize to Tray on Play",
                        "Hide launcher to system tray while game runs.",
                        app.prefs.minimize_to_tray_on_play,
                        p,
                        |v| {
                            app.prefs.minimize_to_tray_on_play = v;
                            if v {
                                app.prefs.exit_on_launch = false;
                            }
                            app.persist();
                        },
                    );
                    subtle_rule(ui, p);

                    toggle_setting(
                        ui,
                        "Exit on Launch",
                        "Close launcher immediately after starting WoW.",
                        app.prefs.exit_on_launch,
                        p,
                        |v| {
                            app.prefs.exit_on_launch = v;
                            if v {
                                app.prefs.minimize_to_tray_on_play = false;
                            }
                            app.persist();
                        },
                    );
                    subtle_rule(ui, p);

                    toggle_setting(
                        ui,
                        "BitTorrent Downloads",
                        "Use P2P torrent download for client updates.",
                        app.prefs.use_torrent_download,
                        p,
                        |v| {
                            app.prefs.use_torrent_download = v;
                            app.persist();
                        },
                    );
                    subtle_rule(ui, p);

                    toggle_setting(
                        ui,
                        "Share Downloads (Seeding)",
                        "Seed client files to help other players.",
                        app.prefs.share_downloads,
                        p,
                        |v| app.emit(Message::ToggleShareDownloads(v)),
                    );
                    subtle_rule(ui, p);

                    row_label(
                        ui,
                        "Launch Arguments",
                        "Extra flags passed to WoW.exe.",
                        p,
                        |ui| {
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut app.prefs.launch_args)
                                        .hint_text("-windowed")
                                        .desired_width(180.0),
                                )
                                .changed()
                            {
                                app.persist();
                            }
                        },
                    );
                    subtle_rule(ui, p);

                    row_label(
                        ui,
                        "Desktop Shortcut",
                        "Install or remove application launcher entry.",
                        p,
                        |ui| {
                            let label = if app.desktop_entry_installed {
                                "Remove Shortcut"
                            } else {
                                "Add Shortcut"
                            };
                            if outlined_button(ui, label, p, true).clicked() {
                                app.emit(Message::ToggleDesktopEntry);
                            }
                        },
                    );
                    subtle_rule(ui, p);

                    row_label(
                        ui,
                        "Updates & Diagnostics",
                        "Check for launcher updates or open the log file.",
                        p,
                        |ui| {
                            if outlined_button(ui, "Open Log", p, true).clicked() {
                                app.emit(Message::OpenLogFile);
                            }
                            if outlined_button(ui, "Check Update", p, !app.busy).clicked() {
                                app.emit(Message::CheckLauncherUpdate);
                            }
                        },
                    );
                });
        });
    if let Some(ir) = modal_resp {
        crate::ui::widgets::draw_forged_frame(
            &ctx.layer_painter(ir.response.layer_id),
            ir.response.rect,
            theme::FORGED_OUTER,
            theme::FORGED_INNER_GOLD,
            true,
            false,
        );
        if !egui::Popup::is_any_open(ctx) {
            ctx.move_to_top(ir.response.layer_id);
        }
    }
    if close {
        app.show_settings = false;
    }
}

fn row_label(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    p: Palette,
    control: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(4, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(260.0);
                    ui.label(RichText::new(title).size(13.0).color(p.text_primary));
                    ui.label(RichText::new(desc).size(12.0).color(p.text_secondary));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), control);
            });
        });
}

fn toggle_setting(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    value: bool,
    p: Palette,
    on_toggle: impl FnOnce(bool),
) {
    let mut val = value;
    row_label(ui, title, desc, p, |ui| {
        if toggle_switch(ui, &mut val, p).changed() {
            on_toggle(val);
        }
    });
}
