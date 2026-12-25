use crate::monitor::SystemMonitor;
use crate::engine::TweakState;
use crate::journal::HistoryEntry;
use std::sync::Arc;
use crate::ram::RamManager;
use crate::{
    engine,
    model::{self, Category, Tweak},
    persistence,
};
use eframe::egui;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    Home,
    Tweaks,
    History,
    Maintenance,
    Settings,
    Ram,
    Hardware,
}

struct TweakOperationCompletion {
    id: String,
    action: String,
    result: Result<(), engine::TweakError>,
    history: Result<Vec<HistoryEntry>, String>,
}

struct StartupCompletion {
    entries: Result<Vec<crate::maintenance::StartupEntry>, String>,
    history_detail: Option<String>,
}

pub struct HertzTuneApp {
    page: Page,
    page_transition_id: u64,
    app_config: persistence::AppConfig,
    catalog: Vec<Tweak>,
    tweak_status: std::collections::HashMap<&'static str, (bool, bool)>,
    status_refreshed_at: std::time::Instant,
    status_pending: bool,
    status_sender: std::sync::mpsc::Sender<std::collections::HashMap<&'static str, (bool, bool)>>,
    status_receiver: std::sync::mpsc::Receiver<std::collections::HashMap<&'static str, (bool, bool)>>,
    operation_pending: bool,
    operation_sender: std::sync::mpsc::Sender<TweakOperationCompletion>,
    operation_receiver: std::sync::mpsc::Receiver<TweakOperationCompletion>,
    restore_pending: bool,
    restore_sender: std::sync::mpsc::Sender<Result<String, String>>,
    restore_receiver: std::sync::mpsc::Receiver<Result<String, String>>,
    selected_category: Option<Category>,
    tweak_search: String,
    notice: String,
    confirm_id: Option<String>,
    risk_acknowledged: bool,
    risk_checked: bool,
    monitor: SystemMonitor,
    ram: RamManager,
    temp_cleaner: crate::maintenance::TempCleaner,
    cleanup_preview: Option<crate::maintenance::CleanupReport>,
    cleanup_task: Option<crate::maintenance::CleanupTask>,
    cleanup_task_is_delete: bool,
    startup_entries: Vec<crate::maintenance::StartupEntry>,
    startup_notice: String,
    startup_pending: bool,
    startup_sender: std::sync::mpsc::Sender<StartupCompletion>,
    startup_receiver: std::sync::mpsc::Receiver<StartupCompletion>,
    history_entries: Arc<Vec<HistoryEntry>>,
    history_error: Option<String>,
    maintenance_notice: String,
    update_status: String,
    update_running: bool,
    update_receiver: std::sync::mpsc::Receiver<crate::updater::UpdateResult>,
    update_sender: std::sync::mpsc::Sender<crate::updater::UpdateResult>,
    hardware_snapshot: Option<crate::hardware::HardwareSnapshot>,
    hardware_pending: bool,
    hardware_sender: std::sync::mpsc::Sender<crate::hardware::HardwareSnapshot>,
    hardware_receiver: std::sync::mpsc::Receiver<crate::hardware::HardwareSnapshot>,
    measurement_profile_index: usize,
    measurement_label: String,
    measurement_pending: bool,
    measurement_sender: std::sync::mpsc::Sender<Result<crate::measurements::MeasurementSession, String>>,
    measurement_receiver: std::sync::mpsc::Receiver<Result<crate::measurements::MeasurementSession, String>>,
    measurement_sessions: Vec<crate::measurements::MeasurementSession>,
    measurement_notice: String,
    logo: Option<egui::TextureHandle>,
}

fn pending_confirmation_from_args() -> Option<String> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    arguments.windows(3).find_map(|window| {
        if window[0] == "--hertztune-confirm"
            && matches!(window[1].as_str(), "apply" | "revert" | "restore-point")
        {
            Some(format!("{}:{}", window[1], window[2]))
        } else {
            None
        }
    })
}

impl HertzTuneApp {
    #[allow(dead_code)] // UI integration hook; layout controls are maintained separately.
    pub fn cancel_temp_cleanup(&self) {
        if let Some(task) = &self.cleanup_task {
            task.cancel();
        }
    }

    #[allow(dead_code)] // UI integration hook; layout controls are maintained separately.
    pub fn temp_cleanup_progress(&self) -> Option<crate::maintenance::CleanupProgress> {
        self.cleanup_task.as_ref().map(|task| task.progress())
    }

    fn navigate(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_transition_id = self.page_transition_id.wrapping_add(1);
        }
    }

    fn refresh_tweak_status(&mut self) {
        if self.status_pending {
            return;
        }

        let catalog = self.catalog.clone();
        let sender = self.status_sender.clone();
        match std::thread::Builder::new()
            .name("hertztune-tweak-status".into())
            .spawn(move || {
                let mut statuses = std::collections::HashMap::with_capacity(catalog.len());
                for tweak in &catalog {
                    let has_backup = matches!(persistence::load_backup(tweak.id), Ok(Some(_)));
                    let state = engine::inspect_state(tweak);
                        let is_applied = matches!(&state, Ok(TweakState::Applied));
                    let has_recoverable_state = matches!(
                        &state,
                        Ok(TweakState::Applied | TweakState::PartiallyApplied | TweakState::Drifted)
                    ) && has_backup;
                    statuses.insert(tweak.id, (has_recoverable_state || has_backup, is_applied));
                }
                let _ = sender.send(statuses);
            })
        {
            Ok(_) => {
                self.status_pending = true;
                self.status_refreshed_at = std::time::Instant::now();
            }
            Err(error) => {
                self.notice = format!("Не удалось обновить состояние твиков: {error}");
                self.status_refreshed_at = std::time::Instant::now();
            }
        }
    }

    fn save_ram_config(&mut self) {
        match persistence::save_ram_config(self.ram.config()) {
            Ok(()) => self.notice = "Настройки помощника ОЗУ сохранены.".into(),
            Err(error) => self.notice = format!("Не удалось сохранить настройки ОЗУ: {error}"),
        }
    }

    fn refresh_startup(&mut self) {
        if self.startup_pending {
            return;
        }
        let sender = self.startup_sender.clone();
        match std::thread::Builder::new()
            .name("hertztune-startup-scan".into())
            .spawn(move || {
                let result = crate::maintenance::scan_startup_inventory().map(|inventory| {
                    let task_count = inventory.scheduled_tasks.len();
                    let disabled_task_count = inventory
                        .scheduled_tasks
                        .iter()
                        .filter(|task| task.status.eq_ignore_ascii_case("Disabled"))
                        .count();
                    tracing::info!(
                        scheduled_task_count = task_count,
                        disabled_task_count,
                        "read-only scheduled task inventory refreshed"
                    );
                    let mut entries = inventory.registry;
                    entries.extend(inventory.folders.into_iter().map(|folder| {
                        crate::maintenance::StartupEntry {
                            scope: folder.scope,
                            name: folder.name,
                            command: folder.path.to_string_lossy().into_owned(),
                            enabled: folder.enabled,
                        }
                    }));
                    entries
                });
                let _ = sender.send(StartupCompletion {
                    entries: result,
                    history_detail: None,
                });
            })
        {
            Ok(_) => {
                self.startup_pending = true;
            }
            Err(error) => {
                self.startup_notice = format!("Не удалось запустить сканирование автозагрузки: {error}");
            }
        }
    }

    fn record_history(&mut self, action: &str, detail: &str) {
        let display_name = match action {
            "temp-cleanup" => "Очистка временных файлов",
            "restore-point" => "Точка восстановления Windows",
            "startup-change" => "Изменение автозагрузки",
            "process-terminate" => "Завершение приложения",
            _ => "Обслуживание системы",
        };
        let entry = HistoryEntry::new(action, "maintenance", display_name, detail);
        match persistence::append_history(&entry) {
            Ok(()) => {
                Arc::make_mut(&mut self.history_entries).push(entry);
                self.history_error = None;
            }
            Err(error) => {
                self.notice = format!("Действие выполнено, но журнал не записан: {error}");
            }
        }
    }

    pub fn new(ctx: &egui::Context) -> Self {
        let (config, config_error) = match persistence::load_config() {
            Ok(config) => (config, None),
            Err(error) => (persistence::AppConfig::default(), Some(error.to_string())),
        };
        let (ram_config, ram_config_error) = match persistence::load_ram_config() {
            Ok(config) => (config, None),
            Err(error) => (persistence::RamConfig::default(), Some(error.to_string())),
        };
        let history_result = persistence::read_history();
        let (history_entries, history_error) = match history_result {
            Ok(entries) => (Arc::new(entries), None),
            Err(error) => (Arc::new(Vec::new()), Some(error.to_string())),
        };
        let catalog = model::catalog();
        if let Err(error) = model::validate_catalog(&catalog) {
            tracing::error!(error = %error, "built-in tweak catalog validation failed");
        }
        crate::visual::apply_accent(ctx, config.accent_index);
        let mut monitor = SystemMonitor::new();
        monitor.set_refresh_interval(config.telemetry_interval_secs);
        let ram = RamManager::with_shared_system(ram_config, monitor.shared_system());
        let (status_sender, status_receiver) = std::sync::mpsc::channel();
        let (operation_sender, operation_receiver) = std::sync::mpsc::channel();
        let (restore_sender, restore_receiver) = std::sync::mpsc::channel();
        let (startup_sender, startup_receiver) = std::sync::mpsc::channel();
        let (update_sender, update_receiver) = std::sync::mpsc::channel();
        let (hardware_sender, hardware_receiver) = std::sync::mpsc::channel();
        let (measurement_sender, measurement_receiver) = std::sync::mpsc::channel();
        let (measurement_sessions, measurement_load_error) = match crate::measurements::load_sessions() {
            Ok(sessions) => (sessions, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        let logo = image::load_from_memory_with_format(
            include_bytes!("../assets/hertztune.png"),
            image::ImageFormat::Png,
        )
        .ok()
        .map(|decoded| {
            let rgba = decoded
                .resize_exact(128, 128, image::imageops::FilterType::Lanczos3)
                .to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            ctx.load_texture(
                "hertztune-brand-icon",
                egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });
        let mut app = Self {
            page: Page::Home,
            page_transition_id: 0,
            app_config: config.clone(),
            catalog,
            tweak_status: std::collections::HashMap::new(),
            status_refreshed_at: std::time::Instant::now(),
            status_pending: false,
            status_sender,
            status_receiver,
            operation_pending: false,
            operation_sender,
            operation_receiver,
            restore_pending: false,
            restore_sender,
            restore_receiver,
            selected_category: None,
            tweak_search: String::new(),
            notice: config_error
                .or(ram_config_error)
                .map(|error| format!("Не удалось прочитать пользовательские настройки: {error}"))
                .unwrap_or_else(|| "Готов к работе. Сначала изучите описание каждого параметра.".into()),
            confirm_id: pending_confirmation_from_args(),
            risk_acknowledged: config.risk_acknowledged,
            risk_checked: false,
            monitor,
            ram,
            temp_cleaner: crate::maintenance::TempCleaner::new(),
            cleanup_preview: None,
            cleanup_task: None,
            cleanup_task_is_delete: false,
            startup_entries: Vec::new(),
            startup_notice: "Список автозагрузки ещё не загружен.".into(),
            startup_pending: false,
            startup_sender,
            startup_receiver,
            history_entries,
            history_error,
            maintenance_notice: String::new(),
            update_status: "Ожидает проверки.".into(),
            update_running: false,
            update_receiver,
            update_sender,
            hardware_snapshot: None,
            hardware_pending: false,
            hardware_sender,
            hardware_receiver,
            measurement_profile_index: 0,
            measurement_label: if measurement_sessions.is_empty() { "До изменения".into() } else { "После изменения".into() },
            measurement_pending: false,
            measurement_sender,
            measurement_receiver,
            measurement_sessions,
            measurement_notice: measurement_load_error.unwrap_or_default(),
            logo,
        };
        app.monitor.refresh_now();
        app.ram.refresh_now();
        app.refresh_tweak_status();
        app.refresh_startup();
        app.refresh_hardware();
        app
    }

    fn disclaimer(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(70.0);
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new((logo.id(), egui::vec2(96.0, 96.0))));
            }
            ui.heading(egui::RichText::new("HertzTune").size(30.0).strong().color(crate::visual::Palette::BLUE));
            ui.heading("Перед первым запуском");
            ui.add_space(16.0);
            ui.group(|ui| {
                ui.set_max_width(680.0);
                ui.heading("Для опытных пользователей");
                ui.label("HertzTune изменяет параметры Windows от имени администратора. Некоторые операции затрагивают реестр, системные службы, питание, сеть и другие компоненты ОС.");
                ui.label("Неправильные настройки могут повлиять на стабильность, безопасность, совместимость устройств и работу обновлений Windows.");
                ui.label("Перед применением изменений рекомендуется создать точку восстановления. Встроенный откат восстанавливает только те объекты, которые HertzTune сохранил перед конкретной операцией.");
                ui.label(egui::RichText::new("Изменения не гарантируют увеличение FPS или снижение задержки. Результат необходимо проверять измерениями на конкретном ПК.").color(egui::Color32::from_rgb(230,185,90)));
            });
            ui.add_space(16.0);
            ui.checkbox(&mut self.risk_checked, "Я понимаю риски и принимаю ответственность за изменения системы.");
            ui.add_space(8.0);
            if ui.add_enabled(self.risk_checked, egui::Button::new("Принять и продолжить")).clicked() {
                let mut config = self.app_config.clone();
                config.risk_acknowledged = true;
                match persistence::save_config(&config) {
                    Ok(()) => {
                        self.risk_acknowledged = true;
                        self.app_config = config;
                        self.notice = "Согласие сохранено.".into();
                    }
                    Err(error) => {
                        self.notice = format!("Не удалось сохранить согласие: {error}");
                    }
                }
            }
            ui.label(egui::RichText::new("Вы также можете закрыть приложение, не принимая условия.").small().color(egui::Color32::GRAY));
        });
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                kicker(ui, "01 / SYSTEM OVERVIEW");
                ui.add_space(4.0);
                ui.heading(
                    egui::RichText::new("Панель управления")
                        .size(30.0)
                        .strong()
                        .color(crate::visual::Palette::TEXT),
                );
                ui.label(
                    egui::RichText::new("Ключевые показатели ПК и быстрый доступ к инструментам HertzTune.")
                        .size(crate::visual::t::BODY)
                        .color(crate::visual::Palette::MUTED),
                );
            });
            ui.add_space(8.0);
            crate::visual::status_pill(
                ui,
                "HERTZTUNE ONLINE",
                crate::visual::Palette::SUCCESS,
            );
        });

        ui.add_space(18.0);
        let width = ui.available_width();
        if width >= 760.0 {
            ui.columns(2, |columns| {
                self.dashboard_hero(&mut columns[0]);
                self.dashboard_metrics(&mut columns[1]);
            });
        } else {
            self.dashboard_hero(ui);
            ui.add_space(12.0);
            self.dashboard_metrics(ui);
        }

        ui.add_space(14.0);
        let available = ui.available_width();
        let column_count = if available >= 1020.0 {
            3
        } else if available >= 660.0 {
            2
        } else {
            1
        };
        let gap = 12.0;
        let card_width = ((available - gap * (column_count - 1) as f32) / column_count as f32)
            .max(220.0);

        egui::Grid::new("hertztune_home_summary_grid")
            .num_columns(column_count)
            .spacing(egui::vec2(gap, gap))
            .show(ui, |ui| {
                self.home_tweak_card(ui, card_width);
                if column_count > 1 {
                    self.home_ram_card(ui, card_width);
                }
                if column_count > 2 {
                    self.home_maintenance_card(ui, card_width);
                }
                ui.end_row();

                if column_count == 1 {
                    self.home_ram_card(ui, card_width);
                    ui.end_row();
                    self.home_maintenance_card(ui, card_width);
                    ui.end_row();
                } else if column_count == 2 {
                    self.home_maintenance_card(ui, card_width);
                    ui.end_row();
                }
            });

        ui.add_space(14.0);
        let available = ui.available_width();
        if available >= 760.0 {
            ui.columns(2, |columns| {
                self.home_categories_card(&mut columns[0]);
                self.home_activity_card(&mut columns[1]);
            });
        } else {
            self.home_categories_card(ui);
            ui.add_space(12.0);
            self.home_activity_card(ui);
        }

        ui.add_space(12.0);
        egui::Frame::new()
            .fill(crate::visual::Palette::SURFACE_RAISED)
            .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(egui::Margin::symmetric(13, 9))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("●")
                            .size(crate::visual::t::KICKER)
                            .color(crate::visual::Palette::BLUE),
                    );
                    ui.label(
                        egui::RichText::new(&self.notice)
                            .size(crate::visual::t::CAPTION)
                            .color(crate::visual::Palette::MUTED),
                    );
                    ui.label(
                        egui::RichText::new(format!("HERTZTUNE v{}", env!("CARGO_PKG_VERSION")))
                            .size(crate::visual::t::KICKER)
                            .strong()
                            .color(crate::visual::Palette::SUBTLE),
                    );
                });
            });
    }

    fn home_tweak_card(&mut self, ui: &mut egui::Ui, width: f32) {
        ui.set_width(width);
        crate::visual::card().show(ui, |ui| {
            ui.set_min_height(158.0);
            kicker(ui, "КАТАЛОГ ОПТИМИЗАЦИИ");
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(format!("{} твиков", self.catalog.len()))
                    .size(crate::visual::t::TITLE)
                    .strong()
                    .color(crate::visual::Palette::TEXT),
            );
            let applied = self.tweak_status.values().filter(|(_, applied)| *applied).count();
            let backups = self.tweak_status.values().filter(|(backup, _)| *backup).count();
            ui.label(
                egui::RichText::new(format!("{applied} применено · {backups} резервных копий"))
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::MUTED),
            );
            ui.add_space(10.0);
            if crate::visual::button_ghost(ui, "ОТКРЫТЬ КАТАЛОГ  →").clicked() {
                self.selected_category = None;
                self.navigate(Page::Tweaks);
            }
        });
    }

    fn home_ram_card(&mut self, ui: &mut egui::Ui, width: f32) {
        ui.set_width(width);
        crate::visual::card().show(ui, |ui| {
            ui.set_min_height(158.0);
            kicker(ui, "RAM ASSISTANT");
            ui.add_space(8.0);
            let percent = (self.ram.memory_fraction() * 100.0).round() as u32;
            ui.label(
                egui::RichText::new(format!("{percent}%"))
                    .size(crate::visual::t::TITLE)
                    .strong()
                    .color(if percent >= 85 {
                        crate::visual::Palette::WARNING
                    } else {
                        crate::visual::Palette::SUCCESS
                    }),
            );
            ui.label(
                egui::RichText::new(format!(
                    "{} приложений с видимыми окнами",
                    self.ram.processes().len()
                ))
                .size(crate::visual::t::CAPTION)
                .color(crate::visual::Palette::MUTED),
            );
            ui.add_space(10.0);
            if crate::visual::button_ghost(ui, "УПРАВЛЕНИЕ ОЗУ  →").clicked() {
                self.navigate(Page::Ram);
            }
        });
    }

    fn home_maintenance_card(&mut self, ui: &mut egui::Ui, width: f32) {
        ui.set_width(width);
        crate::visual::card().show(ui, |ui| {
            ui.set_min_height(158.0);
            kicker(ui, "ОБСЛУЖИВАНИЕ");
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(format!("{} записей автозагрузки", self.startup_entries.len()))
                    .size(crate::visual::t::BODY)
                    .strong()
                    .color(crate::visual::Palette::TEXT),
            );
            let cleanup_label = self.cleanup_preview
                .map(|report| format!("Temp: {} доступно к очистке", report.size_label()))
                .unwrap_or_else(|| "Temp: ещё не проверено".into());
            ui.label(
                egui::RichText::new(cleanup_label)
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::MUTED),
            );
            ui.add_space(10.0);
            if crate::visual::button_ghost(ui, "ИНСТРУМЕНТЫ СИСТЕМЫ  →").clicked() {
                self.navigate(Page::Maintenance);
            }
        });
    }

    fn home_categories_card(&mut self, ui: &mut egui::Ui) {
        crate::visual::card().show(ui, |ui| {
            kicker(ui, "БЫСТРЫЙ ДОСТУП К КАТЕГОРИЯМ");
            ui.add_space(9.0);
            for (title, description, category, color) in [
                ("Игровая производительность", "Game Mode, Game DVR и игровые параметры", Category::Gaming, crate::visual::Palette::BLUE),
                ("Устройства ввода", "Мышь, клавиатура и обработка ввода", Category::Input, crate::visual::Palette::CYAN),
                ("Сеть и соединения", "TCP/IP, DNS и сетевые параметры", Category::Network, crate::visual::Palette::SUCCESS),
                ("Система и Windows", "Обслуживание, оболочка и фоновые функции", Category::System, crate::visual::Palette::WARNING),
            ] {
                let count = self.catalog.iter().filter(|t| t.category == category).count();
                let response = ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(title)
                                .size(crate::visual::t::BODY)
                                .strong()
                                .color(crate::visual::Palette::TEXT),
                        );
                        ui.label(
                            egui::RichText::new(description)
                                .size(crate::visual::t::CAPTION)
                                .color(crate::visual::Palette::MUTED),
                        );
                    });
                    ui.label(
                        egui::RichText::new(count.to_string())
                            .size(crate::visual::t::BODY)
                            .strong()
                            .color(color),
                    );
                }).response;
                if response.interact(egui::Sense::click()).clicked() {
                    self.selected_category = Some(category);
                    self.navigate(Page::Tweaks);
                }
                ui.add_space(7.0);
            }
        });
    }

    fn home_activity_card(&mut self, ui: &mut egui::Ui) {
        crate::visual::card().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                kicker(ui, "АКТИВНОСТЬ СИСТЕМЫ");
                ui.label(
                    egui::RichText::new("ПОСЛЕДНЯЯ МИНУТА")
                        .size(crate::visual::t::KICKER)
                        .color(crate::visual::Palette::SUBTLE),
                );
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("CPU")
                        .size(crate::visual::t::KICKER)
                        .strong()
                        .color(crate::visual::Palette::CYAN),
                );
                ui.label(
                    egui::RichText::new("RAM")
                        .size(crate::visual::t::KICKER)
                        .strong()
                        .color(crate::visual::Palette::BLUE),
                );
                ui.label(
                    egui::RichText::new("· загрузка ресурсов")
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                );
            });
            crate::visual::HertzRender::sparkline(ui, &self.monitor.history(), 124.0);
        });
    }

    fn dashboard_hero(&mut self, ui: &mut egui::Ui) {
        crate::visual::card_accent().show(ui, |ui| {
            ui.set_min_height(214.0);
            kicker(ui, "ЦЕНТР УПРАВЛЕНИЯ");
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Настройте Windows под свои задачи")
                    .size(25.0)
                    .strong()
                    .color(crate::visual::Palette::TEXT),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Твики реестра, контроль памяти и системное обслуживание — в одном интерфейсе. Каждое действие сопровождается описанием и предупреждением.")
                    .size(crate::visual::t::BODY)
                    .color(crate::visual::Palette::MUTED),
            );
            ui.add_space(14.0);
            if crate::visual::button_primary(ui, "ОТКРЫТЬ КАТАЛОГ ТВИКОВ  →").clicked() {
                self.selected_category = None;
                self.navigate(Page::Tweaks);
            }
            ui.add_space(7.0);
            ui.horizontal_wrapped(|ui| {
                if crate::visual::button_ghost(ui, "RAM ASSISTANT").clicked() {
                    self.navigate(Page::Ram);
                }
                if crate::visual::button_ghost(ui, "ОБСЛУЖИВАНИЕ").clicked() {
                    self.navigate(Page::Maintenance);
                }
                if crate::visual::button_ghost(ui, "ЖУРНАЛ ОПЕРАЦИЙ").clicked() {
                    self.navigate(Page::History);
                }
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                crate::visual::status_pill(
                    ui,
                    &format!("{} НАСТРОЕК", self.catalog.len()),
                    crate::visual::Palette::BLUE,
                );
                let backups = self.tweak_status.values().filter(|(backup, _)| *backup).count();
                crate::visual::status_pill(
                    ui,
                    &format!("{backups} BACKUP"),
                    crate::visual::Palette::SUCCESS,
                );
            });
        });
    }

    fn dashboard_metrics(&self, ui: &mut egui::Ui) {
        crate::visual::card().show(ui, |ui| {
            ui.set_min_height(214.0);
            ui.horizontal(|ui| {
                kicker(ui, "МОНИТОРИНГ В РЕАЛЬНОМ ВРЕМЕНИ");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    crate::visual::status_pill(
                        ui,
                        "LIVE",
                        crate::visual::Palette::SUCCESS,
                    );
                });
            });
            ui.add_space(12.0);
            ui.columns(2, |metrics| {
                crate::visual::metric(
                    &mut metrics[0],
                    "ЗАГРУЗКА CPU",
                    &self.monitor.cpu_label(),
                    Some("Среднее по логическим потокам"),
                );
                crate::visual::metric(
                    &mut metrics[1],
                    "ОПЕРАТИВНАЯ ПАМЯТЬ",
                    &self.monitor.memory_label(),
                    Some("Использовано / всего"),
                );
            });
            ui.add_space(13.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("CPU")
                        .size(crate::visual::t::KICKER)
                        .strong()
                        .color(crate::visual::Palette::CYAN),
                );
                crate::visual::HertzRender::meter(
                    ui,
                    self.monitor.cpu_fraction(),
                    crate::visual::Palette::CYAN,
                    9.0,
                );
                ui.label(
                    egui::RichText::new(self.monitor.cpu_label())
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                );
            });
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("RAM")
                        .size(crate::visual::t::KICKER)
                        .strong()
                        .color(crate::visual::Palette::BLUE),
                );
                crate::visual::HertzRender::meter(
                    ui,
                    self.monitor.memory_fraction(),
                    crate::visual::Palette::BLUE,
                    9.0,
                );
                ui.label(
                    egui::RichText::new(self.monitor.memory_label())
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                );
            });
            ui.add_space(7.0);
            ui.label(
                egui::RichText::new(format!(
                    "{} · {} логических потоков",
                    self.monitor.os_label(),
                    self.monitor.logical_cores()
                ))
                .size(crate::visual::t::CAPTION)
                .color(crate::visual::Palette::SUBTLE),
            );
        });
    }

    fn tweaks(&mut self, ui: &mut egui::Ui) {
        crate::visual::page_header(
            ui,
            "02 / TUNING CATALOG",
            "Оптимизация Windows",
            "Изучайте назначение параметров, оценивайте ограничения и управляйте изменениями.",
        );
        ui.add_space(12.0);

        crate::visual::card().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("КАТАЛОГ НАСТРОЕК")
                        .size(crate::visual::t::KICKER)
                        .strong()
                        .color(crate::visual::Palette::BLUE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} ПАРАМЕТРОВ", self.catalog.len()))
                            .size(crate::visual::t::KICKER)
                            .color(crate::visual::Palette::MUTED),
                    );
                });
            });
            ui.add_space(8.0);
            ui.add_sized(
                [ui.available_width(), 38.0],
                egui::TextEdit::singleline(&mut self.tweak_search)
                    .hint_text("Поиск по названию, описанию или назначению…")
                    .margin(egui::vec2(11.0, 8.0)),
            );
            ui.add_space(9.0);
            ui.horizontal_wrapped(|ui| {
                let filters = [
                    (None, "ВСЕ"),
                    (Some(Category::Gaming), "ИГРЫ"),
                    (Some(Category::Input), "ВВОД"),
                    (Some(Category::Windows), "WINDOWS"),
                    (Some(Category::Accessibility), "ДОСТУПНОСТЬ"),
                    (Some(Category::Network), "СЕТЬ"),
                    (Some(Category::System), "СИСТЕМА"),
                    (Some(Category::Visual), "ВИЗУАЛ"),
                    (Some(Category::Privacy), "ПРИВАТНОСТЬ"),
                ];
                for (category, label) in filters {
                    let selected = self.selected_category == category;
                    if crate::visual::HertzRender::filter_chip(ui, label, selected) {
                        self.selected_category = category;
                    }
                }
            });
        });

        let query = self.tweak_search.trim().to_lowercase();
        let list: Vec<Tweak> = self
            .catalog
            .iter()
            .filter(|t| {
                self.selected_category.map(|c| c == t.category).unwrap_or(true)
                    && (query.is_empty()
                        || t.name.to_lowercase().contains(&query)
                        || t.description.to_lowercase().contains(&query)
                        || t.details.to_lowercase().contains(&query)
                        || t.id.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("ПАРАМЕТРЫ")
                    .size(crate::visual::t::KICKER)
                    .strong()
                    .color(crate::visual::Palette::MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("ПОКАЗАНО {} ИЗ {}", list.len(), self.catalog.len()))
                        .size(crate::visual::t::KICKER)
                        .strong()
                        .color(crate::visual::Palette::BLUE),
                );
            });
        });
        ui.add_space(7.0);

        egui::ScrollArea::vertical()
            .id_salt("tweak_catalog_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if list.is_empty() {
                    crate::visual::card().show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.label(
                                egui::RichText::new("Ничего не найдено")
                                    .size(crate::visual::t::TITLE)
                                    .strong()
                                    .color(crate::visual::Palette::TEXT),
                            );
                            ui.label(
                                egui::RichText::new("Измените поисковый запрос или выберите другую категорию.")
                                    .size(crate::visual::t::BODY)
                                    .color(crate::visual::Palette::MUTED),
                            );
                            ui.add_space(20.0);
                        });
                    });
                } else {
                    ui.columns(2, |columns| {
                        for (index, tweak) in list.iter().enumerate() {
                            let column = &mut columns[index % 2];
                            let (has_backup, is_applied) = self
                                .tweak_status
                                .get(tweak.id)
                                .copied()
                                .unwrap_or((false, false));
                            let risk_color = match tweak.risk {
                                crate::model::Risk::Low => crate::visual::Palette::SUCCESS,
                                crate::model::Risk::Moderate => crate::visual::Palette::WARNING,
                                crate::model::Risk::Experimental => crate::visual::Palette::WARNING,
                                crate::model::Risk::High => crate::visual::Palette::DANGER,
                            };
                            let (status, status_color, status_detail) = if is_applied {
                                ("ПРИМЕНЕНО", crate::visual::Palette::SUCCESS, "Резервная копия сохранена")
                            } else if has_backup {
                                ("ЕСТЬ BACKUP", crate::visual::Palette::WARNING, "Доступен точечный откат")
                            } else {
                                ("НЕ ПРИМЕНЕНО", crate::visual::Palette::MUTED, "Система не изменена")
                            };
                            let tooltip = format!(
                                "{}\n\nРаздел реестра: {}\\{}\nПараметр: {} = {} ({:?})\nДоказательность: {}\n{}\n{}",
                                tweak.details,
                                tweak.hive.label(),
                                tweak.key_path,
                                tweak.value_name,
                                tweak.enabled_data,
                                tweak.value_type,
                                tweak.evidence.label(),
                                tweak.evidence_note,
                                tweak.warning.unwrap_or("Дополнительные ограничения не указаны."),
                            );

                            crate::visual::card().show(column, |ui| {
                                ui.set_min_height(196.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(tweak.name)
                                            .size(crate::visual::t::BODY + 1.0)
                                            .strong()
                                            .color(crate::visual::Palette::TEXT),
                                    )
                                    .on_hover_text(tooltip.clone());
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        crate::visual::status_pill(ui, status, status_color);
                                    });
                                });
                                ui.add_space(5.0);
                                ui.label(
                                    egui::RichText::new(tweak.description)
                                        .size(crate::visual::t::CAPTION + 1.0)
                                        .color(crate::visual::Palette::MUTED),
                                );
                                ui.add_space(9.0);
                                ui.horizontal_wrapped(|ui| {
                                    crate::visual::status_pill(
                                        ui,
                                        &tweak.category.label().to_uppercase(),
                                        crate::visual::Palette::BLUE,
                                    );
                                    crate::visual::status_pill(
                                        ui,
                                        &format!("РИСК: {}", tweak.risk.label().to_uppercase()),
                                        risk_color,
                                    );
                                    if tweak.requires_reboot {
                                        crate::visual::status_pill(
                                            ui,
                                            "НУЖНА ПЕРЕЗАГРУЗКА",
                                            crate::visual::Palette::WARNING,
                                        );
                                    }
                                });
                                ui.add_space(7.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {}",
                                        tweak.evidence.label(),
                                        status_detail
                                    ))
                                    .size(crate::visual::t::KICKER)
                                    .color(crate::visual::Palette::SUBTLE),
                                );
                                if let Some(warning) = tweak.warning {
                                    ui.label(
                                        egui::RichText::new(warning)
                                            .size(crate::visual::t::KICKER)
                                            .color(crate::visual::Palette::WARNING),
                                    );
                                }
                                ui.add_space(8.0);
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("ⓘ Подробнее")
                                            .size(crate::visual::t::CAPTION)
                                            .color(crate::visual::Palette::BLUE),
                                    )
                                    .on_hover_text(tooltip);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .add_enabled(has_backup, egui::Button::new("ОТКАТ"))
                                            .clicked()
                                        {
                                            self.confirm_id = Some(format!("revert:{}", tweak.id));
                                        }
                                        if ui
                                            .add_enabled(
                                                !has_backup,
                                                egui::Button::new(
                                                    egui::RichText::new("ПРИМЕНИТЬ")
                                                        .color(crate::visual::Palette::BLUE),
                                                ),
                                            )
                                            .clicked()
                                        {
                                            self.confirm_id = Some(format!("apply:{}", tweak.id));
                                        }
                                    });
                                });
                            });
                            column.add_space(9.0);
                        }
                    });
                }
            });
    }

    fn refresh_hardware(&mut self) {
        if self.hardware_pending {
            return;
        }

        let sender = self.hardware_sender.clone();
        match std::thread::Builder::new()
            .name("hertztune-hardware-probe".into())
            .spawn(move || {
                let snapshot = crate::hardware::discover();
                let _ = sender.send(snapshot);
            })
        {
            Ok(_) => self.hardware_pending = true,
            Err(error) => {
                self.notice = format!("Не удалось запустить диагностику оборудования: {error}");
            }
        }
    }

    fn start_measurement(&mut self) {
        if self.measurement_pending {
            return;
        }
        let profile_index = self.measurement_profile_index.min(crate::measurements::PROFILES.len() - 1);
        let profile = crate::measurements::PROFILES[profile_index];
        let label = if self.measurement_label.trim().is_empty() {
            "Измерение".to_string()
        } else {
            self.measurement_label.trim().to_string()
        };
        let sender = self.measurement_sender.clone();
        match std::thread::Builder::new()
            .name("hertztune-measurement".into())
            .spawn(move || {
                let result = crate::measurements::capture(profile, label)
                    .map_err(|error| error.to_string())
                    .and_then(|session| {
                        crate::measurements::save_session(&session)
                            .map(|()| session)
                            .map_err(|error| error.to_string())
                    });
                let _ = sender.send(result);
            })
        {
            Ok(_) => {
                self.measurement_pending = true;
                self.measurement_notice = format!(
                    "Сбор метрик запущен: {}. Окно можно свернуть.",
                    profile.name
                );
            }
            Err(error) => {
                self.measurement_notice = format!("Не удалось запустить измерение: {error}");
            }
        }
    }

    fn measurements_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        crate::visual::card_accent().show(ui, |ui| {
            kicker(ui, "0.2 / REPEATABLE BENCHMARKS");
            ui.add_space(5.0);
            ui.label(
                egui::RichText::new("Профили измерений")
                    .size(crate::visual::t::TITLE)
                    .strong()
                    .color(crate::visual::Palette::TEXT),
            );
            ui.label(
                egui::RichText::new("Собирает CPU и RAM с интервалом 1 секунда. Запускайте одинаковый профиль до и после изменения, по возможности в одинаковых условиях.")
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::MUTED),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Метка:");
                ui.add_enabled(
                    !self.measurement_pending,
                    egui::TextEdit::singleline(&mut self.measurement_label)
                        .desired_width(180.0)
                        .hint_text("До изменения / После изменения"),
                );
                egui::ComboBox::from_id_salt("hertztune_measurement_profile")
                    .selected_text(crate::measurements::PROFILES[self.measurement_profile_index].name)
                    .show_ui(ui, |ui| {
                        for (index, profile) in crate::measurements::PROFILES.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.measurement_profile_index,
                                index,
                                profile.name,
                            );
                        }
                    });
                if crate::visual::button_primary(
                    ui,
                    if self.measurement_pending { "ИДЁТ СБОР…" } else { "НАЧАТЬ ИЗМЕРЕНИЕ" },
                )
                .clicked()
                    && !self.measurement_pending
                {
                    self.start_measurement();
                }
            });
            if !self.measurement_notice.is_empty() {
                ui.label(
                    egui::RichText::new(&self.measurement_notice)
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                );
            }
            if self.measurement_pending {
                ui.add(egui::ProgressBar::new(0.5).animate(true).text("Сбор показателей в фоновом потоке"));
            }
            ui.add_space(10.0);
            if self.measurement_sessions.is_empty() {
                ui.label("Сохранённых измерений пока нет.");
            } else {
                let sessions = self.measurement_sessions.iter().rev().take(5).cloned().collect::<Vec<_>>();
                for session in &sessions {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(&session.label)
                                    .strong()
                                    .color(crate::visual::Palette::TEXT),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} · {} · {} образцов",
                                    session.profile_name,
                                    session.started_at,
                                    session.samples.len()
                                ))
                                .size(crate::visual::t::KICKER)
                                .color(crate::visual::Palette::MUTED),
                            );
                        });
                        ui.label(format!(
                            "CPU {:.1}% avg / {:.1}% peak",
                            session.average_cpu_percent,
                            session.peak_cpu_percent
                        ));
                        ui.label(format!(
                            "RAM {:.1}% avg / {:.1}% peak",
                            session.average_memory_percent,
                            session.peak_memory_percent
                        ));
                    });
                }
                if self.measurement_sessions.len() >= 2 {
                    let before = &self.measurement_sessions[self.measurement_sessions.len() - 2];
                    let after = &self.measurement_sessions[self.measurement_sessions.len() - 1];
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "Последние два замера: CPU {:+.1} п.п. · RAM {:+.1} п.п. (после минус до)",
                            after.average_cpu_percent - before.average_cpu_percent,
                            after.average_memory_percent - before.average_memory_percent
                        ))
                        .strong()
                        .color(crate::visual::Palette::CYAN),
                    );
                }
            }
        });
    }

    fn hardware_page(&mut self, ui: &mut egui::Ui) {
        let snapshot = self.hardware_snapshot.clone();
        let pending = self.hardware_pending;

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                kicker(ui, "02 / HARDWARE DIAGNOSTICS");
                ui.heading(
                    egui::RichText::new("Оборудование и датчики")
                        .size(30.0)
                        .strong()
                        .color(crate::visual::Palette::TEXT),
                );
                ui.label(
                    egui::RichText::new("Только чтение: сведения о CPU, памяти, NVIDIA GPU и температурах, доступных Windows.")
                        .size(crate::visual::t::BODY)
                        .color(crate::visual::Palette::MUTED),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::visual::button_ghost(ui, "ОБНОВИТЬ ДАННЫЕ").clicked() {
                    self.refresh_hardware();
                }
            });
        });

        ui.add_space(16.0);
        if pending {
            crate::visual::status_pill(
                ui,
                "СБОР ДАННЫХ В ФОНОВОМ РЕЖИМЕ",
                crate::visual::Palette::WARNING,
            );
        }

        let Some(snapshot) = snapshot else {
            crate::visual::card().show(ui, |ui| {
                ui.label(
                    egui::RichText::new(if pending {
                        "Получаем сведения об оборудовании…"
                    } else {
                        "Данные оборудования пока не загружены."
                    })
                    .size(crate::visual::t::BODY)
                    .color(crate::visual::Palette::MUTED),
                );
                if !pending && crate::visual::button_ghost(ui, "ЗАПУСТИТЬ ДИАГНОСТИКУ").clicked() {
                    self.refresh_hardware();
                }
            });
            return;
        };

        ui.columns(2, |columns| {
            crate::visual::card().show(&mut columns[0], |ui| {
                kicker(ui, "ПРОЦЕССОР");
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(&snapshot.cpu_model)
                        .size(crate::visual::t::TITLE)
                        .strong()
                        .color(crate::visual::Palette::TEXT),
                );
                ui.add_space(8.0);
                ui.label(format!("Производитель: {}", snapshot.cpu_vendor));
                ui.label(format!("Архитектура: {}", snapshot.cpu_arch));
                ui.label(format!("Логических потоков: {}", snapshot.logical_cores));
                ui.label(format!(
                    "Физических ядер: {}",
                    snapshot.physical_cores.map(|value| value.to_string()).unwrap_or_else(|| "не определено".into())
                ));
                ui.label(format!(
                    "Частота по данным ОС: {}",
                    snapshot.cpu_frequency_mhz.map(|value| format!("{value} МГц")).unwrap_or_else(|| "недоступна".into())
                ));
            });

            crate::visual::card().show(&mut columns[1], |ui| {
                kicker(ui, "ПАМЯТЬ");
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(crate::maintenance::format_bytes(snapshot.total_memory_bytes))
                        .size(crate::visual::t::TITLE)
                        .strong()
                        .color(crate::visual::Palette::TEXT),
                );
                ui.label("Общий объём физической памяти");
                ui.add_space(8.0);
                ui.label(format!(
                    "Доступно сейчас: {}",
                    crate::maintenance::format_bytes(snapshot.available_memory_bytes)
                ));
                ui.label(format!("ОС: {} {}", snapshot.os_name, snapshot.os_version));
            });
        });

        ui.add_space(12.0);
        ui.columns(2, |columns| {
            crate::visual::card().show(&mut columns[0], |ui| {
                kicker(ui, "NVIDIA GPU · READ ONLY");
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(&snapshot.gpu_status)
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                );
                for gpu in &snapshot.nvidia_gpus {
                    ui.separator();
                    ui.label(
                        egui::RichText::new(&gpu.name)
                            .strong()
                            .color(crate::visual::Palette::TEXT),
                    );
                    ui.label(format!("Драйвер: {}", if gpu.driver_version.is_empty() { "не определён" } else { gpu.driver_version.as_str() }));
                    ui.label(format!(
                        "Видеопамять: {} / {} МБ",
                        gpu.memory_used_mb.map(|value| value.to_string()).unwrap_or_else(|| "—".into()),
                        gpu.memory_total_mb.map(|value| value.to_string()).unwrap_or_else(|| "—".into())
                    ));
                    ui.label(format!(
                        "Загрузка GPU: {}",
                        gpu.utilization_percent.map(|value| format!("{value:.0}%")).unwrap_or_else(|| "—".into())
                    ));
                    ui.label(format!(
                        "Температура GPU: {}",
                        gpu.temperature_c.map(|value| format!("{value:.0} °C")).unwrap_or_else(|| "—".into())
                    ));
                }
            });

            crate::visual::card().show(&mut columns[1], |ui| {
                kicker(ui, "ТЕМПЕРАТУРНЫЕ ДАТЧИКИ");
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(&snapshot.sensor_status)
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                );
                for sensor in &snapshot.sensors {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&sensor.label)
                                .strong()
                                .color(crate::visual::Palette::TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            crate::visual::status_pill(
                                ui,
                                &format!("{:.1} °C", sensor.current_c),
                                crate::visual::Palette::BLUE,
                            );
                        });
                    });
                }
            });
        });

        self.measurements_panel(ui);

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Ограничения: системные ACPI/WMI температуры не являются гарантированными показаниями температуры кристалла CPU/GPU. Подробные метрики GPU сейчас доступны через NVIDIA nvidia-smi; настройки драйвера программа не изменяет.")
                .size(crate::visual::t::KICKER)
                .color(crate::visual::Palette::MUTED),
        );
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        crate::visual::page_header(
            ui,
            "06 / APPLICATION",
            "Настройки приложения",
            "Настройте цвет, плотность интерфейса, анимации и мониторинг.",
        );
        ui.add_space(18.0);

        let original_config = self.app_config.clone();
        let mut config = original_config.clone();
        crate::visual::card_accent().show(ui, |ui| {
            kicker(ui, "INTERFACE");
            ui.add_space(8.0);
            ui.checkbox(&mut config.compact_mode, "Компактный интерфейс");
            ui.label(
                egui::RichText::new("Уменьшает расстояния между элементами и освобождает место для содержимого.")
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::MUTED),
            );
            ui.add_space(8.0);
            ui.checkbox(&mut config.animations_enabled, "Анимации переходов");
            ui.add_space(12.0);
            ui.label(egui::RichText::new("Цвет акцента").strong().color(crate::visual::Palette::TEXT));
            ui.horizontal_wrapped(|ui| {
                for (index, label) in [
                    (0_u8, "Синий"),
                    (1_u8, "Бирюзовый"),
                    (2_u8, "Фиолетовый"),
                    (3_u8, "Янтарный"),
                ] {
                    let color = crate::visual::accent_color(index);
                    let selected = config.accent_index == index;
                    let response = ui.add(
                        egui::Button::new(
                            egui::RichText::new(format!("● {label}"))
                                .color(if selected { color } else { crate::visual::Palette::TEXT }),
                        )
                        .fill(if selected { color.linear_multiply(0.18) } else { crate::visual::Palette::SURFACE_RAISED })
                        .stroke(egui::Stroke::new(
                            if selected { 2.0 } else { 1.0 },
                            if selected { color } else { crate::visual::Palette::BORDER },
                        ))
                        .corner_radius(egui::CornerRadius::same(9)),
                    );
                    if response.clicked() {
                        config.accent_index = index;
                    }
                }
            });
            ui.label(
                egui::RichText::new("Цвет применяется к выделению, ссылкам, активным элементам и навигации.")
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::MUTED),
            );
            ui.label(
                egui::RichText::new("Отключение убирает анимированное появление страниц и уменьшает лишние перерисовки.")
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::MUTED),
            );
        });
        ui.add_space(10.0);
        crate::visual::card().show(ui, |ui| {
            kicker(ui, "SYSTEM MONITORING");
            ui.add_space(8.0);
            ui.label(format!("Интервал обновления CPU и RAM: {} сек.", config.telemetry_interval_secs));
            ui.add(
                egui::Slider::new(&mut config.telemetry_interval_secs, 1..=5)
                    .step_by(1.0)
                    .show_value(false),
            );
            ui.label(
                egui::RichText::new("Меньший интервал обновляет показатели чаще; больший снижает частоту опроса системных счётчиков.")
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::MUTED),
            );
        });

        if config != original_config {
            config.risk_acknowledged = self.risk_acknowledged;
            match persistence::save_config(&config) {
                Ok(()) => {
                    self.monitor.set_refresh_interval(config.telemetry_interval_secs);
                    crate::visual::apply_accent(ui.ctx(), config.accent_index);
                    self.app_config = config;
                    self.notice = "Настройки приложения сохранены.".into();
                }
                Err(error) => {
                    self.notice = format!("Не удалось сохранить настройки: {error}");
                }
            }
        }

        ui.add_space(10.0);
        crate::visual::card_accent().show(ui, |ui| {
            kicker(ui, "SOFTWARE UPDATE");
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("HertzTune {}", env!("CARGO_PKG_VERSION"))).size(17.0).strong());
                if ui.add_enabled(!self.update_running, egui::Button::new("ПРОВЕРИТЬ И ОБНОВИТЬ")).clicked() {
                    self.update_running = true;
                    self.update_status = "Проверка релиза и подготовка тихого обновления…".into();
                    let sender = self.update_sender.clone();
                    std::thread::spawn(move || {
                        let result = crate::updater::install_latest()
                            .unwrap_or_else(crate::updater::UpdateResult::Status);
                        let _ = sender.send(result);
                    });
                }
            });
            ui.label(egui::RichText::new(&self.update_status).size(crate::visual::t::BODY).color(crate::visual::Palette::MUTED));
            ui.label("Установленная версия переустанавливается через Inno Setup без окон; portable-версия обновляет только EXE. После установки HertzTune запускается автоматически.");
        });
        ui.add_space(10.0);
        crate::visual::card().show(ui, |ui| {
            kicker(ui, "FIRST-RUN AGREEMENT");
            ui.label("Согласие с условиями первого запуска сохранено.");
            if ui.button("Показать предупреждение снова").clicked() {
                self.risk_acknowledged = false;
                self.risk_checked = false;
                self.navigate(Page::Home);
                let mut config = self.app_config.clone();
                config.risk_acknowledged = false;
                match persistence::save_config(&config) {
                    Ok(()) => self.app_config = config,
                    Err(error) => self.notice = format!("Не удалось сохранить настройку: {error}"),
                }
            }
        });
        ui.add_space(10.0);
        crate::visual::card().show(ui, |ui| {
            kicker(ui, "ABOUT");
            ui.hyperlink_to("Исходный код", "https://github.com/reikidod/HertzTune");
            ui.hyperlink_to("Все релизы", "https://github.com/reikidod/HertzTune/releases");
        });
    }

    fn ram_assistant(&mut self, ui: &mut egui::Ui) {
        crate::visual::page_header(
            ui,
            "03 / LIVE MEMORY ASSISTANT",
            "Оптимизация оперативной памяти",
            "Контролируйте приложения, мягко закрывайте их и при необходимости вручную завершайте зависшие процессы.",
        );
        ui.add_space(14.0);

        let used_mb = self.ram.used_memory_mb();
        let total_mb = self.ram.total_memory_mb();
        let available_mb = self.ram.available_memory_mb();
        let usage = self.ram.memory_fraction();
        let usage_percent = (usage * 100.0).round() as u32;
        ui.columns(3, |columns| {
            crate::visual::card().show(&mut columns[0], |ui| {
                crate::visual::eyebrow(ui, "ЗАНЯТО ОЗУ");
                ui.add_space(7.0);
                ui.label(egui::RichText::new(format!("{:.1} ГБ", used_mb as f64 / 1024.0)).size(crate::visual::t::TITLE).strong().color(crate::visual::Palette::TEXT));
                ui.label(egui::RichText::new(format!("{usage_percent}% от общего объёма")).size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
                crate::visual::HertzRender::meter(ui, usage, crate::visual::Palette::BLUE, 8.0);
            });
            crate::visual::card().show(&mut columns[1], |ui| {
                crate::visual::eyebrow(ui, "ДОСТУПНО");
                ui.add_space(7.0);
                ui.label(egui::RichText::new(format!("{:.1} ГБ", available_mb as f64 / 1024.0)).size(crate::visual::t::TITLE).strong().color(crate::visual::Palette::SUCCESS));
                ui.label(egui::RichText::new("Физическая память, доступная Windows").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
            });
            crate::visual::card().show(&mut columns[2], |ui| {
                crate::visual::eyebrow(ui, "ВСЕГО УСТАНОВЛЕНО");
                ui.add_space(7.0);
                ui.label(egui::RichText::new(format!("{:.1} ГБ", total_mb as f64 / 1024.0)).size(crate::visual::t::TITLE).strong().color(crate::visual::Palette::TEXT));
                ui.label(egui::RichText::new(format!("{} приложений с открытыми окнами", self.ram.processes().len())).size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
            });
        });

        ui.add_space(12.0);
        let mut config = self.ram.config().clone();
        let original_config = config.clone();
        crate::visual::card_accent().show(ui, |ui| {
            ui.horizontal(|ui| {
                crate::visual::eyebrow(ui, "ПРАВИЛА ПОМОЩНИКА");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::visual::button_ghost(ui, "СКАНИРОВАТЬ СЕЙЧАС").clicked() {
                        self.ram.refresh_now();
                    }
                });
            });
            ui.add_space(7.0);
            ui.checkbox(
                &mut config.auto_close_enabled,
                "Автоматически просить закрыть выбранные приложения при нехватке памяти",
            );
            ui.label(egui::RichText::new("Автоматический режим отправляет только WM_CLOSE и никогда не завершает процесс принудительно.").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
            ui.add_space(7.0);
            ui.checkbox(
                &mut config.force_terminate_enabled,
                "Разрешить ручное принудительное завершение обычных приложений",
            );
            ui.colored_label(
                crate::visual::Palette::WARNING,
                "Опасная операция доступна только вручную, после отдельного подтверждения. Несохранённые данные могут быть потеряны.",
            );
            ui.add_space(10.0);
            ui.columns(3, |columns| {
                columns[0].vertical(|ui| {
                    ui.label(egui::RichText::new(format!("Неактивность: {} мин", config.idle_minutes)).size(crate::visual::t::LABEL).strong().color(crate::visual::Palette::TEXT));
                    ui.add(egui::Slider::new(&mut config.idle_minutes, 5..=240).step_by(5.0).show_value(false));
                    ui.label(egui::RichText::new("Сколько приложение должно быть вне фокуса").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
                });
                columns[1].vertical(|ui| {
                    ui.label(egui::RichText::new(format!("Порог памяти: {}%", config.memory_pressure_percent)).size(crate::visual::t::LABEL).strong().color(crate::visual::Palette::TEXT));
                    ui.add(egui::Slider::new(&mut config.memory_pressure_percent, 60..=95).show_value(false));
                    ui.label(egui::RichText::new("Автодействие только при высокой загрузке RAM").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
                });
                columns[2].vertical(|ui| {
                    ui.label(egui::RichText::new(format!("Минимум на приложение: {} МБ", config.min_memory_mb)).size(crate::visual::t::LABEL).strong().color(crate::visual::Palette::TEXT));
                    ui.add(egui::Slider::new(&mut config.min_memory_mb, 100..=4096).step_by(50.0).show_value(false));
                    ui.label(egui::RichText::new("Маленькие приложения не будут кандидатом").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
                });
            });
        });
        if config != original_config {
            self.ram.set_config(config);
            self.save_ram_config();
        }

        ui.add_space(12.0);
        crate::visual::card().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Опросник запущенных приложений").size(crate::visual::t::TITLE).strong().color(crate::visual::Palette::TEXT));
                    ui.label(egui::RichText::new("Отметьте, что нужно всегда оставлять открытым. По умолчанию все приложения защищены от автоматического закрытия.").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let force_enabled = self.ram.config().force_terminate_enabled;
                    crate::visual::status_pill(
                        ui,
                        if force_enabled { "РУЧНОЕ ЗАВЕРШЕНИЕ ВКЛЮЧЕНО" } else { "ТОЛЬКО WM_CLOSE" },
                        if force_enabled { crate::visual::Palette::WARNING } else { crate::visual::Palette::SUCCESS },
                    );
                });
            });
            ui.add_space(8.0);
            ui.colored_label(crate::visual::Palette::WARNING, "Важно: фоновая загрузка, музыка, рендер или синхронизация могут продолжаться даже без активного окна. Оставляйте такие приложения защищёнными.");
            ui.label(egui::RichText::new("Время простоя отсчитывается с момента первого обнаружения приложения HertzTune. Автоматический режим всегда использует только WM_CLOSE. Принудительное завершение возможно только вручную, после отдельного подтверждения; системные процессы защищены.").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
            ui.add_space(9.0);

            let processes = self.ram.processes().to_vec();
            if processes.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(22.0);
                    ui.label(egui::RichText::new("Открытые приложения не обнаружены").size(crate::visual::t::BODY).strong().color(crate::visual::Palette::TEXT));
                    ui.label(egui::RichText::new("Откройте нужные программы и нажмите «Сканировать сейчас».").size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
                    ui.add_space(22.0);
                });
            } else {
                for process in processes {
                    let protected = process.protected || self.ram.is_protected(&process.name);
                    let mut keep = self.ram.is_kept(&process.name);
                    let force_terminate_enabled = self.ram.config().force_terminate_enabled;
                    egui::Frame::new()
                        .fill(crate::visual::Palette::SURFACE_RAISED)
                        .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))
                        .corner_radius(egui::CornerRadius::same(9))
                        .inner_margin(egui::Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(&process.name)
                                                .size(crate::visual::t::BODY)
                                                .strong()
                                                .color(crate::visual::Palette::TEXT),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "PID {} · {} мин без фокуса",
                                                process.pid,
                                                process.idle_seconds / 60
                                            ))
                                            .size(crate::visual::t::CAPTION)
                                            .color(crate::visual::Palette::MUTED),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(format!("{:.0} МБ", process.memory_mb))
                                                    .size(crate::visual::t::LABEL)
                                                    .strong()
                                                    .color(crate::visual::Palette::BLUE),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!("CPU {:.1}%", process.cpu_usage))
                                                    .size(crate::visual::t::CAPTION)
                                                    .color(crate::visual::Palette::MUTED),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    let keep_response = ui.add_enabled(
                                        !protected,
                                        egui::Checkbox::new(&mut keep, "Оставить открытым"),
                                    );
                                    if keep_response.changed() {
                                        self.ram.set_process_kept(&process.name, keep);
                                        self.save_ram_config();
                                    }
                                    if protected {
                                        crate::visual::status_pill(
                                            ui,
                                            "ЗАЩИЩЕНО",
                                            crate::visual::Palette::SUCCESS,
                                        );
                                    } else if process.close_requested {
                                        crate::visual::status_pill(
                                            ui,
                                            "ЗАПРОС ОТПРАВЛЕН",
                                            crate::visual::Palette::WARNING,
                                        );
                                    } else if self.ram.is_selected_for_close(&process.name) {
                                        crate::visual::status_pill(
                                            ui,
                                            "В СПИСКЕ АВТОЗАКРЫТИЯ",
                                            crate::visual::Palette::BLUE,
                                        );
                                    }
                                    if process.is_foreground {
                                        crate::visual::status_pill(
                                            ui,
                                            "В ФОКУСЕ",
                                            crate::visual::Palette::CYAN,
                                        );
                                    }
                                    if ui
                                        .add_enabled(
                                            !protected && !process.close_requested && !process.is_foreground,
                                            egui::Button::new("Закрыть"),
                                        )
                                        .on_hover_text("Отправляет стандартный запрос WM_CLOSE; приложение само решает, как завершиться.")
                                        .clicked()
                                    {
                                        self.notice = match self.ram.request_close_now(process.pid) {
                                            Ok(()) => format!(
                                                "Приложению {} отправлен мягкий запрос на закрытие.",
                                                process.name
                                            ),
                                            Err(error) => format!("Не удалось отправить запрос: {error}"),
                                        };
                                    }
                                    if force_terminate_enabled
                                        && !protected
                                        && !process.is_foreground
                                        && ui
                                            .button("Завершить принудительно")
                                            .on_hover_text("Без сохранения состояния приложения. Требует отдельного подтверждения.")
                                            .clicked()
                                    {
                                        self.confirm_id = Some(format!("terminate:{}", process.pid));
                                    }
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            }
        });

        ui.add_space(10.0);
        crate::visual::card().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Последнее действие").size(crate::visual::t::LABEL).strong().color(crate::visual::Palette::TEXT));
                ui.label(egui::RichText::new(self.ram.last_action()).size(crate::visual::t::CAPTION).color(crate::visual::Palette::MUTED));
            });
        });
    }

    fn maintenance(&mut self, ui: &mut egui::Ui) {
        crate::visual::page_header(
            ui,
            "04 / SYSTEM MAINTENANCE",
            "Обслуживание системы",
            "Перенесённые инструменты WinOptimizer: очистка временных файлов, автозагрузка и точка восстановления.",
        );
        ui.add_space(14.0);

        let preview = self.cleanup_preview;
        ui.columns(2, |columns| {
            crate::visual::card_accent().show(&mut columns[0], |ui| {
                kicker(ui, "ОЧИСТКА ВРЕМЕННЫХ ФАЙЛОВ");
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(
                        preview.map(|report| report.size_label()).unwrap_or_else(|| "—".into()),
                    )
                    .size(crate::visual::t::TITLE)
                    .strong()
                    .color(crate::visual::Palette::BLUE),
                );
                if let Some(report) = preview {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} файлов доступно · {} пропущено",
                            report.files, report.skipped
                        ))
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                    );
                } else {
                    ui.label(
                        egui::RichText::new("Сначала выполните безопасное сканирование.")
                            .size(crate::visual::t::CAPTION)
                            .color(crate::visual::Palette::MUTED),
                    );
                }
                ui.add_space(7.0);
                ui.label(
                    egui::RichText::new("Сканируются пользовательский Temp и Windows Temp. Удаляются только файлы старше 24 часов; ссылки и занятые файлы пропускаются.")
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::SUBTLE),
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if crate::visual::button_ghost(ui, "СКАНИРОВАТЬ").clicked()
                        && self.cleanup_task.is_none()
                    {
                        self.cleanup_task = Some(self.temp_cleaner.spawn_scan());
                        self.cleanup_task_is_delete = false;
                    }
                    let can_clean = preview.map(|report| report.files > 0).unwrap_or(false);
                    if ui
                        .add_enabled(can_clean, egui::Button::new("ОЧИСТИТЬ"))
                        .clicked()
                    {
                        self.confirm_id = Some("cleanup-temp".into());
                    }
                });
            });

            crate::visual::card().show(&mut columns[1], |ui| {
                kicker(ui, "ЗАЩИТА СИСТЕМЫ");
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Точка восстановления Windows")
                        .size(crate::visual::t::TITLE)
                        .strong()
                        .color(crate::visual::Palette::TEXT),
                );
                ui.label(
                    egui::RichText::new("Создаёт контрольную точку перед крупными изменениями. Сама функция Windows должна быть включена для системного диска.")
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::MUTED),
                );
                ui.add_space(13.0);
                crate::visual::status_pill(
                    ui,
                    "ТРЕБУЕТ ПРАВ АДМИНИСТРАТОРА",
                    crate::visual::Palette::WARNING,
                );
                ui.add_space(12.0);
                if crate::visual::button_primary(ui, "СОЗДАТЬ ТОЧКУ ВОССТАНОВЛЕНИЯ").clicked() {
                    self.confirm_id = Some("restore-point".into());
                }
            });
        });

        ui.add_space(12.0);
        crate::visual::card().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Менеджер автозагрузки")
                            .size(crate::visual::t::TITLE)
                            .strong()
                            .color(crate::visual::Palette::TEXT),
                    );
                    ui.label(
                        egui::RichText::new("Включайте и отключайте приложения без удаления их записей Run. Состояние хранится в StartupApproved, как в диспетчере задач Windows.")
                            .size(crate::visual::t::CAPTION)
                            .color(crate::visual::Palette::MUTED),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::visual::button_ghost(ui, "ОБНОВИТЬ СПИСОК").clicked() {
                        self.refresh_startup();
                    }
                });
            });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(&self.startup_notice)
                    .size(crate::visual::t::CAPTION)
                    .color(crate::visual::Palette::SUBTLE),
            );
            if !self.maintenance_notice.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&self.maintenance_notice)
                        .size(crate::visual::t::CAPTION)
                        .color(crate::visual::Palette::BLUE),
                );
            }
            ui.add_space(10.0);

            let entries = self.startup_entries.clone();
            if entries.is_empty() {
                ui.label(
                    egui::RichText::new("Список пуст или ещё не загружен. Нажмите «Обновить список».")
                        .size(crate::visual::t::BODY)
                        .color(crate::visual::Palette::MUTED),
                );
            } else {
                for entry in entries {
                    let mut enabled = entry.enabled;
                    let mut changed = false;
                    egui::Frame::new()
                        .fill(crate::visual::Palette::SURFACE_RAISED)
                        .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))
                        .corner_radius(egui::CornerRadius::same(9))
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                changed = ui.checkbox(&mut enabled, "").changed();
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(&entry.name)
                                            .size(crate::visual::t::BODY)
                                            .strong()
                                            .color(crate::visual::Palette::TEXT),
                                    );
                                    ui.label(
                                        egui::RichText::new(&entry.command)
                                            .size(crate::visual::t::CAPTION)
                                            .color(crate::visual::Palette::MUTED),
                                    )
                                    .on_hover_text(&entry.command);
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    crate::visual::status_pill(
                                        ui,
                                        entry.scope.label(),
                                        crate::visual::Palette::SUBTLE,
                                    );
                                });
                            });
                        });
                    if changed && !self.startup_pending {
                        let sender = self.startup_sender.clone();
                        let entry_for_worker = entry.clone();
                        let detail = format!(
                            "{}: автозагрузка {} ({})",
                            entry.name,
                            if enabled { "включена" } else { "отключена" },
                            entry.scope.label()
                        );
                        match std::thread::Builder::new()
                            .name("hertztune-startup-change".into())
                            .spawn(move || {
                                let result = crate::maintenance::set_startup_item_enabled(
                                    &entry_for_worker,
                                    enabled,
                                )
                                .and_then(|()| {
                                    crate::maintenance::scan_startup_inventory().map(|inventory| {
                                        let mut entries = inventory.registry;
                                        entries.extend(inventory.folders.into_iter().map(|folder| {
                                            crate::maintenance::StartupEntry {
                                                scope: folder.scope,
                                                name: folder.name,
                                                command: folder.path.to_string_lossy().into_owned(),
                                                enabled: folder.enabled,
                                            }
                                        }));
                                        entries
                                    })
                                });
                                let completion = StartupCompletion {
                                    history_detail: result.as_ref().ok().map(|_| detail),
                                    entries: result,
                                };
                                let _ = sender.send(completion);
                            })
                        {
                            Ok(_) => self.startup_pending = true,
                            Err(error) => {
                                self.maintenance_notice = format!("Не удалось изменить автозагрузку: {error}");
                            }
                        }
                    }
                    ui.add_space(5.0);
                }
            }
        });
    }

    fn history(&mut self, ui: &mut egui::Ui) {
        crate::visual::page_header(
            ui,
            "05 / ACTIVITY LOG",
            "Журнал операций",
            "Хронология применений и откатов с результатом каждой операции.",
        );
        ui.add_space(14.0);
        let history_result = match &self.history_error {
            Some(error) => Err(error.clone()),
            None => Ok(self.history_entries.clone()),
        };
        match history_result {
            Ok(items) if items.is_empty() => {
                crate::visual::card().show(ui, |ui| {
                    let available = ui.available_size();
                    ui.allocate_ui_with_layout(
                        egui::vec2(available.x, available.y.max(340.0)),
                        egui::Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new("◷")
                                        .size(38.0)
                                        .color(crate::visual::Palette::BLUE),
                                );
                                ui.add_space(12.0);
                                ui.label(
                                    egui::RichText::new("История пока пуста")
                                        .size(crate::visual::t::TITLE)
                                        .strong()
                                        .color(crate::visual::Palette::TEXT),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "После применения или отката твиков события появятся здесь.",
                                    )
                                    .size(crate::visual::t::BODY)
                                    .color(crate::visual::Palette::MUTED),
                                );
                            });
                        },
                    );
                });
            }
            Ok(items) => {
                egui::Frame::new()
                    .fill(crate::visual::Palette::SURFACE_RAISED)
                    .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("СОБЫТИЕ")
                                    .size(crate::visual::t::KICKER)
                                    .strong()
                                    .color(crate::visual::Palette::MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{} ЗАПИСЕЙ", items.len()))
                                            .size(crate::visual::t::KICKER)
                                            .strong()
                                            .color(crate::visual::Palette::BLUE),
                                    );
                                },
                            );
                        });
                    });
                ui.add_space(3.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (index, item) in items.iter().rev().take(200).enumerate() {
                            let fill = if index % 2 == 0 {
                                crate::visual::Palette::SURFACE
                            } else {
                                crate::visual::Palette::CANVAS
                            };
                            egui::Frame::new()
                                .fill(fill)
                                .stroke(egui::Stroke::new(0.5_f32, crate::visual::Palette::BORDER))
                                .inner_margin(egui::Margin::symmetric(12, 9))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(105.0, 38.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                let (label, color) = if item.action == "apply" {
                                                    ("ПРИМЕНЕНИЕ", crate::visual::Palette::BLUE)
                                                } else {
                                                    ("ОТКАТ", crate::visual::Palette::SUCCESS)
                                                };
                                                ui.label(
                                                    egui::RichText::new(label)
                                                        .size(crate::visual::t::KICKER)
                                                        .strong()
                                                        .color(color),
                                                );
                                                ui.label(
                                                    egui::RichText::new(&item.timestamp)
                                                        .size(crate::visual::t::KICKER)
                                                        .color(crate::visual::Palette::MUTED),
                                                );
                                            },
                                        );
                                        ui.separator();
                                        ui.vertical(|ui| {
                                            ui.label(
                                                egui::RichText::new(&item.tweak_id)
                                                    .size(crate::visual::t::BODY)
                                                    .strong()
                                                    .color(crate::visual::Palette::TEXT),
                                            );
                                            ui.label(
                                                egui::RichText::new(&item.detail)
                                                    .size(crate::visual::t::CAPTION)
                                                    .color(crate::visual::Palette::MUTED),
                                            );
                                        });
                                    });
                                });
                            ui.add_space(2.0);
                        }
                    });
            }
            Err(error) => {
                crate::visual::card().show(ui, |ui| {
                    ui.colored_label(
                        crate::visual::Palette::DANGER,
                        format!("Не удалось прочитать журнал: {error}"),
                    );
                });
            }
        }
    }
}

impl eframe::App for HertzTuneApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        crate::visual::HertzRender::paint_canvas(ctx);
        let mut style = (*ctx.style()).clone();
        let (item_spacing, button_padding) = if self.app_config.compact_mode {
            (egui::vec2(8.0, 6.0), egui::vec2(10.0, 7.0))
        } else {
            (egui::vec2(10.0, 9.0), egui::vec2(13.0, 9.0))
        };
        if style.spacing.item_spacing != item_spacing
            || style.spacing.button_padding != button_padding
        {
            style.spacing.item_spacing = item_spacing;
            style.spacing.button_padding = button_padding;
            ctx.set_style(style);
        }
        let minimized = ctx.input(|input| input.viewport().minimized.unwrap_or(false));
        if !minimized && self.monitor.refresh_if_due() {
            // One clock refreshes CPU, RAM and process snapshots from the same System instance.
            self.ram.refresh_now();
        }

        match self.measurement_receiver.try_recv() {
            Ok(Ok(session)) => {
                self.measurement_pending = false;
                self.measurement_notice = format!("Измерение «{}» сохранено.", session.label);
                self.measurement_sessions.push(session);
                if self.measurement_sessions.len() > 100 {
                    let excess = self.measurement_sessions.len() - 100;
                    self.measurement_sessions.drain(0..excess);
                }
                self.measurement_label = "После изменения".into();
            }
            Ok(Err(error)) => {
                self.measurement_pending = false;
                self.measurement_notice = format!("Ошибка измерения: {error}");
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.measurement_pending = false;
                self.measurement_notice = "Поток измерений завершился неожиданно.".into();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }

        match self.hardware_receiver.try_recv() {
            Ok(snapshot) => {
                self.hardware_snapshot = Some(snapshot);
                self.hardware_pending = false;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.hardware_pending = false;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }

        match self.status_receiver.try_recv() {
            Ok(statuses) => {
                self.tweak_status = statuses;
                self.status_pending = false;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.status_pending = false;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        if !self.status_pending
            && self.status_refreshed_at.elapsed() >= std::time::Duration::from_secs(2)
        {
            self.refresh_tweak_status();
        }

        match self.operation_receiver.try_recv() {
            Ok(completion) => {
                self.operation_pending = false;
                let needs_elevation =
                    matches!(&completion.result, Err(engine::TweakError::NeedsElevation));
                self.notice = match completion.result {
                    Ok(()) => "Операция выполнена.".into(),
                    Err(engine::TweakError::HistoryAfterApply(error)) => {
                        format!("Настройка применена, но история не записана: {error}")
                    }
                    Err(error) => format!("Операция не выполнена: {error}"),
                };
                if needs_elevation {
                    let arguments = vec![
                        "--hertztune-confirm".to_string(),
                        completion.action.clone(),
                        completion.id.clone(),
                    ];
                    match crate::system_info::restart_as_administrator_with_args(&arguments) {
                        Ok(()) => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            return;
                        }
                        Err(error) => {
                            self.notice = format!("Не удалось запросить повышение прав: {error}");
                        }
                    }
                }
                match completion.history {
                    Ok(entries) => {
                        self.history_entries = Arc::new(entries);
                        self.history_error = None;
                    }
                    Err(error) => self.history_error = Some(error),
                }
                tracing::info!(
                    operation = %completion.action,
                    tweak_id = %completion.id,
                    "registry operation completed"
                );
                self.refresh_tweak_status();
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.operation_pending = false;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }

        match self.restore_receiver.try_recv() {
            Ok(result) => {
                self.restore_pending = false;
                match result {
                    Ok(detail) => {
                        self.maintenance_notice = detail.clone();
                        self.record_history("restore-point", &detail);
                    }
                    Err(error) if error.starts_with("NeedsElevation:") => {
                        let arguments = vec![
                            "--hertztune-confirm".to_string(),
                            "restore-point".to_string(),
                            "confirm".to_string(),
                        ];
                        match crate::system_info::restart_as_administrator_with_args(&arguments) {
                            Ok(()) => {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                return;
                            }
                            Err(elevation_error) => {
                                self.maintenance_notice = format!(
                                    "Не удалось запросить повышение прав: {elevation_error}. {error}"
                                );
                            }
                        }
                    }
                    Err(error) => self.maintenance_notice = error,
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.restore_pending = false;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }

        match self.startup_receiver.try_recv() {
            Ok(completion) => {
                self.startup_pending = false;
                match completion.entries {
                    Ok(entries) => {
                        self.startup_entries = entries;
                        self.startup_notice = format!(
                            "Найдено записей автозагрузки: {}.",
                            self.startup_entries.len()
                        );
                    }
                    Err(error) => {
                        self.startup_notice = error;
                    }
                }
                if let Some(detail) = completion.history_detail {
                    self.maintenance_notice = detail.clone();
                    self.record_history("startup-change", &detail);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.startup_pending = false;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }

        let completed_cleanup = self.cleanup_task.as_ref().and_then(|task| {
            let progress = task.progress();
            tracing::trace!(
                scanned = progress.scanned,
                deleted = progress.deleted,
                skipped = progress.skipped,
                cancelled = progress.cancelled,
                "Temp operation progress"
            );
            task.try_result()
        });
        if let Some(result) = completed_cleanup {
            self.cleanup_task = None;
            match result {
                Ok(report) => {
                    self.cleanup_preview = Some(report);
                    if self.cleanup_task_is_delete {
                        let detail = format!(
                            "Очистка Temp: удалено {} файлов, пропущено {}, ошибок {}, освобождено {}.",
                            report.files,
                            report.skipped,
                            report.errors,
                            report.size_label()
                        );
                        self.maintenance_notice = detail.clone();
                        self.record_history("temp-cleanup", &detail);
                    }
                }
                Err(error) => {
                    self.maintenance_notice = format!("Операция Temp завершилась с ошибкой: {error}");
                }
            }
        }
        if let Ok(message) = self.update_receiver.try_recv() {
            match message {
                crate::updater::UpdateResult::Status(message) => {
                    self.update_status = message;
                    self.update_running = false;
                }
                crate::updater::UpdateResult::Restarting(message) => {
                    self.update_status = message;
                    self.update_running = false;
                    // Внешний помощник дождётся завершения этого процесса и выполнит обновление.
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }
        ctx.request_repaint_after(if minimized {
            std::time::Duration::from_secs(5)
        } else {
            std::time::Duration::from_secs(1)
        });
        if self.risk_acknowledged {
            let compact_layout = ctx.screen_rect().width() < 980.0;
            egui::TopBottomPanel::top("hertztune_topbar")
                .exact_height(62.0)
                .frame(
                    egui::Frame::new()
                        .fill(crate::visual::Palette::SIDEBAR)
                        .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))
                        .inner_margin(egui::Margin::symmetric(if compact_layout { 14 } else { 24 }, 8)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.vertical(|ui| {
                            let (section, title, description) = match self.page {
                                Page::Home => ("РАБОЧАЯ ОБЛАСТЬ", "Обзор системы", "Состояние компьютера и быстрые действия"),
                                Page::Tweaks => ("ОПТИМИЗАЦИЯ", "Настройки Windows", "Управление параметрами и их состоянием"),
                                Page::Ram => ("ПАМЯТЬ", "Помощник ОЗУ", "Мониторинг и управление приложениями"),
                                Page::Hardware => ("МОНИТОРИНГ", "Оборудование", "Характеристики и текущая нагрузка"),
                                Page::Maintenance => ("ОБСЛУЖИВАНИЕ", "Инструменты системы", "Очистка и управление автозагрузкой"),
                                Page::History => ("ПРИЛОЖЕНИЕ", "История операций", "Последние действия и изменения"),
                                Page::Settings => ("ПРИЛОЖЕНИЕ", "Настройки HertzTune", "Внешний вид и поведение приложения"),
                            };
                            ui.label(
                                egui::RichText::new(section)
                                    .size(crate::visual::t::KICKER)
                                    .strong()
                                    .color(crate::visual::Palette::CYAN),
                            );
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(title)
                                        .size(18.0)
                                        .strong()
                                        .color(crate::visual::Palette::TEXT),
                                );
                                if !compact_layout {
                                    ui.label(
                                        egui::RichText::new(description)
                                            .size(crate::visual::t::CAPTION)
                                            .color(crate::visual::Palette::SUBTLE),
                                    );
                                }
                            });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            crate::visual::status_pill(
                                ui,
                                "ЛОКАЛЬНЫЙ РЕЖИМ",
                                crate::visual::Palette::SUCCESS,
                            );
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                    .size(crate::visual::t::CAPTION)
                                    .color(crate::visual::Palette::SUBTLE),
                            );
                        });
                    });
                });
            // Навигация остаётся в боковой панели, ширина подстраивается под окно.
            egui::TopBottomPanel::bottom("hertztune_status")
                .frame(
                    egui::Frame::new()
                        .fill(crate::visual::Palette::SURFACE)
                        .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))
                        .inner_margin(egui::Margin::symmetric(18, 7)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "HERTZTUNE  v{}",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .size(crate::visual::t::KICKER)
                            .strong()
                            .color(crate::visual::Palette::BLUE),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("CPU  {}", self.monitor.cpu_label()))
                                .size(crate::visual::t::KICKER)
                                .color(crate::visual::Palette::MUTED),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("RAM  {}", self.monitor.memory_label()))
                                .size(crate::visual::t::KICKER)
                                .color(crate::visual::Palette::MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new("WINDOWS  ·  LOCAL")
                                    .size(crate::visual::t::KICKER)
                                    .color(crate::visual::Palette::MUTED),
                            );
                        });
                    });
                });
            egui::SidePanel::left("hertztune_sidebar")
                .exact_width(if ctx.screen_rect().width() < 980.0 { 188.0 } else { 232.0 })
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(crate::visual::Palette::SIDEBAR)
                        .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))
                        .inner_margin(egui::Margin::same(14)),
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.add_space(5.0);
                        ui.horizontal(|ui| {
                            if let Some(logo) = &self.logo {
                                ui.add(egui::Image::new((logo.id(), egui::vec2(38.0, 38.0))));
                            }
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("HertzTune")
                                        .size(19.0)
                                        .strong()
                                        .color(crate::visual::Palette::TEXT),
                                );
                                ui.label(
                                    egui::RichText::new("SYSTEM CONTROL")
                                        .size(9.0)
                                        .strong()
                                        .color(crate::visual::Palette::CYAN),
                                );
                            });
                        });
                        ui.add_space(22.0);
                        crate::visual::eyebrow(ui, "РАБОЧАЯ ОБЛАСТЬ");
                        ui.add_space(8.0);
                        if crate::visual::HertzRender::top_tab_item(ui, "grid", "Обзор", self.page == Page::Home) {
                            self.navigate(Page::Home);
                        }
                        if crate::visual::HertzRender::top_tab_item(ui, "sliders", "Оптимизация", self.page == Page::Tweaks) {
                            self.navigate(Page::Tweaks);
                        }
                        if crate::visual::HertzRender::top_tab_item(ui, "ram", "ОЗУ", self.page == Page::Ram) {
                            self.navigate(Page::Ram);
                        }
                        if crate::visual::HertzRender::top_tab_item(ui, "cpu", "Оборудование", self.page == Page::Hardware) {
                            self.navigate(Page::Hardware);
                        }
                        if crate::visual::HertzRender::top_tab_item(ui, "wrench", "Обслуживание", self.page == Page::Maintenance) {
                            self.navigate(Page::Maintenance);
                        }
                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(8.0);
                        crate::visual::eyebrow(ui, "ПРИЛОЖЕНИЕ");
                        ui.add_space(8.0);
                        if crate::visual::HertzRender::top_tab_item(ui, "history", "Журнал", self.page == Page::History) {
                            self.navigate(Page::History);
                        }
                        if crate::visual::HertzRender::top_tab_item(ui, "settings", "Настройки", self.page == Page::Settings) {
                            self.navigate(Page::Settings);
                        }
                        ui.add_space(12.0);
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                            crate::visual::card().show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("●")
                                            .color(crate::visual::Palette::SUCCESS)
                                            .size(10.0),
                                    );
                                    ui.label(
                                        egui::RichText::new("Состояние системы")
                                            .strong()
                                            .color(crate::visual::Palette::TEXT),
                                    );
                                });
                                ui.add_space(8.0);
                                crate::visual::metric(ui, "ПРОЦЕССОР", &self.monitor.cpu_label(), None);
                                ui.add_space(8.0);
                                crate::visual::metric(ui, "ОПЕРАТИВНАЯ ПАМЯТЬ", &self.monitor.memory_label(), None);
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new(format!("Версия {}", env!("CARGO_PKG_VERSION")))
                                        .size(crate::visual::t::KICKER)
                                        .color(crate::visual::Palette::SUBTLE),
                                );
                            });
                        });
                    });
                });
            let transition = if self.app_config.animations_enabled {
                let value = ctx.animate_value_with_time(
                    egui::Id::new(("hertztune-page-transition", self.page_transition_id)),
                    1.0_f32,
                    0.22,
                );
                if value < 0.999 {
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                }
                value
            } else {
                1.0
            };
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(crate::visual::Palette::CANVAS)
                        .inner_margin(egui::Margin::symmetric(if ctx.screen_rect().width() < 980.0 { 14 } else { 24 }, 14)),
                )
                .show(ctx, |ui| {
                    ui.set_opacity(transition.clamp(0.0, 1.0));
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(18.0 + (1.0 - transition) * 14.0);
                            match self.page {
                                Page::Home => self.home(ui),
                                Page::Tweaks => self.tweaks(ui),
                                Page::Ram => self.ram_assistant(ui),
                                Page::Hardware => self.hardware_page(ui),
                                Page::Maintenance => self.maintenance(ui),
                                Page::History => self.history(ui),
                                Page::Settings => self.settings(ui),
                            }
                        });
                });
        } else {
            egui::CentralPanel::default().show(ctx, |ui| self.disclaimer(ui));
        }
        if let Some(request) = self.confirm_id.clone() {
            let mut open = true;
            egui::Window::new("Подтверждение операции")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let mut parts = request.splitn(2, ':');
                    let action = parts.next().unwrap_or("");
                    let id = parts.next().unwrap_or("");

                    match action {
                        "terminate" => {
                            let pid = id.parse::<u32>().ok();
                            let name = pid
                                .and_then(|pid| self.ram.processes().iter().find(|p| p.pid == pid))
                                .map(|p| p.name.as_str())
                                .unwrap_or("неизвестное приложение");
                            ui.label(format!("Принудительно завершить {name}?"));
                            ui.label(format!("PID: {}", id));
                            ui.colored_label(
                                crate::visual::Palette::DANGER,
                                "Приложение не сможет сохранить данные или корректно завершить фоновые операции. Продолжайте только если уверены.",
                            );
                        }
                        "cleanup-temp" => {
                            let report = self.cleanup_preview.unwrap_or_default();
                            ui.label("Удалить найденные временные файлы старше 24 часов?");
                            ui.label(format!(
                                "Файлов: {} · объём: {} · будет пропущено при сканировании: {}",
                                report.files,
                                report.size_label(),
                                report.skipped
                            ));
                            ui.colored_label(
                                crate::visual::Palette::WARNING,
                                "Занятые файлы и ссылки не удаляются. Операцию нельзя отменить.",
                            );
                        }
                        "restore-point" => {
                            ui.label("Создать точку восстановления Windows?");
                            ui.label("Это может занять некоторое время. Операция доступна только при включённой защите системы.");
                        }
                        _ => {
                            if let Some(tweak) = self.catalog.iter().find(|t| t.id == id) {
                                ui.label(format!("Область: {}", tweak.hive.label()));
                                ui.label(format!("Изменение: {}", tweak.description));
                                ui.label(format!(
                                    "Реестр: {}\\{}\\{}",
                                    match tweak.hive {
                                        crate::model::RegistryHive::CurrentUser => "HKCU",
                                        crate::model::RegistryHive::LocalMachine => "HKLM",
                                    },
                                    tweak.key_path,
                                    tweak.value_name
                                ));
                                ui.label(format!(
                                    "Доказательность: {}. {}",
                                    tweak.evidence.label(),
                                    tweak.evidence_note
                                ));
                                if let Some(warning) = tweak.warning {
                                    ui.colored_label(crate::visual::Palette::WARNING, warning);
                                }
                                if tweak.requires_reboot {
                                    ui.colored_label(
                                        crate::visual::Palette::WARNING,
                                        "Для полного применения требуется перезагрузка Windows.",
                                    );
                                }
                                ui.label("Перед записью будет сохранено исходное значение реестра.");
                            }
                        }
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Подтвердить").clicked() {
                            match action {
                                "apply" | "revert" => {
                                    if self.operation_pending {
                                    } else if let Some(tweak) =
                                        self.catalog.iter().find(|tweak| tweak.id == id).cloned()
                                    {
                                        let action_name = action.to_string();
                                        let operation_id = id.to_string();
                                        let sender = self.operation_sender.clone();
                                        let spawn_result = std::thread::Builder::new()
                                            .name("hertztune-registry-operation".into())
                                            .spawn(move || {
                                                let result = if action_name == "apply" {
                                                    engine::apply(&tweak)
                                                } else {
                                                    engine::revert(&tweak)
                                                };
                                                let history = persistence::read_history()
                                                    .map_err(|error| error.to_string());
                                                let _ = sender.send(TweakOperationCompletion {
                                                    id: operation_id,
                                                    action: action_name,
                                                    result,
                                                    history,
                                                });
                                            });
                                        match spawn_result {
                                            Ok(_) => {
                                                self.operation_pending = true;
                                            }
                                            Err(error) => {
                                                self.notice = format!("Не удалось запустить операцию: {error}");
                                            }
                                        }
                                    }
                                }
                                "terminate" => {
                                    if let Ok(pid) = id.parse::<u32>() {
                                        match self.ram.terminate_now(pid) {
                                            Ok(()) => {
                                                let detail = format!("Процесс PID {pid} завершён по подтверждению пользователя.");
                                                self.notice = detail.clone();
                                                self.record_history("process-terminate", &detail);
                                            }
                                            Err(error) => self.notice = format!("Не удалось завершить процесс: {error}"),
                                        }
                                        self.ram.refresh_now();
                                    } else {
                                        self.notice = "Некорректный PID процесса.".into();
                                    }
                                }
                                "cleanup-temp" => {
                                    if self.cleanup_task.is_none() {
                                        self.cleanup_task = Some(self.temp_cleaner.spawn_clean());
                                        self.cleanup_task_is_delete = true;
                                    }
                                }
                                "restore-point" if !self.restore_pending => {
                                        let sender = self.restore_sender.clone();
                                        match std::thread::Builder::new()
                                            .name("hertztune-restore-point".into())
                                            .spawn(move || {
                                                let result = crate::maintenance::create_restore_point()
                                                    .map_err(|error| {
                                                        tracing::warn!(
                                                            error_code = error.code(),
                                                            error = %error,
                                                            "restore point creation failed"
                                                        );
                                                        error.to_string()
                                                    });
                                                let _ = sender.send(result);
                                            })
                                        {
                                            Ok(_) => self.restore_pending = true,
                                            Err(error) => {
                                                self.maintenance_notice = format!("Не удалось запустить создание точки восстановления: {error}");
                                            }
                                        }
                                }
                                _ => {}
                            }
                            self.confirm_id = None;
                        }
                        if ui.button("Отмена").clicked() {
                            self.confirm_id = None;
                        }
                    });
                });
            if !open {
                self.confirm_id = None;
            }
        }
        ctx.request_repaint_after(if minimized {
            std::time::Duration::from_secs(5)
        } else {
            std::time::Duration::from_secs(1)
        });
    }
}

impl Drop for HertzTuneApp {
    fn drop(&mut self) {
        if let Some(task) = &self.cleanup_task {
            task.cancel();
        }
    }
}

fn kicker(ui: &mut egui::Ui, text: &str) {
    crate::visual::eyebrow(ui, text);
}
pub fn configure_theme(ctx: &egui::Context) {
    crate::visual::apply_accent(ctx, 0);
    crate::visual::configure_text_styles(ctx);
}
