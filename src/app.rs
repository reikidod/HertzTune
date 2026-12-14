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
}

impl HertzTuneApp {
    pub fn new() -> Self {
        let config = persistence::load_config().unwrap_or_default();
        Self {
            page: Page::Home,
            catalog: model::catalog(),
            selected_category: None,
            notice: "Готов к работе. Сначала изучите описание каждого параметра.".into(),
            confirm_id: None,
            risk_acknowledged: config.risk_acknowledged,
            risk_checked: false,
            monitor: SystemMonitor::new(),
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
        if sidebar_item(ui, "⌂", "Обзор системы", self.page == Page::Home) {
            self.page = Page::Home;
        }
        if sidebar_item(ui, "⌁", "Оптимизация", self.page == Page::Tweaks) {
            self.page = Page::Tweaks;
        }
        ui.add_space(17.0);
        sidebar_section(ui, "ACTIVITY");
        if sidebar_item(ui, "◷", "Журнал операций", self.page == Page::History) {
            self.page = Page::History;
        }
        ui.add_space(17.0);
        sidebar_section(ui, "APPLICATION");
        if sidebar_item(ui, "⚙", "Настройки", self.page == Page::Settings) {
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
                    ui.label(egui::RichText::new("EARLY ACCESS · 0.1.0_f32").size(7.5).color(egui::Color32::from_rgb(95, 106, 123)));
                });
        });
    }

    fn home(&mut self, ui:&mut egui::Ui) {
        ui.horizontal(|ui|{
            kicker(ui,"01 / SYSTEM OVERVIEW");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.label(egui::RichText::new("● READY").size(9.0).strong().color(egui::Color32::from_rgb(62,145,255)));});
        });
        ui.add_space(8.0);
        ui.heading(egui::RichText::new("Контроль над\nпроизводительностью.").size(34.0).strong().color(egui::Color32::from_rgb(241,243,246)));
        ui.label(egui::RichText::new("Диагностика, точечная настройка и проверяемые изменения Windows.").size(13.0).color(egui::Color32::from_rgb(160,165,174)));
        ui.add_space(20.0);
        egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(26,29,35)).stroke(egui::Stroke::new(1.0_f32,egui::Color32::from_rgb(48,91,143))).inner_margin(egui::Margin::same(18)).show(ui,|ui|{
            kicker(ui,"PERFORMANCE PROFILE");
            ui.add_space(5.0);
            ui.horizontal(|ui|{
                ui.vertical(|ui|{
                    ui.label(egui::RichText::new("Точная настройка.\nБез случайных пресетов.").size(22.0).strong().color(egui::Color32::from_rgb(241,243,246)));
                    ui.label(egui::RichText::new("Каждое изменение — с описанием и резервной копией.").size(11.0).color(egui::Color32::from_rgb(160,165,174)));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.label(egui::RichText::new("HT\n/01").size(31.0).strong().color(egui::Color32::from_rgb(62,145,255)));});
            });
            ui.add_space(12.0);
            if ui.add_sized([190.0,38.0],egui::Button::new(egui::RichText::new("ОТКРЫТЬ ОПТИМИЗАЦИЮ  →").size(10.0).strong()).fill(egui::Color32::from_rgb(62,145,255))).clicked(){self.page=Page::Tweaks;}
        });
        ui.add_space(18.0);
        kicker(ui,"CURRENT WORKSPACE");
        ui.add_space(8.0);
        ui.columns(3,|c|{
            metric(&mut c[0],&self.monitor.cpu_label(),"CPU LOAD","общая загрузка процессора");
            metric(&mut c[1],&self.monitor.memory_label(),"RAM USED","занято системной памяти");
            metric(&mut c[2],&format!("{} логических",self.monitor.logical_cores()),"CPU THREADS","обнаружено системой");
        });
        ui.add_space(8.0);
        ui.label(egui::RichText::new(self.monitor.os_label()).size(10.0).color(egui::Color32::from_rgb(112,119,130)));
        ui.add_space(18.0);
        kicker(ui,"WORKFLOW");
        ui.add_space(8.0);
        ui.horizontal(|ui|{
            step(ui,"01","Диагностика","Исходное состояние");
            step(ui,"02","Настройка","Точечные изменения");
            step(ui,"03","Проверка","Результат и откат");
        });
        ui.add_space(12.0);
        ui.label(egui::RichText::new(&self.notice).size(10.0).color(egui::Color32::from_rgb(160,165,174)));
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
                egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(26,29,35)).stroke(egui::Stroke::new(1.0_f32,egui::Color32::from_rgb(48,52,61))).inner_margin(egui::Margin::same(14)).show(ui,|ui|{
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
        ui.heading(egui::RichText::new("Настройки приложения").size(28.0).strong().color(egui::Color32::from_rgb(241, 243, 246)));
        ui.label(egui::RichText::new("Локальные параметры HertzTune и информация о текущей сессии.").size(11.0).color(egui::Color32::from_rgb(160, 165, 174)));
        ui.add_space(18.0);
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(26, 29, 35))
            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(48, 52, 61)))
            .inner_margin(egui::Margin::same(15))
            .show(ui, |ui| {
                ui.label(egui::RichText::new("ПОДТВЕРЖДЕНИЕ ИЗМЕНЕНИЙ").size(8.5).strong().color(egui::Color32::from_rgb(92, 160, 245)));
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Согласие с условиями первого запуска сохранено.").size(11.0).color(egui::Color32::from_rgb(220, 224, 232)));
                if ui.button("Показать предупреждение снова").clicked() {
                    self.risk_acknowledged = false;
                    self.risk_checked = false;
                    self.page = Page::Home;
                    if let Err(error) = persistence::save_config(&persistence::AppConfig { risk_acknowledged: false }) {
                        self.notice = format!("Не удалось сохранить настройку: {error}");
                    }
                }
            });
        ui.add_space(10.0);
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(26, 29, 35))
            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(48, 52, 61)))
            .inner_margin(egui::Margin::same(15))
            .show(ui, |ui| {
                ui.label(egui::RichText::new("О ПРОГРАММЕ").size(8.5).strong().color(egui::Color32::from_rgb(92, 160, 245)));
                ui.add_space(6.0);
                ui.label(egui::RichText::new("HertzTune 0.1.0_f32 · Early Access").size(12.0).strong().color(egui::Color32::from_rgb(241, 243, 246)));
                ui.label(egui::RichText::new("Windows Performance & Latency Toolkit").size(10.0).color(egui::Color32::from_rgb(160, 165, 174)));
                ui.hyperlink_to("Исходный код на GitHub", "https://github.com/reikidod/HertzTune");
            });
    }

    fn history(&mut self, ui:&mut egui::Ui) {
        ui.heading("История операций");
        match persistence::read_history() {
            Ok(items) if items.is_empty()=>{ui.label("Операций пока нет.");},
            Ok(items)=>{ for item in items.iter().rev().take(100) { ui.group(|ui| {ui.label(format!("{} · {}",item.action,item.tweak_id));ui.label(&item.detail);ui.label(egui::RichText::new(&item.timestamp).small().color(egui::Color32::GRAY));});}},
            Err(e)=>{ui.colored_label(egui::Color32::RED,e.to_string());}
        }
    }
}

impl eframe::App for HertzTuneApp {
    fn update(&mut self,ctx:&egui::Context,_frame:&mut eframe::Frame) {
        self.monitor.refresh_if_due();
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        if self.risk_acknowledged {
            egui::SidePanel::left("sidebar").exact_width(220.0).resizable(false).show(ctx,|ui|self.sidebar(ui));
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
    let fill = if selected { egui::Color32::from_rgb(24, 48, 79) } else { egui::Color32::TRANSPARENT };
    let text = if selected { egui::Color32::from_rgb(111, 177, 255) } else { egui::Color32::from_rgb(166, 174, 187) };
    let stroke = if selected { egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(42, 91, 148)) } else { egui::Stroke::NONE };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(icon).size(15.0).strong().color(text));
                ui.add_space(7.0);
                ui.label(egui::RichText::new(title).size(11.0).strong().color(text));
            });
        }).response.interact(egui::Sense::click());
    response.clicked()
}

fn kicker(ui:&mut egui::Ui,text:&str){ui.label(egui::RichText::new(text).size(8.5).strong().color(egui::Color32::from_rgb(62,145,255)));}
fn metric(ui:&mut egui::Ui,value:&str,title:&str,detail:&str){
    egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(26,29,35)).stroke(egui::Stroke::new(1.0_f32,egui::Color32::from_rgb(48,52,61))).inner_margin(egui::Margin::same(13)).show(ui,|ui|{
        ui.label(egui::RichText::new(value).size(27.0).strong().color(egui::Color32::from_rgb(62,145,255)));
        ui.label(egui::RichText::new(title).size(8.0).strong().color(egui::Color32::from_rgb(220,224,232)));
        ui.label(egui::RichText::new(detail).size(9.0).color(egui::Color32::from_rgb(112,119,130)));
    });
}
fn step(ui:&mut egui::Ui,n:&str,title:&str,detail:&str){
    egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(26,29,35)).inner_margin(egui::Margin::same(10)).show(ui,|ui|{
        ui.label(egui::RichText::new(n).size(10.0).strong().color(egui::Color32::from_rgb(62,145,255)));
        ui.label(egui::RichText::new(title).size(10.0).strong().color(egui::Color32::from_rgb(241,243,246)));
        ui.label(egui::RichText::new(detail).size(8.0).color(egui::Color32::from_rgb(112,119,130)));
    });
}
pub fn configure_theme(ctx:&egui::Context){
    let mut v=egui::Visuals::dark();
    v.panel_fill=egui::Color32::from_rgb(16,17,20);
    v.window_fill=egui::Color32::from_rgb(26,29,35);
    v.extreme_bg_color=egui::Color32::from_rgb(16,17,20);
    v.faint_bg_color=egui::Color32::from_rgb(26,29,35);
    v.widgets.inactive.bg_fill=egui::Color32::from_rgb(26,29,35);
    v.widgets.inactive.fg_stroke.color=egui::Color32::from_rgb(220,224,232);
    v.widgets.hovered.bg_fill=egui::Color32::from_rgb(38,70,108);
    v.widgets.active.bg_fill=egui::Color32::from_rgb(22,119,255);
    v.selection.bg_fill=egui::Color32::from_rgb(22,119,255);
    v.window_stroke=egui::Stroke::new(1.0_f32,egui::Color32::from_rgb(48,52,61));
    ctx.set_visuals(v);
}
