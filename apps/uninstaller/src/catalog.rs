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

fn run(path: &str, args: &[&str], home: Option<&str>) -> Result<String, State> {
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
        .stderr(Stdio::null());
    if let Some(home) = home {
        if !Path::new(home).is_absolute() {
            return Err(State::Unavailable);
        }
        command.env("HOME", home);
    }
    let mut child = command.spawn().map_err(|_| State::Unavailable)?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or(State::Unavailable)?
        .take(OUTPUT_LIMIT + 1)
        .read_to_end(&mut bytes);
    let status = child.wait().map_err(|_| State::Unavailable)?;
    if read.is_err() || !status.success() || bytes.len() as u64 > OUTPUT_LIMIT {
        return Err(State::Unavailable);
    }
    String::from_utf8(bytes).map_err(|_| State::Unavailable)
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
}
