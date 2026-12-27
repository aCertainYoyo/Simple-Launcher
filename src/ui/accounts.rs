use crate::app::SimpleLauncherApp;
use crate::models::AccountKind;
use crate::ui::theme::{
    danger_button, green_button, page_title, panel_card, row_card, tag_badge, Palette,
};
use eframe::egui::{self, Rounding, Stroke, Vec2};

pub fn render_accounts(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    page_title(ui, "Accounts");
    ui.add_space(8.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.columns(2, |cols| {
            // Microsoft Popout Login (+ optional Device Code fallback)
            panel_card().show(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new("Microsoft Account").size(15.0).strong());
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Opens the Minecraft Microsoft sign-in popout window.")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(8.0);

                if let Some(ref prompt) = app.ms_device_code.clone() {
                    row_card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new("Device code:")
                                .size(11.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        ui.label(
                            egui::RichText::new(&prompt.user_code)
                                .size(22.0)
                                .monospace()
                                .strong()
                                .color(Palette::GREEN_BRIGHT),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if green_button(ui, "Copy & Open").clicked() {
                                ui.output_mut(|o| o.copied_text = prompt.user_code.clone());
                                let _ = open::that(&prompt.verification_uri);
                                app.push_toast("Code copied to clipboard.", false);
                            }
                            if danger_button(ui, "Cancel").clicked() {
                                app.cancel_microsoft_login();
                            }
                        });
                    });
                } else if app.ms_login_in_progress {
                    row_card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Complete sign-in in the Microsoft popout window...");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if danger_button(ui, "Cancel").clicked() {
                                    app.cancel_microsoft_login();
                                }
                            });
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        if green_button(ui, "Sign in with Microsoft").clicked() {
                            app.start_microsoft_popout_login();
                        }
                        if ui
                            .button("Device Code")
                            .on_hover_text("Fallback browser code sign-in")
                            .clicked()
                        {
                            app.start_microsoft_device_code_login();
                        }
                    });
                }
            });

            // Offline Profile
            panel_card().show(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new("Offline Account").size(15.0).strong());
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("For singleplayer and LAN play without signing in.")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    let resp = ui.add_sized(
                        [180.0, 28.0],
                        egui::TextEdit::singleline(&mut app.new_offline_username)
                            .hint_text("Username"),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (green_button(ui, "Add").clicked() || enter)
                        && !app.new_offline_username.trim().is_empty()
                    {
                        app.add_offline_account();
                    }
                });
            });
        });

        ui.add_space(14.0);
        ui.label(
            egui::RichText::new(format!("Saved Accounts ({})", app.accounts.len()))
                .size(15.0)
                .strong(),
        );
        ui.add_space(6.0);

        if app.accounts.is_empty() {
            panel_card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("No accounts saved yet.")
                        .color(Palette::TEXT_SECONDARY),
                );
            });
        } else {
            let accounts = app.accounts.clone();
            let active_id = app.settings.active_account_id.clone();
            let mut set_active: Option<String> = None;
            let mut remove_id: Option<String> = None;

            for acc in &accounts {
                let is_active = active_id.as_deref() == Some(&acc.id);
                egui::Frame::none()
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if is_active {
                            Palette::GREEN
                        } else {
                            Palette::BORDER
                        },
                    ))
                    .rounding(Rounding::same(7.0))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if let Some(tex) = app.ensure_account_avatar(ui.ctx(), acc) {
                                ui.add(
                                    egui::Image::new(&tex)
                                        .fit_to_exact_size(Vec2::splat(34.0))
                                        .rounding(Rounding::same(6.0)),
                                );
                            } else {
                                let (av_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                                ui.painter().rect_filled(
                                    av_rect,
                                    Rounding::same(6.0),
                                    Palette::BG_ELEVATED,
                                );
                                let ch = acc
                                    .username
                                    .chars()
                                    .next()
                                    .unwrap_or('?')
                                    .to_uppercase()
                                    .to_string();
                                ui.painter().text(
                                    av_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    ch,
                                    egui::FontId::proportional(15.0),
                                    Palette::TEXT_PRIMARY,
                                );
                            }

                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(&acc.username).strong());
                                    match acc.kind {
                                        AccountKind::Microsoft => {
                                            tag_badge(ui, "Microsoft", Palette::BLUE)
                                        }
                                        AccountKind::Offline => {
                                            tag_badge(ui, "Offline", Palette::TEXT_SECONDARY)
                                        }
                                    }
                                    if is_active {
                                        tag_badge(ui, "Active", Palette::GREEN_BRIGHT);
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(&acc.uuid)
                                        .monospace()
                                        .size(11.0)
                                        .color(Palette::TEXT_MUTED),
                                );
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if danger_button(ui, "Remove").clicked() {
                                        remove_id = Some(acc.id.clone());
                                    }
                                    if !is_active && ui.button("Use").clicked() {
                                        set_active = Some(acc.id.clone());
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }

            if let Some(id) = set_active {
                app.settings.active_account_id = Some(id);
                let _ = app.storage.save_settings(&app.settings);
            }
            if let Some(id) = remove_id {
                app.remove_account(&id);
            }
        }
    });
}
