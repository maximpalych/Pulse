//! A single controller trust anchor. No machine store or external tools.
use crate::{
    config::{self, LocalCa},
    endpoint, update,
};
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa,
    Issuer, KeyPair, KeyUsagePurpose,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use time::{Duration, OffsetDateTime};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "Нужен один действующий корневой сертификат CA";
const FAILED: &str = "Не удалось выпустить сертификат";
const STORAGE: &str = "Не удалось безопасно сохранить сертификаты";
const LIMIT: usize = 64 * 1024;

fn fingerprint(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        write!(&mut hex, "{b:02x}").unwrap();
    }
    hex
}

fn parse(der: &[u8]) -> Result<x509_parser::certificate::X509Certificate<'_>> {
    if der.is_empty() || der.len() > LIMIT {
        return Err(INVALID);
    }
    let (tail, cert) = x509_parser::parse_x509_certificate(der).map_err(|_| INVALID)?;
    if !tail.is_empty()
        || !cert.is_ca()
        || cert.issuer() != cert.subject()
        || !cert.validity().is_valid()
        || cert
            .extended_key_usage()
            .map_err(|_| INVALID)?
            .is_some_and(|k| !k.value.any && !k.value.server_auth)
        || cert
            .key_usage()
            .map_err(|_| INVALID)?
            .is_some_and(|k| !k.value.key_cert_sign())
        || cert.verify_signature(None).is_err()
    {
        return Err(INVALID);
    }
    Ok(cert)
}

fn target(url: &str) -> Result<(&str, u16)> {
    let (host, port, tls) = endpoint::endpoint(url)?;
    if !tls || rustls::pki_types::ServerName::try_from(host).is_err() {
        return Err(endpoint::BAD_URL);
    }
    Ok((host, port))
}

pub fn validate(ca: &LocalCa, url: &str) -> Result<()> {
    target(url)?;
    if ca.url != url || ca.sha256 != fingerprint(&ca.der) {
        return Err("Сертификат привязан к другому адресу");
    }
    parse(&ca.der)?;
    Ok(())
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let dir = path.parent().ok_or(STORAGE)?;
    let _locks = update::local_dirs(dir).ok_or(STORAGE)?;
    let (mut file, len) = update::regular(path).ok_or(STORAGE)?;
    if !(1..=LIMIT as u64).contains(&len) {
        return Err(INVALID);
    }
    let mut buf = vec![0; len as usize];
    file.read_exact(&mut buf).map_err(|_| STORAGE)?;
    Ok(buf)
}

pub fn import(url: &str, path: &Path) -> Result<LocalCa> {
    target(url)?;
    let bytes = read(path)?;
    let der = if bytes.first() == Some(&0x30) {
        bytes
    } else {
        let text = std::str::from_utf8(&bytes).map_err(|_| INVALID)?.trim();
        if !text.starts_with("-----BEGIN CERTIFICATE-----")
            || !text.ends_with("-----END CERTIFICATE-----")
            || text.matches("-----BEGIN").count() != 1
            || text.matches("-----END").count() != 1
        {
            return Err(INVALID);
        }
        pem::parse(text).map_err(|_| INVALID)?.into_contents()
    };
    from_der(url, der)
}

pub(crate) fn from_der(url: &str, der: Vec<u8>) -> Result<LocalCa> {
    target(url)?;
    parse(&der)?;
    Ok(LocalCa {
        url: url.into(),
        sha256: fingerprint(&der),
        der,
    })
}

fn params(name: &str, days: i64) -> CertificateParams {
    let now = OffsetDateTime::now_utc();
    let mut p = CertificateParams::default();
    p.not_before = now - Duration::minutes(5);
    p.not_after = now + Duration::days(days);
    p.distinguished_name = DistinguishedName::new();
    p.distinguished_name.push(DnType::CommonName, name);
    p
}

fn make_ca(url: &str) -> Result<(LocalCa, KeyPair)> {
    let key = KeyPair::generate().map_err(|_| FAILED)?;
    let mut p = params("Pulse Mihomo Local CA", 3650);
    p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let der = p.self_signed(&key).map_err(|_| FAILED)?.der().to_vec();
    Ok((
        LocalCa {
            url: url.into(),
            sha256: fingerprint(&der),
            der,
        },
        key,
    ))
}

fn issue(host: &str, ca: &LocalCa, key: KeyPair) -> Result<(String, Zeroizing<String>)> {
    let root = parse(&ca.der)?;
    if root.public_key().subject_public_key.data.as_ref() != key.public_key_raw() {
        return Err(FAILED);
    }
    let issuer = Issuer::from_ca_cert_der(&ca.der.as_slice().into(), key).map_err(|_| FAILED)?;
    let mut p = params("Mihomo API", 365);
    p.not_after = p.not_after.min(root.validity().not_after.to_datetime());
    p.subject_alt_names = CertificateParams::new(vec![host.to_owned()])
        .map_err(|_| FAILED)?
        .subject_alt_names;
    p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let leaf = KeyPair::generate().map_err(|_| FAILED)?;
    let cert = p.signed_by(&leaf, &issuer).map_err(|_| FAILED)?;
    Ok((cert.pem(), Zeroizing::new(leaf.serialize_pem())))
}

// Create with a protected DACL from the outset. Only the owner and SYSTEM
// inherit access. Never reuse an existing export directory.
fn private_dir(path: &Path) -> Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::CreateDirectoryW,
    };
    let acl = crate::w("D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)");
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut descriptor = null_mut();
    // SAFETY: both UTF-16 arrays are nul terminated. The descriptor stays
    // alive for the synchronous CreateDirectoryW call and is freed once.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            acl.as_ptr(),
            1,
            &mut descriptor,
            null_mut(),
        ) == 0
        {
            return Err(STORAGE);
        }
        let attrs = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let ok = CreateDirectoryW(name.as_ptr(), &attrs);
        LocalFree(descriptor);
        if ok == 0 {
            return Err(STORAGE);
        }
    }
    Ok(())
}

fn write(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| STORAGE)?;
    if file.write_all(data).and_then(|_| file.sync_all()).is_err() {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(STORAGE);
    }
    Ok(())
}

fn backup(root: &Path, ca: &LocalCa) -> PathBuf {
    root.join(format!("issuer-{}.dpapi", fingerprint(&ca.der)))
}
pub fn can_renew(ca: &LocalCa) -> bool {
    backup(&config::root(), ca).is_file()
}

pub fn export(
    root: &Path,
    url: &str,
    renew: Option<&LocalCa>,
    keep: bool,
) -> Result<(LocalCa, PathBuf)> {
    let (host, port) = target(url)?;
    let _locks = update::local_dirs(root).ok_or(STORAGE)?;
    let (ca, key) = if let Some(ca) = renew {
        validate(ca, url)?;
        let mut protected = read(&backup(root, ca))?;
        let clear = Zeroizing::new(config::crypt(&mut protected, false)?);
        (
            ca.clone(),
            KeyPair::try_from(clear.as_slice()).map_err(|_| FAILED)?,
        )
    } else {
        make_ca(url)?
    };
    let protected = if keep && renew.is_none() {
        let mut der = Zeroizing::new(key.serialize_der());
        Some(config::crypt(&mut der, true)?)
    } else {
        None
    };
    let (cert, server_key) = issue(host, &ca, key)?;
    let dir = root.join(format!("Mihomo-{}", &fingerprint(cert.as_bytes())[..16]));
    private_dir(&dir)?;
    let _dir_lock = update::local_dirs(&dir).ok_or(STORAGE)?;
    let instructions=format!(
        "Mihomo API: {url}\r\nCA SHA-256: {}\r\n\r\n\
        Copy only mihomo.crt and mihomo.key to the server. Protect the key, then delete the PC copy.\r\n\
        На сервер перенесите только mihomo.crt и mihomo.key. Ограничьте доступ к ключу и удалите копию с ПК.\r\n\
        MikroTik RouterOS 7.24 (WinBox): Files → create usb1/mihomo_certs and upload both files there. Replace usb1 with your disk.\r\n\
        MikroTik RouterOS 7.24 (WinBox): Files → создайте usb1/mihomo_certs и загрузите туда оба файла. Замените usb1 именем диска.\r\n\
        Container → Mounts → + : List = MIHOMO_TLS, Src = /usb1/mihomo_certs, Dst = /etc/mihomo/certs.\r\n\
        Stop Mihomo, append MIHOMO_TLS to Mount Lists, keep previous lists, apply and start. Skip this if already mounted.\r\n\
        Остановите Mihomo, добавьте MIHOMO_TLS к Mount Lists, сохранив прежние списки, примените и запустите. Пропустите, если уже смонтировано.\r\n\
        Edit /etc/mihomo/template/<CONFIG> if present. Use a separate port for HTTP.\r\n\
        Если есть /etc/mihomo/template/<CONFIG>, правьте этот шаблон. Для HTTP нужен отдельный порт.\r\n\r\n\
        Merge with the existing YAML, keep the API secret. Restrict access to trusted clients.\r\n\
        Объедините с текущим YAML, сохраните secret. Ограничьте доступ доверенными клиентами.\r\n\r\n\
        external-controller-tls: 0.0.0.0:{port}\r\ntls:\r\n  certificate: /etc/mihomo/certs/mihomo.crt\r\n  private-key: /etc/mihomo/certs/mihomo.key\r\n\r\n\
        Restart Mihomo and check HTTPS in Pulse. Disable remote HTTP after migration.\r\n\
        Перезапустите Mihomo и проверьте HTTPS в Pulse. После перехода отключите удалённый HTTP.\r\n",ca.sha256);
    let files = [
        (
            "ca.crt",
            pem::encode(&pem::Pem::new("CERTIFICATE", ca.der.clone())),
        ),
        ("mihomo.crt", cert),
        ("README.txt", instructions),
    ];
    let mut created = Vec::new();
    let result = (|| {
        for (name, content) in files {
            let path = dir.join(name);
            write(&path, content.as_bytes())?;
            created.push(path);
        }
        if let Some(ciphertext) = protected {
            let path = backup(root, &ca);
            write(&path, &ciphertext)?;
            created.push(path);
        }
        write(&dir.join("mihomo.key"), server_key.as_bytes())
    })();
    if let Err(e) = result {
        for path in created {
            let _ = fs::remove_file(path);
        }
        drop(_dir_lock);
        let _ = fs::remove_dir(&dir);
        return Err(e);
    }
    Ok((ca, dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "pulse-tls-{}-{}",
                std::process::id(),
                OffsetDateTime::now_utc().unix_timestamp_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    const URL: &str = "https://example.org:9443";
    #[test]
    fn export_import_and_renew() {
        let tmp = Scratch::new();
        let (ca, dir) = export(&tmp.0, URL, None, true).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        assert!(fs::read_to_string(dir.join("README.txt"))
            .unwrap()
            .contains(":9443"));
        let from_file = import(URL, &dir.join("ca.crt")).unwrap();
        assert_eq!(from_file.sha256, ca.sha256);
        let der = tmp.0.join("root.der");
        fs::write(&der, &ca.der).unwrap();
        assert_eq!(import(URL, &der).unwrap().der, ca.der);
        for filename in ["mihomo.crt", "mihomo.key", "README.txt"] {
            assert!(import(URL, &dir.join(filename)).is_err());
        }
        let cert = fs::read(dir.join("ca.crt")).unwrap();
        fs::write(&der, [cert.as_slice(), cert.as_slice()].concat()).unwrap();
        assert!(import(URL, &der).is_err());
        let (_, next) = export(&tmp.0, URL, Some(&ca), false).unwrap();
        assert_ne!(dir, next);
        assert_eq!(fs::read(next.join("ca.crt")).unwrap(), cert);
        assert_ne!(
            fs::read(next.join("mihomo.crt")).unwrap(),
            fs::read(dir.join("mihomo.crt")).unwrap()
        );
        let keyfile = backup(&tmp.0, &ca);
        let mut protected = read(&keyfile).unwrap();
        assert!(KeyPair::try_from(protected.as_slice()).is_err());
        protected[0] ^= 1;
        fs::write(&keyfile, protected).unwrap();
        assert!(export(&tmp.0, URL, Some(&ca), false).is_err());
    }
    #[test]
    fn ephemeral_issuer_and_bound_profile() {
        let tmp = Scratch::new();
        let (mut ca, _) = export(&tmp.0, URL, None, false).unwrap();
        assert!(!backup(&tmp.0, &ca).exists());
        assert!(export(&tmp.0, URL, Some(&ca), false).is_err());
        assert!(validate(&ca, "https://example.org:9444").is_err());
        assert!(validate(&ca, "https://example.com:9443").is_err());
        assert!(export(&tmp.0, &config::Config::default().url, None, true).is_err());
        let mut cfg = config::Config {
            url: URL.into(),
            mode: config::Mode::Mihomo,
            controller_ca: Some(ca.clone()),
            ..Default::default()
        };
        cfg.validate().unwrap();
        let mut bytes = serde_json::to_vec(&cfg).unwrap();
        let mut encrypted = config::crypt(&mut bytes, true).unwrap();
        let saved: config::Config =
            serde_json::from_slice(&config::crypt(&mut encrypted, false).unwrap()).unwrap();
        validate(saved.controller_ca.as_ref().unwrap(), URL).unwrap();
        cfg.url = "https://example.net".into();
        assert!(cfg.validate().is_err());
        ca.der[0] ^= 1;
        assert!(validate(&ca, URL).is_err());
    }
    #[test]
    fn issuer_validity_and_signing_permissions() {
        let key = KeyPair::generate().unwrap();
        let mut p = params("Expired", 1);
        p.not_before -= Duration::days(2);
        p.not_after -= Duration::days(2);
        p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        assert!(parse(p.self_signed(&key).unwrap().der()).is_err());
        p.not_after += Duration::days(3);
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        assert!(parse(p.self_signed(&key).unwrap().der()).is_err());
        p.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
        assert!(parse(p.self_signed(&key).unwrap().der()).is_err());
    }
}
