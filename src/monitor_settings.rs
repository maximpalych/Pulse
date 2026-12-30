//! Monitoring preferences share the wizard's window, font and owner-drawn controls.
use super::*;

pub const GENERAL: i32 = 40;
const SITES: i32 = 41;
const CONNECT: i32 = 42;
pub const FIRST_NUMBER: i32 = 43;
pub const LAST_NUMBER: i32 = 49;
const MASTER: i32 = 50;
const LAST_FLAG: i32 = 54;
pub const NAME: i32 = 55;
pub const DOMAIN: i32 = 56;
const ADD: i32 = 57;
const DEFAULTS: i32 = 58;
const FIRST: i32 = 59;
const LAST: i32 = FIRST + 23;
const LOOK: i32 = LAST + 1;
const RU: i32 = 84;
const EN: i32 = 85;
const DARK: i32 = 86;
const LIGHT: i32 = 87;
const SCALE_START: i32 = 88;
const SCALES: [u32; 6] = [80, 90, 100, 110, 125, 150];
const END: i32 = SCALE_START + SCALES.len() as i32 - 1;
const LIMIT: usize = 12;
const ROUTES: i32 = 140;
const CLASSIC: i32 = 141;
const GROUPED: i32 = 142;
const DISPLAY: i32 = 143;
const ALLOW: i32 = 144;
const TRAFFIC: i32 = 145;
const MOTION: i32 = 146;
const CLIENT: i32 = 147;

#[derive(Default)]
pub struct Preferences {
    routing: config::Routing,
    classic: String,
    motion: bool,
    tab: i32,
    english: bool,
    light: bool,
    scale: u32,
    flags: [bool; 5],
    dirty: bool,
    rows: Vec<String>,
    automatic: bool,
    choices: Vec<String>,
}

fn tab() -> i32 {
    FORM.with_borrow(|f| f.preferences.tab)
}
pub fn active() -> bool {
    tab() != 0
}
pub fn button(id: i32) -> bool {
    matches!(id,GENERAL..=CONNECT | MASTER..=LAST_FLAG | ADD..=END | ROUTES..=CLIENT)
}

const NUMBERS: [(&str, i32, i32, i32, u64, u64); 7] = [
    ("Mihomo", 34, 111, 138, 2, 3600),
    ("TCP с ПК", 186, 111, 138, 60, 3600),
    ("Свои сайты", 338, 111, 138, 60, 3600),
    ("CPU, °C", 34, 225, 100, 50, 100),
    ("RAM, МиБ", 148, 225, 100, 1, 4096),
    ("Диск, %", 262, 225, 100, 50, 99),
    ("Сайты, мс", 376, 225, 100, 100, 10000),
];
pub fn controls() -> impl Iterator<Item = (i32, &'static str, i32, i32, i32, i32)> {
    let numbers = NUMBERS
        .iter()
        .enumerate()
        .map(|(i, &(_, x, y, w, _, _))| (FIRST_NUMBER + i as i32, "", x + 11, y + 28, w - 22, 22));
    [
        (GENERAL, "Мониторинг", 34, 51, 108, 34),
        (SITES, "Сервисы", 145, 51, 84, 34),
        (LOOK, "Оформление", 232, 51, 112, 34),
        (ROUTES, "Маршруты", 347, 51, 129, 34),
        (CLASSIC, "Авто / Вручную", 34, 119, 216, 40),
        (GROUPED, "По группам", 260, 119, 216, 40),
        (DISPLAY, "Группа", 34, 201, 442, 41),
        (
            ALLOW,
            "Разрешить переключение групп Selector",
            34,
            252,
            442,
            32,
        ),
        (
            TRAFFIC,
            "Трафик и подключения всех серверов",
            34,
            322,
            442,
            32,
        ),
        (MOTION, "Анимация глобуса", 34, 386, 195, 32),
        (CLIENT, "Клиент", 230, 382, 246, 40),
    ]
    .into_iter()
    .chain([
        (RU, "Русский", 34, 138, 217, 46),
        (EN, "English", 259, 138, 217, 46),
        (DARK, "Тёмная", 34, 231, 217, 66),
        (LIGHT, "Светлая", 259, 231, 217, 66),
    ])
    .chain(
        ["80%", "90%", "100%", "110%", "125%", "150%"]
            .into_iter()
            .enumerate()
            .map(|(i, title)| {
                (
                    SCALE_START + i as i32,
                    title,
                    34 + i as i32 * 75,
                    344,
                    67,
                    42,
                )
            }),
    )
    .chain(numbers)
    .chain([
        (MASTER, "Уведомления Windows", 34, 312, 300, 32),
        (51, "Интернет", 34, 352, 198, 32),
        (52, "VPN", 262, 352, 205, 32),
        (53, "Роутер", 34, 389, 198, 32),
        (54, "Сервисы", 262, 389, 205, 32),
        (DEFAULTS, "По умолчанию", 284, 12, 129, 34),
        (CONNECT, "Подключение", 34, 467, 160, 46),
    ])
    .chain((0..12).flat_map(|i| {
        let x = 34 + (i / 6) * 225;
        let y = 132 + (i % 6) * 32;
        [
            (FIRST + 2 * i, "", x, y, 185, 29),
            (FIRST + 2 * i + 1, "×", x + 185, y, 32, 29),
        ]
    }))
    .chain([
        (NAME, "", 44, 376, 121, 22),
        (DOMAIN, "", 193, 376, 177, 22),
        (ADD, "Добавить", 386, 368, 90, 38),
    ])
}
fn defaults() -> Vec<String> {
    crate::services::available()
        .into_iter()
        .filter(|n| !n.contains('=') && !n.trim().is_empty())
        .take(LIMIT)
        .collect()
}
fn rows() -> Vec<String> {
    FORM.with_borrow(|f| f.preferences.rows.clone())
}
fn visible_slot(id: i32, n: usize) -> bool {
    let i = (id - FIRST) as usize;
    i / 2 < n || (i / 2 == n && i.is_multiple_of(2))
}
pub unsafe fn refresh(h: HWND) {
    if tab() != SITES {
        return;
    }
    let list = rows();
    for id in FIRST..=LAST {
        let c = GetDlgItem(h, id);
        let i = ((id - FIRST) / 2) as usize;
        if (id - FIRST) % 2 == 0 {
            let text = list.get(i).map_or("+  Выбрать сервис", String::as_str);
            SetWindowTextW(c, w(text).as_ptr());
        }
        ShowWindow(
            c,
            if visible_slot(id, list.len()) {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        InvalidateRect(c, null(), 0);
    }
    InvalidateRect(h, null(), 0);
}
pub unsafe fn load_default(h: HWND) {
    let list = defaults();
    FORM.with_borrow_mut(|f| f.preferences.rows = list);
    if rows().is_empty() {
        SetTimer(h, 3, 1000, None);
    } else {
        KillTimer(h, 3);
    }
    refresh(h);
}
pub unsafe fn tick(h: HWND) {
    if tab() != SITES || !FORM.with_borrow(|f| f.preferences.automatic) {
        KillTimer(h, 3);
        return;
    }
    if !defaults().is_empty() {
        load_default(h);
    }
}
pub unsafe fn init(h: HWND, c: &config::Config) {
    FORM.with_borrow_mut(|f| {
        f.preferences.routing = c.mihomo.routing.clone();
        f.preferences.classic = c.mihomo.auto_group.clone();
        f.preferences.motion = globe_enabled();
    });
    let m = &c.monitor;
    let nums = [
        c.intervals.poll_seconds,
        c.intervals.tcp_seconds,
        m.site_seconds,
        m.temp_c,
        m.ram_mb,
        m.disk_pct,
        m.latency_ms,
    ];
    for (i, n) in nums.into_iter().enumerate() {
        SetWindowTextW(
            GetDlgItem(h, FIRST_NUMBER + i as i32),
            w(&n.to_string()).as_ptr(),
        );
    }
    FORM.with_borrow_mut(|f| {
        f.preferences.english = c.appearance.english;
        f.preferences.light = c.appearance.light;
        f.preferences.scale = c.appearance.scale;
        f.preferences.automatic = m.services.is_empty();
        f.preferences.rows = m.services.clone();
    });
    FORM.with_borrow_mut(|f| {
        f.preferences.flags = [
            c.notifications,
            m.notify_wan,
            m.notify_vpn,
            m.notify_router,
            m.notify_sites,
        ]
    });
    switch(h, GENERAL);
}
unsafe fn switch(h: HWND, next: i32) {
    FORM.with_borrow_mut(|f| {
        f.preferences.tab = next;
        f.status.clear();
    });
    for id in (URL..=VERIFY).chain(GENERAL..=END).chain(ROUTES..=CLIENT) {
        let visible = match id {
            CLOSE | SAVE | GENERAL | SITES | CONNECT | LOOK | ROUTES => true,
            ALLOW => {
                next == ROUTES
                    && FORM.with_borrow(|f| f.preferences.routing.grouped)
                    && !config::get().read_only
            }
            CLASSIC..=MOTION => next == ROUTES,
            CLIENT => next == ROUTES && FORM.with_borrow(|f| f.preferences.routing.traffic),
            RU..=END => next == LOOK,
            FIRST_NUMBER..=LAST_FLAG => next == GENERAL,
            NAME..=DEFAULTS => next == SITES,
            _ => false,
        };
        ShowWindow(GetDlgItem(h, id), if visible { SW_SHOW } else { SW_HIDE });
    }
    if next == SITES {
        if FORM.with_borrow(|f| f.preferences.automatic) {
            load_default(h)
        } else {
            refresh(h)
        }
    }
    SetFocus(GetDlgItem(h, next));
    for id in [GENERAL, SITES, LOOK, ROUTES] {
        InvalidateRect(GetDlgItem(h, id), null(), 0);
    }
    InvalidateRect(h, null(), 0);
}

unsafe fn frame(dc: HDC, id: i32, x: i32, y: i32, width: i32, height: i32) {
    let focused = GetDlgCtrlID(GetFocus()) == id;
    SCALE.rect(
        dc,
        x,
        y,
        width,
        height,
        if focused { GREEN } else { LINE },
        12,
    );
    SCALE.rect(dc, x + 1, y + 1, width - 2, height - 2, CARD, 11);
}

pub unsafe fn paint(dc: HDC) {
    if tab() == GENERAL {
        label(
            dc,
            34,
            88,
            476,
            14,
            TEXT,
            true,
            0,
            "Интервалы проверки, сек.",
        );
        for (i, &(name, x, y, width, _, _)) in NUMBERS.iter().enumerate() {
            label(dc, x, y, x + width, 14, SOFT, false, 0, name);
            frame(dc, FIRST_NUMBER + i as i32, x, y + 21, width, 36);
        }
        label(dc, 34, 177, 476, 14, TEXT, true, 0, "Пороги");
        label(
            dc,
            34,
            200,
            476,
            13,
            SOFT,
            false,
            0,
            "RAM — свободно, диск — занято, задержка меняет цвет.",
        );
        SCALE.rect(dc, 34, 298, 442, 1, LINE, 0);
    } else if tab() == ROUTES {
        label(
            dc,
            34,
            93,
            476,
            15,
            TEXT,
            true,
            0,
            "Управление маршрутизацией",
        );
        label(
            dc,
            34,
            174,
            476,
            14,
            SOFT,
            false,
            0,
            "Группа верхней панели и глобуса",
        );
        if !FORM.with_borrow(|f| f.preferences.routing.grouped) {
            label(
                dc,
                34,
                261,
                476,
                13,
                SOFT,
                false,
                0,
                "Селектор и права задаются в разделе «Подключение».",
            );
        } else if config::get().read_only {
            label(dc, 34, 261, 476, 13, SOFT, false, 0, "Только просмотр");
        }
        SCALE.rect(dc, 34, 289, 442, 1, LINE, 0);
        label(dc, 34, 296, 476, 15, TEXT, true, 0, "Глобус");
        label(
            dc,
            34,
            356,
            476,
            13,
            SOFT,
            false,
            0,
            "Опрос /connections только при открытой панели.",
        );
    } else if tab() == LOOK {
        for (y, caption) in [
            (109, "Язык интерфейса"),
            (202, "Тема"),
            (315, "Масштаб интерфейса"),
        ] {
            label(dc, 34, y, 476, 15, TEXT, true, 0, caption);
        }
        label(
            dc,
            34,
            395,
            476,
            13,
            SOFT,
            false,
            0,
            "Размер окна ограничен рабочей областью экрана.",
        );
    } else {
        let count = rows().len();
        label(
            dc,
            34,
            93,
            371,
            15,
            TEXT,
            true,
            0,
            "Сервисы на главном экране",
        );
        label(
            dc,
            375,
            93,
            476,
            15,
            GREEN,
            true,
            DT_RIGHT,
            &format!("{} из 12", count),
        );
        label(
            dc,
            34,
            111,
            476,
            13,
            SOFT,
            false,
            0,
            "Нажмите на название для замены или на ×, чтобы убрать.",
        );
        if count == 0 {
            label(
                dc,
                34,
                202,
                476,
                14,
                SOFT,
                false,
                DT_CENTER,
                "Выберите готовую проверку или добавьте свой сайт.",
            );
        }
        SCALE.rect(dc, 34, 329, 442, 1, LINE, 0);
        label(dc, 34, 344, 179, 14, TEXT, true, 0, "Название сайта");
        label(
            dc,
            183,
            344,
            456,
            14,
            TEXT,
            true,
            0,
            "Домен, например gitlab.com",
        );
        frame(dc, NAME, 34, 368, 141, 38);
        frame(dc, DOMAIN, 183, 368, 195, 38);
        label(
            dc,
            34,
            410,
            478,
            13,
            SOFT,
            false,
            0,
            "Свой сайт проверяем напрямую и через VPN. Показываем VPN.",
        );
    }
    FORM.with_borrow(|f| {
        let hint = if f.preferences.tab == SITES {
            if f.preferences.rows.len() == LIMIT {
                "Чтобы добавить свой сайт, освободите одно место."
            } else {
                "Для своего сайта заполните оба поля и нажмите «Добавить»."
            }
        } else if f.preferences.tab == LOOK || f.preferences.tab == ROUTES {
            "После сохранения Pulse перезапустится."
        } else if !f.preferences.flags[0] {
            "Уведомления отключены. Запись в журнал продолжается."
        } else {
            "Изменения вступят в силу после перезапуска Pulse."
        };
        let (msg, color) = if f.status.is_empty() {
            (hint, SOFT)
        } else {
            (f.status.as_str(), f.color)
        };
        label(dc, 34, 432, 476, 14, color, false, 0, msg);
    });
}

pub unsafe fn draw(dc: HDC, id: i32, width: i32, height: i32, focus: bool, title: &str) {
    if matches!(id, CLASSIC..=DISPLAY | CLIENT) {
        let (grouped, name) = FORM.with_borrow(|f| {
            let p = &f.preferences;
            (
                p.routing.grouped,
                if id == CLIENT {
                    globe::client_label(&p.routing.client_country)
                } else if p.routing.grouped && !p.routing.group.is_empty() {
                    p.routing.group.clone()
                } else {
                    p.classic.clone()
                },
            )
        });
        let on = matches!(id, CLASSIC | GROUPED) && (id == GROUPED) == grouped;
        SCALE.rect(
            dc,
            0,
            0,
            width - 1,
            height - 1,
            if focus || on { GREEN } else { LINE },
            12,
        );
        SCALE.rect(
            dc,
            1,
            1,
            width - 3,
            height - 3,
            if on { 0x203b39 } else { CARD },
            11,
        );
        if matches!(id, DISPLAY | CLIENT) {
            label(dc, 13, 9, width - 36, 15, TEXT, true, 0, &name);
            label(dc, width - 32, 9, width, 15, GREEN, false, DT_CENTER, "▾");
        } else {
            label(
                dc,
                0,
                9,
                width,
                15,
                if on { GREEN } else { SOFT },
                true,
                DT_CENTER,
                title,
            )
        }
        return;
    }
    if matches!(id, MASTER..=LAST_FLAG|ALLOW..=MOTION) {
        let (on, dim) = FORM.with_borrow(|f| {
            let p = &f.preferences;
            match id {
                ALLOW => (p.routing.allow_changes, false),
                TRAFFIC => (p.routing.traffic, false),
                MOTION => (p.motion, false),
                _ => (p.flags[(id - MASTER) as usize], id != MASTER && !p.flags[0]),
            }
        });
        let fill = if !on {
            0x39404a
        } else if dim {
            0x42645f
        } else {
            GREEN
        };
        SCALE.rect(dc, 0, 7, 32, 18, fill, 18);
        SCALE.rect(
            dc,
            if on { 16 } else { 3 },
            10,
            12,
            12,
            if on { BG } else { TEXT },
            12,
        );
        let color = if focus {
            GREEN
        } else if dim {
            SOFT
        } else {
            TEXT
        };
        label(dc, 43, 5, width, 15, color, id == MASTER, 0, title);
        return;
    }
    if (RU..=END).contains(&id) {
        let selected = FORM.with_borrow(|f| match id {
            RU => !f.preferences.english,
            EN => f.preferences.english,
            DARK => !f.preferences.light,
            LIGHT => f.preferences.light,
            _ => f.preferences.scale == SCALES[(id - SCALE_START) as usize],
        });
        let fill = if selected {
            0x203b39
        } else if focus {
            0x29413f
        } else {
            CARD
        };
        SCALE.rect(
            dc,
            0,
            0,
            width - 1,
            height - 1,
            if focus { GREEN } else { fill },
            12,
        );
        if focus {
            SCALE.rect(dc, 2, 2, width - 5, height - 5, fill, 10);
        }
        let theme = matches!(id, DARK | LIGHT);
        if theme {
            let (paper, line, accent) = if id == LIGHT {
                (0xf6f8fb, 0xb9c2ce, 0x08745d)
            } else {
                (0x11161d, 0x465262, 0x62dbbf)
            };
            if id == LIGHT {
                SCALE.rect(dc, 17, 13, 56, 40, 0xabbbcc, 9);
            }
            SCALE.rect(dc, 18, 14, 54, 38, paper, 8);
            SCALE.rect(dc, 25, 22, 17, 4, accent, 3);
            SCALE.rect(dc, 25, 32, 40, 3, line, 2);
            SCALE.rect(dc, 25, 40, 28, 3, line, 2);
        }
        label(
            dc,
            if theme { 56 } else { 0 },
            (height - 20) / 2,
            width,
            15,
            if selected { GREEN } else { TEXT },
            selected,
            DT_CENTER,
            title,
        );
        return;
    }
    if (FIRST..=LAST).contains(&id) {
        let index = ((id - FIRST) / 2) as usize;
        let list = rows();
        let remove = (id - FIRST) % 2 == 1;
        SCALE.rect(
            dc,
            0,
            0,
            width,
            height,
            if focus { 0x29413f } else { CARD },
            8,
        );
        if remove {
            label(
                dc,
                0,
                2,
                width,
                17,
                if focus { RED } else { SOFT },
                false,
                DT_CENTER,
                "×",
            );
        } else if let Some(row) = list.get(index) {
            let (name, custom) = row
                .split_once('=')
                .map_or((row.as_str(), false), |(n, _)| (n, true));
            label(
                dc,
                9,
                6,
                30,
                12,
                SOFT,
                false,
                0,
                &format!("{:02}", index + 1),
            );
            label(
                dc,
                36,
                4,
                width - 24,
                14,
                if custom { GREEN } else { TEXT },
                false,
                0,
                name,
            );
            dropdown_mark(
                dc,
                width - 15,
                height / 2,
                if focus { 0x29413f } else { CARD },
                focus,
            );
        } else {
            label(dc, 10, 5, width, 14, GREEN, true, 0, "+  Выбрать сервис");
        }
        return;
    }
    if id == ADD {
        SCALE.rect(
            dc,
            0,
            0,
            width,
            height,
            if focus { 0x28514a } else { 0x203b39 },
            12,
        );
        label(dc, 0, 9, width, 14, GREEN, true, DT_CENTER, title);
        return;
    }
    let selected = tab() == id;
    if selected || focus {
        SCALE.rect(
            dc,
            0,
            0,
            width - 1,
            height - 1,
            if selected { 0x203b39 } else { CARD },
            12,
        );
    }
    let color = if selected || focus || id == DEFAULTS {
        GREEN
    } else {
        SOFT
    };
    label(
        dc,
        0,
        (height - 20) / 2,
        width,
        if id == CONNECT { 16 } else { 14 },
        color,
        selected,
        if id == CONNECT { 0 } else { DT_CENTER },
        title,
    );
}

unsafe fn save(h: HWND) {
    let mut cfg = config::get().clone();
    let (mut routing, classic, motion) = FORM.with_borrow(|f| {
        (
            f.preferences.routing.clone(),
            f.preferences.classic.clone(),
            f.preferences.motion,
        )
    });
    if !routing.grouped {
        routing.allow_changes = false;
        if classic != cfg.mihomo.auto_group {
            let groups = crate::state().groups.clone();
            if !compatible(&groups, &classic) {
                switch(h, ROUTES);
                status(h, "Селектор не подходит для выбранной группы.", RED);
                return;
            }
            cfg.mihomo.auto_group = classic;
            cfg.tcp_enabled = false;
        }
    } else if routing.group.is_empty() {
        routing.group = classic;
    }
    cfg.mihomo.routing = routing;
    let mut nums = [0; 7];
    for (i, &(name, _, _, _, lo, hi)) in NUMBERS.iter().enumerate() {
        let id = FIRST_NUMBER + i as i32;
        let Some(n) = read_field(h, id)
            .parse::<u64>()
            .ok()
            .filter(|n| (lo..=hi).contains(n))
        else {
            switch(h, GENERAL);
            SetFocus(GetDlgItem(h, id));
            SendMessageW(GetDlgItem(h, id), EM_SETSEL, 0, -1);
            status(h, &format!("{name} · введите число от {lo} до {hi}"), RED);
            return;
        };
        nums[i] = n;
    }
    FORM.with_borrow(|f| {
        cfg.appearance.english = f.preferences.english;
        cfg.appearance.light = f.preferences.light;
        cfg.appearance.scale = f.preferences.scale;
    });
    let m = &mut cfg.monitor;
    [
        cfg.intervals.poll_seconds,
        cfg.intervals.tcp_seconds,
        m.site_seconds,
        m.temp_c,
        m.ram_mb,
        m.disk_pct,
        m.latency_ms,
    ] = nums;
    [
        cfg.notifications,
        m.notify_wan,
        m.notify_vpn,
        m.notify_router,
        m.notify_sites,
    ] = FORM.with_borrow(|f| f.preferences.flags);
    if !read_field(h, NAME).is_empty() || !read_field(h, DOMAIN).is_empty() {
        switch(h, SITES);
        if !add(h) {
            return;
        }
    }
    if !FORM.with_borrow(|f| f.preferences.automatic) {
        m.services = rows();
        if m.services.is_empty() {
            switch(h, SITES);
            status(h, "Выберите сервис или нажмите «По умолчанию».", RED);
            return;
        }
    } else {
        m.services.clear();
    }
    if let Err(e) = cfg.validate() {
        switch(h, SITES);
        SetFocus(GetDlgItem(h, NAME));
        status(h, e, RED);
        return;
    }
    let changed_motion = motion != globe_enabled();
    if changed_motion {
        crate::panel::set_motion(motion);
    }
    if let Err(e) = config::secret().and_then(|secret| crate::apply_settings(cfg, secret)) {
        if changed_motion {
            crate::panel::set_motion(!motion);
        }
        status(h, e, RED);
    }
}

fn compatible(groups: &routing::Groups, name: &str) -> bool {
    let selector = &config::get().mihomo.selector;
    groups.get(name).is_some_and(|group| {
        selector.is_empty()
            || groups.get(selector).is_some_and(|s| {
                s.kind == "Selector"
                    && (selector == name
                        || (s.choices.iter().any(|n| n == name)
                            && group.choices.iter().all(|n| s.choices.contains(n))))
            })
    })
}
unsafe fn client_menu(h: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let current = FORM.with_borrow(|f| globe::client_code(&f.preferences.routing.client_country));
    let choices = globe::client_choices();
    for (i, (code, city)) in choices.iter().enumerate() {
        let flags = if *code == current {
            MF_CHECKED
        } else {
            MF_STRING
        };
        AppendMenuW(menu, flags, i + 1, w(&format!("{city}\t{code}")).as_ptr());
    }
    let button = GetDlgItem(h, CLIENT);
    let mut r = zeroed();
    GetWindowRect(button, &mut r);
    let choice = TrackPopupMenu(menu, TPM_RETURNCMD, r.left, r.bottom, 0, h, null());
    DestroyMenu(menu);
    if choice > 0 {
        if let Some((code, _)) = choices.get(choice as usize - 1) {
            FORM.with_borrow_mut(|f| {
                f.preferences.routing.client_country = (*code).into();
                f.preferences.dirty = true;
            });
            InvalidateRect(button, null(), 0);
        }
    }
}
unsafe fn display_menu(h: HWND) {
    let groups = crate::state().groups.clone();
    if groups.is_empty() {
        status(h, "Сначала обновите данные Mihomo", RED);
        return;
    }
    let (grouped, current) = FORM.with_borrow(|f| {
        let p = &f.preferences;
        (
            p.routing.grouped,
            if p.routing.grouped && !p.routing.group.is_empty() {
                p.routing.group.clone()
            } else {
                p.classic.clone()
            },
        )
    });
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (i, (name, g)) in groups.iter().enumerate() {
        let mut flags = MF_STRING;
        if *name == current {
            flags |= MF_CHECKED
        }
        if !grouped && !compatible(&groups, name) {
            flags |= MF_GRAYED
        }
        AppendMenuW(
            menu,
            flags,
            i + 1,
            w(&format!(
                "{}  ·  {}  ({})",
                name.replace('&', "&&"),
                g.kind,
                g.choices.len()
            ))
            .as_ptr(),
        );
    }
    let mut r = zeroed();
    GetWindowRect(GetDlgItem(h, DISPLAY), &mut r);
    let choice = TrackPopupMenu(menu, TPM_RETURNCMD, r.left, r.bottom, 0, h, null());
    DestroyMenu(menu);
    if choice > 0 {
        if let Some(name) = groups.keys().nth(choice as usize - 1) {
            FORM.with_borrow_mut(|f| {
                let p = &mut f.preferences;
                if grouped {
                    p.routing.group = name.clone()
                } else {
                    p.classic = name.clone()
                }
                p.dirty = true;
            });
            InvalidateRect(GetDlgItem(h, DISPLAY), null(), 0);
        }
    }
}
pub unsafe fn command(h: HWND, id: i32, code: usize) {
    match id {
        GENERAL | SITES | LOOK | ROUTES => switch(h, id),
        DISPLAY => display_menu(h),
        CLIENT => client_menu(h),
        CLASSIC | GROUPED | ALLOW..=MOTION => {
            FORM.with_borrow_mut(|f| {
                let p = &mut f.preferences;
                match id {
                    CLASSIC | GROUPED => p.routing.grouped = id == GROUPED,
                    ALLOW if !config::get().read_only => p.routing.allow_changes ^= true,
                    TRAFFIC => p.routing.traffic ^= true,
                    MOTION => p.motion ^= true,
                    _ => return,
                }
                p.dirty = true;
            });
            switch(h, ROUTES);
            SetFocus(GetDlgItem(h, id));
            for n in CLASSIC..=MOTION {
                InvalidateRect(GetDlgItem(h, n), null(), 0);
            }
        }
        RU..=END => {
            FORM.with_borrow_mut(|f| {
                match id {
                    RU | EN => f.preferences.english = id == EN,
                    DARK | LIGHT => f.preferences.light = id == LIGHT,
                    _ => f.preferences.scale = SCALES[(id - SCALE_START) as usize],
                }
                f.preferences.dirty = true;
            });
            for n in RU..=END {
                InvalidateRect(GetDlgItem(h, n), null(), 0);
            }
        }
        SAVE => save(h),
        CONNECT => {
            if FORM.with_borrow(|f| f.preferences.dirty)
                && MessageBoxW(
                    h,
                    w(&crate::i18n::tr(
                        "Перейти к подключению и отменить несохранённые изменения?",
                    ))
                    .as_ptr(),
                    w("Pulse").as_ptr(),
                    MB_OKCANCEL | MB_DEFBUTTON2,
                ) != IDOK
            {
                return;
            }
            FORM.with_borrow_mut(|f| f.preferences = Preferences::default());
            for n in (GENERAL..=END).chain(ROUTES..=CLIENT) {
                ShowWindow(GetDlgItem(h, n), SW_HIDE);
            }
            page(h, false);
        }
        MASTER..=LAST_FLAG => {
            FORM.with_borrow_mut(|f| {
                f.preferences.flags[(id - MASTER) as usize] ^= true;
                f.preferences.dirty = true;
            });
            for n in MASTER..=LAST_FLAG {
                InvalidateRect(GetDlgItem(h, n), null(), 0);
            }
            status(h, "", SOFT);
        }
        ADD => {
            add(h);
        }
        DEFAULTS => {
            if !FORM.with_borrow(|f| f.preferences.automatic)
                && MessageBoxW(
                    h,
                    w(&crate::i18n::tr(
                        "Вернуть все стандартные сервисы и убрать свои сайты?",
                    ))
                    .as_ptr(),
                    w("Pulse").as_ptr(),
                    MB_OKCANCEL | MB_DEFBUTTON2,
                ) != IDOK
            {
                return;
            }
            FORM.with_borrow_mut(|f| {
                f.preferences.automatic = true;
                f.preferences.dirty = true;
            });
            load_default(h);
            status(h, "", SOFT);
        }
        FIRST..=LAST => {
            let index = ((id - FIRST) / 2) as usize;
            if (id - FIRST) % 2 == 1 {
                let mut list = rows();
                if index < list.len() {
                    list.remove(index);
                    commit(h, list);
                }
            } else {
                pick(h, id, index);
            }
        }
        FIRST_NUMBER..=LAST_NUMBER | NAME | DOMAIN => {
            if code == EN_CHANGE as usize {
                FORM.with_borrow_mut(|f| f.preferences.dirty = true);
                status(h, "", SOFT);
            } else if code == EN_SETFOCUS as usize || code == EN_KILLFOCUS as usize {
                InvalidateRect(h, null(), 0);
            }
        }
        _ => {}
    }
}

pub unsafe fn key(h: HWND, id: i32, key: usize) -> bool {
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    if key == 65 && ctrl && matches!(id, FIRST_NUMBER..=LAST_NUMBER | NAME | DOMAIN) {
        SendMessageW(GetFocus(), EM_SETSEL, 0, -1);
        return true;
    }
    if key != 13 {
        return false;
    }
    if id == NAME {
        SetFocus(GetDlgItem(h, DOMAIN));
        return true;
    }
    if id == DOMAIN {
        add(h);
        return true;
    }
    command(
        h,
        if button(id) {
            id
        } else if id == CLOSE {
            return false;
        } else {
            SAVE
        },
        0,
    );
    true
}

fn validate_list(list: &[String]) -> Result<(), &'static str> {
    config::Monitor {
        services: list.to_vec(),
        ..Default::default()
    }
    .validate()
}
unsafe fn commit(h: HWND, list: Vec<String>) -> bool {
    if let Err(e) = validate_list(&list) {
        status(h, e, RED);
        return false;
    }
    FORM.with_borrow_mut(|f| {
        f.preferences.rows = list;
        f.preferences.automatic = false;
        f.preferences.dirty = true;
    });
    refresh(h);
    status(h, "", SOFT);
    true
}
unsafe fn add(h: HWND) -> bool {
    let name = read_field(h, NAME);
    let host = read_field(h, DOMAIN).to_ascii_lowercase();
    if name.is_empty() || name.contains('=') {
        status(h, "Введите название сайта, например GitLab.", RED);
        SetFocus(GetDlgItem(h, NAME));
        return false;
    }
    if !crate::endpoint::public_domain(&host) {
        status(h, "Введите домен без пути, например gitlab.com", RED);
        SetFocus(GetDlgItem(h, DOMAIN));
        return false;
    }
    let mut list = rows();
    if list.len() >= LIMIT {
        status(h, "Сначала уберите один из 12 сервисов кнопкой ×.", RED);
        return false;
    }
    list.push(format!("{name}={host}"));
    if !commit(h, list) {
        return false;
    }
    for id in [NAME, DOMAIN] {
        SetWindowTextW(GetDlgItem(h, id), w("").as_ptr());
    }
    true
}
pub fn menu_title(i: usize) -> String {
    FORM.with_borrow(|f| f.preferences.choices.get(i).cloned().unwrap_or_default())
}
unsafe fn pick(h: HWND, id: i32, index: usize) {
    let mut list = rows();
    if index > list.len() {
        return;
    }
    let mut options = defaults();
    for row in &list {
        if row.contains('=') {
            options.push(row.clone());
        }
    }
    if options.is_empty() {
        status(
            h,
            "Пока нет готовых проверок. Добавьте свой сайт ниже.",
            SOFT,
        );
        return;
    }
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let positions = options
        .iter()
        .map(|name| list.iter().position(|v| v.eq_ignore_ascii_case(name)))
        .collect::<Vec<_>>();
    let titles = options
        .iter()
        .zip(&positions)
        .map(|(name, pos)| {
            let text = name.replace('=', " · ");
            match pos {
                Some(i) if *i == index => format!("✓  {text}"),
                Some(i) => format!("{text}   ·   поменять с №{}", i + 1),
                None => text,
            }
        })
        .collect();
    FORM.with_borrow_mut(|f| f.preferences.choices = titles);
    for (i, pos) in positions.iter().enumerate() {
        let disabled = pos.is_some() && index == list.len();
        AppendMenuW(
            menu,
            MF_OWNERDRAW | if disabled { MF_GRAYED } else { 0 },
            100 + i,
            id as usize as _,
        );
    }
    let mut r = zeroed();
    GetWindowRect(GetDlgItem(h, id), &mut r);
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_LEFTALIGN,
        r.left,
        r.bottom,
        0,
        h,
        null(),
    );
    DestroyMenu(menu);
    if choice < 100 {
        return;
    }
    let i = (choice - 100) as usize;
    let Some(name) = options.get(i) else { return };
    if let Some(other) = positions[i] {
        if index >= list.len() || index == other {
            return;
        }
        list.swap(index, other);
    } else if index == list.len() {
        list.push(name.clone());
    } else {
        list[index] = name.clone();
    }
    commit(h, list);
}
#[test]
fn slot_visibility() {
    assert!(visible_slot(FIRST, 0));
    assert!(!visible_slot(FIRST + 1, 0));
    assert!(visible_slot(LAST, LIMIT));
    assert!(visible_slot(LAST - 1, LIMIT - 1));
    assert!(!visible_slot(LAST, LIMIT - 1));
}

#[test]
fn appearance_controls_fit_and_match_saved_scales() {
    let mut ids = std::collections::HashSet::new();
    let mut scales = Vec::new();
    let mut last_tab_end = 0;
    for (id, title, x, y, w, h) in controls() {
        assert!(ids.insert(id), "duplicate control {id}");
        assert!(x >= 0 && y >= 0 && x + w <= W && y + h <= H);
        if matches!(id, GENERAL | SITES | LOOK | ROUTES) {
            assert_eq!(y, 51);
            assert!(x >= last_tab_end);
            last_tab_end = x + w;
        }
        if id == DEFAULTS {
            assert!(y + h < 51 && x + w < 463)
        }
        if (SCALE_START..=END).contains(&id) {
            assert!(button(id));
            scales.push(title.trim_end_matches('%').parse::<u32>().unwrap());
        }
    }
    assert_eq!(scales, SCALES);
}
