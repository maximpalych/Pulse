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
const ROUTER_TLS: i32 = 101;
pub const HOST: i32 = 102;
pub const USER: i32 = 103;
pub const FILE: i32 = 104;
const RETURN: i32 = 105;
pub const RUN: i32 = 106;
const PICK_KEY: i32 = 107;
pub const API: i32 = 108;
pub const APPLY: i32 = 109;

#[derive(Default)]
pub struct State {
    editing: bool,
    pub local: bool,
    pub ca: Option<config::LocalCa>,
    keep: bool,
    admin: bool,
    confirm_api: bool,
    job: Option<mpsc::Receiver<Result<config::LocalCa, &'static str>>>,
}

pub fn controls() -> [(i32, &'static str, i32, i32, i32, i32); 16] {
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
        (ROUTER_TLS, "На MikroTik", 276, 275, 200, 38),
        (HOST, "", 34, 161, 442, 32),
        (USER, "", 34, 231, 442, 32),
        (FILE, "", 34, 301, 315, 32),
        (PICK_KEY, "Обзор…", 354, 296, 122, 42),
        (API, "", 34, 211, 442, 32),
        (APPLY, "Продолжить", 190, 465, 286, 46),
        (RETURN, "Назад", 34, 465, 140, 46),
        (RUN, "Настроить HTTPS", 190, 465, 286, 46),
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
    FORM.with_borrow_mut(|f| {
        f.tls.editing = false;
        f.tls.admin = false;
        f.tls.confirm_api = false;
    });
    ip::hide(h, tls::HOST);
    for id in OPEN..=APPLY {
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
        let admin = FORM.with_borrow(|f| f.tls.admin);
        let ask = FORM.with_borrow(|f| f.tls.confirm_api);
        for id in SYSTEM..=APPLY {
            let visible = if ask {
                matches!(id, API | APPLY | RETURN)
            } else if admin {
                (HOST..=PICK_KEY).contains(&id)
            } else {
                match id {
                    SYSTEM | DONE => true,
                    RENEW => renew,
                    HOST..=APPLY => false,
                    _ => local,
                }
            };
            EnableWindow(GetDlgItem(h, id), (!busy()) as i32);
            ShowWindow(GetDlgItem(h, id), if visible { SW_SHOW } else { SW_HIDE });
            InvalidateRect(GetDlgItem(h, id), null(), 0);
        }
        if admin && !ask {
            ip::show(h, HOST, true)
        } else {
            ip::hide(h, HOST)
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
    if FORM.with_borrow(|f| f.tls.confirm_api) {
        line(168, "Ключ API для проверки HTTPS (необязательно)");
        line(269, "Без ключа Pulse проверит TLS и ответ защищённого API.");
        line(300, "Ключ можно указать позже при подключении.");
    } else if FORM.with_borrow(|f| f.tls.admin) {
        line(132, "IP роутера · порт SSH (по умолчанию 22)");
        ip::paint(dc, HOST);
        line(202, "Администратор SSH");
        line(272, "Закрытый ключ SSH");
        line(349, "Отдельный вход для настройки. Данные не сохраняются.");
        line(374, "В URL Mihomo укажите IP контейнера, а не роутера.");
    } else if checked(SYSTEM) {
        line(198, "Сертификат проверяет Windows.");
        line(227, "Pulse не меняет системное хранилище.");
    } else {
        FORM.with_borrow(|f| {
            if let Some(ca) = &f.tls.ca {
                line(287, "CA · SHA-256");
                if ca.sha256.len() == 64 && ca.sha256.is_ascii() {
                    line(317, &ca.sha256[..32]);
                    line(339, &ca.sha256[32..]);
                }
            } else {
                line(287, "Выберите CA");
            }
        });
        line(370, "Доверие действует только для этого адреса Mihomo.");
        line(393, "Сохраните профиль после проверки подключения.");
    }
    FORM.with_borrow(|f| {
        let message = i18n::tr(&f.status);
        let mut lines = message.splitn(2, ". ");
        label(
            dc,
            34,
            414,
            476,
            14,
            f.color,
            false,
            0,
            lines.next().unwrap_or_default(),
        );
        if let Some(detail) = lines.next() {
            label(dc, 34, 437, 476, 14, f.color, false, 0, detail);
        }
    });
}
unsafe fn pick(h: HWND, ssh: bool) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let filter = w(if ssh {
        "OpenSSH (*.*)\0*.*\0"
    } else {
        "CA (*.crt;*.cer;*.pem;*.der)\0*.crt;*.cer;*.pem;*.der\0"
    });
    let initial = std::env::var_os("USERPROFILE")
        .map(|v| PathBuf::from(v).join(".ssh"))
        .filter(|p| ssh && p.is_dir())
        .map(|p| w(&p.to_string_lossy()));
    let mut of: OPENFILENAMEW = zeroed();
    of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    of.hwndOwner = h;
    of.lpstrFile = buf.as_mut_ptr();
    of.nMaxFile = buf.len() as u32;
    of.lpstrFilter = filter.as_ptr();
    if let Some(dir) = &initial {
        of.lpstrInitialDir = dir.as_ptr();
    }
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
pub unsafe fn pick_key(h: HWND, id: i32) {
    if let Some(path) = pick(h, true) {
        if let Some(s) = path.to_str() {
            SetWindowTextW(GetDlgItem(h, id), w(s).as_ptr());
            SendMessageW(GetDlgItem(h, id), EM_SETSEL, s.encode_utf16().count(), -1);
            SendMessageW(
                GetDlgItem(h, id),
                windows_sys::Win32::UI::Controls::EM_SCROLLCARET,
                0,
                0,
            );
        }
    }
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
        let Some(path) = pick(h, false) else {
            return Ok(());
        };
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
        ip::hide(h, URL);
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
        ROUTER_TLS if !checked(SYSTEM) => FORM.with_borrow_mut(|f| f.tls.admin = true),
        PICK_KEY => pick_key(h, FILE),
        RETURN => {
            FORM.with_borrow_mut(|f| {
                if f.tls.confirm_api {
                    f.tls.confirm_api = false
                } else {
                    f.tls.admin = false
                }
            });
            SetWindowTextW(GetDlgItem(h, API), w("").as_ptr());
        }
        RUN | APPLY if FORM.with_borrow(|f| f.tls.admin) => {
            if let Err(e) = start(h, url, id) {
                status(h, e, RED)
            }
        }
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
    if id == ROUTER_TLS {
        ip::focus(h, HOST);
    }
    if id == RUN && FORM.with_borrow(|f| f.tls.confirm_api) {
        SetFocus(GetDlgItem(h, API));
    }
    if id == OPEN {
        SetFocus(GetDlgItem(h, SYSTEM));
    }
}
pub fn busy() -> bool {
    FORM.with_borrow(|f| f.tls.job.is_some())
}
unsafe fn start(h: HWND, url: String, id: i32) -> Result<(), &'static str> {
    let address = read_field(h, HOST);
    let (host, port) = address.split_once(':').unwrap_or((&address, "22"));
    let login = config::SshKeyLogin {
        host: host.into(),
        port: port.parse().unwrap_or(0),
        user: read_field(h, USER),
        identity: read_field(h, FILE),
    };
    login.validate()?;
    if id == RUN {
        FORM.with_borrow_mut(|f| f.tls.confirm_api = true);
        SetWindowTextW(GetDlgItem(h, API), w(&read_field(h, KEY)).as_ptr());
        return Ok(());
    }
    if !FORM.with_borrow(|f| f.tls.confirm_api) {
        return Ok(());
    }
    let key = zeroize::Zeroizing::new(read_field(h, API));
    let prompt=format!("{}@{} → {url}\n\n{}",login.user,address,i18n::tr("Выпустить новый CA и сертификат на MikroTik, перенести ключ сервера без пароля, обновить YAML и Mount Lists и перезапустить mihomo-mikrotik? Соединения прервутся. Прежние файлы останутся на диске."));
    if !confirm(h, &prompt) {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    if SetTimer(h, 4, 200, None) == 0 {
        return Err("Ошибка команды RouterOS");
    }
    FORM.with_borrow_mut(|f| f.tls.job = Some(rx));
    status(h, "Настраиваем HTTPS. Не закрывайте Pulse.", GREEN);
    std::thread::spawn(move || {
        let _ = tx.send(crate::router_tls::deploy(&login, &url, &key, |id| {
            let prompt = format!(
                "{id}\n{url}\n\n{}",
                i18n::tr("Найден незавершённый выпуск. Продолжить с этой парой сертификатов?")
            );
            confirm(null_mut(), &prompt)
        }));
    });
    Ok(())
}
pub unsafe fn poll(h: HWND) {
    let result = FORM.with_borrow(|f| f.tls.job.as_ref().map(|rx| rx.try_recv()));
    let result = match result {
        Some(Ok(r)) => r,
        Some(Err(mpsc::TryRecvError::Disconnected)) => Err("Ошибка команды RouterOS"),
        _ => return,
    };
    KillTimer(h, 4);
    FORM.with_borrow_mut(|f| f.tls.job = None);
    match result {
        Ok(ca) => {
            let key = zeroize::Zeroizing::new(read_field(h, API));
            SetWindowTextW(GetDlgItem(h, KEY), w(&key).as_ptr());
            SetWindowTextW(GetDlgItem(h, API), w("").as_ptr());
            FORM.with_borrow_mut(|f| {
                f.tls.ca = Some(ca);
                f.tls.admin = false;
                f.tls.confirm_api = false;
            });
            status(
                h,
                if key.is_empty() {
                    "TLS проверен. Введите ключ API при подключении."
                } else {
                    "HTTPS проверен. Подключитесь и сохраните профиль."
                },
                GREEN,
            );
        }
        Err(e) => {
            status(h, e, RED);
            MessageBoxW(
                h,
                w(&i18n::tr(e)).as_ptr(),
                w("Pulse · MikroTik").as_ptr(),
                MB_ICONERROR,
            );
        }
    }
    refresh(h);
}
