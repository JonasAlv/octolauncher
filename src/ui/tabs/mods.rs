use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};

use crate::config::SERVER;
use crate::ui::app::{Message, ModsTab, OctoApp};
use crate::ui::theme::{self, Palette, icons};
use crate::ui::widgets::{
    accent_label, accent_link, ghost_button, ghost_icon_button, icon_text, input_row,
    outlined_button, sub_tabs_bar, subtle_rule, toggle_row, toggle_switch,
};

pub fn ui(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    let size = ui.available_size();
    ui.allocate_ui(size, |ui| {
        let frame_resp = p.panel_frame().show(ui, |ui| {
            ui.set_min_size(size - Vec2::splat(2.0));
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("mods_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if let Some(idx) = sub_tabs_bar(
                                    ui,
                                    &[
                                        ("Mods", app.mods_tab == ModsTab::Mods),
                                        ("HD Mods", app.mods_tab == ModsTab::HdPacks),
                                        ("Tweaks", app.mods_tab == ModsTab::Tweaks),
                                    ],
                                    p,
                                ) {
                                    let tab = match idx {
                                        0 => ModsTab::Mods,
                                        1 => ModsTab::HdPacks,
                                        _ => ModsTab::Tweaks,
                                    };
                                    app.mods_tab = tab;
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    match app.mods_tab {
                                        ModsTab::HdPacks => {
                                            if ghost_icon_button(
                                                ui,
                                                icons::REFRESH,
                                                theme::ICON_SM,
                                                p.text_secondary,
                                                p,
                                            )
                                            .clicked()
                                            {
                                                app.emit(Message::ReloadCatalogs);
                                            }
                                            if ghost_button(ui, "README", p.accent_fg, p).clicked()
                                            {
                                                app.emit(Message::OpenUrl(
                                                    SERVER.endpoints.hd_readme_url.clone(),
                                                ));
                                            }
                                            if ghost_button(ui, "Files", p.text_secondary, p)
                                                .clicked()
                                            {
                                                app.emit(Message::OpenUrl(
                                                    SERVER.endpoints.hd_index_url.clone(),
                                                ));
                                            }
                                            if ghost_button(ui, "Configure Packs", p.accent_fg, p)
                                                .clicked()
                                            {
                                                app.show_hd_pack_config = true;
                                                app.refresh_mod_disk_state();
                                            }
                                        }
                                        ModsTab::Mods => {
                                            if ghost_icon_button(
                                                ui,
                                                icons::REFRESH,
                                                theme::ICON_SM,
                                                p.text_secondary,
                                                p,
                                            )
                                            .clicked()
                                            {
                                                app.emit(Message::ReloadCatalogs);
                                            }
                                            if ghost_button(ui, "Add DLL...", p.text_secondary, p)
                                                .clicked()
                                            {
                                                app.emit(Message::PickCustomDll);
                                            }
                                            if ghost_button(ui, "Load Order", p.accent_fg, p)
                                                .clicked()
                                            {
                                                if let Some(dir) = app.prefs.client_dir.as_deref() {
                                                    app.dll_order =
                                                        crate::core::mods::list_dlls_txt(
                                                            std::path::Path::new(dir),
                                                        );
                                                    app.dll_order_inputs =
                                                        (1..=app.dll_order.len())
                                                            .map(|n| n.to_string())
                                                            .collect();
                                                }
                                                app.dll_order_note = None;
                                                app.show_dll_order = true;
                                            }
                                            if accent_link(
                                                ui,
                                                Some(icons::ADD),
                                                "Add custom mod",
                                                theme::FONT_CAPTION,
                                                p,
                                            )
                                            .clicked()
                                            {
                                                app.show_custom_mod = !app.show_custom_mod;
                                            }
                                        }
                                        ModsTab::Tweaks => {}
                                    }
                                });
                            });

                            ui.add_space(theme::SPACE_MD);

                            match app.mods_tab {
                                ModsTab::HdPacks => hd_packs_ui(app, ui, p),
                                ModsTab::Tweaks => tweaks_ui(app, ui, p),
                                ModsTab::Mods => mods_list(app, ui, p),
                            }
                        });
                });
        });
        crate::ui::widgets::draw_forged_frame(
            ui.painter(),
            frame_resp.response.rect,
            theme::FORGED_OUTER,
            theme::FORGED_INNER_BRONZE,
            true,
            false,
        );
    });
}

fn mods_list(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    if app.show_custom_mod {
        subtle_rule(ui, p);
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(0, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.custom_mod_name)
                            .hint_text("Mod name")
                            .desired_width(140.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.custom_mod_dll)
                            .hint_text("mod.dll")
                            .desired_width(140.0),
                    );
                    let url_w = (ui.available_width() - 120.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.custom_mod_url)
                            .hint_text("Direct DLL URL (https://...)")
                            .desired_width(url_w),
                    );
                    if outlined_button(ui, "Save", p, true).clicked() {
                        app.emit(Message::SubmitCustomMod);
                    }
                });
            });
        ui.add_space(theme::SPACE_SM);
    }

    let catalog = app.mods_catalog.clone();
    subtle_rule(ui, p);
    for (idx, m) in catalog.iter().enumerate() {
        if idx > 0 {
            subtle_rule(ui, p);
        }
        let enabled = if m.id == "vanillaLoader" {
            app.prefs
                .mods
                .get(&m.id)
                .map_or(app.prefs.use_vanillaloader, |s| s.enabled)
        } else if m.id == "vanillaFixes" && app.prefs.use_vanillaloader {
            false
        } else {
            app.prefs
                .mods
                .get(&m.id)
                .map(|s| s.enabled)
                .unwrap_or_else(|| {
                    (m.id == "vanillaFixes" && app.has_vanilla_fixes)
                        || m.dll_name.as_deref().is_some_and(|dll| {
                            app.custom_dlls.iter().any(|d| d.eq_ignore_ascii_case(dll))
                        })
                })
        };
        let display_version = app
            .mod_releases
            .get(&m.id)
            .map_or(m.version.as_str(), |(v, _)| v.as_str());
        let installed_version = app
            .prefs
            .mods
            .get(&m.id)
            .and_then(|s| s.installed_version.as_deref());
        fn norm_ver(v: &str) -> &str {
            v.trim().trim_start_matches(['v', 'V'])
        }
        let has_update = enabled
            && !display_version.is_empty()
            && !display_version.eq_ignore_ascii_case("latest")
            && installed_version
                .is_none_or(|iv| !norm_ver(iv).eq_ignore_ascii_case(norm_ver(display_version)));
        let mut val = enabled;

        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if enabled {
                            accent_label(ui, &m.name, theme::FONT_HEADING, p);
                        } else {
                            ui.label(
                                RichText::new(&m.name)
                                    .size(theme::FONT_HEADING)
                                    .color(p.text_primary),
                            );
                        }
                        if has_update {
                            let label = match installed_version {
                                Some(iv) if !iv.is_empty() => format!("{iv} -> {display_version}"),
                                _ => display_version.to_string(),
                            };
                            ui.label(
                                RichText::new(label)
                                    .font(p.mono_font_id(theme::FONT_CAPTION))
                                    .color(p.accent_fg),
                            );
                        } else {
                            ui.label(
                                RichText::new(display_version)
                                    .font(p.mono_font_id(theme::FONT_CAPTION))
                                    .color(p.text_muted),
                            );
                        }
                        if m.recommended {
                            ui.label(icon_text(icons::STAR, theme::ICON_XS, p.accent_fg));
                        }
                        if !m.repo_url.is_empty()
                            && ghost_icon_button(
                                ui,
                                icons::GIT_FORK,
                                theme::ICON_SM,
                                p.text_muted,
                                p,
                            )
                            .clicked()
                        {
                            app.emit(Message::OpenUrl(m.repo_url.clone()));
                        }
                        if m.is_custom {
                            ui.label(
                                RichText::new("Custom")
                                    .size(theme::FONT_CAPTION)
                                    .color(p.accent_fg),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if toggle_switch(ui, &mut val, p).changed() {
                                app.emit(Message::ToggleMod(m.id.clone(), val));
                            }
                            if has_update
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Update")
                                                .size(theme::FONT_CAPTION)
                                                .color(p.accent_fg),
                                        )
                                        .fill(p.card)
                                        .stroke(egui::Stroke::new(1.0, p.accent)),
                                    )
                                    .clicked()
                            {
                                app.emit(Message::ToggleMod(m.id.clone(), true));
                            }
                        });
                    });
                    crate::ui::widgets::wrapped_description(ui, &m.description, p);
                });
            });
    }
    subtle_rule(ui, p);

    ui.add_space(theme::SPACE_SM);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(icon_text(icons::STAR, theme::ICON_XS, p.accent_fg));
        ui.label(
            RichText::new("Recommended")
                .size(theme::FONT_CAPTION)
                .color(p.text_muted),
        );
    });
}

fn hd_packs_ui(app: &OctoApp, ui: &mut Ui, p: Palette) {
    subtle_rule(ui, p);
    for (idx, pack) in app.hd_packs_catalog.iter().enumerate() {
        if idx > 0 {
            subtle_rule(ui, p);
        }
        let installed = app.hd_disk_state.is_pack_installed(pack);
        let on_disk = app.hd_disk_state.is_pack_on_disk(pack);
        let pack_version = app.hd_release.as_deref().unwrap_or(pack.version.as_str());
        let mut val = installed;

        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if installed {
                            accent_label(ui, &pack.name, theme::FONT_HEADING, p);
                        } else {
                            ui.label(
                                RichText::new(&pack.name)
                                    .size(theme::FONT_HEADING)
                                    .color(p.text_primary),
                            );
                        }
                        ui.label(
                            RichText::new(format!("{} · {}", pack_version, pack.size_label))
                                .font(p.mono_font_id(theme::FONT_CAPTION))
                                .color(p.text_muted),
                        );
                        if pack.recommended {
                            ui.label(icon_text(icons::STAR, theme::ICON_XS, p.accent_fg));
                        }
                        if pack.is_custom {
                            ui.label(
                                RichText::new("Custom")
                                    .size(theme::FONT_CAPTION)
                                    .color(p.accent_fg),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if toggle_switch(ui, &mut val, p).changed() {
                                app.emit(Message::ToggleHdPack(pack.id.clone(), val));
                            }
                            if on_disk
                                && ghost_icon_button(ui, icons::TRASH, theme::ICON_SM, p.danger, p)
                                    .clicked()
                            {
                                app.emit(Message::DeleteHdPack(pack.id.clone()));
                            }
                        });
                    });
                    crate::ui::widgets::wrapped_description(ui, &pack.description, p);
                });
            });
    }
    subtle_rule(ui, p);

    ui.add_space(theme::SPACE_SM);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        accent_label(ui, "OctoWoW HD Core", theme::FONT_CAPTION, p);
        ui.label(
            RichText::new(
                " installs character & creature models; optional packs stack on top. Toggle HDSwitch from the Mods tab.",
            )
            .size(theme::FONT_CAPTION)
            .color(p.text_muted),
        );
    });
}

fn tweaks_ui(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    subtle_rule(ui, p);
    if let Some(v) = toggle_row(
        ui,
        "Always auto-loot",
        "Reverses auto-loot behavior to always auto-loot.",
        app.prefs.config.always_auto_loot,
        false,
        p,
    ) {
        app.prefs.config.always_auto_loot = v;
        app.persist();
    }
    subtle_rule(ui, p);
    if let Some(v) = toggle_row(
        ui,
        "Updated Raid Visuals",
        "Optional ~9 MB download for clearer raid boss ground markers.",
        app.prefs.config.raid_visuals,
        false,
        p,
    ) {
        app.emit(Message::ToggleRaidVisuals(v));
    }
    subtle_rule(ui, p);
    if let Some(v) = toggle_row(
        ui,
        "Large Address Aware",
        "Allows the game to use more than 2GB of memory.",
        app.prefs.config.large_address,
        true,
        p,
    ) {
        app.prefs.config.large_address = v;
        app.persist();
    }
    subtle_rule(ui, p);
    if input_row(
        ui,
        "Nameplate range",
        "Visible nameplate distance. [Vanilla: 20] [Classic: 41]",
        &mut app.nameplate_input,
        false,
        p,
    ) && let Ok(v) = app.nameplate_input.trim().parse::<f32>()
    {
        app.prefs.config.nameplate_range = v.clamp(10.0, 100.0);
        app.persist();
    }
    subtle_rule(ui, p);
    if input_row(
        ui,
        "Field of View",
        "Recommended for widescreen. [Vanilla: 90] [Tweaks: 110]",
        &mut app.fov_input,
        false,
        p,
    ) && let Ok(v) = app.fov_input.trim().parse::<f32>()
    {
        app.prefs.config.field_of_view = v.clamp(50.0, 140.0);
        app.persist();
    }
    subtle_rule(ui, p);
    if input_row(
        ui,
        "Render distance",
        "Maximum render distance. [Vanilla: 777] [Tweaks: 1500]",
        &mut app.far_clip_input,
        true,
        p,
    ) && let Ok(v) = app.far_clip_input.trim().parse::<f32>()
    {
        app.prefs.config.far_clip = v.clamp(177.0, 2000.0);
        app.persist();
    }
    subtle_rule(ui, p);
    if input_row(
        ui,
        "Ground clutter distance",
        "Ground clutter render distance. [Vanilla: 70] [Tweaks: 300]",
        &mut app.frill_input,
        false,
        p,
    ) && let Ok(v) = app.frill_input.trim().parse::<f32>()
    {
        app.prefs.config.frill_distance = v.clamp(30.0, 400.0);
        app.persist();
    }
    subtle_rule(ui, p);
    if input_row(
        ui,
        "Camera distance",
        "Maximum camera zoom-out distance. [Vanilla: 50] [Max: 100]",
        &mut app.camera_input,
        false,
        p,
    ) && let Ok(v) = app.camera_input.trim().parse::<f32>()
    {
        app.prefs.config.camera_distance = v.clamp(10.0, 100.0);
        app.persist();
    }
    subtle_rule(ui, p);
    if let Some(v) = toggle_row(
        ui,
        "Background sounds",
        "Allows game sounds to play while the game is minimized.",
        app.prefs.config.sound_in_background,
        true,
        p,
    ) {
        app.prefs.config.sound_in_background = v;
        app.persist();
    }
    subtle_rule(ui, p);

    ui.add_space(theme::SPACE_SM);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(icon_text(icons::STAR, theme::ICON_XS, p.accent_fg));
        ui.label(
            RichText::new("Recommended default.")
                .size(theme::FONT_CAPTION)
                .color(p.text_muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if outlined_button(ui, "Reset Defaults", p, true).clicked() {
                app.prefs.config = Default::default();
                app.fov_input = app.prefs.config.field_of_view.to_string();
                app.far_clip_input = app.prefs.config.far_clip.to_string();
                app.frill_input = app.prefs.config.frill_distance.to_string();
                app.camera_input = app.prefs.config.camera_distance.to_string();
                app.nameplate_input = app.prefs.config.nameplate_range.to_string();
                app.persist();
                app.status_line = "Tweaks reset to defaults.".to_string();
            }
        });
    });
}
