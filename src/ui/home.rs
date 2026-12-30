use crate::api::export::ExportFormat;
use crate::app::{ActiveTab, InstanceDetailTab, SimpleLauncherApp};
use crate::models::LoaderType;
use crate::ui::instance_detail::render_export_and_rename_modals;
use crate::ui::theme::{
    green_button, loader_color, page_title, panel_card, tag_badge, three_dots_menu_button, Palette,
};
use eframe::egui::{self, Color32, Margin, Rounding, Stroke, Vec2};

pub fn render_home(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    // Compact single-row toolbar
    ui.horizontal(|ui| {
        page_title(ui, "Instances");

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if green_button(ui, "+ New Instance").clicked() {
                app.open_create_modal();
            }
            if ui
                .button("Import Pack")
                .on_hover_text("Import a Modrinth (.mrpack) or CurseForge (.zip) modpack")
                .clicked()
            {
                app.import_local_pack_dialog();
            }
            ui.add_sized(
                [210.0, 28.0],
                egui::TextEdit::singleline(&mut app.home_search).hint_text("Search instances..."),
            );
        });
    });

    ui.add_space(6.0);

    // Compact loader filter bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (label, filter) in [
            ("All", None),
            ("Vanilla", Some(LoaderType::Vanilla)),
            ("Fabric", Some(LoaderType::Fabric)),
            ("Forge", Some(LoaderType::Forge)),
            ("NeoForge", Some(LoaderType::NeoForge)),
        ] {
            let active = app.home_loader_filter == filter;
            let btn = egui::Button::new(
                egui::RichText::new(label)
                    .size(12.0)
                    .color(if active {
                        Color32::WHITE
                    } else {
                        Palette::TEXT_SECONDARY
                    }),
            )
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
            ))
            .rounding(Rounding::same(5.0));
            if ui.add(btn).clicked() {
                app.home_loader_filter = filter;
            }
        }
    });

    ui.add_space(10.0);

    let query = app.home_search.trim().to_ascii_lowercase();
    let filtered_indices: Vec<usize> = app
        .instances
        .iter()
        .enumerate()
        .filter(|(_, inst)| {
            if let Some(lf) = app.home_loader_filter {
                if inst.loader != lf {
                    return false;
                }
            }
            if !query.is_empty() {
                return inst.name.to_ascii_lowercase().contains(&query)
                    || inst.mc_version.to_ascii_lowercase().contains(&query)
                    || inst
                        .loader
                        .display_name()
                        .to_ascii_lowercase()
                        .contains(&query);
            }
            true
        })
        .map(|(i, _)| i)
        .collect();

    if filtered_indices.is_empty() {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(32.0);
                if let Some(ref logo) = app.logo_texture {
                    ui.add(
                        egui::Image::new(logo)
                            .fit_to_exact_size(Vec2::splat(48.0))
                            .rounding(Rounding::same(10.0)),
                    );
                    ui.add_space(10.0);
                }
                ui.label(
                    egui::RichText::new(if app.instances.is_empty() {
                        "No instances yet"
                    } else {
                        "No matching instances"
                    })
                    .size(16.0)
                    .strong(),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Create an instance or download a modpack from Browse Mods.",
                    )
                    .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 250.0).max(0.0) * 0.5);
                    if green_button(ui, "+ New Instance").clicked() {
                        app.open_create_modal();
                    }
                    if ui.button("Browse Modpacks").clicked() {
                        app.modrinth_type = crate::models::ModrinthProjectType::Modpack;
                        app.active_tab = ActiveTab::Browse;
                        app.trigger_modrinth_search(true);
                    }
                });
                ui.add_space(32.0);
            });
        });
    } else {
        let mut launch_id: Option<String> = None;
        let mut stop_clicked = false;
        let mut open_detail_id: Option<String> = None;
        let mut open_settings_id: Option<String> = None;
        let mut rename_id: Option<String> = None;
        let mut edit_icon_id: Option<String> = None;
        let mut duplicate_id: Option<String> = None;
        let mut export_id: Option<String> = None;
        let mut delete_id: Option<String> = None;
        let mut open_folder_id: Option<String> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            let avail_w = ui.available_width();
            let card_min_w = 275.0;
            let cols = ((avail_w / (card_min_w + 10.0)).floor() as usize).max(1);
            let card_w = ((avail_w - (cols.saturating_sub(1) as f32) * 10.0) / cols as f32)
                .max(230.0);

            // Pre-warm custom icons for visible instances once (zero disk I/O after first load)
            for &idx in &filtered_indices {
                if app.instances[idx].custom_icon.is_some()
                    && !app.instance_icon_textures.contains_key(&app.instances[idx].id)
                    && !app.instance_icon_failed.contains(&app.instances[idx].id)
                {
                    let inst_snap = app.instances[idx].clone();
                    let _ = app.ensure_instance_icon(ui.ctx(), &inst_snap);
                }
            }

            for chunk in filtered_indices.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for &idx in chunk {
                        let inst = &app.instances[idx];
                        let accent = Palette::INSTANCE_COLORS
                            [inst.icon_color_idx % Palette::INSTANCE_COLORS.len()];
                        let is_running = app.running_instance_id.as_deref() == Some(&inst.id);
                        let is_busy = app.progress.active;
                        let mod_count = app
                            .instance_mod_counts
                            .get(&inst.id)
                            .copied()
                            .unwrap_or(0);
                        let icon_tex = app.instance_icon_textures.get(&inst.id).cloned();

                        let mut card_frame = egui::Frame::none()
                            .fill(Palette::BG_SURFACE)
                            .stroke(Stroke::new(
                                1.0_f32,
                                if is_running {
                                    Palette::GREEN
                                } else {
                                    Palette::BORDER
                                },
                            ))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::same(12.0))
                            .begin(ui);

                        let mut play_rect = egui::Rect::NOTHING;
                        let mut dots_rect = egui::Rect::NOTHING;
                        let mut child_btn_clicked = false;

                        {
                            let ui = &mut card_frame.content_ui;
                            ui.style_mut().interaction.selectable_labels = false;
                            ui.vertical(|ui| {
                                ui.set_width(card_w - 24.0);

                                // Top header: icon + instance name + loader/version
                                ui.horizontal(|ui| {
                                    let icon_size = Vec2::splat(44.0);
                                    if let Some(ref tex) = icon_tex {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .fit_to_exact_size(icon_size)
                                                .rounding(Rounding::same(8.0)),
                                        );
                                    } else {
                                        let (icon_rect, _) = ui
                                            .allocate_exact_size(icon_size, egui::Sense::hover());
                                        let bg = Color32::from_rgba_unmultiplied(
                                            accent.r(),
                                            accent.g(),
                                            accent.b(),
                                            32,
                                        );
                                        ui.painter().rect_filled(
                                            icon_rect,
                                            Rounding::same(8.0),
                                            bg,
                                        );
                                        ui.painter().rect_stroke(
                                            icon_rect,
                                            Rounding::same(8.0),
                                            Stroke::new(1.0_f32, accent),
                                        );
                                        let letter = inst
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
                                            egui::FontId::proportional(19.0),
                                            accent,
                                        );
                                    }

                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 3.0;
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&inst.name)
                                                    .size(14.5)
                                                    .strong()
                                                    .color(Palette::TEXT_PRIMARY),
                                            )
                                            .truncate(),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            tag_badge(
                                                ui,
                                                inst.loader.display_name(),
                                                loader_color(inst.loader),
                                            );
                                            ui.label(
                                                egui::RichText::new(&inst.mc_version)
                                                    .size(12.0)
                                                    .color(Palette::TEXT_SECONDARY),
                                            );
                                        });
                                    });
                                });

                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} mod{}  ·  {}",
                                        mod_count,
                                        if mod_count == 1 { "" } else { "s" },
                                        inst.format_play_time()
                                    ))
                                    .size(11.5)
                                    .color(Palette::TEXT_MUTED),
                                );

                                ui.add_space(10.0);

                                // Bottom action row: Play/Stop + vector Three-dots menu (rest of card opens instance)
                                ui.horizontal(|ui| {
                                    if is_running {
                                        let resp = ui.add(
                                            egui::Button::new(
                                                egui::RichText::new("Stop")
                                                    .strong()
                                                    .color(Palette::DANGER),
                                            )
                                            .fill(Palette::DANGER_BG)
                                            .stroke(Stroke::new(1.0_f32, Palette::DANGER))
                                            .min_size(Vec2::new(76.0, 28.0)),
                                        );
                                        play_rect = resp.rect;
                                        if resp.clicked() {
                                            stop_clicked = true;
                                            child_btn_clicked = true;
                                        }
                                    } else {
                                        let play_btn = egui::Button::new(
                                            egui::RichText::new("Play")
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(Palette::GREEN)
                                        .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                                        .min_size(Vec2::new(76.0, 28.0));
                                        let resp = ui.add_enabled(
                                            !is_busy && app.running_instance_id.is_none(),
                                            play_btn,
                                        );
                                        play_rect = resp.rect;
                                        if resp.clicked() {
                                            launch_id = Some(inst.id.clone());
                                            child_btn_clicked = true;
                                        }
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let dots_inner = ui.horizontal(|ui| {
                                                three_dots_menu_button(
                                                    ui,
                                                    ("home_inst_menu", &inst.id),
                                                    28.0,
                                                    |ui| {
                                                        if ui.button("Edit").clicked() {
                                                            rename_id = Some(inst.id.clone());
                                                            ui.close_menu();
                                                        }
                                                        if ui.button("Settings").clicked() {
                                                            open_settings_id =
                                                                Some(inst.id.clone());
                                                            ui.close_menu();
                                                        }
                                                        if ui.button("Edit icon").clicked() {
                                                            edit_icon_id = Some(inst.id.clone());
                                                            ui.close_menu();
                                                        }
                                                        if ui.button("Open folder").clicked() {
                                                            open_folder_id = Some(inst.id.clone());
                                                            ui.close_menu();
                                                        }
                                                        if ui.button("Duplicate").clicked() {
                                                            duplicate_id = Some(inst.id.clone());
                                                            ui.close_menu();
                                                        }
                                                        if ui.button("Export modpack...").clicked()
                                                        {
                                                            export_id = Some(inst.id.clone());
                                                            ui.close_menu();
                                                        }
                                                        ui.separator();
                                                        if ui
                                                            .button(
                                                                egui::RichText::new("Delete")
                                                                    .color(Palette::DANGER),
                                                            )
                                                            .clicked()
                                                        {
                                                            delete_id = Some(inst.id.clone());
                                                            ui.close_menu();
                                                        }
                                                    },
                                                );
                                            });
                                            dots_rect = dots_inner.response.rect;
                                        },
                                    );
                                });
                            });
                        }

                        let card_resp = card_frame.allocate_space(ui);
                        let card_rect = card_resp.rect;
                        let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                        let over_child_btn = pointer_pos
                            .map(|p| play_rect.contains(p) || dots_rect.contains(p))
                            .unwrap_or(false);
                        let popup_open = ui.memory(|m| m.any_popup_open());
                        let card_hovered =
                            !popup_open && !over_child_btn && ui.rect_contains_pointer(card_rect);

                        if card_hovered {
                            card_frame.frame.fill = Color32::from_rgb(33, 37, 46);
                            card_frame.frame.stroke = Stroke::new(
                                1.0_f32,
                                if is_running {
                                    Palette::GREEN_BRIGHT
                                } else {
                                    Palette::BORDER_HOVER
                                },
                            );
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            if !child_btn_clicked && ui.input(|i| i.pointer.primary_clicked()) {
                                open_detail_id = Some(inst.id.clone());
                            }
                        }

                        card_frame.paint(ui);
                    }
                });
                ui.add_space(10.0);
            }
        });

        if stop_clicked {
            app.stop_running_game();
        }
        if let Some(id) = launch_id {
            app.launch_instance(&id);
        }
        if let Some(id) = open_detail_id {
            app.open_instance_detail(&id);
        }
        if let Some(id) = open_settings_id {
            app.open_instance_detail(&id);
            app.detail_tab = InstanceDetailTab::Settings;
        }
        if let Some(id) = rename_id {
            app.open_rename_modal(&id);
        }
        if let Some(id) = edit_icon_id {
            app.pick_custom_icon_for_instance(&id);
        }
        if let Some(id) = duplicate_id {
            app.duplicate_instance(&id);
        }
        if let Some(id) = export_id {
            app.open_export_modal(&id, ExportFormat::ModrinthMrpack);
        }
        if let Some(id) = delete_id {
            app.open_instance_detail(&id);
            app.confirm_delete_instance_id = Some(id);
            app.detail_tab = InstanceDetailTab::Settings;
        }
        if let Some(id) = open_folder_id {
            if let Ok(dir) = app.storage.ensure_instance_dirs(&id) {
                let _ = open::that(dir);
            }
        }
    }

    if app.show_create_modal {
        render_create_instance_modal(app, ui.ctx());
    }
    render_export_and_rename_modals(app, ui.ctx());
}

fn render_create_instance_modal(app: &mut SimpleLauncherApp, ctx: &egui::Context) {
    let mut open = app.show_create_modal;
    egui::Window::new("New Instance")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(450.0, 425.0))
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new("Name")
                    .size(12.0)
                    .color(Palette::TEXT_SECONDARY),
            );
            ui.add_sized(
                [ui.available_width(), 28.0],
                egui::TextEdit::singleline(&mut app.create_name)
                    .hint_text("e.g. Survival 1.21.1"),
            );

            ui.add_space(10.0);

            ui.label(
                egui::RichText::new("Loader")
                    .size(12.0)
                    .color(Palette::TEXT_SECONDARY),
            );
            ui.horizontal(|ui| {
                let mut loader_changed = false;
                for loader in LoaderType::all() {
                    let selected = app.create_loader == loader;
                    let col = loader_color(loader);
                    let btn = egui::Button::new(
                        egui::RichText::new(loader.display_name()).color(if selected {
                            col
                        } else {
                            Palette::TEXT_SECONDARY
                        }),
                    )
                    .fill(if selected {
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28)
                    } else {
                        Palette::BG_ELEVATED
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected { col } else { Palette::BORDER },
                    ))
                    .min_size(Vec2::new(98.0, 30.0));
                    if ui.add(btn).clicked() && !selected {
                        app.create_loader = loader;
                        loader_changed = true;
                    }
                }
                if loader_changed {
                    app.refresh_create_loader_versions();
                }
            });

            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Minecraft Version")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(&mut app.settings.show_snapshots, "Snapshots");
                });
            });

            if app.mc_versions_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading versions...");
                });
            } else {
                let mut mc_changed = false;
                let versions: Vec<String> = app
                    .mc_versions
                    .iter()
                    .filter(|v| app.settings.show_snapshots || v.version_type == "release")
                    .map(|v| v.id.clone())
                    .collect();

                if app.create_mc_version.is_empty() {
                    if let Some(first) = versions.first() {
                        app.create_mc_version = first.clone();
                        mc_changed = true;
                    }
                }

                egui::ComboBox::from_id_salt("create_mc_ver")
                    .width(ui.available_width())
                    .selected_text(&app.create_mc_version)
                    .show_ui(ui, |ui| {
                        for v in &versions {
                            if ui
                                .selectable_value(&mut app.create_mc_version, v.clone(), v)
                                .changed()
                            {
                                mc_changed = true;
                            }
                        }
                    });

                if mc_changed {
                    app.refresh_create_loader_versions();
                }
            }

            if app.create_loader != LoaderType::Vanilla {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(format!("{} Version", app.create_loader.display_name()))
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );

                if app.create_loader_versions_loading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Loading loader builds...");
                    });
                } else if app.create_loader_versions.is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "No {} builds available for {}.",
                            app.create_loader.display_name(),
                            app.create_mc_version
                        ))
                        .size(12.0)
                        .color(Palette::WARN),
                    );
                } else {
                    let selected_label = app
                        .create_loader_versions
                        .iter()
                        .find(|o| o.version == app.create_loader_version)
                        .map(|o| o.label.clone())
                        .unwrap_or_else(|| app.create_loader_version.clone());
                    egui::ComboBox::from_id_salt("create_loader_ver")
                        .width(ui.available_width())
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for opt in &app.create_loader_versions {
                                ui.selectable_value(
                                    &mut app.create_loader_version,
                                    opt.version.clone(),
                                    &opt.label,
                                );
                            }
                        });
                }
            }

            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Icon")
                    .size(12.0)
                    .color(Palette::TEXT_SECONDARY),
            );
            ui.horizontal(|ui| {
                for (idx, col) in Palette::INSTANCE_COLORS.iter().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
                    ui.painter()
                        .rect_filled(rect.shrink(3.0), Rounding::same(4.0), *col);
                    if app.create_color_idx == idx && app.create_custom_icon_path.is_none() {
                        ui.painter().rect_stroke(
                            rect.shrink(1.0),
                            Rounding::same(5.0),
                            Stroke::new(1.5_f32, Color32::WHITE),
                        );
                    }
                    if resp.clicked() {
                        app.create_color_idx = idx;
                        app.create_custom_icon_path = None;
                    }
                }

                ui.add_space(8.0);
                if ui.button("Upload Icon...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Image", &["png", "jpg", "jpeg", "webp", "gif"])
                        .pick_file()
                    {
                        app.create_custom_icon_path = Some(p);
                    }
                }
                if app.create_custom_icon_path.is_some() && ui.button("Clear").clicked() {
                    app.create_custom_icon_path = None;
                }
            });
            if let Some(ref icon_p) = app.create_custom_icon_path {
                let name = icon_p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                ui.label(
                    egui::RichText::new(format!("Custom icon: {}", name))
                        .size(11.5)
                        .color(Palette::GREEN_BRIGHT),
                );
            }

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_create = !app.create_mc_version.is_empty()
                        && (app.create_loader == LoaderType::Vanilla
                            || !app.create_loader_version.is_empty());
                    if ui
                        .add_enabled(
                            can_create,
                            egui::Button::new(
                                egui::RichText::new("Create")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Palette::GREEN)
                            .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT)),
                        )
                        .clicked()
                    {
                        app.confirm_create_instance();
                    }
                    if ui.button("Cancel").clicked() {
                        app.show_create_modal = false;
                    }
                });
            });
        });

    if !open {
        app.show_create_modal = false;
    }
}
