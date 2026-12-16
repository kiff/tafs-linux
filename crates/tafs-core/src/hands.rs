//! What a taf handed its owner in planque's hosted browser, as tafs cloud's Home lists it
//! (kiff/tafs `runtime/src/cloud/hands.ts`), and planque's answers to the person's asks on it:
//!
//! - **Your turn** (`your_turns`, `handsOf`): a step the person does in planque's live view, opened
//!   with Open, or puts off with Not now.
//! - **Held sends** (`held_sends`, `heldSendsOf`): a send planque held. One handed to the person
//!   (`send`) shows what it would send in its view and is sent exactly as held with Send it, or not;
//!   one that couldn't be shown (`send_not_shown`) was never sent and is only said, with OK.
//!
//! Each ask is signed by this device (planque's `server.go`): Open,
//! `POST /v1/accounts/{tenant}/grants/{grant}/hands/{hand}/view` with `{}`; Send it, `…/send` with
//! the digest its view showed (`{digest, nonce}`); Not now, or OK on a notice, `…/decline` with `{}`.

use serde_json::Value;

use crate::access::path_part;
use crate::browser_ways::shown;
use crate::planque::{grants_path, is_planque};
use crate::signin::plain_words;
use crate::words::WordBook;

/// At most this many of each are read, as tafs cloud lists them: a hand lapses in ten minutes, so
/// more is something gone wrong.
pub const MAX: usize = 20;

/// The longest digest planque takes.
pub const MAX_DIGEST: usize = 128;

/// Where planque keeps its views: a view anywhere else on planque isn't opened.
pub const VIEW_PATH: &str = "/browser/view/";

/// Open's and Not now's body, exactly: what the device signs.
pub const EMPTY: &[u8] = b"{}";

/// Every word on a "Your turn" row is tafs cloud's, in the person's language, the taf's ask
/// quoted in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YourTurnWords {
    pub title: String,
    pub ask: String,
    pub until: String,
    pub open: String,
    pub not_now: String,
}

/// A step a taf handed its owner. `grant` and `hand` are what the device signs both asks with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YourTurn {
    pub grant: String,
    pub hand: String,
    pub site: String,
    pub since: String,
    pub expires: String,
    pub taf_id: String,
    pub taf_name: String,
    pub words: YourTurnWords,
}

/// What a held send is: one handed to the person to send, or one that couldn't be shown, said once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldSendKind {
    Send,
    NotShown,
}

/// Every word on a held send is tafs cloud's: a send has Open and Not now, a notice OK alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldSendWords {
    pub title: String,
    pub line: String,
    pub until: Option<String>,
    pub open: Option<String>,
    pub not_now: Option<String>,
    pub ok: Option<String>,
}

/// A send planque held. `to` is the host the request goes to, which is what the person is asked
/// about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldSend {
    pub grant: String,
    pub hand: String,
    pub kind: HeldSendKind,
    pub to: String,
    pub site: String,
    pub since: String,
    pub expires: String,
    pub taf_id: String,
    pub taf_name: String,
    pub words: HeldSendWords,
}

impl HeldSend {
    /// Only a handed send can be opened and sent; a notice is acknowledged.
    pub fn can_send(&self) -> bool {
        self.kind == HeldSendKind::Send
    }
}

/// An id planque gives a grant or a hand: letters, digits and `_ . : -`, at most 128.
fn id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

/// A host name as planque writes `to`: lowercase labels joined by dots, two at least, never a
/// link.
fn host(s: &str) -> bool {
    s.len() <= 253
        && s.split('.').count() >= 2
        && s.split('.').all(|l| {
            !l.is_empty()
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?.as_str()
}

/// tafs cloud's words: shown, trimmed, none when blank.
fn said(v: &Value, key: &str) -> Option<String> {
    text(v, key).and_then(shown).map(|s| s.trim().to_string())
}

fn object<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|o| o.is_object())
}

fn list<'a>(home: &'a Value, key: &str) -> &'a [Value] {
    home.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// Home's `your_turns`, oldest first. None, null or anything not a list is none. Each one is read
/// alone, and one with no grant or hand that reads as an id, no taf, or no title, Open or Not now
/// to draw is left out.
pub fn your_turns(home: &Value) -> Vec<YourTurn> {
    your_turns_list(home.get("your_turns").unwrap_or(&Value::Null))
}

/// `your_turns` itself: none when it isn't a list.
pub fn your_turns_list(items: &Value) -> Vec<YourTurn> {
    let mut turns: Vec<YourTurn> = items
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .take(MAX)
        .filter_map(your_turn)
        .collect();
    turns.sort_by(|a, b| a.since.cmp(&b.since));
    turns
}

fn your_turn(t: &Value) -> Option<YourTurn> {
    let grant = text(t, "grant").filter(|g| id(g))?;
    let hand = text(t, "hand").filter(|h| id(h))?;
    let taf = object(t, "taf")?;
    let taf_id = text(taf, "id").filter(|i| !i.is_empty())?;
    let w = object(t, "words")?;
    Some(YourTurn {
        grant: grant.to_string(),
        hand: hand.to_string(),
        site: text(t, "site").unwrap_or_default().to_string(),
        since: text(t, "since").unwrap_or_default().to_string(),
        expires: text(t, "expires").unwrap_or_default().to_string(),
        taf_id: taf_id.to_string(),
        taf_name: text(taf, "name").unwrap_or_default().to_string(),
        words: YourTurnWords {
            title: said(w, "title")?,
            ask: said(w, "ask").unwrap_or_default(),
            until: said(w, "until").unwrap_or_default(),
            open: said(w, "open")?,
            not_now: said(w, "not_now")?,
        },
    })
}

/// Home's `held_sends`, oldest first. None, null or anything not a list is none. Each one is read
/// alone, and one that is malformed is left out, never drawn: a kind this doesn't know, an id or
/// host that doesn't read as one, no taf, or missing the words its kind is drawn with (a send's
/// title, line, Open and Not now; a notice's title, line and OK).
pub fn held_sends(home: &Value) -> Vec<HeldSend> {
    held_sends_list(home.get("held_sends").unwrap_or(&Value::Null))
}

/// `held_sends` itself: none when it isn't a list.
pub fn held_sends_list(items: &Value) -> Vec<HeldSend> {
    let mut sends: Vec<HeldSend> = items
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .take(MAX)
        .filter_map(held_send)
        .collect();
    sends.sort_by(|a, b| a.since.cmp(&b.since));
    sends
}

fn held_send(h: &Value) -> Option<HeldSend> {
    let kind = match text(h, "kind")? {
        "send" => HeldSendKind::Send,
        "send_not_shown" => HeldSendKind::NotShown,
        _ => return None,
    };
    let grant = text(h, "grant").filter(|g| id(g))?;
    let hand = text(h, "hand").filter(|g| id(g))?;
    let to = text(h, "to").filter(|t| host(t))?;
    let (since, expires) = (text(h, "since")?, text(h, "expires")?);
    let taf = object(h, "taf")?;
    let taf_id = text(taf, "id").filter(|i| !i.is_empty())?;
    let w = object(h, "words")?;
    let (title, line) = (said(w, "title")?, said(w, "line")?);
    let words = match kind {
        HeldSendKind::Send => HeldSendWords {
            title,
            line,
            until: said(w, "until"),
            open: Some(said(w, "open")?),
            not_now: Some(said(w, "not_now")?),
            ok: None,
        },
        HeldSendKind::NotShown => HeldSendWords {
            title,
            line,
            until: None,
            open: None,
            not_now: None,
            ok: Some(said(w, "ok")?),
        },
    };
    Some(HeldSend {
        grant: grant.to_string(),
        hand: hand.to_string(),
        kind,
        to: to.to_string(),
        site: text(h, "site").unwrap_or_default().to_string(),
        since: since.to_string(),
        expires: expires.to_string(),
        taf_id: taf_id.to_string(),
        taf_name: text(taf, "name").unwrap_or_default().to_string(),
        words,
    })
}

/// A hand on its grant at planque, and the ask on it. None when the tenant, grant or hand is
/// empty, "." or "..": nothing is sent.
fn hand_path(tenant: &str, grant: &str, hand: &str, ask: &str) -> Option<String> {
    path_part(tenant)?;
    Some(format!(
        "{}/{}/hands/{}/{ask}",
        grants_path(tenant),
        path_part(grant)?,
        path_part(hand)?
    ))
}

/// Open, on a turn or a held send.
pub fn view_path(tenant: &str, grant: &str, hand: &str) -> Option<String> {
    hand_path(tenant, grant, hand, "view")
}

/// Send it, on a held send.
pub fn send_path(tenant: &str, grant: &str, hand: &str) -> Option<String> {
    hand_path(tenant, grant, hand, "send")
}

/// Not now on a turn or a held send, and OK on a notice.
pub fn decline_path(tenant: &str, grant: &str, hand: &str) -> Option<String> {
    hand_path(tenant, grant, hand, "decline")
}

/// Not now, or OK on a notice, for one hand Home lists for this account: planque's decline of that
/// hand alone (`planque::Safe::Decline`), with the connection and the hand as Home gave them. None
/// for a hand Home doesn't list, or one whose ids can't be a path: nothing is signed for it.
pub fn decline<'a>(
    turns: &'a [YourTurn],
    sends: &'a [HeldSend],
    grant: &str,
    hand: &str,
) -> Option<crate::planque::Safe<'a>> {
    let listed = turns
        .iter()
        .map(|t| (t.grant.as_str(), t.hand.as_str()))
        .chain(sends.iter().map(|s| (s.grant.as_str(), s.hand.as_str())))
        .find(|(g, h)| *g == grant && *h == hand)?;
    path_part(listed.0)?;
    path_part(listed.1)?;
    Some(crate::planque::Safe::Decline(listed.0, listed.1))
}

/// Send it's body, exactly: the digest the view showed, and a nonce so the signed request is never
/// the same twice.
pub fn send_body(digest: &str, nonce: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"digest": digest, "nonce": nonce})).unwrap_or_default()
}

/// Whether planque wrote a view as an address is written (RFC 3986): only its letters, digits and
/// marks, and each `%` before two hex digits. Anything else means it isn't one, so nothing is
/// opened: never a repaired form of it.
pub fn written(address: &str) -> bool {
    let b = address.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if i + 2 >= b.len() || !b[i + 1].is_ascii_hexdigit() || !b[i + 2].is_ascii_hexdigit() {
                return false;
            }
            i += 3;
            continue;
        }
        if !(b[i].is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=".contains(&b[i])) {
            return false;
        }
        i += 1;
    }
    !b.is_empty()
}

/// Whether a view may be opened: written as an address is, on planque's own https origin, under
/// [`VIEW_PATH`] with something after it.
pub fn opens(view: &str) -> bool {
    written(view)
        && is_planque(view)
        && url::Url::parse(view)
            .is_ok_and(|u| u.path().starts_with(VIEW_PATH) && u.path().len() > VIEW_PATH.len())
}

/// planque's answer to Open: the view, gone (it no longer waits, with planque's words when it
/// sends them), or why there's none, in the person's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened<V> {
    View(V),
    Gone(Option<String>),
    Not(String),
}

/// A turn's view: the one-time page, and planque's words for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnView {
    pub view: String,
    pub words: Option<String>,
}

/// One field of a held send as its view shows it: its name and value, or, for a secret, only its
/// length and last 4 characters. A masked value is never kept, even if one were sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldField {
    pub name: String,
    pub value: Option<String>,
    pub masked: bool,
    pub length: u64,
    pub last4: Option<String>,
}

/// A held send's view: the one-time page, and what Send it would send, exactly: the method, the
/// origin and host it goes to, the path, the fields and the query. `digest` is what Send it signs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldSendView {
    pub view: String,
    pub digest: String,
    pub method: String,
    pub origin: String,
    pub to: String,
    pub path: String,
    pub fields: Vec<HeldField>,
    pub query: Vec<HeldField>,
}

fn json(body: &[u8]) -> Option<Value> {
    serde_json::from_slice(body).ok()
}

fn planque_words(j: Option<&Value>) -> Option<String> {
    j.and_then(|j| text(j, "words")).and_then(shown)
}

fn line(w: &WordBook, key: &str) -> String {
    w.line(key).unwrap_or_default()
}

fn plain(w: &WordBook, status: u16) -> String {
    plain_words(w, status).unwrap_or_default()
}

/// The view's address in a 2xx answer: none is the app's own error; one off planque's views is
/// planque down, never opened.
fn view_of(w: &WordBook, j: Option<&Value>) -> Result<String, String> {
    let view = j
        .and_then(|j| text(j, "view"))
        .ok_or_else(|| line(w, "error.ours"))?;
    if !opens(view) {
        return Err(line(w, "error.down"));
    }
    Ok(view.to_string())
}

/// planque's answer to Open on a turn. A step that no longer waits (410) is gone with no line: it
/// leaves the list. A refusal is planque's words when it sends them, else the plain line.
pub fn read_turn_view(w: &WordBook, status: u16, body: &[u8]) -> Opened<TurnView> {
    let j = json(body);
    match status {
        410 => Opened::Gone(None),
        200..=299 => match view_of(w, j.as_ref()) {
            Ok(view) => Opened::View(TurnView {
                view,
                words: planque_words(j.as_ref()),
            }),
            Err(why) => Opened::Not(why),
        },
        _ => Opened::Not(planque_words(j.as_ref()).unwrap_or_else(|| plain(w, status))),
    }
}

/// planque's answer to Open on a held send.
///
/// - A view off planque's views is planque down, never opened.
/// - An answer that isn't a held send's view (no `kind: send`, no digest planque takes, no method,
///   origin or host) is the app's own error, never drawn as one.
/// - 410: it no longer waits; gone, in planque's words when it sends them.
/// - Any other refusal: planque's words when it sends them, else the plain line.
pub fn read_send_view(w: &WordBook, status: u16, body: &[u8]) -> Opened<HeldSendView> {
    let j = json(body);
    match status {
        410 => return Opened::Gone(planque_words(j.as_ref())),
        200..=299 => {}
        _ => return Opened::Not(planque_words(j.as_ref()).unwrap_or_else(|| plain(w, status))),
    }
    let view = match view_of(w, j.as_ref()) {
        Ok(view) => view,
        Err(why) => return Opened::Not(why),
    };
    let Some(j) = j else {
        return Opened::Not(line(w, "error.ours"));
    };
    let filled = |k: &str| text(&j, k).filter(|s| !s.is_empty());
    match (
        text(&j, "kind"),
        filled("digest").filter(|d| d.len() <= MAX_DIGEST),
        filled("method"),
        filled("origin"),
        text(&j, "to").filter(|t| host(t)),
    ) {
        (Some("send"), Some(digest), Some(method), Some(origin), Some(to)) => {
            Opened::View(HeldSendView {
                view,
                digest: digest.to_string(),
                method: method.to_string(),
                origin: origin.to_string(),
                to: to.to_string(),
                path: text(&j, "path").unwrap_or_default().to_string(),
                fields: fields(&j, "fields"),
                query: fields(&j, "query"),
            })
        }
        _ => Opened::Not(line(w, "error.ours")),
    }
}

fn fields(j: &Value, key: &str) -> Vec<HeldField> {
    list(j, key)
        .iter()
        .filter_map(|f| {
            let name = text(f, "name").filter(|n| !n.is_empty())?.to_string();
            Some(if f.get("masked") == Some(&Value::Bool(true)) {
                HeldField {
                    name,
                    value: None,
                    masked: true,
                    length: f.get("length").and_then(Value::as_u64).unwrap_or(0),
                    last4: text(f, "last4").map(str::to_string),
                }
            } else {
                HeldField {
                    name,
                    value: Some(text(f, "value").unwrap_or_default().to_string()),
                    masked: false,
                    length: 0,
                    last4: None,
                }
            })
        })
        .collect()
}

/// How Send it ended: sent, as planque says (`sent: true`); not sent, as planque says
/// (`sent: false`), final; not yet (planque sent nothing and the send still waits, so it can be sent
/// again from its view); gone (it no longer waits); or unknown (no answer that says either), which
/// the next read of Home settles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldSendEnd {
    Sent,
    NotSent,
    NotYet,
    Gone,
    Unknown,
}

/// Send it's answer: how it ended, and planque's words for it, else the plain line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldSendAnswer {
    pub end: HeldSendEnd,
    pub title: Option<String>,
    pub words: Option<String>,
}

impl HeldSendAnswer {
    /// Whether the row stays in Needs you: it does while the send still waits (not yet) or may
    /// still wait (unknown, until the next read of Home says), and leaves once planque says it
    /// went, didn't, or no longer waits.
    pub fn stays(&self) -> bool {
        matches!(self.end, HeldSendEnd::NotYet | HeldSendEnd::Unknown)
    }

    /// Whether Send it can be pressed again on the row: only on not yet, where planque said nothing
    /// went. On unknown it may have gone, so it waits for the next read of Home rather than ask
    /// twice.
    pub fn can_send_again(&self) -> bool {
        self.end == HeldSendEnd::NotYet
    }
}

/// planque's answer to Send it.
///
/// - Only `sent: true` is sent.
/// - A 409 with `sent: false` is not sent, final, in planque's words when it sends them.
/// - Any other 409 (`{error}` alone: the page couldn't be checked, or the send wasn't viewed) is
///   not yet: nothing went, the send still waits, and the row stays. planque's `error` is for the
///   log, so the line is the plain one.
/// - 410 is gone.
/// - Anything else (no answer, planque down, an answer that says neither) is unknown: it may have
///   gone, and the next read of Home says which.
pub fn read_send(w: &WordBook, status: u16, body: &[u8]) -> HeldSendAnswer {
    let j = json(body);
    let title = || j.as_ref().and_then(|j| text(j, "title")).and_then(shown);
    let words = || planque_words(j.as_ref());
    let answer = |end, title, words| HeldSendAnswer { end, title, words };
    match status {
        200..=299 if j.as_ref().and_then(|j| j.get("sent")) == Some(&Value::Bool(true)) => {
            answer(HeldSendEnd::Sent, title(), words())
        }
        409 if j.as_ref().and_then(|j| j.get("sent")) == Some(&Value::Bool(false)) => answer(
            HeldSendEnd::NotSent,
            title(),
            Some(words().unwrap_or_else(|| plain(w, status))),
        ),
        409 => answer(HeldSendEnd::NotYet, None, Some(line(w, "error.down"))),
        410 => answer(HeldSendEnd::Gone, title(), words()),
        200..=299 => answer(HeldSendEnd::Unknown, None, Some(line(w, "error.ours"))),
        _ => answer(
            HeldSendEnd::Unknown,
            None,
            Some(words().unwrap_or_else(|| plain(w, status))),
        ),
    }
}

/// What planque's answer to a decline means for its card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declined {
    /// Taken (2xx), or the hand no longer waits (410): the card goes and Home is read again.
    Ended,
    /// This computer's device key isn't enough for it: planque asks for an approval window
    /// (`window_required`), or KIFF doesn't vouch for this device (401). Said as "Approve on your
    /// phone instead", the card staying.
    OnPhone,
    /// Anything else: the card stays, with planque's words when it sends them, else the plain line.
    Refused(String),
}

/// planque's answer to Not now, or OK on a notice (`Safe::Decline`).
pub fn read_decline(w: &WordBook, status: u16, body: &[u8]) -> Declined {
    let j = json(body);
    let code = j.as_ref().and_then(|j| text(j, "code"));
    match status {
        200..=299 | 410 => Declined::Ended,
        401 => Declined::OnPhone,
        403 if code == Some("window_required") => Declined::OnPhone,
        _ => Declined::Refused(planque_words(j.as_ref()).unwrap_or_else(|| plain(w, status))),
    }
}

#[cfg(test)]
mod tests;
