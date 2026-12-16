use eframe::egui;

/// Lightweight custom UI renderer for HertzTune.
/// egui/Glow handles the native window and GPU backend; this layer owns
/// drawing primitives, motion, spacing, and the complete visual language.
pub struct HertzRender;

pub struct Palette;

impl Palette {
    pub const CANVAS: egui::Color32 = egui::Color32::from_rgb(11, 17, 27);
    pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(17, 26, 40);
    pub const SURFACE_RAISED: egui::Color32 = egui::Color32::from_rgb(24, 36, 54);
    pub const BORDER: egui::Color32 = egui::Color32::from_rgb(39, 55, 77);
    pub const BORDER_ACCENT: egui::Color32 = egui::Color32::from_rgb(42, 104, 174);
    pub const BLUE: egui::Color32 = egui::Color32::from_rgb(62, 145, 255);
    pub const CYAN: egui::Color32 = egui::Color32::from_rgb(64, 190, 220);
    pub const BLUE_SOFT: egui::Color32 = egui::Color32::from_rgb(25, 49, 79);
    pub const TEXT: egui::Color32 = egui::Color32::from_rgb(239, 243, 249);
    pub const MUTED: egui::Color32 = egui::Color32::from_rgb(151, 162, 179);
}

impl HertzRender {
    /// Draws a compact top navigation tab inspired by native desktop task managers.
    pub fn top_nav_item(ui: &mut egui::Ui, icon: &str, title: &str, selected: bool) -> bool {
        let size = egui::vec2(122.0, 42.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
        let fill = mix_color(Palette::SURFACE, Palette::SURFACE_RAISED, hover * 0.8);
        let painter = ui.painter();
        if response.hovered() || selected {
            painter.rect_filled(rect, 9.0, if selected { Palette::BLUE_SOFT } else { fill });
        }
        let color = if selected { Palette::BLUE } else { Palette::MUTED };
        draw_nav_icon(painter, rect.left_center() + egui::vec2(15.0, 0.0), icon, color);
        painter.text(rect.left_center() + egui::vec2(29.0, 0.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(10.0), if selected { Palette::TEXT } else { Palette::MUTED });
        if selected {
            let underline = egui::Rect::from_min_size(egui::pos2(rect.left() + 8.0, rect.bottom() - 2.0), egui::vec2(rect.width() - 16.0, 2.0));
            painter.rect_filled(underline, 1.0, Palette::BLUE);
        }
        response.clicked()
    }

    /// Full-width navigation item for the persistent application sidebar.
    pub fn sidebar_item(ui: &mut egui::Ui, icon: &str, title: &str, selected: bool) -> bool {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 42.0), egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
        let fill = if selected { Palette::BLUE_SOFT } else { mix_color(Palette::SURFACE, Palette::SURFACE_RAISED, hover * 0.8) };
        if selected || response.hovered() {
            ui.painter().rect_filled(rect, 8.0, fill);
        }
        let color = if selected { Palette::BLUE } else { Palette::MUTED };
        draw_nav_icon(ui.painter(), rect.left_center() + egui::vec2(18.0, 0.0), icon, color);
        ui.painter().text(
            rect.left_center() + egui::vec2(38.0, 0.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(11.0),
            if selected { Palette::TEXT } else { Palette::MUTED },
        );
        if selected {
            let indicator = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 9.0),
                egui::vec2(3.0, rect.height() - 18.0),
            );
            ui.painter().rect_filled(indicator, 2.0, Palette::BLUE);
        }
        response.clicked()
    }

    /// Draws a subtle background and border without allocating an image or texture.
    pub fn paint_canvas(ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(screen, 0.0, Palette::CANVAS);

        // Low-cost ambient lighting: painter primitives only, no textures or allocations.
        let time = ctx.input(|input| input.time) as f32;
        let pulse = 0.5 + 0.5 * (time * 0.42).sin();
        let glow_alpha = (7.0 + pulse * 5.0) as u8;
        painter.circle_filled(
            screen.left_top() + egui::vec2(screen.width() * 0.78, screen.height() * 0.08),
            screen.width() * 0.34,
            egui::Color32::from_rgba_unmultiplied(35, 105, 190, glow_alpha),
        );
        painter.circle_filled(
            screen.left_bottom() + egui::vec2(screen.width() * 0.16, -screen.height() * 0.04),
            screen.width() * 0.25,
            egui::Color32::from_rgba_unmultiplied(20, 75, 135, 5),
        );

        // Fine technical grid fades into the canvas.
        let grid = egui::Color32::from_rgba_unmultiplied(105, 145, 195, 8);
        let step = 32.0;
        let mut x = screen.left() + 1.0;
        while x < screen.right() {
            painter.line_segment([egui::pos2(x, screen.top()), egui::pos2(x, screen.bottom())], egui::Stroke::new(0.5_f32, grid));
            x += step;
        }
        let mut y = screen.top() + 1.0;
        while y < screen.bottom() {
            painter.line_segment([egui::pos2(screen.left(), y), egui::pos2(screen.right(), y)], egui::Stroke::new(0.5_f32, grid));
            y += step;
        }

        painter.rect_filled(
            egui::Rect::from_min_size(screen.left_top(), egui::vec2(2.0, screen.height())),
            0.0,
            Palette::BLUE,
        );
    }

    /// Draws CPU and memory history as two lightweight painter-based curves.
    pub fn sparkline(ui: &mut egui::Ui, samples: &[(f32, f32)], height: f32) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height.max(28.0)), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 8.0, egui::Color32::from_rgb(19, 24, 32));
        let inset = egui::vec2(5.0, 5.0);
        let plot = rect.shrink2(inset);
        for fraction in [0.25_f32, 0.5, 0.75] {
            let y = egui::lerp(plot.bottom()..=plot.top(), fraction);
            painter.line_segment(
                [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                egui::Stroke::new(0.5_f32, egui::Color32::from_rgb(42, 51, 65)),
            );
        }
        if samples.len() < 2 { return; }
        let draw_series = |index: usize, color: egui::Color32| {
            for (i, pair) in samples.windows(2).enumerate() {
                let x0 = plot.left() + plot.width() * i as f32 / (samples.len() - 1) as f32;
                let x1 = plot.left() + plot.width() * (i + 1) as f32 / (samples.len() - 1) as f32;
                let value0 = if index == 0 { pair[0].0 } else { pair[0].1 }.clamp(0.0, 1.0);
                let value1 = if index == 0 { pair[1].0 } else { pair[1].1 }.clamp(0.0, 1.0);
                let point0 = egui::pos2(x0, plot.bottom() - plot.height() * value0);
                let point1 = egui::pos2(x1, plot.bottom() - plot.height() * value1);
                painter.line_segment([point0, point1], egui::Stroke::new(1.8_f32, color));
            }
        };
        draw_series(0, Palette::CYAN);
        draw_series(1, Palette::BLUE);
    }

    /// Compact animated filter chip for category selection.
    pub fn filter_chip(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
        let galley = ui.painter().layout_no_wrap(label.to_owned(), egui::FontId::proportional(8.5), Palette::TEXT);
        let size = egui::vec2(galley.size().x + 22.0, 27.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
        let fill = if selected { Palette::BLUE_SOFT } else { mix_color(Palette::SURFACE, Palette::SURFACE_RAISED, hover) };
        let stroke = if selected { Palette::BORDER_ACCENT } else { Palette::BORDER };
        ui.painter().rect(rect, 5.0, fill, egui::Stroke::new(1.0_f32, stroke), egui::StrokeKind::Inside);
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(8.5), if selected { Palette::BLUE } else { Palette::MUTED });
        response.clicked()
    }

    /// Draws a compact, animated telemetry meter with a custom painter.
    pub fn meter(ui: &mut egui::Ui, value: f32, color: egui::Color32, height: f32) {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height.max(4.0)),
            egui::Sense::hover(),
        );
        let value = value.clamp(0.0, 1.0);
        let track = egui::Color32::from_rgb(35, 43, 56);
        ui.painter().rect_filled(rect, 3.0, track);
        if value > 0.0 {
            let fill = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * value, rect.height()));
            ui.painter().rect_filled(fill, 3.0, color);
            let sheen = egui::Rect::from_min_size(fill.min, egui::vec2(fill.width(), 1.0));
            ui.painter().rect_filled(sheen, 1.0, egui::Color32::from_white_alpha(34));
        }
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
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.noninteractive.fg_stroke.color = Palette::TEXT;
    visuals.widgets.inactive.bg_fill = Palette::SURFACE;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.inactive.fg_stroke.color = Palette::TEXT;
    visuals.widgets.hovered.bg_fill = Palette::SURFACE_RAISED;
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.hovered.fg_stroke.color = Palette::TEXT;
    visuals.widgets.active.bg_fill = Palette::BLUE_SOFT;
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(8);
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
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(17))
}

pub fn card_accent() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_ACCENT))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(19))
}

pub fn eyebrow(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(8.5)
            .strong()
            .color(Palette::BLUE),
    );
}

fn draw_nav_icon(painter: &egui::Painter, center: egui::Pos2, icon: &str, color: egui::Color32) {
    use egui::{vec2, Stroke};
    let stroke = Stroke::new(1.5_f32, color);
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
        "gpu" => {
            painter.rect_stroke(egui::Rect::from_center_size(center, vec2(12.0, 10.0)), 2.0, stroke, egui::StrokeKind::Inside);
            painter.circle_stroke(center, 3.2, stroke);
            for (a, b) in [
                (vec2(-8.0, -3.0), vec2(-6.0, -3.0)),
                (vec2(-8.0, 3.0), vec2(-6.0, 3.0)),
                (vec2(6.0, -3.0), vec2(8.0, -3.0)),
                (vec2(6.0, 3.0), vec2(8.0, 3.0)),
            ] { line(center + a, center + b); }
        }
        "chart" => {
            line(center + vec2(-7.0, 6.0), center + vec2(-7.0, -6.0));
            line(center + vec2(-7.0, 6.0), center + vec2(8.0, 6.0));
            line(center + vec2(-4.0, 3.0), center + vec2(0.0, -1.0));
            line(center + vec2(0.0, -1.0), center + vec2(3.0, 1.0));
            line(center + vec2(3.0, 1.0), center + vec2(7.0, -5.0));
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
            for angle in [0.0_f32, std::f32::consts::FRAC_PI_2, std::f32::consts::PI, 3.0 * std::f32::consts::FRAC_PI_2] {
                let direction = vec2(angle.cos(), angle.sin());
                line(center + direction * 7.0, center + direction * 9.0);
            }
        }
        _ => { painter.circle_stroke(center, 6.0, stroke); }
    }
}
