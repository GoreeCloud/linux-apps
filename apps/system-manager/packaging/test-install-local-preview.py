"""Disposable selector tests. Fake ELF fixtures are never executed."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace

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
    assert i.select(inst,a,desk,bins) is None
    assert i.current(inst)==a
    assert i.select(inst,b,desk,bins)==a
    assert i.current(inst)==b
    assert i.select(inst,a,desk,bins)==b
    assert i.current(inst)==a and (inst/"versions"/b).is_dir()
    assert (bins/i.FILES[1]).resolve()==inst/"versions"/a/i.FILES[1]
    (inst/"versions"/b/i.FILES[1]).write_bytes(b"tamper")
    rejects(lambda:i.select(inst,b,desk,bins))
    assert i.current(inst)==a
    (bins/i.FILES[1]).unlink()
    (bins/i.FILES[1]).write_bytes(b"unrelated")
    rejects(lambda:i.select(inst,a,desk,bins))
    assert (bins/i.FILES[1]).read_bytes()==b"unrelated" and i.current(inst)==a
    assert i.desktop_bytes(inst)==(desk/i.DESKTOP).read_bytes()
print("INSTALL_FIXTURE_PASS: initial select, switch, rollback, tamper rejection, command collision, preserved versions")
