// SPDX-License-Identifier: MIT
//! Shared bounded metadata parsers. Optional local collection uses fixed read-only queries.
//! No transaction authorization or distribution qualification is provided by this crate.
#![forbid(unsafe_code)]

pub mod dpkg;

#[cfg(all(target_os = "linux", feature = "local-collect"))]
pub mod collector;
use std::collections::BTreeSet;

pub const MAX_QUERY_BYTES: usize = 2 * 1024 * 1024;
pub const ROW_LIMIT: usize = 20_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub arch: String,
    pub version: String,
    pub source: &'static str,
    pub scope: &'static str,
    pub revision: String,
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

pub fn flatpak(output: &str, scope: &'static str) -> Result<Vec<Entry>, &'static str> {
    if output.len() > MAX_QUERY_BYTES {
        return Err("excessive query input");
    }
    if !matches!(scope, "user" | "system") {
        return Err("invalid Flatpak scope");
    }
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

pub fn snap(output: &str) -> Result<Vec<Entry>, &'static str> {
    if output.len() > MAX_QUERY_BYTES {
        return Err("excessive query input");
    }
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

pub fn os_id(raw: &str) -> Option<&str> {
    if raw.len() > 16384 {
        return None;
    }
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

fn version_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+~-^".contains(&b))
}

pub fn rpm_rows(output: &str) -> Result<Vec<Entry>, &'static str> {
    if output.len() > MAX_QUERY_BYTES {
        return Err("excessive query input");
    }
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

pub fn pacman_rows(output: &str) -> Result<Vec<Entry>, &'static str> {
    if output.len() > MAX_QUERY_BYTES {
        return Err("excessive query input");
    }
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
    fn distro_gate_is_exact_and_refuses_ambiguous_ids() {
        assert_eq!(
            os_id("ID=zorin\nID_LIKE=\"ubuntu debian\"\n"),
            Some("zorin")
        );
        assert_eq!(os_id("ID=\"fedora\"\n"), Some("fedora"));
        assert_eq!(os_id("ID=arch\nID=fedora\n"), None);
        assert_eq!(os_id("ID=../arch\n"), None);
    }

    #[test]
    fn rpm_catalog_preserves_full_nevra() {
        let rows = rpm_rows("sample\tx86_64\t0\t1.0~rc1\t2.fc42\nsample\tx86_64\t1\t1.0\t2.fc42\nsample\ti686\t1\t1.0\t2.fc42\n").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, "rpm:system:sample:x86_64:0:1.0~rc1:2.fc42");
        assert_ne!(rows[1].id, rows[2].id);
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
    fn input_and_scope_limits() {
        assert!(flatpak("", "arbitrary").is_err());
        let large = "x".repeat(MAX_QUERY_BYTES + 1);
        assert!(flatpak(&large, "user").is_err());
        assert!(snap(&large).is_err());
        assert!(rpm_rows(&large).is_err());
        assert!(pacman_rows(&large).is_err());
        assert!(os_id(&"x".repeat(16385)).is_none());
    }

    #[test]
    fn row_limit_is_fail_closed() {
        use std::fmt::Write;
        let mut exact = String::new();
        for i in 0..ROW_LIMIT {
            writeln!(&mut exact, "sample{i} 1-1").unwrap();
        }
        assert_eq!(pacman_rows(&exact).unwrap().len(), ROW_LIMIT);
        assert!(pacman_rows(&(exact + "extra 1-1\n")).is_err());
    }
}
