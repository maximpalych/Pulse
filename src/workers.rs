//! Scheduling and cross-component orchestration for a single monitoring session.
use crate::{
    alerts, clean, config, data, lifecycle, router, services, session, state, tcp, Action, State,
};
use std::{
    collections::HashMap,
    sync::{atomic::Ordering::Relaxed, mpsc},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsWindowVisible, PostMessageW, WM_APP},
};

pub(super) fn start(id: usize) -> std::io::Result<()> {
    let c = config::get();
    lifecycle::spawn("journal", move || follow_log(id))?;
    let (tx, rx) = mpsc::channel();
    *session().control.lock().unwrap() = Some(tx);
    if !c.demo() && c.mihomo.routing.traffic {
        lifecycle::spawn("route traffic", move || traffic_worker(id))?;
    }
    if c.has_router() {
        lifecycle::spawn("telemetry", move || watch(id))?;
        lifecycle::spawn("services", services::run)?;
        lifecycle::spawn("wan", move || alerts::net_loop(id))?;
        if c.ssh() && c.ssh_backups {
            lifecycle::spawn("backup", sync_worker)?;
        }
        if c.demo() || c.tcp_enabled {
            lifecycle::spawn("tcp", move || tcp_worker(id))?;
        }
    }
    lifecycle::spawn("controller", move || worker(id, rx))
}

fn traffic_worker(id: usize) {
    use crate::routing::Sampler;
    let mut samples = Sampler::default();
    let visible = || unsafe { IsWindowVisible(id as HWND) != 0 };
    while !lifecycle::stopping() {
        let groups = state().groups.clone();
        if !visible() || groups.is_empty() {
            samples = Sampler::default();
            *session().flows.lock().unwrap() = None;
            if lifecycle::wait(Duration::from_millis(500)) {
                break;
            }
            continue;
        }
        let result =
            config::secret().and_then(|key| crate::mihomo::supplemental(&key, "/connections"));
        if lifecycle::stopping() {
            break;
        }
        let traffic = match result {
            Ok(data) if visible() => Some(samples.sample(data, &groups, Instant::now())),
            _ => {
                samples = Sampler::default();
                None
            }
        };
        *session().flows.lock().unwrap() = traffic;
        unsafe {
            PostMessageW(id as HWND, WM_APP + 2, 0, 0);
        }
        if lifecycle::wait(Duration::from_secs(2)) {
            break;
        }
    }
}

// TCP grants and the controller poll have independent schedules. Never probe
// nodes from a group after a failed read.
// A local bridge may return no permitted targets between measurement windows.
// Keep only latencies, never reuse destination addresses or extend a permission.
fn apply_tcp(
    map: &mut HashMap<String, u64>,
    results: HashMap<String, u64>,
    waiting: bool,
    age: Duration,
    interval: Duration,
) {
    if !waiting || age >= interval + Duration::from_secs(100) {
        *map = results;
    }
}
#[test]
fn tcp_window_does_not_erase_or_extend_samples() {
    let interval = Duration::from_secs(180);
    let mut map = HashMap::from([("node".to_string(), 42)]);
    for age in [180, 190, 270] {
        apply_tcp(
            &mut map,
            HashMap::new(),
            true,
            Duration::from_secs(age),
            interval,
        );
        assert_eq!(map["node"], 42);
    }
    apply_tcp(
        &mut map,
        HashMap::new(),
        true,
        Duration::from_secs(280),
        interval,
    );
    assert!(map.is_empty());
    apply_tcp(
        &mut map,
        HashMap::from([("node".to_string(), 0)]),
        false,
        Duration::ZERO,
        interval,
    );
    assert_eq!(map["node"], 0);
    apply_tcp(&mut map, HashMap::new(), false, Duration::ZERO, interval);
    assert!(map.is_empty());
}
fn tcp_worker(id: usize) {
    let c = config::get();
    let interval = Duration::from_secs(c.intervals.tcp_seconds);
    let mut due = Instant::now();
    let mut last_sample = due;
    while !lifecycle::wait(Duration::from_millis(500)) {
        if !router::tcp_allowed() || router::direct() {
            continue;
        }
        if Instant::now() < due && !session().dirty.load(Relaxed) {
            continue;
        }
        let names = {
            let current = state();
            if !current.enabled || current.rows.is_empty() {
                continue;
            }
            session().dirty.store(false, Relaxed);
            current.rows.iter().map(|r| r.1.clone()).collect()
        };
        session().testing.store(true, Relaxed);
        unsafe {
            PostMessageW(id as HWND, WM_APP + 2, 0, 0);
        }
        let start = Instant::now();
        let result = data::measure(names);
        if lifecycle::stopping() {
            break;
        }
        let reason = result.as_ref().err().copied();
        let waiting = reason.is_some();
        let results = result.unwrap_or_default();
        due = if waiting {
            Instant::now() + Duration::from_secs(15)
        } else {
            start + interval
        };
        {
            let mut map = tcp();
            if !session().dirty.load(Relaxed) && router::tcp_allowed() && !router::direct() {
                if !results.is_empty() {
                    last_sample = start;
                }
                apply_tcp(&mut map, results, waiting, last_sample.elapsed(), interval);
                *session().tcp_error.lock().unwrap() = reason;
                session().tcp_wait.store(waiting, Relaxed);
            }
        }
        session().testing.store(false, Relaxed);
        unsafe {
            PostMessageW(id as HWND, WM_APP + 2, 0, 0);
        }
    }
}

// HTTPS sorting changes on every poll. Only a different membership
// invalidates the independent TCP samples.
fn membership_changed(old: &State, new: &State) -> bool {
    if !old.enabled || old.total != new.total || old.rows.len() != new.rows.len() {
        return true;
    }
    if old.rows.iter().zip(&new.rows).all(|(a, b)| a.1 == b.1) {
        return false;
    }
    let previous: std::collections::HashSet<_> = old.rows.iter().map(|r| r.1.as_str()).collect();
    let current: std::collections::HashSet<_> = new.rows.iter().map(|r| r.1.as_str()).collect();
    previous != current
}

#[test]
fn tcp_samples_survive_reordering_but_not_replacement() {
    let snapshot = |a: &str, b: &str| State {
        enabled: true,
        total: 2,
        rows: vec![(3, a.into()), (8, b.into())],
        ..Default::default()
    };
    let old = snapshot("A", "B");
    assert!(!membership_changed(&old, &snapshot("B", "A")));
    assert!(!membership_changed(&old, &old));
    assert!(membership_changed(&old, &snapshot("A", "A")));
    assert!(membership_changed(&old, &snapshot("B", "C")));
    assert!(membership_changed(&State::default(), &old));
}

fn worker(id: usize, rx: mpsc::Receiver<Action>) {
    let notify = move || unsafe {
        PostMessageW(id as HWND, WM_APP + 2, 0, 0);
    };
    let mut cmd = None;
    let mut vpn = alerts::Vpn::default();
    let mut selection = Selection::default();
    let mut last_api = None;
    while !lifecycle::stopping() {
        let force = matches!(cmd, Some(Action::Check));
        let mut joined = false;
        let success = match &cmd {
            Some(Action::Route(change)) => crate::mihomo::switch_route(change).is_ok(),
            Some(Action::Set(name)) => data::choose(name),
            Some(Action::Check) => match data::check() {
                Err(crate::openclash::BUSY) => {
                    joined = true;
                    true
                }
                result => result.is_ok(),
            },
            None => true,
        };
        if lifecycle::stopping() {
            break;
        }
        let mut new = data::read();
        if lifecycle::stopping() {
            break;
        }
        if !config::get().demo() && last_api != Some(new.enabled) {
            alerts::record(if new.enabled {
                "Mihomo · Подключение установлено"
            } else {
                &new.label
            });
            last_api = Some(new.enabled);
        }
        vpn.observe(id, &new);
        selection.observe(&new);
        if joined && new.enabled {
            new.label = "VPN проверяет другой ПК".into();
        }
        let changed = router::tcp_allowed() && new.enabled && membership_changed(&state(), &new);
        if let Some(ref action) = cmd {
            let valid = match action {
                Action::Route(change) => new
                    .groups
                    .get(&change.group)
                    .is_some_and(|g| g.now == change.target),
                Action::Set(n) if n == &config::get().mihomo.auto_group => !new.manual,
                Action::Set(n) => new.manual && new.now == *n,
                Action::Check => true,
            };
            // A lost PUT response can still mean success. Trust the readback and never retry a write.
            session().failed.store(
                new.enabled && (!valid || (!success && matches!(action, Action::Check))),
                Relaxed,
            );
        } else if new.enabled {
            session().failed.store(false, Relaxed);
        }
        let interval = if !new.enabled {
            config::get().intervals.poll_seconds.min(10)
        } else {
            config::get().intervals.poll_seconds
        };
        {
            let mut current = state();
            *current = new;
            if changed
                || !current.enabled
                || (force && (config::get().demo() || config::get().ssh()))
            {
                // Invalidate pending results before releasing the map lock.
                session().dirty.store(true, Relaxed);
                if changed || !current.enabled {
                    tcp().clear();
                }
            }
        }
        if cmd.is_some() {
            session().busy.store(false, Relaxed);
        }
        notify();
        cmd = match rx.recv_timeout(Duration::from_secs(interval)) {
            Ok(action) => Some(action),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
    }
}
fn watch(id: usize) {
    let mut rev = None;
    let mut tracker = alerts::Tracker::default();
    while !lifecycle::stopping() {
        let mut next = data::snapshot().unwrap_or_default();
        if lifecycle::stopping() {
            return;
        }
        let (feature_change, reset_tcp) = router::observe_features(&mut next);
        if reset_tcp {
            session().dirty.store(true, Relaxed);
            tcp().clear();
        }
        if config::get().demo() && session().direct_demo.load(Relaxed) {
            next["failopen"] = "direct".into();
        }
        let (mode, changed) = router::update_mode(&next);
        let prev_hot = alerts::hot();
        let prev_temp = alerts::temp() / 1000;

        services::apply(&mut next);
        tracker.observe(id, &next, mode);
        let changed = changed
            || feature_change
            || prev_hot != alerts::hot()
            || prev_temp != alerts::temp() / 1000;
        if let Some(r) = next["rev"].as_str() {
            if rev.as_ref().is_some_and(|old| old != r) {
                session().dirty.store(true, Relaxed);
            }
            rev = Some(r.to_owned());
        }
        router::publish(next);
        unsafe {
            if changed || IsWindowVisible(id as HWND) != 0 {
                PostMessageW(id as HWND, WM_APP + 2, 0, 0);
            }
        }
        for i in 0..8 {
            if lifecycle::wait(Duration::from_millis(500)) {
                return;
            }
            if i >= 3 && unsafe { IsWindowVisible(id as HWND) != 0 } {
                break;
            }
        }
    }
}

fn follow_log(id: usize) {
    let path = alerts::path();
    let mut stamp = None;
    while !lifecycle::stopping() {
        if session().events.refresh(&path, &mut stamp).unwrap_or(false) && !lifecycle::stopping() {
            unsafe {
                PostMessageW(id as HWND, WM_APP + 2, 0, 0);
            }
        }
        if lifecycle::wait(Duration::from_secs(1)) {
            return;
        }
    }
}
fn sync_worker() {
    let c = crate::config::get();
    let Some(ip) = crate::endpoint::address(&c.url) else {
        return;
    };
    let local = crate::config::profile().join(format!("backups-{ip}"));
    let mut failed = false;
    while !crate::lifecycle::stopping() {
        let synced =
            crate::ssh_metrics::backup_paths(&c.url, &c.router_key).is_some_and(|(dir, ack)| {
                crate::ssh_backup::sync(&c.url, &c.router_key, &dir, &ack, &local).is_ok()
            });
        if crate::lifecycle::stopping() {
            break;
        }
        if failed == synced {
            crate::alerts::record(if synced {
                "Синхронизация копий восстановлена"
            } else {
                "Не удалось получить резервные копии"
            });
            failed = !synced;
        }
        if crate::lifecycle::wait(Duration::from_secs(if synced { 600 } else { 120 })) {
            break;
        }
    }
}

#[derive(Default)]
struct Selection(Option<(String, bool)>);
impl Selection {
    fn change(&mut self, s: &State) -> Option<String> {
        if !s.enabled || s.now.is_empty() {
            return None;
        }
        if self
            .0
            .as_ref()
            .is_some_and(|(name, manual)| *name == s.now && *manual == s.manual)
        {
            return None;
        }
        let prev = self.0.replace((s.now.clone(), s.manual))?;
        let mode = if !s.route.is_empty() {
            config::get().mihomo.displayed()
        } else if s.manual {
            "вручную"
        } else {
            "авто"
        };
        let clean_name = |name: &str| {
            clean(name)
                .chars()
                .filter(|ch| !ch.is_control())
                .take(120)
                .collect::<String>()
        };
        Some(if prev.0 == s.now {
            format!("Режим VPN · {mode} · {}", clean_name(&s.now))
        } else {
            format!(
                "VPN · {mode} · {} → {}",
                clean_name(&prev.0),
                clean_name(&s.now)
            )
        })
    }
    fn observe(&mut self, s: &State) {
        if let Some(msg) = self.change(s) {
            services::route_changed();
            alerts::record(&msg)
        }
    }
}

#[test]
fn switch_not_poll() {
    let mut recorder = Selection::default();
    let mut state = State {
        enabled: true,
        now: "a".into(),
        ..Default::default()
    };
    assert_eq!(recorder.change(&state), None);
    state.now = "b".into();
    assert_eq!(recorder.change(&state).unwrap(), "VPN · авто · a → b");
    assert_eq!(recorder.change(&state), None);
    state.manual = true;
    assert!(recorder.change(&state).is_some());
    assert_eq!(recorder.change(&State::default()), None);
    assert_eq!(recorder.change(&state), None);
}

#[test]
#[ignore = "Live SSH profile. Runs the selected group's delay check, temporary TCP rules and archive sync if enabled"]
fn extended_live() {
    use crate::{adapter, config, data, mihomo, ssh_backup, ssh_metrics, ssh_tcp};
    assert_eq!(std::env::var("PULSE_TEST_EXTENDED").as_deref(), Ok("yes"));
    config::init().unwrap();
    let c = config::get();
    assert!(c.ssh() && c.has_router());
    let (url, key) = (&c.url, &c.router_key);
    let start = data::snapshot().unwrap();
    assert_eq!(start["version"], 2);
    println!(
        "capabilities {} failopen {} snapshot keys {:?}",
        start["capabilities"],
        start["failopen"],
        start.as_object().unwrap().keys().collect::<Vec<_>>()
    );
    assert!(data::read().enabled);
    let names: Vec<_> = data::read().rows.into_iter().map(|r| r.1).collect();
    assert!(!names.is_empty());
    let group = &c.mihomo.auto_group;
    if c.tcp_enabled {
        let count = data::probe_router(url, key, &c.wan, &c.lan, true, &names, group).unwrap();
        println!("TCP targets {count}");
        let targets = ssh_tcp::targets(url, key, group, true).unwrap();
        let samples = adapter::tcp(&serde_json::from_slice(&targets).unwrap(), &names).unwrap();
        let success = samples.values().filter(|v| **v > 0).count();
        println!("TCP reachable {success}/{}", samples.len());
        assert!(success > 0);
    }
    if c.ssh_backups {
        let (dir, ack) = ssh_metrics::backup_paths(url, key).unwrap();
        let local = config::profile().join(format!(
            "backups-{}",
            crate::endpoint::address(url).unwrap()
        ));
        ssh_backup::sync(url, key, &dir, &ack, &local).unwrap();
        println!("archives {}", std::fs::read_dir(local).unwrap().count());
    }
    let site = mihomo::report(url, key, mihomo::Report::Site("example.org")).unwrap();
    println!(
        "manual site keys {:?}",
        site.as_object().unwrap().keys().collect::<Vec<_>>()
    );
    assert_eq!(data::check(), Ok(()));
    for _ in 0..28 {
        let v = data::snapshot().unwrap();
        if let Some(rows) = v["sites"].as_array().filter(|rows| !rows.is_empty()) {
            println!(
                "sites {}, online {}, WAN {}, events {}",
                rows.len(),
                rows.iter().filter(|row| row["ok"] == true).count(),
                v["internet"],
                v["events"].as_array().map_or(0, Vec::len)
            );
            assert!(data::read().enabled);
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    panic!("no site samples");
}
