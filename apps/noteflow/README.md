# Noteflow

Native Linux-only, offline-only quick notes with Pinterest-style variable-height masonry as the default. **0.1.0-dev.1 development candidate**, not a Stable release. Core and native offscreen smoke are implemented, not production-qualified.

## Native local build

Rust 1.89+ is required by the pinned rusqlite release; local qualification uses Rust 1.99.1. Qt Quick **6.12.0 exact** and CMake 3.22+ are required for the desktop.

```sh
cargo +1.99.1 fetch --locked
cargo +1.99.1 test --locked --offline
cargo +1.99.1 build --locked --offline
cmake -S ui -B build-ui -DCMAKE_PREFIX_PATH=/path/to/Qt/6.12.0/gcc_64 -DNOTEFLOW_CLI="$PWD/target/debug/noteflow"
cmake --build build-ui --parallel 2
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software build-ui/noteflow-desktop --self-test
```

Dependency acquisition and SDK installation are build-time operations, not application runtime network access. To run an interactive **synthetic-only** preview: set `XDG_DATA_HOME` to a new private test directory before launching `build-ui/noteflow-desktop`. Do not use this unqualified candidate for private notes. Rebuild/copy the adjacent Rust binary whenever the core changes.

## Verified candidate scope

- SQLite 3.54.1 with application ID/version, transactions and FTS5 literal phrase search. Compare-and-set revisions prevent stale edits. Create/edit, show/list, pin/unpin, archive/unarchive, logical trash/restore, quick_check.
- Native QML variable-height shortest-column packing, separate pinned and other notes, alternate sequential list, compact editor, explicit save/discard, local search, archive/trash views. Core reads the full note on open; previews are bounded to 600 Unicode code points. Maximum 200 notes/search results; no pagination or virtualization yet. This is the first FlowGrid increment, not the complete engine.
- Asynchronous fixed adjacent Rust process, typed local JSON over stdin/stdout (GUI titles and note bodies not in process arguments), one operation at a time and bounded input/output/time. No shell or remote listener. CXX-Qt remains a future qualification decision; this bridge follows the monorepo's established native process pattern.
- Private app directory mode 0700, DB file mode 0600, same-owner regular single-link file and symlink checks. This is **plaintext storage**, not encrypted or hardened against hostile same-user filesystem paths. XDG_DATA_HOME or HOME/.local/share/noteflow. No root runtime or permanent deletion. Save feedback follows confirmed transaction commit; timed-out writes require refresh/reconciliation before retry.
- Neutral GC UI candidate tokens from gc-ui token blob bb9a80f0bcf3c0718befdf12de72ab2702ecd045 (MIT). Native token adoption, branded icon/window nodes, dark mode, accessibility and reference-based VFS still pending.

## CLI

```sh
d=$(mktemp -d)
printf 'Sample offline note' | target/debug/noteflow --data-dir "$d" note create 'Example'
target/debug/noteflow --data-dir "$d" note list
target/debug/noteflow --data-dir "$d" search 'offline'
target/debug/noteflow --data-dir "$d" database check
```

See `--help` for commands. JSON on success, errors exit 1; CLI list/search return full content for up to 200 records. Use synthetic inputs during development. Direct CLI title/search arguments may be observable to same-user processes; desktop uses stdin. No real data was created during qualification. No permanent delete, autosave, checklists, labels, colors, reminders, media, encryption, version history, imports/exports, offline AI, package, installation or release is verified. No network-denied containment certification; synthetic self-test syscall trace is limited evidence.

MIT first-party code, existing root license unchanged. See THIRD_PARTY_NOTICES.md and CHANGELOG.md.
