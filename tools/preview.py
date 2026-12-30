"""Local Windows smoke test with disposable data and a loopback-only server."""
import ctypes
import os
import json
import subprocess
import threading
import tempfile
from pathlib import Path
from controller_fixture import Fixture
ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / "dist/1.0/Pulse.exe"


def preview():
    if not EXE.is_file():
        raise SystemExit("Build Pulse 1.0 first.")
    if ctypes.windll.user32.FindWindowW("PulsePreview03", None):
        raise SystemExit("Close Pulse 1.0 before running the preview.")
    with Fixture(extended=True) as server, tempfile.TemporaryDirectory() as tmp:
        run(server, Path(tmp))


def run(server, tmp):
    url="http://127.0.0.1:"+str(server.server_port)
    cfg=dict(mode="Mihomo",url=url,mihomo=dict(auto_group="Баланс",selector=""),
            intervals=dict(poll_seconds=2,tcp_seconds=180),notifications=False,
            autostart=False,stale_seconds=390,router_url=url,router_key=server.router_key,tcp_enabled=False,read_only=True,wan="eth1",lan="lan1")
    folder=tmp/"Pulse"
    folder.mkdir()
    cmd="""$ErrorActionPreference='Stop';Add-Type -AssemblyName System.Security; $b=[Text.Encoding]::ASCII.GetBytes([Console]::In.ReadToEnd());[IO.File]::WriteAllBytes('profile.dpapi',[Security.Cryptography.ProtectedData]::Protect($b,$null,'CurrentUser'))"""
    subprocess.run(["powershell.exe","-NoProfile","-NonInteractive","-Command",cmd],input=json.dumps(dict(config=cfg,key="")).encode("ascii"),check=True,cwd=folder,creationflags=subprocess.CREATE_NO_WINDOW)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    subprocess.run([str(EXE)],env=dict(os.environ,LOCALAPPDATA=str(folder.parent)),check=True)
    server.shutdown()


if __name__ == "__main__":
    preview()
