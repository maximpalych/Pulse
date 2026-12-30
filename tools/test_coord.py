"""Run production Lua in separate VMs with a shared, simulated router tmpfs."""
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import threading
import unittest

from lupa.lua51 import LuaRuntime

ROOT = Path(__file__).resolve().parents[1] / "openwrt"


class Router:
    def __init__(self):
        self.files = {}
        self.locks = {}
        self.now = 100
        self.wall = 1000
        self.calls = 0
        self.secure = True

    def advance(self, seconds):
        self.now += seconds
        self.wall += seconds

    def vm(self):
        lua = LuaRuntime(unpack_returned_tuples=True)
        g = lua.globals()
        g.root = ROOT.as_posix()
        g.trylock = lambda p: self.locks.setdefault(p, threading.Lock()).acquire(False)
        g.unlock = lambda p: self.locks[p].release()
        g.readfile = self.files.get
        g.savefile = self.files.__setitem__
        g.move = lambda a, b: self.files.__setitem__(b, self.files.pop(a)) or True
        g.mono = lambda: self.now
        g.wall = lambda: self.wall
        g.secure = lambda: self.secure
        g.parse = lambda data: lua.table_from(json.loads(data), recursive=True)
        g.stringify = lambda data: json.dumps(dict(data.items()), default=lambda t: dict(t.items()))
        g.count = self.count
        lua.execute("""
        package.path=root.."/?.lua"
        package.loaded["nixio.fs"]={
            mkdir=function()end,
            lstat=function()return {type="dir",uid=secure() and 0 or 1000,modestr="rwx------"} end}
        package.loaded.nixio={open=function(path)
            local held=false
            return {lock=function(_,mode)
                      assert(mode=="tlock")
                      held=trylock(path)
                      return held
                    end,
                    close=function()if held then unlock(path) end end}
        end}
        package.loaded["luci.jsonc"]={parse=parse,stringify=stringify}
        os.time=wall
        os.rename=move
        io.open=function(path,mode)
            if path=="/proc/uptime" then return {read=function()return mono()end,close=function() end} end
            if mode=="w" then return {write=function(_,s)savefile(path,s);return true end,
                                      close=function()return true end} end
            local raw=readfile(path)
            if raw then return {read=function(_,n)return raw:sub(1,n) end,close=function()end} end
        end
        local c=require("coord")
        function vpn(group)
            return c.vpn(group,function() count();return {ok=true} end)
        end
        local sites={{name="A",kind="service",domain="example.org"}}
        local cfg={sites=sites,direct_interface="eth1",site_proxy_port=1080}
        local checks=require("checks")
        checks.site=function()count();return {ok=true} end
        checks.run=function()count();return {ok=true} end
        function site(host,port)cfg.site_proxy_port=port;return c.site(cfg,host) end
        function batch(node)cfg.pulse_node=node;return c.batch(cfg) end
        """)
        return lua

    def count(self):
        self.calls += 1


class Coordinator(unittest.TestCase):
    def test_clients(self):
        for size in (1, 2, 8):
            for fn in ('vpn("Pool")', 'site("example.org",1080)', 'batch()'):
                with self.subTest(clients=size, operation=fn):
                    router = Router()
                    gate = threading.Event()
                    release = threading.Event()

                    def wait():
                        router.count()
                        gate.set()
                        assert release.wait(5)

                    clients = [router.vm() for _ in range(size)]
                    clients[0].globals().count = wait
                    with ThreadPoolExecutor(max_workers=size) as pool:
                        first = pool.submit(clients[0].eval, fn)
                        self.assertTrue(gate.wait(5))
                        try:
                            rest = [pool.submit(c.eval, fn) for c in clients[1:]]
                            for result in rest:
                                self.assertEqual(result.result(timeout=3).error, "busy")
                        finally:
                            release.set()
                        self.assertTrue(first.result().ok)
                    for client in clients:
                        sample = client.eval(fn)
                        self.assertTrue(sample.ok)
                        self.assertEqual(sample.checked, 1000)
                    self.assertEqual(router.calls, 1)

    def test_expiry(self):
        for fn, ttl in [('vpn("Pool")', 3), ('site("example.org",1080)', 10), ('batch()', 55)]:
            router = Router()
            vm = router.vm()
            self.assertTrue(vm.eval(fn).ok)
            router.advance(ttl - 1)
            self.assertEqual(vm.eval(fn).age_sec, ttl - 1)
            router.advance(1)
            self.assertIsNone(vm.eval(fn).age_sec)
            self.assertEqual(router.calls, 2)
            router.wall -= 600
            self.assertTrue(vm.eval(fn).ok)
            self.assertEqual(router.calls, 3)
            router.files.clear()
            router.now = 0
            self.assertTrue(vm.eval(fn).ok)
            self.assertEqual(router.calls, 4)

    def test_route_change_rechecks(self):
        router = Router()
        vm = router.vm()
        for node in ("first", "first", "second"):
            self.assertTrue(vm.globals().batch(node).ok)
        self.assertEqual(router.calls, 2)

    def test_isolation(self):
        r = Router()
        vm = r.vm()
        for op in ('site("example.org",1080)', 'site("example.org",8888)', 'vpn("One")', 'vpn("Two")'):
            self.assertTrue(vm.eval(op).ok)
        self.assertEqual(vm.eval('site("other.org",1080)').error, "denied")
        r.secure = False
        self.assertEqual(vm.eval('vpn("Two")').error, "coord")
        self.assertEqual(r.calls, 4)

    def test_failure_does_not_publish_or_keep_lock(self):
        router = Router()
        vm = router.vm()
        result = vm.eval('require("coord").vpn("Pool",function()error("abort")end)')
        self.assertEqual(result.error, "coord")
        self.assertFalse(router.files)
        self.assertTrue(vm.eval('vpn("Pool")').ok)
        for key in router.files:
            router.files[key] = "corrupt"
        self.assertTrue(vm.eval('vpn("Pool")').ok)
        self.assertEqual(router.calls, 2)
