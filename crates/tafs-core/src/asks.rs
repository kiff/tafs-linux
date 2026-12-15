//! Asks (KIFF's `asks`, "Add this computer" with a phone): a computer whose key is in software,
//! added with a phone that still stands (KIFF's `phone`), approves nothing itself. Instead it asks
//! that phone to sign one act: it sends KIFF the act's exact request, `{method, url, body}`, and
//! the phone shows it, signs it, or declines. The phone's signature is what grants; the ask grants
//! nothing, so this computer's device key signs it with no security key's check, as it signs the
//! talks-first draft (`talks_first`).
//!
//! Only an act KIFF lists as askable is ever asked ([`ASKABLE`]: confirming a draft, issuing or
//! widening a Card, and tafs cloud's switch, go-back, live and trial install). [`Ask`] is made
//! only from such an act's own request ([`Ask::of_act`]), so nothing else can be asked from here:
//! no device, key, passkey, member, sign-in, data export, deletion or ask is ever in the list, and
//! those KIFF refuses whatever this computer sends ([`NEVER_ASKABLE`] is checked too). This
//! computer has acts for four of KIFF's seven: a draft confirmed (`ConfirmDraft`,
//! `AllowFromNowOn`), a version switched to (`MakeLive`), made live (`InstallVersion`) and a
//! trial installed (`InstallTrial`). It draws no go-back, Card issue or extra room as an act yet.

use serde::Serialize;
use serde_json::Value;

use crate::keys::DeviceKey;
use crate::session::{KeptSession, KIFF_HOST, TAFS_CLOUD_HOST};
use crate::signed::Act;
use crate::signin::Answer;
use crate::words::WordBook;

/// Where an ask goes: KIFF's API.
pub const ASKS_PATH: &str = "/v1/me/asks";
/// The most an ask's body may hold (KIFF's `asks.MaxBody`).
pub const MAX_BODY: usize = 64 * 1024;
/// The most a whole ask may be, its body escaped in it (KIFF reads `asks.MaxBody` + 4 KB).
pub const MAX_ASK: usize = MAX_BODY + 4 * 1024;

/// The service a route is at, and so the host its url names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Kiff,
    Tafs,
}

impl Service {
    pub fn host(self) -> &'static str {
        match self {
            Service::Kiff => KIFF_HOST,
            Service::Tafs => TAFS_CLOUD_HOST,
        }
    }
}

/// One route, as KIFF lists it: `{name}` stands for one segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub service: Service,
    pub method: &'static str,
    pub path: &'static str,
}

const fn route(service: Service, method: &'static str, path: &'static str) -> Route {
    Route {
        service,
        method,
        path,
    }
}

/// KIFF's `asks.Askable`: the act routes a computer may ask its phone for.
pub const ASKABLE: [Route; 7] = [
    route(Service::Kiff, "POST", "/v1/me/agent-drafts/{id}/confirm"),
    route(Service::Kiff, "POST", "/v1/me/mandates"),
    route(Service::Kiff, "POST", "/v1/me/mandates/{id}/extra-room"),
    route(Service::Tafs, "POST", "/v1/tafs/{taf}/versions/{n}/switch"),
    route(Service::Tafs, "POST", "/v1/tafs/{taf}/versions/{n}/go-back"),
    route(Service::Tafs, "POST", "/v1/tafs/{taf}/versions/{n}/live"),
    route(Service::Tafs, "POST", "/v1/tafs/{taf}/trial/install"),
];

/// The highest version a phone reads (`vectors/asks-act.json`): an ask past it would wait unseen
/// until it expires.
pub const MAX_VERSION: u64 = 2_147_483_647;

/// KIFF's `asks.NeverAskable`: routes no ask names, whatever [`ASKABLE`] says.
pub const NEVER_ASKABLE: [Route; 18] = [
    route(Service::Kiff, "POST", "/v1/me/pairings"),
    route(Service::Kiff, "DELETE", "/v1/me/devices/{id}"),
    route(Service::Kiff, "POST", "/v1/me/devices/{id}/lift-ask-pause"),
    route(Service::Kiff, "POST", "/v1/me/device/approval-key"),
    route(Service::Kiff, "POST", "/v1/me/device/relink"),
    route(Service::Kiff, "POST", "/v1/me/passkeys"),
    route(Service::Kiff, "DELETE", "/v1/me/passkeys/{id}"),
    route(Service::Kiff, "POST", "/v1/keys"),
    route(Service::Kiff, "POST", "/v1/me/window"),
    route(Service::Kiff, "PUT", "/v1/groups/{id}/members/{subject}"),
    route(Service::Kiff, "POST", "/v1/agents/{id}/grants"),
    route(Service::Kiff, "PUT", "/v1/me/sign-in"),
    route(Service::Tafs, "POST", "/v1/me/data-export"),
    route(Service::Kiff, "POST", "/v1/me/delete"),
    route(Service::Kiff, "POST", "/v1/account-deletions"),
    route(Service::Tafs, "POST", "/v1/account/delete"),
    route(Service::Kiff, "POST", ASKS_PATH),
    route(Service::Kiff, "POST", "/v1/me/asks/{id}/decline"),
];

/// Whether `pattern` matches `path` segment by segment, as the phone that signs it reads one
/// (`vectors/asks-act.json`): `{n}` a version, a positive whole number written plainly (`3`, never
/// `03` or `0`), at most [`MAX_VERSION`]; any other `{name}` an id of URL-safe characters (letters, digits, `.`, `_`, `~`,
/// `-`), 1 to 128 of them.
fn matches(pattern: &str, path: &str) -> bool {
    let (p, q): (Vec<&str>, Vec<&str>) = (pattern.split('/').collect(), path.split('/').collect());
    p.len() == q.len()
        && p.iter().zip(&q).all(|(p, q)| match *p {
            "{n}" => {
                q.bytes().all(|b| b.is_ascii_digit())
                    && !q.starts_with('0')
                    && q.parse::<u64>().is_ok_and(|v| v <= MAX_VERSION)
            }
            _ if p.starts_with('{') && p.ends_with('}') => is_id(q),
            _ => p == q,
        })
}

/// An id as the phone reads one: 1 to 128 URL-safe characters (letters, digits, `.`, `_`, `~`, `-`).
pub fn is_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-'))
}

/// A path as KIFF takes one in an ask: under `/v1/`, with no escape, query, fragment, empty,
/// `.` or `..` segment, nothing a server would read as another path.
fn plain(path: &str) -> bool {
    path.starts_with("/v1/")
        && !path.contains(['%', '?', '#', '\\'])
        && path
            .split('/')
            .skip(1)
            .all(|s| !s.is_empty() && s != "." && s != "..")
}

/// A path with `~` written as itself: the escaping acts use writes it `%7E`, which KIFF refuses in
/// an ask (no `%`), though `~` is a character an id may hold and means the same in a path.
fn tilde_plain(path: &str) -> String {
    path.replace("%7E", "~").replace("%7e", "~")
}

/// The service an askable act's `method` and `path` go to, or None for anything KIFF won't take
/// as an ask.
pub fn askable(method: &str, path: &str) -> Option<Service> {
    if !plain(path) {
        return None;
    }
    let listed = |routes: &[Route]| {
        routes
            .iter()
            .find(|r| r.method == method && matches(r.path, path))
            .map(|r| r.service)
    };
    match (listed(&ASKABLE), listed(&NEVER_ASKABLE)) {
        (Some(service), None) => Some(service),
        _ => None,
    }
}

/// An ask's body, in this order.
#[derive(Serialize)]
struct Wire<'a> {
    method: &'a str,
    url: String,
    body: &'a str,
}

/// An ask: `POST /v1/me/asks`'s body, exactly an askable act's request. Only [`Ask::of_act`] and
/// [`Ask::of`] make one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    body: Vec<u8>,
}

/// The ask signed by the device key: its body and `KIFF-Device-Signature`'s value. Only
/// [`Ask::sign`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedAsk {
    body: Vec<u8>,
    header: String,
}

impl SignedAsk {
    /// What's sent to [`ASKS_PATH`].
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// `KIFF-Device-Signature`'s value over it.
    pub fn header(&self) -> &str {
        &self.header
    }
}

impl Ask {
    /// The ask for an act, its request as the act would send it: None for an act KIFF won't take
    /// as an ask, or one this computer draws no request for.
    pub fn of_act(act: &Act) -> Option<Ask> {
        match act {
            // The switch this computer doesn't begin itself (`Act::request` draws none): asked,
            // the phone begins it, with the body this computer would send.
            Act::MakeLive { taf, version } => Ask::of(
                "POST",
                &tilde_plain(&crate::versions::switch_path(taf, *version)),
                &crate::versions::switch_body(),
            ),
            _ => {
                let (method, path, body) = act.request()?;
                Ask::of(method, &tilde_plain(&path), &body)
            }
        }
    }

    /// The ask for one request: an askable route, a body of text no longer than [`MAX_BODY`], and
    /// the whole ask no longer than [`MAX_ASK`].
    pub fn of(method: &str, path: &str, body: &[u8]) -> Option<Ask> {
        let service = askable(method, path)?;
        if body.len() > MAX_BODY {
            return None;
        }
        let text = std::str::from_utf8(body).ok()?;
        let wire = Wire {
            method,
            url: format!("https://{}{path}", service.host()),
            body: text,
        };
        let body = serde_json::to_vec(&wire).ok()?;
        (body.len() <= MAX_ASK).then_some(Ask { body })
    }

    /// What's sent: `{"method","url","body"}`.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The ask signed by this computer's device key, with nothing asked of the person: the ask
    /// grants nothing until the phone signs. Only its bytes, only for `POST /v1/me/asks`.
    pub fn sign(&self, tenant: &str, key: &DeviceKey, signed_at: &str) -> Option<SignedAsk> {
        if tenant.is_empty() || signed_at.is_empty() {
            return None;
        }
        let message = crate::passkey::request_v1(tenant, "POST", ASKS_PATH, &self.body, signed_at);
        Some(SignedAsk {
            body: self.body.clone(),
            header: format!("t={signed_at},v1={}", key.sign_b64(&message)),
        })
    }
}

/// Whether this session may ask its phone: KIFF's `phone` on a computer added with a phone, with
/// a tenant and a device key to sign the ask.
pub fn may_ask(kept: &KeptSession) -> bool {
    kept.approval_mode.asks_phone()
        && kept.paired
        && kept.tenant.as_deref().is_some_and(|t| !t.is_empty())
        && kept.key().is_some()
}

/// Where an ask is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting on the phone.
    Open,
    /// The phone signed it: the act is the phone's to finish, not run from here.
    Done,
    /// The phone declined it.
    Declined,
    /// No one answered in time.
    Expired,
    /// Ended without the phone's answer (the phone removed, the act gone).
    Ended,
    /// A word this app doesn't know: shown as not known, never as done, and still waited on until
    /// the ask's end.
    NotKnown,
}

impl Status {
    pub fn of(word: &str) -> Status {
        match word {
            "open" => Status::Open,
            "done" => Status::Done,
            "declined" => Status::Declined,
            "expired" => Status::Expired,
            "ended" => Status::Ended,
            _ => Status::NotKnown,
        }
    }

    /// Whether the ask is over: done, declined, expired or ended. Open, or a word this app
    /// doesn't know, waits on until the ask's end.
    pub fn is_over(self) -> bool {
        !matches!(self, Status::Open | Status::NotKnown)
    }
}

/// KIFF's answer about an ask: its `201` once taken, and `GET /v1/me/asks/{id}` after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub status: Status,
    pub expires_at: String,
}

impl Asked {
    /// The ask's id, status and end, as KIFF said them. No id, no status or no end (a time) isn't
    /// KIFF's answer: KIFF always says when an ask ends, and a wait with no end would never stop.
    pub fn read(body: &[u8]) -> Option<Asked> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Some(Asked {
            id: text("id")?,
            status: Status::of(&text("status")?),
            expires_at: text("expires_at")
                .filter(|t| chrono::DateTime::parse_from_rfc3339(t).is_ok())?,
        })
    }

    /// The path to read this ask again, or none for an id the phone wouldn't read, or `.`/`..`:
    /// either could name another route.
    pub fn path(&self) -> Option<String> {
        (is_id(&self.id) && self.id != "." && self.id != "..")
            .then(|| format!("{ASKS_PATH}/{}", self.id))
    }
}

/// Why KIFF didn't take an ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// `409 ask_open`: one ask is already waiting on the phone.
    AskOpen,
    /// `403 asks_paused`: three asks declined or expired within an hour; the phone lifts it.
    Paused,
    /// `403 view_only`: KIFF reads this computer as view now (its phone removed).
    ViewOnly,
    /// `400 not_askable`: not an act a phone is asked for.
    NotAskable,
    /// `503 ask_unavailable`: try again.
    Unavailable,
    /// Anything else.
    Other,
}

impl Refused {
    pub fn read(status: u16, body: &[u8]) -> Refused {
        let word = serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned));
        match (status, word.as_deref()) {
            (409, Some("ask_open")) => Refused::AskOpen,
            (403, Some("asks_paused")) => Refused::Paused,
            (403, Some("view_only")) => Refused::ViewOnly,
            (400, Some("not_askable")) => Refused::NotAskable,
            (503, _) => Refused::Unavailable,
            _ => Refused::Other,
        }
    }
}

/// The calls an ask makes, the app's HTTP: KIFF's API, with the session's token.
pub trait Calls {
    /// The signed ask to KIFF's `POST /v1/me/asks`, `KIFF-Device-Signature` beside it.
    fn send(&mut self, signed: &SignedAsk) -> Result<Answer, String>;
    /// `GET` at KIFF of this path ([`Asked::path`]).
    fn read(&mut self, path: &str) -> Result<Answer, String>;
    /// A `signed_at` from every approval's clock, never repeated.
    fn signed_at(&mut self) -> String;
}

/// What sending an ask came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// KIFF took it: the phone has it, and this computer waits on it ([`check`]).
    Asked(Asked),
    /// KIFF didn't take it, and why.
    Refused(Refused),
    /// Nothing sent: this session may not ask ([`may_ask`]), or the act isn't one a phone is asked
    /// for.
    NotAsked,
    /// KIFF's `401`: the session ended.
    SignedOut,
    /// It didn't get there, or KIFF's answer wasn't one: in the app's words.
    Failed(String),
}

/// Asks the phone for `act`: the ask made from the act's own request ([`Ask::of_act`]), signed by
/// the device key with nothing asked of the person, and sent to KIFF. Nothing is sent for a
/// session that may not ask, or an act no phone is asked for.
pub fn ask(w: &WordBook, kept: &KeptSession, act: &Act, calls: &mut impl Calls) -> Sent {
    let (true, Some(tenant), Some(key), Some(ask)) = (
        may_ask(kept),
        kept.tenant.as_deref(),
        kept.key(),
        Ask::of_act(act),
    ) else {
        return Sent::NotAsked;
    };
    let Some(signed) = ask.sign(tenant, &key, &calls.signed_at()) else {
        return Sent::NotAsked;
    };
    let answer = match calls.send(&signed) {
        Ok(a) => a,
        Err(why) => return Sent::Failed(why),
    };
    match answer.status {
        401 => Sent::SignedOut,
        200..=299 => match Asked::read(&answer.body) {
            Some(asked) if asked.path().is_some() => Sent::Asked(asked),
            _ => Sent::Failed(unexpected(w)),
        },
        status => Sent::Refused(Refused::read(status, &answer.body)),
    }
}

/// What reading an ask again came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    /// Where the ask is now, as KIFF says ([`Status::is_over`] says whether to stop waiting).
    Now(Asked),
    /// KIFF's `401`: the session ended.
    SignedOut,
    /// It didn't get there, KIFF refused the read, or its answer was for another ask or none: in
    /// the app's words. The wait goes on until the ask's end; nothing is shown as done.
    Failed(String),
}

/// Reads `asked` again at KIFF (`GET /v1/me/asks/{id}`). An answer about another ask is no
/// answer.
pub fn check(w: &WordBook, asked: &Asked, calls: &mut impl Calls) -> Checked {
    let Some(path) = asked.path() else {
        return Checked::Failed(unexpected(w));
    };
    let answer = match calls.read(&path) {
        Ok(a) => a,
        Err(why) => return Checked::Failed(why),
    };
    match answer.status {
        401 => Checked::SignedOut,
        200..=299 => match Asked::read(&answer.body) {
            Some(now) if now.id == asked.id => Checked::Now(now),
            _ => Checked::Failed(unexpected(w)),
        },
        _ => Checked::Failed(
            crate::signin::refusal(&answer, Some(w))
                .words(w)
                .unwrap_or_default(),
        ),
    }
}

fn unexpected(w: &WordBook) -> String {
    w.line("kiff.kiff_did_not_answer_expected")
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
