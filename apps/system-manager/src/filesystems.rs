//! Bounded, read-only capacity observations of root and owned HOME.
//! Mount paths and IDs are internal only. Never enumerate or probe remote mounts.
use crate::{bounded_read, capacity, scan};
use std::fs::File;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
struct Mount {
    id: u64,
    path: PathBuf,
    kind: String,
}

fn decode_path(s: &str) -> Option<PathBuf> {
    let mut out = Vec::new();
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        if b[i] == b'\\' {
            let esc = b.get(i + 1..i + 4)?;
            out.push(match esc {
                b"040" => b' ',
                b"011" => b'\t',
                b"012" => b'\n',
                b"134" => b'\\',
                _ => return None,
            });
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    let p = PathBuf::from(String::from_utf8(out).ok()?);
    p.is_absolute().then_some(p)
}

fn mounts(text: &str) -> Option<Vec<Mount>> {
    let mut result = Vec::new();
    for line in text.lines() {
        if result.len() >= 4096 {
            return None;
        }
        let (left, right) = line.split_once(" - ")?;
        let f: Vec<_> = left.split_whitespace().take(6).collect();
        if f.len() != 6 {
            return None;
        }
        let id = f[0].parse().ok()?;
        if result.iter().any(|m: &Mount| m.id == id) {
            return None;
        }
        let path = decode_path(f[4])?;
        let kind = right.split_whitespace().next()?.to_owned();
        if kind.len() > 64
            || !kind
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return None;
        }
        result.push(Mount { id, path, kind });
    }
    (!result.is_empty()).then_some(result)
}

fn local(kind: &str) -> bool {
    matches!(
        kind,
        "ext2"
            | "ext3"
            | "ext4"
            | "xfs"
            | "btrfs"
            | "f2fs"
            | "vfat"
            | "exfat"
            | "ntfs3"
            | "jfs"
            | "nilfs2"
            | "zfs"
    )
}

// Conservative preflight: every ancestor mount must be known local.
// Stacked mounts or an unsupported root fail closed.
fn safe_path(path: &Path, table: &[Mount]) -> bool {
    let mut root_seen = false;
    let mut seen = std::collections::HashSet::new();
    for m in table.iter().filter(|m| path.starts_with(&m.path)) {
        if !local(&m.kind) || !seen.insert(&m.path) {
            return false;
        }
        if m.path == Path::new("/") {
            root_seen = true;
        }
    }
    root_seen
}

fn read_mount(file: &File, table: &[Mount]) -> Option<(u64, &'static str)> {
    let id = scan::mount_id(file).ok()?;
    let m = table.iter().find(|m| m.id == id)?;
    // Return static allowlisted strings, never raw driver text.
    let kind = match m.kind.as_str() {
        "ext2" => "ext2",
        "ext3" => "ext3",
        "ext4" => "ext4",
        "xfs" => "xfs",
        "btrfs" => "btrfs",
        "f2fs" => "f2fs",
        "vfat" => "vfat",
        "exfat" => "exfat",
        "ntfs3" => "ntfs3",
        "jfs" => "jfs",
        "nilfs2" => "nilfs2",
        "zfs" => "zfs",
        _ => return None,
    };
    Some((id, kind))
}

fn row(scope: &str, state: &str, kind: Option<&str>, value: Option<capacity::Capacity>) -> String {
    let kind = kind
        .map(|k| format!("\"{k}\""))
        .unwrap_or_else(|| "null".into());
    let value = value.map(|v| v.json()).unwrap_or_else(|| "null".into());
    format!("{{\"scope\":\"{scope}\",\"state\":\"{state}\",\"filesystem_type\":{kind},\"capacity\":{value}}}")
}

fn observe_rows(table: &[Mount], uid: u32) -> Vec<String> {
    let mut rows = Vec::new();
    let mut root_id = None;
    let root = Path::new("/");
    if safe_path(root, table) {
        if let Ok(f) = scan::open_node(root, true) {
            if let Some((id, kind)) = read_mount(&f, table) {
                root_id = Some(id);
                let value = capacity::for_fd(&f);
                rows.push(row(
                    "root",
                    if value.is_some() {
                        "measured"
                    } else {
                        "unavailable"
                    },
                    Some(kind),
                    value,
                ));
            }
        }
    }
    if rows.is_empty() {
        rows.push(row("root", "unsupported_or_unavailable", None, None));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(home) = home.filter(|p| {
        p.is_absolute()
            && p != root
            && p.as_os_str().len() <= 4096
            && p.components().all(|c| {
                matches!(
                    c,
                    std::path::Component::RootDir | std::path::Component::Normal(_)
                )
            })
            && safe_path(p, table)
    }) {
        if let Ok(f) = scan::open_root(&home) {
            if f.metadata().ok().is_some_and(|m| m.uid() == uid) {
                if let Some((id, kind)) = read_mount(&f, table) {
                    if Some(id) == root_id {
                        rows.push(row("home", "same_mount_as_root", Some(kind), None));
                    } else {
                        let value = capacity::for_fd(&f);
                        rows.push(row(
                            "home",
                            if value.is_some() {
                                "measured"
                            } else {
                                "unavailable"
                            },
                            Some(kind),
                            value,
                        ));
                    }
                }
            }
        }
    }
    if rows.len() == 1 {
        rows.push(row("home", "unsupported_or_unavailable", None, None));
    }
    rows
}

pub(crate) fn observe() -> String {
    let result = scan::uid().ok().zip(
        bounded_read("/proc/self/mountinfo")
            .ok()
            .and_then(|s| mounts(&s)),
    );
    let rows = if let Some((uid, table)) = result {
        observe_rows(&table, uid)
    } else {
        vec![
            row("root", "unsupported_or_unavailable", None, None),
            row("home", "unsupported_or_unavailable", None, None),
        ]
    };
    format!(
        "{{\"scope\":\"root_and_owned_home\",\"rows\":[{}]}}",
        rows.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mount_filter_and_escaping() {
        let t=mounts("1 0 8:1 / / rw - ext4 /dev/a rw\n2 1 0:2 / /home/remote rw - nfs server rw\n3 1 8:2 / /home/local\\040folder rw - xfs /dev/b rw\n").unwrap();
        assert!(safe_path(Path::new("/home/local folder/child"), &t));
        assert!(!safe_path(Path::new("/home/remote/child"), &t));
        assert!(safe_path(Path::new("/home/remote-other"), &t));
        assert_eq!(t[2].path, Path::new("/home/local folder"));
        assert!(
            mounts("1 0 8:1 / / rw - ext4 /dev/a rw\n1 0 8:1 / / rw - ext4 /dev/a rw").is_none()
        );
        assert!(decode_path("/bad\\777").is_none());
        assert!(!local("autofs") && !local("fuse.sshfs") && !local("overlay"));
    }
    #[test]
    fn stacked_or_missing_root_is_rejected() {
        let t = mounts("1 0 8:1 / / rw - ext4 /dev/a rw\n2 1 8:2 / / rw - xfs /dev/b rw").unwrap();
        assert!(!safe_path(Path::new("/home"), &t));
        let t = mounts("2 1 8:2 / /home rw - xfs /dev/b rw").unwrap();
        assert!(!safe_path(Path::new("/home"), &t));
        assert_eq!(row("home","same_mount_as_root",Some("ext4"),None),"{\"scope\":\"home\",\"state\":\"same_mount_as_root\",\"filesystem_type\":\"ext4\",\"capacity\":null}");
    }
}
