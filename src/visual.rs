use eframe::egui;

/// HertzRender: HertzTune's reusable immediate-mode visual layer.
/// egui remains the low-level renderer; all application styling and
/// component composition is centralized here.
pub struct Palette;

impl Palette {
    pub const CANVAS: egui::Color32 = egui::Color32::from_rgb(14, 16, 20);
    pub const SIDEBAR: egui::Color32 = egui::Color32::from_rgb(17, 20, 26);
    pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(25, 29, 37);
    pub const SURFACE_RAISED: egui::Color32 = egui::Color32::from_rgb(31, 37, 47);
    pub const BORDER: egui::Color32 = egui::Color32::from_rgb(47, 57, 72);
    pub const BORDER_ACCENT: egui::Color32 = egui::Color32::from_rgb(42, 104, 174);
    pub const BLUE: egui::Color32 = egui::Color32::from_rgb(62, 145, 255);
    pub const BLUE_SOFT: egui::Color32 = egui::Color32::from_rgb(25, 49, 79);
    pub const TEXT: egui::Color32 = egui::Color32::from_rgb(239, 243, 249);
    pub const MUTED: egui::Color32 = egui::Color32::from_rgb(151, 162, 179);
    pub const SUBTLE: egui::Color32 = egui::Color32::from_rgb(91, 105, 125);
    pub const SUCCESS: egui::Color32 = egui::Color32::from_rgb(75, 190, 139);
    pub const WARNING: egui::Color32 = egui::Color32::from_rgb(231, 183, 91);
    pub const DANGER: egui::Color32 = egui::Color32::from_rgb(235, 94, 103);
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
    visuals.window_stroke = egui::Stroke::new(1.0, Palette::BORDER);
    visuals
}

pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0, Palette::BORDER))
        .inner_margin(egui::Margin::same(15))
}

pub fn card_accent() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0, Palette::BORDER_ACCENT))
        .inner_margin(egui::Margin::same(17))
}

pub fn card_compact() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(egui::Stroke::new(1.0, Palette::BORDER))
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
    let foreground = if selected { Palette::BLUE } else { Palette::MUTED };
    let fill = if selected { Palette::BLUE_SOFT } else { egui::Color32::TRANSPARENT };
    let stroke = if selected {
        egui::Stroke::new(1.0, Palette::BORDER_ACCENT)
    } else {
        egui::Stroke::NONE
    };

    let response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .inner_margin(egui::Margin::symmetric(11, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(icon).size(15.0).strong().color(foreground));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(title).size(11.0).strong().color(foreground));
            });
        })
        .response
        .interact(egui::Sense::click());

    response.clicked()
}

pub fn metric_card(ui: &mut egui::Ui, value: &str, title: &str, detail: &str) {
    card().show(ui, |ui| {
        ui.label(egui::RichText::new(value).size(27.0).strong().color(Palette::BLUE));
        ui.label(egui::RichText::new(title).size(8.0).strong().color(Palette::TEXT));
        ui.label(egui::RichText::new(detail).size(9.0).color(Palette::MUTED));
    });
}
