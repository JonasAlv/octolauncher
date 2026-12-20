use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};

use crate::core::news::NewsItem;
use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;
use crate::ui::widgets::{accent_label, ghost_icon_button, icon_text, subtle_rule};

pub fn ui(app: &OctoApp, ui: &mut Ui, p: Palette) {
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let col_w = ((total_w - tokens::SPACE_LG) * 0.5).max(160.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = tokens::SPACE_LG;
        news_column(
            app,
            ui,
            "Announcements",
            &app.announcements,
            app.news_loading,
            Vec2::new(col_w, total_h),
            p,
        );
        news_column(
            app,
            ui,
            "Patch Notes",
            &app.patch_notes,
            app.news_loading,
            Vec2::new(col_w, total_h),
            p,
        );
    });
}

fn news_column(
    app: &OctoApp,
    ui: &mut Ui,
    heading: &str,
    items: &[NewsItem],
    loading: bool,
    size: Vec2,
    p: Palette,
) {
    ui.allocate_ui_with_layout(size, Layout::top_down(Align::LEFT), |ui| {
        p.panel_frame().show(ui, |ui| {
            ui.set_min_size(size - Vec2::splat(2.0));
            ui.set_max_size(size - Vec2::splat(2.0));
            ui.vertical(|ui| {
                // Header with centered title and right-aligned refresh icon
                let header_h = 44.0;
                let (hrect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), header_h),
                    egui::Sense::hover(),
                );
                let title_font = p.display_font_id(if p.has_background {
                    tokens::FONT_PANEL_TITLE
                } else {
                    tokens::FONT_HEADING
                });
                let galley =
                    ui.painter()
                        .layout_no_wrap(heading.to_owned(), title_font, p.heading_color());
                ui.painter().galley(
                    hrect.center() - galley.size() * 0.5,
                    galley,
                    p.heading_color(),
                );

                let btn_rect = egui::Rect::from_center_size(
                    egui::pos2(hrect.right() - 24.0, hrect.center().y),
                    Vec2::splat(28.0),
                );
                let mut btn_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(btn_rect)
                        .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
                );
                if ghost_icon_button(
                    &mut btn_ui,
                    icons::REFRESH,
                    tokens::ICON_MD,
                    p.text_secondary,
                    p,
                )
                .clicked()
                {
                    app.emit(Message::LoadNews);
                }

                subtle_rule(ui, p);

                ScrollArea::vertical()
                    .id_salt(("news_scroll", heading))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if loading && items.is_empty() {
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(18, 14))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Loading...")
                                            .size(tokens::FONT_BODY)
                                            .color(p.text_muted),
                                    );
                                });
                        } else if items.is_empty() {
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(18, 14))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("No posts available.")
                                            .size(tokens::FONT_BODY)
                                            .color(p.text_muted),
                                    );
                                });
                        } else {
                            for (idx, item) in items.iter().enumerate() {
                                if idx > 0 {
                                    subtle_rule(ui, p);
                                }
                                egui::Frame::new()
                                    .inner_margin(egui::Margin::symmetric(18, 14))
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = tokens::SPACE_XS;
                                            ui.horizontal(|ui| {
                                                let title_w =
                                                    (ui.available_width() - 96.0).max(80.0);
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(title_w, 20.0),
                                                    Layout::left_to_right(Align::Center),
                                                    |ui| {
                                                        ui.set_max_width(title_w);
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&item.title)
                                                                    .size(tokens::FONT_HEADING)
                                                                    .color(p.text_primary),
                                                            )
                                                            .truncate(),
                                                        );
                                                    },
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(format_simple_date(
                                                                &item.date,
                                                            ))
                                                            .font(
                                                                p.mono_font_id(
                                                                    tokens::FONT_CAPTION,
                                                                ),
                                                            )
                                                            .color(p.text_muted),
                                                        );
                                                    },
                                                );
                                            });
                                            if let Some(author) = &item.author {
                                                ui.label(
                                                    RichText::new(format!("by {author}"))
                                                        .size(tokens::FONT_CAPTION)
                                                        .color(p.text_muted),
                                                );
                                            }
                                            ui.label(
                                                RichText::new(clean_snippet(&item.body))
                                                    .size(tokens::FONT_BODY)
                                                    .color(p.text_primary),
                                            );
                                            if let Some(url) = &item.url {
                                                let resp = ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 5.0;
                                                    ui.label(icon_text(
                                                        icons::LINK_EXTERNAL,
                                                        tokens::ICON_SM,
                                                        p.accent_fg,
                                                    ));
                                                    accent_label(
                                                        ui,
                                                        "Read more",
                                                        tokens::FONT_CAPTION,
                                                        p,
                                                    )
                                                });
                                                if resp
                                                    .response
                                                    .interact(egui::Sense::click())
                                                    .clicked()
                                                    || resp
                                                        .inner
                                                        .interact(egui::Sense::click())
                                                        .clicked()
                                                {
                                                    app.emit(Message::OpenUrl(url.clone()));
                                                }
                                            }
                                        });
                                    });
                            }
                        }
                    });
            });
        });
    });
}

fn format_simple_date(raw: &str) -> String {
    raw.split('T').next().unwrap_or(raw).to_string()
}

fn clean_snippet(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.chars().count() > 260 {
        let mut s: String = trimmed.chars().take(260).collect();
        s.push_str("...");
        s
    } else {
        trimmed.to_string()
    }
}
