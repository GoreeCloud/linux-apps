// SPDX-License-Identifier: MIT
//! Read-only multi-manager catalog. Non-dpkg sources never authorize removal.
use crate::{inventory, json_string, Package};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

const OUTPUT_LIMIT: u64 = 2 * 1024 * 1024;
const ROW_LIMIT: usize = 20_000;

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    id: String,
    name: String,
    arch: String,
    version: String,
    source: &'static str,
    scope: &'static str,
    revision: String,
}

impl Entry {
    fn json(&self) -> String {
        format!(
            "{{\"id\":{},\"name\":{},\"architecture\":{},\"version\":{},\"source\":{},\"scope\":{},\"revision\":{},\"installed_kib\":null,\"held\":null,\"protected_or_uncertain\":true,\"preview_supported\":false}}",
            json_string(&self.id), json_string(&self.name), json_string(&self.arch),
            json_string(&self.version), json_string(self.source), json_string(self.scope),
            json_string(&self.revision)
        )
    }
}

fn token(s: &str, limit: usize) -> bool {
    !s.is_empty()
        && s.len() <= limit
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

fn metadata(s: &str) -> bool {
    s.len() <= 512 && !s.chars().any(char::is_control)
}

fn unique(entries: Vec<Entry>) -> Result<Vec<Entry>, &'static str> {
    let mut seen = BTreeSet::new();
    if entries.len() > ROW_LIMIT || entries.iter().any(|e| !seen.insert(&e.id)) {
        return Err("duplicate or excessive catalog rows");
    }
    Ok(entries)
}

fn flatpak(output: &str, scope: &'static str) -> Result<Vec<Entry>, &'static str> {
    let mut rows = Vec::new();
    for line in output.lines().filter(|l| !l.is_empty()) {
        let parts: Vec<_> = line.split('\t').collect();
        let [name, arch, branch, version] = parts.as_slice() else {
            return Err("invalid flatpak columns");
        };
        if !token(name, 255)
            || !name.contains('.')
            || !token(arch, 64)
            || !token(branch, 128)
            || !metadata(version)
        {
            return Err("invalid flatpak identity or version");
        }
        rows.push(Entry {
            id: format!("flatpak:{scope}:{name}:{arch}:{branch}"),
            name: (*name).into(),
            arch: (*arch).into(),
            version: if version.is_empty() {
                "Unknown".into()
            } else {
                (*version).into()
            },
            source: "flatpak",
            scope,
            revision: (*branch).into(),
        });
    }
    unique(rows)
}

fn snap(output: &str) -> Result<Vec<Entry>, &'static str> {
    let mut lines = output.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else {
        return Err("missing snap header");
    };
    if header.split_whitespace().collect::<Vec<_>>()
        != ["Name", "Version", "Rev", "Tracking", "Publisher", "Notes"]
    {
        return Err("unrecognized snap header");
    }
    let mut rows = Vec::new();
    for line in lines {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [name, version, rev, _, _, _] = fields.as_slice() else {
            return Err("invalid snap columns");
        };
        if !token(name, 255) || !metadata(version) || !token(rev, 64) {
            return Err("invalid snap identity or version");
        }
        rows.push(Entry {
            id: format!("snap:system:{name}:{rev}"),
            name: (*name).into(),
            arch: "Unknown".into(),
            version: (*version).into(),
            source: "snap",
            scope: "system",
            revision: (*rev).into(),
        });
    }
    unique(rows)
}

// Fixed native-distribution candidates. Do not query foreign tool databases,
// user-selected roots, or a privileged process. Unsupported layouts fail closed.
fn os_id(raw: &str) -> Option<&str> {
    let mut result = None;
    for line in raw.lines() {
        if let Some(value) = line.strip_prefix("ID=") {
            if result.is_some() {
                return None;
            }
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                .unwrap_or(value);
            if !token(value, 64) {
                return None;
            }
            result = Some(value);
        }
    }
    result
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

fn version_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+~-^".contains(&b))
}

fn rpm_rows(output: &str) -> Result<Vec<Entry>, &'static str> {
    let mut rows = Vec::new();
    for line in output.lines() {
        let parts: Vec<_> = line.split('\t').collect();
        let [name, arch, epoch, version, release] = parts.as_slice() else {
            return Err("invalid RPM columns");
        };
        let epoch_num = epoch.parse::<u32>().map_err(|_| "invalid RPM epoch")?;
        if !token(name, 255)
            || !(token(arch, 64) || (*name == "gpg-pubkey" && *arch == "(none)"))
            || epoch_num.to_string() != *epoch
            || !version_token(version)
            || !version_token(release)
        {
            return Err("invalid RPM identity");
        }
        let arch = if *arch == "(none)" { "Unknown" } else { *arch };
        rows.push(Entry {
            id: format!("rpm:system:{name}:{arch}:{epoch}:{version}:{release}"),
            name: (*name).into(),
            arch: arch.into(),
            version: format!("{epoch}:{version}-{release}"),
            source: "rpm",
            scope: "system",
            revision: format!("{epoch}:{version}-{release}"),
        });
        if rows.len() > ROW_LIMIT {
            return Err("excessive RPM rows");
        }
    }
    unique(rows)
}

fn pacman_rows(output: &str) -> Result<Vec<Entry>, &'static str> {
    let mut rows = Vec::new();
    for line in output.lines() {
        let Some((name, version)) = line.split_once(' ') else {
            return Err("invalid Pacman columns");
        };
        let (epoch_ok, release) = match version.split_once(':') {
            Some((e, v)) => (e.parse::<u32>().is_ok_and(|n| n.to_string() == e), v),
            None => (true, version),
        };
        let valid_version = release.rsplit_once('-').is_some_and(|(pkgver, pkgrel)| {
            version_token(pkgver)
                && !pkgver.contains('-')
                && !pkgrel.is_empty()
                && pkgrel
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        });
        if !token(name, 255) || !epoch_ok || !valid_version || version.len() > 255 {
            return Err("invalid Pacman identity");
        }
        rows.push(Entry {
            id: format!("pacman:system:{name}"),
            name: name.into(),
            arch: "Unknown".into(),
            version: version.into(),
            source: "pacman",
            scope: "system",
            revision: version.into(),
        });
        if rows.len() > ROW_LIMIT {
            return Err("excessive Pacman rows");
        }
    }
    unique(rows)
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

#[derive(Clone, Copy)]
enum State {
    Observed,
    Unavailable,
    NotInstalled,
}
impl State {
    fn text(self) -> &'static str {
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

fn source_status(source: &str, scope: &str, state: State, count: usize) -> String {
    let count = if matches!(state, State::Observed) {
        count.to_string()
    } else {
        "null".into()
    };
    format!(
        "{{\"source\":{},\"scope\":{},\"state\":{},\"count\":{}}}",
        json_string(source),
        json_string(scope),
        json_string(state.text()),
        count
    )
}

fn append(
    source: &str,
    scope: &str,
    result: Result<Vec<Entry>, State>,
    rows: &mut Vec<String>,
    statuses: &mut Vec<String>,
) {
    match result {
        Ok(entries) => {
            statuses.push(source_status(source, scope, State::Observed, entries.len()));
            rows.extend(entries.iter().map(Entry::json));
        }
        Err(state) => statuses.push(source_status(source, scope, state, 0)),
    }
}

pub fn catalog() -> String {
    let mut rows = Vec::new();
    let mut statuses = Vec::new();
    match inventory() {
        Ok(items) => {
            statuses.push(source_status(
                "dpkg",
                "system",
                State::Observed,
                items.len(),
            ));
            rows.extend(items.iter().map(Package::json));
        }
        Err(_) => {
            let state = if Path::new("/var/lib/dpkg/status").exists() {
                State::Unavailable
            } else {
                State::NotInstalled
            };
            statuses.push(source_status("dpkg", "system", state, 0));
        }
    }
    let home = std::env::var("HOME").ok();
    for scope in ["user", "system"] {
        let flag = if scope == "user" {
            "--user"
        } else {
            "--system"
        };
        let result = if scope == "user" && home.is_none() {
            Err(State::Unavailable)
        } else {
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
        };
        append("flatpak", scope, result, &mut rows, &mut statuses);
    }
    append(
        "snap",
        "system",
        run(
            "/usr/bin/snap",
            &["list", "--color=never", "--unicode=never"],
            None,
        )
        .and_then(|s| snap(&s).map_err(|_| State::Unavailable)),
        &mut rows,
        &mut statuses,
    );
    let distro = native_os();
    for source in ["rpm", "pacman"] {
        append(
            source,
            "system",
            native_query(source, distro.as_deref()),
            &mut rows,
            &mut statuses,
        );
    }
    format!("{{\"schema_version\":1,\"kind\":\"application_catalog\",\"complete_for_all_sources\":false,\"execution_allowed\":false,\"sources\":[{}],\"rows\":[{}]}}",statuses.join(","),rows.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flatpak_identity_includes_scope_and_branch() {
        let input = "org.example.App\tx86_64\tstable\t1.0\norg.example.App\tx86_64\tbeta\t\n";
        let a = flatpak(input, "user").unwrap();
        let b = flatpak(input, "system").unwrap();
        assert_ne!(a[0].id, b[0].id);
        assert_ne!(a[0].id, a[1].id);
        assert_eq!(a[1].version, "Unknown");
        assert!(a[0].json().contains("\"preview_supported\":false"));
        assert!(flatpak("", "user").unwrap().is_empty());
    }
    #[test]
    fn flatpak_rejects_bad_or_duplicate_rows() {
        let row = "org.example.App\tx86_64\tstable\t1.0\n";
        assert!(flatpak(&format!("{row}{row}"), "system").is_err());
        for s in [
            "../../app\tx86_64\tstable\t1",
            "org.App\tx86_64\t../../branch\t1",
            "org.App\tarch\tstable",
            "org.App\tarch\tstable\tbad\u{0001}",
        ] {
            assert!(flatpak(s, "user").is_err());
        }
    }
    #[test]
    fn snap_active_revision_identity() {
        let s =
            "Name Version Rev Tracking Publisher Notes\nsample 1.2 x1 latest/stable publisher -\n";
        let rows = snap(s).unwrap();
        assert_eq!(rows[0].id, "snap:system:sample:x1");
        assert!(rows[0].json().contains("\"protected_or_uncertain\":true"));
        assert_eq!(rows[0].arch, "Unknown");
    }
    #[test]
    fn snap_rejects_missing_header_extra_fields_and_duplicates() {
        let h = "Name Version Rev Tracking Publisher Notes\n";
        let r = "sample 1.0 1 latest/stable publisher -\n";
        assert!(snap("").is_err());
        assert!(snap(r).is_err());
        assert!(snap(&format!("{h}{r}{r}")).is_err());
        assert!(snap(&format!("{h}sample 1 1 tracking publisher - extra")).is_err());
        assert!(snap(h).unwrap().is_empty());
    }
    #[test]
    fn unavailable_is_not_empty() {
        let mut rows = vec![];
        let mut sources = vec![];
        append(
            "snap",
            "system",
            Err(State::Unavailable),
            &mut rows,
            &mut sources,
        );
        assert!(rows.is_empty());
        assert!(sources[0].contains("\"count\":null"));
        assert!(sources[0].contains("\"state\":\"unavailable\""));
    }

    #[test]
    fn distro_gate_is_exact_and_refuses_ambiguous_ids() {
        assert_eq!(
            os_id("ID=zorin\nID_LIKE=\"ubuntu debian\"\n"),
            Some("zorin")
        );
        assert_eq!(os_id("ID=\"fedora\"\n"), Some("fedora"));
        assert_eq!(os_id("ID=arch\nID=fedora\n"), None);
        assert_eq!(os_id("ID=../arch\n"), None);
        assert!(native_query("rpm", Some("zorin")).is_err());
        assert!(native_query("pacman", Some("zorin")).is_err());
    }

    #[test]
    fn rpm_catalog_preserves_full_nevra() {
        let rows = rpm_rows("sample\tx86_64\t0\t1.0~rc1\t2.fc42\nsample\tx86_64\t1\t1.0\t2.fc42\nsample\ti686\t1\t1.0\t2.fc42\n").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, "rpm:system:sample:x86_64:0:1.0~rc1:2.fc42");
        assert_ne!(rows[1].id, rows[2].id);
        assert!(rows[0].json().contains("\"preview_supported\":false"));
        assert!(rpm_rows("").unwrap().is_empty());
        assert!(rpm_rows("gpg-pubkey\t(none)\t0\tabc\t123\n").is_ok());
    }

    #[test]
    fn rpm_rejects_bad_or_duplicate_rows() {
        let row = "sample\tx86_64\t0\t1.0\t1\n";
        assert!(rpm_rows(&format!("{row}{row}")).is_err());
        for bad in [
            "../x\tx86_64\t0\t1\t1",
            "x\tarch\t-1\t1\t1",
            "x\tarch\t00\t1\t1",
            "x\tarch\t0\t1:2\t1",
            "x\tarch\t0\t1\t1\tmore",
            "x\t(none)\t0\t1\t1",
            "\n",
        ] {
            assert!(rpm_rows(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pacman_identity_and_unknown_arch() {
        let rows = pacman_rows("sample 1:2.0-3\nother 1.0-1\n").unwrap();
        assert_eq!(rows[0].id, "pacman:system:sample");
        assert_eq!(rows[0].arch, "Unknown");
        assert_eq!(rows[0].version, "1:2.0-3");
        assert!(rows[0].json().contains("\"protected_or_uncertain\":true"));
        assert!(pacman_rows("").unwrap().is_empty());
    }

    #[test]
    fn pacman_rejects_bad_or_duplicate_rows() {
        for bad in [
            "x 1-1\nx 2-1",
            "../x 1-1",
            "x 1-1 extra",
            "x 1:2:3-1",
            "x -1:2-1",
            "x 1",
            "x  1-1",
            "\n",
        ] {
            assert!(pacman_rows(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn observed_synthetic_package_queries_preserve_identity() {
        // Actual nonroot Ubuntu RPM 4.18.2 and Pacman 6.0.2
        // package-file and private populated database query outputs.
        let rpm = rpm_rows("gc-synthetic\tnoarch\t2\t1.2.3\t4\n").unwrap();
        assert_eq!(rpm[0].id, "rpm:system:gc-synthetic:noarch:2:1.2.3:4");
        assert_eq!(rpm[0].version, "2:1.2.3-4");
        let pac = pacman_rows("gc-synthetic 2:1.2.3-4\n").unwrap();
        assert_eq!(pac[0].id, "pacman:system:gc-synthetic");
        assert_eq!(pac[0].version, rpm[0].version);
        assert_eq!(pac[0].arch, "Unknown");
        assert!(pacman_rows("gc-synthetic 1.2.3-4.1\n").is_ok());
    }

    #[test]
    fn pacman_requires_nonempty_version_and_numeric_release() {
        for version in [
            "-", "-1", "1-", "1-abc", "1-1.", "1-.1", "1-1..2", "1-2-3", "1:1-", "1:1-2^3",
        ] {
            assert!(
                pacman_rows(&format!("sample {version}\n")).is_err(),
                "{version}"
            );
        }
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
