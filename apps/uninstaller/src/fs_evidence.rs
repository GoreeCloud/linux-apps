// SPDX-License-Identifier: MIT
//! Metadata-only observation of fixed system paths. Never open file contents.
use crate::{json_string, resolve, Package};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::process::{Command, Stdio};

const MAX_PROBES: usize = 2048;
const MAX_OWNERS: usize = 64;
const MAX_OUTPUT: u64 = 2 * 1024 * 1024;

fn in_scope(path: &str) -> bool {
    [
        "/usr/bin",
        "/usr/sbin",
        "/usr/lib",
        "/usr/libexec",
        "/usr/share",
        "/etc",
    ]
    .iter()
    .any(|root| {
        path == *root
            || path
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('/'))
    }) && !path[1..]
        .split('/')
        .any(|p| p.is_empty() || p == "." || p == "..")
        && path.len() <= 4096
        && !path.chars().any(char::is_control)
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn open_metadata(root: &File, path: &str) -> io::Result<File> {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::raw::c_long;
    #[repr(C)]
    struct OpenHow {
        flags: u64,
        mode: u64,
        resolve: u64,
    }
    unsafe extern "C" {
        fn syscall(number: c_long, ...) -> c_long;
    }
    let path =
        CString::new(path.trim_start_matches('/')).map_err(|_| io::Error::from_raw_os_error(22))?;
    // Linux openat2 ABI; O_PATH | O_NOFOLLOW | O_CLOEXEC; NO_XDEV |
    // NO_MAGICLINKS | NO_SYMLINKS | BENEATH. No fallback to path-following APIs.
    let how = OpenHow {
        flags: 0o10000000 | 0o400000 | 0o2000000,
        mode: 0,
        resolve: 1 | 2 | 4 | 8,
    };
    // SAFETY: valid NUL-terminated path, live root fd, correctly laid-out ABI struct.
    let fd = unsafe {
        syscall(
            437,
            root.as_raw_fd(),
            path.as_ptr(),
            &how as *const OpenHow,
            std::mem::size_of::<OpenHow>(),
        )
    };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: successful syscall returned a new owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd as i32) })
    }
}
#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn open_metadata(_: &File, _: &str) -> io::Result<File> {
    Err(io::Error::from_raw_os_error(38))
}

#[derive(Debug)]
struct Observation {
    state: &'static str,
    kind: &'static str,
    metadata: Option<std::fs::Metadata>,
}
impl Observation {
    fn state(state: &'static str) -> Self {
        Self {
            state,
            kind: "unknown",
            metadata: None,
        }
    }
    fn json(&self, owners: Option<&BTreeSet<String>>) -> String {
        let m = self.metadata.as_ref();
        let number = |v: Option<u64>| v.map_or("null".into(), |v| v.to_string());
        let string_number =
            |v: Option<u64>| v.map_or("null".into(), |v| json_string(&v.to_string()));
        let shared = self.kind == "directory"
            || m.is_some_and(|m| m.nlink() > 1 && self.kind == "regular")
            || owners.is_some_and(|o| o.len() > 1);
        let owner_json = owners
            .map(|o| {
                format!(
                    "[{}]",
                    o.iter()
                        .map(|id| json_string(id))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .unwrap_or_else(|| "null".into());
        format!("{{\"state\":{},\"file_type\":{},\"device\":{},\"inode\":{},\"uid\":{},\"hardlinks\":{},\"logical_bytes\":{},\"allocated_bytes\":{},\"recorded_owner_ids\":{},\"shared_or_directory\":{},\"cleanup_allowed\":false}}",
            json_string(self.state),json_string(self.kind),string_number(m.map(MetadataExt::dev)),string_number(m.map(MetadataExt::ino)),number(m.map(|m|u64::from(m.uid()))),number(m.map(MetadataExt::nlink)),
            number(m.filter(|_|self.kind=="regular").map(MetadataExt::size)),number(m.filter(|_|self.kind=="regular").and_then(|m|m.blocks().checked_mul(512))),owner_json,shared)
    }
}

fn observe(root: &File, path: &str) -> Observation {
    if !in_scope(path) {
        return Observation::state("outside_scope");
    }
    match open_metadata(root, path).and_then(|f| f.metadata()) {
        Ok(m) => {
            let kind = if m.is_file() {
                "regular"
            } else if m.is_dir() {
                "directory"
            } else if m.file_type().is_symlink() {
                "symlink"
            } else {
                "special"
            };
            Observation {
                state: "observed",
                kind,
                metadata: Some(m),
            }
        }
        Err(e) => Observation::state(match e.raw_os_error() {
            Some(2) => "not_found",
            Some(18 | 40) => "boundary_refused",
            Some(38 | 22) => "unsupported",
            _ => "unavailable",
        }),
    }
}

fn owner_records(
    raw: &str,
    paths: &BTreeSet<&str>,
    packages: &[Package],
) -> BTreeMap<String, BTreeSet<String>> {
    let mut result = BTreeMap::<String, BTreeSet<String>>::new();
    let mut uncertain = BTreeSet::new();
    for line in raw.lines() {
        let Some((names, path)) = line.split_once(": ") else {
            continue;
        };
        if !paths.contains(path) {
            continue;
        }
        match names
            .split(", ")
            .map(|n| resolve(packages, n).map(Package::id))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(ids) => result.entry(path.into()).or_default().extend(ids),
            Err(_) => {
                uncertain.insert(path);
            }
        }
    }
    result.retain(|p, _| !uncertain.contains(p.as_str()));
    result
}

fn query_owners(
    paths: &BTreeSet<&str>,
    packages: &[Package],
) -> BTreeMap<String, BTreeSet<String>> {
    if paths.is_empty() {
        return BTreeMap::new();
    }
    let output = (|| -> Option<String> {
        let mut child = Command::new("/usr/bin/timeout")
            .args([
                "--kill-after=1s",
                "6s",
                "/usr/bin/dpkg-query",
                "--admindir=/var/lib/dpkg",
                "--no-pager",
                "--search",
                "--",
            ])
            .args(paths)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut bytes = Vec::new();
        let read = child
            .stdout
            .take()?
            .take(MAX_OUTPUT + 1)
            .read_to_end(&mut bytes);
        let status = child.wait().ok()?;
        if read.is_err() || !status.success() || bytes.len() as u64 > MAX_OUTPUT {
            return None;
        }
        String::from_utf8(bytes).ok()
    })();
    output
        .map(|s| owner_records(&s, paths, packages))
        .unwrap_or_default()
}

pub(crate) fn inspect(paths: &[&str], packages: &[Package]) -> Result<Vec<(String, bool)>, String> {
    let root = File::open("/").map_err(|_| "root descriptor unavailable")?;
    let observations: Vec<_> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i < MAX_PROBES {
                observe(&root, p)
            } else {
                Observation::state("limit_reached")
            }
        })
        .collect();
    let eligible: BTreeSet<_> = paths
        .iter()
        .zip(&observations)
        .filter(|(p, o)| {
            o.state == "observed"
                && p.len() <= 512
                && !p.contains(['*', '?', '[', ']', '\\'])
                && matches!(o.kind, "regular" | "directory")
        })
        .map(|(p, _)| *p)
        .take(MAX_OWNERS)
        .collect();
    let ownership = query_owners(&eligible, packages);
    Ok(paths
        .iter()
        .zip(observations)
        .map(|(p, o)| (o.json(ownership.get(*p)), o.state == "observed"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_refuses_private_paths_and_traversal() {
        for p in [
            "/home/user/.config",
            "/usr/local/bin/a",
            "/usr/share/../home",
            "/etc//x",
            "/etc/../root",
            "/var/lib/a",
            "/usr/share2/a",
        ] {
            assert!(!in_scope(p), "{p}");
        }
        assert!(in_scope("/usr/share/doc/demo"));
        assert!(in_scope("/etc/demo.conf"));
    }
    #[test]
    fn no_follow_and_missing_are_distinct() {
        let dir =
            std::env::temp_dir().join(format!("gc-uninstaller-metadata-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("file"), b"test").unwrap();
        std::os::unix::fs::symlink("file", dir.join("link")).unwrap();
        std::os::unix::fs::symlink("/", dir.join("escape")).unwrap();
        let root = File::open(&dir).unwrap();
        let regular = open_metadata(&root, "file");
        if regular.as_ref().err().and_then(io::Error::raw_os_error) == Some(38) {
            std::fs::remove_dir_all(&dir).unwrap();
            return;
        }
        assert!(regular.unwrap().metadata().unwrap().is_file());
        assert!(open_metadata(&root, "link")
            .unwrap()
            .metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(open_metadata(&root, "escape/etc/passwd").is_err());
        assert!(open_metadata(&root, "../outside").is_err());
        assert_eq!(
            open_metadata(&root, "missing").unwrap_err().raw_os_error(),
            Some(2)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn ownership_records_are_exact_and_unknown_is_not_exclusive() {
        let p=crate::parse_status("Package: demo\nArchitecture: amd64\nVersion: 1\nStatus: install ok installed\n\nPackage: other\nArchitecture: amd64\nVersion: 1\nStatus: install ok installed\n").unwrap();
        let paths = BTreeSet::from(["/usr/bin/demo", "/usr/share/doc", "/usr/bin/bad"]);
        let o=owner_records("demo:amd64: /usr/bin/demo\ndemo, other: /usr/share/doc\ndemo, unknown: /usr/bin/bad\nother: /usr/bin/demo-extra\n",&paths,&p);
        assert_eq!(o["/usr/bin/demo"].len(), 1);
        assert_eq!(o["/usr/share/doc"].len(), 2);
        assert!(!o.contains_key("/usr/bin/bad"));
    }
}
