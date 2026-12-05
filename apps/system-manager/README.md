# GoreeCloud System Manager

0.1.0-dev foundation candidate. Native Linux desktop product under development; this increment implements a Rust read-only engine and CLI, not the Qt Quick desktop application.

Build with existing Rust 1.85+ on Linux: `cargo test --locked --offline`, `cargo build --locked --offline` from this component. Run `target/debug/gc-system --help`, `target/debug/gc-system status --json`, `target/debug/gc-system cpu status`, or `target/debug/gc-system memory status`.

CPU is a 250 ms aggregate procfs delta, excluding idle and iowait; guest counters are not added twice. Memory uses MemAvailable, not free alone; units are bytes in JSON and MiB in text. Uptime truncates fractional seconds. Scope is the visible Linux procfs, not cgroup-adjusted capacity. Unavailable or unrequested metrics are null; a missing requested metric exits 1, invalid command exits 2. No telemetry transmission, history, host identifiers, process arguments, privileged operations, external crate dependencies or installation.

Planned: approved Qt Quick 6.12.0 and verified GC UI integration, typed native bridge, per-core/task views, storage, safer cleaning, packaging and MIPS qualification. No API/MCP, cleanup or management action is available yet. No release or Stable claim. Root MIT license covers original code.

## Extended observation candidate

`target/debug/gc-system cpu cores --json`, `memory pressure --json`, `process list --json`, and `storage list --json` use bounded read-only kernel files. CPU cores use counter deltas; CPU share per process is a percentage of all logical CPU ticks, not per-core normalization. Only processes whose sampled real/effective/saved/fs UID matches the caller are listed. Process names may contain private information; local display only, no command line or environment. Names sanitize control and bidi characters; process sampling is best effort, not an authorization primitive. RSS double-counts shared pages between processes. Missing/reset CPU deltas are null. Memory detail fields overlap and must not be summed; PSI avg10 is a percent of time stalled. Block capacities are 512-byte sector counts, not filesystem free space; devices and partitions may overlap. No SMART, mount or deletion operations. Enumerations capped at 4096 entries with partial flag on enumeration errors/cap; permission-denied/exited processes may be omitted. No remote listener.

## Native desktop candidate

Qt Quick 6.12.0 exact baseline; Qt C++ asynchronous bridge invokes only the adjacent reviewed gc-system executable with fixed read-only argument vectors (no shell). QML uses source-derived candidate tokens from gc-ui and plain-text rows. From this component, build Rust first with `cargo build --release --locked --offline`, then configure `cmake -S ui -B build-ui -DCMAKE_PREFIX_PATH=/path/to/Qt/6.12.0/gcc_64 -DGC_SYSTEM_CLI="$PWD/target/release/gc-system"`, then `cmake --build build-ui --parallel 2`. Run `build-ui/goreecloud-system-manager` as an ordinary user. Native candidate not yet accepted, packaged or installed. Qt LGPL/GPL/commercial distribution obligations require review; no Qt SDK bundled here. No production integration or elevated operations.
