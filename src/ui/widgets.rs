use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Layout, Rect, Response, RichText, Sense,
    Stroke, Ui, Vec2, pos2,
};

use crate::ui::theme::{Palette, icons};
use crate::ui::tokens;

pub fn icon_text(glyph: &str, size: f32, color: Color32) -> RichText {
    RichText::new(glyph)
        .font(Palette::tabler_font_id(size))
        .color(color)
}

pub fn subtle_rule(ui: &mut Ui, p: Palette) {
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, p.divider);
}

/// Paints a pre-laid-out galley with a classic soft offset drop shadow.
/// Reuses the same `Arc<Galley>` so there is zero extra text shaping.
fn paint_galley(
    painter: &egui::Painter,
    pos: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
    color: Color32,
    _p: Palette,
) {
    let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 190);
    painter.galley_with_override_text_color(pos + Vec2::new(1.5, 1.5), galley.clone(), shadow);
    painter.galley_with_override_text_color(pos, galley, color);
}

pub fn accent_label(ui: &mut Ui, label: &str, size: f32, p: Palette) -> Response {
    let font = FontId::proportional(size);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, p.accent_fg);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::hover());
    paint_galley(ui.painter(), rect.min, galley, p.accent_fg, p);
    resp
}

pub fn accent_link(
    ui: &mut Ui,
    icon: Option<&str>,
    label: &str,
    size: f32,
    p: Palette,
) -> Response {
    let font = FontId::proportional(size);
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, p.accent_fg);
    let icon_galley = icon.map(|g| {
        ui.painter()
            .layout_no_wrap(g.to_owned(), Palette::tabler_font_id(size), p.accent_fg)
    });
    let gap = if icon_galley.is_some() { 5.0 } else { 0.0 };
    let icon_w = icon_galley.as_ref().map_or(0.0, |g| g.size().x);
    let total_h = icon_galley.as_ref().map_or(label_galley.size().y, |g| {
        g.size().y.max(label_galley.size().y)
    });
    let total_size = Vec2::new(icon_w + gap + label_galley.size().x, total_h);
    let (rect, resp) = ui.allocate_exact_size(total_size, Sense::click());
    let color = if resp.hovered() {
        p.cta_hover
    } else {
        p.accent_fg
    };
    let mut x = rect.left();
    if let Some(ig) = icon_galley {
        let iy = rect.center().y - ig.size().y * 0.5;
        paint_galley(ui.painter(), pos2(x, iy), ig, color, p);
        x += icon_w + gap;
    }
    let ly = rect.center().y - label_galley.size().y * 0.5;
    paint_galley(ui.painter(), pos2(x, ly), label_galley, color, p);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn nav_tab_button(ui: &mut Ui, label: &str, active: bool, p: Palette) -> bool {
    let font = p.display_font_id(tokens::FONT_NAV_TAB);
    let text_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, p.text_primary);
    let pad = Vec2::new(10.0, 6.0);
    let size = Vec2::new(
        text_galley.size().x + pad.x * 2.0,
        text_galley.size().y + pad.y * 2.0 + tokens::SPACE_XS + tokens::NAV_UNDERLINE_HEIGHT,
    );
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let fg = if active || hovered {
        p.accent_fg
    } else {
        p.text_primary
    };
    let text_pos = pos2(
        rect.center().x - text_galley.size().x * 0.5,
        rect.top() + pad.y,
    );
    paint_galley(ui.painter(), text_pos, text_galley, fg, p);
    if active {
        let uw = tokens::NAV_UNDERLINE_WIDTH;
        let uh = tokens::NAV_UNDERLINE_HEIGHT;
        let uy = rect.bottom() - pad.y * 0.5 - uh;
        let urect = Rect::from_min_size(pos2(rect.center().x - uw * 0.5, uy), Vec2::new(uw, uh));
        ui.painter()
            .rect_filled(urect, CornerRadius::ZERO, p.accent_fg);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub fn branch_tab_button(
    ui: &mut Ui,
    label: &str,
    active: bool,
    p: Palette,
    enabled: bool,
) -> bool {
    let font = p.display_font_id(tokens::FONT_SECTION);
    let text_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, p.text_primary);
    let pad = Vec2::new(8.0, 4.0);
    let size = Vec2::new(
        text_galley.size().x + pad.x * 2.0,
        text_galley.size().y + pad.y * 2.0 + tokens::SPACE_XS + tokens::NAV_UNDERLINE_HEIGHT,
    );
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let fg = if !enabled {
        p.text_muted
    } else if active || resp.hovered() {
        p.accent_fg
    } else {
        p.text_primary
    };
    let text_pos = pos2(
        rect.center().x - text_galley.size().x * 0.5,
        rect.top() + pad.y,
    );
    paint_galley(ui.painter(), text_pos, text_galley, fg, p);
    if active {
        let uw = tokens::NAV_UNDERLINE_WIDTH;
        let uh = tokens::NAV_UNDERLINE_HEIGHT;
        let uy = rect.bottom() - pad.y * 0.5 - uh;
        let urect = Rect::from_min_size(pos2(rect.center().x - uw * 0.5, uy), Vec2::new(uw, uh));
        ui.painter()
            .rect_filled(urect, CornerRadius::ZERO, p.accent_fg);
    }
    enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub fn pill_tab_button(
    ui: &mut Ui,
    label: &str,
    active: bool,
    p: Palette,
    pad_xy: [f32; 2],
) -> bool {
    let font = FontId::proportional(tokens::FONT_CAPTION);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, p.text_primary);
    let size = Vec2::new(
        galley.size().x + pad_xy[0] * 2.0,
        galley.size().y + pad_xy[1] * 2.0,
    );
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active {
        Some(p.accent)
    } else if resp.hovered() {
        Some(p.elevated)
    } else {
        None
    };
    if let Some(fill) = bg {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
    }
    let fg = if active {
        p.accent_text
    } else {
        p.text_secondary
    };
    let fg_galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(tokens::FONT_CAPTION),
        fg,
    );
    ui.painter()
        .galley(rect.center() - fg_galley.size() * 0.5, fg_galley, fg);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub fn sub_tabs_bar(ui: &mut Ui, tabs: &[(&str, bool)], p: Palette) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = tokens::SPACE_MD;
        for (idx, (label, active)) in tabs.iter().enumerate() {
            let color = if *active {
                p.accent_fg
            } else {
                p.text_secondary
            };
            let resp = ui
                .add(
                    egui::Button::new(
                        RichText::new(*label)
                            .font(p.display_font_id(tokens::FONT_SECTION))
                            .color(color),
                    )
                    .frame(false),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                clicked = Some(idx);
            }
        }
    });
    clicked
}

pub fn icon_button(ui: &mut Ui, glyph: &str, size: f32, color: Color32, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 14.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, p.elevated);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, p.card_border),
            egui::StrokeKind::Inside,
        );
    }
    let fg = if resp.hovered() { p.accent_fg } else { color };
    let galley = ui
        .painter()
        .layout_no_wrap(glyph.to_owned(), Palette::tabler_font_id(size), fg);
    paint_galley(
        ui.painter(),
        rect.center() - galley.size() * 0.5,
        galley,
        fg,
        p,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn ghost_icon_button(
    ui: &mut Ui,
    glyph: &str,
    size: f32,
    color: Color32,
    p: Palette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 10.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, p.elevated);
    }
    let galley =
        ui.painter()
            .layout_no_wrap(glyph.to_owned(), Palette::tabler_font_id(size), color);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn ghost_button(
    ui: &mut Ui,
    label: impl Into<String>,
    color: Color32,
    _p: Palette,
) -> Response {
    let text = label.into();
    let btn = egui::Button::new(RichText::new(text).size(tokens::FONT_CAPTION).color(color))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::ZERO);
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

pub fn outlined_button(ui: &mut Ui, label: &str, p: Palette, enabled: bool) -> Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(tokens::FONT_BODY)
            .color(if enabled {
                p.text_primary
            } else {
                p.text_muted
            }),
    )
    .fill(if enabled { p.card } else { p.panel })
    .stroke(Stroke::new(
        1.0,
        if enabled { p.card_border } else { p.divider },
    ))
    .corner_radius(CornerRadius::ZERO)
    .min_size(Vec2::new(0.0, 34.0));
    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn accent_button(ui: &mut Ui, label: &str, p: Palette) -> Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(tokens::FONT_BODY)
            .color(p.accent_text),
    )
    .fill(p.accent)
    .stroke(Stroke::new(1.0, p.cta_border))
    .corner_radius(CornerRadius::ZERO)
    .min_size(Vec2::new(0.0, 34.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

pub fn primary_cta_button(ui: &mut Ui, label: &str, p: Palette, enabled: bool) -> Response {
    let font = p.display_font_id(tokens::FONT_CTA);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text_primary);
    let size = Vec2::new(galley.size().x + 76.0, galley.size().y + 24.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let painter = ui.painter();
    let (top_col, mid_col, bot_col, outer_col, inner_col, fg) = if !enabled {
        (
            Color32::from_rgb(0x2A, 0x26, 0x22),
            Color32::from_rgb(0x32, 0x2E, 0x29),
            Color32::from_rgb(0x1E, 0x1B, 0x18),
            p.divider,
            Color32::from_rgb(0x3D, 0x38, 0x32),
            p.text_muted,
        )
    } else if resp.is_pointer_button_down_on() {
        (
            Color32::from_rgb(0x2E, 0x16, 0x09),
            Color32::from_rgb(0x5E, 0x2F, 0x10),
            Color32::from_rgb(0x3B, 0x1D, 0x0A),
            Color32::from_rgb(0x8C, 0x73, 0x3A),
            Color32::from_rgb(0xE2, 0x9F, 0x17),
            p.cta_border,
        )
    } else if resp.hovered() {
        (
            Color32::from_rgb(0x61, 0x30, 0x12),
            Color32::from_rgb(0xA6, 0x54, 0x1A),
            Color32::from_rgb(0x3D, 0x1D, 0x0A),
            Color32::from_rgb(0x9E, 0x96, 0x82),
            Color32::from_rgb(0xE2, 0x9F, 0x17),
            p.cta_border,
        )
    } else {
        (
            Color32::from_rgb(0x46, 0x23, 0x0E),
            Color32::from_rgb(0x78, 0x3B, 0x14),
            Color32::from_rgb(0x29, 0x13, 0x07),
            Color32::from_rgb(0x6B, 0x67, 0x5E),
            Color32::from_rgb(0x9E, 0x7B, 0x36),
            p.text_primary,
        )
    };

    let mid_y = rect.center().y;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top_col);
    mesh.colored_vertex(rect.right_top(), top_col);
    mesh.colored_vertex(pos2(rect.right(), mid_y), mid_col);
    mesh.colored_vertex(pos2(rect.left(), mid_y), mid_col);
    mesh.colored_vertex(rect.right_bottom(), bot_col);
    mesh.colored_vertex(rect.left_bottom(), bot_col);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh.add_triangle(3, 2, 4);
    mesh.add_triangle(3, 4, 5);
    painter.add(mesh);

    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.5, outer_col),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect.shrink(2.0),
        CornerRadius::ZERO,
        Stroke::new(1.0, Color32::from_rgb(0x0F, 0x0C, 0x0A)),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect.shrink(3.0),
        CornerRadius::ZERO,
        Stroke::new(1.0, inner_col),
        egui::StrokeKind::Inside,
    );

    let cap_r = 4.5;
    for cx in [rect.left(), rect.right()] {
        let cy = rect.center().y;
        let pts = vec![
            pos2(cx, cy - cap_r),
            pos2(cx + cap_r, cy),
            pos2(cx, cy + cap_r),
            pos2(cx - cap_r, cy),
        ];
        painter.add(egui::Shape::convex_polygon(
            pts,
            Color32::from_rgb(0x2B, 0x28, 0x24),
            Stroke::new(1.0, outer_col),
        ));
        let inner_r = 2.0;
        let ipts = vec![
            pos2(cx, cy - inner_r),
            pos2(cx + inner_r, cy),
            pos2(cx, cy + inner_r),
            pos2(cx - inner_r, cy),
        ];
        painter.add(egui::Shape::convex_polygon(ipts, inner_col, Stroke::NONE));
    }

    let fg_galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    let text_pos = rect.center() - fg_galley.size() * 0.5;
    paint_galley(painter, text_pos, fg_galley, fg, p);

    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn toggle_switch(ui: &mut Ui, on: &mut bool, p: Palette) -> Response {
    let desired_size = Vec2::new(38.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let radius = rect.height() * 0.5;
    let bg = if *on { p.accent } else { p.elevated };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius as u8), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(radius as u8),
        Stroke::new(1.0, p.divider),
        egui::StrokeKind::Inside,
    );
    let knob_x = if *on {
        rect.right() - radius
    } else {
        rect.left() + radius
    };
    let knob_col = if *on { p.accent_text } else { p.text_secondary };
    ui.painter()
        .circle_filled(pos2(knob_x, rect.center().y), radius - 3.0, knob_col);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn toggle_row(
    ui: &mut Ui,
    label: &str,
    desc: &str,
    checked: bool,
    recommended: bool,
    p: Palette,
) -> Option<bool> {
    let mut val = checked;
    let mut changed = None;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 11))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 54.0).max(120.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if val {
                            accent_label(ui, label, tokens::FONT_BODY, p);
                        } else {
                            ui.label(
                                RichText::new(label)
                                    .size(tokens::FONT_BODY)
                                    .color(p.text_primary),
                            );
                        }
                        if recommended {
                            ui.label(icon_text(icons::STAR, tokens::ICON_XS, p.accent_fg));
                        }
                    });
                    ui.label(
                        RichText::new(desc)
                            .size(tokens::FONT_CAPTION)
                            .color(p.text_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, &mut val, p).changed() {
                        changed = Some(val);
                    }
                });
            });
        });
    changed
}

pub fn input_row(
    ui: &mut Ui,
    label: &str,
    desc: &str,
    value: &mut String,
    recommended: bool,
    p: Palette,
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 11))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(
                        (ui.available_width() - tokens::INPUT_NUMERIC_WIDTH - 24.0).max(120.0),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new(label)
                                .size(tokens::FONT_BODY)
                                .color(p.text_primary),
                        );
                        if recommended {
                            ui.label(icon_text(icons::STAR, tokens::ICON_XS, p.accent_fg));
                        }
                    });
                    ui.label(
                        RichText::new(desc)
                            .size(tokens::FONT_CAPTION)
                            .color(p.text_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(value)
                            .font(p.mono_font_id(tokens::FONT_BODY))
                            .desired_width(tokens::INPUT_NUMERIC_WIDTH),
                    );
                    if resp.changed() {
                        changed = true;
                    }
                });
            });
        });
    changed
}

pub fn draw_cover_image(
    painter: &egui::Painter,
    rect: Rect,
    tex_id: egui::TextureId,
    tex_size: Vec2,
) {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let tex_aspect = tex_size.x / tex_size.y;
    let rect_aspect = rect.width() / rect.height();
    let uv = if rect_aspect > tex_aspect {
        let h = tex_aspect / rect_aspect;
        let y0 = (1.0 - h) * 0.5;
        Rect::from_min_max(pos2(0.0, y0), pos2(1.0, y0 + h))
    } else {
        let w = rect_aspect / tex_aspect;
        let x0 = (1.0 - w) * 0.5;
        Rect::from_min_max(pos2(x0, 0.0), pos2(x0 + w, 1.0))
    };
    painter.image(tex_id, rect, uv, Color32::WHITE);
}
