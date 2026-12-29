# Noteflow changelog

## 0.1.0-dev.10 — development candidate

Initial FlowStick: one session-local resizable read-only snapshot window, explicit editor reopen, dirty/draft guard, bounded previews, optional on-top request and dismissal before in-app mutations. Schema unchanged; no new dependencies. No persisted geometry or release claim.

## 0.1.0-dev.9 — development candidate

Private per-data-directory native activation with Linux process locking and user-only Unix-domain IPC; repeated workspace/text/checklist launches route to the existing editor, preserve dirty content, reject busy/modal requests and promote compact capture. Two actual multi-process synthetic desktop tests and protocol/security regressions. Qt Network module for local sockets only; schema 6 unchanged, no new Rust or third-party dependencies. No automatic shortcut registration or release claim.

## 0.1.0-dev.8 — development candidate

FlowCapture compact native text/checklist startup, recovery-first composition, acknowledged save-and-close/keep/discard, explicit bounded clipboard append, editor discard confirmation, Ctrl+Enter/Return save, CLI capture, validated source desktop actions and refreshed adjacent CLI build target. Eight isolated capture scenarios added to CI. Schema 6 unchanged; no new runtime dependencies or production release claim.

## 0.1.0-dev.7 — development candidate

Schema 6 adds a paginated hierarchical label navigator, distinct subtree counts, generation-checked impact previews and atomic global subtree rename/removal of label associations only. Renames rewrite directly dependent saved filters; removal rejects dependencies; stored recovery drafts block changes and prior memory-only sessions are invalidated. Eight new functional regressions and native synthetic workflow. No new dependencies or production release claim.

## 0.1.0-dev.6 — development candidate

Schema 5 adds persistent smart collections/saved filters, local management dialog, live membership queries, revision-checked updates/removal of definitions only, nonreused identifiers, bounded validation and CLI parity. Six additional regressions and native collection workflow smoke. No new dependencies or production release claim.

## 0.1.0-dev.5 — development candidate

Keyset pagination, Previous/Next navigation and viewport-limited FlowGrid note delegates with measured stable page geometry, focused-tile retention, and a sequential list fallback. CLI page command, four functional paging regressions and opt-in 100,000-note synthetic benchmark. Schema 4 and dependency versions unchanged. No production release claim.

## 0.1.0-dev.4 — development candidate

Schema 4 adds normalized many-to-many labels, implicit nested paths, label-aware draft recovery, label catalogue and combined local filtering by view, literal search phrase, label, type and color. CLI label list/set and filter commands. No new dependencies or release claim.

## 0.1.0-dev.3 — development candidate

Schema 3 adds a single local draft recovery slot with generation checks. Periodic editor draft checkpoints, restart recovery, explicit save/discard, keep-draft-and-quit, save-as-copy, and atomic revision-safe commit. No automatic note publication, encryption, installation or release claim. No new dependencies.

## 0.1.0-dev.2 — development candidate

Schema 2 migrates existing text notes without changing content or search entries. Adds five persistent note colors and ordered flat checklist items with revision-checked edits, completion counts, bounded previews, native editor actions and CLI parity. No new third-party dependencies. No release or installation claim.

## 0.1.0-dev.1 — development candidate

Initial native Linux-only offline note core and CLI, local SQLite/FTS5 and first Qt Quick masonry workspace. Revision-safe transactions, logical archive/trash recovery, bounded previews, typed local JSON bridge and synthetic tests. No Stable, package or real-device acceptance. This is a proposed source increment, not a release.
