use crate::api::skins;
use crate::app::{SimpleLauncherApp, SkinRegion, SkinTab, SkinTool};
use crate::models::{AccountKind, SkinHistoryEntry, SkinVariant};
use crate::ui::theme::{
    danger_button, green_button, page_title, panel_card, row_card, tag_badge, Palette,
};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

const QUICK_SWATCHES: [Color32; 12] = [
    Color32::from_rgb(241, 194, 155), // light skin
    Color32::from_rgb(198, 134, 66),  // medium skin
    Color32::from_rgb(120, 74, 42),   // dark skin
    Color32::from_rgb(35, 35, 42),    // black/charcoal
    Color32::from_rgb(240, 244, 248), // white
    Color32::from_rgb(220, 56, 56),   // red
    Color32::from_rgb(240, 136, 62),  // orange
    Color32::from_rgb(235, 195, 52),  // gold
    Color32::from_rgb(46, 160, 67),   // green
    Color32::from_rgb(56, 139, 253),  // blue
    Color32::from_rgb(155, 92, 246),  // purple
    Color32::from_rgb(107, 74, 48),   // brown
];

pub fn render_skins(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    // Top row: title + sub-tabs
    ui.horizontal(|ui| {
        page_title(ui, "Skins");
        ui.add_space(10.0);

        for (tab, label) in [
            (SkinTab::Editor, "Skin Editor".to_string()),
            (SkinTab::Stealer, "Skin Stealer".to_string()),
            (
                SkinTab::History,
                format!("History ({})", app.skin_history.len()),
            ),
        ] {
            let active = app.skin_tab == tab;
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
            ))
            .rounding(Rounding::same(5.0));
            if ui.add(btn).clicked() {
                app.skin_tab = tab;
            }
        }
    });

    ui.add_space(8.0);

    match app.skin_tab {
        SkinTab::Editor => render_skin_editor(app, ui),
        SkinTab::Stealer => render_skin_stealer(app, ui),
        SkinTab::History => render_skin_history(app, ui),
    }
}

fn render_skin_editor(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    app.ensure_editor_preview_textures(ui.ctx());

    let is_ms_account = app
        .active_account()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);

    ui.horizontal_top(|ui| {
        // LEFT COLUMN: Character preview + actions
        ui.vertical(|ui| {
            ui.set_width(252.0);
            panel_card().show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Front + Back character previews side by side
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Front")
                                .size(11.0)
                                .color(Palette::TEXT_MUTED),
                        );
                        draw_character_box(ui, app.skin_preview_front.as_ref(), Vec2::new(96.0, 192.0));
                    });
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Back")
                                .size(11.0)
                                .color(Palette::TEXT_MUTED),
                        );
                        draw_character_box(ui, app.skin_preview_back.as_ref(), Vec2::new(96.0, 192.0));
                    });
                });

                ui.add_space(8.0);

                // Overlay toggle
                if ui
                    .checkbox(&mut app.skin_show_overlay, "Show overlay layer (hat/jacket)")
                    .changed()
                {
                    app.skin_preview_dirty = true;
                }

                // Classic / Slim model toggle
                ui.horizontal(|ui| {
                    for v in [SkinVariant::Classic, SkinVariant::Slim] {
                        let active = app.skin_editor_variant == v;
                        if ui
                            .selectable_label(active, v.display_name())
                            .clicked()
                            && !active
                        {
                            app.skin_editor_variant = v;
                            app.skin_preview_dirty = true;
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

                ui.add_space(10.0);

                // Primary Apply to Minecraft button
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
                        egui::RichText::new("Sign in with Microsoft under Accounts to apply skins.")
                            .size(11.0)
                            .color(Palette::WARN),
                    );
                }

                ui.add_space(6.0);

                // Upload PNG & Upload+Apply shortcuts
                ui.horizontal(|ui| {
                    if ui
                        .add_sized([108.0, 26.0], egui::Button::new("Upload PNG..."))
                        .on_hover_text("Load a 64×64 (or 64×32) PNG skin into the editor")
                        .clicked()
                    {
                        app.upload_skin_png_dialog(false);
                    }
                    if ui
                        .add_enabled(
                            !app.skin_uploading && is_ms_account,
                            egui::Button::new("Upload & Apply")
                                .min_size(Vec2::new(112.0, 26.0)),
                        )
                        .on_hover_text("Pick a PNG skin and immediately set it on your Minecraft account")
                        .clicked()
                    {
                        app.upload_skin_png_dialog(true);
                    }
                });

                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !app.skin_stealer_loading && is_ms_account,
                            egui::Button::new("Load My Skin").min_size(Vec2::new(108.0, 26.0)),
                        )
                        .clicked()
                    {
                        app.load_my_current_skin();
                    }
                    if ui
                        .add_sized([112.0, 26.0], egui::Button::new("Save to History"))
                        .clicked()
                    {
                        app.save_editor_skin_to_history("Edited");
                    }
                });

                if ui
                    .add_sized([ui.available_width(), 26.0], egui::Button::new("Export PNG..."))
                    .clicked()
                {
                    app.export_editor_skin_png();
                }
            });
        });

        ui.add_space(10.0);

        // RIGHT COLUMN: Interactive Pixel Canvas
        ui.vertical(|ui| {
            panel_card().show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Region + tools toolbar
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

                // Color picker + swatches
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
                        ui.painter().rect_filled(r.shrink(2.0), Rounding::same(3.0), sw);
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

                // Interactive zoomed pixel canvas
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

                // Draw pixels + checkerboard for transparent areas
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

                        // Checkerboard background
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
                                Stroke::new(0.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                            );
                        }
                    }
                }
                painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, Palette::BORDER_HOVER));

                // Handle paint / erase / fill / eyedropper interaction
                let mut hovered_coord: Option<(usize, usize)> = None;
                if let Some(pos) = resp.hover_pos().or(resp.interact_pointer_pos()) {
                    if rect.contains(pos) {
                        let px = ((pos.x - rect.min.x) / cell).floor() as usize;
                        let py = ((pos.y - rect.min.y) / cell).floor() as usize;
                        if px < rw && py < rh {
                            let gx = rx + px;
                            let gy = ry + py;
                            hovered_coord = Some((gx, gy));

                            // Subtle hover outline
                            let hr = Rect::from_min_size(
                                Pos2::new(
                                    rect.min.x + px as f32 * cell,
                                    rect.min.y + py as f32 * cell,
                                ),
                                Vec2::splat(cell),
                            );
                            painter.rect_stroke(hr, Rounding::ZERO, Stroke::new(1.5_f32, Color32::WHITE));

                            if resp.drag_started() || resp.clicked() {
                                app.skin_editor_stroke_snapshot_taken = false;
                            }

                            if resp.clicked() || resp.dragged() {
                                match app.skin_editor_tool {
                                    SkinTool::Pencil => {
                                        let c = app.skin_editor_color;
                                        app.skin_editor_set_pixel(gx, gy, [c.r(), c.g(), c.b(), 255]);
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
                    .unwrap_or_else(|| "Left-click or drag on the canvas to edit pixels".to_string());
                ui.label(egui::RichText::new(coord_str).size(11.0).color(Palette::TEXT_MUTED));
            });
        });
    });
}

fn render_skin_stealer(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    let is_ms_account = app
        .active_account()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);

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
                // Front & Back preview
                draw_character_box(ui, app.stolen_preview_front.as_ref(), Vec2::new(112.0, 224.0));
                ui.add_space(8.0);
                draw_character_box(ui, app.stolen_preview_back.as_ref(), Vec2::new(112.0, 224.0));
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
                            egui::RichText::new("Sign in with Microsoft under Accounts to equip skins.")
                                .size(11.5)
                                .color(Palette::WARN),
                        );
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Open in Skin Editor").clicked() {
                            app.load_skin_into_editor(
                                stolen.username.clone(),
                                stolen.variant,
                                &stolen.png_bytes,
                            );
                            app.skin_tab = SkinTab::Editor;
                        }
                        if ui.button("Save to History").clicked() {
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
                ui.label(egui::RichText::new("Look up any Minecraft Java player's skin").strong());
                ui.label(
                    egui::RichText::new(
                        "Preview front & back, open it in the pixel editor, save it to your history, or equip it in one click.",
                    )
                    .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(28.0);
            });
        });
    }
}

fn render_skin_history(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    let is_ms_account = app
        .active_account()
        .map(|a| a.kind == AccountKind::Microsoft)
        .unwrap_or(false);

    if app.skin_history.is_empty() {
        panel_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);
                ui.label(egui::RichText::new("No skin history yet").strong());
                ui.label(
                    egui::RichText::new(
                        "Every skin you upload, edit, apply, or steal is saved here so you can switch back anytime.",
                    )
                    .color(Palette::TEXT_SECONDARY),
                );
                ui.add_space(28.0);
            });
        });
        return;
    }

    let entries: Vec<SkinHistoryEntry> = app.skin_history.clone();
    let mut equip_entry: Option<SkinHistoryEntry> = None;
    let mut edit_entry: Option<SkinHistoryEntry> = None;
    let mut export_entry: Option<SkinHistoryEntry> = None;
    let mut delete_id: Option<String> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        let avail_w = ui.available_width();
        let card_min_w = 240.0;
        let cols = ((avail_w / (card_min_w + 10.0)).floor() as usize).max(1);
        let card_w = ((avail_w - (cols.saturating_sub(1) as f32) * 10.0) / cols as f32).max(210.0);

        for chunk in entries.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for entry in chunk {
                    let tex = app.ensure_history_skin_texture(ui.ctx(), entry);
                    panel_card().show(ui, |ui| {
                        ui.set_width(card_w - 24.0);
                        ui.horizontal_top(|ui| {
                            draw_character_box(ui, tex.as_ref(), Vec2::new(56.0, 112.0));
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.label(
                                    egui::RichText::new(&entry.name)
                                        .size(14.0)
                                        .strong()
                                        .color(Palette::TEXT_PRIMARY),
                                );
                                ui.label(
                                    egui::RichText::new(&entry.source)
                                        .size(11.5)
                                        .color(Palette::TEXT_SECONDARY),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{}  ·  Used {}x",
                                        match entry.variant {
                                            SkinVariant::Classic => "Classic",
                                            SkinVariant::Slim => "Slim",
                                        },
                                        entry.use_count
                                    ))
                                    .size(11.0)
                                    .color(Palette::TEXT_MUTED),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        entry.last_used.format("%b %d, %Y").to_string(),
                                    )
                                    .size(10.5)
                                    .color(Palette::TEXT_MUTED),
                                );

                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(
                                            !app.skin_uploading && is_ms_account,
                                            egui::Button::new(
                                                egui::RichText::new("Equip")
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(Palette::GREEN),
                                        )
                                        .clicked()
                                    {
                                        equip_entry = Some(entry.clone());
                                    }
                                    if ui.button("Edit").clicked() {
                                        edit_entry = Some(entry.clone());
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.small_button("Export").clicked() {
                                        export_entry = Some(entry.clone());
                                    }
                                    if danger_button(ui, "Delete").clicked() {
                                        delete_id = Some(entry.id.clone());
                                    }
                                });
                            });
                        });
                    });
                }
            });
            ui.add_space(10.0);
        }
    });

    if let Some(entry) = equip_entry {
        let p = app.storage.skin_file_path(&entry.id);
        if let Ok(bytes) = std::fs::read(&p) {
            app.equip_skin_bytes(entry.name, entry.variant, entry.source, bytes);
        }
    }
    if let Some(entry) = edit_entry {
        let p = app.storage.skin_file_path(&entry.id);
        if let Ok(bytes) = std::fs::read(&p) {
            app.load_skin_into_editor(entry.name, entry.variant, &bytes);
            app.skin_tab = SkinTab::Editor;
        }
    }
    if let Some(entry) = export_entry {
        let p = app.storage.skin_file_path(&entry.id);
        if let Ok(bytes) = std::fs::read(&p) {
            if let Some(dest) = rfd::FileDialog::new()
                .set_file_name(format!("{}.png", entry.name.replace(' ', "_")))
                .add_filter("PNG Skin", &["png"])
                .save_file()
            {
                if std::fs::write(dest, bytes).is_ok() {
                    app.push_toast("Exported skin PNG.", false);
                }
            }
        }
    }
    if let Some(id) = delete_id {
        if let Ok(updated) = app.storage.delete_skin_from_history(&id) {
            app.skin_history = updated;
            app.history_skin_textures.remove(&id);
            app.push_toast("Removed skin from history.", false);
        }
    }
}

fn draw_character_box(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, size: Vec2) {
    egui::Frame::none()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::same(6.0))
        .show(ui, |ui| {
            if let Some(t) = tex {
                ui.add(egui::Image::new(t).fit_to_exact_size(size));
            } else {
                ui.allocate_exact_size(size, egui::Sense::hover());
            }
        });
}

#[allow(dead_code)]
fn _keep_green_button_used() {
    let _ = green_button;
    let _ = skins::make_default_skin_rgba;
}
