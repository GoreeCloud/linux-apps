//! Bounded, local-only Linux resource observations.
use super::{bounded_read, cpu_usage, CpuCounters};
use std::{collections::BTreeMap, fs, io, time::Duration};

const MAX_ENTRIES: usize = 4096;

fn cores(input: &str) -> Option<BTreeMap<u32, CpuCounters>> {
    let mut out = BTreeMap::new();
    for line in input.lines() {
        let mut fields = line.split_whitespace();
        let Some(label) = fields.next() else { continue };
        let Some(id) = label.strip_prefix("cpu") else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let id = id.parse::<u32>().ok()?;
        let mut counters = [0; 8];
        for n in &mut counters {
            *n = fields.next()?.parse().ok()?;
        }
        if out.len() >= MAX_ENTRIES || out.insert(id, CpuCounters(counters)).is_some() {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}
fn percent(value: Option<f64>) -> String {
    value
        .map(|v| format!("{v:.2}"))
        .unwrap_or_else(|| "null".into())
}
fn core_rows(a: &BTreeMap<u32, CpuCounters>, b: &BTreeMap<u32, CpuCounters>) -> Vec<String> {
    b.iter()
        .map(|(id, c)| {
            format!(
                "{{\"cpu\":{id},\"percent\":{}}}",
                percent(a.get(id).and_then(|old| cpu_usage(*old, *c)))
            )
        })
        .collect()
}

fn mem_field(input: &str, key: &str) -> Option<u64> {
    let mut matches = input.lines().filter_map(|line| {
        let (k, v) = line.split_once(':')?;
        (k == key).then_some(v)
    });
    let mut f = matches.next()?.split_whitespace();
    let bytes = f.next()?.parse::<u64>().ok()?.checked_mul(1024)?;
    if f.next()? != "kB" || f.next().is_some() || matches.next().is_some() {
        return None;
    }
    Some(bytes)
}
pub(crate) fn pressure(input: &str, category: &str) -> Option<f64> {
    let mut lines = input
        .lines()
        .filter(|l| l.split_whitespace().next() == Some(category));
    let mut f = lines.next()?.split_whitespace().skip(1);
    let n = f.next()?.strip_prefix("avg10=")?.parse::<f64>().ok()?;
    if lines.next().is_some() || !n.is_finite() || !(0.0..=100.0).contains(&n) {
        return None;
    }
    Some(n)
}

#[derive(Debug, PartialEq, Eq)]
struct Process {
    pid: u32,
    parent: u32,
    start: u64,
    ticks: u64,
    rss_kib: Option<u64>,
    name: String,
}

fn proc_stat(input: &str, expected: u32) -> Option<(u32, u64, u64, String)> {
    // comm may contain spaces and closing parentheses; split at the final ')'.
    let (pid, rest) = input.split_once(" (")?;
    if pid.parse::<u32>().ok()? != expected {
        return None;
    }
    let (name, tail) = rest.rsplit_once(") ")?;
    let f: Vec<_> = tail.split_whitespace().take(22).collect();
    // tail begins at field 3 (state). utime=14, stime=15, starttime=22.
    if f.len() < 20 || f[0].len() != 1 {
        return None;
    }
    let ticks = f[11]
        .parse::<u64>()
        .ok()?
        .checked_add(f[12].parse().ok()?)?;
    Some((
        f[1].parse().ok()?,
        f[19].parse().ok()?,
        ticks,
        name.chars().take(64).collect(),
    ))
}
fn real_uid(input: &str) -> Option<u32> {
    let mut rows = input.lines().filter_map(|l| l.strip_prefix("Uid:"));
    let mut fields = rows.next()?.split_whitespace();
    let real = fields.next()?.parse::<u32>().ok()?;
    // Require all real/effective/saved/fs identities to match; exclude set-ID tasks.
    for _ in 0..3 {
        if fields.next()?.parse::<u32>().ok()? != real {
            return None;
        }
    }
    if fields.next().is_some() || rows.next().is_some() {
        return None;
    }
    Some(real)
}
fn process(pid: u32, uid: u32) -> Option<Process> {
    let path = format!("/proc/{pid}");
    let first = proc_stat(&bounded_read(&format!("{path}/stat")).ok()?, pid)?;
    let status = bounded_read(&format!("{path}/status")).ok()?;
    if real_uid(&status)? != uid {
        return None;
    }
    let last = proc_stat(&bounded_read(&format!("{path}/stat")).ok()?, pid)?;
    if first.1 != last.1
        || first.3 != last.3
        || real_uid(&bounded_read(&format!("{path}/status")).ok()?) != Some(uid)
    {
        return None;
    }
    Some(Process {
        pid,
        parent: last.0,
        start: last.1,
        ticks: last.2,
        rss_kib: mem_field(&status, "VmRSS").map(|n| n / 1024),
        name: last.3,
    })
}
fn proc_sample(uid: u32) -> io::Result<(BTreeMap<u32, Process>, bool)> {
    let mut out = BTreeMap::new();
    let mut partial = false;
    for (i, item) in fs::read_dir("/proc")?.enumerate() {
        if i >= MAX_ENTRIES {
            partial = true;
            break;
        }
        let Ok(item) = item else {
            partial = true;
            continue;
        };
        let Some(pid) = item
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        if let Some(p) = process(pid, uid) {
            out.insert(pid, p);
        }
    }
    Ok((out, partial))
}
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') => {
                out.push('\u{fffd}')
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn proc_rows(
    a: &BTreeMap<u32, Process>,
    b: &BTreeMap<u32, Process>,
    elapsed_ticks: Option<u64>,
) -> Vec<String> {
    let mut rows: Vec<_> = b.values().collect();
    rows.sort_by_key(|p| (std::cmp::Reverse(p.rss_kib.unwrap_or(0)), p.pid));
    rows.into_iter()
        .map(|p| {
            // Share of all logical CPU ticks, not one-core percentage.
            let cpu = a
                .get(&p.pid)
                .filter(|old| old.start == p.start)
                .and_then(|old| p.ticks.checked_sub(old.ticks))
                .zip(elapsed_ticks)
                .filter(|(d, t)| *t > 0 && d <= t)
                .map(|(d, t)| 100.0 * d as f64 / t as f64);
            format!(
                "{{\"pid\":{},\"ppid\":{},\"name\":{},\"rss_bytes\":{},\"cpu_percent\":{}}}",
                p.pid,
                p.parent,
                quote(&p.name),
                p.rss_kib
                    .and_then(|n| n.checked_mul(1024))
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "null".into()),
                percent(cpu)
            )
        })
        .collect()
}
fn total_delta(a: CpuCounters, b: CpuCounters) -> Option<u64> {
    a.0.iter()
        .zip(b.0)
        .try_fold(0u64, |sum, (x, y)| sum.checked_add(y.checked_sub(*x)?))
}
fn block_rows() -> io::Result<(Vec<String>, bool)> {
    let mut rows = Vec::new();
    let mut partial = false;
    for (i, e) in fs::read_dir("/sys/class/block")?.enumerate() {
        if i >= MAX_ENTRIES {
            partial = true;
            break;
        }
        let Ok(e) = e else {
            partial = true;
            continue;
        };
        let name = e.file_name();
        let Some(name) = name.to_str() else {
            partial = true;
            continue;
        };
        if name.is_empty()
            || name.len() > 128
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        {
            partial = true;
            continue;
        }
        let path = format!("/sys/class/block/{name}");
        let number = |field: &str| {
            bounded_read(&format!("{path}/{field}"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
        };
        let size = number("size")
            .and_then(|n| n.checked_mul(512))
            .map(|n| n.to_string())
            .unwrap_or_else(|| "null".into());
        let part = number("partition");
        let kind = if part.is_some() {
            "partition"
        } else {
            "block_device"
        };
        rows.push(format!(
            "{{\"name\":{},\"kind\":\"{kind}\",\"capacity_bytes\":{size}}}",
            quote(name)
        ));
    }
    rows.sort();
    Ok((rows, partial))
}
fn envelope(kind: &str, rows: Vec<String>, partial: bool) -> String {
    format!(
        "{{\"schema_version\":1,\"kind\":\"{kind}\",\"partial\":{partial},\"rows\":[{}]}}",
        rows.join(",")
    )
}
pub fn observe(command: &str) -> Option<String> {
    match command {
        "cores" => {
            let a = cores(&bounded_read("/proc/stat").ok()?)?;
            std::thread::sleep(Duration::from_millis(250));
            let b = cores(&bounded_read("/proc/stat").ok()?)?;
            Some(envelope(
                "cpu_cores",
                core_rows(&a, &b),
                a.keys().ne(b.keys()),
            ))
        }
        "pressure" => {
            let mem = bounded_read("/proc/meminfo").ok()?;
            let psi = bounded_read("/proc/pressure/memory").ok();
            let fields = [
                "MemTotal",
                "MemAvailable",
                "MemFree",
                "Buffers",
                "Cached",
                "SReclaimable",
                "Shmem",
                "AnonPages",
            ];
            let rows = fields
                .iter()
                .map(|key| {
                    format!(
                        "\"{key}\":{}",
                        mem_field(&mem, key)
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "null".into())
                    )
                })
                .collect::<Vec<_>>();
            let some = percent(psi.as_deref().and_then(|s| pressure(s, "some")));
            let full = percent(psi.as_deref().and_then(|s| pressure(s, "full")));
            Some(format!("{{\"schema_version\":1,\"kind\":\"memory_detail\",{},\"psi_some_avg10\":{some},\"psi_full_avg10\":{full}}}",rows.join(",")))
        }
        "processes" => {
            let uid = real_uid(&bounded_read("/proc/self/status").ok()?)?;
            let tick_a = super::parse_cpu(&bounded_read("/proc/stat").ok()?);
            let (a, pa) = proc_sample(uid).ok()?;
            std::thread::sleep(Duration::from_millis(250));
            let (b, pb) = proc_sample(uid).ok()?;
            let tick_b = super::parse_cpu(&bounded_read("/proc/stat").ok()?);
            Some(envelope(
                "same_uid_processes",
                proc_rows(
                    &a,
                    &b,
                    tick_a.zip(tick_b).and_then(|(a, b)| total_delta(a, b)),
                ),
                pa || pb,
            ))
        }
        "storage" => {
            let (rows, partial) = block_rows().ok()?;
            let mut result = envelope("block_devices", rows, partial);
            result.pop();
            result.push_str(",\"filesystems\":");
            result.push_str(&crate::filesystems::observe());
            result.push('}');
            Some(result)
        }
        _ => None,
    }
}

/// Read-only details for a currently visible same-UID process. No arguments or paths.
pub fn inspect(pid: u32) -> Option<String> {
    if pid == 0 || !cfg!(target_os = "linux") {
        return None;
    }
    let uid = super::scan::uid().ok()?;
    let path = format!("/proc/{pid}");
    let a = process(pid, uid)?;
    let stat = bounded_read(&format!("{path}/stat")).ok()?;
    let (parent, start, _, name) = proc_stat(&stat, pid)?;
    if a.start != start || a.name != name {
        return None;
    }
    let (_, tail) = stat.rsplit_once(") ")?;
    let state = tail.split_whitespace().next()?;
    let state = match state {
        "R" => "running",
        "S" => "sleeping",
        "D" => "uninterruptible_sleep",
        "Z" => "zombie",
        "T" | "t" => "stopped",
        "I" => "idle",
        _ => "unknown",
    };
    let status = bounded_read(&format!("{path}/status")).ok()?;
    if real_uid(&status) != Some(uid) {
        return None;
    }
    let numeric = |key: &str| {
        let mut rows = status.lines().filter_map(|line| line.strip_prefix(key));
        let v = rows.next()?.trim().parse::<u64>().ok()?;
        if rows.next().is_some() {
            return None;
        }
        Some(v)
    };
    let threads = numeric("Threads:").filter(|v| *v > 0);
    let rss = mem_field(&status, "VmRSS");
    let swap = mem_field(&status, "VmSwap");
    let b = process(pid, uid)?;
    if b.start != start || b.name != name || b.parent != parent {
        return None;
    }
    let num = |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or_else(|| "null".into());
    let control = crate::control::plan(pid, start, parent, &name);
    let action = control
        .as_ref()
        .map(|(a, _, _)| quote(a))
        .unwrap_or_else(|| "null".into());
    let token = control
        .as_ref()
        .map(|(_, t, _)| quote(t))
        .unwrap_or_else(|| "null".into());
    let terminate_token = control
        .as_ref()
        .and_then(|(_, _, t)| t.as_ref())
        .map(|t| quote(t))
        .unwrap_or_else(|| "null".into());
    Some(format!("{{\"schema_version\":1,\"kind\":\"process_inspect\",\"pid\":{pid},\"ppid\":{parent},\"start_ticks\":{start},\"name\":{},\"state\":\"{state}\",\"threads\":{},\"rss_bytes\":{},\"swap_bytes\":{},\"operations_supported\":{},\"control_action\":{action},\"control_token\":{token},\"terminate_token\":{terminate_token}}}",quote(&name),num(threads),num(rss),num(swap),control.is_some()))
}

/// Parent links must survive two samples, remain in caller scope and point to an
/// older (or same-tick) process. Equal ticks alone do not prove identity.
fn observed_parent(
    p: &Process,
    a: &BTreeMap<u32, Process>,
    b: &BTreeMap<u32, Process>,
) -> Option<u32> {
    if p.parent == 0 || p.parent == p.pid {
        return None;
    }
    let old = a.get(&p.pid)?;
    let parent = b.get(&p.parent)?;
    let previous_parent = a.get(&p.parent)?;
    (old.start == p.start
        && old.parent == p.parent
        && previous_parent.start == parent.start
        && parent.start <= p.start)
        .then_some(parent.pid)
}
fn hierarchy(a: &BTreeMap<u32, Process>, b: &BTreeMap<u32, Process>, partial: bool) -> String {
    use std::collections::BTreeSet;
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut roots = Vec::new();
    for p in b.values() {
        match observed_parent(p, a, b) {
            Some(parent) => children.entry(parent).or_default().push(p.pid),
            None => roots.push(p.pid),
        }
    }
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    let mut unresolved = 0usize;
    let mut groups: BTreeMap<&str, (usize, usize, u64)> = BTreeMap::new();
    for p in b.values() {
        let group = groups.entry(&p.name).or_default();
        group.0 += 1;
        if let Some(bytes) = p.rss_kib.and_then(|n| n.checked_mul(1024)) {
            if let Some(sum) = group.2.checked_add(bytes) {
                group.1 += 1;
                group.2 = sum;
            }
        }
    }
    let mut stack: Vec<(u32, Option<u32>, usize)> =
        roots.iter().rev().map(|&pid| (pid, None, 0)).collect();
    let mut walk = |stack: &mut Vec<(u32, Option<u32>, usize)>| {
        while let Some((pid, parent, depth)) = stack.pop() {
            if !seen.insert(pid) {
                continue;
            }
            let p = &b[&pid];
            if parent.is_none() && p.parent != 0 {
                unresolved += 1;
            }
            let rss = p
                .rss_kib
                .and_then(|n| n.checked_mul(1024))
                .map(|n| n.to_string())
                .unwrap_or_else(|| "null".into());
            let linked = parent
                .map(|n| n.to_string())
                .unwrap_or_else(|| "null".into());
            rows.push(format!("{{\"pid\":{pid},\"ppid\":{},\"start_ticks\":{},\"observed_parent_pid\":{linked},\"depth\":{depth},\"name\":{},\"rss_bytes\":{rss}}}",p.parent,p.start,quote(&p.name)));
            if let Some(kids) = children.get(&pid) {
                stack.extend(
                    kids.iter()
                        .rev()
                        .map(|&child| (child, Some(pid), depth + 1)),
                );
            }
        }
    };
    walk(&mut stack);
    // Cycles in a non-atomic snapshot are not a valid hierarchy. Emit any
    // unvisited rows as detached roots, never invent an edge.
    let mut detached = 0;
    for p in b.values().filter(|p| !seen.contains(&p.pid)) {
        detached += 1;
        if p.parent != 0 {
            unresolved += 1;
        }
        let rss = p
            .rss_kib
            .and_then(|n| n.checked_mul(1024))
            .map(|n| n.to_string())
            .unwrap_or_else(|| "null".into());
        rows.push(format!("{{\"pid\":{},\"ppid\":{},\"start_ticks\":{},\"observed_parent_pid\":null,\"depth\":0,\"name\":{},\"rss_bytes\":{rss}}}",p.pid,p.parent,p.start,quote(&p.name)));
    }
    let mut group_rows = groups.into_iter().collect::<Vec<_>>();
    group_rows.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    let groups=group_rows.iter().map(|(name,(count,known,rss))|format!("{{\"name\":{},\"process_count\":{count},\"rss_known_count\":{known},\"known_rss_sum_bytes\":{}}}",quote(name),if *known==0{"null".into()}else{rss.to_string()})).collect::<Vec<_>>();
    format!("{{\"schema_version\":1,\"kind\":\"process_tree\",\"partial\":{},\"unresolved_parents\":{unresolved},\"grouping\":\"comm_label_not_application_identity\",\"rows\":[{}],\"groups\":[{}]}}",partial||detached>0,rows.join(","),groups.join(","))
}
pub fn process_tree() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let uid = super::scan::uid().ok()?;
    let (a, pa) = proc_sample(uid).ok()?;
    std::thread::sleep(Duration::from_millis(150));
    let (b, pb) = proc_sample(uid).ok()?;
    Some(hierarchy(&a, &b, pa || pb))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn core_hotplug_and_reset() {
        let a = cores("cpu0 1 0 1 8 0 0 0 0\ncpu2 1 0 1 8 0 0 0 0").unwrap();
        let b = cores("cpu0 2 0 2 16 0 0 0 0\ncpu1 1 0 1 8 0 0 0 0").unwrap();
        assert_eq!(
            core_rows(&a, &b),
            vec![
                "{\"cpu\":0,\"percent\":20.00}",
                "{\"cpu\":1,\"percent\":null}"
            ]
        );
        assert!(cores("cpu0 1 0 1 8 0 0 0 0\ncpu0 1 0 1 8 0 0 0 0").is_none());
        assert!(cores("cpu0 1 2").is_none());
    }
    #[test]
    fn memory_pressure_and_units() {
        assert_eq!(mem_field("Cached: 12 kB", "Cached"), Some(12288));
        assert_eq!(mem_field("Cached: 12 kB\nCached: 13 kB", "Cached"), None);
        assert_eq!(
            pressure("some avg10=4.20 avg60=1.0 avg300=0.0 total=4", "some"),
            Some(4.2)
        );
        for s in ["NaN", "inf", "-1", "101"] {
            assert_eq!(pressure(&format!("some avg10={s}"), "some"), None);
        }
    }
    #[test]
    fn process_identity_and_scope() {
        let s = "7 (a ) tricky) S 1 0 0 0 0 0 0 0 0 0 10 20 0 0 0 0 0 0 123";
        assert_eq!(proc_stat(s, 7), Some((1, 123, 30, "a ) tricky".into())));
        assert!(proc_stat(s, 8).is_none());
        assert_eq!(real_uid("Uid:\t1000\t1000\t1000\t1000"), Some(1000));
        assert!(real_uid("Uid: 1000 0 1000 1000").is_none());
        let mut a = BTreeMap::new();
        let mut b = BTreeMap::new();
        a.insert(
            7,
            Process {
                pid: 7,
                parent: 1,
                start: 1,
                ticks: 5,
                rss_kib: None,
                name: "x".into(),
            },
        );
        b.insert(
            7,
            Process {
                pid: 7,
                parent: 1,
                start: 2,
                ticks: 9,
                rss_kib: Some(1),
                name: "x".into(),
            },
        );
        assert!(proc_rows(&a, &b, Some(20))[0].contains("\"cpu_percent\":null"));
        b.get_mut(&7).unwrap().start = 1;
        assert!(proc_rows(&a, &b, Some(20))[0].contains("\"cpu_percent\":20.00"));
    }
    #[test]
    fn hierarchy_identity_and_cycles() {
        let make = |pid, parent, start| Process {
            pid,
            parent,
            start,
            ticks: 0,
            rss_kib: Some(1),
            name: "fixture".into(),
        };
        let a = BTreeMap::from([(1, make(1, 0, 1)), (2, make(2, 1, 2)), (3, make(3, 2, 3))]);
        let mut b = BTreeMap::from([(1, make(1, 0, 1)), (2, make(2, 1, 2)), (3, make(3, 2, 3))]);
        assert_eq!(observed_parent(&b[&2], &a, &b), Some(1));
        assert!(hierarchy(&a, &b, false).contains("\"depth\":2"));
        assert!(hierarchy(&a, &b, false).contains("\"process_count\":3"));
        b.get_mut(&1).unwrap().start = 4;
        assert_eq!(observed_parent(&b[&2], &a, &b), None);
        b.get_mut(&3).unwrap().parent = 99;
        assert_eq!(observed_parent(&b[&3], &a, &b), None);
        let cycle = BTreeMap::from([(1, make(1, 2, 1)), (2, make(2, 1, 1))]);
        let json = hierarchy(&cycle, &cycle, false);
        assert!(json.contains("\"partial\":true"));
        assert_eq!(json.matches("\"observed_parent_pid\":null").count(), 2);
    }
    #[test]
    fn hostile_names_are_plain_json() {
        assert_eq!(quote("a\"\\\n\u{202e}"), "\"a\\\"\\\\��\"");
    }
}
