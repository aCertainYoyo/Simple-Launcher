use crate::models::LoaderType;
use eframe::egui::{self, Color32, Margin, Rounding, Stroke, Vec2};

/// Clean neutral dark desktop launcher palette (Minecraft green primary actions,
/// quiet charcoal surfaces, subtle 1px borders).
pub struct Palette;

impl Palette {
    pub const BG_CANVAS: Color32 = Color32::from_rgb(22, 24, 29); // #16181d
    pub const BG_SIDEBAR: Color32 = Color32::from_rgb(17, 19, 23); // #111317
    pub const BG_SURFACE: Color32 = Color32::from_rgb(28, 31, 38); // #1c1f26
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(36, 40, 50); // #242832
    pub const BG_INPUT: Color32 = Color32::from_rgb(18, 20, 26); // #12141a

    pub const BORDER: Color32 = Color32::from_rgb(44, 49, 60); // #2c313c
    pub const BORDER_HOVER: Color32 = Color32::from_rgb(72, 79, 94);

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 237, 243); // #e6edf3
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(139, 148, 158); // #8b949e
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(101, 109, 118); // #656d76

    pub const GREEN: Color32 = Color32::from_rgb(46, 160, 67); // #2ea043
    pub const GREEN_BRIGHT: Color32 = Color32::from_rgb(63, 185, 80); // #3fb950
    pub const GREEN_BG: Color32 = Color32::from_rgb(22, 46, 30);

    pub const BLUE: Color32 = Color32::from_rgb(56, 139, 253); // #388bfd
    pub const BLUE_BG: Color32 = Color32::from_rgb(24, 38, 60);

    pub const WARN: Color32 = Color32::from_rgb(210, 153, 34); // #d29922
    pub const DANGER: Color32 = Color32::from_rgb(248, 81, 73); // #f85149
    pub const DANGER_BG: Color32 = Color32::from_rgb(58, 24, 26);

    pub const LOADER_VANILLA: Color32 = Color32::from_rgb(63, 185, 80);
    pub const LOADER_FABRIC: Color32 = Color32::from_rgb(219, 194, 158);
    pub const LOADER_FORGE: Color32 = Color32::from_rgb(110, 168, 254);
    pub const LOADER_NEOFORGE: Color32 = Color32::from_rgb(240, 136, 62);

    // Classic Minecraft block-inspired instance colors
    pub const INSTANCE_COLORS: [Color32; 6] = [
        Color32::from_rgb(63, 185, 80),  // Grass
        Color32::from_rgb(88, 166, 255), // Diamond
        Color32::from_rgb(240, 136, 62), // Copper
        Color32::from_rgb(188, 140, 255),// Amethyst
        Color32::from_rgb(210, 153, 34), // Gold
        Color32::from_rgb(248, 81, 73),  // Redstone
    ];
}

pub fn loader_color(loader: LoaderType) -> Color32 {
    match loader {
        LoaderType::Vanilla => Palette::LOADER_VANILLA,
        LoaderType::Fabric => Palette::LOADER_FABRIC,
        LoaderType::Forge => Palette::LOADER_FORGE,
        LoaderType::NeoForge => Palette::LOADER_NEOFORGE,
    }
}

pub fn apply_launcher_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 7.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.window_margin = Margin::same(14.0);
    style.spacing.slider_width = 190.0;
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.floating = true;

    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Palette::BG_SURFACE;
    visuals.panel_fill = Palette::BG_CANVAS;
    visuals.faint_bg_color = Palette::BG_ELEVATED;
    visuals.extreme_bg_color = Palette::BG_INPUT;
    visuals.code_bg_color = Palette::BG_INPUT;

    visuals.window_rounding = Rounding::same(8.0);
    visuals.window_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 20.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(56, 139, 253, 70);
    visuals.selection.stroke = Stroke::new(1.0_f32, Palette::BLUE);

    visuals.widgets.noninteractive.bg_fill = Palette::BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = Palette::BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = Palette::BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 51, 63);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(46, 51, 63);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);

    visuals.widgets.active.bg_fill = Color32::from_rgb(54, 60, 74);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(54, 60, 74);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Palette::GREEN);
    visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(6.0);

    visuals.override_text_color = Some(Palette::TEXT_PRIMARY);
    style.visuals = visuals;

    use egui::{FontFamily, FontId, TextStyle};
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(19.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );

    ctx.set_style(style);
}

pub fn panel_card() -> egui::Frame {
    egui::Frame::none()
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(12.0))
}

pub fn row_card() -> egui::Frame {
    egui::Frame::none()
        .fill(Palette::BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .rounding(Rounding::same(7.0))
        .inner_margin(Margin::symmetric(12.0, 9.0))
}

pub fn tag_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26);
    let border = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90);
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(6.0, 1.5))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(11.0).strong().color(color));
        });
}

pub fn green_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).strong().color(Color32::WHITE))
        .fill(Palette::GREEN)
        .stroke(Stroke::new(1.0_f32, Palette::GREEN_BRIGHT))
        .rounding(Rounding::same(6.0));
    ui.add(btn)
}

pub fn danger_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(Palette::DANGER))
        .fill(Palette::DANGER_BG)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(130, 44, 46)))
        .rounding(Rounding::same(6.0));
    ui.add(btn)
}

pub fn page_title(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .size(20.0)
            .strong()
            .color(Palette::TEXT_PRIMARY),
    );
}

/// Modrinth-style smooth green/slate pill toggle switch.
pub fn pill_toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired_size = Vec2::new(34.0, 18.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = 0.5 * rect.height();
        let bg = if *on {
            Palette::GREEN
        } else {
            Color32::from_rgb(56, 62, 74)
        };
        ui.painter().rect_filled(rect, Rounding::same(radius), bg);
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = egui::pos2(circle_x, rect.center().y);
        ui.painter()
            .circle_filled(center, 0.72 * radius, Color32::WHITE);
    }
    response
}

/// Crisp vector-drawn vertical three-dots (`⋮`) button that opens a dropdown menu below it.
/// Never relies on font glyphs so it renders cleanly on Windows, macOS, and Linux.
pub fn three_dots_menu_button(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    size: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let popup_id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));

    let bg = if is_open {
        Palette::BG_ELEVATED
    } else if resp.hovered() {
        Color32::from_rgb(46, 51, 63)
    } else {
        Color32::TRANSPARENT
    };
    let border = if is_open || resp.hovered() {
        Palette::BORDER_HOVER
    } else {
        Palette::BORDER
    };

    ui.painter()
        .rect_filled(rect, Rounding::same(7.0), bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(7.0), Stroke::new(1.0_f32, border));

    let dot_col = if is_open || resp.hovered() {
        Color32::WHITE
    } else {
        Palette::TEXT_SECONDARY
    };
    let c = rect.center();
    let step = (size * 0.17).clamp(4.0, 5.5);
    let r = (size * 0.062).clamp(1.6, 2.1);
    for dy in [-step, 0.0, step] {
        ui.painter()
            .circle_filled(egui::pos2(c.x, c.y + dy), r, dot_col);
    }

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    egui::popup::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(170.0);
            add_contents(ui);
        },
    );
}

/// Crisp vector-drawn gear button for Instance Settings.
pub fn gear_icon_button(ui: &mut egui::Ui, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::click());
    let bg = if active {
        Palette::GREEN_BG
    } else if resp.hovered() {
        Color32::from_rgb(46, 51, 63)
    } else {
        Palette::BG_ELEVATED
    };
    let border = if active {
        Palette::GREEN
    } else if resp.hovered() {
        Palette::BORDER_HOVER
    } else {
        Palette::BORDER
    };
    let fg = if active {
        Palette::GREEN_BRIGHT
    } else if resp.hovered() {
        Color32::WHITE
    } else {
        Palette::TEXT_PRIMARY
    };

    ui.painter().rect_filled(rect, Rounding::same(17.0), bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(17.0), Stroke::new(1.0_f32, border));

    let c = rect.center();
    let s = Stroke::new(1.6_f32, fg);
    ui.painter().circle_stroke(c, 4.6, s);
    ui.painter().circle_filled(c, 1.5, fg);
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let p0 = egui::pos2(c.x + ang.cos() * 5.2, c.y + ang.sin() * 5.2);
        let p1 = egui::pos2(c.x + ang.cos() * 7.4, c.y + ang.sin() * 7.4);
        ui.painter().line_segment([p0, p1], Stroke::new(1.8_f32, fg));
    }

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Crisp vector-drawn checkmark (never relies on font glyphs).
pub fn draw_checkmark(painter: &egui::Painter, center: egui::Pos2, scale: f32, color: Color32) {
    let s = Stroke::new((scale * 0.28).max(1.6), color);
    let p0 = egui::pos2(center.x - scale * 0.55, center.y + scale * 0.05);
    let p1 = egui::pos2(center.x - scale * 0.12, center.y + scale * 0.48);
    let p2 = egui::pos2(center.x + scale * 0.60, center.y - scale * 0.45);
    painter.line_segment([p0, p1], s);
    painter.line_segment([p1, p2], s);
}

/// Crisp vector-drawn chevron (`up = true` points up, `up = false` points down).
pub fn draw_chevron(painter: &egui::Painter, center: egui::Pos2, up: bool, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    let dy = if up { -2.2 } else { 2.2 };
    let left = egui::pos2(center.x - 4.0, center.y - dy);
    let mid = egui::pos2(center.x, center.y + dy);
    let right = egui::pos2(center.x + 4.0, center.y - dy);
    painter.line_segment([left, mid], s);
    painter.line_segment([mid, right], s);
}

/// Crisp vector-drawn "no / empty" circle-slash icon.
pub fn draw_circle_slash(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    painter.circle_stroke(center, radius, s);
    let d = radius * 0.7;
    painter.line_segment(
        [egui::pos2(center.x - d, center.y + d), egui::pos2(center.x + d, center.y - d)],
        s,
    );
}

/// Crisp vector-drawn close / delete `X` icon button.
#[allow(dead_code)]
pub fn close_icon_button(ui: &mut egui::Ui, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, Rounding::same(5.0), Palette::DANGER_BG);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fg = if resp.hovered() { Palette::DANGER } else { color };
    let c = rect.center();
    let d = size * 0.22;
    let s = Stroke::new(1.5_f32, fg);
    ui.painter().line_segment([egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)], s);
    ui.painter().line_segment([egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)], s);
    resp
}

/// Crisp vector-drawn circular back-arrow button (never relies on missing `←` font glyph).
pub fn back_arrow_button(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(46, 51, 63)
    } else {
        Palette::BG_ELEVATED
    };
    let border = if resp.hovered() {
        Palette::BORDER_HOVER
    } else {
        Palette::BORDER
    };
    let fg = if resp.hovered() {
        Color32::WHITE
    } else {
        Palette::TEXT_PRIMARY
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(size * 0.5), bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(size * 0.5), Stroke::new(1.0_f32, border));

    let c = rect.center();
    let half = size * 0.20;
    let tip = egui::pos2(c.x - half, c.y);
    let tail = egui::pos2(c.x + half, c.y);
    let s = Stroke::new(1.7_f32, fg);
    ui.painter().line_segment([tip, tail], s);
    ui.painter()
        .line_segment([tip, egui::pos2(tip.x + half * 0.72, tip.y - half * 0.72)], s);
    ui.painter()
        .line_segment([tip, egui::pos2(tip.x + half * 0.72, tip.y + half * 0.72)], s);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Clean button with a crisp vector back arrow and text label (replaces `"← ..."` buttons).
pub fn back_label_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font_id = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, Palette::TEXT_PRIMARY);
    let desired = Vec2::new(galley.size().x + 36.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(46, 51, 63)
    } else {
        Palette::BG_ELEVATED
    };
    let border = if resp.hovered() {
        Palette::BORDER_HOVER
    } else {
        Palette::BORDER
    };
    let fg = if resp.hovered() {
        Color32::WHITE
    } else {
        Palette::TEXT_PRIMARY
    };
    ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.0_f32, border));

    let ac = egui::pos2(rect.left() + 15.0, rect.center().y);
    let tip = egui::pos2(ac.x - 4.5, ac.y);
    let tail = egui::pos2(ac.x + 4.5, ac.y);
    let s = Stroke::new(1.5_f32, fg);
    ui.painter().line_segment([tip, tail], s);
    ui.painter()
        .line_segment([tip, egui::pos2(tip.x + 3.4, tip.y - 3.4)], s);
    ui.painter()
        .line_segment([tip, egui::pos2(tip.x + 3.4, tip.y + 3.4)], s);

    ui.painter().text(
        egui::pos2(rect.left() + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.0),
        fg,
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Crisp vector-drawn Modrinth-style trash bin icon button (for deleting mods/packs).
pub fn trash_icon_button(ui: &mut egui::Ui, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, Rounding::same(6.0), Palette::DANGER_BG);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fg = if resp.hovered() {
        Palette::DANGER
    } else {
        color
    };
    let c = rect.center();
    let s = Stroke::new(1.35_f32, fg);
    let w = size * 0.24;
    let top_y = c.y - size * 0.16;
    let bot_y = c.y + size * 0.24;

    // Lid line + small top handle
    ui.painter()
        .line_segment([egui::pos2(c.x - w - 1.5, top_y), egui::pos2(c.x + w + 1.5, top_y)], s);
    ui.painter().line_segment(
        [egui::pos2(c.x - w * 0.45, top_y - 2.3), egui::pos2(c.x + w * 0.45, top_y - 2.3)],
        s,
    );
    ui.painter().line_segment(
        [egui::pos2(c.x - w * 0.45, top_y - 2.3), egui::pos2(c.x - w * 0.45, top_y)],
        s,
    );
    ui.painter().line_segment(
        [egui::pos2(c.x + w * 0.45, top_y - 2.3), egui::pos2(c.x + w * 0.45, top_y)],
        s,
    );

    // Bin body (left, bottom, right)
    let bl = egui::pos2(c.x - w * 0.82, bot_y);
    let br = egui::pos2(c.x + w * 0.82, bot_y);
    let tl = egui::pos2(c.x - w, top_y);
    let tr = egui::pos2(c.x + w, top_y);
    ui.painter().line_segment([tl, bl], s);
    ui.painter().line_segment([bl, br], s);
    ui.painter().line_segment([br, tr], s);

    // Two subtle vertical ribs inside the bin
    let rib_s = Stroke::new(1.1_f32, fg);
    ui.painter().line_segment(
        [egui::pos2(c.x - w * 0.32, top_y + 2.5), egui::pos2(c.x - w * 0.28, bot_y - 2.2)],
        rib_s,
    );
    ui.painter().line_segment(
        [egui::pos2(c.x + w * 0.32, top_y + 2.5), egui::pos2(c.x + w * 0.28, bot_y - 2.2)],
        rib_s,
    );
    resp
}

/// Crisp vector-drawn download arrow + tray icon (replaces missing `↓` font glyph).
pub fn draw_download_icon(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let c = rect.center();
    let s = Stroke::new(1.3_f32, color);
    let h = size * 0.34;
    let tip = egui::pos2(c.x, c.y + h * 0.55);
    // Vertical shaft
    ui.painter()
        .line_segment([egui::pos2(c.x, c.y - h), tip], s);
    // Arrow head
    ui.painter()
        .line_segment([tip, egui::pos2(c.x - h * 0.65, tip.y - h * 0.62)], s);
    ui.painter()
        .line_segment([tip, egui::pos2(c.x + h * 0.65, tip.y - h * 0.62)], s);
    // Bottom tray bar
    let tray_y = c.y + h;
    ui.painter().line_segment(
        [egui::pos2(c.x - h * 0.85, tray_y), egui::pos2(c.x + h * 0.85, tray_y)],
        s,
    );
}

/// Crisp vector-drawn horizontal double arrow (`↔`) for 3D drag-to-rotate hint.
pub fn draw_rotate_arrows(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size * 1.25, size), egui::Sense::hover());
    let c = rect.center();
    let s = Stroke::new(1.3_f32, color);
    let half = size * 0.44;
    let left = egui::pos2(c.x - half, c.y);
    let right = egui::pos2(c.x + half, c.y);
    ui.painter().line_segment([left, right], s);
    ui.painter()
        .line_segment([left, egui::pos2(left.x + 2.8, left.y - 2.6)], s);
    ui.painter()
        .line_segment([left, egui::pos2(left.x + 2.8, left.y + 2.6)], s);
    ui.painter()
        .line_segment([right, egui::pos2(right.x - 2.8, right.y - 2.6)], s);
    ui.painter()
        .line_segment([right, egui::pos2(right.x - 2.8, right.y + 2.6)], s);
}

/// Clean Modrinth-style neutral 3D cube placeholder icon for local mods/packs without an embedded icon.
pub fn draw_cube_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    painter.rect_filled(rect, Rounding::same(7.0), Palette::BG_ELEVATED);
    painter.rect_stroke(
        rect,
        Rounding::same(7.0),
        Stroke::new(1.0_f32, Palette::BORDER),
    );
    let c = rect.center();
    let r = rect.width() * 0.27;
    let dx = r * 0.866;
    let dy = r * 0.5;

    let top = egui::pos2(c.x, c.y - r);
    let tr = egui::pos2(c.x + dx, c.y - dy);
    let br = egui::pos2(c.x + dx, c.y + dy);
    let bot = egui::pos2(c.x, c.y + r);
    let bl = egui::pos2(c.x - dx, c.y + dy);
    let tl = egui::pos2(c.x - dx, c.y - dy);

    let s = Stroke::new(1.3_f32, color);
    // Outer hexagon
    painter.line_segment([top, tr], s);
    painter.line_segment([tr, br], s);
    painter.line_segment([br, bot], s);
    painter.line_segment([bot, bl], s);
    painter.line_segment([bl, tl], s);
    painter.line_segment([tl, top], s);
    // Inner Y spokes
    painter.line_segment([c, tl], s);
    painter.line_segment([c, tr], s);
    painter.line_segment([c, bot], s);
}
