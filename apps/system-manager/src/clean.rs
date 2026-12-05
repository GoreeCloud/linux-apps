//! Preview-only thumbnail-cache rule; no deletion, content reads, or path output.
use crate::scan::{fdpath, invalid, mount_id, open_node, open_root, uid};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const AGE_SECONDS: i64 = 30 * 24 * 60 * 60;
const MAX_ENTRIES: usize = 5000;
const SIZES: [&str; 4] = ["normal", "large", "x-large", "xx-large"];
fn thumbnail_name(name: &std::ffi::OsStr) -> bool {
    let Some(n) = name.to_str().and_then(|s| s.strip_suffix(".png")) else {
        return false;
    };
    n.len() == 32
        && n.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn old_enough(mtime: i64, atime: i64, now: i64) -> bool {
    let old = |t: i64| t > 0 && now.checked_sub(t).is_some_and(|age| age >= AGE_SECONDS);
    old(mtime) && old(atime)
}
#[derive(Default)]
struct Row {
    count: u64,
    allocated: u64,
    logical: u64,
}
#[derive(Default)]
struct Preview {
    rows: [Row; 4],
    entries: usize,
    excluded: usize,
    unavailable: usize,
    partial: bool,
    present: bool,
}
impl Preview {
    fn json(&self) -> String {
        let rows=self.rows.iter().zip(SIZES).map(|(r,n)|format!("{{\"rule\":\"thumbnail_{n}\",\"candidate_files\":{},\"allocated_bytes\":{},\"logical_bytes\":{}}}",r.count,r.allocated,r.logical)).collect::<Vec<_>>().join(",");
        format!("{{\"schema_version\":1,\"kind\":\"clean_preview\",\"policy_version\":1,\"minimum_age_days\":30,\"execution_supported\":false,\"cache_present\":{},\"entries\":{},\"excluded\":{},\"unavailable\":{},\"partial\":{},\"rows\":[{rows}]}}",self.present,self.entries,self.excluded,self.unavailable,self.partial)
    }
}
fn cache_base() -> io::Result<PathBuf> {
    if let Some(p) = std::env::var_os("XDG_CACHE_HOME").filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        if p.is_absolute() {
            return Ok(p);
        }
        // Per XDG, relative paths are ignored.
    }
    let home = std::env::var_os("HOME").ok_or_else(invalid)?;
    let home = PathBuf::from(home);
    if !home.is_absolute() || home == Path::new("/") {
        return Err(invalid());
    }
    Ok(home.join(".cache"))
}
fn inspect(base: &Path, now: i64, limit: usize) -> io::Result<Preview> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err(invalid());
    }
    let user = uid()?;
    let mut out = Preview::default();
    let cache = match open_root(base) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    let meta = cache.metadata()?;
    if meta.uid() != user {
        return Err(invalid());
    }
    let mount = mount_id(&cache)?;
    let thumbs = match open_node(&fdpath(&cache).join("thumbnails"), true) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    let same = |f: &fs::File| {
        f.metadata()
            .is_ok_and(|m| m.uid() == user && m.dev() == meta.dev())
            && mount_id(f).ok() == Some(mount)
    };
    if !same(&thumbs) {
        return Err(invalid());
    }
    out.present = true;
    let deadline = Instant::now() + Duration::from_secs(2);
    'sizes: for (index, size) in SIZES.iter().enumerate() {
        let dir = match open_node(&fdpath(&thumbs).join(size), true) {
            Ok(f) if same(&f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            _ => {
                out.partial = true;
                out.unavailable += 1;
                continue;
            }
        };
        let iter = match fs::read_dir(fdpath(&dir)) {
            Ok(v) => v,
            Err(_) => {
                out.partial = true;
                out.unavailable += 1;
                continue;
            }
        };
        for entry in iter {
            if out.entries >= limit || Instant::now() >= deadline {
                out.partial = true;
                break 'sizes;
            }
            out.entries += 1;
            let entry = match entry {
                Ok(e) => e,
                Err(_) => {
                    out.unavailable += 1;
                    out.partial = true;
                    continue;
                }
            };
            if !thumbnail_name(&entry.file_name()) {
                out.excluded += 1;
                continue;
            }
            let node = match open_node(&fdpath(&dir).join(entry.file_name()), false) {
                Ok(f) => f,
                Err(_) => {
                    out.unavailable += 1;
                    out.partial = true;
                    continue;
                }
            };
            let m = match node.metadata() {
                Ok(m) => m,
                Err(_) => {
                    out.unavailable += 1;
                    out.partial = true;
                    continue;
                }
            };
            if !m.is_file()
                || m.nlink() != 1
                || !same(&node)
                || !old_enough(m.mtime(), m.atime(), now)
            {
                out.excluded += 1;
                continue;
            }
            let r = &mut out.rows[index];
            let Some(a) = m
                .blocks()
                .checked_mul(512)
                .and_then(|n| r.allocated.checked_add(n))
            else {
                out.partial = true;
                break 'sizes;
            };
            let Some(b) = r.logical.checked_add(m.len()) else {
                out.partial = true;
                break 'sizes;
            };
            r.allocated = a;
            r.logical = b;
            r.count += 1;
        }
    }
    Ok(out)
}
pub fn preview() -> io::Result<String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| invalid())?
        .as_secs();
    Ok(inspect(
        &cache_base()?,
        i64::try_from(now).map_err(|_| invalid())?,
        MAX_ENTRIES,
    )?
    .json())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filename_and_age_policy() {
        assert!(thumbnail_name(std::ffi::OsStr::new(
            "0123456789abcdef0123456789abcdef.png"
        )));
        for bad in [
            "cookies.sqlite",
            "A123456789abcdef0123456789abcdef.png",
            "0123456789abcdef0123456789abcdef.jpg",
            "a.png",
        ] {
            assert!(!thumbnail_name(std::ffi::OsStr::new(bad)));
        }
        assert!(old_enough(1, 1, AGE_SECONDS + 1));
        assert!(!old_enough(1, 2, AGE_SECONDS + 1));
        assert!(!old_enough(0, 1, AGE_SECONDS + 1));
        assert!(!old_enough(99999999, 1, AGE_SECONDS + 1));
    }
    #[test]
    fn policy_is_preview_only() {
        let p = Preview::default().json();
        assert!(p.contains("\"execution_supported\":false"));
        assert!(p.contains("\"cache_present\":false"));
    }
}
