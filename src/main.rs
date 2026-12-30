#![windows_subsystem = "windows"]
mod drawing;
mod endpoint;
mod journal;
mod lifecycle;
mod local_log;
mod openclash;
mod workers;
use drawing::{
    mode_hit, rect, text, FULL_H, FULL_ROWS, HEIGHT, MODE_SPLIT, ROWS, ROWS_END, ROW_H, SHORT_ROWS,
    WIDTH,
};
mod alerts;
mod data;
mod panel;
mod pointer;
mod servers;
mod services;
use pointer::hover;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
mod demo;
mod router;
mod site;
mod summary;
fn outage() -> bool {
    session().outage.load(Relaxed)
}

fn toggle_scenario(direct: bool) {
    let (flag, name) = if direct {
        (&session().direct_demo, "Fail-Open")
    } else {
        (&session().outage, "Сбой сервисов")
    };
    let was_on = flag.fetch_xor(true, Relaxed);
    alerts::record(&format!(
        "Демо · {name} · {}",
        if was_on { "выкл." } else { "вкл." }
    ));
}
use panel::*;

use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
mod adapter;
mod config;
mod github_update;
mod i18n;
mod mihomo;
mod routing;
mod settings;
mod ssh;
mod ssh_backup;
mod ssh_metrics;
mod ssh_tcp;
mod theme;
mod typeface;
mod update;
mod update_ui;
mod updater;

fn apply_settings(cfg: config::Config, key: String) -> Result<(), &'static str> {
    let exe = std::env::current_exe().map_err(|_| "Не найден путь программы")?;
    config::save(cfg, key)?;
    std::process::Command::new(exe)
        .arg("--resume")
        .spawn()
        .map_err(|_| "Настройки сохранены. Запустите Pulse заново.")?;
    unsafe {
        let h = FindWindowW(w("PulsePreview03").as_ptr(), null());
        if !h.is_null() {
            DestroyWindow(h);
        } else {
            PostQuitMessage(0);
        }
    }
    Ok(())
}

#[derive(Default)]
struct State {
    groups: std::sync::Arc<routing::Groups>,
    route: String,
    level: usize,
    label: String,
    now: String,
    ping: u64,
    rows: Vec<(u64, String)>,
    history: HashMap<String, serde_json::Value>,
    https_failed: std::collections::HashSet<String>,
    total: usize,
    manual: bool,
    online: usize,
    enabled: bool,
}
#[derive(Default)]
struct Session {
    flows: Mutex<Option<routing::Traffic>>,
    events: local_log::History,
    status: Mutex<State>,
    control: Mutex<Option<mpsc::Sender<Action>>>,
    tcp: Mutex<HashMap<String, u64>>,
    tcp_wait: AtomicBool,
    tcp_error: Mutex<Option<&'static str>>,
    testing: AtomicBool,
    busy: AtomicBool,
    failed: AtomicBool,
    dirty: AtomicBool,
    direct_demo: AtomicBool,
    outage: AtomicBool,
}

impl Session {
    fn submit(&self, action: Action) {
        self.busy.store(true, Relaxed);
        self.failed.store(false, Relaxed);
        if !self
            .control
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|tx| tx.send(action).is_ok())
        {
            self.failed.store(true, Relaxed);
            self.busy.store(false, Relaxed);
        }
    }

    fn disconnect(&self) {
        self.control.lock().unwrap().take();
    }
}

fn session() -> &'static Session {
    static SESSION: OnceLock<Session> = OnceLock::new();
    SESSION.get_or_init(|| Session {
        status: Mutex::new(State {
            label: "Подключение…".into(),
            ..Default::default()
        }),
        ..Default::default()
    })
}

#[test]
fn disconnected_session_releases_pending_control() {
    let isolated = Session::default();
    let (tx, rx) = mpsc::channel();
    *isolated.control.lock().unwrap() = Some(tx);
    isolated.disconnect();
    assert!(matches!(
        rx.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
    isolated.submit(Action::Check);
    assert!(!isolated.busy.load(Relaxed));
    assert!(isolated.failed.load(Relaxed));
    assert!(!Session::default().failed.load(Relaxed));
}
static TASK: OnceLock<u32> = OnceLock::new();
static EXPANDED: AtomicBool = AtomicBool::new(false);
static START: AtomicUsize = AtomicUsize::new(0);
enum Action {
    Route(routing::Change),
    Set(String),
    Check,
}
fn tcp() -> std::sync::MutexGuard<'static, HashMap<String, u64>> {
    session().tcp.lock().unwrap()
}
fn expanded() -> bool {
    !config::get().has_router() || (EXPANDED.load(Relaxed) && !router::direct())
}
fn first_row(len: usize, full: bool) -> usize {
    if full {
        START.load(Relaxed).min(len.saturating_sub(FULL_ROWS))
    } else {
        0
    }
}
fn footer(full: bool) -> i32 {
    if full {
        ROWS + FULL_H * FULL_ROWS as i32
    } else {
        ROWS_END
    }
}
const LOWER_TOP: i32 = ROWS_END;
fn check_hit(x: i32, y: i32) -> bool {
    if !config::get().demo() {
        return (271..360).contains(&x) && (225..255).contains(&y);
    }
    (175..305).contains(&x) && (255..ROWS).contains(&y)
}
fn expand_hit(x: i32, y: i32) -> bool {
    config::get().has_router() && (76..174).contains(&x) && (255..ROWS).contains(&y)
}
fn toggle_hit(x: i32, y: i32) -> bool {
    if !config::get().demo() {
        return (185..271).contains(&x) && (225..255).contains(&y);
    }
    (76..174).contains(&x) && (255..ROWS).contains(&y)
}
fn state() -> std::sync::MutexGuard<'static, State> {
    session().status.lock().unwrap()
}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !('🇦'..='🇿').contains(c))
        .collect::<String>()
        .trim()
        .to_owned()
}
fn delay(p: u64) -> String {
    if p == 0 {
        "—".into()
    } else {
        format!("{p} мс")
    }
}
fn accent(s: &State) -> u32 {
    if alerts::hot() || alerts::wan() == alerts::DOWN {
        return 0x7777ff;
    }
    match router::mode() {
        router::DIRECT | router::RECOVERING => return 0x318cff,
        router::WAITING => return 0x55caff,
        router::ERROR => return 0x7777ff,
        router::UNKNOWN if config::get().has_router() && router::supports(router::FAILOPEN) => {
            return 0xa49b93
        }
        _ => (),
    }
    [0xa49b93, 0xb6df53, 0x55caff, 0x7777ff][s.level]
}
fn tip(s: &State) -> String {
    if !config::get().has_router() {
        return format!(
            "Mihomo · {}\n{} · {}\nОтветили {} из {}",
            s.label,
            clean(&s.now),
            delay(s.ping),
            s.online,
            s.total
        );
    }
    let net = match alerts::wan() {
        alerts::DOWN => "Нет интернета",
        alerts::UP => "Интернет доступен",
        _ if !router::supports(router::INTERNET) => "OpenWrt",
        _ => "WAN не проверен",
    };
    format!("CPU {} · {}\n{}", alerts::reading(), net, details(s))
}
fn live_route_warning(mode: usize) -> Option<&'static str> {
    match mode {
        router::DIRECT => Some("Fail-Open · трафик может идти напрямую без VPN"),
        router::RECOVERING => Some("Возврат к VPN · возможен прямой трафик"),
        _ => None,
    }
}
#[test]
fn live_tray_distinguishes_direct_traffic() {
    assert!(live_route_warning(router::DIRECT)
        .unwrap()
        .contains("без VPN"));
    assert!(live_route_warning(router::RECOVERING).is_some());
    assert!(live_route_warning(router::NORMAL).is_none());
}
fn details(s: &State) -> String {
    if !config::get().demo() {
        if let Some(warning) = live_route_warning(router::mode()) {
            return warning.into();
        }
        if !router::supports(router::FAILOPEN) && router::mode() == router::UNKNOWN {
            return format!("{} · {} · {}", clean(&s.now), s.label, delay(s.ping));
        }
        return format!(
            "OpenWrt · {}\n{} · {} · {}",
            router::status(),
            clean(&s.now),
            s.label,
            delay(s.ping)
        );
    }
    if router::direct() {
        return format!(
            "Демо · {}\nИмитация Fail-Open · выход по F3",
            router::status()
        );
    }
    if config::get().has_router() && router::mode() != router::NORMAL {
        return format!("Демо · {}\n{}", router::status(), s.label);
    }
    format!(
        "Демо · {} · {}\n{}  TCP {}  HTTPS {}\nHTTPS прошли {} из {}",
        if s.manual {
            "Вручную"
        } else {
            "Авто"
        },
        s.label,
        clean(&s.now),
        tcp_value(tcp().get(&s.now), true),
        delay(s.ping),
        s.online,
        s.total
    )
}
unsafe fn tray(h: HWND, action: u32) {
    let mut d: NOTIFYICONDATAW = zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    d.hWnd = h;
    d.uID = 1;
    if action == NIM_DELETE {
        Shell_NotifyIconW(action, &d);
        return;
    }
    let s = state();
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_APP + 1;
    let mut pixels = [0u32; 1024];
    let mut mask = [255u8; 128];
    let col = accent(&s);
    for i in 0..1024 {
        let x = (i % 32) as i32 - 16;
        let y = (i / 32) as i32 - 16;
        let r = x * x + y * y;
        if r <= 211 {
            mask[i / 8] &= !(128 >> (i % 8));
            pixels[i] = if r <= 55 || r > 165 {
                0xff191e28
            } else {
                0xff000000 | (col & 255) << 16 | (col & 0xff00) | col >> 16
            };
        }
    }
    d.hIcon = CreateIcon(
        GetModuleHandleW(null()),
        32,
        32,
        1,
        32,
        mask.as_ptr(),
        pixels.as_ptr().cast(),
    );
    for (a, b) in d
        .szTip
        .iter_mut()
        .take(127)
        .zip(format!("Pulse · {}", i18n::tr(&tip(&s))).encode_utf16())
    {
        *a = b
    }
    drop(s);
    if !d.hIcon.is_null() {
        Shell_NotifyIconW(action, &d);
        DestroyIcon(d.hIcon);
    }
}
static SCROLL: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicUsize = AtomicUsize::new(0);
// The panel layout and scroll offsets are logical. Keep Win32 work-area
// coordinates in the process DPI context and only apply the user's zoom here.
fn zoom() -> i32 {
    config::get().appearance.scale.clamp(80, 150) as i32
}
fn scaled(value: i32, percent: i32) -> i32 {
    (value * percent + 50).div_euclid(100)
}
fn px(value: i32) -> i32 {
    scaled(value, zoom())
}
fn logical(pixel: i32, percent: i32) -> i32 {
    // Invert rounded half-open rectangles, including negative capture positions.
    (pixel * 100 + 49).div_euclid(percent)
}
fn panel_coords(x: i32, y: i32) -> (i32, i32) {
    let percent = zoom();
    (
        logical(x, percent),
        logical(y, percent) + SCROLL.load(Relaxed) as i32,
    )
}
fn panel_point(lp: isize) -> (i32, i32) {
    panel_coords(lp as i16 as i32, (lp >> 16) as i16 as i32)
}
fn viewport(available: i32, percent: i32) -> i32 {
    logical(available, percent).clamp(1, HEIGHT)
}

#[test]
fn scaled_panel_geometry() {
    for percent in [80, 90, 100, 110, 125, 150] {
        for pixel in -1..scaled(HEIGHT, percent) {
            let at = logical(pixel, percent);
            assert!(scaled(at, percent) <= pixel);
            assert!(scaled(at + 1, percent) > pixel);
        }
        for available in [480, 720, 768, 900, 981, 1080, 1440, 2160] {
            let visible = viewport(available, percent);
            assert!(scaled(visible, percent) <= available);
            assert!(visible == HEIGHT || scaled(visible + 1, percent) > available);
        }
    }
}

fn scroll_by(delta: i32) {
    SCROLL.store(
        (SCROLL.load(Relaxed) as i32 + delta).clamp(0, LIMIT.load(Relaxed) as i32) as usize,
        Relaxed,
    );
}
unsafe fn round_window(h: HWND, width: i32, height: i32, diameter: i32) {
    let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
    // Windows takes ownership only if SetWindowRgn succeeds.
    if !region.is_null() && SetWindowRgn(h, region, 1) == 0 {
        DeleteObject(region);
    }
}

unsafe fn popup(h: HWND) {
    pointer::reset(h);
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as _;
    if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return;
    }
    let r = mi.rcWork;
    let visible = viewport(r.bottom - r.top, zoom());
    let height = px(visible);
    let margin = ((r.bottom - r.top - height) / 2).min(12);
    LIMIT.store((HEIGHT - visible) as usize, Relaxed);
    SCROLL.store(0, Relaxed);
    crate::round_window(h, px(WIDTH), height, px(26));
    SetWindowPos(
        h,
        HWND_TOPMOST,
        (r.right - px(WIDTH) - 12).max(r.left),
        r.bottom - height - margin,
        px(WIDTH),
        height,
        SWP_SHOWWINDOW,
    );
    SetForegroundWindow(h);
    start_globe(h);
}
unsafe fn flip(h: HWND, next: bool) {
    if summary::open() {
        summary::flip(next);
        InvalidateRect(h, null(), 0);
        return;
    }

    if !expanded() {
        return;
    }
    let len = state().rows.len();
    let i = first_row(len, true);
    START.store(
        if next {
            (i + 3).min(len.saturating_sub(FULL_ROWS))
        } else {
            i.saturating_sub(3)
        },
        Relaxed,
    );
    InvalidateRect(h, null(), 0);
}
fn routes_hit(x: i32, y: i32) -> bool {
    config::get().mihomo.routing.grouped && (12..185).contains(&x) && (225..255).contains(&y)
}
unsafe fn routes_menu(h: HWND) {
    if session().busy.load(Relaxed) {
        return;
    }
    let groups = state().groups.clone();
    if groups.is_empty() {
        MessageBoxW(
            h,
            w(&i18n::tr("Сначала обновите данные Mihomo")).as_ptr(),
            w("Pulse").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
        popup(h);
        return;
    }
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let cfg = config::get();
    let mut actions = Vec::new();
    for selector in [true, false] {
        let mut section = false;
        for (name, g) in groups
            .iter()
            .filter(|(_, g)| (g.kind == "Selector") == selector)
        {
            if !section && !selector {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            section = true;
            let chain = routing::path(&groups, name);
            let summary = if chain.len() > 1 {
                chain[1..].join(" → ")
            } else {
                g.kind.clone()
            };
            let heading = format!("{name}\t{summary}").replace('&', "&&");
            let sub = CreatePopupMenu();
            if sub.is_null() {
                continue;
            }
            let editable = selector && cfg.control() && g.choices.contains(&g.now);
            for choice in &g.choices {
                let mut flags = MF_STRING;
                if choice == &g.now && g.kind != "LoadBalance" {
                    flags |= MF_CHECKED
                }
                if !editable || name == choice {
                    flags |= MF_GRAYED
                }
                let caption = if let Some(child) = groups.get(choice) {
                    format!("{choice}\t{}", child.kind)
                } else {
                    choice.clone()
                };
                actions.push((name, choice));
                AppendMenuW(
                    sub,
                    flags,
                    actions.len(),
                    w(&caption.replace('&', "&&")).as_ptr(),
                );
            }
            if AppendMenuW(menu, MF_POPUP, sub as usize, w(&heading).as_ptr()) == 0 {
                DestroyMenu(sub);
            }
        }
    }
    let mut pos = zeroed();
    GetCursorPos(&mut pos);
    let selected = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY,
        pos.x,
        pos.y,
        0,
        h,
        null(),
    );
    DestroyMenu(menu);
    if selected <= 0 || !cfg.control() {
        return;
    }
    let Some(&(name, target)) = actions.get(selected as usize - 1) else {
        return;
    };
    let change = routing::Change {
        group: name.clone(),
        previous: groups[name].now.clone(),
        target: target.clone(),
    };
    if !change.valid(&groups) {
        return;
    }
    let message = format!(
        "{name}\n{} → {target}\n\n{}",
        change.previous,
        i18n::tr("Изменить маршрут группы для всех устройств?")
    );
    let accepted = MessageBoxW(
        h,
        w(&message).as_ptr(),
        w(&i18n::tr("Маршруты")).as_ptr(),
        MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONWARNING,
    ) == IDOK;
    popup(h);
    if accepted && !session().busy.load(Relaxed) {
        session().submit(Action::Route(change));
    }
}
unsafe fn click(h: HWND, x: i32, y: i32) {
    if summary::open() {
        summary::click(h, x, y);
        InvalidateRect(h, null(), 0);
        return;
    }
    if globe::hit(x, y) {
        globe::enter(h);
        return;
    }
    let full = expanded();
    let bottom = footer(full);
    if servers::animating() && y >= ROWS {
        return;
    }
    if !full && y >= LOWER_TOP {
        if config::get().has_router() {
            summary::lower_click(h, x, y);
        }
        InvalidateRect(h, null(), 0);
        return;
    }
    if router::direct() {
        return;
    }
    if !config::get().demo() {
        if routes_hit(x, y) {
            routes_menu(h);
            return;
        }
        if toggle_hit(x, y) {
            settings::show();
            return;
        }
        if x >= 360 && (225..255).contains(&y) {
            if config::get().has_router() {
                summary::show()
            } else {
                summary::pc()
            }
            SCROLL.store(0, Relaxed);
            InvalidateRect(h, null(), 0);
            return;
        }
    }
    if expand_hit(x, y) {
        EXPANDED.store(!full, Relaxed);
        servers::animate(h, !full);
        START.store(0, Relaxed);
        SCROLL.store(0, Relaxed);
        InvalidateRect(h, null(), 0);
        return;
    }
    let s = state();
    if session().busy.load(Relaxed) {
        return;
    }
    let action = if check_hit(x, y) {
        if session().testing.load(Relaxed) && !config::get().ssh() {
            return;
        }
        Action::Check
    } else if !s.enabled || !config::get().control() || config::get().mihomo.routing.grouped {
        return;
    } else if mode_hit(x, y) && config::get().mihomo.auto_group != config::get().mihomo.selector {
        if (x >= MODE_SPLIT) == s.manual {
            return;
        }
        if x < MODE_SPLIT {
            Action::Set(config::get().mihomo.auto_group.clone())
        } else if s.rows.iter().any(|r| r.1 == s.now) {
            Action::Set(s.now.clone())
        } else {
            return;
        }
    } else if (ROWS..bottom).contains(&y) && s.manual {
        let Some(row) = servers::row(
            &s,
            first_row(s.rows.len(), full)
                + ((y - ROWS) / if full { FULL_H } else { ROW_H }) as usize,
        ) else {
            return;
        };
        Action::Set(row.1.clone())
    } else {
        return;
    };
    drop(s);
    static CONFIRMED: AtomicBool = AtomicBool::new(false);
    if let Action::Set(target) = &action {
        if !config::get().demo() && !CONFIRMED.load(Relaxed) {
            let selector = &config::get().mihomo.selector;
            let name = clean(target);
            let question = if config::get().appearance.english {
                format!("Select “{name}” in “{selector}”?\n\nThis may change routing for all devices. Pulse will not ask again until you restart it.")
            } else {
                format!("Выбрать «{name}» в группе «{selector}»?\n\nЭто может изменить маршрут для всех устройств. До выхода из Pulse следующие переключения будут выполняться без этого вопроса.")
            };
            let accepted = MessageBoxW(
                h,
                w(&question).as_ptr(),
                w(&i18n::tr("Pulse · Смена сервера")).as_ptr(),
                MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONWARNING,
            ) == IDOK;
            popup(h);
            if !accepted {
                return;
            }
            CONFIRMED.store(true, Relaxed);
        }
    }
    session().submit(action);
    InvalidateRect(h, null(), 0);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    if TASK.get() == Some(&msg) {
        tray(h, NIM_ADD);
        return 0;
    }
    if let Some(result) = globe::input(h, msg, wp, lp) {
        return result;
    }
    match msg {
        m if m == WM_APP + 1 => match lp as u32 {
            NIN_BALLOONSHOW => alerts::shown(),
            NIN_BALLOONUSERCLICK => popup(h),
            WM_LBUTTONUP => {
                if IsWindowVisible(h) != 0 {
                    ShowWindow(h, SW_HIDE);
                } else {
                    popup(h)
                }
            }
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return 0;
                }
                let mut pt = zeroed();
                GetCursorPos(&mut pt);
                AppendMenuW(
                    menu,
                    MF_STRING,
                    1,
                    w(&i18n::tr("Показать монитор")).as_ptr(),
                );
                if config::get().has_router() {
                    AppendMenuW(menu, MF_STRING, 7, w(&i18n::tr("История роутера")).as_ptr());
                    if config::get().demo() || router::supports(router::SITE) {
                        AppendMenuW(menu, MF_STRING, 8, w(&i18n::tr("Проверить сайт")).as_ptr());
                    }
                }
                AppendMenuW(
                    menu,
                    MF_STRING,
                    5,
                    w(&i18n::tr("Проверить уведомления")).as_ptr(),
                );
                AppendMenuW(menu, MF_STRING, 6, w(&i18n::tr("Журнал Windows")).as_ptr());
                AppendMenuW(
                    menu,
                    MF_STRING
                        | if globe_enabled() {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        },
                    9,
                    w(&i18n::tr("Вращение глобуса")).as_ptr(),
                );
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                AppendMenuW(menu, MF_STRING, 12, w(&i18n::tr("Настройки\tF1")).as_ptr());
                update_ui::append_menu(menu);
                AppendMenuW(
                    menu,
                    MF_STRING | update_ui::disabled(),
                    13,
                    w(&i18n::tr("Установить из файла…")).as_ptr(),
                );
                if config::get().demo() {
                    for (id, label, active) in [
                        (10, "Демо · Сбой сервисов\tF2", outage()),
                        (
                            11,
                            "Демо · Fail-Open\tF3",
                            session().direct_demo.load(Relaxed),
                        ),
                    ] {
                        AppendMenuW(
                            menu,
                            MF_STRING | if active { MF_CHECKED } else { 0 },
                            id,
                            w(&i18n::tr(label)).as_ptr(),
                        );
                    }
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
                AppendMenuW(menu, MF_STRING, 3, w(&i18n::tr("Выход")).as_ptr());
                SetForegroundWindow(h);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pt.x,
                    pt.y,
                    0,
                    h,
                    null(),
                );
                DestroyMenu(menu);
                match cmd {
                    10 | 11 => {
                        toggle_scenario(cmd == 11);
                        popup(h);
                    }
                    12 => settings::show(),
                    13 => updater::choose(h),
                    14 => update_ui::check(h, true),
                    15 => update_ui::toggle(h),
                    9 => toggle_globe(h),
                    8 => site::open(),
                    7 => {
                        summary::show();
                        popup(h)
                    }
                    1 => {
                        summary::close();
                        EXPANDED.store(false, Relaxed);
                        popup(h)
                    }
                    5 => alerts::test(h as usize),
                    6 => {
                        summary::pc();
                        popup(h)
                    }

                    3 => {
                        DestroyWindow(h);
                    }
                    _ => {}
                }
            }
            _ => {}
        },
        m if m == WM_APP + 2 => {
            tray(h, NIM_MODIFY);
            InvalidateRect(h, null(), 0);
        }
        m if m == WM_APP + 3 => {
            if config::first_run() {
                settings::show()
            } else {
                popup(h)
            }
        }
        m if m == WM_APP + 5 => alerts::test(h as usize),
        m if m == WM_APP + 4 => {
            DestroyWindow(h);
        }
        WM_PAINT => draw(h),
        WM_MOUSEMOVE => pointer::moved(h, lp),
        WM_MOUSELEAVE => pointer::reset(h),
        WM_TIMER if wp == update_ui::DAILY => update_ui::check(h, false),
        WM_TIMER if wp == update_ui::RESULT => update_ui::finish(h),
        WM_TIMER if wp == GLOBE_TIMER => rotate(h),

        WM_TIMER if wp == 793 => {
            servers::tick(h);
        }
        WM_TIMER if wp == 794 || wp == 795 => pointer::timer(h, wp),
        WM_SHOWWINDOW if wp == 0 => {
            if globe::open() {
                globe::leave(h);
            }
            KillTimer(h, GLOBE_TIMER);
            pointer::reset(h)
        }
        WM_MOUSEWHEEL => {
            pointer::reset(h);
            let next = ((wp >> 16) as i16) < 0;
            let limit = LIMIT.load(Relaxed);
            let overflow = !summary::open()
                && expanded()
                && state().rows.len() > FULL_ROWS
                && if next {
                    SCROLL.load(Relaxed) == limit
                } else {
                    START.load(Relaxed) > 0
                };
            if limit > 0 && wp & 4 == 0 && !overflow {
                scroll_by(if next { 96 } else { -96 });
                InvalidateRect(h, null(), 0);
            } else {
                flip(h, next)
            }
        }
        WM_LBUTTONUP => {
            let before = (summary::open(), expanded());
            let (x, y) = panel_point(lp);
            click(h, x, y);
            if before != (summary::open(), expanded()) || summary::open() {
                pointer::reset(h);
            }
        }
        WM_SETCURSOR => {
            let mut p = zeroed();
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            (p.x, p.y) = panel_coords(p.x, p.y);
            SetCursor(LoadCursorW(
                null_mut(),
                if if summary::open() {
                    summary::hit(p.x, p.y)
                } else if !expanded() && p.y >= LOWER_TOP {
                    config::get().has_router() && summary::lower_hit(p.x, p.y)
                } else {
                    !router::direct()
                        && (globe::hit(p.x, p.y)
                            || routes_hit(p.x, p.y)
                            || check_hit(p.x, p.y)
                            || toggle_hit(p.x, p.y)
                            || expand_hit(p.x, p.y)
                            || (!config::get().demo() && p.x >= 360 && (225..255).contains(&p.y))
                            || (config::get().control() && mode_hit(p.x, p.y))
                            || ((ROWS..footer(expanded())).contains(&p.y)
                                && config::get().control()
                                && state().manual))
                } {
                    IDC_HAND
                } else {
                    IDC_ARROW
                },
            ));
            return 1;
        }
        WM_KILLFOCUS | WM_CLOSE => {
            ShowWindow(h, SW_HIDE);
        }
        WM_KEYDOWN if wp == 0x70 => settings::show(),
        WM_KEYDOWN if wp == 0x74 && !summary::open() && !globe::open() && !config::get().demo() => {
            click(h, 300, 235)
        }
        WM_KEYDOWN
            if wp == 0x4c
                && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17) < 0
                && !globe::open() =>
        {
            if summary::open() {
                summary::close()
            } else {
                summary::pc()
            }
            SCROLL.store(0, Relaxed);
            InvalidateRect(h, null(), 0);
        }
        WM_KEYDOWN if config::get().demo() && (wp == 0x71 || wp == 0x72) && lp & (1 << 30) == 0 => {
            toggle_scenario(wp == 0x72)
        }
        WM_KEYDOWN if wp == 27 => {
            ShowWindow(h, SW_HIDE);
        }
        WM_DESTROY => {
            lifecycle::stop();
            session().disconnect();
            tray(h, NIM_DELETE);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}
fn tcp_value(ms: Option<&u64>, header: bool) -> String {
    let waiting = session().tcp_wait.load(Relaxed);
    match ms {
        Some(0) => "Сбой".into(),
        Some(&n) if waiting => format!("~{}", delay(n)),
        Some(&n) => delay(n),
        None if waiting && header => "Ждём".into(),
        None if waiting || session().testing.load(Relaxed) => "…".into(),
        None => "—".into(),
    }
}
fn main() {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    // Keep the singleton alive through worker shutdown, including early exits.
    let _singleton;
    unsafe {
        // Keep the legacy mutex so 1.0.7 cannot write during migration.
        let class = w("PulsePreview03");
        let resume = std::env::args().any(|a| a == "--resume");
        let mut attempt = 0;
        _singleton = loop {
            let mutex = CreateMutexW(null(), 0, w("Local\\PulsePreview03").as_ptr());
            if mutex.is_null() {
                return;
            }
            let existing = GetLastError() == ERROR_ALREADY_EXISTS;
            // CreateMutexW returned a non-null owned handle even for a
            // pre-existing object. No other code closes this handle.
            let handle = OwnedHandle::from_raw_handle(mutex);
            if !existing {
                break handle;
            }
            // Parallel diagnostics are safe only after migration.
            if std::env::args().any(|a| a == "--check") {
                if config::root().is_dir() {
                    break handle;
                }
                std::process::exit(2);
            }
            drop(handle);
            if resume && attempt < 100 {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            // A sign-in or update launch must not pop up an existing tray instance.
            if std::env::args().any(|a| a == "--tray") {
                return;
            }
            let other = FindWindowW(class.as_ptr(), null());
            if !other.is_null() {
                PostMessageW(other, WM_APP + 3, 0, 0);
            }
            return;
        };
        if let Err(e) = config::init() {
            MessageBoxW(
                null_mut(),
                w(&i18n::tr(&e)).as_ptr(),
                w(concat!("Pulse ", env!("CARGO_PKG_VERSION"))).as_ptr(),
                MB_OK | MB_ICONERROR,
            );
            std::process::exit(2);
        }
        let profile = config::get().mode.name();
        let title = w(&format!("Pulse {} · {profile}", env!("CARGO_PKG_VERSION")));
        if std::env::args().any(|a| a == "--check") {
            let s = data::read();
            if std::fs::write(
                config::profile().join("check.txt"),
                format!("{} · {}\n{}", profile, s.label, clean(&s.now)),
            )
            .is_err()
            {
                std::process::exit(2);
            }
            if !s.enabled {
                std::process::exit(1)
            }
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE_GDISCALED);

        let instance = GetModuleHandleW(null());
        let taskbar_created = RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
        if taskbar_created != 0 {
            let _ = TASK.set(taskbar_created);
        }
        let wc = WNDCLASSW {
            hIcon: LoadIconW(instance, std::ptr::without_provenance::<u16>(1)),
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            px(WIDTH),
            px(HEIGHT),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        crate::round_window(h, px(WIDTH), px(HEIGHT), px(26));
        if config::first_run() || std::env::args().any(|a| a == "--settings") {
            settings::show();
        }
        if !config::first_run() {
            tray(h, NIM_ADD);
            if workers::start(h as usize).is_err() {
                DestroyWindow(h);
                lifecycle::finish();
                return;
            }
            update_ui::startup(h);
            if !std::env::args().any(|a| a == "--tray" || a == "--settings") {
                popup(h)
            }
        }
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if settings::key(&msg) || site::key(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    lifecycle::stop();
    session().disconnect();
    lifecycle::finish();
}
