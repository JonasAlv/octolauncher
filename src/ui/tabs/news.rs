use egui::{Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2};

use crate::core::news::NewsItem;
use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;
use crate::ui::widgets::{accent_link, draw_cover_image, ghost_icon_button};

const HERO_TITLE: &str = "Mysteries of Azeroth";
const HERO_BODY: &str = "A fan-made expansion story for Vanilla World of Warcraft that delves deeper into exploring the original lore of the game. Following the lore of Warcraft III and Vanilla WoW, Mysteries of Azeroth enhances the game by adding content that matches the spirit of the original Warcraft Universe.";

pub fn ui(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let gap = tokens::SPACE_MD;
    let bottom_h = (total_h * 0.30).clamp(155.0, 210.0);
    let banner_h = (total_h - bottom_h - gap - 4.0).max(210.0);

    draw_banner(app, ui, Vec2::new(total_w, banner_h), p);

    ui.add_space(gap);

    let col_w = ((total_w - tokens::SPACE_LG) * 0.5).max(160.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = tokens::SPACE_LG;
        latest_card(
            app,
            ui,
            "Latest Announcement",
            app.announcements.first(),
            app.news_loading,
            Vec2::new(col_w, bottom_h),
            p,
        );
        latest_card(
            app,
            ui,
            "Latest Patch Notes",
            app.patch_notes.first(),
            app.news_loading,
            Vec2::new(col_w, bottom_h),
            p,
        );
    });
}

fn draw_banner(app: &OctoApp, ui: &mut Ui, size: Vec2, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    draw_cover_image(
        ui.painter(),
        rect,
        app.hero_banner_tex.id(),
        app.hero_banner_tex.resolution_vec2(),
    );

    let mut mesh = egui::Mesh::default();
    let left_col = Color32::from_rgba_unmultiplied(16, 12, 9, 240);
    let right_col = Color32::from_rgba_unmultiplied(16, 12, 9, 55);
    mesh.colored_vertex(rect.left_top(), left_col);
    mesh.colored_vertex(rect.right_top(), right_col);
    mesh.colored_vertex(rect.right_bottom(), right_col);
    mesh.colored_vertex(rect.left_bottom(), left_col);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);

    ui.painter().rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, p.frame_border),
        egui::StrokeKind::Inside,
    );

    let title_size = (size.y * 0.115).clamp(32.0, 52.0);
    let body_size = (size.y * 0.044).clamp(14.5, 19.0);
    let left_pad = 40.0;
    let top_y = rect.top() + (size.y * 0.12).clamp(28.0, 64.0);
    let title_galley = ui.painter().layout_no_wrap(
        HERO_TITLE.to_owned(),
        p.display_font_id(title_size),
        p.heading_color(),
    );
    let title_h = title_galley.size().y;
    ui.painter().galley(
        pos2(rect.left() + left_pad, top_y),
        title_galley,
        p.heading_color(),
    );

    let body_area = Rect::from_min_max(
        pos2(rect.left() + left_pad, top_y + title_h + tokens::SPACE_LG),
        pos2(
            (rect.left() + rect.width() * 0.52).min(rect.right() - left_pad),
            rect.bottom() - 28.0,
        ),
    );
    let mut text_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(body_area)
            .layout(Layout::top_down(Align::LEFT)),
    );
    text_ui.add(
        egui::Label::new(
            RichText::new(HERO_BODY)
                .size(body_size)
                .color(p.text_primary),
        )
        .wrap(),
    );
}

fn latest_card(
    app: &OctoApp,
    ui: &mut Ui,
    heading: &str,
    item: Option<&NewsItem>,
    loading: bool,
    size: Vec2,
    p: Palette,
) {
    ui.allocate_ui_with_layout(size, Layout::top_down(Align::LEFT), |ui| {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0x16, 0x11, 0x0E, 238))
            .stroke(Stroke::new(1.0, p.frame_border))
            .corner_radius(CornerRadius::ZERO)
            .show(ui, |ui| {
                ui.set_min_size(size - Vec2::splat(2.0));
                ui.set_max_size(size - Vec2::splat(2.0));
                ui.vertical(|ui| {
                    let header_h = 36.0;
                    let (hrect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), header_h),
                        Sense::hover(),
                    );
                    let title_font = p.display_font_id(tokens::FONT_SECTION);
                    let galley = ui.painter().layout_no_wrap(
                        heading.to_owned(),
                        title_font,
                        p.heading_color(),
                    );
                    ui.painter().galley(
                        pos2(
                            hrect.left() + 16.0,
                            hrect.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        p.heading_color(),
                    );

                    let btn_rect = Rect::from_center_size(
                        pos2(hrect.right() - 22.0, hrect.center().y),
                        Vec2::splat(26.0),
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

                    let content_h = (size.y - 2.0 - header_h).max(60.0);
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(16, 8))
                        .show(ui, |ui| match item {
                            None => {
                                let label = if loading {
                                    "Loading..."
                                } else {
                                    "No posts available."
                                };
                                ui.label(
                                    RichText::new(label)
                                        .size(tokens::FONT_BODY)
                                        .color(p.text_muted),
                                );
                            }
                            Some(item) => {
                                let inner_h = (content_h - 24.0).max(40.0);
                                let footer_h = if item.url.is_some() { 24.0 } else { 0.0 };
                                let body_h = (inner_h - footer_h).max(20.0);
                                ui.set_min_height(inner_h);
                                ui.set_max_height(inner_h);
                                ui.vertical(|ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(ui.available_width(), body_h),
                                        Layout::top_down(Align::LEFT),
                                        |ui| {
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
                                            ui.add_space(2.0);
                                            let excerpt = clean_excerpt(&item.body, 520);
                                            if !excerpt.is_empty() {
                                                let rem_h = ui.available_height().max(16.0);
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(ui.available_width(), rem_h),
                                                    Layout::top_down(Align::LEFT),
                                                    |ui| {
                                                        egui::ScrollArea::vertical()
                                                            .id_salt(("latest_body", heading))
                                                            .auto_shrink([false, false])
                                                            .show(ui, |ui| {
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(excerpt)
                                                                            .size(tokens::FONT_BODY)
                                                                            .color(
                                                                                p.text_secondary,
                                                                            ),
                                                                    )
                                                                    .wrap(),
                                                                );
                                                            });
                                                    },
                                                );
                                            }
                                        },
                                    );
                                    if let Some(url) = &item.url {
                                        ui.add_space(4.0);
                                        if accent_link(
                                            ui,
                                            Some(icons::LINK_EXTERNAL),
                                            "Read more",
                                            tokens::FONT_CAPTION,
                                            p,
                                        )
                                        .clicked()
                                        {
                                            app.emit(Message::OpenUrl(url.clone()));
                                        }
                                    }
                                });
                            }
                        });
                });
            });
    });
}

fn format_simple_date(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 10 {
        trimmed[..10].to_string()
    } else {
        trimmed.to_string()
    }
}

fn clean_excerpt(raw: &str, max_chars: usize) -> String {
    let text = raw
        .replace('\r', "")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().count() > max_chars {
        let mut s: String = text.chars().take(max_chars).collect();
        s.push('…');
        s
    } else {
        text
    }
}
