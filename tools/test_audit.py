import hashlib
import re
from graphlib import TopologicalSorter
import json
import package
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path
from zipfile import ZipFile

import audit
import check_links


class Guard(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory(dir=Path(__file__).parent)
        self.addCleanup(d.cleanup)
        self.root = Path(d.name)

    def test_installer_allowlist(self):
        self.assertTrue(audit.ALLOW.fullmatch("tools/pulse.iss"))
        for path in ["tools/extra.iss", "tools/setup.exe", "tools/pulse.iss.bak", "dist/1.0/Pulse.exe"]:
            self.assertFalse(audit.ALLOW.fullmatch(path))

    def test_unreviewed_files_never_shipped(self):
        for name in ("tools/temp.py", "src/debug.rs", "fixtures/raw.json", "tools/scratch.pyw"):
            self.assertFalse(audit.ALLOW.fullmatch(name))

    def test_public_tree(self):
        names = ["docs/ru/release.md", "docs/en/quick-start.md", "README.ru.md",
                 "assets/screens/demo/light.svg", ".github/dependabot.yml",
                 ".github/ISSUE_TEMPLATE/feature_request.md"]
        for name in names:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("")
        reviewed = []
        self.assertEqual(list(audit.audit_sources(self.root, reviewed)), [])
        self.assertCountEqual(reviewed, names)
        for name in ["assets/photo.jpg", "assets/bad.gif.exe", "docs/en/.env",
                     "docs/test.md", "docs/en/test.md.bak", "assets/../bad.svg"]:
            self.assertFalse(audit.ALLOW.fullmatch(name))
        (self.root / "assets/private.png").write_bytes(b"bad")
        self.assertTrue(list(audit.audit_sources(self.root)))

    def test_document_links(self):
        names = ["README.md", "docs/en/start.md"]
        page = self.root / names[1]
        page.parent.mkdir(parents=True)
        page.write_text("# Start here\n<a href='../../README.md'>Home</a>")
        entry = self.root / names[0]
        entry.write_text("[Start](docs/en/start.md#start-here)")
        self.assertEqual(list(check_links.check(self.root, names)), [])
        entry.write_text("[Start](docs/en/Start.md) [A](docs/en/start.md#missing) <img src='gone.png'>")
        self.assertEqual(len(list(check_links.check(self.root, names))), 3)

    def test_extra_credentials(self):
        for value in ("ghp_"+"x"*35, "AKIA"+"X"*16, ":".join(["aa"]*6),
                      json.dumps({"pass"+"word": "!+%:a_b"})):
            self.assertIn("possible credential", list(audit.inspect_text(value)))

    def test_release_version(self):
        path = self.root / "Cargo.toml"
        path.write_text('[package]\nversion="1.2.3"\n[dependencies]\nversion="9.9.9"')
        self.assertEqual(audit.package_version(path), "1.2.3")
        for version in ("01.2.0", "0.1.0-beta", "0.1", "../setup"):
            path.write_text(f'[package]\nversion="{version}"')
            with self.assertRaises(ValueError):
                audit.package_version(path)

    def test_update_manifest(self):
        version = "1.2.3"
        filename = "Pulse-1.2.3-Setup.exe"
        setup = self.root / filename
        path = self.root / "Pulse-update.json"
        binary = b"MZ" + bytes(58) + (64).to_bytes(4, "little") + b"PE\0\0" + bytes(200)
        for data in (None, b"MZtest", binary + b"Bearer " + b"X"*20):
            if data is not None:
                setup.write_bytes(data)
            with self.assertRaises(ValueError):
                package.update_manifest(self.root, version)
            self.assertFalse(path.exists())
        setup.write_bytes(binary)
        package.update_manifest(self.root, version)
        self.assertEqual(json.loads(path.read_bytes()), {
            "file": filename, "version": version, "size": len(binary),
            "sha256": hashlib.sha256(binary).hexdigest()
        })

    def test_strict_files(self):
        (self.root / "src").mkdir()
        (self.root / "src/main.rs").write_text("fn main() {}")
        self.assertFalse(list(audit.audit_sources(self.root)))
        (self.root / "config.toml").write_text("")
        self.assertTrue(list(audit.audit_sources(self.root)))

    def test_redacted_errors(self):
        fake = "exampleCredential"
        for text in ("password=" + fake, "Bearer " + fake, "https://u:" + fake + "@example.org"):
            issues = list(audit.inspect_text(text))
            self.assertTrue(issues)
            self.assertNotIn(fake, str(issues))

    def test_profile_credentials(self):
        fake = "x!y\\z"
        for field in ("key", "router_key", "routerKey"):
            text = json.dumps({"config": {field: fake}})
            self.assertEqual(list(audit.inspect_text(text)), ["possible credential"])
            self.assertFalse(list(audit.inspect_text(json.dumps({field: ""}))))

    def test_cgi_line_endings(self):
        script = self.root / "openwrt/pulse-monitor"
        script.parent.mkdir()
        lua = b"#!/usr/bin/lua\nprint(1)\n"
        script.write_bytes(lua)
        self.assertFalse(list(audit.audit_sources(self.root)))
        for invalid in (lua.replace(b"\n", b"\r\n"), b"\xef\xbb\xbf" + lua, lua + b"\r\n"):
            script.write_bytes(invalid)
            self.assertTrue(list(audit.audit_sources(self.root)))

    def test_header_and_binary_boundary(self):
        self.assertTrue(list(audit.inspect_text("Authorization: Bearer " + "X"*20)))
        self.assertFalse(list(audit.inspect_text("http://127.0.0.1:9090EDITBUTTON" + "\x00a@")))
    def test_network(self):
        for text in ("std::net", "WinHttpOpen", "https://online.invalid", "10.1." + "2.3"):
            self.assertTrue(list(audit.inspect_text(text, True)))
        self.assertFalse(list(audit.inspect_text("192.0.2.1 https://example.com", True)))

    def test_private_paths(self):
        path = "C:" + "/Users/example"
        for encoding in ("utf-8", "utf-16le"):
            self.assertTrue(list(audit.audit_exe(b"MZ" + path.encode(encoding))))

    def test_partial_remap(self):
        for text in [r"/user\AppData\Local\Build\cargo", "/user/AppData/Roaming/tool"]:
            for encoding in ("utf-8", "utf-16le"):
                self.assertIn("local build path", list(audit.audit_exe(b"MZ" + text.encode(encoding))))

    def test_exe_string_boundaries(self):
        blob = b"MZhttp://127.0.0.1:9090" + b"\x00\x00\x00@b\x03"
        self.assertFalse(list(audit.audit_exe(blob)))
        uri = "https://u:" + "exampleCredential" + "@example.org"
        for encoding in ("utf-8", "utf-16le"):
            self.assertIn("possible credential", list(audit.audit_exe(b"MZ" + uri.encode(encoding))))

    def test_adjacent_ssh_identification(self):
        local = b"http://127.0.0.1:9090"
        ssh = b"SSH-2.0-russh_0.67.1curve25519-sha256curve25519-sha256@libssh.org"
        self.assertFalse(list(audit.audit_exe(b"MZ" + local + ssh)))
        for suffix in [b"@example.org", b"SSH-2.0@host", ssh + b" https://user:" + b"password@example.org"]:
            self.assertIn("possible credential", list(audit.audit_exe(b"MZ" + local + suffix)))

    def test_wide_credentials(self):
        blob = ("Bearer " + "X"*20).encode("utf-16le")
        self.assertIn("possible credential", list(audit.audit_exe(b"MZ " + blob)))

    def test_workflow_allowlist(self):
        folder = self.root / ".github/workflows"
        folder.mkdir(parents=True)
        (folder / "check.yml").write_text("name: test")
        self.assertFalse(list(audit.audit_sources(self.root)))
        (folder / "extra.yml").write_text("name: test")
        self.assertTrue(list(audit.audit_sources(self.root)))

    def test_installer_documents(self):
        names = set(audit.WINDOWS_DOCS)
        for file in ("tools/test_install.ps1", "tools/pulse.iss", "BUILD.ps1"):
            text = (audit.ROOT / file).read_text(encoding="utf-8")
            self.assertEqual(set(re.findall(r"[A-Z_]+(?:\.ru)?\.md|LICENSE", text)), names, file)

    def test_windows_links(self):
        data = (b'[Guide](./docs/en/start.md#help) <img src="assets/demo.png"> '
                b'[License](LICENSE) [web](https://example.org) [top](#intro)')
        result = audit.windows_doc(data, "1.2.3")
        self.assertIn(b"github.com/maximpalych/Pulse/blob/v1.2.3/docs/en/start.md#help", result)
        self.assertIn(b"raw.githubusercontent.com/maximpalych/Pulse/v1.2.3/assets/demo.png", result)
        self.assertTrue(result.endswith(b'[License](LICENSE) [web](https://example.org) [top](#intro)'))

    def test_zip_content(self):
        root = patch.object(audit, "ROOT", self.root)
        root.start()
        self.addCleanup(root.stop)
        for name in audit.DOCUMENTS:
            (self.root / name).write_text(name)
        path = self.root / "package.zip"
        with ZipFile(path, "w") as archive:
            archive.writestr("Pulse.exe", b"MZtest")
            archive.writestr("README.md", b"test")
            for name in audit.DOCUMENTS:
                archive.writestr(name, (audit.ROOT / name).read_bytes())
        self.assertFalse(list(audit.audit_zip(path, b"test", b"MZtest")))
        self.assertTrue(list(audit.audit_zip(path, b"different")))
        self.assertTrue(list(audit.audit_zip(path, b"test", b"MZother")))
        with ZipFile(path, "a") as archive:
            archive.writestr("../backup.zip", b"")
        self.assertTrue(list(audit.audit_zip(path, b"test")))


class ArchitectureTests(unittest.TestCase):
    def test_explicit_module_paths_are_acyclic(self):
        # A guard on qualified module references, not a Rust type resolver.
        sources = {f.stem: f.read_text(encoding="utf-8")
                   for f in (audit.ROOT / "src").glob("*.rs")}
        self.assertIn("workers", sources)
        edges = {}
        for module, content in sources.items():
            text = "\n".join(line for line in content.splitlines()
                             if not line.lstrip().startswith("//"))
            refs = set(re.findall(r"(?<![\w:])(?:crate::)?(\w+)::", text))
            edges[module] = (refs & sources.keys()) - {module}
        self.assertEqual(len(tuple(TopologicalSorter(edges).static_order())), len(sources))
        for module in ("workers", "journal", "local_log", "endpoint", "router"):
            self.assertFalse(edges[module] & {"panel","summary","servers","settings","drawing"}, module)


if __name__ == "__main__":
    unittest.main()
