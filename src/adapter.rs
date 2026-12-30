//! Dashboard conversion helpers shared with the preview.
use serde_json::Value;

pub fn demo_tcp(names: Vec<String>) -> std::collections::HashMap<String, u64> {
    names
        .into_iter()
        .map(|name| {
            let rank = name
                .bytes()
                .fold(0u64, |acc, n| acc.wrapping_mul(31).wrapping_add(n as u64));
            (name, 25 + rank % 144)
        })
        .collect()
}
#[test]
fn fixtures() {
    let a: Value = serde_json::from_str(include_str!("../fixtures/snapshot.json")).unwrap();
    let b: Value = serde_json::from_str(include_str!("../fixtures/snapshot-next.json")).unwrap();
    assert_eq!(crate::router::rate(&a, &b, "eth1", 0), Some(10.));
    assert_eq!(crate::router::rate(&a, &b, "eth1", 1), Some(2.));
    assert_eq!(crate::router::cpu(&a, &b), Some(25.));
}

pub fn valid_snapshot(snapshot: &Value) -> bool {
    snapshot["time"]
        .as_f64()
        .is_some_and(|t| t.is_finite() && t >= 0.)
}
fn interface<'a>(snapshot: &'a Value, name: &str) -> Option<&'a Value> {
    let v = snapshot.get("interfaces").unwrap_or(snapshot).get(name)?;
    v[0].as_u64()?;
    v[1].as_u64()?;
    Some(v)
}
pub fn check_setup(snapshot: &Value, wan: &str, lan: &str, tcp: bool) -> Result<(), String> {
    if !valid_snapshot(snapshot) {
        return Err("Нет времени работы роутера".into());
    }
    if tcp && crate::router::features(snapshot) & crate::router::TCP_CHECK == 0 {
        return Err("Адаптер не поддерживает TCP. Отключите проверку.".into());
    }
    for (label, name) in [("WAN", wan), ("LAN", lan)] {
        if interface(snapshot, name).is_none() {
            let available = snapshot["interfaces"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.keys())
                .filter(|n| {
                    n.len() <= 32
                        && n.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                        && interface(snapshot, n).is_some()
                })
                .take(6)
                .cloned()
                .collect::<Vec<_>>();
            if available.is_empty() {
                return Err(format!("Нет счётчиков {label}. Проверьте имя интерфейса."));
            }
            return Err(format!("Нет {label}. Доступны {}", available.join(", ")));
        }
    }
    Ok(())
}
#[test]
fn setup_checks_interface_counters_and_tcp() {
    let v = serde_json::json!({"time":1,"basic":true,"interfaces":{"wan":[0,1],"lan":[2,3],"bad":[null,0]}});
    assert!(check_setup(&v, "wan", "lan", false).is_ok());
    assert!(check_setup(&v, "wan", "lan", true)
        .unwrap_err()
        .contains("TCP"));
    assert!(check_setup(&v, "bad", "lan", false)
        .unwrap_err()
        .contains("wan"));
    assert!(check_setup(&v, "wan", "missing", false)
        .unwrap_err()
        .contains("LAN"));
}
pub fn normalize(mut snapshot: Value, wan: &str, lan: &str) -> Option<Value> {
    if !valid_snapshot(&snapshot) {
        return None;
    }
    let read = |name: &str| interface(&snapshot, name).cloned();
    let a = read(wan);
    let b = read(lan);
    snapshot["eth1"] = a.unwrap_or(Value::Null);
    snapshot["lan1"] = b.unwrap_or(Value::Null);
    Some(snapshot)
}
#[test]
fn ports_and_uptime() {
    use serde_json::json;
    let v = json!({"time":1,"eth1":[1,2],"lan1":[3,4]});
    let v = normalize(v, "lan1", "eth1").unwrap();
    assert_eq!(v["eth1"][0], 3);
    assert_eq!(v["lan1"][0], 1);
    let v = normalize(
        json!({"time":0,"interfaces":{"wan":[0,1]}}),
        "wan",
        "absent",
    )
    .unwrap();
    assert_eq!(v["eth1"][1], 1);
    assert!(v["lan1"].is_null());
    assert!(normalize(json!({"error":"denied"}), "wan", "lan").is_none());
}

use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr},
    time::{Duration, Instant},
};
const MAX_TARGETS: usize = 64;
fn public_ip(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    (1..224).contains(&a)
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !(a == 100 && (64..=127).contains(&b))
        && !(a == 192 && (b == 0 || b == 88 && c == 99))
        && !(a == 198 && (b == 18 || b == 19))
}
// The gateway supplies one resolved IPv4 and port for each named VPN node.
// Never expand DNS names or probe endpoints outside the active group.
pub(super) fn addresses(
    response: &Value,
    names: &[String],
) -> Result<HashMap<SocketAddr, Vec<String>>, &'static str> {
    let targets = &response["targets"];
    // Empty Lua tables may serialize as [] instead of {}.
    if targets.as_array().is_some_and(Vec::is_empty) {
        return Err("Список TCP пуст");
    }
    let targets = targets.as_object().ok_or("Неверные адреса TCP")?;
    if targets.is_empty() {
        return Err("Список TCP пуст");
    }
    let mut matched = false;
    let mut group = HashMap::<SocketAddr, Vec<String>>::new();
    for name in names
        .iter()
        .filter(|n| targets.contains_key(*n))
        .take(MAX_TARGETS)
    {
        matched = true;
        let Some(pair) = targets[name].as_array().filter(|v| v.len() == 2) else {
            continue;
        };
        let Some(ip) = pair[0]
            .as_str()
            .and_then(|s| s.parse::<Ipv4Addr>().ok())
            .filter(|ip| public_ip(*ip))
        else {
            continue;
        };
        let Some(port) = pair[1]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p > 0)
        else {
            continue;
        };
        group
            .entry((ip, port).into())
            .or_default()
            .push(name.clone());
    }
    if !matched {
        return Err("Имена TCP не совпадают с группой");
    }
    if group.is_empty() {
        return Err("Неверные адреса TCP");
    }
    Ok(group)
}
fn connect(addr: SocketAddr) -> Option<u64> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).ok()?;
    // TTL identifies measurement traffic to the optional OpenWrt bypass rule.
    socket.set_ttl_v4(59).ok()?;
    let t = Instant::now();
    socket
        .connect_timeout(&addr.into(), Duration::from_secs(3))
        .ok()?;
    Some((t.elapsed().as_millis() as u64).max(1))
}
pub fn tcp(response: &Value, names: &[String]) -> Result<HashMap<String, u64>, &'static str> {
    let mut results = HashMap::new();
    let targets: Vec<_> = addresses(response, names)?.into_iter().collect();
    for batch in targets.chunks(8) {
        if crate::lifecycle::stopping() {
            break;
        }
        std::thread::scope(|scope| -> Result<(), &'static str> {
            let workers: Vec<_> = batch
                .iter()
                .map(|(addr, labels)| {
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || connect(*addr))
                        .map(|handle| (labels, handle))
                        .map_err(|_| "Проверка прервана")
                })
                .collect::<Result<_, _>>()?;
            for (labels, worker) in workers {
                let ms = worker.join().ok().flatten().unwrap_or(0);
                for name in labels {
                    results.insert(name.clone(), ms);
                }
            }
            Ok(())
        })?;
    }
    Ok(results)
}
#[test]
fn tcp_target_diagnostics() {
    use serde_json::json;
    let names = ["node".to_string()];
    for empty in [json!({"targets":{}}), json!({"targets":[]})] {
        assert_eq!(addresses(&empty, &names), Err("Список TCP пуст"));
    }
    for bad in [
        json!({}),
        json!({"targets":{"node":["127.0.0.1",443]}}),
        json!({"targets":{"node":["host.test",443]}}),
        json!({"targets":{"node":[Ipv4Addr::new(1,1,1,1).to_string(),0]}}),
    ] {
        assert_eq!(addresses(&bad, &names), Err("Неверные адреса TCP"));
    }
    let response = json!({"targets":{"other":[Ipv4Addr::new(1,1,1,1).to_string(),443]}});
    assert_eq!(
        addresses(&response, &names),
        Err("Имена TCP не совпадают с группой")
    );
    let mut large = vec!["unused".to_string(); MAX_TARGETS];
    large.push("other".to_string());
    assert_eq!(addresses(&response, &large).unwrap().len(), 1);
}
#[test]
fn restricted_targets() {
    use serde_json::json;
    for octets in [
        [0, 0, 0, 1],
        [10, 23, 1, 1],
        [127, 0, 0, 1],
        [169, 254, 1, 1],
        [100, 99, 1, 1],
        [198, 19, 0, 0],
        [172, 16, 0, 1],
        [192, 168, 0, 1],
        [192, 88, 99, 1],
        [224, 0, 0, 1],
        [240, 0, 0, 1],
        [203, 0, 113, 1],
    ] {
        assert!(!public_ip(octets.into()))
    }
    let ip = Ipv4Addr::new(1, 1, 1, 1).to_string();
    let response =
        json!({"targets":{"a":[ip,443],"b":[ip,443],"c":[ip,0],"d":[ip,65536],"other":[ip,8443]}});
    let names = ["a", "b", "c", "d"].map(str::to_owned);
    let selected = addresses(&response, &names).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected.values().next().unwrap().len(), 2)
}
