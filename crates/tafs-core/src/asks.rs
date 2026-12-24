//! Asks (KIFF's `asks`, "Add this computer" with a phone): a computer whose key is in software,
//! added with a phone that still stands (KIFF's `phone`), approves nothing itself. Instead it asks
//! that phone to sign one act: it sends KIFF the act's exact request, `{method, url, body}`, and
//! the phone shows it, signs it, or declines. The phone's signature is what grants; the ask grants
//! nothing, so this computer's device key signs it with no security key's check, as it signs the
//! talks-first draft (`talks_first`).
//!
//! Only an act KIFF lists as askable is ever asked ([`ASKABLE`]: confirming a draft, issuing or
//! widening a Card, and tafs cloud's switch, live and trial install). [`Ask`] is made
//! only from such an act's own request ([`Ask::of_act`]), so nothing else can be asked from here:
//! no device, key, passkey, member, sign-in, data export, deletion or ask is ever in the list, and
//! those KIFF refuses whatever this computer sends ([`NEVER_ASKABLE`] is checked too). This
//! computer has acts for four of KIFF's six: a draft confirmed (`ConfirmDraft`,
//! `AllowFromNowOn`), a version switched to (`MakeLive`), made live (`InstallVersion`) and a
//! trial installed (`InstallTrial`). It draws no Card issue or extra room as an act yet. Going
//! back from a version is no ask: no phone draws it, so it's refused here.

use serde::Serialize;
use serde_json::Value;

use crate::go_on::GoOn;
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

/// KIFF's gateway, where Coach's tools batch goes (KIFF's `asks.Hosts.Gateway`).
pub const GATEWAY_HOST: &str = "mcp.kiff.dev";

/// planque, where a Coach connection's approve goes.
pub const PLANQUE_HOST: &str = "planque.kiff.dev";

/// The service a route is at, and so the host its url names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Kiff,
    Tafs,
    Gateway,
    /// planque, where a Coach connection is approved (KIFF's `asks.Hosts.Planque`).
    Planque,
}

impl Service {
    pub fn host(self) -> &'static str {
        match self {
            Service::Kiff => KIFF_HOST,
            Service::Tafs => TAFS_CLOUD_HOST,
            Service::Gateway => GATEWAY_HOST,
            Service::Planque => PLANQUE_HOST,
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

/// The act routes a computer may ask its phone for: KIFF's `asks.Askable`, less going back from a
/// version, which no phone draws.
pub const ASKABLE: [Route; 9] = [
    route(Service::Kiff, "POST", "/v1/me/agent-drafts/{id}/confirm"),
    route(Service::Kiff, "POST", "/v1/me/mandates"),
    route(Service::Kiff, "POST", "/v1/me/mandates/{id}/extra-room"),
    route(Service::Kiff, "POST", APPROVE_ONCE),
    route(Service::Tafs, "POST", "/v1/tafs/{taf}/versions/{n}/switch"),
    route(Service::Tafs, "POST", "/v1/tafs/{taf}/versions/{n}/live"),
    route(Service::Tafs, "POST", "/v1/tafs/{taf}/trial/install"),
    // Coach's tools step: only the control server's tools ([`batch_askable`]).
    route(Service::Gateway, "POST", BATCH),
    // A Coach connection's approval at planque: one of the account's grants, its body the approve
    // this computer showed, hashes only ([`grant_approve_askable`]).
    route(Service::Planque, "POST", GRANT_APPROVE),
];

/// planque's approve of a grant.
const GRANT_APPROVE: &str = "/v1/accounts/{tenant}/grants/{id}/approve";

/// Coach's tools batch at KIFF's gateway.
const BATCH: &str = "/v1/connections/batch";

/// Approving a held call once: askable only with no body ([`NO_BODY`]).
const APPROVE_ONCE: &str = "/v1/me/card-exceptions/{id}/approve-once";

/// The askable routes asked with no body, zero bytes: approving a held call once. The phone reads
/// the held call itself and signs its own `kiff.answer.v1` over KIFF's record, so the ask names the
/// hold and never carries its words or this computer's. KIFF refuses one with any body, `{}`,
/// `null` and white space included.
pub const NO_BODY: [Route; 1] = [route(Service::Kiff, "POST", APPROVE_ONCE)];

/// The highest version a phone reads (`vectors/asks-act.json`): an ask past it would wait unseen
/// until it expires.
pub const MAX_VERSION: u64 = 2_147_483_647;

/// KIFF's `asks.NeverAskable`: routes no ask names, whatever [`ASKABLE`] says.
pub const NEVER_ASKABLE: [Route; 22] = [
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
    route(
        Service::Kiff,
        "POST",
        "/v1/me/card-exceptions/{id}/change-card",
    ),
    route(
        Service::Kiff,
        "POST",
        "/v1/me/card-exceptions/{id}/allow-draft",
    ),
    route(Service::Kiff, "GET", "/v1/me/card-exceptions/{id}"),
    // A draft's submit: with Cards in it, the phone's submit would issue them, so this computer
    // would be composing Cards the phone issues in one signature. It submits the draft itself
    // and asks for its confirm.
    route(Service::Kiff, "POST", "/v1/me/agent-drafts"),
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

/// KIFF's `asks.BatchAskable`: a tools batch is asked only as the control server's own tools,
/// every connection `"control": true` (the JSON value, never a string), at least one, with no key
/// written twice anywhere and nothing after it. KIFF's gateway then connects only the platform's
/// own control servers.
pub fn batch_askable(body: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(body) else {
        return false;
    };
    if serde_json::from_str::<OnceEach>(text).is_err() {
        return false;
    }
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let Some(cs) = v.get("connections").and_then(Value::as_array) else {
        return false;
    };
    !cs.is_empty()
        && cs
            .iter()
            .all(|c| c.get("control") == Some(&Value::Bool(true)))
}

/// One JSON value with no object key written twice, at any depth: read as KIFF's
/// `noRepeatedKeys` reads a batch, where a reader keeping the last of two `control`s would see
/// another batch than one keeping the first.
struct OnceEach;

impl<'de> serde::Deserialize<'de> for OnceEach {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(OnceEachVisitor)
    }
}

struct OnceEachVisitor;

impl<'de> serde::de::Visitor<'de> for OnceEachVisitor {
    type Value = OnceEach;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a JSON value with each key once")
    }
    fn visit_bool<E>(self, _: bool) -> Result<OnceEach, E> {
        Ok(OnceEach)
    }
    fn visit_i64<E>(self, _: i64) -> Result<OnceEach, E> {
        Ok(OnceEach)
    }
    fn visit_u64<E>(self, _: u64) -> Result<OnceEach, E> {
        Ok(OnceEach)
    }
    fn visit_f64<E>(self, _: f64) -> Result<OnceEach, E> {
        Ok(OnceEach)
    }
    fn visit_str<E>(self, _: &str) -> Result<OnceEach, E> {
        Ok(OnceEach)
    }
    fn visit_unit<E>(self) -> Result<OnceEach, E> {
        Ok(OnceEach)
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<OnceEach, A::Error> {
        while seq.next_element::<OnceEach>()?.is_some() {}
        Ok(OnceEach)
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<OnceEach, A::Error> {
        let mut seen = std::collections::HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key) {
                return Err(serde::de::Error::custom("a key written twice"));
            }
            map.next_value::<OnceEach>()?;
        }
        Ok(OnceEach)
    }
}

/// Whether `method` and `path` are planque's approve of a grant, asked only as
/// [`grant_approve_askable`].
pub fn is_grant_approve(method: &str, path: &str) -> bool {
    method == "POST" && matches(GRANT_APPROVE, path)
}

/// The approve this computer asks the phone for, in its JCS bytes: `{"digest":…}`, with
/// `"kiff_profile":{"profile_sha256":…}` for a grant that carries a profile, no white space. A
/// profile's words are in the phone's own language, so their hash is the phone's to add when it
/// signs: this computer never sends one. None when a hash isn't 64 lowercase hex. Its values are
/// hex, so nothing in it is escaped.
pub fn grant_approve_body(digest: &str, profile_sha256: Option<&str>) -> Option<Vec<u8>> {
    if !hex_sha256(digest) || profile_sha256.is_some_and(|p| !hex_sha256(p)) {
        return None;
    }
    let mut text = format!("{{\"digest\":\"{digest}\"");
    if let Some(p) = profile_sha256 {
        text += &format!(",\"kiff_profile\":{{\"profile_sha256\":\"{p}\"}}");
    }
    text.push('}');
    Some(text.into_bytes())
}

/// KIFF's `asks.GrantApproveAskable`: a grant's approve asked of the phone names one of `tenant`'s
/// grants by planque's id shape (`grt_` and 16 base64url characters), and its body is the approve
/// this computer showed and nothing else, `{digest, kiff_profile?: {profile_sha256}}`, in its JCS
/// bytes ([`grant_approve_body`]). Hashes only, so this computer can't show the phone words of its
/// own.
/// Any other form of the same values KIFF refuses as not askable, since the phone rebuilds these
/// bytes and signs only when they're the same.
pub fn grant_approve_askable(path: &str, tenant: &str, body: &[u8]) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() != 7
        || tenant.is_empty()
        || parts[3] != tenant
        || !is_grant_id(parts[5])
        || !is_grant_approve("POST", path)
    {
        return false;
    }
    let Ok(text) = std::str::from_utf8(body) else {
        return false;
    };
    if serde_json::from_str::<OnceEach>(text).is_err() {
        return false;
    }
    let Ok(Value::Object(o)) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    if o.keys().any(|k| k != "digest" && k != "kiff_profile") {
        return false;
    }
    let Some(digest) = o.get("digest").and_then(Value::as_str) else {
        return false;
    };
    let profile = match o.get("kiff_profile") {
        None => None,
        Some(Value::Object(p)) => {
            if p.keys().any(|k| k != "profile_sha256") {
                return false;
            }
            let Some(h) = p.get("profile_sha256").and_then(Value::as_str) else {
                return false;
            };
            Some(h.to_owned())
        }
        Some(_) => return false,
    };
    grant_approve_body(digest, profile.as_deref()).is_some_and(|canonical| canonical == body)
}

/// planque's grant id: `grt_` and 16 base64url characters.
pub fn is_grant_id(id: &str) -> bool {
    id.len() == 20
        && id.strip_prefix("grt_").is_some_and(|rest| {
            rest.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        })
}

fn hex_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Whether `method` and `path` are an askable route asked only with no body ([`NO_BODY`]).
pub fn asked_with_no_body(method: &str, path: &str) -> bool {
    NO_BODY
        .iter()
        .any(|r| r.method == method && matches(r.path, path))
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

/// An act's request as its ask names it, with KIFF's `~` spelled plain: None for an act KIFF won't
/// take as an ask, or one this computer draws no request for.
fn request_of(act: &Act) -> Option<(&'static str, String, Vec<u8>)> {
    match act {
        // Approving a held call once is asked with no body: the phone reads the hold itself and
        // signs its own answer, never this computer's.
        Act::ApproveOnce { .. } => {
            let (method, path) = act.route();
            Some((method, tilde_plain(&path), vec![]))
        }
        // The switch this computer doesn't begin itself (`Act::request` draws none): asked, the
        // phone begins it, with the body this computer would send.
        Act::MakeLive { taf, version } => Some((
            "POST",
            tilde_plain(&crate::versions::switch_path(taf, *version)),
            crate::versions::switch_body(),
        )),
        _ => {
            let (method, path, body) = act.request()?;
            Some((method, tilde_plain(&path), body))
        }
    }
}

impl Ask {
    /// The ask for an act, its request as the act would send it: None for one this computer draws no request for, or whose
    /// path KIFF reads as none. Whether it may be asked for is KIFF's to say, with its answer ([`GoOn`]): no list stands here.
    pub fn of_act(act: &Act) -> Option<Ask> {
        let (method, path, body) = request_of(act)?;
        let service = if act.at_cloud() {
            Service::Tafs
        } else {
            Service::Kiff
        };
        plain(&path).then(|| Ask::to(service, method, &path, &body))?
    }

    /// The ask for one request: an askable route, a body of text no longer than [`MAX_BODY`], and
    /// the whole ask no longer than [`MAX_ASK`].
    pub fn of(method: &str, path: &str, body: &[u8]) -> Option<Ask> {
        let service = askable(method, path)?;
        if body.len() > MAX_BODY || (!body.is_empty() && asked_with_no_body(method, path)) {
            return None;
        }
        if method == "POST" && path == BATCH && !batch_askable(body) {
            return None;
        }
        // A grant's approve names its tenant in the path: [`ask_grant`] holds it to the session's
        // own.
        if is_grant_approve(method, path)
            && !grant_approve_askable(path, path.split('/').nth(3).unwrap_or(""), body)
        {
            return None;
        }
        Ask::to(service, method, path, body)
    }

    /// The ask itself: a body of text no longer than [`MAX_BODY`], and the whole no longer than [`MAX_ASK`].
    fn to(service: Service, method: &str, path: &str, body: &[u8]) -> Option<Ask> {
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

/// Whether this session may ask its phone: a paired computer, with a tenant and a device key to
/// sign the ask, whatever its mode. Who may ask is KIFF's: the phone that paired this computer (the
/// pairing's `approved_by`), or `403 no_phone_to_ask`.
pub fn may_ask(kept: &KeptSession) -> bool {
    kept.paired && kept.tenant.as_deref().is_some_and(|t| !t.is_empty()) && kept.key().is_some()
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
    /// This computer's Cancel.
    Cancelled,
    /// A Coach connection's ask its phone ended because the grant changed after this computer
    /// showed it: the owner declined nothing, so it's no miss.
    Stale,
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
            "cancelled" => Status::Cancelled,
            "stale" => Status::Stale,
            _ => Status::NotKnown,
        }
    }

    /// Whether the ask is over: done, declined, expired, ended, cancelled or stale. Open, or a word this app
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
    /// KIFF's `phone_name`, words a phone chose, as drawn ([`phone_name`]); empty when KIFF sent
    /// none.
    pub phone_name: String,
}

/// The most of the phone's name drawn, in characters (a device name's limit), then an ellipsis.
pub const PHONE_NAME_LIMIT: usize = 64;

/// A phone's name as drawn: each hidden code point dropped ([`crate::buying::shown`]) and capped
/// at [`PHONE_NAME_LIMIT`]. A name with nothing left once cleaned is no name, so the lines take
/// their nameless words ("your phone"), never `buying::shown`'s "?".
pub fn phone_name(name: &str) -> String {
    let shown = crate::buying::shown(name);
    // `shown` says "?" for a name it emptied; a phone named "?" keeps it.
    if shown == "?" && name.trim() != "?" {
        return String::new();
    }
    if shown.chars().count() > PHONE_NAME_LIMIT {
        shown.chars().take(PHONE_NAME_LIMIT).chain(['…']).collect()
    } else {
        shown
    }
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
            phone_name: v
                .get("phone_name")
                .and_then(Value::as_str)
                .map(phone_name)
                .unwrap_or_default(),
        })
    }

    /// The path to read this ask again, or none for an id the phone wouldn't read, or `.`/`..`:
    /// either could name another route.
    pub fn path(&self) -> Option<String> {
        (is_id(&self.id) && self.id != "." && self.id != "..")
            .then(|| format!("{ASKS_PATH}/{}", self.id))
    }

    /// The path to cancel this ask (`POST /v1/me/asks/{id}/cancel`), or none for an id that would
    /// name another route.
    pub fn cancel_path(&self) -> Option<String> {
        self.path().map(|p| format!("{p}/cancel"))
    }
}

/// Why KIFF didn't take an ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// `409 ask_open`: one ask is already waiting on the phone.
    AskOpen,
    /// `403 asks_paused`: three asks declined, expired or cancelled within an hour; the phone lifts
    /// it.
    Paused,
    /// `403 view_only`: KIFF reads this computer as view now (its phone removed).
    ViewOnly,
    /// `400 not_askable`: not an act a phone is asked for, and KIFF doesn't say how it's done.
    NotAskable,
    /// The same, and KIFF says how it's done: on the phone, on a phone whose app doesn't show it yet, or with this
    /// computer's own key.
    GoesOn(GoOn),
    /// `403 no_phone_to_ask`: no phone paired this computer (another computer did, or its phone
    /// is gone).
    NoPhone,
    /// `429 asks_stale`: five of this computer's asks went stale within the hour (what it asked
    /// about kept changing). It can ask again an hour after the first of them.
    StaleCapped,
    /// `503 ask_unavailable`: try again.
    Unavailable,
    /// Anything else.
    Other,
}

impl Refused {
    pub fn read(status: u16, body: &[u8]) -> Refused {
        let word_on = GoOn::read(&Answer {
            status,
            body: body.to_vec(),
        });
        let word = serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned));
        match (status, word.as_deref()) {
            (409, Some("ask_open")) => Refused::AskOpen,
            (403, Some("asks_paused")) => Refused::Paused,
            (403, Some("view_only")) => Refused::ViewOnly,
            (403, Some("no_phone_to_ask")) => Refused::NoPhone,
            // An ask is what was just refused: "ask" is no way on.
            (400, Some("not_askable")) => match word_on {
                Some(GoOn::Ask) | None => Refused::NotAskable,
                Some(GoOn::AddPhone) => Refused::NoPhone,
                Some(on) => Refused::GoesOn(on),
            },
            (429, Some("asks_stale")) => Refused::StaleCapped,
            (503, _) => Refused::Unavailable,
            _ => Refused::Other,
        }
    }

    /// The phone KIFF names in a pause (`403 asks_paused`'s `phone_name`), drawn as an ask's
    /// ([`phone_name`]); empty for any other refusal, or when KIFF named none.
    pub fn phone(status: u16, body: &[u8]) -> String {
        if Refused::read(status, body) != Refused::Paused {
            return String::new();
        }
        serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|v| v.get("phone_name").and_then(Value::as_str).map(phone_name))
            .unwrap_or_default()
    }
}

/// The calls an ask makes, the app's HTTP: KIFF's API, with the session's token.
pub trait Calls {
    /// The signed ask to KIFF's `POST /v1/me/asks`, `KIFF-Device-Signature` beside it.
    fn send(&mut self, signed: &SignedAsk) -> Result<Answer, String>;
    /// `GET` at KIFF of this path ([`Asked::path`]).
    fn read(&mut self, path: &str) -> Result<Answer, String>;
    /// `POST` at KIFF of this path ([`Asked::cancel_path`]) with no body,
    /// `KIFF-Device-Signature` (`header`) beside it.
    fn cancel(&mut self, path: &str, header: &str) -> Result<Answer, String>;
    /// A `signed_at` from every approval's clock, never repeated.
    fn signed_at(&mut self) -> String;
}

/// What sending an ask came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// KIFF took it: the phone has it, and this computer waits on it ([`check`]).
    Asked(Asked),
    /// KIFF didn't take it, and why, with the phone it named in a pause ([`Refused::phone`]).
    Refused(Refused, String),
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
    match Ask::of_act(act) {
        Some(ask) => send(w, kept, &ask, calls),
        None => Sent::NotAsked,
    }
}

/// planque's approve of `grant` on `tenant`'s account: the path an ask for it names.
pub fn grant_approve_path(tenant: &str, grant: &str) -> String {
    GRANT_APPROVE
        .replace("{tenant}", tenant)
        .replace("{id}", grant)
}

/// Asks the phone for Coach's tools batch, its bytes exactly as tafs cloud served them
/// (`CoachTools::phone_batch`): the phone sends it itself, with its own draft for a pair.
/// Nothing is sent for a session that may not ask, or a batch KIFF wouldn't take as an ask.
pub fn ask_batch(w: &WordBook, kept: &KeptSession, batch: &[u8], calls: &mut impl Calls) -> Sent {
    ask_for(w, kept, "POST", BATCH, batch, calls)
}

/// Asks the phone for planque's approve of one of this account's grants (`path`), its body the
/// approve this computer showed ([`grant_approve_body`]). Nothing is sent for another account's
/// grant, or a body KIFF wouldn't take ([`grant_approve_askable`]).
pub fn ask_grant(
    w: &WordBook,
    kept: &KeptSession,
    path: &str,
    body: &[u8],
    calls: &mut impl Calls,
) -> Sent {
    if !is_grant_approve("POST", path) {
        return Sent::NotAsked;
    }
    ask_for(w, kept, "POST", path, body, calls)
}

/// Every ask is sent here: a grant's approve, whatever asked for it, only for one of the session's
/// own account's grants, with the body KIFF takes ([`grant_approve_askable`]), before anything
/// is signed.
fn ask_for(
    w: &WordBook,
    kept: &KeptSession,
    method: &str,
    path: &str,
    body: &[u8],
    calls: &mut impl Calls,
) -> Sent {
    let tenant = kept.tenant.as_deref().unwrap_or("");
    if is_grant_approve(method, path) && !grant_approve_askable(path, tenant, body) {
        return Sent::NotAsked;
    }
    match Ask::of(method, path, body) {
        Some(ask) => send(w, kept, &ask, calls),
        None => Sent::NotAsked,
    }
}

/// `ask` signed and sent, for a session that may ask ([`may_ask`]).
fn send(w: &WordBook, kept: &KeptSession, ask: &Ask, calls: &mut impl Calls) -> Sent {
    let (true, Some(tenant), Some(key)) = (may_ask(kept), kept.tenant.as_deref(), kept.key())
    else {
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
        status => Sent::Refused(
            Refused::read(status, &answer.body),
            Refused::phone(status, &answer.body),
        ),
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

/// This computer's Cancel (`POST /v1/me/asks/{id}/cancel`), signed by the device key with no
/// body: KIFF ends the ask as `cancelled` and counts it as a miss. Refused (`409 ask_not_open`: it
/// ended on the phone first), or answered about another ask, it's no cancel, and the computer reads
/// the ask again for how it ended.
pub fn cancel(w: &WordBook, kept: &KeptSession, asked: &Asked, calls: &mut impl Calls) -> Checked {
    let (true, Some(tenant), Some(key), Some(path)) = (
        may_ask(kept),
        kept.tenant.as_deref(),
        kept.key(),
        asked.cancel_path(),
    ) else {
        return Checked::Failed(unexpected(w));
    };
    let at = calls.signed_at();
    if at.is_empty() {
        return Checked::Failed(unexpected(w));
    }
    let message = crate::passkey::request_v1(tenant, "POST", &path, &[], &at);
    let header = format!("t={at},v1={}", key.sign_b64(&message));
    let answer = match calls.cancel(&path, &header) {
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

/// The time left to `asked`'s end as minutes and seconds (`4:12`), the seconds rounded down,
/// never below `0:00` and never past the ask's 5 minutes. None for an end that isn't a time.
pub fn left(asked: &Asked, now: chrono::DateTime<chrono::Utc>) -> Option<String> {
    let end = chrono::DateTime::parse_from_rfc3339(&asked.expires_at).ok()?;
    let ms = (end.timestamp_millis() - now.timestamp_millis()).clamp(0, 5 * 60 * 1000);
    let seconds = ms / 1000;
    Some(format!("{}:{:02}", seconds / 60, seconds % 60))
}

/// How long past its end an ask KIFF still says is open is waited on: past it, the card says no
/// answer came, whatever the last read said (a read that failed for the last minute included).
pub const GRACE_SECONDS: i64 = 30;

/// Whether `asked`, still open by KIFF's last word, is past its end and [`GRACE_SECONDS`] at
/// `now`, its end never later than 5 minutes ahead. An end that isn't a time is never past.
pub fn past_grace(asked: &Asked, now: chrono::DateTime<chrono::Utc>) -> bool {
    chrono::DateTime::parse_from_rfc3339(&asked.expires_at).is_ok_and(|end| {
        now.timestamp() >= end.timestamp().min(now.timestamp() + 5 * 60) + GRACE_SECONDS
    })
}

/// "This device can't approve. Approve on another device signed in to your account."
const CANT_APPROVE: &str = "approval.device_can_not_approve_approve";

/// The line for an ask that ended: approved, declined, no answer (expired), or, a device gone,
/// that this computer can't approve. None while it's open, after this computer's own Cancel (the
/// item goes back to its Send, still held), or for a word this app doesn't know.
pub fn end_key(status: Status) -> Option<&'static str> {
    match status {
        Status::Done => Some("approval.ask_approved_on"),
        Status::Declined => Some("approval.ask_declined_on"),
        Status::Expired => Some("approval.ask_no_answer"),
        Status::Ended => Some(CANT_APPROVE),
        // The grant changed while it waited: nothing was signed, and Ask again shows the new one.
        Status::Stale => Some("approval.ask_stale"),
        Status::Open | Status::Cancelled | Status::NotKnown => None,
    }
}

/// Whether "Ask again" follows the end: after a decline, no answer, or a change while it waited
/// (stale) only.
pub fn offers_again(status: Status) -> bool {
    matches!(status, Status::Declined | Status::Expired | Status::Stale)
}

/// The line for an ask KIFF didn't take, where it has its own: a pause, which only the phone
/// lifts (no Ask again), or no phone to ask.
pub fn refused_key(refused: Refused) -> Option<&'static str> {
    match refused {
        Refused::Paused => Some("approval.ask_paused"),
        Refused::NoPhone => Some(CANT_APPROVE),
        _ => None,
    }
}

/// The lines that name the phone (`{device}`), each with its own whole line for a phone KIFF sends
/// no name for (`<key>_unnamed`, "your phone"), since the ask only goes to the phone this computer
/// pairs with.
const NAMES_PHONE: [&str; 6] = [
    "approval.sent_to_device",
    "approval.ask_approved_on",
    "approval.ask_declined_on",
    "approval.ask_no_answer",
    "approval.ask_paused",
    "approval.ask_stale",
];

/// `key`'s line for `phone`: with KIFF's name in it, or, with none, the line's own nameless one.
/// "A device" (`settings.devices.unnamed`) is never put into a sentence.
fn phone_line(w: &WordBook, key: &str, phone: &str) -> Option<String> {
    if phone.is_empty() && NAMES_PHONE.contains(&key) {
        return w.line(&format!("{key}_unnamed")).ok();
    }
    w.get(key, &[("device", phone)]).ok()
}

/// A held call's ask, as Needs you keeps it while this computer can't approve: being sent, KIFF's
/// ask once it took it (open, then how it ended), why KIFF didn't take it (with the phone it
/// named in a pause), or that it didn't get there (in the app's words).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldAsk {
    Sending,
    Asked(Asked),
    Refused(Refused, String),
    Failed(String),
    /// Past its end, and the last read of it didn't get through (why, in the app's words): it may have been approved, so
    /// nothing says that no answer came.
    Unread(Asked, String),
}

/// What the card shows for its ask: a line (who it went to, or how it ended), the countdown under
/// it, and which buttons stand: "Approve once" that sends it (`asks`, off while
/// `busy`), Cancel while it's open, and "Ask again" after a decline or no answer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shown {
    pub line: Option<String>,
    pub wait: Option<String>,
    pub asks: bool,
    pub busy: bool,
    pub cancel: bool,
    pub ask_again: bool,
    /// Reads the same ask once more; it sends none.
    pub check_again: bool,
    /// The phone's yes: said as done.
    pub approved: bool,
    /// The ask went, or KIFF won't take one: its line stands in the buttons' place.
    pub in_place: bool,
}

/// The card's ask lines in `w`'s words at `now`. No ask, or this computer's own Cancel: the button
/// that asks, as before. Open: "Sent to {device}. Approve it there." and the time left, with
/// Cancel. Ended: its line ([`end_key`]), with "Ask again" only where [`offers_again`]. Refused:
/// KIFF's pause or no phone in its own words, with no way to ask again from here; anything else
/// KIFF refused (an act it doesn't take as an ask today included: the computer isn't why), or an ask that didn't get there, says it didn't go through, and the button asks
/// again.
pub fn shown(w: &WordBook, ask: Option<&HeldAsk>, now: chrono::DateTime<chrono::Utc>) -> Shown {
    shown_for(w, ask, now, None)
}

/// [`shown`] for any act pressed on its own screen. Where KIFF says that it isn't asked for, the line says where it's done,
/// and nothing offers to ask again: the same press would be refused again.
pub fn shown_act(
    w: &WordBook,
    ask: Option<&HeldAsk>,
    now: chrono::DateTime<chrono::Utc>,
    act: &Act,
) -> Shown {
    let line = match ask {
        Some(HeldAsk::Refused(Refused::GoesOn(on), _)) => w
            .line(act.place_key())
            .and_then(|place| on.line(w, &place))
            .ok()
            .flatten()
            .or_else(|| w.line(CANT_APPROVE).ok()),
        Some(HeldAsk::Refused(Refused::NotAskable, _)) => w.line(CANT_APPROVE).ok(),
        _ => {
            let approve = w.line("approval.approve").ok();
            return shown_for(w, ask, now, approve.as_deref());
        }
    };
    Shown {
        line,
        ..Shown::default()
    }
}

/// [`shown`] for a button that asks with other words than "Approve once" (`what`, Coach's tools
/// step's Give): the line when it didn't go through names it.
pub fn shown_for(
    w: &WordBook,
    ask: Option<&HeldAsk>,
    now: chrono::DateTime<chrono::Utc>,
    what: Option<&str>,
) -> Shown {
    let asks = Shown {
        asks: true,
        ..Shown::default()
    };
    match ask {
        None => asks,
        Some(HeldAsk::Sending) => Shown { busy: true, ..asks },
        Some(HeldAsk::Asked(asked)) => {
            let phone = asked.phone_name.as_str();
            if asked.status == Status::Cancelled {
                return asks;
            }
            // Open past its end and the grace: no answer came, as KIFF's own expiry says it.
            let status = if !asked.status.is_over() && past_grace(asked, now) {
                Status::Expired
            } else {
                asked.status
            };
            if !status.is_over() {
                return Shown {
                    line: phone_line(w, "approval.sent_to_device", phone),
                    wait: left(asked, now)
                        .and_then(|t| w.get("approval.ask_wait_left", &[("time", &t)]).ok()),
                    cancel: true,
                    in_place: true,
                    ..Shown::default()
                };
            }
            Shown {
                line: end_key(status).and_then(|k| phone_line(w, k, phone)),
                ask_again: offers_again(status),
                approved: status == Status::Done,
                // Ended with no answer to come and none to ask for: the card's own buttons are what's left.
                in_place: status != Status::Ended,
                ..Shown::default()
            }
        }
        Some(HeldAsk::Refused(refused, phone)) => match refused_key(*refused) {
            Some(key) => Shown {
                line: phone_line(w, key, phone),
                ..Shown::default()
            },
            None if *refused == Refused::ViewOnly => Shown {
                line: w.line(CANT_APPROVE).ok(),
                ..Shown::default()
            },
            None => Shown {
                line: didnt_go(w, "", what),
                ..asks
            },
        },
        Some(HeldAsk::Failed(why)) => Shown {
            line: didnt_go(w, why, what),
            ..asks
        },
        Some(HeldAsk::Unread(_, why)) => Shown {
            line: w
                .get("needs_you.request_not_read", &[("why", why)])
                .ok()
                .map(|l| l.trim_end().to_string()),
            check_again: true,
            in_place: true,
            ..Shown::default()
        },
    }
}

/// "“Approve once” didn't go through. {why}", trimmed when there's no why.
fn didnt_go(w: &WordBook, why: &str, what: Option<&str>) -> Option<String> {
    let what = match what {
        Some(what) => what.to_string(),
        None => w.line("needs_you.approve_once").ok()?,
    };
    w.get("common.didnt_go_through", &[("what", &what), ("why", why)])
        .ok()
        .map(|l| l.trim_end().to_string())
}

fn unexpected(w: &WordBook) -> String {
    w.line("kiff.kiff_did_not_answer_expected")
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
