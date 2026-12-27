use crate::api::skins::{
    OfficialDefaultSkin, MODRINTH_CAPES_MOD_ID, MODRINTH_MINECRAFTCAPES_MOD_ID,
};
use crate::app::{SimpleLauncherApp, SkinRegion, SkinTab, SkinTool};
use crate::models::{
    AccountKind, CustomCapeEntry, LoaderType, MinecraftCape, SkinHistoryEntry, SkinVariant,
};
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
    // Automatically load real Mojang default skins once (cached permanently on disk)
    if app.official_default_skins.is_empty()
        && !app.default_skins_loading
        && app.default_skins_error.is_none()
    {
        app.fetch_official_default_skins();
    }

    // Ensure active & custom cape textures are loaded for 3D rendering
    if let Some(acc) = app.active_account().cloned() {
        if acc.kind == AccountKind::Microsoft
            && app.capes_synced_account_id.as_deref() != Some(acc.id.as_str())
            && !app.capes_loading
        {
            app.refresh_account_capes();
        }
        for cape in &acc.capes {
            let _ = app.ensure_cape_texture(ui.ctx(), cape);
        }
    }
    let custom_capes_snap = app.custom_capes.clone();
    for cc in &custom_capes_snap {
        let _ = app.ensure_custom_cape_texture(ui.ctx(), cc);
    }

    match app.skin_tab {
        SkinTab::Selector => render_skin_selector(app, ui),
        SkinTab::Editor => render_skin_editor(app, ui),
        SkinTab::Stealer => render_skin_stealer(app, ui),
    }
}

/// Modrinth-style Skin Selector: 3D drag-to-rotate character stage (with cape!) on left + Saved & Official Default skins on right.
fn render_skin_selector(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    app.ensure_editor_3d_texture(ui.ctx());

    let is_ms_account = app
        .active_account()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);
    let username = app
        .active_account()
        .map(|a| a.username.clone())
        .unwrap_or_else(|| "Player".to_string());
    let active_cape_label = app.selected_cape_id.as_deref().and_then(|cid| {
        app.active_account()
            .and_then(|a| a.capes.iter().find(|c| c.id == cid).map(|c| c.alias.clone()))
            .or_else(|| {
                app.custom_capes
                    .iter()
                    .find(|c| c.id == cid)
                    .map(|c| format!("{} (Custom)", c.name))
            })
    });

    // Top Header Bar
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
        // ---- LEFT STAGE: Nametag + Interactive 3D Character (with Cape!) + Edit / Apply ----
        ui.vertical(|ui| {
            ui.set_width(stage_w);

            ui.vertical_centered(|ui| {
                ui.add_space(4.0);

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
                let canvas_size = Vec2::new(208.0, 286.0);
                let (rect, resp) =
                    ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());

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

                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add_space(42.0);
                    ui.label(
                        egui::RichText::new("↔  Drag to rotate")
                            .size(11.5)
                            .color(Palette::TEXT_MUTED),
                    );
                    if ui
                        .small_button("Flip")
                        .on_hover_text("Rotate 180° to inspect front / back & cape")
                        .clicked()
                    {
                        app.skin_3d_yaw += std::f32::consts::PI;
                        app.skin_3d_dirty = true;
                    }
                });

                if let Some(ref cape_name) = active_cape_label {
                    ui.label(
                        egui::RichText::new(format!("Cape: {}", cape_name))
                            .size(11.5)
                            .color(Palette::GREEN_BRIGHT),
                    );
                }

                ui.add_space(8.0);

                // Edit skin & cape button
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("✎  Edit skin & cape")
                                .size(13.0)
                                .color(Palette::TEXT_PRIMARY),
                        )
                        .fill(Palette::BG_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(160.0, 32.0)),
                    )
                    .clicked()
                {
                    app.skin_tab = SkinTab::Editor;
                }

                ui.add_space(8.0);

                // Classic / Slim toggle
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

        // ---- RIGHT SIDE: Saved Skins + Real Official Minecraft Default Skins ----
        ui.vertical(|ui| {
            ui.set_width(right_w);

            let q = app.skin_search_query.trim().to_ascii_lowercase();
            let card_w = 122.0_f32;
            let cols = ((right_w / (card_w + 10.0)).floor() as usize).max(2);

            let mut select_history: Option<SkinHistoryEntry> = None;
            let mut equip_history: Option<SkinHistoryEntry> = None;
            let mut delete_history_id: Option<String> = None;
            let mut select_default: Option<OfficialDefaultSkin> = None;
            let mut retry_defaults = false;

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

                    // Section 2: Real Official Minecraft Default Skins (Steve, Alex, Ari, Efe, Kai, Makena, Noor, Sunny, Zuri)
                    egui::CollapsingHeader::new(
                        egui::RichText::new("Default skins")
                            .size(14.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        if app.default_skins_loading {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    egui::RichText::new(
                                        "Loading official Minecraft default skins...",
                                    )
                                    .size(12.5)
                                    .color(Palette::TEXT_SECONDARY),
                                );
                            });
                        } else if app.official_default_skins.is_empty() {
                            row_card().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let msg = app
                                        .default_skins_error
                                        .as_deref()
                                        .unwrap_or("Official default skins unavailable offline.");
                                    ui.label(
                                        egui::RichText::new(msg)
                                            .size(12.0)
                                            .color(Palette::TEXT_SECONDARY),
                                    );
                                    if ui.button("Retry").clicked() {
                                        retry_defaults = true;
                                    }
                                });
                            });
                        } else {
                            let defaults: Vec<OfficialDefaultSkin> = app
                                .official_default_skins
                                .iter()
                                .filter(|ds| {
                                    q.is_empty() || ds.name.to_ascii_lowercase().contains(&q)
                                })
                                .cloned()
                                .collect();

                            for chunk in defaults.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    for ds in chunk {
                                        let tex = app.ensure_default_skin_texture(ui.ctx(), ds);
                                        let is_selected = app.skin_editor_name == ds.name
                                            && app.active_skin_sha256.is_none();
                                        let (clicked, _, _) = draw_skin_selector_card(
                                            ui,
                                            card_w,
                                            &ds.name,
                                            Some(&tex),
                                            is_selected,
                                            false,
                                            false,
                                        );
                                        if clicked {
                                            select_default = Some(ds.clone());
                                        }
                                    }
                                });
                                ui.add_space(10.0);
                            }
                        }
                    });
                });

            if retry_defaults {
                app.fetch_official_default_skins();
            }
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
            if let Some(ds) = select_default {
                app.load_skin_into_editor(ds.name, ds.variant, &ds.png_bytes);
                app.active_skin_sha256 = None;
            }
        });
    });
}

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

    let active_acc = app.active_account().cloned();
    let is_ms_account = active_acc
        .as_ref()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);
    let owned_capes: Vec<MinecraftCape> = active_acc
        .as_ref()
        .map(|a| a.capes.clone())
        .unwrap_or_default();

    // Header row with back to Skin selector
    ui.horizontal(|ui| {
        if ui.button("← Skin selector").clicked() {
            app.skin_tab = SkinTab::Selector;
        }
        ui.add_space(6.0);
        page_title(ui, "Edit Skin & Cape");
    });
    ui.add_space(8.0);

    let mut cape_pick: Option<(Option<String>, Option<String>)> = None;
    let mut refresh_capes_clicked = false;
    let mut upload_custom_cape_clicked = false;
    let mut select_custom_cape_id: Option<String> = None;
    let mut delete_custom_cape_id: Option<String> = None;
    let mut export_custom_cape: Option<CustomCapeEntry> = None;
    let mut install_cape_mod: Option<(String, &'static str, &'static str)> = None;

    egui::ScrollArea::vertical()
        .id_salt("skin_editor_outer_scroll")
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                // LEFT COLUMN: Interactive 3D rotatable preview (showing cape!) + skin actions
                ui.vertical(|ui| {
                    ui.set_width(248.0);
                    panel_card().show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        ui.vertical_centered(|ui| {
                            let canvas_size = Vec2::new(190.0, 236.0);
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
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            if resp.dragged() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                let d = resp.drag_delta();
                                app.skin_3d_yaw += d.x * 0.015;
                                app.skin_3d_pitch =
                                    (app.skin_3d_pitch + d.y * 0.012).clamp(-0.65, 0.65);
                                app.skin_3d_dirty = true;
                            }
                            if resp.double_clicked() {
                                app.skin_3d_yaw = -0.42;
                                app.skin_3d_pitch = 0.14;
                                app.skin_3d_dirty = true;
                            }

                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add_space(16.0);
                                if ui.small_button("Front").clicked() {
                                    app.skin_3d_yaw = -0.35;
                                    app.skin_3d_pitch = 0.12;
                                    app.skin_3d_dirty = true;
                                }
                                if ui.small_button("Back (Cape)").clicked() {
                                    app.skin_3d_yaw = std::f32::consts::PI - 0.35;
                                    app.skin_3d_pitch = 0.12;
                                    app.skin_3d_dirty = true;
                                }
                                if ui.small_button("Reset").clicked() {
                                    app.skin_3d_yaw = -0.42;
                                    app.skin_3d_pitch = 0.14;
                                    app.skin_3d_dirty = true;
                                }
                            });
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
                                if ui.selectable_label(active, v.display_name()).clicked()
                                    && !active
                                {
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
                            "Apply Skin to Minecraft"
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
                                    "Sign in with Microsoft under Accounts to apply skins & capes.",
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
                                    egui::Button::new("Upload & Apply")
                                        .min_size(Vec2::new(108.0, 26.0)),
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

                // RIGHT COLUMN: Official In-Game Cape Selector + Interactive Pixel Canvas
                ui.vertical(|ui| {
                    // ---- Official In-Game Cape + Custom Cape & Capes Mod Support ----
                    panel_card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new("In-Game Cape")
                                    .size(14.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            );
                            tag_badge(ui, "Official + Custom Capes", Palette::GREEN_BRIGHT);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if green_button(ui, "+ Upload Custom Cape").clicked() {
                                        upload_custom_cape_clicked = true;
                                    }
                                    if is_ms_account {
                                        if ui
                                            .add_enabled(
                                                !app.capes_loading && !app.cape_applying,
                                                egui::Button::new("↻ Refresh"),
                                            )
                                            .on_hover_text(
                                                "Refresh official Mojang capes & MinecraftCapes.net cape",
                                            )
                                            .clicked()
                                        {
                                            refresh_capes_clicked = true;
                                        }
                                        if app.capes_loading || app.cape_applying {
                                            ui.spinner();
                                        }
                                    }
                                },
                            );
                        });

                        ui.add_space(6.0);

                        let custom_list = app.custom_capes.clone();
                        egui::ScrollArea::horizontal()
                            .id_salt("editor_cape_picker_scroll")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;

                                    // 1. No Cape
                                    let no_cape_active = app.selected_cape_id.is_none();
                                    if draw_cape_card(
                                        ui,
                                        "No Cape",
                                        None,
                                        None,
                                        no_cape_active,
                                        !app.cape_applying,
                                    ) && !no_cape_active
                                    {
                                        if is_ms_account {
                                            cape_pick = Some((None, None));
                                        } else {
                                            app.selected_cape_id = None;
                                            app.skin_3d_dirty = true;
                                        }
                                    }

                                    // 2. Official Mojang Capes (visible to 100% of players including vanilla)
                                    for cape in &owned_capes {
                                        let tex = app.ensure_cape_texture(ui.ctx(), cape);
                                        let active = app.selected_cape_id.as_deref()
                                            == Some(cape.id.as_str());
                                        let label = if cape.alias.trim().is_empty() {
                                            "Minecraft Cape"
                                        } else {
                                            cape.alias.as_str()
                                        };
                                        if draw_cape_card(
                                            ui,
                                            label,
                                            Some("Official"),
                                            tex.as_ref(),
                                            active,
                                            !app.cape_applying && is_ms_account,
                                        ) && !active
                                        {
                                            cape_pick = Some((
                                                Some(cape.id.clone()),
                                                Some(label.to_string()),
                                            ));
                                            app.skin_3d_yaw = std::f32::consts::PI - 0.35;
                                            app.skin_3d_pitch = 0.12;
                                            app.skin_3d_dirty = true;
                                        }
                                    }

                                    // 3. Uploaded / Synced Custom Capes
                                    for cc in &custom_list {
                                        let tex = app.ensure_custom_cape_texture(ui.ctx(), cc);
                                        let active =
                                            app.selected_cape_id.as_deref() == Some(cc.id.as_str());
                                        if draw_cape_card(
                                            ui,
                                            &cc.name,
                                            Some("Custom"),
                                            tex.as_ref(),
                                            active,
                                            true,
                                        ) && !active
                                        {
                                            select_custom_cape_id = Some(cc.id.clone());
                                        }
                                    }
                                });
                            });

                        // If a Custom Cape is selected, show quick actions (Export PNG / Upload to MinecraftCapes.net / Delete)
                        if let Some(sel_cc) = app.selected_cape_id.as_deref().and_then(|sid| {
                            app.custom_capes.iter().find(|c| c.id == sid).cloned()
                        }) {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("Selected: {}", sel_cc.name))
                                        .size(12.0)
                                        .strong()
                                        .color(Palette::GREEN_BRIGHT),
                                );
                                if ui
                                    .button("Upload on MinecraftCapes.net ↗")
                                    .on_hover_text(
                                        "Upload this 64×32 cape PNG to your free MinecraftCapes profile so everyone using Capes / MinecraftCapes sees it in-game",
                                    )
                                    .clicked()
                                {
                                    let _ = open::that("https://minecraftcapes.net/profile");
                                    let _ = open::that(app.storage.custom_capes_dir());
                                }
                                if ui.small_button("Export 64×32 PNG").clicked() {
                                    export_custom_cape = Some(sel_cc.clone());
                                }
                                if danger_button(ui, "Delete").clicked() {
                                    delete_custom_cape_id = Some(sel_cc.id.clone());
                                }
                            });
                        }

                        // ---- Built-in 1-Click Modrinth Capes Mod Installer Bar ----
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);

                        // Ensure target instance points to a valid instance if any exist
                        if app
                            .cape_mod_target_instance_id
                            .as_ref()
                            .map(|id| !app.instances.iter().any(|i| &i.id == id))
                            .unwrap_or(true)
                        {
                            app.cape_mod_target_instance_id = app
                                .instances
                                .iter()
                                .find(|i| i.loader != LoaderType::Vanilla)
                                .or_else(|| app.instances.first())
                                .map(|i| i.id.clone());
                        }

                        let target_inst = app
                            .cape_mod_target_instance_id
                            .as_ref()
                            .and_then(|id| app.instances.iter().find(|i| &i.id == id))
                            .cloned();

                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new("In-game custom cape mods:")
                                    .size(12.0)
                                    .strong()
                                    .color(Palette::TEXT_SECONDARY),
                            );

                            if app.instances.is_empty() {
                                ui.label(
                                    egui::RichText::new("Create a Fabric/Forge/NeoForge instance first.")
                                        .size(11.5)
                                        .color(Palette::TEXT_MUTED),
                                );
                            } else {
                                let sel_lbl = target_inst
                                    .as_ref()
                                    .map(|i| {
                                        format!(
                                            "{} ({} {})",
                                            i.name,
                                            i.loader.display_name(),
                                            i.mc_version
                                        )
                                    })
                                    .unwrap_or_else(|| "Select instance".to_string());
                                egui::ComboBox::from_id_salt("cape_mod_target_inst")
                                    .width(185.0)
                                    .selected_text(sel_lbl)
                                    .show_ui(ui, |ui| {
                                        for inst in &app.instances {
                                            let lbl = format!(
                                                "{} ({} {})",
                                                inst.name,
                                                inst.loader.display_name(),
                                                inst.mc_version
                                            );
                                            ui.selectable_value(
                                                &mut app.cape_mod_target_instance_id,
                                                Some(inst.id.clone()),
                                                lbl,
                                            );
                                        }
                                    });

                                if let Some(ref inst) = target_inst {
                                    let is_modded = inst.loader != LoaderType::Vanilla;
                                    let has_capes = app.instance_has_cape_mod(&inst.id, "capes-")
                                        || app.instance_has_cape_mod(&inst.id, "capes_");
                                    let has_mc_capes =
                                        app.instance_has_cape_mod(&inst.id, "minecraftcapes");
                                    let busy = app.installing_cape_mod_key.is_some();

                                    if has_mc_capes {
                                        tag_badge(ui, "✓ MinecraftCapes", Palette::GREEN_BRIGHT);
                                    } else if ui
                                        .add_enabled(
                                            is_modded && !busy,
                                            egui::Button::new("Install MinecraftCapes"),
                                        )
                                        .on_hover_text(
                                            "Install MinecraftCapes mod from Modrinth (Fabric, Forge, NeoForge)",
                                        )
                                        .clicked()
                                    {
                                        install_cape_mod = Some((
                                            inst.id.clone(),
                                            MODRINTH_MINECRAFTCAPES_MOD_ID,
                                            "MinecraftCapes",
                                        ));
                                    }

                                    if has_capes {
                                        tag_badge(ui, "✓ Capes Mod", Palette::GREEN_BRIGHT);
                                    } else if ui
                                        .add_enabled(
                                            is_modded && !busy,
                                            egui::Button::new("Install Capes Mod"),
                                        )
                                        .on_hover_text(
                                            "Install Capes mod from Modrinth (shows OptiFine, LabyMod, MinecraftCapes & Mojang capes)",
                                        )
                                        .clicked()
                                    {
                                        install_cape_mod = Some((
                                            inst.id.clone(),
                                            MODRINTH_CAPES_MOD_ID,
                                            "Capes",
                                        ));
                                    }

                                    if busy {
                                        ui.spinner();
                                    }
                                }
                            }
                        });

                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new(
                                "Official Mojang capes are visible to all players (including vanilla). Custom uploaded capes are visible in-game to everyone using Capes, MinecraftCapes, or OptiFine.",
                            )
                            .size(11.0)
                            .color(Palette::TEXT_MUTED),
                        );
                    });

                    ui.add_space(10.0);

                    // ---- Interactive Pixel Canvas ----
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
                                        ui.selectable_value(
                                            &mut app.skin_editor_region,
                                            reg,
                                            reg.label(),
                                        );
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
                                let btn = egui::Button::new(
                                    egui::RichText::new(tool.label()).color(if active {
                                        Color32::WHITE
                                    } else {
                                        Palette::TEXT_SECONDARY
                                    }),
                                )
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
                                .add_enabled(
                                    !app.skin_undo_stack.is_empty(),
                                    egui::Button::new("Undo"),
                                )
                                .clicked()
                            {
                                app.skin_editor_undo();
                            }
                            if ui
                                .add_enabled(
                                    !app.skin_redo_stack.is_empty(),
                                    egui::Button::new("Redo"),
                                )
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
                                let (r, resp) = ui.allocate_exact_size(
                                    Vec2::splat(20.0),
                                    egui::Sense::click(),
                                );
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
                        let max_canvas_h = (avail.y - 26.0).clamp(220.0, 380.0);
                        let cell = (max_canvas_w / rw as f32)
                            .min(max_canvas_h / rh as f32)
                            .floor()
                            .clamp(5.0, 34.0);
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
                            .map(|(x, y)| {
                                format!("Pixel ({}, {})  ·  Left-click / drag to paint", x, y)
                            })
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
        });

    if upload_custom_cape_clicked {
        app.upload_custom_cape_dialog();
    }
    if refresh_capes_clicked {
        app.refresh_account_capes();
    }
    if let Some((cid, cname)) = cape_pick {
        app.apply_cape_to_minecraft(cid, cname);
    }
    if let Some(cc_id) = select_custom_cape_id {
        app.selected_cape_id = Some(cc_id);
        app.skin_3d_yaw = std::f32::consts::PI - 0.35;
        app.skin_3d_pitch = 0.12;
        app.skin_3d_dirty = true;
    }
    if let Some(cc) = export_custom_cape {
        app.export_custom_cape_png(&cc);
    }
    if let Some(del_id) = delete_custom_cape_id {
        app.delete_custom_cape(&del_id);
    }
    if let Some((inst_id, pid, mname)) = install_cape_mod {
        app.install_cape_mod_to_instance(&inst_id, pid, mname);
    }
}

fn draw_cape_card(
    ui: &mut egui::Ui,
    label: &str,
    sub_tag: Option<&str>,
    tex: Option<&egui::TextureHandle>,
    active: bool,
    enabled: bool,
) -> bool {
    let resp = egui::Frame::none()
        .fill(if active {
            Palette::GREEN_BG
        } else {
            Color32::from_rgb(30, 33, 41)
        })
        .stroke(Stroke::new(
            if active { 1.5_f32 } else { 1.0_f32 },
            if active {
                Palette::GREEN_BRIGHT
            } else {
                Palette::BORDER
            },
        ))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(8.0, 6.0))
        .show(ui, |ui| {
            ui.set_width(76.0);
            ui.vertical_centered(|ui| {
                let preview_sz = Vec2::new(34.0, 54.0);
                let (rect, _) = ui.allocate_exact_size(preview_sz, egui::Sense::hover());
                if let Some(t) = tex {
                    ui.painter().image(
                        t.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.painter().rect_stroke(
                        rect,
                        Rounding::same(2.0),
                        Stroke::new(1.0_f32, Color32::from_black_alpha(90)),
                    );
                } else {
                    // Clean "No Cape" placeholder
                    ui.painter()
                        .rect_filled(rect, Rounding::same(4.0), Palette::BG_INPUT);
                    ui.painter().rect_stroke(
                        rect,
                        Rounding::same(4.0),
                        Stroke::new(1.0_f32, Palette::BORDER),
                    );
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "⊘",
                        egui::FontId::proportional(18.0),
                        Palette::TEXT_MUTED,
                    );
                }

                if active {
                    let c = Pos2::new(rect.right() - 2.0, rect.top() + 2.0);
                    ui.painter().circle_filled(c, 7.5, Palette::GREEN_BRIGHT);
                    ui.painter().text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        "✓",
                        egui::FontId::proportional(10.0),
                        Color32::from_rgb(15, 22, 18),
                    );
                }

                ui.add_space(3.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(label)
                            .size(11.0)
                            .strong()
                            .color(if active {
                                Palette::GREEN_BRIGHT
                            } else {
                                Palette::TEXT_PRIMARY
                            }),
                    )
                    .truncate(),
                );
                if let Some(sub) = sub_tag {
                    ui.label(
                        egui::RichText::new(sub)
                            .size(9.5)
                            .color(Palette::TEXT_MUTED),
                    );
                }
            });
        })
        .response
        .interact(if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        });

    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    enabled && resp.clicked()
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
