# Private development preview staging

Stage the exact locally qualified executable pair into a new owner-only directory. This deliberately does not activate, install, register a launcher, fetch code or create an automatic host updater. It preserves earlier directories and rejects mismatching, unsafe or altered files. The manifest records caller-declared source/tree/brand revisions and SHA-256 hashes; it is not a signed release attestation. Only stage known locally built binaries after required exact-head and protected-main CI checks, source readback, exact Qt 6.12.0 build, native self-test, adjacent CLI match and host dependency checks. Do not treat a candidate SVG as an approved icon.

```sh
python3 packaging/test-stage-local-preview.py
python3 packaging/stage-local-preview.py stage --output-root /absolute/private/staging-root --build-dir /absolute/reviewed/qt-build --icon /absolute/reviewed/icon.svg --icon-sha256 FULL_SHA256 --source-commit FULL_COMMIT --source-tree FULL_TREE --brand-commit FULL_BRAND_COMMIT
python3 packaging/stage-local-preview.py verify /absolute/private/staging-root/PRINTED_BUNDLE
desktop-file-validate /absolute/private/staging-root/PRINTED_BUNDLE/com.goreecloud.systemmanager.desktop
```

The desktop file is staging-only and points into its own private bundle. Qt and system libcrypto are external local dependencies, not included. Use a private owner-only root with sufficient disk/RAM; no root or system paths. Future activation requires independently verified official icon approval and byte-identical adoption, qualified dependency/license/SBOM disposition, release stage and source provenance, native launcher/rendered validation, an atomic current/previous selector and tested rollback. Do not copy this candidate to the application menu or alter defaults. No personal file contents are needed. Tests use disposable fake ELF headers for copy/integrity tests only and do not execute those files.

### Installed path regression

The native bridge now pins the real executable directory via Linux /proc/self/exe at construction, not argv or the launcher symlink. An already running GUI retains its matching CLI after current switches to a new version. The actual first installed command alias exposed the previous adjacent-CLI symlink rejection; the desktop entry current-directory path passed. The updated activation preflight runs the native workspace self-test both directly and through an isolated symlink with an invalid sibling CLI; preserve the non-symlink actual CLI check. Older alias-defective bundles are retained for evidence/recovery, not promoted as fully qualified rollback targets.

For incremental builds, rebuild the Rust CLI first and build the GUI target. The gc-system-adjacent dependency compares and synchronizes bytes on every build. Independently compare the reviewed Rust binary and its adjacent copy before preparing a bundle. Never test by modifying an active installation.
