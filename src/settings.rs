//! Modeless connection wizard. Discovery results belong to a single input revision.
use super::*;
#[path = "ip_fields.rs"]
mod ip;
#[path = "monitor_settings.rs"]
mod monitor;
#[path = "tls_settings.rs"]
mod tls;
const PICK_IDENTITY: i32 = 110;
use std::cell::RefCell;
use windows_sys::Win32::UI::{
    Controls::{DRAWITEMSTRUCT, EM_LIMITTEXT, EM_SETSEL, ODS_FOCUS, ODS_SELECTED},
    Input::KeyboardAndMouse::{
        EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus, VK_CONTROL,
    },
};
static SCALE: WindowScale = WindowScale::new();
fn px(n: i32) -> i32 {
    SCALE.px(n)
}
const W: i32 = 510;
const H: i32 = 544;
const BG: u32 = 0x11151b;
const CARD: u32 = 0x1b2028;
const TEXT: u32 = 0xdde4ee;
const SOFT: u32 = 0xa8b1bd;
const GREEN: u32 = 0x6ce1c4;
const RED: u32 = 0xff9486;
const URL: i32 = 10;
const KEY: i32 = 11;
const PROBE: i32 = 12;
const GROUP: i32 = 13;
const SELECTOR: i32 = 14;
const PERMIT: i32 = 15;
const INTERVAL: i32 = 16;
const AUTO: i32 = 17;
const ALERT: i32 = 18;
const DEMO: i32 = 19;
const SAVE: i32 = 20;
const CLOSE: i32 = 21;
const ROUTER: i32 = 23;
const ROUTER_URL: i32 = 24;
const ROUTER_KEY: i32 = 25;
const WAN: i32 = 26;
const LAN: i32 = 27;
const TCP: i32 = 28;
const DETACH: i32 = 29;
const BACKUPS: i32 = 30;
const SOURCE: i32 = 31;
const SSH_USER: i32 = 32;
const IDENTITY: i32 = 33;
const PICK_WAN: i32 = 34;
const PICK_LAN: i32 = 35;
const VERIFY: i32 = 36;

#[derive(Default, Clone)]
struct RouterFields {
    routeros: Option<config::SshKeyLogin>,
    url: String,
    key: String,
    wan: String,
    lan: String,
    tcp: bool,
    backups: bool,
}
struct Verification {
    fields: RouterFields,
    response: mpsc::Receiver<Result<Probe, String>>,
}
enum Probe {
    Ready(usize),
    Interfaces(Vec<String>),
}
type Groups = Vec<mihomo::Group>;
type Discovery = (Groups, Option<RouterFields>);
fn recommended(groups: &[mihomo::Group]) -> Option<usize> {
    groups
        .iter()
        .enumerate()
        .filter(|(_, g)| {
            g.name != "GLOBAL" && !groups.iter().any(|other| g.members.contains(&other.name))
        })
        .max_by_key(|(_, g)| {
            (
                groups
                    .iter()
                    .any(|s| s.name != "GLOBAL" && s.name != g.name && s.controls(g)),
                g.members.len(),
            )
        })
        .map(|(i, _)| i)
}
// Prefer the actual WAN device. Never silently assign the same port twice.
fn interface_pair(
    snapshot: &serde_json::Value,
    cfg: &config::Config,
    same: bool,
) -> (String, String) {
    let available = |name: &str| {
        !name.is_empty()
            && snapshot.get("interfaces").unwrap_or(snapshot)[name]
                .as_array()
                .is_some_and(|v| v.len() >= 2 && v[0].is_u64() && v[1].is_u64())
    };
    if same && cfg.wan != cfg.lan && available(&cfg.wan) && available(&cfg.lan) {
        return (cfg.wan.clone(), cfg.lan.clone());
    }
    let select = |prefs: &[&str], other: &str| {
        prefs
            .iter()
            .find(|n| **n != other && available(n))
            .map(|n| n.to_string())
    };
    let hint = |field: &str| {
        snapshot[field].as_str().filter(|n| {
            !n.is_empty()
                && n.len() <= 15
                && *n != "lo"
                && n.as_bytes()[0].is_ascii_alphanumeric()
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
    };
    let lan_hint = hint("lan_device");
    let wan = hint("wan_device")
        .filter(|n| Some(*n) != lan_hint && available(n))
        .map(str::to_owned)
        .or_else(|| {
            select(
                &["pppoe-wan", "wan", "eth1", "eth0"],
                lan_hint.unwrap_or_default(),
            )
        })
        .unwrap_or_default();
    let lan = select(
        &["lan1", lan_hint.unwrap_or_default(), "br-lan", "eth0"],
        &wan,
    )
    .unwrap_or_default();
    (wan, lan)
}

fn discover_connection(
    url: &str,
    key: &str,
    ca: Option<&config::LocalCa>,
) -> Result<Discovery, &'static str> {
    if !crate::endpoint::is_ssh(url) {
        return Ok((mihomo::groups(url, key, ca)?, None));
    }
    if key.is_empty() {
        return Err("Введите пароль SSH");
    }
    crate::ssh::trust(url)?;
    let groups = mihomo::groups(url, key, None)?;
    let v = mihomo::report(url, key, mihomo::Report::Snapshot)?;
    let cfg = config::get();
    let keep = cfg.url == url && cfg.router_url == url && config::secret().as_deref() == Ok(key);
    let (wan, lan) = interface_pair(&v, cfg, keep);
    Ok((
        groups,
        Some(RouterFields {
            routeros: None,
            url: url.into(),
            key: String::new(),
            wan,
            lan,
            tcp: keep && cfg.tcp_enabled,
            backups: keep && cfg.ssh_backups,
        }),
    ))
}

fn compatible_selectors(groups: &[mihomo::Group], index: usize) -> Vec<String> {
    let mut options = vec![String::new()];
    if let Some(group) = groups.get(index) {
        options.extend(
            groups
                .iter()
                .filter(|g| g.controls(group))
                .map(|g| g.name.clone()),
        );
    }
    if let Some(g) = groups.get(index) {
        options[1..].sort_by_key(|name| (name == "GLOBAL", name == &g.name));
    }
    options
}
#[derive(Default)]
struct Form {
    tls: tls::State,
    preferences: monitor::Preferences,
    second: bool,
    editing_router: bool,
    editing_ros: bool,
    interfaces: Vec<String>,
    router: RouterFields,
    verification: Option<Verification>,
    tcp: bool,
    backups: bool,
    group: usize,
    selector: usize,
    request: Option<mpsc::Receiver<Result<Discovery, &'static str>>>,
    groups: Groups,
    selectors: Vec<String>,
    flags: [bool; 3],
    status: String,
    color: u32,
}
thread_local! {static FORM:RefCell<Form>=RefCell::new(Form::default());}
static WINDOW: AtomicUsize = AtomicUsize::new(0);
fn checked(id: i32) -> bool {
    if matches!(id, tls::SYSTEM | tls::KEEP) {
        return tls::checked(id);
    }
    if id == BACKUPS {
        return FORM.with_borrow(|f| f.backups);
    }
    if id == TCP {
        return FORM.with_borrow(|f| f.tcp);
    }
    FORM.with_borrow(|f| {
        f.flags[match id {
            PERMIT => 0,
            AUTO => 1,
            _ => 2,
        }]
    })
}
unsafe fn status(h: HWND, msg: &str, color: u32) {
    FORM.with_borrow_mut(|f| {
        f.status = msg.into();
        f.color = color;
    });
    InvalidateRect(h, null(), 0);
}
unsafe fn read_field(h: HWND, id: i32) -> String {
    let child = GetDlgItem(h, id);
    let len = GetWindowTextLengthW(child) + 1;
    let mut s = vec![0; len as usize];
    let n = GetWindowTextW(child, s.as_mut_ptr(), len);
    let value = String::from_utf16_lossy(&s[..n as usize]);
    if matches!(id, KEY | ROUTER_KEY | tls::API) {
        value
    } else {
        value.trim().to_owned()
    }
}
// Keep each dialog on its own scale, even when the other is on a different display.
pub(super) struct WindowScale(AtomicUsize);
impl WindowScale {
    pub(super) const fn new() -> Self {
        Self(AtomicUsize::new(100))
    }
    pub(super) fn fit(&self, r: &RECT, w: i32, h: i32) {
        let fit = zoom()
            .min((r.right - r.left - 8) * 100 / w)
            .min((r.bottom - r.top - 8) * 100 / h)
            .max(1);
        self.0.store(fit as usize, Relaxed);
    }
    pub(super) fn px(&self, n: i32) -> i32 {
        scaled(n, self.0.load(Relaxed) as i32)
    }
    pub(super) fn units(&self, pixels: i32) -> i32 {
        let scale = self.0.load(Relaxed) as i32;
        (pixels * 100 + scale / 2) / scale
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "GDI drawing primitives take explicit bounds and style"
    )]
    pub(super) unsafe fn rect(
        &self,
        dc: HDC,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        color: u32,
        round: i32,
    ) {
        crate::drawing::rect(
            dc,
            self.px(x),
            self.px(y),
            self.px(width),
            self.px(height),
            color,
            self.px(round),
        );
    }
    // The setup window uses its own type scale; the tray uses smaller fonts.
    #[expect(
        clippy::too_many_arguments,
        reason = "GDI drawing primitives take explicit bounds and style"
    )]
    pub(super) unsafe fn label(
        &self,
        dc: HDC,
        x: i32,
        y: i32,
        right: i32,
        size: i32,
        color: u32,
        bold: bool,
        align: u32,
        value: &str,
    ) {
        let translated = crate::i18n::tr(value);
        let value = translated.as_ref();
        let color = crate::theme::ink(color);
        let (x, y, right, size) = (self.px(x), self.px(y), self.px(right), self.px(size));
        if crate::typeface::draw(dc, x, y, right, size, color, bold, align, value) {
            return;
        }
        let font = crate::typeface::gdi_font(size, bold, ANTIALIASED_QUALITY as _);
        let old = SelectObject(dc, font);
        SetTextColor(dc, color.swap_bytes() >> 8);
        let mut r = RECT {
            left: x,
            top: y,
            right,
            bottom: y + size + 11,
        };
        DrawTextW(
            dc,
            w(value).as_mut_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align,
        );
        SelectObject(dc, old);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "GDI drawing primitives take explicit bounds and style"
)]
unsafe fn label(
    dc: HDC,
    x: i32,
    y: i32,
    right: i32,
    size: i32,
    color: u32,
    bold: bool,
    align: u32,
    value: &str,
) {
    SCALE.label(dc, x, y, right, size, color, bold, align, value)
}

unsafe fn world(dc: HDC) {
    // Orthographic dot map in the header, shared Natural Earth mask.
    let map = include_bytes!("earth.bin");
    for iy in -16..=16 {
        for ix in -16..=16 {
            let (x, y) = (ix as f32 / 16.0, iy as f32 / 16.0);
            let d = 1. - x * x - y * y;
            if d < 0. {
                continue;
            }
            let z = d.sqrt();
            let lat = (z * 0.515 - y * 0.857).clamp(-1., 1.).asin();
            let lon = x.atan2(z * 0.857 + y * 0.515) + 0.4;
            let col = (((lon.to_degrees() + 180.) * 8.) as usize) % 2880;
            let row = (((90. - lat.to_degrees()) * 8.) as usize).min(1439);
            let i = row * 2880 + col;
            let land = map[i / 8] & (128 >> (i % 8)) != 0;
            let px = 408 + 4 * ix;
            let py = 107 + 4 * iy;
            let c = if !land {
                0x213337
            } else if z > 0.72 {
                0x49b6a3
            } else if z > 0.4 {
                0x357d75
            } else {
                0x255154
            };
            SCALE.rect(dc, px, py, 2, 2, c, 0);
        }
    }
}
const BACK: i32 = 22;
const LINE: u32 = 0x30363f;
fn second() -> bool {
    FORM.with_borrow(|f| f.second)
}
unsafe fn paint(dc: HDC) {
    SetBkMode(dc, TRANSPARENT as _);
    SCALE.rect(dc, 0, 0, W, H, BG, 0);
    for (i, n) in [7, 15, 11, 19].into_iter().enumerate() {
        SCALE.rect(dc, 34 + i as i32 * 5, 42 - n, 3, n, GREEN, 3)
    }
    label(dc, 60, 19, 165, 18, TEXT, true, 0, "Pulse");
    if monitor::active() {
        monitor::paint(dc);
        return;
    }
    if tls::active() {
        tls::paint(dc);
        return;
    }
    if FORM.with_borrow(|f| f.editing_router) {
        let ssh = crate::endpoint::is_ssh(&read_field(WINDOW.load(Relaxed) as HWND, URL));
        let ros = FORM.with_borrow(|f| f.editing_ros);
        label(
            dc,
            33,
            61,
            475,
            26,
            TEXT,
            true,
            0,
            if ros {
                "RouterOS 7"
            } else {
                "Метрики OpenWrt"
            },
        );
        label(
            dc,
            34,
            101,
            476,
            14,
            SOFT,
            false,
            0,
            if ros {
                "SSH · только чтение. Выберите закрытый ключ."
            } else if ssh {
                "Используется основное подключение по SSH."
            } else {
                "Нужен совместимый адаптер. Укажите адрес без пути."
            },
        );
        for (id, x, y, width, title) in [
            (
                ROUTER_URL,
                34,
                136,
                442,
                if ros {
                    "IP роутера · порт SSH (по умолчанию 22)"
                } else if ssh {
                    "IP роутера"
                } else {
                    "Адрес адаптера"
                },
            ),
            (
                ROUTER_KEY,
                34,
                214,
                442,
                if ssh {
                    "Пароль SSH · root"
                } else {
                    "Ключ API адаптера"
                },
            ),
            (SSH_USER, 34, 214, 211, "Пользователь SSH"),
            (IDENTITY, 265, 214, 211, "Закрытый ключ SSH"),
            (WAN, 34, 292, 211, "Интерфейс WAN"),
            (LAN, 265, 292, 211, "Интерфейс LAN"),
        ] {
            if (ros && id == ROUTER_KEY) || (!ros && matches!(id, SSH_USER | IDENTITY)) {
                continue;
            }
            if ssh && id == ROUTER_KEY {
                label(
                    dc,
                    34,
                    251,
                    475,
                    14,
                    SOFT,
                    false,
                    0,
                    "Только готовые зашифрованные архивы с роутера.",
                );
                continue;
            }
            label(dc, x, y, x + width, 15, TEXT, true, 0, title);
            let active = GetDlgCtrlID(GetFocus()) == id;
            SCALE.rect(
                dc,
                x,
                y + 25,
                width,
                41,
                if active { GREEN } else { LINE },
                14,
            );
            SCALE.rect(dc, x + 1, y + 26, width - 2, 39, CARD, 13);
        }
        ip::paint(dc, ROUTER_URL);
        label(
            dc,
            34,
            405,
            476,
            14,
            SOFT,
            false,
            0,
            if ros {
                if FORM.with_borrow(|f| f.interfaces.is_empty()) {
                    "Нажмите «Проверить», чтобы получить список портов."
                } else {
                    ""
                }
            } else if ssh {
                "Для замера Pulse открывает доступ на 25 секунд."
            } else {
                "При включении ПК проверяет адреса VPN из адаптера."
            },
        );
        FORM.with_borrow(|f| label(dc, 34, 437, 476, 14, f.color, false, 0, &f.status));
        return;
    }
    let step = second();
    if !step {
        world(dc);
        let address = read_field(WINDOW.load(Relaxed) as HWND, URL);
        let ssh = crate::endpoint::is_ssh(&address);
        label(dc, 32, 83, 338, 29, TEXT, true, 0, "Подключение");
        label(
            dc,
            34,
            130,
            332,
            16,
            SOFT,
            false,
            0,
            "OpenWrt по SSH или API Mihomo",
        );
        for (id, y, title) in [
            (URL, 185, "IP роутера или URL контроллера"),
            (
                KEY,
                305,
                if ssh {
                    "Пароль SSH · root"
                } else {
                    "Ключ API"
                },
            ),
        ] {
            label(dc, 34, y, 300, 15, TEXT, true, 0, title);
            let active = GetDlgCtrlID(GetFocus()) == id;
            SCALE.rect(
                dc,
                34,
                y + 29,
                W - 68,
                46,
                if active { GREEN } else { LINE },
                15,
            );
            SCALE.rect(dc, 35, y + 30, W - 70, 44, CARD, 14);
        }
        ip::paint(dc, URL);
        label(
            dc,
            34,
            268,
            W - 34,
            14,
            SOFT,
            false,
            0,
            if ssh {
                "Pulse подключит Mihomo и метрики OpenWrt."
            } else if address.starts_with("https://") {
                if FORM.with_borrow(|f| f.tls.local) {
                    "HTTPS · CA Pulse"
                } else {
                    "HTTPS · Windows"
                }
            } else {
                "Выберите протокол или URL для ввода домена."
            },
        );
        if !ssh {
            label(dc, 112, 306, W - 34, 14, SOFT, false, 0, "если требуется");
        }
    } else {
        label(dc, 33, 64, 465, 26, TEXT, true, 0, "Мониторинг");
        label(
            dc,
            34,
            106,
            W - 34,
            15,
            GREEN,
            false,
            0,
            &read_field(WINDOW.load(Relaxed) as HWND, URL),
        );
        label(dc, 34, 150, W - 34, 15, TEXT, true, 0, "Группа серверов");
        label(dc, 34, 234, W - 34, 15, TEXT, true, 0, "Управление");
        if FORM.with_borrow(|f| f.selector == 0) {
            label(
                dc,
                34,
                313,
                W - 34,
                14,
                SOFT,
                false,
                0,
                if FORM.with_borrow(|f| f.selectors.len() == 1) {
                    "Нет совместимого селектора. Доступен только просмотр."
                } else {
                    "Pulse не будет менять выбранный сервер."
                },
            );
        }
        SCALE.rect(dc, 34, 348, W - 68, 1, LINE, 0);
        label(dc, 34, 365, 293, 15, TEXT, false, 0, "Обновлять каждые");
        SCALE.rect(dc, 180, 359, 65, 33, LINE, 10);
        SCALE.rect(dc, 181, 360, 63, 31, CARD, 10);
        label(dc, 255, 365, W - 34, 15, SOFT, false, 0, "сек.");
    }
    FORM.with_borrow(|f| {
        let msg = if f.status.is_empty() && !step {
            "Данные подключения защищены Windows."
        } else {
            &f.status
        };
        label(
            dc,
            34,
            if step { 439 } else { 400 },
            W - 30,
            14,
            if f.status.is_empty() { SOFT } else { f.color },
            false,
            0,
            msg,
        );
    });
    if !step {
        SCALE.rect(dc, 34, 440, W - 68, 1, LINE, 0);
    }
}
fn item(id: i32, n: usize) -> String {
    FORM.with_borrow(|f| {
        if id == GROUP {
            f.groups
                .get(n)
                .map(|g| format!("{}    ·    {}", g.name, g.members.len()))
                .unwrap_or_default()
        } else {
            f.selectors
                .get(n)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| "Только просмотр".into())
        }
    })
}
// A small filled caret with half-covered edge pixels. Independent of font metrics.
unsafe fn dropdown_mark(dc: HDC, x: i32, y: i32, bg: u32, focus: bool) {
    let bg = crate::theme::fill(bg);
    let ink = crate::theme::ink(if focus { GREEN } else { SOFT });
    let edge = ((ink & 0xfefefe) + (bg & 0xfefefe)) >> 1;
    let color = |rgb: u32| rgb.swap_bytes() >> 8;
    for row in 0..=px(4) {
        let half = px(4) - row;
        for dx in -half..=half {
            SetPixelV(
                dc,
                px(x) + dx,
                px(y - 2) + row,
                color(if dx.abs() == half { edge } else { ink }),
            );
        }
    }
}

unsafe fn draw(d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    SetBkMode(dc, TRANSPARENT as _);
    let id = d.CtlID as i32;
    let r = RECT {
        left: SCALE.units(d.rcItem.left),
        top: SCALE.units(d.rcItem.top),
        right: SCALE.units(d.rcItem.right),
        bottom: SCALE.units(d.rcItem.bottom),
    };
    let focus = d.itemState & (ODS_FOCUS | ODS_SELECTED) != 0;
    if d.CtlType == 1 {
        SCALE.rect(
            dc,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            if focus { 0x2b4947 } else { CARD },
            0,
        );
        label(
            dc,
            r.left + 13,
            r.top + 7,
            r.right - 8,
            15,
            TEXT,
            false,
            0,
            &if monitor::active() {
                monitor::menu_title((d.itemID - 100) as usize)
            } else {
                item(d.itemData as i32, (d.itemID - 100) as usize)
            },
        );
        return;
    }
    let width = r.right;
    let height = r.bottom;
    SCALE.rect(dc, 0, 0, width, height, BG, 0);
    let title = read_field(GetParent(d.hwndItem), id);
    if monitor::button(id) {
        monitor::draw(dc, id, width, height, focus, &title);
    } else if matches!(id, GROUP | SELECTOR) {
        SCALE.rect(
            dc,
            0,
            0,
            width - 1,
            height - 1,
            if focus { GREEN } else { LINE },
            13,
        );
        SCALE.rect(dc, 1, 1, width - 3, height - 3, CARD, 12);
        let index = FORM.with_borrow(|f| if id == GROUP { f.group } else { f.selector });
        label(dc, 13, 9, width - 35, 16, TEXT, false, 0, &item(id, index));
        dropdown_mark(dc, width - 20, height / 2, CARD, focus);
    } else if matches!(id, ROUTER | SOURCE | PICK_WAN | PICK_LAN) {
        let linked = FORM.with_borrow(|f| !f.router.url.is_empty());
        SCALE.rect(
            dc,
            0,
            0,
            width - 1,
            height - 1,
            if focus { 0x2b4947 } else { CARD },
            14,
        );
        label(
            dc,
            0,
            6,
            width,
            15,
            GREEN,
            true,
            DT_CENTER,
            if id == SOURCE {
                if FORM.with_borrow(|f| f.editing_ros) {
                    "→ OpenWrt"
                } else {
                    "→ RouterOS 7"
                }
            } else if matches!(id, PICK_WAN | PICK_LAN) {
                &title
            } else if FORM.with_borrow(|f| f.router.routeros.is_some()) {
                "RouterOS   ✓"
            } else if linked {
                "OpenWrt   ✓"
            } else if !crate::endpoint::is_ssh(&read_field(GetParent(d.hwndItem), URL)) {
                "+   Роутер"
            } else {
                "+   OpenWrt"
            },
        );
    } else if matches!(
        id,
        PERMIT | AUTO | ALERT | TCP | BACKUPS | tls::SYSTEM | tls::KEEP
    ) {
        let on = checked(id);
        SCALE.rect(dc, 0, 7, 32, 18, if on { GREEN } else { 0x39404a }, 18);
        SCALE.rect(
            dc,
            if on { 16 } else { 3 },
            10,
            12,
            12,
            if on { BG } else { TEXT },
            12,
        );
        label(
            dc,
            43,
            5,
            width,
            15,
            if focus { GREEN } else { TEXT },
            false,
            0,
            &title,
        );
    } else if matches!(id, DEMO | BACK | CLOSE | DETACH) {
        label(
            dc,
            0,
            if id == CLOSE { 1 } else { 11 },
            width,
            if id == CLOSE { 21 } else { 16 },
            if focus {
                GREEN
            } else if id == DETACH {
                RED
            } else {
                SOFT
            },
            false,
            if id == CLOSE { DT_CENTER } else { 0 },
            &title,
        );
    } else {
        let busy = FORM.with_borrow(|f| {
            (id == PROBE && f.request.is_some()) || (id == VERIFY && f.verification.is_some())
        });
        SCALE.rect(
            dc,
            0,
            0,
            width - 1,
            height - 1,
            if busy {
                0x589289
            } else if focus {
                0x94ecda
            } else {
                GREEN
            },
            17,
        );
        label(
            dc,
            0,
            11,
            width,
            16,
            BG,
            true,
            DT_CENTER,
            if busy {
                "Проверяем…"
            } else {
                &title
            },
        );
    }
}
unsafe fn choose_item(h: HWND, id: i32) {
    let len = FORM.with_borrow(|f| {
        if id == GROUP {
            f.groups.len()
        } else {
            f.selectors.len()
        }
    });
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for i in 0..len {
        AppendMenuW(menu, MF_OWNERDRAW, 100 + i, id as usize as _);
    }
    let mut r = zeroed();
    GetWindowRect(GetDlgItem(h, id), &mut r);
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_LEFTALIGN,
        r.left,
        r.bottom + 2,
        0,
        h,
        null(),
    );
    DestroyMenu(menu);
    if choice >= 100 {
        FORM.with_borrow_mut(|f| {
            if id == GROUP {
                if f.group != choice as usize - 100 {
                    f.router.tcp = false;
                }
                f.group = choice as usize - 100;
                f.selectors = compatible_selectors(&f.groups, f.group);
                f.flags[0] = false;
                f.selector = 0;
            } else {
                f.selector = choice as usize - 100;
                f.flags[0] = false;
            }
            f.status.clear()
        });
        ShowWindow(
            GetDlgItem(h, PERMIT),
            if FORM.with_borrow(|f| f.selector > 0) {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        InvalidateRect(GetDlgItem(h, id), null(), 0);
        InvalidateRect(GetDlgItem(h, PERMIT), null(), 0);
        InvalidateRect(GetDlgItem(h, SELECTOR), null(), 0);
        InvalidateRect(h, null(), 0);
    }
}
unsafe fn page(h: HWND, next: bool) {
    tls::hide(h);
    ip::hide(h, ROUTER_URL);
    ShowWindow(GetDlgItem(h, PICK_IDENTITY), SW_HIDE);
    FORM.with_borrow_mut(|f| {
        f.editing_router = false;
        f.verification = None;
        f.second = next;
        f.status.clear()
    });
    KillTimer(h, 2);
    for id in URL..=VERIFY {
        let visible = match id {
            CLOSE => true,
            ROUTER_URL..=VERIFY => false,
            PERMIT => next && FORM.with_borrow(|f| f.selector > 0),
            DEMO => !next,
            URL | KEY | PROBE => !next,
            _ => next,
        };
        ShowWindow(GetDlgItem(h, id), if visible { SW_SHOW } else { SW_HIDE });
    }
    if next {
        ip::hide(h, URL);
        SetFocus(GetDlgItem(h, GROUP));
    } else {
        ip::show(h, URL, false);
        ip::focus(h, URL);
    }
    tls::refresh(h);
    InvalidateRect(h, null(), 0);
}
unsafe fn open_router(h: HWND) {
    let ros = FORM.with_borrow(|f| f.router.routeros.is_some());
    edit_router(h, ros);
}
unsafe fn edit_router(h: HWND, ros: bool) {
    tls::hide(h);
    ip::hide(h, URL);
    ShowWindow(
        GetDlgItem(h, PICK_IDENTITY),
        if ros { SW_SHOW } else { SW_HIDE },
    );
    cancel_probe(h);
    let fields = FORM.with_borrow_mut(|f| {
        f.editing_router = true;
        f.editing_ros = ros;
        f.interfaces.clear();
        f.status.clear();
        if ros == f.router.routeros.is_some() {
            f.router.clone()
        } else {
            RouterFields::default()
        }
    });
    let ssh = crate::endpoint::is_ssh(&read_field(h, URL));
    for id in [ROUTER_URL, ROUTER_KEY] {
        EnableWindow(GetDlgItem(h, id), (!ssh) as i32);
    }
    for id in URL..=VERIFY {
        let visible = matches!(id, CLOSE | BACK | ROUTER_URL..=VERIFY)
            && (id != DETACH
                || (!ssh
                    && FORM
                        .with_borrow(|f| !f.router.url.is_empty() || f.router.routeros.is_some())))
            && (id != SOURCE || !ssh)
            && (id != TCP || !ros)
            && !matches!(id, PICK_WAN | PICK_LAN)
            && (!matches!(id, SSH_USER | IDENTITY) || ros)
            && (id != BACKUPS || ssh)
            && (id != ROUTER_KEY || (!ssh && !ros));
        ShowWindow(GetDlgItem(h, id), if visible { SW_SHOW } else { SW_HIDE });
    }
    let mut address = fields.url.clone();
    let (mut user, mut identity) = (String::new(), String::new());
    if let Some(c) = fields.routeros {
        address = format!("{}:{}", c.host, c.port);
        user = c.user;
        identity = c.identity;
    }
    for (id, value) in [
        (ROUTER_URL, &address),
        (SSH_USER, &user),
        (IDENTITY, &identity),
        (ROUTER_KEY, &fields.key),
        (WAN, &fields.wan),
        (LAN, &fields.lan),
    ] {
        SetWindowTextW(GetDlgItem(h, id), w(value).as_ptr());
    }
    FORM.with_borrow_mut(|f| {
        f.tcp = fields.tcp;
        f.backups = fields.backups;
    });
    InvalidateRect(GetDlgItem(h, TCP), null(), 0);
    InvalidateRect(GetDlgItem(h, SOURCE), null(), 0);
    ip::show(h, ROUTER_URL, ros);
    if ssh {
        SetFocus(GetDlgItem(h, WAN));
    } else {
        ip::focus(h, ROUTER_URL);
    }
    InvalidateRect(h, null(), 0);
}
unsafe fn pick_interface(h: HWND, id: i32) {
    let names = FORM.with_borrow(|f| f.interfaces.clone());
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (i, name) in names.iter().enumerate() {
        AppendMenuW(menu, MF_STRING, i + 1, w(&name.replace('&', "&&")).as_ptr());
    }
    let mut r = zeroed();
    GetWindowRect(GetDlgItem(h, id), &mut r);
    let choice = TrackPopupMenu(menu, TPM_RETURNCMD, r.left, r.bottom, 0, h, null());
    DestroyMenu(menu);
    if choice > 0 {
        if let Some(name) = names.get(choice as usize - 1) {
            SetWindowTextW(
                GetDlgItem(h, if id == PICK_WAN { WAN } else { LAN }),
                w(name).as_ptr(),
            );
        }
    }
}

unsafe fn cancel_probe(h: HWND) {
    FORM.with_borrow_mut(|f| f.verification = None);
    KillTimer(h, 2);
    InvalidateRect(GetDlgItem(h, VERIFY), null(), 0);
    status(h, "", SOFT);
}

unsafe fn verify_router(h: HWND) {
    if FORM.with_borrow(|f| f.verification.is_some()) {
        return;
    }
    let ssh = crate::endpoint::is_ssh(&read_field(h, URL));
    let ros = FORM.with_borrow(|f| f.editing_ros);
    let url = read_field(h, ROUTER_URL);
    let routeros = if ros {
        let address = url.strip_prefix("ssh://").unwrap_or(&url);
        let (host, port) = address.split_once(':').unwrap_or((address, "22"));
        Some(config::SshKeyLogin {
            host: host.into(),
            port: port.parse().unwrap_or(0),
            user: read_field(h, SSH_USER),
            identity: read_field(h, IDENTITY),
        })
    } else {
        None
    };
    let fields = RouterFields {
        routeros,
        url: if ros { String::new() } else { url },
        key: if ssh || ros {
            String::new()
        } else {
            read_field(h, ROUTER_KEY)
        },
        wan: read_field(h, WAN),
        lan: read_field(h, LAN),
        tcp: !ros && checked(TCP),
        backups: crate::endpoint::is_ssh(&read_field(h, URL)) && checked(BACKUPS),
    };
    if (ssh || crate::endpoint::is_ssh(&fields.url)) && fields.url != read_field(h, URL) {
        status(h, "Укажите IP роутера на первом шаге.", RED);
        return;
    }
    if !ros && fields.url.is_empty() {
        status(h, "Введите адрес адаптера OpenWrt.", RED);
        return;
    }
    if !ros && (fields.wan.is_empty() || fields.lan.is_empty() || fields.wan == fields.lan) {
        status(h, "Укажите разные интерфейсы для WAN и LAN.", RED);
        return;
    }
    let (tx, response) = mpsc::channel();
    let names: Vec<String> = FORM.with_borrow(|f| {
        f.groups
            .get(f.group)
            .map(|g| g.members.iter().cloned().collect())
            .unwrap_or_default()
    });
    let pool = FORM.with_borrow(|f| {
        f.groups
            .get(f.group)
            .map(|g| g.name.clone())
            .unwrap_or_default()
    });
    let mut probe = fields.clone();
    if ssh {
        probe.key = read_field(h, KEY);
    }
    FORM.with_borrow_mut(|f| f.verification = Some(Verification { fields, response }));
    status(h, "Проверяем доступ к метрикам…", SOFT);
    InvalidateRect(GetDlgItem(h, VERIFY), null(), 0);
    if SetTimer(h, 2, 90, None) == 0 {
        cancel_probe(h);
        status(h, "Проверка прервана", RED);
        return;
    }
    let _ = crate::lifecycle::spawn("settings", move || {
        let result = if let Some(c) = &probe.routeros {
            probe_ros(c, &probe.wan, &probe.lan)
        } else {
            data::probe_router(
                &probe.url, &probe.key, &probe.wan, &probe.lan, probe.tcp, &names, &pool,
            )
            .map(Probe::Ready)
        };
        let _ = tx.send(result);
    });
}
fn probe_ros(c: &config::SshKeyLogin, wan: &str, lan: &str) -> Result<Probe, String> {
    crate::ssh::trust_routeros(c)?;
    let v = crate::routeros::snapshot(c)?;
    if wan != lan && crate::adapter::check_setup(&v, wan, lan, false).is_ok() {
        return Ok(Probe::Ready(0));
    }
    let names: Vec<_> = v["interfaces"]
        .as_object()
        .ok_or("Нет метрик RouterOS")?
        .keys()
        .cloned()
        .collect();
    if names.len() < 2 {
        return Err("Нужны разные имена WAN и LAN".into());
    }
    Ok(Probe::Interfaces(names))
}
unsafe fn poll_router(h: HWND) {
    let result = FORM.with_borrow_mut(|f| {
        let result = match f.verification.as_ref()?.response.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => Err("Проверка прервана".to_owned()),
            Err(mpsc::TryRecvError::Empty) => return None,
        };
        let request = f.verification.take()?;
        if matches!(result, Ok(Probe::Ready(_))) {
            f.router = request.fields;
        }
        Some(result)
    });
    if let Some(result) = result {
        cancel_probe(h);
        match result {
            Ok(Probe::Interfaces(names)) => {
                FORM.with_borrow_mut(|f| f.interfaces = names);
                for id in [PICK_WAN, PICK_LAN] {
                    ShowWindow(GetDlgItem(h, id), SW_SHOW);
                }
                status(h, "Выберите WAN и LAN и повторите проверку.", SOFT);
            }
            Ok(Probe::Ready(count)) => {
                page(h, true);
                if count > 0 {
                    let msg = if config::get().appearance.english {
                        format!("Metrics available · {count} TCP targets. Save to apply.")
                    } else {
                        format!("Метрики доступны · TCP: {count}. Сохраните изменения.")
                    };
                    status(h, &msg, GREEN);
                } else {
                    status(h, "Метрики доступны. Сохраните изменения.", GREEN);
                }
            }
            Err(e) => status(h, &e, RED),
        }
    }
}
unsafe fn reset(h: HWND) {
    FORM.with_borrow_mut(|f| {
        f.groups.clear();
        f.selectors.clear();
        f.flags[0] = false;
    });
    InvalidateRect(GetDlgItem(h, PERMIT), null(), 0);
}
unsafe fn discover(h: HWND) {
    if FORM.with_borrow(|f| f.request.is_some()) {
        return;
    }
    let url = read_field(h, URL);
    let key = read_field(h, KEY);
    let ca = match tls::selected(&url) {
        Ok(ca) => ca,
        Err(e) => {
            status(h, e, RED);
            return;
        }
    };
    reset(h);
    let (send, recv) = mpsc::channel();
    FORM.with_borrow_mut(|f| f.request = Some(recv));
    status(h, "Получаем список групп…", SOFT);
    InvalidateRect(GetDlgItem(h, PROBE), null(), 0);
    if SetTimer(h, 1, 90, None) == 0 {
        FORM.with_borrow_mut(|f| f.request = None);
        status(h, "Проверка прервана", RED);
        return;
    }
    let _ = crate::lifecycle::spawn("settings", move || {
        let _ = send.send(discover_connection(&url, &key, ca.as_ref()));
    });
}
unsafe fn poll(h: HWND) {
    let result = FORM.with_borrow_mut(|f| {
        let r = match f.request.as_ref()?.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Disconnected) => Err("Проверка прервана"),
            Err(mpsc::TryRecvError::Empty) => return None,
        };
        f.request = None;
        Some(r)
    });
    let Some(result) = result else {
        return;
    };
    KillTimer(h, 1);
    InvalidateRect(GetDlgItem(h, PROBE), null(), 0);
    let (groups, router) = match result {
        Ok((g, r)) if !g.is_empty() => (g, r),
        Ok(_) => {
            status(h, "Контроллер не вернул групп для мониторинга.", RED);
            return;
        }
        Err(e) => {
            status(h, e, RED);
            return;
        }
    };
    let names: Vec<_> = groups.iter().map(|g| g.name.clone()).collect();
    let saved = &config::get().mihomo;
    let index = names
        .iter()
        .position(|g| *g == saved.auto_group)
        .or_else(|| recommended(&groups))
        .unwrap_or(0);
    let selectors = compatible_selectors(&groups, index);
    let sel = if !config::get().demo()
        && read_field(h, URL) == config::get().url
        && config::secret().as_deref() == Ok(read_field(h, KEY).as_str())
        && names[index] == saved.auto_group
    {
        selectors
            .iter()
            .position(|g| *g == saved.selector)
            .unwrap_or(0)
    } else {
        0
    };
    FORM.with_borrow_mut(|f| {
        if let Some(fields) = router {
            f.router = fields;
        }
        f.groups = groups;
        f.selectors = selectors;
    });
    FORM.with_borrow_mut(|f| {
        if names[index] != saved.auto_group {
            f.router.tcp = false;
        }
        f.group = index;
        f.selector = sel;
        f.flags[0] = sel > 0;
    });
    page(h, true);
    if crate::endpoint::is_ssh(&read_field(h, URL)) {
        let missing = FORM.with_borrow(|f| f.router.wan.is_empty() || f.router.lan.is_empty());
        if missing {
            status(h, "Проверьте интерфейсы WAN и LAN в OpenWrt.", RED);
        } else {
            status(h, "OpenWrt подключён по SSH · метрики доступны", GREEN);
        }
    }
}
unsafe fn save(h: HWND, demo: bool) {
    let mut cfg = config::get().clone();
    let mut key = String::new();
    if demo {
        if !cfg.demo() && MessageBoxW(h,w(&crate::i18n::tr("Заменить текущее подключение демонстрацией? Позже потребуется заново указать адрес и ключ.")).as_ptr(),w("Pulse").as_ptr(),MB_OKCANCEL|MB_DEFBUTTON2)!=IDOK{return;}
        cfg.mode = config::Mode::Demo;
        cfg.url.clear();
        cfg.mihomo.auto_group = "Auto".into();
        cfg.mihomo.selector = "Mode".into();
    } else {
        let (index, selector) = FORM.with_borrow(|f| (f.group, f.selector));
        let Some(group) = FORM.with_borrow(|f| f.groups.get(index).map(|g| g.name.clone())) else {
            status(h, "Сначала проверьте подключение и выберите группу.", RED);
            return;
        };
        let Some(control) = FORM.with_borrow(|f| {
            let name = f.selectors.get(selector)?;
            if !name.is_empty()
                && !f
                    .groups
                    .iter()
                    .any(|g| g.name == *name && g.controls(&f.groups[index]))
            {
                return None;
            }
            Some(name.clone())
        }) else {
            status(h, "Селектор не подходит для выбранной группы.", RED);
            return;
        };
        if !control.is_empty() && !checked(PERMIT) {
            status(h, "Выберите селектор и подтвердите смену сервера.", RED);
            return;
        }
        cfg.mode = config::Mode::Mihomo;
        cfg.url = read_field(h, URL);
        cfg.controller_ca = match tls::selected(&cfg.url) {
            Ok(ca) => ca,
            Err(e) => {
                status(h, e, RED);
                return;
            }
        };
        key = read_field(h, KEY);
        cfg.mihomo.auto_group = group;
        cfg.mihomo.selector = control;
    }
    let router = FORM.with_borrow(|f| f.router.clone());
    cfg.routeros = if demo { None } else { router.routeros };
    if cfg.routeros.is_some() {
        cfg.wan.clone_from(&router.wan);
        cfg.lan.clone_from(&router.lan);
        cfg.ssh_backups = false;
    }
    if demo || router.url.is_empty() {
        cfg.router_url.clear();
        cfg.router_key.clear();
        cfg.tcp_enabled = false;
    } else {
        cfg.router_url = router.url;
        cfg.router_key = router.key;
        cfg.tcp_enabled = router.tcp;
        cfg.ssh_backups = router.backups;
        cfg.wan = router.wan;
        cfg.lan = router.lan;
    }
    if !demo && cfg.ssh() && (cfg.wan.is_empty() || cfg.lan.is_empty()) {
        status(h, "Проверьте интерфейсы WAN и LAN в OpenWrt.", RED);
        return;
    }
    let Some(secs) = read_field(h, INTERVAL)
        .parse::<u64>()
        .ok()
        .filter(|n| (2..=3600).contains(n))
    else {
        status(h, "Интервал опроса должен быть от 2 до 3600 секунд.", RED);
        return;
    };
    cfg.intervals.poll_seconds = secs;
    cfg.notifications = checked(ALERT);
    cfg.autostart = checked(AUTO);
    if let Err(msg) = crate::apply_settings(cfg, key) {
        status(h, msg, RED);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_NCHITTEST => {
            let mut p = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(h, &mut p);
            return if p.y < px(45) && p.x < px(W - 56) {
                HTCAPTION
            } else {
                HTCLIENT
            } as isize;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            paint(dc);
            EndPaint(h, &ps);
        }
        WM_MEASUREITEM if lp != 0 => {
            // Win32 supplies a writable structure for this synchronous notification.
            let item = &mut *(lp as *mut windows_sys::Win32::UI::Controls::MEASUREITEMSTRUCT);
            item.itemWidth = px(414) as u32;
            item.itemHeight = px(36) as u32;
            return 1;
        }
        WM_DRAWITEM if lp != 0 => {
            // The structure and DC are borrowed only during this callback.
            draw(&*(lp as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            SetTextColor(dc, crate::theme::ink(TEXT).swap_bytes() >> 8);
            SetBkColor(dc, crate::theme::fill(CARD).swap_bytes() >> 8);
            SetDCBrushColor(dc, crate::theme::fill(CARD).swap_bytes() >> 8);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_TIMER if wp == 1 => poll(h),
        WM_TIMER if wp == 2 => poll_router(h),
        WM_TIMER if wp == 3 => monitor::tick(h),
        WM_TIMER if wp == 4 => tls::poll(h),
        WM_CLOSE if tls::busy() => return 0,
        WM_CLOSE => {
            DestroyWindow(h);
        }
        WM_DESTROY => {
            WINDOW.store(0, Relaxed);
            FORM.with_borrow_mut(|f| *f = Form::default());
            if config::first_run() {
                PostQuitMessage(0);
            }
        }
        WM_COMMAND => {
            let id = (wp & 65535) as i32;
            let code = wp >> 16;
            if (ip::FIRST..=ip::LAST).contains(&id) {
                if !tls::busy() {
                    ip::command(h, id, code);
                }
                return 0;
            }
            if tls::busy()
                || (tls::active() && id != CLOSE && !(tls::SYSTEM..=tls::APPLY).contains(&id))
            {
                return 0;
            }
            if monitor::active() && id != CLOSE {
                monitor::command(h, id, code);
                return 0;
            }
            match id {
                tls::OPEN..=tls::APPLY if code == 0 => tls::command(h, id),
                PICK_IDENTITY => tls::pick_key(h, IDENTITY),
                GROUP | SELECTOR => choose_item(h, id),
                BACK => page(h, FORM.with_borrow(|f| f.editing_router)),
                ROUTER => open_router(h),
                SOURCE => edit_router(h, FORM.with_borrow(|f| !f.editing_ros)),
                PICK_WAN | PICK_LAN => pick_interface(h, id),
                VERIFY => verify_router(h),
                DETACH => {
                    FORM.with_borrow_mut(|f| {
                        f.router.routeros = None;
                        f.router.url.clear();
                        f.router.key.clear();
                        f.router.tcp = false;
                    });
                    page(h, true);
                    status(h, "После сохранения останется только Mihomo.", SOFT);
                }
                BACKUPS => {
                    FORM.with_borrow_mut(|f| f.backups ^= true);
                    cancel_probe(h);
                    InvalidateRect(GetDlgItem(h, BACKUPS), null(), 0);
                }
                TCP => {
                    if !checked(TCP) && crate::endpoint::is_ssh(&read_field(h,URL)) &&
                      MessageBoxW(h,w(&crate::i18n::tr("Разрешать прямые TCP-замеры только с этого компьютера к адресам и портам VPN-серверов? При каждом замере Pulse добавит временное правило OpenWrt на 25 секунд.")).as_ptr(),w("Pulse · TCP").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)!=IDYES{return 0;}
                    FORM.with_borrow_mut(|f| f.tcp ^= true);
                    cancel_probe(h);
                    InvalidateRect(GetDlgItem(h, TCP), null(), 0);
                }
                ROUTER_URL | ROUTER_KEY | WAN | LAN | SSH_USER | IDENTITY
                    if code == EN_CHANGE as usize =>
                {
                    if matches!(id, ROUTER_URL | SSH_USER | IDENTITY) {
                        FORM.with_borrow_mut(|f| f.interfaces.clear());
                        for pick in [PICK_WAN, PICK_LAN] {
                            ShowWindow(GetDlgItem(h, pick), SW_HIDE);
                        }
                    }
                    if id == ROUTER_URL || id == ROUTER_KEY {
                        FORM.with_borrow_mut(|f| f.tcp = false);
                        InvalidateRect(GetDlgItem(h, TCP), null(), 0);
                    }
                    if id == ROUTER_URL {
                        SetWindowTextW(GetDlgItem(h, ROUTER_KEY), w("").as_ptr());
                    }
                    cancel_probe(h);
                }
                URL | KEY | ROUTER_URL | ROUTER_KEY | WAN | LAN | SSH_USER | IDENTITY
                    if code == EN_SETFOCUS as usize || code == EN_KILLFOCUS as usize =>
                {
                    InvalidateRect(h, null(), 0);
                }
                URL | KEY if code == EN_CHANGE as usize => {
                    if id == URL && !GetDlgItem(h, KEY).is_null() {
                        tls::address_changed(h);
                        FORM.with_borrow_mut(|f| {
                            f.router.routeros = None;
                            f.router.url.clear();
                            f.router.key.clear();
                            f.router.tcp = false;
                        });
                        SetWindowTextW(GetDlgItem(h, KEY), w("").as_ptr());
                    }
                    FORM.with_borrow_mut(|f| {
                        f.request = None;
                        f.router.tcp = false;
                    });
                    KillTimer(h, 1);
                    InvalidateRect(h, null(), 0);
                    reset(h);
                    InvalidateRect(GetDlgItem(h, PROBE), null(), 0);
                    status(h, "", SOFT);
                }
                CLOSE => {
                    DestroyWindow(h);
                }
                PROBE => discover(h),
                DEMO | SAVE => save(h, id == DEMO),
                AUTO | ALERT | PERMIT => {
                    if id == PERMIT && FORM.with_borrow(|f| f.selector == 0) {
                        status(h, "Сначала выберите группу управления типа Selector.", RED);
                        return 0;
                    }
                    FORM.with_borrow_mut(|f| {
                        f.status.clear();
                        f.flags[match id {
                            PERMIT => 0,
                            AUTO => 1,
                            _ => 2,
                        }] ^= true
                    });
                    InvalidateRect(GetDlgItem(h, id), null(), 0);
                    InvalidateRect(GetDlgItem(h, SELECTOR), null(), 0);
                    InvalidateRect(h, null(), 0);
                }
                _ => {}
            }
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}
pub unsafe fn key(msg: &MSG) -> bool {
    let h = WINDOW.load(Relaxed) as HWND;
    if h.is_null() || GetForegroundWindow() != h {
        return false;
    }
    if msg.message == WM_KEYDOWN {
        let id = GetDlgCtrlID(GetFocus());
        if ip::key(h, id, msg.wParam) {
            return true;
        }
        if monitor::active() && monitor::key(h, id, msg.wParam) {
            return true;
        }
        match msg.wParam {
            27 => {
                SendMessageW(h, WM_CLOSE, 0, 0);
                return true;
            }
            13 => {
                let action = match id {
                    tls::HOST..=tls::FILE => tls::RUN,
                    tls::API => tls::APPLY,
                    tls::OPEN..=tls::APPLY | PICK_IDENTITY => id,
                    CLOSE | SAVE | DEMO | PROBE | PERMIT | AUTO | ALERT | BACK | GROUP
                    | SELECTOR | ROUTER | VERIFY | DETACH | TCP | BACKUPS | SOURCE | PICK_WAN
                    | PICK_LAN => id,
                    ROUTER_URL | ROUTER_KEY | WAN | LAN | SSH_USER | IDENTITY => VERIFY,
                    URL | KEY => PROBE,
                    _ => SAVE,
                };
                SendMessageW(h, WM_COMMAND, action as usize, 0);
                return true;
            }
            65 if matches!(
                id,
                URL | KEY
                    | INTERVAL
                    | ROUTER_URL
                    | ROUTER_KEY
                    | WAN
                    | LAN
                    | SSH_USER
                    | IDENTITY
                    | tls::FILE
                    | tls::USER
                    | tls::API
            ) && GetKeyState(VK_CONTROL as i32) < 0 =>
            {
                SendMessageW(GetFocus(), EM_SETSEL, 0, -1);
                return true;
            }
            _ => {}
        }
    }
    IsDialogMessageW(h, msg) != 0
}
pub fn show() {
    unsafe {
        let prev = WINDOW.load(Relaxed) as HWND;
        if !prev.is_null() {
            ShowWindow(prev, SW_RESTORE);
            SetForegroundWindow(prev);
            return;
        }
        let cfg = config::get();
        if cfg.read_only {
            MessageBoxW(null_mut(),w(&crate::i18n::tr("Этот профиль работает только для просмотра. Изменение подключения, автозапуск и управление серверами недоступны.")).as_ptr(),w("Pulse Live").as_ptr(),MB_OK|MB_ICONINFORMATION);
            return;
        }
        let inst = GetModuleHandleW(null());
        let cls = w("Pulse03Settings");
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
        GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
        let r = mi.rcWork;
        SCALE.fit(&r, W, H);
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            cls.as_ptr(),
            w(&crate::i18n::tr("Pulse · Настройки")).as_ptr(),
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
        WINDOW.store(h as usize, Relaxed);
        crate::round_window(h, px(W), px(H), px(26));
        let font =
            crate::typeface::gdi_font(px(16), false, CLEARTYPE_NATURAL_QUALITY as _) as usize;
        for (id, label, x, y, sx, sy) in [
            (URL, "", 145, 226, 314, 23),
            (KEY, "", 48, 346, 413, 23),
            (PROBE, "Подключиться", 278, 467, 198, 46),
            (GROUP, "Группа", 34, 175, 442, 41),
            (SELECTOR, "Селектор", 34, 258, 442, 41),
            (
                PERMIT,
                "Разрешить смену сервера для всей сети",
                34,
                305,
                442,
                34,
            ),
            (INTERVAL, "", 190, 365, 45, 21),
            (ROUTER, "OpenWrt", 320, 358, 156, 35),
            (ROUTER_URL, "", 145, 171, 314, 23),
            (ROUTER_KEY, "", 48, 249, 413, 23),
            (SOURCE, "RouterOS / OpenWrt", 315, 54, 161, 36),
            (SSH_USER, "", 48, 249, 183, 23),
            (IDENTITY, "", 279, 249, 137, 23),
            (PICK_IDENTITY, "…", 422, 239, 54, 41),
            (PICK_WAN, "WAN  ▾", 34, 370, 211, 34),
            (PICK_LAN, "LAN  ▾", 265, 370, 211, 34),
            (WAN, "", 48, 327, 183, 23),
            (LAN, "", 279, 327, 183, 23),
            (
                BACKUPS,
                "Сохранять резервные копии на этом ПК",
                34,
                214,
                442,
                34,
            ),
            (TCP, "Проверять TCP с этого компьютера", 34, 370, 441, 34),
            (DETACH, "Отключить", 150, 467, 114, 46),
            (VERIFY, "Проверить", 278, 467, 198, 46),
            (AUTO, "Автозапуск", 34, 400, 182, 34),
            (ALERT, "Уведомления", 255, 400, 215, 34),
            (DEMO, "Открыть демо", 34, 467, 188, 46),
            (SAVE, "Сохранить", 278, 467, 198, 46),
            (BACK, "←   Назад", 34, 467, 102, 46),
            (CLOSE, "×", 463, 12, 34, 32),
        ]
        .into_iter()
        .chain(monitor::controls())
        .chain(tls::controls())
        .chain(ip::controls())
        {
            let (class, style) = match id {
                id if ip::numeric(id) => ("EDIT", ES_NUMBER | ES_CENTER),
                monitor::FIRST_NUMBER..=monitor::LAST_NUMBER => {
                    ("EDIT", ES_NUMBER | ES_AUTOHSCROLL)
                }
                monitor::NAME | monitor::DOMAIN | tls::HOST..=tls::FILE => ("EDIT", ES_AUTOHSCROLL),
                URL | ROUTER_URL | WAN | LAN | SSH_USER | IDENTITY => ("EDIT", ES_AUTOHSCROLL),
                KEY | ROUTER_KEY | tls::API => ("EDIT", ES_PASSWORD | ES_AUTOHSCROLL),
                INTERVAL => ("EDIT", ES_NUMBER),

                _ => ("BUTTON", BS_OWNERDRAW),
            };
            let c = CreateWindowExW(
                0,
                w(class).as_ptr(),
                w(label).as_ptr(),
                WS_CHILD | WS_TABSTOP | style as u32,
                px(x),
                px(y),
                px(x + sx) - px(x),
                px(y + sy) - px(y),
                h,
                id as HMENU,
                inst,
                null(),
            );
            if c.is_null() {
                DestroyWindow(h);
                return;
            }
            SendMessageW(c, WM_SETFONT, font, 1);
            if class == "EDIT" {
                SendMessageW(
                    c,
                    EM_LIMITTEXT,
                    match id {
                        IDENTITY | tls::FILE => 32766,
                        INTERVAL => 4,
                        monitor::FIRST_NUMBER..=monitor::LAST_NUMBER => 5,
                        monitor::NAME => 64,
                        monitor::DOMAIN => 253,
                        _ => 2048,
                    },
                    0,
                );
            }
        }
        SetWindowTextW(
            GetDlgItem(h, URL),
            w(if cfg.url.is_empty() { "" } else { &cfg.url }).as_ptr(),
        );
        SetWindowTextW(
            GetDlgItem(h, INTERVAL),
            w(&cfg.intervals.poll_seconds.to_string()).as_ptr(),
        );
        if !cfg.demo() {
            match config::secret() {
                Ok(k) => {
                    SetWindowTextW(GetDlgItem(h, KEY), w(&k).as_ptr());
                }
                Err(msg) => status(h, msg, RED),
            }
        }
        FORM.with_borrow_mut(|f| {
            f.tls.ca = cfg.controller_ca.clone();
            f.tls.local = f.tls.ca.is_some();
            f.flags = [false, cfg.autostart, cfg.notifications];
            f.router = RouterFields {
                routeros: cfg.routeros.clone(),
                url: cfg.router_url.clone(),
                key: if cfg.ssh() {
                    String::new()
                } else {
                    cfg.router_key.clone()
                },
                tcp: cfg.tcp_enabled,
                backups: cfg.ssh_backups,
                wan: cfg.wan.clone(),
                lan: cfg.lan.clone(),
            };
        });
        let connected = !config::first_run() && !cfg.demo();
        if connected {
            tls::hide(h);
            monitor::init(h, cfg);
        } else {
            page(h, false);
        }
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        if connected {
            SetFocus(GetDlgItem(h, monitor::GENERAL));
            return;
        }
        ip::focus(h, URL);
    }
}

#[test]
fn prefer_managed_pool() {
    let g = |name: &str, nodes: &[&str]| mihomo::Group {
        name: name.into(),
        kind: "Selector".into(),
        members: nodes.iter().map(|x| x.to_string()).collect(),
    };
    let groups = vec![
        g("GLOBAL", &["a", "b", "Pool", "Probe"]),
        g("Probe", &["a", "b"]),
        g("Pool", &["a", "b"]),
        g("Switch", &["a", "b", "Pool"]),
    ];
    assert_eq!(recommended(&groups), Some(2));
    assert_eq!(compatible_selectors(&groups, 2)[1], "Switch");
}
#[test]
#[ignore = "Requires a previously verified local router and a password on stdin"]
fn live_openwrt_read_only() {
    let url = std::env::var("PULSE_TEST_ROUTER").unwrap();
    assert!(crate::endpoint::is_ssh(&url));
    let mut input = String::new();
    std::io::stdin().read_line(&mut input).unwrap();
    let key = input.trim_end_matches(['\r', '\n']);
    let (groups, router) = discover_connection(&url, key, None).unwrap();
    let f = router.unwrap();
    data::probe_router(&f.url, key, &f.wan, &f.lan, false, &[], "").unwrap();
    let pool = recommended(&groups).unwrap();
    let choices = compatible_selectors(&groups, pool);
    println!(
        "{} members, {} choices, {} / {}",
        groups[pool].members.len(),
        choices.len(),
        f.wan,
        f.lan
    );
    assert!(!groups[pool].members.is_empty());
    crate::ssh::drop_test_session(&url, key);
    data::probe_router(&f.url, key, &f.wan, &f.lan, false, &[], "").unwrap();
    let (fresh, _) = discover_connection(&url, key, None).unwrap();
    assert!(fresh.iter().any(|g| !g.members.is_empty()));
    println!("SSH reconnected and telemetry read again");
}

#[test]
fn choose_distinct_ssh_counters() {
    let cfg = config::Config::default();
    let mut custom = serde_json::json!({"wan_device":"wwan0.3","lan_device":"br-home","interfaces":{"wwan0.3":[1,2],"br-home":[3,4],"eth1":[1,2],"lan1x":[4,5]}});
    assert_eq!(
        interface_pair(&custom, &cfg, false),
        ("wwan0.3".into(), "br-home".into())
    );
    custom["wan_device"] = "missing".into();
    assert_eq!(
        interface_pair(&custom, &cfg, false),
        ("eth1".into(), "br-home".into())
    );
    custom["wan_device"] = "br-home".into();
    assert_eq!(
        interface_pair(&custom, &cfg, false),
        ("eth1".into(), "br-home".into())
    );
    let one = serde_json::json!({"interfaces":{"eth0":[0,1]}});
    assert_eq!(
        interface_pair(&one, &cfg, false),
        ("eth0".to_owned(), String::new())
    );
    let ports =
        serde_json::json!({"interfaces":{"wan":[1,2],"eth1":[1,2],"lan1":[3,4],"br-lan":[7,8]}});
    assert_eq!(
        interface_pair(&ports, &cfg, false),
        ("wan".into(), "lan1".into())
    );
    assert_eq!(
        interface_pair(&ports, &cfg, true),
        ("eth1".into(), "lan1".into())
    );
}
