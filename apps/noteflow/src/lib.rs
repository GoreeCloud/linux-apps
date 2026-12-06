#![forbid(unsafe_code)]
#[cfg(not(target_os = "linux"))]
compile_error!("Noteflow supports Linux only.");

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use std::{
    error::Error,
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;
pub const MAX_BODY: usize = 1_048_576;
pub const MAX_TITLE: usize = 1024;
const LIMIT: i64 = 200;
const APP_ID: i64 = 0x4e46574c;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub archived: bool,
    pub trashed: bool,
    pub revision: i64,
}

pub struct Store(Connection);
fn invalid(message: &str) -> Box<dyn Error> {
    io::Error::new(io::ErrorKind::InvalidInput, message).into()
}

pub fn default_directory() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(p.join("noteflow"));
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| invalid("absolute HOME required"))?;
    Ok(home.join(".local/share/noteflow"))
}

fn private_directory(dir: &Path) -> Result<()> {
    if !dir.is_absolute() {
        return Err(invalid("data directory must be absolute"));
    }
    let uid = fs::metadata("/proc/self")?.uid();
    if uid == 0 {
        return Err(invalid("do not run Noteflow as root"));
    }
    if !dir.exists() {
        let parent = dir.parent().ok_or_else(|| invalid("missing parent"))?;
        fs::create_dir_all(parent)?;
        match fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    let m = fs::symlink_metadata(dir)?;
    if !m.is_dir() || m.uid() != uid || m.mode() & 0o077 != 0 {
        return Err(invalid(
            "data directory must be owned, private and not a symlink",
        ));
    }
    Ok(())
}

fn validate(title: &str, body: &str) -> Result<()> {
    if title.len() > MAX_TITLE
        || body.len() > MAX_BODY
        || title.contains('\0')
        || body.contains('\0')
    {
        return Err(invalid("note exceeds byte limits or contains NUL"));
    }
    if title.trim().is_empty() && body.trim().is_empty() {
        return Err(invalid("empty note"));
    }
    Ok(())
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        title: r.get(1)?,
        body: r.get(2)?,
        pinned: r.get(3)?,
        archived: r.get(4)?,
        trashed: r.get(5)?,
        revision: r.get(6)?,
    })
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        private_directory(dir)?;
        let db = dir.join("noteflow.db");
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&db)
        {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
        let m = fs::symlink_metadata(&db)?;
        if !m.is_file()
            || m.uid() != fs::metadata("/proc/self")?.uid()
            || m.nlink() != 1
            || m.mode() & 0o077 != 0
        {
            return Err(invalid("database must be an owned private regular file"));
        }
        let mut c = Connection::open_with_flags(
            db,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        c.busy_timeout(Duration::from_secs(5))?;
        c.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;",
        )?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let id: i64 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
        if version == 0 && id == 0 {
            let tables: i64 = tx.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )?;
            if tables != 0 {
                return Err(invalid("refusing unrecognized database"));
            }
            tx.execute_batch(include_str!("../migrations/001.sql"))?;
            tx.pragma_update(None, "application_id", APP_ID)?;
            tx.pragma_update(None, "user_version", 1)?;
        } else if version != 1 || id != APP_ID {
            return Err(invalid("unsupported or unrecognized database"));
        }
        tx.commit()?;
        Ok(Self(c))
    }

    pub fn create(&self, title: &str, body: &str) -> Result<Note> {
        validate(title, body)?;
        let tx = self.0.unchecked_transaction()?;
        let note=tx.query_row(
            "INSERT INTO notes(title,body) VALUES(?1,?2) RETURNING id,title,body,pinned,archived,trashed,revision",
            params![title, body], row
        )?;
        tx.commit()?;
        Ok(note)
    }
    pub fn get(&self, id: i64) -> Result<Option<Note>> {
        Ok(self
            .0
            .query_row(
                "SELECT id,title,body,pinned,archived,trashed,revision FROM notes WHERE id=?1",
                [id],
                row,
            )
            .optional()?)
    }
    pub fn update(&self, id: i64, revision: i64, title: &str, body: &str) -> Result<Note> {
        validate(title, body)?;
        let tx = self.0.unchecked_transaction()?;
        let note=tx.query_row("UPDATE notes SET title=?1,body=?2,revision=revision+1 WHERE id=?3 AND revision=?4 AND trashed=0 RETURNING id,title,body,pinned,archived,trashed,revision",params![title,body,id,revision],row).optional()?.ok_or_else(||invalid("note missing, trashed or revision conflict"))?;
        tx.commit()?;
        Ok(note)
    }
    pub fn state(&self, id: i64, revision: i64, action: &str) -> Result<Note> {
        let sql = match action {
            "pin" => {
                "UPDATE notes SET pinned=1,revision=revision+1 WHERE id=?1 AND revision=?2 AND trashed=0"
            }
            "unpin" => {
                "UPDATE notes SET pinned=0,revision=revision+1 WHERE id=?1 AND revision=?2 AND trashed=0"
            }
            "archive" => {
                "UPDATE notes SET archived=1,revision=revision+1 WHERE id=?1 AND revision=?2 AND trashed=0"
            }
            "unarchive" => {
                "UPDATE notes SET archived=0,revision=revision+1 WHERE id=?1 AND revision=?2 AND trashed=0"
            }
            "trash" => {
                "UPDATE notes SET trashed=1,revision=revision+1 WHERE id=?1 AND revision=?2 AND trashed=0"
            }
            "restore" => {
                "UPDATE notes SET trashed=0,revision=revision+1 WHERE id=?1 AND revision=?2 AND trashed=1"
            }
            _ => return Err(invalid("unknown state action")),
        };
        let tx = self.0.unchecked_transaction()?;
        let note = tx
            .query_row(
                &format!("{sql} RETURNING id,title,body,pinned,archived,trashed,revision"),
                params![id, revision],
                row,
            )
            .optional()?
            .ok_or_else(|| invalid("note missing, wrong state or revision conflict"))?;
        tx.commit()?;
        Ok(note)
    }
    pub fn list(&self, view: &str) -> Result<Vec<Note>> {
        self.list_impl(view, false)
    }
    pub fn summaries(&self, view: &str) -> Result<Vec<Note>> {
        self.list_impl(view, true)
    }
    fn list_impl(&self, view: &str, preview: bool) -> Result<Vec<Note>> {
        let sql = match view {
            "active" => {
                "SELECT id,title,body,pinned,archived,trashed,revision FROM notes WHERE archived=0 AND trashed=0 ORDER BY pinned DESC,id DESC LIMIT ?1"
            }
            "archive" => {
                "SELECT id,title,body,pinned,archived,trashed,revision FROM notes WHERE archived=1 AND trashed=0 ORDER BY id DESC LIMIT ?1"
            }
            "trash" => {
                "SELECT id,title,body,pinned,archived,trashed,revision FROM notes WHERE trashed=1 ORDER BY id DESC LIMIT ?1"
            }
            _ => return Err(invalid("unknown view")),
        };
        let sql = if preview {
            sql.replace("id,title,body,pinned", "id,title,substr(body,1,600),pinned")
        } else {
            sql.to_owned()
        };
        let mut stmt = self.0.prepare(&sql)?;
        Ok(stmt
            .query_map([LIMIT], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn search(&self, query: &str) -> Result<Vec<Note>> {
        self.search_impl(query, false)
    }
    pub fn search_summaries(&self, query: &str) -> Result<Vec<Note>> {
        self.search_impl(query, true)
    }
    fn search_impl(&self, query: &str, preview: bool) -> Result<Vec<Note>> {
        let q = query.trim();
        if q.is_empty() || q.len() > 256 || q.contains('\0') {
            return Err(invalid("search requires 1–256 bytes without NUL"));
        }
        // Quote the entire phrase; user input cannot introduce FTS operators.
        let phrase = format!("\"{}\"", q.replace('"', "\"\""));
        let sql = "SELECT n.id,n.title,n.body,n.pinned,n.archived,n.trashed,n.revision FROM note_fts JOIN notes n ON n.id=note_fts.rowid WHERE note_fts MATCH ?1 AND n.archived=0 AND n.trashed=0 ORDER BY n.pinned DESC,n.id DESC LIMIT ?2";
        let sql = if preview {
            sql.replace(
                "n.title,n.body,n.pinned",
                "n.title,substr(n.body,1,600),n.pinned",
            )
        } else {
            sql.to_owned()
        };
        let mut stmt = self.0.prepare(&sql)?;
        Ok(stmt
            .query_map(params![phrase, LIMIT], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn check(&self) -> Result<()> {
        let result: String = self.0.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if result != "ok" {
            return Err(invalid("database quick_check failed"));
        }
        Ok(())
    }
}
