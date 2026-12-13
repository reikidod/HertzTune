use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    Gaming,
    Input,
    Windows,
    Accessibility,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Gaming => "Игры",
            Self::Input => "Ввод",
            Self::Windows => "Windows",
            Self::Accessibility => "Специальные возможности",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Risk {
    Low,
    Medium,
}

impl Risk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Низкий",
            Self::Medium => "Средний",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tweak {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: Category,
    pub risk: Risk,
    pub key_path: &'static str,
    pub value_name: &'static str,
    pub value_type: ValueType,
    pub enabled_data: &'static str,
    pub disabled_data: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub enum ValueType {
    String,
    Dword,
}

pub fn catalog() -> Vec<Tweak> {
    use Category::*;
    use Risk::*;
    use ValueType::*;
    vec![
        Tweak { id:"game-dvr", name:"Отключить Game DVR", description:"Отключает пользовательскую запись игрового процесса Windows. Не гарантирует прирост FPS.", category:Gaming, risk:Low, key_path:r"Software\Microsoft\Windows\CurrentVersion\GameDVR", value_name:"AppCaptureEnabled", value_type:Dword, enabled_data:"0", disabled_data:"1" },
        Tweak { id:"game-dvr-policy", name:"Отключить Game DVR для пользователя", description:"Отключает захват игр в GameConfigStore. Перед изменением сохраняется исходное значение.", category:Gaming, risk:Low, key_path:r"System\GameConfigStore", value_name:"GameDVR_Enabled", value_type:Dword, enabled_data:"0", disabled_data:"1" },
        Tweak { id:"game-mode", name:"Включить игровой режим", description:"Включает пользовательский переключатель Game Mode. Фактическое поведение зависит от версии Windows.", category:Gaming, risk:Low, key_path:r"Software\Microsoft\GameBar", value_name:"AutoGameModeEnabled", value_type:Dword, enabled_data:"1", disabled_data:"0" },
        Tweak { id:"game-mode-policy", name:"Разрешить игровой режим", description:"Разрешает Game Mode в пользовательских настройках GameBar.", category:Gaming, risk:Low, key_path:r"Software\Microsoft\GameBar", value_name:"AllowAutoGameMode", value_type:Dword, enabled_data:"1", disabled_data:"0" },
        Tweak { id:"mouse-accel", name:"Отключить ускорение мыши", description:"Отключает Enhance Pointer Precision для текущего пользователя; влияет на ощущения управления, не на FPS.", category:Input, risk:Low, key_path:r"Control Panel\Mouse", value_name:"MouseSpeed", value_type:String, enabled_data:"0", disabled_data:"1" },
        Tweak { id:"mouse-threshold-1", name:"Сбросить порог мыши 1", description:"Устанавливает первый порог ускорения мыши в 0. Сохраняет точное исходное значение.", category:Input, risk:Low, key_path:r"Control Panel\Mouse", value_name:"MouseThreshold1", value_type:String, enabled_data:"0", disabled_data:"6" },
        Tweak { id:"mouse-threshold-2", name:"Сбросить порог мыши 2", description:"Устанавливает второй порог ускорения мыши в 0. Сохраняет точное исходное значение.", category:Input, risk:Low, key_path:r"Control Panel\Mouse", value_name:"MouseThreshold2", value_type:String, enabled_data:"0", disabled_data:"10" },
        Tweak { id:"menu-delay", name:"Ускорить открытие меню", description:"Устанавливает MenuShowDelay в 100 мс. Это настройка отзывчивости интерфейса, не игровой производительности.", category:Windows, risk:Low, key_path:r"Control Panel\Desktop", value_name:"MenuShowDelay", value_type:String, enabled_data:"100", disabled_data:"400" },
        Tweak { id:"window-animation", name:"Отключить анимацию окон", description:"Отключает анимацию минимизации/разворачивания для текущего пользователя.", category:Windows, risk:Low, key_path:r"Control Panel\Desktop\WindowMetrics", value_name:"MinAnimate", value_type:String, enabled_data:"0", disabled_data:"1" },
        Tweak { id:"sticky-keys-shortcut", name:"Отключить сочетание залипания клавиш", description:"Отключает запуск Sticky Keys пятью нажатиями Shift. Саму функцию специальных возможностей не удаляет.", category:Accessibility, risk:Low, key_path:r"Control Panel\Accessibility\StickyKeys", value_name:"Flags", value_type:String, enabled_data:"506", disabled_data:"510" },
    ]
}
