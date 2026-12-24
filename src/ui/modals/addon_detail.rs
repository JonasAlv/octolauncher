use egui::{Align, Color32, Layout, RichText};

use crate::core::addons::AddonInfo;
use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;
use crate::ui::widgets::{
    accent_label, ghost_icon_button, icon_text, outlined_button, primary_cta_button, subtle_rule,
};

pub fn ui(app: &mut OctoApp, ctx: &egui::Context, addon: &AddonInfo, p: Palette) {
    let rect = ctx.content_rect();
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Area::new(egui::Id::unique("addon_detail_backdrop"))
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

    let modal_resp = egui::Window::new(&addon.display_title)
        .id(egui::Id::unique("addon_detail_modal"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(egui::Vec2::new(500.0, 260.0))
        .frame(p.modal_frame().inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&addon.display_title)
                        .font(p.display_font_id(tokens::FONT_MODAL_TITLE))
                        .color(p.heading_color()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_icon_button(ui, icons::CLOSE, tokens::ICON_SM, p.text_secondary, p)
                        .clicked()
                    {
                        app.selected_addon = None;
                    }
                });
            });
            ui.add_space(6.0);
            subtle_rule(ui, p);
            ui.add_space(8.0);

            ui.label(
                RichText::new(
                    addon
                        .description
                        .as_deref()
                        .unwrap_or("No description available."),
                )
                .size(tokens::FONT_BODY)
                .color(p.text_primary),
            );
            let meta = [
                (!addon.owner.is_empty()).then(|| format!("Owner: {}", addon.owner)),
                addon.author.as_ref().map(|a| format!("Author: {a}")),
                addon.version.as_ref().map(|v| format!("Version: {v}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
            if !meta.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(meta.join("  ·  "))
                        .size(tokens::FONT_CAPTION)
                        .color(p.text_secondary),
                );
            }
            if !addon.required_deps.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Required deps: {}", addon.required_deps.join(", ")))
                        .size(tokens::FONT_CAPTION)
                        .color(p.text_muted),
                );
            }
            if !addon.optional_deps.is_empty() {
                ui.label(
                    RichText::new(format!("Optional deps: {}", addon.optional_deps.join(", ")))
                        .size(tokens::FONT_CAPTION)
                        .color(p.text_muted),
                );
            }
            ui.add_space(8.0);

            let link_resp = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(icon_text(
                    icons::LINK_EXTERNAL,
                    tokens::ICON_XS,
                    p.accent_fg,
                ));
                accent_label(ui, &addon.git_url, tokens::FONT_CAPTION, p)
            });
            if link_resp.response.interact(egui::Sense::click()).clicked()
                || link_resp.inner.interact(egui::Sense::click()).clicked()
            {
                app.emit(Message::OpenUrl(addon.git_url.clone()));
            }

            if !addon.missing_deps.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "Missing dependencies: {}",
                        addon.missing_deps.join(", ")
                    ))
                    .size(tokens::FONT_CAPTION)
                    .color(p.warning),
                );
            }

            ui.add_space(16.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if addon.installed {
                    if outlined_button(ui, "Remove", p, true).clicked() {
                        app.emit(Message::RemoveAddon(addon.name.clone()));
                        app.selected_addon = None;
                    }
                    let has_update = app.addon_updates.contains(&addon.name);
                    let update_clicked = if has_update {
                        primary_cta_button(ui, "Update", p, true).clicked()
                    } else {
                        outlined_button(ui, "Update", p, true).clicked()
                    };
                    if update_clicked {
                        app.emit(Message::InstallAddon(
                            addon.name.clone(),
                            addon.git_url.clone(),
                            addon.branch.clone(),
                        ));
                        app.selected_addon = None;
                    }
                } else if primary_cta_button(ui, "Install", p, true).clicked() {
                    app.emit(Message::InstallAddon(
                        addon.name.clone(),
                        addon.git_url.clone(),
                        addon.branch.clone(),
                    ));
                    app.selected_addon = None;
                }
            });
        });
    if let Some(ir) = modal_resp {
        ctx.move_to_top(ir.response.layer_id);
    }
    if close {
        app.selected_addon = None;
    }
}
