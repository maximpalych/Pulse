use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
const HINT: usize = 794;
const PAINT: usize = 795;
thread_local! {
    static POS:Cell<(i32,i32)>=const{Cell::new((-1,-1))};
    static READY:Cell<bool>=const{Cell::new(false)};
    static QUEUED:Cell<bool>=const{Cell::new(false)};
}
pub fn hover(left: i32, top: i32, right: i32, bottom: i32) -> bool {
    let (x, y) = POS.get();
    (left..right).contains(&x) && (top..bottom).contains(&y)
}
pub unsafe fn reset(h: HWND) {
    KillTimer(h, HINT);
    KillTimer(h, PAINT);
    QUEUED.set(false);
    READY.set(false);
    POS.set((-1, -1));
    servers::hover(h, -1, -1);
    InvalidateRect(h, null(), 0);
}
pub unsafe fn moved(h: HWND, lp: isize) {
    let (x, y) = panel_point(lp);
    let old = POS.replace((x, y));
    if old == (x, y) {
        return;
    }
    if old.0 < 0 {
        let mut tr = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: h,
            dwHoverTime: 0,
        };
        TrackMouseEvent(&mut tr);
    }
    if summary::open()
        && (158..806).contains(&y)
        && (y - 158) / 27 == (old.1 - 158) / 27
        && old.1 >= 158
    {
        return;
    }
    if !summary::open() && !router::direct() {
        servers::hover(h, x, y);
    }
    READY.set(false);
    SetTimer(h, HINT, 450, None);
    if !QUEUED.replace(true) {
        SetTimer(h, PAINT, 24, None);
    }
}
pub unsafe fn timer(h: HWND, id: usize) {
    KillTimer(h, id);
    match id {
        HINT => READY.set(true),
        PAINT => QUEUED.set(false),
        _ => return,
    }
    InvalidateRect(h, null(), 0);
}
fn hint(x: i32, y: i32) -> Option<String> {
    if summary::open() || x < 0 {
        return None;
    }
    if config::get().mihomo.routing.traffic && !router::direct() && drawing::globe_hit(x, y) {
        let flows = session().flows.lock().unwrap();
        return Some(match flows.as_ref() {
            Some(f) => i18n::connections_caption(f.len(), f.values().map(|l| l.count).sum()),
            None => "Нет данных /connections".into(),
        });
    }
    if config::get().mihomo.routing.grouped
        && !router::direct()
        && (33..96).contains(&y)
        && x < drawing::GLOBE_LEFT
    {
        let s = state();
        return Some(if s.route.is_empty() {
            s.label.clone()
        } else {
            s.route.clone()
        });
    }
    if config::get().mihomo.routing.grouped && (225..255).contains(&y) && x < 185 {
        return servers::hint(x, y);
    }
    if !config::get().has_router() {
        return match y {
            68..=94 if x < 310 => Some("Последняя задержка от контроллера Mihomo".into()),
            103..=135 => Some(config::get().mihomo.displayed().chars().take(48).collect()),
            136..=219 => Some("Нет замера · данные ещё не получены или устарели".into()),
            _ => servers::hint(x, y),
        };
    }
    if !expanded() && y >= LOWER_TOP {
        return match y {
            495..=640 => {
                let ms = config::get().monitor.latency_ms;
                Some(if config::get().appearance.english {
                    format!("Dot shows status. Amber from {ms} ms.")
                } else {
                    format!("Точка — доступность. Янтарный — от {ms} мс.")
                })
            }
            641..=674 => Some("Проверка интернета напрямую с роутера".into()),
            807..=858 if x >= 290 => {
                let v = router::samples().1;
                let date = summary::stamp(&v["subscription"]["expire"]);
                (date != "—").then(|| {
                    format!(
                        "Срок действия до {date} {}",
                        if config::get().demo() {
                            "UTC"
                        } else {
                            "по местному времени"
                        }
                    )
                })
            }
            768..=800 => Some("Сумма принятого и отправленного трафика".into()),
            _ => None,
        };
    }
    if router::direct() {
        return None;
    }
    match y {
        68..=94 if x < 150 => Some("TCP с ПК до порта VPN-сервера".into()),
        68..=94 if x < 310 => Some("HTTPS с роутера через VPN до контрольного сайта".into()),
        103..=181 => Some("↓ Приём и ↑ передача со стороны роутера · до 60 с".into()),
        184..=219 if x >= 151 => {
            let key = if x < 293 { "ram" } else { "disk" };
            let v = &router::samples().1[key];
            let total = v[0].as_u64()?;
            let n = v[1].as_u64()?;
            let used = if key == "ram" {
                total.saturating_sub(n)
            } else {
                n
            };
            Some(format!("Занято {} из {} МиБ", used / 1024, total / 1024))
        }
        184..=219 => Some("Загрузка и температура процессора".into()),
        _ => servers::hint(x, y),
    }
}
pub unsafe fn draw(dc: HDC) {
    if !READY.get() || servers::animating() {
        return;
    }
    let (x, y) = POS.get();
    if servers::draw_stability_tip(dc, x, y) {
        return;
    }
    let Some(t) = hint(x, y) else { return };
    let top = SCROLL.load(Relaxed) as i32;
    let h = if t.contains('\n') { 50 } else { 32 };
    let at = if y - top > h + 10 { y - h - 8 } else { y + 22 };
    let width = (t
        .lines()
        .map(|s| crate::i18n::tr(s).chars().count())
        .max()
        .unwrap_or(0) as i32
        * 8
        + 32)
        .clamp(170, WIDTH - 24);
    let left = (x - width / 2).clamp(12, WIDTH - width - 12);
    rect(dc, left, at, width, h, 0x51657c, 10);
    rect(dc, left + 1, at + 1, width - 2, h - 2, 0x202c3b, 9);
    for (i, line) in t.lines().take(2).enumerate() {
        text(
            dc,
            left + 7,
            at + 7 + 18 * i as i32,
            left + width - 7,
            12,
            0xf3f6fb,
            false,
            DT_CENTER,
            line,
        )
    }
}
#[test]
fn hit_rectangles_do_not_overlap() {
    POS.set((175, 267));
    assert!(hover(175, 255, 305, 279));
    assert!(!hover(76, 255, 175, 279));
    POS.set((-1, -1));
    assert!(!hover(0, 0, WIDTH, HEIGHT));
}
