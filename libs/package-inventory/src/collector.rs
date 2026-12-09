// SPDX-License-Identifier: MIT
//! Fixed local, read-only package queries. No caller-selected commands or database paths.
use crate::{flatpak, os_id, pacman_rows, rpm_rows, snap, Entry, MAX_QUERY_BYTES};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

const OUTPUT_LIMIT: u64 = MAX_QUERY_BYTES as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    FlatpakUser,
    FlatpakSystem,
    Snap,
    Rpm,
    Pacman,
}

impl Source {
    pub const ALL: [Self; 5] = [
        Self::FlatpakUser,
        Self::FlatpakSystem,
        Self::Snap,
        Self::Rpm,
        Self::Pacman,
    ];
    pub fn source(self) -> &'static str {
        match self {
            Self::FlatpakUser | Self::FlatpakSystem => "flatpak",
            Self::Snap => "snap",
            Self::Rpm => "rpm",
            Self::Pacman => "pacman",
        }
    }
    pub fn scope(self) -> &'static str {
        if self == Self::FlatpakUser {
            "user"
        } else {
            "system"
        }
    }
}

/// Collect a fixed scope with the existing native gates. No query can grant
/// transaction authority. An unavailable source is never an observed zero.
pub fn observe(source: Source) -> Result<Vec<Entry>, State> {
    if !unprivileged() {
        return Err(State::Unavailable);
    }
    match source {
        Source::FlatpakUser | Source::FlatpakSystem => {
            let scope = source.scope();
            let home = std::env::var("HOME").ok();
            let flag = if scope == "user" {
                "--user"
            } else {
                "--system"
            };
            if scope == "user" && home.is_none() {
                return Err(State::Unavailable);
            }
            run(
                "/usr/bin/flatpak",
                &[
                    "list",
                    flag,
                    "--app",
                    "--columns=application:f,arch:f,branch:f,version:f",
                ],
                home.as_deref(),
            )
            .and_then(|s| flatpak(&s, scope).map_err(|_| State::Unavailable))
        }
        Source::Snap => run(
            "/usr/bin/snap",
            &["list", "--color=never", "--unicode=never"],
            None,
        )
        .and_then(|s| snap(&s).map_err(|_| State::Unavailable)),
        Source::Rpm | Source::Pacman => native_query(source.source(), native_os().as_deref()),
    }
}

/// Observe only the fixed host dpkg status database, without invoking dpkg/APT.
/// This is not a complete inventory or a transaction-consistent snapshot.
/// Keep Source::ALL unchanged for existing five-scope schema-v1 consumers.
pub fn observe_dpkg() -> Result<Vec<crate::dpkg::DpkgPackage>, State> {
    use crate::dpkg::{parse_status, MAX_STATUS_BYTES};
    use std::fs::{self, File};
    use std::os::unix::fs::MetadataExt;

    if !unprivileged() {
        return Err(State::Unavailable);
    }
    for path in ["/", "/var", "/var/lib"] {
        if !safe_db_object(path, true) {
            return Err(State::Unavailable);
        }
    }
    let dir = "/var/lib/dpkg";
    let path = "/var/lib/dpkg/status";
    let missing = |err: std::io::Error| {
        if err.kind() == std::io::ErrorKind::NotFound && !Path::new("/usr/bin/dpkg").is_file() {
            State::NotInstalled
        } else {
            State::Unavailable
        }
    };
    let dir_meta = fs::symlink_metadata(dir).map_err(missing)?;
    if !dir_meta.is_dir() || dir_meta.uid() != 0 || dir_meta.mode() & 0o022 != 0 {
        return Err(State::Unavailable);
    }
    let acceptable = |m: &fs::Metadata| {
        m.is_file()
            && m.uid() == 0
            && m.mode() & 0o022 == 0
            && m.len() > 0
            && m.len() <= MAX_STATUS_BYTES as u64
    };
    let same = |a: &fs::Metadata, b: &fs::Metadata| {
        a.dev() == b.dev()
            && a.ino() == b.ino()
            && a.len() == b.len()
            && a.mode() == b.mode()
            && a.uid() == b.uid()
            && a.mtime() == b.mtime()
            && a.mtime_nsec() == b.mtime_nsec()
            && a.ctime() == b.ctime()
            && a.ctime_nsec() == b.ctime_nsec()
    };
    let first = fs::symlink_metadata(path).map_err(missing)?;
    if !acceptable(&first) {
        return Err(State::Unavailable);
    }
    // Only root-controlled fixed ancestors are accepted. No supplied paths.
    // Recheck the opened descriptor and pathname before accepting bytes.
    let mut file = File::open(path).map_err(|_| State::Unavailable)?;
    let opened = file.metadata().map_err(|_| State::Unavailable)?;
    if !acceptable(&opened) || !same(&first, &opened) {
        return Err(State::Unavailable);
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_STATUS_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| State::Unavailable)?;
    let after = file.metadata().map_err(|_| State::Unavailable)?;
    let current = fs::symlink_metadata(path).map_err(|_| State::Unavailable)?;
    if bytes.len() as u64 != opened.len()
        || !same(&opened, &after)
        || !acceptable(&current)
        || !same(&opened, &current)
        || !bytes.ends_with(b"\n")
    {
        return Err(State::Unavailable);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| State::Unavailable)?;
    parse_status(text).map_err(|_| State::Unavailable)
}

fn native_os() -> Option<String> {
    let mut raw = String::new();
    std::fs::File::open("/etc/os-release")
        .ok()?
        .take(16385)
        .read_to_string(&mut raw)
        .ok()?;
    if raw.len() > 16384 {
        return None;
    }
    os_id(&raw).map(str::to_owned)
}

fn unprivileged() -> bool {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return false;
    };
    let mut uid = status.lines().filter_map(|s| s.strip_prefix("Uid:"));
    let Some(line) = uid.next() else {
        return false;
    };
    let fields: Vec<_> = line.split_whitespace().collect();
    uid.next().is_none()
        && fields.len() == 4
        && fields
            .iter()
            .all(|v| v.parse::<u32>().is_ok_and(|n| n != 0))
        && fields.iter().all(|v| *v == fields[0])
}

fn safe_db_object(path: &str, directory: bool) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return false;
    };
    !m.file_type().is_symlink()
        && m.uid() == 0
        && m.mode() & 0o022 == 0
        && if directory {
            m.is_dir()
        } else {
            m.is_file() && m.len() > 0
        }
}

fn native_query(source: &str, distro: Option<&str>) -> Result<Vec<Entry>, State> {
    let (tool, applicable) = match source {
        "rpm" => ("/usr/bin/rpm", distro == Some("fedora")),
        "pacman" => ("/usr/bin/pacman", distro == Some("arch")),
        _ => return Err(State::Unavailable),
    };
    if !Path::new(tool).is_file() {
        return Err(State::NotInstalled);
    }
    if !applicable || !unprivileged() {
        return Err(State::Unavailable);
    }
    match source {
        "rpm"
            if safe_db_object("/usr/lib/sysimage/rpm", true)
                && safe_db_object("/usr/lib/sysimage/rpm/rpmdb.sqlite", false) =>
        {
            run_strict(
                tool,
                &[
                    "--noplugins",
                    "--dbpath",
                    "/usr/lib/sysimage/rpm",
                    "-qa",
                    "--qf",
                    "%{NAME}\\t%{ARCH}\\t%{EPOCHNUM}\\t%{VERSION}\\t%{RELEASE}\\n",
                ],
                Some("/"),
            )
            .and_then(|s| rpm_rows(&s).map_err(|_| State::Unavailable))
        }
        "pacman"
            if safe_db_object("/var/lib/pacman", true)
                && safe_db_object("/var/lib/pacman/local", true) =>
        {
            run_strict(
                tool,
                &["--config", "/dev/null", "--dbpath", "/var/lib/pacman", "-Q"],
                None,
            )
            .and_then(|s| pacman_rows(&s).map_err(|_| State::Unavailable))
        }
        _ => Err(State::Unavailable),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Observed,
    Unavailable,
    NotInstalled,
}
impl State {
    pub fn text(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Unavailable => "unavailable",
            Self::NotInstalled => "not_installed",
        }
    }
}

// Native RPM/Pacman queries must not treat a successful exit with diagnostics
// as a complete observation. Legacy Flatpak/Snap behavior remains unchanged.
fn run(path: &str, args: &[&str], home: Option<&str>) -> Result<String, State> {
    run_query(path, args, home, false)
}

fn run_strict(path: &str, args: &[&str], home: Option<&str>) -> Result<String, State> {
    run_query(path, args, home, true)
}

fn bounded_output(mut reader: impl Read) -> Result<Vec<u8>, State> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(OUTPUT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| State::Unavailable)?;
    if bytes.len() as u64 > OUTPUT_LIMIT {
        return Err(State::Unavailable);
    }
    Ok(bytes)
}

fn run_query(path: &str, args: &[&str], home: Option<&str>, strict: bool) -> Result<String, State> {
    if !Path::new(path).is_file() {
        return Err(State::NotInstalled);
    }
    let mut command = Command::new("/usr/bin/timeout");
    command
        .args(["--kill-after=1s", "5s", path])
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(if strict {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    if let Some(home) = home {
        if !Path::new(home).is_absolute() {
            return Err(State::Unavailable);
        }
        command.env("HOME", home);
    }
    let mut child = command.spawn().map_err(|_| State::Unavailable)?;
    let stdout = child.stdout.take().ok_or(State::Unavailable)?;
    let stderr = child.stderr.take();
    // Drain both bounded pipes concurrently, then reap the timeout wrapper.
    // Never emit raw diagnostics, which may contain local filesystem details.
    let (out, err, status) = std::thread::scope(|scope| {
        let diagnostics = scope.spawn(move || match stderr {
            Some(stream) => bounded_output(stream),
            None => Ok(Vec::new()),
        });
        let out = bounded_output(stdout);
        let status = child.wait().map_err(|_| State::Unavailable);
        let err = diagnostics
            .join()
            .map_err(|_| State::Unavailable)
            .and_then(|r| r);
        (out, err, status)
    });
    if !status?.success() || (strict && !err?.is_empty()) {
        return Err(State::Unavailable);
    }
    String::from_utf8(out?).map_err(|_| State::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "explicit owner-local read-only observation"]
    fn live_scope_counts() {
        assert!(unprivileged(), "nonroot observation required");
        for source in Source::ALL {
            let (state, count) = match observe(source) {
                Ok(rows) => {
                    assert!(rows
                        .iter()
                        .all(|r| r.source == source.source() && r.scope == source.scope()));
                    (State::Observed, rows.len().to_string())
                }
                Err(state) => (state, "null".to_owned()),
            };
            println!(
                "SCOPE {} {} {} {}",
                source.source(),
                source.scope(),
                state.text(),
                count
            );
        }
    }

    #[test]
    #[ignore = "explicit owner-local read-only observation"]
    fn live_dpkg_count() {
        assert!(unprivileged());
        let rows = observe_dpkg().expect("fixed host dpkg inventory unavailable");
        println!("DPKG_OBSERVED_COUNT {}", rows.len());
    }

    #[test]
    fn fixed_scopes_are_unique() {
        let scopes = Source::ALL.map(|s| (s.source(), s.scope()));
        assert_eq!(
            scopes,
            [
                ("flatpak", "user"),
                ("flatpak", "system"),
                ("snap", "system"),
                ("rpm", "system"),
                ("pacman", "system")
            ]
        );
    }

    #[test]
    fn foreign_native_queries_refuse() {
        assert!(native_query("rpm", Some("zorin")).is_err());
        assert!(native_query("pacman", Some("zorin")).is_err());
        assert!(native_query("rpm", None).is_err());
        assert!(native_query("pacman", None).is_err());
    }
    #[test]
    fn strict_queries_refuse_diagnostics_and_failed_status() {
        // Fixed synthetic test commands; no shell or arbitrary argument
        // execution is exposed through the public catalog interface.
        assert_eq!(
            run_strict("/usr/bin/printf", &["sample 1-1\n"], None)
                .ok()
                .as_deref(),
            Some("sample 1-1\n")
        );
        assert!(run_strict(
            "/usr/bin/sh",
            &[
                "-c",
                "printf 'sample 1-1\\n'; printf 'partial database\\n' >&2"
            ],
            None
        )
        .is_err());
        assert!(run_strict(
            "/usr/bin/sh",
            &["-c", "printf 'sample 1-1\\n'; exit 1"],
            None
        )
        .is_err());
        assert_eq!(
            run_strict("/usr/bin/true", &[], None).ok().as_deref(),
            Some("")
        );
        assert!(run_strict("/usr/bin/false", &[], None).is_err());
    }

    #[test]
    fn strict_query_capture_has_an_exact_byte_limit() {
        assert_eq!(
            bounded_output(std::io::repeat(b'x').take(OUTPUT_LIMIT))
                .ok()
                .map(|v| v.len()),
            Some(OUTPUT_LIMIT as usize)
        );
        assert!(bounded_output(std::io::repeat(b'x').take(OUTPUT_LIMIT + 1)).is_err());
    }
}
