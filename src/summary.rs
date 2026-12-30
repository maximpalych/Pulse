use super::*;
use serde_json::Value;
use windows_sys::Win32::System::Time::FileTimeToSystemTime;
const WHITE: u32 = 0xdde4ee;
const SOFT: u32 = 0xa1b1c7;
const MINT: u32 = 0x5ee6c4;
const BLUE: u32 = 0x8bcbff;
const BAD: u32 = 0xff9486;
const LINE: u32 = 0x293443;

#[cfg(test)]
use crate::journal::{correlate, layout};
use crate::journal::{day_number, Entry, Journal, Slot, Status, PER};
use std::sync::Arc;
impl Entry {
    fn router(e: &Value) -> Self {
        let t = &e["time"];
        Self::from_router(
            e,
            format!("{}  {}", stamp(t).get(..8).unwrap_or("—"), clock(t)),
        )
    }
    fn color(&self) -> u32 {
        match self.status {
            Status::Failed => BAD,
            Status::HttpError => AMBER,
            Status::Recovered => MINT,
            Status::Switched | Status::Selected => BLUE,
            Status::Info => SOFT,
        }
    }
    fn label(&self) -> &'static str {
        match self.status {
            Status::Failed | Status::HttpError => "Сбой",
            Status::Recovered => "Восстановлено",
            Status::Switched => "Переключение",
            Status::Selected => "Выбор сервера",
            Status::Info => "Информация",
        }
    }
}
#[derive(Default)]
struct JournalView {
    view: usize,
    index: usize,
    filter: usize,
    visible: Vec<Option<Entry>>,
    selected: Option<Entry>,
    cached: Option<LocalJournal>,
}
thread_local! {
    static PAGE: std::cell::RefCell<JournalView> = std::cell::RefCell::new(JournalView::default());
}
const CLOSED: usize = 0;
const PC: usize = 1;
const HISTORY: usize = 2;

fn display_time(value: &Value) -> Option<SYSTEMTIME> {
    let t = value.as_u64().filter(|s| (1..=253402289999).contains(s))?;
    let ticks = (t + 11644473600) * 10000000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    unsafe {
        let mut d: SYSTEMTIME = zeroed();
        if FileTimeToSystemTime(&ft, &mut d) == 0 {
            return None;
        }
        if config::get().demo() {
            return Some(d);
        }
        let mut local: SYSTEMTIME = zeroed();
        (windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime(null(), &d, &mut local)
            != 0)
            .then_some(local)
    }
}
pub(super) fn stamp(value: &Value) -> String {
    let Some(d) = display_time(value) else {
        return "—".into();
    };
    format!(
        "{:02}.{:02}.{:02}  {:02}:{:02}",
        d.wDay,
        d.wMonth,
        d.wYear % 100,
        d.wHour,
        d.wMinute
    )
}
fn uptime(v: &Value) -> String {
    let Some(sec) = v.as_f64().filter(|sec| *sec >= 0.) else {
        return "—".into();
    };
    let s = sec as u64;
    let days = if s < 86400 {
        String::new()
    } else {
        format!("{} д  ", s / 86400)
    };
    format!(
        "{days}{:02}:{:02}:{:02}",
        s % 86400 / 3600,
        s % 3600 / 60,
        s % 60
    )
}
fn size(b: f64) -> String {
    let mut n = b;
    let mut unit = "Б";
    for suffix in ["КиБ", "МиБ", "ГиБ", "ТиБ"] {
        if n < 1024. {
            break;
        }
        n /= 1024.;
        unit = suffix
    }
    let digits = usize::from(n.fract() != 0. && n < 100.);
    format!("{n:.digits$} {unit}").replace('.', crate::i18n::decimal())
}
fn traffic(s: &Value) -> String {
    let used = match (s["upload"].as_u64(), s["download"].as_u64()) {
        (Some(u), Some(d)) => size(u as f64 + d as f64),
        _ => "—".to_string(),
    };
    match s["total"].as_u64().filter(|t| *t > 0) {
        Some(t) => format!("{used} / {}", size(t as f64)),
        None => used,
    }
}
fn events(v: &Value) -> &[Value] {
    v["events"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}
const AMBER: u32 = 0xffc270;
fn clock(t: &Value) -> String {
    match stamp(t).get(10..) {
        Some(s) => format!("{s}:{:02}", t.as_u64().unwrap_or_default() % 60),
        None => "—".into(),
    }
}
fn expiry_date(t: &Value) -> String {
    let Some(d) = display_time(t) else {
        return "—".into();
    };
    let month = [
        "янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
    ][d.wMonth as usize - 1];
    format!("{} {} {}", d.wDay, month, d.wYear)
}
fn recent(t: &Value, now: u64) -> String {
    let absolute = stamp(t);
    let Some(hm) = absolute.get(10..) else {
        return absolute;
    };
    let day = |value: &Value| {
        let d = display_time(value)?;
        day_number(&format!("{}.{}.{}", d.wDay, d.wMonth, d.wYear))
    };
    let delta = day(&Value::from(now))
        .zip(day(t))
        .map(|(today, then)| today - then);
    match delta {
        Some(0) => format!("Сегодня {hm}"),
        Some(1) => format!("Вчера {hm}"),
        _ => absolute,
    }
}
fn quota(s: &Value) -> Option<f64> {
    let total = s["total"].as_u64().filter(|n| *n > 0)?;
    Some((s["upload"].as_u64()? as f64 + s["download"].as_u64()? as f64) / total as f64)
}
fn result(site: &Value, stale: bool) -> (String, u32) {
    if site["denied"] == true {
        return ("Запрещён".into(), SOFT);
    }
    if stale || site["code"] == -1 {
        return ("—".into(), SOFT);
    }
    match site["ok"].as_bool() {
        Some(true) => match site["ms"].as_u64() {
            Some(ms) => (
                format!("{ms} мс"),
                if ms
                    >= (if site["kind"] == "wan" {
                        1000
                    } else {
                        config::get().monitor.latency_ms
                    })
                {
                    AMBER
                } else {
                    WHITE
                },
            ),
            None => ("OK".into(), WHITE),
        },
        Some(false) if site["status"].as_u64().unwrap_or_default() > 0 => {
            (format!("HTTP {}", site["status"]), BAD)
        }
        Some(false) => (
            match site["code"].as_i64() {
                Some(28) => "Тайм-аут",
                Some(6) => "Сбой DNS",
                Some(35 | 60) => "Сбой TLS",
                _ => "Нет ответа",
            }
            .into(),
            BAD,
        ),
        None => ("—".into(), SOFT),
    }
}
const EVENTS_TOP: i32 = 861;
const CHECK_LEFT: i32 = 313;
const CHECK_BOTTOM: i32 = LOWER_TOP + 34;
pub fn lower_hit(x: i32, y: i32) -> bool {
    if config::get().has_router() && !config::get().demo() && router::samples().1.is_null() {
        return false;
    }
    if config::get().has_router() && router::samples().1["basic"] == true {
        return false;
    }
    (config::get().demo() || router::supports(router::SITE))
        && (LOWER_TOP..CHECK_BOTTOM).contains(&y)
        && (CHECK_LEFT..WIDTH).contains(&x)
        || (EVENTS_TOP..HEIGHT).contains(&y) && (0..WIDTH).contains(&x)
}
pub unsafe fn lower_click(_: HWND, x: i32, y: i32) {
    if lower_hit(x, y) {
        if y < CHECK_BOTTOM {
            site::open()
        } else {
            show()
        }
    }
}
pub unsafe fn lower(dc: HDC) {
    let v = router::samples().1;
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    rect(dc, 0, LOWER_TOP, WIDTH, HEIGHT - LOWER_TOP, 0x111720, 0);
    if v.is_null() && !config::get().demo() {
        l(
            16,
            490,
            420,
            16,
            SOFT,
            true,
            if config::get().routeros.is_some() {
                "Нет данных RouterOS"
            } else {
                "Нет данных от OpenWrt"
            },
        );
        l(
            16,
            523,
            420,
            14,
            SOFT,
            false,
            "Проверяем соединение с роутером.",
        );
        l(
            16,
            547,
            420,
            14,
            SOFT,
            false,
            "Опрос Mihomo продолжается независимо.",
        );
        l(16, 582, 420, 14, BLUE, false, "F1   Настройки подключения");
        return;
    }
    if v["basic"] == true {
        l(16, 477, 205, 15, WHITE, true, "Время работы");
        r(205, 477, 425, 15, MINT, true, &uptime(&v["time"]));
        l(
            16,
            512,
            425,
            14,
            SOFT,
            false,
            if config::get().routeros.is_some() {
                "RouterOS   ·   Базовая телеметрия"
            } else {
                "OpenWrt   ·   Базовая телеметрия"
            },
        );
        live_preview(dc, 550);
        return;
    }
    for y in [LOWER_TOP, 737, EVENTS_TOP] {
        rect(dc, 0, y, WIDTH, 31, 0x18212e, 0);
        rect(dc, 0, y, WIDTH, 1, 0x222d3b, 0)
    }
    for y in [641, 675] {
        rect(dc, 16, y, 412, 1, 0x222d3b, 0)
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let sites = v["sites"].as_array().map(Vec::as_slice).unwrap_or_default();

    draw_services(dc, sites, now);
    draw_wan(dc, sites, v["checked"].as_u64(), now);
    draw_subscription(dc, &v, now);
    draw_recent(dc, &v);
}
unsafe fn action(dc: HDC, y: i32, label: &str, hot: bool, width: i32) {
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    r(
        308,
        y + 9,
        428,
        12,
        if hot { WHITE } else { BLUE },
        false,
        label,
    );
    if hot {
        rect(dc, 428 - width, y + 26, width, 1, BLUE, 0)
    }
}
unsafe fn draw_services(dc: HDC, sites: &[Value], now: u64) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    let services = sites
        .iter()
        .filter(|s| s["kind"] == "service")
        .collect::<Vec<_>>();
    let mut measured = 0;
    let mut good = 0;
    let mut latest = 0;
    for site in &services {
        if crate::services::fresh(site, now) {
            measured += 1;
            good += usize::from(site["ok"] == true);
            latest = latest.max(site["checked"].as_u64().unwrap_or_default());
        }
    }
    l(16, 469, 95, 14, WHITE, true, "Сервисы");
    if measured == 0 {
        l(96, 471, 285, 12, SOFT, false, "Нет свежих данных")
    } else {
        l(
            96,
            469,
            167,
            14,
            if good == measured { MINT } else { AMBER },
            true,
            &format!("{good} / {measured}"),
        );
        let detail = if measured < services.len() {
            format!("Нет данных · {}", services.len() - measured)
        } else {
            format!(
                "{} {}",
                clock(&Value::from(latest)),
                if config::get().demo() {
                    "UTC"
                } else {
                    "местн."
                }
            )
        };
        l(168, 471, 285, 12, SOFT, false, &detail);
    }
    let check_hover = super::hover(CHECK_LEFT, LOWER_TOP, WIDTH, CHECK_BOTTOM);
    if config::get().demo() || router::supports(router::SITE) {
        action(dc, LOWER_TOP, "↗  Проверить сайт", check_hover, 104);
    }
    for (i, s) in services.iter().take(12).enumerate() {
        let x = 16 + (i / 6) as i32 * 215;
        let y = 495 + (i % 6) as i32 * 23;
        let (val, color) = result(s, !crate::services::fresh(s, now));
        let dot = match color {
            BAD => BAD,
            SOFT => SOFT,
            _ => MINT,
        };
        rect(dc, x, y + 7, 6, 6, dot, 6);
        l(
            x + 14,
            y,
            x + 114,
            14,
            WHITE,
            false,
            s["name"].as_str().unwrap_or("—"),
        );
        r(
            x + 114,
            y,
            x + 197,
            14,
            color,
            color == AMBER || color == BAD,
            &val,
        );
    }
    if services.is_empty() {
        l(
            16,
            553,
            428,
            14,
            SOFT,
            false,
            "Ожидание результатов проверок…",
        )
    }
}
fn wan_fresh(site: &Value, fallback: Option<u64>, now: u64) -> bool {
    let checked = match site.get("checked") {
        Some(stamp) => stamp.as_u64(),
        None => fallback,
    };
    checked.is_some_and(|t| crate::router::recent_stamp(t, now, 75))
}
unsafe fn draw_wan(dc: HDC, sites: &[Value], batch: Option<u64>, now: u64) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    l(16, 650, 61, 12, SOFT, true, "WAN");
    for (i, s) in sites
        .iter()
        .filter(|s| s["kind"] == "wan")
        .take(3)
        .enumerate()
    {
        let x = 57 + i as i32 * 129;
        if i > 0 {
            rect(dc, x - 9, 651, 1, 15, 0x354151, 0)
        }
        let (val, c) = result(s, !wan_fresh(s, batch, now));
        l(
            x,
            650,
            x + 65,
            12,
            SOFT,
            false,
            s["name"].as_str().unwrap_or("—"),
        );
        r(
            x + 65,
            650,
            x + 113,
            12,
            c,
            false,
            if c == BAD { "Сбой" } else { &val },
        );
    }
}
unsafe fn draw_subscription(dc: HDC, v: &Value, now: u64) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    let field = |i: i32, y, key: &str, val: &str, error: bool| {
        let x = 16 + i * 141;
        l(
            x,
            y,
            x + 130,
            12,
            if error { BAD } else { SOFT },
            false,
            key,
        );
        l(x, y + 20, x + 130, 14, WHITE, false, val);
    };
    field(0, 685, "Время работы", &uptime(&v["time"]), false);
    field(1, 685, "Копия роутера", &recent(&v["backup"], now), false);
    if config::get().demo() {
        field(2, 685, "Обновлено · UTC", &clock(&v["checked"]), false)
    } else {
        field(2, 685, "Копия на ПК", &recent(&v["pc_backup"], now), false)
    }

    let s = &v["subscription"];
    let usage = quota(s);
    let (status, c) = match s["status"].as_str() {
        _ if s["expire"].as_u64().is_some_and(|t| t > 0 && t <= now) => ("Срок истёк", BAD),
        Some("error") => ("Ошибка обновления", BAD),
        _ if usage.is_some_and(|u| u >= 1.) => ("Лимит исчерпан", BAD),
        Some("ok") => ("Проверена", MINT),
        _ => ("Нет данных", SOFT),
    };
    l(16, 745, 190, 14, WHITE, true, "Подписка VPN");
    r(190, 745, 428, 14, c, true, status);
    l(16, 770, 84, 12, SOFT, false, "Трафик");
    l(84, 768, 344, 14, WHITE, false, &traffic(s));
    if let Some(q) = usage {
        let color = if q >= 1. {
            BAD
        } else if q >= 0.9 {
            AMBER
        } else {
            MINT
        };
        let pct = if (0.995..1.).contains(&q) {
            "<100%".into()
        } else {
            format!("{:.0}%", 100. * q)
        };
        r(
            345,
            768,
            428,
            14,
            if q >= 0.9 { color } else { WHITE },
            true,
            &pct,
        );
        rect(dc, 16, 794, 412, 5, LINE, 5);
        let width = (412. * q.clamp(0., 1.)).round() as i32;
        if width > 0 {
            rect(dc, 16, 794, width, 5, color, 5)
        }
    }
    field(0, 810, "Проверка", &recent(&s["checked"], now), false);
    field(1, 810, "Обновление", &recent(&s["updated"], now), false);
    field(2, 810, "Действует до", &expiry_date(&s["expire"]), false);
}
unsafe fn draw_recent(dc: HDC, v: &Value) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    l(
        16,
        871,
        255,
        14,
        WHITE,
        true,
        if config::get().demo() {
            "События · UTC"
        } else {
            "События · Местное время"
        },
    );
    let log_hover = super::hover(0, EVENTS_TOP, WIDTH, HEIGHT);
    action(dc, EVENTS_TOP, "›  Весь журнал", log_hover, 80);
    for (i, e) in events(v).iter().take(3).enumerate() {
        let y = 899 + i as i32 * 24;
        let row = Entry::router(e);
        l(16, y + 1, 81, 12, SOFT, false, &clock(&e["time"]));
        l(84, y + 1, 153, 12, row.color(), true, row.kind);
        l(154, y, 428, 14, WHITE, false, &row.msg);
    }
    if events(v).is_empty() {
        l(16, 899, 428, 14, SOFT, false, "Нет событий от роутера")
    }
}
const LIST_TOP: i32 = 158;
const PITCH: i32 = 27;
const LIST_BOTTOM: i32 = LIST_TOP + PER as i32 * PITCH;

fn clear_selection() {
    PAGE.with_borrow_mut(|page| {
        page.selected = None;
        page.visible.clear()
    });
}
fn line_index(y: i32) -> Option<usize> {
    if !(LIST_TOP..LIST_BOTTOM).contains(&y) {
        return None;
    }
    let n = ((y - LIST_TOP) / PITCH) as usize;
    PAGE.with_borrow(|page| page.visible.get(n).and_then(Option::as_ref).map(|_| n))
}
fn today() -> i64 {
    let mut d: SYSTEMTIME = unsafe { zeroed() };
    unsafe {
        if config::get().demo() {
            windows_sys::Win32::System::SystemInformation::GetSystemTime(&mut d)
        } else {
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut d)
        }
    };
    day_number(&format!("{}.{}.{}", d.wDay, d.wMonth, d.wYear)).unwrap_or_default()
}
fn day_title(date: &str, now: i64) -> String {
    match day_number(date).map(|d| now - d) {
        Some(0) => format!("Сегодня  ·  {date}"),
        Some(1) => format!("Вчера  ·  {date}"),
        _ => date.into(),
    }
}
fn windows() -> bool {
    PAGE.with_borrow(|page| page.view) == PC
}
pub unsafe fn live_preview(dc: HDC, y: i32) {
    let mut y = y;
    if y + 224 < HEIGHT {
        let cfg = config::get();
        rect(dc, 12, y, 420, 104, 0x1b2431, 12);
        for (i, (a, b)) in [
            (
                "Опрос API",
                format!("Каждые {} с", cfg.intervals.poll_seconds),
            ),
            ("Замер устаревает", format!("Через {} с", cfg.stale_seconds)),
            (
                "Уведомления",
                if cfg.notifications {
                    "Вкл."
                } else {
                    "Выкл."
                }
                .to_string(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 24 + i as i32 * 137;
            text(dc, x, y + 11, x + 128, 12, SOFT, false, 0, a);
            text(dc, x, y + 32, x + 128, 14, WHITE, true, 0, &b);
        }
        rect(dc, 24, y + 61, 394, 1, LINE, 0);
        text(
            dc,
            24,
            y + 73,
            418,
            12,
            SOFT,
            false,
            0,
            "«Обновить» читает данные без запуска новой проверки.",
        );
        y += 117;
    }
    rect(dc, 16, y, 412, 1, LINE, 0);
    text(dc, 16, y + 12, 280, 14, WHITE, true, 0, "Последние события");
    text(
        dc,
        280,
        y + 14,
        427,
        12,
        SOFT,
        false,
        DT_RIGHT,
        "Местное время",
    );
    let local = session().events.snapshot();
    let rows = &local.rows;
    if rows.is_empty() {
        text(dc, 16, y + 44, 425, 13, SOFT, false, 0, "Событий пока нет");
    }
    for (i, e) in rows.iter().take(18).enumerate() {
        let top = y + 44 + i as i32 * 28;
        if top + 24 > HEIGHT {
            break;
        }
        text(dc, 16, top + 1, 82, 12, SOFT, false, 0, e.time());
        rect(dc, 90, top + 6, 7, 7, e.color(), 7);
        text(dc, 109, top, 427, 14, WHITE, false, 0, &e.msg);
    }
}

struct LocalJournal {
    filter: usize,
    source: Arc<Journal>,
    journal: Arc<Journal>,
}
impl LocalJournal {
    fn valid(&self, filter: usize, source: &Arc<Journal>) -> bool {
        self.filter == filter && Arc::ptr_eq(&self.source, source)
    }
}

fn journal() -> Arc<Journal> {
    let filter = PAGE.with_borrow(|page| page.filter);
    if !windows() {
        let rows = events(&router::samples().1)
            .iter()
            .map(Entry::router)
            .collect();
        return Arc::new(Journal::prepare(rows, filter));
    }
    let source = session().events.snapshot();
    if filter == 0 {
        return source;
    }
    PAGE.with_borrow_mut(|page| {
        if let Some(old) = page
            .cached
            .as_ref()
            .filter(|old| old.valid(filter, &source))
        {
            return old.journal.clone();
        }
        let journal = Arc::new(source.filtered(filter));
        page.cached = Some(LocalJournal {
            filter,
            source,
            journal: journal.clone(),
        });
        journal
    })
}
pub fn open() -> bool {
    PAGE.with_borrow(|page| page.view) != CLOSED
}

fn reset(view: usize) {
    PAGE.set(JournalView {
        view,
        ..Default::default()
    });
    SCROLL.store(0, Relaxed);
}
pub fn close() {
    reset(CLOSED)
}
pub fn show() {
    reset(if config::get().has_router() {
        HISTORY
    } else {
        PC
    })
}
pub fn pc() {
    reset(PC)
}
pub fn flip(next: bool) {
    clear_selection();
    let max = journal().sheets.len() - 1;
    let i = PAGE.with_borrow(|page| page.index).min(max);

    PAGE.with_borrow_mut(|page| {
        page.index = if next {
            (i + 1).min(max)
        } else {
            i.saturating_sub(1)
        }
    });
    SCROLL.store(0, Relaxed);
}
const FILTERS: [(i32, i32, &str); 5] = [
    (16, 72, "Все"),
    (76, 139, "Сбои"),
    (143, 278, "Восстановления"),
    (282, 340, "VPN"),
    (344, 428, "Сервисы"),
];
fn filter_at(x: i32) -> Option<usize> {
    FILTERS
        .iter()
        .position(|&(a, b, _)| x >= a && x < b && (!windows() || a < 344))
}
pub fn hit(x: i32, y: i32) -> bool {
    match y {
        0..=45 => x < 160 || (windows() && x >= 287),
        50..=83 => config::get().has_router(),
        88..=125 => filter_at(x).is_some(),
        LIST_TOP..LIST_BOTTOM => (8..436).contains(&x) && line_index(y).is_some(),
        927.. => !(135..309).contains(&x),
        _ => false,
    }
}
pub unsafe fn click(h: HWND, x: i32, y: i32) {
    if !hit(x, y) {
        return;
    }
    match y {
        0..=45 if x < 160 => close(),
        0..=45 => alerts::open_log(h),
        50..=83 => {
            if x < 222 {
                show()
            } else {
                pc()
            }
        }
        88..=125 => {
            clear_selection();

            let filter = filter_at(x).unwrap_or(0);
            PAGE.with_borrow_mut(|page| {
                page.filter = filter;
                page.index = 0;
            });
            SCROLL.store(0, Relaxed)
        }
        LIST_TOP..LIST_BOTTOM => {
            if let Some(i) = line_index(y) {
                PAGE.with_borrow_mut(|page| page.selected = page.visible.get(i).cloned().flatten())
            }
        }
        _ => flip(x >= 309),
    }
}
pub unsafe fn draw(dc: HDC) {
    draw_header(dc);
    let journal = journal();
    let idx = PAGE
        .with_borrow(|page| page.index)
        .min(journal.sheets.len() - 1);
    draw_rows(dc, &journal, idx);
    draw_footer(dc, idx, journal.sheets.len(), journal.rows.len());
}
unsafe fn draw_header(dc: HDC) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    rect(dc, 0, 0, WIDTH, HEIGHT, 0x111720, 0);
    l(16, 14, 154, 15, MINT, true, "‹  Монитор");
    text(dc, 155, 12, 288, 17, WHITE, true, DT_CENTER, "Журнал");
    if windows() {
        r(290, 15, 428, 13, BLUE, true, "Открыть файл ↗")
    }
    if !config::get().has_router() {
        text(
            dc,
            16,
            57,
            428,
            14,
            SOFT,
            false,
            DT_CENTER,
            "Windows   ·   Местное время",
        );
    } else {
        let tabs = if config::get().demo() {
            ["Роутер · UTC", "Windows · UTC"]
        } else {
            ["Роутер · Местное", "Windows · Местное"]
        };
        for (i, t) in tabs.iter().enumerate() {
            let x = 16 + i as i32 * 209;
            let active = windows() == (i == 1);
            rect(
                dc,
                x,
                49,
                203,
                34,
                if active {
                    0x20433f
                } else if hover(x, 49, x + 203, 84) {
                    0x253a4a
                } else {
                    0x1b2533
                },
                10,
            );
            text(
                dc,
                x,
                56,
                x + 203,
                14,
                if active { MINT } else { SOFT },
                true,
                DT_CENTER,
                t,
            )
        }
    }
    for (i, &(a, b, t)) in FILTERS.iter().enumerate() {
        if windows() && i == 4 {
            continue;
        }
        let active = i == PAGE.with_borrow(|page| page.filter);
        if active {
            rect(dc, a, 93, b - a, 28, 0x233d55, 10)
        }
        text(
            dc,
            a,
            98,
            b,
            13,
            if active {
                BLUE
            } else if hover(a, 88, b, 126) {
                WHITE
            } else {
                SOFT
            },
            true,
            DT_CENTER,
            t,
        )
    }
}
unsafe fn draw_rows(dc: HDC, journal: &Journal, idx: usize) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);

    let rows = &journal.rows;
    let sheets = &journal.sheets;
    if rows.is_empty() {
        l(
            16,
            177,
            428,
            14,
            SOFT,
            false,
            if !windows() && router::samples().1.is_null() {
                "Нет связи с роутером"
            } else {
                "Нет событий по выбранному фильтру"
            },
        )
    }
    let slots = &sheets[idx];
    let visible = slots
        .iter()
        .map(|slot| match slot {
            Slot::Date(_) => None,
            Slot::Event(i) => Some(rows[*i].clone()),
        })
        .collect::<Vec<_>>();

    let selected = PAGE
        .with_borrow(|page| {
            page.selected.as_ref().and_then(|e| {
                visible.iter().position(|v| {
                    v.as_ref()
                        .is_some_and(|v| e.when == v.when && e.msg == v.msg)
                })
            })
        })
        .or_else(|| visible.iter().position(Option::is_some));
    draw_slots(dc, slots, rows, selected);
    if let Some(row) = selected.and_then(|i| visible[i].as_ref()) {
        draw_details(dc, row);
    }
    PAGE.with_borrow_mut(|page| page.visible = visible);
}
unsafe fn draw_slots(dc: HDC, slots: &[Slot], rows: &[Entry], selected: Option<usize>) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    for (x, end, key) in [
        (16, 83, "Время"),
        (86, 139, "Статус"),
        (141, 229, "Источник"),
        (233, 428, "Событие"),
    ] {
        l(x, 133, end, 12, SOFT, false, key)
    }
    let now = today();
    for (i, slot) in slots.iter().enumerate() {
        let y = LIST_TOP + i as i32 * PITCH;
        let e = match slot {
            Slot::Date(d) => {
                rect(dc, 8, y, 428, PITCH - 2, 0x182331, 6);
                l(16, y + 4, 428, 12, BLUE, true, &day_title(d, now));
                continue;
            }
            Slot::Event(j) => &rows[*j],
        };
        if Some(i) == selected || hover(8, y, 436, y + PITCH) {
            rect(
                dc,
                8,
                y,
                428,
                PITCH - 1,
                if Some(i) == selected {
                    0x1d3448
                } else {
                    0x1a2634
                },
                8,
            )
        }
        let (code, obj, body) = e.compact();
        l(16, y + 5, 84, 12, SOFT, false, e.time());
        l(86, y + 5, 138, 12, e.color(), true, code);
        l(141, y + 4, 229, 14, WHITE, false, obj);
        l(233, y + 4, 430, 14, 0xcad6e5, false, &body);
    }
}
unsafe fn draw_details(dc: HDC, row: &Entry) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);

    rect(dc, 12, 812, 420, 108, 0x182330, 12);
    l(23, 819, 232, 12, row.color(), true, row.label());
    r(233, 819, 418, 12, SOFT, false, &row.when);
    text(dc, 23, 840, 418, 14, WHITE, false, DT_WORDBREAK, &row.msg);
    if let Some(via) = &row.via {
        l(23, 875, 421, 12, SOFT, false, via)
    }
    if let Some(info) = &row.link {
        l(
            23,
            895,
            421,
            12,
            if row.status.failed() { MINT } else { SOFT },
            false,
            info,
        )
    } else if row.status.failed() {
        l(
            23,
            895,
            421,
            12,
            SOFT,
            false,
            "В доступной истории нет записи о восстановлении",
        )
    } else if row.status == Status::Recovered {
        l(
            23,
            895,
            421,
            12,
            SOFT,
            false,
            "В доступной истории нет записи о начале сбоя",
        )
    }
}
unsafe fn draw_footer(dc: HDC, idx: usize, count: usize, row_count: usize) {
    let l = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let r = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    rect(dc, 16, 926, 412, 1, LINE, 0);
    l(
        16,
        944,
        140,
        14,
        if idx > 0 { BLUE } else { SOFT },
        true,
        "‹  Новее",
    );
    text(
        dc,
        135,
        944,
        309,
        14,
        WHITE,
        true,
        DT_CENTER,
        &format!("{} из {}  ·  {} зап.", idx + 1, count, row_count),
    );
    r(
        309,
        944,
        428,
        14,
        if idx + 1 < count { BLUE } else { SOFT },
        true,
        "Старее  ›",
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn wan_samples_keep_their_own_age() {
        assert!(wan_fresh(&json!({}), Some(990), 1000));
        assert!(!wan_fresh(&json!({"checked":920}), Some(990), 1000));
        assert!(!wan_fresh(&json!({"checked":null}), Some(990), 1000));
        assert!(!wan_fresh(&json!({"checked":1100}), Some(990), 1000));
        assert_eq!(uptime(&json!(-1)), "—");
    }
    #[test]
    fn utc_and_optional_fields() {
        assert_eq!(stamp(&json!(1704067200)), "01.01.24  00:00");
        assert_eq!(stamp(&json!(0)), "—");
        assert_eq!(uptime(&json!(90061.5)), "1 д  01:01:01");
        assert_eq!(
            traffic(&json!({"upload":1048576,"download":0,"total":1073741824})),
            "1 МиБ / 1 ГиБ"
        );
        assert_eq!(traffic(&Value::Null), "—");
        assert_eq!(layout(&[]).len(), 1);
    }
    #[test]
    fn local_journal_cache_tracks_source_and_filter() {
        let source = Arc::new(Journal::prepare(vec![], 0));
        let cache = LocalJournal {
            filter: 1,
            source: source.clone(),
            journal: source.clone(),
        };
        assert!(cache.valid(1, &source));
        assert!(!cache.valid(0, &source));
        assert!(!cache.valid(1, &Arc::new(Journal::prepare(vec![], 0))));
    }
    #[test]
    fn journal_and_status() {
        let e = Entry::local("28.12.2026 01:19:17  VPN · авто · Германия → Франция");
        assert!(e.matches(3) && !e.matches(1));
        assert_eq!(e.label(), "Переключение");
        assert_eq!(e.compact(), ("VPN", "Авто", "Германия → Франция".into()));
        assert_eq!(e.time(), "01:19:17");
        assert_eq!(
            Entry::new(String::new(), "service", "OpenAI API не отвечает").compact(),
            ("FAIL", "OpenAI API", "Не отвечает".into())
        );
        assert!(Entry::new(String::new(), "service", "Claude · HTTP 403").matches(1));
        assert!(Entry::new(String::new(), "wan", "Доступ в интернет восстановлен").matches(2));
        assert_eq!(
            result(&json!({"ok":false,"status":403}), false).0,
            "HTTP 403"
        );
        assert_eq!(result(&json!({"ok":true,"ms":49}), true).0, "—");
    }
    #[test]
    fn old_route_switch_and_mihomo() {
        let mut rows = vec![
            Entry::router(&json!({"time":105,"kind":"vpn","text":"Италия снова доступен"})),
            Entry::router(
                &json!({"time":105,"kind":"vpn","text":"Авто · Великобритания → Италия"}),
            ),
            Entry::router(&json!({"time":101,"kind":"vpn","text":"Нет ответа от Mihomo"})),
            Entry::router(&json!({"time":100,"kind":"vpn","text":"Великобритания не отвечает"})),
        ];
        correlate(&mut rows);
        assert!(rows[0].msg.contains("сервер «Италия»"));
        assert!(rows[2].link.is_none());
        assert!(rows[3].via.as_ref().unwrap().contains("Италия"));
        assert!(rows[3].link.as_ref().unwrap().contains("5 с"));
    }
    #[test]
    fn service_links_before_filter() {
        let mut rows = vec![
            Entry::router(&json!({"time":165,"kind":"service","text":"YouTube снова доступен"})),
            Entry::router(&json!({"time":112,"kind":"service","text":"OpenAI API не отвечает"})),
            Entry::router(&json!({"time":100,"kind":"service","text":"YouTube не отвечает"})),
        ];
        correlate(&mut rows);
        rows.retain(|e| e.matches(1));
        assert!(rows[0].link.is_none());
        assert!(rows[1].link.as_ref().unwrap().contains("1 мин 5 с"));
    }
    #[test]
    fn day_headers() {
        let now = day_number("01.01.2027").unwrap();
        assert!(day_title("31.12.26", now).starts_with("Вчера"));
        assert!(day_title("01.01.27", now).starts_with("Сегодня"));
        let mut rows = vec![
            Entry::local("01.01.2027 00:00:15  Pulse · VPN восстановлен — ОК"),
            Entry::local("31.12.2026 23:59:55  Pulse · VPN недоступен — Сбой"),
        ];
        correlate(&mut rows);
        assert!(rows[1].link.as_ref().unwrap().contains("20 с"));
        let pages = layout(&rows);
        assert_eq!(pages[0].len(), 4);
        let mut many = vec![rows[0].clone(); 22];
        many.push(rows[1].clone());
        let pages = layout(&many);
        assert_eq!(pages.len(), 2);
        assert!(matches!(pages[1][0], Slot::Date(_)));
        assert!(matches!(pages[0].last(), Some(Slot::Event(_))));
    }
    #[test]
    fn lower_utc_midnight() {
        assert_eq!(expiry_date(&json!(1704067200)), "1 янв 2024");
        let now = 1704067200;
        assert_eq!(recent(&json!(now), now), "Сегодня 00:00");
        assert_eq!(recent(&json!(now - 1), now), "Вчера 23:59");
        assert_eq!(recent(&json!(now - 1 - 86400), now), "30.12.23  23:59");
        assert_eq!(recent(&Value::Null, now), "—");
    }
    #[test]
    fn lower_status_and_limits() {
        assert_eq!(
            quota(&json!({"upload":2,"download":3,"total":10})),
            Some(0.5)
        );
        assert_eq!(quota(&json!({"upload":2,"download":3,"total":0})), None);
        assert_eq!(quota(&json!({"total":10})), None);
        assert_eq!(
            Entry::local("10:10  Pulse · Сервисы недоступны — One").kind,
            "Сервис"
        );
        assert_eq!(
            Entry::local("10:15  Pulse · Сервисы восстановлены — One").kind,
            "Сервис"
        );
        let threshold = config::get().monitor.latency_ms;
        assert_eq!(result(&json!({"ok":true,"ms":threshold-1}), false).1, WHITE);
        assert_eq!(result(&json!({"ok":true,"ms":threshold}), false).1, AMBER);
        assert_eq!(result(&json!({"ok":false,"status":403}), false).1, BAD);
        assert_eq!(result(&json!({"ok":false,"code":-1}), false).1, SOFT);
        assert!(lower_hit(390, 480));
        assert!(!lower_hit(390, 501));
        assert!(lower_hit(390, 875));
        assert!(lower_hit(CHECK_LEFT, LOWER_TOP));
        assert!(!lower_hit(CHECK_LEFT - 1, LOWER_TOP));
        assert!(!lower_hit(CHECK_LEFT, CHECK_BOTTOM));
        assert!(!lower_hit(100, EVENTS_TOP - 1));
        assert!(lower_hit(100, EVENTS_TOP));
        assert!(!lower_hit(100, HEIGHT));
    }
}
