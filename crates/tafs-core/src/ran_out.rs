//! A question that ran out (kiff/tafs `docs/api.md`, "A question that ran out"): a call KIFF held whose person didn't answer in
//! time. KIFF closed it, so nothing was done and no yes reaches it any more. It stays a week in Needs you: what it was, that
//! nothing was done, when it was asked and when it ran out, with "Do it now" and "Leave it". tafs cloud lists them only for an
//! app that says it draws them, so one is never taken for a question still open; it's known by its own list, never by words.

use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;

use crate::browser_ways::shown;
use crate::words::{WordBook, WordsError};

/// What this app says it draws, on Home's address.
pub const HOME_CAN: &str = "?can=ran_out,reconnect";

/// One that ran out, as tafs cloud serves it: facts and times, no words but KIFF's name for it and its amount, and the taf's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RanOut {
    /// KIFF's id of the closed call.
    pub id: String,
    pub taf: String,
    pub taf_name: String,
    pub title: String,
    pub amount: Option<String>,
    /// What the taf said it was for.
    pub about: Option<String>,
    pub asked: DateTime<Utc>,
    pub ran_out: DateTime<Utc>,
    /// It moved money: "Nothing was paid."
    pub money: bool,
}

/// Home's `ran_out`, each read on its own: one with no id, taf, title or either time is left out, never the rest.
pub fn read_list(items: &Value) -> Vec<RanOut> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(item)
        .collect()
}

fn item(v: &Value) -> Option<RanOut> {
    let said = |v: &Value, key: &str| v.get(key)?.as_str().and_then(shown);
    let time = |key: &str| {
        DateTime::parse_from_rfc3339(v.get(key)?.as_str()?)
            .ok()
            .map(|t| t.with_timezone(&Utc))
    };
    let taf = v.get("taf")?;
    Some(RanOut {
        id: v
            .get("id")?
            .as_str()
            .filter(|s| !s.trim().is_empty())?
            .into(),
        taf: taf
            .get("id")?
            .as_str()
            .filter(|s| !s.trim().is_empty())?
            .into(),
        taf_name: said(taf, "name").unwrap_or_default(),
        title: said(v, "title")?,
        amount: said(v, "amount"),
        about: said(v, "about"),
        asked: time("asked")?,
        ran_out: time("ran_out")?,
        money: v.get("nothing").and_then(Value::as_str) == Some("paid"),
    })
}

/// The two ways on. Neither answers the old question, and neither is signed: nothing is approved by them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// The taf starts again with that one piece of work, and asks anew if it has to.
    Now,
    /// It goes.
    Leave,
}

impl RanOut {
    pub fn path(&self, press: Press) -> String {
        format!(
            "/v1/tafs/{}/holds/{}/{}",
            crate::access::escaped(&self.taf),
            crate::access::escaped(&self.id),
            match press {
                Press::Now => "again",
                Press::Leave => "leave",
            }
        )
    }
}

/// The row as it's drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RanOutLines {
    pub from: RanOut,
    pub label: String,
    /// Its name with how much, on one line.
    pub title: String,
    pub about: Option<String>,
    pub nothing: String,
    pub asked: String,
    pub ran_out: String,
    pub do_it_now: String,
    pub leave_it: String,
    /// The taf's row on this computer: "Do it now" opens its chat.
    pub key: Option<String>,
}

pub fn lines<T: TimeZone>(
    w: &WordBook,
    r: &RanOut,
    now: &DateTime<T>,
) -> Result<RanOutLines, WordsError> {
    let at = |key: &str, t: &DateTime<Utc>| {
        w.get(
            key,
            &[(
                "time",
                &crate::account_time::short_answer_by(w.language(), t, now),
            )],
        )
    };
    Ok(RanOutLines {
        label: w.line("needs_you.ran_out.label")?,
        title: match &r.amount {
            Some(a) => format!("{} · {a}", r.title),
            None => r.title.clone(),
        },
        about: r.about.clone(),
        nothing: w.line(if r.money {
            "needs_you.ran_out.nothing_paid"
        } else {
            "needs_you.ran_out.nothing_done"
        })?,
        asked: at("needs_you.ran_out.asked", &r.asked)?,
        ran_out: at("needs_you.ran_out.ran_out", &r.ran_out)?,
        do_it_now: w.line("needs_you.ran_out.do_it_now")?,
        leave_it: w.line("needs_you.ran_out.leave_it")?,
        key: None,
        from: r.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// As tafs cloud's own test wrote it (contracts/home-ran-out.json), until the pin takes the file.
    fn served() -> Value {
        json!({"ran_out": [
            {"id": "exc_2", "taf": {"id": "taf-aaaa0000000000000000", "name": "Rae"}, "title": "Refund a payment", "amount": "€120.00",
             "about": "Order 1042, the wrong size", "asked": "2026-10-28T08:00:00.000Z", "ran_out": "2026-10-29T08:00:00.000Z", "nothing": "paid"},
            {"id": "exc_1", "taf": {"id": "taf-aaaa0000000000000000", "name": "Rae"}, "title": "Create an event",
             "asked": "2026-10-29T01:00:00.000Z", "ran_out": "2026-10-29T02:00:00.000Z", "nothing": "done"}]})
    }

    #[test]
    fn it_says_what_it_was_that_nothing_was_done_and_both_times() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let list = read_list(&served()["ran_out"]);
        let now = Utc.with_ymd_and_hms(2026, 10, 29, 10, 0, 0).unwrap();
        let money = lines(&w, &list[0], &now).unwrap();
        assert_eq!(money.label, "Not answered in time");
        assert_eq!(money.title, "Refund a payment · €120.00");
        assert_eq!(money.about.as_deref(), Some("Order 1042, the wrong size"));
        assert_eq!(money.nothing, "Nothing was paid.");
        // Yesterday's names its day; today's is the time alone.
        assert!(
            money.asked.starts_with("Asked ") && money.asked.contains("28"),
            "{}",
            money.asked
        );
        assert!(
            money.ran_out.starts_with("Ran out ") && !money.ran_out.contains("29"),
            "{}",
            money.ran_out
        );
        // A payment whose amount wasn't served: still nothing paid, and no figure made up.
        let bare = RanOut {
            amount: None,
            ..list[0].clone()
        };
        let bare = lines(&w, &bare, &now).unwrap();
        assert_eq!(
            (bare.title.as_str(), bare.nothing.as_str()),
            ("Refund a payment", "Nothing was paid.")
        );
        let other = lines(&w, &list[1], &now).unwrap();
        assert_eq!(
            (other.title.as_str(), other.nothing.as_str()),
            ("Create an event", "Nothing was done.")
        );
        assert_eq!(
            (other.do_it_now.as_str(), other.leave_it.as_str()),
            ("Do it now", "Leave it")
        );
    }

    /// Attack: a row with a part missing is drawn half, or takes the others with it; or one press goes to the other's address.
    #[test]
    fn one_that_doesnt_read_is_left_out_alone_and_each_press_has_its_address() {
        let mut all = served()["ran_out"].clone();
        for missing in ["id", "taf", "title", "asked", "ran_out"] {
            let mut one = all[1].clone();
            one.as_object_mut().unwrap().remove(missing);
            all.as_array_mut().unwrap().push(one);
        }
        let list = read_list(&all);
        assert_eq!(list.len(), 2);
        assert_eq!(read_list(&json!("none")), vec![]);
        assert_eq!(
            list[0].path(Press::Now),
            "/v1/tafs/taf-aaaa0000000000000000/holds/exc_2/again"
        );
        assert_eq!(
            list[0].path(Press::Leave),
            "/v1/tafs/taf-aaaa0000000000000000/holds/exc_2/leave"
        );
        // Neither is an approval: no key of this computer's signs it.
        for press in [Press::Now, Press::Leave] {
            assert!(
                !crate::signed::signed("POST", &list[0].path(press))
                    && !crate::signed::signed_at_cloud("POST", &list[0].path(press))
            );
        }
    }
}
