use crate::app::SimpleLauncherApp;
use crate::ui::theme::{green_button, page_title, panel_card, row_card, tag_badge, Palette};
use crate::updater::APP_VERSION;
use eframe::egui;

pub fn render_settings(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    page_title(ui, "Settings");
    ui.add_space(8.0);

    let mut dirty = false;

    egui::ScrollArea::vertical().show(ui, |ui| {
        // Updates card
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Updates").size(15.0).strong());
                tag_badge(ui, &format!("v{}", APP_VERSION), Palette::TEXT_SECONDARY);
            });
            ui.add_space(6.0);

            if ui
                .checkbox(
                    &mut app.settings.auto_check_updates,
                    "Check for updates automatically on startup",
                )
                .changed()
            {
                dirty = true;
            }

            ui.horizontal(|ui| {
                ui.label("GitHub Repository:");
                if ui
                    .add_sized(
                        [280.0, 26.0],
                        egui::TextEdit::singleline(&mut app.settings.update_repo),
                    )
                    .changed()
                {
                    dirty = true;
                }

                if ui
                    .add_enabled(!app.update_checking, egui::Button::new("Check Now"))
                    .clicked()
                {
                    app.check_for_updates(true);
                }

                if ui.button("Releases Page").clicked() {
                    let url = format!(
                        "https://github.com/{}/releases",
                        app.settings.update_repo.trim()
                    );
                    let _ = open::that(url);
                }
            });

            if app.update_checking {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Checking GitHub Releases...")
                            .size(12.0)
                            .color(Palette::TEXT_SECONDARY),
                    );
                });
            } else if let Some(ref upd) = app.available_update.clone() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Update available: v{}", upd.version))
                            .strong()
                            .color(Palette::GREEN_BRIGHT),
                    );
                    if green_button(ui, "Update & Restart").clicked() {
                        app.start_apply_update(upd.clone());
                    }
                });
            } else if let Some(ref status) = app.update_status_text {
                ui.label(
                    egui::RichText::new(status)
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
            }
        });

        ui.add_space(10.0);

        // Memory & JVM
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Memory & JVM").size(15.0).strong());
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("Min RAM (MB):");
                if ui
                    .add(
                        egui::Slider::new(&mut app.settings.min_ram_mb, 512..=8192)
                            .step_by(256.0),
                    )
                    .changed()
                {
                    if app.settings.max_ram_mb < app.settings.min_ram_mb {
                        app.settings.max_ram_mb = app.settings.min_ram_mb;
                    }
                    dirty = true;
                }
            });

            ui.horizontal(|ui| {
                ui.label("Max RAM (MB):");
                if ui
                    .add(
                        egui::Slider::new(&mut app.settings.max_ram_mb, 1024..=16384)
                            .step_by(256.0),
                    )
                    .changed()
                {
                    if app.settings.min_ram_mb > app.settings.max_ram_mb {
                        app.settings.min_ram_mb = app.settings.max_ram_mb;
                    }
                    dirty = true;
                }
            });

            ui.add_space(4.0);
            ui.label("Default JVM Arguments:");
            if ui
                .add_sized(
                    [ui.available_width(), 26.0],
                    egui::TextEdit::singleline(&mut app.settings.default_jvm_args),
                )
                .changed()
            {
                dirty = true;
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Window Resolution:");
                if ui
                    .add(egui::DragValue::new(&mut app.settings.window_width).range(640..=3840))
                    .changed()
                {
                    dirty = true;
                }
                ui.label("×");
                if ui
                    .add(egui::DragValue::new(&mut app.settings.window_height).range(480..=2160))
                    .changed()
                {
                    dirty = true;
                }
                ui.add_space(16.0);
                ui.label("Max Concurrent Downloads:");
                if ui
                    .add(egui::Slider::new(
                        &mut app.settings.concurrent_downloads,
                        4..=24,
                    ))
                    .changed()
                {
                    dirty = true;
                }
            });
        });

        ui.add_space(10.0);

        // Java Runtime
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Java Runtime").size(15.0).strong());
            ui.add_space(4.0);

            if ui
                .checkbox(
                    &mut app.settings.auto_download_java,
                    "Automatically download Mojang Java runtimes per Minecraft version",
                )
                .changed()
            {
                dirty = true;
            }

            ui.add_space(4.0);
            ui.label("Custom Java Override (optional):");
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [ui.available_width() - 170.0, 26.0],
                        egui::TextEdit::singleline(&mut app.settings.custom_java_path)
                            .hint_text("Auto-managed"),
                    )
                    .changed()
                {
                    dirty = true;
                }
                if ui.button("Browse...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Java Executable", &["exe"])
                        .pick_file()
                    {
                        app.settings.custom_java_path = p.to_string_lossy().to_string();
                        dirty = true;
                    }
                }
                if ui.button("Scan").clicked() {
                    app.refresh_detected_javas();
                }
            });

            if !app.detected_javas.is_empty() {
                ui.add_space(6.0);
                for (label, path) in app.detected_javas.clone() {
                    row_card().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&label).strong());
                            ui.label(
                                egui::RichText::new(path.to_string_lossy().as_ref())
                                    .monospace()
                                    .size(11.0)
                                    .color(Palette::TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Use").clicked() {
                                        app.settings.custom_java_path =
                                            path.to_string_lossy().to_string();
                                        dirty = true;
                                    }
                                },
                            );
                        });
                    });
                }
            }
        });

        ui.add_space(10.0);

        // API Keys (CurseForge & Microsoft)
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Integrations").size(15.0).strong());
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("CurseForge API Key:");
                if ui
                    .add_sized(
                        [320.0, 26.0],
                        egui::TextEdit::singleline(&mut app.settings.curseforge_api_key)
                            .password(true)
                            .hint_text("Optional — from console.curseforge.com"),
                    )
                    .changed()
                {
                    dirty = true;
                }
                if ui.button("Get Key").clicked() {
                    let _ = open::that("https://console.curseforge.com/");
                }
            });

            ui.horizontal(|ui| {
                ui.label("Microsoft Azure Client ID:");
                if ui
                    .add_sized(
                        [320.0, 26.0],
                        egui::TextEdit::singleline(&mut app.settings.azure_client_id)
                            .hint_text("Optional — for Microsoft Account sign-in"),
                    )
                    .changed()
                {
                    dirty = true;
                }
            });
        });

        ui.add_space(10.0);

        // Data folder
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Storage").size(15.0).strong());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(app.storage.root.to_string_lossy().as_ref())
                        .monospace()
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
                if ui.button("Open Folder").clicked() {
                    let _ = open::that(&app.storage.root);
                }
            });
        });
    });

    if dirty {
        let _ = app.storage.save_settings(&app.settings);
    }
}
