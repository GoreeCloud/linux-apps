#!/usr/bin/env python3
"""Stage/verify a private, non-installable System Manager development bundle.

No activation, default installation, network fetches, or privilege escalation.
The caller must establish CI/source/build provenance; the manifest records the
declared provenance and hashes, not a signature or release attestation.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import tempfile

FILES = ("goreecloud-system-manager", "gc-system", "pulse-frame.svg")
MAX_BYTES = 128 * 1024 * 1024

def safe_dir(path):
    path = Path(path)
    if not path.is_absolute() or path != path.resolve() or not re.fullmatch(r"/[A-Za-z0-9_./-]+", str(path)):
        raise ValueError("use a canonical absolute private path")
    st = path.stat()
    if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid() or st.st_mode & 0o077:
        raise ValueError("private owner-only directory required")
    return path

def read_regular(path):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as f:
        a = os.fstat(f.fileno())
        if not stat.S_ISREG(a.st_mode) or a.st_uid != os.getuid() or a.st_size > MAX_BYTES:
            raise ValueError("invalid input file")
        data = f.read(MAX_BYTES + 1)
        b = os.fstat(f.fileno())
        if len(data) != a.st_size or (a.st_ino, a.st_size, a.st_mtime_ns, a.st_ctime_ns) != (b.st_ino, b.st_size, b.st_mtime_ns, b.st_ctime_ns):
            raise ValueError("input changed while staging")
        return data

def write_new(path, data, mode):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, mode)
    with os.fdopen(fd, "wb") as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())

def verify(bundle):
    root = safe_dir(bundle)
    m = json.loads(read_regular(root / "manifest.json"))
    if m.get("format") != 1 or m.get("status") != "preview-only-not-installable":
        raise ValueError("invalid staging manifest")
    expected = set(FILES) | {"com.goreecloud.systemmanager.desktop"}
    if set(m.get("files", {})) != expected or set(p.name for p in root.iterdir()) != expected | {"manifest.json"}:
        raise ValueError("unexpected bundle contents")
    for name, record in m["files"].items():
        p = root / name
        data = read_regular(p)
        if len(data) != record["bytes"] or hashlib.sha256(data).hexdigest() != record["sha256"]:
            raise ValueError("bundle content mismatch: " + name)
        if name in FILES[:2] and not p.stat().st_mode & stat.S_IXUSR:
            raise ValueError("executable mode missing")
    return m

def stage(args):
    root = safe_dir(args.output_root)
    for value in (args.source_commit, args.source_tree, args.brand_commit):
        if not re.fullmatch(r"[0-9a-f]{40}", value):
            raise ValueError("full source and brand Git hashes required")
    if not re.fullmatch(r"[0-9a-f]{64}", args.icon_sha256):
        raise ValueError("full icon SHA-256 required")
    build = Path(args.build_dir).resolve(strict=True)
    icon = read_regular(Path(args.icon))
    if hashlib.sha256(icon).hexdigest() != args.icon_sha256:
        raise ValueError("icon provenance mismatch")
    inputs = {name: read_regular(build / name) for name in FILES[:2]}
    if any(not value.startswith(b"\x7fELF") for value in inputs.values()):
        raise ValueError("expected native ELF binaries")
    inputs[FILES[2]] = icon
    # Unique staging only, never replace any existing release or activate.
    bundle = Path(tempfile.mkdtemp(prefix=args.source_commit[:12]+"-", dir=root))
    desktop = "[Desktop Entry]\nType=Application\nName=GoreeCloud System Manager (Development Preview)\nComment=Private staged development candidate; do not install\nExec="+str(bundle / FILES[0])+"\nIcon="+str(bundle / FILES[2])+"\nTerminal=false\nCategories=System;Monitor;\n"
    inputs["com.goreecloud.systemmanager.desktop"] = desktop.encode()
    m = {"format":1, "status":"preview-only-not-installable", "source_commit":args.source_commit,
         "source_tree":args.source_tree, "brand_candidate_commit":args.brand_commit,
         "qt_version":"6.12.0", "files":{}}
    for name, data in inputs.items():
        write_new(bundle / name, data, 0o700 if name in FILES[:2] else 0o600)
        m["files"][name] = {"bytes":len(data),"sha256":hashlib.sha256(data).hexdigest()}
    write_new(bundle / "manifest.json", (json.dumps(m, indent=2, sort_keys=True)+"\n").encode(), 0o600)
    verify(bundle)
    print(str(bundle))

def main():
    if os.getuid()==0 or os.getuid()!=os.geteuid():
        raise SystemExit("ordinary same-user caller required")
    os.umask(0o077)
    parser=argparse.ArgumentParser(description=__doc__)
    sub=parser.add_subparsers(dest="command",required=True)
    st=sub.add_parser("stage")
    for field in ("output-root","build-dir","icon","icon-sha256","source-commit","source-tree","brand-commit"):
        st.add_argument("--"+field,required=True)
    ve=sub.add_parser("verify")
    ve.add_argument("bundle")
    args=parser.parse_args()
    try:
        if args.command=="stage":
            stage(args)
        else:
            verify(args.bundle)
            print("Verified private preview bundle; not an installation approval.")
    except (OSError, ValueError, KeyError, TypeError) as exc:
        parser.exit(1, "Stage verification failed: "+str(exc)+"\n")

if __name__=="__main__":
    main()
