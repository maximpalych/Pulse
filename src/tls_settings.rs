//! HTTPS trust is configured before the first authenticated controller probe.
use super::*;
use crate::certificates;
use std::{os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::UI::Controls::Dialogs::*;

pub const OPEN: i32 = 94;
pub const SYSTEM: i32 = 95;
pub const IMPORT: i32 = 96;
pub const GENERATE: i32 = 97;
pub const KEEP: i32 = 98;
pub const RENEW: i32 = 99;
pub const DONE: i32 = 100;

#[derive(Default)]
pub struct State {
    editing: bool,
    pub local: bool,
    pub ca: Option<config::LocalCa>,
    keep: bool,
}

pub fn controls() -> [(i32, &'static str, i32, i32, i32, i32); 7] {
    [
        (OPEN, "Сертификаты", 300, 263, 176, 40),
        (
            SYSTEM,
            "ОС доверяет сертификату сервера Mihomo",
            34,
            134,
            442,
            34,
        ),
        (IMPORT, "Импорт CA", 34, 184, 210, 44),
        (GENERATE, "Создать на ПК", 260, 184, 216, 44),
        (
            KEEP,
            "Сохранить ключ CA для перевыпуска (DPAPI)",
            34,
            240,
            442,
            34,
        ),
        (RENEW, "Перевыпустить", 34, 465, 210, 46),
        (DONE, "Готово", 278, 465, 198, 46),
    ]
}
pub fn active() -> bool {
    FORM.with_borrow(|f| f.tls.editing)
}
pub fn checked(id: i32) -> bool {
    FORM.with_borrow(|f| {
        if id == SYSTEM {
            !f.tls.local
        } else {
            f.tls.keep
        }
    })
}
pub fn selected(url: &str) -> Result<Option<config::LocalCa>, &'static str> {
    FORM.with_borrow(|f| {
        if !f.tls.local {
            return Ok(None);
        }
        let ca = f.tls.ca.as_ref().ok_or("Создайте или выберите CA")?;
        certificates::validate(ca, url)?;
        Ok(Some(ca.clone()))
    })
}
pub unsafe fn hide(h: HWND) {
    FORM.with_borrow_mut(|f| f.tls.editing = false);
    for id in OPEN..=DONE {
        ShowWindow(GetDlgItem(h, id), SW_HIDE);
    }
}
pub unsafe fn refresh(h: HWND) {
    let editing = active();
    let show = !editing
        && !monitor::active()
        && !second()
        && !FORM.with_borrow(|f| f.editing_router)
        && read_field(h, URL).starts_with("https://");
    ShowWindow(GetDlgItem(h, OPEN), if show { SW_SHOW } else { SW_HIDE });
    if editing {
        let local = !checked(SYSTEM);
        let renew =
            local && FORM.with_borrow(|f| f.tls.ca.as_ref().is_some_and(certificates::can_renew));
        for id in SYSTEM..=DONE {
            let visible = match id {
                SYSTEM | DONE => true,
                RENEW => renew,
                _ => local,
            };
            ShowWindow(GetDlgItem(h, id), if visible { SW_SHOW } else { SW_HIDE });
            InvalidateRect(GetDlgItem(h, id), null(), 0);
        }
    }
    InvalidateRect(h, null(), 0);
}
pub unsafe fn address_changed(h: HWND) {
    // Keep private mode when editing one HTTPS URL into another, but drop
    // the old anchor. Never carry credentials or CA trust across origins.
    let https = read_field(h, URL).starts_with("https://");
    FORM.with_borrow_mut(|f| {
        f.tls.ca = None;
        f.tls.local &= https;
        f.tls.keep = false;
    });
    refresh(h);
}
pub unsafe fn paint(dc: HDC) {
    let h = WINDOW.load(Relaxed) as HWND;
    label(dc, 34, 58, 476, 25, TEXT, true, 0, "Сертификаты HTTPS");
    label(dc, 34, 101, 476, 15, GREEN, false, 0, &read_field(h, URL));
    let line = |y, s: &str| label(dc, 34, y, 476, 14, SOFT, false, 0, s);
    if checked(SYSTEM) {
        line(198, "Сертификат проверяет Windows.");
        line(227, "Pulse не меняет системное хранилище.");
    } else {
        FORM.with_borrow(|f| {
            if let Some(ca) = &f.tls.ca {
                line(287, "CA · SHA-256");
                if ca.sha256.len() == 64 && ca.sha256.is_ascii() {
                    line(313, &ca.sha256[..32]);
                    line(335, &ca.sha256[32..]);
                }
            } else {
                line(287, "Создайте или выберите CA");
            }
        });
        line(370, "Доверие действует только для этого адреса Mihomo.");
        line(393, "Сохраните профиль после проверки подключения.");
    }
    FORM.with_borrow(|f| label(dc, 34, 427, 476, 14, f.color, false, 0, &f.status));
}
unsafe fn pick(h: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let filter = w("CA (*.crt;*.cer;*.pem;*.der)\0*.crt;*.cer;*.pem;*.der\0");
    let mut of: OPENFILENAMEW = zeroed();
    of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    of.hwndOwner = h;
    of.lpstrFile = buf.as_mut_ptr();
    of.nMaxFile = buf.len() as u32;
    of.lpstrFilter = filter.as_ptr();
    of.Flags = OFN_EXPLORER
        | OFN_NOCHANGEDIR
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_DONTADDTORECENT
        | OFN_NODEREFERENCELINKS;
    if GetOpenFileNameW(&mut of) == 0 {
        return None;
    }
    let end = buf.iter().position(|v| *v == 0)?;
    Some(std::ffi::OsString::from_wide(&buf[..end]).into())
}
unsafe fn confirm(h: HWND, msg: &str) -> bool {
    MessageBoxW(
        h,
        w(msg).as_ptr(),
        w("Pulse · HTTPS").as_ptr(),
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
    ) == IDYES
}
unsafe fn prepare(h: HWND, id: i32, url: &str) -> Result<(), &'static str> {
    let ca = if id == IMPORT {
        let Some(path) = pick(h) else { return Ok(()) };
        let ca = certificates::import(url, &path)?;
        let msg = format!(
            "{url}\n\nSHA-256:\n{}\n\n{}",
            ca.sha256,
            i18n::tr("Сверьте отпечаток CA. Доверять этому CA для указанного API?")
        );
        if !confirm(h, &msg) {
            return Ok(());
        }
        ca
    } else {
        let old = if id == RENEW { selected(url)? } else { None };
        if id == RENEW && old.is_none() {
            return Err("Создайте или выберите CA");
        }
        let keep = checked(KEEP) && old.is_none();
        let action = if old.is_some() {
            "Перевыпустить сертификат сервера с прежним CA?"
        } else {
            "Создать новый CA и сертификат сервера?"
        };
        let msg = format!(
            "{url}\n\n{}\n{}\n{}",
            i18n::tr(action),
            i18n::tr("Файл mihomo.key будет записан без пароля в отдельную папку."),
            if keep {
                i18n::tr("Ключ CA будет защищён Windows для вашей учётной записи.")
            } else if old.is_none() {
                i18n::tr("Ключ CA не сохранится. Для нового выпуска потребуется новый CA.")
            } else {
                "".into()
            }
        );
        if !confirm(h, &msg) {
            return Ok(());
        }
        let (ca, dir) = certificates::export(&config::root(), url, old.as_ref(), keep)?;
        let msg=format!("{}\n\n{}\n\n{}",i18n::tr("Сертификаты готовы. Инструкция в README.txt."),dir.display(),i18n::tr("Передайте серверу только mihomo.crt и mihomo.key. Удалите копию ключа с ПК после переноса. Открыть папку?"));
        if confirm(h, &msg) {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                h,
                w("open").as_ptr(),
                w(&dir.to_string_lossy()).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
        }
        ca
    };
    FORM.with_borrow_mut(|f| f.tls.ca = Some(ca));
    status(h, "CA выбран", GREEN);
    Ok(())
}
pub unsafe fn command(h: HWND, id: i32) {
    let url = read_field(h, URL);
    if id == OPEN {
        if !matches!(crate::endpoint::endpoint(&url), Ok((_, _, true))) {
            status(h, crate::endpoint::BAD_URL, RED);
            return;
        }
        KillTimer(h, 1);
        FORM.with_borrow_mut(|f| {
            f.request = None;
            f.tls.editing = true;
        });
        reset(h);
        for n in URL..=VERIFY {
            if n != CLOSE {
                ShowWindow(GetDlgItem(h, n), SW_HIDE);
            }
        }
    } else if !active() {
        return;
    }
    status(h, "", SOFT);
    match id {
        SYSTEM => FORM.with_borrow_mut(|f| f.tls.local ^= true),
        KEEP => FORM.with_borrow_mut(|f| f.tls.keep ^= true),
        IMPORT | GENERATE | RENEW if !checked(SYSTEM) => {
            if let Err(e) = prepare(h, id, &url) {
                status(h, e, RED);
            }
        }
        DONE => {
            page(h, false);
            return;
        }
        _ => (),
    }
    refresh(h);
    if id == OPEN {
        SetFocus(GetDlgItem(h, SYSTEM));
    }
}
