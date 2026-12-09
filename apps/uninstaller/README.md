# GoreeCloud Uninstaller

Independent native Linux application, development preview 0.1.0-dev.15. MIT; no third-party Rust dependencies.

## Implemented source

The dependency-free `gc-package-inventory` dev.3 library now owns the dpkg, Flatpak, Snap, RPM and Pacman metadata parsers and fixed local collectors. Uninstaller maps shared dpkg metadata into its unchanged local protection and preview policy. The dpkg observation checks the root-controlled fixed file and bounded read identity/change metadata; missing versus unavailable evidence is reported by the shared collector. Dependency relationship analysis still reads its own raw status snapshot and reuses the shared metadata parser. The shared library is admitted to protected main; the six-scope System Manager workspace migration is separately qualified. The local installer verifies committed shared library blobs as part of the application source closure.

- Bounded read-only Debian-family dpkg status inventory; exact package/architecture identities, version, reported installed KiB, conservative protected/held markers.
- Deterministic listing and inspection; schema-versioned JSON; ambiguous multiarch name rejection.
- Removal preflight is inspection only. By default it does not call APT. Explicit `--simulate-apt` invokes the native unprivileged, no-download APT simulation and checks the reported removal records against current installed identities and versions. It rejects protected targets, mismatches, unsupported transaction actions, ambiguous architectures, missing or inconsistent summaries, timeout and changed inventory. Affected protected packages mark the preview blocked. No preview authorizes execution; the simulation is not lock-bound or sufficient to authorize a future transaction. No purge, autoremove, root operation, network, telemetry or filesystem mutation.

```sh
cargo build --locked --offline
cargo test --locked --offline
target/debug/gc-uninstaller --version
target/debug/gc-uninstaller apps list --format json
target/debug/gc-uninstaller apps catalog --format json
target/debug/gc-uninstaller services list --format json
target/debug/gc-uninstaller apps launchers --format json
target/debug/gc-uninstaller dependencies <installed-name:architecture> --format json
target/debug/gc-uninstaller scan <installed-name:architecture> --format json
target/debug/gc-uninstaller apps inspect <installed-name:architecture> --format json
target/debug/gc-uninstaller remove <installed-name:architecture> --dry-run
target/debug/gc-uninstaller remove <installed-name:architecture> --dry-run --simulate-apt
```

Use actual installed identity from local list, not placeholder text. Keep private inventory local. The dpkg reader is not a complete application catalog: packages can include libraries and background services; the original list/inspect API remains dpkg-only. The explicit catalog enumerates dpkg, default user/system Flatpak applications and active Snap revisions, with per-source status and unique scoped IDs. Draft RPM and Pacman inventory adapters add two source statuses. Their fixed local query candidates run only on exact Fedora (SQLite system RPM database) and Arch (system Pacman local database) identities, respectively, with an unprivileged process and expected root-owned database objects. Installed tools on another distribution report unavailable, not observed-empty. RPM entries preserve name, architecture, epoch, version and release; Pacman query rows preserve name/version and mark architecture unknown. Both reject malformed or duplicate rows; nonzero queries, including ambiguous empty Pacman results, are unavailable. No removal, dependency solver, privilege elevation, remote database, repository synchronization or foreign host package installation. Native Fedora/Arch query and desktop acceptance remain pending. Non-dpkg sources are inventory only; sizes, protection and held metadata are unknown. Named Flatpak installations, runtimes, alternate XDG roots, inactive Snap revisions and other managers are not covered. An unavailable source is not an empty source. No network downloads or package mutations. Installed size is package metadata, not reclaimable bytes. The preliminary protection classification is not sufficient for executing removal. A failed read or invalid metadata fails closed; this is not a lock-bound snapshot.

## DeepScan: recorded package evidence

Opt-in scan of an installed dpkg identity uses fixed read-only dpkg-query manifest and conffile queries. Classifies recorded configuration, desktop entries, icons, executable locations, MIME and service integration; merges duplicate evidence between sources, not within a malformed source. Reports obsolete configuration records and explicit uncertainty. Paths are not opened, stat-ed, traversed or deleted. Recorded paths may be directories, shared or absent; classification is not proof of file type, existence or exclusive ownership. No personal data discovery, residual discovery or reclaimable-space estimate yet. The desktop exposes the evidence with category counts and bounded list. Other managers are not supported for DeepScan yet.

## Dependency intelligence: declared relationships

Read-only dpkg status snapshot with exact installed identity; records Depends, Pre-Depends, Recommends, Suggests and Provides, preserving alternatives and version expressions. Name/provider index identifies installed candidate identities and reverse reference groups. Candidate names are not resolved satisfiers: version and architecture constraints, Multi-Arch semantics, conflicts, automatic/manual marks, transitive graph and orphan analysis remain unimplemented. Counts are relationship groups, not unique dependent packages. Raw snapshot checked before/after; not lock-bound. Desktop direct/reverse inspector is metadata only. APT simulation remains separate and does not authorize execution.

## DeepScan: opt-in system metadata

Use `gc-uninstaller scan NAME:ARCH --observe-system --format json`. Linux x86-64/aarch64 openat2 O_PATH descriptors, root-relative beneath/no symlink/no magic link/no mount crossing constraints, only /usr/bin, /usr/sbin, /usr/lib, /usr/libexec, /usr/share and /etc package-record paths. Bounded to 2,048 probes and 64 exact native ownership lookups; records outside scope, absent, refused, unavailable and unsupported remain distinct. No file contents, recursive scans, personal paths, inferred exclusive ownership, total reclaimable size or cleanup permission. Directory/shared-link/multiple-owner evidence is conservative; sizes are observations, not deletion estimates. Default manifest-only mode unchanged. Kernel/architecture without supported openat2 fails closed; never falls back to symlink-following traversal.

## Application intelligence: system launcher evidence

Opt-in system desktop-entry metadata from regular root-owned, non-writable files in /usr/share/applications only; bounded reads, no symlinks, main-section Name, Categories, theme icon name, visibility/restriction flags, exact dpkg ownership-record matching. No Exec interpretation, launching, icon file decoding, user directory scan, desktop visibility resolution or guaranteed exclusive file ownership. Hidden/restricted rows excluded by default from the native Applications dialog; selecting a matched row inspects its package. Unmatched records remain inspection-only. User, Flatpak/Snap exports and other OS launchers are not covered.

## Service intelligence

Read-only systemd system service/socket/timer file and loaded-state inventory using fixed bounded systemctl queries; independent source states distinguish unavailable from empty. Exact unit basename associations from dpkg records under /usr/lib/systemd/system and /lib/systemd/system are candidates only; aliases, overrides, effective ownership, user services, logs, PIDs, ports, runtime dependencies and service control are not qualified. The desktop Services dialog filters by unit type and search; uniquely associated installed package candidates can be inspected. No start/stop/enable/disable or daemon reload.

## Native desktop candidate

Qt Quick 6.12.0 workspace with searchable, sortable package list, protected filtering, details and opt-in removal simulation. Unprivileged asynchronous fixed-command bridge validates JSON, selected identity and non-execution flags. Offline GC UI alpha token snapshot. Build after the Rust release binary:

```sh
cargo build --release --locked --offline
cmake -S ui -B build-ui -DCMAKE_PREFIX_PATH=/path/to/Qt/6.12.0/gcc_64 -DGC_UNINSTALLER_CLI="$PWD/target/release/gc-uninstaller"
cmake --build build-ui --parallel 2
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software build-ui/goreecloud-uninstaller --self-test
```

Native visual, accessibility, distro and packaging gates remain. No install or release claimed.

## Next gates

Further qualify the APT preview across representative distributions; require manager locks, complete protected resource policy, typed authorization, recovery, and disposable-VM tests before any mutation. Qualify draft RPM/Pacman inventory on native distributions; add AppImage adapters and qualify Flatpak/Snap dependency previews, native desktop acceptance, DeepScan, services, recovery, and MIPS qualification. No release or installation claimed.

## Local development deployment

After reviewing the exact commit and passing local build and CI qualification, use `python3 apps/uninstaller/scripts/deploy-local.py --commit FULL_SHA --build-dir /absolute/path/to/qualified/ui-build` from the repository root. The installer verifies committed source blobs, stages both executables in a private versioned release directory, verifies copies and repeats the offscreen self-test before switching the current symlink. It refuses unrelated files or root execution, retains the previous release, adds per-user CLI and desktop entrypoints, and does not download or build code. This is a developer channel, not an official signed release. Existing Qt SDK is retained.

## Installed launch-path qualification

The native backend resolves the actual Linux running image via /proc/self/exe; only its exact regular sibling CLI is accepted, not a CLI symlink or PATH lookup. An invocation alias can no longer redirect sibling resolution. Qualification runs through an alias with both GUI and CLI symlinks, and deployment checks the installed entrypoint after promotion with rollback on failure. Native rounded controls reuse the checked-in GoreeCloud UI semantic and radius tokens. No execution authorization.

## Launcher resilience

Ownership queries retry once only on GNU timeout exit 124 (8-second deadline plus 1-second kill grace per attempt). Other failures do not retry. Trusted system desktop metadata remains visible with ownership_state timed_out or unavailable, zero matches and null package IDs; no unsafe-directory fallback, launch, or package navigation without an observed matching inventory identity. A complete qualification still requires observed ownership. The Applications dialog exposes Retry and explicit degraded-state explanations.

## Deterministic launcher fault qualification

Run python3 scripts/test-launcher-faults.py /absolute/path/to/qualified/ui-build/goreecloud-uninstaller. The test copies only the GUI to private temporary directories and creates explicit synthetic companion responses; it never replaces the installed CLI, touches host package databases, or weakens live qualification. The actual QML dialog, warning, navigation predicate and delegate enabled state are exercised for observed ownership, timeouts, unavailable ownership, stale catalog matches and contradictory evidence.
