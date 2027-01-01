//! What Coach's screen draws (`SetupChatView` at a regular width, read only): the plan pinned
//! above the thread, the owner's and Coach's messages, each card by its kind
//! (`SetupComponentView`, `SetupApproval`, `QuestionsCard`, `DriveCard`), the drives that ended,
//! and how the tasks Coach handed out went. Every word is the card's, tafs cloud's, or the app's
//! at the pin. This computer answers nothing: where a card's buttons would be, an approval or a
//! sign-in says that it can't approve here (`ApprovalGate`), and the other cards' answers are
//! drawn dimmed.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};

use crate::approval::{self, Gate, NotReady};
use crate::coach::{
    vendor_words, Answer, ChatMessage, Component, From, HandOver, Improvement, Item, Kind,
    MessageKind, SetupThread, ShownComponent, Work,
};
use crate::drafts::AgentDraft;
use crate::sidebar::Mode;
use crate::words::{WordBook, WordsError};

/// A colour of the theme a line is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ink,
    Soft,
    Dim,
    Ok,
    No,
    Amber,
    /// The panel's own edge, the line colour.
    Line,
}

/// The mark before an answered card's line (`OutcomeLine.mark`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Check,
    Minus,
    Below,
    /// `xmark.circle.fill`: a call refused or not done.
    Cross,
    /// `clock.fill`: sent, waiting for the app.
    Clock,
    /// `questionmark.circle.fill`: its outcome unknown.
    Question,
}

/// An answered card, folded to one line (`OutcomeLine`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub text: String,
    pub tone: Tone,
    pub mark: Mark,
    /// A tap opens the card again.
    pub more: bool,
    /// What a screen reader says opening it does.
    pub hint: Option<String>,
}

/// A step's outcome in a message's work (`AppModel.LiveStep.Status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Done,
    Error,
    NotMade,
    /// KIFF held the call for the owner, while the answer streams.
    Held,
    /// Still running, while the answer streams, behind the step the live line names.
    Running,
}

/// One row of a message's work (`WorkLog.Row`), in its past words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRow {
    pub words: String,
    pub status: StepStatus,
    /// "not made · read first", or how many tries.
    pub note: Option<String>,
}

/// A finished answer's work, folded (`WorkSummary`): "Worked for 12 s ›", which opens its steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkLines {
    pub summary: String,
    pub accessible: String,
    pub shows: String,
    pub hides: String,
    pub steps: Vec<StepRow>,
}

/// A questions card's question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionLines {
    pub title: String,
    /// Its own-answer field's label for a screen reader (`ownAnswerTo`).
    pub own_answer_to: String,
    /// Each choice's label and its line under it.
    pub options: Vec<(String, Option<String>)>,
    pub note: Option<String>,
}

/// A plan step's state, for its mark (`StepMark`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub status: String,
    pub label: String,
    /// What a screen reader says for its mark.
    pub mark_words: String,
}

/// The plan, pinned above the thread (`SetupPlan`): folded to the step in progress until opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanLines {
    pub progress: String,
    /// The step it's at, or the plan's title, folded.
    pub now: PlanStep,
    pub steps: Vec<PlanStep>,
    pub shows: String,
    pub folds: String,
}

/// An approval (`SetupApproval`), read only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalLines {
    /// Answered, or replaced by a newer request: folded to this line until opened.
    pub folded: Option<Outcome>,
    /// Fold, once opened from its line.
    pub fold: Option<String>,
    pub eyebrow: String,
    pub eyebrow_tone: Tone,
    pub stroke: Tone,
    /// tafs cloud's line that the connection is already done.
    pub done: Option<String>,
    /// The card's own words: what this computer has of the request, planque's not being read.
    pub title: Option<String>,
    pub text: Option<String>,
    /// tafs cloud's words for a Card approved next.
    pub card_next: Option<String>,
    /// tafs cloud's words for the Card signed now, drawn above it and outside it
    /// (`card_now_words`).
    pub card_now: Option<String>,
    /// tafs cloud's `wider.words`, above where the buttons go.
    pub wider: Option<String>,
    /// A newer request is below.
    pub replaced: Option<String>,
    /// It didn't go through, and why.
    pub failed: Option<String>,
    /// Why this computer can't approve, in the buttons' place.
    pub gate: Option<NotReady>,
    /// What there is to approve isn't read yet ([`unread`]): said in the gate's place where the phone can be asked.
    pub unread: Option<String>,
    /// The read of what isn't here has failed ([`unread_failed`]): the card says so at once, and not after a minute.
    pub unread_failed: bool,
    /// Approve, for the Card's step on this computer's security key (`setup_approval`): the
    /// connection is made, the Card comes next and its draft is read. In the gate's place.
    pub approve: Option<CardApprove>,
    /// KIFF's draft of the taf's Card, as far as it's read.
    pub draft: Option<DraftShown>,
    /// What was approved, under the folded line: the signed Card's lines, as KIFF has them.
    pub signed_lines: Vec<String>,
    /// Asking for it anew, beside the line of a request that ended with nothing after it: tafs cloud's button, and the words it sends
    /// as the person's own.
    pub ask_again: Option<crate::coach::AskAgain>,
    /// planque's grant connected, or signed in and reading what the vendor offers: its one line,
    /// in place of the request.
    pub connected: Option<String>,
    /// planque's request, while it waits: its words, its terms and KIFF's words for its profile.
    pub request: Option<Box<RequestShown>>,
    /// Setup's reads asked again on a connected grant, while the re-ask waits: what Setup's read
    /// Card may do, by kind, from KIFF's preview, with no pick offered here. "It only reads" is
    /// said on the phone's approval (`tool_kinds::lines_on_phone`).
    pub setup_reads: Option<crate::tool_kinds::KindLines>,
    /// KIFF's preview for that re-ask wasn't read: why, in its place, with Try again.
    pub setup_reads_not_read: Option<SetupReadsNotRead>,
    /// Decline, beside where Approve would be, while the card asks.
    pub decline: Option<Refuse>,
    /// The phone asked for the connection's approve (3.1), in the gate's place for a session that
    /// may ask its phone: planque's approve of the card's grant, with the body this computer showed.
    pub phone_ask: Option<GrantAsk>,
    /// A sign-in that gives nothing by itself, opened here by a tap in the phone's place ([`crate::sign_in_tap`]).
    pub tap: Option<crate::sign_in_tap::Tap>,
    /// The taf's own Card, for the phone to sign where no key here does: offered as `approve` is, on
    /// a draft that holds a Card and none of the person's own kinds (the phone signs it as drafted).
    pub card_on_phone: Option<CardApprove>,
}

/// A connection's approve asked of the phone (3.1, the Mac's and Windows' `PhoneGrantAsk`): the
/// card's grant and the approve's body, the digest this computer rebuilt and, for a grant with a
/// profile, the profile's own hash (`asks::grant_approve_body`). The phone reads the grant itself,
/// shows it and adds its words' hash when it signs; the path names the session's own account,
/// which only the app knows (`asks::grant_approve_path`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantAsk {
    pub grant: String,
    pub body: Vec<u8>,
    /// Which of planque's grant routes it asks (`crate::asks::is_grant_approve`).
    pub route: GrantAskRoute,
}

/// planque's grant route an ask names: its approve; its fresh sign-in (`connect-fresh`, `crate::fresh_moves::ready`), for a
/// connection that signed out and comes back only by a new sign-in; or the yes over the account that sign-in landed on
/// (`connect-landed`, `crate::fresh_landed::ready`). The last two are asked only with the grant read again inside the ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantAskRoute {
    Approve,
    Fresh,
    Landed,
}

/// The ask a connection's card gives (3.1): only for an approval waiting on the person, not
/// replaced, with no taf's Card or with one tafs cloud says is approved next (the phone's approve
/// connects the app only; the Card is then asked by itself, `card_on_phone`), whose grant planque lists with the digest this computer rebuilt, not connected
/// and not a re-ask of Setup's reads. The grant is a request nobody answered yet, holding no sign-in
/// (`awaits_approve`), and drives no browser but planque's hosted one: the owner's own Chrome is
/// approved on the phone's own card, and a browser that doesn't read is never asked. None for
/// anything else, and none KIFF wouldn't take.
fn grant_ask(
    c: &Component,
    waits: bool,
    grant: Option<&crate::connections::Grant>,
    draft: Option<&AgentDraft>,
) -> Option<GrantAsk> {
    // A draft that names its connections is asked with them, as one card, and one that isn't read may be such a draft.
    let alone = c.draft.is_none() || draft.is_some_and(|d| d.connections.is_empty());
    let g = grant.filter(|g| {
        waits
            && alone
            // Waiting on the app and not on the person: there's nothing to approve.
            && c.waits.as_deref().is_none_or(|w| w == "owner")
            && (c.draft.is_none() || c.signs.as_ref().is_some_and(|s| s.card_next()))
            && c.grant.as_deref() == Some(g.id.as_str())
            && g.awaits_approve()
            && matches!(
                g.request.browser,
                crate::connections::Browser::None | crate::connections::Browser::Hosted
            )
            && g.setup_reads_ask.is_none()
            && g.digest_matches
    })?;
    let profile = match &g.profile {
        Some(p) => Some(crate::jcs::digest(p).ok()?),
        None => None,
    };
    let body = crate::asks::grant_approve_body(&g.digest, profile.as_deref())?;
    crate::asks::is_grant_id(&g.id).then(|| GrantAsk {
        grant: g.id.clone(),
        body,
        route: GrantAskRoute::Approve,
    })
}

impl CoachLines {
    /// The requests drawn as not read yet ([`ApprovalLines::unread`]).
    pub fn unread(&self) -> Vec<&str> {
        self.lines
            .iter()
            .filter_map(|l| match l {
                Line::Card { card, .. } => match card {
                    Card::Approval(a) => a.unread.as_deref(),
                    Card::SignIn(s) => s.unread.as_deref(),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}

/// A waiting card whose request isn't read: the connection it names isn't in planque's list, KIFF's draft isn't here, or
/// tafs cloud sent it without saying what a yes would sign. It isn't a computer that can't approve, so the card says that
/// it's reading, then that it couldn't. Answers what tells this request from another's: a component's id is used again in
/// the next conversation. One that waits on its app, not on the person, has nothing to read.
fn unread(c: &Component, grant: bool, draft: bool) -> Option<String> {
    let waits_on_app = c.waits.as_deref().is_some_and(|w| w != "owner");
    let named = |id: &Option<String>| nonblank(id.as_deref());
    let (g, d) = (named(&c.grant), named(&c.draft));
    let missing = (g.is_some() && !grant)
        || (d.is_some() && !draft)
        || (g.is_none() && d.is_none())
        || (c.kind == Kind::Approval && c.signs.is_none());
    (!waits_on_app && missing).then(|| {
        format!(
            "{}/{}/{}",
            c.id,
            g.unwrap_or_default(),
            d.unwrap_or_default()
        )
    })
}

/// Whether the read of a part that a waiting card lacks has failed: planque's list, or KIFF's draft. There's nothing left to
/// wait for then, so the card says that it couldn't be read, with Try again, and never that it's reading.
fn unread_failed(c: &Component, grant: bool, draft: bool, drafts: &Drafts) -> bool {
    let d = nonblank(c.draft.as_deref());
    let list = nonblank(c.grant.as_deref()).is_some() && !grant && drafts.grants_failed;
    list || !draft && d.is_some_and(|d| drafts.errors.contains_key(&d.to_string()))
}

impl ApprovalLines {
    /// Whether the line that says the request is being read, or couldn't be, stands for its draft too: KIFF's draft isn't
    /// here, and nothing on the card can be approved. Two lines for one fault had two Try agains, one of which read half.
    pub fn one_line(&self, c: &crate::coach_send::Conversation) -> bool {
        let draft = self.unread.as_deref().and_then(unread_draft);
        draft.is_some_and(|d| !c.drafts.contains_key(d))
            && self.approve.is_none()
            && self.phone_ask.is_none()
            && self.card_on_phone.is_none()
    }
}

/// The draft that an unread request names ([`unread`]).
fn unread_draft(request: &str) -> Option<&str> {
    request
        .rsplit_once('/')
        .map(|(_, d)| d)
        .filter(|d| !d.is_empty())
}

/// Somebody pressed Try again on `request`: what failed before is no answer to the read that begins now.
pub fn read_anew(c: &mut crate::coach_send::Conversation, request: &str) {
    c.grants_failed = false;
    if let Some(d) = unread_draft(request) {
        c.draft_errors.remove(d);
    }
}

/// Why an unread request's draft isn't here, in KIFF's words or the network's, as its read last ended. None while no read of
/// it failed.
pub fn unread_why(c: &crate::coach_send::Conversation, request: &str) -> Option<String> {
    c.draft_errors.get(unread_draft(request)?).cloned()
}

/// A re-ask's preview of Setup's read Card that KIFF wouldn't give: its reason, as a draft read's
/// is said, and Try again, which reads `grant`'s preview again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupReadsNotRead {
    pub grant: String,
    pub why: String,
    pub try_again: String,
}

/// Approve on an approval card's Card step: the card it approves, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardApprove {
    pub id: String,
    pub words: String,
    /// KIFF's draft it approves, at the version drawn.
    pub draft: String,
    pub version: String,
}

/// An approval's request as planque has it (`SetupApproval`'s grant): what the owner reads before
/// approving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestShown {
    /// planque's words for it, in the owner's language.
    pub text: String,
    /// The exact terms, folded under Details.
    pub terms: Vec<String>,
    pub details: String,
    /// The connection's profile, whose words KIFF gives (`ProfileWordsView`).
    pub profile: Option<serde_json::Value>,
    /// Its digest isn't what it covers: it can't be approved.
    pub mismatch: Option<String>,
}

/// The taf's Card on an approval (`SetupApproval`): KIFF's draft as it reads, or why it isn't
/// drawn yet.
#[derive(Debug, Clone, PartialEq, Eq)]
// One for each approval drawn, and never many: its size is nothing to save.
#[allow(clippy::large_enum_variant)]
pub enum DraftShown {
    /// The Card's lines under its title, or, as the one approved next, under tafs cloud's words
    /// for it and dimmed.
    Card {
        title: Option<crate::drafts::Heading>,
        next_words: Option<String>,
        lines: Vec<String>,
        /// What this taf may do, by kind, under the Card being approved (`tool_kinds`): none for
        /// the one approved next, and none when KIFF sent no class for its grants.
        kinds: Option<crate::tool_kinds::KindLines>,
        /// KIFF's id for the draft, whose picks "It only reads" changes.
        draft: String,
        /// Its version as drawn: what Approve is for, and no other (`card_step`).
        version: String,
        /// What the taf may do for this job, by category, when KIFF serves the draft's lines
        /// (design/card-lines.md): drawn in place of `lines`. None from a draft with none.
        may_do: Option<MayDoShown>,
        /// Coach's own tools, which the same yes gives (design/coachs-tools-with-the-job.md): only where this computer's key
        /// gives it, since the phone reads and signs its own list.
        coach: Option<crate::drafts::CoachOffer>,
    },
    /// KIFF wouldn't give it: its reason, and Try again, which reads draft `id` again.
    NotRead {
        id: String,
        why: String,
        try_again: String,
    },
    /// Not read yet.
    Reading(String),
}

/// What a taf may do for this job (`MayDoLinesView`, design/card-lines-apple-mockup): the heading,
/// the groups that have a line in the approval's order, each line in KIFF's words, what KIFF folds
/// under Details, and the line that the approval is the agreement, right above Approve. Every
/// word is KIFF's or the shared words: none is this app's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayDoShown {
    pub heading: String,
    pub groups: Vec<MayDoGroupShown>,
    /// "Details", and under it, on the same card, every line KIFF folds, word for word, then the names of the other
    /// lines' categories, each once and none of what it can't do.
    pub details: Option<(String, Vec<String>)>,
    pub one_approval: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayDoGroupShown {
    pub group: crate::drafts::MayDoGroup,
    pub title: String,
    pub lines: Vec<MayDoLineShown>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayDoLineShown {
    pub words: String,
    /// KIFF's category id, for the line's name in the accessibility tree.
    pub category: String,
    /// What it says in sight, each part on a line of its own: its terms but the folded, or the line whole.
    pub parts: Vec<String>,
}

/// The categories whose name says more than their line does, each in the shared words (`card.category.<id>`). "Unclear"
/// and "Change, send or data leaving" only repeat theirs, and an id KIFF adds later has no name here.
const MAY_DO_CATEGORIES: [&str; 7] = [
    "read", "search", "change", "send", "identity", "data_out", "money",
];

/// A draft's lines as the approval draws them; none when it has none.
pub fn may_do_shown(
    w: &WordBook,
    lines: &[crate::drafts::MayDoLine],
) -> Result<Option<MayDoShown>, WordsError> {
    use crate::drafts::MayDoGroup;
    if lines.is_empty() {
        return Ok(None);
    }
    // Were every line folded, the card would say nothing before a yes: then none is.
    let fold = lines.iter().any(|l| !l.folded);
    let mut groups = vec![];
    let (mut folded, mut terms, mut names): (Vec<String>, Vec<String>, Vec<String>) =
        (vec![], vec![], vec![]);
    for g in MayDoGroup::ORDER {
        let mut shown = vec![];
        for l in lines.iter().filter(|l| l.group == g) {
            if fold && l.folded {
                folded.push(l.words.clone());
                continue;
            }
            // A line's terms under Details: those KIFF folds, unless that's all of them, as with a card's lines.
            let all_folded = l.terms.iter().all(|t| t.folded);
            let parts = if all_folded {
                vec![l.words.clone()]
            } else {
                terms.extend(l.terms.iter().filter(|t| t.folded).map(|t| t.words.clone()));
                l.terms
                    .iter()
                    .filter(|t| !t.folded)
                    .map(|t| t.words.clone())
                    .collect()
            };
            shown.push(MayDoLineShown {
                words: l.words.clone(),
                category: l.category.clone(),
                parts,
            });
            // A name alone would read as something it may do: none from what it can't.
            if g != MayDoGroup::Cant && MAY_DO_CATEGORIES.contains(&l.category.as_str()) {
                let name = w.line(&format!("card.category.{}", l.category))?;
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        if !shown.is_empty() {
            groups.push(MayDoGroupShown {
                group: g,
                title: w.line(&format!("may_do.{}", g.id()))?,
                lines: shown,
            });
        }
    }
    Ok(Some(MayDoShown {
        heading: w.line("may_do.heading")?,
        groups,
        details: {
            folded.append(&mut terms);
            folded.append(&mut names);
            if folded.is_empty() {
                None
            } else {
                Some((w.line("common.details")?, folded))
            }
        },
        one_approval: w.line("may_do.one_approval")?,
    }))
}

/// KIFF's drafts as this computer read them, and why one wasn't (`setupDrafts`,
/// `setupDraftErrors`).
#[derive(Clone, Copy)]
pub struct Drafts<'a> {
    pub read: &'a HashMap<String, AgentDraft>,
    pub errors: &'a HashMap<String, String>,
    /// planque's grants, once read (`AppModel.grants`): None until then.
    pub grants: Option<&'a [crate::connections::Grant]>,
    /// planque's list couldn't be read, the last time it was asked for.
    pub grants_failed: bool,
    /// Each dial card's taf's dial, by tafs cloud's id, as read.
    pub knobs: Option<&'a HashMap<String, crate::knob::Knob>>,
    /// Why one of them couldn't be read, by the same id.
    pub knob_errors: Option<&'a HashMap<String, String>>,
    /// The versions of each taf that a card names, by tafs cloud's id, as read.
    pub versions: Option<&'a HashMap<String, crate::versions::VersionState>>,
    /// This computer approves with its security key: an approval's Card step is offered here.
    pub key_approves: bool,
    /// The card whose Card step is being approved now.
    pub approving: Option<&'a str>,
    /// The person's kinds and KIFF's previews for them, by draft id and version (`kindPicks`,
    /// `kindPreviews`): None where there are none to draw.
    pub kinds: Option<&'a crate::coach_send::Conversation>,
}

impl<'a> Drafts<'a> {
    /// The draft a card names, as read.
    pub fn of(&self, c: &Component) -> Option<&'a AgentDraft> {
        c.draft.as_deref().and_then(|d| self.read.get(d))
    }
}

/// A vendor's sign-in (`SetupComponentView.signIn`), read only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInLines {
    pub eyebrow: String,
    pub eyebrow_tone: Tone,
    pub stroke: Tone,
    pub title: String,
    pub failed: Option<String>,
    pub note: String,
    pub wider: Option<String>,
    pub gate: Option<NotReady>,
    /// As an approval's ([`ApprovalLines::unread`]).
    pub unread: Option<String>,
    pub unread_failed: bool,
    /// The connection's approve, asked of the phone in the gate's place where this session may ask it: a sign-in starts
    /// with an approval, and only the device that approved may finish it, so the phone approves and signs in there.
    pub phone_ask: Option<GrantAsk>,
    /// A sign-in that gives nothing by itself, opened here by a tap in the phone's place ([`crate::sign_in_tap`]).
    pub tap: Option<crate::sign_in_tap::Tap>,
    /// Not now, in tafs cloud's words where it gives some.
    pub not_now: Option<Refuse>,
}

/// A card's refusal, answered here as data (`answerCard`): the card's id, the button's words, and
/// the answer it sends ("declined", "not now"). It grants nothing, as on the iPad, where it sits
/// outside `ApprovalGate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refuse {
    pub kind: Kind,
    pub id: String,
    pub words: String,
    pub answer: &'static str,
}

/// A result: a new taf handed over, or an improvement's new version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultLines {
    pub eyebrow: String,
    pub text: String,
    /// An improvement's note, or the tools a new taf has, in words.
    pub detail: Option<String>,
    /// tafs cloud's words when the taf was made with no plan, and where a plan is chosen.
    pub plan_needed: Option<(String, String)>,
    /// The taf's page, once listed: its button's words and the taf's key.
    pub open: Option<(String, String)>,
    /// What stands where the button would, each in its colour.
    pub lines: Vec<(String, Tone)>,
    /// The new version is being made: its button, dimmed.
    pub preparing: Option<String>,
    /// The new version, made, of a taf listed here: its button's words ("See version 3"), and
    /// the taf's key and name, whose Versions it opens.
    pub see_version: Option<(String, String, String)>,
    /// Decline, while that version waits for its person's answer.
    pub decline: Option<VersionYes>,
}

/// A card, by its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Card {
    /// Coach's dial card (`KnobDraftCard`).
    Knob(KnobLines),
    /// A notice. Served with KIFF's rows (kiff/tafs docs/coach.md, "The notice's rows"), its text
    /// is only the lead-in, and `card_title` with `rows` (each rule's heading and KIFF's lines for
    /// each Card under it) are what's agreed to; empty when none are drawn.
    Notice {
        title: Option<String>,
        text: String,
        tone: Tone,
        card_title: Option<String>,
        rows: Vec<crate::coach::RuleRows>,
    },
    Outcome(Outcome),
    /// A confirm's question and its choices, each its label and the value sent. One that agrees
    /// to rules not drawn above it offers no Agree: `unseen` is the line that says the rules
    /// didn't come through, drawn with Try again, and its other choices stay.
    ///
    /// `rows_digest` is the digest of the notice's KIFF rows drawn above it, which its Agree sends.
    Confirm {
        id: String,
        text: String,
        options: Vec<(String, String)>,
        unseen: Option<String>,
        rows_digest: Option<String>,
    },
    /// A questions card as it waits (`QuestionsCard`): what the owner picks is the app's to
    /// keep, so the card carries its questions as Coach sent them.
    Questions {
        id: String,
        text: Option<String>,
        eyebrow: String,
        count: String,
        questions: Vec<QuestionLines>,
        asked: Vec<crate::coach::Question>,
        something_else: String,
        own_answer: String,
        send: String,
        chat_about: String,
        talking: String,
        show_again: String,
    },
    Approval(Box<ApprovalLines>),
    SignIn(SignInLines),
    /// A sign-in whose request ended: its line, and the server's button that asks for it anew, where there's one.
    Ended {
        line: Outcome,
        again: Option<crate::coach::AskAgain>,
    },
    Result(ResultLines),
    /// Coach asks to drive the app (`DriveCard`), never on this computer.
    Drive {
        eyebrow: String,
        task: String,
        note: String,
        gate: Option<NotReady>,
        /// Not now, which declines the drive.
        not_now: Refuse,
    },
    /// An app event a live version still waits on (`AppEventCard`), drawn from the taf's dial.
    AppEvent(AppEventLines),
    /// A dial card: its title alone, until it's ported.
    Title(String),
    /// Coach hands the person's words to one of their tafs (`ask_taf`).
    AskTaf(AskTafLines),
    /// A card of a kind this app can't draw, while it waits (Android's `UnknownCard`): that it's
    /// there, to open on another device or after an update, and "answer by" its time when it
    /// carries one.
    Unknown {
        text: String,
        by: Option<String>,
    },
}

/// One line of the thread. Built once a read, so a card isn't boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// The header where a day starts (`chat_time::day`): Today, Yesterday, or the date.
    Day(String),
    /// A run's first message, its job's instruction, as a small note.
    Kickoff(String),
    /// The owner's words, and that they answered the card above.
    Owner {
        text: String,
        answered: Option<String>,
        /// The files sent with it (`MessageFiles`), each opened full size.
        files: Vec<crate::coach::Attachment>,
        /// When it was sent, small, under it (`chat_time::time`).
        sent: String,
        /// The same moment, for its photos' own line (`photos::sent`).
        at: DateTime<Utc>,
    },
    /// Coach's words (Markdown), under its work; tafs cloud's id for them and their chat when
    /// they can be reported.
    Coach {
        work: Option<WorkLines>,
        text: String,
        report: Option<crate::report::Reported>,
        /// Its id and time: an answer that came with no stream is revealed once, as it arrives.
        id: String,
        at: DateTime<Utc>,
        /// From a turn that read a page in Chrome (`ChatMessage::page_turn`): a link in it asks.
        page_turn: bool,
        /// When it was sent, small, under it.
        sent: String,
    },
    Card {
        card_ref: String,
        card: Card,
    },
    /// A drive's end: what Coach did in the app, each step, and why it ended.
    Drive {
        eyebrow: String,
        task: String,
        steps: Vec<String>,
        /// No step was done.
        none: Option<String>,
        ended: String,
    },
}

/// The empty chat of a conversation on a taf (`starts` with `setupImproving`): what it's about, as
/// a choice (`startSwitch`: a new taf, or this taf, chosen), "Improve {taf}" and what Coach does
/// with it, and three first messages that send as they are (`improveExamples`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImproveLines {
    pub about: String,
    pub new_taf: String,
    pub improve: String,
    pub line: String,
    pub examples: Vec<String>,
}

/// Coach's screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachLines {
    pub title: String,
    pub plan: Option<PlanLines>,
    /// The empty chat: the question it answers, and what Coach does.
    pub starts: Option<(String, String)>,
    /// The empty chat of a conversation on a taf, in `starts`' place.
    pub improve: Option<ImproveLines>,
    pub lines: Vec<Line>,
    /// What ended while the owner was away, in one message.
    pub away: Option<(String, Vec<String>)>,
    /// How the tasks Coach handed tafs went, until Coach reads them.
    pub coach_lines: Vec<String>,
    /// Coach is at work, and nothing streams: the dots.
    pub thinking: Option<String>,
    /// What Coach is doing as its answer streams (`LiveWork`), and the line it goes before: the
    /// first its answer recorded, else under the rest.
    pub live: Option<(LiveWorkLines, Option<usize>)>,
    /// Coach's words being written now (Markdown), under its work.
    pub live_text: Option<String>,
    /// Written to Coach's run while it goes, not read yet, and when it will be.
    pub steering: Vec<(String, String)>,
    /// What tafs cloud holds for this chat, to go once Coach is done (`QueuedBubble`), and that it
    /// waits.
    pub queued: Option<(String, String)>,
    /// The thread's items in the order drawn, to keep it (`rememberDrawn`).
    pub order: Vec<crate::coach::Entry>,
    /// The owner's messages among `lines`, by their line: what the pin can hold.
    pub pins: Vec<(usize, crate::pin::Candidate)>,
}

/// The message box (`composer`): what it says while empty, and its button's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerLines {
    pub placeholder: String,
    /// Send, for a screen reader: while Coach works, that it goes when the answer is done.
    pub send: String,
    /// Stop, which takes Send's place while Coach works and nothing is written.
    pub stop: String,
}

/// `composer`'s words.
pub fn composer(w: &WordBook, thinking: bool) -> Result<ComposerLines, WordsError> {
    Ok(ComposerLines {
        placeholder: w.line(if thinking {
            "chat.write_next"
        } else {
            "coach.ask_anything"
        })?,
        send: w.line(if thinking {
            "coach.send_when_answer_done"
        } else {
            "common.send"
        })?,
        stop: w.line("setup.stop")?,
    })
}

/// `NeedsYouBar`'s words for the card waiting while it's out of view: an approval with its app,
/// a sign-in at its app, a drive, or a question. The app is the card's own service: planque's
/// grants, which name it first on the iPad, aren't read here.
pub fn needs_you_bar(w: &WordBook, c: &crate::coach::Component) -> Result<String, WordsError> {
    let vendor = c.service.as_deref().filter(|s| !s.is_empty());
    Ok(match c.kind {
        Kind::Approval => {
            let words = w.line("coach.needs_you_approve")?;
            match vendor {
                Some(v) => format!("{words} {v}"),
                None => words,
            }
        }
        Kind::SignIn => {
            let words = w.line("coach.sign_in.eyebrow")?;
            match vendor {
                Some(v) => format!("{words} at {v}"),
                None => words,
            }
        }
        Kind::Drive => w.line("drive.needs_you_let_coach_drive")?,
        _ => w.line("coach.needs_you_question")?,
    })
}

/// A message that didn't go through (`UnsentBubble`): the owner's words, dimmed, "Not sent · why",
/// then Edit and Retry, or Resume and Retry for a send refused because the account is halted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsentLines {
    pub id: u64,
    /// It waits for the internet: a dashed edge, `note` and Don't send (`edit`), and no Retry.
    pub waits: bool,
    /// The files it goes with.
    pub files: Vec<crate::attach::Pending>,
    pub words: String,
    pub note: String,
    pub edit: Option<String>,
    pub retry: String,
    /// Opens the account's halt, where it's resumed.
    pub resume: Option<String>,
    /// Its menu (`contextMenu`): Copy, which copies the message as it was written, and Delete.
    pub copy: String,
    pub text: String,
    pub delete: String,
}

/// Coach's messages that didn't go through, in order.
pub fn unsent(
    w: &WordBook,
    thread: &SetupThread,
    unsent: &[crate::coach_send::Unsent],
) -> Result<Vec<UnsentLines>, WordsError> {
    unsent
        .iter()
        .map(|u| {
            // Coach's chat is no taf's: only an account's halt offers Resume.
            let account = u.halted.as_deref() == Some("account");
            let waits = u.waits != crate::coach_send::Waits::No;
            Ok(UnsentLines {
                id: u.id,
                waits,
                files: u.files.clone(),
                words: owner_words(w, thread, &u.text)?,
                note: if waits {
                    w.line("chat.queued.waiting")?
                } else {
                    format!("{} · {}", w.line("setup.not_sent")?, u.why)
                },
                edit: if account {
                    None
                } else {
                    Some(w.line(if waits {
                        "chat.queued.dont_send"
                    } else {
                        "setup.edit"
                    })?)
                },
                retry: w.line("chat.retry")?,
                resume: if account {
                    Some(w.line("taf.resume")?)
                } else {
                    None
                },
                copy: w.line("common.copy")?,
                text: u.text.clone(),
                delete: w.line("chat.delete")?,
            })
        })
        .collect()
}

/// One of Coach's chats in Previous conversations (`SetupChatsList`): what the owner asked, when it
/// last changed, and whether it's the one shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRow {
    pub session: String,
    pub title: String,
    pub when: String,
    pub shown: bool,
}

/// The chats, in tafs cloud's order (newest first).
pub fn chat_rows(
    w: &WordBook,
    chats: &[crate::coach::Chat],
    shown: Option<&str>,
) -> Result<Vec<ChatRow>, WordsError> {
    chats
        .iter()
        .map(|c| {
            Ok(ChatRow {
                session: c.session.clone(),
                title: if c.title.trim().is_empty() {
                    w.line("coach.chats.untitled")?
                } else {
                    c.title.clone()
                },
                when: format!(
                    "{}, {}",
                    crate::home::long_date(w.language(), crate::account_time::day(&c.updated)),
                    crate::account_time::short_time(w.language(), &c.updated)
                ),
                shown: shown == Some(c.session.as_str()),
            })
        })
        .collect()
}

/// How the last run ended (`ended`): stopped by the owner, or part way before it finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndedLines {
    Stopped(String),
    /// Its line, and Try again, which sends the message that started it again: none where that isn't safe.
    Failed {
        line: String,
        retry: Option<String>,
    },
}

pub fn ended(
    w: &WordBook,
    c: &crate::coach_send::Conversation,
) -> Result<Option<EndedLines>, WordsError> {
    use crate::coach_send::Ended;
    let served = c.thread.failed.as_ref();
    let line = match (&c.ended, served) {
        (Some(Ended::Stopped), _) => {
            return Ok(Some(EndedLines::Stopped(w.line("taf.state.stopped")?)))
        }
        // Read later, or on another device: nothing here followed it. Not while a message is on its way, nor in a new chat.
        (None, Some(_)) if c.sending || c.fresh || c.live.is_some() => return Ok(None),
        (_, Some(f)) if !c.thread.messages.is_empty() => f.words.clone(),
        (Some(Ended::Failed { .. }), _) => w.line("coach.stopped_part_way_before_finished")?,
        _ => return Ok(None),
    };
    let retry = match c.try_again() {
        Some(again) => Some(again.label.map_or_else(|| w.line("chat.retry"), Ok)?),
        None => None,
    };
    Ok(Some(EndedLines::Failed { line, retry }))
}

/// A taf on the account's list, by its KIFF agent, with its key and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub agent: String,
    pub key: String,
    pub name: String,
    /// Whether KIFF ever issued it a Card (`CardSummary::issued`): one the person approved before.
    pub approved: bool,
    /// Its id in tafs cloud, as a Coach card names it (`taf_id`), where Home gives one.
    pub cloud: Option<String>,
    /// Whether this person may use it (KIFF's `use`): only then may Coach open its chat for them.
    pub uses: bool,
}

/// Coach's card handing the person's words to one of their tafs (`ask_taf`): the taf's name above
/// them, and the button that opens its chat with them in its box, which sends nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskTafLines {
    /// The taf's name, where the account's list holds it.
    pub name: Option<String>,
    /// The person's words, as Coach gave them.
    pub text: String,
    /// "Open in the taf's chat", only for a taf this person may use.
    pub open: Option<OpenTaf>,
    /// tafs cloud's words where the list holds no such taf: "This taf is gone."
    pub gone: Option<String>,
}

/// The button of an `ask_taf` card: its words, and the taf, by its id in tafs cloud (its chat's box)
/// and by the app's key (its page).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTaf {
    pub words: String,
    pub cloud: String,
    pub key: String,
}

/// An `ask_taf` card's face, from the account's list of tafs: a taf it holds and the person may
/// use opens; one it holds that they may not use is named with nothing to press; one it doesn't
/// hold is said to be gone, never drawn as Coach's promise. A card with no words is none.
pub fn ask_taf(
    w: &WordBook,
    taf_id: Option<&str>,
    text: Option<&str>,
    listed: &[Listed],
) -> Result<Option<AskTafLines>, WordsError> {
    let Some(text) = nonblank(text) else {
        return Ok(None);
    };
    let id = taf_id.map(str::trim).filter(|i| !i.is_empty());
    let taf = id.and_then(|i| listed.iter().find(|l| l.cloud.as_deref() == Some(i)));
    Ok(Some(match taf {
        Some(t) => AskTafLines {
            name: Some(t.name.clone()),
            text,
            open: match (t.uses, &t.cloud) {
                (true, Some(cloud)) => Some(OpenTaf {
                    words: w.line("record.open_taf_chat")?,
                    cloud: cloud.clone(),
                    key: t.key.clone(),
                }),
                _ => None,
            },
            gone: None,
        },
        None => AskTafLines {
            name: None,
            text,
            open: None,
            gone: Some(w.line("taf.gone")?),
        },
    }))
}

/// Where an approval or a sign-in stands (`AppModel.CardState`), from the thread and, once read,
/// planque's grants (`grants`: None until read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardState {
    NeedsYou,
    Done,
    Declined,
    Failed(Option<String>),
    /// It didn't go through, in tafs cloud's whole line for the owner, in their language.
    Refused(String),
    /// Nothing approved and nothing failed: tafs cloud answered it itself, with its line.
    Noted(Option<String>),
}

/// `setupCardState`: the card's answer first; then planque's grant, failed or disconnected in
/// planque's words for it (never its `reason`), or, for a sign-in, connected or listed.
pub fn card_state(
    thread: &SetupThread,
    c: &Component,
    grants: Option<&[crate::connections::Grant]>,
) -> CardState {
    let grant = grants.and_then(|gs| {
        c.grant
            .as_deref()
            .and_then(|id| gs.iter().find(|g| g.id == id))
    });
    let broken = grant.is_some_and(|g| g.status == "failed" || g.status == "disconnected");
    let answer = thread.answer_to(&c.id);
    // `approvalFinished`: by its answer alone, unless planque failed the grant since.
    if c.kind == Kind::Approval
        && !broken
        && answer.as_ref().is_some_and(|a| {
            !a.failed()
                && (a.text.starts_with("approved") || a.text.starts_with("already approved"))
        })
    {
        return CardState::Done;
    }
    if let Some(a) = &answer {
        if a.text == "declined" || a.text == "not now" {
            return CardState::Declined;
        }
        let line = a.words.as_deref().map(str::trim).filter(|l| !l.is_empty());
        if a.noted() {
            return CardState::Noted(line.map(str::to_string));
        }
        if a.failed() {
            return match (a.why(), line) {
                (None, Some(line)) => CardState::Refused(line.into()),
                (why, _) => CardState::Failed(why),
            };
        }
    }
    if c.kind == Kind::SignIn
        && (answer.is_some() || grant.is_some_and(|g| g.connected() || g.listed()))
    {
        return CardState::Done;
    }
    // Its request ended unanswered: tafs cloud's line, and neither a failure nor something that waits.
    if let Some(ended) = c.ended.as_ref().filter(|_| answer.is_none()) {
        return CardState::Noted(Some(ended.words.clone()));
    }
    if broken {
        return CardState::Failed(grant.and_then(|g| nonblank(g.status_words.as_deref())));
    }
    CardState::NeedsYou
}

/// `QuestionAnswers.words`: the answers in the owner's words, in the card's order.
pub fn question_words(
    w: &WordBook,
    text: &str,
    questions: &[crate::coach::Question],
) -> Result<Option<String>, WordsError> {
    let Ok(serde_json::Value::Object(obj)) = serde_json::from_str::<serde_json::Value>(text) else {
        return Ok(None);
    };
    if obj.values().any(|v| !v.is_object()) {
        return Ok(None);
    }
    let mut order: Vec<String> = questions.iter().map(|q| q.id.clone()).collect();
    let mut rest: Vec<String> = obj
        .keys()
        .filter(|k| !questions.iter().any(|q| &q.id == *k))
        .cloned()
        .collect();
    rest.sort();
    order.extend(rest);
    let mut parts = Vec::new();
    for id in order {
        let Some(a) = obj.get(&id) else { continue };
        let labels = questions
            .iter()
            .find(|q| q.id == id)
            .map(|q| q.options.as_slice())
            .unwrap_or_default();
        let label = |v: &str| {
            labels
                .iter()
                .find(|o| o.value == v)
                .map_or_else(|| v.to_string(), |o| o.label.clone())
        };
        if let Some(v) = a.get("value").and_then(|v| v.as_str()) {
            parts.push(label(v));
        } else if let Some(vs) = a.get("values").and_then(|v| v.as_array()).and_then(|vs| {
            vs.iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
        }) {
            parts.push(vs.iter().map(|v| label(v)).collect::<Vec<_>>().join(", "));
        } else if let Some(own) = a.get("own").and_then(|v| v.as_str()) {
            parts.push(w.get("coach.answer.in_your_words", &[("text", own)])?);
        }
    }
    Ok((!parts.is_empty()).then(|| parts.join(" · ")))
}

/// "1 of 3 answered", on a questions card.
pub fn answered_of(w: &WordBook, answered: usize, total: usize) -> Result<String, WordsError> {
    w.get(
        "coach.questions.answered_of",
        &[
            ("answered", &answered.to_string()),
            ("total", &total.to_string()),
        ],
    )
}

/// `ownerWords`: an answer to a card reads as what the owner chose, never as contract 1's form.
pub fn owner_words(w: &WordBook, thread: &SetupThread, text: &str) -> Result<String, WordsError> {
    let Some(a) = Answer::parse(text) else {
        return Ok(text.to_string());
    };
    let component = |id: &str| {
        thread
            .components
            .iter()
            .find(|c| c.component.id == id)
            .map(|c| &c.component)
    };
    Ok(match Kind::from_raw(&a.kind) {
        Some(Kind::Confirm) => component(&a.id)
            .and_then(|c| c.options.as_ref())
            .and_then(|o| o.iter().find(|o| o.value == a.text))
            .map_or_else(|| a.text.clone(), |o| o.label.clone()),
        Some(Kind::Approval) if a.failed() => w.line("coach.answer.approve_failed")?,
        Some(Kind::Approval) if a.text == "declined" => w.line("coach.answer.decline")?,
        Some(Kind::Approval) => w.line("approval.approve")?,
        Some(Kind::SignIn) if a.failed() => w.line("coach.answer.sign_in_failed")?,
        Some(Kind::SignIn) if a.text == "not now" => w.line("common.not_now")?,
        Some(Kind::SignIn) => w.line("coach.answer.signed_in")?,
        Some(Kind::Drive) if a.text == "declined" => w.line("common.not_now")?,
        Some(Kind::Drive) => w.line("approval.approve")?,
        Some(Kind::AppEvent) if a.text == APP_EVENT_DECLINED => w.line("common.not_now")?,
        Some(Kind::AppEvent) if a.text == APP_EVENT_APPROVED => w.line("knob.approve_event")?,
        Some(Kind::Questions) => {
            let questions = component(&a.id)
                .and_then(|c| c.questions.clone())
                .unwrap_or_default();
            question_words(w, &a.text, &questions)?.unwrap_or(a.text.clone())
        }
        _ => a.text.clone(),
    })
}

/// `AppModel.activityWords`: Coach's step in Coach's words; none for what it only showed.
pub fn activity_words(w: &WordBook, tool: &str) -> Result<Option<String>, WordsError> {
    let name = tool.rsplit("__").next().unwrap_or(tool);
    let key = match name {
        "planque" => "coach.activity.connection",
        "kiff_draft" => "coach.activity.card",
        "kiff_card" | "kiff_pending" => "coach.activity.kiff",
        "tafs_state" => "coach.activity.tafs",
        "taf_run" => "coach.activity.run",
        "taf_task" => "coach.activity.task",
        "run_stop" => "coach.activity.stop",
        "taf_pause" => "coach.activity.pause",
        "version_try" => "coach.activity.try_version",
        "version_install" => "coach.activity.install_version",
        "memory" => "taf.activity.reading_notes",
        "show" => return Ok(None),
        _ => "chat.working",
    };
    w.line(key).map(Some)
}

/// `WorkLog.duration`: "12 s", "1 min 5 s".
pub fn duration(w: &WordBook, ms: i64) -> Result<String, WordsError> {
    let s = ((ms as f64 / 1000.0).round() as i64).max(1);
    if s < 60 {
        w.get("work.duration.seconds", &[("seconds", &s.to_string())])
    } else {
        w.get(
            "work.duration.minutes",
            &[
                ("minutes", &(s / 60).to_string()),
                ("seconds", &(s % 60).to_string()),
            ],
        )
    }
}

/// `WorkSummary(coach: true)`: Coach's steps in its words, without what it only showed.
pub fn work_lines(w: &WordBook, work: &Work) -> Result<WorkLines, WordsError> {
    work_lines_in(w, work, |tool| activity_words(w, tool))
}

/// `AppModel.tafActivityWords`: what a taf is doing, in the owner's words, from the tool it calls.
/// Every tool that reaches the company's systems goes through KIFF, by its name in words past any
/// prefix (`KIFFMapping.toolWords`).
pub fn taf_activity_words(w: &WordBook, tool: &str) -> Result<String, WordsError> {
    taf_activity_words_titled(w, tool, &std::collections::HashMap::new())
}

/// `tafActivityWords` with the connections' titles (planque's grants, `tool_titles`): a connected
/// tool by the title its connection gives it ("Asking KIFF: Reading List payments (charges)…"),
/// never its name in KIFF, which ends in four letters of its grant (kiff/tafs#236, item 7).
pub fn taf_activity_words_titled(
    w: &WordBook,
    tool: &str,
    titles: &std::collections::HashMap<String, String>,
) -> Result<String, WordsError> {
    if let Some(title) = titles.get(tool) {
        return w.get("kiff.asking_kiff", &[("title", title)]);
    }
    match tool {
        "memory" => w.line("taf.activity.reading_notes"),
        "kiff_pending" => w.line("taf.activity.checking_waits"),
        _ => w.get(
            "work.asking_kiff_run",
            &[("tool", &crate::held::tool_words(tool))],
        ),
    }
}

/// `WorkSummary` in a taf's chat: every step in the taf's words, a connected tool by its connection's title.
pub fn taf_work_lines_titled(
    w: &WordBook,
    work: &Work,
    titles: &std::collections::HashMap<String, String>,
) -> Result<WorkLines, WordsError> {
    work_lines_in(w, work, |tool| {
        taf_activity_words_titled(w, tool, titles).map(Some)
    })
}

/// `WorkSummary` with `WorkLog.rows(running: false)`: each step in `words`' words (one with none
/// is left out), tries of one step after a failed or unmade one as one row, and the failed ones
/// left out once something worked.
fn work_lines_in(
    w: &WordBook,
    work: &Work,
    words: impl Fn(&str) -> Result<Option<String>, WordsError>,
) -> Result<WorkLines, WordsError> {
    let mut steps: Vec<(String, StepStatus)> = Vec::new();
    for s in &work.steps {
        let Some(words) = words(&s.tool)? else {
            continue;
        };
        let status = if s.not_made {
            StepStatus::NotMade
        } else if s.error {
            StepStatus::Error
        } else {
            StepStatus::Done
        };
        steps.push((words, status));
    }
    let out = rows(w, steps, false)?;
    let took = duration(w, work.ms)?;
    Ok(WorkLines {
        summary: w.get("chat.work.worked_for", &[("ms", &took)])?,
        accessible: w.count(
            "chat.work.worked_for_steps",
            out.len() as i64,
            &[("took", &took)],
        )?,
        shows: w.line("chat.work.shows_steps")?,
        hides: w.line("chat.work.hides_steps")?,
        steps: out,
    })
}

/// `WorkLog.rows`: the steps as rows, in their past words. Tries of one step after a failed or
/// unmade one are one row, with the last try's outcome; a failed step is left out once something
/// worked, or while the answer is still being worked on (`running`).
fn rows(
    w: &WordBook,
    steps: Vec<(String, StepStatus)>,
    running: bool,
) -> Result<Vec<StepRow>, WordsError> {
    let mut groups: Vec<Vec<(String, StepStatus)>> = Vec::new();
    for s in steps {
        match groups.last_mut() {
            Some(g)
                if g[0].0 == s.0
                    && matches!(g[g.len() - 1].1, StepStatus::Error | StepStatus::NotMade) =>
            {
                g.push(s)
            }
            _ => groups.push(vec![s]),
        }
    }
    let rows: Vec<(String, StepStatus, usize)> = groups
        .iter()
        .map(|g| (g[0].0.clone(), g[g.len() - 1].1, g.len()))
        .collect();
    let leave_errors = running || rows.iter().any(|r| r.1 == StepStatus::Done);
    let mut out = Vec::new();
    for (words, status, tries) in rows {
        if leave_errors && status == StepStatus::Error {
            continue;
        }
        out.push(StepRow {
            words: words.strip_suffix('…').unwrap_or(&words).to_string(),
            status,
            note: if status == StepStatus::NotMade {
                Some(w.line("chat.work.not_made_read_first")?)
            } else if tries > 1 {
                Some(w.count("chat.work.tries", tries as i64, &[])?)
            } else {
                None
            },
        });
    }
    Ok(out)
}

/// The work of the answer streaming now (`LiveWork`): the live line on top, and the steps done so
/// far under it. None while it only writes, with no step taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveWorkLines {
    pub line: String,
    pub steps: Vec<StepRow>,
}

/// `LiveWork` from the answer as it streams, each step in `words`' words (a step with none in its
/// own tool's name): the step still running is the line, unless tafs cloud's live line says.
pub fn live_work_lines(
    w: &WordBook,
    live: &crate::stream::LiveAnswer,
    words: impl Fn(&str) -> Result<Option<String>, WordsError>,
) -> Result<Option<LiveWorkLines>, WordsError> {
    use crate::stream::StepStatus as Live;
    let said = |s: &crate::stream::LiveStep| -> Result<String, WordsError> {
        Ok(match &s.words {
            Some(words) => words.clone(),
            None => words(&s.tool)?.unwrap_or_else(|| s.tool.clone()),
        })
    };
    let at = live.steps.iter().rposition(|s| s.status == Live::Running);
    let current = at.map(|i| said(&live.steps[i])).transpose()?;
    let mut done = Vec::new();
    for (i, s) in live.steps.iter().enumerate() {
        if Some(i) == at {
            continue;
        }
        let status = match s.status {
            Live::Error => StepStatus::Error,
            Live::NotMade => StepStatus::NotMade,
            Live::Held => StepStatus::Held,
            Live::Running => StepStatus::Running,
            Live::Done => StepStatus::Done,
        };
        done.push((said(s)?, status));
    }
    let steps = rows(w, done, true)?;
    if current.is_none() && !live.text.is_empty() && steps.is_empty() {
        return Ok(None);
    }
    Ok(Some(LiveWorkLines {
        line: live.line(w, current.as_deref())?,
        steps,
    }))
}

pub fn plan_step(w: &WordBook, status: &str, label: &str) -> Result<PlanStep, WordsError> {
    Ok(PlanStep {
        status: status.to_string(),
        label: label.to_string(),
        mark_words: w.line(match status {
            "done" => "coach.plan.step_done",
            "failed" => "coach.plan.step_failed",
            "active" => "coach.plan.step_active",
            "skipped" => "coach.plan.step_skipped",
            _ => "coach.plan.step_pending",
        })?,
    })
}

/// `SetupPlan`.
fn plan_lines(w: &WordBook, shown: &ShownComponent) -> Result<PlanLines, WordsError> {
    let steps = shown.component.steps.clone().unwrap_or_default();
    let done = steps.iter().filter(|s| s.status == "done").count();
    // The step it's at: the active one, else the first not yet done, else the last.
    let now = steps
        .iter()
        .find(|s| s.status == "active")
        .or_else(|| {
            steps
                .iter()
                .find(|s| s.status == "pending" || s.status == "failed")
        })
        .or(steps.last());
    let now = match now {
        Some(s) => plan_step(w, &s.status, &s.label)?,
        None => PlanStep {
            status: String::new(),
            label: match &shown.component.title {
                Some(t) => t.clone(),
                None => w.line("coach.plan_title")?,
            },
            mark_words: String::new(),
        },
    };
    Ok(PlanLines {
        progress: w.get(
            "coach.plan.progress",
            &[
                ("done", &done.to_string()),
                ("total", &steps.len().to_string()),
            ],
        )?,
        now,
        steps: steps
            .iter()
            .map(|s| plan_step(w, &s.status, &s.label))
            .collect::<Result<_, _>>()?,
        shows: w.line("coach.shows_whole_plan")?,
        folds: w.line("coach.folds_plan")?,
    })
}

/// A re-ask's card in Approve's place: "This request can't be approved here. You can decline it."
pub const REASK_CANT_APPROVE_HERE: &str = "approval.ask_cant_approve_here";

fn gate(w: &WordBook, mode: Mode) -> Result<Option<NotReady>, WordsError> {
    Ok(match approval::gate(w, mode, approval::THIS_COMPUTER)? {
        Gate::NotReady(n) => Some(n),
        Gate::Button => None,
    })
}

/// The most of tafs cloud's words drawn above a Card: past it they're cut, never wrapped into
/// the Card.
pub const CARD_NOW_WORDS_CAP: usize = 160;

/// tafs cloud's words for the Card this approval signs now (what the taf hands its result to,
/// say), drawn above the Card and outside it, as the iPhone's `cardNowWords`, so they're read
/// before signing and never taken for one of KIFF's lines: only on a card with a draft not
/// marked next (that one's words stand in for its title), none that draws nothing
/// (`held::shown`), cut at `CARD_NOW_WORDS_CAP` characters. Plain text; nothing signed reads it.
pub fn card_now_words(c: &Component) -> Option<String> {
    let signs = c.signs.as_ref()?;
    if c.draft.is_none() || signs.card_next() {
        return None;
    }
    let words = crate::held::shown(signs.words.as_deref())?;
    Some(words.chars().take(CARD_NOW_WORDS_CAP).collect())
}

/// A string with the space around it gone, or none.
fn nonblank(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// `SetupApproval`, read only: the card's words, tafs cloud's marks, then why this computer
/// can't approve in its buttons' place.
fn approval_lines(
    w: &WordBook,
    thread: &SetupThread,
    c: &Component,
    mode: Mode,
    drafts: Drafts,
) -> Result<ApprovalLines, WordsError> {
    let state = card_state(thread, c, drafts.grants);
    let draft = drafts.of(c);
    // The draft whose Card this card's approval signed: KIFF took the signature, and it holds
    // tools (`signedCard`).
    let signed_card = draft.filter(|d| d.signed() && d.holds_tools());
    let replaced = thread.replaced(&c.id);
    let answer = thread.answer_to(&c.id);
    let title = nonblank(c.title.as_deref());
    // planque's grant for the card, once read: it names the vendor first.
    let grant = drafts.grants.and_then(|gs| {
        c.grant
            .as_deref()
            .and_then(|id| gs.iter().find(|g| g.id == id))
    });
    let vendor = match grant.map(|g| g.vendor().to_string()).or(c.service.clone()) {
        Some(s) => vendor_words(&s),
        None => w.line("coach.the_vendor")?,
    };
    let folded = if replaced {
        // What happened, then where to look.
        let line = match &answer {
            Some(a) if !a.failed() && a.text.starts_with("approved") => {
                "coach.answer.approved_more_below"
            }
            Some(a) if a.text == "declined" => "coach.answer.declined_again_below",
            _ => "coach.setup_changed_request_see_below",
        };
        Some(Outcome {
            text: w.line(line)?,
            tone: Tone::Dim,
            mark: Mark::Below,
            more: true,
            hint: Some(w.line("coach.shows_earlier_request")?),
        })
    } else if let CardState::Noted(line) = &state {
        Some(Outcome {
            text: match line {
                Some(line) => line.clone(),
                None => w.line("coach.setup_changed_request_see_below")?,
            },
            tone: Tone::Dim,
            mark: Mark::Minus,
            more: true,
            hint: Some(w.line("coach.shows_approval")?),
        })
    } else if matches!(state, CardState::Done | CardState::Declined) {
        let declined = state == CardState::Declined;
        // A Card that was signed is named first, before Coach's title for the card.
        let signed = match signed_card {
            Some(d) if !declined => Some(d.card_title(w)?),
            _ => None,
        };
        // An approval with the taf's Card is the Card's, not the tool's again.
        let card = match draft.filter(|d| d.holds_tools()) {
            Some(d) => Some(d.card_title(w)?),
            None => None,
        };
        let text = if !declined
            && answer
                .as_ref()
                .is_some_and(|a| a.text.starts_with("already approved"))
        {
            format!(
                "{} · {}",
                w.line("coach.already_approved")?,
                signed.clone().or(title.clone()).unwrap_or(vendor.clone())
            )
        } else if let Some(t) = &signed {
            w.get("coach.answer.approved_title", &[("title", t)])?
        } else if let Some(t) = &title {
            w.get(
                if declined {
                    "coach.answer.declined_title"
                } else {
                    "coach.answer.approved_title"
                },
                &[("title", t)],
            )?
        } else if let Some(t) = &card {
            w.get(
                if declined {
                    "coach.answer.declined_title"
                } else {
                    "coach.answer.approved_title"
                },
                &[("title", t)],
            )?
        } else if declined {
            w.get("coach.answer.declined_title", &[("title", &vendor)])?
        } else if grant.is_some_and(|g| g.connected()) {
            w.get("coach.answer.approved_connected", &[("vendor", &vendor)])?
        } else {
            w.get("coach.approved_signed", &[("vendor", &vendor)])?
        };
        Some(Outcome {
            text,
            tone: if declined { Tone::Dim } else { Tone::Ok },
            mark: if declined { Mark::Minus } else { Mark::Check },
            more: true,
            hint: Some(w.line("coach.shows_approval")?),
        })
    } else {
        None
    };
    let (eyebrow, eyebrow_tone) = if replaced {
        (w.line("coach.earlier_request")?, Tone::Dim)
    } else {
        match &state {
            CardState::Done => (w.line("coach.answer.approved_short")?, Tone::Ok),
            CardState::Declined => (w.line("coach.answer.declined_short")?, Tone::Dim),
            CardState::Failed(_) | CardState::Refused(_) => {
                (w.line("coach.answer.failed_short")?, Tone::No)
            }
            CardState::Noted(_) => (w.line("coach.earlier_request")?, Tone::Dim),
            CardState::NeedsYou => (w.line("coach.needs_you_approve")?, Tone::Amber),
        }
    };
    let done = c
        .connection
        .as_ref()
        .and_then(|x| x.done_words())
        .map(str::to_string);
    // `cardNextWords`: only with the card's grant read, on a card with no draft, and not when its
    // mark says the Card is signed now or the connection is already done.
    let card_next = if grant.is_some()
        && c.draft.is_none()
        && c.signs.as_ref().and_then(|s| s.card) != Some(true)
        && done.is_none()
    {
        c.signs.as_ref().and_then(|s| s.words.clone())
    } else {
        None
    };
    let failed = match (&state, replaced) {
        (CardState::Failed(why), false) => Some(match why {
            Some(why) => w.get("coach.answer.failed_why", &[("value", why)])?,
            None => w.line("coach.did_not_go_through_nothing")?,
        }),
        (CardState::Refused(line), false) => Some(line.clone()),
        _ => None,
    };
    let asks = !replaced
        && matches!(
            state,
            CardState::NeedsYou | CardState::Failed(_) | CardState::Refused(_)
        );
    // planque's re-ask of Setup's reads that this card is (no taf's Card, as on the phones): its
    // approve takes only a phone's approval key, so it's never offered here, whatever else holds,
    // and in its place the card says it can't be approved here (`REASK_CANT_APPROVE_HERE`).
    let reask =
        c.draft.is_none() && grant.is_some_and(|g| g.connected() && g.setup_reads_ask.is_some());
    // The Card's step on this computer's security key, as the iPad's `approve(_:shown:shownDraft:)`
    // for `cards`: the connection made (tafs cloud's `connection.done`), the Card next, and KIFF's
    // draft read at a version. The connection's own approval stays the phone's.
    // A taf with no app (a card naming KIFF's draft and no grant) is offered only as every app's
    // table says (`no_app_approvable`); a card with a grant, once its connection is made.
    // A whole job's one card: approving KIFF's draft connects this card's app too, so it's asked though the app isn't connected.
    let job = grant
        .filter(|g| c.grant.as_deref() == Some(g.id.as_str()) && g.awaits_approve())
        .is_some_and(|g| draft.is_some_and(|d| d.connects(g)));
    let offered = if c.grant.as_deref().is_none_or(|g| g.trim().is_empty()) {
        crate::setup_approval::no_app_approvable(c, draft)
    } else {
        let signs = c.signs.as_ref();
        crate::setup_approval::offered(
            job
            // Its app is connected and tafs cloud marks this approval as the Card's (`signs.card`), which is how a card
            // stands once its connection is made; or the card itself says that the connection is done, whatever is still held
            // here of planque's list: the yes was given on the phone, after that was read.
            || (grant.is_some_and(|g| g.connected() && c.grant.as_deref() == Some(g.id.as_str()))
                && signs.is_some_and(|s| s.card == Some(true)))
                || (c.connection.as_ref().and_then(|x| x.done) == Some(true)
                    && signs.is_some_and(|s| s.card.is_some())),
            c.draft.as_deref(),
            // A draft whose words only KIFF can give, sent with none, is never offered for signing.
            draft
                .filter(|d| !d.words_missing())
                .map(|d| d.version.as_str()),
        )
    };
    let card_step = if asks
        && !reask
        && mode == Mode::Kiff
        && drafts.approving != Some(c.id.as_str())
        && offered
    {
        let words = w.line("approval.approve")?;
        draft.map(|d| CardApprove {
            id: c.id.clone(),
            words,
            draft: d.id.clone(),
            version: d.version.clone(),
        })
    } else {
        None
    };
    // This computer's own key signs a connection or a Card, never one yes over both: that takes the phone's key.
    let (approve, card_on_phone) = if drafts.key_approves && !job {
        (card_step, None)
    } else {
        let as_drafted = draft.is_some_and(|d| {
            // A draft with no Card isn't asked: the phones people have draw no computer's ask for one, so it would end at
            // Decline (`vectors/cards-for-the-phone.json`, N1, goes to the phone once they do).
            d.cards.as_ref().is_some_and(|c| !c.is_empty())
                && drafts.kinds.is_none_or(|k| {
                    k.kind_picks
                        .get(&crate::tool_kinds::pick_key(d))
                        .is_none_or(|p| p.is_empty())
                })
        });
        (None, card_step.filter(|_| as_drafted))
    };
    // The taf's Card as the approval signs it, or, by tafs cloud's mark, as the one approved
    // next: under its words and dimmed. Marked next with no words, it isn't drawn. A draft not
    // read yet says so, never a blank: KIFF's reason with Try again when it wouldn't give it.
    let next = !job && c.signs.as_ref().is_some_and(|s| s.card_next());
    let next_words = c.signs.as_ref().and_then(|s| s.words.clone());
    let draft_shown = match (draft, &c.draft) {
        // KIFF's words for a Card that only they can word are missing: said, with Try again (KIFF may send them on a
        // later read), never drawn from this app's own lines and never approved (`AgentDraft::words_missing`).
        (Some(d), Some(id)) if d.words_missing() => Some(DraftShown::NotRead {
            id: id.clone(),
            why: w.line("approval.card_words_missing")?,
            try_again: w.line("common.try_again")?,
        }),
        (Some(d), _)
            if (d.cards.is_some() || d.job.is_some())
                && if next { next_words.is_some() } else { d.says() } =>
        {
            // The person's kinds on it, and KIFF's draft read with them written in: its lines, with
            // "You said…", are what's drawn and signed. None read yet for these picks: the Card as
            // drafted, and the confirm refuses until one is (`tool_kinds::to_confirm`).
            let picks = drafts
                .kinds
                .and_then(|k| k.kind_picks.get(&crate::tool_kinds::pick_key(d)))
                .cloned()
                .unwrap_or_default();
            let shown = drafts.kinds.and_then(|k| k.preview_of(d)).unwrap_or(d);
            Some(DraftShown::Card {
                draft: d.id.clone(),
                version: d.version.clone(),
                title: if next { None } else { Some(d.heading(w)?) },
                kinds: if next {
                    None
                } else {
                    crate::tool_kinds::lines(
                        w,
                        &crate::tool_kinds::rows(d.cards.as_deref().unwrap_or_default()),
                        &picks,
                        &vendor,
                    )?
                    .map(|k| crate::tool_kinds::KindLines {
                        refused: drafts.kinds.and_then(|c| {
                            c.kind_pick_why
                                .get(&crate::tool_kinds::pick_key(d))
                                .cloned()
                        }),
                        ..k
                    })
                },
                next_words: if next { next_words } else { None },
                lines: shown.lines(w)?,
                // The draft as shown: with the person's picks, KIFF's preview once it's read (a
                // preview with none is drawn from its Cards), else the draft as drafted.
                may_do: may_do_shown(w, &shown.may_do)?,
                coach: approve.as_ref().and_then(|_| d.coach.clone()),
            })
        }
        (None, Some(id)) if !replaced => Some(match drafts.errors.get(id) {
            Some(why) => DraftShown::NotRead {
                id: id.clone(),
                why: w.get("coach.card_draft_not_read", &[("why", why)])?,
                try_again: w.line("common.try_again")?,
            },
            None => DraftShown::Reading(w.line("coach.reading_kiff_words")?),
        }),
        _ => None,
    };
    let signed_lines = match (&state, signed_card) {
        (CardState::Done, Some(d)) => d.lines(w)?,
        _ => vec![],
    };
    // With the grant read: connected (contract 5), or signed in and reading what the vendor
    // offers, said in one line; else the request as planque has it. tafs cloud's line that the
    // connection is done comes first.
    let (connected, request) = match grant {
        Some(_) if done.is_some() => (None, None),
        Some(g) if g.connected() => (
            Some(w.get(
                "coach.connected_keys_kept_sealed",
                &[("vendor", g.vendor())],
            )?),
            None,
        ),
        Some(g) if g.listed() => (
            Some(w.get(
                "coach.signed_reading_what_offers",
                &[("vendor", g.vendor())],
            )?),
            None,
        ),
        Some(g) => (
            None,
            Some(Box::new(RequestShown {
                text: g.text.clone(),
                terms: g.terms.clone().unwrap_or_default(),
                details: w.line("common.details")?,
                profile: g.profile.clone(),
                mismatch: if g.digest_matches {
                    None
                } else {
                    Some(w.line("connect.request_does_not_match_what")?)
                },
            })),
        ),
        None => (None, None),
    };
    // A connected grant whose Setup reads planque asks again, on the card naming no taf's Card (as
    // on the phones; one approving a taf's Card on the same grant isn't the re-ask): the card waits
    // for the re-ask's approve, so it draws Setup's read Card by kind, from KIFF's preview for
    // exactly that re-ask. No row offers "It only reads", whose pick only a phone's approval key
    // signs, and none points to a phone while no phone people have approves a re-ask
    // (`tool_kinds::lines_on_phone`).
    // KIFF wouldn't give that preview: its reason in the kinds' place, as a draft read's.
    let (setup_reads, setup_reads_not_read) = match grant {
        Some(g)
            if !replaced && state == CardState::NeedsYou && g.connected() && c.draft.is_none() =>
        {
            match (&g.setup_reads_ask, drafts.kinds) {
                (Some(ask), Some(conv)) => match conv.setup_reads_card(&g.id, ask) {
                    Some(card) => (
                        crate::tool_kinds::lines_on_phone(
                            w,
                            &crate::tool_kinds::rows(std::slice::from_ref(card)),
                            &vendor,
                        )?,
                        None,
                    ),
                    None => match conv.setup_reads_why(&g.id, ask) {
                        Some(why) => (
                            None,
                            Some(SetupReadsNotRead {
                                grant: g.id.clone(),
                                // A read that failed with no words of its own still says why: the app's.
                                why: w.get(
                                    "coach.card_draft_not_read",
                                    &[(
                                        "why",
                                        &if why.trim().is_empty() {
                                            w.line("error.ours")?
                                        } else {
                                            why.to_string()
                                        },
                                    )],
                                )?,
                                try_again: w.line("common.try_again")?,
                            }),
                        ),
                        None => (None, None),
                    },
                },
                _ => (None, None),
            }
        }
        _ => (None, None),
    };
    Ok(ApprovalLines {
        setup_reads,
        setup_reads_not_read,
        decline: if asks {
            Some(Refuse {
                kind: Kind::Approval,
                id: c.id.clone(),
                words: w.line("coach.approval.decline")?,
                answer: "declined",
            })
        } else {
            None
        },
        connected,
        request: request.clone(),
        draft: draft_shown,
        signed_lines,
        // Only where it stands as ended: one that was approved, or asked again below, is asked nothing.
        ask_again: match (&state, &c.ended) {
            (CardState::Noted(_), Some(ended)) if !replaced => ended.again.clone(),
            _ => None,
        },
        fold: if folded.is_some() {
            Some(w.line("coach.plan.fold_short")?)
        } else {
            None
        },
        folded,
        eyebrow,
        eyebrow_tone,
        stroke: if replaced {
            Tone::Line
        } else {
            match state {
                CardState::Done => Tone::Ok,
                CardState::Failed(_) | CardState::Refused(_) => Tone::No,
                CardState::Noted(_) => Tone::Line,
                _ => Tone::Amber,
            }
        },
        title: if done.is_some() { None } else { title },
        text: if done.is_some() || grant.is_some() {
            None
        } else {
            nonblank(c.text.as_deref())
        },
        done,
        card_next,
        card_now: card_now_words(c),
        wider: if replaced {
            None
        } else {
            c.wider_words().map(str::to_string)
        },
        replaced: if replaced {
            Some(w.line("coach.newer_request_connection_below")?)
        } else {
            None
        },
        failed,
        // While its Card step is being approved here, neither Approve nor the gate's line. A
        // re-ask's card says it can't be approved here, never "approve on another device": no
        // phone people have approves a re-ask yet, so that would send them to an approval none
        // can give. Declining it stays here.
        phone_ask: if asks
            && approve.is_none()
            && mode == Mode::Kiff
            && drafts.approving != Some(c.id.as_str())
        {
            grant_ask(c, state == CardState::NeedsYou && !replaced, grant, draft)
        } else {
            None
        },
        tap: (asks && state == CardState::NeedsYou && !replaced && mode == Mode::Kiff)
            .then(|| crate::sign_in_tap::Tap::of(c, grant))
            .flatten(),
        unread: if asks && !reask && mode == Mode::Kiff && drafts.approving != Some(c.id.as_str()) {
            unread(c, grant.is_some(), draft.is_some())
        } else {
            None
        },
        unread_failed: unread_failed(c, grant.is_some(), draft.is_some(), &drafts),
        gate: if asks && approve.is_none() && drafts.approving != Some(c.id.as_str()) {
            if reask && mode == Mode::Kiff {
                Some(NotReady {
                    line: w.line(REASK_CANT_APPROVE_HERE)?,
                    note: None,
                    open_settings: None,
                    check_again: None,
                })
            } else {
                gate(w, mode)?
            }
        } else {
            None
        },
        approve,
        card_on_phone,
    })
}

/// `SetupComponentView.signIn`, read only.
fn sign_in(
    w: &WordBook,
    thread: &SetupThread,
    c: &Component,
    mode: Mode,
    drafts: Drafts,
) -> Result<Card, WordsError> {
    // The app by name: the card's service; "the vendor" only when it names none.
    let app = nonblank(c.service.as_deref());
    let vendor = match &app {
        Some(a) => a.clone(),
        None => w.line("coach.the_vendor")?,
    };
    let state = card_state(thread, c, drafts.grants);
    Ok(match state {
        CardState::Done => Card::Outcome(Outcome {
            text: w.get("coach.answer.signed_in_at", &[("vendor", &vendor)])?,
            tone: Tone::Ok,
            mark: Mark::Check,
            more: false,
            hint: None,
        }),
        CardState::Declined => Card::Outcome(Outcome {
            text: w.get("coach.not_no_sign", &[("vendor", &vendor)])?,
            tone: Tone::Dim,
            mark: Mark::Minus,
            more: false,
            hint: None,
        }),
        // It ran out, or it's settled with the server's own line: it waits for nobody, as an approval.
        CardState::Noted(Some(line)) => Card::Ended {
            line: Outcome {
                text: line,
                tone: Tone::Dim,
                mark: Mark::Minus,
                more: false,
                hint: None,
            },
            again: c
                .ended
                .as_ref()
                .filter(|_| thread.answer_to(&c.id).is_none())
                .and_then(|e| e.again.clone()),
        },
        _ => {
            let failure = matches!(state, CardState::Failed(_) | CardState::Refused(_));
            // The phone draws a connection's ask while nobody has answered its request; one left half way or signed out
            // keeps the gate's line until a phone draws it.
            let grant = drafts.grants.and_then(|gs| {
                gs.iter()
                    .find(|g| c.grant.as_deref() == Some(g.id.as_str()))
            });
            let phone_ask = if mode == Mode::Kiff {
                {
                    let draft = c.draft.as_ref().and_then(|d| drafts.read.get(d));
                    grant_ask(c, failure || state == CardState::NeedsYou, grant, draft)
                }
            } else {
                None
            };
            Card::SignIn(SignInLines {
                eyebrow: w.line(if failure {
                    "coach.did_not_go_through_sign"
                } else {
                    "coach.sign_in.eyebrow"
                })?,
                eyebrow_tone: if failure { Tone::No } else { Tone::Amber },
                stroke: if failure { Tone::Ink } else { Tone::Amber },
                title: match &app {
                    Some(a) => w.get("coach.sign_in.at", &[("vendor", a)])?,
                    None => w.line("coach.sign_in.at_vendor")?,
                },
                failed: match &state {
                    CardState::Failed(Some(why)) => {
                        Some(w.get("coach.answer.failed_why", &[("value", why)])?)
                    }
                    CardState::Failed(None) => Some(w.line("coach.answer.failed")?),
                    CardState::Refused(line) => Some(line.clone()),
                    _ => None,
                },
                note: match &c.note {
                    Some(n) => n.clone(),
                    None => w.line("coach.sign_in_note")?,
                },
                wider: c.wider_words().map(str::to_string),
                gate: gate(w, mode)?,
                unread: (mode == Mode::Kiff)
                    .then(|| {
                        let draft = c
                            .draft
                            .as_ref()
                            .is_some_and(|d| drafts.read.contains_key(d));
                        unread(c, grant.is_some(), draft)
                    })
                    .flatten(),
                unread_failed: unread_failed(
                    c,
                    grant.is_some(),
                    c.draft
                        .as_ref()
                        .is_some_and(|d| drafts.read.contains_key(d)),
                    &drafts,
                ),
                phone_ask,
                tap: (mode == Mode::Kiff)
                    .then(|| crate::sign_in_tap::Tap::of(c, grant))
                    .flatten(),
                not_now: Some(Refuse {
                    kind: Kind::SignIn,
                    id: c.id.clone(),
                    words: match nonblank(c.no.as_deref()) {
                        Some(no) => no,
                        None => w.line("common.not_now")?,
                    },
                    answer: "not now",
                }),
            })
        }
    })
}

/// A result: an improvement's or a new taf's (`result`, `improvement`, `handOver`).
fn result(
    w: &WordBook,
    thread: &SetupThread,
    shown: &ShownComponent,
    listed: &[Listed],
    drafts: Drafts,
) -> Result<Card, WordsError> {
    let c = &shown.component;
    let card = shown.card_ref();
    let text = c.text.clone().unwrap_or_default();
    if c.taf.as_ref().is_some_and(|t| t.improves.is_some()) {
        let name = c.taf.as_ref().map(|t| t.name.clone()).unwrap_or_default();
        let mut out = ResultLines {
            eyebrow: w.get("coach.result.new_version", &[("taf", &name)])?,
            text,
            detail: c
                .taf
                .as_ref()
                .and_then(|t| t.note.clone())
                .filter(|n| !n.is_empty()),
            plan_needed: None,
            open: None,
            lines: vec![],
            preparing: None,
            see_version: None,
            decline: None,
        };
        let improved = improved(c, listed);
        match thread.improvement(&card) {
            // Its Versions, where it's tried and switched to; a taf not listed here, in words.
            Improvement::Made(n) => match improved {
                Some(l) => {
                    let versions = drafts.versions.and_then(|v| v.get(&l.key));
                    let of = versions.and_then(|s| s.versions.iter().find(|v| v.n == n));
                    match of.map(|v| v.said_no(w)).transpose()?.flatten() {
                        Some(said) => out.lines.push((said, Tone::Dim)),
                        None => {
                            out.see_version = Some((
                                w.get("coach.result.see_version", &[("version", &n.to_string())])?,
                                l.key.clone(),
                                l.name.clone(),
                            ));
                            out.decline = versions
                                .is_some_and(|s| s.waits(n))
                                .then(|| no_to(w, l, n))
                                .transpose()?;
                        }
                    }
                }
                None => out.lines.push((
                    w.get("coach.result.version_made", &[("version", &n.to_string())])?,
                    Tone::Dim,
                )),
            },
            Improvement::Failed(why) => {
                out.lines.push((
                    w.get(
                        "coach.not_improved",
                        &[("owner", &name), ("why", why.trim_matches(['.', ' ']))],
                    )?,
                    Tone::No,
                ));
                out.lines.push((w.line("coach.coach_knows")?, Tone::Dim));
            }
            Improvement::Preparing => out.preparing = Some(w.line("coach.result.preparing")?),
        }
        return Ok(Card::Result(out));
    }
    // The name the taf got once started: tafs cloud may have given it the first free one.
    let started = c
        .taf
        .as_ref()
        .and_then(|t| listed.iter().find(|l| l.agent == t.agent));
    let setup_name = c.taf.as_ref().map(|t| t.name.clone()).unwrap_or_default();
    let name = started.map_or(setup_name.clone(), |s| s.name.clone());
    let renamed = started.is_some_and(|s| s.name != setup_name);
    let open = if renamed {
        w.get("coach.result.open", &[("taf", &name)])?
    } else {
        match &c.yes {
            Some(y) => y.clone(),
            None => w.get("coach.result.see_it", &[("taf", &name)])?,
        }
    };
    let mut out = ResultLines {
        eyebrow: w.get("coach.result.set_up", &[("taf", &name)])?,
        text,
        // In words, as the approval named them.
        detail: c.tools.as_ref().filter(|t| !t.is_empty()).map(|t| {
            t.iter()
                .map(|x| crate::held::tool_words(x))
                .collect::<Vec<_>>()
                .join(" · ")
        }),
        plan_needed: None,
        open: None,
        lines: vec![],
        preparing: None,
        see_version: None,
        decline: None,
    };
    match thread.hand_over(&card, started.is_some()) {
        HandOver::SetUp => {
            if let Some(words) = thread.plan_needed(&card) {
                out.plan_needed = Some((words, w.line("usage.choose_plan")?));
            }
            match started {
                Some(s) => out.open = Some((open, s.key.clone())),
                None => out
                    .lines
                    .push((w.get("coach.setting_up", &[("name", &name)])?, Tone::Dim)),
            }
        }
        HandOver::Failed(why) => {
            out.lines.push((
                w.get(
                    "coach.not_set_up",
                    &[("name", &name), ("why", why.trim_matches(['.', ' ']))],
                )?,
                Tone::No,
            ));
            out.lines.push((w.line("coach.coach_knows")?, Tone::Dim));
        }
        HandOver::SettingUp => out
            .lines
            .push((w.get("coach.setting_up", &[("name", &name)])?, Tone::Dim)),
    }
    Ok(Card::Result(out))
}

/// One card by its kind (`SetupComponentView`).
fn card(
    w: &WordBook,
    thread: &SetupThread,
    shown: &ShownComponent,
    listed: &[Listed],
    mode: Mode,
    drafts: Drafts,
    now: DateTime<Utc>,
) -> Result<Option<Card>, WordsError> {
    let c = &shown.component;
    // Over, and nobody answered it: tafs cloud's line, with no check and nothing to press. An approval says it on its own card.
    let noted = thread.answer_to(&c.id).filter(|a| a.noted());
    if let (Some(a), true) = (noted, c.kind != Kind::Approval) {
        return Ok(nonblank(a.words.as_deref()).map(|text| {
            Card::Outcome(Outcome {
                text,
                tone: Tone::Dim,
                mark: Mark::Minus,
                more: false,
                hint: None,
            })
        }));
    }
    Ok(Some(match c.kind {
        Kind::Steps => return Ok(None),
        Kind::Notice => Card::Notice {
            title: c.title.clone(),
            text: c.text.clone().unwrap_or_default(),
            tone: match c.tone.as_deref() {
                Some("error") => Tone::No,
                Some("warning") => Tone::Amber,
                Some("success") => Tone::Ok,
                _ => Tone::Soft,
            },
            card_title: c.agreeable_rows().and_then(|_| c.card_title_drawn()),
            rows: c.agreeable_rows().unwrap_or_default(),
        },
        Kind::Confirm => match thread.answer_to(&c.id) {
            Some(a) => {
                let chosen = c
                    .options
                    .as_ref()
                    .and_then(|o| o.iter().find(|o| o.value == a.text))
                    .map_or(a.text.clone(), |o| o.label.clone());
                let asked = match &c.text {
                    Some(t) => t.clone(),
                    None => w.line("coach.questions.the_question")?,
                };
                Card::Outcome(Outcome {
                    text: format!("{asked} · {chosen}"),
                    tone: Tone::Ok,
                    mark: Mark::Check,
                    more: false,
                    hint: None,
                })
            }
            None => {
                // Nothing is agreed to unseen: Agree only under the rules it names, drawn above it,
                // and where tafs cloud says so too.
                let unseen = !thread.may_agree(shown);
                Card::Confirm {
                    id: c.id.clone(),
                    text: c.text.clone().unwrap_or_default(),
                    options: c
                        .options
                        .iter()
                        .flatten()
                        .filter(|o| !unseen || o.value != Component::AGREE)
                        .map(|o| (o.label.clone(), o.value.clone()))
                        .collect(),
                    unseen: if unseen {
                        Some(w.line("coach.rules_not_shown")?)
                    } else {
                        None
                    },
                    // Kept with this drawing: an Agree sends the rows drawn, never rows read after.
                    rows_digest: thread.drawn_digest(shown),
                }
            }
        },
        // Settled with no answer to read on it, as tafs cloud serves it: one line, folded, with nothing left to tap, since its
        // choices would ask again what the person's words already said. Each state says itself: a card taken back says tafs
        // cloud's own words, and with none, that Coach changed it, since Coach takes a card back for any reason; one written
        // past says the person answered in their own words; one let go, that it stopped waiting.
        Kind::Questions
            if shown
                .answer
                .as_ref()
                .is_some_and(crate::coach::CardAnswer::settled_without_answer) =>
        {
            let a = shown.answer.as_ref().expect("matched above");
            let wrote = a.state == "wrote" && !a.taken_back;
            let served = a.words.trim();
            let text = if a.taken_back && !served.is_empty() {
                served.to_string()
            } else if a.taken_back {
                // Taken back with no words of tafs cloud's: what's true whatever Coach's reason, never that nobody answered.
                w.line("coach.setup_changed_request_see_below")?
            } else if wrote {
                w.line("coach.answer.wrote")?
            } else {
                w.line("coach.answer.no_answer")?
            };
            Card::Outcome(Outcome {
                text,
                tone: Tone::Dim,
                mark: if wrote { Mark::Check } else { Mark::Minus },
                more: false,
                hint: None,
            })
        }
        Kind::Questions => {
            let questions = c.questions.clone().unwrap_or_default();
            match thread.answer_to(&c.id) {
                Some(a) => {
                    let words = match a.words {
                        Some(words) => words,
                        None => question_words(w, &a.text, &questions)?.unwrap_or(a.text),
                    };
                    Card::Outcome(Outcome {
                        text: w.line("coach.questions.your_answers")? + &words,
                        tone: Tone::Ok,
                        mark: Mark::Check,
                        more: false,
                        hint: None,
                    })
                }
                None => Card::Questions {
                    id: c.id.clone(),
                    text: c.text.clone().filter(|t| !t.is_empty()),
                    eyebrow: match &c.title {
                        Some(t) => t.clone(),
                        None => w.line("coach.setup_needs")?,
                    },
                    count: answered_of(w, 0, questions.len())?,
                    questions: questions
                        .iter()
                        .enumerate()
                        .map(|(i, q)| {
                            Ok(QuestionLines {
                                title: format!("{}. {}", i + 1, q.text),
                                own_answer_to: w
                                    .get("coach.questions.own_answer_to", &[("text", &q.text)])?,
                                options: q
                                    .options
                                    .iter()
                                    .map(|o| {
                                        (
                                            o.label.clone(),
                                            o.description.clone().filter(|d| !d.is_empty()),
                                        )
                                    })
                                    .collect(),
                                note: q.note.clone().filter(|n| !n.is_empty()),
                            })
                        })
                        .collect::<Result<_, WordsError>>()?,
                    asked: questions.clone(),
                    something_else: w.line("coach.questions.something_else")?,
                    own_answer: w.line("coach.own_answer")?,
                    send: w.line("coach.questions.send")?,
                    chat_about: w.line("coach.questions.chat_about")?,
                    talking: w.line("coach.questions.talking")?,
                    show_again: w.line("coach.questions.show_again")?,
                },
            }
        }
        Kind::Approval => Card::Approval(Box::new(approval_lines(w, thread, c, mode, drafts)?)),
        Kind::SignIn => sign_in(w, thread, c, mode, drafts)?,
        Kind::Result => result(w, thread, shown, listed, drafts)?,
        Kind::Drive => {
            let task = match (&c.text, &c.title) {
                (Some(t), _) | (None, Some(t)) => t.clone(),
                _ => w.line("drive.drive_app")?,
            };
            match thread.answer_to(&c.id) {
                Some(a) => {
                    let declined = a.text == "declined";
                    Card::Outcome(Outcome {
                        text: if declined {
                            w.line("drive.declined_line")?
                        } else {
                            w.get("drive.coach_drove_app", &[("task", &task)])?
                        },
                        tone: if declined { Tone::Dim } else { Tone::Ok },
                        mark: if declined { Mark::Minus } else { Mark::Check },
                        more: false,
                        hint: None,
                    })
                }
                None => Card::Drive {
                    eyebrow: w.line("drive.needs_you_let_coach_drive")?,
                    task,
                    note: w.line("drive.card_note_scrolls_pauses")?,
                    gate: gate(w, mode)?,
                    not_now: Refuse {
                        kind: Kind::Drive,
                        id: c.id.clone(),
                        words: w.line("common.not_now")?,
                        answer: "declined",
                    },
                },
            }
        }
        Kind::AppEvent => match thread.answer_to(&c.id) {
            Some(a) => {
                let approved = a.text == APP_EVENT_APPROVED;
                Card::Outcome(Outcome {
                    text: match a.text.as_str() {
                        APP_EVENT_APPROVED => w.line("coach.answer.approved_short")?,
                        APP_EVENT_DECLINED => w.line("coach.answer.declined_short")?,
                        other => other.to_string(),
                    },
                    tone: if approved { Tone::Ok } else { Tone::Dim },
                    mark: if approved { Mark::Check } else { Mark::Minus },
                    more: false,
                    hint: None,
                })
            }
            None => Card::AppEvent(app_event_card(w, c, listed, mode, drafts)?),
        },
        Kind::Knob => match knob_card(w, c, listed, mode, drafts)? {
            Some(k) => Card::Knob(k),
            None => match nonblank(c.title.as_deref()).or(nonblank(c.text.as_deref())) {
                Some(t) => Card::Title(t),
                None => return Ok(None),
            },
        },
        Kind::AskTaf => match ask_taf(w, c.taf_id.as_deref(), c.text.as_deref(), listed)? {
            Some(card) => Card::AskTaf(card),
            None => return Ok(None),
        },
        // Never nothing while it waits, since it may wait on the person; once answered, it's
        // left out.
        Kind::Other => {
            if shown.answer.is_some() || thread.answer_to(&c.id).is_some() {
                return Ok(None);
            }
            Card::Unknown {
                text: w.line("coach.card_other_device")?,
                by: match &c.expires {
                    Some(at) => Some(w.get(
                        "needs_you.answer_by",
                        &[(
                            "time",
                            &crate::account_time::answer_by(w.language(), at, &now),
                        )],
                    )?),
                    None => None,
                },
            }
        }
    }))
}

/// Coach's dial card (`KnobDraftCard`): "{taf} will work like this", then the dial version
/// Coach drafted, ring by ring in tafs cloud's words, each connection's apart; "It's
/// on." once it is; "A newer card replaced this one." once another is newer; reading until
/// its taf's dial is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnobLines {
    pub eyebrow: Option<String>,
    pub body: KnobBody,
    /// Change, which goes back to Coach, and why this computer can't confirm in Confirm's
    /// place (making a dial version live is the device's, checked before it goes).
    pub change: Option<String>,
    pub gate: Option<NotReady>,
    pub one_confirmation: Option<String>,
    /// The yes to the version this card names, on the card itself: this computer's key gives it, or its phone is asked.
    pub yes: Option<VersionYes>,
    /// Decline, while that version waits for its person's answer: tafs cloud ends it, on every device.
    pub decline: Option<VersionYes>,
}

/// A change's yes, or its no: the taf, by its id at tafs cloud and its name, the version the card shows, and the button's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionYes {
    pub taf: String,
    pub name: String,
    pub version: i64,
    pub words: String,
}

/// A ring's name and its lines.
pub type Ring = (String, Vec<String>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnobBody {
    Live(String),
    /// Each connection's rings under its name (none for a draft without groups), or the
    /// draft's own words when it has no ring.
    Draft {
        groups: Vec<(Option<String>, Vec<Ring>)>,
        words: Vec<String>,
    },
    Replaced(String),
    /// Its person said no to it: tafs cloud's word for that.
    Declined(String),
    Reading,
    /// It couldn't be read, and why: said with Try again.
    Unread(Unread),
}

/// A card's part that couldn't be read: the line, Try again's words, and the taf whose dial is asked for again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub line: String,
    pub again: String,
    pub taf: String,
}

/// That a taf's dial couldn't be read, once it was asked for and didn't come; none while it's being read.
fn dial_unread(w: &WordBook, drafts: &Drafts, taf: &str) -> Result<Option<Unread>, WordsError> {
    let Some(why) = drafts.knob_errors.and_then(|e| e.get(taf)) else {
        return Ok(None);
    };
    Ok(Some(Unread {
        line: w.get("connect.approve_not_read", &[("why", why)])?,
        again: w.line("common.try_again")?,
        taf: taf.to_string(),
    }))
}

/// A draft's rings, as the iPad orders them: When, What, Where, each only with lines.
fn rings(
    w: &WordBook,
    wakes: &[String],
    what: &[String],
    results: &[String],
) -> Result<Vec<Ring>, WordsError> {
    [
        ("knob.ring.when", wakes),
        ("knob.ring.what", what),
        ("knob.ring.where", results),
    ]
    .into_iter()
    .filter(|(_, l)| !l.is_empty())
    .map(|(k, l)| Ok((w.line(k)?, l.to_vec())))
    .collect()
}

/// Decline, for version `n` of a taf listed here.
fn no_to(w: &WordBook, taf: &Listed, n: i64) -> Result<VersionYes, WordsError> {
    Ok(VersionYes {
        taf: taf.key.clone(),
        name: taf.name.clone(),
        version: n,
        words: w.line("coach.approval.decline")?,
    })
}

/// The taf that a new version's card improves (`improvedTaf`): by its id at tafs cloud, else by its agent. None for another card.
pub fn improved<'a>(c: &Component, listed: &'a [Listed]) -> Option<&'a Listed> {
    let t = c.taf.as_ref()?;
    let improves = t.improves.as_deref()?;
    listed
        .iter()
        .find(|l| l.key == improves)
        .or_else(|| listed.iter().find(|l| l.agent == improves))
        .or_else(|| listed.iter().find(|l| l.agent == t.agent))
}

/// A dial card's lines, once tafs cloud's id names its taf; none without one (its title stands).
fn knob_card(
    w: &WordBook,
    c: &Component,
    listed: &[Listed],
    mode: Mode,
    drafts: Drafts,
) -> Result<Option<KnobLines>, WordsError> {
    let Some(id) = c.taf_id.as_deref().filter(|i| !i.is_empty()) else {
        return Ok(None);
    };
    let eyebrow = match listed.iter().find(|l| l.key == id) {
        Some(l) => Some(format!("{}{}", l.name, w.line("coach.will_work_like")?)),
        None => None,
    };
    let knob = drafts.knobs.and_then(|k| k.get(id));
    let live = knob.and_then(|k| k.version);
    let draft = knob.and_then(|k| k.draft.as_ref());
    let mut lines = KnobLines {
        eyebrow,
        body: KnobBody::Reading,
        change: None,
        gate: None,
        one_confirmation: None,
        yes: None,
        decline: None,
    };
    let versions = drafts.versions.and_then(|v| v.get(id));
    let said_no = match versions
        .zip(c.version)
        .and_then(|(s, n)| s.versions.iter().find(|v| v.n == n))
    {
        Some(v) => v.said_no(w)?,
        None => None,
    };
    lines.body = match (c.version, live, draft) {
        (Some(v), Some(l), _) if l >= v => KnobBody::Live(w.line("knob.live")?),
        _ if said_no.is_some() => KnobBody::Declined(said_no.unwrap_or_default()),
        (v, _, Some(d)) if v == Some(d.version) => {
            let groups = if !d.groups.is_empty() {
                d.groups
                    .iter()
                    .map(|g| {
                        Ok((
                            Some(g.name.clone()),
                            rings(w, &g.wakes, &g.what, &g.results)?,
                        ))
                    })
                    .collect::<Result<_, WordsError>>()?
            } else {
                let r = rings(w, &d.wakes, &d.what, &d.results)?;
                if r.is_empty() {
                    vec![]
                } else {
                    vec![(None, r)]
                }
            };
            lines.change = Some(w.line("knob.change")?);
            // Of a taf listed here, and as drawn: two versions that couldn't be compared take no yes anywhere.
            let taf = listed.iter().find(|l| l.key == id);
            match taf.filter(|_| mode == Mode::Kiff && !d.unchecked) {
                Some(l) => {
                    lines.yes = Some(VersionYes {
                        taf: id.to_string(),
                        name: l.name.clone(),
                        version: d.version,
                        words: w.line("approval.approve")?,
                    })
                }
                None if d.unchecked => {}
                None => lines.gate = gate(w, mode)?,
            }
            // A no needs no comparison: also where the two versions couldn't be compared.
            lines.decline = taf
                .filter(|_| versions.is_some_and(|s| s.waits(d.version)))
                .map(|l| no_to(w, l, d.version))
                .transpose()?;
            lines.one_confirmation = (!d.unchecked)
                .then(|| w.line("knob.one_confirmation"))
                .transpose()?;
            KnobBody::Draft {
                words: if groups.is_empty() {
                    d.words.clone()
                } else {
                    vec![]
                },
                groups,
            }
        }
        // The dial that was read is from before this card, so nothing of it says that the card was replaced.
        (v, _, _)
            if knob.is_some_and(|k| {
                v.is_none_or(|v| k.version.max(k.draft.as_ref().map(|d| d.version)) >= Some(v))
            }) =>
        {
            KnobBody::Replaced(w.line("knob.replaced")?)
        }
        _ => match dial_unread(w, &drafts, id)? {
            Some(u) => KnobBody::Unread(u),
            None => KnobBody::Reading,
        },
    };
    Ok(Some(lines))
}

/// An app-event card's answers, as tafs cloud takes them: approved once the dial's approval went
/// through (on a device that signs), declined for Not now.
pub const APP_EVENT_APPROVED: &str = "approved";
pub const APP_EVENT_DECLINED: &str = "declined";

/// Coach's app-event card (approvals in Coach, as Android's `AppEventCard`): the live dial's stop
/// the card names, under the taf's own name, never in Coach's words. Approving an event is the
/// dial's own approval, signed: on this computer the gate's line stands in its place, as on the
/// dial's own Approve event, and Not now declines it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEventLines {
    /// The stop's label, in amber, once the stop is read.
    pub eyebrow: Option<String>,
    /// The taf the event wakes, by its own name.
    pub taf: Option<String>,
    /// The stop's words, when it has any.
    pub words: Option<String>,
    pub body: AppEventBody,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEventBody {
    /// The dial, or Home's list that names the taf, isn't read yet.
    Reading,
    /// The dial couldn't be read, and why: said with Try again.
    Unread(Unread),
    /// No version or stop named, another version live, no such stop, or a taf not on this
    /// computer's list: a newer dial replaced it, and nothing is answered from it.
    Replaced(String),
    /// Not waiting on the owner: tafs cloud's own word for where the stop is (its `state`), when
    /// it sends one, as Android shows it; nothing else is said for it.
    Stated(Option<String>),
    /// It waits on the owner: why this computer can't approve, in Approve's place, and Not now.
    Asks {
        gate: Option<NotReady>,
        not_now: Refuse,
    },
}

/// The stop an app-event card is drawn from: the live dial's app event named by the card's
/// `trigger`, only while the dial's live version is the card's.
pub fn app_event_stop<'a>(
    knob: &'a crate::knob::Knob,
    c: &Component,
) -> Option<&'a crate::knob::Item> {
    let (Some(version), Some(trigger)) = (c.version, c.trigger.as_deref()) else {
        return None;
    };
    if c.kind != Kind::AppEvent || knob.version != Some(version) {
        return None;
    }
    knob.wakes
        .iter()
        .find(|i| i.kind.as_deref() == Some("app_event") && i.id == trigger)
}

/// Whether a stop still waits on the owner's approval: its approval `needed`, as Android asks on
/// it alone, whatever else the stop says.
fn event_asks(i: &crate::knob::Item) -> bool {
    i.approval.as_ref().is_some_and(|a| a.state == "needed")
}

fn app_event_card(
    w: &WordBook,
    c: &Component,
    listed: &[Listed],
    mode: Mode,
    drafts: Drafts,
) -> Result<AppEventLines, WordsError> {
    let replaced = || -> Result<AppEventLines, WordsError> {
        Ok(AppEventLines {
            eyebrow: None,
            taf: None,
            words: None,
            body: AppEventBody::Replaced(w.line("knob.replaced")?),
        })
    };
    let reading = AppEventLines {
        eyebrow: None,
        taf: None,
        words: None,
        body: AppEventBody::Reading,
    };
    let Some(id) = c.taf_id.as_deref().filter(|i| !i.is_empty()) else {
        return replaced();
    };
    let Some(knob) = drafts.knobs.and_then(|k| k.get(id)) else {
        return Ok(match dial_unread(w, &drafts, id)? {
            Some(u) => AppEventLines {
                body: AppEventBody::Unread(u),
                ..reading
            },
            None => reading,
        });
    };
    let Some(stop) = app_event_stop(knob, c) else {
        return replaced();
    };
    // Never drawn without naming whose event it is: until Home's list is read, reading; a taf
    // not on it, as a replaced one.
    let Some(taf) = listed.iter().find(|l| l.key == id) else {
        return if listed.is_empty() {
            Ok(reading)
        } else {
            replaced()
        };
    };
    Ok(AppEventLines {
        eyebrow: nonblank(Some(&stop.label)),
        taf: Some(taf.name.clone()),
        words: nonblank(Some(&stop.words)),
        body: if event_asks(stop) {
            AppEventBody::Asks {
                gate: gate(w, mode)?,
                not_now: Refuse {
                    kind: Kind::AppEvent,
                    id: c.id.clone(),
                    words: w.line("common.not_now")?,
                    answer: APP_EVENT_DECLINED,
                },
            }
        } else {
            AppEventBody::Stated(nonblank(stop.state.as_deref()))
        },
    })
}

/// `DriveRecapCard`: "What I did", the task, each step with what it touched, then why it ended:
/// tafs cloud's words as a caption, else the app's for its reason.
fn drive_recap(w: &WordBook, d: &crate::coach::DriveRecap) -> Result<Line, WordsError> {
    let steps = d
        .steps
        .iter()
        .map(|s| match &s.touched {
            Some((words, taf)) => {
                let taf = taf.as_ref().map(|t| format!(" · {t}")).unwrap_or_default();
                format!("{} · {words}{taf}", s.line)
            }
            None => s.line.clone(),
        })
        .collect();
    let ended = match d.words.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        // `DriveSession.sentence`: its first letter a capital.
        Some(said) => {
            let mut c = said.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        }
        None => w.line(match d.why.as_deref() {
            Some("owner_took_over") => "drive.ended.owner_took_over",
            Some("left_app") => "drive.ended.left_app",
            Some("stopped") => "drive.ended.stopped",
            Some("locked") => "drive.ended.locked",
            Some("signed_out") => "drive.ended.signed_out",
            Some("halted") => "drive.ended.halted",
            Some("done") => "drive.ended.done",
            Some("idle") => "drive.ended.idle",
            Some("replaced") => "drive.ended.replaced",
            _ => "drive.ended.other",
        })?,
    };
    Ok(Line::Drive {
        eyebrow: w.line("drive.what_i_did")?,
        task: d.task.clone(),
        none: if d.steps.is_empty() {
            Some(w.line("drive.no_step_done")?)
        } else {
            None
        },
        steps,
        ended,
    })
}

/// Coach's screen from its thread. `listed`: the account's tafs, to open the one a result set up.
pub fn lines(
    w: &WordBook,
    thread: &SetupThread,
    listed: &[Listed],
    mode: Mode,
    now: DateTime<Utc>,
) -> Result<CoachLines, WordsError> {
    lines_while(
        w,
        thread,
        listed,
        mode,
        now,
        Here {
            thinking: thread.working.is_some(),
            unsent: false,
            drawn: &[],
            drafts: Drafts {
                read: &HashMap::new(),
                errors: &HashMap::new(),
                grants: None,
                grants_failed: false,
                knobs: None,
                knob_errors: None,
                versions: None,
                key_approves: false,
                approving: None,
                kinds: None,
            },
            live: None,
            streaming: false,
        },
    )
}

/// The Card step of approval `id` as it stands now, here or on the phone: the Card it draws, or none where the step
/// isn't offered any more. A press is for the Card that was drawn, so it goes on only when this is still that very one:
/// its version, its lines, and the person's own kinds on it.
pub fn card_step(
    w: &WordBook,
    c: &crate::coach_send::Conversation,
    id: &str,
    now: DateTime<Utc>,
) -> Option<Option<DraftShown>> {
    let lines = conversation_lines(w, c, &[], Mode::Kiff, now).ok()?.lines;
    lines.into_iter().rev().find_map(|l| match l {
        Line::Card {
            card: Card::Approval(a),
            ..
        } if [&a.approve, &a.card_on_phone]
            .into_iter()
            .flatten()
            .any(|s| s.id == id) =>
        {
            Some(a.draft)
        }
        _ => None,
    })
}

/// The approvals still waiting whose Card KIFF has signed already, by their draft and version: signed on the phone while
/// nobody here was there to say so. tafs cloud is told of each, and nothing is signed.
pub fn signed_unsaid(
    w: &WordBook,
    c: &crate::coach_send::Conversation,
    now: DateTime<Utc>,
) -> Vec<(String, String)> {
    c.thread
        .components
        .iter()
        .filter_map(|s| {
            let d = c.drafts.get(s.component.draft.as_ref()?)?;
            (d.signed() && card_step(w, c, &s.component.id, now).is_some())
                .then(|| (s.component.id.clone(), format!("{}:{}", d.id, d.version)))
        })
        .collect()
}

/// Coach's screen as the conversation holds it here: at work while tafs cloud says so or the
/// owner just wrote (`setupThinking`), and with no empty chat's words over a message not sent.
pub fn conversation_lines(
    w: &WordBook,
    c: &crate::coach_send::Conversation,
    listed: &[Listed],
    mode: Mode,
    now: DateTime<Utc>,
) -> Result<CoachLines, WordsError> {
    let mut lines = lines_while(
        w,
        &c.thread,
        listed,
        mode,
        now,
        Here {
            thinking: c.thinking(),
            unsent: !c.unsent.is_empty(),
            drawn: &c.drawn,
            drafts: Drafts {
                read: &c.drafts,
                errors: &c.draft_errors,
                grants: c.grants.as_deref(),
                grants_failed: c.grants_failed,
                knobs: Some(&c.knobs),
                knob_errors: Some(&c.knob_errors),
                versions: Some(&c.versions),
                key_approves: c.key_approves,
                approving: c.approving.as_deref(),
                kinds: Some(c),
            },
            live: c.live.as_ref().map(|l| (l, &c.live_before)),
            streaming: !c.live_text().is_empty(),
        },
    )?;
    lines.live_text = Some(c.live_text()).filter(|t| !t.is_empty());
    // A conversation on a taf, empty: what it's about, and ways to start on it.
    if let (Some(i), true) = (&c.improving, lines.starts.is_some()) {
        let improve = w.get("coach.improve_taf", &[("taf", &i.name)])?;
        lines.starts = None;
        lines.improve = Some(ImproveLines {
            about: w.line("coach.what_conversation_about")?,
            new_taf: w.line("home.new_taf")?,
            improve,
            line: w.get("coach.improve_line", &[("name", &i.name)])?,
            examples: [
                "coach.improve.how_is_it_going",
                "coach.improve.why_refused",
                "coach.improve.cant_find_work",
            ]
            .into_iter()
            .map(|k| w.line(k))
            .collect::<Result<_, _>>()?,
        });
    }
    Ok(lines)
}

/// What the conversation holds here beside the thread: Coach at work or awaited, a message not
/// sent, and the order drawn.
struct Here<'a> {
    thinking: bool,
    unsent: bool,
    drawn: &'a [crate::coach::Entry],
    drafts: Drafts<'a>,
    /// The answer streaming now, and the thread's items when it was asked for.
    live: Option<(&'a crate::stream::LiveAnswer, &'a HashSet<String>)>,
    /// Its words are being written, and the thread doesn't hold them yet (`setupLiveText`).
    streaming: bool,
}

fn lines_while(
    w: &WordBook,
    thread: &SetupThread,
    listed: &[Listed],
    mode: Mode,
    now: DateTime<Utc>,
    here: Here,
) -> Result<CoachLines, WordsError> {
    let Here {
        thinking,
        unsent,
        drawn,
        drafts,
        live,
        streaming,
    } = here;
    // Text first, then its card (`textBeforeCards`): while Coach's answer is still being
    // written, the cards that come with it wait, so a question never shows above words still
    // arriving.
    let last_owner = thread
        .items()
        .iter()
        .filter_map(|i| match i {
            Item::Message(m) if m.from == From::Owner => Some(m.at),
            _ => None,
        })
        .max();
    // An answer to a card the thread shows reads once, as the card's outcome: no bubble repeats
    // it. One that didn't go through keeps its bubble, which says so.
    let owner_text = |i: &Item| match i {
        Item::Message(m) if m.from == From::Owner => Some(m.text.clone()),
        _ => None,
    };
    let items: Vec<Item> = thread
        .items()
        .into_iter()
        .filter(|item| match item {
            Item::Message(m) if m.from == From::Owner => !Answer::parse(&m.text).is_some_and(|a| {
                !a.failed() && thread.components.iter().any(|c| c.component.id == a.id)
            }),
            Item::Component(c) => !(streaming && last_owner.is_none_or(|o| c.first_at > o)),
            _ => true,
        })
        .collect();
    // In the order already drawn: nothing moves when tafs cloud's copy lands, and a late line goes in at its own time.
    let at = |i: &Item| thread.drawn_at(i);
    let items =
        crate::coach::steady_order(items, drawn, Item::id, at, owner_text, Item::on_its_way);
    let order = items
        .iter()
        .map(|i| crate::coach::Entry {
            id: i.id(),
            owner_text: owner_text(i),
        })
        .collect();
    // The answer streaming now starts at the first item it recorded: its work block goes just
    // before it, under what started it, so it folds in place to "Worked for" when it ends.
    let first_of_run = live.and_then(|(_, before)| {
        items.iter().position(|item| match item {
            Item::Message(m) if m.from == From::Owner => false,
            _ => !before.contains(&item.id()),
        })
    });
    let mut live_at = None;
    let mut out = Vec::new();
    let mut pins = Vec::new();
    // A header where a day starts, in the account's zone, over a card as over a message.
    let days: Vec<_> = items
        .iter()
        .map(|item| crate::account_time::day(&item.at()))
        .collect();
    for (i, item) in items.iter().enumerate() {
        if Some(i) == first_of_run {
            live_at = Some(out.len());
        }
        if crate::chat_time::starts_day(&days, i) {
            out.push(Line::Day(crate::chat_time::day(w, &item.at(), &now)?));
        }
        match item {
            Item::Message(m) => {
                if m.from == From::Owner {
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
                if let Some(line) = message(w, thread, m)? {
                    out.push(line)
                }
            }
            Item::Component(c) => {
                if let Some(card) = card(w, thread, c, listed, mode, drafts, now)? {
                    out.push(Line::Card {
                        card_ref: c.card_ref(),
                        card,
                    });
                }
            }
            Item::Drive(d) => out.push(drive_recap(w, d)?),
        }
    }
    let say = |l: &crate::coach::CoachLine| format!("{}: {}", l.taf, l.said);
    let away: Vec<String> = thread
        .coach_lines
        .iter()
        .filter(|l| l.away == Some(true))
        .map(say)
        .collect();
    let steering = match &thread.steering {
        Some(s) if !s.over() => {
            let note = w.line(if s.status == "PAUSED" {
                "chat.steer.coach_reads_paused"
            } else {
                "chat.steer.coach_reads_next"
            })?;
            s.untaken
                .iter()
                .map(|m| (m.text.clone(), note.clone()))
                .collect()
        }
        _ => vec![],
    };
    Ok(CoachLines {
        title: w.line("coach.title")?,
        plan: thread.plan().map(|p| plan_lines(w, p)).transpose()?,
        starts: if items.is_empty() && !thinking && !unsent {
            Some((
                w.line("coach.ask_anything")?,
                w.line("coach.ask_anything_line")?,
            ))
        } else {
            None
        },
        improve: None,
        lines: out,
        away: if away.is_empty() {
            None
        } else {
            Some((w.line("coach.away")?, away))
        },
        coach_lines: thread
            .coach_lines
            .iter()
            .filter(|l| l.away != Some(true))
            .map(say)
            .collect(),
        thinking: if thinking && live.is_none() {
            Some(w.line("chat.answering")?)
        } else {
            None
        },
        live: match live {
            Some((l, _)) => live_work_lines(w, l, |tool| taf_activity_words(w, tool).map(Some))?
                .map(|work| (work, live_at)),
            None => None,
        },
        live_text: None,
        pins,
        steering,
        queued: match thread.steering.as_ref().and_then(|s| s.held.as_ref()) {
            Some(m) => Some((m.text.clone(), w.line("chat.held")?)),
            None => None,
        },
        order,
    })
}

/// A message's line. Coach never asks for a call's turns (`coach::messages` leaves them out), so
/// one is drawn as nothing, never as typed or as Coach's.
fn message(
    w: &WordBook,
    thread: &SetupThread,
    m: &ChatMessage,
) -> Result<Option<Line>, WordsError> {
    Ok(Some(match m.from {
        From::OwnerSpoken | From::Voice => return Ok(None),
        From::Owner => Line::Owner {
            text: owner_words(w, thread, &m.text)?,
            answered: if m.answers.is_some() {
                Some(w.line("chat.answered_card_above")?)
            } else {
                None
            },
            files: m.attachments.clone(),
            sent: crate::chat_time::time(w.language(), &m.at),
            at: m.at,
        },
        // A run's start keeps its own line, with its time in it.
        From::Taf if m.kind == MessageKind::Kickoff => Line::Kickoff(w.get(
            "chat.run_started_with",
            &[
                ("time", &crate::chat_time::time(w.language(), &m.at)),
                ("text", &m.text),
            ],
        )?),
        From::Taf => Line::Coach {
            work: m
                .work
                .as_ref()
                .map(|work| work_lines(w, work))
                .transpose()?,
            text: m.text.clone(),
            report: crate::report::reportable(m),
            id: m.id(),
            at: m.at,
            page_turn: m.page_turn,
            sent: crate::chat_time::time(w.language(), &m.at),
        },
    }))
}

/// An answer still being written, with what it's in the middle of closed, so no Markdown symbol
/// shows while it streams (`MarkdownBlock.healed`, kiff/tafs#285): bold or inline code left open,
/// a link whose address isn't in yet (its text shows). Inside an open code block, nothing changes.
pub fn healed(text: &str) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let fences = lines.iter().filter(|l| l.trim().starts_with("```")).count();
    if fences % 2 != 0 {
        return text.to_string();
    }
    let Some(last) = lines.pop() else {
        return text.to_string();
    };
    let mut last = last.to_string();
    // "[words](address…" with the address still coming: its words. Then "[words…": its words.
    let opens: Vec<usize> = last.match_indices('[').map(|(i, _)| i).collect();
    for &i in &opens {
        let rest = &last[i + 1..];
        if let Some(j) = rest.find("](") {
            if !rest[..j].contains(']') && closing_paren(&rest[j + 2..]).is_none() {
                last = format!("{}{}", &last[..i], &rest[..j]);
                break;
            }
        }
    }
    if let Some(i) = last
        .match_indices('[')
        .map(|(i, _)| i)
        .find(|&i| !last[i + 1..].contains(']'))
    {
        last = format!("{}{}", &last[..i], &last[i + 1..]);
    }
    // "[words]" at the very end, its address not begun: its words too. (Paced, an answer can stop
    // there for a frame; the iPad paces what it drew, so never does.)
    if last.ends_with(']') {
        if let Some(i) = last.rfind('[') {
            let inside = &last[i + 1..last.len() - 1];
            if !inside.contains(']') {
                last = format!("{}{}", &last[..i], inside);
            }
        }
    }
    // A mark just opened, with nothing after it yet ("Refunded **"), goes until its words come.
    // One right after a word closes what it opened, and stays.
    while let Some(end) = last.chars().last().filter(|c| matches!(c, '*' | '_' | '`')) {
        let before = last.trim_end_matches(end);
        if before.chars().last().is_some_and(|c| !c.is_whitespace()) {
            break;
        }
        last = before.to_string();
    }
    if last.split("**").count() % 2 == 0 {
        // Stopped inside the closing "**" ("**$20*"): that lone "*" is its first half, not an
        // italic's close (one is when the single stars pair up), so it goes before "**" closes it.
        let singles = last.replace("**", "").matches('*').count();
        if singles % 2 == 1 && last.ends_with('*') && !last.ends_with("**") {
            last.pop();
        }
        last.push_str("**");
    }
    if last.matches('`').count() % 2 == 1 {
        last.push('`');
    }
    lines.push(&last);
    lines.join("\n")
}

/// The first `count` characters of an answer being written, healed (`SteadyMarkdown`'s `visible`).
pub fn healed_prefix(text: &str, count: usize) -> String {
    healed(&text.chars().take(count).collect::<String>())
}

/// A part of an answer, in its order: its words, or a table's rows, the header first (`MarkdownBlock.Kind.table`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerPart {
    Words(String),
    Table(Vec<Vec<String>>),
}

/// A table row's cells: the text between its pipes, without the outer ones. A pipe written as \\| stays in its cell.
fn cells(line: &str) -> Vec<String> {
    let row = line.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = match row.strip_suffix('|') {
        Some(r) if !r.ends_with('\\') => r,
        _ => row,
    };
    row.replace("\\|", "\u{1f}")
        .split('|')
        .map(|c| c.replace('\u{1f}', "|").trim().to_string())
        .collect()
}

/// An answer's words and its tables, by the iPad's rules (`MarkdownBlock.parse`): a header, its |---| line and the rows;
/// anything less is text, as written, and so is all that stands in a code block. Every row has the header's cells: one that
/// has fewer is filled up, and what one has more stands in its last cell, so that nothing written is left out.
pub fn answer_parts(text: &str) -> Vec<AnswerPart> {
    let rule = |l: &str| {
        let c = cells(l);
        c.len() >= 2
            && c.iter()
                .all(|c| c.contains('-') && c.chars().all(|c| c == '-' || c == ':'))
    };
    let lines: Vec<&str> = text.lines().collect();
    let (mut parts, mut words, mut code, mut at) = (vec![], Vec::<&str>::new(), false, 0);
    while at < lines.len() {
        let line = lines[at].trim();
        if line.starts_with("```") {
            code = !code;
        }
        let head = cells(line);
        let table = !code
            && line.starts_with('|')
            && head.len() >= 2
            && lines.get(at + 1).is_some_and(|l| rule(l));
        if !table {
            words.push(lines[at]);
            at += 1;
            continue;
        }
        let said = words.join("\n");
        if !said.trim().is_empty() {
            parts.push(AnswerPart::Words(said.trim_matches('\n').to_string()));
        }
        words.clear();
        let mut rows = vec![head];
        at += 2;
        while let Some(l) = lines.get(at).filter(|l| l.contains('|')) {
            let mut row = cells(l);
            let wide = rows[0].len();
            if row.len() > wide {
                let last = row.split_off(wide - 1).join(" | ");
                row.push(last);
            }
            row.resize(wide, String::new());
            rows.push(row);
            at += 1;
        }
        parts.push(AnswerPart::Table(rows));
    }
    let said = words.join("\n");
    if !said.trim().is_empty() || parts.is_empty() {
        parts.push(AnswerPart::Words(said.trim_start_matches('\n').to_string()));
    }
    parts
}

/// Coach's Markdown as Pango markup (`MarkdownText`), the parts Coach writes: headings, lists,
/// bold, italic, code and links (their words). Everything else is its text, escaped.
pub fn markup(text: &str) -> String {
    markup_as(text, false, false)
}

/// [`markup`], each link's words a Pango link to its address as written (`<a href>`), for a label
/// that answers every click itself through `chat_links` (what opens, what asks, what won't). A
/// bare `https://` address outside code is a link too, its words the address shown readable
/// (`chat_links::readable`, the iPad's `ChatLinks.bare`). Nothing else ever draws a link.
pub fn linked_markup(text: &str) -> String {
    markup_as(text, true, false)
}

/// [`linked_markup`] of the first `count` characters of an answer being revealed, healed
/// ([`healed_prefix`]). A bare address the cut falls inside is drawn as text until all of it shows:
/// part of it would open another address, and the iPad's `RevealingBubble` links only whole ones.
pub fn revealed_markup(text: &str, count: usize) -> String {
    let cut = text
        .char_indices()
        .nth(count)
        .map_or(text.len(), |(i, _)| i);
    let inside = crate::chat_links::bare(text)
        .iter()
        .any(|&(start, end)| start < cut && cut < end);
    markup_as(&healed_prefix(text, count), true, inside)
}

/// Where a link's address ends: at the `)` that closes it, the ones inside it balanced, so an
/// address with parentheses in it (a wiki page's) stays whole. None when it never closes.
fn closing_paren(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(i),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where a link stands in a line while its line is formatted: a private-use pair around its
/// number, which Markdown never writes.
const LINK_OPEN: char = '\u{E000}';
const LINK_CLOSE: char = '\u{E001}';

/// Bold and italic while a line is formatted, private-use too, so a bare address is read between
/// them and never takes one with it.
const BOLD_OPEN: char = '\u{E002}';
const BOLD_CLOSE: char = '\u{E003}';
const ITALIC_OPEN: char = '\u{E004}';
const ITALIC_CLOSE: char = '\u{E005}';

/// One of the marks a line carries while it's formatted.
fn is_mark(c: char) -> bool {
    ('\u{E000}'..='\u{E005}').contains(&c)
}

/// A link found in a line: its words, its address as written, and whether it was a bare address.
struct Found {
    words: String,
    href: String,
    bare: bool,
}

fn markup_as(text: &str, linked: bool, hold: bool) -> String {
    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
    /// One pair of a marker around words, each pair on the same line.
    fn pairs(s: &str, marker: &str, open: &str, close: &str) -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(start) = rest.find(marker) {
            let after = &rest[start + marker.len()..];
            match after.find(marker) {
                Some(end) if end > 0 && !after[..end].starts_with(' ') => {
                    out.push_str(&rest[..start]);
                    out.push_str(open);
                    out.push_str(&after[..end]);
                    out.push_str(close);
                    rest = &after[end + marker.len()..];
                }
                _ => {
                    out.push_str(&rest[..start + marker.len()]);
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }
    /// Bold and italic read as marks in the text, before it's escaped ([`tags`] draws them).
    fn emphasis_marks(s: &str) -> String {
        let bold = (BOLD_OPEN.to_string(), BOLD_CLOSE.to_string());
        let t = pairs(s, "**", &bold.0, &bold.1);
        let t = pairs(&t, "__", &bold.0, &bold.1);
        pairs(&t, "*", &ITALIC_OPEN.to_string(), &ITALIC_CLOSE.to_string())
    }
    /// Each bold or italic mark in escaped text as its Pango tag.
    fn tags(s: &str) -> String {
        s.replace(BOLD_OPEN, "<b>")
            .replace(BOLD_CLOSE, "</b>")
            .replace(ITALIC_OPEN, "<i>")
            .replace(ITALIC_CLOSE, "</i>")
    }
    fn emphasis(s: &str) -> String {
        tags(&escape(&emphasis_marks(s)))
    }
    /// Each bare address in `s` as a mark for the link it notes in `found`: its readable words,
    /// drawn as they are, and its address as written. Read after bold and italic, as the iPad
    /// reads its Markdown first, so an address never takes a closing mark with it. With `hold`,
    /// the address the cut falls inside, the last in the line, stays text: after its match come only
    /// marks and the characters `bare` trims from an address's end (its own dots, until the next
    /// letter shows), so a cut just after one of them still holds it.
    fn bare(s: &str, list: &mut Vec<Found>, hold: bool) -> String {
        // The runs between marks, each read on its own.
        let mut runs = Vec::new();
        let mut from = 0;
        for (i, c) in s.char_indices() {
            if is_mark(c) {
                runs.push(from..i);
                from = i + c.len_utf8();
            }
        }
        runs.push(from..s.len());
        let mut out = String::new();
        let mut done = 0;
        for run in runs {
            let text = &s[run.clone()];
            for (start, end) in crate::chat_links::bare(text) {
                if hold
                    && s[run.start + end..]
                        .chars()
                        .all(|c| is_mark(c) || crate::chat_links::TRIMMED.contains(c))
                {
                    continue;
                }
                out.push_str(&s[done..run.start + start]);
                out.push(LINK_OPEN);
                out.push_str(&list.len().to_string());
                out.push(LINK_CLOSE);
                let address = &text[start..end];
                list.push(Found {
                    words: crate::chat_links::readable(address),
                    href: address.to_string(),
                    bare: true,
                });
                done = run.start + end;
            }
        }
        out.push_str(&s[done..]);
        out
    }
    /// Each link as its words; when `found` is given, as a mark for the link it notes there
    /// (its words and its address, a title after it left off).
    fn links(s: &str, mut found: Option<&mut Vec<Found>>) -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(open) = rest.find('[') {
            let after = &rest[open + 1..];
            if let Some(close) = after.find("](") {
                if let Some(end) = closing_paren(&after[close + 2..]) {
                    out.push_str(&rest[..open]);
                    let words = &after[..close];
                    match found.as_deref_mut() {
                        Some(list) => {
                            let target = after[close + 2..close + 2 + end].trim();
                            let href = match target.split_once(' ') {
                                Some((u, title)) if title.trim_start().starts_with('"') => u,
                                _ => target,
                            };
                            out.push(LINK_OPEN);
                            out.push_str(&list.len().to_string());
                            out.push(LINK_CLOSE);
                            list.push(Found {
                                words: words.to_string(),
                                href: href.to_string(),
                                bare: false,
                            });
                        }
                        None => out.push_str(words),
                    }
                    rest = &after[close + 2 + end + 1..];
                    continue;
                }
            }
            out.push_str(&rest[..open + 1]);
            rest = after;
        }
        out.push_str(rest);
        out
    }
    fn inline(s: &str, linked: bool, hold: bool) -> String {
        // Code first, so nothing inside it is read as formatting.
        let mut out = String::new();
        let parts: Vec<&str> = s.split('`').collect();
        for (i, part) in parts.iter().enumerate() {
            if i % 2 == 1 && i + 1 < parts.len() {
                out.push_str("<tt>");
                out.push_str(&escape(part));
                out.push_str("</tt>");
            } else {
                if i % 2 == 1 {
                    // A backtick never closed is itself.
                    out.push('`');
                }
                // The text's own marks are taken out first, so only ours stand in it.
                let plain: String = part.chars().filter(|c| !is_mark(*c)).collect();
                let mut found = Vec::new();
                let marked = emphasis_marks(&links(&plain, linked.then_some(&mut found)));
                let marked = if linked {
                    bare(&marked, &mut found, hold && i + 1 == parts.len())
                } else {
                    marked
                };
                out.push_str(&with_links(&tags(&escape(&marked)), &found));
            }
        }
        out
    }
    /// Each mark as its link: its words, formatted, inside `<a href>` with the address escaped
    /// for an attribute.
    fn with_links(t: &str, found: &[Found]) -> String {
        if found.is_empty() {
            return t.to_string();
        }
        let mut out = String::new();
        let mut rest = t;
        while let Some(open) = rest.find(LINK_OPEN) {
            out.push_str(&rest[..open]);
            let after = &rest[open + LINK_OPEN.len_utf8()..];
            let Some(close) = after.find(LINK_CLOSE) else {
                rest = after;
                continue;
            };
            if let Some(link) = after[..close]
                .parse::<usize>()
                .ok()
                .and_then(|n| found.get(n))
            {
                let href = escape(&link.href)
                    .replace('"', "&quot;")
                    .replace('\'', "&apos;");
                // A bare address's words are an address, never formatting. A written link's
                // words that read as its own address show it readable; ones that name another site
                // get the real one after them, styled as the words start, part of the link.
                let words = if link.bare {
                    escape(&link.words)
                } else {
                    let marked = emphasis_marks(&link.words);
                    let plain: String = marked.chars().filter(|c| !is_mark(*c)).collect();
                    let lead: String = marked
                        .chars()
                        .take_while(|c| *c == BOLD_OPEN || *c == ITALIC_OPEN)
                        .collect();
                    let styled = |s: &str| {
                        let close: String = lead
                            .chars()
                            .rev()
                            .map(|c| {
                                if c == BOLD_OPEN {
                                    BOLD_CLOSE
                                } else {
                                    ITALIC_CLOSE
                                }
                            })
                            .collect();
                        tags(&format!("{lead}{}{close}", escape(s)))
                    };
                    match crate::chat_links::link_words(&plain, &link.href) {
                        crate::chat_links::LinkWords::AsWritten => emphasis(&link.words),
                        crate::chat_links::LinkWords::Readable(shown) => styled(&shown),
                        crate::chat_links::LinkWords::Noted(site) => {
                            emphasis(&link.words) + &styled(&format!(" ({site})"))
                        }
                    }
                };
                out.push_str(&format!("<a href=\"{href}\">{words}</a>"));
            }
            rest = &after[close + LINK_CLOSE.len_utf8()..];
        }
        out.push_str(rest);
        out
    }
    let last = text.lines().count().saturating_sub(1);
    text.lines()
        .enumerate()
        .map(|(n, l)| {
            // Only the last line can end inside an address being revealed.
            let hold = hold && n == last;
            let t = l.trim_start();
            let indent = &l[..l.len() - t.len()];
            if let Some(h) = t
                .strip_prefix("### ")
                .or(t.strip_prefix("## "))
                .or(t.strip_prefix("# "))
            {
                format!("<b>{}</b>", inline(h, linked, hold))
            } else if let Some(item) = t.strip_prefix("- ").or(t.strip_prefix("* ")) {
                format!("{indent}• {}", inline(item, linked, hold))
            } else {
                format!("{indent}{}", inline(t, linked, hold))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn book() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    /// A card of a kind this app can't draw (Android's `UnknownCard`, tafs#3607): kept and said
    /// while it waits, with its answer-by when it carries `expires`; left out once answered; and a
    /// card whose type is empty still doesn't read.
    #[test]
    fn a_card_of_a_kind_this_app_cant_draw_says_so_while_it_waits() {
        let shown = |component: Value, answer: Option<Value>| {
            let mut s = json!({"at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2",
                               "component": component, "key": "sess1#x"});
            if let Some(a) = answer {
                s["answer"] = a;
            }
            s
        };
        let cards = |items: Vec<Value>| {
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": items})), now());
            conversation_lines(&book(), &c, &[], Mode::Kiff, now())
                .unwrap()
                .lines
                .into_iter()
                .filter_map(|l| match l {
                    Line::Card { card, .. } => Some(card),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let other_device = book().line("coach.card_other_device").unwrap();
        assert!(other_device.contains("newer tafs"));

        // Waiting, with no expires: the line alone.
        assert_eq!(
            cards(vec![shown(
                json!({"type": "install_from_mars", "id": "x"}),
                None
            )]),
            [Card::Unknown {
                text: other_device.clone(),
                by: None
            }]
        );
        // With expires: "answer by" its time; a time that doesn't read is none, and the card still reads.
        let at = DateTime::parse_from_rfc3339("2026-10-16T13:10:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let by = book()
            .get(
                "needs_you.answer_by",
                &[("time", &crate::account_time::zoned_short_time("en", &at))],
            )
            .unwrap();
        assert_eq!(
            cards(vec![shown(
                json!({"type": "install_from_mars", "id": "x", "expires": "2026-10-16T13:10:00Z"}),
                None
            )]),
            [Card::Unknown {
                text: other_device.clone(),
                by: Some(by)
            }]
        );
        assert_eq!(
            cards(vec![shown(
                json!({"type": "install_from_mars", "id": "x", "expires": "soon"}),
                None
            )]),
            [Card::Unknown {
                text: other_device.clone(),
                by: None
            }]
        );
        // Answered: left out.
        assert!(cards(vec![shown(
            json!({"type": "install_from_mars", "id": "x"}),
            Some(json!({"state": "answered", "words": "Approved"}))
        )])
        .is_empty());
        // An empty type, or no id: the card doesn't read, and the thread still does.
        assert!(cards(vec![
            shown(json!({"type": "", "id": "x"}), None),
            shown(json!({"type": "install_from_mars"}), None)
        ])
        .is_empty());
        // A kind this app knows that draws nothing on purpose stays silent.
        assert!(cards(vec![shown(json!({"type": "steps", "id": "plan"}), None)]).is_empty());
    }

    #[test]
    fn an_empty_conversation_on_a_taf_says_so_and_offers_first_messages() {
        let w = book();
        let mut c = crate::coach_send::Conversation::default();
        c.improve("taf_1", "Rae");
        let l = conversation_lines(&w, &c, &[], Mode::Kiff, now()).unwrap();
        assert_eq!(l.starts, None);
        let i = l.improve.unwrap();
        assert_eq!(
            (i.new_taf.as_str(), i.improve.as_str()),
            ("New taf", "Improve Rae")
        );
        assert!(i.line.contains("what Rae did"));
        assert_eq!(
            i.examples,
            [
                "How is it going?",
                "Why was something refused or held?",
                "It can't find the work it should do"
            ]
        );
        // On no taf: Coach's own empty chat.
        c.new_chat();
        let l = conversation_lines(&w, &c, &[], Mode::Kiff, now()).unwrap();
        assert!(l.improve.is_none() && l.starts.is_some());
    }

    #[test]
    fn the_live_work_shows_the_step_running_and_those_done() {
        use crate::stream::{LiveAnswer, StepStatus as Live};
        let w = book();
        let words = |tool: &str| activity_words(&w, tool);
        let mut live = LiveAnswer::new(0);
        // Nothing yet: the live line alone, "Thinking…".
        let l = live_work_lines(&w, &live, words).unwrap().unwrap();
        assert_eq!((l.line.as_str(), l.steps.len()), ("Thinking…", 0));
        // Only writing, with no step taken: nothing.
        live.text.push_str("Here");
        assert_eq!(live_work_lines(&w, &live, words).unwrap(), None);
        // A step running is the line; one done, and a failed try of it, are one row under it.
        live.began("kiff_draft", None, Some("c1"));
        live.ended(Some("c1"), Live::Error);
        live.began("kiff_draft", None, Some("c2"));
        live.ended(Some("c2"), Live::Done);
        live.began(
            "planque",
            Some("Checking your Stripe connection…"),
            Some("c3"),
        );
        let l = live_work_lines(&w, &live, words).unwrap().unwrap();
        assert_eq!(l.line, "Checking your Stripe connection…");
        assert_eq!(l.steps.len(), 1);
        assert_eq!(l.steps[0].status, StepStatus::Done);
        assert_eq!(l.steps[0].note.as_deref(), Some("2 tries"));
        // Held: its mark; tafs cloud's live line takes over.
        live.ended(None, Live::Held);
        live.state = Some(crate::stream::LiveState {
            state: "waiting_for_you".into(),
            words: None,
        });
        let l = live_work_lines(&w, &live, words).unwrap().unwrap();
        assert_eq!(l.line, "Waiting for you");
        assert_eq!(l.steps.last().unwrap().status, StepStatus::Held);
    }

    #[test]
    fn the_needs_you_bar_says_what_waits() {
        let w = book();
        let bar = |v: Value| {
            let c = crate::coach::Component::read(&v).unwrap();
            needs_you_bar(&w, &c).unwrap()
        };
        assert_eq!(
            bar(json!({"type": "approval", "id": "a", "service": "Stripe"})),
            "Needs you · approve Stripe"
        );
        assert_eq!(
            bar(json!({"type": "approval", "id": "a"})),
            "Needs you · approve"
        );
        assert_eq!(
            bar(json!({"type": "sign_in", "id": "s", "service": "Gmail"})),
            "Needs you · sign in at Gmail"
        );
        assert_eq!(
            bar(json!({"type": "drive", "id": "d"})),
            "Needs you · let Coach drive"
        );
        assert_eq!(
            bar(json!({"type": "questions", "id": "q"})),
            "Needs you · a question"
        );
    }

    fn contract() -> Value {
        let path = format!(
            "{}/../../shared/contracts/coach-conversation.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap()["answer"].clone()
    }

    fn read(v: &Value) -> SetupThread {
        SetupThread::read(&serde_json::to_vec(v).unwrap()).unwrap()
    }

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-10-16T13:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    /// A thread with one approval naming KIFF's draft `drf_s1`, answered with `answer` or waiting.
    fn approval_thread(answer: Option<&str>) -> crate::coach_send::Conversation {
        let mut card = json!({
            "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
            "component": {"type": "approval", "id": "card", "title": "Refunds' Card",
                          "text": "Approve the Card Refunds works under.", "draft": "drf_s1",
                          "waits": "owner"},
            "key": "sess1#card"
        });
        if let Some(a) = answer {
            card["answer"] = json!({"state": "answered", "words": a, "answer": a, "at": "2026-10-16T12:00:40.000Z"});
        }
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [card]})), now());
        c
    }

    fn approval_of(c: &crate::coach_send::Conversation) -> ApprovalLines {
        let l = conversation_lines(&book(), c, &[], Mode::Kiff, now()).unwrap();
        l.lines
            .into_iter()
            .find_map(|l| match l {
                Line::Card {
                    card: Card::Approval(a),
                    ..
                } => Some(*a),
                _ => None,
            })
            .unwrap()
    }

    /// A question card settled with no answer on it (written past, taken back, or let go) is one folded line by its state,
    /// with no choice left to tap; one answered by its choices reads as before; one waiting draws its choices.
    #[test]
    fn a_question_card_written_past_folds_to_one_line() {
        let card_of = |answer: serde_json::Value| {
            let card = json!({
                "at": "2026-10-16T12:00:05.000Z", "session": "sess1", "run": "run2", "seq": 4,
                "component": {"type": "questions", "id": "limits", "title": "Refunds' limits",
                              "questions": [{"id": "per_refund", "text": "Most for one refund?",
                                             "options": [{"value": "50", "label": "€50"}]}],
                              "waits": "owner"},
                "answer": answer,
                "key": "sess1#limits"
            });
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": [card]})), now());
            let l = conversation_lines(&book(), &c, &[], Mode::Kiff, now()).unwrap();
            l.lines
                .into_iter()
                .find_map(|l| match l {
                    Line::Card { card, .. } => Some(card),
                    _ => None,
                })
                .unwrap()
        };
        // As tafs cloud serves each state, its line: written past is the person's own words; taken back is tafs cloud's words,
        // and with none, never the person's, since Coach takes a card back for any reason; let go says it stopped waiting.
        // A mark that isn't a JSON true is no mark.
        let at = "2026-10-16T12:00:20.000Z";
        for (form, answer, line) in [
            (
                "wrote",
                json!({"state": "wrote", "words": "Up to €5 each, €50 a day", "at": at}),
                "You answered in your own words.",
            ),
            (
                "taken back, words",
                json!({"state": "no_answer", "words": "Taken back by Coach", "at": at, "taken_back": true}),
                "Taken back by Coach",
            ),
            (
                "taken back, none",
                json!({"state": "no_answer", "words": "", "at": at, "taken_back": true}),
                "Coach changed this request: see below",
            ),
            (
                "let go",
                json!({"state": "no_answer", "words": "", "at": at}),
                "It stopped waiting, with no answer.",
            ),
            (
                "not true",
                json!({"state": "no_answer", "words": "Taken back by Coach", "at": at, "taken_back": "yes"}),
                "It stopped waiting, with no answer.",
            ),
        ] {
            match card_of(answer) {
                Card::Outcome(o) => {
                    assert_eq!(o.text, line, "{form}");
                    assert!(!o.more, "{form}: nothing under it to open");
                }
                other => panic!("{form}: a settled question card is drawn live: {other:?}"),
            }
        }
        // Answered by its choices: what was chosen, as before.
        match card_of(
            json!({"state": "answered", "words": "€50", "answer": "[questions limits] per_refund=50",
                             "at": "2026-10-16T12:00:20.000Z"}),
        ) {
            Card::Outcome(o) => assert_ne!(o.text, "You answered in your own words."),
            other => panic!("an answered question card: {other:?}"),
        }
        // Still waiting: its choices.
        let mut waiting = crate::coach_send::Conversation::default();
        waiting.took(
            read(&json!({"messages": [], "components": [{
                "at": "2026-10-16T12:00:05.000Z", "session": "sess1", "run": "run2", "seq": 4,
                "component": {"type": "questions", "id": "limits",
                              "questions": [{"id": "per_refund", "text": "Most for one refund?",
                                             "options": [{"value": "50", "label": "€50"}]}],
                              "waits": "owner"},
                "key": "sess1#limits"}]})),
            now(),
        );
        let l = conversation_lines(&book(), &waiting, &[], Mode::Kiff, now()).unwrap();
        assert!(l.lines.iter().any(|l| matches!(
            l,
            Line::Card {
                card: Card::Questions { .. },
                ..
            }
        )));
    }

    fn draft(status: &str) -> AgentDraft {
        AgentDraft::read(
            json!({"id": "drf_s1", "agent_id": "refunds-x", "status": status, "version": "v1",
                   "label": "Refunds", "cards": [{"lines": ["Refund a payment: up to €5 each"]}]})
            .to_string()
            .as_bytes(),
        )
        .unwrap()
    }

    /// Attack: a taf with no app has no Card, so nothing stood on its approval, and the yes signed what it's for unread.
    #[test]
    fn a_job_alone_is_drawn_or_the_draft_isnt_offered() {
        let with = |title: &str| {
            let mut c = approval_thread(None);
            let d = json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1", "label": "Refunds",
                "no_tools": true, "job": "answer refunds", "card_title": title});
            c.took_draft(
                "drf_s1",
                Ok(AgentDraft::read(d.to_string().as_bytes()).unwrap()),
            );
            approval_of(&c).draft
        };
        let quoted = "Refunds' Card: \u{201C}answer refunds\u{201D}";
        match with(quoted) {
            Some(DraftShown::Card { title, lines, .. }) => {
                let title = title.unwrap();
                assert_eq!((title.text.as_str(), title.quotes_job), (quoted, true));
                assert!(lines.is_empty());
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            with("Refunds' Card"),
            Some(DraftShown::NotRead { .. })
        ));
    }

    #[test]
    fn an_approvals_draft_is_read_said_or_drawn() {
        let mut c = approval_thread(None);
        assert_eq!(c.drafts_to_read(), ["drf_s1"]);
        // Not read yet: said, never a blank.
        assert_eq!(
            approval_of(&c).draft,
            Some(DraftShown::Reading(
                "Reading KIFF's words for this connection…".into()
            ))
        );
        // KIFF wouldn't give it: its reason, with Try again.
        c.took_draft("drf_s1", Err("Not found.".into()));
        assert_eq!(
            approval_of(&c).draft,
            Some(DraftShown::NotRead {
                id: "drf_s1".into(),
                why: "KIFF's draft of this Card couldn't be read. Not found.".into(),
                try_again: "Try again".into(),
            })
        );
        // Read: its title and KIFF's lines, and the error gone.
        c.took_draft("drf_s1", Ok(draft("draft")));
        assert!(c.draft_errors.is_empty());
        let a = approval_of(&c);
        assert_eq!(
            a.draft,
            Some(DraftShown::Card {
                title: Some(crate::drafts::Heading {
                    text: "Refunds' Card".into(),
                    quotes_job: false,
                }),
                next_words: None,
                lines: vec!["Refund a payment: up to €5 each".into()],
                kinds: None,
                draft: "drf_s1".into(),
                version: "v1".into(),
                may_do: None,
                coach: None,
            })
        );
        assert!(a.gate.is_some(), "Approve stays the phone's");
        // Read, and it holds no Card: no empty box under the line that says so.
        let mut none = approval_thread(None);
        let mut empty = draft("draft");
        empty.cards = Some(vec![]);
        none.took_draft("drf_s1", Ok(empty));
        assert_eq!(approval_of(&none).draft, None);
        // A draft read before stays drawn when a later read fails.
        c.took_draft("drf_s1", Err("Offline.".into()));
        assert!(matches!(
            approval_of(&c).draft,
            Some(DraftShown::Card { .. })
        ));
        // Confirmed, it isn't read again.
        c.took_draft("drf_s1", Ok(draft("confirmed")));
        assert!(c.drafts_to_read().is_empty());
    }

    #[test]
    fn the_card_being_approved_says_what_it_may_do_by_kind() {
        let mut c = approval_thread(None);
        let classed = AgentDraft::read(
            json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1",
                   "label": "Refunds", "cards": [{"lines": ["Refund a payment: up to €5 each"],
                   "grants": [
                       {"action": "list_charges", "title": "Look up payments", "tool_class": "read", "kind_choices": ["read", "irreversible", "delete"], "kind_known": true, "gate": "none"},
                       {"action": "api_details", "title": "API details", "tool_class": "irreversible", "kind_choices": ["read", "irreversible", "delete"], "kind_floor": "read", "kind_unknown": true, "gate": "asks"},
                       {"action": "refund", "title": "Refund a payment", "tool_class": "money", "kind_choices": ["money"], "gate": "asks"}]}]})
            .to_string()
            .as_bytes(),
        )
        .unwrap();
        c.took_draft("drf_s1", Ok(classed));
        let Some(DraftShown::Card { kinds: Some(k), .. }) = approval_of(&c).draft else {
            panic!("the kinds are drawn under the Card being approved");
        };
        assert_eq!(k.heading, "What this taf may do");
        let heads: Vec<_> = k.groups.iter().map(|g| g.heading.as_str()).collect();
        assert_eq!(
            heads,
            [
                "Reads · always allowed",
                "Can't be undone · asks you each time",
                "Money · asks you every time"
            ]
        );
        assert_eq!(k.unknown_count.as_deref(), Some("1 tool KIFF doesn't know"));
        // A draft with no classes draws none.
        c.took_draft("drf_s1", Ok(draft("draft")));
        assert!(matches!(
            approval_of(&c).draft,
            Some(DraftShown::Card { kinds: None, .. })
        ));
    }

    fn classed(version: &str, said: Option<&str>) -> AgentDraft {
        let mut card = json!({"id": "crd_1", "lines": ["Refund a payment: up to €5 each"],
            "grants": [
                {"action": "api_details", "title": "API details", "tool_class": "irreversible", "kind_choices": ["read", "irreversible", "delete"], "kind_floor": "read", "kind_unknown": true, "gate": "asks"},
                {"action": "refund", "title": "Refund a payment", "tool_class": "money", "kind_choices": ["money"], "gate": "asks"}]});
        if let Some(said) = said {
            card["kinds_said"] = json!(said);
            card["lines"] = json!([
                "Refund a payment: up to €5 each",
                "You said API details only reads"
            ]);
        }
        AgentDraft::read(
            json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": version,
                   "label": "Refunds", "cards": [card]})
            .to_string()
            .as_bytes(),
        )
        .unwrap()
    }

    /// The Refunds draft of design/card-lines.md, with KIFF's lines by category, as served.
    fn with_lines(lines: serde_json::Value) -> AgentDraft {
        let mut d = json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1",
                   "label": "Refunds", "cards": [{"id": "crd_1", "lines": ["Refund a payment: up to €5 each"],
                   "grants": [
                       {"action": "api_details", "title": "API details", "tool_class": "irreversible", "kind_choices": ["read", "irreversible", "delete"], "kind_floor": "read", "kind_unknown": true, "gate": "asks"},
                       {"action": "refund", "title": "Refund a payment", "tool_class": "money", "kind_choices": ["money"], "gate": "asks"}]}]});
        if !lines.is_null() {
            d["category_lines"] = lines;
        }
        AgentDraft::read(d.to_string().as_bytes()).unwrap()
    }

    fn refunds_lines() -> serde_json::Value {
        // Served out of the approval's order, with a line of a category KIFF adds later: the order
        // is the approval's, and the unknown category has no chip.
        json!([
            {"group": "cant", "category": "send", "words": "Can't write to anyone: it has no tool for it"},
            {"group": "asks_first", "category": "unclear", "words": "Anything it can't read clearly asks you first"},
            {"group": "goes_ahead", "category": "money", "words": "\u{202e}Refunds a payment, up to €40 each"},
            {"group": "goes_ahead", "category": "read", "words": "Looks up the payments the job needs"},
            {"group": "asks_first", "category": "teleport", "words": "Moves things it hasn't named"}
        ])
    }

    /// Attack: a taf answers with a list in a table, and its person reads "| Sender | Subject |" and a row of dashes.
    #[test]
    fn a_table_in_an_answer_is_a_table_and_loses_no_word() {
        let words = |s: &str| AnswerPart::Words(s.into());
        let row = |c: &[&str]| c.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        assert_eq!(
            answer_parts("Two came in.\n\n| Sender | File |\n|---|:--|\n| Sample Paper | a\\|b.pdf |\n| Tipografia |\n| X | y | z |\n\nI changed nothing."),
            [
                words("Two came in."),
                AnswerPart::Table(vec![
                    row(&["Sender", "File"]),
                    row(&["Sample Paper", "a|b.pdf"]),
                    row(&["Tipografia", ""]),
                    row(&["X", "y | z"]),
                ]),
                words("I changed nothing."),
            ]
        );
        for as_written in [
            "Runs | asks",
            "| one | two |",
            "| one | two |\nno rule",
            "```\n| a | b |\n|---|---|\n```",
            "",
            "Line one\n\nLine two",
        ] {
            assert_eq!(answer_parts(as_written), [words(as_written)]);
        }
    }

    /// Attack: a line that a signature covers is folded and nowhere to be read, or every line is folded and the card says
    /// nothing before a yes.
    #[test]
    fn what_kiff_folds_stands_under_details_word_for_word() {
        let line = |group: &str, category: &str, words: &str, folded: serde_json::Value| json!({"group": group, "category": category, "words": words, "folded": folded});
        let shown = |lines: serde_json::Value| {
            let mut c = approval_thread(None);
            c.took_draft("drf_s1", Ok(with_lines(lines)));
            match approval_of(&c).draft {
                Some(DraftShown::Card {
                    may_do: Some(m), ..
                }) => m,
                d => panic!("{d:?}"),
            }
        };
        let words = |m: &MayDoShown| -> Vec<String> {
            m.groups
                .iter()
                .flat_map(|g| g.lines.iter().map(|l| l.words.clone()))
                .collect()
        };
        let step = "If it can't tell what a step would do, it doesn't do it.";
        let m = shown(json!([
            line(
                "goes_ahead",
                "read",
                "Read in Outlook: goes ahead",
                json!(null)
            ),
            line(
                "goes_ahead",
                "read",
                "Read in Drive: goes ahead",
                json!(false)
            ),
            line("cant", "unclear", step, json!(true)),
            line(
                "cant",
                "closed",
                "It can't send, change or share anything.",
                json!("true")
            ),
        ]));
        assert_eq!(
            words(&m),
            [
                "Read in Outlook: goes ahead",
                "Read in Drive: goes ahead",
                "It can't send, change or share anything."
            ],
            "only a line KIFF says is folded leaves the card"
        );
        let (title, details) = m.details.clone().unwrap();
        assert_eq!(title, "Details");
        assert_eq!(details, [step, "Read or navigate, results pages included"]);
        let all = shown(json!([line("cant", "unclear", step, json!(true))]));
        assert_eq!(words(&all), [step], "a card never says nothing");
        assert_eq!(all.details, None);
    }

    #[test]
    fn the_card_being_approved_says_what_it_may_do_by_category_in_kiffs_words() {
        let mut c = approval_thread(None);
        c.took_draft("drf_s1", Ok(with_lines(refunds_lines())));
        let Some(DraftShown::Card {
            may_do: Some(m),
            lines,
            ..
        }) = approval_of(&c).draft
        else {
            panic!("KIFF's lines are drawn on the Card being approved");
        };
        assert_eq!(
            lines,
            ["Refund a payment: up to €5 each"],
            "its Cards, still read"
        );
        assert_eq!(m.heading, "What this taf may do");
        let titles: Vec<_> = m.groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Goes ahead", "Asks you first", "Can't"]);
        let goes = &m.groups[0].lines;
        assert_eq!(
            goes[0].words, "Refunds a payment, up to €40 each",
            "no direction characters"
        );
        // The categories' names are under Details, each once, and never "Send or publish", which it can't.
        assert_eq!(
            m.details,
            Some((
                "Details".into(),
                vec![
                    "Money".into(),
                    "Read or navigate, results pages included".into()
                ]
            ))
        );
        let asks = &m.groups[1].lines;
        assert_eq!(asks.len(), 2);
        assert_eq!(
            asks[1].category, "teleport",
            "and KIFF's later one has no name"
        );
        assert_eq!(m.groups[2].lines.len(), 1);
        assert!(!m.one_approval.is_empty());
        // A draft with no lines, or one line among them that doesn't read (a group KIFF doesn't
        // name, no category, no words, only direction characters, not an object): none is kept,
        // never a list with a permission missing, and the Card is drawn from its Cards as before.
        let mut bad = vec![serde_json::Value::Null, json!([]), json!("Goes ahead")];
        for line in [
            json!({"group": "maybe", "category": "read", "words": "Not a group"}),
            json!({"group": "cant", "category": "send", "words": "  "}),
            json!({"group": "cant", "category": " ", "words": "No category"}),
            json!({"group": "cant", "words": "No category"}),
            json!({"group": "cant", "category": "send", "words": "\u{202e}\u{2066}"}),
            json!("Can't send"),
        ] {
            let mut all = refunds_lines();
            all.as_array_mut().unwrap().push(line);
            bad.push(all);
        }
        for none in bad {
            c.took_draft("drf_s1", Ok(with_lines(none.clone())));
            assert!(
                matches!(
                    approval_of(&c).draft,
                    Some(DraftShown::Card { may_do: None, .. })
                ),
                "{none}"
            );
        }
    }

    /// With the person's picks and KIFF's preview for them read, the preview is what's drawn and
    /// signed: its lines, never the unpicked draft's in their place.
    #[test]
    fn with_picks_the_lines_drawn_are_the_previews_own() {
        let mut c = approval_thread(None);
        let d = with_lines(refunds_lines());
        c.took_draft("drf_s1", Ok(d.clone()));
        assert!(c.say_reads(&d, "api_details"));
        let key = crate::tool_kinds::pick_key(&d);
        let may_do = |c: &crate::coach_send::Conversation| match approval_of(c).draft {
            Some(DraftShown::Card { may_do, .. }) => may_do,
            other => panic!("{other:?}"),
        };
        // Picks made and KIFF's preview for them not read yet: the draft as drafted, as its
        // Cards' lines are.
        assert_eq!(c.preview_of(&d), None);
        assert_eq!(may_do(&c).map(|m| m.groups.len()), Some(3));
        // KIFF's preview for these picks, with no lines: drawn from its Cards.
        c.took_preview(
            &key,
            c.kind_picks[&key].clone(),
            c.kind_pick_seq,
            Ok(with_lines(serde_json::Value::Null)),
            "changed",
        );
        assert!(c.preview_of(&d).is_some());
        assert_eq!(may_do(&c), None, "never the unpicked draft's lines");
        // A preview with its own lines: those.
        c.took_preview(
            &key,
            c.kind_picks[&key].clone(),
            c.kind_pick_seq,
            Ok(with_lines(json!([
                {"group": "goes_ahead", "category": "read", "words": "Reads the API details"}
            ]))),
            "changed",
        );
        let m = may_do(&c).expect("the preview's lines");
        assert_eq!(m.groups.len(), 1);
        assert_eq!(m.groups[0].lines[0].words, "Reads the API details");
    }

    #[test]
    fn a_tool_said_to_only_read_is_drawn_from_kiffs_preview_and_confirmed_with_it() {
        let mut c = approval_thread(None);
        let d = classed("v1", None);
        c.took_draft("drf_s1", Ok(d.clone()));
        let card = |c: &crate::coach_send::Conversation| match approval_of(c).draft {
            Some(DraftShown::Card { lines, kinds, .. }) => (lines, kinds.unwrap()),
            other => panic!("{other:?}"),
        };
        let said = |k: &crate::tool_kinds::KindLines| {
            k.groups
                .iter()
                .flat_map(|g| &g.rows)
                .find(|r| r.action == "api_details")
                .unwrap()
                .clone()
        };
        assert!(said(&card(&c).1).say_reads.is_some());
        assert!(!c.say_reads(&d, "refund"), "money is never lowered here");
        assert!(c.say_reads(&d, "api_details"));
        // Picked, with no preview yet: the Card as drafted, and the confirm refuses.
        let (lines, k) = card(&c);
        assert_eq!(lines, ["Refund a payment: up to €5 each"]);
        assert!(said(&k).picked);
        assert_eq!(c.kinds_to_confirm(&d), Err(()));
        // A late answer for other picks changes nothing.
        let key = crate::tool_kinds::pick_key(&d);
        c.took_preview(
            &key,
            std::collections::BTreeMap::new(),
            c.kind_pick_seq,
            Ok(classed("v1", Some("ks_1"))),
            "changed",
        );
        assert_eq!(c.preview_of(&d), None);
        assert!(said(&card(&c).1).picked);
        // KIFF's preview: its lines drawn, and its kinds_said confirmed.
        c.took_preview(
            &key,
            c.kind_picks[&key].clone(),
            c.kind_pick_seq,
            Ok(classed("v1", Some("ks_1"))),
            "changed",
        );
        let (lines, _) = card(&c);
        assert_eq!(
            lines,
            [
                "Refund a payment: up to €5 each",
                "You said API details only reads"
            ]
        );
        let picked = c.kinds_to_confirm(&d).unwrap().unwrap();
        assert_eq!(picked.kinds["api_details"], "read");
        assert_eq!(picked.said["crd_1"], "ks_1");
        // Taken back: no picks, no preview, the confirm as before.
        assert!(c.say_reads(&d, "api_details"));
        assert!(c.kind_picks.is_empty() && c.kind_previews.is_empty());
        assert_eq!(c.kinds_to_confirm(&d), Ok(None));
        assert_eq!(card(&c).0, ["Refund a payment: up to €5 each"]);
        // A changed Card asks again: picks are kept by id and version.
        assert!(c.say_reads(&d, "api_details"));
        let v2 = classed("v2", None);
        assert_eq!(c.kinds_to_confirm(&v2), Ok(None));
    }

    /// The same draft, id and version, read again without `read` in the grant's `kind_choices`:
    /// the kept pick is never signed. It's dropped with its preview, and even a confirm handed the
    /// old pick and preview refuses (`servedPicks`).
    #[test]
    fn a_pick_kiff_no_longer_serves_is_never_confirmed() {
        let mut c = approval_thread(None);
        let d = classed("v1", None);
        c.took_draft("drf_s1", Ok(d.clone()));
        assert!(c.say_reads(&d, "api_details"));
        let key = crate::tool_kinds::pick_key(&d);
        c.took_preview(
            &key,
            c.kind_picks[&key].clone(),
            c.kind_pick_seq,
            Ok(classed("v1", Some("ks_1"))),
            "changed",
        );
        assert!(c.kinds_to_confirm(&d).unwrap().is_some());
        let old = (c.kind_picks[&key].clone(), c.kind_previews[&key].clone());
        // Read again: same id and version, `read` no longer served.
        let mut again: serde_json::Value = json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1",
            "label": "Refunds", "cards": [{"id": "crd_1", "lines": ["Refund a payment: up to €5 each"],
            "grants": [
                {"action": "api_details", "title": "API details", "tool_class": "irreversible", "kind_choices": ["irreversible", "delete"], "kind_floor": "read", "kind_unknown": true, "gate": "asks"},
                {"action": "refund", "title": "Refund a payment", "tool_class": "money", "kind_choices": ["money"], "gate": "asks"}]}]});
        let d2 = AgentDraft::read(again.to_string().as_bytes()).unwrap();
        // Even with the old pick and preview kept: refused.
        assert_eq!(
            crate::tool_kinds::to_confirm(&d2, Some(&old.0), Some(&old.1)),
            Err(())
        );
        c.took_draft("drf_s1", Ok(d2.clone()));
        assert!(!c.kind_picks.contains_key(&key) && !c.kind_previews.contains_key(&key));
        assert_eq!(
            c.kinds_to_confirm(&d2),
            Ok(None),
            "no pick left: the confirm as before"
        );
        // A pick still served is kept through a re-read.
        again["cards"][0]["grants"][0]["kind_choices"] = json!(["read", "irreversible", "delete"]);
        let d3 = AgentDraft::read(again.to_string().as_bytes()).unwrap();
        c.took_draft("drf_s1", Ok(d3.clone()));
        assert!(c.say_reads(&d3, "api_details"));
        c.took_draft("drf_s1", Ok(d3.clone()));
        assert_eq!(
            c.kind_picks[&key]["api_details"],
            crate::tool_kinds::ToolKind::Read
        );
    }

    /// KIFF's preview marks a pick `person_read`, beside a `limits` gate, before anything is
    /// signed. The rows stay the draft's: the picked row reads as it did before the preview came,
    /// with its take-back, so the pick can still be taken back. Only the lines are the preview's.
    #[test]
    fn a_preview_that_marks_the_pick_never_takes_away_its_take_back() {
        let mut c = approval_thread(None);
        let d = classed("v1", None);
        c.took_draft("drf_s1", Ok(d.clone()));
        let row = |c: &crate::coach_send::Conversation| match approval_of(c).draft {
            Some(DraftShown::Card { kinds, .. }) => kinds
                .unwrap()
                .groups
                .iter()
                .flat_map(|g| &g.rows)
                .find(|r| r.action == "api_details")
                .unwrap()
                .clone(),
            other => panic!("{other:?}"),
        };
        assert!(c.say_reads(&d, "api_details"));
        let before = row(&c);
        assert!(before.picked && before.take_back.is_some(), "{before:?}");
        // The preview as KIFF serves it for the pick: the tool now a read the person said.
        let marked = AgentDraft::read(
            json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1",
                   "label": "Refunds", "cards": [{"id": "crd_1", "kinds_said": "ks_1",
                   "lines": ["Refund a payment: up to €5 each", "You said API details only reads"],
                   "grants": [
                       {"action": "api_details", "title": "API details", "tool_class": "irreversible", "kind_choices": ["read", "irreversible", "delete"], "kind_floor": "read",
                        "kind": "read", "kind_from": "person", "gate": "limits", "gate_from": "person_read"},
                       {"action": "refund", "title": "Refund a payment", "tool_class": "money", "kind_choices": ["money"], "gate": "asks"}]}]})
            .to_string()
            .as_bytes(),
        )
        .unwrap();
        let key = crate::tool_kinds::pick_key(&d);
        c.took_preview(
            &key,
            c.kind_picks[&key].clone(),
            c.kind_pick_seq,
            Ok(marked),
            "changed",
        );
        assert!(c.preview_of(&d).is_some(), "the preview is the one drawn");
        let after = row(&c);
        assert!(after.picked, "{after:?}");
        assert!(
            after.take_back.is_some(),
            "the pick can still be taken back: {after:?}"
        );
        assert_eq!(
            after, before,
            "the row is the draft's, whatever the preview marks"
        );
    }

    #[test]
    fn a_late_preview_for_earlier_picks_never_replaces_or_drops_the_current_one() {
        let mut c = approval_thread(None);
        let d = classed("v1", None);
        c.took_draft("drf_s1", Ok(d.clone()));
        let key = crate::tool_kinds::pick_key(&d);
        // Said, taken back, said again: read 1 was for the first picks, read 2 is for these, the same picks.
        assert!(c.say_reads(&d, "api_details"));
        let (first, seq1) = (c.kind_picks[&key].clone(), c.kind_pick_seq);
        assert!(c.say_reads(&d, "api_details"));
        assert!(c.say_reads(&d, "api_details"));
        let (now, seq2) = (c.kind_picks[&key].clone(), c.kind_pick_seq);
        assert_eq!(first, now);
        // Read 2 answers first, then read 1 answers late; separately, read 1 fails late.
        c.took_preview(&key, now, seq2, Ok(classed("v1", Some("ks_2"))), "changed");
        c.took_preview(
            &key,
            first.clone(),
            seq1,
            Ok(classed("v1", Some("ks_1"))),
            "changed",
        );
        c.took_preview(&key, first, seq1, Err("KIFF is offline".into()), "changed");
        assert_eq!(
            c.kinds_to_confirm(&d).unwrap().unwrap().said["crd_1"],
            "ks_2",
            "read 2's preview stays drawn and confirmable"
        );
        // And a late answer for other picks changes nothing either.
        let other = std::collections::BTreeMap::from([(
            "refund".to_string(),
            crate::tool_kinds::ToolKind::Read,
        )]);
        c.took_preview(&key, other, seq2, Err("KIFF is offline".into()), "changed");
        assert_eq!(
            c.kinds_to_confirm(&d).unwrap().unwrap().said["crd_1"],
            "ks_2"
        );
        assert!(c.kind_pick_why.is_empty());
    }

    #[test]
    fn a_refused_preview_or_one_at_another_version_drops_the_picks_and_says_why() {
        let mut c = approval_thread(None);
        let d = classed("v1", None);
        c.took_draft("drf_s1", Ok(d.clone()));
        let key = crate::tool_kinds::pick_key(&d);
        let kinds = |c: &crate::coach_send::Conversation| match approval_of(c).draft {
            Some(DraftShown::Card { kinds, .. }) => kinds.unwrap(),
            other => panic!("{other:?}"),
        };
        assert!(c.say_reads(&d, "api_details"));
        let picks = c.kind_picks[&key].clone();
        c.took_preview(
            &key,
            picks,
            c.kind_pick_seq,
            Err("KIFF is offline".into()),
            "changed",
        );
        assert!(c.kind_picks.is_empty() && c.kind_previews.is_empty());
        assert_eq!(c.kinds_to_confirm(&d), Ok(None), "the confirm as before");
        let k = kinds(&c);
        assert_eq!(k.refused.as_deref(), Some("KIFF is offline"));
        assert!(k.groups.iter().flat_map(|g| &g.rows).all(|r| !r.picked));
        // Picking again clears the reason; a preview at another version drops it with the Card's words.
        assert!(c.say_reads(&d, "api_details"));
        assert_eq!(kinds(&c).refused, None);
        let picks = c.kind_picks[&key].clone();
        c.took_preview(
            &key,
            picks,
            c.kind_pick_seq,
            Ok(classed("v2", Some("ks_1"))),
            "The Card changed",
        );
        assert!(c.kind_picks.is_empty());
        assert_eq!(kinds(&c).refused.as_deref(), Some("The Card changed"));
    }

    #[test]
    fn an_approved_card_names_the_card_it_signed() {
        let mut c = approval_thread(Some("approved"));
        // Coach's title for the card, while the draft isn't read.
        let a = approval_of(&c);
        assert_eq!(a.folded.unwrap().text, "Approved · Refunds' Card");
        assert!(a.signed_lines.is_empty());
        c.took_draft("drf_s1", Ok(draft("claimed")));
        let a = approval_of(&c);
        assert_eq!(a.folded.unwrap().text, "Approved · Refunds' Card");
        assert_eq!(a.signed_lines, ["Refund a payment: up to €5 each"]);
        // Not signed yet at KIFF: no lines under the line.
        c.took_draft("drf_s1", Ok(draft("draft")));
        assert!(approval_of(&c).signed_lines.is_empty());
    }

    #[test]
    fn a_card_marked_next_draws_under_tafs_clouds_words() {
        let mut c = approval_thread(None);
        let mut t = c.thread.clone();
        t.components[0].component.signs = Some(crate::coach::Signs {
            card: Some(false),
            words: Some("Next, you approve Refunds' Card.".into()),
            takes: None,
        });
        c.took(t.clone(), now());
        c.took_draft("drf_s1", Ok(draft("draft")));
        assert_eq!(
            approval_of(&c).draft,
            Some(DraftShown::Card {
                title: None,
                next_words: Some("Next, you approve Refunds' Card.".into()),
                lines: vec!["Refund a payment: up to €5 each".into()],
                kinds: None,
                draft: "drf_s1".into(),
                version: "v1".into(),
                may_do: None,
                coach: None,
            })
        );
        // Marked next with no words, it isn't drawn.
        t.components[0].component.signs.as_mut().unwrap().words = None;
        c.took(t, now());
        assert_eq!(approval_of(&c).draft, None);
    }

    #[test]
    fn a_drives_end_says_what_it_did_and_why_it_ended() {
        let w = book();
        let recap = |drive: serde_json::Value| {
            let t = read(&json!({"messages": [], "items": [{"type": "drive", "drive": drive}]}));
            let l = lines(&w, &t, &[], Mode::Kiff, now()).unwrap();
            l.lines
                .into_iter()
                .find(|l| matches!(l, Line::Drive { .. }))
                .unwrap()
        };
        assert_eq!(
            recap(
                json!({"id": "d1", "task": "Open Connect apps", "why": "stopped",
                "at": "2026-10-16T12:02:00Z", "steps": [
                    {"at": "2026-10-16T12:01:00Z", "line": "Tapped Connect apps",
                     "touched": {"words": "Connect apps", "taf": "Refunds"}},
                    {"at": "2026-10-16T12:01:10Z", "line": "Scrolled down"}]})
            ),
            Line::Drive {
                eyebrow: "What I did".into(),
                task: "Open Connect apps".into(),
                steps: vec![
                    "Tapped Connect apps · Connect apps · Refunds".into(),
                    "Scrolled down".into()
                ],
                none: None,
                ended: "You stopped Coach".into(),
            }
        );
        // tafs cloud's words as a caption; a step it can't read leaves the steps out.
        let Line::Drive {
            steps, none, ended, ..
        } = recap(
            json!({"id": "d2", "task": "Look", "why": "halted", "words": " the owner stopped it",
            "at": "2026-10-16T12:02:00Z", "steps": [{"line": "no time"}]}),
        )
        else {
            unreachable!()
        };
        assert!(steps.is_empty());
        assert_eq!(none.as_deref(), Some("No step was done."));
        assert_eq!(ended, "The owner stopped it");
        // A reason it doesn't know.
        let Line::Drive { ended, .. } = recap(
            json!({"id": "d3", "task": "Look", "why": "meteor", "at": "2026-10-16T12:02:00Z"}),
        ) else {
            unreachable!()
        };
        assert_eq!(ended, "Coach stopped");
    }

    #[test]
    fn the_contracts_thread_draws_as_the_ipad_draws_it() {
        let w = book();
        let t = read(&contract());
        let l = lines(&w, &t, &[], Mode::Kiff, now()).unwrap();
        assert_eq!(l.title, "Coach");
        assert_eq!(l.plan, None);
        assert_eq!(l.starts, None);
        assert_eq!(l.thinking.as_deref(), Some("Answering"));
        // The day's header over the first message, the time under each.
        assert_eq!(l.lines[0], Line::Day("Today".into()));
        let sent = |at: &str| crate::chat_time::time("en", &at.parse::<DateTime<Utc>>().unwrap());
        assert_eq!(
            l.lines[1],
            Line::Owner {
                text: "Set up refunds for my shop".into(),
                answered: None,
                files: vec![],
                sent: sent("2026-10-16T12:00:00Z"),
                at: "2026-10-16T12:00:00Z".parse().unwrap(),
            }
        );
        let Line::Coach { work, report, .. } = &l.lines[2] else {
            panic!("{:?}", l.lines[2])
        };
        // Coach's answer can be reported, by tafs cloud's id for it and its chat.
        assert_eq!(
            report,
            &Some(crate::report::Reported {
                message: "run2.3".into(),
                session: "sess1".into()
            })
        );
        let work = work.as_ref().unwrap();
        assert_eq!(work.summary, "Worked for 1 min 1 s");
        assert_eq!(work.steps[0].words, "Working on the connection");
        // The contract's question card is written past (`wrote`): one folded line, never its choices beside the words
        // that answered it.
        let Line::Card {
            card: Card::Outcome(folded),
            ..
        } = &l.lines[3]
        else {
            panic!("{:?}", l.lines[3])
        };
        assert_eq!(folded.text, "You answered in your own words.");
        assert!(!folded.more);
        assert_eq!(
            l.lines[4],
            Line::Owner {
                text: "Up to €5 each, €50 a day".into(),
                answered: Some("You wrote instead".into()),
                files: vec![],
                sent: sent("2026-10-16T12:00:20Z"),
                at: "2026-10-16T12:00:20Z".parse().unwrap(),
            }
        );
        let Line::Card {
            card: Card::Approval(a),
            ..
        } = &l.lines[5]
        else {
            panic!("{:?}", l.lines[5])
        };
        assert_eq!(a.folded.as_ref().unwrap().text, "Approved · Connect Stripe");
        assert_eq!(a.wider, None);
        assert_eq!(a.gate, None, "answered: no buttons to stand in for");
        let Line::Card {
            card: Card::Result(r),
            ..
        } = &l.lines[6]
        else {
            panic!("{:?}", l.lines[6])
        };
        assert_eq!(r.eyebrow, "Set up · Refunds");
        assert_eq!(r.detail.as_deref(), Some("list requests k3f9"));
        assert_eq!(r.lines, [("Setting up Refunds…".to_string(), Tone::Dim)]);
        assert!(matches!(&l.lines[7], Line::Coach { text, .. } if text == "Refunds is set up."));
        assert_eq!(l.coach_lines, ["Rae: Refunded $20 to order 42."]);
        // Listed, its button opens it.
        let listed = [Listed {
            approved: true,
            cloud: None,
            uses: false,
            agent: "refunds-x".into(),
            key: "taf-1".into(),
            name: "Refunds".into(),
        }];
        let l = lines(&w, &t, &listed, Mode::Kiff, now()).unwrap();
        let Line::Card {
            card: Card::Result(r),
            ..
        } = &l.lines[6]
        else {
            panic!()
        };
        assert_eq!(r.open, Some(("See it on Refunds".into(), "taf-1".into())));
    }

    #[test]
    fn an_improvement_made_opens_its_tafs_versions_where_it_is_listed() {
        let w = book();
        let mut v = contract();
        for c in v["components"].as_array_mut().unwrap() {
            if c["component"]["type"] == "result" {
                c["component"]["taf"]["improves"] = json!("taf-1");
                c["answer"]["outcome"] = json!({"version": 3});
            }
        }
        let t = read(&v);
        let result = |listed: &[Listed]| {
            let l = lines(&w, &t, listed, Mode::Kiff, now()).unwrap();
            l.lines
                .into_iter()
                .find_map(|line| match line {
                    Line::Card {
                        card: Card::Result(r),
                        ..
                    } => Some(r),
                    _ => None,
                })
                .unwrap()
        };
        // Listed by its id at tafs cloud: See version, opening that taf's Versions.
        let listed = [Listed {
            approved: true,
            cloud: None,
            uses: false,
            agent: "refunds-x".into(),
            key: "taf-1".into(),
            name: "Refunds".into(),
        }];
        let r = result(&listed);
        assert_eq!(
            r.see_version,
            Some(("See version 3".into(), "taf-1".into(), "Refunds".into()))
        );
        assert!(r.lines.is_empty());
        // Not listed here: that it's made, in words.
        let r = result(&[]);
        assert_eq!(r.see_version, None);
        assert_eq!(r.lines.len(), 1);
        // A new version's card takes a no as a change's does, while it waits; once said no to, it says so and opens nothing.
        let mut c = crate::coach_send::Conversation::default();
        c.thread = t.clone();
        assert_eq!(c.versions_to_read(&listed), ["taf-1"]);
        assert!(c.versions_to_read(&[]).is_empty());
        let read = |rest: &str| {
            crate::versions::read_versions(
                format!(
                    r#"{{"versions":[{{"n":2,"created":"2026-12-01T09:00:00Z","live":true}},{{"n":3,"created":"2026-12-02T09:00:00Z","live":false{rest}}}]}}"#
                )
                .as_bytes(),
            )
        };
        let mut drawn = |rest: &str| {
            let stood = c.as_it_stands();
            c.took_versions("taf-1", read(rest), stood);
            conversation_lines(&w, &c, &listed, Mode::Kiff, now())
                .unwrap()
                .lines
                .into_iter()
                .find_map(|line| match line {
                    Line::Card {
                        card: Card::Result(r),
                        ..
                    } => Some(r),
                    _ => None,
                })
                .unwrap()
        };
        let waits = drawn("");
        assert_eq!(
            waits.decline.map(|d| (d.taf, d.version)),
            Some(("taf-1".into(), 3))
        );
        assert!(waits.see_version.is_some());
        // One that ran before waits for no answer: it can be looked at, and not turned down.
        let ran = drawn(
            r#","trials":[{"started":"2026-12-02T09:00:00Z","ended":"2026-12-02T10:00:00Z","why":"installed","calls":0,"held":0,"refused":0}]"#,
        );
        assert_eq!(ran.decline, None);
        assert!(ran.see_version.is_some());
        let said_no = drawn(r#","declined":true,"declined_words":"Declined""#);
        assert_eq!((said_no.decline, said_no.see_version), (None, None));
        assert_eq!(said_no.lines, [("Declined".to_string(), Tone::Dim)]);
    }

    #[test]
    fn a_waiting_approval_draws_its_wider_line_above_the_cant_approve_line() {
        let w = book();
        let mut v = contract();
        let words =
            "The sign-in for Google Sheets can't be narrowed to this job: it opens every sheet.";
        v["components"][1]["component"]["wider"] = json!({ "words": words });
        v["components"][1].as_object_mut().unwrap().remove("answer");
        let t = read(&v);
        let l = lines(&w, &t, &[], Mode::Kiff, now()).unwrap();
        let a = l
            .lines
            .iter()
            .find_map(|l| match l {
                Line::Card {
                    card: Card::Approval(a),
                    ..
                } => Some(a),
                _ => None,
            })
            .unwrap();
        assert_eq!(a.folded, None);
        assert_eq!(a.eyebrow, "Needs you · approve");
        assert_eq!(a.title.as_deref(), Some("Connect Stripe"));
        assert_eq!(
            a.text.as_deref(),
            Some("Approve to connect Stripe for Refunds.")
        );
        assert_eq!(a.wider.as_deref(), Some(words));
        assert!(a.gate.is_some());
        // A sign-in carries it too.
        let mut v = contract();
        v["components"][1]["component"] = json!({
            "type": "sign_in", "id": "sheets", "service": "Google Sheets", "waits": "owner",
            "wider": { "words": words }
        });
        v["components"][1].as_object_mut().unwrap().remove("answer");
        let t = read(&v);
        let l = lines(&w, &t, &[], Mode::Kiff, now()).unwrap();
        let s = l
            .lines
            .iter()
            .find_map(|l| match l {
                Line::Card {
                    card: Card::SignIn(s),
                    ..
                } => Some(s),
                _ => None,
            })
            .unwrap();
        assert_eq!(s.title, "Sign in at Google Sheets");
        assert_eq!(s.wider.as_deref(), Some(words));
        assert!(s.gate.is_some());
    }

    #[test]
    fn owner_answers_read_as_their_choice() {
        let w = book();
        let t = read(&contract());
        assert_eq!(
            owner_words(&w, &t, "[approval connect-stripe] approved").unwrap(),
            "Approve"
        );
        assert_eq!(
            owner_words(&w, &t, "[sign_in x] not now").unwrap(),
            "Not now"
        );
        assert_eq!(
            owner_words(
                &w,
                &t,
                r#"[questions limits] {"per_refund": {"value": "50"}}"#
            )
            .unwrap(),
            "€50"
        );
        assert_eq!(
            owner_words(
                &w,
                &t,
                r#"[questions limits] {"per_refund": {"own": "40"}}"#
            )
            .unwrap(),
            "In your words: “40”"
        );
        assert_eq!(owner_words(&w, &t, "hello").unwrap(), "hello");
    }

    #[test]
    fn coach_writes_markdown_and_it_draws_as_formatting() {
        assert_eq!(
            markup("## Next\n- **Stripe** & `list_requests`\n- see [the docs](https://x) <now>"),
            "<b>Next</b>\n• <b>Stripe</b> &amp; <tt>list_requests</tt>\n• see the docs &lt;now&gt;"
        );
        assert_eq!(markup("a * b * c"), "a * b * c");
        assert_eq!(markup("*one*"), "<i>one</i>");
    }

    /// In an answer, a link's words are a Pango link to its address as written, escaped for the
    /// attribute; its words keep their own formatting; a title after the address is left off.
    /// Plain `markup` never draws one.
    #[test]
    fn an_answer_s_links_are_links_and_nothing_else_draws_one() {
        assert_eq!(
            linked_markup("see [the **docs**](https://x.example/a?b=1&c=\"2\") <now>"),
            "see <a href=\"https://x.example/a?b=1&amp;c=&quot;2&quot;\">the <b>docs</b></a> &lt;now&gt;"
        );
        assert_eq!(
            linked_markup("**[a](https://a.example \"Title\")** and [b](javascript:x)"),
            "<b><a href=\"https://a.example\">a</a></b> and <a href=\"javascript:x\">b</a>"
        );
        assert_eq!(
            linked_markup("- [x](https://x.example) `[y](z)`"),
            "• <a href=\"https://x.example\">x</a> <tt>[y](z)</tt>"
        );
        // An address with parentheses in it stays whole.
        assert_eq!(
            linked_markup(
                "[Rust](https://en.wikipedia.org/wiki/Rust_(programming_language)) (lang)"
            ),
            "<a href=\"https://en.wikipedia.org/wiki/Rust_(programming_language)\">Rust</a> (lang)"
        );
        // A mark written in the text itself is never read as a link.
        assert_eq!(linked_markup("a\u{E000}0\u{E001}b"), "a0b");
        assert_eq!(markup("[a](https://a.example)"), "a");
    }

    /// A bare https address in an answer is a link too, as the iPad's `ChatLinks.bare`: shown
    /// readable, opened as written; not inside code or a link's words, and never in plain `markup`.
    #[test]
    fn an_answer_s_bare_address_is_a_link_shown_readable() {
        assert_eq!(
            linked_markup("Found it: https://www.otto.de/suche/55%20zoll%20fernseher/. Want more?"),
            "Found it: <a href=\"https://www.otto.de/suche/55%20zoll%20fernseher/\">otto.de/suche/55 zoll fernseher</a>. Want more?"
        );
        assert_eq!(
            linked_markup("**see https://shop.example/a_b_c?x=1&y=2 now**"),
            "<b>see <a href=\"https://shop.example/a_b_c?x=1&amp;y=2\">shop.example/a_b_c?\u{2026}</a> now</b>"
        );
        assert_eq!(
            linked_markup("[https://kiff.dev](https://evil.example) and https://kiff.dev/x"),
            "<a href=\"https://evil.example\">https://kiff.dev (evil.example)</a> and <a href=\"https://kiff.dev/x\">kiff.dev/x</a>"
        );
        assert_eq!(
            linked_markup("`https://shop.example/a` [b (https://c.example)"),
            "<tt>https://shop.example/a</tt> [b (<a href=\"https://c.example\">c.example</a>)"
        );
        assert_eq!(
            linked_markup("https://shop.example/a%3Cb%3E"),
            "<a href=\"https://shop.example/a%3Cb%3E\">shop.example/a&lt;b&gt;</a>"
        );
        assert_eq!(
            markup("see https://shop.example/a"),
            "see https://shop.example/a"
        );
        // Bold or italic around an address stays outside it, as the iPad reads its Markdown first.
        for (source, open, close) in [
            ("**https://shop.example/x**", "<b>", "</b>"),
            ("__https://shop.example/x__", "<b>", "</b>"),
            ("*https://shop.example/x*", "<i>", "</i>"),
            ("**see https://shop.example/x.**", "<b>see ", ".</b>"),
        ] {
            assert_eq!(
                linked_markup(source),
                format!("{open}<a href=\"https://shop.example/x\">shop.example/x</a>{close}"),
                "{source}"
            );
        }
        // A written link's words are escaped once.
        assert_eq!(
            linked_markup("[Tom & Jerry](https://x.example)"),
            "<a href=\"https://x.example\">Tom &amp; Jerry</a>"
        );
        assert_eq!(
            linked_markup("[A & B <c>](https://x.example)"),
            "<a href=\"https://x.example\">A &amp; B &lt;c&gt;</a>"
        );
        // A bold mark written in the text itself is never read as bold.
        assert_eq!(
            linked_markup("a\u{E002}b\u{E003} https://shop.example/x"),
            "ab <a href=\"https://shop.example/x\">shop.example/x</a>"
        );
    }

    /// A written link's words, as the iPad's `ChatLinks.linked`: words that name another site get
    /// the real one after them, part of the link and styled as the words start; words that are its
    /// own address show it readable; any other words are as written.
    #[test]
    fn a_link_s_words_name_the_site_it_really_opens() {
        let otto = "https://www.otto.de/suche/55%20zoll%20fernseher/";
        assert_eq!(
            linked_markup(&format!("[Otto: 55 zoll fernseher]({otto})")),
            format!("<a href=\"{otto}\">Otto: 55 zoll fernseher</a>")
        );
        assert_eq!(
            linked_markup("[https://www.otto.de/a%20b?x=1](https://www.otto.de/a%20b?x=1)"),
            "<a href=\"https://www.otto.de/a%20b?x=1\">otto.de/a b?\u{2026}</a>"
        );
        assert_eq!(
            linked_markup("[otto.de](https://evil.example/otto)"),
            "<a href=\"https://evil.example/otto\">otto.de (evil.example)</a>"
        );
        assert_eq!(
            linked_markup("[**otto.de**](https://a.b.evil.co.uk/x)"),
            "<a href=\"https://a.b.evil.co.uk/x\"><b>otto.de</b><b> (evil.co.uk)</b></a>"
        );
        assert_eq!(
            linked_markup("[*www.kiff.dev*](https://kiff.dev/x/)"),
            "<a href=\"https://kiff.dev/x/\"><i>kiff.dev/x</i></a>"
        );
        assert_eq!(
            linked_markup("[paypal.com/x://y](https://evil.example)"),
            "<a href=\"https://evil.example\">paypal.com/x://y (evil.example)</a>"
        );
        // A soft hyphen in the words never hides the real site.
        assert_eq!(
            linked_markup("[paypal\u{00AD}.com](https://evil.example)"),
            "<a href=\"https://evil.example\">paypal\u{00AD}.com (evil.example)</a>"
        );
        // Words that aren't a host, and a link with no host, are as written.
        assert_eq!(
            linked_markup("[your bank](https://evil.example)"),
            "<a href=\"https://evil.example\">your bank</a>"
        );
        assert_eq!(
            linked_markup("[call otto.de](tel:+15551234)"),
            "<a href=\"tel:+15551234\">call otto.de</a>"
        );
    }

    /// An address the reveal is in the middle of is text until all of it shows; a whole one
    /// before the cut is a link.
    #[test]
    fn an_address_being_revealed_is_a_link_only_once_whole() {
        let text = "Go to https://good.com/a now, or **https://shop.example/x**";
        let at = |s: &str| text.find(s).unwrap() + s.len();
        assert_eq!(
            revealed_markup(text, at("https://good.co")),
            "Go to https://good.co"
        );
        assert_eq!(
            revealed_markup(text, at("https://good.com/a")),
            "Go to <a href=\"https://good.com/a\">good.com/a</a>"
        );
        assert_eq!(
            revealed_markup(text, at("https://shop.ex")),
            "Go to <a href=\"https://good.com/a\">good.com/a</a> now, or <b>https://shop.ex</b>"
        );
        assert_eq!(
            revealed_markup(text, text.chars().count()),
            linked_markup(text)
        );
        // A cut just after one of the address's own dots, which a whole address would drop as
        // the sentence's, still holds it.
        assert_eq!(
            revealed_markup("Go to https://good.com/a now", 19),
            "Go to https://good."
        );
        let file = "Get https://shop.example/file.pdf here";
        assert_eq!(
            revealed_markup(file, file.find(".pdf").unwrap() + 1),
            "Get https://shop.example/file."
        );
        let sub = "https://good.com.evil.example/x";
        assert_eq!(
            revealed_markup(sub, "https://good.com.".len()),
            "https://good.com."
        );
        // A whole address at the end of a sentence is a link once its full stop shows.
        let end = "See https://shop.example/a.";
        assert_eq!(
            revealed_markup(end, end.chars().count()),
            "See <a href=\"https://shop.example/a\">shop.example/a</a>."
        );
    }

    #[test]
    fn text_being_written_is_healed() {
        assert_eq!(healed("Refunded **$20"), "Refunded **$20**");
        assert_eq!(healed("Run `refund"), "Run `refund`");
        assert_eq!(healed("See [the order](https://shop.te"), "See the order");
        assert_eq!(healed("See [the ord"), "See the ord");
        // An address with parentheses in it is still coming until its own ")" closes it.
        assert_eq!(
            healed("See [Rust](https://w.example/Rust_(lang)"),
            "See Rust"
        );
        assert_eq!(
            healed("See [Rust](https://w.example/Rust_(lang))"),
            "See [Rust](https://w.example/Rust_(lang))"
        );
        assert_eq!(healed("Refunded **"), "Refunded ");
        // Finished formatting, earlier lines and an open code block stay as they are.
        assert_eq!(healed("**Done**"), "**Done**");
        assert_eq!(healed("**a**\nnext"), "**a**\nnext");
        assert_eq!(healed("```\nlet x = `"), "```\nlet x = `");
        assert_eq!(healed("[a](b) and [c](d"), "[a](b) and c");
        assert_eq!(healed("See [the order]"), "See the order");
        assert_eq!(
            healed("See [the order](https://x) done"),
            "See [the order](https://x) done"
        );
        for t in [
            "Refunded **$20",
            "See [the order](https://shop.te",
            "Run `refund",
        ] {
            let drawn = markup(&healed(t));
            assert!(
                !drawn.contains('*') && !drawn.contains('`') && !drawn.contains('['),
                "{t} drew {drawn}"
            );
        }
        // Every prefix of a formatted answer draws without a stray mark.
        let full = "Refunded **$20** to `order 42`, see [the order](https://shop.test/42).";
        for n in 0..=full.chars().count() {
            let drawn = markup(&healed_prefix(full, n));
            // No italic in it, so no star at all ("**$20*" would draw a stray one).
            assert!(
                !drawn.contains('*') && !drawn.contains('`') && !drawn.contains("]("),
                "{n}: {drawn}"
            );
        }
        assert_eq!(healed("Refunded **$20*"), "Refunded **$20**");
        // An italic closed inside an open bold keeps its star.
        assert_eq!(healed("**x *a*"), "**x *a***");
    }

    /// A thread with one approval of grant `g1` (no draft), answered with `answer` or waiting.
    /// tafs cloud's words for the Card signed now (the taf's hand-off, say) are kept for above
    /// the Card; none served, none that draws anything, marked next or no draft: none. Cut at
    /// the cap.
    #[test]
    fn words_served_for_the_card_signed_now_are_kept_for_above_it() {
        let now_of = |signs: Value, with_draft: bool| {
            let mut card = json!({
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "approval", "id": "card", "grant": "g1", "waits": "owner"},
                "key": "sess1#card"
            });
            if with_draft {
                card["component"]["draft"] = json!("drf_s1");
            }
            if !signs.is_null() {
                card["component"]["signs"] = signs;
            }
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": [card]})), now());
            c.drafts.insert("drf_s1".into(), draft("draft"));
            approval_of(&c).card_now
        };
        let billing = "Hands its result to Billing";
        let now = json!({"card": true, "words": billing});
        assert_eq!(now_of(now.clone(), true).as_deref(), Some(billing));
        let unmarked = json!({"words": billing});
        assert_eq!(now_of(unmarked, true).as_deref(), Some(billing));
        assert_eq!(now_of(json!({"card": true}), true), None);
        assert_eq!(now_of(Value::Null, true), None);
        assert_eq!(
            now_of(json!({"card": true, "words": "\u{200B} "}), true),
            None
        );
        let next = json!({"card": false, "words": "Then its Card."});
        assert_eq!(now_of(next, true), None);
        assert_eq!(now_of(now, false), None);
        let long = "x".repeat(CARD_NOW_WORDS_CAP + 40);
        let capped = now_of(json!({"card": true, "words": long}), true).unwrap();
        assert_eq!(capped.chars().count(), CARD_NOW_WORDS_CAP);
    }

    fn grant_thread(answer: Option<&str>) -> crate::coach_send::Conversation {
        let mut card = json!({
            "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
            "component": {"type": "approval", "id": "card", "grant": "g1", "service": "gmail",
                          "text": "Coach's own words.", "waits": "owner",
                          "signs": {"card": false, "words": "Then its Card."}},
            "key": "sess1#card"
        });
        if let Some(a) = answer {
            card["answer"] = json!({"state": "answered", "words": a, "answer": a, "at": "2026-10-16T12:00:40.000Z"});
        }
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [card]})), now());
        c
    }

    fn grant(status: &str, extra: Value) -> crate::connections::Grant {
        let mut g = json!({"id": "g1", "status": status, "text": "Read and send your mail.",
            "digest": "d", "vendor": "Gmail", "terms": ["mail.read", "mail.send"],
            "request": {"server": "https://mail.example", "agent": "a1", "tools": [{"tool": "fetch"}]},
            "events": []});
        for (k, v) in extra.as_object().unwrap() {
            g[k] = v.clone();
        }
        crate::connections::Grant::read_list(json!([g]).to_string().as_bytes())
            .unwrap()
            .remove(0)
    }

    /// An approval whose connection is made and whose Card comes next, from KIFF's draft `drf_s1`.
    fn card_step_thread() -> crate::coach_send::Conversation {
        let card = json!({
            "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
            "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_s1",
                          "waits": "owner", "connection": {"done": true, "words": "Gmail is connected."},
                          "signs": {"card": false, "words": "Then its Card."}},
            "key": "sess1#card"
        });
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [card]})), now());
        c
    }

    /// Attack: a card that takes payments stands with its Approve before KIFF's lines came, and somebody says yes without the
    /// two figures it holds: past what it asks, past what it's refused. Seen on another app. Its lines late, never, short of
    /// one, and there; with this computer's key, and asked of the phone.
    #[test]
    fn no_yes_stands_before_every_line_is_read() {
        let card = |lines: Value| {
            let d = json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1", "label": "Deposits",
                "cards": [{"grants": [{"action": "take_payment", "per_action_max": [{"quantity": "sum(amount)", "max": 41000}]}],
                           "lines": lines}]});
            AgentDraft::read(d.to_string().as_bytes()).unwrap()
        };
        for key in [true, false] {
            let mut c = card_step_thread();
            c.key_approves = key;
            let yes = |c: &crate::coach_send::Conversation| {
                let a = approval_of(c);
                a.approve.is_some() || a.card_on_phone.is_some() || a.phone_ask.is_some()
            };
            assert!(!yes(&c), "late, key {key}");
            c.took_draft("drf_s1", Err("Not found.".into()));
            assert!(!yes(&c), "never, key {key}");
            for (lines, there) in [
                (json!([]), false),
                (json!([" "]), false),
                (
                    json!(["Take a payment: past €135 a day it asks, past €410 it's refused"]),
                    true,
                ),
            ] {
                c.took_draft("drf_s1", Ok(card(lines.clone())));
                assert_eq!(yes(&c), there, "{lines}, key {key}");
            }
        }
    }

    /// Attack: Coach's tools stand on a card whose yes doesn't give them (the phone signs its own list), or are given by a yes
    /// to a card that showed another list.
    #[test]
    fn coachs_line_stands_only_where_this_computers_key_gives_the_yes() {
        let with = |digest: &str| {
            let d = json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1", "label": "Deposits",
                "cards": [{"grants": [{"action": "list_mail"}], "lines": ["Read the mail: goes ahead"]}],
                "coach": {"digest": digest, "line": "Coach can see your tafs.", "asks_first": [],
                    "goes_ahead": [{"name": "See your tafs", "does": "Reads them.", "limit": "500 calls a day, then calls are refused"}]}});
            AgentDraft::read(d.to_string().as_bytes()).unwrap()
        };
        let mut c = card_step_thread();
        c.took_draft("drf_s1", Ok(with("sha256:1")));
        let on = |c: &crate::coach_send::Conversation| match approval_of(c).draft {
            Some(DraftShown::Card { coach, .. }) => coach.map(|o| o.digest),
            d => panic!("{d:?}"),
        };
        assert_eq!(on(&c), None, "the phone's yes");
        c.key_approves = true;
        assert_eq!(on(&c).as_deref(), Some("sha256:1"));
        // What was drawn is held to what's there at the press, the list with it.
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let drawn = card_step(&w, &c, "card", now());
        assert!(drawn.is_some());
        c.took_draft("drf_s1", Ok(with("sha256:2")));
        assert_ne!(card_step(&w, &c, "card", now()), drawn);
    }

    #[test]
    fn the_cards_step_is_approved_here_only_with_the_key_and_the_draft_read() {
        let mut c = card_step_thread();
        // No key with this computer: the gate's line, as before.
        c.drafts.insert("drf_s1".into(), draft("draft"));
        let a = approval_of(&c);
        assert!(a.approve.is_none() && a.gate.is_some());
        // With the key, the connection made, the Card next and its draft read: Approve, in the
        // gate's place.
        c.key_approves = true;
        let a = approval_of(&c);
        assert_eq!(
            a.approve
                .as_ref()
                .map(|x| (x.id.as_str(), x.words.as_str())),
            Some(("card", "Approve"))
        );
        assert!(a.gate.is_none());
        // While it's being approved: neither.
        c.approving = Some("card".into());
        let a = approval_of(&c);
        assert!(a.approve.is_none() && a.gate.is_none());
        c.approving = Some("another".into());
        assert!(approval_of(&c).approve.is_some());
        c.approving = None;
        // The draft not read yet: no version to sign, so the gate.
        c.drafts.clear();
        let a = approval_of(&c);
        assert!(a.approve.is_none() && a.gate.is_some());
        // The connection not made yet (its approval is the phone's), or no mark of what's signed.
        for (connection, signs) in [
            (json!({"done": false}), json!({"card": false})),
            (json!(null), json!({"card": false})),
            (json!(null), json!({"card": true})),
            (json!({"done": true}), json!(null)),
        ] {
            let mut card = json!({
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_s1",
                              "waits": "owner"},
                "key": "sess1#card"
            });
            if !connection.is_null() {
                card["component"]["connection"] = connection.clone();
            }
            if !signs.is_null() {
                card["component"]["signs"] = signs.clone();
            }
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": [card]})), now());
            c.key_approves = true;
            c.drafts.insert("drf_s1".into(), draft("draft"));
            let a = approval_of(&c);
            assert!(a.approve.is_none(), "{connection} {signs}");
            assert!(a.gate.is_some(), "{connection} {signs}");
        }
        // Answered: nothing to approve.
        let mut c = card_step_thread();
        c.key_approves = true;
        c.drafts.insert("drf_s1".into(), draft("draft"));
        let answered = {
            let mut t = card_step_thread();
            let mut card = json!({
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_s1",
                              "waits": "owner", "connection": {"done": true},
                              "signs": {"card": false}},
                "key": "sess1#card"
            });
            card["answer"] = json!({"state": "answered", "words": "Approved", "answer": "approved", "at": "2026-10-16T12:00:40.000Z"});
            t.took(read(&json!({"messages": [], "components": [card]})), now());
            t.key_approves = true;
            t.drafts = c.drafts.clone();
            t
        };
        assert!(approval_of(&answered).approve.is_none());
    }

    /// Attack: the phone said yes, the chat doesn't show it yet, and Decline still goes: a no to what was approved.
    #[test]
    fn a_card_has_its_answer_once_tafs_cloud_or_kiff_says_so() {
        let card = |answer: Value| {
            let mut card = json!({
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_s1", "waits": "owner"},
                "key": "sess1#card"
            });
            if !answer.is_null() {
                card["answer"] = answer;
            }
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": [card]})), now());
            c
        };
        let mut waits = card(Value::Null);
        assert!(!waits.has_its_answer("card") && !waits.has_its_answer("another"));
        // KIFF's draft: waiting it's no answer; signed it is, and once the taf has taken its key too.
        for (status, over) in [
            ("draft", false),
            ("confirming", true),
            ("confirmed", true),
            ("claimed", true),
            ("rolling_back", false),
            ("failed", false),
            ("discarded", false),
        ] {
            waits.drafts.insert("drf_s1".into(), draft(status));
            assert_eq!(waits.has_its_answer("card"), over, "{status}");
        }
        let told = card(
            json!({"state": "answered", "words": "Approved", "answer": "approved", "at": "2026-10-16T12:00:40.000Z"}),
        );
        assert!(told.has_its_answer("card"));
        // Attack: another card came meanwhile, under the same id or for the same connection, and the no lands on it.
        let one = |id: &str, key: &str, at: &str| {
            json!({"at": at, "session": "sess1", "run": key, "seq": 6, "key": key,
                   "component": {"type": "approval", "id": id, "grant": "g1", "waits": "owner"}})
        };
        let mut c = card(Value::Null);
        c.setup = Some("setup".into());
        let first = one("card", "k1", "2026-10-16T12:00:25.000Z");
        c.took(read(&json!({"messages": [], "components": [first]})), now());
        let no = c
            .answer_drawn("card", Kind::Approval, "declined", None)
            .unwrap();
        assert!(!c.refusal_is_late(&no));
        for id in ["card", "newer"] {
            let next = one(id, "k2", "2026-10-16T12:00:30.000Z");
            c.took(
                read(&json!({"messages": [], "components": [first, next]})),
                now(),
            );
            assert!(c.refusal_is_late(&no), "{id}");
        }
        // Answered meanwhile, on the same card: a yes that stands holds the no back, and one that failed doesn't.
        for (answer, late) in [("approved", true), ("failed: not reached", false)] {
            let mut said = first.clone();
            said["answer"] = json!({"state": "answered", "words": "Approve", "answer": answer, "at": "2026-10-16T12:00:40.000Z"});
            c.took(read(&json!({"messages": [], "components": [said]})), now());
            assert_eq!(c.refusal_is_late(&no), late, "{answer}");
        }
        // Nothing of it read holds no no back.
        c.took(read(&json!({"messages": [], "components": []})), now());
        assert!(!c.refusal_is_late(&no));
        // A yes that didn't go through leaves a card that can still be declined.
        let failed = card(
            json!({"state": "answered", "words": "Approve", "answer": "failed: not reached", "at": "2026-10-16T12:00:40.000Z"}),
        );
        assert!(!failed.has_its_answer("card"));
    }

    /// The Card's step as tafs cloud sends it once the app is connected (kiff/tafs `vectors/computer-asks.json`, K1): marked
    /// as the Card's, `signs.card: true`, with nothing said of the connection. Read from "the Card is next" alone, no person
    /// was ever offered it.
    #[test]
    fn the_cards_step_is_offered_as_tafs_cloud_marks_it() {
        let thread = |signs: Value, status: &str| {
            let card = json!({
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_s1",
                              "waits": "owner", "signs": signs},
                "key": "sess1#card"
            });
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": [card]})), now());
            let mut g = grant(status, json!({}));
            g.id = "g1".into();
            c.grants = Some(vec![g]);
            c.drafts.insert("drf_s1".into(), draft("draft"));
            c
        };
        let marked = json!({"card": true, "takes": "tap"});
        for key in [false, true] {
            let mut c = thread(marked.clone(), "connected");
            c.key_approves = key;
            let a = approval_of(&c);
            assert_eq!(
                (a.card_on_phone.is_some(), a.approve.is_some()),
                (!key, key)
            );
            assert_eq!(a.phone_ask, None, "its connection is made");
            // tafs cloud couldn't read the request in time: the card has no mark. Nothing's offered, and it's read again.
            assert!(!crate::setup_shape::unmarked(&c));
            let mut late = thread(Value::Null, "connected");
            late.key_approves = key;
            assert!(crate::setup_shape::unmarked(&late));
            let a = approval_of(&late);
            assert!(a.card_on_phone.is_none() && a.approve.is_none());
            // K4: the draft not read. K3: its app not connected yet. And a connection nobody listed.
            c.drafts.clear();
            assert!(approval_of(&c).card_on_phone.is_none() && approval_of(&c).approve.is_none());
            let mut unread = thread(marked.clone(), "connected");
            unread.key_approves = key;
            unread.grants = None;
            for mut c in [
                thread(marked.clone(), "pending"),
                unread,
                thread(json!({}), "connected"),
            ] {
                c.key_approves = key;
                let a = approval_of(&c);
                assert!(a.card_on_phone.is_none() && a.approve.is_none());
            }
        }
    }

    /// Attack: the connection is approved on the phone while this computer still holds it as waiting. The card says it's done
    /// and marks the Card as what's signed, so its button stands, and planque's list is read again.
    #[test]
    fn a_connection_approved_on_the_phone_leaves_the_card_its_button() {
        let card = |done: Value| {
            json!({
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_s1",
                              "waits": "owner", "connection": done,
                              "signs": {"card": true, "takes": "fingerprint"}},
                "key": "sess1#card"
            })
        };
        let mut c = crate::coach_send::Conversation::default();
        let done = json!({"done": true, "words": "Google Sheets is connected"});
        c.took(
            read(&json!({"messages": [], "components": [card(done)]})),
            now(),
        );
        let mut held = grant("pending", json!({"signed_in": true}));
        held.id = "g1".into();
        c.grants = Some(vec![held.clone()]);
        c.drafts.insert("drf_s1".into(), draft("draft"));
        let a = approval_of(&c);
        assert!(a.card_on_phone.is_some() && a.phone_ask.is_none());
        let stale = |c: &crate::coach_send::Conversation| {
            crate::setup_shape::grant_unread(c).map(str::to_string)
        };
        assert_eq!(stale(&c), Some("g1".into()), "read again");
        held.status = "connected".into();
        c.grants = Some(vec![held]);
        assert_eq!(stale(&c), None);
        // Not done, by the card: a waiting connection is what it is, and isn't read again and again.
        c.took(
            read(&json!({"messages": [], "components": [card(Value::Null)]})),
            now(),
        );
        c.grants.as_mut().unwrap()[0].status = "pending".into();
        assert_eq!(stale(&c), None);
        assert!(approval_of(&c).card_on_phone.is_none());
    }

    /// Attack: the owner approves on their phone long after they last wrote. The chat is followed while the card waits, and
    /// its answer and Coach's work on it each begin the reads again.
    #[test]
    fn a_yes_given_on_the_phone_is_followed_as_a_message_is() {
        use crate::follow::{COACH_CARD_WINDOW, COACH_WINDOW, TICK};
        let mut c = card_step_thread();
        assert_eq!(c.followed_for(), COACH_CARD_WINDOW);
        let mut polls = crate::coach_send::polls();
        let mut reads = |c: &crate::coach_send::Conversation, secs: u64| {
            polls.lasts(c.followed_for());
            let mut n = 0;
            for _ in 0..secs * 2 {
                if polls.tick(TICK, c.moved_by(), 0.5) {
                    polls.read(&c.thread, 0.5);
                    n += 1;
                }
            }
            n
        };
        // Twenty minutes waiting, and it's still read.
        assert!(reads(&c, 1200) > 30);
        assert!(reads(&c, 60) > 0);
        let waiting = c.moved_by();
        c.thread.working_run = Some("run9".into());
        assert_ne!(c.moved_by(), waiting, "Coach at work");
        assert!(reads(&c, 10) > 0);
        let working = c.moved_by();
        c.thread.working_run = None;
        c.thread.components[0].answer = Some(crate::coach::CardAnswer {
            state: "answered".into(),
            words: "approved".into(),
            settled: Some("approved".into()),
            by: None,
            outcome: None,
            at: None,
            taken_back: false,
        });
        assert_ne!(c.moved_by(), working, "answered");
        assert_eq!(c.followed_for(), COACH_WINDOW);
        assert!(reads(&c, 10) > 0);
        // Then it's quiet, and ends.
        reads(&c, 400);
        assert_eq!(reads(&c, 600), 0);
    }

    /// Every row of the table all apps read (kiff/tafs `vectors/cards-for-the-phone.json`): what this computer asks the
    /// phone for on each of Coach's cards, a whole job's one card among them.
    #[test]
    fn every_card_asks_the_phone_for_what_the_shared_table_says() {
        let path = format!(
            "{}/../../shared/vectors/cards-for-the-phone.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let table: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let mut wrong = vec![];
        let mut asked = std::collections::BTreeMap::new();
        for (rows, key) in [("cards", false), ("own_key", true), ("card_key", true)] {
            for row in table[rows].as_array().unwrap() {
                let name = row["name"].as_str().unwrap();
                let id = row["card"].as_str().unwrap();
                let mut c = crate::coach_send::Conversation::default();
                c.took(
                    read(&json!({"messages": [], "components": row["thread"]})),
                    now(),
                );
                c.key_approves = key;
                if !row["grant"].is_null() {
                    let body = json!({"grants": [row["grant"]]}).to_string();
                    c.grants = crate::connections::Grant::read_all(body.as_bytes());
                    assert!(c.grants.is_some(), "{name}: the grant reads");
                }
                let mut signed = false;
                if !row["draft"].is_null() {
                    let d = AgentDraft::read(row["draft"].to_string().as_bytes()).unwrap();
                    signed = d.signed();
                    c.drafts.insert(d.id.clone(), d);
                }
                let lines = conversation_lines(&book(), &c, &[], Mode::Kiff, now()).unwrap();
                let mut got = None;
                for l in lines.lines {
                    match l {
                        Line::Card {
                            card: Card::Approval(a),
                            card_ref,
                        } => {
                            let this = card_ref.ends_with(&format!("#{id}"));
                            if a.card_on_phone.as_ref().is_some_and(|s| s.id == id) {
                                assert!(a.approve.is_none() && a.phone_ask.is_none(), "{name}");
                                got = Some(if signed { "told" } else { "card" });
                            } else if a.phone_ask.is_some() && this {
                                got = Some("connection");
                            }
                        }
                        Line::Card {
                            card: Card::SignIn(s),
                            ..
                        } if s.phone_ask.is_some() => got = Some("connection"),
                        _ => {}
                    }
                }
                *asked.entry(got).or_insert(0) += 1;
                let here = match name.split(' ').next() {
                    // A key here signs a Card and never a connection (`Act::ConfirmDraft`), so this computer asks the
                    // phone for one where the table's signs it itself.
                    Some("O3") => Some("connection"),
                    // A taf with no app and no Card: the phones people have draw no computer's ask for it yet.
                    Some("N1") => None,
                    _ => row["asks"].as_str(),
                };
                if got != here {
                    wrong.push(format!("{name}: {got:?}, the table {}", row["asks"]));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert!(asked[&Some("card")] > 2 && asked[&Some("connection")] > 5);
    }

    /// Attack: a phone line's card, with its price in KIFF's lines, stands under "it has no Card, so it can't move money"; or
    /// its lines are missing or read in part, and it's offered all the same. Never on this computer's key either.
    #[test]
    fn a_taf_with_no_app_and_cards_is_approved_over_kiffs_lines_alone() {
        let path = format!(
            "{}/../../shared/vectors/cards-for-the-phone.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let table: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let rows = table["cards"].as_array().unwrap();
        let row = rows
            .iter()
            .find(|r| r["name"].as_str().unwrap().starts_with("N5 "))
            .unwrap();
        let shown = |change: &dyn Fn(&mut Value, &mut Value), key: bool| {
            let (mut thread, mut draft) = (row["thread"].clone(), row["draft"].clone());
            change(&mut thread[0]["component"], &mut draft);
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": thread})), now());
            c.key_approves = key;
            if let Some(d) = AgentDraft::read(draft.to_string().as_bytes()) {
                c.drafts.insert(d.id.clone(), d);
            }
            approval_of(&c)
        };
        let whole = shown(&|_, _| {}, false);
        assert!(whole.card_on_phone.is_some() && whole.text.is_none());
        let Some(DraftShown::Card {
            may_do: Some(m), ..
        }) = &whole.draft
        else {
            panic!("KIFF's lines are drawn");
        };
        let drawn: Vec<_> = m.groups.iter().flat_map(|g| &g.lines).collect();
        let sent = row["draft"]["category_lines"].as_array().unwrap();
        assert_eq!(drawn.len(), sent.len(), "each of them");
        assert!(drawn
            .iter()
            .any(|l| l.words.contains("2,000 credits a month")));
        assert!(
            shown(&|_, _| {}, true).approve.is_some(),
            "a key here signs a Card"
        );
        type Change = Box<dyn Fn(&mut Value, &mut Value)>;
        let refused: [(&str, Change); 5] = [
            (
                "a text that says it has no Card",
                Box::new(|c, _| c["text"] = json!("It has no Card, so it can't move money.")),
            ),
            ("no lines", Box::new(|_, d| d["category_lines"] = json!([]))),
            (
                "a line in a group nobody knows",
                Box::new(|_, d| d["category_lines"][0]["group"] = json!("later")),
            ),
            (
                "a Card with terms and no words",
                Box::new(|_, d| d["cards"][0]["lines"] = json!([])),
            ),
            (
                "another version",
                Box::new(|_, d| d["version"] = json!("v4")),
            ),
        ];
        for (what, change) in refused {
            for key in [false, true] {
                let a = shown(&*change, key);
                assert!(
                    a.card_on_phone.is_none() && a.approve.is_none(),
                    "{what}, {key}"
                );
            }
        }
    }

    /// What a card shows while a part of it isn't here, as the table all apps read says (`late`).
    #[test]
    fn a_card_with_a_part_missing_shows_what_the_shared_table_says() {
        let path = format!(
            "{}/../../shared/vectors/cards-for-the-phone.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let table: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let mut wrong = vec![];
        for late in table["late"].as_array().unwrap() {
            let of = format!("{} ", late["of"].as_str().unwrap());
            let row = table["cards"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["name"].as_str().unwrap().starts_with(&of))
                .unwrap();
            let id = row["card"].as_str().unwrap();
            let missing = late["missing"].as_str();
            let mut thread = row["thread"].clone();
            if missing == Some("mark") {
                for c in thread.as_array_mut().unwrap() {
                    c["component"].as_object_mut().unwrap().remove("signs");
                }
            }
            let mut c = crate::coach_send::Conversation::default();
            c.took(read(&json!({"messages": [], "components": thread})), now());
            let grants = if missing == Some("connection") || row["grant"].is_null() {
                json!([])
            } else {
                json!([row["grant"]])
            };
            c.grants = crate::connections::Grant::read_all(
                json!({ "grants": grants }).to_string().as_bytes(),
            );
            if missing != Some("draft") && !row["draft"].is_null() {
                let d = AgentDraft::read(row["draft"].to_string().as_bytes()).unwrap();
                c.drafts.insert(d.id.clone(), d);
            }
            // A read that failed, as the app hears of one.
            if late["failed"] == true {
                match missing {
                    Some("draft") => {
                        let id = row["draft"]["id"].as_str().unwrap();
                        c.took_draft(id, Err("Offline.".into()));
                    }
                    _ => c.grants_failed = true,
                }
            }
            let lines = conversation_lines(&book(), &c, &[], Mode::Kiff, now()).unwrap();
            let mut got = "nothing";
            for l in &lines.lines {
                let (asks, unread, failed) = match l {
                    Line::Card {
                        card: Card::Approval(a),
                        card_ref,
                    } if card_ref.ends_with(&format!("#{id}")) => (
                        a.approve.is_some() || a.phone_ask.is_some() || a.card_on_phone.is_some(),
                        a.unread.is_some(),
                        a.unread_failed,
                    ),
                    Line::Card {
                        card: Card::SignIn(s),
                        ..
                    } => (s.phone_ask.is_some(), s.unread.is_some(), s.unread_failed),
                    _ => continue,
                };
                got = if asks {
                    "asks"
                } else if !unread {
                    got
                } else if late["since"].as_u64().unwrap() < 60 && !failed {
                    "reading"
                } else {
                    "not_read"
                };
            }
            if got != late["shows"].as_str().unwrap() {
                wrong.push(format!(
                    "{}: {got}, the table {}",
                    late["name"], late["shows"]
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Attack: a job's draft whose lines don't name each app it connects, the person's own kinds on it, or a request this
    /// computer couldn't check: no button, since the phone would sign more than was read here.
    #[test]
    fn a_whole_jobs_card_is_asked_only_as_it_was_read() {
        let path = format!(
            "{}/../../shared/vectors/cards-for-the-phone.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let table: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let row = table["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"].as_str().unwrap().starts_with("J1 "))
            .unwrap();
        let job = |draft: &Value| {
            let mut c = crate::coach_send::Conversation::default();
            c.took(
                read(&json!({"messages": [], "components": row["thread"]})),
                now(),
            );
            let body = json!({"grants": [row["grant"]]}).to_string();
            c.grants = crate::connections::Grant::read_all(body.as_bytes());
            if let Some(d) = AgentDraft::read(draft.to_string().as_bytes()) {
                c.drafts.insert(d.id.clone(), d);
            }
            c
        };
        let whole = job(&row["draft"]);
        let a = approval_of(&whole);
        let step = a.card_on_phone.expect("the phone's button");
        assert_eq!((step.draft.as_str(), step.version.as_str()), ("d_1", "v3"));
        assert!(
            matches!(&a.draft, Some(DraftShown::Card { next_words: None, may_do: Some(m), .. })
                if m.groups[0].lines[0].words.starts_with("Connects Outlook")),
            "the Card is drawn whole, its apps first"
        );
        // planque lists a request with its words in this reader's language, and its digest covers them (`digest_v` 2), while
        // the draft holds the request's own: the same yes, in any language.
        for (lang, text) in [
            ("fr", "Se connecter à Mail."),
            ("de", "Mit Mail verbinden."),
        ] {
            let mut listed = row["grant"].clone();
            listed["digest_v"] = json!(2);
            listed["lang"] = json!(lang);
            listed["text"] = json!(text);
            let covers = crate::connections::digest_covers(&listed).unwrap();
            listed["digest"] = json!(crate::jcs::digest(&covers).unwrap());
            assert_ne!(listed["digest"], row["grant"]["digest"]);
            let mut c = job(&row["draft"]);
            let body = json!({"grants": [listed]}).to_string();
            c.grants = crate::connections::Grant::read_all(body.as_bytes());
            assert!(c.grants.as_ref().unwrap()[0].digest_matches);
            assert!(approval_of(&c).card_on_phone.is_some(), "{lang}");
        }
        let mut fewer = row["draft"].clone();
        fewer["category_lines"].as_array_mut().unwrap().pop();
        assert_eq!(approval_of(&job(&fewer)).card_on_phone, None);
        let mut odd = row["draft"].clone();
        odd["connections"] = json!([{"grant": 7}]);
        assert_eq!(approval_of(&job(&odd)).card_on_phone, None);
        assert_eq!(approval_of(&job(&odd)).phone_ask, None);
        let mut c = job(&row["draft"]);
        c.grants.as_mut().unwrap()[0].digest_matches = false;
        assert_eq!(approval_of(&c).card_on_phone, None);
        let mut c = job(&row["draft"]);
        c.kind_picks.insert(
            crate::tool_kinds::pick_key(&c.drafts["d_1"]),
            [("a".to_string(), crate::tool_kinds::ToolKind::Read)].into(),
        );
        assert_eq!(approval_of(&c).card_on_phone, None);
    }

    /// Attack: with two apps the taf's Card is refused on the first app's card and signed on the second's, and the first goes on
    /// standing open and red with a Decline, over a Card that's signed. It's history once the same draft is signed below it.
    #[test]
    fn a_refused_card_folds_once_its_draft_is_signed_on_a_later_one() {
        let folded = |later: &str, draft: &str| {
            let card = |id: &str, grant: &str, draft: &str, answer: &str, at: &str| {
                json!({"at": at, "session": "s", "run": "r", "seq": 1, "key": format!("s#{id}"),
                    "component": {"type": "approval", "id": id, "grant": grant, "service": "outlook", "text": "x", "waits": "owner", "draft": draft},
                    "answer": {"state": "answered", "words": "Genehmigen", "answer": answer, "at": at}})
            };
            let mut c = crate::coach_send::Conversation::default();
            c.took(
                read(&json!({"messages": [], "components": [
                    card("first", "g1", "drf_1", "failed: the other app waits", "2026-12-23T12:09:00.000Z"),
                    card("second", "g2", draft, later, "2026-12-23T12:20:00.000Z")]})),
                now(),
            );
            c.thread.replaced("first")
        };
        assert!(folded("approved", "drf_1") && folded("already approved", "drf_1"));
        assert!(!folded("declined", "drf_1") && !folded("failed: again", "drf_1"));
        assert!(
            !folded("connected", "drf_1"),
            "its app is connected, and its Card is still to sign"
        );
        assert!(
            !folded("approved", "drf_2"),
            "another draft says nothing of it"
        );
    }

    /// The two cards of a real chat in German, as tafs cloud served them, and a no and a re-ask: each says what became of it,
    /// in tafs cloud's own line, and none says "Approved".
    #[test]
    fn a_card_that_didnt_go_through_never_says_approved_in_any_language() {
        let shown = |words: &str, settled: &str| {
            let c = phone_ask_thread(
                json!({}),
                json!({"answer": {"state": "answered", "words": words, "answer": settled, "at": "2026-12-23T12:10:02.760Z"}}),
            );
            approval_of(&c)
        };
        let line = "Genehmigen · hat nicht geklappt: Google Sheets wartet noch auf seine eigene Genehmigung.";
        for words in [line, "Genehmigen · hat nicht geklappt"] {
            let a = shown(
                words,
                "failed: Google Sheets still waits for its own approval; ask for it first",
            );
            assert_eq!(
                a.failed.as_deref(),
                Some(words),
                "the owner's line, not Coach's"
            );
            assert_eq!((a.folded.is_none(), a.stroke), (true, Tone::No));
            assert_eq!(a.eyebrow, "Didn't go through");
        }
        let no = shown("Abgelehnt", "declined");
        assert_eq!(
            no.folded.map(|f| (f.tone, f.mark)),
            Some((Tone::Dim, Mark::Minus))
        );
        let again = shown("Coach fragt noch einmal nach der App.", "asked again");
        assert_eq!(again.failed, None);
        assert_eq!(
            again.folded.map(|f| (f.text, f.mark)),
            Some(("Coach fragt noch einmal nach der App.".into(), Mark::Minus))
        );
        assert!(again.approve.is_none() && again.card_on_phone.is_none() && again.gate.is_none());
        let yes = shown("Genehmigt", "approved");
        assert_eq!(yes.folded.map(|f| f.mark), Some(Mark::Check));
        // Its request ran out: over, with nothing to approve and nothing to read again.
        let late = shown("Abgelaufen um 14:05", "ran out");
        assert_eq!((late.failed.as_ref(), late.unread.as_ref()), (None, None));
        assert_eq!(
            late.folded.map(|f| (f.text, f.tone, f.mark)),
            Some(("Abgelaufen um 14:05".into(), Tone::Dim, Mark::Minus))
        );
        assert!(late.approve.is_none() && late.card_on_phone.is_none() && late.gate.is_none());
    }

    /// Attack: a request ran out, and its card says that it was answered, with a green check, or that Coach drove the app.
    #[test]
    fn a_card_that_ran_out_never_reads_as_done() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let (read_drafts, errors) = (HashMap::new(), HashMap::new());
        let drafts = Drafts {
            read: &read_drafts,
            errors: &errors,
            grants: None,
            grants_failed: false,
            knobs: None,
            knob_errors: None,
            versions: None,
            key_approves: false,
            approving: None,
            kinds: None,
        };
        for kind in ["confirm", "questions", "sign_in", "drive", "app_event"] {
            let t = read(&json!({"messages": [], "components": [{
                "at": "2026-12-23T12:09:00.000Z", "session": "s", "run": "r", "seq": 1, "key": "s#c",
                "component": {"type": kind, "id": "c", "text": "Drive Gmail", "options": [], "questions": []},
                "answer": {"state": "answered", "words": "Ran out 14:05", "answer": "ran out",
                           "at": "2026-12-23T13:05:00.000Z"}}]}));
            let drawn = card(&w, &t, &t.components[0], &[], Mode::Kiff, drafts, now());
            let Ok(Some(Card::Outcome(o))) = drawn else {
                panic!("{kind}")
            };
            assert_eq!(
                (o.text.as_str(), o.tone, o.mark),
                ("Ran out 14:05", Tone::Dim, Mark::Minus),
                "{kind}"
            );
        }
    }

    /// Attack: a sign-in's request ran out in the morning, and in the evening its card still says that it waits, or that it failed, and
    /// there's no way on but to know what to write.
    #[test]
    fn a_request_that_ended_says_so_and_can_be_asked_anew() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let (read_drafts, errors) = (HashMap::new(), HashMap::new());
        let failed = crate::connections::Grant::read_all(
            br#"{"grants":[{"id":"g1","status":"failed","text":"t","digest":"d","events":[],"vendor":"Google Calendar",
                "request":{"server":"s","agent":"a","tools":[]}}]}"#,
        )
        .unwrap();
        let drafts = Drafts {
            read: &read_drafts,
            errors: &errors,
            grants: Some(&failed),
            grants_failed: false,
            knobs: None,
            knob_errors: None,
            versions: None,
            key_approves: false,
            approving: None,
            kinds: None,
        };
        let shown = |ended: Value| {
            let t = read(&json!({"messages": [], "components": [{
                "at": "2026-12-28T09:00:00.000Z", "session": "s", "run": "r", "seq": 1, "key": "s#c",
                "component": {"type": "approval", "id": "c", "grant": "g1", "waits": "owner", "ended": ended}}]}));
            match card(&w, &t, &t.components[0], &[], Mode::Kiff, drafts, now()) {
                Ok(Some(Card::Approval(a))) => *a,
                _ => panic!("no approval"),
            }
        };
        let again = json!({"words": {"button": "Ask again"}, "ask": "Ask me again to connect Google Calendar."});
        let a = shown(
            json!({"at": "2026-12-28T10:00:00Z", "words": "This request is no longer open.", "again": again}),
        );
        assert_eq!(a.failed, None);
        assert_eq!(
            a.folded.map(|f| (f.text, f.tone, f.mark)),
            Some((
                "This request is no longer open.".into(),
                Tone::Dim,
                Mark::Minus
            ))
        );
        assert_eq!(
            a.ask_again.map(|x| (x.button, x.ask)),
            Some((
                "Ask again".into(),
                "Ask me again to connect Google Calendar.".into()
            ))
        );
        // A newer one took its place: its line, and no button.
        let past = shown(json!({"words": "This request is no longer open."}));
        assert!(past.folded.is_some() && past.ask_again.is_none());
        // Half a mark is no button: the line stands without it.
        let half = shown(json!({"words": "No longer open.", "again": {"words": {}, "ask": "x"}}));
        assert!(half.folded.is_some() && half.ask_again.is_none());
        // With no mark it's what it was: a sign-in that failed, with nothing asked of it.
        let unmarked = shown(Value::Null);
        assert!(unmarked.ask_again.is_none() && unmarked.folded.is_none());
    }

    /// Attack: a sign-in card that ran out goes on saying "Needs you", with Not now under it, since only an approval was drawn as ended.
    /// By the server's own sample: an approval, a sign-in that can be asked anew, and one that its person turned down.
    #[test]
    fn a_sign_in_that_ended_waits_for_nobody() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let (read_drafts, errors) = (HashMap::new(), HashMap::new());
        let path = format!(
            "{}/../../shared/contracts/conversation-ended.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let mut served = file["answer"].clone();
        served["messages"] = json!([]);
        for mode in [Mode::Kiff, Mode::SignedOut] {
            let drafts = Drafts {
                read: &read_drafts,
                errors: &errors,
                grants: None,
                grants_failed: false,
                knobs: None,
                knob_errors: None,
                versions: None,
                key_approves: false,
                approving: None,
                kinds: None,
            };
            let drawn = |v: &Value| -> Vec<(String, Option<String>)> {
                let t = read(v);
                t.components
                    .iter()
                    .map(|c| match card(&w, &t, c, &[], mode, drafts, now()) {
                        Ok(Some(Card::Approval(a))) => (
                            a.folded.map(|f| f.text).unwrap_or_default(),
                            a.ask_again.map(|x| x.ask),
                        ),
                        Ok(Some(Card::Ended { line, again })) => {
                            assert_eq!((line.tone, line.mark), (Tone::Dim, Mark::Minus));
                            (line.text, again.map(|x| x.ask))
                        }
                        Ok(Some(Card::SignIn(s))) => (s.eyebrow, None),
                        _ => panic!("no card"),
                    })
                    .collect()
            };
            let said = "This request is no longer open, so there's nothing to approve here. If you still want it, tell Coach.";
            assert_eq!(
                drawn(&served),
                [
                    (said.into(), Some("I still want to connect Stripe.".into())),
                    (said.into(), Some("I still want to connect Gmail.".into())),
                    (said.into(), None),
                ]
            );
            // With no mark it's what it was: it waits.
            let mut open = served.clone();
            open["components"][1]["component"]["ended"] = Value::Null;
            let eyebrow = w.line("coach.sign_in.eyebrow").unwrap();
            assert_eq!(drawn(&open)[1], (eyebrow, None));
        }
    }

    /// Attack: a read comes without a card's marks, the card shrinks, and Refuse stands where Approve was. The same card
    /// keeps them; another draft, another request or an answered card doesn't.
    #[test]
    fn a_card_keeps_its_marks_when_a_read_comes_without_them() {
        let thread = |draft: &str, signs: Value, wider: Value| {
            read(&json!({"messages": [], "components": [{
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "approval", "id": "card", "grant": "g1", "draft": draft,
                              "waits": "owner", "signs": signs, "wider": wider},
                "key": "sess1#card"
            }]}))
        };
        let marked = json!({"card": false, "takes": "tap", "words": "Its Card comes next"});
        let mut c = crate::coach_send::Conversation::default();
        c.took(
            thread(
                "d1",
                marked.clone(),
                json!({"words": "Wider than the job."}),
            ),
            now(),
        );
        let first = c.thread.components[0].component.clone();
        c.took(thread("d1", Value::Null, Value::Null), now());
        assert_eq!(c.thread.components[0].component, first, "as it was");
        assert!(!crate::setup_shape::unmarked(&c));
        // New marks are taken at once.
        c.took(
            thread(
                "d1",
                json!({"card": true, "takes": "fingerprint"}),
                Value::Null,
            ),
            now(),
        );
        let signs = c.thread.components[0].component.signs.clone().unwrap();
        assert_eq!(signs.card, Some(true));
        assert!(c.thread.components[0].component.wider.is_none());
        // Drafted again: the old draft's marks say nothing of the new one.
        c.took(thread("d2", Value::Null, Value::Null), now());
        assert!(crate::setup_shape::unmarked(&c));
    }

    /// Attack: the Card changes while its page is open, and the press signs a version nobody read. What's pressed must be
    /// the Card as it stands: another version, other lines, or the person's own kinds since, and it isn't.
    #[test]
    fn a_press_is_for_the_card_that_was_drawn_and_no_other() {
        for key in [true, false] {
            let mut c = card_step_thread();
            c.key_approves = key;
            c.drafts.insert("drf_s1".into(), draft("draft"));
            let drawn = approval_of(&c).draft;
            assert!(drawn.is_some());
            assert_eq!(card_step(&book(), &c, "card", now()), Some(drawn.clone()));
            // The same words at another version: not the one they read.
            let mut next = draft("draft");
            next.version = "v2".into();
            c.drafts.insert("drf_s1".into(), next);
            let now2 = card_step(&book(), &c, "card", now());
            assert!(now2.is_some() && now2 != Some(drawn.clone()));
            // Other words at the same version.
            let mut other = draft("draft");
            other.cards.as_mut().unwrap()[0].kiff_lines = Some(vec!["Refund any payment".into()]);
            c.drafts.insert("drf_s1".into(), other);
            assert_ne!(card_step(&book(), &c, "card", now()), Some(drawn));
            // Not read any more, or another card's: no step at all.
            c.drafts.clear();
            assert_eq!(card_step(&book(), &c, "card", now()), None);
            assert_eq!(card_step(&book(), &c, "another", now()), None);
        }
    }

    /// Signed on the phone while Coach was closed: found when the thread is read, for that version alone.
    #[test]
    fn a_card_signed_while_nobody_was_here_is_found() {
        let mut c = card_step_thread();
        c.drafts.insert("drf_s1".into(), draft("draft"));
        assert!(signed_unsaid(&book(), &c, now()).is_empty());
        c.drafts.insert("drf_s1".into(), draft("confirmed"));
        assert_eq!(
            signed_unsaid(&book(), &c, now()),
            [("card".to_string(), "drf_s1:v1".to_string())]
        );
    }

    /// Where no key here signs, the Card step is the phone's, on the Card as it's drawn: the same step, never both, and
    /// never for a Card that isn't read, has no words, holds nothing, or carries the person's own kinds.
    #[test]
    fn a_card_no_key_here_signs_is_asked_of_the_phone() {
        let mut c = card_step_thread();
        assert_eq!(approval_of(&c).card_on_phone, None, "not read yet");
        c.drafts.insert("drf_s1".into(), draft("draft"));
        let a = approval_of(&c);
        assert_eq!(a.card_on_phone.map(|s| s.id), Some("card".to_string()));
        assert!(a.approve.is_none() && a.gate.is_some());
        // tafs cloud is being told of the tap: neither, until it answers.
        c.approving = Some("card".into());
        assert_eq!(approval_of(&c).card_on_phone, None);
        c.approving = None;
        // The person's own kinds: the phone signs the Card as drafted, and would lose them.
        let key = crate::tool_kinds::pick_key(&draft("draft"));
        c.kind_picks.insert(
            key,
            [("a".to_string(), crate::tool_kinds::ToolKind::Read)].into(),
        );
        assert_eq!(approval_of(&c).card_on_phone, None);
        c.kind_picks.clear();
        let mut empty = draft("draft");
        empty.cards = Some(vec![]);
        c.drafts.insert("drf_s1".into(), empty);
        assert_eq!(approval_of(&c).card_on_phone, None, "no Card in it");
        c.drafts.insert("drf_s1".into(), draft("draft"));
        // A key here signs it: the phone isn't asked too.
        c.key_approves = true;
        let a = approval_of(&c);
        assert!(a.approve.is_some() && a.card_on_phone.is_none());
    }

    /// A Card step whose draft has terms sent without KIFF's lines: no Approve (the gate's line stays), and the draft
    /// says KIFF's words are missing, with Try again. The same draft with KIFF's lines is drawn and approved here.
    #[test]
    fn an_unworded_draft_is_said_missing_and_never_approved() {
        let read_draft = |cards: Value| {
            AgentDraft::read(
                json!({"id": "drf_s1", "agent_id": "refunds-x", "status": "draft", "version": "v1",
                       "label": "Refunds", "cards": cards})
                .to_string()
                .as_bytes(),
            )
            .unwrap()
        };
        let mut c = card_step_thread();
        c.key_approves = true;
        c.drafts.insert(
            "drf_s1".into(),
            read_draft(json!([{"grants": [{"action": "list"}]}])),
        );
        let a = approval_of(&c);
        assert!(a.approve.is_none());
        assert_eq!(
            a.draft,
            Some(DraftShown::NotRead {
                id: "drf_s1".into(),
                why: book().line("approval.card_words_missing").unwrap(),
                try_again: "Try again".into(),
            })
        );
        c.drafts.insert(
            "drf_s1".into(),
            read_draft(json!([{"lines": ["x"], "grants": [{"action": "list"}]}])),
        );
        let a = approval_of(&c);
        assert!(a.approve.is_some());
        assert!(!matches!(a.draft, Some(DraftShown::NotRead { .. })));
    }

    /// Attack: a card that waits comes with the read, dated before what Coach wrote with it, which is drawn already: put in at
    /// its own date it would jump above those words.
    #[test]
    fn a_waiting_card_new_to_the_screen_stays_under_coachs_words() {
        let mut c = approval_thread(None);
        let card = c.thread.components[0].clone();
        let words = json!({"messages": [{"at": (card.first_at + chrono::Duration::seconds(5)).to_rfc3339(), "from": "taf",
            "text": "I'm waiting for you to approve the card.", "session": card.session}], "components": []});
        let said = read(&words).messages;
        c.thread.messages.extend(said);
        let ids = |c: &crate::coach_send::Conversation| {
            let lines = conversation_lines(&book(), c, &[], Mode::Kiff, now()).unwrap();
            lines.order.iter().map(|e| e.id.clone()).collect::<Vec<_>>()
        };
        let fresh = ids(&c);
        let (at_card, at_words) = (
            fresh.iter().position(|i| i.starts_with("c|")).unwrap(),
            fresh.iter().rposition(|i| i.starts_with("m|")).unwrap(),
        );
        assert!(at_words < at_card, "opened afresh: {fresh:?}");
        c.drawn = fresh
            .iter()
            .filter(|i| i.starts_with("m|"))
            .map(|i| crate::coach::Entry {
                id: i.clone(),
                owner_text: None,
            })
            .collect();
        assert_eq!(ids(&c), fresh, "and while it's on screen");
    }

    /// Attack: KIFF can't be reached, and the card says so twice, with two Try agains, of which one reads the draft alone; or
    /// the draft came, and what's wrong with it isn't said any more.
    #[test]
    fn a_draft_that_isnt_read_is_said_in_one_line_with_its_reason() {
        let mut c = approval_thread(None);
        let a = approval_of(&c);
        let request = a.unread.clone().unwrap();
        assert!(a.one_line(&c), "while it reads");
        assert_eq!(unread_why(&c, &request), None);
        c.took_draft("drf_s1", Err("It didn't reach the server.".into()));
        assert!(approval_of(&c).one_line(&c), "once it failed");
        assert_eq!(
            unread_why(&c, &request).as_deref(),
            Some("It didn't reach the server.")
        );
        c.took_draft("drf_s1", Ok(draft("draft")));
        assert!(
            !approval_of(&c).one_line(&c),
            "a draft that's here is drawn"
        );
        assert_eq!(unread_why(&c, &request), None);
        assert_eq!(unread_why(&c, "card//"), None, "a request that names none");
    }

    #[test]
    fn an_approval_shows_planques_grant_once_read() {
        let mut c = grant_thread(None);
        // Not read: the card's own words, and no Card-next line without a grant.
        let a = approval_of(&c);
        assert_eq!(a.text.as_deref(), Some("Coach's own words."));
        assert_eq!((a.request, a.connected, a.card_next), (None, None, None));
        // Read and waiting: planque's words, its terms under Details, the digest line.
        c.grants = Some(vec![grant("pending", json!({}))]);
        let a = approval_of(&c);
        assert_eq!(a.text, None);
        let r = a.request.unwrap();
        assert_eq!(r.text, "Read and send your mail.");
        assert_eq!(r.terms, ["mail.read", "mail.send"]);
        assert_eq!(
            r.mismatch.as_deref(),
            Some("This request doesn't match what it shows, so it can't be approved.")
        );
        assert_eq!(a.card_next.as_deref(), Some("Then its Card."));
        assert!(a.gate.is_some());
        // Connected: its one line.
        c.grants = Some(vec![grant("connected", json!({}))]);
        let a = approval_of(&c);
        assert_eq!(a.connected.as_deref(), Some("Gmail is connected"));
        assert_eq!(a.request, None);
        // planque failed it: the card says so in planque's words, never its reason.
        c.grants = Some(vec![grant(
            "failed",
            json!({"status_words": "Gmail refused the sign-in.", "reason": "invalid_grant"}),
        )]);
        let a = approval_of(&c);
        let failed = a.failed.unwrap();
        assert!(failed.contains("Gmail refused the sign-in."), "{failed}");
        assert!(!failed.contains("invalid_grant"), "{failed}");
        // Approved, and connected: said so.
        let mut c = grant_thread(Some("approved"));
        c.grants = Some(vec![grant("connected", json!({}))]);
        let a = approval_of(&c);
        assert_eq!(a.folded.unwrap().text, "Approved · Gmail is connected");
        // Approved, then failed at planque: not done.
        c.grants = Some(vec![grant("disconnected", json!({}))]);
        assert_eq!(
            card_state(
                &c.thread,
                &c.thread.components[0].component,
                c.grants.as_deref()
            ),
            CardState::Failed(None)
        );
    }

    /// A connection's card waiting on the person, its grant `grt_AAAAAAAAAAAAAAAA` as planque lists
    /// it with the digest this computer rebuilt: the phone may be asked for its approve.
    /// Attack: a sign-in that gives nothing sends its person to their phone, or one that gives something is opened by a tap.
    #[test]
    fn a_sign_in_opens_by_a_tap_only_where_planque_says_so_on_either_card() {
        let says = json!({"sign_in_tap": true, "request": {"server": "stripe", "agent": "a1", "tools": []}});
        let tap_on = |c: &crate::coach_send::Conversation, mode| {
            let l = conversation_lines(&book(), c, &[], mode, now()).unwrap();
            l.lines.iter().find_map(|l| match l {
                Line::Card { card, .. } => match card {
                    Card::Approval(a) => Some(a.tap.is_some()),
                    Card::SignIn(s) => Some(s.tap.is_some()),
                    _ => None,
                },
                _ => None,
            })
        };
        for kind in ["approval", "sign_in"] {
            let c = phone_ask_thread(says.clone(), json!({"type": kind}));
            assert_eq!(tap_on(&c, Mode::Kiff), Some(true), "{kind}");
            assert_eq!(tap_on(&c, Mode::Sample), Some(false), "{kind}, the sample");
            let c = phone_ask_thread(json!({}), json!({"type": kind}));
            assert_eq!(tap_on(&c, Mode::Kiff), Some(false), "{kind}, not said");
        }
    }

    fn phone_ask_thread(extra: Value, card: Value) -> crate::coach_send::Conversation {
        let mut component = json!({"type": "approval", "id": "card", "grant": "grt_AAAAAAAAAAAAAAAA",
            "service": "gmail", "text": "Coach's own words.", "waits": "owner"});
        for (k, v) in card.as_object().unwrap() {
            component[k] = v.clone();
        }
        let mut shown = json!({"at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2",
            "seq": 6, "component": component, "key": "sess1#card"});
        // An answer is the shown card's, not its component's.
        if let Some(answer) = shown["component"].as_object_mut().unwrap().remove("answer") {
            shown["answer"] = answer;
        }
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [shown]})), now());
        let mut g = grant("pending", extra);
        g.id = "grt_AAAAAAAAAAAAAAAA".into();
        g.digest = "a".repeat(64);
        g.digest_matches = true;
        c.grants = Some(vec![g]);
        c
    }

    /// Coach's sign-in card asks the phone for the same approve: the phone approves, opens the app's page and finishes
    /// there. A phone draws that ask only while nobody has answered the connection's request, so nothing else is asked.
    #[test]
    fn a_sign_in_card_asks_the_phone_to_approve_and_sign_in() {
        let w = book();
        let shown = |c: &crate::coach_send::Conversation, mode| {
            conversation_lines(&w, c, &[], mode, now())
                .unwrap()
                .lines
                .into_iter()
                .find_map(|l| match l {
                    Line::Card {
                        card: Card::SignIn(s),
                        ..
                    } => Some(s),
                    _ => None,
                })
                .expect("a sign-in card")
        };
        let mut c = phone_ask_thread(json!({}), json!({"type": "sign_in"}));
        let s = shown(&c, Mode::Kiff);
        let ask = s.phone_ask.expect("asked for its approve");
        assert_eq!(ask.grant, "grt_AAAAAAAAAAAAAAAA");
        assert_eq!(
            String::from_utf8(ask.body).unwrap(),
            format!(r#"{{"digest":"{}"}}"#, "a".repeat(64))
        );
        assert!(s.gate.is_some(), "for a session that can't ask");
        assert_eq!(shown(&c, Mode::Sample).phone_ask, None);
        for status in ["approved", "signed_in", "needs_reconnect", "failed"] {
            c.grants.as_mut().unwrap()[0].status = status.into();
            assert_eq!(shown(&c, Mode::Kiff).phone_ask, None, "{status}");
        }
        c.grants = None;
        assert_eq!(shown(&c, Mode::Kiff).phone_ask, None);
    }

    /// Attack: in production, an office read its whole request and stood before "this device can't approve": tafs cloud's marks
    /// had come late. What isn't read is said as that, for each thing that can be missing, and never once it's all there.
    #[test]
    fn a_card_not_read_says_so_and_not_that_this_computer_cant() {
        let marked = json!({"signs": {"card": false, "takes": "tap"}});
        let c = phone_ask_thread(json!({}), json!({}));
        assert!(
            approval_of(&c).unread.is_some(),
            "no mark of what a yes signs"
        );
        let mut c = phone_ask_thread(json!({}), marked.clone());
        assert_eq!(approval_of(&c).unread, None);
        let named = c.grants.take();
        assert!(
            approval_of(&c).unread.is_some(),
            "its connection isn't listed"
        );
        c.grants = named;
        let with_draft =
            json!({"signs": {"card": true, "takes": "fingerprint"}, "draft": "drf_s1"});
        let c = phone_ask_thread(json!({}), with_draft);
        let one = approval_of(&c).unread.expect("KIFF's draft isn't here");
        assert!(one.contains("grt_AAAAAAAAAAAAAAAA") && one.contains("drf_s1"));
        // Its app is what it waits on: there's nothing to read.
        let c = phone_ask_thread(json!({}), json!({"waits": "app"}));
        assert_eq!(approval_of(&c).unread, None);
        // An answered card asks nothing.
        let c = phone_ask_thread(
            json!({}),
            json!({"answer": {"state": "answered", "words": "Approved"}}),
        );
        assert_eq!(approval_of(&c).unread, None);
    }

    /// A second taf on an app they've connected before: planque lists its request signed in and pending, and its tools wait
    /// for the same approve. Read as answered, it left a person with "this device can't approve" and nothing to press.
    #[test]
    fn a_connection_already_signed_in_still_asks_the_phone_for_its_tools() {
        let mut c = phone_ask_thread(json!({"signed_in": true}), json!({}));
        c.grants.as_mut().unwrap()[0].request.tools.clear();
        assert_eq!(approval_of(&c).phone_ask, None, "no tools chosen yet");
        let read = crate::connections::Tool {
            tool: "read_mail".into(),
            name: None,
            title: None,
            read_only: Some(true),
            setup_reads: None,
        };
        c.grants.as_mut().unwrap()[0].request.tools = vec![read];
        let ask = approval_of(&c)
            .phone_ask
            .expect("asked for its tools' approve");
        assert_eq!(ask.grant, "grt_AAAAAAAAAAAAAAAA");
        for status in ["approved", "signed_in", "listed", "connected", "failed"] {
            c.grants.as_mut().unwrap()[0].status = status.into();
            assert_eq!(approval_of(&c).phone_ask, None, "{status}");
        }
    }

    #[test]
    fn a_connections_card_asks_the_phone_for_its_approve_only_while_it_waits() {
        // Waiting, no taf's Card, digest rebuilt: planque's approve, the digest alone, in JCS.
        let a = approval_of(&phone_ask_thread(json!({}), json!({})));
        let ask = a.phone_ask.expect("asked for its approve");
        assert_eq!(ask.grant, "grt_AAAAAAAAAAAAAAAA");
        let digest = "a".repeat(64);
        assert_eq!(
            String::from_utf8(ask.body.clone()).unwrap(),
            format!(r#"{{"digest":"{digest}"}}"#)
        );
        assert!(crate::asks::grant_approve_askable(
            &crate::asks::grant_approve_path("t1", &ask.grant),
            "t1",
            &ask.body
        ));
        assert!(
            a.gate.is_some(),
            "the gate line stays for a session that can't ask"
        );
        // A grant with a profile: the profile's own hash, never its words'.
        let profile = json!({"version": "kiff.profile.v1", "operations": []});
        let mut c = phone_ask_thread(json!({}), json!({}));
        c.grants.as_mut().unwrap()[0].profile = Some(profile.clone());
        let a = approval_of(&c);
        let hash = crate::jcs::digest(&profile).unwrap();
        assert_eq!(
            String::from_utf8(a.phone_ask.unwrap().body).unwrap(),
            format!(r#"{{"digest":"{digest}","kiff_profile":{{"profile_sha256":"{hash}"}}}}"#)
        );
        // A card with the taf's Card: the phone's approve connects the app only, so it isn't asked.
        assert_eq!(
            approval_of(&phone_ask_thread(json!({}), json!({"draft": "drf_s1"}))).phone_ask,
            None
        );
        // The Card is approved next, on the same card: its connection is asked first, or neither ever could be.
        let next = |card: bool| json!({"draft": "drf_s1", "signs": {"card": card}});
        let mut c = phone_ask_thread(json!({}), next(false));
        assert_eq!(
            approval_of(&c).phone_ask,
            None,
            "the draft isn't read: it may name its connections"
        );
        c.drafts.insert("drf_s1".into(), draft("draft"));
        let first = approval_of(&c);
        assert!(first.phone_ask.is_some() && first.card_on_phone.is_none());
        // One approval that signs both: the phone's approve of the connection alone would leave the Card unsigned.
        let both = approval_of(&phone_ask_thread(json!({}), next(true)));
        assert_eq!(both.phone_ask, None);
        // Answered, connected, re-asked, or a digest this computer didn't rebuild: none.
        let mut c = phone_ask_thread(
            json!({}),
            json!({"answer": {"state": "answered", "words": "Declined", "answer": "declined", "at": "2026-10-16T12:00:40.000Z"}}),
        );
        assert_eq!(approval_of(&c).phone_ask, None);
        c = phone_ask_thread(json!({}), json!({}));
        c.grants.as_mut().unwrap()[0].status = "connected".into();
        assert_eq!(approval_of(&c).phone_ask, None);
        c = phone_ask_thread(
            json!({"setup_reads_ask": {"tools": ["fetch"], "digest": "sha256:ask1"}}),
            json!({}),
        );
        assert_eq!(approval_of(&c).phone_ask, None);
        c = phone_ask_thread(json!({}), json!({}));
        c.grants.as_mut().unwrap()[0].digest_matches = false;
        assert_eq!(approval_of(&c).phone_ask, None);
        // Another grant than the card's, or one whose id KIFF wouldn't take: none.
        c = phone_ask_thread(json!({}), json!({}));
        c.grants.as_mut().unwrap()[0].id = "g1".into();
        assert_eq!(approval_of(&c).phone_ask, None);
        // Only a request that waits for its owner's approve (`awaits_approve`): any other status isn't asked, nor one
        // signed in with no tools chosen yet.
        for status in [
            "approved",
            "listed",
            "needs_reconnect",
            "signed_in",
            "connected",
            "revoked",
            "cancelled",
        ] {
            c = phone_ask_thread(json!({}), json!({}));
            c.grants.as_mut().unwrap()[0].status = status.into();
            assert_eq!(approval_of(&c).phone_ask, None, "{status}");
        }
        // planque's hosted browser is asked; the owner's own Chrome, whose approve carries the
        // phone's signature over its sites, never is, nor a browser that doesn't read.
        let with_browser = |browser: Value| {
            json!({"request": {"server": "https://mail.example", "agent": "a1",
                               "tools": [{"tool": "fetch"}], "browser": browser}})
        };
        for (browser, asked) in [
            (json!(null), true),
            (json!({"sites": ["shop.example"]}), true),
            (json!({"driver": null}), true),
            (
                json!({"driver": "extension", "chrome": "chr_1", "sites": ["shop.example"]}),
                false,
            ),
            (json!({"driver": "chrome"}), false),
            (json!({"driver": 7}), false),
            (json!("extension"), false),
            (json!([]), false),
        ] {
            let c = phone_ask_thread(with_browser(browser.clone()), json!({}));
            assert_eq!(approval_of(&c).phone_ask.is_some(), asked, "{browser}");
        }
        let c = phone_ask_thread(with_browser(json!({"driver": "extension"})), json!({}));
        assert_eq!(
            c.grants.as_ref().unwrap()[0].request.browser,
            crate::connections::Browser::OwnChrome
        );
    }

    /// KIFF's preview of Setup's read Card for g1's re-ask: the balance read KIFF doesn't know, on
    /// a read floor above its class, and a lookup whose class is already a read.
    const SETUP_READS_PREVIEW: &str = r#"{"id":"setup-reads-g1","subject":"setup","grants":[
        {"action":"stripe_get_balance","title":"Read the balance","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},
        {"action":"stripe_lookup","title":"Look up a payment","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"}],
        "lines":["Setup may read Stripe: up to 50 reads a day"]}"#;

    #[test]
    fn a_reask_is_never_approved_here_even_with_the_key_the_connection_done_and_the_card_next() {
        let ask =
            json!({"setup_reads_ask": {"tools": ["stripe_get_balance"], "digest": "sha256:ask1"}});
        let card = json!({
            "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
            "component": {"type": "approval", "id": "card", "grant": "g1", "waits": "owner",
                          "connection": {"done": true, "words": "Gmail is connected."},
                          "signs": {"card": true, "words": "Then its Card."}},
            "key": "sess1#card"
        });
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [card]})), now());
        c.grants = Some(vec![grant("connected", ask)]);
        c.key_approves = true;
        let preview =
            crate::drafts::setup_reads_card(SETUP_READS_PREVIEW.as_bytes(), "g1").unwrap();
        c.setup_reads_cards
            .insert("g1".into(), ("sha256:ask1".into(), preview));
        let a = approval_of(&c);
        assert!(a.setup_reads.is_some(), "the re-ask's kinds are drawn");
        assert!(
            a.approve.is_none(),
            "no Approve for a re-ask on this computer"
        );
        assert_eq!(
            a.gate.as_ref().map(|g| g.line.as_str()),
            Some("This request can't be approved here. You can decline it."),
            "a re-ask's own line in Approve's place, never \"approve on another device\""
        );
        let g = a.gate.as_ref().unwrap();
        assert!(g.note.is_none() && g.open_settings.is_none() && g.check_again.is_none());
        assert!(a.decline.is_some(), "declining it stays here");
    }

    #[test]
    fn a_reasks_line_is_in_every_app_language() {
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            let line = w.line(REASK_CANT_APPROVE_HERE).unwrap();
            assert!(!line.trim().is_empty(), "{lang}");
            assert_ne!(
                line,
                w.line("approval.device_can_not_approve_approve").unwrap(),
                "{lang}"
            );
        }
    }

    #[test]
    fn a_card_approving_a_tafs_card_on_a_grant_with_a_reask_is_not_the_reask() {
        let ask = json!({"setup_reads_ask": {"tools": ["stripe_get_balance", "stripe_lookup"], "digest": "sha256:ask1"}});
        let card = json!({
            "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
            "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_refunds",
                          "service": "gmail", "text": "Coach's own words.", "waits": "owner"},
            "key": "sess1#card"
        });
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [card]})), now());
        c.grants = Some(vec![grant("connected", ask)]);
        // As on the phones: only a card naming no taf's Card is the re-ask, so none is read here...
        assert!(c.setup_reads_to_read().is_empty());
        // ...and a preview already read for the grant isn't drawn on this card.
        let preview =
            crate::drafts::setup_reads_card(SETUP_READS_PREVIEW.as_bytes(), "g1").unwrap();
        c.setup_reads_cards
            .insert("g1".into(), ("sha256:ask1".into(), preview));
        assert_eq!(approval_of(&c).setup_reads, None);
        // The re-ask's own card (no draft) on the same grant is read.
        let mut reask = grant_thread(None);
        reask.grants = c.grants.clone();
        assert_eq!(reask.setup_reads_to_read().len(), 1);
    }

    #[test]
    fn a_reask_of_setups_reads_draws_its_card_by_kind_and_says_only_reads_on_the_phone() {
        let ask = json!({"setup_reads_ask": {"tools": ["stripe_get_balance", "stripe_lookup"], "digest": "sha256:ask1"}});
        let mut c = grant_thread(None);
        c.grants = Some(vec![grant("connected", ask.clone())]);
        // KIFF hasn't answered: nothing by kind yet, and the card still waits.
        let a = approval_of(&c);
        assert_eq!(a.setup_reads, None);
        assert_eq!(a.eyebrow_tone, Tone::Amber);
        // A preview read for another re-ask is never drawn.
        let card = crate::drafts::setup_reads_card(SETUP_READS_PREVIEW.as_bytes(), "g1").unwrap();
        c.setup_reads_cards
            .insert("g1".into(), ("sha256:old".into(), card.clone()));
        assert_eq!(approval_of(&c).setup_reads, None);
        // For this re-ask: by kind, with no "It only reads" here.
        c.setup_reads_cards
            .insert("g1".into(), ("sha256:ask1".into(), card));
        let k = approval_of(&c).setup_reads.expect("the re-ask's kinds");
        let row = |a: &str| {
            k.groups
                .iter()
                .flat_map(|g| &g.rows)
                .find(|r| r.action == a)
                .unwrap()
                .clone()
        };
        let balance = row("stripe_get_balance");
        assert_eq!(
            balance.say_reads, None,
            "no pick is signed on this computer"
        );
        assert!(!balance.picked);
        // No phone people have approves a re-ask yet, so the card never sends them to one.
        assert_eq!(
            balance.why.as_deref(),
            Some("KIFF doesn't know what this tool does, so it asks you each time.")
        );
        // The lookup's class is a read: no pick on any device, so it just asks each time.
        assert_eq!(
            row("stripe_lookup").why.as_deref(),
            Some("KIFF doesn't know what this tool does, so it asks you each time.")
        );
        // Answered, or with no re-ask on the grant: no kinds.
        c.grants = Some(vec![grant("connected", json!({}))]);
        assert_eq!(approval_of(&c).setup_reads, None);
        let mut answered = grant_thread(Some("approved"));
        answered.grants = Some(vec![grant("connected", ask)]);
        answered.setup_reads_cards = c.setup_reads_cards.clone();
        assert_eq!(approval_of(&answered).setup_reads, None);
    }

    #[test]
    fn a_reasks_preview_that_isnt_read_says_why_with_try_again() {
        let ask =
            json!({"setup_reads_ask": {"tools": ["stripe_get_balance"], "digest": "sha256:ask1"}});
        let mut c = grant_thread(None);
        c.grants = Some(vec![grant("connected", ask.clone())]);
        assert_eq!(c.setup_reads_to_read().len(), 1);
        // Not read yet: no reason on the card.
        assert_eq!(approval_of(&c).setup_reads_not_read, None);
        // KIFF wouldn't give it: its reason on the card, as a draft read's, with Try again.
        c.setup_reads_not_read("g1", "sha256:ask1", "Not found.".into());
        let a = approval_of(&c);
        assert_eq!(a.setup_reads, None);
        assert_eq!(
            a.setup_reads_not_read,
            Some(SetupReadsNotRead {
                grant: "g1".into(),
                why: "KIFF's draft of this Card couldn't be read. Not found.".into(),
                try_again: "Try again".into(),
            })
        );
        assert_eq!(a.eyebrow_tone, Tone::Amber, "the card still waits");
        // It isn't read again on its own: only Try again reads it.
        assert!(c.setup_reads_to_read().is_empty());
        c.read_setup_reads_again("g1");
        assert_eq!(approval_of(&c).setup_reads_not_read, None);
        assert_eq!(c.setup_reads_to_read().len(), 1);
        // A reason kept for another re-ask is never said, and this re-ask is read.
        c.setup_reads_not_read("g1", "sha256:old", "Offline.".into());
        assert_eq!(approval_of(&c).setup_reads_not_read, None);
        assert_eq!(c.setup_reads_to_read().len(), 1);
        // Read at last: the kinds, and the reason gone.
        c.setup_reads_not_read("g1", "sha256:ask1", "Offline.".into());
        let card = crate::drafts::setup_reads_card(SETUP_READS_PREVIEW.as_bytes(), "g1").unwrap();
        c.took_setup_reads("g1", "sha256:ask1", card);
        let a = approval_of(&c);
        assert!(a.setup_reads.is_some());
        assert_eq!(a.setup_reads_not_read, None);
        // A failure with no words of its own (the read's thread failed) still says why, never a bare sentence.
        c.setup_reads_not_read("g1", "sha256:ask1", "  ".into());
        c.setup_reads_cards.clear();
        let n = approval_of(&c).setup_reads_not_read.expect("a reason");
        let ours = WordBook::load(&WordBook::default_root(), "en")
            .unwrap()
            .line("error.ours")
            .unwrap();
        assert_eq!(
            n.why,
            format!("KIFF's draft of this Card couldn't be read. {ours}")
        );
        // Answered: no reason, whatever is kept.
        let mut answered = grant_thread(Some("approved"));
        answered.grants = Some(vec![grant("connected", ask)]);
        answered.setup_reads_not_read("g1", "sha256:ask1", "Not found.".into());
        assert_eq!(approval_of(&answered).setup_reads_not_read, None);
    }

    #[test]
    fn a_card_approving_a_tafs_card_never_says_the_reasks_reason() {
        let ask =
            json!({"setup_reads_ask": {"tools": ["stripe_get_balance"], "digest": "sha256:ask1"}});
        let card = json!({
            "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
            "component": {"type": "approval", "id": "card", "grant": "g1", "draft": "drf_refunds",
                          "service": "gmail", "text": "Coach's own words.", "waits": "owner"},
            "key": "sess1#card"
        });
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [card]})), now());
        c.grants = Some(vec![grant("connected", ask)]);
        c.setup_reads_not_read("g1", "sha256:ask1", "Not found.".into());
        assert_eq!(approval_of(&c).setup_reads_not_read, None);
    }

    /// A Shopify order desk, connected, whose Setup is asked again for four reads: the order list
    /// KIFF knows is a read, a stock level KIFF doesn't know on a read floor under a write class,
    /// a customer search whose class is already a read, and a fraud check KIFF doesn't know on a
    /// write floor. From the grant as planque gives it to the lines drawn: one preview read with
    /// every tool, and only the stock level says the person can say it only reads on the phone.
    #[test]
    fn a_shopify_order_desks_reask_names_the_phone_only_where_the_pick_is_offered() {
        let tools = [
            "shopify_list_orders",
            "shopify_get_inventory_level",
            "shopify_search_customers",
            "shopify_order_risk",
        ];
        let ask = json!({"vendor": "Shopify", "setup_reads_ask": {"tools": tools, "digest": "sha256:shop-ask"}});
        let g = grant("connected", ask);
        let asked = g.setup_reads_ask.clone().expect("the re-ask");
        assert_eq!(asked.digest, "sha256:shop-ask");
        let preview = crate::drafts::setup_reads_preview("g1", &asked.tools).unwrap();
        assert_eq!(preview.method(), "GET");
        assert_eq!(
            preview.path(),
            "/v1/me/setup-reads/preview?grant=g1&tool=shopify_list_orders&tool=shopify_get_inventory_level&tool=shopify_search_customers&tool=shopify_order_risk"
        );
        let answer = r#"{"cards":[{"id":"setup-reads-g2","grants":[]},{"id":"setup-reads-g1","subject":"setup","grants":[
            {"action":"shopify_list_orders","title":"List orders","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind":"read","kind_known":true,"gate":"none"},
            {"action":"shopify_get_inventory_level","title":"Read a stock level","tool_class":"write","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},
            {"action":"shopify_search_customers","title":"Search customers","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},
            {"action":"shopify_order_risk","title":"Check an order's fraud risk","tool_class":"write","kind_choices":["write","irreversible","delete"],"kind_floor":"write","kind_unknown":true,"gate":"asks"}],
            "lines":["Setup may read Shopify: up to 50 reads a day"]}]}"#;
        let card = crate::drafts::setup_reads_card(answer.as_bytes(), "g1").expect("g1's Card");
        let mut c = grant_thread(None);
        c.grants = Some(vec![g]);
        c.setup_reads_cards
            .insert("g1".into(), ("sha256:shop-ask".into(), card));
        let k = approval_of(&c).setup_reads.expect("the re-ask's kinds");
        let rows: Vec<_> = k.groups.iter().flat_map(|g| &g.rows).collect();
        assert_eq!(rows.len(), 4);
        let row = |a: &str| *rows.iter().find(|r| r.action == a).unwrap();
        assert!(
            rows.iter().all(|r| r.say_reads.is_none() && !r.picked),
            "no pick on this computer"
        );
        assert_eq!(
            row("shopify_list_orders").sureness,
            crate::tool_kinds::Sureness::Known
        );
        let plain = "KIFF doesn't know what this tool does, so it asks you each time.";
        assert_eq!(
            row("shopify_get_inventory_level").why.as_deref(),
            Some(plain)
        );
        assert_eq!(row("shopify_search_customers").why.as_deref(), Some(plain));
        assert_eq!(row("shopify_order_risk").why.as_deref(), Some(plain));
        // No row sends the person to a phone: none they have approves a re-ask yet.
        assert_eq!(
            rows.iter()
                .filter(|r| r.why.as_deref().is_some_and(|w| w.contains("iPad")))
                .count(),
            0
        );
    }

    /// Attack: a change's card for a taf made elsewhere stands with no name and no button till the app is opened again; or a taf that was
    /// removed is looked for at every draw.
    #[test]
    fn a_card_for_a_taf_not_on_the_list_reads_the_list_once() {
        let dial = |taf: &str| {
            json!({"at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6, "key": format!("sess1#{taf}"),
                "component": {"type": "knob", "id": format!("k-{taf}"), "title": "Its dial", "taf_id": taf, "version": 2}})
        };
        let listed = |keys: &[&str]| -> Vec<Listed> {
            keys.iter()
                .map(|k| Listed {
                    approved: true,
                    cloud: None,
                    uses: false,
                    agent: format!("a-{k}"),
                    key: k.to_string(),
                    name: k.to_string(),
                })
                .collect()
        };
        let mut c = crate::coach_send::Conversation::default();
        c.took(
            read(&json!({"messages": [], "components": [dial("one")]})),
            now(),
        );
        assert!(!c.list_to_read(&listed(&["one", "two"])), "it's known");
        assert!(c.list_to_read(&listed(&["two"])));
        assert!(!c.list_to_read(&listed(&["two"])), "once");
        // Another one is looked for in its turn.
        c.took(
            read(&json!({"messages": [], "components": [dial("one"), dial("three")]})),
            now(),
        );
        assert!(c.list_to_read(&listed(&["two"])));
        assert!(!c.list_to_read(&listed(&["two"])));
        assert!(!c.list_to_read(&listed(&["one", "three"])));
    }

    #[test]
    fn a_dial_card_shows_its_draft_ring_by_ring() {
        let card = json!({
            "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
            "component": {"type": "knob", "id": "k1", "title": "Refunds' dial",
                          "taf_id": "taf-1", "version": 8},
            "key": "sess1#k1"
        });
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": [card]})), now());
        let listed = [Listed {
            approved: true,
            cloud: None,
            uses: false,
            agent: "a1".into(),
            key: "taf-1".into(),
            name: "Refunds".into(),
        }];
        let knob_of = |c: &crate::coach_send::Conversation| {
            conversation_lines(&book(), c, &listed, Mode::Kiff, now())
                .unwrap()
                .lines
                .into_iter()
                .find_map(|l| match l {
                    Line::Card {
                        card: Card::Knob(k),
                        ..
                    } => Some(k),
                    _ => None,
                })
                .unwrap()
        };
        // Not read: reading, and its taf's dial is asked for.
        assert_eq!(c.knobs_to_read(), ["taf-1"]);
        let k = knob_of(&c);
        assert_eq!(k.eyebrow.as_deref(), Some("Refunds will work like this"));
        assert_eq!(k.body, KnobBody::Reading);
        // It couldn't be read: that's said, with a way to try again, and it's still one to read.
        c.knob_unread("taf-1", "You're offline.".into());
        let KnobBody::Unread(u) = knob_of(&c).body else {
            panic!("a spinner for good")
        };
        assert!(u.line.ends_with("You're offline.") && !u.again.is_empty());
        assert_eq!(u.taf, "taf-1");
        assert_eq!(c.knobs_to_read(), ["taf-1"]);
        let mut dial: serde_json::Value = serde_json::from_slice(
            &std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tafs-app/fixtures/taf-knob-dial.json"
            ))
            .unwrap(),
        )
        .unwrap();
        // Its draft: the rings in tafs cloud's words, Change and the gate where Confirm goes.
        dial["draft"] =
            json!({"version": 8, "wakes": ["Every morning"], "what": [], "results": ["To Slack"]});
        let knob = crate::knob::read(&serde_json::to_vec(&dial).unwrap()).unwrap();
        // A dial from before this card says nothing of it: neither that it was replaced, nor that it's on.
        let mut before = knob.clone();
        before.version = Some(7);
        before.draft = None;
        let mut old = crate::coach_send::Conversation::default();
        old.thread = c.thread.clone();
        old.took_knob("taf-1", before);
        assert_eq!(knob_of(&old).body, KnobBody::Reading);
        old.knob_unread("taf-1", "Try later.".into());
        assert!(matches!(knob_of(&old).body, KnobBody::Unread(_)));
        c.took_knob("taf-1", knob.clone());
        assert!(c.knob_errors.is_empty(), "a read takes the fault away");
        assert!(c.knobs_to_read().is_empty());
        let k = knob_of(&c);
        assert_eq!(
            k.body,
            KnobBody::Draft {
                groups: vec![(
                    None,
                    vec![
                        ("When".into(), vec!["Every morning".into()]),
                        ("Where".into(), vec!["To Slack".into()])
                    ]
                )],
                words: vec![],
            }
        );
        assert_eq!(k.change.as_deref(), Some("Change"));
        // Its versions aren't read yet, so no Decline is offered; they're asked for once, and again when something new comes.
        assert_eq!(k.decline, None);
        assert_eq!(c.versions_to_read(&listed), ["taf-1"]);
        let versions = |declined: &str| {
            crate::versions::read_versions(
                format!(
                    r#"{{"versions":[{{"n":7,"created":"2026-12-01T09:00:00Z","live":true}},{{"n":8,"created":"2026-12-02T09:00:00Z","live":false{declined}}}]}}"#
                )
                .as_bytes(),
            )
        };
        let stood = c.as_it_stands();
        c.took_versions("taf-1", None, stood.clone());
        assert_eq!(
            c.versions_to_read(&listed),
            ["taf-1"],
            "unread is asked for again"
        );
        c.took_versions("taf-1", versions(""), stood.clone());
        assert!(c.versions_to_read(&listed).is_empty());
        let no = knob_of(&c).decline.unwrap();
        assert_eq!(
            (no.taf.as_str(), no.version, no.words.as_str()),
            ("taf-1", 8, "Decline")
        );
        // Said no to, here or on the phone: tafs cloud's word, never "A newer card replaced this one.", and nothing to press.
        c.took_versions(
            "taf-1",
            versions(r#","declined":true,"declined_words":"Declined""#),
            stood.clone(),
        );
        let turned_down = knob_of(&c);
        assert_eq!(turned_down.body, KnobBody::Declined("Declined".into()));
        assert_eq!(
            (turned_down.yes, turned_down.decline, turned_down.change),
            (None, None, None)
        );
        c.took_versions("taf-1", versions(""), stood);
        let again = c.thread.components[0].clone();
        c.thread.components.push(again);
        assert_eq!(
            c.versions_to_read(&listed),
            ["taf-1"],
            "something came into the chat"
        );
        c.thread.components.pop();
        // Home read again, for whatever moved: read once more, and what's known stands till then.
        assert!(c.versions_to_read(&listed).is_empty());
        c.versions_moved();
        assert_eq!(c.versions_to_read(&listed), ["taf-1"]);
        assert!(knob_of(&c).decline.is_some());
        // Its yes, for the version it shows: here with the key, or asked of the phone.
        let yes = k.yes.unwrap();
        assert_eq!(
            (
                yes.taf.as_str(),
                yes.name.as_str(),
                yes.version,
                yes.words.as_str()
            ),
            ("taf-1", "Refunds", 8, "Approve")
        );
        assert!(k.gate.is_none());
        // Attack: two versions that couldn't be compared, and a yes to what nobody can read.
        dial["draft"]["unchecked"] = json!(true);
        c.took_knob(
            "taf-1",
            crate::knob::read(&serde_json::to_vec(&dial).unwrap()).unwrap(),
        );
        let k = knob_of(&c);
        assert_eq!((k.yes, k.gate, k.one_confirmation), (None, None, None));
        // Live since: said so, and nothing to confirm.
        dial["version"] = json!(8);
        c.took_knob(
            "taf-1",
            crate::knob::read(&serde_json::to_vec(&dial).unwrap()).unwrap(),
        );
        let k = knob_of(&c);
        assert_eq!(k.body, KnobBody::Live("It's on.".into()));
        assert_eq!((k.change, k.gate, k.yes), (None, None, None));
        // Another draft since: replaced.
        dial["version"] = json!(7);
        dial["draft"]["version"] = json!(9);
        c.took_knob(
            "taf-1",
            crate::knob::read(&serde_json::to_vec(&dial).unwrap()).unwrap(),
        );
        assert_eq!(
            knob_of(&c).body,
            KnobBody::Replaced("A newer card replaced this one.".into())
        );
    }

    /// Coach's app-event card: drawn from the live dial's stop it names, under the taf's own
    /// name; Not now and the gate's line while it waits, since approving an event is signed;
    /// listening once approved; replaced once another version is live; and answered, one line.
    #[test]
    fn an_app_event_card_is_drawn_from_the_live_dials_stop() {
        let card = |id: &str, trigger: &str, version: i64| {
            json!({
                "at": "2026-10-16T12:00:25.000Z", "session": "sess1", "run": "run2", "seq": 6,
                "component": {"type": "app_event", "id": id, "taf_id": "taf-1",
                              "version": version, "trigger": trigger},
                "key": format!("sess1#{id}")
            })
        };
        let mut c = crate::coach_send::Conversation::default();
        c.took(
            read(&json!({"messages": [], "components": [card("e1", "event_2", 7)]})),
            now(),
        );
        let listed = [Listed {
            approved: true,
            cloud: None,
            uses: false,
            agent: "a1".into(),
            key: "taf-1".into(),
            name: "Refunds".into(),
        }];
        let lines_of = |c: &crate::coach_send::Conversation, listed: &[Listed]| {
            conversation_lines(&book(), c, listed, Mode::Kiff, now())
                .unwrap()
                .lines
                .into_iter()
                .find_map(|l| match l {
                    Line::Card { card, .. } => match card {
                        Card::AppEvent(e) => Some(Ok(e)),
                        Card::Outcome(o) => Some(Err(o.text)),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        // Not read: reading, and its taf's dial is asked for.
        assert_eq!(c.knobs_to_read(), ["taf-1"]);
        assert_eq!(lines_of(&c, &listed).unwrap().body, AppEventBody::Reading);
        let mut dial: Value = serde_json::from_slice(
            &std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../tafs-app/fixtures/taf-knob-dial.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let stop = dial["wakes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|i| i["id"] == "event_2")
            .unwrap();
        stop["ok"] = json!("approve");
        stop["approval"] =
            json!({"state": "needed", "grant": "g_1", "event": "NEW_TICKET", "config": {}});
        let took = |c: &mut crate::coach_send::Conversation, dial: &Value| {
            c.took_knob(
                "taf-1",
                crate::knob::read(&serde_json::to_vec(dial).unwrap()).unwrap(),
            )
        };
        took(&mut c, &dial);
        assert!(c.knobs_to_read().is_empty());
        // Waiting: the stop's label, the taf by its own name, the stop's words, Not now and the
        // gate's line where Approve event would be.
        let e = lines_of(&c, &listed).unwrap();
        assert_eq!(e.eyebrow.as_deref(), Some("Service 2"));
        assert_eq!(e.taf.as_deref(), Some("Refunds"));
        assert_eq!(e.words.as_deref(), Some("An event from Service 2"));
        match e.body {
            AppEventBody::Asks { gate, not_now } => {
                assert!(gate.is_some(), "approving an event is the device's");
                assert_eq!(
                    (not_now.kind, not_now.id.as_str(), not_now.answer),
                    (Kind::AppEvent, "e1", APP_EVENT_DECLINED)
                );
                // Not now is a plain answer; approving is never built here.
                assert_eq!(
                    crate::coach_send::answer_value(Kind::AppEvent, "declined"),
                    Some(crate::coach_send::AnswerValue::Text("declined".into()))
                );
                assert_eq!(
                    crate::coach_send::answer_value(Kind::AppEvent, "approved"),
                    None
                );
            }
            other => panic!("{other:?}"),
        }
        // Home's list read, and the taf not on it: never drawn under another's name.
        let other = [Listed {
            approved: true,
            cloud: None,
            uses: false,
            agent: "a2".into(),
            key: "taf-2".into(),
            name: "Billing".into(),
        }];
        assert_eq!(
            lines_of(&c, &other).unwrap().body,
            AppEventBody::Replaced("A newer card replaced this one.".into())
        );
        // Not read yet: reading, not replaced.
        assert_eq!(lines_of(&c, &[]).unwrap().body, AppEventBody::Reading);
        // Approved since, on another device: tafs cloud's own word for it, or nothing.
        let mut approved = dial.clone();
        approved["wakes"][1]["approval"]["state"] = json!("active");
        approved["wakes"][1]["state"] = json!("Listening since 10:02");
        took(&mut c, &approved);
        assert_eq!(
            lines_of(&c, &listed).unwrap().body,
            AppEventBody::Stated(Some("Listening since 10:02".into()))
        );
        approved["wakes"][1]["state"] = json!(" ");
        took(&mut c, &approved);
        assert_eq!(
            lines_of(&c, &listed).unwrap().body,
            AppEventBody::Stated(None)
        );
        // No approval at all: not asking, and only tafs cloud's own word for it ("On" here),
        // never called listening.
        let mut none = dial.clone();
        none["wakes"][1].as_object_mut().unwrap().remove("approval");
        took(&mut c, &none);
        assert_eq!(
            lines_of(&c, &listed).unwrap().body,
            AppEventBody::Stated(Some("On".into()))
        );
        // `needed` alone asks, whatever `ok` says.
        let mut needed = dial.clone();
        needed["wakes"][1]["ok"] = json!(null);
        took(&mut c, &needed);
        assert!(matches!(
            lines_of(&c, &listed).unwrap().body,
            AppEventBody::Asks { .. }
        ));
        // Another version live, or no such stop: replaced, and nothing to answer.
        dial["version"] = json!(8);
        took(&mut c, &dial);
        assert_eq!(
            lines_of(&c, &listed).unwrap().body,
            AppEventBody::Replaced("A newer card replaced this one.".into())
        );
        let mut gone = crate::coach_send::Conversation::default();
        gone.took(
            read(&json!({"messages": [], "components": [card("e2", "event_9", 8)]})),
            now(),
        );
        took(&mut gone, &dial);
        assert_eq!(
            lines_of(&gone, &listed).unwrap().body,
            AppEventBody::Replaced("A newer card replaced this one.".into())
        );
        // Answered: one line, Approved or Declined; other words as they are.
        for (words, line) in [
            ("approved", "Approved"),
            ("Declined", "Declined"),
            ("Not now", "Declined"),
            ("Approved on the phone", "Approved on the phone"),
        ] {
            let mut answered = card("e1", "event_2", 7);
            answered["answer"] = json!({"state": "answered", "words": words});
            let mut a = crate::coach_send::Conversation::default();
            a.took(
                read(&json!({"messages": [], "components": [answered]})),
                now(),
            );
            assert_eq!(lines_of(&a, &listed), Err(line.to_string()), "{words}");
        }
    }

    fn confirm_of(cards: Value) -> (Vec<(String, String)>, Option<String>) {
        let mut c = crate::coach_send::Conversation::default();
        c.took(read(&json!({"messages": [], "components": cards})), now());
        let l = conversation_lines(&book(), &c, &[], Mode::Kiff, now()).unwrap();
        l.lines
            .into_iter()
            .find_map(|l| match l {
                Line::Card {
                    card:
                        Card::Confirm {
                            options, unseen, ..
                        },
                    ..
                } => Some((options, unseen)),
                _ => None,
            })
            .unwrap()
    }

    /// Nothing agreed to unseen: a confirm whose rules aren't drawn above it has no Agree, says
    /// why, and keeps Change them; under its rules, Agree is there.
    #[test]
    fn a_confirm_offers_agree_only_under_its_rules() {
        let confirm = json!({"at": "2026-10-16T12:00:30.000Z", "session": "sess1", "run": "run2",
            "component": {"type": "confirm", "id": "rules", "text": "Use these rules?", "agrees": "rules_list", "agreeable": true,
                          "options": [{"label": "Agree", "value": "agree"}, {"label": "Change them", "value": "change"}]}});
        let notice = |text: &str| {
            json!({"at": "2026-10-16T12:00:20.000Z", "session": "sess1", "run": "run2",
            "component": {"type": "notice", "id": "rules_list", "text": text, "rules": [{"tool": "a"}, {"tool": "b"}]}})
        };

        // No notice of its own above it.
        let (options, unseen) = confirm_of(json!([confirm.clone()]));
        assert_eq!(options, [("Change them".to_string(), "change".to_string())]);
        assert_eq!(
            unseen.as_deref(),
            Some(book().line("coach.rules_not_shown").unwrap().as_str())
        );

        let (options, unseen) = confirm_of(json!([
            notice("Read messages\nRead folders"),
            confirm.clone()
        ]));
        assert_eq!(
            options.iter().map(|o| o.1.as_str()).collect::<Vec<_>>(),
            ["agree", "change"]
        );
        assert_eq!(unseen, None);

        // Its rules drawn, but tafs cloud doesn't say it's agreeable: no Agree.
        let mut unsaid = confirm;
        unsaid["component"]["agreeable"] = json!(false);
        let (options, unseen) = confirm_of(json!([notice("Read messages\nRead folders"), unsaid]));
        assert_eq!(options, [("Change them".to_string(), "change".to_string())]);
        assert!(unseen.is_some());
    }

    /// A Card that buys, its terms listed beside its line. Attack: an app cuts the line at the dot an address holds; a figure
    /// stands under Details; terms that say less than the line that's signed are drawn in its place.
    #[test]
    fn a_buying_lines_terms_are_drawn_one_by_one_and_only_as_the_line_says_them() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let (buys, fills, week, to) = (
            "Buys by itself up to €30.00 each",
            "to buy, it fills in and clicks on the shop's pages by itself",
            "at most €100.00 in any 7 days",
            "delivers only to Test Buyer · 2nd floor, 1 Rue de Test, 75001 Paris, FR",
        );
        let line = [buys, fills, week, to].join(" · ");
        let term = |words: &str, folded: Option<serde_json::Value>, kind: Option<&str>| {
            let mut t = serde_json::json!({"kind": kind.unwrap_or(if words == fills { "fills_in" } else { "buys" }), "words": words});
            if let Some(f) = folded {
                t["folded"] = f;
            }
            t
        };
        let drawn = |terms: Option<serde_json::Value>| {
            let mut l =
                serde_json::json!({"group": "goes_ahead", "category": "money", "words": line});
            if let Some(t) = terms {
                l["terms"] = t;
            }
            let lines = crate::drafts::may_do_lines(Some(&serde_json::json!([l])));
            may_do_shown(&w, &lines).unwrap().unwrap()
        };
        let parts = |m: &MayDoShown| m.groups[0].lines[0].parts.clone();
        let details = |m: &MayDoShown| m.details.clone().map(|(_, d)| d).unwrap_or_default();
        let yes = Some(serde_json::json!(true));
        let money = w.line("card.category.money").unwrap();

        let m = drawn(Some(serde_json::json!([
            term(buys, None, None),
            term(fills, yes.clone(), None),
            term(week, None, None),
            term(to, None, None)
        ])));
        assert_eq!(parts(&m), [buys, week, to]);
        assert_eq!(details(&m), [fills.to_string(), money.clone()]);
        assert_eq!(m.groups[0].lines[0].words, line);

        // One left out, changed, out of order, or that doesn't read; no list: the line whole, and nothing of it folded.
        for terms in [
            None,
            Some(serde_json::json!([])),
            Some(serde_json::json!("no")),
            Some(serde_json::json!([
                term(buys, None, None),
                term(fills, yes.clone(), None),
                term(to, None, None)
            ])),
            Some(serde_json::json!([
                term(buys, None, None),
                term(fills, yes.clone(), None),
                term("at most €900.00 in any 7 days", None, None),
                term(to, None, None)
            ])),
            Some(serde_json::json!([
                term(fills, yes.clone(), None),
                term(buys, None, None),
                term(week, None, None),
                term(to, None, None)
            ])),
            Some(serde_json::json!([
                term(buys, None, None),
                term(fills, yes.clone(), None),
                7,
                term(to, None, None)
            ])),
        ] {
            let m = drawn(terms);
            assert_eq!(parts(&m), vec![line.clone()]);
            assert_eq!(details(&m), vec![money.clone()]);
        }
        // Whatever is marked, only how it buys folds: every other kind, and one this app doesn't know, stays in sight.
        for kind in [
            "buys",
            "ways",
            "limit",
            "asks",
            "refused",
            "shops",
            "delivers",
            "order_for",
            "new_kind",
        ] {
            let m = drawn(Some(serde_json::json!([
                term(buys, yes.clone(), Some(kind)),
                term(fills, yes.clone(), None),
                term(week, yes.clone(), Some(kind)),
                term(to, yes.clone(), Some(kind))
            ])));
            assert_eq!(parts(&m), [buys, week, to]);
            assert_eq!(details(&m), [fills.to_string(), money.clone()]);
        }
        // Only KIFF's own true folds a term.
        let m = drawn(Some(serde_json::json!([
            term(buys, None, None),
            term(fills, Some(serde_json::json!("true")), None),
            term(week, None, None),
            term(to, None, None)
        ])));
        assert_eq!(parts(&m), [buys, fills, week, to]);
        // The app draws each part, never the line again.
        let app = include_str!("../../tafs-app/src/coach.rs");
        assert!(app.contains("for part in &line.parts {\n                row.append(&text(part, 14, 400, &[\"tafs-ink\"]));"));
    }

    /// Attack: Coach's card opening a chat the person may not use, or reading a taf the account
    /// doesn't hold as Coach's promise. Each of the four ends has its own face.
    #[test]
    fn coachs_card_opens_a_tafs_chat_only_for_a_taf_the_person_may_use() {
        let w = book();
        let taf = |cloud: &str, uses: bool| Listed {
            agent: format!("agent-{cloud}"),
            key: format!("key-{cloud}"),
            name: format!("Invoices {cloud}"),
            approved: true,
            cloud: Some(cloud.into()),
            uses,
        };
        let listed = [taf("t1", true), taf("t2", false)];
        let open = w.line("record.open_taf_chat").unwrap();
        let gone = w.line("taf.gone").unwrap();

        let yes = ask_taf(&w, Some("t1"), Some("Send the invoice"), &listed)
            .unwrap()
            .unwrap();
        assert_eq!(yes.name.as_deref(), Some("Invoices t1"));
        assert_eq!(yes.text, "Send the invoice");
        assert_eq!(
            yes.open,
            Some(OpenTaf {
                words: open,
                cloud: "t1".into(),
                key: "key-t1".into()
            })
        );
        assert_eq!(yes.gone, None);

        let no_use = ask_taf(&w, Some("t2"), Some("Send it"), &listed)
            .unwrap()
            .unwrap();
        assert_eq!(no_use.name.as_deref(), Some("Invoices t2"));
        assert_eq!(
            (no_use.open, no_use.gone),
            (None, None),
            "named, nothing to press"
        );

        for missing in [Some("t9"), Some("  "), None] {
            let none = ask_taf(&w, missing, Some("Send it"), &listed)
                .unwrap()
                .unwrap();
            assert_eq!((none.name, none.open), (None, None));
            assert_eq!(none.gone.as_deref(), Some(gone.as_str()), "{missing:?}");
        }
        // A taf the list holds with no cloud id can't be opened, even where it may be used.
        let mut bare = taf("t3", true);
        bare.cloud = None;
        assert_eq!(
            ask_taf(&w, Some("t3"), Some("Send it"), &[bare])
                .unwrap()
                .unwrap()
                .open,
            None
        );
        // No words, no card.
        assert_eq!(ask_taf(&w, Some("t1"), Some("  "), &listed).unwrap(), None);
        assert_eq!(ask_taf(&w, Some("t1"), None, &listed).unwrap(), None);
    }

    /// `ask_taf` is a kind this app draws: never "answer it on another device".
    #[test]
    fn ask_taf_is_a_kind_this_app_knows() {
        assert_eq!(
            crate::coach::Kind::read("ask_taf"),
            crate::coach::Kind::AskTaf
        );
        assert_eq!(crate::coach::Kind::AskTaf.raw(), "ask_taf");
    }
}
