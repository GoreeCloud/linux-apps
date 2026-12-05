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

The gate intentionally has no automatic download, package install, sudo, network access, production cutover or unattended scheduler. Integration into each build-and-install workflow remains a separate acceptance task. Extend only after reviewing each product's actual installer and package layout.
