//! What a taf may do by its Cards in force, for its Card tab as drawn (`design/card-tab-three-ways`: "Your hands, then its own"):
//! KIFF's `GET /v1/me/agents/{agent}/card-lines?include=use`. Its groups, lines and figures are KIFF's own. Nothing here works out that
//! nothing asks, that it only reads, or what's left: each is said only where KIFF says it.

use serde_json::Value;

use crate::drafts::{may_do_lines, MayDoGroup, MayDoLine};

/// The route for one agent of KIFF's; none for a name that isn't one, which could name another route.
pub fn path(agent: &str) -> Option<String> {
    let id = agent.strip_prefix("agent://").unwrap_or(agent);
    crate::asks::is_id(id)
        .then(|| format!("/v1/me/agents/{id}/card-lines?include=use"))
        .filter(|_| id != "." && id != "..")
}

/// One limit with what's left of it, in KIFF's words.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    /// "14 of 20 left today".
    pub words: String,
    /// Of what it is: the Card's own line for it.
    pub of: Option<String>,
    /// How much of the meter stands, from 0 to 1.
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct InForce {
    pub lines: Vec<MayDoLine>,
    /// Each group's heading in KIFF's words, in the order the groups came.
    headings: Vec<(MayDoGroup, String)>,
    /// "Nothing asks you first."
    pub asks_none: Option<String>,
    /// "In its apps it only reads …"
    pub only_reads: Option<String>,
    /// Why there are no lines, in KIFF's words. Never that nothing asks.
    pub unread: Option<String>,
    pub left: Vec<Left>,
}

fn said(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(|s| crate::held::visible(s).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn left(v: &Value) -> Option<Left> {
    // A meter only on one that was read.
    if v.get("status").and_then(Value::as_str) != Some("ok") {
        return None;
    }
    let (most, rest) = (v.get("limit")?.as_f64()?, v.get("remaining")?.as_f64()?);
    Some(Left {
        words: said(v, "left_words")?,
        of: said(v, "of_words"),
        share: if most > 0.0 {
            (rest / most).clamp(0.0, 1.0)
        } else {
            return None;
        },
    })
}

impl InForce {
    /// The tab as drawn, or none where it can't be: a KIFF from before, whose lines ask nothing and that doesn't say that nothing asks;
    /// no Card in force; or an answer that isn't one. Then the tab is today's.
    pub fn read(status: u16, body: &[u8]) -> Option<InForce> {
        if !(200..300).contains(&status) {
            return None;
        }
        let v: Value = serde_json::from_slice(body).ok()?;
        let lines = may_do_lines(v.get("category_lines"));
        if v.get("unread").is_some() || lines.is_empty() {
            return said(&v, "unread_words").map(|unread| InForce {
                unread: Some(unread),
                ..InForce::default()
            });
        }
        let mut headings: Vec<(MayDoGroup, String)> = vec![];
        for l in v.get("category_lines")?.as_array()? {
            let group = l
                .get("group")
                .and_then(Value::as_str)
                .and_then(MayDoGroup::of);
            if let (Some(group), Some(words)) = (group, said(l, "group_words")) {
                if !headings.iter().any(|(g, _)| *g == group) {
                    headings.push((group, words));
                }
            }
        }
        let read = InForce {
            asks_none: said(&v, "asks_none"),
            only_reads: said(&v, "only_reads"),
            unread: None,
            left: v
                .get("limits")
                .and_then(Value::as_array)
                .map(|all| all.iter().filter_map(left).collect())
                .unwrap_or_default(),
            headings,
            lines,
        };
        (read.asks() || read.asks_none.is_some()).then_some(read)
    }

    /// The band is calm: KIFF says that nothing asks. KIFF's own stop may still have its lines among those that ask, and they're said
    /// small, under that sentence.
    pub fn calm(&self) -> bool {
        self.asks_none.is_some() || !self.asks()
    }

    /// A line asks first, or is handed to its person.
    pub fn asks(&self) -> bool {
        [MayDoGroup::AsksFirst, MayDoGroup::HandsToYou]
            .iter()
            .any(|g| self.of(*g).next().is_some())
    }

    pub fn of(&self, group: MayDoGroup) -> impl Iterator<Item = &MayDoLine> {
        self.lines.iter().filter(move |l| l.group == group)
    }

    /// KIFF's word for a group; none where it sends none, and the app's own stands.
    pub fn heading(&self, group: MayDoGroup) -> Option<&str> {
        self.headings
            .iter()
            .find(|(g, _)| *g == group)
            .map(|(_, w)| w.as_str())
    }
}

/// How many of what goes ahead stand open; the rest are behind "N more".
pub const OPEN_LINES: usize = 4;

/// What goes ahead as it's drawn: the lines that stand, and how many are folded. One alone is never folded: its line takes no more room
/// than the word that hides it.
pub fn folded(lines: usize) -> (usize, usize) {
    if lines <= OPEN_LINES + 1 {
        (lines, 0)
    } else {
        (OPEN_LINES, lines - OPEN_LINES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(v: Value) -> Option<InForce> {
        InForce::read(200, v.to_string().as_bytes())
    }

    fn line(group: &str, words: &str) -> Value {
        json!({"group": group, "group_words": format!("<{group}>"), "category": "c", "words": words})
    }

    /// Attack: a taf that sends by itself is said to ask nothing, or to only read, because no line of its asks.
    #[test]
    fn nothing_asks_is_said_only_where_kiff_says_it() {
        let only = json!({"category_lines": [line("goes_ahead", "Sends an email")]});
        assert_eq!(read(only.clone()), None, "a KIFF from before: today's tab");
        let mut now = only;
        now["asks_none"] = json!("Nothing asks you first.");
        let drawn = read(now).unwrap();
        assert!(!drawn.asks() && drawn.calm());
        // KIFF's own stop has its lines there, and what's said large is still KIFF's sentence.
        let stop = json!({"category_lines": [line("asks_first", "If it ever runs far more than usual in a day, KIFF asks you first.")],
            "asks_none": "Nothing asks you first, unless it runs far more than usual in a day."});
        assert!(read(stop).unwrap().calm());
        assert_eq!(
            (drawn.asks_none.as_deref(), drawn.only_reads),
            (Some("Nothing asks you first."), None)
        );
    }

    /// Attack: lines that couldn't be read are drawn as a Card where nothing asks.
    #[test]
    fn unread_is_said_and_never_nothing_asks() {
        let v = json!({"unread": "not_read", "unread_words": "Couldn't be read just now.", "asks_none": "Nothing asks you first."});
        let drawn = read(v).unwrap();
        assert_eq!(drawn.unread.as_deref(), Some("Couldn't be read just now."));
        assert_eq!(drawn.asks_none, None);
        assert_eq!(read(json!({"unread": "not_read"})), None);
        // One line that doesn't read: never a list with a permission missing.
        let broken = json!({"category_lines": [line("asks_first", "A refund"), {"group": "asks_first"}], "asks_none": "x"});
        assert_eq!(read(broken), None);
        for status in [401, 404, 500] {
            assert_eq!(InForce::read(status, b"{}"), None);
        }
    }

    /// Attack: a meter stands on a limit that couldn't be read, on one for each item, or past its ends.
    #[test]
    fn a_meter_stands_only_on_a_rest_that_kiff_words() {
        let limit = |status: &str, most: i64, rest: i64, words: Value| json!({"status": status, "limit": most, "remaining": rest, "left_words": words, "of_words": "Refunds, up to €204 each"});
        let v = json!({"category_lines": [line("asks_first", "A refund over €204")], "limits": [
            limit("ok", 40800, 27800, json!("€278 of €408 left today")),
            limit("unread", 20, 14, json!("14 of 20 left today")),
            limit("ok", 20, 14, Value::Null),
            limit("ok", 0, 0, json!("0 left")),
            limit("ok", 20, 25, json!("25 of 20 left"))
        ]});
        let drawn = read(v).unwrap();
        assert!(drawn.asks() && !drawn.calm());
        let words: Vec<_> = drawn.left.iter().map(|l| l.words.as_str()).collect();
        assert_eq!(words, ["€278 of €408 left today", "25 of 20 left"]);
        assert!((drawn.left[0].share - 278.0 / 408.0).abs() < 1e-9);
        assert_eq!(drawn.left[1].share, 1.0);
        assert_eq!(
            drawn.left[0].of.as_deref(),
            Some("Refunds, up to €204 each")
        );
        assert_eq!(drawn.heading(MayDoGroup::AsksFirst), Some("<asks_first>"));
        assert_eq!(drawn.heading(MayDoGroup::Cant), None);
    }

    /// Attack: a name from a home answer reaches another route of KIFF's.
    #[test]
    fn the_path_names_one_agent() {
        assert_eq!(
            path("agent://a_1").as_deref(),
            Some("/v1/me/agents/a_1/card-lines?include=use")
        );
        for odd in ["", ".", "..", "a/b", "a?b", "a b"] {
            assert_eq!(path(odd), None, "{odd}");
        }
    }

    #[test]
    fn four_lines_stand_and_one_is_never_folded_alone() {
        assert_eq!(
            [folded(0), folded(4), folded(5), folded(10)],
            [(0, 0), (4, 0), (5, 0), (4, 6)]
        );
    }
}
