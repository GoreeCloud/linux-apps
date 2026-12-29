// SPDX-License-Identifier: MIT
//! Package-manager evidence only. No filesystem traversal or deletion.
use crate::{inventory, json_string, resolve};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::process::{Command, Stdio};

const LIMIT: u64 = 2 * 1024 * 1024;
const ROWS: usize = 30_000;

fn valid_path(s: &str) -> bool {
    s.starts_with('/')
        && s.len() <= 4096
        && !s.chars().any(char::is_control)
        && (s == "/."
            || s == "/"
            || s[1..]
                .split('/')
                .all(|p| !p.is_empty() && p != "." && p != ".."))
}

fn category(path: &str, config: bool) -> &'static str {
    if config || path.starts_with("/etc/") {
        "configuration"
    } else if path.starts_with("/usr/share/applications/") && path.ends_with(".desktop") {
        "desktop_entry"
    } else if path.starts_with("/usr/share/icons/") || path.starts_with("/usr/share/pixmaps/") {
        "icon"
    } else if [
        "/usr/lib/systemd/system/",
        "/lib/systemd/system/",
        "/usr/lib/systemd/user/",
        "/lib/systemd/user/",
    ]
    .iter()
    .any(|p| path.starts_with(p))
    {
        "service_integration"
    } else if path.starts_with("/usr/share/mime/") {
        "mime_integration"
    } else if ["/usr/bin/", "/usr/sbin/", "/bin/", "/sbin/"]
        .iter()
        .any(|p| path.starts_with(p))
    {
        "executable_location"
    } else {
        "other_manifest_path"
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Record {
    path: String,
    category: &'static str,
    conffile: bool,
    manifest: bool,
    obsolete: bool,
}

fn parse(manifest: &str, conffiles: &str) -> Result<Vec<Record>, String> {
    let mut paths = BTreeSet::new();
    for path in manifest.lines() {
        if !valid_path(path) || !paths.insert(path) || paths.len() > ROWS {
            return Err("invalid, duplicate or excessive manifest paths".into());
        }
    }
    let mut configs = BTreeMap::new();
    for line in conffiles.lines().filter(|s| !s.trim().is_empty()) {
        // dpkg prints a path, checksum, and optional status. Refuse unknown syntax.
        let line = line.trim();
        let (body, obsolete) = if let Some(s) = line.strip_suffix(" obsolete") {
            (s, true)
        } else {
            (line, false)
        };
        let (path, hash) = body.rsplit_once(' ').ok_or("invalid conffile record")?;
        if !valid_path(path)
            || hash.len() != 32
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || configs.insert(path, obsolete).is_some()
            || configs.len() > ROWS
        {
            return Err("invalid, duplicate or excessive conffile records".into());
        }
    }
    let combined: BTreeSet<_> = paths.iter().chain(configs.keys()).copied().collect();
    if combined.len() > ROWS {
        return Err("combined record limit exceeded".into());
    }
    Ok(combined
        .into_iter()
        .filter(|p| *p != "/." && *p != "/")
        .map(|p| Record {
            path: p.into(),
            category: category(p, configs.contains_key(p)),
            conffile: configs.contains_key(p),
            manifest: paths.contains(p),
            obsolete: configs.get(p).copied().unwrap_or(false),
        })
        .collect())
}

fn query(args: &[&str], id: &str) -> Result<String, String> {
    let mut child = Command::new("/usr/bin/timeout")
        .args([
            "--kill-after=1s",
            "5s",
            "/usr/bin/dpkg-query",
            "--admindir=/var/lib/dpkg",
            "--no-pager",
        ])
        .args(args)
        .arg("--")
        .arg(id)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "dpkg-query unavailable")?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("manifest output unavailable")?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes);
    let status = child.wait().map_err(|_| "manifest status unavailable")?;
    if read.is_err() || !status.success() || bytes.len() as u64 > LIMIT {
        return Err("manifest query failed or exceeded limit".into());
    }
    String::from_utf8(bytes).map_err(|_| "manifest not UTF-8".into())
}

pub fn inspect(id: &str) -> Result<String, String> {
    inspect_mode(id, false)
}

pub fn inspect_mode(id: &str, observe: bool) -> Result<String, String> {
    let status = std::fs::read_to_string("/proc/self/status").map_err(|_| "cannot verify UID")?;
    let uid = status
        .lines()
        .find_map(|s| s.strip_prefix("Uid:"))
        .and_then(|s| s.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u32>().ok());
    if !matches!(uid,Some(n) if n!=0) {
        return Err("inspection requires an unprivileged user".into());
    }
    let before = inventory()?;
    let target = resolve(&before, id)?;
    let identity = target.id();
    let manifest = query(&["--listfiles"], &identity)?;
    let conffiles = query(&["--show", "--showformat=${Conffiles}"], &identity)?;
    let rows = parse(&manifest, &conffiles)?;
    let observations = if observe {
        Some(crate::fs_evidence::inspect(
            &rows.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            &before,
        )?)
    } else {
        None
    };
    if before != inventory()? {
        return Err("package inventory changed during inspection".into());
    }
    let mut counts = BTreeMap::<&str, usize>::new();
    let items=rows.iter().enumerate().map(|(i,r)| {
        let (metadata,exists)=observations.as_ref().map(|v|(v[i].0.as_str(),v[i].1)).unwrap_or(("null",false));
        *counts.entry(r.category).or_default()+=1;
        format!("{{\"path\":{},\"category\":{},\"manifest_record\":{},\"conffile_record\":{},\"obsolete_conffile\":{},\"existence_verified\":{},\"filesystem_observation\":{},\"exclusive_ownership_verified\":false,\"cleanup_allowed\":false}}",
            json_string(&r.path),json_string(r.category),r.manifest,r.conffile,r.obsolete,exists,metadata)
    }).collect::<Vec<_>>().join(",");
    let counts = counts
        .iter()
        .map(|(k, v)| format!("{}:{}", json_string(k), v))
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("{{\"schema_version\":1,\"kind\":\"package_file_evidence\",\"target\":{},\"execution_allowed\":false,\"residual_scan_performed\":false,\"personal_data_scanned\":false,\"reclaimable_bytes\":null,\"lock_bound\":false,\"system_metadata_requested\":{},\"path_count\":{},\"categories\":{{{}}},\"rows\":[{}]}}",target.json(),observe,rows.len(),counts,items))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_union_and_categories() {
        let rows=parse("/.\n/usr/bin/demo\n/usr/share/applications/demo.desktop\n/etc/demo.conf\n/usr/share/icons/demo.png\n/usr/lib/systemd/system/demo.service\n",
            " /etc/demo.conf 0123456789abcdef0123456789abcdef\n /etc/old.conf 0123456789abcdef0123456789abcdef obsolete\n").unwrap();
        assert_eq!(rows.len(), 6);
        let old = rows.iter().find(|r| r.path == "/etc/old.conf").unwrap();
        assert!(old.conffile && old.obsolete && !old.manifest);
        assert!(rows.iter().any(|r| r.category == "desktop_entry"));
        assert!(rows.iter().any(|r| r.category == "service_integration"));
    }
    #[test]
    fn rejects_invalid_or_duplicate_paths() {
        for s in [
            "relative\n",
            "/a/../b\n",
            "/a//b\n",
            "/a\n/a\n",
            "/x\tbad\n",
        ] {
            assert!(parse(s, "").is_err(), "{s}");
        }
        assert!(parse("/a\n", " /a badhash\n").is_err());
        assert!(parse("/a\n", " /a 0123456789abcdef0123456789abcdef unknown\n").is_err());
    }
    #[test]
    fn spaces_in_recorded_paths_are_not_split() {
        assert_eq!(
            parse(
                "/etc/example file\n",
                " /etc/example file 0123456789abcdef0123456789abcdef\n"
            )
            .unwrap()[0]
                .path,
            "/etc/example file"
        );
    }
    #[test]
    fn metadata_not_filesystem_type() {
        assert_eq!(category("/usr/bin", false), "other_manifest_path");
        assert_eq!(category("/usr/bin/demo", false), "executable_location");
        assert_eq!(category("/some/path", true), "configuration");
    }
}
