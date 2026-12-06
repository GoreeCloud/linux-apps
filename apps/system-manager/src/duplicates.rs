//! Explicit opt-in content hashing of bounded, owned regular files.
use crate::scan::{fdpath, invalid, mount_id, open_node, open_root, uid};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::{Duration, Instant},
};
const MAX_ENTRIES: usize = 4096;
const MAX_FILES: usize = 256;
const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_READ: u64 = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 16;
// Linux x86_64 UAPI; require file ownership and do not fall back to atime updates.
const O_NOATIME: i32 = 0o1000000;
#[link(name = "crypto")]
extern "C" {
    fn SHA256(d: *const u8, n: usize, md: *mut u8) -> *mut u8;
}
pub(crate) fn digest(data: &[u8]) -> Option<[u8; 32]> {
    let mut result = [0u8; 32];
    // OpenSSL SHA256 one-shot ABI: reads exactly n bytes, writes 32 bytes
    // to our valid exclusive output buffer. No pointers retained.
    let ptr = unsafe { SHA256(data.as_ptr(), data.len(), result.as_mut_ptr()) };
    (ptr == result.as_mut_ptr()).then_some(result)
}
fn same(a: &Metadata, b: &Metadata) -> bool {
    b.is_file()
        && a.dev() == b.dev()
        && a.ino() == b.ino()
        && a.uid() == b.uid()
        && a.len() == b.len()
        && a.nlink() == b.nlink()
        && b.nlink() > 0
        && a.mtime() == b.mtime()
        && a.mtime_nsec() == b.mtime_nsec()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
}
struct Candidate {
    node: File,
    meta: Metadata,
}
#[derive(Default)]
struct Counts {
    entries: usize,
    eligible: usize,
    hardlinks: usize,
    symlinks: usize,
    excluded: usize,
    unavailable: usize,
    hashed: usize,
    changed: usize,
    read_bytes: u64,
    partial: bool,
}
struct Scanner {
    uid: u32,
    dev: u64,
    mount: u64,
    deadline: Instant,
    seen: HashSet<(u64, u64)>,
    candidates: BTreeMap<u64, Vec<Candidate>>,
    c: Counts,
}
impl Scanner {
    fn walk(&mut self, dir: &File, depth: usize) {
        if depth >= MAX_DEPTH {
            self.c.partial = true;
            return;
        }
        let Ok(entries) = fs::read_dir(fdpath(dir)) else {
            self.c.unavailable += 1;
            self.c.partial = true;
            return;
        };
        for entry in entries {
            if self.c.entries >= MAX_ENTRIES
                || self.c.eligible >= MAX_FILES
                || Instant::now() >= self.deadline
            {
                self.c.partial = true;
                break;
            }
            self.c.entries += 1;
            let Ok(node) = entry.and_then(|e| open_node(&fdpath(dir).join(e.file_name()), false))
            else {
                self.c.unavailable += 1;
                self.c.partial = true;
                continue;
            };
            let Ok(meta) = node.metadata() else {
                self.c.unavailable += 1;
                self.c.partial = true;
                continue;
            };
            if meta.file_type().is_symlink() {
                self.c.symlinks += 1;
                continue;
            }
            if meta.uid() != self.uid
                || meta.dev() != self.dev
                || mount_id(&node).ok() != Some(self.mount)
            {
                self.c.unavailable += 1;
                self.c.partial = true;
                continue;
            }
            if !self.seen.insert((meta.dev(), meta.ino())) {
                if meta.is_file() {
                    self.c.hardlinks += 1;
                } else {
                    self.c.partial = true;
                }
                continue;
            }
            if meta.is_dir() {
                self.walk(&node, depth + 1);
            } else if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_FILE {
                self.c.eligible += 1;
                self.candidates
                    .entry(meta.len())
                    .or_default()
                    .push(Candidate { node, meta });
            } else {
                self.c.excluded += 1;
            }
        }
    }
    fn hash(&mut self, c: &Candidate) -> Option<[u8; 32]> {
        if Instant::now() >= self.deadline
            || self.c.read_bytes.checked_add(c.meta.len())? > MAX_READ
        {
            self.c.partial = true;
            return None;
        }
        // Open the held inode, not a potentially replaced directory entry.
        let mut f = match OpenOptions::new()
            .read(true)
            .custom_flags(O_NOATIME)
            .open(fdpath(&c.node))
        {
            Ok(f) => f,
            Err(_) => {
                self.c.unavailable += 1;
                self.c.partial = true;
                return None;
            }
        };
        if !f.metadata().ok().is_some_and(|m| same(&c.meta, &m)) {
            self.c.changed += 1;
            self.c.partial = true;
            return None;
        }
        let mut data = Vec::with_capacity(c.meta.len() as usize);
        let mut remaining = c.meta.len();
        let mut buf = [0u8; 65536];
        while remaining > 0 {
            if Instant::now() >= self.deadline {
                self.c.partial = true;
                return None;
            }
            let take = remaining.min(buf.len() as u64) as usize;
            let n = match f.read(&mut buf[..take]) {
                Ok(n) if n > 0 => n,
                _ => {
                    self.c.changed += 1;
                    self.c.partial = true;
                    return None;
                }
            };
            data.extend_from_slice(&buf[..n]);
            remaining -= n as u64;
            self.c.read_bytes += n as u64;
        }
        if !f.metadata().ok().is_some_and(|m| same(&c.meta, &m)) {
            self.c.changed += 1;
            self.c.partial = true;
            return None;
        }
        let hash = digest(&data);
        if hash.is_some() {
            self.c.hashed += 1;
        } else {
            self.c.partial = true;
        }
        hash
    }
    fn finish(mut self) -> String {
        let candidates = std::mem::take(&mut self.candidates);
        let mut groups = Vec::new();
        // Size prefilter avoids reading files without a same-size candidate.
        for (size, bucket) in candidates {
            if bucket.len() < 2 {
                continue;
            }
            let mut matches: BTreeMap<[u8; 32], Vec<Candidate>> = BTreeMap::new();
            for c in bucket {
                if let Some(hash) = self.hash(&c) {
                    matches.entry(hash).or_default().push(c);
                }
            }
            for (_, mut members) in matches {
                members.retain(|c| {
                    let valid = c.node.metadata().ok().is_some_and(|m| same(&c.meta, &m));
                    if !valid {
                        self.c.changed += 1;
                        self.c.partial = true;
                    }
                    valid
                });
                if members.len() >= 2 {
                    groups.push((size, members.len()));
                }
            }
        }
        groups.sort_by(|a, b| {
            (b.0 * (b.1 as u64 - 1))
                .cmp(&(a.0 * (a.1 as u64 - 1)))
                .then(b.0.cmp(&a.0))
                .then(b.1.cmp(&a.1))
        });
        let files: usize = groups.iter().map(|g| g.1).sum();
        let redundant: u64 = groups.iter().map(|g| g.0 * (g.1 as u64 - 1)).sum();
        let rows=groups.iter().enumerate().map(|(i,(size,count))|format!("{{\"group\":{},\"file_bytes\":{size},\"copies\":{count},\"redundant_logical_bytes\":{}}}",i+1,size*(*count as u64-1))).collect::<Vec<_>>();
        let c = self.c;
        format!("{{\"schema_version\":1,\"kind\":\"duplicate_inventory\",\"algorithm\":\"sha256\",\"operations_supported\":false,\"partial\":{},\"entries\":{},\"eligible_files\":{},\"hashed_files\":{},\"bytes_read\":{},\"hardlinks_skipped\":{},\"symlinks_skipped\":{},\"excluded_files_or_special\":{},\"unavailable\":{},\"changed\":{},\"duplicate_files\":{files},\"redundant_logical_bytes\":{redundant},\"groups\":[{}]}}",c.partial,c.entries,c.eligible,c.hashed,c.read_bytes,c.hardlinks,c.symlinks,c.excluded,c.unavailable,c.changed,rows.join(","))
    }
}
pub fn observe(path: &Path) -> io::Result<String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err(invalid());
    }
    let user = uid()?;
    let root = open_root(path)?;
    let meta = root.metadata()?;
    if meta.uid() != user {
        return Err(invalid());
    }
    let mut scanner = Scanner {
        uid: user,
        dev: meta.dev(),
        mount: mount_id(&root)?,
        deadline: Instant::now() + Duration::from_secs(2),
        seen: HashSet::from([(meta.dev(), meta.ino())]),
        candidates: BTreeMap::new(),
        c: Counts::default(),
    };
    scanner.walk(&root, 0);
    Ok(scanner.finish())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_sha256() {
        let d = digest(b"abc").unwrap();
        assert_eq!(
            d,
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad
            ]
        );
        assert_ne!(digest(b"abc"), digest(b"abd"));
    }
    #[test]
    fn metadata_change_rejected() {
        let root = std::env::temp_dir().join(format!("gc-duplicate-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("fixture");
        fs::write(&path, b"abc").unwrap();
        let node = open_node(&path, false).unwrap();
        let old = node.metadata().unwrap();
        fs::write(&path, b"changed").unwrap();
        assert!(!same(&old, &node.metadata().unwrap()));
        fs::remove_dir_all(&root).unwrap();
    }
}
