//! A Card's figure, as the iPad draws it (`Model/Models.swift`: `Window`, `CardTotal`,
//! `TafCard.hero`): what's left of its money total, else of its calls, as KIFF serves it
//! (`remaining`), never the limit minus the use worked out here. With none served, the face shows
//! the limit alone, never as zero left or used.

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
/// it, never zero; `remaining` is what's left as KIFF serves it, none when it serves none. With extra room, KIFF's `extra` and the Card's own `base`, and when the room
/// ends, already in words (`endsWords`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoneyTotal {
    pub limit: Money,
    pub used: Option<Money>,
    pub remaining: Option<Money>,
    pub window: Window,
    pub extra: Option<Money>,
    pub base: Option<Money>,
    pub room_ends: Option<String>,
}

impl MoneyTotal {
    pub fn new(limit: Money, used: Option<Money>, window: Window) -> MoneyTotal {
        MoneyTotal {
            limit,
            used,
            remaining: None,
            window,
            extra: None,
            base: None,
            room_ends: None,
        }
    }
}

/// A count of calls (`CardTotal<Int>`): `remaining` is what's left as KIFF serves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallsTotal {
    pub limit: i64,
    pub used: Option<i64>,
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
            // What's left is KIFF's `remaining`, never the limit minus the use worked out here.
            if let Some(left) = t
                .remaining
                .as_ref()
                .filter(|r| r.same_kind(&t.limit) && r.minor >= 0)
            {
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
            return Ok(Some(match c.remaining.filter(|r| *r >= 0) {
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
            if let Some(left) = c.remaining.filter(|r| *r >= 0) {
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

    /// A count of calls with what's left as KIFF serves it.
    fn calls(limit: i64, remaining: Option<i64>, current: &str) -> Card {
        Card {
            total: None,
            calls: Some(CallsTotal {
                limit,
                used: None,
                remaining,
                window: Window {
                    raw: "day".into(),
                    label: "a day".into(),
                    current: current.into(),
                },
            }),
        }
    }

    #[test]
    fn calls_left_read_as_one_line_in_the_languages_own_order() {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert_eq!(
            calls(40, Some(28), "today").line(&en).unwrap().as_deref(),
            Some("28 calls left today of 40")
        );
        assert_eq!(
            calls(10, Some(1), "today").line(&en).unwrap().as_deref(),
            Some("1 call left today of 10")
        );
        assert_eq!(
            calls(1_000, Some(0), "today").line(&en).unwrap().as_deref(),
            Some("0 calls left today of 1,000")
        );
        // A figure KIFF never serves, below none left, is none: the hero as with no use.
        assert_eq!(
            calls(1_000, Some(-200), "today").line(&en).unwrap(),
            calls(1_000, None, "today")
                .hero(&en)
                .unwrap()
                .map(|(f, w)| format!("{f} {w}"))
        );
        // Korean puts the window and the limit first (`card.calls_left_line`).
        let ko = WordBook::load(&WordBook::default_root(), "ko").unwrap();
        assert_eq!(
            calls(40, Some(28), "오늘").line(&ko).unwrap().as_deref(),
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
        let (left, line) = calls(1_000, Some(988), "आज").hero(&ne).unwrap().unwrap();
        assert_eq!(left, "९८८");
        assert!(line.contains("१,०००") && !ascii(&line), "{line}");
        let (limit, _) = calls(1_000, None, "आज").hero(&ne).unwrap().unwrap();
        assert_eq!(limit, "१,०००");
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let (left, line) = calls(1_000, Some(988), "today").hero(&en).unwrap().unwrap();
        assert_eq!(left, "988");
        assert!(line.contains("1,000"), "{line}");
    }

    #[test]
    fn every_shipped_language_has_the_calls_left_line() {
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            for left in [0, 1, 2, 3, 11, 39, 40] {
                let l = calls(40, Some(left), "x").line(&w);
                assert!(
                    l.as_ref()
                        .is_ok_and(|l| l.as_ref().is_some_and(|l| !l.contains('{'))),
                    "{lang} {left}: {l:?}"
                );
            }
        }
    }

    /// What's left is KIFF's `remaining`, never the limit minus the use: with a use and no
    /// `remaining` served, the face shows the limit and says its use is unavailable.
    #[test]
    fn what_s_left_is_kiffs_remaining_never_the_limit_minus_the_use() {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let eur = |minor: i64| Money {
            minor,
            ..Money::eur_whole(0)
        };
        let day = Window {
            raw: "calendar_day".into(),
            label: "a day".into(),
            current: "today".into(),
        };
        let mut t = MoneyTotal::new(eur(100_000), Some(eur(20_000)), day.clone());
        t.remaining = Some(eur(50_000));
        let money = |t: &MoneyTotal| Card {
            total: Some(t.clone()),
            calls: None,
        };
        let (figure, words) = money(&t).hero(&en).unwrap().unwrap();
        assert_eq!(figure, "€500");
        assert!(words.contains("€1,000"), "{words}");
        t.remaining = None;
        let (figure, words) = money(&t).hero(&en).unwrap().unwrap();
        assert_eq!(figure, "€1,000");
        assert_eq!(
            words,
            en.get(
                "card.hero.use_unavailable_note",
                &[("label", "a day"), ("note", "")]
            )
            .unwrap()
        );
        // Another currency's figure is none.
        t.remaining = Some(Money {
            unit: Some("USD".into()),
            ..eur(50_000)
        });
        assert_eq!(money(&t).hero(&en).unwrap().unwrap().0, "€1,000");
        let c = Card {
            total: None,
            calls: Some(CallsTotal {
                limit: 40,
                used: Some(12),
                remaining: Some(5),
                window: day.clone(),
            }),
        };
        assert_eq!(c.hero(&en).unwrap().unwrap().0, "5");
        assert_eq!(
            c.line(&en).unwrap().as_deref(),
            Some("5 calls left today of 40")
        );
        let c = Card {
            total: None,
            calls: Some(CallsTotal {
                limit: 40,
                used: Some(12),
                remaining: None,
                window: day,
            }),
        };
        assert_eq!(c.hero(&en).unwrap().unwrap().0, "40");
    }
}
