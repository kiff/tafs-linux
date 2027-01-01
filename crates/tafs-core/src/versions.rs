//! A taf's versions and its trial (`VersionsPanel`, `TrialViews.swift`, `TafsCloud`'s Versions and
//! Trying a version): read from tafs cloud as the session (`GET /v1/tafs/{id}/versions`,
//! `GET /v1/tafs/{id}/trial`), drawn as the iPad draws them. What changes a version or a trial is
//! signed by the phone, so this computer draws it up to the signature and sends nothing: a switch
//! (`Install this version`, `Finish`, `Draft its Card again`, `Stop it and install`), a trial's start
//! (`POST …/versions/{n}/try` makes a KIFF draft only the phone confirms), its Install and its Go
//! back (KIFF's trial draft ended with the setup signer). Cancelling a switch, reading the trial
//! and chatting with it are the session's.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer};

use crate::access::escaped;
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

/// A version's note as every screen draws it, read once here: the marks that hide or turn text taken out and its line breaks
/// kept (`held::as_drawn`), and one that shows nothing once drawn is no note (`held::has_words`), as the iPhone's
/// `askNote`, Android's and the Mac's.
fn drawn_note<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?
        .filter(|n| crate::held::has_words(n))
        .map(|n| crate::held::as_drawn(&n)))
}

/// One version of a taf (`TafsCloud.Version`), kept like an app build.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Version {
    pub n: i64,
    #[serde(default, deserialize_with = "drawn_note")]
    pub note: Option<String>,
    pub by: Option<String>,
    /// Who made it, in tafs cloud's words; none for one kiff/agents wrote itself.
    #[serde(default)]
    pub by_words: Option<String>,
    #[serde(deserialize_with = "time")]
    pub created: DateTime<Utc>,
    pub live: bool,
    /// The KIFF draft its Card revision waits on, while unconfirmed.
    pub draft: Option<String>,
    /// Its trials that ended, oldest first.
    #[serde(default)]
    pub trials: Option<Vec<TrialSummary>>,
    /// Its person said no to it, here or on another device: it's listed, and never tried or installed.
    #[serde(default)]
    pub declined: bool,
    /// tafs cloud's word for that no.
    #[serde(default)]
    pub declined_words: Option<String>,
}

impl Version {
    /// What stands for a version that its person said no to; none where they didn't.
    pub fn said_no(&self, w: &WordBook) -> Result<Option<String>, WordsError> {
        if !self.declined {
            return Ok(None);
        }
        match self.declined_words.as_deref().map(str::trim) {
            Some(said) if !said.is_empty() => Ok(Some(said.to_string())),
            _ => Ok(Some(w.line("coach.answer.declined_short")?)),
        }
    }
}

/// A switch to version `n` under way: nothing of the taf runs until it ends.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Switching {
    pub n: i64,
    pub draft: Option<String>,
    #[serde(deserialize_with = "time")]
    pub at: DateTime<Utc>,
}

impl Switching {
    /// The Card draft it waits for, by id; none for a version that changes nothing the taf may do.
    pub fn card(&self) -> Option<&str> {
        self.draft.as_deref().filter(|d| !d.trim().is_empty())
    }
}

/// The taf's versions, oldest first, and a switch under way (`VersionState`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VersionState {
    pub versions: Vec<Version>,
    pub switching: Option<Switching>,
}

impl VersionState {
    /// Whether version `n` still waits for its person's answer, as tafs cloud has it (`declineOf`): newer than the one that runs,
    /// not being switched to, and not turned down. One that ran before is known here by a trial that was installed; tafs cloud
    /// knows the others, and refuses a no to one with its words.
    pub fn waits(&self, n: i64) -> bool {
        let live = self.versions.iter().find(|v| v.live).map(|v| v.n);
        self.switching.as_ref().is_none_or(|s| s.n != n)
            && self.versions.iter().any(|v| {
                v.n == n
                    && !v.live
                    && !v.declined
                    && live.is_none_or(|l| n > l)
                    && v.trials.iter().flatten().all(|t| t.why != "installed")
            })
    }

    /// A no that tafs cloud took, kept here at once, so it stands though the read after it fails.
    pub fn declined(&mut self, no: &Declined) {
        for v in self
            .versions
            .iter_mut()
            .filter(|v| no.versions.contains(&v.n))
        {
            v.declined = true;
            v.declined_words = no.words.clone().or(v.declined_words.take());
        }
    }

    /// Whether these versions, read after the phone's yes to version `n`, say what came of it: it's live, or, after the first of
    /// two yeses (`card_asked` is the second), its switch waits for its Card.
    pub fn came_of_yes(&self, n: i64, card_asked: bool) -> bool {
        let waits = |sw: &Switching| sw.n == n && sw.card().is_some();
        self.versions.iter().any(|v| v.n == n && v.live)
            || (!card_asked && self.switching.as_ref().is_some_and(waits))
    }

    /// Version `n` isn't live and won't be by itself: nothing is under way, or, after the second of two yeses (`card_asked`), its
    /// switch waits for that same Card still.
    pub fn not_live(&self, n: i64, card_asked: bool) -> bool {
        let still = |sw: &Switching| card_asked && sw.n == n && sw.card().is_some();
        self.switching.as_ref().is_none_or(still)
            && !self.versions.iter().any(|v| v.n == n && v.live)
    }
}

/// The taf's open trial (`OpenTrial`): one per taf.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OpenTrial {
    pub id: String,
    pub n: i64,
    pub draft: String,
    pub session: Option<String>,
    #[serde(deserialize_with = "time")]
    pub started: DateTime<Utc>,
    #[serde(deserialize_with = "time")]
    pub used: DateTime<Utc>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub changed: Option<String>,
    #[serde(default, rename = "try")]
    pub try_with: Option<String>,
    #[serde(default, deserialize_with = "optional_time")]
    pub ends: Option<DateTime<Utc>>,
    /// A trial with no Card of its own (a taf that works only from its doors): its `draft` is
    /// empty, nothing in KIFF is trying, and `words` are tafs cloud's lines for it.
    #[serde(default)]
    pub cardless: bool,
    #[serde(default)]
    pub words: Vec<String>,
}

impl OpenTrial {
    /// The KIFF draft this trial's Card is trying; none for a trial with no Card of its own.
    pub fn card(&self) -> Option<&str> {
        (!self.cardless).then_some(self.draft.as_str())
    }

    /// tafs cloud's lines for a trial with no Card of its own, as they are; none it can't read.
    pub fn lines(&self) -> Option<Vec<String>> {
        let l: Vec<String> = self
            .words
            .iter()
            .filter(|w| !w.is_empty())
            .cloned()
            .collect();
        (self.cardless && !l.is_empty()).then_some(l)
    }

    /// Read only as tafs cloud means it: a trial with a Card names its draft; one with none says
    /// `cardless: true` and names no draft. Anything else can't be read.
    fn readable(self) -> Option<OpenTrial> {
        let named = !self.draft.trim().is_empty();
        (named != self.cardless).then_some(self)
    }
}

/// What a version keeps of a trial once it ended.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TrialSummary {
    #[serde(deserialize_with = "time")]
    pub started: DateTime<Utc>,
    #[serde(deserialize_with = "time")]
    pub ended: DateTime<Utc>,
    /// installed, back, idle or replaced.
    pub why: String,
    pub calls: i64,
    pub held: i64,
    pub refused: i64,
}

pub fn versions_path(taf: &str) -> String {
    format!("/v1/tafs/{}/versions", escaped(taf))
}

/// `cancelSwitch`: the switch under way dropped, as the session.
pub fn cancel_switch_path(taf: &str) -> String {
    format!("/v1/tafs/{}/switching", escaped(taf))
}

pub fn trial_path(taf: &str) -> String {
    format!("/v1/tafs/{}/trial", escaped(taf))
}

/// `trialDraft`: the KIFF draft tafs cloud prepares as version n's trial Card, as the session,
/// saying this app can try a version with no Card of its own (`?can=cardless`): a taf that works
/// only from its doors gets `{draft: null, cardless: true, words}` where it would get 409.
pub fn try_path(taf: &str, n: i64) -> String {
    format!("/v1/tafs/{}/versions/{n}/try?can=cardless", escaped(taf))
}

/// What Try answered: the trial Card's KIFF draft, or no Card of its own with tafs cloud's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tried {
    Draft(String),
    Cardless(Vec<String>),
}

/// `trialDraft`'s answer: a draft is a draft; `draft: null, cardless: true` is a trial with no
/// Card of its own, with its `words`; any other answer with no draft can't be read, and is never
/// taken for one with no Card.
pub fn read_try(body: &[u8]) -> Option<Tried> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        draft: Option<String>,
        #[serde(default)]
        cardless: bool,
        #[serde(default)]
        words: Vec<String>,
    }
    let a = serde_json::from_slice::<Answer>(body).ok()?;
    match a.draft.filter(|d| !d.trim().is_empty()) {
        Some(d) if !a.cardless => Some(Tried::Draft(d)),
        None if a.cardless => Some(Tried::Cardless(
            a.words.into_iter().filter(|w| !w.is_empty()).collect(),
        )),
        _ => None,
    }
}

/// `openTrial(_:version:draft:)`'s body: the version and the draft KIFF now has trying (tafs
/// cloud opens the trial only once KIFF says so, 409 before that); with no Card of its own, the
/// version alone, and tafs cloud works the case out again.
pub fn open_trial_body(n: i64, draft: Option<&str>) -> Vec<u8> {
    serde_json::to_vec(&match draft {
        Some(d) => serde_json::json!({ "n": n, "draft": d }),
        None => serde_json::json!({ "n": n }),
    })
    .unwrap_or_default()
}

/// `openTrial`'s answer, `{"trial": …}`: the trial now open, read as tafs cloud means it.
pub fn read_opened(body: &[u8]) -> Option<OpenTrial> {
    #[derive(Deserialize)]
    struct Answer {
        trial: OpenTrial,
    }
    serde_json::from_slice::<Answer>(body)
        .ok()
        .and_then(|a| a.trial.readable())
}

/// `useVersion`'s last step: version n made live. With no Card draft, signed by this computer's
/// security key over this `POST` and `{}` (`Act::MakeLive`); with one, once KIFF has it
/// confirmed, as the session.
pub fn live_path(taf: &str, n: i64) -> String {
    format!("/v1/tafs/{}/versions/{n}/live", escaped(taf))
}

/// `useVersion`'s first step: the switch to version n begun, as the session. It changes nothing
/// until the version is made live; it's begun only where this computer can finish it.
pub fn switch_path(taf: &str, n: i64) -> String {
    format!("/v1/tafs/{}/versions/{n}/switch", escaped(taf))
}

/// The switch's body: `{"redraft": false, "stop_blocking": false}`. Nothing in the way is stopped
/// from here: tafs cloud's words for it are shown instead.
pub fn switch_body() -> Vec<u8> {
    br#"{"redraft":false,"stop_blocking":false}"#.to_vec()
}

/// Decline: version `n` ends, on every device, with every older one that still waits. As the session: a no lets nothing through,
/// so nothing is signed.
pub fn decline_path(taf: &str, n: i64) -> String {
    format!("/v1/tafs/{}/versions/{n}/decline", escaped(taf))
}

/// The versions that a no ended, and tafs cloud's word for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declined {
    pub versions: Vec<i64>,
    pub words: Option<String>,
}

/// Decline's answer to a no to `n`. Kept only where it names that version: any other answer is no no, and the version goes on
/// waiting.
pub fn read_declined(n: i64, body: &[u8]) -> Option<Declined> {
    #[derive(Deserialize)]
    struct Answer {
        declined: Vec<i64>,
        #[serde(default)]
        words: Option<String>,
    }
    let a = serde_json::from_slice::<Answer>(body).ok()?;
    a.declined.contains(&n).then_some(Declined {
        versions: a.declined,
        words: a.words.filter(|w| !w.trim().is_empty()),
    })
}

/// `ready`: a version made ready for its yes, as the session. Nothing begins by it and nothing is put in force; what would refuse
/// the yes is said here, before anybody is called to a phone.
pub fn ready_path(taf: &str, n: i64) -> String {
    format!("/v1/tafs/{}/versions/{n}/ready", escaped(taf))
}

/// What a version that's ready has for its yes: KIFF's draft, whose lines are shown first, or none left to sign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ready {
    Draft(String),
    NoneToSign,
}

impl Ready {
    /// The draft whose Card is shown before the version's yes: the one still to sign, or `own`, the version's (`Version::draft`), when
    /// it has its yes already and only the version is left to finish. None: it brings no Card, and the taf's stays as it is.
    pub fn shown(&self, own: Option<&str>) -> Option<String> {
        match self {
            Ready::Draft(d) => Some(d.clone()),
            Ready::NoneToSign => own.filter(|d| !d.trim().is_empty()).map(str::to_string),
        }
    }
}

/// `ready`'s answer (`{together, draft?, version?}`); none when it can't be read, a draft that isn't an id included, which is never
/// taken for no change.
pub fn read_ready(body: &[u8]) -> Option<Ready> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(rename = "together")]
        _together: bool,
        draft: Option<String>,
    }
    match serde_json::from_slice::<Answer>(body).ok()?.draft {
        None => Some(Ready::NoneToSign),
        Some(d) if d.trim().is_empty() => None,
        Some(d) => Some(Ready::Draft(d)),
    }
}

/// The draft that stood on "Install version 3?" when Install was pressed under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreed {
    pub n: i64,
    pub draft: String,
    pub version: String,
}

impl Agreed {
    /// Whether a switch to version `n` that waits for `d` waits for the very draft its person read: then its yes is asked for without
    /// another press. Another draft, another version of it, or one that's answered already isn't.
    pub fn still_asks(&self, n: i64, d: &crate::drafts::AgentDraft) -> bool {
        self.n == n && self.draft == d.id && self.version == d.version && d.status == "draft"
    }
}

/// The switch's answer: the KIFF draft it waits on, or none (no Card changes); none at all when
/// it can't be read.
pub fn read_switch(body: &[u8]) -> Option<Option<String>> {
    #[derive(Deserialize)]
    struct Answer {
        switching: Switching,
    }
    serde_json::from_slice::<Answer>(body)
        .ok()
        .map(|a| a.switching.draft.filter(|d| !d.trim().is_empty()))
}

/// `installTrial`: the version tried goes live and the trial ends, once KIFF has its draft
/// confirmed live, as the session.
pub fn install_path(taf: &str) -> String {
    format!("/v1/tafs/{}/trial/install", escaped(taf))
}

/// The trial's chat, read as a taf's thread is.
pub fn trial_conversation_path(taf: &str) -> String {
    format!("/v1/tafs/{}/trial/conversation", escaped(taf))
}

/// One message to the trial, in its own chat.
pub fn trial_messages_path(taf: &str) -> String {
    format!("/v1/tafs/{}/trial/messages", escaped(taf))
}

/// `versionState`'s answer; none when it can't be read as the iPad reads it.
pub fn read_versions(body: &[u8]) -> Option<VersionState> {
    serde_json::from_slice(body).ok()
}

/// `openTrial(_:)`'s answer: the open trial, or none open. None when it can't be read.
pub fn read_trial(body: &[u8]) -> Option<Option<OpenTrial>> {
    #[derive(Deserialize)]
    struct Answer {
        trial: Option<OpenTrial>,
    }
    match serde_json::from_slice::<Answer>(body).ok()?.trial {
        None => Some(None),
        Some(t) => t.readable().map(Some),
    }
}

/// `trialMessage`'s answer, `{session, run}`, as a message taken: its chat, and no id of its own
/// (the thread read next names it).
pub fn trial_sent(body: &[u8]) -> Option<crate::coach_send::Sent> {
    #[derive(Deserialize)]
    struct Answer {
        session: String,
        #[allow(dead_code)]
        run: String,
    }
    let a: Answer = serde_json::from_slice(body).ok()?;
    Some(crate::coach_send::Sent {
        session: a.session,
        new_session: false,
        message: None,
    })
}

/// A day as the iPad's abbreviated date writes it, in the account's zone.
fn date(w: &WordBook, at: &DateTime<Utc>) -> String {
    crate::record::short_date(w.language(), crate::account_time::day(at))
}

/// What a version's row offers (`VersionsPanel.row`): nothing for the live one; Resume the trial
/// for the one being tried; else Try it, and Install this version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offers {
    None,
    /// Its person said no: tafs cloud's word for it, and nothing to press.
    Declined(String),
    Resume(String),
    TryAndInstall {
        try_it: String,
        /// One trial per taf: another waits for the open one to end.
        try_open: bool,
        install: String,
        /// One switch at a time, and none while a trial is open.
        install_open: bool,
        /// Decline, on a version that still waits for its person's answer.
        decline: Option<String>,
    },
}

/// One version's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub n: i64,
    pub number: String,
    /// "Live now" (green) or "Trying" (amber).
    pub live: Option<String>,
    pub trying: Option<String>,
    pub note: Option<String>,
    pub byline: String,
    /// What each ended trial came to, one line each.
    pub tried: Vec<String>,
    pub offers: Offers,
}

/// A switch that didn't finish: its title, why the taf waits, Finish and Cancel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchLines {
    pub n: i64,
    pub title: String,
    pub waits: String,
    /// Finish, when its version is listed.
    pub finish: Option<String>,
    pub cancel: String,
}

/// `VersionsPanel`'s lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionsLines {
    pub title: String,
    pub intro: String,
    pub switching: Option<SwitchLines>,
    /// "One version so far…" when tafs cloud lists none.
    pub first_only: Option<String>,
    /// Newest first.
    pub rows: Vec<Row>,
}

/// `VersionsPanel.byline`: who made it, when, and whether it brings a new Card.
pub fn byline(w: &WordBook, v: &Version) -> Result<String, WordsError> {
    let when = format!(
        "{} {}",
        date(w, &v.created),
        crate::account_time::short_time(w.language(), &v.created)
    );
    let mut parts: Vec<String> = Vec::new();
    if let Some(by) = v.by_words.as_ref().filter(|b| !b.is_empty()) {
        parts.push(by.clone());
    }
    parts.push(when);
    if v.draft.is_some() {
        parts.push(w.line("version.brings_new_card")?);
    }
    Ok(parts.join(" · "))
}

/// `VersionsPanel.tried`: "Tried 21 Oct · 3 calls, 1 held · went back".
pub fn tried(w: &WordBook, t: &TrialSummary) -> Result<String, WordsError> {
    let mut counts = vec![w.count("version.tried.calls", t.calls, &[])?];
    if t.held > 0 {
        counts.push(w.count("version.tried.held", t.held, &[])?);
    }
    if t.refused > 0 {
        counts.push(w.count("version.tried.refused", t.refused, &[])?);
    }
    let how = w.line(match t.why.as_str() {
        "installed" => "version.tried.installed",
        "back" => "version.tried.went_back",
        "idle" => "version.tried.ended_unused",
        _ => "version.tried.ended",
    })?;
    Ok([
        w.get("version.tried.on", &[("date", &date(w, &t.started))])?,
        counts.join(", "),
        how,
    ]
    .join(" · "))
}

/// The panel, from tafs cloud's versions and the open trial.
pub fn lines(
    w: &WordBook,
    state: &VersionState,
    trial: Option<&OpenTrial>,
) -> Result<VersionsLines, WordsError> {
    let switching = match &state.switching {
        Some(sw) => Some(SwitchLines {
            n: sw.n,
            title: w.get(
                "version.installing_number",
                &[("version", &sw.n.to_string())],
            )?,
            waits: w.line("version.doesnt_run_until")?,
            finish: state
                .versions
                .iter()
                .any(|v| v.n == sw.n)
                .then(|| w.line("version.finish"))
                .transpose()?,
            cancel: w.line("common.cancel")?,
        }),
        None => None,
    };
    let mut rows = Vec::new();
    for v in state.versions.iter().rev() {
        let trying = trial.is_some_and(|t| t.n == v.n);
        let offers = if v.live {
            Offers::None
        } else if let Some(said) = v.said_no(w)? {
            Offers::Declined(said)
        } else if trying {
            Offers::Resume(w.line("version.resume_trial")?)
        } else {
            Offers::TryAndInstall {
                try_it: w.line("version.try_it")?,
                try_open: trial.is_none(),
                install: w.line("version.install_this")?,
                install_open: trial.is_none()
                    && state
                        .switching
                        .as_ref()
                        .is_none_or(|sw| sw.n == v.n && sw.card().is_none()),
                decline: state
                    .waits(v.n)
                    .then(|| w.line("coach.approval.decline"))
                    .transpose()?,
            }
        };
        rows.push(Row {
            n: v.n,
            number: w.get("version.number", &[("version", &v.n.to_string())])?,
            live: v.live.then(|| w.line("version.live_now")).transpose()?,
            trying: (!v.live && trying)
                .then(|| w.line("version.trying"))
                .transpose()?,
            note: v.note.clone().filter(|n| !n.is_empty()),
            byline: byline(w, v)?,
            tried: v
                .trials
                .iter()
                .flatten()
                .map(|t| tried(w, t))
                .collect::<Result<_, _>>()?,
            offers,
        });
    }
    Ok(VersionsLines {
        title: w.line("version.title")?,
        intro: w.line("taf.try_version_first_you_chat")?,
        switching,
        first_only: state
            .versions
            .is_empty()
            .then(|| w.line("version.first_only"))
            .transpose()?,
        rows,
    })
}

/// The link on a taf's page to its versions: "Version 3 · live", else "Versions"; and, with a
/// trial open, "Trying v4 · Resume".
pub fn link(
    w: &WordBook,
    state: Option<&VersionState>,
    trial: Option<&OpenTrial>,
) -> Result<(String, Option<String>), WordsError> {
    let live = state.and_then(|s| s.versions.iter().find(|v| v.live).map(|v| v.n));
    let title = match live {
        Some(n) => w.get("version.live_number", &[("version", &n.to_string())])?,
        None => w.line("version.title")?,
    };
    let resume = trial
        .map(|t| w.get("taf.trying_resume", &[("n", &t.n.to_string())]))
        .transpose()?;
    Ok((title, resume))
}

/// `TrialStartSheet`: its title, and what trying a version means. Its Card can't be shown here:
/// reading it makes the KIFF draft the phone would confirm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartLines {
    pub title: String,
    pub heading: String,
    pub while_trying: String,
    pub lines: Vec<String>,
    pub start: String,
}

/// With no Card of its own to try (`cardless`, tafs cloud's lines), those lines in place of the
/// app's four, which speak of a trial Card.
pub fn start_lines(
    w: &WordBook,
    v: &Version,
    cardless: Option<&[String]>,
) -> Result<StartLines, WordsError> {
    let n = v.n.to_string();
    Ok(StartLines {
        title: w.line("version.try_it")?,
        heading: match v.note.as_ref().filter(|n| !n.is_empty()) {
            Some(note) => w.get(
                "version.try_number_note",
                &[("version", &n), ("note", note)],
            )?,
            None => w.get("version.try_number", &[("version", &n)])?,
        },
        while_trying: w.line("version.while_trying")?,
        lines: match cardless.filter(|l| !l.is_empty()) {
            Some(l) => l.to_vec(),
            None => vec![
                w.get("version.while_you_try.chat", &[("n", &n)])?,
                w.line("version.while_you_try.live_keeps_working")?,
                w.line("version.while_you_try.counts_from_zero")?,
                w.line("version.while_you_try.ends")?,
            ],
        },
        start: w.line("version.start_trying")?,
    })
}

/// `TrialScreen`'s bar and guide: "Trying version 4", "not live", Go back and Install with their
/// asks, and, before its first message, what the trial is and what to try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialLines {
    pub trying: String,
    pub not_live: String,
    pub go_back: String,
    pub go_back_title: String,
    pub go_back_body: String,
    pub install: String,
    pub install_title: String,
    pub install_body: String,
    pub guide: Vec<String>,
    pub guide_foot: String,
}

pub fn trial_lines(w: &WordBook, t: &OpenTrial, name: &str) -> Result<TrialLines, WordsError> {
    let n = t.n.to_string();
    let mut guide = Vec::new();
    if let Some(changed) = t.changed.as_ref().filter(|c| !c.is_empty()) {
        guide.push(w.get("version.guide.whats_new", &[("changed", changed)])?);
    }
    guide.push(match t.try_with.as_ref().filter(|c| !c.is_empty()) {
        Some(with) => w.get("version.guide.try_with", &[("try_with", with)])?,
        None => w.get("version.guide.give_task", &[("name", name)])?,
    });
    let mut foot = vec![w.get("version.guide.keeps_working", &[("name", name)])?];
    if let Some(ends) = &t.ends {
        foot.push(w.get("version.guide.trial_ends", &[("date", &date(w, ends))])?);
    }
    foot.push(w.line("version.guide.install_or_back")?);
    // With no Card of its own, tafs cloud's lines say what it is, in the guide and both asks:
    // the app's own speak of a trial Card there isn't.
    let own = t.lines();
    if let Some(l) = &own {
        guide = l.clone();
    }
    let joined = own.map(|l| l.join("\n"));
    Ok(TrialLines {
        trying: w.get("version.trial.trying", &[("n", &n)])?,
        not_live: w.line("version.not_live_tag")?,
        go_back: w.line("version.go_back")?,
        go_back_title: w.line("version.go_back_title")?,
        go_back_body: match &joined {
            Some(j) => j.clone(),
            None => w.get("version.go_back_body", &[("version", &n), ("taf", name)])?,
        },
        install: w.line("version.install")?,
        install_title: w.get("version.install_title", &[("version", &n)])?,
        install_body: match &joined {
            Some(j) => j.clone(),
            None => w.get("version.install_body", &[("version", &n)])?,
        },
        guide,
        guide_foot: foot.join(" "),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_trial_is_tried_opened_and_installed_at_tafs_clouds_own_paths() {
        assert_eq!(
            try_path("taf 1", 3),
            "/v1/tafs/taf%201/versions/3/try?can=cardless"
        );
        assert_eq!(
            read_try(br#"{"draft":"drf_9"}"#),
            Some(Tried::Draft("drf_9".into()))
        );
        assert_eq!(read_try(br#"{"draft":" "}"#), None);
        assert_eq!(read_try(b"{}"), None);
        assert_eq!(
            open_trial_body(3, Some("drf_9")),
            br#"{"draft":"drf_9","n":3}"#.to_vec()
        );
        assert_eq!(open_trial_body(3, None), br#"{"n":3}"#.to_vec());
        let opened = read_opened(
            br#"{"trial":{"id":"tr1","n":3,"draft":"drf_9","started":"2026-11-23T04:00:00Z","used":"2026-11-23T04:00:00Z"}}"#,
        )
        .unwrap();
        assert_eq!((opened.n, opened.draft.as_str()), (3, "drf_9"));
        assert_eq!(read_opened(b"{}"), None);
        assert_eq!(install_path("t1"), "/v1/tafs/t1/trial/install");
        // None of them is a route the device signs: tafs cloud checks KIFF's draft instead.
        for (m, p) in [
            ("POST", try_path("t1", 3)),
            ("PUT", trial_path("t1")),
            ("POST", install_path("t1")),
        ] {
            assert!(!crate::signed::signed_at_cloud(m, &p), "{m} {p}");
        }
    }

    use super::*;

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    const STATE: &str = r#"{"versions":[
        {"n":1,"note":null,"by":"setup","created":"2026-11-01T09:00:00Z","live":false,"draft":null,
         "trials":[{"started":"2026-11-02T09:00:00Z","ended":"2026-11-03T09:00:00Z","why":"back","calls":3,"held":1,"refused":0}]},
        {"n":2,"note":"Refunds up to €200","by":"auth0|rae","by_words":"By you","created":"2026-11-10T14:05:00Z","live":true,"draft":null},
        {"n":3,"note":"Asks before shipping","by":"auth0|rae","by_words":"By Coach mode","created":"2026-11-16T08:30:00.000Z","live":false,"draft":"drf_3"}],
        "switching":null}"#;

    #[test]
    fn versions_read_as_the_ipad_draws_them() {
        let w = en();
        let s = read_versions(STATE.as_bytes()).unwrap();
        let l = lines(&w, &s, None).unwrap();
        assert_eq!(l.rows.len(), 3);
        // Newest first; the live one marked, and offering nothing.
        assert_eq!(l.rows[0].number, "Version 3");
        assert_eq!(l.rows[1].live.as_deref(), Some("Live now"));
        assert_eq!(l.rows[1].offers, Offers::None);
        assert!(l.rows[0].byline.starts_with("By Coach mode · "));
        assert!(l.rows[0].byline.ends_with(" · brings a new Card"));
        assert_eq!(l.rows[2].tried.len(), 1);
        assert!(l.rows[2].tried[0].starts_with("Tried "));
        assert!(l.rows[2].tried[0].ends_with(" · 3 calls, 1 held · went back"));
        assert!(matches!(
            l.rows[0].offers,
            Offers::TryAndInstall {
                try_open: true,
                install_open: true,
                ..
            }
        ));
        assert_eq!(
            link(&w, Some(&s), None).unwrap(),
            ("Version 2 · live".into(), None)
        );
    }

    fn contract() -> serde_json::Value {
        let full = format!(
            "{}/../../shared/contracts/taf-try-cardless.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(&full).unwrap()).unwrap()
    }

    #[test]
    fn a_version_with_no_card_to_try_is_tried_with_tafs_clouds_lines() {
        let c = contract();
        let tried = read_try(c["answer"]["try"].to_string().as_bytes()).unwrap();
        let Tried::Cardless(words) = tried else {
            panic!("{tried:?}")
        };
        assert_eq!(words.len(), 4);
        assert!(words[0].contains("no Card of its own"));
        // No draft and no `cardless`, or a draft and `cardless`: never taken for one with no Card.
        for body in [
            r#"{"draft":null}"#,
            r#"{"draft":null,"cardless":false,"words":["x"]}"#,
            r#"{"draft":"drf_1","cardless":true}"#,
            r#"{"cardless":"yes"}"#,
        ] {
            assert_eq!(read_try(body.as_bytes()), None, "{body}");
        }
        // The trial it opens: no draft, `cardless`, its lines.
        let t = read_opened(c["answer"]["trial"].to_string().as_bytes()).unwrap();
        assert!(t.cardless && t.card().is_none());
        assert_eq!(t.lines().unwrap(), words);
        // A trial with no draft that doesn't say so, or one with a draft that says it has none,
        // can't be read.
        for trial in [
            r#"{"id":"t","n":2,"draft":"","started":"2026-10-16T12:00:00Z","used":"2026-10-16T12:00:00Z"}"#,
            r#"{"id":"t","n":2,"draft":"drf_1","cardless":true,"started":"2026-10-16T12:00:00Z","used":"2026-10-16T12:00:00Z"}"#,
        ] {
            let body = format!(r#"{{"trial":{trial}}}"#);
            assert_eq!(read_opened(body.as_bytes()), None, "{trial}");
            assert_eq!(read_trial(body.as_bytes()), None, "{trial}");
        }
        // Its sheet, bar, guide and asks say tafs cloud's lines, never the app's about a trial
        // Card.
        let w = en();
        let l = trial_lines(&w, &t, "Rae").unwrap();
        assert_eq!(l.guide, words);
        assert_eq!(l.install_body, words.join("\n"));
        assert_eq!(l.go_back_body, words.join("\n"));
        let v = Version {
            n: 2,
            note: None,
            by: None,
            by_words: None,
            created: t.started,
            live: false,
            draft: None,
            trials: None,
            declined: false,
            declined_words: None,
        };
        assert_eq!(start_lines(&w, &v, Some(&words)).unwrap().lines, words);
        assert_eq!(start_lines(&w, &v, None).unwrap().lines.len(), 4);
        assert_ne!(start_lines(&w, &v, None).unwrap().lines, words);
    }

    #[test]
    fn a_switch_names_the_card_it_waits_on_or_none() {
        assert_eq!(ready_path("t 1", 4), "/v1/tafs/t%201/versions/4/ready");
        assert_eq!(switch_path("t 1", 4), "/v1/tafs/t%201/versions/4/switch");
        assert_eq!(live_path("t 1", 4), "/v1/tafs/t%201/versions/4/live");
        assert_eq!(
            read_switch(br#"{"switching":{"n":4,"draft":"drf_4","at":"2026-11-01T09:00:00Z"}}"#),
            Some(Some("drf_4".into()))
        );
        assert_eq!(
            read_switch(br#"{"switching":{"n":4,"draft":null,"at":"2026-11-01T09:00:00Z"}}"#),
            Some(None)
        );
        assert_eq!(read_switch(b"{}"), None);
        assert_eq!(
            switch_body(),
            br#"{"redraft":false,"stop_blocking":false}"#.to_vec()
        );
    }

    #[test]
    fn an_open_trial_closes_the_others() {
        let w = en();
        let s = read_versions(STATE.as_bytes()).unwrap();
        let t = read_trial(
            br#"{"trial":{"id":"tr1","n":3,"draft":"drf_t","session":"sess_t","started":"2026-11-16T09:00:00Z","used":"2026-11-16T10:00:00Z","changed":"It asks before shipping","try":"Ship order 4410"}}"#,
        )
        .unwrap()
        .unwrap();
        let l = lines(&w, &s, Some(&t)).unwrap();
        assert_eq!(l.rows[0].trying.as_deref(), Some("Trying"));
        assert_eq!(l.rows[0].offers, Offers::Resume("Resume the trial".into()));
        assert!(matches!(
            l.rows[2].offers,
            Offers::TryAndInstall {
                try_open: false,
                install_open: false,
                ..
            }
        ));
        assert_eq!(
            link(&w, Some(&s), Some(&t)).unwrap().1.as_deref(),
            Some("Trying v3 · Resume")
        );
        let g = trial_lines(&w, &t, "Rae").unwrap();
        assert_eq!(g.trying, "Trying version 3");
        assert_eq!(
            g.guide,
            [
                "What's new: It asks before shipping",
                "Try it with: Ship order 4410"
            ]
        );
        assert_eq!(read_trial(br#"{"trial":null}"#), Some(None));
        assert_eq!(read_trial(b"[]"), None);
    }

    /// The yes is counted before tafs cloud has installed anything: a read that's too early says nothing yet, and is made again.
    #[test]
    fn what_came_of_a_yes_is_read_until_the_versions_say_it() {
        let mut s = read_versions(STATE.as_bytes()).unwrap();
        let live = s.versions.iter().find(|v| v.live).unwrap().n;
        let n = s.versions.iter().find(|v| !v.live).unwrap().n;
        let switch = |n, draft: Option<&str>| {
            Some(Switching {
                n,
                draft: draft.map(String::from),
                at: Utc::now(),
            })
        };
        // Under way with no Card to wait for, or another version's: read again, and nothing is claimed.
        for sw in [switch(n, None), switch(live, Some("drf_1"))] {
            s.switching = sw;
            assert!(!s.came_of_yes(n, false) && !s.not_live(n, false) && !s.not_live(n, true));
        }
        // It waits for its Card: that's what the first yes comes to, and not the second.
        s.switching = switch(n, Some("drf_3"));
        assert!(s.came_of_yes(n, false));
        assert!(!s.not_live(n, false));
        // After the second, the same Card waiting still is a yes that didn't go through.
        assert!(!s.came_of_yes(n, true) && s.not_live(n, true));
        // Nothing under way, and it isn't live: refused after the yes, once the looks are over.
        s.switching = None;
        assert!(!s.came_of_yes(n, false) && s.not_live(n, false));
        for card_asked in [false, true] {
            assert!(s.came_of_yes(live, card_asked) && !s.not_live(live, card_asked));
        }
    }

    #[test]
    fn a_switch_under_way_waits() {
        let w = en();
        let mut s = read_versions(STATE.as_bytes()).unwrap();
        s.switching = Some(Switching {
            n: 3,
            draft: Some("drf_3".into()),
            at: Utc::now(),
        });
        let l = lines(&w, &s, None).unwrap();
        let sw = l.switching.as_ref().unwrap();
        assert_eq!(sw.title, "Installing version 3");
        assert_eq!(sw.finish.as_deref(), Some("Finish"));
        // Only the version being switched to may be installed meanwhile.
        assert!(matches!(
            l.rows[2].offers,
            Offers::TryAndInstall {
                install_open: false,
                ..
            }
        ));
        // That one waits for its Card, which Finish asks for: asked again, the version's own yes would change nothing.
        let install_open = |l: &VersionsLines| match l.rows[0].offers {
            Offers::TryAndInstall { install_open, .. } => install_open,
            _ => panic!("no install offered"),
        };
        assert_eq!(s.switching.as_ref().unwrap().card(), Some("drf_3"));
        assert!(!install_open(&l));
        // With no Card to wait for, the version's own yes is the whole of it.
        for draft in [None, Some(String::new()), Some(" ".into())] {
            s.switching.as_mut().unwrap().draft = draft;
            assert_eq!(s.switching.as_ref().unwrap().card(), None);
            assert!(install_open(&lines(&w, &s, None).unwrap()));
        }
        let none = read_versions(br#"{"versions":[],"switching":null}"#).unwrap();
        assert!(lines(&w, &none, None).unwrap().first_only.is_some());
        assert_eq!(cancel_switch_path("t 1"), "/v1/tafs/t%201/switching");
        for p in [trial_conversation_path("t1"), trial_messages_path("t1")] {
            assert!(!crate::signed::signed_at_cloud("POST", &p), "{p}");
        }
    }

    /// What `readyForItsYes` answers at tafs cloud, and what isn't an answer of its.
    #[test]
    fn a_version_is_ready_with_its_draft_or_with_its_card_as_it_stands() {
        let r = |s: &str| read_ready(s.as_bytes());
        assert_eq!(
            r(r#"{"together":true,"draft":"adr_1","version":"v7"}"#),
            Some(Ready::Draft("adr_1".into()))
        );
        assert_eq!(r(r#"{"together":false}"#), Some(Ready::NoneToSign));
        for unread in [
            "{}",
            "[]",
            "nope",
            r#"{"together":true,"draft":" "}"#,
            r#"{"together":true,"draft":7}"#,
            r#"{"draft":"adr_1"}"#,
        ] {
            assert_eq!(r(unread), None, "{unread}");
        }
    }

    /// Attack: "Unchanged" over a version whose own new Card has its yes already, so that only the version is left to finish.
    /// tafs cloud's answer names no draft for it, nor for a version that brings none.
    #[test]
    fn nothing_left_to_sign_isnt_nothing_changed() {
        let none = read_ready(br#"{"together":false}"#).unwrap();
        assert_eq!(none.shown(None), None, "it brings no Card");
        assert_eq!(none.shown(Some(" ")), None);
        assert_eq!(none.shown(Some("adr_1")).as_deref(), Some("adr_1"));
        let draft = read_ready(br#"{"together":true,"draft":"adr_2","version":"v7"}"#).unwrap();
        assert_eq!(draft.shown(Some("adr_1")).as_deref(), Some("adr_2"));
        assert_eq!(draft.shown(None).as_deref(), Some("adr_2"));
    }

    /// Attack: after the version's yes the phone is asked by itself for a Card that nobody read here, for another version of it, or
    /// for one that has its answer.
    #[test]
    fn a_card_is_asked_for_by_itself_only_when_its_the_very_one_that_was_read() {
        let d = |id: &str, version: &str, status: &str| {
            crate::drafts::AgentDraft::read(
                format!(
                    r#"{{"id":"{id}","agent_id":"a","status":"{status}","version":"{version}"}}"#
                )
                .as_bytes(),
            )
            .unwrap()
        };
        let read = Agreed {
            n: 3,
            draft: "adr_1".into(),
            version: "v7".into(),
        };
        assert!(read.still_asks(3, &d("adr_1", "v7", "draft")));
        assert!(!read.still_asks(4, &d("adr_1", "v7", "draft")));
        assert!(!read.still_asks(3, &d("adr_2", "v7", "draft")));
        assert!(!read.still_asks(3, &d("adr_1", "v8", "draft")));
        for answered in [
            "confirming",
            "confirmed",
            "claimed",
            "discarding",
            "discarded",
            "failed",
        ] {
            assert!(
                !read.still_asks(3, &d("adr_1", "v7", answered)),
                "{answered}"
            );
        }
    }

    fn served(name: &str) -> Vec<u8> {
        let path = format!(
            "{}/../../shared/contracts/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        serde_json::to_vec(&v["answer"]).unwrap()
    }

    /// A version its person said no to, as tafs cloud lists it: its word stands, and there's nothing to press.
    #[test]
    fn a_declined_version_says_so_and_offers_nothing() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let declined = read_versions(&served("taf-versions-declined.json")).unwrap();
        let row = |s: &VersionState, n: i64| {
            let l = lines(&w, s, None).unwrap();
            l.rows.into_iter().find(|r| r.n == n).unwrap().offers
        };
        assert_eq!(row(&declined, 2), Offers::Declined("Declined".into()));
        assert!(!declined.waits(2));
        // The same version before the no: it can be tried, installed and declined; the live one offers nothing.
        let mut waiting = read_versions(&served("taf-versions.json")).unwrap();
        assert!(waiting.waits(2) && !waiting.waits(1) && !waiting.waits(9));
        match row(&waiting, 2) {
            Offers::TryAndInstall { decline, .. } => {
                assert_eq!(decline.as_deref(), Some("Decline"))
            }
            other => panic!("{other:?}"),
        }
        // And said at once from the no's own answer, whatever the read after it does.
        let no = read_declined(2, &served("version-declined.json")).unwrap();
        waiting.declined(&no);
        assert_eq!(row(&waiting, 2), Offers::Declined("Declined".into()));
        assert!(!waiting.versions[0].declined);
    }

    /// Attack: a no to an older version than the live one, to one that ran, to one being switched to, or taken from an answer that
    /// doesn't name it.
    #[test]
    /// Attack: a version's note that turns its words around with a direction mark, or shows nothing but marks, is drawn as
    /// sent above an install's yes. Read once, it's drawn as KIFF's lines, and marks alone are no note.
    fn a_versions_note_is_drawn_as_kiffs_lines_and_marks_alone_are_no_note() {
        let note = |said: &str| {
            let body = format!(
                r#"{{"versions":[{{"n":2,"created":"2026-10-20T09:00:00Z","live":false,"note":{said}}}]}}"#
            );
            read_versions(body.as_bytes()).unwrap().versions[0]
                .note
                .clone()
        };
        assert_eq!(note(r#""\u200b\u202e""#), None);
        assert_eq!(note(r#""  ""#), None);
        assert_eq!(note(r#""""#), None);
        assert_eq!(note("null"), None);
        assert_eq!(
            note(r#""Refunds\u202e up to 30""#).as_deref(),
            Some("Refunds up to 30")
        );
        assert_eq!(
            note(r#""Line one\r\nLine two""#).as_deref(),
            Some("Line one\nLine two")
        );
        // A note left out reads as none, as before.
        let body = r#"{"versions":[{"n":1,"created":"2026-10-20T09:00:00Z","live":true}]}"#;
        assert_eq!(
            read_versions(body.as_bytes()).unwrap().versions[0].note,
            None
        );
    }

    #[test]
    fn only_a_version_that_waits_takes_a_no() {
        let v = |n: i64, live: bool, why: &str| {
            let trials = if why.is_empty() {
                "[]".to_string()
            } else {
                format!(
                    r#"[{{"started":"2026-12-01T09:00:00Z","ended":"2026-12-01T10:00:00Z","why":"{why}","calls":0,"held":0,"refused":0}}]"#
                )
            };
            format!(
                r#"{{"n":{n},"created":"2026-12-01T09:00:00Z","live":{live},"trials":{trials}}}"#
            )
        };
        let state = |rows: &[String], switching: &str| {
            let body = format!(
                r#"{{"versions":[{}],"switching":{switching}}}"#,
                rows.join(",")
            );
            read_versions(body.as_bytes()).unwrap()
        };
        let s = state(
            &[
                v(1, false, ""),
                v(2, true, ""),
                v(3, false, "back"),
                v(4, false, ""),
            ],
            "null",
        );
        assert!(!s.waits(1) && !s.waits(2) && s.waits(3) && s.waits(4));
        let went_back = state(
            &[v(1, true, ""), v(2, false, "installed"), v(3, false, "")],
            "null",
        );
        assert!(!went_back.waits(2) && went_back.waits(3));
        let switching = r#"{"n":3,"at":"2026-12-01T09:00:00Z"}"#;
        assert!(!state(&[v(1, true, ""), v(3, false, "")], switching).waits(3));
        for no in [
            r#"{"declined":[2],"words":"Declined"}"#,
            r#"{"declined":[]}"#,
            "{}",
            r#"{"words":"Declined"}"#,
        ] {
            assert_eq!(read_declined(3, no.as_bytes()), None, "{no}");
        }
        let both = read_declined(3, br#"{"declined":[2,3],"words":" "}"#).unwrap();
        assert_eq!((both.versions, both.words), (vec![2, 3], None));
    }
}
