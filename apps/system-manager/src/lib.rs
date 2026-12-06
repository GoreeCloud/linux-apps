//! Linux telemetry and guarded unprivileged process control. No shell or privilege escalation.
pub mod audit;
pub mod autostart;
mod capacity;
pub mod clean;
pub mod control;
pub mod diagnostics;
pub mod duplicates;
pub mod extended;
mod filesystems;
pub mod hardware;
#[cfg(target_os = "linux")]
pub mod packages;
pub mod scan;
pub mod services;
use std::fs::File;
use std::io::{self, Read};
use std::time::Duration;

const MAX_INPUT: u64 = 256 * 1024;
fn bounded_read(path: &str) -> io::Result<String> {
    let mut buf = Vec::new();
    File::open(path)?
        .take(MAX_INPUT + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_INPUT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "metric input exceeds limit",
        ));
    }
    String::from_utf8(buf).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuCounters([u64; 8]);

/// Linux /proc/stat: guest and guest_nice already included in user/nice.
pub fn parse_cpu(input: &str) -> Option<CpuCounters> {
    let mut fields = input.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    let mut values = [0; 8];
    for value in &mut values {
        *value = fields.next()?.parse().ok()?;
    }
    Some(CpuCounters(values))
}

/// Utilization excludes idle and iowait. Reset or no elapsed ticks is unavailable.
pub fn cpu_usage(before: CpuCounters, after: CpuCounters) -> Option<f64> {
    let mut delta = [0u64; 8];
    for (i, d) in delta.iter_mut().enumerate() {
        *d = after.0[i].checked_sub(before.0[i])?;
    }
    let total = delta.iter().try_fold(0u64, |sum, n| sum.checked_add(*n))?;
    if total == 0 {
        return None;
    }
    let idle = delta[3].checked_add(delta[4])?;
    Some((total.checked_sub(idle)? as f64 / total as f64) * 100.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_free_bytes: u64,
}
impl Memory {
    pub fn used_bytes(&self) -> u64 {
        self.total_bytes - self.available_bytes
    }
}
pub fn parse_memory(input: &str) -> Option<Memory> {
    let mut fields = [None; 4];
    for line in input.lines() {
        let (key, val) = match line.split_once(':') {
            Some(v) => v,
            None => continue,
        };
        let i = match key {
            "MemTotal" => 0,
            "MemAvailable" => 1,
            "SwapTotal" => 2,
            "SwapFree" => 3,
            _ => continue,
        };
        let mut parts = val.split_whitespace();
        let bytes = parts.next()?.parse::<u64>().ok()?.checked_mul(1024)?;
        if parts.next()? != "kB" || parts.next().is_some() || fields[i].is_some() {
            return None;
        }
        fields[i] = Some(bytes);
    }
    let m = Memory {
        total_bytes: fields[0]?,
        available_bytes: fields[1]?,
        swap_total_bytes: fields[2]?,
        swap_free_bytes: fields[3]?,
    };
    if m.total_bytes == 0
        || m.available_bytes > m.total_bytes
        || m.swap_free_bytes > m.swap_total_bytes
    {
        return None;
    }
    Some(m)
}

#[derive(Debug, Default)]
pub struct Snapshot {
    pub cpu_percent: Option<f64>,
    pub memory: Option<Memory>,
    pub uptime_seconds: Option<u64>,
}
pub fn parse_uptime(input: &str) -> Option<u64> {
    let token = input.split_whitespace().next()?;
    let (whole, fraction) = token.split_once('.')?;
    if whole.is_empty()
        || fraction.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    whole.parse().ok()
}

pub fn collect(sample_cpu: bool, sample_memory: bool, sample_uptime: bool) -> Snapshot {
    let cpu = || bounded_read("/proc/stat").ok().and_then(|s| parse_cpu(&s));
    let cpu_percent = if sample_cpu {
        let before = cpu();
        std::thread::sleep(Duration::from_millis(250));
        before.zip(cpu()).and_then(|(a, b)| cpu_usage(a, b))
    } else {
        None
    };
    Snapshot {
        cpu_percent,
        memory: if sample_memory {
            bounded_read("/proc/meminfo")
                .ok()
                .and_then(|s| parse_memory(&s))
        } else {
            None
        },
        uptime_seconds: if sample_uptime {
            bounded_read("/proc/uptime")
                .ok()
                .and_then(|s| parse_uptime(&s))
        } else {
            None
        },
    }
}
impl Snapshot {
    /// Numeric-only output avoids exposing hostname, users, commands, paths or secrets.
    pub fn json(&self) -> String {
        let cpu = self
            .cpu_percent
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "null".into());
        let memory = self.memory.map(|m| format!(
            "{{\"total_bytes\":{},\"available_bytes\":{},\"used_bytes\":{},\"swap_total_bytes\":{},\"swap_free_bytes\":{}}}",
            m.total_bytes, m.available_bytes, m.used_bytes(), m.swap_total_bytes, m.swap_free_bytes
        )).unwrap_or_else(|| "null".into());
        let uptime = self
            .uptime_seconds
            .map(|u| u.to_string())
            .unwrap_or_else(|| "null".into());
        format!("{{\"schema_version\":1,\"scope\":\"linux_procfs\",\"cpu_percent\":{cpu},\"memory\":{memory},\"uptime_seconds\":{uptime}}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MEM: &str =
        "MemTotal: 1000 kB\nMemAvailable: 400 kB\nSwapTotal: 200 kB\nSwapFree: 100 kB\n";
    #[test]
    fn cpu_delta_and_guest() {
        let a = parse_cpu("cpu 10 0 10 20 5 0 0 0 0 0").unwrap();
        let b = parse_cpu("cpu 30 0 20 35 10 0 0 0 15 0").unwrap();
        assert_eq!(cpu_usage(a, b), Some(60.0));
        assert_eq!(cpu_usage(b, a), None);
        assert_eq!(cpu_usage(a, a), None);
    }
    #[test]
    fn cpu_invalid() {
        assert_eq!(parse_cpu("cpu0 1 2 3 4 5 6 7 8"), None);
        assert_eq!(parse_cpu("cpu 1 2 3"), None);
        assert_eq!(parse_cpu("cpu 1 2 3 4 5 6 7 -8"), None);
        assert_eq!(
            cpu_usage(CpuCounters([0; 8]), CpuCounters([u64::MAX; 8])),
            None
        );
    }
    #[test]
    fn memory_values() {
        let m = parse_memory(MEM).unwrap();
        assert_eq!(m.total_bytes, 1_024_000);
        assert_eq!(m.used_bytes(), 614_400);
        assert_eq!(m.swap_free_bytes, 102_400);
    }
    #[test]
    fn invalid_memory() {
        assert!(parse_memory(&MEM.replace("400 kB", "2000 kB")).is_none());
        assert!(parse_memory(&MEM.replace("400 kB", "400 MB")).is_none());
        assert!(parse_memory(&MEM.replace("1000 kB", "18446744073709551615 kB")).is_none());
        assert!(parse_memory(&MEM.replace("MemAvailable", "Ignored")).is_none());
        assert!(parse_memory(&format!("{MEM}MemTotal: 1000 kB\n")).is_none());
        assert!(parse_memory(&MEM.replace("SwapFree: 100", "SwapFree: 300")).is_none());
    }
    #[test]
    fn uptime_and_null() {
        assert_eq!(parse_uptime("123.45 0.00"), Some(123));
        assert_eq!(parse_uptime("-1.0"), None);
        assert_eq!(parse_uptime("1e3.0"), None);
        assert_eq!(parse_uptime("1."), None);
        assert_eq!(Snapshot::default().json(), "{\"schema_version\":1,\"scope\":\"linux_procfs\",\"cpu_percent\":null,\"memory\":null,\"uptime_seconds\":null}");
    }
}
