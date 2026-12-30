//! Needs you (`NeedsYouView`) and each held call's card (`HeldCallCard`), as far as this app
//! draws them: the calls KIFF holds and the sample's.

use chrono::{DateTime, Local};

use crate::held::{remaining, HeldCall};
use crate::words::{WordBook, WordsError};

/// KIFF's web app, where a held call can be answered today (`KIFFClient.webURL`).
pub const KIFF_WEB: &str = "https://app.kiff.dev";

/// `answerPage`: the held call's page in KIFF, in the app's language.
pub fn answer_page(kiff_id: &str, language: &str) -> String {
    let mut url = url::Url::parse(KIFF_WEB).expect("KIFF's web app");
    url.path_segments_mut()
        .expect("a base")
        .push("needs-you")
        .push(kiff_id);
    url.query_pairs_mut().append_pair("lang", language);
    url.to_string()
}

/// Whether this person may answer held calls, by their account's rights (`mayAnswerHolds`). One that couldn't be read says
/// neither: nothing is offered that KIFF may refuse, and nobody is told that it's someone else's to answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MayAnswer {
    Yes,
    No,
    /// Why the account couldn't be read.
    Unread(String),
}

/// Whether somebody may do `right`: what the account lists, and no while it couldn't be read. Not read yet, and the sample, are as
/// before. What stops a taf (Halt, ending a connection) doesn't ask here: a failed read never takes the brake away.
pub fn may(account: Option<&crate::account::Account>, unread: Option<&str>, right: &str) -> bool {
    match account {
        Some(a) => a.allows(right),
        None => unread.is_none(),
    }
}

impl MayAnswer {
    /// By the account as read, else by why it wasn't. With neither (the sample, before anything is read), they may.
    pub fn of(account: Option<&crate::account::Account>, unread: Option<&str>) -> MayAnswer {
        match (account, unread) {
            (Some(a), _) if a.allows("holds.answer") => MayAnswer::Yes,
            (Some(_), _) => MayAnswer::No,
            (None, Some(why)) => MayAnswer::Unread(why.to_string()),
            (None, None) => MayAnswer::Yes,
        }
    }

    pub fn yes(&self) -> bool {
        *self == MayAnswer::Yes
    }
}

/// What a card offers under its face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answers {
    /// It lapsed: "Expired. Nobody answered in time…".
    Expired(String),
    /// Someone else on the account answers it (`mayAnswerHolds` false), or the account couldn't be read, and why.
    SomeoneAnswers { nothing_sent: String, line: String },
    /// A call from KIFF, while this computer doesn't sign answers: answer it in KIFF.
    InKiff {
        nothing_sent: String,
        line: String,
        button: String,
        page: String,
    },
    /// The sample's, answered here: Approve once (when it can be), its next steps, Refuse.
    Here {
        nothing_sent: String,
        approve: Option<String>,
        over_total: Option<String>,
        next_steps: Vec<String>,
        refuse: String,
    },
}

impl CardLines {
    /// What tells one drawing of it from another: all it says but the time left, which its card counts down by itself.
    pub fn drawn(&self) -> CardLines {
        CardLines {
            remaining: String::new(),
            sentence: String::new(),
            ..self.clone()
        }
    }
}

/// One card's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLines {
    pub id: String,
    /// The taf's name, else "A taf".
    pub holder: String,
    /// Its avatar, when the taf is listed: its initial and colour.
    pub avatar: Option<(String, i64)>,
    /// "9:37 left", or "expired", counted down to `expires_at`.
    pub remaining: String,
    /// When it was held: where its card goes in its taf's chat (`heldAt`).
    pub held_at: DateTime<Local>,
    pub expires_at: DateTime<Local>,
    /// The amount: KIFF's own text for a money call it read (`moves`), else the figure as before.
    pub amount: Option<String>,
    /// "KIFF couldn't read the amount." in the amount's place, for a money call KIFF couldn't
    /// read in a currency (`moves.read` false): no figure is drawn then.
    pub amount_unread: Option<String>,
    pub summary: String,
    pub context: String,
    /// Why it's held as the card draws it, KIFF's line breaks kept.
    pub reason: String,
    /// Why it's held on one line, as the taf's dial and a screen reader say it.
    pub reason_line: String,
    /// "The taf says", with its lines, when it said anything.
    pub taf_says: Option<(String, Vec<String>)>,
    /// "Details", with its lines.
    pub details: Option<(String, Vec<String>)>,
    pub answers: Answers,
    /// What a screen reader says for the card's face (`sentence`).
    pub sentence: String,
    /// It may be approved once (`approvableOnce`): the taf's dial shows it on its face.
    pub approvable_once: bool,
    /// The hold's `accounting_version`: what a signed answer names (`kiff.answer.v1`).
    pub accounting_version: Option<i64>,
    /// Extra room may be given (`NeedsYouView`'s over-total branch): a call over a total kept
    /// across calls, for someone who may answer and manages Cards (`canManageCards`).
    pub extra_room: bool,
    /// A fill in the person's Chrome: only the phone answers it, with its release, so this
    /// computer's key offers neither Approve once nor Extra room, and says so.
    pub needs_release: bool,
    /// Coach's install of a version (`HeldCall.install`): approving it is installing it, so this
    /// computer offers neither Approve once nor Extra room, and says to install it from its card.
    pub install: bool,
    /// KIFF's decision id (`kiffID`): a streamed answer names the call it held by it.
    pub kiff_id: Option<String>,
    /// Its taf's key (`HeldCall.taf`): where the run that paused on it goes on once it's
    /// answered here (`continueHeld`).
    pub taf: String,
    /// Its key in its taf's chat (`heldKey`): its Record line's id, so the card and what became
    /// of it are one row there.
    pub record: String,
    /// "Allow this from now on" is offered on it (`offersAllow`): KIFF says it's live, the
    /// person manages Cards, its taf is tafs cloud's, and a Card change can lift its hold.
    pub allow: bool,
    /// The KIFF agent it's held for and the action it would take: what the draft is checked
    /// against before it's signed (`allow::matches`).
    pub agent: String,
    pub action: String,
    /// Read only in part (`HeldCall.partly_read`): it says so (`needs_you.held_unreadable`) and
    /// has Refuse only, in KIFF.
    pub partly_read: bool,
    /// A held mail send as it will leave, drawn under the reason (`HeldMailView`).
    pub mail: Option<crate::held_mail::HeldMail>,
    /// A purchase (`HeldCall.purchase`): answered on the phone alone, never asked from here.
    pub purchase: bool,
    /// KIFF says the phone may be asked to approve it once (`HeldCall.askable`).
    pub askable: bool,
}

/// A held call's Approve once that this computer may ask of its phone. Only
/// [`CardLines::phone_ask`] makes one, and only for a hold [`CardLines::asks_phone`] takes, so the
/// card's button and the ask it sends can't name a purchase, a fill, an install or a hold read in
/// part, whatever draws them.
#[derive(Clone, Debug, PartialEq)]
pub struct PhoneAsk(crate::signed::Act);

impl PhoneAsk {
    /// The hold's Approve once, as the ask names it.
    pub fn act(&self) -> &crate::signed::Act {
        &self.0
    }
}

impl CardLines {
    /// Whether the card leads with money: KIFF's amount, or its line that it couldn't read one,
    /// as the iPad's `leadsWithMoney`. Without either the summary leads, drawn at an action's size
    /// (the design book's page 3), so an identifier never reads as supporting text.
    pub fn leads_with_money(&self) -> bool {
        self.amount.is_some() || self.amount_unread.is_some()
    }

    /// Whether KIFF's ask is drawn in its own amber band right above the answers (the design
    /// book's page 3): on every held call with an ask, a purchase too. The iPad leaves it off a
    /// purchase only because its purchase body draws KIFF's own lines instead; this card has no
    /// such body, so without the band nothing on a purchase would say why KIFF held it.
    pub fn asks_in_band(&self) -> bool {
        !self.reason.trim().is_empty()
    }

    /// Whether this computer, when it can't approve, sends the hold's Approve once to the phone
    /// as an ask: only when KIFF says it may (`askable`, by the rule KIFF holds the ask to, so a
    /// purchase, a sealed fill, an install, a hold past its time or one approving once can't pass
    /// is never offered), and the hold reads whole here, with KIFF's id and accounting version
    /// for the ask to name. This computer keeps no copy of KIFF's rule.
    pub fn asks_phone(&self) -> bool {
        self.askable
            && !self.partly_read
            && self.kiff_id.is_some()
            && self.accounting_version.is_some()
    }

    /// The hold's Approve once to ask of the phone: none unless [`Self::asks_phone`].
    pub fn phone_ask(&self) -> Option<PhoneAsk> {
        let call = self.kiff_id.clone().filter(|_| self.asks_phone())?;
        Some(PhoneAsk(crate::signed::Act::ApproveOnce {
            call,
            accounting_version: self.accounting_version,
        }))
    }
}

/// A Card unit request's panel (`CardUnitExceptionPanel`): tafs cloud's title, words and history;
/// "Discuss with Coach" for someone who may use Coach and manages its taf; and Dismiss, which is
/// signed like a refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardUnitLines {
    pub id: String,
    pub title: String,
    pub words: String,
    pub history: String,
    /// The Coach button's words, when it's offered (`canDiscuss`).
    pub discuss: Option<String>,
    /// What goes in Coach's box when it's tapped (`coach_text`), for the person to send.
    pub coach_text: String,
    /// The taf Coach opens on (`discussCardUnit`), by its id at tafs cloud and its name: only with
    /// `discuss`, for someone who may use Coach and manages it.
    pub coach: Option<(String, String)>,
    pub dismiss: String,
}

/// `CardUnitExceptionPanel`'s lines; `discuss` when this person may use Coach and manages the taf.
pub fn card_unit_lines(ask: &crate::waits::CardUnitException, discuss: bool) -> CardUnitLines {
    CardUnitLines {
        id: ask.id.clone(),
        title: ask.title.clone(),
        words: ask.words.clone(),
        history: ask.history.clone(),
        discuss: discuss.then(|| ask.action_title.clone()),
        coach_text: ask.coach_text.clone(),
        coach: discuss.then(|| (ask.taf.clone(), ask.name.clone())),
        dismiss: ask.dismiss_title.clone(),
    }
}

/// A taf whose reply waits for its person to send it (`HeldReplyRow`): its avatar and name, tafs cloud's line, and that it opens
/// where it's answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyLines {
    /// The taf's key, tafs cloud's id: the row opens its page.
    pub key: String,
    pub name: String,
    pub initial: String,
    pub color: i64,
    pub reply: crate::home::HeldReply,
    /// What a screen reader says it opens (`opensWhereYouAnswer`).
    pub hint: String,
}

/// A taf as those rows name it.
pub struct Named<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub initial: &'a str,
    pub color: i64,
}

/// The tafs with a reply that waits, in the tafs' order; "Nothing is waiting." only when there's none. Somebody knocking at a
/// door isn't among them: it stays on the door's light and in the taf's doors.
pub fn with_held_replies(
    mut lines: NeedsYouLines,
    w: &WordBook,
    tafs: &[Named],
    replies: &std::collections::BTreeMap<String, crate::home::HeldReply>,
) -> Result<NeedsYouLines, WordsError> {
    lines.replies = tafs
        .iter()
        .filter_map(|t| Some((t, replies.get(t.key)?)))
        .map(|(t, reply)| {
            Ok(ReplyLines {
                key: t.key.to_string(),
                name: t.name.to_string(),
                initial: t.initial.to_string(),
                color: t.color,
                reply: reply.clone(),
                hint: w.get("needs_you.opens_where_you_answer", &[("taf", t.name)])?,
            })
        })
        .collect::<Result<_, WordsError>>()?;
    if !lines.replies.is_empty() {
        lines.empty = None;
    }
    Ok(lines)
}

/// Where a reply that waits is set aside (`setAsideHeldReply`), and what's sent: nothing goes out and nothing is signed; it stays
/// in the taf's doors.
pub fn reply_path(taf: &str, run: &str) -> String {
    format!(
        "/v1/tafs/{}/doors/replies/{}",
        crate::work::segment(taf),
        crate::work::segment(run)
    )
}

pub const SET_ASIDE_REPLY: &[u8] = br#"{"action":"set_aside"}"#;

/// The screen's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsYouLines {
    pub title: String,
    pub cards: Vec<CardLines>,
    /// Steps the tafs handed the person (`yourSteps`), from Home.
    pub steps: Vec<crate::waits::YourStep>,
    /// Coach's chats waiting on the person (`coachWaiting`), the usable ones.
    pub coach: Vec<crate::waits::CoachWaiting>,
    /// "Set all aside" above two or more of them (`setAllAside`).
    pub set_all_aside: Option<crate::waits::CoachWaitingClear>,
    /// Coach's way in, for someone who may use Coach (`mayUseCoach`): else the line alone.
    pub opens_coach: bool,
    /// Saved sign-ins a taf needs the person for, after Coach's waits (`signInNeeds`).
    pub sign_ins: Vec<crate::sign_in_needs::SignInNeed>,
    /// Apps that signed a taf out, after the saved sign-ins (`reconnects`).
    pub reconnects: Vec<crate::sign_in_again::SignInAgain>,
    /// Held sends and their notices, after the sign-ins (`held_sends`).
    pub held_sends: Vec<crate::hands::HeldSend>,
    /// "Your turn" steps in planque's hosted browser, after the held sends (`your_turns`).
    pub your_turns: Vec<crate::hands::YourTurn>,
    /// A taf's fill and click refused because it's closed on its Card, after the sign-ins, only
    /// for someone who may use Coach (`refusals`): each names its taf for Coach when Home does.
    pub refusals: Vec<crate::refusals::Refusal>,
    /// Runs waiting on their taf's question, after the refusals (`replies_waiting`): only those
    /// whose taf this computer lists, each with its row's key, since Open goes to its page.
    pub questions: Vec<crate::replies_waiting::ReplyWaiting>,
    /// "Did this happen?": money calls KIFF can't prove, after Coach's waits (`unproven`).
    pub happened: Vec<crate::unproven::HappenedLines>,
    /// Card unit requests, after "Did this happen?" (`cardUnitExceptions`).
    pub card_units: Vec<CardUnitLines>,
    /// Tafs whose reply waits for its person to send it, after the held calls: each opens where it's answered.
    pub replies: Vec<ReplyLines>,
    /// KIFF's held calls this app couldn't read, left out of `cards`: how many, and that none goes
    /// ahead without the person's approval (`needs_you.held_unread`), never "Nothing is waiting.".
    pub held_unread: Option<String>,
    /// With nothing waiting: "Nothing is waiting." and its hint.
    pub empty: Option<(String, String)>,
    /// The account isn't read yet: nobody knows whether anything waits.
    pub reading: bool,
    /// Where each part stands, newest first, as tafs cloud says it (`needs_you_order`); empty, and they stand by kind.
    pub order: Vec<Place>,
}

/// A part's name in tafs cloud's order: Home's field it stands in, `kiff_held` for KIFF's calls, `doors` for a door's reply, and its id there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub list: String,
    pub id: String,
}

/// KIFF's calls that may have happened: tafs cloud's order can't name them, and they're drawn first, as the newest.
pub const HAPPENED: &str = "happened";

/// Home's order: a line that doesn't read is left out, never Home.
pub fn order(sent: &serde_json::Value) -> Vec<Place> {
    let said = |v: &serde_json::Value, key: &str| {
        let s = v.get(key)?.as_str()?;
        (!s.trim().is_empty()).then(|| s.to_string())
    };
    sent.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some(Place {
                list: said(v, "list")?,
                id: said(v, "id")?,
            })
        })
        .collect()
}

/// The parts, by their index, as they're drawn: in tafs cloud's order, which nothing here sorts. A held call or a Card request
/// that it doesn't name stands first: KIFF's list is read beside Home, so it's newer than the order. Whatever else it doesn't
/// name stands after it, by kind as before; with no order, all of it does.
pub fn placed(parts: &[(&str, &str)], order: &[Place]) -> Vec<usize> {
    let mut all: Vec<usize> = (0..parts.len()).collect();
    if order.is_empty() {
        return all;
    }
    all.sort_by_key(|&i| {
        let (list, id) = parts[i];
        if list == HAPPENED {
            return (0, 0);
        }
        match order.iter().position(|p| p.list == list && p.id == id) {
            Some(at) => (1, at),
            None if matches!(list, "kiff_held" | "card_unit_exceptions") => (0, 1),
            None => (2, 0),
        }
    });
    all
}

/// A taf as the cards name it: its key, name, initial and colour.
pub struct Holder<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub initial: &'a str,
    pub color: i64,
}

/// Whether a held call is Coach's own: KIFF's agent for setting tafs up.
fn coachs(call: &HeldCall) -> bool {
    call.agent == "setup"
}

pub fn lines(
    w: &WordBook,
    held: &[HeldCall],
    tafs: &[Holder],
    may_answer: &MayAnswer,
    manages_cards: bool,
    allow_live: bool,
    now: DateTime<Local>,
) -> Result<NeedsYouLines, WordsError> {
    let mut cards = Vec::new();
    for call in held {
        let taf = tafs.iter().find(|t| t.key == call.taf);
        let holder = match taf {
            Some(t) => t.name.to_string(),
            // Coach's own agent is no taf on the list, and is named as its alert names it (`hold_alert::named`).
            None if coachs(call) => w.line("coach.title")?,
            None => w.line("needs_you.a_taf")?,
        };
        // A yes names what it's given to: a call whose taf the account's list doesn't name (made on another device a moment
        // ago) is refused here and nothing else, till the list read again names it. The call's own words name nobody.
        let named = coachs(call) || taf.is_some_and(|t| !t.name.trim().is_empty());
        // A money call's amount is KIFF's own (`moves`, as Android's and the iPhone's): its text
        // when KIFF read it in a currency, that it couldn't when it couldn't, never a figure
        // worked out here; with no `moves`, the figure as before. A screen reader says it as
        // the card draws it: "Amount: …", or that KIFF couldn't read it.
        let (amount, amount_unread, spoken) = match &call.moves {
            Some(m) if m.read => {
                let text = m.text.clone().unwrap_or_default();
                let said = w.get("needs_you.moves", &[("amount", &text)])?;
                (Some(text), None, Some(said))
            }
            Some(_) => {
                let unread = w.line("needs_you.moves_unread")?;
                (None, Some(unread.clone()), Some(unread))
            }
            None => {
                let figure = match &call.amount {
                    Some(a) => Some(a.formatted(w)?),
                    None => None,
                };
                (figure.clone(), None, figure)
            }
        };
        let nothing_sent = w.line("needs_you.nothing_sent")?;
        let answers = if now >= call.expires_at {
            Answers::Expired(w.line("needs_you.expired_line")?)
        } else if !may_answer.yes() {
            Answers::SomeoneAnswers {
                nothing_sent,
                line: match may_answer {
                    MayAnswer::Unread(why) => w.get(
                        "common.could_not_read_why",
                        &[("what", &w.line("settings.title")?), ("why", why)],
                    )?,
                    _ => w.line("needs_you.someone_answers")?,
                },
            }
        } else if let Some(id) = &call.kiff_id {
            Answers::InKiff {
                nothing_sent,
                // Why there's no Approve, where the cause is that its taf has no name here.
                line: w.line(if named {
                    "needs_you.answer_in_kiff_until"
                } else {
                    "needs_you.held_unnamed"
                })?,
                button: w.line("needs_you.answer_in_kiff_button")?,
                page: answer_page(id, w.language()),
            }
        } else {
            Answers::Here {
                nothing_sent,
                approve: call
                    .approvable_once
                    .then(|| w.line("needs_you.approve_once"))
                    .transpose()?,
                over_total: (!call.approvable_once)
                    .then(|| w.line("needs_you.over_total"))
                    .transpose()?,
                next_steps: call.next_steps.clone(),
                refuse: w.line("needs_you.refuse")?,
            }
        };
        let says: Vec<String> = [call.taf_about.clone(), call.taf_reason.clone()]
            .into_iter()
            .flatten()
            .collect();
        let what = [Some(call.summary.clone()), spoken]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
        cards.push(CardLines {
            // A fill in the person's Chrome needs the phone's release beside its answer: never
            // answered with this computer's key, once or with extra room.
            // Nor Coach's install of a version: approving it is installing it (kiff/tafs#206).
            approvable_once: named
                && call.approvable_once
                && !call.needs_release
                && !call.is_install(),
            accounting_version: call.accounting_version,
            extra_room: named
                && may_answer.yes()
                && manages_cards
                && !call.approvable_once
                && !call.needs_release
                && !call.partly_read
                && !call.is_install(),
            needs_release: call.needs_release,
            install: call.is_install(),
            kiff_id: call.kiff_id.clone(),
            allow: named
                && allow_live
                && !matches!(may_answer, MayAnswer::Unread(_))
                && manages_cards
                && crate::allow::cloud_taf(&call.taf)
                && crate::allow::allowable(call),
            agent: call.agent.clone(),
            action: call.action.clone(),
            partly_read: call.partly_read,
            mail: call.mail.clone(),
            purchase: call.purchase,
            askable: named && call.askable,
            taf: call.taf.clone(),
            record: crate::record::held_key(
                call.proposal_id.as_deref(),
                call.kiff_id.as_deref(),
                &call.id,
            ),
            id: call.id.clone(),
            avatar: taf.map(|t| (t.initial.to_string(), t.color)),
            remaining: remaining(w, call.expires_at, now)?,
            held_at: call.held_at,
            expires_at: call.expires_at,
            sentence: w.get(
                "needs_you.asks_lapses",
                &[
                    ("taf", &holder),
                    ("what", &what),
                    ("reason", &call.reason),
                    (
                        "time",
                        &crate::account_time::short_answer_by(w.language(), &call.expires_at, &now),
                    ),
                    ("nothing_sent", &w.line("needs_you.nothing_sent")?),
                ],
            )?,
            holder,
            amount,
            amount_unread,
            summary: call.summary.clone(),
            context: call.context.clone(),
            reason: call.reason_lines.clone(),
            reason_line: call.reason.clone(),
            taf_says: (!says.is_empty())
                .then(|| w.line("needs_you.taf_says").map(|t| (t, says)))
                .transpose()?,
            details: (!call.details.is_empty())
                .then(|| w.line("common.details").map(|t| (t, call.details.clone())))
                .transpose()?,
            answers,
        });
    }
    Ok(NeedsYouLines {
        order: vec![],
        title: w.line("needs_you.title")?,
        steps: Vec::new(),
        coach: Vec::new(),
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: held
            .is_empty()
            .then(|| -> Result<_, WordsError> {
                Ok((
                    w.line("needs_you.nothing_waiting")?,
                    w.line("needs_you.empty_hint")?,
                ))
            })
            .transpose()?,
        cards,
    })
}

/// Home's steps, Coach's waits, saved sign-ins, refusals and Card unit requests beside the held calls: Coach's only when
/// usable, "Set all aside" only with two or more; a request's Coach button only for someone who
/// may use Coach and manages its taf (`manages`, by tafs cloud taf id); "Nothing is waiting." only
/// when none of them waits either.
pub fn with_waits(
    mut lines: NeedsYouLines,
    home: &crate::home::Home,
    may_use_coach: bool,
    manages: &dyn Fn(&str) -> bool,
) -> NeedsYouLines {
    lines.opens_coach = may_use_coach;
    lines.order = order(&home.needs_you_order);
    lines.steps = home.your_steps.clone().unwrap_or_default();
    lines.coach = home
        .coach_waiting
        .clone()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.usable())
        .collect();
    lines.set_all_aside = home
        .coach_waiting_clear
        .clone()
        .filter(|c| c.usable() && lines.coach.len() > 1);
    lines.card_units = home
        .card_unit_exceptions
        .iter()
        .flatten()
        .map(|ask| card_unit_lines(ask, may_use_coach && manages(&ask.taf)))
        .collect();
    lines.sign_ins = home.sign_ins.clone();
    lines.reconnects = home.reconnects.clone();
    lines.held_sends = home.held_sends.clone();
    lines.your_turns = home.your_turns.clone();
    // Never a button that does nothing: its button opens Coach, so only for who may use it. The
    // taf's name, when tafs cloud's item doesn't give it, is Home's for that taf.
    lines.refusals = if may_use_coach {
        home.refusals
            .iter()
            .cloned()
            .map(|mut r| {
                if r.taf_name.is_none() {
                    r.taf_name = home
                        .tafs
                        .iter()
                        .find(|t| t.id.as_deref() == Some(r.ask_taf.as_str()))
                        .map(|t| t.name.clone());
                }
                r
            })
            .collect()
    } else {
        vec![]
    };
    // Open goes to the taf's page on Chat, so only a question whose taf is listed here.
    lines.questions = home
        .replies_waiting
        .iter()
        .filter_map(|q| {
            let taf = home
                .tafs
                .iter()
                .find(|t| t.id.as_deref() == Some(q.taf.as_str()))?;
            Some(crate::replies_waiting::ReplyWaiting {
                key: Some(taf.key()),
                ..q.clone()
            })
        })
        .collect();
    if !lines.steps.is_empty()
        || !lines.coach.is_empty()
        || !lines.questions.is_empty()
        || !lines.sign_ins.is_empty()
        || !lines.reconnects.is_empty()
        || !lines.held_sends.is_empty()
        || !lines.your_turns.is_empty()
        || !lines.refusals.is_empty()
        || !lines.card_units.is_empty()
    {
        lines.empty = None;
    }
    lines
}

/// What nobody answered in time, for each taf's own chat, where it stays its week with "Do it now" and "Leave it". Never in Needs you nor in its
/// number: a tap there changes something that still waits, and this waits no more. None where it couldn't be
/// read: what stood in the chat stands.
pub fn ran_out(
    w: &WordBook,
    home: &crate::home::Home,
    now: DateTime<Local>,
) -> Result<Option<Vec<crate::ran_out::RanOutLines>>, WordsError> {
    if home.ran_out_unread.as_bool() == Some(true) {
        return Ok(None);
    }
    home.ran_out
        .iter()
        .map(|r| crate::ran_out::lines(w, r, &now))
        .collect::<Result<_, _>>()
        .map(Some)
}

/// KIFF's "Did this happen?" calls beside the rest (`NeedsYouView`): after Coach's waits, before
/// the held calls. Read only for someone who may answer holds (`loadUnproven`); "Nothing is
/// waiting." only when none of them waits either.
pub fn with_unproven(
    mut lines: NeedsYouLines,
    w: &WordBook,
    calls: &[crate::unproven::Unproven],
) -> Result<NeedsYouLines, WordsError> {
    lines.happened = crate::unproven::lines(w, calls)?;
    if !lines.happened.is_empty() {
        lines.empty = None;
    }
    Ok(lines)
}

/// KIFF's held calls this app couldn't read (`read_held_each`'s `unread`), beside the rest: a line
/// says how many and that none goes ahead without the person's approval, and "Nothing is waiting."
/// never shows while one does (docs/approvals.md, as every app).
pub fn with_unread(
    mut lines: NeedsYouLines,
    w: &WordBook,
    unread: usize,
) -> Result<NeedsYouLines, WordsError> {
    if unread == 0 {
        return Ok(lines);
    }
    let n = i64::try_from(unread).unwrap_or(i64::MAX);
    lines.held_unread = Some(w.count("needs_you.held_unread", n, &[])?);
    lines.empty = None;
    Ok(lines)
}

/// Before the account's first read ends: neither what waits nor that nothing does.
pub fn not_read_yet(mut lines: NeedsYouLines) -> NeedsYouLines {
    lines.reading = lines.empty.take().is_some();
    lines
}

/// KIFF's held calls couldn't be read at all: `why`, in place of "Nothing is waiting.", which nobody knows then.
pub fn with_none_read(
    mut lines: NeedsYouLines,
    w: &WordBook,
    why: Option<&str>,
) -> Result<NeedsYouLines, WordsError> {
    let Some(why) = why else {
        return Ok(lines);
    };
    let what = w.line("needs_you.title")?;
    lines.held_unread = Some(w.get(
        "common.could_not_read_why",
        &[("what", &what), ("why", why)],
    )?);
    lines.empty = None;
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: what ran out stands in Needs you, or in its number, as if a tap could still answer it; it's gone from its taf's chat; or a
    /// list that couldn't be read empties the chat.
    #[test]
    fn what_ran_out_leaves_needs_you_and_stays_with_its_taf() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        // Home as tafs cloud's own test wrote it (contracts/home.json), with what ran out beside it.
        let served: serde_json::Value = serde_json::from_slice(
            &std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../shared/contracts/home.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let served = served["answer"].clone();
        let here = served["tafs"][0]["id"].as_str().unwrap().to_string();
        let row = |taf: &str| {
            serde_json::json!({"id": format!("exc_{taf}"), "taf": {"id": taf, "name": "Rae"}, "title": "Create an event",
                "asked": "2026-12-26T06:01:00Z", "ran_out": "2026-12-26T06:11:00Z", "nothing": "done"})
        };
        let home = |more: serde_json::Value| {
            let mut v = served.clone();
            v.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            crate::home::Home::read(v.to_string().as_bytes()).expect("Home reads")
        };
        let now = Local::now();
        let ran = home(serde_json::json!({"ran_out": [row(&here)]}));
        let page = with_waits(
            lines(&w, &[], &[], &MayAnswer::Yes, true, false, now).unwrap(),
            &ran,
            true,
            &|_| true,
        );
        let without = with_waits(
            lines(&w, &[], &[], &MayAnswer::Yes, true, false, now).unwrap(),
            &home(serde_json::json!({})),
            true,
            &|_| true,
        );
        assert_eq!(page, without);
        assert_eq!(ran.waits(), home(serde_json::json!({})).waits());
        let its = ran_out(&w, &ran, now).unwrap().unwrap();
        assert_eq!(its.len(), 1);
        assert_eq!(its[0].from.taf, here);
        let unread = home(serde_json::json!({"ran_out_unread": true}));
        assert_eq!(ran_out(&w, &unread, now).unwrap(), None);
        assert_eq!(
            ran_out(&w, &home(serde_json::json!({})), now).unwrap(),
            Some(vec![])
        );
    }

    /// Attack: a call stays on a taf's page while its amount changes, and the old one goes on standing there; or it's drawn anew each
    /// second for the time that's left, and closes the Details that somebody reads.
    #[test]
    fn a_call_is_drawn_anew_for_what_it_says_and_not_for_the_time_left() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let at = Local::now();
        let until = (at + chrono::Duration::minutes(9)).to_rfc3339();
        let drawn = |why: &str, now: DateTime<Local>| {
            let e: crate::held::CardException = serde_json::from_value(serde_json::json!({
                "id": "exc_1", "subject": "agt_shop", "action": "order", "entity_id": "ch_1",
                "status": "held", "created_at": "2026-12-15T10:00:00Z", "expires_at": until,
                "accounting_version": 7, "summary": "Pay", "details": [], "reason_text": why,
                "breaches": [{"mandate_id": "m1", "outcome": "limit_reached"}], "askable": true,
            }))
            .unwrap();
            let call = crate::held::held(&w, &e, "taf-1").unwrap();
            let l = lines(&w, &[call], &[], &MayAnswer::Yes, true, true, now).unwrap();
            (l.cards[0].remaining.clone(), l.cards[0].drawn())
        };
        let later = at + chrono::Duration::seconds(90);
        let (first, second) = (
            drawn("3 euros is over its limit", at),
            drawn("3 euros is over its limit", later),
        );
        assert_ne!(first.0, second.0);
        assert_eq!(first.1, second.1);
        assert_ne!(first.1, drawn("30 euros is over its limit", at).1);
    }

    /// Attack: KIFF doesn't answer who this person is; the app offers Approve, or says that somebody else answers.
    #[test]
    fn an_account_that_wasnt_read_is_neither_a_yes_nor_a_no() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let account = |rights: &str| {
            let me =
                format!(r#"{{"tenant_id":"t1","tenant_slug":"acme","capabilities":[{rights}]}}"#);
            crate::account::Account::read(&crate::signin::Answer {
                status: 200,
                body: me.into_bytes(),
            })
            .unwrap()
        };
        let (may, maynt) = (account(r#""holds.answer""#), account(""));
        assert_eq!(MayAnswer::of(Some(&may), Some("x")), MayAnswer::Yes);
        assert_eq!(MayAnswer::of(Some(&maynt), None), MayAnswer::No);
        assert_eq!(MayAnswer::of(None, None), MayAnswer::Yes, "the sample");
        let unread = MayAnswer::of(None, Some("KIFF didn't answer."));
        let e: crate::held::CardException = serde_json::from_value(serde_json::json!({
            "id": "exc_1", "subject": "agt_shop", "action": "order", "entity_id": "ch_1",
            "status": "held", "created_at": "2026-12-15T10:00:00Z",
            "expires_at": (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339(),
            "accounting_version": 7, "summary": "Place an order", "details": [], "reason_text": "Held for you",
            "breaches": [{"mandate_id": "m1", "outcome": "limit_reached"}], "askable": true,
        }))
        .unwrap();
        let call = crate::held::held(&w, &e, "taf-1").unwrap();
        let said = |may: &MayAnswer| {
            let card = lines(
                &w,
                std::slice::from_ref(&call),
                &[],
                may,
                true,
                true,
                chrono::Local::now(),
            )
            .unwrap()
            .cards
            .remove(0);
            assert!(!card.extra_room);
            // "Allow this from now on" goes by who manages Cards, which isn't known either.
            assert!(!card.allow || matches!(may, MayAnswer::No));
            match card.answers {
                Answers::SomeoneAnswers { line, .. } => line,
                a => panic!("{may:?}: {a:?}"),
            }
        };
        assert_eq!(
            said(&unread),
            "Account couldn't be read: KIFF didn't answer."
        );
        assert!(said(&MayAnswer::No).starts_with("Someone who approves"));
        // Managing Cards and billing: no while it couldn't be read, what's listed once it was, and as before until then.
        let (yes, no) = (account(r#""cards.manage""#), account(""));
        assert!(!super::may(None, Some("offline"), "cards.manage"));
        assert!(super::may(Some(&yes), Some("offline"), "cards.manage"));
        assert!(!super::may(Some(&no), None, "cards.manage"));
        assert!(super::may(None, None, "cards.manage"));
    }

    /// Attack: the app has just been opened, and Needs you says that nothing is waiting before it asked anybody.
    #[test]
    fn before_the_first_read_nothing_waiting_isnt_said() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let empty = lines(
            &w,
            &[],
            &[],
            &MayAnswer::Yes,
            true,
            false,
            chrono::Local::now(),
        )
        .unwrap();
        assert!(empty.empty.is_some() && !empty.reading);
        let said = not_read_yet(empty);
        assert!(said.empty.is_none() && said.reading);
    }

    /// Attack: KIFF doesn't answer with the held calls, and Needs you says that nothing is waiting.
    #[test]
    fn held_calls_that_werent_read_are_never_nothing_waiting() {
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            let empty = lines(
                &w,
                &[],
                &[],
                &MayAnswer::Yes,
                true,
                false,
                chrono::Local::now(),
            )
            .unwrap();
            assert!(empty.empty.is_some());
            assert_eq!(with_none_read(empty.clone(), &w, None).unwrap(), empty);
            let why = w.line("error.offline").unwrap();
            let said = with_none_read(empty, &w, Some(&why)).unwrap();
            assert_eq!(said.empty, None, "{lang}");
            assert!(said.held_unread.unwrap().contains(&why), "{lang}");
        }
    }

    /// One held call this app can't read keeps Needs you from its empty line, and says how many; none
    /// leaves the lines as they were.
    #[test]
    fn a_held_call_this_app_cant_read_is_never_nothing_waiting() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let empty = lines(
            &w,
            &[],
            &[],
            &MayAnswer::Yes,
            true,
            false,
            chrono::Local::now(),
        )
        .unwrap();
        assert!(empty.empty.is_some());
        assert_eq!(with_unread(empty.clone(), &w, 0).unwrap(), empty);
        let one = with_unread(empty.clone(), &w, 1).unwrap();
        assert_eq!(one.empty, None);
        assert_eq!(
            one.held_unread.as_deref(),
            Some("1 held call can't be shown here. It doesn't go ahead without your approval.")
        );
        let three = with_unread(empty, &w, 3).unwrap();
        assert!(three
            .held_unread
            .unwrap()
            .starts_with("3 held calls can't be shown here."));
    }

    #[test]
    fn the_answer_page_is_kiffs() {
        assert_eq!(
            answer_page("exc_1", "fr"),
            "https://app.kiff.dev/needs-you/exc_1?lang=fr"
        );
        assert_eq!(
            answer_page("a/b", "en"),
            "https://app.kiff.dev/needs-you/a%2Fb?lang=en"
        );
    }

    /// "A taf · Read inbox emails" with Approve under it: a taf made on another device, whose first question came before this
    /// computer's list had it. It takes no yes in any form, and each comes back once the list names it.
    #[test]
    fn a_call_whose_taf_has_no_name_here_takes_no_yes() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let call = |total: bool| {
            let e: crate::held::CardException = serde_json::from_value(serde_json::json!({
                "id": "exc_1", "subject": "agt_shop", "action": "order", "entity_id": "ch_1",
                "status": "held", "created_at": "2026-12-15T10:00:00Z", "expires_at": (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339(),
                "accounting_version": 7, "summary": "Place an order", "details": [], "reason_text": "Held for you",
                "arguments": {"item": "Paper"},
                "breaches": [{"mandate_id": "m1", "outcome": "limit_reached"}], "askable": true,
            }))
            .unwrap();
            let mut call = crate::held::held(&w, &e, "taf-1").unwrap();
            call.approvable_once = !total;
            call
        };
        let card = |total: bool, key: &str, name: &str| {
            let holder = Holder {
                key,
                name,
                initial: "S",
                color: 0,
            };
            lines(
                &w,
                &[call(total)],
                &[holder],
                &MayAnswer::Yes,
                true,
                true,
                chrono::Local::now(),
            )
            .unwrap()
            .cards
            .remove(0)
        };
        let a_taf = w.line("needs_you.a_taf").unwrap();
        for (key, name) in [("taf-2", "Another"), ("taf-1", " ")] {
            let c = card(false, key, name);
            assert!(!c.approvable_once && !c.asks_phone() && !c.allow, "{key}");
            assert!(!card(true, key, name).extra_room, "{key}");
            // Its no stays: KIFF's own page, where it's refused. And the card says why it has no Approve.
            let why = w.line("needs_you.held_unnamed").unwrap();
            assert!(
                matches!(&c.answers, Answers::InKiff { line, .. } if *line == why),
                "{key}"
            );
        }
        let until = w.line("needs_you.answer_in_kiff_until").unwrap();
        let c = card(false, "taf-1", "Shop");
        assert!(matches!(&c.answers, Answers::InKiff { line, .. } if *line == until));
        assert_eq!(card(false, "taf-2", "Another").holder, a_taf);
        let named = card(false, "taf-1", "Shop");
        assert_eq!(named.holder, "Shop");
        assert!(named.approvable_once && named.asks_phone());
        assert!(card(true, "taf-1", "Shop").extra_room);
        // Coach's is named with no place on the list; one that only says it's Coach's isn't.
        let mut coach = call(false);
        coach.agent = "setup".into();
        let of = |c: HeldCall| {
            let now = chrono::Local::now();
            let l = lines(&w, &[c], &[], &MayAnswer::Yes, true, true, now);
            l.unwrap().cards.remove(0)
        };
        let named = of(coach);
        assert_eq!(named.holder, w.line("coach.title").unwrap());
        assert!(named.approvable_once && named.asks_phone());
        let mut says = call(false);
        says.summary = "Coach".into();
        assert!(!of(says).asks_phone());
    }

    /// Which holds ask the phone (`CardLines::asks_phone`): those KIFF says are `askable`, by the
    /// rule it holds the ask to, and that this computer reads whole. The app keeps no copy of
    /// KIFF's rule, so a hold KIFF says nothing about is never asked.
    #[test]
    fn the_phone_is_asked_only_for_a_hold_kiff_says_is_askable_and_that_reads_whole() {
        use serde_json::json;
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let card = |extra: serde_json::Value| {
            let mut e = json!({
                "id": "exc_1", "subject": "agt_shop", "action": "order", "entity_id": "ch_1",
                "status": "held", "created_at": "2026-12-15T10:00:00Z", "expires_at": null,
                "accounting_version": 7, "summary": "Place an order", "details": [],
                "reason_text": "Held for you",
                "arguments": {"item": "Paper"},
                "breaches": [{"mandate_id": "m1", "outcome": "limit_reached"}],
                "askable": true,
            });
            for (k, v) in extra.as_object().unwrap() {
                e[k] = v.clone();
            }
            let e: crate::held::CardException = serde_json::from_value(e).unwrap();
            let call = crate::held::held(&w, &e, "taf-1").unwrap();
            lines(
                &w,
                &[call],
                &[Holder {
                    key: "taf-1",
                    name: "Shop",
                    initial: "S",
                    color: 0,
                }],
                &MayAnswer::Yes,
                true,
                false,
                chrono::Local::now(),
            )
            .unwrap()
            .cards
            .remove(0)
        };
        assert!(card(json!({})).asks_phone());
        assert_eq!(
            card(json!({})).phone_ask().map(|a| a.act().clone()),
            Some(crate::signed::Act::ApproveOnce {
                call: "exc_1".into(),
                accounting_version: Some(7),
            })
        );
        // KIFF says no, for each of its reasons: never asked, and no ask is made.
        for why in [
            "not_held",
            "expired",
            "not_approvable_once",
            "install",
            "phone_only",
            "unchecked",
        ] {
            let c = card(json!({"askable": false, "askable_reason": why}));
            assert!(!c.asks_phone(), "{why}");
            assert_eq!(c.phone_ask(), None, "{why}");
        }
        // KIFF says nothing (an older KIFF, or a null): not asked, rather than guessed here.
        assert!(!card(json!({"askable": null})).asks_phone());
        let mut quiet = card(json!({}));
        quiet.askable = false;
        assert!(!quiet.asks_phone());
        // A purchase KIFF says is phone-only stays so, whatever this computer reads of it.
        let purchase = card(json!({"purchase": {"case_id": "pc_1", "version": 2},
            "askable": false, "askable_reason": "phone_only"}));
        assert!(purchase.purchase);
        assert!(!purchase.asks_phone());
        // Read here only in part: the card has Refuse only, so it offers no ask.
        let part = card(json!({"arguments_unavailable": true}));
        assert!(part.partly_read);
        assert!(!part.asks_phone());
        // No accounting version: nothing an ask could name.
        assert!(!card(json!({"accounting_version": null})).asks_phone());
    }

    /// The design book's page 3: a card leads with money only when it has KIFF's amount or its
    /// line that it couldn't read one; otherwise the summary leads. KIFF's ask has its own band on
    /// every held call with one, a purchase too.
    #[test]
    fn the_action_leads_without_money_and_the_ask_has_its_band_a_purchase_too() {
        use serde_json::json;
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let card = |extra: serde_json::Value| {
            let mut e = json!({
                "id": "exc_1", "subject": "agt_shop", "action": "order", "entity_id": "ch_1",
                "status": "held", "created_at": "2026-12-15T10:00:00Z", "expires_at": null,
                "accounting_version": 7, "summary": "Place an order", "details": [],
                "reason_text": "Held for you", "arguments": {"item": "Paper"},
                "breaches": [{"mandate_id": "m1", "outcome": "limit_reached"}],
            });
            for (k, v) in extra.as_object().unwrap() {
                e[k] = v.clone();
            }
            let e: crate::held::CardException = serde_json::from_value(e).unwrap();
            let call = crate::held::held(&w, &e, "taf-1").unwrap();
            lines(
                &w,
                &[call],
                &[],
                &MayAnswer::Yes,
                true,
                false,
                chrono::Local::now(),
            )
            .unwrap()
            .cards
            .remove(0)
        };
        let mut c = card(json!({}));
        assert!(
            c.amount.is_none() && c.amount_unread.is_none(),
            "an order with no money"
        );
        assert!(!c.leads_with_money(), "no amount: the summary leads");
        c.amount = Some("€60.00".into());
        assert!(c.leads_with_money());
        (c.amount, c.amount_unread) = (None, Some("KIFF couldn't read the amount.".into()));
        assert!(
            c.leads_with_money(),
            "the unread line stands where the amount would"
        );
        assert!(c.asks_in_band());
        c.reason = " \n".into();
        assert!(!c.asks_in_band(), "no ask, no band");
        // A purchase keeps its band: no purchase body here says why KIFF held it.
        let purchase = card(json!({"purchase": {"case_id": "pc_1", "version": 2}}));
        assert!(purchase.purchase && purchase.asks_in_band());
    }

    /// Attack, the owner's own: the request they had just made stood far down, under older ones of another kind.
    #[test]
    fn what_waits_is_drawn_as_tafs_cloud_orders_it() {
        let sent = serde_json::json!([
            {"list": "coach_waiting", "id": "s2"}, {"list": "kiff_held", "id": "exc_1"}, {"list": "kiff_held"}, 7,
            {"list": "gone", "id": "x"}, {"list": "your_steps", "id": "h1"}, {"list": "coach_waiting", "id": "s1"}
        ]);
        let order = order(&sent);
        assert_eq!(order.len(), 5, "what doesn't read is left out");
        let parts = [
            ("your_steps", "h1"),
            ("your_steps", "h9"),
            ("coach_waiting", "s1"),
            ("coach_waiting", "s2"),
            // The same id in another list is another part.
            ("sign_ins", "s1"),
            (HAPPENED, "c1"),
            ("kiff_held", "exc_1"),
        ];
        assert_eq!(placed(&parts, &order), [5, 3, 6, 0, 2, 1, 4]);
        // A held call or a Card request KIFF lists and the order doesn't name yet is newer than the order: it stands first,
        // after what may have happened; anything else unnamed stands after.
        let newer = [
            ("your_steps", "h1"),
            ("kiff_held", "new"),
            (HAPPENED, "c1"),
            ("card_unit_exceptions", "unit_new"),
            ("sign_ins", "s9"),
        ];
        assert_eq!(placed(&newer, &order), [2, 1, 3, 0, 4]);
        // Each once, whatever the order says; and with none, by kind as before.
        assert_eq!(placed(&parts, &[]), [0, 1, 2, 3, 4, 5, 6]);
        for none in [
            serde_json::json!(null),
            serde_json::json!([]),
            serde_json::json!({"list": "x"}),
        ] {
            assert!(super::order(&none).is_empty());
        }
        let mut v: serde_json::Value =
            serde_json::json!({"tafs": [], "others": [], "removing": []});
        v["needs_you_order"] = sent;
        let home = crate::home::Home::read(v.to_string().as_bytes()).unwrap();
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let now = chrono::Local::now();
        let page = with_waits(
            lines(&w, &[], &[], &MayAnswer::Yes, true, false, now).unwrap(),
            &home,
            true,
            &|_| true,
        );
        assert_eq!(page.order, order);
    }

    /// The server's own answer: each line of its order finds the card it names, by the id the page gives it.
    #[test]
    fn each_sign_in_is_found_by_the_name_the_servers_order_has_for_it() {
        let path = format!(
            "{}/../../shared/contracts/home-sign-ins.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let home = crate::home::Home::read(file["answer"].to_string().as_bytes()).unwrap();
        assert_eq!(home.sign_ins.len(), 2, "with a why and without one");
        let order = order(&file["answer"]["needs_you_order"]);
        assert_eq!(order.len(), 2);
        // Drawn the other way round, so that only the order can put them right.
        let parts: Vec<(&str, &str)> = home
            .sign_ins
            .iter()
            .rev()
            .map(|s| ("sign_ins", s.place.as_deref().expect("its id")))
            .collect();
        let drawn: Vec<&str> = placed(&parts, &order).iter().map(|&i| parts[i].1).collect();
        let said: Vec<&str> = order.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(drawn, said);
    }
}
