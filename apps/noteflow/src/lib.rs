#![forbid(unsafe_code)]
#[cfg(not(target_os = "linux"))]
compile_error!("Noteflow supports Linux only.");

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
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
pub const MAX_ITEMS: usize = 100;
pub const MAX_ITEM_BYTES: usize = 2048;
pub const MAX_LABELS: usize = 16;
pub const MAX_LABEL_BYTES: usize = 80;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ChecklistItem {
    pub text: String,
    pub checked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoteColor {
    #[default]
    Neutral,
    Iris,
    Lagoon,
    Ember,
    Moss,
}
impl NoteColor {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Iris => "iris",
            Self::Lagoon => "lagoon",
            Self::Ember => "ember",
            Self::Moss => "moss",
        }
    }
}
impl std::str::FromStr for NoteColor {
    type Err = Box<dyn Error>;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "neutral" => Ok(Self::Neutral),
            "iris" => Ok(Self::Iris),
            "lagoon" => Ok(Self::Lagoon),
            "ember" => Ok(Self::Ember),
            "moss" => Ok(Self::Moss),
            _ => Err(invalid("unknown note color")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    #[default]
    Text,
    Checklist,
}
impl NoteKind {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Checklist => "checklist",
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Content {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub kind: NoteKind,
    #[serde(default)]
    pub items: Vec<ChecklistItem>,
    #[serde(default)]
    pub color: Option<NoteColor>,
    // None preserves existing associations for older CLI clients and drafts.
    #[serde(default)]
    pub labels: Option<Vec<String>>,
}
impl Content {
    // A recovery checkpoint may contain an incomplete note (including blank items).
    // It must still satisfy the bounded, typed storage contract.
    fn validate_draft(&self) -> Result<()> {
        if self.title.len() > MAX_TITLE
            || self.body.len() > MAX_BODY
            || self.title.contains('\0')
            || self.body.contains('\0')
            || self.items.len() > MAX_ITEMS
            || (self.kind == NoteKind::Text && !self.items.is_empty())
            || (self.kind == NoteKind::Checklist && !self.body.is_empty())
            || self
                .items
                .iter()
                .any(|i| i.text.len() > MAX_ITEM_BYTES || i.text.contains(['\0', '\n', '\r']))
        {
            return Err(invalid("draft exceeds bounds or has invalid structure"));
        }
        if self.labels.as_ref().is_some_and(|labels| {
            labels.len() > MAX_LABELS
                || labels
                    .iter()
                    .any(|l| l.len() > MAX_LABEL_BYTES || l.chars().any(char::is_control))
        }) {
            return Err(invalid("draft labels exceed bounds"));
        }
        Ok(())
    }
    fn checked_body(&self) -> Result<String> {
        let body = match self.kind {
            NoteKind::Text => {
                if !self.items.is_empty() {
                    return Err(invalid("text note cannot contain checklist items"));
                }
                self.body.clone()
            }
            NoteKind::Checklist => {
                if !self.body.is_empty() || self.items.is_empty() || self.items.len() > MAX_ITEMS {
                    return Err(invalid(
                        "checklist requires 1–100 items and no separate body",
                    ));
                }
                for i in &self.items {
                    if i.text.trim().is_empty()
                        || i.text.len() > MAX_ITEM_BYTES
                        || i.text.contains(['\0', '\n', '\r'])
                    {
                        return Err(invalid(
                            "checklist items must be nonempty single lines of at most 2048 bytes",
                        ));
                    }
                }
                self.items
                    .iter()
                    .map(|i| i.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        validate(&self.title, &body)?;
        if let Some(labels) = &self.labels {
            normalize_labels(labels)?;
        }
        Ok(body)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DraftTarget {
    pub id: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub target: Option<DraftTarget>,
    pub content: Content,
}
impl Draft {
    fn validate(&self) -> Result<()> {
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.id <= 0 || t.revision <= 0)
        {
            return Err(invalid("invalid draft target"));
        }
        self.content.validate_draft()
    }
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DraftState {
    pub generation: i64,
    pub draft: Option<Draft>,
}
#[derive(Debug, Serialize)]
pub struct DraftCommit {
    pub generation: i64,
    pub note: Note,
}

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
    pub kind: String,
    pub color: String,
    pub items: Vec<ChecklistItem>,
    pub item_count: i64,
    pub checked_count: i64,
    pub labels: Vec<String>,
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
        kind: r.get(7)?,
        color: r.get(8)?,
        items: serde_json::from_str(&r.get::<_, String>(9)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, Box::new(e))
        })?,
        item_count: r.get(10)?,
        checked_count: r.get(11)?,
        labels: serde_json::from_str(&r.get::<_, String>(12)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(12, rusqlite::types::Type::Text, Box::new(e))
        })?,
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
        } else if !(1..=6).contains(&version) || id != APP_ID {
            return Err(invalid("unsupported or unrecognized database"));
        }
        if version < 2 {
            tx.execute_batch(include_str!("../migrations/002.sql"))?;
            tx.pragma_update(None, "user_version", 2)?;
        }
        if version < 3 {
            tx.execute_batch(include_str!("../migrations/003.sql"))?;
            tx.pragma_update(None, "user_version", 3)?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("../migrations/004.sql"))?;
            tx.pragma_update(None, "user_version", 4)?;
        }
        if version < 5 {
            tx.execute_batch(include_str!("../migrations/005.sql"))?;
            tx.pragma_update(None, "user_version", 5)?;
        }
        if version < 6 {
            tx.execute_batch(include_str!("../migrations/006.sql"))?;
            tx.pragma_update(None, "user_version", 6)?;
        }
        tx.commit()?;
        Ok(Self(c))
    }

    pub fn create(&self, title: &str, body: &str) -> Result<Note> {
        self.create_content(&Content {
            title: title.into(),
            body: body.into(),
            ..Content::default()
        })
    }
    pub fn create_content(&self, content: &Content) -> Result<Note> {
        let tx = self.0.unchecked_transaction()?;
        let note = create_on(&tx, content)?;
        tx.commit()?;
        Ok(note)
    }
    pub fn get(&self, id: i64) -> Result<Option<Note>> {
        get_note(&self.0, id)
    }
    pub fn update(&self, id: i64, revision: i64, title: &str, body: &str) -> Result<Note> {
        self.update_content(
            id,
            revision,
            &Content {
                title: title.into(),
                body: body.into(),
                ..Content::default()
            },
        )
    }
    pub fn update_content(&self, id: i64, revision: i64, content: &Content) -> Result<Note> {
        let tx = self.0.unchecked_transaction()?;
        let note = update_on(&tx, id, revision, content)?;
        tx.commit()?;
        Ok(note)
    }
    pub fn draft(&self) -> Result<DraftState> {
        load_draft(&self.0)
    }
    pub fn checkpoint(&self, generation: i64, draft: &Draft) -> Result<DraftState> {
        draft.validate()?;
        let payload = serde_json::to_string(draft)?;
        if payload.len() > 7_000_000 {
            return Err(invalid("draft too large"));
        }
        let tx = self.0.unchecked_transaction()?;
        let generation = advance_draft(&tx, generation, Some(&payload))?;
        tx.commit()?;
        Ok(DraftState {
            generation,
            draft: Some(draft.clone()),
        })
    }
    pub fn discard_draft(&self, generation: i64) -> Result<DraftState> {
        let tx = self.0.unchecked_transaction()?;
        let generation = advance_draft(&tx, generation, None)?;
        tx.commit()?;
        Ok(DraftState {
            generation,
            draft: None,
        })
    }
    /// Advance the recovery generation and write the note in one transaction.
    /// A stale generation, stale target, invalid content, or failed commit leaves
    /// the previous recovery checkpoint intact. No retry can duplicate a note
    /// after a successful commit whose acknowledgement was lost.
    pub fn commit_draft(
        &self,
        generation: i64,
        draft: &Draft,
        as_copy: bool,
    ) -> Result<DraftCommit> {
        draft.validate()?;
        let tx = self.0.unchecked_transaction()?;
        let generation = advance_draft(&tx, generation, None)?;
        let note = match (&draft.target, as_copy) {
            (Some(t), false) => update_on(&tx, t.id, t.revision, &draft.content)?,
            _ => create_on(&tx, &draft.content)?,
        };
        tx.commit()?;
        Ok(DraftCommit { generation, note })
    }
    pub fn color(&self, id: i64, revision: i64, color: &NoteColor) -> Result<Note> {
        let tx = self.0.unchecked_transaction()?;
        if tx.execute("UPDATE notes SET color=?1,revision=revision+1 WHERE id=?2 AND revision=?3 AND trashed=0",params![color.as_str(),id,revision])?!=1{return Err(invalid("note missing, trashed or revision conflict"));}
        let note = get_note(&tx, id)?.ok_or_else(|| invalid("note unavailable"))?;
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
        if tx.execute(sql, params![id, revision])? != 1 {
            return Err(invalid("note missing, wrong state or revision conflict"));
        }
        let note = get_note(&tx, id)?.ok_or_else(|| invalid("note unavailable"))?;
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
        let suffix = match view {
            "active" => {
                "WHERE n.archived=0 AND n.trashed=0 ORDER BY n.pinned DESC,n.id DESC LIMIT ?1"
            }
            "archive" => "WHERE n.archived=1 AND n.trashed=0 ORDER BY n.id DESC LIMIT ?1",
            "trash" => "WHERE n.trashed=1 ORDER BY n.id DESC LIMIT ?1",
            _ => return Err(invalid("unknown view")),
        };
        let sql = format!("SELECT {} FROM notes n {suffix}", select_fields(preview));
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
        let phrase = format!("\"{}\"", q.replace('"', "\"\""));
        let sql = format!(
            "SELECT {} FROM note_fts JOIN notes n ON n.id=note_fts.rowid WHERE note_fts MATCH ?1 AND n.archived=0 AND n.trashed=0 ORDER BY n.pinned DESC,n.id DESC LIMIT ?2",
            select_fields(preview)
        );
        let mut stmt = self.0.prepare(&sql)?;
        Ok(stmt
            .query_map(params![phrase, LIMIT], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn set_labels(&self, id: i64, revision: i64, labels: &[String]) -> Result<Note> {
        let tx = self.0.unchecked_transaction()?;
        if tx.execute(
            "UPDATE notes SET revision=revision+1 WHERE id=?1 AND revision=?2 AND trashed=0",
            params![id, revision],
        )? != 1
        {
            return Err(invalid("note missing, trashed or revision conflict"));
        }
        replace_labels(&tx, id, labels)?;
        let note = get_note(&tx, id)?.ok_or_else(|| invalid("note unavailable"))?;
        tx.commit()?;
        Ok(note)
    }
    pub fn labels(&self) -> Result<Vec<LabelCount>> {
        let mut stmt=self.0.prepare("SELECT l.path,count(*) FROM labels l JOIN note_labels nl ON nl.label_id=l.id JOIN notes n ON n.id=nl.note_id WHERE n.trashed=0 GROUP BY l.id ORDER BY l.path LIMIT 200")?;
        Ok(stmt
            .query_map([], |r| {
                Ok(LabelCount {
                    path: r.get(0)?,
                    count: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn label_tree(&self, request: &LabelTreeRequest) -> Result<LabelTreePage> {
        let parent = request
            .parent
            .as_deref()
            .map(normalize_label)
            .transpose()?
            .unwrap_or_default();
        if !(1..=100).contains(&request.limit) {
            return Err(invalid("label tree limit must be 1–100"));
        }
        let after = request.after.as_deref().map(normalize_label).transpose()?;
        if let Some(path) = &after {
            let rest = if parent.is_empty() {
                Some(path.as_str())
            } else {
                path.strip_prefix(&format!("{parent}/"))
            };
            if rest.is_none_or(|r| r.is_empty() || r.contains('/')) {
                return Err(invalid("invalid label tree cursor"));
            }
        }
        let mut stmt=self.0.prepare("WITH tails AS (
            SELECT l.path,nl.note_id,CASE WHEN ?1='' THEN l.path ELSE substr(l.path,length(?1)+2) END AS tail
            FROM labels l JOIN note_labels nl ON nl.label_id=l.id
            WHERE ?1='' OR substr(l.path,1,length(?1)+1)=?1||'/'
        ), branches AS (
            SELECT path,note_id,CASE WHEN instr(tail,'/')=0 THEN tail ELSE substr(tail,1,instr(tail,'/')-1) END AS segment,
              instr(tail,'/')>0 AS child
            FROM tails
        ), nodes AS (
            SELECT CASE WHEN ?1='' THEN segment ELSE ?1||'/'||segment END AS node,
              count(DISTINCT note_id) AS total, count(DISTINCT CASE WHEN child=0 THEN note_id END) AS direct,
              max(child) AS has_children FROM branches GROUP BY segment
        ) SELECT node,total,direct,has_children FROM nodes WHERE ?2 IS NULL OR node>?2 ORDER BY node LIMIT ?3")?;
        let mut nodes = stmt
            .query_map(params![parent, after, request.limit + 1], |r| {
                Ok(LabelNode {
                    path: r.get(0)?,
                    note_count: r.get(1)?,
                    direct_count: r.get(2)?,
                    has_children: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = if nodes.len() > request.limit as usize {
            nodes.pop();
            nodes.last().map(|n| n.path.clone())
        } else {
            None
        };
        Ok(LabelTreePage {
            parent: if parent.is_empty() {
                None
            } else {
                Some(parent)
            },
            nodes,
            next,
        })
    }
    pub fn preview_label_change(&self, change: &LabelChange) -> Result<LabelChangePreview> {
        let tx = self.0.unchecked_transaction()?;
        let plan = label_plan(&tx, change)?;
        tx.commit()?;
        Ok(plan.preview)
    }
    pub fn apply_label_change(
        &self,
        change: &LabelChange,
        expected_generation: i64,
    ) -> Result<LabelChangePreview> {
        let tx = rusqlite::Transaction::new_unchecked(
            &self.0,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let mut plan = label_plan(&tx, change)?;
        if expected_generation != plan.preview.generation {
            return Err(invalid("label catalog changed; preview again"));
        }
        if plan.preview.draft_blocked {
            return Err(invalid(
                "resolve the recovery draft before global label changes",
            ));
        }
        if plan.preview.destination.is_none() && plan.preview.collection_count > 0 {
            return Err(invalid(
                "update dependent saved collections before removing labels",
            ));
        }
        let source = &plan.preview.source;
        // Bump each affected note exactly once, including archived/trashed notes.
        tx.execute("UPDATE notes SET revision=revision+1 WHERE id IN (SELECT nl.note_id FROM note_labels nl JOIN labels l ON l.id=nl.label_id WHERE l.path=?1 OR substr(l.path,1,length(?1)+1)=?1||'/')",[source])?;
        if let Some(dest) = &plan.preview.destination {
            for (id, path) in &plan.paths {
                let new_path = rename_label_path(path, source, dest)?;
                tx.execute(
                    "UPDATE labels SET path=?1 WHERE id=?2",
                    params![new_path, id],
                )?;
            }
            for record in plan.collections {
                let mut filter = record.filter;
                let old = filter
                    .label
                    .as_deref()
                    .ok_or_else(|| invalid("invalid collection dependency"))?;
                filter.label = Some(rename_label_path(old, source, dest)?);
                let json = serde_json::to_string(&filter)?;
                if tx.execute("UPDATE saved_searches SET filter_json=?1,revision=revision+1 WHERE id=?2 AND revision=?3",params![json,record.id,record.revision])?!=1{return Err(invalid("collection changed"));}
            }
        } else {
            tx.execute("DELETE FROM note_labels WHERE label_id IN (SELECT id FROM labels WHERE path=?1 OR substr(path,1,length(?1)+1)=?1||'/')",[source])?;
            tx.execute(
                "DELETE FROM labels WHERE path=?1 OR substr(path,1,length(?1)+1)=?1||'/'",
                [source],
            )?;
        }
        // Invalidate pre-existing memory-only editor sessions too. A stored
        // draft was rejected before mutation, so this never discards content.
        let draft_generation:i64=tx.query_row(
            "UPDATE editor_draft SET generation=generation+1 WHERE slot=1 AND payload IS NULL RETURNING generation",[],|r|r.get(0))?;
        plan.preview.draft_generation = draft_generation;
        tx.commit()?;
        Ok(plan.preview)
    }
    pub fn filtered(&self, filter: &NoteFilter, preview: bool) -> Result<Vec<Note>> {
        self.filtered_window(filter, preview, LIMIT, None)
    }
    pub fn page(&self, request: &PageRequest) -> Result<NotePage> {
        if !(1..=100).contains(&request.limit) {
            return Err(invalid("page size must be 1–100"));
        }
        if request.after.as_ref().is_some_and(|c| c.id <= 0) {
            return Err(invalid("invalid page cursor"));
        }
        let mut notes = self.filtered_window(
            &request.filter,
            true,
            request.limit + 1,
            request.after.as_ref(),
        )?;
        let next = if notes.len() > request.limit as usize {
            notes.pop();
            notes.last().map(|n| PageCursor {
                id: n.id,
                pinned: n.pinned,
            })
        } else {
            None
        };
        Ok(NotePage { notes, next })
    }
    fn filtered_window(
        &self,
        filter: &NoteFilter,
        preview: bool,
        limit: i64,
        after: Option<&PageCursor>,
    ) -> Result<Vec<Note>> {
        let filter = normalize_filter(filter)?;
        let state = match filter.view.as_str() {
            "active" => "n.archived=0 AND n.trashed=0",
            "archive" => "n.archived=1 AND n.trashed=0",
            "trash" => "n.trashed=1",
            _ => unreachable!("normalized view"),
        };
        let phrase = filter
            .query
            .as_ref()
            .map(|q| format!("\"{}\"", q.replace('"', "\"\"")));
        let label = filter.label.as_ref();
        let source = if phrase.is_some() {
            "note_fts JOIN notes n ON n.id=note_fts.rowid"
        } else {
            "notes n"
        };
        let search = if phrase.is_some() {
            "note_fts MATCH ?1"
        } else {
            "?1 IS NULL"
        };
        let order = if filter.view == "active" {
            "n.pinned DESC,n.id DESC"
        } else {
            "n.id DESC"
        };
        // Fixed query fragments, never interpolated from user input.
        // Row-value inequality follows the existing active-view composite
        // index and lets SQLite seek at the boundary rather than rescan it.
        let cursor_predicate = match (after.is_some(), filter.view == "active") {
            (true, true) => "(n.pinned,n.id)<(?7,?6)",
            (true, false) => "n.id<?6 AND ?7 IS NULL",
            (false, _) => "?6 IS NULL AND ?7 IS NULL",
        };
        let sql = format!(
            "SELECT {} FROM {source} WHERE {state} AND {search}
            AND (?2 IS NULL OR EXISTS(SELECT 1 FROM note_labels nl JOIN labels l ON l.id=nl.label_id
            WHERE nl.note_id=n.id AND (l.path=?2 OR substr(l.path,1,length(?2)+1)=?2||'/')))
            AND (?3 IS NULL OR n.kind=?3) AND (?4 IS NULL OR n.color=?4)
            AND {cursor_predicate}
            ORDER BY {order} LIMIT ?5",
            select_fields(preview)
        );
        let mut stmt = self.0.prepare(&sql)?;
        Ok(stmt
            .query_map(
                params![
                    phrase,
                    label,
                    filter.kind.as_ref().map(NoteKind::as_str),
                    filter.color.as_ref().map(NoteColor::as_str),
                    limit,
                    after.map(|c| c.id),
                    after.filter(|_| filter.view == "active").map(|c| c.pinned)
                ],
                row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn saved_searches(&self) -> Result<Vec<SavedSearch>> {
        let mut stmt = self.0.prepare(
            "SELECT id,name,revision,filter_json FROM saved_searches ORDER BY name,id LIMIT 100",
        )?;
        let rows = stmt
            .query_map([], saved_search_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for record in &rows {
            normalize_filter(&record.filter)?;
        }
        Ok(rows)
    }
    pub fn saved_search(&self, id: i64) -> Result<SavedSearch> {
        if id <= 0 {
            return Err(invalid("invalid collection ID"));
        }
        let record = self
            .0
            .query_row(
                "SELECT id,name,revision,filter_json FROM saved_searches WHERE id=?1",
                [id],
                saved_search_row,
            )
            .optional()?
            .ok_or_else(|| invalid("collection unavailable"))?;
        normalize_filter(&record.filter)?;
        Ok(record)
    }
    pub fn save_search(&self, name: &str, filter: &NoteFilter) -> Result<SavedSearch> {
        let name = normalize_search_name(name)?;
        let filter = normalize_filter(filter)?;
        let json = serde_json::to_string(&filter)?;
        let tx = self.0.unchecked_transaction()?;
        // The single INSERT statement serializes capacity checking with the write.
        let id:i64=tx.query_row("INSERT INTO saved_searches(name,filter_json) SELECT ?1,?2 WHERE (SELECT count(*) FROM saved_searches)<100 RETURNING id",params![name,json],|r|r.get(0)).optional()?.ok_or_else(||invalid("collection capacity reached"))?;
        let record = tx.query_row(
            "SELECT id,name,revision,filter_json FROM saved_searches WHERE id=?1",
            [id],
            saved_search_row,
        )?;
        tx.commit()?;
        Ok(record)
    }
    pub fn update_search(
        &self,
        id: i64,
        revision: i64,
        name: &str,
        filter: &NoteFilter,
    ) -> Result<SavedSearch> {
        let name = normalize_search_name(name)?;
        let filter = normalize_filter(filter)?;
        let json = serde_json::to_string(&filter)?;
        let tx = self.0.unchecked_transaction()?;
        if tx.execute("UPDATE saved_searches SET name=?1,filter_json=?2,revision=revision+1 WHERE id=?3 AND revision=?4",params![name,json,id,revision])?!=1{return Err(invalid("collection missing or revision conflict"));}
        let record = tx.query_row(
            "SELECT id,name,revision,filter_json FROM saved_searches WHERE id=?1",
            [id],
            saved_search_row,
        )?;
        tx.commit()?;
        Ok(record)
    }
    pub fn remove_search(&self, id: i64, revision: i64) -> Result<()> {
        if self.0.execute(
            "DELETE FROM saved_searches WHERE id=?1 AND revision=?2",
            params![id, revision],
        )? != 1
        {
            return Err(invalid("collection missing or revision conflict"));
        }
        Ok(())
    }
    pub fn check(&self) -> Result<()> {
        let result: String = self.0.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if result != "ok" {
            return Err(invalid("database quick_check failed"));
        }
        Ok(())
    }
}

fn select_fields(preview: bool) -> String {
    let body = if preview {
        "substr(n.body,1,600)"
    } else {
        "n.body"
    };
    let limit = if preview { 6 } else { 100 };
    let text = if preview {
        "substr(text,1,120)"
    } else {
        "text"
    };
    format!("n.id,n.title,{body},n.pinned,n.archived,n.trashed,n.revision,n.kind,n.color,
        (SELECT json_group_array(json_object('text',item_text,'checked',json(CASE checked WHEN 1 THEN 'true' ELSE 'false' END))) FROM (SELECT {text} AS item_text,checked FROM checklist_items WHERE note_id=n.id ORDER BY position LIMIT {limit})),
        (SELECT count(*) FROM checklist_items WHERE note_id=n.id),
        (SELECT count(*) FROM checklist_items WHERE note_id=n.id AND checked=1),
        (SELECT json_group_array(path) FROM (SELECT l.path FROM note_labels nl JOIN labels l ON l.id=nl.label_id WHERE nl.note_id=n.id ORDER BY l.path))")
}
fn get_note(c: &Connection, id: i64) -> Result<Option<Note>> {
    let sql = format!("SELECT {} FROM notes n WHERE n.id=?1", select_fields(false));
    Ok(c.query_row(&sql, [id], row).optional()?)
}
fn replace_items(c: &Connection, id: i64, items: &[ChecklistItem]) -> Result<()> {
    c.execute("DELETE FROM checklist_items WHERE note_id=?1", [id])?;
    let mut stmt = c.prepare(
        "INSERT INTO checklist_items(note_id,position,text,checked) VALUES(?1,?2,?3,?4)",
    )?;
    for (pos, item) in items.iter().enumerate() {
        stmt.execute(params![id, pos as i64, item.text, item.checked])?;
    }
    Ok(())
}

fn load_draft(c: &Connection) -> Result<DraftState> {
    let (generation, payload): (i64, Option<String>) = c.query_row(
        "SELECT generation,payload FROM editor_draft WHERE slot=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let draft = payload
        .map(|p| serde_json::from_str::<Draft>(&p))
        .transpose()?;
    if let Some(d) = &draft {
        d.validate()?;
    }
    Ok(DraftState { generation, draft })
}
fn advance_draft(c: &Connection, generation: i64, payload: Option<&str>) -> Result<i64> {
    if !(0..9_007_199_254_740_991).contains(&generation) {
        return Err(invalid("invalid draft generation"));
    }
    if c.execute(
        "UPDATE editor_draft SET generation=generation+1,payload=?1 WHERE slot=1 AND generation=?2",
        params![payload, generation],
    )? != 1
    {
        return Err(invalid(
            "draft changed in another session; reopen before replacing it",
        ));
    }
    Ok(generation + 1)
}
fn create_on(c: &Connection, content: &Content) -> Result<Note> {
    let body = content.checked_body()?;
    let id: i64 = c.query_row(
        "INSERT INTO notes(title,body,kind,color) VALUES(?1,?2,?3,?4) RETURNING id",
        params![
            content.title,
            body,
            content.kind.as_str(),
            content.color.clone().unwrap_or_default().as_str()
        ],
        |r| r.get(0),
    )?;
    replace_items(c, id, &content.items)?;
    if let Some(labels) = &content.labels {
        replace_labels(c, id, labels)?;
    }
    get_note(c, id)?.ok_or_else(|| invalid("note missing after create"))
}
fn update_on(c: &Connection, id: i64, revision: i64, content: &Content) -> Result<Note> {
    let body = content.checked_body()?;
    if c.execute("UPDATE notes SET title=?1,body=?2,color=COALESCE(?3,color),revision=revision+1 WHERE id=?4 AND revision=?5 AND kind=?6 AND trashed=0",params![content.title,body,content.color.as_ref().map(NoteColor::as_str),id,revision,content.kind.as_str()])?!=1{
        return Err(invalid("note missing, trashed, kind mismatch or revision conflict"));
    }
    replace_items(c, id, &content.items)?;
    if let Some(labels) = &content.labels {
        replace_labels(c, id, labels)?;
    }
    get_note(c, id)?.ok_or_else(|| invalid("note unavailable"))
}

#[derive(Debug, Serialize)]
pub struct LabelCount {
    pub path: String,
    pub count: i64,
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NoteFilter {
    pub view: String,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub kind: Option<NoteKind>,
    #[serde(default)]
    pub color: Option<NoteColor>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PageCursor {
    pub id: i64,
    pub pinned: bool,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PageRequest {
    pub filter: NoteFilter,
    #[serde(default)]
    pub after: Option<PageCursor>,
    #[serde(default = "default_page_size")]
    pub limit: i64,
}
fn default_page_size() -> i64 {
    48
}
#[derive(Debug, Serialize)]
pub struct NotePage {
    pub notes: Vec<Note>,
    pub next: Option<PageCursor>,
}
fn normalize_label(path: &str) -> Result<String> {
    if path.len() > MAX_LABEL_BYTES || path.chars().any(|c| c.is_control() || c == ',') {
        return Err(invalid(
            "label path too long or contains invalid characters",
        ));
    }
    let segments: Vec<&str> = path.split('/').map(str::trim).collect();
    if segments.is_empty()
        || segments.len() > 4
        || segments
            .iter()
            .any(|s| s.is_empty() || *s == "." || *s == "..")
    {
        return Err(invalid("label requires 1–4 nonempty path segments"));
    }
    Ok(segments.join("/"))
}
fn normalize_labels(labels: &[String]) -> Result<Vec<String>> {
    if labels.len() > MAX_LABELS {
        return Err(invalid("at most 16 labels per note"));
    }
    let mut out = labels
        .iter()
        .map(|v| normalize_label(v))
        .collect::<Result<Vec<_>>>()?;
    out.sort();
    out.dedup();
    Ok(out)
}
fn replace_labels(c: &Connection, id: i64, labels: &[String]) -> Result<()> {
    let labels = normalize_labels(labels)?;
    c.execute("DELETE FROM note_labels WHERE note_id=?1", [id])?;
    for path in labels {
        c.execute(
            "INSERT INTO labels(path) VALUES(?1) ON CONFLICT(path) DO NOTHING",
            [&path],
        )?;
        c.execute(
            "INSERT INTO note_labels(note_id,label_id) SELECT ?1,id FROM labels WHERE path=?2",
            params![id, path],
        )?;
    }
    Ok(())
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SavedSearch {
    pub id: i64,
    pub name: String,
    pub revision: i64,
    pub filter: NoteFilter,
}
fn saved_search_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SavedSearch> {
    let raw: String = r.get(3)?;
    let filter = serde_json::from_str(&raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(SavedSearch {
        id: r.get(0)?,
        name: r.get(1)?,
        revision: r.get(2)?,
        filter,
    })
}
fn normalize_search_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() || n.len() > 80 || n.chars().any(char::is_control) {
        return Err(invalid(
            "collection name must be 1–80 bytes without control characters",
        ));
    }
    Ok(n.into())
}
fn normalize_filter(filter: &NoteFilter) -> Result<NoteFilter> {
    if !matches!(filter.view.as_str(), "active" | "archive" | "trash") {
        return Err(invalid("unknown view"));
    }
    let mut f = filter.clone();
    if let Some(q) = &filter.query {
        let q = q.trim();
        if q.is_empty() || q.len() > 256 || q.contains('\0') {
            return Err(invalid("search requires 1–256 bytes without NUL"));
        }
        f.query = Some(q.into());
    }
    f.label = filter
        .label
        .as_ref()
        .map(|v| normalize_label(v))
        .transpose()?;
    Ok(f)
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LabelTreeRequest {
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default = "default_page_size")]
    pub limit: i64,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct LabelNode {
    pub path: String,
    pub note_count: i64,
    pub direct_count: i64,
    pub has_children: bool,
}
#[derive(Debug, Serialize)]
pub struct LabelTreePage {
    pub parent: Option<String>,
    pub nodes: Vec<LabelNode>,
    pub next: Option<String>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LabelChange {
    pub source: String,
    #[serde(default)]
    pub destination: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct LabelChangePreview {
    pub source: String,
    pub destination: Option<String>,
    pub generation: i64,
    pub label_count: usize,
    pub note_count: i64,
    pub collection_count: usize,
    pub draft_blocked: bool,
    pub draft_generation: i64,
}
struct LabelPlan {
    preview: LabelChangePreview,
    paths: Vec<(i64, String)>,
    collections: Vec<SavedSearch>,
}
fn in_subtree(path: &str, root: &str) -> bool {
    path == root
        || path
            .strip_prefix(root)
            .is_some_and(|tail| tail.starts_with('/'))
}
fn rename_label_path(path: &str, source: &str, dest: &str) -> Result<String> {
    if !in_subtree(path, source) {
        return Err(invalid("path outside label subtree"));
    }
    normalize_label(&format!("{dest}{}", &path[source.len()..]))
}
fn label_plan(c: &Connection, change: &LabelChange) -> Result<LabelPlan> {
    let source = normalize_label(&change.source)?;
    let destination = change
        .destination
        .as_deref()
        .map(normalize_label)
        .transpose()?;
    if let Some(dest) = &destination {
        if in_subtree(dest, &source) || in_subtree(&source, dest) {
            return Err(invalid("overlapping source and destination"));
        }
        let exists:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM labels WHERE path=?1 OR substr(path,1,length(?1)+1)=?1||'/')",[dest],|r|r.get(0))?;
        if exists {
            return Err(invalid("destination subtree already exists"));
        }
    }
    let mut stmt=c.prepare("SELECT id,path FROM labels WHERE path=?1 OR substr(path,1,length(?1)+1)=?1||'/' ORDER BY path LIMIT 1001")?;
    let paths = stmt
        .query_map([&source], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if paths.is_empty() || paths.len() > 1000 {
        return Err(invalid("label subtree missing or exceeds 1000 definitions"));
    }
    let note_count:i64=c.query_row("SELECT count(DISTINCT nl.note_id) FROM note_labels nl JOIN labels l ON l.id=nl.label_id WHERE l.path=?1 OR substr(l.path,1,length(?1)+1)=?1||'/'",[&source],|r|r.get(0))?;
    if note_count > 10000 {
        return Err(invalid("label operation exceeds 10000 affected notes"));
    }
    let mut stmt =
        c.prepare("SELECT id,name,revision,filter_json FROM saved_searches ORDER BY id LIMIT 101")?;
    let records = stmt
        .query_map([], saved_search_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if records.len() > 100 {
        return Err(invalid("collection capacity exceeded"));
    }
    let mut collections = Vec::new();
    for record in records {
        let filter = normalize_filter(&record.filter)?;
        if filter
            .label
            .as_deref()
            .is_some_and(|path| in_subtree(path, &source))
        {
            collections.push(record);
        }
    }
    if let Some(dest) = &destination {
        for (_, path) in &paths {
            rename_label_path(path, &source, dest)?;
        }
        for record in &collections {
            if let Some(path) = &record.filter.label {
                rename_label_path(path, &source, dest)?;
            }
        }
    }
    let generation = c.query_row(
        "SELECT generation FROM label_catalog_state WHERE slot=1",
        [],
        |r| r.get(0),
    )?;
    let (draft_blocked, draft_generation): (bool, i64) = c.query_row(
        "SELECT payload IS NOT NULL,generation FROM editor_draft WHERE slot=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let preview = LabelChangePreview {
        source,
        destination,
        generation,
        label_count: paths.len(),
        note_count,
        collection_count: collections.len(),
        draft_blocked,
        draft_generation,
    };
    Ok(LabelPlan {
        preview,
        paths,
        collections,
    })
}
