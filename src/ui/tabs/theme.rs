use egui::{Align, Layout, RichText, ScrollArea, Ui, Vec2};

use crate::config::{LauncherTheme, LogoStyle, ThemeMode, TrayIconStyle};
use crate::ui::app::{Message, OctoApp};
use crate::ui::theme::Palette;
use crate::ui::tokens;
use crate::ui::widgets::{pill_tab_button, subtle_rule};

pub fn ui(app: &OctoApp, ui: &mut Ui, p: Palette) {
    let size = ui.available_size();
    ui.allocate_ui(size, |ui| {
        p.panel_frame().show(ui, |ui| {
            ui.set_min_size(size - Vec2::splat(2.0));
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(20, 14))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("theme_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Theme & Appearance")
                                    .font(p.display_font_id(if p.has_background {
                                        tokens::FONT_SECTION
                                    } else {
                                        tokens::FONT_HEADING
                                    }))
                                    .color(p.heading_color()),
                            );
                            ui.add_space(tokens::SPACE_MD);

                            subtle_rule(ui, p);
                            setting_row(
                                    ui,
                                    "Theme",
                                    "Warcraft style with artwork tinting, or neutral Modern Solid.",
                                    p,
                                    |ui| {
                                        p.segmented_bar_frame().show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                if pill_tab_button(
                                                    ui,
                                                    "Modern Solid",
                                                    app.prefs.launcher_theme
                                                        == LauncherTheme::ModernSolid,
                                                    p,
                                                    [12.0, 5.0],
                                                ) {
                                                    app.emit(Message::SetLauncherTheme(
                                                        LauncherTheme::ModernSolid,
                                                    ));
                                                }
                                                if pill_tab_button(
                                                    ui,
                                                    "Warcraft",
                                                    app.prefs.launcher_theme
                                                        == LauncherTheme::Warcraft,
                                                    p,
                                                    [12.0, 5.0],
                                                ) {
                                                    app.emit(Message::SetLauncherTheme(
                                                        LauncherTheme::Warcraft,
                                                    ));
                                                }
                                            });
                                        });
                                    },
                                );

                                if app.prefs.launcher_theme == LauncherTheme::ModernSolid {
                                    subtle_rule(ui, p);
                                    setting_row(
                                        ui,
                                        "Appearance",
                                        "Follow your OS theme or choose Dark / Light.",
                                        p,
                                        |ui| {
                                            p.segmented_bar_frame().show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    for (label, mode) in [
                                                        ("Light", ThemeMode::Light),
                                                        ("Dark", ThemeMode::Dark),
                                                        ("System", ThemeMode::System),
                                                    ] {
                                                        if pill_tab_button(
                                                            ui,
                                                            label,
                                                            app.prefs.modern_theme_mode == mode,
                                                            p,
                                                            [12.0, 5.0],
                                                        ) {
                                                            app.emit(Message::SetModernThemeMode(
                                                                mode,
                                                            ));
                                                        }
                                                    }
                                                });
                                            });
                                        },
                                    );
                                }

                                subtle_rule(ui, p);
                                setting_row(
                                    ui,
                                    "Tray Icon",
                                    "Follow accent color or use a basic dark/light monochrome icon.",
                                    p,
                                    |ui| {
                                        p.segmented_bar_frame().show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                for (label, s) in [
                                                    ("Monochrome", TrayIconStyle::Monochrome),
                                                    ("Accent", TrayIconStyle::Accent),
                                                ] {
                                                    if pill_tab_button(
                                                        ui,
                                                        label,
                                                        app.prefs.tray_icon_style == s,
                                                        p,
                                                        [12.0, 5.0],
                                                    ) {
                                                        app.emit(Message::SetTrayIconStyle(s));
                                                    }
                                                }
                                            });
                                        });
                                    },
                                );

                                subtle_rule(ui, p);
                                setting_row(
                                    ui,
                                    "Shortcut Icon",
                                    "Follow OS dark/light monochrome or accent color (Note: desktop icon syncs at startup).",
                                    p,
                                    |ui| {
                                        p.segmented_bar_frame().show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                for (label, s) in [
                                                    ("Monochrome", TrayIconStyle::Monochrome),
                                                    ("Accent", TrayIconStyle::Accent),
                                                ] {
                                                    if pill_tab_button(
                                                        ui,
                                                        label,
                                                        app.prefs.shortcut_icon_style == s,
                                                        p,
                                                        [12.0, 5.0],
                                                    ) {
                                                        app.emit(Message::SetShortcutIconStyle(s));
                                                    }
                                                }
                                            });
                                        });
                                    },
                                );

                                subtle_rule(ui, p);
                                setting_row(
                                    ui,
                                    "Logo Style",
                                    "Choose the octopus icon for the tray and desktop shortcut (shortcut updates on next launch).",
                                    p,
                                    |ui| {
                                        egui::ComboBox::from_id_salt("logo_style_picker")
                                            .selected_text(app.prefs.logo_style.label())
                                            .show_ui(ui, |ui| {
                                                for style in LogoStyle::ALL {
                                                    if ui
                                                        .selectable_label(
                                                            app.prefs.logo_style == *style,
                                                            style.label(),
                                                        )
                                                        .clicked()
                                                    {
                                                        app.emit(Message::SetLogoStyle(*style));
                                                    }
                                                }
                                            });
                                    },
                                );
                            subtle_rule(ui, p);
                        });
                });
        });
    });
}

fn setting_row(ui: &mut Ui, title: &str, desc: &str, p: Palette, control: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(14.0).color(p.text_primary));
                    ui.label(RichText::new(desc).size(12.0).color(p.text_secondary));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), control);
            });
        });
}
