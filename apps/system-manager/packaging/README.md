# Private development preview staging

Stage the exact locally qualified executable pair into a new owner-only directory. This deliberately does not activate, install, register a launcher, fetch code or create an automatic host updater. It preserves earlier directories and rejects mismatching, unsafe or altered files. The manifest records caller-declared source/tree/brand revisions and SHA-256 hashes; it is not a signed release attestation. Only stage known locally built binaries after required exact-head and protected-main CI checks, source readback, exact Qt 6.12.0 build, native self-test, adjacent CLI match and host dependency checks. Do not treat a candidate SVG as an approved icon.

```sh
python3 packaging/test-stage-local-preview.py
python3 packaging/stage-local-preview.py stage --output-root /absolute/private/staging-root --build-dir /absolute/reviewed/qt-build --icon /absolute/reviewed/icon.svg --icon-sha256 FULL_SHA256 --source-commit FULL_COMMIT --source-tree FULL_TREE --brand-commit FULL_BRAND_COMMIT
python3 packaging/stage-local-preview.py verify /absolute/private/staging-root/PRINTED_BUNDLE
desktop-file-validate /absolute/private/staging-root/PRINTED_BUNDLE/com.goreecloud.systemmanager.desktop
```

The desktop file is staging-only and points into its own private bundle. Qt and system libcrypto are external local dependencies, not included. Use a private owner-only root with sufficient disk/RAM; no root or system paths. Future activation requires independently verified official icon approval and byte-identical adoption, qualified dependency/license/SBOM disposition, release stage and source provenance, native launcher/rendered validation, an atomic current/previous selector and tested rollback. Do not copy this candidate to the application menu or alter defaults. No personal file contents are needed. Tests use disposable fake ELF headers for copy/integrity tests only and do not execute those files.

## Approved owner-local development preview

Pulse Frame was explicitly approved and merged in brand-assets commit aa71881d307b204d62d0257a23db2f6b37e637bf. Use the exact official SVG and newly built icon-integrated native executable. The new installer is distinct from the old non-installable staging tool. Requires Python 3, desktop-file-validate, the existing exact local Qt 6.12.0 SDK runtime (including SVG image support), compatible system libcrypto.so.3 and the reviewed same-user build. It does not distribute Qt or OpenSSL, or claim a signed Stable package. Keep system/Qt runtime available; no root or elevated helper. No standalone distribution or public artwork license asserted.

Run in a reviewed source checkout after exact-head and protected-main CI pass, local build and tests, source and dependency verification. Create an empty owner-only root under the authorized user's data directory; use absolute canonical paths, no spaces. Prepare a version using the exact build/source/tree and official icon, save the printed version and manifest hash. Review the manifest independently. Activate only with those exact values and the existing owned desktop and bin directories. Activation validates the desktop file and repeats the native icon and sixteen-view self-test before updating a single atomic selector. Existing unrelated commands/desktop entries cause refusal. Both executable links and the desktop entry reference that selector; retained previous versions are not overwritten. Rollback is explicit activation of a previously reviewed, qualified official-icon version with its original manifest hash and source commit; no rollback to pre-approval builds. Fixture tests exercise initial selection, switching, rollback, tamper and collision rejection without executing fake ELF files. No background daemon, network fetch, root, destructive removal or Stable promotion.

```sh
python3 packaging/test-install-local-preview.py
python3 packaging/install-local-preview.py --root /absolute/private/root prepare --source-commit FULL_SHA --source-tree FULL_TREE --build-dir /absolute/qt-build --icon /absolute/official/pulse-frame.svg
python3 packaging/install-local-preview.py --root /absolute/private/root activate --version PRINTED_VERSION --manifest-sha256 PRINTED_SHA256 --source-commit FULL_SHA --desktop-dir /absolute/user/applications --bin-dir /absolute/user/bin
python3 packaging/install-local-preview.py --root /absolute/private/root status
```

The manifest is an integrity checkpoint, not a signature, and caller-declared provenance requires independent evidence. First activation has no installed predecessor. Physical launcher appearance, VFS, comprehensive accessibility/performance and distributable .deb/.rpm/Arch packages remain separate release gates.
