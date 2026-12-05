#!/usr/bin/env python3
"""Read-only deployment byte check for the two owner-local Linux app layouts.

This is not an installer, signature verifier, runtime test, or security boundary.
Supply the expected commit and manifest digest from independently qualified
artifact evidence, not from the installed copy being checked.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys

APPS = {
    "system-manager": ("versions", "manifest.json", "source_commit",
                       ("gc-system", "goreecloud-system-manager", "pulse-frame.svg")),
    "uninstaller": ("releases", "RELEASE.json", "commit",
                    ("gc-uninstaller", "goreecloud-uninstaller")),
}
HEX40 = re.compile(r"[0-9a-f]{40}")
HEX64 = re.compile(r"[0-9a-f]{64}")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_regular(path, limit, collect=False):
    """Bounded read, reject nonregular/symlink files and detectable changes."""
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
        before = os.fstat(stream.fileno())
        require(stat.S_ISREG(before.st_mode), "not a regular file")
        require(before.st_uid == os.getuid() and not before.st_mode & 0o022,
                "unexpected owner or writable payload")
        require(before.st_size <= limit, "file exceeds limit")
        digest = hashlib.sha256()
        data = bytearray()
        total = 0
        while True:
            chunk = stream.read(65536)
            if not chunk:
                break
            total += len(chunk)
            require(total <= limit, "read exceeds limit")
            digest.update(chunk)
            if collect:
                data.extend(chunk)
        after = os.fstat(stream.fileno())
        identity = lambda s: (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns)
        require(identity(before) == identity(after) and total == before.st_size,
                "file changed during read")
        require(identity(after) == identity(path.stat(follow_symlinks=False)),
                "file replaced during read")
    return digest.hexdigest(), total, bytes(data)


def private_directory(path):
    s = path.stat(follow_symlinks=False)
    require(stat.S_ISDIR(s.st_mode) and s.st_uid == os.getuid()
            and not s.st_mode & 0o022, "unexpected directory ownership or mode")


def unique_pairs(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate manifest key")
        result[key] = value
    return result


def verify_layout(base, bin_dir, app, commit, manifest_digest):
    """Verify an explicit installer layout; caller must authorize the paths."""
    require(os.getuid() != 0 and os.getuid() == os.geteuid(),
            "run as the installation owner, not root")
    require(app in APPS and HEX40.fullmatch(commit) and HEX64.fullmatch(manifest_digest),
            "invalid application or expected identity")
    layout, manifest_name, commit_key, names = APPS[app]
    private_directory(bin_dir)
    for directory in (base, base / layout):
        private_directory(directory)
    current = base / "current"
    target = os.readlink(current)
    parts = Path(target).parts
    require(len(parts) == 2 and parts[0] == layout and parts[1] not in (".", "..")
            and target == "/".join(parts), "invalid current pointer")
    directory = base / target
    private_directory(directory)
    actual, _, raw = read_regular(directory / manifest_name, 65536, collect=True)
    require(actual == manifest_digest, "installed manifest differs from pinned artifact")
    manifest = json.loads(raw, object_pairs_hook=unique_pairs)
    require(isinstance(manifest, dict) and manifest.get(commit_key) == commit,
            "installed source differs from expected source")
    if app == "system-manager":
        require(manifest.get("format") == 1, "unsupported manifest format")
        records = manifest.get("files")
    else:
        records = manifest.get("sha256")
    require(isinstance(records, dict) and set(records) == set(names),
            "unexpected manifest payload set")
    for name in names:
        record = records[name]
        expected = record.get("sha256") if isinstance(record, dict) else record
        require(isinstance(expected, str) and HEX64.fullmatch(expected), "invalid file digest")
        actual, size, _ = read_regular(directory / name, 512 * 1024 * 1024)
        require(actual == expected, "installed payload digest mismatch: " + name)
        if app == "system-manager":
            require(isinstance(record, dict) and type(record.get("bytes")) is int
                    and record["bytes"] == size, "installed payload size mismatch: " + name)
        if name != "pulse-frame.svg":
            require((directory / name).stat(follow_symlinks=False).st_mode & stat.S_IXUSR,
                    "payload is not owner executable: " + name)
    for name in names:
        if name == "pulse-frame.svg":
            continue
        launcher = bin_dir / name
        require(launcher.is_symlink() and launcher.resolve(strict=True)
                == (directory / name).resolve(strict=True),
                "default entrypoint does not resolve to verified payload: " + name)
    require(os.readlink(current) == target, "current pointer changed during check")
    return {"application": app, "source_commit": commit,
            "manifest_sha256": manifest_digest, "payload_files_verified": len(names),
            "launcher_matches": True, "status": "installed_bytes_match",
            "runtime_health_verified": False, "signature_verified": False}


def verify(home, app, commit, manifest_digest):
    require(app in APPS, "unknown application")
    return verify_layout(home / ".local/share/goreecloud" / app,
                         home / ".local/bin", app, commit, manifest_digest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("application", choices=sorted(APPS))
    parser.add_argument("--commit", required=True)
    parser.add_argument("--manifest-sha256", required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(verify(Path.home(), args.application, args.commit,
                                args.manifest_sha256), sort_keys=True))
    except (OSError, ValueError, TypeError, RuntimeError, KeyError) as exc:
        # Avoid emitting absolute paths or untrusted manifest contents.
        print(json.dumps({"status": "verification_failed",
                          "reason": str(exc) if type(exc) is ValueError
                          else type(exc).__name__}), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
