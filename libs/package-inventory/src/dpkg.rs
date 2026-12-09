// SPDX-License-Identifier: MIT
//! Bounded dpkg status metadata, adapted from GoreeCloud Uninstaller's existing parser.
//! Does not calculate removal safety, authorize operations, or run package managers.
use std::collections::BTreeMap;

pub const MAX_STATUS_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_DPKG_ROWS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpkgPackage {
    pub name: String,
    pub arch: String,
    pub version: String,
    pub installed_kib: Option<u64>,
    pub essential: Option<bool>,
    pub priority: String,
    pub protected: Option<bool>,
    pub held: bool,
}

pub fn valid_name(s: &str) -> bool {
    s.len() >= 2
        && s.len() <= 255
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+.-".contains(&b))
}

pub fn valid_arch(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn flag(s: Option<&&str>) -> Option<bool> {
    match s.copied() {
        None | Some("no") => Some(false),
        Some("yes") => Some(true),
        _ => None,
    }
}

impl DpkgPackage {
    pub fn id(&self) -> String {
        format!("{}:{}", self.name, self.arch)
    }
}

pub fn parse_status(input: &str) -> Result<Vec<DpkgPackage>, &'static str> {
    if input.len() > MAX_STATUS_BYTES {
        return Err("dpkg inventory exceeds byte limit");
    }
    let mut packages = BTreeMap::new();
    let mut fields = BTreeMap::new();
    let finish = |fields: &mut BTreeMap<&str, &str>,
                  packages: &mut BTreeMap<String, DpkgPackage>| {
        if fields.is_empty() {
            return Ok(());
        }
        let status = fields.get("Status").ok_or("missing status")?;
        let tokens: Vec<_> = status.split_whitespace().take(4).collect();
        if tokens.len() != 3 {
            return Err("invalid status");
        }
        if tokens[2] == "installed" {
            if tokens[1] != "ok" || !matches!(tokens[0], "install" | "hold" | "deinstall" | "purge")
            {
                return Err("uncertain installed state");
            }
            let name = *fields.get("Package").ok_or("missing package")?;
            let arch = *fields.get("Architecture").ok_or("missing architecture")?;
            let version = *fields.get("Version").ok_or("missing version")?;
            if !valid_name(name)
                || !valid_arch(arch)
                || version.is_empty()
                || version.len() > 512
                || version.chars().any(char::is_control)
            {
                return Err("invalid package identity");
            }
            if packages.len() >= MAX_DPKG_ROWS {
                return Err("dpkg inventory exceeds row limit");
            }
            let p = DpkgPackage {
                name: name.into(),
                arch: arch.into(),
                version: version.into(),
                installed_kib: fields.get("Installed-Size").and_then(|s| s.parse().ok()),
                essential: flag(fields.get("Essential")),
                protected: flag(fields.get("Protected")),
                priority: fields.get("Priority").copied().unwrap_or("").into(),
                held: tokens[0] != "install",
            };
            if packages.insert(p.id(), p).is_some() {
                return Err("duplicate installed identity");
            }
        }
        fields.clear();
        Ok(())
    };
    for line in input.lines().chain(std::iter::once("")) {
        if line.is_empty() {
            finish(&mut fields, &mut packages)?;
        } else if line.starts_with([' ', '\t']) {
            // Continuation fields (e.g. Description) are not displayed or interpreted.
            if fields.is_empty() {
                return Err("orphan continuation");
            }
        } else {
            let (key, val) = line.split_once(':').ok_or("invalid control field")?;
            if matches!(
                key,
                "Package"
                    | "Status"
                    | "Architecture"
                    | "Version"
                    | "Installed-Size"
                    | "Essential"
                    | "Protected"
                    | "Priority"
            ) && fields.insert(key, val.trim()).is_some()
            {
                return Err("duplicate identity or safety field");
            }
            // Track other headers only to allow their continuation lines.
            if !fields.contains_key(key) {
                fields.insert(key, val.trim());
            }
            if fields.len() > 4096 {
                return Err("dpkg stanza exceeds field limit");
            }
        }
    }
    Ok(packages.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, arch: &str, extra: &str) -> String {
        format!("Package: {name}\nStatus: install ok installed\nArchitecture: {arch}\nVersion: 1:2.0-1\nPriority: optional\nInstalled-Size: 12\n{extra}\n")
    }

    #[test]
    fn preserves_identity_and_safety_metadata() {
        let rows = parse_status(
            &(record("demo", "amd64", "Essential: yes\n")
                + &record("demo", "i386", "Protected: yes\n")),
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id(), "demo:amd64");
        assert_eq!(rows[0].installed_kib, Some(12));
        assert_eq!(rows[0].essential, Some(true));
        assert_eq!(rows[1].protected, Some(true));
        let held = record("demo", "amd64", "Essential: unknown\n")
            .replace("install ok installed", "hold ok installed");
        let rows = parse_status(&held).unwrap();
        assert_eq!(rows[0].essential, None);
        assert!(rows[0].held);
    }

    #[test]
    fn excludes_noninstalled_and_refuses_uncertain_installed() {
        let input = record("demo", "amd64", "");
        assert!(
            parse_status(&input.replace("install ok installed", "deinstall ok config-files"))
                .unwrap()
                .is_empty()
        );
        assert!(parse_status(
            &input.replace("install ok installed", "install reinstreq installed")
        )
        .is_err());
        assert!(
            parse_status(&input.replace("install ok installed", "unknown ok installed")).is_err()
        );
    }

    #[test]
    fn rejects_invalid_identity_duplicate_and_orphan_continuation() {
        let input = record("demo", "amd64", "");
        assert!(parse_status(&record("--purge", "amd64", "")).is_err());
        assert!(parse_status(&record("demo", "../amd64", "")).is_err());
        assert!(parse_status(&record("demo", "amd64", "Essential: yes\nEssential: no\n")).is_err());
        assert!(parse_status(&(input.clone() + &input)).is_err());
        assert!(parse_status(" orphan\n").is_err());
    }

    #[test]
    fn row_and_field_limits_are_fail_closed() {
        let mut input = String::new();
        for i in 0..MAX_DPKG_ROWS {
            input.push_str(&record(&format!("fixture{i}"), "amd64", ""));
        }
        assert_eq!(parse_status(&input).unwrap().len(), MAX_DPKG_ROWS);
        input.push_str(&record("overflow", "amd64", ""));
        assert!(parse_status(&input).is_err());
        let mut input = record("demo", "amd64", "").trim_end().to_owned();
        for i in 0..4097 {
            input.push_str(&format!("\nField-{i}: x"));
        }
        assert!(parse_status(&input).is_err());
    }
}
