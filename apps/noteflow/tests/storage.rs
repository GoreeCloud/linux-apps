#![forbid(unsafe_code)]
use noteflow::Store;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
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

fn item(text: &str, checked: bool) -> noteflow::ChecklistItem {
    noteflow::ChecklistItem {
        text: text.into(),
        checked,
    }
}
#[test]
fn schema_one_migrates_without_losing_notes_or_fts() {
    let f = Fixture::new();
    fs::DirBuilder::new()
        .recursive(false)
        .mode(0o700)
        .create(&f.0)
        .unwrap();
    let db = f.0.join("noteflow.db");
    let _file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&db)
        .unwrap();
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO notes(title,body,pinned,revision) VALUES('Original','Preserve coffee',1,7)",
        [],
    )
    .unwrap();
    c.pragma_update(None, "application_id", 0x4e46574c).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);
    let s = f.store();
    let n = s.get(1).unwrap().unwrap();
    assert_eq!(
        (n.title.as_str(), n.body.as_str(), n.revision, n.pinned),
        ("Original", "Preserve coffee", 7, true)
    );
    assert_eq!(
        (n.kind.as_str(), n.color.as_str(), n.item_count),
        ("text", "neutral", 0)
    );
    assert_eq!(s.search("coffee").unwrap().len(), 1);
    drop(s);
    let c = rusqlite::Connection::open(&db).unwrap();
    let version: i64 = c
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 6);
    drop(c);
    assert_eq!(f.store().get(1).unwrap(), Some(n));
}
#[test]
fn checklist_roundtrip_search_and_revisions() {
    use noteflow::{Content, NoteColor, NoteKind};
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let mut content = Content {
        title: "Shopping".into(),
        kind: NoteKind::Checklist,
        color: Some(NoteColor::Moss),
        items: vec![item("Coffee", false), item("Tea", true)],
        ..Content::default()
    };
    let n = a.create_content(&content).unwrap();
    assert_eq!(
        (
            n.kind.as_str(),
            n.color.as_str(),
            n.item_count,
            n.checked_count
        ),
        ("checklist", "moss", 2, 1)
    );
    assert_eq!(b.get(n.id).unwrap().unwrap(), n);
    assert_eq!(a.search("coffee").unwrap()[0].id, n.id);
    content.items = vec![item("Tea", true), item("Bread", true)];
    let edited = b.update_content(n.id, n.revision, &content).unwrap();
    assert_eq!(edited.items, content.items);
    assert_eq!(edited.checked_count, 2);
    assert!(a.update_content(n.id, n.revision, &content).is_err());
    assert!(
        a.update(n.id, edited.revision, "Oops", "Would lose checklist")
            .is_err()
    );
    assert!(b.search("coffee").unwrap().is_empty());
    assert_eq!(b.search("bread").unwrap()[0].id, n.id);
    let trashed = b.state(n.id, edited.revision, "trash").unwrap();
    assert_eq!(trashed.items, content.items);
    assert!(b.update_content(n.id, trashed.revision, &content).is_err());
    let restored = b.state(n.id, trashed.revision, "restore").unwrap();
    assert_eq!(restored.items, content.items);
    assert_eq!(restored.color, "moss");
}
#[test]
fn colors_and_bounded_checklist_previews() {
    use noteflow::{Content, NoteColor, NoteKind};
    let f = Fixture::new();
    let s = f.store();
    let n = s.create("Original", "Text").unwrap();
    let n = s.color(n.id, n.revision, &NoteColor::Iris).unwrap();
    assert_eq!(n.color, "iris");
    let edited = s.update(n.id, n.revision, "Edit", "Changed").unwrap();
    assert_eq!(edited.color, "iris");
    assert!(s.color(n.id, n.revision, &NoteColor::Moss).is_err());
    assert!("invalid".parse::<NoteColor>().is_err());
    let content = Content {
        title: "Many items".into(),
        kind: NoteKind::Checklist,
        items: (0..10)
            .map(|i| item(&format!("Item {i} {}", "x".repeat(200)), i % 2 == 0))
            .collect(),
        ..Content::default()
    };
    let n = s.create_content(&content).unwrap();
    let preview = s
        .summaries("active")
        .unwrap()
        .into_iter()
        .find(|i| i.id == n.id)
        .unwrap();
    assert_eq!(
        (
            preview.items.len(),
            preview.item_count,
            preview.checked_count
        ),
        (6, 10, 5)
    );
    assert_eq!(preview.items[0].text.chars().count(), 120);
    assert_eq!(s.get(n.id).unwrap().unwrap().items.len(), 10);
}
#[test]
fn invalid_checklist_payload_does_not_mutate() {
    use noteflow::{Content, NoteKind};
    let f = Fixture::new();
    let s = f.store();
    let mut c = Content {
        title: "Invalid".into(),
        kind: NoteKind::Checklist,
        ..Content::default()
    };
    assert!(s.create_content(&c).is_err());
    c.items = vec![item("a", false); 101];
    assert!(s.create_content(&c).is_err());
    c.items = vec![item("a\nb", false)];
    assert!(s.create_content(&c).is_err());
    c.items = vec![item(&"x".repeat(2049), false)];
    assert!(s.create_content(&c).is_err());
    c.items = vec![item(" ", false)];
    assert!(s.create_content(&c).is_err());
    c.items = vec![item("Valid", false)];
    c.body = "separate body".into();
    assert!(s.create_content(&c).is_err());
    c.body.clear();
    c.kind = NoteKind::Text;
    assert!(s.create_content(&c).is_err());
    assert!(s.list("active").unwrap().is_empty());
}

#[test]
fn cli_checklist_and_color_roundtrip() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let f = Fixture::new();
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_noteflow"))
            .arg("--data-dir")
            .arg(&f.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let a = run(
        &["checklist", "create", "Synthetic groceries"],
        r#"[{"text":"Beans","checked":false},{"text":"Tea","checked":true}]"#,
    );
    assert!(a.status.success());
    let n: serde_json::Value = serde_json::from_slice(&a.stdout).unwrap();
    let id = n["id"].as_i64().unwrap().to_string();
    let rev = n["revision"].as_i64().unwrap().to_string();
    let b = run(&["note", "color", &id, &rev, "lagoon"], "");
    assert!(b.status.success());
    let n: serde_json::Value = serde_json::from_slice(&b.stdout).unwrap();
    assert_eq!(n["color"], "lagoon");
    let rev = n["revision"].as_i64().unwrap().to_string();
    let bad = run(
        &["checklist", "edit", &id, &rev, "Invalid"],
        r#"[{"text":"","checked":false}]"#,
    );
    assert!(!bad.status.success());
    let c = run(
        &["checklist", "edit", &id, &rev, "Synthetic groceries"],
        r#"[{"text":"Tea","checked":true},{"text":"Beans","checked":true}]"#,
    );
    assert!(c.status.success());
    let n: serde_json::Value = serde_json::from_slice(&c.stdout).unwrap();
    assert_eq!(n["color"], "lagoon");
    assert_eq!(n["checked_count"], 2);
    let show = run(&["note", "show", &id], "");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&show.stdout).unwrap(),
        n
    );
    assert!(
        !run(&["note", "color", &id, &rev, "moss"], "")
            .status
            .success()
    );
    let search = run(&["search", "beans"], "");
    let hits: serde_json::Value = serde_json::from_slice(&search.stdout).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["id"], n["id"]);
}

fn text_draft(title: &str, body: &str, target: Option<noteflow::DraftTarget>) -> noteflow::Draft {
    noteflow::Draft {
        target,
        content: noteflow::Content {
            title: title.into(),
            body: body.into(),
            ..Default::default()
        },
    }
}
#[test]
fn draft_checkpoint_reopens_without_publishing() {
    let f = Fixture::new();
    let s = f.store();
    assert_eq!(s.draft().unwrap().generation, 0);
    let d = text_draft("Unfinished", "partial", None);
    let saved = s.checkpoint(0, &d).unwrap();
    assert_eq!(saved.generation, 1);
    assert!(s.list("active").unwrap().is_empty());
    assert!(s.search("partial").unwrap().is_empty());
    drop(s);
    assert_eq!(f.store().draft().unwrap(), saved);
}
#[test]
fn draft_generation_blocks_other_session_and_stale_discard() {
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let x = text_draft("A", "first", None);
    let y = text_draft("B", "second", None);
    let saved = a.checkpoint(0, &x).unwrap();
    assert!(b.checkpoint(0, &y).is_err());
    assert!(b.discard_draft(0).is_err());
    assert!(b.commit_draft(0, &y, false).is_err());
    assert_eq!(b.draft().unwrap(), saved);
    let cleared = a.discard_draft(1).unwrap();
    assert_eq!(cleared.generation, 2);
    assert!(cleared.draft.is_none());
    assert!(b.checkpoint(1, &y).is_err());
}
#[test]
fn draft_commit_is_atomic_and_replay_safe() {
    let f = Fixture::new();
    let a = f.store();
    let d = text_draft("New", "once", None);
    a.checkpoint(0, &d).unwrap();
    let c = a.commit_draft(1, &d, false).unwrap();
    assert_eq!(c.generation, 2);
    assert_eq!(a.draft().unwrap().generation, 2);
    assert!(a.draft().unwrap().draft.is_none());
    assert!(a.commit_draft(1, &d, false).is_err());
    assert_eq!(a.list("active").unwrap().len(), 1);
    assert_eq!(a.search("once").unwrap()[0], c.note);
}
#[test]
fn stale_note_conflict_preserves_recovery_and_copy() {
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let n = a.create("A", "original").unwrap();
    let d = text_draft(
        "A",
        "draft",
        Some(noteflow::DraftTarget {
            id: n.id,
            revision: n.revision,
        }),
    );
    let saved = a.checkpoint(0, &d).unwrap();
    let external = b.update(n.id, n.revision, "A", "external edit").unwrap();
    assert!(a.commit_draft(saved.generation, &d, false).is_err());
    assert_eq!(a.draft().unwrap(), saved);
    assert_eq!(a.get(n.id).unwrap().unwrap(), external);
    let copy = a.commit_draft(saved.generation, &d, true).unwrap();
    assert_ne!(copy.note.id, n.id);
    assert_eq!(copy.note.body, "draft");
    assert_eq!(a.get(n.id).unwrap().unwrap(), external);
}
#[test]
fn incomplete_checklist_draft_recovers_and_invalid_commit_rolls_back() {
    use noteflow::{Content, Draft, NoteColor, NoteKind};
    let f = Fixture::new();
    let a = f.store();
    let mut d = Draft {
        target: None,
        content: Content {
            title: "List".into(),
            kind: NoteKind::Checklist,
            color: Some(NoteColor::Moss),
            items: vec![item("Done", true), item("", false)],
            ..Default::default()
        },
    };
    let saved = a.checkpoint(0, &d).unwrap();
    assert!(a.commit_draft(1, &d, false).is_err());
    assert_eq!(a.draft().unwrap(), saved);
    d.content.items[1].text = "Next".into();
    let c = a.commit_draft(1, &d, false).unwrap();
    assert_eq!(c.note.items, d.content.items);
    assert_eq!(c.note.color, "moss");
    assert_eq!(c.note.checked_count, 1);
}
#[test]
fn draft_bounds_and_target_validation() {
    let f = Fixture::new();
    let a = f.store();
    let d = text_draft("A", &"x".repeat(noteflow::MAX_BODY + 1), None);
    assert!(a.checkpoint(0, &d).is_err());
    let d = text_draft(
        "A",
        "bad",
        Some(noteflow::DraftTarget { id: 0, revision: 1 }),
    );
    assert!(a.checkpoint(0, &d).is_err());
    assert_eq!(a.draft().unwrap().generation, 0);
}
#[test]
fn schema_two_migration_preserves_checklists_and_initializes_recovery() {
    let f = Fixture::new();
    fs::DirBuilder::new().mode(0o700).create(&f.0).unwrap();
    let db = f.0.join("noteflow.db");
    let _file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&db)
        .unwrap();
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002.sql"))
        .unwrap();
    c.execute("INSERT INTO notes(title,body,kind,color,revision) VALUES('List','Coffee','checklist','iris',5)",[]).unwrap();
    c.execute("INSERT INTO checklist_items VALUES(1,0,'Coffee',1)", [])
        .unwrap();
    c.pragma_update(None, "application_id", 0x4e46574c).unwrap();
    c.pragma_update(None, "user_version", 2).unwrap();
    drop(c);
    let a = f.store();
    let n = a.get(1).unwrap().unwrap();
    assert_eq!(n.revision, 5);
    assert_eq!(n.items, vec![item("Coffee", true)]);
    assert_eq!(n.color, "iris");
    assert_eq!(a.search("coffee").unwrap()[0], n);
    assert_eq!(a.draft().unwrap().generation, 0);
    assert!(a.draft().unwrap().draft.is_none());
}

#[test]
fn draft_protocol_across_processes() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let f = Fixture::new();
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_noteflow"))
            .arg("--data-dir")
            .arg(&f.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let req = r#"{"action":"draft_checkpoint","generation":0,"draft":{"target":null,"content":{"title":"Draft","body":"Only local recovery"}}}"#;
    let first = run(&["ui-request"], req);
    assert!(first.status.success());
    let saved: serde_json::Value = serde_json::from_slice(&first.stdout).unwrap();
    let reopened = run(&["draft", "show"], "");
    assert!(reopened.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&reopened.stdout).unwrap(),
        saved
    );
    let commit = r#"{"action":"draft_commit","generation":1,"draft":{"target":null,"content":{"title":"Draft","body":"Only local recovery"}}}"#;
    assert!(run(&["ui-request"], commit).status.success());
    assert!(!run(&["ui-request"], commit).status.success());
    let list = run(&["note", "list"], "");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&list.stdout)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let cleared = run(&["draft", "show"], "");
    let state: serde_json::Value = serde_json::from_slice(&cleared.stdout).unwrap();
    assert_eq!(state["generation"], 2);
    assert!(state["draft"].is_null());
}

fn paths(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}
fn filter(view: &str) -> noteflow::NoteFilter {
    noteflow::NoteFilter {
        view: view.into(),
        query: None,
        label: None,
        kind: None,
        color: None,
    }
}
#[test]
fn labels_normalize_deduplicate_and_survive_ordinary_edits() {
    use noteflow::Content;
    let f = Fixture::new();
    let s = f.store();
    let n = s
        .create_content(&Content {
            title: "Note".into(),
            body: "Coffee".into(),
            labels: Some(paths(&[" Work / Projects ", "Ideas", "Work/Projects"])),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(n.labels, paths(&["Ideas", "Work/Projects"]));
    let changed = s.update(n.id, n.revision, "Note", "Tea").unwrap();
    assert_eq!(changed.labels, n.labels);
    assert_eq!(s.search("Tea").unwrap()[0].labels, n.labels);
    let cleared = s.set_labels(n.id, changed.revision, &[]).unwrap();
    assert!(cleared.labels.is_empty());
    assert!(s.labels().unwrap().is_empty());
}
#[test]
fn nested_labels_and_combined_filters_match_before_limit() {
    use noteflow::{Content, NoteColor, NoteKind};
    let f = Fixture::new();
    let s = f.store();
    let wanted = s
        .create_content(&Content {
            title: "Target".into(),
            kind: NoteKind::Checklist,
            color: Some(NoteColor::Moss),
            items: vec![item("Buy coffee", false)],
            labels: Some(paths(&["Work/Projects/Alpha", "Shopping"])),
            ..Default::default()
        })
        .unwrap();
    for path in ["Workplace", "work/Projects", "Work/Other"] {
        s.create_content(&Content {
            title: path.into(),
            body: "Buy coffee".into(),
            labels: Some(paths(&[path])),
            ..Default::default()
        })
        .unwrap();
    }
    for i in 0..205 {
        s.create(&format!("Other {i}"), "Buy coffee").unwrap();
    }
    let mut f = filter("active");
    f.label = Some("Work".into());
    let matches = s.filtered(&f, true).unwrap();
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().any(|n| n.id == wanted.id));
    f.query = Some("coffee".into());
    f.kind = Some(NoteKind::Checklist);
    f.color = Some(NoteColor::Moss);
    assert_eq!(s.filtered(&f, true).unwrap()[0].id, wanted.id);
    assert_eq!(s.filtered(&f, true).unwrap().len(), 1);
    f.label = Some("Work/Projects/Alpha".into());
    assert_eq!(s.filtered(&f, false).unwrap(), vec![wanted]);
    f.label = Some("Work/Projects/Other".into());
    assert!(s.filtered(&f, true).unwrap().is_empty());
    f.label = Some("Work".into());
    f.query = Some("coffee OR absent".into());
    assert!(s.filtered(&f, true).unwrap().is_empty());
}
#[test]
fn invalid_labels_and_stale_edits_are_atomic() {
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let n = a.create("Title", "Original").unwrap();
    let updated = b
        .set_labels(n.id, n.revision, &paths(&["Work/Project"]))
        .unwrap();
    assert!(a.set_labels(n.id, n.revision, &paths(&["Other"])).is_err());
    for invalid in [
        "",
        "Work//Bad",
        "/Work",
        "Work/",
        "Work/../Bad",
        "Work/a/b/c/d",
        "Name,split",
        "Line\nbreak",
    ] {
        assert!(
            a.set_labels(n.id, updated.revision, &paths(&[invalid]))
                .is_err()
        );
    }
    assert!(
        a.set_labels(n.id, updated.revision, &["x".repeat(81)])
            .is_err()
    );
    assert!(
        a.set_labels(n.id, updated.revision, &vec!["Label".into(); 17])
            .is_err()
    );
    assert_eq!(a.get(n.id).unwrap().unwrap(), updated);
}
#[test]
fn label_catalog_and_filters_respect_archive_and_trash() {
    let f = Fixture::new();
    let s = f.store();
    let n = s.create("A", "body").unwrap();
    let n = s
        .set_labels(n.id, n.revision, &paths(&["Work/One"]))
        .unwrap();
    let n = s.state(n.id, n.revision, "archive").unwrap();
    let mut q = filter("active");
    q.label = Some("Work".into());
    assert!(s.filtered(&q, true).unwrap().is_empty());
    q.view = "archive".into();
    assert_eq!(s.filtered(&q, false).unwrap(), vec![n]);
    assert_eq!(s.labels().unwrap()[0].count, 1);
    let n = s.get(1).unwrap().unwrap();
    let n = s.state(n.id, n.revision, "trash").unwrap();
    assert!(s.labels().unwrap().is_empty());
    q.view = "trash".into();
    assert_eq!(s.filtered(&q, false).unwrap(), vec![n]);
    let n = s.get(1).unwrap().unwrap();
    let n = s.state(n.id, n.revision, "restore").unwrap();
    assert_eq!(n.labels, paths(&["Work/One"]));
}
#[test]
fn recovery_keeps_label_edits_and_rejects_invalid_publication() {
    let f = Fixture::new();
    let s = f.store();
    let mut d = text_draft("New", "Body", None);
    d.content.labels = Some(paths(&["Ideas/"]));
    let checkpoint = s.checkpoint(0, &d).unwrap();
    assert!(s.commit_draft(1, &d, false).is_err());
    assert_eq!(s.draft().unwrap(), checkpoint);
    d.content.labels = Some(paths(&["Ideas/Local"]));
    let saved = s.checkpoint(1, &d).unwrap();
    drop(s);
    let s = f.store();
    assert_eq!(s.draft().unwrap(), saved);
    let committed = s.commit_draft(2, &d, false).unwrap();
    assert_eq!(committed.note.labels, paths(&["Ideas/Local"]));
}
#[test]
fn schema_three_migration_preserves_draft_and_notes() {
    let f = Fixture::new();
    fs::DirBuilder::new().mode(0o700).create(&f.0).unwrap();
    let db = f.0.join("noteflow.db");
    let _file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&db)
        .unwrap();
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/003.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO notes(title,body,revision,color) VALUES('Original','Keep content',7,'iris')",
        [],
    )
    .unwrap();
    c.execute("UPDATE editor_draft SET generation=5,payload=?1 WHERE slot=1",[r#"{"target":{"id":1,"revision":7},"content":{"title":"Draft","body":"Unpublished","kind":"text","items":[],"color":"iris"}}"#]).unwrap();
    c.pragma_update(None, "application_id", 0x4e46574c).unwrap();
    c.pragma_update(None, "user_version", 3).unwrap();
    drop(c);
    let s = f.store();
    let n = s.get(1).unwrap().unwrap();
    assert_eq!(n.revision, 7);
    assert_eq!(n.body, "Keep content");
    assert!(n.labels.is_empty());
    let d = s.draft().unwrap();
    assert_eq!(d.generation, 5);
    let d = d.draft.unwrap();
    assert_eq!(d.content.body, "Unpublished");
    assert!(d.content.labels.is_none());
    assert_eq!(s.search("content").unwrap()[0], n);
    let n = s.commit_draft(5, &d, false).unwrap().note;
    assert_eq!(n.body, "Unpublished");
    assert!(n.labels.is_empty());
}

#[test]
fn cli_label_assignment_catalog_and_filter() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let f = Fixture::new();
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_noteflow"))
            .arg("--data-dir")
            .arg(&f.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let r = run(&["note", "create", "Synthetic"], "Coffee plan");
    assert!(r.status.success());
    let n: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    let id = n["id"].as_i64().unwrap().to_string();
    let rev = n["revision"].as_i64().unwrap().to_string();
    let r = run(&["label", "set", &id, &rev], r#"["Work/Projects","Ideas"]"#);
    assert!(r.status.success());
    let n: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(n["labels"], serde_json::json!(["Ideas", "Work/Projects"]));
    assert!(
        !run(&["label", "set", &id, &rev], r#"["Stale"]"#)
            .status
            .success()
    );
    let r = run(&["label", "list"], "");
    assert!(r.status.success());
    let labels: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(
        labels,
        serde_json::json!([{"path":"Ideas","count":1},{"path":"Work/Projects","count":1}])
    );
    let r = run(
        &["filter"],
        r#"{"view":"active","label":"Work","query":"coffee","kind":"text","color":"neutral"}"#,
    );
    assert!(r.status.success());
    let hits: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(hits, serde_json::json!([n]));
}

#[test]
fn page_traverses_more_than_200_with_pins_and_filters() {
    use noteflow::{Content, NoteColor, PageRequest};
    let fixture = Fixture::new();
    let s = fixture.store();
    // Create the corpus in one transaction through the same schema, including
    // real FTS triggers, to keep the scale regression independent of fsync speed.
    let mut c = rusqlite::Connection::open(fixture.0.join("noteflow.db")).unwrap();
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
        .unwrap();
    let tx = c.transaction().unwrap();
    tx.execute("INSERT INTO labels(path) VALUES('Work/Projects')", [])
        .unwrap();
    for i in 1..=257 {
        tx.execute(
            "INSERT INTO notes(id,title,body,pinned,color) VALUES(?1,?2,'Coffee plan',?3,'moss')",
            rusqlite::params![i, format!("Note {i}"), i % 11 == 0],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO note_labels SELECT ?1,id FROM labels WHERE path='Work/Projects'",
            [i],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    drop(c);
    let mut q = filter("active");
    q.label = Some("Work".into());
    q.query = Some("coffee".into());
    q.color = Some(NoteColor::Moss);
    let mut request = PageRequest {
        filter: q,
        after: None,
        limit: 48,
    };
    let mut seen = Vec::new();
    let mut page_lengths = Vec::new();
    loop {
        let result = s.page(&request).unwrap();
        page_lengths.push(result.notes.len());
        seen.extend(result.notes.iter().map(|n| (n.pinned, n.id)));
        let Some(cursor) = result.next else { break };
        let last = result.notes.last().unwrap();
        assert_eq!((cursor.pinned, cursor.id), (last.pinned, last.id));
        request.after = Some(cursor);
        assert!(page_lengths.len() < 8);
    }
    let expected: Vec<(bool, i64)> = (1..=257)
        .rev()
        .filter(|i| i % 11 == 0)
        .map(|i| (true, i))
        .chain((1..=257).rev().filter(|i| i % 11 != 0).map(|i| (false, i)))
        .collect();
    assert_eq!(seen, expected);
    assert_eq!(page_lengths, [48, 48, 48, 48, 48, 17]);
    assert_eq!(s.filtered(&request.filter, true).unwrap().len(), 200);
    let note = s
        .create_content(&Content {
            title: "Long".into(),
            body: "coffee ".repeat(500),
            ..Default::default()
        })
        .unwrap();
    let r = s
        .page(&PageRequest {
            filter: filter("active"),
            after: Some(noteflow::PageCursor {
                id: note.id + 1,
                pinned: false,
            }),
            limit: 1,
        })
        .unwrap();
    assert_eq!(r.notes[0].id, note.id);
    assert_eq!(r.notes[0].body.chars().count(), 600);
}
#[test]
fn page_archive_trash_and_cursor_removed_from_view() {
    use noteflow::PageRequest;
    let f = Fixture::new();
    let s = f.store();
    let mut archived = Vec::new();
    for i in 0..6 {
        let n = s.create(&format!("Archived {i}"), "Local body").unwrap();
        let n = if i % 2 == 0 {
            s.state(n.id, n.revision, "pin").unwrap()
        } else {
            n
        };
        archived.push(s.state(n.id, n.revision, "archive").unwrap());
    }
    let mut r = PageRequest {
        filter: filter("archive"),
        after: None,
        limit: 2,
    };
    let a = s.page(&r).unwrap();
    assert_eq!(a.notes.iter().map(|n| n.id).collect::<Vec<_>>(), [6, 5]);
    let last = a.notes.last().unwrap();
    let cursor = a.next.unwrap();
    // A cursor identifies a sort boundary; it need not reference an existing row in the view.
    s.state(last.id, last.revision, "trash").unwrap();
    r.after = Some(cursor);
    let b = s.page(&r).unwrap();
    assert_eq!(b.notes.iter().map(|n| n.id).collect::<Vec<_>>(), [4, 3]);
    r.after = b.next;
    let c = s.page(&r).unwrap();
    assert_eq!(c.notes.iter().map(|n| n.id).collect::<Vec<_>>(), [2, 1]);
    assert!(c.next.is_none());
    let trash = s
        .page(&PageRequest {
            filter: filter("trash"),
            after: None,
            limit: 1,
        })
        .unwrap();
    assert_eq!(trash.notes[0].id, 5);
    assert!(trash.next.is_none());
}
#[test]
fn page_validation_empty_and_exact_tail() {
    use noteflow::{PageCursor, PageRequest};
    let f = Fixture::new();
    let s = f.store();
    let mut r = PageRequest {
        filter: filter("active"),
        after: None,
        limit: 0,
    };
    assert!(s.page(&r).is_err());
    r.limit = 101;
    assert!(s.page(&r).is_err());
    r.limit = 2;
    r.after = Some(PageCursor {
        id: 0,
        pinned: false,
    });
    assert!(s.page(&r).is_err());
    r.after = None;
    let empty = s.page(&r).unwrap();
    assert!(empty.notes.is_empty());
    assert!(empty.next.is_none());
    s.create("First", "One").unwrap();
    s.create("Second", "Two").unwrap();
    let exact = s.page(&r).unwrap();
    assert_eq!(exact.notes.len(), 2);
    assert!(exact.next.is_none());
}
#[test]
fn cli_page_roundtrip() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let f = Fixture::new();
    let s = f.store();
    for i in 0..3 {
        s.create(&format!("Note {i}"), "Coffee").unwrap();
    }
    let run = |input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_noteflow"))
            .arg("--data-dir")
            .arg(&f.0)
            .arg("page")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let result = run(r#"{"filter":{"view":"active","query":"coffee"},"limit":2}"#);
    assert!(result.status.success());
    let a: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(a["notes"].as_array().unwrap().len(), 2);
    assert_eq!(a["next"]["id"], 2);
    let next = serde_json::json!({"filter":{"view":"active","query":"coffee"},"after":a["next"],"limit":2});
    let result = run(&next.to_string());
    assert!(result.status.success());
    let b: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(b["notes"].as_array().unwrap().len(), 1);
    assert_eq!(b["notes"][0]["id"], 1);
    assert!(b["next"].is_null());
    assert!(
        !run(r#"{"filter":{"view":"active"},"limit":101}"#)
            .status
            .success()
    );
}

/// Explicit opt-in benchmark: all content is synthetic and the fixture is
/// deleted after the test. Not a release/performance gate.
#[test]
#[ignore = "opt-in 100k-note synthetic scale benchmark"]
fn flowgrid_scale_benchmark() {
    use noteflow::{NoteColor, PageCursor, PageRequest};
    use std::time::Instant;
    let f = Fixture::new();
    let s = f.store();
    let mut c = rusqlite::Connection::open(f.0.join("noteflow.db")).unwrap();
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
        .unwrap();
    let start = Instant::now();
    let tx = c.transaction().unwrap();
    tx.execute("INSERT INTO labels(path) VALUES('Work/Projects')", [])
        .unwrap();
    {
        let mut insert = tx
            .prepare("INSERT INTO notes(id,title,body,pinned,color) VALUES(?1,?2,?3,?4,?5)")
            .unwrap();
        let mut link = tx
            .prepare("INSERT INTO note_labels SELECT ?1,id FROM labels WHERE path='Work/Projects'")
            .unwrap();
        for i in 1..=100_000_i64 {
            let body = if i % 20 == 0 {
                format!("Coffee planning reference {i} with local notes")
            } else {
                format!("Synthetic project reference {i} with local notes")
            };
            insert
                .execute(rusqlite::params![
                    i,
                    format!("Synthetic note {i}"),
                    body,
                    i % 101 == 0,
                    if i % 20 == 0 { "moss" } else { "neutral" }
                ])
                .unwrap();
            if i % 20 == 0 {
                link.execute([i]).unwrap();
            }
        }
    }
    tx.commit().unwrap();
    drop(c);
    println!(
        "Fixture: 100000 synthetic notes, 5000 matching filter, build mode {}, corpus creation {:.2} s",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        start.elapsed().as_secs_f64()
    );
    let mut fts = filter("active");
    fts.query = Some("coffee".into());
    fts.label = Some("Work".into());
    fts.color = Some(NoteColor::Moss);
    let scenarios = [
        (
            "first page",
            PageRequest {
                filter: filter("active"),
                after: None,
                limit: 48,
            },
        ),
        (
            "deep cursor",
            PageRequest {
                filter: filter("active"),
                after: Some(PageCursor {
                    id: 20_000,
                    pinned: false,
                }),
                limit: 48,
            },
        ),
        (
            "FTS + label + color",
            PageRequest {
                filter: fts,
                after: None,
                limit: 48,
            },
        ),
    ];
    for (name, req) in scenarios {
        let first = s.page(&req).unwrap();
        assert_eq!(first.notes.len(), 48);
        assert!(first.next.is_some());
        let mut timings = Vec::new();
        for _ in 0..30 {
            let t = Instant::now();
            let result = s.page(&req).unwrap();
            let elapsed = t.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(result.notes.len(), 48);
            timings.push(elapsed);
        }
        timings.sort_by(f64::total_cmp);
        println!(
            "{name}: p50 {:.3} ms; p95 {:.3} ms; max {:.3} ms (30 warm samples)",
            timings[14], timings[28], timings[29]
        );
    }
    s.check().unwrap();
}

#[test]
fn collection_roundtrip_and_live_membership() {
    use noteflow::{Content, NoteColor, NoteKind, PageRequest};
    let f = Fixture::new();
    let s = f.store();
    let matching = s
        .create_content(&Content {
            title: "Groceries".into(),
            kind: NoteKind::Checklist,
            color: Some(NoteColor::Moss),
            items: vec![item("Buy coffee", false)],
            labels: Some(paths(&["Work/Projects"])),
            ..Default::default()
        })
        .unwrap();
    let mut q = filter("active");
    q.query = Some(" coffee ".into());
    q.label = Some(" Work / Projects ".into());
    q.kind = Some(NoteKind::Checklist);
    q.color = Some(NoteColor::Moss);
    let record = s.save_search("  Project shopping  ", &q).unwrap();
    assert_eq!(record.name, "Project shopping");
    assert_eq!(record.filter.query.as_deref(), Some("coffee"));
    assert_eq!(record.filter.label.as_deref(), Some("Work/Projects"));
    drop(s);
    let s = f.store();
    assert_eq!(s.saved_search(record.id).unwrap(), record);
    assert_eq!(
        s.saved_searches().unwrap(),
        vec![s.saved_search(record.id).unwrap()]
    );
    let mut r = PageRequest {
        filter: record.filter.clone(),
        after: None,
        limit: 48,
    };
    assert_eq!(s.page(&r).unwrap().notes[0].id, matching.id);
    let archived = s.state(matching.id, matching.revision, "archive").unwrap();
    assert!(s.page(&r).unwrap().notes.is_empty());
    r.filter.view = "archive".into();
    let updated = s
        .update_search(record.id, record.revision, "Archived shopping", &r.filter)
        .unwrap();
    assert_eq!(updated.revision, 2);
    assert_eq!(s.page(&r).unwrap().notes[0].id, matching.id);
    s.remove_search(updated.id, updated.revision).unwrap();
    assert!(s.saved_searches().unwrap().is_empty());
    assert_eq!(s.get(matching.id).unwrap().unwrap(), archived);
}
#[test]
fn collection_revision_conflicts_duplicate_names_and_nonreused_ids() {
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let q = filter("active");
    let first = a.save_search("Ideas", &q).unwrap();
    assert!(b.save_search(" Ideas ", &q).is_err());
    let other = b.save_search("Work", &q).unwrap();
    assert!(
        a.update_search(first.id, first.revision, "Work", &q)
            .is_err()
    );
    assert_eq!(a.saved_search(first.id).unwrap(), first);
    let changed = b
        .update_search(first.id, first.revision, "Local ideas", &q)
        .unwrap();
    assert!(
        a.update_search(first.id, first.revision, "Stale", &q)
            .is_err()
    );
    assert!(a.remove_search(first.id, first.revision).is_err());
    assert_eq!(a.saved_search(first.id).unwrap(), changed);
    a.remove_search(changed.id, changed.revision).unwrap();
    let replacement = b.save_search("Local ideas", &q).unwrap();
    assert!(replacement.id > other.id);
    assert!(a.remove_search(changed.id, changed.revision).is_err());
    assert_eq!(a.saved_search(replacement.id).unwrap(), replacement);
}
#[test]
fn collection_rejects_invalid_names_and_filters_without_mutation() {
    let f = Fixture::new();
    let s = f.store();
    let mut q = filter("active");
    for name in ["", " ", "bad\nname", "bad\0name"] {
        assert!(s.save_search(name, &q).is_err());
    }
    assert!(s.save_search(&"é".repeat(41), &q).is_err());
    q.view = "invalid".into();
    assert!(s.save_search("Invalid", &q).is_err());
    q.view = "active".into();
    q.query = Some(" ".into());
    assert!(s.save_search("Invalid", &q).is_err());
    q.query = Some("x".repeat(257));
    assert!(s.save_search("Invalid", &q).is_err());
    q.query = None;
    q.label = Some("Work//Bad".into());
    assert!(s.save_search("Invalid", &q).is_err());
    assert!(s.saved_searches().unwrap().is_empty());
    q.label = None;
    let record = s.save_search("Valid", &q).unwrap();
    q.view = "invalid".into();
    assert!(
        s.update_search(record.id, record.revision, "Bad", &q)
            .is_err()
    );
    assert_eq!(s.saved_search(record.id).unwrap(), record);
}
#[test]
fn collection_capacity_is_bounded_and_explicit_removal_frees_slot() {
    let f = Fixture::new();
    let s = f.store();
    let q = filter("active");
    let first = s.save_search("Collection 000", &q).unwrap();
    // Seed remaining valid synthetic definitions through one transaction.
    let mut c = rusqlite::Connection::open(f.0.join("noteflow.db")).unwrap();
    let tx = c.transaction().unwrap();
    let json = serde_json::to_string(&q).unwrap();
    for i in 1..100 {
        tx.execute(
            "INSERT INTO saved_searches(name,filter_json) VALUES(?1,?2)",
            rusqlite::params![format!("Collection {i:03}"), json],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    drop(c);
    assert_eq!(s.saved_searches().unwrap().len(), 100);
    assert!(s.save_search("Overflow", &q).is_err());
    s.remove_search(first.id, first.revision).unwrap();
    assert_eq!(
        s.save_search("Replacement", &q).unwrap().name,
        "Replacement"
    );
    assert_eq!(s.saved_searches().unwrap().len(), 100);
}
#[test]
fn schema_four_migration_preserves_labels_draft_and_revision() {
    let f = Fixture::new();
    fs::DirBuilder::new().mode(0o700).create(&f.0).unwrap();
    let db = f.0.join("noteflow.db");
    let _file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&db)
        .unwrap();
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/003.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/004.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO notes(title,body,revision,color) VALUES('Original','Keep content',7,'iris')",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO labels(path) VALUES('Work/Projects')", [])
        .unwrap();
    c.execute("INSERT INTO note_labels VALUES(1,1)", [])
        .unwrap();
    c.execute("UPDATE editor_draft SET generation=5,payload=?1 WHERE slot=1",[r#"{"target":{"id":1,"revision":7},"content":{"title":"Draft","body":"Unpublished","kind":"text","items":[],"color":"iris","labels":["Work/Projects"]}}"#]).unwrap();
    c.pragma_update(None, "application_id", 0x4e46574c).unwrap();
    c.pragma_update(None, "user_version", 4).unwrap();
    drop(c);
    let s = f.store();
    let n = s.get(1).unwrap().unwrap();
    assert_eq!(n.revision, 7);
    assert_eq!(n.labels, paths(&["Work/Projects"]));
    assert_eq!(n.body, "Keep content");
    assert_eq!(s.search("content").unwrap()[0], n);
    let d = s.draft().unwrap();
    assert_eq!(d.generation, 5);
    assert_eq!(
        d.draft.unwrap().content.labels,
        Some(paths(&["Work/Projects"]))
    );
    assert!(s.saved_searches().unwrap().is_empty());
    let saved = s.save_search("Work", &filter("active")).unwrap();
    drop(s);
    assert_eq!(f.store().saved_search(saved.id).unwrap(), saved);
}
#[test]
fn cli_collection_page_and_definition_only_removal() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let f = Fixture::new();
    let s = f.store();
    for i in 0..3 {
        s.create(&format!("Note {i}"), "Coffee").unwrap();
    }
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_noteflow"))
            .arg("--data-dir")
            .arg(&f.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let r = run(
        &["collection", "create", "Coffee"],
        r#"{"view":"active","query":"coffee"}"#,
    );
    assert!(r.status.success());
    let record: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    let id = record["id"].as_i64().unwrap().to_string();
    let rev = record["revision"].as_i64().unwrap().to_string();
    let show = run(&["collection", "show", &id], "");
    assert!(show.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&show.stdout).unwrap(),
        record
    );
    let r = run(&["collection", "page", &id], r#"{"limit":2}"#);
    assert!(r.status.success());
    let a: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(a["notes"].as_array().unwrap().len(), 2);
    let r = run(
        &["collection", "page", &id],
        &serde_json::json!({"limit":2,"after":a["next"]}).to_string(),
    );
    assert!(r.status.success());
    let b: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(b["notes"].as_array().unwrap().len(), 1);
    assert!(b["next"].is_null());
    let r = run(
        &["collection", "update", &id, &rev, "Coffee renamed"],
        r#"{"view":"active","query":"coffee"}"#,
    );
    assert!(r.status.success());
    let updated: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert!(
        !run(&["collection", "remove", &id, &rev], "")
            .status
            .success()
    );
    let revision = updated["revision"].as_i64().unwrap().to_string();
    assert!(
        run(&["collection", "remove", &id, &revision], "")
            .status
            .success()
    );
    assert!(s.saved_searches().unwrap().is_empty());
    assert_eq!(s.list("active").unwrap().len(), 3);
}

fn label_change(source: &str, destination: Option<&str>) -> noteflow::LabelChange {
    noteflow::LabelChange {
        source: source.into(),
        destination: destination.map(str::to_owned),
    }
}
#[test]
fn label_tree_counts_distinct_notes_and_paginates_branches() {
    use noteflow::{Content, LabelTreeRequest};
    let f = Fixture::new();
    let s = f.store();
    let n = s
        .create_content(&Content {
            title: "A".into(),
            body: "A body".into(),
            labels: Some(paths(&[
                "Work",
                "Work/Projects",
                "Work/Projects/Alpha",
                "Work/Other",
            ])),
            ..Default::default()
        })
        .unwrap();
    let m = s
        .create_content(&Content {
            title: "B".into(),
            body: "B body".into(),
            labels: Some(paths(&["Work/Projects", "Personal", "Workplace"])),
            ..Default::default()
        })
        .unwrap();
    s.state(m.id, m.revision, "trash").unwrap();
    let mut r = LabelTreeRequest {
        parent: None,
        after: None,
        limit: 2,
    };
    let a = s.label_tree(&r).unwrap();
    assert_eq!(
        a.nodes.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(),
        ["Personal", "Work"]
    );
    let work = &a.nodes[1];
    assert_eq!(
        (work.note_count, work.direct_count, work.has_children),
        (2, 1, true)
    );
    r.after = a.next;
    let b = s.label_tree(&r).unwrap();
    assert_eq!(b.nodes[0].path, "Workplace");
    assert!(b.next.is_none());
    r.parent = Some("Work".into());
    r.after = None;
    let children = s.label_tree(&r).unwrap();
    assert_eq!(
        children
            .nodes
            .iter()
            .map(|x| x.path.as_str())
            .collect::<Vec<_>>(),
        ["Work/Other", "Work/Projects"]
    );
    assert_eq!(
        (
            children.nodes[1].note_count,
            children.nodes[1].direct_count,
            children.nodes[1].has_children
        ),
        (2, 2, true)
    );
    r.after = Some("Workplace".into());
    assert!(s.label_tree(&r).is_err());
    r.after = None;
    r.limit = 101;
    assert!(s.label_tree(&r).is_err());
    assert_eq!(s.get(n.id).unwrap().unwrap(), n);
}
#[test]
fn subtree_rename_preserves_content_rewrites_collections_and_invalidates_stale_edit() {
    use noteflow::{Content, NoteColor};
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let n = a
        .create_content(&Content {
            title: "A".into(),
            body: "Coffee plans".into(),
            labels: Some(paths(&["Work", "Work/Projects", "Workplace"])),
            color: Some(NoteColor::Iris),
            ..Default::default()
        })
        .unwrap();
    let m = a
        .create_content(&Content {
            title: "B".into(),
            body: "Other".into(),
            labels: Some(paths(&["Work/Projects/Alpha"])),
            ..Default::default()
        })
        .unwrap();
    let m = a.state(m.id, m.revision, "trash").unwrap();
    let mut q = filter("active");
    q.label = Some("Work/Projects".into());
    let saved = a.save_search("Projects", &q).unwrap();
    let change = label_change("Work", Some("Studio"));
    let impact = a.preview_label_change(&change).unwrap();
    assert_eq!(
        (
            impact.label_count,
            impact.note_count,
            impact.collection_count
        ),
        (3, 2, 1)
    );
    assert!(!impact.draft_blocked);
    a.apply_label_change(&change, impact.generation).unwrap();
    let new = a.get(n.id).unwrap().unwrap();
    assert_eq!(
        new.labels,
        paths(&["Studio", "Studio/Projects", "Workplace"])
    );
    assert_eq!(new.revision, n.revision + 1);
    assert_eq!(new.body, n.body);
    assert_eq!(new.color, n.color);
    assert!(b.update(n.id, n.revision, "Stale", "old").is_err());
    let other = a.get(m.id).unwrap().unwrap();
    assert!(other.trashed);
    assert_eq!(other.labels, paths(&["Studio/Projects/Alpha"]));
    assert_eq!(other.revision, m.revision + 1);
    let collection = a.saved_search(saved.id).unwrap();
    assert_eq!(collection.revision, saved.revision + 1);
    assert_eq!(collection.filter.label.as_deref(), Some("Studio/Projects"));
    assert_eq!(
        a.filtered(&collection.filter, false).unwrap(),
        vec![a.get(n.id).unwrap().unwrap()]
    );
    assert_eq!(a.search("coffee").unwrap(), vec![new]);
    assert!(
        b.update_search(saved.id, saved.revision, "Stale", &q)
            .is_err()
    );
    assert!(a.apply_label_change(&change, impact.generation).is_err());
}
#[test]
fn label_removal_blocks_dependencies_and_preserves_archived_trashed_notes() {
    let f = Fixture::new();
    let s = f.store();
    let n = s.create("A", "Keep this body").unwrap();
    let n = s
        .set_labels(n.id, n.revision, &paths(&["Work/Projects", "Ideas"]))
        .unwrap();
    let n = s.state(n.id, n.revision, "archive").unwrap();
    let m = s.create("B", "Keep trash content").unwrap();
    let m = s.set_labels(m.id, m.revision, &paths(&["Work"])).unwrap();
    let m = s.state(m.id, m.revision, "trash").unwrap();
    let mut q = filter("archive");
    q.label = Some("Work/Projects".into());
    let saved = s.save_search("Projects", &q).unwrap();
    let change = label_change("Work", None);
    let impact = s.preview_label_change(&change).unwrap();
    assert_eq!((impact.note_count, impact.collection_count), (2, 1));
    assert!(s.apply_label_change(&change, impact.generation).is_err());
    assert_eq!(s.get(n.id).unwrap().unwrap(), n);
    assert_eq!(s.get(m.id).unwrap().unwrap(), m);
    s.remove_search(saved.id, saved.revision).unwrap();
    assert!(s.apply_label_change(&change, impact.generation).is_err());
    let impact = s.preview_label_change(&change).unwrap();
    s.apply_label_change(&change, impact.generation).unwrap();
    let a = s.get(n.id).unwrap().unwrap();
    assert!(a.archived);
    assert_eq!(a.body, n.body);
    assert_eq!(a.labels, paths(&["Ideas"]));
    assert_eq!(a.revision, n.revision + 1);
    let b = s.get(m.id).unwrap().unwrap();
    assert!(b.trashed);
    assert_eq!(b.body, m.body);
    assert!(b.labels.is_empty());
    assert_eq!(b.revision, m.revision + 1);
}
#[test]
fn global_label_change_rejects_stale_preview_drafts_and_invalid_destinations() {
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let n = a.create("A", "Body").unwrap();
    let n = a
        .set_labels(
            n.id,
            n.revision,
            &paths(&["Work/Projects/Alpha", "Existing/Child"]),
        )
        .unwrap();
    for dest in [
        "Work",
        "Work/Projects",
        "Existing",
        "Other/a/b",
        "Bad//Path",
    ] {
        assert!(
            a.preview_label_change(&label_change("Work", Some(dest)))
                .is_err(),
            "{dest}"
        );
    }
    let change = label_change("Work", Some("Studio"));
    let impact = a.preview_label_change(&change).unwrap();
    let m = b.create("B", "Other").unwrap();
    b.set_labels(m.id, m.revision, &paths(&["Work/Other"]))
        .unwrap();
    assert!(a.apply_label_change(&change, impact.generation).is_err());
    let impact = a.preview_label_change(&change).unwrap();
    let draft = text_draft("Draft", "Unpublished", None);
    b.checkpoint(b.draft().unwrap().generation, &draft).unwrap();
    assert!(a.apply_label_change(&change, impact.generation).is_err());
    let blocked = a.preview_label_change(&change).unwrap();
    assert!(blocked.draft_blocked);
    assert!(a.apply_label_change(&change, blocked.generation).is_err());
    assert_eq!(a.draft().unwrap().draft, Some(draft));
    assert_eq!(a.get(n.id).unwrap().unwrap(), n);
    b.discard_draft(b.draft().unwrap().generation).unwrap();
    let fresh = a.preview_label_change(&change).unwrap();
    assert!(!fresh.draft_blocked);
    assert_eq!(fresh.note_count, 2);
    a.apply_label_change(&change, fresh.generation).unwrap();
}
#[test]
fn schema_five_migration_preserves_saved_filter_and_catalog_generation() {
    let f = Fixture::new();
    fs::DirBuilder::new().mode(0o700).create(&f.0).unwrap();
    let db = f.0.join("noteflow.db");
    let _file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&db)
        .unwrap();
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/003.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/004.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/005.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO notes(title,body,revision) VALUES('Original','Keep content',7)",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO labels(path) VALUES('Work/Projects')", [])
        .unwrap();
    c.execute("INSERT INTO note_labels VALUES(1,1)", [])
        .unwrap();
    c.execute(
        "INSERT INTO saved_searches(name,revision,filter_json) VALUES('Work',4,?1)",
        [r#"{"view":"active","label":"Work"}"#],
    )
    .unwrap();
    c.execute("UPDATE editor_draft SET generation=5,payload=?1 WHERE slot=1",[r#"{"target":{"id":1,"revision":7},"content":{"title":"Draft","body":"Unpublished","kind":"text","items":[],"color":"neutral","labels":["Work/Projects"]}}"#]).unwrap();
    c.pragma_update(None, "application_id", 0x4e46574c).unwrap();
    c.pragma_update(None, "user_version", 5).unwrap();
    drop(c);
    let s = f.store();
    let n = s.get(1).unwrap().unwrap();
    assert_eq!(n.revision, 7);
    assert_eq!(n.labels, paths(&["Work/Projects"]));
    assert_eq!(n.body, "Keep content");
    assert_eq!(s.saved_search(1).unwrap().revision, 4);
    assert_eq!(s.draft().unwrap().generation, 5);
    let impact = s
        .preview_label_change(&label_change("Work", Some("Studio")))
        .unwrap();
    assert_eq!(impact.generation, 0);
    assert!(impact.draft_blocked);
    assert_eq!(s.search("content").unwrap()[0], n);
    s.discard_draft(5).unwrap();
    assert_eq!(
        s.preview_label_change(&label_change("Work", Some("Studio")))
            .unwrap()
            .generation,
        1
    );
}
#[test]
fn cli_label_tree_preview_apply_roundtrip() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let f = Fixture::new();
    let s = f.store();
    let n = s.create("A", "Coffee").unwrap();
    let n = s
        .set_labels(n.id, n.revision, &paths(&["Work/Projects"]))
        .unwrap();
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_noteflow"))
            .arg("--data-dir")
            .arg(&f.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let r = run(&["label", "tree"], r#"{"limit":48}"#);
    assert!(r.status.success());
    let tree: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(tree["nodes"][0]["path"], "Work");
    let change = r#"{"source":"Work","destination":"Studio"}"#;
    let r = run(&["label", "preview"], change);
    assert!(r.status.success());
    let impact: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    let generation = impact["generation"].as_i64().unwrap().to_string();
    assert!(
        run(&["label", "apply", &generation], change)
            .status
            .success()
    );
    assert!(
        !run(&["label", "apply", &generation], change)
            .status
            .success()
    );
    let actual = s.get(n.id).unwrap().unwrap();
    assert_eq!(actual.labels, paths(&["Studio/Projects"]));
    assert_eq!(actual.body, n.body);
}

#[test]
fn global_label_change_invalidates_precheckpoint_editor_and_keeps_recovery_empty() {
    let f = Fixture::new();
    let a = f.store();
    let b = f.store();
    let n = a.create("A", "Body").unwrap();
    a.set_labels(n.id, n.revision, &paths(&["Work"])).unwrap();
    let stale_generation = b.draft().unwrap().generation;
    let change = label_change("Work", Some("Studio"));
    let impact = a.preview_label_change(&change).unwrap();
    let applied = a.apply_label_change(&change, impact.generation).unwrap();
    assert_eq!(applied.draft_generation, stale_generation + 1);
    let d = text_draft("New", "Memory only", None);
    assert!(b.checkpoint(stale_generation, &d).is_err());
    assert!(b.commit_draft(stale_generation, &d, false).is_err());
    assert!(b.draft().unwrap().draft.is_none());
    assert!(a.checkpoint(applied.draft_generation, &d).is_ok());
}
#[test]
fn tree_reaches_beyond_legacy_catalog_limit() {
    use noteflow::LabelTreeRequest;
    let f = Fixture::new();
    let s = f.store();
    let n = s.create("Synthetic", "Body").unwrap();
    // The tree's root has 205 branches assigned to distinct synthetic notes.
    let mut c = rusqlite::Connection::open(f.0.join("noteflow.db")).unwrap();
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
        .unwrap();
    let tx = c.transaction().unwrap();
    for i in 0..205_i64 {
        let id = n.id + i;
        if i > 0 {
            tx.execute(
                "INSERT INTO notes(id,title,body) VALUES(?1,'Synthetic','Body')",
                [id],
            )
            .unwrap();
        }
        tx.execute(
            "INSERT INTO labels(path) VALUES(?1)",
            [format!("Branch {i:03}/Child")],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO note_labels SELECT ?1,id FROM labels WHERE path=?2",
            rusqlite::params![id, format!("Branch {i:03}/Child")],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    drop(c);
    assert_eq!(s.labels().unwrap().len(), 200);
    let mut r = LabelTreeRequest {
        parent: None,
        after: None,
        limit: 48,
    };
    let mut paths = Vec::new();
    loop {
        let result = s.label_tree(&r).unwrap();
        paths.extend(result.nodes.into_iter().map(|n| {
            assert!(n.has_children);
            assert_eq!(n.note_count, 1);
            n.path
        }));
        if result.next.is_none() {
            break;
        }
        r.after = result.next;
        assert!(paths.len() <= 205);
    }
    assert_eq!(
        paths,
        (0..205)
            .map(|i| format!("Branch {i:03}"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn cli_capture_commits_explicit_text_and_preserves_recovery_draft() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let f = Fixture::new();
    let s = f.store();
    let draft = text_draft("Existing recovery", "Unfinished", None);
    let checkpoint = s.checkpoint(0, &draft).unwrap();
    let run = |args: &[&str], input: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_noteflow"))
            .arg("--data-dir")
            .arg(&f.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Invalid or oversized input can cause the child to close stdin early.
        let _ = child.stdin.take().unwrap().write_all(input);
        child.wait_with_output().unwrap()
    };
    let r = run(&["capture"], "Captured <literal>\nsecond line".as_bytes());
    assert!(r.status.success());
    let n: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(n["title"], "");
    assert_eq!(n["body"], "Captured <literal>\nsecond line");
    let r = run(&["capture", "Local idea"], "A thought".as_bytes());
    assert!(r.status.success());
    let n: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(n["title"], "Local idea");
    assert_eq!(n["kind"], "text");
    assert!(!run(&["capture"], b"   ").status.success());
    assert!(!run(&["capture"], b"Invalid\0text").status.success());
    assert!(!run(&["capture"], &[0xff, 0xfe]).status.success());
    assert!(
        !run(&["capture"], &vec![b'x'; noteflow::MAX_BODY + 1])
            .status
            .success()
    );
    assert_eq!(s.list("active").unwrap().len(), 2);
    assert_eq!(s.draft().unwrap(), checkpoint);
    assert_eq!(s.search("thought").unwrap()[0].title, "Local idea");
}
