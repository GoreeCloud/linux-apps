//! Unprivileged, explicitly confirmed process controls. No PID-based kill fallback.
use crate::{bounded_read, scan};
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::{
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    os::raw::{c_int, c_long, c_short, c_ulong},
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
struct Identity {
    parent: u32,
    start: u64,
    state: u8,
    name: String,
}
fn identity(s: &str, pid: u32) -> Option<Identity> {
    let (p, r) = s.split_once(" (")?;
    if p.parse::<u32>().ok()? != pid {
        return None;
    }
    let (name, tail) = r.rsplit_once(") ")?;
    let f: Vec<_> = tail.split_whitespace().take(20).collect();
    if f.len() != 20 || f[0].len() != 1 {
        return None;
    }
    Some(Identity {
        parent: f[1].parse().ok()?,
        start: f[19].parse().ok()?,
        state: f[0].as_bytes()[0],
        name: name.to_owned(),
    })
}
fn read_identity(pid: u32) -> Option<Identity> {
    identity(&bounded_read(&format!("/proc/{pid}/stat")).ok()?, pid)
}
fn user_matches(s: &str, uid: u32) -> bool {
    let mut rows = s.lines().filter_map(|l| l.strip_prefix("Uid:"));
    let Some(row) = rows.next() else {
        return false;
    };
    let f: Vec<_> = row.split_whitespace().collect();
    uid != 0
        && rows.next().is_none()
        && f.len() == 4
        && f.iter().all(|x| x.parse::<u32>().ok() == Some(uid))
}
fn app_scope(s: &str, uid: u32) -> bool {
    let prefix = format!("0::/user.slice/user-{uid}.slice/user@{uid}.service/app.slice/");
    let Some(name) = s.trim_end_matches('\n').strip_prefix(&prefix) else {
        return false;
    };
    if !name.starts_with("app-")
        || !name.ends_with(".scope")
        || name.len() > 240
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return false;
    }
    // Conservative deny-list is an additional restriction, not proof that a
    // remaining application is noncritical. No services or session slices.
    let low = name.to_ascii_lowercase();
    ![
        "systemd",
        "gnome-shell",
        "gnome.shell",
        "gnome-session",
        "gnome.settingsdaemon",
        "gnome-settings-daemon",
        "mutter",
        "nautilus",
        "desktop",
        "remote",
        "screen",
        "agent",
        "backup",
        "syncthing",
        "session-manager",
        "desktopcommander",
        "desktop-commander",
        "goreecloud",
        "polkit",
        "pipewire",
        "wireplumber",
        "dbus",
        "portal",
        "keyring",
        "ssh",
        "terminal",
        "login",
        "display-manager",
        "plasmashell",
        "kwin",
        "xorg",
        "wayland",
    ]
    .iter()
    .any(|s| low.contains(s))
}
fn ancestor_protected(pid: u32) -> bool {
    let mut current = std::process::id();
    for _ in 0..128 {
        if current == pid {
            return true;
        }
        if current <= 1 {
            return false;
        }
        let Some(i) = read_identity(current) else {
            return true;
        };
        if i.parent == current {
            return true;
        }
        current = i.parent;
    }
    true
}
fn eligible(pid: u32, uid: u32) -> Option<Identity> {
    if pid <= 1 || pid > i32::MAX as u32 || ancestor_protected(pid) {
        return None;
    }
    let a = read_identity(pid)?;
    let status = bounded_read(&format!("/proc/{pid}/status")).ok()?;
    let cgroup = bounded_read(&format!("/proc/{pid}/cgroup")).ok()?;
    if !user_matches(&status, uid)
        || !app_scope(&cgroup, uid)
        || !status.lines().any(|l| {
            l.strip_prefix("TracerPid:")
                .is_some_and(|v| v.trim() == "0")
        })
    {
        return None;
    }
    let b = read_identity(pid)?;
    if a.start != b.start || a.parent != b.parent || a.name != b.name {
        return None;
    }
    match b.state {
        b'R' | b'S' | b'T' => Some(b),
        _ => None,
    }
}
// Fingerprint binds the inspected identity to this boot, executable inode and
// cgroup, without exporting any of those raw identifiers. It is not a secret
// or authorization credential; permission checks are repeated at execution.
fn token(pid: u32, uid: u32, i: &Identity, action: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let boot = bounded_read("/proc/sys/kernel/random/boot_id").ok()?;
    let cgroup = bounded_read(&format!("/proc/{pid}/cgroup")).ok()?;
    if !app_scope(&cgroup, uid) {
        return None;
    }
    let exe = std::fs::metadata(format!("/proc/{pid}/exe")).ok()?;
    if !exe.is_file() {
        return None;
    }
    let data = format!(
        "{boot:?}:{uid}:{pid}:{}:{}:{:?}:{:?}:{}:{}:{action}",
        i.start,
        i.parent,
        i.name,
        cgroup,
        exe.dev(),
        exe.ino()
    );
    let hash = crate::duplicates::digest(data.as_bytes())?;
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for b in hash {
        write!(&mut out, "{b:02x}").ok()?;
    }
    Some(out)
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn plan(
    pid: u32,
    start: u64,
    parent: u32,
    name: &str,
) -> Option<(&'static str, String, Option<String>)> {
    let uid = scan::uid().ok()?;
    let fd = open_pidfd(pid)?;
    let i = eligible(pid, uid)?;
    if i.start != start || i.parent != parent || i.name != name || !send(&fd, 0) {
        return None;
    }
    let action = if i.state == b'T' { "resume" } else { "pause" };
    let terminate = if matches!(i.state, b'R' | b'S') {
        Some(token(pid, uid, &i, "terminate")?)
    } else {
        None
    };
    Some((action, token(pid, uid, &i, action)?, terminate))
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub fn plan(_: u32, _: u64, _: u32, _: &str) -> Option<(&'static str, String, Option<String>)> {
    None
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
unsafe extern "C" {
    fn syscall(number: c_long, ...) -> c_long;
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn open_pidfd(pid: u32) -> Option<OwnedFd> {
    // Verified Linux x86_64 UAPI: pidfd_open=434, pidfd_send_signal=424.
    let fd = unsafe { syscall(434, pid as c_int, 0 as c_int) };
    if fd < 0 || fd > i32::MAX as c_long {
        return None;
    }
    Some(unsafe { OwnedFd::from_raw_fd(fd as c_int) })
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn send(fd: &OwnedFd, signal: c_int) -> bool {
    unsafe {
        syscall(
            424,
            fd.as_raw_fd(),
            signal,
            std::ptr::null::<std::ffi::c_void>(),
            0 as c_int,
        ) == 0
    }
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn exited(fd: &OwnedFd, timeout_ms: c_int) -> bool {
    // POLLIN on the pinned pidfd indicates task exit, not merely a missing
    // numeric /proc entry. HUP/error/interrupt alone is not positive evidence.
    let mut p = PollFd {
        fd: fd.as_raw_fd(),
        events: 1,
        revents: 0,
    };
    unsafe { poll(&mut p, 1, timeout_ms) == 1 && p.revents & 1 != 0 }
}
fn allowed_action(action: &str, state: u8) -> bool {
    matches!(
        (action, state),
        ("pause" | "terminate", b'R' | b'S') | ("resume", b'T')
    )
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn execute(pid: u32, start: u64, action: &str, expected: &str) -> Option<String> {
    let uid = scan::uid().ok()?;
    let first = eligible(pid, uid)?;
    if first.start != start || token(pid, uid, &first, action)?.as_str() != expected {
        return None;
    }
    if !allowed_action(action, first.state) {
        return None;
    }
    let signal = match action {
        "pause" => 19,
        "resume" => 18,
        "terminate" => 15,
        _ => return None,
    };
    let fd = open_pidfd(pid)?;
    // Pin the kernel task before the last identity/scope check. No numeric PID
    // signal fallback. Credentials and cgroup can still change concurrently;
    // the kernel enforces signal permission at delivery.
    let last = eligible(pid, uid)?;
    if last.start != start
        || last.parent != first.parent
        || token(pid, uid, &last, action)?.as_str() != expected
        || !allowed_action(action, last.state)
    {
        return None;
    }
    // Persist a minimal intent before attempting a signal. The exclusive
    // journal lock is held across the action and bounded observation.
    let receipt = crate::audit::Receipt::begin(action).ok()?;
    let receipt_id = receipt.id();
    // Disk I/O can take time: repeat the target check after journaling.
    let ready = eligible(pid, uid).is_some_and(|i| {
        i.start == start
            && i.parent == first.parent
            && allowed_action(action, i.state)
            && token(pid, uid, &i, action).as_deref() == Some(expected)
    });
    if !ready || !send(&fd, signal) {
        receipt.finish("refused");
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut observed = action == "terminate" && exited(&fd, 500);
    if action != "terminate" {
        while let Some(i) = read_identity(pid) {
            if i.start != start || !send(&fd, 0) {
                break;
            }
            if (action == "pause" && i.state == b'T')
                || (action == "resume" && matches!(i.state, b'R' | b'S' | b'D'))
            {
                observed = true;
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let audit_recorded = receipt.finish(if observed { "observed" } else { "unconfirmed" });
    Some(format!("{{\"schema_version\":1,\"kind\":\"process_control\",\"pid\":{pid},\"start_ticks\":{start},\"action\":\"{action}\",\"signal_sent\":true,\"state_observed\":{observed},\"receipt_id\":{receipt_id},\"audit_recorded\":{audit_recorded}}}"))
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub fn execute(_: u32, _: u64, _: &str, _: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn termination_requires_running_or_sleeping_state() {
        for state in *b"RSTtZDX" {
            assert_eq!(
                allowed_action("terminate", state),
                matches!(state, b'R' | b'S')
            );
            assert!(!allowed_action("kill", state));
        }
    }
    #[test]
    fn policy_rejects_protected_and_unknown() {
        let prefix = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/";
        assert!(app_scope(&format!("{prefix}app-example.scope\n"), 1000));
        for n in [
            "app-gnome-shell.scope",
            "app-GoreeCloud.scope",
            "app-terminal.scope",
            "example.service",
            "app-foo.scope/child",
            "app-portal.scope",
        ] {
            assert!(!app_scope(&format!("{prefix}{n}"), 1000));
        }
        assert!(!app_scope(&format!("{prefix}app-example.scope"), 1001));
        assert!(!app_scope("0::/system.slice/foo.service", 1000));
        assert!(user_matches("Uid: 1000 1000 1000 1000", 1000));
        assert!(!user_matches("Uid: 1000 0 1000 1000", 1000));
        assert!(!user_matches("Uid: 0 0 0 0", 0));
        assert!(ancestor_protected(std::process::id()));
        assert!(plan(1, 1, 0, "init").is_none());
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn pidfd_pause_resume_disposable_child() {
        use std::process::Command;
        struct Fixture(std::process::Child);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let child = Fixture(Command::new("/usr/bin/sleep").arg("15").spawn().unwrap());
        let pid = child.0.id();
        let fd = open_pidfd(pid).expect("pidfd required for fixture");
        let wait = |paused: bool| {
            let end = Instant::now() + Duration::from_secs(2);
            while let Some(i) = read_identity(pid) {
                if (i.state == b'T') == paused {
                    return true;
                }
                if Instant::now() > end {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        };
        assert!(send(&fd, 19) && wait(true));
        assert!(send(&fd, 18) && wait(false));
        assert!(!exited(&fd, 0));
        assert!(send(&fd, 15) && exited(&fd, 2000));
    }
}
