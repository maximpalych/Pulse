use super::*;
use serde_json::Value;
const DONE: u32 = WM_APP + 66;
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
use crate::settings::WindowScale;
use windows_sys::Win32::UI::{
    Controls::{
        DRAWITEMSTRUCT, EM_SETCUEBANNER, EM_SETREADONLY, EM_SETSEL, ODS_FOCUS, ODS_SELECTED,
    },
    Input::KeyboardAndMouse::{GetFocus, GetKeyState, SetFocus, VK_CONTROL},
};
static SCALE: WindowScale = WindowScale::new();
fn px(n: i32) -> i32 {
    SCALE.px(n)
}
const W: i32 = 492;
const H: i32 = 330;
const BG: u32 = 0x111822;
const INPUT: u32 = 0x192331;
const TEXT: u32 = 0xdde4ee;
const SOFT: u32 = 0xa3b4ca;
const GREEN: u32 = 0x62e3be;
const RED: u32 = 0xff9486;
const AMBER: u32 = 0xffc270;
enum View {
    Idle,
    Pending,
    Failure(&'static str),
    Response(Value),
}
static RESULT: Mutex<View> = Mutex::new(View::Idle);

fn domain(input: &str) -> Option<String> {
    let text = input.trim().to_ascii_lowercase();
    let host = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .unwrap_or(&text)
        .split(['/', '?', '#'])
        .next()?;
    let h = host.strip_suffix(":443").unwrap_or(host);
    if h.len() > 253
        || !h.contains('.')
        || !h.split('.').all(|p| {
            !p.is_empty()
                && p.len() <= 63
                && !p.starts_with('-')
                && !p.ends_with('-')
                && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || !h
            .rsplit('.')
            .next()?
            .as_bytes()
            .first()?
            .is_ascii_alphabetic()
    {
        return None;
    }
    Some(h.into())
}
fn line(v: &Value) -> (u32, String, String) {
    let status = v["status"].as_u64().unwrap_or_default();
    let msg = match v["code"].as_u64() {
        Some(0) if status >= 100 => {
            let col = match status {
                200..=299 => GREEN,
                300..=499 => AMBER,
                _ => RED,
            };
            let ms = v["ms"]
                .as_u64()
                .map(|d| format!("{d} мс"))
                .unwrap_or_default();
            return (col, format!("HTTP {status}"), ms);
        }
        Some(28) => "Время истекло",
        Some(7) => "Нет соединения",
        Some(35) => "Сбой TLS",
        Some(60) => "Ошибка сертификата",
        Some(97) => "Сбой VPN",
        _ => "Нет ответа",
    };
    (RED, msg.into(), String::new())
}
fn check(host: &str) -> View {
    let route = crate::services::generation();
    let r = data::site(host);
    if route != crate::services::generation() {
        return View::Failure("Сервер изменился. Повторите проверку.");
    }
    if let Some(err) = r["error"].as_str() {
        return View::Failure(match err {
            "busy" => crate::openclash::BUSY,
            "coord" => "Не удалось согласовать проверку на роутере.",
            "denied" => "Домен не входит в список разрешённых на роутере.",
            "dns" => "DNS не вернул адрес. Проверьте написание домена.",
            "check" => "Сбой проверки на роутере. Попробуйте ещё раз.",
            _ => "Введите публичный домен, например example.com.",
        });
    }
    if !r["direct"].is_object() || !r["vpn"].is_object() {
        return View::Failure("Нет ответа от API роутера.");
    }
    View::Response(r)
}
unsafe fn paint(dc: HDC) {
    let view = RESULT.lock().unwrap();
    SetBkMode(dc, TRANSPARENT as _);
    SCALE.rect(dc, 0, 0, W, H, BG, 0);
    for i in 0..3 {
        SCALE.rect(dc, 20 + i * 5, 24 - i * 4, 3, 5 + i * 4, GREEN, 3)
    }
    SCALE.label(
        dc,
        42,
        12,
        390,
        14,
        TEXT,
        true,
        0,
        if config::get().demo() {
            "Pulse · ДЕМО"
        } else {
            "Pulse · OpenWrt"
        },
    );
    SCALE.rect(dc, 0, 43, W, 1, 0x293443, 0);
    SCALE.label(dc, 20, 55, 470, 20, TEXT, true, 0, "Проверка сайта");
    SCALE.label(
        dc,
        20,
        84,
        475,
        14,
        SOFT,
        false,
        0,
        if config::get().demo() {
            "Имитация без сети. Введите домен или вставьте ссылку."
        } else {
            "Введите домен или ссылку. Проверяется главная страница."
        },
    );
    SCALE.rect(
        dc,
        20,
        112,
        310,
        40,
        if matches!(*view, View::Failure(_)) {
            RED
        } else {
            0x477499
        },
        12,
    );
    SCALE.rect(dc, 21, 113, 308, 38, INPUT, 12);
    let (color, hint) = match *view {
        View::Failure(m) => (RED, m),
        View::Pending => (
            0x8bcbff,
            if config::get().demo() {
                "Готовим пример проверки…"
            } else {
                "Проверяем через роутер…"
            },
        ),
        View::Idle => (
            SOFT,
            if config::get().demo() {
                "Покажем пример сравнения двух маршрутов."
            } else {
                "Сравнение прямого соединения и VPN."
            },
        ),
        View::Response(ref reply) => (
            SOFT,
            if config::get().demo() {
                "Демонстрационные результаты. Сайт не запрашивался."
            } else if reply["age_sec"].is_u64() {
                "Недавний результат с роутера (до 10 с)."
            } else {
                "Результаты HTTPS-проверки с роутера."
            },
        ),
    };
    SCALE.label(dc, 20, 161, 475, 12, color, false, 0, hint);
    SCALE.rect(dc, 20, 193, 452, 115, 0x192331, 16);
    SCALE.rect(dc, 36, 250, 420, 1, 0x2d3b4d, 0);
    for (i, (key, label, sub)) in [
        ("direct", "Напрямую", "WAN"),
        ("vpn", "Через VPN", "Текущий сервер"),
    ]
    .iter()
    .enumerate()
    {
        let y = 204 + i as i32 * 57;
        let (col, state, ms) = match &*view {
            View::Response(v) => line(&v[*key]),
            View::Pending => (0x8bcbff, "Проверка…".into(), String::new()),
            _ => (SOFT, "—".into(), String::new()),
        };
        SCALE.rect(dc, 36, y + 6, 7, 7, col, 7);
        SCALE.label(dc, 52, y, 180, 14, TEXT, true, 0, label);
        SCALE.label(dc, 52, y + 19, 189, 12, SOFT, false, 0, sub);
        SCALE.label(
            dc,
            190,
            y + 8,
            if ms.is_empty() { 455 } else { 345 },
            14,
            col,
            true,
            DT_RIGHT,
            &state,
        );
        SCALE.label(dc, 348, y + 8, 455, 14, TEXT, true, DT_RIGHT, &ms);
    }
}
unsafe fn draw_button(d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    let focus = d.itemState & ODS_FOCUS != 0;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let w = SCALE.units(d.rcItem.right);
    let h = SCALE.units(d.rcItem.bottom);
    SetBkMode(dc, TRANSPARENT as _);
    SCALE.rect(dc, 0, 0, w, h, BG, 0);
    if d.CtlID == 2 {
        let busy = BUSY.load(Relaxed);
        let fill = if busy {
            0x28394a
        } else if pressed {
            0x49b9a2
        } else if focus {
            0x90f4d8
        } else {
            GREEN
        };
        SCALE.rect(dc, 0, 0, w, h, fill, 12);
        SCALE.label(
            dc,
            0,
            10,
            w,
            14,
            if busy { SOFT } else { 0x10232a },
            true,
            DT_CENTER,
            if busy {
                "Проверка…"
            } else {
                "Проверить"
            },
        );
    } else {
        if focus || pressed {
            SCALE.rect(dc, 0, 0, w, h, 0x263344, 9)
        }
        SCALE.label(dc, 0, 0, w, 20, SOFT, false, DT_CENTER, "×");
    }
}
pub unsafe fn key(msg: &MSG) -> bool {
    let h = WINDOW.load(Relaxed) as HWND;
    if h.is_null() || GetForegroundWindow() != h {
        return false;
    }
    if msg.message == WM_KEYDOWN {
        match msg.wParam {
            13 => {
                SendMessageW(
                    h,
                    WM_COMMAND,
                    if GetFocus() == GetDlgItem(h, 3) { 3 } else { 2 },
                    0,
                );
                return true;
            }
            27 => {
                ShowWindow(h, SW_HIDE);
                return true;
            }
            65 if GetFocus() == GetDlgItem(h, 1) && GetKeyState(VK_CONTROL as i32) < 0 => {
                SendMessageW(GetDlgItem(h, 1), EM_SETSEL, 0, -1);
                return true;
            }
            _ => (),
        }
    }
    IsDialogMessageW(h, msg) != 0
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(h, &mut pt);
            if pt.y < px(43) && pt.x < px(440) {
                return HTCAPTION as isize;
            }
            return HTCLIENT as isize;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            paint(dc);
            EndPaint(h, &ps);
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            SetTextColor(dc, crate::theme::ink(TEXT).swap_bytes() >> 8);
            SetBkColor(dc, crate::theme::fill(INPUT).swap_bytes() >> 8);
            SetDCBrushColor(dc, crate::theme::fill(INPUT).swap_bytes() >> 8);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_DRAWITEM if lp != 0 => {
            draw_button(&*(lp as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_CLOSE => {
            ShowWindow(h, SW_HIDE);
        }
        WM_COMMAND if wp & 65535 == 3 => {
            ShowWindow(h, SW_HIDE);
        }
        WM_COMMAND if wp & 65535 == 1 && wp >> 16 == EN_CHANGE as usize => {
            if !BUSY.load(Relaxed) {
                *RESULT.lock().unwrap() = View::Idle;
                InvalidateRect(h, null(), 0);
            }
        }
        WM_COMMAND if wp & 65535 == 2 => {
            if BUSY.load(Relaxed) {
                return 0;
            }
            let edit = GetDlgItem(h, 1);
            let mut b = [0u16; 2048];
            let n = GetWindowTextW(edit, b.as_mut_ptr(), 2048);
            let Some(host) = domain(&String::from_utf16_lossy(&b[..n as usize])) else {
                *RESULT.lock().unwrap() =
                    View::Failure("Введите публичный домен, например example.com.");
                InvalidateRect(h, null(), 0);
                SetFocus(edit);
                SendMessageW(edit, EM_SETSEL, 0, -1);
                return 0;
            };
            BUSY.store(true, Relaxed);
            *RESULT.lock().unwrap() = View::Pending;
            SetWindowTextW(edit, w(&host).as_ptr());
            SendMessageW(edit, EM_SETREADONLY, 1, 0);
            InvalidateRect(h, null(), 0);
            InvalidateRect(GetDlgItem(h, 2), null(), 0);
            let id = h as usize;
            if lifecycle::spawn("site", move || {
                let result = check(&host);
                if lifecycle::stopping() {
                    return;
                }
                *RESULT.lock().unwrap() = result;
                PostMessageW(id as HWND, DONE, 0, 0);
            })
            .is_err()
            {
                *RESULT.lock().unwrap() = View::Failure("Проверка прервана");
                PostMessageW(h, DONE, 0, 0);
            }
        }
        DONE => {
            BUSY.store(false, Relaxed);
            let edit = GetDlgItem(h, 1);
            SendMessageW(edit, EM_SETREADONLY, 0, 0);
            InvalidateRect(h, null(), 0);
            InvalidateRect(GetDlgItem(h, 2), null(), 0);
            if GetForegroundWindow() == h {
                SetFocus(edit);
                SendMessageW(edit, EM_SETSEL, 0, -1);
            }
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}
pub unsafe fn open() {
    let mut h = WINDOW.load(Relaxed) as HWND;
    if h.is_null() {
        let inst = GetModuleHandleW(null());
        let cls = w("PulsePreview03Site");
        let wc = WNDCLASSW {
            hIcon: LoadIconW(inst, std::ptr::without_provenance::<u16>(1)),
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: cls.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let mut pt = zeroed();
        GetCursorPos(&mut pt);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as _;
        if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return;
        }
        let r = mi.rcWork;
        SCALE.fit(&r, W, H);
        h = CreateWindowExW(
            WS_EX_TOPMOST,
            cls.as_ptr(),
            w(&format!("Pulse · {}", crate::i18n::tr("Проверить сайт"))).as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN | WS_SYSMENU,
            (r.left + r.right - px(W)) / 2,
            (r.top + r.bottom - px(H)) / 2,
            px(W),
            px(H),
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if h.is_null() {
            return;
        }
        crate::round_window(h, px(W), px(H), px(26));
        let font = crate::typeface::gdi_font(px(16), false, CLEARTYPE_QUALITY as _);
        for (n, class, title, x, y, sx, sy, flags) in [
            (1, "EDIT", "", 32, 122, 286, 22, ES_AUTOHSCROLL as u32),
            (
                2,
                "BUTTON",
                "Проверить",
                340,
                112,
                132,
                40,
                BS_OWNERDRAW as u32,
            ),
            (3, "BUTTON", "Закрыть", 440, 7, 34, 29, BS_OWNERDRAW as u32),
        ] {
            let child = CreateWindowExW(
                0,
                w(class).as_ptr(),
                w(title).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | flags,
                px(x),
                px(y),
                px(x + sx) - px(x),
                px(y + sy) - px(y),
                h,
                n as HMENU,
                inst,
                null(),
            );
            if child.is_null() {
                DestroyWindow(h);
                return;
            }
            SendMessageW(child, WM_SETFONT, font as usize, 1);
            if n == 1 {
                SendMessageW(
                    child,
                    EM_SETCUEBANNER,
                    1,
                    w("example.com").as_ptr() as isize,
                );
            }
        }
        WINDOW.store(h as usize, Relaxed);
    }
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    let edit = GetDlgItem(h, 1);
    SetFocus(edit);
    SendMessageW(edit, EM_SETSEL, 0, -1);
}
#[test]
fn response_status() {
    use serde_json::json;
    let x = line(&json!({"code":0,"status":200,"ms":275}));
    assert_eq!(x, (GREEN, "HTTP 200".into(), "275 мс".into()));
    assert_eq!(line(&json!({"code":0,"status":403,"ms":111})).0, AMBER);
    assert_eq!(line(&json!({"code":28})).0, RED);
}
#[test]
fn public_input() {
    assert_eq!(
        domain(" https://EXAMPLE.com:443/a?secret=1 ").as_deref(),
        Some("example.com")
    );
    for n in [
        "127.0.0.1",
        "a@b.ru",
        "file:///tmp",
        "a.b:8080",
        "host&x=0.net",
    ] {
        assert!(domain(n).is_none())
    }
}
