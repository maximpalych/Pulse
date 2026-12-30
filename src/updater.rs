use super::*;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use windows_sys::Win32::UI::Controls::Dialogs::*;

// Portable and installed copies can coexist. An unrelated unins000.exe
// beside a portable copy must never redirect its update to the installed one.
fn registered_here(dir: &std::path::Path, location: &str) -> bool {
    dir.to_str()
        .is_some_and(|s| !s.is_empty() && s.eq_ignore_ascii_case(location.trim_end_matches('\\')))
}

fn installed(dir: &std::path::Path) -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let section = w(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{A7A2067C-7F2C-4D22-ABE8-021F11E49F0D}_is1",
    );
    let mut value = vec![0u16; 32768];
    let mut bytes = (value.len() * 2) as u32;
    // SAFETY: byte count matches the allocated UTF-16 output and no pointers escape.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            section.as_ptr(),
            w("InstallLocation").as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            value.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return false;
    }
    let n = value.iter().position(|v| *v == 0).unwrap_or(value.len());
    String::from_utf16(&value[..n]).is_ok_and(|s| registered_here(dir, &s))
}

#[test]
fn separate_portable_from_installed_copy() {
    let dir = std::path::Path::new(r"C:\Apps\Pulse");
    assert!(registered_here(dir, r"c:\Apps\Pulse\"));
    assert!(!registered_here(dir, r"C:\Apps\Pulse-Portable"));
    assert!(!registered_here(dir, ""));
}

// SAFETY: valid UI owner. The picker borrows its title, filter and path buffer synchronously.
unsafe fn install(h: HWND) -> Result<(), &'static str> {
    let mut buf = vec![0u16; 32768];
    let title = w(&i18n::tr("Выберите Pulse-update.json на локальном диске"));
    let filter = w("Pulse-update.json\0Pulse-update.json\0");
    let mut of: OPENFILENAMEW = zeroed();
    of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    of.hwndOwner = h;
    of.lpstrFile = buf.as_mut_ptr();
    of.nMaxFile = buf.len() as u32;
    of.lpstrFilter = filter.as_ptr();
    of.lpstrTitle = title.as_ptr();
    of.Flags = OFN_EXPLORER
        | OFN_NOCHANGEDIR
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_DONTADDTORECENT
        | OFN_NODEREFERENCELINKS;
    if GetOpenFileNameW(&mut of) == 0 {
        return Ok(());
    }
    let n = buf.iter().position(|v| *v == 0).unwrap_or(buf.len());
    let path = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..n]));
    let package = update::open(&path)?;
    confirm_package(h, &package).map(|_| ())
}

// SAFETY: caller provides the UI owner and retains the locked, validated Package
// during the dialog and ShellExecuteW. All arguments are nul-terminated UTF-16.
pub(super) unsafe fn confirm_package(
    h: HWND,
    package: &update::Package,
) -> Result<bool, &'static str> {
    let heading = w(&format!(
        "Pulse {} → {}",
        env!("CARGO_PKG_VERSION"),
        package.version
    ));
    let message = if config::get().appearance.english {
        "Pulse will close. Only run this installer if you trust its source. SHA-256 matches the local manifest but cannot verify the publisher.\n\nContinue?"
    } else {
        "Pulse закроется. Запускайте установщик только из доверенного источника. SHA-256 совпадает с локальным описанием, но не подтверждает издателя.\n\nПродолжить?"
    };
    let question = w(&format!("{}\n\n{}", package.path.display(), message));
    if MessageBoxW(
        h,
        question.as_ptr(),
        heading.as_ptr(),
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
    ) != IDYES
    {
        return Ok(false);
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_owned()))
        .ok_or("Не найден путь программы")?;
    let local = !installed(&dir);
    let work_dir = w(dir.to_str().ok_or("Не найден путь программы")?);
    let params = w(&format!(
        "/DIR=\"{}\" /PULSEUPDATE=1 {}",
        dir.display(),
        if local { "/PULSELOCAL=1 /NOICONS" } else { "" }
    ));
    let exe = package
        .path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    if ShellExecuteW(
        h,
        w("open").as_ptr(),
        exe.as_ptr(),
        params.as_ptr(),
        work_dir.as_ptr(),
        SW_SHOWNORMAL,
    ) as isize
        <= 32
    {
        return Err("Не удалось запустить установщик");
    }
    PostMessageW(h, WM_APP + 4, 0, 0);
    Ok(true)
}
// SAFETY: called only by the owner thread with its live tray window.
pub unsafe fn choose(h: HWND) {
    if let Err(e) = install(h) {
        MessageBoxW(
            h,
            w(&i18n::tr(e)).as_ptr(),
            w("Pulse").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
