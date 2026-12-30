//! RouterOS 7 telemetry. All CLI text is constant; interface names stay on the PC.
use crate::config::SshKeyLogin as Connection;
use serde_json::{json, Value};

const METRICS: &str = concat!(
    r#":put ("U|" . [:tonsec [/system/resource/get uptime]] . "|" . [/system/resource/get cpu-load]); "#,
    r#":do { :put ("M|" . [/system/resource/get total-memory] . "|" . [/system/resource/get free-memory]) } on-error={}; "#,
    r#":do { :put ("D|" . [/system/resource/get total-hdd-space] . "|" . [/system/resource/get free-hdd-space]) } on-error={}; "#,
    r#":do { :put ("T|" . [/system/health/get [find name="cpu-temperature"] value]) } on-error={}; "#,
    r#":foreach i in=[/interface/find] do={ :do { :put ("I|" . [/interface/get $i rx-byte] . "|" . [/interface/get $i tx-byte] . "|" . [/interface/get $i name]) } on-error={} }; :put "END""#
);

fn decode(bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut v = json!({"basic":true,"interfaces":{}});
    let mut complete = false;
    for line in text.lines().filter(|s| !s.is_empty()) {
        if complete {
            return None;
        }
        if line == "END" {
            complete = true;
            continue;
        }
        let mut fields = line.splitn(4, '|');
        let tag = fields.next()?;
        let Some(a) = fields.next().and_then(|s| s.parse::<u64>().ok()) else {
            continue;
        };
        let b = fields.next().and_then(|s| s.parse::<u64>().ok());
        match (tag, b) {
            ("U", Some(cpu)) if cpu <= 100 && v["time"].is_null() => {
                v["time"] = json!(a as f64 / 1e9);
                v["cpu_percent"] = json!(cpu);
            }
            ("M", Some(free)) if a >= 1024 && free <= a => {
                v["ram"] = json!([a / 1024, free / 1024])
            }
            ("D", Some(free)) if a >= 1024 && free <= a => {
                v["disk"] = json!([a / 1024, (a - free) / 1024])
            }
            ("T", None) if a < 150 => v["cpu_temp"] = json!(a * 1000),
            ("I", Some(tx)) => {
                let name = fields.next()?;
                if !name.is_empty() && !name.chars().any(char::is_control) {
                    v["interfaces"][name] = json!([a, tx]);
                }
            }
            _ => (),
        }
    }
    (complete && crate::adapter::valid_snapshot(&v)).then_some(v)
}

pub fn snapshot(c: &Connection) -> Result<Value, &'static str> {
    decode(&crate::ssh::routeros(c, METRICS)?).ok_or("Нет метрик RouterOS")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_fields_and_units() {
        let raw=b"U|42000000000|21\r\nM|4096|1024\r\nD|8192|2048\r\nT|46\r\nI|100|200|wan 1\r\nI|300|400|vlan|2\r\nEND\r\n";
        let v = decode(raw).unwrap();
        assert_eq!(v["time"], 42.0);
        assert_eq!(v["cpu_percent"], 21);
        assert_eq!(v["ram"], json!([4, 1]));
        assert_eq!(v["disk"], json!([8, 6]));
        assert_eq!(v["cpu_temp"], 46000);
        assert_eq!(crate::router::features(&v), 0);
        crate::adapter::check_setup(&v, "wan 1", "vlan|2", false).unwrap();
        assert!(crate::adapter::check_setup(&v, "wan 1", "vlan|2", true).is_err());
        let partial = decode(b"U|1000000000|0\nD|10|20\nEND").unwrap();
        assert!(partial["disk"].is_null() && partial["cpu_temp"].is_null());
        assert!(decode(b"U|1100000000|0").is_none());
        assert!(decode(b"U|0|101\nEND").is_none());
    }

    #[test]
    #[ignore = "requires a pinned RouterOS host and a read-only account"]
    fn live_routeros() {
        let var = |name| std::env::var(name).unwrap();
        let c = Connection {
            host: var("PULSE_ROS_HOST"),
            port: 22,
            user: var("PULSE_ROS_USER"),
            identity: var("PULSE_ROS_IDENTITY"),
        };
        let wan = var("PULSE_ROS_WAN");
        let lan = var("PULSE_ROS_LAN");
        let version = crate::ssh::routeros(&c, ":put [/system/resource/get version]").unwrap();
        let version = std::str::from_utf8(&version).unwrap().trim();
        assert!(version.starts_with("7."));
        println!("RouterOS {version}");
        let sample = || {
            let v = snapshot(&c).unwrap();
            crate::adapter::check_setup(&v, &wan, &lan, false).unwrap();
            println!(
                "CPU {}%, temperature {} m°C, RAM {} KiB, disk {} KiB, {} interfaces",
                v["cpu_percent"],
                v["cpu_temp"],
                v["ram"],
                v["disk"],
                v["interfaces"].as_object().unwrap().len()
            );
            crate::adapter::normalize(v, &wan, &lan).unwrap()
        };
        let a = sample();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let b = sample();
        for port in ["eth1", "lan1"] {
            for idx in 0..2 {
                assert!(crate::router::rate(&a, &b, port, idx).is_some());
            }
        }
    }
}
