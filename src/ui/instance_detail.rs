use crate::api::export::ExportFormat;
use crate::app::{ActiveTab, ContentSort, InstanceDetailTab, SimpleLauncherApp};
use crate::models::{
    format_downloads, Instance, LoaderType, ModrinthProjectType, ModrinthSearchHit, ModrinthSort,
};
use crate::storage::Storage;
use crate::ui::modrinth::render_versions_modal;
use crate::ui::theme::{
    back_arrow_button, draw_cube_icon, draw_download_icon, gear_icon_button, green_button,
    loader_color, panel_card, pill_toggle, row_card, tag_badge, three_dots_menu_button,
    trash_icon_button, Palette,
};
use eframe::egui::{self, Color32, Margin, Pos2, Rounding, Stroke, Vec2};

const INLINE_MOD_CATEGORIES: &[(&str, &str)] = &[
    ("optimization", "Optimization"),
    ("adventure", "Adventure"),
    ("decoration", "Decoration"),
    ("economy", "Economy"),
    ("equipment", "Equipment"),
    ("food", "Food"),
    ("game-mechanics", "Game Mechanics"),
    ("library", "Library"),
    ("magic", "Magic"),
    ("storage", "Storage"),
    ("technology", "Technology"),
    ("utility", "Utility"),
    ("worldgen", "Worldgen"),
];

pub fn render_instance_detail(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, instance_id: &str) {
    let Some(idx) = app.instances.iter().position(|i| i.id == instance_id) else {
        app.active_tab = ActiveTab::Home;
        return;
    };

    let inst = app.instances[idx].clone();

    if app.detail_tab == InstanceDetailTab::AddContent {
        render_inline_add_content(app, ui, &inst);
        if app.modrinth_inspect_hit.is_some() {
            render_versions_modal(app, ui.ctx());
        }
        render_export_and_rename_modals(app, ui.ctx());
        return;
    }

    let is_running = app.running_instance_id.as_deref() == Some(instance_id);
    let accent = Palette::INSTANCE_COLORS[inst.icon_color_idx % Palette::INSTANCE_COLORS.len()];

    // ---- Modrinth-style Top Instance Header ----
    let mut open_settings = false;
    let mut open_rename = false;
    let mut edit_icon = false;
    let mut open_folder = false;
    let mut duplicate_inst = false;
    let mut open_export = false;
    let mut request_delete = false;
    let mut go_home = false;

    ui.horizontal(|ui| {
        // Crisp vector back arrow button
        if back_arrow_button(ui, 32.0)
            .on_hover_text("Back to Instances")
            .clicked()
        {
            go_home = true;
        }

        ui.add_space(4.0);

        // 48x48 rounded instance icon
        let icon_size = Vec2::splat(48.0);
        let icon_resp = if let Some(tex) = app.ensure_instance_icon(ui.ctx(), &inst) {
            ui.add(
                egui::Image::new(&tex)
                    .fit_to_exact_size(icon_size)
                    .rounding(Rounding::same(10.0))
                    .sense(egui::Sense::click()),
            )
        } else {
            let (icon_rect, resp) = ui.allocate_exact_size(icon_size, egui::Sense::click());
            let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34);
            ui.painter().rect_filled(icon_rect, Rounding::same(10.0), bg);
            ui.painter()
                .rect_stroke(icon_rect, Rounding::same(10.0), Stroke::new(1.0_f32, accent));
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
                egui::FontId::proportional(22.0),
                accent,
            );
            resp
        };
        if icon_resp.on_hover_text("Click to change icon").clicked() {
            edit_icon = true;
        }

        ui.add_space(4.0);

        // Title + Modrinth metadata subtitle
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(
                egui::RichText::new(&inst.name)
                    .size(20.0)
                    .strong()
                    .color(Palette::TEXT_PRIMARY),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    egui::RichText::new(format!(
                        "{} {}",
                        inst.loader.display_name(),
                        inst.mc_version
                    ))
                    .size(12.5)
                    .color(Palette::TEXT_SECONDARY),
                );
                ui.label(
                    egui::RichText::new(format!("·  {}", inst.format_play_time()))
                        .size(12.5)
                        .color(Palette::TEXT_MUTED),
                );
                if inst.last_played.is_some() {
                    ui.label(
                        egui::RichText::new(format!("·  Last played {}", inst.format_last_played()))
                            .size(12.5)
                            .color(Palette::TEXT_MUTED),
                    );
                }
            });
        });

        // Right-aligned Play + Settings gear + Three-dots menu
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            // Vector three-dots (⋮) dropdown menu
            three_dots_menu_button(ui, ("detail_header_menu", &inst.id), 34.0, |ui| {
                if ui.button("Edit").clicked() {
                    open_rename = true;
                    ui.close_menu();
                }
                if ui.button("Settings").clicked() {
                    open_settings = true;
                    ui.close_menu();
                }
                if ui.button("Edit icon").clicked() {
                    edit_icon = true;
                    ui.close_menu();
                }
                if ui.button("Open folder").clicked() {
                    open_folder = true;
                    ui.close_menu();
                }
                if ui.button("Duplicate").clicked() {
                    duplicate_inst = true;
                    ui.close_menu();
                }
                if ui.button("Export modpack...").clicked() {
                    open_export = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .button(egui::RichText::new("Delete").color(Palette::DANGER))
                    .clicked()
                {
                    request_delete = true;
                    ui.close_menu();
                }
            });

            // Vector gear / Settings icon button
            let gear_active = app.detail_tab == InstanceDetailTab::Settings;
            if gear_icon_button(ui, gear_active)
                .on_hover_text("Instance Settings")
                .clicked()
            {
                open_settings = true;
            }

            // Primary Play / Stop pill button
            if is_running {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Stop")
                                .size(13.5)
                                .strong()
                                .color(Palette::DANGER),
                        )
                        .fill(Palette::DANGER_BG)
                        .stroke(Stroke::new(1.0_f32, Palette::DANGER))
                        .rounding(Rounding::same(10.0))
                        .min_size(Vec2::new(88.0, 34.0)),
                    )
                    .clicked()
                {
                    app.stop_running_game();
                }
            } else if ui
                .add_enabled(
                    !app.progress.active && app.running_instance_id.is_none(),
                    egui::Button::new(
                        egui::RichText::new("▶  Play")
                            .size(13.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Palette::GREEN)
                    .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                    .rounding(Rounding::same(10.0))
                    .min_size(Vec2::new(88.0, 34.0)),
                )
                .clicked()
            {
                app.launch_instance(instance_id);
            }
        });
    });

    if go_home {
        app.active_tab = ActiveTab::Home;
        return;
    }
    if open_settings {
        app.detail_tab = InstanceDetailTab::Settings;
    }
    if open_rename {
        app.open_rename_modal(&inst.id);
    }
    if edit_icon {
        app.pick_custom_icon_for_instance(&inst.id);
    }
    if open_folder {
        if let Ok(dir) = app.storage.ensure_instance_dirs(&inst.id) {
            let _ = open::that(dir);
        }
    }
    if duplicate_inst {
        app.duplicate_instance(&inst.id);
    }
    if open_export {
        app.open_export_modal(&inst.id, ExportFormat::ModrinthMrpack);
    }
    if request_delete {
        app.confirm_delete_instance_id = Some(inst.id.clone());
        app.detail_tab = InstanceDetailTab::Settings;
    }

    ui.add_space(12.0);

    // ---- Main Modrinth-style Pill Tab Bar (Content | Files | Logs | Settings) ----
    ui.horizontal(|ui| {
        egui::Frame::none()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Rounding::same(20.0))
            .inner_margin(Margin::symmetric(4.0, 4.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (tab, label) in [
                    (InstanceDetailTab::Content, "Content"),
                    (InstanceDetailTab::Files, "Files"),
                    (InstanceDetailTab::Logs, "Logs"),
                    (InstanceDetailTab::Settings, "Settings"),
                ] {
                    let active = app.detail_tab == tab;
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(13.0)
                            .strong()
                            .color(if active {
                                Palette::GREEN_BRIGHT
                            } else {
                                Palette::TEXT_SECONDARY
                            }),
                    )
                    .fill(if active {
                        Palette::GREEN_BG
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if active {
                            Color32::from_rgb(38, 108, 56)
                        } else {
                            Color32::TRANSPARENT
                        },
                    ))
                    .rounding(Rounding::same(16.0))
                    .min_size(Vec2::new(78.0, 28.0));
                    if ui.add(btn).clicked() {
                        app.detail_tab = tab;
                        if tab == InstanceDetailTab::Files {
                            app.refresh_detail_folder_counts(&inst.id);
                        }
                    }
                }
            });
    });

    ui.add_space(12.0);

    match app.detail_tab {
        InstanceDetailTab::Content => render_content_tab(app, ui, &inst),
        InstanceDetailTab::Files => render_files_tab(app, ui, &inst),
        InstanceDetailTab::Logs => render_logs_tab(app, ui),
        InstanceDetailTab::Settings => render_instance_settings_tab(app, ui, idx),
        InstanceDetailTab::AddContent => {}
    }

    render_export_and_rename_modals(app, ui.ctx());
}

fn render_content_tab(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, inst: &Instance) {
    // Row 1: Sub-tabs (Mods | Resource Packs | Data Packs | Shaders) + (+ Add content & Export)
    ui.horizontal(|ui| {
        egui::Frame::none()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::symmetric(3.0, 3.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for ptype in ModrinthProjectType::instance_content_types() {
                    let active = app.detail_content_type == ptype;
                    let btn = egui::Button::new(
                        egui::RichText::new(ptype.display_name())
                            .size(12.5)
                            .color(if active {
                                Palette::GREEN_BRIGHT
                            } else {
                                Palette::TEXT_SECONDARY
                            }),
                    )
                    .fill(if active {
                        Palette::GREEN_BG
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(6.0));
                    if ui.add(btn).clicked() && !active {
                        app.detail_content_type = ptype;
                        app.scan_current_detail_content(&inst.id);
                    }
                }
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // Export Modpack button
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Export")
                            .size(12.5)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(72.0, 30.0)),
                )
                .on_hover_text("Export as Modrinth (.mrpack) or CurseForge (.zip)")
                .clicked()
            {
                app.open_export_modal(&inst.id, ExportFormat::ModrinthMrpack);
            }

            // Primary green "+ Add content" button
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("+ Add content")
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Palette::GREEN)
                    .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(118.0, 30.0)),
                )
                .clicked()
            {
                app.open_inline_add_content(&inst.id, app.detail_content_type);
            }
        });
    });

    ui.add_space(8.0);

    let total_count = app.detail_mods.len();
    let kind_plural = app.detail_content_type.display_name().to_ascii_lowercase();

    // Row 2: Search input + Sort dropdown + Add Local + Refresh
    ui.horizontal(|ui| {
        let search_w = (ui.available_width() - 325.0).max(180.0);
        ui.add_sized(
            [search_w, 30.0],
            egui::TextEdit::singleline(&mut app.detail_mod_search)
                .hint_text(format!("Search {} {}...", total_count, kind_plural)),
        );

        egui::ComboBox::from_id_salt("detail_content_sort")
            .width(105.0)
            .selected_text(app.detail_content_sort.label())
            .show_ui(ui, |ui| {
                for s in [ContentSort::Name, ContentSort::Size, ContentSort::Status] {
                    ui.selectable_value(&mut app.detail_content_sort, s, s.label());
                }
            });

        let add_local_tip = match app.detail_content_type {
            ModrinthProjectType::Mod => "Add local .jar file(s)",
            _ => "Add local .zip file(s)",
        };
        if ui
            .add_sized([86.0, 28.0], egui::Button::new("+ Local file"))
            .on_hover_text(add_local_tip)
            .clicked()
        {
            let exts: &[&str] = match app.detail_content_type {
                ModrinthProjectType::Mod => &["jar"],
                _ => &["zip", "jar"],
            };
            if let Some(files) = rfd::FileDialog::new()
                .add_filter("Minecraft Content", exts)
                .pick_files()
            {
                if let Ok(inst_dir) = app.storage.ensure_instance_dirs(&inst.id) {
                    let target_dir = inst_dir.join(app.detail_content_type.instance_subdir());
                    let _ = std::fs::create_dir_all(&target_dir);
                    let mut copied = 0;
                    for f in files {
                        if let Some(name) = f.file_name() {
                            if std::fs::copy(&f, target_dir.join(name)).is_ok() {
                                copied += 1;
                            }
                        }
                    }
                    app.scan_current_detail_content(&inst.id);
                    app.push_toast(format!("Added {} file(s).", copied), false);
                }
            }
        }

        if ui
            .add_sized([62.0, 28.0], egui::Button::new("Refresh"))
            .on_hover_text("Refresh list")
            .clicked()
        {
            app.scan_current_detail_content(&inst.id);
        }
    });

    ui.add_space(6.0);

    // Row 3: Compact Modrinth filter chips
    let disabled_count = app.detail_mods.iter().filter(|m| !m.enabled).count();
    ui.horizontal(|ui| {
        let active = app.detail_filter_disabled_only;
        let btn = egui::Button::new(
            egui::RichText::new(format!("Disabled ({})", disabled_count))
                .size(12.0)
                .color(if active {
                    Palette::GREEN_BRIGHT
                } else {
                    Palette::TEXT_SECONDARY
                }),
        )
        .fill(if active {
            Palette::GREEN_BG
        } else {
            Palette::BG_SURFACE
        })
        .stroke(Stroke::new(
            1.0_f32,
            if active {
                Palette::GREEN
            } else {
                Palette::BORDER
            },
        ))
        .rounding(Rounding::same(12.0));
        if ui.add(btn).clicked() {
            app.detail_filter_disabled_only = !app.detail_filter_disabled_only;
        }

        if ui
            .add(
                egui::Button::new(
                    egui::RichText::new("Open folder")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                )
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .rounding(Rounding::same(12.0)),
            )
            .clicked()
        {
            if let Ok(dir) = app.storage.ensure_instance_dirs(&inst.id) {
                let _ = open::that(dir.join(app.detail_content_type.instance_subdir()));
            }
        }
    });

    ui.add_space(8.0);

    if inst.loader == LoaderType::Vanilla && app.detail_content_type == ModrinthProjectType::Mod {
        row_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(
                    "Vanilla instances do not load mods. Create a Fabric, Forge, or NeoForge instance to run mods.",
                )
                .color(Palette::WARN),
            );
        });
        ui.add_space(6.0);
    }

    if app.detail_scanning && app.detail_mods.is_empty() {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    egui::RichText::new(format!("Scanning {}...", kind_plural))
                        .color(Palette::TEXT_SECONDARY),
                );
            });
        });
        return;
    }

    // Filter + Sort by index (zero per-frame InstalledMod / icon_bytes clones)
    let filter = app.detail_mod_search.trim().to_ascii_lowercase();
    let mut item_indices: Vec<usize> = app
        .detail_mods
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            if app.detail_filter_disabled_only && m.enabled {
                return false;
            }
            if !filter.is_empty() {
                return m.display_name.to_ascii_lowercase().contains(&filter)
                    || m.file_name.to_ascii_lowercase().contains(&filter)
                    || m.authors
                        .iter()
                        .any(|a| a.to_ascii_lowercase().contains(&filter));
            }
            true
        })
        .map(|(i, _)| i)
        .collect();

    match app.detail_content_sort {
        ContentSort::Name => item_indices.sort_by(|&a, &b| {
            app.detail_mods[a]
                .display_name
                .to_ascii_lowercase()
                .cmp(&app.detail_mods[b].display_name.to_ascii_lowercase())
        }),
        ContentSort::Size => item_indices
            .sort_by(|&a, &b| app.detail_mods[b].file_size.cmp(&app.detail_mods[a].file_size)),
        ContentSort::Status => item_indices.sort_by(|&a, &b| {
            app.detail_mods[b]
                .enabled
                .cmp(&app.detail_mods[a].enabled)
                .then_with(|| {
                    app.detail_mods[a]
                        .display_name
                        .to_ascii_lowercase()
                        .cmp(&app.detail_mods[b].display_name.to_ascii_lowercase())
                })
        }),
    }

    if item_indices.is_empty() {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);
                ui.label(
                    egui::RichText::new(if total_count == 0 {
                        format!("No {} installed", kind_plural)
                    } else {
                        "No matching items".to_string()
                    })
                    .size(15.0)
                    .strong(),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Click '+ Add content' to install directly from Modrinth.")
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(12.0);
                if green_button(ui, "+ Add content").clicked() {
                    app.open_inline_add_content(&inst.id, app.detail_content_type);
                }
                ui.add_space(28.0);
            });
        });
        return;
    }

    // ---- Modrinth-style 3-Column Table (Project | Version | Actions) ----
    let mut toggle_path = None;
    let mut delete_path = None;
    let mut reveal_path = None;

    egui::Frame::none()
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(10.0))
        .show(ui, |ui| {
            let total_w = ui.available_width().max(420.0);
            ui.set_min_width(total_w);
            ui.set_max_width(total_w);

            // Inner row width accounts for 14px left + 14px right frame margins (floating scrollbar)
            let inner_w = (total_w - 28.0).max(380.0);
            let actions_w = 114.0_f32;
            let col_gap = 12.0_f32;
            let version_w = ((inner_w - actions_w - col_gap * 2.0) * 0.40).clamp(160.0, 320.0);
            let project_w = (inner_w - actions_w - version_w - col_gap * 2.0).max(160.0);

            // Table header row (full width, flush-right Actions column)
            egui::Frame::none()
                .fill(Color32::from_rgb(24, 27, 33))
                .rounding(Rounding {
                    nw: 10.0,
                    ne: 10.0,
                    sw: 0.0,
                    se: 0.0,
                })
                .inner_margin(Margin::symmetric(14.0, 9.0))
                .show(ui, |ui| {
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = col_gap;
                        ui.allocate_ui_with_layout(
                            Vec2::new(project_w, 18.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_size(Vec2::new(project_w, 18.0));
                                ui.set_max_width(project_w);
                                ui.label(
                                    egui::RichText::new("Project")
                                        .size(12.0)
                                        .strong()
                                        .color(Palette::TEXT_SECONDARY),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(version_w, 18.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_size(Vec2::new(version_w, 18.0));
                                ui.set_max_width(version_w);
                                ui.label(
                                    egui::RichText::new("Version")
                                        .size(12.0)
                                        .strong()
                                        .color(Palette::TEXT_SECONDARY),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(actions_w, 18.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.set_min_size(Vec2::new(actions_w, 18.0));
                                ui.set_max_width(actions_w);
                                ui.label(
                                    egui::RichText::new("Actions")
                                        .size(12.0)
                                        .strong()
                                        .color(Palette::TEXT_SECONDARY),
                                );
                            },
                        );
                    });
                });

            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .id_salt("content_table_scroll")
                .show_rows(ui, 56.0, item_indices.len(), |ui, row_range| {
                    ui.set_min_width(total_w);
                    for row_i in row_range {
                        let mod_idx = item_indices[row_i];
                        if row_i > 0 {
                            let sep_y = ui.cursor().min.y;
                            let x0 = ui.cursor().min.x;
                            ui.painter().line_segment(
                                [Pos2::new(x0, sep_y), Pos2::new(x0 + total_w, sep_y)],
                                Stroke::new(1.0_f32, Color32::from_rgb(36, 40, 50)),
                            );
                        }

                        let mod_tex = app.ensure_installed_mod_icon_at(ui.ctx(), mod_idx);
                        let m = &app.detail_mods[mod_idx];

                        egui::Frame::none()
                            .inner_margin(Margin::symmetric(14.0, 9.0))
                            .show(ui, |ui| {
                                ui.set_min_width(inner_w);
                                ui.set_max_width(inner_w);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = col_gap;

                                    // Col 1: Real mod/pack icon + title + author (fixed width)
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(project_w, 38.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_size(Vec2::new(project_w, 38.0));
                                            ui.set_max_width(project_w);
                                            ui.spacing_mut().item_spacing.x = 10.0;

                                            let icon_sz = Vec2::splat(36.0);
                                            if let Some(ref tex) = mod_tex {
                                                let tint = if m.enabled {
                                                    Color32::WHITE
                                                } else {
                                                    Color32::from_rgba_unmultiplied(255, 255, 255, 130)
                                                };
                                                ui.add(
                                                    egui::Image::new(tex)
                                                        .fit_to_exact_size(icon_sz)
                                                        .rounding(Rounding::same(7.0))
                                                        .tint(tint),
                                                );
                                            } else {
                                                let (icon_rect, _) = ui.allocate_exact_size(
                                                    icon_sz,
                                                    egui::Sense::hover(),
                                                );
                                                let cube_col = if m.enabled {
                                                    Palette::TEXT_SECONDARY
                                                } else {
                                                    Palette::TEXT_MUTED
                                                };
                                                draw_cube_icon(ui.painter(), icon_rect, cube_col);
                                            }

                                            let text_w = (project_w - 46.0).max(80.0);
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(text_w, 36.0),
                                                egui::Layout::top_down(egui::Align::LEFT),
                                                |ui| {
                                                    ui.set_max_width(text_w);
                                                    ui.spacing_mut().item_spacing.y = 1.0;
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&m.display_name)
                                                                .size(13.5)
                                                                .strong()
                                                                .color(if m.enabled {
                                                                    Palette::TEXT_PRIMARY
                                                                } else {
                                                                    Palette::TEXT_MUTED
                                                                }),
                                                        )
                                                        .truncate(),
                                                    );
                                                    let sub = if !m.authors.is_empty() {
                                                        m.authors.join(", ")
                                                    } else {
                                                        "Uploaded file".to_string()
                                                    };
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(sub)
                                                                .size(11.5)
                                                                .color(Palette::TEXT_MUTED),
                                                        )
                                                        .truncate(),
                                                    );
                                                },
                                            );
                                        },
                                    );

                                    // Col 2: Version + filename (fixed width, aligned on every row)
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(version_w, 38.0),
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.set_min_size(Vec2::new(version_w, 38.0));
                                            ui.set_max_width(version_w);
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            let ver_label = m.version.clone().unwrap_or_else(|| {
                                                format!("{:.1} KB", m.file_size as f64 / 1024.0)
                                            });
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(ver_label)
                                                        .size(12.5)
                                                        .strong()
                                                        .color(if m.enabled {
                                                            Palette::TEXT_PRIMARY
                                                        } else {
                                                            Palette::TEXT_MUTED
                                                        }),
                                                )
                                                .truncate(),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&m.file_name)
                                                        .size(11.0)
                                                        .color(Palette::TEXT_MUTED),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );

                                    // Col 3: Flush-right Modrinth actions: [Toggle] [Trash] [⋮]
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(actions_w, 38.0),
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_size(Vec2::new(actions_w, 38.0));
                                            ui.set_max_width(actions_w);
                                            ui.spacing_mut().item_spacing.x = 7.0;
                                            three_dots_menu_button(
                                                ui,
                                                ("content_row_menu", &m.file_name),
                                                26.0,
                                                |ui| {
                                                    let toggle_lbl = if m.enabled {
                                                        "Disable"
                                                    } else {
                                                        "Enable"
                                                    };
                                                    if ui.button(toggle_lbl).clicked() {
                                                        toggle_path = Some(m.path.clone());
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Open folder").clicked() {
                                                        reveal_path = Some(m.path.clone());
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
                                                        delete_path = Some(m.path.clone());
                                                        ui.close_menu();
                                                    }
                                                },
                                            );

                                            if trash_icon_button(ui, 26.0, Palette::TEXT_SECONDARY)
                                                .on_hover_text("Delete file")
                                                .clicked()
                                            {
                                                delete_path = Some(m.path.clone());
                                            }

                                            let mut enabled = m.enabled;
                                            if pill_toggle(ui, &mut enabled).changed() {
                                                toggle_path = Some(m.path.clone());
                                            }
                                        },
                                    );
                                });
                            });
                    }
                });
        });

    if let Some(p) = toggle_path {
        if let Err(e) = Storage::toggle_mod_enabled(&p) {
            app.push_toast(format!("Failed toggling file: {}", e), true);
        } else {
            app.scan_current_detail_content(&inst.id);
        }
    }
    if let Some(p) = delete_path {
        if let Err(e) = Storage::delete_mod(&p) {
            app.push_toast(format!("Failed deleting file: {}", e), true);
        } else {
            app.scan_current_detail_content(&inst.id);
            app.push_toast("Removed file.", false);
        }
    }
    if let Some(p) = reveal_path {
        if let Some(parent) = p.parent() {
            let _ = open::that(parent);
        }
    }
}

/// Modrinth-style inline "Installing content" screen (zero ads).
fn render_inline_add_content(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, inst: &Instance) {
    let accent = Palette::INSTANCE_COLORS[inst.icon_color_idx % Palette::INSTANCE_COLORS.len()];

    // Top bar: [Back arrow] + Icon + Instance Name + "Fabric 1.21.4 · 26h played · Installing content"
    ui.horizontal(|ui| {
        if back_arrow_button(ui, 32.0)
            .on_hover_text("Back to Content")
            .clicked()
        {
            app.detail_tab = InstanceDetailTab::Content;
            app.scan_current_detail_content(&inst.id);
        }

        ui.add_space(4.0);

        let icon_size = Vec2::splat(42.0);
        if let Some(tex) = app.ensure_instance_icon(ui.ctx(), inst) {
            ui.add(
                egui::Image::new(&tex)
                    .fit_to_exact_size(icon_size)
                    .rounding(Rounding::same(9.0)),
            );
        } else {
            let (icon_rect, _) = ui.allocate_exact_size(icon_size, egui::Sense::hover());
            let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34);
            ui.painter().rect_filled(icon_rect, Rounding::same(9.0), bg);
            ui.painter()
                .rect_stroke(icon_rect, Rounding::same(9.0), Stroke::new(1.0_f32, accent));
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
                egui::FontId::proportional(18.0),
                accent,
            );
        }

        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                egui::RichText::new(&inst.name)
                    .size(18.0)
                    .strong()
                    .color(Palette::TEXT_PRIMARY),
            );
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} {}  ·  {}  ·  Installing content",
                        inst.loader.display_name(),
                        inst.mc_version,
                        inst.format_play_time()
                    ))
                    .size(12.0)
                    .color(Palette::TEXT_SECONDARY),
                );
            });
        });
    });

    ui.add_space(10.0);

    // Sub-tabs: Mods | Resource Packs | Data Packs | Shaders
    let mut trigger_search = false;
    ui.horizontal(|ui| {
        egui::Frame::none()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::symmetric(3.0, 3.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for ptype in ModrinthProjectType::instance_content_types() {
                    let active = app.modrinth_type == ptype;
                    let btn = egui::Button::new(
                        egui::RichText::new(ptype.display_name())
                            .size(12.5)
                            .color(if active {
                                Palette::GREEN_BRIGHT
                            } else {
                                Palette::TEXT_SECONDARY
                            }),
                    )
                    .fill(if active {
                        Palette::GREEN_BG
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(6.0));
                    if ui.add(btn).clicked() && !active {
                        app.modrinth_type = ptype;
                        app.detail_content_type = ptype;
                        app.scan_current_detail_content(&inst.id);
                        trigger_search = true;
                    }
                }
            });
    });

    ui.add_space(8.0);

    // 2-Column Modrinth Layout: Left Results + Right Clean Filter Panel (ZERO ADS)
    let filter_rail_w = 228.0_f32;
    let left_w = (ui.available_width() - filter_rail_w - 14.0).max(360.0);

    let mut install_hit: Option<ModrinthSearchHit> = None;
    let mut inspect_hit: Option<ModrinthSearchHit> = None;
    let mut load_more = false;

    ui.horizontal_top(|ui| {
        // ---- LEFT COLUMN: Search + Results ----
        ui.vertical(|ui| {
            ui.set_width(left_w);

            // Search bar + sort dropdown
            ui.horizontal(|ui| {
                let sw = (left_w - 208.0).max(160.0);
                let resp = ui.add_sized(
                    [sw, 30.0],
                    egui::TextEdit::singleline(&mut app.modrinth_query).hint_text(format!(
                        "Search {}...",
                        app.modrinth_type.display_name().to_ascii_lowercase()
                    )),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    trigger_search = true;
                }

                egui::ComboBox::from_id_salt("inline_modrinth_sort")
                    .width(115.0)
                    .selected_text(app.modrinth_sort.display_name())
                    .show_ui(ui, |ui| {
                        for s in ModrinthSort::all() {
                            if ui
                                .selectable_value(&mut app.modrinth_sort, s, s.display_name())
                                .changed()
                            {
                                trigger_search = true;
                            }
                        }
                    });

                if green_button(ui, "Search").clicked() {
                    trigger_search = true;
                }
            });

            ui.add_space(8.0);

            if let Some(ref err) = app.modrinth_error {
                row_card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(err).color(Palette::DANGER));
                });
                ui.add_space(6.0);
            }

            if app.modrinth_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Searching Modrinth...")
                            .color(Palette::TEXT_SECONDARY),
                    );
                });
            } else {
                let visible_hits: Vec<(usize, bool)> = app
                    .modrinth_hits
                    .iter()
                    .enumerate()
                    .filter_map(|(i, hit)| {
                        let is_installed = app.is_modrinth_hit_installed(hit);
                        if app.inline_hide_installed && is_installed {
                            None
                        } else {
                            Some((i, is_installed))
                        }
                    })
                    .collect();

                let card_inner_w = (left_w - 38.0).max(340.0);
                let right_w = 152.0_f32;
                let info_w = (card_inner_w - 54.0 - right_w - 22.0).max(140.0);
                let has_more = (app.modrinth_hits.len() as u32) < app.modrinth_total_hits;
                let scroll_max_h = if has_more {
                    (ui.available_height() - 40.0).max(160.0)
                } else {
                    ui.available_height().max(160.0)
                };

                if visible_hits.is_empty() {
                    panel_card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.label(
                                egui::RichText::new("No matching results")
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.add_space(24.0);
                        });
                    });
                } else {
                    let mut icons_to_request: Vec<String> = Vec::new();
                    ui.spacing_mut().item_spacing.y = 6.0;
                    egui::ScrollArea::vertical()
                        .id_salt("inline_modrinth_results")
                        .max_height(scroll_max_h)
                        .show_rows(ui, 82.0, visible_hits.len(), |ui, row_range| {
                            for row_i in row_range {
                                let (hit_idx, is_installed) = visible_hits[row_i];
                                let hit = &app.modrinth_hits[hit_idx];

                                if let Some(ref icon_url) = hit.icon_url {
                                    if !icon_url.is_empty()
                                        && !app.icon_textures.contains_key(icon_url)
                                        && !app.icon_in_flight.contains(icon_url)
                                        && !app.icon_failed.contains(icon_url)
                                    {
                                        icons_to_request.push(icon_url.clone());
                                    }
                                }

                                row_card().show(ui, |ui| {
                                    ui.set_min_width(card_inner_w);
                                    ui.set_max_width(card_inner_w);
                                    ui.horizontal(|ui| {
                                        // 54x54 project icon
                                        let icon_sz = Vec2::splat(54.0);
                                        let tex_opt = hit
                                            .icon_url
                                            .as_ref()
                                            .and_then(|u| app.icon_textures.get(u));
                                        if let Some(tex) = tex_opt {
                                            ui.add(
                                                egui::Image::new(tex)
                                                    .fit_to_exact_size(icon_sz)
                                                    .rounding(Rounding::same(8.0)),
                                            );
                                        } else {
                                            let (rect, _) = ui.allocate_exact_size(
                                                icon_sz,
                                                egui::Sense::hover(),
                                            );
                                            draw_cube_icon(
                                                ui.painter(),
                                                rect,
                                                Palette::TEXT_MUTED,
                                            );
                                        }

                                        ui.add_space(6.0);

                                        // Fixed-width middle column so every card has identical length
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(info_w, 62.0),
                                            egui::Layout::top_down(egui::Align::LEFT),
                                            |ui| {
                                                ui.set_min_size(Vec2::new(info_w, 62.0));
                                                ui.set_max_width(info_w);
                                                ui.spacing_mut().item_spacing.y = 3.0;
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&hit.title)
                                                                .size(14.5)
                                                                .strong()
                                                                .color(Palette::TEXT_PRIMARY),
                                                        )
                                                        .truncate(),
                                                    );
                                                    if !hit.author.is_empty() {
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(format!(
                                                                    "by {}",
                                                                    hit.author
                                                                ))
                                                                .size(11.5)
                                                                .color(Palette::TEXT_MUTED),
                                                            )
                                                            .truncate(),
                                                        );
                                                    }
                                                });
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&hit.description)
                                                            .size(12.0)
                                                            .color(Palette::TEXT_SECONDARY),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 5.0;
                                                    for cat in
                                                        hit.display_categories.iter().take(4)
                                                    {
                                                        let col =
                                                            LoaderType::from_modrinth_slug(cat)
                                                                .map(loader_color)
                                                                .unwrap_or(Palette::TEXT_SECONDARY);
                                                        tag_badge(ui, cat, col);
                                                    }
                                                });
                                            },
                                        );

                                        // Fixed flush-right action column
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(right_w, 62.0),
                                            egui::Layout::top_down(egui::Align::RIGHT),
                                            |ui| {
                                                ui.set_min_size(Vec2::new(right_w, 62.0));
                                                ui.set_max_width(right_w);
                                                ui.spacing_mut().item_spacing.y = 5.0;

                                                let installing = app
                                                    .installing_modrinth_ids
                                                    .contains(&hit.project_id);

                                                if is_installed && !installing {
                                                    let installed_btn = egui::Button::new(
                                                        egui::RichText::new("Installed")
                                                            .size(12.5)
                                                            .strong()
                                                            .color(Palette::GREEN_BRIGHT),
                                                    )
                                                    .fill(Palette::GREEN_BG)
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        Color32::from_rgb(38, 108, 56),
                                                    ))
                                                    .rounding(Rounding::same(7.0))
                                                    .min_size(Vec2::new(124.0, 28.0));
                                                    if ui
                                                        .add(installed_btn)
                                                        .on_hover_text(
                                                            "Already installed — click to inspect versions",
                                                        )
                                                        .clicked()
                                                    {
                                                        inspect_hit = Some(hit.clone());
                                                    }
                                                } else {
                                                    let lbl = if installing {
                                                        "Installing..."
                                                    } else {
                                                        "Install"
                                                    };
                                                    let btn = egui::Button::new(
                                                        egui::RichText::new(lbl)
                                                            .size(12.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(Palette::GREEN)
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        Palette::GREEN_BRIGHT,
                                                    ))
                                                    .rounding(Rounding::same(7.0))
                                                    .min_size(Vec2::new(124.0, 28.0));
                                                    if ui.add_enabled(!installing, btn).clicked() {
                                                        install_hit = Some(hit.clone());
                                                    }
                                                }

                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                        if ui.small_button("Versions").clicked() {
                                                            inspect_hit = Some(hit.clone());
                                                        }
                                                        ui.label(
                                                            egui::RichText::new(format_downloads(
                                                                hit.downloads,
                                                            ))
                                                            .size(11.0)
                                                            .color(Palette::TEXT_MUTED),
                                                        );
                                                        draw_download_icon(
                                                            ui,
                                                            12.0,
                                                            Palette::TEXT_MUTED,
                                                        );
                                                    },
                                                );
                                            },
                                        );
                                    });
                                });
                            }
                        });
                    for url in icons_to_request {
                        app.ensure_icon_requested(&url);
                    }
                }

                if has_more {
                    ui.add_space(4.0);
                    ui.vertical_centered(|ui| {
                        if ui.button("Load More").clicked() {
                            load_more = true;
                        }
                    });
                }
            }
        });

        ui.add_space(10.0);

        // ---- RIGHT COLUMN: Modrinth-style Clean Filter Sidebar (ZERO ADS!) ----
        egui::Frame::none()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.set_width(filter_rail_w - 24.0);
                egui::ScrollArea::vertical()
                    .id_salt("inline_filter_rail")
                    .show(ui, |ui| {
                        // Hide already installed toggle
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Hide already installed")
                                    .size(12.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    pill_toggle(ui, &mut app.inline_hide_installed);
                                },
                            );
                        });

                        ui.add_space(12.0);

                        // Game version (locked green pill + Unlock)
                        ui.label(
                            egui::RichText::new("Game version")
                                .size(12.5)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        if !app.inline_unlock_version {
                            ui.horizontal(|ui| {
                                tag_badge(
                                    ui,
                                    &format!("Locked: {}", inst.mc_version),
                                    Palette::GREEN_BRIGHT,
                                );
                                if ui.small_button("Unlock").clicked() {
                                    app.inline_unlock_version = true;
                                }
                            });
                        } else {
                            let ver_txt = if app.modrinth_mc_version_filter.is_empty() {
                                "Any Version".to_string()
                            } else {
                                app.modrinth_mc_version_filter.clone()
                            };
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("inline_mc_ver_combo")
                                    .width(120.0)
                                    .selected_text(ver_txt)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_value(
                                                &mut app.modrinth_mc_version_filter,
                                                String::new(),
                                                "Any Version",
                                            )
                                            .changed()
                                        {
                                            trigger_search = true;
                                        }
                                        for v in app
                                            .mc_versions
                                            .iter()
                                            .filter(|v| v.version_type == "release")
                                            .take(35)
                                        {
                                            if ui
                                                .selectable_value(
                                                    &mut app.modrinth_mc_version_filter,
                                                    v.id.clone(),
                                                    &v.id,
                                                )
                                                .changed()
                                            {
                                                trigger_search = true;
                                            }
                                        }
                                    });
                                if ui.small_button("Lock").clicked() {
                                    app.inline_unlock_version = false;
                                    app.modrinth_mc_version_filter = inst.mc_version.clone();
                                    trigger_search = true;
                                }
                            });
                        }

                        // Loader (locked green pill + Unlock, shown for Mods)
                        if app.modrinth_type == ModrinthProjectType::Mod {
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new("Loader")
                                    .size(12.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            ui.add_space(4.0);
                            if !app.inline_unlock_loader {
                                ui.horizontal(|ui| {
                                    tag_badge(
                                        ui,
                                        &format!("Locked: {}", inst.loader.display_name()),
                                        Palette::GREEN_BRIGHT,
                                    );
                                    if ui.small_button("Unlock").clicked() {
                                        app.inline_unlock_loader = true;
                                    }
                                });
                            } else {
                                let ltxt = app
                                    .modrinth_loader_filter
                                    .map(|l| l.display_name())
                                    .unwrap_or("Any Loader");
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt("inline_loader_combo")
                                        .width(120.0)
                                        .selected_text(ltxt)
                                        .show_ui(ui, |ui| {
                                            if ui
                                                .selectable_value(
                                                    &mut app.modrinth_loader_filter,
                                                    None,
                                                    "Any Loader",
                                                )
                                                .changed()
                                            {
                                                trigger_search = true;
                                            }
                                            for l in [
                                                LoaderType::Fabric,
                                                LoaderType::Forge,
                                                LoaderType::NeoForge,
                                            ] {
                                                if ui
                                                    .selectable_value(
                                                        &mut app.modrinth_loader_filter,
                                                        Some(l),
                                                        l.display_name(),
                                                    )
                                                    .changed()
                                                {
                                                    trigger_search = true;
                                                }
                                            }
                                        });
                                    if ui.small_button("Lock").clicked() {
                                        app.inline_unlock_loader = false;
                                        app.modrinth_loader_filter =
                                            (inst.loader != LoaderType::Vanilla)
                                                .then_some(inst.loader);
                                        trigger_search = true;
                                    }
                                });
                            }
                        }

                        // Environment (Client / Server)
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("Environment")
                                .size(12.5)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if filter_chip(ui, "Client", app.inline_env_client) {
                                app.inline_env_client = !app.inline_env_client;
                                trigger_search = true;
                            }
                            if filter_chip(ui, "Server", app.inline_env_server) {
                                app.inline_env_server = !app.inline_env_server;
                                trigger_search = true;
                            }
                        });

                        // Categories
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Category")
                                    .size(12.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            if !app.inline_categories.is_empty() {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Clear").clicked() {
                                            app.inline_categories.clear();
                                            trigger_search = true;
                                        }
                                    },
                                );
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                            for &(slug, label) in INLINE_MOD_CATEGORIES {
                                let selected =
                                    app.inline_categories.iter().any(|c| c == slug);
                                if filter_chip(ui, label, selected) {
                                    if selected {
                                        app.inline_categories.retain(|c| c != slug);
                                    } else {
                                        app.inline_categories.push(slug.to_string());
                                    }
                                    trigger_search = true;
                                }
                            }
                        });
                    });
            });
    });

    if trigger_search {
        app.trigger_inline_content_search(true);
    }
    if load_more {
        app.trigger_inline_content_search(false);
    }
    if let Some(hit) = install_hit {
        app.quick_install_hit(hit);
    }
    if let Some(hit) = inspect_hit {
        app.open_versions_modal(hit);
    }
}

fn filter_chip(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(11.5)
            .color(if active {
                Palette::GREEN_BRIGHT
            } else {
                Palette::TEXT_SECONDARY
            }),
    )
    .fill(if active {
        Palette::GREEN_BG
    } else {
        Palette::BG_ELEVATED
    })
    .stroke(Stroke::new(
        1.0_f32,
        if active {
            Palette::GREEN
        } else {
            Palette::BORDER
        },
    ))
    .rounding(Rounding::same(6.0));
    ui.add(btn).clicked()
}

fn render_files_tab(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, inst: &Instance) {
    if app.detail_folder_counts_inst.as_deref() != Some(inst.id.as_str()) {
        app.refresh_detail_folder_counts(&inst.id);
    }
    let inst_dir = app.storage.instance_dir(&inst.id);

    panel_card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Instance Files").size(15.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if green_button(ui, "Open Instance Folder").clicked() {
                    let _ = app.storage.ensure_instance_dirs(&inst.id);
                    let _ = open::that(&inst_dir);
                }
                if ui.button("Refresh").clicked() {
                    app.refresh_detail_folder_counts(&inst.id);
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(inst_dir.to_string_lossy().to_string())
                .monospace()
                .size(11.5)
                .color(Palette::TEXT_MUTED),
        );
        ui.add_space(10.0);

        let folders = [
            ("mods", "Mods", "Installed mod .jar files"),
            ("config", "Configs", "Mod configuration files"),
            ("resourcepacks", "Resource Packs", "Texture & resource packs"),
            ("datapacks", "Data Packs", "World data packs"),
            ("shaderpacks", "Shader Packs", "Iris / OptiFine shader packs"),
            ("saves", "Saves", "Singleplayer Minecraft worlds"),
            ("logs", "Logs", "Minecraft latest.log & crash reports"),
        ];

        for (sub, title, desc) in folders {
            let p = inst_dir.join(sub);
            let count = app.detail_folder_counts.get(sub).copied().unwrap_or(0);
            row_card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(egui::RichText::new(title).strong().size(13.5));
                        ui.label(
                            egui::RichText::new(format!("{}  ·  {} item(s)", desc, count))
                                .size(11.5)
                                .color(Palette::TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Open").clicked() {
                            let _ = std::fs::create_dir_all(&p);
                            let _ = open::that(&p);
                        }
                    });
                });
            });
            ui.add_space(5.0);
        }
    });
}

fn render_logs_tab(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [240.0, 28.0],
            egui::TextEdit::singleline(&mut app.console_filter).hint_text("Filter logs..."),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Clear").clicked() {
                app.logs.clear();
            }
            if ui.button("Copy All").clicked() {
                let text = app
                    .logs
                    .iter()
                    .map(|l| format!("[{}] {}", l.timestamp, l.message))
                    .collect::<Vec<_>>()
                    .join("\n");
                ui.output_mut(|o| o.copied_text = text);
                app.push_toast("Copied logs.", false);
            }
        });
    });
    ui.add_space(6.0);

    let q = app.console_filter.trim().to_ascii_lowercase();
    let matching_indices: Vec<usize> = if q.is_empty() {
        (0..app.logs.len()).collect()
    } else {
        app.logs
            .iter()
            .enumerate()
            .filter(|(_, e)| e.message.to_ascii_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    };

    egui::Frame::none()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing.y = 2.0;
            egui::ScrollArea::vertical()
                .id_salt("inst_logs_scroll")
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show_rows(ui, 16.0, matching_indices.len(), |ui, row_range| {
                    for row_i in row_range {
                        let entry = &app.logs[matching_indices[row_i]];
                        let col = match entry.level {
                            crate::models::LogLevel::Error => Palette::DANGER,
                            crate::models::LogLevel::Warn => Palette::WARN,
                            crate::models::LogLevel::System => Palette::GREEN_BRIGHT,
                            crate::models::LogLevel::Info => Palette::TEXT_SECONDARY,
                        };
                        let line = format!("[{}] {}", entry.timestamp, entry.message);
                        let lbl = ui.add(
                            egui::Label::new(
                                egui::RichText::new(&line)
                                    .monospace()
                                    .size(11.5)
                                    .color(col),
                            )
                            .truncate(),
                        );
                        if line.len() > 90 {
                            lbl.on_hover_text(line);
                        }
                    }
                });
        });
}

/// Modrinth-style General Edit section (Name, Duplicate, Delete instance on left; 96×96 Icon + Upload / Randomize / Customize on right — no Update channel).
/// Returns `(dirty, duplicate_clicked, delete_confirmed)`.
fn render_instance_general_edit_block(
    app: &mut SimpleLauncherApp,
    ui: &mut egui::Ui,
    idx: usize,
) -> (bool, bool, bool) {
    let mut dirty = false;
    let mut duplicate_clicked = false;
    let mut delete_confirmed = false;
    let mut upload_icon = false;
    let mut randomize_icon = false;
    let mut reset_icon = false;

    let inst_snapshot = app.instances[idx].clone();
    let inst_id = inst_snapshot.id.clone();
    let accent =
        Palette::INSTANCE_COLORS[inst_snapshot.icon_color_idx % Palette::INSTANCE_COLORS.len()];

    let right_col_w = 228.0_f32;
    let left_col_w = (ui.available_width() - right_col_w - 20.0).max(200.0);

    ui.horizontal_top(|ui| {
        // ---- LEFT COLUMN: Name + Duplicate ----
        ui.vertical(|ui| {
            ui.set_width(left_col_w);

            ui.label(
                egui::RichText::new("Name")
                    .size(14.5)
                    .strong()
                    .color(Palette::TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            if ui
                .add_sized(
                    [left_col_w, 32.0],
                    egui::TextEdit::singleline(&mut app.instances[idx].name)
                        .hint_text("Instance name"),
                )
                .changed()
            {
                dirty = true;
            }

            ui.add_space(14.0);

            ui.label(
                egui::RichText::new("Duplicate")
                    .size(14.5)
                    .strong()
                    .color(Palette::TEXT_PRIMARY),
            );
            ui.add_space(4.0);
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Duplicate")
                            .size(13.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(108.0, 32.0)),
                )
                .clicked()
            {
                duplicate_clicked = true;
            }
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Creates a copy of this instance, including worlds, configs, mods, etc.",
                )
                .size(12.0)
                .color(Palette::TEXT_SECONDARY),
            );
        });

        ui.add_space(16.0);

        // ---- RIGHT COLUMN: 96×96 Icon + Upload / Randomize / Customize ----
        ui.vertical(|ui| {
            ui.set_width(right_col_w);

            ui.horizontal_top(|ui| {
                let icon_size = Vec2::splat(96.0);
                let icon_resp = if let Some(tex) = app.ensure_instance_icon(ui.ctx(), &inst_snapshot)
                {
                    ui.add(
                        egui::Image::new(&tex)
                            .fit_to_exact_size(icon_size)
                            .rounding(Rounding::same(14.0))
                            .sense(egui::Sense::click()),
                    )
                } else {
                    let (icon_rect, resp) =
                        ui.allocate_exact_size(icon_size, egui::Sense::click());
                    let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34);
                    ui.painter()
                        .rect_filled(icon_rect, Rounding::same(14.0), bg);
                    ui.painter().rect_stroke(
                        icon_rect,
                        Rounding::same(14.0),
                        Stroke::new(1.5_f32, accent),
                    );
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
                        egui::FontId::proportional(36.0),
                        accent,
                    );
                    resp
                };
                if icon_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if icon_resp
                    .on_hover_text("Click to upload a custom icon")
                    .clicked()
                {
                    upload_icon = true;
                }

                ui.add_space(8.0);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let btn_sz = Vec2::new(112.0, 28.0);

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Upload")
                                    .size(12.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_ELEVATED)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .rounding(Rounding::same(8.0))
                            .min_size(btn_sz),
                        )
                        .clicked()
                    {
                        upload_icon = true;
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Randomize")
                                    .size(12.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Palette::BG_ELEVATED)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                            .rounding(Rounding::same(8.0))
                            .min_size(btn_sz),
                        )
                        .clicked()
                    {
                        randomize_icon = true;
                    }

                    let cust_active = app.icon_customize_open;
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Customize")
                                    .size(12.5)
                                    .strong()
                                    .color(if cust_active {
                                        Palette::GREEN_BRIGHT
                                    } else {
                                        Palette::TEXT_PRIMARY
                                    }),
                            )
                            .fill(if cust_active {
                                Palette::GREEN_BG
                            } else {
                                Palette::BG_ELEVATED
                            })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if cust_active {
                                    Palette::GREEN
                                } else {
                                    Palette::BORDER
                                },
                            ))
                            .rounding(Rounding::same(8.0))
                            .min_size(btn_sz),
                        )
                        .clicked()
                    {
                        app.icon_customize_open = !app.icon_customize_open;
                    }
                });
            });

            if app.icon_customize_open {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (c_idx, col) in Palette::INSTANCE_COLORS.iter().enumerate() {
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
                        ui.painter()
                            .rect_filled(r.shrink(2.0), Rounding::same(5.0), *col);
                        let is_sel = app.instances[idx].icon_color_idx == c_idx
                            && app.instances[idx].custom_icon.is_none();
                        if is_sel {
                            ui.painter().rect_stroke(
                                r,
                                Rounding::same(6.0),
                                Stroke::new(1.5_f32, Color32::WHITE),
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            if let Some(rel) = app.instances[idx].custom_icon.take() {
                                app.storage.clear_instance_custom_icon(&inst_id, &rel);
                            }
                            app.instance_icon_textures.remove(&inst_id);
                            app.instances[idx].icon_color_idx = c_idx;
                            dirty = true;
                        }
                    }
                    if app.instances[idx].custom_icon.is_some()
                        && ui.small_button("Reset").clicked()
                    {
                        reset_icon = true;
                    }
                });
            }
        });
    });

    ui.add_space(16.0);

    // ---- Delete instance block (matching reference screenshot) ----
    ui.label(
        egui::RichText::new("Delete instance")
            .size(14.5)
            .strong()
            .color(Palette::TEXT_PRIMARY),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if app.confirm_delete_instance_id.as_deref() == Some(&inst_id) {
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Confirm delete")
                            .size(13.0)
                            .strong()
                            .color(Color32::from_rgb(20, 12, 14)),
                    )
                    .fill(Color32::from_rgb(255, 86, 102))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(255, 118, 130)))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(132.0, 32.0)),
                )
                .clicked()
            {
                delete_confirmed = true;
            }
            if ui
                .add_sized([76.0, 32.0], egui::Button::new("Cancel"))
                .clicked()
            {
                app.confirm_delete_instance_id = None;
            }
        } else if ui
            .add(
                egui::Button::new(
                    egui::RichText::new("Delete instance")
                        .size(13.0)
                        .strong()
                        .color(Color32::from_rgb(20, 12, 14)),
                )
                .fill(Color32::from_rgb(255, 86, 102))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(255, 118, 130)))
                .rounding(Rounding::same(8.0))
                .min_size(Vec2::new(136.0, 32.0)),
            )
            .clicked()
        {
            app.confirm_delete_instance_id = Some(inst_id.clone());
        }
    });
    ui.add_space(5.0);
    ui.label(
        egui::RichText::new(
            "Permanently deletes an instance from your device, including your worlds, configs, and all installed content. Be careful, as once you delete an instance there is no way to recover it.",
        )
        .size(12.0)
        .color(Palette::TEXT_SECONDARY),
    );

    if upload_icon {
        app.pick_custom_icon_for_instance(&inst_id);
    }
    if randomize_icon {
        app.randomize_instance_icon(&inst_id);
    }
    if reset_icon {
        app.reset_custom_icon_for_instance(&inst_id);
    }

    (dirty, duplicate_clicked, delete_confirmed)
}

fn render_instance_settings_tab(app: &mut SimpleLauncherApp, ui: &mut egui::Ui, idx: usize) {
    let mut dirty = false;
    let mut duplicate_clicked = false;
    let mut delete_confirmed = false;
    let inst_id = app.instances[idx].id.clone();

    egui::ScrollArea::vertical().show(ui, |ui| {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());

            let (d, dup, del) = render_instance_general_edit_block(app, ui, idx);
            if d {
                dirty = true;
            }
            if dup {
                duplicate_clicked = true;
            }
            if del {
                delete_confirmed = true;
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label("Notes:");
                if ui
                    .add_sized(
                        [400.0, 28.0],
                        egui::TextEdit::singleline(&mut app.instances[idx].notes)
                            .hint_text("Optional notes..."),
                    )
                    .changed()
                {
                    dirty = true;
                }
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            // Export Modpack section right inside Settings too!
            ui.label(egui::RichText::new("Export Modpack").size(15.0).strong());
            ui.label(
                egui::RichText::new(
                    "Package this instance's mods, configs, resource packs, and shaders to share.",
                )
                .size(12.0)
                .color(Palette::TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            let mut open_mrpack_export = false;
            let mut open_cf_export = false;
            ui.horizontal(|ui| {
                if green_button(ui, "Export to Modrinth (.mrpack)").clicked() {
                    open_mrpack_export = true;
                }
                if ui.button("Export to CurseForge (.zip)").clicked() {
                    open_cf_export = true;
                }
            });
            if open_mrpack_export {
                app.open_export_modal(&inst_id, ExportFormat::ModrinthMrpack);
            }
            if open_cf_export {
                app.open_export_modal(&inst_id, ExportFormat::CurseForgeZip);
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            ui.label(egui::RichText::new("Memory & Java").size(15.0).strong());
            ui.add_space(4.0);

            let mut use_custom_ram = app.instances[idx].max_ram_mb.is_some();
            if ui
                .checkbox(&mut use_custom_ram, "Override global RAM settings")
                .changed()
            {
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
                    if ui
                        .add(egui::Slider::new(min_r, 512..=8192).step_by(256.0))
                        .changed()
                    {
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
                        app.instances[idx].custom_java_path =
                            Some(p.to_string_lossy().to_string());
                        dirty = true;
                    }
                }
            });

            ui.add_space(12.0);
            if green_button(ui, "Save Changes").clicked() {
                dirty = true;
                app.push_toast("Saved.", false);
            }
        });
    });

    if dirty {
        let _ = app.storage.save_instances(&app.instances);
    }
    if duplicate_clicked {
        app.duplicate_instance(&inst_id);
    }
    if delete_confirmed {
        app.delete_instance(&inst_id);
    }
}

/// Shared Export Modpack (.mrpack / CurseForge .zip) modal & Rename modal (used from Instance Detail and Home).
pub fn render_export_and_rename_modals(app: &mut SimpleLauncherApp, ctx: &egui::Context) {
    // 1. Export Modpack Modal
    if let Some(inst_id) = app.export_modal_instance_id.clone() {
        let mut open = true;
        let mut do_export = false;

        egui::Window::new("Export Modpack")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(460.0, 415.0))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Export Format")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for fmt in [ExportFormat::ModrinthMrpack, ExportFormat::CurseForgeZip] {
                        let active = app.export_options.format == fmt;
                        let btn = egui::Button::new(
                            egui::RichText::new(fmt.label())
                                .size(12.5)
                                .strong()
                                .color(if active {
                                    Palette::GREEN_BRIGHT
                                } else {
                                    Palette::TEXT_SECONDARY
                                }),
                        )
                        .fill(if active {
                            Palette::GREEN_BG
                        } else {
                            Palette::BG_ELEVATED
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if active {
                                Palette::GREEN
                            } else {
                                Palette::BORDER
                            },
                        ))
                        .min_size(Vec2::new(210.0, 32.0));
                        if ui.add(btn).clicked() {
                            app.export_options.format = fmt;
                        }
                    }
                });

                ui.add_space(6.0);
                let hint = match app.export_options.format {
                    ExportFormat::ModrinthMrpack => {
                        "Creates a standard .mrpack archive matching Modrinth mods automatically and bundling custom files in overrides/."
                    }
                    ExportFormat::CurseForgeZip => {
                        "Creates a CurseForge-compatible .zip modpack with manifest.json, modlist.html, and bundled overrides/."
                    }
                };
                ui.label(egui::RichText::new(hint).size(11.5).color(Palette::TEXT_MUTED));

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Pack Name")
                                .size(11.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        ui.add_sized(
                            [280.0, 26.0],
                            egui::TextEdit::singleline(&mut app.export_options.pack_name),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Version")
                                .size(11.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        ui.add_sized(
                            [135.0, 26.0],
                            egui::TextEdit::singleline(&mut app.export_options.pack_version),
                        );
                    });
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Author")
                                .size(11.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        ui.add_sized(
                            [170.0, 26.0],
                            egui::TextEdit::singleline(&mut app.export_options.author),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Summary (optional)")
                                .size(11.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        ui.add_sized(
                            [245.0, 26.0],
                            egui::TextEdit::singleline(&mut app.export_options.summary),
                        );
                    });
                });

                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Include in Export")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(210.0);
                        ui.checkbox(&mut app.export_options.include_mods, "Mods (enabled)");
                        ui.checkbox(&mut app.export_options.include_configs, "Config files");
                        ui.checkbox(
                            &mut app.export_options.include_resourcepacks,
                            "Resource Packs",
                        );
                    });
                    ui.vertical(|ui| {
                        ui.checkbox(&mut app.export_options.include_shaderpacks, "Shader Packs");
                        ui.checkbox(
                            &mut app.export_options.include_options_txt,
                            "Game settings (options.txt)",
                        );
                        ui.checkbox(&mut app.export_options.include_saves, "Worlds (saves/)");
                    });
                });

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_label = match app.export_options.format {
                            ExportFormat::ModrinthMrpack => "Export .mrpack...",
                            ExportFormat::CurseForgeZip => "Export .zip...",
                        };
                        if ui
                            .add_enabled(
                                !app.progress.active
                                    && !app.export_options.pack_name.trim().is_empty(),
                                egui::Button::new(
                                    egui::RichText::new(btn_label)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Palette::GREEN)
                                .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT)),
                            )
                            .clicked()
                        {
                            do_export = true;
                        }
                        if ui.button("Cancel").clicked() {
                            app.export_modal_instance_id = None;
                        }
                    });
                });
            });

        if do_export {
            let opts = app.export_options.clone();
            app.start_export_modpack(&inst_id, opts);
        } else if !open {
            app.export_modal_instance_id = None;
        }
    }

    // 2. Edit Instance Modal (from ⋮ -> Edit — matches reference screenshot without Update channel)
    if let Some(inst_id) = app.rename_modal_instance_id.clone() {
        if let Some(idx) = app.instances.iter().position(|i| i.id == inst_id) {
            let mut open = true;
            let mut dirty = false;
            let mut duplicate_clicked = false;
            let mut delete_confirmed = false;

            egui::Window::new("Edit Instance")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(620.0, 320.0))
                .show(ctx, |ui| {
                    let (d, dup, del) = render_instance_general_edit_block(app, ui, idx);
                    dirty = d;
                    duplicate_clicked = dup;
                    delete_confirmed = del;

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if green_button(ui, "Done").clicked() {
                                dirty = true;
                                app.rename_modal_instance_id = None;
                            }
                        });
                    });
                });

            if dirty {
                let _ = app.storage.save_instances(&app.instances);
            }
            if duplicate_clicked {
                app.duplicate_instance(&inst_id);
            }
            if delete_confirmed {
                app.rename_modal_instance_id = None;
                app.delete_instance(&inst_id);
            } else if !open {
                app.rename_modal_instance_id = None;
            }
        } else {
            app.rename_modal_instance_id = None;
        }
    }
}
