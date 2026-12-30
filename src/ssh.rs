//! Shared SSH transport. Separate host pins and credentials per backend.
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
#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    ip: Ipv4Addr,
    port: u16,
    routeros: bool,
}
impl Target {
    fn openwrt(url: &str) -> Result<Self> {
        Ok(Self {
            ip: address(url).ok_or(LOST)?,
            port: 22,
            routeros: false,
        })
    }
    fn routeros(c: &crate::config::SshKeyLogin) -> Result<Self> {
        c.validate()?;
        Ok(Self {
            ip: address(&c.host).ok_or(LOST)?,
            port: c.port,
            routeros: true,
        })
    }
    fn file(self) -> std::path::PathBuf {
        crate::config::root().join(if self.routeros {
            format!("routeros-{}-{}.pin", self.ip, self.port)
        } else {
            format!("ssh-{}.pin", self.ip)
        })
    }
}
async fn connect(
    target: Target,
    pin: Option<String>,
    seen: Arc<Mutex<String>>,
) -> Result<client::Handle<Verify>> {
    let expected = pin.clone();
    let mut cfg = client::Config::default();
    // Keep the original Ed25519 / AEAD offer for OpenWrt. RouterOS may also
    // negotiate RSA-SHA2 and AES-CTR. Never offer the legacy ssh-rsa signature.
    cfg.preferred.key.to_mut().retain(|alg| match alg {
        russh::keys::ssh_key::Algorithm::Rsa { hash } => target.routeros && hash.is_some(),
        _ => true,
    });
    if !target.routeros {
        cfg.preferred.cipher = std::borrow::Cow::Borrowed(&[
            russh::cipher::CHACHA20_POLY1305,
            russh::cipher::AES_256_GCM,
        ]);
    }
    cfg.keepalive_interval = Some(Duration::from_secs(8));
    cfg.keepalive_max = 2;
    cfg.inactivity_timeout = Some(Duration::from_secs(90));
    timeout(
        Duration::from_secs(6),
        client::connect(
            Arc::new(cfg),
            (target.ip, target.port),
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
    trust_target(Target::openwrt(url)?)
}
pub fn trust_routeros(c: &crate::config::SshKeyLogin) -> Result<()> {
    trust_target(Target::routeros(c)?)
}
fn trust_target(target: Target) -> Result<()> {
    let path = target.file();
    if path.exists() {
        return Ok(());
    }
    let seen = Arc::new(Mutex::new(String::new()));
    let _ = runtime()?.block_on(connect(target, None, seen.clone()));
    let pin = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if pin.is_empty() {
        return Err(LOST);
    }
    let msg = format!(
        "{}:{}\n\n{pin}\n\n{}",
        target.ip,
        target.port,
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
    target: Target,
    pin: String,
    credential: Credential,
    handle: client::Handle<Verify>,
}
#[cfg(test)]
pub(crate) fn drop_test_session(url: &str, key: &str) {
    let rt = runtime().unwrap();
    let old = rt
        .block_on(session(
            Target::openwrt(url).unwrap(),
            Credential::Password(key.into()),
        ))
        .unwrap();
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

#[derive(PartialEq, Eq)]
enum Credential {
    Password(String),
    Key {
        user: String,
        filename: String,
        digest: [u8; 32],
    },
}
const BAD_KEY: &str = "Проверьте файл SSH-ключа";
fn read_key(filename: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut path = std::path::PathBuf::from(filename);
    if !path.is_absolute() {
        path = std::path::PathBuf::from(std::env::var_os("USERPROFILE").ok_or(BAD_KEY)?)
            .join(".ssh")
            .join(path);
    }
    let _locks = crate::update::local_dirs(path.parent().ok_or(BAD_KEY)?).ok_or(BAD_KEY)?;
    let (mut file, len) = crate::update::regular(&path).ok_or(BAD_KEY)?;
    if !(1..=65536).contains(&len) {
        return Err(BAD_KEY);
    }
    let mut buffer = vec![0; len as usize];
    file.read_exact(&mut buffer).map_err(|_| BAD_KEY)?;
    Ok(buffer)
}
async fn session(target: Target, credential: Credential) -> Result<Arc<Session>> {
    static CACHE: tokio::sync::Mutex<Option<Arc<Session>>> = tokio::sync::Mutex::const_new(None);
    if matches!(&credential,Credential::Password(p) if p.is_empty()) {
        return Err(LOGIN);
    }
    let pin = read_pin(&target.file())?;
    let mut current = CACHE.lock().await;
    if let Some(s) = current.as_ref() {
        if s.target == target
            && s.pin == pin
            && s.credential == credential
            && s.healthy.load(Ordering::Acquire)
            && !s.handle.is_closed()
        {
            return Ok(s.clone());
        }
    }
    let active = authenticate(target, credential, pin).await?;
    *current = Some(active.clone());
    Ok(active)
}
async fn authenticate(target: Target, credential: Credential, pin: String) -> Result<Arc<Session>> {
    let mut handle = connect(target, Some(pin.clone()), Default::default()).await?;
    match &credential {
        Credential::Password(password) => {
            if !handle
                .authenticate_password("root", password.as_str())
                .await
                .map_err(|_| LOST)?
                .success()
            {
                return Err(LOGIN);
            }
        }
        Credential::Key {
            user,
            filename,
            digest,
        } => {
            use sha2::{Digest, Sha256};
            let mut raw = read_key(filename)?;
            let parsed = if Sha256::digest(&raw).as_slice() == digest {
                russh::keys::PrivateKey::from_openssh(&raw)
                    .ok()
                    .filter(|key| !key.is_encrypted())
            } else {
                None
            };
            raw.fill(0);
            let key = parsed.ok_or(BAD_KEY)?;
            let hash = handle
                .best_supported_rsa_hash()
                .await
                .map_err(|_| LOST)?
                .flatten()
                .or(Some(russh::keys::ssh_key::HashAlg::Sha256));
            let signer = russh::keys::PrivateKeyWithHashAlg::new(Arc::new(key), hash);
            if !handle
                .authenticate_publickey(user.as_str(), signer)
                .await
                .map_err(|_| LOST)?
                .success()
            {
                return Err("Проверьте пользователя и ключ SSH");
            }
        }
    }
    let active = Arc::new(Session {
        healthy: AtomicBool::new(true),
        target,
        pin,
        credential,
        handle,
    });
    Ok(active)
}
async fn execute(
    target: Target,
    credential: Credential,
    command: &str,
    input: &[u8],
    failure: &'static str,
) -> Result<Vec<u8>> {
    if crate::lifecycle::stopping() {
        return Err(LOST);
    }
    let connection = session(target, credential).await?;
    run_channel(&connection, command, input, failure).await
}
async fn run_channel(
    connection: &Session,
    command: &str,
    input: &[u8],
    failure: &'static str,
) -> Result<Vec<u8>> {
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
    let target = Target::openwrt(url)?;
    runtime()?.block_on(async {
        timeout(
            Duration::from_secs(seconds),
            execute(
                target,
                Credential::Password(password.into()),
                command,
                input,
                failure,
            ),
        )
        .await
        .map_err(|_| DEADLINE)?
    })
}
pub fn routeros(c: &crate::config::SshKeyLogin, command: &'static str) -> Result<Vec<u8>> {
    let credential = key_credential(c)?;
    let target = Target::routeros(c)?;
    runtime()?.block_on(async {
        timeout(
            Duration::from_secs(12),
            execute(target, credential, command, &[], "Нет метрик RouterOS"),
        )
        .await
        .map_err(|_| DEADLINE)?
    })
}
fn key_credential(c: &crate::config::SshKeyLogin) -> Result<Credential> {
    use sha2::{Digest, Sha256};
    c.validate()?;
    let mut bytes = read_key(&c.identity)?;
    let digest = Sha256::digest(&bytes).into();
    bytes.fill(0);
    let credential = Credential::Key {
        user: c.user.clone(),
        filename: c.identity.clone(),
        digest,
    };
    Ok(credential)
}

// Administrative sessions are never put in the telemetry connection cache.
pub(crate) struct Admin(Arc<Session>);
const SFTP: &str = "Проверьте доступ SFTP на MikroTik";
impl Admin {
    fn wait<T>(f: impl std::future::Future<Output = Result<T>>) -> Result<T> {
        runtime()?.block_on(async {
            timeout(Duration::from_secs(45), f)
                .await
                .map_err(|_| DEADLINE)?
        })
    }
    pub fn check_sftp(&self) -> Result<()> {
        Self::wait(async { self.files().await?.close().await.map_err(|_| SFTP) })
    }
    pub(crate) fn login(c: &crate::config::SshKeyLogin) -> Result<Self> {
        trust_routeros(c)?;
        let target = Target::routeros(c)?;
        let pin = read_pin(&target.file())?;
        let admin = Self(Self::wait(authenticate(target, key_credential(c)?, pin))?);
        Ok(admin)
    }
    pub fn command(&self, cmd: &str) -> Result<String> {
        let bytes = Self::wait(run_channel(&self.0, cmd, &[], "Ошибка команды RouterOS"))?;
        String::from_utf8(bytes)
            .map(|s| s.trim().to_owned())
            .map_err(|_| LOST)
    }
    async fn files(&self) -> Result<russh_sftp::client::SftpSession> {
        let ch = self
            .0
            .handle
            .channel_open_session()
            .await
            .map_err(|_| LOST)?;
        ch.request_subsystem(true, "sftp").await.map_err(|_| SFTP)?;
        russh_sftp::client::SftpSession::new(ch.into_stream())
            .await
            .map_err(|_| SFTP)
    }
    pub fn download(&self, path: &str) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        use tokio::io::AsyncReadExt;
        Self::wait(async {
            let s = self.files().await?;
            let file = s.open(path).await.map_err(|_| SFTP)?;
            let mut data = zeroize::Zeroizing::new(Vec::new());
            file.take(65537)
                .read_to_end(&mut data)
                .await
                .map_err(|_| SFTP)?;
            if data.is_empty() || data.len() > 65536 {
                return Err(SFTP);
            }
            Ok(data)
        })
    }
    pub fn upload(&self, path: &str, data: &[u8]) -> Result<()> {
        use russh_sftp::protocol::OpenFlags;
        use tokio::io::AsyncWriteExt;
        Self::wait(async {
            let s = self.files().await?;
            let mut file = s
                .open_with_flags(
                    path,
                    OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
                )
                .await
                .map_err(|_| SFTP)?;
            file.write_all(data).await.map_err(|_| SFTP)?;
            file.shutdown().await.map_err(|_| SFTP)
        })?;
        if self.download(path)?.as_slice() != data {
            return Err(SFTP);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_are_separate_for_routeros_and_custom_ports() {
        let host = [192u8, 168, 1, 1].map(|v| v.to_string()).join(".");
        let old = Target::openwrt(&host).unwrap();
        let ros = Target {
            routeros: true,
            ..old
        };
        assert_eq!(
            old.file(),
            crate::config::root().join(format!("ssh-{host}.pin"))
        );
        assert_ne!(old.file(), ros.file());
        assert_ne!(ros.file(), Target { port: 2222, ..ros }.file());
    }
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
