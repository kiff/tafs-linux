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

/// One tool of a drafted Card, by the kind it signs: the grant's own kind, else the tool's class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolKindRow {
    pub action: String,
    pub title: String,
    pub kind: ToolKind,
    pub tool_class: ToolKind,
    pub sureness: Sureness,
    pub choices: Vec<ToolKind>,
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
        rows.push(ToolKindRow {
            action: g.action.clone(),
            title,
            kind,
            tool_class: class,
            sureness,
            choices: choices(floor, class),
        });
    }
    rows
}

/// From the floor up to delete; money stays money. A read floor (a tool KIFF doesn't know that
/// its app marks read-only) offers "it only reads" or the tool's own class and stricter, never a
/// change in between: KIFF refuses `write` there (`kindBelowFloor`).
pub fn choices(floor: ToolKind, class: ToolKind) -> Vec<ToolKind> {
    if class == ToolKind::Money || floor == ToolKind::Money {
        return vec![ToolKind::Money];
    }
    let up_to_delete = |from: ToolKind| {
        ToolKind::ALL
            .into_iter()
            .filter(move |k| *k >= from && *k <= ToolKind::Delete)
    };
    if floor == ToolKind::Read && class > ToolKind::Read {
        std::iter::once(ToolKind::Read)
            .chain(up_to_delete(class))
            .collect()
    } else {
        up_to_delete(floor).collect()
    }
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

/// The rows by kind, reads first and money last, each kind once, only those with rows.
pub fn groups(rows: &[ToolKindRow]) -> Vec<(ToolKind, Vec<&ToolKindRow>)> {
    ToolKind::ALL
        .into_iter()
        .filter_map(|k| {
            let these: Vec<_> = rows.iter().filter(|r| r.kind == k).collect();
            (!these.is_empty()).then_some((k, these))
        })
        .collect()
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

/// How a kind runs, as the Card's rules have it.
pub fn rule(w: &WordBook, kind: ToolKind) -> Result<String, WordsError> {
    w.line(match kind {
        ToolKind::Read => "may_do.kind.read_rule",
        ToolKind::Write => "may_do.kind.change_rule",
        ToolKind::Irreversible => "may_do.kind.asks_each",
        ToolKind::Delete => "may_do.kind.closed",
        ToolKind::Money => "may_do.kind.asks_always",
    })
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

/// One kind's tools: "Reads · always allowed", then each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindGroup {
    pub kind: ToolKind,
    pub heading: String,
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
        let heading = format!("{} · {}", name(w, kind)?, rule(w, kind)?);
        let rows = these
            .into_iter()
            .map(|r| {
                let picked =
                    here && r.says_reads() && picks.get(&r.action) == Some(&ToolKind::Read);
                let (mark, why) = match r.sureness {
                    _ if picked => (Some(w.line("may_do.kind.you_said_reads")?), None),
                    Sureness::Known => (
                        Some(format!("✓ {}", w.line("may_do.kind.known")?)),
                        Some(w.get("may_do.kind.known_why", &[("app", app)])?),
                    ),
                    // "{app} marks it as read-only: you can say so" only on a row this computer
                    // offers it on (`says_reads`, the phones' `mayBeSaidToRead`, and `here`):
                    // else it just asks each time, a re-ask's card included (`lines_on_phone`).
                    Sureness::Unknown => (
                        Some(w.line("may_do.kind.unknown")?),
                        Some(if here && r.says_reads() {
                            w.get("may_do.kind.unknown_why", &[("app", app)])?
                        } else {
                            w.line("may_do.kind.unknown_why_write")?
                        }),
                    ),
                    Sureness::Guessed => (
                        Some(format!("? {}", w.line("may_do.kind.guessed")?)),
                        Some(w.line("may_do.kind.guessed_why")?),
                    ),
                    Sureness::Unmarked => (None, None),
                };
                Ok(KindRowLine {
                    action: r.action.clone(),
                    title: r.title.clone(),
                    sureness: r.sureness,
                    mark,
                    why,
                    picked,
                    say_reads: if here && r.says_reads() && !picked {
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
    /// KIFF doesn't know the tool and its app marks it read-only (`kind_floor: read` above a read
    /// class, with KIFF's `kind_unknown` mark): the one row the person may say only reads, as on
    /// Android and the iPhone.
    pub fn says_reads(&self) -> bool {
        self.sureness == Sureness::Unknown
            && self.choices.first() == Some(&ToolKind::Read)
            && self.tool_class > ToolKind::Read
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
///   whose Cards carry `kinds_said`;
/// - `Err(())` otherwise: picks with no such preview are never signed unshown. The Card is read
///   again first.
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
