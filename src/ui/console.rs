use crate::app::SimpleLauncherApp;
use crate::models::LogLevel;
use crate::ui::theme::{danger_button, page_title, Palette};
use eframe::egui::{self, Color32, Margin, Rounding, Stroke};

pub fn render_console(app: &mut SimpleLauncherApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        page_title(ui, "Console");

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.running_instance_id.is_some() && danger_button(ui, "Kill Process").clicked() {
                app.stop_running_game();
            }
            if ui.button("Clear").clicked() {
                app.logs.clear();
            }
            if ui.button("Copy").clicked() {
                let text = app
                    .logs
                    .iter()
                    .map(|l| format!("[{}] {}", l.timestamp, l.message))
                    .collect::<Vec<_>>()
                    .join("\n");
                ui.output_mut(|o| o.copied_text = text);
                app.push_toast("Copied logs to clipboard.", false);
            }
            ui.checkbox(&mut app.console_auto_scroll, "Auto-scroll");
            ui.add_sized(
                [210.0, 26.0],
                egui::TextEdit::singleline(&mut app.console_filter).hint_text("Filter logs..."),
            );
        });
    });

    ui.add_space(8.0);

    let filter = app.console_filter.trim().to_ascii_lowercase();
    egui::Frame::none()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(7.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::vertical()
                .stick_to_bottom(app.console_auto_scroll)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if app.logs.is_empty() {
                        ui.label(
                            egui::RichText::new("No logs yet. Launch an instance to view output.")
                                .monospace()
                                .color(Palette::TEXT_MUTED),
                        );
                    } else {
                        for entry in &app.logs {
                            if !filter.is_empty()
                                && !entry.message.to_ascii_lowercase().contains(&filter)
                            {
                                continue;
                            }
                            let color = match entry.level {
                                LogLevel::Info => Color32::from_rgb(206, 212, 222),
                                LogLevel::Warn => Palette::WARN,
                                LogLevel::Error => Palette::DANGER,
                                LogLevel::System => Palette::GREEN_BRIGHT,
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    egui::RichText::new(format!("[{}]", entry.timestamp))
                                        .monospace()
                                        .size(11.5)
                                        .color(Palette::TEXT_MUTED),
                                );
                                ui.label(
                                    egui::RichText::new(&entry.message)
                                        .monospace()
                                        .size(12.0)
                                        .color(color),
                                );
                            });
                        }
                    }
                });
        });
}
