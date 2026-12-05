//! Bounded, read-only XDG autostart inventory; never execute an entry.
use crate::scan::{fdpath, mount_id, open_node, open_root, uid};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
const MAX_BYTES: u64 = 64 * 1024;
const MAX_ENTRIES: usize = 1024;
const MAX_ROOTS: usize = 8;
fn absolute(s: &std::ffi::OsStr) -> Option<PathBuf> {
    let p = PathBuf::from(s);
    (p.is_absolute()
        && !p
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        && p.as_os_str().len() <= 4096)
        .then_some(p)
}
fn roots(
    home: Option<OsString>,
    config: Option<OsString>,
    dirs: Option<OsString>,
) -> (Vec<(PathBuf, bool)>, bool) {
    let mut result = Vec::new();
    let mut partial = false;
    let user = config.as_deref().and_then(absolute).or_else(|| {
        home.as_deref()
            .and_then(absolute)
            .map(|p| p.join(".config"))
    });
    if let Some(p) = user {
        result.push((p.join("autostart"), true));
    } else {
        partial = true;
    }
    let dirs = dirs
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into());
    for p in std::env::split_paths(&dirs) {
        if let Some(p) = absolute(p.as_os_str()) {
            let p = p.join("autostart");
            if result.iter().any(|(old, _)| old == &p) {
                continue;
            }
            if result.len() >= MAX_ROOTS {
                partial = true;
                break;
            }
            result.push((p, false));
        }
    }
    (result, partial)
}
fn rule(input: &str, desktop: &[&str]) -> &'static str {
    let mut fields = BTreeMap::new();
    let mut section = false;
    let mut found = false;
    let mut extension = false;
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            section = line == "[Desktop Entry]";
            if section {
                if found {
                    return "unknown";
                }
                found = true;
            }
            continue;
        }
        if !section {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return "unknown";
        };
        let key = key.trim();
        let value = value.trim();
        if key.starts_with("X-") || key == "AutostartCondition" {
            extension = true;
        }
        if matches!(
            key,
            "Type"
                | "Hidden"
                | "OnlyShowIn"
                | "NotShowIn"
                | "TryExec"
                | "Exec"
                | "DBusActivatable"
                | "X-GNOME-Autostart-enabled"
        ) && fields.insert(key, value).is_some()
        {
            return "unknown";
        }
    }
    if !found {
        return "unknown";
    }
    match fields.get("Hidden").copied() {
        Some("true") => return "hidden",
        Some("false") | None => {}
        _ => return "unknown",
    }
    if fields.get("Type") != Some(&"Application") {
        return "unknown";
    }
    if fields.get("X-GNOME-Autostart-enabled") == Some(&"false") {
        return "conditional";
    }
    let only = fields.get("OnlyShowIn");
    let not = fields.get("NotShowIn");
    if only.is_some() && not.is_some() {
        return "unknown";
    }
    if let Some(list) = only.or(not) {
        if desktop.is_empty() || list.contains('\\') {
            return "conditional";
        }
        let matches = list
            .split(';')
            .filter(|s| !s.is_empty())
            .any(|s| desktop.contains(&s));
        if (only.is_some() && !matches) || (not.is_some() && matches) {
            return "desktop_excluded";
        }
    }
    if fields.contains_key("TryExec") || extension {
        return "conditional";
    }
    if fields.get("Exec").is_none_or(|v| v.is_empty())
        && fields.get("DBusActivatable") != Some(&"true")
    {
        return "unknown";
    }
    "no_known_exclusion"
}
fn label(name: &std::ffi::OsStr) -> String {
    name.to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-@".contains(c) {
                c
            } else {
                '�'
            }
        })
        .collect()
}
fn read_entry(
    root: &File,
    name: &std::ffi::OsStr,
    owner: u32,
    user: u32,
    user_scope: bool,
) -> Option<String> {
    let node = open_node(&fdpath(root).join(name), false).ok()?;
    let m = node.metadata().ok()?;
    if !m.is_file()
        || m.len() > MAX_BYTES
        || m.dev() != root.metadata().ok()?.dev()
        || mount_id(&node).ok()? != mount_id(root).ok()?
        || m.mode() & 0o022 != 0
    {
        return None;
    }
    if (user_scope && m.uid() != user) || (!user_scope && m.uid() != owner && m.uid() != 0) {
        return None;
    }
    let mut data = Vec::new();
    File::open(fdpath(&node))
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .ok()?;
    let n = node.metadata().ok()?;
    if data.len() as u64 > MAX_BYTES
        || m.len() != n.len()
        || m.mtime() != n.mtime()
        || m.mtime_nsec() != n.mtime_nsec()
        || m.ctime() != n.ctime()
        || m.ctime_nsec() != n.ctime_nsec()
    {
        return None;
    }
    String::from_utf8(data).ok()
}
fn inventory(roots: &[(PathBuf, bool)], user: u32, desktop: &[&str], mut partial: bool) -> String {
    let mut rows = BTreeMap::<OsString, (&str, &str)>::new();
    let mut seen = BTreeSet::new();
    let mut shadowed = 0usize;
    let mut visited = 0usize;
    let mut unavailable = 0usize;
    let mut missing = 0usize;
    let start = Instant::now();
    let mut earlier_unknown = partial;
    'roots: for (path, user_scope) in roots {
        let root = match open_root(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                missing += 1;
                continue;
            }
            Err(_) => {
                unavailable += 1;
                partial = true;
                earlier_unknown = true;
                continue;
            }
        };
        let Ok(meta) = root.metadata() else {
            unavailable += 1;
            partial = true;
            earlier_unknown = true;
            continue;
        };
        if !meta.is_dir()
            || meta.mode() & 0o022 != 0
            || (*user_scope && meta.uid() != user)
            || (!*user_scope && meta.uid() != 0 && meta.uid() != user)
        {
            unavailable += 1;
            partial = true;
            earlier_unknown = true;
            continue;
        }
        let Ok(entries) = fs::read_dir(fdpath(&root)) else {
            unavailable += 1;
            partial = true;
            earlier_unknown = true;
            continue;
        };
        let mut uncertain_here = false;
        for entry in entries {
            if visited >= MAX_ENTRIES || start.elapsed() >= Duration::from_secs(2) {
                partial = true;
                break 'roots;
            }
            visited += 1;
            let Ok(entry) = entry else {
                partial = true;
                uncertain_here = true;
                continue;
            };
            let name = entry.file_name();
            if Path::new(&name).extension().and_then(|s| s.to_str()) != Some("desktop") {
                continue;
            }
            if !seen.insert(name.clone()) {
                shadowed += 1;
                continue;
            }
            let scope = if *user_scope { "user" } else { "system" };
            let state = if earlier_unknown {
                "unknown"
            } else {
                read_entry(&root, &name, meta.uid(), user, *user_scope)
                    .map(|s| rule(&s, desktop))
                    .unwrap_or_else(|| {
                        partial = true;
                        "unknown"
                    })
            };
            rows.insert(name, (scope, state));
        }
        earlier_unknown |= uncertain_here;
    }
    let output = rows
        .iter()
        .map(|(name, (scope, state))| {
            format!(
                "{{\"entry\":\"{}\",\"scope\":\"{scope}\",\"state\":\"{state}\"}}",
                label(name)
            )
        })
        .collect::<Vec<_>>();
    format!("{{\"schema_version\":1,\"kind\":\"desktop_autostart\",\"partial\":{partial},\"operations_supported\":false,\"desktop_context_available\":{},\"roots_requested\":{},\"roots_missing\":{missing},\"roots_unavailable\":{unavailable},\"shadowed_entries\":{shadowed},\"rows\":[{}]}}",!desktop.is_empty(),roots.len(),output.join(","))
}
pub fn observe() -> Option<String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return None;
    }
    let user = uid().ok()?;
    let (roots, partial) = roots(
        std::env::var_os("HOME"),
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("XDG_CONFIG_DIRS"),
    );
    let context = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktop = context
        .split(':')
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
        .take(16)
        .collect::<Vec<_>>();
    Some(inventory(&roots, user, &desktop, partial))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_and_conditions() {
        let s = "[Desktop Entry]\nType=Application\nExec=never-run-private\n";
        assert_eq!(rule(s, &["GNOME"]), "no_known_exclusion");
        assert_eq!(rule(&format!("{s}Hidden=true\n"), &[]), "hidden");
        assert_eq!(
            rule(&format!("{s}OnlyShowIn=KDE;\n"), &["GNOME"]),
            "desktop_excluded"
        );
        assert_eq!(
            rule(&format!("{s}NotShowIn=GNOME;\n"), &["GNOME"]),
            "desktop_excluded"
        );
        assert_eq!(
            rule(&format!("{s}TryExec=/private/path\n"), &["GNOME"]),
            "conditional"
        );
        assert_eq!(rule(&format!("{s}OnlyShowIn=GNOME;\n"), &[]), "conditional");
        assert_eq!(
            rule(&format!("{s}Hidden=true\nHidden=false\n"), &[]),
            "unknown"
        );
        assert_eq!(
            rule(&format!("{s}X-GNOME-Autostart-enabled=false\n"), &[]),
            "conditional"
        );
    }
    #[test]
    fn root_order_and_defaults() {
        let (r, p) = roots(
            Some("/home/demo".into()),
            Some("relative".into()),
            Some("/opt/config:/etc/xdg:/opt/config".into()),
        );
        assert!(!p);
        assert_eq!(
            r,
            vec![
                ("/home/demo/.config/autostart".into(), true),
                ("/opt/config/autostart".into(), false),
                ("/etc/xdg/autostart".into(), false)
            ]
        );
    }
}
