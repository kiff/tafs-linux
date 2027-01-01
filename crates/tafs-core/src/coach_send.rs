//! What the owner sends Coach, unsigned, at tafs cloud as the session (`TafsCloud.sendMessage`,
//! `steer`, `stop`, `answerCard`) and what the conversation does with it while it goes
//! (`AppModel`'s Coach: `deliverSetup`, `submitSetup`, `withSent`, `answer`, `stopSetup`,
//! `followSetup`, `SentMessages`, `QuestionAnswers`, `QuestionSelection`). Each request's path and
//! body is built here, and each answer decoded as strictly as the iPad's `Decodable`. The app
//! makes the calls; nothing here sends.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Map, Value};

use crate::coach::{
    array_if, bool_if, field, object, text, text_if, Answer, Attachment, Chat, ChatMessage, From,
    Kind, MessageKind, Question, Read, SetupThread, Steering, SteeringMessage, PENDING,
};
use crate::words::{WordBook, WordsError};
use crate::work::segment;

// MARK: Routes and bodies.

/// The longest message a chat takes (`AppModel.chatLimit`), as tafs cloud counts it (`too_long`).
pub const CHAT_LIMIT: usize = 2000;

/// Whether tafs cloud would refuse these words for their length. It counts UTF-16 units, so most emoji are two.
pub fn too_long(text: &str) -> bool {
    text.trim().encode_utf16().count() > CHAT_LIMIT
}

/// `POST /v1/tafs/{id}/messages` (`sendMessage`).
pub fn messages_path(taf: &str) -> String {
    format!("/v1/tafs/{}/messages", segment(taf))
}

/// `POST /v1/tafs/{id}/improve` (`improve`): an improvement's first message, on the taf it
/// improves; tafs cloud adds the taf's context to it.
pub fn improve_path(taf: &str) -> String {
    format!("/v1/tafs/{}/improve", segment(taf))
}

/// An improvement's first message: its words alone.
pub fn improve_body(text: &str) -> Vec<u8> {
    json!({ "text": text }).to_string().into_bytes()
}

/// `POST /v1/tafs/{id}/steer` (`steer`).
pub fn steer_path(taf: &str) -> String {
    format!("/v1/tafs/{}/steer", segment(taf))
}

/// `POST /v1/tafs/{id}/stop` (`stop`).
pub fn stop_path(taf: &str) -> String {
    format!("/v1/tafs/{}/stop", segment(taf))
}

/// `POST /v1/tafs/{id}/components/{component}/answer` (`answerCard`).
pub fn answer_path(taf: &str, component: &str) -> String {
    format!(
        "/v1/tafs/{}/components/{}/answer",
        segment(taf),
        segment(component)
    )
}

/// `POST /v1/tafs/{id}/chats/{session}/archive` (`archiveChat`): out of the list on every device.
pub fn archive_path(taf: &str, session: &str) -> String {
    format!(
        "/v1/tafs/{}/chats/{}/archive",
        segment(taf),
        segment(session)
    )
}

/// `POST /v1/tafs/{id}/chats/{session}/unarchive` (`unarchiveChat`): back in the list.
pub fn unarchive_path(taf: &str, session: &str) -> String {
    format!(
        "/v1/tafs/{}/chats/{}/unarchive",
        segment(taf),
        segment(session)
    )
}

/// `GET /v1/tafs/{id}/chats/archived` (`archivedChats`), read as `chats`.
pub fn archived_path(taf: &str) -> String {
    format!("/v1/tafs/{}/chats/archived", segment(taf))
}

/// Archive's and Put back's answer: `{"archived": Bool}`, or it can't be read.
pub fn archived(body: &[u8]) -> Option<bool> {
    serde_json::from_slice::<Value>(body)
        .ok()?
        .get("archived")?
        .as_bool()
}

/// `DELETE /v1/tafs/{id}/chats/{session}` (`deleteSetupChat`): the chat deleted for good, its
/// messages and the files added to it with it. Unsigned: the chat is the person's own.
pub fn delete_path(taf: &str, session: &str) -> String {
    format!("/v1/tafs/{}/chats/{}", segment(taf), segment(session))
}

/// Delete's words, tafs cloud's (each chats-list read's `delete`): the item, the question, what
/// goes and what stays, its button, and the line when it wasn't deleted. All of them, or none:
/// Delete shows only in tafs cloud's words, as on the iPhone and Windows, with no stand-ins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteWords {
    pub item: String,
    pub confirm_title: String,
    pub confirm_body: String,
    pub confirm_button: String,
    pub failed: String,
}

/// A chats list's Delete words, read from its answer; none when one is missing or blank.
pub fn delete_words(body: &[u8]) -> Option<DeleteWords> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let d = v.get("delete")?.as_object()?;
    let t = |k: &str| {
        d.get(k)?
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    Some(DeleteWords {
        item: t("item")?,
        confirm_title: t("confirm_title")?,
        confirm_body: t("confirm_body")?,
        confirm_button: t("confirm_button")?,
        failed: t("failed")?,
    })
}

/// What a delete did (`ChatDeleted`): gone from the lists, or it stays with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deleted {
    Gone,
    Stays(String),
}

/// Delete's answer, as Windows' `DeleteAsync` and the iPhone's `deleteSetupChat`: tafs cloud
/// decides, the app follows. Taken (2xx): gone. 404, not this person's or already gone: gone too,
/// with nothing said. 409, its run works or waits on a card: it stays, with the refusal's own
/// words. Any other answer, or none (`None`, the network): it stays, with tafs cloud's `failed`
/// line from the list, which is on this computer when the network is what failed.
pub fn delete_outcome(status: Option<u16>, body: &[u8], words: &DeleteWords) -> Deleted {
    match status {
        Some(s) if (200..300).contains(&s) || s == 404 => Deleted::Gone,
        Some(409) => {
            let r = Refusal::read(409, body);
            Deleted::Stays(
                r.words
                    .or(r.error)
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| words.failed.clone()),
            )
        }
        _ => Deleted::Stays(words.failed.clone()),
    }
}

/// Which chat a message goes into (`ChatTarget`): the live one, one the owner reopened, or a new
/// one; and whether the app follows a new chat tafs cloud starts after a hand-over.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChatTarget {
    pub session: Option<String>,
    pub new_chat: bool,
    pub new_chat_after_handover: bool,
}

impl ChatTarget {
    /// `setupTarget`: a new chat, the one shown, or the live one; every Coach send says the app
    /// follows a new chat.
    pub fn coach(fresh: bool, chat: Option<&str>) -> ChatTarget {
        ChatTarget {
            session: if fresh {
                None
            } else {
                chat.map(str::to_string)
            },
            new_chat: fresh,
            new_chat_after_handover: true,
        }
    }
}

/// `MessageBody` as `JSONEncoder` writes it: an absent option is left out, `new_chat` and
/// `new_chat_after_handover` only when true, and the files' ids only when there are some.
/// Whether a message not sent keeps its id for Retry (kiff/tafs `docs/api.md`): when nothing
/// answered (`None`), the connection dropped (0), it timed out (408) or tafs cloud failed (5xx),
/// tafs cloud may have taken it, and the same id gets the run it started. A 2xx whose answer
/// couldn't be read was taken. Any other answer (a 409, a 400, a 429) refused it: Retry is a new
/// message, with a new id.
pub fn retry_keeps_id(status: Option<u16>) -> bool {
    match status {
        None | Some(0) | Some(408) => true,
        Some(s) => (200..300).contains(&s) || s >= 500,
    }
}

/// A message's own id (`client_message_id`): a v4 UUID, one per message composed, sent on the
/// stream, on the plain send that takes its place and on a steer, so a send that's repeated is
/// acted on once.
pub fn new_message_id() -> String {
    use rand_core::RngCore;
    let mut b = [0u8; 16];
    rand_core::OsRng.fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// The message's body. `id`: its `client_message_id`; none for an improvement's first message and
/// a trial's chat, as on Windows.
pub fn message_body(
    text: &str,
    target: &ChatTarget,
    files: &[Attachment],
    id: Option<&str>,
) -> Vec<u8> {
    let mut body = Map::new();
    body.insert("text".into(), json!(text));
    if let Some(id) = id {
        body.insert("client_message_id".into(), json!(id));
    }
    if let Some(s) = &target.session {
        body.insert("session".into(), json!(s));
    }
    if !files.is_empty() {
        let ids: Vec<&str> = files.iter().map(|f| f.id.as_str()).collect();
        body.insert("attachments".into(), json!(ids));
    }
    if target.new_chat {
        body.insert("new_chat".into(), json!(true));
    }
    if target.new_chat_after_handover {
        body.insert("new_chat_after_handover".into(), json!(true));
    }
    Value::Object(body).to_string().into_bytes()
}

/// A message's body with the taf's question it answers (`answers: {run, card}`); the body as it
/// was with none. tafs cloud takes it on the plain message route alone.
pub fn answered_body(body: Vec<u8>, answers: Option<&(String, String)>) -> Vec<u8> {
    let Some((run, card)) = answers else {
        return body;
    };
    match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(mut m)) => {
            m.insert("answers".into(), json!({"run": run, "card": card}));
            Value::Object(m).to_string().into_bytes()
        }
        _ => body,
    }
}

/// `steer`'s body: the run, the words, and `hold`, so what the run doesn't take tafs cloud keeps.
pub fn steer_body(run: &str, text: &str, id: Option<&str>) -> Vec<u8> {
    let mut body = json!({"run": run, "text": text, "hold": true});
    if let Some(id) = id {
        body["client_message_id"] = json!(id);
    }
    body.to_string().into_bytes()
}

/// `stop`'s body: the chat whose latest run is cancelled.
pub fn stop_body(session: &str) -> Vec<u8> {
    json!({ "session": session }).to_string().into_bytes()
}

/// tafs cloud's answer to a message (`Sent`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub session: String,
    pub new_session: bool,
    /// tafs cloud's id for the message, as the thread will name it; none from an older one.
    pub message: Option<String>,
}

/// `Sent`, as strictly as its synthesized decoder.
pub fn sent(body: &[u8]) -> Option<Sent> {
    let v: Value = serde_json::from_slice(body).ok()?;
    (|| -> Read<Sent> {
        let o = object(&v)?;
        Ok(Sent {
            session: text(o, "session")?,
            new_session: bool_if(o, "new_session")?.ok_or(())?,
            message: match field(o, "message") {
                None => None,
                Some(m) => Some(text(object(m)?, "id")?),
            },
        })
    })()
    .ok()
}

/// Whether tafs cloud took a message, whatever is on screen by then: the chat it went into where the
/// answer says, or none when it wasn't taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Went {
    Taken(Option<String>),
    NotTaken,
}

pub fn went(status: u16, body: &[u8]) -> Went {
    if (200..300).contains(&status) {
        Went::Taken(sent(body).map(|s| s.session))
    } else {
        Went::NotTaken
    }
}

/// What tafs cloud did with words written to the run at work (`Steered`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Steered {
    /// The run took it, and reads it at its next step.
    Taken { status: String },
    /// The run didn't: `sent`, it went at once as the next message; `held`, what waits now.
    Kept {
        sent: Option<(String, String)>,
        held: Option<SteeringMessage>,
    },
}

/// `steer`'s answer, as strictly as its decoder.
pub fn steered(body: &[u8]) -> Option<Steered> {
    let v: Value = serde_json::from_slice(body).ok()?;
    (|| -> Read<Steered> {
        let o = object(&v)?;
        let status = text_if(o, "status")?;
        let sent = match field(o, "sent") {
            None => None,
            Some(s) => {
                let s = object(s)?;
                Some((text(s, "run")?, text(s, "session")?))
            }
        };
        let held = match field(o, "held") {
            None => None,
            Some(m) => {
                let m = object(m)?;
                Some(SteeringMessage {
                    text: text(m, "text")?,
                    at: crate::coach::date(m, "at")?,
                })
            }
        };
        Ok(match status {
            Some(status) => Steered::Taken { status },
            None => Steered::Kept { sent, held },
        })
    })()
    .ok()
}

/// What the run at work holds once words were written to it (`submitChat`'s and `submitSetup`'s
/// steer): taken, they join what it hasn't read; kept, tafs cloud's `held` is what waits now. Shown
/// at once, as the next read of the thread says the same.
pub fn steered_into(
    current: Option<Steering>,
    run: &str,
    text: &str,
    steered: &Steered,
    now: DateTime<Utc>,
) -> Steering {
    match steered {
        Steered::Taken { status } => {
            let current = current.filter(|s| s.run == run);
            let mut untaken = current
                .as_ref()
                .map(|c| c.untaken.clone())
                .unwrap_or_default();
            untaken.push(SteeringMessage {
                text: text.into(),
                at: now,
            });
            Steering {
                run: run.into(),
                status: status.clone(),
                untaken,
                held: current.as_ref().and_then(|c| c.held.clone()),
                not_sent: current.map(|c| c.not_sent).unwrap_or_default(),
            }
        }
        Steered::Kept { held, .. } => Steering {
            run: current
                .as_ref()
                .map_or_else(|| run.to_string(), |c| c.run.clone()),
            status: current
                .as_ref()
                .map_or_else(|| "RUNNING".to_string(), |c| c.status.clone()),
            untaken: current
                .as_ref()
                .map(|c| c.untaken.clone())
                .unwrap_or_default(),
            held: held.clone(),
            not_sent: current.map(|c| c.not_sent).unwrap_or_default(),
        },
    }
}

/// `stop`'s answer: `{"stopped": …}`, a Bool, or it can't be read.
pub fn stopped(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("stopped").map(Value::is_boolean))
        == Some(true)
}

/// One question's answer as tafs cloud takes it (`CardAnswerValue.QuestionAnswer`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestionAnswer {
    pub value: Option<String>,
    pub values: Option<Vec<String>>,
    pub own: Option<String>,
}

/// A card's answer as data (`CardAnswerValue`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerValue {
    Text(String),
    Questions(BTreeMap<String, QuestionAnswer>),
}

impl AnswerValue {
    fn json(&self) -> Value {
        match self {
            AnswerValue::Text(s) => json!(s),
            AnswerValue::Questions(q) => Value::Object(
                q.iter()
                    .map(|(id, a)| {
                        let mut o = Map::new();
                        if let Some(v) = &a.value {
                            o.insert("value".into(), json!(v));
                        }
                        if let Some(v) = &a.values {
                            o.insert("values".into(), json!(v));
                        }
                        if let Some(v) = &a.own {
                            o.insert("own".into(), json!(v));
                        }
                        (id.clone(), Value::Object(o))
                    })
                    .collect(),
            ),
        }
    }
}

/// `answerValue`: a card's answer as tafs cloud takes it, from the card's own form of it; none
/// for one the card doesn't take. Only a confirm and a questions card are answered here: this
/// computer is view-only, so an approval, a sign-in or a drive never gets an answer from it, not
/// even a decline. They're answered on the phone, and nothing here can build "approved" or
/// "signed in" by mistake.
pub fn answer_value(kind: Kind, text: &str) -> Option<AnswerValue> {
    match kind {
        Kind::Confirm => (!text.is_empty()).then(|| AnswerValue::Text(text.into())),
        Kind::Questions => {
            // `[String: QuestionAnswer]`, each field as its synthesized decoder reads it.
            let v: Value = serde_json::from_str(text).ok()?;
            let o = v.as_object()?;
            let mut out = BTreeMap::new();
            for (id, a) in o {
                let a = a.as_object()?;
                out.insert(
                    id.clone(),
                    QuestionAnswer {
                        value: text_if(a, "value").ok()?,
                        values: array_if(a, "values", crate::coach::strings).ok()?,
                        own: text_if(a, "own").ok()?,
                    },
                );
            }
            Some(AnswerValue::Questions(out))
        }
        // Only the refusals, which grant nothing and are plain answers on the iPad too (outside
        // `ApprovalGate`): Decline on an approval or a drive, Not now on a sign-in or an app
        // event. Approving, signing in, a drive's start and an event's approval are signed, the
        // phone's: never built here.
        Kind::Approval | Kind::Drive | Kind::AppEvent => {
            (text == "declined").then(|| AnswerValue::Text("declined".into()))
        }
        Kind::SignIn => (text == "not now").then(|| AnswerValue::Text("not now".into())),
        _ => None,
    }
}

/// `answerCard`'s body: the answer, and the chat the card is in when known.
pub fn answer_body(value: &AnswerValue, session: Option<&str>) -> Vec<u8> {
    answer_body_rows(value, session, None)
}

/// `answerCard`'s body with the digest of the rows an Agree stands on (`rows_digest`), as
/// Android's `answerCard`: tafs cloud takes it only over those rows. Only an Agree carries one.
pub fn answer_body_rows(
    value: &AnswerValue,
    session: Option<&str>,
    rows_digest: Option<&str>,
) -> Vec<u8> {
    let mut body = Map::new();
    body.insert("answer".into(), value.json());
    if let Some(s) = session {
        body.insert("session".into(), json!(s));
    }
    if let Some(d) = rows_digest.filter(|d| !d.trim().is_empty()) {
        body.insert("rows_digest".into(), json!(d));
    }
    Value::Object(body).to_string().into_bytes()
}

/// tafs cloud took a card's answer (`CardAnswered`): the run that waited goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAnswered {
    pub session: String,
    pub run: String,
    pub status: String,
}

pub fn card_answered(body: &[u8]) -> Option<CardAnswered> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let o = object(&v).ok()?;
    Some(CardAnswered {
        session: text(o, "session").ok()?,
        run: text(o, "run").ok()?,
        status: text(o, "status").ok()?,
    })
}

// MARK: A refusal.

/// tafs cloud's code for a turn refused for want of the AI-data consent.
pub const AI_CONSENT_REQUIRED: &str = "ai_consent_required";
/// The codes of a refusal because the tafs wait for credits (`creditsCodes`).
pub const CREDITS_CODES: [&str; 3] = ["credits_used_up", "limit_reached", "no_plan"];

/// tafs cloud's code for a message id already used for other words (409).
pub const DEDUP_CONFLICT: &str = "dedup_key_conflict";

/// tafs cloud's refusal (`CloudError.refusal`): its body read as one `Decodable`, so a field of
/// another shape leaves none of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Refusal {
    pub status: u16,
    pub error: Option<String>,
    pub words: Option<String>,
    pub code: Option<String>,
    /// `account` or `taf`, else none.
    pub halted: Option<String>,
}

impl Refusal {
    pub fn read(status: u16, body: &[u8]) -> Refusal {
        let read = || -> Read<Refusal> {
            let v: Value = serde_json::from_slice(body).map_err(|_| ())?;
            let o = object(&v)?;
            array_if(o, "blocking", |b| {
                let b = object(b)?;
                text(b, "run")?;
                text(b, "session")?;
                text(b, "status")?;
                text_if(b, "trigger")?;
                Ok(())
            })?;
            array_if(o, "cards", crate::coach::strings)?;
            Ok(Refusal {
                status,
                error: text_if(o, "error")?,
                words: text_if(o, "words")?,
                code: text_if(o, "code")?,
                halted: text_if(o, "halted")?.filter(|h| h == "account" || h == "taf"),
            })
        };
        read().unwrap_or(Refusal {
            status,
            ..Refusal::default()
        })
    }

    /// `errorDescription`: tafs cloud's words, else its error, else "tafs cloud answered 500".
    pub fn words(&self, w: &WordBook) -> Result<String, WordsError> {
        // The message's id was already used for other words: it says so, never "It changed in
        // the meantime".
        if self.code.as_deref() == Some(DEDUP_CONFLICT) {
            return w.line("error.sent_with_other_text");
        }
        match self.words.as_ref().or(self.error.as_ref()) {
            Some(s) => Ok(s.clone()),
            None => w.get(
                "error.cloud_answered",
                &[("status", &self.status.to_string())],
            ),
        }
    }

    /// Words written to a run at work, refused because their id started a run already: the first try arrived, and its
    /// answer was lost. This app gives an id a second time only to the same words and files, so they aren't "not sent".
    pub fn arrived_before(&self) -> bool {
        self.status == 409 && self.code.as_deref() == Some(DEDUP_CONFLICT)
    }

    /// What to say under a card whose answer was refused: tafs cloud's words for the person, whatever it refused for. Never
    /// its `error`, which is English written for a program. With no words, nothing for a card that doesn't wait any more
    /// (409: the thread is read again, and a card still open then says it: `Conversation::refused_and_open`), else `fixed`,
    /// this app's line.
    pub fn under_card(&self, fixed: Option<String>) -> Option<String> {
        self.words
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or(if self.status == 409 { None } else { fixed })
    }

    /// Refused for want of the AI-data consent.
    pub fn wants_consent(&self) -> bool {
        self.code.as_deref() == Some(AI_CONSENT_REQUIRED)
    }

    /// `waitsForCredits`: tafs cloud's words when the tafs wait for credits; none otherwise.
    pub fn waits_for_credits(&self, w: &WordBook) -> Result<Option<String>, WordsError> {
        if self.status != 409
            || !self
                .code
                .as_deref()
                .is_some_and(|c| CREDITS_CODES.contains(&c))
        {
            return Ok(None);
        }
        self.words(w).map(Some)
    }
}

// MARK: Sent messages.

/// How long a sent message waits for the thread's copy (`SentMessages.kept`).
pub fn kept() -> Duration {
    Duration::seconds(120)
}

/// `SentMessages.merge`: the thread's messages with the sent ones it doesn't have yet, and those
/// still waiting. The copy is found by tafs cloud's id; only a send with none, by its words.
pub fn merge(
    messages: Vec<ChatMessage>,
    sent: &[ChatMessage],
    now: DateTime<Utc>,
) -> (Vec<ChatMessage>, Vec<ChatMessage>) {
    let mut taken = HashSet::new();
    let waiting: Vec<ChatMessage> = sent
        .iter()
        .filter(|s| {
            if now - s.at > kept() {
                return false;
            }
            let copy = messages.iter().enumerate().position(|(i, m)| {
                if taken.contains(&i) || m.from != From::Owner {
                    return false;
                }
                match &s.server_id {
                    Some(id) => m.server_id.as_ref() == Some(id),
                    None => m.text == s.text && m.at >= s.at - kept(),
                }
            });
            match copy {
                Some(i) => {
                    taken.insert(i);
                    false
                }
                None => true,
            }
        })
        .cloned()
        .collect();
    let mut out = messages;
    out.extend(waiting.iter().cloned());
    (out, waiting)
}

/// What was sent from here, without what a run holds by now and hasn't read: written while a card waits, a message goes to the
/// paused run and comes back in `steering`, never among the messages, so it stood in the chat twice, as sent and as unread.
/// Each unread one takes one copy, and one with files keeps its own.
pub(crate) fn not_with_the_run(
    mut sent: Vec<ChatMessage>,
    steering: Option<&Steering>,
) -> Vec<ChatMessage> {
    for m in waiting_with_the_run(steering) {
        if let Some(i) = sent.iter().position(|c| {
            c.attachments.is_empty() && c.text.trim() == m.text.trim() && m.at >= c.at - kept()
        }) {
            sent.remove(i);
        }
    }
    sent
}

/// What still waits to be read: unread by a run that isn't over, or held to go next, whose run may be over: tafs cloud sends that
/// one on when the thread is next read, and keeps it when the send fails (docs/chat.md, "It goes once the taf is done").
fn waiting_with_the_run(steering: Option<&Steering>) -> impl Iterator<Item = &SteeringMessage> {
    steering.into_iter().flat_map(|s| {
        let unread = if s.over() { &[][..] } else { &s.untaken[..] };
        unread.iter().chain(&s.held)
    })
}

/// The last of what waits, by run and time: the thread is read again for it, or nobody sees that it was read, and answered.
pub(crate) fn unread_with_the_run(steering: Option<&Steering>) -> Option<String> {
    let last = waiting_with_the_run(steering).map(|m| m.at).max()?;
    Some(format!("{}|{}", steering?.run, last.timestamp_millis()))
}

/// Whether what was written last waits with a run that waits itself, on a card: nobody is at work on an answer.
pub(crate) fn waits_with_the_card(steering: Option<&Steering>) -> bool {
    steering.is_some_and(|s| s.status == "PAUSED" && !s.untaken.is_empty())
}

/// `SentMessages.stamp`: now, never before the thread's latest.
pub fn stamp(latest: Option<DateTime<Utc>>, now: DateTime<Utc>) -> DateTime<Utc> {
    match latest {
        Some(l) => now.max(l + Duration::milliseconds(1)),
        None => now,
    }
}

// MARK: A questions card's answers.

/// One question's answer as the owner gave it (`QuestionAnswers.Answer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionPick {
    Choice(String),
    Choices(Vec<String>),
    Own(String),
}

/// `QuestionAnswers.encode`: the message's answer text, JSON with its keys sorted.
pub fn encode_answers(answers: &BTreeMap<String, QuestionPick>) -> String {
    let o: Map<String, Value> = answers
        .iter()
        .map(|(id, a)| {
            (
                id.clone(),
                match a {
                    QuestionPick::Choice(v) => json!({ "value": v }),
                    QuestionPick::Choices(vs) => json!({ "values": vs }),
                    QuestionPick::Own(t) => json!({ "own": t }),
                },
            )
        })
        .collect();
    // serde_json's map is sorted by key, as `.sortedKeys`.
    Value::Object(o).to_string()
}

/// What the owner has picked on a questions card so far (`QuestionSelection`): a choice (several
/// on a multi question) or their own words, never both.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestionSelection {
    pub picked: HashMap<String, HashSet<String>>,
    pub own: HashMap<String, String>,
    pub own_open: HashSet<String>,
}

impl QuestionSelection {
    /// Something else… opens the own field and clears the picks, or closes it.
    pub fn toggle_own(&mut self, q: &Question) {
        if !self.own_open.remove(&q.id) {
            self.own_open.insert(q.id.clone());
            self.picked.insert(q.id.clone(), HashSet::new());
        }
    }

    /// A choice: toggled on a multi question, the one choice otherwise; the own field closes.
    pub fn pick(&mut self, q: &Question, value: &str) {
        if q.multi == Some(true) {
            let set = self.picked.entry(q.id.clone()).or_default();
            if !set.remove(value) {
                set.insert(value.to_string());
            }
        } else {
            self.picked
                .insert(q.id.clone(), HashSet::from([value.to_string()]));
        }
        self.own_open.remove(&q.id);
    }

    pub fn is_picked(&self, q: &Question, value: &str) -> bool {
        self.picked.get(&q.id).is_some_and(|s| s.contains(value))
    }

    /// The question's answer, if it has one.
    pub fn answer(&self, q: &Question) -> Option<QuestionPick> {
        if self.own_open.contains(&q.id) {
            let words = self.own.get(&q.id).map(|s| s.trim()).unwrap_or_default();
            return (!words.is_empty()).then(|| QuestionPick::Own(words.to_string()));
        }
        let chosen: Vec<String> = q
            .options
            .iter()
            .map(|o| o.value.clone())
            .filter(|v| self.is_picked(q, v))
            .collect();
        if chosen.is_empty() {
            return None;
        }
        Some(if q.multi == Some(true) {
            QuestionPick::Choices(chosen)
        } else {
            QuestionPick::Choice(chosen[0].clone())
        })
    }

    /// How many questions have an answer (`answeredCount`).
    pub fn answered(&self, questions: &[Question]) -> usize {
        questions
            .iter()
            .filter(|q| self.answer(q).is_some())
            .count()
    }

    /// Send answers: every question answered, as the message's text; none before.
    pub fn send(&self, questions: &[Question]) -> Option<String> {
        let answers: BTreeMap<String, QuestionPick> = questions
            .iter()
            .filter_map(|q| Some((q.id.clone(), self.answer(q)?)))
            .collect();
        (answers.len() == questions.len()).then(|| encode_answers(&answers))
    }
}

// MARK: The conversation, as the app holds it.

/// How the last run ended, when the owner should know (`RunEnd`): they stopped it, or it stopped
/// part way, with the message that started it to send again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    Stopped,
    Failed { retry: String, repeat: Repeat },
}

/// Whether the message of a run that stopped part way may be sent again ([`crate::run_failed::try_again`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    /// With no word from tafs cloud: an approval that came after its run had ended.
    AsIs,
    /// What its stream's end said; none leaves it to the thread.
    Heard(Option<bool>),
}

/// Whether a kept message waits for the internet, to go by itself once it's back ([`crate::waiting`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Waits {
    /// It didn't go for another reason: only its person sends it again.
    #[default]
    No,
    /// Written with no internet, and never tried.
    Written,
    /// On its way as the internet went: tafs cloud may have it.
    Tried,
}

/// A message that didn't go through (`UnsentMessage`), kept where it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsent {
    pub id: u64,
    pub text: String,
    pub why: String,
    pub at: DateTime<Utc>,
    /// Refused for a halt: `account` or `taf`.
    pub halted: Option<String>,
    /// From the thread's steering, by its hash: shown once.
    pub settle: Option<String>,
    /// Not sent only because the owner wrote too many too fast (`busy`): a message that goes
    /// through takes it away.
    pub busy: bool,
    /// Its `client_message_id`: Retry sends it again under the same one.
    pub client_id: Option<String>,
    pub waits: Waits,
    /// The files it goes with: a message never goes without one its person sees beside it.
    pub files: Vec<crate::attach::Pending>,
}

impl Unsent {
    /// Its files as the message names them; none while one isn't up.
    pub fn attachments(&self) -> Option<Vec<Attachment>> {
        self.files.iter().map(|f| f.attachment().cloned()).collect()
    }
}

/// The next unsent message's id: one of its own in every conversation, so rows kept from two never pass for each other.
fn next_unsent() -> u64 {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// A message on its way: the local copy's id, its words and where it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub local: String,
    pub text: String,
    pub target: ChatTarget,
    pub generation: u64,
    /// The files it carries.
    pub files: Vec<Attachment>,
    /// Its `client_message_id`.
    pub client_id: String,
    /// The taf's open question it answers (`answers`): the card's run and its id. Such a line goes
    /// on the plain message route alone, never streamed.
    pub answers: Option<(String, String)>,
}

/// What Submit does with the composer's words (`submitSetup`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Submit {
    /// Nothing to send, or not now: the words stay in the box.
    Stay,
    /// A message: send it.
    Send(Delivery),
    /// Coach is at work: write it to its run.
    Steer {
        run: String,
        text: String,
        client_id: String,
    },
}

/// Coach's conversation as the app holds it (`AppModel`'s `setup*`): what tafs cloud read, what
/// was sent from here that it doesn't have yet, and what this computer did with each card.
#[derive(Debug, Clone, Default)]
pub struct Conversation {
    /// Coach's taf at tafs cloud (`setupTaf`).
    pub setup: Option<String>,
    /// The chat shown (`setupChat`); none until chosen.
    pub chat: Option<String>,
    /// A new conversation, until its first message is sent (`setupFresh`).
    pub fresh: bool,
    pub thread: SetupThread,
    sent: Vec<ChatMessage>,
    pub awaiting: Option<DateTime<Utc>>,
    pub sending: bool,
    pub ended: Option<Ended>,
    /// The failed runs whose message was sent again from here.
    tried: HashSet<String>,
    pub unsent: Vec<Unsent>,
    /// A Retry's id, for the send it starts.
    reuse_id: Option<String>,
    settled: HashSet<String>,
    /// The cards answered here, by ref (`answered`).
    pub answered: HashSet<String>,
    /// Why an answer didn't go, by card id (`cardNotes`).
    pub notes: HashMap<String, String>,
    /// This computer approves with its security key (`key_approval::can_approve`): an approval's
    /// Card step is offered here (`setup_approval`).
    pub key_approves: bool,
    /// The card whose Card step is being approved now: its Approve waits.
    pub approving: Option<String>,
    pub error: Option<String>,
    /// Bumped by each new or reopened conversation (`setupConversationGeneration`).
    pub generation: u64,
    /// Coach's chats, newest first, for Previous conversations.
    pub chats: Vec<Chat>,
    /// What the thread has drawn, in its order (`SteadyOrder`); another conversation starts from
    /// nothing.
    pub drawn: Vec<crate::coach::Entry>,
    /// KIFF's drafts the approval cards name, by id, as last read (`setupDrafts`).
    pub drafts: HashMap<String, crate::drafts::AgentDraft>,
    /// Why KIFF's draft wasn't read, by id, until a read gives it (`setupDraftErrors`).
    pub draft_errors: HashMap<String, String>,
    /// The person's kinds on an approval's Card, by `tool_kinds::pick_key` (the draft's id and
    /// version), so a changed Card asks again (`kindPicks`). Gone with the conversation, at
    /// sign-out and at an account switch.
    pub kind_picks:
        HashMap<String, std::collections::BTreeMap<String, crate::tool_kinds::ToolKind>>,
    /// The draft as KIFF answers it with those picks written in, by the same key, and the picks it
    /// was read for (`kindPreviews`): its "You said…" lines are drawn, and its `kinds_said` go in
    /// the confirm.
    pub kind_previews: HashMap<
        String,
        (
            std::collections::BTreeMap<String, crate::tool_kinds::ToolKind>,
            crate::drafts::AgentDraft,
        ),
    >,
    /// Why KIFF's preview for the person's picks wasn't read, by the same key (`kindPickWhy`): the picks are dropped with it,
    /// as on the iPhone and the Mac, and it's said under the kinds until the person picks again.
    pub kind_pick_why: HashMap<String, String>,
    /// Moved on by every change of the picks: a preview read is taken only at the count it was read for, so a late answer
    /// for picks since taken back and said again never replaces or drops the current one.
    pub kind_pick_seq: u64,
    /// KIFF's preview of Setup's read Card for a connection's re-ask, by grant, with the re-ask's
    /// digest it was read for (`drafts::setup_reads_preview`): its kinds are drawn on the re-ask's
    /// card, never once the re-ask is another.
    pub setup_reads_cards: HashMap<String, (String, crate::drafts::DraftCard)>,
    /// Why KIFF's preview of Setup's read Card wasn't read, by grant, with the re-ask's digest it
    /// was asked for: said on the re-ask's card, as a draft read's reason is, until Try again
    /// (`read_setup_reads_again`), a read, or another re-ask.
    pub setup_reads_why: HashMap<String, (String, String)>,
    /// planque's grants as this computer read them (`AppModel.grants`): None until read.
    pub grants: Option<Vec<crate::connections::Grant>>,
    /// planque's list couldn't be read, the last time it was asked for. What was read before stays.
    pub grants_failed: bool,
    /// Each dial card's taf's dial as tafs cloud read it, by tafs cloud's id (`knobs`).
    pub knobs: HashMap<String, crate::knob::Knob>,
    /// Why a taf's dial couldn't be read, by the same id, until a read gives it: said on its card, with Try again.
    pub knob_errors: HashMap<String, String>,
    /// The tafs that a card names and Home's list didn't, for which that list was read again: once each.
    pub looked_for: std::collections::BTreeSet<String>,
    /// The versions of each taf that a change's card or a new version's names, by tafs cloud's id: whether that one waits still, or
    /// its person said no to it. With the chat they were read in, and how much stood there then (`versions_to_read`).
    pub versions: HashMap<String, crate::versions::VersionState>,
    pub versions_at: HashMap<String, (Option<String>, usize)>,
    /// The taf this new conversation improves, until its first message has gone
    /// (`setupImproving`).
    pub improving: Option<Improving>,
    /// Coach's answer as it streams (`setupLive`).
    pub live: Option<crate::stream::LiveAnswer>,
    /// The thread's items when the answer streaming now was asked for (`setupLiveBefore`): its work
    /// block goes before the first item since.
    pub live_before: HashSet<String>,
}

/// What the app does with a stream's event once the conversation took it (`followSetupStream`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Draw,
    /// Read the thread, then hand `Loaded` back (`after_load`): the words written so far are
    /// the thread's from then on.
    Load(Loaded),
}

/// What follows a thread read the stream asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loaded {
    /// The live bubble starts again.
    ClearText,
    /// It went on after a pause: what came before is the thread's, with its work.
    NewPart,
    /// Nothing more: the thread holds what the event said.
    Keep,
}

/// A stream followed (`followSetupStream`'s own): how the run ended, once it says, and whether
/// it waits on the owner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Following {
    pub ended: Option<String>,
    pub waits_on_you: bool,
    /// Whether the run's message may be sent again, as its end said.
    pub retry: Option<bool>,
}

impl Following {
    /// `readsHomeAtEnd`: Home is read once more when the run ended, however, or paused on a
    /// card. A stream that dropped with no end leaves it to the next read.
    pub fn reads_home_at_end(&self) -> bool {
        self.waits_on_you || self.ended.is_some()
    }
}

/// `stillWaitsOnYou`: `waiting_for_you` says the run waits on its person; any other line but the
/// last, `done`, says it went on.
pub fn still_waits_on_you(before: bool, state: &str) -> bool {
    match state {
        "waiting_for_you" => true,
        "done" => before,
        _ => false,
    }
}

/// `alreadyRecorded`: the live words are in the thread already, in a message of the same chat
/// written since the answer started (less two minutes), which can hold more than they do.
pub fn already_recorded(
    words: &str,
    session: Option<&str>,
    started: i64,
    messages: &[ChatMessage],
) -> bool {
    let w = words.trim();
    let Some(session) = session else { return false };
    if w.is_empty() {
        return false;
    }
    let since = started - 120;
    messages.iter().any(|m| {
        m.from == From::Taf
            && m.session == session
            && m.at.timestamp() >= since
            && m.text.trim().starts_with(w)
    })
}

/// A taf Coach is on (`setupImproving`): its id at tafs cloud, and its name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Improving {
    pub id: String,
    pub name: String,
}

impl Conversation {
    /// Where the next message goes (`setupTarget`).
    pub fn target(&self) -> ChatTarget {
        ChatTarget::coach(self.fresh, self.chat.as_deref())
    }

    /// Coach is at work (`setupThinking`): tafs cloud says so, or the owner just wrote.
    pub fn thinking(&self) -> bool {
        self.thread.working.is_some() || self.awaiting.is_some()
    }

    /// `cardRef`: the card by its ref, the unanswered one first.
    pub fn card_ref(&self, id: &str) -> String {
        let c = &self.thread.components;
        c.iter()
            .rev()
            .find(|s| s.component.id == id && s.answer.is_none())
            .or_else(|| c.iter().rev().find(|s| s.component.id == id))
            .map(|s| s.card_ref())
            .unwrap_or_else(|| format!("{}#{id}", self.chat.as_deref().unwrap_or_default()))
    }

    /// Answered here (`isAnswered`).
    pub fn is_answered(&self, id: &str) -> bool {
        self.answered.contains(&self.card_ref(id))
    }

    /// The card has its answer already, by what was read last: tafs cloud says so, or KIFF has its draft as approved, or is taking
    /// that yes in (`confirming`: nothing can discard it then). A no pressed on it isn't sent. One whose yes didn't go through
    /// can still be declined.
    pub fn has_its_answer(&self, id: &str) -> bool {
        if let Some(a) = self.thread.answer_to(id) {
            return !a.failed();
        }
        let mut shown = self.thread.components.iter().rev();
        shown
            .find(|s| s.component.id == id)
            .and_then(|s| self.drafts.get(s.component.draft.as_ref()?))
            .is_some_and(|d| d.signed() || d.status == "confirming")
    }

    /// A no built for `card` comes too late, by the chat as read since: it has its answer, or a newer card took its place. A card
    /// the chat no longer names holds no no back.
    pub fn refusal_is_late(&self, card: &CardSend) -> bool {
        let mut shown = self.thread.components.iter().rev();
        shown.find(|s| s.component.id == card.id).is_some_and(|s| {
            s.card_ref() != card.card_ref
                || self.thread.replaced(&card.id)
                || self.has_its_answer(&card.id)
        })
    }

    /// The drafts to read after a thread read (`loadSetupThread`'s last step): each one an
    /// approval or a sign-in names that isn't read as confirmed, once each, in the thread's order.
    pub fn drafts_to_read(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in &self.thread.components {
            let c = &c.component;
            if !matches!(c.kind, Kind::Approval | Kind::SignIn) {
                continue;
            }
            let Some(d) = &c.draft else { continue };
            if self.drafts.get(d).is_some_and(|x| x.confirmed()) || out.contains(d) {
                continue;
            }
            out.push(d.clone());
        }
        out
    }

    /// The re-asks of Setup's reads an approval card waits on, whose Card by kind isn't read for
    /// that re-ask yet: each connected grant an approval card names, once, with its
    /// `setup_reads_ask` (`drafts::setup_reads_preview`).
    pub fn setup_reads_to_read(&self) -> Vec<(String, crate::connections::SetupReadsAsk)> {
        let mut out: Vec<(String, crate::connections::SetupReadsAsk)> = Vec::new();
        let Some(grants) = &self.grants else {
            return out;
        };
        for c in &self.thread.components {
            let c = &c.component;
            // The re-ask is the card naming no taf's Card, as on the phones: one approving a taf's
            // Card on the same grant isn't it.
            if c.kind != Kind::Approval || c.draft.is_some() {
                continue;
            }
            let Some(g) = c
                .grant
                .as_deref()
                .and_then(|id| grants.iter().find(|g| g.id == id))
            else {
                continue;
            };
            let Some(ask) = g.setup_reads_ask.as_ref().filter(|_| g.connected()) else {
                continue;
            };
            if self.setup_reads_card(&g.id, ask).is_some()
                || self.setup_reads_why(&g.id, ask).is_some()
                || out.iter().any(|(id, _)| *id == g.id)
            {
                continue;
            }
            out.push((g.id.clone(), ask.clone()));
        }
        out
    }

    /// KIFF's preview of Setup's read Card for the re-ask `digest` on `grant`.
    pub fn took_setup_reads(&mut self, grant: &str, digest: &str, card: crate::drafts::DraftCard) {
        self.setup_reads_cards
            .insert(grant.to_string(), (digest.to_string(), card));
    }

    /// KIFF's preview for the re-ask `digest` on `grant` wasn't read: `why` is KIFF's reason, or
    /// the app's plain words for what went wrong. It's said on the card, and not read again until
    /// Try again.
    pub fn setup_reads_not_read(&mut self, grant: &str, digest: &str, why: String) {
        self.setup_reads_why
            .insert(grant.to_string(), (digest.to_string(), why));
    }

    /// Try again on the re-ask's card: its reason goes, and the preview is read again.
    pub fn read_setup_reads_again(&mut self, grant: &str) {
        self.setup_reads_why.remove(grant);
    }

    /// Why KIFF's preview for exactly `ask` on `grant` wasn't read: none for another re-ask's.
    pub fn setup_reads_why(
        &self,
        grant: &str,
        ask: &crate::connections::SetupReadsAsk,
    ) -> Option<&str> {
        self.setup_reads_why
            .get(grant)
            .filter(|(digest, _)| *digest == ask.digest)
            .map(|(_, why)| why.as_str())
    }

    /// The tafs whose dial a dial card waits on (`KnobDraftCard`'s `loadKnob`): each card's taf
    /// whose dial isn't read, or was read before the card's version.
    pub fn knobs_to_read(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in &self.thread.components {
            let c = &c.component;
            // A dial card's taf, and an app-event card's: both are drawn from its dial.
            if c.kind != Kind::Knob && c.kind != Kind::AppEvent {
                continue;
            }
            let Some(id) = c.taf_id.as_deref().filter(|i| !i.is_empty()) else {
                continue;
            };
            let read = self.knobs.get(id).is_some_and(|k| {
                let newest = k
                    .draft
                    .as_ref()
                    .map(|d| d.version)
                    .max(k.version)
                    .unwrap_or(0);
                c.version.is_none_or(|v| newest >= v)
            });
            if !read && !out.iter().any(|o| o == id) {
                out.push(id.to_string());
            }
        }
        out
    }

    /// `loadKnob`'s answer for a dial card's taf.
    pub fn took_knob(&mut self, taf: &str, knob: crate::knob::Knob) {
        self.knob_errors.remove(taf);
        self.knobs.insert(taf.to_string(), knob);
    }

    /// A dial that couldn't be read. What was read before stays drawn.
    pub fn knob_unread(&mut self, taf: &str, why: String) {
        self.knob_errors.insert(taf.to_string(), why);
    }

    /// Whether Home's list is to be read again: a card here names a taf that it doesn't have, made since on another device or by a yes
    /// given there. Once for each taf: one that isn't on the new list either was removed, and isn't looked for again and again.
    pub fn list_to_read(&mut self, listed: &[crate::coach_lines::Listed]) -> bool {
        let unknown: Vec<String> = self
            .thread
            .components
            .iter()
            .map(|c| &c.component)
            .filter_map(|c| match c.kind {
                Kind::Knob | Kind::AppEvent => c
                    .taf_id
                    .clone()
                    .filter(|id| !id.is_empty() && !listed.iter().any(|l| l.key == *id)),
                Kind::Result if crate::coach_lines::improved(c, listed).is_none() => {
                    c.taf.as_ref()?.improves.clone()
                }
                _ => None,
            })
            .collect();
        let mut new = false;
        for id in unknown {
            new |= self.looked_for.insert(id);
        }
        new
    }

    /// How much stands in the chat: a change of Coach's, or its yes, is something new there.
    fn stands(&self) -> (Option<String>, usize) {
        let t = &self.thread;
        (self.chat.clone(), t.messages.len() + t.components.len())
    }

    /// The tafs whose versions a card here is drawn from, and that weren't read since something came into this chat.
    pub fn versions_to_read(&self, listed: &[crate::coach_lines::Listed]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in self.thread.components.iter().map(|c| &c.component) {
            let id = match c.kind {
                Kind::Knob => c.taf_id.clone().filter(|i| !i.is_empty()),
                Kind::Result => crate::coach_lines::improved(c, listed).map(|l| l.key.clone()),
                _ => None,
            };
            if let Some(id) = id {
                if self.versions_at.get(&id) != Some(&self.stands()) && !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        out
    }

    /// A taf's versions as read, asked for while the chat stood as `stood`. What couldn't be read leaves what was.
    pub fn took_versions(
        &mut self,
        taf: &str,
        read: Option<crate::versions::VersionState>,
        stood: (Option<String>, usize),
    ) {
        if let Some(v) = read {
            self.versions.insert(taf.to_string(), v);
            self.versions_at.insert(taf.to_string(), stood);
        }
    }

    /// Something of the account's moved elsewhere: each taf's versions are to be read again. What was read stays till then.
    pub fn versions_moved(&mut self) {
        self.versions_at.clear();
    }

    /// The chat as it stands, for `took_versions`.
    pub fn as_it_stands(&self) -> (Option<String>, usize) {
        self.stands()
    }

    /// `readCardDraft`'s answer: the draft, kept and its error gone; or KIFF's reason, kept for
    /// the card while a draft read before stays drawn. A pick kept for this draft that its grant
    /// no longer serves (`kind_choices`) is dropped, and with it the preview read for the picks.
    pub fn took_draft(&mut self, id: &str, read: Result<crate::drafts::AgentDraft, String>) {
        match read {
            Ok(d) => {
                let key = crate::tool_kinds::pick_key(&d);
                if let Some(picks) = self.kind_picks.get(&key).cloned() {
                    let rows = crate::tool_kinds::rows(d.cards.as_deref().unwrap_or_default());
                    let kept: std::collections::BTreeMap<_, _> = picks
                        .iter()
                        .filter(|(a, k)| {
                            rows.iter()
                                .any(|r| &&r.action == a && r.choices.contains(k))
                        })
                        .map(|(a, k)| (a.clone(), *k))
                        .collect();
                    if kept != picks {
                        self.kind_previews.remove(&key);
                        if kept.is_empty() {
                            self.kind_picks.remove(&key);
                        } else {
                            self.kind_picks.insert(key, kept);
                        }
                    }
                }
                self.drafts.insert(id.to_string(), d);
                self.draft_errors.remove(id);
            }
            Err(why) => {
                self.draft_errors.insert(id.to_string(), why);
            }
        }
    }

    /// The person says a tool KIFF doesn't know only reads, on the Card of `draft` (`pickKind`):
    /// kept only where the row offers it, and any preview read for other picks is dropped, so the
    /// confirm refuses until one is read for these. Picking it again takes it back. True when the
    /// picks changed, so a preview is read.
    pub fn say_reads(&mut self, draft: &crate::drafts::AgentDraft, action: &str) -> bool {
        let key = crate::tool_kinds::pick_key(draft);
        let rows = crate::tool_kinds::rows(draft.cards.as_deref().unwrap_or_default());
        let now = self.kind_picks.get(&key).cloned().unwrap_or_default();
        let next = if now.get(action) == Some(&crate::tool_kinds::ToolKind::Read) {
            let mut n = now.clone();
            n.remove(action);
            n
        } else {
            match crate::tool_kinds::say_reads(&rows, &now, action) {
                Some(n) => n,
                None => return false,
            }
        };
        self.kind_previews.remove(&key);
        self.kind_pick_why.remove(&key);
        self.kind_pick_seq += 1;
        if next.is_empty() {
            self.kind_picks.remove(&key);
        } else {
            self.kind_picks.insert(key, next);
        }
        true
    }

    /// A preview read for the picks under `key` (`readKindPreview`), taken only if the picks are still those, unchanged since
    /// (`seq`, `kind_pick_seq` when it was asked for): a late answer for earlier picks changes nothing. Read at this id and version, it's kept and drawn. Refused, or read at another version,
    /// the picks go with it, as on the iPhone and the Mac (`kindPickWhy`): `why` is KIFF's reason, or the Card changed.
    pub fn took_preview(
        &mut self,
        key: &str,
        read_for: std::collections::BTreeMap<String, crate::tool_kinds::ToolKind>,
        seq: u64,
        read: Result<crate::drafts::AgentDraft, String>,
        changed: &str,
    ) {
        if seq != self.kind_pick_seq || self.kind_picks.get(key) != Some(&read_for) {
            return;
        }
        let why = match read {
            Ok(d) if crate::tool_kinds::pick_key(&d) == key => {
                self.kind_previews.insert(key.to_string(), (read_for, d));
                return;
            }
            Ok(_) => changed.to_string(),
            Err(why) => why,
        };
        self.kind_picks.remove(key);
        self.kind_previews.remove(key);
        self.kind_pick_why.insert(key.to_string(), why);
    }

    /// The preview drawn for `draft`: only one read for exactly the picks kept now.
    /// Setup's read Card for `ask` on `grant`, read for exactly that re-ask: none for another
    /// re-ask's or before KIFF answered.
    pub fn setup_reads_card(
        &self,
        grant: &str,
        ask: &crate::connections::SetupReadsAsk,
    ) -> Option<&crate::drafts::DraftCard> {
        self.setup_reads_cards
            .get(grant)
            .filter(|(digest, _)| *digest == ask.digest)
            .map(|(_, card)| card)
    }

    pub fn preview_of(
        &self,
        draft: &crate::drafts::AgentDraft,
    ) -> Option<&crate::drafts::AgentDraft> {
        let key = crate::tool_kinds::pick_key(draft);
        let picks = self.kind_picks.get(&key)?;
        self.kind_previews
            .get(&key)
            .filter(|(read_for, _)| read_for == picks)
            .map(|(_, d)| d)
    }

    /// What the Card step's confirm of `draft` carries (`tool_kinds::to_confirm`).
    #[allow(clippy::result_unit_err)]
    pub fn kinds_to_confirm(
        &self,
        draft: &crate::drafts::AgentDraft,
    ) -> Result<Option<crate::tool_kinds::Picked>, ()> {
        let key = crate::tool_kinds::pick_key(draft);
        crate::tool_kinds::to_confirm(
            draft,
            self.kind_picks.get(&key),
            self.kind_previews.get(&key),
        )
    }

    /// tafs cloud's thread read (`loadSetupThread`): with what was sent from here that it doesn't
    /// have yet, the wait settled, and what Coach's run never read shown as not sent.
    pub fn took(&mut self, mut thread: SetupThread, now: DateTime<Utc>) {
        self.keep_marks(&mut thread);
        let before = self.waits_for();
        let sent = not_with_the_run(std::mem::take(&mut self.sent), thread.steering.as_ref());
        let (messages, waiting) = merge(thread.messages.clone(), &sent, now);
        self.sent = waiting;
        self.thread = SetupThread { messages, ..thread };
        self.error = None;
        self.settle_awaiting(now);
        self.settle_steering(now);
        if self.waits_for() != before {
            self.forget_the_waiting_grant();
        }
    }

    /// Which card waits for the owner, and over what: another card, another request or another draft is another one.
    pub fn waits_for(&self) -> Option<String> {
        let s = crate::setup_shape::waiting(self)?;
        let c = &s.component;
        Some(
            [
                s.card_ref(),
                s.run.clone(),
                c.grant.clone().unwrap_or_default(),
                c.draft.clone().unwrap_or_default(),
                c.draft_version.clone().unwrap_or_default(),
            ]
            .join("/"),
        )
    }

    /// planque's list, read while `waited` was the card that waits (`waits_for`). A card that came since may be over a request
    /// that changed since: Coach chose its tools after its person signed in, say. So its request isn't kept from this list, and
    /// is read again. The first list of all is kept, unless Coach is at work as it lands: the card was there already.
    pub fn took_grants(&mut self, grants: Vec<crate::connections::Grant>, waited: Option<String>) {
        let first = self.grants.is_none() && self.thread.working.is_none();
        self.grants = Some(grants);
        if !first && self.waits_for() != waited {
            self.forget_the_waiting_grant();
        }
    }

    /// The waiting card's request, as held here, was read before the card came: it's no longer held, so the card says that it's
    /// reading and it's read again, where an old one would say that this computer can't approve.
    fn forget_the_waiting_grant(&mut self) {
        let id = crate::setup_shape::waiting(self).and_then(|s| s.component.grant.clone());
        if let (Some(id), Some(grants)) = (id, self.grants.as_mut()) {
            grants.retain(|g| g.id != id.trim());
        }
    }

    /// An approval that comes without its marks, tafs cloud having read planque's request too late, keeps the ones this very
    /// card came with last: else it grows and shrinks from read to read, and Refuse comes to stand where Approve was. The
    /// marks only say what's drawn: what's asked is held to planque's request and KIFF's draft as read, and to tafs cloud.
    fn keep_marks(&self, thread: &mut SetupThread) {
        for now in thread.components.iter_mut().filter(|s| {
            s.component.kind == Kind::Approval && s.component.signs.is_none() && s.answer.is_none()
        }) {
            let last = self.thread.components.iter().find(|b| {
                b.card_ref() == now.card_ref()
                    && b.component.grant == now.component.grant
                    && b.component.draft == now.component.draft
                    && b.component.draft_version == now.component.draft_version
            });
            if let Some(last) = last {
                now.component.signs = last.component.signs.clone();
                now.component.wider = now
                    .component
                    .wider
                    .take()
                    .or_else(|| last.component.wider.clone());
            }
        }
    }

    /// `settleSetupAwaiting`: the wait ends once tafs cloud says Coach is at work, once it
    /// answered after the owner wrote, or after two minutes.
    pub fn settle_awaiting(&mut self, now: DateTime<Utc>) {
        let Some(since) = self.awaiting else { return };
        let answered = self
            .thread
            .messages
            .iter()
            .any(|m| m.from == From::Taf && m.at >= since)
            || self.thread.components.iter().any(|c| c.first_at >= since)
            || waits_with_the_card(self.thread.steering.as_ref());
        if self.thread.working.is_some() || answered || now - since > Duration::seconds(120) {
            self.awaiting = None;
        }
    }

    /// `settleSetupSteering`: tafs cloud's `not_sent`, each shown once as not sent.
    fn settle_steering(&mut self, now: DateTime<Utc>) {
        let Some(s) = self.thread.steering.clone() else {
            return;
        };
        for (m, why) in &s.not_sent {
            let key = steering_key(&s, m);
            if self.settled.insert(key.clone()) {
                self.keep_unsent(&m.text, why, None, Some(key), now);
            }
        }
    }

    fn keep_unsent(
        &mut self,
        text: &str,
        why: &str,
        halted: Option<String>,
        settle: Option<String>,
        now: DateTime<Utc>,
    ) {
        self.unsent.push(Unsent {
            id: next_unsent(),
            text: text.into(),
            why: why.into(),
            at: now,
            halted,
            settle,
            busy: false,
            client_id: None,
            waits: crate::coach_send::Waits::No,
            files: Vec::new(),
        });
    }

    /// The messages this conversation's box kept as not sent (`coach_box`), back under its thread, in the order they were
    /// written; one it shows already stays once.
    pub fn unsent_back(&mut self, kept: &[Unsent]) {
        for u in kept {
            if self.unsent.iter().any(|x| x.id == u.id) {
                continue;
            }
            // Read again from the thread, it isn't a second row.
            if let Some(key) = &u.settle {
                self.settled.insert(key.clone());
            }
            self.unsent.push(u.clone());
        }
        self.unsent.sort_by_key(|u| u.at);
    }

    /// The composer's Send (`submitSetup`): a message now, or, while Coach works, to its run.
    pub fn submit(&mut self, text: &str, now: DateTime<Utc>) -> Submit {
        let text = text.trim();
        if text.is_empty() || self.setup.is_none() {
            return Submit::Stay;
        }
        if self.thinking() || self.sending {
            // No run yet: the message that starts it is still on its way.
            return match self.thread.working_run.clone() {
                Some(run) => Submit::Steer {
                    run,
                    text: text.into(),
                    client_id: self.message_id(),
                },
                None => Submit::Stay,
            };
        }
        match self.deliver(text, now) {
            Some(d) => Submit::Send(d),
            None => Submit::Stay,
        }
    }

    /// `deliverSetupOnce`'s start: the message shown at once, the way it was sent, until tafs
    /// cloud's copy takes its place. None when it isn't tried.
    pub fn deliver(&mut self, text: &str, now: DateTime<Utc>) -> Option<Delivery> {
        self.deliver_with(text, vec![], now)
    }

    /// `submitSetup` with files: a message of their own, the words with them or none
    /// (`deliverSetup(text, files:)`). None when it isn't tried.
    pub fn deliver_with(
        &mut self,
        text: &str,
        files: Vec<Attachment>,
        now: DateTime<Utc>,
    ) -> Option<Delivery> {
        let text = text.trim();
        if (text.is_empty() && files.is_empty()) || too_long(text) || self.setup.is_none() {
            return None;
        }
        if self.sending {
            return None;
        }
        self.sending = true;
        self.error = None;
        self.ended = None;
        let latest = self.thread.items().iter().map(|i| i.at()).max();
        let mine = ChatMessage {
            at: stamp(latest, now),
            from: From::Owner,
            kind: MessageKind::Message,
            text: text.into(),
            session: PENDING.into(),
            door: None,
            work: None,
            attachments: files.clone(),
            server_id: None,
            answers: None,
            delivered: None,
            counted: None,
            refused: None,
            page_turn: false,
        };
        let local = mine.id();
        self.sent.push(mine.clone());
        self.thread.messages.push(mine);
        Some(Delivery {
            local,
            text: text.into(),
            target: self.target(),
            generation: self.generation,
            files,
            client_id: self.message_id(),
            answers: None,
        })
    }

    fn drop_local(&mut self, local: &str) {
        self.sent.retain(|m| m.id() != local);
        self.thread.messages.retain(|m| m.id() != local);
    }

    /// An improvement's first message taken (`improve`): the conversation goes on in the chat
    /// tafs cloud answered with, as any other, and Coach is at work.
    pub fn improved(&mut self, d: &Delivery, sent: &Sent, now: DateTime<Utc>) {
        self.sending = false;
        self.improving = None;
        if let Some(id) = &sent.message {
            self.mark_sent(&d.local, id);
        }
        self.settle_chat(&sent.session);
        self.awaiting = Some(now);
    }

    /// Sent: the chat it went into is the one shown, a new chat after a hand-over is followed,
    /// and the copy takes tafs cloud's id. Coach is awaited until it answers.
    pub fn delivered(&mut self, d: &Delivery, sent: &Sent, now: DateTime<Utc>) {
        self.sending = false;
        self.settle_chat(&sent.session);
        self.follow_new_chat(&sent.session, sent.new_session, &d.local);
        if let Some(id) = &sent.message {
            self.mark_sent(&d.local, id);
        }
        self.awaiting = Some(now);
    }

    /// The stream opened for the message (`deliverSetupOnce`, streamed): Coach is at work, and
    /// its answer shows as it's written, its work block under what the thread holds now.
    pub fn streaming(&mut self, now: DateTime<Utc>) {
        self.sending = false;
        self.awaiting = Some(now);
        self.live_before = self.thread.items().iter().map(|i| i.id()).collect();
        self.live = Some(crate::stream::LiveAnswer::new(now.timestamp()));
    }

    /// One of the stream's events (`followSetupStream`), for the message on its way `sent`:
    /// what the app does next. tafs cloud moving the answer to a new chat (`followNewSetupChat`)
    /// makes that chat this stream's, so it says so in `moved`.
    pub fn stream_event(
        &mut self,
        w: &WordBook,
        e: &crate::stream::Event,
        sent: Option<&str>,
        f: &mut Following,
        moved: &mut bool,
    ) -> Result<Then, WordsError> {
        use crate::stream::{Event, LiveState, StepStatus};
        Ok(match e {
            Event::Session {
                session,
                new_session,
                run,
                message,
            } => {
                if self.follow_new_chat(session, *new_session, sent.unwrap_or_default()) {
                    *moved = true;
                }
                if let Some(live) = self.live.as_mut() {
                    live.session = Some(session.clone());
                    if run.is_some() {
                        live.run = run.clone();
                    }
                }
                self.settle_chat(session);
                if let (Some(sent), Some(message)) = (sent, message) {
                    self.mark_sent(sent, message);
                }
                Then::Draw
            }
            Event::Text(t) => {
                if let Some(live) = self.live.as_mut() {
                    live.text.push_str(t);
                    live.thinking.clear();
                }
                Then::Draw
            }
            Event::Thinking(t) => {
                if let Some(live) = self.live.as_mut() {
                    live.thinking.push_str(t);
                }
                Then::Draw
            }
            Event::State { state, words } => {
                if let Some(live) = self.live.as_mut() {
                    live.state = Some(LiveState {
                        state: state.clone(),
                        words: words.clone(),
                    });
                }
                f.waits_on_you = still_waits_on_you(f.waits_on_you, state);
                Then::Draw
            }
            Event::Activity { tool, step, call } => {
                // The step shows at once; the thread then picks up the words written so far.
                let words = match step {
                    Some(s) => Some(s.clone()),
                    None => crate::coach_lines::activity_words(w, tool)?,
                };
                if let Some(live) = self.live.as_mut() {
                    live.activity = words.clone();
                    live.began(tool, words.as_deref(), call.as_deref());
                }
                Then::Load(Loaded::ClearText)
            }
            Event::Step { call, status } => {
                if let Some(live) = self.live.as_mut() {
                    live.ended(Some(call), StepStatus::from_stream(status));
                }
                Then::Draw
            }
            Event::Component | Event::Said => Then::Load(Loaded::ClearText),
            Event::Part => Then::Load(Loaded::NewPart),
            Event::End { status, retry, .. } => {
                f.ended = Some(status.clone());
                f.retry = *retry;
                if status == "PAUSED" {
                    f.waits_on_you = true;
                }
                Then::Draw
            }
            Event::Held { .. } => {
                if let Some(live) = self.live.as_mut() {
                    live.ended(None, StepStatus::Held);
                }
                Then::Draw
            }
            // Coach's chat is a person's: no run there keeps a result card.
            Event::Broken | Event::Taken | Event::Result => Then::Draw,
        })
    }

    /// After the thread read an event asked for: the live bubble starts again, or, after a
    /// pause, the steps do, under what the thread holds now.
    pub fn after_load(&mut self, loaded: Loaded) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        match loaded {
            Loaded::ClearText => live.text.clear(),
            Loaded::NewPart => {
                live.new_part();
                self.live_before = self.thread.items().iter().map(|i| i.id()).collect();
            }
            Loaded::Keep => {}
        }
    }

    /// The stream is over, ended or dropped (`followSetupStream`'s end): Coach is no longer at
    /// work once the run ended, and how it ended shows when the owner should know. `text` is
    /// what started it, sent again by Retry. The live answer goes once the thread is read.
    pub fn stream_over(&mut self, f: &Following, text: &str) {
        if f.ended.is_some() {
            self.awaiting = None;
        }
        match f.ended.as_deref() {
            Some("ERROR") => {
                self.ended = Some(Ended::Failed {
                    retry: text.to_string(),
                    repeat: Repeat::Heard(f.retry),
                })
            }
            Some("CANCELLED") => self.ended = Some(Ended::Stopped),
            _ => {}
        }
    }

    /// The stream's answer is the thread's now: it goes.
    pub fn live_gone(&mut self) {
        self.live = None;
    }

    /// `setupLiveText`: the words being written now, unless the thread holds them already.
    pub fn live_text(&self) -> String {
        let Some(live) = &self.live else {
            return String::new();
        };
        if already_recorded(
            &live.text,
            live.session.as_deref(),
            live.started,
            &self.thread.messages,
        ) {
            String::new()
        } else {
            live.text.clone()
        }
    }

    /// `retrySetupRun`: the message the run that stopped part way started with, to send again.
    pub fn retry_run(&mut self) -> Option<String> {
        let again = self.try_again()?;
        self.ended = None;
        self.tried
            .extend(self.thread.failed.as_ref().map(|f| f.run.clone()));
        Some(again.text)
    }

    /// Try again under the line of a run that stopped part way, where sending its message again is safe.
    pub fn try_again(&self) -> Option<crate::run_failed::TryAgain> {
        crate::run_failed::try_again(
            self.ended.as_ref(),
            self.thread.failed.as_ref(),
            &self.thread.messages,
            &self.tried,
        )
    }

    /// Refused for want of the consent, or because the tafs wait for credits (`why`): the
    /// message leaves the thread, with no Not sent row, and goes back in the box.
    pub fn not_tried(&mut self, d: &Delivery, why: Option<String>) {
        self.sending = false;
        self.drop_local(&d.local);
        if why.is_some() {
            self.error = why;
        }
    }

    /// It didn't go: kept in the thread as not sent, with why.
    /// `answered`: tafs cloud's status, none when nothing answered (`retry_keeps_id`).
    pub fn not_sent(
        &mut self,
        d: &Delivery,
        why: &str,
        halted: Option<String>,
        answered: Option<u16>,
        now: DateTime<Utc>,
    ) {
        self.sending = false;
        self.drop_local(&d.local);
        self.keep_unsent(&d.text, why, halted, None, now);
        if let Some(u) = self.unsent.last_mut() {
            u.files = d.files.iter().map(crate::attach::Pending::up).collect();
        }
        if retry_keeps_id(answered) {
            self.unsent_id(&d.client_id);
        }
    }

    /// The id the next message goes under: a Retry's, else a new one.
    /// The next message is one tried before, under `id`; none, one of its own.
    pub fn same_message(&mut self, id: Option<String>) {
        self.reuse_id = id;
    }

    fn message_id(&mut self) -> String {
        self.reuse_id.take().unwrap_or_else(new_message_id)
    }

    /// The row just kept as not sent keeps its message's id, for Retry.
    fn unsent_id(&mut self, id: &str) {
        if let Some(u) = self.unsent.last_mut() {
            u.client_id = Some(id.into());
        }
    }

    /// Written to the run while Coach works (`steer`): shown at once, as the run now holds it.
    pub fn steered(&mut self, run: &str, text: &str, steered: &Steered, now: DateTime<Utc>) {
        // What kept an earlier message back is over: this one went.
        self.error = None;
        let current = self.thread.steering.take();
        self.thread.steering = Some(steered_into(current, run, text, steered, now));
        if matches!(steered, Steered::Kept { sent: Some(_), .. }) {
            self.awaiting = Some(now);
        }
    }

    /// A steer that didn't reach tafs cloud stays in the thread as not sent.
    pub fn steer_not_sent(
        &mut self,
        text: &str,
        id: &str,
        why: &str,
        halted: Option<String>,
        answered: Option<u16>,
        now: DateTime<Utc>,
    ) {
        self.keep_unsent(text, why, halted, None, now);
        if retry_keeps_id(answered) {
            self.unsent_id(id);
        }
    }

    /// `settleSetupChat`: once a new conversation's first message went, its chat is the one shown.
    pub fn settle_chat(&mut self, session: &str) {
        if self.fresh {
            self.drawn.clear();
            self.chat = Some(session.into());
            self.fresh = false;
        }
    }

    /// `followNewSetupChat`: tafs cloud started a new chat for the message just sent to a chat
    /// that had handed a taf over; it's the one shown, with that message.
    pub fn follow_new_chat(&mut self, session: &str, new_session: bool, sent: &str) -> bool {
        let Some(open) = &self.chat else { return false };
        if !new_session || session.is_empty() || open == session {
            return false;
        }
        self.generation += 1;
        self.chat = Some(session.into());
        self.fresh = false;
        self.drawn.clear();
        self.sent.retain(|m| m.id() == sent);
        self.thread = SetupThread {
            messages: self.sent.clone(),
            ..SetupThread::default()
        };
        true
    }

    /// `markSetupSent`: the message on its way takes tafs cloud's id.
    fn mark_sent(&mut self, local: &str, server: &str) {
        for m in self.sent.iter_mut().chain(self.thread.messages.iter_mut()) {
            if m.id() == local && m.server_id.is_none() {
                m.server_id = Some(server.into());
            }
        }
    }

    /// The chat Stop stops (`stopSetup`): the one at work, else the thread's. The wait ends.
    pub fn stop(&mut self) -> Option<String> {
        // A streamed message's own chat first: a new chat isn't the thread's latest yet.
        let session = self
            .live
            .as_ref()
            .and_then(|l| l.session.clone())
            .or_else(|| self.thread.working.clone())
            .or_else(|| self.thread.session())?;
        self.setup.as_ref()?;
        self.awaiting = None;
        Some(session)
    }

    /// Retry on a message that didn't go (`retrySetup`): its words to submit again, or none when
    /// its card was answered since (it's dropped then).
    pub fn retry(&mut self, id: u64) -> Option<(usize, Unsent)> {
        if self.sending {
            return None;
        }
        let at = self.unsent.iter().position(|u| u.id == id)?;
        let message = self.unsent.remove(at);
        if let Some(a) = Answer::parse(&message.text) {
            if self.thread.answer_to(&a.id).is_some() {
                return None;
            }
            let r = self.card_ref(&a.id);
            self.answered.insert(r);
        }
        // Sent again under its own id: tafs cloud acts on it once.
        self.reuse_id = message.client_id.clone();
        Some((at, message))
    }

    /// A retry that wasn't taken goes back in its place, its card answerable again.
    pub fn retry_back(&mut self, at: usize, message: Unsent) {
        self.reuse_id = None;
        if let Some(a) = Answer::parse(&message.text) {
            let r = self.card_ref(&a.id);
            self.answered.remove(&r);
        }
        let at = at.min(self.unsent.len());
        self.unsent.insert(at, message);
    }

    /// Written with no internet, or behind what waits for it: kept in the chat, and it goes by itself ([`crate::waiting`]).
    pub fn wait(
        &mut self,
        text: &str,
        files: Vec<crate::attach::Pending>,
        now: DateTime<Utc>,
    ) -> u64 {
        let id = next_unsent();
        self.unsent.push(crate::waiting::row(id, text, files, now));
        id
    }

    /// The message just kept as not sent was cut off by the internet going: it goes again by itself, under its id.
    pub fn cut_off(&mut self) {
        if let Some(u) = self.unsent.last_mut().filter(|u| u.client_id.is_some()) {
            u.waits = crate::coach_send::Waits::Tried;
        }
    }

    /// Where a waiting message's files are now, as they go up.
    pub fn files_now(&mut self, id: u64, files: &[crate::attach::Pending]) {
        if let Some(u) = self.unsent.iter_mut().find(|u| u.id == id) {
            u.files = files.to_vec();
        }
    }

    /// The next message that waited, to send now under its own id: none while one is on its way or a run is at work.
    pub fn next_waiting(&mut self, here: bool) -> Option<Unsent> {
        if self.sending || self.thinking() {
            return None;
        }
        let message = crate::waiting::next(here, &mut self.unsent)?;
        self.reuse_id = message.client_id.clone();
        Some(message)
    }

    /// Delete (`discardUnsent`): out of the thread, not sent. An answer's card can be answered
    /// again, on the card.
    pub fn discard(&mut self, id: u64) {
        let Some(message) = self.unsent.iter().find(|u| u.id == id).cloned() else {
            return;
        };
        self.unsent.retain(|u| u.id != id);
        if let Some(a) = Answer::parse(&message.text) {
            let r = self.card_ref(&a.id);
            self.answered.remove(&r);
        }
    }

    /// Edit (`editUnsent`): out of the thread, its words as the owner reads them.
    pub fn edit(&mut self, id: u64, w: &WordBook) -> Option<String> {
        let message = self.unsent.iter().find(|u| u.id == id)?.clone();
        self.unsent.retain(|u| u.id != id);
        if let Some(a) = Answer::parse(&message.text) {
            let r = self.card_ref(&a.id);
            self.answered.remove(&r);
        }
        crate::coach_lines::owner_words(w, &self.thread, &message.text).ok()
    }

    /// A card answered (`answer`): its ref, the answer as data and the chat it's in, or none
    /// when the card doesn't take that answer.
    pub fn answer(&mut self, id: &str, kind: Kind, text: &str) -> Option<CardSend> {
        self.answer_drawn(id, kind, text, None)
    }

    /// A card answered with what was drawn for it: a confirm's Agree over a notice's KIFF rows
    /// carries the digest of the rows drawn when the confirm was (`Thread::drawn_digest`), and its
    /// send is then signed with a fresh planque read proof. No other answer carries one.
    pub fn answer_drawn(
        &mut self,
        id: &str,
        kind: Kind,
        text: &str,
        rows_digest: Option<&str>,
    ) -> Option<CardSend> {
        self.unsent
            .retain(|u| Answer::parse(&u.text).is_none_or(|a| a.id != id));
        let setup = self.setup.clone()?;
        let value = answer_value(kind, text)?;
        let card_ref = self.card_ref(id);
        self.answered.insert(card_ref.clone());
        self.notes.remove(id);
        let session = self
            .thread
            .components
            .iter()
            .rev()
            .find(|c| c.card_ref() == card_ref)
            .map(|c| c.session.clone());
        let rows_digest = rows_digest
            .filter(|d| {
                kind == Kind::Confirm
                    && text == crate::coach::Component::AGREE
                    && !d.trim().is_empty()
            })
            .map(str::to_string);
        Some(CardSend {
            setup,
            id: id.into(),
            card_ref,
            body: answer_body_rows(&value, session.as_deref(), rows_digest.as_deref()),
            rows_digest,
        })
    }

    /// tafs cloud took it: the run goes on, and is followed as a message's.
    pub fn answer_taken(&mut self, a: &CardAnswered, now: DateTime<Utc>) {
        self.settle_chat(&a.session);
        self.awaiting = Some(now);
    }

    /// Not taken: the card can be answered again, with `note` under it when it says why.
    pub fn answer_not_taken(&mut self, card: &CardSend, note: Option<String>) {
        self.answered.remove(&card.card_ref);
        if let Some(n) = note {
            self.notes.insert(card.id.clone(), n);
        }
    }

    /// The chat was read again after `card`'s answer was refused with no words, and the card still stands there open: `note` goes
    /// under it, or the press would seem to have done nothing. A card that went on meanwhile says so by itself.
    pub fn refused_and_open(&mut self, card: &CardSend, note: Option<String>) {
        let open = self.thread.answer_to(&card.id).is_none()
            && self
                .thread
                .components
                .iter()
                .any(|s| s.card_ref() == card.card_ref && s.answer.is_none());
        if open && !self.notes.contains_key(&card.id) {
            self.answer_not_taken(card, note);
        }
    }

    /// Nothing in it yet (`coachChatIsEmpty`): no message, card or answer, sent or on its way.
    /// New conversation keeps it.
    pub fn is_empty(&self) -> bool {
        self.improving.is_none()
            && self.thread.items().is_empty()
            && self.sent.is_empty()
            && self.unsent.is_empty()
            && self
                .thread
                .steering
                .as_ref()
                .is_none_or(|s| s.held.is_none())
            && !self.thinking()
    }

    /// A chat archived (`archiveSetupChat`): out of the list; the one shown gives way to a new
    /// conversation. True when it did.
    pub fn archived(&mut self, session: &str) -> bool {
        self.chats.retain(|c| c.session != session);
        let shown = match &self.chat {
            Some(c) => c == session,
            None => self.thread.session().as_deref() == Some(session),
        };
        if shown {
            self.new_chat();
        }
        shown
    }

    /// A chat deleted for good: out of the lists, as an archived one, and the one shown gives way
    /// to a new conversation. True when it was the one shown.
    pub fn deleted(&mut self, session: &str) -> bool {
        self.archived(session)
    }

    /// A new conversation (`newSetupChat`): an empty chat, and the next message starts it.
    pub fn new_chat(&mut self) {
        self.generation += 1;
        self.drawn.clear();
        self.chat = None;
        self.fresh = true;
        self.thread = SetupThread::default();
        self.sent.clear();
        self.awaiting = None;
        self.unsent.clear();
        self.ended = None;
        self.error = None;
        self.sending = false;
        self.improving = None;
        self.live = None;
        self.live_before.clear();
    }

    /// `improveTaf`: a new conversation on the taf `id` (at tafs cloud) called `name`, whose first
    /// message goes through tafs cloud with the taf's context.
    pub fn improve(&mut self, id: &str, name: &str) {
        self.new_chat();
        self.improving = Some(Improving {
            id: id.into(),
            name: name.into(),
        });
    }

    /// One of Coach's chats reopened (`openSetupChat`): shown alone, and messages go on in it.
    pub fn open_chat(&mut self, session: &str) {
        self.generation += 1;
        self.drawn.clear();
        self.sending = false;
        self.chat = Some(session.into());
        self.fresh = false;
        self.unsent.clear();
        self.sent.clear();
        self.ended = None;
        self.improving = None;
        self.live = None;
        self.live_before.clear();
    }
}

/// A card's answer on its way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSend {
    pub setup: String,
    pub id: String,
    pub card_ref: String,
    pub body: Vec<u8>,
    /// The rows an Agree stands on: then it's sent with a fresh planque read proof.
    pub rows_digest: Option<String>,
}

/// A steered message's key: its run, time and words, hashed.
fn steering_key(s: &Steering, m: &SteeringMessage) -> String {
    use sha2::{Digest, Sha256};
    let at = m.at.timestamp_millis() as f64 / 1000.0;
    let digest = Sha256::digest(format!("coach|{}|{at}|{}", s.run, m.text).as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// `followSetup`'s reads, when nothing streams: the fallback's waits (`follow::COACH`, never
/// every second), for five minutes after the owner last wrote.
pub type Polls = crate::follow::Follow<SetupThread>;

/// Coach's thread's reads, from their first wait.
pub fn polls() -> Polls {
    crate::follow::Follow::new(&crate::follow::COACH, crate::follow::COACH_WINDOW)
}

impl Conversation {
    /// The owner's last message, by id: the reads' window starts again at each.
    pub fn last_owner(&self) -> Option<String> {
        self.thread
            .messages
            .iter()
            .rev()
            .find(|m| m.from == From::Owner)
            .map(ChatMessage::id)
    }

    /// What the reads' window starts again at: the owner wrote, a card came, a card was answered, or Coach began or ended a
    /// run. Writing alone left out a yes given on the phone, which nobody writes here: the chat stayed at "this device can't
    /// approve" while the taf was made.
    pub fn moved_by(&self) -> Option<String> {
        let cards = || {
            self.thread
                .components
                .iter()
                .filter(|s| matches!(s.component.kind, Kind::Approval | Kind::SignIn))
        };
        let answered = cards()
            .filter(|s| self.thread.answer_to(&s.component.id).is_some())
            .count();
        Some(format!(
            "{}|{}|{answered}|{}",
            self.last_owner().unwrap_or_default(),
            cards().count(),
            self.thread
                .working_run
                .as_ref()
                .or(self.thread.working.as_ref())
                .map_or("", String::as_str),
        ))
    }

    /// How long this thread is followed from there: longer while a card waits that the owner's phone may answer.
    pub fn followed_for(&self) -> std::time::Duration {
        if unread_with_the_run(self.thread.steering.as_ref()).is_some() {
            return crate::follow::COACH_CARD_WINDOW;
        }
        match crate::setup_shape::waiting(self).map(|s| s.component.kind) {
            Some(Kind::Approval | Kind::SignIn) => crate::follow::COACH_CARD_WINDOW,
            _ => crate::follow::COACH_WINDOW,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::{Question, QuestionChoice};

    fn v(b: &[u8]) -> Value {
        serde_json::from_slice(b).unwrap()
    }

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn contract(name: &str) -> Value {
        let path = format!(
            "{}/../../shared/contracts/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["answer"].clone()
    }

    #[test]
    fn a_message_tried_before_goes_again_under_its_own_id_and_the_next_has_another() {
        let mut c = Conversation {
            setup: Some("coach".into()),
            ..Conversation::default()
        };
        let mut sent = |id: Option<&str>| {
            c.new_chat();
            c.same_message(id.map(str::to_string));
            match c.submit("Refund the last order", Utc::now()) {
                Submit::Send(d) => d.client_id,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(sent(Some("m1")), "m1");
        let (next, after) = (sent(None), sent(None));
        assert!(next != "m1" && next != after);
    }

    #[test]
    fn a_message_tafs_cloud_answered_is_taken_even_when_its_answer_cant_be_read() {
        let body = br#"{"session":"s1","new_session":true}"#;
        assert_eq!(went(200, body), Went::Taken(Some("s1".into())));
        // Taken all the same: given back, its words would be sent twice.
        assert_eq!(went(202, b"{}"), Went::Taken(None));
        for refused in [401, 402, 429, 500] {
            assert_eq!(went(refused, body), Went::NotTaken);
        }
    }

    #[test]
    fn the_paths_escape_each_segment() {
        assert_eq!(messages_path("taf 1"), "/v1/tafs/taf%201/messages");
        assert_eq!(steer_path("taf-1"), "/v1/tafs/taf-1/steer");
        assert_eq!(stop_path("taf-1"), "/v1/tafs/taf-1/stop");
        assert_eq!(
            answer_path("taf-1", "a/b"),
            "/v1/tafs/taf-1/components/a%2Fb/answer"
        );
    }

    #[test]
    fn a_message_goes_where_coach_is_shown_and_follows_a_new_chat() {
        let fresh = ChatTarget::coach(true, Some("sess1"));
        assert_eq!(
            v(&message_body("Hi", &fresh, &[], None)),
            json!({"text": "Hi", "new_chat": true, "new_chat_after_handover": true})
        );
        let shown = ChatTarget::coach(false, Some("sess1"));
        assert_eq!(
            v(&message_body("Hi", &shown, &[], None)),
            json!({"text": "Hi", "session": "sess1", "new_chat_after_handover": true})
        );
        let live = ChatTarget::coach(false, None);
        assert_eq!(
            v(&message_body("Hi", &live, &[], None)),
            json!({"text": "Hi", "new_chat_after_handover": true})
        );
        assert_eq!(
            v(&steer_body("run2", "and refunds", None)),
            json!({"run": "run2", "text": "and refunds", "hold": true})
        );
        assert_eq!(v(&stop_body("sess1")), json!({"session": "sess1"}));
    }

    #[test]
    fn answers_decode_as_strictly_as_the_ipad() {
        assert_eq!(
            sent(br#"{"session":"s","new_session":false,"message":{"id":"run3.1"}}"#),
            Some(Sent {
                session: "s".into(),
                new_session: false,
                message: Some("run3.1".into())
            })
        );
        assert_eq!(
            sent(br#"{"session":"s","new_session":true}"#)
                .unwrap()
                .message,
            None
        );
        assert_eq!(sent(br#"{"session":"s"}"#), None);
        assert_eq!(
            sent(br#"{"session":"s","new_session":false,"message":{}}"#),
            None
        );
        assert_eq!(
            steered(br#"{"status":"RUNNING"}"#),
            Some(Steered::Taken {
                status: "RUNNING".into()
            })
        );
        assert_eq!(
            steered(br#"{"held":{"text":"x","at":"2026-10-16T12:00:00Z"}}"#),
            Some(Steered::Kept {
                sent: None,
                held: Some(SteeringMessage {
                    text: "x".into(),
                    at: at("2026-10-16T12:00:00Z")
                })
            })
        );
        assert_eq!(steered(br#"{"sent":{"run":"r"}}"#), None);
        assert!(stopped(br#"{"stopped":true}"#));
        assert!(stopped(br#"{"stopped":false}"#));
        assert!(!stopped(br#"{"stopped":"yes"}"#));
        assert_eq!(
            card_answered(br#"{"session":"s","run":"r","status":"RUNNING"}"#),
            Some(CardAnswered {
                session: "s".into(),
                run: "r".into(),
                status: "RUNNING".into()
            })
        );
        assert_eq!(card_answered(br#"{"session":"s","run":"r"}"#), None);
    }

    #[test]
    fn a_cards_answer_goes_as_data() {
        assert_eq!(
            v(&answer_body(
                &answer_value(Kind::Confirm, "live").unwrap(),
                Some("sess1")
            )),
            json!({"answer": "live", "session": "sess1"})
        );
        assert_eq!(answer_value(Kind::Confirm, ""), None);
        let q = answer_value(
            Kind::Questions,
            r#"{"limit":{"value":"50"},"days":{"values":["mon","tue"]},"why":{"own":"Busy"}}"#,
        )
        .unwrap();
        assert_eq!(
            v(&answer_body(&q, None)),
            json!({"answer": {"limit": {"value": "50"}, "days": {"values": ["mon", "tue"]}, "why": {"own": "Busy"}}})
        );
        // A field of another shape: not answers.
        assert_eq!(
            answer_value(Kind::Questions, r#"{"limit":{"value":5}}"#),
            None
        );
        assert_eq!(answer_value(Kind::Questions, "[]"), None);
        assert_eq!(answer_value(Kind::Notice, "x"), None);
    }

    #[test]
    fn this_computer_never_builds_an_approval_a_sign_in_or_a_drive_answer() {
        // Whatever the text, nothing that approves, signs in or starts a drive is built here:
        // only Decline (an approval, a drive) and Not now (a sign-in).
        for kind in [Kind::Approval, Kind::SignIn, Kind::Drive] {
            for text in [
                "approved",
                "approved, signed in",
                "already approved: g_1",
                "signed in",
                "failed: no key",
                "Declined",
                " declined",
                "declined, approved",
            ] {
                assert_eq!(answer_value(kind, text), None, "{kind:?} {text}");
            }
        }
        let said = |v: Option<AnswerValue>| v.map(|v| v.json());
        for kind in [Kind::Approval, Kind::Drive] {
            assert_eq!(
                said(answer_value(kind, "declined")),
                Some(json!("declined"))
            );
            assert_eq!(answer_value(kind, "not now"), None);
        }
        assert_eq!(
            said(answer_value(Kind::SignIn, "not now")),
            Some(json!("not now"))
        );
        assert_eq!(answer_value(Kind::SignIn, "declined"), None);
        // And so no answer to send for one, through the same path the app takes.
        let mut c = Conversation {
            setup: Some("coach".into()),
            ..Default::default()
        };
        assert!(c.answer("q1", Kind::Confirm, "live").is_some());
        assert!(c.answer("a1", Kind::Approval, "approved").is_none());
        assert!(c.answer("s1", Kind::SignIn, "signed in").is_none());
        assert!(c.answer("a1", Kind::Approval, "declined").is_some());
    }

    #[test]
    fn only_an_agree_on_a_confirm_carries_the_rows_digest() {
        let mut c = Conversation {
            setup: Some("coach".into()),
            ..Default::default()
        };
        let agree = c
            .answer_drawn("n1", Kind::Confirm, "agree", Some("d-rows"))
            .unwrap();
        assert_eq!(agree.rows_digest.as_deref(), Some("d-rows"));
        let body: Value = serde_json::from_slice(&agree.body).unwrap();
        assert_eq!(body["rows_digest"], json!("d-rows"));
        // Any other answer, or a blank digest, is sent without one.
        for (kind, text, digest) in [
            (Kind::Confirm, "disagree", Some("d-rows")),
            (Kind::Confirm, "live", Some("d-rows")),
            (Kind::Approval, "declined", Some("d-rows")),
            (Kind::Confirm, "agree", Some("  ")),
            (Kind::Confirm, "agree", None),
        ] {
            let sent = c.answer_drawn("n1", kind, text, digest).unwrap();
            assert_eq!(sent.rows_digest, None, "{kind:?} {text}");
            let body: Value = serde_json::from_slice(&sent.body).unwrap();
            assert!(body.get("rows_digest").is_none(), "{kind:?} {text}");
        }
    }

    #[test]
    fn a_refusal_is_read_as_one_body() {
        let r = Refusal::read(
            403,
            br#"{"error":"forbidden","code":"ai_consent_required","consent":{}}"#,
        );
        assert!(r.wants_consent());
        let r = Refusal::read(
            409,
            br#"{"code":"no_plan","words":"Choose a plan","halted":"me"}"#,
        );
        assert_eq!(r.halted, None);
        assert!(!r.wants_consent());
        // A field of another shape: none of it.
        let r = Refusal::read(403, br#"{"code":"ai_consent_required","blocking":[{}]}"#);
        assert_eq!(r.code, None);
        let r = Refusal::read(409, br#"{"code":"held_full","halted":"taf"}"#);
        assert_eq!(r.halted.as_deref(), Some("taf"));
    }

    fn mine(text: &str, at_: &str, server: Option<&str>) -> ChatMessage {
        ChatMessage {
            at: at(at_),
            from: From::Owner,
            kind: MessageKind::Message,
            text: text.into(),
            session: PENDING.into(),
            door: None,
            work: None,
            attachments: vec![],
            server_id: server.map(str::to_string),
            answers: None,
            delivered: None,
            counted: None,
            refused: None,
            page_turn: false,
        }
    }

    #[test]
    fn a_sent_message_stays_until_its_copy_lands_by_id() {
        let now = at("2026-10-16T12:01:00Z");
        let thread = vec![mine("Sí", "2026-10-16T12:00:00Z", Some("old"))];
        let sent = vec![mine("Sí", "2026-10-16T12:00:30Z", Some("new"))];
        // The same words with another id are never its copy.
        let (all, waiting) = merge(thread.clone(), &sent, now);
        assert_eq!((all.len(), waiting.len()), (2, 1));
        let mut copy = mine("Sí", "2026-10-16T12:00:31Z", Some("new"));
        copy.session = "sess1".into();
        let (all, waiting) = merge(vec![thread[0].clone(), copy], &sent, now);
        assert_eq!((all.len(), waiting.len()), (2, 0));
        // With no id, by its words; after two minutes, gone either way.
        let unmarked = vec![mine("Hi", "2026-10-16T12:00:30Z", None)];
        let (_, waiting) = merge(
            vec![mine("Hi", "2026-10-16T12:00:30Z", Some("x"))],
            &unmarked,
            now,
        );
        assert!(waiting.is_empty());
        let (_, waiting) = merge(vec![], &unmarked, at("2026-10-16T12:03:00Z"));
        assert!(waiting.is_empty());
        assert_eq!(
            stamp(Some(at("2026-10-16T12:05:00Z")), now),
            at("2026-10-16T12:05:00.001Z")
        );
        assert_eq!(stamp(None, now), now);
    }

    fn question(id: &str, multi: Option<bool>) -> Question {
        Question {
            id: id.into(),
            text: "?".into(),
            options: ["a", "b"]
                .iter()
                .map(|v| QuestionChoice {
                    value: v.to_string(),
                    label: v.to_uppercase(),
                    description: None,
                })
                .collect(),
            multi,
            note: None,
        }
    }

    #[test]
    fn a_questions_card_sends_once_each_question_is_answered() {
        let (one, many) = (question("one", None), question("many", Some(true)));
        let qs = vec![one.clone(), many.clone()];
        let mut s = QuestionSelection::default();
        s.pick(&one, "a");
        s.pick(&one, "b");
        assert_eq!(s.answer(&one), Some(QuestionPick::Choice("b".into())));
        assert_eq!(s.answered(&qs), 1);
        assert_eq!(s.send(&qs), None);
        s.pick(&many, "b");
        s.pick(&many, "a");
        assert_eq!(
            s.answer(&many),
            Some(QuestionPick::Choices(vec!["a".into(), "b".into()]))
        );
        assert_eq!(
            s.send(&qs).unwrap(),
            r#"{"many":{"values":["a","b"]},"one":{"value":"b"}}"#
        );
        // Something else… clears the picks; blank words are no answer.
        s.toggle_own(&one);
        assert_eq!(s.answer(&one), None);
        s.own.insert("one".into(), "  Mine ".into());
        assert_eq!(s.answer(&one), Some(QuestionPick::Own("Mine".into())));
        s.pick(&one, "a");
        assert!(!s.own_open.contains("one"));
    }

    fn conversation() -> Conversation {
        let t =
            SetupThread::read(&serde_json::to_vec(&contract("coach-conversation.json")).unwrap())
                .unwrap();
        let mut c = Conversation {
            setup: Some("taf-c".into()),
            chat: Some("sess1".into()),
            ..Conversation::default()
        };
        c.took(
            SetupThread { working: None, ..t },
            at("2026-10-16T13:00:00Z"),
        );
        c
    }

    #[test]
    fn a_streamed_answer_shows_as_written_and_ends_as_its_run_did() {
        use crate::stream::Event;
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let mut c = conversation();
        let now = at("2026-10-16T13:00:00Z");
        let Submit::Send(d) = c.submit("More refunds", now) else {
            panic!("not sent")
        };
        let before = c.thread.items().len();
        c.streaming(now);
        assert!(c.thinking() && !c.sending);
        assert_eq!(c.live_before.len(), before);
        let (mut f, mut moved) = (Following::default(), false);
        let mut take = |c: &mut Conversation, e: Event| {
            c.stream_event(&w, &e, Some(&d.local), &mut f, &mut moved)
                .unwrap()
        };
        let session = Event::Session {
            session: "sess1".into(),
            new_session: false,
            run: Some("run9".into()),
            message: Some("run9.in".into()),
        };
        assert_eq!(take(&mut c, session), Then::Draw);
        assert_eq!(c.live.as_ref().unwrap().run.as_deref(), Some("run9"));
        assert!(c
            .thread
            .messages
            .iter()
            .any(|m| m.server_id.as_deref() == Some("run9.in")));
        take(&mut c, Event::Text("Looking at ".into()));
        take(&mut c, Event::Text("your refunds.".into()));
        assert_eq!(c.live_text(), "Looking at your refunds.");
        // The live words, and no dots: the work block says what Coach does.
        let lines =
            crate::coach_lines::conversation_lines(&w, &c, &[], crate::sidebar::Mode::Kiff, now)
                .unwrap();
        assert_eq!(lines.live_text.as_deref(), Some("Looking at your refunds."));
        assert_eq!(lines.thinking, None);
        // A tool call: its step shows, and once the thread is read the bubble starts again.
        let activity = Event::Activity {
            tool: "tafs_state".into(),
            step: None,
            call: Some("c1".into()),
        };
        assert_eq!(take(&mut c, activity), Then::Load(Loaded::ClearText));
        c.after_load(Loaded::ClearText);
        assert_eq!(c.live_text(), "");
        let lines =
            crate::coach_lines::conversation_lines(&w, &c, &[], crate::sidebar::Mode::Kiff, now)
                .unwrap();
        let (work, place) = lines.live.unwrap();
        assert_eq!(work.line, w.line("coach.activity.tafs").unwrap());
        // Nothing recorded since it was asked: the block goes under the rest.
        assert_eq!(place, None);
        take(
            &mut c,
            Event::Step {
                call: "c1".into(),
                status: "done".into(),
            },
        );
        take(
            &mut c,
            Event::State {
                state: "waiting_for_you".into(),
                words: None,
            },
        );
        take(
            &mut c,
            Event::End {
                status: "ERROR".into(),
                stop: String::new(),
                done: vec![],
                code: None,
                words: None,
                retry: Some(true),
            },
        );
        assert!(f.waits_on_you && f.reads_home_at_end());
        c.stream_over(&f, &d.text);
        c.live_gone();
        assert!(c.awaiting.is_none() && c.live.is_none());
        assert_eq!(
            crate::coach_lines::ended(&w, &c).unwrap(),
            Some(crate::coach_lines::EndedLines::Failed {
                line: w.line("coach.stopped_part_way_before_finished").unwrap(),
                retry: None,
            })
        );
        // Its thread says that sending it again is safe, and in which words.
        c.thread.failed = Some(crate::run_failed::RunFailed {
            run: "r9".into(),
            words: "Coach stopped.".into(),
            retry: true,
            label: Some("Try again".into()),
        });
        assert_eq!(
            crate::coach_lines::ended(&w, &c).unwrap(),
            Some(crate::coach_lines::EndedLines::Failed {
                line: "Coach stopped.".into(),
                retry: Some("Try again".into()),
            })
        );
        assert_eq!(c.retry_run().as_deref(), Some("More refunds"));
        assert_eq!(c.ended, None);
        assert!(!moved);
    }

    /// Attack: Coach's chat, opened again after its run broke off, has no word of it.
    #[test]
    fn coachs_chat_read_again_says_that_its_run_failed() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        // tafs cloud's own, read as Coach's thread: its words, and the message that began that run.
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../shared/contracts/conversation-failed.json"
        );
        let file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let body = serde_json::to_vec(&file["answer"]).unwrap();
        let mut read = conversation();
        read.thread = SetupThread::read(&body).unwrap();
        let f = read.thread.failed.clone().expect("read");
        assert_eq!(
            crate::coach_lines::ended(&w, &read).unwrap(),
            Some(crate::coach_lines::EndedLines::Failed {
                line: f.words,
                retry: f.label,
            })
        );
        assert_eq!(read.retry_run().as_deref(), Some("Connect my Stripe"));
        let mut c = conversation();
        assert_eq!(crate::coach_lines::ended(&w, &c).unwrap(), None);
        assert!(!c.thread.messages.is_empty());
        let served = |retry| crate::run_failed::RunFailed {
            run: "r-none".into(),
            words: "Coach stopped part way.".into(),
            retry,
            label: None,
        };
        c.thread.failed = Some(served(true));
        // No message of this chat began that run, so nothing is offered.
        let line = Some(crate::coach_lines::EndedLines::Failed {
            line: "Coach stopped part way.".into(),
            retry: None,
        });
        assert_eq!(crate::coach_lines::ended(&w, &c).unwrap(), line);
        // A message on its way, or a new chat: the old failure isn't its answer.
        c.sending = true;
        assert_eq!(crate::coach_lines::ended(&w, &c).unwrap(), None);
        c.sending = false;
        c.fresh = true;
        assert_eq!(crate::coach_lines::ended(&w, &c).unwrap(), None);
        c.fresh = false;
        // Stopped by its person: that's what it says.
        c.ended = Some(Ended::Stopped);
        assert!(matches!(
            crate::coach_lines::ended(&w, &c).unwrap(),
            Some(crate::coach_lines::EndedLines::Stopped(_))
        ));
    }

    #[test]
    fn a_stream_that_drops_leaves_coach_at_work_and_home_unread() {
        let mut c = conversation();
        let now = at("2026-10-16T13:00:00Z");
        c.streaming(now);
        let f = Following::default();
        c.stream_over(&f, "hi");
        assert!(c.awaiting.is_some() && c.ended.is_none());
        assert!(!f.reads_home_at_end());
        // A new conversation drops the answer streaming in the last one.
        c.new_chat();
        assert!(c.live.is_none() && c.live_before.is_empty());
    }

    #[test]
    fn live_words_the_thread_holds_show_there_once() {
        let mut c = conversation();
        let m = c
            .thread
            .messages
            .iter()
            .find(|m| m.from == From::Taf)
            .unwrap()
            .clone();
        let mut live = crate::stream::LiveAnswer::new(m.at.timestamp());
        live.session = Some(m.session.clone());
        live.text = m.text.chars().take(5).collect();
        c.live = Some(live);
        assert_eq!(c.live_text(), "");
        // Another chat's, or written more than two minutes before the answer started: shown.
        c.live.as_mut().unwrap().session = Some("other".into());
        assert_eq!(c.live_text(), m.text.chars().take(5).collect::<String>());
        c.live.as_mut().unwrap().session = Some(m.session.clone());
        c.live.as_mut().unwrap().started = m.at.timestamp() + 121;
        assert!(!c.live_text().is_empty());
        assert!(still_waits_on_you(false, "waiting_for_you"));
        assert!(still_waits_on_you(true, "done"));
        assert!(!still_waits_on_you(true, "working"));
    }

    #[test]
    fn sending_shows_the_message_then_takes_tafs_clouds_copy() {
        let mut c = conversation();
        let now = at("2026-10-16T13:00:00Z");
        let n = c.thread.messages.len();
        let Submit::Send(d) = c.submit("  More refunds ", now) else {
            panic!("not sent")
        };
        assert_eq!(d.text, "More refunds");
        assert_eq!(d.target, ChatTarget::coach(false, Some("sess1")));
        assert!(c.sending);
        assert_eq!(c.thread.messages.len(), n + 1);
        // Busy: nothing else is tried.
        assert_eq!(c.deliver("again", now), None);
        c.delivered(
            &d,
            &Sent {
                session: "sess1".into(),
                new_session: false,
                message: Some("run3.in".into()),
            },
            now,
        );
        assert!(c.thinking() && !c.sending);
        assert_eq!(
            c.thread.messages.last().unwrap().server_id.as_deref(),
            Some("run3.in")
        );
        // A read without it keeps it; one with it takes its place.
        let mut read = c.thread.clone();
        read.messages.pop();
        c.took(read.clone(), now);
        assert_eq!(c.thread.messages.len(), n + 1);
        let mut copy = mine("More refunds", "2026-10-16T13:00:01Z", Some("run3.in"));
        copy.session = "sess1".into();
        read.messages.push(copy);
        read.working = Some("sess1".into());
        read.working_run = Some("run3".into());
        c.took(read, now);
        assert_eq!(c.thread.messages.len(), n + 1);
        assert_eq!(c.thread.messages.last().unwrap().session, "sess1");
        assert_eq!(c.awaiting, None);
        // At work: Send writes to its run.
        assert!(matches!(
            c.submit("and Stripe", now),
            Submit::Steer { run, text, client_id }
                if run == "run3" && text == "and Stripe" && client_id.len() == 36
        ));
        c.steered(
            "run3",
            "and Stripe",
            &Steered::Taken {
                status: "RUNNING".into(),
            },
            now,
        );
        assert_eq!(
            c.thread.steering.as_ref().unwrap().untaken[0].text,
            "and Stripe"
        );
        assert_eq!(c.stop().as_deref(), Some("sess1"));
    }

    /// Attack: "is it done?" while a card waits: it stood in the chat twice, as sent and as unread, with three dots under it as
    /// if Coach were writing.
    #[test]
    fn a_message_a_paused_run_holds_stands_once_with_no_dots() {
        let now = at("2026-12-26T01:44:10Z");
        let run = |status: &str, texts: &[&str]| Steering {
            run: "run1".into(),
            status: status.into(),
            untaken: texts
                .iter()
                .map(|t| SteeringMessage {
                    text: t.to_string(),
                    at: at("2026-12-26T01:44:02Z"),
                })
                .collect(),
            held: None,
            not_sent: vec![],
        };
        let ask = || mine("is it done?", "2026-12-26T01:44:00Z", None);
        let took = |sent: Vec<ChatMessage>, steering: Steering| {
            let mut c = Conversation {
                sent,
                awaiting: Some(at("2026-12-26T01:44:00Z")),
                ..Default::default()
            };
            let thread = SetupThread {
                steering: Some(steering),
                ..Default::default()
            };
            c.took(thread, now);
            (c.thread.messages.len(), c.awaiting.is_some())
        };
        assert_eq!(
            took(vec![ask()], run("PAUSED", &["is it done?"])),
            (0, false)
        );
        // What the run holds is followed for as long as a card is, whatever the card.
        let held = |s: Steering| Conversation {
            thread: SetupThread {
                steering: Some(s),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            held(run("PAUSED", &["is it done?"])).followed_for(),
            crate::follow::COACH_CARD_WINDOW
        );
        for over in [run("PAUSED", &[]), run("COMPLETED", &["is it done?"])] {
            assert_eq!(held(over).followed_for(), crate::follow::COACH_WINDOW);
        }
        // Written twice and one of them held: the other is still on its way.
        assert_eq!(
            took(vec![ask(), ask()], run("PAUSED", &["is it done?"])).0,
            1
        );
        // Other words, and a run that's over, take nothing away; at work, somebody is writing.
        assert_eq!(took(vec![ask()], run("PAUSED", &["and Stripe"])).0, 1);
        assert_eq!(took(vec![ask()], run("COMPLETED", &["is it done?"])).0, 1);
        assert_eq!(
            took(vec![ask()], run("RUNNING", &["is it done?"])),
            (0, true)
        );
    }

    #[test]
    fn a_refused_message_goes_back_or_stays_as_not_sent() {
        let mut c = conversation();
        let now = at("2026-10-16T13:00:00Z");
        let n = c.thread.messages.len();
        let Submit::Send(d) = c.submit("Hi", now) else {
            panic!()
        };
        c.not_tried(&d, None);
        assert_eq!(c.thread.messages.len(), n);
        assert!(c.unsent.is_empty() && !c.sending);
        let Submit::Send(d) = c.submit("Hi", now) else {
            panic!()
        };
        c.not_sent(&d, "offline", None, None, now);
        assert_eq!(c.thread.messages.len(), n);
        assert_eq!(c.unsent[0].text, "Hi");
        // Its row keeps the message's id: Retry goes under it again.
        assert_eq!(c.unsent[0].client_id.as_deref(), Some(d.client_id.as_str()));
        let id = c.unsent[0].id;
        let (place, back) = c.retry(id).unwrap();
        assert!(c.unsent.is_empty());
        let Submit::Send(again) = c.submit(&back.text, now) else {
            panic!()
        };
        assert_eq!(again.client_id, d.client_id);
        c.not_sent(&again, "offline", None, None, now);
        let (place2, back2) = c.retry(c.unsent[0].id).unwrap();
        assert_eq!(back2.client_id, back.client_id);
        let _ = place;
        c.retry_back(place2, back2);
        assert_eq!(c.unsent.len(), 1);
        let id = c.unsent[0].id;
        // Its menu: Copy copies it as written, Delete takes it out, unsent.
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let l = crate::coach_lines::unsent(&w, &c.thread, &c.unsent).unwrap();
        assert_eq!(
            (l[0].copy.as_str(), l[0].text.as_str(), l[0].delete.as_str()),
            ("Copy", "Hi", "Delete")
        );
        c.discard(id);
        assert!(c.unsent.is_empty());
        c.discard(id);
        assert!(c.submit(&"x".repeat(CHAT_LIMIT + 1), now) == Submit::Stay);
        // As tafs cloud counts: an emoji is two, and the spaces around the words are none.
        assert!(!too_long(&format!("  {}  ", "😀".repeat(CHAT_LIMIT / 2))));
        assert!(too_long(&"😀".repeat(CHAT_LIMIT / 2 + 1)));
        assert!(!too_long(&"é".repeat(CHAT_LIMIT)));
    }

    #[test]
    fn an_improvement_first_message_goes_with_the_tafs_context() {
        assert_eq!(improve_path("taf 1"), "/v1/tafs/taf%201/improve");
        assert_eq!(
            v(&improve_body("Make it faster")),
            json!({"text": "Make it faster"})
        );
        // The session's, as any message: not one of the device-signed routes.
        assert!(!crate::signed::signed_at_cloud(
            "POST",
            &improve_path("taf_1")
        ));
        let mut c = conversation();
        c.improve("taf_1", "Refunds");
        assert!(c.fresh && c.improving.is_some() && !c.is_empty());
        let now = at("2026-10-16T13:00:00Z");
        let Submit::Send(d) = c.submit("Make it faster", now) else {
            panic!()
        };
        c.improved(
            &d,
            &Sent {
                session: "sess7".into(),
                new_session: true,
                message: None,
            },
            now,
        );
        assert_eq!(c.improving, None);
        assert_eq!(c.chat.as_deref(), Some("sess7"));
        assert!(c.thinking() && !c.sending);
        // Another chat reopened is on no taf.
        c.improve("taf_1", "Refunds");
        c.open_chat("sess2");
        assert_eq!(c.improving, None);
    }

    #[test]
    fn a_new_conversation_starts_empty_and_settles_on_its_chat() {
        let mut c = conversation();
        c.new_chat();
        assert!(c.fresh && c.thread.messages.is_empty());
        let now = at("2026-10-16T13:00:00Z");
        let Submit::Send(d) = c.submit("New job", now) else {
            panic!()
        };
        assert!(d.target.new_chat && d.target.session.is_none());
        c.delivered(
            &d,
            &Sent {
                session: "sess9".into(),
                new_session: true,
                message: None,
            },
            now,
        );
        assert_eq!((c.chat.as_deref(), c.fresh), (Some("sess9"), false));
        // A chat that had handed a taf over: tafs cloud's new one is followed.
        let g = c.generation;
        assert!(c.follow_new_chat("sess10", true, &d.local));
        assert_eq!(c.chat.as_deref(), Some("sess10"));
        assert_eq!(c.generation, g + 1);
        assert_eq!(c.thread.messages.len(), 1);
    }

    /// A Start with no plan, on a taf that changed, or on a computer that only views: each says why, in tafs cloud's words.
    /// This app's own line is for a refusal that says nothing.
    #[test]
    fn a_refused_card_says_what_tafs_cloud_said() {
        let fixed = || Some("Tap it again.".to_string());
        for (status, body, says) in [
            (
                409,
                r#"{"error":"Choose a plan to start it.","code":"no_plan","words":"Choisissez une formule."}"#,
                Some("Choisissez une formule."),
            ),
            (
                409,
                r#"{"error":"changed","code":"start_changed","words":"Refunds a changé."}"#,
                Some("Refunds a changé."),
            ),
            (
                403,
                r#"{"error":"view_only","code":"view_only","words":"Démarrez-le sur votre téléphone."}"#,
                Some("Démarrez-le sur votre téléphone."),
            ),
            // tafs cloud's error is for a program: never under a card.
            (
                409,
                r#"{"error":"the card doesn't wait for an answer any more: read the conversation","code":"card_not_waiting"}"#,
                None,
            ),
            (
                500,
                r#"{"error":"something went wrong on tafs cloud"}"#,
                Some("Tap it again."),
            ),
            (409, r#"{"words":" "}"#, None),
            (409, "", None),
            (500, "<html>", Some("Tap it again.")),
        ] {
            let r = Refusal::read(status, body.as_bytes());
            assert_eq!(r.under_card(fixed()).as_deref(), says, "{status} {body}");
        }
    }

    /// Attack: an answer is refused with no words, the card stands there open as before, and the press seems to have done
    /// nothing. One answered meanwhile is told by its answer alone, and words that came with a refusal stay.
    #[test]
    fn a_card_refused_without_words_says_so_only_while_it_stands_open() {
        let mut c = conversation();
        let send = c
            .answer("limits", Kind::Questions, r#"{"limit":{"value":"50"}}"#)
            .unwrap();
        c.answer_not_taken(&send, None);
        c.refused_and_open(&send, Some("Tap it again.".into()));
        assert_eq!(c.notes.get("limits"), None, "it went on meanwhile");
        for s in &mut c.thread.components {
            if s.component.id == "limits" {
                s.answer = None;
            }
        }
        c.refused_and_open(&send, Some("Tap it again.".into()));
        assert_eq!(c.notes["limits"], "Tap it again.");
        c.refused_and_open(&send, Some("Another.".into()));
        assert_eq!(c.notes["limits"], "Tap it again.", "what it says stays");
    }

    #[test]
    fn a_card_answer_is_marked_until_tafs_cloud_takes_it() {
        let mut c = conversation();
        // The contract's questions card was written past: answering it goes as data.
        let send = c
            .answer("limits", Kind::Questions, r#"{"limit":{"value":"50"}}"#)
            .unwrap();
        assert_eq!(send.card_ref, "sess1#limits");
        assert_eq!(
            v(&send.body),
            json!({"answer": {"limit": {"value": "50"}}, "session": "sess1"})
        );
        assert!(c.is_answered("limits"));
        c.answer_not_taken(&send, Some("didn't reach".into()));
        assert!(!c.is_answered("limits"));
        assert_eq!(
            c.notes.get("limits").map(String::as_str),
            Some("didn't reach")
        );
        assert_eq!(c.answer("limits", Kind::Notice, "x"), None);
    }

    #[test]
    fn reads_follow_the_owners_last_message_and_never_every_second() {
        let mut c = conversation();
        let before = c.last_owner();
        let now = at("2026-10-16T13:00:00Z");
        let Submit::Send(_) = c.submit("Again", now) else {
            panic!()
        };
        assert!(c.last_owner().is_some() && c.last_owner() != before);
        // Working or not, the first wait is 3 s, then longer while nothing changes.
        c.awaiting = Some(now);
        assert_eq!(polls().step_now(), std::time::Duration::from_secs(3));
    }

    #[test]
    fn archiving_the_chat_shown_starts_a_new_one() {
        assert_eq!(
            archive_path("taf-1", "sess 1"),
            "/v1/tafs/taf-1/chats/sess%201/archive"
        );
        assert_eq!(
            unarchive_path("taf-1", "s"),
            "/v1/tafs/taf-1/chats/s/unarchive"
        );
        assert_eq!(archived_path("taf-1"), "/v1/tafs/taf-1/chats/archived");
        assert_eq!(archived(br#"{"archived":true}"#), Some(true));
        assert_eq!(archived(br#"{"archived":"yes"}"#), None);
        let mut c = conversation();
        assert!(!c.is_empty());
        assert!(!c.archived("other"));
        assert!(!c.fresh);
        assert!(c.archived("sess1"));
        assert!(c.fresh && c.is_empty());
        let mut c = conversation();
        c.open_chat("sess2");
        assert_eq!(c.chat.as_deref(), Some("sess2"));
        assert!(!c.fresh);
    }

    fn delete_words_en() -> DeleteWords {
        delete_words(DELETE_LIST).unwrap()
    }

    const DELETE_LIST: &[u8] = br#"{"chats":[],"delete":{"item":"Delete conversation","confirm_title":"Delete this conversation?","confirm_body":"Its messages and the files you added to it are deleted now, for good.","confirm_button":"Delete","failed":"It wasn't deleted. Check that you're online and try again."}}"#;

    #[test]
    fn a_chat_deleted_for_good_goes_by_tafs_clouds_answer() {
        assert_eq!(
            delete_path("taf-1", "sess 1"),
            "/v1/tafs/taf-1/chats/sess%201"
        );
        // Never signed, unlike deleting a taf (`DELETE /v1/tafs/{id}`).
        assert!(!crate::signed::signed_at_cloud(
            "DELETE",
            &delete_path("taf-1", "sess1")
        ));
        let words = delete_words_en();
        assert_eq!(words.item, "Delete conversation");
        assert_eq!(words.confirm_button, "Delete");
        // All of them, or none.
        for gone in [
            "item",
            "confirm_title",
            "confirm_body",
            "confirm_button",
            "failed",
        ] {
            let mut v: Value = serde_json::from_slice(DELETE_LIST).unwrap();
            v["delete"].as_object_mut().unwrap().remove(gone);
            assert_eq!(delete_words(v.to_string().as_bytes()), None, "{gone}");
            v["delete"][gone] = json!("  ");
            assert_eq!(delete_words(v.to_string().as_bytes()), None, "{gone} blank");
            v["delete"][gone] = json!(1);
            assert_eq!(
                delete_words(v.to_string().as_bytes()),
                None,
                "{gone} a number"
            );
        }
        assert_eq!(delete_words(br#"{"chats":[]}"#), None);
        assert_eq!(delete_words(br#"{"chats":[],"delete":"Delete"}"#), None);
        // Taken, or not this person's or already gone: it leaves the lists.
        let taken = br#"{"session":"sess1","deleted":true}"#;
        assert_eq!(delete_outcome(Some(200), taken, &words), Deleted::Gone);
        assert_eq!(delete_outcome(Some(204), b"", &words), Deleted::Gone);
        assert_eq!(
            delete_outcome(Some(404), br#"{"error":"no such chat"}"#, &words),
            Deleted::Gone
        );
        // Still working or waiting: tafs cloud's own words.
        let busy = br#"{"error":"This conversation is still working or waiting for you. Stop it or answer it first, then delete it."}"#;
        assert_eq!(
            delete_outcome(Some(409), busy, &words),
            Deleted::Stays(
                "This conversation is still working or waiting for you. Stop it or answer it first, then delete it."
                    .into()
            )
        );
        // A 409 with no words, any other failure, or no answer: the list's failed line.
        let failed = Deleted::Stays(words.failed.clone());
        assert_eq!(delete_outcome(Some(409), b"", &words), failed);
        assert_eq!(
            delete_outcome(Some(409), br#"{"error":" "}"#, &words),
            failed
        );
        assert_eq!(
            delete_outcome(Some(503), br#"{"error":"x"}"#, &words),
            failed
        );
        assert_eq!(delete_outcome(Some(400), b"", &words), failed);
        assert_eq!(delete_outcome(Some(0), b"", &words), failed);
        assert_eq!(delete_outcome(None, b"", &words), failed);
        // Gone, the one shown gives way to a new conversation; another leaves it as it is.
        let mut c = conversation();
        assert!(!c.deleted("other"));
        assert!(!c.fresh);
        assert!(c.deleted("sess1"));
        assert!(c.fresh && c.is_empty());
    }

    #[test]
    fn the_owners_message_keeps_its_place_when_tafs_clouds_copy_lands() {
        use crate::coach_lines::{conversation_lines, Line};
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let mut c = conversation();
        let now = at("2026-10-16T13:00:00Z");
        let Submit::Send(d) = c.submit("And chargebacks", now) else {
            panic!()
        };
        c.delivered(
            &d,
            &Sent {
                session: "sess1".into(),
                new_session: false,
                message: Some("run3.in".into()),
            },
            now,
        );
        let mode = crate::sidebar::Mode::Kiff;
        let drawn = conversation_lines(&w, &c, &[], mode, now).unwrap();
        c.drawn = drawn.order.clone();
        let last = |l: &crate::coach_lines::CoachLines| {
            l.lines
                .iter()
                .rev()
                .find_map(|x| match x {
                    Line::Owner { text, .. } => Some(text.clone()),
                    Line::Coach { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(last(&drawn), "And chargebacks");
        // tafs cloud's copy carries its own time, before Coach's last words: it stays last.
        let mut read = c.thread.clone();
        read.messages.retain(|m| m.session != PENDING);
        let mut copy = mine("And chargebacks", "2026-10-16T12:00:30Z", Some("run3.in"));
        copy.session = "sess1".into();
        read.messages.push(copy);
        c.took(read.clone(), now);
        let steady = conversation_lines(&w, &c, &[], mode, now).unwrap();
        assert_eq!(last(&steady), "And chargebacks");
        // Drawn from nothing, it's in the thread's own order.
        c.drawn.clear();
        let own = conversation_lines(&w, &c, &[], mode, now).unwrap();
        assert_eq!(last(&own), "Refunds is set up.");
    }

    #[test]
    fn the_thread_is_in_its_latest_chat() {
        let c = conversation();
        assert_eq!(c.thread.session().as_deref(), Some("sess1"));
        assert_eq!(SetupThread::default().session(), None);
    }
}
