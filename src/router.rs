use crate::config;
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        Mutex,
    },
    time::{Duration, Instant},
};

pub const TCP_CHECK: usize = 1;
pub const SITE: usize = 2;
pub const FAILOPEN: usize = 4;
pub const INTERNET: usize = 8;
pub const STABILITY: usize = 16;
static FEATURES: AtomicUsize = AtomicUsize::new(FAILOPEN | INTERNET);
pub fn supports(feature: usize) -> bool {
    config::get().routeros.is_none() && FEATURES.load(Relaxed) & feature != 0
}
pub fn tcp_allowed() -> bool {
    let c = config::get();
    c.demo() || (c.has_router() && c.tcp_enabled && supports(TCP_CHECK))
}
pub fn features(v: &Value) -> usize {
    if v["basic"] == true {
        return 0;
    }
    let legacy = v["version"].as_u64().unwrap_or(1) < 2;
    [
        ("tcp", TCP_CHECK),
        ("site", SITE),
        ("failopen", FAILOPEN),
        ("internet", INTERNET),
        ("stability", STABILITY),
    ]
    .into_iter()
    .filter(|(k, _)| v["capabilities"][*k].as_bool().unwrap_or(legacy))
    .fold(0, |mask, (_, flag)| mask | flag)
}
#[test]
fn optional_features() {
    use serde_json::json;
    assert_eq!(features(&json!({"basic":true})), 0);
    assert_eq!(features(&json!({"version":2})), 0);
    assert_eq!(
        features(&json!({"version":2,"capabilities":{"tcp":true,"site":false,"internet":true}})),
        TCP_CHECK | INTERNET
    );
    assert_eq!(features(&json!({"time":1})), 31);
}
pub(super) fn recent_stamp(checked: u64, now: u64, ttl: u64) -> bool {
    checked != 0 && checked <= now.saturating_add(60) && now.saturating_sub(checked) <= ttl
}
#[test]
fn reject_clock_jumps_and_stale_observations() {
    assert!(!recent_stamp(0, 10, 150));
    assert!(!recent_stamp(1061, 1000, 150));
    assert!(recent_stamp(1059, 1000, 150));
    assert!(recent_stamp(850, 1000, 150));
    assert!(!recent_stamp(849, 1000, 150));
}
struct InternetObservation {
    observed: Instant,
    status: String,
    checked: Option<u64>,
}
static LAST_INTERNET: Mutex<Option<InternetObservation>> = Mutex::new(None);
// Repeated SSH snapshots include the same cached WAN probe until the next round.
pub fn recent_internet() -> Option<(String, Option<u64>)> {
    LAST_INTERNET
        .lock()
        .unwrap()
        .as_ref()
        .filter(|v| v.observed.elapsed() < Duration::from_secs(20))
        .map(|v| (v.status.clone(), v.checked))
}
static SAMPLES: Mutex<(Value, Value)> = Mutex::new((Value::Null, Value::Null));
#[derive(Clone, Copy)]
pub struct Point {
    pub time: f64,
    pub speeds: [[Option<f64>; 2]; 2],
}
pub static HISTORY: Mutex<std::collections::VecDeque<Point>> =
    Mutex::new(std::collections::VecDeque::new());
pub const NORMAL: usize = 0;
pub const WAITING: usize = 1;
pub const DIRECT: usize = 2;
pub const RECOVERING: usize = 3;
pub const ERROR: usize = 4;
pub const UNKNOWN: usize = 5;
static MODE: AtomicUsize = AtomicUsize::new(UNKNOWN);
pub fn mode() -> usize {
    MODE.load(Relaxed)
}
fn decode(v: &Value) -> usize {
    match v["failopen"].as_str() {
        Some("normal") => NORMAL,
        Some("waiting") => WAITING,
        Some("direct") => DIRECT,
        Some("recovering") => RECOVERING,
        Some("error") => ERROR,
        _ => UNKNOWN,
    }
}
pub fn direct() -> bool {
    matches!(mode(), DIRECT | RECOVERING)
}
pub fn status() -> &'static str {
    match mode() {
        DIRECT => "Аварийный режим",
        RECOVERING => "Возврат к VPN",
        WAITING => "Проверка Mihomo",
        ERROR => "Сбой Fail-Open",
        UNKNOWN => "Нет данных о режиме",
        _ => "Штатный режим",
    }
}
#[test]
fn fallback_is_independent_of_servers() {
    for (phase, mode) in [
        ("normal", NORMAL),
        ("waiting", WAITING),
        ("direct", DIRECT),
        ("recovering", RECOVERING),
        ("error", ERROR),
    ] {
        for online in [0, 30] {
            assert_eq!(
                decode(&serde_json::json!({"failopen":phase,"online":online})),
                mode
            )
        }
    }
    assert_eq!(decode(&Value::Null), UNKNOWN);
}
// Two-second polling needs at most 31 points. Bound memory even if a
// third-party gateway reports an uptime that advances in tiny increments.
const MAX_HISTORY: usize = 64;
fn trim_history(history: &mut std::collections::VecDeque<Point>, time: f64) {
    if history
        .back()
        .is_some_and(|p| time <= p.time || time - p.time > 35.)
    {
        history.clear();
    }
    while history.len() >= MAX_HISTORY || history.front().is_some_and(|p| time - p.time > 60.) {
        history.pop_front();
    }
}
#[test]
fn history_handles_slow_clocks_and_restarts() {
    let mut history = std::collections::VecDeque::new();
    for i in 0..100 {
        let time = i as f64 / 100.;
        trim_history(&mut history, time);
        history.push_back(Point {
            time,
            speeds: [[None; 2]; 2],
        });
    }
    assert_eq!(history.len(), MAX_HISTORY);
    trim_history(&mut history, 0.);
    assert!(history.is_empty());
}
pub fn samples() -> (Value, Value) {
    SAMPLES.lock().unwrap().clone()
}
pub fn cpu(old: &Value, new: &Value) -> Option<f64> {
    if let Some(p) = new
        .get("cpu_percent")
        .and_then(Value::as_f64)
        .filter(|x| (0.0..=100.0).contains(x))
    {
        return Some(p);
    }
    sample_interval(old, new)?;
    let (a, b) = (counter_pair(&old["cpu"])?, counter_pair(&new["cpu"])?);
    let total = b.0.checked_sub(a.0)?;
    let idle = b.1.checked_sub(a.1)?;
    (total > 0 && idle <= total).then(|| 100. * (total - idle) as f64 / total as f64)
}

// Reject resets and long gaps consistently for cumulative CPU and byte counters.
fn sample_interval(old: &Value, new: &Value) -> Option<f64> {
    let start = old["time"].as_f64()?;
    let elapsed = new["time"].as_f64()? - start;
    (start >= 0. && elapsed > 0. && elapsed < 35.).then_some(elapsed)
}

pub(super) fn counter_pair(raw: &Value) -> Option<(u64, u64)> {
    let total = raw[0].as_u64()?;
    let part = raw[1].as_u64()?;
    (total > 0 && part <= total).then_some((total, part))
}

pub fn rate(old: &Value, new: &Value, port: &str, idx: usize) -> Option<f64> {
    let secs = sample_interval(old, new)?;
    for v in [old, new] {
        let link = &v[port][2];
        if !link.is_null() && link.as_u64().unwrap_or(0) == 0 {
            return None;
        }
    }
    let delta = new[port][idx]
        .as_u64()?
        .checked_sub(old[port][idx].as_u64()?)?;
    let mbps = delta as f64 * 8. / secs / 1e6;
    mbps.is_finite().then_some(mbps)
}
#[test]
fn link_down_breaks_the_graph() {
    let a = serde_json::json!({"time":1,"wan":[10,20,0]});
    let b = serde_json::json!({"time":2,"wan":[20,30,100]});
    assert_eq!(rate(&a, &b, "wan", 0), None);
}
#[test]
fn rejects_stale_and_impossible_counters() {
    use serde_json::json;
    let a = json!({"time":1,"cpu":[100,40]});
    for t in [0, 1, 36, 100] {
        assert_eq!(cpu(&a, &json!({"time":t,"cpu":[120,50]})), None);
    }
    for pair in [
        json!([0, 0]),
        json!([10, 11]),
        json!([-1, 1]),
        json!([1]),
        Value::Null,
    ] {
        assert_eq!(counter_pair(&pair), None);
    }
    assert_eq!(counter_pair(&json!([256, 0])), Some((256, 0)));
    let old = json!({"time":0,"cpu":[u64::MAX-2,10],"wan":[0]});
    let next = json!({"time":1,"cpu":[u64::MAX,11]});
    assert_eq!(cpu(&old, &next), Some(50.));
    assert_eq!(
        rate(&old, &json!({"time":1e-310,"wan":[u64::MAX]}), "wan", 0),
        None
    );
}
#[test]
fn counters() {
    let a = serde_json::json!({"time":1,"cpu":[100,40],"lan1":[20,0]});
    let b = serde_json::json!({"time":3,"cpu":[300,190],"lan1":[250020,0]});
    assert_eq!(cpu(&a, &b), Some(25.));
    assert_eq!(rate(&a, &b, "lan1", 0), Some(1.));
    assert_eq!(rate(&b, &a, "lan1", 0), None);
    assert_eq!(cpu(&a, &a), None);
}

pub(super) fn observe_features(next: &mut Value) -> (bool, bool) {
    let mut reset_tcp = false;
    let mut feature_change = false;
    if !next.is_null() {
        let flags = features(next);
        let old = FEATURES.swap(flags, Relaxed);
        feature_change = old != flags;
        if (old ^ flags) & TCP_CHECK != 0 {
            reset_tcp = true;
        }
        if flags & INTERNET == 0 {
            *LAST_INTERNET.lock().unwrap() = None;
            next["internet"] = Value::Null;
        }
    }
    if let Some(status) = next["internet"].as_str() {
        *LAST_INTERNET.lock().unwrap() = Some(InternetObservation {
            observed: Instant::now(),
            status: status.to_owned(),
            checked: next["checked"].as_u64(),
        });
    }
    (feature_change, reset_tcp)
}

pub(super) fn update_mode(next: &Value) -> (usize, bool) {
    let mode = decode(next);
    (mode, MODE.swap(mode, Relaxed) != mode)
}

pub(super) fn publish(next: Value) {
    {
        let mut pair = SAMPLES.lock().unwrap();
        let mut history = HISTORY.lock().unwrap();
        if let Some(time) = next["time"].as_f64() {
            trim_history(&mut history, time);
            let speeds =
                ["eth1", "lan1"].map(|port| [0, 1].map(|idx| rate(&pair.1, &next, port, idx)));
            history.push_back(Point { time, speeds });
        } else {
            history.clear()
        }
        pair.0 = std::mem::replace(&mut pair.1, next);
    }
}
