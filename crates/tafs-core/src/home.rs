//! Home from tafs cloud (`GET /v1/home`, `TafsCloud.home`), read as the iPad reads it
//! (`TafsCloud.Home`, `HomeTaf`), and each taf as the screen shows it (`KIFFMapping.taf`).
//!
//! As strict as the iPad's decoder: a field it requires and an answer lacks fails the read, and
//! the screen stays as it was. The parts the iPad reads leniently (a taf's health, its work line,
//! its last change, Home's headline) never fail it.

use std::collections::BTreeMap;

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::card::{CallsTotal, Card, MoneyTotal, Window};
use crate::money::Money;
use crate::overview::{CloudRun, OverviewTaf};
use crate::sidebar::{initial, relevant_now, TafRow, Tone};
use crate::words::{WordBook, WordsError};

/// tafs cloud's API.
pub const TAFS_CLOUD: &str = "https://cloud.tafs.kiff.dev";

/// Home's `reconnects`, each read on its own, as its `sign_ins`.
fn reconnects<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<crate::sign_in_again::SignInAgain>, D::Error> {
    Ok(crate::sign_in_again::read_list(&Value::deserialize(d)?))
}

/// Home's `sign_ins`, each read on its own: any shape, and one that doesn't read is left out,
/// never Home.
fn sign_ins<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<crate::sign_in_needs::SignInNeed>, D::Error> {
    Ok(crate::sign_in_needs::read_list(&Value::deserialize(d)?))
}

/// Home's `your_turns`, each read on its own: any shape, and one that doesn't read is left out,
/// never Home.
fn your_turns<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<crate::hands::YourTurn>, D::Error> {
    Ok(crate::hands::your_turns_list(&Value::deserialize(d)?))
}

/// Home's `held_sends`, each read on its own: any shape, and one that doesn't read is left out,
/// never Home.
fn held_sends<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<crate::hands::HeldSend>, D::Error> {
    Ok(crate::hands::held_sends_list(&Value::deserialize(d)?))
}

/// Home's `refusals`, each read on its own: any shape, and one that doesn't read is left out,
/// never Home.
fn refusals<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<crate::refusals::Refusal>, D::Error> {
    Ok(crate::refusals::read_list(&Value::deserialize(d)?))
}

/// Home's `replies_waiting`, each read on its own: any shape, and one that doesn't read is left
/// out, never Home.
fn replies_waiting<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<crate::replies_waiting::ReplyWaiting>, D::Error> {
    Ok(crate::replies_waiting::read_list(&Value::deserialize(d)?))
}

/// Home's `ran_out`, each read on its own, as above.
fn ran_out<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<crate::ran_out::RanOut>, D::Error> {
    Ok(crate::ran_out::read_list(&Value::deserialize(d)?))
}

/// A yes or no as sent, and anything else, of whatever shape, as none: one odd value costs only
/// what it says, never the whole Home.
fn flag_or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    Ok(Value::deserialize(d)?.as_bool())
}

/// An ISO time as tafs cloud writes it, with or without fractions of a second; anything else
/// fails the read, as the iPad's date decoding does.
fn time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
    let s: Option<String> = Option::deserialize(d)?;
    match s {
        None => Ok(None),
        Some(s) => DateTime::parse_from_rfc3339(&s)
            .map(|t| Some(t.with_timezone(&Utc)))
            .map_err(serde::de::Error::custom),
    }
}

/// `last_change`: any shape, read as a time only when it's one (`HomeTaf.time`).
fn lenient_time(v: &Value) -> Option<DateTime<Utc>> {
    v.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc))
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Amount {
    pub minor: i64,
    pub unit: Option<String>,
    pub scale: u32,
}

impl Amount {
    /// `KIFFMapping.money`; none when its scale can't be read.
    pub fn money(&self) -> Option<Money> {
        Money::new(self.minor, self.unit.as_deref(), self.scale)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WindowWords {
    pub each: String,
    pub now: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Rule {
    pub action: String,
    pub label: String,
    pub outside: String,
    pub per_action: Option<Amount>,
    pub per_window: Option<Amount>,
    pub count_per_window: Option<i64>,
    pub window: String,
    #[serde(default)]
    pub window_words: Option<WindowWords>,
    #[serde(default)]
    pub extra_room: Option<Amount>,
    #[serde(default)]
    pub base_limit: Option<Amount>,
    #[serde(default, deserialize_with = "time")]
    pub room_window_end: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(bound(deserialize = "V: Deserialize<'de>"))]
pub struct Total<V> {
    pub limit: V,
    pub used: Option<V>,
    /// What's left, as KIFF serves it: the face shows this, never the limit minus the use.
    #[serde(default)]
    pub remaining: Option<V>,
    pub window: String,
    #[serde(default)]
    pub window_words: Option<WindowWords>,
    #[serde(default)]
    pub extra_room: Option<V>,
    #[serde(default)]
    pub base_limit: Option<V>,
    #[serde(default, deserialize_with = "time")]
    pub room_window_end: Option<DateTime<Utc>>,
    /// What of its use is from calls the tool refused, in KIFF's words.
    #[serde(default)]
    pub pending_text: Option<String>,
    /// Why its amount has no currency, in KIFF's words.
    #[serde(default)]
    pub unit_words: Option<String>,
}

/// One KIFF Card on its own (`CardView`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CardView {
    pub id: String,
    pub title: String,
    pub environment: String,
    pub live: bool,
    pub active: bool,
    #[serde(deserialize_with = "time")]
    pub expires: Option<DateTime<Utc>>,
    pub rules: Vec<Rule>,
    pub total: Option<Total<Amount>>,
    pub calls: Option<Total<i64>>,
    /// How this is counted, each tool's lines as the owner approved them; none from KIFF.
    #[serde(default)]
    pub counted: Option<Vec<CountedTool>>,
    /// Its totals for each item apart, in tafs cloud's words.
    #[serde(default)]
    pub each_item: Option<Vec<String>>,
    /// Its lines in KIFF's own words, as its owner signed them; for a view of several Cards, those Cards' ids and each one's
    /// lines. As they came, since one of another shape is a Card with no lines and never a Home that isn't read (`signed_lines`).
    #[serde(default)]
    pub lines: Option<Value>,
    #[serde(default)]
    pub ids: Option<Value>,
    #[serde(default)]
    pub cards: Option<Value>,
}

/// A Card's lines in KIFF's own words, as its owner signed them and as its page draws them (`signedLines`): one block for each Card
/// that stands in it, never merged. For several, only when every one of them has its own, or a Card's limits would be left out
/// with nothing said. A list in which one entry isn't text is none. Empty where there's nothing of KIFF's to draw.
pub fn signed_lines(c: &CardView) -> Vec<Vec<String>> {
    let texts = |v: Option<&Value>| -> Vec<String> {
        let all = v.and_then(Value::as_array);
        let texts = all.and_then(|a| a.iter().map(Value::as_str).collect::<Option<Vec<_>>>());
        texts
            .unwrap_or_default()
            .into_iter()
            .map(String::from)
            .collect()
    };
    let keep = |v: Option<&Value>| -> Vec<String> {
        let lines = texts(v).into_iter().map(|l| crate::held::visible(&l));
        lines.filter(|l| !l.trim().is_empty()).collect()
    };
    if c.ids.is_none() && c.cards.is_none() {
        return Some(keep(c.lines.as_ref()))
            .filter(|l| !l.is_empty())
            .into_iter()
            .collect();
    }
    let ids = texts(c.ids.as_ref());
    let each = c.cards.as_ref().and_then(Value::as_array);
    let blocks: Vec<Vec<String>> = ids
        .iter()
        .map(|id| {
            let mut mine = each.into_iter().flatten().rev();
            let mine = mine.find(|k| k.get("id").and_then(Value::as_str) == Some(id));
            keep(mine.and_then(|k| k.get("lines")))
        })
        .collect();
    if blocks.iter().any(Vec::is_empty) {
        return vec![];
    }
    blocks
}

/// One tool of a Card, and how KIFF counts it (`Counted`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CountedTool {
    pub tool: String,
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CardSummary {
    pub ids: Vec<String>,
    pub active: bool,
    #[serde(deserialize_with = "time")]
    pub expires: Option<DateTime<Utc>>,
    pub tools: Vec<String>,
    pub rules: Vec<Rule>,
    pub used: BTreeMap<String, Amount>,
    pub usage_unknown: Vec<String>,
    #[serde(default)]
    pub cards: Option<Vec<CardView>>,
    /// tafs cloud's `card.issued`: whether KIFF lists any Card for the taf at all, revoked or
    /// ended included. `false` is a taf that never had one, which draws no Card and is never
    /// revoked; left out (an older tafs cloud), it's `true`, as before.
    #[serde(default = "issued")]
    pub issued: bool,
}

fn issued() -> bool {
    true
}

/// A taf's health (`Health`): never fails the read it's on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Health {
    pub level: String,
    pub lines: Vec<String>,
    /// The fixes tafs cloud decides for its lines (`Health.Fix`).
    pub fixes: Vec<Fix>,
}

/// A way to fix what one line says (`Health.Fix`): Coach opened with `say` in its box
/// (`coach`), or Plan & usage (`credits`). `line` is the line's index; -1 when it isn't one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fix {
    pub line: i64,
    pub kind: String,
    pub words: String,
    pub say: Option<String>,
}

impl Fix {
    fn read(v: &Value) -> Option<Fix> {
        let o = v.as_object()?;
        Some(Fix {
            line: o.get("line").and_then(Value::as_i64).unwrap_or(-1),
            kind: o
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            words: o
                .get("words")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            say: o.get("say").and_then(Value::as_str).map(str::to_string),
        })
    }
}

impl Health {
    /// The fix kinds the app can act on (`knownKinds`).
    pub const KNOWN_KINDS: [&'static str; 2] = ["coach", "credits"];

    /// The fixes for one line, of the kinds the app can act on, in tafs cloud's order
    /// (`fixes(for:)`).
    pub fn fixes_for(&self, line: usize) -> Vec<&Fix> {
        self.fixes
            .iter()
            .filter(|f| {
                f.line == line as i64
                    && Self::KNOWN_KINDS.contains(&f.kind.as_str())
                    && !f.words.is_empty()
                    && (f.kind != "coach" || !f.say.as_deref().unwrap_or("").is_empty())
            })
            .collect()
    }

    /// Whether a work's line is this health's first reason (`repeats(workLine:)`), so the page
    /// says it once.
    pub fn repeats(&self, work_line: &str) -> bool {
        let line = work_line.trim();
        match self.lines.first() {
            Some(first) if self.needs_attention() && !line.is_empty() => first.starts_with(line),
            _ => false,
        }
    }

    pub fn read(v: &Value) -> Option<Health> {
        if v.is_null() {
            return None;
        }
        let Some(o) = v.as_object() else {
            return Some(Health {
                level: "healthy".into(),
                ..Default::default()
            });
        };
        let level = o
            .get("level")
            .and_then(Value::as_str)
            .unwrap_or("healthy")
            .to_string();
        let lines = o
            .get("lines")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter(|l| !l.trim().is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let fixes = o
            .get("fixes")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Fix::read).collect())
            .unwrap_or_default();
        Some(Health {
            level,
            lines,
            fixes,
        })
    }

    /// Something to show: a level other than healthy, with a line to say why.
    pub fn needs_attention(&self) -> bool {
        self.level != "healthy" && !self.lines.is_empty()
    }

    pub fn failing(&self) -> bool {
        self.level == "failing"
    }
}

/// Where its work stands (`TafWork.Summary`): never fails the read it's on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub status: String,
    pub line: String,
    pub attention: bool,
}

impl Work {
    pub(crate) fn read(v: &Value) -> Option<Work> {
        if v.is_null() {
            return None;
        }
        let Some(o) = v.as_object() else {
            return Some(Work {
                status: String::new(),
                line: String::new(),
                attention: false,
            });
        };
        Some(Work {
            status: o
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("idle")
                .to_string(),
            line: o
                .get("line")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            attention: o.get("attention").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// A taf as tafs cloud lists it (`HomeTaf`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct HomeTaf {
    /// tafs cloud's id; none for an agent tafs doesn't run.
    pub id: Option<String>,
    pub name: String,
    pub job: Option<String>,
    #[serde(default)]
    pub unscheduled: Option<bool>,
    #[serde(default)]
    pub job_summary: Option<String>,
    pub kiff_agent: String,
    pub status: Option<String>,
    #[serde(deserialize_with = "time")]
    pub next_run: Option<DateTime<Utc>>,
    #[serde(deserialize_with = "time")]
    pub last_run: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_change: Value,
    /// Whether it matters now, by tafs cloud's rule (`relevant_now`): the sidebar's lists read
    /// it. None from a tafs cloud that doesn't send it.
    #[serde(default)]
    pub relevant_now: Option<bool>,
    /// Whether this person may ask it in its own chat, by tafs cloud's word (`may_ask`, KIFF's
    /// `use` as a message there is held to). None from a tafs cloud that doesn't send it: then
    /// nothing offers to ask it, since this app works out no rule of its own for it.
    #[serde(default, deserialize_with = "flag_or_none")]
    pub may_ask: Option<bool>,
    pub color: i64,
    /// working, paused, waiting, halted, idle (an agent tafs doesn't run) or stopped.
    pub state: String,
    /// Its calls held for the owner.
    pub waiting: i64,
    pub card: CardSummary,
    #[serde(default)]
    pub health: Value,
    #[serde(default)]
    pub work: Value,
    #[serde(default)]
    pub next_run_words: Option<String>,
    /// The zone its times are in, in tafs cloud's words ("Times in UTC"), and, when its schedule
    /// runs in another, that (`timeZoneWords`, `scheduleTimeZoneWords`).
    #[serde(default)]
    pub time_zone_words: Option<String>,
    #[serde(default)]
    pub schedule_time_zone_words: Option<String>,
    #[serde(default)]
    pub finish: Value,
    /// Its doors, for its avatar's rim and Needs you's waiting replies; absent when it has none.
    #[serde(default)]
    pub doors: Option<Vec<DoorLight>>,
    /// The rim round its avatar while a door is open (`avatar_rim`, `rim::read`); another shape
    /// is none.
    #[serde(default)]
    pub avatar_rim: Value,
    /// Its open trial (`trial`, `OpenTrial`), for whoever manages it; another shape is none.
    #[serde(default)]
    pub trial: Value,
    /// Where tafs cloud delivers its results itself (`door_reply`, `app`, `owner_email`), live.
    #[serde(default)]
    pub results: Option<Vec<Value>>,
    /// Its labels by id (docs/labels.md), only on a taf that has any; another shape is none
    /// (`LabelIDs`).
    #[serde(default)]
    pub labels: Value,
}

impl HomeTaf {
    /// Where Finish setting up opens, for an agent whose setup stopped partway (`finish`).
    pub fn finish_chat(&self) -> Option<FinishChat> {
        FinishChat::read(&self.finish)
    }

    /// Its key in the app: tafs cloud's id, else its KIFF agent's.
    pub fn key(&self) -> String {
        self.id
            .clone()
            .unwrap_or_else(|| format!("agent:{}", self.kiff_agent))
    }
}

impl Home {
    /// The newest reply that waits for its person to send it, by its taf's key (`heldReplyLine`, `heldReplyAside`): the last
    /// door that has one with its line. A knock isn't among them: it waits on nothing of the owner's (docs/doors.md).
    pub fn held_replies(&self) -> std::collections::BTreeMap<String, HeldReply> {
        self.tafs
            .iter()
            .chain(&self.others)
            .filter_map(|t| {
                // One door's own line, case and button: another door's would set aside another reply.
                let (door, line) = t
                    .doors
                    .iter()
                    .flatten()
                    .rev()
                    .find_map(|d| Some((d, d.reply_line.clone().filter(|_| d.replies > 0)?)))?;
                let aside = door.reply_run.clone().zip(door.reply_set_aside.clone());
                Some((
                    t.key(),
                    HeldReply {
                        line,
                        case: door.reply_case.clone(),
                        run: door.reply_run.clone(),
                        // Only where its taf is tafs cloud's, whose id the route takes.
                        aside: aside.filter(|_| t.id.is_some()),
                    },
                ))
            })
            .collect()
    }
}

/// tafs cloud's words for Discard (`SettingUp.Discard`), each trimmed; one the app can draw has a
/// button and its yes (`usable`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiscardWords {
    pub button: String,
    pub title: String,
    pub text: String,
    pub yes: String,
    pub no: String,
}

/// Where Finish setting up opens (`HomeTaf.Finish`): Coach's taf and the chat where the setup
/// stopped, each trimmed; one the app can open has both and its words (`usable`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FinishChat {
    pub taf: String,
    pub session: String,
    pub words: String,
}

impl FinishChat {
    /// Read as `Finish.init(from:)`: anything not an object, or a field missing or not a string,
    /// reads as empty.
    pub fn read(v: &Value) -> Option<FinishChat> {
        let f = v.as_object()?;
        let text = |k: &str| {
            f.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string()
        };
        Some(FinishChat {
            taf: text("taf"),
            session: text("session"),
            words: text("words"),
        })
    }

    /// `usable`: a chat and its words.
    pub fn usable(&self) -> bool {
        !self.taf.is_empty() && !self.session.is_empty() && !self.words.is_empty()
    }

    /// `canFinishSetup`: usable, for someone who may use Coach, signed in, and only in Coach's
    /// own chat (`coach`, Coach's id at tafs cloud, once read).
    pub fn can_finish(&self, kiff: bool, may_use_coach: bool, coach: Option<&str>) -> bool {
        kiff && may_use_coach && self.usable() && coach == Some(self.taf.as_str())
    }
}

/// A taf whose setup stopped partway (`TafsCloud.Home.SettingUp`), read as the iPad's own
/// `init(from:)` reads it: whatever is missing or of the wrong kind reads as empty, so an item never
/// fails Home, and one without a name is skipped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SettingUp {
    pub name: String,
    pub kiff_agent: String,
    pub color: i64,
    /// Finish setting up's words (`finish.words`), when tafs cloud sends a chat to open it in
    /// (`Finish.usable`: its taf, session and words).
    pub finish: Option<String>,
    /// Discard, for the person whose setup it was.
    pub discard: Option<DiscardWords>,
    /// Where Finish setting up opens, as sent (`finish`); none when it isn't an object.
    pub chat: Option<FinishChat>,
}

impl SettingUp {
    fn read(v: &Value) -> SettingUp {
        let text = |o: &Value, k: &str| -> String {
            o.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let chat = v.get("finish").and_then(FinishChat::read);
        let finish = chat
            .as_ref()
            .filter(|f| f.usable())
            .map(|f| f.words.clone());
        let discard = v
            .get("discard")
            .and_then(|d| d.get("words"))
            .filter(|w| w.is_object())
            .map(|w| DiscardWords {
                button: text(w, "button"),
                title: text(w, "title"),
                text: text(w, "text"),
                yes: text(w, "yes"),
                no: text(w, "no"),
            })
            .filter(|d| !d.button.is_empty() && !d.yes.is_empty());
        SettingUp {
            // The name and agent untrimmed, as the iPad keeps them.
            name: v
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            kiff_agent: v
                .get("kiff_agent")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            color: v.get("color").and_then(Value::as_i64).unwrap_or(0),
            finish,
            discard,
            chat,
        }
    }

    /// Its key in the app, by its KIFF agent, else its name (`holderID`).
    pub fn key(&self) -> String {
        if self.kiff_agent.is_empty() {
            format!("setting-up:{}", self.name)
        } else {
            format!("agent:{}", self.kiff_agent)
        }
    }

    /// Its row among the tafs (`tafRow`): its name and colour, no state, and Finish setting up's
    /// words in the amber when tafs cloud sends them.
    pub fn row(&self) -> TafRow {
        TafRow {
            key: self.key(),
            name: self.name.clone(),
            initial: initial(&self.name),
            color_index: self.color,
            now: self.finish.clone().unwrap_or_default(),
            badge: None,
            tone: Tone::Amber,
            rim: None,
            // Among the tafs, it leads with the mascot as they do: Idle, since it doesn't run yet.
            face: crate::mascot_motion::State::Idle,
            trial: None,
        }
    }
}

impl Home {
    /// The tafs being set up (`settingUp`), those with a name; none when Home sends none.
    pub fn setting_up(&self) -> Vec<SettingUp> {
        self.setting_up
            .iter()
            .flatten()
            .map(SettingUp::read)
            .filter(|s| !s.name.is_empty())
            .collect()
    }

    /// `otherAgents`: with `setting_up` sent, `others` only repeats the tafs being set up for older
    /// apps and isn't drawn; without it, every one of them.
    pub fn other_agents(&self) -> &[HomeTaf] {
        if self.setting_up.is_some() {
            &[]
        } else {
            &self.others
        }
    }
}

/// One of a taf's doors (`DoorLight`): lit while open, amber while a knock waits, grey while it
/// rests. What's missing or the wrong kind reads as nothing to show, so a door never stops Home;
/// a door that isn't an object does, as the iPad's keyed decoder does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoorLight {
    pub app: String,
    pub open: bool,
    pub resting: bool,
    pub knocks: i64,
    /// Replies its taf wrote that wait for their person to send them, and the newest one's line, in tafs cloud's words.
    pub replies: i64,
    pub reply_line: Option<String>,
    /// The case that reply is on, where cases are kept.
    pub reply_case: Option<String>,
    /// That reply's run, and the words of the button that sets it aside.
    pub reply_run: Option<String>,
    pub reply_set_aside: Option<String>,
}

/// A reply that waits, as Needs you lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldReply {
    pub line: String,
    pub case: Option<String>,
    /// Its run: how Needs you's order names it (`doors`).
    pub run: Option<String>,
    /// Its run and the button's words, only with both served.
    pub aside: Option<(String, String)>,
}

impl<'de> Deserialize<'de> for DoorLight {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Map::<String, Value>::deserialize(d)?;
        let said = |key: &str| {
            v.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
        };
        Ok(DoorLight {
            replies: v.get("replies").and_then(Value::as_i64).unwrap_or(0),
            reply_line: said("reply_line"),
            reply_case: said("reply_case"),
            reply_run: said("reply_run"),
            reply_set_aside: said("reply_set_aside"),
            app: v
                .get("app")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            open: v.get("open").and_then(Value::as_bool).unwrap_or(false),
            resting: v.get("resting").and_then(Value::as_bool).unwrap_or(false),
            // Swift's `Int`: a whole number only.
            knocks: v.get("knocks").and_then(Value::as_i64).unwrap_or(0),
        })
    }
}

/// tafs cloud's count of what waits, with its words (`NeedsYou`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NeedsYou {
    pub count: i64,
    pub words: String,
}

/// Home (`TafsCloud.Home`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Home {
    pub tafs: Vec<HomeTaf>,
    pub others: Vec<HomeTaf>,
    pub removing: Vec<Value>,
    #[serde(default)]
    pub needs_you: Option<NeedsYou>,
    #[serde(default)]
    pub headline: Value,
    #[serde(default)]
    pub setting_up: Option<Vec<Value>>,
    /// The doors tafs cloud offers here (`doors_offered`); absent when none, and no taf's
    /// knocks are read.
    #[serde(default)]
    pub doors_offered: Option<Vec<String>>,
    /// Card unit requests (`card_unit_exceptions`).
    #[serde(default)]
    pub card_unit_exceptions: Option<Vec<crate::waits::CardUnitException>>,
    /// Steps its tafs handed the person (`your_steps`).
    #[serde(default)]
    pub your_steps: Option<Vec<crate::waits::YourStep>>,
    /// Coach's chats waiting on the person (`coach_waiting`), oldest first.
    #[serde(default)]
    pub coach_waiting: Option<Vec<crate::waits::CoachWaiting>>,
    /// "Set all aside" (`coach_waiting_clear`).
    #[serde(default)]
    pub coach_waiting_clear: Option<crate::waits::CoachWaitingClear>,
    /// Saved sign-ins a taf needs the person for (`sign_ins`), each read on its own: one that
    /// doesn't read is left out, never Home.
    #[serde(default, deserialize_with = "sign_ins")]
    pub sign_ins: Vec<crate::sign_in_needs::SignInNeed>,
    /// Apps that signed a taf out (`reconnects`), one for each taf and app.
    #[serde(default, deserialize_with = "reconnects")]
    pub reconnects: Vec<crate::sign_in_again::SignInAgain>,
    /// tafs cloud's mark that something changed (`changed`), as it stood before this Home was read: compared, and never read.
    #[serde(default)]
    pub changed: Value,
    /// Steps a taf handed the person in planque's hosted browser (`your_turns`), in tafs cloud's order.
    #[serde(default, deserialize_with = "your_turns")]
    pub your_turns: Vec<crate::hands::YourTurn>,
    /// Sends planque's hosted browser held, and those it couldn't show (`held_sends`), in tafs cloud's order.
    #[serde(default, deserialize_with = "held_sends")]
    pub held_sends: Vec<crate::hands::HeldSend>,
    /// A taf's fill and click refused because it's closed on its Card (`refusals`), each read on
    /// its own: one that doesn't read is left out, never Home.
    #[serde(default, deserialize_with = "refusals")]
    pub refusals: Vec<crate::refusals::Refusal>,
    /// Runs of the person's own paused on their taf's question (`replies_waiting`), oldest first,
    /// each read on its own: one that doesn't read is left out, never Home.
    #[serde(default, deserialize_with = "replies_waiting")]
    pub replies_waiting: Vec<crate::replies_waiting::ReplyWaiting>,
    /// Questions nobody answered in time (`ran_out`), of the last week, the last to run out first.
    #[serde(default, deserialize_with = "ran_out")]
    pub ran_out: Vec<crate::ran_out::RanOut>,
    /// They couldn't be read (`ran_out_unread`): never the same as none.
    #[serde(default)]
    pub ran_out_unread: Value,
    /// Needs you's one order (`needs_you_order`), newest first, made at tafs cloud for every app: absent while a part of it is unread.
    #[serde(default)]
    pub needs_you_order: Value,
    /// The account's labels, in the order to show them (docs/labels.md); absent with no labelled
    /// taf, and no chips are drawn. Read leniently (`LabelList`): never fails Home.
    #[serde(default)]
    pub labels: Value,
    /// The words for the labels' first chip (`labels_words.all`).
    #[serde(default)]
    pub labels_words: Value,
}

/// Where the mark alone is asked: each minute while the window is seen, beside Home's own slower looks.
pub const CHANGED: &str = "/v1/home/changed";

/// How often the mark is asked.
pub const CHANGED_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// A mark, from Home's `changed` or from [`CHANGED`]'s answer: a text that says something, else none.
pub fn mark(changed: &Value) -> Option<&str> {
    changed.as_str().filter(|m| !m.trim().is_empty())
}

/// Whether [`CHANGED`]'s answer says that something changed since `held`, the Home that stands here. Never by an answer that couldn't be
/// read, nor for a Home that came with no mark: then its own looks tell.
pub fn moved_since(held: &Home, status: u16, body: &[u8]) -> bool {
    let now: Option<Value> = (status == 200)
        .then(|| serde_json::from_slice(body).ok())
        .flatten();
    let now = now.as_ref().and_then(|v| v.get("changed")).and_then(mark);
    matches!((mark(&held.changed), now), (Some(was), Some(now)) if was != now)
}

impl Home {
    /// Home's answer, read as the iPad reads it; `None` when it can't be, and the screen stays
    /// as it was.
    pub fn read(body: &[u8]) -> Option<Home> {
        serde_json::from_slice(body).ok()
    }

    /// What waits for the person in Home's own lists, each as tafs cloud counts it: all but KIFF's held calls and its calls that
    /// may have happened, which come from KIFF.
    pub fn waits(&self) -> i64 {
        let all = self.card_unit_exceptions.as_ref().map_or(0, Vec::len)
            + self.your_steps.as_ref().map_or(0, Vec::len)
            + self.coach_waiting.as_ref().map_or(0, Vec::len)
            + self.sign_ins.len()
            + self.reconnects.len()
            + self.your_turns.len()
            + self.held_sends.len()
            + self.refusals.len()
            + self.replies_waiting.len();
        all as i64
    }

    /// `homeLabels`: the account's labels, in order; none with no labelled taf.
    pub fn labels(&self) -> Vec<crate::brief::Label> {
        crate::brief::label_list(&self.labels).unwrap_or_default()
    }

    /// `homeLabelsAll`: Home's word for the first chip, when it sent one.
    pub fn labels_all(&self) -> Option<String> {
        crate::brief::labels_all(&self.labels_words)
    }

    /// `headlineWords`: tafs cloud's words for Home's line; none when it sent none the app can draw.
    pub fn headline_words(&self) -> Option<String> {
        let w = self.headline.get("words")?.as_str()?.trim();
        (!w.is_empty()).then(|| w.to_string())
    }
}

/// A taf as the screen shows it (`KIFFMapping.taf`'s `Taf`, the parts drawn so far).
#[derive(Debug, Clone, PartialEq)]
pub struct Taf {
    pub key: String,
    /// Its holder in KIFF (`kiff_agent`): what KIFF's held calls name.
    pub agent: String,
    pub name: String,
    pub color_index: i64,
    /// What it's doing, in the app's words or tafs cloud's (`taf.now`).
    pub now: String,
    /// What went wrong last, before its next run (`healthNow`), and whether it's failing.
    pub health_now: Option<String>,
    pub failing: bool,
    /// The Card in front (`shownCards.first`).
    pub card: Option<Card>,
    pub last_run: Option<DateTime<Utc>>,
    pub last_change: Option<DateTime<Utc>>,
    /// tafs cloud's `relevant_now`, when it sent it.
    pub relevant_now: Option<bool>,
    /// tafs cloud runs it.
    pub cloud: bool,
    /// Its state (`TafState`), and whether tafs cloud flags what went wrong (`attention`).
    pub state: crate::taf_page::TafState,
    pub attention: bool,
    /// The Card in front's title, environment, whether it's live and active; how many Cards; and
    /// whether the taf's Card is revoked.
    pub card_title: String,
    pub card_environment: String,
    pub card_live: bool,
    pub card_active: bool,
    pub card_count: usize,
    pub revoked: bool,
    /// Its Cards' ids at KIFF (`kiffCardIDs`), which Revoke revokes.
    pub card_ids: Vec<String>,
    /// A door with a knock waiting (`doors.contains { $0.knocks > 0 }`), for `relevantNow`.
    pub knocked: bool,
    /// Its labels by id (`CloudTaf.labels`).
    pub labels: Vec<String>,
    /// The rim round its avatar while a door is open (`DoorRim`).
    pub rim: Option<crate::rim::Rim>,
    /// Its open trial, as Home sends it (`setTrial`): its own row under the taf.
    pub trial: Option<crate::versions::OpenTrial>,
}

fn window(w: &WordBook, raw: &str, words: Option<&WindowWords>) -> Result<Window, WordsError> {
    Window::new(
        w,
        raw,
        words.map(|x| x.each.as_str()),
        words.map(|x| x.now.as_str()),
    )
}

/// `KIFFMapping.taf`: its state in the app's words, its Card's lines and use as tafs cloud read
/// them from KIFF. Nothing is worked out here.
pub fn taf(w: &WordBook, h: &HomeTaf) -> Result<Taf, WordsError> {
    let now = match h.state.as_str() {
        "waiting" => w.line("taf.now.waiting_on_you")?,
        "paused" => w.line("taf.state.paused")?,
        "halted" => w.line("taf.now.halted")?,
        "working" if h.unscheduled == Some(true) => w.line("taf.now.works_from_chat")?,
        // tafs cloud's words when it sent them ("Next run Mon 08:00"): the app's own only from a
        // tafs cloud that sends none.
        "working" => match (&h.next_run_words, &h.next_run) {
            (Some(words), _) => words.clone(),
            (None, Some(t)) => w.get(
                "taf.now.next_run",
                &[("time", &crate::account_time::short_time(w.language(), t))],
            )?,
            (None, None) => w.line("taf.now.running")?,
        },
        "idle" => w.line("taf.now.acting_under_kiff")?,
        _ => w.line("taf.now.card_not_active")?,
    };
    let health = Health::read(&h.health);
    let work = Work::read(&h.work);
    // What went wrong last: tafs cloud flags it, and an idle taf that isn't healthy says it too.
    // Only on a working or idle taf: a waiting, paused, halted or stopped one keeps its own words
    // wherever it's drawn, the sidebar's row included.
    let gives_way = matches!(h.state.as_str(), "working" | "idle");
    let health_now = work.as_ref().filter(|_| gives_way).and_then(|work| {
        let says = work.attention
            || (work.status == "idle" && health.as_ref().is_some_and(Health::needs_attention));
        (says && !work.line.trim().is_empty()).then(|| work.line.clone())
    });
    // Its setup stopped partway: tafs cloud's words in place of what it's doing.
    let finish_words = h.finish.as_object().and_then(|f| {
        let text = |k: &str| {
            f.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
        };
        (!text("taf").is_empty() && !text("session").is_empty() && !text("words").is_empty())
            .then(|| text("words").to_string())
    });
    // The Card in front: KIFF's first, else the one merged from the taf's lines, named after it.
    let front = h.card.cards.as_ref().and_then(|c| c.first());
    Ok(Taf {
        key: h.key(),
        agent: h.kiff_agent.clone(),
        name: h.name.clone(),
        color_index: h.color,
        now: finish_words.unwrap_or(now),
        health_now,
        failing: health.as_ref().is_some_and(Health::failing),
        card: shown_card(w, &h.card)?,
        last_run: h.last_run,
        last_change: lenient_time(&h.last_change),
        relevant_now: h.relevant_now,
        knocked: h.doors.iter().flatten().any(|d| d.knocks > 0),
        rim: crate::rim::read(&h.avatar_rim),
        trial: serde_json::from_value(h.trial.clone()).ok(),
        cloud: h.id.is_some(),
        state: crate::taf_page::TafState::from_cloud(&h.state, h.unscheduled == Some(true)),
        attention: Work::read(&h.work).is_some_and(|w| w.attention && !w.line.trim().is_empty()),
        card_title: front
            .map(|c| c.title.clone())
            .unwrap_or_else(|| h.name.clone()),
        card_environment: front.map(|c| c.environment.clone()).unwrap_or_default(),
        card_live: front.is_none_or(|c| c.live),
        card_active: front.map_or(h.card.active, |c| c.active),
        card_count: h
            .card
            .cards
            .as_ref()
            .filter(|c| !c.is_empty())
            .map_or(1, Vec::len),
        // Revoked is an issued Card that isn't active: a taf that never had one isn't.
        revoked: h.card.issued && !h.card.active,
        card_ids: h.card.ids.clone(),
        // Only a tafs cloud taf carries labels (`cloudTaf(for:)?.labels`).
        labels: if h.id.is_some() {
            crate::brief::label_ids(&h.labels)
        } else {
            vec![]
        },
    })
}

/// `shownCards.first`: KIFF's first Card, in tafs cloud's order; else the one merged from the
/// taf's lines (`TafCard.merged`), from an older tafs cloud.
fn shown_card(w: &WordBook, c: &CardSummary) -> Result<Option<Card>, WordsError> {
    if let Some(first) = c.cards.as_ref().and_then(|cards| cards.first()) {
        // A limit whose scale can't be read is no figure; a use that can't be, use unavailable.
        let total = match first
            .total
            .as_ref()
            .and_then(|t| t.limit.money().map(|limit| (t, limit)))
        {
            Some((t, limit)) => {
                let mut m = MoneyTotal::new(
                    limit,
                    t.used.as_ref().and_then(Amount::money),
                    window(w, &t.window, t.window_words.as_ref())?,
                );
                m.remaining = t.remaining.as_ref().and_then(Amount::money);
                m.extra = t.extra_room.as_ref().and_then(Amount::money);
                m.base = t.base_limit.as_ref().and_then(Amount::money);
                m.room_ends = t.room_window_end.map(|t| ends_words(w, t));
                Some(m)
            }
            None => None,
        };
        let calls = match &first.calls {
            Some(t) => Some(CallsTotal {
                limit: t.limit,
                used: t.used,
                remaining: t.remaining,
                window: window(w, &t.window, t.window_words.as_ref())?,
            }),
            None => None,
        };
        return Ok(Some(Card { total, calls }));
    }
    // A taf that never had a Card has none to draw.
    if !c.issued {
        return Ok(None);
    }
    // Merged: the first rule with a money total, else the first with a count.
    if let Some(rule) = c.rules.iter().find(|r| r.per_window.is_some()) {
        let Some(limit) = rule.per_window.as_ref().and_then(Amount::money) else {
            return Ok(Some(Card::default()));
        };
        // The use as tafs cloud read it, else none: never a zero worked out here. Nothing serves
        // what's left on a merged Card, so its face shows the limit and says its use is unavailable.
        let used = match c.used.get(&rule.action) {
            Some(_) if c.usage_unknown.contains(&rule.action) => None,
            Some(a) => a.money(),
            None => None,
        };
        let window = window(w, &rule.window, rule.window_words.as_ref())?;
        return Ok(Some(Card {
            total: Some(MoneyTotal::new(limit, used, window)),
            calls: None,
        }));
    }
    if let Some(rule) = c.rules.iter().find(|r| r.count_per_window.is_some()) {
        // tafs cloud reads no count of calls for a merged Card: its use is unavailable, never a
        // zero worked out here.
        let window = window(w, &rule.window, rule.window_words.as_ref())?;
        return Ok(Some(Card {
            total: None,
            calls: Some(CallsTotal {
                limit: rule.count_per_window.unwrap(),
                used: None,
                remaining: None,
                window,
            }),
        }));
    }
    Ok(Some(Card::default()))
}

/// `endsWords`: the time alone today, else its date with it in the language's words ("Nov 16,
/// 2026, 12:00 AM", "16 nov. 2026, 00:00"), in the account's zone.
pub fn ends_words(w: &WordBook, t: DateTime<Utc>) -> String {
    use crate::account_time::{day, local, short_time};
    if day(&t) == day(&Utc::now()) {
        short_time(w.language(), &t)
    } else {
        crate::locale::date_time(w.language(), local(&t))
    }
}

/// A taf's face on its rows: its state's, except where tafs cloud flags what went wrong
/// (`work.attention`) on a working or idle taf, whose line is then its status with no state of
/// its own (`shows_chip`).
fn face(t: &Taf) -> crate::mascot_motion::State {
    crate::mascot_motion::talk_face(
        crate::taf_page::shows_chip(t.state, t.attention).then_some(t.state),
    )
}

/// The sidebar's row for a taf (`tafRow`): what went wrong in place of what it's doing.
pub fn row(t: &Taf) -> TafRow {
    TafRow {
        key: t.key.clone(),
        name: t.name.clone(),
        initial: initial(&t.name),
        color_index: t.color_index,
        now: t.health_now.clone().unwrap_or_else(|| t.now.clone()),
        badge: None,
        rim: t.rim,
        face: face(t),
        trial: None,
        tone: match (&t.health_now, t.failing) {
            (None, _) => Tone::Dim,
            (Some(_), true) => Tone::No,
            (Some(_), false) => Tone::Amber,
        },
    }
}

/// An open trial's row under its taf (`trialTaf`): "Refunds · v2", the trial's badge (tafs
/// cloud's label, else "Trial"), and "Trying version 2 · ends 29 Nov if unused" (tafs cloud's
/// title where it sent one). None without an open trial.
pub fn trial_row(w: &WordBook, t: &Taf) -> Result<Option<TafRow>, WordsError> {
    let Some(trial) = &t.trial else {
        return Ok(None);
    };
    let n = trial.n.to_string();
    let title = match &trial.title {
        Some(title) if !title.trim().is_empty() => title.clone(),
        _ => w.get("version.trial.trying", &[("n", &n)])?,
    };
    let ends = match trial.ends {
        Some(at) => Some(w.get(
            "version.trial.ends_if_unused",
            &[(
                "date",
                &crate::locale::short_date(w.language(), crate::account_time::day(&at)),
            )],
        )?),
        None => None,
    };
    let badge = match &trial.label {
        Some(l) if !l.trim().is_empty() => l.clone(),
        _ => w.line("version.trial.badge")?,
    };
    let mut r = row(t);
    r.name = w.get("version.trial.chat_name", &[("taf", &t.name), ("n", &n)])?;
    r.now = [Some(title), ends]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    r.badge = Some(badge);
    r.tone = Tone::Dim;
    r.rim = None;
    // A trial's own row rests: the taf's row above it shows the taf's state.
    r.face = crate::mascot_motion::State::Idle;
    r.trial = None;
    Ok(Some(r))
}

/// Whether a taf from Home is listed as relevant now: tafs cloud's `relevant_now` whenever it sent
/// it (the apps never work the rule out themselves); only from a tafs cloud that doesn't, the
/// old rule here (`relevantNow`): a call of its waits, a knock at its doors, or it ran or changed
/// in the last 24 hours.
pub fn relevant(t: &Taf, held: bool, now: DateTime<Local>) -> bool {
    if let Some(flag) = t.relevant_now {
        return flag;
    }
    relevant_now(
        held,
        false,
        t.knocked,
        t.last_run.map(|x| x.with_timezone(&Local)),
        t.last_change.map(|x| x.with_timezone(&Local)),
        now,
    )
}

/// The Overview's line for a taf from Home.
pub fn overview_taf(t: &Taf) -> OverviewTaf {
    OverviewTaf {
        rim: t.rim,
        key: t.key.clone(),
        name: t.name.clone(),
        initial: initial(&t.name),
        color_index: t.color_index,
        // The Overview keeps what it's doing, unless tafs cloud flags what went wrong
        // (`work.attention`) on a working or idle taf: then its line is the taf's status, as in
        // the sidebar. Waiting, paused, halted and stopped keep their own words.
        now: if !crate::taf_page::shows_chip(t.state, t.attention) {
            t.health_now.clone().unwrap_or_else(|| t.now.clone())
        } else {
            t.now.clone()
        },
        card: t
            .card
            .clone()
            .filter(|c| c.total.is_some() || c.calls.is_some()),
        cloud: t.cloud.then_some(CloudRun {
            report: None,
            error: None,
            last_run: t.last_run,
        }),
        used_by: String::new(),
        labels: t.labels.clone(),
        face: face(t),
    }
}

/// A taf's Cards whole (`shownCards`): KIFF's, each on its own, in tafs cloud's order; else the
/// one merged from the taf's lines, named after it.
pub fn full_cards(
    w: &WordBook,
    h: &HomeTaf,
    language: &str,
) -> Result<Vec<crate::cards::FullCard>, WordsError> {
    use crate::cards::{FullCard, Rule as CardRule};
    let rule = |r: &Rule| -> Result<CardRule, WordsError> {
        let mut out = CardRule::new(
            r.label.clone(),
            window(w, &r.window, r.window_words.as_ref())?,
        );
        out.per_action = r.per_action.as_ref().and_then(Amount::money);
        out.per_window = r.per_window.as_ref().and_then(Amount::money);
        out.count_per_window = r.count_per_window;
        out.holds = r.outside != "refuse";
        out.extra_room = r.extra_room.as_ref().and_then(Amount::money);
        out.base_limit = r.base_limit.as_ref().and_then(Amount::money);
        out.room_ends = r.room_window_end.map(|t| ends_words(w, t));
        Ok(out)
    };
    let date =
        |t: Option<DateTime<Utc>>| t.map(|t| long_date(language, crate::account_time::day(&t)));
    if let Some(cards) = h.card.cards.as_ref().filter(|c| !c.is_empty()) {
        return cards
            .iter()
            .map(|c| {
                let one = CardSummary {
                    cards: Some(vec![c.clone()]),
                    ..h.card.clone()
                };
                Ok(FullCard {
                    extra: crate::cards::CardExtra {
                        signed: signed_lines(c),
                        each_item: c
                            .each_item
                            .iter()
                            .flatten()
                            .filter(|l| !l.trim().is_empty())
                            .cloned()
                            .collect(),
                        counted: c
                            .counted
                            .iter()
                            .flatten()
                            .map(|t| crate::cards::Counted {
                                tool: t.tool.clone(),
                                title: t.title.clone(),
                                lines: t.lines.clone(),
                            })
                            .collect(),
                        pending: [
                            c.total.as_ref().and_then(|t| t.pending_text.clone()),
                            c.calls.as_ref().and_then(|t| t.pending_text.clone()),
                        ]
                        .into_iter()
                        .flatten()
                        .collect(),
                        unit_words: c.total.as_ref().and_then(|t| t.unit_words.clone()),
                    },
                    id: c.id.clone(),
                    title: c.title.clone(),
                    environment: c.environment.clone(),
                    live: c.live,
                    active: c.active,
                    expires: date(c.expires),
                    rules: c.rules.iter().map(rule).collect::<Result<_, _>>()?,
                    totals: shown_card(w, &one)?.unwrap_or_default(),
                })
            })
            .collect();
    }
    // A taf that never had a Card (tafs cloud's `issued`) has none to draw.
    if !h.card.issued {
        return Ok(vec![]);
    }
    Ok(vec![FullCard {
        extra: Default::default(),
        id: "merged".into(),
        title: h.name.clone(),
        environment: String::new(),
        live: true,
        active: h.card.active,
        expires: date(h.card.expires),
        rules: h.card.rules.iter().map(rule).collect::<Result<_, _>>()?,
        totals: shown_card(
            w,
            &CardSummary {
                cards: None,
                ..h.card.clone()
            },
        )?
        .unwrap_or_default(),
    }])
}

/// `shown(date: .abbreviated, time: .omitted)` in a shipped language: "Dec 31, 2026".
pub fn long_date(language: &str, day: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let short = crate::record::short_date(language, day);
    match language {
        "en" => format!("{short}, {}", day.year()),
        _ => format!("{short} {}", day.year()),
    }
}

/// What Home's sidebar lists, from what was read (`listedTafs`, `byRecent`, `waitingOnOwner`):
/// each taf's row and whether it's relevant now, in the sidebar's order; the held calls on their
/// tafs; the Overview's tafs in the same order; the tafs shared with this person; other agents.
#[derive(Debug, Clone, PartialEq)]
pub struct Lists {
    pub tafs: Vec<(TafRow, bool)>,
    pub held: Vec<crate::held::HeldCall>,
    pub overview: Vec<OverviewTaf>,
    pub shared: std::collections::BTreeSet<String>,
    pub others: Vec<TafRow>,
}

/// Home's lists. `exceptions`: KIFF's held calls; `grants`: planque's connections as read (none
/// when they couldn't be); `activity`: KIFF's activity; `access`: this person's access by KIFF
/// agent; `chat_latest`: a taf's newest chat message kept here, by its key.
#[allow(clippy::too_many_arguments)]
pub fn lists(
    w: &WordBook,
    h: &Home,
    exceptions: &[crate::held::CardException],
    grants: &[crate::connections::Grant],
    activity: &[crate::record::ActivityCall],
    access: &BTreeMap<String, crate::access::Access>,
    chat_latest: &dyn Fn(&str) -> Option<DateTime<Utc>>,
    at: DateTime<Local>,
) -> Result<Lists, WordsError> {
    let tafs: Vec<Taf> = h.tafs.iter().map(|t| taf(w, t)).collect::<Result<_, _>>()?;
    // Each held call on its taf, by the KIFF agent it's held for.
    let mut held = Vec::new();
    for e in exceptions {
        let key = tafs
            .iter()
            .find(|t| t.agent == e.subject)
            .map(|t| t.key.clone())
            .unwrap_or_else(|| format!("agent:{}", e.subject));
        held.push(crate::held::held(w, e, &key)?);
    }
    // `signedOut`: a connection its vendor signed out, for the taf it was made for.
    let signed_out = |t: &Taf| {
        grants
            .iter()
            .find(|g| g.request.agent == t.agent && g.needs_reconnect())
    };
    // `waitingOnOwner`: a call held for an answer, or a connection to sign in to again.
    let holds = |t: &Taf| held.iter().any(|c| c.taf == t.key);
    let waits = |t: &Taf| holds(t) || signed_out(t).is_some();
    // Its newest call in the Record, by its KIFF agent, or its chat's newest message as kept here
    // (`byRecent`: "the latest message in its chat").
    let latest = |t: &Taf| {
        activity
            .iter()
            .filter(|c| c.actor_id.as_deref() == Some(t.agent.as_str()))
            .map(|c| c.created_at)
            .chain(chat_latest(&t.key))
            .max()
    };
    let ordered = crate::sidebar::by_recent(&tafs, waits, latest);
    let rows = ordered
        .iter()
        .map(|t| {
            let mut r = row(t);
            // Its line says so first, in planque's words, in the amber.
            if let Some(g) = signed_out(t) {
                r.now = crate::connections::signed_out_words(w, g);
                r.tone = Tone::Amber;
            }
            // Its open trial, under it, for whoever manages it: its sheet is reached from the
            // taf's Versions, which only they see.
            if access.get(&t.agent).is_some_and(|a| a.manage) {
                r.trial = trial_row(w, t).ok().flatten().map(Box::new);
            }
            // Relevance is the held calls' and tafs cloud's, as the iPad's `relevantNow`.
            (r, relevant(t, holds(t), at))
        })
        .collect();
    let overview = ordered.iter().map(|t| overview_taf(t)).collect();
    // `sharedWithMe`: KIFF's answer says use without manage; no answer yet is not "shared".
    let shared = tafs
        .iter()
        .filter(|t| access.get(&t.agent).is_some_and(|a| !a.manage))
        .map(|t| t.key.clone())
        .collect();
    // Agents made through KIFF's API, not run by tafs: their Cards, apart (`otherAgents`).
    let others = h
        .other_agents()
        .iter()
        .filter_map(|o| taf(w, o).ok())
        .map(|t| row(&t))
        .collect();
    Ok(Lists {
        tafs: rows,
        held,
        overview,
        shared,
        others,
    })
}

#[cfg(test)]
mod finish_tests {
    use super::*;

    #[test]
    fn a_rooms_end_on_a_later_day_is_in_the_languages_words() {
        let later = Utc::now() + chrono::Duration::days(3);
        let book = |l: &str| WordBook::load(&WordBook::default_root(), l).unwrap();
        let (en, fr) = (
            ends_words(&book("en"), later),
            ends_words(&book("fr"), later),
        );
        let iso = crate::account_time::local(&later)
            .format("%Y-%m-%d")
            .to_string();
        assert!(!en.contains(&iso) && !fr.contains(&iso), "{en} / {fr}");
        assert_ne!(en, fr);
        // Today: the time alone.
        let soon = Utc::now();
        assert_eq!(
            ends_words(&book("en"), soon),
            crate::account_time::short_time("en", &soon)
        );
    }

    #[test]
    fn finish_setting_up_opens_only_coach_s_own_chat() {
        let f = FinishChat::read(&serde_json::json!({
            "taf": " setup-coach ", "session": "chat_1", "words": "Needs you to finish setting up"
        }))
        .unwrap();
        assert_eq!(
            (f.taf.as_str(), f.session.as_str()),
            ("setup-coach", "chat_1")
        );
        assert!(f.usable());
        assert!(f.can_finish(true, true, Some("setup-coach")));
        // Another Coach's chat, Coach not read, the sample, or someone who may not use Coach.
        assert!(!f.can_finish(true, true, Some("other")));
        assert!(!f.can_finish(true, true, None));
        assert!(!f.can_finish(false, true, Some("setup-coach")));
        assert!(!f.can_finish(true, false, Some("setup-coach")));
        // Lenient as the iPad's: a field of another kind reads as empty, and isn't usable.
        let half =
            FinishChat::read(&serde_json::json!({"taf": 3, "session": "chat_1", "words": "w"}))
                .unwrap();
        assert_eq!(half.taf, "");
        assert!(!half.usable());
        assert_eq!(FinishChat::read(&serde_json::json!("chat_1")), None);
        // A setting-up item keeps where it opens, and its words only when usable.
        let s = SettingUp::read(&serde_json::json!({
            "name": "Invoice chaser", "finish": {"taf": "c", "session": "", "words": "Finish"}
        }));
        assert_eq!(s.finish, None);
        assert_eq!(s.chat.map(|c| c.taf), Some("c".to_string()));
    }
}

#[cfg(test)]
mod lists_tests {
    use super::*;

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    fn contract(path: &str) -> Value {
        let v: Value = serde_json::from_slice(
            &std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../").to_string() + path)
                .unwrap(),
        )
        .unwrap();
        v.get("answer").cloned().unwrap_or(v)
    }

    /// The contract's Home with three tafs made from its one: A, B and C, by KIFF agents a, b, c,
    /// none relevant by tafs cloud's word (so the app's own rule decides) and nothing run lately.
    fn home() -> Home {
        let mut h = contract("shared/contracts/home.json");
        let base = h["tafs"][0].clone();
        let one = |id: &str, name: &str, agent: &str| {
            let mut t = base.clone();
            t["id"] = id.into();
            t["name"] = name.into();
            t["kiff_agent"] = agent.into();
            let o = t.as_object_mut().unwrap();
            o.remove("relevant_now");
            o.insert("last_run".into(), Value::Null);
            o.insert("last_change".into(), Value::Null);
            t
        };
        h["tafs"] = serde_json::json!([
            one("t-a", "A", "a"),
            one("t-b", "B", "b"),
            one("t-c", "C", "c")
        ]);
        Home::read(&serde_json::to_vec(&h).unwrap()).unwrap()
    }

    /// KIFF's held calls as the fixture has them, its first held for `agent`: the file's own
    /// text, with its subject and times filled, and only the first call kept.
    fn held_for(agent: &str) -> Vec<crate::held::CardException> {
        let body = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tafs-app/fixtures/held-kiff.json"
        ))
        .unwrap()
        .replacen(
            "\"subject\": \"rae\"",
            &format!("\"subject\": \"{agent}\""),
            1,
        )
        // A template, as tools/screenshots.sh fills it: held a moment ago, lapsing later.
        .replace("__HELD_AT__", "2026-11-23T09:00:00Z")
        .replace("__EXPIRES__", "2099-01-01T00:00:00Z");
        let mut calls = crate::held::read_held(body.as_bytes()).unwrap();
        calls.truncate(1);
        assert_eq!(calls[0].subject, agent);
        calls
    }

    fn signed_out(agent: &str) -> Vec<crate::connections::Grant> {
        crate::connections::Grant::read_list(
            serde_json::json!([{"id": "g1", "status": "needs_reconnect", "text": "t", "digest": "d",
                "status_words": "Signed out by Gmail · sign in again", "events": [],
                "request": {"server": "s", "agent": agent, "tools": [{"tool": "fetch"}]}}])
            .to_string()
            .as_bytes(),
        )
        .unwrap()
    }

    fn names(l: &Lists) -> Vec<&str> {
        l.tafs.iter().map(|(r, _)| r.name.as_str()).collect()
    }

    #[test]
    fn home_lists_a_held_call_or_a_signed_out_connection_first() {
        let w = en();
        let none = |_: &str| None;
        let at = Local::now();
        // Nothing waits: tafs cloud's order.
        let l = lists(&w, &home(), &[], &[], &[], &BTreeMap::new(), &none, at).unwrap();
        assert_eq!(names(&l), ["A", "B", "C"]);
        assert!(l.tafs.iter().all(|(_, relevant)| !relevant));
        // C has a held call, B a connection its vendor signed out: both first, in tafs cloud's
        // order between them.
        let l = lists(
            &w,
            &home(),
            &held_for("c"),
            &signed_out("b"),
            &[],
            &BTreeMap::new(),
            &none,
            at,
        )
        .unwrap();
        assert_eq!(names(&l), ["B", "C", "A"]);
        assert_eq!(
            l.overview
                .iter()
                .map(|o| o.name.as_str())
                .collect::<Vec<_>>(),
            ["B", "C", "A"]
        );
        // B's line says so in planque's words, in the amber.
        let (b, b_relevant) = &l.tafs[0];
        assert_eq!(b.now, "Signed out by Gmail · sign in again");
        assert_eq!(b.tone, Tone::Amber);
        // Relevance stays the held calls': C is, B isn't.
        assert!(!b_relevant);
        assert!(l.tafs[1].1);
        // The held call is on C, by its key.
        assert_eq!(l.held.len(), 1);
        assert_eq!(l.held[0].taf, "t-c");
        // Held for an agent Home doesn't list: kept, by its agent.
        let l = lists(
            &w,
            &home(),
            &held_for("zz"),
            &[],
            &[],
            &BTreeMap::new(),
            &none,
            at,
        )
        .unwrap();
        assert_eq!(l.held[0].taf, "agent:zz");
        assert_eq!(names(&l), ["A", "B", "C"]);
    }

    #[test]
    fn home_lists_the_newest_used_first_and_who_shares() {
        let w = en();
        let at = Local::now();
        // C's chat has its newest message: C first among those that don't wait.
        let latest = |key: &str| (key == "t-c").then(Utc::now);
        let l = lists(&w, &home(), &[], &[], &[], &BTreeMap::new(), &latest, at).unwrap();
        assert_eq!(names(&l), ["C", "A", "B"]);
        // Use without manage is shared; manage isn't; no answer isn't either.
        let mut access = BTreeMap::new();
        access.insert(
            "a".to_string(),
            crate::access::Access {
                use_: true,
                oversee: false,
                manage: false,
                groups: None,
            },
        );
        access.insert(
            "b".to_string(),
            crate::access::Access {
                use_: true,
                oversee: true,
                manage: true,
                groups: None,
            },
        );
        let none = |_: &str| None;
        let l = lists(&w, &home(), &[], &[], &[], &access, &none, at).unwrap();
        assert_eq!(
            l.shared.iter().map(String::as_str).collect::<Vec<_>>(),
            ["t-a"]
        );
    }

    /// Attack: a mark that couldn't be read, or a Home that came without one, taken for a change: Home read whole each minute, on every open
    /// computer. Or a change on the phone that's heard only at Home's own slow look.
    #[test]
    fn only_two_marks_that_differ_say_that_something_changed() {
        let held = |changed: Value| {
            let mut h = home();
            h.changed = changed;
            h
        };
        let at = |held: &Home, status: u16, body: Value| {
            moved_since(held, status, body.to_string().as_bytes())
        };
        let one = held("0000000000000001.none".into());
        assert!(!at(
            &one,
            200,
            serde_json::json!({"changed": "0000000000000001.none"})
        ));
        assert!(at(
            &one,
            200,
            serde_json::json!({"changed": "0000000000000002.none"})
        ));
        assert!(!at(
            &one,
            503,
            serde_json::json!({"error": "x", "code": "changed_unread"})
        ));
        assert!(!at(
            &one,
            503,
            serde_json::json!({"changed": "0000000000000002.none"})
        ));
        for odd in [
            serde_json::json!({}),
            serde_json::json!({"changed": 2}),
            serde_json::json!({"changed": " "}),
            Value::Null,
        ] {
            assert!(!at(&one, 200, odd.clone()), "{odd}");
        }
        assert!(!moved_since(&one, 200, b"not json"));
        // As tafs cloud serves it, from Home to the mark after a change and to the Home read on it.
        let served = contract("shared/contracts/home-changed.json");
        let holds = held(served["home"]["changed"].clone());
        assert!(!at(&holds, 200, served["same"].clone()));
        assert!(at(&holds, 200, served["moved"].clone()));
        assert!(!at(&holds, 503, served["unread"].clone()));
        let next = held(served["next"]["changed"].clone());
        assert!(!at(&next, 200, served["moved"].clone()));
        for none in [Value::Null, 7.into(), "".into()] {
            assert!(!at(
                &held(none),
                200,
                serde_json::json!({"changed": "0000000000000002.none"})
            ));
        }
    }

    /// Home at the pin with `sign_ins`: a run a stopped sign-in holds and a sign-in that needs
    /// the owner soon, each with its words, and the other button its kind calls for.
    #[test]
    fn home_reads_the_sign_ins_tafs_cloud_sends() {
        let answer = contract("shared/contracts/home-sign-ins.json");
        let raw = answer["sign_ins"].as_array().unwrap();
        let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
        assert_eq!(
            home.sign_ins.len(),
            raw.len(),
            "every sign-in at the pin reads"
        );
        let sent = |v: &Value, key: &str| v[key].as_str().map(str::to_string);
        for (need, r) in home.sign_ins.iter().zip(raw) {
            let w = &r["words"];
            assert_eq!(Some(need.kind.clone()), sent(r, "kind"));
            assert_eq!(Some(need.grant.clone()), sent(r, "grant"));
            assert_eq!(Some(need.site.clone()), sent(r, "site"));
            assert_eq!(Some(need.taf_id.clone()), sent(&r["taf"], "id"));
            assert_eq!(Some(need.taf_name.clone()), sent(&r["taf"], "name"));
            assert_eq!(need.words.eyebrow, sent(w, "eyebrow"));
            assert_eq!(Some(need.words.title.clone()), sent(w, "title"));
            assert_eq!(Some(need.words.line.clone()), sent(w, "line"));
            assert_eq!(Some(need.words.sign_in.clone()), sent(w, "sign_in"));
            let other = if need.stopped() { "skip" } else { "later" };
            assert_eq!(Some(need.words.other.clone()), sent(w, other));
            assert_eq!(need.words.why, sent(w, "why"));
            assert_eq!(need.words.why_title, sent(w, "why_title"));
        }
        let (stopped, soon) = (&home.sign_ins[0], &home.sign_ins[1]);
        assert!(stopped.stopped() && !soon.stopped());
        assert_eq!(
            stopped.words.eyebrow.as_deref(),
            Some("Sign-in · stopped working")
        );
        assert_eq!(stopped.words.title, "Your sign-in at shop.example");
        assert_eq!(
            (stopped.words.sign_in.as_str(), stopped.words.other.as_str()),
            ("Sign in again", "Skip this run")
        );
        assert_eq!(soon.words.line, "Needs you by Mon 30 Nov");
        assert_eq!(soon.words.other, "Later");
        assert_eq!(soon.words.why_title.as_deref(), Some("Why?"));
        assert_eq!(
            stopped.put_off_path().as_deref(),
            Some("/v1/tafs/taf-aaaa0000000000000000/held-sign-in/skip")
        );
        assert_eq!(
            soon.put_off_path().as_deref(),
            Some("/v1/needs-you/sign-in/grt_cloud/portal.example/later")
        );
        assert_eq!(home.needs_you.as_ref().map(|n| n.count), Some(2));
    }

    /// tafs cloud leaves its count out when a part of it couldn't be read: the lists beside it are counted here, so the number beside
    /// Needs you doesn't go away as if nothing waited.
    #[test]
    fn what_waits_in_homes_lists_is_counted_when_no_count_comes() {
        let answer = contract("shared/contracts/home-sign-ins.json");
        let mut a = answer.clone();
        let sent = Home::read(&serde_json::to_vec(&a).unwrap()).unwrap();
        assert_eq!(sent.needs_you.as_ref().map(|n| n.count), Some(sent.waits()));
        a.as_object_mut().unwrap().remove("needs_you");
        let home = Home::read(&serde_json::to_vec(&a).unwrap()).unwrap();
        assert!(home.needs_you.is_none());
        assert_eq!(home.waits(), 2);
    }

    /// Attack: a taf's Card page says its rules in the app's words, and leaves out a line that its person signed. The iPad's cases.
    #[test]
    fn a_cards_page_has_kiffs_lines_whole_or_not_at_all() {
        use serde_json::json;
        let view = |more: serde_json::Value| {
            let mut v = json!({"id": "c1", "title": "Mail", "environment": "live", "live": true, "active": true,
                "expires": null, "rules": [], "total": null, "calls": null});
            for (k, x) in more.as_object().unwrap() {
                v[k] = x.clone();
            }
            super::signed_lines(&serde_json::from_value(v).unwrap())
        };
        let none: Vec<Vec<String>> = vec![];
        // One Card: its lines as sent, a blank one left out, and nothing in one that draws another line or turns the text.
        assert_eq!(
            view(json!({"lines": ["Reads: goes ahead", " ", "Sends\u{202e}: asks\nyou"]})),
            [["Reads: goes ahead", "Sends: asks you"]]
        );
        // An older tafs cloud, no lines, and lines that can't be read: the app's words for its rules, and the Card is still read.
        for old in [
            json!({}),
            json!({"lines": []}),
            json!({"lines": ["Reads", 3]}),
            json!({"lines": "Reads"}),
        ] {
            assert_eq!(view(old), none);
        }
        // Several in one: a block for each, in their order.
        let two =
            json!([{"id": "b", "lines": ["B: asks"]}, {"id": "a", "lines": ["A: goes ahead"]}]);
        assert_eq!(
            view(json!({"ids": ["a", "b"], "cards": two})),
            [["A: goes ahead"], ["B: asks"]]
        );
        // One of them has none, or the ids can't be read: none at all, and never the lines on top in the group's place.
        for part in [
            json!({"ids": ["a", "b", "c"], "cards": two, "lines": ["On top"]}),
            json!({"ids": "a", "cards": two, "lines": ["On top"]}),
            json!({"cards": two, "lines": ["On top"]}),
            json!({"ids": ["a"], "cards": [3], "lines": ["On top"]}),
        ] {
            assert_eq!(view(part), none);
        }
    }
}

#[cfg(test)]
mod may_ask_tests {
    use super::*;

    /// The contract's Home with its one taf's `may_ask` set to `said`, or left out for None.
    fn home_with(said: Option<Value>) -> Home {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../shared/contracts/home.json"
        );
        let v: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let mut h = v.get("answer").cloned().unwrap_or(v);
        let t = h["tafs"][0].as_object_mut().unwrap();
        t.remove("may_ask");
        if let Some(said) = said {
            t.insert("may_ask".into(), said);
        }
        Home::read(&serde_json::to_vec(&h).unwrap()).unwrap()
    }

    #[test]
    fn who_may_ask_a_taf_is_tafs_clouds_word_as_it_sent_it() {
        assert_eq!(
            home_with(Some(Value::Bool(true))).tafs[0].may_ask,
            Some(true)
        );
        assert_eq!(
            home_with(Some(Value::Bool(false))).tafs[0].may_ask,
            Some(false)
        );
        // An older tafs cloud says nothing, and nothing is made up for it.
        assert_eq!(home_with(None).tafs[0].may_ask, None);
        // Any other shape is none, and the rest of Home is read as sent.
        for odd in [Value::from("true"), Value::from(1), Value::Null] {
            assert_eq!(home_with(Some(odd)).tafs[0].may_ask, None);
        }
    }
}
