// SPDX-License-Identifier: MIT
//! Declared relationship evidence, not a dependency solver.
use crate::{json_string, parse_status, resolve, valid_arch, valid_name, Package};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;

const MAX_GROUPS: usize = 100_000;
const MAX_RESULT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
struct Term {
    name: String,
    expression: String,
}
#[derive(Debug)]
struct Group {
    kind: &'static str,
    terms: Vec<Term>,
}
#[derive(Debug, Default)]
struct Relations {
    provides: Vec<Term>,
    groups: Vec<Group>,
}

fn term(s: &str) -> Result<Term, String> {
    let s = s.trim();
    if s.is_empty() || s.len() > 1024 || s.chars().any(char::is_control) {
        return Err("invalid dependency term".into());
    }
    let (identity, constraint) = match s.split_once('(') {
        Some((left, right)) => {
            let body = right
                .strip_suffix(')')
                .ok_or("invalid version constraint")?;
            let mut parts = body.split_whitespace();
            let op = parts.next().ok_or("missing version operator")?;
            let version = parts.next().ok_or("missing version")?;
            if !matches!(op, "<<" | "<=" | "=" | ">=" | ">>")
                || version.len() > 512
                || !version
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".:+~-".contains(&b))
                || parts.next().is_some()
            {
                return Err("invalid version constraint".into());
            }
            (left.trim(), true)
        }
        None => (s, false),
    };
    let name = if let Some((n, qualifier)) = identity.split_once(':') {
        if !valid_arch(qualifier) {
            return Err("invalid architecture qualifier".into());
        }
        n
    } else {
        identity
    };
    if !valid_name(name) || (!constraint && s.contains(')')) {
        return Err("invalid relationship identity".into());
    }
    Ok(Term {
        name: name.into(),
        expression: s.into(),
    })
}

fn groups(s: &str, kind: &'static str) -> Result<Vec<Group>, String> {
    if s.trim().is_empty() {
        return Ok(vec![]);
    }
    s.split(',')
        .map(|g| {
            let terms = g.split('|').map(term).collect::<Result<Vec<_>, _>>()?;
            if terms.len() > 128 {
                return Err("too many alternatives".into());
            }
            Ok(Group { kind, terms })
        })
        .collect()
}

fn read_snapshot() -> Result<String, String> {
    let f = File::open("/var/lib/dpkg/status").map_err(|_| "dpkg status unavailable")?;
    let mut bytes = Vec::new();
    f.take(crate::LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "dpkg status read failed")?;
    if bytes.len() as u64 > crate::LIMIT {
        return Err("status limit exceeded".into());
    }
    String::from_utf8(bytes).map_err(|_| "invalid status encoding".into())
}

fn graph(input: &str, installed: &[Package]) -> Result<BTreeMap<String, Relations>, String> {
    let ids: BTreeSet<String> = installed.iter().map(Package::id).collect();
    let mut result = BTreeMap::new();
    let mut total = 0usize;
    for stanza in input.split("\n\n").filter(|s| !s.trim().is_empty()) {
        let mut fields = BTreeMap::<&str, String>::new();
        let mut previous = "";
        for line in stanza.lines().filter(|l| !l.is_empty()) {
            if line.starts_with([' ', '\t']) {
                if let Some(v) = fields.get_mut(previous) {
                    if matches!(previous, "Package" | "Architecture" | "Version" | "Status") {
                        return Err("invalid identity continuation".into());
                    }
                    v.push(' ');
                    v.push_str(line.trim());
                }
                continue;
            }
            let (key, value) = line.split_once(':').ok_or("invalid control header")?;
            previous = key;
            if matches!(
                key,
                "Package"
                    | "Architecture"
                    | "Version"
                    | "Status"
                    | "Depends"
                    | "Pre-Depends"
                    | "Recommends"
                    | "Suggests"
                    | "Provides"
            ) && fields.insert(key, value.trim().to_owned()).is_some()
            {
                return Err("duplicate relationship or identity field".into());
            }
        }
        let get = |k| fields.get(k).map(String::as_str).unwrap_or("");
        if get("Status").split_whitespace().last() != Some("installed") {
            continue;
        }
        let id = format!("{}:{}", get("Package"), get("Architecture"));
        if !ids.contains(&id) {
            return Err("relationship identity mismatch".into());
        }
        let mut r = Relations::default();
        for (field, kind) in [
            ("Depends", "depends"),
            ("Pre-Depends", "pre_depends"),
            ("Recommends", "recommends"),
            ("Suggests", "suggests"),
        ] {
            r.groups.extend(groups(get(field), kind)?);
        }
        for group in groups(get("Provides"), "provides")? {
            if group.terms.len() != 1 {
                return Err("invalid Provides alternatives".into());
            }
            r.provides.extend(group.terms);
        }
        total = total
            .checked_add(r.groups.len())
            .and_then(|n| n.checked_add(r.provides.len()))
            .ok_or("graph overflow")?;
        if total > MAX_GROUPS || result.insert(id, r).is_some() {
            return Err("graph limit or duplicate identity".into());
        }
    }
    if result.len() != ids.len() {
        return Err("incomplete relationship snapshot".into());
    }
    Ok(result)
}

fn names_index(
    installed: &[Package],
    relations: &BTreeMap<String, Relations>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut index = BTreeMap::<String, BTreeSet<String>>::new();
    for p in installed {
        let id = p.id();
        index.entry(p.name.clone()).or_default().insert(id.clone());
        for t in &relations[&id].provides {
            index.entry(t.name.clone()).or_default().insert(id.clone());
        }
    }
    index
}

fn encode_group(owner: &str, group: &Group, index: &BTreeMap<String, BTreeSet<String>>) -> String {
    let alternatives = group
        .terms
        .iter()
        .map(|t| {
            let candidates = index
                .get(&t.name)
                .map(|set| {
                    set.iter()
                        .map(|s| json_string(s))
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default();
            format!(
                "{{\"expression\":{},\"name\":{},\"candidate_ids\":[{}]}}",
                json_string(&t.expression),
                json_string(&t.name),
                candidates
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let expression = group
        .terms
        .iter()
        .map(|t| t.expression.as_str())
        .collect::<Vec<_>>()
        .join(" | ");
    format!("{{\"owner\":{},\"relation\":{},\"expression\":{},\"alternatives\":[{}],\"satisfaction_verified\":false}}",json_string(owner),json_string(group.kind),json_string(&expression),alternatives)
}

fn render(snapshot: &str, requested: &str) -> Result<String, String> {
    let installed = parse_status(snapshot).map_err(str::to_owned)?;
    let target = resolve(&installed, requested).map_err(str::to_owned)?;
    let id = target.id();
    let rel = graph(snapshot, &installed)?;
    let index = names_index(&installed, &rel);
    let own = &rel[&id];
    let mut direct = Vec::new();
    let mut reverse = Vec::new();
    let mut bytes = 0usize;
    let mut add = |rows: &mut Vec<String>, row: String| -> Result<(), String> {
        bytes = bytes.checked_add(row.len()).ok_or("output overflow")?;
        if bytes > MAX_RESULT {
            return Err("dependency evidence exceeds output limit".into());
        }
        rows.push(row);
        Ok(())
    };
    for g in &own.groups {
        add(&mut direct, encode_group(&id, g, &index))?;
    }
    for (owner, r) in &rel {
        if owner == &id {
            continue;
        }
        for g in &r.groups {
            if g.terms
                .iter()
                .any(|t| index.get(&t.name).is_some_and(|s| s.contains(&id)))
            {
                add(&mut reverse, encode_group(owner, g, &index))?;
            }
        }
    }
    let provided = own
        .provides
        .iter()
        .map(|t| json_string(&t.expression))
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("{{\"schema_version\":1,\"kind\":\"package_dependency_evidence\",\"target\":{},\"execution_allowed\":false,\"solver_verified\":false,\"lock_bound\":false,\"architecture_and_version_resolution\":false,\"orphan_detection_supported\":false,\"direct_count\":{},\"reverse_count\":{},\"provides\":[{}],\"direct\":[{}],\"reverse\":[{}]}}",target.json(),direct.len(),reverse.len(),provided,direct.join(","),reverse.join(",")))
}

pub fn inspect(id: &str) -> Result<String, String> {
    let snapshot = read_snapshot()?;
    let result = render(&snapshot, id)?;
    if snapshot != read_snapshot()? {
        return Err("dpkg status changed during inspection".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pkg(n: &str, a: &str, extra: &str) -> String {
        format!("Package: {n}\nStatus: install ok installed\nArchitecture: {a}\nVersion: 1.0\nPriority: optional\n{extra}\n\n")
    }
    #[test]
    fn alternatives_versions_and_virtual_candidates() {
        let input = pkg(
            "demo",
            "amd64",
            "Depends: virt:any (>= 2) | fallback,\n libfoo:amd64 (<< 3)\nRecommends: absent",
        ) + &pkg("provider", "amd64", "Provides: virt (= 1)")
            + &pkg("libfoo", "amd64", "")
            + &pkg("libfoo", "i386", "");
        let result = render(&input, "demo:amd64").unwrap();
        assert!(result.contains("\"direct_count\":3"));
        assert!(result.contains("virt:any (>= 2)"));
        assert!(result.contains("provider:amd64"));
        assert!(result.contains("libfoo:i386"));
        assert!(result.contains("\"satisfaction_verified\":false"));
        let reverse = render(&input, "provider").unwrap();
        assert!(reverse.contains("\"reverse_count\":1"));
        assert!(reverse.contains("\"owner\":\"demo:amd64\""));
    }
    #[test]
    fn invalid_relationships_fail_closed() {
        for v in [
            "foo |",
            "foo (>=)",
            "foo [amd64]",
            "foo (== 1)",
            "foo (>= 1) garbage",
            "foo:../etc",
        ] {
            assert!(
                render(&pkg("demo", "amd64", &format!("Depends: {v}")), "demo").is_err(),
                "{v}"
            );
        }
        assert!(render(&pkg("demo", "amd64", "Depends: foo\nDepends: bar"), "demo").is_err());
        assert!(render(&pkg("demo", "amd64", "Provides: foo | bar"), "demo").is_err());
    }
    #[test]
    fn optional_relations_not_hard_dependencies() {
        let input = pkg("demo", "amd64", "Suggests: target\nPre-Depends: target")
            + &pkg("target", "amd64", "");
        let r = render(&input, "target").unwrap();
        assert!(r.contains("\"reverse_count\":2"));
        assert!(r.contains("\"relation\":\"suggests\""));
        assert!(r.contains("\"relation\":\"pre_depends\""));
        assert!(r.contains("\"orphan_detection_supported\":false"));
    }
    #[test]
    fn missing_and_ambiguous_identity_rejected() {
        let input = pkg("demo", "amd64", "") + &pkg("demo", "i386", "");
        assert!(render(&input, "demo").is_err());
        assert!(render(&input, "not-installed").is_err());
        assert!(render(&input, "demo:amd64")
            .unwrap()
            .contains("\"execution_allowed\":false"));
    }
}
