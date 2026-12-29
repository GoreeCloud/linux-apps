// SPDX-License-Identifier: MIT
//! Read-only systemd evidence; never load unit contents or control services.
use crate::{inventory, json_string, resolve, Package};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::process::{Command, Stdio};

const LIMIT: u64 = 2 * 1024 * 1024;
const MAX_ROWS: usize = 8192;

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.@:-\\+-".contains(&b))
}
fn unit(s: &str) -> bool {
    token(s)
        && [".service", ".socket", ".timer"]
            .iter()
            .any(|suffix| s.ends_with(suffix))
}
fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new("/usr/bin/timeout")
        .args(["--kill-after=1s", "6s", program])
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("SYSTEMD_COLORS", "0")
        .env("SYSTEMD_PAGER", "cat")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut bytes = Vec::new();
    let read = child.stdout.take()?.take(LIMIT + 1).read_to_end(&mut bytes);
    let status = child.wait().ok()?;
    if read.is_err() || !status.success() || bytes.len() as u64 > LIMIT {
        return None;
    }
    String::from_utf8(bytes).ok()
}
fn files(raw: &str) -> Option<BTreeMap<String, (String, String)>> {
    let mut rows = BTreeMap::new();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<_> = line.split_whitespace().collect();
        if f.len() != 3
            || !unit(f[0])
            || !token(f[1])
            || !token(f[2])
            || rows
                .insert(f[0].into(), (f[1].into(), f[2].into()))
                .is_some()
            || rows.len() > MAX_ROWS
        {
            return None;
        }
    }
    Some(rows)
}
fn loaded(raw: &str) -> Option<BTreeMap<String, (String, String, String)>> {
    let mut rows = BTreeMap::new();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<_> = line.split_whitespace().take(4).collect();
        if f.len() != 4
            || !unit(f[0])
            || !f[1..].iter().all(|s| token(s))
            || rows
                .insert(f[0].into(), (f[1].into(), f[2].into(), f[3].into()))
                .is_some()
            || rows.len() > MAX_ROWS
        {
            return None;
        }
    }
    Some(rows)
}
fn associations(raw: &str, packages: &[Package]) -> BTreeMap<String, BTreeSet<String>> {
    let mut map = BTreeMap::<String, BTreeSet<String>>::new();
    let mut uncertain = BTreeSet::new();
    for line in raw.lines() {
        let Some((names, path)) = line.split_once(": ") else {
            continue;
        };
        let Some(id) = path
            .strip_prefix("/usr/lib/systemd/system/")
            .or_else(|| path.strip_prefix("/lib/systemd/system/"))
        else {
            continue;
        };
        if !unit(id) {
            continue;
        }
        match names
            .split(", ")
            .map(|n| resolve(packages, n).map(Package::id))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(ids) => map.entry(id.into()).or_default().extend(ids),
            Err(_) => {
                uncertain.insert(id.to_owned());
            }
        }
    }
    map.retain(|name, _| !uncertain.contains(name));
    map
}
fn state(observed: bool) -> &'static str {
    if observed {
        "observed"
    } else {
        "unavailable"
    }
}
fn render(
    f: Option<BTreeMap<String, (String, String)>>,
    l: Option<BTreeMap<String, (String, String, String)>>,
    a: Option<BTreeMap<String, BTreeSet<String>>>,
) -> Result<String, String> {
    let names: BTreeSet<_> = f
        .iter()
        .flat_map(|m| m.keys())
        .chain(l.iter().flat_map(|m| m.keys()))
        .collect();
    if names.len() > MAX_ROWS {
        return Err("service evidence row limit exceeded".into());
    }
    let mut bytes = 0usize;
    let mut rows = Vec::new();
    let mut matched = 0;
    for name in names {
        let file = f.as_ref().and_then(|m| m.get(name));
        let live = l.as_ref().and_then(|m| m.get(name));
        let owners = a.as_ref().and_then(|m| m.get(name));
        if owners.is_some() {
            matched += 1;
        }
        let value = |x: Option<&String>| x.map(|s| json_string(s)).unwrap_or_else(|| "null".into());
        let owner_json = owners
            .map(|ids| {
                format!(
                    "[{}]",
                    ids.iter()
                        .map(|s| json_string(s))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .unwrap_or_else(|| "null".into());
        let row=format!("{{\"unit\":{},\"unit_file_state\":{},\"preset\":{},\"load_state\":{},\"active_state\":{},\"sub_state\":{},\"package_candidates\":{},\"effective_owner_verified\":false,\"control_allowed\":false}}",
            json_string(name),value(file.map(|x|&x.0)),value(file.map(|x|&x.1)),value(live.map(|x|&x.0)),value(live.map(|x|&x.1)),value(live.map(|x|&x.2)),owner_json);
        bytes += row.len();
        if bytes > 4 * 1024 * 1024 {
            return Err("service evidence output limit exceeded".into());
        }
        rows.push(row);
    }
    Ok(format!("{{\"schema_version\":1,\"kind\":\"system_service_evidence\",\"scope\":\"system\",\"execution_allowed\":false,\"control_allowed\":false,\"complete_for_all_units\":false,\"unit_files_state\":\"{}\",\"runtime_state\":\"{}\",\"ownership_state\":\"{}\",\"row_count\":{},\"matched_count\":{},\"rows\":[{}]}}",
        state(f.is_some()),state(l.is_some()),state(a.is_some()),rows.len(),matched,rows.join(",")))
}
pub fn inspect() -> Result<String, String> {
    let before = inventory()?;
    let f = run(
        "/usr/bin/systemctl",
        &[
            "--system",
            "--no-pager",
            "--no-legend",
            "--plain",
            "--type=service,socket,timer",
            "list-unit-files",
        ],
    )
    .and_then(|s| files(&s));
    let l = run(
        "/usr/bin/systemctl",
        &[
            "--system",
            "--no-pager",
            "--no-legend",
            "--plain",
            "--all",
            "--type=service,socket,timer",
            "list-units",
        ],
    )
    .and_then(|s| loaded(&s));
    let a = run(
        "/usr/bin/dpkg-query",
        &[
            "--admindir=/var/lib/dpkg",
            "--no-pager",
            "--search",
            "--",
            "*/lib/systemd/system/*.service",
            "*/lib/systemd/system/*.socket",
            "*/lib/systemd/system/*.timer",
        ],
    )
    .map(|s| associations(&s, &before));
    if before != inventory()? {
        return Err("package inventory changed during service inspection".into());
    }
    render(f, l, a)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_rows_and_descriptions_not_exported() {
        let f = files("demo.service enabled enabled\ndemo.timer static -\n").unwrap();
        let l = loaded("demo.service loaded active running Sensitive description\n").unwrap();
        let s = render(Some(f), Some(l), None).unwrap();
        assert!(s.contains("\"row_count\":2"));
        assert!(s.contains("\"active_state\":\"active\""));
        assert!(!s.contains("Sensitive"));
        assert!(s.contains("\"control_allowed\":false"));
    }
    #[test]
    fn rejects_malformed_rows() {
        for s in [
            "bad.service enabled",
            "../bad.service enabled enabled",
            "bad.service enabled enabled\nbad.service static -",
            "bad.target enabled enabled",
        ] {
            assert!(files(s).is_none());
        }
        assert!(loaded("demo.service loaded active").is_none());
    }
    #[test]
    fn unavailable_is_distinct_from_empty() {
        let s = render(None, Some(BTreeMap::new()), None).unwrap();
        assert!(s.contains("\"unit_files_state\":\"unavailable\""));
        assert!(s.contains("\"runtime_state\":\"observed\""));
    }
    #[test]
    fn candidate_association_not_effective_ownership() {
        let p = crate::parse_status(
            "Package: demo\nArchitecture: amd64\nVersion: 1\nStatus: install ok installed\n\n",
        )
        .unwrap();
        let a=associations("demo: /lib/systemd/system/demo.service\nunknown: /usr/lib/systemd/system/unknown.service\ndemo: /etc/systemd/system/other.service\n",&p);
        assert_eq!(a.len(), 1);
        assert!(a["demo.service"].contains("demo:amd64"));
        let s = render(files("demo.service enabled enabled"), None, Some(a)).unwrap();
        assert!(s.contains("\"effective_owner_verified\":false"));
    }
}
