// SPDX-License-Identifier: MIT
pub mod apt;
pub mod catalog;
pub mod deepscan;
pub mod dependencies;
mod fs_evidence;
pub mod launchers;
pub mod services;
use gc_package_inventory::collector::{observe_dpkg, State};
use gc_package_inventory::dpkg::DpkgPackage;
pub(crate) use gc_package_inventory::dpkg::{valid_arch, valid_name};

const LIMIT: u64 = gc_package_inventory::dpkg::MAX_STATUS_BYTES as u64;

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

impl From<DpkgPackage> for Package {
    fn from(item: DpkgPackage) -> Self {
        Self {
            name: item.name,
            arch: item.arch,
            version: item.version,
            installed_kib: item.installed_kib,
            essential: item.essential,
            priority: item.priority,
            protected: item.protected,
            held: item.held,
        }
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
    gc_package_inventory::dpkg::parse_status(input)
        .map(|rows| rows.into_iter().map(Package::from).collect())
}

pub(crate) fn inventory_state() -> Result<Vec<Package>, State> {
    observe_dpkg().map(|rows| rows.into_iter().map(Package::from).collect())
}

pub fn inventory() -> Result<Vec<Package>, String> {
    inventory_state().map_err(|state| format!("dpkg inventory {}", state.text()))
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
