//! Metadata-only scan on Linux x86_64; optional directory labels, no file data or paths.
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

// Linux x86_64 UAPI constants, verified against asm-generic/fcntl.h.
const O_PATH: i32 = 0o10000000;
const O_NOFOLLOW: i32 = 0o400000;
const O_DIRECTORY: i32 = 0o200000;
const MAX_ENTRIES: usize = 20_000;
const MAX_DEPTH: usize = 32;
pub(crate) fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "unsupported or unsafe scan target",
    )
}
pub(crate) fn fdpath(f: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", f.as_raw_fd()))
}
pub(crate) fn open_node(path: &Path, directory: bool) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(O_PATH | O_NOFOLLOW | if directory { O_DIRECTORY } else { 0 })
        .open(path)
}
pub(crate) fn open_root(path: &Path) -> io::Result<File> {
    if !path.is_absolute() {
        return Err(invalid());
    }
    let mut dir = open_node(Path::new("/"), true)?;
    let mut count = 0;
    for part in path.components() {
        match part {
            Component::RootDir => {}
            Component::Normal(name) => {
                count += 1;
                if count > MAX_DEPTH {
                    return Err(invalid());
                }
                dir = open_node(&fdpath(&dir).join(name), true)?;
            }
            _ => return Err(invalid()),
        }
    }
    // Refuse a whole-root traversal.
    if count == 0 {
        return Err(invalid());
    }
    Ok(dir)
}
pub(crate) fn mount_id(f: &File) -> io::Result<u64> {
    let s = super::bounded_read(&format!("/proc/self/fdinfo/{}", f.as_raw_fd()))?;
    let mut ids = s.lines().filter_map(|l| l.strip_prefix("mnt_id:"));
    let id = ids
        .next()
        .and_then(|s| s.trim().parse().ok())
        .ok_or_else(invalid)?;
    if ids.next().is_some() {
        return Err(invalid());
    }
    Ok(id)
}
#[derive(Default, Debug)]
struct Bucket {
    files: usize,
    logical: u64,
    allocated: u64,
}
fn bucket(bytes: u64) -> usize {
    match bytes {
        0..=1_048_575 => 0,
        1_048_576..=104_857_599 => 1,
        104_857_600..=1_073_741_823 => 2,
        _ => 3,
    }
}

// Optional display-only map. No absolute paths, file names or actionable identifiers.
const MAP_TOP: usize = 12;
const MAP_DEPTH: usize = 2;
#[derive(Default, Debug, Clone, Copy)]
struct Totals {
    files: usize,
    logical: u64,
    allocated: u64,
}
impl Totals {
    fn diff(self, old: Self) -> Self {
        Self {
            files: self.files - old.files,
            logical: self.logical - old.logical,
            allocated: self.allocated - old.allocated,
        }
    }
    fn add(&mut self, other: Self) {
        self.files += other.files;
        self.logical += other.logical;
        self.allocated += other.allocated;
    }
}
#[derive(Debug)]
struct Group {
    label: String,
    kind: &'static str,
    totals: Totals,
    children: Option<Vec<Group>>,
}
fn label(name: &std::ffi::OsStr) -> String {
    name.to_string_lossy().chars().map(|c|if c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}'|'\u{061c}'){'\u{fffd}'}else{c}).collect()
}
fn json_label(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}
impl Group {
    fn json(&self) -> String {
        let children = self
            .children
            .as_ref()
            .map(|v| group_json(v))
            .unwrap_or_else(|| "null".into());
        format!("{{\"label\":{},\"kind\":\"{}\",\"files\":{},\"logical_bytes\":{},\"allocated_bytes\":{},\"children\":{children}}}",json_label(&self.label),self.kind,self.totals.files,self.totals.logical,self.totals.allocated)
    }
}
fn group_json(groups: &[Group]) -> String {
    format!(
        "[{}]",
        groups.iter().map(Group::json).collect::<Vec<_>>().join(",")
    )
}
fn cap_groups(mut dirs: Vec<Group>, direct: Totals) -> Vec<Group> {
    dirs.sort_by(|a, b| {
        b.totals
            .allocated
            .cmp(&a.totals.allocated)
            .then(b.totals.logical.cmp(&a.totals.logical))
            .then(a.label.cmp(&b.label))
    });
    let mut other = Totals::default();
    let omitted = dirs.len().saturating_sub(MAP_TOP);
    for g in dirs.drain(MAP_TOP.min(dirs.len())..) {
        other.add(g.totals);
    }
    if omitted > 0 {
        dirs.push(Group {
            label: format!("{omitted} other folders"),
            kind: "other",
            totals: other,
            children: None,
        });
    }
    if direct.files > 0 {
        dirs.push(Group {
            label: "Direct files".into(),
            kind: "files",
            totals: direct,
            children: None,
        });
    }
    dirs
}

#[derive(Default, Debug)]
pub struct Summary {
    entries: usize,
    files: usize,
    directories: usize,
    logical: u64,
    allocated: u64,
    hardlinks: usize,
    symlinks: usize,
    other: usize,
    boundaries: usize,
    unavailable: usize,
    partial: bool,
    capacity: Option<crate::capacity::Capacity>,
    buckets: [Bucket; 4],
    map: Option<Vec<Group>>,
}
impl Summary {
    fn totals(&self) -> Totals {
        Totals {
            files: self.files,
            logical: self.logical,
            allocated: self.allocated,
        }
    }
    pub fn json(&self) -> String {
        let mut json = format!("{{\"schema_version\":1,\"kind\":\"directory_scan\",\"entries\":{},\"unique_files\":{},\"directories\":{},\"logical_bytes\":{},\"allocated_bytes\":{},\"duplicate_hardlinks\":{},\"symlinks_skipped\":{},\"special_skipped\":{},\"mount_boundaries_skipped\":{},\"unavailable\":{},\"partial\":{}}}",self.entries,self.files,self.directories,self.logical,self.allocated,self.hardlinks,self.symlinks,self.other,self.boundaries,self.unavailable,self.partial);
        json.pop();
        json.push_str(",\"filesystem\":");
        json.push_str(
            &self
                .capacity
                .as_ref()
                .map(|c| c.json())
                .unwrap_or_else(|| "null".into()),
        );
        let buckets = self
            .buckets
            .iter()
            .enumerate()
            .map(|(i, b)| {
                format!(
                    "{{\"index\":{i},\"files\":{},\"logical_bytes\":{},\"allocated_bytes\":{}}}",
                    b.files, b.logical, b.allocated
                )
            })
            .collect::<Vec<_>>();
        json.push_str(",\"size_buckets\":[");
        json.push_str(&buckets.join(","));
        json.push(']');
        if let Some(groups) = &self.map {
            json.push_str(",\"map_version\":1,\"map_groups\":");
            json.push_str(&group_json(groups));
        }
        json.push('}');
        json
    }
}
struct Scanner {
    mount: u64,
    device: u64,
    uid: u32,
    limit: usize,
    deadline: Instant,
    seen: HashSet<(u64, u64)>,
    result: Summary,
}
impl Scanner {
    fn walk(&mut self, dir: &File, depth: usize, mapped: bool) -> Vec<Group> {
        let capture = mapped && depth < MAP_DEPTH;
        let mut dirs = Vec::new();
        let mut direct = Totals::default();
        if depth >= MAX_DEPTH || Instant::now() >= self.deadline {
            self.result.partial = true;
            return dirs;
        }
        let iter = match fs::read_dir(fdpath(dir)) {
            Ok(v) => v,
            Err(_) => {
                self.result.unavailable += 1;
                self.result.partial = true;
                return dirs;
            }
        };
        for entry in iter {
            if self.result.entries >= self.limit || Instant::now() >= self.deadline {
                self.result.partial = true;
                break;
            }
            self.result.entries += 1;
            let node = match entry.and_then(|e| {
                let name = e.file_name();
                open_node(&fdpath(dir).join(&name), false).map(|f| (f, name))
            }) {
                Ok(v) => v,
                Err(_) => {
                    self.result.unavailable += 1;
                    self.result.partial = true;
                    continue;
                }
            };
            let (node, name) = node;
            let meta = match node.metadata() {
                Ok(v) => v,
                Err(_) => {
                    self.result.unavailable += 1;
                    self.result.partial = true;
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                self.result.symlinks += 1;
                continue;
            }
            if meta.dev() != self.device || mount_id(&node).ok() != Some(self.mount) {
                self.result.boundaries += 1;
                self.result.partial = true;
                continue;
            }
            if meta.uid() != self.uid {
                self.result.unavailable += 1;
                self.result.partial = true;
                continue;
            }
            if meta.is_dir() {
                if !self.seen.insert((meta.dev(), meta.ino())) {
                    self.result.partial = true;
                    continue;
                }
                self.result.directories += 1;
                let before = self.result.totals();
                let children = self.walk(&node, depth + 1, mapped);
                if capture {
                    dirs.push(Group {
                        label: label(&name),
                        kind: "folder",
                        totals: self.result.totals().diff(before),
                        children: (depth + 1 < MAP_DEPTH).then_some(children),
                    });
                }
            } else if meta.is_file() {
                if !self.seen.insert((meta.dev(), meta.ino())) {
                    self.result.hardlinks += 1;
                    continue;
                }
                let Some(logical) = self.result.logical.checked_add(meta.len()) else {
                    self.result.partial = true;
                    break;
                };
                let Some(allocated) = meta
                    .blocks()
                    .checked_mul(512)
                    .and_then(|n| self.result.allocated.checked_add(n))
                else {
                    self.result.partial = true;
                    break;
                };
                let b = &mut self.result.buckets[bucket(meta.len())];
                b.logical += meta.len();
                b.allocated += allocated - self.result.allocated;
                b.files += 1;
                self.result.logical = logical;
                self.result.allocated = allocated;
                self.result.files += 1;
                if capture {
                    direct.add(Totals {
                        files: 1,
                        logical: meta.len(),
                        allocated: meta.blocks() * 512,
                    });
                }
            } else {
                self.result.other += 1;
            }
        }
        if capture {
            cap_groups(dirs, direct)
        } else {
            Vec::new()
        }
    }
}
pub(crate) fn uid() -> io::Result<u32> {
    let text = super::bounded_read("/proc/self/status")?;
    let mut fields = text
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .ok_or_else(invalid)?
        .split_whitespace();
    let first = fields
        .next()
        .and_then(|v| v.parse::<u32>().ok())
        .ok_or_else(invalid)?;
    if first == 0
        || (0..3).any(|_| fields.next().and_then(|s| s.parse::<u32>().ok()) != Some(first))
    {
        return Err(invalid());
    }
    Ok(first)
}
fn scan_limit(path: &Path, limit: usize, mapped: bool) -> io::Result<Summary> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err(invalid());
    }
    let uid = uid()?;
    let root = open_root(path)?;
    let m = root.metadata()?;
    if m.uid() != uid {
        return Err(invalid());
    }
    let mut scanner = Scanner {
        mount: mount_id(&root)?,
        device: m.dev(),
        uid,
        limit,
        deadline: Instant::now() + Duration::from_secs(2),
        seen: HashSet::from([(m.dev(), m.ino())]),
        result: Summary {
            capacity: crate::capacity::for_fd(&root),
            ..Summary::default()
        },
    };
    let groups = scanner.walk(&root, 0, mapped);
    if mapped {
        scanner.result.map = Some(groups);
    }
    Ok(scanner.result)
}
pub fn scan(path: &Path) -> io::Result<Summary> {
    scan_limit(path, MAX_ENTRIES, false)
}

pub fn map(path: &Path) -> io::Result<Summary> {
    scan_limit(path, MAX_ENTRIES, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn fixture() -> Fixture {
        let p = std::env::temp_dir().join(format!(
            "gc-system-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Fixture(p)
    }
    #[test]
    fn bucket_boundaries() {
        assert_eq!(bucket(0), 0);
        assert_eq!(bucket(1_048_575), 0);
        assert_eq!(bucket(1_048_576), 1);
        assert_eq!(bucket(104_857_600), 2);
        assert_eq!(bucket(1_073_741_824), 3);
    }
    #[test]
    fn scan_metadata_deduplicates_and_ignores_links() {
        let f = fixture();
        let p = &f.0;
        fs::create_dir(p.join("sub")).unwrap();
        fs::write(p.join("sub/a"), b"hello").unwrap();
        fs::hard_link(p.join("sub/a"), p.join("b")).unwrap();
        let sparse = File::create(p.join("sparse")).unwrap();
        sparse.set_len(1024 * 1024).unwrap();
        symlink("/etc", p.join("outside")).unwrap();
        let s = scan(p).unwrap();
        assert_eq!(s.files, 2);
        assert_eq!(s.logical, 1024 * 1024 + 5);
        assert_eq!(s.hardlinks, 1);
        assert_eq!(s.symlinks, 1);
        assert_eq!(s.directories, 1);
        assert!(!s.partial);
        let actual = fs::metadata(p.join("sub/a")).unwrap().blocks() * 512
            + fs::metadata(p.join("sparse")).unwrap().blocks() * 512;
        assert_eq!(s.allocated, actual);
    }
    #[test]
    fn map_reconciles_and_redacts() {
        let f = fixture();
        let p = &f.0;
        fs::create_dir_all(p.join("alpha/sub")).unwrap();
        fs::write(p.join("alpha/sub/private-file"), b"abc").unwrap();
        fs::hard_link(p.join("alpha/sub/private-file"), p.join("link")).unwrap();
        fs::write(p.join("alpha/private-root"), b"defg").unwrap();
        for i in 0..14 {
            fs::create_dir(p.join(format!("folder{i}"))).unwrap();
        }
        let s = map(p).unwrap();
        let groups = s.map.as_ref().unwrap();
        assert!(groups.iter().any(|g| g.kind == "other"));
        fn check(groups: &[Group], total: Totals) {
            let mut sum = Totals::default();
            for g in groups {
                sum.add(g.totals);
                if let Some(children) = &g.children {
                    check(children, g.totals);
                }
            }
            assert_eq!(
                (sum.files, sum.logical, sum.allocated),
                (total.files, total.logical, total.allocated)
            );
        }
        check(groups, s.totals());
        assert!(!s.json().contains("private-file"));
        assert!(!s.json().contains("private-root"));
        assert!(!scan(p).unwrap().json().contains("map_groups"));
        assert!(map(Path::new("/")).is_err());
        assert_eq!(json_label("a\"\\b"), "\"a\\\"\\\\b\"");
        let limited = scan_limit(p, 3, true).unwrap();
        check(limited.map.as_ref().unwrap(), limited.totals());
        assert!(limited.partial);
    }
    #[test]
    fn scan_caps_and_refuses_unsafe_roots() {
        let f = fixture();
        let p = &f.0;
        fs::write(p.join("a"), b"a").unwrap();
        fs::write(p.join("b"), b"b").unwrap();
        assert!(scan_limit(p, 1, false).unwrap().partial);
        assert!(scan(Path::new("/")).is_err());
        assert!(scan(Path::new("relative")).is_err());
        symlink(p, p.join("link")).unwrap();
        assert!(scan(&p.join("link")).is_err());
        assert!(scan(&p.join("..")).is_err());
    }
}
