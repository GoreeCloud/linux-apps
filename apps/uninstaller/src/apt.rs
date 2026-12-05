// SPDX-License-Identifier: MIT
//! Native APT simulation only; no real removal command exists.
use crate::{inventory, json_string, resolve, Package};
use std::collections::BTreeSet;
use std::io::Read;
use std::process::{Command, Stdio};

const MAX_OUTPUT: u64 = 1024 * 1024;

#[derive(Debug)]
pub struct Preview<'a> {
    pub affected: Vec<&'a Package>,
    pub protected: bool,
}

fn count(s: &str, suffix: &str) -> Option<usize> {
    s.strip_suffix(suffix)?.parse().ok()
}

fn summary(line: &str) -> Option<(usize, usize, usize)> {
    let (a, rest) = line.split_once(", ")?;
    let (b, rest) = rest.split_once(", ")?;
    let (c, d) = rest.split_once(" and ")?;
    count(d, " not upgraded.")?;
    Some((
        count(a, " upgraded")?,
        count(b, " newly installed")?,
        count(c, " to remove")?,
    ))
}

pub fn parse<'a>(
    output: &str,
    items: &'a [Package],
    target: &Package,
) -> Result<Preview<'a>, String> {
    let mut observed = None;
    let mut affected = Vec::new();
    let mut seen = BTreeSet::new();
    for line in output.lines() {
        if let Some(s) = summary(line) {
            if observed.replace(s).is_some() {
                return Err("multiple APT summaries".into());
            }
        }
        if let Some(rest) = line.strip_prefix("Remv ") {
            let (id, version) = rest.split_once(" [").ok_or("unrecognized removal record")?;
            let version = version.strip_suffix(']').ok_or("missing version")?;
            let p = resolve(items, id)?;
            if version != p.version || !seen.insert(p.id()) {
                return Err("removal version mismatch or duplicate".into());
            }
            affected.push(p);
        } else if ["Inst ", "Conf ", "Purg "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            return Err("APT proposed a non-removal action".into());
        }
    }
    let (upgrades, installs, removals) = observed.ok_or("APT summary unavailable")?;
    if upgrades != 0 || installs != 0 || removals != affected.len() || !seen.contains(&target.id())
    {
        return Err("APT transaction does not match a pure removal of the requested target".into());
    }
    let protected = affected.iter().any(|p| p.blocked());
    Ok(Preview {
        affected,
        protected,
    })
}

impl Preview<'_> {
    pub fn json(&self, target: &Package) -> String {
        let rows = self
            .affected
            .iter()
            .map(|p| p.json())
            .collect::<Vec<_>>()
            .join(",");
        let size = self
            .affected
            .iter()
            .try_fold(0u64, |acc, p| acc.checked_add(p.installed_kib?));
        format!(
            "{{\"schema_version\":1,\"kind\":\"apt_removal_preview\",\"target\":{},\"state\":{},\"solver_observed\":true,\"solver_verified\":false,\"execution_allowed\":false,\"lock_bound\":false,\"preserve_personal_data\":true,\"preserve_configuration\":true,\"affected\":[{}],\"reported_installed_kib\":{},\"reclaimable_bytes\":null}}",
            target.json(), json_string(if self.protected {"blocked"} else {"review_only"}), rows,
            size.map_or("null".into(), |n| n.to_string())
        )
    }
}

pub fn simulate(id: &str) -> Result<String, String> {
    // Do not run the simulation as root, even though APT simulation is read-only.
    let proc_status =
        std::fs::read_to_string("/proc/self/status").map_err(|_| "cannot verify effective UID")?;
    let uid = proc_status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|s| s.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u32>().ok());
    if !matches!(uid, Some(n) if n != 0) {
        return Err("APT preview requires an unprivileged user".into());
    }
    let before = inventory()?;
    let target = resolve(&before, id)?;
    if target.blocked() {
        return Err("target is protected or uncertain; APT not invoked".into());
    }
    // Exact identity, fixed absolute executables, no shell, no user-supplied flags.
    // APT runs without locks in simulation mode. Output is not authorization.
    let mut child = Command::new("/usr/bin/timeout")
        .args([
            "--kill-after=2s",
            "20s",
            "/usr/bin/apt-get",
            "--simulate",
            "--no-download",
            "-o",
            "APT::Get::AutomaticRemove=false",
            "remove",
            "--",
        ])
        .arg(target.id())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "APT preview unavailable")?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("APT stdout unavailable")?
        .take(MAX_OUTPUT + 1)
        .read_to_end(&mut bytes);
    let status = child.wait().map_err(|_| "APT status unavailable")?;
    if read.is_err() || !status.success() || bytes.len() as u64 > MAX_OUTPUT {
        return Err("APT preview failed, timed out or exceeded the output limit".into());
    }
    let after = inventory()?;
    if before != after {
        return Err("installed package state changed during preview".into());
    }
    let output = std::str::from_utf8(&bytes).map_err(|_| "invalid APT output")?;
    Ok(parse(output, &before, target)?.json(target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_status;
    fn fixture() -> Vec<Package> {
        parse_status("Package: demo\nArchitecture: amd64\nStatus: install ok installed\nVersion: 1.0\nPriority: optional\nInstalled-Size: 20\n\nPackage: addon\nArchitecture: amd64\nStatus: install ok installed\nVersion: 2.0\nPriority: optional\nEssential: yes\nInstalled-Size: 10\n\n").unwrap()
    }
    #[test]
    fn pure_removal() {
        let items = fixture();
        let target = resolve(&items, "demo").unwrap();
        let p = parse(
            "0 upgraded, 0 newly installed, 1 to remove and 0 not upgraded.\nRemv demo [1.0]\n",
            &items,
            target,
        )
        .unwrap();
        assert_eq!(p.affected.len(), 1);
        assert!(!p.protected);
        let j = p.json(target);
        assert!(j.contains("\"execution_allowed\":false"));
        assert!(j.contains("\"reported_installed_kib\":20"));
    }
    #[test]
    fn protected_dependency_blocks() {
        let items = fixture();
        let target = resolve(&items, "demo").unwrap();
        let p = parse("0 upgraded, 0 newly installed, 2 to remove and 0 not upgraded.\nRemv demo [1.0]\nRemv addon [2.0]\n", &items, target).unwrap();
        assert!(p.protected);
        assert!(p.json(target).contains("\"state\":\"blocked\""));
    }
    #[test]
    fn rejects_malformed_or_expanded_transaction() {
        let items = fixture();
        let target = resolve(&items, "demo").unwrap();
        let header = "0 upgraded, 0 newly installed, 1 to remove and 0 not upgraded.\n";
        for body in [
            "",
            "Remv addon [2.0]\n",
            "Remv demo [2.0]\n",
            "Remv demo [1.0] [broken]\n",
            "Remv demo [1.0]\nRemv demo [1.0]\n",
            "Remv demo [1.0]\nInst addon (2.1)\n",
            "Remv demo [1.0]\nConf addon (2.0)\n",
            "Remv demo [1.0]\nPurg addon [2.0]\n",
        ] {
            assert!(
                parse(&format!("{header}{body}"), &items, target).is_err(),
                "{body}"
            );
        }
        assert!(parse("Remv demo [1.0]\n", &items, target).is_err());
        assert!(parse(
            &format!("{header}{header}Remv demo [1.0]\n"),
            &items,
            target
        )
        .is_err());
    }
    #[test]
    fn architecture_must_be_unambiguous() {
        let mut items = fixture();
        let mut other = resolve(&items, "demo").unwrap().clone();
        other.arch = "i386".into();
        items.push(other);
        let target = resolve(&items, "demo:amd64").unwrap();
        let header = "0 upgraded, 0 newly installed, 1 to remove and 0 not upgraded.\n";
        assert!(parse(&format!("{header}Remv demo [1.0]\n"), &items, target).is_err());
        assert!(parse(&format!("{header}Remv demo:amd64 [1.0]\n"), &items, target).is_ok());
    }
}
