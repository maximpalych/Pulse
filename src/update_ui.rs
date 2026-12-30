//! All dialogs and tray mutations stay on the window thread.
//! SAFETY contract for all unsafe helpers: the caller holds the live tray
//! window and optional menu on the owner thread. Pointers to dialog text
//! and notification buffers are borrowed for a single synchronous call.
//! Worker threads send owned messages and never receive window handles.
use super::*;
use github_update::Release;
use std::cell::{Cell, RefCell};

pub const DAILY: usize = 797;
pub const RESULT: usize = 798;
const DAY: u32 = 86_400_000;

enum Outcome {
    Checked(Option<Release>),
    Ready(update::Package),
}
type ResultRx = mpsc::Receiver<Result<Outcome, String>>;
thread_local! {
    static JOB: RefCell<Option<ResultRx>> = const { RefCell::new(None) };
    static AVAILABLE: RefCell<Option<String>> = const { RefCell::new(None) };
    static MANUAL: Cell<bool> = const { Cell::new(false) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static DOWNLOADING: Cell<bool> = const { Cell::new(false) };
}

// Separate from the encrypted router profile. A directory marker avoids
// writing through a symlink and survives profile resets.
fn marker() -> std::path::PathBuf {
    config::root().join("disable-github-checks")
}
fn enabled() -> bool {
    automatic(config::get().demo(), &marker())
}

fn automatic(demo: bool, path: &std::path::Path) -> bool {
    !demo && matches!(path.try_exists(), Ok(false))
}
pub(super) fn disabled() -> u32 {
    if BUSY.get() {
        MF_GRAYED
    } else {
        0
    }
}

pub(super) unsafe fn append_menu(menu: HMENU) {
    if config::get().demo() {
        return;
    }
    let label = if BUSY.get() {
        i18n::tr(if DOWNLOADING.get() {
            "Загружаем обновление…"
        } else {
            "Проверяем GitHub…"
        })
        .into_owned()
    } else {
        AVAILABLE.with_borrow(|v| match v {
            Some(version) => format!("{} {}…", i18n::tr("Доступно обновление Pulse"), version),
            None => i18n::tr("Проверить обновления на GitHub").into_owned(),
        })
    };
    AppendMenuW(menu, MF_STRING | disabled(), 14, w(&label).as_ptr());
    AppendMenuW(
        menu,
        MF_STRING | if enabled() { MF_CHECKED } else { 0 },
        15,
        w(&i18n::tr("Проверять GitHub при запуске и ежедневно")).as_ptr(),
    );
}
unsafe fn info(h: HWND, s: &str) {
    MessageBoxW(
        h,
        w(&i18n::tr(s)).as_ptr(),
        w("Pulse").as_ptr(),
        MB_OK | MB_ICONINFORMATION,
    );
}
pub(super) unsafe fn startup(h: HWND) {
    if enabled() {
        SetTimer(h, DAILY, 20_000, None);
    }
}
pub(super) unsafe fn toggle(h: HWND) {
    if config::get().demo() {
        return;
    }
    let off = enabled();
    let result = if off {
        std::fs::create_dir_all(marker())
    } else {
        std::fs::remove_dir(marker())
    };
    if result.is_err() {
        info(h, "Не удалось изменить настройку обновлений.");
    } else if off {
        KillTimer(h, DAILY);
        AVAILABLE.with_borrow_mut(|v| *v = None);
    } else {
        startup(h)
    }
}
unsafe fn notify(h: HWND, version: &str) {
    if !config::get().notifications {
        return;
    }
    let mut icon: NOTIFYICONDATAW = zeroed();
    icon.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    icon.hWnd = h;
    icon.uID = 1;
    icon.uFlags = NIF_INFO;
    icon.dwInfoFlags = NIIF_INFO;
    for (a, b) in icon
        .szInfoTitle
        .iter_mut()
        .take(63)
        .zip(format!("{} {}", i18n::tr("Доступно обновление Pulse"), version).encode_utf16())
    {
        *a = b
    }
    for (a, b) in icon
        .szInfo
        .iter_mut()
        .take(255)
        .zip(i18n::tr("Для загрузки откройте меню Pulse в трее.").encode_utf16())
    {
        *a = b
    }
    Shell_NotifyIconW(NIM_MODIFY, &icon);
}

fn error_text(message: &str) -> &'static str {
    match message {
        "GitHub access limited" => {
            "GitHub ограничил доступ. Повторите проверку позже или установите обновление из файла."
        }
        "GitHub request failed" => "GitHub недоступен. Повторите попытку позже.",
        "Invalid GitHub release" => "Неверные данные релиза GitHub.",
        "Update integrity check failed" => "Обновление не прошло проверку целостности.",
        "Cannot save update" => "Не удалось сохранить обновление.",
        _ => "Не удалось проверить обновление.",
    }
}

unsafe fn run(h: HWND, release: Option<Release>) {
    let (tx, rx) = mpsc::channel();
    DOWNLOADING.set(release.is_some());
    if SetTimer(h, RESULT, 250, None) == 0
        || std::thread::Builder::new()
            .spawn(move || {
                let result = match release {
                    Some(r) => github_update::download(&r).map(Outcome::Ready),
                    None => github_update::check().map(Outcome::Checked),
                };
                if let Err(mpsc::SendError(Ok(Outcome::Ready(package)))) = tx.send(result) {
                    github_update::discard(package)
                }
            })
            .is_err()
    {
        KillTimer(h, RESULT);
        BUSY.set(false);
        if MANUAL.get() {
            info(h, error_text(""))
        }
        return;
    }
    JOB.with_borrow_mut(|job| *job = Some(rx));
}
pub(super) unsafe fn check(h: HWND, manual: bool) {
    if config::get().demo() {
        return;
    }
    if !manual {
        if !enabled() {
            KillTimer(h, DAILY);
            return;
        }
        SetTimer(h, DAILY, DAY, None);
    }
    if BUSY.replace(true) {
        return;
    }
    MANUAL.set(manual);
    run(h, None);
}
pub(super) unsafe fn finish(h: HWND) {
    let Some(result) = JOB.with_borrow(|job| job.as_ref().map(|rx| rx.try_recv())) else {
        return;
    };
    let result = match result {
        Ok(v) => v,
        Err(mpsc::TryRecvError::Empty) => return,
        Err(mpsc::TryRecvError::Disconnected) => Err(String::new()),
    };
    JOB.with_borrow_mut(|job| *job = None);
    KillTimer(h, RESULT);
    let manual = MANUAL.get();
    match result {
        Ok(Outcome::Checked(Some(r))) if manual || enabled() => {
            let changed = AVAILABLE
                .with_borrow_mut(|v| v.replace(r.version.clone()).as_ref() != Some(&r.version));
            if manual {
                let question = i18n::tr(
                    "Скачать установщик с GitHub? Перед установкой Pulse запросит подтверждение.",
                );
                let title = format!("Pulse {} → {}", env!("CARGO_PKG_VERSION"), r.version);
                if MessageBoxW(
                    h,
                    w(&question).as_ptr(),
                    w(&title).as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) == IDYES
                {
                    run(h, Some(r));
                    return;
                }
            } else if changed {
                notify(h, &r.version)
            }
        }
        Ok(Outcome::Checked(None)) => {
            AVAILABLE.with_borrow_mut(|v| *v = None);
            if manual {
                info(h, "Установлена актуальная версия Pulse.")
            }
        }
        Ok(Outcome::Ready(package)) => {
            let launch = updater::confirm_package(h, &package);
            if launch != Ok(true) {
                github_update::discard(package)
            }
            if let Err(e) = launch {
                info(h, e)
            }
        }
        Err(e) if manual => info(h, error_text(&e)),
        _ => {}
    }
    BUSY.set(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_demo_and_persisted_opt_out() {
        let marker = std::env::temp_dir().join(format!("pulse-auto-test-{}", std::process::id()));
        assert!(!automatic(true, &marker));
        assert!(automatic(false, &marker));
        std::fs::create_dir(&marker).unwrap();
        assert!(!automatic(false, &marker));
        std::fs::remove_dir(&marker).unwrap();
        assert!(automatic(false, &marker));
    }

    #[test]
    fn unknown_error_details_are_not_displayed() {
        assert_eq!(error_text("unexpected remote response"), error_text(""));
        assert_ne!(error_text("GitHub request failed"), error_text(""));
    }
}
