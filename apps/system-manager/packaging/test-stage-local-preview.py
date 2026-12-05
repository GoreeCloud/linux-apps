"""Disposable fixture tests; never install or execute the fake ELF fixtures."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

SCRIPT = Path(__file__).with_name("stage-local-preview.py")
def run(*args, ok=True):
    p = subprocess.run([sys.executable, str(SCRIPT), *map(str,args)], capture_output=True, text=True)
    assert (p.returncode == 0) == ok, (p.returncode,p.stderr)
    return p.stdout.strip()

with tempfile.TemporaryDirectory(prefix="gc-stage-test-") as tmp:
    root = Path(tmp)
    build = root/"build";build.mkdir(mode=0o700)
    output = root/"stages";output.mkdir(mode=0o700)
    icon = root/"candidate.svg";icon.write_text('<svg xmlns="http://www.w3.org/2000/svg"/>')
    for name in ("goreecloud-system-manager","gc-system"):
        (build/name).write_bytes(b"\x7fELF" + name.encode())
    common = ("stage","--output-root",output,"--build-dir",build,"--icon",icon,
              "--source-commit","a"*40,"--source-tree","b"*40,"--brand-commit","c"*40)
    digest = hashlib.sha256(icon.read_bytes()).hexdigest()
    first = Path(run(*common,"--icon-sha256",digest))
    second = Path(run(*common,"--icon-sha256",digest))
    assert first != second and first.is_dir() and second.is_dir()
    assert json.loads((first/"manifest.json").read_text())["status"] == "preview-only-not-installable"
    run("verify",first);run("verify",second)
    assert len(list(output.iterdir())) == 2
    run(*common,"--icon-sha256","0"*64,ok=False)
    assert len(list(output.iterdir())) == 2
    (second/"gc-system").write_bytes(b"tampered")
    run("verify",second,ok=False);run("verify",first)
    (second/"gc-system").unlink()
    (second/"gc-system").symlink_to(first/"gc-system")
    run("verify",second,ok=False);run("verify",first)
    output.chmod(0o755)
    run(*common,"--icon-sha256",digest,ok=False)
    output.chmod(0o700)
    assert len(list(output.iterdir())) == 2
print("STAGE_FIXTURE_PASS: unique version directories, hash/mode verification, tamper and symlink rejection, private-root enforcement, prior bundle retained")
