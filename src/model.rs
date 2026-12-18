use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    Gaming,
    Input,
    Windows,
    Accessibility,
    Network,
    System,
    Visual,
    Privacy,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Gaming => "Игры",
            Self::Input => "Ввод",
            Self::Windows => "Windows",
            Self::Accessibility => "Специальные возможности",
            Self::Network => "Сеть",
            Self::System => "Система",
            Self::Visual => "Визуал",
            Self::Privacy => "Приватность",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Risk {
    Low,
    Moderate,
    Experimental,
    High,
}

impl Risk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Низкий",
            Self::Moderate => "Средний",
            Self::Experimental => "Экспериментальный",
            Self::High => "Высокий",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryHive {
    CurrentUser,
    LocalMachine,
}

impl RegistryHive {
    pub fn label(self) -> &'static str {
        match self {
            Self::CurrentUser => "HKCU · текущий пользователь",
            Self::LocalMachine => "HKLM · вся система",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    Measured,
    Reasoned,
    NoData,
}

impl Evidence {
    pub fn label(self) -> &'static str {
        match self {
            Self::Measured => "Есть опубликованные измерения",
            Self::Reasoned => "Есть техническое обоснование",
            Self::NoData => "Нет подтверждённых замеров",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tweak {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub details: &'static str,
    pub category: Category,
    pub risk: Risk,
    pub hive: RegistryHive,
    pub key_path: &'static str,
    pub value_name: &'static str,
    pub value_type: ValueType,
    pub enabled_data: &'static str,
    pub evidence: Evidence,
    pub evidence_note: &'static str,
    pub warning: Option<&'static str>,
    pub requires_reboot: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    String,
    Dword,
}

#[allow(clippy::too_many_arguments)]
fn reg(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    details: &'static str,
    category: Category,
    risk: Risk,
    hive: RegistryHive,
    key_path: &'static str,
    value_name: &'static str,
    value_type: ValueType,
    enabled_data: &'static str,
    evidence: Evidence,
    evidence_note: &'static str,
    warning: Option<&'static str>,
    requires_reboot: bool,
) -> Tweak {
    Tweak {
        id,
        name,
        description,
        details,
        category,
        risk,
        hive,
        key_path,
        value_name,
        value_type,
        enabled_data,
        evidence,
        evidence_note,
        warning,
        requires_reboot,
    }
}

pub fn catalog() -> Vec<Tweak> {
    use Category::*;
    use Evidence::*;
    use RegistryHive::*;
    use Risk::*;
    use ValueType::*;

    vec![
        // Existing HertzTune entries.
        reg("game-dvr", "Отключить Game DVR", "Отключает пользовательскую запись игрового процесса Windows.", "AppCaptureEnabled = 0 запрещает захват клипов Game Bar для текущего пользователя. Не отключает сам Game Mode.", Gaming, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", Dword, "0", Reasoned, "Убирает фоновый захват, но прирост FPS не гарантирован.", Some("Запись клипов через Xbox Game Bar перестанет работать."), false),
        reg("game-dvr-policy", "Отключить Game DVR для пользователя", "Отключает захват игр через GameConfigStore.", "GameDVR_Enabled = 0 для текущего профиля Windows.", Gaming, Low, CurrentUser, r"System\GameConfigStore", "GameDVR_Enabled", Dword, "0", Reasoned, "Убирает пользовательский флаг записи Game DVR.", Some("Xbox Game Bar не сможет записывать игровой процесс."), false),
        reg("game-mode", "Включить игровой режим", "Включает пользовательский переключатель Game Mode.", "AutoGameModeEnabled = 1. Поведение зависит от версии Windows и конкретной игры.", Gaming, Low, CurrentUser, r"Software\Microsoft\GameBar", "AutoGameModeEnabled", Dword, "1", Reasoned, "Windows получает разрешение автоматически включать Game Mode.", None, false),
        reg("game-mode-policy", "Разрешить игровой режим", "Разрешает автоматический Game Mode в настройках GameBar.", "AllowAutoGameMode = 1 для текущего пользователя.", Gaming, Low, CurrentUser, r"Software\Microsoft\GameBar", "AllowAutoGameMode", Dword, "1", Reasoned, "Это переключатель политики GameBar, а не измеренный FPS-твик.", None, false),
        reg("mouse-accel", "Отключить ускорение мыши", "Отключает Enhance Pointer Precision для текущего пользователя.", "MouseSpeed = 0. Для полного отключения порогов используйте также два следующих параметра.", Input, Low, CurrentUser, r"Control Panel\Mouse", "MouseSpeed", String, "0", Reasoned, "Влияет на движение курсора Windows; игры с Raw Input обычно обходят эту настройку.", None, false),
        reg("mouse-threshold-1", "Сбросить порог мыши 1", "Устанавливает первый порог ускорения мыши в 0.", "MouseThreshold1 = 0. Работает совместно с MouseSpeed и MouseThreshold2.", Input, Low, CurrentUser, r"Control Panel\Mouse", "MouseThreshold1", String, "0", Reasoned, "Помогает получить линейное поведение указателя Windows.", None, false),
        reg("mouse-threshold-2", "Сбросить порог мыши 2", "Устанавливает второй порог ускорения мыши в 0.", "MouseThreshold2 = 0. Работает совместно с MouseSpeed и MouseThreshold1.", Input, Low, CurrentUser, r"Control Panel\Mouse", "MouseThreshold2", String, "0", Reasoned, "Помогает получить линейное поведение указателя Windows.", None, false),
        reg("menu-delay", "Ускорить открытие меню", "Сокращает задержку открытия меню Windows до 100 мс.", "MenuShowDelay = 100 в профиле пользователя. Это настройка интерфейса, не игровой производительности.", Windows, Low, CurrentUser, r"Control Panel\Desktop", "MenuShowDelay", String, "100", Reasoned, "Субъективно ускоряет раскрытие меню.", None, false),
        reg("window-animation", "Отключить анимацию окон Windows", "Отключает системную анимацию сворачивания и разворачивания окон.", "MinAnimate = 0 в WindowMetrics. Не влияет на анимации внутри HertzTune.", Windows, Low, CurrentUser, r"Control Panel\Desktop\WindowMetrics", "MinAnimate", String, "0", Reasoned, "Может сделать оболочку Windows субъективно отзывчивее.", None, false),
        reg("sticky-keys-shortcut", "Отключить сочетание залипания клавиш", "Отключает запуск Sticky Keys пятью нажатиями Shift.", "Flags = 506 отключает запрос сочетания. Сама функция специальных возможностей остаётся в Windows.", Accessibility, Low, CurrentUser, r"Control Panel\Accessibility\StickyKeys", "Flags", String, "506", Reasoned, "Убирает случайное окно во время игры.", None, false),

        // Imported registry tweaks from WinOptimazer. Multi-value tweaks are split into
        // independently backed-up entries so each operation can be reverted precisely.
        reg("transparency-off", "Отключить прозрачность Windows", "Выключает прозрачность панели задач, меню «Пуск» и окон.", "EnableTransparency = 0 для текущего пользователя.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", Dword, "0", Measured, "В WinOptimizer указано измерение снижения циклов CPU у dwm.exe; универсальный прирост не гарантирован.", None, false),
        reg("fso-behavior-mode", "Fullscreen Optimizations: режим 2", "Меняет глобальный режим Fullscreen Optimizations через GameConfigStore.", "GameDVR_FSEBehaviorMode = 2. Совместимость и результат зависят от игры.", Gaming, Experimental, CurrentUser, r"System\GameConfigStore", "GameDVR_FSEBehaviorMode", Dword, "2", NoData, "В WinOptimizer эффект отмечен как зависящий от игры; подтверждённых универсальных замеров нет.", Some("Глобальное изменение может ухудшить поведение отдельных игр. Проверяйте и откатывайте по одной игре."), false),
        reg("fso-honor-user", "Fullscreen Optimizations: учитывать настройку пользователя", "Разрешает Windows учитывать пользовательский режим FSO.", "GameDVR_HonorUserFSEBehaviorMode = 1.", Gaming, Experimental, CurrentUser, r"System\GameConfigStore", "GameDVR_HonorUserFSEBehaviorMode", Dword, "1", NoData, "Параметр входит в набор FSO из WinOptimizer; эффект не подтверждён для всех игр.", Some("Используйте вместе с индивидуальной проверкой совместимости игр."), false),
        reg("mmcss-gpu-priority", "MMCSS Games: GPU Priority = 8", "Задаёт приоритет GPU для MMCSS-задач Games.", "GPU Priority = 8 в профиле Multimedia SystemProfile\\Tasks\\Games.", Gaming, Experimental, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games", "GPU Priority", Dword, "8", NoData, "Классическая настройка MMCSS; независимого подтверждения выигрыша нет.", Some("Меняется системный HKLM-параметр. Результат зависит от планировщика и нагрузки."), true),
        reg("mmcss-priority", "MMCSS Games: Priority = 6", "Задаёт CPU priority для MMCSS-задач Games.", "Priority = 6 в профиле Multimedia SystemProfile\\Tasks\\Games.", Gaming, Experimental, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games", "Priority", Dword, "6", NoData, "Классическая настройка MMCSS; независимого подтверждения выигрыша нет.", Some("Меняется системный HKLM-параметр. Результат зависит от планировщика и нагрузки."), true),
        reg("widgets-off", "Убрать кнопку виджетов", "Скрывает виджеты на панели задач Windows.", "TaskbarDa = 0 для текущего пользователя.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "TaskbarDa", Dword, "0", Reasoned, "Отключает отображение кнопки; не гарантирует остановку всех компонентов Widgets.", None, false),
        reg("search-bing-off", "Отключить Bing в поиске Windows", "Убирает веб-подсказки Bing из поиска Windows.", "BingSearchEnabled = 0 для текущего пользователя.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Search", "BingSearchEnabled", Dword, "0", Reasoned, "Сокращает веб-содержимое в поиске; влияние на производительность небольшое.", None, false),
        reg("search-dynamic-box-off", "Отключить динамические подсказки поиска", "Отключает динамическое содержимое строки поиска Windows.", "IsDynamicSearchBoxEnabled = 0.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\SearchSettings", "IsDynamicSearchBoxEnabled", Dword, "0", Reasoned, "Убирает динамические подсказки; на FPS не влияет.", None, false),

        reg("network-throttling-off", "Снять MMCSS Network Throttling", "Отключает ограничение сетевого трафика MMCSS.", "NetworkThrottlingIndex = 0xFFFFFFFF в Multimedia SystemProfile.", Network, Experimental, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile", "NetworkThrottlingIndex", Dword, "4294967295", NoData, "Популярная настройка для игр; выигрыш по latency не подтверждён универсальными тестами.", Some("На части нагрузок может ухудшить распределение CPU-времени. Сравнивайте сетевые показатели до и после."), true),
        reg("system-responsiveness-10", "MMCSS SystemResponsiveness = 10", "Меняет резерв CPU для низкоприоритетных мультимедийных задач.", "SystemResponsiveness = 10. Значения ниже 10 Windows может игнорировать.", Network, Experimental, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile", "SystemResponsiveness", Dword, "10", NoData, "Значение из WinOptimizer; прирост FPS или снижение сетевой задержки не доказаны.", Some("Системная настройка MMCSS может менять баланс фоновых задач."), true),
        reg("tcp-ack-frequency", "TCP Ack Frequency = 1", "Меняет частоту подтверждений TCP для системного TCP/IP-профиля.", "TcpAckFrequency = 1 в Tcpip\\Parameters. Это не гарантирует изменение поведения каждого игрового сокета.", Network, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters", "TcpAckFrequency", Dword, "1", NoData, "В WinOptimizer отмечено отсутствие независимых подтверждений универсального выигрыша.", Some("Может увеличить количество ACK-пакетов и нагрузку сети."), true),
        reg("tcp-no-delay", "TCP NoDelay = 1", "Устанавливает TCPNoDelay в системном TCP/IP-профиле.", "TCPNoDelay = 1. Приложения и сетевые стеки могут использовать собственные настройки сокетов.", Network, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters", "TCPNoDelay", Dword, "1", NoData, "Эффект зависит от приложения и соединения; гарантии снижения ping нет.", Some("Глобальный параметр не заменяет настройки конкретного приложения."), true),
        reg("tcp-max-user-port", "Расширить диапазон исходящих TCP-портов", "Увеличивает верхнюю границу динамических исходящих портов.", "MaxUserPort = 65534. Полезно главным образом при большом числе коротких соединений.", Network, Low, LocalMachine, r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters", "MaxUserPort", Dword, "65534", Reasoned, "Может помочь серверным и P2P-нагрузкам; обычные игры обычно не упираются в диапазон портов.", None, true),
        reg("tcp-time-wait-delay", "Сократить TCP TIME_WAIT до 30 секунд", "Уменьшает время удержания TCP-соединений в TIME_WAIT.", "TcpTimedWaitDelay = 30 секунд.", Network, Moderate, LocalMachine, r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters", "TcpTimedWaitDelay", Dword, "30", Reasoned, "Полезно при большом числе коротких соединений; не является твиком ping.", Some("Слишком короткий интервал может быть нежелателен для некоторых сетевых нагрузок."), true),
        reg("dns-cache-max-ttl", "Увеличить время DNS-кэша", "Хранит успешные DNS-ответы до 24 часов.", "MaxCacheTtl = 86400 секунд в службе DNS Client.", Network, Moderate, LocalMachine, r"SYSTEM\CurrentControlSet\Services\Dnscache\Parameters", "MaxCacheTtl", Dword, "86400", NoData, "Снижает число повторных DNS-запросов, но может удерживать устаревшие адреса.", Some("При смене CDN или IP-адресов кэш может устареть; очистите DNS-кэш после отката."), true),
        reg("nla-probes-off", "Отключить активные проверки NCSI", "Отключает HTTP-проверки Windows для определения наличия интернета.", "EnableActiveProbing = 0 в NlaSvc.", Network, Moderate, LocalMachine, r"SYSTEM\CurrentControlSet\Services\NlaSvc\Parameters\Internet", "EnableActiveProbing", Dword, "0", NoData, "Уменьшает фоновые HTTP-проверки, но не ускоряет передачу данных.", Some("Индикатор состояния сети Windows может показывать «Без доступа к интернету» даже при рабочем соединении."), true),
        reg("wifi-autoconnect-oem-off", "Отключить авто-подключение к hotspot", "Запрещает автоматическое подключение к точкам доступа, разрешённым OEM-политикой.", "AutoConnectAllowedOEM = 0 в WcmSvc Wi-Fi Network Manager.", Network, Low, LocalMachine, r"SOFTWARE\Microsoft\WcmSvc\wifinetworkmanager\config", "AutoConnectAllowedOEM", Dword, "0", Reasoned, "Контролирует автоматическое подключение, не меняет скорость Wi-Fi.", None, true),
        reg("wifi-hotspot-reporting-off", "Отключить отчётность Wi-Fi Sense", "Запрещает отправку сведений о публичных Wi-Fi hotspot.", "AllowWiFiHotSpotReporting\\value = 0 в PolicyManager.", Privacy, Low, LocalMachine, r"SOFTWARE\Microsoft\PolicyManager\default\WiFi\AllowWiFiHotSpotReporting", "value", Dword, "0", Reasoned, "Настройка приватности; измеримого влияния на производительность нет.", None, true),
        reg("prefer-ipv4", "Предпочитать IPv4 перед IPv6", "Меняет приоритет адресов в пользу IPv4, не отключая IPv6 полностью.", "DisabledComponents = 0x20 (32) в Tcpip6 Parameters.", Network, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters", "DisabledComponents", Dword, "32", NoData, "Имеет смысл только при проблемном IPv6-маршруте; универсального выигрыша нет.", Some("Некоторые сети и приложения могут предпочитать IPv6. После отката требуется перезагрузка."), true),
        reg("lanman-disable-bandwidth-throttling", "Отключить SMB bandwidth throttling", "Отключает ограничение пропускной способности клиента SMB.", "DisableBandwidthThrottling = 1 в LanmanWorkstation Parameters.", System, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters", "DisableBandwidthThrottling", Dword, "1", NoData, "Относится к SMB-копированию по локальной сети, не к игровому трафику.", Some("Изменяет системное поведение SMB-клиента."), true),
        reg("lanman-file-cache", "Увеличить SMB FileInfo cache", "Увеличивает число кэшируемых файловых метаданных SMB.", "FileInfoCacheEntriesMax = 32768.", System, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters", "FileInfoCacheEntriesMax", Dword, "32768", NoData, "Может помочь при работе с большим количеством файлов по SMB; для игр не предназначено.", None, true),
        reg("lanman-directory-cache", "Увеличить SMB Directory cache", "Увеличивает число кэшируемых записей каталогов SMB.", "DirectoryCacheEntriesMax = 4096.", System, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters", "DirectoryCacheEntriesMax", Dword, "4096", NoData, "Может помочь при интенсивной работе с сетевыми каталогами; для игр не предназначено.", None, true),
        reg("qos-non-best-effort-zero", "Снять лимит NonBestEffortLimit", "Устанавливает лимит QoS Non-Best-Effort в 0.", "NonBestEffortLimit = 0 в политике Psched. Это не означает, что Windows всегда резервирует 20% канала.", Network, Low, LocalMachine, r"SOFTWARE\Policies\Microsoft\Windows\Psched", "NonBestEffortLimit", Dword, "0", Reasoned, "Снимает заданный лимит PSched, если соответствующая политика используется.", None, true),
        reg("delivery-optimization-http-only", "Отключить P2P Delivery Optimization", "Оставляет получение обновлений Windows с серверов Microsoft без peer-to-peer обмена.", "DODownloadMode = 0 в DeliveryOptimization Config.", Network, Low, LocalMachine, r"SOFTWARE\Microsoft\Windows\CurrentVersion\DeliveryOptimization\Config", "DODownloadMode", Dword, "0", Reasoned, "Уменьшает P2P-трафик в локальной сети и интернете; не ускоряет игровой трафик.", None, true),
        reg("exclude-wu-drivers", "Не получать драйверы через Windows Update", "Исключает драйверы из обычных качественных обновлений Windows.", "ExcludeWUDriversInQualityUpdate = 1 в политике Windows Update.", System, Moderate, LocalMachine, r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate", "ExcludeWUDriversInQualityUpdate", Dword, "1", Reasoned, "Полезно при ручном контроле версий драйверов GPU и чипсета.", Some("Драйверы придётся обновлять вручную."), true),

        reg("theme-dark-apps", "Тёмная тема приложений Windows", "Включает тёмный режим для приложений и параметров Windows.", "AppsUseLightTheme = 0.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", Dword, "0", Reasoned, "Настройка оформления текущего пользователя.", None, false),
        reg("theme-dark-system", "Тёмная тема панели задач и системы", "Включает тёмный режим панели задач и системных элементов.", "SystemUsesLightTheme = 0.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme", Dword, "0", Reasoned, "Настройка оформления текущего пользователя.", None, false),
        reg("show-file-extensions", "Показывать расширения файлов", "Показывает расширения .exe, .dll, .pdf и других файлов в проводнике.", "HideFileExt = 0.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideFileExt", Dword, "0", Reasoned, "Помогает отличать типы файлов и видеть двойные расширения.", None, false),
        reg("show-hidden-files", "Показывать скрытые файлы и папки", "Включает отображение файлов с атрибутом Hidden.", "Hidden = 1 в Explorer Advanced.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Hidden", Dword, "1", Reasoned, "Меняет видимость скрытых элементов в проводнике.", None, false),
        reg("show-superhidden", "Показывать защищённые системные файлы", "Показывает защищённые файлы операционной системы.", "ShowSuperHidden = 1.", Visual, Moderate, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "ShowSuperHidden", Dword, "1", Reasoned, "Полезно для диагностики и обслуживания.", Some("Не удаляйте и не перемещайте незнакомые системные файлы."), false),
        reg("explorer-show-all-folders", "Показывать все папки в навигации", "Расширяет дерево навигации проводника до всех папок.", "NavPaneShowAllFolders = 1.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "NavPaneShowAllFolders", Dword, "1", NoData, "Меняет только отображение дерева папок.", None, false),
        reg("explorer-full-path", "Показывать полный путь в проводнике", "Показывает полный путь в заголовке окна проводника.", "FullPath = 1 в Explorer CabinetState.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Explorer\CabinetState", "FullPath", Dword, "1", Reasoned, "Упрощает ориентацию в глубокой структуре каталогов.", None, false),
        reg("taskbar-end-task", "Добавить «Завершить задачу» на панель задач", "Добавляет команду End Task в контекстное меню приложения на панели задач.", "TaskbarEndTask = 1. Поддержка зависит от сборки Windows 11.", Visual, Low, CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "TaskbarEndTask", Dword, "1", Reasoned, "Позволяет завершать зависшие приложения без открытия диспетчера задач.", None, false),

        reg("gamedvr-policy-off", "Запретить Game DVR политикой", "Отключает Game DVR на уровне политики Windows.", "AllowGameDVR = 0 для всех пользователей.", Gaming, Low, LocalMachine, r"SOFTWARE\Policies\Microsoft\Windows\GameDVR", "AllowGameDVR", Dword, "0", Reasoned, "Дополняет пользовательское отключение Game DVR.", Some("Запись игрового процесса через Game Bar будет запрещена для всех пользователей."), true),
        reg("gamebar-nexus-off", "Отключить Xbox Game Bar overlay", "Отключает привязку кнопки Xbox к открытию Game Bar.", "UseNexusForGameBarEnabled = 0.", Gaming, Low, CurrentUser, r"SOFTWARE\Microsoft\GameBar", "UseNexusForGameBarEnabled", Dword, "0", Reasoned, "Убирает автоматическое открытие интерфейса Game Bar.", None, false),
        reg("gamebar-startup-panel-off", "Отключить стартовую панель Game Bar", "Отключает всплывающую стартовую панель Xbox Game Bar.", "ShowStartupPanel = 0 для текущего пользователя. Параметры автоматического Game Mode вынесены отдельно.", Gaming, Low, CurrentUser, r"SOFTWARE\Microsoft\GameBar", "ShowStartupPanel", Dword, "0", Reasoned, "Убирает подсказку/панель запуска Game Bar; на FPS не влияет.", Some("Xbox Game Bar может перестать показывать стартовую панель."), false),
        reg("multimedia-no-lazy-mode", "MMCSS: отключить NoLazyMode", "Меняет поведение Multimedia Class Scheduler для игровых и аудиозадач.", "NoLazyMode = 1 в Multimedia SystemProfile.", Gaming, Experimental, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile", "NoLazyMode", Dword, "1", NoData, "Настройка встречается в сторонних руководствах; независимых замеров не найдено.", Some("Системный параметр планировщика. Результат зависит от сценария нагрузки."), true),
        reg("input-keyboard-queue", "Очередь событий клавиатуры = 50", "Уменьшает размер очереди событий клавиатуры class driver.", "KeyboardDataQueueSize = 0x32 вместо 0x64.", Input, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\kbdclass\Parameters", "KeyboardDataQueueSize", Dword, "50", NoData, "Измеримого выигрыша в независимых тестах не найдено.", Some("При перегрузке системы события могут теряться раньше. Требуется перезагрузка."), true),
        reg("input-mouse-queue", "Очередь событий мыши = 50", "Уменьшает размер очереди событий мыши class driver.", "MouseDataQueueSize = 0x32 вместо 0x64.", Input, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Services\mouclass\Parameters", "MouseDataQueueSize", Dword, "50", NoData, "Измеримого выигрыша в независимых тестах не найдено.", Some("При перегрузке системы события могут теряться раньше. Требуется перезагрузка."), true),
        reg("toast-notifications-off", "Отключить всплывающие уведомления", "Отключает toast-уведомления Windows для текущего пользователя.", "ToastEnabled = 0.", System, Moderate, CurrentUser, r"SOFTWARE\Microsoft\Windows\CurrentVersion\PushNotifications", "ToastEnabled", Dword, "0", Reasoned, "Убирает отвлекающие уведомления во время игры.", Some("Уведомления приложений и системы показываться не будут."), false),
        reg("lockscreen-toast-off", "Отключить уведомления на экране блокировки", "Запрещает отображение toast-уведомлений на экране блокировки.", "LockScreenToastEnabled = 0.", Privacy, Low, CurrentUser, r"SOFTWARE\Microsoft\Windows\CurrentVersion\PushNotifications", "LockScreenToastEnabled", Dword, "0", Reasoned, "Настройка приватности текущего пользователя.", None, false),
        reg("search-cortana-off", "Отключить Cortana", "Отключает параметры Cortana для текущего пользователя.", "CortanaEnabled = 0. Не отключает поиск Windows целиком.", Privacy, Moderate, CurrentUser, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Search", "CortanaEnabled", Dword, "0", Reasoned, "Настройка приватности; на скорость почти не влияет.", None, false),
        reg("search-cortana-consent-off", "Отключить согласие Cortana", "Сбрасывает пользовательское согласие Cortana.", "CortanaConsent = 0.", Privacy, Moderate, CurrentUser, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Search", "CortanaConsent", Dword, "0", Reasoned, "Настройка приватности; на скорость почти не влияет.", None, false),
        reg("search-history-off", "Отключить историю поиска устройства", "Отключает сохранение истории поиска на устройстве.", "IsDeviceSearchHistoryEnabled = 0.", Privacy, Low, CurrentUser, r"SOFTWARE\Microsoft\Windows\CurrentVersion\SearchSettings", "IsDeviceSearchHistoryEnabled", Dword, "0", Reasoned, "Уменьшает локальное сохранение истории поиска.", None, false),
        reg("privacy-language-optout", "Не передавать список языков сайтам", "Отключает передачу предпочтительного списка языков через системную настройку.", "HttpAcceptLanguageOptOut = 1.", Privacy, Low, CurrentUser, r"Control Panel\International\User Profile", "HttpAcceptLanguageOptOut", Dword, "1", Reasoned, "Настройка приватности; на производительность не влияет.", None, false),
        reg("online-speech-off", "Отключить онлайн-распознавание речи", "Отключает согласие на облачную обработку речи Windows.", "HasAccepted = 0 в OnlineSpeechPrivacy.", Privacy, Moderate, CurrentUser, r"Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy", "HasAccepted", Dword, "0", Reasoned, "Ограничивает передачу голосовых данных в облако.", Some("Облачный голосовой ввод Windows перестанет работать."), false),
        reg("news-interests-off", "Отключить News and Interests политикой", "Отключает ленту News and Interests через системную политику.", "AllowNewsAndInterests = 0 в политике Microsoft Dsh.", Visual, Low, LocalMachine, r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests", Dword, "0", Reasoned, "Убирает ленту новостей с панели задач.", None, true),
        reg("device-metadata-offline", "Не загружать метаданные устройств из интернета", "Запрещает загрузку значков и описаний устройств из сети.", "PreventDeviceMetadataFromNetwork = 1.", System, Low, LocalMachine, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Device Metadata", "PreventDeviceMetadataFromNetwork", Dword, "1", Reasoned, "Сокращает сетевые запросы при подключении устройств.", None, true),
        reg("remote-assistance-off", "Отключить удалённого помощника", "Запрещает входящие приглашения Windows Remote Assistance.", "fAllowToGetHelp = 0 в настройках Remote Assistance.", Privacy, Moderate, LocalMachine, r"SYSTEM\CurrentControlSet\Control\Remote Assistance", "fAllowToGetHelp", Dword, "0", Reasoned, "Уменьшает поверхность удалённого доступа; на производительность не влияет.", Some("Функция удалённой помощи Windows будет недоступна."), true),

        reg("vbs-off", "Отключить VBS", "Отключает Virtualization-Based Security.", "EnableVirtualizationBasedSecurity = 0 в DeviceGuard.", System, High, LocalMachine, r"SYSTEM\CurrentControlSet\Control\DeviceGuard", "EnableVirtualizationBasedSecurity", Dword, "0", Measured, "В WinOptimizer приведены независимые игровые замеры, но результат зависит от платформы.", Some("Снижает уровень изоляции на основе виртуализации. Некоторые античиты и функции безопасности могут требовать VBS. Нужна перезагрузка."), true),
        reg("hvci-off", "Отключить Memory Integrity (HVCI)", "Отключает целостность памяти Windows.", "Enabled = 0 в DeviceGuard\\Scenarios\\HypervisorEnforcedCodeIntegrity.", System, High, LocalMachine, r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity", "Enabled", Dword, "0", Measured, "В WinOptimizer приведены игровые замеры, но эффект зависит от системы.", Some("Снижает защиту от вредоносных и уязвимых драйверов. Нужна перезагрузка."), true),
        reg("background-apps-off", "Запретить фоновые приложения Store", "Запрещает приложениям Microsoft Store работать в фоне.", "LetAppsRunInBackground = 2 в политике AppPrivacy.", System, Moderate, LocalMachine, r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy", "LetAppsRunInBackground", Dword, "2", Reasoned, "Снижает фоновую активность UWP-приложений.", Some("Некоторые приложения могут перестать обновлять данные и уведомления в фоне."), true),
        reg("fast-startup-off", "Отключить быстрый запуск Windows", "Отключает гибридную загрузку ядра при завершении работы.", "HiberbootEnabled = 0 в Session Manager\\Power.", System, Low, LocalMachine, r"SYSTEM\CurrentControlSet\Control\Session Manager\Power", "HiberbootEnabled", Dword, "0", Reasoned, "Может помочь при проблемах с драйверами между сеансами; не ускоряет FPS.", None, true),
        reg("prefetch-off", "Отключить Prefetch", "Отключает механизм предварительной загрузки приложений.", "EnablePrefetcher = 0 в PrefetchParameters.", System, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters", "EnablePrefetcher", Dword, "0", NoData, "В WinOptimizer отмечено отсутствие доказанной выгоды на SSD.", Some("Может ухудшить время запуска приложений. На современных SSD обычно не требуется."), true),
        reg("hags-on", "Включить Hardware-Accelerated GPU Scheduling", "Включает аппаратное планирование GPU, если оно поддерживается драйвером.", "HwSchMode = 2 в GraphicsDrivers.", System, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", Dword, "2", NoData, "На некоторых GPU может изменить latency, на других разницы нет или результат хуже.", Some("Зависит от GPU, драйвера и игры. Нужна перезагрузка."), true),
        reg("windows-update-disable", "Отключить автоматические обновления Windows", "Запрещает автоматическую установку обновлений по политике.", "NoAutoUpdate = 1 в WindowsUpdate\\AU.", System, High, LocalMachine, r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU", "NoAutoUpdate", Dword, "1", Reasoned, "Снижает фоновые загрузки и автоматические перезагрузки, но не ускоряет игровой рендеринг.", Some("Автоматические обновления безопасности будут отключены. Обновляйте Windows вручную."), true),
        reg("firewall-disable-domain", "Отключить брандмауэр: Domain", "Отключает Defender Firewall для доменного профиля.", "EnableFirewall = 0 в DomainProfile.", System, High, LocalMachine, r"SOFTWARE\Policies\Microsoft\WindowsFirewall\DomainProfile", "EnableFirewall", Dword, "0", Reasoned, "Не является твиком производительности.", Some("Снижает сетевую защиту в доменной сети."), true),
        reg("firewall-disable-private", "Отключить брандмауэр: Private", "Отключает Defender Firewall для частного профиля.", "EnableFirewall = 0 в PrivateProfile.", System, High, LocalMachine, r"SOFTWARE\Policies\Microsoft\WindowsFirewall\PrivateProfile", "EnableFirewall", Dword, "0", Reasoned, "Не является твиком производительности.", Some("Снижает сетевую защиту в домашней или офисной сети."), true),
        reg("firewall-disable-public", "Отключить брандмауэр: Public", "Отключает Defender Firewall для публичного профиля.", "EnableFirewall = 0 в PublicProfile.", System, High, LocalMachine, r"SOFTWARE\Policies\Microsoft\WindowsFirewall\PublicProfile", "EnableFirewall", Dword, "0", Reasoned, "Не является твиком производительности.", Some("Существенно снижает защиту в публичных сетях."), true),
        reg("cpu-priority-separation", "Win32PrioritySeparation = 0x26", "Меняет баланс квантов CPU между активным окном и фоновыми задачами.", "Win32PrioritySeparation = 38 (0x26) в PriorityControl.", System, Experimental, LocalMachine, r"SYSTEM\CurrentControlSet\Control\PriorityControl", "Win32PrioritySeparation", Dword, "38", NoData, "Значение из WinOptimizer; универсального выигрыша FPS не подтверждено.", Some("Меняет глобальное планирование потоков Windows. Проверяйте 1% low и стабильность."), true),
        reg("csrss-cpu-priority", "CSRSS: CPU Priority Class = 3", "Меняет класс приоритета CPU для csrss.exe.", "CpuPriorityClass = 3 в IFEO\\csrss.exe\\PerfOptions.", System, Experimental, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\csrss.exe\PerfOptions", "CpuPriorityClass", Dword, "3", NoData, "Независимые замеры выигрыша не найдены.", Some("Меняет приоритет системного процесса. Нужна перезагрузка."), true),
        reg("csrss-io-priority", "CSRSS: I/O Priority = 3", "Меняет приоритет операций ввода-вывода для csrss.exe.", "IoPriority = 3 в IFEO\\csrss.exe\\PerfOptions.", System, Experimental, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\csrss.exe\PerfOptions", "IoPriority", Dword, "3", NoData, "Независимые замеры выигрыша не найдены.", Some("Меняет приоритет системного процесса. Нужна перезагрузка."), true),
        reg("spectre-meltdown-override", "Отключить часть mitigations Spectre/Meltdown", "Отключает часть аппаратных mitigations через FeatureSettingsOverride.", "FeatureSettingsOverride = 3. Маска FeatureSettingsOverrideMask задаётся отдельным параметром.", System, High, LocalMachine, r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "FeatureSettingsOverride", Dword, "3", NoData, "WinOptimizer помечает этот параметр как экспериментальный; влияние на производительность зависит от CPU и рабочей нагрузки.", Some("Снижает защиту от некоторых классов атак на спекулятивное выполнение. Не включайте без осознанной необходимости."), true),
        reg("spectre-meltdown-mask", "Маска mitigations Spectre/Meltdown", "Устанавливает маску применения FeatureSettingsOverride.", "FeatureSettingsOverrideMask = 3.", System, High, LocalMachine, r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "FeatureSettingsOverrideMask", Dword, "3", NoData, "Работает совместно с FeatureSettingsOverride.", Some("Меняет системные mitigations безопасности процессора."), true),
        reg("maintenance-off", "Отключить автоматическое обслуживание Windows", "Запрещает плановое обслуживание системы в простое.", "MaintenanceDisabled = 1 в Schedule\\Maintenance.", System, Moderate, LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\Maintenance", "MaintenanceDisabled", Dword, "1", Reasoned, "Уменьшает неожиданные фоновые задачи, но не ускоряет активную игру.", Some("Автоматические задачи обслуживания, включая часть диагностики и обслуживания накопителей, могут не запускаться."), true),
        reg("telemetry-off", "Минимизировать телеметрию Windows", "Устанавливает минимальный уровень диагностических данных.", "AllowTelemetry = 0 в DataCollection.", Privacy, Moderate, LocalMachine, r"SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", Dword, "0", Reasoned, "Настройка приватности; влияние на FPS отсутствует.", Some("Windows Home/Pro может игнорировать уровень 0 или трактовать его как минимально доступный."), true),
        reg("hibernate-off", "Отключить гибернацию", "Отключает сохранение состояния системы в файл гибернации.", "HibernateEnabled = 0 в Control\\Power.", System, Moderate, LocalMachine, r"SYSTEM\CurrentControlSet\Control\Power", "HibernateEnabled", Dword, "0", Reasoned, "Освобождает место hiberfil.sys, но не даёт прироста игровой производительности.", Some("Гибернация и связанные с ней сценарии быстрого запуска будут недоступны."), true),
        reg("autoplay-off", "Отключить автозапуск носителей", "Отключает автоматический запуск действий для подключённых носителей.", "DisableAutoplay = 1 в Explorer AutoplayHandlers.", System, Low, CurrentUser, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers", "DisableAutoplay", Dword, "1", Reasoned, "Настройка поведения оболочки и безопасности, не FPS.", None, false),
        reg("track-progs-off", "Не отслеживать запуски программ в меню «Пуск»", "Запрещает Windows сохранять список часто запускаемых программ.", "Start_TrackProgs = 0.", Privacy, Low, CurrentUser, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackProgs", Dword, "0", Reasoned, "Настройка приватности; на производительность почти не влияет.", None, false),
        reg("input-ink-collection-off", "Отключить сбор данных рукописного ввода", "Ограничивает сбор данных рукописного ввода.", "RestrictImplicitInkCollection = 1.", Privacy, Low, CurrentUser, r"Software\Microsoft\InputPersonalization", "RestrictImplicitInkCollection", Dword, "1", Reasoned, "Настройка приватности; на скорость не влияет.", None, false),
        reg("input-text-collection-off", "Отключить сбор данных текстового ввода", "Ограничивает сбор данных персонализации текста.", "RestrictImplicitTextCollection = 1.", Privacy, Low, CurrentUser, r"Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", Dword, "1", Reasoned, "Настройка приватности; на скорость не влияет.", None, false),
        reg("input-contacts-harvest-off", "Отключить сбор контактов для ввода", "Запрещает сбор контактов для персонализации ввода.", "HarvestContacts = 0 в TrainedDataStore.", Privacy, Low, CurrentUser, r"Software\Microsoft\InputPersonalization\TrainedDataStore", "HarvestContacts", Dword, "0", Reasoned, "Настройка приватности; на скорость не влияет.", None, false),
        reg("llmnr-off", "Отключить LLMNR", "Отключает многоадресное разрешение имён в локальной сети.", "EnableMulticast = 0 в DNSClient policy.", Network, Moderate, LocalMachine, r"SOFTWARE\Policies\Microsoft\Windows NT\DNSClient", "EnableMulticast", Dword, "0", Reasoned, "Уменьшает риск перехвата имён в локальной сети.", Some("Устройства, обнаруживаемые только через LLMNR, могут перестать находиться по имени."), true),
        reg("maps-autoupdate-off", "Отключить автообновление офлайн-карт", "Запрещает автоматическое обновление офлайн-карт Windows.", "AutoUpdateEnabled = 0 в SYSTEM\\Maps.", System, Low, LocalMachine, r"SYSTEM\Maps", "AutoUpdateEnabled", Dword, "0", Reasoned, "Уменьшает фоновые загрузки, если офлайн-карты используются.", None, true),
        reg("store-autodownload-off", "Отключить автообновление Microsoft Store", "Запрещает автоматическую загрузку обновлений приложений Store.", "AutoDownload = 2 в политике WindowsStore.", System, Moderate, LocalMachine, r"SOFTWARE\Policies\Microsoft\WindowsStore", "AutoDownload", Dword, "2", Reasoned, "Уменьшает фоновые загрузки приложений.", Some("Обновления приложений Store придётся запускать вручную."), true),
        reg("feedback-prompts-off", "Отключить запросы обратной связи Windows", "Убирает периодические запросы Windows оценить систему.", "NumberOfSIUFInPeriod = 0.", Privacy, Low, CurrentUser, r"SOFTWARE\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", Dword, "0", Reasoned, "Убирает всплывающие опросы; на производительность не влияет.", None, false),
        reg("chrome-startup-boost-off", "Отключить Startup Boost в Chrome", "Запрещает Chrome предварительно запускаться в фоне.", "StartupBoostEnabled = 0 в политике Chrome.", System, Low, LocalMachine, r"SOFTWARE\Policies\Google\Chrome", "StartupBoostEnabled", Dword, "0", Reasoned, "Освобождает ресурсы после закрытия браузера; первый запуск может быть медленнее.", None, true),
        reg("chrome-background-mode-off", "Отключить фоновые процессы Chrome", "Запрещает Chrome продолжать работу после закрытия окна.", "BackgroundModeEnabled = 0 в политике Chrome.", System, Low, LocalMachine, r"SOFTWARE\Policies\Google\Chrome", "BackgroundModeEnabled", Dword, "0", Reasoned, "Убирает фоновые процессы Chrome после закрытия окон.", None, true),
        reg("edge-startup-boost-off", "Отключить Startup Boost в Edge", "Запрещает Edge предварительно запускаться в фоне.", "StartupBoostEnabled = 0 в политике Edge.", System, Low, LocalMachine, r"SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", Dword, "0", Reasoned, "Освобождает ресурсы после закрытия браузера; первый запуск может быть медленнее.", None, true),
        reg("edge-background-mode-off", "Отключить фоновые процессы Edge", "Запрещает Edge продолжать работу после закрытия окна.", "BackgroundModeEnabled = 0 в политике Edge.", System, Low, LocalMachine, r"SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", Dword, "0", Reasoned, "Убирает фоновые процессы Edge после закрытия окон.", None, true),
    ]
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogValidationError {
    DuplicateId(String),
    InvalidId(String),
    InvalidKeyPath(String),
    InvalidValueName(String),
    InvalidValue(String),
}

impl std::fmt::Display for CatalogValidationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateId(id) => write!(formatter, "повторяющийся ID: {id}"),
            Self::InvalidId(id) => write!(formatter, "некорректный ID: {id}"),
            Self::InvalidKeyPath(id) => write!(formatter, "некорректный путь реестра у {id}"),
            Self::InvalidValueName(id) => write!(formatter, "некорректное имя значения у {id}"),
            Self::InvalidValue(id) => write!(formatter, "некорректное значение у {id}"),
        }
    }
}

impl std::error::Error for CatalogValidationError {}

pub fn validate_catalog(items: &[Tweak]) -> Result<(), CatalogValidationError> {
    let mut ids = std::collections::HashSet::with_capacity(items.len());
    for item in items {
        validate_tweak(item)?;
        if !ids.insert(item.id) {
            return Err(CatalogValidationError::DuplicateId(item.id.into()));
        }
    }
    Ok(())
}

pub fn validate_tweak(item: &Tweak) -> Result<(), CatalogValidationError> {
    if item.id.is_empty()
        || !item
            .id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(CatalogValidationError::InvalidId(item.id.into()));
    }

    if item.key_path.is_empty()
        || item.key_path.starts_with('\\')
        || item.key_path.ends_with('\\')
        || item.key_path.split('\\').any(|part| {
            part.is_empty() || part == "." || part == ".." || part.contains('/')
        })
    {
        return Err(CatalogValidationError::InvalidKeyPath(item.id.into()));
    }

    if item.value_name.is_empty()
        || item.value_name.contains('\\')
        || item.value_name.contains('/')
    {
        return Err(CatalogValidationError::InvalidValueName(item.id.into()));
    }

    if matches!(item.value_type, ValueType::Dword) && item.enabled_data.parse::<u32>().is_err() {
        return Err(CatalogValidationError::InvalidValue(item.id.into()));
    }

    Ok(())
}

#[cfg(test)]
mod catalog_validation_tests {
    use super::{catalog, validate_catalog};

    #[test]
    fn built_in_catalog_has_unique_ids_and_safe_registry_paths() {
        let items = catalog();
        assert_eq!(items.len(), 90);
        assert!(validate_catalog(&items).is_ok());
    }
}
