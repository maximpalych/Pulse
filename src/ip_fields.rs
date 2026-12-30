//! Four numeric edits backed by the existing address field. Changes still
//! invalidate probes, credentials and CA trust through its EN_CHANGE handler.
use super::*;
use std::cell::Cell;
pub const FIRST: i32 = 120;
pub const LAST: i32 = 137;
const WIDTH: i32 = 6;
const SOURCES: [i32; 3] = [URL, ROUTER_URL, tls::HOST];
const Y: [i32; 3] = [226, 171, 166];
const X: i32 = 145;
const STEP: i32 = 62;
thread_local! {static FILLING:Cell<bool>=const{Cell::new(false)};}

fn index(source: i32) -> usize {
    SOURCES.iter().position(|v| *v == source).unwrap()
}
fn base(source: i32) -> i32 {
    FIRST + index(source) as i32 * WIDTH
}
fn owner(id: i32) -> i32 {
    SOURCES[((id - FIRST) / WIDTH) as usize]
}
fn part(id: i32) -> i32 {
    (id - FIRST) % WIDTH
}
pub fn numeric(id: i32) -> bool {
    (FIRST..=LAST).contains(&id) && part(id) < 5
}
pub fn controls() -> impl Iterator<Item = (i32, &'static str, i32, i32, i32, i32)> {
    (FIRST..=LAST).map(|id| {
        let y = Y[index(owner(id))];
        let n = part(id);
        match n {
            5 => (id, "", 40, y - 10, 98, 42),
            4 => (id, "", X + STEP * 4, y, 69, 23),
            _ => (id, "", X + STEP * n, y, 46, 23),
        }
    })
}
fn split(text: &str, fixed: bool) -> (&'static str, &str, &str) {
    let (mode, rest) = if fixed {
        ("SSH", text.strip_prefix("ssh://").unwrap_or(text))
    } else if let Some(v) = text.strip_prefix("https://") {
        ("HTTPS", v)
    } else if let Some(v) = text.strip_prefix("http://") {
        ("HTTP", v)
    } else {
        ("SSH", text.strip_prefix("ssh://").unwrap_or(text))
    };
    let rest = rest.trim_end_matches('/');
    let (host, port) = rest.split_once(':').unwrap_or((rest, ""));
    if !fixed && !host.is_empty() && !host.split('.').all(|s| s.is_empty() || valid(s, 255)) {
        return ("URL", "", "");
    }
    (mode, host, port)
}
fn valid(s: &str, max: u16) -> bool {
    s.len() <= if max == 255 { 3 } else { 5 }
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u16>().is_ok_and(|v| v <= max)
}
unsafe fn put(h: HWND, id: i32, text: &str) {
    SetWindowTextW(GetDlgItem(h, id), w(text).as_ptr());
}
pub unsafe fn hide(h: HWND, source: i32) {
    let b = base(source);
    for id in b..b + WIDTH {
        ShowWindow(GetDlgItem(h, id), SW_HIDE);
    }
}
pub unsafe fn show(h: HWND, source: i32, fixed: bool) {
    let text = read_field(h, source);
    let (mode, host, port) = split(&text, fixed);
    let mode = if source == ROUTER_URL && text.is_empty() && !fixed {
        "HTTPS"
    } else {
        mode
    };
    fill(h, source, mode, host, port, fixed);
}
unsafe fn fill(h: HWND, source: i32, mode: &str, host: &str, port: &str, fixed: bool) {
    let b = base(source);
    let mut parts = host.split('.');
    FILLING.set(true);
    for n in 0..4 {
        put(h, b + n, parts.next().unwrap_or(""));
    }
    put(h, b + 4, if fixed && port.is_empty() { "22" } else { port });
    put(h, b + 5, &format!("{mode} ▾"));
    FILLING.set(false);
    let enabled = IsWindowEnabled(GetDlgItem(h, source));
    for n in 0..WIDTH {
        let visible = match n {
            5 => !fixed,
            4 => fixed || matches!(mode, "HTTP" | "HTTPS"),
            _ => mode != "URL",
        };
        EnableWindow(GetDlgItem(h, b + n), enabled);
        ShowWindow(
            GetDlgItem(h, b + n),
            if visible { SW_SHOW } else { SW_HIDE },
        );
    }
    ShowWindow(
        GetDlgItem(h, source),
        if mode == "URL" { SW_SHOW } else { SW_HIDE },
    );
    InvalidateRect(h, null(), 0);
}
pub unsafe fn focus(h: HWND, source: i32) {
    let id = if IsWindowVisible(GetDlgItem(h, source)) != 0 {
        source
    } else {
        base(source)
    };
    select(h, id);
}
unsafe fn select(h: HWND, id: i32) {
    let field = GetDlgItem(h, id);
    SetFocus(field);
    SendMessageW(field, EM_SETSEL, 0, -1);
}
pub unsafe fn paint(dc: HDC, source: i32) {
    let h = WINDOW.load(Relaxed) as HWND;
    let b = base(source);
    let y = Y[index(source)];
    if IsWindowVisible(GetDlgItem(h, b)) == 0 {
        return;
    }
    if IsWindowVisible(GetDlgItem(h, b + 5)) == 0 {
        label(dc, 44, y, 137, 15, SOFT, true, DT_CENTER, "SSH");
    }
    for n in 0..4 {
        if n == 3 && IsWindowVisible(GetDlgItem(h, b + 4)) == 0 {
            break;
        }
        let x = X + n * STEP + 46;
        label(
            dc,
            x,
            y - 2,
            x + 16,
            18,
            TEXT,
            true,
            DT_CENTER,
            if n == 3 { ":" } else { "." },
        );
    }
}
unsafe fn sync(h: HWND, source: i32) {
    let b = base(source);
    let scheme = match read_field(h, b + 5).trim_end_matches(" ▾") {
        "HTTPS" => "https://",
        "HTTP" => "http://",
        "SSH" => "",
        _ => return,
    };
    let host = (0..4)
        .map(|n| {
            let s = read_field(h, b + n);
            s.parse::<u8>().map(|v| v.to_string()).unwrap_or(s)
        })
        .collect::<Vec<_>>()
        .join(".");
    let port = read_field(h, b + 4);
    let mut next = format!("{scheme}{host}");
    if !port.is_empty() && IsWindowVisible(GetDlgItem(h, b + 4)) != 0 {
        next.push(':');
        next.push_str(&port);
    }
    if next != read_field(h, source) {
        put(h, source, &next);
    }
}
unsafe fn menu(h: HWND, source: i32) {
    let popup = CreatePopupMenu();
    if popup.is_null() {
        return;
    }
    let modes = ["HTTPS", "HTTP", "SSH", "URL"];
    for (n, title) in modes.iter().enumerate() {
        if *title == "SSH" && source == ROUTER_URL {
            continue;
        }
        AppendMenuW(popup, MF_STRING, n + 1, w(title).as_ptr());
    }
    let mut r = zeroed();
    GetWindowRect(GetDlgItem(h, base(source) + 5), &mut r);
    let choice = TrackPopupMenu(popup, TPM_RETURNCMD, r.left, r.bottom, 0, h, null());
    DestroyMenu(popup);
    if !(1..=4).contains(&choice) {
        return;
    }
    let mode = modes[choice as usize - 1];
    let text = read_field(h, source);
    let (_, host, port) = split(&text, false);
    fill(h, source, mode, host, port, false);
    if mode != "URL" {
        sync(h, source)
    }
    focus(h, source);
}
unsafe fn next(h: HWND, id: i32) {
    if part(id) < 4 && IsWindowVisible(GetDlgItem(h, id + 1)) != 0 {
        select(h, id + 1)
    } else {
        select(
            h,
            match owner(id) {
                URL => KEY,
                ROUTER_URL if FORM.with_borrow(|f| f.editing_ros) => SSH_USER,
                ROUTER_URL => ROUTER_KEY,
                _ => tls::USER,
            },
        )
    }
}
pub unsafe fn command(h: HWND, id: i32, code: usize) {
    if FILLING.get() {
        return;
    }
    let source = owner(id);
    if part(id) == 5 {
        if code == 0 {
            menu(h, source)
        }
        return;
    }
    if code != EN_CHANGE as usize {
        return;
    }
    let text = read_field(h, id);
    let port = part(id) == 4;
    if part(id) == 0 && text.contains('.') {
        let fixed =
            source == tls::HOST || source == ROUTER_URL && FORM.with_borrow(|f| f.editing_ros);
        let (mode, host, p) = split(&text, fixed);
        if host.split('.').count() == 4
            && host.split('.').all(|v| valid(v, 255))
            && (p.is_empty() || valid(p, 65535))
            && (!fixed || !text.contains("://") || text.starts_with("ssh://"))
        {
            let current = read_field(h, base(source) + 5);
            let scheme = if text.contains("://") {
                mode
            } else {
                current.trim_end_matches(" ▾")
            };
            let previous = read_field(h, base(source) + 4);
            fill(
                h,
                source,
                scheme,
                host,
                if p.is_empty() && !text.contains("://") {
                    &previous
                } else {
                    p
                },
                fixed,
            );
            sync(h, source);
            next(h, base(source) + 3);
            return;
        }
    }
    if !text.is_empty() && !valid(&text, if port { 65535 } else { 255 }) {
        let previous = read_field(h, source);
        let (_, host, p) = split(
            &previous,
            source == tls::HOST || source == ROUTER_URL && FORM.with_borrow(|f| f.editing_ros),
        );
        let old = if port {
            p
        } else {
            host.split('.').nth(part(id) as usize).unwrap_or("")
        };
        FILLING.set(true);
        put(h, id, old);
        FILLING.set(false);
        select(h, id);
        status(
            h,
            if port {
                "Порт: 1–65535"
            } else {
                "Блок IPv4: 0–255"
            },
            RED,
        );
        return;
    }
    sync(h, source);
    if !port && text.len() == 3 && GetFocus() == GetDlgItem(h, id) {
        next(h, id)
    }
}
pub unsafe fn key(h: HWND, id: i32, vk: usize) -> bool {
    if !(FIRST..=LAST).contains(&id) {
        return false;
    }
    if part(id) == 5 {
        if vk == 13 {
            menu(h, owner(id));
            return true;
        }
        return false;
    }
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    let shift = GetKeyState(16) < 0;
    match vk {
        13 => {
            let action = match owner(id) {
                URL => PROBE,
                ROUTER_URL => VERIFY,
                _ => tls::RUN,
            };
            SendMessageW(h, WM_COMMAND, action as usize, 0);
        }
        65 if ctrl => select(h, id),
        9 if shift && part(id) > 0 => select(h, id - 1),
        9 if !shift => next(h, id),
        32 | 110 | 190 | 191 if !ctrl => {
            // A dot typed immediately after three digits lands in the next,
            // already selected octet. Don't skip it when editing a saved IP.
            let selection = SendMessageW(
                GetFocus(),
                windows_sys::Win32::UI::Controls::EM_GETSEL,
                0,
                0,
            ) as u32;
            if vk == 32 || (!read_field(h, id).is_empty() && selection >> 16 == selection & 0xffff)
            {
                next(h, id)
            }
        }
        8 if part(id) > 0 && read_field(h, id).is_empty() => select(h, id - 1),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_parts() {
        assert_eq!(split("https://example.org:443", false).0, "URL");
        let ip = [192u8, 0, 2, 1].map(|n| n.to_string()).join(".");
        assert_eq!(
            split(&format!("https://{ip}:9443"), false),
            ("HTTPS", ip.as_str(), "9443")
        );
        assert_eq!(split(&ip, true), ("SSH", ip.as_str(), ""));
        for bad in ["256", "999", "1a", "+2", "0000"] {
            assert!(!valid(bad, 255));
        }
        assert!(
            valid("255", 255) && valid("0", 255) && valid("65535", 65535) && !valid("65536", 65535)
        );
    }
}
