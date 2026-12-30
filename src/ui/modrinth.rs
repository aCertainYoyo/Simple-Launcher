use crate::app::SimpleLauncherApp;
use crate::models::{
    format_downloads, LoaderType, ModrinthProjectType, ModrinthSearchHit, ModrinthSort,
};
use crate::ui::theme::{
    draw_cube_icon, draw_download_icon, green_button, loader_color, page_title, panel_card,
    row_card, tag_badge, Palette,
};
use eframe::egui::{self, Color32, Rounding, Stroke, Vec2};

pub fn render_browse(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    // Top row: title + target instance selector
    ui.horizontal_wrapped(|ui| {
        page_title(ui, "Modrinth");

        if app.modrinth_type != ModrinthProjectType::Modpack {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let current_name = app
                    .modrinth_target_instance_id
                    .as_ref()
                    .and_then(|id| app.instances.iter().find(|i| &i.id == id))
                    .map(|i| format!("{} ({} {})", i.name, i.loader.display_name(), i.mc_version))
                    .unwrap_or_else(|| "Select instance...".to_string());

                let mut changed_target: Option<String> = None;
                egui::ComboBox::from_id_salt("browse_target_inst")
                    .width(220.0)
                    .selected_text(current_name)
                    .show_ui(ui, |ui| {
                        for inst in &app.instances {
                            let label = format!(
                                "{} ({} {})",
                                inst.name,
                                inst.loader.display_name(),
                                inst.mc_version
                            );
                            let selected =
                                app.modrinth_target_instance_id.as_deref() == Some(&inst.id);
                            if ui.selectable_label(selected, label).clicked() {
                                changed_target = Some(inst.id.clone());
                            }
                        }
                    });
                ui.label(
                    egui::RichText::new("Target:")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
                if let Some(new_id) = changed_target {
                    app.select_modrinth_target_instance(&new_id);
                    app.trigger_modrinth_search(true);
                }
            });
        }
    });

    ui.add_space(6.0);

    // Content type tabs
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for ptype in ModrinthProjectType::all() {
            let active = app.modrinth_type == ptype;
            let btn = egui::Button::new(
                egui::RichText::new(ptype.display_name())
                    .size(12.5)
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
            if ui.add(btn).clicked() && !active {
                app.modrinth_type = ptype;
                app.trigger_modrinth_search(true);
            }
        }
    });

    ui.add_space(8.0);

    // Search + filter bar
    panel_card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let resp = ui.add_sized(
                [270.0, 28.0],
                egui::TextEdit::singleline(&mut app.modrinth_query)
                    .hint_text("Search Modrinth (e.g. Sodium, Iris, Create)..."),
            );
            let enter_pressed = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            let mut should_search = enter_pressed;
            egui::ComboBox::from_id_salt("browse_sort")
                .width(120.0)
                .selected_text(app.modrinth_sort.display_name())
                .show_ui(ui, |ui| {
                    for s in ModrinthSort::all() {
                        if ui
                            .selectable_value(&mut app.modrinth_sort, s, s.display_name())
                            .changed()
                        {
                            should_search = true;
                        }
                    }
                });

            if matches!(
                app.modrinth_type,
                ModrinthProjectType::Mod | ModrinthProjectType::Modpack
            ) {
                let loader_text = app
                    .modrinth_loader_filter
                    .map(|l| l.display_name())
                    .unwrap_or("Any Loader");
                egui::ComboBox::from_id_salt("browse_loader")
                    .width(110.0)
                    .selected_text(loader_text)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(&mut app.modrinth_loader_filter, None, "Any Loader")
                            .changed()
                        {
                            should_search = true;
                        }
                        for l in [LoaderType::Fabric, LoaderType::Forge, LoaderType::NeoForge] {
                            if ui
                                .selectable_value(
                                    &mut app.modrinth_loader_filter,
                                    Some(l),
                                    l.display_name(),
                                )
                                .changed()
                            {
                                should_search = true;
                            }
                        }
                    });
            }

            let ver_text = if app.modrinth_mc_version_filter.is_empty() {
                "Any Version".to_string()
            } else {
                app.modrinth_mc_version_filter.clone()
            };
            egui::ComboBox::from_id_salt("browse_mc_ver")
                .width(115.0)
                .selected_text(ver_text)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(
                            &mut app.modrinth_mc_version_filter,
                            String::new(),
                            "Any Version",
                        )
                        .changed()
                    {
                        should_search = true;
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
                            should_search = true;
                        }
                    }
                });

            if green_button(ui, "Search").clicked() {
                should_search = true;
            }

            if should_search {
                app.trigger_modrinth_search(true);
            }
        });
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
            ui.label(egui::RichText::new("Searching Modrinth...").color(Palette::TEXT_SECONDARY));
        });
        return;
    }

    if app.modrinth_hits.is_empty() {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new("No results found").strong());
                ui.label(
                    egui::RichText::new("Try adjusting your search query or filters.")
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(24.0);
            });
        });
        return;
    }

    ui.label(
        egui::RichText::new(format!(
            "{} of {} results",
            app.modrinth_hits.len(),
            app.modrinth_total_hits
        ))
        .size(11.5)
        .color(Palette::TEXT_MUTED),
    );
    ui.add_space(4.0);

    let hit_count = app.modrinth_hits.len();
    let has_more = (hit_count as u32) < app.modrinth_total_hits;
    let mut install_hit: Option<ModrinthSearchHit> = None;
    let mut inspect_hit: Option<ModrinthSearchHit> = None;
    let mut load_more = false;
    let mut icons_to_request: Vec<String> = Vec::new();

    let card_inner_w = (ui.available_width() - 36.0).max(360.0);
    let right_w = 152.0_f32;
    let info_w = (card_inner_w - 52.0 - right_w - 22.0).max(160.0);
    let scroll_max_h = if has_more {
        (ui.available_height() - 40.0).max(160.0)
    } else {
        ui.available_height().max(160.0)
    };

    ui.spacing_mut().item_spacing.y = 6.0;
    egui::ScrollArea::vertical()
        .id_salt("standalone_modrinth_scroll")
        .max_height(scroll_max_h)
        .show_rows(ui, 80.0, hit_count, |ui, row_range| {
            for idx in row_range {
                let hit = &app.modrinth_hits[idx];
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
                        let icon_size = Vec2::splat(52.0);
                        let tex_opt = hit
                            .icon_url
                            .as_ref()
                            .and_then(|u| app.icon_textures.get(u));
                        if let Some(tex) = tex_opt {
                            ui.add(
                                egui::Image::new(tex)
                                    .fit_to_exact_size(icon_size)
                                    .rounding(Rounding::same(8.0)),
                            );
                        } else {
                            let (rect, _) =
                                ui.allocate_exact_size(icon_size, egui::Sense::hover());
                            draw_cube_icon(ui.painter(), rect, Palette::TEXT_MUTED);
                        }

                        ui.add_space(6.0);

                        ui.allocate_ui_with_layout(
                            Vec2::new(info_w, 60.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_min_size(Vec2::new(info_w, 60.0));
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
                                                egui::RichText::new(format!("by {}", hit.author))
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
                                    for cat in hit.categories.iter().take(4) {
                                        let col = LoaderType::from_modrinth_slug(cat)
                                            .map(loader_color)
                                            .unwrap_or(Palette::TEXT_SECONDARY);
                                        tag_badge(ui, cat, col);
                                    }
                                });
                            },
                        );

                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 60.0),
                            egui::Layout::top_down(egui::Align::RIGHT),
                            |ui| {
                                ui.set_min_size(Vec2::new(right_w, 60.0));
                                ui.set_max_width(right_w);
                                ui.spacing_mut().item_spacing.y = 5.0;
                                let installing_this =
                                    app.installing_modrinth_ids.contains(&hit.project_id);
                                let install_label = if installing_this {
                                    "Installing..."
                                } else if app.modrinth_type == ModrinthProjectType::Modpack {
                                    "Install Pack"
                                } else {
                                    "Install"
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new(install_label)
                                        .size(12.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Palette::GREEN)
                                .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                                .rounding(Rounding::same(7.0))
                                .min_size(Vec2::new(124.0, 28.0));
                                if ui.add_enabled(!installing_this, btn).clicked() {
                                    install_hit = Some(hit.clone());
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if ui.small_button("Versions").clicked() {
                                            inspect_hit = Some(hit.clone());
                                        }
                                        ui.label(
                                            egui::RichText::new(format_downloads(hit.downloads))
                                                .size(11.0)
                                                .color(Palette::TEXT_MUTED),
                                        );
                                        draw_download_icon(ui, 12.0, Palette::TEXT_MUTED);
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

    if has_more {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            if ui.button("Load More").clicked() {
                load_more = true;
            }
        });
    }

    if let Some(hit) = install_hit {
        app.quick_install_hit(hit);
    }
    if let Some(hit) = inspect_hit {
        app.open_versions_modal(hit);
    }
    if load_more {
        app.trigger_modrinth_search(false);
    }

    if app.modrinth_inspect_hit.is_some() {
        render_versions_modal(app, ui.ctx());
    }
}

pub fn render_versions_modal(app: &mut SimpleLauncherApp, ctx: &egui::Context) {
    let Some(hit) = app.modrinth_inspect_hit.clone() else {
        return;
    };
    let mut open = true;
    let mut picked_version = None;

    egui::Window::new(format!("{} — Versions", hit.title))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size(Vec2::new(560.0, 440.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(&hit.description)
                    .size(12.5)
                    .color(Palette::TEXT_SECONDARY),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let url = format!("https://modrinth.com/{}/{}", hit.project_type, hit.slug);
                if ui.button("Open on Modrinth").clicked() {
                    let _ = open::that(url);
                }
            });
            ui.separator();

            if app.modrinth_inspect_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading versions...");
                });
            } else if app.modrinth_inspect_versions.is_empty() {
                ui.label(
                    egui::RichText::new("No matching versions for current filters.")
                        .color(Palette::WARN),
                );
            } else {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for ver in &app.modrinth_inspect_versions {
                        row_card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(&ver.name).strong());
                                        let badge_col = match ver.version_type.as_str() {
                                            "release" => Palette::GREEN_BRIGHT,
                                            "beta" => Palette::WARN,
                                            _ => Palette::DANGER,
                                        };
                                        tag_badge(ui, &ver.version_type, badge_col);
                                    });
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{}  ·  MC: {}  ·  {}",
                                            ver.version_number,
                                            ver.game_versions
                                                .iter()
                                                .take(4)
                                                .cloned()
                                                .collect::<Vec<_>>()
                                                .join(", "),
                                            if ver.loaders.is_empty() {
                                                "Any".to_string()
                                            } else {
                                                ver.loaders.join(", ")
                                            }
                                        ))
                                        .size(11.5)
                                        .color(Palette::TEXT_SECONDARY),
                                    );
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if green_button(ui, "Install").clicked() {
                                            picked_version = Some(ver.clone());
                                        }
                                    },
                                );
                            });
                        });
                        ui.add_space(5.0);
                    }
                });
            }
        });

    if let Some(ver) = picked_version {
        app.install_specific_version(hit, ver);
        app.modrinth_inspect_hit = None;
    } else if !open {
        app.modrinth_inspect_hit = None;
    }
}
