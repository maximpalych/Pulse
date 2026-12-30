//! Read-only snapshots and explicitly authorized selection.
use crate::mihomo::Report;
use crate::{adapter, config, demo, mihomo, State};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn snapshot() -> Option<Value> {
    let c = config::get();
    if c.demo() {
        return Some(demo::snapshot());
    }
    if !c.has_router() {
        return None;
    }
    let result = mihomo::report(&c.router_url, &c.router_key, Report::Snapshot)
        .and_then(|v| adapter::normalize(v, &c.wan, &c.lan).ok_or("Нет времени работы роутера"));

    result.ok()
}
pub fn probe_router(
    url: &str,
    key: &str,
    wan: &str,
    lan: &str,
    tcp: bool,
    names: &[String],
    pool: &str,
) -> Result<usize, String> {
    let response = mihomo::report(url, key, Report::Snapshot)?;
    adapter::check_setup(&response, wan, lan, tcp)?;
    if !tcp {
        return Ok(0);
    }
    let targets = if crate::endpoint::is_ssh(url) {
        let raw = crate::ssh_tcp::targets(url, key, pool, false)?;
        serde_json::from_slice(&raw).map_err(|_| "Неверные адреса TCP")?
    } else {
        mihomo::report(url, key, Report::Targets)?
    };
    Ok(adapter::addresses(&targets, names)?
        .values()
        .map(Vec::len)
        .sum())
}
pub fn choose(n: &str) -> bool {
    let c = config::get();
    if c.demo() {
        return demo::choose(n);
    }
    if !c.control() || c.mihomo.routing.grouped || c.mihomo.selector.is_empty() {
        return false;
    }
    config::secret()
        .and_then(|key| mihomo::choose(&c.url, &key, &c.mihomo.auto_group, &c.mihomo.selector, n))
        .is_ok()
}
pub fn read() -> State {
    let c = config::get();
    let result = if c.demo() {
        parse(&demo::proxies(), "Auto", "Mode", None)
    } else {
        config::secret().and_then(|key| {
            let mut v = mihomo::proxies(&c.url, &key)?;
            let groups = crate::routing::groups(&v);
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let grouped = c.mihomo.routing.grouped;
            let group = c.mihomo.displayed();
            if grouped && crate::routing::needs_providers(&v, &groups) {
                if let Ok(p) = mihomo::supplemental(&key, "/providers/proxies") {
                    crate::routing::include_providers(&mut v, p);
                }
            }
            let selector = if c.control() && !grouped {
                c.mihomo.selector.as_str()
            } else {
                ""
            };
            let route = if grouped {
                crate::routing::expand(&mut v, &groups, group)
            } else {
                Ok(String::new())
            };
            let mut result = route
                .and_then(|route| {
                    let mut s = parse(&v, group, selector, Some((now, c.stale_seconds)))?;
                    s.route = route;
                    Ok(s)
                })
                .unwrap_or_else(|e| State {
                    label: e.into(),
                    ..Default::default()
                });
            if grouped
                && result.enabled
                && (crate::routing::service(&result.now) || groups.contains_key(&result.now))
            {
                result.level = 2;
                result.label = if groups
                    .get(&result.now)
                    .is_some_and(|g| g.kind == "LoadBalance")
                {
                    "Балансировка нагрузки".into()
                } else {
                    result.now.clone()
                };
            }
            if c.ssh() && result.enabled {
                crate::ssh_metrics::observe(&c.url, &result.now);
            }
            result.groups = groups.into();
            Ok(result)
        })
    };
    result.unwrap_or_else(|msg| State {
        label: msg.into(),
        ..Default::default()
    })
}
pub fn check() -> Result<(), &'static str> {
    if config::get().demo() {
        demo::check()
    } else if config::get().ssh() {
        let c = config::get();
        return crate::openclash::check(&c.url, &config::secret()?, c.mihomo.displayed());
    }
    // Worker performs the actual read immediately afterwards.
    Ok(())
}
pub fn measure(names: Vec<String>) -> Result<std::collections::HashMap<String, u64>, &'static str> {
    if names.is_empty() {
        return Err("В группе нет серверов");
    }
    let c = config::get();
    if c.demo() {
        return Ok(adapter::demo_tcp(names));
    }
    if !c.has_router() || !c.tcp_enabled || !crate::router::supports(crate::router::TCP_CHECK) {
        return Err("Проверка TCP отключена");
    }
    // report returns only static diagnostics, never the URL, token or server response.
    let result = if c.ssh() {
        // A display preference must never widen the OpenClash firewall grant.
        let raw =
            crate::ssh_tcp::targets(&c.router_url, &c.router_key, &c.mihomo.auto_group, true)?;
        serde_json::from_slice(&raw).map_err(|_| "Неверные адреса TCP")?
    } else {
        mihomo::report(&c.router_url, &c.router_key, Report::Targets)?
    };
    if crate::lifecycle::stopping() {
        return Err("Проверка прервана");
    }
    adapter::tcp(&result, &names)
}
#[test]
fn no_tcp_nodes() {
    assert_eq!(measure(Vec::new()), Err("В группе нет серверов"));
}
pub fn internet() -> Option<(String, Option<u64>)> {
    let c = config::get();
    if c.demo() {
        return Some(("up".to_owned(), None));
    }
    if !c.has_router() {
        return None;
    }
    if c.ssh() {
        return crate::router::recent_internet();
    }
    let report = mihomo::report(&c.router_url, &c.router_key, Report::Internet);
    let status = report
        .as_ref()
        .ok()
        .and_then(|v| v["internet"].as_str())
        .filter(|s| matches!(*s, "up" | "down" | "link" | "route" | "unknown"));
    status
        .map(|s| {
            (
                s.to_owned(),
                report.as_ref().ok().and_then(|v| v["checked"].as_u64()),
            )
        })
        .or_else(crate::router::recent_internet)
}
pub fn site(host: &str) -> Value {
    if config::get().demo() {
        demo::site(host)
    } else if config::get().has_router() && crate::router::supports(crate::router::SITE) {
        let c = config::get();
        mihomo::report(&c.router_url, &c.router_key, Report::Site(host))
            .unwrap_or_else(|_| serde_json::json!({"error":"check"}))
    } else {
        Value::Null
    }
}

// Mihomo emits RFC 3339, with fractional seconds and an optional local offset.
fn epoch(text: &str) -> Option<u64> {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::SystemTimeToFileTime,
    };
    if !text.is_ascii() || text.len() < 20 {
        return None;
    }
    let b = text.as_bytes();
    if [b[4], b[7], b[10], b[13], b[16]] != *b"--T::" {
        return None;
    }
    let mut suffix = &text[19..];
    if let Some(frac) = suffix.strip_prefix('.') {
        let n = frac.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            return None;
        }
        suffix = &frac[n..];
    }
    let off = match suffix {
        "Z" => 0,
        s if s.len() == 6 && s.as_bytes()[3] == b':' && matches!(s.as_bytes()[0], b'+' | b'-') => {
            let h = s[1..3].parse::<u16>().ok()?;
            let m = s[4..].parse::<u16>().ok()?;
            if h > 23 || m > 59 {
                return None;
            }
            (i64::from(h) * 3600 + i64::from(m) * 60) * if s.starts_with('-') { -1 } else { 1 }
        }
        _ => return None,
    };
    let t = SYSTEMTIME {
        wYear: text[..4].parse().ok()?,
        wMonth: text[5..7].parse().ok()?,
        wDay: text[8..10].parse().ok()?,
        wHour: text[11..13].parse().ok()?,
        wMinute: text[14..16].parse().ok()?,
        wSecond: text[17..19].parse().ok()?,
        wDayOfWeek: 0,
        wMilliseconds: 0,
    };
    let mut f = FILETIME {
        dwHighDateTime: 0,
        dwLowDateTime: 0,
    };
    // SAFETY: both stack values are initialized and live throughout the call.
    if unsafe { SystemTimeToFileTime(&t, &mut f) } == 0 {
        return None;
    }
    let ticks = ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    ((ticks / 10_000_000) as i64 - 11_644_473_600 - off)
        .try_into()
        .ok()
}

fn delay_ms(sample: &Value) -> Option<u64> {
    sample["delay"]
        .as_u64()
        .filter(|ms| *ms <= u64::from(u16::MAX))
}

fn history_score(samples: &Value, now: u64) -> Option<Value> {
    let mut history = samples
        .as_array()?
        .iter()
        .rev()
        .filter_map(|s| {
            let ts = s["time"]
                .as_u64()
                .or_else(|| s["time"].as_str().and_then(epoch))?;
            let delay = delay_ms(s)?;
            if ts == 0 || ts > now.saturating_add(60) {
                return None;
            }
            Some(if delay > 0 { '1' } else { '0' })
        })
        .take(20)
        .collect::<Vec<_>>();
    if history.is_empty() {
        return None;
    }
    history.reverse();
    let ok = history.iter().filter(|c| **c == '1').count();
    Some(
        serde_json::json!({"pct":100.*ok as f64/history.len() as f64,"history":history.into_iter().collect::<String>(),"source":"mihomo"}),
    )
}
#[test]
fn fallback_history() {
    use serde_json::json;
    let v = json!([{"time":1,"delay":0},{"time":2,"delay":20},{"time":3},{"time":6000,"delay":0},{"delay":10}]);
    let score = history_score(&v, 10).unwrap();
    assert_eq!(score["history"], "01");
    assert_eq!(score["pct"], 50.);
    let many = json!(vec![json!({"time":1,"delay":1}); 25]);
    assert_eq!(
        history_score(&many, 10).unwrap()["history"]
            .as_str()
            .unwrap()
            .len(),
        20
    );
}
fn parse(
    v: &Value,
    group: &str,
    selector: &str,
    clock: Option<(u64, u64)>,
) -> Result<State, &'static str> {
    let p = &v["proxies"];
    let g = &p[group];
    let list = g["all"].as_array().ok_or("Группа VPN не найдена")?;
    if !list.iter().all(Value::is_string) {
        return Err("Некорректная группа");
    }
    let mode = if selector.is_empty() {
        ""
    } else {
        let selected = &p[selector];
        if clock.is_some() && selected["type"] != "Selector" {
            return Err("Нет группы Selector");
        }
        selected["now"].as_str().ok_or("Нет выбранного узла")?
    };
    let manual = !mode.is_empty() && mode != group;
    let now = if manual {
        mode
    } else {
        g["now"].as_str().unwrap_or("")
    };
    let mut missing = Vec::new();
    let mut https_failed = std::collections::HashSet::new();
    let mut rows = Vec::new();
    let mut history = std::collections::HashMap::new();
    let mut stale = false;
    for name in list.iter().filter_map(Value::as_str) {
        let item = &p[name];
        let probe = &item["extra"][crate::openclash::PROBE_URL];
        let item = if probe["history"].is_array() {
            probe
        } else {
            item
        };
        if let Some(score) = clock.and_then(|(now, _)| history_score(&item["history"], now)) {
            history.insert(name.to_owned(), score);
        }
        let last = item["history"].as_array().and_then(|a| a.last());
        let outdated = match (clock, last) {
            (Some((at, ttl)), Some(sample)) => {
                let time = &sample["time"];
                let ts = time.as_u64().or_else(|| time.as_str().and_then(epoch));
                ts.is_none_or(|ts| {
                    ts == 0 || ts > at.saturating_add(60) || at.saturating_sub(ts) > ttl
                })
            }
            _ => false,
        };
        let ms = last.and_then(delay_ms);
        if outdated {
            stale |= name == now;
            missing.push((0, name.to_owned()));
        } else if let Some(ms) = ms.filter(|ms| *ms > 0 && item["alive"] != false) {
            rows.push((ms, name.to_owned()))
        } else {
            if ms.is_some() {
                https_failed.insert(name.to_owned());
            }
            missing.push((0, name.to_owned()));
        }
    }
    rows.sort();
    let ping = rows.iter().find(|r| r.1 == now).map(|r| r.0).unwrap_or(0);
    let (level, label) = if list.is_empty() || list.iter().all(|n| n == "REJECT") {
        (3, "Нет серверов")
    } else if rows.is_empty() && https_failed.len() == list.len() {
        (3, "Нет доступных серверов")
    } else if stale {
        (2, "Нет свежего замера")
    } else if https_failed.contains(now) {
        (3, "Сервер не отвечает")
    } else if ping == 0 {
        (2, "Ожидание проверки")
    } else if ping > 350 {
        (2, "Высокая задержка")
    } else {
        (1, "Сервер доступен")
    };
    let online = rows.len();
    rows.extend(missing);
    Ok(State {
        history,
        manual,
        https_failed,
        online,
        enabled: true,
        level,
        label: label.into(),
        now: now.into(),
        ping,
        rows,
        total: list.len(),
        ..Default::default()
    })
}

#[test]
fn nested_provider_latency_and_route() {
    use crate::routing::*;
    use serde_json::json;
    let mut v = json!({"proxies":{
        "Apps":{"type":"Selector","now":"Auto","all":["Auto","Manual","DIRECT"]},
        "Auto":{"type":"Fallback","now":"Fastest","all":["Fastest","Manual","DIRECT"]},
        "Fastest":{"type":"URLTest","now":"b","all":["a","b"]},
        "Manual":{"type":"Selector","now":"a","all":["a","b"]},
        "a":{"history":[{"delay":64,"time":100}]}
    }});
    let map = groups(&v);
    assert!(needs_providers(&v, &map));
    include_providers(
        &mut v,
        json!({"providers":{"pool":{"vehicleType":"HTTP","proxies":[
            {"name":"a","history":[]},{"name":"b","history":[{"time":101,"delay":42}]}
        ]}}}),
    );
    assert!(!needs_providers(&v, &map));
    assert_eq!(
        expand(&mut v, &map, "Apps").unwrap(),
        "Apps → Auto → Fastest → b"
    );
    let s = parse(&v, "Apps", "", Some((102, 60))).unwrap();
    assert_eq!(s.now, "b");
    assert_eq!(s.ping, 42);
    assert_eq!(s.rows, vec![(42, "b".into()), (64, "a".into())]);
    assert_eq!(map["Apps"].now, "Auto");
}
#[test]
fn availability() {
    use serde_json::json;
    assert_eq!(epoch("2023-11-15T01:13:20.12345+03:00"), Some(1700000000));
    assert_eq!(epoch("2023-11-14T22:13:20Z"), Some(1700000000));
    assert_eq!(epoch("2023-11-14T21:13:20-01:00"), Some(1700000000));
    assert!(epoch("invalid").is_none());
    assert!(epoch("2026-02-29T00:00:00Z").is_none());
    assert!(epoch("2026-10-28T15:40:00+24:00").is_none());
    let mut v = json!({"proxies":{"сеть":{"type":"Selector","now":"a","all":["a","b"]},"a":{"history":[{"delay":90,"time":"2023-11-14T22:13:20Z"}]},"b":{"history":[]}}});
    let s = parse(&v, "сеть", "сеть", Some((1700000061, 60))).unwrap();
    assert_eq!(s.ping, 0);
    assert!(s.manual && s.https_failed.is_empty());
    let mut invalid = v.clone();
    invalid["proxies"]["a"]["history"][0]["time"] = json!(0);
    assert_eq!(
        parse(&invalid, "сеть", "", Some((10, 60))).unwrap().online,
        0
    );
    let s = parse(&v, "сеть", "", Some((1700000060, 60))).unwrap();
    assert_eq!(s.ping, 90);
    assert!(!s.manual && s.enabled);
    v["proxies"]["a"]["history"][0]["delay"] = json!(0);
    assert_eq!(
        parse(&v, "сеть", "", Some((1700000060, 60))).unwrap().level,
        3
    );
}

#[test]
fn invalid_delay_is_neither_a_success_nor_a_failure() {
    use serde_json::json;
    let v = json!({"proxies":{"Auto":{"now":"a","all":["a"]},"a":{"history":[{"delay":65536,"time":100}]}}});
    let state = parse(&v, "Auto", "", Some((101, 60))).unwrap();
    assert_eq!((state.ping, state.online, state.level), (0, 0, 2));
    assert!(state.https_failed.is_empty() && state.history.is_empty());
    assert_eq!(delay_ms(&json!({"delay":65535})), Some(65535));
}

#[test]
fn health_states() {
    use serde_json::json;
    let mut v = json!({"proxies":{"Auto":{"now":"a","all":["a","b"]},"a":{"history":[]},"b":{"history":[{"delay":0}]}}});
    assert_eq!(parse(&v, "Auto", "", None).unwrap().level, 2);
    assert!(parse(&v, "Auto", "", None)
        .unwrap()
        .https_failed
        .contains("b"));
    assert!(!parse(&v, "Auto", "", None)
        .unwrap()
        .https_failed
        .contains("a"));
    v["proxies"]["a"]["history"] = json!([{"delay":0}]);
    assert_eq!(parse(&v, "Auto", "", None).unwrap().level, 3);
    v["proxies"]["a"]["history"] = json!([{"delay":401}]);
    assert_eq!(parse(&v, "Auto", "", None).unwrap().level, 2);
    v["proxies"]["a"]["history"] = json!([{"delay":401},{"delay":125}]);
    let s = parse(&v, "Auto", "", None).unwrap();
    assert_eq!((s.level, s.ping, s.online), (1, 125, 1));
    v["proxies"]["a"]["alive"] = json!(false);
    assert_eq!(parse(&v, "Auto", "", None).unwrap().level, 3);
    assert!(parse(&json!({}), "Auto", "", None).is_err());
}
