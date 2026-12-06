//! Bounded local administrative receipts; no process identifiers or secrets.
use crate::scan::{fdpath, invalid, open_node, open_root, uid};
#[cfg(test)]
use std::fs;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 64 * 1024;
const RESERVED: u64 = 256;
const NOFOLLOW: i32 = 0o400000;
const NONBLOCK: i32 = 0o4000;
const NAME: &str = "operations.tsv";
unsafe extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

// flock is attached to the open file description. Closing only this File
// can leave the lock held by a duplicate or a transient fork/exec child.
// Explicitly release it before closing, on success and every error path.
struct LockedFile(File);
impl std::ops::Deref for LockedFile {
    type Target = File;
    fn deref(&self) -> &File {
        &self.0
    }
}
impl std::ops::DerefMut for LockedFile {
    fn deref_mut(&mut self) -> &mut File {
        &mut self.0
    }
}
impl Drop for LockedFile {
    fn drop(&mut self) {
        // LOCK_UN; close remains the fallback if unlocking fails.
        let _ = unsafe { flock(self.0.as_raw_fd(), 8) };
    }
}
fn lock(f: File, write: bool) -> io::Result<LockedFile> {
    if unsafe { flock(f.as_raw_fd(), (if write { 2 } else { 1 }) | 4) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(LockedFile(f))
}
fn check_dir(d: &File, owner: u32, private: bool) -> io::Result<()> {
    let m = d.metadata()?;
    if !m.is_dir()
        || m.uid() != owner
        || m.mode() & 0o002 != 0
        || (private && m.mode() & 0o777 != 0o700)
    {
        return Err(invalid());
    }
    Ok(())
}
fn child_dir(d: &File, name: &str, owner: u32, private: bool, create: bool) -> io::Result<File> {
    let path = fdpath(d).join(name);
    let next = match open_node(&path, true) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => File::open(fdpath(d))?.sync_all()?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            open_node(&path, true)?
        }
        Err(e) => return Err(e),
    };
    check_dir(&next, owner, private)?;
    Ok(next)
}
fn root(create: bool) -> io::Result<File> {
    let owner = uid()?;
    let state = std::env::var_os("XDG_STATE_HOME").filter(|s| !s.is_empty());
    let base = if let Some(path) = state {
        let d = open_root(&PathBuf::from(path))?;
        check_dir(&d, owner, false)?;
        d
    } else {
        let home = PathBuf::from(std::env::var_os("HOME").ok_or_else(invalid)?);
        let d = open_root(&home)?;
        check_dir(&d, owner, false)?;
        let local = child_dir(&d, ".local", owner, false, create)?;
        child_dir(&local, "state", owner, false, create)?
    };
    let vendor = child_dir(&base, "goreecloud", owner, true, create)?;
    child_dir(&vendor, "system-manager", owner, true, create)
}
fn file_ok(f: &File, owner: u32) -> io::Result<()> {
    let m = f.metadata()?;
    if !m.is_file()
        || m.uid() != owner
        || m.nlink() != 1
        || m.mode() & 0o7777 != 0o600
        || m.len() > LIMIT
    {
        return Err(invalid());
    }
    Ok(())
}
fn open_journal(d: &File, owner: u32, write: bool) -> io::Result<LockedFile> {
    check_dir(d, owner, true)?;
    let path = fdpath(d).join(NAME);
    let f = match open_node(&path, false) {
        Ok(node) => {
            file_ok(&node, owner)?;
            // Reopen the exact checked inode, never an unchecked pathname.
            OpenOptions::new()
                .read(true)
                .append(write)
                .open(fdpath(&node))?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound && write => {
            let f = OpenOptions::new()
                .read(true)
                .append(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(NOFOLLOW | NONBLOCK)
                .open(path)?;
            File::open(fdpath(d))?.sync_all()?;
            f
        }
        Err(e) => return Err(e),
    };
    file_ok(&f, owner)?;
    let f = lock(f, write)?;
    file_ok(&f, owner)?;
    Ok(f)
}
#[derive(Default)]
struct Counts {
    attempts: u64,
    observed: u64,
    unconfirmed: u64,
    refused: u64,
    incomplete: u64,
}
fn action_valid(a: &str) -> bool {
    matches!(a, "pause" | "resume" | "terminate")
}
fn parse(data: &str) -> io::Result<Counts> {
    if !data.is_empty() && !data.ends_with('\n') {
        return Err(invalid());
    }
    let mut counts = Counts::default();
    let mut pending: Option<(u64, &str)> = None;
    let mut offset = 0u64;
    for row in data.split_terminator('\n') {
        let f: Vec<_> = row.split('\t').collect();
        if f.len() != 5 || f[0] != "v1" || !action_valid(f[3]) {
            return Err(invalid());
        }
        let id = f[1].parse::<u64>().map_err(|_| invalid())?;
        let _: u64 = f[2].parse().map_err(|_| invalid())?;
        match f[4] {
            "intent" if id == offset => {
                if pending.is_some() {
                    counts.incomplete += 1;
                }
                counts.attempts += 1;
                pending = Some((id, f[3]));
            }
            "observed" | "unconfirmed" | "refused" if pending == Some((id, f[3])) => {
                match f[4] {
                    "observed" => counts.observed += 1,
                    "unconfirmed" => counts.unconfirmed += 1,
                    _ => counts.refused += 1,
                }
                pending = None;
            }
            _ => return Err(invalid()),
        }
        offset += row.len() as u64 + 1;
    }
    if pending.is_some() {
        counts.incomplete += 1;
    }
    Ok(counts)
}
fn read(f: &mut File) -> io::Result<(Counts, u64)> {
    f.seek(SeekFrom::Start(0))?;
    let mut data = String::new();
    (&mut *f).take(LIMIT + 1).read_to_string(&mut data)?;
    if data.len() as u64 > LIMIT {
        return Err(invalid());
    }
    Ok((parse(&data)?, data.len() as u64))
}
fn stamp() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .ok_or_else(invalid)
}
fn append(f: &mut File, id: u64, action: &str, phase: &str) -> io::Result<()> {
    let line = format!("v1\t{id}\t{}\t{action}\t{phase}\n", stamp()?);
    if f.metadata()?.len().saturating_add(line.len() as u64) > LIMIT {
        return Err(invalid());
    }
    f.write_all(line.as_bytes())?;
    f.sync_all()
}
pub(crate) struct Receipt {
    file: LockedFile,
    id: u64,
    action: String,
}
impl Receipt {
    pub(crate) fn begin(action: &str) -> io::Result<Self> {
        Self::begin_at(&root(true)?, uid()?, action)
    }
    fn begin_at(dir: &File, owner: u32, action: &str) -> io::Result<Self> {
        if !action_valid(action) {
            return Err(invalid());
        }
        let mut file = open_journal(dir, owner, true)?;
        let (_, id) = read(&mut file)?;
        if id > LIMIT - RESERVED {
            return Err(invalid());
        }
        append(&mut file, id, action, "intent")?;
        Ok(Self {
            file,
            id,
            action: action.to_owned(),
        })
    }
    pub(crate) fn id(&self) -> u64 {
        self.id
    }
    pub(crate) fn finish(mut self, phase: &str) -> bool {
        matches!(phase, "observed" | "unconfirmed" | "refused")
            && append(&mut self.file, self.id, &self.action, phase).is_ok()
    }
}
pub fn summary() -> io::Result<String> {
    let result = (|| {
        let dir = root(false)?;
        let mut f = open_journal(&dir, uid()?, false)?;
        read(&mut f)
    })();
    let (c, bytes) = match result {
        Ok(v) => v,
        Err(e) if e.kind() == io::ErrorKind::NotFound => (Counts::default(), 0),
        Err(e) => return Err(e),
    };
    Ok(format!("{{\"schema_version\":1,\"kind\":\"operation_audit\",\"attempts\":{},\"observed\":{},\"unconfirmed\":{},\"refused\":{},\"incomplete\":{},\"bytes\":{bytes},\"limit_bytes\":{LIMIT},\"capacity_available\":{}}}",c.attempts,c.observed,c.unconfirmed,c.refused,c.incomplete,bytes<=LIMIT-RESERVED))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parser_distinguishes_unknown_and_refused() {
        let a = "v1\t0\t1\tpause\tintent\n";
        let b = format!(
            "{a}v1\t{}\t2\tresume\tintent\nv1\t{}\t3\tresume\trefused\n",
            a.len(),
            a.len()
        );
        let c = parse(&b).unwrap();
        assert_eq!((c.attempts, c.incomplete, c.refused), (2, 1, 1));
        for bad in [
            "v1\t0\t1\tpause\tobserved\n",
            "v1\t0\t1\tkill\tintent\n",
            "v1\t0\t1\tpause\tintent",
            "v1\t1\t1\tpause\tintent\n",
        ] {
            assert!(parse(bad).is_err());
        }
    }
    #[test]
    fn durable_receipt_and_lock_and_unsafe_inputs() {
        let owner = match uid() {
            Ok(v) => v,
            Err(_) => return,
        };
        let path = std::env::temp_dir().join(format!(
            "gc-system-audit-test-{}-{}",
            std::process::id(),
            stamp().unwrap()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(path.clone());
        let dir = open_root(&path).unwrap();
        let receipt = Receipt::begin_at(&dir, owner, "pause").unwrap();
        assert_eq!(receipt.id(), 0);
        let retained = receipt.file.try_clone().unwrap();
        assert!(Receipt::begin_at(&dir, owner, "resume").is_err());
        assert!(receipt.finish("observed"));
        // The duplicate stays open while another writer acquires the lock.
        let receipt = Receipt::begin_at(&dir, owner, "terminate").unwrap();
        let abandoned = receipt.file.try_clone().unwrap();
        drop(receipt); // Simulated interrupted action, not a claim of delivery.
        let (c, _) = read(&mut open_journal(&dir, owner, false).unwrap()).unwrap();
        assert_eq!((c.attempts, c.observed, c.incomplete), (2, 1, 1));
        drop(retained);
        drop(abandoned);
        fs::hard_link(path.join(NAME), path.join("alias")).unwrap();
        assert!(Receipt::begin_at(&dir, owner, "resume").is_err());
        fs::remove_file(path.join("alias")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path.join(NAME), fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Receipt::begin_at(&dir, owner, "resume").is_err());
        fs::set_permissions(path.join(NAME), fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(path.join(NAME), b"invalid\n").unwrap();
        assert!(Receipt::begin_at(&dir, owner, "resume").is_err());
        let mut full = String::new();
        while full.len() as u64 <= LIMIT - RESERVED {
            let id = full.len();
            full.push_str(&format!(
                "v1\t{id}\t1\tpause\tintent\nv1\t{id}\t2\tpause\tobserved\n"
            ));
        }
        fs::write(path.join(NAME), &full).unwrap();
        assert!(Receipt::begin_at(&dir, owner, "resume").is_err());
        assert_eq!(fs::read_to_string(path.join(NAME)).unwrap(), full);
        fs::remove_file(path.join(NAME)).unwrap();
        std::os::unix::fs::symlink("/dev/null", path.join(NAME)).unwrap();
        assert!(Receipt::begin_at(&dir, owner, "resume").is_err());
    }
}
