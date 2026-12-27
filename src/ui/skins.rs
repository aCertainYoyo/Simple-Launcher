use crate::api::skins;
use crate::app::{SimpleLauncherApp, SkinRegion, SkinTab, SkinTool};
use crate::models::{AccountKind, SkinHistoryEntry, SkinVariant};
use crate::ui::theme::{
    danger_button, green_button, page_title, panel_card, row_card, tag_badge, Palette,
};
use eframe::egui::{self, Color32, Margin, Pos2, Rect, Rounding, Stroke, Vec2};

const QUICK_SWATCHES: [Color32; 12] = [
    Color32::from_rgb(241, 194, 155),
    Color32::from_rgb(198, 134, 66),
    Color32::from_rgb(120, 74, 42),
    Color32::from_rgb(35, 35, 42),
    Color32::from_rgb(240, 244, 248),
    Color32::from_rgb(220, 56, 56),
    Color32::from_rgb(240, 136, 62),
    Color32::from_rgb(235, 195, 52),
    Color32::from_rgb(46, 160, 67),
    Color32::from_rgb(56, 139, 253),
    Color32::from_rgb(155, 92, 246),
    Color32::from_rgb(107, 74, 48),
];

pub fn render_skins(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    match app.skin_tab {
        SkinTab::Selector => render_skin_selector(app, ui),
        SkinTab::Editor => render_skin_editor(app, ui),
        SkinTab::Stealer => render_skin_stealer(app, ui),
    }
}

/// Modrinth-style Skin Selector: 3D drag-to-rotate character stage on left + Saved & Default skins grid on right.
fn render_skin_selector(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    app.ensure_editor_3d_texture(ui.ctx());
    app.ensure_starter_skin_textures(ui.ctx());

    let is_ms_account = app
        .active_account()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);
    let username = app
        .active_account()
        .map(|a| a.username.clone())
        .unwrap_or_else(|| "Player".to_string());

    // Top Header Bar: "Skin selector" on left, Search + "+ Add skin" + "Steal skin" on right
    ui.horizontal(|ui| {
        page_title(ui, "Skin selector");

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("+ Add skin")
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Palette::GREEN)
                    .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(98.0, 30.0)),
                )
                .on_hover_text("Upload a 64×64 (or 64×32) PNG skin")
                .clicked()
            {
                app.upload_skin_png_dialog(false);
            }

            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Steal skin")
                            .size(12.5)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(86.0, 30.0)),
                )
                .on_hover_text("Look up and steal any Minecraft player's skin by username")
                .clicked()
            {
                app.skin_tab = SkinTab::Stealer;
            }

            ui.add_sized(
                [190.0, 30.0],
                egui::TextEdit::singleline(&mut app.skin_search_query)
                    .hint_text("Search skins..."),
            );
        });
    });

    ui.add_space(12.0);

    let stage_w = 248.0_f32;
    let right_w = (ui.available_width() - stage_w - 18.0).max(300.0);

    ui.horizontal_top(|ui| {
        // ---- LEFT STAGE: Nametag + Interactive 3D Character + Drag to rotate + Edit / Apply ----
        ui.vertical(|ui| {
            ui.set_width(stage_w);

            ui.vertical_centered(|ui| {
                ui.add_space(6.0);

                // Floating dark monospace nametag pill
                egui::Frame::none()
                    .fill(Color32::from_rgb(30, 33, 41))
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::symmetric(12.0, 4.0))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(&username)
                                .monospace()
                                .size(14.5)
                                .color(Palette::TEXT_PRIMARY),
                        );
                    });

                ui.add_space(6.0);

                // Interactive 3D rotatable character canvas
                let canvas_size = Vec2::new(208.0, 290.0);
                let (rect, resp) =
                    ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());

                // Subtle ground shadow ellipse under feet
                let shadow_center = Pos2::new(rect.center().x, rect.bottom() - 20.0);
                ui.painter().circle_filled(
                    shadow_center,
                    36.0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 55),
                );

                if let Some(ref tex) = app.skin_3d_texture {
                    ui.painter().image(
                        tex.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    let delta = resp.drag_delta();
                    app.skin_3d_yaw += delta.x * 0.015;
                    app.skin_3d_pitch = (app.skin_3d_pitch + delta.y * 0.012).clamp(-0.65, 0.65);
                    app.skin_3d_dirty = true;
                }
                if resp.double_clicked() {
                    app.skin_3d_yaw = -0.42;
                    app.skin_3d_pitch = 0.14;
                    app.skin_3d_dirty = true;
                }

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("↔  Drag to rotate")
                        .size(12.0)
                        .color(Palette::TEXT_MUTED),
                );

                ui.add_space(10.0);

                // Edit skin button (Modrinth style)
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("✎  Edit skin")
                                .size(13.0)
                                .color(Palette::TEXT_PRIMARY),
                        )
                        .fill(Palette::BG_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(130.0, 32.0)),
                    )
                    .clicked()
                {
                    app.skin_tab = SkinTab::Editor;
                }

                ui.add_space(8.0);

                // Classic / Slim model selector
                ui.horizontal(|ui| {
                    ui.add_space(28.0);
                    for v in [SkinVariant::Classic, SkinVariant::Slim] {
                        let active = app.skin_editor_variant == v;
                        let lbl = match v {
                            SkinVariant::Classic => "Classic",
                            SkinVariant::Slim => "Slim",
                        };
                        let btn = egui::Button::new(egui::RichText::new(lbl).size(12.0).color(
                            if active {
                                Palette::GREEN_BRIGHT
                            } else {
                                Palette::TEXT_SECONDARY
                            },
                        ))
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
                        .min_size(Vec2::new(90.0, 26.0));
                        if ui.add(btn).clicked() && !active {
                            app.skin_editor_variant = v;
                            app.skin_preview_dirty = true;
                            app.skin_3d_dirty = true;
                        }
                    }
                });

                ui.add_space(8.0);

                // Apply to Minecraft button
                let apply_lbl = if app.skin_uploading {
                    "Applying skin..."
                } else {
                    "Apply to Minecraft"
                };
                if ui
                    .add_enabled(
                        !app.skin_uploading && is_ms_account,
                        egui::Button::new(
                            egui::RichText::new(apply_lbl)
                                .size(13.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Palette::GREEN)
                        .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(192.0, 32.0)),
                    )
                    .clicked()
                {
                    app.apply_editor_skin_to_minecraft();
                }

                if !is_ms_account {
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new("Sign in with Microsoft to apply")
                            .size(11.0)
                            .color(Palette::TEXT_MUTED),
                    );
                } else {
                    ui.add_space(4.0);
                    if ui
                        .add_enabled(
                            !app.skin_stealer_loading,
                            egui::Button::new(
                                egui::RichText::new("Sync My Current Skin")
                                    .size(11.5)
                                    .color(Palette::TEXT_SECONDARY),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::new(1.0_f32, Palette::BORDER)),
                        )
                        .clicked()
                    {
                        app.load_my_current_skin();
                    }
                }
            });
        });

        ui.add_space(16.0);

        // ---- RIGHT SIDE: Saved Skins + Default Skins Grids ----
        ui.vertical(|ui| {
            ui.set_width(right_w);

            let q = app.skin_search_query.trim().to_ascii_lowercase();
            let card_w = 122.0_f32;
            let cols = ((right_w / (card_w + 10.0)).floor() as usize).max(2);

            let mut select_history: Option<SkinHistoryEntry> = None;
            let mut equip_history: Option<SkinHistoryEntry> = None;
            let mut delete_history_id: Option<String> = None;
            let mut select_starter: Option<usize> = None;

            egui::ScrollArea::vertical()
                .id_salt("skin_selector_grid_scroll")
                .show(ui, |ui| {
                    // Section 1: Saved skins (Skin History)
                    egui::CollapsingHeader::new(
                        egui::RichText::new(format!("Saved skins ({})", app.skin_history.len()))
                            .size(14.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        let filtered_hist: Vec<SkinHistoryEntry> = app
                            .skin_history
                            .iter()
                            .filter(|e| {
                                q.is_empty()
                                    || e.name.to_ascii_lowercase().contains(&q)
                                    || e.source.to_ascii_lowercase().contains(&q)
                            })
                            .cloned()
                            .collect();

                        if filtered_hist.is_empty() {
                            row_card().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new(
                                        "No saved skins yet — upload a PNG, steal a player's skin, or edit one to save it here.",
                                    )
                                    .size(12.5)
                                    .color(Palette::TEXT_SECONDARY),
                                );
                            });
                        } else {
                            let active_sha = app.active_skin_sha256.clone();
                            for chunk in filtered_hist.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    for entry in chunk {
                                        let is_active =
                                            active_sha.as_deref() == Some(entry.sha256.as_str());
                                        let tex = app.ensure_history_skin_texture(ui.ctx(), entry);
                                        let (clicked, equip_clicked, del_clicked) =
                                            draw_skin_selector_card(
                                                ui,
                                                card_w,
                                                &entry.name,
                                                tex.as_ref(),
                                                is_active,
                                                true,
                                                is_ms_account && !app.skin_uploading,
                                            );
                                        if clicked {
                                            select_history = Some(entry.clone());
                                        }
                                        if equip_clicked {
                                            equip_history = Some(entry.clone());
                                        }
                                        if del_clicked {
                                            delete_history_id = Some(entry.id.clone());
                                        }
                                    }
                                });
                                ui.add_space(10.0);
                            }
                        }
                    });

                    ui.add_space(12.0);

                    // Section 2: Default starter skins (Modrinth-style bottom grid)
                    egui::CollapsingHeader::new(
                        egui::RichText::new("Default skins")
                            .size(14.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        let starters: Vec<(usize, String, egui::TextureHandle)> = app
                            .starter_skin_textures
                            .iter()
                            .enumerate()
                            .filter(|(_, (name, _, _))| {
                                q.is_empty() || name.to_ascii_lowercase().contains(&q)
                            })
                            .map(|(i, (name, _, tex))| (i, name.clone(), tex.clone()))
                            .collect();

                        for chunk in starters.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                for (idx, name, tex) in chunk {
                                    let is_selected = app.skin_editor_name == *name
                                        && app.active_skin_sha256.is_none();
                                    let (clicked, _, _) = draw_skin_selector_card(
                                        ui,
                                        card_w,
                                        name,
                                        Some(tex),
                                        is_selected,
                                        false,
                                        false,
                                    );
                                    if clicked {
                                        select_starter = Some(*idx);
                                    }
                                }
                            });
                            ui.add_space(10.0);
                        }
                    });
                });

            if let Some(entry) = select_history {
                let p = app.storage.skin_file_path(&entry.id);
                if let Ok(bytes) = std::fs::read(&p) {
                    app.load_skin_into_editor(entry.name, entry.variant, &bytes);
                    app.active_skin_sha256 = Some(entry.sha256);
                }
            }
            if let Some(entry) = equip_history {
                let p = app.storage.skin_file_path(&entry.id);
                if let Ok(bytes) = std::fs::read(&p) {
                    app.load_skin_into_editor(entry.name.clone(), entry.variant, &bytes);
                    app.equip_skin_bytes(entry.name, entry.variant, entry.source, bytes);
                }
            }
            if let Some(id) = delete_history_id {
                if let Ok(updated) = app.storage.delete_skin_from_history(&id) {
                    app.skin_history = updated;
                    app.history_skin_textures.remove(&id);
                    app.push_toast("Removed skin from saved skins.", false);
                }
            }
            if let Some(s_idx) = select_starter {
                let presets = skins::make_starter_skins();
                if let Some((name, variant, rgba)) = presets.into_iter().nth(s_idx) {
                    app.skin_editor_rgba = rgba;
                    app.skin_editor_variant = variant;
                    app.skin_editor_name = name.to_string();
                    app.active_skin_sha256 = None;
                    app.skin_preview_dirty = true;
                    app.skin_3d_dirty = true;
                }
            }
        });
    });
}

/// Draws a single Modrinth-style dark rounded skin card with a 3D thumbnail and optional active checkmark badge.
/// Returns `(card_clicked, equip_clicked, delete_clicked)`.
fn draw_skin_selector_card(
    ui: &mut egui::Ui,
    card_w: f32,
    name: &str,
    tex: Option<&egui::TextureHandle>,
    is_active: bool,
    allow_manage: bool,
    can_equip: bool,
) -> (bool, bool, bool) {
    let mut equip_clicked = false;
    let mut del_clicked = false;

    let frame_resp = egui::Frame::none()
        .fill(Color32::from_rgb(30, 33, 41))
        .stroke(Stroke::new(
            if is_active { 1.5_f32 } else { 1.0_f32 },
            if is_active {
                Palette::TEXT_SECONDARY
            } else {
                Palette::BORDER
            },
        ))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(8.0))
        .show(ui, |ui| {
            ui.set_width(card_w - 16.0);
            ui.vertical_centered(|ui| {
                let img_sz = Vec2::new(card_w - 24.0, 120.0);
                let (img_rect, img_resp) = ui.allocate_exact_size(img_sz, egui::Sense::click());
                if let Some(t) = tex {
                    ui.painter().image(
                        t.id(),
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                // White circle checkmark badge in top-right when active (matching Modrinth screenshot!)
                if is_active {
                    let badge_c = Pos2::new(img_rect.right() - 10.0, img_rect.top() + 10.0);
                    ui.painter().circle_filled(badge_c, 9.5, Color32::WHITE);
                    ui.painter().text(
                        badge_c,
                        egui::Align2::CENTER_CENTER,
                        "✓",
                        egui::FontId::proportional(12.0),
                        Color32::from_rgb(20, 24, 30),
                    );
                }

                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(name)
                            .size(12.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .truncate(),
                );

                if allow_manage {
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                can_equip,
                                egui::Button::new(
                                    egui::RichText::new("Equip")
                                        .size(11.0)
                                        .color(Color32::WHITE),
                                )
                                .fill(Palette::GREEN)
                                .min_size(Vec2::new(62.0, 22.0)),
                            )
                            .clicked()
                        {
                            equip_clicked = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("✕")
                                        .size(11.0)
                                        .color(Palette::DANGER),
                                )
                                .fill(Palette::DANGER_BG)
                                .min_size(Vec2::new(24.0, 22.0)),
                            )
                            .on_hover_text("Delete from saved skins")
                            .clicked()
                        {
                            del_clicked = true;
                        }
                    });
                }

                img_resp.clicked()
            })
            .inner
        });

    let card_clicked = frame_resp.inner;
    if frame_resp.response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    (card_clicked, equip_clicked, del_clicked)
}

fn render_skin_editor(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    app.ensure_editor_3d_texture(ui.ctx());

    let is_ms_account = app
        .active_account()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);

    // Header row with back to Skin selector
    ui.horizontal(|ui| {
        if ui.button("← Skin selector").clicked() {
            app.skin_tab = SkinTab::Selector;
        }
        ui.add_space(6.0);
        page_title(ui, "Skin Editor");
    });
    ui.add_space(8.0);

    ui.horizontal_top(|ui| {
        // LEFT COLUMN: Interactive 3D rotatable preview + actions
        ui.vertical(|ui| {
            ui.set_width(248.0);
            panel_card().show(ui, |ui| {
                ui.set_width(ui.available_width());

                ui.vertical_centered(|ui| {
                    let canvas_size = Vec2::new(190.0, 240.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());
                    ui.painter()
                        .rect_filled(rect, Rounding::same(8.0), Palette::BG_INPUT);
                    if let Some(ref tex) = app.skin_3d_texture {
                        ui.painter().image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    if resp.dragged() {
                        let d = resp.drag_delta();
                        app.skin_3d_yaw += d.x * 0.015;
                        app.skin_3d_pitch = (app.skin_3d_pitch + d.y * 0.012).clamp(-0.65, 0.65);
                        app.skin_3d_dirty = true;
                    }
                    if resp.double_clicked() {
                        app.skin_3d_yaw = -0.42;
                        app.skin_3d_pitch = 0.14;
                        app.skin_3d_dirty = true;
                    }
                    ui.label(
                        egui::RichText::new("↔ Drag to rotate  ·  Double-click reset")
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    );
                });

                ui.add_space(6.0);

                if ui
                    .checkbox(&mut app.skin_show_overlay, "Show overlay layer (hat/jacket)")
                    .changed()
                {
                    app.skin_preview_dirty = true;
                    app.skin_3d_dirty = true;
                }

                ui.horizontal(|ui| {
                    for v in [SkinVariant::Classic, SkinVariant::Slim] {
                        let active = app.skin_editor_variant == v;
                        if ui.selectable_label(active, v.display_name()).clicked() && !active {
                            app.skin_editor_variant = v;
                            app.skin_preview_dirty = true;
                            app.skin_3d_dirty = true;
                        }
                    }
                });

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Skin Name")
                        .size(11.5)
                        .color(Palette::TEXT_SECONDARY),
                );
                ui.add_sized(
                    [ui.available_width(), 26.0],
                    egui::TextEdit::singleline(&mut app.skin_editor_name)
                        .hint_text("My Custom Skin"),
                );

                ui.add_space(8.0);

                let apply_label = if app.skin_uploading {
                    "Uploading to Minecraft..."
                } else {
                    "Apply to Minecraft"
                };
                if ui
                    .add_enabled(
                        !app.skin_uploading && is_ms_account,
                        egui::Button::new(
                            egui::RichText::new(apply_label)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Palette::GREEN)
                        .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                        .min_size(Vec2::new(ui.available_width(), 32.0)),
                    )
                    .clicked()
                {
                    app.apply_editor_skin_to_minecraft();
                }

                if !is_ms_account {
                    ui.label(
                        egui::RichText::new(
                            "Sign in with Microsoft under Accounts to apply skins.",
                        )
                        .size(11.0)
                        .color(Palette::WARN),
                    );
                }

                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    if ui
                        .add_sized([106.0, 26.0], egui::Button::new("Upload PNG..."))
                        .clicked()
                    {
                        app.upload_skin_png_dialog(false);
                    }
                    if ui
                        .add_enabled(
                            !app.skin_uploading && is_ms_account,
                            egui::Button::new("Upload & Apply").min_size(Vec2::new(108.0, 26.0)),
                        )
                        .clicked()
                    {
                        app.upload_skin_png_dialog(true);
                    }
                });

                ui.horizontal(|ui| {
                    if ui
                        .add_sized([106.0, 26.0], egui::Button::new("Save Skin"))
                        .clicked()
                    {
                        app.save_editor_skin_to_history("Edited");
                    }
                    if ui
                        .add_sized([108.0, 26.0], egui::Button::new("Export PNG..."))
                        .clicked()
                    {
                        app.export_editor_skin_png();
                    }
                });
            });
        });

        ui.add_space(10.0);

        // RIGHT COLUMN: Interactive Pixel Canvas
        ui.vertical(|ui| {
            panel_card().show(ui, |ui| {
                ui.set_width(ui.available_width());

                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Region:")
                            .size(12.0)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    egui::ComboBox::from_id_salt("skin_region_select")
                        .width(160.0)
                        .selected_text(app.skin_editor_region.label())
                        .show_ui(ui, |ui| {
                            for reg in SkinRegion::all() {
                                ui.selectable_value(&mut app.skin_editor_region, reg, reg.label());
                            }
                        });

                    ui.separator();

                    for tool in [
                        SkinTool::Pencil,
                        SkinTool::Eraser,
                        SkinTool::Fill,
                        SkinTool::Eyedropper,
                    ] {
                        let active = app.skin_editor_tool == tool;
                        let btn = egui::Button::new(egui::RichText::new(tool.label()).color(
                            if active {
                                Color32::WHITE
                            } else {
                                Palette::TEXT_SECONDARY
                            },
                        ))
                        .fill(if active {
                            Palette::GREEN
                        } else {
                            Palette::BG_ELEVATED
                        });
                        if ui.add(btn).clicked() {
                            app.skin_editor_tool = tool;
                        }
                    }

                    ui.separator();

                    if ui
                        .add_enabled(!app.skin_undo_stack.is_empty(), egui::Button::new("Undo"))
                        .clicked()
                    {
                        app.skin_editor_undo();
                    }
                    if ui
                        .add_enabled(!app.skin_redo_stack.is_empty(), egui::Button::new("Redo"))
                        .clicked()
                    {
                        app.skin_editor_redo();
                    }
                    ui.checkbox(&mut app.skin_show_grid, "Grid");
                });

                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Color:")
                            .size(12.0)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.color_edit_button_srgba(&mut app.skin_editor_color);
                    ui.add_space(4.0);
                    for sw in QUICK_SWATCHES {
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::click());
                        ui.painter()
                            .rect_filled(r.shrink(2.0), Rounding::same(3.0), sw);
                        if app.skin_editor_color == sw {
                            ui.painter().rect_stroke(
                                r,
                                Rounding::same(4.0),
                                Stroke::new(1.5_f32, Color32::WHITE),
                            );
                        }
                        if resp.clicked() {
                            app.skin_editor_color = sw;
                            if app.skin_editor_tool == SkinTool::Eraser {
                                app.skin_editor_tool = SkinTool::Pencil;
                            }
                        }
                    }
                });

                ui.add_space(8.0);

                let (rx, ry, rw, rh) = app.skin_editor_region.rect();
                let avail = ui.available_size();
                let max_canvas_w = (avail.x - 12.0).max(200.0);
                let max_canvas_h = (avail.y - 26.0).clamp(240.0, 440.0);
                let cell = (max_canvas_w / rw as f32)
                    .min(max_canvas_h / rh as f32)
                    .floor()
                    .clamp(5.0, 36.0);
                let canvas_size = Vec2::new(cell * rw as f32, cell * rh as f32);

                let (rect, resp) =
                    ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());
                let painter = ui.painter_at(rect);

                for py in 0..rh {
                    for px in 0..rw {
                        let gx = rx + px;
                        let gy = ry + py;
                        let idx = (gy * 64 + gx) * 4;
                        let r = app.skin_editor_rgba[idx];
                        let g = app.skin_editor_rgba[idx + 1];
                        let b = app.skin_editor_rgba[idx + 2];
                        let a = app.skin_editor_rgba[idx + 3];

                        let cell_rect = Rect::from_min_size(
                            Pos2::new(
                                rect.min.x + px as f32 * cell,
                                rect.min.y + py as f32 * cell,
                            ),
                            Vec2::splat(cell),
                        );

                        let chk = if (px + py) % 2 == 0 {
                            Color32::from_rgb(34, 38, 46)
                        } else {
                            Color32::from_rgb(24, 27, 33)
                        };
                        painter.rect_filled(cell_rect, Rounding::ZERO, chk);

                        if a > 0 {
                            painter.rect_filled(
                                cell_rect,
                                Rounding::ZERO,
                                Color32::from_rgba_unmultiplied(r, g, b, a),
                            );
                        }

                        if app.skin_show_grid && cell >= 7.0 {
                            painter.rect_stroke(
                                cell_rect,
                                Rounding::ZERO,
                                Stroke::new(
                                    0.5_f32,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                                ),
                            );
                        }
                    }
                }
                painter.rect_stroke(
                    rect,
                    Rounding::ZERO,
                    Stroke::new(1.0_f32, Palette::BORDER_HOVER),
                );

                let mut hovered_coord: Option<(usize, usize)> = None;
                if let Some(pos) = resp.hover_pos().or(resp.interact_pointer_pos()) {
                    if rect.contains(pos) {
                        let px = ((pos.x - rect.min.x) / cell).floor() as usize;
                        let py = ((pos.y - rect.min.y) / cell).floor() as usize;
                        if px < rw && py < rh {
                            let gx = rx + px;
                            let gy = ry + py;
                            hovered_coord = Some((gx, gy));

                            let hr = Rect::from_min_size(
                                Pos2::new(
                                    rect.min.x + px as f32 * cell,
                                    rect.min.y + py as f32 * cell,
                                ),
                                Vec2::splat(cell),
                            );
                            painter.rect_stroke(
                                hr,
                                Rounding::ZERO,
                                Stroke::new(1.5_f32, Color32::WHITE),
                            );

                            if resp.drag_started() || resp.clicked() {
                                app.skin_editor_stroke_snapshot_taken = false;
                            }

                            if resp.clicked() || resp.dragged() {
                                match app.skin_editor_tool {
                                    SkinTool::Pencil => {
                                        let c = app.skin_editor_color;
                                        app.skin_editor_set_pixel(
                                            gx,
                                            gy,
                                            [c.r(), c.g(), c.b(), 255],
                                        );
                                    }
                                    SkinTool::Eraser => {
                                        app.skin_editor_set_pixel(gx, gy, [0, 0, 0, 0]);
                                    }
                                    SkinTool::Eyedropper => {
                                        let idx = (gy * 64 + gx) * 4;
                                        if app.skin_editor_rgba[idx + 3] > 0 {
                                            app.skin_editor_color = Color32::from_rgb(
                                                app.skin_editor_rgba[idx],
                                                app.skin_editor_rgba[idx + 1],
                                                app.skin_editor_rgba[idx + 2],
                                            );
                                            app.skin_editor_tool = SkinTool::Pencil;
                                        }
                                    }
                                    SkinTool::Fill => {
                                        if resp.clicked() {
                                            let c = app.skin_editor_color;
                                            app.skin_editor_flood_fill(
                                                gx,
                                                gy,
                                                (rx, ry, rw, rh),
                                                [c.r(), c.g(), c.b(), 255],
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                ui.add_space(4.0);
                let coord_str = hovered_coord
                    .map(|(x, y)| format!("Pixel ({}, {})  ·  Left-click / drag to paint", x, y))
                    .unwrap_or_else(|| {
                        "Left-click or drag on the canvas to edit pixels".to_string()
                    });
                ui.label(
                    egui::RichText::new(coord_str)
                        .size(11.0)
                        .color(Palette::TEXT_MUTED),
                );
            });
        });
    });
}

fn render_skin_stealer(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    let is_ms_account = app
        .active_account()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);

    ui.horizontal(|ui| {
        if ui.button("← Skin selector").clicked() {
            app.skin_tab = SkinTab::Selector;
        }
        ui.add_space(6.0);
        page_title(ui, "Skin Stealer");
    });
    ui.add_space(8.0);

    panel_card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let resp = ui.add_sized(
                [260.0, 28.0],
                egui::TextEdit::singleline(&mut app.skin_stealer_query)
                    .hint_text("Enter Minecraft username (e.g. Notch, Dream)..."),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui
                .add_enabled(
                    !app.skin_stealer_loading && !app.skin_stealer_query.trim().is_empty(),
                    egui::Button::new(
                        egui::RichText::new("Steal Skin")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Palette::GREEN)
                    .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT)),
                )
                .clicked()
                || enter)
                && !app.skin_stealer_loading
                && !app.skin_stealer_query.trim().is_empty()
            {
                app.steal_skin_by_username();
            }
            if app.skin_stealer_loading {
                ui.spinner();
                ui.label(
                    egui::RichText::new("Looking up player...")
                        .size(12.0)
                        .color(Palette::TEXT_SECONDARY),
                );
            }
        });
    });

    ui.add_space(10.0);

    if let Some(ref err) = app.skin_stealer_error {
        row_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(err).color(Palette::DANGER));
        });
        ui.add_space(8.0);
    }

    if let Some(stolen) = app.skin_stealer_result.clone() {
        app.ensure_stolen_preview_textures(ui.ctx(), &stolen);

        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                draw_character_box(ui, app.stolen_preview_front.as_ref(), Vec2::new(140.0, 224.0));
                ui.add_space(8.0);
                draw_character_box(ui, app.stolen_preview_back.as_ref(), Vec2::new(140.0, 224.0));
                ui.add_space(16.0);

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&stolen.username)
                                .size(20.0)
                                .strong()
                                .color(Palette::TEXT_PRIMARY),
                        );
                        tag_badge(ui, stolen.variant.display_name(), Palette::GREEN_BRIGHT);
                    });
                    ui.label(
                        egui::RichText::new(format!("UUID: {}", stolen.uuid))
                            .monospace()
                            .size(11.5)
                            .color(Palette::TEXT_MUTED),
                    );

                    ui.add_space(14.0);

                    if ui
                        .add_enabled(
                            !app.skin_uploading && is_ms_account,
                            egui::Button::new(
                                egui::RichText::new(if app.skin_uploading {
                                    "Equipping..."
                                } else {
                                    "Equip on My Account"
                                })
                                .strong()
                                .color(Color32::WHITE),
                            )
                            .fill(Palette::GREEN)
                            .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
                            .min_size(Vec2::new(180.0, 32.0)),
                        )
                        .clicked()
                    {
                        app.equip_skin_bytes(
                            stolen.username.clone(),
                            stolen.variant,
                            format!("Stolen from {}", stolen.username),
                            stolen.png_bytes.clone(),
                        );
                    }
                    if !is_ms_account {
                        ui.label(
                            egui::RichText::new(
                                "Sign in with Microsoft under Accounts to equip skins.",
                            )
                            .size(11.5)
                            .color(Palette::WARN),
                        );
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Open in Editor").clicked() {
                            app.load_skin_into_editor(
                                stolen.username.clone(),
                                stolen.variant,
                                &stolen.png_bytes,
                            );
                            app.skin_tab = SkinTab::Editor;
                        }
                        if ui.button("Save to Saved Skins").clicked() {
                            app.save_skin_bytes_to_history(
                                stolen.username.clone(),
                                stolen.variant,
                                format!("Stolen from {}", stolen.username),
                                &stolen.png_bytes,
                            );
                        }
                        if ui.button("Export PNG...").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name(format!("{}.png", stolen.username))
                                .add_filter("PNG Skin", &["png"])
                                .save_file()
                            {
                                if std::fs::write(&path, &stolen.png_bytes).is_ok() {
                                    app.push_toast("Exported skin PNG.", false);
                                }
                            }
                        }
                    });
                });
            });
        });
    } else if !app.skin_stealer_loading {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);
                ui.label(
                    egui::RichText::new("Look up any Minecraft Java player's skin").strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Preview front & back, edit pixels, save to your skin collection, or equip in one click.",
                    )
                    .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(28.0);
            });
        });
    }
}

fn draw_character_box(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, size: Vec2) {
    egui::Frame::none()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(6.0))
        .show(ui, |ui| {
            if let Some(t) = tex {
                ui.add(egui::Image::new(t).fit_to_exact_size(size));
            } else {
                ui.allocate_exact_size(size, egui::Sense::hover());
            }
        });
}

#[allow(dead_code)]
fn _keep_unused_theme_helpers() {
    let _ = (danger_button, green_button);
}
