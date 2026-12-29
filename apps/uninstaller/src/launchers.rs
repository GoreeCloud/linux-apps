// SPDX-License-Identifier: MIT
//! System desktop-entry metadata only. Never launch or interpret Exec.
use crate::{inventory, json_string, resolve, Package};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};

const ROOT: &str = "/usr/share/applications";
const FILE_LIMIT: u64 = 64 * 1024;
const QUERY_LIMIT: u64 = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
struct Launcher {
    name: String,
    icon: String,
    categories: Vec<String>,
    hidden: bool,
    no_display: bool,
    desktop_restricted: bool,
}

fn clean_text(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && !s.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}
fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}
fn desktop_id(s: &str) -> bool {
    token(s) && s.ends_with(".desktop") && !s.starts_with('.')
}

fn parse(s: &str) -> Option<Launcher> {
    let mut fields = BTreeMap::new();
    let mut main = false;
    let mut seen = false;
    for line in s.lines() {
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
            if main {
                if seen {
                    return None;
                }
                seen = true;
            }
            continue;
        }
        if !main || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if matches!(
            key,
            "Type"
                | "Name"
                | "Icon"
                | "Categories"
                | "Hidden"
                | "NoDisplay"
                | "OnlyShowIn"
                | "NotShowIn"
                | "TryExec"
        ) && fields.insert(key, value).is_some()
        {
            return None;
        }
    }
    if fields.get("Type") != Some(&"Application") {
        return None;
    }
    let name = *fields.get("Name")?;
    if !clean_text(name, 512) {
        return None;
    }
    let flag = |key| match fields.get(key).copied() {
        None | Some("false") => Some(false),
        Some("true") => Some(true),
        _ => None,
    };
    let icon = fields
        .get("Icon")
        .copied()
        .filter(|s| token(s))
        .unwrap_or("");
    let categories = fields
        .get("Categories")
        .copied()
        .unwrap_or("")
        .split(';')
        .filter(|s| token(s))
        .take(32)
        .map(str::to_owned)
        .collect();
    Some(Launcher {
        name: name.into(),
        icon: icon.into(),
        categories,
        hidden: flag("Hidden")?,
        no_display: flag("NoDisplay")?,
        desktop_restricted: ["OnlyShowIn", "NotShowIn", "TryExec"]
            .iter()
            .any(|k| fields.contains_key(k)),
    })
}

fn safe_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_dir() && !m.file_type().is_symlink() && m.uid() == 0 && m.mode() & 0o022 == 0
    })
}

fn read_entry(path: &Path) -> Option<Launcher> {
    let m = fs::symlink_metadata(path).ok()?;
    if !m.is_file()
        || m.file_type().is_symlink()
        || m.uid() != 0
        || m.mode() & 0o022 != 0
        || m.len() > FILE_LIMIT
    {
        return None;
    }
    let f = File::open(path).ok()?;
    let current = f.metadata().ok()?;
    if !current.is_file()
        || current.dev() != m.dev()
        || current.ino() != m.ino()
        || current.uid() != 0
        || current.mode() & 0o022 != 0
    {
        return None;
    }
    let mut data = String::new();
    f.take(FILE_LIMIT + 1).read_to_string(&mut data).ok()?;
    if data.len() as u64 > FILE_LIMIT {
        return None;
    }
    parse(&data)
}

fn owners(raw: &str, packages: &[Package]) -> BTreeMap<String, BTreeSet<String>> {
    let mut result = BTreeMap::<String, BTreeSet<String>>::new();
    for line in raw.lines() {
        let Some((names, path)) = line.split_once(": ") else {
            continue;
        };
        let Some(id) = path.strip_prefix("/usr/share/applications/") else {
            continue;
        };
        if !desktop_id(id) {
            continue;
        }
        // Do not infer ownership from partially resolved multi-owner records.
        let resolved = names
            .split(", ")
            .map(|n| resolve(packages, n).map(Package::id))
            .collect::<Result<Vec<_>, _>>();
        if let Ok(ids) = resolved {
            result.entry(id.into()).or_default().extend(ids);
        } else {
            result.entry(id.into()).or_default().insert(String::new());
        }
    }
    result
}

#[derive(Debug, PartialEq, Eq)]
enum OwnershipError {
    Timeout,
    Unavailable,
}

fn ownership_with_retry(
    mut query: impl FnMut() -> Result<String, OwnershipError>,
) -> (Result<String, OwnershipError>, usize) {
    match query() {
        Err(OwnershipError::Timeout) => (query(), 2),
        result => (result, 1),
    }
}

fn ownership_query() -> Result<String, OwnershipError> {
    let mut child = Command::new("/usr/bin/timeout")
        .args([
            "--kill-after=1s",
            "8s",
            "/usr/bin/dpkg-query",
            "--admindir=/var/lib/dpkg",
            "--no-pager",
            "--search",
            "--",
            "/usr/share/applications/*.desktop",
        ])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| OwnershipError::Unavailable)?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or(OwnershipError::Unavailable)?
        .take(QUERY_LIMIT + 1)
        .read_to_end(&mut bytes);
    let status = child.wait().map_err(|_| OwnershipError::Unavailable)?;
    if read.is_err() || bytes.len() as u64 > QUERY_LIMIT {
        return Err(OwnershipError::Unavailable);
    }
    if status.code() == Some(124) {
        return Err(OwnershipError::Timeout);
    }
    if !status.success() {
        return Err(OwnershipError::Unavailable);
    }
    String::from_utf8(bytes).map_err(|_| OwnershipError::Unavailable)
}

pub fn inspect() -> Result<String, String> {
    for p in ["/", "/usr", "/usr/share", ROOT] {
        if !safe_dir(Path::new(p)) {
            return Err("system launcher directory unavailable or unsafe".into());
        }
    }
    let before = inventory()?;
    let (ownership, attempts) = ownership_with_retry(ownership_query);
    let (ownership_state, association) = match ownership {
        Ok(raw) => ("observed", owners(&raw, &before)),
        Err(OwnershipError::Timeout) => ("timed_out", BTreeMap::new()),
        Err(OwnershipError::Unavailable) => ("unavailable", BTreeMap::new()),
    };
    let mut rows = Vec::new();
    let mut skipped = 0;
    let mut matched = 0;
    let mut visible_candidates = 0;
    for (i, entry) in fs::read_dir(ROOT)
        .map_err(|_| "desktop directory unavailable")?
        .enumerate()
    {
        if i >= MAX_ENTRIES {
            return Err("desktop directory entry limit exceeded".into());
        }
        let entry = entry.map_err(|_| "desktop directory read failed")?;
        let name = entry.file_name();
        let Some(id) = name.to_str() else {
            skipped += 1;
            continue;
        };
        if !id.ends_with(".desktop") {
            continue;
        }
        if !desktop_id(id) {
            skipped += 1;
            continue;
        }
        let Some(app) = read_entry(&entry.path()) else {
            skipped += 1;
            continue;
        };
        let owner = association
            .get(id)
            .filter(|set| set.len() == 1)
            .and_then(|set| set.first())
            .filter(|s| !s.is_empty());
        if owner.is_some() {
            matched += 1;
        }
        if !app.hidden && !app.no_display && !app.desktop_restricted {
            visible_candidates += 1;
        }
        rows.push((app.name.to_lowercase(),id.to_owned(),format!(
            "{{\"desktop_id\":{},\"name\":{},\"icon_theme_name\":{},\"categories\":[{}],\"hidden\":{},\"no_display\":{},\"desktop_restricted\":{},\"package_id\":{},\"ownership_record_matched\":{},\"launch_allowed\":false}}",
            json_string(id),json_string(&app.name),if app.icon.is_empty(){"null".into()}else{json_string(&app.icon)},
            app.categories.iter().map(|s|json_string(s)).collect::<Vec<_>>().join(","),app.hidden,app.no_display,app.desktop_restricted,
            owner.map(|s|json_string(s)).unwrap_or_else(||"null".into()),owner.is_some()
        )));
    }
    if before != inventory()? {
        return Err("package inventory changed during launcher inspection".into());
    }
    rows.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    Ok(format!("{{\"schema_version\":1,\"kind\":\"system_launcher_evidence\",\"complete_for_all_launchers\":false,\"launch_allowed\":false,\"execution_allowed\":false,\"user_directories_scanned\":false,\"ownership_state\":{},\"ownership_attempts\":{},\"row_count\":{},\"matched_count\":{},\"visible_candidates\":{},\"skipped_count\":{},\"rows\":[{}]}}",json_string(ownership_state),attempts,rows.len(),matched,visible_candidates,skipped,rows.into_iter().map(|r|r.2).collect::<Vec<_>>().join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retries_timeout_once_and_never_other_failures() {
        let mut calls = 0;
        let (result, attempts) = ownership_with_retry(|| {
            calls += 1;
            if calls == 1 {
                Err(OwnershipError::Timeout)
            } else {
                Ok("record".into())
            }
        });
        assert_eq!(result, Ok("record".into()));
        assert_eq!((calls, attempts), (2, 2));
        let (result, attempts) = ownership_with_retry(|| Err(OwnershipError::Timeout));
        assert_eq!((result, attempts), (Err(OwnershipError::Timeout), 2));
        let (result, attempts) = ownership_with_retry(|| Err(OwnershipError::Unavailable));
        assert_eq!((result, attempts), (Err(OwnershipError::Unavailable), 1));
    }
    #[test]
    fn main_section_only_and_ignored_execution() {
        let a=parse("[Desktop Entry]\nType=Application\nName=Demo\nIcon=demo\nCategories=Utility;System;\nExec=evil\n[Desktop Action Test]\nName=Other\n").unwrap();
        assert_eq!(a.name, "Demo");
        assert_eq!(a.icon, "demo");
        assert_eq!(a.categories, ["Utility", "System"]);
    }
    #[test]
    fn strict_visibility_and_icon_metadata() {
        let a=parse("[Desktop Entry]\nType=Application\nName=Demo\nIcon=/tmp/evil.png\nNoDisplay=true\nTryExec=whatever\n").unwrap();
        assert!(a.no_display && a.desktop_restricted);
        assert!(a.icon.is_empty());
        assert!(parse("[Desktop Entry]\nType=Application\nName=Demo\nHidden=maybe\n").is_none());
        assert!(parse("[Desktop Entry]\nType=Application\nName=Demo\nName=Other\n").is_none());
        assert!(!desktop_id("../bad.desktop"));
    }
    #[test]
    fn exact_ownership_no_guessing() {
        let p = crate::parse_status(
            "Package: demo\nArchitecture: amd64\nVersion: 1\nStatus: install ok installed\n\n",
        )
        .unwrap();
        let o=owners("demo:amd64: /usr/share/applications/demo.desktop\nunknown: /usr/share/applications/unknown.desktop\ndemo: /usr/share/applications/sub/bad.desktop\n",&p);
        assert_eq!(o["demo.desktop"].first().unwrap(), "demo:amd64");
        assert_eq!(o["unknown.desktop"].first().unwrap(), "");
        assert_eq!(o.len(), 2);
    }
}
