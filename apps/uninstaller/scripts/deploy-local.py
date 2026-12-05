#!/usr/bin/env python3
"""Promote a reviewed local native build into a versioned per-user dev channel."""
# SPDX-License-Identifier: MIT
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile

NAMES = ("gc-uninstaller", "goreecloud-uninstaller")


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def safe_dir(path):
    if not path.exists() and not path.is_symlink():
        path.mkdir(mode=0o700)
    m = path.lstat()
    require(stat.S_ISDIR(m.st_mode) and m.st_uid == os.getuid()
            and not m.st_mode & 0o022, f"Unsafe installation directory: {path}")


def check_link(path, expected):
    if path.exists() or path.is_symlink():
        require(path.is_symlink() and os.readlink(path) == expected,
                f"Existing unrelated installation path: {path}")


def command(args, **kwargs):
    return subprocess.run(args, check=True, text=True, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--build-dir", required=True, type=Path)
    args = parser.parse_args()
    require(os.getuid() != 0 and os.getuid() == os.geteuid(), "Unprivileged installation only")
    require(re.fullmatch(r"[0-9a-f]{40}", args.commit), "Full reviewed commit SHA required")
    repo = Path(__file__).resolve().parents[3]
    commit = command(["git", "-C", str(repo), "rev-parse", args.commit + "^{commit}"],
                     capture_output=True).stdout.strip()
    require(commit == args.commit, "Commit identity mismatch")
    # Verify every committed project source blob against the working tree.
    listing = command(["git", "-C", str(repo), "ls-tree", "-r", args.commit,
                       "--", "apps/uninstaller", "libs/package-inventory",
                       ".github/workflows/uninstaller.yml"],
                      capture_output=True).stdout.splitlines()
    require(len(listing) >= 10, "Incomplete committed source")
    paths = {row.split("\t", 1)[1] for row in listing}
    require({"libs/package-inventory/Cargo.toml", "libs/package-inventory/Cargo.lock",
             "libs/package-inventory/src/lib.rs"} <= paths, "Shared package library absent")
    for row in listing:
        meta, name = row.split("\t", 1)
        mode, kind, oid = meta.split()
        path = repo / name
        require(kind == "blob" and mode in ("100644", "100755")
                and path.is_file() and not path.is_symlink(), f"Unsafe source: {name}")
        actual = command(["git", "-C", str(repo), "hash-object", str(path)],
                         capture_output=True).stdout.strip()
        require(actual == oid, f"Source mismatch: {name}")
    # This accepts only a caller-reviewed build, not arbitrary downloaded binaries.
    build = args.build_dir.resolve(strict=True)
    for name in NAMES:
        p = build / name
        m = p.lstat()
        require(stat.S_ISREG(m.st_mode) and m.st_uid == os.getuid()
                and not m.st_mode & 0o022 and os.access(p, os.X_OK), f"Unsafe binary: {name}")
    version = command([str(build / NAMES[0]), "--version"], capture_output=True).stdout.strip()
    match = re.fullmatch(r"gc-uninstaller (0\.1\.0-dev\.[0-9]+)", version)
    require(match is not None, "Only development candidates accepted")
    version = match[1]
    home = Path.home()
    require(re.fullmatch(r"/[A-Za-z0-9_./-]+", str(home)), "Unsupported home path")
    for p in (home, home / ".local", home / ".local/share", home / ".local/bin",
              home / ".local/share/applications", home / ".local/share/goreecloud"):
        safe_dir(p)
    root = home / ".local/share/goreecloud/uninstaller"
    safe_dir(root)
    releases = root / "releases"
    safe_dir(releases)
    current = root / "current"
    previous = None
    if current.exists() or current.is_symlink():
        require(current.is_symlink(), "Current pointer is not a managed symlink")
        previous = os.readlink(current)
        require(re.fullmatch(r"releases/0\.1\.0-dev\.[0-9]+-[a-f0-9]{12}", previous)
                and (root / previous).is_dir() and not (root / previous).is_symlink(),
                "Unexpected current pointer")
    links = [(home / ".local/bin" / name, str(current / name)) for name in NAMES]
    for link, target in links:
        check_link(link, target)
    desktop = home / ".local/share/applications/goreecloud-uninstaller.desktop"
    desktop_text = ("[Desktop Entry]\nType=Application\nName=GoreeCloud Uninstaller (Development)\n"
                    f"Exec={home}/.local/bin/goreecloud-uninstaller\n"
                    "Terminal=false\nCategories=System;Utility;\nIcon=system-software-install\n"
                    "X-GoreeCloud-Channel=development\n")
    if desktop.exists() or desktop.is_symlink():
        require(desktop.is_file() and not desktop.is_symlink()
                and desktop.read_text() == desktop_text, "Existing unrelated desktop entry")
    release = releases / f"{version}-{commit[:12]}"
    require(not release.exists() and not release.is_symlink(), "Release already exists; verify before reuse")
    release.mkdir(mode=0o700)
    for name in NAMES:
        shutil.copyfile(build / name, release / name)
        (release / name).chmod(0o700)
        require(digest(release / name) == digest(build / name), "Binary copy mismatch")
    metadata = {"channel": "development", "version": version, "commit": commit,
                "sha256": {name: digest(release / name) for name in NAMES},
                "previous": previous, "official_release": False}
    (release / "RELEASE.json").write_text(json.dumps(metadata, indent=2) + "\n")
    (release / "RELEASE.json").chmod(0o600)
    before = digest(Path("/var/lib/dpkg/status"))
    env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software")
    def qualify(executable, log):
        with log.open("w") as out:
            command([str(executable), "--self-test"], env=env, timeout=100,
                    stdout=out, stderr=subprocess.STDOUT)
        log.chmod(0o600)
        output = log.read_text()
        require("Desktop self-test passed:" in output and not re.search(
            r"QQmlApplicationEngine failed|TypeError:|ReferenceError:|module .* is not installed|Unable to assign|Cannot assign|Binding loop",
            output, re.I), "GUI entrypoint qualification failed")

    # Reproduce the desktop-menu alias layout before replacing the current pointer.
    with tempfile.TemporaryDirectory(dir=root, prefix="qualification-alias-") as directory:
        alias = Path(directory)
        for name in NAMES:
            (alias / name).symlink_to(release / name)
        qualify(alias / NAMES[1], release / "qualification.log")
    require(before == digest(Path("/var/lib/dpkg/status")), "Package database changed during qualification")
    new_target = "releases/" + release.name
    # Check and create only our named entrypoints; never replace unrelated files.
    created = []
    try:
        for link, target in links:
            if not link.is_symlink():
                link.symlink_to(target)
                created.append(link)
        if not desktop.exists():
            with tempfile.NamedTemporaryFile(mode="w", dir=desktop.parent, prefix=".gc-uninstaller-", delete=False) as f:
                temp = Path(f.name)
                f.write(desktop_text)
            try:
                if shutil.which("desktop-file-validate"):
                    # validator requires a .desktop suffix; validate using a temporary directory instead
                    with tempfile.TemporaryDirectory(dir=root) as validation:
                        candidate = Path(validation) / desktop.name
                        candidate.write_text(desktop_text)
                        command(["/usr/bin/desktop-file-validate", str(candidate)])
                os.link(temp, desktop)
                created.append(desktop)
            finally:
                temp.unlink()
        temp_link = root / (".current-" + str(os.getpid()))
        temp_link.symlink_to(new_target)
        try:
            if previous is None:
                require(not current.exists() and not current.is_symlink(), "Current pointer changed")
            else:
                require(current.is_symlink() and os.readlink(current) == previous, "Current pointer changed")
            os.replace(temp_link, current)
        finally:
            if temp_link.is_symlink():
                temp_link.unlink()
    except BaseException:
        for path in reversed(created):
            path.unlink()
        raise
    try:
        require(current.resolve() == release.resolve(), "Promotion readback failed")
        for name in NAMES:
            require(digest(current / name) == metadata["sha256"][name], "Installed hash mismatch")
        qualify(links[1][0], release / "installed-entrypoint.log")
        require(before == digest(Path("/var/lib/dpkg/status")), "Package database changed during qualification")
    except BaseException:
        require(current.is_symlink() and os.readlink(current) == new_target,
                "Current pointer changed; manual rollback required")
        if previous:
            rollback = root / (".rollback-" + str(os.getpid()))
            rollback.symlink_to(previous)
            os.replace(rollback, current)
        else:
            current.unlink()
            for path in reversed(created):
                path.unlink()
        raise
    print(json.dumps({"status": "DEPLOYED", "path": str(current), **metadata}))


if __name__ == "__main__":
    main()
