//! Fixed read-only systemctl adapter. No shell, unit arguments, descriptions or mutations.
use std::{
    fs,
    io::Read,
    os::unix::fs::MetadataExt,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
const MAX_OUTPUT: usize = 256 * 1024;
const MAX_ROWS: usize = 1024;
const SYSTEMCTL: &str = "/usr/bin/systemctl";
#[derive(Clone, Copy)]
enum Query {
    Loaded,
    Files,
}
impl Query {
    fn verb(self) -> &'static str {
        match self {
            Self::Loaded => "list-units",
            Self::Files => "list-unit-files",
        }
    }
    fn kind(self) -> &'static str {
        match self {
            Self::Loaded => "service_status",
            Self::Files => "startup_units",
        }
    }
}
fn safe_label(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-@:\\\\".contains(&b))
}
fn parse(input: &str, query: Query, scope: &str) -> (Vec<String>, bool) {
    let mut rows = Vec::new();
    let mut partial = false;
    let mut seen = std::collections::BTreeSet::new();
    for line in input.lines().filter(|l| !l.trim().is_empty()) {
        if rows.len() >= MAX_ROWS {
            partial = true;
            break;
        }
        let fields: Vec<_> = line.split_whitespace().take(4).collect();
        let required = match query {
            Query::Loaded => 4,
            Query::Files => 3,
        };
        if fields.len() < required
            || !fields[0].ends_with(".service")
            || !safe_label(fields[0], 255)
            || !fields[1..required].iter().all(|s| {
                !s.is_empty()
                    && s.len() <= 48
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            })
            || !seen.insert(fields[0])
        {
            partial = true;
            continue;
        }
        // Unit names may contain literal systemd backslash escapes. JSON-escape them;
        // descriptions and other trailing fields are never returned.
        let name = fields[0].replace('\\', "\\\\");
        let row=match query{
            Query::Loaded=>format!("{{\"scope\":\"{scope}\",\"unit\":\"{name}\",\"load\":\"{}\",\"active\":\"{}\",\"sub\":\"{}\"}}",fields[1],fields[2],fields[3]),
            Query::Files=>format!("{{\"scope\":\"{scope}\",\"unit\":\"{name}\",\"enablement\":\"{}\",\"preset\":\"{}\"}}",fields[1],fields[2])
        };
        rows.push(row);
    }
    (rows, partial)
}
fn capture(query: Query, user: bool, uid: u32) -> Option<String> {
    let meta = fs::symlink_metadata(SYSTEMCTL).ok()?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o022 != 0 || meta.mode() & 0o111 == 0 {
        return None;
    }
    let runtime = format!("/run/user/{uid}");
    if user {
        let m = fs::symlink_metadata(&runtime).ok()?;
        if !m.is_dir() || m.uid() != uid || m.mode() & 0o077 != 0 {
            return None;
        }
    }
    let mut cmd = Command::new(SYSTEMCTL);
    cmd.env_clear()
        .env("LC_ALL", "C")
        .env("PATH", "/usr/bin:/bin")
        .env("SYSTEMD_COLORS", "0")
        .env("SYSTEMD_URLIFY", "0")
        .args([
            if user { "--user" } else { "--system" },
            "--no-pager",
            "--no-ask-password",
            "--no-legend",
            "--plain",
            "--full",
            "--type=service",
            "--all",
            query.verb(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if user {
        cmd.env("XDG_RUNTIME_DIR", &runtime);
    }
    let mut child = cmd.spawn().ok()?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    let (tx, rx) = mpsc::sync_channel(1);
    let reader = std::thread::Builder::new().spawn(move || {
        let mut data = Vec::new();
        let result = stdout
            .take((MAX_OUTPUT + 1) as u64)
            .read_to_end(&mut data)
            .ok()
            .filter(|_| data.len() <= MAX_OUTPUT)
            .and_then(|_| String::from_utf8(data).ok());
        let _ = tx.send(result);
    });
    if reader.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(1500);
    let mut data = None;
    let mut done = false;
    loop {
        if data.is_none() {
            match rx.try_recv() {
                Ok(Some(s)) => data = Some(s),
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if !done {
            match child.try_wait() {
                Ok(Some(s)) if s.success() => done = true,
                Ok(Some(_)) | Err(_) => break,
                Ok(None) => {}
            }
        }
        if done && data.is_some() {
            return data;
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if !done {
        let _ = child.kill();
        let _ = child.wait();
    }
    None
}
fn observe(query: Query) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let uid = super::scan::uid().ok()?;
    let mut rows = Vec::new();
    let mut partial = false;
    let mut scopes = Vec::new();
    for (user, scope) in [(true, "user"), (false, "system")] {
        let result = capture(query, user, uid);
        let available = result.is_some();
        let (mut parsed, skipped) = result.map(|s| parse(&s, query, scope)).unwrap_or_default();
        let count = parsed.len();
        partial |= skipped || !available;
        scopes.push(format!("{{\"scope\":\"{scope}\",\"available\":{available},\"partial\":{skipped},\"count\":{count}}}"));
        rows.append(&mut parsed);
    }
    Some(format!("{{\"schema_version\":1,\"kind\":\"{}\",\"partial\":{partial},\"operations_supported\":false,\"scopes\":[{}],\"rows\":[{}]}}",query.kind(),scopes.join(","),rows.join(",")))
}
pub fn services() -> Option<String> {
    observe(Query::Loaded)
}
pub fn startup() -> Option<String> {
    observe(Query::Files)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_parser_minimizes() {
        let (rows,p)=parse("demo.service loaded active running secret command description\nbad/path.service loaded active running nope\nother.service loaded failed failed sensitive\n",Query::Loaded,"user");
        assert!(p);
        assert_eq!(rows.len(), 2);
        assert!(!rows.join("").contains("secret"));
        assert!(!rows.join("").contains("sensitive"));
        assert!(rows[1].contains("\"active\":\"failed\""));
    }
    #[test]
    fn startup_parser_and_bounds() {
        let (rows,p)=parse("demo.service enabled enabled\nfoo.service static -\ndemo.service disabled disabled\nbad.service invalid\n",Query::Files,"system");
        assert!(p);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].contains("\"enablement\":\"enabled\""));
        let mut s = String::new();
        for i in 0..MAX_ROWS + 1 {
            use std::fmt::Write;
            writeln!(&mut s, "demo{i}.service enabled enabled").unwrap();
        }
        let (rows, p) = parse(&s, Query::Files, "user");
        assert!(p);
        assert_eq!(rows.len(), MAX_ROWS);
    }
}
