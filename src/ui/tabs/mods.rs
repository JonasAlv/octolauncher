mod hd_packs;

use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};

use crate::config::SERVER;
use crate::ui::app::{Message, ModsTab, OctoApp};
use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;
use crate::ui::widgets::{
    accent_label, ghost_button, ghost_icon_button, icon_text, outlined_button, primary_cta_button,
    sub_tabs_bar, subtle_rule, toggle_switch,
};

pub fn ui(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    let size = ui.available_size();
    ui.allocate_ui(size, |ui| {
        p.panel_frame().show(ui, |ui| {
            ui.set_min_size(size - Vec2::splat(2.0));
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("mods_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // Top bar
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
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    match app.mods_tab {
                                        ModsTab::HdPacks => {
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
                                            if ghost_icon_button(
                                                ui,
                                                icons::REFRESH,
                                                tokens::ICON_SM,
                                                p.text_secondary,
                                                p,
                                            )
                                            .clicked()
                                            {
                                                app.emit(Message::ReloadCatalogs);
                                            }
                                            if ghost_button(ui, "Catalogs", p.text_secondary, p)
                                                .clicked()
                                            {
                                                app.emit(Message::OpenCatalogsDir);
                                            }
                                            if outlined_button(ui, "Add DLL...", p, true).clicked()
                                            {
                                                app.emit(Message::PickCustomDll);
                                            }
                                            if outlined_button(ui, "Configure Packs", p, true)
                                                .clicked()
                                            {
                                                app.emit(Message::ToggleHdPackConfig(true));
                                            }
                                        }
                                        ModsTab::Mods => {
                                            if ghost_icon_button(
                                                ui,
                                                icons::REFRESH,
                                                tokens::ICON_SM,
                                                p.text_secondary,
                                                p,
                                            )
                                            .clicked()
                                            {
                                                app.emit(Message::ReloadCatalogs);
                                            }
                                            if ghost_button(ui, "Catalogs", p.text_secondary, p)
                                                .clicked()
                                            {
                                                app.emit(Message::OpenCatalogsDir);
                                            }
                                            if outlined_button(ui, "Add DLL...", p, true).clicked()
                                            {
                                                app.emit(Message::PickCustomDll);
                                            }
                                            let add_resp = ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                accent_label(
                                                    ui,
                                                    "Add custom mod",
                                                    tokens::FONT_CAPTION,
                                                    p,
                                                );
                                                ui.label(icon_text(
                                                    icons::ADD,
                                                    tokens::ICON_XS,
                                                    p.accent_fg,
                                                ));
                                            });
                                            if add_resp
                                                .response
                                                .interact(egui::Sense::click())
                                                .clicked()
                                            {
                                                app.emit(Message::ToggleCustomModForm);
                                            }
                                        }
                                        ModsTab::Tweaks => {}
                                    }
                                });
                            });

                            ui.add_space(tokens::SPACE_MD);

                            match app.mods_tab {
                                ModsTab::HdPacks => hd_packs::ui(app, ui, p),
                                ModsTab::Tweaks => super::tweaks::ui(app, ui, p),
                                ModsTab::Mods => mods_list(app, ui, p),
                            }
                        });
                });
        });
    });
}

fn mods_list(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    if app.show_custom_mod {
        subtle_rule(ui, p);
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(0, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut name = app.custom_mod_name.clone();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut name)
                                .hint_text("Mod name")
                                .desired_width(140.0),
                        )
                        .changed()
                    {
                        app.emit(Message::SetCustomModName(name));
                    }
                    let mut dll = app.custom_mod_dll.clone();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut dll)
                                .hint_text("mod.dll")
                                .desired_width(140.0),
                        )
                        .changed()
                    {
                        app.emit(Message::SetCustomModDll(dll));
                    }
                    let mut url = app.custom_mod_url.clone();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut url)
                                .hint_text("Direct DLL URL (https://...)")
                                .desired_width((ui.available_width() - 120.0).max(120.0)),
                        )
                        .changed()
                    {
                        app.emit(Message::SetCustomModUrl(url));
                    }
                    if primary_cta_button(ui, "Save", p, true).clicked() {
                        app.emit(Message::SubmitCustomMod);
                    }
                });
            });
        ui.add_space(tokens::SPACE_SM);
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(icon_text(icons::WARNING, tokens::ICON_SM, p.text_secondary));
        ui.label(
            RichText::new("Enabling custom mods may cause instability depending on your system.")
                .size(tokens::FONT_CAPTION)
                .color(p.text_secondary),
        );
    });
    ui.add_space(tokens::SPACE_SM);

    let catalog = app.mods_catalog.clone();
    subtle_rule(ui, p);
    for (idx, m) in catalog.iter().enumerate() {
        if idx > 0 {
            subtle_rule(ui, p);
        }
        let enabled = if m.id == "octoLoader" {
            app.prefs
                .mods
                .get(&m.id)
                .map_or(app.prefs.use_octoloader, |s| s.enabled)
        } else if m.id == "vanillaFixes" && app.prefs.use_octoloader {
            false
        } else {
            app.prefs
                .mods
                .get(&m.id)
                .map(|s| s.enabled)
                .unwrap_or_else(|| m.id == "vanillaFixes" && app.has_vanilla_fixes)
        };
        let display_version = app
            .mod_releases
            .get(&m.id)
            .map_or(m.version.as_str(), |(v, _)| v.as_str());
        let mut val = enabled;

        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 11))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_max_width((ui.available_width() - 90.0).max(160.0));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if enabled {
                                accent_label(ui, &m.name, tokens::FONT_HEADING, p);
                            } else {
                                ui.label(
                                    RichText::new(&m.name)
                                        .size(tokens::FONT_HEADING)
                                        .color(p.text_primary),
                                );
                            }
                            ui.label(
                                RichText::new(display_version)
                                    .font(p.mono_font_id(tokens::FONT_CAPTION))
                                    .color(p.text_muted),
                            );
                            if m.recommended {
                                ui.label(icon_text(icons::STAR, tokens::ICON_XS, p.accent_fg));
                            }
                            if m.is_custom {
                                ui.label(
                                    RichText::new("Custom")
                                        .size(tokens::FONT_CAPTION)
                                        .color(p.accent_fg),
                                );
                            }
                        });
                        ui.label(
                            RichText::new(&m.description)
                                .size(tokens::FONT_CAPTION)
                                .color(p.text_secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if toggle_switch(ui, &mut val, p).changed() {
                            app.emit(Message::ToggleMod(m.id.clone(), val));
                        }
                        if !m.repo_url.is_empty()
                            && ghost_icon_button(
                                ui,
                                icons::LINK_EXTERNAL,
                                tokens::ICON_SM,
                                p.text_secondary,
                                p,
                            )
                            .clicked()
                        {
                            app.emit(Message::OpenUrl(m.repo_url.clone()));
                        }
                    });
                });
            });
    }
    subtle_rule(ui, p);

    ui.add_space(tokens::SPACE_SM);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(icon_text(icons::STAR, tokens::ICON_XS, p.accent_fg));
        ui.label(
            RichText::new("Recommended")
                .size(tokens::FONT_CAPTION)
                .color(p.text_muted),
        );
    });
}
