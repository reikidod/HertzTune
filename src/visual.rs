use eframe::egui;

/// Lightweight custom UI renderer for HertzTune.
/// egui/Glow handles the native window and GPU backend; this layer owns
/// drawing primitives, motion, spacing, and the complete visual language.
pub struct HertzRender;

pub struct Palette;

impl Palette {
    pub const CANVAS: egui::Color32 = egui::Color32::from_rgb(14, 16, 20);
    pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(25, 29, 37);
    pub const SURFACE_RAISED: egui::Color32 = egui::Color32::from_rgb(31, 37, 47);
    pub const BORDER: egui::Color32 = egui::Color32::from_rgb(47, 57, 72);
    pub const BORDER_ACCENT: egui::Color32 = egui::Color32::from_rgb(42, 104, 174);
    pub const BLUE: egui::Color32 = egui::Color32::from_rgb(62, 145, 255);
    pub const BLUE_SOFT: egui::Color32 = egui::Color32::from_rgb(25, 49, 79);
    pub const TEXT: egui::Color32 = egui::Color32::from_rgb(239, 243, 249);
    pub const MUTED: egui::Color32 = egui::Color32::from_rgb(151, 162, 179);
}

impl HertzRender {
    /// Draws a compact, animated navigation control using egui's painter.
    /// No widget tree or texture allocation is created for the control.
    pub fn nav_item(ui: &mut egui::Ui, icon: &str, title: &str, selected: bool) -> bool {
        let size = egui::vec2(ui.available_width(), 40.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.13);
        let active = if selected { 1.0 } else { hover * 0.72 };
        let fill = mix_color(
            egui::Color32::TRANSPARENT,
            Palette::BLUE_SOFT,
            active,
        );
        let foreground = mix_color(Palette::MUTED, Palette::BLUE, active);
        let painter = ui.painter();

        painter.rect_filled(rect, 7.0, fill);
        if selected {
            let marker = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(0.0, 8.0),
                egui::vec2(2.0, rect.height() - 16.0),
            );
            painter.rect_filled(marker, 1.0, Palette::BLUE);
        }
        draw_nav_icon(painter, rect.left_center() + egui::vec2(19.0, 0.0), icon, foreground);
        painter.text(
            rect.left_center() + egui::vec2(42.0, 0.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(11.0),
            if selected { Palette::TEXT } else { foreground },
        );
        response.clicked()
    }

    /// Draws a subtle background and border without allocating an image or texture.
    pub fn paint_canvas(ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(screen, 0.0, Palette::CANVAS);
        painter.rect_filled(
            egui::Rect::from_min_size(screen.left_top(), egui::vec2(3.0, screen.height())),
            0.0,
            Palette::BLUE,
        );
    }
}

fn mix_color(from: egui::Color32, to: egui::Color32, amount: f32) -> egui::Color32 {
    let t = amount.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    egui::Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

pub fn theme() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Palette::CANVAS;
    visuals.window_fill = Palette::SURFACE;
    visuals.extreme_bg_color = Palette::CANVAS;
    visuals.faint_bg_color = Palette::SURFACE;
    visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    visuals.widgets.noninteractive.fg_stroke.color = Palette::TEXT;
    visuals.widgets.inactive.bg_fill = Palette::SURFACE;
    visuals.widgets.inactive.fg_stroke.color = Palette::TEXT;
    visuals.widgets.hovered.bg_fill = Palette::SURFACE_RAISED;
    visuals.widgets.hovered.fg_stroke.color = Palette::TEXT;
    visuals.widgets.active.bg_fill = Palette::BLUE_SOFT;
    visuals.widgets.active.fg_stroke.color = Palette::TEXT;
    visuals.selection.bg_fill = Palette::BLUE;
    visuals.selection.stroke.color = Palette::TEXT;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, Palette::BORDER);
    visuals
}

pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
        .inner_margin(egui::Margin::same(15))
}

pub fn card_accent() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_ACCENT))
        .inner_margin(egui::Margin::same(17))
}

pub fn card_compact() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
        .inner_margin(egui::Margin::same(11))
}

pub fn eyebrow(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(8.5)
            .strong()
            .color(Palette::BLUE),
    );
}

pub fn nav_item(ui: &mut egui::Ui, icon: &str, title: &str, selected: bool) -> bool {
    HertzRender::nav_item(ui, icon, title, selected)
}

pub fn metric_card(ui: &mut egui::Ui, value: &str, title: &str, detail: &str) {
    card().show(ui, |ui| {
        ui.label(egui::RichText::new(value).size(27.0).strong().color(Palette::BLUE));
        ui.label(egui::RichText::new(title).size(8.0).strong().color(Palette::TEXT));
        ui.label(egui::RichText::new(detail).size(9.0).color(Palette::MUTED));
    });
}


fn draw_nav_icon(painter: &egui::Painter, center: egui::Pos2, icon: &str, color: egui::Color32) {
    use egui::{pos2, vec2, Stroke};
    let stroke = Stroke::new(1.5, color);
    let line = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], stroke);
    match icon {
        "grid" => {
            for x in [-5.0, 2.0] { for y in [-5.0, 2.0] {
                painter.rect_stroke(egui::Rect::from_min_size(center + vec2(x, y), vec2(4.0, 4.0)), 1.0, stroke, egui::StrokeKind::Inside);
            }}
        }
        "sliders" => {
            for (y, x) in [(-5.0, -2.0), (0.0, 3.0), (5.0, -4.0)] {
                line(center + vec2(-7.0, y), center + vec2(7.0, y));
                painter.circle_filled(center + vec2(x, y), 2.2, crate::visual::Palette::SURFACE);
                painter.circle_stroke(center + vec2(x, y), 2.2, stroke);
            }
        }
        "history" => {
            painter.circle_stroke(center, 6.5, stroke);
            line(center, center + vec2(0.0, -4.0));
            line(center, center + vec2(4.0, 2.0));
            line(center + vec2(-8.0, -5.0), center + vec2(-8.0, -1.0));
        }
        "settings" => {
            painter.circle_stroke(center, 6.0, stroke);
            painter.circle_stroke(center, 2.3, stroke);
            for angle in [0.0_f32, 1.57, 3.14, 4.71] {
                let direction = vec2(angle.cos(), angle.sin());
                line(center + direction * 7.0, center + direction * 9.0);
            }
        }
        _ => { painter.circle_stroke(center, 6.0, stroke); }
    }
}
