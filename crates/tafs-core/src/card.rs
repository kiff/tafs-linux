//! A Card's figure, as the iPad draws it (`Model/Models.swift`: `Window`, `CardTotal`,
//! `TafCard.hero`): what's left of its money total, else of its calls. Use KIFF couldn't read
//! shows the limit alone, never as zero left or used.

use crate::money::Money;
use crate::words::{WordBook, WordsError};

/// A Card's window (`Window`): KIFF's name for it, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub raw: String,
    /// Ends a limit: "a day", "in any hour", "in total".
    pub label: String,
    /// The window's use so far: "today", "in the last hour", "so far".
    pub current: String,
}

impl Window {
    /// The window `raw`, in the server's words when it sent them, else the app's (`known`).
    pub fn new(
        w: &WordBook,
        raw: &str,
        each: Option<&str>,
        now: Option<&str>,
    ) -> Result<Window, WordsError> {
        // "day" is how the app kept a window before it kept KIFF's own name.
        let raw = if raw == "day" { "calendar_day" } else { raw };
        let known = match raw {
            "calendar_day" => Some(("card.window.a_day", "card.window.today")),
            "week" => Some(("card.window.a_week", "card.window.this_week")),
            "rolling_24h" => Some(("card.window.any_day", "card.window.last_day")),
            "rolling_7d" => Some(("card.window.any_week", "card.window.last_week")),
            "rolling_1h" => Some(("card.window.any_hour", "card.window.last_hour")),
            "lifetime" => Some(("card.window.in_total", "card.window.so_far")),
            _ => None,
        };
        let label = match (each, known) {
            (Some(e), _) => e.to_string(),
            (None, Some((k, _))) => w.line(k)?,
            (None, None) => raw.to_string(),
        };
        let current = match (now, known) {
            (Some(n), _) => n.to_string(),
            (None, Some((_, k))) => w.line(k)?,
            (None, None) => raw.to_string(),
        };
        Ok(Window {
            raw: raw.to_string(),
            label,
            current,
        })
    }
}

/// A money total for its window (`CardTotal<Money>`): `used` is none when KIFF couldn't read
/// it, never zero. With extra room, KIFF's `extra` and the Card's own `base`, and when the room
/// ends, already in words (`endsWords`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoneyTotal {
    pub limit: Money,
    pub used: Option<Money>,
    pub window: Window,
    pub extra: Option<Money>,
    pub base: Option<Money>,
    pub room_ends: Option<String>,
    /// What's left, as KIFF says it (`remaining`): never worked out here from limit and use.
    pub remaining: Option<Money>,
}

impl MoneyTotal {
    pub fn new(limit: Money, used: Option<Money>, window: Window) -> MoneyTotal {
        MoneyTotal {
            limit,
            used,
            window,
            extra: None,
            base: None,
            room_ends: None,
            remaining: None,
        }
    }
}

/// A count of calls (`CardTotal<Int>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallsTotal {
    pub limit: i64,
    pub used: Option<i64>,
    /// How many are left, as KIFF says it (`remaining`): never worked out here.
    pub remaining: Option<i64>,
    pub window: Window,
}

/// The Card in front of a taf, as far as its figure goes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Card {
    pub total: Option<MoneyTotal>,
    pub calls: Option<CallsTotal>,
}

impl Card {
    /// `hero`: the face's big figure and the words under it.
    pub fn hero(&self, w: &WordBook) -> Result<Option<(String, String)>, WordsError> {
        let lang = w.language();
        if let Some(t) = &self.total {
            // An amount with no currency says so once, after the words, and its figures stand
            // bare beside it: "30 000 left today of 30 000 · no currency".
            let unitless = !t.limit.has_unit();
            let shown = |m: &Money| -> Result<String, WordsError> {
                if unitless {
                    Ok(m.figure(lang))
                } else {
                    m.formatted(w)
                }
            };
            let note = if unitless {
                w.line("card.hero.no_currency_suffix")?
            } else {
                String::new()
            };
            // What's left as KIFF says it, beside a use it read, in the limit's own unit and scale.
            if let (Some(_), Some(left)) = (
                t.used.as_ref().filter(|u| u.same_kind(&t.limit)),
                t.remaining.as_ref().filter(|r| r.same_kind(&t.limit)),
            ) {
                // The Card's own total and the extra room apart, as KIFF says them.
                if let (Some(extra), Some(own)) = (&t.extra, &t.base) {
                    let until = match &t.room_ends {
                        Some(ends) => w.get("card.until_ends", &[("ends", ends)])?,
                        None => String::new(),
                    };
                    return Ok(Some((
                        shown(left)?,
                        w.get(
                            "card.left_extra_room",
                            &[
                                ("current", &t.window.current),
                                ("own", &shown(own)?),
                                ("extra", &shown(extra)?),
                                ("until", &until),
                                ("note", &note),
                            ],
                        )?,
                    )));
                }
                return Ok(Some((
                    shown(left)?,
                    w.get(
                        "card.hero.left_of_note",
                        &[
                            ("window", &t.window.current),
                            ("limit", &shown(&t.limit)?),
                            ("note", &note),
                        ],
                    )?,
                )));
            }
            return Ok(Some((
                shown(&t.limit)?,
                w.get(
                    "card.hero.use_unavailable_note",
                    &[("label", &t.window.label), ("note", &note)],
                )?,
            )));
        }
        if let Some(c) = &self.calls {
            return Ok(Some(match c.used.and(c.remaining) {
                None => (
                    w.number(c.limit),
                    w.get(
                        "card.hero.calls_use_unavailable",
                        &[("window", &c.window.label)],
                    )?,
                ),
                Some(left) => (
                    w.number(left),
                    w.count(
                        "card.hero.calls_left_of",
                        left,
                        &[("window", &c.window.current), ("limit", &w.number(c.limit))],
                    )?,
                ),
            }));
        }
        Ok(None)
    }

    /// `heroLine`, as `OverviewView.cardLine` reads it: the hero as one line, where the figure
    /// isn't drawn apart. Calls left in the line's own word order (`card.calls_left_line`: "9
    /// calls left today of 10", "오늘 10회 중 9회 남음"), else the figure, then its words.
    pub fn line(&self, w: &WordBook) -> Result<Option<String>, WordsError> {
        if let (None, Some(c)) = (&self.total, &self.calls) {
            if let Some(left) = c.used.and(c.remaining) {
                return Ok(Some(w.count(
                    "card.calls_left_line",
                    left,
                    &[
                        ("window", &c.window.current),
                        ("limit", &crate::locale::number(c.limit, 0, w.language())),
                    ],
                )?));
            }
        }
        Ok(self
            .hero(w)?
            .map(|(figure, words)| format!("{figure} {words}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calls(limit: i64, used: Option<i64>, current: &str) -> Card {
        Card {
            total: None,
            calls: Some(CallsTotal {
                limit,
                used,
                // As KIFF serves it beside a use it read.
                remaining: used.map(|u| (limit - u).max(0)),
                window: Window {
                    raw: "day".into(),
                    label: "a day".into(),
                    current: current.into(),
                },
            }),
        }
    }

    /// What's left is KIFF's (`remaining`), never the limit minus the use worked out here: past a
    /// refused call's pending use that reads below what the Card lets through. None served, the
    /// limit alone, its use unavailable.
    #[test]
    fn what_s_left_is_kiffs_served_remaining() {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let day = Window {
            raw: "day".into(),
            label: "a day".into(),
            current: "today".into(),
        };
        let eur = |minor: i64| Money {
            minor,
            unit: Some("EUR".into()),
            scale: 2,
        };
        let mut total = MoneyTotal::new(eur(200_000), Some(eur(48_000)), day.clone());
        total.remaining = Some(eur(30_000));
        let card = Card {
            total: Some(total.clone()),
            calls: None,
        };
        let (figure, _) = card.hero(&en).unwrap().unwrap();
        assert!(
            figure.contains("300"),
            "KIFF's 300 left, not 1,520: {figure}"
        );
        total.remaining = None;
        let (figure, words) = Card {
            total: Some(total),
            calls: None,
        }
        .hero(&en)
        .unwrap()
        .unwrap();
        assert!(
            figure.contains("2,000") && words.contains("use unavailable"),
            "{figure} {words}"
        );
        let mut c = calls(40, Some(12), "today");
        c.calls.as_mut().unwrap().remaining = Some(5);
        assert_eq!(
            c.line(&en).unwrap().as_deref(),
            Some("5 calls left today of 40")
        );
        c.calls.as_mut().unwrap().remaining = None;
        assert!(c.line(&en).unwrap().unwrap().contains("use unavailable"));
    }

    #[test]
    fn calls_left_read_as_one_line_in_the_languages_own_order() {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert_eq!(
            calls(40, Some(12), "today").line(&en).unwrap().as_deref(),
            Some("28 calls left today of 40")
        );
        assert_eq!(
            calls(10, Some(9), "today").line(&en).unwrap().as_deref(),
            Some("1 call left today of 10")
        );
        // Never below none left.
        assert_eq!(
            calls(1_000, Some(1_200), "today")
                .line(&en)
                .unwrap()
                .as_deref(),
            Some("0 calls left today of 1,000")
        );
        // Korean puts the window and the limit first (`card.calls_left_line`).
        let ko = WordBook::load(&WordBook::default_root(), "ko").unwrap();
        assert_eq!(
            calls(40, Some(12), "오늘").line(&ko).unwrap().as_deref(),
            Some("오늘 40회 중 28회 남음")
        );
        // Use KIFF couldn't read: the hero as before.
        assert_eq!(
            calls(40, None, "today").line(&en).unwrap(),
            calls(40, None, "today")
                .hero(&en)
                .unwrap()
                .map(|(f, w)| format!("{f} {w}"))
        );
    }

    #[test]
    fn the_hero_writes_its_calls_in_the_language_s_own_digits() {
        let ascii = |s: &str| s.chars().any(|c| c.is_ascii_digit());
        let ne = WordBook::load(&WordBook::default_root(), "ne").unwrap();
        // The big figure and the line under it, as the iPad's `Words.number`: १,०००, never 1000.
        let (left, line) = calls(1_000, Some(12), "आज").hero(&ne).unwrap().unwrap();
        assert_eq!(left, "९८८");
        assert!(line.contains("१,०००") && !ascii(&line), "{line}");
        let (limit, _) = calls(1_000, None, "आज").hero(&ne).unwrap().unwrap();
        assert_eq!(limit, "१,०००");
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let (left, line) = calls(1_000, Some(12), "today").hero(&en).unwrap().unwrap();
        assert_eq!(left, "988");
        assert!(line.contains("1,000"), "{line}");
    }

    #[test]
    fn every_shipped_language_has_the_calls_left_line() {
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            for used in [0, 1, 2, 3, 11, 39, 40] {
                let l = calls(40, Some(used), "x").line(&w);
                assert!(
                    l.as_ref()
                        .is_ok_and(|l| l.as_ref().is_some_and(|l| !l.contains('{'))),
                    "{lang} {used}: {l:?}"
                );
            }
        }
    }
}
