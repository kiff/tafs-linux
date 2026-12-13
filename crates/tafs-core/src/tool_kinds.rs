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
}

/// The section's words for these rows, `app` naming the vendor. None when there are no rows:
/// nothing is drawn for a Card whose grants KIFF sent no class for.
pub fn lines(
    w: &WordBook,
    rows: &[ToolKindRow],
    app: &str,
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
                let (mark, why) = match r.sureness {
                    Sureness::Known => (
                        Some(format!("✓ {}", w.line("may_do.kind.known")?)),
                        Some(w.get("may_do.kind.known_why", &[("app", app)])?),
                    ),
                    // "{app} marks it as read-only" only where KIFF's floor is a read: else it
                    // just asks each time.
                    Sureness::Unknown => (
                        Some(w.line("may_do.kind.unknown")?),
                        Some(if r.choices.first() == Some(&ToolKind::Read) {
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
    }))
}

#[cfg(test)]
mod tests;
