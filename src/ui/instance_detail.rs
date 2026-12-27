use crate::app::{ActiveTab, InstanceDetailTab, SimpleLauncherApp};
use crate::models::LoaderType;
use crate::storage::Storage;
use crate::ui::theme::{
    danger_button, green_button, loader_color, panel_card, row_card, tag_badge, Palette,
};
use eframe::egui::{self, Color32, Rounding, Stroke, Vec2};

pub fn render_instance_detail(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, instance_id: &str) {
    let Some(idx) = app.instances.iter().position(|i| i.id == instance_id) else {
        app.active_tab = ActiveTab::Home;
        return;
    };

    let inst_snapshot = app.instances[idx].clone();
    let is_running = app.running_instance_id.as_deref() == Some(instance_id);
    let accent =
        Palette::INSTANCE_COLORS[inst_snapshot.icon_color_idx % Palette::INSTANCE_COLORS.len()];

    ui.horizontal(|ui| {
        if ui.button("← Instances").clicked() {
            app.active_tab = ActiveTab::Home;
        }
    });
    ui.add_space(6.0);

    panel_card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut pick_icon_clicked = false;
        ui.horizontal(|ui| {
            let icon_size = Vec2::splat(46.0);
            let icon_resp = if let Some(tex) = app.ensure_instance_icon(ui.ctx(), &inst_snapshot) {
                ui.add(
                    egui::Image::new(&tex)
                        .fit_to_exact_size(icon_size)
                        .rounding(Rounding::same(8.0))
                        .sense(egui::Sense::click()),
                )
            } else {
                let (icon_rect, resp) = ui.allocate_exact_size(icon_size, egui::Sense::click());
                let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34);
                ui.painter().rect_filled(icon_rect, Rounding::same(8.0), bg);
                ui.painter()
                    .rect_stroke(icon_rect, Rounding::same(8.0), Stroke::new(1.0_f32, accent));
                let letter = inst_snapshot
                    .name
                    .chars()
                    .next()
                    .unwrap_or('M')
                    .to_uppercase()
                    .to_string();
                ui.painter().text(
                    icon_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    letter,
                    egui::FontId::proportional(20.0),
                    accent,
                );
                resp
            };
            if icon_resp
                .on_hover_text("Click to upload a custom icon")
                .clicked()
            {
                pick_icon_clicked = true;
            }

            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(&inst_snapshot.name)
                        .size(18.0)
                        .strong()
                        .color(Palette::TEXT_PRIMARY),
                );
                ui.horizontal(|ui| {
                    tag_badge(
                        ui,
                        inst_snapshot.loader.display_name(),
                        loader_color(inst_snapshot.loader),
                    );
                    ui.label(
                        egui::RichText::new(format!("Minecraft {}", inst_snapshot.mc_version))
                            .size(12.5)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    if let Some(ref lv) = inst_snapshot.loader_version {
                        ui.label(
                            egui::RichText::new(format!("·  {}", lv))
                                .size(12.0)
                                .color(Palette::TEXT_MUTED),
                        );
                    }
                    ui.label(
                        egui::RichText::new(format!("·  {}", inst_snapshot.format_play_time()))
                            .size(12.0)
                            .color(Palette::TEXT_MUTED),
                    );
                });
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if is_running {
                    if danger_button(ui, "Stop").clicked() {
                        app.stop_running_game();
                    }
                } else if ui
                    .add_enabled(
                        !app.progress.active && app.running_instance_id.is_none(),
                        egui::Button::new(
                            egui::RichText::new("Play")
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Palette::GREEN)
                        .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                        .min_size(Vec2::new(84.0, 32.0)),
                    )
                    .clicked()
                {
                    app.launch_instance(instance_id);
                }

                if ui.button("Open Folder").clicked() {
                    if let Ok(dir) = app.storage.ensure_instance_dirs(instance_id) {
                        let _ = open::that(dir);
                    }
                }
            });
        });
        if pick_icon_clicked {
            app.pick_custom_icon_for_instance(instance_id);
        }
    });

    ui.add_space(8.0);

    ui.horizontal(|ui| {
        for (tab, label) in [
            (
                InstanceDetailTab::Mods,
                format!("Mods ({})", app.detail_mods.len()),
            ),
            (InstanceDetailTab::Settings, "Settings".to_string()),
        ] {
            let active = app.detail_tab == tab;
            let btn = egui::Button::new(egui::RichText::new(label).color(if active {
                Color32::WHITE
            } else {
                Palette::TEXT_SECONDARY
            }))
            .fill(if active {
                Palette::BG_ELEVATED
            } else {
                Color32::TRANSPARENT
            })
            .stroke(Stroke::new(
                1.0_f32,
                if active {
                    Palette::BORDER_HOVER
                } else {
                    Color32::TRANSPARENT
                },
            ));
            if ui.add(btn).clicked() {
                app.detail_tab = tab;
            }
        }
    });

    ui.add_space(8.0);

    match app.detail_tab {
        InstanceDetailTab::Mods => render_mods_tab(app, ui, &inst_snapshot),
        InstanceDetailTab::Settings => render_instance_settings_tab(app, ui, idx),
    }
}

fn render_mods_tab(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, inst: &crate::models::Instance) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [240.0, 28.0],
            egui::TextEdit::singleline(&mut app.detail_mod_search)
                .hint_text("Filter installed mods..."),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if green_button(ui, "+ Add Mods").clicked() {
                app.open_modrinth_for_instance(&inst.id);
            }
            if ui.button("Add Local .jar").clicked() {
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter("Minecraft Mod JAR", &["jar"])
                    .pick_files()
                {
                    if let Ok(inst_dir) = app.storage.ensure_instance_dirs(&inst.id) {
                        let mods_dir = inst_dir.join("mods");
                        let mut copied = 0;
                        for f in files {
                            if let Some(name) = f.file_name() {
                                if std::fs::copy(&f, mods_dir.join(name)).is_ok() {
                                    copied += 1;
                                }
                            }
                        }
                        app.detail_mods = app.storage.scan_instance_mods(&inst.id);
                        app.push_toast(format!("Added {} mod(s).", copied), false);
                    }
                }
            }
            if ui.button("Refresh").clicked() {
                app.detail_mods = app.storage.scan_instance_mods(&inst.id);
            }
            if ui.button("Mods Folder").clicked() {
                if let Ok(dir) = app.storage.ensure_instance_dirs(&inst.id) {
                    let _ = open::that(dir.join("mods"));
                }
            }
        });
    });

    ui.add_space(8.0);

    if inst.loader == LoaderType::Vanilla {
        row_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(
                    "Vanilla instances do not load mods. Use Fabric, Forge, or NeoForge to run mods.",
                )
                .color(Palette::WARN),
            );
        });
        ui.add_space(6.0);
    }

    let filter = app.detail_mod_search.trim().to_ascii_lowercase();
    let mods_snapshot = app.detail_mods.clone();
    let mut toggle_path = None;
    let mut delete_path = None;

    if mods_snapshot.is_empty() {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new("No mods installed").strong());
                ui.label(
                    egui::RichText::new("Click '+ Add Mods' to browse Modrinth.")
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(24.0);
            });
        });
    } else {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for m in &mods_snapshot {
                if !filter.is_empty()
                    && !m.display_name.to_ascii_lowercase().contains(&filter)
                    && !m.file_name.to_ascii_lowercase().contains(&filter)
                {
                    continue;
                }

                row_card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let mut enabled = m.enabled;
                        if ui.checkbox(&mut enabled, "").changed() {
                            toggle_path = Some(m.path.clone());
                        }

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&m.display_name)
                                        .strong()
                                        .color(if m.enabled {
                                            Palette::TEXT_PRIMARY
                                        } else {
                                            Palette::TEXT_MUTED
                                        }),
                                );
                                if let Some(ref ver) = m.version {
                                    ui.label(
                                        egui::RichText::new(ver)
                                            .size(11.5)
                                            .color(Palette::TEXT_SECONDARY),
                                    );
                                }
                                if !m.enabled {
                                    tag_badge(ui, "Disabled", Palette::TEXT_MUTED);
                                }
                            });

                            let authors_text = if m.authors.is_empty() {
                                String::new()
                            } else {
                                format!("  ·  {}", m.authors.join(", "))
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}  ·  {:.1} KB{}",
                                    m.file_name,
                                    m.file_size as f64 / 1024.0,
                                    authors_text
                                ))
                                .size(11.0)
                                .color(Palette::TEXT_MUTED),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "Remove").clicked() {
                                delete_path = Some(m.path.clone());
                            }
                        });
                    });
                });
                ui.add_space(5.0);
            }
        });
    }

    if let Some(p) = toggle_path {
        if let Err(e) = Storage::toggle_mod_enabled(&p) {
            app.push_toast(format!("Failed toggling mod: {}", e), true);
        } else {
            app.detail_mods = app.storage.scan_instance_mods(&inst.id);
        }
    }
    if let Some(p) = delete_path {
        if let Err(e) = Storage::delete_mod(&p) {
            app.push_toast(format!("Failed deleting mod: {}", e), true);
        } else {
            app.detail_mods = app.storage.scan_instance_mods(&inst.id);
            app.push_toast("Mod removed.", false);
        }
    }
}

fn render_instance_settings_tab(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, idx: usize) {
    let mut dirty = false;
    let mut delete_confirmed = false;
    let inst_id = app.instances[idx].id.clone();

    egui::ScrollArea::vertical().show(ui, |ui| {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("General").size(15.0).strong());
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("Name:");
                if ui
                    .add_sized(
                        [300.0, 26.0],
                        egui::TextEdit::singleline(&mut app.instances[idx].name),
                    )
                    .changed()
                {
                    dirty = true;
                }
            });

            ui.horizontal(|ui| {
                ui.label("Notes:");
                if ui
                    .add_sized(
                        [380.0, 26.0],
                        egui::TextEdit::singleline(&mut app.instances[idx].notes)
                            .hint_text("Optional notes..."),
                    )
                    .changed()
                {
                    dirty = true;
                }
            });

            ui.add_space(6.0);
            let mut upload_icon = false;
            let mut reset_icon = false;
            ui.horizontal(|ui| {
                ui.label("Icon:");
                if ui.button("Upload Custom Icon...").clicked() {
                    upload_icon = true;
                }
                if app.instances[idx].custom_icon.is_some() && ui.button("Reset to Default").clicked() {
                    reset_icon = true;
                }
            });
            if upload_icon {
                app.pick_custom_icon_for_instance(&inst_id);
            }
            if reset_icon {
                app.reset_custom_icon_for_instance(&inst_id);
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);

            ui.label(egui::RichText::new("Memory & Java").size(15.0).strong());
            ui.add_space(4.0);

            let mut use_custom_ram = app.instances[idx].max_ram_mb.is_some();
            if ui.checkbox(&mut use_custom_ram, "Override global RAM settings").changed() {
                if use_custom_ram {
                    app.instances[idx].min_ram_mb = Some(app.settings.min_ram_mb);
                    app.instances[idx].max_ram_mb = Some(app.settings.max_ram_mb);
                } else {
                    app.instances[idx].min_ram_mb = None;
                    app.instances[idx].max_ram_mb = None;
                }
                dirty = true;
            }

            if use_custom_ram {
                let min_r = app.instances[idx]
                    .min_ram_mb
                    .get_or_insert(app.settings.min_ram_mb);
                ui.horizontal(|ui| {
                    ui.label("Min RAM (MB):");
                    if ui.add(egui::Slider::new(min_r, 512..=8192).step_by(256.0)).changed() {
                        dirty = true;
                    }
                });
                let max_r = app.instances[idx]
                    .max_ram_mb
                    .get_or_insert(app.settings.max_ram_mb);
                ui.horizontal(|ui| {
                    ui.label("Max RAM (MB):");
                    if ui
                        .add(egui::Slider::new(max_r, 1024..=16384).step_by(256.0))
                        .changed()
                    {
                        dirty = true;
                    }
                });
            }

            ui.add_space(6.0);
            let mut jvm_str = app.instances[idx]
                .custom_jvm_args
                .clone()
                .unwrap_or_default();
            ui.label("Custom JVM Arguments (blank = default):");
            if ui
                .add_sized(
                    [ui.available_width(), 26.0],
                    egui::TextEdit::singleline(&mut jvm_str).hint_text("-XX:+UseG1GC ..."),
                )
                .changed()
            {
                app.instances[idx].custom_jvm_args = if jvm_str.trim().is_empty() {
                    None
                } else {
                    Some(jvm_str)
                };
                dirty = true;
            }

            ui.add_space(6.0);
            let mut java_str = app.instances[idx]
                .custom_java_path
                .clone()
                .unwrap_or_default();
            ui.label("Custom Java Path (blank = auto):");
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [ui.available_width() - 90.0, 26.0],
                        egui::TextEdit::singleline(&mut java_str)
                            .hint_text(r"C:\Path\to\java.exe"),
                    )
                    .changed()
                {
                    app.instances[idx].custom_java_path = if java_str.trim().is_empty() {
                        None
                    } else {
                        Some(java_str.clone())
                    };
                    dirty = true;
                }
                if ui.button("Browse...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Java Executable", &["exe"])
                        .pick_file()
                    {
                        app.instances[idx].custom_java_path = Some(p.to_string_lossy().to_string());
                        dirty = true;
                    }
                }
            });

            ui.add_space(12.0);
            if green_button(ui, "Save").clicked() {
                dirty = true;
                app.push_toast("Saved.", false);
            }

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if app.confirm_delete_instance_id.as_deref() == Some(&inst_id) {
                    ui.label(
                        egui::RichText::new("Delete this instance and all its files?")
                            .color(Palette::WARN),
                    );
                    if danger_button(ui, "Confirm Delete").clicked() {
                        delete_confirmed = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.confirm_delete_instance_id = None;
                    }
                } else if danger_button(ui, "Delete Instance").clicked() {
                    app.confirm_delete_instance_id = Some(inst_id.clone());
                }
            });
        });
    });

    if dirty {
        let _ = app.storage.save_instances(&app.instances);
    }
    if delete_confirmed {
        app.delete_instance(&inst_id);
    }
}
