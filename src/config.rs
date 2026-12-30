//! One encrypted profile. The controller address and key are replaced together.
use crate::w;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*, System::Registry::*};

#[derive(Clone, Serialize, Deserialize)]
pub struct Mihomo {
    pub auto_group: String,
    pub selector: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Intervals {
    pub poll_seconds: u64,
    pub tcp_seconds: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Demo,
    Mihomo,
}
impl Mode {
    pub fn name(self) -> &'static str {
        if self == Mode::Demo {
            "demo"
        } else {
            "mihomo"
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Monitor {
    pub temp_c: u64,
    pub ram_mb: u64,
    pub disk_pct: u64,
    pub latency_ms: u64,
    pub site_seconds: u64,
    pub notify_wan: bool,
    pub notify_vpn: bool,
    pub notify_router: bool,
    pub notify_sites: bool,
    pub services: Vec<String>,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            temp_c: 85,
            ram_mb: 12,
            disk_pct: 90,
            latency_ms: 1000,
            site_seconds: 180,
            notify_wan: true,
            notify_vpn: true,
            notify_router: true,
            notify_sites: false,
            services: Vec::new(),
        }
    }
}
impl Monitor {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(50..=100).contains(&self.temp_c) {
            return Err("Температура от 50 до 100 °C");
        }
        if !(1..=4096).contains(&self.ram_mb) {
            return Err("Свободная память от 1 до 4096 МиБ");
        }
        if !(50..=99).contains(&self.disk_pct) {
            return Err("Заполнение диска от 50 до 99%");
        }
        if !(100..=10000).contains(&self.latency_ms) {
            return Err("Задержка от 100 до 10000 мс");
        }
        if !(60..=3600).contains(&self.site_seconds) {
            return Err("Проверка своих сайтов каждые 60–3600 с");
        }
        if self.services.len() > 12 {
            return Err("Можно выбрать до 12 сервисов");
        }
        let mut names = std::collections::HashSet::new();
        let mut domains = std::collections::HashSet::new();
        for row in &self.services {
            if row.chars().any(char::is_control) {
                return Err("Недопустимый символ в названии");
            }
            let name = if let Some((name, host)) = row.split_once('=') {
                let host = host.trim().to_ascii_lowercase();
                if !crate::endpoint::public_domain(&host) {
                    return Err("Введите домен без пути, например example.org");
                }
                if !domains.insert(host) {
                    return Err("Домен уже добавлен");
                }
                name.trim()
            } else {
                row.trim()
            };
            if name.is_empty() || name.chars().count() > 32 {
                return Err("Название сервиса от 1 до 32 символов");
            }
            if !names.insert(name.to_lowercase()) {
                return Err("Названия сервисов должны отличаться");
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Appearance {
    pub english: bool,
    pub light: bool,
    pub scale: u32,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            english: false,
            light: false,
            scale: 100,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct SshKeyLogin {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub identity: String,
}

impl SshKeyLogin {
    pub fn validate(&self) -> Result<(), &'static str> {
        if crate::endpoint::address(&self.host).is_none() || self.port == 0 {
            return Err("Укажите локальный IPv4 и порт SSH");
        }
        if self.user.trim().is_empty()
            || self.user.len() > 128
            || self.user.chars().any(char::is_control)
        {
            return Err("Укажите пользователя SSH");
        }
        if !valid_identity(&self.identity) {
            return Err("Проверьте файл SSH-ключа");
        }
        Ok(())
    }
}

// Legacy profiles contain a basename relative to ~/.ssh. A picker selection
// is an absolute drive path. Never resolve relative directories, UNC or ADS.
fn valid_identity(name: &str) -> bool {
    let b = name.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\') {
        return name.encode_utf16().count() < 32767
            && name[3..].split(['\\', '/']).all(|part| {
                !part.is_empty()
                    && !part.ends_with(['.', ' '])
                    && !part
                        .chars()
                        .any(|c| c.is_control() || "<>:\"|?*".contains(c))
            });
    }
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LocalCa {
    pub url: String,
    pub der: Vec<u8>,
    pub sha256: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default)]
    pub monitor: Monitor,
    pub mode: Mode,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller_ca: Option<LocalCa>,
    pub mihomo: Mihomo,
    pub intervals: Intervals,
    pub notifications: bool,
    pub autostart: bool,
    pub stale_seconds: u64,
    pub router_url: String,
    pub router_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routeros: Option<SshKeyLogin>,
    pub wan: String,
    pub lan: String,
    pub tcp_enabled: bool,
    #[serde(default)]
    pub ssh_backups: bool,
    pub read_only: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            monitor: Monitor::default(),
            mode: Mode::Demo,
            url: "http://127.0.0.1:9090".into(),
            controller_ca: None,
            mihomo: Mihomo {
                auto_group: "Auto".into(),
                selector: "Mode".into(),
            },
            intervals: Intervals {
                poll_seconds: 10,
                tcp_seconds: 180,
            },
            notifications: true,
            autostart: false,
            stale_seconds: 390,
            router_url: String::new(),
            router_key: String::new(),
            routeros: None,
            wan: "eth1".into(),
            lan: "lan1".into(),
            tcp_enabled: false,
            ssh_backups: false,
            read_only: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Telemetry {
    Disabled,
    Demo,
    OpenWrtSsh,
    RouterOs,
    Adapter,
}

impl Config {
    pub fn demo(&self) -> bool {
        self.mode == Mode::Demo
    }
    pub fn telemetry(&self) -> Telemetry {
        if self.demo() {
            Telemetry::Demo
        } else if self.routeros.is_some() {
            Telemetry::RouterOs
        } else if self.router_url.is_empty() {
            Telemetry::Disabled
        } else if crate::endpoint::is_ssh(&self.router_url) {
            Telemetry::OpenWrtSsh
        } else {
            Telemetry::Adapter
        }
    }
    pub fn has_router(&self) -> bool {
        self.telemetry() != Telemetry::Disabled
    }
    pub fn ssh(&self) -> bool {
        !self.demo() && crate::endpoint::is_ssh(&self.url)
    }
    pub fn control(&self) -> bool {
        self.demo() || (!self.read_only && !self.mihomo.selector.is_empty())
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        self.monitor.validate()?;
        if !matches!(self.appearance.scale, 80 | 90 | 100 | 110 | 125 | 150) {
            return Err("Недопустимый масштаб интерфейса");
        }
        if !self.demo() && !(60..=3600).contains(&self.intervals.tcp_seconds) {
            return Err("Интервал TCP от 60 до 3600 секунд");
        }
        if !(2..=3600).contains(&self.intervals.poll_seconds) {
            return Err("Интервал от 2 до 3600 секунд");
        }
        if !self.demo() {
            crate::endpoint::validate_url(&self.url)?;
            if let Some(ca) = &self.controller_ca {
                if ca.url != self.url || !crate::endpoint::endpoint(&self.url)?.2 {
                    return Err("Сертификат привязан к другому адресу");
                }
            }
            if self.has_router() {
                if let Some(connection) = &self.routeros {
                    if self.ssh()
                        || !self.router_url.is_empty()
                        || !self.router_key.is_empty()
                        || self.tcp_enabled
                        || self.ssh_backups
                    {
                        return Err("Несовместимые настройки RouterOS");
                    }
                    connection.validate()?;
                } else {
                    crate::endpoint::validate_url(&self.router_url)?;
                }
                if (self.ssh() || crate::endpoint::is_ssh(&self.router_url))
                    && self.url != self.router_url
                {
                    return Err("Адрес SSH не совпадает");
                }
                if self.wan.is_empty() || self.lan.is_empty() || self.wan == self.lan {
                    return Err("Нужны разные имена WAN и LAN");
                }
            } else if self.tcp_enabled {
                return Err("Сначала подключите OpenWrt");
            }
            if self.read_only && (!self.mihomo.selector.is_empty() || self.autostart) {
                return Err("Профиль разрешает только просмотр");
            }
            if self.mihomo.auto_group.trim().is_empty() {
                return Err("Выберите группу");
            }
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
struct Saved {
    config: Config,
    key: String,
}
static SESSION: OnceLock<Saved> = OnceLock::new();
static FIRST: OnceLock<bool> = OnceLock::new();
pub fn first_run() -> bool {
    FIRST.get().copied().unwrap_or(true)
}
pub fn get() -> &'static Config {
    &SESSION
        .get_or_init(|| Saved {
            config: Config::default(),
            key: String::new(),
        })
        .config
}
pub fn secret() -> Result<String, &'static str> {
    SESSION
        .get()
        .map(|s| s.key.clone())
        .ok_or("Профиль ещё не загружен")
}
pub(crate) fn root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|dir| dir.join("Pulse"))
        .unwrap_or_default()
}
const PROFILE_DIR_ERROR: &str = "Не удалось открыть папку Pulse. Закройте другие копии программы и повторите запуск. Проверьте права на папки Pulse и PulsePreview03 в %LOCALAPPDATA%.";
const PROFILE_CONFLICT: &str = "В %LOCALAPPDATA% уже есть папка Pulse без профиля. Прежние данные остались в PulsePreview03. Сохраните обе папки и освободите имя Pulse перед повторным запуском.";

// One same-volume rename preserves DPAPI blobs, pins, history and archives.
// Never merge independent profiles or replace a directory created concurrently.
fn prepare_root(dest: &std::path::Path) -> Result<(), &'static str> {
    use std::{fs, os::windows::ffi::OsStrExt};
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    let parent = dest.parent().ok_or(PROFILE_DIR_ERROR)?;
    let _parent = crate::update::local_dirs(parent).ok_or(PROFILE_DIR_ERROR)?;
    let old = parent.join("PulsePreview03");
    let exists = |path: &std::path::Path| match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(PROFILE_DIR_ERROR),
    };
    if exists(dest)? {
        let _dest = crate::update::local_dirs(dest).ok_or(PROFILE_DIR_ERROR)?;
        if !exists(&dest.join("profile.dpapi"))? && exists(&old)? {
            let _old = crate::update::local_dirs(&old).ok_or(PROFILE_DIR_ERROR)?;
            if exists(&old.join("profile.dpapi"))? {
                return Err(PROFILE_CONFLICT);
            }
        }
        return Ok(());
    }
    if exists(&old)? {
        // Release the no-delete directory handle before moving the folder.
        drop(crate::update::local_dirs(&old).ok_or(PROFILE_DIR_ERROR)?);
        let wide = |p: &std::path::Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let from = wide(&old);
        let to = wide(dest);
        // SAFETY: both UTF-16 paths are terminated and live through the call.
        if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
            return Err(PROFILE_DIR_ERROR);
        }
    } else {
        fs::create_dir(dest).map_err(|_| PROFILE_DIR_ERROR)?;
    }
    crate::update::local_dirs(dest).ok_or(PROFILE_DIR_ERROR)?;
    Ok(())
}

pub fn profile() -> PathBuf {
    root().join(if get().demo() { "demo" } else { "mihomo-local" })
}
const PROFILE_LIMIT: usize = 1024 * 1024;

pub(crate) fn crypt(buf: &mut [u8], encrypt: bool) -> Result<Vec<u8>, &'static str> {
    if buf.is_empty() || buf.len() > PROFILE_LIMIT {
        return Err("Некорректный размер профиля");
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: buf.len() as _,
        pbData: buf.as_mut_ptr(),
    };
    unsafe {
        let mut out = std::mem::zeroed();
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(if encrypt {
                "Windows не смогла защитить профиль"
            } else {
                "Не удалось расшифровать профиль в этой учётной записи Windows"
            });
        }
        if out.pbData.is_null() || out.cbData == 0 || out.cbData as usize > PROFILE_LIMIT {
            LocalFree(out.pbData.cast());
            return Err("Некорректный размер профиля");
        }
        // DPAPI owns a writable, nonempty output buffer until LocalFree.
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = bytes.to_vec();
        bytes.fill(0);
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}
fn read_profile(reader: impl std::io::Read) -> Result<Vec<u8>, &'static str> {
    use std::io::Read;
    let mut bytes = Vec::new();
    reader
        .take(PROFILE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Нет доступа к файлу профиля")?;
    if bytes.len() > PROFILE_LIMIT {
        return Err("Некорректный размер профиля");
    }
    Ok(bytes)
}

#[test]
fn profile_size_is_bounded_before_decryption() {
    assert!(read_profile(vec![1; PROFILE_LIMIT + 1].as_slice()).is_err());
    let bytes = vec![1; PROFILE_LIMIT];
    assert_eq!(read_profile(bytes.as_slice()).unwrap(), bytes);
}

fn load() -> Result<Option<Saved>, &'static str> {
    let file = match std::fs::File::open(root().join("profile.dpapi")) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Нет доступа к файлу профиля"),
    };
    let mut bytes = read_profile(file)?;
    let mut clear = crypt(&mut bytes, false)?;
    let saved = serde_json::from_slice::<Saved>(&clear);
    clear.fill(0);
    let saved = saved.map_err(|_| "Профиль повреждён")?;
    saved.config.validate()?;
    Ok(Some(saved))
}
pub fn init() -> Result<(), String> {
    let mut prepared = prepare_root(&root());
    if std::env::args().any(|a| a == "--tray") {
        for seconds in [1, 2, 4] {
            if prepared != Err(PROFILE_DIR_ERROR) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(seconds));
            prepared = prepare_root(&root());
        }
    }
    prepared?;
    let demo = std::env::args().any(|a| a == "--demo");
    let mut loaded = if demo {
        Ok(Some(Saved {
            config: Config::default(),
            key: String::new(),
        }))
    } else {
        load()
    };
    if loaded.is_err() && std::env::args().any(|a| a == "--tray") {
        for seconds in [1, 2, 4, 8] {
            std::thread::sleep(std::time::Duration::from_secs(seconds));
            loaded = load();
            if loaded.is_ok() {
                break;
            }
        }
    }
    // Never open a blank setup wizard over a profile that failed to load.
    let existing = loaded?;
    let _ = FIRST.set(existing.is_none());
    if let Some(mut s) = existing {
        if s.config.ssh() && s.config.router_url == s.config.url {
            s.config.router_key = s.key.clone();
        }
        if !demo && s.config.autostart && !s.config.read_only {
            if let Ok(cmd) = startup_command() {
                // A failed migration must not prevent use of the existing profile.
                let _ = startup_name(RUN_PATH, APPROVED, &cmd);
            }
        }
        let _ = SESSION.set(s);
    }
    std::fs::create_dir_all(profile()).map_err(|e| e.to_string())
}
fn startup_command() -> Result<String, &'static str> {
    let exe = std::env::current_exe().map_err(|_| "Не найден путь программы")?;
    Ok(format!(r#""{}" --tray"#, exe.display()))
}
const RUN_NAME: &str = "Pulse";
const LEGACY_RUN: &str = "PulsePreview03";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const STARTUP_ERROR: &str = "Не удалось изменить автозапуск Pulse";
const RUN_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn run_entry(path: &[u16], name: &[u16]) -> Result<Option<Vec<u16>>, &'static str> {
    let mut value = vec![0u16; 32768];
    let mut bytes = (value.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match status {
        0 => {
            value.truncate(bytes as usize / 2);
            Ok(Some(value))
        }
        2 => Ok(None),
        _ => Err(STARTUP_ERROR),
    }
}
// Do not rename a registration with a Windows-managed startup decision.
fn startup_name(
    location: &str,
    approved: &str,
    command: &str,
) -> Result<&'static str, &'static str> {
    let path = w(location);
    let legacy = w(LEGACY_RUN);
    let cmd = w(command);
    let current = run_entry(&path, &w(RUN_NAME))?;
    if run_entry(&path, &legacy)?.as_ref() != Some(&cmd) {
        return Ok(RUN_NAME);
    }
    for name in [&legacy, &w(RUN_NAME)] {
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w(approved).as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if status != 2 {
            return Ok(LEGACY_RUN);
        }
    }
    if current.as_ref().is_some_and(|v| v != &cmd) {
        return Ok(LEGACY_RUN);
    }
    if current.is_none() {
        startup_at(location, RUN_NAME, command, true)?;
    }
    if let Err(e) = startup_at(location, LEGACY_RUN, command, false) {
        if current.is_none() {
            startup_at(location, RUN_NAME, command, false)?;
        }
        return Err(e);
    }
    Ok(RUN_NAME)
}

fn startup_at(
    location: &str,
    entry: &str,
    command: &str,
    enable: bool,
) -> Result<(), &'static str> {
    let path = w(location);
    let name = w(entry);
    let value = w(command);
    // Installed and portable copies share a Run key. Never delete another copy's entry.
    if !enable && run_entry(&path, &name)?.as_ref() != Some(&value) {
        return Ok(());
    }
    let status = unsafe {
        if enable {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr())
        }
    };
    if status == 0 || (!enable && status == 2) {
        Ok(())
    } else {
        Err(STARTUP_ERROR)
    }
}

#[test]
fn isolated_autostart_round_trip() {
    struct Key(Vec<u16>);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                RegDeleteKeyW(HKEY_CURRENT_USER, self.0.as_ptr());
            }
        }
    }
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let location = format!(r"Software\PulseTest-{}-{ns}", std::process::id());
    let path = Key(w(&location));
    let name = w(RUN_NAME);
    let command = startup_command().unwrap();
    assert!(command.starts_with('"') && command.ends_with("\" --tray"));
    assert_eq!(run_entry(&path.0, &name), Ok(None));
    let old_name = w(LEGACY_RUN);
    let approved = format!(r"{location}-decisions");
    let decisions = Key(w(&approved));
    startup_at(&location, LEGACY_RUN, &command, true).unwrap();
    startup_at(&approved, LEGACY_RUN, "managed", true).unwrap();
    assert_eq!(startup_name(&location, &approved, &command), Ok(LEGACY_RUN));
    assert_eq!(run_entry(&path.0, &name), Ok(None));
    drop(decisions);
    assert_eq!(startup_name(&location, &approved, "other"), Ok(RUN_NAME));
    assert_eq!(run_entry(&path.0, &old_name), Ok(Some(w(&command))));
    assert_eq!(startup_name(&location, &approved, &command), Ok(RUN_NAME));
    assert_eq!(run_entry(&path.0, &old_name), Ok(None));
    assert_eq!(startup_name(&location, &approved, &command), Ok(RUN_NAME));
    assert_eq!(run_entry(&path.0, &name), Ok(Some(w(&command))));
    // A replacement failure must not discard the entry of a different copy.
    let temp = std::env::temp_dir().join(format!("pulse-registry-test-{ns}"));
    std::fs::create_dir(&temp).unwrap();
    let blocked = temp.join("profile.dpapi");
    std::fs::create_dir(&blocked).unwrap();
    assert!(replace_profile(&temp, b"blocked", &location, "another copy", true, false).is_err());
    assert_eq!(run_entry(&path.0, &name), Ok(Some(w(&command))));
    std::fs::remove_dir(blocked).unwrap();
    std::fs::remove_dir(temp).unwrap();
    startup_at(&location, RUN_NAME, "another copy", false).unwrap();
    assert_eq!(run_entry(&path.0, &name), Ok(Some(w(&command))));
    startup_at(&location, RUN_NAME, &command, false).unwrap();
    assert_eq!(run_entry(&path.0, &name), Ok(None));
    startup_at(&location, RUN_NAME, &command, false).unwrap();
}
pub fn save(mut config: Config, mut key: String) -> Result<(), &'static str> {
    if config.demo() {
        config.controller_ca = None;
        config.routeros = None;
        key.clear();
        config.router_key.clear();
        config.router_url.clear();
        config.tcp_enabled = false;
        config.intervals.tcp_seconds = 180;
        config.url = Config::default().url;
        config.mihomo = Config::default().mihomo;
    }
    if !config.demo() && get().demo() && config.intervals.tcp_seconds < 60 {
        config.intervals.tcp_seconds = 180;
    }
    if config.router_url.is_empty() {
        config.router_key.clear();
        config.tcp_enabled = false;
    }
    if config.ssh() && config.router_url == config.url {
        config.router_key.clear();
    } else {
        config.ssh_backups = false;
    }
    config.validate()?;
    let auto = config.autostart;
    let mut body =
        serde_json::to_vec(&Saved { config, key }).map_err(|_| "Ошибка формата профиля")?;
    let bytes = crypt(&mut body, true);
    body.fill(0);
    let bytes = bytes?;
    let was_auto = get().autostart;
    let cmd = if auto || was_auto {
        startup_command()?
    } else {
        String::new()
    };
    replace_profile(&root(), &bytes, RUN_PATH, &cmd, auto, was_auto)
}

// Keep the path anchored while writing. Never truncate a pre-existing temp
// file. If replacement fails, restore the actual prior Run entry, which can
// point to another copy of Pulse.
fn replace_profile(
    dir: &std::path::Path,
    bytes: &[u8],
    location: &str,
    command: &str,
    auto: bool,
    was_auto: bool,
) -> Result<(), &'static str> {
    use std::io::Write;
    const WRITE: &str = "Не удалось записать профиль";
    let _guard = crate::update::local_dirs(dir).ok_or(WRITE)?;
    let tmp = dir.join(format!("profile-{}.tmp", std::process::id()));
    let mut file = std::fs::File::create_new(&tmp).map_err(|_| WRITE)?;
    let result = (|| {
        let written = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        written.map_err(|_| WRITE)?;
        let previous = if auto || was_auto {
            let entry = startup_name(location, APPROVED, command)?;
            let prior = run_entry(&w(location), &w(entry))?;
            if auto && prior.as_ref().is_some_and(|v| v != &w(command)) {
                return Err(STARTUP_ERROR);
            }
            startup_at(location, entry, command, auto)?;
            Some((entry, prior))
        } else {
            None
        };
        if std::fs::rename(&tmp, dir.join("profile.dpapi")).is_err() {
            if let Some((entry, prior)) = previous {
                let current = run_entry(&w(location), &w(entry))?;
                if current == auto.then(|| w(command)) {
                    match prior {
                        None => startup_at(location, entry, command, false)?,
                        Some(value) => {
                            let old =
                                String::from_utf16(value.strip_suffix(&[0]).unwrap_or(&value))
                                    .map_err(|_| STARTUP_ERROR)?;
                            startup_at(location, entry, &old, true)?;
                        }
                    }
                }
            }
            return Err("Не удалось заменить профиль");
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

#[test]
fn profile_write_keeps_prior_files_on_failure() {
    let dir = std::env::temp_dir().join(format!("pulse-profile-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let tmp = dir.join(format!("profile-{}.tmp", std::process::id()));
    let dest = dir.join("profile.dpapi");
    std::fs::write(&tmp, b"other").unwrap();
    let save = || replace_profile(&dir, b"new", "", "", false, false);
    assert!(save().is_err());
    assert_eq!(std::fs::read(&tmp).unwrap(), b"other");
    std::fs::remove_file(&tmp).unwrap();
    std::fs::create_dir(&dest).unwrap();
    assert!(save().is_err());
    assert!(!tmp.exists());
    std::fs::remove_dir(&dest).unwrap();
    save().unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), b"new");
    std::fs::remove_file(dest).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn migrate_complete_profile_once() {
    use std::fs;
    let base = std::env::temp_dir().join(format!("pulse-migration-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let old = base.join("PulsePreview03");
    let new = base.join("Pulse");
    let mut plain = b"fixture only".to_vec();
    let encrypted = crypt(&mut plain, true).unwrap();
    let nested = "mihomo-local/backups-test";
    fs::create_dir_all(old.join(nested)).unwrap();
    fs::create_dir(old.join("disable-github-checks")).unwrap();
    fs::write(old.join("profile.dpapi"), &encrypted).unwrap();
    let files = [
        "ssh-test.pin",
        "mihomo-local/events.txt",
        "mihomo-local/backups-test/file.cms",
    ];
    for name in files {
        fs::write(old.join(name), name).unwrap();
    }
    use std::os::windows::fs::OpenOptionsExt;
    let guard = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(old.join("profile.dpapi"))
        .unwrap();
    assert_eq!(prepare_root(&new), Err(PROFILE_DIR_ERROR));
    assert!(!new.exists());
    drop(guard);
    fs::create_dir(&new).unwrap();
    fs::write(new.join("keep"), b"keep").unwrap();
    assert_eq!(prepare_root(&new), Err(PROFILE_CONFLICT));
    assert_eq!(fs::read(new.join("keep")).unwrap(), b"keep");
    assert_eq!(fs::read(old.join("profile.dpapi")).unwrap(), encrypted);
    fs::remove_file(new.join("keep")).unwrap();
    fs::remove_dir(&new).unwrap();
    prepare_root(&new).unwrap();
    assert!(!old.exists());
    fs::create_dir(&old).unwrap();
    fs::write(old.join("profile.dpapi"), b"second").unwrap();
    prepare_root(&new).unwrap();
    let mut bytes = fs::read(new.join("profile.dpapi")).unwrap();
    assert_eq!(bytes, encrypted);
    assert_eq!(crypt(&mut bytes, false).unwrap(), plain);
    assert_eq!(fs::read(old.join("profile.dpapi")).unwrap(), b"second");
    for name in files {
        assert_eq!(fs::read(new.join(name)).unwrap(), name.as_bytes());
        fs::remove_file(new.join(name)).unwrap();
    }
    for folder in [&old, &new] {
        fs::remove_file(folder.join("profile.dpapi")).unwrap();
    }
    for dir in [
        new.join(nested),
        new.join("mihomo-local"),
        new.join("disable-github-checks"),
        new.clone(),
        old,
    ] {
        fs::remove_dir(dir).unwrap();
    }
    prepare_root(&new).unwrap();
    assert!(new.is_dir());
    fs::remove_dir(new).unwrap();
    fs::remove_dir(base).unwrap();
}

#[test]
fn encrypted_roundtrip() {
    let mut p = b"test-pulse-01".to_vec();
    let mut b = crypt(&mut p, true).unwrap();
    assert_ne!(b, p);
    assert_eq!(crypt(&mut b, false).unwrap(), p);
    b[0] ^= 1;
    assert!(crypt(&mut b, false).is_err());
}
#[test]
fn isolated() {
    assert!(profile().ends_with("Pulse/demo"));
    let mut cfg = Config {
        mode: Mode::Mihomo,
        ..Config::default()
    };
    cfg.mihomo.selector.clear();
    assert!(!cfg.control());
}

#[test]
fn upgrade_existing_profile() {
    let mut json = serde_json::to_value(Config::default()).unwrap();
    json.as_object_mut().unwrap().remove("monitor");
    let mut cfg: Config = serde_json::from_value(json).unwrap();
    assert_eq!(cfg.monitor, Monitor::default());
    cfg.mode = Mode::Mihomo;
    cfg.monitor.services = vec!["Сайт=example.org".into(), "GitHub".into()];
    cfg.intervals.tcp_seconds = 240;
    cfg.monitor.temp_c = 79;
    cfg.monitor.notify_sites = true;
    cfg.validate().unwrap();
    let mut encrypted = crypt(&mut serde_json::to_vec(&cfg).unwrap(), true).unwrap();
    let read: Config = serde_json::from_slice(&crypt(&mut encrypted, false).unwrap()).unwrap();
    assert_eq!(read.monitor, cfg.monitor);
    assert_eq!(read.intervals.tcp_seconds, 240);
}
#[test]
fn reject_invalid_preferences() {
    let mut cfg = Config::default();
    for row in [
        "=example.org",
        "A=127.0.0.1",
        "A=server.local",
        "A=x.org/path",
        "=x",
        "A=example.org?x",
        "A=example.org=bad",
    ] {
        cfg.monitor.services = vec![row.into()];
        assert!(cfg.validate().is_err());
    }
    cfg.monitor.services = vec!["GitHub".into(), "github".into()];
    assert!(cfg.validate().is_err());
    cfg.monitor.services = vec!["A=example.org".into(), "B=EXAMPLE.ORG".into()];
    assert!(cfg.validate().is_err());
    cfg.monitor.services = (1..=13).map(|i| i.to_string()).collect();
    assert!(cfg.validate().is_err());
    cfg.monitor.services.clear();
    cfg.monitor.temp_c = 101;
    assert!(cfg.validate().is_err());
    cfg.monitor.temp_c = 85;
    cfg.mode = Mode::Mihomo;
    cfg.intervals.tcp_seconds = 59;
    assert!(cfg.validate().is_err());
}

#[test]
fn appearance_upgrade_and_round_trip() {
    let mut profile = serde_json::to_value(Config::default()).unwrap();
    profile.as_object_mut().unwrap().remove("appearance");
    let mut old: Config = serde_json::from_value(profile).unwrap();
    assert_eq!(old.appearance, Appearance::default());
    for scale in [80, 90, 100, 110, 125, 150] {
        old.appearance = Appearance {
            english: true,
            light: true,
            scale,
        };
        old.validate().unwrap();
        let parsed: Config = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(parsed.appearance, old.appearance);
    }
    old.appearance.scale = 0;
    assert!(old.validate().is_err());
}

#[test]
fn routeros_is_independent_of_the_controller() {
    let host = [192u8, 168, 1, 1].map(|v| v.to_string()).join(".");
    let cfg = Config {
        mode: Mode::Mihomo,
        url: "https://example.org".into(),
        routeros: Some(SshKeyLogin {
            host: host.clone(),
            port: 2222,
            user: "reader".into(),
            identity: "monitor_key".into(),
        }),
        ..Default::default()
    };
    cfg.validate().unwrap();
    let saved = serde_json::to_value(&cfg).unwrap();
    assert_eq!(saved["router_url"], "");
    assert_eq!(saved["router_key"], "");
    let restored: Config = serde_json::from_value(saved).unwrap();
    assert_eq!(restored.telemetry(), Telemetry::RouterOs);
    assert!(restored.has_router() && !restored.ssh());
    assert_eq!(restored.routeros.unwrap().port, 2222);
    for bad in [
        Config {
            url: host,
            ..cfg.clone()
        },
        Config {
            router_url: "https://example.org".into(),
            ..cfg.clone()
        },
        Config {
            tcp_enabled: true,
            ..cfg.clone()
        },
        Config {
            ssh_backups: true,
            ..cfg.clone()
        },
    ] {
        assert!(bad.validate().is_err());
    }
    let mut login = cfg.routeros.unwrap();
    login.identity = r"D:\Мои ключи\router key".into();
    login.validate().unwrap();
    for bad in [
        "",
        "..",
        "../test",
        r"..\key",
        "key:stream",
        r"\\server\key",
        r"D:relative",
        r"D:\key:stream",
        r"D:\..\key",
        r"\\?\D:\key",
    ] {
        login.identity = bad.into();
        assert!(login.validate().is_err());
    }
}

#[test]
fn legacy_telemetry_roundtrip() {
    let mut cfg = Config::default();
    let check = |c: &Config, source| {
        let saved = serde_json::to_vec(c).unwrap();
        let restored: Config = serde_json::from_slice(&saved).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored.telemetry(), source);
        assert_eq!(restored.has_router(), source != Telemetry::Disabled);
        assert_eq!(restored.ssh(), source == Telemetry::OpenWrtSsh);
    };
    check(&cfg, Telemetry::Demo);
    cfg.mode = Mode::Mihomo;
    check(&cfg, Telemetry::Disabled);
    cfg.router_url = "https://example.org".into();
    check(&cfg, Telemetry::Adapter);
    cfg.url = [192u8, 168, 1, 1].map(|v| v.to_string()).join(".");
    cfg.router_url.clone_from(&cfg.url);
    check(&cfg, Telemetry::OpenWrtSsh);
}

#[test]
fn no_mixed_ssh_and_cgi_secret() {
    let addr = [192u8, 168, 1, 1].map(|v| v.to_string()).join(".");
    let mut cfg = Config {
        mode: Mode::Mihomo,
        url: addr.clone(),
        router_url: "https://example.org".into(),
        ..Config::default()
    };
    assert!(cfg.validate().is_err());
    cfg.router_url = addr;
    cfg.validate().unwrap();
    cfg.url = "https://example.org".into();
    assert!(cfg.validate().is_err());
}
