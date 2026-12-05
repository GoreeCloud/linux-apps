#!/usr/bin/env python3
"""Exercise actual native launcher UI with private synthetic companion fixtures."""
# SPDX-License-Identifier: MIT
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

SCENARIOS = ("observed", "timed_out", "unavailable", "stale", "contradictory")


def catalog():
    row = dict(id="fixture:amd64", name="fixture", version="1", architecture="amd64",
               source="dpkg", scope="system", installed_kib=1024,
               protected_or_uncertain=True, held=False)
    return dict(schema_version=1, kind="application_catalog",
                complete_for_all_sources=False, execution_allowed=False,
                sources=[dict(source="dpkg", scope="system", state="observed", count=1)],
                rows=[row])


def launchers(scenario):
    state = "observed" if scenario == "stale" else "unavailable" if scenario == "contradictory" else scenario
    matched = scenario in ("observed", "stale", "contradictory")
    row = dict(desktop_id="fixture.desktop", name="Synthetic fixture",
               icon_theme_name=None, categories=["Utility"], hidden=False,
               no_display=False, desktop_restricted=False,
               package_id=("other:amd64" if scenario == "stale" else "fixture:amd64") if matched else None,
               ownership_record_matched=matched, launch_allowed=False)
    return dict(schema_version=1, kind="system_launcher_evidence",
                complete_for_all_launchers=False, launch_allowed=False,
                execution_allowed=False, user_directories_scanned=False,
                ownership_state=state, ownership_attempts=2 if state == "timed_out" else 1,
                row_count=1, matched_count=int(matched), visible_candidates=1,
                skipped_count=0, rows=[row])


def main():
    if len(sys.argv) != 2 or os.getuid() == 0 or os.getuid() != os.geteuid():
        raise SystemExit("Use an unprivileged process and the reviewed GUI binary path")
    gui = Path(sys.argv[1]).resolve(strict=True)
    if not gui.is_file() or gui.name != "goreecloud-uninstaller":
        raise SystemExit("Expected reviewed native GUI")
    if not Path("/usr/bin/python3").is_file():
        raise SystemExit("Required system Python unavailable")
    before = hashlib.sha256(Path("/var/lib/dpkg/status").read_bytes()).digest()
    env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software")
    with tempfile.TemporaryDirectory(prefix="gc-uninstaller-fixtures-") as path:
        root = Path(path)
        for scenario in SCENARIOS:
            case = root / scenario
            case.mkdir(mode=0o700)
            binary = case / gui.name
            shutil.copyfile(gui, binary)
            binary.chmod(0o700)
            fixture = case / "gc-uninstaller"
            # No delegation or system operations. Only these two exact requests.
            fixture.write_text("#!/usr/bin/python3\nimport sys\n"
                "if sys.argv[1:] == ['apps','catalog','--format','json']:\n"
                f"    print({json.dumps(catalog(), separators=(',', ':'))!r})\n"
                "elif sys.argv[1:] == ['apps','launchers','--format','json']:\n"
                f"    print({json.dumps(launchers(scenario), separators=(',', ':'))!r})\n"
                "else:\n    sys.exit(2)\n")
            fixture.chmod(0o700)
            result = subprocess.run([str(binary), "--self-test-launcher-fixture", scenario],
                                    env=env, capture_output=True, text=True, timeout=15)
            output = result.stdout + result.stderr
            print(output, end="", flush=True)
            if result.returncode or f"Launcher fixture passed: {scenario}" not in output or re.search(
                r"QQmlApplicationEngine failed|TypeError:|ReferenceError:|Unable to assign|Cannot assign|Binding loop", output, re.I
            ):
                raise SystemExit(f"Fixture qualification failed: {scenario}")
    if before != hashlib.sha256(Path("/var/lib/dpkg/status").read_bytes()).digest():
        raise SystemExit("Package database changed during fixture qualification")
    print("5/5 launcher fixtures passed; package database unchanged")


if __name__ == "__main__":
    main()
