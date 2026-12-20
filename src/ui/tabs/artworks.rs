use egui::{Align, CornerRadius, Layout, RichText, ScrollArea, Sense, Ui, Vec2};

use crate::config::SERVER;
use crate::core::artwork::ArtworkItem;
use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;
use crate::ui::widgets::{
    draw_cover_image, ghost_icon_button, icon_text, outlined_button, primary_cta_button,
};

pub const ARTWORKS_PER_PAGE: usize = 6;

pub fn filtered_artworks(app: &OctoApp) -> Vec<&ArtworkItem> {
    let q = app.artwork_search.trim().to_ascii_lowercase();
    app.artworks
        .iter()
        .filter(|item| {
            q.is_empty()
                || item.title.to_ascii_lowercase().contains(&q)
                || item.artist_name.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn ui(app: &mut OctoApp, ui: &mut Ui, p: Palette) {
    let size = ui.available_size();
    ui.allocate_ui_with_layout(size, Layout::top_down(Align::LEFT), |ui| {
        p.panel_frame().show(ui, |ui| {
            ui.set_min_size(size - Vec2::splat(2.0));
            ui.set_max_size(size - Vec2::splat(2.0));
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    // Header bar
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Official Artworks")
                                .font(p.display_font_id(if p.has_background {
                                    tokens::FONT_SECTION
                                } else {
                                    tokens::FONT_HEADING
                                }))
                                .color(p.heading_color()),
                        );
                        if ghost_icon_button(
                            ui,
                            icons::LINK_EXTERNAL,
                            tokens::ICON_SM,
                            p.accent_fg,
                            p,
                        )
                        .clicked()
                        {
                            app.emit(Message::OpenUrl(SERVER.endpoints.artworks_url.clone()));
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if ghost_icon_button(
                                ui,
                                icons::REFRESH,
                                tokens::ICON_SM,
                                p.text_secondary,
                                p,
                            )
                            .clicked()
                            {
                                app.emit(Message::RefreshArtworks);
                            }
                            if app.prefs.background_artwork.is_some()
                                && outlined_button(ui, "Clear Background", p, true).clicked()
                            {
                                app.emit(Message::SetBackgroundArtwork(None));
                            }
                            if let Some((done, total)) = app.downloading_all_thumbs {
                                let _ = outlined_button(
                                    ui,
                                    &format!("Downloading {done}/{total}"),
                                    p,
                                    false,
                                );
                            } else if app.missing_artworks_count > 0
                                && outlined_button(ui, "Download Artworks", p, true).clicked()
                            {
                                app.emit(Message::DownloadAllArtworkThumbs);
                            }
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut app.artwork_search)
                                        .hint_text("Search title or artist...")
                                        .desired_width(190.0),
                                )
                                .changed()
                            {
                                app.artwork_page = 0;
                                app.emit(Message::SetArtworkPage(0));
                            }
                            ui.label(icon_text(icons::SEARCH, tokens::ICON_SM, p.text_secondary));
                        });
                    });

                    ui.add_space(tokens::SPACE_MD);

                    let filtered: Vec<ArtworkItem> =
                        filtered_artworks(app).into_iter().cloned().collect();
                    let total_items = filtered.len();
                    let total_pages = total_items.div_ceil(ARTWORKS_PER_PAGE).max(1);
                    let page = app.artwork_page.min(total_pages - 1);
                    let start = page * ARTWORKS_PER_PAGE;
                    let page_items: Vec<ArtworkItem> = filtered
                        .into_iter()
                        .skip(start)
                        .take(ARTWORKS_PER_PAGE)
                        .collect();

                    let list_h = (ui.available_height() - 36.0).max(100.0);
                    ScrollArea::vertical()
                        .id_salt("artworks_scroll")
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if page_items.is_empty() {
                                ui.label(
                                    RichText::new(if app.artworks_loading {
                                        "Loading artworks..."
                                    } else {
                                        "No artworks available."
                                    })
                                    .size(tokens::FONT_BODY)
                                    .color(p.text_muted),
                                );
                            } else {
                                let cols = 3usize;
                                let gap = tokens::SPACE_MD;
                                let card_w = ((ui.available_width() - gap * (cols as f32 - 1.0))
                                    / cols as f32)
                                    .max(180.0);
                                for chunk in page_items.chunks(cols) {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for item in chunk {
                                            artwork_card(app, ui, item, card_w, p);
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                            }
                        });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{total_items} artworks"))
                                .size(tokens::FONT_CAPTION)
                                .color(p.text_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if outlined_button(ui, "Next", p, page + 1 < total_pages).clicked() {
                                app.emit(Message::SetArtworkPage(page + 1));
                            }
                            if outlined_button(ui, "Prev", p, page > 0).clicked() {
                                app.emit(Message::SetArtworkPage(page.saturating_sub(1)));
                            }
                            ui.label(
                                RichText::new(format!("Page {} of {}", page + 1, total_pages))
                                    .size(tokens::FONT_CAPTION)
                                    .color(p.text_muted),
                            );
                        });
                    });
                });
        });
    });
}

fn artwork_card(app: &OctoApp, ui: &mut Ui, item: &ArtworkItem, width: f32, p: Palette) {
    let is_active = app.prefs.background_artwork.as_deref() == Some(item.id.as_str());
    let downloading_pct = app
        .downloading_artwork
        .as_ref()
        .and_then(|(id, pct, _)| (id == &item.id).then_some(*pct));

    ui.allocate_ui_with_layout(
        Vec2::new(width, 204.0),
        Layout::top_down(Align::LEFT),
        |ui| {
            p.grouped_card_frame().show(ui, |ui| {
                ui.set_min_width(width - 2.0);
                ui.set_max_width(width - 2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let preview_h = 128.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(width - 2.0, preview_h), Sense::click());
                    if let Some(tex) = app.artwork_thumbs.get(&item.id) {
                        draw_cover_image(ui.painter(), rect, tex.id(), tex.resolution_vec2());
                    } else {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::ZERO, p.elevated);
                        let label = if let Some(pct) = downloading_pct {
                            format!("Downloading {pct}%")
                        } else {
                            "Click to preview".to_string()
                        };
                        let g = ui.painter().layout_no_wrap(
                            label,
                            egui::FontId::proportional(tokens::FONT_CAPTION),
                            p.text_muted,
                        );
                        ui.painter()
                            .galley(rect.center() - g.size() * 0.5, g, p.text_muted);
                    }
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        && downloading_pct.is_none()
                    {
                        app.emit(Message::DownloadArtwork(item.id.clone()));
                    }

                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&item.title)
                                            .size(tokens::FONT_HEADING)
                                            .color(p.text_primary),
                                    )
                                    .truncate(),
                                );
                                ui.horizontal(|ui| {
                                    let artist_w = (ui.available_width() - 122.0).max(60.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(artist_w, 22.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.set_max_width(artist_w);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&item.artist_name)
                                                        .size(tokens::FONT_CAPTION)
                                                        .color(p.text_secondary),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if let Some(pct) = downloading_pct {
                                            let _ =
                                                outlined_button(ui, &format!("{pct}%"), p, false);
                                        } else if is_active {
                                            if primary_cta_button(ui, "Active", p, true).clicked() {
                                                app.emit(Message::SetBackgroundArtwork(None));
                                            }
                                        } else if outlined_button(ui, "Set Background", p, true)
                                            .clicked()
                                        {
                                            app.emit(Message::SetBackgroundArtwork(Some(
                                                item.id.clone(),
                                            )));
                                        }
                                    });
                                });
                            });
                        });
                });
            });
        },
    );
}
