# Roadmap

First component: [System Manager](../apps/system-manager/README.md). 0.1.0 foundation starts with read-only telemetry and CLI; add native Qt Quick 6.12.0 bridge and verified design integration, then tasks/CPU, memory, storage, preview-first cleaning, diagnostics, integrations, packaging and qualification. Stable is evidence-gated, not a date promise.

Noteflow: dedicated apps/noteflow/ component. Initial Qt Quick 6.12.0/Rust storage and masonry foundation candidate; next qualify hosted CI, design-reference and accessibility, paging/virtualization, autosave, checklists, labels, offline reminders, media, encryption, migration, signed packaging and release gates. Strictly offline runtime; no cloud or remote services.

Noteflow organization increment: schema 2, colors and flat checklists now in candidate qualification. Next local drafts/autosave, labels and paging/virtualization; release gates unchanged.

Noteflow recovery increment: schema 3 and draft checkpoint/recovery are candidate features. Next qualify the recovery increment, then labels and filtering, pagination/virtualization, native capture, and physical UI/AT and offline qualification. Automatic publication of valid edits is still a separate design decision.

Noteflow labels increment: candidate schema 4 and combined local filters. Next qualify the candidate, add paging and viewport virtualization, then saved searches, global label management, native capture and remaining release gates.

Noteflow FlowGrid scalability increment: bounded keyset paging and viewport delegate lifecycle implemented as candidate; next saved searches, global label management, native capture, visual refinement, and qualified real-device performance/accessibility. Continuous infinite scrolling and stable cross-page/reflow anchoring remain optional future engineering.

Noteflow smart collections increment: candidate persistent saved filter definitions and live collection views. Next nested label navigation and global label management, native quick capture/sticky notes, premium interface refinement and remaining release gates. Richer collection rules and folder organization remain planned.

Noteflow label navigation/management increment: hierarchical browsing and guarded subtree operations implemented as candidate. Next native quick capture, sticky notes and reminders, premium native UI and release qualification. Label history/undo, merge conflicts and larger global operations remain unqualified.

Noteflow FlowCapture increment: compact recovery-first text/checklist capture and explicit clipboard text entry implemented as local candidate. Next native global shortcut/portal integration, FlowStick, local reminders, premium interface refinement and release qualification; desktop entry remains source-only.

Noteflow native activation increment: private per-data-directory singleton routing and safe capture activation implemented as candidate. Next qualify native global shortcut/portal behavior, FlowStick, reminders, premium interface refinement and remaining release gates. Source launch commands can be explicitly bound by the desktop environment; no settings changed.

Noteflow FlowStick first increment: session-only detachable read-only preview and safe return to the existing editor. Next persistent multi-window geometry and lifecycle, local reminders, visual and accessibility qualification; no background service or release claim.
