use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};

use crate::core::addons::AddonInfo;
use crate::ui::app::{AddonTab, Message, OctoApp};
use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;
use crate::ui::widgets::{
    accent_link, ghost_icon_button, icon_text, outlined_button, sub_tabs_bar, subtle_rule,
};

const ADDONS_PER_PAGE: usize = 8;

pub fn ui(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    let size = ui.available_size();
    ui.allocate_ui(size, |ui| {
        p.panel_frame().show(ui, |ui| {
            ui.set_min_size(size - Vec2::splat(2.0));
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(idx) = sub_tabs_bar(
                            ui,
                            &[
                                ("Recommended", app.addon_tab == AddonTab::Recommended),
                                ("Available", app.addon_tab == AddonTab::Available),
                                ("Installed", app.addon_tab == AddonTab::Installed),
                            ],
                            p,
                        ) {
                            let tab = match idx {
                                0 => AddonTab::Recommended,
                                1 => AddonTab::Available,
                                _ => AddonTab::Installed,
                            };
                            app.addon_tab = tab;
                            app.addon_page = 0;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if ghost_icon_button(
                                ui,
                                icons::REFRESH,
                                tokens::ICON_SM,
                                p.text_secondary,
                                p,
                            )
                            .clicked()
                            {
                                app.emit(Message::LoadAddons);
                            }
                            if accent_link(
                                ui,
                                Some(icons::ADD),
                                "Add custom",
                                tokens::FONT_CAPTION,
                                p,
                            )
                            .clicked()
                            {
                                app.show_custom_addon = !app.show_custom_addon;
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut app.addon_search)
                                        .hint_text("Search addons...")
                                        .desired_width(190.0),
                                )
                                .changed()
                            {
                                app.addon_page = 0;
                            }
                            ui.label(icon_text(icons::SEARCH, tokens::ICON_SM, p.text_secondary));
                        });
                    });

                    ui.add_space(tokens::SPACE_SM);

                    if app.show_custom_addon {
                        subtle_rule(ui, p);
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(0, 10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut app.custom_addon_name)
                                            .hint_text("Folder name (e.g. MyAddon)")
                                            .desired_width(180.0),
                                    );
                                    let url_w = (ui.available_width() - 120.0).max(160.0);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut app.custom_addon_url)
                                            .hint_text("Git URL (https://...)")
                                            .desired_width(url_w),
                                    );
                                    if outlined_button(ui, "Clone", p, true).clicked() {
                                        app.emit(Message::SubmitCustomAddon);
                                    }
                                });
                            });
                    }
                    subtle_rule(ui, p);

                    let q = app.addon_search.trim().to_ascii_lowercase();
                    let is_rec =
                        |a: &AddonInfo| app.recommended_addons.iter().any(|r| a.name.contains(r));
                    let visible: Vec<&AddonInfo> = app
                        .addons
                        .iter()
                        .filter(|a| {
                            let in_tab = match app.addon_tab {
                                AddonTab::Recommended => is_rec(a),
                                AddonTab::Available => !a.installed && !is_rec(a),
                                AddonTab::Installed => a.installed,
                            };
                            in_tab && (q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                        })
                        .collect();
                    let visible_count = visible.len();
                    let total_pages = visible_count.div_ceil(ADDONS_PER_PAGE).max(1);
                    let page = app.addon_page.min(total_pages - 1);
                    let page_addons: Vec<AddonInfo> = if app.addon_tab == AddonTab::Available {
                        visible
                            .into_iter()
                            .skip(page * ADDONS_PER_PAGE)
                            .take(ADDONS_PER_PAGE)
                            .cloned()
                            .collect()
                    } else {
                        visible.into_iter().cloned().collect()
                    };

                    let list_h = (ui.available_height() - 34.0).max(100.0);
                    let mut select_detail = None;
                    ScrollArea::vertical()
                        .id_salt("addons_scroll")
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if page_addons.is_empty() {
                                let msg = if !q.is_empty() {
                                    "No addons match your search."
                                } else if app.addon_tab == AddonTab::Installed {
                                    "No addons installed yet."
                                } else {
                                    "No addons available."
                                };
                                egui::Frame::new()
                                    .inner_margin(egui::Margin::symmetric(16, 12))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(msg)
                                                .size(tokens::FONT_BODY)
                                                .color(p.text_muted),
                                        );
                                    });
                            } else {
                                for (idx, addon) in page_addons.iter().enumerate() {
                                    if idx > 0 {
                                        subtle_rule(ui, p);
                                    }
                                    let rec = is_rec(addon);
                                    if addon_row(app, ui, addon, rec, p) {
                                        select_detail = Some(addon.clone());
                                    }
                                }
                            }
                        });
                    if let Some(detail) = select_detail {
                        app.selected_addon = Some(detail);
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{visible_count} addons"))
                                .size(tokens::FONT_CAPTION)
                                .color(p.text_muted),
                        );
                        if app.addon_tab == AddonTab::Available {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if outlined_button(ui, "Next", p, page + 1 < total_pages).clicked()
                                {
                                    app.addon_page = page + 1;
                                }
                                if outlined_button(ui, "Prev", p, page > 0).clicked() {
                                    app.addon_page = page.saturating_sub(1);
                                }
                                ui.label(
                                    RichText::new(format!("Page {} of {}", page + 1, total_pages))
                                        .size(tokens::FONT_CAPTION)
                                        .color(p.text_muted),
                                );
                            });
                        }
                    });
                });
        });
    });
}

fn addon_row(app: &OctoApp, ui: &mut Ui, addon: &AddonInfo, recommended: bool, p: Palette) -> bool {
    let mut open_detail = false;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let info_glyph = if !addon.missing_deps.is_empty() {
                    (icons::WARNING, p.warning)
                } else {
                    (icons::HELP_CIRCLE, p.text_muted)
                };
                if ghost_icon_button(ui, info_glyph.0, tokens::ICON_LG, info_glyph.1, p).clicked() {
                    open_detail = true;
                }

                ui.allocate_ui_with_layout(
                    Vec2::new(280.0, 24.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_width(280.0);
                        ui.set_max_width(280.0);
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let title_color = if addon.installed {
                            p.accent_fg
                        } else {
                            p.text_primary
                        };
                        ui.scope(|ui| {
                            ui.set_max_width(232.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&addon.display_title)
                                        .size(tokens::FONT_HEADING)
                                        .color(title_color),
                                )
                                .truncate(),
                            );
                        });
                        if recommended {
                            ui.label(icon_text(icons::STAR, tokens::ICON_XS, p.accent_fg));
                        }
                        if ghost_icon_button(ui, icons::GIT_FORK, tokens::ICON_SM, p.text_muted, p)
                            .clicked()
                        {
                            app.emit(Message::OpenUrl(addon.git_url.clone()));
                        }
                    },
                );

                let desc_w = (ui.available_width() - 60.0).max(80.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(desc_w, 20.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_max_width(desc_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(addon.description.as_deref().unwrap_or(""))
                                    .size(tokens::FONT_CAPTION)
                                    .color(p.text_secondary),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if addon.installed {
                        if ghost_icon_button(ui, icons::TRASH, tokens::ICON_LG, p.danger, p)
                            .clicked()
                        {
                            app.emit(Message::RemoveAddon(addon.name.clone()));
                        }
                        let has_update = app.addon_updates.contains(&addon.name);
                        let update_color = if has_update {
                            p.accent_fg
                        } else {
                            p.text_muted
                        };
                        let update_tip = if has_update {
                            "Update available — click to update"
                        } else {
                            "Reinstall / check update"
                        };
                        if ghost_icon_button(ui, icons::REFRESH, tokens::ICON_LG, update_color, p)
                            .on_hover_text(update_tip)
                            .clicked()
                        {
                            app.emit(Message::InstallAddon(
                                addon.name.clone(),
                                addon.git_url.clone(),
                                addon.branch.clone(),
                            ));
                        }
                    } else if ghost_icon_button(
                        ui,
                        icons::CLOUD_DOWNLOAD,
                        tokens::ICON_LG,
                        p.accent_fg,
                        p,
                    )
                    .clicked()
                    {
                        app.emit(Message::InstallAddon(
                            addon.name.clone(),
                            addon.git_url.clone(),
                            addon.branch.clone(),
                        ));
                    }
                });
            });
        });
    open_detail
}
