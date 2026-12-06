"""Test the actual Qt build's adjacent CLI dependency in a disposable build."""
import argparse
import os
from pathlib import Path
import stat
import subprocess

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-dir", type=Path, required=True)
    parser.add_argument("--reviewed-cli", type=Path, required=True)
    args = parser.parse_args()
    build = args.build_dir.resolve(strict=True)
    source = build / "cli-input" / "gc-system"
    adjacent = build / "gc-system"
    reviewed = args.reviewed_cli.resolve(strict=True)
    assert source.parent.resolve() == source.parent and source.parent.is_dir()
    for path in (source, adjacent, reviewed):
        assert path.is_file() and not path.is_symlink()
        assert path.stat().st_uid == os.getuid()
    assert len({(p.stat().st_dev, p.stat().st_ino) for p in (source, adjacent, reviewed)}) == 3
    assert source.stat().st_nlink == adjacent.stat().st_nlink == 1
    original = reviewed.read_bytes()
    assert source.read_bytes() == adjacent.read_bytes() == original
    original_stat = source.stat()
    def build_gui():
        subprocess.run(["cmake", "--build", str(build), "--target",
                        "goreecloud-system-manager", "--parallel", "1"],
                       check=True, timeout=180)
    # Change bytes without changing length or timestamp. Never run the
    # modified ELF: only compare its contents in an isolated build directory.
    changed = original[:-1] + bytes([original[-1] ^ 1])
    try:
        source.write_bytes(changed)
        os.utime(source, ns=(original_stat.st_atime_ns, original_stat.st_mtime_ns))
        build_gui()
        assert adjacent.read_bytes() == changed
        adjacent.unlink()
        build_gui()
        assert adjacent.read_bytes() == changed
    finally:
        source.write_bytes(original)
        source.chmod(stat.S_IMODE(original_stat.st_mode))
        os.utime(source, ns=(original_stat.st_atime_ns, original_stat.st_mtime_ns))
        build_gui()
        assert adjacent.read_bytes() == reviewed.read_bytes() == original
    print("CLI_SYNC_PASS: CLI-only byte change, unchanged timestamp, missing output, exact restoration")

if __name__ == "__main__":
    main()
