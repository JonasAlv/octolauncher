use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};

use crate::core::addons::AddonInfo;
use crate::ui::app::{AddonTab, Message, OctoApp};
use crate::ui::theme::{self, Palette, icons};
use crate::ui::widgets::{
    accent_link, ghost_icon_button, icon_text, outlined_button, sub_tabs_bar, subtle_rule,
    toggle_switch,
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
                            .position(|r| a.name.eq_ignore_ascii_case(r))
                    };
                    let mut visible: Vec<&AddonInfo> = app
                        .addons
                        .iter()
                        .filter(|a| {
                            let is_child = q.is_empty()
                                && bundle_parent_name(a, &app.addons).is_some_and(|pname| {
                                    app.addon_tab != AddonTab::Installed
                                        || app.addons.iter().any(|p| {
                                            p.installed
                                                && (p.name.eq_ignore_ascii_case(&pname)
                                                    || p.bundled_addons
                                                        .iter()
                                                        .chain(p.optional_addons.iter())
                                                        .any(|b| b.eq_ignore_ascii_case(&a.name)))
                                        })
                                });
                            if is_child {
                                return false;
                            }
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

                    let mut toggle_bundle: Option<String> = None;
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
                                    let children = bundle_children(addon, &app.addons);
                                    let expanded = app
                                        .expanded_addon_bundles
                                        .contains(&addon.name.to_ascii_lowercase());
                                    if addon_row(app, ui, addon, rec, !children.is_empty(), expanded, None, p) {
                                        toggle_bundle = Some(addon.name.to_ascii_lowercase());
                                    }
                                    if expanded && !children.is_empty() {
                                        let child_resp = egui::Frame::new()
                                            .fill(p.card.gamma_multiply(0.35))
                                            .inner_margin(egui::Margin {
                                                left: 24,
                                                right: 0,
                                                top: 0,
                                                bottom: 4,
                                            })
                                            .show(ui, |ui| {
                                                for child in &children {
                                                    subtle_rule(ui, p);
                                                    let _ = addon_row(
                                                        app,
                                                        ui,
                                                        child,
                                                        false,
                                                        false,
                                                        false,
                                                        Some(&addon.name),
                                                        p,
                                                    );
                                                }
                                            });
                                        let r = child_resp.response.rect;
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(r.left() + 14.0, r.top() + 4.0),
                                                egui::pos2(r.left() + 14.0, r.bottom() - 4.0),
                                            ],
                                            egui::Stroke::new(1.5, p.divider),
                                        );
                                    }
                                }
                            }
                        });
                    if let Some(key) = toggle_bundle
                        && !app.expanded_addon_bundles.remove(&key)
                    {
                        app.expanded_addon_bundles.insert(key);
                    }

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

fn bundle_parent_name(child: &AddonInfo, all: &[AddonInfo]) -> Option<String> {
    if let Some(parent) = all.iter().find(|p| {
        !p.name.eq_ignore_ascii_case(&child.name)
            && p.bundled_addons
                .iter()
                .chain(p.optional_addons.iter())
                .any(|b| b.eq_ignore_ascii_case(&child.name))
    }) {
        return Some(parent.name.clone());
    }
    if let Some(parent) = child.dependencies.iter().find_map(|dep| {
        all.iter()
            .find(|p| !p.name.eq_ignore_ascii_case(&child.name) && p.name.eq_ignore_ascii_case(dep))
    }) {
        return Some(parent.name.clone());
    }
    let child_lower = child.name.to_ascii_lowercase();
    all.iter()
        .filter(|p| {
            !p.name.eq_ignore_ascii_case(&child.name)
                && child_lower.starts_with(&format!("{}-", p.name.to_ascii_lowercase()))
        })
        .max_by_key(|p| p.name.len())
        .map(|p| p.name.clone())
}

fn bundle_children(parent: &AddonInfo, all: &[AddonInfo]) -> Vec<AddonInfo> {
    let mut kids: Vec<AddonInfo> = all
        .iter()
        .filter(|a| {
            !a.name.eq_ignore_ascii_case(&parent.name)
                && (parent
                    .bundled_addons
                    .iter()
                    .chain(parent.optional_addons.iter())
                    .any(|b| b.eq_ignore_ascii_case(&a.name))
                    || bundle_parent_name(a, all)
                        .is_some_and(|pname| pname.eq_ignore_ascii_case(&parent.name)))
        })
        .cloned()
        .collect();
    kids.sort_by_key(|k| {
        let is_bundled = parent
            .bundled_addons
            .iter()
            .any(|b| b.eq_ignore_ascii_case(&k.name));
        (!is_bundled, k.name.to_ascii_lowercase())
    });
    kids
}

#[allow(clippy::too_many_arguments)]
fn addon_row(
    app: &OctoApp,
    ui: &mut Ui,
    addon: &AddonInfo,
    recommended: bool,
    is_bundle: bool,
    expanded: bool,
    parent_name: Option<&str>,
    p: Palette,
) -> bool {
    let mut toggled_expand = false;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    let title_color = if addon.installed {
                        p.accent_fg
                    } else {
                        p.text_primary
                    };
                    if is_bundle {
                        let chevron = if expanded {
                            icons::CHEVRON_DOWN
                        } else {
                            icons::CHEVRON_RIGHT
                        };
                        if ghost_icon_button(ui, chevron, theme::ICON_SM, p.text_muted, p)
                            .on_hover_text(if expanded {
                                "Collapse modules"
                            } else {
                                "Expand modules"
                            })
                            .clicked()
                        {
                            toggled_expand = true;
                        }
                    }
                    let title_max = (ui.available_width() - 180.0).max(120.0);
                    let title_resp = ui.scope(|ui| {
                        ui.set_max_width(title_max);
                        let sense = if is_bundle {
                            egui::Sense::click()
                        } else {
                            egui::Sense::hover()
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(&addon.display_title)
                                    .size(if parent_name.is_some() {
                                        theme::FONT_BODY
                                    } else {
                                        theme::FONT_HEADING
                                    })
                                    .color(title_color),
                            )
                            .truncate()
                            .sense(sense),
                        )
                    });
                    if is_bundle {
                        let tag_resp = ui.add(
                            egui::Label::new(
                                RichText::new("(bundle)")
                                    .size(theme::FONT_CAPTION)
                                    .color(p.text_muted),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if title_resp.inner.clicked() || tag_resp.clicked() {
                            toggled_expand = true;
                        }
                    }
                    if recommended {
                        ui.label(icon_text(icons::STAR, theme::ICON_XS, p.accent_fg));
                    }
                    if ghost_icon_button(ui, icons::GIT_FORK, theme::ICON_SM, p.text_muted, p)
                        .clicked()
                    {
                        app.emit(Message::OpenUrl(addon.git_url.clone()));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut val = addon.installed;
                        if toggle_switch(ui, &mut val, p).changed() {
                            if val {
                                app.emit(Message::InstallAddon(
                                    addon.name.clone(),
                                    addon.git_url.clone(),
                                    addon.branch.clone(),
                                ));
                            } else {
                                app.emit(Message::RemoveAddon(addon.name.clone()));
                            }
                        }
                        let has_update = addon.installed && app.addon_updates.contains(&addon.name);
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
    toggled_expand
}
