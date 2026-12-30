//! Direct controller access. A request never follows redirects or relaxes TLS validation.
use crate::config::{self, LocalCa};
#[cfg(test)]
use crate::endpoint::validate_url;
use crate::endpoint::{endpoint, public_domain, segment};
use crate::w;
use serde_json::Value;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};

const BAD_API: &str = "Некорректный ответ Mihomo";
const NO_GROUP: &str = "Нет групп Mihomo";
const TIMEOUT: &str = "Тайм-аут Mihomo";
const MAX_BODY: usize = 8 * 1024 * 1024;

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: sole owner of a non-null synchronous WinHTTP handle.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn last_error() -> &'static str {
    // SAFETY: reads only the calling thread error immediately after failure.
    match unsafe { GetLastError() } {
        ERROR_WINHTTP_TIMEOUT => TIMEOUT,
        ERROR_WINHTTP_SECURE_FAILURE => "Ошибка сертификата TLS",
        ERROR_WINHTTP_NAME_NOT_RESOLVED => "Не найден адрес Mihomo",
        _ => "Нет связи с Mihomo",
    }
}
fn handle(raw: *mut c_void) -> Result<Handle, &'static str> {
    if raw.is_null() {
        Err(last_error())
    } else {
        Ok(Handle(raw))
    }
}
fn ensure(ok: i32) -> Result<(), &'static str> {
    if ok == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

fn request(
    url: &str,
    key: &str,
    change: Option<(&str, &str)>,
    ca: Option<&LocalCa>,
) -> Result<Vec<u8>, &'static str> {
    let (method, path, body) = match change {
        Some((group, name)) => (
            "PUT",
            format!("/proxies/{}", segment(group)?),
            serde_json::json!({"name":name}).to_string(),
        ),
        None => ("GET", "/proxies".to_owned(), String::new()),
    };
    if let Some(ca) = ca {
        return private_https(ca, url, key, method, &path, &body);
    }
    send(url, key, method, &path, &body, 4500)
}

// Reuse Pulse's ring backend on both Windows targets. It supports conventional
// TLS 1.2/1.3, without hybrid post-quantum key exchange.
#[expect(
    deprecated,
    reason = "ring is the existing Windows SSH and certificate backend"
)]
pub(crate) fn crypto_provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    rustls::crypto::ring::default_provider().into()
}

// Only controller requests can enter this path. One agent per request keeps
// the connection pool and trust store isolated from concurrent settings probes.
fn private_https(
    ca: &LocalCa,
    url: &str,
    key: &str,
    method: &str,
    path: &str,
    body: &str,
) -> Result<Vec<u8>, &'static str> {
    use ureq::tls::{Certificate, RootCerts, TlsConfig};
    crate::certificates::validate(ca, url)?;
    if key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Некорректный ключ");
    }
    let tls = TlsConfig::builder()
        .unversioned_rustls_crypto_provider(crypto_provider())
        .root_certs(RootCerts::from([Certificate::from_der(&ca.der).to_owned()]))
        .build();
    let agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(12)))
        .timeout_connect(Some(Duration::from_secs(3)))
        .build()
        .new_agent();
    let uri = format!("{}{path}", url.trim_end_matches('/'));
    let mut req = ureq::http::Request::builder()
        .method(method)
        .uri(uri)
        .header("Content-Type", "application/json");
    if !key.is_empty() {
        req = req.header("Authorization", format!("Bearer {key}"));
    }
    let req = req.body(body).map_err(|_| BAD_API)?;
    let mut response = agent.run(req).map_err(|e| match e {
        ureq::Error::Timeout(_) => TIMEOUT,
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) => "Ошибка сертификата TLS",
        _ => "Нет связи с Mihomo",
    })?;
    check_status(response.status().as_u16() as u32, method)?;
    if method == "PUT" {
        return Ok(Vec::new());
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_BODY as u64)
        .read_to_vec()
        .map_err(|e| match e {
            ureq::Error::BodyExceedsLimit(_) => "Ответ больше 8 МиБ",
            ureq::Error::Timeout(_) => TIMEOUT,
            _ => BAD_API,
        })
}

fn check_status(status: u32, method: &str) -> Result<(), &'static str> {
    match status {
        200..=299 if method == "PUT" => Ok(()),
        200 => Ok(()),
        401 | 403 => Err("Доступ запрещён · ключ"),
        300..=399 => Err("Перенаправление запрещено"),
        404 => Err("API Mihomo не найден"),
        _ => Err("Ошибка HTTP Mihomo"),
    }
}

// Keep the CGI API read-only. Only encoded host labels can extend the path.
pub(crate) enum Report<'a> {
    Snapshot,
    Internet,
    Targets,
    Site(&'a str),
}
pub(crate) fn report(url: &str, key: &str, which: Report<'_>) -> Result<Value, &'static str> {
    let (query, timeout) = match which {
        Report::Snapshot => (String::new(), 4500),
        Report::Internet => ("?internet".into(), 6500),
        Report::Targets => ("?targets".into(), 22000),
        Report::Site(host) => {
            if !public_domain(host) {
                return Err("Проверьте домен");
            }
            (format!("?site={host}"), 15000)
        }
    };
    let path = format!("/cgi-bin/pulse-monitor{query}");
    let bytes = send(url, key, "GET", &path, "", timeout).map_err(|e| match e {
        "API Mihomo не найден" => "API роутера не найден",
        "Нет связи с Mihomo" => "Нет связи с роутером",
        "Не найден адрес Mihomo" => "Не найден адрес роутера",
        TIMEOUT => "Тайм-аут роутера",
        "Ошибка HTTP Mihomo" => "Ошибка HTTP роутера",
        "Доступ запрещён · ключ" => "Проверьте ключ роутера",
        _ => e,
    })?;
    let result: Value = serde_json::from_slice(&bytes).map_err(|_| "Некорректный ответ роутера")?;
    if !result.is_object() {
        return Err("Ожидался объект API роутера");
    }
    Ok(result)
}
#[test]
fn report_path_validation() {
    assert!(public_domain("www.example.org"));
    for s in [
        "example.org?x",
        "server.local",
        "127.0.0.1",
        "example.org/",
        "a.b&key=y",
        "a..com",
    ] {
        assert!(!public_domain(s))
    }
}
fn send(
    url: &str,
    key: &str,
    method: &str,
    path: &str,
    body: &str,
    timeout: i32,
) -> Result<Vec<u8>, &'static str> {
    if crate::endpoint::is_ssh(url) {
        return crate::openclash::send(url, key, method, path, body);
    }
    let (host, port, tls) = endpoint(url)?;
    if key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Некорректный ключ");
    }
    let mut headers = String::from("Content-Type: application/json\r\n");
    if !key.is_empty() {
        headers.push_str("Authorization: Bearer ");
        headers.push_str(key);
        headers.push_str("\r\n");
    }
    let headers = w(&headers);
    let deadline = Instant::now() + Duration::from_millis(timeout as u64 + 7500);
    // SAFETY: requests are synchronous. Each UTF-16 argument survives its call,
    // buffers are size-bounded and RAII closes handles in reverse dependency order.
    unsafe {
        let session = handle(WinHttpOpen(
            w(concat!("Pulse/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ))?;
        ensure(WinHttpSetTimeouts(session.0, 2500, 3000, 3000, timeout))?;
        let conn = handle(WinHttpConnect(session.0, w(host).as_ptr(), port, 0))?;
        let flags = WINHTTP_FLAG_ESCAPE_DISABLE | if tls { WINHTTP_FLAG_SECURE } else { 0 };
        let req = handle(WinHttpOpenRequest(
            conn.0,
            w(method).as_ptr(),
            w(path).as_ptr(),
            null(),
            null(),
            null(),
            flags,
        ))?;
        let disabled =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES;
        ensure(WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disabled as *const u32).cast(),
            4,
        ))?;
        let len = body.len() as u32;
        ensure(WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            (headers.len() - 1) as u32,
            if len == 0 {
                null()
            } else {
                body.as_ptr().cast()
            },
            len,
            len,
            0,
        ))?;
        ensure(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        ensure(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ))?;
        check_status(status, method)?;
        if method == "PUT" {
            return Ok(Vec::new());
        }
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 16384];
        loop {
            if Instant::now() > deadline {
                return Err(TIMEOUT);
            }
            let mut n = 0;
            ensure(WinHttpReadData(
                req.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut n,
            ))?;
            if n == 0 {
                break;
            }
            if bytes.len() + n as usize > MAX_BODY {
                return Err("Ответ больше 8 МиБ");
            }
            bytes.extend_from_slice(&chunk[..n as usize]);
        }
        Ok(bytes)
    }
}

pub fn proxies(url: &str, key: &str) -> Result<Value, &'static str> {
    fetch_proxies(url, key, config::get().controller_ca.as_ref())
}
pub(crate) fn fetch_proxies(
    url: &str,
    key: &str,
    ca: Option<&LocalCa>,
) -> Result<Value, &'static str> {
    let v: Value = serde_json::from_slice(&request(url, key, None, ca)?).map_err(|_| BAD_API)?;
    if !v["proxies"].is_object() {
        return Err(BAD_API);
    }
    Ok(v)
}
#[derive(Debug)]
pub struct Group {
    pub name: String,
    pub kind: String,
    pub members: std::collections::HashSet<String>,
}

impl Group {
    // When the monitored selector controls itself, only manual selection is used.
    // Otherwise Auto and every clickable row must be valid selector choices.
    pub fn controls(&self, group: &Group) -> bool {
        self.kind == "Selector"
            && (self.name == group.name
                || (self.members.contains(&group.name) && group.members.is_subset(&self.members)))
    }
}

pub fn groups(url: &str, key: &str, ca: Option<&LocalCa>) -> Result<Vec<Group>, &'static str> {
    parse_groups(&fetch_proxies(url, key, ca)?)
}

fn parse_groups(v: &Value) -> Result<Vec<Group>, &'static str> {
    let mut list = Vec::new();
    for (name, g) in v["proxies"].as_object().ok_or(BAD_API)? {
        if let Some(nodes) = g["all"].as_array() {
            if segment(name).is_err() || nodes.is_empty() || !nodes.iter().all(Value::is_string) {
                continue;
            }
            list.push(Group {
                name: name.clone(),
                kind: g["type"].as_str().unwrap_or("Group").to_owned(),
                members: nodes
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
            });
        }
    }
    if list.is_empty() {
        return Err(NO_GROUP);
    }
    Ok(list)
}

// Re-read both groups before writing. A subscription refresh can remove
// a displayed node from the monitored group while retaining it in the selector.
fn selectable(v: &Value, monitored: &str, selector: &str, name: &str) -> bool {
    let group = &v["proxies"][monitored];
    let control = &v["proxies"][selector];
    let Some(nodes) = group["all"].as_array() else {
        return false;
    };
    !nodes.is_empty()
        && control["type"] == "Selector"
        && control["all"]
            .as_array()
            .is_some_and(|choices| choices.iter().any(|n| n == name))
        && if monitored == name {
            monitored != selector
        } else {
            nodes.iter().any(|n| n == name)
        }
}
pub fn choose(
    url: &str,
    key: &str,
    monitored: &str,
    group: &str,
    name: &str,
) -> Result<(), &'static str> {
    let v = proxies(url, key)?;
    let g = &v["proxies"][group];
    if !selectable(&v, monitored, group, name) {
        return Err("Выбор недоступен");
    }
    if g["now"] != name {
        if crate::lifecycle::stopping() {
            return Err("Проверка прервана");
        }
        request(
            url,
            key,
            Some((group, name)),
            config::get().controller_ca.as_ref(),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_membership_before_switch() {
        let v = serde_json::json!({"proxies":{"pool":{"all":["A"]},"mode":{"type":"Selector","all":["pool","A","B"]}}});
        assert!(selectable(&v, "pool", "mode", "A"));
        assert!(selectable(&v, "pool", "mode", "pool"));
        assert!(!selectable(&v, "pool", "mode", "B"));
        assert!(!selectable(&v, "removed", "mode", "A"));
        assert!(selectable(&v, "mode", "mode", "B"));
    }
    #[test]
    fn safe_controller() {
        assert_eq!(
            endpoint("http://localhost:9090/"),
            Ok(("127.0.0.1", 9090, false))
        );
        assert_eq!(
            endpoint("https://example.org"),
            Ok(("example.org", 443, true))
        );
        for bad in [
            "http://example.org",
            "https://user@example.org",
            "http://localhost.example.org",
            "https://example.org/path",
            "https://example.org:0",
            "https://example.org:65536",
            "https://example.org?token",
            "https://example.org#x",
        ] {
            assert!(validate_url(bad).is_err());
        }
        assert!(request("http://127.0.0.1", "bad\nheader", None, None).is_err());
    }
    #[test]
    fn group_segment() {
        assert_eq!(segment("Я +/?#%").unwrap(), "%D0%AF%20%2B%2F%3F%23%25");
        assert!(segment("..").is_err());
    }
}
#[cfg(test)]
mod transport {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    #[test]
    fn private_tls_checks_peer_before_sending_credentials() {
        use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer};
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("https://{}", listener.local_addr().unwrap());
        let root = std::env::temp_dir().join(format!("pulse-https-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let (ca, dir) = crate::certificates::export(&root, &url, None, false).unwrap();
        let (wrong, _) = crate::certificates::export(&root, &url, None, false).unwrap();
        let dns_url = format!(
            "https://example.org:{}",
            listener.local_addr().unwrap().port()
        );
        let (mut dns, dns_dir) = crate::certificates::export(&root, &dns_url, None, false).unwrap();
        dns.url.clone_from(&url);
        let server_config = |dir: &std::path::Path| {
            let cert = CertificateDer::from_pem_file(dir.join("mihomo.crt")).unwrap();
            let key = PrivateKeyDer::from_pem_file(dir.join("mihomo.key")).unwrap();
            std::sync::Arc::new(
                rustls::ServerConfig::builder_with_provider(crypto_provider())
                    .with_safe_default_protocol_versions()
                    .unwrap()
                    .with_no_client_auth()
                    .with_single_cert(vec![cert], key)
                    .unwrap(),
            )
        };
        let ip_server = server_config(&dir);
        let dns_server = server_config(&dns_dir);
        let mut issuer = rcgen::CertificateParams::default();
        issuer.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Constrained(0));
        let issuer =
            rcgen::CertifiedIssuer::self_signed(issuer, rcgen::KeyPair::generate().unwrap())
                .unwrap();
        let mut leaf = rcgen::CertificateParams::new(vec!["127.0.0.1".into()]).unwrap();
        leaf.not_after = time::OffsetDateTime::now_utc() - time::Duration::days(1);
        let key = rcgen::KeyPair::generate().unwrap();
        let expired = leaf.signed_by(&key, &issuer).unwrap();
        std::fs::write(dir.join("ca.crt"), issuer.pem()).unwrap();
        std::fs::write(dir.join("mihomo.crt"), expired.pem()).unwrap();
        std::fs::write(dir.join("mihomo.key"), key.serialize_pem()).unwrap();
        let expired_ca = crate::certificates::import(&url, &dir.join("ca.crt")).unwrap();
        let expired_server = server_config(&dir);
        std::fs::remove_dir_all(&root).unwrap();
        let server = thread::spawn(move || {
            for step in -1..5 {
                let (socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let config = if step == -1 {
                    expired_server.clone()
                } else if step == 1 {
                    dns_server.clone()
                } else {
                    ip_server.clone()
                };
                let conn = rustls::ServerConnection::new(config).unwrap();
                let mut stream = rustls::StreamOwned::new(conn, socket);
                let mut buf = [0; 4096];
                if step < 2 {
                    assert!(stream.read(&mut buf).is_err());
                    continue;
                }
                let mut data = Vec::new();
                let end = if step == 4 {
                    "\r\n\r\n{\"name\":\"node\"}"
                } else {
                    "\r\n\r\n"
                };
                while !data.ends_with(end.as_bytes()) {
                    let n = stream.read(&mut buf).unwrap();
                    assert!(n > 0 && data.len() < 8192);
                    data.extend_from_slice(&buf[..n]);
                }
                let text = String::from_utf8(data).unwrap();
                assert!(text
                    .to_lowercase()
                    .contains("authorization: bearer test\r\n"));
                assert!(text.starts_with(if step == 4 {
                    "PUT /proxies/My%20Mode "
                } else {
                    "GET /proxies "
                }));
                let status = if step == 2 {
                    "302 Found\r\nLocation: /other"
                } else {
                    "200 OK"
                };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{{}}"
                )
                .unwrap();
                stream.flush().unwrap();
            }
        });
        for invalid in [&expired_ca, &wrong, &dns] {
            assert!(request(&url, "test", None, Some(invalid)).is_err());
        }
        assert_eq!(
            request(&url, "test", None, Some(&ca)).unwrap_err(),
            "Перенаправление запрещено"
        );
        assert_eq!(request(&url, "test", None, Some(&ca)).unwrap(), b"{}");
        request(&url, "test", Some(("My Mode", "node")), Some(&ca)).unwrap();
        server.join().unwrap();
    }
    #[test]
    fn disconnect_and_recover_same_address() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for value in ["old", "", "new"] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut header = Vec::new();
                while !header.ends_with(b"\r\n\r\n") {
                    let mut buf = [0; 512];
                    let count = socket.read(&mut buf).unwrap();
                    assert!(count > 0 && header.len() < 8192);
                    header.extend_from_slice(&buf[..count]);
                }
                let body = serde_json::json!({"proxies":{"pool":{"now":value}}}).to_string();
                let partial = if value.is_empty() { &body[..5] } else { &body };
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    partial
                )
                .unwrap();
            }
        });
        assert_eq!(proxies(&url, "").unwrap()["proxies"]["pool"]["now"], "old");
        assert!(proxies(&url, "").is_err());
        assert_eq!(proxies(&url, "").unwrap()["proxies"]["pool"]["now"], "new");
        server.join().unwrap();
    }
    #[test]
    fn loopback_no_redirect_and_uncertain_put() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let target = url.clone();
        let server = thread::spawn(move || {
            let original =
                r#"{"proxies":{"My Mode":{"all":["abc","xyz"],"now":"abc","type":"Selector"}}}"#;
            for step in 0..6 {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut bytes = Vec::new();
                let body = if step == 4 { r#"{"name":"xyz"}"# } else { "" };
                while !bytes.ends_with(format!("\r\n\r\n{body}").as_bytes()) {
                    let mut b = [0u8; 1024];
                    let n = socket.read(&mut b).unwrap();
                    assert!(n > 0 && bytes.len() < 10000);
                    bytes.extend_from_slice(&b[..n]);
                }
                let line = if step == 4 {
                    "PUT /proxies/My%20Mode "
                } else {
                    "GET /proxies "
                };
                assert!(bytes.starts_with(line.as_bytes()));
                if step == 4 {
                    continue;
                } // controller applied the change, then closed early
                let status = match step {
                    0 => "401 Unauthorized".to_owned(),
                    1 => format!("302 Found\r\nLocation: {target}/redirect"),
                    _ => "200 OK".to_owned(),
                };
                let response = if step == 5 {
                    original.replace(r#""now":"abc""#, r#""now":"xyz""#)
                } else {
                    original.to_owned()
                };
                write!(socket,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",response.len()).unwrap();
            }
        });
        assert!(groups(&url, "", None).unwrap_err().contains("Доступ"));
        assert!(groups(&url, "", None)
            .unwrap_err()
            .contains("Перенаправление"));
        let found = groups(&url, "", None).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "My Mode");
        assert_eq!(found[0].kind, "Selector");
        assert_eq!(found[0].members.len(), 2);
        assert!(choose(&url, "", "My Mode", "My Mode", "xyz").is_err());
        assert_eq!(
            proxies(&url, "").unwrap()["proxies"]["My Mode"]["now"],
            "xyz"
        );
        server.join().unwrap();
    }
}

#[test]
fn selectors_require_auto_and_all_manual_choices() {
    let groups = parse_groups(&serde_json::json!({"proxies":{
        "Auto":{"type":"Group","all":["A","B"]},
        "Other":{"type":"URLTest","all":["C"]},
        "Mode":{"type":"Selector","all":["A","B","Auto","C"]},
        "Partial":{"type":"Selector","all":["Auto","A"]},
        "Manual":{"type":"Selector","all":["A","B"]},
        "Test":{"type":"URLTest","all":["Auto","A","B"]}
    }}))
    .unwrap();
    let get = |name: &str| groups.iter().find(|g| g.name == name).unwrap();
    assert!(get("Mode").controls(get("Auto")));
    assert!(get("Manual").controls(get("Manual")));
    assert!(!get("Mode").controls(get("Other")));
    for name in ["Partial", "Manual", "Test", "Auto"] {
        assert!(!get(name).controls(get("Auto")));
    }
}
