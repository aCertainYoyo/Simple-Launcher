use crate::app::{ActiveTab, SimpleLauncherApp};
use crate::models::{Account, AccountKind};
use crate::ui::theme::{draw_checkmark, draw_chevron, Palette};
use crate::updater::APP_VERSION;
use eframe::egui::{self, Color32, Margin, Pos2, Rect, Rounding, Stroke, Vec2};

#[derive(Clone, Copy)]
enum NavIcon {
    Instances,
    Browse,
    Skins,
    Console,
    Accounts,
    Settings,
}

pub fn render_sidebar(app: &mut SimpleLauncherApp, ctx: &egui::Context) {
    let mut account_footer_rect: Option<Rect> = None;

    egui::SidePanel::left("main_sidebar")
        .resizable(false)
        .exact_width(214.0)
        .frame(
            egui::Frame::none()
                .fill(Palette::BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .inner_margin(Margin::symmetric(10.0, 12.0)),
        )
        .show(ctx, |ui| {
            // App logo + name
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                if let Some(ref logo) = app.logo_texture {
                    ui.add(
                        egui::Image::new(logo)
                            .fit_to_exact_size(Vec2::splat(30.0))
                            .rounding(Rounding::same(6.0)),
                    );
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        egui::RichText::new("Simple Launcher")
                            .size(14.5)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(format!("v{}", APP_VERSION))
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    );
                });
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            if nav_button(
                ui,
                NavIcon::Instances,
                "Instances",
                matches!(app.active_tab, ActiveTab::Home | ActiveTab::InstanceDetail(_)),
                None,
            ) {
                app.active_tab = ActiveTab::Home;
            }

            if nav_button(
                ui,
                NavIcon::Browse,
                "Browse Mods",
                app.active_tab == ActiveTab::Browse,
                None,
            ) {
                app.active_tab = ActiveTab::Browse;
                if app.modrinth_hits.is_empty() && !app.modrinth_loading {
                    app.trigger_modrinth_search(true);
                }
            }

            if nav_button(
                ui,
                NavIcon::Skins,
                "Skins",
                app.active_tab == ActiveTab::Skins,
                None,
            ) {
                app.active_tab = ActiveTab::Skins;
            }

            let console_dot = app
                .running_instance_id
                .is_some()
                .then_some(Palette::GREEN_BRIGHT);
            if nav_button(
                ui,
                NavIcon::Console,
                "Console",
                app.active_tab == ActiveTab::Console,
                console_dot,
            ) {
                app.active_tab = ActiveTab::Console;
            }

            if nav_button(
                ui,
                NavIcon::Accounts,
                "Accounts",
                app.active_tab == ActiveTab::Accounts,
                None,
            ) {
                app.active_tab = ActiveTab::Accounts;
            }

            let update_dot = app.available_update.is_some().then_some(Palette::BLUE);
            if nav_button(
                ui,
                NavIcon::Settings,
                "Settings",
                app.active_tab == ActiveTab::Settings,
                update_dot,
            ) {
                app.active_tab = ActiveTab::Settings;
            }

            // Running instance compact strip
            if let Some(ref run_id) = app.running_instance_id.clone() {
                let run_name = app
                    .instances
                    .iter()
                    .find(|i| &i.id == run_id)
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| "Minecraft".to_string());

                ui.add_space(12.0);
                egui::Frame::none()
                    .fill(Palette::GREEN_BG)
                    .stroke(Stroke::new(1.0_f32, Palette::GREEN))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(dot.center(), 3.5, Palette::GREEN_BRIGHT);
                            ui.label(
                                egui::RichText::new("Running")
                                    .size(11.0)
                                    .strong()
                                    .color(Palette::GREEN_BRIGHT),
                            );
                        });
                        ui.label(
                            egui::RichText::new(run_name)
                                .size(12.5)
                                .color(Palette::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        if ui
                            .add_sized(
                                [ui.available_width(), 24.0],
                                egui::Button::new(
                                    egui::RichText::new("Stop")
                                        .size(11.5)
                                        .color(Palette::DANGER),
                                )
                                .fill(Palette::DANGER_BG)
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(130, 44, 46))),
                            )
                            .clicked()
                        {
                            app.stop_running_game();
                        }
                    });
            }

            // ---- Bottom pinned Modrinth-style "Playing as" Account Switcher ----
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                let active_acc = app.active_account().cloned();
                let is_ms = active_acc
                    .as_ref()
                    .map(|a| a.kind == AccountKind::Microsoft)
                    .unwrap_or(false);

                let card_bg = if is_ms {
                    Color32::from_rgb(29, 39, 34)
                } else {
                    Palette::BG_SURFACE
                };
                let card_border = if app.account_switcher_open {
                    Palette::GREEN
                } else if is_ms {
                    Color32::from_rgb(44, 62, 52)
                } else {
                    Palette::BORDER
                };

                let frame = egui::Frame::none()
                    .fill(card_bg)
                    .stroke(Stroke::new(1.0_f32, card_border))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::symmetric(10.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(ref acc) = active_acc {
                            let avatar = app.ensure_account_avatar(ui.ctx(), acc);
                            ui.horizontal(|ui| {
                                draw_account_avatar(ui, avatar.as_ref(), acc, 30.0);
                                ui.add_space(2.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&acc.username)
                                                .size(13.0)
                                                .strong()
                                                .color(Palette::TEXT_PRIMARY),
                                        )
                                        .truncate(),
                                    );
                                    let kind_lbl = match acc.kind {
                                        AccountKind::Microsoft => "Minecraft account",
                                        AccountKind::Offline => "Offline account",
                                    };
                                    ui.label(
                                        egui::RichText::new(kind_lbl)
                                            .size(10.5)
                                            .color(Palette::TEXT_SECONDARY),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (chev_r, _) = ui.allocate_exact_size(
                                            Vec2::splat(16.0),
                                            egui::Sense::hover(),
                                        );
                                        draw_chevron(
                                            ui.painter(),
                                            chev_r.center(),
                                            !app.account_switcher_open,
                                            Palette::TEXT_SECONDARY,
                                        );
                                    },
                                );
                            });
                        } else {
                            ui.label(
                                egui::RichText::new("+ Sign in / Add account")
                                    .size(12.5)
                                    .color(Palette::TEXT_SECONDARY),
                            );
                        }
                    });

                let click_resp = frame.response.interact(egui::Sense::click());
                account_footer_rect = Some(click_resp.rect);
                if click_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if click_resp.clicked() {
                    app.account_switcher_open = !app.account_switcher_open;
                }

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Playing as")
                        .size(12.0)
                        .strong()
                        .color(Palette::TEXT_PRIMARY),
                );
            });
        });

    // ---- Floating "Playing as" Account Switcher Popup (Reference Image 4) ----
    if app.account_switcher_open {
        if let Some(footer_r) = account_footer_rect {
            let popup_w = 216.0_f32;
            let row_h = 36.0_f32;
            let popup_h = (app.accounts.len() as f32 * row_h) + 56.0;
            let popup_pos = Pos2::new(
                footer_r.left(),
                (footer_r.top() - popup_h - 8.0).max(16.0),
            );

            let mut switched_to: Option<String> = None;
            let mut open_accounts_tab = false;

            let area_resp = egui::Area::new(egui::Id::new("playing_as_switcher_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(popup_pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(28, 31, 38))
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_HOVER))
                        .rounding(Rounding::same(12.0))
                        .shadow(egui::epaint::Shadow {
                            offset: Vec2::new(0.0, 6.0),
                            blur: 20.0,
                            spread: 2.0,
                            color: Color32::from_black_alpha(150),
                        })
                        .inner_margin(Margin::symmetric(8.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width(popup_w - 16.0);
                            let active_id = app.active_account().map(|a| a.id.clone());
                            let accounts_snap = app.accounts.clone();

                            for acc in &accounts_snap {
                                let is_cur = active_id.as_deref() == Some(acc.id.as_str());
                                let avatar = app.ensure_account_avatar(ui.ctx(), acc);

                                let row = egui::Frame::none()
                                    .fill(if is_cur {
                                        Color32::from_rgba_unmultiplied(46, 160, 67, 18)
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .rounding(Rounding::same(7.0))
                                    .inner_margin(Margin::symmetric(6.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            draw_account_avatar(ui, avatar.as_ref(), acc, 24.0);
                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new(&acc.username)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(if is_cur {
                                                        Color32::WHITE
                                                    } else {
                                                        Palette::TEXT_SECONDARY
                                                    }),
                                            );
                                            if is_cur {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        let (chk_r, _) = ui.allocate_exact_size(
                                                            Vec2::splat(16.0),
                                                            egui::Sense::hover(),
                                                        );
                                                        draw_checkmark(
                                                            ui.painter(),
                                                            chk_r.center(),
                                                            7.0,
                                                            Palette::GREEN_BRIGHT,
                                                        );
                                                    },
                                                );
                                            }
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click());

                                if row.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if row.clicked() {
                                    switched_to = Some(acc.id.clone());
                                }
                            }

                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);

                            let add_row = egui::Frame::none()
                                .rounding(Rounding::same(7.0))
                                .inner_margin(Margin::symmetric(8.0, 6.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("+")
                                                .size(15.0)
                                                .color(Palette::TEXT_SECONDARY),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new("Add account")
                                                .size(13.5)
                                                .strong()
                                                .color(Palette::TEXT_PRIMARY),
                                        );
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());
                            if add_row.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if add_row.clicked() {
                                open_accounts_tab = true;
                            }
                        });
                });

            if let Some(id) = switched_to {
                app.switch_active_account(&id);
                app.account_switcher_open = false;
            } else if open_accounts_tab {
                app.active_tab = ActiveTab::Accounts;
                app.account_switcher_open = false;
            } else if ctx.input(|i| i.pointer.any_pressed()) {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                    if !area_resp.response.rect.contains(pos) && !footer_r.contains(pos) {
                        app.account_switcher_open = false;
                    }
                }
            }
        }
    }
}

fn draw_account_avatar(
    ui: &mut egui::Ui,
    tex: Option<&egui::TextureHandle>,
    acc: &Account,
    size: f32,
) {
    let sz = Vec2::splat(size);
    if let Some(t) = tex {
        ui.add(
            egui::Image::new(t)
                .fit_to_exact_size(sz)
                .rounding(Rounding::same(5.0)),
        );
    } else {
        let (av_rect, _) = ui.allocate_exact_size(sz, egui::Sense::hover());
        let av_bg = match acc.kind {
            AccountKind::Microsoft => Palette::BLUE_BG,
            AccountKind::Offline => Palette::BG_ELEVATED,
        };
        ui.painter()
            .rect_filled(av_rect, Rounding::same(5.0), av_bg);
        ui.painter().rect_stroke(
            av_rect,
            Rounding::same(5.0),
            Stroke::new(1.0_f32, Palette::BORDER),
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
            egui::FontId::proportional(size * 0.48),
            Palette::TEXT_PRIMARY,
        );
    }
}

fn nav_button(
    ui: &mut egui::Ui,
    icon: NavIcon,
    label: &str,
    selected: bool,
    dot_color: Option<Color32>,
) -> bool {
    let bg = if selected {
        Palette::BG_ELEVATED
    } else {
        Color32::TRANSPARENT
    };
    let fg = if selected {
        Color32::WHITE
    } else {
        Palette::TEXT_SECONDARY
    };

    let resp = egui::Frame::none()
        .fill(bg)
        .stroke(if selected {
            Stroke::new(1.0_f32, Palette::BORDER)
        } else {
            Stroke::NONE
        })
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(9.0, 7.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                draw_nav_icon(
                    ui.painter(),
                    icon_rect,
                    icon,
                    if selected { Palette::GREEN_BRIGHT } else { fg },
                );
                ui.add_space(2.0);
                ui.label(egui::RichText::new(label).size(13.5).color(fg));

                if let Some(dot) = dot_color {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (r, _) =
                            ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, dot);
                    });
                }
            });
        })
        .response
        .interact(egui::Sense::click());

    if resp.hovered() && !selected {
        ui.painter().rect_filled(
            resp.rect,
            Rounding::same(6.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        );
    }

    resp.clicked()
}

fn draw_nav_icon(painter: &egui::Painter, r: Rect, icon: NavIcon, color: Color32) {
    let s = Stroke::new(1.5_f32, color);
    let c = r.center();
    match icon {
        NavIcon::Instances => {
            let sz = 5.0;
            for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                let box_r =
                    Rect::from_center_size(Pos2::new(c.x + dx, c.y + dy), Vec2::splat(sz));
                painter.rect_stroke(box_r, Rounding::same(1.0), s);
            }
        }
        NavIcon::Browse => {
            let glass = Pos2::new(c.x - 1.5, c.y - 1.5);
            painter.circle_stroke(glass, 4.8, s);
            painter.line_segment(
                [
                    Pos2::new(glass.x + 3.4, glass.y + 3.4),
                    Pos2::new(c.x + 6.0, c.y + 6.0),
                ],
                s,
            );
        }
        NavIcon::Skins => {
            let head = Rect::from_center_size(c, Vec2::splat(11.0));
            painter.rect_stroke(head, Rounding::same(1.5), s);
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x - 2.3, c.y - 0.5), Vec2::splat(2.0)),
                Rounding::ZERO,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x + 2.3, c.y - 0.5), Vec2::splat(2.0)),
                Rounding::ZERO,
                color,
            );
        }
        NavIcon::Console => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5, c.y - 3.5), Pos2::new(c.x - 1.5, c.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - 1.5, c.y), Pos2::new(c.x - 5.5, c.y + 3.5)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 0.5, c.y + 3.5), Pos2::new(c.x + 5.5, c.y + 3.5)],
                s,
            );
        }
        NavIcon::Accounts => {
            painter.circle_stroke(Pos2::new(c.x, c.y - 2.8), 3.0, s);
            painter.line_segment(
                [Pos2::new(c.x - 5.0, c.y + 5.5), Pos2::new(c.x + 5.0, c.y + 5.5)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - 5.0, c.y + 5.5), Pos2::new(c.x - 3.5, c.y + 2.2)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 5.0, c.y + 5.5), Pos2::new(c.x + 3.5, c.y + 2.2)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.5, c.y + 2.2), Pos2::new(c.x + 3.5, c.y + 2.2)],
                s,
            );
        }
        NavIcon::Settings => {
            painter.circle_stroke(c, 4.5, s);
            painter.circle_filled(c, 1.5, color);
        }
    }
}
