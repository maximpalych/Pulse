//! A group selection describes new connections. Existing connections keep
//! their own chains, even after a URLTest result or a manual change.
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

pub struct Group {
    pub kind: String,
    pub choices: Vec<String>,
    pub now: String,
}
pub type Groups = BTreeMap<String, Group>;
pub fn groups(v: &Value) -> Groups {
    v["proxies"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, item)| {
            let all = item["all"].as_array()?;
            if all.is_empty() || crate::endpoint::segment(name).is_err() {
                return None;
            }
            let choices: Vec<_> = all
                .iter()
                .map(|n| n.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()?;
            if choices
                .iter()
                .any(|n| n.is_empty() || n.len() > 1024 || n.chars().any(char::is_control))
            {
                return None;
            }
            Some((
                name.clone(),
                Group {
                    kind: item["type"].as_str().unwrap_or("Group").into(),
                    now: item["now"].as_str().unwrap_or_default().into(),
                    choices,
                },
            ))
        })
        .collect()
}

pub struct Change {
    pub group: String,
    pub previous: String,
    pub target: String,
}
impl Change {
    pub fn valid(&self, groups: &Groups) -> bool {
        groups.get(&self.group).is_some_and(|g| {
            g.kind == "Selector"
                && g.choices.contains(&g.now)
                && g.now == self.previous
                && g.now != self.target
                && crate::endpoint::segment(&self.target).is_ok()
                && g.choices.contains(&self.target)
                && !reachable(groups, &self.target).contains(self.group.as_str())
        })
    }
}
// Traverse once per group, even when many selectors share the same pool.
fn reachable<'a>(groups: &'a Groups, start: &'a str) -> HashSet<&'a str> {
    let mut seen = HashSet::new();
    let mut queue = vec![start];
    while let Some(n) = queue.pop() {
        if seen.insert(n) {
            if let Some(g) = groups.get(n) {
                queue.extend(g.choices.iter().map(String::as_str));
            }
        }
    }
    seen
}
pub fn service(name: &str) -> bool {
    matches!(
        name,
        "DIRECT" | "REJECT" | "REJECT-DROP" | "PASS" | "COMPATIBLE"
    )
}
pub fn path<'a>(groups: &'a Groups, start: &'a str) -> Vec<&'a str> {
    let mut current = start;
    let mut path = vec![start];
    let mut seen = HashSet::new();
    while let Some(g) = groups.get(current) {
        if !seen.insert(current)
            || g.kind == "LoadBalance"
            || g.now.is_empty()
            || !g.choices.contains(&g.now)
        {
            break;
        }
        current = &g.now;
        path.push(current);
    }
    path
}
pub fn expand(v: &mut Value, groups: &Groups, group: &str) -> Result<String, &'static str> {
    if !groups.contains_key(group) {
        return Err("Группа VPN не найдена");
    }
    let chain = path(groups, group);
    let last = *chain.last().unwrap();
    let mut leaves: Vec<_> = reachable(groups, group)
        .into_iter()
        .filter(|n| !groups.contains_key(*n) && !service(n))
        .collect();
    leaves.sort_unstable();
    // Work on this poll's JSON only. Keep the original groups for the menu
    // and use the same history and freshness checks as the classic display.
    v["proxies"][group]["all"] = serde_json::json!(leaves);
    v["proxies"][group]["now"] = Value::String(last.to_owned());
    Ok(chain.join(" → "))
}

fn missing_history(node: &Value) -> bool {
    !node["all"].is_array()
        && node["history"].as_array().is_none_or(Vec::is_empty)
        && !node["extra"][crate::openclash::PROBE_URL]["history"].is_array()
}
pub fn needs_providers(v: &Value, groups: &Groups) -> bool {
    groups.values().any(|g| {
        g.choices
            .iter()
            .any(|name| !service(name) && missing_history(&v["proxies"][name]))
    })
}
pub fn include_providers(v: &mut Value, providers: Value) {
    let Some(proxies) = v["proxies"].as_object_mut() else {
        return;
    };
    let mut nodes = HashMap::new();
    for provider in providers["providers"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        if provider["vehicleType"] == "Compatible" {
            continue;
        }
        for node in provider["proxies"].as_array().into_iter().flatten() {
            let Some(name) = node["name"].as_str() else {
                continue;
            };
            if proxies.get(name).is_some_and(|p| !missing_history(p)) || node["all"].is_array() {
                continue;
            }
            // Ambiguous names cannot be mapped to a provider reliably.
            nodes
                .entry(name)
                .and_modify(|v| *v = None)
                .or_insert(Some(node));
        }
    }
    for (name, node) in nodes {
        if let Some(node) = node {
            proxies.insert(name.into(), node.clone());
        }
    }
}

#[derive(Deserialize)]
pub struct Connections {
    #[serde(deserialize_with = "optional_connections")]
    connections: Vec<Connection>,
}
// Mihomo can return null for an empty list. A missing field is an API error.
fn optional_connections<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<Connection>, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}
// Skip metadata, domains, client addresses and rule payloads entirely.
#[derive(Deserialize)]
struct Connection {
    id: String,
    chains: Vec<String>,
    download: u64,
    upload: u64,
}
#[derive(Default, Copy, Clone, Debug)]
pub struct Load {
    pub count: usize,
    pub measured: bool,
    pub mbps: [f32; 2],
}
pub type Traffic = BTreeMap<String, Load>;
#[derive(Default)]
pub struct Sampler {
    last: Option<Instant>,
    previous: HashMap<String, (String, [u64; 2])>,
}
impl Sampler {
    pub fn sample(&mut self, data: Connections, groups: &Groups, time: Instant) -> Traffic {
        let dt = self
            .last
            .replace(time)
            .map(|t| time.duration_since(t).as_secs_f32())
            .unwrap_or_default();
        let mut totals = Traffic::new();
        let mut next = HashMap::new();
        let members: HashSet<_> = groups
            .values()
            .flat_map(|g| g.choices.iter().map(String::as_str))
            .collect();
        for c in data.connections {
            // Mihomo reports chains in outbound-first order. Count each
            // connection exactly once, including connections on older routes.
            let Some(node) = c.chains.first() else {
                continue;
            };
            if c.id.is_empty()
                || next.contains_key(&c.id)
                || service(node)
                || groups.contains_key(node)
                || !members.contains(node.as_str())
            {
                continue;
            }
            let bytes = [c.download, c.upload];
            let load = totals.entry(node.clone()).or_default();
            load.count += 1;
            if let Some((old, prev)) = self.previous.get(&c.id) {
                if old == node && dt > 0. {
                    load.measured = true;
                    for j in 0..2 {
                        load.mbps[j] += bytes[j].saturating_sub(prev[j]) as f32 * 8e-6 / dt;
                    }
                }
            }
            next.insert(c.id, (node.clone(), bytes));
        }
        self.previous = next;
        totals
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;
    fn example() -> Groups {
        groups(&json!({"proxies":{
            "Work":{"type":"Selector","now":"Auto","all":["Manual","Auto","Back","DIRECT"]},
            "Back":{"type":"Selector","now":"Work","all":["Work"]},
            "Auto":{"type":"URLTest","now":"A","all":["A","B"]},
            "Manual":{"type":"Selector","now":"B","all":["B","A"]},
            "Balance":{"type":"LoadBalance","now":"A","all":["A","B"]}
        }}))
    }
    #[test]
    fn missing_connection_data_is_distinct_from_idle() {
        assert!(serde_json::from_value::<Connections>(json!({})).is_err());
        assert!(
            serde_json::from_value::<Connections>(json!({"connections":null}))
                .unwrap()
                .connections
                .is_empty()
        );
    }
    #[test]
    fn provider_history_only_fills_unambiguous_gaps() {
        let mut v = json!({"proxies":{
            "Pool":{"type":"URLTest","all":["A","B","C"]},
            "A":{"history":[]},
            "B":{"history":[{"delay":23}]}
        }});
        let map = groups(&v);
        assert!(needs_providers(&v, &map));
        include_providers(
            &mut v,
            json!({"providers":{
                "one":{"proxies":[{"name":"A","history":[{"delay":12}]},{"name":"B","history":[]},{"name":"C"}]},
                "two":{"proxies":[{"name":"C"}]}
            }}),
        );
        assert_eq!(v["proxies"]["A"]["history"][0]["delay"], 12);
        assert_eq!(v["proxies"]["B"]["history"][0]["delay"], 23);
        assert!(v["proxies"]["C"].is_null());
    }
    #[test]
    fn changes_are_local_and_revalidated() {
        let mut g = example();
        let mut c = Change {
            group: "Work".into(),
            previous: "Auto".into(),
            target: "Manual".into(),
        };
        assert!(c.valid(&g));
        for n in ["A", "Auto", "Back", "unknown"] {
            c.target = n.into();
            assert!(!c.valid(&g));
        }
        c.target = "DIRECT".into();
        assert!(c.valid(&g));
        g.get_mut("Work").unwrap().now = "Back".into();
        assert!(!c.valid(&g));
        assert_eq!(path(&g, "Work"), ["Work", "Back", "Work"]);
        assert_eq!(path(&g, "Balance"), ["Balance"]);
        for group in ["Auto", "Balance"] {
            let change = Change {
                group: group.into(),
                previous: "A".into(),
                target: "B".into(),
            };
            assert!(!change.valid(&g));
        }
    }
    #[test]
    fn simultaneous_groups_survive_route_changes_and_new_connection_ids() {
        let mut g = example();
        g.get_mut("Manual").unwrap().choices.push("C".into());
        let mut sampler = Sampler::default();
        let start = Instant::now();
        let snapshot = |node: &str| {
            serde_json::from_value(json!({"connections":[
                {"id":"old","chains":["A","Auto","Work"],"download":50,"upload":0},
                {"id":"new","chains":[node,"Manual"],"download":200,"upload":50},
                {"id":"blocked","chains":["REJECT","Work"],"download":1,"upload":0},
                {"id":"other","chains":["PASS"],"download":1,"upload":0}
            ]}))
            .unwrap()
        };
        sampler.sample(snapshot("B"), &g, start);
        g.get_mut("Work").unwrap().now = "DIRECT".into();
        let flows = sampler.sample(snapshot("C"), &g, start + Duration::from_secs(2));
        assert_eq!(flows.len(), 2);
        assert!(flows["A"].measured);
        assert!(!flows["C"].measured);
        assert_eq!(flows["C"].count, 1);
    }
    #[test]
    fn concurrent_connections_count_once_and_use_byte_deltas() {
        let mut sample = Sampler::default();
        let start = Instant::now();
        let data = |bytes: u64| {
            serde_json::from_value(json!({"connections":[
            {"id":"1","chains":["A","Auto","Work"],"download":bytes,"upload":0,"metadata":{"host":"example.org"}},
            {"id":"2","chains":["A","Manual"],"download":0,"upload":bytes},
            {"id":"3","chains":["B","Auto","Work"],"download":bytes,"upload":bytes},
            {"id":"3","chains":["B","Auto"],"download":bytes,"upload":bytes},
            {"id":"4","chains":["DIRECT","Work"],"download":bytes,"upload":bytes},
            {"id":"5","chains":["Manual","Work"],"download":bytes,"upload":bytes}
        ]})).unwrap()
        };
        let first = sample.sample(data(100), &example(), start);
        assert!(!first["A"].measured);
        assert_eq!(first["A"].mbps, [0., 0.]);
        let second = sample.sample(data(250100), &example(), start + Duration::from_secs(2));
        assert_eq!(second.len(), 2);
        assert!(second["A"].measured);
        assert_eq!(second["A"].count, 2);
        assert_eq!(second["B"].count, 1);
        assert_eq!(second["A"].mbps, [1., 1.]);
        assert_eq!(second["B"].mbps, [1., 1.]);
        assert_eq!(
            sample.sample(data(0), &example(), start + Duration::from_secs(3))["A"].mbps,
            [0., 0.]
        );
        assert!(sample
            .sample(
                Connections {
                    connections: Vec::new()
                },
                &example(),
                start + Duration::from_secs(4)
            )
            .is_empty());
        assert!(sample.previous.is_empty());
    }
}
