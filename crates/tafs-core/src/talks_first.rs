//! Coach talks first (kiff/tafs `docs/coach.md`, "Coach talks first" and "A device that approves
//! nothing starts Coach too"): with no Coach yet, tafs cloud's start may be Coach's own draft
//! alone, an agent that holds no tools. Talking to Coach is no act, so this computer's device key
//! signs that one draft with nothing asked, a session that approves nothing too, and KIFF answers
//! with what tafs cloud claims Coach's key with: the claim secret, or, to a session that approves
//! nothing, the claim sealed to tafs cloud, which this computer never opens.
//!
//! This is the one request the device key signs here with no security key's check
//! (`device_signed`'s rule for every act). It's kept apart so it can be nothing else:
//! [`Start`] is only made from tafs cloud's start when that is exactly the draft with no tools, and
//! [`Start::sign`] signs only its bytes, only for `POST /v1/me/agent-drafts`. A draft with a Card,
//! a batch, another agent or any other field needs an approval, so it never reads as a [`Start`].

use std::fmt;

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::Value;

use crate::keys::DeviceKey;
use crate::session::KeptSession;
use crate::signin::Answer;
use crate::words::WordBook;

/// Where the draft goes: KIFF's API (`KIFFClient.submitDraft`).
pub const DRAFT_PATH: &str = "/v1/me/agent-drafts";
/// Coach's agent in KIFF before it's started (`AppModel.setupAgent`).
pub const SETUP_AGENT: &str = "setup";
/// The one scheme a draft alone is signed under.
const SCHEME: &str = "kiff.request.v1";

/// tafs cloud's talks-first start (`GET /v1/setup`'s `start`, `talks_first: true`): Coach's draft
/// with no tools, its body exactly as served. Only [`Start::read`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    body: Vec<u8>,
}

/// The draft signed by the device key: its body, as served, and `KIFF-Device-Signature`'s value.
/// Only [`Start::sign`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    body: Vec<u8>,
    header: String,
}

impl Signed {
    /// What's sent: the draft's body as tafs cloud served it.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// `KIFF-Device-Signature`'s value over it.
    pub fn header(&self) -> &str {
        &self.header
    }
}

/// What KIFF answered the draft with, for tafs cloud to claim Coach's key by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// `claim_secret`: to a session that approves.
    Secret(String),
    /// `sealed_claim`: to a session that approves nothing, sealed to tafs cloud, sent as it came.
    Sealed(String),
}

/// KIFF's answer to the draft: its id and its one claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drafted {
    pub id: String,
    pub claim: Claim,
}

/// The body's fields in the order they came, each one counted: a key said twice could be read
/// two ways, so it isn't this draft.
struct Fields(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Fields, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Fields;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Fields, A::Error> {
                let mut all = Vec::new();
                while let Some((k, v)) = m.next_entry::<String, Value>()? {
                    all.push((k, v));
                }
                Ok(Fields(all))
            }
        }
        d.deserialize_map(V)
    }
}

/// `start.requests`, read for the one body's bytes as tafs cloud wrote them.
#[derive(Deserialize)]
struct Served<'a> {
    #[serde(borrow)]
    start: ServedStart<'a>,
}

#[derive(Deserialize)]
struct ServedStart<'a> {
    #[serde(borrow)]
    requests: Vec<ServedRequest<'a>>,
}

#[derive(Deserialize)]
struct ServedRequest<'a> {
    #[serde(borrow)]
    body: &'a RawValue,
}

/// Only Coach's agent, by name, with no tools: `agent_id` `"setup"`, `no_tools` a JSON `true`, and
/// a `label` in words where there is one. Nothing else, each once.
fn body_asks_nothing(body: &[u8]) -> bool {
    let Ok(Fields(fields)) = serde_json::from_slice::<Fields>(body) else {
        return false;
    };
    let mut names: Vec<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
    let fits = fields.iter().all(|(k, v)| match k.as_str() {
        "agent_id" => v.as_str() == Some(SETUP_AGENT),
        "label" => v.is_string(),
        "no_tools" => v == &Value::Bool(true),
        _ => false,
    });
    let has = |n: &str| names.contains(&n);
    let (agent, no_tools) = (has("agent_id"), has("no_tools"));
    names.sort_unstable();
    names.dedup();
    fits && agent && no_tools && names.len() == fields.len()
}

/// A JSON `true` only, never a string or a number.
fn is_true(o: &serde_json::Map<String, Value>, key: &str) -> bool {
    o.get(key) == Some(&Value::Bool(true))
}

/// Absent or null.
fn none(o: &serde_json::Map<String, Value>, key: &str) -> bool {
    o.get(key).is_none_or(Value::is_null)
}

impl Start {
    /// From `GET /v1/setup`'s answer: a start only while there's no Coach, `talks_first` is a JSON
    /// `true`, it's to give, under `kiff.request.v1`, for Coach's agent, and lists exactly one
    /// request: `draft`, `POST /v1/me/agent-drafts` to KIFF's API (not the gateway), with no Card
    /// in KIFF's words and no card title, whose body asks for nothing ([`body_asks_nothing`]).
    /// Anything else reads as none, and nothing is signed.
    pub fn read(setup: &[u8]) -> Option<Start> {
        let v: Value = serde_json::from_slice(setup).ok()?;
        let o = v.as_object()?;
        if !none(o, "setup") {
            return None;
        }
        let start = o.get("start")?.as_object()?;
        let said = |k: &str| start.get(k).and_then(Value::as_str);
        if !is_true(start, "talks_first")
            || said("state") != Some("to_give")
            || said("scheme") != Some(SCHEME)
            || said("agent_id") != Some(SETUP_AGENT)
        {
            return None;
        }
        let [request] = start.get("requests")?.as_array()?.as_slice() else {
            return None;
        };
        let r = request.as_object()?;
        let said = |k: &str| r.get(k).and_then(Value::as_str);
        let no_cards = r
            .get("cards")
            .is_none_or(|c| c.is_null() || c.as_array().is_some_and(Vec::is_empty));
        if said("id") != Some("draft")
            || said("method") != Some("POST")
            || said("path") != Some(DRAFT_PATH)
            || is_true(r, "gateway")
            || !none(r, "card_title")
            || !no_cards
        {
            return None;
        }
        let served: Served = serde_json::from_slice(setup).ok()?;
        let [one] = served.start.requests.as_slice() else {
            return None;
        };
        let body = one.body.get().as_bytes().to_vec();
        body_asks_nothing(&body).then_some(Start { body })
    }

    /// The draft's body, exactly as tafs cloud served it: what's signed and sent.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Signed by the device key for `tenant` at `signed_at`: `kiff.request.v1` over
    /// `POST /v1/me/agent-drafts` and exactly this body, in `KIFF-Device-Signature`'s
    /// `t=<signed_at>,v1=<base64 DER ECDSA>`. None with no tenant.
    pub fn sign(&self, tenant: &str, key: &DeviceKey, signed_at: &str) -> Option<Signed> {
        if tenant.is_empty() || signed_at.is_empty() {
            return None;
        }
        let message = crate::passkey::request_v1(tenant, "POST", DRAFT_PATH, &self.body, signed_at);
        Some(Signed {
            body: self.body.clone(),
            header: format!("t={signed_at},v1={}", key.sign_b64(&message)),
        })
    }
}

/// Whether this session may start Coach talking first: one with a tenant and a device key to sign
/// the draft, whatever it approves with. Whether it's offered is tafs cloud's: it serves the
/// talks-first start to a session that approves nothing only while it holds the key KIFF seals
/// that session's claim to.
pub fn may_talk_first(kept: &KeptSession) -> bool {
    kept.tenant.as_deref().is_some_and(|t| !t.is_empty()) && kept.key().is_some()
}

impl Drafted {
    /// KIFF's answer to the submit: the draft's `id` and its claim, shown once: `claim_secret`, or
    /// `sealed_claim`. Exactly one: both, or neither, isn't KIFF's answer, and nothing is claimed.
    /// An empty one counts as none; any other is kept as it came, never trimmed.
    pub fn read(body: &[u8]) -> Option<Drafted> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let o = v.as_object()?;
        let said = |k: &str| {
            o.get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let id = said("id")?;
        let claim = match (said("claim_secret"), said("sealed_claim")) {
            (Some(s), None) => Claim::Secret(s),
            (None, Some(c)) => Claim::Sealed(c),
            _ => return None,
        };
        Some(Drafted { id, claim })
    }

    /// tafs cloud's claim (`POST /v1/setup`): the draft's id with its claim secret, or with the
    /// sealed claim exactly as KIFF wrote it. Never both.
    pub fn claim_body(&self) -> Vec<u8> {
        let v = match &self.claim {
            Claim::Secret(s) => serde_json::json!({"draft_id": self.id, "claim_secret": s}),
            Claim::Sealed(c) => serde_json::json!({"draft_id": self.id, "sealed_claim": c}),
        };
        serde_json::to_vec(&v).expect("a claim encodes")
    }
}

/// How starting Coach from Send came out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Talked {
    /// Coach is there: it's read as any Coach is, and the words go to it.
    Started,
    /// tafs cloud's start isn't the talks-first one any more, or this session may not send it:
    /// nothing was signed or sent.
    Changed,
    /// tafs cloud or KIFF said the session is over.
    SignedOut,
    /// Why not, in the person's words ("Couldn't start Coach: …").
    Failed(String),
}

/// What [`start`] sends, and how: the app's tafs cloud and KIFF as the session, faked in tests.
/// Each call's `Err` is why it wasn't reached, in the person's words.
pub trait Calls {
    /// `GET /v1/setup` at tafs cloud.
    fn read_setup(&mut self) -> Result<Answer, String>;
    /// The signed draft to KIFF's `POST /v1/me/agent-drafts`.
    fn submit(&mut self, signed: &Signed) -> Result<Answer, String>;
    /// tafs cloud's claim, `POST /v1/setup` with this body.
    fn claim(&mut self, body: &[u8]) -> Result<Answer, String>;
    /// A `signed_at` from every approval's clock, never repeated.
    fn signed_at(&mut self) -> String;
}

/// `startCoachTalksFirst`, from Send in the talks-first box: tafs cloud's start read again, and
/// only while it's still the talks-first one, its draft signed by the device key with nothing
/// asked, sent to KIFF, and Coach's key claimed by tafs cloud with whichever one claim KIFF
/// answered (the claim secret, or the sealed claim as it came). A Coach already there is used as
/// it is. It grants nothing: KIFF's gateway offers an agent only the tools a Card of its own
/// covers. No planque and no alerts here: those come with Coach's tools, under their own approval.
pub fn start(w: &WordBook, kept: &KeptSession, calls: &mut impl Calls) -> Talked {
    let failed = |why: String| {
        Talked::Failed(
            w.get("coach.couldnt_start", &[("why", &why)])
                .unwrap_or(why),
        )
    };
    let refused = |a: &Answer| {
        crate::signin::refusal(a, Some(w))
            .words(w)
            .unwrap_or_default()
    };
    let read = match calls.read_setup() {
        Ok(a) => a,
        Err(why) => return failed(why),
    };
    if read.status == 401 {
        return Talked::SignedOut;
    }
    if !(200..300).contains(&read.status) {
        return failed(refused(&read));
    }
    if let Ok(Some(_)) = crate::coach::setup_id(&read.body) {
        return Talked::Started;
    }
    let (Some(start), Some(tenant), Some(key)) = (
        Start::read(&read.body),
        kept.tenant.as_deref().filter(|_| may_talk_first(kept)),
        kept.key(),
    ) else {
        return Talked::Changed;
    };
    let Some(signed) = start.sign(tenant, &key, &calls.signed_at()) else {
        return Talked::Changed;
    };
    let drafted = match calls.submit(&signed) {
        Ok(a) => a,
        Err(why) => return failed(why),
    };
    if drafted.status == 401 {
        return Talked::SignedOut;
    }
    if !(200..300).contains(&drafted.status) {
        return failed(refused(&drafted));
    }
    let Some(made) = Drafted::read(&drafted.body) else {
        return failed(
            w.line("kiff.kiff_did_not_answer_expected")
                .unwrap_or_default(),
        );
    };
    let claimed = match calls.claim(&made.claim_body()) {
        Ok(a) => a,
        Err(why) => return failed(why),
    };
    if claimed.status == 401 {
        return Talked::SignedOut;
    }
    if !(200..300).contains(&claimed.status) {
        return failed(refused(&claimed));
    }
    match crate::coach::setup_id(&claimed.body) {
        Ok(Some(_)) => Talked::Started,
        _ => failed(w.line("error.ours").unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests;
