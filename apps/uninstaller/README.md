# GoreeCloud Uninstaller

Independent native Linux application, development preview 0.1.0-dev.1. MIT; no third-party Rust dependencies.

## Implemented source

- Bounded read-only Debian-family dpkg status inventory; exact package/architecture identities, version, reported installed KiB, conservative protected/held markers.
- Deterministic listing and inspection; schema-versioned JSON; ambiguous multiarch name rejection.
- Removal preflight is inspection only. It does not call APT, simulate a transaction, calculate reclaimable space, or authorize removal. No purge, autoremove, root operation, network, telemetry or filesystem mutation.

```sh
cargo build --locked --offline
cargo test --locked --offline
target/debug/gc-uninstaller --version
target/debug/gc-uninstaller apps list --format json
target/debug/gc-uninstaller apps inspect <installed-name:architecture> --format json
target/debug/gc-uninstaller remove <installed-name:architecture> --dry-run
```

Use actual installed identity from local list, not placeholder text. Keep private inventory local. The dpkg reader is not a complete application catalog: packages can include libraries and background services; other sources are not enumerated. Installed size is package metadata, not reclaimable bytes. The preliminary protection classification is not sufficient for executing removal. A failed read or invalid metadata fails closed; this is not a lock-bound snapshot.

## Next gates

Qualify native APT solver preview with exact transaction impact, manager locks, protected resource policy, typed authorization, and disposable-VM tests before any mutation. Add RPM/Pacman/Flatpak/Snap/AppImage adapters, Qt Quick 6.12.0 desktop UI using verified GoreeCloud UI, DeepScan, services, recovery, and MIPS qualification. No release or installation claimed.
