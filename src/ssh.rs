//! OpenWrt transport. No local listener, command interpreter on Windows or forwarded ports.
use crate::endpoint::address;
use russh::{client, keys::PublicKeyOrCertificate, ChannelMsg};
use std::{
    net::Ipv4Addr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Duration,
};
use tokio::{runtime::Runtime, time::timeout};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
type Result<T> = std::result::Result<T, &'static str>;
const LOST: &str = "Нет связи по SSH";
const CHANGED: &str = "Ключ SSH изменился. Подключение отклонено.";
const LOGIN: &str = "Проверьте пароль SSH пользователя root";
pub(super) const METRICS: &str = "Нет метрик OpenWrt. Проверьте Lua и LuCI.";
const DEADLINE: &str = "Тайм-аут SSH";
fn runtime() -> Result<&'static Runtime> {
    static RT: OnceLock<Option<Runtime>> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .ok()
    })
    .as_ref()
    .ok_or(LOST)
}
struct Verify {
    pin: Option<String>,
    seen: Arc<Mutex<String>>,
}
impl client::Handler for Verify {
    type Error = russh::Error;
    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let actual = key
            .public_key()
            .fingerprint(russh::keys::ssh_key::HashAlg::Sha256)
            .to_string();
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = actual.clone();
        Ok(self.pin.as_ref() == Some(&actual))
    }
}
fn file(ip: Ipv4Addr) -> std::path::PathBuf {
    crate::config::root().join(format!("ssh-{ip}.pin"))
}
async fn connect(
    ip: Ipv4Addr,
    pin: Option<String>,
    seen: Arc<Mutex<String>>,
) -> Result<client::Handle<Verify>> {
    let expected = pin.clone();
    let mut cfg = client::Config::default();
    cfg.keepalive_interval = Some(Duration::from_secs(8));
    cfg.keepalive_max = 2;
    cfg.inactivity_timeout = Some(Duration::from_secs(90));
    timeout(
        Duration::from_secs(6),
        client::connect(
            Arc::new(cfg),
            (ip, 22),
            Verify {
                pin,
                seen: seen.clone(),
            },
        ),
    )
    .await
    .map_err(|_| DEADLINE)?
    .map_err(|_| {
        let actual = seen.lock().unwrap_or_else(|e| e.into_inner());
        if actual.is_empty() || expected.as_ref() == Some(&*actual) {
            LOST
        } else {
            CHANGED
        }
    })
}
// A first connection only reads the fingerprint. No credentials are sent until the user accepts.
pub fn trust(url: &str) -> Result<()> {
    let ip = address(url).ok_or(LOST)?;
    let path = file(ip);
    if path.exists() {
        return Ok(());
    }
    let seen = Arc::new(Mutex::new(String::new()));
    let _ = runtime()?.block_on(connect(ip, None, seen.clone()));
    let pin = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if pin.is_empty() {
        return Err(LOST);
    }
    let msg = format!(
        "{ip}\n\n{pin}\n\n{}",
        crate::i18n::tr("Сверьте отпечаток SSH с ключом роутера. Доверять этому ключу?")
    );
    // SAFETY: synchronous, unowned prompt. Both strings outlive MessageBoxW.
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            crate::w(&msg).as_ptr(),
            crate::w("Pulse · SSH").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_SETFOREGROUND,
        )
    };
    if answer != IDYES {
        return Err("Подключение отменено");
    }
    let _locks = crate::update::local_dirs(&crate::config::root()).ok_or(CHANGED)?;
    use std::io::Write;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(pin.as_bytes()))
        .map_err(|_| "Не удалось сохранить отпечаток SSH")
}
// Local cancellation (including timeout) must retire this transport. Older
// requests only invalidate their own session, never a newer connection.
struct Pending<'a>(Option<&'a AtomicBool>);
impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if let Some(healthy) = self.0 {
            healthy.store(false, Ordering::Release);
        }
    }
}
struct Session {
    healthy: AtomicBool,
    ip: Ipv4Addr,
    pin: String,
    credential: String,
    handle: client::Handle<Verify>,
}
#[cfg(test)]
pub(crate) fn drop_test_session(url: &str, key: &str) {
    let rt = runtime().unwrap();
    let old = rt.block_on(session(address(url).unwrap(), key)).unwrap();
    rt.block_on(async {
        old.handle
            .disconnect(russh::Disconnect::ByApplication, "test", "")
            .await
            .unwrap();
        for _ in 0..50 {
            if old.handle.is_closed() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    });
    assert!(old.handle.is_closed());
}

fn read_pin(path: &std::path::Path) -> Result<String> {
    use std::io::Read;
    let _locks = crate::update::local_dirs(path.parent().ok_or(CHANGED)?).ok_or(CHANGED)?;
    let (mut f, n) = crate::update::regular(path).ok_or("Подтвердите ключ SSH в настройках")?;
    // SHA256: plus the 43 unpadded base64 bytes of a SHA-256 fingerprint.
    if n != 50 {
        return Err(CHANGED);
    }
    let mut bytes = [0; 50];
    f.read_exact(&mut bytes).map_err(|_| CHANGED)?;
    if !bytes.starts_with(b"SHA256:")
        || !bytes[7..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"+/".contains(c))
    {
        return Err(CHANGED);
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| CHANGED)
}

async fn session(ip: Ipv4Addr, password: &str) -> Result<Arc<Session>> {
    static CACHE: tokio::sync::Mutex<Option<Arc<Session>>> = tokio::sync::Mutex::const_new(None);
    if password.is_empty() {
        return Err(LOGIN);
    }
    let pin = read_pin(&file(ip))?;
    let mut current = CACHE.lock().await;
    if let Some(s) = current.as_ref() {
        if s.ip == ip
            && s.pin == pin
            && s.credential == password
            && s.healthy.load(Ordering::Acquire)
            && !s.handle.is_closed()
        {
            return Ok(s.clone());
        }
    }
    let mut handle = connect(ip, Some(pin.clone()), Default::default()).await?;
    if !handle
        .authenticate_password("root", password)
        .await
        .map_err(|_| LOST)?
        .success()
    {
        return Err(LOGIN);
    }
    let active = Arc::new(Session {
        healthy: AtomicBool::new(true),
        ip,
        pin,
        credential: password.into(),
        handle,
    });
    *current = Some(active.clone());
    Ok(active)
}
async fn execute(
    ip: Ipv4Addr,
    password: &str,
    command: &str,
    input: &[u8],
    failure: &'static str,
) -> Result<Vec<u8>> {
    if crate::lifecycle::stopping() {
        return Err(LOST);
    }
    let connection = session(ip, password).await?;
    let mut pending = Pending(Some(&connection.healthy));
    let handle = &connection.handle;
    let mut channel = handle.channel_open_session().await.map_err(|_| LOST)?;
    if crate::lifecycle::stopping() {
        return Err(LOST);
    }
    channel.exec(true, command).await.map_err(|_| LOST)?;
    if !input.is_empty() {
        channel.data(input).await.map_err(|_| LOST)?;
    }
    channel.eof().await.map_err(|_| LOST)?;
    let mut out = Vec::new();
    let mut exit = None;
    while let Some(m) = channel.wait().await {
        match m {
            ChannelMsg::Data { data } => {
                if out.len() + data.len() > 8 * 1024 * 1024 {
                    return Err(failure);
                }
                out.extend_from_slice(&data);
            }
            ChannelMsg::ExitStatus { exit_status } => exit = Some(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    let status = exit.ok_or(LOST)?;
    pending.0 = None;
    if status == 0 {
        Ok(out)
    } else {
        Err(failure)
    }
}
pub(crate) fn exec(
    url: &str,
    key: &str,
    command: &str,
    input: &[u8],
    seconds: u64,
) -> Result<Vec<u8>> {
    run(url, key, command, input, seconds, METRICS)
}
pub(super) fn run(
    url: &str,
    password: &str,
    command: &str,
    input: &[u8],
    seconds: u64,
    failure: &'static str,
) -> Result<Vec<u8>> {
    let ip = address(url).ok_or(LOST)?;
    runtime()?.block_on(async {
        timeout(
            Duration::from_secs(seconds),
            execute(ip, password, command, input, failure),
        )
        .await
        .map_err(|_| DEADLINE)?
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_session_is_retired_only_after_transport_failure() {
        let healthy = AtomicBool::new(true);
        {
            let mut guard = Pending(Some(&healthy));
            guard.0 = None;
        }
        assert!(healthy.load(Ordering::Acquire));
        let rt = runtime().unwrap();
        rt.block_on(async {
            let timed = timeout(Duration::from_millis(5), async {
                let _guard = Pending(Some(&healthy));
                std::future::pending::<()>().await;
            })
            .await;
            assert!(timed.is_err());
        });
        assert!(!healthy.load(Ordering::Acquire));
    }
    #[test]
    fn pin_is_bounded_and_rejects_multiple_links() {
        let dir = std::env::temp_dir().join(format!("pulse-pin-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.pin");
        let pin = format!("SHA256:{}", "a".repeat(43));
        std::fs::write(&path, &pin).unwrap();
        assert_eq!(read_pin(&path), Ok(pin));
        let alias = dir.join("alias.pin");
        std::fs::hard_link(&path, &alias).unwrap();
        assert!(read_pin(&path).is_err());
        std::fs::remove_file(alias).unwrap();
        for bad in [vec![0; 50], vec![0; 65536]] {
            std::fs::write(&path, bad).unwrap();
            assert!(read_pin(&path).is_err());
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn only_private_ips() {
        for s in [
            "ssh://example.org",
            "ssh://127.0.0.1",
            "ssh://root@host",
            "ssh://host:22",
            "ssh://[::1]",
            "http://example.org",
            "ssh://192.0.2.1",
        ] {
            assert!(!crate::endpoint::is_ssh(s))
        }
        let ip = Ipv4Addr::new(192, 168, 1, 1);
        assert_eq!(address(&ip.to_string()), Some(ip));
        assert_eq!(address(&format!("ssh://{ip}")), Some(ip));
    }
}
