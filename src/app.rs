use crate::{engine, model::{self, Category, Tweak}, persistence};
use eframe::egui;
use crate::monitor::SystemMonitor;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Home, Tweaks, History, Settings }

pub struct HertzTuneApp {
    page: Page,
    catalog: Vec<Tweak>,
    selected_category: Option<Category>,
    notice: String,
    confirm_id: Option<String>,
    risk_acknowledged: bool,
    risk_checked: bool,
    monitor: SystemMonitor,
    update_status: String,
    update_running: bool,
    update_receiver: std::sync::mpsc::Receiver<String>,
    update_sender: std::sync::mpsc::Sender<String>,
}

impl HertzTuneApp {
    pub fn new() -> Self {
        let config = persistence::load_config().unwrap_or_default();
        let (update_sender, update_receiver) = std::sync::mpsc::channel();
        Self {
            page: Page::Home,
            catalog: model::catalog(),
            selected_category: None,
            notice: "Готов к работе. Сначала изучите описание каждого параметра.".into(),
            confirm_id: None,
            risk_acknowledged: config.risk_acknowledged,
            risk_checked: false,
            monitor: SystemMonitor::new(),
            update_status: "Ожидает проверки.".into(),
            update_running: false,
            update_receiver,
            update_sender,
        }
    }

    fn disclaimer(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(70.0);
            ui.heading(egui::RichText::new("HERTZTUNE").size(30.0).strong().color(egui::Color32::from_rgb(62,145,255)));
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
                let config = persistence::AppConfig { risk_acknowledged: true };
                match persistence::save_config(&config) {
                    Ok(()) => {
                        self.risk_acknowledged = true;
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

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgb(23, 45, 75))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(47, 105, 174)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("H").size(23.0).strong().color(egui::Color32::WHITE));
                    ui.label(egui::RichText::new("T").size(23.0).strong().color(egui::Color32::from_rgb(62, 145, 255)));
                });
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("HertzTune").size(17.0).strong().color(egui::Color32::from_rgb(241, 243, 246)));
                ui.label(egui::RichText::new("PERFORMANCE TOOLKIT").size(7.5).strong().color(egui::Color32::from_rgb(112, 145, 190)));
            });
        });
        ui.add_space(27.0);
        sidebar_section(ui, "WORKSPACE");
        if sidebar_item(ui, "grid", "Обзор системы", self.page == Page::Home) {
            self.page = Page::Home;
        }
        if sidebar_item(ui, "sliders", "Оптимизация", self.page == Page::Tweaks) {
            self.page = Page::Tweaks;
        }
        ui.add_space(17.0);
        sidebar_section(ui, "ACTIVITY");
        if sidebar_item(ui, "history", "Журнал операций", self.page == Page::History) {
            self.page = Page::History;
        }
        ui.add_space(17.0);
        sidebar_section(ui, "APPLICATION");
        if sidebar_item(ui, "settings", "Настройки", self.page == Page::Settings) {
            self.page = Page::Settings;
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgb(22, 27, 36))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(42, 53, 69)))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("●  LOCAL SESSION").size(8.0).strong().color(egui::Color32::from_rgb(62, 145, 255)));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("Windows 10 / 11 · x64").size(8.0).color(egui::Color32::from_rgb(142, 151, 165)));
                    ui.label(egui::RichText::new(format!("HERTZTUNE · v{}", env!("CARGO_PKG_VERSION"))).size(7.5).strong().color(crate::visual::Palette::MUTED));
                });
        });
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                kicker(ui, "01  /  SYSTEM OVERVIEW");
                ui.add_space(5.0);
                ui.heading(egui::RichText::new("Панель управления").size(27.0).strong().color(crate::visual::Palette::TEXT));
                ui.label(egui::RichText::new("Мониторинг состояния Windows и быстрый доступ к настройкам.").size(11.0).color(crate::visual::Palette::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::Frame::new().fill(crate::visual::Palette::BLUE_SOFT)
                    .stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER_ACCENT))
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(11, 8)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.painter().circle_filled(ui.cursor().left_center() + egui::vec2(4.0, 0.0), 3.0, crate::visual::Palette::BLUE);
                            ui.label(egui::RichText::new("ЛОКАЛЬНАЯ СЕССИЯ").size(8.0).strong().color(crate::visual::Palette::TEXT));
                        });
                    });
            });
        });
        ui.add_space(18.0);

        ui.columns(3, |columns| {
            crate::visual::card_accent().show(&mut columns[0], |ui| {
                ui.set_min_height(156.0);
                kicker(ui, "БЫСТРЫЙ ДОСТУП");
                ui.add_space(11.0);
                ui.label(egui::RichText::new("Настройте систему").size(19.0).strong().color(crate::visual::Palette::TEXT));
                ui.label(egui::RichText::new("Выберите отдельные параметры Windows и применяйте только нужные изменения.").size(10.0).color(crate::visual::Palette::MUTED));
                ui.add_space(13.0);
                if ui.add_sized([ui.available_width(), 37.0], egui::Button::new(egui::RichText::new("ОТКРЫТЬ КАТАЛОГ  →").strong().size(10.0)).fill(crate::visual::Palette::BLUE)).clicked() {
                    self.page = Page::Tweaks;
                }
                ui.add_space(9.0);
                ui.label(egui::RichText::new(format!("{} доступных параметров", self.catalog.len())).size(9.0).color(crate::visual::Palette::MUTED));
            });
            crate::visual::card().show(&mut columns[1], |ui| {
                ui.set_min_height(172.0);
                kicker(ui, "ОПЕРАТИВНАЯ ПАМЯТЬ");
                ui.add_space(11.0);
                ui.label(egui::RichText::new(self.monitor.memory_label()).size(21.0).strong().color(crate::visual::Palette::TEXT));
                ui.add_space(5.0);
                crate::visual::HertzRender::meter(ui, self.monitor.memory_fraction(), crate::visual::Palette::BLUE, 7.0);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("ЗАГРУЗКА CPU").size(8.0).strong().color(crate::visual::Palette::BLUE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(self.monitor.cpu_label()).size(14.0).strong().color(crate::visual::Palette::TEXT));
                    });
                });
                crate::visual::HertzRender::meter(ui, self.monitor.cpu_fraction(), crate::visual::Palette::CYAN, 6.0);
                ui.add_space(5.0);
                ui.label(egui::RichText::new(format!("{} логических потоков", self.monitor.logical_cores())).size(9.0).color(crate::visual::Palette::MUTED));
            });
            crate::visual::card().show(&mut columns[2], |ui| {
                ui.set_min_height(172.0);
                kicker(ui, "РЕЗЕРВИРОВАНИЕ И ОТКАТ");
                ui.add_space(11.0);
                ui.label(egui::RichText::new("Контроль изменений").size(18.0).strong().color(crate::visual::Palette::TEXT));
                ui.label(egui::RichText::new("Исходные значения сохраняются перед поддерживаемыми операциями.").size(10.0).color(crate::visual::Palette::MUTED));
                ui.add_space(14.0);
                if ui.add_sized([ui.available_width(), 35.0], egui::Button::new("ОТКРЫТЬ ЖУРНАЛ  →")).clicked() {
                    self.page = Page::History;
                }
                ui.add_space(7.0);
                ui.label(egui::RichText::new("Доступен откат сохранённых состояний").size(9.0).color(crate::visual::Palette::MUTED));
            });
        });

        ui.add_space(14.0);
        ui.columns(2, |columns| {
            crate::visual::card().show(&mut columns[0], |ui| {
                ui.set_min_height(180.0);
                ui.horizontal(|ui| {
                    kicker(ui, "КАТЕГОРИИ НАСТРОЕК");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(format!("{} В КАТАЛОГЕ", self.catalog.len())).size(8.0).strong().color(crate::visual::Palette::BLUE));
                    });
                });
                ui.add_space(10.0);
                for (title, subtitle, category) in [
                    ("Игры", "Игровой режим и Game DVR", "GAMING"),
                    ("Устройства ввода", "Параметры мыши и ввода", "INPUT"),
                    ("Интерфейс Windows", "Отклик и визуальные эффекты", "WINDOWS"),
                ] {
                    ui.horizontal(|ui| {
                        ui.painter().circle_filled(ui.cursor().left_center() + egui::vec2(5.0, 0.0), 3.0, crate::visual::Palette::BLUE);
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(title).size(11.0).strong().color(crate::visual::Palette::TEXT));
                            ui.label(egui::RichText::new(subtitle).size(9.0).color(crate::visual::Palette::MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(category).size(8.0).color(crate::visual::Palette::MUTED));
                        });
                    });
                    ui.add_space(9.0);
                }
                if ui.button(egui::RichText::new("Все настройки  →").size(10.0).strong().color(crate::visual::Palette::BLUE)).clicked() {
                    self.page = Page::Tweaks;
                }
            });
            crate::visual::card().show(&mut columns[1], |ui| {
                ui.set_min_height(188.0);
                kicker(ui, "СИСТЕМА И ПРОИЗВОДИТЕЛЬНОСТЬ");
                ui.add_space(13.0);
                ui.horizontal(|ui| {
                    for (label, value) in [
                        ("ПРОЦЕССОР", self.monitor.cpu_label()),
                        ("ПАМЯТЬ", self.monitor.memory_label()),
                        ("ПОТОКИ", self.monitor.logical_cores().to_string()),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(label).size(8.0).color(crate::visual::Palette::MUTED));
                            ui.label(egui::RichText::new(value).size(13.0).strong().color(crate::visual::Palette::TEXT));
                        });
                        ui.add_space(9.0);
                        ui.separator();
                        ui.add_space(9.0);
                    }
                });
                ui.add_space(8.0);
                ui.label(egui::RichText::new(self.monitor.os_label()).size(9.0).color(crate::visual::Palette::MUTED));
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("CPU").size(8.0).strong().color(crate::visual::Palette::CYAN));
                    ui.label(egui::RichText::new("RAM").size(8.0).strong().color(crate::visual::Palette::BLUE));
                    ui.label(egui::RichText::new("· история за последнюю минуту").size(8.0).color(crate::visual::Palette::MUTED));
                });
                crate::visual::HertzRender::sparkline(ui, &self.monitor.history(), 58.0);
            });
        });
        ui.add_space(13.0);
        egui::Frame::new().fill(crate::visual::Palette::SURFACE_RAISED).corner_radius(egui::CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("●").size(8.0).color(crate::visual::Palette::BLUE));
                    ui.label(egui::RichText::new(&self.notice).size(9.0).color(crate::visual::Palette::MUTED));
                });
            });
    }

    fn tweaks(&mut self, ui:&mut egui::Ui) {
        kicker(ui,"02 / TUNING CATALOG");
        ui.add_space(7.0);
        ui.heading(egui::RichText::new("Оптимизация Windows").size(29.0).strong().color(egui::Color32::from_rgb(241,243,246)));
        ui.label(egui::RichText::new("Настройки применяются отдельно. Перед записью сохраняется исходное значение.").size(11.0).color(egui::Color32::from_rgb(160,165,174)));
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui|{
            if ui.selectable_label(self.selected_category.is_none(),"ВСЕ").clicked(){self.selected_category=None;}
            for c in [Category::Gaming,Category::Input,Category::Windows,Category::Accessibility]{
                if ui.selectable_label(self.selected_category==Some(c),c.label().to_uppercase()).clicked(){self.selected_category=Some(c);}
            }
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical().show(ui,|ui|{
            let list:Vec<Tweak>=self.catalog.iter().filter(|t|self.selected_category.map(|c|c==t.category).unwrap_or(true)).cloned().collect();
            for tweak in list{
                let has_backup=matches!(persistence::load_backup(tweak.id),Ok(Some(_)));
                let is_applied=matches!(engine::is_applied(&tweak),Ok(true));
                crate::visual::card().show(ui,|ui|{
                    ui.horizontal(|ui|{
                        ui.vertical(|ui|{
                            ui.label(egui::RichText::new(tweak.name).strong().size(14.0).color(egui::Color32::from_rgb(241,243,246)));
                            ui.label(egui::RichText::new(format!("{} / RISK: {}",tweak.category.label().to_uppercase(),tweak.risk.label().to_uppercase())).size(8.5).color(egui::Color32::from_rgb(112,119,130)));
                            if is_applied{ui.label(egui::RichText::new("● ПРИМЕНЕНО · ОТКАТ ДОСТУПЕН").size(8.5).color(egui::Color32::from_rgb(62,145,255)));}
                            else if has_backup{ui.label(egui::RichText::new("! ЗНАЧЕНИЕ ИЗМЕНИЛОСЬ · ПРОВЕРЬТЕ ОТКАТ").size(8.5).color(egui::Color32::from_rgb(230,185,90)));}
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                            if ui.add_enabled(has_backup,egui::Button::new("ОТКАТИТЬ")).clicked(){self.confirm_id=Some(format!("revert:{}",tweak.id));}
                            if ui.add_enabled(!has_backup,egui::Button::new(egui::RichText::new("ПРИМЕНИТЬ").color(egui::Color32::from_rgb(62,145,255)))).clicked(){self.confirm_id=Some(format!("apply:{}",tweak.id));}
                        });
                    });
                    ui.add_space(7.0);
                    ui.label(egui::RichText::new(tweak.description).size(11.0).color(egui::Color32::from_rgb(160,165,174)));
                });
                ui.add_space(7.0);
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        kicker(ui, "04 / APPLICATION");
        ui.add_space(7.0);
        ui.heading(egui::RichText::new("Настройки приложения").size(28.0).strong());
        ui.label("Обновления, локальные параметры и информация о HertzTune.");
        ui.add_space(18.0);
        crate::visual::card_accent().show(ui, |ui| {
            kicker(ui, "SOFTWARE UPDATE");
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("HertzTune {}", env!("CARGO_PKG_VERSION"))).size(17.0).strong());
                if ui.add_enabled(!self.update_running, egui::Button::new("ПРОВЕРИТЬ И ОБНОВИТЬ")).clicked() {
                    self.update_running = true;
                    self.update_status = "Проверка GitHub Releases…".into();
                    let sender = self.update_sender.clone();
                    std::thread::spawn(move || {
                        let message = crate::updater::install_latest().unwrap_or_else(|error| error);
                        let _ = sender.send(message);
                    });
                }
            });
            ui.label(egui::RichText::new(&self.update_status).size(10.0).color(crate::visual::Palette::MUTED));
            ui.label("Обновление выполняется в фоновом потоке; после установки перезапустите приложение.");
        });
        ui.add_space(10.0);
        crate::visual::card().show(ui, |ui| {
            kicker(ui, "FIRST-RUN AGREEMENT");
            ui.label("Согласие с условиями первого запуска сохранено.");
            if ui.button("Показать предупреждение снова").clicked() {
                self.risk_acknowledged = false;
                self.risk_checked = false;
                self.page = Page::Home;
                if let Err(error) = persistence::save_config(&persistence::AppConfig { risk_acknowledged: false }) {
                    self.notice = format!("Не удалось сохранить настройку: {error}");
                }
            }
        });
        crate::visual::card().show(ui, |ui| {
            kicker(ui, "ABOUT");
            ui.hyperlink_to("Исходный код", "https://github.com/reikidod/HertzTune");
            ui.hyperlink_to("Все релизы", "https://github.com/reikidod/HertzTune/releases");
        });
    }

    fn history(&mut self, ui: &mut egui::Ui) {
        kicker(ui, "03 / ACTIVITY LOG");
        ui.add_space(6.0);
        ui.heading(egui::RichText::new("Журнал операций").size(27.0).strong().color(crate::visual::Palette::TEXT));
        ui.label(egui::RichText::new("История применённых настроек и результатов операций.").size(10.0).color(crate::visual::Palette::MUTED));
        ui.add_space(16.0);
        match persistence::read_history() {
            Ok(items) if items.is_empty() => {
                crate::visual::card().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        ui.label(egui::RichText::new("История пока пуста").size(16.0).strong().color(crate::visual::Palette::TEXT));
                        ui.label(egui::RichText::new("После применения или отката твиков события появятся здесь.").size(10.0).color(crate::visual::Palette::MUTED));
                        ui.add_space(20.0);
                    });
                });
            }
            Ok(items) => {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{} ЗАПИСЕЙ", items.len())).size(8.0).strong().color(crate::visual::Palette::BLUE));
                });
                ui.add_space(8.0);
                for item in items.iter().rev().take(100) {
                    crate::visual::card().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(&item.action).size(11.0).strong().color(crate::visual::Palette::TEXT));
                                ui.label(egui::RichText::new(&item.tweak_id).size(9.0).color(crate::visual::Palette::BLUE));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(&item.timestamp).size(8.0).color(crate::visual::Palette::MUTED));
                            });
                        });
                        ui.add_space(5.0);
                        ui.label(egui::RichText::new(&item.detail).size(10.0).color(crate::visual::Palette::MUTED));
                    });
                    ui.add_space(6.0);
                }
            }
            Err(error) => {
                crate::visual::card().show(ui, |ui| {
                    ui.colored_label(egui::Color32::from_rgb(240, 110, 110), format!("Не удалось прочитать журнал: {error}"));
                });
            }
        }
    }

}

impl eframe::App for HertzTuneApp {
    fn update(&mut self,ctx:&egui::Context,_frame:&mut eframe::Frame) {
        crate::visual::HertzRender::paint_canvas(ctx);
        self.monitor.refresh_if_due();
        if let Ok(message) = self.update_receiver.try_recv() {
            self.update_status = message;
            self.update_running = false;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        if self.risk_acknowledged {
            egui::SidePanel::left("sidebar").exact_width(220.0).resizable(false).frame(egui::Frame::new().fill(crate::visual::Palette::SURFACE).stroke(egui::Stroke::new(1.0_f32, crate::visual::Palette::BORDER))).show(ctx,|ui|self.sidebar(ui));
            egui::TopBottomPanel::top("topbar")
                .frame(egui::Frame::new().fill(egui::Color32::from_rgb(16, 17, 20)).inner_margin(egui::Margin::symmetric(22, 12)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("HERTZTUNE").size(9.0).strong().color(egui::Color32::from_rgb(62, 145, 255)));
                        ui.label(egui::RichText::new("/").size(9.0).color(egui::Color32::from_rgb(73, 82, 96)));
                        ui.label(egui::RichText::new(match self.page {
                            Page::Home => "SYSTEM OVERVIEW",
                            Page::Tweaks => "WINDOWS OPTIMIZATION",
                            Page::History => "OPERATION HISTORY",
                            Page::Settings => "APPLICATION SETTINGS",
                        }).size(9.0).strong().color(egui::Color32::from_rgb(178, 185, 196)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::new()
                                .fill(egui::Color32::from_rgb(22, 45, 73))
                                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(40, 83, 132)))
                                .inner_margin(egui::Margin::symmetric(9, 4))
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new("●  LOCAL SESSION").size(8.0).strong().color(egui::Color32::from_rgb(92, 166, 255)));
                                });
                        });
                    });
                });
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_space(22.0);
                    match self.page {
                        Page::Home => self.home(ui),
                        Page::Tweaks => self.tweaks(ui),
                        Page::History => self.history(ui),
                        Page::Settings => self.settings(ui),
                    }
                });
            });
        } else {
            egui::CentralPanel::default().show(ctx, |ui| self.disclaimer(ui));
        }
        if let Some(request)=self.confirm_id.clone() {
            let mut open=true;
            egui::Window::new("Подтверждение операции").open(&mut open).collapsible(false).show(ctx,|ui| {
                ui.label("Изменение затронет реестр текущего пользователя. Перед записью будет создана резервная копия.");
                ui.horizontal(|ui| {
                    if ui.button("Подтвердить").clicked() {
                        let mut parts=request.splitn(2,':');
                        let action=parts.next().unwrap_or("");
                        let id=parts.next().unwrap_or("");
                        if let Some(tweak)=self.catalog.iter().find(|t|t.id==id) {
                            let result=if action=="apply" {engine::apply(tweak)} else {engine::revert(tweak)};
                            self.notice=match result {
                                Ok(())=>"Операция выполнена.".into(),
                                Err(engine::TweakError::HistoryAfterApply(error))=>format!("Настройка применена, но история не записана: {error}"),
                                Err(error)=>format!("Операция не выполнена: {error}"),
                            };
                        }
                        self.confirm_id=None;
                    }
                    if ui.button("Отмена").clicked() {self.confirm_id=None;}
                });
            });
            if !open {self.confirm_id=None;}
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn sidebar_section(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).size(8.0).strong().color(egui::Color32::from_rgb(91, 104, 123)));
    ui.add_space(6.0);
}

fn sidebar_item(ui: &mut egui::Ui, icon: &str, title: &str, selected: bool) -> bool {
    crate::visual::nav_item(ui, icon, title, selected)
}

fn kicker(ui: &mut egui::Ui, text: &str) {
    crate::visual::eyebrow(ui, text);
}
pub fn configure_theme(ctx: &egui::Context) {
    ctx.set_visuals(crate::visual::theme());
}
