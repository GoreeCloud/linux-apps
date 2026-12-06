#![forbid(unsafe_code)]
use noteflow::{MAX_BODY, Result, Store, default_directory};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;
const HELP: &str = "noteflow [--data-dir ABSOLUTE_PATH] COMMAND\n  note create TITLE  (body from stdin)\n  note edit ID REVISION TITLE (body from stdin)\n  note show ID\n  note list [active|archive|trash]\n  note pin|unpin|archive|unarchive|trash|restore ID REVISION\n  search PHRASE\n  database check\n  --version\nAll data local; output JSON; no permanent deletion. List/search bounded to 200 results.";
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
        body: String,
    },
    Edit {
        id: i64,
        revision: i64,
        title: String,
        body: String,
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
        Request::List { view } => output(&store.summaries(&view)?),
        Request::Search { query } => output(&store.search_summaries(&query)?),
        Request::Show { id } => output(&store.get(id)?.ok_or("note not found")?),
        Request::Create { title, body } => output(&store.create(&title, &body)?),
        Request::Edit {
            id,
            revision,
            title,
            body,
        } => output(&store.update(id, revision, &title, &body)?),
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
        ["note", "create", _]
        | ["note", "edit", _, _, _]
        | ["note", "show", _]
        | ["note", "list"]
        | ["note", "list", "active" | "archive" | "trash"]
        | [
            "note",
            "pin" | "unpin" | "archive" | "unarchive" | "trash" | "restore",
            _,
            _,
        ]
        | ["search", _]
        | ["database", "check"] => {}
        _ => return Err("invalid command; use --help".into()),
    }
    let s = Store::open(&match dir {
        Some(d) => d,
        None => default_directory()?,
    })?;
    match a.as_slice() {
        ["note", "create", title] => output(&s.create(title, &body()?)?),
        ["note", "edit", id, rev, title] => {
            output(&s.update(number(id)?, number(rev)?, title, &body()?)?)
        }
        ["note", "show", id] => output(&s.get(number(id)?)?.ok_or("note not found")?),
        ["note", "list"] => output(&s.list("active")?),
        ["note", "list", view] => output(&s.list(view)?),
        ["note", action, id, rev] => output(&s.state(number(id)?, number(rev)?, action)?),
        ["search", q] => output(&s.search(q)?),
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
