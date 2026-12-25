use eframe::egui;

pub struct HertzRender;
pub struct Palette;

pub fn accent_color(index: u8) -> egui::Color32 {
    match index {
        1 => egui::Color32::from_rgb(83, 207, 165),
        2 => egui::Color32::from_rgb(174, 133, 255),
        3 => egui::Color32::from_rgb(255, 166, 92),
        _ => egui::Color32::from_rgb(131, 226, 194),
    }
}

pub fn apply_accent(ctx: &egui::Context, index: u8) {
    let accent = accent_color(index);
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("hertztune-accent-color"), accent));
    ctx.set_visuals(theme(accent));
}

fn accent(ui: &egui::Ui) -> egui::Color32 {
    ui.ctx().data(|data| {
        data.get_temp::<egui::Color32>(egui::Id::new("hertztune-accent-color"))
            .unwrap_or(Palette::BLUE)
    })
}

impl Palette {
    pub const CANVAS: egui::Color32 = egui::Color32::from_rgb(11, 17, 24);
    pub const SIDEBAR: egui::Color32 = egui::Color32::from_rgb(13, 23, 33);
    pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(17, 27, 36);
    pub const SURFACE_RAISED: egui::Color32 = egui::Color32::from_rgb(21, 34, 43);
    pub const SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(27, 45, 54);
    pub const BORDER: egui::Color32 = egui::Color32::from_rgb(38, 59, 70);
    pub const BORDER_STRONG: egui::Color32 = egui::Color32::from_rgb(61, 91, 98);
    pub const BORDER_ACCENT: egui::Color32 = egui::Color32::from_rgb(53, 185, 139);
    pub const BLUE: egui::Color32 = egui::Color32::from_rgb(131, 226, 194);
    pub const BLUE_HOVER: egui::Color32 = egui::Color32::from_rgb(157, 239, 211);
    pub const BLUE_SOFT: egui::Color32 = egui::Color32::from_rgb(22, 55, 48);
    pub const CYAN: egui::Color32 = egui::Color32::from_rgb(83, 207, 165);
    pub const SUCCESS: egui::Color32 = egui::Color32::from_rgb(83, 210, 148);
    pub const WARNING: egui::Color32 = egui::Color32::from_rgb(245, 194, 100);
    pub const DANGER: egui::Color32 = egui::Color32::from_rgb(248, 112, 119);
    pub const TEXT: egui::Color32 = egui::Color32::from_rgb(244, 247, 252);
    pub const MUTED: egui::Color32 = egui::Color32::from_rgb(174, 185, 201);
    pub const SUBTLE: egui::Color32 = egui::Color32::from_rgb(133, 148, 169);
}

pub mod t {
    pub const KICKER: f32 = 11.0;
    pub const CAPTION: f32 = 12.0;
    pub const BODY: f32 = 14.0;
    pub const LABEL: f32 = 13.0;
    pub const TITLE: f32 = 23.0;
    pub const H1: f32 = 32.0;
}

impl HertzRender {
    pub fn paint_canvas(ctx: &egui::Context) {
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(ctx.screen_rect(), 0.0, Palette::CANVAS);
    }

    pub fn top_tab_item(ui: &mut egui::Ui, icon: &str, title: &str, selected: bool) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width().min(204.0).max(142.0), 42.0), egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.14);
        let fill = if selected {
            accent(ui).linear_multiply(0.22)
        } else if response.hovered() {
            mix_color(Palette::SURFACE, Palette::SURFACE_HOVER, hover)
        } else {
            egui::Color32::TRANSPARENT
        };

        ui.painter()
            .rect_filled(rect.shrink(1.0), egui::CornerRadius::same(8), fill);
        if selected {
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                egui::CornerRadius::same(8),
                egui::Stroke::new(1.0_f32, Palette::BORDER_ACCENT),
                egui::StrokeKind::Inside,
            );
        }

        let icon_color = if selected { accent(ui) } else { Palette::MUTED };
        draw_nav_icon(
            ui.painter(),
            rect.left_center() + egui::vec2(17.0, 0.0),
            icon,
            icon_color,
        );
        ui.painter().text(
            rect.left_center() + egui::vec2(36.0, 0.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(t::BODY),
            if selected { Palette::TEXT } else { Palette::MUTED },
        );

        if selected {
            let indicator = egui::Rect::from_min_size(
                egui::pos2(rect.center().x - 18.0, rect.bottom() - 3.0),
                egui::vec2(36.0, 2.0),
            );
            ui.painter().rect_filled(indicator, 1.0, accent(ui));
        }

        let tooltip = match title {
            "Обзор" => "Сводка системы, загрузка CPU/RAM и быстрый доступ к разделам.",
            "Оптимизация" => "Каталог параметров Windows. Изучайте назначение твиков, применяйте их и выполняйте откат.",
            "ОЗУ" => "Мониторинг памяти, мягкое закрытие и ручное завершение выбранных приложений.",
            "Оборудование" => "Аппаратная диагностика CPU, памяти, NVIDIA GPU и доступных температурных датчиков.",
            "Обслуживание" => "Очистка временных файлов, управление автозагрузкой и точка восстановления Windows.",
            "Журнал" => "История операций HertzTune и сведения о выполненных изменениях.",
            "Настройки" => "Параметры приложения и обновления HertzTune.",
            _ => "Открыть раздел HertzTune.",
        };
        response.on_hover_text(tooltip).clicked()
    }

    pub fn filter_chip(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
        let font = egui::FontId::proportional(t::LABEL);
        let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Palette::TEXT);
        let size = egui::vec2(galley.size().x + 32.0, 40.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
        let fill = if selected {
            Palette::BLUE_SOFT
        } else {
            mix_color(Palette::SURFACE, Palette::SURFACE_HOVER, hover)
        };
        let stroke = if selected { accent(ui) } else { Palette::BORDER };
        ui.painter().rect(
            rect,
            9.0,
            fill,
            egui::Stroke::new(1.0_f32, stroke),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font,
            if selected { accent(ui) } else { Palette::TEXT },
        );
        response.clicked()
    }

    pub fn meter(ui: &mut egui::Ui, value: f32, color: egui::Color32, height: f32) {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height.max(8.0)),
            egui::Sense::hover(),
        );
        ui.painter().rect_filled(rect, 5.0, Palette::SURFACE_RAISED);
        let value = value.clamp(0.0, 1.0);
        if value <= 0.0 {
            return;
        }
        let fill = egui::Rect::from_min_size(
            rect.min,
            egui::vec2(rect.width() * value, rect.height()),
        );
        ui.painter().rect_filled(fill, 5.0, color);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(fill.min, egui::vec2(fill.width(), 2.0)),
            2.0,
            egui::Color32::from_white_alpha(42),
        );
    }

    pub fn sparkline(ui: &mut egui::Ui, samples: &[(f32, f32)], height: f32) {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height.max(64.0)),
            egui::Sense::hover(),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, 10.0, Palette::SURFACE);
        let plot = rect.shrink2(egui::vec2(10.0, 9.0));
        for fraction in [0.25_f32, 0.5, 0.75] {
            let y = egui::lerp(plot.bottom()..=plot.top(), fraction);
            painter.line_segment(
                [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                egui::Stroke::new(1.0_f32, Palette::BORDER.linear_multiply(0.55)),
            );
        }
        if samples.len() < 2 {
            return;
        }
        let draw_series = |index: usize, color: egui::Color32| {
            let points: Vec<egui::Pos2> = samples
                .iter()
                .enumerate()
                .map(|(i, sample)| {
                    let x = plot.left()
                        + plot.width() * i as f32 / (samples.len() - 1) as f32;
                    let value = if index == 0 { sample.0 } else { sample.1 }.clamp(0.0, 1.0);
                    egui::pos2(x, plot.bottom() - plot.height() * value)
                })
                .collect();
            for pair in points.windows(2) {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        pair[0],
                        pair[1],
                        egui::pos2(pair[1].x, plot.bottom()),
                        egui::pos2(pair[0].x, plot.bottom()),
                    ],
                    color.linear_multiply(0.13),
                    egui::Stroke::NONE,
                ));
            }
            painter.add(egui::Shape::line(points, egui::Stroke::new(2.2_f32, color)));
        };
        draw_series(0, Palette::CYAN);
        draw_series(1, Palette::BLUE);
    }
}

pub fn button_primary(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [ui.available_width(), 42.0],
        egui::Button::new(
            egui::RichText::new(label)
                .size(t::BODY)
                .strong()
                .color(Palette::TEXT),
        )
        .fill(accent(ui))
        .stroke(egui::Stroke::new(1.0_f32, accent(ui).linear_multiply(0.8)))
        .corner_radius(egui::CornerRadius::same(9)),
    )
}

pub fn button_ghost(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(t::LABEL).color(Palette::MUTED))
            .fill(Palette::SURFACE_RAISED)
            .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(egui::CornerRadius::same(9)),
    )
}

pub fn status_pill(ui: &mut egui::Ui, label: &str, color: egui::Color32) {
    egui::Frame::new()
        .fill(color.linear_multiply(0.16))
        .stroke(egui::Stroke::new(1.0_f32, color.linear_multiply(0.65)))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(label).size(t::KICKER).strong().color(color));
        });
}

pub fn metric(ui: &mut egui::Ui, label: &str, value: &str, detail: Option<&str>) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(label).size(t::KICKER).strong().color(Palette::MUTED));
        ui.label(egui::RichText::new(value).size(t::TITLE).strong().color(Palette::TEXT));
        if let Some(detail) = detail {
            ui.label(egui::RichText::new(detail).size(t::CAPTION).color(Palette::SUBTLE));
        }
    });
}

pub fn page_header(ui: &mut egui::Ui, kicker: &str, title: &str, description: &str) {
    eyebrow(ui, kicker);
    ui.add_space(5.0);
    ui.heading(egui::RichText::new(title).size(t::H1).strong().color(Palette::TEXT));
    ui.label(egui::RichText::new(description).size(t::BODY).color(Palette::MUTED));
}

pub fn section<R>(
    ui: &mut egui::Ui,
    title: &str,
    description: Option<&str>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    card().show(ui, |ui| {
        ui.label(egui::RichText::new(title).size(t::TITLE).strong().color(Palette::TEXT));
        if let Some(description) = description {
            ui.label(egui::RichText::new(description).size(t::CAPTION).color(Palette::MUTED));
        }
        ui.add_space(12.0);
        add_contents(ui)
    })
}

pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(egui::CornerRadius::same(15))
        .inner_margin(egui::Margin::same(16))
}

pub fn card_accent() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_ACCENT))
        .corner_radius(egui::CornerRadius::same(15))
        .inner_margin(egui::Margin::same(18))
}

pub fn eyebrow(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(t::KICKER).strong().color(accent(ui)));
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

fn draw_nav_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    icon: &str,
    color: egui::Color32,
) {
    use egui::{vec2, Stroke};
    let stroke = Stroke::new(1.7_f32, color);
    let line = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], stroke);
    match icon {
        "grid" => {
            for x in [-5.0, 2.0] {
                for y in [-5.0, 2.0] {
                    painter.rect_stroke(
                        egui::Rect::from_min_size(center + vec2(x, y), vec2(5.0, 5.0)),
                        1.5,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        "sliders" => {
            for (y, x) in [(-6.0, -2.0), (0.0, 3.0), (6.0, -4.0)] {
                line(center + vec2(-8.0, y), center + vec2(8.0, y));
                painter.circle_filled(center + vec2(x, y), 2.7, Palette::SURFACE);
                painter.circle_stroke(center + vec2(x, y), 2.7, stroke);
            }
        }
        "ram" => {
            painter.rect_stroke(
                egui::Rect::from_center_size(center, vec2(12.0, 10.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            for x in [-5.0, 0.0, 5.0] {
                line(center + vec2(x, -8.0), center + vec2(x, -5.0));
                line(center + vec2(x, 5.0), center + vec2(x, 8.0));
            }
            line(center + vec2(-9.0, -3.0), center + vec2(-6.0, -3.0));
            line(center + vec2(6.0, 3.0), center + vec2(9.0, 3.0));
        }
        "cpu" => {
            painter.rect_stroke(
                egui::Rect::from_center_size(center, vec2(12.0, 12.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            for offset in [-4.0, 0.0, 4.0] {
                line(center + vec2(offset, -9.0), center + vec2(offset, -6.0));
                line(center + vec2(offset, 6.0), center + vec2(offset, 9.0));
                line(center + vec2(-9.0, offset), center + vec2(-6.0, offset));
                line(center + vec2(6.0, offset), center + vec2(9.0, offset));
            }
        }
        "history" => {
            painter.circle_stroke(center, 7.0, stroke);
            line(center, center + vec2(0.0, -4.0));
            line(center, center + vec2(4.0, 2.0));
            line(center + vec2(-9.0, -5.0), center + vec2(-9.0, -1.0));
        }
        "wrench" => {
            line(center + vec2(-6.0, 6.0), center + vec2(4.0, -4.0));
            painter.circle_stroke(center + vec2(5.5, -5.5), 4.0, stroke);
            painter.circle_filled(center + vec2(-6.0, 6.0), 2.0, color);
        }
        "settings" => {
            painter.circle_stroke(center, 6.5, stroke);
            painter.circle_stroke(center, 2.5, stroke);
            for angle in [
                0.0_f32,
                std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
                3.0 * std::f32::consts::FRAC_PI_2,
            ] {
                let direction = vec2(angle.cos(), angle.sin());
                line(center + direction * 7.5, center + direction * 10.0);
            }
        }
        _ => {
            painter.circle_stroke(center, 6.5, stroke);
        }
    }
}

pub fn theme(accent: egui::Color32) -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Palette::CANVAS;
    visuals.window_fill = Palette::SURFACE;
    visuals.extreme_bg_color = Palette::CANVAS;
    visuals.faint_bg_color = Palette::SURFACE;
    visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(9);
    visuals.widgets.noninteractive.fg_stroke.color = Palette::TEXT;
    visuals.widgets.inactive.bg_fill = Palette::SURFACE;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(9);
    visuals.widgets.inactive.fg_stroke.color = Palette::TEXT;
    visuals.widgets.inactive.bg_stroke.color = Palette::BORDER;
    visuals.widgets.hovered.bg_fill = Palette::SURFACE_HOVER;
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(9);
    visuals.widgets.hovered.fg_stroke.color = Palette::TEXT;
    visuals.widgets.hovered.bg_stroke.color = accent.linear_multiply(0.75);
    visuals.widgets.active.bg_fill = accent.linear_multiply(0.28);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(9);
    visuals.widgets.active.bg_stroke.color = accent;
    visuals.widgets.active.fg_stroke.color = Palette::TEXT;
    visuals.hyperlink_color = accent;
    visuals.selection.bg_fill = accent;
    visuals.selection.stroke.color = Palette::TEXT;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, Palette::BORDER);
    visuals
}

pub fn configure_text_styles(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(t::CAPTION));
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(t::BODY));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(t::BODY));
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(t::TITLE));
    style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(t::BODY));
    style.spacing.button_padding = egui::vec2(13.0, 9.0);
    style.spacing.item_spacing = egui::vec2(10.0, 9.0);
    ctx.set_style(style);
}
