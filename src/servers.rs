use super::*;
use std::cell::RefCell;
thread_local! {
 static ORDER:RefCell<Order>=RefCell::new(Order::default());
 static TRANSITION:RefCell<Option<(Instant,bool)>>=const{RefCell::new(None)};
}
#[derive(Default)]
struct Order {
    held: bool,
    names: Vec<String>,
}
impl Order {
    fn update(&mut self, s: &State) {
        if self.held && !self.names.is_empty() && !s.rows.is_empty() {
            return;
        }
        // Keep the last displayed order for clicks, reusing unchanged names on repaint.
        if !self.names.iter().eq(s.rows.iter().map(|(_, name)| name)) {
            self.names = s.rows.iter().map(|r| r.1.clone()).collect();
        }
    }
    fn get<'a>(&self, s: &'a State, i: usize) -> Option<&'a (u64, String)> {
        let name = self.names.get(i)?;
        s.rows.iter().find(|r| &r.1 == name)
    }
}
pub fn row(s: &State, i: usize) -> Option<&(u64, String)> {
    ORDER.with_borrow(|o| o.get(s, i))
}
pub unsafe fn hover(h: HWND, x: i32, y: i32) {
    let held = !summary::open()
        && !router::direct()
        && (0..WIDTH).contains(&x)
        && (ROWS..footer(expanded())).contains(&y);
    ORDER.with_borrow_mut(|o| {
        if held != o.held {
            o.held = held;
            InvalidateRect(h, null(), 0);
        }
    })
}
pub fn hint(x: i32, y: i32) -> Option<String> {
    if summary::open() || router::direct() {
        return None;
    }
    let live = !config::get().demo();
    if session().tcp_wait.load(Relaxed)
        && router::tcp_allowed()
        && ((y >= 255 && (272..346).contains(&x)) || ((64..88).contains(&y) && x < 152))
    {
        return Some(
            session()
                .tcp_error
                .lock()
                .unwrap()
                .unwrap_or("Ждём адреса от роутера · ~ последний замер")
                .into(),
        );
    }
    if openwrt() {
        if (255..ROWS).contains(&y) {
            return match x {
                76..=173 => Some(
                    if expanded() {
                        "Свернуть список"
                    } else {
                        "Все серверы"
                    }
                    .into(),
                ),
                182..=271 => Some("Успешные HTTPS-проверки · до 20 последних".into()),
                272..=345 => Some("TCP · Соединение с ПК до порта узла".into()),
                346.. => Some("HTTPS · Проверка через узел с роутера".into()),
                _ => None,
            };
        }
        if y >= ROWS && (272..346).contains(&x) {
            return Some(
                if !router::supports(router::TCP_CHECK) {
                    "TCP не поддерживается адаптером"
                } else if config::get().tcp_enabled {
                    "TCP · Соединение с ПК до порта узла"
                } else {
                    "Проверка TCP отключена"
                }
                .into(),
            );
        }
    }
    if live && y < ROWS {
        return match (x, y) {
            (360.., 225..=254) => Some("Открыть журнал · Ctrl+L".into()),
            (0..185, 225..=254) if config::get().mihomo.routing.grouped => Some(
                if config::get().control() {
                    "Группа и направление трафика"
                } else {
                    "Только просмотр"
                }
                .into(),
            ),
            (0..185, 225..=254) if !config::get().control() => {
                Some("Управление отключено в настройках".into())
            }
            _ if toggle_hit(x, y) => Some("Настройки подключения · F1".into()),
            _ if check_hit(x, y) => Some(
                if config::get().ssh() {
                    "Проверить VPN через роутер · F5"
                } else {
                    "Обновить данные Mihomo · F5"
                }
                .into(),
            ),
            _ => None,
        };
    }
    let full = expanded();
    if (225..255).contains(&y) && x >= 185 || (255..ROWS).contains(&y) && x >= 305 {
        return Some(
            if x < 308 || (255..ROWS).contains(&y) && x < 349 {
                "TCP · Соединение с портом сервера с ПК"
            } else {
                "HTTPS · Запрос через VPN с роутера, до 5 с"
            }
            .into(),
        );
    }
    if !(ROWS..footer(full)).contains(&y) {
        return None;
    }
    let s = state();
    let (ms, name) = row(
        &s,
        first_row(s.rows.len(), full) + ((y - ROWS) / if full { FULL_H } else { ROW_H }) as usize,
    )?;
    if live {
        return Some(if x >= 335 && *ms == 0 {
            if s.https_failed.contains(name) {
                "Ошибка последней проверки Mihomo".into()
            } else {
                "Нет свежего замера".into()
            }
        } else if config::get().control() && !s.manual && !config::get().mihomo.routing.grouped {
            "Для выбора сервера включите «Вручную»".into()
        } else {
            clean(name).chars().take(52).collect()
        });
    }
    if x >= 346 && *ms == 0 {
        return Some(
            if s.https_failed.contains(name) {
                "Сбой HTTPS через VPN · лимит проверки 5 с"
            } else {
                "У сервера ещё нет результата HTTPS"
            }
            .into(),
        );
    }
    if x >= 264 {
        return Some(
            if x < 346 {
                "TCP · Соединение с портом сервера с ПК"
            } else {
                "HTTPS · Запрос через VPN с роутера, до 5 с"
            }
            .into(),
        );
    }
    if !s.manual && !config::get().mihomo.routing.grouped {
        return Some("Для выбора сервера включите «Вручную»".into());
    }
    Some(clean(name).chars().take(50).collect())
}
pub fn animating() -> bool {
    TRANSITION.with_borrow(Option::is_some)
}
pub unsafe fn animate(h: HWND, open: bool) {
    let mut enabled = 0i32;
    let animations = SystemParametersInfoW(
        SPI_GETCLIENTAREAANIMATION,
        0,
        (&mut enabled as *mut i32).cast(),
        0,
    ) != 0
        && enabled != 0;
    if animations && SetTimer(h, 793, 16, None) != 0 {
        TRANSITION.set(Some((Instant::now(), open)))
    }
}
pub unsafe fn tick(h: HWND) {
    if TRANSITION.with_borrow(|s| s.is_none_or(|(t, _)| t.elapsed() >= Duration::from_millis(150)))
    {
        KillTimer(h, 793);
        TRANSITION.set(None)
    }
    InvalidateRect(h, null(), 0);
}
use crate::drawing::{flag, BLUE, SOFT, TEXT as WHITE};
pub unsafe fn draw(dc: HDC, s: &State, map: &HashMap<String, u64>, full: bool) {
    let live = !config::get().demo();
    draw_mode(dc, s);
    if live {
        draw_live_actions(dc)
    } else {
        draw_demo_totals(dc, s, map)
    }
    draw_columns(dc, live, full);
    let saved = begin_transition(dc);
    let all = full || saved.is_some();
    let offset = first_row(s.rows.len(), all);
    let table = Table {
        dc,
        s,
        map,
        live,
        openwrt: openwrt(),
        tcp: router::tcp_allowed(),
        stability: stability(),
    };
    ORDER.with_borrow_mut(|o| o.update(s));
    let pitch = if all { FULL_H } else { ROW_H };
    for i in 0..if all { FULL_ROWS } else { SHORT_ROWS } {
        if let Some((ms, name)) = row(s, offset + i) {
            table.draw_row(name, *ms, ROWS + pitch * i as i32, pitch);
        }
    }
    if live && !openwrt() && s.rows.len() < 26 {
        summary::live_preview(dc, ROWS + FULL_H * s.rows.len().max(4) as i32 + 12);
    }
    if s.rows.is_empty() {
        text(
            dc,
            14,
            302,
            430,
            14,
            SOFT,
            false,
            DT_CENTER | DT_WORDBREAK,
            &s.label,
        )
    }
    if full && s.rows.len() > FULL_ROWS {
        let size = (footer(true) - ROWS) as usize;
        let h = size * FULL_ROWS / s.rows.len();
        rect(
            dc,
            439,
            ROWS + ((size - h) * offset / (s.rows.len() - FULL_ROWS)) as i32,
            3,
            h.max(4) as i32,
            SOFT,
            3,
        )
    }
    if let Some(id) = saved {
        RestoreDC(dc, id);
    }
}

unsafe fn draw_mode(dc: HDC, s: &State) {
    let center = |a, b, txt: &str, c| text(dc, a, 230, b, 13, c, true, DT_CENTER, txt);
    let cfg = config::get();
    if cfg.mihomo.routing.grouped {
        rect(dc, 13, 225, 171, 29, 0x203b39, 12);
        center(
            14,
            183,
            if cfg.control() {
                "Маршруты  ▾"
            } else {
                "Группы · просмотр  ▾"
            },
            BLUE,
        );
    } else if mode_hit(20, 230) {
        rect(dc, 13, 225, 171, 29, 0x202935, 12);
        for (a, b, txt, selected) in [
            (15, MODE_SPLIT, "Авто", !s.manual),
            (MODE_SPLIT, 182, "Вручную", s.manual),
        ] {
            let over = super::hover(a, 225, b, 254);
            if selected || over {
                rect(
                    dc,
                    a,
                    227,
                    b - a,
                    25,
                    if selected { 0x25445c } else { 0x2a3749 },
                    10,
                )
            }
            center(
                a,
                b,
                txt,
                if selected {
                    BLUE
                } else if over {
                    WHITE
                } else {
                    SOFT
                },
            )
        }
    } else {
        text(
            dc,
            16,
            230,
            290,
            14,
            SOFT,
            false,
            0,
            if cfg.control() {
                "Ручной выбор"
            } else {
                "Только просмотр"
            },
        );
    }
}
unsafe fn draw_live_actions(dc: HDC) {
    let cfg = config::get();
    for (x, end, name) in [
        (185, 271, "Настройки"),
        (
            271,
            360,
            if session().busy.load(Relaxed) {
                "Читаем…"
            } else if cfg.ssh() {
                "Проверить"
            } else {
                "Обновить"
            },
        ),
        (360, 439, "Журнал"),
    ] {
        text(
            dc,
            x,
            230,
            end,
            14,
            if super::hover(x, 225, end, 255) {
                WHITE
            } else {
                0x6ce1c4
            },
            false,
            DT_CENTER,
            name,
        );
    }
}
unsafe fn draw_demo_totals(dc: HDC, s: &State, map: &HashMap<String, u64>) {
    let positive = s
        .rows
        .iter()
        .filter(|(_, name)| map.get(name).is_some_and(|x| *x > 0))
        .count();
    let tcp = if s.rows.iter().any(|(_, name)| map.contains_key(name)) {
        positive.to_string()
    } else {
        "—".to_string()
    };
    let https = if s.online > 0 || !s.https_failed.is_empty() {
        s.online.to_string()
    } else {
        "—".to_string()
    };
    for (x, end, key, n) in [(203, 296, "TCP", tcp), (316, 428, "HTTPS", https)] {
        text(dc, x, 231, end, 12, SOFT, false, 0, key);
        text(
            dc,
            x,
            229,
            end,
            14,
            WHITE,
            true,
            DT_RIGHT,
            &if n == "—" {
                n
            } else {
                format!("{n}/{}", s.total)
            },
        )
    }
}
unsafe fn draw_columns(dc: HDC, live: bool, full: bool) {
    text(dc, 16, 260, 76, 12, SOFT, true, 0, "Сервер");
    let busy = session().testing.load(Relaxed) || session().busy.load(Relaxed);
    let action = |a, b, t: &str, disabled: bool| {
        let over = super::hover(a, 255, b, ROWS) && !disabled;
        text(
            dc,
            a,
            259,
            b,
            13,
            if disabled {
                SOFT
            } else if over {
                WHITE
            } else {
                BLUE
            },
            false,
            DT_CENTER,
            t,
        );
        if over {
            rect(dc, a + 6, 277, b - a - 12, 1, BLUE, 0)
        }
    };

    if !live || openwrt() {
        action(
            76,
            174,
            if full {
                "⌃  Свернуть"
            } else {
                "⌄  Развернуть"
            },
            false,
        );
    }
    if !live {
        action(
            175,
            305,
            if busy {
                "Обновление…"
            } else {
                "↻  Проверить VPN"
            },
            busy,
        );
    }
    if openwrt() {
        text(dc, 174, 260, 271, 12, SOFT, true, DT_RIGHT, "Стабильность");
    }
    if !live || openwrt() {
        if router::tcp_allowed() {
            text(dc, 305, 260, 341, 12, SOFT, true, DT_RIGHT, "TCP");
        }
        text(dc, 348, 260, 427, 12, SOFT, true, DT_RIGHT, "HTTPS");
    } else {
        text(dc, 308, 260, 427, 12, SOFT, true, DT_RIGHT, "Задержка");
    }
}
unsafe fn begin_transition(dc: HDC) -> Option<i32> {
    let (t, opening) = TRANSITION.with_borrow(|a| *a)?;
    summary::lower(dc);
    let v = (t.elapsed().as_secs_f32() / 0.15).min(1.);
    let f = if opening {
        1. - (1. - v).powi(3)
    } else {
        (1. - v).powi(3)
    };
    let id = SaveDC(dc);
    IntersectClipRect(
        dc,
        0,
        ROWS,
        WIDTH,
        LOWER_TOP + ((HEIGHT - LOWER_TOP) as f32 * f) as i32,
    );
    rect(dc, 0, ROWS, WIDTH, HEIGHT - ROWS, 0x11151e, 0);
    Some(id)
}
struct Table<'a> {
    dc: HDC,
    s: &'a State,
    map: &'a HashMap<String, u64>,
    live: bool,
    openwrt: bool,
    tcp: bool,
    stability: Value,
}
impl Table<'_> {
    unsafe fn draw_row(&self, n: &str, ms: u64, y: i32, pitch: i32) {
        let dc = self.dc;
        let s = self.s;
        let live = self.live;
        let active = n == s.now;
        let over = super::hover(8, y, 436, y + pitch);
        if active || over {
            rect(
                dc,
                8,
                y,
                428,
                pitch - 1,
                match (active, over) {
                    (true, true) => 0x244662,
                    (true, false) => 0x1d3448,
                    _ => 0x202b39,
                },
                10,
            )
        }
        let c = if active {
            BLUE
        } else if ms == 0 && !over {
            SOFT
        } else {
            WHITE
        };
        if live && !n.chars().any(|c| ('🇦'..='🇿').contains(&c)) {
            let color = if s.https_failed.contains(n) {
                0xff9486
            } else if ms == 0 {
                SOFT
            } else {
                0x5ee6c4
            };
            rect(dc, 25, y + pitch / 2 - 4, 8, 8, color, 8);
        } else {
            flag(dc, n, y + (pitch - 15) / 2);
        }
        let name = clean(n);
        let baseline = y + (pitch - 18) / 2;
        text(
            dc,
            51,
            baseline,
            if self.openwrt {
                STABILITY.start - 2
            } else if live {
                336
            } else {
                261
            },
            14,
            c,
            active,
            0,
            if live && !self.openwrt {
                &name
            } else {
                name.split(" (").next().unwrap_or("")
            },
        );

        self.draw_metrics(n, ms, baseline, c, active);
    }
    unsafe fn draw_metrics(&self, n: &str, ms: u64, baseline: i32, c: u32, active: bool) {
        let dc = self.dc;
        let s = self.s;
        if self.openwrt {
            let score = node_score(&self.stability, s, n);
            let (label, color) = score.cell();
            text(
                dc,
                STABILITY.start,
                baseline + 1,
                STABILITY.end - 4,
                13,
                color,
                active,
                DT_RIGHT,
                &label,
            );
        }
        if self.tcp {
            let left = tcp_value(self.map.get(n), false);
            text(
                dc,
                if self.openwrt { STABILITY.end + 1 } else { 264 },
                baseline,
                341,
                14,
                if active { BLUE } else { WHITE },
                active,
                DT_RIGHT,
                &left,
            );
        }
        let failed = s.https_failed.contains(n);
        let value = if failed { "Сбой".into() } else { delay(ms) };
        text(
            dc,
            346,
            baseline,
            427,
            14,
            if failed { 0xd79c90 } else { c },
            active,
            DT_RIGHT,
            &value,
        );
    }
}
#[test]
fn keep_hovered_identity() {
    let mut s = State {
        rows: vec![(1, "a".into()), (2, "b".into())],
        ..Default::default()
    };
    let mut o = Order::default();
    o.update(&s);
    o.held = true;
    s.rows.reverse();
    o.update(&s);
    assert_eq!(o.get(&s, 0).unwrap().1, "a");
    s.rows.pop();
    o.update(&s);
    assert!(o.get(&s, 0).is_none());
    o.held = false;
    o.update(&s);
    assert_eq!(o.get(&s, 0).unwrap().1, "b");
}

use serde_json::Value;
const STABILITY: std::ops::Range<i32> = 182..272;
const OK: u32 = 0x5ee6c4;
const WARN: u32 = 0xffcb70;
const RESERVE: u32 = 0xff9f58;
const BAD: u32 = 0xff8274;
struct Score<'a> {
    history: &'a [u8],
    pct: Option<u64>,
    raw: &'a Value,
}
impl<'a> Score<'a> {
    fn new(raw: &'a Value) -> Self {
        let history = raw["history"]
            .as_str()
            .filter(|s| s.len() <= 20 && s.bytes().all(|b| matches!(b, b'0' | b'1')))
            .unwrap_or_default()
            .as_bytes();
        let pct = raw["pct"]
            .as_f64()
            .filter(|p| (0.0..=100.0).contains(p))
            .map(|p| p.round() as u64);
        Self { history, pct, raw }
    }
    fn cell(&self) -> (String, u32) {
        let Some(pct) = self.pct else {
            return ("—".to_string(), SOFT);
        };
        let color = match pct {
            95..=100 => OK,
            80..=94 => WARN,
            50..=79 => RESERVE,
            _ => BAD,
        };
        if self.history.len() < 3 {
            (format!("{} из 3 · {pct}%", self.history.len()), SOFT)
        } else {
            (format!("{pct}%"), color)
        }
    }
    fn reason(&self) -> String {
        let reason = self.raw["reason"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Нет статуса автовыбора");
        let until = &self.raw["until"];
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if until.as_u64().unwrap_or_default() > now {
            let date = summary::stamp(until);
            return format!("{} · до {}", reason, date.get(10..).unwrap_or("—"));
        }
        if self.history.len() < 3 {
            return format!(
                "Накопление данных · {} из 3 · {}",
                self.history.len(),
                reason
            );
        }
        let streak = self.raw["streak"].as_u64().unwrap_or_default();
        if streak < 3 && self.history.contains(&b'0') && !reason.contains("/3") {
            return format!("{reason} · подряд {streak}/3");
        }
        reason.to_string()
    }
}

pub unsafe fn draw_stability_tip(dc: HDC, x: i32, y: i32) -> bool {
    let full = expanded();
    if !openwrt()
        || summary::open()
        || router::direct()
        || !STABILITY.contains(&x)
        || !(ROWS..footer(full)).contains(&y)
    {
        return false;
    }
    let name = {
        let s = state();
        let i = first_row(s.rows.len(), full)
            + ((y - ROWS) / if full { FULL_H } else { ROW_H }) as usize;
        let Some((_, n)) = row(&s, i) else {
            return false;
        };
        n.clone()
    };
    let v = stability();
    let current = state();
    let stat = node_score(&v, &current, &name);
    let h = 105;
    let top = if y - SCROLL.load(Relaxed) as i32 > h + 14 {
        y - h - 12
    } else {
        y + 22
    };
    let left = 36;
    let right = WIDTH - left;
    rect(dc, left, top, right - left, h, 0x51657c, 11);
    rect(dc, left + 1, top + 1, right - left - 2, h - 2, 0x1b2533, 10);
    let title = clean(&name);
    text(
        dc,
        left + 14,
        top + 8,
        right - 110,
        14,
        WHITE,
        true,
        0,
        title.split(" (").next().unwrap_or(""),
    );
    let ok = stat.history.iter().filter(|b| **b == b'1').count();
    let subtitle = if stat.pct.is_some() {
        format!("{} из {} успешно", ok, stat.history.len())
    } else {
        "Нет замеров".to_string()
    };
    text(
        dc,
        right - 128,
        top + 10,
        right - 14,
        12,
        SOFT,
        false,
        DT_RIGHT,
        &subtitle,
    );
    for i in 0usize..20 {
        let color = match i
            .checked_sub(20usize - stat.history.len())
            .and_then(|j| stat.history.get(j))
        {
            Some(b'1') => OK,
            Some(b'0') => BAD,
            _ => 0x394659,
        };
        rect(dc, left + 17 + i as i32 * 17, top + 35, 14, 12, color, 4);
    }
    text(
        dc,
        left + 14,
        top + 51,
        right - 14,
        12,
        SOFT,
        false,
        0,
        if stat.raw["source"] == "mihomo" {
            "История Mihomo · новые справа"
        } else {
            "Плановые HTTPS-проверки · новые справа"
        },
    );
    let reason = if stat.raw["source"] == "mihomo" {
        "По результатам последних замеров узла".into()
    } else if stat.raw.is_null() {
        "Нет данных о стабильности от роутера".into()
    } else {
        stat.reason()
    };
    text(
        dc,
        left + 14,
        top + 75,
        right - 14,
        13,
        WHITE,
        false,
        0,
        &reason,
    );
    true
}
#[test]
fn score_display() {
    use serde_json::json;
    for (p, c) in [
        (0, BAD),
        (49, BAD),
        (50, RESERVE),
        (79, RESERVE),
        (80, WARN),
        (94, WARN),
        (95, OK),
        (100, OK),
    ] {
        let v = json!({"history":"1110","pct":p});
        assert_eq!(Score::new(&v).cell(), (format!("{p}%"), c))
    }
    assert_eq!(Score::new(&json!({"pct":null})).cell(), ("—".into(), SOFT));
    assert_eq!(
        Score::new(&json!({"pct":100,"history":"11"})).cell().0,
        "2 из 3 · 100%"
    );
    assert_eq!(
        Score::new(&json!({"history":"0011","streak":2,"reason":"Проверка"})).reason(),
        "Проверка · подряд 2/3"
    );
    assert!(Score::new(&json!({"history":"??"})).history.is_empty());
}

fn node_score<'a>(v: &'a Value, s: &'a State, n: &str) -> Score<'a> {
    let score = Score::new(&v["nodes"][n]);
    if score.pct.is_none() {
        if let Some(h) = s.history.get(n) {
            return Score::new(h);
        }
    }
    score
}
fn stability() -> Value {
    if !openwrt() || !router::supports(router::STABILITY) {
        return Value::Null;
    }
    let mut snapshot = router::samples().1;
    snapshot
        .get_mut("stability")
        .map(Value::take)
        .unwrap_or_default()
}
fn openwrt() -> bool {
    config::get().has_router() && !config::get().demo()
}
