# GoreeCloud System Manager

0.1.0-dev foundation candidate. Native Linux desktop product under development; this increment implements a Rust read-only engine and CLI, not the Qt Quick desktop application.

Build with existing Rust 1.85+ on Linux: `cargo test --locked --offline`, `cargo build --locked --offline` from this component. Run `target/debug/gc-system --help`, `target/debug/gc-system status --json`, `target/debug/gc-system cpu status`, or `target/debug/gc-system memory status`.

CPU is a 250 ms aggregate procfs delta, excluding idle and iowait; guest counters are not added twice. Memory uses MemAvailable, not free alone; units are bytes in JSON and MiB in text. Uptime truncates fractional seconds. Scope is the visible Linux procfs, not cgroup-adjusted capacity. Unavailable or unrequested metrics are null; a missing requested metric exits 1, invalid command exits 2. No telemetry transmission, history, host identifiers, process arguments, privileged operations, external crate dependencies or installation.

Planned: approved Qt Quick 6.12.0 and verified GC UI integration, typed native bridge, per-core/task views, storage, safer cleaning, packaging and MIPS qualification. No API/MCP, cleanup or management action is available yet. No release or Stable claim. Root MIT license covers original code.
