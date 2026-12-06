"""Linux-only, isolated synthetic activation regression; never touches live notes."""
import hashlib
import os
from pathlib import Path
import socket
import stat
import subprocess
import sys
import tempfile
import time

binary = str(Path(sys.argv[1]).resolve())
assert os.geteuid() != 0

with tempfile.TemporaryDirectory(prefix="nf-activation-") as temp:
    root = Path(temp)
    runtime = root / "r"
    runtime.mkdir(mode=0o700)
    env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
               XDG_DATA_HOME=str(root / "d"), XDG_RUNTIME_DIR=str(runtime))
    key = hashlib.sha256(str(root / "d" / "noteflow").encode()).hexdigest()[:32]
    endpoint = runtime / "noteflow" / (key + ".sock")
    lock = endpoint.with_suffix(".lock")
    processes = []

    def launch(args, environment=env):
        proc = subprocess.Popen([binary, *args], env=environment,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        processes.append(proc)
        return proc

    def command(args, environment=env):
        return subprocess.run([binary, *args], env=environment, capture_output=True, timeout=6)

    def exchange(path, frame, timeout=4):
        with socket.socket(socket.AF_UNIX) as peer:
            peer.settimeout(timeout)
            peer.connect(str(path))
            peer.sendall(frame)
            reply = bytearray()
            while len(reply) < 16 and b"\n" not in reply:
                block = peer.recv(16)
                if not block:
                    break
                reply.extend(block)
            return bytes(reply)

    def ready(proc, path):
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            assert proc.poll() is None, "primary exited during startup"
            if path.exists():
                try:
                    # Wait until the root UI can accept a request, not merely
                    # until the socket file appears.
                    if exchange(path, b"NF1T", 1) in (b"OK\n", b"EXISTING\n"):
                        return
                except (ConnectionError, TimeoutError, FileNotFoundError):
                    pass
            time.sleep(0.05)
        raise AssertionError("activation endpoint not ready")

    try:
        primary = launch(["--capture"])
        ready(primary, endpoint)
        assert stat.S_IMODE((runtime / "noteflow").stat().st_mode) == 0o700
        assert stat.S_IMODE(lock.stat().st_mode) == 0o600
        assert stat.S_ISSOCK(endpoint.lstat().st_mode)
        assert exchange(endpoint, b"BAD!") == b"ERR\n"
        assert exchange(endpoint, b"NF1Z") == b"ERR\n"
        assert exchange(endpoint, b"NF1Tmore") == b"ERR\n"
        assert exchange(endpoint, b"N") == b""  # partial frame expires
        assert command(["--capture-checklist"]).returncode == 0
        assert primary.poll() is None

        # The other data directory must obtain its own independent primary.
        other_env = dict(env, XDG_DATA_HOME=str(root / "other"))
        other_key = hashlib.sha256(str(root / "other" / "noteflow").encode()).hexdigest()[:32]
        other_endpoint = runtime / "noteflow" / (other_key + ".sock")
        other = launch(["--capture"], other_env)
        ready(other, other_endpoint)
        assert other_endpoint != endpoint and primary.poll() is None
        assert command(["--capture"], other_env).returncode == 0

        # Synthetic crash: only this test-owned child, never a running user app.
        primary.kill()
        primary.wait(timeout=5)
        assert endpoint.exists(), "expected abandoned socket after forced fixture exit"
        restarted = launch(["--capture"])
        ready(restarted, endpoint)
        assert command(["--capture"]).returncode == 0

        # Untrusted runtime path / lock / stale endpoint must fail closed.
        bad = root / "bad"
        bad.mkdir(mode=0o755)
        assert command(["--capture"], dict(env, XDG_RUNTIME_DIR=str(bad))).returncode == 4
        alias = root / "alias"
        alias.symlink_to(runtime, target_is_directory=True)
        assert command(["--capture"], dict(env, XDG_RUNTIME_DIR=str(alias))).returncode == 4
        unsafe_env = dict(env, XDG_DATA_HOME=str(root / "unsafe"))
        unsafe_key = hashlib.sha256(str(root / "unsafe" / "noteflow").encode()).hexdigest()[:32]
        unsafe_lock = runtime / "noteflow" / (unsafe_key + ".lock")
        sentinel = root / "sentinel"
        sentinel.write_text("synthetic sentinel")
        unsafe_lock.symlink_to(sentinel)
        assert command(["--capture"], unsafe_env).returncode == 4
        assert sentinel.read_text() == "synthetic sentinel"
        unsafe_lock.unlink()
        unsafe_socket = unsafe_lock.with_suffix(".sock")
        unsafe_socket.write_text("not a socket")
        assert command(["--capture"], unsafe_env).returncode == 4
        assert unsafe_socket.read_text() == "not a socket"

        print("Noteflow activation protocol passed: malformed/partial frames, independent stores, stale socket recovery and unsafe path rejection")
    finally:
        for proc in processes:
            if proc.poll() is None:
                proc.kill()
            proc.wait(timeout=5)
