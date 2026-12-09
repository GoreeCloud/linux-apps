#!/usr/bin/env python3
"""Export exact reviewed System Manager recovery helpers without running them.

Use an already reviewed Git commit and private destination parent. No downloads,
installation, archive extraction, privilege changes, or release designation.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess

FILES = (
    "apps/system-manager/packaging/install-local-preview.py",
    "apps/system-manager/packaging/stage-local-preview.py",
    "tools/linux_install_evidence.py",
    "docs/LINUX-UPDATE-CLOSEOUT.md",
    "LICENSE",
)
RECEIPT = "RECOVERY-SUPPORT.json"
MAX_BYTES = 1024 * 1024


def require(ok, message):
    if not ok:
        raise ValueError(message)


def private_dir(path):
    require(path.is_absolute() and path.resolve(strict=True) == path,
            "canonical absolute directory required")
    s = path.lstat()
    require(stat.S_ISDIR(s.st_mode) and s.st_uid == os.getuid()
            and not s.st_mode & 0o077, "private owner-only directory required")


def git(repo, *args):
    return subprocess.run(
        ["/usr/bin/git", "--no-replace-objects", "-C", str(repo), *args],
        check=True, capture_output=True, timeout=15,
        env={"PATH": "/usr/bin:/bin", "HOME": str(Path.home()),
             "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
             "GIT_TERMINAL_PROMPT": "0", "LC_ALL": "C"},
    ).stdout


def pinned_blob(repo, commit, name):
    raw = git(repo, "ls-tree", "-z", commit, "--", name)
    rows = raw.split(b"\0")
    require(len(rows) == 2 and rows[-1] == b"", "missing or ambiguous source file")
    fields, actual = rows[0].split(b"\t", 1)
    mode, kind, oid = fields.decode("ascii").split()
    require(actual == name.encode() and mode in ("100644", "100755")
            and kind == "blob" and re.fullmatch(r"[0-9a-f]{40}", oid),
            "unexpected Git source entry")
    size = int(git(repo, "cat-file", "-s", oid))
    require(0 < size <= MAX_BYTES, "invalid source file size")
    data = git(repo, "cat-file", "blob", oid)
    require(len(data) == size, "source size mismatch")
    require(hashlib.sha1(b"blob " + str(size).encode() + b"\0" + data).hexdigest() == oid,
            "source blob identity mismatch")
    return data, oid


def write_new(path, data):
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                            0o600), "wb") as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def export(repo, commit, output):
    require(os.getuid() != 0 and os.getuid() == os.geteuid(),
            "ordinary same-user caller required")
    require(re.fullmatch(r"[0-9a-f]{40}", commit), "full reviewed commit required")
    require(repo.is_absolute() and repo.resolve(strict=True) == repo and repo.is_dir(),
            "canonical repository directory required")
    require(git(repo, "rev-parse", commit + "^{commit}").decode().strip() == commit,
            "source commit mismatch")
    private_dir(output.parent)
    require(output.is_absolute() and output.name not in ("", ".", ".."),
            "new absolute output directory required")
    require(not os.path.lexists(output), "output already exists")
    # Resolve and check every allowlisted blob before creating output.
    blobs = {name: pinned_blob(repo, commit, name) for name in FILES}
    output.mkdir(mode=0o700)
    records = {}
    for name, (data, oid) in blobs.items():
        path = output / name
        path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        write_new(path, data)
        records[name] = {"git_blob": oid, "bytes": len(data),
                         "sha256": hashlib.sha256(data).hexdigest()}
    receipt = {"schema": 1, "source_commit": commit, "files": records}
    raw = (json.dumps(receipt, sort_keys=True, indent=2) + "\n").encode()
    write_new(output / RECEIPT, raw)
    return {"source_commit": commit, "support_files": len(records),
            "receipt_sha256": hashlib.sha256(raw).hexdigest(),
            "status": "recovery_support_exported"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    os.umask(0o077)
    try:
        print(json.dumps(export(args.repo, args.commit, args.output), sort_keys=True))
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        parser.exit(1, "Recovery support export failed: " + type(exc).__name__ + "\n")


if __name__ == "__main__":
    main()
