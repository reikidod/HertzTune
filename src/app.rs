use crate::{engine, model::{self, Category, Tweak}, persistence};
use eframe::egui;

#[derive(PartialEq)]
enum Page { Home, Tweaks, History, Settings }

pub struct HertzTuneApp {
    page: Page,
    catalog: Vec<Tweak>,
    selected_category: Option<Category>,
    notice: String,
    confirm_id: Option<String>,
    risk_acknowledged: bool,
    risk_checked: bool,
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
        }
    }
    fn disclaimer(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(70.0);
            ui.heading(egui::RichText::new("HERTZTUNE").size(30.0).strong().color(egui::Color32::from_rgb(90,160,255)));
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

    fn sidebar(&mut self, ui:&mut egui::Ui) {
        ui.add_space(12.0);
        ui.heading(egui::RichText::new("HERTZTUNE").size(21.0).strong().color(egui::Color32::from_rgb(90,160,255)));
        ui.label(egui::RichText::new("PERFORMANCE TOOLKIT").size(9.0).color(egui::Color32::GRAY));
        ui.add_space(24.0);
        for (label,page) in [("⌂  Главная",Page::Home),("◈  Настройки Windows",Page::Tweaks),("☷  История операций",Page::History),("⚙  Настройки",Page::Settings)] {
            let selected = self.page == page;
            if ui.selectable_label(selected, label).clicked() { self.page=page; }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.separator();
            ui.label(egui::RichText::new("v0.1.0 · Early Access").small().color(egui::Color32::GRAY));
            ui.label("Windows 10 / 11 · x64");
        });
    }
    fn home(&mut self, ui:&mut egui::Ui) {
        ui.heading("Панель управления");
        ui.label("Оптимизация Windows с прозрачными изменениями и возможностью отката.");
        ui.add_space(16.0);
        ui.horizontal_wrapped(|ui| {
            stat_card(ui,"10","параметров в каталоге");
            stat_card(ui,"0","изменений без вашего действия");
            stat_card(ui,"100%","изменений требуют подтверждения");
        });
        ui.add_space(18.0);
        ui.group(|ui| {
            ui.heading("Безопасность изменений");
            ui.label("Перед записью HertzTune сохраняет исходное значение реестра. Откат восстанавливает прежнее значение или удаляет параметр, если его не существовало.");
            ui.label(egui::RichText::new("Важно: наличие резервной копии не означает, что любое изменение ускорит компьютер. Эффект зависит от конфигурации и версии Windows.").color(egui::Color32::from_rgb(230,185,90)));
        });
        ui.add_space(12.0);
        if ui.button("Открыть каталог настроек").clicked() { self.page=Page::Tweaks; }
        ui.add_space(12.0);
        ui.label(&self.notice);
    }
    fn tweaks(&mut self, ui:&mut egui::Ui) {
        ui.heading("Настройки Windows");
        ui.label("Все параметры ниже изменяют настройки текущего пользователя. Это не гарантированные FPS-твики.");
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.selected_category.is_none(),"Все").clicked() { self.selected_category=None; }
            for c in [Category::Gaming,Category::Input,Category::Windows,Category::Accessibility] {
                if ui.selectable_label(self.selected_category==Some(c),c.label()).clicked() { self.selected_category=Some(c); }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui,|ui| {
            let list:Vec<Tweak> = self.catalog.iter().filter(|t| self.selected_category.map(|c|c==t.category).unwrap_or(true)).cloned().collect();
            for tweak in list {
                let is_applied = matches!(persistence::load_backup(tweak.id), Ok(Some(_)));
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(tweak.name).strong().size(15.0));
                            ui.label(egui::RichText::new(format!("{} · Риск: {}",tweak.category.label(),tweak.risk.label())).small().color(egui::Color32::GRAY));
                            if is_applied {
                                ui.label(egui::RichText::new("● Применено · доступен откат").small().color(egui::Color32::from_rgb(63,185,80)));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui| {
                            if ui.add_enabled(is_applied, egui::Button::new("Откатить")).clicked() {
                                self.confirm_id=Some(format!("revert:{}",tweak.id));
                            }
                            if ui.add_enabled(!is_applied, egui::Button::new("Применить")).clicked() {
                                self.confirm_id=Some(format!("apply:{}",tweak.id));
                            }
                        });
                    });
                    ui.label(tweak.description);
                });
                ui.add_space(5.0);
            }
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
        if self.risk_acknowledged {
            egui::SidePanel::left("sidebar").exact_width(220.0).resizable(false).show(ctx,|ui|self.sidebar(ui));
            egui::CentralPanel::default().show(ctx,|ui| {
                ui.add_space(12.0);
                match self.page {
                    Page::Home=>self.home(ui),
                    Page::Tweaks=>self.tweaks(ui),
                    Page::History=>self.history(ui),
                    Page::Settings=>{ui.heading("Настройки");ui.label("Настройки приложения появятся в следующем этапе.");}
                }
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
                            self.notice=match result {Ok(())=>"Операция выполнена.".into(),Err(e)=>format!("Операция не выполнена: {e}")};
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

fn stat_card(ui:&mut egui::Ui,value:&str,label:&str) {
    ui.group(|ui|{ui.set_min_width(170.0);ui.label(egui::RichText::new(value).size(27.0).strong().color(egui::Color32::from_rgb(90,160,255)));ui.label(label);});
}

pub fn configure_theme(ctx:&egui::Context) {
    let mut visuals=egui::Visuals::dark();
    visuals.panel_fill=egui::Color32::from_rgb(30,31,34);
    visuals.window_fill=egui::Color32::from_rgb(37,38,42);
    visuals.extreme_bg_color=egui::Color32::from_rgb(24,25,28);
    visuals.faint_bg_color=egui::Color32::from_rgb(43,45,49);
    visuals.widgets.inactive.bg_fill=egui::Color32::from_rgb(43,45,49);
    visuals.widgets.hovered.bg_fill=egui::Color32::from_rgb(50,52,58);
    visuals.selection.bg_fill=egui::Color32::from_rgb(59,130,246);
    visuals.widgets.active.bg_fill=egui::Color32::from_rgb(47,111,214);
    ctx.set_visuals(visuals);
}
