//! A taf's result in its chat (tafs cloud's `docs/api.md`, "A run's result"): what a run no
//! person's chat, agent or door started (an app's event, its timetable, Run now) found, as a card
//! in the taf's chat, never a notification. tafs cloud serves one item per run in
//! `GET /v1/tafs/{id}/conversation`'s `results`, replaced in place by its id as the run goes on.
//!
//! Every word in it may be a stranger's (an email's sender): it's drawn as plain text, with no
//! link made clickable, no image or file it names loaded and no markup drawn, and nothing acts on
//! it. The result is checked again here as tafs cloud checks it (`result.ts`, `checkedResult`):
//! its kind, its caps, and plain text only; the pinned `vectors/taf-result.json` holds the cases.
//! A kind this app doesn't know is drawn by its title and `spoken.short` alone.

use chrono::{DateTime, Utc};
use icu::properties::props::GeneralCategory;
use icu::properties::CodePointMapData;
use serde_json::{json, Map, Value};

use crate::coach::{date, object, text, text_if, Read};
use crate::words::{WordBook, WordsError};

/// What a card holds: past these, kiff/agents keeps the body as a file (`CARD`).
pub const CARD_ITEMS: usize = 50;
pub const CARD_ROWS: usize = 20;
pub const CARD_TEXT: usize = 20_000;

/// How long a chat waits before reading its thread again for a result still to come, by how long
/// its results have been `quiet` (unchanged), as Windows' `ChatFollow` (tafs's `docs/scale.md`,
/// finding 4): every 2 s for the first minute after a change, then every 15 s, then every minute
/// after 10 minutes; none after 30 minutes, until the person comes back to the chat. Each wait is
/// jittered (`follow::jitter`) so computers don't read in step.
pub fn result_wait(quiet: std::time::Duration) -> Option<std::time::Duration> {
    use std::time::Duration;
    const MINUTE: u64 = 60;
    if quiet >= Duration::from_secs(30 * MINUTE) {
        None
    } else if quiet < Duration::from_secs(MINUTE) {
        Some(Duration::from_secs(2))
    } else if quiet < Duration::from_secs(10 * MINUTE) {
        Some(Duration::from_secs(15))
    } else {
        Some(Duration::from_secs(MINUTE))
    }
}

/// The most one result carries, as kiff/agents' result tool and tafs cloud check it
/// (`RESULT_MAX`).
const TITLE: usize = 80;
const SHORT: usize = 280;
const MORE: usize = 1_200;
const FIELDS: usize = 20;
const FIELD_LABEL: usize = 60;
const FIELD_VALUE: usize = 1_000;
const ITEM: usize = 2_000;
const COLUMNS: usize = 30;
const COLUMN: usize = 60;
const CELL: usize = 2_000;

/// The kind a result was written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Summary,
    List,
    Table,
}

impl Kind {
    fn of(s: &str) -> Option<Kind> {
        match s {
            "summary" => Some(Kind::Summary),
            "list" => Some(Kind::List),
            "table" => Some(Kind::Table),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Summary => "summary",
            Kind::List => "list",
            Kind::Table => "table",
        }
    }
}

/// What the voice says: `short` first, then `more` if the person wants more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spoken {
    pub short: String,
    pub more: Option<String>,
}

/// A long result's file, in Files for everyone on the account (`GET /v1/files/{id}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultFile {
    pub id: String,
    pub name: String,
    /// Its media type: CSV, plain text, Markdown or JSON.
    pub media: String,
    pub size: u64,
}

/// A result's body, by its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// Its text, then its fields (label, value).
    Summary {
        text: Option<String>,
        fields: Vec<(String, String)>,
    },
    /// Its items, numbered by the app.
    List(Vec<String>),
    /// Its columns and rows, one cell per column.
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    /// Past what a card holds: the file kiff/agents made from the body written as `of`.
    File { of: Kind, file: ResultFile },
    /// A kind this app doesn't know: its title and `spoken.short` alone.
    Other,
}

/// A run's result (`TafResult`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TafResult {
    pub title: String,
    pub spoken: Spoken,
    pub body: Body,
}

/// Where a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Working,
    /// Waiting on an app's event (`waits_on: "app"`), else on the person, as Needs you says.
    Waiting {
        on_app: bool,
    },
    Done,
    /// Failed, stopped or cut short.
    Stopped,
}

/// One run's item in the taf's chat (`ThreadResult`), keyed by `id` and replaced in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    /// `result.<run>`.
    pub id: String,
    /// When the run started.
    pub at: DateTime<Utc>,
    pub session: String,
    pub run: String,
    /// Where the run came from, in tafs cloud's words ("By Outlook · new email").
    pub from: String,
    pub state: State,
    pub result: Option<TafResult>,
    /// A done run's plain answer when it kept no result, at most 20,000 characters.
    pub answer: Option<String>,
    /// The answer was longer.
    pub answer_cut: bool,
}

/// Whether a character stays in plain text: line breaks, tabs and the zero-width non-joiner and
/// joiner do; every other control or format character, and U+FFFD, don't (`plain.ts`).
fn kept(c: char) -> bool {
    if matches!(c, '\n' | '\t' | '\u{200C}' | '\u{200D}') {
        return true;
    }
    if c == '\u{FFFD}' {
        return false;
    }
    !matches!(
        CodePointMapData::<GeneralCategory>::new().get(c),
        GeneralCategory::Control | GeneralCategory::Format
    )
}

/// Text as plain text: every control, format or direction character taken out but line breaks,
/// tabs and the joiners, then trimmed (`plain`).
pub fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| kept(*c))
        .collect::<String>()
        .trim()
        .to_string()
}

/// Plain text on one line, its spaces each one (`line`).
pub fn line(s: &str) -> String {
    plain(s).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn words(o: &Map<String, Value>, key: &str) -> String {
    o.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A file's id as tafs cloud makes one.
fn file_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

const FILE_TYPES: [&str; 4] = [
    "text/csv",
    "text/plain",
    "text/markdown",
    "application/json",
];

impl TafResult {
    /// A result as tafs cloud serves it, checked again as tafs cloud checks it (`checkedResult`):
    /// its kind known, each word within its cap and plain text, its body the kind's (or, for a
    /// file, the file alone). Anything else is none, and the run's plain answer stands. A kind
    /// this app doesn't know, with a title and a `spoken.short` that check, is `Other`.
    pub fn read(v: &Value) -> Option<TafResult> {
        let r = v.as_object()?;
        let title = line(&words(r, "title"));
        let empty = Map::new();
        let sp = r.get("spoken").and_then(Value::as_object).unwrap_or(&empty);
        let short = line(&words(sp, "short"));
        let more = plain(&words(sp, "more"));
        if title.is_empty()
            || chars(&title) > TITLE
            || short.is_empty()
            || chars(&short) > SHORT
            || chars(&more) > MORE
        {
            return None;
        }
        let spoken = Spoken {
            short,
            more: (!more.is_empty()).then_some(more),
        };
        let kind = r.get("kind").and_then(Value::as_str);
        let body = match kind {
            Some("file") => file(r)?,
            Some(k) => match Kind::of(k) {
                Some(k) => body(k, r.get("body"))?,
                None => Body::Other,
            },
            None => return None,
        };
        Some(TafResult {
            title,
            spoken,
            body,
        })
    }

    /// As tafs cloud serves it: what the cases compare.
    pub fn json(&self) -> Value {
        let mut spoken = json!({ "short": self.spoken.short });
        if let Some(m) = &self.spoken.more {
            spoken["more"] = json!(m);
        }
        let mut out = json!({ "title": self.title, "spoken": spoken });
        match &self.body {
            Body::Summary { text, fields } => {
                out["kind"] = json!("summary");
                let mut b = json!({});
                if let Some(t) = text {
                    b["text"] = json!(t);
                }
                if !fields.is_empty() {
                    b["fields"] = fields
                        .iter()
                        .map(|(l, v)| json!({ "label": l, "value": v }))
                        .collect();
                }
                out["body"] = b;
            }
            Body::List(items) => {
                out["kind"] = json!("list");
                out["body"] = json!({ "items": items });
            }
            Body::Table { columns, rows } => {
                out["kind"] = json!("table");
                out["body"] = json!({ "columns": columns, "rows": rows });
            }
            Body::File { of, file } => {
                out["kind"] = json!("file");
                out["of"] = json!(of.name());
                out["file"] = json!({
                    "id": file.id, "name": file.name, "type": file.media, "size": file.size,
                });
            }
            Body::Other => {}
        }
        out
    }
}

fn file(r: &Map<String, Value>) -> Option<Body> {
    let of = Kind::of(r.get("of")?.as_str()?)?;
    let f = r.get("file")?.as_object()?;
    let id = words(f, "id");
    let name = line(&words(f, "name"));
    let media = words(f, "type");
    let size = f.get("size")?.as_f64()?;
    if !file_id(&id) || name.is_empty() || !FILE_TYPES.contains(&media.as_str()) || size < 0.0 {
        return None;
    }
    Some(Body::File {
        of,
        file: ResultFile {
            id,
            name,
            media,
            size: size as u64,
        },
    })
}

fn body(kind: Kind, v: Option<&Value>) -> Option<Body> {
    let empty = Map::new();
    let b = match v {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(b)) => b,
        Some(_) => return None,
    };
    let has = |k: &str| b.contains_key(k);
    let strings = |k: &str| -> Vec<Value> {
        b.get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let as_text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    match kind {
        Kind::Summary => {
            if has("items") || has("columns") || has("rows") {
                return None;
            }
            let text = plain(&words(b, "text"));
            let fields: Vec<(String, String)> = strings("fields")
                .iter()
                .map(|f| {
                    let o = f.as_object().unwrap_or(&empty);
                    (line(&words(o, "label")), line(&words(o, "value")))
                })
                .collect();
            if (text.is_empty() && fields.is_empty())
                || chars(&text) > CARD_TEXT
                || fields.len() > FIELDS
                || fields
                    .iter()
                    .any(|(l, v)| l.is_empty() || chars(l) > FIELD_LABEL || chars(v) > FIELD_VALUE)
            {
                return None;
            }
            Some(Body::Summary {
                text: (!text.is_empty()).then_some(text),
                fields,
            })
        }
        Kind::List => {
            if has("text") || has("fields") || has("columns") || has("rows") {
                return None;
            }
            let items: Vec<String> = strings("items")
                .iter()
                .map(|i| plain(&as_text(i)))
                .collect();
            if items.is_empty()
                || items.len() > CARD_ITEMS
                || items.iter().any(|i| i.is_empty() || chars(i) > ITEM)
                || items.iter().map(|i| chars(i)).sum::<usize>() > CARD_TEXT
            {
                return None;
            }
            Some(Body::List(items))
        }
        Kind::Table => {
            if has("text") || has("fields") || has("items") {
                return None;
            }
            let columns: Vec<String> = strings("columns")
                .iter()
                .map(|c| line(&as_text(c)))
                .collect();
            if columns.is_empty()
                || columns.len() > COLUMNS
                || columns.iter().any(|c| c.is_empty() || chars(c) > COLUMN)
            {
                return None;
            }
            let mut rows = Vec::new();
            for row in strings("rows") {
                let cells = row.as_array()?;
                if cells.len() != columns.len() {
                    return None;
                }
                let mut out = Vec::new();
                for c in cells {
                    let c = line(c.as_str()?);
                    if chars(&c) > CELL {
                        return None;
                    }
                    out.push(c);
                }
                rows.push(out);
            }
            let all: usize = columns.iter().map(|c| chars(c)).sum::<usize>()
                + rows.iter().flatten().map(|c| chars(c)).sum::<usize>();
            if rows.len() > CARD_ROWS || all > CARD_TEXT {
                return None;
            }
            Some(Body::Table { columns, rows })
        }
    }
}

impl RunResult {
    /// One item per run id, as the Mac and the iPhone keep them: a later item with an id already
    /// read replaces the earlier one in its place, so a run goes on in one card.
    pub fn unique(items: impl IntoIterator<Item = RunResult>) -> Vec<RunResult> {
        let mut at = std::collections::HashMap::new();
        let mut out: Vec<RunResult> = Vec::new();
        for item in items {
            match at.get(&item.id) {
                Some(&i) => out[i] = item,
                None => {
                    at.insert(item.id.clone(), out.len());
                    out.push(item);
                }
            }
        }
        out
    }

    /// One of the thread's `results`, leniently: one the app can't read is none, never the thread
    /// with it. A result that doesn't check is none, and the item stands with its answer.
    pub fn read(v: &Value) -> Option<RunResult> {
        Self::read_value(v).ok()
    }

    fn read_value(v: &Value) -> Read<RunResult> {
        let r = object(v)?;
        let id = text(r, "id")?;
        if !id.starts_with("result.") {
            return Err(());
        }
        let state = match text(r, "state")?.as_str() {
            "working" => State::Working,
            "waiting" => State::Waiting {
                on_app: r.get("waits_on").and_then(Value::as_str) == Some("app"),
            },
            "done" => State::Done,
            "stopped" => State::Stopped,
            _ => return Err(()),
        };
        let answer = text_if(r, "answer")?
            .map(|a| plain(&a))
            .filter(|a| !a.is_empty());
        // At most a card's characters, as tafs cloud cuts it, never inside one.
        let over = answer.as_ref().is_some_and(|a| chars(a) > CARD_TEXT);
        let answer = answer.map(|a| a.chars().take(CARD_TEXT).collect::<String>());
        Ok(RunResult {
            id,
            at: date(r, "at")?,
            session: text_if(r, "session")?.unwrap_or_default(),
            run: text_if(r, "run")?.unwrap_or_default(),
            from: line(&text_if(r, "from")?.unwrap_or_default()),
            state,
            result: r.get("result").and_then(TafResult::read),
            answer_cut: answer.is_some()
                && (over || r.get("answer_cut") == Some(&Value::Bool(true))),
            answer,
        })
    }
}

// MARK: What the card draws.

/// What a result's card shows under its head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardBody {
    /// Still going, waiting, or stopped with nothing kept: the app's or tafs cloud's line.
    Note(String),
    /// A summary's text, then its fields.
    Summary {
        text: Option<String>,
        fields: Vec<(String, String)>,
    },
    /// A list's items, numbered.
    List(Vec<String>),
    /// A table's columns in full, then its rows.
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    /// A long result: `spoken.short`, then the file to open ("Refunds, week 49.csv · 1.2 kB").
    File {
        short: String,
        file: ResultFile,
        line: String,
    },
    /// A kind this app doesn't know: `spoken.short`.
    Short(String),
    /// A done run's plain answer, with no result kept; `cut` when it was longer.
    Answer { text: String, cut: bool },
}

/// A result's card in the taf's chat (work#337's card).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultLines {
    /// `result.<run>`: the card is replaced in place by it.
    pub id: String,
    /// Where it came from and when: "By Outlook · new email · 17:02".
    pub from: String,
    /// The card's kind ("Summary", "List · 3 items", "Table · 2 rows"); none without a result, or for a
    /// kind this app doesn't know.
    pub head: Option<String>,
    pub title: Option<String>,
    pub body: CardBody,
    /// What a screen reader says for the card as a whole.
    pub label: String,
    /// What ▶ reads, in order ([`spoken`]), with ▶'s words: none without a result.
    pub read_aloud: Option<(Vec<String>, String)>,
    /// What "Want more?" reads, with its words: when the taf wrote more.
    pub more: Option<(String, String)>,
}

/// The card's lines, in the person's language. None for a done run with neither a result nor an
/// answer: nothing to show.
pub fn lines(w: &WordBook, r: &RunResult) -> Result<Option<ResultLines>, WordsError> {
    let time = crate::account_time::short_time(w.language(), &r.at);
    let from = if r.from.is_empty() {
        time
    } else {
        format!("{} · {time}", r.from)
    };
    let (head, title, body) = match (&r.result, r.state) {
        (Some(res), _) => {
            let (head, body) = match &res.body {
                Body::Summary { text, fields } => (
                    Some(w.line("result.kind.summary")?),
                    CardBody::Summary {
                        text: text.clone(),
                        fields: fields.clone(),
                    },
                ),
                Body::List(items) => (
                    Some(format!(
                        "{} · {}",
                        w.line("result.kind.list")?,
                        w.count("result.items", items.len() as i64, &[])?
                    )),
                    CardBody::List(items.clone()),
                ),
                Body::Table { columns, rows } => (
                    Some(format!(
                        "{} · {}",
                        w.line("result.kind.table")?,
                        w.count("result.rows", rows.len() as i64, &[])?
                    )),
                    CardBody::Table {
                        columns: columns.clone(),
                        rows: rows.clone(),
                    },
                ),
                Body::File { file, .. } => (
                    Some(w.line("result.kind.file")?),
                    CardBody::File {
                        short: res.spoken.short.clone(),
                        line: format!(
                            "{} · {}",
                            file.name,
                            crate::files::size(w.language(), file.size as i64)
                        ),
                        file: file.clone(),
                    },
                ),
                Body::Other => (None, CardBody::Short(res.spoken.short.clone())),
            };
            (head, Some(res.title.clone()), body)
        }
        (None, State::Working) => (None, None, CardBody::Note(w.line("result.reading")?)),
        (None, State::Waiting { on_app: true }) => {
            (None, None, CardBody::Note(w.line("taf.state.waiting")?))
        }
        (None, State::Waiting { on_app: false }) => {
            (None, None, CardBody::Note(w.line("chat.waiting_for_you")?))
        }
        (None, State::Stopped) => match &r.answer {
            Some(a) => (
                None,
                None,
                CardBody::Answer {
                    text: a.clone(),
                    cut: r.answer_cut,
                },
            ),
            None => (
                None,
                None,
                CardBody::Note(w.line("coach.stopped_part_way_before_finished")?),
            ),
        },
        (None, State::Done) => match &r.answer {
            Some(a) => (
                None,
                None,
                CardBody::Answer {
                    text: a.clone(),
                    cut: r.answer_cut,
                },
            ),
            None => return Ok(None),
        },
    };
    // Neither ▶ nor "Want more?" while the run is working, even with a result in: it may still change.
    let speaks = r.state != State::Working;
    let (read_aloud, more) = match r.result.as_ref().filter(|_| speaks) {
        Some(res) => (
            Some((spoken(w, res)?, w.line("result.read_aloud")?)),
            match self::more(res) {
                Some(m) => Some((m.to_string(), w.line("result.want_more")?)),
                None => None,
            },
        ),
        None => (None, None),
    };
    let label = [Some(from.clone()), head.clone(), title.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    Ok(Some(ResultLines {
        id: r.id.clone(),
        from,
        head,
        title,
        body,
        label,
        read_aloud,
        more,
    }))
}

// MARK: What ▶ reads.

/// What ▶ reads for a result, in order, as the voice does (work#337): `spoken.short`; then a
/// list's items one by one; never a table cell by cell; for a file, that it's in the chat as a
/// file, never the file. Then `spoken.more`, only if the person asks for more ([`more`]). The
/// words are read as plain text and acted on by nothing.
pub fn spoken(w: &WordBook, r: &TafResult) -> Result<Vec<String>, WordsError> {
    let mut out = vec![r.spoken.short.clone()];
    match &r.body {
        Body::List(items) => out.extend(items.iter().cloned()),
        Body::File { .. } => out.push(w.line("result.in_chat_as_file")?),
        _ => {}
    }
    Ok(out)
}

/// What "Want more?" reads: `spoken.more`, when the taf wrote one.
pub fn more(r: &TafResult) -> Option<&str> {
    r.spoken.more.as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_to_come_is_read_less_often_the_longer_nothing_changes_then_not_at_all() {
        use std::time::Duration;
        let min = |m: u64| Duration::from_secs(60 * m);
        assert_eq!(result_wait(Duration::ZERO), Some(Duration::from_secs(2)));
        assert_eq!(
            result_wait(Duration::from_secs(59)),
            Some(Duration::from_secs(2))
        );
        assert_eq!(result_wait(min(1)), Some(Duration::from_secs(15)));
        assert_eq!(result_wait(min(10)), Some(min(1)));
        assert_eq!(result_wait(min(29)), Some(min(1)));
        assert_eq!(result_wait(min(30)), None);
    }

    fn cases() -> Vec<Value> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../shared/vectors/taf-result.json"
        );
        let v: Value =
            serde_json::from_slice(&std::fs::read(path).expect("the pinned vector")).expect("JSON");
        v["cases"].as_array().expect("cases").clone()
    }

    /// Every case at the pin: what kiff/agents kept, checked here, is what tafs cloud serves; one
    /// it serves nothing for is none here too, but a kind this app doesn't know, drawn by its
    /// title and `spoken.short`.
    #[test]
    fn every_result_case_at_the_pin_reads_as_tafs_cloud_serves_it() {
        let cases = cases();
        assert!(cases.len() >= 9);
        for c in cases {
            let name = c["name"].as_str().unwrap_or_default();
            let kept = TafResult::read(&c["kept"]);
            match &c["served"] {
                Value::Null => match kept {
                    None => {}
                    Some(r) => assert_eq!(r.body, Body::Other, "{name}"),
                },
                served => {
                    let kept = kept.unwrap_or_else(|| panic!("{name}: kept doesn't read"));
                    assert_eq!(&kept.json(), served, "{name}");
                    let read = TafResult::read(served).expect("served reads");
                    assert_eq!(read, kept, "{name}");
                }
            }
        }
    }

    #[test]
    fn a_strangers_words_stay_plain_text_with_their_joiners() {
        assert_eq!(plain("a\u{202E}b\u{200B}c\u{7}"), "abc");
        assert_eq!(plain(" x\ny\tz "), "x\ny\tz");
        assert_eq!(plain("می\u{200C}خواهم"), "می\u{200C}خواهم");
        assert_eq!(plain("👩\u{200D}💻"), "👩\u{200D}💻");
        assert_eq!(plain("a\u{FFFD}b"), "ab");
        assert_eq!(line(" a \n b\tc "), "a b c");
    }

    #[test]
    fn a_table_row_short_of_a_cell_or_a_file_of_another_type_is_no_result() {
        let t = json!({"kind": "table", "title": "t", "spoken": {"short": "s"},
            "body": {"columns": ["a", "b"], "rows": [["1"]]}});
        assert_eq!(TafResult::read(&t), None);
        let f = json!({"kind": "file", "of": "table", "title": "t", "spoken": {"short": "s"},
            "file": {"id": "fil_1", "name": "x.html", "type": "text/html", "size": 1}});
        assert_eq!(TafResult::read(&f), None);
        let mixed = json!({"kind": "list", "title": "t", "spoken": {"short": "s"},
            "body": {"items": ["a"], "text": "b"}});
        assert_eq!(TafResult::read(&mixed), None);
    }

    fn item(state: &str, extra: Value) -> Value {
        let mut v = json!({"id": "result.run_1", "at": "2026-12-05T16:02:00Z", "session": "s1",
            "run": "run_1", "from": "By Outlook · new email", "state": state});
        for (k, x) in extra.as_object().expect("object") {
            v[k] = x.clone();
        }
        v
    }

    #[test]
    fn an_item_reads_leniently_and_a_result_that_doesnt_check_leaves_its_answer() {
        let done = RunResult::read(&item(
            "done",
            json!({"result": {"kind": "summary", "title": "", "spoken": {"short": "s"},
                "body": {"text": "x"}}, "answer": "Plain\u{202E} answer", "answer_cut": true}),
        ))
        .expect("reads");
        assert_eq!(done.result, None);
        assert_eq!(done.answer.as_deref(), Some("Plain answer"));
        assert!(done.answer_cut);
        assert_eq!(
            RunResult::read(&item("waiting", json!({"waits_on": "app"})))
                .expect("reads")
                .state,
            State::Waiting { on_app: true }
        );
        assert_eq!(RunResult::read(&item("someday", json!({}))), None);
        let long = RunResult::read(&item("done", json!({"answer": "a".repeat(CARD_TEXT + 5)})))
            .expect("reads");
        assert_eq!(long.answer.map(|a| a.chars().count()), Some(CARD_TEXT));
        assert!(long.answer_cut);
        assert_eq!(
            RunResult::read(&json!({"id": "x", "at": "2026-12-05T16:02:00Z", "state": "done"})),
            None
        );
    }

    #[test]
    fn the_card_says_its_kind_and_count_and_a_working_run_is_being_read() {
        let w = WordBook::load(&WordBook::default_root(), "en").expect("words");
        let list = RunResult::read(&item(
            "done",
            json!({"result": {"kind": "list", "title": "This afternoon's mail",
                "spoken": {"short": "Three emails."}, "body": {"items": ["a", "b", "c"]}}}),
        ))
        .expect("reads");
        let l = lines(&w, &list).expect("words").expect("a card");
        assert_eq!(l.head.as_deref(), Some("List · 3 items"));
        assert_eq!(l.title.as_deref(), Some("This afternoon's mail"));
        assert!(l.from.starts_with("By Outlook · new email · "));
        assert_eq!(
            l.body,
            CardBody::List(vec!["a".into(), "b".into(), "c".into()])
        );
        let table = RunResult::read(&item(
            "done",
            json!({"result": {"kind": "table", "title": "t", "spoken": {"short": "s"},
                "body": {"columns": ["a"], "rows": [["1"], ["2"]]}}}),
        ))
        .expect("reads");
        assert_eq!(
            lines(&w, &table)
                .expect("words")
                .expect("a card")
                .head
                .as_deref(),
            Some("Table · 2 rows")
        );
        let working = RunResult::read(&item("working", json!({}))).expect("reads");
        let l = lines(&w, &working).expect("words").expect("a card");
        assert_eq!(l.body, CardBody::Note("Reading it…".into()));
        assert_eq!(l.head, None);
        let other = RunResult::read(&item(
            "done",
            json!({"result": {"kind": "chart", "title": "Sales", "spoken": {"short": "Up 4%."}}}),
        ))
        .expect("reads");
        let l = lines(&w, &other).expect("words").expect("a card");
        assert_eq!((l.head, l.title.as_deref()), (None, Some("Sales")));
        assert_eq!(l.body, CardBody::Short("Up 4%.".into()));
        let nothing = RunResult::read(&item("done", json!({}))).expect("reads");
        assert_eq!(lines(&w, &nothing).expect("words"), None);
    }

    #[test]
    fn a_chat_reads_again_while_a_runs_result_is_to_come() {
        let mut c = crate::taf_chat::TafChat::new("taf_1");
        assert!(!c.result_to_come());
        c.thread
            .results
            .push(RunResult::read(&item("waiting", json!({}))).expect("reads"));
        assert!(c.result_to_come());
        c.thread.results[0].state = State::Done;
        assert!(!c.result_to_come());
    }

    /// Attack: a taf's question, or its card that asks whether to go on, is answered on the phone, and the open chat on the
    /// computer keeps its buttons, since it had stopped looking two minutes after its person wrote.
    #[test]
    fn a_chat_reads_again_while_the_taf_asked_something() {
        use crate::follow::{CHAT_WINDOW, COACH_CARD_WINDOW};
        let at = chrono::Utc::now();
        let new = || crate::taf_chat::TafChat::new("taf_1");
        let mut asked = new();
        asked.thread.questions.push(crate::taf_chat::TafQuestion {
            id: "q1".into(),
            at,
            session: "s1".into(),
            run: None,
            title: String::new(),
            text: "Which list?".into(),
            options: vec![],
            answered: None,
        });
        let mut reading = new();
        reading.thread.loop_cards.push(crate::taf_chat::LoopCard {
            id: "tafs-loop-1".into(),
            at,
            session: "s1".into(),
            title: String::new(),
            text: "Still reading".into(),
            options: vec![],
            answered: None,
        });
        for mut c in [asked, reading] {
            assert!(c.result_to_come());
            assert_eq!(c.followed_for(), COACH_CARD_WINDOW);
            let before = c.results_signature();
            // Answered, on whichever device: that's a change, and nothing more is read for it.
            for q in &mut c.thread.questions {
                q.answered = Some("The short one".into());
            }
            for l in &mut c.thread.loop_cards {
                l.answered = Some(String::new());
            }
            assert_ne!(c.results_signature(), before);
            assert!(!c.result_to_come());
            assert_eq!(c.followed_for(), CHAT_WINDOW);
        }
    }

    #[test]
    fn read_aloud_says_the_short_line_then_a_lists_items_and_never_a_file_or_a_cell() {
        let w = WordBook::load(&WordBook::default_root(), "en").expect("words");
        let read = |v: Value| TafResult::read(&v).expect("reads");
        let list = read(
            json!({"kind": "list", "title": "t", "spoken": {"short": "Three emails.", "more": "All answered."},
            "body": {"items": ["Acme", "Lopez", "News"]}}),
        );
        assert_eq!(
            spoken(&w, &list).expect("words"),
            ["Three emails.", "Acme", "Lopez", "News"]
        );
        assert_eq!(more(&list), Some("All answered."));
        let table = read(
            json!({"kind": "table", "title": "t", "spoken": {"short": "2 refunds."},
            "body": {"columns": ["a"], "rows": [["1"], ["2"]]}}),
        );
        assert_eq!(spoken(&w, &table).expect("words"), ["2 refunds."]);
        assert_eq!(more(&table), None);
        let file = read(
            json!({"kind": "file", "of": "table", "title": "t", "spoken": {"short": "21 refunds."},
            "file": {"id": "fil_1", "name": "x.csv", "type": "text/csv", "size": 9}}),
        );
        assert_eq!(
            spoken(&w, &file).expect("words"),
            ["21 refunds.", "It's in the taf's chat as a file."]
        );
    }

    #[test]
    fn nothing_is_read_aloud_while_the_run_is_working() {
        let w = WordBook::load(&WordBook::default_root(), "en").expect("words");
        let result = json!({"result": {"kind": "list", "title": "t",
            "spoken": {"short": "Two emails.", "more": "Both answered."}, "body": {"items": ["a", "b"]}}});
        let working = RunResult::read(&item("working", result.clone())).expect("reads");
        let l = lines(&w, &working).expect("words").expect("a card");
        assert_eq!(l.body, CardBody::List(vec!["a".into(), "b".into()]));
        assert_eq!((l.read_aloud, l.more), (None, None));
        for state in ["waiting", "done", "stopped"] {
            let r = RunResult::read(&item(state, result.clone())).expect("reads");
            let l = lines(&w, &r).expect("words").expect("a card");
            assert!(l.read_aloud.is_some(), "{state}");
            assert!(l.more.is_some(), "{state}");
        }
    }

    #[test]
    fn a_repeated_run_id_gives_one_card_in_its_first_place() {
        let first = RunResult::read(&item("working", json!({}))).expect("reads");
        let other = RunResult::read(&item(
            "done",
            json!({"id": "result.run_2", "answer": "Other"}),
        ))
        .expect("reads");
        let later = RunResult::read(&item("done", json!({"answer": "Later"}))).expect("reads");
        let kept = RunResult::unique([first, other, later]);
        let ids: Vec<&str> = kept.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["result.run_1", "result.run_2"]);
        assert_eq!(kept[0].state, State::Done);
        assert_eq!(kept[0].answer.as_deref(), Some("Later"));
    }

    #[test]
    fn a_long_result_shows_its_short_line_and_its_file() {
        let w = WordBook::load(&WordBook::default_root(), "en").expect("words");
        let r = RunResult::read(&item(
            "done",
            json!({"result": {"kind": "file", "of": "table", "title": "Refunds, week 49",
                "spoken": {"short": "21 refunds this week."},
                "file": {"id": "fil_1", "name": "Refunds, week 49.csv", "type": "text/csv", "size": 1204}}}),
        ))
        .expect("reads");
        let l = lines(&w, &r).expect("words").expect("a card");
        assert_eq!(l.head.as_deref(), Some("File"));
        match l.body {
            CardBody::File { short, file, line } => {
                assert_eq!(short, "21 refunds this week.");
                assert_eq!(file.id, "fil_1");
                assert!(line.starts_with("Refunds, week 49.csv · "), "{line}");
            }
            b => panic!("{b:?}"),
        }
    }
}
