//! One-shot provisioning of a running mihomo-mikrotik container.
use crate::{
    certificates,
    config::{self, LocalCa, SshKeyLogin},
    endpoint, mihomo, pfx,
    ssh::Admin,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use std::{thread, time::Duration};
use zeroize::Zeroizing;
type Result<T> = std::result::Result<T, &'static str>;
const TARGET: &str = "Не удалось прочитать данные RouterOS. Проверьте права SSH";
const NO_IMAGE: &str = "Образ mihomo-mikrotik не найден";
const MULTIPLE: &str = "Найдено несколько контейнеров mihomo-mikrotik";
const WRONG_IP: &str =
    "В URL Mihomo укажите IP интерфейса VETH контейнера. Адрес роутера нужен только для SSH.";
const CONFIG: &str = "Проверьте CONFIG, шаблон YAML, порт и ключ API";
const WRITE: &str = "Проверьте права и файлы MikroTik";
const ROLLBACK: &str = "Не удалось восстановить Mihomo. Проверьте резервную копию на диске";
const RESTORED: &str = "Не удалось применить настройки. Прежний YAML и Mount Lists восстановлены.";

#[derive(Deserialize, PartialEq)]
struct Container {
    #[serde(rename = ".id")]
    id: String,
    #[serde(default)]
    tag: String,
    #[serde(default, rename = "root-dir")]
    root: String,
    #[serde(default)]
    mountlists: Vec<String>,
    #[serde(default)]
    envlists: Vec<String>,
    #[serde(default)]
    interface: Vec<String>,
    #[serde(default)]
    mount: Vec<serde_json::Value>,
}

fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 150
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn matches_image(tag: &str) -> bool {
    // Match a whole repository component, never a lookalike or a tag value.
    tag.trim()
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split([':', '@'])
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("mihomo-mikrotik"))
}
fn select(json: &str) -> Result<Container> {
    let all: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|_| TARGET)?;
    let mut found = all
        .into_iter()
        .filter(|c| c["tag"].as_str().is_some_and(matches_image));
    let row = found.next().ok_or(NO_IMAGE)?;
    if found.next().is_some() {
        return Err(MULTIPLE);
    }
    let c: Container = serde_json::from_value(row).map_err(|_| TARGET)?;
    if !c
        .id
        .strip_prefix('*')
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(TARGET);
    }
    if !c.root.trim_start_matches('/').split('/').all(safe) {
        return Err("Проверьте root-dir контейнера");
    }
    if !c.mountlists.iter().all(|m| safe(m)) || !c.mount.is_empty() {
        return Err("Используйте именованные Mount Lists без встроенных mount");
    }
    Ok(c)
}
fn container(a: &Admin) -> Result<Container> {
    select(&a.command(":put [:serialize to=json value=[/container/print as-value proplist=tag,root-dir,mountlists,mount,envlists,interface]]")?)
}
fn rows(a: &Admin, query: &str) -> Result<Vec<serde_json::Value>> {
    serde_json::from_str(&a.command(&format!(":put [:serialize to=json value=[{query}]]"))?)
        .map_err(|_| TARGET)
}
fn find_config(a: &Admin, c: &Container, host: &str) -> Result<String> {
    let veth = rows(a, "/interface/veth/print as-value proplist=name,address")?;
    check_veth(c, &veth, host)?;
    config_path(a, c)
}
fn check_veth(c: &Container, veth: &[serde_json::Value], host: &str) -> Result<()> {
    if !veth
        .iter()
        .any(|v| c.interface.iter().any(|n| v["name"] == *n))
    {
        return Err("У контейнера не найден интерфейс VETH");
    }
    if !veth.iter().any(|v| {
        c.interface.iter().any(|n| v["name"] == *n)
            && v["address"].as_array().is_some_and(|ips| {
                ips.iter()
                    .any(|ip| ip.as_str().and_then(|s| s.split('/').next()) == Some(host))
            })
    }) {
        return Err(WRONG_IP);
    }
    Ok(())
}
fn config_path(a: &Admin, c: &Container) -> Result<String> {
    let env = rows(
        a,
        "/container/envs/print as-value proplist=list,value where key=CONFIG",
    )?;
    let names: Vec<_> = env
        .iter()
        .filter(|e| c.envlists.iter().any(|n| e["list"] == *n))
        .filter_map(|e| e["value"].as_str())
        .collect();
    let [name] = names.as_slice() else {
        return Err(CONFIG);
    };
    if !safe(name)
        || *name == "default_config.yaml"
        || !(name.ends_with(".yaml") || name.ends_with(".yml"))
    {
        return Err(CONFIG);
    }
    let mut base = format!("{}/etc/mihomo", c.root.trim_end_matches('/'));
    let mut mapped = false;
    for m in rows(a, "/container/mounts/print as-value proplist=list,src,dst")? {
        if !c.mountlists.iter().any(|n| m["list"] == *n) {
            continue;
        }
        let dst = m["dst"].as_str().ok_or(CONFIG)?.trim_end_matches('/');
        if dst == "/etc/mihomo" && !mapped {
            base = m["src"]
                .as_str()
                .ok_or(CONFIG)?
                .trim_end_matches('/')
                .to_owned();
            if !base.trim_start_matches('/').split('/').all(safe) {
                return Err(CONFIG);
            }
            mapped = true;
        } else if matches!(dst, "" | "/etc" | "/etc/mihomo")
            || dst.starts_with("/etc/mihomo/template")
            || dst == format!("/etc/mihomo/{name}")
        {
            return Err(CONFIG);
        }
    }
    Ok(format!("{base}/{name}"))
}
fn read(a: &Admin, path: &str) -> Result<Zeroizing<String>> {
    let n = a
        .command(&format!(":put [/file/get \"{path}\" size]"))?
        .parse::<usize>()
        .map_err(|_| CONFIG)?;
    if !(1..=60000).contains(&n) {
        return Err(CONFIG);
    }
    let data = Zeroizing::new(a.command(&format!(
        ":put [:convert [/file/get \"{path}\" contents] to=base64]"
    ))?);
    let bytes = STANDARD.decode(data.as_bytes()).map_err(|_| CONFIG)?;
    if bytes.len() != n {
        return Err(CONFIG);
    }
    Ok(Zeroizing::new(
        String::from_utf8(bytes).map_err(|_| CONFIG)?,
    ))
}
fn block(addr: &str, dir: &str) -> String {
    format!("\nexternal-controller-tls: {addr}\ntls:\n  certificate: {dir}/mihomo.crt\n  private-key: {dir}/mihomo.key\n")
}
// Preserve comments and envsubst placeholders byte for byte. Replace only
// the exact terminal block we know; never rewrite arbitrary user TLS settings.
fn prefix(live: &str, template: &str, addr: &str, key: &str) -> Result<usize> {
    let y: serde_yaml_ng::Value = serde_yaml_ng::from_str(live).map_err(|_| CONFIG)?;
    let secret = y["secret"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("Задайте secret в конфигурации Mihomo")?;
    if !key.is_empty() && secret != key {
        return Err("Доступ запрещён · ключ");
    }
    if y["external-controller"]
        .as_str()
        .and_then(|s| s.rsplit(':').next())
        == addr.rsplit(':').next()
    {
        return Err("Порты HTTP и HTTPS должны отличаться");
    }
    let mut base = template;
    if let Some(path) = y["tls"]["certificate"].as_str() {
        let dir = path.strip_suffix("/mihomo.crt").ok_or(CONFIG)?;
        if !dir.starts_with("/etc/mihomo/") || !dir.trim_start_matches('/').split('/').all(safe) {
            return Err(CONFIG);
        }
        let old = block(addr, dir);
        if !live.ends_with(&old) {
            return Err(CONFIG);
        }
        base = template.strip_suffix(&old).ok_or(CONFIG)?;
    } else if y.get("tls").is_some() || y.get("external-controller-tls").is_some() {
        return Err(CONFIG);
    }
    if base.lines().any(|l| {
        l.starts_with("tls:") || l.starts_with("external-controller-tls:") || l.starts_with("...")
    }) {
        return Err(CONFIG);
    }
    Ok(base.len())
}

const SENSITIVE: &str = "Экспорт сертификатов запрещён. Группе SSH нужна политика sensitive.";
const POLICY: &str = "Не удалось проверить права пользователя SSH на MikroTik";
fn check_policy(policy: &str) -> Result<()> {
    let has = |p: &str| policy.split(';').any(|item| item.trim() == p);
    if !has("ssh") {
        return Err(POLICY);
    }
    if !has("sensitive") {
        return Err(SENSITIVE);
    }
    if !has("ftp") {
        return Err("Для SFTP нужна политика ftp в группе пользователя SSH");
    }
    if !has("read") || !has("write") {
        return Err("Для настройки нужны права read и write");
    }
    Ok(())
}
fn permissions(a: &Admin, user: &str) -> Result<()> {
    let hex: String = user.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
    check_policy(&a.command(&format!(
        ":put [/user/group/get [/user/get [:convert \"{hex}\" from=hex] group] policy]"
    ))?)
}
fn change(a: &Admin, cmd: &str) -> Result<()> {
    let command = Zeroizing::new(format!("{cmd}; :put \"PULSE-OK\""));
    let s = a.command(&command)?;
    if s.lines().last() != Some("PULSE-OK") || s.contains("failure:") {
        if cmd.starts_with("/certificate/export-certificate")
            && s.contains("not enough permissions")
        {
            return Err(SENSITIVE);
        }
        if cmd.starts_with("/certificate/export-certificate") {
            return Err("Ошибка экспорта сертификата на MikroTik");
        }
        if cmd.starts_with("/certificate/") {
            return Err("Ошибка выпуска сертификата на MikroTik");
        }
        if cmd.starts_with("/container/") {
            return Err("Ошибка изменения контейнера Mihomo");
        }
        if cmd.starts_with("/file/") {
            return Err("Ошибка записи или удаления файла на MikroTik");
        }
        return Err(WRITE);
    }
    Ok(())
}
fn state(a: &Admin, id: &str, flag: &str) -> Result<bool> {
    Ok(a.command(&format!(":put [/container/get {id} {flag}]"))? == "true")
}
fn transition(a: &Admin, id: &str, start: bool) -> Result<()> {
    let (verb, flag) = if start {
        ("start", "running")
    } else {
        ("stop", "stopped")
    };
    if state(a, id, flag)? {
        return Ok(());
    }
    change(a, &format!("/container/{verb} {id}"))?;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(500));
        if state(a, id, flag)? {
            return Ok(());
        }
    }
    Err(WRITE)
}
fn random() -> Result<String> {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).map_err(|_| WRITE)?;
    Ok(b.iter().map(|v| format!("{v:02x}")).collect())
}
fn candidate_id<'a>(cert: &'a serde_json::Value, host: &str) -> Option<&'a str> {
    let id = cert["name"].as_str()?.strip_suffix("-api")?;
    let suffix = id.strip_prefix("pulse-")?;
    (suffix.len() == 16
        && suffix.bytes().all(|b| b.is_ascii_hexdigit())
        && cert["ca"] == format!("{id}-ca")
        && cert["subject-alt-name"] == serde_json::json!([format!("IP:{host}")])
        && cert["key-usage"]
            .as_array()?
            .iter()
            .any(|v| v == "tls-server"))
    .then_some(id)
}
fn pending(a: &Admin, disk: &str, host: &str) -> Result<Option<String>> {
    let certs = rows(
        a,
        "/certificate/print as-value proplist=name,ca,subject-alt-name,key-usage",
    )?;
    let mut found = None;
    for id in certs.iter().filter_map(|cert| candidate_id(cert, host)) {
        if !certs.iter().any(|c| c["name"] == format!("{id}-ca"))
            || config::root().join(format!("{id}-ca.crt")).exists()
            || !a
                .command(&format!(":put [/file/get \"{disk}/{id}\" type]"))?
                .starts_with("no such item")
        {
            continue;
        }
        if a.command(&format!(":put [/certificate/get {id}-api private-key]"))? == "true"
            && a.command(&format!(":put [/certificate/get {id}-ca authority]"))? == "true"
            && a.command(&format!(":put [/certificate/get {id}-api expired]"))? != "true"
        {
            if found.is_some() {
                return Err(
                    "Несколько незавершённых выпусков. Проверьте Certificates на MikroTik.",
                );
            }
            found = Some(id.to_owned());
        }
    }
    Ok(found)
}
fn issue(a: &Admin, id: &str, url: &str, host: &str, resume: bool) -> Result<(LocalCa, pfx::Pair)> {
    let root = format!("{id}-ca");
    let leaf = format!("{id}-api");
    if !resume {
        change(a,&format!("/certificate/add name={root} common-name={root} key-size=2048 days-valid=3650 key-usage=key-cert-sign,crl-sign trusted=no"))?;
        change(a, &format!("/certificate/sign {root} name={root}"))?;
        change(a, &format!("/certificate/set {root} trusted=no"))?;
        change(a,&format!("/certificate/add name={leaf} common-name={leaf} subject-alt-name=IP:{host} key-size=2048 days-valid=365 key-usage=digital-signature,key-encipherment,tls-server trusted=no"))?;
        change(
            a,
            &format!("/certificate/sign {leaf} ca={root} name={leaf}"),
        )?;
        change(a, &format!("/certificate/set {leaf} trusted=no"))?;
    }
    // Never overwrite or remove an export left by a previous operation.
    let tmp = format!("pulse-{}", &random()?[..16]);
    change(
        a,
        &format!("/certificate/export-certificate {root} type=pem file-name={tmp}"),
    )?;
    let public = a.download(&format!("{tmp}.crt"));
    change(a, &format!("/file/remove \"{tmp}.crt\""))?;
    let der = pem::parse(&*public?).map_err(|_| WRITE)?.into_contents();
    let ca = certificates::from_der(url, der)?;
    let phrase = Zeroizing::new(random()?);
    let cmd=Zeroizing::new(format!("/certificate/export-certificate {leaf} type=pkcs12 file-name={tmp} export-passphrase=\"{}\"",phrase.as_str()));
    change(a, &cmd)?;
    let data = a.download(&format!("{tmp}.p12"));
    change(a, &format!("/file/remove \"{tmp}.p12\""))?;
    let pair = pfx::convert(&data?, &phrase, &ca.der, host)?;
    Ok((ca, pair))
}
fn mount_command(id: &str, lists: &[String]) -> Result<String> {
    // RouterOS parses "a,b" as one list name. Only validated atoms may
    // enter the unquoted comma-separated array.
    if !lists.iter().all(|v| safe(v)) {
        return Err(CONFIG);
    }
    let value = if lists.is_empty() {
        "\"\"".to_string()
    } else {
        lists.join(",")
    };
    Ok(format!("/container/set {id} mountlists={value}"))
}
fn mounts(a: &Admin, id: &str, lists: &[String]) -> Result<()> {
    change(a, &mount_command(id, lists)?)?;
    if container(a)?.mountlists != lists {
        return Err(WRITE);
    }
    Ok(())
}
fn wait_for_https(
    mut probe: impl FnMut() -> Result<()>,
    mut retry: impl FnMut() -> bool,
) -> Result<()> {
    loop {
        match probe() {
            Err("Нет связи с Mihomo" | "Тайм-аут Mihomo") if retry() => continue,
            result => return result,
        }
    }
}
fn verify(url: &str, key: &str, ca: &LocalCa) -> Result<()> {
    let start = std::time::Instant::now();
    wait_for_https(
        || match mihomo::fetch_proxies(url, key, Some(ca)) {
            Err("Доступ запрещён · ключ") if key.is_empty() => Ok(()),
            Ok(_) if key.is_empty() => Err("API Mihomo доступен без авторизации"),
            result => result.map(|_| ()),
        },
        || {
            if start.elapsed() >= Duration::from_secs(45) {
                return false;
            }
            thread::sleep(Duration::from_secs(1));
            true
        },
    )
}
fn restored_message(reason: &'static str) -> &'static str {
    match reason {
        "Тайм-аут Mihomo" | "Нет связи с Mihomo" => {
            "Mihomo не ответил по HTTPS за 45 секунд. YAML и Mount Lists восстановлены."
        }
        "Ошибка сертификата TLS" => {
            "Ошибка сертификата TLS. YAML и Mount Lists восстановлены."
        }
        "Доступ запрещён · ключ" => {
            "Ключ API отклонён. YAML и Mount Lists восстановлены."
        }
        "API Mihomo доступен без авторизации" => {
            "API доступен без авторизации. YAML и Mount Lists восстановлены."
        }
        "Некорректный ответ Mihomo" => {
            "Некорректный ответ Mihomo. YAML и Mount Lists восстановлены."
        }
        _ => RESTORED,
    }
}
pub fn deploy(
    login: &SshKeyLogin,
    url: &str,
    key: &str,
    confirm_resume: impl FnOnce(&str) -> bool,
) -> Result<LocalCa> {
    let (host, port, tls) = endpoint::endpoint(url)?;
    if !tls || endpoint::address(host).is_none() {
        return Err(WRONG_IP);
    }
    let addr = format!("{host}:{port}");
    let a = &Admin::login(login)?;
    permissions(a, &login.user)?;
    a.check_sftp()?;
    let c = container(a)?;
    if !state(a, &c.id, "running")? {
        return Err("Контейнер mihomo-mikrotik не запущен");
    }
    let live = find_config(a, &c, host)?;
    let (base, file) = live.rsplit_once('/').ok_or(CONFIG)?;
    let candidate = format!("{base}/template/{file}");
    let path = match a
        .command(&format!(":put [/file/get \"{candidate}\" size]"))?
        .as_str()
    {
        s if s.parse::<usize>().is_ok() => candidate,
        s if s.starts_with("no such item") => live.clone(),
        _ => return Err(CONFIG),
    };
    let old = read(a, &path)?;
    let cut = prefix(&read(a, &live)?, &old, &addr, key)?;
    let disk = c
        .root
        .trim_start_matches('/')
        .split('/')
        .next()
        .ok_or(CONFIG)?;
    if a.command(&format!(":put [/file/get \"{disk}\" type]"))? != "disk" {
        return Err(CONFIG);
    }
    let (id, resume) = match pending(a, disk, host)? {
        Some(id) if confirm_resume(&id) => (id, true),
        Some(_) => return Err("Подключение отменено"),
        None => (format!("pulse-{}", &random()?[..16]), false),
    };
    let dir = format!("{disk}/{id}");
    let backup = format!("{dir}.bak");
    let dst = format!("/etc/mihomo/{id}");
    let extra = block(&addr, &dst);
    if cut + extra.len() > 60000 {
        return Err(CONFIG);
    }
    let (ca, pair) = issue(a, &id, url, host, resume)?;
    let local = config::root();
    let _locks = crate::update::local_dirs(&local).ok_or(WRITE)?;
    use std::io::Write;
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(local.join(format!("{id}-ca.crt")))
        .and_then(|mut f| {
            f.write_all(pem::encode(&pem::Pem::new("CERTIFICATE", ca.der.clone())).as_bytes())
        })
        .map_err(|_| WRITE)?;
    change(a, &format!("/file/add name=\"{dir}\" type=directory"))?;
    a.upload(&format!("{dir}/mihomo.crt"), pair.cert.as_bytes())?;
    change(
        a,
        &format!("/file/add name=\"{backup}\" type=file contents=[/file/get \"{path}\" contents]"),
    )?;
    if read(a, &backup)? != old || container(a)? != c || read(a, &path)? != old {
        return Err(CONFIG);
    }
    change(
        a,
        &format!("/container/mounts/add list={id} src=/{dir} dst={dst}"),
    )?;
    let mut lists = c.mountlists.clone();
    lists.push(id.clone());
    let expected = Zeroizing::new(format!("{}{extra}", &old[..cut]));
    let server_key = format!("{dir}/mihomo.key");
    // The directory was created exclusively for this run. Stage the secret
    // last, after verifying the backup and before interrupting the service.
    let upload = a.upload(&server_key, pair.key.as_bytes());
    drop(pair);
    if let Err(e) = upload {
        let _ = change(a, &format!("/file/remove \"{server_key}\""));
        return Err(e);
    }
    let apply = (|| {
        transition(a, &c.id, false)?;
        if read(a, &path)? != old || container(a)? != c {
            return Err(CONFIG);
        }
        mounts(a, &c.id, &lists)?;
        change(a,&format!("/file/set \"{path}\" contents=([:pick [/file/get \"{backup}\" contents] 0 {cut}] . \"{}\")",extra.replace('\n',"\\n")))?;
        if read(a, &path)? != expected {
            return Err(WRITE);
        }
        transition(a, &c.id, true)?;
        verify(url, key, &ca)
    })();
    if let Err(reason) = apply {
        let restore = (|| {
            let now = container(a)?;
            let current = read(a, &path)?;
            if now.id != c.id
                || (now.mountlists != lists && now.mountlists != c.mountlists)
                || (current != old && current != expected)
                || read(a, &backup)? != old
            {
                return Err(ROLLBACK);
            }
            transition(a, &c.id, false)?;
            if current != old {
                change(
                    a,
                    &format!("/file/set \"{path}\" contents=[/file/get \"{backup}\" contents]"),
                )?;
            }
            if read(a, &path)? != old {
                return Err(ROLLBACK);
            }
            mounts(a, &c.id, &c.mountlists)?;
            transition(a, &c.id, true)
        })();
        if restore.is_ok() {
            let _ = change(a, &format!("/file/remove \"{server_key}\""));
            return Err(restored_message(reason));
        }
        return Err(ROLLBACK);
    }
    Ok(ca)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wait_through_cold_start_but_fail_closed() {
        let mut replies = [Err("Тайм-аут Mihomo"), Err("Нет связи с Mihomo"), Ok(())].into_iter();
        assert_eq!(wait_for_https(|| replies.next().unwrap(), || true), Ok(()));
        for error in [
            "Ошибка сертификата TLS",
            "Доступ запрещён · ключ",
            "Перенаправление запрещено",
        ] {
            assert_eq!(
                wait_for_https(|| Err(error), || panic!("unexpected retry")),
                Err(error)
            );
        }
        assert!(wait_for_https(|| Err("Тайм-аут Mihomo"), || false).is_err());
    }
    #[test]
    fn preflight_and_resume() {
        assert_eq!(
            check_policy("ssh;ftp;read;write;!sensitive"),
            Err(SENSITIVE)
        );
        assert_eq!(check_policy("ssh;ftp;read;write;sensitive"), Ok(()));
        assert_eq!(check_policy("not enough permissions (9)"), Err(POLICY));
        let mut cert = serde_json::json!({"name":"pulse-1234567890abcdef-api","ca":"pulse-1234567890abcdef-ca","subject-alt-name":["IP:192.0.2.3"],"key-usage":["tls-server"]});
        assert!(candidate_id(&cert, "192.0.2.3").is_some());
        assert!(candidate_id(&cert, "192.0.2.4").is_none());
        cert["name"] = "pulse-1234567890abcde;-api".into();
        assert!(candidate_id(&cert, "192.0.2.3").is_none());
    }
    #[test]
    fn exact_image_and_safe_fields() {
        assert!(matches_image(
            "registry-1.docker.io/wiktorbgu/mihomo-mikrotik:latest"
        ));
        assert!(!matches_image("registry/mihomo-mikrotik/other:latest"));
        assert!(!matches_image("other:mihomo-mikrotik"));
        assert_eq!(
            mount_command("*1", &["old".into(), "new".into()]).unwrap(),
            "/container/set *1 mountlists=old,new"
        );
        assert!(mount_command("*1", &["old;cmd".into()]).is_err());
        let row = r#"{".id":"*F1","tag":"registry.example.org:5000/org/mihomo-mikrotik:v3","root-dir":"/disk1/mihomo","mountlists":["data","more"]}"#;
        let json = format!("[{row}]");
        assert_eq!(select(&json).unwrap().mountlists, ["data", "more"]);
        assert!(select(&json.replace(":v3", "@sha256:abc")).is_ok());
        assert!(select(&json.replace("mikrotik:", "mikrotik-copy:")).is_err());
        assert!(select(&format!("[{row},{row}]")).is_err());
        for bad in ["../bad", "bad;cmd", "$name", "foo\\\"bar"] {
            assert!(select(&json.replace("disk1", bad)).is_err());
        }
    }
    #[test]
    fn preserve_template_and_reject_conflicts() {
        let live = "secret: abc\nexternal-controller: example.org:9090\n";
        let template = "secret: $KEY\n# original\n$BLOCK\n";
        let addr = "example.org:9443";
        assert_eq!(prefix(live, template, addr, "abc"), Ok(template.len()));
        assert_eq!(prefix(live, template, addr, ""), Ok(template.len()));
        for (target, key) in [(addr, "bad"), ("example.org:9090", "abc")] {
            assert!(prefix(live, template, target, key).is_err());
        }
        let extra = block(addr, "/etc/mihomo/certs");
        assert_eq!(
            prefix(
                &format!("{live}{extra}"),
                &format!("{template}{extra}"),
                addr,
                "abc"
            ),
            Ok(template.len())
        );
        assert!(prefix(&format!("{live}tls: {{}}"), template, addr, "abc").is_err());
        assert!(prefix(live, "tls:\n  custom: yes", addr, "abc").is_err());
    }
    #[test]
    fn image_and_veth_errors_are_distinct() {
        let json = r#"[{".id":"*1","tag":"registry-1.docker.io/wiktorbgu/mihomo-mikrotik:latest","interface":["veth-mihomo"],"root-dir":"/usb1/mihomo","mountlists":["MIHOMO"],"mount":[]}]"#;
        let c = select(json).unwrap();
        let veth = [serde_json::json!({"name":"veth-mihomo","address":["192.0.2.3/24"]})];
        assert_eq!(check_veth(&c, &veth, "192.0.2.3"), Ok(()));
        assert_eq!(check_veth(&c, &veth, "192.0.2.1"), Err(WRONG_IP));
        assert_eq!(select("[]").err(), Some(NO_IMAGE));
        assert_eq!(select("permission denied").err(), Some(TARGET));
    }
    #[test]
    #[ignore = "Read-only check on a configured private MikroTik with HTTPS"]
    fn live_tls_read_only() {
        let env = |name| std::env::var(name).unwrap();
        let login = SshKeyLogin {
            host: env("PULSE_ROS_HOST"),
            port: 22,
            user: env("PULSE_ROS_USER"),
            identity: env("PULSE_ROS_IDENTITY"),
        };
        let a = &Admin::login(&login).unwrap();
        let c = container(a).unwrap();
        assert!(state(a, &c.id, "running").unwrap());
        let url = env("PULSE_TLS_URL");
        let (host, port, _) = endpoint::endpoint(&url).unwrap();
        let rights = permissions(a, &login.user);
        assert!(matches!(rights, Ok(()) | Err(SENSITIVE)));
        let disk = c.root.trim_start_matches('/').split('/').next().unwrap();
        let resume = pending(a, disk, host).unwrap();
        eprintln!(
            "Export check: {rights:?}, unfinished issue: {}",
            resume.is_some()
        );
        let path = find_config(a, &c, host).unwrap();
        let live = read(a, &path).unwrap();
        let (dir, file) = path.rsplit_once('/').unwrap();
        let template = read(a, &format!("{dir}/template/{file}")).unwrap();
        let y: serde_yaml_ng::Value = serde_yaml_ng::from_str(&live).map_err(|_| CONFIG).unwrap();
        let key = y["secret"].as_str().unwrap();
        prefix(&live, &template, &format!("{host}:{port}"), key).unwrap();
        prefix(&live, &template, &format!("{host}:{port}"), "").unwrap();
        let ca = certificates::import(&url, std::path::Path::new(&env("PULSE_TLS_CA"))).unwrap();
        verify(&url, "", &ca).unwrap();
        verify(&url, key, &ca).unwrap();
        assert!(mihomo::fetch_proxies(&url, key, Some(&ca)).is_ok());
        assert!(matches!(
            mihomo::fetch_proxies(&url, "", Some(&ca)),
            Err("Доступ запрещён · ключ")
        ));
    }
}
