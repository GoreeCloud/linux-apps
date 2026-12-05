"""Disposable Git fixtures; exported files are not executed."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from export_system_manager_recovery_support import FILES, RECEIPT, export


class RecoverySupportTests(unittest.TestCase):
    def setUp(self):
        self.assertNotEqual(os.getuid(), 0, "ordinary user test required")
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.run_git("init", "--object-format=sha1", "-q")
        for name in FILES:
            p = self.repo / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(("fixture: " + name).encode())
        self.commit = self.make_commit()
        self.out = self.root / "support"

    def run_git(self, *args):
        return subprocess.check_output(
            ["/usr/bin/git", "-C", str(self.repo), *args],
            env=dict(os.environ, GIT_CONFIG_NOSYSTEM="1",
                     GIT_CONFIG_GLOBAL="/dev/null", GIT_TERMINAL_PROMPT="0"),
            stderr=subprocess.DEVNULL).decode().strip()

    def make_commit(self):
        self.run_git("add", "--", *FILES)
        self.run_git("-c", "user.name=Fixture", "-c",
                     "user.email=fixture@example.invalid",
                     "-c", "commit.gpgsign=false", "commit", "-qm", "Fixture")
        return self.run_git("rev-parse", "HEAD")

    def test_pinned_layout_ignores_modified_worktree(self):
        p = self.repo / FILES[0]
        p.write_bytes(b"unreviewed")
        result = export(self.repo, self.commit, self.out)
        raw = (self.out / RECEIPT).read_bytes()
        receipt = json.loads(raw)
        self.assertEqual(result["receipt_sha256"], hashlib.sha256(raw).hexdigest())
        self.assertEqual(receipt["source_commit"], self.commit)
        self.assertEqual(set(receipt["files"]), set(FILES))
        for name in FILES:
            data = (self.out / name).read_bytes()
            self.assertEqual(data, ("fixture: " + name).encode())
            self.assertEqual(receipt["files"][name]["sha256"], hashlib.sha256(data).hexdigest())
            self.assertEqual((self.out / name).stat().st_mode & 0o777, 0o600)

    def test_existing_output_preserved(self):
        self.out.mkdir()
        marker = self.out / "unrelated"
        marker.write_bytes(b"keep")
        with self.assertRaises(ValueError):
            export(self.repo, self.commit, self.out)
        self.assertEqual(list(self.out.iterdir()), [marker])

    def test_symlink_source_rejected_before_export(self):
        p = self.repo / FILES[0]
        p.unlink()
        p.symlink_to("/etc/passwd")
        commit = self.make_commit()
        with self.assertRaises(ValueError):
            export(self.repo, commit, self.out)
        self.assertFalse(self.out.exists())

    def test_missing_source_rejected(self):
        self.run_git("rm", "--", FILES[0])
        self.run_git("-c", "user.name=Fixture", "-c",
                     "user.email=fixture@example.invalid",
                     "-c", "commit.gpgsign=false", "commit", "-qm", "Missing")
        with self.assertRaises(ValueError):
            export(self.repo, self.run_git("rev-parse", "HEAD"), self.out)
        self.assertFalse(self.out.exists())

    def test_nonprivate_parent_rejected(self):
        shared = self.root / "shared"
        shared.mkdir(mode=0o755)
        shared.chmod(0o755)
        with self.assertRaises(ValueError):
            export(self.repo, self.commit, shared / "support")

    def test_invalid_commit_rejected(self):
        with self.assertRaises(ValueError):
            export(self.repo, "HEAD", self.out)
        self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
