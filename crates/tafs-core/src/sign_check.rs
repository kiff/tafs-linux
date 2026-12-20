//! Shown = signed, from this computer's own read of KIFF (kiff/tafs docs/coach.md, "Coach's tools
//! step"), as Windows' and the phones' `SignCheck`: a draft tafs cloud built is signed only as KIFF
//! words it for this computer. The computer sends the draft's exact bytes to KIFF's preview over
//! its own session (`POST /v1/me/agent-drafts/preview`), and draws only the lines that preview
//! answers, never tafs cloud's relayed words.
//!
//! `check` fails closed, and says why as every app's sign check says it:
//! - `canonical`: the bytes aren't their own canonical JSON (JCS);
//! - `preview`: KIFF's preview didn't come, or isn't an answer;
//! - `keys`: a top-level key a draft doesn't carry;
//! - `agent`: no step agent, or another agent, on the draft, in KIFF's answer or as a Card's
//!   subject;
//! - `replaces`: a `replaces` other than exactly `{draft, version}`, both non-empty strings, naming
//!   the approval card's own draft at the version it showed (none where the step shows no draft);
//!   KIFF decides whether the replace counts;
//! - `digest`: a digest that isn't KIFF's for these bytes, or present on one side only;
//! - `unworded`: a Card KIFF's preview doesn't word, or nothing to draw.

use serde_json::{Map, Value};

/// KIFF's preview of a draft alone, as this computer's session (kiff/cloud `previewDraft`).
pub const DRAFT_PREVIEW_PATH: &str = "/v1/me/agent-drafts/preview";

/// The top-level keys a draft carries (kiff/cloud `agentDraftBody`, as tafs cloud builds it):
/// nothing else is signed.
const DRAFT_KEYS: [&str; 7] = [
    "agent_id",
    "label",
    "cards",
    "no_tools",
    "openings_digest",
    "contract_digest",
    "replaces",
];

/// Why a draft isn't signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Canonical,
    Preview,
    Keys,
    Agent,
    Replaces,
    Digest,
    Unworded,
}

impl Refused {
    /// The reason as the shared sign-check rows name it.
    pub fn name(self) -> &'static str {
        match self {
            Refused::Canonical => "canonical",
            Refused::Preview => "preview",
            Refused::Keys => "keys",
            Refused::Agent => "agent",
            Refused::Replaces => "replaces",
            Refused::Digest => "digest",
            Refused::Unworded => "unworded",
        }
    }
}

/// One Card as KIFF words it: its title and its lines, lines that show nothing (`held::shown`) dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardWords {
    pub title: String,
    pub lines: Vec<String>,
}

/// A draft that passed: its exact bytes, and KIFF's own words for them, Card by Card in the
/// draft's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub body: Vec<u8>,
    pub card_title: Option<String>,
    pub cards: Vec<CardWords>,
}

/// `bytes`' canonical form (JCS), when they're a JSON value that has one: none for bytes that
/// aren't JSON, or hold an integer past 2^53.
pub fn canonical(bytes: &[u8]) -> Option<Vec<u8>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    crate::jcs::canonical(&v).ok().map(String::into_bytes)
}

/// Whether `bytes` are already their own canonical form: a key written twice, spacing, another
/// key order or a number written otherwise are not.
fn own_canonical(bytes: &[u8]) -> bool {
    canonical(bytes).is_some_and(|c| c == bytes)
}

fn text<'a>(o: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    o.get(key).and_then(Value::as_str)
}

/// Whether `r` is exactly `{draft, version}`, both non-empty strings, naming `shown`: the card's
/// own draft at the version it showed.
fn replaces_the_cards(r: &Value, shown: Option<(&str, &str)>) -> bool {
    let Some(r) = r.as_object().filter(|r| r.len() == 2) else {
        return false;
    };
    let (Some(draft), Some(version), Some((card, at))) =
        (text(r, "draft"), text(r, "version"), shown)
    else {
        return false;
    };
    !draft.is_empty() && !version.is_empty() && draft == card && (version == at || !at.is_empty())
}

/// `body` as signed and shown, when `preview`, KIFF's answer to this computer's preview of exactly
/// those bytes, words every Card it holds and nothing else, for `agent`, the step's own agent;
/// else why not. A preview that didn't come is `None`. KIFF's lines are matched to the draft's
/// Cards by id and drawn in the draft's order, never the preview's; a blank line is dropped, and
/// a Card left with none is unworded. `shown` is the draft the approval card shows and the version
/// it showed, which a `replaces` must name; `None` where the step shows no draft.
pub fn check(
    body: &[u8],
    preview: Option<&Value>,
    agent: &str,
    shown: Option<(&str, &str)>,
) -> Result<Checked, Refused> {
    if agent.trim().is_empty() {
        return Err(Refused::Agent);
    }
    if !own_canonical(body) {
        return Err(Refused::Canonical);
    }
    let draft: Value = serde_json::from_slice(body).map_err(|_| Refused::Canonical)?;
    let Some(preview) = preview.and_then(Value::as_object) else {
        return Err(Refused::Preview);
    };
    let Some(draft) = draft
        .as_object()
        .filter(|d| d.keys().all(|k| DRAFT_KEYS.contains(&k.as_str())))
    else {
        return Err(Refused::Keys);
    };
    if text(draft, "agent_id") != Some(agent)
        || text(preview, "agent_id").is_some_and(|said| said != agent)
    {
        return Err(Refused::Agent);
    }
    if let Some(r) = draft.get("replaces") {
        if !replaces_the_cards(r, shown) {
            return Err(Refused::Replaces);
        }
    }
    // Each digest the preview gave for these bytes is the one the body carries, and the body
    // carries none it didn't give.
    for digest in ["openings_digest", "contract_digest"] {
        let given = text(preview, digest).filter(|g| !g.is_empty());
        let carried = draft
            .get(digest)
            .filter(|v| !v.is_null())
            .map(|v| v.as_str().unwrap_or(""));
        if given != carried {
            return Err(Refused::Digest);
        }
    }
    let drafted = draft
        .get("cards")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let worded = preview.get("cards").and_then(Value::as_array);
    if drafted.is_empty() && draft.get("no_tools") != Some(&Value::Bool(true)) {
        return Err(Refused::Unworded);
    }
    let Some(worded) = worded.filter(|w| w.len() == drafted.len()) else {
        return Err(Refused::Unworded);
    };
    // KIFF's words by Card id; an id KIFF words twice words neither.
    let mut by_id: std::collections::HashMap<&str, Option<&Map<String, Value>>> =
        std::collections::HashMap::new();
    for c in worded.iter().filter_map(Value::as_object) {
        if let Some(id) = text(c, "id").filter(|i| !i.is_empty()) {
            let twice = by_id.contains_key(id);
            by_id.insert(id, if twice { None } else { Some(c) });
        }
    }
    let mut ids = std::collections::HashSet::new();
    let mut cards = Vec::new();
    for card in &drafted {
        // Card by Card in the draft's order, each the step's own agent's and worded: a Card for
        // another subject, or none, gives that authority to someone the step doesn't name.
        let Some(card) = card.as_object() else {
            return Err(Refused::Unworded);
        };
        if text(card, "subject") != Some(agent) {
            return Err(Refused::Agent);
        }
        let Some(id) = text(card, "id").filter(|i| !i.is_empty()) else {
            return Err(Refused::Unworded);
        };
        if !ids.insert(id) {
            return Err(Refused::Unworded);
        }
        let Some(Some(words)) = by_id.get(id) else {
            return Err(Refused::Unworded);
        };
        let Some(lines) = words.get("lines").and_then(Value::as_array) else {
            return Err(Refused::Unworded);
        };
        if !lines.iter().all(Value::is_string) {
            return Err(Refused::Unworded);
        }
        let kept: Vec<String> = lines
            .iter()
            .filter_map(Value::as_str)
            // A line that shows nothing once drawn (blank, or only characters that draw nothing) is none.
            .filter(|l| crate::held::shown(Some(*l)).is_some())
            .map(str::to_string)
            .collect();
        if kept.is_empty() {
            return Err(Refused::Unworded);
        }
        cards.push(CardWords {
            title: text(words, "title").unwrap_or_default().to_string(),
            lines: kept,
        });
    }
    Ok(Checked {
        body: body.to_vec(),
        // A title that shows nothing once drawn is none, so the sheet is never headed blank.
        card_title: text(preview, "card_title")
            .filter(|t| crate::held::shown(Some(*t)).is_some())
            .map(str::to_string),
        cards,
    })
}

#[cfg(test)]
mod tests;
