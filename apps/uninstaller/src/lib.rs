// SPDX-License-Identifier: MIT
pub mod apt;
pub mod catalog;
pub mod deepscan;
pub mod dependencies;
mod fs_evidence;
pub mod launchers;
pub mod services;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;

const LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub arch: String,
    pub version: String,
    pub installed_kib: Option<u64>,
    pub essential: Option<bool>,
    pub priority: String,
    pub protected: Option<bool>,
    pub held: bool,
}

fn valid_name(s: &str) -> bool {
    s.len() >= 2
        && s.len() <= 255
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+.-".contains(&b))
}

fn valid_arch(s: &str) -> bool {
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

impl Package {
    pub fn id(&self) -> String {
        format!("{}:{}", self.name, self.arch)
    }

    pub fn blocked(&self) -> bool {
        // Unknown metadata is conservatively blocked; this is not a complete OS policy.
        self.essential != Some(false)
            || self.protected != Some(false)
            || self.held
            || !matches!(
                self.priority.as_str(),
                "important" | "standard" | "optional" | "extra"
            )
            || matches!(self.priority.as_str(), "important" | "standard")
            || matches!(
                self.name.as_str(),
                "apt"
                    | "dpkg"
                    | "sudo"
                    | "systemd"
                    | "systemd-sysv"
                    | "libc6"
                    | "polkitd"
                    | "network-manager"
                    | "openssh-server"
                    | "openssh-client"
                    | "dbus"
                    | "login"
                    | "passwd"
                    | "bash"
                    | "coreutils"
                    | "cryptsetup"
                    | "init"
            )
            || self.name.starts_with("linux-image")
            || self.name.starts_with("grub")
            || self.name.starts_with("systemd")
            || self.name.starts_with("libpam")
    }

    pub fn json(&self) -> String {
        format!(
            "{{\"id\":{},\"name\":{},\"architecture\":{},\"version\":{},\"source\":\"dpkg\",\"scope\":\"system\",\"installed_kib\":{},\"held\":{},\"protected_or_uncertain\":{}}}",
            json_string(&self.id()), json_string(&self.name), json_string(&self.arch),
            json_string(&self.version), self.installed_kib.map_or("null".into(), |n| n.to_string()),
            self.held, self.blocked()
        )
    }
}

pub fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn parse_status(input: &str) -> Result<Vec<Package>, &'static str> {
    let mut packages = BTreeMap::new();
    let mut fields = BTreeMap::new();
    let finish = |fields: &mut BTreeMap<&str, &str>, packages: &mut BTreeMap<String, Package>| {
        if fields.is_empty() {
            return Ok(());
        }
        let status = fields.get("Status").ok_or("missing status")?;
        let tokens: Vec<_> = status.split_whitespace().collect();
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
            let p = Package {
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
        }
    }
    Ok(packages.into_values().collect())
}

pub fn inventory() -> Result<Vec<Package>, String> {
    let f = File::open("/var/lib/dpkg/status")
        .map_err(|e| format!("dpkg inventory unavailable: {e}"))?;
    let mut bytes = Vec::new();
    f.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("dpkg inventory exceeds limit".into());
    }
    let input = std::str::from_utf8(&bytes).map_err(|_| "invalid UTF-8 inventory")?;
    parse_status(input).map_err(str::to_owned)
}

pub fn resolve<'a>(items: &'a [Package], id: &str) -> Result<&'a Package, &'static str> {
    if let Some((name, arch)) = id.split_once(':') {
        if !valid_name(name) || !valid_arch(arch) {
            return Err("invalid package identity");
        }
        return items
            .iter()
            .find(|p| p.name == name && p.arch == arch)
            .ok_or("package not installed");
    }
    if !valid_name(id) {
        return Err("invalid package identity");
    }
    let mut matches = items.iter().filter(|p| p.name == id);
    let item = matches.next().ok_or("package not installed")?;
    if matches.next().is_some() {
        return Err("ambiguous package; use name:architecture");
    }
    Ok(item)
}

pub fn preflight(p: &Package) -> String {
    format!("{{\"schema_version\":1,\"kind\":\"removal_preflight\",\"package\":{},\"state\":{},\"solver_verified\":false,\"execution_allowed\":false,\"preserve_personal_data\":true,\"preserve_configuration\":true,\"reclaimable_bytes\":null}}",
        p.json(), json_string(if p.blocked() {"blocked"} else {"inspection_only"}))
}

pub fn list_json(items: &[Package]) -> String {
    format!("{{\"schema_version\":1,\"kind\":\"installed_packages\",\"complete_for_all_sources\":false,\"rows\":[{}]}}",
        items.iter().map(Package::json).collect::<Vec<_>>().join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(name: &str, arch: &str, extra: &str) -> String {
        format!("Package: {name}\nStatus: install ok installed\nArchitecture: {arch}\nVersion: 1:2.0-1\nPriority: optional\nInstalled-Size: 12\n{extra}\n")
    }

    #[test]
    fn inventory_identity_and_size() {
        let items = parse_status(&record("demo", "amd64", "")).unwrap();
        assert_eq!(items[0].id(), "demo:amd64");
        assert_eq!(items[0].installed_kib, Some(12));
        assert!(!items[0].blocked());
    }

    #[test]
    fn multiarch_requires_exact_identity() {
        let input = record("demo", "amd64", "") + &record("demo", "i386", "");
        let items = parse_status(&input).unwrap();
        assert!(resolve(&items, "demo").is_err());
        assert_eq!(resolve(&items, "demo:i386").unwrap().arch, "i386");
    }

    #[test]
    fn config_only_not_installed() {
        let input = record("demo", "amd64", "")
            .replace("install ok installed", "deinstall ok config-files");
        assert!(parse_status(&input).unwrap().is_empty());
    }

    #[test]
    fn protection_and_hold() {
        for extra in [
            "Essential: yes\n",
            "Protected: yes\n",
            "Essential: unknown\n",
        ] {
            let p = parse_status(&record("demo", "amd64", extra)).unwrap();
            assert!(p[0].blocked());
        }
        let input =
            record("demo", "amd64", "").replace("install ok installed", "hold ok installed");
        assert!(parse_status(&input).unwrap()[0].blocked());
        assert!(parse_status(&record("apt", "amd64", "")).unwrap()[0].blocked());
    }

    #[test]
    fn malicious_and_duplicate_fields_rejected() {
        assert!(parse_status(&record("--purge", "amd64", "")).is_err());
        assert!(parse_status(&record("demo", "amd64", "Essential: no\nEssential: yes\n")).is_err());
        let input = record("demo", "amd64", "") + &record("demo", "amd64", "");
        assert!(parse_status(&input).is_err());
    }

    #[test]
    fn preflight_never_authorizes() {
        let items = parse_status(&record("demo", "amd64", "")).unwrap();
        let result = preflight(&items[0]);
        assert!(result.contains("\"execution_allowed\":false"));
        assert!(result.contains("\"solver_verified\":false"));
        assert!(result.contains("\"reclaimable_bytes\":null"));
    }

    #[test]
    fn json_escapes_control_characters() {
        assert_eq!(json_string("a\"\\\n"), "\"a\\\"\\\\\\u000a\"");
    }

    #[test]
    fn invalid_query_rejected() {
        let items = parse_status(&record("demo", "amd64", "")).unwrap();
        for id in ["-f", "../demo", "demo:amd64:extra", "demo;ls", "demo\n"] {
            assert!(resolve(&items, id).is_err());
        }
    }
}
