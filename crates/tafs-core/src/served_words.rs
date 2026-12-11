//! Words tafs cloud serves for one language (`GET /v1/app/words?lang=`: `{lang, version, lines}`),
//! laid over the built-in lines one key at a time. A served line is taken only when it has the
//! built-in line's shape: the same key, the same placeholders token for token, the same plural
//! forms, and nothing the built-in line doesn't have (a control, format or direction character,
//! markup, a link, an address or a phone number). Anything else keeps the built-in line for that
//! key alone, and a held key (`held.json`) is never taken, whatever is served. The built-in lines
//! are the floor.
//!
//! Between opens the pack is kept as sent in `words-<lang>.json` and laid over at the next open,
//! never while the app shows the words. A read sends the kept version back as `If-None-Match`; a
//! 304 keeps the file, and an answer that isn't a pack for the language asked keeps it too.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

/// Why a served line wasn't taken; `Taken` when it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Taken,
    NotInBuild,
    Held,
    WrongShape,
    Empty,
    WrongPlaceholders,
    WrongForms,
    NewControl,
    NewMarkup,
    NewAddress,
}

// The patterns are tafs's app/strings/served.py's, the reference every app's reader runs
// vectors/served-words.json against.

/// Anything in braces, `{name}` or `{name|form}`: the whole token, modifier included, is what's
/// compared.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[^{}]*\}").unwrap());
/// A markdown link, a tag (opening, closing or unclosed, a comment or doctype included), or an
/// entity.
static MARKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\[[^\]]*\]\([^)]*\)|<\s*/?\s*[A-Za-z!][^>]*>?|&(?:[A-Za-z][A-Za-z0-9]*|#[0-9]+|#[xX][0-9A-Fa-f]+);",
    )
    .unwrap()
});
/// A web address: a scheme's, or one starting `www.`.
static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:[A-Za-z][A-Za-z0-9+.-]*://|www\.)[^\s<>()\[\]]+").unwrap()
});
/// An e-mail address.
static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\s@<>()\[\]]+@[^\s@<>()\[\]]+\.[^\s@<>()\[\]]+").unwrap());
/// A bare domain, read once web and e-mail addresses are taken out. It looks behind and ahead, so
/// it's a `fancy_regex`, with the reference's backtracking.
static DOMAIN: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(
        r"(?<![\w@.-])(?:[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?\.)+[A-Za-z]{2,24}(?![\w@-])",
    )
    .unwrap()
});
/// A phone number: seven digits or more, with spaces, dots, dashes or brackets between.
static PHONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\+?\d(?:[\s().-]*\d){6,}").unwrap());
static DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d").unwrap());

/// The served line for `key` checked against the build's (`built`: the raw line, a string or a
/// count's forms; none when the build has no such key).
pub fn check(key: &str, served: &Value, built: Option<&Value>, held: &HeldList) -> Verdict {
    let Some(built) = built else {
        return Verdict::NotInBuild;
    };
    if held.holds(key) {
        return Verdict::Held;
    }
    match built {
        Value::String(text) => match served {
            Value::String(s) => compare(text, s),
            _ => Verdict::WrongShape,
        },
        Value::Object(forms) => {
            let Value::Object(served) = served else {
                return Verdict::WrongShape;
            };
            if served.values().any(|v| !v.is_string()) {
                return Verdict::WrongShape;
            }
            if served.keys().collect::<BTreeSet<_>>() != forms.keys().collect::<BTreeSet<_>>() {
                return Verdict::WrongForms;
            }
            for (form, text) in forms {
                let (Some(text), Some(s)) = (text.as_str(), served[form].as_str()) else {
                    return Verdict::WrongShape;
                };
                let v = compare(text, s);
                if v != Verdict::Taken {
                    return v;
                }
            }
            Verdict::Taken
        }
        _ => Verdict::WrongShape,
    }
}

fn compare(built: &str, served: &str) -> Verdict {
    // Blank, or only spaces and hidden characters: a label or a refusal is never served empty.
    if served.chars().all(|c| c.is_whitespace() || invisible(c)) {
        return Verdict::Empty;
    }
    if tokens(built) != tokens(served) {
        return Verdict::WrongPlaceholders;
    }
    let had: BTreeSet<char> = built.chars().filter(|c| invisible(*c)).collect();
    if served.chars().any(|c| invisible(c) && !had.contains(&c)) {
        return Verdict::NewControl;
    }
    let have = links(built);
    let added: Vec<String> = links(served)
        .into_iter()
        .filter(|l| !have.contains(l))
        .collect();
    if added.is_empty() {
        return Verdict::Taken;
    }
    if added.iter().any(|l| {
        MARKUP
            .find(l)
            .is_some_and(|m| m.start() == 0 && m.end() == l.len())
    }) {
        return Verdict::NewMarkup;
    }
    Verdict::NewAddress
}

/// A control, format (direction marks, zero widths) or line or paragraph separator character.
fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}')
        || matches!(c,
            '\u{00AD}' | '\u{0600}'..='\u{0605}' | '\u{061C}' | '\u{06DD}' | '\u{070F}' | '\u{0890}'..='\u{0891}'
            | '\u{08E2}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{110BD}' | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}' | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}')
}

fn tokens(text: &str) -> Vec<&str> {
    let mut t: Vec<&str> = TOKEN.find_iter(text).map(|m| m.as_str()).collect();
    t.sort_unstable();
    t
}

/// What in a line could take a person somewhere: its markup, web and e-mail addresses as written,
/// and, outside those, its domains in lower case and its phone numbers by their digits.
fn links(text: &str) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = MARKUP
        .find_iter(text)
        .map(|m| m.as_str().to_owned())
        .collect();
    found.extend(URL.find_iter(text).map(|m| m.as_str().to_owned()));
    found.extend(EMAIL.find_iter(text).map(|m| m.as_str().to_owned()));
    let bare = EMAIL
        .replace_all(&URL.replace_all(text, " "), " ")
        .into_owned();
    // A failed match (the backtracking limit) can't happen with this pattern; were it to, the
    // domain is taken as found, so the line is refused.
    for m in DOMAIN.find_iter(&bare) {
        found.insert(m.map_or_else(|_| "\u{0}".to_owned(), |m| m.as_str().to_lowercase()));
    }
    for m in PHONE.find_iter(&bare) {
        let digits: String = DIGIT.find_iter(m.as_str()).map(|d| d.as_str()).collect();
        found.insert(format!("tel:{digits}"));
    }
    found
}

/// A `held.json` (`{files, prefixes, keys}`): a key is held when its feature (the part before the
/// first dot) is in `files`, it starts with one of `prefixes`, or it is in `keys`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeldList {
    pub files: BTreeSet<String>,
    pub prefixes: Vec<String>,
    pub keys: BTreeSet<String>,
}

impl HeldList {
    pub fn holds(&self, key: &str) -> bool {
        key.find('.')
            .is_some_and(|dot| dot > 0 && self.files.contains(&key[..dot]))
            || self.prefixes.iter().any(|p| key.starts_with(p.as_str()))
            || self.keys.contains(key)
    }

    /// The build's own `held.json` in `strings_root`; none when the build has no such file. One
    /// that can't be read holds everything: no served line is taken.
    pub fn read(strings_root: &Path) -> HeldList {
        let file = strings_root.join("held.json");
        if !file.exists() {
            return HeldList::default();
        }
        let parsed = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let Some(Value::Object(o)) = parsed else {
            return HeldList::everything();
        };
        let set = |name: &str| -> Option<BTreeSet<String>> {
            match o.get(name) {
                None => Some(BTreeSet::new()),
                Some(Value::Array(a)) => a.iter().map(|v| v.as_str().map(str::to_string)).collect(),
                Some(_) => None,
            }
        };
        match (set("files"), set("prefixes"), set("keys")) {
            (Some(files), Some(prefixes), Some(keys)) => HeldList {
                files,
                prefixes: prefixes.into_iter().collect(),
                keys,
            },
            _ => HeldList::everything(),
        }
    }

    fn everything() -> HeldList {
        HeldList {
            prefixes: vec![String::new()],
            ..HeldList::default()
        }
    }
}

/// Lays `served` (a pack's `lines`) over `built`, key by key: the lines to use, and each served
/// key's verdict. Nothing served for a key keeps its built-in line.
pub fn lay_over(
    built: &BTreeMap<String, Value>,
    served: &Map<String, Value>,
    held: &HeldList,
) -> (BTreeMap<String, Value>, BTreeMap<String, Verdict>) {
    let mut lines = built.clone();
    let mut verdicts = BTreeMap::new();
    for (key, line) in served {
        let v = check(key, line, built.get(key), held);
        if v == Verdict::Taken {
            lines.insert(key.clone(), line.clone());
        }
        verdicts.insert(key.clone(), v);
    }
    (lines, verdicts)
}

/// One language's served pack: its language, its version, and its lines by key.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    pub lang: String,
    pub version: String,
    pub lines: Map<String, Value>,
}

/// What an answer did to the kept pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Kept,
    Unchanged,
    Refused,
}

/// The most a kept or served pack may weigh; past it, it isn't read or kept.
pub const MOST_BYTES: usize = 4 * 1024 * 1024;

/// How long a running app waits before it asks again: the first activation asks, then at most
/// once an hour.
pub const ASK_EVERY: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Whether to ask tafs cloud now: never asked in this run, or an hour gone since the last ask (a
/// clock set back asks too, so a wrong clock never stops the asking).
pub fn due(last_asked: Option<std::time::SystemTime>, now: std::time::SystemTime) -> bool {
    match last_asked {
        None => true,
        Some(last) => now
            .duration_since(last)
            .map_or(true, |gone| gone >= ASK_EVERY),
    }
}

/// The book the app opens with: `built`, with the pack kept for its language laid over it key by
/// key (`WordBook::with_served`, held keys from the build's own `held.json` in `strings_root`);
/// the built book as it is when nothing is kept, or what's kept can't be read.
pub fn at_open(
    built: crate::words::WordBook,
    folder: &Path,
    strings_root: &Path,
) -> crate::words::WordBook {
    match load(folder, built.language()) {
        Some(kept) => {
            built
                .with_served(&kept.lines, &HeldList::read(strings_root))
                .0
        }
        None => built,
    }
}

pub fn file_name(lang: &str) -> String {
    format!("words-{lang}.json")
}

pub fn request_path(lang: &str) -> String {
    let lang: String = url::form_urlencoded::byte_serialize(lang.as_bytes()).collect();
    format!("/v1/app/words?lang={lang}")
}

/// The kept version, quoted as an entity tag; none with nothing kept.
pub fn if_none_match(kept: Option<&Pack>) -> Option<String> {
    kept.map(|p| format!("\"{}\"", p.version))
}

/// A pack, strictly: an object whose `lang` is the language asked, whose `version` is a short
/// visible ASCII token with no quote or backslash (it goes back in a header), and whose `lines`
/// is an object. Anything else is none.
pub fn read(answer: &Value, lang: &str) -> Option<Pack> {
    let o = answer.as_object()?;
    if o.get("lang")?.as_str()? != lang {
        return None;
    }
    let version = o.get("version")?.as_str()?;
    if !token(version) {
        return None;
    }
    let lines = o.get("lines")?.as_object()?.clone();
    Some(Pack {
        lang: lang.to_string(),
        version: version.to_string(),
        lines,
    })
}

fn token(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b > b' ' && b < 0x7f && b != b'"' && b != b'\\')
}

/// The pack kept for `lang` in `folder`; none when there's none, or it can't be read.
pub fn load(folder: &Path, lang: &str) -> Option<Pack> {
    let path = folder.join(file_name(lang));
    if std::fs::metadata(&path).ok()?.len() > MOST_BYTES as u64 {
        return None;
    }
    let value: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    read(&value, lang)
}

/// tafs cloud's answer to `request_path`: a 304 leaves the kept pack as it is; a 200 that is a
/// pack for `lang` replaces it whole (written beside it, then moved over it); anything else
/// leaves it.
pub fn answered(folder: &Path, lang: &str, status: u16, body: &[u8]) -> Outcome {
    if status == 304 {
        return Outcome::Unchanged;
    }
    if status != 200 || body.len() > MOST_BYTES {
        return Outcome::Refused;
    }
    let is_pack = serde_json::from_slice::<Value>(body)
        .ok()
        .is_some_and(|v| read(&v, lang).is_some());
    if !is_pack {
        return Outcome::Refused;
    }
    let path = folder.join(file_name(lang));
    let temp = folder.join(format!("{}.new", file_name(lang)));
    let kept = std::fs::create_dir_all(folder)
        .and_then(|_| std::fs::write(&temp, body))
        .and_then(|_| std::fs::rename(&temp, &path));
    match kept {
        Ok(()) => Outcome::Kept,
        Err(_) => Outcome::Refused,
    }
}
