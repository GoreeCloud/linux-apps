#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reproduce synthetic RPM/Pacman metadata evidence; never target system DBs."""
import hashlib
import os
from pathlib import Path
import stat
import subprocess
import sys
import tarfile
import tempfile

TOOLS = ("/usr/bin/rpm", "/usr/bin/rpmbuild", "/usr/bin/pacman")
FMT = r"%{NAME}\t%{ARCH}\t%{EPOCHNUM}\t%{VERSION}\t%{RELEASE}\n"
RPM_ROW = b"gc-synthetic-fixture\tnoarch\t2\t1.2.3\t4\n"
PAC_ROW = b"gc-synthetic-fixture 2:1.2.3-4\n"
PAYLOAD = Path("/usr/share/gc-synthetic-fixture")
PRIMARY = Path("/var/lib/dpkg/status")
SPEC = """Name: gc-synthetic-fixture
Epoch: 2
Version: 1.2.3
Release: 4
Summary: Synthetic package metadata fixture
License: MIT
BuildArch: noarch
%description
First-party synthetic fixture with no install scriptlets.
%install
mkdir -p "%{buildroot}/usr/share/gc-synthetic-fixture"
printf 'synthetic payload\\n' > "%{buildroot}/usr/share/gc-synthetic-fixture/readme.txt"
%files
/usr/share/gc-synthetic-fixture/readme.txt
"""

def require(condition, message):
    if not condition:
        raise RuntimeError(message)

def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()

def main():
    require(len(sys.argv) == 1 and os.getuid() == os.geteuid() != 0,
            "no arguments or privileged execution permitted")
    require(PRIMARY.is_file(), "this fixture is for a Debian-family tooling host")
    require(not os.path.lexists(PAYLOAD), "fixture payload path already exists")
    for path in TOOLS:
        m = os.stat(path, follow_symlinks=False)
        require(stat.S_ISREG(m.st_mode) and m.st_uid == 0 and not m.st_mode & 0o022,
                "required fixed tool missing or unsafe")
    os.umask(0o077)
    before = digest(PRIMARY)
    w = Path(tempfile.mkdtemp(prefix="gc-package-format-fixture.", dir="/tmp"))
    print("Private evidence workspace:", w, flush=True)
    for name in ("home", "tmp", "rpmdb", "pacdb", "pacdb/local", "build", "arch"):
        (w / name).mkdir(mode=0o700)
    env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C", "HOME": str(w / "home"),
           "TMPDIR": str(w / "tmp")}

    def run(tool, *args, diagnostic_ok=False):
        result = subprocess.run([tool, *map(str, args)], cwd=w, env=env,
                                stdin=subprocess.DEVNULL, capture_output=True,
                                timeout=60, check=False)
        require(result.returncode == 0, "fixture command failed: " + Path(tool).name)
        require(diagnostic_ok or not result.stderr, "unexpected query diagnostics")
        return result.stdout

    # The only write targets are generated, private directories and a synthetic
    # package created in this run. No input package or database path is accepted.
    try:
        spec = w / "build" / "fixture.spec"
        spec.write_text(SPEC, encoding="utf-8")
        run(TOOLS[1], "-bb", "--define", "_topdir " + str(w / "build"),
            "--define", "_smp_mflags -j1", "--define", "_build_id_links none",
            spec, diagnostic_ok=True)
        rpm = w / "build/RPMS/noarch/gc-synthetic-fixture-1.2.3-4.noarch.rpm"
        require(rpm.is_file() and not rpm.is_symlink(), "expected RPM missing")
        db = w / "rpmdb"
        prefix = ("--noplugins", "--dbpath", db)
        run(TOOLS[0], *prefix, "--initdb")
        row = run(TOOLS[0], *prefix, "-qp", "--qf", FMT, rpm)
        require(row == RPM_ROW, "RPM package identity mismatch")
        require(not run(TOOLS[0], *prefix, "-qp", "--scripts", rpm),
                "unexpected RPM scriptlets")
        # Metadata registration only, against this newly created private DB.
        # Never use these flags to install real packages or target a system DB.
        run(TOOLS[0], *prefix, "--justdb", "--noscripts", "--notriggers",
            "--nodeps", "-i", rpm, diagnostic_ok=True)
        require(run(TOOLS[0], *prefix, "-qa", "--qf", FMT) == row,
                "RPM private database mismatch")
        print("PASS RPM package-file and private metadata query", flush=True)

        arch = w / "arch"
        target = arch / str(PAYLOAD).lstrip("/")
        target.mkdir(parents=True)
        (target / "readme.txt").write_text("synthetic payload\n", encoding="utf-8")
        (arch / ".PKGINFO").write_text(
            "pkgname = gc-synthetic-fixture\npkgbase = gc-synthetic-fixture\n"
            "pkgver = 2:1.2.3-4\npkgdesc = Synthetic metadata fixture\n"
            "arch = any\nsize = 18\nbuilddate = 0\nlicense = MIT\n", encoding="utf-8")
        archive = w / "gc-synthetic-fixture-1.2.3-4-any.pkg.tar.gz"
        with tarfile.open(archive, "w:gz") as tar:
            tar.add(arch / ".PKGINFO", arcname=".PKGINFO")
            tar.add(arch / "usr", arcname="usr")
        prefix = ("--config", "/dev/null", "--dbpath", w / "pacdb")
        row = run(TOOLS[2], *prefix, "-Qp", archive)
        require(row == PAC_ROW, "Pacman package identity mismatch")
        desc = w / "pacdb/local/gc-synthetic-fixture-2:1.2.3-4"
        desc.mkdir()
        (desc / "desc").write_text(
            "%NAME%\ngc-synthetic-fixture\n\n%VERSION%\n2:1.2.3-4\n\n%ARCH%\nany\n\n",
            encoding="utf-8")
        require(run(TOOLS[2], *prefix, "-Q") == row, "Pacman private database mismatch")
        print("PASS Pacman package-file and private metadata query", flush=True)
    finally:
        require(not os.path.lexists(PAYLOAD), "unexpected system payload")
        require(before == digest(PRIMARY), "primary database changed during fixture")
        print("PASS primary database unchanged; no system payload", flush=True)
    print("FIXTURE_PASS (tool compatibility only; not native distro acceptance)")

if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print("FIXTURE_REFUSED:", type(error).__name__, str(error), file=sys.stderr)
        sys.exit(1)
