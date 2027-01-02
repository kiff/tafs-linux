//! KIFF's draft of a taf's Card (`KIFFClient.AgentDraft`, `DraftCard`), as an approval card in
//! Coach names it (`component.draft`): read as the session with `GET /v1/me/agent-drafts/{id}`
//! (`draft(id:)`), never confirmed here (confirming is signed, on the phone). Each Card's lines
//! are KIFF's own; a Card with terms and none of KIFF's lines is refused before it's drawn ("KIFF's
//! words for this Card are missing"), never worded here. Decoded as strictly as Swift's synthesized `Decodable`: a field of
//! another shape fails the read, one that's missing or null is none.

use serde_json::{Map, Value};

use crate::coach::{array_if, bool_if, field, int_if, object, strings, text, text_if, Read};
use crate::signed::Unsigned;
use crate::words::{WordBook, WordsError};

/// `draft(id:)`'s path.
pub fn draft_path(id: &str) -> String {
    format!("/v1/me/agent-drafts/{}", crate::access::escaped(id))
}

/// `draft(id:)` as the session: a read, never one KIFF takes only signed.
pub fn draft_read(id: &str) -> Option<Unsigned> {
    Unsigned::new("GET", draft_path(id), Vec::new())
}

/// The same read from a computer whose own key gives the yes, which draws Coach's line on the card (`?coach=1`). One that sends
/// its person to the phone doesn't ask for it: the phone reads and signs its own.
pub fn draft_read_with_coach(id: &str) -> Option<Unsigned> {
    Unsigned::new("GET", format!("{}?coach=1", draft_path(id)), Vec::new())
}

/// The draft with the person's kinds written in, as the session (`draftPicked`): `GET
/// …/agent-drafts/{id}?kind=<action>:<kind>`, once for each pick, in the actions' order. Its
/// Cards' "You said…" lines and each Card's `kinds_said` are what a confirm with these picks is
/// held to. None with no picks: that's the plain read.
pub fn draft_picked_read(
    id: &str,
    picks: &std::collections::BTreeMap<String, crate::tool_kinds::ToolKind>,
) -> Option<Unsigned> {
    if picks.is_empty() {
        return None;
    }
    let query = picks
        .iter()
        .map(|(a, k)| format!("kind={}", query_part(&format!("{a}:{}", k.wire()))))
        .collect::<Vec<_>>()
        .join("&");
    Unsigned::new("GET", format!("{}?{query}", draft_path(id)), Vec::new())
}

/// KIFF's preview of Setup's read Card for a connection's re-ask (cloud's `previewSetupReads`):
/// the unsigned `GET /v1/me/setup-reads/preview?grant=<grant>&tool=<name>…`, every tool the re-ask
/// names, form-encoded. It issues nothing. No `kind`: this computer signs no pick, so it reads
/// the Card as the approve without picks would issue it. None with no
/// tools or more than KIFF takes (10).
pub fn setup_reads_preview(grant: &str, tools: &[String]) -> Option<Unsigned> {
    if grant.is_empty() || tools.is_empty() || tools.len() > 10 {
        return None;
    }
    let query = std::iter::once(format!("grant={}", query_part(grant)))
        .chain(tools.iter().map(|t| format!("tool={}", query_part(t))))
        .collect::<Vec<_>>()
        .join("&");
    Unsigned::new(
        "GET",
        format!("/v1/me/setup-reads/preview?{query}"),
        Vec::new(),
    )
}

/// Setup's read Card for `grant` (`setup-reads-<grant>`) as KIFF's preview answers it: the Card
/// itself, or the Card of that id in its `cards`. None when it isn't one, or is another Card.
pub fn setup_reads_card(body: &[u8], grant: &str) -> Option<DraftCard> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let id = format!("setup-reads-{grant}");
    let card = match v.get("cards") {
        Some(Value::Array(cs)) => cs
            .iter()
            .find(|c| c.get("id").and_then(Value::as_str) == Some(id.as_str()))?,
        Some(_) => return None,
        None => &v,
    };
    draft_card(card)
        .ok()
        .filter(|c| c.card_id.as_deref() == Some(id.as_str()))
}

/// A query value as a form encodes it: unreserved characters as they are, a space as `+`, and
/// every other byte as `%XX`.
fn query_part(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `DraftCard.Grant.PerAction`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerAction {
    pub quantity: String,
    pub max: i64,
    pub unit: Option<String>,
    pub scale: Option<i64>,
}

/// `DraftCard.Grant.Resources`: what a grant may act on, only these values of one parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resources {
    pub parameter: String,
    pub values: Option<Vec<String>>,
}

/// `DraftCard.Grant`: one action, its title and its caps; and its other terms, kept so a draft
/// can be compared with the Card in force (`allow::matches`): its scope, the states it applies
/// in, and the owner's other answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub action: String,
    pub title: Option<String>,
    pub per_action_max: Option<Vec<PerAction>>,
    pub resources: Option<Resources>,
    pub entity_states: Option<Vec<String>>,
    pub next_steps: Option<Vec<String>>,
    /// What it opens (KIFF's openings), read so "Allow this from now on" compares each as a term.
    pub opens: Option<Vec<Opening>>,
    /// It carries a purchase rule (`purchase`), which only KIFF's lines can word.
    pub purchase: bool,
    /// KIFF's kind for the tool (`tool_class`), the kind the grant signs when it isn't the class
    /// (`kind`), the least strict kind the person may pick (`kind_floor`), whether review covers
    /// the tool (`kind_known`), and whether no rule knows it (`kind_unknown`): what this taf may
    /// do, by kind (`tool_kinds`). Read leniently, never failing the draft: text only as text, and
    /// known or unknown only as a JSON true.
    pub tool_class: Option<String>,
    pub kind: Option<String>,
    pub kind_floor: Option<String>,
    pub kind_known: bool,
    pub kind_unknown: bool,
    /// The kinds KIFF lets the person sign the grant as (`kind_choices`, kiff/cloud
    /// `handlers/kind_choices.go`), in KIFF's order: served beside the class and the floor, one
    /// rule with what KIFF issues, never worked out here from them. None when KIFF serves none,
    /// or a list of another shape: then nothing is offered.
    pub kind_choices: Option<Vec<String>>,
    /// What KIFF does with the grant's calls on this Card (`gate`, kiff/cloud
    /// `handlers/card_gate.go`): `none`, `closed`, `asks`, `limits`, `open` or `unknown`; KIFF's
    /// own words for the values an opening holds for (`gate_when`); `access` when only the calls
    /// that may hand out access get the gate (`gate_why`), and what the tool's other calls get
    /// (`gate_else`); `guard` when a `limits` gate's only count is KIFF's daily safety limit
    /// (`gate_limit`). Served, never worked out here, and read leniently as the kind fields are.
    pub gate: Option<String>,
    pub gate_when: Option<String>,
    pub gate_why: Option<String>,
    pub gate_else: Option<String>,
    pub gate_limit: Option<String>,
    /// `person_read` when the person's own signed "it only reads" is why a `limits` gate runs the
    /// calls within the Card's count (`gate_from`, kiff/cloud `gateFrom`): served beside
    /// `gate: limits` alone, never worked out here.
    pub gate_from: Option<String>,
}

/// `DraftCard.Grant.Opening`: what a grant opens, a class (`money`, `delete`…), or a category
/// only for one argument's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub class: String,
    pub argument: Option<String>,
    pub value: Option<String>,
}

/// `DraftCard.Aggregate`: a total over a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate {
    pub quantity: String,
    pub limit: i64,
    pub window: String,
    pub unit: Option<String>,
    pub scale: Option<i64>,
    /// What the total counts (attempts or effects; KIFF's default when left out), and the
    /// parameter it's kept for each value of, when it's per item.
    pub measure: Option<String>,
    pub per: Option<String>,
}

/// `DraftCard`: its lines, and every term `allow::matches` compares with the Card in force.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DraftCard {
    pub grants: Option<Vec<Grant>>,
    pub aggregates: Option<Vec<Aggregate>>,
    pub on_exceed: Option<String>,
    /// KIFF's own words for the Card (`lines`), shown as they come.
    pub kiff_lines: Option<Vec<String>>,
    /// A revision draft's Card: the id of the Card in force it revises, and that Card's terms
    /// now (`current`: only its terms are read there).
    pub revises: Option<String>,
    pub current: Option<Box<DraftCard>>,
    /// Read only on a revision's `current` (its `id`, when KIFF sends it): the Card in force those
    /// terms describe, which must be the one `revises` names (`allow::matches`). None on every
    /// other Card, and from a KIFF that doesn't send it. Never a draft Card's own id.
    pub in_force_id: Option<String>,
    /// KIFF says the Card it revises keeps its full terms.
    pub unchanged: Option<bool>,
    /// Who holds it, where it applies, and when it starts and ends, as KIFF writes them.
    pub subject: Option<String>,
    pub subjects: Option<Vec<String>>,
    pub domain: Option<String>,
    pub environment: Option<String>,
    pub location: Option<String>,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
    /// A draft's alone: how long a hold waits, and a revocation.
    pub hold_expiry: Option<String>,
    pub revoked_at: Option<String>,
    /// A draft Card's own id, as the draft will issue it (`id`), and KIFF's digest of the lines the
    /// person read for their kinds (`kinds_said`), on a draft read with their picks written in
    /// (`draft_picked_read`): what a confirm with those picks carries, by this id. Read leniently,
    /// never failing the draft, and never on a revision's `current`.
    pub card_id: Option<String>,
    pub kinds_said: Option<String>,
}

/// `AgentDraft`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDraft {
    pub id: String,
    pub agent_id: String,
    /// draft, confirming, confirmed, rolling_back, failed, discarding, discarded, claimed.
    pub status: String,
    pub version: String,
    pub reason: Option<String>,
    pub cards: Option<Vec<DraftCard>>,
    /// An agent that holds no tools: Setup.
    pub no_tools: Option<bool>,
    /// The name it was submitted with, such as the taf's.
    pub label: Option<String>,
    /// What the taf is for (`job`), the assistant's words. The draft's version holds it, so whoever signs it signs these words
    /// too. None on most drafts.
    pub job: Option<String>,
    /// KIFF's own title for the draft (`card_title`), with the job quoted after the name where it has one.
    pub served_title: Option<String>,
    /// The Cards it retires, by id.
    pub retires: Option<Vec<String>>,
    /// The held call it was made from (`allow-draft`), when KIFF says.
    pub from_hold: Option<String>,
    /// What its owner reads, by category (KIFF's `category_lines` on the draft, design/card-lines.md;
    /// a top-level `lines` is no longer read, as KIFF no longer sends it): each
    /// line's group, category and served words. Empty from a draft with none, or none that reads:
    /// it's then drawn from its Cards as before.
    pub may_do: Vec<MayDoLine>,
    /// The apps its one approval connects too, as planque stated them when it was drafted (`connections`); empty for a draft
    /// whose apps are approved by themselves. One that doesn't read leaves the draft unread.
    pub connections: Vec<JobConnection>,
    /// Coach's own tools, which a yes to this draft would give too (`coach`, read with `?coach=1`). None where KIFF offers none,
    /// or where any part of the list can't be read: then nothing of it is drawn, and no yes names it.
    pub coach: Option<CoachOffer>,
}

/// Coach's own tools beside a job, as KIFF says them in the person's language. The yes names `digest`, the whole list's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachOffer {
    pub digest: String,
    /// The one line that stands on the card.
    pub line: String,
    pub goes_ahead: Vec<CoachTool>,
    pub asks_first: Vec<CoachTool>,
}

/// One of them. `limit` is KIFF's own sentence on how often a day, and what happens past it: there for each one that goes ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachTool {
    pub name: String,
    pub does: String,
    pub limit: Option<String>,
}

impl CoachOffer {
    /// Whole or not at all: a tool with no name, no words or no limit is one that nobody can say yes to, and the digest is of
    /// the whole list.
    fn read(v: Option<&Value>) -> Option<CoachOffer> {
        let o = v?.as_object()?;
        let said = |o: &serde_json::Map<String, Value>, key: &str| {
            o.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
        };
        let tools = |key: &str, limited: bool| {
            o.get(key)?
                .as_array()?
                .iter()
                .map(|t| {
                    let t = t.as_object()?;
                    let limit = said(t, "limit");
                    (limit.is_some() || !limited).then_some(CoachTool {
                        name: said(t, "name")?,
                        does: said(t, "does")?,
                        limit,
                    })
                })
                .collect::<Option<Vec<_>>>()
        };
        let offer = CoachOffer {
            digest: said(o, "digest")?,
            line: said(o, "line")?,
            goes_ahead: tools("goes_ahead", true)?,
            asks_first: tools("asks_first", false)?,
        };
        (!offer.goes_ahead.is_empty() || !offer.asks_first.is_empty()).then_some(offer)
    }
}

/// How one of a draft's Cards is shown (`AgentDraft::shown`), with KIFF's own lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardShown {
    /// Its new Cards, together.
    New(Vec<String>),
    /// A Card in force that it changes: as it is, and as it will be.
    Changes {
        now: Vec<String>,
        after: Vec<String>,
    },
    /// Issued again as it is.
    Unchanged(Vec<String>),
}

/// What stands over a draft's lines (`AgentDraft::heading`). One that quotes the job is drawn as it's written, never in capitals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub text: String,
    pub quotes_job: bool,
}

/// An app a draft's one approval connects: planque's request, at the digest the draft holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobConnection {
    pub grant: String,
    pub digest: String,
}

/// One of the four groups a draft's lines go in, in the order the approval draws them
/// (design/card-lines-apple-mockup): Goes ahead, Asks you first, Hands to you, Can't.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MayDoGroup {
    GoesAhead,
    AsksFirst,
    HandsToYou,
    Cant,
}

impl MayDoGroup {
    /// The approval's order.
    pub const ORDER: [MayDoGroup; 4] = [
        MayDoGroup::GoesAhead,
        MayDoGroup::AsksFirst,
        MayDoGroup::HandsToYou,
        MayDoGroup::Cant,
    ];

    /// KIFF's id for it, as served; none for any other.
    pub fn of(id: &str) -> Option<MayDoGroup> {
        Some(match id {
            "goes_ahead" => MayDoGroup::GoesAhead,
            "asks_first" => MayDoGroup::AsksFirst,
            "hands_to_you" => MayDoGroup::HandsToYou,
            "cant" => MayDoGroup::Cant,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            MayDoGroup::GoesAhead => "goes_ahead",
            MayDoGroup::AsksFirst => "asks_first",
            MayDoGroup::HandsToYou => "hands_to_you",
            MayDoGroup::Cant => "cant",
        }
    }
}

/// A draft's line: its group, KIFF's category id, and KIFF's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayDoLine {
    pub group: MayDoGroup,
    pub category: String,
    pub words: String,
    /// KIFF says that it stands under Details, on the same card (`folded`).
    pub folded: bool,
    /// The line's own terms, where KIFF lists them beside it (a Card that buys): exactly its words, in order. None: the line
    /// is one.
    pub terms: Vec<MayDoTerm>,
    /// KIFF says it stands above Approve, on the face of a new taf's card (`in_sight`): what it does by itself that moves
    /// money, sends, deletes or can't be undone, and its figure. KIFF decides it from the tool's class; nothing here does.
    pub in_sight: bool,
}

/// One term of a line that says several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayDoTerm {
    pub words: String,
    /// KIFF's mark, kept only on how it buys (`fills_in`): it stands under Details, on the same card and word for word.
    pub folded: bool,
    /// KIFF says this term stands above Approve (`in_sight`), as a line can.
    pub in_sight: bool,
}

/// A line's terms (`terms [{kind, words, folded}]`), only where together they're `line` word for word, as KIFF joins them. The
/// line is what's signed, so it's never cut here: terms that say anything else are none, and it's drawn whole. Only how it buys
/// (`fills_in`) may fold: a figure, a total, a way to pay, a shop, an address or what asks stays in sight whatever its mark.
fn line_terms(v: Option<&Value>, line: &str) -> Vec<MayDoTerm> {
    let Some(list) = v.and_then(Value::as_array) else {
        return vec![];
    };
    let read: Vec<MayDoTerm> = list
        .iter()
        .filter_map(|t| {
            let words = crate::held::visible(t.get("words")?.as_str()?)
                .trim()
                .to_string();
            shows(&words).then(|| MayDoTerm {
                folded: t.get("kind").and_then(Value::as_str) == Some("fills_in")
                    && t.get("folded").and_then(Value::as_bool) == Some(true),
                in_sight: t.get("in_sight").and_then(Value::as_bool) == Some(true),
                words,
            })
        })
        .collect();
    let joined: Vec<&str> = read.iter().map(|t| t.words.as_str()).collect();
    if joined.join(" · ") == line {
        read
    } else {
        vec![]
    }
}

/// A draft's `category_lines`, read whole or not at all: if one line has a group KIFF doesn't name, no
/// category or no words, none is kept, and the approval draws the Cards' lines instead, so no
/// permission is ever left unread (as on the phones). The draft still reads; anything that isn't a
/// list is none. KIFF's words lose their direction characters and are drawn as plain text.
pub fn may_do_lines(v: Option<&Value>) -> Vec<MayDoLine> {
    let Some(list) = v.and_then(Value::as_array) else {
        return vec![];
    };
    let read = |l: &Value| {
        let o = l.as_object()?;
        let group = MayDoGroup::of(o.get("group")?.as_str()?)?;
        let category = o.get("category")?.as_str()?.trim().to_string();
        let words = crate::held::visible(o.get("words")?.as_str()?)
            .trim()
            .to_string();
        (!category.is_empty() && !words.is_empty()).then_some(MayDoLine {
            group,
            category,
            folded: o.get("folded").and_then(Value::as_bool) == Some(true),
            terms: line_terms(o.get("terms"), &words),
            in_sight: o.get("in_sight").and_then(Value::as_bool) == Some(true),
            words,
        })
    };
    // One line that doesn't read and none are kept: never a list with a permission missing.
    list.iter()
        .map(read)
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// What stands above Approve on a new taf's card (the one-sentence approval): each line KIFF marks `in_sight`, whole, and
/// each term it marks so on a line that isn't, in KIFF's order. Only KIFF's own `true` puts one there; nothing here judges a
/// line by its words. None: the face is the sentence, the apps and Approve.
pub fn in_sight(lines: &[MayDoLine]) -> Vec<String> {
    let mut out = vec![];
    for l in lines {
        if l.in_sight {
            out.push(l.words.clone());
        } else {
            out.extend(
                l.terms
                    .iter()
                    .filter(|t| t.in_sight)
                    .map(|t| t.words.clone()),
            );
        }
    }
    out
}

/// The face of a new taf's card above Approve: KIFF's marks, or the whole card where nobody said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Face {
    /// KIFF hasn't said where the mark is due (`says_in_sight` isn't its own `true`: a change's card, or a KIFF before it): every
    /// line is drawn, as before.
    Whole,
    /// KIFF said: what it marks stands above Approve, and none is nothing that has to stay in sight.
    Marked(Vec<String>),
}

/// A draft's face (`says_in_sight` and its `category_lines`): "said, and nothing marked" is never read as "nobody said".
pub fn face(draft: &Value) -> Face {
    if draft.get("says_in_sight") == Some(&Value::Bool(true)) {
        Face::Marked(in_sight(&may_do_lines(draft.get("category_lines"))))
    } else {
        Face::Whole
    }
}

/// Whether a line of KIFF's shows something once drawn (`held::shown`).
fn shows(line: &str) -> bool {
    crate::held::shown(Some(line)).is_some()
}

impl DraftCard {
    /// It has terms to read: an action or a total. This app words none of them itself, so they read only in KIFF's
    /// lines.
    pub fn has_terms(&self) -> bool {
        !self.grants.as_deref().unwrap_or_default().is_empty()
            || !self.aggregates.as_deref().unwrap_or_default().is_empty()
    }

    /// KIFF sent its own lines for it, at least one with words once drawn: lines that are blank, or only direction
    /// marks, controls and characters that draw nothing (`held::shown`), are none (the held-shown table's B2 rows).
    pub fn kiff_worded(&self) -> bool {
        self.kiff_lines
            .as_ref()
            .is_some_and(|l| l.iter().any(|line| shows(line)))
    }

    fn unworded(&self) -> bool {
        self.has_terms() && !self.kiff_worded()
    }
}

impl AgentDraft {
    /// Whether it has anything to show: a Card, a line by category, a Card it retires, or what the taf is for. One with none draws no box:
    /// an empty "…'s Card" under "it has no Card" would say the opposite of the line above it.
    pub fn says(&self) -> bool {
        self.cards.as_ref().is_some_and(|c| !c.is_empty())
            || !self.may_do.is_empty()
            || self.retires.as_ref().is_some_and(|r| !r.is_empty())
            || self.job.is_some()
    }

    /// Something in force goes with this draft, and no line of KIFF's says what: a Card it retires has no line of its own here, since
    /// a limit that goes takes its Card along while the tool stays. KIFF's lines (`may_do`) are kept whole or not at all, so one in a
    /// form this app doesn't know leaves none. KIFF sends them until the yes is given, and one that's signed is asked for no more.
    /// A draft that connects apps (`connections`) drawn from its Cards' own lines, since none of KIFF's read (`may_do` empty):
    /// those lines name no connection, so a yes over them would connect an app its person never read. KIFF holds that the
    /// lines it serves name every connection; this computer holds only what it drew instead of them. A signed one is none.
    pub fn connects_over_card_lines(&self) -> bool {
        !self.signed() && self.may_do.is_empty() && !self.connections.is_empty()
    }

    pub fn goes_unsaid(&self) -> bool {
        !self.signed()
            && self.may_do.is_empty()
            && self.retires.as_ref().is_some_and(|r| !r.is_empty())
    }

    /// Why its sheet can't take a yes here: KIFF sent no words for a Card, it doesn't say what goes, or not one line of it would be
    /// drawn, whatever the reason. The last two are said with where it can be answered. None for one whose sheet says what's signed,
    /// and for one that's signed already.
    pub fn no_yes_here(&self, w: &WordBook) -> Result<Option<String>, WordsError> {
        let drawn = |lines: &[String]| lines.iter().any(|l| crate::held::has_words(l));
        let blank = || -> Result<bool, WordsError> {
            Ok(self.may_do.is_empty()
                && self.job.is_none()
                && !self.shown(w)?.iter().any(|c| match c {
                    CardShown::New(lines) | CardShown::Unchanged(lines) => drawn(lines),
                    CardShown::Changes { now, after } => drawn(now) || drawn(after),
                }))
        };
        Ok(if self.signed() {
            None
        } else if self.goes_unsaid() || blank()? {
            Some(w.line("coach.card_other_device")?)
        } else if self.words_missing() {
            Some(w.line("approval.card_words_missing")?)
        } else {
            None
        })
    }

    /// A Card, or the Card in force it revises, with terms (`DraftCard::has_terms`) sent without
    /// KIFF's lines. This app words no Card's terms itself, so such a draft is never drawn (`DraftCard::lines` says
    /// the words are missing instead) or signed (`Act::confirm_draft`, `Act::allow_from_now_on`).
    pub fn words_missing(&self) -> bool {
        let cards = self.cards.as_deref().unwrap_or_default();
        // A job is signed with the draft: one that can't be shown is words missing from what's signed.
        self.job.is_some() && self.title_with_job().is_none()
            || self.goes_unsaid()
            || self.connects_over_card_lines()
            || cards.iter().any(|c| c.unworded())
            || cards
                .iter()
                .any(|c| c.current.as_deref().is_some_and(DraftCard::unworded))
    }
}

fn int_of(v: &Value) -> Read<i64> {
    v.as_i64().ok_or(())
}

fn per_action(v: &Value) -> Read<PerAction> {
    let o = object(v)?;
    Ok(PerAction {
        quantity: text(o, "quantity")?,
        max: int_of(field(o, "max").ok_or(())?)?,
        unit: text_if(o, "unit")?,
        scale: int_if(o, "scale")?,
    })
}

fn grant(v: &Value) -> Read<Grant> {
    let o = object(v)?;
    let resources = match field(o, "resources") {
        Some(r) => {
            let r = object(r)?;
            Some(Resources {
                parameter: text(r, "parameter")?,
                values: array_if(r, "values", strings)?,
            })
        }
        None => None,
    };
    Ok(Grant {
        action: text(o, "action")?,
        title: text_if(o, "title")?,
        per_action_max: array_if(o, "per_action_max", per_action)?,
        resources,
        entity_states: array_if(o, "entity_states", strings)?,
        next_steps: array_if(o, "next_steps", strings)?,
        opens: array_if(o, "opens", opening)?,
        purchase: field(o, "purchase").is_some_and(|v| !v.is_null()),
        tool_class: lenient_text(o, "tool_class"),
        kind: lenient_text(o, "kind"),
        kind_floor: lenient_text(o, "kind_floor"),
        kind_known: field(o, "kind_known") == Some(&Value::Bool(true)),
        kind_unknown: field(o, "kind_unknown") == Some(&Value::Bool(true)),
        kind_choices: lenient_texts(o, "kind_choices"),
        gate: lenient_text(o, "gate"),
        gate_when: lenient_text(o, "gate_when"),
        gate_why: lenient_text(o, "gate_why"),
        gate_else: lenient_text(o, "gate_else"),
        gate_limit: lenient_text(o, "gate_limit"),
        gate_from: lenient_text(o, "gate_from"),
    })
}

/// A field's text, or none when it's missing or of another shape: what a grant may do, by kind,
/// is drawn only from what KIFF sent as it should, and never fails the draft's read.
/// A list of texts, read leniently: none when it's missing, not a list, or holds anything but
/// text, so a list of another shape never fails the draft and offers nothing.
fn lenient_texts(o: &Map<String, Value>, key: &str) -> Option<Vec<String>> {
    field(o, key)?
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(|s| s.trim().to_string()))
        .collect()
}

fn lenient_text(o: &Map<String, Value>, key: &str) -> Option<String> {
    field(o, key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn opening(v: &Value) -> Read<Opening> {
    let o = object(v)?;
    Ok(Opening {
        class: text(o, "class")?,
        argument: text_if(o, "argument")?,
        value: text_if(o, "value")?,
    })
}

fn aggregate(v: &Value) -> Read<Aggregate> {
    let o = object(v)?;
    Ok(Aggregate {
        quantity: text(o, "quantity")?,
        limit: int_of(field(o, "limit").ok_or(())?)?,
        window: text(o, "window")?,
        unit: text_if(o, "unit")?,
        scale: int_if(o, "scale")?,
        measure: text_if(o, "measure")?,
        per: text_if(o, "per")?,
    })
}

/// A Card's terms (`DraftCard.Terms`, and a `DraftCard`'s own): its grants, totals, words, who
/// holds it, where it applies and when.
fn terms(o: &Map<String, Value>) -> Read<DraftCard> {
    Ok(DraftCard {
        grants: array_if(o, "grants", grant)?,
        aggregates: array_if(o, "aggregates", aggregate)?,
        on_exceed: text_if(o, "on_exceed")?,
        kiff_lines: array_if(o, "lines", strings)?,
        subject: text_if(o, "subject")?,
        subjects: array_if(o, "subjects", strings)?,
        domain: text_if(o, "domain")?,
        environment: text_if(o, "environment")?,
        location: text_if(o, "location")?,
        valid_from: text_if(o, "valid_from")?,
        valid_until: text_if(o, "valid_until")?,
        ..DraftCard::default()
    })
}

fn draft_card(v: &Value) -> Read<DraftCard> {
    let o = object(v)?;
    let current = match field(o, "current") {
        Some(c) => {
            let c = object(c)?;
            Some(Box::new(DraftCard {
                in_force_id: text_if(c, "id")?,
                ..terms(c)?
            }))
        }
        None => None,
    };
    Ok(DraftCard {
        revises: text_if(o, "revises")?,
        current,
        unchanged: bool_if(o, "unchanged")?,
        hold_expiry: text_if(o, "hold_expiry")?,
        revoked_at: text_if(o, "revoked_at")?,
        card_id: lenient_text(o, "id"),
        kinds_said: lenient_text(o, "kinds_said"),
        ..terms(o)?
    })
}

impl AgentDraft {
    /// KIFF's answer to `draft(id:)`; none when it isn't one.
    pub fn read(body: &[u8]) -> Option<AgentDraft> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Self::read_value(&v).ok()
    }

    fn read_value(v: &Value) -> Read<AgentDraft> {
        let o = object(v)?;
        text_if(o, "claim_secret")?;
        array_if(o, "card_ids", strings)?;
        let from_hold = text_if(o, "from_hold")?;
        let retires = array_if(o, "retires", |r| {
            let r = object(r)?;
            if let Some(c) = field(r, "current") {
                terms(object(c)?)?;
            }
            text(r, "id")
        })?;
        Ok(AgentDraft {
            retires,
            from_hold,
            id: text(o, "id")?,
            agent_id: text(o, "agent_id")?,
            status: text(o, "status")?,
            version: text(o, "version")?,
            reason: text_if(o, "reason")?,
            cards: array_if(o, "cards", draft_card)?,
            no_tools: bool_if(o, "no_tools")?,
            label: text_if(o, "label")?,
            job: text_if(o, "job")?.filter(|j| !j.is_empty()),
            served_title: text_if(o, "card_title")?,
            may_do: may_do_lines(o.get("category_lines")),
            connections: array_if(o, "connections", |c| {
                let c = object(c)?;
                Ok(JobConnection {
                    grant: text(c, "grant")?,
                    digest: text(c, "digest")?,
                })
            })?
            .unwrap_or_default(),
            coach: CoachOffer::read(o.get("coach")),
        })
    }

    /// Whether approving this draft connects `g` too, as it stands now: still a draft, naming `g` at the digest its request has at planque now
    /// (the request alone, the same in every language), with a line of KIFF's for each app it connects, so what's signed is what was read. Read from KIFF's draft and
    /// never from the card's marks, which differ by the computer that asks.
    pub fn connects(&self, g: &crate::connections::Grant) -> bool {
        let said = self
            .may_do
            .iter()
            .filter(|l| l.category == "connection")
            .count();
        self.status == "draft"
            && g.digest_matches
            && said >= self.connections.len()
            && self
                .connections
                .iter()
                .any(|c| c.grant == g.id && Some(&c.digest) == g.request_digest.as_ref())
    }

    pub fn confirmed(&self) -> bool {
        self.status == "confirmed"
    }

    /// KIFF took the owner's signature for it: confirmed, or confirmed and its key claimed since.
    pub fn signed(&self) -> bool {
        self.status == "confirmed" || self.status == "claimed"
    }

    /// An agent that holds tools: Setup's own draft holds none.
    pub fn holds_tools(&self) -> bool {
        self.no_tools != Some(true)
    }

    /// `cardLines`: each Card's lines, KIFF's own (`DraftCard::lines`).
    pub fn card_lines(&self, w: &WordBook) -> Result<Vec<Vec<String>>, WordsError> {
        self.cards
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|c| c.lines(w))
            .collect()
    }

    /// `DraftCardsView.shown`: its Cards as the owner reads them. The new ones as one, where the first of them stands, since KIFF's
    /// draft has one for each tool, and five panels read as five Cards to approve; one whose lines are exactly an earlier new one's
    /// is said once, and a single line is never dropped for being said before. A changed or an unchanged Card alone, in its
    /// place, and each Card it takes away last.
    pub fn shown(&self, w: &WordBook) -> Result<Vec<CardShown>, WordsError> {
        let mut all = Vec::new();
        let mut fresh: Option<usize> = None;
        let mut said: Vec<Vec<String>> = Vec::new();
        for card in self.cards.as_deref().unwrap_or_default() {
            let lines = card.lines(w)?;
            match &card.current {
                Some(_) if card.unchanged == Some(true) => all.push(CardShown::Unchanged(lines)),
                Some(now) => all.push(CardShown::Changes {
                    now: now.lines(w)?,
                    after: lines,
                }),
                None if said.contains(&lines) => {}
                None => {
                    said.push(lines.clone());
                    match fresh.map(|i| &mut all[i]) {
                        Some(CardShown::New(together)) => together.extend(lines),
                        _ => {
                            fresh = Some(all.len());
                            all.push(CardShown::New(lines));
                        }
                    }
                }
            }
        }
        Ok(all)
    }

    /// `lines`: every Card's lines in one list.
    pub fn lines(&self, w: &WordBook) -> Result<Vec<String>, WordsError> {
        Ok(self.card_lines(w)?.into_iter().flatten().collect())
    }

    /// KIFF's title, with the job in it word for word where the draft has one. None where it shows something else than what's
    /// signed: a title without the job, or with something in it that draws nothing, breaks the line or turns the direction.
    fn title_with_job(&self) -> Option<&str> {
        let title = self.served_title.as_deref()?;
        let whole = crate::held::drawn(Some(title)).as_deref() == Some(title);
        let job = self.job.as_deref().unwrap_or("");
        (whole && title.contains(job) && (job.is_empty() || crate::held::has_words(job)))
            .then_some(title)
    }

    /// What stands over its lines where they're signed: KIFF's title, else its name.
    pub fn heading(&self, w: &WordBook) -> Result<Heading, WordsError> {
        Ok(Heading {
            text: match self.title_with_job() {
                Some(title) => title.to_string(),
                None => self.card_title(w)?,
            },
            quotes_job: self.job.is_some(),
        })
    }

    /// `cardTitle`: "Refunds assistant's Card", never its agent id.
    pub fn card_title(&self, w: &WordBook) -> Result<String, WordsError> {
        let name = self.label.as_deref().unwrap_or("").trim();
        if name.is_empty() {
            w.line("card.the_tafs_card")
        } else {
            w.get("coach.card_of", &[("owner", name)])
        }
    }
}

impl DraftCard {
    /// The lines the person reads: KIFF's own, in the reader's language (cloud's `cardwords`). A Card with terms KIFF
    /// sent no lines for says its words are missing, never this app's own wording, and is never signed
    /// (`AgentDraft::words_missing`); a Card with no terms has no lines.
    pub fn lines(&self, w: &WordBook) -> Result<Vec<String>, WordsError> {
        if self.kiff_worded() {
            return Ok(self.kiff_lines.clone().unwrap_or_default());
        }
        if self.has_terms() {
            return Ok(vec![w.line("approval.card_words_missing")?]);
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: KIFF's lines for a change don't read here, so the Versions sheet or the change's own card falls back to each
    /// Card's lines, which name no connection, and a yes connects an app its person never read. No yes here and nothing signed
    /// over the fallback; with KIFF's lines read, KIFF's own words say what connects and the yes goes; what was signed stays.
    #[test]
    fn no_yes_connects_an_app_over_the_cards_own_lines() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let read = |lines: serde_json::Value, status: &str| {
            let d = serde_json::json!({"id": "drf_1", "agent_id": "a", "status": status, "version": "v2",
                "label": "Orders", "cards": [{"lines": ["Reads an email"], "actions": ["read"]}],
                "category_lines": lines, "connections": [{"grant": "g1", "digest": "d1"}]});
            AgentDraft::read(&serde_json::to_vec(&d).unwrap()).unwrap()
        };
        let kiffs = serde_json::json!([{"group": "goes_ahead", "category": "read", "words": "Read in Outlook"},
            {"group": "goes_ahead", "category": "connection", "words": "Connects laposte.fr"}]);
        let signs = |d: &AgentDraft| crate::signed::Act::confirm_draft(d, false).is_some();
        let missing = Some(w.line("approval.card_words_missing").unwrap());
        for (form, lines) in [
            ("none", serde_json::json!([])),
            (
                "one unread",
                serde_json::json!([{"group": "later", "category": "connection", "words": "Connects laposte.fr"}]),
            ),
        ] {
            let d = read(lines, "draft");
            assert!(
                d.may_do.is_empty() && d.connects_over_card_lines(),
                "{form}"
            );
            assert!(d.words_missing() && !signs(&d), "{form}");
            assert_eq!(d.no_yes_here(&w).unwrap(), missing, "{form}");
        }
        let d = read(kiffs.clone(), "draft");
        assert!(!d.connects_over_card_lines() && !d.words_missing() && signs(&d));
        assert_eq!(d.no_yes_here(&w).unwrap(), None);
        let signed = read(serde_json::json!([]), "confirmed");
        assert!(!signed.connects_over_card_lines() && signed.no_yes_here(&w).unwrap().is_none());
    }

    /// Attack: somebody signs what the taf is for, and never read it. The words over the lines are KIFF's, with the job in them word
    /// for word; any title that shows something else leaves the draft unsigned.
    #[test]
    fn a_job_is_read_over_the_lines_or_the_draft_isnt_signed() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let job = "follow up on a customer's late deliveries";
        let read = |job: Option<&str>, title: Option<&str>| {
            let mut d = serde_json::json!({"id": "drf_1", "agent_id": "a", "status": "draft", "version": "v1",
                "label": "Deliveries", "cards": [{"lines": ["Finds an email"], "actions": ["find"]}]});
            if let Some(j) = job {
                d["job"] = j.into();
            }
            if let Some(t) = title {
                d["card_title"] = t.into();
            }
            AgentDraft::read(&serde_json::to_vec(&d).unwrap()).unwrap()
        };
        let signs = |d: &AgentDraft| crate::signed::Act::confirm_draft(d, false).is_some();
        let quoted = format!("Deliveries' Card: \u{201C}{job}\u{201D}");
        let d = read(Some(job), Some(&quoted));
        let h = d.heading(&w).unwrap();
        assert_eq!((h.text.as_str(), h.quotes_job), (quoted.as_str(), true));
        assert!(!d.words_missing() && signs(&d));
        for title in [
            None,
            Some("Deliveries' Card".to_string()),
            Some(quoted.replace("late", "all")),
            Some(quoted.replace("late", "LATE")),
            Some(quoted.replace("late", "\u{202E}late")),
            Some(quoted.replace("Card: ", "Card:\n")),
            Some(format!("{quoted}\u{200B}")),
        ] {
            let d = read(Some(job), title.as_deref());
            assert!(d.words_missing() && !signs(&d), "{title:?}");
        }
        // A job that draws nothing isn't one that was read.
        let d = read(
            Some("\u{200B}"),
            Some("Deliveries' Card: \u{201C}\u{200B}\u{201D}"),
        );
        assert!(d.words_missing() && !signs(&d));
        // Most drafts have none: KIFF's title, else the name, and the yes as before.
        for (title, says) in [
            (Some("The Card for Deliveries"), "The Card for Deliveries"),
            (Some("De\u{202E}liveries"), "Deliveries' Card"),
            (None, "Deliveries' Card"),
        ] {
            let d = read(None, title);
            let h = d.heading(&w).unwrap();
            assert_eq!((h.text.as_str(), h.quotes_job), (says, false));
            assert!(!d.words_missing() && signs(&d));
        }
    }

    /// KIFF serves a draft's lines as `category_lines`; a top-level `lines` is no longer read, as
    /// KIFF no longer sends it, so it can't stand in for the lines KIFF words.
    #[test]
    fn a_drafts_lines_are_read_from_category_lines_only() {
        let line = r#"[{"group":"goes_ahead","category":"read","words":"Looks up the payments"}]"#;
        let read = |key: &str| {
            let body = format!(
                r#"{{"id":"d","agent_id":"a","status":"draft","version":"v1","{key}":{line}}}"#
            );
            AgentDraft::read(body.as_bytes()).unwrap().may_do
        };
        assert_eq!(read("category_lines").len(), 1);
        assert_eq!(read("category_lines")[0].words, "Looks up the payments");
        assert!(read("lines").is_empty());
    }

    #[test]
    fn setups_read_card_is_previewed_for_every_tool_the_reask_names_with_no_pick() {
        let tools = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let r = setup_reads_preview("g 1", &tools(&["stripe_get_balance", "a tool/x"])).unwrap();
        assert_eq!(r.method(), "GET");
        assert_eq!(
            r.path(),
            "/v1/me/setup-reads/preview?grant=g+1&tool=stripe_get_balance&tool=a+tool%2Fx"
        );
        assert!(!r.path().contains("kind="), "this computer signs no pick");
        assert!(setup_reads_preview("g1", &[]).is_none());
        assert!(setup_reads_preview("", &tools(&["a"])).is_none());
        let eleven: Vec<String> = (0..11).map(|i| format!("t{i}")).collect();
        assert!(
            setup_reads_preview("g1", &eleven).is_none(),
            "KIFF takes 1 to 10"
        );
        assert!(setup_reads_preview("g1", &eleven[..10]).is_some());
    }

    #[test]
    fn setups_read_card_is_read_from_kiffs_preview_only_as_that_grants() {
        let one = r#"{"id":"setup-reads-g1","grants":[{"action":"stripe_get_balance","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true}],"lines":["Setup may read Stripe"]}"#;
        let c = setup_reads_card(one.as_bytes(), "g1").unwrap();
        assert_eq!(c.card_id.as_deref(), Some("setup-reads-g1"));
        assert_eq!(c.grants.as_ref().unwrap().len(), 1);
        // In a list of Cards, that grant's alone.
        let list = format!(r#"{{"cards":[{{"id":"setup-reads-g2","grants":[]}},{one}]}}"#);
        assert_eq!(setup_reads_card(list.as_bytes(), "g1"), Some(c));
        // Another grant's Card, none named, or not JSON: none.
        assert_eq!(setup_reads_card(one.as_bytes(), "g2"), None);
        assert_eq!(setup_reads_card(br#"{"grants":[]}"#, "g1"), None);
        assert_eq!(setup_reads_card(br#"{"cards":{}}"#, "g1"), None);
        assert_eq!(setup_reads_card(b"nope", "g1"), None);
    }

    fn words(lang: &str) -> WordBook {
        WordBook::load(&WordBook::default_root(), lang).unwrap()
    }

    const DRAFT: &str = r#"{
        "id": "drf_s1", "agent_id": "refunds-acme", "status": "draft", "version": "v3",
        "label": "Refunds assistant", "future_field": {"anything": 1},
        "cards": [{
            "lines": ["Refund a payment: up to €100 each", "list charges", "€1,000 in total a day", "20 calls a day"],
            "grants": [
                {"action": "stripe__create_refund", "title": "Refund a payment",
                 "per_action_max": [{"quantity": "sum(amount)", "max": 10000, "unit": "EUR", "scale": 2}]},
                {"action": "stripe__list_charges"}
            ],
            "aggregates": [
                {"quantity": "sum(amount)", "limit": 100000, "window": "calendar_day", "unit": "EUR", "scale": 2},
                {"quantity": "count", "limit": 20, "window": "calendar_day"}
            ]
        }]
    }"#;

    /// `words_missing`: a Card with terms (an action or a total) sent without KIFF's own lines (or with blank ones) is
    /// never drawn from this app's own wording or signed. The Card in force it revises, and a Card it retires, count
    /// too; a Card with no terms needs none.
    #[test]
    fn a_card_with_terms_needs_kiffs_lines() {
        const HEAD: &str = r#"{"id":"d","agent_id":"a","status":"draft","version":"v1","cards":"#;
        let read = |cards: &str| AgentDraft::read(format!("{HEAD}{cards}}}").as_bytes()).unwrap();
        let opens = r#"[{"grants":[{"action":"send","opens":[{"class":"money"}]}]}]"#;
        assert!(read(opens).words_missing(), "an opening with no KIFF lines");
        let listed =
            r#"[{"grants":[{"action":"write","resources":{"parameter":"sheet","values":["A"]}}]}]"#;
        assert!(
            read(listed).words_missing(),
            "listed values with no KIFF lines"
        );
        let buys = r#"[{"grants":[{"action":"buy","purchase":{"max":1}}]}]"#;
        assert!(
            read(buys).words_missing(),
            "a purchase rule with no KIFF lines"
        );
        let empty = r#"[{"lines":[],"grants":[{"action":"send","opens":[{"class":"delete"}]}]}]"#;
        assert!(read(empty).words_missing(), "empty KIFF lines are none");
        let blank =
            r#"[{"lines":[" "],"grants":[{"action":"send","opens":[{"class":"delete"}]}]}]"#;
        assert!(read(blank).words_missing(), "blank KIFF lines are none");
        let unseen =
            r#"[{"lines":["\u200B"],"grants":[{"action":"send","opens":[{"class":"delete"}]}]}]"#;
        assert!(
            read(unseen).words_missing(),
            "a line that draws nothing is none"
        );
        let unseen_mixed = r#"[{"lines":["\u2060\uFEFF \u00AD\u200E"],"grants":[{"action":"send","opens":[{"class":"delete"}]}]}]"#;
        assert!(
            read(unseen_mixed).words_missing(),
            "only hidden characters, spaces and a direction mark are none"
        );
        let inside = r#"[{"lines":["Sends a pay\u200Bment: asks you first"],"grants":[{"action":"send","opens":[{"class":"money"}]}]}]"#;
        assert!(
            !read(inside).words_missing(),
            "a hidden character inside words still words it"
        );
        let worded = r#"[{"lines":["Sends a payment: asks you first"],"grants":[{"action":"send","opens":[{"class":"money"}]}]}]"#;
        assert!(!read(worded).words_missing(), "KIFF's lines word it");
        let plain = r#"[{"grants":[{"action":"list"},{"action":"send","opens":[]}]}]"#;
        assert!(
            read(plain).words_missing(),
            "plain actions with no KIFF lines"
        );
        let total = r#"[{"aggregates":[{"quantity":"count","limit":20,"window":"calendar_day"}]}]"#;
        assert!(read(total).words_missing(), "a total with no KIFF lines");
        let bare = r#"[{"id":"crd_1"}]"#;
        assert!(!read(bare).words_missing(), "a Card with no terms");
        let revises = r#"[{"lines":["New"],"grants":[{"action":"list"}],"current":{"id":"c1","grants":[{"action":"list"}]}}]"#;
        assert!(
            read(revises).words_missing(),
            "the Card in force it revises, unworded"
        );
        assert!(!read("[]").words_missing());
        // Drawn, it says KIFF's words are missing, never this app's own lines.
        let w = words("en");
        let said = w.line("approval.card_words_missing").unwrap();
        assert_eq!(read(opens).lines(&w).unwrap(), vec![said.clone()]);
        assert_eq!(read(plain).lines(&w).unwrap(), vec![said]);
        assert!(read(bare).lines(&w).unwrap().is_empty());
    }

    #[test]
    fn a_draft_reads_with_its_lines_and_title() {
        let w = words("en");
        let d = AgentDraft::read(DRAFT.as_bytes()).unwrap();
        assert_eq!(d.id, "drf_s1");
        assert!(!d.confirmed() && !d.signed() && d.holds_tools());
        assert_eq!(d.card_title(&w).unwrap(), "Refunds assistant's Card");
        assert_eq!(
            d.lines(&w).unwrap(),
            vec![
                "Refund a payment: up to €100 each",
                "list charges",
                "€1,000 in total a day",
                "20 calls a day",
            ]
        );
    }

    #[test]
    fn a_cards_lines_are_kiffs_own() {
        let w = words("en");
        let own = r#"{"id":"d","agent_id":"a","status":"confirmed","version":"1",
            "cards":[{"lines":["Refund up to €50"],"on_exceed":"owner","grants":[{"action":"x","per_action_max":[{"quantity":"count","max":3}]}],
            "aggregates":[{"quantity":"count","limit":5,"window":"rolling_1h"}]}]}"#;
        let d = AgentDraft::read(own.as_bytes()).unwrap();
        assert!(d.confirmed() && d.signed());
        assert_eq!(d.lines(&w).unwrap(), vec!["Refund up to €50"]);
        assert_eq!(d.card_lines(&w).unwrap(), vec![vec!["Refund up to €50"]]);
    }

    #[test]
    fn a_title_with_no_label_is_the_tafs_card() {
        let w = words("en");
        let d = AgentDraft::read(
            br#"{"id":"d","agent_id":"a","status":"draft","version":"1","label":"  "}"#,
        )
        .unwrap();
        assert_eq!(d.card_title(&w).unwrap(), "The taf's Card");
        assert_eq!(d.lines(&w).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn a_field_of_another_shape_fails_the_read_as_swift_does() {
        // Missing what's required.
        assert!(AgentDraft::read(br#"{"id":"d","status":"draft","version":"1"}"#).is_none());
        // A number where text goes, nested or not.
        for bad in [
            r#"{"id":"d","agent_id":"a","status":"draft","version":1}"#,
            r#"{"id":"d","agent_id":"a","status":"draft","version":"1","label":3}"#,
            r#"{"id":"d","agent_id":"a","status":"draft","version":"1","cards":[{"grants":[{"title":"x"}]}]}"#,
            r#"{"id":"d","agent_id":"a","status":"draft","version":"1","cards":[{"aggregates":[{"quantity":"count","limit":"5","window":"week"}]}]}"#,
            r#"{"id":"d","agent_id":"a","status":"draft","version":"1","retires":[{"current":{}}]}"#,
            r#"{"id":"d","agent_id":"a","status":"draft","version":"1","no_tools":"yes"}"#,
        ] {
            assert!(AgentDraft::read(bad.as_bytes()).is_none(), "{bad}");
        }
        // Null is none.
        let d = AgentDraft::read(
            br#"{"id":"d","agent_id":"a","status":"draft","version":"1","cards":null,"label":null}"#,
        )
        .unwrap();
        assert_eq!(d.cards, None);
    }

    #[test]
    fn the_read_is_unsigned_and_confirming_never_is() {
        let read = draft_read("drf s/1").unwrap();
        assert_eq!(read.method(), "GET");
        assert_eq!(read.path(), "/v1/me/agent-drafts/drf%20s%2F1");
        assert!(read.body().is_empty());
        for (method, path) in [
            ("POST", "/v1/me/agent-drafts/drf_s1/confirm"),
            ("POST", "/v1/me/agent-drafts/drf_s1/trial"),
            ("POST", "/v1/me/agent-drafts"),
        ] {
            assert!(Unsigned::new(method, path.into(), vec![]).is_none());
        }
    }

    #[test]
    fn a_preview_with_the_persons_kinds_is_an_unsigned_read_of_each_pick() {
        use crate::tool_kinds::ToolKind;
        use std::collections::BTreeMap;
        assert!(draft_picked_read("drf_1", &BTreeMap::new()).is_none());
        let picks = BTreeMap::from([
            ("stripe_get_balance".to_string(), ToolKind::Read),
            ("a tool/x".to_string(), ToolKind::Read),
        ]);
        let read = draft_picked_read("drf s/1", &picks).unwrap();
        assert_eq!(read.method(), "GET");
        assert_eq!(
            read.path(),
            "/v1/me/agent-drafts/drf%20s%2F1?kind=a+tool%2Fx%3Aread&kind=stripe_get_balance%3Aread"
        );
        assert!(read.body().is_empty());
    }

    #[test]
    fn a_cards_id_and_kinds_said_are_read_leniently() {
        let d = AgentDraft::read(
            br#"{"id":"d","agent_id":"a","status":"draft","version":"1","cards":[{"id":"crd_1","kinds_said":"ks_1"},{"id":7,"kinds_said":["x"]}]}"#,
        )
        .expect("an odd id or digest never fails the draft");
        let cards = d.cards.unwrap();
        assert_eq!(cards[0].card_id.as_deref(), Some("crd_1"));
        assert_eq!(cards[0].kinds_said.as_deref(), Some("ks_1"));
        assert_eq!(
            (cards[1].card_id.as_deref(), cards[1].kinds_said.as_deref()),
            (None, None)
        );
    }

    #[test]
    fn every_shipped_language_words_the_lines() {
        for lang in crate::words::SHIPPED {
            let w = words(lang);
            let d = AgentDraft::read(DRAFT.as_bytes()).unwrap();
            assert_eq!(d.lines(&w).unwrap().len(), 4);
            assert!(!d.card_title(&w).unwrap().is_empty());
        }
    }

    /// What changes is said, and not only what will be. What goes has no Card's lines: those say it of the whole Card, tool and all.
    #[test]
    fn a_drafts_own_cards_say_what_changes() {
        let w = words("en");
        let card = |lines: &str, more: &str| {
            format!(
                r#"{{"lines":[{lines}],"grants":[{{"action":"x__read","title":"Read"}}]{more}}}"#
            )
        };
        let draft = |cards: &[String], retires: &str| {
            let body = format!(
                r#"{{"id":"d","agent_id":"a","status":"draft","version":"1","cards":[{}],"retires":[{retires}]}}"#,
                cards.join(",")
            );
            AgentDraft::read(body.as_bytes()).unwrap()
        };
        let lines = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let current = r#","revises":"m1","current":{"lines":["Finds an email","Opens a file"],"grants":[{"action":"x__read","title":"Read"}]}"#;
        let d = draft(
            &[
                card(r#""Reads a sheet","20 a day""#, ""),
                card(r#""Finds an email""#, current),
                card(r#""Reads a sheet","20 a day""#, ""),
                card(r#""Adds a row","20 a day""#, ""),
                card(
                    r#""Finds an email","Opens a file""#,
                    &format!("{current},\"unchanged\":true"),
                ),
            ],
            r#"{"id":"m2","current":{"lines":["Sends an email"],"grants":[{"action":"x__send","title":"Send"}]}},{"id":"m3"}"#,
        );
        assert_eq!(
            d.shown(&w).unwrap(),
            [
                // The new ones as one, the same Card said once, and a line said of two Cards said of both.
                CardShown::New(lines(&[
                    "Reads a sheet",
                    "20 a day",
                    "Adds a row",
                    "20 a day"
                ])),
                CardShown::Changes {
                    now: lines(&["Finds an email", "Opens a file"]),
                    after: lines(&["Finds an email"]),
                },
                CardShown::Unchanged(lines(&["Finds an email", "Opens a file"])),
            ]
        );
        assert_eq!(d.retires.as_ref().unwrap().len(), 2);
        assert!(d.words_missing(), "nobody can read what they'd lose");
    }

    /// Attack: a change that only takes something away has no Card at all, so its sheet stands empty and takes a yes; or it says that
    /// the taf can't do a thing any more of which only the limit goes. KIFF's own answers, made by its test of these lines.
    #[test]
    fn what_a_version_takes_away_is_said_by_kiff_or_nobody_is_asked() {
        let w = words("en");
        let body = |name: &str| {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/version-sheet");
            std::fs::read_to_string(format!("{dir}/{name}.json")).unwrap()
        };
        let read = |body: &str| AgentDraft::read(body.as_bytes()).unwrap();
        let said = |d: &AgentDraft| -> Vec<String> {
            crate::coach_lines::may_do_shown(&w, &d.may_do)
                .unwrap()
                .map(|m| m.groups.into_iter().flat_map(|g| g.lines).map(|l| l.words))
                .into_iter()
                .flatten()
                .collect()
        };
        let goes = body("a-figure-for-each-goes");
        let d = read(&goes);
        assert_eq!(d.cards.as_deref(), Some(&[][..]));
        assert_eq!(
            said(&d),
            ["No longer: refund charge: up to €80 each; more asks you first"]
        );
        assert!(d.shown(&w).unwrap().is_empty());
        assert!(crate::signed::Act::confirm_draft(&d, false).is_some());
        let dropped = said(&read(&body("a-tool-with-a-limit-the-look-dropped")));
        assert!(dropped.contains(&"No longer: read charge".to_string()));
        let kept = said(&read(&body("a-tool-with-a-limit-the-look-kept")));
        assert!(kept.contains(&"Stripe: as before".to_string()));
        // A kind of line that KIFF writes one day and this app doesn't know: none is kept, and there's no yes to that.
        let newer = goes.replace("\"goes_ahead\"", "\"goes_sideways\"");
        assert_ne!(newer, goes);
        for trial in [true, false] {
            assert!(crate::signed::Act::confirm_draft(&read(&newer), trial).is_none());
        }
        let elsewhere = Some(w.line("coach.card_other_device").unwrap());
        assert_eq!(read(&newer).no_yes_here(&w).unwrap(), elsewhere);
        assert_eq!(d.no_yes_here(&w).unwrap(), None);
        // One of which nothing at all would be drawn, whatever the reason; and one with a line of its Card's.
        let of = |cards: &str| {
            read(&format!(
                r#"{{"id":"d","agent_id":"a","status":"draft","version":"v","cards":{cards}}}"#
            ))
        };
        for blank in [
            "[]",
            r#"[{"id":"c"}]"#,
            r#"[{"id":"c","lines":["\u200B"]}]"#,
        ] {
            assert_eq!(of(blank).no_yes_here(&w).unwrap(), elsewhere, "{blank}");
        }
        let worded = r#"[{"lines":["Read charges"],"grants":[{"action":"x","title":"x"}]}]"#;
        assert_eq!(of(worded).no_yes_here(&w).unwrap(), None);
        let unworded = r#"[{"grants":[{"action":"x","title":"x"}]}]"#;
        assert_eq!(
            of(unworded).no_yes_here(&w).unwrap(),
            Some(w.line("approval.card_words_missing").unwrap())
        );
        // Signed already, it has no lines any more: what's left to do goes on.
        let signed = newer.replace("\"status\": \"draft\"", "\"status\": \"confirmed\"");
        assert_ne!(signed, newer);
        assert!(!read(&signed).words_missing());
        assert_eq!(read(&signed).no_yes_here(&w).unwrap(), None);
    }

    /// Attack: a card that KIFF never said anything of drawn as one with nothing to keep in sight, its lines folded behind
    /// a tap. Only KIFF's own `true` on the draft says it; without it, the whole card stands, marks or none.
    #[test]
    fn a_card_kiff_said_nothing_of_is_drawn_whole() {
        let marked = serde_json::json!([
            {"group": "goes_ahead", "category": "change", "words": "Delete something in Diary", "in_sight": true},
            {"group": "goes_ahead", "category": "read", "words": "Read in Diary"}]);
        let plain = serde_json::json!([{"group": "goes_ahead", "category": "read", "words": "Read in Diary"}]);
        let draft = |says: serde_json::Value, lines: &serde_json::Value| {
            let mut d = serde_json::json!({"category_lines": lines});
            if !says.is_null() {
                d["says_in_sight"] = says;
            }
            face(&d)
        };
        assert_eq!(
            draft(serde_json::Value::Null, &marked),
            Face::Whole,
            "nobody said, marks or not"
        );
        assert_eq!(draft(serde_json::Value::Null, &plain), Face::Whole);
        for not_kiffs in [
            serde_json::json!("true"),
            serde_json::json!(1),
            serde_json::json!(false),
        ] {
            assert_eq!(draft(not_kiffs, &plain), Face::Whole);
        }
        assert_eq!(
            draft(serde_json::json!(true), &plain),
            Face::Marked(vec![]),
            "said, and nothing to keep in sight"
        );
        assert_eq!(
            draft(serde_json::json!(true), &marked),
            Face::Marked(vec!["Delete something in Diary".into()])
        );
    }

    /// The one-sentence approval: what stands above Approve is what KIFF marks, and only that. Attack: a line that moves
    /// money by itself is left behind the tap; a line is put on the face by its words; a mark that isn't KIFF's own `true`
    /// counts.
    #[test]
    fn what_stands_above_approve_is_what_kiff_marks_in_sight() {
        let read = |v: serde_json::Value| in_sight(&may_do_lines(Some(&v)));
        // A plain card: a read, a change; nothing marked, so the face is the sentence, the apps and Approve.
        assert!(read(serde_json::json!([
            {"group": "goes_ahead", "category": "read", "words": "Read in Google Calendar and Outlook"},
            {"group": "goes_ahead", "category": "change", "words": "Add or change something in Google Calendar"},
            {"group": "cant", "category": "send", "words": "It can't send anything"}]))
        .is_empty());
        // Deletes by itself, 20 a day: its line and its figure, in KIFF's order, whatever else is there.
        assert_eq!(
            read(serde_json::json!([
                {"group": "goes_ahead", "category": "read", "words": "Read in Diary"},
                {"group": "goes_ahead", "category": "change", "words": "Delete something in Diary", "in_sight": true},
                {"group": "goes_ahead", "category": "change", "words": "20 calls a day, then it asks you", "in_sight": true}])),
            [
                "Delete something in Diary",
                "20 calls a day, then it asks you"
            ]
        );
        // Buys by itself: the one term KIFF marks, not the line around it, nor how it buys.
        let (buys, fills, week) = (
            "Buys up to €30 each",
            "it fills in the shop's pages",
            "at most €100 in any 7 days",
        );
        let line = [buys, fills, week].join(" · ");
        assert_eq!(
            read(
                serde_json::json!([{"group": "goes_ahead", "category": "money", "words": line, "terms": [
                {"kind": "buys", "words": buys, "in_sight": true},
                {"kind": "fills_in", "words": fills, "folded": true},
                {"kind": "limit", "words": week, "in_sight": true}]}])
            ),
            [buys, week]
        );
        // Only KIFF's own true: a string, a number, or nothing at all leaves the face as it is.
        for mark in [
            serde_json::json!("true"),
            serde_json::json!(1),
            serde_json::Value::Null,
        ] {
            assert!(read(serde_json::json!([{"group": "goes_ahead", "category": "money", "words": "Refunds by itself", "in_sight": mark}])).is_empty());
        }
        // One line that doesn't read and none is kept, so no line is left off the face by a half list: the Card is drawn
        // from its Cards, as before.
        assert!(read(serde_json::json!([
            {"group": "goes_ahead", "category": "money", "words": "Refunds by itself", "in_sight": true},
            {"group": "maybe", "category": "send", "words": "Not a group"}]))
        .is_empty());
    }
}
