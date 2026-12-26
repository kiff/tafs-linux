//! What a taf may do, by kind (design `coach-tool-kinds`, §2), under Coach's drafted Card: each
//! tool of KIFF's drafted grants by the kind it signs, how sure KIFF is of it, and the kinds the
//! person may pick, from KIFF's `kind_floor` up. As Android's and the iPhone's `ToolKinds`. Never
//! worked out from a tool's name here: KIFF serves the class and the floor, and checks them again
//! at issue and on every call. Nothing here changes the Card: a kind is changed only on the sheet
//! that signs it.

use std::collections::{BTreeMap, HashSet};

use crate::drafts::DraftCard;
use crate::words::{WordBook, WordsError};

/// A tool's kind as KIFF ranks them (`mandate/kind.go`), least strict first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ToolKind {
    Read,
    Write,
    Irreversible,
    Delete,
    Money,
}

impl ToolKind {
    pub const ALL: [ToolKind; 5] = [
        ToolKind::Read,
        ToolKind::Write,
        ToolKind::Irreversible,
        ToolKind::Delete,
        ToolKind::Money,
    ];

    /// KIFF's name for it, or none for any other text.
    pub fn of(wire: Option<&str>) -> Option<ToolKind> {
        Some(match wire? {
            "read" => ToolKind::Read,
            "write" => ToolKind::Write,
            "irreversible" => ToolKind::Irreversible,
            "delete" => ToolKind::Delete,
            "money" => ToolKind::Money,
            _ => return None,
        })
    }

    /// KIFF's name for it.
    pub fn wire(self) -> &'static str {
        match self {
            ToolKind::Read => "read",
            ToolKind::Write => "write",
            ToolKind::Irreversible => "irreversible",
            ToolKind::Delete => "delete",
            ToolKind::Money => "money",
        }
    }
}

/// How sure KIFF is of a tool's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sureness {
    /// KIFF says review covers the tool (`kind_known`).
    Known,
    /// No rule knows the tool: KIFF marks it `kind_unknown`, never worked out here from the floor.
    Unknown,
    /// KIFF's floor is below its class: it guessed from the name and lets the person lower it.
    Guessed,
    /// A floor at the class alone doesn't say anything was reviewed.
    Unmarked,
}

/// What KIFF does with a grant's calls on its Card, as KIFF serves it (`gate`, kiff/cloud
/// `handlers/card_gate.go`): none for a read or a change, closed where the Card doesn't open the
/// call's class, asks, limits within a count of all the Card's calls, open for an opened delete
/// nothing counts, and unknown while KIFF can't yet say whether a call hands out access.
/// `Missing` is a grant KIFF served no gate for, or one this app doesn't know: drawn as not known,
/// never a softer line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gate {
    None,
    Asks,
    Limits,
    Open,
    Closed,
    Unknown,
    Missing,
}

impl Gate {
    pub const ALL: [Gate; 7] = [
        Gate::None,
        Gate::Asks,
        Gate::Limits,
        Gate::Open,
        Gate::Closed,
        Gate::Unknown,
        Gate::Missing,
    ];

    /// The gate KIFF serves, or `Missing` for none or a value this app doesn't know.
    pub fn of(wire: Option<&str>) -> Gate {
        match wire {
            Some("none") => Gate::None,
            Some("asks") => Gate::Asks,
            Some("limits") => Gate::Limits,
            Some("open") => Gate::Open,
            Some("closed") => Gate::Closed,
            Some("unknown") => Gate::Unknown,
            _ => Gate::Missing,
        }
    }
}

/// One tool of a drafted Card, by the kind it signs: the grant's own kind, else the tool's class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolKindRow {
    pub action: String,
    pub title: String,
    pub kind: ToolKind,
    pub tool_class: ToolKind,
    pub sureness: Sureness,
    pub choices: Vec<ToolKind>,
    /// What KIFF serves for the grant's calls on its Card; `Missing` when it serves none.
    pub gate: Gate,
    /// KIFF's own words for the values an opening holds for (`gate_when`), as served.
    pub gate_when: Option<String>,
    /// Only the calls that may hand out access get `gate` (`gate_why: access`).
    pub access: bool,
    /// What the tool's other calls get with an access gate (`gate_else`); none when every call
    /// can give someone access.
    pub gate_else: Option<Gate>,
    /// The only count a `Limits` gate rests on is KIFF's daily safety limit (`gate_limit: guard`).
    pub guard_limit: bool,
    /// KIFF runs the calls within the Card's limits because the person signed that the tool only
    /// reads: `gate_from: person_read` beside a `Limits` gate for every call, as KIFF serves it.
    /// Drawn "you said it only reads", never "not known" or "asks you each time", with nothing to
    /// offer or take back. A mark beside any other gate, or one this app doesn't know, is no mark.
    pub said_reads: bool,
}

/// Every grant KIFF shows a class for, in the drafted Cards' order, each action once. A grant
/// with no class, or a class KIFF doesn't name, isn't drawn.
pub fn rows(cards: &[DraftCard]) -> Vec<ToolKindRow> {
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for g in cards
        .iter()
        .flat_map(|c| c.grants.as_deref().unwrap_or_default())
    {
        let Some(class) = ToolKind::of(g.tool_class.as_deref()) else {
            continue;
        };
        if !seen.insert(g.action.clone()) {
            continue;
        }
        let floor = ToolKind::of(g.kind_floor.as_deref()).unwrap_or(class);
        // A signed kind below KIFF's floor is one KIFF refuses: drawn at the class instead.
        let kind = ToolKind::of(g.kind.as_deref())
            .filter(|k| *k >= floor)
            .unwrap_or(class);
        let sureness = if g.kind_known {
            Sureness::Known
        } else if g.kind_unknown {
            Sureness::Unknown
        } else if floor < class {
            Sureness::Guessed
        } else {
            Sureness::Unmarked
        };
        let title = g
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(&g.action)
            .to_string();
        let access = g.gate_why.as_deref() == Some("access");
        let said_reads = g.gate_from.as_deref() == Some("person_read")
            && g.gate_why.is_none()
            && Gate::of(g.gate.as_deref()) == Gate::Limits;
        rows.push(ToolKindRow {
            action: g.action.clone(),
            title,
            kind,
            tool_class: class,
            sureness,
            choices: served(g.kind_choices.as_deref()),
            // A gate_why this app doesn't read says the gate covers only some calls, in a way not
            // drawn here: not known.
            gate: if g.gate_why.is_none() || access {
                Gate::of(g.gate.as_deref())
            } else {
                Gate::Missing
            },
            gate_when: g.gate_when.clone(),
            access,
            // No gate_else with an access gate: every call of the tool can give someone access.
            gate_else: if access {
                g.gate_else.as_deref().map(|e| Gate::of(Some(e)))
            } else {
                None
            },
            guard_limit: g.gate_limit.as_deref() == Some("guard"),
            said_reads,
        });
    }
    rows
}

/// The kinds KIFF serves for the grant (`kind_choices`), each once, in KIFF's order: a name this
/// app doesn't know isn't offered, and none served offers nothing. Never worked out here from the
/// floor and the class: KIFF's list is the one rule with what it issues (`kindBelowFloor`).
pub fn served(served: Option<&[String]>) -> Vec<ToolKind> {
    let mut out = Vec::new();
    for k in served
        .unwrap_or_default()
        .iter()
        .filter_map(|s| ToolKind::of(Some(s)))
    {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// The person's picks after picking `kind` for `action`: only a kind the row offers; picking the
/// drafted kind again takes the pick back. None when the row doesn't offer it, or there's no
/// such row: nothing changes, and nothing is ever picked for a tool KIFF didn't class.
pub fn pick(
    rows: &[ToolKindRow],
    picks: &BTreeMap<String, ToolKind>,
    action: &str,
    kind: ToolKind,
) -> Option<BTreeMap<String, ToolKind>> {
    let row = rows.iter().find(|r| r.action == action)?;
    if !row.choices.contains(&kind) {
        return None;
    }
    let mut next = picks.clone();
    if kind == row.kind {
        next.remove(action);
    } else {
        next.insert(action.to_string(), kind);
    }
    Some(next)
}

/// The rows as the person sees them now: each picked kind in place of the drafted one.
pub fn with_picks(rows: &[ToolKindRow], picks: &BTreeMap<String, ToolKind>) -> Vec<ToolKindRow> {
    rows.iter()
        .map(|r| match picks.get(&r.action) {
            Some(k) if r.choices.contains(k) => ToolKindRow {
                kind: *k,
                ..r.clone()
            },
            _ => r.clone(),
        })
        .collect()
}

/// The picks that lower a kind below what Coach drafted: each is said before the fingerprint,
/// and goes to KIFF signed as the person's (`kind_from: person`). A stricter pick lowers nothing.
pub fn lowered<'a>(
    rows: &'a [ToolKindRow],
    picks: &BTreeMap<String, ToolKind>,
) -> Vec<(&'a ToolKindRow, ToolKind)> {
    rows.iter()
        .filter_map(|r| {
            let k = *picks.get(&r.action)?;
            (r.choices.contains(&k) && k < r.kind).then_some((r, k))
        })
        .collect()
}

/// The rows by kind (a read the person signed, KIFF marking it, under its class:
/// [`ToolKindRow::filed_under`]), reads first and money last, and within a kind by what KIFF serves for their
/// calls (its gate, the values it holds for, and for an access gate what the other calls get), so
/// one heading never holds two rules: a refund that asks and a lookup that's closed are two
/// headings, and so are two asks that hold for different values.
pub fn groups(rows: &[ToolKindRow]) -> Vec<(ToolKind, Vec<&ToolKindRow>)> {
    // The guard limit splits a group only where it changes a line: a limits gate, or other calls
    // within limits.
    let key = |r: &ToolKindRow| {
        (
            r.gate_when.clone(),
            r.gate,
            r.access,
            r.gate_else,
            r.guard_limit && (r.gate == Gate::Limits || r.gate_else == Some(Gate::Limits)),
        )
    };
    let mut out = Vec::new();
    for k in ToolKind::ALL {
        for gate in Gate::ALL {
            let mut keys = Vec::new();
            let these: Vec<_> = rows
                .iter()
                .filter(|r| r.filed_under() == k && r.ordinary().0 == gate)
                .collect();
            for r in &these {
                if !keys.contains(&key(r)) {
                    keys.push(key(r));
                }
            }
            for kk in keys {
                out.push((k, these.iter().copied().filter(|r| key(r) == kk).collect()));
            }
        }
    }
    out
}

/// A kind's name on the screen.
pub fn name(w: &WordBook, kind: ToolKind) -> Result<String, WordsError> {
    w.line(match kind {
        ToolKind::Read => "may_do.kind.read",
        ToolKind::Write => "may_do.kind.change",
        ToolKind::Irreversible => "may_do.kind.irreversible",
        ToolKind::Delete => "may_do.kind.delete",
        ToolKind::Money => "may_do.category.money",
    })
}

/// How a row's ordinary calls run ([`ToolKindRow::ordinary`]), from the gate KIFF serves for them, never from the kind alone: a money
/// lookup its Card doesn't open is closed, never "asks you every time". With `gate_when`, the
/// rule holds only for the values KIFF names in its own words, and every other call is closed. A
/// gate KIFF didn't serve, or can't say yet, reads "not known", never a softer line.
pub fn rule(w: &WordBook, row: &ToolKindRow) -> Result<String, WordsError> {
    let (gate, kind) = row.ordinary();
    let rule = w.line(rule_key(gate, kind, row.guard_limit))?;
    match &row.gate_when {
        Some(when) => w.get(
            "may_do.kind.rule_when",
            &[("rule", rule.as_str()), ("when", when.as_str())],
        ),
        None => Ok(rule),
    }
}

/// One gate's rule key (vectors/card-gate.json), for the row's own gate or for what its tool's
/// other calls get.
pub fn rule_key(gate: Gate, kind: ToolKind, guard_limit: bool) -> &'static str {
    match gate {
        Gate::None => match kind {
            ToolKind::Read => "may_do.kind.read_rule",
            ToolKind::Write => "may_do.kind.change_rule",
            _ => "may_do.kind.unknown",
        },
        Gate::Closed => "may_do.kind.closed",
        Gate::Asks if kind == ToolKind::Money => "may_do.kind.asks_always",
        Gate::Asks => "may_do.kind.asks_each",
        Gate::Limits if guard_limit => "may_do.kind.opened_guard_limit",
        Gate::Limits => "may_do.kind.opened_limits",
        Gate::Open => "may_do.kind.opened_no_limit",
        Gate::Unknown | Gate::Missing => "may_do.kind.unknown",
    }
}

/// For an access gate, the line under the heading: the calls that can give someone access ask, or are closed. The heading
/// has what the tool's other calls get, and where every call can give someone access, the line says that. A gate KIFF
/// can't say yet, or one this app doesn't know, gets no asks or closed line (the heading reads not known), never a softer
/// one; what the other calls get is then said here. Empty for any other row.
pub fn access_lines(w: &WordBook, row: &ToolKindRow) -> Result<Vec<String>, WordsError> {
    if !row.access {
        return Ok(Vec::new());
    }
    let asks = match row.gate {
        Gate::Asks => "may_do.kind.access_asks",
        Gate::Closed => "may_do.kind.access_closed",
        _ => {
            let Some(other) = row.gate_else else {
                return Ok(Vec::new());
            };
            let rule = w.line(rule_key(other, row.kind, row.guard_limit))?;
            return Ok(vec![
                w.get("may_do.kind.access_else", &[("rule", rule.as_str())])?
            ]);
        }
    };
    let every = row.gate_else.is_none();
    Ok(vec![w.line(if every {
        "may_do.kind.access_every"
    } else {
        asks
    })?])
}

/// The why key under a not-known row, by the gate KIFF serves: asks says it asks each time (or,
/// on a read floor this computer offers the pick on, that its app marks it read-only), closed that
/// KIFF refuses it, unknown that KIFF can't yet say whether a call hands out access, and no gate
/// served that it isn't known. A Card that signs it a read and counts it needs no why line. By the gate of its ordinary
/// calls ([`ToolKindRow::ordinary`]): it never says that the tool asks each time where only some of its calls do.
pub fn unknown_why_key(row: &ToolKindRow, offers_reads: bool) -> Option<&'static str> {
    match row.ordinary().0 {
        Gate::Asks if offers_reads => Some("may_do.kind.unknown_why"),
        Gate::Asks => Some("may_do.kind.unknown_why_write"),
        Gate::Closed => Some("may_do.kind.unknown_why_closed_write"),
        Gate::Unknown => Some("may_do.kind.unknown_why_hands_out"),
        Gate::Missing => Some("may_do.kind.unknown_why_gate_missing"),
        Gate::None if row.ordinary().1 > ToolKind::Write => {
            Some("may_do.kind.unknown_why_gate_missing")
        }
        Gate::None | Gate::Limits | Gate::Open => None,
    }
}

/// The section as it's drawn under the drafted Card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindLines {
    /// "What this taf may do".
    pub heading: String,
    /// "1 tool KIFF doesn't know", when there are any.
    pub unknown_count: Option<String>,
    pub groups: Vec<KindGroup>,
    /// Why the person's picks were dropped: KIFF's preview for them was refused, or the Card changed.
    pub refused: Option<String>,
}

impl KindLines {
    /// KIFF knows every tool, and nothing here waits for the person: the list may stand under Details. Where it doesn't, or
    /// where they said themselves what a tool does, or their word was dropped, it stands on the card.
    pub fn all_known(&self) -> bool {
        self.unknown_count.is_none()
            && self.refused.is_none()
            && self
                .groups
                .iter()
                .flat_map(|g| &g.rows)
                .all(|r| r.sureness == Sureness::Known && !r.picked)
    }
}

/// One kind's tools: "Reads · always allowed", then each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindGroup {
    pub kind: ToolKind,
    pub heading: String,
    /// For an access gate, the lines under the heading: which calls ask or are closed, then what
    /// the others get.
    pub lines: Vec<String>,
    pub rows: Vec<KindRowLine>,
}

/// One tool: its title, how sure KIFF is ("✓ known", "? guessed", "not known"), and why, in
/// KIFF's terms, shown when the mark is tapped. An unmarked tool has neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindRowLine {
    pub action: String,
    pub title: String,
    pub sureness: Sureness,
    pub mark: Option<String>,
    pub why: Option<String>,
    /// The person said it only reads (`you_said_reads`): it stays under its class, marked so.
    pub picked: bool,
    /// "It only reads", offered on a row that `says_reads` and isn't picked, and the words said
    /// before OK keeps the pick (`you_say_reads`).
    pub say_reads: Option<(String, String)>,
    /// On a picked row, the drafted kind's name: picking it takes the pick back, as on Android.
    pub take_back: Option<String>,
}

/// The section's words for these rows, `app` naming the vendor. None when there are no rows:
/// nothing is drawn for a Card whose grants KIFF sent no class for.
pub fn lines(
    w: &WordBook,
    rows: &[ToolKindRow],
    picks: &BTreeMap<String, ToolKind>,
    app: &str,
) -> Result<Option<KindLines>, WordsError> {
    lines_in(w, rows, picks, app, true)
}

/// The section for a Card this computer can't sign a pick on: Setup's read Card on a connection's
/// re-ask, whose "It only reads" only the phone's approval key signs. No row offers it here, and
/// every unknown row just asks each time (`unknown_why_write`). The line that sends the person to
/// their phone or iPad (`unknown_why_phone`) comes back only once an Android build and an
/// iPhone/iPad build that approve a re-ask are both in customers' hands: until then it would point
/// to an approval no phone people have can give.
pub fn lines_on_phone(
    w: &WordBook,
    rows: &[ToolKindRow],
    app: &str,
) -> Result<Option<KindLines>, WordsError> {
    lines_in(w, rows, &BTreeMap::new(), app, false)
}

fn lines_in(
    w: &WordBook,
    rows: &[ToolKindRow],
    picks: &BTreeMap<String, ToolKind>,
    app: &str,
    here: bool,
) -> Result<Option<KindLines>, WordsError> {
    if rows.is_empty() {
        return Ok(None);
    }
    let unknown = rows
        .iter()
        .filter(|r| r.sureness == Sureness::Unknown)
        .count() as i64;
    let unknown_count = if unknown > 0 {
        Some(w.count("may_do.kind.unknown_count", unknown, &[])?)
    } else {
        None
    };
    let mut out = Vec::new();
    for (kind, these) in groups(rows) {
        // Each group's heading is the rule KIFF serves for its calls, and for an access gate the
        // lines under it.
        let heading = format!("{} · {}", name(w, kind)?, rule(w, these[0])?);
        let lines = access_lines(w, these[0])?;
        let rows = these
            .into_iter()
            .map(|r| {
                let picked =
                    here && r.says_reads() && picks.get(&r.action) == Some(&ToolKind::Read);
                let not_known = r.sureness == Sureness::Unknown || r.gate_not_known();
                let (mark, why) = match r.sureness {
                    // Picked here, or already signed: KIFF serves that the person's read is why its
                    // calls run within the Card's limits (`gate_from`), so the row says so, on a
                    // re-ask's card too, and offers nothing to pick or take back.
                    _ if picked || r.said_reads => {
                        (Some(w.line("may_do.kind.you_said_reads")?), None)
                    }
                    // A tool KIFF doesn't know, or one KIFF served no gate for or can't say yet:
                    // not known, and why by the gate KIFF serves. "{app} marks it as read-only:
                    // you can say so" only on a row this computer offers it on (`says_reads`, the
                    // phones' `mayBeSaidToRead`, and `here`): else it just asks each time, a
                    // re-ask's card included (`lines_on_phone`).
                    _ if not_known => (
                        Some(w.line("may_do.kind.unknown")?),
                        unknown_why_key(r, here && r.says_reads())
                            .map(|k| w.get(k, &[("app", app)]))
                            .transpose()?,
                    ),
                    Sureness::Known => (
                        Some(format!("✓ {}", w.line("may_do.kind.known")?)),
                        Some(w.get("may_do.kind.known_why", &[("app", app)])?),
                    ),
                    Sureness::Guessed => (
                        Some(format!("? {}", w.line("may_do.kind.guessed")?)),
                        Some(w.line("may_do.kind.guessed_why")?),
                    ),
                    Sureness::Unknown | Sureness::Unmarked => (None, None),
                };
                Ok(KindRowLine {
                    action: r.action.clone(),
                    title: r.title.clone(),
                    sureness: if not_known && !picked {
                        Sureness::Unknown
                    } else {
                        r.sureness
                    },
                    mark,
                    why,
                    picked,
                    say_reads: if here && r.says_reads() && !picked && !r.said_reads {
                        Some((
                            w.line("may_do.kind.say_reads")?,
                            w.get("may_do.kind.you_say_reads", &[("tool", &r.title)])?,
                        ))
                    } else {
                        None
                    },
                    take_back: if picked { Some(name(w, r.kind)?) } else { None },
                })
            })
            .collect::<Result<_, WordsError>>()?;
        out.push(KindGroup {
            kind,
            heading,
            lines,
            rows,
        });
    }
    Ok(Some(KindLines {
        heading: w.line("may_do.heading")?,
        unknown_count,
        groups: out,
        refused: None,
    }))
}

impl ToolKindRow {
    /// The gate and the kind of the tool's ordinary calls, which its heading says (vectors/card-gate.json): where only the
    /// calls that let somebody in ask, or are closed, `gate` is theirs and `gate_else` is the others'. None there is a plain
    /// change for a class above one. A heading never says that a call asks when it runs.
    pub fn ordinary(&self) -> (Gate, ToolKind) {
        match (self.access, self.gate, self.gate_else) {
            (true, Gate::Asks | Gate::Closed, Some(Gate::None)) if self.kind > ToolKind::Write => {
                (Gate::None, ToolKind::Write)
            }
            (true, Gate::Asks | Gate::Closed, Some(other)) => (other, self.kind),
            _ => (self.gate, self.kind),
        }
    }

    /// The kind whose heading the row goes under: its kind, except a read the person signed that
    /// KIFF marks ([`ToolKindRow::said_reads`]), which goes under its class, as KIFF classes the
    /// tool: the heading's rule is still true there, and the mark names the person's word.
    pub fn filed_under(&self) -> ToolKind {
        if self.said_reads {
            self.tool_class
        } else {
            self.ordinary().1
        }
    }

    /// KIFF served no gate, or can't say yet whether a call hands out access: the row is marked
    /// not known and says why.
    pub fn gate_not_known(&self) -> bool {
        // `none` on a kind stricter than a change also reads not known (`rule_key`): the row
        // says so too, never a heading over rows that don't.
        matches!(self.gate, Gate::Unknown | Gate::Missing)
            || (self.gate == Gate::None && self.kind > ToolKind::Write)
    }

    /// KIFF doesn't know the tool and its app marks it read-only (`kind_floor: read` above a read
    /// class, with KIFF's `kind_unknown` mark): the one row the person may say only reads, as on
    /// Android and the iPhone. Never one whose Card already signs it a read: saying so again would
    /// change nothing.
    pub fn says_reads(&self) -> bool {
        self.sureness == Sureness::Unknown
            && self.choices.first() == Some(&ToolKind::Read)
            && self.tool_class > ToolKind::Read
            && self.kind > ToolKind::Read
    }
}

/// The person's pick on the approval: "It only reads", and only on a row that `says_reads`. None
/// for any other row or kind: nothing changes, and nothing is ever picked that KIFF wouldn't take.
pub fn say_reads(
    rows: &[ToolKindRow],
    picks: &BTreeMap<String, ToolKind>,
    action: &str,
) -> Option<BTreeMap<String, ToolKind>> {
    rows.iter()
        .find(|r| r.action == action)
        .filter(|r| r.says_reads())?;
    pick(rows, picks, action, ToolKind::Read)
}

/// Whether every pick is one the draft's own grant serves (`kind_choices`), as read now.
pub fn served_picks(draft: &crate::drafts::AgentDraft, picks: &BTreeMap<String, ToolKind>) -> bool {
    let rows = rows(draft.cards.as_deref().unwrap_or_default());
    picks.iter().all(|(action, kind)| {
        rows.iter()
            .any(|r| &r.action == action && r.choices.contains(kind))
    })
}

/// The key a draft's picks are kept by: its id and version, so a changed Card asks again.
pub fn pick_key(d: &crate::drafts::AgentDraft) -> String {
    format!("{}@{}", d.id, d.version)
}

/// What a setup confirm carries for the person's picks: each kind by tool, and each Card's
/// `kinds_said` by the Card's id, from a preview read for exactly those picks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub kinds: BTreeMap<String, String>,
    pub said: BTreeMap<String, String>,
}

/// What a setup confirm of `draft` carries (`kindsToConfirm`):
/// - `Ok(None)` with no picks: the confirm as before;
/// - `Ok(Some(..))` with a preview read for exactly these picks, at this draft's id and version,
///   whose Cards carry `kinds_said`, and every pick still one KIFF serves on this draft's grant
///   (`kind_choices`);
/// - `Err(())` otherwise: picks with no such preview, or a pick the draft as read now doesn't
///   offer, are never signed. The Card is read again first.
#[allow(clippy::result_unit_err)]
pub fn to_confirm(
    draft: &crate::drafts::AgentDraft,
    picks: Option<&BTreeMap<String, ToolKind>>,
    preview: Option<&(BTreeMap<String, ToolKind>, crate::drafts::AgentDraft)>,
) -> Result<Option<Picked>, ()> {
    let Some(picks) = picks.filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    let Some((read_for, shown)) = preview else {
        return Err(());
    };
    if read_for != picks || pick_key(shown) != pick_key(draft) {
        return Err(());
    }
    // Each pick against the draft as read now: a pick its grant's `kind_choices` no longer lists is
    // never signed, whatever was previewed (`servedPicks`).
    if !served_picks(draft, picks) {
        return Err(());
    }
    let said: BTreeMap<String, String> = shown
        .cards
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter_map(|c| Some((c.card_id.clone()?, c.kinds_said.clone()?)))
        .collect();
    if said.is_empty() {
        return Err(());
    }
    Ok(Some(Picked {
        kinds: picks
            .iter()
            .map(|(a, k)| (a.clone(), k.wire().to_string()))
            .collect(),
        said,
    }))
}

#[cfg(test)]
mod tests;
