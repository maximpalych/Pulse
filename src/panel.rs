use super::*;
use crate::drawing::{code, flag, rgb, BLUE, MINT, SOFT, TEXT};
use std::cell::Cell;
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let f = |i: u32| {
        let v = ((a >> i) & 255) as f32;
        let u = ((b >> i) & 255) as f32;
        ((v + (u - v) * t.clamp(0., 1.)) as u32) << i
    };
    f(0) | f(8) | f(16)
}
use crate::drawing::GLOBE_LEFT;
const BANNER_H: i32 = 63;
pub const GLOBE_TIMER: usize = 796;

// Windows dispatches timers and paints on the same thread.
thread_local! {
    static FRAME: Cell<usize> = const { Cell::new(0) };
    static MOTION: Cell<bool> = Cell::new(std::fs::read_to_string(motion_path()).ok().as_deref() != Some("off"));
}
fn motion_path() -> std::path::PathBuf {
    alerts::path().with_file_name("globe-motion.txt")
}
pub fn globe_enabled() -> bool {
    MOTION.get()
}
pub unsafe fn toggle_globe(h: HWND) {
    set_motion(!globe_enabled());
    start_globe(h)
}
pub fn set_motion(enabled: bool) {
    MOTION.set(enabled);
    let _ = std::fs::write(motion_path(), if enabled { "on" } else { "off" });
}
pub unsafe fn start_globe(h: HWND) {
    KillTimer(h, GLOBE_TIMER);
    if globe_enabled() && IsWindowVisible(h) != 0 {
        SetTimer(h, GLOBE_TIMER, if globe::open() { 42 } else { 80 }, None);
    }
}
pub unsafe fn rotate(h: HWND) {
    if IsWindowVisible(h) == 0 {
        KillTimer(h, GLOBE_TIMER);
        return;
    }
    if globe::open() {
        InvalidateRect(h, null(), 0);
        return;
    }
    if summary::open() || router::direct() || SCROLL.load(Relaxed) > 0 || servers::animating() {
        return;
    }
    FRAME.set((FRAME.get() + 1) % 1200);
    InvalidateRect(
        h,
        &RECT {
            left: px(GLOBE_LEFT),
            top: px(33),
            right: px(WIDTH),
            bottom: px(96),
        },
        0,
    );
}
#[path = "globe.rs"]
pub mod globe;
use globe::banner;
unsafe fn map_panel(dc: HDC) {
    let percent = zoom();
    if percent != 100 {
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 100, 100, null_mut());
        SetViewportExtEx(dc, percent, percent, null_mut());
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
    }
}

unsafe fn draw_banner(dc: HDC, partial: bool) {
    let start = if partial { GLOBE_LEFT } else { 0 };
    let width = WIDTH - start;
    let phase = FRAME.get() as f32 * std::f32::consts::TAU / 1200.;
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as _,
        biWidth: width,
        biHeight: -BANNER_H,
        biPlanes: 1,
        biBitCount: 32,
        ..zeroed()
    };
    StretchDIBits(
        dc,
        start,
        33,
        width,
        BANNER_H,
        0,
        0,
        width,
        BANNER_H,
        banner(start, phase).as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}
#[test]
fn globe_frames() {
    let a = banner(0, 0.);
    let b = banner(GLOBE_LEFT, 0.);
    assert_ne!(b, banner(GLOBE_LEFT, 0.12));
    for (line, patch) in a
        .chunks(WIDTH as usize)
        .zip(b.chunks((WIDTH - GLOBE_LEFT) as usize))
    {
        assert_eq!(&line[GLOBE_LEFT as usize..], patch)
    }
}
pub unsafe fn draw(h: HWND) {
    let mut ps = zeroed();
    let dest = BeginPaint(h, &mut ps);
    if !globe::open()
        && ps.rcPaint.left == px(GLOBE_LEFT)
        && ps.rcPaint.top == px(33)
        && ps.rcPaint.bottom == px(96)
        && ps.rcPaint.right == px(WIDTH)
        && SCROLL.load(Relaxed) == 0
        && !summary::open()
        && !router::direct()
    {
        let saved = SaveDC(dest);
        map_panel(dest);
        draw_banner(dest, true);
        pointer::draw(dest);
        RestoreDC(dest, saved);
        EndPaint(h, &ps);
        return;
    }
    let dc = CreateCompatibleDC(dest);
    if dc.is_null() {
        EndPaint(h, &ps);
        return;
    }
    let bitmap = CreateCompatibleBitmap(dest, px(WIDTH), px(HEIGHT));
    let old = if bitmap.is_null() {
        null_mut()
    } else {
        SelectObject(dc, bitmap)
    };
    if old.is_null() {
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        EndPaint(h, &ps);
        return;
    }
    map_panel(dc);
    rect(dc, 0, 0, WIDTH, HEIGHT, 0x11151e, 0);
    if !globe::open() && !summary::open() && !router::direct() {
        draw_banner(dc, false);
    }
    SetBkMode(dc, TRANSPARENT as _);
    if globe::open() {
        globe::draw(dc)
    } else if summary::open() {
        summary::draw(dc)
    } else {
        draw_home(dc)
    }
    if !globe::open() {
        pointer::draw(dc);
    }
    SetMapMode(dc, MM_TEXT);
    let visible = px(HEIGHT - LIMIT.load(Relaxed) as i32);
    let offset = px(SCROLL.load(Relaxed) as i32).min(px(HEIGHT) - visible);
    BitBlt(dest, 0, 0, px(WIDTH), visible, dc, 0, offset, SRCCOPY);
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

unsafe fn draw_home(dc: HDC) {
    let s = state();
    draw_status(dc, &s);
    let direct = router::direct();
    let full = expanded();
    if direct {
        draw_direct(dc)
    } else {
        draw_connected(dc, &s, full)
    }
    drop(s);
    if config::get().has_router() && !full && (!servers::animating() || direct) {
        summary::lower(dc);
    }
}
unsafe fn draw_status(dc: HDC, s: &State) {
    let left = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let right = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);

    for (i, h) in [5, 11, 8, 15].into_iter().enumerate() {
        rect(dc, 16 + i as i32 * 5, 24 - h, 3, h, MINT, 3)
    }
    let (title, version_x) = if config::get().demo() {
        (i18n::tr("Pulse · ДЕМО"), 149)
    } else if config::get().has_router() {
        ("Pulse · OpenWrt".into(), 163)
    } else {
        ("Pulse · Mihomo".into(), 159)
    };
    left(41, 6, version_x, 14, TEXT, true, &title);
    let muted = mix(theme::fill(0x11151e), theme::ink(TEXT), 0.56);
    left(
        version_x,
        8,
        226,
        12,
        muted,
        false,
        concat!("v", env!("CARGO_PKG_VERSION")),
    );
    let a = if alerts::wan() == alerts::DOWN || alerts::hot() || session().failed.load(Relaxed) {
        0xff8274
    } else if s.level == 1 && (!config::get().has_router() || router::mode() == router::NORMAL) {
        MINT
    } else {
        rgb(accent(s))
    };
    rect(dc, 420, 13, 7, 7, a, 7);
    right(
        227,
        8,
        413,
        12,
        if a == MINT { TEXT } else { a },
        false,
        if alerts::wan() == alerts::DOWN {
            "Нет интернета"
        } else if alerts::hot() {
            "Высокая температура CPU"
        } else if session().failed.load(Relaxed) && config::get().mihomo.routing.grouped {
            "Ошибка команды"
        } else if config::get().has_router() && router::mode() != router::NORMAL {
            if router::mode() == router::UNKNOWN && !config::get().demo() {
                if router::samples().1.is_null() {
                    "Нет данных OpenWrt"
                } else if !router::supports(router::FAILOPEN) {
                    &s.label
                } else {
                    "Статус Fail-Open неизвестен"
                }
            } else {
                router::status()
            }
        } else if session().failed.load(Relaxed) {
            "Ошибка команды"
        } else {
            &s.label
        },
    );
}
unsafe fn draw_direct(dc: HDC) {
    let left = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let demo = config::get().demo();
    let orange = 0xff963e;
    rect(dc, 0, 33, WIDTH, 63, 0x38271e, 0);
    left(
        16,
        39,
        374,
        20,
        orange,
        true,
        if demo {
            "Демо · Напрямую без VPN"
        } else {
            "Напрямую без VPN"
        },
    );
    left(
        17,
        70,
        430,
        12,
        TEXT,
        false,
        if demo {
            "LAN и Wi-Fi   ·   Резервный DNS"
        } else {
            "Fail-Open   ·   OpenWrt"
        },
    );
    dashboard(dc);
    left(
        18,
        239,
        428,
        16,
        TEXT,
        true,
        if router::mode() == router::RECOVERING {
            "Mihomo снова отвечает"
        } else {
            "Mihomo недоступен"
        },
    );

    for (y, color, example, live) in [
        (
            274,
            SOFT,
            "Так выглядит переход на прямой маршрут.",
            "Аварийный режим включён на роутере.",
        ),
        (
            298,
            SOFT,
            "Настройки вашей сети не менялись.",
            "Сайты могут видеть ваш обычный IP.",
        ),
        (
            353,
            TEXT,
            "Нажмите F3 ещё раз, чтобы вернуться",
            "Режим определяет роутер. Pulse",
        ),
        (
            376,
            TEXT,
            "к обычному экрану демонстрации.",
            "продолжает наблюдать за подключением.",
        ),
    ] {
        left(
            18,
            y,
            375,
            14,
            color,
            false,
            if demo { example } else { live },
        );
    }
    rect(dc, 16, 461, 412, 1, 0x29303c, 0);
}
unsafe fn draw_connected(dc: HDC, s: &State, full: bool) {
    let left = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let name = clean(&s.now);
    let (country, extra) = name.split_once(" (").unwrap_or((&name, ""));
    let has_flag = !code(&s.now).is_empty();
    if has_flag {
        flag(dc, &s.now, 45);
    }
    left(
        if has_flag { 51 } else { 16 },
        38,
        if extra.is_empty() { 318 } else { 165 },
        20,
        TEXT,
        true,
        if country.is_empty() {
            "Mihomo"
        } else {
            country
        },
    );
    if !extra.is_empty() {
        left(168, 46, 324, 12, SOFT, false, extra.trim_end_matches(')'))
    }
    let map = tcp();
    if config::get().mihomo.routing.grouped {
        left(
            16,
            70,
            146,
            12,
            BLUE,
            true,
            config::get().mihomo.displayed(),
        );
        left(
            148,
            70,
            229,
            12,
            SOFT,
            false,
            &format!("TCP {}", i18n::tr(&tcp_value(map.get(&s.now), true))),
        );
        left(
            230,
            70,
            325,
            12,
            TEXT,
            true,
            &format!("HTTPS {}", i18n::tr(&delay(s.ping))),
        );
    } else if config::get().has_router() {
        left(16, 70, 78, 12, SOFT, false, "TCP · ПК");
        if router::tcp_allowed() {
            left(
                78,
                68,
                151,
                14,
                TEXT,
                true,
                &tcp_value(map.get(&s.now), true),
            );
        } else {
            left(
                78,
                70,
                151,
                12,
                SOFT,
                false,
                if config::get().tcp_enabled {
                    "Нет данных"
                } else {
                    "Выкл."
                },
            );
        }
        left(154, 70, 241, 12, SOFT, false, "HTTPS · VPN");
        left(245, 68, 323, 14, TEXT, true, &delay(s.ping));
    } else {
        let cfg = config::get();
        left(16, 70, 113, 12, SOFT, false, "Задержка");
        left(86, 68, 168, 14, TEXT, true, &delay(s.ping));
        left(
            166,
            70,
            316,
            12,
            SOFT,
            false,
            if cfg.control() {
                &cfg.mihomo.selector
            } else {
                "Данные Mihomo"
            },
        );
    }
    if config::get().has_router() {
        dashboard(dc);
    } else {
        live_dashboard(dc, s);
    }
    servers::draw(dc, s, &map, full);
}
fn distribution(s: &State) -> [usize; 3] {
    let bad = s.https_failed.len();
    [s.online, bad, s.total.saturating_sub(s.online + bad)]
}
#[test]
fn unknown_nodes_are_not_failures() {
    let s = State {
        online: 2,
        total: 5,
        https_failed: ["a".to_string()].into_iter().collect(),
        ..State::default()
    };
    assert_eq!(distribution(&s), [2, 1, 2]);
}
unsafe fn live_dashboard(dc: HDC, s: &State) {
    let counts = distribution(s);
    let colors = [MINT, 0xff9486, 0xa0adbf];
    rect(dc, 12, 102, 420, 115, 0x1b2431, 14);
    text(
        dc,
        24,
        111,
        316,
        14,
        TEXT,
        true,
        0,
        config::get().mihomo.displayed(),
    );
    text(
        dc,
        321,
        112,
        418,
        12,
        SOFT,
        false,
        DT_RIGHT,
        &format!("Узлов  {}", s.total),
    );
    let mut x = 24;
    let mut sum = 0;
    for (i, key) in ["Доступны", "Сбой", "Нет замера"].into_iter().enumerate()
    {
        let a = 24 + i as i32 * 137;
        text(
            dc,
            a,
            142,
            a + 125,
            20,
            colors[i],
            true,
            0,
            &counts[i].to_string(),
        );
        text(dc, a, 169, a + 125, 12, SOFT, false, 0, key);
        sum += counts[i];
        let right = 24 + (394 * sum / s.total.max(1)) as i32;
        if right > x {
            rect(dc, x, 197, right - x, 5, colors[i], 2);
        }
        x = right;
    }
    if s.total == 0 {
        rect(dc, 24, 197, 394, 5, 0x354153, 2);
    }
}
unsafe fn dashboard(dc: HDC) {
    let (prev, v) = router::samples();
    // Copy at most 64 points so GDI never blocks the sampler on its history lock.
    let history = router::HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();

    let end = history.back().map(|p| p.time).unwrap_or_default();
    let scale = chart_scale(
        history
            .iter()
            .flat_map(|p| p.speeds.into_iter().flatten().flatten()),
    );
    let top = if scale >= 1. {
        format!("{scale:.0}")
    } else {
        format!("{scale:.1}").replace('.', crate::i18n::decimal())
    };

    let left = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let right = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    for (i, key) in ["eth1", "lan1"].iter().enumerate() {
        let x = 13 + i as i32 * 212;
        let bg = 0x1a232f;
        rect(dc, x, 103, 206, 78, bg, 12);
        left(
            x + 9,
            107,
            x + 56,
            12,
            TEXT,
            true,
            if i == 0 {
                "WAN"
            } else if config::get().demo() {
                "LAN1"
            } else {
                "LAN"
            },
        );
        left(x + 54, 107, x + 103, 12, SOFT, false, "Мбит/с");
        let speed = v[*key][2].as_i64().unwrap_or(-1);
        let link = match speed {
            1000 => "Порт 1 Гбит/с".to_string(),
            s if s > 0 => format!("Порт {s} Мбит/с"),
            _ if v[*key][2].is_null() => "Скорость н/д".to_string(),
            _ => "Нет связи".to_string(),
        };
        right(x + 103, 107, x + 197, 12, SOFT, false, &link);
        left(x + 9, 164, x + 65, 12, SOFT, false, "−60 с");
        right(
            x + 68,
            164,
            x + 197,
            12,
            SOFT,
            false,
            &format!("до {top} Мбит/с"),
        );
        rect(dc, x + 9, 144, 188, 1, 0x2a3644, 0);
        rect(dc, x + 9, 162, 188, 1, 0x2a3644, 0);
        for j in 0..2 {
            let color = if j == 0 { MINT } else { BLUE };
            let start = x + 9 + if j == 0 { 0 } else { 96 };
            let val = router::rate(&prev, &v, key, j)
                .filter(|_| speed > 0 || v[*key][2].is_null())
                .map(|r| {
                    if r < 1. {
                        format!("{r:.2}")
                    } else {
                        format!("{r:.1}")
                    }
                })
                .unwrap_or("—".into())
                .replace('.', crate::i18n::decimal());
            let arrow = if j == 0 { "↓" } else { "↑" };
            left(
                start,
                124,
                start + 95,
                14,
                color,
                true,
                &format!("{arrow} {val}"),
            );

            let pts = line_points(
                x,
                end,
                scale,
                history.iter().map(|p| (p.time, p.speeds[i][j])),
            );
            draw_curve(dc, pts, color, j == 0);
        }
    }

    draw_resources(dc, &prev, &v);
}
fn chart_scale(rates: impl Iterator<Item = f64>) -> f64 {
    let scale = rates.fold(0.1_f64, f64::max);
    if scale >= 1. {
        scale.ceil()
    } else {
        (scale * 10.).ceil() / 10.
    }
}
// Both plots share the final timestamp. Never join points across a failed poll.
fn line_points(
    x: i32,
    end: f64,
    scale: f64,
    samples: impl Iterator<Item = (f64, Option<f64>)>,
) -> Vec<POINT> {
    let span = 60.;
    let mut pts = Vec::new();
    for (time, rate) in samples {
        if let Some(rate) = rate {
            pts.push(POINT {
                x: x + 9 + ((span + time - end) * 187. / span).round() as i32,
                y: 162 - (rate / scale * 18.).round() as i32,
            });
        } else {
            pts.clear()
        }
    }

    pts
}
unsafe fn draw_curve(dc: HDC, mut pts: Vec<POINT>, color: u32, filled: bool) {
    if let Some(&last) = pts.last() {
        let pen = CreatePen(PS_SOLID, 1, rgb(crate::theme::ink(color)));
        let old = SelectObject(dc, pen);
        if pts.len() > 1 {
            if filled {
                let count = pts.len();
                pts.push(POINT { x: last.x, y: 163 });
                pts.push(POINT {
                    x: pts[0].x,
                    y: 163,
                });
                let brush = CreateSolidBrush(rgb(crate::theme::fill(0x22403f)));
                let b = SelectObject(dc, brush);
                let line = SelectObject(dc, GetStockObject(NULL_PEN));
                Polygon(dc, pts.as_ptr(), pts.len() as i32);
                pts.truncate(count);
                SelectObject(dc, line);
                SelectObject(dc, b);
                DeleteObject(brush);
            }
            Polyline(dc, pts.as_ptr(), pts.len() as i32);
        }
        SelectObject(dc, old);
        DeleteObject(pen);
        rect(dc, last.x - 2, last.y - 2, 4, 4, color, 4);
    }
}
#[test]
fn chart_scale_and_gaps_are_consistent() {
    assert_eq!(chart_scale(std::iter::empty()), 0.1);
    assert_eq!(chart_scale([0.75, 0.2].into_iter()), 0.8);
    assert_eq!(chart_scale([1.5, 0.5].into_iter()), 2.);
    let pts = line_points(
        13,
        60.,
        2.,
        [(0., Some(1.)), (30., None), (60., Some(2.))].into_iter(),
    );
    assert_eq!(pts.len(), 1);
    assert_eq!((pts[0].x, pts[0].y), (209, 144));
}
unsafe fn draw_resources(dc: HDC, prev: &serde_json::Value, v: &serde_json::Value) {
    let left = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let right = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    for (i, (key, label, color)) in [
        ("cpu", "CPU", BLUE),
        ("ram", "RAM", MINT),
        ("disk", "Диск", 0xc2a8ff),
    ]
    .iter()
    .enumerate()
    {
        let x = 15 + i as i32 * 142;
        let pct = if i == 0 {
            router::cpu(prev, v)
        } else {
            router::counter_pair(&v[*key]).map(|(total, second)| {
                let used = if i == 1 { total - second } else { second };
                100.0 * used as f64 / total as f64
            })
        };
        let val = pct
            .map(|p| format!("{p:.0}%"))
            .unwrap_or_else(|| "—".into());
        let label_color = SOFT;
        left(x, 188, x + 37, 12, label_color, true, label);
        if i == 0 {
            right(x + 30, 188, x + 69, 12, TEXT, true, &val);
            right(
                x + 69,
                188,
                x + 129,
                12,
                temp_color(),
                false,
                &alerts::reading(),
            );
        } else {
            right(x + 38, 188, x + 129, 12, TEXT, true, &val);
        }
        rect(dc, x, 209, 129, 5, 0x2a3442, 5);
        if let Some(p) = pct.filter(|p| *p > 0.) {
            rect(
                dc,
                x,
                209,
                (1.29 * p).round().clamp(2., 129.) as i32,
                5,
                *color,
                5,
            );
        }
    }
}
#[test]
fn layout() {
    assert_eq!(ROWS_END, 461);
    assert_eq!(footer(false), LOWER_TOP);
    assert!(toggle_hit(112, 266) && !check_hit(112, 266));
    assert!(check_hit(211, 266) && !toggle_hit(211, 266));
    assert!(!check_hit(388, 266) && !toggle_hit(55, 480));
    assert_eq!(footer(true), 969);
    assert_eq!((footer(true) - 1 - ROWS) / FULL_H, 29);
    assert!(footer(true) < HEIGHT);
    assert!(mode_hit(55, 238) && mode_hit(120, 238));
    assert!(!mode_hit(256, 238));
    assert_eq!((460 - ROWS) / ROW_H, 6);
}
fn temp_color() -> u32 {
    let threshold = config::get().monitor.temp_c as usize * 1000;
    if alerts::hot() || alerts::temp() >= threshold + 10000 {
        0xff8274
    } else if alerts::temp() >= threshold {
        0xffbe5b
    } else {
        SOFT
    }
}
