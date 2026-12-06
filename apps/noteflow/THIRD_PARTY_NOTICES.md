# Dependency qualification — initial candidate

First-party source: MIT under monorepo root LICENSE. rusqlite 0.41.0 MIT (https://github.com/rusqlite/rusqlite/tree/v0.41.0), bundled libsqlite3-sys must resolve to 0.39.1 or later for the patched SQLite 3.54.1 release; RUSTSEC-2026-0459 (https://rustsec.org/advisories/RUSTSEC-2026-0459) affects earlier bundled versions. SQLite public-domain upstream; verify exact lock and bundled version before release. Rust minimum 1.89 due to upstream. serde / serde_json (MIT OR Apache-2.0) used for structured CLI output. Review all exact transitive dependency licenses and advisories before package distribution. No Qt, model weights or external note application source copied in this increment. Full source/dependency audit, SBOM, distribution notices and Qt licensing remain open; no third-party package release approval.

## Exact candidate review
- Cargo.lock resolves rusqlite 0.41.0, libsqlite3-sys 0.39.1, SQLite 3.54.1 (runtime version asserted by test). Reviewed installed upstream source declarations for SQLITE_OPEN_NOFOLLOW, busy_timeout and transaction_with_behavior. RustSec advisory version range excluded by resolved bundled SQLite. Not a comprehensive vulnerability audit.
- GC UI neutral light semantic colors and spacing/radius roles from https://github.com/GoreeCloud/gc-ui/blob/main/tokens/gc.tokens.json (blob bb9a80f0bcf3c0718befdf12de72ab2702ecd045; candidate token values, MIT). Native adapter implementation and independent visual approval remain open.
- Qt Quick 6.12.0 (Qt modules and SDK are not committed or redistributed here; applicable LGPL/GPL/commercial terms and actual package linking/distribution obligations require review). C++ bridge implemented for Noteflow, informed by existing same-monorepo System Manager native process pattern.
- Other note apps remain reference candidates; no source import or license approval.

0.1.0-dev.2: no new dependency or asset imports. Note color surfaces and matching foregrounds use neutral and Iris/Lagoon/Ember/Moss light container roles from the same GC UI token blob. Retain MIT provenance and verify visual accessibility on native devices.
