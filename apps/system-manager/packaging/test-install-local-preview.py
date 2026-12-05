"""Disposable selector tests. Fake ELF fixtures are never executed."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
from unittest.mock import patch

spec=importlib.util.spec_from_file_location("installer",Path(__file__).with_name("install-local-preview.py"))
i=importlib.util.module_from_spec(spec)
spec.loader.exec_module(i)

def rejects(fn):
    try:
        fn()
    except (ValueError,OSError):
        return
    raise AssertionError("expected rejection")

# Use a synthetic icon fingerprint only inside this test process.
with tempfile.TemporaryDirectory(prefix="gc-install-fixture-") as d:
    root=Path(d)
    build=root/"build";build.mkdir(mode=0o700)
    inst=root/"install";inst.mkdir(mode=0o700)
    desk=root/"desktop";desk.mkdir(mode=0o700)
    bins=root/"bin";bins.mkdir(mode=0o700)
    icon=root/"fake.svg";icon.write_bytes(b"fixture")
    i.ICON_SHA=hashlib.sha256(icon.read_bytes()).hexdigest()
    for name in i.FILES[:2]:
        (build/name).write_bytes(b"\x7fELF"+name.encode())
    names=[]
    for commit in ("a"*40,"b"*40):
        i.prepare(inst,SimpleNamespace(source_commit=commit,source_tree="c"*40,build_dir=build,icon=icon))
        names.append(next(p.name for p in (inst/"versions").iterdir() if p.name.startswith(commit)))
    a,b=names
    def select(name, check=None, digest=None):
        m,h=i.manifest(i.version_dir(inst,name))
        return i.select(inst,name,desk,bins,m["source_commit"],digest or h,check)
    def fail_active(_):
        raise ValueError("injected active entrypoint failure")
    rejects(lambda:select(a,fail_active))
    assert i.current(inst) is None and not list(bins.iterdir()) and not list(desk.iterdir())
    rejects(lambda:select(a,digest="d"*64))
    assert i.current(inst) is None
    assert select(a) is None
    assert i.current(inst)==a
    assert select(b)==a
    assert i.current(inst)==b
    assert select(a)==b
    assert i.current(inst)==a and (inst/"versions"/b).is_dir()
    rejects(lambda:select(b,fail_active))
    assert i.current(inst)==a
    assert (bins/i.FILES[0]).resolve()==inst/"versions"/a/i.FILES[0]
    assert (bins/i.FILES[1]).resolve()==inst/"versions"/a/i.FILES[1]
    with patch.object(i.evidence,"verify_layout",side_effect=ValueError("injected evidence failure")):
        rejects(lambda:select(b))
    assert i.current(inst)==a
    with patch.object(i.evidence,"verify_layout",side_effect=[{"status":"installed_bytes_match"},ValueError("post-smoke mutation")]):
        rejects(lambda:select(b,lambda _:None))
    assert i.current(inst)==a
    observed=[]
    assert select(b,lambda p:observed.append((p/i.FILES[1]).resolve()))==a
    assert observed==[inst/"versions"/b/i.FILES[1]]
    assert select(a)==b
    assert (bins/i.FILES[1]).resolve()==inst/"versions"/a/i.FILES[1]
    (inst/"versions"/b/i.FILES[1]).write_bytes(b"tamper")
    rejects(lambda:select(b))
    assert i.current(inst)==a
    (bins/i.FILES[1]).unlink()
    (bins/i.FILES[1]).write_bytes(b"unrelated")
    rejects(lambda:select(a))
    assert (bins/i.FILES[1]).read_bytes()==b"unrelated" and i.current(inst)==a
    assert i.desktop_bytes(inst)==(desk/i.DESKTOP).read_bytes()
print("INSTALL_FIXTURE_PASS: initial failure cleanup, pin rejection, switch, rollback, evidence and active-smoke failure rollback, post-smoke recheck, active alias, tamper rejection, collision, preserved versions")
