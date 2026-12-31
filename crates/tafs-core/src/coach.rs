//! Coach's conversation (`TafsCloud.setupThread`, `SetupComponent`, `SetupThread`): which taf is
//! Coach's (`GET /v1/setup`), its chats (`GET /v1/tafs/{id}/chats`), and one conversation
//! (`GET /v1/tafs/{id}/conversation[/{session}]`), each decoded exactly as strictly or as
//! leniently as the iPad's decoders: a synthesized field fails the whole read when it is of
//! another shape, a field the iPad reads with `try?` is none instead, and a card or a line the
//! app can't read is left out, never the thread with it.

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};

use crate::work::segment;

pub(crate) type Read<T> = Result<T, ()>;

// MARK: Reading JSON as Swift's `Decodable` does.

pub(crate) fn field<'a>(v: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    match v.get(key) {
        None | Some(Value::Null) => None,
        Some(x) => Some(x),
    }
}

/// `decode(String.self)`: there, and a string.
pub(crate) fn text(v: &Map<String, Value>, key: &str) -> Read<String> {
    field(v, key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or(())
}

/// `decodeIfPresent(String.self)`: absent or null is none, another shape fails.
pub(crate) fn text_if(v: &Map<String, Value>, key: &str) -> Read<Option<String>> {
    match field(v, key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(()),
    }
}

/// `try? decodeIfPresent(String.self)`: anything but a string is none.
pub(crate) fn text_lenient(v: &Map<String, Value>, key: &str) -> Option<String> {
    text_if(v, key).ok().flatten()
}

pub(crate) fn bool_if(v: &Map<String, Value>, key: &str) -> Read<Option<bool>> {
    match field(v, key) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(()),
    }
}

pub(crate) fn int(v: &Value) -> Read<i64> {
    v.as_i64().ok_or(())
}

pub(crate) fn int_if(v: &Map<String, Value>, key: &str) -> Read<Option<i64>> {
    field(v, key).map(int).transpose()
}

/// `KIFFClient.decoder`'s dates: RFC 3339, with or without fractional seconds.
pub(crate) fn date_of(v: &Value) -> Read<DateTime<Utc>> {
    let s = v.as_str().ok_or(())?;
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|_| ())
}

pub(crate) fn date(v: &Map<String, Value>, key: &str) -> Read<DateTime<Utc>> {
    date_of(field(v, key).ok_or(())?)
}

pub(crate) fn object(v: &Value) -> Read<&Map<String, Value>> {
    v.as_object().ok_or(())
}

/// `decodeIfPresent([T].self)`: absent or null is none; not an array, or one element that fails,
/// fails.
pub(crate) fn array_if<T>(
    v: &Map<String, Value>,
    key: &str,
    each: impl Fn(&Value) -> Read<T>,
) -> Read<Option<Vec<T>>> {
    match field(v, key) {
        None => Ok(None),
        Some(Value::Array(a)) => a.iter().map(each).collect::<Read<Vec<T>>>().map(Some),
        Some(_) => Err(()),
    }
}

pub(crate) fn array<T>(
    v: &Map<String, Value>,
    key: &str,
    each: impl Fn(&Value) -> Read<T>,
) -> Read<Vec<T>> {
    array_if(v, key, each)?.ok_or(())
}

pub(crate) fn strings(v: &Value) -> Read<String> {
    v.as_str().map(str::to_string).ok_or(())
}

/// `ChatMessage.line`: as written, without the space around it; none for a blank one.
pub fn line(words: Option<&str>) -> Option<String> {
    let t = words?.trim();
    (!t.is_empty()).then(|| t.to_string())
}

// MARK: The setup read.

/// `GET /v1/setup`: the account's Coach, read as `setupRead`'s `CloudTaf?` (every field it
/// declares, as strictly), or none before it is started.
pub const SETUP_PATH: &str = "/v1/setup";

/// An answer of another shape than the iPad reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

/// Coach's id at tafs cloud, from `GET /v1/setup`; `Ok(None)` when the account has no Coach yet.
/// An answer of another shape is an error, as the iPad's read throws.
pub fn setup_id(body: &[u8]) -> Result<Option<String>, Unreadable> {
    setup_id_of(body).map_err(|_| Unreadable)
}

/// Coach's agent in KIFF (`kiff_agent`), from the same `GET /v1/setup` read whole: what KIFF's
/// held calls name as their `subject` when they're Coach's. None before Coach is started, or when
/// tafs cloud names none; an answer of another shape is an error, as for [`setup_id`].
pub fn setup_agent(body: &[u8]) -> Result<Option<String>, Unreadable> {
    setup_id_of(body).map_err(|_| Unreadable)?;
    let v: Value = serde_json::from_slice(body).map_err(|_| Unreadable)?;
    Ok(v.get("setup")
        .and_then(|s| s.get("kiff_agent"))
        .and_then(Value::as_str)
        .filter(|a| !a.trim().is_empty())
        .map(str::to_string))
}

fn setup_id_of(body: &[u8]) -> Read<Option<String>> {
    let v: Value = serde_json::from_slice(body).map_err(|_| ())?;
    let top = object(&v)?;
    text_if(top, "time_zone")?;
    let Some(s) = field(top, "setup") else {
        return Ok(None);
    };
    let s = object(s)?;
    let id = text(s, "id")?;
    text(s, "name")?;
    text(s, "job")?;
    text_if(s, "kiff_agent")?;
    text(s, "status")?;
    if let Some(d) = field(s, "next_run") {
        date_of(d)?;
    }
    if let Some(d) = field(s, "last_run") {
        date_of(d)?;
    }
    bool_if(s, "unscheduled")?;
    array_if(s, "results", |x| Ok(x.clone()))?;
    for k in [
        "time_zone_words",
        "schedule_time_zone",
        "schedule_time_zone_words",
        "next_run_words",
    ] {
        text_if(s, k)?;
    }
    Ok(Some(id))
}

// MARK: Chats.

/// One of Coach's chats (`TafsCloud.Chat`), named by its first words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub session: String,
    pub started: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    pub title: String,
}

/// `GET /v1/tafs/{id}/chats`.
pub fn chats_path(taf: &str) -> String {
    format!("/v1/tafs/{}/chats", segment(taf))
}

/// The chats, newest first, as strictly as `chats(_:)`: one it can't read fails the list.
pub fn chats(body: &[u8]) -> Option<Vec<Chat>> {
    let v: Value = serde_json::from_slice(body).ok()?;
    array(object(&v).ok()?, "chats", |c| {
        let c = object(c)?;
        Ok(Chat {
            session: text(c, "session")?,
            started: date(c, "started")?,
            updated: date(c, "updated")?,
            title: text(c, "title")?,
        })
    })
    .ok()
}

/// The conversation Coach opens on at launch (`loadSetupThread`): the newest by its last change,
/// the earlier ones under Previous conversations, never several together.
pub fn newest(chats: &[Chat]) -> Option<&Chat> {
    // `max(by:)` keeps the last of equals.
    chats
        .iter()
        .fold(None, |best: Option<&Chat>, c| match best {
            Some(b) if c.updated < b.updated => Some(b),
            _ => Some(c),
        })
}

// MARK: The conversation.

/// What this app's cards draw that not every version did, said with each read of Coach's chat: a taf with no app whose draft
/// holds Cards stands under KIFF's own lines. tafs cloud marks such a card as one to sign only for an app that says so.
pub const DRAWS: &[&str] = &["no_app_cards"];

/// `setupThread(_:session:proof:can:)`'s path: the conversation, or one chat of it, and `?can=`
/// in Coach's: a change's card, and with a proof the steps signed here beyond connect and cards, of which this computer has none,
/// and what its cards draw ([`DRAWS`]). A taf's own chat says none (`can` empty).
pub fn conversation_path(taf: &str, session: Option<&str>, proof: bool, can: &[&str]) -> String {
    let mut path = format!("/v1/tafs/{}/conversation", segment(taf));
    if let Some(s) = session {
        path.push('/');
        path.push_str(&segment(s));
    }
    // Coach's chat (`can` isn't empty): a change's card is drawn with its yes on it, for words as for hours, whoever reads. Without
    // the word tafs cloud sends a change of words with "See version" alone.
    if !can.is_empty() {
        path.push_str("?can=change_card");
        if proof {
            path.push(',');
            path.push_str(&can.join(","));
        }
    }
    path
}

/// The session of a message on its way, until tafs cloud's copy takes its place.
pub const PENDING: &str = "pending";

/// Who wrote a message. A call's turns (`spoken: true`, only in the taf's own chat, which asks
/// for them) are the person's words said in the call (`OwnerSpoken`) and the voice's (`Voice`):
/// never a message typed here, never the taf's answer, so nothing that reads the owner's last
/// message or the taf's answer ever counts one. They start no run and answer no card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Owner,
    Taf,
    OwnerSpoken,
    Voice,
}

impl From {
    /// Said in a call: drawn as a call's turn, and read by nothing else.
    pub fn spoken(self) -> bool {
        matches!(self, From::OwnerSpoken | From::Voice)
    }
}

/// A message, or a run's kickoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    Kickoff,
    Message,
}

/// A door's message or its answer (`DoorMark`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorMark {
    pub app: String,
    pub from: Option<String>,
    pub subject: Option<String>,
    pub reply: Option<String>,
    pub why: Option<String>,
}

/// One step of a message's work (`Work.Step`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkStep {
    pub tool: String,
    pub error: bool,
    pub not_made: bool,
}

/// How long it worked, and the tools it called, in order (`Work`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub ms: i64,
    pub steps: Vec<WorkStep>,
}

/// A file attached to a message (`AttachmentRef`), never its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub kind: String,
    pub media_type: String,
    pub name: String,
    pub size: i64,
}

/// A refused connection's lines (`ChatMessage.Refused`), each tafs cloud's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub words: String,
    pub why: Option<String>,
    pub next: String,
}

impl Refused {
    /// Its lines, in order, the blank ones left out.
    pub fn lines(&self) -> Vec<String> {
        [
            Some(self.words.as_str()),
            self.why.as_deref(),
            Some(&self.next),
        ]
        .into_iter()
        .filter_map(line)
        .collect()
    }
}

/// Whether this build knows who a message is from: the person (`owner`), the taf (`taf`), and,
/// in a chat that asks for a call's turns (`spoken`), the voice (`voice`). tafs cloud may add
/// others, served only to builds that read them.
pub fn known_sender(from: &str, spoken: bool) -> bool {
    matches!(from, "owner" | "taf") || (spoken && from == "voice")
}

/// A thread's `messages`, as Coach reads them: a call's turn (`spoken: true`, or the voice's) is
/// left out, as is one from a sender this build doesn't know: never the thread, and never drawn
/// as the taf's or as typed. Any other message it can't read fails the thread, as does a
/// `messages` that isn't a list.
pub(crate) fn messages(r: &Map<String, Value>) -> Read<Vec<ChatMessage>> {
    read_messages(r, false)
}

/// A taf's own chat's `messages`, asked with `?spoken_turns=1`: a call's turns are read as said
/// in the call (`From::OwnerSpoken`, `From::Voice`), and a sender this build doesn't know is
/// still left out.
pub(crate) fn messages_with_spoken(r: &Map<String, Value>) -> Read<Vec<ChatMessage>> {
    read_messages(r, true)
}

fn read_messages(r: &Map<String, Value>, spoken: bool) -> Read<Vec<ChatMessage>> {
    let Some(Value::Array(all)) = field(r, "messages") else {
        return Err(());
    };
    all.iter()
        .filter(|m| {
            m.get("from")
                .and_then(Value::as_str)
                .is_none_or(|f| known_sender(f, spoken))
                && (spoken || m.get("spoken") != Some(&Value::Bool(true)))
        })
        .map(ChatMessage::read)
        .collect()
}

/// One line of the thread (`ChatMessage`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub at: DateTime<Utc>,
    pub from: From,
    pub kind: MessageKind,
    pub text: String,
    pub session: String,
    pub door: Option<DoorMark>,
    pub work: Option<Work>,
    pub attachments: Vec<Attachment>,
    pub server_id: Option<String>,
    /// The card this owner's message answered, by id.
    pub answers: Option<String>,
    pub delivered: Option<String>,
    pub counted: Option<String>,
    pub refused: Option<Refused>,
    /// A taf's answer from a turn that read a page in Chrome (tafs cloud's `page_turn`, only ever
    /// `true`): its links came from that page, and the question about one says so.
    pub page_turn: bool,
}

impl ChatMessage {
    /// `ChatMessage.init(from:)`: its time, who, words and session strictly; any mark the app
    /// can't read leaves it a plain message.
    pub(crate) fn read(v: &Value) -> Read<ChatMessage> {
        let c = object(v)?;
        let at = date(c, "at")?;
        let said = field(c, "spoken") == Some(&Value::Bool(true));
        let from = match text(c, "from")?.as_str() {
            "owner" if said => From::OwnerSpoken,
            "owner" => From::Owner,
            "taf" => From::Taf,
            // The voice's words are only ever said in a call, marked or not.
            "voice" => From::Voice,
            _ => return Err(()),
        };
        // A call's turn is never a run's start, whatever it says.
        let kind = match field(c, "kind").and_then(Value::as_str) {
            Some("kickoff") if !from.spoken() => MessageKind::Kickoff,
            _ => MessageKind::Message,
        };
        Ok(ChatMessage {
            at,
            from,
            kind,
            text: text(c, "text")?,
            session: text(c, "session")?,
            door: field(c, "door").and_then(|d| {
                let d = object(d).ok()?;
                Some(DoorMark {
                    app: text(d, "app").ok()?,
                    from: text_if(d, "from").ok()?,
                    subject: text_if(d, "subject").ok()?,
                    reply: text_if(d, "reply").ok()?,
                    why: text_if(d, "why").ok()?,
                })
            }),
            work: field(c, "work").and_then(|w| {
                let w = object(w).ok()?;
                Some(Work {
                    ms: int(field(w, "ms")?).ok()?,
                    steps: array(w, "steps", |s| {
                        let s = object(s)?;
                        Ok(WorkStep {
                            tool: text(s, "tool")?,
                            error: bool_if(s, "error").ok().flatten().unwrap_or(false),
                            not_made: bool_if(s, "not_made").ok().flatten().unwrap_or(false),
                        })
                    })
                    .ok()?,
                })
            }),
            attachments: array_if(c, "attachments", |a| {
                let a = object(a)?;
                Ok(Attachment {
                    id: text(a, "id")?,
                    kind: text(a, "kind")?,
                    media_type: text(a, "media_type")?,
                    name: text(a, "name")?,
                    size: int(field(a, "size").ok_or(())?)?,
                })
            })
            .ok()
            .flatten()
            .unwrap_or_default(),
            server_id: text_lenient(c, "id"),
            answers: text_lenient(c, "answers"),
            delivered: line(text_lenient(c, "delivered").as_deref()),
            counted: line(text_lenient(c, "counted").as_deref()),
            page_turn: from == From::Taf && field(c, "page_turn") == Some(&Value::Bool(true)),
            refused: field(c, "refused")
                .and_then(|r| {
                    let r = object(r).ok()?;
                    Some(Refused {
                        words: text_lenient(r, "words").unwrap_or_default(),
                        why: line(text_lenient(r, "why").as_deref()),
                        next: text_lenient(r, "next").unwrap_or_default(),
                    })
                })
                .filter(|r| !r.lines().is_empty()),
        })
    }

    /// The refused connection drawn under a taf's words: none on an owner's message or a kickoff.
    pub fn refused_lines(&self) -> Option<&Refused> {
        if self.from == From::Taf && self.kind != MessageKind::Kickoff {
            self.refused.as_ref()
        } else {
            None
        }
    }

    fn said_by(&self) -> &'static str {
        if self.from == From::Voice {
            "voice"
        } else {
            "owner"
        }
    }

    /// `ChatMessage.id`: a taf's message by its time and kind, an owner's by tafs cloud's id, else
    /// its words.
    pub fn id(&self) -> String {
        let at = self.at.timestamp_millis();
        match (self.from, &self.server_id) {
            (From::Taf, _) => format!(
                "{}|{at}|taf|{}",
                self.session,
                if self.kind == MessageKind::Kickoff {
                    "kickoff"
                } else {
                    "message"
                }
            ),
            (From::Owner, Some(id)) => format!("{}|owner|{id}", self.session),
            (From::Owner, None) => format!("{}|{at}|owner|{}", self.session, self.text),
            // A call's turn: never the same as a typed message with the same words.
            (From::OwnerSpoken | From::Voice, Some(id)) => {
                format!("{}|said|{}|{id}", self.session, self.said_by())
            }
            (From::OwnerSpoken | From::Voice, None) => {
                format!(
                    "{}|{at}|said|{}|{}",
                    self.session,
                    self.said_by(),
                    self.text
                )
            }
        }
    }
}

/// What a component is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Steps,
    Notice,
    Confirm,
    Questions,
    Approval,
    SignIn,
    Result,
    Knob,
    Drive,
    /// An app event a live version still waits on (approvals in Coach), drawn from the taf's dial.
    AppEvent,
    /// Coach hands the person's words to one of their tafs (`ask_taf`): its chat opens with them in
    /// its box, and nothing is sent. Nobody waits on it.
    AskTaf,
    /// A kind this app doesn't know: kept, never left out, since it may wait on the person, and
    /// drawn as "this needs a newer tafs" while unanswered (Android's `UnknownCard`, tafs#3607).
    Other,
}

impl Kind {
    pub fn from_raw(s: &str) -> Option<Kind> {
        Some(match s {
            "steps" => Kind::Steps,
            "notice" => Kind::Notice,
            "confirm" => Kind::Confirm,
            "questions" => Kind::Questions,
            "approval" => Kind::Approval,
            "sign_in" => Kind::SignIn,
            "result" => Kind::Result,
            "knob" => Kind::Knob,
            "drive" => Kind::Drive,
            "app_event" => Kind::AppEvent,
            "ask_taf" => Kind::AskTaf,
            _ => return None,
        })
    }

    /// A card's kind as the conversation sends it: one this app doesn't know is `Other`, never
    /// none, so the card stays in the thread.
    pub fn read(s: &str) -> Kind {
        Kind::from_raw(s).unwrap_or(Kind::Other)
    }

    pub fn raw(self) -> &'static str {
        match self {
            Kind::Steps => "steps",
            Kind::Notice => "notice",
            Kind::Confirm => "confirm",
            Kind::Questions => "questions",
            Kind::Approval => "approval",
            Kind::SignIn => "sign_in",
            Kind::Result => "result",
            Kind::Knob => "knob",
            Kind::Drive => "drive",
            Kind::AppEvent => "app_event",
            Kind::AskTaf => "ask_taf",
            Kind::Other => "other",
        }
    }
}

/// A plan step: pending, active, done, failed or skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub label: String,
    pub status: String,
}

/// A confirm card's option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// One of a questions card's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionChoice {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
}

/// One of several questions asked at once: every word the agent's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: String,
    pub text: String,
    pub options: Vec<QuestionChoice>,
    pub multi: Option<bool>,
    pub note: Option<String>,
}

/// The taf a result hands over (`SetupComponent.Taf`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taf {
    pub agent: String,
    pub name: String,
    pub job: Option<String>,
    pub draft: Option<String>,
    pub improves: Option<String>,
    pub note: Option<String>,
    pub try_with: Option<String>,
    pub notes: Option<String>,
    pub unscheduled: Option<bool>,
}

/// On an approval whose connection is already connected, tafs cloud's mark (`Connection`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub done: Option<bool>,
    pub words: Option<String>,
}

impl Connection {
    /// tafs cloud's line, when it says the connection is done and gives words for it.
    pub fn done_words(&self) -> Option<&str> {
        if self.done != Some(true) {
            return None;
        }
        // Words that draw nothing are none (table B, B2g/B2h).
        self.words.as_deref().filter(|w| crate::held::has_words(w))
    }
}

/// What an approval's fingerprint covers, as tafs cloud marks it (`Signs`), read leniently: a
/// field of another shape is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signs {
    pub card: Option<bool>,
    pub words: Option<String>,
    /// How a phone approves (`tap` or `fingerprint`), read for the phones' rule only: a computer
    /// never taps (`contracts/flows/approval.json`), so the app can't read it.
    pub(crate) takes: Option<String>,
}

impl Signs {
    /// The Card isn't signed by this approval: it comes next.
    pub fn card_next(&self) -> bool {
        self.card == Some(false)
    }
}

/// tafs cloud's word on a card whose request ended with nobody's answer (`ended`): it ran out, or a newer one took its place.
/// Read leniently: one with no line to show is no mark, and the card stays as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub words: String,
    /// Asking for it anew, where nothing newer took its place.
    pub again: Option<AskAgain>,
}

/// A button that sends `ask` to the same chat as its person's own words. It opens and connects nothing itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskAgain {
    pub button: String,
    pub ask: String,
}

impl Ended {
    fn read(x: &Value) -> Option<Ended> {
        let o = x.as_object()?;
        let again = o.get("again").and_then(Value::as_object).and_then(|a| {
            let words = a.get("words")?.as_object()?;
            Some(AskAgain {
                button: words_of(text_lenient(words, "button"))?,
                ask: words_of(text_lenient(a, "ask"))?,
            })
        });
        Some(Ended {
            words: words_of(text_lenient(o, "words"))?,
            again,
        })
    }
}

/// tafs cloud's mark that the app's sign-in can't be narrowed to the job (`Wider`), read
/// leniently: a mark of another shape is no mark, never the card unread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wider {
    pub words: Option<String>,
}

/// One of KIFF's preview Cards on a rules notice (`SetupComponent.NoticeCard`): KIFF's lines for
/// it, and the index of the rule it sits under (none: under no rule).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeCard {
    pub lines: Vec<String>,
    pub rule: Option<i64>,
}

impl NoticeCard {
    /// KIFF's lines as drawn (`kiffShown`), a line that draws nothing dropped.
    pub fn drawn(&self) -> Vec<String> {
        self.lines
            .iter()
            .filter_map(|l| crate::held::drawn(Some(l)))
            .collect()
    }
}

/// A rule's heading (none for the Cards under no rule) and KIFF's rows for each Card under it
/// (`SetupComponent.RuleRows`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRows {
    pub title: Option<String>,
    pub rows: Vec<Vec<String>>,
}

/// One thing Coach shows in its chat (`SetupComponent`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub kind: Kind,
    pub id: String,
    pub title: Option<String>,
    pub text: Option<String>,
    /// info, success, warning or error.
    pub tone: Option<String>,
    pub steps: Option<Vec<Step>>,
    pub options: Option<Vec<Choice>>,
    pub questions: Option<Vec<Question>>,
    pub grant: Option<String>,
    pub draft: Option<String>,
    /// The draft's version tafs cloud read when it gave a no-app approval its words
    /// (`draft_version`): such a card is approved only at that version
    /// (`setup_approval::no_app_approvable`).
    pub draft_version: Option<String>,
    pub service: Option<String>,
    pub taf: Option<Taf>,
    pub tools: Option<Vec<String>>,
    pub yes: Option<String>,
    pub no: Option<String>,
    pub note: Option<String>,
    pub version: Option<i64>,
    pub taf_id: Option<String>,
    pub waits: Option<String>,
    pub connection: Option<Connection>,
    pub signs: Option<Signs>,
    /// The request this unanswered card is for has ended (`ended`): nothing can be approved over it any more.
    pub ended: Option<Ended>,
    pub wider: Option<Wider>,
    /// A confirm's notice (`agrees`): the id of the rules notice its Agree agrees to.
    pub agrees: Option<String>,
    /// tafs cloud's word on a confirm that asks for an Agree (`agreeable`): whether the notice it
    /// agrees to was drawn whole above it, the check it runs at Agree. A word of another shape, or
    /// none, is no.
    pub agreeable: Option<bool>,
    /// A notice's rules (`rules`), counted: none when it carries no list, read leniently (a card
    /// of another kind may say otherwise).
    pub rules: Option<usize>,
    /// Each rule's heading (`rules[i].title`), in order, as drawn (`held::drawn`); none where a
    /// rule has none that reads.
    pub rule_titles: Vec<Option<String>>,
    /// A rules notice's rows, where tafs cloud serves them (kiff/tafs docs/coach.md, "The notice's
    /// rows"): KIFF's preview of the Cards its rules build (`cards`), each with KIFF's lines and
    /// the rule it sits under. Its text is then only the lead-in.
    pub notice_cards: Option<Vec<NoticeCard>>,
    /// KIFF's title for the rows' Cards (`card_title`).
    pub card_title: Option<String>,
    /// The rows' digest (`rows_digest`): an Agree over them carries it, and tafs cloud refuses one
    /// over other rows.
    pub rows_digest: Option<String>,
    /// Why a notice served with rows has none (`lines_error`): no rows, and no Agree under it.
    pub lines_error: Option<String>,
    /// An app-event card's stop on the live dial (`trg_event_N`, as the dial names it): the card
    /// is drawn from that stop, read from the taf's dial, and carries no words of Coach's.
    pub trigger: Option<String>,
    /// When the card stops waiting (an ISO time), as tafs cloud sends it: said on a card of a kind
    /// this app can't draw, so its answer-by is known. Read leniently: a time that doesn't read is none.
    pub expires: Option<DateTime<Utc>>,
}

/// Words that show nothing once drawn (blank, or only characters that draw nothing) are none
/// (`Signs`, `Wider`; table B, B2g/B2h).
fn words_of(s: Option<String>) -> Option<String> {
    s.filter(|w| crate::held::has_words(w))
}

impl Component {
    /// The synthesized decoder: every declared field as its type, or the card fails; `signs` and
    /// `wider` as their own lenient decoders.
    pub(crate) fn read(v: &Value) -> Read<Component> {
        let c = object(v)?;
        let raw = text(c, "type")?;
        // An empty type isn't a kind this app doesn't know: a card that doesn't read stays out.
        if raw.trim().is_empty() {
            return Err(());
        }
        let kind = Kind::read(&raw);
        let id = text(c, "id")?;
        let steps = array_if(c, "steps", |s| {
            let s = object(s)?;
            Ok(Step {
                label: text(s, "label")?,
                status: text(s, "status")?,
            })
        })?;
        let options = array_if(c, "options", |o| {
            let o = object(o)?;
            Ok(Choice {
                value: text(o, "value")?,
                label: text(o, "label")?,
            })
        })?;
        let questions = array_if(c, "questions", |q| {
            let q = object(q)?;
            Ok(Question {
                id: text(q, "id")?,
                text: text(q, "text")?,
                options: array(q, "options", |o| {
                    let o = object(o)?;
                    Ok(QuestionChoice {
                        value: text(o, "value")?,
                        label: text(o, "label")?,
                        description: text_if(o, "description")?,
                    })
                })?,
                multi: bool_if(q, "multi")?,
                note: text_if(q, "note")?,
            })
        })?;
        let taf = match field(c, "taf") {
            None => None,
            Some(t) => {
                let t = object(t)?;
                Some(Taf {
                    agent: text(t, "agent")?,
                    name: text(t, "name")?,
                    job: text_if(t, "job")?,
                    draft: text_if(t, "draft")?,
                    improves: text_if(t, "improves")?,
                    note: text_if(t, "note")?,
                    try_with: text_if(t, "try")?,
                    notes: text_if(t, "notes")?,
                    unscheduled: bool_if(t, "unscheduled")?,
                })
            }
        };
        let connection = match field(c, "connection") {
            None => None,
            Some(x) => {
                let x = object(x)?;
                Some(Connection {
                    done: bool_if(x, "done")?,
                    words: text_if(x, "words")?,
                })
            }
        };
        // `Signs.init(from:)`: a keyed container or the card fails; each field leniently.
        let signs = match field(c, "signs") {
            None => None,
            Some(x) => {
                let x = object(x)?;
                Some(Signs {
                    card: bool_if(x, "card").ok().flatten(),
                    words: words_of(text_lenient(x, "words")),
                    takes: text_lenient(x, "takes"),
                })
            }
        };
        // `Wider.init(from:)`: anything but an object is a mark with no words.
        let wider = field(c, "wider").map(|x| Wider {
            words: x
                .as_object()
                .and_then(|x| words_of(text_lenient(x, "words"))),
        });
        Ok(Component {
            kind,
            id,
            title: text_if(c, "title")?,
            text: text_if(c, "text")?,
            tone: text_if(c, "tone")?,
            steps,
            options,
            questions,
            grant: text_if(c, "grant")?,
            draft: text_if(c, "draft")?,
            draft_version: text_if(c, "draft_version")?,
            service: text_if(c, "service")?,
            taf,
            tools: array_if(c, "tools", strings)?,
            yes: text_if(c, "yes")?,
            no: text_if(c, "no")?,
            note: text_if(c, "note")?,
            version: int_if(c, "version")?,
            taf_id: text_if(c, "taf_id")?,
            waits: text_if(c, "waits")?,
            connection,
            signs,
            ended: field(c, "ended").and_then(Ended::read),
            wider,
            agrees: text_if(c, "agrees")?,
            agreeable: bool_if(c, "agreeable").ok().flatten(),
            rules: field(c, "rules").and_then(Value::as_array).map(Vec::len),
            // Each rule read on its own, as the iPhone's: a heading that doesn't read is none.
            rule_titles: field(c, "rules")
                .and_then(Value::as_array)
                .map(|r| {
                    r.iter()
                        .map(|x| {
                            crate::held::drawn(
                                x.as_object()
                                    .and_then(|o| field(o, "title"))
                                    .and_then(Value::as_str),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            // As the iPhone's decoder: a row key of another shape fails the card.
            notice_cards: array_if(c, "cards", |x| {
                let x = object(x)?;
                Ok(NoticeCard {
                    lines: array_if(x, "lines", strings)?.unwrap_or_default(),
                    rule: int_if(x, "rule")?,
                })
            })?,
            card_title: text_if(c, "card_title")?,
            rows_digest: text_if(c, "rows_digest")?,
            lines_error: text_if(c, "lines_error")?,
            trigger: text_if(c, "trigger")?,
            expires: field(c, "expires").and_then(|e| date_of(e).ok()),
        })
    }

    /// The option by which the owner agrees to a rules notice, as tafs cloud sends it.
    pub const AGREE: &'static str = "agree";

    /// Whether a confirm offers Agree.
    pub fn offers_agree(&self) -> bool {
        self.kind == Kind::Confirm
            && self
                .options
                .iter()
                .flatten()
                .any(|o| o.value == Self::AGREE)
    }

    /// Whether tafs cloud served this notice with KIFF's rows (or said why it has none), as
    /// Android reads it: then only those rows are agreed to.
    pub fn served_rows(&self) -> bool {
        self.notice_cards.is_some() || self.lines_error.is_some() || self.rows_digest.is_some()
    }

    /// KIFF's title as drawn; none when it draws nothing.
    pub fn card_title_drawn(&self) -> Option<String> {
        crate::held::drawn(self.card_title.as_deref())
    }

    /// A rules notice's rows as drawn and agreed to (`agreeableRows`, Android's `servesRows` with
    /// `rowsByRule`): each rule's heading with KIFF's lines for the Cards under it, in the rules'
    /// order, then the Cards under no rule (or a rule the notice lacks), with no heading. Every
    /// Card served is drawn once. None, and no Agree, when KIFF sent no Cards, couldn't word them
    /// (`lines_error`), left a Card with no line that draws, or tafs cloud sent no digest.
    pub fn agreeable_rows(&self) -> Option<Vec<RuleRows>> {
        let cards = self.notice_cards.as_ref()?;
        if self.kind != Kind::Notice
            || self.lines_error.is_some()
            || self
                .rows_digest
                .as_deref()
                .is_none_or(|d| d.trim().is_empty())
            || self.rules.is_none()
            || cards.is_empty()
            || cards.iter().any(|c| c.drawn().is_empty())
        {
            return None;
        }
        let titles = &self.rule_titles;
        let mut groups: Vec<RuleRows> = (0..titles.len())
            .filter_map(|i| {
                let rows: Vec<Vec<String>> = cards
                    .iter()
                    .filter(|c| c.rule == Some(i as i64))
                    .map(NoticeCard::drawn)
                    .collect();
                (!rows.is_empty()).then(|| RuleRows {
                    title: titles[i].clone(),
                    rows,
                })
            })
            .collect();
        let loose: Vec<Vec<String>> = cards
            .iter()
            .filter(|c| c.rule.is_none_or(|r| r < 0 || r as usize >= titles.len()))
            .map(NoticeCard::drawn)
            .collect();
        if !loose.is_empty() {
            groups.push(RuleRows {
                title: None,
                rows: loose,
            });
        }
        Some(groups)
    }

    /// The wider line's words (`widerWords`), when tafs cloud sent some.
    pub fn wider_words(&self) -> Option<&str> {
        self.wider.as_ref()?.words.as_deref()
    }

    /// Whether the run waits on it, as its run marks it (`SetupThread.waits`).
    pub fn waits(&self) -> bool {
        self.waits.as_deref().is_some_and(|w| !w.is_empty())
    }
}

/// What tafs cloud did with a result it answered itself (`CardAnswer.Outcome`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    pub taf_id: Option<String>,
    pub version: Option<i64>,
    pub failed: Option<String>,
    /// tafs cloud's words when the taf was made with no plan, trimmed; none when it has one.
    pub plan_needed: Option<String>,
}

/// A card's answer as Coach's run recorded it (`CardAnswer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAnswer {
    pub state: String,
    pub words: String,
    /// What it came to, in no language (`settledApprovalAnswer`): the words are in the owner's, and say nothing to this app.
    pub settled: Option<String>,
    pub by: Option<String>,
    pub outcome: Option<Outcome>,
    pub at: Option<DateTime<Utc>>,
    /// tafs cloud's mark that Coach took the card back (`taken_back`), served with `no_answer` once the person's own message
    /// answered it. Only a JSON `true` counts: anything else, and an older tafs cloud, is no mark.
    pub taken_back: bool,
}

impl CardAnswer {
    /// Whether the card ended with no answer on it to read, as tafs cloud serves it: answered in the person's own message
    /// (`wrote`), taken back by Coach (`taken_back`), or let go (`no_answer`). Nothing is left on it to answer.
    pub fn settled_without_answer(&self) -> bool {
        self.taken_back || matches!(self.state.as_str(), "wrote" | "no_answer")
    }

    fn read(v: &Value) -> Read<CardAnswer> {
        let c = object(v)?;
        Ok(CardAnswer {
            taken_back: matches!(field(c, "taken_back"), Some(Value::Bool(true))),
            state: text_if(c, "state")?.unwrap_or_else(|| "answered".into()),
            words: text_if(c, "words")?.unwrap_or_default(),
            settled: text_lenient(c, "answer").filter(|a| !a.trim().is_empty()),
            by: text_if(c, "by")?,
            outcome: field(c, "outcome").and_then(|o| {
                let o = object(o).ok()?;
                Some(Outcome {
                    taf_id: text_lenient(o, "taf_id"),
                    version: int_if(o, "version").ok().flatten(),
                    failed: text_lenient(o, "failed"),
                    plan_needed: field(o, "plan_needed")
                        .and_then(|p| {
                            let p = object(p).ok()?;
                            text_if(p, "words").ok()?
                        })
                        .map(|w| w.trim().to_string())
                        .filter(|w| !w.is_empty()),
                })
            }),
            at: text_lenient(c, "at").and_then(|s| date_of(&Value::String(s)).ok()),
        })
    }
}

/// A component as the conversation lists it (`TafsCloud.Shown`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub at: DateTime<Utc>,
    pub session: String,
    pub run: String,
    pub component: Component,
    pub answer: Option<CardAnswer>,
    pub key: Option<String>,
}

impl Shown {
    fn read(v: &Value) -> Read<Shown> {
        let c = object(v)?;
        Ok(Shown {
            at: date(c, "at")?,
            session: text(c, "session")?,
            run: text(c, "run")?,
            component: Component::read(field(c, "component").ok_or(())?)?,
            // An answer the app can't read leaves the card unanswered, never the card out.
            answer: field(c, "answer").and_then(|a| CardAnswer::read(a).ok()),
            key: text_lenient(c, "key"),
        })
    }
}

/// A component as the thread holds it (`ShownComponent`): where it first appeared, its latest
/// version, and its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownComponent {
    pub first_at: DateTime<Utc>,
    pub session: String,
    pub run: String,
    pub component: Component,
    pub answer: Option<CardAnswer>,
    pub key: Option<String>,
}

impl ShownComponent {
    /// Which card it is: tafs cloud's key, else its conversation and id.
    pub fn card_ref(&self) -> String {
        self.key
            .clone()
            .unwrap_or_else(|| format!("{}#{}", self.session, self.component.id))
    }
}

/// How a task Coach handed a taf went (`CoachLine`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachLine {
    pub at: DateTime<Utc>,
    pub taf: String,
    pub said: String,
    pub away: Option<bool>,
}

/// A drive's end in the thread (`DriveRecap`): what Coach did in the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveRecap {
    pub id: String,
    pub session: Option<String>,
    pub task: String,
    pub why: Option<String>,
    pub words: Option<String>,
    /// What it did, from tafs cloud's record (`steps`, read with `try?`: none when any can't be
    /// read).
    pub steps: Vec<DriveStep>,
    pub at: DateTime<Utc>,
}

/// One step a drive did (`TafsCloud.DriveStep`), and what it touched (`DriveTouched`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveStep {
    pub at: String,
    pub line: String,
    pub touched: Option<(String, Option<String>)>,
}

impl DriveStep {
    fn read(v: &Value) -> Read<DriveStep> {
        let s = object(v)?;
        let touched = match field(s, "touched") {
            None => None,
            Some(t) => {
                let t = object(t)?;
                Some((text(t, "words")?, text_if(t, "taf")?))
            }
        };
        Ok(DriveStep {
            at: text(s, "at")?,
            line: text(s, "line")?,
            touched,
        })
    }
}

/// A message written to Coach's run (`Steering.Message`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteeringMessage {
    pub text: String,
    pub at: DateTime<Utc>,
}

/// What was written to Coach's latest run that it hasn't read (`Steering`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Steering {
    pub run: String,
    pub status: String,
    pub untaken: Vec<SteeringMessage>,
    pub held: Option<SteeringMessage>,
    pub not_sent: Vec<(SteeringMessage, String)>,
}

impl Steering {
    pub(crate) fn read(v: &Value) -> Read<Steering> {
        let c = object(v)?;
        let message = |m: &Value| -> Read<SteeringMessage> {
            let m = object(m)?;
            Ok(SteeringMessage {
                text: text(m, "text")?,
                at: date(m, "at")?,
            })
        };
        let untaken = match field(c, "untaken") {
            Some(Value::Array(a)) => a.iter().filter_map(|m| message(m).ok()).collect(),
            _ => return Err(()),
        };
        Ok(Steering {
            run: text(c, "run")?,
            status: text(c, "status")?,
            untaken,
            held: field(c, "held").and_then(|m| message(m).ok()),
            not_sent: match field(c, "not_sent") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(|m| {
                        let why = text(object(m).ok()?, "why").ok()?;
                        Some((message(m).ok()?, why))
                    })
                    .collect(),
                _ => vec![],
            },
        })
    }

    /// The run is over: what it didn't read, it never will.
    pub fn over(&self) -> bool {
        matches!(self.status.as_str(), "COMPLETED" | "ERROR" | "CANCELLED")
    }
}

/// Coach's thread (`SetupThread`): the messages, and the components where they first appeared.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SetupThread {
    pub messages: Vec<ChatMessage>,
    pub components: Vec<ShownComponent>,
    /// The session Coach is at work in now; none when idle.
    pub working: Option<String>,
    pub coach_lines: Vec<CoachLine>,
    pub drives: Vec<DriveRecap>,
    pub working_run: Option<String>,
    pub steering: Option<Steering>,
    /// The latest run stopped with no answer, in tafs cloud's words.
    pub failed: Option<crate::run_failed::RunFailed>,
}

/// The thread in order (`SetupThread.Item`), the plan left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item<'a> {
    Message(&'a ChatMessage),
    Component(&'a ShownComponent),
    Drive(&'a DriveRecap),
}

impl Item<'_> {
    /// The owner's message on its way: this device dated it.
    pub fn on_its_way(&self) -> bool {
        matches!(self, Item::Message(m) if m.from == From::Owner && m.session == PENDING)
    }

    pub fn id(&self) -> String {
        match self {
            Item::Message(m) => format!("m|{}", m.id()),
            Item::Component(c) => format!("c|{}", c.card_ref()),
            Item::Drive(d) => format!("d|{}", d.id),
        }
    }

    pub fn at(&self) -> DateTime<Utc> {
        match self {
            Item::Message(m) => m.at,
            Item::Component(c) => c.first_at,
            Item::Drive(d) => d.at,
        }
    }
}

/// The owner's answer to a component (`SetupThread.Answer`): contract 1's
/// "[<type> <id>] <answer>", or what Coach's run recorded on the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub kind: String,
    pub id: String,
    pub text: String,
    /// The recorded words for it, when it came as data.
    pub words: Option<String>,
}

const NOTED: &str = "noted";
/// tafs cloud's answer to a card whose request ran out.
const RAN_OUT: &str = "ran out";

impl Answer {
    /// "[<type> <id>] <answer>", of a type the app knows.
    pub fn parse(message: &str) -> Option<Answer> {
        let rest = message.strip_prefix('[')?;
        let close = rest.find(']')?;
        let head = &rest[..close];
        let mut parts = head.splitn(2, ' ');
        let (kind, id) = (parts.next()?, parts.next()?);
        if kind.is_empty() || id.is_empty() {
            return None;
        }
        Kind::from_raw(kind)?;
        Some(Answer {
            kind: kind.into(),
            id: id.into(),
            text: rest[close + 1..]
                .trim_matches(|c: char| c.is_whitespace() && c != '\n' && c != '\r')
                .into(),
            words: None,
        })
    }

    pub fn failed(&self) -> bool {
        self.text.starts_with("failed")
    }

    /// Neither approved nor failed: tafs cloud answered the card itself (`asked again`, `rules first`), and says why.
    pub fn noted(&self) -> bool {
        self.text == NOTED
    }

    /// Why it failed, after "failed: ".
    pub fn why(&self) -> Option<String> {
        if !self.failed() {
            return None;
        }
        let rest = self.text["failed".len()..].trim_start_matches([':', ' ']);
        (!rest.is_empty()).then(|| rest.to_string())
    }
}

/// Where a new taf's hand-over stands (`SetupThread.HandOver`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandOver {
    SetUp,
    Failed(String),
    SettingUp,
}

/// What became of an improvement's result (`SetupThread.Improvement`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Improvement {
    Made(i64),
    Failed(String),
    Preparing,
}

impl SetupThread {
    /// `setupThread(decoding:)`: the messages strictly, everything else as leniently as the iPad.
    pub fn read(body: &[u8]) -> Option<SetupThread> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Self::read_value(&v).ok()
    }

    fn read_value(v: &Value) -> Read<SetupThread> {
        let r = object(v)?;
        let messages = messages(r)?;
        // Each card the app can't read is left out, never the thread.
        let components = array_if(r, "components", |c| Ok(Shown::read(c).ok()))?
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let working = match field(r, "working") {
            None => None,
            Some(w) => {
                let w = object(w)?;
                Some((text(w, "session")?, text_if(w, "run")?))
            }
        };
        let coach_lines = array_if(r, "coach_lines", |l| {
            Ok((|| -> Read<CoachLine> {
                let l = object(l)?;
                Ok(CoachLine {
                    at: date(l, "at")?,
                    taf: text(l, "taf")?,
                    said: text(l, "said")?,
                    away: bool_if(l, "away")?,
                })
            })()
            .ok())
        })?
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect();
        // Of the thread's items, only a drive's end: the rest is read from messages and cards.
        let drives = array_if(r, "items", |i| {
            Ok((|| -> Option<DriveRecap> {
                let i = i.as_object()?;
                if field(i, "type")?.as_str()? != "drive" {
                    return None;
                }
                let d = object(field(i, "drive")?).ok()?;
                Some(DriveRecap {
                    id: text(d, "id").ok()?,
                    session: text_if(d, "session").ok()?,
                    task: text(d, "task").ok()?,
                    why: text_if(d, "why").ok()?,
                    words: text_if(d, "words").ok()?,
                    steps: array_if(d, "steps", DriveStep::read)
                        .ok()
                        .flatten()
                        .unwrap_or_default(),
                    at: date(d, "at").ok()?,
                })
            })())
        })?
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect();
        let steering = field(r, "steering").and_then(|s| Steering::read(s).ok());
        Ok(SetupThread {
            messages,
            components: Self::fold(components),
            working: working.as_ref().map(|w| w.0.clone()),
            working_run: working.and_then(|w| w.1),
            coach_lines,
            drives,
            steering,
            failed: crate::run_failed::RunFailed::read(r),
        })
    }

    /// `fold`: the latest version of each card, by its ref, at the time it first appeared, with
    /// the answer tafs cloud put on its latest.
    pub fn fold(shown: Vec<Shown>) -> Vec<ShownComponent> {
        let mut out: Vec<ShownComponent> = Vec::new();
        for s in shown {
            let card = s
                .key
                .clone()
                .unwrap_or_else(|| format!("{}#{}", s.session, s.component.id));
            if let Some(o) = out.iter_mut().find(|o| o.card_ref() == card) {
                o.component = s.component;
                o.answer = s.answer;
            } else {
                out.push(ShownComponent {
                    first_at: s.at,
                    session: s.session,
                    run: s.run,
                    component: s.component,
                    answer: s.answer,
                    key: s.key,
                });
            }
        }
        out
    }

    /// The chat the thread is in (`session`): its latest message's or card's, whichever is later.
    /// A message on its way to tafs cloud has no session yet.
    pub fn session(&self) -> Option<String> {
        let message = self
            .messages
            .iter()
            .rev()
            .find(|m| m.session != PENDING)
            .map(|m| (m.at, m.session.clone()));
        // `max(by:)`: the last of equals.
        let shown = self
            .components
            .iter()
            .fold(None, |best: Option<&ShownComponent>, c| match best {
                Some(b) if c.first_at < b.first_at => Some(b),
                _ => Some(c),
            })
            .map(|c| (c.first_at, c.session.clone()));
        [message, shown]
            .into_iter()
            .flatten()
            .fold(
                None,
                |best: Option<(DateTime<Utc>, String)>, x| match best {
                    Some(b) if x.0 < b.0 => Some(b),
                    _ => Some(x),
                },
            )
            .map(|x| x.1)
    }

    /// The plan, pinned above the thread.
    pub fn plan(&self) -> Option<&ShownComponent> {
        self.components
            .iter()
            .rev()
            .find(|c| c.component.kind == Kind::Steps)
    }

    /// Where a card goes in the thread (`placedAt`): one that waits on the owner after what
    /// Coach wrote with it, up to the owner's next message or its answer.
    fn placed_at(&self, c: &ShownComponent) -> DateTime<Utc> {
        if !c.component.waits() {
            return c.first_at;
        }
        if c.answer.as_ref().is_some_and(|a| a.at.is_none()) {
            return c.first_at;
        }
        let next_owner = self
            .messages
            .iter()
            .find(|m| m.from == From::Owner && m.at > c.first_at)
            .map(|m| m.at);
        let answered = c.answer.as_ref().and_then(|a| a.at);
        let end = match (next_owner, answered) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.messages
            .iter()
            .rev()
            .find(|m| {
                m.from == From::Taf
                    && m.session == c.session
                    && m.at >= c.first_at
                    && end.is_none_or(|e| m.at < e)
            })
            .map_or(c.first_at, |m| m.at)
    }

    /// The time an item is drawn at: a card that waits, under what Coach wrote with it.
    pub fn drawn_at(&self, item: &Item) -> DateTime<Utc> {
        match item {
            Item::Component(c) => self.placed_at(c),
            _ => item.at(),
        }
    }

    /// The thread in order (`items`), the plan left out, each once by its id.
    pub fn items(&self) -> Vec<Item<'_>> {
        let mut placed: Vec<(Item, DateTime<Utc>)> = self
            .messages
            .iter()
            .map(|m| (Item::Message(m), m.at))
            .collect();
        placed.extend(
            self.components
                .iter()
                .filter(|c| c.component.kind != Kind::Steps)
                .map(|c| (Item::Component(c), self.placed_at(c))),
        );
        placed.extend(self.drives.iter().map(|d| (Item::Drive(d), d.at)));
        // A stable sort: a message before a component placed at its time.
        placed.sort_by_key(|p| p.1);
        let mut seen = std::collections::HashSet::new();
        placed
            .into_iter()
            .map(|p| p.0)
            .filter(|i| seen.insert(i.id()))
            .collect()
    }

    /// A card's recorded answer in the form the cards read (`answer(_:to:)`): none for one that
    /// stopped waiting with no answer, or that the owner wrote past. An approval and a sign-in are read from tafs cloud's
    /// settled answer, which is in no language. Without one, only its exact English words say an outcome. **Nothing is
    /// approved by default:** whatever this app can't read didn't go through, in tafs cloud's own words.
    pub fn recorded(recorded: &CardAnswer, c: &Component) -> Option<Answer> {
        if recorded.state != "answered" {
            return None;
        }
        let words = &recorded.words;
        let failed = words.find(" · it didn't go through: ").map(|i| {
            format!(
                "failed: {}",
                &words[i + " · it didn't go through: ".len()..]
            )
        });
        let settled = recorded.settled.as_deref().map(str::trim);
        let text = match c.kind {
            // Its time was over before anybody answered: on every kind of card, nobody's yes or no, and nothing was done.
            _ if settled == Some(RAN_OUT) => NOTED.into(),
            Kind::Confirm => c
                .options
                .as_ref()
                .and_then(|o| o.iter().find(|o| &o.label == words))
                .map_or_else(|| words.clone(), |o| o.value.clone()),
            Kind::Approval => match settled {
                // Connected, its Card next: that approval went through.
                Some("approved" | "connected") => "approved".into(),
                Some("declined") => "declined".into(),
                Some("asked again" | "rules first") => NOTED.into(),
                Some(a) if a == "already approved" || a.starts_with("already approved:") => {
                    "already approved".into()
                }
                // The reason in it is written for Coach: the owner reads the words.
                Some(_) => "failed".into(),
                None => failed.unwrap_or_else(|| {
                    match words.as_str() {
                        "Approved" => "approved",
                        "Already approved" => "already approved",
                        "Declined" => "declined",
                        _ => "failed",
                    }
                    .into()
                }),
            },
            Kind::SignIn => match settled {
                Some("signed in") => "signed in".into(),
                Some(a) if a.starts_with("failed") => "failed".into(),
                Some("not now" | "declined") => "not now".into(),
                // One this app doesn't know: neither done nor their no.
                Some(_) => NOTED.into(),
                None => failed.unwrap_or_else(|| {
                    if words == "Signed in" {
                        "signed in".into()
                    } else {
                        "not now".into()
                    }
                }),
            },
            Kind::Drive => match settled {
                Some(a) if a.starts_with("approved") => "approved".into(),
                Some("not now" | "declined") => "declined".into(),
                Some(_) => NOTED.into(),
                None if words.to_lowercase().starts_with("approved") => "approved".into(),
                None => "declined".into(),
            },
            // As tafs cloud keeps the event's words: approved, declined (Not now), or else as
            // they are, never read as either.
            Kind::AppEvent => match settled.unwrap_or(words.trim()).to_lowercase().as_str() {
                "approved" => "approved".into(),
                "declined" | "not now" => "declined".into(),
                _ => words.clone(),
            },
            _ => words.clone(),
        };
        Some(Answer {
            kind: c.kind.raw().into(),
            id: c.id.clone(),
            text,
            words: Some(words.clone()),
        })
    }

    /// Whether a confirm may offer Agree, as tafs cloud checks at Agree and every app does: only
    /// when the notice it names is drawn in the same chat at or before it, with its rules, so nothing
    /// is agreed to unseen. Whether its text says each of them is tafs cloud's to check (`agreeable`). The notice is the
    /// newest card with that id there, the later one in the thread on a tie. A confirm that offers
    /// Agree and names no notice ties it to no rules, so Agree isn't offered; one that offers no
    /// Agree is offered as it comes.
    pub fn agreed_notice_shown(&self, confirm: &ShownComponent) -> bool {
        if confirm.component.agrees.is_none() {
            return !confirm.component.offers_agree();
        }
        // Served with KIFF's rows (or why there are none), Agree stands only on those rows.
        self.agreed_notice(confirm).is_some_and(|notice| {
            let n = &notice.component;
            if n.served_rows() {
                n.agreeable_rows().is_some()
            } else {
                n.kind == Kind::Notice && n.rules.is_some()
            }
        })
    }

    /// The notice a confirm agrees to: the newest card with its `agrees` id in the same chat, at or
    /// before it, the later one in the thread on a tie. None when it names none.
    pub fn agreed_notice(&self, confirm: &ShownComponent) -> Option<&ShownComponent> {
        let id = confirm.component.agrees.as_deref()?;
        self.components
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.session == confirm.session
                    && c.component.id == id
                    && c.first_at <= confirm.first_at
            })
            .max_by(|(i, a), (j, b)| a.first_at.cmp(&b.first_at).then(i.cmp(j)))
            .map(|(_, notice)| notice)
    }

    /// The digest an Agree on this confirm sends: its notice's rows', only when those rows are
    /// drawn (`agreeable_rows`); none for a notice served as before. Read when the confirm is
    /// drawn, so an Agree sends the rows the person saw, never rows read in after.
    pub fn drawn_digest(&self, confirm: &ShownComponent) -> Option<String> {
        let notice = &self.agreed_notice(confirm)?.component;
        notice.agreeable_rows()?;
        notice.rows_digest.clone()
    }

    /// Whether a confirm may offer Agree, as the phones and the Mac do: its notice drawn here
    /// (`agreed_notice_shown`), and tafs cloud's word that its text says each rule (`agreeable`). A
    /// confirm that offers no Agree is offered as it comes; one tafs cloud said nothing on offers
    /// no Agree.
    pub fn may_agree(&self, confirm: &ShownComponent) -> bool {
        let c = &confirm.component;
        !c.offers_agree() || (self.agreed_notice_shown(confirm) && c.agreeable == Some(true))
    }

    /// The owner's latest answer to a component (`answer(to:)`): the one recorded on the card,
    /// else one sent the old way, as a message, since the card appeared.
    pub fn answer_to(&self, id: &str) -> Option<Answer> {
        let shown = self.components.iter().rev().find(|c| c.component.id == id);
        if let Some(s) = shown {
            if let Some(a) = s
                .answer
                .as_ref()
                .and_then(|r| Self::recorded(r, &s.component))
            {
                return Some(a);
            }
        }
        let since = shown.map(|s| s.first_at);
        self.messages
            .iter()
            .rev()
            .filter(|m| m.from == From::Owner && since.is_none_or(|s| m.at >= s))
            .filter_map(|m| Answer::parse(&m.text))
            .find(|a| a.id == id)
    }

    /// Whether a newer approval asks about the same connection (`replaced`), or this one didn't go through and a newer one
    /// signed the same draft: there's nothing left on it to approve or decline.
    pub fn replaced(&self, id: &str) -> bool {
        let Some(shown) = self.components.iter().find(|c| c.component.id == id) else {
            return false;
        };
        let c = &shown.component;
        let failed = c.kind == Kind::Approval && self.answer_to(id).is_some_and(|a| a.failed());
        self.components.iter().any(|o| {
            o.component.id != id
                && o.component.kind == Kind::Approval
                && o.first_at > shown.first_at
                && (c.grant.is_some() && o.component.grant == c.grant
                    || failed
                        && c.draft.is_some()
                        && o.component.draft == c.draft
                        && Self::signed(o))
        })
    }

    /// Whether this approval signed its draft, by tafs cloud's record. "connected" didn't: the app is, and its Card comes next.
    fn signed(o: &ShownComponent) -> bool {
        o.answer.as_ref().is_some_and(|r| {
            r.settled.as_deref().map(str::trim) != Some("connected")
                && Self::recorded(r, &o.component)
                    .is_some_and(|a| a.text == "approved" || a.text == "already approved")
        })
    }

    fn outcome(&self, card: &str) -> Option<&Outcome> {
        self.components
            .iter()
            .find(|c| c.card_ref() == card)?
            .answer
            .as_ref()?
            .outcome
            .as_ref()
    }

    /// Where a new taf's hand-over stands (`handOver`): `listed`, it's already on the list.
    pub fn hand_over(&self, card: &str, listed: bool) -> HandOver {
        let outcome = self.outcome(card);
        if let Some(why) = outcome.and_then(|o| o.failed.clone()) {
            return HandOver::Failed(why);
        }
        if outcome.is_some_and(|o| o.taf_id.is_some()) || listed {
            return HandOver::SetUp;
        }
        HandOver::SettingUp
    }

    /// tafs cloud's words when the taf was made with no plan (`planNeeded`).
    pub fn plan_needed(&self, card: &str) -> Option<String> {
        self.outcome(card)?.plan_needed.clone()
    }

    /// What became of an improvement (`improvement`).
    pub fn improvement(&self, card: &str) -> Improvement {
        let outcome = self.outcome(card);
        if let Some(why) = outcome.and_then(|o| o.failed.clone()) {
            return Improvement::Failed(why);
        }
        if let Some(n) = outcome.and_then(|o| o.version) {
            return Improvement::Made(n);
        }
        Improvement::Preparing
    }
}

/// What a chat has drawn, in its order (`SteadyOrder.Entry`): each item's id, and an owner's
/// message's words, to find tafs cloud's copy of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub owner_text: Option<String>,
}

/// What's on screen never moves while Coach answers, as Android's `Chat.steady`. Items drawn keep their places; a new one goes
/// in at its own time, after the last drawn that isn't later, so an earlier page goes before them all. It never goes just above
/// an owner's message on its way (`on_its_way`: this device dated it), since what comes while Coach answers belongs under it. An
/// owner's message drawn from this device and gone now (another id and time, the same words) gives its place to tafs cloud's
/// copy. Nothing drawn: the thread's own order.
pub fn steady_order<T>(
    items: Vec<T>,
    drawn: &[Entry],
    id: impl Fn(&T) -> String,
    at: impl Fn(&T) -> DateTime<Utc>,
    owner_text: impl Fn(&T) -> Option<String>,
    on_its_way: impl Fn(&T) -> bool,
) -> Vec<T> {
    if drawn.is_empty() {
        return items;
    }
    let ids: std::collections::HashSet<String> = items.iter().map(&id).collect();
    let mut slot: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, e) in drawn.iter().enumerate() {
        slot.entry(e.id.clone()).or_insert(i);
    }
    let mut taken = std::collections::HashSet::new();
    for (i, e) in drawn.iter().enumerate() {
        if ids.contains(&e.id) {
            continue;
        }
        let Some(text) = &e.owner_text else { continue };
        let copy = items.iter().find(|x| {
            let k = id(x);
            !slot.contains_key(&k) && !taken.contains(&k) && owner_text(x).as_ref() == Some(text)
        });
        if let Some(copy) = copy {
            let k = id(copy);
            slot.insert(k.clone(), i);
            taken.insert(k);
        }
    }
    let (mut known, fresh): (Vec<T>, Vec<T>) =
        items.into_iter().partition(|x| slot.contains_key(&id(x)));
    // A stable sort, as Swift's `sorted` on distinct slots.
    known.sort_by_key(|x| slot[&id(x)]);
    for x in fresh {
        let last = known
            .iter()
            .rposition(|k| !on_its_way(k) && at(k) <= at(&x))
            .map_or(0, |i| i + 1);
        let waiting = known[last..].iter().take_while(|k| on_its_way(k)).count();
        known.insert(last + waiting, x);
    }
    known
}

/// `KIFFMapping.vendorWords`: "stripe-mcp" or "mcp.stripe.com" → "Stripe".
pub fn vendor_words(vendor: &str) -> String {
    let mut v = vendor.to_lowercase();
    if let Some(rest) = v.strip_prefix("mcp.") {
        v = rest.to_string();
    }
    for suffix in ["-mcp", "_mcp", ".mcp"] {
        if let Some(rest) = v.strip_suffix(suffix) {
            v = rest.to_string();
        }
    }
    if let Some(dot) = v.find('.') {
        v.truncate(dot);
    }
    let mut chars = v.chars();
    match chars.next() {
        None => vendor.to_string(),
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().replace('-', " "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn contract(name: &str) -> Value {
        let path = format!(
            "{}/../../shared/contracts/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["answer"].clone()
    }

    fn thread(v: &Value) -> Option<SetupThread> {
        SetupThread::read(&serde_json::to_vec(v).unwrap())
    }

    #[test]
    fn the_contracts_conversation_reads_as_the_ipad_reads_it() {
        let t = thread(&contract("coach-conversation.json")).unwrap();
        assert_eq!(t.messages.len(), 4);
        let reply = &t.messages[1];
        assert_eq!(reply.from, From::Taf);
        assert_eq!(reply.server_id.as_deref(), Some("run2.3"));
        let work = reply.work.as_ref().unwrap();
        assert_eq!(work.ms, 61000);
        assert_eq!(work.steps[0].tool, "planque");
        assert_eq!(
            reply.refused_lines().unwrap().lines(),
            [
                "Coach couldn't connect Shippo yet",
                "Why: managed sign-in isn't set up for this app",
                "Next: ask Coach to connect Shippo with its key instead, or to use another app."
            ]
        );
        assert_eq!(t.messages[2].answers.as_deref(), Some("limits"));
        assert_eq!(t.components.len(), 3);
        let q = &t.components[0];
        assert_eq!(q.card_ref(), "sess1#limits");
        assert_eq!(q.component.kind, Kind::Questions);
        assert_eq!(
            q.component.questions.as_ref().unwrap()[0].options[0].label,
            "€50"
        );
        assert_eq!(q.answer.as_ref().unwrap().state, "wrote");
        // Written past, not answered: the card reads as not answered.
        assert_eq!(t.answer_to("limits"), None);
        let a = &t.components[1].component;
        assert_eq!(a.kind, Kind::Approval);
        assert_eq!(a.grant.as_deref(), Some("grt_1"));
        assert_eq!(a.wider_words(), None);
        assert_eq!(t.answer_to("connect-stripe").unwrap().text, "approved");
        let r = &t.components[2];
        assert_eq!(r.component.taf.as_ref().unwrap().name, "Refunds");
        assert_eq!(
            r.answer
                .as_ref()
                .unwrap()
                .outcome
                .as_ref()
                .unwrap()
                .taf_id
                .as_deref(),
            Some("taf-aaaa0000000000000000")
        );
        assert_eq!(t.hand_over("sess1#done", false), HandOver::SetUp);
        assert_eq!(t.working.as_deref(), Some("sess1"));
        assert_eq!(t.working_run.as_deref(), Some("run2"));
        assert_eq!(t.steering, None);
        assert_eq!(t.coach_lines.len(), 1);
        assert_eq!(t.coach_lines[0].said, "Refunded $20 to order 42.");
        assert!(t.drives.is_empty());
        // In order: each waiting card after what Coach wrote with it, up to its answer.
        let order: Vec<String> = t.items().iter().map(Item::id).collect();
        assert_eq!(order.len(), 7);
        assert!(order[0].starts_with("m|sess1|owner|run2.in"));
        assert!(order[1].starts_with("m|sess1|") && order[1].contains("|taf|"));
        assert_eq!(order[2], "c|sess1#limits");
        assert_eq!(order[3], "m|sess1|owner|run2.5");
        assert_eq!(order[4], "c|sess1#connect-stripe");
        assert_eq!(order[5], "c|sess1#done");
        assert!(order[6].contains("|taf|"));
    }

    #[test]
    fn the_contracts_chats_read_and_the_newest_opens() {
        let body = serde_json::to_vec(&contract("coach-chats.json")).unwrap();
        let chats = chats(&body).unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].title, "Set up refunds for my shop");
        assert_eq!(newest(&chats).unwrap().session, "sess1");
        // Delete's words come with the list, all five.
        let words = crate::coach_send::delete_words(&body).unwrap();
        assert_eq!(words.item, "Delete conversation");
        assert_eq!(words.confirm_title, "Delete this conversation?");
        assert_eq!(words.confirm_button, "Delete");
        assert!(words.confirm_body.contains("for good"));
        assert!(words.failed.starts_with("It wasn't deleted."));
        // One chat it can't read fails the list.
        assert!(chats_of(json!({"chats": [{"session": "s"}]})).is_none());
        let two = chats_of(json!({"chats": [
            {"session": "a", "started": "2026-10-16T12:00:00Z", "updated": "2026-10-17T12:00:00Z", "title": "A"},
            {"session": "b", "started": "2026-10-16T12:00:00Z", "updated": "2026-10-16T12:00:00Z", "title": "B"}
        ]}))
        .unwrap();
        assert_eq!(newest(&two).unwrap().session, "a");
    }

    fn chats_of(v: Value) -> Option<Vec<Chat>> {
        chats(&serde_json::to_vec(&v).unwrap())
    }

    #[test]
    fn coach_is_the_setup_reads_taf() {
        let body = serde_json::to_vec(&contract("setup-coach.json")).unwrap();
        assert_eq!(
            setup_id(&body).unwrap().as_deref(),
            Some("taf-c0ac4000000000000000")
        );
        assert_eq!(setup_id(br#"{"setup": null}"#), Ok(None));
        assert!(setup_id(br#"{"setup": {"id": "x"}}"#).is_err());
    }

    #[test]
    fn coachs_agent_in_kiff_is_the_setup_reads_kiff_agent() {
        // What KIFF's held calls name as `subject` when they're Coach's (the Mac's
        // `Coach.kiffAgent`): read from the same answer, read whole.
        let body = serde_json::to_vec(&contract("setup-coach.json")).unwrap();
        assert_eq!(setup_agent(&body).unwrap().as_deref(), Some("setup-acme"));
        assert_eq!(setup_agent(br#"{"setup": null}"#), Ok(None));
        assert!(setup_agent(br#"{"setup": {"id": "x"}}"#).is_err());
        // Named as none, or blank: no Coach agent, so nothing is answered as Coach's.
        let mut v = contract("setup-coach.json");
        v["setup"]["kiff_agent"] = "  ".into();
        assert_eq!(setup_agent(&serde_json::to_vec(&v).unwrap()), Ok(None));
        v["setup"].as_object_mut().unwrap().remove("kiff_agent");
        assert_eq!(setup_agent(&serde_json::to_vec(&v).unwrap()), Ok(None));
    }

    #[test]
    fn the_path_asks_for_steps_only_with_a_proof() {
        assert_eq!(
            conversation_path("taf-1", None, false, &[]),
            "/v1/tafs/taf-1/conversation"
        );
        assert_eq!(
            conversation_path("taf-1", Some("sess 1"), true, &[]),
            "/v1/tafs/taf-1/conversation/sess%201"
        );
        assert_eq!(
            conversation_path("taf-1", Some("s"), false, &["share"]),
            "/v1/tafs/taf-1/conversation/s?can=change_card"
        );
        assert_eq!(
            conversation_path("taf-1", Some("s"), true, &["share", "trial"]),
            "/v1/tafs/taf-1/conversation/s?can=change_card,share,trial"
        );
    }

    /// The contract's conversation with its approval carrying `wider` as given.
    fn with_wider(wider: Value) -> Value {
        let mut v = contract("coach-conversation.json");
        v["components"][1]["component"]["wider"] = wider;
        v
    }

    #[test]
    fn a_wider_mark_reaches_its_words_and_any_other_shape_is_no_mark() {
        let words = "The sign-in for Google Sheets can't be narrowed to this job: it opens all your sheets.";
        let t = thread(&with_wider(json!({"words": words}))).unwrap();
        assert_eq!(t.components[1].component.wider_words(), Some(words));
        for other in [
            json!("wider"),
            json!(3),
            json!([words]),
            json!({"words": 7}),
            json!({"words": "  \n "}),
            json!({}),
            Value::Null,
        ] {
            let t = thread(&with_wider(other.clone())).unwrap();
            assert_eq!(t.components.len(), 3, "{other}: the card stays");
            assert_eq!(t.components[1].component.wider_words(), None, "{other}");
        }
        // tafs cloud's own contract for it: if its shape changes, this fails.
        let t = thread(&contract("coach-wider.json")).unwrap();
        assert!(t.components.iter().any(|c| c
            .component
            .wider_words()
            .is_some_and(|w| w.starts_with("Composio connects your Google Sheets account"))));
    }

    #[test]
    fn a_done_connection_whose_words_draw_nothing_has_no_line() {
        let done = |words: &str| Connection {
            done: Some(true),
            words: Some(words.into()),
        };
        assert_eq!(
            done("Stripe is connected").done_words(),
            Some("Stripe is connected")
        );
        assert_eq!(done("\u{200B}\u{2060}").done_words(), None);
    }

    #[test]
    fn signs_are_read_leniently_but_must_be_a_mark() {
        let mut v = contract("coach-conversation.json");
        v["components"][1]["component"]["signs"] =
            json!({"card": "no", "words": "  ", "takes": "tap"});
        let t = thread(&v).unwrap();
        let s = t.components[1].component.signs.as_ref().unwrap();
        assert_eq!(
            (s.card, s.words.as_deref(), s.takes.as_deref()),
            (None, None, Some("tap"))
        );
        // Words that draw nothing are none: the draft is never signed under them as if present.
        v["components"][1]["component"]["signs"] = json!({"words": "\u{200B}\u{2060}"});
        let t = thread(&v).unwrap();
        let s = t.components[1].component.signs.as_ref().unwrap();
        assert_eq!(s.words, None);
        // Not an object: the card can't be read, and is left out.
        v["components"][1]["component"]["signs"] = json!("tap");
        assert_eq!(thread(&v).unwrap().components.len(), 2);
    }

    #[test]
    fn a_card_the_app_cant_read_is_left_out_never_the_thread() {
        // A kind this app doesn't know is kept, as `Other` (said "needs a newer tafs" while it
        // waits): only a card that doesn't read is left out.
        let mut kept = contract("coach-conversation.json");
        kept["components"][0]["component"]["type"] = json!("hologram");
        let k = thread(&kept).unwrap();
        assert_eq!(k.components[0].component.kind, Kind::Other);
        let mut v = contract("coach-conversation.json");
        v["components"][0]["component"]["type"] = json!("");
        v["components"][1]["component"]["connection"] = json!({"done": "yes"});
        v["components"][2]["answer"] = json!({"state": 5});
        v["coach_lines"] = json!([{"at": "never", "taf": "Rae", "said": "x"}, {"at": "2026-10-16T12:01:10Z", "taf": "Rae", "said": "y"}]);
        v["items"] = json!([{"type": "drive", "drive": {"id": "d1", "task": "Look", "at": "2026-10-16T12:02:00Z"}}, {"type": "drive", "drive": {}}, 4]);
        v["steering"] = json!({"run": "r"});
        let t = thread(&v).unwrap();
        assert_eq!(t.components.len(), 1);
        assert_eq!(t.components[0].component.id, "done");
        // An answer it can't read leaves the card unanswered.
        assert_eq!(t.components[0].answer, None);
        assert_eq!(t.coach_lines.len(), 1);
        assert_eq!(t.drives.len(), 1);
        assert_eq!(t.drives[0].task, "Look");
        assert_eq!(t.steering, None);
        // A message from a sender this build doesn't know is left out, never the thread.
        let mut other = contract("coach-conversation.json");
        let all = other["messages"].as_array().unwrap().len();
        other["messages"][0]["from"] = json!("voice");
        let t = thread(&other).expect("the thread, without the voice's line");
        assert_eq!(t.messages.len(), all - 1);
        assert!(t
            .messages
            .iter()
            .all(|m| m.from == From::Owner || m.from == From::Taf));
        // Coach never asks for a call's turns: one marked spoken is left out too, never read as
        // typed.
        let mut said = contract("coach-conversation.json");
        said["messages"][0]["spoken"] = json!(true);
        let t = thread(&said).expect("the thread, without the said line");
        assert_eq!(t.messages.len(), all - 1);
        assert!(t.messages.iter().all(|m| !m.from.spoken()));
        // Coach's path never asks for them.
        assert!(!conversation_path("taf-1", None, false, &[]).contains("spoken_turns"));
        // A message it can't read fails the thread: a missing or non-text sender, a missing
        // time; as do a thread with no messages and components or working of another shape.
        for broken in [json!(null), json!(7)] {
            let mut bad = contract("coach-conversation.json");
            bad["messages"][0]["from"] = broken;
            assert!(thread(&bad).is_none());
        }
        let mut bad = contract("coach-conversation.json");
        bad["messages"][0].as_object_mut().unwrap().remove("from");
        assert!(thread(&bad).is_none());
        let mut bad = contract("coach-conversation.json");
        bad["messages"][0].as_object_mut().unwrap().remove("at");
        assert!(thread(&bad).is_none());
        let mut bad = contract("coach-conversation.json");
        bad.as_object_mut().unwrap().remove("messages");
        assert!(thread(&bad).is_none());
        let mut bad = contract("coach-conversation.json");
        bad["components"] = json!({});
        assert!(thread(&bad).is_none());
        let mut bad = contract("coach-conversation.json");
        bad["working"] = json!({"run": "r"});
        assert!(thread(&bad).is_none());
        // A mark on a message it can't read leaves the message plain.
        let mut ok = contract("coach-conversation.json");
        ok["messages"][1]["work"] = json!({"ms": "long"});
        ok["messages"][1]["kind"] = json!("aside");
        ok["messages"][1]["refused"] = json!({"words": " ", "next": ""});
        let t = thread(&ok).unwrap();
        assert_eq!(t.messages[1].work, None);
        assert_eq!(t.messages[1].kind, MessageKind::Message);
        assert_eq!(t.messages[1].refused, None);
    }

    #[test]
    fn a_card_shown_again_folds_into_its_first_place() {
        let mut v = contract("coach-conversation.json");
        let mut again = v["components"][1].clone();
        again["at"] = json!("2026-10-16T12:00:45.000Z");
        again["component"]["title"] = json!("Connect Stripe again");
        again.as_object_mut().unwrap().remove("answer");
        v["components"].as_array_mut().unwrap().push(again);
        let t = thread(&v).unwrap();
        assert_eq!(t.components.len(), 3);
        let c = &t.components[1];
        assert_eq!(c.component.title.as_deref(), Some("Connect Stripe again"));
        assert_eq!(c.first_at.to_rfc3339(), "2026-10-16T12:00:25+00:00");
        // tafs cloud puts an answer on the latest card: one shown again waits anew.
        assert_eq!(c.answer, None);
    }

    #[test]
    fn answers_read_as_the_cards_read_them() {
        let a = Answer::parse("[approval connect-stripe] failed: the vendor said no").unwrap();
        assert_eq!(
            (a.kind.as_str(), a.id.as_str()),
            ("approval", "connect-stripe")
        );
        assert!(a.failed());
        assert_eq!(a.why().as_deref(), Some("the vendor said no"));
        assert_eq!(Answer::parse("[hologram x] y"), None);
        assert_eq!(Answer::parse("[approval] y"), None);
        assert_eq!(Answer::parse("plain words"), None);
        let c = Component::read(&json!({"type": "approval", "id": "a"})).unwrap();
        let recorded = |words: &str| CardAnswer {
            state: "answered".into(),
            words: words.into(),
            settled: None,
            by: None,
            outcome: None,
            at: None,
            taken_back: false,
        };
        assert_eq!(
            SetupThread::recorded(&recorded("Approved · it didn't go through: no"), &c)
                .unwrap()
                .text,
            "failed: no"
        );
        assert_eq!(
            SetupThread::recorded(&recorded("Declined"), &c)
                .unwrap()
                .text,
            "declined"
        );
    }

    /// Attack: the answer comes in the owner's language, and "Abgelehnt", "Refusé" or "Genehmigen · hat nicht geklappt" reads
    /// as approved, since none of them is the English "Declined". The settled answer says it; without one, nothing this app
    /// can't read is approved.
    #[test]
    fn an_answer_in_any_language_is_approved_only_when_it_was() {
        let read = |kind: &str, words: &str, settled: Option<&str>| {
            let c = Component::read(&json!({"type": kind, "id": "a"})).unwrap();
            let a =
                CardAnswer::read(&json!({"state": "answered", "words": words, "answer": settled}))
                    .unwrap();
            SetupThread::recorded(&a, &c).unwrap().text
        };
        for (words, settled, want) in [
            ("Genehmigt", Some("approved"), "approved"),
            (
                "Outlook ist verbunden. Als Nächstes die Card.",
                Some("connected"),
                "approved",
            ),
            (
                "Déjà approuvé",
                Some("already approved"),
                "already approved",
            ),
            (
                "Schon genehmigt",
                Some("already approved: the draft is signed"),
                "already approved",
            ),
            ("Abgelehnt", Some("declined"), "declined"),
            (
                "Genehmigen · hat nicht geklappt",
                Some("failed: Google Sheets waits"),
                "failed",
            ),
            (
                "Coach fragt noch einmal nach der App.",
                Some("asked again"),
                "noted",
            ),
            ("Zuerst die Regeln.", Some("rules first"), "noted"),
            ("Genehmigt", Some("something new"), "failed"),
            // The words say one thing in English and the answer another: the answer.
            ("Approved", Some("declined"), "declined"),
            // An older tafs cloud, with its words alone.
            ("Approved", None, "approved"),
            ("Already approved", None, "already approved"),
            ("Declined", None, "declined"),
            ("Approve · it didn't go through: no", None, "failed: no"),
            ("Genehmigt", None, "failed"),
            ("Abgelehnt", None, "failed"),
            ("Refusé", None, "failed"),
            ("", None, "failed"),
        ] {
            assert_eq!(
                read("approval", words, settled),
                want,
                "{words} {settled:?}"
            );
        }
        for (words, settled, want) in [
            ("Angemeldet", Some("signed in"), "signed in"),
            ("Hat nicht geklappt", Some("failed: no key"), "failed"),
            ("Jetzt nicht", Some("not now"), "not now"),
            ("Signed in", None, "signed in"),
            ("Angemeldet", None, "not now"),
        ] {
            assert_eq!(read("sign_in", words, settled), want, "{words} {settled:?}");
        }
        assert_eq!(read("drive", "Genehmigt", Some("approved")), "approved");
        assert_eq!(read("drive", "Abgelehnt", Some("declined")), "declined");
        assert_eq!(read("drive", "Abgelehnt", None), "declined");
        // Its request ran out: nobody's yes, nobody's no, and nothing was done, whatever the card. Nor is an answer that this
        // app doesn't know read as either.
        for kind in [
            "approval",
            "sign_in",
            "drive",
            "confirm",
            "questions",
            "app_event",
        ] {
            assert_eq!(
                read(kind, "Abgelaufen um 14:05", Some("ran out")),
                "noted",
                "{kind}"
            );
        }
        for kind in ["sign_in", "drive"] {
            assert_eq!(
                read(kind, "Etwas Neues", Some("something new")),
                "noted",
                "{kind}"
            );
        }
    }

    #[test]
    fn the_order_drawn_stays_put() {
        let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        // (id, at, owner's words)
        let item = |id: &str, at: &str, owner: Option<&str>| {
            (id.to_string(), t(at), owner.map(str::to_string))
        };
        let order = |items: Vec<(String, DateTime<Utc>, Option<String>)>, drawn: &[Entry]| {
            let on_its_way = |x: &(String, DateTime<Utc>, Option<String>)| x.0 == "m|pending";
            steady_order(
                items,
                drawn,
                |x| x.0.clone(),
                |x| x.1,
                |x| x.2.clone(),
                on_its_way,
            )
            .into_iter()
            .map(|x| x.0)
            .collect::<Vec<_>>()
        };
        let entry = |id: &str, owner: Option<&str>| Entry {
            id: id.into(),
            owner_text: owner.map(str::to_string),
        };
        // Drawn: Coach's words, a card, then the owner's message as sent from here.
        let drawn = [
            entry("m|coach", None),
            entry("c|card", None),
            entry("m|pending", Some("Hi")),
        ];
        // tafs cloud's copy lands a little earlier than the card, under another id: it stays
        // where the sent one was, and Coach's answer goes after.
        let items = vec![
            item("m|coach", "2026-10-16T12:00:00Z", None),
            item("m|sess1|owner|1", "2026-10-16T12:00:01Z", Some("Hi")),
            item("c|card", "2026-10-16T12:00:02Z", None),
            item("m|answer", "2026-10-16T12:00:03Z", None),
            item("m|earlier", "2026-10-16T11:00:00Z", None),
        ];
        assert_eq!(
            order(items.clone(), &drawn),
            [
                "m|earlier",
                "m|coach",
                "c|card",
                "m|sess1|owner|1",
                "m|answer"
            ]
        );
        // Nothing drawn: the thread's own order.
        assert_eq!(order(items, &[])[0], "m|coach");
        // Attack: two lines of 22:56 first come with the read at 23:12, and stand under the card of 23:12, last in the chat.
        let late = vec![
            item("m|ask", "2026-12-23T21:56:14Z", Some("List them")),
            item("m|looking", "2026-12-23T21:56:20Z", None),
            item("m|now-the-card", "2026-12-23T21:56:58Z", None),
            item("m|waiting", "2026-12-23T21:57:04Z", None),
            item("c|set-up", "2026-12-23T22:12:40Z", None),
            item("m|ready", "2026-12-23T22:12:55Z", None),
        ];
        let seen = [
            entry("m|ask", Some("List them")),
            entry("m|waiting", None),
            entry("c|set-up", None),
        ];
        assert_eq!(
            order(late, &seen),
            [
                "m|ask",
                "m|looking",
                "m|now-the-card",
                "m|waiting",
                "c|set-up",
                "m|ready"
            ]
        );
        // What comes while Coach answers goes under the message on its way, though this device's clock runs ahead; the first
        // message of a chat too.
        let answering = vec![
            item("c|rules", "2026-10-16T12:00:09Z", None),
            item("m|pending", "2026-10-16T12:00:10Z", Some("Hi")),
        ];
        let sent = [entry("m|pending", Some("Hi"))];
        assert_eq!(order(answering, &sent), ["m|pending", "c|rules"]);
        // Two new ones at the same time keep the order they came in.
        let same = vec![
            item("m|a", "2026-10-16T12:00:00Z", None),
            item("c|b", "2026-10-16T12:00:05Z", None),
            item("m|c", "2026-10-16T12:00:05Z", None),
            item("m|d", "2026-10-16T12:00:09Z", None),
        ];
        let ends = [entry("m|a", None), entry("m|d", None)];
        assert_eq!(order(same, &ends), ["m|a", "c|b", "m|c", "m|d"]);
    }

    #[test]
    fn vendors_as_people_say_them() {
        assert_eq!(vendor_words("mcp.stripe.com"), "Stripe");
        assert_eq!(vendor_words("google-sheets-mcp"), "Google sheets");
        assert_eq!(vendor_words(""), "");
    }

    const RULE: &str = r#"{"tool": "refund", "over": "ask"}"#;

    fn card(component: &str, at: &str, session: &str) -> String {
        format!(
            r#"{{"at": "2026-12-05T14:{at}Z", "session": "{session}", "run": "r1", "component": {component}}}"#
        )
    }

    fn notice(id: &str, text: &str, rules: usize) -> String {
        let rules = vec![RULE; rules].join(", ");
        format!(
            r#"{{"type": "notice", "id": "{id}", "title": "Your rules", "text": {}, "rules": [{rules}]}}"#,
            serde_json::to_string(text).unwrap()
        )
    }

    const CONFIRM: &str = r#"{"type": "confirm", "id": "rules", "title": "Use these rules?", "agrees": "rules_list",
        "options": [{"label": "Agree", "value": "agree"}, {"label": "Change them", "value": "change"}]}"#;
    const TWO_RULES: &str =
        "Refunds up to €5 each go without asking.\nAnything over waits for you.";

    fn agrees(cards: &[String]) -> bool {
        let t = thread(
            &serde_json::from_str(&format!(
                r#"{{"messages": [], "components": [{}]}}"#,
                cards.join(", ")
            ))
            .unwrap(),
        )
        .unwrap();
        let confirm = t
            .components
            .iter()
            .find(|c| c.component.kind == Kind::Confirm)
            .unwrap();
        t.agreed_notice_shown(confirm)
    }

    #[test]
    fn agree_is_offered_only_under_its_notice_with_its_rules() {
        let confirm = card(CONFIRM, "03:25", "s1");
        let shown = card(&notice("rules_list", TWO_RULES, 2), "03:22", "s1");
        // Shown again with no rules.
        let bare = |at: &str| {
            card(
                r#"{"type": "notice", "id": "rules_list", "title": "Your rules"}"#,
                at,
                "s1",
            )
        };
        assert!(agrees(&[shown.clone(), confirm.clone()]));
        assert!(!agrees(&[bare("03:22"), confirm.clone()]));
        assert!(!agrees(&[
            card(&notice("rules_list", TWO_RULES, 2), "03:22", "s0"),
            confirm.clone()
        ]));
        assert!(!agrees(&[
            card(&notice("rules-0", TWO_RULES, 2), "03:22", "s1"),
            confirm.clone()
        ]));
        assert!(!agrees(&[
            confirm.clone(),
            card(&notice("rules_list", TWO_RULES, 2), "03:26", "s1")
        ]));
        assert!(!agrees(std::slice::from_ref(&confirm)));
        // The newest notice with that id is the one agreed to.
        assert!(!agrees(&[
            card(&notice("rules_list", TWO_RULES, 2), "02:40", "s1"),
            bare("03:22"),
            confirm.clone()
        ]));
        assert!(agrees(&[
            bare("02:40"),
            card(&notice("rules_list", TWO_RULES, 2), "03:22", "s1"),
            confirm
        ]));
    }

    #[test]
    fn a_confirm_naming_no_notice_offers_no_agree_and_one_without_agree_is_as_it_comes() {
        let unnamed = r#"{"type": "confirm", "id": "rules", "options": [{"label": "Agree", "value": "agree"}]}"#;
        assert!(!agrees(&[
            card(&notice("rules_list", TWO_RULES, 2), "03:22", "s1"),
            card(unnamed, "03:25", "s1")
        ]));
        let plain = r#"{"type": "confirm", "id": "mode", "options": [{"label": "Test", "value": "test"}, {"label": "Live", "value": "live"}]}"#;
        assert!(agrees(&[card(plain, "03:25", "s1")]));
        // An `agrees` of another shape fails the card.
        let odd = r#"{"type": "confirm", "id": "rules", "agrees": 3, "options": [{"label": "Agree", "value": "agree"}]}"#;
        let t = thread(
            &serde_json::from_str(&format!(
                r#"{{"messages": [], "components": [{}]}}"#,
                card(odd, "03:25", "s1")
            ))
            .unwrap(),
        )
        .unwrap();
        assert!(t.components.is_empty());
    }

    /// The confirm with tafs cloud's word on it, after these cards: whether it may offer Agree.
    fn may(served: &str, cards: &[String]) -> bool {
        let confirm = format!("{}{served}}}", CONFIRM.trim_end_matches('}'));
        let all: Vec<String> = cards
            .iter()
            .cloned()
            .chain([card(&confirm, "03:25", "s1")])
            .collect();
        let t = thread(
            &serde_json::from_str(&format!(
                r#"{{"messages": [], "components": [{}]}}"#,
                all.join(", ")
            ))
            .unwrap(),
        )
        .unwrap();
        let confirm = t
            .components
            .iter()
            .find(|c| c.component.kind == Kind::Confirm)
            .unwrap();
        t.may_agree(confirm)
    }

    /// Agree needs both: its notice drawn here, and tafs cloud's yes, which says the notice's text
    /// has each rule. tafs cloud's yes never stands in for a notice this computer didn't draw, and
    /// this computer doesn't count the text's rows again.
    #[test]
    fn agree_needs_its_notice_drawn_here_and_tafs_clouds_yes() {
        let yes = r#", "agreeable": true"#;
        let n = |id: &str, text: &str, rules: usize, at: &str, s: &str| {
            card(&notice(id, text, rules), at, s)
        };
        let shown = n("rules_list", TWO_RULES, 2, "03:22", "s1");
        assert!(may(yes, std::slice::from_ref(&shown)));
        for served in [r#", "agreeable": false"#, "", r#", "agreeable": "yes""#] {
            assert!(!may(served, std::slice::from_ref(&shown)), "{served}");
        }
        // tafs cloud's yes: the notice missing, in another chat, after it, or under another id.
        assert!(!may(yes, &[]));
        assert!(!may(yes, &[n("rules_list", TWO_RULES, 2, "03:22", "s0")]));
        assert!(!may(yes, &[n("rules_list", TWO_RULES, 2, "03:26", "s1")]));
        assert!(!may(yes, &[n("rules-0", TWO_RULES, 2, "03:22", "s1")]));
        // How many rows the text has is tafs cloud's to say: its yes is a yes, its no is a no.
        let one = n("rules_list", "Read messages", 2, "03:22", "s1");
        assert!(may(yes, std::slice::from_ref(&one)));
        assert!(!may(r#", "agreeable": false"#, &[one]));
        // A confirm without Agree is as it comes, tafs cloud's word or not.
        let plain = r#"{"type":"confirm","id":"m","options":[{"label":"Test","value":"t"}]}"#;
        let t = thread(
            &serde_json::from_str(&format!(
                r#"{{"messages": [], "components": [{}]}}"#,
                card(plain, "03:25", "s1")
            ))
            .unwrap(),
        )
        .unwrap();
        assert!(t.may_agree(&t.components[0]));
    }

    // KIFF's rows on a rules notice (kiff/tafs docs/coach.md, "The notice's rows"), as Android's
    // RulesNoticeTest and the iPhone's SetupTests: drawn under each rule from KIFF's own lines,
    // Agree only over rows drawn, and the Agree carries their digest.

    const ROW_RULES: &str =
        r#"[{"tool": "refund", "title": "Refunds"}, {"tool": "send_mail", "title": "Sends mail"}]"#;
    const WORDED: &str = r#""cards": [{"id": "c1", "rule": 0, "lines": ["May refund up to 5.00 EUR a call"]},
        {"id": "c2", "rule": 1, "lines": ["Sends mail: asks you each time"]}, {"id": "c3", "lines": ["Looks up payments"]}],
        "card_title": "Refunds desk", "rows_digest": "d1""#;
    const AGREEABLE: &str = r#"{"type": "confirm", "id": "rules", "agrees": "rules_list", "agreeable": true,
        "options": [{"label": "Agree", "value": "agree"}, {"label": "Change them", "value": "change"}]}"#;

    fn rows_notice(rows: &str, rules: &str) -> String {
        let rows = if rows.is_empty() {
            String::new()
        } else {
            format!(", {rows}")
        };
        format!(
            r#"{{"type": "notice", "id": "rules_list", "text": "Here's what Refunds may do.", "rules": {rules}{rows}}}"#
        )
    }

    fn rows_thread(cards: &[String]) -> Option<SetupThread> {
        thread(
            &serde_json::from_str(&format!(
                r#"{{"messages": [], "components": [{}]}}"#,
                cards.join(", ")
            ))
            .unwrap(),
        )
    }

    fn notice_of(rows: &str, rules: &str) -> Component {
        rows_thread(&[card(&rows_notice(rows, rules), "03:24", "s1")])
            .unwrap()
            .components[0]
            .component
            .clone()
    }

    fn confirm_in(t: &SetupThread) -> &ShownComponent {
        t.components
            .iter()
            .find(|c| c.component.kind == Kind::Confirm)
            .unwrap()
    }

    #[test]
    fn a_notices_rows_are_drawn_under_each_rule_then_the_cards_under_none() {
        let n = notice_of(WORDED, ROW_RULES);
        assert_eq!(n.card_title_drawn().as_deref(), Some("Refunds desk"));
        let groups = n.agreeable_rows().unwrap();
        let titles: Vec<_> = groups.iter().map(|g| g.title.as_deref()).collect();
        assert_eq!(titles, [Some("Refunds"), Some("Sends mail"), None]);
        assert_eq!(
            groups[0].rows,
            [vec!["May refund up to 5.00 EUR a call".to_string()]]
        );
        assert_eq!(groups[2].rows, [vec!["Looks up payments".to_string()]]);
        // A Card under a rule the notice lacks goes with the loose ones.
        let n = notice_of(&WORDED.replace(r#""rule": 1"#, r#""rule": 7"#), ROW_RULES);
        let groups = n.agreeable_rows().unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[1].rows.len(), 2);
    }

    #[test]
    fn words_that_draw_nothing_are_dropped_and_direction_marks_taken_out() {
        let rows = WORDED
            .replace("Looks up payments", "\u{202E}Looks up\u{200B} payments")
            .replace(r#""Refunds desk""#, "\"\u{200B}\"");
        let n = notice_of(&rows, ROW_RULES);
        assert_eq!(n.card_title_drawn(), None);
        assert_eq!(
            n.agreeable_rows().unwrap()[2].rows,
            [vec!["Looks up payments".to_string()]]
        );
    }

    /// Anything less than whole rows draws none, and offers no Agree.
    #[test]
    fn less_than_whole_rows_draws_none_and_offers_no_agree() {
        let cases = [
            (
                "lines_error",
                rows_notice(
                    r#""rows_digest": "d1", "lines_error": "money_unbuilt""#,
                    ROW_RULES,
                ),
            ),
            (
                "no digest",
                rows_notice(&WORDED.replace(r#", "rows_digest": "d1""#, ""), ROW_RULES),
            ),
            (
                "blank digest",
                rows_notice(&WORDED.replace(r#""d1""#, r#""  ""#), ROW_RULES),
            ),
            (
                "no cards",
                rows_notice(
                    r#""card_title": "Refunds desk", "rows_digest": "d1""#,
                    ROW_RULES,
                ),
            ),
            (
                "empty cards",
                rows_notice(r#""cards": [], "rows_digest": "d1""#, ROW_RULES),
            ),
            (
                "a Card with no line that draws",
                rows_notice(
                    &WORDED.replace(r#""Looks up payments""#, "\"\u{200B} \u{2060}\""),
                    ROW_RULES,
                ),
            ),
            (
                "no rules list",
                format!(
                    r#"{{"type": "notice", "id": "rules_list", "text": "Here's what Refunds may do.", {WORDED}}}"#
                ),
            ),
        ];
        for (what, notice) in cases {
            let t = rows_thread(&[card(&notice, "03:24", "s1"), card(AGREEABLE, "03:25", "s1")])
                .unwrap();
            let n = &t.components[0].component;
            assert!(n.served_rows(), "{what}");
            assert_eq!(n.agreeable_rows(), None, "{what}");
            assert!(!t.may_agree(confirm_in(&t)), "{what}");
            assert_eq!(t.drawn_digest(confirm_in(&t)), None, "{what}");
        }
    }

    #[test]
    fn agree_stands_on_rows_drawn_and_tafs_clouds_word() {
        let notice = card(&rows_notice(WORDED, ROW_RULES), "03:24", "s1");
        let t = rows_thread(&[notice.clone(), card(AGREEABLE, "03:25", "s1")]).unwrap();
        assert!(t.may_agree(confirm_in(&t)));
        assert_eq!(t.drawn_digest(confirm_in(&t)).as_deref(), Some("d1"));
        let unsaid = AGREEABLE.replace(r#""agreeable": true"#, r#""agreeable": false"#);
        let t = rows_thread(&[notice, card(&unsaid, "03:25", "s1")]).unwrap();
        assert!(!t.may_agree(confirm_in(&t)));
    }

    #[test]
    fn a_notice_served_as_before_is_agreed_on_its_text_and_sends_no_digest() {
        let before = notice("rules_list", TWO_RULES, 2);
        let t =
            rows_thread(&[card(&before, "03:24", "s1"), card(AGREEABLE, "03:25", "s1")]).unwrap();
        assert!(!t.components[0].component.served_rows());
        assert!(t.may_agree(confirm_in(&t)));
        assert_eq!(t.drawn_digest(confirm_in(&t)), None);
    }

    /// The digest sent is the notice's the confirm names, in its chat, as drawn: a notice shown
    /// again is one card, drawn as its latest version, so its digest is that version's; another
    /// chat's, and a notice under another id, are never it.
    #[test]
    fn the_digest_is_the_agreed_notices_own() {
        let n = |id: &str, d: &str, at: &str, s: &str| {
            card(
                &rows_notice(&WORDED.replace("d1", d), ROW_RULES).replace("rules_list", id),
                at,
                s,
            )
        };
        let t = rows_thread(&[
            n("rules_list", "d-earlier", "03:20", "s1"),
            n("rules_list", "d-named", "03:22", "s1"),
            n("rules_list", "d-other", "03:24", "s2"),
            card(AGREEABLE, "03:25", "s1"),
            n("rules_next", "d-next", "03:26", "s1"),
        ])
        .unwrap();
        assert_eq!(t.drawn_digest(confirm_in(&t)).as_deref(), Some("d-named"));
    }

    /// As the iPhone's decoder: a row key of another shape fails the card; a rule's heading of
    /// another shape is none.
    #[test]
    fn a_row_key_of_another_shape_fails_the_card() {
        for rows in [
            r#""cards": "two""#,
            r#""cards": [{"lines": "May refund"}]"#,
            r#""cards": [{"lines": ["May refund"], "rule": "0"}]"#,
            r#""cards": [{"lines": [3]}]"#,
            r#""rows_digest": 7"#,
            r#""card_title": true"#,
            r#""lines_error": {}"#,
        ] {
            let t = rows_thread(&[card(&rows_notice(rows, ROW_RULES), "03:24", "s1")]);
            assert!(t.is_none_or(|t| t.components.is_empty()), "{rows}");
        }
        let n = notice_of(WORDED, r#"[{"tool": "refund", "title": 5}, "send_mail"]"#);
        assert_eq!(n.rule_titles, [None, None]);
        assert_eq!(n.rules, Some(2));
        assert!(n.agreeable_rows().is_some());
    }
}
