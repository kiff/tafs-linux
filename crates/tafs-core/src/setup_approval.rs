//! An approval card's Approve for the one step this computer can sign: **the Card's** (`cards`),
//! KIFF's draft confirm, which KIFF takes from this computer's security key (kiff/cloud
//! `confirmDraft`, the policy's passkey path), as the iPad's `approve(_:shown:shownDraft:)` does
//! for its `cards` step and as tafs-macos's `SetupApproval`. The connection's own step (`connect`)
//! is planque's routine route, which takes the phone's approval key only, so it stays the phone's.
//!
//! tafs cloud decides each step. This computer asks (`approval`, with its planque read proof), and
//! tafs cloud answers:
//! - `answered`: done, with its note;
//! - `read_again`: what the card showed is out of date;
//! - `sign`: one ask.
//!
//! An ask is signed only when it's the Card's, for the draft and the version the card drew, and
//! its message is exactly the one this computer builds itself (`cards_message`). Then the draft is
//! confirmed on the security key, and what came of it is reported (`report`), signed by the device
//! key over the exact bytes sent. Any other ask signs nothing.
//!
//! The Cards tafs cloud built from the agreed rules (`built_cards`), as the phones and Windows sign
//! them: offered only from a grant this computer read whole (`offers_built`), the ask read whole
//! and strictly (`kiff.request.v1`, no message, KIFF's draft route, only its own keys, none twice),
//! the body signed as its canonical bytes once KIFF's own preview of exactly them is shown
//! (`sign_check`), then sent to KIFF and the draft KIFF made reported.

use std::collections::HashSet;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use crate::access::escaped;
use crate::coach::{Component, Kind};
use crate::connections::{Browser, Grant};
use crate::drafts::AgentDraft;
use crate::keys::DeviceKey;

/// The step a computer that signs tafs cloud's built set says it signs (`can`), as the phones do.
pub const BUILT_CARDS: &str = "built_cards";

/// What a `built_cards` ask signs: KIFF's request message over the body's canonical bytes.
pub const REQUEST_SCHEME: &str = "kiff.request.v1";

/// KIFF's draft route, the one request a `built_cards` ask may name.
pub const DRAFTS_PATH: &str = "/v1/me/agent-drafts";

/// A `built_cards` ask's own keys, as the iPhone's strict read: one with any other isn't read, so
/// nothing tafs cloud adds beside the request is ever taken as part of what's signed.
const BUILT_ASK_KEYS: [&str; 8] = [
    "id", "step", "scheme", "message", "request", "preview", "reason", "key",
];

/// The one request a `built_cards` ask signs, as tafs cloud sends it: exactly its id, method,
/// path and body (a JSON object). This computer signs and sends the body's canonical bytes, never
/// these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

impl Request {
    /// Whether this is KIFF's draft route alone, posted: the only request a `built_cards` ask signs.
    pub fn is_drafts(&self) -> bool {
        self.id == "draft" && self.method == "POST" && self.path == DRAFTS_PATH
    }
}

/// KIFF's draft an ask confirms, at exactly this version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskDraft {
    pub draft: String,
    pub version: String,
}

/// One ask from tafs cloud: what to sign, and the words for its prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub id: String,
    /// `connect` or `cards`.
    pub step: String,
    /// The exact message the step stands for, which this computer rebuilds and compares.
    pub message: String,
    /// What the prompt says.
    pub reason: String,
    pub kiff: Option<AskDraft>,
    /// What's signed, where tafs cloud says (`kiff.request.v1` for `built_cards`).
    pub scheme: Option<String>,
    /// The `built_cards` step's one request, read whole.
    pub request: Option<Request>,
}

/// tafs cloud's answer to Approve, or to what came of a signed ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Done: Coach heard it, with tafs cloud's note when it gave one.
    Answered { note: Option<String> },
    /// What the card showed is out of date: read the draft again, and sign nothing.
    ReadAgain { note: Option<String> },
    /// One ask to sign, in the chat `session` names.
    Sign {
        ask: Box<Ask>,
        session: Option<String>,
    },
    /// An outcome this app doesn't know, or an ask it can't read: nothing is signed.
    Unknown,
}

fn text(o: &Map<String, Value>, key: &str) -> Option<String> {
    o.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
}

impl Decision {
    /// tafs cloud's answer, read leniently: anything unreadable is `Unknown`, never a signature.
    pub fn read(body: &[u8]) -> Decision {
        let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(body) else {
            return Decision::Unknown;
        };
        let note = text(&o, "note");
        match o.get("outcome").and_then(Value::as_str) {
            Some("answered") => Decision::Answered { note },
            Some("read_again") => Decision::ReadAgain { note },
            Some("sign") => {
                let Some(Value::Object(a)) = o.get("ask") else {
                    return Decision::Unknown;
                };
                if a.get("step").and_then(Value::as_str) == Some(BUILT_CARDS) {
                    return built_ask(body, a, text(&o, "session"));
                }
                let kiff = match a.get("kiff") {
                    Some(Value::Object(k)) => match (text(k, "draft"), text(k, "version")) {
                        (Some(draft), Some(version)) => Some(AskDraft { draft, version }),
                        _ => return Decision::Unknown,
                    },
                    None | Some(Value::Null) => None,
                    Some(_) => return Decision::Unknown,
                };
                let (Some(id), Some(step), Some(message)) =
                    (text(a, "id"), text(a, "step"), text(a, "message"))
                else {
                    return Decision::Unknown;
                };
                Decision::Sign {
                    ask: Box::new(Ask {
                        id,
                        step,
                        message,
                        reason: text(a, "reason").unwrap_or_default(),
                        kiff,
                        scheme: None,
                        request: None,
                    }),
                    session: text(&o, "session"),
                }
            }
            _ => Decision::Unknown,
        }
    }
}

/// A `built_cards` ask, read whole as the iPhone reads it: no key written twice anywhere in the
/// answer, only the ask's own keys, its id, step, reason and scheme as text, its message text
/// (empty, checked when signed), and its request exactly id, method and path as text and a body
/// object. tafs cloud's relayed `preview` is never read. Anything else is `Unknown`.
fn built_ask(body: &[u8], a: &Map<String, Value>, session: Option<String>) -> Decision {
    if !once_each(body) || !a.keys().all(|k| BUILT_ASK_KEYS.contains(&k.as_str())) {
        return Decision::Unknown;
    }
    let (Some(id), Some(scheme), Some(Value::String(message)), Some(Value::Object(r))) = (
        text(a, "id"),
        text(a, "scheme"),
        a.get("message"),
        a.get("request"),
    ) else {
        return Decision::Unknown;
    };
    let reason = match a.get("reason") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(r)) => r.clone(),
        Some(_) => return Decision::Unknown,
    };
    if !matches!(
        a.get("key"),
        None | Some(Value::Null) | Some(Value::String(_))
    ) {
        return Decision::Unknown;
    }
    let (4, Some(rid), Some(method), Some(path), Some(Value::Object(b))) = (
        r.len(),
        text(r, "id"),
        text(r, "method"),
        text(r, "path"),
        r.get("body"),
    ) else {
        return Decision::Unknown;
    };
    let Ok(body) = serde_json::to_vec(b) else {
        return Decision::Unknown;
    };
    Decision::Sign {
        ask: Box::new(Ask {
            id,
            step: BUILT_CARDS.into(),
            message: message.clone(),
            reason,
            kiff: None,
            scheme: Some(scheme),
            request: Some(Request {
                id: rid,
                method,
                path,
                body,
            }),
        }),
        session,
    }
}

/// Whether no object anywhere in `body` writes a key twice. A JSON reader keeps one of the two
/// silently, so an answer that does is never read for signing.
fn once_each(body: &[u8]) -> bool {
    serde_json::from_slice::<Once>(body).is_ok_and(|o| o.0)
}

struct Once(bool);

impl<'de> Deserialize<'de> for Once {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Once, D::Error> {
        d.deserialize_any(OnceVisitor)
    }
}

struct OnceVisitor;

impl<'de> Visitor<'de> for OnceVisitor {
    type Value = Once;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("JSON")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Once, E> {
        Ok(Once(true))
    }

    fn visit_i64<E>(self, _: i64) -> Result<Once, E> {
        Ok(Once(true))
    }

    fn visit_u64<E>(self, _: u64) -> Result<Once, E> {
        Ok(Once(true))
    }

    fn visit_f64<E>(self, _: f64) -> Result<Once, E> {
        Ok(Once(true))
    }

    fn visit_str<E>(self, _: &str) -> Result<Once, E> {
        Ok(Once(true))
    }

    fn visit_unit<E>(self) -> Result<Once, E> {
        Ok(Once(true))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Once, A::Error> {
        let mut ok = true;
        while let Some(Once(o)) = seq.next_element()? {
            ok &= o;
        }
        Ok(Once(ok))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Once, A::Error> {
        let mut seen = HashSet::new();
        let mut ok = true;
        while let Some(k) = map.next_key::<String>()? {
            ok &= seen.insert(k);
            let Once(o) = map.next_value()?;
            ok &= o;
        }
        Ok(Once(ok))
    }
}

/// Whether this computer offers to sign tafs cloud's built set (`BUILT_CARDS`) on the card for
/// `card_grant`: only from that grant as this computer read it, whose browser is none or planque's
/// hosted one with no driver (never the owner's own Chrome, nor a browser this computer can't
/// read), whose request this computer rebuilt to planque's digest (`digest_matches`), with no
/// `setup_reads_ask` of any shape (`reasked`), and with that same digest the one the card was
/// drawn with (`shown_digest`). Anything else offers nothing, and the Card step is approved as
/// before.
pub fn offers_built(grant: Option<&Grant>, card_grant: &str, shown_digest: Option<&str>) -> bool {
    grant.is_some_and(|g| {
        !card_grant.is_empty()
            && g.id == card_grant
            && matches!(g.request.browser, Browser::None | Browser::Hosted)
            && g.digest_matches
            && !g.reasked
            && g.setup_reads_ask.is_none()
            && !g.digest.is_empty()
            && shown_digest == Some(g.digest.as_str())
    })
}

/// Whether a `built_cards` ask is one this computer signs: asked for on this tap (`offered`),
/// `kiff.request.v1`, no message of its own, and KIFF's draft route alone. Its body is then held
/// to KIFF's preview (`sign_check`).
pub fn signs_built(ask: &Ask, offered: bool) -> Option<&Request> {
    (offered
        && ask.step == BUILT_CARDS
        && ask.scheme.as_deref() == Some(REQUEST_SCHEME)
        && ask.message.is_empty())
    .then_some(())?;
    ask.request.as_ref().filter(|r| r.is_drafts())
}

/// The id of the draft KIFF made from the signed request, from KIFF's answer: none when it names
/// none, and then nothing is approved.
pub fn made_draft(answer: &[u8]) -> Option<String> {
    let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(answer) else {
        return None;
    };
    text(&o, "id")
}

/// The Card step's message, as the iPad's `expectedApprovalMessage` builds it for `cards`.
pub fn cards_message(tenant: &str, draft: &str, version: &str) -> String {
    format!("tafs.cards.v1|{tenant}|{draft}|{version}")
}

/// Whether this computer signs `ask`: the Card's step only, for the draft the card names at the
/// version it drew, with exactly the message this computer builds. Anything else, the
/// connection's step above all, is never signed here.
pub fn signs_here(ask: &Ask, draft: &str, shown: &str, tenant: &str) -> bool {
    let Some(k) = &ask.kiff else {
        return false;
    };
    ask.step == "cards"
        && !tenant.is_empty()
        && k.draft == draft
        && k.version == shown
        && ask.message == cards_message(tenant, draft, shown)
}

/// Whether a card offers Approve here: an approval whose connection is already made, whose Card
/// comes next and is drawn from KIFF's draft at a version. Its connection's own approval stays the
/// phone's.
pub fn offered(connected: bool, card_next: bool, draft: Option<&str>, shown: Option<&str>) -> bool {
    connected
        && card_next
        && draft.is_some_and(|d| !d.is_empty())
        && shown.is_some_and(|v| !v.is_empty())
}

/// Whether a taf with no app's approval offers Approve here, as the iPad's `noAppApprovable`,
/// Windows' `NoAppApprovable`, the Mac's and Android's, row for row (kiff/tafs
/// `vectors/approve-offered.json`, at the pin). Such a card names KIFF's draft and no grant, so
/// nothing of planque's says what it approves. Two sources must agree:
/// - tafs cloud's checked words: a title and a text that draw something, and the draft's version
///   they were read at (`draft_version`), only under its mark that this approval signs the Card
///   (`signs.card`);
/// - this computer's own read of KIFF's draft: the card's own, still a `draft`, at that very version,
///   its Cards read and none. Any other status (signed, discarded, or one this app doesn't know)
///   offers nothing.
///
/// Cards that weren't read (`cards` null or absent) are never taken as none, and a draft holding
/// any Card offers nothing: tafs cloud's item Cards, which the phones approve on such a card,
/// aren't drawn here yet.
pub fn no_app_approvable(c: &Component, d: Option<&AgentDraft>) -> bool {
    let blank = |s: Option<&str>| s.is_none_or(|v| v.trim().is_empty());
    let words = |s: Option<&str>| s.is_some_and(crate::held::has_words);
    let Some(d) = d else {
        return false;
    };
    c.kind == Kind::Approval
        && blank(c.grant.as_deref())
        && !blank(c.draft.as_deref())
        && c.signs.as_ref().and_then(|s| s.card) == Some(true)
        && words(c.title.as_deref())
        && words(c.text.as_deref())
        && !blank(c.draft_version.as_deref())
        && c.draft.as_deref() == Some(d.id.as_str())
        && !matches!(d.status.as_str(), "confirmed" | "claimed")
        && c.draft_version.as_deref() == Some(d.version.as_str())
        && d.cards.as_ref().is_some_and(|cards| cards.is_empty())
}

/// `POST /v1/tafs/{taf}/components/{component}/approval`.
pub fn ask_path(taf: &str, component: &str) -> String {
    format!(
        "/v1/tafs/{}/components/{}/approval",
        escaped(taf),
        escaped(component)
    )
}

/// Approve clicked: what the card showed, so tafs cloud compares it with what KIFF holds now, and
/// `can: ["built_cards"]` only where this computer signs the built set (`offers_built`).
pub fn ask_body(
    grant: &str,
    draft: &str,
    shown: &str,
    session: Option<&str>,
    built: bool,
) -> Vec<u8> {
    let mut b = serde_json::json!({ "grant": grant, "draft": draft, "shown_draft": shown });
    if let Some(s) = session.filter(|s| !s.is_empty()) {
        b["session"] = Value::String(s.to_string());
    }
    if built {
        b["can"] = serde_json::json!([BUILT_CARDS]);
    }
    serde_json::to_vec(&b).unwrap_or_default()
}

/// Approve clicked on a taf with no app's card (`no_app_approvable`): as `ask_body`, with no
/// `grant`, left out of the body rather than sent empty, as the Mac and the phones ask it.
pub fn ask_body_no_app(draft: &str, shown: &str, session: Option<&str>) -> Vec<u8> {
    let mut b = serde_json::json!({ "draft": draft, "shown_draft": shown });
    if let Some(s) = session.filter(|s| !s.is_empty()) {
        b["session"] = Value::String(s.to_string());
    }
    serde_json::to_vec(&b).unwrap_or_default()
}

/// `POST /v1/tafs/{taf}/components/{component}/approval/{ask}`.
pub fn report_path(taf: &str, component: &str, ask: &str) -> String {
    format!("{}/{}", ask_path(taf, component), escaped(ask))
}

/// What came of the confirm: `confirmed`, or `failed` with why. Never an answer, only what
/// happened. Keys sorted, as the Mac's `JSONEncoder` sends them.
pub fn report_body(came: &Result<(), String>, session: Option<&str>) -> Vec<u8> {
    report_body_made(came, session, None)
}

/// What came of the call, with the draft KIFF made from a signed `built_cards` request (`draft`)
/// when it went: tafs cloud approves it only on KIFF's record of that draft.
pub fn report_body_made(
    came: &Result<(), String>,
    session: Option<&str>,
    draft: Option<&str>,
) -> Vec<u8> {
    let mut b = Map::new();
    b.insert(
        "result".into(),
        Value::String(if came.is_ok() { "confirmed" } else { "failed" }.into()),
    );
    if let (Ok(()), Some(d)) = (came, draft.filter(|d| !d.is_empty())) {
        b.insert("draft".into(), Value::String(d.to_string()));
    }
    if let Some(s) = session.filter(|s| !s.is_empty()) {
        b.insert("session".into(), Value::String(s.to_string()));
    }
    if let Err(why) = came {
        let why: String = why.trim().chars().take(500).collect();
        if !why.is_empty() {
            b.insert("why".into(), Value::String(why));
        }
    }
    serde_json::to_vec(&Value::Object(b)).unwrap_or_default()
}

/// The report's `KIFF-Device-Signature`: the device key over `kiff.request.v1` for exactly this
/// request to tafs cloud (`t=<signed_at>,v1=<base64 DER ECDSA>`), as a setup call tafs cloud hands
/// KIFF to check. It reports; it grants nothing. Made only once the security key answered the
/// Card's confirm (`key_approval`).
pub fn report_signature(
    key: &DeviceKey,
    tenant: &str,
    path: &str,
    body: &[u8],
    signed_at: &str,
) -> String {
    let message = crate::passkey::request_v1(tenant, "POST", path, body, signed_at);
    format!("t={signed_at},v1={}", key.sign_b64(&message))
}

#[cfg(test)]
mod tests;
