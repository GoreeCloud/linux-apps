#!/usr/bin/env python3
"""Owner-local System Manager development preview preparation and activation.

No root, downloads, unattended host updater or release promotion. Caller must
verify exact source, required hosted CI, local build and dependency provenance.
Manifest hash is a review checkpoint, not a signature.
"""
import argparse
import fcntl
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import uuid

spec = importlib.util.spec_from_file_location("stage_helpers", Path(__file__).with_name("stage-local-preview.py"))
helpers = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helpers)
safe_dir, read_regular, write_new = helpers.safe_dir, helpers.read_regular, helpers.write_new
BRAND = "aa71881d307b204d62d0257a23db2f6b37e637bf"
ICON_SHA = "3069fb4c7d7d70cf5e0c051a6ad295cf9de180af98290b8c72179e4a5f2e358c"
FILES = ("goreecloud-system-manager", "gc-system", "pulse-frame.svg")
DESKTOP = "com.goreecloud.systemmanager.desktop"

def sha(data):
    return hashlib.sha256(data).hexdigest()

def full_hash(value, length):
    if not re.fullmatch("[0-9a-f]{"+str(length)+"}", value):
        raise ValueError("invalid full fingerprint")
    return value

def owned_dir(path):
    p = Path(path)
    if not p.is_absolute() or p.resolve() != p or not re.fullmatch(r"/[A-Za-z0-9_./-]+", str(p)):
        raise ValueError("canonical directory required")
    s = p.stat()
    if not stat.S_ISDIR(s.st_mode) or s.st_uid != os.getuid() or s.st_mode & 0o022:
        raise ValueError("unsafe writable directory")
    return p

def versions(root):
    p = root / "versions"
    try:
        p.mkdir(mode=0o700)
    except FileExistsError:
        pass
    return safe_dir(p)

def version_dir(root, name):
    if not re.fullmatch(r"[0-9a-f]{40}-[a-zA-Z0-9_]{8}", name):
        raise ValueError("invalid version identifier")
    return safe_dir(versions(root) / name)

def manifest(bundle):
    raw = read_regular(bundle / "manifest.json")
    m = json.loads(raw)
    if m.get("format") != 1 or m.get("channel") != "owner-local-development-preview" or m.get("brand_commit") != BRAND or m.get("qt_version") != "6.12.0":
        raise ValueError("manifest contract mismatch")
    full_hash(m["source_commit"], 40)
    full_hash(m["source_tree"], 40)
    if not bundle.name.startswith(m["source_commit"]+"-"):
        raise ValueError("version/source mismatch")
    if set(m["files"]) != set(FILES) or set(p.name for p in bundle.iterdir()) != set(FILES)|{"manifest.json"}:
        raise ValueError("unexpected files")
    for name in FILES:
        data = read_regular(bundle/name)
        if m["files"][name] != {"sha256":sha(data),"bytes":len(data)}:
            raise ValueError("content mismatch")
        mode = (bundle/name).stat().st_mode
        if mode & 0o077 or (name in FILES[:2] and (not mode & stat.S_IXUSR or not data.startswith(b"\x7fELF"))):
            raise ValueError("unsafe payload mode or type")
        if name == FILES[2] and sha(data) != ICON_SHA:
            raise ValueError("official icon mismatch")
    return m,sha(raw)

def prepare(root, args):
    full_hash(args.source_commit,40)
    full_hash(args.source_tree,40)
    build = Path(args.build_dir).resolve(strict=True)
    data = {n:read_regular(build/n) for n in FILES[:2]}
    data[FILES[2]] = read_regular(Path(args.icon))
    if sha(data[FILES[2]]) != ICON_SHA or any(not data[n].startswith(b"\x7fELF") for n in FILES[:2]):
        raise ValueError("invalid build payload or official icon")
    bundle = Path(tempfile.mkdtemp(prefix=args.source_commit+"-",dir=versions(root)))
    m = {"format":1,"channel":"owner-local-development-preview","source_commit":args.source_commit,
         "source_tree":args.source_tree,"brand_commit":BRAND,"qt_version":"6.12.0","files":{}}
    for n,b in data.items():
        write_new(bundle/n,b,0o700 if n in FILES[:2] else 0o600)
        m["files"][n]={"sha256":sha(b),"bytes":len(b)}
    write_new(bundle/"manifest.json",(json.dumps(m,sort_keys=True,indent=2)+"\n").encode(),0o600)
    _,fingerprint=manifest(bundle)
    print(json.dumps({"version":bundle.name,"manifest_sha256":fingerprint}))

def current(root):
    p=root/"current"
    if not os.path.lexists(p):
        return None
    if not p.is_symlink():
        raise ValueError("unexpected current selector")
    target=os.readlink(p)
    if not target.startswith("versions/") or "/" in target[9:]:
        raise ValueError("unsafe current selector")
    name=target[9:]
    manifest(version_dir(root,name))
    return name

def desktop_bytes(root):
    return ("[Desktop Entry]\nType=Application\nName=GoreeCloud System Manager (Development Preview)\n"
            "Comment=Local read-only system observation\nExec="+str(root/"current"/FILES[0])+
            "\nIcon="+str(root/"current"/FILES[2])+"\nTerminal=false\nCategories=System;Monitor;\n").encode()

def verify_registration(root, desktop_dir, bin_dir):
    d=owned_dir(desktop_dir)/DESKTOP
    b=owned_dir(bin_dir)
    expected=desktop_bytes(root)
    if os.path.lexists(d) and (d.is_symlink() or read_regular(d)!=expected):
        raise ValueError("desktop entry collision")
    for n in FILES[:2]:
        p=b/n
        if os.path.lexists(p) and (not p.is_symlink() or os.readlink(p)!=str(root/"current"/n)):
            raise ValueError("command collision")
    return d,b,expected

def select(root,name,desktop_dir,bin_dir):
    """Only called after qualification and manifest verification."""
    bundle=version_dir(root,name)
    manifest(bundle)
    before=current(root)
    d,b,expected=verify_registration(root,desktop_dir,bin_dir)
    created=[]
    temp=root/(".selector-"+uuid.uuid4().hex)
    try:
        if not os.path.lexists(d):
            write_new(d,expected,0o600)
            created.append(d)
        for n in FILES[:2]:
            p=b/n
            if not os.path.lexists(p):
                p.symlink_to(root/"current"/n)
                created.append(p)
        temp.symlink_to("versions/"+name)
        os.replace(temp,root/"current")
    except Exception:
        if os.path.lexists(temp):
            temp.unlink()
        for p in reversed(created):
            p.unlink()
        raise
    if current(root)!=name:
        raise ValueError("selector readback failed")
    return before

def qualify(bundle):
    # Only operator-reviewed build, pinned manifest, no shell.
    env=dict(os.environ,QT_QPA_PLATFORM="offscreen",QT_QUICK_BACKEND="software")
    with tempfile.TemporaryDirectory(prefix="gc-system-alias-") as tmp:
        alias=Path(tmp)/FILES[0]
        alias.symlink_to(bundle/FILES[0])
        (Path(tmp)/FILES[1]).symlink_to("/nonexistent")
        for executable in (bundle/FILES[0],alias):
            p=subprocess.run([str(executable),"--self-test"],env=env,timeout=40,capture_output=True,text=True)
            log=p.stdout+p.stderr
            if p.returncode or "Official Pulse Frame source and 16/32/48/128 px renders verified" not in log or "Desktop self-test passed" not in log or re.search(r"TypeError:|ReferenceError:|Unable to assign|Cannot assign|Binding loop|QQmlApplicationEngine failed|Cannot create delegate|destroyed during incubation",log,re.I):
                raise ValueError("native direct/alias qualification failed")
    print("Native icon and sixteen-view qualification passed through direct and isolated alias paths",file=sys.stderr)

def activate(root,args):
    bundle=version_dir(root,args.version)
    m,h=manifest(bundle)
    if h!=full_hash(args.manifest_sha256,64) or m["source_commit"]!=full_hash(args.source_commit,40):
        raise ValueError("reviewed manifest or source mismatch")
    verify_registration(root,args.desktop_dir,args.bin_dir)
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        d=Path(tmp)/DESKTOP
        write_new(d,desktop_bytes(root),0o600)
        subprocess.run(["/usr/bin/desktop-file-validate",str(d)],check=True,timeout=5)
    qualify(bundle)
    if manifest(bundle)[1]!=h:
        raise ValueError("bundle changed during qualification")
    old=select(root,args.version,args.desktop_dir,args.bin_dir)
    print(json.dumps({"current":current(root),"previous":old,"manifest_sha256":h}))

def main():
    if os.getuid()==0 or os.getuid()!=os.geteuid():
        raise SystemExit("ordinary same-user caller required")
    os.umask(0o077)
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--root",required=True)
    s=p.add_subparsers(dest="command",required=True)
    prep=s.add_parser("prepare")
    for key in ("source-commit","source-tree","build-dir","icon"):
        prep.add_argument("--"+key,required=True)
    act=s.add_parser("activate")
    for key in ("version","manifest-sha256","source-commit","desktop-dir","bin-dir"):
        act.add_argument("--"+key,required=True)
    s.add_parser("status")
    a=p.parse_args()
    try:
        root=safe_dir(a.root)
        fd=os.open(root/".lock",os.O_CREAT|os.O_NOFOLLOW|os.O_RDWR,0o600)
        with os.fdopen(fd,"r+b") as lock:
            fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
            if a.command=="prepare":
                prepare(root,a)
            elif a.command=="activate":
                activate(root,a)
            else:
                name=current(root)
                print(json.dumps({"current":name,"versions":[p.name for p in versions(root).iterdir() if p.is_dir() and not p.is_symlink()]}))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError) as e:
        p.exit(1,"Preview operation failed: "+str(e)+"\n")

if __name__=="__main__":
    main()
