"""Opt-in local acceptance: dedicated disposable process, isolated receipt store."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import secrets
import select
import signal
import subprocess
import tempfile
import time

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    cli = str(parser.parse_args().cli.resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="gc-audit-fixture-") as tmp:
        root = Path(tmp)
        env = dict(os.environ, XDG_STATE_HOME=tmp)
        unit = "app-gc-audit-fixture-" + secrets.token_hex(8) + ".scope"
        cmd = ["/usr/bin/sleep", "30"]
        proc = subprocess.Popen(
            ["/usr/bin/systemd-run", "--user", "--scope", "--quiet",
             "--slice=app.slice", "--unit=" + unit, *cmd],
            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        fd = None
        try:
            uid = os.getuid()
            members = Path(f"/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/app.slice/{unit}/cgroup.procs")
            end = time.monotonic() + 5
            while time.monotonic() < end:
                try:
                    ids = members.read_text().split()
                    if len(ids) == 1:
                        pid = int(ids[0])
                        if (Path(f"/proc/{pid}/exe").resolve(strict=True) == Path(cmd[0]).resolve()
                            and Path(f"/proc/{pid}/cmdline").read_bytes() == b"\0".join(x.encode() for x in cmd)+b"\0"):
                            fd = os.pidfd_open(pid)
                            break
                except OSError:
                    pass
                time.sleep(.05)
            assert fd is not None, "disposable scope unavailable; no actions taken"
            def run(*args):
                r = subprocess.run([cli, *map(str,args), "--json"], env=env,
                                   capture_output=True, timeout=8)
                assert r.returncode == 0, r.stderr.decode(errors="replace")
                return json.loads(r.stdout)
            def denied(*args):
                r = subprocess.run([cli,*map(str,args),"--json"],env=env,capture_output=True,timeout=8)
                assert r.returncode == 1
            def inspect():
                return run("process","inspect",pid)
            def control(a,action,token,flag="--confirm"):
                return run("process","control",action,pid,a["start_ticks"],token,flag)
            a=inspect()
            assert a["operations_supported"] and a["control_action"]=="pause"
            assert run("audit","summary")["attempts"]==0 and not list(root.iterdir())
            denied("process","control","pause",pid,a["start_ticks"],"0"*64,"--confirm")
            assert not list(root.iterdir())
            # Unsafe journal path must fail closed, with original fixture still running.
            vendor=root/"goreecloud"
            vendor.mkdir(mode=0o700)
            (vendor/"system-manager").symlink_to("/tmp")
            denied("process","control","pause",pid,a["start_ticks"],a["control_token"],"--confirm")
            assert inspect()["control_action"]=="pause"
            (vendor/"system-manager").unlink()
            a=inspect()
            b=control(a,"pause",a["control_token"])
            assert b["state_observed"] and b["audit_recorded"] and b["receipt_id"]==0
            c=inspect()
            assert c["control_action"]=="resume"
            journal=vendor/"system-manager"/"operations.tsv"
            with journal.open("rb") as locked:
                fcntl.flock(locked,fcntl.LOCK_EX|fcntl.LOCK_NB)
                denied("process","control","resume",pid,c["start_ticks"],c["control_token"],"--confirm")
                assert inspect()["control_action"]=="resume"
            d=control(c,"resume",c["control_token"])
            assert d["state_observed"] and d["audit_recorded"] and d["receipt_id"]>0
            e=inspect()
            f=control(e,"terminate",e["terminate_token"],"--confirm-terminate")
            assert f["state_observed"] and f["audit_recorded"] and f["receipt_id"]>d["receipt_id"]
            assert select.select([fd],[],[],2)[0]
            s=run("audit","summary")
            assert s["attempts"]==s["observed"]==3
            assert s["unconfirmed"]==s["refused"]==s["incomplete"]==0
            assert journal.stat().st_mode & 0o777==0o600 and s["bytes"]==journal.stat().st_size
            lines=journal.read_text().splitlines()
            assert len(lines)==6
            for line in lines:
                version,offset,stamp,action,phase=line.split("\t")
                assert version=="v1" and offset.isdecimal() and stamp.isdecimal()
                assert action in ("pause","resume","terminate") and phase in ("intent","observed")
            print("LOCAL_AUDIT_PASS: isolated pause/resume/terminate receipts, unsafe storage and held-lock refusal, minimal fields")
        finally:
            if fd is not None:
                try:
                    signal.pidfd_send_signal(fd,signal.SIGCONT)
                    signal.pidfd_send_signal(fd,signal.SIGTERM)
                except ProcessLookupError:
                    pass
                os.close(fd)
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                # Only the systemd-run child created above; never a numeric target PID.
                proc.terminate()
                proc.wait(timeout=5)

if __name__=="__main__":
    main()
