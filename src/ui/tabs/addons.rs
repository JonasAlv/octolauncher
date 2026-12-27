use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};

use crate::core::addons::AddonInfo;
use crate::ui::app::{AddonTab, Message, OctoApp};
use crate::ui::theme::{self, Palette, icons};
use crate::ui::widgets::{
    accent_link, ghost_icon_button, icon_text, outlined_button, sub_tabs_bar, subtle_rule,
};

const ADDONS_PER_PAGE: usize = 8;

pub fn ui(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    let size = ui.available_size();
    ui.allocate_ui(size, |ui| {
        let frame_resp = p.panel_frame().show(ui, |ui| {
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
                                theme::ICON_SM,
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
                                theme::FONT_CAPTION,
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
                            ui.label(icon_text(icons::SEARCH, theme::ICON_SM, p.text_secondary));
                        });
                    });

                    ui.add_space(theme::SPACE_SM);

                    if app.show_custom_addon {
                        subtle_rule(ui, p);
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(0, 10))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = theme::SPACE_SM;
                                ui.label(
                                    RichText::new(
                                        "Add custom Git addon (saved to catalogs/custom_addons.toml)",
                                    )
                                    .size(theme::FONT_CAPTION)
                                    .strong()
                                    .color(p.text_primary),
                                );
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = theme::SPACE_SM;
                                    let name_w = 180.0;
                                    let branch_w = 135.0;
                                    let url_w = (ui.available_width()
                                        - name_w
                                        - branch_w
                                        - theme::SPACE_SM * 2.0)
                                        .max(180.0);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut app.custom_addon_url)
                                            .hint_text("https://github.com/user/MyAddon.git")
                                            .desired_width(url_w),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut app.custom_addon_name)
                                            .hint_text("Folder / name (optional)")
                                            .desired_width(name_w),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut app.custom_addon_branch)
                                            .hint_text("Branch (optional)")
                                            .desired_width(branch_w),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = theme::SPACE_SM;
                                    let desc_w = (ui.available_width() - 140.0).max(180.0);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut app.custom_addon_desc)
                                            .hint_text("Short description (optional)")
                                            .desired_width(desc_w),
                                    );
                                    if outlined_button(ui, "Add", p, true).clicked() {
                                        app.emit(Message::SubmitCustomAddon);
                                    }
                                    if outlined_button(ui, "Cancel", p, true).clicked() {
                                        app.show_custom_addon = false;
                                        app.custom_addon_name.clear();
                                        app.custom_addon_url.clear();
                                        app.custom_addon_branch.clear();
                                        app.custom_addon_desc.clear();
                                    }
                                });
                            });
                    }
                    subtle_rule(ui, p);

                    let q = app.addon_search.trim().to_ascii_lowercase();
                    let rec_pos = |a: &AddonInfo| {
                        app.recommended_addons
                            .iter()
                            .position(|r| a.name.contains(r))
                    };
                    let mut visible: Vec<&AddonInfo> = app
                        .addons
                        .iter()
                        .filter(|a| {
                            let in_tab = match app.addon_tab {
                                AddonTab::Recommended => rec_pos(a).is_some(),
                                AddonTab::Available => !a.installed && rec_pos(a).is_none(),
                                AddonTab::Installed => a.installed,
                            };
                            in_tab && (q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                        })
                        .collect();
                    if app.addon_tab == AddonTab::Recommended {
                        visible.sort_by_key(|a| rec_pos(a).unwrap_or(usize::MAX));
                    }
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
                                                .size(theme::FONT_BODY)
                                                .color(p.text_muted),
                                        );
                                    });
                            } else {
                                for (idx, addon) in page_addons.iter().enumerate() {
                                    if idx > 0 {
                                        subtle_rule(ui, p);
                                    }
                                    let rec = rec_pos(addon).is_some();
                                    addon_row(app, ui, addon, rec, p);
                                }
                            }
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{visible_count} addons"))
                                .size(theme::FONT_CAPTION)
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
                                        .size(theme::FONT_CAPTION)
                                        .color(p.text_muted),
                                );
                            });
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

fn addon_row(app: &OctoApp, ui: &mut Ui, addon: &AddonInfo, recommended: bool, p: Palette) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if !addon.missing_deps.is_empty() {
                        let tip = format!("Missing required: {}", addon.missing_deps.join(", "));
                        ui.label(icon_text(icons::WARNING, theme::ICON_LG, p.warning))
                            .on_hover_text(tip);
                    }

                    let title_color = if addon.installed {
                        p.accent_fg
                    } else {
                        p.text_primary
                    };
                    let title_max = (ui.available_width() - 120.0).max(120.0);
                    ui.scope(|ui| {
                        ui.set_max_width(title_max);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&addon.display_title)
                                    .size(theme::FONT_HEADING)
                                    .color(title_color),
                            )
                            .truncate(),
                        );
                    });
                    if recommended {
                        ui.label(icon_text(icons::STAR, theme::ICON_XS, p.accent_fg));
                    }
                    if ghost_icon_button(ui, icons::GIT_FORK, theme::ICON_SM, p.text_muted, p)
                        .clicked()
                    {
                        app.emit(Message::OpenUrl(addon.git_url.clone()));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if addon.installed {
                            if ghost_icon_button(ui, icons::TRASH, theme::ICON_LG, p.danger, p)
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
                            if ghost_icon_button(
                                ui,
                                icons::REFRESH,
                                theme::ICON_LG,
                                update_color,
                                p,
                            )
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
                            theme::ICON_LG,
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

                if let Some(desc) = addon.description.as_deref() {
                    crate::ui::widgets::wrapped_description(ui, desc, p);
                }
            });
        });
}
