# Owner-local Linux update closeout

The mandatory Linux artifact replacement policy applies to every newer verified installable build of an already-installed application, including development, Alpha, Beta, RC and Stable. The authoritative project directive is maintained privately; this repository records the supported engineering procedure without exposing private operational records.

1. Identify the authorized device, product, currently active installation, candidate source/build, architecture and channel. Establish that the candidate is newer using the product's version/build ordering or verified source ancestry, not filename order.
2. Qualify the exact artifact and its provenance, integrity, compatibility and recovery plan. Use the existing application-specific installer; do not replace a live production deployment with an unqualified preview. Preserve settings, data and the working rollback target.
3. Install the candidate using the supported replacement procedure; do not treat a CI build, uploaded archive or proposed update as installed.
4. Independently verify the installed payload and active entrypoint using the expected source commit and manifest SHA-256 obtained from the independently qualified artifact, not the installed copy:

```sh
python3 tools/linux_install_evidence.py system-manager --commit EXPECTED_FULL_COMMIT --manifest-sha256 EXPECTED_MANIFEST_SHA256
python3 tools/linux_install_evidence.py uninstaller --commit EXPECTED_FULL_COMMIT --manifest-sha256 EXPECTED_MANIFEST_SHA256
python3 -m unittest discover -s tools -p test_linux_install_evidence.py -v
```

Replace placeholders with real verified identities. Run as the installation owner. The gate recognizes the existing versioned System Manager and Uninstaller layouts, checks the pinned manifest and expected source, checks each known payload digest (and System Manager sizes), rejects writable or unexpected-owner files, and verifies both default CLI and GUI entrypoints resolve to the candidate. It returns nonzero on mismatch or unavailable evidence. The check is read-only and does not execute a candidate.

5. Separately run the product's applicable installed CLI and native UI smoke/regression tests; confirm actual launch, settings/data preservation, and any necessary physical-device checks. Roll back on failed qualification using the product's reviewed process. A passing byte check is not a signature, runtime, vulnerability, version-order, rollback or production-acceptance test. Concurrent installs and same-owner hostile mutation are outside the gate's security guarantees.
6. Reconcile artifact, installed version, evidence and task records. If blocked, report the exact blocker and keep the working installation; resume during the next authorized interaction.

## System Manager installer integration

The owner-local System Manager `apps/system-manager/packaging/install-local-preview.py activate` command invokes the shared layout verifier while holding the existing exclusive installation lock. It verifies the pinned candidate and prequalifies the real binaries, switches the active selector, checks installed manifest/payload and both actual aliases, runs the installed CLI version check and offscreen native GUI self-test, and rechecks the installed bytes. It reports success only after these checks pass. On a caught failure it verifies the previous manifest, restores the previous selector, and removes only the registrations created by that attempt. Failed first installation leaves no active selector or newly created registrations. An externally changed selector or rollback target causes explicit manual-recovery failure rather than an unsafe overwrite. This is not crash-atomic across process termination, power loss or noncooperating writers; physical visual acceptance and application data migration remain separate.

Run this installer from a reviewed repository checkout or a recovery bundle that preserves the reviewed repository-relative paths for both packaging helpers and `tools/linux_install_evidence.py`. Do not substitute a standalone legacy installer for the new check. Existing retained historical recovery archives retain their original installer behavior; do not rewrite immutable artifacts. Future recovery bundles must include the exact verifier with its provenance and test the resulting restore layout.

The gate itself has no automatic download, sudo, network access, production cutover or unattended scheduler. Uninstaller installer integration and other package formats remain separate acceptance tasks. Extend only after reviewing each product's actual installer and package layout.

### Recovery support export

From an already reviewed local Git checkout, as the unprivileged installation owner:

```sh
python3 -B tools/export_system_manager_recovery_support.py --repo ABSOLUTE_REVIEWED_CHECKOUT --commit FULL_REVIEWED_COMMIT --output ABSOLUTE_NEW_PRIVATE_SUPPORT_DIRECTORY
python3 -B -m unittest discover -s tools -p test_system_manager_recovery_support.py -v
```

The output parent must be an existing canonical owner-only directory. The output must not exist. The exporter reads only the five allowlisted regular Git blobs from the pinned commit, not dirty worktree content. It preserves the required relative helper layout and emits a receipt with Git blob IDs, lengths and SHA-256 hashes. Store the support tree alongside the separately verified recovery payload and independently retain the receipt digest and reviewed source commit. Inspect the extracted files against those independent records before executing any recovery helper. The export is not an installable application artifact, signature, runtime acceptance result or complete backup. An interrupted export without a final receipt is incomplete; do not use it. Historical artifacts remain unchanged.
