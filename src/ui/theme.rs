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
