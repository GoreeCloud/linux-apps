# GoreeCloud shared package inventory

Dependency-free Rust library for bounded, read-only parsing of Flatpak, Snap, RPM and Pacman inventory evidence and exact os-release identity. Extracted from the existing Uninstaller catalog; no duplicate production parser remains. It accepts strings produced by a separately reviewed collector, never runs executables or accesses databases, and has no package transaction or authorization API. Unknown architecture stays unknown. A parser result is not a complete, native, lock-bound or trusted system inventory. Consumers must independently qualify the source, query status, diagnostics, identity and scope. Uninstaller retains its existing fixed native-distribution query gates and JSON schema. System Manager runtime integration and native Fedora/Arch qualification remain pending.

Run `cargo test --manifest-path libs/package-inventory/Cargo.toml --locked --offline` from repository root. No network or package mutation.
