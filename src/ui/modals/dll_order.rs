use egui::{Align, Color32, Layout, RichText, ScrollArea};

use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::{self, Palette, icons};
use crate::ui::widgets::{ghost_button, ghost_icon_button, subtle_rule};

fn read_clipboard_text() -> Option<String> {
    let arboard_text = arboard::Clipboard::new()
        .and_then(|mut cb| cb.get_text())
        .ok()
        .filter(|t| !t.trim().is_empty());
    if let Some(ref text) = arboard_text
        && text.to_ascii_lowercase().contains(".dll")
    {
        return arboard_text;
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            && let Ok(out) = std::process::Command::new("wl-paste")
                .arg("--no-newline")
                .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            if text.to_ascii_lowercase().contains(".dll") {
                return Some(text);
            }
        }
        if std::env::var_os("DISPLAY").is_some()
            && let Ok(out) = std::process::Command::new("xclip")
                .args(["-o", "-selection", "clipboard"])
                .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            if text.to_ascii_lowercase().contains(".dll") {
                return Some(text);
            }
        }
    }
    arboard_text
}

pub fn ui(app: &mut OctoApp, ctx: &egui::Context, p: Palette) {
    let rect = ctx.content_rect();
    let mut close =
        !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Area::new(egui::Id::unique("dll_order_backdrop"))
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

    if app.dll_order_inputs.len() != app.dll_order.len() {
        app.dll_order_inputs = (1..=app.dll_order.len()).map(|n| n.to_string()).collect();
    }

    if !ctx.egui_wants_keyboard_input()
        && let Some(pasted) = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        })
    {
        app.emit(Message::ApplyDllOrderText(pasted));
    }

    let modal_resp = egui::Window::new("Configure DLL Load Order")
        .id(egui::Id::unique("dll_order_modal"))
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
                        RichText::new("Configure DLL Load Order")
                            .font(p.display_font_id(theme::FONT_CTA))
                            .color(p.heading_color()),
                    );
                    ui.label(
                        RichText::new(
                            "DLLs load top-to-bottom from dlls.txt. Use arrows or type a slot number.",
                        )
                        .size(theme::FONT_CAPTION)
                        .color(p.text_muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_icon_button(ui, icons::CLOSE, theme::ICON_SM, p.text_secondary, p)
                        .clicked()
                    {
                        app.show_dll_order = false;
                    }
                    if ghost_button(ui, "Paste", p.text_secondary, p)
                        .on_hover_text("Apply a copied load order from clipboard (or press Ctrl+V)")
                        .clicked()
                    {
                        if let Some(text) = read_clipboard_text() {
                            app.emit(Message::ApplyDllOrderText(text));
                        } else {
                            let msg = "Could not read clipboard. Try pressing Ctrl+V.".to_string();
                            app.dll_order_note = Some(msg.clone());
                            app.status_line = msg;
                        }
                    }
                    if ghost_button(ui, "Copy", p.text_secondary, p)
                        .on_hover_text("Copy current DLL load order to clipboard")
                        .clicked()
                    {
                        ctx.copy_text(app.dll_order.join("\n"));
                        let msg = format!("Copied {} DLLs to clipboard.", app.dll_order.len());
                        app.dll_order_note = Some(msg.clone());
                        app.status_line = msg;
                    }
                });
            });
            if let Some(note) = app.dll_order_note.as_deref() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(note)
                        .size(theme::FONT_CAPTION)
                        .color(p.accent_fg),
                );
            }
            ui.add_space(6.0);
            subtle_rule(ui, p);
            ui.add_space(8.0);

            if app.dll_order.is_empty() {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("No DLLs currently listed in dlls.txt.")
                                .size(theme::FONT_BODY)
                                .color(p.text_muted),
                        );
                    });
            } else {
                let total = app.dll_order.len();
                let list = app.dll_order.clone();
                ScrollArea::vertical()
                    .id_salt("dll_order_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (idx, dll) in list.iter().enumerate() {
                            if idx > 0 {
                                subtle_rule(ui, p);
                            }
                            let mod_name = app
                                .mods_catalog
                                .iter()
                                .find(|m| {
                                    m.dll_name
                                        .as_deref()
                                        .is_some_and(|d| d.eq_ignore_ascii_case(dll))
                                })
                                .map(|m| m.name.clone());
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(14, 10))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(dll)
                                                    .font(p.mono_font_id(theme::FONT_BODY))
                                                    .color(p.accent_fg),
                                            );
                                            if let Some(name) = mod_name {
                                                ui.label(
                                                    RichText::new(name)
                                                        .size(theme::FONT_CAPTION)
                                                        .color(p.text_secondary),
                                                );
                                            }
                                        });
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let down_color = if idx + 1 < total {
                                                    p.text_primary
                                                } else {
                                                    p.text_muted
                                                };
                                                if ghost_icon_button(
                                                    ui,
                                                    icons::CHEVRON_DOWN,
                                                    theme::ICON_SM,
                                                    down_color,
                                                    p,
                                                )
                                                .clicked()
                                                    && idx + 1 < total
                                                {
                                                    app.emit(Message::MoveDllOrder(idx, 1));
                                                }

                                                let buf = &mut app.dll_order_inputs[idx];
                                                let resp = ui.add(
                                                    egui::TextEdit::singleline(buf)
                                                        .id_salt(("dll_order_pos", idx))
                                                        .font(p.mono_font_id(theme::FONT_CAPTION))
                                                        .align(egui::Align2::CENTER_CENTER)
                                                        .desired_width(34.0)
                                                        .char_limit(3),
                                                );
                                                if resp.changed() {
                                                    buf.retain(|c| c.is_ascii_digit());
                                                }
                                                if resp.lost_focus() {
                                                    if let Ok(pos) = buf.trim().parse::<usize>()
                                                        && pos >= 1
                                                    {
                                                        let clamped = pos.min(total);
                                                        if clamped - 1 != idx {
                                                            app.emit(Message::SetDllOrderPosition(
                                                                idx, clamped,
                                                            ));
                                                        } else {
                                                            *buf = (idx + 1).to_string();
                                                        }
                                                    } else {
                                                        *buf = (idx + 1).to_string();
                                                    }
                                                }

                                                let up_color = if idx > 0 {
                                                    p.text_primary
                                                } else {
                                                    p.text_muted
                                                };
                                                if ghost_icon_button(
                                                    ui,
                                                    icons::CHEVRON_UP,
                                                    theme::ICON_SM,
                                                    up_color,
                                                    p,
                                                )
                                                .clicked()
                                                    && idx > 0
                                                {
                                                    app.emit(Message::MoveDllOrder(idx, -1));
                                                }
                                            },
                                        );
                                    });
                                });
                        }
                    });
            }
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
        app.show_dll_order = false;
    }
}
