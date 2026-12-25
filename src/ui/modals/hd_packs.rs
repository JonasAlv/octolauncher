use egui::{Align, Color32, Layout, RichText, ScrollArea};

use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::{self, Palette, icons};
use crate::ui::widgets::{ghost_icon_button, subtle_rule, toggle_switch};

pub fn ui(app: &mut OctoApp, ctx: &egui::Context, p: Palette) {
    let rect = ctx.content_rect();
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Area::new(egui::Id::unique("hd_packs_backdrop"))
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

    let modal_resp = egui::Window::new("Configure Individual HD Packs")
        .id(egui::Id::unique("hd_packs_modal"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(egui::Vec2::new(620.0, 480.0))
        .frame(p.modal_frame().inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Configure Individual HD Packs")
                            .font(p.display_font_id(theme::FONT_CTA))
                            .color(p.heading_color()),
                    );
                    ui.label(
                        RichText::new(
                            "Toggling off keeps .mpq.disabled on disk; use Trash icon to delete files.",
                        )
                        .size(theme::FONT_CAPTION)
                        .color(p.text_muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_icon_button(ui, icons::CLOSE, theme::ICON_SM, p.text_secondary, p)
                        .clicked()
                    {
                        app.show_hd_pack_config = false;
                    }
                });
            });
            ui.add_space(6.0);
            subtle_rule(ui, p);
            ui.add_space(8.0);

            ScrollArea::vertical()
                .id_salt("hd_files_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, f) in app.hd_files_catalog.iter().enumerate() {
                            if idx > 0 {
                                subtle_rule(ui, p);
                            }
                            let enabled = app.hd_disk_state.is_file_active(&f.install_as);
                            let disabled = app.hd_disk_state.is_file_parked(&f.install_as);
                            let mut val = enabled;
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(14, 10))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&f.install_as)
                                                    .font(p.mono_font_id(theme::FONT_BODY))
                                                    .color(if enabled {
                                                        p.accent_fg
                                                    } else {
                                                        p.text_primary
                                                    }),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {}",
                                                    f.label, f.size_label
                                                ))
                                                    .size(theme::FONT_CAPTION)
                                                    .color(p.text_secondary),
                                            );
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if toggle_switch(ui, &mut val, p).changed() {
                                                app.emit(Message::ToggleHdFile(idx, val));
                                            }
                                            if (enabled || disabled)
                                                && ghost_icon_button(
                                                    ui,
                                                    icons::TRASH,
                                                    theme::ICON_SM,
                                                    p.danger,
                                                    p,
                                                )
                                                .clicked()
                                            {
                                                app.emit(Message::DeleteHdFile(idx));
                                            }
                                        });
                                    });
                                });
                        }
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
        ctx.move_to_top(ir.response.layer_id);
    }
    if close {
        app.show_hd_pack_config = false;
    }
}
