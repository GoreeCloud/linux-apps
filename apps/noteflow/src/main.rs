#![forbid(unsafe_code)]
use noteflow::{
    ChecklistItem, Content, Draft, MAX_BODY, NoteColor, NoteFilter, NoteKind, PageRequest, Result,
    Store, default_directory,
};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;
const HELP: &str = "noteflow [--data-dir ABSOLUTE_PATH] COMMAND\n  capture [TITLE] (plain text from stdin; explicit commit)\n  note create TITLE  (body from stdin)\n  note edit ID REVISION TITLE (body from stdin)\n  note show ID\n  note list [active|archive|trash]\n  note pin|unpin|archive|unarchive|trash|restore ID REVISION\n  note color ID REVISION neutral|iris|lagoon|ember|moss\n  checklist create TITLE (JSON items from stdin)\n  checklist edit ID REVISION TITLE (JSON items from stdin)\n  search PHRASE\n  label list\n  label set ID REVISION (JSON array of label paths from stdin)\n  label tree (JSON parent/after/limit from stdin)\n  label preview (JSON source/destination from stdin)\n  label apply GENERATION (same JSON from stdin; null destination removes associations)\n  filter (JSON view/query/label/kind/color from stdin)\n  page (JSON filter/after/limit from stdin; bounded previews)\n  collection list\n  collection show ID\n  collection create NAME (filter JSON from stdin)\n  collection update ID REVISION NAME (filter JSON from stdin)\n  collection remove ID REVISION (definition only)\n  collection page ID (JSON after/limit from stdin)\n  draft show (inspect local editor recovery)\n  database check\n  --version\nAll data local; output JSON; no permanent deletion. List/search bounded to 200 results.";
fn output<T: Serialize>(value: &T) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}
fn body() -> Result<String> {
    let mut s = String::new();
    io::stdin()
        .take((MAX_BODY + 1) as u64)
        .read_to_string(&mut s)?;
    if s.len() > MAX_BODY {
        return Err("body exceeds byte limit".into());
    }
    Ok(s)
}
fn checklist_content(title: &str) -> Result<Content> {
    let items = serde_json::from_str::<Vec<ChecklistItem>>(&body()?)
        .map_err(|_| "invalid checklist JSON")?;
    Ok(Content {
        title: title.into(),
        kind: NoteKind::Checklist,
        items,
        ..Content::default()
    })
}
fn number(s: &str) -> Result<i64> {
    let n = s.parse::<i64>()?;
    if n <= 0 {
        return Err("ID and revision must be positive".into());
    }
    Ok(n)
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    LabelTree {
        request: noteflow::LabelTreeRequest,
    },
    LabelPreview {
        change: noteflow::LabelChange,
    },
    LabelApply {
        change: noteflow::LabelChange,
        generation: i64,
    },
    Collections,
    CollectionCreate {
        name: String,
        filter: NoteFilter,
    },
    CollectionUpdate {
        id: i64,
        revision: i64,
        name: String,
        filter: NoteFilter,
    },
    CollectionRemove {
        id: i64,
        revision: i64,
    },
    Page {
        request: PageRequest,
    },
    Filter {
        filter: NoteFilter,
    },
    Labels,
    SetLabels {
        id: i64,
        revision: i64,
        labels: Vec<String>,
    },
    DraftLoad,
    DraftCheckpoint {
        generation: i64,
        draft: Draft,
    },
    DraftDiscard {
        generation: i64,
    },
    DraftCommit {
        generation: i64,
        draft: Draft,
        #[serde(default)]
        as_copy: bool,
    },
    List {
        view: String,
    },
    Search {
        query: String,
    },
    Show {
        id: i64,
    },
    Create {
        title: String,
        #[serde(default)]
        body: String,
        #[serde(default)]
        kind: NoteKind,
        #[serde(default)]
        items: Vec<ChecklistItem>,
        #[serde(default)]
        color: Option<NoteColor>,
        #[serde(default)]
        labels: Option<Vec<String>>,
    },
    Edit {
        id: i64,
        revision: i64,
        title: String,
        #[serde(default)]
        body: String,
        #[serde(default)]
        kind: NoteKind,
        #[serde(default)]
        items: Vec<ChecklistItem>,
        #[serde(default)]
        color: Option<NoteColor>,
        #[serde(default)]
        labels: Option<Vec<String>>,
    },
    State {
        id: i64,
        revision: i64,
        operation: String,
    },
}
fn ui_request(dir: std::path::PathBuf) -> Result<()> {
    let mut bytes = Vec::new();
    const MAX_REQUEST: u64 = 7_000_000;
    io::stdin().take(MAX_REQUEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_REQUEST {
        return Err("request too large".into());
    }
    let request: Request = serde_json::from_slice(&bytes).map_err(|_| "invalid local request")?;
    let store = Store::open(&dir)?;
    match request {
        Request::LabelTree { request } => output(&store.label_tree(&request)?),
        Request::LabelPreview { change } => output(&store.preview_label_change(&change)?),
        Request::LabelApply { change, generation } => {
            output(&store.apply_label_change(&change, generation)?)
        }
        Request::Collections => output(&store.saved_searches()?),
        Request::CollectionCreate { name, filter } => output(&store.save_search(&name, &filter)?),
        Request::CollectionUpdate {
            id,
            revision,
            name,
            filter,
        } => output(&store.update_search(id, revision, &name, &filter)?),
        Request::CollectionRemove { id, revision } => {
            store.remove_search(id, revision)?;
            output(&serde_json::json!({"removed":true}))
        }
        Request::Page { request } => {
            let page = store.page(&request)?;
            output(
                &serde_json::json!({"notes":page.notes,"next":page.next,"labels":store.labels()?,"collections":store.saved_searches()?}),
            )
        }
        Request::Filter { filter } => output(
            &serde_json::json!({"notes":store.filtered(&filter,true)?,"labels":store.labels()?}),
        ),
        Request::Labels => output(&store.labels()?),
        Request::SetLabels {
            id,
            revision,
            labels,
        } => output(&store.set_labels(id, revision, &labels)?),
        Request::DraftLoad => output(&store.draft()?),
        Request::DraftCheckpoint { generation, draft } => {
            output(&store.checkpoint(generation, &draft)?)
        }
        Request::DraftDiscard { generation } => output(&store.discard_draft(generation)?),
        Request::DraftCommit {
            generation,
            draft,
            as_copy,
        } => output(&store.commit_draft(generation, &draft, as_copy)?),
        Request::List { view } => output(&store.summaries(&view)?),
        Request::Search { query } => output(&store.search_summaries(&query)?),
        Request::Show { id } => output(&store.get(id)?.ok_or("note not found")?),
        Request::Create {
            title,
            body,
            kind,
            items,
            color,
            labels,
        } => output(&store.create_content(&Content {
            title,
            body,
            kind,
            items,
            color,
            labels,
        })?),
        Request::Edit {
            id,
            revision,
            title,
            body,
            kind,
            items,
            color,
            labels,
        } => output(&store.update_content(
            id,
            revision,
            &Content {
                title,
                body,
                kind,
                items,
                color,
                labels,
            },
        )?),
        Request::State {
            id,
            revision,
            operation,
        } => output(&store.state(id, revision, &operation)?),
    }
}
fn run() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let dir = if args.first().map(String::as_str) == Some("--data-dir") {
        if args.len() < 2 {
            return Err("missing data directory".into());
        }
        let d = PathBuf::from(&args[1]);
        args.drain(..2);
        Some(d)
    } else {
        None
    };
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    if a.as_slice() == ["ui-request"] {
        return ui_request(match dir {
            Some(d) => d,
            None => default_directory()?,
        });
    }
    match a.as_slice() {
        [] | ["--help"] => {
            println!("{HELP}");
            return Ok(());
        }
        ["--version"] => {
            println!("noteflow {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        ["capture"]
        | ["capture", _]
        | ["note", "create", _]
        | ["note", "edit", _, _, _]
        | ["note", "show", _]
        | ["note", "color", _, _, _]
        | ["checklist", "create", _]
        | ["checklist", "edit", _, _, _]
        | ["note", "list"]
        | ["note", "list", "active" | "archive" | "trash"]
        | [
            "note",
            "pin" | "unpin" | "archive" | "unarchive" | "trash" | "restore",
            _,
            _,
        ]
        | ["search", _]
        | ["label", "list"]
        | ["label", "tree" | "preview"]
        | ["label", "apply", _]
        | ["label", "set", _, _]
        | ["filter"]
        | ["page"]
        | ["collection", "list"]
        | ["collection", "show", _]
        | ["collection", "create", _]
        | ["collection", "update", _, _, _]
        | ["collection", "remove", _, _]
        | ["collection", "page", _]
        | ["draft", "show"]
        | ["database", "check"] => {}
        _ => return Err("invalid command; use --help".into()),
    }
    let s = Store::open(&match dir {
        Some(d) => d,
        None => default_directory()?,
    })?;
    match a.as_slice() {
        ["capture"] => output(&s.create("", &body()?)?),
        ["capture", title] => output(&s.create(title, &body()?)?),
        ["note", "create", title] => output(&s.create(title, &body()?)?),
        ["note", "edit", id, rev, title] => {
            output(&s.update(number(id)?, number(rev)?, title, &body()?)?)
        }
        ["note", "color", id, rev, color] => {
            output(&s.color(number(id)?, number(rev)?, &color.parse()?)?)
        }
        ["checklist", "create", title] => output(&s.create_content(&checklist_content(title)?)?),
        ["checklist", "edit", id, rev, title] => {
            output(&s.update_content(number(id)?, number(rev)?, &checklist_content(title)?)?)
        }
        ["note", "show", id] => output(&s.get(number(id)?)?.ok_or("note not found")?),
        ["note", "list"] => output(&s.list("active")?),
        ["note", "list", view] => output(&s.list(view)?),
        ["note", action, id, rev] => output(&s.state(number(id)?, number(rev)?, action)?),
        ["search", q] => output(&s.search(q)?),
        ["label", "list"] => output(&s.labels()?),
        ["label", "tree"] => {
            let r: noteflow::LabelTreeRequest =
                serde_json::from_str(&body()?).map_err(|_| "invalid tree request")?;
            output(&s.label_tree(&r)?)
        }
        ["label", "preview"] => {
            let r: noteflow::LabelChange =
                serde_json::from_str(&body()?).map_err(|_| "invalid label change")?;
            output(&s.preview_label_change(&r)?)
        }
        ["label", "apply", generation] => {
            let r: noteflow::LabelChange =
                serde_json::from_str(&body()?).map_err(|_| "invalid label change")?;
            let generation: i64 = generation
                .parse()
                .map_err(|_| "invalid catalog generation")?;
            output(&s.apply_label_change(&r, generation)?)
        }
        ["label", "set", id, revision] => {
            let labels: Vec<String> =
                serde_json::from_str(&body()?).map_err(|_| "invalid label JSON")?;
            output(&s.set_labels(number(id)?, number(revision)?, &labels)?)
        }
        ["collection", "list"] => output(&s.saved_searches()?),
        ["collection", "show", id] => output(&s.saved_search(number(id)?)?),
        ["collection", "create", name] => {
            let filter: NoteFilter =
                serde_json::from_str(&body()?).map_err(|_| "invalid filter JSON")?;
            output(&s.save_search(name, &filter)?)
        }
        ["collection", "update", id, revision, name] => {
            let filter: NoteFilter =
                serde_json::from_str(&body()?).map_err(|_| "invalid filter JSON")?;
            output(&s.update_search(number(id)?, number(revision)?, name, &filter)?)
        }
        ["collection", "remove", id, revision] => {
            s.remove_search(number(id)?, number(revision)?)?;
            output(&serde_json::json!({"removed":true}))
        }
        ["collection", "page", id] => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Window {
                #[serde(default)]
                after: Option<noteflow::PageCursor>,
                #[serde(default = "page_limit")]
                limit: i64,
            }
            fn page_limit() -> i64 {
                48
            }
            let w: Window =
                serde_json::from_str(&body()?).map_err(|_| "invalid collection page JSON")?;
            let record = s.saved_search(number(id)?)?;
            output(&s.page(&PageRequest {
                filter: record.filter,
                after: w.after,
                limit: w.limit,
            })?)
        }
        ["page"] => {
            let request: PageRequest =
                serde_json::from_str(&body()?).map_err(|_| "invalid page JSON")?;
            output(&s.page(&request)?)
        }
        ["filter"] => {
            let filter: NoteFilter =
                serde_json::from_str(&body()?).map_err(|_| "invalid filter JSON")?;
            output(&s.filtered(&filter, false)?)
        }
        ["draft", "show"] => output(&s.draft()?),
        ["database", "check"] => {
            s.check()?;
            output(&serde_json::json!({"status":"ok"}))
        }
        _ => Err("invalid command".into()),
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("noteflow: {e}");
        std::process::exit(1);
    }
}
