"""Run the actual CGI in Lua 5.1 using simulated procfs, DNS, curl and LuCI."""
import json
from pathlib import Path
import secrets
import unittest

from lupa.lua51 import LuaRuntime

ROOT = Path(__file__).resolve().parents[1] / "openwrt"


class Gateway(unittest.TestCase):
    def setUp(self):
        lua = self.lua = LuaRuntime(unpack_returned_tuples=True)
        self.files = files = {}
        self.key = secrets.token_hex(32)
        self.env = {"HTTP_AUTHORIZATION": "Bearer " + self.key, "REMOTE_ADDR": "127.0.0.1",
                    "REQUEST_METHOD": "GET", "QUERY_STRING": ""}
        files["/etc/pulse-monitor.key"] = self.key
        files["/proc/uptime"] = "120.0 222"
        files["/proc/stat"] = "cpu 5 0 2 7 0 1 1 1 0 0\n"
        files["/proc/meminfo"] = "MemTotal: 260000 kB\nMemAvailable: 65000 kB\n"
        for name in ("lan1", "eth1"):
            base = "/sys/class/net/" + name + "/"
            for field in ("statistics/rx_bytes", "statistics/tx_bytes", "speed"):
                files[base + field] = "1000"
        self.cfg = json.loads((ROOT / "example.json").read_text(encoding="utf-8"))
        self.extended = True
        g = lua.globals()
        g.getfile = files.get
        g.getenv = self.env.get
        g.parse = lambda s: lua.table_from(json.loads(s), recursive=True)
        g.root = ROOT.as_posix()
        lua.execute("""
        package.path=root.."/?.lua"
        package.loaded["luci.jsonc"]={parse=parse, stringify=function(v) response=v;return "{}" end}
        package.loaded["nixio.fs"]={
          stat=function(p) return getfile(p) end,
          dir=function() local i=0;return function() i=i+1;return ({"lan1","eth1"})[i] end end}
        package.loaded.nixio={getaddrinfo=function() return {{address="1"..".1.1.1"}} end}
        local fs=package.loaded["nixio.fs"]
        fs.mkdir=function()return true end
        fs.lstat=function()return {type="dir",uid=0,modestr="rwx------"} end
        package.loaded.nixio.open=function()
          return {lock=function()return true end,close=function()end}
        end
        os.getenv=getenv
        os.time=function()return 2000000000 end
        os.exit=function() error("done") end
        io.open=function(p)
          local s=getfile(p)
          if s then return {read=function(_,n)if n=="*n" then return tonumber(s:match("^[%d.]+")) end return s:sub(1,n) end,close=function()end} end
        end
        io.write=function(s) status=s end
        probes=0
        io.popen=function(cmd)
          local data="overlay 100 50 50"
          if cmd:find("curl") then probes=probes+1;data="204 0.111 0" end
          return {read=function()return data end,close=function()end}
        end
        """)
        self.cgi = lua.eval('assert(loadfile(root.."/pulse-monitor"))')

    def request(self, query="", status=200):
        if self.extended:
            self.files["/etc/pulse-monitor.json"] = json.dumps(self.cfg)
        self.env["QUERY_STRING"] = query
        self.lua.execute("response=nil;status=nil")
        ok, reason = self.lua.eval("pcall")(self.cgi)
        self.assertFalse(ok)
        self.assertTrue(reason.endswith("done"), reason)
        self.assertTrue(self.lua.globals().status.startswith("Status: " + str(status)))
        return self.lua.globals().response

    def test_route_device_hints(self):
        def route(name, metric, flags="0003", mask="00000000"):
            return f"{name} 00000000 00000000 {flags} 0 0 {metric} {mask} 0 0 0\n"
        table = route("eth1", 10) + route("lan1", 8)
        table += route("eth1", 1, "0000") + route("eth1", 2, mask="00FFFFFF")
        self.files["/proc/net/route"] = table
        self.assertEqual(self.request().wan_device, "lan1")
        self.files["/proc/net/route"] += route("eth1", 8)
        self.assertIsNone(self.request().wan_device)
        self.files["/proc/net/route"] = route("unknown", 1)
        self.assertIsNone(self.request().wan_device)

    def test_ssh_listener_detection(self):
        source = (ROOT.parent / "src/ssh_metrics.rs").read_text(encoding="utf-8")
        parser = source[source.index("local function listener_port("):source.index("local function site_port()")]
        detect = self.lua.execute(parser + r' return function(s) return listener_port(s:gmatch("[^\n]+")) end')
        fields = "listeners:\n  - port: '1080' # local\n    type: socks\n    listen: 127.0.0.1\n    name: probe-site"
        self.assertEqual(detect(fields), 1080)
        self.assertEqual(detect('listeners:\n- name: "x-site"\n  type: socks\n  port: 85\n  listen: 127.0.0.1\nrules:'), 85)
        nested = fields.replace("  - port:", "  - name: outer\n    nested:\n      - port:").replace("\n    type:", "\n        type:").replace("\n    listen:", "\n        listen:").replace("\n    name:", "\n        name:")
        for bad in (nested, fields.replace("listeners", "proxies"), fields.replace("1080", "65536"),
                    fields.replace("    name", "  - name"), fields.replace("127.0.0.1", "0.0.0.0"),
                    fields + "\n    port: 55", fields.replace("    listen", "    inner:\n      listen")):
            self.assertIsNone(detect(bad))

    def test_transport(self):
        self.env["REMOTE_ADDR"] = "192.0.2.1"
        self.request(status=403)
        self.env["HTTPS"] = "on"
        self.env["REQUEST_METHOD"] = "POST"
        self.request(status=405)
        self.env["HTTP_AUTHORIZATION"] = ""
        self.request(status=403)
        self.assertEqual(self.lua.globals().probes, 0)

    def test_legacy(self):
        self.extended = False
        self.assertTrue(self.request().basic)
        self.request("targets", 404)

    def test_proxy_history_rejects_out_of_range(self):
        self.cfg["proxies_file"] = "/proxy"
        self.files["/proxy"] = json.dumps({"proxies": {"node": {"history": [{"delay": 65536}, {"delay": 0}]}}})
        item = self.request().stability.nodes.node
        self.assertEqual((item.history, item.pct), ("0", 0))

    def test_metrics_and_projection(self):
        self.cfg.update(subscription_file="/sub", backup_file="/bak", failopen_file="/mode",
                        stability_file="/nodes")
        self.files.update({"/sub": "subscription-userinfo: upload=1; total=100; private=40",
                           "/bak": "1999999980", "/mode": "direct",
                           "/nodes": '{"nodes":{"test":{"history":"1101"}}}'})
        out = self.request()
        self.assertEqual(out.version, 2)
        self.assertEqual(out.failopen, "direct")
        self.assertEqual(out.backup, 1999999980)
        self.assertEqual(out.subscription.total, 100)
        self.assertIsNone(out.subscription.private)
        self.assertEqual(out.stability.nodes.test.pct, 75)
        self.assertEqual(out.interfaces.eth1[1], 1000)
        self.assertEqual(out.cpu[2], 7)
        self.assertEqual(self.lua.globals().probes, 0)

    def test_utf8_labels_and_controls(self):
        set_locale = self.lua.eval("os.setlocale")
        previous = set_locale(None, "ctype")
        names = ["Яндекс", "a\x00b", "a\nb", "a\x7fb", "a\u0085b"]
        self.cfg["sites"] = [dict(kind="service", name=n, domain="example.org") for n in names]
        try:
            for locale in ("C", "English_United States.1252"):
                if not set_locale(locale, "ctype"):
                    continue
                with self.subTest(locale=locale):
                    result = self.lua.eval('require("checks").run')(
                        self.lua.table_from(self.cfg, recursive=True), 2000000000)
                    self.assertEqual(len(result.sites), 1)
                    self.assertEqual(result.sites[1].name, names[0])
        finally:
            set_locale(previous, "ctype")

    def test_probe_limits_and_cache(self):
        result = self.lua.eval('require("checks").run')(self.lua.table_from(self.cfg, recursive=True), 2000000000)
        self.assertEqual(len(result.sites), 15)
        self.assertEqual(result.internet, "up")
        path = "/var/run/pulse-monitor/sites.json"
        self.files[path] = '{"checked":1999999999,"internet":"up"}'
        report = self.request("internet")
        self.assertEqual(report.internet, "up")
        self.assertEqual(report.checked, 1999999999)
        self.files[path] = '{"checked":1999999900,"internet":"down"}'
        self.assertEqual(self.request("internet").internet, "unknown")
        self.assertEqual(self.lua.globals().probes, 15)

    def test_local_names_never_reach_proxy_dns(self):
        self.cfg.update(services_via_proxy=True, service_proxy_dns=True, site_proxy_type="socks5",
                        site_proxy_port=1080, direct_interface="eth1",
                        sites=[dict(kind="service", name="Private", domain="Device.LOCAL")])
        result = self.lua.eval('require("checks").run')(self.lua.table_from(self.cfg, recursive=True), 2000000000)
        self.assertEqual(len(result.sites), 0)
        self.assertEqual(self.request("site=device.local").error, "denied")
        self.assertEqual(self.lua.globals().probes, 0)

    def test_comparison(self):
        self.request("site=example.org",404)
        self.cfg.update(direct_interface="eth1", site_proxy_port=7890)
        self.assertEqual(self.request("site=example.org").error, "denied")
        self.request("site=a;cmd",404)
        result = self.request("site=www.youtube.com")
        self.assertEqual(result.direct.ms, 111)
        self.assertEqual(result.vpn.status, 204)
        self.assertEqual(self.lua.globals().probes, 2)

    def test_tcp_opt_in_and_filter(self):
        self.cfg.update(targets={"test":["1."+"1.1.1",443],"local":["127.0.0.1",80]})
        self.assertFalse(self.request().capabilities.tcp)
        self.cfg.update(tcp_enabled=True)
        targets = self.request("targets").targets
        self.assertEqual(targets.test[2],443)
        self.assertIsNone(targets["local"])


    def test_auto_targets_expire_and_refresh(self):
        self.cfg.update(tcp_enabled=True,targets_file="/allowed")
        for generated, enabled in [(1999999399,False),(2000000001,False),(2000000000,True)]:
            self.files["/allowed"]=json.dumps({"targets":{"node":["1."+"1.1.1",443]},"generated":generated})
            self.assertEqual(self.request().capabilities.tcp,enabled)
            self.assertEqual(bool(self.request("targets").targets.node),enabled)

    def test_import_only_resolved_public_targets(self):
        self.lua.execute("""
        io.popen=function() return {close=function() end,lines=function()
           local i=0
           return function() i=i+1 return ({"one.test\t443\tOne","two.test\t80\tTwo","END"})[i] end
        end} end
        require("nixio").getaddrinfo=function(h)
          if h=="one.test" then return {{address="1"..".1.1.1"}} end
          return {{address="127.0.0.1"}}
        end
        """)
        data=self.lua.eval('require("targets").collect()')
        self.assertEqual(data.targets.One[2],443)
        self.assertIsNone(data.targets.Two)
        self.assertEqual(data.generated,2000000000)

    def test_scheduled_proxy_dns_and_api(self):
        self.cfg.update(services_via_proxy=True,service_proxy_dns=True,site_proxy_type="socks5",
                        site_proxy_port=1080,sites=[dict(kind="service",name="API",domain="api.openai.com")])
        self.lua.execute("""
        require("nixio").getaddrinfo=function()error("no local DNS") end
        io.popen=function(cmd)
            assert(cmd:find("--socks5-hostname",1,true))
            assert(cmd:find("/v1/models",1,true))
            return {read=function()return "401 0.125 0" end,close=function()end}
        end
        """)
        result=self.lua.eval('require("checks").run')(self.lua.table_from(self.cfg,recursive=True),2000000000)
        self.assertTrue(result.sites[1].ok)
        self.assertEqual(result.sites[1].status,401)

    def test_import_dns_cache_and_failures(self):
        self.lua.execute(r"""
        lookups=0
        local lines={"bad.test\t443\tBad","same.test\t80\tA","same.test\t443\tB",
                     "127.0.0.1\t80\tLocal","END"}
        io.popen=function() return {close=function() end,lines=function()
           local i=0
           return function() i=i+1 return lines[i] end
        end} end
        require("nixio").getaddrinfo=function(h)
          lookups=lookups+1
          if h=="bad.test" then error("lookup failed") end
          return {{address="1"..".1.1.1"}}
        end
        """)
        data=self.lua.eval('require("targets").collect()')
        self.assertEqual(self.lua.globals().lookups,2)
        self.assertEqual(data.targets.A[1],data.targets.B[1])
        self.assertEqual(data.targets.B[2],443)
        self.assertIsNone(data.targets.Bad)
        self.assertIsNone(data.targets.Local)

    def test_incomplete_import_aborts_before_dns(self):
        self.lua.execute(r"""
        io.popen=function()return {close=function()end,lines=function()
          local i=0
          return function() i=i+1 return ({"one.test\t443\tOne"})[i] end
        end} end
        require("nixio").getaddrinfo=function()probes=probes+1 end
        """)
        ok,reason=self.lua.eval('pcall(require("targets").collect)')
        self.assertFalse(ok)
        self.assertIn("incomplete",reason)
        self.assertEqual(self.lua.globals().probes,0)

    def test_event_text_utf8(self):
        self.cfg.update(events_file="/events",stability_file="/nodes")
        self.files["/events"]=json.dumps([{"scope":"backup","phase":"ok","time":1999999999}])
        self.files["/nodes"]=json.dumps({"nodes":{"test":{"history":"1110","reason":"cooldown"}}})
        out=self.request()
        self.assertEqual(out.events[1].text,"Резервная копия · успешно")
        self.assertEqual(out.stability.nodes.test.reason,"Временная пауза")

    def test_https_vlan_and_missing_sensors(self):
        self.env.update(HTTPS="on", REMOTE_ADDR="192.0.2.10")
        self.lua.execute('''
            require("nixio.fs").dir=function()
                local i=0
                return function()
                    i=i+1
                    return ({"lo","eth0.100","br-lan","pppoe-wan"})[i]
                end
            end
            io.popen=function() return nil end
        ''')
        for name in ("eth0.100", "br-lan", "pppoe-wan"):
            base = f"/sys/class/net/{name}/statistics/"
            self.files[base + "rx_bytes"] = "5000000000"
            self.files[base + "tx_bytes"] = "123"
        self.cfg = {"version": 2}
        data = self.request()
        self.assertEqual(set(data.interfaces.keys()), {"eth0.100","br-lan","pppoe-wan"})
        self.assertEqual(data.interfaces["eth0.100"][1], 5000000000)
        self.assertEqual(data.interfaces["pppoe-wan"][3], -1)
        self.assertIsNone(data.disk)
        self.assertIsNone(data.cpu_temp)
        self.assertFalse(data.capabilities.tcp)
        self.assertFalse(data.capabilities.site)
        self.cfg = {"version": 99}
        self.assertEqual(self.request(status=503).error, "config")
