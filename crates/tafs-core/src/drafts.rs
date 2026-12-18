//! KIFF's draft of a taf's Card (`KIFFClient.AgentDraft`, `DraftCard`), as an approval card in
//! Coach names it (`component.draft`): read as the session with `GET /v1/me/agent-drafts/{id}`
//! (`draft(id:)`), never confirmed here (confirming is signed, on the phone). Each Card's lines
//! are KIFF's own when it sends them, else the app's words for its grants and totals
//! (`DraftCard.lines(alike:)`). Decoded as strictly as Swift's synthesized `Decodable`: a field of
//! another shape fails the read, one that's missing or null is none.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::card::Window;
use crate::coach::{array_if, bool_if, field, int_if, object, strings, text, text_if, Read};
use crate::held::{name as tool_name, tool_words};
use crate::money::Money;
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
    /// The kinds the person may sign the grant as, in KIFF's order (`kind_choices`, kiff/cloud
    /// `kindChoices`): served beside the class and the floor, never worked out here from them.
    /// Text items only; none when KIFF serves none or another shape.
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
    /// The Cards it retires, by id.
    pub retires: Option<Vec<String>>,
    /// The held call it was made from (`allow-draft`), when KIFF says.
    pub from_hold: Option<String>,
    /// A Card it retires whose terms only KIFF's lines can word was sent without them (`words_missing`).
    pub retires_unworded: bool,
    /// What its owner reads, by category (KIFF's `category_lines` on the draft, design/card-lines.md;
    /// a top-level `lines` is no longer read, as KIFF no longer sends it): each
    /// line's group, category and served words. Empty from a draft with none, or none that reads:
    /// it's then drawn from its Cards as before.
    pub may_do: Vec<MayDoLine>,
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
            words,
        })
    };
    // One line that doesn't read and none are kept: never a list with a permission missing.
    list.iter()
        .map(read)
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

impl DraftCard {
    /// Its terms include one only KIFF's lines can word: a grant that opens a category (`opens`: money, delete…), is
    /// limited to listed values (`resources`), or carries a purchase rule (`purchase`).
    pub fn needs_kiff_words(&self) -> bool {
        self.grants.as_deref().unwrap_or_default().iter().any(|g| {
            g.opens.as_ref().is_some_and(|o| !o.is_empty()) || g.resources.is_some() || g.purchase
        })
    }

    /// KIFF sent its own lines for it, at least one with words: lines that are all blank are none.
    pub fn kiff_worded(&self) -> bool {
        self.kiff_lines
            .as_ref()
            .is_some_and(|l| l.iter().any(|line| !line.trim().is_empty()))
    }

    fn unworded(&self) -> bool {
        self.needs_kiff_words() && !self.kiff_worded()
    }
}

impl AgentDraft {
    /// `AgentDraft.wordsMissing`, as the Mac's and the iPad's: a Card, the Card in force it revises, or a Card it
    /// retires, whose terms only KIFF's lines can word (`DraftCard::needs_kiff_words`), sent without them. This app's
    /// own lines can't word those terms, so drawn from them the Card would read as less than it allows. Such a draft
    /// is never drawn (`DraftCard::lines` says so instead) or signed (`Act::confirm_draft`, `Act::allow_from_now_on`).
    pub fn words_missing(&self) -> bool {
        let cards = self.cards.as_deref().unwrap_or_default();
        self.retires_unworded
            || cards.iter().any(|c| c.unworded())
            || cards
                .iter()
                .any(|c| c.current.as_deref().is_some_and(DraftCard::unworded))
    }
}

fn money(minor: i64, unit: Option<&str>, scale: Option<i64>) -> Money {
    // `KIFFMapping.money`: a unit's scale as declared, or none. A scale no amount can have
    // reads as the bare number rather than a wrong figure.
    u32::try_from(scale.unwrap_or(0))
        .ok()
        .and_then(|s| Money::new(minor, unit, s))
        .or_else(|| Money::new(minor, None, 0))
        .expect("a bare number is always an amount")
}

/// `KIFFMapping.isSum`.
fn is_sum(quantity: &str) -> bool {
    quantity.to_lowercase().starts_with("sum(")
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
        kind_choices: field(o, "kind_choices").and_then(Value::as_array).map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .collect()
        }),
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
        // `array_if` takes an `Fn`, so the flag is a `Cell` set from inside it.
        let retires_unworded = std::cell::Cell::new(false);
        let retires = array_if(o, "retires", |r| {
            let r = object(r)?;
            if let Some(c) = field(r, "current") {
                let t = terms(object(c)?)?;
                if t.needs_kiff_words() && !t.kiff_worded() {
                    retires_unworded.set(true);
                }
            }
            text(r, "id")
        })?;
        Ok(AgentDraft {
            retires,
            retires_unworded: retires_unworded.get(),
            from_hold,
            id: text(o, "id")?,
            agent_id: text(o, "agent_id")?,
            status: text(o, "status")?,
            version: text(o, "version")?,
            reason: text_if(o, "reason")?,
            cards: array_if(o, "cards", draft_card)?,
            no_tools: bool_if(o, "no_tools")?,
            label: text_if(o, "label")?,
            may_do: may_do_lines(o.get("category_lines")),
        })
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

    /// `cardLines`: each Card's lines, two grants that read alike adding their action.
    pub fn card_lines(&self, w: &WordBook) -> Result<Vec<Vec<String>>, WordsError> {
        let all = self.cards.as_deref().unwrap_or_default();
        let grants: Vec<Grant> = all
            .iter()
            .flat_map(|c| c.grants.clone().unwrap_or_default())
            .collect();
        let alike = alike(&grants);
        all.iter().map(|c| c.lines(w, &alike)).collect()
    }

    /// `lines`: every Card's lines in one list.
    pub fn lines(&self, w: &WordBook) -> Result<Vec<String>, WordsError> {
        Ok(self.card_lines(w)?.into_iter().flatten().collect())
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

/// `DraftCard.alike`: the names, ignoring case, that more than one of these grants reads as.
pub fn alike(grants: &[Grant]) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut twice = HashSet::new();
    for g in grants {
        let name = tool_name(&g.action, g.title.as_deref()).to_lowercase();
        if !seen.insert(name.clone()) {
            twice.insert(name);
        }
    }
    twice
}

impl DraftCard {
    /// `asksPastLimits`: past a limit, the call asks the owner first.
    pub fn asks_past_limits(&self) -> bool {
        self.on_exceed.as_deref() == Some("owner")
    }

    /// `lines(alike:)`: KIFF's own lines when sent; else each action by its title with its caps,
    /// then each total in its own window.
    pub fn lines(&self, w: &WordBook, alike: &HashSet<String>) -> Result<Vec<String>, WordsError> {
        if self.kiff_worded() {
            return Ok(self.kiff_lines.clone().unwrap_or_default());
        }
        // Terms only KIFF can word, sent without its lines: said, never drawn from this app's own lines, which would
        // read as less than the Card allows (`AgentDraft::words_missing`). Every screen draws through here.
        if self.needs_kiff_words() {
            return Ok(vec![w.line("approval.card_words_missing")?]);
        }
        let mut out = Vec::new();
        for g in self.grants.as_deref().unwrap_or_default() {
            let name = tool_name(&g.action, g.title.as_deref());
            let caps = g
                .per_action_max
                .as_deref()
                .unwrap_or_default()
                .iter()
                .map(|cap| {
                    let amount = if is_sum(&cap.quantity) {
                        money(cap.max, cap.unit.as_deref(), cap.scale).formatted(w)?
                    } else {
                        cap.max.to_string()
                    };
                    w.get("card.line.up_to_each", &[("amount", &amount)])
                })
                .collect::<Result<Vec<_>, _>>()?;
            let action = if alike.contains(&name.to_lowercase()) {
                format!("{name} · {}", tool_words(&g.action))
            } else {
                name
            };
            let more = if self.asks_past_limits() {
                w.line("card.line.more_asks")?
            } else {
                String::new()
            };
            out.push(if caps.is_empty() {
                action
            } else {
                format!("{action}: {}{more}", caps.join(", "))
            });
        }
        let then = if self.asks_past_limits() {
            w.line("card.line.then_asks")?
        } else {
            String::new()
        };
        for a in self.aggregates.as_deref().unwrap_or_default() {
            // KIFF's own window, exactly: never a lifetime or hourly total read as a day's.
            let window = Window::new(w, &a.window, None, None)?;
            if is_sum(&a.quantity) {
                let sum_label = if window.raw == "calendar_day" {
                    w.get("card.window.in_total_window", &[("window", &window.label)])?
                } else {
                    window.label.clone()
                };
                out.push(format!(
                    "{} {sum_label}{then}",
                    money(a.limit, a.unit.as_deref(), a.scale).formatted(w)?
                ));
            } else if self.asks_past_limits() && a.limit == 0 {
                out.push(w.line("card.held.each_call_asks")?);
            } else {
                out.push(w.count(
                    "card.line.calls_in_window",
                    a.limit,
                    &[("window", &window.label), ("then", &then)],
                )?);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let one = r#"{"id":"setup-reads-g1","grants":[{"action":"stripe_get_balance","tool_class":"irreversible","kind_floor":"read","kind_choices":["read","irreversible","delete"],"kind_unknown":true}],"lines":["Setup may read Stripe"]}"#;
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

    /// `words_missing`, as the Mac's and the iPad's: a Card whose grant opens a category, is limited to listed values or
    /// carries a purchase rule, sent without KIFF's own lines (or with blank ones), can't be worded here: it's never
    /// drawn from this app's lines or signed. KIFF's lines, or a grant with none of those, read as before. The Card in
    /// force it revises, and a Card it retires, count too.
    #[test]
    fn a_card_only_kiff_can_word_needs_kiffs_lines() {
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
        let worded = r#"[{"lines":["Sends a payment: asks you first"],"grants":[{"action":"send","opens":[{"class":"money"}]}]}]"#;
        assert!(!read(worded).words_missing(), "KIFF's lines word it");
        let plain = r#"[{"grants":[{"action":"list"},{"action":"send","opens":[]}]}]"#;
        assert!(!read(plain).words_missing(), "nothing only KIFF can word");
        let revises = r#"[{"lines":["New"],"grants":[{"action":"list"}],"current":{"id":"c1","grants":[{"action":"send","opens":[{"class":"money"}]}]}}]"#;
        assert!(
            read(revises).words_missing(),
            "the Card in force it revises, unworded"
        );
        assert!(!read("[]").words_missing());
        let retired = r#"{"id":"d","agent_id":"a","status":"draft","version":"v1","cards":[],"retires":[{"id":"m9","current":{"grants":[{"action":"send","opens":[{"class":"money"}]}]}}]}"#;
        assert!(
            AgentDraft::read(retired.as_bytes())
                .unwrap()
                .words_missing(),
            "a Card it retires"
        );
        // Drawn, it says KIFF's words are missing, never this app's own lines.
        let w = words("en");
        let said = w.line("approval.card_words_missing").unwrap();
        assert_eq!(read(opens).lines(&w).unwrap(), vec![said]);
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
    fn kiffs_own_lines_win_and_past_limits_asks() {
        let w = words("en");
        let own = r#"{"id":"d","agent_id":"a","status":"confirmed","version":"1",
            "cards":[{"lines":["Refund up to €50"],"grants":[{"action":"x"}]}]}"#;
        let d = AgentDraft::read(own.as_bytes()).unwrap();
        assert!(d.confirmed() && d.signed());
        assert_eq!(d.lines(&w).unwrap(), vec!["Refund up to €50"]);
        let asks = r#"{"id":"d","agent_id":"a","status":"claimed","version":"1","cards":[{
            "on_exceed":"owner",
            "grants":[{"action":"pay","title":"Pay","per_action_max":[{"quantity":"count","max":3}]}],
            "aggregates":[{"quantity":"count","limit":0,"window":"calendar_day"},
                          {"quantity":"count","limit":5,"window":"rolling_1h"}]}]}"#;
        let d = AgentDraft::read(asks.as_bytes()).unwrap();
        assert!(d.signed() && !d.confirmed());
        assert_eq!(
            d.lines(&w).unwrap(),
            vec![
                "Pay: up to 3 each; more asks you first",
                "Each call asks you first",
                "5 calls in any hour, then it asks you",
            ]
        );
    }

    #[test]
    fn two_grants_that_read_alike_add_their_action() {
        let w = words("en");
        let body = r#"{"id":"d","agent_id":"a","status":"draft","version":"1","cards":[
            {"grants":[{"action":"stripe__write_refunds","title":"Write Stripe API data"}]},
            {"grants":[{"action":"stripe__write_customers","title":"write stripe api data"}]}]}"#;
        let d = AgentDraft::read(body.as_bytes()).unwrap();
        assert_eq!(
            d.card_lines(&w).unwrap(),
            vec![
                vec!["Write Stripe API data · write refunds"],
                vec!["write stripe api data · write customers"],
            ]
        );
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
}
