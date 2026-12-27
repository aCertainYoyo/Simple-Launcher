use crate::app::SimpleLauncherApp;
use crate::models::{
    format_downloads, ContentProvider, LoaderType, ModrinthProjectType, ModrinthSort,
    SearchSource, UnifiedSearchHit,
};
use crate::ui::theme::{
    green_button, loader_color, page_title, panel_card, provider_color, row_card, tag_badge,
    Palette,
};
use eframe::egui::{self, Color32, Margin, Rounding, Stroke, Vec2};

pub fn render_browse(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    // Top row: title + source selector + target instance selector
    ui.horizontal_wrapped(|ui| {
        page_title(ui, "Browse");
        ui.add_space(8.0);

        // Source segmented bar
        egui::Frame::none()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .rounding(Rounding::same(6.0))
            .inner_margin(Margin::symmetric(3.0, 2.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for src in SearchSource::all() {
                    let active = app.search_source == src;
                    let accent = match src {
                        SearchSource::Modrinth => Palette::PROVIDER_MODRINTH,
                        SearchSource::CurseForge => Palette::PROVIDER_CURSEFORGE,
                        SearchSource::Both => Palette::TEXT_PRIMARY,
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(src.display_name())
                            .size(12.0)
                            .color(if active { accent } else { Palette::TEXT_SECONDARY }),
                    )
                    .fill(if active {
                        Palette::BG_ELEVATED
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(4.0));
                    if ui.add(btn).clicked() && !active {
                        app.search_source = src;
                        app.trigger_modrinth_search(true);
                    }
                }
            });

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

    // Inline CurseForge API key prompt when CurseForge or Both is chosen without a key
    let needs_cf_key = matches!(
        app.search_source,
        SearchSource::CurseForge | SearchSource::Both
    ) && app.settings.curseforge_api_key.trim().is_empty();

    if needs_cf_key {
        egui::Frame::none()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::PROVIDER_CURSEFORGE))
            .rounding(Rounding::same(7.0))
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    tag_badge(ui, "CurseForge", Palette::PROVIDER_CURSEFORGE);
                    ui.label(
                        egui::RichText::new(
                            "CurseForge requires an API key from console.curseforge.com:",
                        )
                        .size(12.5)
                        .color(Palette::TEXT_SECONDARY),
                    );
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(
                        [300.0, 26.0],
                        egui::TextEdit::singleline(&mut app.cf_key_draft)
                            .password(true)
                            .hint_text("Paste CurseForge API key..."),
                    );
                    if green_button(ui, "Save & Search").clicked() {
                        let key = app.cf_key_draft.trim().to_string();
                        if !key.is_empty() {
                            app.settings.curseforge_api_key = key;
                            let _ = app.storage.save_settings(&app.settings);
                            app.cf_key_draft.clear();
                            app.push_toast("CurseForge API key saved.", false);
                            app.trigger_modrinth_search(true);
                        }
                    }
                    if ui.button("Get Key").clicked() {
                        let _ = open::that("https://console.curseforge.com/");
                    }
                });
            });
        ui.add_space(8.0);
    }

    // Search + filter bar
    panel_card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let hint = match app.search_source {
                SearchSource::Modrinth => "Search Modrinth...",
                SearchSource::CurseForge => "Search CurseForge...",
                SearchSource::Both => "Search Modrinth & CurseForge...",
            };
            let resp = ui.add_sized(
                [260.0, 28.0],
                egui::TextEdit::singleline(&mut app.modrinth_query).hint_text(hint),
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
            ui.label(egui::RichText::new("Searching...").color(Palette::TEXT_SECONDARY));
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

    let hits = app.modrinth_hits.clone();
    let mut install_hit: Option<UnifiedSearchHit> = None;
    let mut inspect_hit: Option<UnifiedSearchHit> = None;
    let mut load_more = false;

    egui::ScrollArea::vertical().show(ui, |ui| {
        for hit in &hits {
            if let Some(ref icon_url) = hit.icon_url {
                if !icon_url.is_empty() {
                    app.ensure_icon_requested(icon_url);
                }
            }

            let prov_col = provider_color(hit.provider);

            row_card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let icon_size = Vec2::splat(48.0);
                    let tex_opt = hit
                        .icon_url
                        .as_ref()
                        .and_then(|u| app.icon_textures.get(u));
                    if let Some(tex) = tex_opt {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(icon_size)
                                .rounding(Rounding::same(6.0)),
                        );
                    } else {
                        let (rect, _) = ui.allocate_exact_size(icon_size, egui::Sense::hover());
                        ui.painter()
                            .rect_filled(rect, Rounding::same(6.0), Palette::BG_ELEVATED);
                        let ch = hit
                            .title
                            .chars()
                            .next()
                            .unwrap_or('M')
                            .to_uppercase()
                            .to_string();
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            ch,
                            egui::FontId::proportional(19.0),
                            prov_col,
                        );
                    }

                    ui.add_space(6.0);

                    let info_w = (ui.available_width() - 160.0).max(160.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(info_w, 52.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(&hit.title)
                                        .size(14.5)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                tag_badge(ui, hit.provider.display_name(), prov_col);
                                if !hit.author.is_empty() {
                                    ui.label(
                                        egui::RichText::new(format!("by {}", hit.author))
                                            .size(11.5)
                                            .color(Palette::TEXT_MUTED),
                                    );
                                }
                            });

                            ui.label(
                                egui::RichText::new(&hit.description)
                                    .size(12.0)
                                    .color(Palette::TEXT_SECONDARY),
                            );

                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} downloads",
                                        format_downloads(hit.downloads)
                                    ))
                                    .size(11.0)
                                    .color(Palette::TEXT_MUTED),
                                );
                                for cat in hit.categories.iter().take(3) {
                                    let col = LoaderType::from_modrinth_slug(cat)
                                        .map(loader_color)
                                        .unwrap_or(Palette::TEXT_SECONDARY);
                                    tag_badge(ui, cat, col);
                                }
                            });
                        },
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let cache_key = hit.cache_key();
                            let installing_this = app.installing_modrinth_ids.contains(&cache_key);
                            let install_label = if installing_this {
                                "Installing..."
                            } else if app.modrinth_type == ModrinthProjectType::Modpack {
                                "Install Pack"
                            } else {
                                "Install"
                            };
                            let btn = egui::Button::new(
                                egui::RichText::new(install_label)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Palette::GREEN)
                            .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                            .min_size(Vec2::new(96.0, 26.0));
                            if ui.add_enabled(!installing_this, btn).clicked() {
                                install_hit = Some(hit.clone());
                            }

                            if ui
                                .add_sized([96.0, 24.0], egui::Button::new("Versions"))
                                .clicked()
                            {
                                inspect_hit = Some(hit.clone());
                            }
                        });
                    });
                });
            });
            ui.add_space(6.0);
        }

        if (app.modrinth_hits.len() as u32) < app.modrinth_total_hits {
            ui.add_space(4.0);
            ui.vertical_centered(|ui| {
                if ui.button("Load More").clicked() {
                    load_more = true;
                }
            });
            ui.add_space(10.0);
        }
    });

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

fn render_versions_modal(app: &mut SimpleLauncherApp, ctx: &egui::Context) {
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
                tag_badge(ui, hit.provider.display_name(), provider_color(hit.provider));
                let site_btn = match hit.provider {
                    ContentProvider::Modrinth => "Open on Modrinth",
                    ContentProvider::CurseForge => "Open on CurseForge",
                };
                if ui.button(site_btn).clicked() {
                    let _ = open::that(&hit.website_url);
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
                                        if ver.download_blocked {
                                            if ui
                                                .button("Download on CF")
                                                .on_hover_text(
                                                    "Author disabled third-party downloads",
                                                )
                                                .clicked()
                                            {
                                                let url = format!(
                                                    "{}/files/{}",
                                                    hit.website_url.trim_end_matches('/'),
                                                    ver.id
                                                );
                                                let _ = open::that(url);
                                            }
                                        } else if green_button(ui, "Install").clicked() {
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
