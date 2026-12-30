//! Held calls: KIFF's (`GET /v1/me/card-exceptions?status=held`, `KIFFClient.CardException`),
//! as the iPad shows them (`KIFFMapping.held`, `says`, `toolWords`, `reasonBreach`, `details`, `amount`, `tafWords`, `outcomeText`).

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Local, Utc};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::money::Money;
use crate::words::{WordBook, WordsError};

fn time<'de, D: Deserializer<'de>>(d: D) -> Result<DateTime<Utc>, D::Error> {
    let s = String::deserialize(d)?;
    DateTime::parse_from_rfc3339(&s)
        .map(|t| t.with_timezone(&Utc))
        .map_err(serde::de::Error::custom)
}

fn optional_time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
    match Option::<String>::deserialize(d)? {
        None => Ok(None),
        Some(s) => DateTime::parse_from_rfc3339(&s)
            .map(|t| Some(t.with_timezone(&Utc)))
            .map_err(serde::de::Error::custom),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Breach {
    pub outcome: String,
    pub reason: Option<String>,
    pub limit: Option<i64>,
    pub quantity: Option<String>,
    pub unit: Option<String>,
    pub scale: Option<u32>,
    #[serde(default)]
    pub unit_unavailable: Option<bool>,
    #[serde(default)]
    pub unit_ambiguous: Option<bool>,
    #[serde(default)]
    pub used: Option<i64>,
    #[serde(default)]
    pub draw: Option<i64>,
    #[serde(default)]
    pub window: Option<String>,
    #[serde(default)]
    pub per: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ParameterUnit {
    pub unit: String,
    pub scale: u32,
}

/// One held call as KIFF sends it (`CardException`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CardException {
    pub id: String,
    pub subject: String,
    pub action: String,
    pub entity_id: String,
    pub status: String,
    pub breaches: Vec<Breach>,
    pub parameters: Option<BTreeMap<String, i64>>,
    pub reason: Option<String>,
    pub parameter_units: Option<BTreeMap<String, ParameterUnit>>,
    pub units_unavailable: Option<bool>,
    pub next_steps: Option<Vec<String>>,
    #[serde(deserialize_with = "time")]
    pub created_at: DateTime<Utc>,
    #[serde(deserialize_with = "optional_time")]
    pub expires_at: Option<DateTime<Utc>>,
    pub accounting_version: Option<i64>,
    #[serde(default)]
    pub title: Option<String>,
    /// Each argument as KIFF keeps it, whole: Details writes a list or object in full
    /// (`details`, contracts/held-arguments.json).
    #[serde(default, deserialize_with = "held_arguments")]
    pub arguments: Option<BTreeMap<String, Arg>>,
    #[serde(default)]
    pub proposal_id: Option<String>,
    #[serde(default)]
    pub reason_text: Option<String>,
    #[serde(default)]
    pub can_approve_once: Option<bool>,
    /// Whether this computer may ask the phone to approve it once (`askable`), by KIFF's own
    /// rule for an approve-once ask (kiff/cloud docs/held-call-asks.md): never a purchase, a
    /// sealed fill, an install, a hold past its time or one approving once can't pass. A hold
    /// with no word on it isn't askable: the app keeps no copy of the rule.
    #[serde(default)]
    pub askable: Option<bool>,
    /// Why it isn't (`askable_reason`), when KIFF says.
    #[serde(default)]
    pub askable_reason: Option<String>,
    /// Whether a Card change can lift it (`allowable`), by KIFF's own rule (kiff/cloud
    /// `allowable.go`): what "Allow this from now on" is offered from. A hold with no word on it
    /// isn't: the app keeps no copy of the rule.
    #[serde(default)]
    pub allowable: Option<bool>,
    /// The taf's own words: one that isn't text is left out, never the hold.
    #[serde(default)]
    pub taf_about: Value,
    #[serde(default)]
    pub taf_reason: Value,
    /// A Chrome step's own block (`browser`): a sealed fill (`sealed_fill`) or a fill (`fill`)
    /// needs the phone's release beside its answer (kiff/tafs docs/chrome.md, "never an allowing
    /// answer without its release"), which this computer, with no approval key, can't make.
    #[serde(default)]
    pub browser: Value,
    /// KIFF's held words (`withHeldWords`): its line for the call, the amount and its text, every
    /// argument written out, and whether it could read the arguments. Read only to say whether the
    /// call reads whole (`held_mail::partly_read`).
    #[serde(default)]
    pub summary: Value,
    #[serde(default, rename = "amount")]
    pub held_amount: Value,
    #[serde(default)]
    pub amount_text: Value,
    #[serde(default)]
    pub details: Value,
    #[serde(default)]
    pub arguments_unavailable: Value,
    /// A held mail send's parts (`mail`), drawn as it will leave when it reads whole
    /// (`held_mail::HeldMail::of`).
    #[serde(default)]
    pub mail: Value,
    /// A purchase's own block (`purchase`): answered on the phone alone, over what it drew, so
    /// this computer never asks the phone to approve it once (KIFF refuses that, `not_askable`).
    #[serde(default)]
    pub purchase: Value,
    /// What a held money call moves, as KIFF read it (`moves`, cloud#736): read apart
    /// (`held_moves::of`), never a failed hold; a shape that doesn't read is unread (fails closed).
    #[serde(default)]
    pub moves: Value,
}

impl CardException {
    /// When nobody can answer it any more: KIFF's own time, or ten minutes after it was held, where KIFF sent none.
    pub fn ends_at(&self) -> DateTime<Utc> {
        self.expires_at
            .unwrap_or(self.created_at + Duration::minutes(10))
    }
}

/// KIFF's held calls as read (`heldRead`): those that read, and how many didn't.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeldRead {
    pub calls: Vec<CardException>,
    /// The held calls of a shape this app doesn't read: left out, never the others.
    pub unread: usize,
}

/// `heldRead`: KIFF's answer, `{"exceptions": […]}`, each held call read on its own. One of a
/// shape this app doesn't read is left out and counted, so it never takes the others with it:
/// Needs you never loses every call KIFF holds to one. Every call that reads shows, as before.
/// None only when the body isn't KIFF's list, so it's never taken for "nothing held".
pub fn read_held_each(body: &[u8]) -> Option<HeldRead> {
    // Each call is kept as the bytes KIFF sent, so its `arguments` still read exactly
    // (`held_arguments`): a number past an f64's range never fails one call, nor the list.
    #[derive(Deserialize)]
    struct Response {
        exceptions: Vec<Box<serde_json::value::RawValue>>,
    }
    let r = serde_json::from_slice::<Response>(body).ok()?;
    let mut read = HeldRead::default();
    for e in r.exceptions {
        match serde_json::from_str::<CardException>(e.get()) {
            Ok(call) => read.calls.push(call),
            Err(_) => read.unread += 1,
        }
    }
    Some(read)
}

/// `heldCalls`: the held calls that read ([`read_held_each`]). None when the body isn't KIFF's
/// list.
pub fn read_held(body: &[u8]) -> Option<Vec<CardException>> {
    read_held_each(body).map(|r| r.calls)
}

/// `ArgumentText`.
pub fn argument_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => i.to_string(),
            (None, Some(u), _) => u.to_string(),
            (None, None, Some(f)) => plain(f),
            _ => n.to_string(),
        },
        _ => "…".into(),
    }
}

/// A decimal written out plainly, as sent: "0.000015", never "1.5e-05" (15 significant digits).
fn plain(d: f64) -> String {
    let s = format!("{:.*}", 15, d);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s
    }
}

/// A held call as the screen shows it (`HeldCall`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldCall {
    pub id: String,
    /// The taf it's held for, by its key (KIFF's agent for a call from KIFF).
    pub taf: String,
    pub summary: String,
    pub amount: Option<Money>,
    /// What it's for, in the sample's words; none from KIFF.
    pub context: String,
    /// Why it's held, on one line, as lists draw it.
    pub reason: String,
    /// Why it's held as its card draws it: KIFF's line breaks kept (`as_drawn`), else `reason`.
    pub reason_lines: String,
    /// When it was held (`heldAt`): where its card goes in its taf's chat.
    pub held_at: DateTime<Local>,
    pub expires_at: DateTime<Local>,
    /// KIFF's id: a call from KIFF is answered in KIFF until this computer signs answers.
    pub kiff_id: Option<String>,
    /// The proposal KIFF held: what its activity files the call under.
    pub proposal_id: Option<String>,
    pub approvable_once: bool,
    pub accounting_version: Option<i64>,
    pub next_steps: Vec<String>,
    pub details: Vec<String>,
    pub taf_about: Option<String>,
    pub taf_reason: Option<String>,
    /// It fills a sign-in in the person's Chrome (`browser.sealed_fill` or `browser.fill`): only
    /// the phone answers it, with its release; this computer's key never does.
    pub needs_release: bool,
    /// The KIFF agent it's held for and the action it would take. Empty for a sample's.
    pub agent: String,
    pub action: String,
    /// KIFF says a Card change can lift it, and every field read whole (`allow::allowable`).
    pub allowable: bool,
    /// The taf and version a held `version_install` names, when its arguments read whole
    /// (`KIFFMapping.install`): what an install elsewhere is matched against. Whether it's an
    /// install at all is the action's (`is_install`), never this parse.
    pub install: Option<VersionInstall>,
    /// Something the owner must see before saying yes was sent but can't be read here
    /// (`held_mail::partly_read`): listed with Refuse only (`needs_you.held_unreadable`), never
    /// approved, given extra room or allowed, and with no next step.
    pub partly_read: bool,
    /// A held mail send as it will leave, when KIFF names it whole; none for any other call.
    pub mail: Option<crate::held_mail::HeldMail>,
    /// A purchase (KIFF's `purchase` on the hold): answered on the phone alone, over what it drew.
    pub purchase: bool,
    /// KIFF says the phone may be asked to approve it once (`CardException::askable`).
    pub askable: bool,
    /// What a money call moves, as KIFF read it: its amount is then KIFF's own text, or that KIFF
    /// couldn't read it, never a figure worked out here. None as before.
    pub moves: Option<crate::held_moves::HeldMoves>,
}

impl HeldCall {
    /// A hold of a version to install (`version_install`), whatever its arguments say: approving
    /// it is installing it (kiff/tafs#206), so it's never approved once or given extra room here,
    /// only installed from its card, then answered. Keyed on the action, so arguments that don't
    /// read never make it an ordinary call.
    pub fn is_install(&self) -> bool {
        self.action == INSTALL_ACTION
    }
}

/// KIFF's action for Coach's install of a version.
pub const INSTALL_ACTION: &str = "version_install";

/// The taf (tafs cloud's id) and the version a held `version_install` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionInstall {
    pub taf: String,
    pub n: i64,
}

/// `KIFFMapping.install`: the taf and version of a held `version_install` whose `taf` is text and
/// whose `n` is a whole number above 0, for matching only. Arguments that don't read give none,
/// and the call is still an install (`HeldCall::is_install`).
pub fn install_of(e: &CardException) -> Option<VersionInstall> {
    if e.action != INSTALL_ACTION {
        return None;
    }
    let args = e.arguments.as_ref()?;
    let Some(Arg::Text(taf)) = args.get("taf") else {
        return None;
    };
    let Some(Arg::Number(n)) = args.get("n") else {
        return None;
    };
    let n = n
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| n.parse::<i64>().ok())
        .flatten()
        .filter(|n| *n > 0)?;
    (!taf.is_empty()).then(|| VersionInstall {
        taf: taf.clone(),
        n,
    })
}

/// The arguments KIFF's gateway adds to every call, never listed under Details.
const KIFF_OWN_ARGUMENTS: [&str; 3] = ["kiff_operation_id", "kiff_about", "kiff_reason"];

/// KIFF's words when something of them shows once drawn, else none: blank words, or only
/// direction marks, control characters and characters that draw nothing (`hidden`), are no
/// words, so the hold reads as having no reason and stays Refuse only (the held-shown table's B2
/// rows). A character that draws nothing inside real words is still drawn as sent.
pub fn shown(text: Option<&str>) -> Option<&str> {
    text.filter(|t| {
        one_line(t)
            .chars()
            .any(|c| !c.is_whitespace() && !draws_nothing(c))
    })
}

/// Served words as a rules notice draws them (a row, a rule's heading, KIFF's title), as Android's
/// `shownRow` and the iPhone's `Handling.shown`: on one line (`one_line`), every character that
/// draws nothing out, trimmed; none when nothing is left.
pub fn drawn(text: Option<&str>) -> Option<String> {
    let kept: String = one_line(text?).chars().filter(|c| !hidden(*c)).collect();
    let kept = kept.trim();
    shown(Some(kept)).map(str::to_string)
}

/// Whether served words show something once drawn (`shown`): blank words, or only direction marks,
/// controls and characters that draw nothing, say nothing (the held-shown table's B2 rows).
pub fn has_words(text: &str) -> bool {
    shown(Some(text)).is_some()
}

/// The characters that draw nothing, as the iPhone's `Handling.hidden`: the soft hyphen U+00AD,
/// U+180E, U+200B to U+200D, U+2060 to U+2064, U+FEFF, U+206A to U+206F, and the tags U+E0000 to
/// U+E007F.
fn hidden(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{180E}' | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}' | '\u{206A}'..='\u{206F}' | '\u{E0000}'..='\u{E007F}')
}

/// Whether a character draws nothing as tafs cloud's own check counts it: `hidden`, or one of the
/// others the held-shown table's B2i lists: U+034F, U+0600 to U+0605, U+061C, U+06DD, U+070F,
/// U+0890, U+0891, U+08E2, the Hangul fillers U+115F, U+1160, U+3164 and U+FFA0, U+17B4, U+17B5,
/// U+180B to U+180D, U+180F, the blank braille cell U+2800, the variation selectors U+FE00 to
/// U+FE0F, U+FFF9 to U+FFFB, U+110BD, U+110CD, U+13430 to U+1343F, U+1BCA0 to U+1BCA3 and U+1D173
/// to U+1D17A. Only for whether words show (`shown`): nothing is stripped by it, so inside real
/// words they're drawn as sent and an emoji keeps its selector (B1h), as Android's `drawsNothing`.
fn draws_nothing(c: char) -> bool {
    hidden(c)
        || matches!(
            c,
            '\u{034F}'
                | '\u{0600}'..='\u{0605}'
                | '\u{061C}'
                | '\u{06DD}'
                | '\u{070F}'
                | '\u{0890}'..='\u{0891}'
                | '\u{08E2}'
                | '\u{115F}'..='\u{1160}'
                | '\u{17B4}'..='\u{17B5}'
                | '\u{180B}'..='\u{180D}'
                | '\u{180F}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FFA0}'
                | '\u{FFF9}'..='\u{FFFB}'
                | '\u{110BD}'
                | '\u{110CD}'
                | '\u{13430}'..='\u{1343F}'
                | '\u{1BCA0}'..='\u{1BCA3}'
                | '\u{1D173}'..='\u{1D17A}'
        )
}

/// KIFF's words on one line, as lists draw them (the held-shown table's `reason`): direction
/// marks dropped, every control character and line separator (a line break, U+2028, U+2029) a
/// space, and KIFF's own spaces as sent, none folded or trimmed.
pub fn one_line(text: &str) -> String {
    text.chars()
        .filter(|c| !direction_mark(*c))
        .map(|c| {
            if c.is_control() || line_separator(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// KIFF's words as the card draws them (the held-shown table's `reason_lines`): direction marks
/// dropped, a line feed, a CR LF, a lone CR, U+2028 or U+2029 one line break, any other control
/// character a space, KIFF's own spaces as sent.
pub fn as_drawn(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !direction_mark(*c))
        .map(|c| {
            if line_separator(c) {
                '\n'
            } else if c != '\n' && c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// The Unicode line and paragraph separators, U+2028 and U+2029: a line break as drawn.
fn line_separator(c: char) -> bool {
    matches!(c, '\u{2028}' | '\u{2029}')
}

/// The direction marks and embeddings drawn words never carry: U+200E, U+200F, U+061C,
/// U+202A to U+202E, U+2066 to U+2069.
fn direction_mark(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// `KIFFMapping.held`.
pub fn held(w: &WordBook, e: &CardException, taf: &str) -> Result<HeldCall, WordsError> {
    // Why it's held, in KIFF's own words for people (its `reason_text`, in the reader's language);
    // else what the outcome means, in words. Never KIFF's reason code as sent ("over"), which is
    // for machines. This app words no Card's limit itself, a count's or an amount's.
    // KIFF's words as drawn (tafs's vectors/held-shown.json): on one line for lists, with their
    // breaks on the card; words with nothing left to show once drawn are none.
    let (reason, reason_lines) = match shown(e.reason_text.as_deref()) {
        Some(r) => (one_line(r), as_drawn(r)),
        None => {
            let outcome = outcome_text(w, reason_breach(e).map(|b| b.outcome.as_str()))?;
            (outcome.clone(), outcome)
        }
    };
    let name = says(&e.action, e.title.as_deref());
    let partly_read = noted_partly_read(&e.id, crate::held_mail::partly_read(e));
    // A gateway call is filed under its tool call's id: what it's on is in its arguments.
    let summary = if e.arguments.is_none() {
        format!("{name} {}", e.entity_id)
    } else {
        name
    };
    Ok(HeldCall {
        id: e.id.clone(),
        taf: taf.to_string(),
        summary,
        amount: amount(e),
        context: String::new(),
        reason,
        reason_lines,
        held_at: e.created_at.with_timezone(&Local),
        expires_at: e.ends_at().with_timezone(&Local),
        kiff_id: Some(e.id.clone()),
        proposal_id: e.proposal_id.clone(),
        approvable_once: e.can_approve_once.unwrap_or(true) && !partly_read,
        accounting_version: e.accounting_version,
        next_steps: e.next_steps.clone().unwrap_or_default(),
        details: details(e),
        taf_about: taf_words(e.taf_about.as_str(), 120),
        taf_reason: taf_words(e.taf_reason.as_str(), 280),
        needs_release: noted_release(&e.id, needs_release(&e.browser)),
        agent: e.subject.clone(),
        action: e.action.clone(),
        allowable: e.allowable == Some(true) && !partly_read,
        install: noted_install(&e.id, e.action == INSTALL_ACTION, install_of(e)),
        partly_read,
        mail: crate::held_mail::HeldMail::of(&e.mail),
        purchase: !e.purchase.is_null(),
        askable: e.askable == Some(true),
        moves: crate::held_moves::of(&e.moves),
    })
}

/// The held calls read only in part, by KIFF's id: `signed::Act::answer` refuses to sign any
/// allowing answer for one of them, whatever draws the button. Shared, since a read may run off
/// the main loop.
static PARTLY_READ: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Notes whether the held call `id` was read only in part, and says so back.
fn noted_partly_read(id: &str, partly: bool) -> bool {
    if let Ok(mut set) = PARTLY_READ.lock() {
        if partly {
            set.insert(id.to_string());
        } else {
            set.remove(id);
        }
    }
    partly
}

/// Whether the held call `id` was read only in part. A poisoned record says yes: never signed
/// here on a guess.
pub fn read_in_part(id: &str) -> bool {
    PARTLY_READ.lock().map_or(true, |set| set.contains(id))
}

/// The held calls read as fills in the person's Chrome, by KIFF's id: `signed::Act::answer`
/// refuses to sign Approve once or Extra room for one of them, whatever draws the button. Shared,
/// since a read may run off the main loop.
static RELEASE_NEEDED: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Notes whether the held call `id` needs the phone's release, and says so back.
fn noted_release(id: &str, needs: bool) -> bool {
    if let Ok(mut set) = RELEASE_NEEDED.lock() {
        if needs {
            set.insert(id.to_string());
        } else {
            set.remove(id);
        }
    }
    needs
}

/// Whether the held call `id` was read as a fill in the person's Chrome. A poisoned record says
/// yes: never signed here on a guess.
pub fn release_needed(id: &str) -> bool {
    RELEASE_NEEDED.lock().map_or(true, |set| set.contains(id))
}

/// The held calls read as Coach's installs, by KIFF's id: `signed::Act::answer` refuses to sign
/// Approve once or Extra room for one of them, whatever draws the button.
static INSTALLS: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Notes whether the held call `id` is an install (its action), and gives back what it names.
fn noted_install(
    id: &str,
    is_install: bool,
    install: Option<VersionInstall>,
) -> Option<VersionInstall> {
    if let Ok(mut set) = INSTALLS.lock() {
        if is_install {
            set.insert(id.to_string());
        } else {
            set.remove(id);
        }
    }
    install
}

/// Whether the held call `id` was read as an install of a version (`version_install`), whatever
/// its arguments. A poisoned record says yes: never signed here on a guess.
pub fn install_held(id: &str) -> bool {
    INSTALLS.lock().map_or(true, |set| set.contains(id))
}

/// `heldCoachInstall` (Windows' `CoachInstalls.HeldFor`, Android's tafs#2867): Coach's held install
/// of version `n` of the taf `taf` (tafs cloud's id), if KIFF holds one, so that once that version
/// is live from here it's answered and never waits in Needs you for a version that's live. Matched
/// on KIFF's own record only: an install by its action, whose arguments read as this taf's id and
/// this version, both exactly, never a name; with KIFF's id and the accounting version its answer
/// names; only one KIFF lets be approved once (`can_approve_once`), so the key never signs an
/// answer KIFF would refuse; never one that needs the phone's release. Only Coach's: held for
/// `coach`, Coach's agent in KIFF (`coach::setup_agent`), as the Mac and iPhone answer it; with no
/// Coach agent read, none. Another agent's held install of it stays in Needs you.
pub fn held_install_for<'a>(
    held: &'a [HeldCall],
    coach: &str,
    taf: &str,
    n: i64,
) -> Option<&'a HeldCall> {
    if coach.trim().is_empty() {
        return None;
    }
    held.iter().find(|h| {
        h.agent == coach
            && h.is_install()
            && h.kiff_id.is_some()
            && h.accounting_version.is_some()
            && h.approvable_once
            && !h.needs_release
            && h.install.as_ref().is_some_and(|i| i.taf == taf && i.n == n)
    })
}

/// Whether the held call `id` was surely read as an install: what `ApproveInstalled` is signed
/// for. Unlike [`install_held`], a poisoned record says no, so a guess never signs it either.
pub fn read_as_install(id: &str) -> bool {
    INSTALLS.lock().is_ok_and(|set| set.contains(id))
}

/// A held call's `browser` block asks for a fill in the person's Chrome: a sealed fill (a saved
/// password or username) or a plain one. Either needs the phone's release beside the answer. A
/// block that isn't one this app can read counts too: never allowed here on a guess.
pub fn needs_release(browser: &Value) -> bool {
    match browser {
        Value::Null => false,
        Value::Object(o) => ["sealed_fill", "fill"]
            .iter()
            .any(|k| o.get(*k).is_some_and(|v| !v.is_null())),
        _ => true,
    }
}

/// `name`: its tool's title as KIFF gives it, else the action in words.
pub fn name(action: &str, title: Option<&str>) -> String {
    let t = title.unwrap_or("").trim();
    if t.is_empty() {
        tool_words(action)
    } else {
        t.to_string()
    }
}

/// `says`: a held call's name, with its action in words unless the title names its last word.
pub fn says(action: &str, title: Option<&str>) -> String {
    let name = name(action, title);
    let mut words = tool_words(action);
    let title_words: Vec<String> = name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let lower = words.to_lowercase();
    let mut parts: Vec<&str> = lower.split(' ').filter(|s| !s.is_empty()).collect();
    // A last word of four letters or digits the title doesn't have is the grant's own: never shown.
    if title.is_some_and(|t| !t.is_empty()) && parts.len() > 1 {
        let last = *parts.last().unwrap();
        if last.chars().count() == 4
            && !title_words.iter().any(|t| t == last)
            && last.chars().all(char::is_alphanumeric)
        {
            parts.pop();
            words = parts.join(" ");
        }
    }
    let Some(last) = parts.last() else {
        return name;
    };
    if title_words.iter().any(|t| t == last) {
        name
    } else {
        format!("{name} · {words}")
    }
}

/// Whether `mark` is planque's own for the connection, after a name `own` that the app writes in capitals
/// ("OUTLOOK_QUERY_EMAILS_hz35"): four small letters and digits, a letter among them, and up to two digits more. It says nothing
/// to a person. After a name in small letters nothing tells it from a word ("read_data"), so it stays. As tafs cloud's `toolNamed`.
fn connection_mark(own: &str, mark: &str) -> bool {
    own.chars().any(char::is_uppercase)
        && !own.chars().any(char::is_lowercase)
        && (4..=6).contains(&mark.len())
        && mark
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && mark.chars().any(|c| c.is_ascii_lowercase())
        && mark.chars().skip(4).all(|c| c.is_ascii_digit())
}

/// `toolWords`: past a server's prefix and the grant's own, separators as spaces.
pub fn tool_words(tool: &str) -> String {
    let after = tool.rsplit("__").next().unwrap_or(tool);
    let mut name = after.rsplit('.').next().unwrap_or(after).to_string();
    // A grant's prefix: six or more lower-case letters and digits, with a digit, then "_".
    if let Some(i) = name.find('_') {
        let prefix = &name[..i];
        let is_grant = prefix.len() >= 6
            && prefix
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && prefix.chars().any(|c| c.is_ascii_digit());
        if is_grant && i + 1 < name.len() {
            name = name[i + 1..].to_string();
        }
    }
    if let Some((own, mark)) = name.rsplit_once('_') {
        if connection_mark(own, mark) {
            name = own.to_string();
        }
    }
    let words: Vec<&str> = name.split(['_', '-']).filter(|s| !s.is_empty()).collect();
    if words.is_empty() {
        tool.to_string()
    } else {
        words.join(" ")
    }
}

/// `reasonBreach`: over both a one-call limit and a total, and not approvable once, the total.
pub fn reason_breach(e: &CardException) -> Option<&Breach> {
    if e.can_approve_once == Some(false) {
        if let Some(total) = e
            .breaches
            .iter()
            .find(|b| b.outcome != "per_action_exceeded")
        {
            return Some(total);
        }
    }
    e.breaches.first()
}

/// `details`: what a gateway call is on, as KIFF keeps its arguments: one line an argument, and a list
/// or object written out in full below its name, each item (1, 2, ...) or field on its own line, two
/// spaces deeper each level, keys in code point order at every level (contracts/held-arguments.json).
/// Nothing the call carries is ever folded to "…": a held browser call's `steps` are what the owner
/// signs (red-team, 27 Nov). Every argument KIFF keeps is written but the one parameter the amount
/// line draws above (`amount_key`), and that one only when it's drawn: a percent or a month count KIFF
/// also lists as a parameter is written, or it would show nowhere. Not KIFF's own; an empty string at
/// the top says nothing.
pub fn details(e: &CardException) -> Vec<String> {
    let Some(arguments) = &e.arguments else {
        return vec![];
    };
    // The one argument the amount line stands for: its exact name, else the first in code point
    // order that differs in case alone. Any other spelling of it is written, since one is drawn.
    // And only while it carries exactly the figure drawn above: any other value is what goes to the
    // vendor, so it's written, whatever its name.
    let drawn: Option<&str> = amount(e).and(amount_key(e)).and_then(|key| {
        let figure = e.parameters.as_ref()?.get(key)?.to_string();
        arguments
            .keys()
            .find(|k| k.as_str() == key)
            .or_else(|| {
                arguments
                    .keys()
                    .find(|k| k.to_lowercase() == key.to_lowercase())
            })
            .filter(|k| arguments.get(k.as_str()) == Some(&Arg::Number(figure.clone())))
            .map(String::as_str)
    });
    arguments
        .iter()
        .flat_map(|(key, v)| {
            let k = key.to_lowercase();
            if drawn == Some(key.as_str())
                || KIFF_OWN_ARGUMENTS.contains(&k.as_str())
                || *v == Arg::Text(String::new())
            {
                return vec![];
            }
            argument_lines(&visible(key), v, 0)
        })
        .collect()
}

/// `argumentLines`: `label`'s `value` as lines. A plain value on its label's line; a list's items
/// (1, 2, ...) and an object's fields below it, two spaces deeper each level, keys in code point
/// order (a `BTreeMap` of UTF-8 keys is in code point order). An empty string below the top is
/// written `""`, so a fill with nothing still shows.
pub fn argument_lines(label: &str, v: &Arg, depth: usize) -> Vec<String> {
    let pad = "  ".repeat(depth);
    match v {
        Arg::List(items) if items.is_empty() => vec![format!("{pad}{label}: []")],
        Arg::List(items) => std::iter::once(format!("{pad}{label}:"))
            .chain(
                items
                    .iter()
                    .enumerate()
                    .flat_map(|(i, x)| argument_lines(&(i + 1).to_string(), x, depth + 1)),
            )
            .collect(),
        Arg::Object(fields) if fields.is_empty() => vec![format!("{pad}{label}: {{}}")],
        Arg::Object(fields) => std::iter::once(format!("{pad}{label}:"))
            .chain(
                fields
                    .iter()
                    .flat_map(|(k, x)| argument_lines(&visible(k), x, depth + 1)),
            )
            .collect(),
        Arg::Text(s) if s.is_empty() => vec![format!("{pad}{label}: \"\"")],
        Arg::Text(s) => vec![format!("{pad}{label}: {}", visible(s))],
        Arg::Null => vec![format!("{pad}{label}: null")],
        Arg::Flag(b) => vec![format!("{pad}{label}: {b}")],
        Arg::Number(n) => vec![format!("{pad}{label}: {}", plain_literal(n))],
    }
}

/// A held call's argument as KIFF keeps it, read from its own bytes: a number keeps the text it
/// was sent with (`1E+400` stays `1E+400`, `0.12345678901234567890` keeps every digit), which no
/// `f64`, and not serde_json's own number, does.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Text(String),
    Number(String),
    Flag(bool),
    Null,
    List(Vec<Arg>),
    /// Fields in code point order; a key sent twice keeps the last, which is what runs.
    Object(BTreeMap<String, Arg>),
}

/// How deep a held call's arguments are read, as serde_json's own limit: past it, the call has
/// no arguments to show (`arguments_unavailable`), never a stack overflow.
const ARGUMENTS_DEPTH_MAX: usize = 128;

/// `arguments`, read from the bytes KIFF sent (`RawValue`). Anything but an object, or past
/// [`ARGUMENTS_DEPTH_MAX`], is refused as before.
fn held_arguments<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<BTreeMap<String, Arg>>, D::Error> {
    let Some(raw) = Option::<Box<serde_json::value::RawValue>>::deserialize(d)? else {
        return Ok(None);
    };
    match read_arguments(raw.get()) {
        Some(Arg::Object(fields)) => Ok(Some(fields)),
        _ => Err(serde::de::Error::custom(
            "arguments: not an object of JSON values",
        )),
    }
}

/// One JSON value from `text`, numbers kept as their text.
pub fn read_arguments(text: &str) -> Option<Arg> {
    let mut r = ArgReader { s: text, i: 0 };
    let v = r.value(0)?;
    r.space();
    (r.i == text.len()).then_some(v)
}

struct ArgReader<'a> {
    s: &'a str,
    i: usize,
}

impl ArgReader<'_> {
    fn space(&mut self) {
        while matches!(
            self.s.as_bytes().get(self.i),
            Some(b' ' | b'\t' | b'\n' | b'\r')
        ) {
            self.i += 1;
        }
    }

    fn take(&mut self, b: u8) -> Option<()> {
        self.space();
        (self.s.as_bytes().get(self.i) == Some(&b)).then(|| self.i += 1)
    }

    fn word(&mut self, w: &str, v: Arg) -> Option<Arg> {
        self.s[self.i..].starts_with(w).then(|| {
            self.i += w.len();
            v
        })
    }

    /// A string, unescaped by serde_json from its own bytes.
    fn text(&mut self) -> Option<String> {
        self.space();
        let b = self.s.as_bytes();
        let start = self.i;
        if b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        loop {
            match b.get(self.i)? {
                b'\\' => self.i += 2,
                b'"' => break,
                _ => self.i += 1,
            }
        }
        self.i += 1;
        serde_json::from_str(self.s.get(start..self.i)?).ok()
    }

    fn value(&mut self, depth: usize) -> Option<Arg> {
        if depth > ARGUMENTS_DEPTH_MAX {
            return None;
        }
        self.space();
        match *self.s.as_bytes().get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut fields = BTreeMap::new();
                if self.take(b'}').is_some() {
                    return Some(Arg::Object(fields));
                }
                loop {
                    let k = self.text()?;
                    self.take(b':')?;
                    fields.insert(k, self.value(depth + 1)?);
                    if self.take(b',').is_none() {
                        self.take(b'}')?;
                        return Some(Arg::Object(fields));
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                if self.take(b']').is_some() {
                    return Some(Arg::List(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    if self.take(b',').is_none() {
                        self.take(b']')?;
                        return Some(Arg::List(items));
                    }
                }
            }
            b'"' => self.text().map(Arg::Text),
            b't' => self.word("true", Arg::Flag(true)),
            b'f' => self.word("false", Arg::Flag(false)),
            b'n' => self.word("null", Arg::Null),
            b'-' | b'0'..=b'9' => {
                let start = self.i;
                while matches!(
                    self.s.as_bytes().get(self.i),
                    Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                ) {
                    self.i += 1;
                }
                Some(Arg::Number(self.s[start..self.i].to_string()))
            }
            _ => None,
        }
    }
}

/// The most digits a number is written out with. Past it, the number shows as sent, so an
/// exponent can't make the app write a billion zeros (case 7 of the contract).
const PLAIN_DIGITS_MAX: i128 = 100;

/// A JSON number exactly as sent ([`Arg::Number`] keeps its text), written
/// plainly: no exponent, and no trailing zero after the point ("1.50" is 1.5, "2.0" is 2,
/// "1.5e-05" is 0.000015), and every digit kept, past an f64 or an i64 too. One whose plain form
/// would pass 100 digits (the leading 0 and the zeros after the point counted) is written as sent:
/// `1e99` is written out, `1e100` and `1e-400` stay as they are.
pub fn plain_literal(n: &str) -> String {
    let sent = n;
    let (sign, n) = match n.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", n),
    };
    let (mant, exp) = n.split_once(['e', 'E']).unwrap_or((n, ""));
    let (whole, frac) = mant.split_once('.').unwrap_or((mant, ""));
    let digits = format!("{whole}{frac}");
    let digits = digits.trim_start_matches('0');
    // A zero is one written digit, whatever its exponent ("0e500", and one past i64 too).
    if digits.is_empty() {
        return "0".into();
    }
    let exp = if exp.is_empty() {
        0
    } else {
        match exp.trim_start_matches('+').parse::<i64>() {
            Ok(e) => e,
            Err(_) => return sent.to_string(),
        }
    };
    // The plain form's digit count, worked out before a zero is written.
    let significant = digits.trim_end_matches('0');
    let s = frac.len() as i128 - exp as i128 - (digits.len() - significant.len()) as i128;
    let count = if s <= 0 {
        significant.len() as i128 - s
    } else {
        (significant.len() as i128).max(s + 1)
    };
    if count > PLAIN_DIGITS_MAX {
        return sent.to_string();
    }
    let scale = frac.len() as i64 - exp;
    let text = if scale <= 0 {
        format!("{digits}{}", "0".repeat((-scale) as usize))
    } else {
        let scale = scale as usize;
        let digits = if digits.len() <= scale {
            format!("{}{digits}", "0".repeat(scale - digits.len() + 1))
        } else {
            digits.to_string()
        };
        let (int, dec) = digits.split_at(digits.len() - scale);
        let dec = dec.trim_end_matches('0');
        if dec.is_empty() {
            int.to_string()
        } else {
            format!("{int}.{dec}")
        }
    };
    format!("{sign}{text}")
}

/// `visible`: a line from KIFF or a taf as Details draws it: no direction mark, so nothing can
/// reorder what's beside it, and any other control character (a line break) as a space, so a
/// value can't draw a line of its own.
pub fn visible(text: &str) -> String {
    text.chars()
        .filter(|c| !crate::files::is_direction(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `amount(of:)`: a parameter KIFF declares a unit for, in that unit; else the parameter a
/// breach sums, as a bare number; else none.
/// The one parameter the amount line draws: the first, in code point order, that KIFF declares a
/// unit for, else the one a breach sums; else none. Details leaves out that one alone, and only
/// when the amount line draws it.
pub fn amount_key(e: &CardException) -> Option<&str> {
    let parameters = e.parameters.as_ref().filter(|p| !p.is_empty())?;
    let units: Vec<String> = e
        .parameter_units
        .iter()
        .flatten()
        .map(|(k, _)| k.to_lowercase())
        .collect();
    if let Some(k) = parameters
        .keys()
        .find(|k| units.contains(&k.to_lowercase()))
    {
        return Some(k);
    }
    let summed: Vec<String> = e
        .breaches
        .iter()
        .filter_map(|b| b.quantity.as_deref())
        .filter_map(summed)
        .map(|s| s.to_lowercase())
        .collect();
    parameters
        .keys()
        .find(|k| summed.contains(&k.to_lowercase()))
        .map(String::as_str)
}

pub fn amount(e: &CardException) -> Option<Money> {
    let parameters = e.parameters.as_ref().filter(|p| !p.is_empty())?;
    let units: BTreeMap<String, &ParameterUnit> = e
        .parameter_units
        .iter()
        .flatten()
        .map(|(k, v)| (k.to_lowercase(), v))
        .collect();
    if let Some((key, value)) = parameters
        .iter()
        .find(|(k, _)| units.contains_key(&k.to_lowercase()))
    {
        let unit = units[&key.to_lowercase()];
        // A scale that can't be read: no amount shown, never a wrong one.
        return Money::new(*value, Some(&unit.unit), unit.scale);
    }
    let summed: Vec<String> = e
        .breaches
        .iter()
        .filter_map(|b| b.quantity.as_deref())
        .filter_map(summed)
        .map(|s| s.to_lowercase())
        .collect();
    parameters
        .iter()
        .find(|(k, _)| summed.contains(&k.to_lowercase()))
        .and_then(|(_, v)| Money::new(*v, None, 0))
}

/// `summed`: "sum(amount_cents)" → "amount_cents".
fn summed(quantity: &str) -> Option<String> {
    let lower = quantity.to_lowercase();
    (lower.starts_with("sum(") && quantity.ends_with(')'))
        .then(|| quantity[4..quantity.len() - 1].to_string())
}

/// `outcomeText`.
pub fn outcome_text(w: &WordBook, outcome: Option<&str>) -> Result<String, WordsError> {
    w.line(match outcome {
        Some("per_action_exceeded") => "card.outcome.over_one_action",
        Some("limit_reached") => "card.outcome.over_total",
        Some("resource_not_on_card") => "card.outcome.not_a_resource",
        _ => "card.outcome.outside",
    })
}

/// `tafWords`: one plain line, control characters and line breaks as spaces, runs of space as
/// one, cut to KIFF's cap with "…". None when nothing is left.
pub fn taf_words(text: Option<&str>, max: usize) -> Option<String> {
    let flat: String = text?
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = flat
        .split(' ')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.is_empty() {
        return None;
    }
    if line.chars().count() > max {
        Some(line.chars().take(max - 1).collect::<String>() + "…")
    } else {
        Some(line)
    }
}

/// `left`: "9:37 left", "expired" from the end; minutes and seconds, as the iPad's timer.
pub fn remaining(
    w: &WordBook,
    expires: DateTime<Local>,
    now: DateTime<Local>,
) -> Result<String, WordsError> {
    let seconds = (expires - now).num_seconds();
    if seconds < 1 {
        return w.line("needs_you.expired");
    }
    let time = if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            (seconds % 3600) / 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    };
    w.get("needs_you.left", &[("time", &time)])
}

/// `continueHeld`'s path (kiff/tafs#206): the run that paused on a held call goes on now that
/// it's answered, as the session. None for a taf tafs cloud doesn't hold (KIFF's agent alone,
/// or one still being set up): no run of its waits there.
pub fn continue_path(taf: &str, exception: &str) -> Option<String> {
    if taf.is_empty()
        || exception.is_empty()
        || taf.starts_with("agent:")
        || taf.starts_with("setting-up:")
    {
        return None;
    }
    Some(format!(
        "/v1/tafs/{}/holds/{}/continue",
        crate::access::escaped(taf),
        crate::access::escaped(exception)
    ))
}

/// What `continueHeld` answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoneOn {
    /// The run goes on, or waits on another of its held calls (its status).
    Goes(String),
    /// 409 (`not_paused`): the run had already gone on, as KIFF's alert often makes it before
    /// this lands. Nothing to say.
    WentOn,
    /// No run waited on the call any more (404 `run_ended`, kiff/tafs#1812): tafs cloud's words,
    /// in the owner's language, that nothing ran.
    RunEnded(String),
    /// Refused otherwise (an older tafs cloud's bare 404 among them): why is said, in tafs
    /// cloud's words or the app's.
    Refused,
}

/// The chat a held call was asked in, as `continueHeld` names it (`chat: {taf, session}`): only
/// when the run is the answering person's own chat with the taf (not a trial, a job's run, a
/// door's or another person's). An app that took the answer on Needs you goes back to it; with
/// none, it stays where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskingChat {
    /// The taf, by tafs cloud's id.
    pub taf: String,
    pub session: String,
}

/// `continueHeld`'s `chat`, from a run that went on (2xx) and names both its taf and its session.
/// Anything else (another status, a blank id, no `chat`) is none.
pub fn asking_chat(status: u16, body: &[u8]) -> Option<AskingChat> {
    if !(200..=299).contains(&status) {
        return None;
    }
    let v = serde_json::from_slice::<serde_json::Value>(body).ok()?;
    let chat = v.get("chat")?;
    let id = |k: &str| {
        chat.get(k)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    Some(AskingChat {
        taf: id("taf")?,
        session: id("session")?,
    })
}

/// The taf to go back to after an answer given on Needs you went: the chat tafs cloud names
/// (`asking_chat`), only on the held call's own taf (`taf`, by tafs cloud's id). A chat named on
/// another taf, or none, keeps Needs you.
pub fn back_to(status: u16, body: &[u8], taf: &str) -> Option<String> {
    asking_chat(status, body)
        .filter(|c| c.taf == taf)
        .map(|c| c.taf)
}

/// `continueHeld`'s answer, by its status and body.
pub fn read_gone_on(status: u16, body: &[u8]) -> GoneOn {
    #[derive(Deserialize, Default)]
    struct Answer {
        status: Option<String>,
        code: Option<String>,
        words: Option<String>,
    }
    let a = serde_json::from_slice::<Answer>(body).unwrap_or_default();
    match status {
        200..=299 => GoneOn::Goes(a.status.unwrap_or_default()),
        409 => GoneOn::WentOn,
        404 if a.code.as_deref() == Some("run_ended") => match a.words {
            Some(w) if !w.trim().is_empty() => GoneOn::RunEnded(w.trim().to_string()),
            _ => GoneOn::Refused,
        },
        _ => GoneOn::Refused,
    }
}

/// What a read of the held calls says is held, without those answered on this computer since it was asked for (`answered`: when KIFF took
/// each answer): it's older than the answer, and would draw the card again with its Approve on it. A later read says what KIFF says.
pub fn still_held(
    held: &mut Vec<CardException>,
    answered: &std::collections::HashMap<String, std::time::Instant>,
    asked: std::time::Instant,
) {
    held.retain(|h| answered.get(&h.id).is_none_or(|at| *at < asked));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_read_asked_for_before_the_answer_doesnt_bring_the_call_back() {
        let held = |ids: &[&str]| -> Vec<CardException> {
            ids.iter()
                .map(|id| {
                    serde_json::from_value(serde_json::json!({
                        "id": id, "subject": "agt_1", "action": "order", "entity_id": "e", "status": "held",
                        "created_at": "2026-12-27T10:00:00Z", "accounting_version": 1, "summary": "s", "details": [],
                        "reason_text": "r", "breaches": [], "expires_at": null,
                    }))
                    .unwrap()
                })
                .collect()
        };
        let ids = |h: &[CardException]| h.iter().map(|h| h.id.clone()).collect::<Vec<_>>();
        let start = std::time::Instant::now();
        let later = |s| start + std::time::Duration::from_secs(s);
        let answered = std::collections::HashMap::from([("ce_1".to_string(), later(5))]);
        // Asked for before the answer: that one is over, and the other stays.
        let mut read = held(&["ce_1", "ce_2"]);
        still_held(&mut read, &answered, later(4));
        assert_eq!(ids(&read), ["ce_2"]);
        // Asked for after it: what KIFF says is held is held.
        let mut read = held(&["ce_1", "ce_2"]);
        still_held(&mut read, &answered, later(6));
        assert_eq!(ids(&read), ["ce_1", "ce_2"]);
    }

    use super::*;

    #[test]
    fn a_drawn_row_keeps_what_draws_inside_a_word() {
        // A variation selector shapes the character before it: it's kept, as the iPhone, Android
        // and Windows keep it (the held-shown table's B1h); only what draws nothing goes.
        assert_eq!(
            drawn(Some("Refunds \u{2764}\u{FE0F}")).as_deref(),
            Some("Refunds \u{2764}\u{FE0F}")
        );
        assert_eq!(
            drawn(Some("1\u{FE0F}\u{20E3} step")).as_deref(),
            Some("1\u{FE0F}\u{20E3} step")
        );
        assert_eq!(
            drawn(Some("\u{200E}Refunds\u{00AD}\n  only")).as_deref(),
            Some("Refunds   only")
        );
        assert_eq!(drawn(Some("\u{200B}\u{2060}")), None);
    }

    #[test]
    fn an_answered_call_goes_on_at_tafs_clouds_own_path() {
        assert_eq!(
            continue_path("depl_1", "ce_1").as_deref(),
            Some("/v1/tafs/depl_1/holds/ce_1/continue")
        );
        assert_eq!(
            continue_path("depl 1", "ce/1").as_deref(),
            Some("/v1/tafs/depl%201/holds/ce%2F1/continue")
        );
        // KIFF's agent alone, or a taf still being set up: no run at tafs cloud waits there.
        assert_eq!(continue_path("agent:ag_1", "ce_1"), None);
        assert_eq!(continue_path("setting-up:Rae", "ce_1"), None);
        assert_eq!(continue_path("depl_1", ""), None);
        assert!(!crate::signed::signed_at_cloud(
            "POST",
            "/v1/tafs/depl_1/holds/ce_1/continue"
        ));
    }

    #[test]
    fn a_run_asked_in_the_persons_own_chat_names_that_chat_to_go_back_to() {
        let goes = br#"{"run":"r1","status":"PAUSED","chat":{"taf":"depl_1","session":"s_9"}}"#;
        assert_eq!(
            asking_chat(200, goes),
            Some(AskingChat {
                taf: "depl_1".into(),
                session: "s_9".into()
            })
        );
        // A run with no chat of the person's (a job's, a door's, another member's): none, and the
        // app stays where it is.
        assert_eq!(asking_chat(200, br#"{"run":"r1","status":"PAUSED"}"#), None);
        assert_eq!(
            asking_chat(200, br#"{"chat":{"taf":"depl_1","session":" "}}"#),
            None
        );
        assert_eq!(
            asking_chat(200, br#"{"chat":{"taf":"","session":"s_9"}}"#),
            None
        );
        assert_eq!(asking_chat(200, br#"{"chat":null}"#), None);
        assert_eq!(asking_chat(200, b"not json"), None);
        // Only a run that went on names it.
        assert_eq!(
            asking_chat(409, br#"{"chat":{"taf":"depl_1","session":"s_9"}}"#),
            None
        );
    }

    #[test]
    fn back_goes_only_to_the_held_calls_own_taf() {
        let named = br#"{"run":"r1","status":"PAUSED","chat":{"taf":"depl_1","session":"s_9"}}"#;
        assert_eq!(back_to(200, named, "depl_1").as_deref(), Some("depl_1"));
        assert_eq!(back_to(200, named, "depl_2"), None);
        assert_eq!(back_to(200, named, ""), None);
        assert_eq!(back_to(200, br#"{"run":"r1"}"#, "depl_1"), None);
        assert_eq!(back_to(409, named, "depl_1"), None);
    }

    #[test]
    fn a_run_that_had_ended_says_nothing_ran_in_tafs_clouds_words() {
        let ended = r#"{"error":"not_found","code":"run_ended","words":"Cette exécution était terminée, donc rien ne s'est passé. "}"#;
        assert_eq!(
            read_gone_on(404, ended.as_bytes()),
            GoneOn::RunEnded("Cette exécution était terminée, donc rien ne s'est passé.".into())
        );
        assert_eq!(
            read_gone_on(200, br#"{"run":"r1","status":"PAUSED"}"#),
            GoneOn::Goes("PAUSED".into())
        );
        assert_eq!(
            read_gone_on(200, br#"{"status":"waiting"}"#),
            GoneOn::Goes("waiting".into())
        );
        // The run had already gone on, as KIFF's alert made it: nothing to say.
        assert_eq!(
            read_gone_on(409, br#"{"error":"not_paused"}"#),
            GoneOn::WentOn
        );
        // Refused otherwise, an older tafs cloud's bare 404 and blank words among them: why is
        // said, never swallowed.
        assert_eq!(
            read_gone_on(404, br#"{"error":"not_found"}"#),
            GoneOn::Refused
        );
        assert_eq!(
            read_gone_on(404, br#"{"code":"run_ended","words":"  "}"#),
            GoneOn::Refused
        );
        assert_eq!(
            read_gone_on(403, br#"{"error":"forbidden"}"#),
            GoneOn::Refused
        );
        assert_eq!(read_gone_on(502, b"bad gateway"), GoneOn::Refused);
    }

    #[test]
    fn tool_words_drop_prefixes() {
        assert_eq!(tool_words("bxkwf7vi_list_charges"), "list charges");
        assert_eq!(tool_words("stripe.create_refund"), "create refund");
        assert_eq!(tool_words("kiff__refund_order"), "refund order");
        assert_eq!(tool_words("refund"), "refund");
        // planque's mark for the connection, on a set-up card: "OUTLOOK QUERY EMAILS hz35".
        assert_eq!(
            tool_words("OUTLOOK_QUERY_EMAILS_hz35"),
            "OUTLOOK QUERY EMAILS"
        );
        assert_eq!(
            tool_words("OUTLOOK_SEARCH_MESSAGES_rrkx2"),
            "OUTLOOK SEARCH MESSAGES"
        );
        // A word, a year or the app's own ending is no mark.
        for (kept, words) in [
            ("read_data", "read data"),
            ("GMAIL_SEND_EMAIL", "GMAIL SEND EMAIL"),
            ("REPORT_2026", "REPORT 2026"),
            ("LIST_ALL", "LIST ALL"),
            ("List_mail", "List mail"),
        ] {
            assert_eq!(tool_words(kept), words);
        }
    }

    #[test]
    fn says_adds_the_action_unless_the_title_names_it() {
        assert_eq!(
            says("create_refund", Some("Refund a payment")),
            "Refund a payment"
        );
        assert_eq!(
            says("stripe_create_refund", Some("Write Stripe API data")),
            "Write Stripe API data · stripe create refund"
        );
        assert_eq!(
            says("create_refund_repg", Some("Refund a payment")),
            "Refund a payment"
        );
        assert_eq!(says("create_refund", None), "create refund");
    }

    #[test]
    fn taf_words_are_one_plain_line() {
        assert_eq!(
            taf_words(Some("Order\n1042\t \u{7}  please"), 120).as_deref(),
            Some("Order 1042 please")
        );
        assert_eq!(taf_words(Some("  \n "), 120), None);
        assert_eq!(taf_words(Some("abcdef"), 4).as_deref(), Some("abc…"));
    }

    #[test]
    fn arguments_as_text() {
        assert_eq!(argument_text(&Value::from(0.000015)), "0.000015");
        assert_eq!(argument_text(&Value::from(42)), "42");
        assert_eq!(argument_text(&Value::from(true)), "true");
        assert_eq!(argument_text(&serde_json::json!({"a": 1})), "…");
    }

    /// A number under Details exactly as sent, written plainly: no exponent, no trailing zero,
    /// every digit (the vector's cases 5 and 6, kiff/tafs#2254 and the next).
    #[test]
    fn a_number_argument_keeps_every_digit_and_drops_trailing_zeros() {
        let Some(Arg::Object(args)) = read_arguments(
            r#"{"price": 1.50, "rate": 2.0, "share": 0.250, "tiny": 1.5e-05, "id_like": 12345678901234567.89,
                "long": 0.12345678901234567890, "big": 98765432109876543210987, "neg": -0.5, "zero": 0.0, "e": 1E+3}"#,
        ) else {
            panic!("not an object")
        };
        let line = |k: &str| argument_lines(k, &args[k], 0).remove(0);
        assert_eq!(line("price"), "price: 1.5");
        assert_eq!(line("rate"), "rate: 2");
        assert_eq!(line("share"), "share: 0.25");
        assert_eq!(line("tiny"), "tiny: 0.000015");
        assert_eq!(line("id_like"), "id_like: 12345678901234567.89");
        assert_eq!(line("long"), "long: 0.1234567890123456789");
        assert_eq!(line("big"), "big: 98765432109876543210987");
        assert_eq!(line("neg"), "neg: -0.5");
        assert_eq!(line("zero"), "zero: 0");
        assert_eq!(line("e"), "e: 1000");
    }

    /// Case 7: a number whose plain form would pass 100 digits shows as sent, so an exponent
    /// can't make Details write a billion zeros (a taf's `1e999999999`).
    #[test]
    fn a_number_past_a_hundred_digits_shows_as_sent() {
        let Some(Arg::Object(args)) = read_arguments(
            r#"{"huge": 1e400, "small": 1e-400, "big_edge": 1e99, "over": 1e100, "neg": -1E+400,
                "small_edge": 1e-99, "small_over": 1e-100, "zeros": 1.000e-99, "vast": 1e999999999,
                "past_i64": 1e99999999999999999999, "long_edge": 1234567890e90}"#,
        ) else {
            panic!("not an object")
        };
        let line = |k: &str| argument_lines(k, &args[k], 0).remove(0);
        assert_eq!(line("huge"), "huge: 1e400");
        assert_eq!(line("small"), "small: 1e-400");
        assert_eq!(line("big_edge"), format!("big_edge: 1{}", "0".repeat(99)));
        assert_eq!(line("over"), "over: 1e100");
        assert_eq!(line("neg"), "neg: -1E+400");
        assert_eq!(
            line("small_edge"),
            format!("small_edge: 0.{}1", "0".repeat(98))
        );
        assert_eq!(line("small_over"), "small_over: 1e-100");
        assert_eq!(line("zeros"), format!("zeros: 0.{}1", "0".repeat(98)));
        assert_eq!(line("vast"), "vast: 1e999999999");
        assert_eq!(line("past_i64"), "past_i64: 1e99999999999999999999");
        assert_eq!(
            line("long_edge"),
            format!("long_edge: 1234567890{}", "0".repeat(90))
        );
    }

    /// A number out of an f64's range in one call's arguments (a taf's `1e400`) never fails the
    /// held list: `arguments` is read as raw bytes, so every call is still listed.
    #[test]
    fn a_number_out_of_an_f64s_range_never_empties_the_held_list() {
        let held = r#"{"exceptions": [
            {"id": "ce_a", "subject": "a", "action": "x", "entity_id": "e", "status": "held", "breaches": [],
             "created_at": "2026-11-27T16:00:00Z", "expires_at": null, "accounting_version": 1,
             "arguments": {"huge": 1e400, "small": -1e-400, "amount": 2550}},
            {"id": "ce_b", "subject": "b", "action": "y", "entity_id": "f", "status": "held", "breaches": [],
             "created_at": "2026-11-27T16:00:00Z", "expires_at": null, "accounting_version": 1}]}"#;
        let list = read_held(held.as_bytes()).unwrap();
        assert_eq!(
            list.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["ce_a", "ce_b"]
        );
        assert_eq!(
            details(&list[0]),
            ["amount: 2550", "huge: 1e400", "small: -1e-400"]
        );
    }

    /// Case 7's edges beyond the vector: a zero is 0 however it's sent, an exponent past i64 is as
    /// sent, and a key sent twice shows the last, which is what runs.
    #[test]
    fn a_held_calls_arguments_are_read_from_their_own_bytes() {
        let Some(Arg::Object(args)) = read_arguments(
            r#"{"zero_far": 0e500, "past": 1000e2147483647, "twice": 1, "twice": "last",
                "nested": {"n": 1E+400, "list": [1.50, -0.0, "\u00e9"]}}"#,
        ) else {
            panic!("not an object")
        };
        let line = |k: &str| argument_lines(k, &args[k], 0);
        assert_eq!(line("zero_far"), ["zero_far: 0"]);
        assert_eq!(plain_literal("0e99999999999999999999"), "0");
        assert_eq!(
            plain_literal("1e99999999999999999999"),
            "1e99999999999999999999"
        );
        assert_eq!(line("past"), ["past: 1000e2147483647"]);
        assert_eq!(line("twice"), ["twice: last"]);
        assert_eq!(
            line("nested"),
            [
                "nested:",
                "  list:",
                "    1: 1.5",
                "    2: 0",
                "    3: é",
                "  n: 1E+400"
            ]
        );
        // Too deep to read is no arguments, never a stack overflow; nor is anything but JSON.
        let deep = format!("{}1{}", "[".repeat(200), "]".repeat(200));
        assert_eq!(read_arguments(&deep), None);
        for bad in [r#"{"a": 1"#, r#"{"a" 1}"#, "{} x", r#"{"a": tru}"#, ""] {
            assert_eq!(read_arguments(bad), None, "{bad}");
        }
    }

    /// A held call's arguments under Details, every case of contracts/held-arguments.json: the
    /// lines every app writes, exactly. Nothing is ever shortened to "…" (red-team, 27 Nov: a held
    /// browse_act's steps showed as "steps: …").
    #[test]
    fn a_held_calls_arguments_are_the_contracts_lines_exactly() {
        // Each case's arguments as the file's own bytes, as KIFF's would be: a serde_json
        // Value would read 1e400 through an f64 and refuse it (cases 6 and 7).
        #[derive(Deserialize)]
        struct Case<'a> {
            name: String,
            #[serde(borrow)]
            arguments: &'a serde_json::value::RawValue,
            lines: Vec<String>,
        }
        #[derive(Deserialize)]
        struct File<'a> {
            #[serde(borrow)]
            cases: Vec<Case<'a>>,
        }
        let file: File = serde_json::from_str(include_str!(
            "../../../shared/contracts/held-arguments.json"
        ))
        .unwrap();
        assert!(!file.cases.is_empty());
        for case in &file.cases {
            let held = format!(
                r#"{{"exceptions": [{{"id": "ce_c", "subject": "a", "action": "x", "entity_id": "e",
                "status": "held", "breaches": [], "created_at": "2026-11-27T16:00:00Z",
                "expires_at": null, "accounting_version": 1, "arguments": {}}}]}}"#,
                case.arguments.get()
            );
            let e = &read_held(held.as_bytes()).unwrap()[0];
            assert_eq!(details(e), case.lines, "{}", case.name);
        }
    }

    /// A number KIFF also lists as a parameter is still written under Details, but the one the
    /// amount line draws above: a percent or a count left out here would show nowhere, and a person
    /// would say yes to a figure they can't read. An amount the line can't draw is written below.
    #[test]
    fn every_figure_is_written_but_the_one_the_amount_line_draws() {
        let held = r#"{"exceptions": [{"id": "ce_p", "subject": "a", "action": "x", "entity_id": "e",
            "status": "held", "breaches": [], "created_at": "2026-11-27T16:00:00Z",
            "expires_at": null, "accounting_version": 1,
            "parameters": {"percent_off": 50, "duration_in_months": 2, "amount": 1500},
            "parameter_units": {"amount": {"unit": "EUR", "scale": 2}},
            "arguments": {"amount": 1500, "duration_in_months": 2, "kiff_reason": "r",
                "name": "A coupon", "percent_off": 50}}]}"#;
        let e = &read_held(held.as_bytes()).unwrap()[0];
        assert_eq!(
            details(e),
            ["duration_in_months: 2", "name: A coupon", "percent_off: 50"]
        );
        // Only the one the amount line stands for is left out: an "Amount" beside it is written.
        let twice = held.replace(
            r#""amount": 1500, "duration"#,
            r#""Amount": 9999, "amount": 1500, "duration"#,
        );
        let e2 = &read_held(twice.as_bytes()).unwrap()[0];
        assert_eq!(
            details(e2),
            [
                "Amount: 9999",
                "duration_in_months: 2",
                "name: A coupon",
                "percent_off: 50"
            ]
        );
        // An argument whose value isn't the figure drawn above goes to the vendor, so it's written.
        let differs = held.replace(
            r#""arguments": {"amount": 1500"#,
            r#""arguments": {"amount": 9999"#,
        );
        let e3 = &read_held(differs.as_bytes()).unwrap()[0];
        assert!(details(e3).contains(&"amount: 9999".to_string()));
        // The amount line can't draw a unit it can't read: then the amount is written below.
        let unread = held.replace(r#""scale": 2"#, r#""scale": 99"#);
        let e = &read_held(unread.as_bytes()).unwrap()[0];
        assert!(amount(e).is_none());
        assert!(details(e).contains(&"amount: 1500".to_string()));
    }

    /// The held-shown table's B2i: words of only the other characters tafs cloud's own check
    /// counts as drawing nothing are no words, alone, together or with spaces, so the hold has no
    /// reason. Inside real words they're drawn as sent (B1h): an emoji keeps its selector.
    #[test]
    fn words_of_only_b2i_characters_are_no_words() {
        // One of each B2i range's ends, as the row's reason sends them.
        let each = "\u{034F}\u{0600}\u{0605}\u{061C}\u{06DD}\u{070F}\u{0890}\u{0891}\u{08E2}\u{115F}\u{1160}\u{17B4}\u{17B5}\u{180B}\u{180D}\u{180F}\u{2800}\u{3164}\u{FE00}\u{FE0F}\u{FFA0}\u{FFF9}\u{FFFB}\u{110BD}\u{110CD}\u{13430}\u{1343F}\u{1BCA0}\u{1BCA3}\u{1D173}\u{1D17A}";
        let mut all = String::new();
        for c in each.chars() {
            assert!(!has_words(&format!(" {c} ")), "U+{:04X}", c as u32);
            all.push(c);
            all.push(' ');
        }
        assert!(!has_words(&all));
        assert_eq!(
            shown(Some("Ok\u{FE0F} \u{3164}")),
            Some("Ok\u{FE0F} \u{3164}")
        );
        assert!(has_words("\u{2764}\u{FE0F}"));
        // `hidden` strips (the notice's rows draw through it), so B2i's characters stay out of it.
        assert!(each.chars().all(|c| !hidden(c)));
    }
}
