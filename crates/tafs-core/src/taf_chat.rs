//! A taf's chat (`TafChatView`, `AppModel`'s Chat and "A taf's chat, live", `TafsCloud.Thread`):
//! the thread as tafs cloud reads it (`GET /v1/tafs/{id}/conversation`, decoded exactly as strictly
//! or as leniently as the iPad's `thread(_:)`), what the chat holds while a message goes
//! (`ChatState`, `deliverChat`, `submitChat`, `stopChat`, `retryChat`, `settleSteering`), the
//! thread in one order (`chatItems`, `heldAfterItsWords`, `withheldUntilWords`), and what the chat
//! draws, every word tafs cloud's, the card's or the app's at the pin. The sends are Coach's own
//! (`coach_send`): the same routes, bodies and answers, into the taf's live chat. Nothing here
//! sends, and nothing is signed: Resume, after a send refused for a halt, is the phone's.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

use crate::approval::{self, Gate, NotReady};
use crate::coach::{
    array_if, bool_if, date, field, object, text, text_if, ChatMessage, From, MessageKind, Read,
    Refused, Steering, SteeringMessage, PENDING,
};
use crate::coach_lines::WorkLines;
use crate::coach_send::{
    already_recorded, merge, not_with_the_run, stamp, steered_into, too_long, unread_with_the_run,
    waits_with_the_card, ChatTarget, Delivery, Ended, Loaded, Refusal, Repeat, Sent, Steered,
    Submit, Then, Unsent, CHAT_LIMIT,
};
use crate::sidebar::Mode;
use crate::stream::{DoneCall, Event, LiveAnswer, LiveState, ReplyPart, StepStatus};
use crate::words::{WordBook, WordsError};

/// `GET /v1/tafs/{id}/conversation` (`conversation`): the taf's last runs and the person's chats
/// with it, read without a session: the live chat, with a call's turns (`?spoken_turns=1`), the
/// person's and the voice's, each drawn as said in the call.
pub fn conversation_path(taf: &str) -> String {
    format!(
        "{}?spoken_turns=1",
        crate::coach::conversation_path(taf, None, false, &[])
    )
}

/// Where the latest run stopped without finishing (`Capped`): `cost_cap`, `turn_cap`, `max_token`
/// or `refused`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capped {
    pub run: String,
    pub stop: String,
}

/// A taf's card handing a setting to Coach (`AskCoachCard`): the owner's request in the taf's
/// words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskCoachCard {
    pub id: String,
    pub at: DateTime<Utc>,
    pub session: String,
    pub text: String,
}

impl AskCoachCard {
    /// `AskCoachCard.Lenient`: an `ask_coach` card with words, else none; one the app can't read
    /// is none too, never the thread with it.
    fn read(v: &Value) -> Option<AskCoachCard> {
        let shown = object(v).ok()?;
        let at = date(shown, "at").ok()?;
        let session = text_if(shown, "session").ok()?;
        let c = object(field(shown, "component")?).ok()?;
        let kind = text(c, "type").ok()?;
        let id = text(c, "id").ok()?;
        let words = text_if(c, "text").ok()?;
        if kind != "ask_coach" {
            return None;
        }
        let words = words.filter(|t| !t.trim().is_empty())?;
        Some(AskCoachCard {
            id,
            at,
            session: session.unwrap_or_default(),
            text: words,
        })
    }
}

/// The loop card (`TafsCloud.LoopCard`, docs/chat.md): kiff/agents' `confirm` with id
/// `tafs-loop-N` and `loop: {tool, pages}`, shown when a run read page after page of one list.
/// Its title, line and answers are tafs cloud's words ("Still reading", Read on, Stop here); the
/// app keeps the answers' values (`tafs_loop_continue`, `tafs_loop_summarise`) and sends the one
/// tapped. The run waits on it in the taf's own chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopCard {
    pub id: String,
    pub at: DateTime<Utc>,
    pub session: String,
    pub title: String,
    pub text: String,
    pub options: Vec<crate::coach::Choice>,
    /// tafs cloud's words for how it was answered, once it was (blank when it sends none); none
    /// while it waits.
    pub answered: Option<String>,
}

impl LoopCard {
    /// `LoopCard.Lenient`: a `confirm` that carries `loop`, with an id `tafs-loop-…` and at least
    /// one option with a label and a value, else none. One the app can't read is none too,
    /// never the thread with it.
    fn read(v: &Value) -> Option<LoopCard> {
        let shown = object(v).ok()?;
        let at = date(shown, "at").ok()?;
        let session = text_if(shown, "session").ok()?;
        let c = object(field(shown, "component")?).ok()?;
        let id = text(c, "id").ok()?;
        if text(c, "type").ok()? != "confirm"
            || !c.get("loop").is_some_and(Value::is_object)
            || !id.starts_with("tafs-loop-")
        {
            return None;
        }
        let words = |k: &str| {
            c.get(k)
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_default()
        };
        let options: Vec<crate::coach::Choice> = c
            .get("options")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|o| {
                        let label = o.get("label")?.as_str()?.trim();
                        let value = o.get("value")?.as_str()?;
                        (!label.is_empty() && !value.is_empty()).then(|| crate::coach::Choice {
                            value: value.to_string(),
                            label: label.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if options.is_empty() {
            return None;
        }
        let answered = shown.get("answer").filter(|a| a.is_object()).map(|a| {
            a.get("words")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        });
        Some(LoopCard {
            id,
            at,
            session: session.unwrap_or_default(),
            title: words("title"),
            text: words("text"),
            options,
            answered,
        })
    }
}

/// A taf's own question for the person its run acts for (kiff/agents' `ask_owner`, kiff/tafs
/// `docs/chat.md` "A taf's question"), as Android's `AskOwnerCard`: its words and its choices are
/// the taf's. A choice answers it on the taf's card route with the question's own chat; with
/// choices or none, a message typed in that chat answers it too, and the run goes on where it
/// stopped. It's words, never an approval: nothing here signs, and answering it widens nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TafQuestion {
    pub id: String,
    pub at: DateTime<Utc>,
    /// The chat it waits in: kiff/agents takes a choice only from there.
    pub session: String,
    /// The run that asked it, as the thread serves each card (`run`); none where it names none.
    pub run: Option<String>,
    pub title: String,
    pub text: String,
    /// One button each, in the taf's own labels; none for a question answered in words.
    pub options: Vec<crate::coach::Choice>,
    /// kiff/agents' words for how it was answered, once it was (blank when it sends none); none
    /// while it waits.
    pub answered: Option<String>,
}

impl TafQuestion {
    /// An `ask_owner` with its id and time; a choice with no label or no value is no button. One
    /// the app can't read is none, never the thread with it.
    fn read(v: &Value) -> Option<TafQuestion> {
        let shown = object(v).ok()?;
        let at = date(shown, "at").ok()?;
        let session = text_if(shown, "session").ok()?;
        let c = object(field(shown, "component")?).ok()?;
        if text(c, "type").ok()? != "ask_owner" {
            return None;
        }
        let id = text(c, "id").ok().filter(|id| !id.is_empty())?;
        let words = |k: &str| {
            c.get(k)
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        let options = c
            .get("options")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|o| {
                        let label = o.get("label")?.as_str()?.trim();
                        let value = o.get("value")?.as_str()?;
                        (!label.is_empty() && !value.is_empty()).then(|| crate::coach::Choice {
                            value: value.to_string(),
                            label: label.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let answered = shown.get("answer").filter(|a| a.is_object()).map(|a| {
            a.get("words")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        });
        Some(TafQuestion {
            id,
            at,
            session: session.unwrap_or_default(),
            run: text_if(shown, "run")
                .ok()
                .flatten()
                .filter(|r| !r.is_empty()),
            title: words("title"),
            text: words("text"),
            options,
            answered,
        })
    }
}

/// A taf's thread, oldest first (`TafsCloud.Thread`), and the session it's at work in now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TafThread {
    pub messages: Vec<ChatMessage>,
    pub working: Option<String>,
    /// The run at work in `working`.
    pub working_run: Option<String>,
    /// What the owner wrote to the latest run that it hasn't read.
    pub steering: Option<Steering>,
    /// The latest run stopped without finishing, with no words for it.
    pub capped: Option<Capped>,
    /// The taf's `ask_coach` cards.
    pub ask_coach: Vec<AskCoachCard>,
    /// The loop cards a run waits on in this chat ("Still reading"), as the thread has them.
    pub loop_cards: Vec<LoopCard>,
    /// The taf's own questions for the person (`ask_owner`), as the thread has them.
    pub questions: Vec<TafQuestion>,
    /// Each run's result card no person's chat started (`results`), oldest first, one per run.
    pub results: Vec<crate::taf_result::RunResult>,
    /// Whether Talk can be drawn on this chat (`voice`), as tafs cloud says. None where it says
    /// nothing: Talk isn't drawn.
    pub voice: Option<Voice>,
    /// How the latest run ended, when it ended done with no answer while a call wasn't sent or
    /// its outcome isn't known (`ended`). None while a `failed` is served.
    pub ended: Option<RunEnded>,
    /// The latest run stopped with no answer, in tafs cloud's words (`failed`).
    pub failed: Option<crate::run_failed::RunFailed>,
    /// What the taf is handling, and the chat's one line for it (`handling_count`); none with
    /// nothing open.
    pub handling: Option<HandlingCount>,
}

/// What a taf is handling, as its conversation says it (`handling_count`, the running list): how
/// many items are open, how many need the person, and the chat's one line, written whole by tafs
/// cloud ("Handling 11 · 2 need you"). The app joins no words and applies no plural or zero rule
/// of its own: it draws `line` as it is, with a mark only while something needs the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlingCount {
    pub open: u32,
    pub need_you: u32,
    pub line: String,
}

impl HandlingCount {
    /// The mark beside the line: only while something needs the person.
    pub fn needs_you(&self) -> bool {
        self.need_you > 0
    }

    /// Leniently: none without it, with nothing open, or without its line (a non-object has
    /// neither), so nothing open draws no line. None too unless both counts are whole numbers
    /// from 0 and no more need the person than are open, as the phones and the Mac read it: a
    /// count that can't be true is never drawn, in part or with its mark.
    fn read(r: &serde_json::Map<String, Value>) -> Option<HandlingCount> {
        let h = object(field(r, "handling_count")?).ok()?;
        let count = |key: &str| {
            field(h, key)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        let open = count("open").filter(|n| *n > 0)?;
        let need_you = count("need_you").filter(|n| *n <= open)?;
        let line = text(h, "line").ok()?.trim().to_string();
        (!line.is_empty()).then_some(HandlingCount {
            open,
            need_you,
            line,
        })
    }
}

/// A run that ended done with no answer while a call wasn't sent or its outcome isn't known, as
/// tafs cloud's conversation says it (`ended: {run, words}`, tafs docs/chat.md, "Stop, caps and
/// failures"): the run, and tafs cloud's words for it, Activity's line for that run. The app
/// writes none of its own and draws them as they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEnded {
    pub run: String,
    pub words: String,
}

impl RunEnded {
    /// Leniently: one without its run or its words is none, never the thread with it. None
    /// while the conversation serves a `failed` (a null one is none): that run says its own line.
    fn read(r: &serde_json::Map<String, Value>) -> Option<RunEnded> {
        if field(r, "failed").is_some_and(|f| !f.is_null()) {
            return None;
        }
        let e = object(field(r, "ended")?).ok()?;
        let run = text(e, "run").ok().filter(|r| !r.is_empty())?;
        let words = text(e, "words").ok()?.trim().to_string();
        (!words.is_empty()).then_some(RunEnded { run, words })
    }
}

/// A chat's `voice`: `{available: true}`, or `{available: false, why}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    pub available: bool,
    /// Why not, when not: `off`, `coach`, `no_agent`, `not_shared` or `day_used`; a word the
    /// app doesn't know is kept as said.
    pub why: Option<String>,
}

impl Voice {
    /// Leniently: a `voice` the app can't read is none, never the thread with it.
    fn read(v: &Value) -> Option<Voice> {
        let r = object(v).ok()?;
        let available = bool_if(r, "available").ok()??;
        let why = if available {
            None
        } else {
            text_if(r, "why").ok()?
        };
        Some(Voice { available, why })
    }

    /// Talk is drawn only where tafs cloud says it's available.
    pub fn talk_drawn(voice: Option<&Voice>) -> bool {
        voice.is_some_and(|v| v.available)
    }
}

impl TafThread {
    /// `thread(_:)`: the messages strictly, `working` strictly when there, the steering and the
    /// stop leniently (one the app can't read is none), each card leniently, but `components`
    /// itself an array.
    pub fn read(body: &[u8]) -> Option<TafThread> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Self::read_value(&v).ok()
    }

    fn read_value(v: &Value) -> Read<TafThread> {
        let r = object(v)?;
        let messages = crate::coach::messages_with_spoken(r)?;
        let working = match field(r, "working") {
            None => None,
            Some(w) => {
                let w = object(w)?;
                Some((text(w, "session")?, text_if(w, "run")?))
            }
        };
        let cap = |key: &str| -> Option<Capped> {
            let c = object(field(r, key)?).ok()?;
            Some(Capped {
                run: text(c, "run").ok()?,
                stop: text(c, "stop").ok()?,
            })
        };
        let components = array_if(r, "components", |c| Ok(c.clone()))?.unwrap_or_default();
        let ask_coach = components.iter().filter_map(AskCoachCard::read).collect();
        let loop_cards = components.iter().filter_map(LoopCard::read).collect();
        let questions = components.iter().filter_map(TafQuestion::read).collect();
        // Each leniently: one the app can't read is none, never the thread with it.
        let results = crate::taf_result::RunResult::unique(
            array_if(r, "results", |x| Ok(x.clone()))
                .ok()
                .flatten()
                .unwrap_or_default()
                .iter()
                .filter_map(crate::taf_result::RunResult::read),
        );
        Ok(TafThread {
            messages,
            working_run: working.as_ref().and_then(|w| w.1.clone()),
            working: working.map(|w| w.0),
            steering: field(r, "steering").and_then(|s| Steering::read(s).ok()),
            // Any stop tafs cloud names; `capped` carries the two caps alone, for older apps.
            capped: cap("stopped").or_else(|| cap("capped")),
            ask_coach,
            loop_cards,
            questions,
            results,
            voice: field(r, "voice").and_then(Voice::read),
            ended: RunEnded::read(r),
            failed: crate::run_failed::RunFailed::read(r),
            handling: HandlingCount::read(r),
        })
    }
}

/// The stops of the run's own that end it with no words (`capStops`).
pub const CAP_STOPS: [&str; 4] = ["cost_cap", "turn_cap", "max_token", "refused"];

/// How long a held call's card waits in the chat for the taf's words that explain it
/// (`heldWaitsForWords`).
pub const HELD_WAITS_FOR_WORDS: i64 = 45;

/// A taf's chat as the app holds it (`chats[tafID]`, `ChatState`): what tafs cloud read, what was
/// sent from here that it doesn't have yet, and how the last run ended.
#[derive(Debug, Clone, Default)]
pub struct TafChat {
    /// The taf at tafs cloud.
    pub taf: Option<String>,
    pub thread: TafThread,
    /// Read at least once.
    pub loaded: bool,
    sent: Vec<ChatMessage>,
    /// When the owner last wrote, until the taf answers: tafs cloud may not see the run yet.
    pub awaiting: Option<DateTime<Utc>>,
    /// A message is on its way (`chatSending`): one at a time.
    pub sending: bool,
    pub unsent: Vec<Unsent>,
    next_unsent: u64,
    /// A Retry's id, for the send it starts.
    reuse_id: Option<String>,
    /// The unread messages of runs shown here, by hash, while the page is open.
    settled: HashSet<String>,
    /// Those Retry, Edit or Delete took, kept across launches (`remembered`, `settledKey`): their
    /// hashes, never their text. Read when the chat opens (`remember`).
    pub remembered: HashSet<String>,
    /// Taken since the store last saved them (`rememberTaken`): the app keeps each, then clears.
    pub taken: Vec<String>,
    pub ended: Option<Ended>,
    /// The session the owner stopped: over here at once, whatever tafs cloud still says.
    pub stopped: Option<String>,
    /// The latest run stopped at a cap of its own (`capped`).
    pub capped: Option<String>,
    /// What's said above the box (`chatErrors`).
    pub error: Option<String>,
    /// The taf's answer as it streams (`ChatState.live`).
    pub live: Option<LiveAnswer>,
    /// What went through before a run that failed part-way stopped (`wentThrough`).
    pub went_through: Vec<DoneCall>,
    /// tafs cloud's words for why that run stopped (`failedWhy`).
    pub failed_why: Option<String>,
    /// The failed runs whose message was sent again from here.
    tried: HashSet<String>,
    /// The runs picked back up here, each once (`resumedRuns`).
    resumed: HashSet<String>,
    /// Loop cards answered here, by id (`loopTaken`): answered at once, until the thread's words
    /// for it come.
    pub loop_taken: HashSet<String>,
    /// Each connected tool's title, by its name in KIFF, from planque's grants as last read
    /// (`toolTitle`): its steps say what it does in its connection's words. None until read.
    pub tool_titles: HashMap<String, String>,
    /// Each held call's card key by KIFF's decision id (`heldKeys`), once KIFF was read: a call
    /// held in a streamed answer stays placed after it's answered and no longer held.
    pub held_keys: HashMap<String, String>,
    /// The held calls' cards as the page last drew them, each by its key and where it was held:
    /// what `answers` walks back over, as the person saw it.
    pub held_drawn: Vec<(String, DateTime<Utc>)>,
    /// Where each held call was made (`anchors`, kiff/tafs#206): the item it came after, by its
    /// card's key. Its card stays there.
    pub anchors: HashMap<String, String>,
    /// This taf's Record lines as KIFF's activity was last read (`entries(for:)`): what became
    /// of its calls, and what each moved.
    pub record: Vec<crate::record::Entry>,
    /// Its doors' open knocks as last read (`chatKnocks`): someone wrote through a door, and the
    /// owner answers it here. None where tafs cloud offers no doors.
    pub knocks: Vec<crate::doors::Knock>,
}

/// A taf's stream followed (`followChatStream`'s own): how the run ended, once it says, what
/// went through before, and tafs cloud's words for why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Following {
    pub ended: Option<String>,
    pub done: Vec<DoneCall>,
    pub why: Option<String>,
    /// Whether the run's message may be sent again, as its end said.
    pub retry: Option<bool>,
}

/// A steered message's key: its run, time and words, hashed, never kept as words.
/// The most hashes kept across launches (`settledKept`): older runs are no longer the latest, so
/// theirs don't show.
pub const SETTLED_KEPT: usize = 500;

/// The kept hashes with `key` added last, the oldest dropped past `SETTLED_KEPT`.
pub fn keep_settled(mut kept: Vec<String>, key: &str) -> Vec<String> {
    kept.retain(|k| k != key);
    kept.push(key.to_string());
    let over = kept.len().saturating_sub(SETTLED_KEPT);
    kept.drain(..over);
    kept
}

fn steering_key(s: &Steering, m: &SteeringMessage) -> String {
    use sha2::{Digest, Sha256};
    let at = m.at.timestamp_millis() as f64 / 1000.0;
    let digest = Sha256::digest(format!("{}|{at}|{}", s.run, m.text).as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

impl TafChat {
    /// The taf's question that a line typed now answers, as `answers: {run, card}` names it.
    /// Walked back from the input over what's drawn: the person's own lines are skipped, so a
    /// second try of an answer still names it, and the first item of the taf's side (its words,
    /// a card, a held call, a result) must be its own question, still open. None otherwise, and
    /// the line goes as any other.
    pub fn answers(&self, now: DateTime<Utc>) -> Option<(String, String)> {
        let held = self.held_drawn.clone();
        let items = items_of(self, &held, now);
        for item in items.iter().rev() {
            match item {
                Item::Message(m) if m.from == From::Owner => continue,
                Item::Question(q) if q.answered.is_none() => {
                    return Some((q.run.clone()?, q.id.clone()));
                }
                _ => return None,
            }
        }
        None
    }

    pub fn new(taf: &str) -> TafChat {
        TafChat {
            taf: Some(taf.into()),
            ..TafChat::default()
        }
    }

    /// The taf is at work on its chat (`chatThinking`): tafs cloud says so, unless the owner
    /// stopped that session, or the owner just wrote.
    pub fn thinking(&self) -> bool {
        let working = self
            .thread
            .working
            .as_ref()
            .filter(|w| self.stopped.as_ref() != Some(*w));
        working.is_some() || self.awaiting.is_some()
    }

    /// The taf hasn't answered the owner's last message yet (`awaitingReply`). A call's turns are
    /// passed over: one said after the owner's typed message never ends the wait, and one said
    /// after the taf's answer never starts one.
    pub fn awaiting_reply(&self) -> bool {
        self.thread
            .messages
            .iter()
            .rfind(|m| !m.from.spoken())
            .is_some_and(|m| m.from == From::Owner)
    }

    /// tafs cloud's thread read (`loadChat`): with what was sent from here that it doesn't have
    /// yet, the stop and the cap as it says them, the wait settled, and what a run never read
    /// shown as not sent.
    pub fn took(&mut self, w: &WordBook, thread: TafThread, now: DateTime<Utc>) {
        let sent = not_with_the_run(std::mem::take(&mut self.sent), thread.steering.as_ref());
        let (messages, waiting) = merge(thread.messages.clone(), &sent, now);
        self.sent = waiting;
        // A stopped session that tafs cloud no longer has at work is done with.
        if self.stopped.is_some() && thread.working != self.stopped {
            self.stopped = None;
        }
        // A run at work, or one that answered since, is past its cap.
        self.capped = if thread.working.is_none() {
            thread.capped.as_ref().map(|c| c.stop.clone())
        } else {
            None
        };
        self.thread = TafThread { messages, ..thread };
        self.loaded = true;
        self.error = None;
        self.settle_awaiting(now);
        self.settle_steering(w, now);
    }

    /// `settleChatAwaiting`: the wait ends once tafs cloud says the taf is at work, once it
    /// answered after the owner wrote, or after two minutes with no sign.
    pub fn settle_awaiting(&mut self, now: DateTime<Utc>) {
        let Some(since) = self.awaiting else { return };
        let answered = self
            .thread
            .messages
            .iter()
            .any(|m| m.from == From::Taf && m.at >= since)
            || waits_with_the_card(self.thread.steering.as_ref());
        if self.thread.working.is_some() || answered || now - since > Duration::seconds(120) {
            self.awaiting = None;
        }
    }

    /// `settleSteering`: tafs cloud's `not_sent`, in its words, and what a run that's over never
    /// read, each shown once as not sent. tafs cloud sends the rest itself.
    fn settle_steering(&mut self, w: &WordBook, now: DateTime<Utc>) {
        let Some(s) = self.thread.steering.clone() else {
            return;
        };
        let mut fresh: Vec<(SteeringMessage, String)> = s.not_sent.clone();
        if s.over() {
            let why = w
                .line(if s.status == "CANCELLED" {
                    "chat.steer.stopped_before_read"
                } else {
                    "chat.steer.not_read_before_end"
                })
                .unwrap_or_default();
            fresh.extend(s.untaken.iter().map(|m| (m.clone(), why.clone())));
        }
        for (m, why) in fresh {
            let key = steering_key(&s, &m);
            // Shown once; and once taken, never again, whatever launch this is (`wasSettled`).
            if !self.remembered.contains(&key) && self.settled.insert(key.clone()) {
                self.keep_unsent(&m.text, &why, None, Some(key), false, now);
            }
        }
    }

    fn keep_unsent(
        &mut self,
        text: &str,
        why: &str,
        halted: Option<String>,
        settle: Option<String>,
        busy: bool,
        now: DateTime<Utc>,
    ) {
        self.next_unsent += 1;
        self.unsent.push(Unsent {
            id: self.next_unsent,
            text: text.into(),
            why: why.into(),
            at: now,
            halted,
            settle,
            busy,
            client_id: None,
            waits: crate::coach_send::Waits::No,
            files: Vec::new(),
        });
    }

    /// A message went through: one kept only because the owner wrote too fast is over too
    /// (`clearBusyUnsent`).
    fn clear_busy(&mut self) {
        self.unsent.retain(|u| !u.busy);
    }

    /// The composer's Send (`submitChat`): a message now, or, while the taf works, to its run.
    /// A message too long stays in the box, with why above it.
    pub fn submit(
        &mut self,
        w: &WordBook,
        text: &str,
        now: DateTime<Utc>,
    ) -> Result<Submit, WordsError> {
        let text = text.trim();
        if text.is_empty() || self.taf.is_none() {
            return Ok(Submit::Stay);
        }
        // While the taf works too: its run takes no longer a message than its chat.
        if too_long(text) {
            self.error = Some(w.count("chat.too_long", CHAT_LIMIT as i64, &[])?);
            return Ok(Submit::Stay);
        }
        // Under the taf's open question, the line answers it, whatever run is at work.
        if (self.thinking() || self.sending) && (self.sending || self.answers(now).is_none()) {
            // The message that starts it is still on its way: no run yet, so it stays in the box.
            return Ok(match self.thread.working_run.clone() {
                Some(run) => Submit::Steer {
                    run,
                    text: text.into(),
                    client_id: self.message_id(),
                },
                None => Submit::Stay,
            });
        }
        Ok(match self.deliver(text, now) {
            Some(d) => Submit::Send(d),
            None => Submit::Stay,
        })
    }

    /// `deliverChatOnce`'s start: the message shown at once, faded, until tafs cloud's copy takes
    /// its place; it goes into the taf's live chat. None when it isn't tried.
    pub fn deliver(&mut self, text: &str, now: DateTime<Utc>) -> Option<Delivery> {
        self.deliver_with(text, vec![], now)
    }

    /// `submitChat` with files: a message of their own, the words with them or none.
    pub fn deliver_with(
        &mut self,
        text: &str,
        files: Vec<crate::coach::Attachment>,
        now: DateTime<Utc>,
    ) -> Option<Delivery> {
        let text = text.trim();
        if (text.is_empty() && files.is_empty()) || too_long(text) || self.taf.is_none() {
            return None;
        }
        if self.sending {
            return None;
        }
        // Read before the line itself is drawn: words alone answer the question that stands last.
        let answers = files.is_empty().then(|| self.answers(now)).flatten();
        self.sending = true;
        self.error = None;
        self.ended = None;
        self.capped = None;
        self.went_through.clear();
        self.failed_why = None;
        let latest = self.thread.messages.iter().map(|m| m.at).max();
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
            target: ChatTarget::default(),
            generation: 0,
            files,
            client_id: self.message_id(),
            answers,
        })
    }

    fn drop_local(&mut self, local: &str) {
        self.sent.retain(|m| m.id() != local);
        self.thread.messages.retain(|m| m.id() != local);
    }

    /// Sent: the copy takes tafs cloud's id (`markSent`), and the taf is awaited until it answers.
    pub fn delivered(&mut self, d: &Delivery, sent: &Sent, now: DateTime<Utc>) {
        self.sending = false;
        if let Some(id) = &sent.message {
            for m in self.sent.iter_mut().chain(self.thread.messages.iter_mut()) {
                if m.id() == d.local && m.server_id.is_none() {
                    m.server_id = Some(id.clone());
                }
            }
        }
        self.awaiting = Some(now);
        self.clear_busy();
    }

    /// The stream opened for the message (`deliverChatOnce`, streamed): the taf is at work, and
    /// its answer shows as it's written.
    pub fn streaming(&mut self, now: DateTime<Utc>) {
        self.sending = false;
        self.awaiting = Some(now);
        self.live = Some(LiveAnswer::new(now.timestamp()));
        self.clear_busy();
    }

    /// One of the stream's events (`followChatStream`), for the message on its way `sent`: what
    /// the app does next. The taf's words up to each tool call stay as they were written, in
    /// the order they came; the thread is read only when it holds something new (a message the
    /// owner wrote meanwhile, taken; a run picked back up, saying something).
    pub fn stream_event(
        &mut self,
        w: &WordBook,
        e: &Event,
        sent: Option<&str>,
        f: &mut Following,
    ) -> Result<Then, WordsError> {
        let Some(live) = self.live.as_mut() else {
            return Ok(Then::Draw);
        };
        Ok(match e {
            Event::Session {
                session,
                run,
                message,
                ..
            } => {
                live.session = Some(session.clone());
                live.run = run.clone();
                if let (Some(sent), Some(id)) = (sent, message) {
                    for m in self.sent.iter_mut().chain(self.thread.messages.iter_mut()) {
                        if m.id() == sent && m.server_id.is_none() {
                            m.server_id = Some(id.clone());
                        }
                    }
                }
                Then::Draw
            }
            // A run's result: the thread has its card, replaced in place.
            Event::Taken | Event::Said | Event::Result => Then::Load(Loaded::Keep),
            Event::Text(t) => {
                live.text.push_str(t);
                // Writing again: the tool call it waited on is over.
                live.activity = None;
                live.thinking.clear();
                Then::Draw
            }
            Event::Thinking(t) => {
                live.thinking.push_str(t);
                Then::Draw
            }
            Event::State { state, words } => {
                live.state = Some(LiveState {
                    state: state.clone(),
                    words: words.clone(),
                });
                Then::Draw
            }
            Event::Activity { tool, step, call } => {
                // The words so far are done; the answer goes on below them.
                if !live.text.is_empty() {
                    let t = std::mem::take(&mut live.text);
                    live.parts.push(ReplyPart::Text(t));
                }
                let words = match step {
                    Some(s) => s.clone(),
                    None => {
                        crate::coach_lines::taf_activity_words_titled(w, tool, &self.tool_titles)?
                    }
                };
                live.activity = Some(words.clone());
                live.began(tool, Some(&words), call.as_deref());
                Then::Draw
            }
            Event::Step { call, status } => {
                live.ended(Some(call), StepStatus::from_stream(status));
                Then::Draw
            }
            // It went on after the owner answered a held call: what it did before shows with
            // the answer it wrote then.
            Event::Part => {
                live.new_part();
                Then::Draw
            }
            Event::Held {
                exception,
                invocation,
            } => {
                live.ended(None, StepStatus::Held);
                live.parts.push(ReplyPart::Held {
                    exception: exception.clone(),
                    invocation: invocation.clone(),
                });
                Then::Draw
            }
            Event::End {
                status,
                stop,
                done,
                words,
                retry,
                ..
            } => {
                f.retry = *retry;
                f.ended = Some(status.clone());
                f.done = done.clone();
                f.why = words.clone();
                live.activity = None;
                if CAP_STOPS.contains(&stop.as_str()) {
                    self.capped = Some(stop.clone());
                }
                Then::Draw
            }
            Event::Component | Event::Broken => Then::Draw,
        })
    }

    /// `answerLoopCard`: the owner's answer to a loop card, if it can go: the card waits, the
    /// value is one of its answers, and it wasn't answered here already. Its answers go off at
    /// once. The component's id, the body, and the card's title (else its line) for an error.
    pub fn answer_loop(&mut self, id: &str, value: &str) -> Option<(String, Vec<u8>, String)> {
        let card = self.thread.loop_cards.iter().find(|c| c.id == id)?;
        if card.answered.is_some()
            || !card.options.iter().any(|o| o.value == value)
            || self.loop_taken.contains(id)
        {
            return None;
        }
        let body = crate::coach_send::answer_body(
            &crate::coach_send::AnswerValue::Text(value.to_string()),
            (!card.session.is_empty()).then_some(card.session.as_str()),
        );
        let what = if card.title.is_empty() {
            card.text.clone()
        } else {
            card.title.clone()
        };
        self.loop_taken.insert(id.to_string());
        self.error = None;
        Some((id.to_string(), body, what))
    }

    /// A choice on the taf's question, as Android's `answerCard`, if it can go: the question waits,
    /// the value is one of its choices, it has its own chat to send it with (kiff/agents takes it
    /// only from there), and it wasn't answered here already. Then as a loop card's answer
    /// (`loop_answered`, `loop_not_taken`). The component's id, the body, and its words for an error.
    pub fn answer_question(&mut self, id: &str, value: &str) -> Option<(String, Vec<u8>, String)> {
        let q = self.thread.questions.iter().find(|q| q.id == id)?;
        if q.answered.is_some()
            || q.session.is_empty()
            || !q.options.iter().any(|o| o.value == value)
            || self.loop_taken.contains(id)
        {
            return None;
        }
        let body = crate::coach_send::answer_body(
            &crate::coach_send::AnswerValue::Text(value.to_string()),
            Some(q.session.as_str()),
        );
        let what = if q.text.is_empty() {
            q.title.clone()
        } else {
            q.text.clone()
        };
        self.loop_taken.insert(id.to_string());
        self.error = None;
        Some((id.to_string(), body, what))
    }

    /// tafs cloud took the loop card's answer: the taf is at work again, read as thinking until
    /// its run is followed, and that run is followed again even if it was before the pause.
    pub fn loop_answered(&mut self, run: &str, now: DateTime<Utc>) {
        self.awaiting = Some(now);
        self.ended = None;
        self.resumed.remove(run);
    }

    /// The answer didn't go: the card's answers are back. `why` is said above the box, unless the
    /// card no longer waits (409), when the thread is read again instead.
    pub fn loop_not_taken(&mut self, id: &str, why: Option<String>) {
        self.loop_taken.remove(id);
        if let Some(why) = why {
            self.error = Some(why);
        }
    }

    /// `resumeChat`'s check: the run tafs cloud says is at work while nothing here follows it (the
    /// owner left the chat, or the app, and came back), with its chat; once per run. None while a
    /// message is on its way, an answer streams, or the owner stopped that chat.
    pub fn to_resume(&mut self) -> Option<(String, String)> {
        if self.sending || self.live.is_some() || self.taf.is_none() {
            return None;
        }
        let run = self.thread.working_run.clone()?;
        let session = self.thread.working.clone()?;
        if self.stopped.as_ref() == Some(&session) || !self.resumed.insert(run.clone()) {
            return None;
        }
        Some((run, session))
    }

    /// A run picked back up: its answer streams from what it did so far, under the owner's last
    /// message, which is what Retry sends again should it fail.
    pub fn resuming(&mut self, run: &str, session: &str, now: DateTime<Utc>) -> String {
        let asked = self
            .thread
            .messages
            .iter()
            .rev()
            .find(|m| m.from == From::Owner);
        let mut live = LiveAnswer::new(asked.map_or(now, |m| m.at).timestamp());
        live.run = Some(run.into());
        live.session = Some(session.into());
        self.live = Some(live);
        asked.map(|m| m.text.clone()).unwrap_or_default()
    }

    /// The stream is over, ended or dropped: nothing is at work once the run ended, and how it
    /// ended shows when the owner should know. `text` is what started it, sent again by Retry.
    /// The live answer goes once the thread is read (`live_gone`).
    pub fn stream_over(&mut self, f: &Following, text: &str) {
        if let Some(live) = self.live.as_mut() {
            live.activity = None;
        }
        if f.ended.is_some() {
            self.awaiting = None;
        }
        match f.ended.as_deref() {
            Some("ERROR") => {
                self.ended = Some(Ended::Failed {
                    retry: text.to_string(),
                    repeat: Repeat::Heard(f.retry),
                });
                self.went_through = f.done.clone();
                self.failed_why = f.why.clone();
            }
            Some("CANCELLED") => self.ended = Some(Ended::Stopped),
            _ => {}
        }
    }

    /// KIFF's held calls, read: each one's card key by its decision id (`heldKeys`).
    pub fn know_held(&mut self, calls: impl IntoIterator<Item = (String, String)>) {
        self.held_keys.extend(calls);
    }

    /// `anchorHeld`: once a streamed answer is recorded, where each of its held calls was made,
    /// after the recorded words that came before it, or after the owner's message when it came
    /// first. The answer's words are the session's taf messages after the owner's last, in order.
    pub fn anchor_held(&mut self) {
        let Some(live) = &self.live else {
            return;
        };
        if !live
            .parts
            .iter()
            .any(|p| matches!(p, ReplyPart::Held { .. }))
        {
            return;
        }
        let messages: Vec<&ChatMessage> = self
            .thread
            .messages
            .iter()
            .filter(|m| live.session.as_deref() == Some(m.session.as_str()))
            .collect();
        let last_owner = messages.iter().rposition(|m| m.from == From::Owner);
        let answer: Vec<&&ChatMessage> = messages[last_owner.map_or(0, |i| i + 1)..]
            .iter()
            .filter(|m| m.from == From::Taf)
            .collect();
        let mut before = last_owner.map(|i| format!("m|{}", messages[i].id()));
        let mut said = 0;
        for part in &live.parts {
            match part {
                ReplyPart::Text(_) => {
                    if let Some(m) = answer.get(said) {
                        before = Some(format!("m|{}", m.id()));
                    }
                    said += 1;
                }
                ReplyPart::Held { exception, .. } => {
                    if let (Some(key), Some(before)) = (self.held_keys.get(exception), &before) {
                        self.anchors.insert(key.clone(), before.clone());
                    }
                }
            }
        }
    }

    /// The stream's answer is the thread's now: it goes.
    pub fn live_gone(&mut self) {
        self.live = None;
    }

    /// An approval that landed after its run had ended (`runEndedAfterApproval`, kiff/tafs#1812):
    /// tafs cloud's words, in the line a run that failed part-way shows, with Retry on the owner's
    /// last message, and nothing at work. With no message of the owner's to send again, the words
    /// go above the box. Blank words change nothing; whether anything changed is returned.
    pub fn run_ended_after_approval(&mut self, words: &str) -> bool {
        let words = words.trim();
        if words.is_empty() {
            return false;
        }
        self.awaiting = None;
        self.thread.working = None;
        let last = self
            .thread
            .messages
            .iter()
            .rev()
            .find(|m| m.from == From::Owner);
        match last {
            Some(m) => {
                self.ended = Some(Ended::Failed {
                    retry: m.text.clone(),
                    repeat: Repeat::AsIs,
                });
                self.went_through.clear();
                self.failed_why = Some(words.to_string());
            }
            None => self.error = Some(words.to_string()),
        }
        true
    }

    /// The sample's chat opened (`loadChat` in the sample): what it starts with, read.
    pub fn sample_seed(&mut self, opening: Vec<ChatMessage>) {
        self.thread.messages = opening;
        self.loaded = true;
    }

    /// The sample's answer begins (`deliverChatOnce`'s sample branch): written as it streams,
    /// still sending, so another message waits in the box; never at work, so there's no Stop.
    pub fn sample_live(&mut self, now: DateTime<Utc>) {
        self.live = Some(LiveAnswer::new(now.timestamp()));
    }

    /// The sample's answer written: the owner's message as the thread would have it (the
    /// sample's session), then the answer with what it worked on (`work`, none when it answered
    /// at once).
    pub fn sample_answered(
        &mut self,
        d: &Delivery,
        answer: &str,
        work: Option<crate::coach::Work>,
        now: DateTime<Utc>,
    ) {
        self.sent.retain(|m| m.id() != d.local);
        for m in self.thread.messages.iter_mut() {
            if m.id() == d.local {
                m.session = crate::sample_chat::SESSION.into();
            }
        }
        let latest = self.thread.messages.iter().map(|m| m.at).max();
        let mut reply = crate::sample_chat::message(From::Taf, answer, stamp(latest, now));
        reply.work = work;
        self.thread.messages.push(reply);
        self.live = None;
        self.sending = false;
    }

    /// The sample's answer given up (the chat closed while it wrote): ready to send again.
    pub fn sample_gone(&mut self) {
        self.live = None;
        self.sending = false;
    }

    /// `retryChatRun`: the message the run that failed part-way started with, to send again.
    pub fn retry_run(&mut self) -> Option<String> {
        let again = self.try_again()?;
        self.ended = None;
        self.tried
            .extend(self.thread.failed.as_ref().map(|f| f.run.clone()));
        Some(again.text)
    }

    /// The thread's own line for a run that failed (`runFailedLine`): not while an answer streams, a message is on its way or
    /// the taf is at work, nor in a chat with nothing in it. One that failed here has its own.
    pub fn failed_line(&self) -> Option<&crate::run_failed::RunFailed> {
        let busy = self.live.is_some() || self.sending || self.thinking();
        let here = matches!(self.ended, Some(Ended::Failed { .. }));
        let f = self.thread.failed.as_ref();
        f.filter(|_| !busy && !here && !self.thread.messages.is_empty())
    }

    /// Try again under a failed run's line, where sending its message again is safe.
    pub fn try_again(&self) -> Option<crate::run_failed::TryAgain> {
        crate::run_failed::try_again(
            self.ended.as_ref(),
            self.thread.failed.as_ref(),
            &self.thread.messages,
            &self.tried,
        )
    }

    /// Refused for want of the consent, or because the tafs wait for credits (`why`): the message
    /// leaves the thread, with no Not sent row, and goes back in the box.
    pub fn not_tried(&mut self, d: &Delivery, why: Option<String>) {
        self.sending = false;
        self.drop_local(&d.local);
        if why.is_some() {
            self.error = why;
        }
    }

    /// It didn't go: kept in the thread as not sent, with why; `busy` when the owner wrote too
    /// many too fast.
    pub fn not_sent(
        &mut self,
        d: &Delivery,
        why: &str,
        halted: Option<String>,
        busy: bool,
        answered: Option<u16>,
        now: DateTime<Utc>,
    ) {
        self.sending = false;
        self.drop_local(&d.local);
        self.keep_unsent(&d.text, why, halted, None, busy, now);
        if let Some(u) = self.unsent.last_mut() {
            u.files = d.files.iter().map(crate::attach::Pending::up).collect();
        }
        // Retry keeps the id only where tafs cloud may have taken it (`retry_keeps_id`).
        if crate::coach_send::retry_keeps_id(answered) {
            self.unsent_id(&d.client_id);
        }
    }

    /// The id the next message goes under: a Retry's, else a new one.
    fn message_id(&mut self) -> String {
        self.reuse_id
            .take()
            .unwrap_or_else(crate::coach_send::new_message_id)
    }

    /// The row just kept as not sent keeps its message's id, for Retry.
    fn unsent_id(&mut self, id: &str) {
        if let Some(u) = self.unsent.last_mut() {
            u.client_id = Some(id.into());
        }
    }

    /// Written to the run while the taf works (`steer`, with `hold`): shown at once, as the run
    /// now holds it. Sent at once as the next message: the taf is awaited.
    pub fn steered(&mut self, run: &str, text: &str, steered: &Steered, now: DateTime<Utc>) {
        let current = self.thread.steering.take();
        self.thread.steering = Some(steered_into(current, run, text, steered, now));
        if matches!(steered, Steered::Kept { sent: Some(_), .. }) {
            self.awaiting = Some(now);
        }
        self.clear_busy();
    }

    /// A steer that didn't reach tafs cloud stays in the thread as not sent. The app never
    /// resends it on its own. `sent`: the steer's id, and tafs cloud's status, none when nothing
    /// answered (`retry_keeps_id`).
    pub fn steer_not_sent(
        &mut self,
        text: &str,
        sent: (&str, Option<u16>),
        why: &str,
        halted: Option<String>,
        busy: bool,
        now: DateTime<Utc>,
    ) {
        self.keep_unsent(text, why, halted, None, busy, now);
        let (id, answered) = sent;
        if crate::coach_send::retry_keeps_id(answered) {
            self.unsent_id(id);
        }
    }

    /// The chat Stop stops (`stopChat`): the one at work, else the thread's latest. The wait ends.
    pub fn stop(&mut self) -> Option<String> {
        self.taf.as_ref()?;
        // A streamed message's own chat first.
        let live = self.live.as_ref().and_then(|l| l.session.clone());
        let session = live.or_else(|| self.thread.working.clone()).or_else(|| {
            self.thread
                .messages
                .iter()
                .rev()
                .find(|m| m.session != PENDING)
                .map(|m| m.session.clone())
        })?;
        self.awaiting = None;
        Some(session)
    }

    /// Stopped at once, as the owner sees it: the run ends at its next step.
    pub fn stopped(&mut self, session: &str) {
        self.ended = Some(Ended::Stopped);
        self.stopped = Some(session.into());
    }

    /// Retry on a message that didn't go (`retryChat`): its words to submit again, taken out of
    /// its place until it's sent or kept again.
    pub fn retry(&mut self, id: u64) -> Option<(usize, Unsent)> {
        if self.sending {
            return None;
        }
        let at = self.unsent.iter().position(|u| u.id == id)?;
        let message = self.unsent.remove(at);
        // Sent again under its own id: tafs cloud acts on it once.
        self.reuse_id = message.client_id.clone();
        Some((at, message))
    }

    /// A retry that wasn't taken at all goes back in its place.
    pub fn retry_back(&mut self, at: usize, message: Unsent) {
        self.reuse_id = None;
        let at = at.min(self.unsent.len());
        self.unsent.insert(at, message);
    }

    /// A retry tried and kept as not sent again: still owed, so the new row carries its hash on.
    pub fn retry_kept(&mut self, left: usize, message: &Unsent) {
        if self.unsent.len() > left && message.settle.is_some() {
            if let Some(last) = self.unsent.last_mut() {
                last.settle = message.settle.clone();
            }
        }
        // Gone through: taken for good. Kept again: still owed, so not remembered.
        if !self
            .unsent
            .iter()
            .any(|u| u.settle.is_some() && u.settle == message.settle)
        {
            self.took_unsent(message);
        }
    }

    /// Written with no internet, or behind what waits for it: kept in the chat, and it goes by itself ([`crate::waiting`]).
    pub fn wait(
        &mut self,
        text: &str,
        files: Vec<crate::attach::Pending>,
        now: DateTime<Utc>,
    ) -> u64 {
        self.next_unsent += 1;
        let id = self.next_unsent;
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

    /// Delete (`discardUnsentChat`): out of the thread, not sent.
    pub fn discard(&mut self, id: u64) {
        if let Some(m) = self.unsent.iter().find(|u| u.id == id).cloned() {
            self.took_unsent(&m);
        }
        self.unsent.retain(|u| u.id != id);
    }

    /// `rememberTaken`: a run's unread message taken by Retry, Edit or Delete is kept by its hash,
    /// so a restart doesn't bring it back. One only shown isn't: a restart shows it again.
    fn took_unsent(&mut self, m: &Unsent) {
        if let Some(key) = &m.settle {
            if self.remembered.insert(key.clone()) {
                self.taken.push(key.clone());
            }
        }
    }

    /// What was kept across launches, once read: none of those shows again.
    pub fn remember(&mut self, kept: impl IntoIterator<Item = String>) {
        self.remembered.extend(kept);
    }

    /// Edit (`editUnsentChat`): out of the thread, its words back in the box.
    pub fn edit(&mut self, id: u64) -> Option<String> {
        let message = self.unsent.iter().find(|u| u.id == id)?.clone();
        self.took_unsent(&message);
        self.unsent.retain(|u| u.id != id);
        Some(message.text)
    }

    /// What the thread is read again for (`followChat`): while the taf owes an answer or works,
    /// with a message of the owner's to follow; and while its run holds one it hasn't read.
    pub fn follows(&self) -> bool {
        self.awaiting_reply() || self.thinking() || self.unread().is_some()
    }

    fn unread(&self) -> Option<String> {
        unread_with_the_run(self.thread.steering.as_ref())
    }

    /// A question of the taf's, or its card that asks whether to go on reading, has no answer yet: it may be given on a phone.
    fn asks(&self) -> bool {
        let t = &self.thread;
        t.questions.iter().any(|q| q.answered.is_none())
            || t.loop_cards.iter().any(|c| c.answered.is_none())
    }

    /// How long it's read again for: a run that waits on a card goes on when somebody answers, on a phone perhaps, so
    /// what it holds is followed as long as a card of Coach's is, and so is what it asks.
    pub fn followed_for(&self) -> std::time::Duration {
        if self.unread().is_some() || self.asks() {
            crate::follow::COACH_CARD_WINDOW
        } else {
            crate::follow::CHAT_WINDOW
        }
    }

    /// The owner's message the reads follow now: none while the taf owes nothing, or while
    /// there's nothing of the owner's (as the iPad's).
    pub fn to_follow(&self) -> Option<String> {
        if self.follows() {
            self.unread().or_else(|| self.last_owner())
        } else {
            None
        }
    }

    /// A run no person's chat started is working or waiting, so its result card is still to
    /// come, or the taf asked something: the thread is read again for it, with no message of the
    /// owner's to follow.
    pub fn result_to_come(&self) -> bool {
        use crate::taf_result::State;
        self.thread
            .results
            .iter()
            .any(|r| matches!(r.state, State::Working | State::Waiting { .. }))
            || self.asks()
    }

    /// What tells one read of the results from the next: each one's id, state, and whether it
    /// has come, then each thing it asked and whether that has its answer. A different one is a change, and the reads speed up
    /// again (`result_wait`).
    pub fn results_signature(&self) -> String {
        let t = &self.thread;
        let questions = t.questions.iter().map(|q| (&q.id, &q.answered));
        let asked = questions.chain(t.loop_cards.iter().map(|c| (&c.id, &c.answered)));
        self.thread
            .results
            .iter()
            .map(|r| {
                format!(
                    "{}|{:?}|{}",
                    r.id,
                    r.state,
                    r.result.is_some() || r.answer.is_some()
                )
            })
            .chain(asked.map(|(id, answered)| format!("{id}|{}", answered.is_some())))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// The owner's last message, by id: each one is followed for `follow::CHAT_WINDOW`.
    pub fn last_owner(&self) -> Option<String> {
        self.thread
            .messages
            .iter()
            .rev()
            .find(|m| m.from == From::Owner)
            .map(ChatMessage::id)
    }
}

/// `followChat`'s reads, when nothing streams: the fallback's waits (`follow::CHAT`), for two
/// minutes after each message of the owner's.
pub type Polls = crate::follow::Follow<TafThread>;

/// A taf's chat's reads, from their first wait.
pub fn polls() -> Polls {
    crate::follow::Follow::new(&crate::follow::CHAT, crate::follow::CHAT_WINDOW)
}

// MARK: The thread in one order.

/// One thing in a taf's chat, in the order it happened (`ChatItem`): a message, a call KIFF holds
/// for the owner (by its card's key, held at its time), or a setting the taf hands to Coach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item<'a> {
    Message(&'a ChatMessage),
    Held {
        key: &'a str,
        at: DateTime<Utc>,
    },
    AskCoach(&'a AskCoachCard),
    /// A run asking whether to read on (the loop card), at its time.
    Loop(&'a LoopCard),
    /// The taf's own question for the person (`ask_owner`), where it was asked.
    Question(&'a TafQuestion),
    /// What a run no person's chat started found (its result card), at the run's start, in place
    /// by its id as the run goes on.
    Result(&'a crate::taf_result::RunResult),
    /// What became of a held call, or a call the owner approved, from the Record (`outcome`): the
    /// same row as its card, by its key.
    Outcome(&'a crate::record::Entry),
    /// Someone wrote through a door (`knock`), at its time among the messages: the owner answers
    /// it there.
    Knock(&'a crate::doors::Knock),
    /// The taf's words in the answer streaming now, up to a tool call or being written.
    Streaming {
        id: String,
        text: String,
        session: String,
        at: DateTime<Utc>,
    },
}

impl Item<'_> {
    pub fn id(&self) -> String {
        match self {
            Item::Message(m) => format!("m|{}", m.id()),
            Item::Held { key, .. } => format!("k|{key}"),
            Item::AskCoach(c) => format!("a|{}", c.id),
            Item::Loop(c) => format!("l|{}", c.id),
            Item::Question(q) => format!("q|{}", q.id),
            Item::Result(r) => format!("r|{}", r.id),
            Item::Outcome(e) => format!("k|{}", e.id),
            Item::Knock(k) => format!("d|{}", k.id),
            Item::Streaming { id, .. } => id.clone(),
        }
    }

    pub fn at(&self) -> DateTime<Utc> {
        match self {
            Item::Message(m) => m.at,
            Item::Held { at, .. } => *at,
            Item::AskCoach(c) => c.at,
            Item::Loop(c) => c.at,
            Item::Question(q) => q.at,
            Item::Result(r) => r.at,
            // When the owner answered it: after the taf's "waiting for your approval" and before
            // what it did next. Without the answer's time, where its card was: when it was made.
            Item::Outcome(e) => e
                .answer
                .as_ref()
                .and_then(|a| a.at)
                .or(e.made_at)
                .unwrap_or(e.at),
            Item::Knock(k) => k.at,
            Item::Streaming { at, .. } => *at,
        }
    }

    /// A held call's card, or its outcome while it has no answer's time (`isCard`): it goes after
    /// the taf's words that ask for it, and where it was made.
    fn card_key(&self) -> Option<&str> {
        match self {
            Item::Held { key, .. } => Some(key),
            Item::Outcome(e) if e.answer.as_ref().and_then(|a| a.at).is_none() => Some(&e.id),
            _ => None,
        }
    }

    /// The session of the taf's words: none for anything else (`tafWords`).
    fn taf_words(&self) -> Option<&str> {
        match self {
            Item::Message(m) if m.from == From::Taf && m.kind != MessageKind::Kickoff => {
                Some(&m.session)
            }
            Item::Streaming { session, .. } => Some(session),
            _ => None,
        }
    }
}

/// The Record lines a taf's chat shows (`chatItems`' outcomes): since its first message, what
/// became of every call approved or refused, and of a call the owner approved that wasn't done,
/// is on its way, or whose outcome is unknown. None before the chat's first message.
pub fn outcomes(
    record: &[crate::record::Entry],
    first: Option<DateTime<Utc>>,
) -> impl Iterator<Item = &crate::record::Entry> {
    use crate::record::Kind;
    record.iter().filter(move |e| {
        first.is_some_and(|first| e.at >= first)
            && (matches!(e.kind, Kind::Approved | Kind::Refused)
                || (e.owner_approved
                    && matches!(
                        e.kind,
                        Kind::NotDone | Kind::Sending | Kind::Handed | Kind::Unknown
                    )))
    })
}

/// `chatItems`: the messages, the calls KIFF holds for the owner where they were held, and the
/// settings the taf handed to Coach, by time, each once. A held call's card comes after the taf's
/// words that ask for it, and waits for them a while.
pub fn items<'a>(
    thread: &'a TafThread,
    held: &'a [(String, DateTime<Utc>)],
    now: DateTime<Utc>,
) -> Vec<Item<'a>> {
    items_with(thread, held, None, now)
}

/// `chatItems` with the answer streaming now after the rest, in the order it came.
pub fn items_with<'a>(
    thread: &'a TafThread,
    held: &'a [(String, DateTime<Utc>)],
    live: Option<&LiveAnswer>,
    now: DateTime<Utc>,
) -> Vec<Item<'a>> {
    let mut all: Vec<Item> = thread.messages.iter().map(Item::Message).collect();
    all.extend(held.iter().map(|(key, at)| Item::Held { key, at: *at }));
    all.extend(thread.ask_coach.iter().map(Item::AskCoach));
    all.extend(thread.loop_cards.iter().map(Item::Loop));
    all.extend(thread.questions.iter().map(Item::Question));
    all.extend(thread.results.iter().map(Item::Result));
    // A stable sort: by time, then the order they came in.
    all.sort_by_key(|i| i.at());
    if let Some(live) = live {
        all.extend(streaming_items(live, &thread.messages));
    }
    let mut seen = HashSet::new();
    all.retain(|i| seen.insert(i.id()));
    withheld_until_words(held_after_its_words(all), now)
}

/// `chatItems` as a chat holds them: as `items_with`, and the calls held in the answer streaming
/// now placed in it, where they were made, not by time; once it's recorded, each held call after
/// the item it came after (`placed`).
pub fn items_of<'a>(
    c: &'a TafChat,
    held: &'a [(String, DateTime<Utc>)],
    now: DateTime<Utc>,
) -> Vec<Item<'a>> {
    let key_of = |exception: &str| c.held_keys.get(exception).map(String::as_str);
    let streaming: HashSet<&str> = c
        .live
        .iter()
        .flat_map(|l| l.parts.iter())
        .filter_map(|p| match p {
            ReplyPart::Held { exception, .. } => key_of(exception),
            ReplyPart::Text(_) => None,
        })
        .collect();
    let mut all: Vec<Item> = c.thread.messages.iter().map(Item::Message).collect();
    all.extend(
        held.iter()
            .filter(|(key, _)| !streaming.contains(key.as_str()))
            .map(|(key, at)| Item::Held { key, at: *at }),
    );
    // A door's knocks sit at their own times, so a reply newer than a knock comes after it.
    all.extend(c.knocks.iter().map(Item::Knock));
    all.extend(c.thread.ask_coach.iter().map(Item::AskCoach));
    all.extend(c.thread.loop_cards.iter().map(Item::Loop));
    all.extend(c.thread.questions.iter().map(Item::Question));
    all.extend(c.thread.results.iter().map(Item::Result));
    // What became of its calls, done or not (kiff/tafs#115); those of the answer streaming now
    // are placed in it.
    let first = c.thread.messages.first().map(|m| m.at);
    all.extend(
        outcomes(&c.record, first)
            .filter(|e| !streaming.contains(e.id.as_str()))
            .map(Item::Outcome),
    );
    all.sort_by_key(|i| i.at());
    let mut all = placed(all, &c.anchors);
    if let Some(live) = &c.live {
        let run = live.run.as_deref().unwrap_or("live");
        let session = live.session.clone().unwrap_or_else(|| "live".into());
        let at = DateTime::from_timestamp(live.started, 0).unwrap_or_default();
        let mut n = 0;
        let mut words = |t: &str, all: &mut Vec<Item<'a>>| {
            if !already_recorded(t, live.session.as_deref(), live.started, &c.thread.messages) {
                all.push(Item::Streaming {
                    id: format!("s|{run}|{n}"),
                    text: t.to_string(),
                    session: session.clone(),
                    at,
                });
            }
            n += 1;
        };
        for part in &live.parts {
            match part {
                ReplyPart::Text(t) => words(t, &mut all),
                // Where it was made in the answer: its card while KIFF holds it, then what became
                // of it, in the same place.
                ReplyPart::Held { exception, .. } => {
                    let Some(k) = key_of(exception) else {
                        continue;
                    };
                    let answered = c
                        .record
                        .iter()
                        .find(|e| e.id == k && e.kind != crate::record::Kind::Held);
                    if let Some(e) = answered {
                        all.push(Item::Outcome(e));
                    } else if let Some((key, at)) = held.iter().find(|(key, _)| key == k) {
                        all.push(Item::Held { key, at: *at });
                    }
                }
            }
        }
        if !live.text.is_empty() {
            words(&live.text, &mut all);
        }
    }
    let mut seen = HashSet::new();
    all.retain(|i| seen.insert(i.id()));
    withheld_until_words(held_after_its_words(all), now)
}

/// `placed`: each held call moved to just after the item it was made after, when that item is in
/// the chat; the rest keep their place by time.
pub fn placed<'a>(items: Vec<Item<'a>>, anchors: &HashMap<String, String>) -> Vec<Item<'a>> {
    // An answered call goes where it was answered, by time, not where it was held.
    let anchor = |i: &Item| i.card_key().and_then(|k| anchors.get(k).cloned());
    let present: HashSet<String> = items.iter().map(Item::id).collect();
    let (moving, staying): (Vec<_>, Vec<_>) = items
        .into_iter()
        .partition(|i| anchor(i).is_some_and(|a| present.contains(&a)));
    if moving.is_empty() {
        return staying;
    }
    let mut out = Vec::new();
    for item in staying {
        let mut after = item.id();
        out.push(item);
        // Each held call made after this item, in the order they were made.
        for m in &moving {
            if anchor(m).as_deref() == Some(after.as_str()) {
                after = m.id();
                out.push(m.clone());
            }
        }
    }
    out
}

/// `streamingItems`: the answer streaming now, its words up to each tool call and those being
/// written, each once: words the thread already holds show there. A call KIFF held in it shows
/// where Needs you's list places it.
fn streaming_items(live: &LiveAnswer, recorded: &[ChatMessage]) -> Vec<Item<'static>> {
    let run = live.run.as_deref().unwrap_or("live");
    let session = live.session.clone().unwrap_or_else(|| "live".into());
    let at = DateTime::from_timestamp(live.started, 0).unwrap_or_default();
    let texts = live
        .parts
        .iter()
        .filter_map(|p| match p {
            ReplyPart::Text(t) => Some(t.as_str()),
            ReplyPart::Held { .. } => None,
        })
        .chain(Some(live.text.as_str()).filter(|t| !t.is_empty()));
    texts
        .enumerate()
        .filter(|(_, t)| !already_recorded(t, live.session.as_deref(), live.started, recorded))
        .map(|(n, t)| Item::Streaming {
            id: format!("s|{run}|{n}"),
            text: t.to_string(),
            session: session.clone(),
            at,
        })
        .collect()
}

/// `heldAfterItsWords`: a held call's card moves past the words of the turn right after it, those
/// in that turn's session: the call is held before the taf writes "waiting for your approval".
pub fn held_after_its_words(mut out: Vec<Item<'_>>) -> Vec<Item<'_>> {
    let mut i = 0;
    while i < out.len() {
        if out[i].card_key().is_none() {
            i += 1;
            continue;
        }
        let session = out
            .get(i + 1)
            .and_then(|n| n.taf_words().map(str::to_string));
        let mut j = i;
        while j + 1 < out.len() {
            let next = out[j + 1].taf_words().map(str::to_string);
            if next.is_none() || next != session {
                break;
            }
            out.swap(j, j + 1);
            j += 1;
        }
        i = j + 1;
    }
    out
}

/// `withheldUntilWords`: a call held after the owner's last message waits for the taf's words,
/// at most `HELD_WAITS_FOR_WORDS` seconds after it was held; then it shows, words or not.
pub fn withheld_until_words(items: Vec<Item<'_>>, now: DateTime<Utc>) -> Vec<Item<'_>> {
    let Some(owner) = items
        .iter()
        .rposition(|i| matches!(i, Item::Message(m) if m.from == From::Owner))
    else {
        return items;
    };
    let said = items[owner + 1..].iter().any(|i| match i {
        Item::Message(m) => m.from == From::Taf && m.kind != MessageKind::Kickoff,
        Item::Streaming { .. } => true,
        _ => false,
    });
    if said {
        return items;
    }
    items
        .into_iter()
        .enumerate()
        .filter(|(i, item)| match item {
            Item::Held { at, .. } if *i > owner => {
                (now - *at).num_seconds() >= HELD_WAITS_FOR_WORDS
            }
            _ => true,
        })
        .map(|(_, item)| item)
        .collect()
}

// MARK: What the chat draws.

/// One line of a taf's chat.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// The header where a day starts (`chat_time::day`): Today, Yesterday, or the date.
    Day(String),
    /// A run's first message, its job's instruction, as a small note.
    Kickoff(String),
    /// The owner's words on the right. `menu`: its menu sends it again, puts it in the box, or
    /// copies it. `stamp`: the door it came through. `pending`: on its way, faded.
    Owner {
        text: String,
        answered: Option<String>,
        stamp: Option<String>,
        menu: bool,
        pending: bool,
        /// The files sent with it (`MessageFiles`), each opened full size.
        files: Vec<crate::coach::Attachment>,
        /// When it was sent, small, under it (`chat_time::time`).
        sent: Option<String>,
        /// The same moment, for its photos' own line (`photos::sent`).
        at: chrono::DateTime<chrono::Utc>,
    },
    /// The taf's words full width, with tafs cloud's lines around them: where the run's result
    /// went above, what it counted under, and a connection refused, never folded.
    Taf {
        work: Option<WorkLines>,
        delivered: Option<String>,
        text: String,
        counted: Option<String>,
        refused: Option<Refused>,
        /// How it went back through its door, and whether that failed.
        stamp: Option<(String, bool)>,
        /// tafs cloud's id for it and its chat, when it can be reported (`reportable`).
        report: Option<crate::report::Reported>,
        /// Still being written: shown at an even pace, what it's in the middle of closed
        /// (`SteadyMarkdown`).
        streaming: bool,
        /// From a turn that read a page in Chrome (`ChatMessage::page_turn`): a link in it asks
        /// with the page-turn line.
        page_turn: bool,
        /// When it was sent, small, under it; none while it's still being written.
        sent: Option<String>,
    },
    /// A call's turn (`spoken: true`): the person's words on the right as theirs are, the voice's
    /// full width under its own name (`voice.turn.voice`), never the taf's; each marked as said
    /// in a call (`voice.turn.said_in_call`). It has no menu, no report and no pin: nothing was
    /// typed or sent here.
    Said {
        /// The voice's (`from: voice`), else the person's.
        voice: bool,
        /// The voice's name, `voice.turn.voice`; none on the person's.
        by: Option<String>,
        text: String,
        /// `voice.turn.said_in_call`.
        mark: String,
        /// When it was said, small, under it.
        sent: Option<String>,
    },
    /// A call KIFF holds for the owner: its card, by its key.
    Held(String),
    /// What became of a call, from the Record (`OutcomeLine`), where its card was or when it was
    /// answered.
    Outcome(crate::coach_lines::Outcome),
    /// Someone wrote through a door (`KnockCard`): its card, answered here.
    Knock(crate::doors::Knock),
    /// A setting the taf hands to Coach, with Ask Coach where it's offered.
    AskCoach { text: String, ask: Option<String> },
    /// A run's result card (`ResultCard`): drawn as plain text, replaced in place by its id.
    Result(crate::taf_result::ResultLines),
    /// The loop card ("Still reading"), in tafs cloud's words: its answers while it waits, else
    /// how it was answered. `taken`: answered here, so its answers are off until the thread says.
    Loop {
        id: String,
        title: String,
        text: String,
        options: Vec<crate::coach::Choice>,
        answered: Option<String>,
        taken: bool,
    },
    /// The taf's own question (`AskOwnerCard`): its title and words, one outlined button per
    /// choice while it waits, else how it was answered. With no choices, the question alone: a
    /// message typed in the chat answers it. `taken`: a choice went here, so the choices are off
    /// until the thread says.
    Question {
        id: String,
        title: String,
        text: String,
        options: Vec<crate::coach::Choice>,
        answered: Option<String>,
        taken: bool,
    },
}

/// A message that didn't go through (`UnsentBubble`): the owner's words, dimmed, then why. A send
/// refused for a halt says which, in tafs cloud's words, and why this computer can't resume it in
/// Resume's place: resuming is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsentLines {
    pub id: u64,
    /// It waits for the internet: a dashed edge, `note` and Don't send (`edit`), and no Retry.
    pub waits: bool,
    /// The files it goes with.
    pub files: Vec<crate::attach::Pending>,
    pub words: String,
    /// "Not sent · why", or "{taf} is halted" for an older tafs cloud's halt.
    pub note: String,
    /// Refused for a halt: the hand's mark.
    pub halted: bool,
    /// Under an older tafs cloud's halt: nothing reaches it until it's resumed.
    pub resume_note: Option<String>,
    /// Why this computer can't resume, where Resume would be.
    pub cant: Option<NotReady>,
    pub edit: Option<String>,
    pub retry: Option<String>,
    /// Its menu (`contextMenu`): Copy and Delete.
    pub copy: String,
    pub delete: String,
}

/// The message box's words (`composer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerLines {
    pub placeholder: String,
    pub send: String,
    pub stop: String,
}

/// A taf's chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLines {
    /// The empty chat's words.
    pub empty: Option<String>,
    pub lines: Vec<Line>,
    pub unsent: Vec<UnsentLines>,
    /// The taf is at work, and nothing streams: the dots, and what a screen reader says.
    pub thinking: Option<String>,
    /// What the taf is doing as its answer streams (`LiveWork`), and the line it goes before:
    /// the answer's first words, else under the rest.
    pub live: Option<(crate::coach_lines::LiveWorkLines, Option<usize>)>,
    /// The last run failed part-way: what went through before, or tafs cloud's words for it once the thread is read again, and
    /// Try again where it's safe.
    pub failed: Option<(String, Option<String>)>,
    /// Written to its run, not read yet, and when it will be.
    pub steering: Vec<(String, String)>,
    /// The latest run stopped at a cap: why.
    pub capped: Option<String>,
    /// What tafs cloud holds for this chat, to go once the taf is done, and that it waits.
    pub queued: Option<(String, String)>,
    /// How the latest run ended, when it wrote no answer and a call wasn't sent or its outcome
    /// isn't known: tafs cloud's words as they are, the chat's last line. None beside a failed
    /// line, while the taf is at work, a message sends, or a run is followed live.
    pub ended: Option<String>,
    /// An owner's message's menu: Send again, Edit and send, Copy.
    pub menu: (String, String, String),
    /// The owner's messages among `lines`, by their line: what the pin can hold.
    pub pins: Vec<(usize, crate::pin::Candidate)>,
}

/// What a taf's chat is with: its name, and what this person may do there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Whose<'a> {
    pub name: Option<&'a str>,
    /// May use Coach and manages the taf: its Ask Coach cards offer Ask Coach.
    pub ask_coach: bool,
}

/// The composer's words: while the taf works, what's written goes to its run.
pub fn composer(
    w: &WordBook,
    name: Option<&str>,
    thinking: bool,
) -> Result<ComposerLines, WordsError> {
    let name = match name {
        Some(n) => n.to_string(),
        None => w.line("chat.your_taf")?,
    };
    Ok(ComposerLines {
        placeholder: if thinking {
            w.line("chat.write_next")?
        } else {
            w.get("chat.message_taf", &[("taf", &name)])?
        },
        send: if thinking {
            w.get("chat.send_while_works", &[("taf", &name)])?
        } else {
            w.line("common.send")?
        },
        stop: w.line("chat.stop")?,
    })
}

/// `OutcomeLine` in a taf's chat (`outcomeText`, `outcomeTone`, `outcomeMark`): what became of a
/// call, as the Record says it. Approved "by you" only when KIFF says the reader answered it
/// (`answer.you`); this computer answers none, so there is no line of its own.
pub fn outcome_line(
    w: &WordBook,
    e: &crate::record::Entry,
) -> Result<crate::coach_lines::Outcome, WordsError> {
    use crate::coach_lines::{Mark, Outcome, Tone};
    use crate::record::Kind;
    let title = [("title", e.title.as_str())];
    let text = match e.kind {
        // Why, as the Record says it: a vendor's refusal still counts (kiff/tafs#206 6.13).
        // A send handed to the person reads in KIFF's own line, as the Record says it: never "sent".
        Kind::NotDone | Kind::Handed => w.get(
            "chat.outcome.not_done",
            &[("title", e.title.as_str()), ("detail", e.detail.as_str())],
        )?,
        Kind::Sending => w.get("chat.outcome.sending", &title)?,
        Kind::Unknown => w.get("chat.outcome.unknown", &title)?,
        Kind::Refused => w.get("chat.outcome.refused", &title)?,
        Kind::Approved if e.answer.as_ref().and_then(|a| a.you) == Some(true) => {
            w.get("chat.outcome.approved", &title)?
        }
        Kind::Approved => w.get("chat.outcome.approved_done", &title)?,
        // The Record's own title for anything else, as the iPad's default.
        _ => e.title.clone(),
    };
    Ok(Outcome {
        text,
        tone: match e.kind {
            Kind::Approved => Tone::Ok,
            Kind::NotDone => Tone::No,
            Kind::Sending | Kind::Handed | Kind::Unknown => Tone::Amber,
            _ => Tone::Dim,
        },
        mark: match e.kind {
            Kind::Approved => Mark::Check,
            Kind::Sending | Kind::Handed => Mark::Clock,
            Kind::Unknown => Mark::Question,
            _ => Mark::Cross,
        },
        more: false,
        hint: None,
    })
}

/// What each of a taf's calls moved, by KIFF's key for it (`recordEntry(forCall:)?.amountText`):
/// the first Record line for the key, as the iPad finds it.
pub fn call_amounts(
    w: &WordBook,
    record: &[crate::record::Entry],
) -> Result<HashMap<String, String>, WordsError> {
    let mut out = HashMap::new();
    for e in record {
        let Some(key) = &e.entity_id else { continue };
        if out.contains_key(key) || crate::record::entry_for_call(record, key) != Some(e) {
            continue;
        }
        if let Some(a) = e.amount_text(w)? {
            out.insert(key.clone(), a);
        }
    }
    Ok(out)
}

/// `failedWords`: a run that failed part-way, in tafs cloud's words when it gave some, then what
/// went through before it stopped: each call by its tool's name in words, what it acted on, and
/// what it moved, from the Record (`amounts`, by KIFF's key for the call).
pub fn failed_words(
    w: &WordBook,
    taf: &str,
    done: &[DoneCall],
    amounts: &HashMap<String, String>,
    why: Option<&str>,
) -> Result<String, WordsError> {
    let calls: Vec<String> = done
        .iter()
        .map(|c| {
            let words = crate::held::tool_words(&c.tool);
            let on = match &c.resource {
                Some(r) => format!("{words} on {r}"),
                None => words,
            };
            match c.invocation.as_ref().and_then(|k| amounts.get(k)) {
                Some(a) => format!("{on}, {a}"),
                None => on,
            }
        })
        .collect();
    let list = calls.join("; ");
    match why {
        Some(why) if calls.is_empty() => Ok(why.to_string()),
        Some(why) => w.get(
            "chat.failed.with_words",
            &[("words", why.trim()), ("calls", &list)],
        ),
        None if calls.is_empty() => w.get("work.stopped_part_way_before_finished", &[("taf", taf)]),
        None if calls.len() == 1 => w.get("chat.failed.after", &[("taf", taf), ("calls", &list)]),
        None => w.get(
            "chat.failed.after_several",
            &[("taf", taf), ("calls", &list)],
        ),
    }
}

/// `capWords`: what the chat says when its latest run stopped at a cap, never "…".
pub fn cap_words(w: &WordBook, stop: &str, taf: &str) -> Result<Option<String>, WordsError> {
    let key = match stop {
        "cost_cap" => "chat.cap.cost",
        "turn_cap" => "chat.cap.turns",
        "max_token" => "chat.stopped.out_of_room",
        "refused" => "chat.stopped.declined",
        _ => return Ok(None),
    };
    w.get(key, &[("taf", taf)]).map(Some)
}

/// `DoorStamp`: a door's message by its door and sender; its answer, how it went back.
pub fn door_stamp(
    w: &WordBook,
    m: &crate::coach::DoorMark,
    from_owner: bool,
) -> Result<(String, bool), WordsError> {
    let app = crate::doors::label(&m.app).to_uppercase();
    if from_owner {
        let by = w.get("door.stamp.by", &[("app", &app)])?;
        return Ok((
            match &m.from {
                Some(f) => format!("{by} · {f}"),
                None => by,
            },
            false,
        ));
    }
    Ok(match m.reply.as_deref() {
        Some("sent") => (w.get("door.stamp.sent_back", &[("app", &app)])?, false),
        Some("not_sent") => {
            let not = w.line("door.stamp.not_sent_back")?;
            (
                match &m.why {
                    Some(why) => format!("{not} · {why}"),
                    None => not,
                },
                true,
            )
        }
        _ => (w.get("door.stamp.goes_back", &[("app", &app)])?, false),
    })
}

/// `UnsentBubble.halted`: an older tafs cloud's refusal for a halt, by its words.
pub fn halted_words(why: &str) -> bool {
    let w = why.to_lowercase();
    w.starts_with("halted") || w.contains("is halted")
}

/// What a taf's chat draws, as it holds it now. `held`: its held calls' card keys, each with when
/// it was held.
pub fn lines(
    w: &WordBook,
    c: &TafChat,
    whose: &Whose,
    held: &[(String, DateTime<Utc>)],
    now: DateTime<Utc>,
) -> Result<ChatLines, WordsError> {
    let items = items_of(c, held, now);
    let the_taf = match whose.name {
        Some(n) => n.to_string(),
        None => w.line("chat.the_taf")?,
    };
    let mut out = Vec::new();
    let mut live_at = None;
    let mut pins = Vec::new();
    // A header where a day starts, in the account's zone; a card starts its day as a message does.
    let days: Vec<_> = items
        .iter()
        .map(|item| crate::account_time::day(&item.at()))
        .collect();
    for (i, item) in items.iter().enumerate() {
        // The answer streaming now starts at its first words: its work block goes just before.
        if live_at.is_none() && matches!(item, Item::Streaming { .. }) {
            live_at = Some(out.len());
        }
        if crate::chat_time::starts_day(&days, i) {
            out.push(Line::Day(crate::chat_time::day(w, &item.at(), &now)?));
        }
        if let Item::Message(m) = item {
            if m.from == From::Owner && m.kind != MessageKind::Kickoff {
                pins.push((
                    out.len(),
                    crate::pin::Candidate {
                        id: item.id(),
                        words: m.text.clone(),
                        message: true,
                        unsent: false,
                    },
                ));
            }
        }
        out.push(match item {
            Item::Streaming { text, .. } => Line::Taf {
                work: None,
                delivered: None,
                text: text.clone(),
                counted: None,
                refused: None,
                stamp: None,
                report: None,
                streaming: true,
                page_turn: false,
                sent: None,
            },
            Item::Message(m) => message(w, m, &c.tool_titles)?,
            Item::Held { key, .. } => Line::Held(key.to_string()),
            Item::Outcome(e) => Line::Outcome(outcome_line(w, e)?),
            Item::Knock(k) => Line::Knock((*k).clone()),
            // A done run with neither a result nor an answer has nothing to show.
            Item::Result(r) => match crate::taf_result::lines(w, r)? {
                Some(l) => Line::Result(l),
                None => continue,
            },
            Item::Loop(card) => Line::Loop {
                id: card.id.clone(),
                title: card.title.clone(),
                text: card.text.clone(),
                options: card.options.clone(),
                answered: card.answered.clone(),
                taken: c.loop_taken.contains(&card.id),
            },
            Item::Question(q) => Line::Question {
                id: q.id.clone(),
                title: q.title.clone(),
                text: q.text.clone(),
                options: q.options.clone(),
                answered: q.answered.clone(),
                taken: c.loop_taken.contains(&q.id),
            },
            Item::AskCoach(card) => Line::AskCoach {
                text: card.text.clone(),
                ask: if whose.ask_coach {
                    Some(w.line("coach.ask")?)
                } else {
                    None
                },
            },
        });
    }
    let unsent = c
        .unsent
        .iter()
        .map(|u| unsent(w, u, whose.name))
        .collect::<Result<Vec<_>, _>>()?;
    let thinking = c.thinking();
    let steering = match &c.thread.steering {
        Some(s) if !s.over() => {
            let paused = s.status == "PAUSED";
            let note = match whose.name {
                Some(n) => w.get(
                    if paused {
                        "chat.steer.taf_reads_paused"
                    } else {
                        "chat.steer.taf_reads_next"
                    },
                    &[("taf", n)],
                )?,
                None => w.line(if paused {
                    "chat.steer.it_reads_paused"
                } else {
                    "chat.steer.it_reads_next"
                })?,
            };
            s.untaken
                .iter()
                .map(|m| (m.text.clone(), note.clone()))
                .collect()
        }
        _ => vec![],
    };
    let again = match c.try_again() {
        Some(again) => Some(again.label.map_or_else(|| w.line("chat.retry"), Ok)?),
        None => None,
    };
    Ok(ChatLines {
        empty: if items.is_empty() && c.unsent.is_empty() {
            let name = match whose.name {
                Some(n) => n.to_string(),
                None => w.line("chat.it_lower")?,
            };
            Some(w.get("chat.empty_named", &[("taf", &name)])?)
        } else {
            None
        },
        lines: out,
        unsent,
        thinking: if thinking && c.live.is_none() {
            Some(w.line("chat.answering")?)
        } else {
            None
        },
        live: match &c.live {
            Some(l) => crate::coach_lines::live_work_lines(w, l, |tool| {
                crate::coach_lines::taf_activity_words_titled(w, tool, &c.tool_titles).map(Some)
            })?
            .map(|work| (work, live_at)),
            None => None,
        },
        failed: match (&c.ended, thinking) {
            (Some(Ended::Failed { .. }), false) => Some((
                failed_words(
                    w,
                    &the_taf,
                    &c.went_through,
                    &call_amounts(w, &c.record)?,
                    c.failed_why.as_deref(),
                )?,
                again,
            )),
            (_, false) => c.failed_line().map(|f| (f.words.clone(), again)),
            _ => None,
        },
        steering,
        // Stopped needs no line: the chat is simply ready again. Stopped at its own cap, it says why.
        capped: match (&c.capped, thinking, &c.ended) {
            (_, _, Some(Ended::Failed { .. })) => None,
            _ if c.failed_line().is_some() => None,
            (Some(stop), false, _) => cap_words(w, stop, &the_taf)?,
            _ => None,
        },
        queued: match c.thread.steering.as_ref().and_then(|s| s.held.as_ref()) {
            Some(m) => Some((m.text.clone(), w.line("chat.held")?)),
            None => None,
        },
        ended: match (&c.thread.ended, &c.ended) {
            (_, Some(Ended::Failed { .. })) => None,
            (Some(e), _) if !thinking && !c.sending && c.live.is_none() => Some(e.words.clone()),
            _ => None,
        },
        menu: (
            w.line("chat.send_again")?,
            w.line("chat.edit_and_send")?,
            w.line("common.copy")?,
        ),
        pins,
    })
}

fn message(
    w: &WordBook,
    m: &ChatMessage,
    titles: &HashMap<String, String>,
) -> Result<Line, WordsError> {
    if m.kind == MessageKind::Kickoff {
        return Ok(Line::Kickoff(w.get(
            "chat.run_started_with",
            &[
                ("time", &crate::chat_time::time(w.language(), &m.at)),
                ("text", &m.text),
            ],
        )?));
    }
    let door = m.door.as_ref();
    // When it was sent, small, under it; a run's start keeps its own line.
    let sent = Some(crate::chat_time::time(w.language(), &m.at));
    Ok(match m.from {
        From::OwnerSpoken | From::Voice => Line::Said {
            voice: m.from == From::Voice,
            by: if m.from == From::Voice {
                Some(w.line("voice.turn.voice")?)
            } else {
                None
            },
            text: m.text.clone(),
            mark: w.line("voice.turn.said_in_call")?,
            sent,
        },
        From::Owner => Line::Owner {
            text: m.text.clone(),
            answered: if door.is_none() && m.answers.is_some() {
                Some(w.line("chat.answered_card_above")?)
            } else {
                None
            },
            stamp: door
                .map(|d| door_stamp(w, d, true).map(|s| s.0))
                .transpose()?,
            menu: door.is_none(),
            pending: m.session == PENDING,
            files: m.attachments.clone(),
            sent,
            at: m.at,
        },
        From::Taf => Line::Taf {
            // What it did before writing it, folded.
            work: m
                .work
                .as_ref()
                .map(|work| crate::coach_lines::taf_work_lines_titled(w, work, titles))
                .transpose()?,
            delivered: m.delivered.clone(),
            text: m.text.clone(),
            counted: m.counted.clone(),
            refused: m.refused_lines().cloned(),
            stamp: door.map(|d| door_stamp(w, d, false)).transpose()?,
            report: crate::report::reportable(m),
            streaming: false,
            page_turn: m.page_turn,
            sent,
        },
    })
}

fn unsent(w: &WordBook, u: &Unsent, name: Option<&str>) -> Result<UnsentLines, WordsError> {
    let not_sent = format!("{} · {}", w.line("setup.not_sent")?, u.why);
    let cant = || -> Result<Option<NotReady>, WordsError> {
        Ok(
            match approval::gate(w, Mode::Kiff, approval::THIS_COMPUTER)? {
                Gate::NotReady(n) => Some(n),
                Gate::Button => None,
            },
        )
    };
    // Refused for a halt, as tafs cloud says, in its words: Retry sends it once it's resumed,
    // on the phone.
    if matches!(u.halted.as_deref(), Some("account") | Some("taf")) {
        return Ok(UnsentLines {
            id: u.id,
            waits: false,
            files: u.files.clone(),
            words: u.text.clone(),
            note: not_sent,
            halted: true,
            resume_note: None,
            cant: cant()?,
            edit: None,
            retry: Some(w.line("chat.retry")?),
            copy: w.line("common.copy")?,
            delete: w.line("chat.delete")?,
        });
    }
    // An older tafs cloud's halt, by its words: that it's halted, and nothing reaches it.
    if let (Some(n), true) = (name, halted_words(&u.why)) {
        return Ok(UnsentLines {
            id: u.id,
            waits: false,
            files: u.files.clone(),
            words: u.text.clone(),
            note: w.get("coach.taf_halted", &[("taf", n)])?,
            halted: true,
            resume_note: Some(w.line("coach.nothing_reaches_until_you_resume")?),
            cant: cant()?,
            edit: None,
            retry: None,
            copy: w.line("common.copy")?,
            delete: w.line("chat.delete")?,
        });
    }
    let waits = u.waits != crate::coach_send::Waits::No;
    Ok(UnsentLines {
        id: u.id,
        waits,
        files: u.files.clone(),
        words: u.text.clone(),
        note: if waits {
            w.line("chat.queued.waiting")?
        } else {
            not_sent
        },
        halted: false,
        resume_note: None,
        cant: None,
        edit: Some(w.line(if waits {
            "chat.queued.dont_send"
        } else {
            "setup.edit"
        })?),
        retry: (!waits).then(|| w.line("chat.retry")).transpose()?,
        copy: w.line("common.copy")?,
        delete: w.line("chat.delete")?,
    })
}

/// What a refused send does (`deliverChatOnce`'s and `submitChat`'s catches).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendRefused {
    /// For want of the AI-data consent: its screen, and the words back in the box.
    Consent,
    /// The tafs wait for credits, or more than tafs cloud holds: its words above the box, the
    /// owner's back in it.
    Box(String),
    /// Kept in the thread as not sent, with why; `busy` for too many too fast.
    NotSent {
        why: String,
        halted: Option<String>,
        busy: bool,
    },
}

/// How a refusal of a message, or of words written to the run, is shown. `steer`: a `held_full`
/// refusal says tafs cloud's error as it is and keeps the words in the box.
pub fn refused(
    w: &WordBook,
    r: &Refusal,
    taf: &str,
    steer: bool,
) -> Result<SendRefused, WordsError> {
    if steer && r.code.as_deref() == Some("held_full") {
        return Ok(SendRefused::Box(match &r.error {
            Some(e) => e.clone(),
            None => r.words(w)?,
        }));
    }
    if r.status == 429 && r.words.is_none() {
        return Ok(SendRefused::NotSent {
            why: w.get("chat.too_many", &[("taf", taf)])?,
            halted: None,
            busy: true,
        });
    }
    if r.wants_consent() {
        return Ok(SendRefused::Consent);
    }
    if let Some(words) = r.waits_for_credits(w)? {
        return Ok(SendRefused::Box(words));
    }
    Ok(SendRefused::NotSent {
        why: r.words(w)?,
        halted: r.halted.clone(),
        busy: false,
    })
}

/// The person's words that Coach hands a taf, in its box ahead of what they'd typed there, and
/// never twice: a box that already starts with them stays as it is.
pub fn brought(words: &str, draft: &str) -> String {
    let words = words.trim();
    if words.is_empty() || draft.starts_with(words) {
        return draft.to_string();
    }
    if draft.trim().is_empty() {
        return words.to_string();
    }
    format!("{words}\n{draft}")
}

#[cfg(test)]
mod tests;
