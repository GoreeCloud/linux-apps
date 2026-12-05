# GoreeCloud Uninstaller

Independent native Linux application, development preview 0.1.0-dev.2. MIT; no third-party Rust dependencies.

## Implemented source

- Bounded read-only Debian-family dpkg status inventory; exact package/architecture identities, version, reported installed KiB, conservative protected/held markers.
- Deterministic listing and inspection; schema-versioned JSON; ambiguous multiarch name rejection.
- Removal preflight is inspection only. By default it does not call APT. Explicit `--simulate-apt` invokes the native unprivileged, no-download APT simulation and checks the reported removal records against current installed identities and versions. It rejects protected targets, mismatches, unsupported transaction actions, ambiguous architectures, missing or inconsistent summaries, timeout and changed inventory. Affected protected packages mark the preview blocked. No preview authorizes execution; the simulation is not lock-bound or sufficient to authorize a future transaction. No purge, autoremove, root operation, network, telemetry or filesystem mutation.

```sh
cargo build --locked --offline
cargo test --locked --offline
target/debug/gc-uninstaller --version
target/debug/gc-uninstaller apps list --format json
target/debug/gc-uninstaller apps inspect <installed-name:architecture> --format json
target/debug/gc-uninstaller remove <installed-name:architecture> --dry-run
target/debug/gc-uninstaller remove <installed-name:architecture> --dry-run --simulate-apt
```

Use actual installed identity from local list, not placeholder text. Keep private inventory local. The dpkg reader is not a complete application catalog: packages can include libraries and background services; other sources are not enumerated. Installed size is package metadata, not reclaimable bytes. The preliminary protection classification is not sufficient for executing removal. A failed read or invalid metadata fails closed; this is not a lock-bound snapshot.

## Next gates

Further qualify the APT preview across representative distributions; require manager locks, complete protected resource policy, typed authorization, recovery, and disposable-VM tests before any mutation. Add RPM/Pacman/Flatpak/Snap/AppImage adapters, Qt Quick 6.12.0 desktop UI using verified GoreeCloud UI, DeepScan, services, recovery, and MIPS qualification. No release or installation claimed.
