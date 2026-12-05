import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from linux_install_evidence import APPS, verify


class InstallEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.home = Path(self.tmp.name)
        self.commit = "a" * 40

    def fixture(self, app):
        layout, name, commit_key, files = APPS[app]
        base = self.home / ".local/share/goreecloud" / app
        release = base / layout / "candidate"
        release.mkdir(parents=True, mode=0o700)
        records = {}
        for filename in files:
            content = filename.encode()
            p = release / filename
            p.write_bytes(content)
            p.chmod(0o700)
            digest = hashlib.sha256(content).hexdigest()
            records[filename] = ({"sha256": digest, "bytes": len(content)}
                                 if app == "system-manager" else digest)
        manifest = {commit_key: self.commit}
        if app == "system-manager":
            manifest.update(format=1, files=records)
        else:
            manifest["sha256"] = records
        raw = json.dumps(manifest).encode()
        (release / name).write_bytes(raw)
        (base / "current").symlink_to(layout + "/candidate")
        bin_dir = self.home / ".local/bin"
        bin_dir.mkdir(exist_ok=True)
        for filename in files:
            if filename != "pulse-frame.svg":
                (bin_dir / filename).symlink_to(base / "current" / filename)
        return base, release, hashlib.sha256(raw).hexdigest()

    def checked(self, app, digest, commit=None):
        # Permit fixture execution in isolated root-owned CI containers only;
        # live CLI still rejects root.
        with patch("linux_install_evidence.os.getuid", return_value=self.home.stat().st_uid):
            if os.getuid() == 0:
                self.skipTest("run qualification as an ordinary user")
            return verify(self.home, app, commit or self.commit, digest)

    def test_both_layouts(self):
        for app in APPS:
            with self.subTest(app=app):
                _, _, digest = self.fixture(app)
                result = self.checked(app, digest)
                self.assertEqual(result["status"], "installed_bytes_match")
                self.assertFalse(result["runtime_health_verified"])

    def test_wrong_manifest(self):
        self.fixture("system-manager")
        with self.assertRaises(ValueError):
            self.checked("system-manager", "b" * 64)

    def test_wrong_commit(self):
        _, _, digest = self.fixture("uninstaller")
        with self.assertRaises(ValueError):
            self.checked("uninstaller", digest, "b" * 40)

    def test_payload_changed(self):
        _, release, digest = self.fixture("uninstaller")
        (release / "gc-uninstaller").write_bytes(b"changed")
        with self.assertRaises(ValueError):
            self.checked("uninstaller", digest)

    def test_symlink_payload(self):
        _, release, digest = self.fixture("uninstaller")
        payload = release / "gc-uninstaller"
        backup = release / "different"
        payload.rename(backup)
        payload.symlink_to(backup)
        with self.assertRaises(OSError):
            self.checked("uninstaller", digest)

    def test_wrong_pointer(self):
        base, _, digest = self.fixture("system-manager")
        (base / "current").unlink()
        (base / "current").symlink_to("/tmp")
        with self.assertRaises(ValueError):
            self.checked("system-manager", digest)

    def test_wrong_launcher(self):
        _, release, digest = self.fixture("uninstaller")
        launcher = self.home / ".local/bin/goreecloud-uninstaller"
        launcher.unlink()
        launcher.symlink_to(release / "gc-uninstaller")
        with self.assertRaises(ValueError):
            self.checked("uninstaller", digest)

    def test_wrong_cli_alias(self):
        _, release, digest = self.fixture("system-manager")
        launcher = self.home / ".local/bin/gc-system"
        launcher.unlink()
        launcher.symlink_to(release / "goreecloud-system-manager")
        with self.assertRaises(ValueError):
            self.checked("system-manager", digest)

    def test_writable_payload(self):
        _, release, digest = self.fixture("uninstaller")
        (release / "gc-uninstaller").chmod(0o722)
        with self.assertRaises(ValueError):
            self.checked("uninstaller", digest)

    def test_root_refused(self):
        with patch("linux_install_evidence.os.getuid", return_value=0):
            with self.assertRaises(ValueError):
                verify(self.home, "uninstaller", self.commit, "b" * 64)


if __name__ == "__main__":
    unittest.main()
