# Noteflow

Native Linux-only, offline-only quick notes with Pinterest-style variable-height masonry as the default. **0.1.0-dev.10 development candidate**, not a Stable release. Core and native offscreen smoke are implemented, not production-qualified.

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

- SQLite 3.54.1 with application ID/version, transactions and FTS5 literal phrase search. Schema 6 upgrades schemas 1–5 in an immediate transaction; preserves existing notes, checklists, revisions, colors, search entries, labels, saved collections and recovery drafts. Older binaries reject schema 6; do not downgrade an upgraded data directory. Compare-and-set revisions prevent stale edits. Create/edit, show/list, pin/unpin, archive/unarchive, logical trash/restore, quick_check.
- Native QML variable-height shortest-column packing, separate pinned and other notes, alternate sequential list, compact editor, explicit save/discard, local search, archive/trash views. User-selected neutral, Iris, Lagoon, Ember or Moss colors use GC UI candidate accent-container/foreground roles. Flat checklists support add/edit/remove/reorder and completion state in the editor, and read-only checked-item previews with counts in masonry. Up to 100 single-line items (2048 UTF-8 bytes each), first six previews (120 characters each). Kind conversion and nested items are not implemented. Checklist search indexes item text through a derived body; updates and items commit atomically. Core reads the full note on open; previews are bounded to 600 Unicode code points. Desktop now uses bounded 48-note keyset pages and viewport-limited heavyweight note tiles. Lightweight page geometry remains resident; the native sequential list renders the whole current page for keyboard traversal. See FlowGrid scalability below.
- Asynchronous fixed adjacent Rust process, typed local JSON over stdin/stdout (GUI titles and note bodies not in process arguments), one operation at a time and bounded input/output/time. No shell or remote listener. CXX-Qt remains a future qualification decision; this bridge follows the monorepo's established native process pattern.
- Private app directory mode 0700, DB file mode 0600, same-owner regular single-link file and symlink checks. This is **plaintext storage**, not encrypted or hardened against hostile same-user filesystem paths. XDG_DATA_HOME or HOME/.local/share/noteflow. No root runtime or permanent deletion. Save feedback follows confirmed transaction commit; timed-out writes require refresh/reconciliation before retry.
- Neutral GC UI candidate tokens from gc-ui token blob bb9a80f0bcf3c0718befdf12de72ab2702ecd045 (MIT). Native token adoption, branded icon/window nodes, dark mode, accessibility and reference-based VFS still pending.

## Local labels and filtering

Assign up to 16 comma-separated label paths per note in the editor. Paths have 1–4 nonempty slash-separated segments, at most 80 UTF-8 bytes; segments are trimmed, case-sensitive, and duplicates collapse on commit. A filter for Work includes Work and Work/Projects, not Workplace or work. Labels are stored in normalized relational tables and assigned transactionally with note content; ordinary CLI edits that omit labels preserve associations. Recovery drafts include label edits. Choose a label or enter a parent path and combine it with literal phrase search, note type and color, in Notes, Archive or Trash. Filters execute before the page bound (legacy CLI filter retains its 200-result cap). The picker and CLI label list show at most 200 assigned paths on non-trashed notes (including archived notes). Parent paths are implicit, not separate tree nodes. A global rename/delete operation, full hierarchy navigator, label-catalog pagination is not implemented. Saved queries are supported by the smart collection manager below. The UI supports clearing associations through the note editor; no notes are permanently removed.

## FlowCapture — native quick capture

Run the adjacent native executable with `--capture` for a compact 560×510 initial window and a text composer, or `--capture-checklist` for a checklist. The same local editor and storage bridge are used, with the workspace hidden. Startup loads the existing recovery checkpoint before starting a new draft, even if its kind differs from the requested mode. The capture process exits after acknowledged save, keep-draft checkpoint or explicit discard; a failed operation remains visible with recovery controls. Ctrl+Enter/Ctrl+Return saves when the editor permits it. The in-app editor also confirms discarding unfinished work.

Text capture includes an explicit **Append clipboard text** action. No clipboard is inspected at launch or monitored for changes. The action reads plain text from the local desktop clipboard, appends it with a newline if needed, and rejects empty or NUL-containing input or a combined body above 1 MiB UTF-8. Rejection leaves the editor unchanged. Clipboard data is fetched before checking its size; this is not a hardened untrusted clipboard transport or a memory-allocation guarantee. No image/HTML/selected-text capture, screenshot portal, clipboard history, background listener or automatic paste. Content remains in the editor until the existing draft checkpoint or explicit commit.

`packaging/com.goreecloud.noteflow.desktop` is a validated source desktop entry with Quick capture and Quick checklist desktop actions; packaging and installation remain pending. An explicitly configured desktop-environment custom shortcut may call the reviewed full executable path with `--capture` (or `--capture-checklist`). Noteflow does not register a global shortcut, install a launcher, start a daemon, or claim Wayland/X11 portal compatibility yet. Repeated desktop launches now route to the existing primary process for the same data-directory identity and runtime directory, as described below. The shared single recovery slot and generation checks remain authoritative.

CLI: `noteflow capture [TITLE]` reads bounded UTF-8 text from stdin and commits one local note explicitly. This independent CLI mutation never changes an existing recovery draft. Title on argv may be visible to same-user process inspection; use stdin for note body and avoid sensitive titles. This candidate uses plaintext storage and is not production-qualified.

Eight isolated native capture self-tests cover text and explicit clipboard append, checklist, stored recovery overriding checklist startup, keep-and-quit, confirmed discard, empty clipboard, multibyte oversize, and NUL input. Offscreen-only test modes use private temporary fixture directories and synthetic clipboard data, never the live desktop clipboard. These are programmatic smoke tests, not physical input, compositor shortcut or installation acceptance.

## FlowStick — detachable local snapshot

From a clean, committed active note editor choose **Detach**. One resizable desktop window displays a bounded plain-text/checklist snapshot, using the note's existing palette. The editor closes without writing; an existing snapshot is replaced. The optional On top control requests compositor behavior, not a guarantee. Open editor dismisses the snapshot and retrieves the current note using the same revision-safe editor; unsaved/recovered drafts block detachment and reopening. In-app note mutations dismiss the snapshot. CLI changes are not observed automatically; the view is explicitly labeled a snapshot. Closing it does not modify notes. No persistence across restart, multi-window editing, background process, placement/opacity restoration or new dependency. Physical compositor and accessibility qualification remain pending.

## Native single-instance activation

The desktop now coordinates through an owned, private `XDG_RUNTIME_DIR`/noteflow directory and a per-data-directory local activation endpoint. A Linux advisory file lock elects the primary. Its fixed-size Unix-domain socket protocol carries only one of three activation intents: workspace, quick text, or quick checklist. It never transports note bodies, titles, clipboard data, shell commands, file paths or credentials. Qt Network is used solely for QLocalServer/QLocalSocket; no new third-party or Rust dependencies. The socket is user-access-only, with private directory and lock ownership/mode checks; an abandoned owned socket is removed only by the current lock holder. Unsafe or unavailable endpoints fail closed rather than launching a competing editor. No protection against malicious processes running as the same user is claimed.

When the workspace is open, a capture request opens its existing editor in-place. When any editor is already open, its content and kind are preserved, and the caller is told the existing editor was retained. A workspace request can promote a compact capture window without losing its editor. Busy operations and blocking dialogs reject activation (exit 3); unavailable or uncertain delivery exits 4. A successful forwarding acknowledgement means the existing process accepted the intent, not that the compositor granted focus or that any note was saved. Focus requests are subject to Wayland/X11 policies. The process is not a daemon and exits when its window closes; the persistent lock file is harmless when no process holds the advisory lock.

A valid absolute, owned, mode-0700 XDG_RUNTIME_DIR is required. Runtime socket paths must fit the Linux Unix-domain address limit. Identity follows the canonical existing ancestor of the data directory; different data directories have independent primaries. Coordination is scoped to the same runtime directory, not to all desktop sessions or sandbox namespaces; the core still enforces revision and draft generations. No automatic global shortcut registration, XDG GlobalShortcuts portal, activation-token handoff, background daemon, singleton CLI mutation routing, or physical compositor acceptance is included. Use an explicitly configured custom desktop shortcut with the reviewed executable path. The source desktop actions remain uninstalled.

Two isolated offscreen tests run real secondary desktop processes against a private fixture: workspace capture and capture-to-workspace promotion, preserving dirty content, rejecting requests while confirmation is open, and committing exactly one note. The protocol regression covers malformed/partial frames, independent stores, test-only forced process exit and abandoned socket recovery, and unsafe runtime/lock/socket rejection. These are synthetic tests, not real desktop focus or installation evidence.

## Hierarchical label navigator

Open Labels to browse immediate children of a branch, including implicit parents. The navigator returns 48 branches per page (core/CLI API accepts 1–100), with distinct note counts across active, archived and trashed notes and direct assignment counts in the API. Branch filtering retains the current workspace view and other filter controls. Empty/orphaned definitions do not appear in navigation. The legacy flat label-list API remains capped at 200; tree pagination is independent of that cap.

Rename and removal operate on the selected path and its descendants. The impact preview reports label definitions, distinct notes, directly dependent saved-filter definitions and whether a recovery draft blocks the operation. Rename requires a nonoverlapping destination subtree without existing label definitions; every resulting path must satisfy existing depth and length limits. It preserves all note content, state and other labels, and rewrites saved filters directly referencing the renamed subtree. Other saved filters (including ancestors) may change membership. Removal only unassigns labels and removes label definitions; it cannot delete notes and is blocked when directly dependent saved filters exist. Both operations are bounded to 1,000 label definitions and 10,000 affected notes; larger operations are rejected rather than partially applied. Maximum-size operations have not been timed or qualified.

A generation-tracked preview must be followed by explicit confirmation of the same change. The transaction rejects stale catalogue generations, collisions and stored recovery drafts, increments affected note and collection revisions, and advances the empty editor recovery generation to invalidate older memory-only editor sessions. A failed or interrupted operation requires refreshing/reconciling before retry. No automatic merging of conflicting destinations, undo/history, forensic erasure, or independent visual/accessibility approval. All tests use synthetic fixtures; do not exercise global changes on private or production notes until qualified.

CLI examples (use the same change JSON in preview and apply; use the returned generation, not a guessed value):

```sh
printf '%s' '{"limit":48}' | target/debug/noteflow --data-dir "$d" label tree
printf '%s' '{"parent":"Work","limit":48}' | target/debug/noteflow --data-dir "$d" label tree
printf '%s' '{"source":"Work","destination":"Studio"}' | target/debug/noteflow --data-dir "$d" label preview
printf '%s' '{"source":"Work","destination":"Studio"}' | target/debug/noteflow --data-dir "$d" label apply GENERATION
```

Use the tree's returned next path as after, with the same parent. For removal, destination is null; preview first, resolve any blocked dependencies and confirm explicitly. The apply result includes the reviewed impact and updated draft_generation. Catalogue generation in the reviewed impact refers to the pre-change snapshot. No remote service is involved.

## Smart collections and saved searches

Use Collections to save the current workspace filter settings (Notes/Archive/Trash, literal phrase, parent label path, note type and color) under a unique local name. Open a collection to restore its filters and start at page one. Membership is computed from live notes, not a separate copy. Refresh/reopen to reevaluate; edits and organization changes requery the current page. Changes to a saved definition from another session are visible after reloading the collection catalog and reopening it; an already-open view retains its applied filter. Collections are not independently synchronized or background-evaluated.

Update replaces the selected definition with the current workspace filters and name after confirmation. Remove explicitly confirms deletion of the definition only, never notes or labels. Generation-safe note drafts are independent of collection definitions. The database limits saved definitions to 100, names to 1–80 UTF-8 bytes after trimming, case-sensitive uniqueness, and typed bounded filter JSON. IDs are not reused; mutations check revisions. No nested collection folders, reorder, automatic suggestions, richer boolean rules or encrypted definitions yet. No migration or package rollback to earlier schema versions.

CLI (use returned ID/revision; all filters and names local; output may contain private data):

```sh
printf '%s' '{"view":"active","query":"coffee","label":"Work","color":"moss"}' | target/debug/noteflow --data-dir "$d" collection create 'Coffee projects'
target/debug/noteflow --data-dir "$d" collection list
target/debug/noteflow --data-dir "$d" collection show ID
printf '%s' '{"limit":48}' | target/debug/noteflow --data-dir "$d" collection page ID
printf '%s' '{"view":"archive","query":"coffee"}' | target/debug/noteflow --data-dir "$d" collection update ID REVISION 'Archived coffee'
target/debug/noteflow --data-dir "$d" collection remove ID CURRENT_REVISION
```

The page command returns bounded previews and a nullable next cursor; pass that cursor as after in the next JSON request. Reload/restart if the definition changes between requests. All examples require an isolated synthetic data directory during qualification.

## FlowGrid scalability

Desktop Previous/Next navigation uses a typed cursor (pinned/id in active notes, id in archive/trash) with parameterized filters. Page size is 48; the core page API accepts 1–100 and returns bounded previews and a nullable next cursor. New filters and new note creation return to page one. Edits and organization changes request the current page with best-effort scroll-position restoration. Pages are live queries, not frozen snapshots: changes to pin state, note content or membership between requests can shift results, and a page can become empty. Use Previous or reapply filters to reconcile. No total-count query or unbounded in-memory note list.

FlowGrid calculates variable-height geometry for all notes on the current page with one reusable native Text measurement probe per section. The actual Qt Quick note delegates load only within the viewport plus a 280 px overscan, except a focused tile stays alive until it loses focus. Column geometry does not depend on delegate instantiation. The sequential list deliberately keeps all current-page tiles instantiated for traversal. Offscreen test traverses three pages forward/back, validates geometry at 1080 and 500 px, checks scrolling unloads/reloads different tiles, and confirms the focused offscreen tile stays active. This is not continuous infinite scrolling, full scroll/focus anchoring across page reflow, physical keyboard/AT approval or complete scale qualification.

A reproducible opt-in synthetic benchmark creates 100,000 short notes, 5,000 matching a combined search/label/color filter, and measures 30 warm 48-preview requests per scenario. On the development IdeaPad, debug build, final observed p50/p95: first page 0.775/1.470 ms; deep unpinned cursor 19.352/23.891 ms; combined FTS/label/color 47.939/52.558 ms. These are in-process SQLite/Rust measurements, excluding process startup, Qt rendering and label catalog retrieval. Not a release target or device-independent guarantee. Run:

```sh
cargo +1.99.1 test --locked --offline --test storage flowgrid_scale_benchmark -- --ignored --nocapture
```

## Local draft recovery

The editor checks for changes every 850 ms and checkpoints its typed content to a single private SQLite recovery slot. Checkpoints may contain incomplete text or checklist items; they remain separate from committed notes and FTS. The interval is not a guarantee of maximum data loss: busy operations, failed writes and termination before an acknowledgement can leave newer memory-only edits. Startup restores the saved checkpoint before normal browsing. Keep draft & quit waits for successful checkpoint; Save checkpoints then atomically commits the note and clears the recovery slot. Save as copy preserves the original note. Discard explicitly clears the recovery slot. Expected note revision and draft generation prevent stale sessions from replacing newer content, and replay after a committed save cannot create a duplicate. On uncertain failure, reload disk recovery only after explicit confirmation; unsaved memory-only changes may be lost. There is one recovery slot per database, not a multi-document recovery system. Recovery is plaintext under the same local storage boundary; do not use for sensitive notes until encryption is qualified. No automatic publication of edits, crash-proof durability guarantee, or power-loss qualification.

## CLI

```sh
d=$(mktemp -d)
printf 'Sample offline note' | target/debug/noteflow --data-dir "$d" note create 'Example'
target/debug/noteflow --data-dir "$d" note list
target/debug/noteflow --data-dir "$d" search 'offline'
target/debug/noteflow --data-dir "$d" database check
```

Checklist and color commands (synthetic example, use the returned ID and revision):

```sh
printf '%s' '[{"text":"Coffee","checked":false},{"text":"Tea","checked":true}]' | target/debug/noteflow --data-dir "$d" checklist create Groceries
target/debug/noteflow --data-dir "$d" note color ID REVISION moss
printf '%s' '[{"text":"Tea","checked":true},{"text":"Coffee","checked":true}]' | target/debug/noteflow --data-dir "$d" checklist edit ID CURRENT_REVISION Groceries
```

Label and filter commands (synthetic inputs, use the returned ID and revision):

```sh
printf '%s' '["Work/Projects","Ideas"]' | target/debug/noteflow --data-dir "$d" label set ID REVISION
target/debug/noteflow --data-dir "$d" label list
printf '%s' '{"view":"active","label":"Work","query":"coffee","kind":"text","color":"neutral"}' | target/debug/noteflow --data-dir "$d" filter
```

Page API (bounded previews; use the returned next object verbatim as after for the next request):

```sh
printf '%s' '{"filter":{"view":"active","query":"coffee"},"limit":48}' | target/debug/noteflow --data-dir "$d" page
```

The local inspection command `noteflow --data-dir "$d" draft show` returns the recovery slot and generation as JSON. Treat this output as private content. See `--help` for commands. JSON on success, errors exit 1; Legacy CLI list/search/filter return full content for up to 200 records; page returns 1–100 bounded previews per request (default 48). Use synthetic inputs during development. Direct CLI title/search arguments may be observable to same-user processes; desktop uses stdin. No real data was created during qualification. No permanent delete, automatic publication of edits, nested checklists, richer collection rules, reminders, media, encryption, version history, imports/exports, offline AI, package, installation or release is verified. No network-denied containment certification; synthetic self-test syscall trace is limited evidence.

MIT first-party code, existing root license unchanged. See THIRD_PARTY_NOTICES.md and CHANGELOG.md.
