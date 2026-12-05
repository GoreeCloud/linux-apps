//! Read-only kernel hardware observations. No identifiers such as serials, MACs or IPs.
use super::bounded_read;
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    time::{Duration, Instant},
};
const CAP: usize = 128;
fn read(path: &Path) -> Option<String> {
    bounded_read(path.to_str()?)
        .ok()
        .map(|s| s.trim().to_owned())
}
fn number(path: &Path) -> Option<u64> {
    read(path)?.parse().ok()
}
fn val(n: Option<u64>) -> String {
    n.map(|v| v.to_string()).unwrap_or_else(|| "null".into())
}
fn text(s: &str) -> String {
    // Accept only non-sensitive, ASCII kernel labels; no control or escape sequences.
    if s.is_empty()
        || s.len() > 64
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_- .".contains(&b))
    {
        return "\"unknown\"".into();
    }
    format!("\"{s}\"")
}
fn entries(root: &Path, prefix: &str, digits: bool) -> (Vec<std::path::PathBuf>, bool, bool) {
    let Ok(iter) = fs::read_dir(root) else {
        return (vec![], false, false);
    };
    let mut paths = Vec::new();
    let mut partial = false;
    for (i, e) in iter.enumerate() {
        if i >= CAP {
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
        let Some(suffix) = name.strip_prefix(prefix) else {
            continue;
        };
        if digits && (suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        paths.push(e.path());
    }
    paths.sort();
    (paths, true, partial)
}
fn percent(n: Option<u64>) -> Option<u64> {
    n.filter(|v| *v <= 100)
}
fn temp(path: &Path) -> String {
    read(path)
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|n| (-100_000..=250_000).contains(n))
        .map(|n| format!("{:.3}", n as f64 / 1000.0))
        .unwrap_or_else(|| "null".into())
}
fn pci_id(path: &Path) -> String {
    read(path)
        .filter(|s| {
            s.len() == 6 && s.starts_with("0x") && s[2..].bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map(|s| format!("\"{s}\""))
        .unwrap_or_else(|| "null".into())
}
fn hardware_from(root: &Path) -> String {
    let (powers, ps, pp) = entries(&root.join("power_supply"), "", false);
    let batteries=powers.iter().filter(|p|read(&p.join("type")).as_deref()==Some("Battery")).enumerate().map(|(i,p)|{
        let status=read(&p.join("status")).filter(|s|matches!(s.as_str(),"Charging"|"Discharging"|"Not charging"|"Full"|"Unknown")).unwrap_or_else(||"Unknown".into());
        format!("{{\"index\":{},\"capacity_percent\":{},\"status\":{},\"cycle_count\":{},\"energy_now_uwh\":{},\"energy_full_uwh\":{},\"energy_design_uwh\":{}}}",i+1,val(percent(number(&p.join("capacity")))),text(&status),val(number(&p.join("cycle_count"))),val(number(&p.join("energy_now"))),val(number(&p.join("energy_full"))),val(number(&p.join("energy_full_design"))))
    }).collect::<Vec<_>>();
    let (zones, ts, tp) = entries(&root.join("thermal"), "thermal_zone", true);
    let thermals = zones
        .iter()
        .enumerate()
        .map(|(i, p)| {
            format!(
                "{{\"index\":{},\"type\":{},\"celsius\":{}}}",
                i + 1,
                text(&read(&p.join("type")).unwrap_or_default()),
                temp(&p.join("temp"))
            )
        })
        .collect::<Vec<_>>();
    let (cards, gs, gp) = entries(&root.join("drm"), "card", true);
    let gpus=cards.iter().enumerate().map(|(i,p)|{
        let d=p.join("device");
        let total=number(&d.join("mem_info_vram_total"));let used=number(&d.join("mem_info_vram_used")).filter(|u|total.is_none_or(|t|*u<=t));
        format!("{{\"index\":{},\"vendor_id\":{},\"device_id\":{},\"busy_percent\":{},\"vram_total_bytes\":{},\"vram_used_bytes\":{}}}",i+1,pci_id(&d.join("vendor")),pci_id(&d.join("device")),val(percent(number(&d.join("gpu_busy_percent")))),val(total),val(used))
    }).collect::<Vec<_>>();
    format!("{{\"schema_version\":1,\"kind\":\"hardware_status\",\"partial\":{},\"power_available\":{ps},\"thermal_available\":{ts},\"gpu_available\":{gs},\"batteries\":[{}],\"thermal_zones\":[{}],\"gpus\":[{}]}}",pp||tp||gp,batteries.join(","),thermals.join(","),gpus.join(","))
}
pub fn hardware() -> Option<String> {
    cfg!(target_os = "linux").then(|| hardware_from(Path::new("/sys/class")))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counters {
    rx: u64,
    tx: u64,
}
fn parse_net(input: &str) -> Option<(BTreeMap<String, Counters>, bool)> {
    let mut out = BTreeMap::new();
    let mut partial = false;
    let mut lines = input.lines();
    if !lines.next()?.contains("Receive") || !lines.next()?.contains("bytes") {
        return None;
    }
    for (i, line) in lines.enumerate() {
        if i >= CAP {
            partial = true;
            break;
        }
        let Some((name, raw)) = line.split_once(':') else {
            partial = true;
            continue;
        };
        let name = name.trim();
        if name.is_empty()
            || name.len() > 15
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        {
            partial = true;
            continue;
        }
        let Some(values) = raw
            .split_whitespace()
            .map(|s| s.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()
        else {
            partial = true;
            continue;
        };
        if values.len() != 16 {
            partial = true;
            continue;
        }
        if out
            .insert(
                name.to_owned(),
                Counters {
                    rx: values[0],
                    tx: values[8],
                },
            )
            .is_some()
        {
            return None;
        }
    }
    Some((out, partial))
}
fn rate(old: u64, new: u64, seconds: f64) -> Option<u64> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    let rate = new.checked_sub(old)? as f64 / seconds;
    (rate.is_finite() && rate < (u64::MAX as f64)).then(|| rate.round() as u64)
}
type NetworkSample = BTreeMap<String, (u64, Counters)>;
fn net_sample() -> Option<(NetworkSample, bool)> {
    let (rows, mut partial) = parse_net(&bounded_read("/proc/net/dev").ok()?)?;
    let mut output = BTreeMap::new();
    for (name, counters) in rows {
        if let Some(id) =
            number(&Path::new("/sys/class/net").join(&name).join("ifindex")).filter(|n| *n > 0)
        {
            output.insert(name, (id, counters));
        } else {
            partial = true;
        }
    }
    Some((output, partial))
}
pub fn network() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let start = Instant::now();
    let (a, pa) = net_sample()?;
    std::thread::sleep(Duration::from_millis(300));
    let (b, pb) = net_sample()?;
    let sec = start.elapsed().as_secs_f64();
    let rows=b.iter().enumerate().map(|(i,(name,(id,c)))|{
        let old=a.get(name).filter(|(old_id,_)|old_id==id).map(|(_,v)|v);
        format!("{{\"index\":{},\"loopback\":{},\"rx_bytes\":{},\"tx_bytes\":{},\"rx_bytes_per_second\":{},\"tx_bytes_per_second\":{}}}",i+1,name=="lo",c.rx,c.tx,val(old.and_then(|v|rate(v.rx,c.rx,sec))),val(old.and_then(|v|rate(v.tx,c.tx,sec))))
    }).collect::<Vec<_>>();
    let changed = a.len() != b.len()
        || a.iter()
            .any(|(name, (id, _))| b.get(name).is_none_or(|(other, _)| other != id));
    Some(format!("{{\"schema_version\":1,\"kind\":\"network_status\",\"partial\":{},\"sample_ms\":{},\"rows\":[{}]}}",pa||pb||changed,(sec*1000.0).round() as u64,rows.join(",")))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn net_counters_and_resets() {
        let input="Inter-| Receive | Transmit\n face |bytes packets|bytes packets\n eth0: 100 1 0 0 0 0 0 0 200 1 0 0 0 0 0 0\n";
        let (v, p) = parse_net(input).unwrap();
        assert!(!p);
        assert_eq!(v["eth0"], Counters { rx: 100, tx: 200 });
        assert_eq!(rate(100, 200, 0.5), Some(200));
        assert_eq!(rate(200, 100, 1.0), None);
        assert_eq!(rate(1, 2, 0.0), None);
        assert!(parse_net(&format!(
            "{input} eth0: 100 1 0 0 0 0 0 0 200 1 0 0 0 0 0 0"
        ))
        .is_none());
        assert!(parse_net("bad\nbad\n").is_none());
        assert!(parse_net(&format!("{input} bad/path: 1")).unwrap().1);
    }
    #[test]
    fn safe_labels_and_missing_sources() {
        assert_eq!(text("Charging"), "\"Charging\"");
        assert_eq!(text("bad\nlabel"), "\"unknown\"");
        assert_eq!(percent(Some(101)), None);
        assert_eq!(percent(Some(0)), Some(0));
        let missing = hardware_from(Path::new("/proc/self/fd/999999"));
        assert!(missing.contains("\"power_available\":false"));
        assert!(missing.contains("\"gpus\":[]"));
    }
}
