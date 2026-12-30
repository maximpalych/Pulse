"""Publication guard. Heuristics complement manual review, not a proof."""
import argparse
import hashlib
import ipaddress
from pathlib import Path
import re
import posixpath
from urllib.parse import urlsplit
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SKIP = {".git", "dist", "target", "tools/__pycache__"}
ALLOW = re.compile(
    r"(?:\.gitattributes|\.github/(?:workflows/check|dependabot)\.yml|\.github/pull_request_template\.md|\.github/ISSUE_TEMPLATE/(?:bug_report|feature_request)\.md|Cargo\.(?:lock|toml)|BUILD\.ps1|\.gitignore|LICENSE|(?:ARCHITECTURE|CHANGELOG|CHECKS|CONTRIBUTING|OPENWRT|README(?:\.ru)?|ROADMAP|CODE_OF_CONDUCT|SECURITY|TELEMETRY|THIRD_PARTY)\.md|"
    r"docs/(?:en|ru)/[A-Za-z0-9_-]+\.md|assets/(?:[A-Za-z0-9_-]+/)*[A-Za-z0-9_-]+\.(?:png|svg|gif)|"
    r"src/(?:certificates|tls_settings|router_tls|pfx|ip_fields)\.rs|"
    r"src/(?:(?:adapter|alerts|config|data|demo|drawing|journal|endpoint|openclash|lifecycle|local_log|workers|globe|i18n|main|mihomo|monitor_settings|panel|pointer|router|routeros|servers|services|settings|site|ssh|ssh_backup|ssh_metrics|ssh_tcp|summary|theme|typeface|update|updater|github_update|update_ui)\.rs|places\.txt|earth\.bin)|fixtures/(?:proxies|site|snapshot|snapshot-next)\.json|tools/(?:(?:audit|check_links|controller_fixture|icon|package|places|preview|test_audit|test_fixture|test_coord|test_gateway)\.py|pulse\.iss|test_install\.ps1)|openwrt/(?:pulse-monitor|import-targets|refresh|(?:gateway|coord|checks|targets|telemetry)\.lua|example\.json))"
)
EARTH = "03dab80b2159931375a60c017f512fd9968d35f0b6cdb9a90049bcbea1fa258a"
EXAMPLES = tuple(map(ipaddress.ip_network, (
    "192.0.2.0/24", "198.51.100.0/24", "203.0.113.0/24"
)))
IP = re.compile(r"(?<![\d.])(?:\d{1,3}\.){3}\d{1,3}(?![\d.])")
SECRET_PATTERN = re.compile(
    r"(?i)(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,}|AKIA[A-Z0-9]{16})|"
    r"\b(?!00:00:00:00:00:00)(?:[a-f0-9]{2}:){5}[a-f0-9]{2}\b|"
    r"""(?:api[_-]?key|token|password|secret|passwd|authorization)["']?\s*[:=]\s*["'](?!Bearer ["'])(?!\s*\+)[^"'\\\r\n]{6,}["']|"""
    r"-----BEGIN [\w ]*PRIVATE KEY-----|(?:vless|vmess|trojan|ss)://|"
    r'"(?:router[_-]?)?key"\s*:\s*"[^"\r\n]+|'
    r"\bbearer\s+[\w.-]{8,}|(?:https?://)[^/\s\x00-\x1f]+:[^/\s\x00-\x1f]+@|"
    r"""(?:api[_-]?key|token|password|secret|passwd|authorization)["']?\s*[:=]\s*["']?(?!Bearer\s)[\w+/.=-]{6,}"""
)
PRIVATE = re.compile(
    r"(?i)[a-z]:[\\/]+(?:Users|Documents)[\\/]+|/home/[\w.-]+/|"
    r"\bNX[-_]?31(?:Mode|Monitor|DeveloperKit|Build)?\b|Remna[w]ave|home[.]profile"
)
NETWORK = re.compile(
    r"(?i)\b(?:WinHttp\w*|WinInet\w*|WSAStartup|TcpStream|UdpSocket|ToSocketAddrs|"
    r"reqwest|ureq|socket2|curl|WebClient|Invoke-WebRequest|Invoke-RestMethod)\b|"
    r"std\s*::\s*net\b|Win32_Networking|(?:https?://)(?!example\.(?:com|org|net)\b)[\w-]"
)


def inspect_text(text, runtime=False):
    for pattern, reason in ((SECRET_PATTERN, "possible credential"), (PRIVATE, "personal reference")):
        if pattern.search(text):
            yield reason
    if runtime and NETWORK.search(text):
        yield "network use outside reviewed modules"
    for match in IP.finditer(text):
        try:
            ip = ipaddress.IPv4Address(match.group())
        except ValueError:
            continue
        if not (ip.is_loopback or ip.is_unspecified or any(ip in net for net in EXAMPLES)):
            yield "non-example IP address"
            break


def audit_sources(root, reviewed=None):
    def visit(folder):
        for path in sorted(folder.iterdir()):
            name = path.relative_to(root).as_posix()
            if name in SKIP:
                continue
            if path.is_symlink() or getattr(path.lstat(), "st_file_attributes", 0) & 0x400:
                yield f"{name}: link"
            elif path.is_dir():
                if name.startswith("assets/") or name in {"docs", "docs/en", "docs/ru", "assets", "src", "fixtures", "tools", "openwrt", ".github", ".github/workflows", ".github/ISSUE_TEMPLATE"}:
                    yield from visit(path)
                else:
                    yield f"{name}: unexpected directory"
            elif not ALLOW.fullmatch(name):
                yield f"{name}: unexpected file"
            elif name.endswith((".png", ".gif")):
                data = path.read_bytes()
                if name.endswith(".png"):
                    if not data.startswith(b"\x89PNG\r\n\x1a\n") or not data.endswith(b"\x00\x00\x00\x00IEND\xaeB\x60\x82"):
                        yield f"{name}: invalid PNG boundary"
                    pos = 8
                    while pos + 12 <= len(data):
                        if data[pos+4:pos+8] in (b"tEXt", b"iTXt", b"zTXt", b"eXIf"):
                            yield f"{name}: remove image metadata"
                        pos += 12 + int.from_bytes(data[pos:pos+4], "big")
                    if pos != len(data):
                        yield f"{name}: invalid chunk length"
                elif not data.startswith((b"GIF87a", b"GIF89a")) or not data.endswith(b";"):
                    yield f"{name}: invalid GIF boundary"
                # Retain printable strings while avoiding expensive scans of compressed pixels.
                strings = re.findall(rb"[\x20-\x7e]{6,}", data)
                for reason in inspect_text(b"\n".join(strings).decode("ascii")):
                    yield f"{name}: {reason}"
            elif name == "src/earth.bin":
                if hashlib.sha256(path.read_bytes()).hexdigest() != EARTH:
                    yield f"{name}: unrecognized map"
            else:
                try:
                    raw = path.read_bytes()
                    if name.startswith("openwrt/") and b"\r" in raw:
                        yield f"{name}: require LF"
                    if name == "openwrt/pulse-monitor" and (
                        b"\r" in raw or not raw.startswith(b"#!/usr/bin/lua\n")
                    ):
                        yield f"{name}: require Lua shebang and LF line endings without BOM"
                    text = raw.decode("utf-8-sig")
                except UnicodeError:
                    yield f"{name}: invalid text"
                    continue
                runtime = (name.startswith(("src/", "fixtures/")) or name == "BUILD.ps1") and name not in {"src/ssh.rs","src/openclash.rs","src/mihomo.rs","src/adapter.rs","src/config.rs","src/settings.rs","src/github_update.rs"}
                # A parsed IPv4 address and an input hint do not open sockets.
                if name == "src/endpoint.rs":
                    text = text.replace("use std::net::Ipv4Addr;", "").replace("https://host:порт", "")
                for reason in inspect_text(text, runtime):
                    yield f"{name}: {reason}"
            if reviewed is not None and path.is_file() and ALLOW.fullmatch(name):
                reviewed.append(name)
    yield from visit(root)


def audit_exe(data):
    if not data.startswith(b"MZ"):
        yield "invalid executable"
        return
    for data_part in (data, data.replace(b"\0", b"")):
        if re.search(rb"(?i)\\AppData\\(?:Local|Roaming)\\|/user[\\/]AppData[\\/]|NX[-_]?31Build", data_part):
            yield "local build path"
            break
        # Rust std imports Winsock even in offline builds. Check HTTP-specific imports here.
        if re.search(rb"(?i)[a-z]:[\\/]+(?:Users|Documents)[\\/]+|home\.profile|InternetOpenUrl", data_part):
            yield "private path, home profile or networking import"
            break
    # ssh-key's adjacent PEM parser delimiters followed by the RSA/base64 alphabet.
    # Do not exempt a delimiter followed by a newline or actual key data.
    parser = b"-----BEGIN OPENSSH " + b"PRIVATE KEY----------BEGIN ENCRYPTED " + b"PRIVATE KEY-----RSAABCDEFGHIJKLMNOPQR"
    # Rust can concatenate the default controller URL and the SSH client ID.
    # Split just that boundary so an @ in a later KEX name is not URL userinfo.
    local = b"http://127.0.0.1:9090"
    ssh_id = b"SSH-2.0-russh_0.67.1curve25519-sha256"
    data = data.replace(local + ssh_id, local + b" " + ssh_id)
    yield from inspect_text(data.replace(parser,b"pem-parser-markers").decode("latin1"))
    # Decode contiguous wide strings only. Removing every NUL globally joins
    # ASCII literals with unrelated bytes from the next section of the binary.
    for match in re.finditer(rb"(?:[\x09\x0a\x0d\x20-\x7e]\x00){5,}", data):
        yield from inspect_text(match.group().decode("utf-16le"))


def package_version(manifest):
    # This project also supports Python 3.10, before tomllib.
    text = manifest.read_text(encoding="utf-8-sig")
    section = re.search(r"(?ms)^\[package\][ \t]*\n(.*?)(?=^\[|\Z)", text)
    versions = re.findall(r'(?m)^version[ \t]*=[ \t]*"([0-9]+\.[0-9]+\.[0-9]+)"[ \t]*(?:#.*)?$', section[1] if section else "")
    if len(versions) != 1 or any(str(int(n)) != n for n in versions[0].split(".")):
        raise ValueError("Expected one stable [package] version in Cargo.toml")
    return versions[0]


DOCUMENTS = ('README.ru.md', 'CODE_OF_CONDUCT.md', 'ROADMAP.md', 'ARCHITECTURE.md', 'CHANGELOG.md', 'CHECKS.md', 'CONTRIBUTING.md', 'OPENWRT.md', 'SECURITY.md', 'TELEMETRY.md', 'LICENSE', 'THIRD_PARTY.md')


WINDOWS_DOCS = ("README.md", *DOCUMENTS)
VERSION = package_version(ROOT / "Cargo.toml")


def windows_doc(data, version):
    """Keep bundled links local. Resolve source-only paths against the release tag."""
    def resolve(match):
        prefix, link = match.groups()
        url = urlsplit(link)
        if url.scheme or url.netloc or not url.path:
            return match.group()
        path = posixpath.normpath(url.path.lstrip("/"))
        if path in WINDOWS_DOCS:
            return match.group()
        if path.startswith("assets/"):
            base = f"https://raw.githubusercontent.com/maximpalych/Pulse/v{version}/"
        else:
            kind = "tree" if (ROOT / path).is_dir() else "blob"
            base = f"https://github.com/maximpalych/Pulse/{kind}/v{version}/"
        return prefix + base + url._replace(path=path).geturl()

    pattern = r"""(\]\(\s*<?|(?:href|src)=["']|^\s*\[[^\]]+\]:\s*<?)([^\s)>"']+)"""
    return re.sub(pattern, resolve, data.decode("utf-8"), flags=re.M).encode("utf-8")


def audit_zip(path, readme, exe=None):
    with zipfile.ZipFile(path) as archive:
        if sorted(archive.namelist()) != sorted(["Pulse.exe", "README.md", *DOCUMENTS]):
            yield "unexpected archive entries"
            return
        if archive.comment or any(i.comment or i.file_size > 32*1024*1024 for i in archive.infolist()):
            yield "unexpected metadata or size"
            return
        if archive.read("README.md") != windows_doc(readme, VERSION):
            yield "README mismatch"
        for name in DOCUMENTS:
            if archive.read(name) != windows_doc((ROOT / name).read_bytes(), VERSION):
                yield f"{name} mismatch"
        data = archive.read("Pulse.exe")
        if exe is not None and data != exe:
            yield "executable mismatch"
        yield from audit_exe(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--zip", type=Path)
    parser.add_argument("--exe", type=Path)
    args = parser.parse_args()
    issues = list(audit_sources(ROOT))
    exe = args.exe.read_bytes() if args.exe else None
    if args.zip:
        issues.extend(audit_zip(args.zip, (ROOT / "README.md").read_bytes(), exe))
    elif exe is not None:
        issues.extend(audit_exe(exe))
    for issue in issues:
        print("FAIL", issue, file=sys.stderr)
    if not issues:
        print("OK Pulse source audit" + (" + package" if args.zip else ""))
    return int(bool(issues))


if __name__ == "__main__":
    sys.exit(main())


