//! Read-only OpenWrt collection over the existing authenticated SSH session.
//! The router receives Lua on stdin. No resident package or listener is installed.
use crate::{config, endpoint, ssh};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "Некорректный ответ роутера";
const PREFIX: &str = "/cgi-bin/pulse-monitor";
const OPTIONS: &str = r#"
local cfg={}
local ok,obj=pcall(json.parse,read("/etc/pulse-monitor.json"))
if ok and type(obj)=="table" and obj.version==2 then cfg=obj end
-- Discover a coherent telemetry bundle rather than scanning individual documents.
local function discover()
 for name in fs.dir("/etc") do
  if name:match("^[%w_%-]+$") then
   local dir="/etc/"..name
   local archive=dir.."-archives"
   if fs.stat(dir.."/subscription.json","type")=="reg" and
      (fs.stat(archive.."/index","type")=="reg" or fs.stat("/tmp/"..name.."-stability.json","type")=="reg") then
    cfg.subscription_file=cfg.subscription_file or dir.."/subscription.json"
    cfg.backup_file=cfg.backup_file or archive.."/latest"
    cfg.pc_backup_file=cfg.pc_backup_file or dir.."/pc-backup"
    cfg.stability_file=cfg.stability_file or "/tmp/"..name.."-stability.json"
    cfg.failopen_file=cfg.failopen_file or "/tmp/"..name.."-fo.state"
    break
   end
  end
 end
end
discover()
"#;
const NETWORK: &str = r#"
local function option(name)
 local f=io.popen("uci -q get openclash.config."..name)
 if not f then return end
 local s=f:read("*l"); f:close()
 return s
end
local raw=option("config_path") or ""
local filename=raw:match("([^/]+)$")
local live=filename and "/etc/openclash/"..filename
-- Handle only simple block-style listener fields, in any order. Never
-- combine fields across sequence items, nested maps or YAML sections.
local function listener_port(lines)
 local active,entry,depth,bytes=false,nil,nil,0
 local indent
 local function candidate()
  if not entry or entry.type~="socks" or entry.listen~="127.0.0.1" or
     not (entry.name or ""):match("^[%w_%-]*%-site$") then return end
  local port=tonumber(entry.port)
  if port and port>=1 and port<=65535 and port%1==0 then return port end
 end
 for line in lines do
  bytes=bytes+#line+1
  if bytes>4194304 then return end
  line=line:gsub("%s+#.*$",""):gsub("%s+$","")
  if line~="" and not line:match("^%s*#") then
   local head,field=line:match("^( *%- +)(.*)$")
   if line:match("^%S") and not head then
    if active then return candidate() end
    active=line:match("^listeners:$")~=nil
   elseif active then
    if head and (not indent or #head:match("^ *")==indent) then
     indent=#head:match("^ *")
     local port=candidate()
     if port then return port end
     entry,depth={},#head
    else
     head,field=line:match("^( *)(.*)$")
    end
    if entry and #head==depth then
     local k,v=field:match("^([%w_%-]+):%s*(.*)$")
     if k=="type" or k=="name" or k=="listen" or k=="port" then
      local value=v:match("^'([%w_%.%-]+)'$") or v:match('^"([%w_%.%-]+)"$') or v:match("^[%w_%.%-]+$")
      if entry[k] or not value then entry=nil else entry[k]=value end
     end
    end
   end
  end
 end
 return candidate()
end
local function site_port()
 if not live then return end
 local f=io.open(live,"r")
 if not f then return end
 local port=listener_port(f:lines())
 f:close()
 return port
end
if not cfg.site_proxy_port then
 cfg.site_proxy_port=site_port()
 cfg.site_proxy_type="socks5"
end
cfg.direct_interface=cfg.direct_interface or default_device()
if cfg.services_via_proxy==nil then cfg.services_via_proxy=true end
if cfg.service_proxy_dns==nil then cfg.service_proxy_dns=cfg.site_proxy_type=="socks5" end
local has_port=type(cfg.site_proxy_port)=="number" and cfg.site_proxy_port>0 and cfg.site_proxy_port<=65535 and cfg.site_proxy_port%1==0
"#;
const SNAP: &str = r#"
local v=assert(snapshot())
local lan=io.popen("uci -q get network.lan.device")
if lan then
 local name=lan:read("*l"); lan:close()
 if name and v.interfaces[name] and #name<=15 then v.lan_device=name end
end
v.basic=false
v.version=2
local extra=require("telemetry").collect(cfg,os.time())
for k,x in pairs(extra) do v[k]=x end
if not v.failopen and type(cfg.failopen_file)=="string" then
 local phase=read(cfg.failopen_file):match("^(%a+)%s")
 if phase=="normal" or phase=="waiting" or phase=="recovering" or phase=="direct" or phase=="error" then
  v.failopen=phase
 end
end
v.capabilities={tcp=(live and fs.stat(live,"type")=="reg") or (raw~="" and fs.stat(raw,"type")=="reg"),
 site=has_port and cfg.direct_interface~=nil,failopen=v.failopen~=nil,stability=v.stability~=nil,internet=true}
io.write(json.stringify(v))
"#;

pub(super) fn base() -> &'static str {
    include_str!("../openwrt/pulse-monitor")
        .split_once('\n')
        .unwrap()
        .1
        .split("-- End of shared snapshot collector")
        .next()
        .unwrap()
}
fn snapshot() -> &'static str {
    static LUA: OnceLock<String> = OnceLock::new();
    LUA.get_or_init(|| {
        [
            base(),
            "\npackage.preload.telemetry=function()\n",
            include_str!("../openwrt/telemetry.lua"),
            "\nend\n",
            OPTIONS,
            NETWORK,
            SNAP,
        ]
        .concat()
    })
}

pub fn backup_paths(url: &str, key: &str) -> Option<(String, String)> {
    let script = [
        base(),
        OPTIONS,
        r#"
 if type(cfg.backup_file)=="string" and type(cfg.pc_backup_file)=="string" then
  local archive=cfg.backup_file:match("^(/etc/[%w_%-]+%-archives)/latest$")
  if archive and fs.stat(archive.."/index","type")=="reg" then
   io.write(json.stringify({archive,cfg.pc_backup_file}))
  end
 end
 "#,
    ]
    .concat();
    let bytes = ssh::exec(url, key, "timeout 6 lua -", script.as_bytes(), 9).ok()?;
    let (dir, ack): (String, String) = serde_json::from_slice(&bytes).ok()?;
    safe_archive(&dir, &ack).then_some((dir, ack))
}

fn safe_archive(dir: &str, ack: &str) -> bool {
    let Some(name) = dir
        .strip_prefix("/etc/")
        .and_then(|s| s.strip_suffix("-archives"))
    else {
        return false;
    };
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        && ack == format!("/etc/{name}/pc-backup")
}
fn checks(host: Option<&str>) -> Result<String> {
    let mut s = [
        base(),
        "\npackage.preload.checks=function()\n",
        include_str!("../openwrt/checks.lua"),
        "\nend\npackage.preload.coord=function()\n",
        include_str!("../openwrt/coord.lua"),
        "\nend\n",
        OPTIONS,
        NETWORK,
    ]
    .concat();
    // Route changes invalidate previous measurements. Never put the server
    // name itself into the Lua script or the shared cache.
    let node = state().node.clone();
    if !node.is_empty() {
        use sha2::{Digest, Sha256};
        use std::fmt::Write;
        s.push_str("\ncfg.pulse_node='");
        for byte in Sha256::digest(node.as_bytes()) {
            write!(s, "{byte:02x}").map_err(|_| INVALID)?;
        }
        s.push_str("'\n");
    }
    if let Some(name) = host {
        if !endpoint::public_domain(name) {
            return Err("Проверьте домен");
        }
        s.push_str(&format!("\nlocal host='{name}'\n"));
        s.push_str(
            r#"
 cfg.sites={{kind="service",name="Site",domain=host}}
 io.write(json.stringify(require("coord").site(cfg,host)))
 "#,
        );
    } else {
        s.push_str("\ncfg.sites=cfg.sites or json.parse([==[");
        s.push_str(include_str!("../openwrt/example.json"));
        s.push_str("]==]).sites\n");
        s.push_str(
            r#"
 if not has_port then
  local wan={}
  for _,row in ipairs(cfg.sites) do if row.kind=="wan" then wan[#wan+1]=row end end
  cfg.sites=wan
 end
 io.write(json.stringify(require("coord").batch(cfg)))
 "#,
        );
    }
    Ok(s)
}

#[derive(Default)]
struct State {
    node: String,
    waiting_since: Option<Instant>,
    status: BTreeMap<String, bool>,
    events: VecDeque<Value>,
    latest: Value,
    next: Option<Instant>,
    generation: u64,
    busy: bool,
}
fn state() -> std::sync::MutexGuard<'static, State> {
    static DATA: OnceLock<Mutex<State>> = OnceLock::new();
    DATA.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl State {
    fn ready(&mut self, now: Instant) -> bool {
        if self.busy || self.next.is_some_and(|t| now < t) {
            return false;
        }
        // Give the independent controller poll time to identify the route.
        !self.node.is_empty()
            || now.duration_since(*self.waiting_since.get_or_insert(now)) >= Duration::from_secs(10)
    }
    fn event(&mut self, v: Value) {
        self.events.push_front(v);
        self.events.truncate(150);
    }
    fn sample(&mut self, v: Value) {
        let rows = v["sites"].as_array().into_iter().flatten();
        // Keep the last known state of skipped probes, but forget removed services.
        let names = rows
            .clone()
            .filter_map(|row| row["name"].as_str())
            .collect::<std::collections::BTreeSet<_>>();
        self.status.retain(|name, _| names.contains(name.as_str()));
        for row in rows {
            let (Some(name), Some(ok), Some(_)) = (
                row["name"].as_str(),
                row["ok"].as_bool(),
                row["code"].as_u64(),
            ) else {
                continue;
            };
            let previous = self.status.insert(name.into(), ok);
            if previous == Some(ok) || previous.is_none() && ok {
                continue;
            }
            self.event(json!({"time":now(),"kind":"service","scope":format!("service:{name}"),"phase":if ok{"up"}else{"down"},"text":format!("{name} {}",if ok{"доступен"}else{"не отвечает"})}));
        }
        self.latest = v;
    }
    fn merge(&self, v: &mut Value) {
        if self.latest["checked"]
            .as_u64()
            .is_some_and(|t| now().checked_sub(t).is_some_and(|age| age <= 150))
        {
            for k in ["checked", "internet", "sites"] {
                v[k] = self.latest[k].clone();
            }
            if !crate::router::recent_stamp(v["checked"].as_u64().unwrap_or_default(), now(), 75) {
                v["internet"] = "unknown".into();
            }
        } else {
            v["internet"] = "unknown".into();
        }
        let mut events = self.events.iter().cloned().collect::<Vec<_>>();
        if let Some(extra) = v["events"].as_array() {
            events.extend_from_slice(extra)
        }
        events.sort_by_key(|e| std::cmp::Reverse(e["time"].as_u64().unwrap_or_default()));
        events.truncate(150);
        v["events"] = events.into();
    }
}
fn active(url: &str) -> bool {
    let cfg = config::get();
    !cfg.demo() && cfg.router_url == url
}
pub fn observe(url: &str, proxies: &Value) {
    if !active(url) {
        return;
    }
    let cfg = &config::get().mihomo;
    let p = proxies.get("proxies").unwrap_or(proxies);
    let selected = p[&cfg.selector]["now"]
        .as_str()
        .filter(|n| !n.is_empty() && *n != cfg.auto_group)
        .or_else(|| p[&cfg.auto_group]["now"].as_str());
    let Some(node) =
        selected.filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
    else {
        return;
    };
    let mut st = state();
    if st.node != node {
        st.node = node.into();
        st.generation = st.generation.wrapping_add(1);
        st.latest = Value::Null;
        st.next = None;
        st.event(json!({"time":now(),"kind":"vpn","scope":"vpn","text":format!("VPN · {node}")}));
    }
}
fn refresh(url: &str, key: &str) {
    let mut st = state();
    if crate::lifecycle::stopping() || !st.ready(Instant::now()) {
        return;
    }
    st.busy = true;
    st.next = Some(Instant::now() + Duration::from_secs(60));
    let generation = st.generation;
    drop(st);
    let (url, key) = (url.to_owned(), key.to_owned());
    let worker = crate::lifecycle::spawn("ssh-services", move || {
        let result = checks(None)
            .and_then(|script| ssh::exec(&url, &key, "timeout 50 lua -", script.as_bytes(), 54))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let mut st = state();
        st.busy = false;
        if generation != st.generation {
            return;
        }
        if result.as_ref().is_some_and(|v| v["error"] == "busy") {
            // Avoid retrying every snapshot while another client holds the lock.
            st.next = Some(Instant::now() + Duration::from_secs(5));
        }
        if let Some(v) = result.filter(|v| v["sites"].is_array()) {
            st.sample(v)
        }
    });
    if worker.is_err() {
        state().busy = false;
    }
}

pub fn report(url: &str, key: &str, path: &str) -> Result<Vec<u8>> {
    let suffix = path.strip_prefix(PREFIX).ok_or(INVALID)?;
    if let Some(host) = suffix.strip_prefix("?site=") {
        return ssh::exec(
            url,
            key,
            "timeout 15 lua -",
            checks(Some(host))?.as_bytes(),
            18,
        );
    }
    if !suffix.is_empty() {
        return Err(INVALID);
    }
    let bytes = ssh::exec(url, key, "timeout 7 lua -", snapshot().as_bytes(), 10)?;
    let mut v = serde_json::from_slice::<Value>(&bytes).map_err(|_| INVALID)?;
    if !v.is_object() {
        return Err(INVALID);
    }
    if active(url) {
        refresh(url, key);
        state().merge(&mut v);
    }
    serde_json::to_vec(&v).map_err(|_| INVALID)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_limits() {
        assert!(checks(Some("example.org")).is_ok());
        assert!(checks(Some("x';os.execute('whoami')")).is_err());
        assert!(checks(Some("localhost")).is_err());
        assert!(checks(Some("device.local")).is_err());
        assert_eq!(
            report("", "", "/cgi-bin/pulse-monitor?internet"),
            Err(INVALID)
        );
        assert!(safe_archive("/etc/unit-archives", "/etc/unit/pc-backup"));
        assert!(!safe_archive(
            "/etc/../root-archives",
            "/etc/../root/pc-backup"
        ));
        assert!(!safe_archive("/etc/unit-archives", "/etc/other/pc-backup"));
        assert!(!snapshot().contains("REMOTE_ADDR"));
    }
    #[test]
    fn a_readded_service_does_not_inherit_the_previous_outage() {
        let mut s = State::default();
        for code in [28, -1] {
            s.sample(json!({"sites":[{"name":"Sample","code":code,"ok":false}]}));
        }
        assert_eq!(s.status.get("Sample"), Some(&false));
        s.sample(json!({"sites":[]}));
        assert!(s.status.is_empty());
        s.sample(json!({"sites":[{"name":"Sample","code":0,"ok":true}]}));
        assert_eq!(s.events.len(), 1);
    }
    #[test]
    fn initial_route_and_expiry() {
        let mut s = State::default();
        let start = Instant::now();
        assert!(!s.ready(start));
        assert!(s.ready(start + Duration::from_secs(10)));
        s.node = "first".into();
        assert!(s.ready(start));
        s.latest = json!({"checked":now()-80,"sites":[],"internet":"up"});
        let mut out = json!({});
        s.merge(&mut out);
        assert!(out["sites"].is_array());
        assert_eq!(out["internet"], "unknown");
    }
    #[test]
    fn outages() {
        let mut s = State::default();
        for (code, ok) in [(0, true), (28, false), (28, false), (-1, true), (0, true)] {
            s.sample(json!({"checked":now(),"sites":[{"name":"Sample","code":code,"ok":ok}],"internet":"up"}));
        }
        let mut v = json!({});
        s.merge(&mut v);
        assert_eq!(v["events"][0]["phase"], "up");
        assert_eq!(v["events"][1]["phase"], "down");
        assert_eq!(v["events"].as_array().unwrap().len(), 2);
        assert_eq!(v["internet"], "up");
        s.latest["checked"] = 0.into();
        let mut v = json!({});
        s.merge(&mut v);
        assert_eq!(v["internet"], "unknown");
        assert!(v["sites"].is_null());
    }
}
