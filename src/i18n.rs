//! Translate only at the UI boundary. Keep configuration and journal keys stable.
use std::borrow::Cow;

// Keep map labels separate from translations of user-supplied node names.
pub fn city(name: &str) -> String {
    if !crate::config::get().appearance.english {
        return name.replace('_', " ");
    }
    match name {
        "Москва" => "Moscow",
        "Берлин" => "Berlin",
        "Таллин" => "Tallinn",
        "Никосия" => "Nicosia",
        "Южный_полюс" => "South Pole",
        "Токио" => "Tokyo",
        "Вильнюс" => "Vilnius",
        "Вашингтон" => "Washington",
        "Анкара" => "Ankara",
        "Берн" => "Bern",
        "Ереван" => "Yerevan",
        "Рим" => "Rome",
        "Варшава" => "Warsaw",
        "Душанбе" => "Dushanbe",
        "Род-Таун" => "Road Town",
        "Прага" => "Prague",
        "Париж" => "Paris",
        "Каир" => "Cairo",
        "Минск" => "Minsk",
        "Вена" => "Vienna",
        "Ханой" => "Hanoi",
        "Абу-Даби" => "Abu Dhabi",
        "Стокгольм" => "Stockholm",
        "Пекин" => "Beijing",
        "Лондон" => "London",
        "Киев" => "Kyiv",
        "Рейкьявик" => "Reykjavik",
        "Тирана" => "Tirana",
        "Лиссабон" => "Lisbon",
        "Амстердам" => "Amsterdam",
        "Оттава" => "Ottawa",
        "Хельсинки" => "Helsinki",
        "Мадрид" => "Madrid",
        "Осло" => "Oslo",
        "Копенгаген" => "Copenhagen",
        "Рига" => "Riga",
        "Тбилиси" => "Tbilisi",
        "Астана" => "Astana",
        "Брюссель" => "Brussels",
        "Бухарест" => "Bucharest",
        "Сингапур" => "Singapore",
        "Сеул" => "Seoul",
        "София" => "Sofia",
        "Будапешт" => "Budapest",
        "Бразилиа" => "Brasilia",
        "Канберра" => "Canberra",
        "Нью-Дели" => "New Delhi",
        "Дублин" => "Dublin",
        "Кишинёв" => "Chisinau",
        "Белград" => "Belgrade",
        "Ташкент" => "Tashkent",
        "Баку" => "Baku",
        "Братислава" => "Bratislava",
        "Афины" => "Athens",
        _ => name,
    }
    .into()
}

pub fn connections_caption(active: usize, count: usize) -> String {
    if crate::config::get().appearance.english {
        format!("Servers: {active} · Connections: {count}")
    } else {
        format!("Серверов: {active} · Соединений: {count}")
    }
}

pub fn tr(s: &str) -> Cow<'_, str> {
    if crate::config::get().appearance.english {
        english(s)
    } else {
        Cow::Borrowed(s)
    }
}

fn literal(s: &str) -> Option<&'static str> {
    Some(match s {
    "Маршруты" => "Routing",
    "Маршруты  ▾" => "Routes  ▾",
    "Группы · просмотр  ▾" => "Groups · view  ▾",
    "Авто / Вручную" => "Auto / Manual",
    "По группам" => "By group",
    "Управление маршрутизацией" => "Routing mode",
    "Управление в режиме «Авто / Вручную»" => "Control in Auto / Manual mode",
    "Права для групп задаются на вкладке «Маршруты»." => "Set group permissions on the Routing tab.",
    "Группа верхней панели и глобуса" => "Group for the header and globe",
    "Разрешить переключение групп Selector" => "Allow changes to Selector groups",
    "Трафик и подключения всех серверов" => "Traffic and connections for all servers",
    "Анимация глобуса" => "Animate the globe",
    "Клиент" => "Client",
    "Опрос /connections только при открытой панели." => "Poll /connections only while the panel is open.",
    "Селектор и права задаются в разделе «Подключение»." => "Set the selector and permissions in Connection.",
    "Глобус" => "Globe",
    "Сначала обновите данные Mihomo" => "Refresh Mihomo first",
    "Нет данных /connections" => "No /connections data",
    "× соединения · ↓ приём · ↑ передача, Мбит/с" => "× connections · ↓ download · ↑ upload, Mbps",
    "Группа и направление трафика" => "Group and traffic destination",
    "Изменить маршрут группы для всех устройств?" => "Change this group's route for all devices?",
    "Балансировка нагрузки" => "Load balancing",
    "Проверьте интерфейсы WAN и LAN в OpenWrt."=>"Check WAN and LAN interfaces in OpenWrt.",
    "Для замера Pulse открывает доступ на 25 секунд." => "Pulse enables access for 25 seconds per test.",
    "Только готовые зашифрованные архивы с роутера." => "Only existing encrypted archives from the router.",
    "Сохранять резервные копии на этом ПК" => "Save router backups on this PC",
    "Разрешать прямые TCP-замеры только с этого компьютера к адресам и портам VPN-серверов? При каждом замере Pulse добавит временное правило OpenWrt на 25 секунд." => "Allow direct TCP probes from this computer only to VPN server addresses and ports? Pulse will add a temporary OpenWrt rule for 25 seconds per test.",
    "Синхронизация копий восстановлена" => "Backup sync restored",
    "Не удалось получить резервные копии" => "Backup sync failed",
    "Нет доступа к прямым замерам TCP" => "Direct TCP probes unavailable",

    "Сверьте отпечаток SSH с ключом роутера. Доверять этому ключу?" => "Verify this fingerprint against the router SSH key. Trust it?",
    "IP роутера или URL контроллера" => "Router IP or controller URL",
    "OpenWrt по SSH или API Mihomo" => "OpenWrt via SSH or Mihomo API",
    "Пароль SSH · root" => "SSH password · root",
    "Pulse подключит Mihomo и метрики OpenWrt." => "Pulse will connect to Mihomo and OpenWrt metrics.",
    "Введите IP без http:// для подключения по SSH." => "For SSH enter an IP address without http://.",
    "Данные подключения защищены Windows." => "Credentials are protected by Windows.",
    "Используется основное подключение по SSH." => "Using your primary SSH connection.",
    "IP роутера" => "Router IP",
    "Для TCP нужен расширенный адаптер." => "TCP requires the extended adapter.",
    "OpenWrt подключён по SSH · метрики доступны" => "OpenWrt connected via SSH · metrics available",
    "Укажите IP роутера на первом шаге." => "Enter the router IP in step one.",
    "Введите пароль SSH" => "Enter an SSH password",
    "Проверьте пароль SSH пользователя root" => "Check the SSH password for root",
    "Нет связи по SSH" => "SSH connection failed",
    "Ключ SSH изменился. Подключение отклонено." => "SSH host key changed. Connection refused.",
    "Проверьте OpenClash и порт Mihomo" => "Check OpenClash and the Mihomo port",
    "Нет метрик OpenWrt. Проверьте Lua и LuCI." => "OpenWrt metrics unavailable. Check Lua and LuCI.",
    "Тайм-аут SSH" => "SSH timeout",
    "Подключение отменено" => "Connection cancelled",
    "Не удалось сохранить отпечаток SSH" => "Unable to save the SSH fingerprint",
    "Подтвердите ключ SSH в настройках" => "Verify the SSH key in Settings",
    "Адрес SSH не совпадает" => "SSH address mismatch",
    "Функция требует расширенного адаптера" => "Extended adapter required",

    "Версия установщика не совпадает с описанием"=>"Installer version does not match the manifest",
    "Установить из файла…" => "Install from file…",
    "Проверить обновления на GitHub" => "Check for updates on GitHub",
    "Проверять GitHub при запуске и ежедневно" => "Check GitHub at startup and daily",
    "Проверяем GitHub…" => "Checking GitHub…",
    "Загружаем обновление…" => "Downloading update…",
    "Доступно обновление Pulse" => "Pulse update available",
    "Для загрузки откройте меню Pulse в трее." => "Open the Pulse tray menu to download.",
    "Установлена актуальная версия Pulse." => "Pulse is up to date.",
    "Скачать установщик с GitHub? Перед установкой Pulse запросит подтверждение." => "Download the installer from GitHub? Pulse will ask again before installation.",
    "Не удалось изменить настройку обновлений." => "Could not save your update preference.",
    "Не удалось проверить обновление." => "Could not verify the update.",
    "GitHub ограничил доступ. Повторите проверку позже или установите обновление из файла." => "GitHub restricted access. Try again later or install from a file.",
    "GitHub недоступен. Повторите попытку позже." => "GitHub is unavailable. Try again later.",
    "Неверные данные релиза GitHub." => "Invalid GitHub release.",
    "Обновление не прошло проверку целостности." => "Update integrity check failed.",
    "Не удалось сохранить обновление." => "Could not save the update.",
    "Выберите Pulse-update.json на локальном диске" => "Select Pulse-update.json on a local drive",
    "Некорректное описание обновления" => "Invalid update manifest",
    "Эта версия Pulse уже установлена или устарела" => "This version of Pulse is already installed or older",
    "Файл установки недоступен" => "Installer unavailable",
    "Размер или SHA-256 файла установки не совпадает" => "Installer size or SHA-256 does not match",
    "Не удалось вычислить SHA-256" => "Could not compute SHA-256",
    "Не удалось запустить установщик" => "Could not start the installer",
    "Список TCP пуст" => "No TCP targets",
    "Неверные адреса TCP" => "Invalid TCP addresses",
    "Имена TCP не совпадают с группой" => "TCP names do not match the group",
    "В группе нет серверов" => "Group has no servers",
    "Нет совместимого селектора. Доступен только просмотр." => "No compatible selector. View only.",
    "Селектор не подходит для выбранной группы." => "The selector is incompatible with this group.",

 "Ждём"=>"Waiting",
 "Ждём адреса от роутера · ~ последний замер"=>"Waiting for targets · ~ last reading",
        "Нет времени работы роутера" => "Router uptime missing",
        "Адаптер не поддерживает TCP. Отключите проверку." => "TCP unavailable on this adapter. Disable TCP checks.",
        "Включена имитация Fail-Open. Сеть не менялась." => "Fail-open simulation started. Network unchanged.",
        "Имитация Fail-Open завершена." => "Fail-open simulation ended.",
        "Сработал Fail-Open. Трафик может идти напрямую без VPN." => "Fail-open active. Traffic may bypass the VPN.",
        "Роутер вернулся к штатным правилам маршрутизации." => "The router is using its regular routing rules again.",
        " [ошибка уведомления Windows]" => " [Windows notification failed]",
        "Windows подтвердила показ уведомления." => "Windows confirmed notification delivery.",
        "Проверка уведомлений" => "Notification test",
        "Проверка уведомлений Pulse прошла успешно." => "Pulse notifications are working.",
        "Журнал Pulse" => "Pulse log",
        "Сервисы недоступны" => "Services down",
        "Сервисы восстановлены" => "Services back online",
        "Нет связи с роутером" => "Router unreachable",
        "Проверьте подключение к локальной сети и доступность API роутера." => "Check your network connection and the router API.",
        "Связь с роутером восстановлена" => "Router reconnected",
        "Монитор снова получает данные роутера." => "Router data is available again.",
        "Роутер перезагрузился" => "Router restarted",
        "Роутер снова доступен. Проверяем состояние сети." => "The router is back online. Checking connectivity.",
        "Сильный нагрев CPU" => "Critical CPU temperature",
        "Высокая температура CPU" => "High CPU temperature",
        "CPU остыл" => "CPU cooled down",
        "Нет показаний CPU" => "CPU temperature missing",
        "Датчик температуры недоступен." => "Temperature sensor unavailable.",
        "Датчик CPU доступен" => "CPU sensor online",
        "Показания температуры восстановлены." => "Temperature readings are available again.",
        "Ошибка Fail-Open" => "Fail-open error",
        "Проверьте службу аварийной маршрутизации." => "Check the emergency routing service.",
        "Fail-Open работает" => "Fail-open ready",
        "Контроль аварийной маршрутизации восстановлен." => "Emergency routing monitoring resumed.",
        "Аварийный режим" => "Fail-open active",
        "Штатная маршрутизация" => "Normal routing",
        "Мало оперативной памяти" => "Low available RAM",
        "Память освобождена" => "RAM recovered",
        "Хранилище заполнено" => "Low storage",
        "Место освобождено" => "Storage recovered",
        "На порту WAN нет соединения. Проверьте кабель." => "WAN link down. Check the cable.",
        "Нет маршрута IPv4 через WAN." => "No IPv4 route through WAN.",
        "Проверки HTTPS через WAN не прошли. Возможен сбой DNS или провайдера." => "WAN HTTPS checks failed. Check DNS or your ISP.",
        "Нет доступа в интернет" => "Internet offline",
        "Интернет восстановлен" => "Internet restored",
        "Роутер снова выходит в интернет через WAN." => "The router is online via WAN again.",
        "Mihomo не отвечает" => "Mihomo not responding",
        "Проверьте доступность API Mihomo и профиль VPN." => "Check the Mihomo API and VPN profile.",
        "Связь с Mihomo восстановлена" => "Mihomo reconnected",
        "Данные VPN снова доступны." => "VPN data is available again.",
        "Выбранный вручную сервер не отвечает. Автопереключение отключено." => "The pinned server is down. Auto switching is off.",
        "Нет доступных серверов в группе или текущий узел недоступен." => "The current node or the whole group is unavailable.",
        "VPN недоступен" => "VPN unavailable",
        "VPN восстановлен" => "VPN restored",
        "Активный сервер снова отвечает." => "The active server is responding again.",
        "Температура от 50 до 100 °C" => "Temperature must be 50–100 °C",
        "Свободная память от 1 до 4096 МиБ" => "Free RAM must be 1–4096 MiB",
        "Заполнение диска от 50 до 99%" => "Disk usage must be 50–99%",
        "Задержка от 100 до 10000 мс" => "Latency must be 100–10000 ms",
        "Проверка своих сайтов каждые 60–3600 с" => "Custom site interval must be 60–3600 s",
        "Можно выбрать до 12 сервисов" => "Choose up to 12 services",
        "Недопустимый символ в названии" => "Invalid character in name",
        "Введите домен без пути, например example.org" => "Enter a domain without a path, e.g. example.org",
        "Домен уже добавлен" => "Domain already added",
        "Название сервиса от 1 до 32 символов" => "Service names must be 1–32 characters",
        "Названия сервисов должны отличаться" => "Service names must be unique",
        "Интервал TCP от 60 до 3600 секунд" => "TCP interval must be 60–3600 s",
        "Интервал от 2 до 3600 секунд" => "Interval must be 2–3600 s",
        "Нужны разные имена WAN и LAN" => "Use different WAN and LAN names",
        "Сначала подключите OpenWrt" => "Connect OpenWrt first",
        "Профиль разрешает только просмотр" => "This profile is read-only",
        "Выберите группу" => "Select a group",
        "Профиль ещё не загружен" => "Profile not loaded yet",
        "Некорректный размер профиля" => "Invalid profile size",
        "Windows не смогла защитить профиль" => "Windows could not protect this profile",
        "Не удалось расшифровать профиль в этой учётной записи Windows" => "Cannot decrypt the profile with this Windows account",
        "Нет доступа к файлу профиля" => "Cannot access the profile file",
        "Профиль повреждён" => "Corrupt profile",
        "Не найден запуск подключения" => "Connection launcher missing",
        "Не найден путь программы" => "Application path not found",
        "Не удалось изменить автозапуск Pulse" => "Could not change Pulse startup settings",
        "Ошибка формата профиля" => "Invalid profile format",
        "Не удалось записать профиль" => "Could not write profile",
        "Не удалось заменить профиль" => "Could not replace profile",
        "Группа VPN не найдена" => "VPN group not found",
        "Некорректная группа" => "Invalid group",
        "Нет группы Selector" => "Selector group missing",
        "Нет выбранного узла" => "No node selected",
        "Нет серверов" => "No servers",
        "Нет доступных серверов" => "No servers available",
        "Нет свежего замера" => "No recent data",
        "Сервер не отвечает" => "Server not responding",
        "Ожидание проверки" => "Awaiting check",
        "Высокая задержка" => "High latency",
        "Сервер доступен" => "Server online",
        "Сбой" => "Failed",
        "Pulse   ·   Карта VPN   ·   ДЕМО" => "Pulse   ·   VPN map   ·   DEMO",
        "Pulse   ·   Карта узлов" => "Pulse   ·   Node map",
        "Назад   ×" => "Back   ×",
        "Нет метки активного сервера" => "No marker for active server",
        "Сбросить вид" => "Reset view",
        "Метки условны   ·   Вращайте мышью   ·   Масштаб колесом" => "Approximate locations   ·   Drag to rotate   ·   Scroll to zoom",
        "Последний замер HTTPS" => "Latest HTTPS check",
        "Задержка по данным Mihomo" => "Latency from Mihomo",
        "≤ 350 мс" => "≤ 350 ms",
        "> 350 мс" => "> 350 ms",
        "Нет замера" => "No data",
        "Точки по столицам. Антарктида — Южный полюс." => "Markers show capitals. Antarctica uses the South Pole.",
        "Пакеты показывают общую нагрузку WAN." => "Packets reflect total WAN traffic.",
        "Показаны только узлы с распознанным флагом." => "Only nodes with recognized flags are shown.",
        "Серверы   ·   Выберите для фокуса" => "Servers   ·   Select to focus",
        "Сбой сервисов" => "Service outage",
        "выкл." => "off",
        "вкл." => "on",
        "Настройки сохранены. Запустите Pulse заново." => "Settings saved. Restart Pulse.",
        "Подключение…" => "Connecting…",
        "Нет интернета" => "Internet down",
        "Интернет доступен" => "Internet online",
        "WAN не проверен" => "WAN unchecked",
        "Fail-Open · трафик может идти напрямую без VPN" => "Fail-open · traffic may bypass the VPN",
        "Возврат к VPN · возможен прямой трафик" => "Reconnecting to VPN · traffic may go directly",
        "Вручную" => "Manual",
        "Авто" => "Auto",
        "Pulse · Смена сервера" => "Pulse · Switch server",
        "Показать монитор" => "Show monitor",
        "История роутера" => "Router history",
        "Проверить сайт" => "Check site",
        "Проверить уведомления" => "Test notifications",
        "Журнал Windows" => "Windows log",
        "Вращение глобуса" => "Rotate globe",
        "Настройки\tF1" => "Settings\tF1",
        "Демо · Сбой сервисов\tF2" => "Demo · Service outage\tF2",
        "Демо · Fail-Open\tF3" => "Demo · Fail-open\tF3",
        "Выход" => "Exit",
        "Mihomo · Подключение установлено" => "Mihomo · Connected",
        crate::endpoint::BAD_URL => "Enter an HTTPS address with a port number",
        "Некорректный ответ Mihomo" => "Invalid Mihomo response",
        "Нет групп Mihomo" => "No Mihomo groups",
        "Тайм-аут Mihomo" => "Mihomo timeout",
        "HTTP только для 127.0.0.1" => "HTTP requires localhost",
        "Ошибка сертификата TLS" => "TLS certificate error",
        "Не найден адрес Mihomo" => "Cannot resolve Mihomo host",
        "Нет связи с Mihomo" => "Mihomo unreachable",
        "Проверьте домен" => "Check domain",
        "API Mihomo не найден" => "Mihomo API not found",
        "API роутера не найден" => "Router API not found",
        "Не найден адрес роутера" => "Cannot resolve router host",
        "Тайм-аут роутера" => "Router timeout",
        "Ошибка HTTP Mihomo" => "Mihomo HTTP error",
        "Ошибка HTTP роутера" => "Router HTTP error",
        "Доступ запрещён · ключ" => "Access denied · check key",
        "Проверьте ключ роутера" => "Check router key",
        "Некорректный ответ роутера" => "Invalid router response",
        "Ожидался объект API роутера" => "Expected a router API object",
        "Некорректный ключ" => "Invalid key",
        "Перенаправление запрещено" => "Redirect blocked",
        "Ответ больше 8 МиБ" => "Response exceeds 8 MiB",
        "Выбор недоступен" => "Selection unavailable",
        "TCP с ПК" => "TCP from PC",
        "Свои сайты" => "Custom sites",
        "RAM, МиБ" => "RAM, MiB",
        "Диск, %" => "Disk, %",
        "Сайты, мс" => "Sites, ms",
        "Мониторинг" => "Monitoring",
        "Сервисы" => "Services",
        "Уведомления Windows" => "Windows notifications",
        "Интернет" => "Internet",
        "Роутер" => "Router",
        "По умолчанию" => "Defaults",
        "Подключение" => "Connection",
        "Добавить" => "Add",
        "+  Выбрать сервис" => "+  Choose service",
        "Интервалы проверки, сек." => "Check intervals, seconds",
        "Пороги" => "Thresholds",
        "RAM — свободно, диск — занято, задержка меняет цвет." => "Free RAM, used disk space and latency color threshold.",
        "Сервисы на главном экране" => "Dashboard services",
        "Нажмите на название для замены или на ×, чтобы убрать." => "Click a name to replace it or × to remove it.",
        "Выберите готовую проверку или добавьте свой сайт." => "Choose an existing check or add a custom site.",
        "Название сайта" => "Site name",
        "Домен, например gitlab.com" => "Domain, e.g. gitlab.com",
        "Свой сайт проверяем напрямую и через VPN. Показываем VPN." => "Sites are tested directly and via VPN. VPN results are shown.",
        "Чтобы добавить свой сайт, освободите одно место." => "Remove one service to make room for a custom site.",
        "Для своего сайта заполните оба поля и нажмите «Добавить»." => "Fill in both fields and click Add.",
        "Уведомления отключены. Запись в журнал продолжается." => "Notifications off. Events are still logged.",
        "Изменения вступят в силу после перезапуска Pulse." => "Changes take effect when Pulse restarts.",
        "Выберите сервис или нажмите «По умолчанию»." => "Select a service or click Defaults.",
        "Перейти к подключению и отменить несохранённые изменения?" => "Discard unsaved changes and open connection settings?",
        "Вернуть все стандартные сервисы и убрать свои сайты?" => "Restore defaults and remove your custom sites?",
        "Введите название сайта, например GitLab." => "Enter a site name, e.g. GitLab.",
        "Введите домен без пути, например gitlab.com" => "Enter a domain only, e.g. gitlab.com",
        "Сначала уберите один из 12 сервисов кнопкой ×." => "Click × to remove one of the 12 services first.",
        "Пока нет готовых проверок. Добавьте свой сайт ниже." => "No checks available. Add a custom site below.",
        "Pulse · ДЕМО" => "Pulse · DEMO",
        "Нет данных OpenWrt" => "No OpenWrt data",
        "Статус Fail-Open неизвестен" => "Fail-open status unknown",
        "Ошибка команды" => "Command failed",
        "Демо · Напрямую без VPN" => "Demo · Direct, no VPN",
        "Напрямую без VPN" => "Direct, no VPN",
        "LAN и Wi-Fi   ·   Резервный DNS" => "LAN and Wi-Fi   ·   Backup DNS",
        "Mihomo снова отвечает" => "Mihomo is responding again",
        "Mihomo недоступен" => "Mihomo unavailable",
        "Так выглядит переход на прямой маршрут." => "This simulates a switch to direct routing.",
        "Аварийный режим включён на роутере." => "The router is in fail-open mode.",
        "Настройки вашей сети не менялись." => "Your network settings are unchanged.",
        "Сайты могут видеть ваш обычный IP." => "Sites may see your regular IP address.",
        "Нажмите F3 ещё раз, чтобы вернуться" => "Press F3 again to return",
        "Режим определяет роутер. Pulse" => "The router controls routing. Pulse",
        "к обычному экрану демонстрации." => "to the normal demo screen.",
        "продолжает наблюдать за подключением." => "continues monitoring your connection.",
        "TCP · ПК" => "TCP · PC",
        "Нет данных" => "No data",
        "Выкл." => "Off",
        "Задержка" => "Latency",
        "Данные Mihomo" => "Mihomo data",
        "Доступны" => "Online",
        "Мбит/с" => "Mbps",
        "Порт 1 Гбит/с" => "Port 1 Gbps",
        "Скорость н/д" => "Speed N/A",
        "Нет связи" => "Offline",
        "−60 с" => "−60 s",
        "Диск" => "Disk",
        "Последняя задержка от контроллера Mihomo" => "Latest latency from Mihomo",
        "Нет замера · данные ещё не получены или устарели" => "No data yet or the last sample has expired",
        "Точка — доступность. Янтарное время — от 1 с." => "Dot shows status. Amber indicates high latency.",
        "Проверка интернета напрямую с роутера" => "Direct internet check from router",
        "по местному времени" => "local time",
        "Сумма принятого и отправленного трафика" => "Total uploaded and downloaded traffic",
        "TCP с ПК до порта VPN-сервера" => "TCP from PC to VPN server port",
        "HTTPS с роутера через VPN до контрольного сайта" => "HTTPS via VPN from the router to the test site",
        "↓ Приём и ↑ передача со стороны роутера · до 60 с" => "↓ Received and ↑ sent by router · last 60 s",
        "Загрузка и температура процессора" => "CPU usage and temperature",
        "Возврат к VPN" => "Restoring VPN",
        "Проверка Mihomo" => "Checking Mihomo",
        "Сбой Fail-Open" => "Fail-open error",
        "Нет данных о режиме" => "Mode unknown",
        "Штатный режим" => "Normal",
        "Свернуть список" => "Collapse list",
        "Все серверы" => "All servers",
        "Успешные HTTPS-проверки · до 20 последних" => "Successful HTTPS checks · last 20 samples",
        "TCP · Соединение с ПК до порта узла" => "TCP · PC to node port",
        "HTTPS · Проверка через узел с роутера" => "HTTPS · Router via node",
        "TCP не поддерживается адаптером" => "TCP unsupported by adapter",
        "Проверка TCP отключена" => "TCP checks disabled",
        "Открыть журнал · Ctrl+L" => "Open log · Ctrl+L",
        "Управление отключено в настройках" => "Controls disabled in settings",
        "Настройки подключения · F1" => "Connection settings · F1",
        "Сервер изменился. Повторите проверку." => "Server changed. Run the check again.",
        "Проверка уже выполняется другим клиентом" => "Another client is already checking",
        "Не удалось согласовать проверку на роутере." => "Router probe coordination unavailable.",
        "Недавний результат с роутера (до 10 с)." => "Recent router result (up to 10 s old).",
        "VPN проверяет другой ПК" => "VPN check on another PC",
        "Проверить VPN через роутер · F5" => "Check VPN from router · F5",
        "Обновить данные Mihomo · F5" => "Refresh Mihomo data · F5",
        "TCP · Соединение с портом сервера с ПК" => "TCP · PC to server port",
        "HTTPS · Запрос через VPN с роутера, до 5 с" => "HTTPS · Router via VPN, 5 s timeout",
        "Ошибка последней проверки Mihomo" => "Latest Mihomo check failed",
        "Для выбора сервера включите «Вручную»" => "Switch to Manual to select a server",
        "Сбой HTTPS через VPN · лимит проверки 5 с" => "HTTPS via VPN failed · 5 s timeout",
        "У сервера ещё нет результата HTTPS" => "No HTTPS data for this server yet",
        "Ручной выбор" => "Manual",
        "Только просмотр" => "Read-only",
        "Настройки" => "Settings",
        "Читаем…" => "Reading…",
        "Проверить" => "Check",
        "Обновить" => "Refresh",
        "Журнал" => "Log",
        "Сервер" => "Server",
        "⌃  Свернуть" => "⌃  Collapse",
        "⌄  Развернуть" => "⌄  Expand",
        "Обновление…" => "Refreshing…",
        "↻  Обновить" => "↻  Refresh",
        "↻  Проверить VPN" => "↻  Check VPN",
        "Стабильность" => "Stability",
        "Нет статуса автовыбора" => "Auto status unknown",
        "Нет замеров" => "No samples",
        "История Mihomo · новые справа" => "Mihomo history · latest on right",
        "Плановые HTTPS-проверки · новые справа" => "Scheduled HTTPS checks · latest on right",
        "По результатам последних замеров узла" => "Based on recent node checks",
        "Нет данных о стабильности от роутера" => "No stability data from router",
        "Проверка" => "Checked",
        "Метрики OpenWrt" => "OpenWrt metrics",
        "Нужен совместимый адаптер. Укажите адрес без пути." => "Requires a compatible adapter. Enter a URL without a path.",
        "Адрес адаптера" => "Adapter URL",
        "Ключ API адаптера" => "Adapter API key",
        "Интерфейс WAN" => "WAN interface",
        "Интерфейс LAN" => "LAN interface",
        "При включении ПК проверяет адреса VPN из адаптера." => "Allow this PC to check VPN endpoints from the adapter.",
        "Укажите адрес API Mihomo." => "Enter your Mihomo API address.",
        "Адрес контроллера" => "Controller URL",
        "Ключ API" => "API key",
        "Для другого устройства используйте HTTPS." => "Use HTTPS for remote devices.",
        "если требуется" => "optional",
        "Группа серверов" => "Server group",
        "Управление" => "Control",
        "Pulse не будет менять выбранный сервер." => "Pulse will not change the selected server.",
        "Обновлять каждые" => "Refresh every",
        "сек." => "sec",
        "Ключ хранится на этом ПК под защитой Windows." => "Windows protects your key on this PC.",
        "Проверяем…" => "Checking…",
        "Введите адрес адаптера OpenWrt." => "Enter your OpenWrt adapter URL.",
        "Укажите разные интерфейсы для WAN и LAN." => "Choose different WAN and LAN interfaces.",
        "Проверяем доступ к метрикам…" => "Checking access to metrics…",
        "Проверка прервана" => "Check interrupted",
        "Метрики доступны. Сохраните изменения." => "Metrics available. Save your changes.",
        "Получаем список групп…" => "Loading groups…",
        "Контроллер не вернул групп для мониторинга." => "The controller returned no groups to monitor.",
        "Заменить текущее подключение демонстрацией? Позже потребуется заново указать адрес и ключ." => "Replace this connection with the demo? You will need to re-enter the URL and key.",
        "Сначала проверьте подключение и выберите группу." => "Check the connection and choose a group first.",
        "Выберите селектор и подтвердите смену сервера." => "Choose a selector and allow server switching.",
        "Интервал опроса должен быть от 2 до 3600 секунд." => "Polling interval must be 2–3600 seconds.",
        "После сохранения останется только Mihomo." => "Only Mihomo will remain connected after saving.",
        "Сначала выберите группу управления типа Selector." => "Choose a Selector group for control first.",
        "Этот профиль работает только для просмотра. Изменение подключения, автозапуск и управление серверами недоступны." => "This profile is read-only. Connection settings, startup and server selection are unavailable.",
        "Pulse · Настройки" => "Pulse · Settings",
        "Подключиться" => "Connect",
        "Группа" => "Group",
        "Селектор" => "Selector",
        "Разрешить смену сервера для всей сети" => "Allow switching servers for the entire network",
        "Проверять TCP с этого компьютера" => "Run TCP checks from this PC",
        "Отключить" => "Disconnect",
        "Автозапуск" => "Start with Windows",
        "Уведомления" => "Notifications",
        "Открыть демо" => "Open demo",
        "Сохранить" => "Save",
        "←   Назад" => "←   Back",
        "Время истекло" => "Timed out",
        "Нет соединения" => "Connection failed",
        "Сбой TLS" => "TLS failure",
        "Ошибка сертификата" => "Certificate error",
        "Сбой VPN" => "VPN failure",
        "Нет ответа" => "No response",
        "Домен не входит в список разрешённых на роутере." => "Domain not allowed by the router.",
        "DNS не вернул адрес. Проверьте написание домена." => "DNS returned no address. Check the domain.",
        "Сбой проверки на роутере. Попробуйте ещё раз." => "Router check failed. Try again.",
        "Введите публичный домен, например example.com." => "Enter a public domain, e.g. example.com.",
        "Нет ответа от API роутера." => "No response from router API.",
        "Проверка сайта" => "Check site",
        "Имитация без сети. Введите домен или вставьте ссылку." => "Offline demo. Enter a domain or paste a link.",
        "Введите домен или ссылку. Проверяется главная страница." => "Enter a domain or paste a link to check its home page.",
        "Готовим пример проверки…" => "Preparing example…",
        "Проверяем через роутер…" => "Checking from router…",
        "Покажем пример сравнения двух маршрутов." => "Preview a comparison of both routes.",
        "Сравнение прямого соединения и VPN." => "Compare direct and VPN connections.",
        "Демонстрационные результаты. Сайт не запрашивался." => "Demo results. No request was sent.",
        "Результаты HTTPS-проверки с роутера." => "HTTPS results from the router.",
        "Напрямую" => "Direct",
        "Через VPN" => "Via VPN",
        "Текущий сервер" => "Current server",
        "Проверка…" => "Checking…",
        "Закрыть" => "Close",
        "вручную" => "manual",
        "авто" => "auto",
        "Б" => "B",
        "КиБ" => "KiB",
        "МиБ" => "MiB",
        "ГиБ" => "GiB",
        "ТиБ" => "TiB",
        "янв" => "Jan",
        "фев" => "Feb",
        "мар" => "Mar",
        "апр" => "Apr",
        "мая" => "May",
        "июн" => "Jun",
        "июл" => "Jul",
        "авг" => "Aug",
        "сен" => "Sep",
        "окт" => "Oct",
        "ноя" => "Nov",
        "дек" => "Dec",
        "Запрещён" => "Denied",
        "Тайм-аут" => "Timeout",
        "Сбой DNS" => "DNS failure",
        "Нет данных от OpenWrt" => "No OpenWrt data",
        "Проверяем соединение с роутером." => "Checking router connection.",
        "Опрос Mihomo продолжается независимо." => "Mihomo polling continues independently.",
        "F1   Настройки подключения" => "F1   Connection settings",
        "Время работы" => "Uptime",
        "OpenWrt   ·   Базовая телеметрия" => "OpenWrt   ·   Basic metrics",
        "Нет свежих данных" => "No recent data",
        "местн." => "local",
        "↗  Проверить сайт" => "↗  Check site",
        "Ожидание результатов проверок…" => "Waiting for check results…",
        "Копия роутера" => "Router backup",
        "Обновлено · UTC" => "Updated · UTC",
        "Копия на ПК" => "PC backup",
        "Срок истёк" => "Expired",
        "Ошибка обновления" => "Update failed",
        "Лимит исчерпан" => "Quota reached",
        "Проверена" => "Verified",
        "Подписка VPN" => "VPN subscription",
        "Трафик" => "Traffic",
        "Обновление" => "Updated",
        "Действует до" => "Expires",
        "События · UTC" => "Events · UTC",
        "События · Местное время" => "Events · Local time",
        "›  Весь журнал" => "›  Full log",
        "Нет событий от роутера" => "No router events",
        "Восстановлено" => "Restored",
        "Сервис" => "Service",
        "Система" => "System",
        "Переключение" => "Switched",
        "Выбор сервера" => "Server selection",
        "Информация" => "Info",
        "Копия" => "Backup",
        "Мониторинг роутера запущен" => "Router monitoring started",
        "Мониторинг запущен" => "Monitoring started",
        "Резервная копия создана" => "Backup created",
        "Создана на роутере" => "Created on router",
        "Подписка" => "Subscription",
        "Аварийный выход" => "Emergency routing",
        "Опрос API" => "API polling",
        "Замер устаревает" => "Data expires",
        "Вкл." => "On",
        "«Обновить» читает данные без запуска новой проверки." => "Refresh reads data without starting another check.",
        "Последние события" => "Recent events",
        "Местное время" => "Local time",
        "Событий пока нет" => "No events yet",
        "Все" => "All",
        "Сбои" => "Failures",
        "Восстановления" => "Recoveries",
        "‹  Монитор" => "‹  Monitor",
        "Открыть файл ↗" => "Open file ↗",
        "Windows   ·   Местное время" => "Windows   ·   Local time",
        "Роутер · UTC" => "Router · UTC",
        "Роутер · Местное" => "Router · Local",
        "Windows · Местное" => "Windows · Local",
        "Нет событий по выбранному фильтру" => "No events match this filter",
        "Время" => "Time",
        "Статус" => "Status",
        "Источник" => "Source",
        "Событие" => "Event",
        "В доступной истории нет записи о восстановлении" => "No recovery recorded in available history",
        "В доступной истории нет записи о начале сбоя" => "No failure start recorded in available history",
        "‹  Новее" => "‹  Newer",
        "Старее  ›" => "Older  ›",
        "Не отвечает" => "No response",
        "Доступ в интернет восстановлен" => "Internet restored",
        "Нет ответа от Mihomo" => "No response from Mihomo",
        "Вчера" => "Yesterday",
        "Сегодня" => "Today",
        "Оформление" => "Display",
        "Язык интерфейса" => "Language",
        "Тема" => "Theme",
        "Светлая" => "Light",
        "Тёмная" => "Dark",
        "Масштаб интерфейса" => "Interface scale",
        "После сохранения Pulse перезапустится." => "Pulse will restart after saving.",
        "Размер окна ограничен рабочей областью экрана." => "Window size is limited by the available desktop space.",
        "Временная пауза" => "Temporary hold",
        "Допущен к выбору" => "Eligible",
        "ДЕМО" => "DEMO",
        "Демо" => "Demo",
        "Защита маршрута" => "Route protection",
        "Резервная копия" => "Backup",
        "успешно" => "success",
        "восстановлено" => "restored",
        "сбой" => "failure",
        "смена сервера" => "server switched",
        "Стабильный" => "Stable",
        "Имитация Fail-Open · выход по F3" => "Simulated fail-open · press F3 to exit",
        "Накопление данных" => "Collecting data",
        "Режим VPN" => "VPN mode",
        "Резервные копии роутера" => "Router backups",
        "Сохранено на ПК" => "Saved to PC",
        "Метки на карте" => "Map markers",
        "ОК" => "OK",
        "МСК" => "MSK",
        "обновлена" => "updated",
        "обновлена успешно" => "updated successfully",
        "проверена" => "verified",
        "проверена успешно" => "verified successfully",
        "сохранено на ПК" => "saved to PC",
        "не отвечает" => "not responding",
        "снова доступен" => "back online",
        "без VPN" => "direct",
        "Имитация Fail-Open" => "Simulated fail-open",
        "выход по F3" => "F3 to exit",
        "Доступ" => "Access",
        "Перенаправление" => "Redirect",
        "нет ответа" => "no response",
        "нет сигнала" => "no signal",
        "нет маршрута" => "no route",
        "Это может изменить маршрут для всех устройств. До выхода из Pulse следующие переключения будут выполняться без этого вопроса." => "This may change routing for all devices. Pulse won't ask again until you restart it.",
        "Недопустимый масштаб интерфейса" => "Invalid interface scale",
        _ => return None,
    })
}

fn english(s: &str) -> Cow<'_, str> {
    if s.is_ascii() {
        return Cow::Borrowed(s);
    }
    if let Some(t) = literal(s) {
        return Cow::Borrowed(t);
    }
    // Preserve user-defined group and server names in the confirmation.
    if let Some((prompt, rest)) = s.split_once("\n\n") {
        let names = prompt
            .strip_prefix("Выбрать «")
            .and_then(|v| v.strip_suffix("»?"))
            .and_then(|v| v.split_once("» в группе «"));
        if let Some((server, group)) = names {
            return format!("Select “{server}” in “{group}”?\n\n{}", english(rest)).into();
        }
    }
    if let Some(error) = s.strip_suffix(
        ". Файл сохранён. Закройте мастер без сохранения, чтобы повторить запуск позже.",
    ) {
        return format!(
            "{}. File saved. Close the wizard without saving to retry later.",
            english(error)
        )
        .into();
    }
    if let Some(label) = s
        .strip_prefix("Нет счётчиков ")
        .and_then(|t| t.strip_suffix(". Проверьте имя интерфейса."))
    {
        return format!("No counters for {label}. Check the interface name.").into();
    }
    if let Some((label, names)) = s
        .strip_prefix("Нет ")
        .and_then(|t| t.split_once(". Доступны "))
    {
        return format!("{label} missing. Available: {names}").into();
    }
    if let Some(server) = s
        .strip_prefix("VPN восстановлен · сервер «")
        .and_then(|v| v.strip_suffix('»'))
    {
        return format!("VPN restored · server “{server}”").into();
    }
    for (suffix, en) in [
        (" снова доступен", " is back online"),
        (" не отвечает", " is not responding"),
    ] {
        if let Some(name) = s.strip_suffix(suffix) {
            return format!("{name}{en}").into();
        }
    }
    for (prefix, en) in [
        (
            "Температура процессора роутера ",
            "Router CPU temperature: ",
        ),
        ("VPN восстановлен · через ", "VPN restored via "),
        ("Срок действия до ", "Valid until "),
    ] {
        if let Some(value) = s.strip_prefix(prefix) {
            return format!("{en}{}", components(value, 0)).into();
        }
    }
    for (prefix, suffix, en, end) in [
        (
            "На роутере доступно менее ",
            " МиБ RAM.",
            "Router has less than ",
            " MiB of RAM available.",
        ),
        (
            "На роутере доступно не менее ",
            " МиБ RAM.",
            "Router has at least ",
            " MiB of RAM available.",
        ),
        (
            "На роутере занято не менее ",
            "% хранилища.",
            "Router storage usage is at least ",
            "%.",
        ),
        (
            "Занято менее ",
            "% хранилища.",
            "Storage usage is below ",
            "%.",
        ),
    ] {
        if let Some(value) = s.strip_prefix(prefix).and_then(|t| t.strip_suffix(suffix)) {
            return format!("{en}{value}{end}").into();
        }
    }
    components(s, 0)
}

// Split only on known UI separators. Keep spacing for aligned tray text.
fn components(s: &str, level: usize) -> Cow<'_, str> {
    const SEPARATORS: [&str; 5] = ["\n", "   ·   ", "  ·  ", " · ", " — "];
    if let Some(t) = literal(s) {
        return Cow::Borrowed(t);
    }
    for (i, &separator) in SEPARATORS.iter().enumerate().skip(level) {
        if s.contains(separator) {
            let parts: Vec<_> = s.split(separator).map(|p| components(p, i + 1)).collect();
            if parts.iter().map(|p| &**p).eq(s.split(separator)) {
                return Cow::Borrowed(s);
            }
            return Cow::Owned(parts.join(separator));
        }
    }
    if !s.bytes().any(|b| b.is_ascii_digit()) {
        return Cow::Borrowed(s);
    }
    if let Some(value) = s.strip_prefix("введите число от ") {
        return format!("enter a number from {}", value.replace(" до ", " to ")).into();
    }
    if let Some(value) = s.strip_prefix("поменять с №") {
        return format!("swap with #{value}").into();
    }
    let mut changed = false;
    let words: Vec<_> = s
        .split(' ')
        .map(|word| {
            let translated = match word {
                "с" => "s",
                "мин" => "min",
                "ч" => "h",
                "д" => "d",
                "мс" => "ms",
                "зап." => "entries",
                "из" => "of",
                "подряд" => "streak",
                "до" => "up to",
                "Узлов" => "Nodes",
                "Ответили" => "Online",
                "прошли" => "passed",
                "Занято" => "Used",
                "Порт" => "Port",
                "Каждые" => "Every",
                "Через" => "In",
                "Интервал" => "Duration",
                "Восстановлено" => "Restored",
                "Сбой" => "Failed",
                "Сегодня" | "Вчера" | "МСК" | "местн." | "успешно" | "Мбит/с" | "Б" | "КиБ"
                | "МиБ" | "ГиБ" | "ТиБ" | "янв" | "фев" | "мар" | "апр" | "мая" | "июн" | "июл"
                | "авг" | "сен" | "окт" | "ноя" | "дек" => {
                    literal(word).unwrap_or(word)
                }
                _ => word,
            };
            changed |= translated != word;
            translated
        })
        .collect();
    if changed {
        Cow::Owned(words.join(" "))
    } else {
        Cow::Borrowed(s)
    }
}

pub fn decimal() -> &'static str {
    if crate::config::get().appearance.english {
        "."
    } else {
        ","
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_metrics_keep_spacing() {
        assert_eq!(english("1 мин 5 с"), "1 min 5 s");
        assert_eq!(english("Сегодня  ·  23:59"), "Today  ·  23:59");
        assert_eq!(english("HTTPS прошли 6 из 30"), "HTTPS passed 6 of 30");
        assert_eq!(english("1 МиБ / 1 ГиБ"), "1 MiB / 1 GiB");
        assert_eq!(english("Настройки\tF1"), "Settings\tF1");
    }

    #[test]
    fn preserve_custom_names() {
        let name = "Германия (Медиа) 2";
        assert!(matches!(english(name), Cow::Borrowed(_)));
        assert_eq!(
            english("Германия 2 не отвечает"),
            "Германия 2 is not responding"
        );
        assert_eq!(
            english("Выбрать «Авто» в группе «Все»?\n\nОК"),
            "Select “Авто” in “Все”?\n\nOK"
        );
    }
}
