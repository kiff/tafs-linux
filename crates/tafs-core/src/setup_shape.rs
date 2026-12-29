//! What Coach's conversation has made so far (`SetupShape`, `SetupShapePanel`): beside the
//! conversation on a wide window, the taf's name, the plan, and the Card KIFF drafted. Read only
//! from what the app already holds: the thread and KIFF's drafts. Nothing here asks a server for
//! more. The tools it connects come from planque's grants, which this computer doesn't read, so
//! that part is never drawn here.

use crate::coach::{Item, Kind, SetupThread, ShownComponent};
use crate::coach_lines::{card_state, CardState, PlanStep};
use crate::coach_send::Conversation;
use crate::words::{WordBook, WordsError};

/// The panel's width beside the conversation (`frame(width: 420)`).
pub const PANEL_WIDTH: i32 = 420;

/// The narrowest the conversation and the panel are drawn side by side (`width >= 780`).
pub const SIDE_BY_SIDE: i32 = 780;

/// `SetupShape.Step.State`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Done,
    NeedsYou,
    Now,
    ToDo,
    Failed,
    Skipped,
}

/// `SetupShape.Step`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub label: String,
    pub state: StepState,
}

/// `SetupShape.Card`: the taf's Cards as KIFF drafted them, a draft until confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeCard {
    pub title: String,
    pub lines: Vec<String>,
    pub confirmed: bool,
    /// Its approval waits in the conversation beside it and says these lines there.
    pub open: bool,
}

/// A tool's state in the panel (`SetupShape.Tool.State`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolState {
    Connected,
    SignedIn,
    Waiting,
    /// planque's words for why, when it sends them.
    Failed(Option<String>),
}

/// A vendor the conversation connects, from planque's grant (`SetupShape.Tool`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeTool {
    pub id: String,
    pub vendor: String,
    pub state: ToolState,
    /// The tools the taf calls through it, once connected.
    pub actions: Vec<String>,
}

/// `SetupShape`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SetupShape {
    /// The taf's name, once Coach hands it over.
    pub name: Option<String>,
    /// The plan's title.
    pub title: Option<String>,
    pub steps: Vec<Step>,
    /// The vendors the conversation's cards name, from planque's grants as read here.
    pub tools: Vec<ShapeTool>,
    pub card: Option<ShapeCard>,
}

/// `SetupComponent.needsOwner`: the cards that ask the owner to act.
fn needs_owner(k: Kind) -> bool {
    matches!(
        k,
        Kind::Confirm | Kind::Questions | Kind::Approval | Kind::SignIn | Kind::Drive
    )
}

/// `SetupThread.asks`: the cards that ask the owner to act, in the thread's order.
pub fn asks(thread: &SetupThread) -> Vec<&ShownComponent> {
    thread
        .items()
        .into_iter()
        .filter_map(|i| match i {
            Item::Component(c) if needs_owner(c.component.kind) => Some(c),
            _ => None,
        })
        .collect()
}

/// Its request ended, and a newer one took its place: tafs cloud offers to ask anew only where none did.
fn gave_way(card: &crate::coach::Component) -> bool {
    card.ended.as_ref().is_some_and(|e| e.again.is_none())
}

/// `wroteSince`: the owner wrote after `at`.
fn wrote_since(thread: &SetupThread, at: chrono::DateTime<chrono::Utc>) -> bool {
    thread
        .messages
        .iter()
        .any(|m| m.from == crate::coach::From::Owner && m.at > at)
}

/// The approval that waits came without tafs cloud's marks (`signs`): it couldn't read planque's request in time, so what an
/// approve would sign isn't known yet. Nothing can be offered on it, and it's read again: it isn't that this computer can't.
pub fn unmarked(c: &Conversation) -> bool {
    waiting(c).is_some_and(|s| {
        let card = &s.component;
        card.kind == Kind::Approval
            && card.grant.as_deref().is_some_and(|g| !g.trim().is_empty())
            && card.signs.is_none()
    })
}

/// How long until such an approval is read again, after `tries` reads that brought no mark: sooner first, then less often,
/// and none after about three minutes.
pub fn marks_again(tries: u32) -> Option<std::time::Duration> {
    (tries < 6).then(|| std::time::Duration::from_secs(3 << tries))
}

/// How long until a chat whose card waits is read again, after `tries` reads: a yes given on the phone is heard soon, and a
/// card that waits for days asks twelve times an hour at most, from a window somebody has in front of them.
pub fn waits_again(tries: u32) -> std::time::Duration {
    std::time::Duration::from_secs((20_u64 << tries.min(4)).min(300))
}

/// Whether a press brings the next of those reads nearer, with `left` still to go: never further, so somebody who presses
/// all the time doesn't put it off.
pub fn sooner(left: std::time::Duration) -> bool {
    left > waits_again(0)
}

/// The taf's Card, with its yes: what its chat asked for before it is settled.
fn signed_card(t: &SetupThread, card: &crate::coach::Component) -> bool {
    card.kind == Kind::Approval
        && card.draft.is_some()
        && card_state(t, card, None) == CardState::Done
}

/// A connection asked for before the taf's Card had its yes waits for nobody after it: a request that failed can stay without
/// an answer for good, and its card with it.
fn settled_since(t: &SetupThread, asked: &ShownComponent) -> bool {
    asked.component.grant.is_some()
        && asked.component.draft.is_none()
        && t.components
            .iter()
            .skip_while(|s| s.card_ref() != asked.card_ref())
            .skip(1)
            .any(|s| signed_card(t, &s.component))
}

/// `setupWaiting`: the card waiting for the owner, if any: the latest approval not answered, or a
/// question or sign-in not answered or written past. One answered here isn't, nor one that Coach drew again since.
pub fn waiting(c: &Conversation) -> Option<&ShownComponent> {
    let t = &c.thread;
    asks(t).into_iter().rev().find(|shown| {
        let card = &shown.component;
        if c.answered.contains(&shown.card_ref()) {
            return false;
        }
        match card.kind {
            Kind::Approval => {
                card_state(t, card, None) == CardState::NeedsYou
                    && !t.replaced(&card.id)
                    && !settled_since(t, shown)
            }
            Kind::SignIn => {
                card_state(t, card, None) == CardState::NeedsYou && !wrote_since(t, shown.first_at)
            }
            _ => t.answer_to(&card.id).is_none() && !wrote_since(t, shown.first_at),
        }
    })
}

/// The grant the waiting approval or sign-in names while the grants as read (`Conversation::grants`) don't hold it as it is
/// now. Coach asked for it after they were read, so its card has no words of what it asks (`Conversation::took_grants`); or it
/// was approved since, on the phone, and the card says that its connection is done while it's held here as still waiting.
pub fn grant_unread(c: &Conversation) -> Option<&str> {
    let read = c.grants.as_deref().unwrap_or_default();
    let card = &waiting(c)?.component;
    let id = card.grant.as_deref().map(str::trim)?;
    let done = card.connection.as_ref().and_then(|x| x.done) == Some(true);
    let held = read.iter().any(|g| g.id == id && (g.connected() || !done));
    (matches!(card.kind, Kind::Approval | Kind::SignIn) && !id.is_empty() && !held).then_some(id)
}

/// A connection that failed, or was ended.
fn over(g: &crate::connections::Grant) -> bool {
    g.status == "failed" || g.status == "disconnected"
}

/// Whether the `later` card leaves what became of `g` behind: it asks for the same app anew, or it's the taf's Card with its yes.
fn settles(
    c: &Conversation,
    grants: &[crate::connections::Grant],
    g: &crate::connections::Grant,
    later: &crate::coach::Component,
) -> bool {
    let anew = later.grant.as_ref().is_some_and(|id| {
        *id != g.id
            && grants
                .iter()
                .any(|x| x.id == *id && x.vendor() == g.vendor())
    });
    let its_card = signed_card(&c.thread, later);
    anew || its_card
}

impl SetupShape {
    /// `isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.steps.is_empty() && self.tools.is_empty() && self.card.is_none()
    }

    /// `SetupShape(thread:grants:drafts:waiting:states:)`, from the conversation as held here,
    /// with no grants read.
    pub fn new(w: &WordBook, c: &Conversation) -> Result<SetupShape, WordsError> {
        Self::with_grants(w, c, &[])
    }

    /// The tools it connects (`tools`): the grants the conversation's cards name, in the order
    /// they came, each once, by their state at planque. A request that another one took the place of isn't one of them, and
    /// neither is one that failed before a later one for the same app, or before the yes to the taf's Card: tafs cloud marks
    /// the first as over only while nobody answered it, and here its answer was the yes that failed.
    pub fn tools(c: &Conversation, grants: &[crate::connections::Grant]) -> Vec<ShapeTool> {
        let mut seen = std::collections::HashSet::new();
        c.thread
            .components
            .iter()
            .enumerate()
            .filter(|(_, s)| !gave_way(&s.component))
            .filter_map(|(i, s)| {
                let id = s.component.grant.as_ref()?;
                let g = grants.iter().find(|g| &g.id == id)?;
                if s.component.ended.is_none()
                    && over(g)
                    && c.thread.components[i + 1..]
                        .iter()
                        .any(|l| settles(c, grants, g, &l.component))
                {
                    return None;
                }
                if !seen.insert(id.clone()) {
                    return None;
                }
                let state = if g.connected() {
                    ToolState::Connected
                } else if over(g) {
                    // planque's words for its state, never its `reason` (English, for the log).
                    ToolState::Failed(
                        g.status_words
                            .as_deref()
                            .map(str::trim)
                            .filter(|w| !w.is_empty())
                            .map(str::to_string),
                    )
                } else if g.holds_sign_in() {
                    ToolState::SignedIn
                } else {
                    ToolState::Waiting
                };
                Some(ShapeTool {
                    id: id.clone(),
                    vendor: g.vendor().to_string(),
                    actions: if g.connected() {
                        g.request
                            .tools
                            .iter()
                            // By its title, or not at all: its name in KIFF is no word of anybody's.
                            .filter_map(|t| t.title.as_deref().map(str::trim))
                            .filter(|t| !t.is_empty())
                            .map(str::to_string)
                            .collect()
                    } else {
                        Vec::new()
                    },
                    state,
                })
            })
            .collect()
    }

    /// `SetupShape` with planque's grants as read here.
    pub fn with_grants(
        w: &WordBook,
        c: &Conversation,
        grants: &[crate::connections::Grant],
    ) -> Result<SetupShape, WordsError> {
        let thread = &c.thread;
        let shown: Vec<&crate::coach::Component> =
            thread.components.iter().map(|s| &s.component).collect();
        let name = shown
            .iter()
            .rev()
            .find(|s| s.kind == Kind::Result && s.taf.is_some())
            .and_then(|s| s.taf.as_ref())
            .map(|t| t.name.clone());
        let waiting = waiting(c).map(|s| s.component.id.clone());
        let mut title = None;
        let steps = if let Some(plan) = thread.plan() {
            // The plan, as Coach keeps it. Its step at work waits for the owner when a card does.
            let plan = &plan.component;
            title = plan.title.clone();
            let mut waited = false;
            plan.steps
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(|step| {
                    let state = match step.status.as_str() {
                        "done" => StepState::Done,
                        "failed" => StepState::Failed,
                        "skipped" => StepState::Skipped,
                        "active" => {
                            let needs_you = waiting.is_some() && !waited;
                            waited = waited || needs_you;
                            if needs_you {
                                StepState::NeedsYou
                            } else {
                                StepState::Now
                            }
                        }
                        _ => StepState::ToDo,
                    };
                    Step {
                        label: step.label,
                        state,
                    }
                })
                .collect()
        } else {
            // No plan shown: what Coach asked of the owner, and where each stands. A card Coach drew again is the step, and the
            // one before it is history, unless it had its yes: then it was a step of its own.
            asks(thread)
                .into_iter()
                .filter(|ask| {
                    let card = &ask.component;
                    let history = thread.replaced(&card.id) || gave_way(card);
                    !history || card_state(thread, card, None) == CardState::Done
                })
                .map(|ask| {
                    let card = &ask.component;
                    // planque's vendor isn't read here: the card's service stands for it.
                    let vendor = card.service.clone();
                    // The taf's own Card is named by its title: no connection is approved by it, or not by itself.
                    let the_card = card
                        .draft
                        .as_ref()
                        .filter(|_| card.kind == Kind::Approval)
                        .and_then(|d| c.drafts.get(d))
                        .filter(|d| d.holds_tools());
                    let label = match card.kind {
                        Kind::Approval if the_card.is_some() => the_card
                            .map(|d| d.card_title(w))
                            .transpose()?
                            .unwrap_or_default(),
                        Kind::Approval => {
                            let v = match &vendor {
                                Some(v) => v.clone(),
                                None => w.line("coach.shape.the_connection")?,
                            };
                            w.get("coach.shape.approve_named", &[("vendor", &v)])?
                        }
                        Kind::SignIn => match &vendor {
                            Some(v) => w.get("coach.sign_in.at", &[("vendor", v)])?,
                            None => w.line("coach.sign_in.at_vendor")?,
                        },
                        _ => match card.text.clone().or(card.title.clone()) {
                            Some(t) => t,
                            None => w.line("needs_you.answer")?,
                        },
                    };
                    if waiting.as_deref() == Some(card.id.as_str()) {
                        return Ok(Step {
                            label,
                            state: StepState::NeedsYou,
                        });
                    }
                    let answered = thread.answer_to(&card.id).is_some()
                        || c.answered.contains(&ask.card_ref());
                    let state = if card.kind == Kind::Confirm {
                        // Answered, or written past: the conversation went on without it.
                        if answered {
                            StepState::Done
                        } else {
                            StepState::Skipped
                        }
                    } else if card.kind == Kind::Questions
                        && (answered || wrote_since(thread, ask.first_at))
                    {
                        // Its answers, or the person's own words in their place.
                        StepState::Done
                    } else {
                        match card_state(thread, card, None) {
                            CardState::Done => StepState::Done,
                            CardState::Declined => StepState::Skipped,
                            CardState::Failed(_) | CardState::Refused(_) => StepState::Failed,
                            CardState::Noted(_) => StepState::Skipped,
                            CardState::NeedsYou => StepState::ToDo,
                        }
                    };
                    Ok(Step { label, state })
                })
                .collect::<Result<_, WordsError>>()?
        };
        // The latest draft an approval names that KIFF has shown the app, holding tools.
        let card = shown
            .iter()
            .filter(|s| s.kind == Kind::Approval)
            .filter_map(|s| s.draft.as_ref().and_then(|d| c.drafts.get(d)))
            .rfind(|d| d.holds_tools());
        let card = match card {
            Some(d) => Some(ShapeCard {
                title: d.card_title(w)?,
                lines: d.lines(w)?,
                // Signed is signed: once the taf took its key, KIFF calls the draft claimed and no longer confirmed.
                confirmed: d.signed(),
                open: self::waiting(c).is_some_and(|s| {
                    s.component.kind == Kind::Approval
                        && s.component.draft.as_deref() == Some(d.id.as_str())
                }),
            }),
            None => None,
        };
        Ok(SetupShape {
            name,
            title,
            steps,
            tools: Self::tools(c, grants),
            card,
        })
    }
}

/// One step as the panel draws it: its mark, its words' weight and colour, struck through when
/// skipped, and "Needs you" under it when it waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepLine {
    /// The plan's mark (`StepMark`), with its words for a screen reader.
    pub mark: PlanStep,
    pub strong: bool,
    pub dim: bool,
    pub struck: bool,
    pub needs_you: Option<String>,
}

/// The Card as the panel draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLines {
    pub eyebrow: String,
    pub title: String,
    /// Its lines, or "no actions yet".
    pub lines: Vec<String>,
    pub confirmed: bool,
    /// "A draft until you approve it in the conversation.", while it isn't confirmed.
    pub until: Option<String>,
}

/// `SetupShapePanel`'s words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeLines {
    pub eyebrow: String,
    pub heading: Option<String>,
    /// Nothing made yet: what will show here.
    pub empty: Option<String>,
    /// "Plan · 2 of 4", and each step.
    pub plan: Option<(String, Vec<StepLine>)>,
    /// "Tools", each vendor's row, and "No taf sees your sign-ins.".
    pub tools: Option<(String, Vec<ToolLine>, String)>,
    pub card: Option<CardLines>,
}

/// A vendor's row (`SetupShapePanel.tools`): its name, its state in words and tone ("ok",
/// "amber" or "no"), the tools it gives once connected, and planque's why when it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolLine {
    pub vendor: String,
    pub status: String,
    pub tone: &'static str,
    pub actions: Option<String>,
    pub why: Option<String>,
}

/// `SetupShapePanel.mark`.
fn mark(state: StepState) -> &'static str {
    match state {
        StepState::Done => "done",
        StepState::Failed => "failed",
        StepState::NeedsYou | StepState::Now => "active",
        StepState::ToDo | StepState::Skipped => "pending",
    }
}

/// `SetupShapePanel.body`.
pub fn lines(w: &WordBook, shape: &SetupShape) -> Result<ShapeLines, WordsError> {
    let plan = if shape.steps.is_empty() {
        None
    } else {
        let done = shape
            .steps
            .iter()
            .filter(|s| s.state == StepState::Done)
            .count();
        let progress = w.get(
            "coach.plan.progress",
            &[
                ("done", &done.to_string()),
                ("total", &shape.steps.len().to_string()),
            ],
        )?;
        let steps = shape
            .steps
            .iter()
            .map(|s| {
                let status = mark(s.state);
                Ok(StepLine {
                    mark: crate::coach_lines::plan_step(w, status, &s.label)?,
                    strong: matches!(s.state, StepState::NeedsYou | StepState::Now),
                    dim: matches!(s.state, StepState::ToDo | StepState::Skipped),
                    struck: s.state == StepState::Skipped,
                    needs_you: if s.state == StepState::NeedsYou {
                        Some(w.line("needs_you.title")?)
                    } else {
                        None
                    },
                })
            })
            .collect::<Result<_, WordsError>>()?;
        Some((progress, steps))
    };
    let tools = if shape.tools.is_empty() {
        None
    } else {
        let rows = shape
            .tools
            .iter()
            .map(|t| {
                let (key, tone) = match &t.state {
                    ToolState::Connected => ("connect.status.connected", "ok"),
                    ToolState::SignedIn => ("coach.answer.signed_in", "amber"),
                    ToolState::Waiting => ("chat.waiting_for_you", "amber"),
                    ToolState::Failed(_) => ("coach.shape.not_connected", "no"),
                };
                Ok(ToolLine {
                    vendor: t.vendor.clone(),
                    status: w.line(key)?,
                    tone,
                    actions: (!t.actions.is_empty()).then(|| t.actions.join(", ")),
                    why: match &t.state {
                        ToolState::Failed(why) => why.clone(),
                        _ => None,
                    },
                })
            })
            .collect::<Result<Vec<_>, WordsError>>()?;
        Some((
            w.line("coach.tools_eyebrow")?,
            rows,
            w.line("connect.sign_ins_kept_sealed_no")?,
        ))
    };
    let card = match &shape.card {
        Some(c) => Some(CardLines {
            eyebrow: w.line(if c.confirmed {
                "card.card_confirmed_kiff"
            } else {
                "card.card_draft_kiff"
            })?,
            title: c.title.clone(),
            // Said once on one screen: on the card, where the yes is.
            lines: if c.open && !c.confirmed {
                vec![]
            } else if c.lines.is_empty() {
                vec![w.line("card.no_actions_short")?]
            } else {
                c.lines.clone()
            },
            confirmed: c.confirmed,
            until: if c.confirmed {
                None
            } else {
                Some(w.line("coach.shape.draft_until_approved")?)
            },
        }),
        None => None,
    };
    Ok(ShapeLines {
        eyebrow: w.line("coach.shape.taking_shape")?,
        heading: shape.name.clone().or(shape.title.clone()),
        empty: if shape.is_empty() {
            Some(w.line("billing.conversation_goes_plan_tools_being")?)
        } else {
            None
        },
        plan,
        tools,
        card,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::Grant;
    use serde_json::json;

    fn book() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    fn at(s: &str) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().into()
    }

    fn conv(messages: serde_json::Value, components: serde_json::Value) -> Conversation {
        let mut c = Conversation::default();
        let t = SetupThread::read(
            &serde_json::to_vec(&json!({"messages": messages, "components": components})).unwrap(),
        )
        .unwrap();
        c.took(t, at("2026-10-16T13:00:00Z"));
        c
    }

    fn card(id: &str, seq: i64, component: serde_json::Value) -> serde_json::Value {
        json!({"at": format!("2026-10-16T12:00:{:02}.000Z", seq), "session": "s", "run": "r",
               "seq": seq, "component": component, "key": format!("s#{id}")})
    }

    fn plan() -> serde_json::Value {
        card(
            "plan",
            1,
            json!({"type": "steps", "id": "plan", "title": "Set up Refunds", "steps": [
                {"label": "Connect Stripe", "status": "done"},
                {"label": "Approve the Card", "status": "active"},
                {"label": "Try it", "status": "pending"},
                {"label": "Old idea", "status": "skipped"}]}),
        )
    }

    fn approval() -> serde_json::Value {
        card(
            "card",
            5,
            json!({"type": "approval", "id": "card", "title": "Refunds' Card",
                   "draft": "drf_1", "waits": "owner"}),
        )
    }

    /// Attack: Coach draws a card again for the same connection, the taf is then set up, and "Taking shape" counts both: "1 of 2"
    /// for good on a taf that's ready. The four ways it goes, as the other apps have them.
    #[test]
    fn a_card_drawn_again_is_one_step() {
        let one = |id: &str, seq: i64, answer: Option<&str>| {
            let mut c = card(
                id,
                seq,
                json!({"type": "approval", "id": id, "grant": "g1", "waits": "owner"}),
            );
            if let Some(a) = answer {
                c["answer"] = json!({"state": "answered", "words": "x", "answer": a, "at": "2026-10-16T12:01:00.000Z"});
            }
            c
        };
        let w = book();
        for (first, second, steps, waits) in [
            (None, None, vec![StepState::NeedsYou], Some("again")),
            (None, Some("approved"), vec![StepState::Done], None),
            (
                Some("declined"),
                Some("approved"),
                vec![StepState::Done],
                None,
            ),
            (
                Some("approved"),
                None,
                vec![StepState::Done, StepState::NeedsYou],
                Some("again"),
            ),
        ] {
            let c = conv(
                json!([]),
                json!([one("first", 5, first), one("again", 9, second)]),
            );
            let shape = SetupShape::new(&w, &c).unwrap();
            let states: Vec<_> = shape.steps.iter().map(|s| s.state).collect();
            assert_eq!(states, steps, "{first:?} {second:?}");
            assert_eq!(
                waiting(&c).map(|s| s.component.id.as_str()),
                waits,
                "{first:?} {second:?}"
            );
        }
    }

    /// Attack: a parent's chat as it stood. The morning's sign-in ran out and a newer one took its place, the questions were answered,
    /// and only the taf's Card waits: the panel said "0 of 3", "Approve the connection" twice, and Google Calendar as not connected
    /// beside itself, connected. After the yes it still said that something waits.
    #[test]
    fn what_ran_out_or_was_answered_waits_for_nobody() {
        let w = book();
        let ran_out = |again: bool| {
            let mut c = json!({"type": "approval", "id": "old", "grant": "g_old", "waits": "owner",
                "ended": {"at": "2026-10-16T12:00:09Z", "words": "This request is no longer open."}});
            if again {
                c["ended"]["again"] = json!({"words": {"button": "Ask again"}, "ask": "Ask me again to connect Google Calendar."});
            }
            card("old", 2, c)
        };
        let mut asked = card(
            "q",
            1,
            json!({"type": "questions", "id": "q", "text": "Which mails are the school's?", "questions": []}),
        );
        asked["answer"] = json!({"state": "answered", "words": "Those of the school", "answer": "{}", "at": "2026-10-16T12:00:01.500Z"});
        let mut signed_in = card(
            "new",
            5,
            json!({"type": "approval", "id": "new", "grant": "g_new", "service": "Google Calendar"}),
        );
        signed_in["answer"] = json!({"state": "answered", "words": "x", "answer": "approved", "at": "2026-10-16T12:00:06.000Z"});
        let mut the_card = approval();
        let grants = crate::connections::Grant::read_all(
            br#"{"grants":[
                {"id":"g_old","status":"failed","text":"t","digest":"d","events":[],"vendor":"Google Calendar","request":{"server":"s","agent":"a","tools":[]}},
                {"id":"g_new","status":"connected","text":"t","digest":"d","events":[],"vendor":"Google Calendar","request":{"server":"s","agent":"a","tools":[]}}]}"#,
        )
        .unwrap();
        let chat = |the_card: &serde_json::Value, again: bool| {
            let mut c = conv(
                json!([]),
                json!([asked, ran_out(again), signed_in, the_card]),
            );
            let draft = json!({"id": "drf_1", "agent_id": "a", "status": "draft", "version": "1", "label": "School dates",
                "cards": [{"lines": ["Add an event"]}]});
            c.took_draft(
                "drf_1",
                Ok(crate::drafts::AgentDraft::read(draft.to_string().as_bytes()).unwrap()),
            );
            c
        };
        let c = chat(&the_card, false);
        let shape = SetupShape::with_grants(&w, &c, &grants).unwrap();
        let steps: Vec<_> = shape
            .steps
            .iter()
            .map(|s| (s.label.as_str(), s.state))
            .collect();
        assert_eq!(
            steps,
            [
                ("Which mails are the school's?", StepState::Done),
                ("Approve Google Calendar", StepState::Done),
                ("School dates' Card", StepState::NeedsYou),
            ]
        );
        assert_eq!(shape.tools.len(), 1, "{:?}", shape.tools);
        assert_eq!(shape.tools[0].state, ToolState::Connected);
        assert_eq!(waiting(&c).unwrap().component.id, "card");
        // Its yes given: nothing waits, and nothing says so.
        the_card["answer"] = json!({"state": "answered", "words": "x", "answer": "approved", "at": "2026-10-16T12:01:00.000Z"});
        let c = chat(&the_card, false);
        assert!(waiting(&c).is_none());
        let shape = SetupShape::with_grants(&w, &c, &grants).unwrap();
        assert!(shape.steps.iter().all(|s| s.state == StepState::Done));
        // One that ran out with nothing after it keeps its place, with no "Needs you": it's asked anew by its own button.
        let c = chat(&the_card, true);
        assert!(waiting(&c).is_none());
        let shape = SetupShape::with_grants(&w, &c, &grants).unwrap();
        assert_eq!(shape.steps[1].state, StepState::Skipped);
        assert_eq!(shape.tools.len(), 2);
    }

    /// Attack: a card stood for an hour, its person is back and presses here and there every five seconds, and each press
    /// puts the read off again: their phone's yes is never heard.
    #[test]
    fn a_press_brings_the_next_read_nearer_and_never_puts_it_off() {
        let secs = std::time::Duration::from_secs;
        let (mut now, mut at) = (0, 290);
        while now < at && now < 600 {
            if sooner(secs(at - now)) {
                at = now + waits_again(0).as_secs();
            }
            now += 5;
        }
        assert_eq!(at, 20);
        assert!(!sooner(secs(20)) && !sooner(secs(0)) && sooner(secs(21)));
    }

    #[test]
    fn a_waiting_approval_names_the_grant_still_to_read() {
        let list = |id: &str| {
            Grant::read_list(
                json!([{"id": id, "status": "pending", "text": "Opens kiff.dev.", "digest": "d",
                        "request": {"server": "https://site.example", "agent": "a1", "tools": []},
                        "events": []}])
                .to_string()
                .as_bytes(),
            )
            .unwrap()
        };
        let asked = |grant: serde_json::Value| {
            conv(
                json!([]),
                json!([card(
                    "ask",
                    1,
                    json!({"type": "approval", "id": "ask", "grant": grant,
                                             "waits": "owner"})
                )]),
            )
        };
        // Coach asked after the read: the list has another grant, or none.
        let mut c = asked(json!("g2"));
        assert_eq!(grant_unread(&c), Some("g2"));
        c.grants = Some(list("g1"));
        assert_eq!(grant_unread(&c), Some("g2"));
        // Read: nothing more to read.
        c.grants = Some(list("g2"));
        assert_eq!(grant_unread(&c), None);
        // A taf with no app names none, and with nothing waiting there's none to read.
        assert_eq!(grant_unread(&asked(json!(null))), None);
        assert_eq!(grant_unread(&asked(json!(" "))), None);
        assert_eq!(grant_unread(&conv(json!([]), json!([]))), None);
    }

    /// Attack: somebody signs in to an app by one click, and planque lists it with no tools; Coach chooses them and shows the
    /// card. The list held here is the one from before, so the card says that this computer can't approve, for good.
    #[test]
    fn a_card_that_comes_is_never_drawn_over_an_older_reading_of_its_request() {
        let list = |tools: serde_json::Value| {
            Grant::read_list(
                json!([{"id": "g1", "status": "pending", "signed_in": true, "text": "Opens the shop.", "digest": "d",
                        "request": {"server": "https://shop.example", "agent": "a1", "tools": tools}, "events": []},
                       {"id": "other", "status": "connected", "text": "Mail.", "digest": "d",
                        "request": {"server": "https://mail.example", "agent": "a1", "tools": []}, "events": []}])
                .to_string()
                .as_bytes(),
            )
            .unwrap()
        };
        let (old, new) = (list(json!([])), list(json!([{"tool": "list_charges"}])));
        let thread = |id: Option<&str>, version: &str| {
            let cards: Vec<_> = id
                .map(|id| {
                    card(
                        id,
                        1,
                        json!({"type": "approval", "id": id, "grant": "g1", "draft": "d_1",
                                 "draft_version": version, "waits": "owner"}),
                    )
                })
                .into_iter()
                .collect();
            conv(json!([]), json!(cards)).thread
        };
        let now = chrono::Utc::now();
        let holds = |c: &Conversation| {
            let held = c.grants.as_ref().unwrap();
            assert!(held.iter().any(|g| g.id == "other"), "only its own goes");
            held.iter().find(|g| g.id == "g1").cloned()
        };
        let mut c = Conversation::default();
        c.took(thread(None, "v1"), now);
        c.took_grants(old.clone(), c.waits_for());
        // The card comes: the older reading goes, and it's read for.
        c.took(thread(Some("ask"), "v1"), now);
        assert!(holds(&c).is_none());
        assert_eq!(grant_unread(&c), Some("g1"));
        // A read that began before the card came brings the older one too.
        c.took_grants(old.clone(), None);
        assert_eq!(grant_unread(&c), Some("g1"));
        // One that began since is kept, and the same card read again changes nothing.
        c.took_grants(new.clone(), c.waits_for());
        c.took(thread(Some("ask"), "v1"), now);
        assert_eq!(holds(&c).unwrap().request.tools, new[0].request.tools);
        assert_eq!(grant_unread(&c), None);
        // Another draft over it, or another card, is another request.
        c.took(thread(Some("ask"), "v2"), now);
        assert_eq!(grant_unread(&c), Some("g1"));
        c.took_grants(new.clone(), c.waits_for());
        c.took(thread(Some("ask2"), "v2"), now);
        assert_eq!(grant_unread(&c), Some("g1"));
        // Coach opened with the card there already: the first list is kept, though it was asked for before the chat came.
        let mut opened = Conversation::default();
        opened.took(thread(Some("ask"), "v1"), now);
        opened.took_grants(new, None);
        assert_eq!(grant_unread(&opened), None);
    }

    #[test]
    fn nothing_made_yet_says_what_will_show() {
        let w = book();
        let s = SetupShape::new(&w, &Conversation::default()).unwrap();
        assert!(s.is_empty());
        let l = lines(&w, &s).unwrap();
        assert_eq!(l.eyebrow, "Taking shape");
        assert_eq!(l.heading, None);
        assert!(l.empty.unwrap().starts_with("As the conversation goes"));
        assert_eq!(l.plan, None);
    }

    #[test]
    fn the_plan_with_its_step_at_work_waiting_for_the_owner() {
        let w = book();
        let c = conv(json!([]), json!([plan(), approval()]));
        assert_eq!(waiting(&c).unwrap().component.id, "card");
        let s = SetupShape::new(&w, &c).unwrap();
        assert_eq!(s.title.as_deref(), Some("Set up Refunds"));
        let states: Vec<StepState> = s.steps.iter().map(|s| s.state).collect();
        assert_eq!(
            states,
            [
                StepState::Done,
                StepState::NeedsYou,
                StepState::ToDo,
                StepState::Skipped
            ]
        );
        let l = lines(&w, &s).unwrap();
        assert_eq!(l.heading.as_deref(), Some("Set up Refunds"));
        let (progress, steps) = l.plan.unwrap();
        assert_eq!(progress, "Plan · 1 of 4");
        assert_eq!(steps[1].needs_you.as_deref(), Some("Needs you"));
        assert!(steps[1].strong && !steps[1].dim);
        assert_eq!(steps[1].mark.status, "active");
        assert!(steps[3].struck && steps[3].dim);
        assert_eq!(steps[3].mark.status, "pending");
        // No Card read: none drawn.
        assert_eq!(l.card, None);
    }

    #[test]
    fn with_no_plan_what_coach_asked_and_where_each_stands() {
        let w = book();
        let c = conv(
            json!([{"id": "o", "at": "2026-10-16T12:00:30.000Z", "from": "owner",
                    "kind": "message", "text": "live", "session": "s"}]),
            json!([
                card(
                    "mode",
                    2,
                    json!({"type": "confirm", "id": "mode", "text": "Test or live?",
                    "options": [{"value": "live", "label": "Live"}], "waits": "owner"})
                ),
                card(
                    "sign",
                    3,
                    json!({"type": "sign_in", "id": "sign", "service": "Stripe", "waits": "owner"})
                ),
                approval(),
            ]),
        );
        let s = SetupShape::new(&w, &c).unwrap();
        let got: Vec<(String, StepState)> =
            s.steps.iter().map(|s| (s.label.clone(), s.state)).collect();
        assert_eq!(
            got,
            [
                // Written past: the conversation went on without it.
                ("Test or live?".to_string(), StepState::Skipped),
                ("Sign in at Stripe".to_string(), StepState::ToDo),
                ("Approve the connection".to_string(), StepState::NeedsYou),
            ]
        );
    }

    #[test]
    fn the_card_kiff_drafted_and_the_name_once_handed_over() {
        let w = book();
        let mut c = conv(
            json!([]),
            json!([
                plan(),
                approval(),
                card(
                    "done",
                    9,
                    json!({"type": "result", "id": "done",
                "text": "Ready.", "taf": {"agent": "refunds-x", "name": "Refunds"}})
                )
            ]),
        );
        let draft = |status: &str| {
            crate::drafts::AgentDraft::read(
                json!({"id": "drf_1", "agent_id": "a", "status": status, "version": "1",
                       "label": "Refunds", "cards": [{"lines": ["Refund up to €5 each"]}]})
                .to_string()
                .as_bytes(),
            )
            .unwrap()
        };
        c.took_draft("drf_1", Ok(draft("draft")));
        let s = SetupShape::new(&w, &c).unwrap();
        assert_eq!(s.name.as_deref(), Some("Refunds"));
        let l = lines(&w, &s).unwrap();
        assert_eq!(l.heading.as_deref(), Some("Refunds"));
        let card = l.card.unwrap();
        assert_eq!(card.eyebrow, "Card · draft · by KIFF");
        assert_eq!(card.title, "Refunds' Card");
        assert!(
            card.lines.is_empty(),
            "its approval waits beside it and says them: once on one screen"
        );
        assert!(card.until.is_some());
        // The approval answered here: nothing beside it says them any more.
        let mut answered = c.clone();
        let asked = waiting(&answered).unwrap().card_ref();
        answered.answered.insert(asked);
        let card = lines(&w, &SetupShape::new(&w, &answered).unwrap())
            .unwrap()
            .card
            .unwrap();
        assert_eq!(card.lines, ["Refund up to €5 each"]);
        c.took_draft("drf_1", Ok(draft("confirmed")));
        let card = lines(&w, &SetupShape::new(&w, &c).unwrap())
            .unwrap()
            .card
            .unwrap();
        assert_eq!(card.eyebrow, "Card · confirmed by KIFF");
        // Attack: the taf took its key and has done its job, and beside it stands "A draft until you approve it".
        c.took_draft("drf_1", Ok(draft("claimed")));
        let lines_of = |c: &Conversation| {
            lines(&w, &SetupShape::new(&w, c).unwrap())
                .unwrap()
                .card
                .unwrap()
        };
        let card = lines_of(&c);
        assert!(card.confirmed && card.until.is_none());
        assert_eq!(card.until, None);
    }

    #[test]
    fn every_shipped_language_has_the_panels_words() {
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            let c = conv(json!([]), json!([plan(), approval()]));
            lines(&w, &SetupShape::new(&w, &c).unwrap()).unwrap();
            lines(&w, &SetupShape::default()).unwrap();
        }
    }

    #[test]
    fn the_tools_it_connects_come_from_planques_grants_each_once() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let approval = |id: &str, seq: i64, grant: &str| {
            card(
                id,
                seq,
                json!({"type": "approval", "id": id, "grant": grant}),
            )
        };
        let c = conv(
            serde_json::json!([]),
            serde_json::json!([
                approval("a1", 1, "g1"),
                approval("a2", 2, "g2"),
                approval("a3", 3, "g1"),
                approval("a4", 4, "g3"),
                approval("a5", 5, "gone")
            ]),
        );
        let grants = crate::connections::Grant::read_all(
            br#"{"grants":[
                {"id":"g1","status":"connected","text":"t","digest":"d","events":[],"vendor":"Stripe","request":{"server":"s","agent":"a","tools":[{"tool":"refund","name":"kiff__stripe_refund","title":"Refund a payment"},{"tool":"look","name":"connector_5c73d9811"}]}},
                {"id":"g2","status":"listed","text":"t","digest":"d","events":[],"vendor":"Gmail","request":{"server":"s","agent":"a","tools":[{"tool":"send"}]}},
                {"id":"g3","status":"failed","text":"t","digest":"d","events":[],"status_words":"Shopify refused the sign-in","vendor":"Shopify","request":{"server":"s","agent":"a","tools":[]}}]}"#,
        )
        .unwrap();
        let shape = SetupShape::with_grants(&w, &c, &grants).unwrap();
        // In the order the cards came, each once; a grant planque doesn't list isn't drawn.
        let l = lines(&w, &shape).unwrap().tools.unwrap();
        assert_eq!(l.0, "Tools");
        assert_eq!(l.2, "No taf sees your sign-ins.");
        let rows: Vec<_> =
            l.1.iter()
                .map(|r| (r.vendor.as_str(), r.status.as_str(), r.tone))
                .collect();
        assert_eq!(
            rows,
            [
                ("Stripe", "Connected", "ok"),
                ("Gmail", "Signed in", "amber"),
                ("Shopify", "Not connected", "no")
            ]
        );
        // Its tools only once connected; planque's why only when it failed.
        assert_eq!(l.1[0].actions.as_deref(), Some("Refund a payment"));
        assert_eq!(l.1[1].actions, None);
        assert_eq!(l.1[2].why.as_deref(), Some("Shopify refused the sign-in"));
        // With no grants read, no tools, as before.
        assert!(SetupShape::new(&w, &c).unwrap().tools.is_empty());
    }

    /// Attack: a yes failed, Coach asked for the same calendar anew and it worked, and "Not connected" stood beside it for good.
    #[test]
    fn a_connection_that_failed_is_history_once_another_or_the_card_took_its_place() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let ask = |id: &str, seq: i64, grant: &str| {
            card(
                id,
                seq,
                json!({"type": "approval", "id": id, "grant": grant}),
            )
        };
        let grants = |second: &str| {
            crate::connections::Grant::read_all(
                json!({"grants": [
                    {"id": "g1", "status": "failed", "text": "t", "digest": "d", "events": [], "vendor": "Google Calendar", "request": {"server": "s", "agent": "a", "tools": []}},
                    {"id": second, "status": "connected", "text": "t", "digest": "d", "events": [], "vendor": "Google Calendar", "request": {"server": "s", "agent": "a", "tools": []}},
                    {"id": "g3", "status": "connected", "text": "t", "digest": "d", "events": [], "vendor": "Gmail", "request": {"server": "s", "agent": "a", "tools": []}}
                ]})
                .to_string()
                .as_bytes(),
            )
            .unwrap()
        };
        let ids = |cards: Vec<serde_json::Value>, second: &str| -> Vec<String> {
            let c = conv(json!([]), json!(cards));
            let shape = SetupShape::with_grants(&w, &c, &grants(second)).unwrap();
            shape.tools.iter().map(|t| t.id.clone()).collect()
        };
        // Alone, it's said; another app's request changes nothing; one for the same app takes its place, and never an earlier one.
        assert_eq!(ids(vec![ask("a1", 1, "g1")], "g2"), ["g1"]);
        assert_eq!(
            ids(vec![ask("a1", 1, "g1"), ask("a2", 2, "g3")], "g2"),
            ["g1", "g3"]
        );
        assert_eq!(
            ids(vec![ask("a1", 1, "g1"), ask("a2", 2, "g2")], "g2"),
            ["g2"]
        );
        assert_eq!(
            ids(vec![ask("a1", 1, "g2"), ask("a2", 2, "g1")], "g2"),
            ["g2", "g1"]
        );
        // The taf's Card: while it waits, what failed is still said; with its yes it's history, the new connection listed or not.
        let its_card = |answer: Option<&str>| {
            let mut v = card(
                "a2",
                2,
                json!({"type": "approval", "id": "a2", "grant": "unlisted", "draft": "d1"}),
            );
            if let Some(a) = answer {
                v["answer"] = json!({"state": "answered", "words": "x", "answer": a, "at": "2026-10-16T12:01:00.000Z"});
            }
            v
        };
        assert_eq!(ids(vec![ask("a1", 1, "g1"), its_card(None)], "g2"), ["g1"]);
        assert!(ids(vec![ask("a1", 1, "g1"), its_card(Some("approved"))], "g2").is_empty());
        assert_eq!(
            ids(vec![ask("a1", 1, "g1"), its_card(Some("declined"))], "g2"),
            ["g1"]
        );
        // And what waits: three hours after the yes to the Card, "Needs you" still stood over the request that had failed.
        let waits = |cards: Vec<serde_json::Value>| {
            let c = conv(json!([]), json!(cards));
            waiting(&c).map(|s| s.component.id.clone())
        };
        assert_eq!(waits(vec![ask("a1", 1, "g1")]).as_deref(), Some("a1"));
        assert_eq!(
            waits(vec![ask("a1", 1, "g1"), its_card(None)]).as_deref(),
            Some("a2")
        );
        assert_eq!(
            waits(vec![ask("a1", 1, "g1"), its_card(Some("approved"))]),
            None
        );
        // One asked for after that yes is new, and waits.
        assert_eq!(
            waits(vec![
                ask("a1", 1, "g1"),
                its_card(Some("approved")),
                ask("a3", 3, "g3")
            ])
            .as_deref(),
            Some("a3")
        );
    }
}
