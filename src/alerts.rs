use super::*;
use serde_json::Value;
use std::io::Write;
pub const UNCHECKED: usize = 0;
pub const UP: usize = 1;
pub const DOWN: usize = 2;
static WAN: AtomicUsize = AtomicUsize::new(UNCHECKED);
fn failopen_messages(demo: bool) -> (&'static str, &'static str) {
    if demo {
        (
            "Включена имитация Fail-Open. Сеть не менялась.",
            "Имитация Fail-Open завершена.",
        )
    } else {
        (
            "Сработал Fail-Open. Трафик может идти напрямую без VPN.",
            "Роутер вернулся к штатным правилам маршрутизации.",
        )
    }
}
static TEMP: AtomicUsize = AtomicUsize::new(0);
static HOT: AtomicBool = AtomicBool::new(false);
static LOG: Mutex<()> = Mutex::new(());
pub fn wan() -> usize {
    WAN.load(Relaxed)
}
pub fn hot() -> bool {
    HOT.load(Relaxed)
}
pub fn temp() -> usize {
    TEMP.load(Relaxed)
}
pub fn reading() -> String {
    let t = temp();
    if t == 0 {
        "— °C".into()
    } else {
        format!("{:.1} °C", t as f64 / 1000.).replace('.', crate::i18n::decimal())
    }
}
pub fn path() -> std::path::PathBuf {
    config::profile().join("events.txt")
}
pub(super) fn record(message: &str) {
    let _lock = LOG.lock().unwrap();
    let p = path();
    if p.metadata().is_ok_and(|m| m.len() > 524288) {
        let _ = std::fs::rename(&p, p.with_extension("old.txt"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(p)
    {
        let mut t: SYSTEMTIME = unsafe { zeroed() };
        unsafe {
            if config::get().demo() {
                windows_sys::Win32::System::SystemInformation::GetSystemTime(&mut t)
            } else {
                windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t)
            }
        };
        let _ = writeln!(
            f,
            "{:02}.{:02}.{} {:02}:{:02}:{:02}  {}",
            t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute, t.wSecond, message
        );
    }
}
#[derive(Clone, Copy)]
enum Category {
    Router,
    Wan,
    Vpn,
    Sites,
    Test,
}
impl Category {
    fn enabled(self) -> bool {
        let c = config::get();
        let allowed = match self {
            Self::Router => c.monitor.notify_router,
            Self::Wan => c.monitor.notify_wan,
            Self::Vpn => c.monitor.notify_vpn,
            Self::Sites => c.monitor.notify_sites,
            Self::Test => return true,
        };
        c.notifications && allowed
    }
}
fn emit(category: Category, id: usize, title: &str, body: &str, kind: u32) {
    let heading = title;
    let title = format!("Pulse · {title}");
    if lifecycle::stopping() {
        return;
    }
    if !category.enabled() {
        record(&format!("{title} — {body}"));
        return;
    }
    let ok = unsafe {
        let title = format!("Pulse · {}", crate::i18n::tr(heading));
        let body = crate::i18n::tr(body);
        let mut d: NOTIFYICONDATAW = zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as _;
        d.hWnd = id as HWND;
        d.uID = 1;
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = kind;
        for (a, b) in d.szInfoTitle.iter_mut().take(63).zip(
            if config::get().demo() {
                format!("{} · {title}", crate::i18n::tr("ДЕМО"))
            } else {
                title.clone()
            }
            .encode_utf16(),
        ) {
            *a = b
        }
        for (a, b) in d.szInfo.iter_mut().take(255).zip(body.encode_utf16()) {
            *a = b
        }
        Shell_NotifyIconW(NIM_MODIFY, &d) != 0
    };
    record(&format!(
        "{title} — {body}{}",
        if ok {
            ""
        } else {
            " [ошибка уведомления Windows]"
        }
    ));
}
static TESTING: AtomicBool = AtomicBool::new(false);
pub fn shown() {
    if TESTING.swap(false, Relaxed) {
        record("Windows подтвердила показ уведомления.")
    }
}
pub fn test(id: usize) {
    TESTING.store(true, Relaxed);
    emit(
        Category::Test,
        id,
        "Проверка уведомлений",
        "Проверка уведомлений Pulse прошла успешно.",
        NIIF_INFO,
    )
}
pub fn open_log(h: HWND) {
    let p = path();
    if !p.exists() {
        record("Журнал Pulse");
    }
    unsafe {
        ShellExecuteW(
            h,
            w("open").as_ptr(),
            w(&p.to_string_lossy()).as_ptr(),
            null(),
            null(),
            SW_SHOW,
        );
    }
}
#[derive(Default)]
struct Edge {
    on: bool,
    count: u8,
}
impl Edge {
    fn sample(&mut self, bad: bool, limit: u8) -> Option<bool> {
        if bad == self.on {
            self.count = 0;
            return None;
        }
        self.count = self.count.saturating_add(1);
        if self.count < limit {
            return None;
        }
        self.on = bad;
        self.count = 0;
        Some(bad)
    }
    fn alert(
        &mut self,
        category: Category,
        id: usize,
        bad: bool,
        limits: (u8, u8),
        fail: (&str, &str),
        recovery: (&str, &str),
    ) {
        if let Some(problem) = self.sample(bad, if bad { limits.0 } else { limits.1 }) {
            let (title, body) = if problem { fail } else { recovery };
            emit(
                category,
                id,
                title,
                body,
                if problem { NIIF_WARNING } else { NIIF_INFO },
            )
        }
    }
}
#[derive(Default)]
struct Heat {
    since: Option<Instant>,
    level: u8,
}
impl Heat {
    fn update(&mut self, t: usize, now: Instant, threshold_c: u64) -> Option<u8> {
        let old = self.level;
        if t == 0 {
            self.since = None;
            return None;
        }
        let warning = threshold_c.saturating_mul(1000);
        let t = t as u64;
        if t >= warning.saturating_add(10000) {
            self.level = 2
        } else if t >= warning {
            if now.duration_since(*self.since.get_or_insert(now)) >= Duration::from_secs(30)
                && self.level == 0
            {
                self.level = 1
            }
        } else {
            self.since = None;
            if t < warning.saturating_sub(5000) {
                self.level = 0
            }
        }
        (old != self.level).then_some(self.level)
    }
}
#[derive(Default)]
struct SiteState {
    last: u64,
    edge: Edge,
}
impl SiteState {
    fn sample(&mut self, checked: u64, healthy: bool, max_gap: u64) -> Option<bool> {
        if checked <= self.last {
            return None;
        }
        if checked - self.last > max_gap {
            self.edge.count = 0;
        }
        self.last = checked;
        self.edge.sample(!healthy, 2)
    }
}

#[derive(Default)]
pub struct Tracker {
    sites: HashMap<String, SiteState>,
    missing: Edge,
    direct: Edge,
    guard: Edge,
    sensor: Edge,
    heat: Heat,
    lowmem: Edge,
    disk: Edge,
    uptime: Option<f64>,
}
impl Tracker {
    fn site_state(&mut self, name: &str) -> &mut SiteState {
        // Keep tracking new services even after the provider has renamed old entries.
        if self.sites.len() >= 128 && !self.sites.contains_key(name) {
            if let Some(oldest) = self
                .sites
                .iter()
                .min_by_key(|(_, state)| state.last)
                .map(|(key, _)| key.clone())
            {
                self.sites.remove(&oldest);
            }
        }
        self.sites.entry(name.to_owned()).or_default()
    }

    fn observe_sites(&mut self, id: usize, snapshot: &Value, now: u64) {
        let Some(sites) = snapshot["sites"].as_array() else {
            return;
        };
        let mut failed = Vec::new();
        let mut recovered = Vec::new();
        for row in sites.iter().filter(|s| s["kind"] == "service").take(12) {
            let Some(name) = row["name"]
                .as_str()
                .filter(|n| !n.is_empty() && n.len() <= 256 && !n.chars().any(char::is_control))
            else {
                continue;
            };
            if !crate::services::fresh(row, now) {
                continue;
            }
            let (Some(checked), Some(ok)) = (row["checked"].as_u64(), row["ok"].as_bool()) else {
                continue;
            };
            let gap = crate::services::ttl(row);
            let state = self.site_state(name);
            match state.sample(checked, ok, gap) {
                Some(true) => failed.push(name),
                Some(false) => recovered.push(name),
                None => {}
            }
        }
        for (names, title, kind) in [
            (failed, "Сервисы недоступны", NIIF_WARNING),
            (recovered, "Сервисы восстановлены", NIIF_INFO),
        ] {
            if !names.is_empty() {
                emit(Category::Sites, id, title, &names.join(", "), kind);
            }
        }
    }

    pub fn observe(&mut self, id: usize, v: &Value, mode: usize) {
        let temp = v["cpu_temp"]
            .as_u64()
            .filter(|n| *n < 150_000)
            .unwrap_or_default() as usize;
        TEMP.store(temp, Relaxed);
        self.missing.alert(
            Category::Router,
            id,
            v.is_null(),
            (3, 2),
            (
                "Нет связи с роутером",
                "Проверьте подключение к локальной сети и доступность API роутера.",
            ),
            (
                "Связь с роутером восстановлена",
                "Монитор снова получает данные роутера.",
            ),
        );
        let prefs = &config::get().monitor;
        let event = self.heat.update(temp, Instant::now(), prefs.temp_c);
        HOT.store(self.heat.level > 0, Relaxed);
        if v.is_null() {
            return;
        }
        if let Ok(elapsed) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            self.observe_sites(id, v, elapsed.as_secs());
        }
        if let Some(now) = v["time"].as_f64() {
            if self.uptime.replace(now).is_some_and(|prev| prev > now + 2.) {
                emit(
                    Category::Router,
                    id,
                    "Роутер перезагрузился",
                    "Роутер снова доступен. Проверяем состояние сети.",
                    NIIF_INFO,
                )
            }
        }
        if let Some(level) = event {
            let (title, kind) = match level {
                2 => ("Сильный нагрев CPU", NIIF_ERROR),
                1 => ("Высокая температура CPU", NIIF_WARNING),
                _ => ("CPU остыл", NIIF_INFO),
            };
            emit(
                Category::Router,
                id,
                title,
                &format!("Температура процессора роутера {}.", reading()),
                kind,
            )
        }
        if temp > 0 || (v["basic"] != true && v["version"] != 2) {
            self.sensor.alert(
                Category::Router,
                id,
                temp == 0,
                (5, 2),
                ("Нет показаний CPU", "Датчик температуры недоступен."),
                (
                    "Датчик CPU доступен",
                    "Показания температуры восстановлены.",
                ),
            );
        }
        if mode != router::UNKNOWN {
            self.guard.alert(
                Category::Vpn,
                id,
                mode == router::ERROR,
                (2, 2),
                (
                    "Ошибка Fail-Open",
                    "Проверьте службу аварийной маршрутизации.",
                ),
                (
                    "Fail-Open работает",
                    "Контроль аварийной маршрутизации восстановлен.",
                ),
            );
        } else {
            self.guard.count = 0;
        }
        if matches!(mode, router::NORMAL | router::DIRECT | router::RECOVERING) {
            let (warning, recovery) = failopen_messages(config::get().demo());
            self.direct.alert(
                Category::Vpn,
                id,
                mode != router::NORMAL,
                (1, 1),
                ("Аварийный режим", warning),
                ("Штатная маршрутизация", recovery),
            );
        }
        if let Some((_, mem)) = router::counter_pair(&v["ram"]) {
            let low = prefs.ram_mb;
            let clear = low.saturating_add(low.min(12));
            self.lowmem.alert(
                Category::Router,
                id,
                mem < (if self.lowmem.on { clear } else { low }).saturating_mul(1024),
                (6, 3),
                (
                    "Мало оперативной памяти",
                    &format!("На роутере доступно менее {low} МиБ RAM."),
                ),
                (
                    "Память освобождена",
                    &format!("На роутере доступно не менее {clear} МиБ RAM."),
                ),
            );
        }
        if let Some((t, u)) = router::counter_pair(&v["disk"]) {
            let full = prefs.disk_pct;
            let clear = full.saturating_sub(5).max(1);
            self.disk.alert(
                Category::Router,
                id,
                u as u128 * 100 >= t as u128 * (if self.disk.on { clear } else { full }) as u128,
                (3, 2),
                (
                    "Хранилище заполнено",
                    &format!("На роутере занято не менее {full}% хранилища."),
                ),
                (
                    "Место освобождено",
                    &format!("Занято менее {clear}% хранилища."),
                ),
            )
        }
    }
}
#[derive(Default)]
struct WanRounds(Option<u64>);
impl WanRounds {
    fn fresh(&mut self, checked: Option<u64>, outage: &mut Edge) -> bool {
        let Some(now) = checked else { return true };
        if let Some(last) = self.0 {
            if now == last {
                return false;
            }
            if now < last || now - last > 150 {
                outage.count = 0;
            }
        }
        self.0 = Some(now);
        true
    }
}
pub fn net_loop(id: usize) {
    let mut rounds = WanRounds::default();
    let mut outage = Edge::default();
    let mut errors = 0u8;
    while !lifecycle::stopping() {
        if !router::supports(router::INTERNET) {
            WAN.store(UNCHECKED, Relaxed);
            errors = 0;
            outage = Edge::default();
            rounds = WanRounds::default();
            if lifecycle::wait(Duration::from_secs(5)) {
                return;
            }
            continue;
        }
        // Legacy live link checks may have no timestamp. A dated result
        // must not masquerade as fresh just because the same cache was read.
        let result = data::internet().filter(|(_, stamp)| {
            stamp.is_none_or(|t| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .is_ok_and(|now| router::recent_stamp(t, now.as_secs(), 150))
            })
        });
        if lifecycle::stopping() {
            return;
        }
        let old = wan();
        let mut seconds = 15;
        let checked = result.as_ref().and_then(|(_, stamp)| *stamp);
        match result.as_ref().map(|(value, _)| value.as_str()) {
            Some(value @ ("up" | "down" | "link" | "route")) => {
                errors = 0;
                let bad = value != "up";
                let why = match value {
                    "link" => "На порту WAN нет соединения. Проверьте кабель.",
                    "route" => "Нет маршрута IPv4 через WAN.",
                    _ => "Проверки HTTPS через WAN не прошли. Возможен сбой DNS или провайдера.",
                };
                if rounds.fresh(checked, &mut outage) {
                    outage.alert(
                        Category::Wan,
                        id,
                        bad,
                        (2, 2),
                        ("Нет доступа в интернет", why),
                        (
                            "Интернет восстановлен",
                            "Роутер снова выходит в интернет через WAN.",
                        ),
                    );
                }
                if bad != outage.on {
                    seconds = 4
                }
                if outage.on {
                    WAN.store(DOWN, Relaxed)
                } else if !bad {
                    WAN.store(UP, Relaxed)
                }
            }
            _ => {
                errors = errors.saturating_add(1);
                outage.count = 0;
                seconds = 5;
                if errors >= 2 {
                    WAN.store(UNCHECKED, Relaxed)
                }
            }
        }
        if old != wan() {
            unsafe {
                PostMessageW(id as HWND, WM_APP + 2, 0, 0);
            }
        }
        if lifecycle::wait(Duration::from_secs(seconds)) {
            return;
        }
    }
}
// Missing optional sources must not mask a VPN outage.
fn vpn_observable(
    has_router: bool,
    failopen: bool,
    internet: bool,
    mode: usize,
    net: usize,
) -> bool {
    !has_router
        || ((mode == router::NORMAL || (!failopen && mode == router::UNKNOWN))
            && (net == UP || (!internet && net == UNCHECKED)))
}
#[derive(Default)]
pub struct Vpn {
    api: Edge,
    failure: Edge,
}
impl Vpn {
    pub fn observe(&mut self, id: usize, s: &State) {
        if !vpn_observable(
            config::get().has_router(),
            router::supports(router::FAILOPEN),
            router::supports(router::INTERNET),
            router::mode(),
            wan(),
        ) {
            self.api.count = 0;
            self.failure.count = 0;
            return;
        }
        self.api.alert(
            Category::Vpn,
            id,
            !s.enabled && s.total == 0,
            (2, 1),
            (
                "Mihomo не отвечает",
                "Проверьте доступность API Mihomo и профиль VPN.",
            ),
            ("Связь с Mihomo восстановлена", "Данные VPN снова доступны."),
        );
        if s.total == 0 {
            return;
        }
        let reason = if s.manual {
            "Выбранный вручную сервер не отвечает. Автопереключение отключено."
        } else {
            "Нет доступных серверов в группе или текущий узел недоступен."
        };
        if s.level == 3 || s.ping > 0 {
            self.failure.alert(
                Category::Vpn,
                id,
                s.level == 3,
                (2, 1),
                ("VPN недоступен", reason),
                ("VPN восстановлен", "Активный сервер снова отвечает."),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotating_service_list_evicts_oldest() {
        let mut tracker = Tracker::default();
        for n in 1..=128 {
            tracker.site_state(&n.to_string()).last = n;
        }
        assert_eq!(tracker.site_state("128").last, 128);
        assert!(tracker.sites.contains_key("1"));
        assert_eq!(tracker.site_state("new").sample(130, false, 150), None);
        assert_eq!(
            tracker.site_state("new").sample(131, false, 150),
            Some(true)
        );
        assert_eq!(tracker.sites.len(), 128);
        assert!(!tracker.sites.contains_key("1"));
    }
    #[test]
    fn live_failopen_warns_about_direct_traffic() {
        let (warning, recovery) = failopen_messages(false);
        assert!(warning.contains("без VPN"));
        assert!(!recovery.to_lowercase().contains("имитац"));
        assert!(failopen_messages(true).0.contains("имитация"));
    }
    #[test]
    fn optional_router_telemetry() {
        assert!(vpn_observable(
            false,
            true,
            true,
            router::UNKNOWN,
            UNCHECKED
        ));
        assert!(vpn_observable(
            true,
            false,
            false,
            router::UNKNOWN,
            UNCHECKED
        ));
        assert!(vpn_observable(true, false, true, router::UNKNOWN, UP));
        assert!(vpn_observable(true, true, false, router::NORMAL, UNCHECKED));
        assert!(!vpn_observable(
            true,
            true,
            true,
            router::UNKNOWN,
            UNCHECKED
        ));
        assert!(vpn_observable(true, true, true, router::NORMAL, UP));
        for feature in [true, false] {
            assert!(!vpn_observable(true, feature, feature, router::DIRECT, UP));
            assert!(!vpn_observable(
                true,
                feature,
                feature,
                router::NORMAL,
                DOWN
            ));
        }
    }
    #[test]
    fn no_spam() {
        let mut e = Edge::default();
        for (b, expected) in [
            (true, None),
            (false, None),
            (true, None),
            (true, Some(true)),
            (true, None),
            (false, None),
            (false, Some(false)),
            (false, None),
        ] {
            assert_eq!(e.sample(b, 2), expected)
        }
    }
    #[test]
    fn service_requires_two_distinct_recent_samples() {
        let mut site = SiteState::default();
        for (ts, ok, event) in [
            (100, false, None),
            (100, false, None),
            (90, false, None),
            (500, false, None),
            (560, false, Some(true)),
            (620, false, None),
            (680, true, None),
            (680, true, None),
            (740, false, None),
            (800, true, None),
            (860, true, Some(false)),
            (920, true, None),
        ] {
            assert_eq!(site.sample(ts, ok, 150), event);
        }
    }
    #[test]
    fn custom_temperature_has_hysteresis() {
        let mut heat = Heat::default();
        let start = Instant::now();
        assert_eq!(heat.update(75000, start, 75), None);
        let later = start + Duration::from_secs(31);
        assert_eq!(heat.update(75000, later, 75), Some(1));
        assert_eq!(heat.update(70000, later, 75), None);
        assert_eq!(heat.update(69999, later, 75), Some(0));
        assert_eq!(heat.update(85000, later, 75), Some(2));
    }
    #[test]
    fn thermal() {
        let mut h = Heat::default();
        let t = Instant::now();
        for (sec, temp, event) in [
            (0, 85000, None),
            (29, 86000, None),
            (30, 85000, Some(1)),
            (31, 95000, Some(2)),
            (32, 96000, None),
            (33, 82000, None),
            (34, 0, None),
            (35, 79000, Some(0)),
            (36, 97000, Some(2)),
        ] {
            assert_eq!(h.update(temp, t + Duration::from_secs(sec), 85), event)
        }
    }

    #[test]
    fn wan_outages_need_distinct_rounds() {
        let mut rounds = WanRounds::default();
        let mut outage = Edge::default();
        let mut sample = |stamp, bad| {
            if rounds.fresh(Some(stamp), &mut outage) {
                outage.sample(bad, 2)
            } else {
                None
            }
        };
        assert_eq!(sample(100, true), None);
        assert_eq!(sample(100, true), None);
        assert_eq!(sample(160, true), Some(true));
        assert_eq!(sample(220, false), None);
        assert_eq!(sample(220, false), None);
        assert_eq!(sample(280, false), Some(false));
        assert_eq!(sample(340, true), None);
        assert_eq!(sample(600, true), None);
        assert_eq!(sample(660, true), Some(true));
    }
}
