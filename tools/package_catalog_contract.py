#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Validate GoreeCloud application catalog v1; output counts only, never identities."""
import collections
import copy
import json
import re
import sys
import unittest

LIMIT = 32 * 1024 * 1024
ROW_LIMIT = 100_000
SCOPES = {("dpkg", "system"), ("flatpak", "user"), ("flatpak", "system"),
          ("snap", "system"), ("rpm", "system"), ("pacman", "system")}
STATES = {"observed", "unavailable", "not_installed"}
BASE = {"id", "name", "architecture", "version", "source", "scope",
        "installed_kib", "held", "protected_or_uncertain"}
TOKEN = r"[A-Za-z0-9][A-Za-z0-9._+-]*"
VERSION = r"[A-Za-z0-9._+~^-]+"

class InvalidCatalog(ValueError):
    pass

def require(ok, reason):
    if not ok:
        raise InvalidCatalog(reason)

def no_duplicates(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON field")
        result[key] = value
    return result

def invalid_constant(_):
    raise InvalidCatalog("nonfinite JSON number")

def text(value, maximum=512):
    return (isinstance(value, str) and 0 < len(value.encode("utf-8")) <= maximum
            and not any(ord(c) < 32 or 127 <= ord(c) < 160 for c in value))

def token(value, maximum=255):
    return text(value, maximum) and re.fullmatch(TOKEN, value) is not None

def uint(value, limit=2**64-1):
    return type(value) is int and 0 <= value <= limit

def epoch(value):
    return re.fullmatch(r"0|[1-9][0-9]{0,9}", value) is not None and int(value) <= 2**32-1

def parse(raw):
    require(len(raw) <= LIMIT, "input exceeds size limit")
    return json.loads(raw.decode("utf-8"), object_pairs_hook=no_duplicates,
                      parse_constant=invalid_constant)

def validate(data):
    require(type(data) is dict and set(data) == {"schema_version", "kind",
            "complete_for_all_sources", "execution_allowed", "sources", "rows"},
            "unexpected catalog envelope")
    require(type(data["schema_version"]) is int and data["schema_version"] == 1
            and data["kind"] == "application_catalog"
            and data["complete_for_all_sources"] is False
            and data["execution_allowed"] is False, "unsupported catalog or authority")
    statuses = {}
    require(type(data["sources"]) is list and len(data["sources"]) == len(SCOPES),
            "missing or excessive source scopes")
    for s in data["sources"]:
        require(type(s) is dict and set(s) == {"source", "scope", "state", "count"},
                "invalid source record")
        require(all(isinstance(s[k], str) for k in ("source", "scope", "state")),
                "invalid source identity")
        scope = (s["source"], s["scope"])
        require(scope in SCOPES and scope not in statuses and s["state"] in STATES,
                "unknown or duplicate source scope")
        require(uint(s["count"], ROW_LIMIT) if s["state"] == "observed"
                else s["count"] is None, "source state/count contradiction")
        statuses[scope] = s
    require(type(data["rows"]) is list and len(data["rows"]) <= ROW_LIMIT,
            "invalid row collection")
    counts = collections.Counter()
    ids = set()
    for row in data["rows"]:
        require(type(row) is dict and BASE <= row.keys(), "invalid package row")
        require(all(isinstance(row[k], str) for k in ("source", "scope")),
                "invalid row scope")
        source, scope = row["source"], row["scope"]
        key = (source, scope)
        require(key in statuses and statuses[key]["state"] == "observed",
                "row belongs to an unobserved scope")
        require(set(row) == (BASE if source == "dpkg" else BASE | {"revision", "preview_supported"}),
                "unexpected row fields")
        name, arch, version, identity = (row[k] for k in ("name", "architecture", "version", "id"))
        require(token(name) and token(arch, 64) and text(version)
                and text(identity, 1024), "invalid package identity")
        require(identity not in ids, "duplicate package identity")
        if source == "dpkg":
            require(re.fullmatch(r"[a-z0-9][a-z0-9+.-]{1,254}", name)
                    and re.fullmatch(r"[a-z0-9][a-z0-9-]{0,63}", arch)
                    and identity == f"{name}:{arch}", "dpkg identity mismatch")
            require(type(row["held"]) is bool and type(row["protected_or_uncertain"]) is bool
                    and (row["installed_kib"] is None or uint(row["installed_kib"])),
                    "invalid dpkg metadata")
        else:
            require(row["protected_or_uncertain"] is True and row["preview_supported"] is False
                    and row["held"] is None and row["installed_kib"] is None,
                    "foreign package authority or fabricated metadata")
            revision = row["revision"]
            require(text(revision), "invalid package revision")
            if source == "flatpak":
                require("." in name and token(revision, 128)
                        and identity == f"flatpak:{scope}:{name}:{arch}:{revision}",
                        "Flatpak identity mismatch")
            elif source == "snap":
                require(arch == "Unknown" and token(revision, 64)
                        and identity == f"snap:system:{name}:{revision}", "Snap identity mismatch")
            elif source == "rpm":
                parts = identity.split(":")
                require(len(parts) == 7 and parts[:4] == ["rpm", "system", name, arch]
                        and epoch(parts[4])
                        and all(text(v, 255) and re.fullmatch(VERSION, v) for v in parts[5:])
                        and version == f"{parts[4]}:{parts[5]}-{parts[6]}"
                        and revision == version, "RPM identity mismatch")
            elif source == "pacman":
                match = re.fullmatch(r"(?:(0|[1-9][0-9]{0,9}):)?([A-Za-z0-9._+~^]+)-([0-9]+(?:\.[0-9]+)*)", version)
                require(arch == "Unknown" and identity == f"pacman:system:{name}"
                        and revision == version and len(version) <= 255
                        and match is not None and (match[1] is None or epoch(match[1])),
                        "Pacman identity mismatch")
        ids.add(identity)
        counts[key] += 1
    for key, s in statuses.items():
        if s["state"] == "observed":
            require(s["count"] == counts[key], "source row count mismatch")
    return {"schema_version": 1, "status": "validated_catalog", "row_count": len(ids),
            "sources": [statuses[key] for key in sorted(statuses)],
            "complete_for_all_sources": False, "execution_allowed": False}

def fixture():
    def row(source, scope, name, arch, version, ident, revision):
        return dict(source=source, scope=scope, name=name, architecture=arch,
                    version=version, id=ident, revision=revision, installed_kib=None,
                    held=None, protected_or_uncertain=True, preview_supported=False)
    rows = [row("rpm","system","sample","noarch","2:1.2.3-4","rpm:system:sample:noarch:2:1.2.3:4","2:1.2.3-4"),
            row("pacman","system","sample","Unknown","2:1.2.3-4","pacman:system:sample","2:1.2.3-4")]
    return dict(schema_version=1,kind="application_catalog",complete_for_all_sources=False,
                execution_allowed=False, rows=rows,
                sources=[dict(source=s,scope=p,state="observed" if s in ("rpm","pacman") else "unavailable",
                              count=1 if s in ("rpm","pacman") else None) for s,p in sorted(SCOPES)])

class ContractTests(unittest.TestCase):
    def test_valid_and_redacted(self):
        result = validate(fixture())
        self.assertEqual(result["row_count"], 2)
        self.assertNotIn("sample", json.dumps(result))
    def test_zero_is_not_unavailable(self):
        data = fixture()
        data["rows"] = []
        for s in data["sources"]:
            if s["state"] == "observed":
                s["count"] = 0
        self.assertEqual(validate(data)["row_count"], 0)
        s = next(s for s in data["sources"] if s["state"] == "unavailable")
        s["count"] = 0
        with self.assertRaises(InvalidCatalog):
            validate(data)
    def test_refuse_contradictions(self):
        for key, value in (("execution_allowed",True),("complete_for_all_sources",True),("schema_version",True)):
            data = fixture()
            data[key] = value
            with self.assertRaises(InvalidCatalog):
                validate(data)
        for key,value in (("protected_or_uncertain",False),("preview_supported",True),("held",False),
                          ("installed_kib",1),("version","0:1.2.3-4"),("id","rpm:system:wrong:noarch:2:1.2.3:4")):
            data = fixture()
            data["rows"][0][key] = value
            with self.assertRaises(InvalidCatalog):
                validate(data)
    def test_scope_count_and_duplicates(self):
        for mutation in ("duplicate_row","duplicate_scope","wrong_count","unobserved","unknown_field"):
            data = fixture()
            s = next(s for s in data["sources"] if s["source"]=="rpm")
            if mutation=="duplicate_row": data["rows"].append(copy.copy(data["rows"][0]))
            if mutation=="duplicate_scope": data["sources"][0]=copy.copy(data["sources"][1])
            if mutation=="wrong_count": s["count"]=0
            if mutation=="unobserved": s.update(state="unavailable",count=None)
            if mutation=="unknown_field": data["rows"][0]["execute"]=True
            with self.assertRaises(InvalidCatalog):
                validate(data)
    def test_pacman_invalid_release(self):
        for version in ("1-", "1-abc", "1-1..2", "00:1-1"):
            data = fixture()
            data["rows"][1].update(version=version,revision=version)
            with self.assertRaises(InvalidCatalog):
                validate(data)
    def test_json_duplicate_and_nonfinite(self):
        for raw in (b'{"x":1,"x":2}', b'{"x":NaN}'):
            with self.assertRaises(InvalidCatalog):
                parse(raw)

def main():
    if sys.argv[1:] == ["--self-test"]:
        result = unittest.TextTestRunner(verbosity=2).run(
            unittest.defaultTestLoader.loadTestsFromTestCase(ContractTests))
        return 0 if result.wasSuccessful() else 1
    if sys.argv[1:]:
        print("Usage: package_catalog_contract.py [--self-test]", file=sys.stderr)
        return 2
    try:
        result = validate(parse(sys.stdin.buffer.read(LIMIT + 1)))
    except (InvalidCatalog, ValueError, UnicodeError, RecursionError, TypeError):
        print("CATALOG_REFUSED: invalid or unsupported inventory evidence", file=sys.stderr)
        return 1
    print(json.dumps(result, sort_keys=True))
    return 0

if __name__ == "__main__":
    sys.exit(main())
