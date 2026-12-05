//! Filesystem capacity of an already-open owned directory. Linux/glibc x86_64 only.
use std::fs::File;
#[derive(Debug)]
pub(crate) struct Capacity {
    total: u64,
    free: u64,
    available: u64,
}
impl Capacity {
    pub(crate) fn json(&self) -> String {
        format!("{{\"total_bytes\":{},\"used_bytes\":{},\"free_bytes\":{},\"available_bytes\":{},\"reserved_bytes\":{}}}",self.total,self.total-self.free,self.free,self.available,self.free-self.available)
    }
}
fn capacity(blocks: u64, free: u64, available: u64, unit: u64) -> Option<Capacity> {
    if unit == 0 || available > free || free > blocks {
        return None;
    }
    Some(Capacity {
        total: blocks.checked_mul(unit)?,
        free: free.checked_mul(unit)?,
        available: available.checked_mul(unit)?,
    })
}
#[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
pub(crate) fn for_fd(file: &File) -> Option<Capacity> {
    use std::os::fd::AsRawFd;
    // glibc x86_64 struct statvfs: eleven unsigned long fields, six 32-bit
    // trailing fields (new glibc uses first for f_type). No tail fields read.
    #[repr(C)]
    struct StatVfs {
        bsize: u64,
        frsize: u64,
        blocks: u64,
        bfree: u64,
        bavail: u64,
        files: u64,
        ffree: u64,
        favail: u64,
        fsid: u64,
        flag: u64,
        namemax: u64,
        tail: [u32; 6],
    }
    const _: () = assert!(std::mem::size_of::<StatVfs>() == 112);
    extern "C" {
        fn fstatvfs(fd: i32, buf: *mut StatVfs) -> i32;
    }
    let mut stat = std::mem::MaybeUninit::<StatVfs>::zeroed();
    // SAFETY: file owns valid fd for duration; buffer matches verified glibc
    // x86_64 ABI, aligned and writable; zeroed padding/tail, read only on success.
    if unsafe { fstatvfs(file.as_raw_fd(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    let stat = unsafe { stat.assume_init() };
    capacity(stat.blocks, stat.bfree, stat.bavail, stat.frsize)
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu")))]
pub(crate) fn for_fd(_file: &File) -> Option<Capacity> {
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accounting() {
        assert_eq!(capacity(100,40,30,4096).unwrap().json(),"{\"total_bytes\":409600,\"used_bytes\":245760,\"free_bytes\":163840,\"available_bytes\":122880,\"reserved_bytes\":40960}");
        assert!(capacity(1, 2, 0, 4096).is_none());
        assert!(capacity(1, 1, 2, 4096).is_none());
        assert!(capacity(u64::MAX, 0, 0, 4096).is_none());
        assert!(capacity(1, 0, 0, 0).is_none());
    }
}
