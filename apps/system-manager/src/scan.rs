//! Metadata-only scan on Linux x86_64; no file data or paths returned.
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
}
impl Summary {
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
        json.push_str("]}");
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
    fn walk(&mut self, dir: &File, depth: usize) {
        if depth >= MAX_DEPTH || Instant::now() >= self.deadline {
            self.result.partial = true;
            return;
        }
        let iter = match fs::read_dir(fdpath(dir)) {
            Ok(v) => v,
            Err(_) => {
                self.result.unavailable += 1;
                self.result.partial = true;
                return;
            }
        };
        for entry in iter {
            if self.result.entries >= self.limit || Instant::now() >= self.deadline {
                self.result.partial = true;
                return;
            }
            self.result.entries += 1;
            let node = match entry.and_then(|e| open_node(&fdpath(dir).join(e.file_name()), false))
            {
                Ok(v) => v,
                Err(_) => {
                    self.result.unavailable += 1;
                    self.result.partial = true;
                    continue;
                }
            };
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
                self.walk(&node, depth + 1);
            } else if meta.is_file() {
                if !self.seen.insert((meta.dev(), meta.ino())) {
                    self.result.hardlinks += 1;
                    continue;
                }
                let Some(logical) = self.result.logical.checked_add(meta.len()) else {
                    self.result.partial = true;
                    return;
                };
                let Some(allocated) = meta
                    .blocks()
                    .checked_mul(512)
                    .and_then(|n| self.result.allocated.checked_add(n))
                else {
                    self.result.partial = true;
                    return;
                };
                let b = &mut self.result.buckets[bucket(meta.len())];
                b.logical += meta.len();
                b.allocated += allocated - self.result.allocated;
                b.files += 1;
                self.result.logical = logical;
                self.result.allocated = allocated;
                self.result.files += 1;
            } else {
                self.result.other += 1;
            }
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
fn scan_limit(path: &Path, limit: usize) -> io::Result<Summary> {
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
    scanner.walk(&root, 0);
    Ok(scanner.result)
}
pub fn scan(path: &Path) -> io::Result<Summary> {
    scan_limit(path, MAX_ENTRIES)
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
    fn scan_caps_and_refuses_unsafe_roots() {
        let f = fixture();
        let p = &f.0;
        fs::write(p.join("a"), b"a").unwrap();
        fs::write(p.join("b"), b"b").unwrap();
        assert!(scan_limit(p, 1).unwrap().partial);
        assert!(scan(Path::new("/")).is_err());
        assert!(scan(Path::new("relative")).is_err());
        symlink(p, p.join("link")).unwrap();
        assert!(scan(&p.join("link")).is_err());
        assert!(scan(&p.join("..")).is_err());
    }
}
