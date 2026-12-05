//! Local, rule-based observations, not a health score or sustained-load diagnosis.
use super::{bounded_read, collect, Memory};
use std::time::Instant;
#[derive(Clone, Copy)]
struct Rule {
    id: &'static str,
    source: &'static str,
    window: &'static str,
    comparison: &'static str,
    threshold: f64,
    action: &'static str,
}
const RULES: [Rule; 5] = [
    Rule {
        id: "cpu_busy",
        source: "proc_stat",
        window: "single_250ms_sample",
        comparison: "gte",
        threshold: 90.0,
        action:
            "Review CPU-heavy processes; repeat sampling before concluding sustained saturation.",
    },
    Rule {
        id: "memory_available",
        source: "proc_meminfo",
        window: "point_in_time",
        comparison: "lte",
        threshold: 10.0,
        action: "Review memory-heavy applications and repeat observations.",
    },
    Rule {
        id: "swap_used",
        source: "proc_meminfo",
        window: "point_in_time",
        comparison: "gte",
        threshold: 80.0,
        action: "Review memory pressure; swap allocation alone does not establish active swapping.",
    },
    Rule {
        id: "memory_stall_some",
        source: "proc_pressure_memory",
        window: "kernel_avg10",
        comparison: "gte",
        threshold: 10.0,
        action: "Review memory pressure and application responsiveness.",
    },
    Rule {
        id: "memory_stall_full",
        source: "proc_pressure_memory",
        window: "kernel_avg10",
        comparison: "gte",
        threshold: 2.0,
        action: "Check for repeated full memory stalls; review memory-intensive applications.",
    },
];
fn ratio(n: u64, d: u64) -> Option<f64> {
    if d == 0 || n > d {
        return None;
    }
    Some(100.0 * n as f64 / d as f64)
}
fn memory_metrics(m: Option<Memory>) -> (Option<f64>, Option<f64>) {
    let Some(m) = m else {
        return (None, None);
    };
    (
        ratio(m.available_bytes, m.total_bytes),
        m.swap_total_bytes
            .checked_sub(m.swap_free_bytes)
            .and_then(|used| ratio(used, m.swap_total_bytes)),
    )
}
fn row(rule: Rule, value: Option<f64>) -> String {
    let value = value.filter(|v| v.is_finite() && (0.0..=100.0).contains(v));
    let state = match value {
        None => "unknown",
        Some(v)
            if (rule.comparison == "gte" && v >= rule.threshold)
                || (rule.comparison == "lte" && v <= rule.threshold) =>
        {
            "review"
        }
        Some(_) => "not_triggered",
    };
    let metric = value
        .map(|v| format!("{v:.4}"))
        .unwrap_or_else(|| "null".into());
    format!("{{\"id\":\"{}\",\"source\":\"{}\",\"window\":\"{}\",\"comparison\":\"{}\",\"threshold_percent\":{},\"value_percent\":{},\"state\":\"{state}\",\"suggestion\":\"{}\"}}",rule.id,rule.source,rule.window,rule.comparison,rule.threshold,metric,rule.action)
}
pub fn diagnose() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let start = Instant::now();
    let sample = collect(true, true, false);
    let (available, swap) = memory_metrics(sample.memory);
    let psi = bounded_read("/proc/pressure/memory").ok();
    let metrics = [
        sample.cpu_percent,
        available,
        swap,
        psi.as_deref()
            .and_then(|s| super::extended::pressure(s, "some")),
        psi.as_deref()
            .and_then(|s| super::extended::pressure(s, "full")),
    ];
    let rows = RULES
        .iter()
        .zip(metrics)
        .map(|(r, v)| row(*r, v))
        .collect::<Vec<_>>();
    Some(format!("{{\"schema_version\":1,\"kind\":\"diagnostics\",\"policy_version\":1,\"elapsed_ms\":{},\"history_available\":false,\"rows\":[{}]}}",start.elapsed().as_millis(),rows.join(",")))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threshold_and_unknown() {
        assert!(row(RULES[0], Some(90.0)).contains("\"state\":\"review\""));
        assert!(row(RULES[0], Some(89.9)).contains("\"state\":\"not_triggered\""));
        assert!(row(RULES[1], Some(10.0)).contains("\"state\":\"review\""));
        assert!(row(RULES[1], Some(10.1)).contains("\"state\":\"not_triggered\""));
        for v in [None, Some(f64::NAN), Some(-1.0), Some(101.0)] {
            assert!(row(RULES[0], v).contains("\"state\":\"unknown\""));
        }
    }
    #[test]
    fn no_swap_is_unknown() {
        assert_eq!(
            memory_metrics(Some(Memory {
                total_bytes: 100,
                available_bytes: 20,
                swap_total_bytes: 0,
                swap_free_bytes: 0
            })),
            (Some(20.0), None)
        );
        assert_eq!(memory_metrics(None), (None, None));
    }
}
