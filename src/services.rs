//! Local dashboard selection. Only user-entered domains initiate extra probes.
use crate::{config, data, router};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LIMIT: usize = 12;
static AVAILABLE: Mutex<Vec<String>> = Mutex::new(Vec::new());
struct Samples {
    generation: u64,
    rows: BTreeMap<String, Value>,
}
impl Samples {
    fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.rows.clear();
    }
    fn publish(&mut self, generation: u64, host: &str, row: Value) {
        if generation == self.generation {
            self.rows.insert(host.into(), row);
        }
    }
}
static CACHE: Mutex<Samples> = Mutex::new(Samples {
    generation: 0,
    rows: BTreeMap::new(),
});
pub fn route_changed() {
    CACHE.lock().unwrap().reset()
}
pub fn generation() -> u64 {
    CACHE.lock().unwrap().generation
}

pub fn available() -> Vec<String> {
    AVAILABLE.lock().unwrap().clone()
}

fn parse(line: &str) -> (&str, Option<String>) {
    match line.split_once('=') {
        Some((label, host)) => (label.trim(), Some(host.trim().to_ascii_lowercase())),
        None => (line.trim(), None),
    }
}

fn probe_result(reply: &Value, now: u64) -> Value {
    let v = &reply["vpn"];
    let sampled = reply["checked"]
        .as_u64()
        .unwrap_or_else(|| now.saturating_sub(reply["age_sec"].as_u64().unwrap_or(0)));
    let mut row = json!({"code":-1, "checked":sampled,"custom":true});
    if reply["error"].is_string() || !v.is_object() {
        if reply["error"] == "denied" {
            row["denied"] = true.into();
        }
        return row;
    }
    let status = v["status"].as_u64().unwrap_or(0);
    let Some(code) = v["code"].as_u64() else {
        return row;
    };
    if code == 0 && !(100..600).contains(&status) {
        return row;
    }
    row["code"] = code.into();
    row["status"] = status.into();
    row["ok"] = (code == 0 && (200..400).contains(&status)).into();
    row["ms"] = v["ms"].clone();
    row
}

pub fn ttl(site: &Value) -> u64 {
    if site["custom"] == true {
        config::get()
            .monitor
            .site_seconds
            .saturating_mul(2)
            .saturating_add(30)
    } else {
        150
    }
}

pub fn fresh(site: &Value, now: u64) -> bool {
    let Some(checked) = site["checked"].as_u64() else {
        return false;
    };
    router::recent_stamp(checked, now, ttl(site)) && site["ok"].is_boolean() && site["code"] != -1
}

fn select(sites: &[Value], list: &[String], cache: &BTreeMap<String, Value>) -> Vec<Value> {
    let mut rows: Vec<_> = sites
        .iter()
        .filter(|s| s["kind"] != "service")
        .cloned()
        .collect();
    let source = sites.iter().filter(|s| s["kind"] == "service");
    if list.is_empty() {
        rows.extend(source.take(LIMIT).cloned());
        return rows;
    }
    for line in list.iter().take(LIMIT) {
        let (name, host) = parse(line);
        let sample = match host {
            Some(host) => cache.get(&host),
            None => source.clone().find(|s| {
                s["name"]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase() == name.to_lowercase())
            }),
        };
        let mut row = sample.cloned().unwrap_or_else(|| json!({"code":-1}));
        row["kind"] = "service".into();
        row["name"] = name.into();
        rows.push(row);
    }
    rows
}

pub fn apply(v: &mut Value) {
    if !v.is_object() || v["basic"] == true {
        return;
    }
    let sites = v["sites"].as_array().map(Vec::as_slice).unwrap_or_default();
    let names = sites
        .iter()
        .filter(|s| s["kind"] == "service")
        .filter_map(|s| s["name"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    if !names.is_empty() {
        *AVAILABLE.lock().unwrap() = names;
    }
    let mut cache = CACHE.lock().unwrap();
    if !router::supports(router::SITE) {
        cache.rows.clear();
    }
    let rows = select(sites, &config::get().monitor.services, &cache.rows);
    v["sites"] = Value::Array(rows);
}

pub fn run() {
    let cfg = config::get();
    if cfg.demo() || !cfg.has_router() {
        return;
    }
    let mut hosts = Vec::new();
    for host in cfg
        .monitor
        .services
        .iter()
        .take(LIMIT)
        .filter_map(|line| parse(line).1)
    {
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    if hosts.is_empty() {
        return;
    }
    let interval = Duration::from_secs(cfg.monitor.site_seconds.max(30));
    let mut last = BTreeMap::new();
    let mut route = generation();
    while !crate::lifecycle::stopping() {
        for host in &hosts {
            if crate::lifecycle::stopping() || !router::supports(router::SITE) || router::direct() {
                break;
            }
            let observed = generation();
            if route != observed {
                route = observed;
                last.clear();
            }
            if last
                .get(host)
                .is_some_and(|t: &Instant| t.elapsed() < interval)
            {
                continue;
            }
            last.insert(host, Instant::now());
            let reply = data::site(host);
            if reply["error"] == "busy" {
                // Leave the previous sample and its original expiry untouched.
                if let Some(t) =
                    Instant::now().checked_sub(interval.saturating_sub(Duration::from_secs(3)))
                {
                    last.insert(host, t);
                }
                continue;
            }
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            CACHE
                .lock()
                .unwrap()
                .publish(route, host, probe_result(&reply, now));
        }
        if crate::lifecycle::wait(Duration::from_secs(1)) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_selection() {
        let sites = vec![
            json!({"kind":"wan","name":"Test"}),
            json!({"kind":"service","name":"Known","ok":true}),
        ];
        let mut cache = BTreeMap::new();
        cache.insert("example.org".into(), json!({"ok":false}));
        let list = ["Extra = EXAMPLE.org", "Unknown", "Known"].map(String::from);
        let selected = select(&sites, &list, &cache);
        assert_eq!(selected[0], sites[0]);
        assert_eq!(selected[1]["name"], "Extra");
        assert_eq!(selected[1]["ok"], false);
        assert!(selected[2]["ok"].is_null());
        assert_eq!(selected[3], sites[1]);
        assert_eq!(select(&sites, &[], &cache), sites);
        assert_eq!(select(&sites, &vec!["x".into(); 17], &cache).len(), 13);
    }
    #[test]
    fn rejects_late_probes_after_switch() {
        let mut s = Samples {
            generation: 0,
            rows: BTreeMap::new(),
        };
        s.publish(0, "host", json!(1));
        s.reset();
        assert!(s.rows.is_empty());
        s.publish(1, "host", json!(2));
        s.publish(0, "host", json!(3));
        assert_eq!(s.rows["host"], 2);
    }
    #[test]
    fn per_service_freshness() {
        let cached = probe_result(&json!({"checked":191,"vpn":{"code":0,"status":200}}), 200);
        assert_eq!(cached["checked"], 191);
        let aged = probe_result(&json!({"age_sec":7,"vpn":{"code":0,"status":200}}), 200);
        assert_eq!(aged["checked"], 193);
        let row = json!({"ok":true,"checked":200});
        assert!(fresh(&row, 350));
        assert!(!fresh(&row, 351));
        assert!(!fresh(&row, 12));
        let v = probe_result(&json!({"direct":{"status":200},"vpn":{"code":28}}), 201);
        assert_eq!(v["ok"], false);
        assert!(fresh(&v, 201));
        for reply in [
            json!({"error":"denied"}),
            json!({"vpn":{}}),
            json!({"vpn":{"code":0}}),
        ] {
            let v = probe_result(&reply, 201);
            assert!(!fresh(&v, 201));
            assert!(v["ok"].is_null());
        }
    }
}
