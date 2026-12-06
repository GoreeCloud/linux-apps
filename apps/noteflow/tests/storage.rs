#![forbid(unsafe_code)]
use noteflow::Store;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "noteflow-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        Self(p)
    }
    fn store(&self) -> Store {
        Store::open(&self.0).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn persistence() {
    let f = Fixture::new();
    let n = f.store().create("Title", "hello world").unwrap();
    assert_eq!(f.store().get(n.id).unwrap(), Some(n));
    f.store().check().unwrap();
}
#[test]
fn revisions() {
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let n = a.create("A", "initial").unwrap();
    let n2 = b.update(n.id, 1, "A", "edited").unwrap();
    assert_eq!(n2.revision, 2);
    assert!(a.update(n.id, 1, "A", "stale").is_err());
    assert_eq!(a.get(n.id).unwrap().unwrap().body, "edited");
}
#[test]
fn index() {
    let f = Fixture::new();
    let a = f.store();
    let n = a.create("Shopping", "fresh coffee beans").unwrap();
    assert_eq!(a.search("coffee beans").unwrap().len(), 1);
    assert!(a.search("coffee OR absent").unwrap().is_empty());
    a.update(n.id, 1, "Shopping", "tea leaves").unwrap();
    assert!(a.search("coffee").unwrap().is_empty());
    assert_eq!(a.search("tea").unwrap().len(), 1);
}
#[test]
fn states() {
    let f = Fixture::new();
    let a = f.store();
    let n = a.create("A", "first").unwrap();
    let b = a.create("B", "second").unwrap();
    let n = a.state(n.id, n.revision, "pin").unwrap();
    assert_eq!(a.list("active").unwrap()[0].id, n.id);
    let n = a.state(n.id, n.revision, "archive").unwrap();
    assert_eq!(a.list("active").unwrap()[0].id, b.id);
    assert!(a.search("first").unwrap().is_empty());
    let n = a.state(n.id, n.revision, "trash").unwrap();
    assert!(a.list("archive").unwrap().is_empty());
    assert_eq!(a.list("trash").unwrap().len(), 1);
    let n = a.state(n.id, n.revision, "restore").unwrap();
    assert!(n.archived && !n.trashed);
}
#[test]
fn bounds() {
    let f = Fixture::new();
    let a = f.store();
    assert!(a.create(" ", "\n").is_err());
    assert!(a.create(&"x".repeat(1025), "").is_err());
    assert!(a.create("A", "a\0b").is_err());
    assert!(a.search("").is_err());
}
#[test]
fn permissions() {
    let f = Fixture::new();
    drop(f.store());
    assert_eq!(
        fs::metadata(&f.0).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(f.0.join("noteflow.db"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(Store::open(&f.0).is_err());
}
#[test]
fn symlink_rejected() {
    let f = Fixture::new();
    let g = Fixture::new();
    drop(f.store());
    fs::create_dir(&g.0).unwrap();
    fs::set_permissions(&g.0, fs::Permissions::from_mode(0o700)).unwrap();
    std::os::unix::fs::symlink(f.0.join("noteflow.db"), g.0.join("noteflow.db")).unwrap();
    assert!(Store::open(&g.0).is_err());
}
#[test]
fn foreign_db_rejected() {
    let f = Fixture::new();
    drop(f.store());
    let c = rusqlite::Connection::open(f.0.join("noteflow.db")).unwrap();
    c.pragma_update(None, "user_version", 99).unwrap();
    drop(c);
    assert!(Store::open(&f.0).is_err());
}

#[test]
fn bundled_sqlite_version_and_summaries() {
    assert_eq!(rusqlite::version(), "3.54.1");
    let f = Fixture::new();
    let a = f.store();
    let body = "coffee ".repeat(300);
    let n = a.create("Long note", &body).unwrap();
    let preview = a.summaries("active").unwrap().pop().unwrap();
    assert_eq!(preview.body.chars().count(), 600);
    assert_eq!(
        a.search_summaries("coffee").unwrap()[0]
            .body
            .chars()
            .count(),
        600
    );
    assert_eq!(a.get(n.id).unwrap().unwrap().body, body);
}
